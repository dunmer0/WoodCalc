//! Acțiunile peretelui: ce vine de la acoperiș sau de la peretele de sus, de la planșee, vântul pe
//! perete și forțele orizontale din planul lui, aduse pe o singură listă de acțiuni.

use wc_actions::{combinations, Action, ActionKind, Combination};
use wc_loads::wall_wind::{facade_pressure, wall_wind, wall_wind_zones, WallZoneWind};

use super::source::source_loads;
use super::{
    WallActionLoad, WallError, WallInput, WallSide, WallSource, WallSourceSummary, WallWindCase,
};
use crate::floor::{floor_reaction, floor_support_reaction};

/// Acțiunile care încarcă peretele și tot ce depinde de ordinea lor.
pub(super) struct WallActions {
    pub actions: Vec<Action>,
    /// Încărcările peretelui pe fiecare acțiune
    pub loads: Vec<WallActionLoad>,
    pub combos: Vec<Combination>,
    /// Indicele acțiunii permanente (pe ea intră greutatea proprie)
    pub g_idx: usize,
    pub source: Option<WallSourceSummary>,
    pub wind_cases: Vec<WallWindCase>,
    /// Distanța dintre încărcările de pe talpa superioară (dată de utilizator sau a sursei) [m]
    pub load_spacing: Option<f64>,
    /// Vântul pe fațadă: presiunea [kN/m²] și forța din planul peretelui [kN]
    pub facade: (f64, f64),
    /// Acțiunea pe care stă forța din vântul pe fațadă
    pub facade_action: Option<usize>,
    /// Forțele concentrate pe acțiuni [kN], în ordinea `WallInput::point_loads`
    pub point_values: Vec<Vec<f64>>,
    /// Numele planșeului principal și ale celorlalte planșee care reazemă pe talpa superioară
    pub floor_label: Option<String>,
    pub extra_labels: Vec<String>,
}

/// Lista de acțiuni în construcție, cu încărcările ținute în paralel.
struct Draft {
    actions: Vec<Action>,
    loads: Vec<WallActionLoad>,
}

impl Draft {
    fn push(&mut self, action: Action, load: WallActionLoad) -> usize {
        self.actions.push(action);
        self.loads.push(load);
        self.actions.len() - 1
    }

    /// Indicele acțiunii cu același nume și același fel; dacă lipsește, o adaugă fără încărcări.
    fn index_of(&mut self, a: &Action) -> usize {
        match self
            .actions
            .iter()
            .position(|x| x.name == a.name && x.kind == a.kind)
        {
            Some(i) => i,
            None => self.push(a.clone(), WallActionLoad::default()),
        }
    }
}

/// Vântul adus de sursă (acoperiș, peretele de sus). Nu are aceleași direcții ca vântul pe perete,
/// așa că nu intră ca acțiune separată: se adaugă fiecărei ipoteze de vânt pe perete.
#[derive(Default)]
struct SourceWind {
    /// Apăsarea maximă și ridicarea maximă pe talpa superioară [kN/m]
    down: f64,
    up: f64,
    /// Forța orizontală din planul peretelui de sus [kN] și brațul ei suplimentar, raportat la h
    h: f64,
    lever: f64,
}

