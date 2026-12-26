//! Vântul pe căpriori: pozițiile căpriorului pe acoperiș (zonele F–J, respectiv F–N la patru
//! ape), fâșiile de presiune și ipotezele de încărcare; zăpada pe perechea de căpriori.

use crate::beam_analysis::{AnalysisError, ElementLoad, LoadSpec};
use serde::{Deserialize, Serialize};
use wc_actions::{Action, ActionKind};
use wc_common::units::in_m;
use wc_loads::wall_wind::{soffit_cpe, soffit_used, WallZone};
use wc_loads::wind::{
    duopitch_wind_90, hipped_wind, roof_wind, RoofWind, RoofZone, WindRoof, WindSite,
};
use wc_statics::{BeamModel, LoadDirection};

use super::*;

/// O porțiune a căpriorului într-o zonă de vânt (x pe orizontală, de la capătul streașinii).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindStrip {
    pub zone: RoofZone,
    pub x1: f64,
    pub x2: f64,
    pub wind: RoofWind,
    /// [kN/m] presiune (≥ 0) și suctiune (≤ 0), perpendicular pe căprior
    pub q_pressure: f64,
    pub q_suction: f64,
}

/// Vântul pe fața de jos a streașinii, într-o ipoteză de vânt: presiunea zonei de perete alăturate
/// în locul celei interioare (CR 1-1-4 4.2.1(4)). La ridicare, sucțiunea de sub streașină (favorabilă)
/// nu se ia în calcul.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EaveWind {
    pub zone: WallZone,
    pub cpe: f64,
    /// Lățimea streașinii, pe orizontală [m]
    pub width: f64,
    /// Ce se adaugă pe streașină la presiune și la suctiune, peste zonele de pe acoperiș [kN/m]
    /// (negativ = ridică)
    pub q_pressure: f64,
    pub q_suction: f64,
}

impl EaveWind {
    /// `roof` = zona acoperișului de la streașină; `w` = distanța dintre elemente [m]
    pub(crate) fn new(
        site: &WindSite,
        theta: u16,
        roof: RoofZone,
        area: f64,
        width: f64,
        w: f64,
    ) -> Option<Self> {
        if width.is_nan() || width <= 1e-6 {
            return None;
        }
        let (zone, cpe) = soffit_cpe(site, theta, roof, area);
        let (cpi_p, cpi_s) = site.cpi();
        let q = |cpi: f64, uplift| site.design_qp() * (cpi - soffit_used(cpe, uplift)) * w;
        Some(Self {
            zone,
            cpe,
            width,
            // la θ = 90° nu există ipoteza de presiune
            q_pressure: if theta == 90 { 0.0 } else { q(cpi_p, false) },
            q_suction: q(cpi_s, true),
        })
    }
    /// Ce se adaugă în ipoteza mixtă, pentru o presiune interioară dată [kN/m]
    pub(crate) fn q(&self, site: &WindSite, cpi: f64, w: f64) -> f64 {
        site.design_qp() * (cpi - soffit_used(self.cpe, cpi >= 0.0)) * w
    }
    fn load(&self, action: usize, q: f64) -> ElementLoad {
        ElementLoad {
            action,
            load: LoadSpec::LineRange {
                value: q,
                value_end: None,
                x1: 0.0,
                x2: self.width,
                direction: LoadDirection::Perpendicular,
            },
        }
    }
}

/// O ipoteză de vânt pe căprior: o poziție pe acoperiș, cu zonele ei pe porțiuni.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RafterWindCase {
    /// Cod scurt, folosit în numele acțiunilor (ex. „0°/F”)
    pub code: String,
    /// Unde e căpriorul pe acoperiș
    pub label: String,
    /// Direcția vântului față de normala la coamă: 0 sau 90 [°]
    pub theta: u16,
    pub strips: Vec<WindStrip>,
    /// Indexurile acțiunilor în `rafter.actions` (`None` dacă ipoteza nu are încărcare)
    pub action_pressure: Option<usize>,
    pub action_suction: Option<usize>,
    /// La perechea de căpriori: zonele pe apa din dreapta (în coordonatele ei, de la streașină)
    #[serde(default)]
    pub strips_right: Vec<WindStrip>,
    /// La perechea de căpriori: ipotezele mixte (presiune pe apa expusă, suctiune pe cealaltă),
    /// câte una pentru fiecare cpi
    #[serde(default)]
    pub actions_mixed: Vec<usize>,
    /// Vântul pe fața de jos a streașinii (la pereche, și pe apa din dreapta)
    #[serde(default)]
    pub eave: Option<EaveWind>,
    #[serde(default)]
    pub eave_right: Option<EaveWind>,
}

