//! Diagrama de interacțiune N–M (EC5 6.2.3, 6.2.4, 6.3.2, 6.3.3).
//!
//! Pentru fiecare valoare a forței axiale se caută momentul maxim pe care îl acceptă fiecare
//! verificare de rezistență și stabilitate din [`check_member`]. Curbele folosesc chiar funcția
//! de verificare, deci diagrama spune exact ce spun și verificările.

use serde::{Deserialize, Serialize};
use wc_common::units::{in_kn, kn, knm};
use wc_common::LoadDuration;

use crate::uls::{check_member, design_strengths, DesignForces, MemberDesign};

/// Axa momentului de pe diagramă.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NmAxis {
    /// M_y (în planul lui h)
    Y,
    /// M_z (în planul lui b)
    Z,
}

/// O verificare: momentul maxim admis pentru fiecare N, în ordinea lui `NmDiagram::n`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NmCurve {
    pub reference: String,
    pub title: String,
    /// Momentul maxim [kNm]; `None` unde verificarea nu se aplică sau nu trece nici la M = 0
    pub m: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NmDiagram {
    pub axis: NmAxis,
    pub duration: LoadDuration,
    /// Momentul pe cealaltă axă, ținut constant [kNm]
    pub other_moment: f64,
    /// Forța axială [kN], de la compresiunea maximă (negativ) la întinderea maximă
    pub n: Vec<f64>,
    pub curves: Vec<NmCurve>,
    /// Înfășurătoarea: minimul curbelor [kNm]
    pub envelope: Vec<Option<f64>>,
    /// Indexul curbei determinante în fiecare punct
    pub governing: Vec<Option<usize>>,
    /// Capacitatea la întindere A·f_t,0,d [kN]
    pub n_t_rd: f64,
    /// Capacitatea la compresiune fără flambaj A·f_c,0,d [kN]
    pub n_c_rd: f64,
    /// Capacitatea la compresiune cu flambaj (M = 0) [kN]
    pub n_c_buckling: f64,
    /// Momentul capabil W·f_m,d [kNm]
    pub m_rd: f64,
}

/// Verificările de rezistență și stabilitate care depind de N și M (fără forfecare, reazem, torsiune).
fn is_nm_check(reference: &str) -> bool {
    [
        "6.1.2", "6.1.4", "6.1.6", "6.2.3", "6.2.4", "6.3.2", "6.3.3",
    ]
    .iter()
    .any(|r| reference.contains(r))
}

fn forces(axis: NmAxis, n: f64, m: f64, other: f64) -> DesignForces {
    let (my, mz) = match axis {
        NmAxis::Y => (m, other),
        NmAxis::Z => (other, m),
    };
    DesignForces {
        n: kn(n),
        m_y: knm(my),
        m_z: knm(mz),
        ..Default::default()
    }
}

/// Utilizările verificărilor N–M, cu titlul lor, pentru un set de eforturi.
fn nm_checks(m: &MemberDesign, f: &DesignForces, d: LoadDuration) -> Vec<(String, String, f64)> {
    check_member(m, f, d)
        .checks
        .into_iter()
        .filter(|c| is_nm_check(&c.reference))
        .map(|c| (c.reference, c.title, c.utilization))
        .collect()
}