pub(super) fn wall_actions(
    inp: &WallInput,
    h: f64,
    s: f64,
    notes: &mut Vec<String>,
) -> Result<WallActions, WallError> {
    let mut d = Draft {
        actions: inp.actions.clone(),
        loads: vec![WallActionLoad::default(); inp.actions.len()],
    };
    for l in &inp.top_loads {
        if let Some(x) = d.loads.get_mut(l.action) {
            x.q_top += l.value;
            x.q_top_uplift += l.value;
        }
    }
    let g_idx = match d.actions.iter().position(|a| a.kind.is_permanent()) {
        Some(i) => i,
        None => d.push(
            Action::new("G", ActionKind::Permanent),
            WallActionLoad::default(),
        ),
    };
    let wind_group = d
        .actions
        .iter()
        .find(|a| a.kind == ActionKind::Wind)
        .and_then(|a| a.exclusive_group.clone())
        .unwrap_or_else(|| "vânt".into());

    let (source, src_wind, src_spacing) = add_source(&mut d, inp, h, notes)?;
    let (floor_label, extra_labels) = add_floors(&mut d, inp)?;
    let mut wind_cases = add_wall_wind(&mut d, inp, h * s, &wind_group, &src_wind, notes);
    let facade = add_racking_forces(&mut d, inp, &wind_group, &src_wind);
    let Draft { actions, loads } = d;
    let mut source = source;

    // păstrăm doar acțiunile care încarcă peretele (plus G, pentru greutatea proprie)
    let used: Vec<usize> = (0..actions.len())
        .filter(|&i| {
            let l = &loads[i];
            i == g_idx
                || l.q_top.abs() > 1e-12
                || l.q_top_uplift.abs() > 1e-12
                || l.q_face.abs() > 1e-12
                || l.w.abs() > 1e-12
                || l.h.abs() > 1e-12
                || inp
                    .point_loads
                    .iter()
                    .flat_map(|p| p.values.iter())
                    .any(|v| v.action == i && v.value.abs() > 1e-12)
        })
        .collect();
    let remap = |i: usize| used.iter().position(|&u| u == i);
    let actions: Vec<Action> = used.iter().map(|&i| actions[i].clone()).collect();
    let loads: Vec<WallActionLoad> = used.iter().map(|&i| loads[i]).collect();
    let g_idx = remap(g_idx).expect("G se păstrează");
    for c in &mut wind_cases {
        c.action = remap(c.action).expect("acțiunea de vânt are încărcare");
    }
    let facade_action = facade.2.and_then(remap);
    if let Some(src) = &mut source {
        src.loads = src
            .loads
            .iter()
            .filter_map(|&(a, q)| remap(a).map(|b| (b, q)))
            .collect();
    }
    let na = actions.len();
    let combos = combinations::uls(&actions);
    // forțele concentrate pe acțiunile păstrate [kN]
    let point_values: Vec<Vec<f64>> = inp
        .point_loads
        .iter()
        .map(|pl| {
            let mut p = vec![0.0; na];
            for v in &pl.values {
                if let Some(b) = remap(v.action) {
                    p[b] += v.value;
                }
            }
            // vântul de pe structură lucrează odată cu cel de pe perete (cazurile adăugate mai sus)
            let down = pl
                .values
                .iter()
                .filter(|v| {
                    inp.actions
                        .get(v.action)
                        .is_some_and(|a| a.kind == ActionKind::Wind)
                })
                .map(|v| v.value)
                .fold(0.0, f64::max);
            for (b, &i) in used.iter().enumerate() {
                if i >= inp.actions.len() && actions[b].kind == ActionKind::Wind {
                    p[b] += down;
                }
            }
            p
        })
        .collect();

    Ok(WallActions {
        actions,
        loads,
        combos,
        g_idx,
        source,
        wind_cases,
        load_spacing: inp.load_spacing.or(src_spacing),
        facade: (facade.0, facade.1),
        facade_action,
        point_values,
        floor_label,
        extra_labels,
    })
}

/// Reacțiunile sursei (șarpantă, fermă, peretele de sus) pe acțiunile peretelui. Întoarce și
/// rezumatul sursei, vântul ei și distanța dintre căpriori / ferme.
fn add_source(
    d: &mut Draft,
    inp: &WallInput,
    h: f64,
    notes: &mut Vec<String>,
) -> Result<(Option<WallSourceSummary>, SourceWind, Option<f64>), WallError> {
    let Some(src) = &inp.source else {
        return Ok((None, SourceWind::default(), None));
    };
    let mut src_wind_down = 0.0_f64;
    let mut src_wind_up = 0.0_f64;
    let mut src_wind_h = 0.0_f64;
    let sl = source_loads(src, inp.length)?;
    let src_lever = sl.lever / h;
    let mut mapped = Vec::new();
    let mut thrust = 0.0_f64;
    for (k, a) in sl.actions.iter().enumerate() {
        let q = sl.q.get(k).copied().unwrap_or(0.0);
        let hr = sl.racking.get(k).copied().unwrap_or(0.0);
        thrust = thrust.max(sl.h.get(k).copied().unwrap_or(0.0));
        if a.kind == ActionKind::Wind {
            src_wind_down = src_wind_down.max(q);
            src_wind_up = src_wind_up.min(q);
            src_wind_h = src_wind_h.max(hr.abs());
            continue;
        }
        if q.abs() < 1e-12 && hr.abs() < 1e-12 {
            continue;
        }
        let idx = d.index_of(a);
        d.loads[idx].q_top += q;
        d.loads[idx].q_top_uplift += q;
        if inp.racking.enabled {
            d.loads[idx].h += hr;
            d.loads[idx].h_ot += hr * sl.lever / h;
        }
        mapped.push((idx, q));
    }
    let src_spacing = (sl.spacing > 0.0).then_some(sl.spacing);
    let source = WallSourceSummary {
        label: sl.label,
        spacing: sl.spacing,
        loads: mapped,
        wind_down: src_wind_down,
        wind_up: src_wind_up,
        thrust,
        wind_h: if inp.racking.enabled { src_wind_h } else { 0.0 },
    };
    if matches!(src, WallSource::Wall { .. }) {
        notes.push(
        "Peretele de sus se descarcă uniform pe lungime (încărcările lui + greutatea \
         proprie), ca încărcare continuă pe talpa superioară (montanții etajului cad \
         peste cei de jos); altfel dați distanța dintre încărcări. Forța orizontală din planul lui se adaugă \
         la partea superioară a acestui perete; la răsturnare ea lucrează cu brațul \
         h_jos + h_sus (ancorajul peretelui de sus se verifică la peretele de sus). \
         Planșeul intermediar se introduce ca încărcare pe talpa superioară."
            .into(),
    );
        if !inp.racking.enabled && src_wind_h > 0.0 {
            notes.push(
                "Peretele de sus are forță orizontală în plan, dar acest perete nu e marcat \
             ca preluând forțe orizontale."
                    .into(),
            );
        }
    }
    if thrust > 1e-6 {
        notes.push(format!(
            "Împingerea acoperișului ({thrust:.2} kN/m caracteristic, pe acțiunea maximă) se \
         preia de planșeu / centură la partea superioară a peretelui, nu de montanți."
        ));
    }
    let wind = SourceWind {
        down: src_wind_down,
        up: src_wind_up,
        h: src_wind_h,
        lever: src_lever,
    };
    Ok((Some(source), wind, src_spacing))
}

