//! Verificările grinzii după calculul static: combinațiile SLU (diagrame, reacțiuni, verificarea
//! EC5 în fiecare stație), săgețile SLS pe fiecare parte și rezultatul panoului Vierendeel.

use wc_actions::{Action, Combination};
use wc_common::units::{in_kn, in_m, in_mm, kn, m, mm, Length};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection, BeamScheme, DeflectionInput};
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport};
use wc_statics::{BeamPart, FrameResult, PartKind};

use crate::floor::deck::DeckModel;
use crate::panel::{PanelGirder, PanelModel, PanelResult};
use crate::wall::WallMemberResult;

use super::*;

/// Grinda după calculul static: tot ce le trebuie verificărilor.
pub(super) struct Solved<'a> {
    pub el: &'a BeamElement,
    pub actions: &'a [Action],
    /// Părțile grinzii: deschideri și console.
    pub parts: &'a [BeamPart],
    /// cos α al pantei (stațiile sunt în lungul barei, rezultatele pe orizontală).
    pub cos: f64,
    /// Rezultatul static al fiecărei acțiuni.
    pub results: &'a [FrameResult],
    pub support_x: &'a [f64],
    pub panel_model: Option<&'a PanelModel>,
    pub deck_model: Option<&'a DeckModel>,
}

/// Tălpile panoului Vierendeel, în stația și combinația cea mai defavorabilă pentru fiecare.
#[derive(Default)]
pub(super) struct PanelChords {
    top: Option<WallMemberResult>,
    bottom: Option<WallMemberResult>,
}

/// O combinație SLU: diagramele, reacțiunile și verificarea EC5 din stația cea mai solicitată.
pub(super) fn combo_analysis(
    sv: &Solved,
    c: Combination,
    chords: &mut PanelChords,
) -> ComboAnalysis {
    let Solved {
        el,
        results,
        support_x,
        ..
    } = *sv;
    let diagrams = combo_diagrams(sv, &c);
    let reactions: Vec<SupportReaction> = (0..support_x.len())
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
            let rep = station_report(sv, &c, &member, pt, v_max, chords);
            if best
                .as_ref()
                .is_none_or(|(b, _)| rep.max_utilization > b.max_utilization)
            {
                best = Some((rep, *pt));
            }
        }
    }
    let (report, gp) = best.expect("cel puțin o stație");
    ComboAnalysis {
        combination: c,
        diagrams,
        reactions,
        report,
        governing_x: gp.x,
        governing_n: gp.n,
        governing_m: gp.m,
        governing_v: gp.v,
    }
}

/// Eforturile de calcul N, V, M ale combinației, în fiecare stație a fiecărei părți.
fn combo_diagrams(sv: &Solved, c: &Combination) -> Vec<Vec<DiagramPoint>> {
    let Solved {
        parts,
        results,
        cos,
        ..
    } = *sv;
    let mut diagrams = Vec::with_capacity(parts.len());
    for part in parts {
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
    diagrams
}

/// Verificarea la foc: toate combinațiile de incendiu, în fiecare stație; rămâne cea mai
/// solicitată. Legăturile laterale se consideră aceleași ca la rece.
pub(super) fn fire_analysis(sv: &Solved, fd: wc_ec5::FireDesign) -> FireAnalysis {
    let mut best: Option<(wc_ec5::FireReport, DiagramPoint, Combination)> = None;
    let mut combos = Vec::new();
    for c in wc_actions::combinations::fire(sv.actions, fd.frequent_leading) {
        let mut top = 0.0f64;
        for pt in combo_diagrams(sv, &c).iter().flatten() {
            let f = DesignForces {
                n: pt.n,
                m_y: pt.m,
                v_z: pt.v,
                ..Default::default()
            };
            let rep = wc_ec5::check_member_fire(&sv.el.member, &fd, &f);
            let u = rep.report.max_utilization;
            top = top.max(u);
            if best
                .as_ref()
                .is_none_or(|(b, ..)| u > b.report.max_utilization)
            {
                best = Some((rep, *pt, c.clone()));
            }
        }
        combos.push((c.name, top));
    }
    let (report, pt, combination) = best.expect("cel puțin o combinație și o stație");
    FireAnalysis {
        design: fd,
        combination,
        governing_x: pt.x,
        governing_n: pt.n,
        governing_m: pt.m,
        governing_v: pt.v,
        max_utilization: report.report.max_utilization,
        report,
        combos,
    }
}

/// Verificarea EC5 într-o stație: secțiunea simplă, grinda compusă cu placă OSB sau tălpile
/// panoului Vierendeel (caz în care se ține minte și talpa cea mai solicitată).
fn station_report(
    sv: &Solved,
    c: &Combination,
    member: &MemberDesign,
    pt: &DiagramPoint,
    v_max: f64,
    chords: &mut PanelChords,
) -> MemberReport {
    let Solved { el, actions, .. } = *sv;
    if let (Some(pg), Some(pm)) = (&el.panel, sv.panel_model) {
        let f = (in_kn(pt.n), in_kn(pt.v), wc_common::units::in_knm(pt.m));
        let (rt, rb) = crate::panel::check_chords(
            pg,
            &el.member,
            pm,
            f,
            c.duration,
            member.bearing.map(|b| b.force),
        );
        let chord_res =
            |name: &str, r: &MemberReport, f: DesignForces| crate::wall::WallMemberResult {
                name: name.into(),
                description: String::new(),
                combination: c.name.clone(),
                x: in_m(pt.x),
                forces: f,
                report: r.clone(),
                max_utilization: r.max_utilization,
            };
        let (ft, fb) = crate::panel::chord_forces(pg, &el.member, pm, f.0, f.1, f.2);
        for (slot, r, ff, nm) in [
            (&mut chords.top, &rt, ft, "Talpa de sus"),
            (&mut chords.bottom, &rb, fb, "Talpa de jos"),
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
        match sv.deck_model {
            Some(dm) => crate::floor::deck::deck_member_report(dm, member, &f, v_max, c, actions),
            None => check_member(member, &f, c.duration),
        }
    }
}

/// SLS pe o parte a grinzii (deschidere sau consolă): săgeata relativă la linia reazemelor, în
/// fiecare stație; rămâne stația cu utilizarea cea mai mare.
pub(super) fn part_sls(sv: &Solved, part: &BeamPart) -> PartSls {
    let Solved {
        el,
        actions,
        results,
        cos,
        ..
    } = *sv;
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
        let checks = match sv.deck_model {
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
                wc_ec5::sls::check_deflection_general(&input, actions, &wi, kdef, &creep)
            }
            None => check_deflection(&input, actions, &w_inst),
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
    PartSls {
        part: part.member,
        checks,
        governing_x: m(gx),
        curve,
    }
}

/// Rezultatul panoului Vierendeel: tălpile cele mai solicitate, montanții și prinderile lor.
pub(super) fn panel_result(
    el: &BeamElement,
    pg: &PanelGirder,
    pm: PanelModel,
    out: &[ComboAnalysis],
    chords: PanelChords,
) -> PanelResult {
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
    let top_chord = chords.top.expect("stații");
    let bottom_chord = chords.bottom.expect("stații");
    let mx = [
        top_chord.max_utilization,
        bottom_chord.max_utilization,
        post.max_utilization,
        joint.as_ref().map_or(0.0, |j| j.report.max_utilization),
        screws.as_ref().map_or(0.0, |j| j.max_utilization),
    ]
    .into_iter()
    .fold(0.0, f64::max);
    PanelResult {
        model: pm,
        top_chord,
        bottom_chord,
        post,
        joint,
        screws,
        notes,
        max_utilization: mx,
    }
}
