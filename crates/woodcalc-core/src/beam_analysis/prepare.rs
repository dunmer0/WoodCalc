//! Pregătirea calculului: acțiunile care încarcă grinda, încărcările pe acțiuni (date, greutate
//! proprie, zăpadă, vânt, seism) și rigiditatea folosită la statică.

use crate::panel::PanelModel;
use wc_actions::lookup::kind_or_add;
use wc_actions::{Action, ActionKind};
use wc_common::units::{in_m, in_mm, kn, kn_per_m, m, LineLoad};
use wc_common::GRAVITY;
use wc_ec5::MemberDesign;
use wc_loads::seismic::SNOW_PSI2_SEISMIC;
use wc_loads::snow::{mu1, mu2, snow_drift, SnowSite};
use wc_loads::wind::{roof_wind, roof_wind_90};
use wc_loads::{wall_wind_zones, WallZone};
use wc_statics::{BeamLoad, LoadDirection, Stiffness};

use super::*;

/// Modelul panoului Vierendeel al elementului (calibrat pe cea mai lungă parte).
pub fn panel_model_of(el: &BeamElement) -> Result<Option<PanelModel>, AnalysisError> {
    let Some(pg) = &el.panel else {
        return Ok(None);
    };
    let span = el
        .beam
        .parts()
        .iter()
        .map(|p| in_m(p.length))
        .fold(0.0, f64::max);
    let trib = el.tributary_width.map_or(0.0, in_m);
    crate::panel::panel_model(pg, &el.member, trib, span)
        .map(Some)
        .map_err(AnalysisError::Panel)
}

/// Modelul grinzii compuse cu placa OSB (dacă elementul are placă și nu e panou).
pub fn deck_model_of(
    el: &BeamElement,
) -> Result<Option<crate::floor::deck::DeckModel>, AnalysisError> {
    let Some(d) = &el.deck else {
        return Ok(None);
    };
    if el.panel.is_some() {
        return Ok(None);
    }
    let spans: Vec<f64> = el.beam.parts().iter().map(|p| in_mm(p.length)).collect();
    let trib = el.tributary_width.map_or(0.0, in_mm);
    crate::floor::deck::DeckModel::new(d, &el.member, trib, &spans)
        .map(Some)
        .map_err(AnalysisError::Deck)
}

/// Rigiditatea barei pentru calculul static (la panou: secțiunea echivalentă).
pub fn element_stiffness(el: &BeamElement) -> Result<Stiffness, AnalysisError> {
    if let (Some(pg), Some(model)) = (&el.panel, panel_model_of(el)?) {
        return Ok(crate::panel::equivalent_stiffness(pg, &el.member, &model));
    }
    let p = el.member.material.props();
    Ok(Stiffness {
        e: p.e0_mean,
        g: p.g_mean,
        area: el.member.section.area(),
        inertia: el.member.section.i_y(),
    })
}

/// Greutatea proprie a barei pe unitatea de lungime (din ρmean).
pub fn self_weight_of(member: &MemberDesign) -> LineLoad {
    let p = member.material.props();
    // ρ [kg/m³] · g [m/s²] · A [m²] = N/m
    let n_per_m = wc_common::units::in_kg_m3(p.rho_mean)
        * GRAVITY
        * (member.section.area() / (m(1.0) * m(1.0))).value;
    kn_per_m(n_per_m / 1000.0)
}

/// Adaugă acțiunile de vânt ale elementului, presiune și suctiune: primele două acțiuni de tip
/// vânt din proiect sau, dacă lipsesc, W+ și W− în același grup exclusiv.
fn wind_pair(inp: &BeamAnalysisInput, actions: &mut Vec<Action>) -> (usize, usize) {
    let mut project_wind = inp.actions.iter().filter(|a| a.kind == ActionKind::Wind);
    let group = inp
        .actions
        .iter()
        .find(|a| a.kind == ActionKind::Wind)
        .and_then(|a| a.exclusive_group.clone())
        .unwrap_or_else(|| "vânt".into());
    let mut take = |fallback: &str| {
        let a = project_wind
            .next()
            .cloned()
            .unwrap_or_else(|| Action::new(fallback, ActionKind::Wind).in_group(&group));
        actions.push(a);
        actions.len() - 1
    };
    let ap = take("W+");
    let asu = take("W−");
    (ap, asu)
}

