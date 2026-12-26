//! Încărcările fermei: ce primește fiecare bară (învelitoare, tavan, zăpadă, vânt, seism,
//! încărcările utilizatorului, greutatea proprie), adus la un caz de încărcare pe fiecare acțiune.

use wc_actions::lookup::{kind_or_add, position_named};
use wc_actions::{Action, ActionKind};
use wc_common::units::{kn, m};
use wc_statics::{BeamModel, LoadCase, LoadDirection, MemberLoad, SupportKind};
use wc_truss::{Role, TrussLayout};

use crate::beam_analysis::{
    prepare_beam, self_weight_of, AnalysisError, BeamAnalysisInput, BeamElement, ElementLoad,
    LoadSpec, SeismicDetail, SlsOptions, SnowDetail,
};
use crate::roof::pair::mirror_load;
use crate::roof::RafterWindCase;

use super::*;

/// Încărcările fermei, gata de calculul static.
pub(super) struct TrussLoads {
    /// Acțiunile care încarcă efectiv ferma.
    pub actions: Vec<Action>,
    /// Cazul de încărcare al fiecărei acțiuni, în aceeași ordine.
    pub cases: Vec<LoadCase>,
    pub wind_cases: Vec<RafterWindCase>,
    pub snow: Vec<SnowDetail>,
    pub seismic: Option<SeismicDetail>,
    /// Greutatea proprie a tuturor barelor [kN].
    pub self_weight: f64,
}

/// Strânge toate încărcările fermei și le aduce la câte un caz de încărcare pe acțiune.
pub(super) fn truss_loads(
    inp: &TrussInput,
    t: &TrussLayout,
) -> Result<TrussLoads, TrussAnalysisError> {
    let mut actions = inp.actions.clone();
    let g_idx = kind_or_add(&mut actions, ActionKind::Permanent, "G");
    for (i, l) in inp.top_loads.iter().chain(&inp.bottom_loads).enumerate() {
        if l.action >= actions.len() {
            return Err(AnalysisError::BadAction { load: i }.into());
        }
    }
    let (per_bar, mut wind_cases) = bar_loads(inp, t, g_idx, &mut actions)?;
    add_seismic_actions(inp, &mut actions);
    let n_act = actions.len();
    let (mut lcs, snow, seismic) = load_cases(inp, t, &actions, per_bar)?;
    let self_weight = add_self_weight(inp, t, &mut lcs[g_idx]);

    // doar acțiunile care încarcă efectiv ferma
    let used: Vec<usize> = (0..n_act)
        .filter(|&a| lcs[a].member_loads.iter().any(|(_, l)| is_nonzero(l)))
        .collect();
    let remap = |i: Option<usize>| i.and_then(|i| used.iter().position(|&u| u == i));
    for c in &mut wind_cases {
        c.action_pressure = remap(c.action_pressure);
        c.action_suction = remap(c.action_suction);
        c.actions_mixed = c
            .actions_mixed
            .iter()
            .filter_map(|&a| remap(Some(a)))
            .collect();
    }
    let actions: Vec<Action> = used.iter().map(|&a| actions[a].clone()).collect();
    let mut lcs: Vec<LoadCase> = used.iter().map(|&a| lcs[a].clone()).collect();
    align_stations(&mut lcs);
    Ok(TrussLoads {
        actions,
        cases: lcs,
        wind_cases,
        snow,
        seismic,
        self_weight,
    })
}

