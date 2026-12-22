//! Chertarea (îmbinare prin prag, „Versatz”): o piesă comprimată (contrafișă, căprior, diagonală)
//! intră cu un prag de adâncime t_v în piesa care o primește (talpă, pană, stâlp) și îi transmite
//! forța prin contact. Verificări (EC5 6.2.2 și regulile uzuale din DIN EN 1995-1-1/NA, NCI NA.12.1):
//! - compresiunea pe fața pragului, oblic față de fibrele ambelor piese (EC5 (6.16), kc,90 = 1);
//! - forfecarea lemnului din fața pragului, pe lungimea l_v ≤ 8·t_v (EC5 6.1.7, b_ef = kcr·b);
//! - adâncimea pragului: t_v ≤ h/4 pentru α ≤ 50°, h/6 pentru α ≥ 60°, liniar între.
//!
//! Unități: N, mm, N/mm² în interior; forța la intrare în kN (pozitivă = compresiune).

use serde::{Deserialize, Serialize};
use wc_common::units::in_n_mm2;
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_materials::coefficients::{gamma_m, k_cr, k_mod};
use wc_materials::StrengthClass;

/// Forma pragului.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// Prag frontal („Stirnversatz”): fața pragului împarte în două unghiul exterior; forța face
    /// α/2 cu normala feței, iar fibrele ambelor piese tot α/2
    Front,
    /// Prag la călcâi („Fersenversatz”): fața pragului e perpendiculară pe piesa comprimată
    Heel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepJointSpec {
    pub kind: StepKind,
    /// Piesa comprimată și piesa care o primește
    pub strut: StrengthClass,
    pub chord: StrengthClass,
    /// Lățimea de contact [mm] (cea mai mică dintre lățimile pieselor)
    pub b: f64,
    /// Înălțimea piesei care primește [mm]
    pub chord_h: f64,
    /// Unghiul dintre piese [°]
    pub alpha_deg: f64,
    /// Adâncimea pragului [mm]
    pub t_v: f64,
    /// Lungimea lemnului din fața pragului (până la capătul piesei) [mm]
    pub l_v: f64,
    pub service_class: ServiceClass,
}

