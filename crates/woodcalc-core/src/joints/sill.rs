//! Compresiune perpendiculară pe fibre sub un element care reazemă pe o grindă culcată
//! (pop pe talpă, căprior pe cosoroabă), EC5 6.1.5.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
use wc_common::units::{in_mm, kn, mm};
use wc_ec5::{check_member, Bearing, DesignForces, MemberDesign, MemberReport, Stability};
use wc_materials::{MaterialKind, RectSection};

/// kc,90 pentru o grindă rezemată continuu, cu forțe la distanță l1 ≥ 2h (EC5 6.1.5(4)):
/// 1,25 lemn masiv de rășinoase, 1,5 lemn lamelat încleiat; altfel (LVL) 1,0.
pub fn k_c90_continuous(beam: &MemberDesign, spacing_mm: f64) -> f64 {
    if spacing_mm < 2.0 * in_mm(beam.section.h) {
        return 1.0;
    }
    match beam.material.kind() {
        MaterialKind::Solid => 1.25,
        MaterialKind::Glulam => 1.5,
        MaterialKind::Lvl => 1.0,
    }
}

/// Verificarea tălpii de sub un pop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SillResult {
    /// Forța de compresiune de calcul maximă din pop [kN]
    pub force_d: f64,
    pub combination: String,
    pub report: MemberReport,
    pub max_utilization: f64,
}

/// Talpa (grindă culcată pe placă / planșeu) sub un pop: strivirea sub pop.
///
/// - `n_per_action`: forța axială în pop pe acțiuni [kN, negativ = compresiune];
/// - `post`: secțiunea popului (b pe lățimea tălpii, h în lungul ei);
/// - `at_end`: popul e la capătul tălpii (lungimea de contact crește doar pe o parte).
pub fn check_post_on_sill(
    sill: &MemberDesign,
    post: RectSection,
    actions: &[Action],
    n_per_action: &[f64],
    at_end: bool,
) -> SillResult {
    let mut mem = sill.clone();
    mem.stability = Stability::default();
    // lățimea de contact: cea mai mică dintre lățimea popului și a tălpii
    mem.section = RectSection::new(
        if post.b < sill.section.b {
            post.b
        } else {
            sill.section.b
        },
        sill.section.h,
    );
    let k_c90 = k_c90_continuous(sill, f64::INFINITY);
    let mut best: Option<(f64, String, MemberReport)> = None;
    for c in combinations::uls(actions) {
        let nd: f64 = c.factors.iter().zip(n_per_action).map(|(f, n)| f * n).sum();
        let f = (-nd).max(0.0);
        mem.bearing = Some(Bearing {
            force: kn(f),
            length: post.h,
            extension: mm(if at_end { 30.0 } else { 60.0 }),
            k_c90,
            notch: None,
        });
        let rep = check_member(&mem, &DesignForces::default(), c.duration);
        if best
            .as_ref()
            .is_none_or(|b| rep.max_utilization > b.2.max_utilization)
        {
            best = Some((f, c.name.clone(), rep));
        }
    }
    let (force_d, combination, report) = best.unwrap_or_else(|| {
        (
            0.0,
            String::new(),
            check_member(
                &mem,
                &DesignForces::default(),
                wc_common::LoadDuration::Permanent,
            ),
        )
    });
    SillResult {
        force_d,
        combination,
        max_utilization: report.max_utilization,
        report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_actions::ActionKind;
    use wc_common::ServiceClass;
    use wc_materials::StrengthClass;

    #[test]
    fn post_on_sill_hand_calc() {
        // pop 150×150 pe talpă 150×150 C24, N_G = −20 kN → 27 kN; A_ef = 150·(150 + 60)
        // σ = 27000 / 31500 = 0,857 N/mm²; fc,90,d = kmod 0,6 · 2,5 / 1,3 = 1,154; kc,90 = 1,25
        let sill = MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(150.0, 150.0),
            service_class: ServiceClass::SC2,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        };
        let r = check_post_on_sill(
            &sill,
            RectSection::mm(150.0, 150.0),
            &[Action::new("G", ActionKind::Permanent)],
            &[-20.0],
            false,
        );
        assert!((r.force_d - 27.0).abs() < 1e-9);
        let expected = (27000.0 / 31500.0) / (0.6 * 2.5 / 1.3) / 1.25;
        assert!(
            (r.max_utilization - expected).abs() < 1e-6,
            "{} vs {expected}",
            r.max_utilization
        );
    }
}