/// Încărcările fiecărei bare, așa cum le-ar primi o grindă: permanente, ale utilizatorului,
/// vânt și zăpadă. Întoarce și cazurile de vânt puse automat.
fn bar_loads(
    inp: &TrussInput,
    t: &TrussLayout,
    g_idx: usize,
    actions: &mut Vec<Action>,
) -> Result<(Vec<Vec<ElementLoad>>, Vec<RafterWindCase>), TrussAnalysisError> {
    let roof = t.is_roof();
    let nb = t.bars.len();
    let x_ref = t.nodes[t.supports[0].node][0];
    let ridge = ridge_x(t);
    let has_span = |b: &usize| (bar_x(t, *b).1 - bar_x(t, *b).0).abs() > 1e-6;
    let of_role = |r: Role| -> Vec<usize> {
        (0..nb)
            .filter(|&b| t.bars[b].role == r)
            .filter(has_span)
            .collect()
    };
    let top = of_role(Role::TopChord);
    let bottom: Vec<usize> = t.bottom.iter().copied().filter(has_span).collect();
    let collar = of_role(Role::Collar);
    // (bara, pe apa din stânga)
    let top_sides: Vec<(usize, bool)> = top
        .iter()
        .map(|&b| {
            let (a, c) = bar_x(t, b);
            (b, (a + c) / 2.0 < ridge)
        })
        .collect();

    let mut per_bar: Vec<Vec<ElementLoad>> = vec![Vec::new(); nb];
    let area = |value: f64| ElementLoad {
        action: g_idx,
        load: LoadSpec::Area {
            value,
            direction: LoadDirection::GravityLength,
        },
    };
    if inp.roof_dead_load != 0.0 {
        for &b in &top {
            per_bar[b].push(area(inp.roof_dead_load));
        }
    }
    // tavanul: pe clește (mansardă) sau pe talpa inferioară
    if inp.ceiling_dead_load != 0.0 {
        for &b in if collar.is_empty() { &bottom } else { &collar } {
            per_bar[b].push(area(inp.ceiling_dead_load));
        }
    }
    distribute(&inp.top_loads, t, &top, x_ref, &mut per_bar);
    distribute(&inp.bottom_loads, t, &bottom, x_ref, &mut per_bar);
    let manual_snow = inp
        .top_loads
        .iter()
        .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
    let manual_wind = inp
        .top_loads
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Wind);
    let mut wind_cases = Vec::new();
    if roof && inp.auto_wind && !manual_wind {
        wind_cases = truss_wind(inp.wind, inp.spacing, t, &top_sides, actions, &mut per_bar)?;
    }
    if inp.auto_snow && !manual_snow {
        auto_snow(t, roof, &top_sides, actions, &mut per_bar);
    }
    snow_slopes(t, &mut per_bar);
    Ok((per_bar, wind_cases))
}

/// Zăpada pusă automat pe talpa superioară: (i) μ1 pe toată talpa; la acoperișul în pantă și
/// (ii): 0,5·μ1 pe apa din stânga.
fn auto_snow(
    t: &TrussLayout,
    roof: bool,
    top_sides: &[(usize, bool)],
    actions: &mut Vec<Action>,
    per_bar: &mut [Vec<ElementLoad>],
) {
    let si = kind_or_add(actions, ActionKind::Snow, "S");
    let sii = roof.then(|| {
        let group = actions[si]
            .exclusive_group
            .clone()
            .unwrap_or_else(|| "zăpadă".into());
        actions[si].exclusive_group = Some(group);
        let s2 = actions[si].clone();
        actions.push(Action {
            name: format!("{} (ii)", s2.name),
            ..s2
        });
        actions.len() - 1
    });
    for &(b, left) in top_sides {
        let snow = |action, factor| ElementLoad {
            action,
            load: LoadSpec::Snow {
                alpha_deg: Some(t.bar_slope_deg(b)),
                factor,
            },
        };
        per_bar[b].push(snow(si, 1.0));
        if let Some(sii) = sii {
            per_bar[b].push(snow(sii, if left { 0.5 } else { 1.0 }));
        }
    }
}

/// Zăpada dată de utilizator fără unghi ia panta barei pe care stă.
fn snow_slopes(t: &TrussLayout, per_bar: &mut [Vec<ElementLoad>]) {
    for (b, list) in per_bar.iter_mut().enumerate() {
        for l in list.iter_mut() {
            if let LoadSpec::Snow {
                alpha_deg: ref mut a @ None,
                ..
            } = l.load
            {
                *a = Some(t.bar_slope_deg(b));
            }
        }
    }
}

/// Seismul: două acțiuni AE+ / AE− în lista fermei (barele le preiau prin nume).
fn add_seismic_actions(inp: &TrussInput, actions: &mut Vec<Action>) {
    if inp.seismic.is_some() {
        for name in ["AE+", "AE−"] {
            if actions
                .iter()
                .filter(|a| a.kind == ActionKind::Seismic)
                .count()
                < 2
            {
                actions.push(Action::new(name, ActionKind::Seismic).in_group("seism"));
            }
        }
    }
}

/// Cazurile de încărcare pe acțiuni, cu detaliile de zăpadă și de seism ale tălpii superioare.
type Cases = (Vec<LoadCase>, Vec<SnowDetail>, Option<SeismicDetail>);