/// Încărcările elementului transformate pe acțiuni, înainte de calculul static.
#[derive(Debug, Clone)]
pub struct PreparedBeam {
    /// Acțiunile care încarcă efectiv elementul (plus cele adăugate automat)
    pub actions: Vec<Action>,
    /// Încărcările pe grindă pentru fiecare acțiune
    pub per_action: Vec<Vec<BeamLoad>>,
    pub self_weight: LineLoad,
    pub snow: Vec<SnowDetail>,
    pub wind: Option<WindDetail>,
    pub wall_wind: Option<WallWindDetail>,
    pub snow_drift: Option<SnowDriftDetail>,
    pub seismic: Option<SeismicDetail>,
}

/// Coeficientul de formă al zăpezii aglomerate în lungul elementului: puncte (distanța de la
/// dolie sau obstacol [m, pe proiecție], μ), între care variază liniar. `length` = lungimea
/// elementului pe proiecție, `alpha` = panta lui.
fn drift_profile(
    site: &SnowSite,
    d: &ElementSnowDrift,
    alpha: f64,
    length: f64,
) -> (Vec<(f64, f64)>, Option<wc_loads::snow::SnowDrift>) {
    match d.cause {
        DriftCause::Valley { other_slope_deg } => {
            let mean = 0.5 * (alpha.abs() + other_slope_deg.unwrap_or(alpha).abs());
            (
                vec![(0.0, mu2(mean)), (length, mu1(alpha, site.snow_guards))],
                None,
            )
        }
        DriftCause::Obstacle { h, b2, obstacle } => {
            let sd = snow_drift(site, h, b2.unwrap_or(length), obstacle);
            let mut pts = vec![(0.0, sd.mu2)];
            if sd.l_s < length - 1e-9 {
                pts.push((sd.l_s, sd.mu_at(sd.l_s)));
            }
            pts.push((length, sd.mu_at(length)));
            (pts, Some(sd))
        }
    }
}

/// Pune zăpada aglomerată pe o acțiune de zăpadă nouă, în același grup exclusiv cu zăpada
/// neaglomerată a elementului.
fn add_snow_drift(
    inp: &BeamAnalysisInput,
    d: &ElementSnowDrift,
    actions: &mut Vec<Action>,
    loads: &mut Vec<ElementLoad>,
) -> Result<SnowDriftDetail, AnalysisError> {
    let el = &inp.element;
    let site = inp.snow.ok_or(AnalysisError::MissingSnowSite)?;
    let w = in_m(
        el.tributary_width
            .ok_or(AnalysisError::MissingTributaryWidth)?,
    );
    let length: f64 = el.beam.parts().iter().map(|p| in_m(p.projected)).sum();
    let (pts, sd) = drift_profile(&site, d, el.beam.slope_deg, length);
    // acțiunea: lângă prima zăpadă a elementului (sau a proiectului), în grupul ei
    let si = match actions.iter().position(|a| a.kind == ActionKind::Snow) {
        Some(i) => i,
        None => {
            let a = inp
                .actions
                .iter()
                .find(|a| a.kind == ActionKind::Snow)
                .cloned()
                .unwrap_or_else(|| Action::new("S", ActionKind::Snow));
            actions.push(a);
            actions.len() - 1
        }
    };
    let group = actions[si]
        .exclusive_group
        .clone()
        .unwrap_or_else(|| "zăpadă".into());
    // toate ipotezele de zăpadă ale elementului se exclud între ele
    for a in actions.iter_mut().filter(|a| a.kind == ActionKind::Snow) {
        a.exclusive_group.get_or_insert_with(|| group.clone());
    }
    let base = actions[si].clone();
    actions.push(Action {
        name: format!("{} (aglomerată)", base.name),
        exclusive_group: Some(group),
        ..base
    });
    let action = actions.len() - 1;
    let q = |mu: f64| site.roof_load(mu) * w;
    let x = |dist: f64| if d.at_end { length - dist } else { dist };
    for seg in pts.windows(2) {
        let ((d1, m1), (d2, m2)) = (seg[0], seg[1]);
        // capetele în ordinea crescătoare a lui x
        let (a, b) = if d.at_end {
            ((x(d2), m2), (x(d1), m1))
        } else {
            ((x(d1), m1), (x(d2), m2))
        };
        loads.push(ElementLoad {
            action,
            load: LoadSpec::LineRange {
                value: q(a.1),
                value_end: Some(q(b.1)),
                x1: a.0,
                x2: b.0,
                direction: LoadDirection::GravityProjected,
            },
        });
    }
    let far = pts[pts.len() - 1];
    Ok(SnowDriftDetail {
        action,
        mu_near: pts[0].1,
        mu_far: far.1,
        length: sd.map_or(length, |s| s.l_s.min(length)),
        mu_s: sd.map(|s| s.mu_s),
        mu_w: sd.map(|s| s.mu_w),
        q_near: q(pts[0].1),
        q_far: q(far.1),
    })
}