/// O ipoteză de calcul: forța de compresiune din piesa comprimată.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepCase {
    pub name: String,
    pub duration: LoadDuration,
    /// [kN], pozitivă = compresiune
    pub n: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepCaseResult {
    pub name: String,
    pub n: f64,
    pub checks: Vec<CheckResult>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepReport {
    pub geometry: Vec<CheckResult>,
    pub cases: Vec<StepCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
}

/// fc,α,k după EC5 (6.16) cu kc,90 = 1 [N/mm²].
pub fn f_c_alpha(c: StrengthClass, alpha_deg: f64) -> f64 {
    let p = c.props();
    let (fc0, fc90) = (in_n_mm2(p.f_c0_k), in_n_mm2(p.f_c90_k));
    let (s, co) = alpha_deg.to_radians().sin_cos();
    fc0 / (fc0 / fc90 * s * s + co * co)
}

/// Adâncimea maximă a pragului (NCI NA.12.1): h/4 până la 50°, h/6 de la 60°.
pub fn t_v_max(h: f64, alpha_deg: f64) -> f64 {
    let k = if alpha_deg <= 50.0 {
        4.0
    } else if alpha_deg >= 60.0 {
        6.0
    } else {
        4.0 + (alpha_deg - 50.0) / 10.0 * 2.0
    };
    h / k
}

pub fn check_step_joint(s: &StepJointSpec, cases: &[StepCase]) -> StepReport {
    let a = s.alpha_deg.clamp(1.0, 89.0);
    let mut geometry = Vec::new();
    let tmax = t_v_max(s.chord_h, a);
    geometry.push(CheckResult::new(
        "DIN EN 1995-1-1/NA NCI NA.12.1",
        "Adâncimea pragului",
        s.t_v / tmax,
        vec![
            v("t_v", s.t_v, "mm"),
            v("t_v,max", tmax, "mm"),
            v("h", s.chord_h, "mm"),
            v("α", a, "°"),
        ],
    ));
    let l_ef = s.l_v.min(8.0 * s.t_v);
    if s.l_v > 8.0 * s.t_v + 1e-9 {
        // informativ: lungimea care contează la forfecare
        geometry.push(CheckResult::new(
            "DIN EN 1995-1-1/NA NCI NA.12.1",
            "Lungimea de forfecare luată în calcul (l_v ≤ 8·t_v)",
            0.0,
            vec![v("l_v", s.l_v, "mm"), v("l_v,ef", l_ef, "mm")],
        ));
    }
    let (ang_strut, ang_chord, area_k) = match s.kind {
        // fața împarte unghiul: aria feței b·t_v/cos(α/2), forța normală F·cos(α/2)
        StepKind::Front => (a / 2.0, a / 2.0, (a / 2.0).to_radians().cos().powi(2)),
        // fața ⟂ pe piesa comprimată: aria b·t_v/sin α, forța normală F
        StepKind::Heel => (0.0, 90.0 - a, a.to_radians().sin()),
    };
    let kind_s = s.strut.kind();
    let kind_c = s.chord.kind();
    let cases: Vec<StepCaseResult> = cases
        .iter()
        .map(|c| {
            let f = c.n.max(0.0) * 1000.0;
            let mut checks = Vec::new();
            let sigma = f * area_k / (s.b * s.t_v);
            let fd = |cl: StrengthClass, ang: f64| {
                let k = k_mod(cl.kind(), s.service_class, c.duration);
                k * f_c_alpha(cl, ang) / gamma_m(cl.kind())
            };
            let (fs, fc) = (fd(s.strut, ang_strut), fd(s.chord, ang_chord));
            checks.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                "Compresiune pe fața pragului, piesa comprimată",
                sigma / fs,
                vec![
                    v("σc,α,d", sigma, "N/mm²"),
                    v("fc,α,d", fs, "N/mm²"),
                    v("α", ang_strut, "°"),
                ],
            ));
            checks.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                "Compresiune pe fața pragului, piesa care primește",
                sigma / fc,
                vec![
                    v("σc,α,d", sigma, "N/mm²"),
                    v("fc,α,d", fc, "N/mm²"),
                    v("α", ang_chord, "°"),
                ],
            ));
            let b_ef = k_cr(kind_c) * s.b;
            let tau = f * a.to_radians().cos() / (b_ef * l_ef);
            let p = s.chord.props();
            let fvd =
                k_mod(kind_c, s.service_class, c.duration) * in_n_mm2(p.f_v_k) / gamma_m(kind_c);
            checks.push(CheckResult::new_or_zero(
                "EC5 6.1.7 (6.13)",
                "Forfecarea lemnului din fața pragului",
                tau / fvd,
                vec![
                    v("τd", tau, "N/mm²"),
                    v("fv,d", fvd, "N/mm²"),
                    v("b_ef", b_ef, "mm"),
                    v("l_v,ef", l_ef, "mm"),
                ],
            ));
            let _ = kind_s;
            let max = checks.iter().map(|x| x.utilization).fold(0.0, f64::max);
            StepCaseResult {
                name: c.name.clone(),
                n: c.n,
                checks,
                max_utilization: max,
            }
        })
        .collect();
    let governing = (0..cases.len()).max_by(|&i, &j| {
        cases[i]
            .max_utilization
            .total_cmp(&cases[j].max_utilization)
    });
    let max_utilization = geometry
        .iter()
        .map(|x| x.utilization)
        .chain(cases.iter().map(|c| c.max_utilization))
        .fold(0.0, f64::max);
    StepReport {
        geometry,
        cases,
        governing,
        max_utilization,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> StepJointSpec {
        StepJointSpec {
            kind: StepKind::Front,
            strut: StrengthClass::C24,
            chord: StrengthClass::C24,
            b: 100.0,
            chord_h: 200.0,
            alpha_deg: 45.0,
            t_v: 40.0,
            l_v: 300.0,
            service_class: ServiceClass::SC1,
        }
    }

    #[test]
    fn front_notch_hand_values() {
        // F = 30 kN, α = 45°: σ = 30000·cos²(22,5°)/(100·40) = 6,40 N/mm²
        let r = check_step_joint(
            &spec(),
            &[StepCase {
                name: "x".into(),
                duration: LoadDuration::MediumTerm,
                n: 30.0,
            }],
        );
        let c = &r.cases[0].checks[0];
        assert!((c.values[0].value - 6.402).abs() < 1e-2, "{c:?}");
        // fc,22,5,k = 21/(8,4·0,1464 + 0,8536) = 10,08; ·0,8/1,3 = 6,20 N/mm²
        assert!((c.values[1].value - 6.20).abs() < 1e-2, "{c:?}");
        // τ = 30000·cos45/(0,67·100·300) = 1,055 N/mm² (l_v = 300 < 8·40)
        let t = &r.cases[0].checks[2];
        assert!((t.values[0].value - 1.0554).abs() < 1e-3, "{t:?}");
        // t_v,max = 200/4 = 50
        assert!((r.geometry[0].utilization - 0.8).abs() < 1e-9);
    }

    #[test]
    fn depth_limit_interpolates() {
        assert!((t_v_max(240.0, 55.0) - 48.0).abs() < 1e-9);
        assert!((t_v_max(240.0, 70.0) - 40.0).abs() < 1e-9);
    }

    #[test]
    fn tension_gives_nothing() {
        let r = check_step_joint(
            &spec(),
            &[StepCase {
                name: "x".into(),
                duration: LoadDuration::ShortTerm,
                n: -10.0,
            }],
        );
        assert!(r.cases[0].max_utilization.abs() < 1e-12);
    }
}
