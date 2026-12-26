//! Componenta orizontală preluată de pană, când căpriorii sunt fixați pe ea (chertați și bătuți
//! în cuie): pana se încovoaie și în plan orizontal, între popi (capetele popilor sunt ținute
//! transversal de clești sau contrafișe transversale), deci la încovoiere oblică (EC5 6.1.6, 6.3).
//!
//! Toți căpriorii dau aceeași forță orizontală, deci eforturile orizontale sunt cazul unitar
//! (1 kN la fiecare căprior) × forța pe căprior din combinație. Verificarea penei se refac în
//! fiecare stație a fiecărei combinații, cu m_y / v_z din calculul vertical și m_z / v_y din cel
//! orizontal.

use serde::{Deserialize, Serialize};
use wc_common::math::argmax_by;
use wc_common::units::{in_kn, in_knm, in_m, kn, knm, m};
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport};
use wc_statics::{solve, BeamLoad, BeamModel, LoadDirection, Stiffness, SupportKind};

use crate::beam_analysis::{BeamAnalysis, DiagramPoint};

/// Forțele orizontale pe pană.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PurlinLateral {
    /// Forța orizontală de la un căprior, pe acțiunile penei [kN, pozitiv = spre coamă]
    pub h_per_action: Vec<f64>,
    /// Valoarea de calcul maximă de la un căprior [kN]
    pub h_d: f64,
    /// Forța orizontală de calcul maximă la capul fiecărui pop [kN] (de preluat cu clești /
    /// contrafișe transversale)
    pub post_top_d: Vec<f64>,
}

struct UnitCase {
    /// (x, M [kNm], V [kN]) pe toată pana, în ordinea lui x
    pts: Vec<(f64, f64, f64)>,
    /// Reacțiunea la fiecare pop [kN]
    reactions: Vec<f64>,
}

fn unit_case(
    length: f64,
    posts: &[f64],
    rafters: &[f64],
    member: &MemberDesign,
) -> Option<UnitCase> {
    let mut xs: Vec<f64> = posts.to_vec();
    xs.sort_by(f64::total_cmp);
    if xs.is_empty() {
        return None;
    }
    let (x0, xe) = (xs[0], xs[xs.len() - 1]);
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, xs.len() - 1));
    if xs.len() < 2 {
        return None;
    }
    let model = BeamModel {
        spans: xs.windows(2).map(|w| m(w[1] - w[0])).collect(),
        supports,
        cantilever_left: (x0 > 1e-9).then(|| m(x0)),
        cantilever_right: (length - xe > 1e-9).then(|| m(length - xe)),
        slope_deg: 0.0,
        hinges: vec![],
    };
    let p = member.material.props();
    let frame = model
        .to_frame(Stiffness {
            e: p.e0_mean,
            g: p.g_mean,
            area: member.section.area(),
            inertia: member.section.i_z(),
        })
        .ok()?;
    let loads = unit_rafter_loads(rafters, length);
    let r = solve(&frame, &model.load_case(&loads).ok()?).ok()?;
    let mut pts = Vec::new();
    for part in model.parts() {
        for s in &r.members[part.member].stations {
            pts.push((in_m(part.x_start + s.x), in_knm(s.m), in_kn(s.v)));
        }
    }
    let reactions = model
        .support_nodes()
        .iter()
        .enumerate()
        .map(|(i, _)| in_kn(r.reactions[i].fz))
        .collect();
    Some(UnitCase { pts, reactions })
}

/// Valoarea diagramei unitare la abscisa x (interpolare liniară; diagramele sunt liniare pe
/// porțiuni între forțe, iar stațiile conțin toate punctele de frângere). La un salt (aceeași
/// abscisă de două ori) se ia valoarea cea mai mare în modul.
fn at(pts: &[(f64, f64, f64)], x: f64) -> (f64, f64) {
    let same: Vec<_> = pts.iter().filter(|p| (p.0 - x).abs() < 1e-9).collect();
    if !same.is_empty() {
        let mm = same
            .iter()
            .map(|p| p.1)
            .fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a });
        let vv = same
            .iter()
            .map(|p| p.2)
            .fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a });
        return (mm, vv);
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a.0 <= x && x <= b.0 && b.0 - a.0 > 1e-12 {
            let t = (x - a.0) / (b.0 - a.0);
            return (a.1 + t * (b.1 - a.1), a.2 + t * (b.2 - a.2));
        }
    }
    (0.0, 0.0)
}