/// Prima parte a calculului: acțiunile și încărcările pe fiecare acțiune.
pub fn prepare_beam(inp: &BeamAnalysisInput) -> Result<PreparedBeam, AnalysisError> {
    let el = &inp.element;
    for (i, l) in el.loads.iter().enumerate() {
        if l.action >= inp.actions.len() {
            return Err(AnalysisError::BadAction { load: i });
        }
    }
    // Doar acțiunile care încarcă efectiv elementul intră în combinații
    let used: Vec<usize> = (0..inp.actions.len())
        .filter(|&a| el.loads.iter().any(|l| l.action == a))
        .collect();
    let mut actions: Vec<Action> = used.iter().map(|&a| inp.actions[a].clone()).collect();
    let mut loads: Vec<ElementLoad> = el
        .loads
        .iter()
        .map(|l| ElementLoad {
            action: used
                .iter()
                .position(|&a| a == l.action)
                .expect("acțiune folosită"),
            load: l.load,
        })
        .collect();

    let panel = panel_model_of(el)?;
    let sw = match (&panel, el.self_weight) {
        (Some(pm), true) => kn_per_m(pm.timber_weight + pm.straw_weight),
        // paiele se adaugă și când greutatea lemnului e dată separat
        (Some(pm), false) => kn_per_m(pm.straw_weight),
        (None, true) => self_weight_of(&el.member),
        (None, false) => kn_per_m(0.0),
    };
    if wc_common::units::in_kn_per_m(sw) > 0.0 {
        let idx = kind_or_add(&mut actions, ActionKind::Permanent, "Greutate proprie");
        loads.push(ElementLoad {
            action: idx,
            load: LoadSpec::Line {
                value: wc_common::units::in_kn_per_m(sw),
                direction: LoadDirection::GravityLength,
            },
        });
    }

    let has_manual_snow = loads
        .iter()
        .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
    let auto_snow_from = loads.len();
    if el.auto_snow && !has_manual_snow {
        let idx = match actions.iter().position(|a| a.kind == ActionKind::Snow) {
            Some(i) => i,
            None => {
                let a = inp
                    .actions
                    .iter()
                    .find(|a| a.kind == ActionKind::Snow)
                    .cloned()
                    .unwrap_or_else(|| Action::new("S", ActionKind::Snow));
                actions.push(a);
                actions.len() - 1
            }
        };
        loads.push(ElementLoad {
            action: idx,
            load: LoadSpec::Snow {
                alpha_deg: None,
                factor: 1.0,
            },
        });
    }

    let snow_drift = match &el.snow_drift {
        Some(d) => Some(add_snow_drift(inp, d, &mut actions, &mut loads)?),
        None => None,
    };

    let has_manual_wind = loads
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Wind);
    let mut wind = None;
    let mut wall_wind = None;
    if let (Some(ww), false) = (el.wall_wind, has_manual_wind) {
        let site = inp.wind.ok_or(AnalysisError::MissingWindSite)?;
        let w = in_m(
            el.tributary_width
                .ok_or(AnalysisError::MissingTributaryWidth)?,
        );
        let length: f64 = el.beam.parts().iter().map(|p| in_m(p.length)).sum();
        let area = ww.area.unwrap_or(length * w);
        let zones = wall_wind_zones(&site, area);
        let of = |z: WallZone| *zones.iter().find(|x| x.zone == z).expect("zonele A–E");
        let pressure = of(WallZone::D);
        let suction = of(if ww.zone == WallZone::D {
            WallZone::E
        } else {
            ww.zone
        });
        let (ap, asu) = wind_pair(inp, &mut actions);
        let (q_p, q_s) = (pressure.w * w, suction.w * w);
        for (a, q) in [(ap, q_p), (asu, q_s)] {
            loads.push(ElementLoad {
                action: a,
                load: LoadSpec::Line {
                    value: q,
                    direction: LoadDirection::Perpendicular,
                },
            });
        }
        wall_wind = Some(WallWindDetail {
            area,
            pressure,
            suction,
            q_pressure: q_p,
            q_suction: q_s,
            action_pressure: ap,
            action_suction: asu,
        });
    } else if let (Some(ew), false) = (el.auto_wind, has_manual_wind) {
        let site = inp.wind.ok_or(AnalysisError::MissingWindSite)?;
        let w = el
            .tributary_width
            .ok_or(AnalysisError::MissingTributaryWidth)?;
        let length: f64 = el.beam.parts().iter().map(|p| in_m(p.length)).sum();
        let area = ew.area.unwrap_or(length * in_m(w));
        let alpha = el.beam.slope_deg;
        let rw = if ew.theta90 {
            roof_wind_90(&site, ew.roof, ew.zone, alpha, area)
        } else {
            roof_wind(&site, ew.roof, ew.zone, alpha, area)
        }
        .map_err(AnalysisError::Wind)?;
        let (ap, asu) = wind_pair(inp, &mut actions);
        // la θ = 90° tabelele dau doar suctiune
        let q_p = if ew.theta90 {
            0.0
        } else {
            rw.w_pressure * in_m(w)
        };
        let q_s = rw.w_suction * in_m(w);
        for (a, q) in [(ap, q_p), (asu, q_s)] {
            loads.push(ElementLoad {
                action: a,
                load: LoadSpec::Line {
                    value: q,
                    direction: LoadDirection::Perpendicular,
                },
            });
        }
        wind = Some(WindDetail {
            roof: ew.roof,
            zone: ew.zone,
            alpha_deg: alpha,
            area,
            wind: rw,
            q_pressure: q_p,
            q_suction: q_s,
            action_pressure: ap,
            action_suction: asu,
        });
    }

    let has_manual_seismic = loads
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Seismic);
    let mut seismic = None;
    if let (true, false, Some(site)) = (el.auto_seismic, has_manual_seismic, inp.seismic) {
        let cos = el.beam.slope_deg.to_radians().cos();
        let w = el.tributary_width.map(in_m);
        // încărcarea uniformă pe lungimea barei a unei încărcări (fără forțe concentrate)
        let per_length = |l: &ElementLoad| -> Option<f64> {
            let proj = |d: LoadDirection| {
                if d == LoadDirection::GravityProjected {
                    cos
                } else {
                    1.0
                }
            };
            match l.load {
                LoadSpec::Area { value, direction }
                    if matches!(
                        direction,
                        LoadDirection::GravityLength | LoadDirection::GravityProjected
                    ) =>
                {
                    w.map(|w| value * w * proj(direction))
                }
                LoadSpec::Line { value, direction }
                    if matches!(
                        direction,
                        LoadDirection::GravityLength | LoadDirection::GravityProjected
                    ) =>
                {
                    Some(value * proj(direction))
                }
                LoadSpec::Snow { alpha_deg, factor } => {
                    let site = inp.snow?;
                    let alpha = alpha_deg.unwrap_or(el.beam.slope_deg);
                    w.map(|w| site.roof_load(mu1(alpha, site.snow_guards) * factor) * w * cos)
                }
                _ => None,
            }
        };
        let permanent: f64 = loads
            .iter()
            .filter(|l| actions[l.action].kind.is_permanent())
            .filter_map(per_length)
            .sum();
        // zăpada: varianta cea mai grea (acțiunile de zăpadă se exclud de obicei între ele)
        let snow_w = (0..actions.len())
            .filter(|&a| actions[a].kind == ActionKind::Snow)
            .map(|a| {
                loads
                    .iter()
                    .filter(|l| l.action == a)
                    .filter_map(per_length)
                    .sum::<f64>()
            })
            .fold(0.0, f64::max);
        let weight = permanent + SNOW_PSI2_SEISMIC * snow_w;
        let c = site.coefficient();
        let q = c * weight;
        let mut project = inp.actions.iter().filter(|a| a.kind == ActionKind::Seismic);
        let mut take = |fallback: &str| {
            let a = project
                .next()
                .cloned()
                .unwrap_or_else(|| Action::new(fallback, ActionKind::Seismic).in_group("seism"));
            actions.push(a);
            actions.len() - 1
        };
        let ap = take("AE+");
        let am = take("AE−");
        for (a, v) in [(ap, q), (am, -q)] {
            loads.push(ElementLoad {
                action: a,
                load: LoadSpec::Line {
                    value: v,
                    direction: LoadDirection::Horizontal,
                },
            });
        }
        seismic = Some(SeismicDetail {
            coefficient: c,
            weight,
            q,
            action_plus: ap,
            action_minus: am,
        });
    }

    // Încărcările pe grindă, grupate pe acțiuni
    let mut per_action: Vec<Vec<BeamLoad>> = vec![Vec::new(); actions.len()];
    // abscisele forțelor concentrate și capetele încărcărilor pe porțiuni
    let total_x: f64 = el.beam.parts().iter().map(|p| in_m(p.projected)).sum();
    let point_xs: Vec<f64> = loads
        .iter()
        .flat_map(|l| match l.load {
            LoadSpec::Point { x, .. } => vec![x],
            LoadSpec::LineRange { x1, x2, .. } => {
                vec![x1.clamp(0.0, total_x), x2.clamp(0.0, total_x)]
            }
            _ => vec![],
        })
        .collect();
    let mut snow = Vec::new();
    for (li, l) in loads.iter().enumerate() {
        let bl = match l.load {
            LoadSpec::Snow { alpha_deg, factor } => {
                let site = inp.snow.ok_or(AnalysisError::MissingSnowSite)?;
                let w = el
                    .tributary_width
                    .ok_or(AnalysisError::MissingTributaryWidth)?;
                let alpha = alpha_deg.unwrap_or(el.beam.slope_deg);
                let mu = mu1(alpha, site.snow_guards) * factor;
                let s = site.roof_load(mu);
                let q = s * in_m(w);
                snow.push(SnowDetail {
                    load: li,
                    auto: li >= auto_snow_from,
                    alpha_deg: alpha,
                    gamma_is: site.importance.gamma_is(),
                    c_e: site.exposure.c_e(),
                    c_t: site.c_t,
                    s_k: site.s_k,
                    mu,
                    s,
                    q,
                });
                BeamLoad::Uniform {
                    q: kn_per_m(q),
                    direction: LoadDirection::GravityProjected,
                }
            }
            LoadSpec::Area { value, direction } => {
                let w = el
                    .tributary_width
                    .ok_or(AnalysisError::MissingTributaryWidth)?;
                BeamLoad::Uniform {
                    q: kn_per_m(value * in_m(w)),
                    direction,
                }
            }
            LoadSpec::Line { value, direction } => BeamLoad::Uniform {
                q: kn_per_m(value),
                direction,
            },
            LoadSpec::LineRange {
                value,
                value_end,
                x1,
                x2,
                direction,
            } => BeamLoad::LinearRange {
                x1: m(x1),
                x2: m(x2),
                q1: kn_per_m(value),
                q2: kn_per_m(value_end.unwrap_or(value)),
                direction,
            },
            LoadSpec::Point {
                value,
                x,
                direction,
            } => BeamLoad::Point {
                p: kn(value),
                x: m(x),
                direction,
            },
        };
        per_action[l.action].push(bl);
    }
    // Aceleași puncte de divizare pentru toate acțiunile (forțe nule la toate abscisele forțelor concentrate)
    for list in per_action.iter_mut() {
        for &x in &point_xs {
            list.push(BeamLoad::Point {
                p: kn(0.0),
                x: m(x),
                direction: LoadDirection::GravityLength,
            });
        }
    }

    Ok(PreparedBeam {
        actions,
        per_action,
        self_weight: sw,
        snow,
        wind,
        wall_wind,
        snow_drift,
        seismic,
    })
}