/// Calculează diagrama N–M cu `steps` intervale pe axa N (minimum 4).
pub fn nm_diagram(
    member: &MemberDesign,
    duration: LoadDuration,
    axis: NmAxis,
    other_moment: f64,
    steps: usize,
) -> NmDiagram {
    let mut m = member.clone();
    m.bearing = None;
    let s = m.section;
    let d = design_strengths(&m, duration);
    let n_t_rd = in_kn(d.f_t0_d * s.area());
    let n_c_rd = in_kn(d.f_c0_d * s.area());
    let (w, fm) = match axis {
        NmAxis::Y => (s.w_y(), d.f_m_y_d),
        NmAxis::Z => (s.w_z(), d.f_m_z_d),
    };
    let m_rd = wc_common::units::in_knm(fm * w);

    // compresiunea capabilă cu flambaj: N la care verificările trec exact, cu M = 0
    let ok_at = |n: f64, mm: f64| {
        nm_checks(&m, &forces(axis, n, mm, other_moment), duration)
            .iter()
            .all(|c| c.2 <= 1.0)
    };
    let bisect = |mut lo: f64, mut hi: f64, ok: &dyn Fn(f64) -> bool| {
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if ok(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    };
    let n_c_buckling = if ok_at(-1e-6, 0.0) {
        bisect(0.0, n_c_rd * 1.001, &|c| ok_at(-c, 0.0))
    } else {
        0.0
    };
    let n_t_max = if ok_at(1e-6, 0.0) {
        bisect(0.0, n_t_rd * 1.001, &|t| ok_at(t, 0.0))
    } else {
        0.0
    };

    let steps = steps.max(4);
    let lo = -n_c_buckling;
    let hi = n_t_max;
    let mut n: Vec<f64> = (0..=steps)
        .map(|i| lo + (hi - lo) * i as f64 / steps as f64)
        .collect();
    // punctul N = 0 (încovoiere simplă) e mereu pe diagramă
    if !n.iter().any(|x| x.abs() < 1e-9) {
        n.push(0.0);
        n.sort_by(|a, b| a.partial_cmp(b).unwrap());
    }

    // momentul maxim pentru o verificare: utilizarea crește cu |M|
    let m_hi = 4.0 * m_rd.max(1e-9);
    let mut curves: Vec<NmCurve> = Vec::new();
    let m_eps = 1e-6 * m_rd.max(1e-9);
    for (i, &ni) in n.iter().enumerate() {
        // la M foarte mic apar și verificările combinate (6.17, 6.19, …)
        let at0 = nm_checks(&m, &forces(axis, ni, m_eps, other_moment), duration);
        for (reference, title, u0) in at0 {
            let idx = match curves.iter().position(|c| c.reference == reference) {
                Some(i) => i,
                None => {
                    curves.push(NmCurve {
                        reference: reference.clone(),
                        title: title.clone(),
                        m: Vec::new(),
                    });
                    curves.len() - 1
                }
            };
            let util = |mm: f64| {
                nm_checks(&m, &forces(axis, ni, mm, other_moment), duration)
                    .into_iter()
                    .find(|c| c.0 == reference)
                    .map(|c| c.2)
            };
            let value = if u0 > 1.0 + 1e-6 {
                None
            } else if util(m_hi).is_some_and(|u| u <= 1.0) {
                Some(m_hi)
            } else {
                // verificarea poate dispărea la M > 0 (ex. 6.1.4 → 6.2.4); atunci nu limitează
                Some(bisect(0.0, m_hi, &|mm| util(mm).is_none_or(|u| u <= 1.0)))
            };
            let c = &mut curves[idx];
            c.m.resize(i, None);
            c.m.push(value);
        }
    }
    for c in &mut curves {
        c.m.resize(n.len(), None);
    }
    // verificările fără M (6.1.2, 6.1.4) limitează doar N: nu sunt curbe de moment
    curves.retain(|c| c.m.iter().flatten().any(|v| *v < m_hi));

    let mut envelope = Vec::with_capacity(n.len());
    let mut governing = Vec::with_capacity(n.len());
    for i in 0..n.len() {
        let mut best: Option<(usize, f64)> = None;
        for (k, c) in curves.iter().enumerate() {
            if let Some(v) = c.m[i] {
                if best.is_none_or(|b| v < b.1) {
                    best = Some((k, v));
                }
            }
        }
        envelope.push(best.map(|b| b.1));
        governing.push(best.map(|b| b.0));
    }

    NmDiagram {
        axis,
        duration,
        other_moment,
        n,
        curves,
        envelope,
        governing,
        n_t_rd,
        n_c_rd,
        n_c_buckling,
        m_rd,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uls::Stability;
    use wc_common::units::m as meters;
    use wc_common::ServiceClass;
    use wc_materials::{RectSection, StrengthClass};

    fn member(l: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(100.0, 200.0),
            service_class: ServiceClass::SC1,
            k_sys: 1.0,
            stability: Stability {
                l_ef_y: Some(meters(l)),
                l_ef_z: Some(meters(1.0)),
                l_ef_ltb: None,
                ..Default::default()
            },
            bearing: None,
        }
    }

    #[test]
    fn envelope_matches_hand_formulas() {
        let mb = member(4.0);
        let dg = nm_diagram(&mb, LoadDuration::MediumTerm, NmAxis::Y, 0.0, 20);
        // la N = 0: M = W·fm,d
        let i0 = dg.n.iter().position(|x| x.abs() < 1e-9).unwrap();
        assert!((dg.envelope[i0].unwrap() - dg.m_rd).abs() < 1e-6 * dg.m_rd);
        // întindere: (6.17) liniar
        let last = dg.n.len() - 1;
        assert!((dg.n[last] - dg.n_t_rd).abs() < 1e-6 * dg.n_t_rd);
        let it = dg.n.iter().position(|x| *x > 0.4 * dg.n_t_rd).unwrap();
        let exp = dg.m_rd * (1.0 - dg.n[it] / dg.n_t_rd);
        assert!((dg.envelope[it].unwrap() - exp).abs() < 1e-6 * dg.m_rd);
        // compresiune cu flambaj: (6.23) N/(kc,y Nc) + M/Mrd = 1
        let s = mb.section;
        let p = mb.material.props();
        let kcy =
            crate::uls::buckling(mb.material.kind(), p.f_c0_k, p.e0_05, meters(4.0), s.r_y()).k_c;
        let kcz =
            crate::uls::buckling(mb.material.kind(), p.f_c0_k, p.e0_05, meters(1.0), s.r_z()).k_c;
        assert!((dg.n_c_buckling - kcy.min(kcz) * dg.n_c_rd).abs() < 1e-6 * dg.n_c_rd);
        let ic = 5;
        let nc = -dg.n[ic];
        let m23 = dg.m_rd * (1.0 - nc / (kcy * dg.n_c_rd));
        let m24 = dg.m_rd / 0.7 * (1.0 - nc / (kcz * dg.n_c_rd));
        assert!((dg.envelope[ic].unwrap() - m23.min(m24)).abs() < 1e-6 * dg.m_rd);
    }

    #[test]
    fn short_column_uses_square_term() {
        // fără flambaj (λrel ≤ 0,3): (6.19) (N/Nc)² + M/Mrd = 1
        let mut mb = member(0.2);
        mb.stability.l_ef_z = Some(meters(0.1));
        let dg = nm_diagram(&mb, LoadDuration::ShortTerm, NmAxis::Y, 0.0, 10);
        assert!((dg.n_c_buckling - dg.n_c_rd).abs() < 1e-6 * dg.n_c_rd);
        let i = 2;
        let r = -dg.n[i] / dg.n_c_rd;
        let exp = dg.m_rd * (1.0 - r * r);
        assert!((dg.envelope[i].unwrap() - exp).abs() < 1e-6 * dg.m_rd);
        assert!(dg.curves.iter().any(|c| c.reference.contains("6.19")));
    }
}
