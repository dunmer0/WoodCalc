//! Analiza completă a unui element de tip grindă (grindă simplă, continuă, consolă, căprior):
//! încărcări pe acțiuni → calcul static → combinații CR 0 → verificări EC5 în fiecare
//! stație, săgeți SLS și verificarea reazemelor.

use crate::panel::PanelResult;
use wc_actions::{combinations, Combination};
use wc_common::units::{clean, in_kn, in_m, in_mm, kn, m, mm, Length};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection, BeamScheme, DeflectionInput};
use wc_ec5::{check_member, DesignForces, MemberReport};
use wc_statics::{solve, BeamLoad, FrameResult, LoadDirection, PartKind};

mod prepare;
mod types;
pub use prepare::*;
pub use types::*;
#[cfg(test)]
mod tests;

pub fn analyze_beam(inp: &BeamAnalysisInput) -> Result<BeamAnalysis, AnalysisError> {
    analyze_prepared(&inp.element, prepare_beam(inp)?)
}

/// A doua parte: calcul static pe acțiuni, combinații CR 0, verificări EC5.
/// Se pot adăuga încărcări în `per_action` între cele două etape (ex. forțe de legătură).
pub fn analyze_prepared(
    el: &BeamElement,
    prep: PreparedBeam,
) -> Result<BeamAnalysis, AnalysisError> {
    let PreparedBeam {
        actions,
        mut per_action,
        self_weight: sw,
        snow,
        wind,
        seismic,
    } = prep;
    // Aceleași puncte de divizare pentru toate acțiunile (și pentru forțele adăugate ulterior)
    let mut xs: Vec<f64> = per_action
        .iter()
        .flatten()
        .filter_map(|l| match *l {
            BeamLoad::Point { x, .. } => Some(x.value),
            _ => None,
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    for list in per_action.iter_mut() {
        let have: Vec<f64> = list
            .iter()
            .filter_map(|l| match *l {
                BeamLoad::Point { x, .. } => Some(x.value),
                _ => None,
            })
            .collect();
        for &x in xs
            .iter()
            .filter(|x| !have.iter().any(|h| (h - **x).abs() < 1e-9))
        {
            list.push(BeamLoad::Point {
                p: kn(0.0),
                x: m(x),
                direction: LoadDirection::GravityLength,
            });
        }
    }

    let panel_model = panel_model_of(el)?;
    let deck_model = deck_model_of(el)?;
    let stiffness = match (&el.panel, &panel_model) {
        (Some(pg), Some(pm)) => crate::panel::equivalent_stiffness(pg, &el.member, pm),
        _ => element_stiffness(el)?,
    };
    let frame = el.beam.to_frame(stiffness)?;
    let parts = el.beam.parts();
    let cos = el.beam.slope_deg.to_radians().cos();
    let support_nodes = el.beam.support_nodes();
    let node_x: Vec<f64> = std::iter::once(0.0)
        .chain(parts.iter().map(|p| in_m(p.x_start + p.projected)))
        .collect();
    let support_x: Vec<f64> = support_nodes.iter().map(|&n| clean(node_x[n])).collect();

    let results: Vec<FrameResult> = per_action
        .iter()
        .map(|loads| {
            el.beam
                .load_case(loads)
                .map_err(AnalysisError::from)
                .and_then(|lc| Ok(solve(&frame, &lc)?))
        })
        .collect::<Result<_, _>>()?;

    let action_reactions: Vec<Vec<SupportReaction>> = results
        .iter()
        .map(|res| {
            (0..support_nodes.len())
                .map(|si| SupportReaction {
                    x: m(support_x[si]),
                    fz: res.reactions[si].fz,
                    fx: res.reactions[si].fx,
                    my: res.reactions[si].my,
                })
                .collect()
        })
        .collect();

    // ---------------- SLU ----------------
    let combos = combinations::uls(&actions);
    let mut out = Vec::with_capacity(combos.len());
    let mut panel_top: Option<crate::wall::WallMemberResult> = None;
    let mut panel_bot: Option<crate::wall::WallMemberResult> = None;
    for c in combos {
        let mut diagrams = Vec::with_capacity(parts.len());
        for part in &parts {
            let st0 = &results[0].members[part.member].stations;
            let pts: Vec<DiagramPoint> = (0..st0.len())
                .map(|k| {
                    let mut n = kn(0.0);
                    let mut v = kn(0.0);
                    let mut mo = wc_common::units::knm(0.0);
                    for (a, f) in c.factors.iter().enumerate() {
                        if *f != 0.0 {
                            let s = &results[a].members[part.member].stations[k];
                            n += s.n * *f;
                            v += s.v * *f;
                            mo += s.m * *f;
                        }
                    }
                    DiagramPoint {
                        x: part.x_start + st0[k].x * cos,
                        n,
                        v,
                        m: mo,
                    }
                })
                .collect();
            diagrams.push(pts);
        }
        let reactions: Vec<SupportReaction> = (0..support_nodes.len())
            .map(|si| {
                let mut r = SupportReaction {
                    x: m(support_x[si]),
                    fz: kn(0.0),
                    fx: kn(0.0),
                    my: wc_common::units::knm(0.0),
                };
                for (a, f) in c.factors.iter().enumerate() {
                    let rr = &results[a].reactions[si];
                    r.fz += rr.fz * *f;
                    r.fx += rr.fx * *f;
                    r.my += rr.my * *f;
                }
                r
            })
            .collect();

        // Verificarea reazemului cu reacțiunea maximă din combinație
        let mut member = el.member.clone();
        if let Some(b) = member.bearing.as_mut() {
            b.force = reactions
                .iter()
                .map(|r| r.fz.abs())
                .fold(kn(0.0), |a, b| if b > a { b } else { a });
        }

        let mut best: Option<(MemberReport, DiagramPoint)> = None;
        let v_max = diagrams
            .iter()
            .flatten()
            .map(|p| in_kn(p.v).abs())
            .fold(0.0, f64::max);
        for pts in &diagrams {
            for pt in pts {
                let rep = if let (Some(pg), Some(pm)) = (&el.panel, &panel_model) {
                    let f = (in_kn(pt.n), in_kn(pt.v), wc_common::units::in_knm(pt.m));
                    let (rt, rb) = crate::panel::check_chords(
                        pg,
                        &el.member,
                        pm,
                        f,
                        c.duration,
                        member.bearing.map(|b| b.force),
                    );
                    let chord_res = |name: &str, r: &MemberReport, f: DesignForces| {
                        crate::wall::WallMemberResult {
                            name: name.into(),
                            description: String::new(),
                            combination: c.name.clone(),
                            x: in_m(pt.x),
                            forces: f,
                            report: r.clone(),
                            max_utilization: r.max_utilization,
                        }
                    };
                    let (ft, fb) = crate::panel::chord_forces(pg, &el.member, pm, f.0, f.1, f.2);
                    for (slot, r, ff, nm) in [
                        (&mut panel_top, &rt, ft, "Talpa de sus"),
                        (&mut panel_bot, &rb, fb, "Talpa de jos"),
                    ] {
                        if slot
                            .as_ref()
                            .is_none_or(|b: &crate::wall::WallMemberResult| {
                                r.max_utilization > b.max_utilization
                            })
                        {
                            *slot = Some(chord_res(nm, r, ff));
                        }
                    }
                    if rt.max_utilization >= rb.max_utilization {
                        rt
                    } else {
                        rb
                    }
                } else {
                    let f = DesignForces {
                        n: pt.n,
                        m_y: pt.m,
                        v_z: pt.v,
                        ..Default::default()
                    };
                    match &deck_model {
                        Some(dm) => crate::floor::deck::deck_member_report(
                            dm, &member, &f, v_max, &c, &actions,
                        ),
                        None => check_member(&member, &f, c.duration),
                    }
                };
                if best
                    .as_ref()
                    .is_none_or(|(b, _)| rep.max_utilization > b.max_utilization)
                {
                    best = Some((rep, *pt));
                }
            }
        }
        let (report, gp) = best.expect("cel puțin o stație");
        out.push(ComboAnalysis {
            combination: c,
            diagrams,
            reactions,
            report,
            governing_x: gp.x,
            governing_n: gp.n,
            governing_m: gp.m,
            governing_v: gp.v,
        });
    }
    let governing = out
        .iter()
        .enumerate()
        .max_by(|a, b| {
            a.1.report
                .max_utilization
                .total_cmp(&b.1.report.max_utilization)
        })
        .map(|(i, _)| i);

    // ---------------- SLS ----------------
    let mut sls = Vec::new();
    for part in &parts {
        let st0 = &results[0].members[part.member].stations;
        let n = st0.len();
        // săgeata relativă (pozitiv în jos) pe fiecare acțiune, în fiecare stație
        let rel = |a: usize, k: usize| -> f64 {
            let s = &results[a].members[part.member].stations;
            let w = in_mm(s[k].w);
            let (w0, w1) = (in_mm(s[0].w), in_mm(s[n - 1].w));
            let base = match part.kind {
                PartKind::Span => {
                    let t = (s[k].x / part.length).value;
                    w0 + (w1 - w0) * t
                }
                PartKind::CantileverLeft => w1,
                PartKind::CantileverRight => w0,
            };
            -(w - base)
        };
        let input = DeflectionInput {
            material: el.member.material,
            service_class: el.member.service_class,
            section: el.member.section,
            scheme: if part.kind == PartKind::Span {
                BeamScheme::SimplySupported
            } else {
                BeamScheme::Cantilever
            },
            span: part.length,
            category: el.sls.category,
            provisional: el.sls.provisional,
            precamber: if part.kind == PartKind::Span {
                el.sls.precamber
            } else {
                mm(0.0)
            },
            inst_limit: None,
        };
        let mut worst: Option<(Vec<CheckResult>, f64, f64)> = None;
        let mut curve = Vec::with_capacity(n);
        for (k, stk) in st0.iter().enumerate() {
            // acțiunile favorabile (săgeată în sus) nu se iau în calcul
            let w_inst: Vec<Length> = (0..actions.len()).map(|a| mm(rel(a, k).max(0.0))).collect();
            let checks = match &deck_model {
                // grinda compusă: săgeata dulapului × EI_dulap/(EI)_ef, fluaj pe materiale
                Some(dm) => {
                    let r0 = dm.deflection_ratio(0.0);
                    let wi: Vec<f64> = w_inst.iter().map(|w| in_mm(*w) * r0).collect();
                    let kdef = wc_materials::coefficients::k_def(
                        el.member.material.kind(),
                        el.member.service_class,
                    );
                    let creep =
                        |i: usize, psi: f64| in_mm(w_inst[i]) * dm.deflection_ratio(psi) - wi[i];
                    wc_ec5::sls::check_deflection_general(&input, &actions, &wi, kdef, &creep)
                }
                None => check_deflection(&input, &actions, &w_inst),
            };
            let util = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
            let x = part.x_start + stk.x * cos;
            let w_fin = checks[1]
                .values
                .iter()
                .find(|v| v.symbol == "w_net,fin")
                .map(|v| v.value)
                .unwrap_or(0.0);
            curve.push(DeflectionPoint {
                x,
                w_fin: mm(w_fin),
            });
            if worst.as_ref().is_none_or(|(_, u, _)| util > *u) {
                worst = Some((checks, util, in_m(x)));
            }
        }
        let (checks, _, gx) = worst.expect("stații");
        sls.push(PartSls {
            part: part.member,
            checks,
            governing_x: m(gx),
            curve,
        });
    }

    let uls_max = out
        .iter()
        .map(|c| c.report.max_utilization)
        .fold(0.0, f64::max);
    let sls_max = sls
        .iter()
        .flat_map(|s| s.checks.iter())
        .map(|c| c.utilization)
        .fold(0.0, f64::max);
    let panel = match (&el.panel, panel_model) {
        (Some(pg), Some(pm)) => {
            let vmax: Vec<(Combination, f64)> = out
                .iter()
                .map(|c| {
                    let v = c
                        .diagrams
                        .iter()
                        .flatten()
                        .map(|p| in_kn(p.v).abs())
                        .fold(0.0, f64::max);
                    (c.combination.clone(), v)
                })
                .collect();
            let (post, joint, screws) = crate::panel::check_posts(pg, &el.member, &pm, &vmax);
            let mut notes = crate::panel::notes(&pm);
            if pm.straw_weight > 0.0 {
                notes.push(format!(
                    "Greutatea paielor ({:.0} kg/m³): {:.3} kN/m, pe acțiunea permanentă.",
                    pg.straw_density, pm.straw_weight
                ));
            }
            let top_chord = panel_top.take().expect("stații");
            let bottom_chord = panel_bot.take().expect("stații");
            let mx = [
                top_chord.max_utilization,
                bottom_chord.max_utilization,
                post.max_utilization,
                joint.as_ref().map_or(0.0, |j| j.report.max_utilization),
                screws.as_ref().map_or(0.0, |j| j.max_utilization),
            ]
            .into_iter()
            .fold(0.0, f64::max);
            Some(PanelResult {
                model: pm,
                top_chord,
                bottom_chord,
                post,
                joint,
                screws,
                notes,
                max_utilization: mx,
            })
        }
        _ => None,
    };
    let max_utilization = uls_max
        .max(sls_max)
        .max(panel.as_ref().map_or(0.0, |p| p.max_utilization));
    Ok(BeamAnalysis {
        panel,
        deck: deck_model,
        parts,
        support_x,
        actions,
        self_weight: sw,
        combos: out,
        governing,
        action_reactions,
        sls,
        snow,
        wind,
        seismic,
        max_utilization,
        ok: max_utilization <= 1.0 + 1e-9,
    })
}