/// Adaugă componenta orizontală la verificarea penei. `h_per_action` e în ordinea acțiunilor
/// din `analysis.actions`.
pub fn apply_lateral(
    analysis: &mut BeamAnalysis,
    member: &MemberDesign,
    length: f64,
    posts: &[f64],
    rafters: &[f64],
    h_per_action: Vec<f64>,
) -> Option<PurlinLateral> {
    let u = unit_case(length, posts, rafters, member)?;
    let mut h_d = 0.0f64;
    let mut post_top_d = vec![0.0f64; u.reactions.len()];
    for combo in analysis.combos.iter_mut() {
        let h: f64 = combo
            .combination
            .factors
            .iter()
            .zip(&h_per_action)
            .map(|(f, x)| f * x)
            .sum();
        h_d = h_d.max(h.abs());
        for (d, r) in post_top_d.iter_mut().zip(&u.reactions) {
            *d = d.max((h * r).abs());
        }
        let mut mem = member.clone();
        if let Some(b) = mem.bearing.as_mut() {
            b.force = combo
                .reactions
                .iter()
                .map(|r| r.fz.abs())
                .fold(kn(0.0), |a, b| if b > a { b } else { a });
        }
        let mut best: Option<(MemberReport, DiagramPoint)> = None;
        for pt in combo.diagrams.iter().flatten() {
            let (mu, vu) = at(&u.pts, in_m(pt.x));
            let f = DesignForces {
                n: pt.n,
                m_y: pt.m,
                v_z: pt.v,
                m_z: knm(h * mu),
                v_y: kn(h * vu),
                m_x: knm(0.0),
            };
            let rep = check_member(&mem, &f, combo.combination.duration);
            if best
                .as_ref()
                .is_none_or(|(b, _)| rep.max_utilization > b.max_utilization)
            {
                best = Some((rep, *pt));
            }
        }
        if let Some((rep, gp)) = best {
            combo.report = rep;
            combo.governing_x = gp.x;
            combo.governing_n = gp.n;
            combo.governing_m = gp.m;
            combo.governing_v = gp.v;
        }
    }
    analysis.governing = argmax_by(&analysis.combos, |c| c.report.max_utilization);
    let uls = analysis
        .combos
        .iter()
        .map(|c| c.report.max_utilization)
        .fold(0.0, f64::max);
    let sls = analysis
        .sls
        .iter()
        .flat_map(|s| s.checks.iter())
        .map(|c| c.utilization)
        .fold(0.0, f64::max);
    analysis.max_utilization = uls.max(sls);
    analysis.ok = analysis.max_utilization <= 1.0 + 1e-9;
    Some(PurlinLateral {
        h_per_action,
        h_d,
        post_top_d,
    })
}

/// Câte o forță de 1 kN în dreptul fiecărui căprior de pe grindă: din ele ies momentul și
/// forța tăietoare pe unitatea de forță adusă de un căprior.
pub(super) fn unit_rafter_loads(rafters: &[f64], length: f64) -> Vec<BeamLoad> {
    rafters
        .iter()
        .filter(|&&x| (0.0..=length).contains(&x))
        .map(|&x| BeamLoad::Point {
            p: kn(1.0),
            x: m(x),
            direction: LoadDirection::GravityLength,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_common::ServiceClass;
    use wc_ec5::Stability;
    use wc_materials::{RectSection, StrengthClass};

    #[test]
    fn unit_case_two_posts() {
        let mem = MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(150.0, 200.0),
            service_class: ServiceClass::SC2,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        };
        // pană de 4 m pe doi popi la capete, un căprior la mijloc: M = 1·4/4 = 1, R = 0,5
        let u = unit_case(4.0, &[0.0, 4.0], &[2.0], &mem).unwrap();
        let (mm, _) = at(&u.pts, 2.0);
        assert!((mm.abs() - 1.0).abs() < 1e-9, "{mm}");
        let (m1, _) = at(&u.pts, 1.0);
        assert!((m1.abs() - 0.5).abs() < 1e-9, "{m1}");
        assert!(u.reactions.iter().all(|r| (r.abs() - 0.5).abs() < 1e-9));
    }
}
