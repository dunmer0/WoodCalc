//! Vântul pe tălpile superioare ale fermei (zonele F–J pe fâșii, ca la căpriori).

use crate::beam_analysis::{AnalysisError, ElementLoad, LoadSpec};
use crate::roof::{EaveWind, RafterWindCase};
use wc_actions::{Action, ActionKind};
use wc_loads::wind::{duopitch_wind_90, roof_wind, RoofWind, RoofZone, WindRoof, WindSite};
use wc_statics::LoadDirection;
use wc_truss::{Role, TrussLayout};

use super::*;

/// Vântul pe un acoperiș în două ape, pe barele tălpii superioare: aceleași ipoteze ca la perechea
/// de căpriori (vântul din stânga, θ = 0° și 90°, zonele pe fâșii de la streașină / coamă),
/// cu panta fiecărei bare. Acțiunile de vânt din proiect se refolosesc (redenumite).
pub(super) fn truss_wind(
    site: Option<WindSite>,
    w: f64,
    t: &TrussLayout,
    top: &[(usize, bool)],
    actions: &mut Vec<Action>,
    per_bar: &mut [Vec<ElementLoad>],
) -> Result<Vec<RafterWindCase>, TrussAnalysisError> {
    use RoofZone::*;
    let site = site.ok_or(AnalysisError::MissingWindSite)?;
    let xs: Vec<f64> = top
        .iter()
        .flat_map(|&(b, _)| [bar_x(t, b).0, bar_x(t, b).1])
        .collect();
    let x_min = xs.iter().copied().fold(f64::MAX, f64::min);
    let x_max = xs.iter().copied().fold(f64::MIN, f64::max);
    let ridge = ridge_x(t);
    let side_len = [ridge - x_min, x_max - ridge];
    let area = |left: bool| {
        top.iter()
            .filter(|x| x.1 == left)
            .map(|x| t.bar_length(x.0))
            .sum::<f64>()
            * w
    };
    let areas = [area(true), area(false)];
    type Z = Vec<(RoofZone, f64, f64)>;
    let e = site.e_lengths();
    let zones = |l: f64, lee: bool| -> Vec<(String, String, u16, Z)> {
        // (cod, descriere, θ, zonele pe apa respectivă, în distanța de la streașină)
        match e {
            Some((e0, e90)) => {
                let s0 = (e0 / 10.0).min(l);
                let f90 = (e90 / 4.0).min(l);
                let lee_z: Z = vec![(I, 0.0, l - s0), (J, l - s0, l)];
                vec![
                    ("0°/F".into(), "θ = 0°, lângă fronton: stânga F + H, dreapta I + J".into(), 0, if lee { lee_z.clone() } else { vec![(F, 0.0, s0), (H, s0, l)] }),
                    ("0°/G".into(), "θ = 0°, curent: stânga G + H, dreapta I + J".into(), 0, if lee { lee_z } else { vec![(G, 0.0, s0), (H, s0, l)] }),
                    ("90°/FG".into(), "θ = 90°, lângă fronton: F + G pe ambele ape".into(), 90, vec![(F, 0.0, f90), (G, f90, l)]),
                    ("90°/H".into(), "θ = 90°, între e/10 și e/2: H pe ambele ape".into(), 90, vec![(H, 0.0, l)]),
                    ("90°/I".into(), "θ = 90°, mai departe de e/2: I pe ambele ape".into(), 90, vec![(I, 0.0, l)]),
                ]
            }
            None => [F, G, H]
                .into_iter()
                .map(|z| {
                    (
                        format!("{z:?}"),
                        format!("θ = 0°, stânga {z:?}, dreapta J, pe toată apa (fără dimensiunile clădirii)"),
                        0,
                        vec![(if lee { J } else { z }, 0.0, l)],
                    )
                })
                .collect(),
        }
    };
    let left_cases = zones(side_len[0], false);
    let right_cases = zones(side_len[1], true);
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
    let (cpi_p, cpi_s) = site.cpi();
    // pe fiecare bară și zonă: (bară, x1, x2 pe bară, presiunea pe zonă)
    type Piece = (usize, f64, f64, RoofWind);
    let pieces = |theta: u16, left: bool, z: &Z| -> Result<Vec<Piece>, TrussAnalysisError> {
        let mut out = Vec::new();
        for &(b, _) in top.iter().filter(|x| x.1 == left) {
            let (xi, xj) = bar_x(t, b);
            let alpha = t.bar_slope_deg(b);
            for &(zone, d1, d2) in z {
                // distanța de la streașină → x global
                let (g1, g2) = if left {
                    (x_min + d1, x_min + d2)
                } else {
                    (x_max - d2, x_max - d1)
                };
                let (a, c) = (g1.max(xi.min(xj)), g2.min(xi.max(xj)));
                if c - a < 1e-9 {
                    continue;
                }
                let area = areas[usize::from(!left)];
                let rw = if theta == 90 {
                    duopitch_wind_90(&site, zone, alpha, area)
                } else {
                    roof_wind(&site, WindRoof::Duopitch, zone, alpha, area)
                }
                .map_err(AnalysisError::Wind)?;
                out.push((b, (a - xi).abs(), (c - xi).abs(), rw));
            }
        }
        Ok(out)
    };
    let push = |per_bar: &mut [Vec<ElementLoad>], a: usize, p: &Piece, q: f64| {
        if q != 0.0 {
            per_bar[p.0].push(ElementLoad {
                action: a,
                load: LoadSpec::LineRange {
                    value: q,
                    value_end: None,
                    x1: p.1,
                    x2: p.2,
                    direction: LoadDirection::Perpendicular,
                },
            });
        }
    };
    // streașina: de la capătul tălpii până la reazemul de lângă el
    let sup = || t.supports.iter().map(|s| t.nodes[s.node][0]);
    let over = [
        sup().fold(f64::MAX, f64::min) - x_min,
        x_max - sup().fold(f64::MIN, f64::max),
    ];
    let push_eave =
        |per_bar: &mut [Vec<ElementLoad>], a: usize, e: &EaveWind, left: bool, q: f64| {
            if q == 0.0 {
                return;
            }
            let (g1, g2) = if left {
                (x_min, x_min + e.width)
            } else {
                (x_max - e.width, x_max)
            };
            for &(b, _) in top.iter().filter(|x| x.1 == left) {
                let (xi, xj) = bar_x(t, b);
                let (p, c) = (g1.max(xi.min(xj)), g2.min(xi.max(xj)));
                if c - p > 1e-9 {
                    per_bar[b].push(ElementLoad {
                        action: a,
                        load: LoadSpec::LineRange {
                            value: q,
                            value_end: None,
                            x1: (p - xi).abs().min((c - xi).abs()),
                            x2: (p - xi).abs().max((c - xi).abs()),
                            direction: LoadDirection::Perpendicular,
                        },
                    });
                }
            }
        };
    let mut out = Vec::new();
    for ((code, label, theta, zl), (_, _, _, zr)) in left_cases.into_iter().zip(right_cases) {
        let pl = pieces(theta, true, &zl)?;
        let pr = pieces(theta, false, &zr)?;
        let all = || pl.iter().chain(&pr);
        let qp = |r: &RoofWind| if theta == 90 { 0.0 } else { r.w_pressure * w };
        let qs = |r: &RoofWind| r.w_suction * w;
        let under = |z: &Z, k: usize| {
            z.first()
                .and_then(|z| EaveWind::new(&site, theta, z.0, areas[k], over[k], w))
        };
        let (el, er) = (under(&zl, 0), under(&zr, 1));
        let push_eaves =
            |per_bar: &mut [Vec<ElementLoad>], a: usize, q: &dyn Fn(&EaveWind) -> f64| {
                for (e, left) in [(&el, true), (&er, false)] {
                    if let Some(e) = e {
                        push_eave(per_bar, a, e, left, q(e));
                    }
                }
            };
        let mut ap = None;
        if all().any(|p| qp(&p.3) != 0.0) {
            let a = take(format!("W+ {code}"), actions);
            all().for_each(|p| push(per_bar, a, p, qp(&p.3)));
            push_eaves(per_bar, a, &|e| e.q_pressure);
            ap = Some(a);
        }
        let mut asu = None;
        if all().any(|p| qs(&p.3) != 0.0) || el.iter().chain(&er).any(|e| e.q_suction != 0.0) {
            let a = take(format!("W− {code}"), actions);
            all().for_each(|p| push(per_bar, a, p, qs(&p.3)));
            push_eaves(per_bar, a, &|e| e.q_suction);
            asu = Some(a);
        }
        let mut mixed = Vec::new();
        if theta == 0 {
            let mut cpis = vec![cpi_p, cpi_s];
            cpis.dedup();
            for cpi in cpis {
                let a = take(format!("W± {code} (cpi {cpi:+.1})"), actions);
                for p in &pl {
                    let r = &p.3;
                    push(
                        per_bar,
                        a,
                        p,
                        r.gamma_iw * r.profile.qp * (r.cpe.cpe_pos - cpi) * w,
                    );
                }
                for p in &pr {
                    let r = &p.3;
                    push(
                        per_bar,
                        a,
                        p,
                        r.gamma_iw * r.profile.qp * (r.cpe.cpe_neg - cpi) * w,
                    );
                }
                push_eaves(per_bar, a, &|e| e.q(&site, cpi, w));
                mixed.push(a);
            }
        }
        out.push(RafterWindCase {
            code,
            label,
            theta,
            strips: vec![],
            action_pressure: ap,
            action_suction: asu,
            strips_right: vec![],
            actions_mixed: mixed,
            eave: el,
            eave_right: er,
        });
    }
    Ok(out)
}

/// Abscisa coamei: cel mai înalt nod al tălpii superioare.
pub(super) fn ridge_x(t: &TrussLayout) -> f64 {
    t.bars
        .iter()
        .filter(|b| b.role == Role::TopChord)
        .flat_map(|b| [b.i, b.j])
        .max_by(|&p, &q| t.nodes[p][1].total_cmp(&t.nodes[q][1]))
        .map(|n| t.nodes[n][0])
        .unwrap_or_else(|| {
            let xs = t.supports.iter().map(|s| t.nodes[s.node][0]);
            (xs.clone().fold(f64::MAX, f64::min) + xs.fold(f64::MIN, f64::max)) / 2.0
        })
}