/// Planșeele: reacțiunea pe acțiuni, pe talpa superioară sau la fața peretelui. Întoarce numele
/// planșeului principal și ale celorlalte.
fn add_floors(d: &mut Draft, inp: &WallInput) -> Result<(Option<String>, Vec<String>), WallError> {
    let mut floor_label: Option<String> = None;
    let mut extra_labels: Vec<String> = Vec::new();
    for (k, fl) in inp.floor.iter().chain(inp.floors.iter()).enumerate() {
        let primary = k == 0 && inp.floor.is_some();
        let rs = match fl.support {
            Some(i) if i >= 1 && i < fl.floor.spans.len() => floor_support_reaction(&fl.floor, i),
            Some(i) => {
                return Err(WallError::Source(format!(
                    "planșeul are {} deschideri, nu are reazemul intermediar {i}",
                    fl.floor.spans.len()
                )))
            }
            None => floor_reaction(&fl.floor, fl.side == WallSide::Right),
        }
        .map_err(|e| WallError::Source(format!("planșeul: {e}")))?;
        for (a, q) in rs {
            if q.abs() < 1e-12 {
                continue;
            }
            let idx = d.index_of(&a);
            if primary && fl.at_face() {
                d.loads[idx].q_face += q;
            } else {
                d.loads[idx].q_top += q;
                d.loads[idx].q_top_uplift += q;
            }
        }
        if primary {
            floor_label = Some(fl.floor.name.clone());
        } else {
            extra_labels.push(fl.floor.name.clone());
        }
    }
    Ok((floor_label, extra_labels))
}

/// Vântul pe perete: o acțiune pe zonă (CR 1-1-4, A–E), în grupul exclusiv al vântului.
fn add_wall_wind(
    d: &mut Draft,
    inp: &WallInput,
    area: f64,
    wind_group: &str,
    src: &SourceWind,
    notes: &mut Vec<String>,
) -> Vec<WallWindCase> {
    let mut wind_cases = Vec::new();
    if !inp.auto_wind {
        return wind_cases;
    }
    let Some(site) = &inp.wind else {
        notes.push(
            "Vântul pe perete nu s-a calculat: lipsesc datele de vânt ale proiectului.".into(),
        );
        return wind_cases;
    };
    let zones: Vec<WallZoneWind> = match inp.wind_zone {
        Some(z) => {
            let r = wc_loads::wall_wind::wall_h_over_d(site);
            vec![r
                .iter()
                .map(|&r| wall_wind(site, z, r, area))
                .max_by(|a, b| a.w.abs().total_cmp(&b.w.abs()))
                .expect("h/d")]
        }
        None => wall_wind_zones(site, area),
    };
    for w in zones {
        let action = d.push(
            Action::new(&format!("W perete {:?}", w.zone), ActionKind::Wind).in_group(wind_group),
            WallActionLoad {
                q_top: src.down,
                q_top_uplift: src.up,
                w: w.w,
                ..Default::default()
            },
        );
        wind_cases.push(WallWindCase { wind: w, action });
    }
    wind_cases
}

/// Forțele orizontale din planul peretelui (diafragmă): cele date pe acțiuni, seismul global și
/// vântul pe fațadă. Întoarce presiunea pe fațadă, forța din vânt și acțiunea ei.
fn add_racking_forces(
    d: &mut Draft,
    inp: &WallInput,
    wind_group: &str,
    src: &SourceWind,
) -> (f64, f64, Option<usize>) {
    if !inp.racking.enabled {
        return (0.0, 0.0, None);
    }
    for f in &inp.racking.forces {
        if let Some(x) = d.loads.get_mut(f.action) {
            x.h += f.value;
        }
    }
    if inp.racking.seismic_force.abs() > 1e-9 {
        for (name, sign) in [("AE+", 1.0), ("AE−", -1.0)] {
            d.push(
                Action::new(name, ActionKind::Seismic).in_group("seism global"),
                WallActionLoad {
                    h: sign * inp.racking.seismic_force.abs(),
                    ..Default::default()
                },
            );
        }
    }
    let p = inp.wind.as_ref().map(facade_pressure).unwrap_or(0.0);
    // vântul pe fațada acestui nivel + forța din planul peretelui de sus
    let force = p * inp.racking.facade_area + src.h + inp.racking.wind_force.abs();
    if force <= 0.0 {
        return (0.0, 0.0, None);
    }
    let action = d.push(
        Action::new("W ∥ perete", ActionKind::Wind).in_group(wind_group),
        WallActionLoad {
            q_top: src.down,
            q_top_uplift: src.up,
            h: force,
            h_ot: src.h * src.lever,
            ..Default::default()
        },
    );
    (p, force, Some(action))
}