/// Aduce încărcările barelor la cazuri de încărcare pe acțiuni. Fiecare bară încărcată este o
/// grindă pe două reazeme, orientată spre +x (oglindită dacă bara e desenată de la dreapta la
/// stânga). Întoarce și detaliile de zăpadă și de seism ale tălpii superioare.
fn load_cases(
    inp: &TrussInput,
    t: &TrussLayout,
    actions: &[Action],
    per_bar: Vec<Vec<ElementLoad>>,
) -> Result<Cases, TrussAnalysisError> {
    let mut lcs: Vec<LoadCase> = vec![LoadCase::default(); actions.len()];
    let mut snow = Vec::new();
    let mut seismic = None;
    for (b, loads) in per_bar.into_iter().enumerate() {
        if loads.is_empty() {
            continue;
        }
        let bar = &t.bars[b];
        let (pi, pj) = (t.nodes[bar.i], t.nodes[bar.j]);
        let mirrored = pj[0] < pi[0];
        let dz = if mirrored {
            pi[1] - pj[1]
        } else {
            pj[1] - pi[1]
        };
        let proj = (pj[0] - pi[0]).abs();
        let beam = BeamModel {
            supports: vec![SupportKind::Pinned; 2],
            spans: vec![m(proj)],
            cantilever_left: None,
            cantilever_right: None,
            slope_deg: dz.atan2(proj).to_degrees(),
            hinges: vec![],
        };
        let prep = prepare_beam(&BeamAnalysisInput {
            element: BeamElement {
                wall_wind: None,
                snow_drift: None,
                fire: None,
                name: format!("{} · {}", inp.name, bar.name),
                member: inp.members.of(bar.role).clone(),
                beam: beam.clone(),
                tributary_width: Some(m(inp.spacing)),
                self_weight: false,
                auto_snow: false,
                auto_wind: None,
                auto_seismic: inp.seismic.is_some(),
                loads,
                sls: SlsOptions {
                    category: inp.sls_category,
                    provisional: false,
                    precamber: m(0.0),
                },
                panel: None,
                deck: None,
            },
            actions: actions.to_vec(),
            snow: inp.snow,
            wind: inp.wind,
            seismic: inp.seismic,
        })?;
        if snow.is_empty() && bar.role == Role::TopChord {
            snow = prep.snow.clone();
        }
        if seismic.is_none() && bar.role == Role::TopChord {
            seismic = prep.seismic;
        }
        for (la, a) in prep.actions.iter().enumerate() {
            let ga =
                position_named(actions, &a.name).expect("acțiunile barei vin din lista fermei");
            let lc = beam.load_case(&prep.per_action[la])?;
            for (_, ld) in lc.member_loads {
                let ld = if mirrored { mirror_load(ld) } else { ld };
                lcs[ga].member_loads.push((b, ld));
            }
        }
    }
    Ok((lcs, snow, seismic))
}

/// Pune greutatea proprie a barelor în cazul permanent și întoarce totalul ei [kN].
fn add_self_weight(inp: &TrussInput, t: &TrussLayout, g_case: &mut LoadCase) -> f64 {
    let mut self_weight = 0.0;
    for (bi, b) in t.bars.iter().enumerate() {
        let q = self_weight_of(inp.members.of(b.role));
        self_weight += wc_common::units::in_kn_per_m(q) * t.bar_length(bi);
        g_case
            .member_loads
            .push((bi, MemberLoad::uniform(q, LoadDirection::GravityLength)));
    }
    self_weight
}

/// Aceleași puncte de divizare a barelor în toate cazurile, ca stațiile să se poată suprapune.
fn align_stations(lcs: &mut [LoadCase]) {
    let mut cuts: Vec<(usize, f64)> = Vec::new();
    for lc in lcs.iter() {
        for (bi, l) in &lc.member_loads {
            match *l {
                MemberLoad::Point { at, .. } => cuts.push((*bi, at.value)),
                MemberLoad::Distributed { a, b, .. } => {
                    cuts.push((*bi, a.value));
                    if let Some(b) = b {
                        cuts.push((*bi, b.value));
                    }
                }
            }
        }
    }
    cuts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    cuts.dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9);
    for lc in lcs.iter_mut() {
        for &(bi, x) in &cuts {
            lc.member_loads.push((
                bi,
                MemberLoad::Point {
                    force: kn(0.0),
                    at: m(x),
                    direction: LoadDirection::GravityLength,
                },
            ));
        }
    }
}