/// Lățimea fâșiilor folosite (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindStripWidths {
    /// e pentru θ = 0° și θ = 90° [m]
    pub e0: f64,
    pub e90: f64,
}

type Layout = (&'static str, &'static str, u16, Vec<(RoofZone, f64, f64)>);

/// Pozițiile căpriorului pe acoperiș (Fig. 4.8). Cu dimensiunile clădirii: zonele pe fâșii
/// (θ = 0° și 90°); fără ele: fiecare zonă θ = 0° pe tot căpriorul (acoperitor).
fn rafter_layouts(e: Option<(f64, f64)>, l: f64) -> Vec<Layout> {
    use RoofZone::*;
    match e {
        Some((e0, e90)) => {
            let s0 = (e0 / 10.0).min(l);
            let f90 = (e90 / 4.0).min(l);
            vec![
                (
                    "0°/F",
                    "θ = 0°, apa expusă, lângă fronton (F pe e/10 la streașină, apoi H)",
                    0,
                    vec![(F, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/G",
                    "θ = 0°, apa expusă, curent (G pe e/10 la streașină, apoi H)",
                    0,
                    vec![(G, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/IJ",
                    "θ = 0°, apa neexpusă (I, apoi J pe e/10 la coamă)",
                    0,
                    vec![(I, 0.0, l - s0), (J, l - s0, l)],
                ),
                (
                    "90°/FG",
                    "θ = 90°, lângă fronton, pe e/10 (F pe e/4 de la streașină, apoi G)",
                    90,
                    vec![(F, 0.0, f90), (G, f90, l)],
                ),
                (
                    "90°/H",
                    "θ = 90°, între e/10 și e/2 de la fronton (H)",
                    90,
                    vec![(H, 0.0, l)],
                ),
                (
                    "90°/I",
                    "θ = 90°, mai departe de e/2 (I)",
                    90,
                    vec![(I, 0.0, l)],
                ),
            ]
        }
        None => [(F, "F"), (G, "G"), (H, "H"), (I, "I"), (J, "J")]
            .into_iter()
            .map(|(z, c)| -> Layout {
                (
                    c,
                    "θ = 0°, zona pe tot căpriorul (fără dimensiunile clădirii)",
                    0,
                    vec![(z, 0.0, l)],
                )
            })
            .collect(),
    }
}

/// Pozițiile pe o apă a acoperișului în patru ape (Fig. 4.9): θ = 0° = vântul bate pe apa
/// aceasta sau pe cea opusă (panta proprie), θ = 90° = vântul bate pe apele perpendiculare, apa
/// aceasta e laterală (zonele K, L, M, N, cu panta acelor ape). Pe apa sub vânt, fâșia J se ia
/// pe rând la coamă și la streașină (acoperitor). Zonele laterale se iau pe tot elementul.
fn hipped_layouts(e: Option<(f64, f64)>, l: f64, near_hip: bool) -> Vec<Layout> {
    use RoofZone::*;
    let mut v: Vec<Layout> = match e {
        Some((e0, _)) => {
            let s0 = (e0 / 10.0).min(l);
            vec![
                (
                    "0°/F",
                    "4 ape, apa din vânt lângă colț (F pe e/10 la streașină, apoi H)",
                    0,
                    vec![(F, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/G",
                    "4 ape, apa din vânt, curent (G pe e/10 la streașină, apoi H)",
                    0,
                    vec![(G, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/IK",
                    "4 ape, apa sub vânt (I, apoi K pe e/10 lângă coamă)",
                    0,
                    vec![(I, 0.0, l - s0), (K, l - s0, l)],
                ),
            ]
        }
        None => [
            (F, "0°/F"),
            (G, "0°/G"),
            (H, "0°/H"),
            (I, "0°/I"),
            (K, "0°/K"),
        ]
        .into_iter()
        .map(|(z, c)| -> Layout {
            (
                c,
                "4 ape, zona pe tot elementul (fără dimensiunile clădirii)",
                0,
                vec![(z, 0.0, l)],
            )
        })
        .collect(),
    };
    let side: &[(RoofZone, &'static str, &'static str)] = &[
        (M, "90°/M", "4 ape, apă laterală, spre capătul din vânt (M)"),
        (N, "90°/N", "4 ape, apă laterală, curent (N)"),
    ];
    for &(z, c, lbl) in side {
        v.push((c, lbl, 90, vec![(z, 0.0, l)]));
    }
    // lângă căpriorii de colț: fâșiile de e/10 de lângă muchie (L din vânt, J sub vânt), cu panta
    // apei proprii (apa sub vânt) sau a apei perpendiculare (apă laterală)
    if near_hip {
        v.push((
            "90°/L",
            "4 ape, apă laterală, fâșia de lângă căpriorul de colț din vânt (L)",
            90,
            vec![(L, 0.0, l)],
        ));
        v.push((
            "0°/J",
            "4 ape, apa sub vânt, fâșia de lângă căpriorul de colț (J)",
            0,
            vec![(J, 0.0, l)],
        ));
        v.push((
            "90°/J",
            "4 ape, apă laterală, fâșia de lângă căpriorul de colț de sub vânt (J)",
            90,
            vec![(J, 0.0, l)],
        ));
    }
    v
}

/// Vântul pe o zonă: în patru ape cu Tabel 4.5 (panta apei din vânt), altfel în două ape.
fn zone_wind(
    site: &WindSite,
    hipped: Option<HippedFace>,
    theta: u16,
    zone: RoofZone,
    alpha: f64,
    area: f64,
) -> Result<RoofWind, RoofError> {
    Ok(match hipped {
        Some(h) => hipped_wind(
            site,
            zone,
            if theta == 90 {
                h.other_slope_deg
            } else {
                alpha
            },
            area,
        ),
        None if theta == 90 => {
            duopitch_wind_90(site, zone, alpha, area).map_err(AnalysisError::Wind)?
        }
        None => {
            roof_wind(site, WindRoof::Duopitch, zone, alpha, area).map_err(AnalysisError::Wind)?
        }
    })
}

/// Adaugă pe căprior toate ipotezele de vânt (acoperiș în două ape) ca acțiuni din același grup
/// exclusiv. Acțiunile de vânt din proiect se refolosesc (redenumite), restul se adaugă.
pub(crate) fn rafter_wind_cases(
    inp: &PurlinRoofInput,
    beam: &BeamModel,
    actions: &mut Vec<Action>,
    loads: &mut Vec<ElementLoad>,
) -> Result<(Vec<RafterWindCase>, Option<WindStripWidths>), RoofError> {
    let site = inp
        .wind
        .ok_or(RoofError::Analysis(AnalysisError::MissingWindSite))?;
    let w = inp.geometry.rafter_spacing;
    let parts = beam.parts();
    let length: f64 = parts.iter().map(|p| in_m(p.length)).sum();
    let total_x: f64 = parts.iter().map(|p| in_m(p.projected)).sum();
    let area = length * w;
    let alpha = beam.slope_deg;
    let e = site.e_lengths();
    let group = actions
        .iter()
        .find(|a| a.kind == ActionKind::Wind)
        .and_then(|a| a.exclusive_group.clone())
        .unwrap_or_else(|| "vânt".into());
    let mut free: std::collections::VecDeque<usize> = actions
        .iter()
        .enumerate()
        .filter(|(_, a)| a.kind == ActionKind::Wind)
        .map(|(i, _)| i)
        .collect();
    let mut take = |name: String, actions: &mut Vec<Action>| -> usize {
        match free.pop_front() {
            Some(i) => {
                actions[i].name = name;
                actions[i].exclusive_group = Some(group.clone());
                i
            }
            None => {
                actions.push(Action::new(&name, ActionKind::Wind).in_group(&group));
                actions.len() - 1
            }
        }
    };
    let mut out = Vec::new();
    let layouts = match inp.hipped_wind {
        Some(h) => hipped_layouts(e, total_x, h.near_hip),
        None => rafter_layouts(e, total_x),
    };
    for (code, label, theta, zones) in layouts {
        let mut strips = Vec::new();
        for (zone, x1, x2) in zones {
            if x2 - x1 <= 1e-6 {
                continue;
            }
            let rw = zone_wind(&site, inp.hipped_wind, theta, zone, alpha, area)?;
            strips.push(WindStrip {
                zone,
                x1,
                x2,
                wind: rw,
                // la θ = 90° tabelul are doar suctiune
                q_pressure: if theta == 90 { 0.0 } else { rw.w_pressure * w },
                q_suction: rw.w_suction * w,
            });
        }
        let eave = strips
            .first()
            .and_then(|s| EaveWind::new(&site, theta, s.zone, area, inp.geometry.overhang, w));
        // `lone` = ce e pe streașină când pe acoperiș nu e nimic (cpe = 0 la suctiune)
        let mut action_for = |sign: &str,
                              q: fn(&WindStrip) -> f64,
                              under: f64,
                              lone: bool,
                              actions: &mut Vec<Action>| {
            if strips.iter().all(|s| q(s) == 0.0) && !(lone && under != 0.0) {
                return None;
            }
            let a = take(format!("W{sign} {code}"), actions);
            for s in &strips {
                if q(s) != 0.0 {
                    loads.push(ElementLoad {
                        action: a,
                        load: LoadSpec::LineRange {
                            value: q(s),
                            value_end: None,
                            x1: s.x1,
                            x2: s.x2,
                            direction: LoadDirection::Perpendicular,
                        },
                    });
                }
            }
            if let (Some(e), true) = (&eave, under != 0.0) {
                loads.push(e.load(a, under));
            }
            Some(a)
        };
        let (up, us) = eave.map_or((0.0, 0.0), |e| (e.q_pressure, e.q_suction));
        let ap = action_for("+", |s| s.q_pressure, up, false, actions);
        let asu = action_for("−", |s| s.q_suction, us, true, actions);
        out.push(RafterWindCase {
            code: code.into(),
            label: label.into(),
            theta,
            strips,
            // indexuri în lista de intrare; se trec pe lista căpriorului după analiză
            action_pressure: ap,
            action_suction: asu,
            strips_right: vec![],
            actions_mixed: vec![],
            eave,
            eave_right: None,
        });
    }
    Ok((out, e.map(|(e0, e90)| WindStripWidths { e0, e90 })))
}

/// Zăpada pe un acoperiș în două ape calculat împreună (pereche de căpriori, fermă):
/// (i) μ1 pe ambele ape; (ii) 0,5·μ1 pe apa din stânga și μ1 pe cea din dreapta, ca acțiuni
/// exclusive. Întoarce indexurile acțiunilor (i) și (ii).
pub(crate) fn pair_snow(
    actions: &mut Vec<Action>,
    loads_l: &mut Vec<ElementLoad>,
    loads_r: &mut Vec<ElementLoad>,
) -> (usize, usize) {
    let si = match actions.iter().position(|a| a.kind == ActionKind::Snow) {
        Some(i) => i,
        None => {
            actions.push(Action::new("S", ActionKind::Snow));
            actions.len() - 1
        }
    };
    let group = actions[si]
        .exclusive_group
        .clone()
        .unwrap_or_else(|| "zăpadă".into());
    actions[si].exclusive_group = Some(group.clone());
    let s2 = actions[si].clone();
    actions.push(Action {
        name: format!("{} (ii)", s2.name),
        ..s2
    });
    let sii = actions.len() - 1;
    let snow = |action, factor| ElementLoad {
        action,
        load: LoadSpec::Snow {
            alpha_deg: None,
            factor,
        },
    };
    loads_l.push(snow(si, 1.0));
    loads_l.push(snow(sii, 0.5));
    loads_r.push(snow(si, 1.0));
    loads_r.push(snow(sii, 1.0));
    (si, sii)
}

/// Ipotezele de vânt pe perechea de căpriori (vântul bate din stânga). Pe fiecare ipoteză:
/// apa din stânga (expusă) și apa din dreapta, fiecare cu zonele ei, ca acțiuni din același grup
/// exclusiv: presiune, suctiune și, la θ = 0°, presiune pe apa expusă + suctiune pe cealaltă.
/// `w` = distanța dintre elementele încărcate (căpriori, ferme) [m], `overhang` = streașina [m].
#[allow(clippy::too_many_arguments)]
pub(crate) fn pair_wind_cases(
    site: Option<WindSite>,
    hipped: Option<HippedFace>,
    w: f64,
    overhang: f64,
    beam: &BeamModel,
    actions: &mut Vec<Action>,
    loads_l: &mut Vec<ElementLoad>,
    loads_r: &mut Vec<ElementLoad>,
) -> Result<(Vec<RafterWindCase>, Option<WindStripWidths>), RoofError> {
    use RoofZone::*;
    let site = site.ok_or(RoofError::Analysis(AnalysisError::MissingWindSite))?;
    let parts = beam.parts();
    let length: f64 = parts.iter().map(|p| in_m(p.length)).sum();
    let l: f64 = parts.iter().map(|p| in_m(p.projected)).sum();
    let area = length * w;
    let alpha = beam.slope_deg;
    let e = site.e_lengths();
    type Z = Vec<(RoofZone, f64, f64)>;
    let cases: Vec<(String, String, u16, Z, Z)> = match e {
        Some((e0, e90)) => {
            let s0 = (e0 / 10.0).min(l);
            let f90 = (e90 / 4.0).min(l);
            let lee: Z = vec![(I, 0.0, l - s0), (J, l - s0, l)];
            vec![
                ("0°/F".into(), "θ = 0°, lângă fronton: stânga F + H, dreapta I + J".into(), 0, vec![(F, 0.0, s0), (H, s0, l)], lee.clone()),
                ("0°/G".into(), "θ = 0°, curent: stânga G + H, dreapta I + J".into(), 0, vec![(G, 0.0, s0), (H, s0, l)], lee),
                ("90°/FG".into(), "θ = 90°, lângă fronton: F + G pe ambele ape".into(), 90, vec![(F, 0.0, f90), (G, f90, l)], vec![(F, 0.0, f90), (G, f90, l)]),
                ("90°/H".into(), "θ = 90°, între e/10 și e/2: H pe ambele ape".into(), 90, vec![(H, 0.0, l)], vec![(H, 0.0, l)]),
                ("90°/I".into(), "θ = 90°, mai departe de e/2: I pe ambele ape".into(), 90, vec![(I, 0.0, l)], vec![(I, 0.0, l)]),
            ]
        }
        None => [F, G, H]
            .into_iter()
            .map(|z| {
                (
                    format!("{z:?}"),
                    format!("θ = 0°, stânga {z:?}, dreapta J, pe tot căpriorul (fără dimensiunile clădirii)"),
                    0,
                    vec![(z, 0.0, l)],
                    vec![(J, 0.0, l)],
                )
            })
            .collect(),
    };
    // în patru ape (Tabel 4.5, Fig. 4.9): pe apa sub vânt, I și fâșia K lângă coamă; la θ = 90°
    // ambele ape sunt laterale (M, N pe tot căpriorul)
    let cases: Vec<(String, String, u16, Z, Z)> = if hipped.is_some() {
        let mut c: Vec<(String, String, u16, Z, Z)> = cases
            .into_iter()
            .filter(|c| c.2 == 0)
            .map(|mut c| {
                c.1 = format!("4 ape, {}", c.1.replace("I + J", "I + K"));
                for z in c.4.iter_mut() {
                    if z.0 == J {
                        z.0 = K;
                    }
                }
                c
            })
            .collect();
        for z in [M, N] {
            c.push((
                format!("90°/{z:?}"),
                format!("4 ape, ambele ape laterale ({z:?})"),
                90,
                vec![(z, 0.0, l)],
                vec![(z, 0.0, l)],
            ));
        }
        c
    } else {
        cases
    };
    let group = actions
        .iter()
        .find(|a| a.kind == ActionKind::Wind)
        .and_then(|a| a.exclusive_group.clone())
        .unwrap_or_else(|| "vânt".into());
    let mut free: std::collections::VecDeque<usize> = actions
        .iter()
        .enumerate()
        .filter(|(_, a)| a.kind == ActionKind::Wind)
        .map(|(i, _)| i)
        .collect();
    let mut take = |name: String, actions: &mut Vec<Action>| -> usize {
        match free.pop_front() {
            Some(i) => {
                actions[i].name = name;
                actions[i].exclusive_group = Some(group.clone());
                i
            }
            None => {
                actions.push(Action::new(&name, ActionKind::Wind).in_group(&group));
                actions.len() - 1
            }
        }
    };
    let strips = |theta: u16, zones: &Z| -> Result<Vec<WindStrip>, RoofError> {
        let mut out = Vec::new();
        for &(zone, x1, x2) in zones {
            if x2 - x1 <= 1e-6 {
                continue;
            }
            let rw = zone_wind(&site, hipped, theta, zone, alpha, area)?;
            out.push(WindStrip {
                zone,
                x1,
                x2,
                wind: rw,
                q_pressure: if theta == 90 { 0.0 } else { rw.w_pressure * w },
                q_suction: rw.w_suction * w,
            });
        }
        Ok(out)
    };
    let push = |loads: &mut Vec<ElementLoad>, a: usize, s: &WindStrip, q: f64| {
        if q != 0.0 {
            loads.push(ElementLoad {
                action: a,
                load: LoadSpec::LineRange {
                    value: q,
                    value_end: None,
                    x1: s.x1,
                    x2: s.x2,
                    direction: LoadDirection::Perpendicular,
                },
            });
        }
    };
    let (cpi_p, cpi_s) = site.cpi();
    let mut out = Vec::new();
    for (code, label, theta, zl, zr) in cases {
        let sl = strips(theta, &zl)?;
        let sr = strips(theta, &zr)?;
        let under = |s: &[WindStrip]| {
            s.first()
                .and_then(|s| EaveWind::new(&site, theta, s.zone, area, overhang, w))
        };
        let (el, er) = (under(&sl), under(&sr));
        let push_eaves = |loads_l: &mut Vec<ElementLoad>,
                          loads_r: &mut Vec<ElementLoad>,
                          a: usize,
                          q: &dyn Fn(&EaveWind) -> f64| {
            for (loads, e) in [(loads_l, &el), (loads_r, &er)] {
                if let Some(e) = e.as_ref().filter(|e| q(e) != 0.0) {
                    loads.push(e.load(a, q(e)));
                }
            }
        };
        let any = |f: fn(&WindStrip) -> f64| sl.iter().chain(&sr).any(|s| f(s) != 0.0);
        let mut ap = None;
        if any(|s| s.q_pressure) {
            let a = take(format!("W+ {code}"), actions);
            sl.iter().for_each(|s| push(loads_l, a, s, s.q_pressure));
            sr.iter().for_each(|s| push(loads_r, a, s, s.q_pressure));
            push_eaves(loads_l, loads_r, a, &|e| e.q_pressure);
            ap = Some(a);
        }
        let mut asu = None;
        if any(|s| s.q_suction) || el.iter().chain(&er).any(|e| e.q_suction != 0.0) {
            let a = take(format!("W− {code}"), actions);
            sl.iter().for_each(|s| push(loads_l, a, s, s.q_suction));
            sr.iter().for_each(|s| push(loads_r, a, s, s.q_suction));
            push_eaves(loads_l, loads_r, a, &|e| e.q_suction);
            asu = Some(a);
        }
        // presiune pe apa expusă, suctiune pe cea neexpusă, cu același cpi pe toată clădirea
        let mut mixed = Vec::new();
        if theta == 0 {
            let mut cpis = vec![cpi_p, cpi_s];
            cpis.dedup();
            for cpi in cpis {
                let a = take(format!("W± {code} (cpi {cpi:+.1})"), actions);
                for s in &sl {
                    let q = s.wind.gamma_iw * s.wind.profile.qp * (s.wind.cpe.cpe_pos - cpi) * w;
                    push(loads_l, a, s, q);
                }
                for s in &sr {
                    let q = s.wind.gamma_iw * s.wind.profile.qp * (s.wind.cpe.cpe_neg - cpi) * w;
                    push(loads_r, a, s, q);
                }
                push_eaves(loads_l, loads_r, a, &|e| e.q(&site, cpi, w));
                mixed.push(a);
            }
        }
        out.push(RafterWindCase {
            code,
            label,
            theta,
            strips: sl,
            action_pressure: ap,
            action_suction: asu,
            strips_right: sr,
            actions_mixed: mixed,
            eave: el,
            eave_right: er,
        });
    }
    Ok((out, e.map(|(e0, e90)| WindStripWidths { e0, e90 })))
}
