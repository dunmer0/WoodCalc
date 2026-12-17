//! Verificări SLU ale barelor din lemn cu secțiune dreptunghiulară
//! (SR EN 1995-1-1, cap. 6), pornind de la eforturi de calcul date.
//!
//! Convenții de semn și unități:
//! - `n` [kN]: pozitiv = întindere, negativ = compresiune
//! - `m_y` [kNm]: moment față de axa tare (încovoiere în planul lui `h`)
//! - `m_z` [kNm]: moment față de axa slabă
//! - `v_z`, `v_y` [kN]: forțe tăietoare pe direcția lui `h`, respectiv `b`
//! - lungimi de flambaj în m, dimensiuni secțiune în mm, tensiuni în N/mm²

use serde::{Deserialize, Serialize};

use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_materials::coefficients as coef;
use wc_materials::{MaterialKind, RectSection, StrengthClass};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub m_y: f64,
    #[serde(default)]
    pub m_z: f64,
    #[serde(default)]
    pub v_z: f64,
    #[serde(default)]
    pub v_y: f64,
}

impl DesignForces {
    pub fn scaled(&self, f: f64) -> Self {
        Self {
            n: self.n * f,
            m_y: self.m_y * f,
            m_z: self.m_z * f,
            v_z: self.v_z * f,
            v_y: self.v_y * f,
        }
    }
    pub fn add(&self, o: &Self) -> Self {
        Self {
            n: self.n + o.n,
            m_y: self.m_y + o.m_y,
            m_z: self.m_z + o.m_z,
            v_z: self.v_z + o.v_z,
            v_y: self.v_y + o.v_y,
        }
    }
}

/// Date de stabilitate. `None` = bara este blocată pe direcția respectivă.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Stability {
    /// Lungimea de flambaj pentru flambajul față de axa y-y (în planul lui h) [m]
    #[serde(default)]
    pub l_ef_y: Option<f64>,
    /// Lungimea de flambaj pentru flambajul față de axa z-z (în planul lui b) [m]
    #[serde(default)]
    pub l_ef_z: Option<f64>,
    /// Lungimea efectivă pentru deversare (EC5 Tabel 6.1) [m]
    #[serde(default)]
    pub l_ef_ltb: Option<f64>,
}

/// Rezemare pentru verificarea la compresiune perpendiculară pe fibre (EC5 6.1.5).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bearing {
    /// Reacțiunea de calcul [kN]
    pub force: f64,
    /// Lungimea de rezemare l [mm]
    pub length: f64,
    /// Majorarea lungimii de contact (max 30 mm pe fiecare parte, EC5 6.1.5(1)) [mm, total]
    #[serde(default)]
    pub extension: f64,
    /// kc,90 (1.0 implicit; 1.5 / 1.75 pentru reazeme discrete conform 6.1.5(4))
    #[serde(default = "one")]
    pub k_c90: f64,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberDesign {
    pub material: StrengthClass,
    pub section: RectSection,
    pub service_class: ServiceClass,
    /// ksys, EC5 6.6 (1.0 implicit, 1.1 pentru sisteme de elemente similare)
    #[serde(default = "one")]
    pub k_sys: f64,
    #[serde(default)]
    pub stability: Stability,
    #[serde(default)]
    pub bearing: Option<Bearing>,
}

/// Rezistențele de calcul folosite.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DesignStrengths {
    pub k_mod: f64,
    pub gamma_m: f64,
    pub f_m_y_d: f64,
    pub f_m_z_d: f64,
    pub f_t0_d: f64,
    pub f_c0_d: f64,
    pub f_c90_d: f64,
    pub f_v_d: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberReport {
    pub duration: LoadDuration,
    pub strengths: DesignStrengths,
    pub checks: Vec<CheckResult>,
    pub max_utilization: f64,
    pub ok: bool,
}

pub fn design_strengths(m: &MemberDesign, duration: LoadDuration) -> DesignStrengths {
    let kind = m.material.kind();
    let p = m.material.props();
    let k_mod = coef::k_mod(kind, m.service_class, duration);
    let gm = coef::gamma_m(kind);
    let fd = |fk: f64| k_mod * m.k_sys * fk / gm;
    let s = m.section;
    DesignStrengths {
        k_mod,
        gamma_m: gm,
        f_m_y_d: coef::k_h(kind, s.h, p.rho_k) * fd(p.f_m_k),
        f_m_z_d: coef::k_h(kind, s.b, p.rho_k) * fd(p.f_m_k),
        f_t0_d: coef::k_h(kind, s.b.max(s.h), p.rho_k) * fd(p.f_t0_k),
        f_c0_d: fd(p.f_c0_k),
        f_c90_d: fd(p.f_c90_k),
        f_v_d: fd(p.f_v_k),
    }
}

/// Coeficienți de flambaj pentru o direcție (EC5 6.3.2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BucklingCoefs {
    pub lambda: f64,
    pub lambda_rel: f64,
    pub k: f64,
    pub k_c: f64,
}

pub fn buckling(
    kind: MaterialKind,
    f_c0_k: f64,
    e0_05: f64,
    l_ef_m: f64,
    radius_mm: f64,
) -> BucklingCoefs {
    let lambda = l_ef_m * 1000.0 / radius_mm;
    let lambda_rel = lambda / std::f64::consts::PI * (f_c0_k / e0_05).sqrt();
    let k = 0.5 * (1.0 + coef::beta_c(kind) * (lambda_rel - 0.3) + lambda_rel * lambda_rel);
    let k_c = if lambda_rel <= 0.3 {
        1.0
    } else {
        (1.0 / (k + (k * k - lambda_rel * lambda_rel).sqrt())).min(1.0)
    };
    BucklingCoefs {
        lambda,
        lambda_rel,
        k,
        k_c,
    }
}

/// Coeficienți de deversare (EC5 6.3.3).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LtbCoefs {
    pub sigma_m_crit: f64,
    pub lambda_rel_m: f64,
    pub k_crit: f64,
}

pub fn lateral_torsional(m: &MemberDesign, l_ef_m: f64) -> LtbCoefs {
    let p = m.material.props();
    let s = m.section;
    let l = l_ef_m * 1000.0;
    let sigma_m_crit = match m.material.kind() {
        // (6.32) lemn masiv de rășinoase cu secțiune dreptunghiulară
        MaterialKind::Solid => 0.78 * s.b * s.b * p.e0_05 / (s.h * l),
        // (6.31) formula generală
        MaterialKind::Glulam => {
            std::f64::consts::PI * (p.e0_05 * s.i_z() * p.g_05 * s.i_tor()).sqrt() / (l * s.w_y())
        }
    };
    let lambda_rel_m = (p.f_m_k / sigma_m_crit).sqrt();
    let k_crit = if lambda_rel_m <= 0.75 {
        1.0
    } else if lambda_rel_m <= 1.4 {
        1.56 - 0.75 * lambda_rel_m
    } else {
        1.0 / (lambda_rel_m * lambda_rel_m)
    };
    LtbCoefs {
        sigma_m_crit,
        lambda_rel_m,
        k_crit,
    }
}

const EPS: f64 = 1e-12;

/// Verifică o bară pentru un set de eforturi de calcul și clasa de durată a combinației.
pub fn check_member(m: &MemberDesign, f: &DesignForces, duration: LoadDuration) -> MemberReport {
    let kind = m.material.kind();
    let p = m.material.props();
    let s = m.section;
    let d = design_strengths(m, duration);
    let km = coef::K_M_RECT;
    let mut checks = Vec::new();

    let sigma_my = f.m_y.abs() * 1e6 / s.w_y();
    let sigma_mz = f.m_z.abs() * 1e6 / s.w_z();
    let sigma_n = f.n.abs() * 1e3 / s.area();
    let has_m = sigma_my > EPS || sigma_mz > EPS;
    let bend_terms = |sy: f64, sz: f64| {
        (
            sy / d.f_m_y_d + km * sz / d.f_m_z_d,
            km * sy / d.f_m_y_d + sz / d.f_m_z_d,
        )
    };

    if f.n > EPS {
        // Întindere paralelă cu fibrele
        checks.push(CheckResult {
            reference: "EC5 6.1.2 (6.2)".into(),
            title: "Întindere paralelă cu fibrele".into(),
            utilization: sigma_n / d.f_t0_d,
            values: vec![
                v("σt,0,d", sigma_n, "N/mm²"),
                v("ft,0,d", d.f_t0_d, "N/mm²"),
            ],
        });
        if has_m {
            let (a, b) = bend_terms(sigma_my, sigma_mz);
            let t = sigma_n / d.f_t0_d;
            checks.push(CheckResult {
                reference: "EC5 6.2.3 (6.17)/(6.18)".into(),
                title: "Întindere cu încovoiere".into(),
                utilization: (t + a).max(t + b),
                values: vec![
                    v("σt,0,d", sigma_n, "N/mm²"),
                    v("σm,y,d", sigma_my, "N/mm²"),
                    v("σm,z,d", sigma_mz, "N/mm²"),
                ],
            });
        }
    } else if f.n < -EPS {
        // Compresiune paralelă cu fibrele
        checks.push(CheckResult {
            reference: "EC5 6.1.4 (6.2)".into(),
            title: "Compresiune paralelă cu fibrele".into(),
            utilization: sigma_n / d.f_c0_d,
            values: vec![
                v("σc,0,d", sigma_n, "N/mm²"),
                v("fc,0,d", d.f_c0_d, "N/mm²"),
            ],
        });
        let by = m
            .stability
            .l_ef_y
            .map(|l| buckling(kind, p.f_c0_k, p.e0_05, l, s.r_y()));
        let bz = m
            .stability
            .l_ef_z
            .map(|l| buckling(kind, p.f_c0_k, p.e0_05, l, s.r_z()));
        let lr = |b: &Option<BucklingCoefs>| b.map(|b| b.lambda_rel).unwrap_or(0.0);
        let (a, b) = bend_terms(sigma_my, sigma_mz);
        if lr(&by) <= 0.3 && lr(&bz) <= 0.3 {
            if has_m {
                let c = (sigma_n / d.f_c0_d).powi(2);
                checks.push(CheckResult {
                    reference: "EC5 6.2.4 (6.19)/(6.20)".into(),
                    title: "Compresiune cu încovoiere".into(),
                    utilization: (c + a).max(c + b),
                    values: vec![
                        v("σc,0,d", sigma_n, "N/mm²"),
                        v("σm,y,d", sigma_my, "N/mm²"),
                        v("σm,z,d", sigma_mz, "N/mm²"),
                    ],
                });
            }
        } else {
            let kcy = by.map(|b| b.k_c).unwrap_or(1.0);
            let kcz = bz.map(|b| b.k_c).unwrap_or(1.0);
            let mut vals = vec![v("σc,0,d", sigma_n, "N/mm²")];
            if let Some(b) = by {
                vals.extend([
                    v("λy", b.lambda, "-"),
                    v("λrel,y", b.lambda_rel, "-"),
                    v("kc,y", b.k_c, "-"),
                ]);
            }
            if let Some(b) = bz {
                vals.extend([
                    v("λz", b.lambda, "-"),
                    v("λrel,z", b.lambda_rel, "-"),
                    v("kc,z", b.k_c, "-"),
                ]);
            }
            checks.push(CheckResult {
                reference: "EC5 6.3.2 (6.23)".into(),
                title: "Flambaj față de axa y-y (cu încovoiere)".into(),
                utilization: sigma_n / (kcy * d.f_c0_d) + a,
                values: vals.clone(),
            });
            checks.push(CheckResult {
                reference: "EC5 6.3.2 (6.24)".into(),
                title: "Flambaj față de axa z-z (cu încovoiere)".into(),
                utilization: sigma_n / (kcz * d.f_c0_d) + b,
                values: vals,
            });
        }
    }

    if has_m && f.n.abs() <= EPS {
        let (a, b) = bend_terms(sigma_my, sigma_mz);
        checks.push(CheckResult {
            reference: "EC5 6.1.6 (6.11)/(6.12)".into(),
            title: "Încovoiere".into(),
            utilization: a.max(b),
            values: vec![
                v("σm,y,d", sigma_my, "N/mm²"),
                v("fm,y,d", d.f_m_y_d, "N/mm²"),
                v("σm,z,d", sigma_mz, "N/mm²"),
                v("fm,z,d", d.f_m_z_d, "N/mm²"),
            ],
        });
    }

    // Deversare
    if let (Some(l), true) = (m.stability.l_ef_ltb, sigma_my > EPS) {
        let lt = lateral_torsional(m, l);
        let mut vals = vec![
            v("σm,crit", lt.sigma_m_crit, "N/mm²"),
            v("λrel,m", lt.lambda_rel_m, "-"),
            v("kcrit", lt.k_crit, "-"),
            v("σm,d", sigma_my, "N/mm²"),
        ];
        let (reference, title, util) = if f.n < -EPS {
            let kcz = m
                .stability
                .l_ef_z
                .map(|lz| buckling(kind, p.f_c0_k, p.e0_05, lz, s.r_z()).k_c)
                .unwrap_or(1.0);
            vals.push(v("kc,z", kcz, "-"));
            (
                "EC5 6.3.3 (6.35)",
                "Deversare cu compresiune",
                (sigma_my / (lt.k_crit * d.f_m_y_d)).powi(2) + sigma_n / (kcz * d.f_c0_d),
            )
        } else {
            (
                "EC5 6.3.3 (6.33)",
                "Deversare",
                sigma_my / (lt.k_crit * d.f_m_y_d),
            )
        };
        checks.push(CheckResult {
            reference: reference.into(),
            title: title.into(),
            utilization: util,
            values: vals,
        });
    }

    // Forfecare
    let kcr = coef::k_cr(kind);
    let a_ef = kcr * s.area();
    for (vf, axis) in [(f.v_z, "z"), (f.v_y, "y")] {
        if vf.abs() > EPS {
            let tau = 1.5 * vf.abs() * 1e3 / a_ef;
            checks.push(CheckResult {
                reference: "EC5 6.1.7 (6.13)".into(),
                title: format!("Forfecare (V{axis})"),
                utilization: tau / d.f_v_d,
                values: vec![
                    v("kcr", kcr, "-"),
                    v("τd", tau, "N/mm²"),
                    v("fv,d", d.f_v_d, "N/mm²"),
                ],
            });
        }
    }

    // Compresiune perpendiculară pe fibre
    if let Some(bg) = m.bearing {
        let a_ef = s.b * (bg.length + bg.extension.clamp(0.0, 60.0));
        let sigma = bg.force.abs() * 1e3 / a_ef;
        checks.push(CheckResult {
            reference: "EC5 6.1.5 (6.3)".into(),
            title: "Compresiune perpendiculară pe fibre (reazem)".into(),
            utilization: sigma / (bg.k_c90 * d.f_c90_d),
            values: vec![
                v("Aef", a_ef, "mm²"),
                v("σc,90,d", sigma, "N/mm²"),
                v("kc,90", bg.k_c90, "-"),
                v("fc,90,d", d.f_c90_d, "N/mm²"),
            ],
        });
    }

    let max_utilization = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    MemberReport {
        duration,
        strengths: d,
        ok: max_utilization <= 1.0 + 1e-9,
        max_utilization,
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beam(b: f64, h: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::new(b, h),
            service_class: ServiceClass::SC1,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        }
    }

    fn find<'a>(r: &'a MemberReport, reference: &str) -> &'a CheckResult {
        r.checks
            .iter()
            .find(|c| c.reference.contains(reference))
            .expect(reference)
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    #[test]
    fn bending_c24() {
        // fm,d = 0.8·24/1.3 = 14.769; σ = 8e6/(100·200²/6) = 12.0
        let r = check_member(
            &beam(100.0, 200.0),
            &DesignForces {
                m_y: 8.0,
                ..Default::default()
            },
            LoadDuration::MediumTerm,
        );
        close(r.strengths.f_m_y_d, 14.7692);
        close(find(&r, "6.1.6").utilization, 12.0 / 14.7692);
    }

    #[test]
    fn shear_c24() {
        // τ = 1.5·10000/(0.67·100·200) = 1.1194; fv,d = 0.8·4/1.3 = 2.4615
        let r = check_member(
            &beam(100.0, 200.0),
            &DesignForces {
                v_z: 10.0,
                ..Default::default()
            },
            LoadDuration::MediumTerm,
        );
        close(find(&r, "6.1.7").utilization, 1.11940 / 2.46154);
    }

    #[test]
    fn column_buckling_c24() {
        // 100x100, l = 3 m, N = -30 kN: λrel = 1.7621, kc = 0.2846, util ≈ 0.8157
        let mut m = beam(100.0, 100.0);
        m.stability.l_ef_y = Some(3.0);
        m.stability.l_ef_z = Some(3.0);
        let r = check_member(
            &m,
            &DesignForces {
                n: -30.0,
                ..Default::default()
            },
            LoadDuration::MediumTerm,
        );
        let c = find(&r, "6.23");
        let kc = c.values.iter().find(|v| v.symbol == "kc,y").unwrap().value;
        assert!((kc - 0.2846).abs() < 5e-4, "kc = {kc}");
        assert!(
            (c.utilization - 0.8157).abs() < 2e-3,
            "u = {}",
            c.utilization
        );
    }

    #[test]
    fn kh_increases_small_sections() {
        let r = check_member(
            &beam(50.0, 100.0),
            &DesignForces {
                m_y: 1.0,
                ..Default::default()
            },
            LoadDuration::MediumTerm,
        );
        assert!(r.strengths.f_m_y_d > 14.7692);
    }

    #[test]
    fn ltb_solid() {
        // 60x240, lef = 4 m: σcrit = 0.78·60²·7400/(240·4000) = 21.645; λrel,m = 1.0530; kcrit = 0.7703
        let mut m = beam(60.0, 240.0);
        m.stability.l_ef_ltb = Some(4.0);
        let r = check_member(
            &m,
            &DesignForces {
                m_y: 5.0,
                ..Default::default()
            },
            LoadDuration::MediumTerm,
        );
        let c = find(&r, "6.33");
        let kcrit = c.values.iter().find(|v| v.symbol == "kcrit").unwrap().value;
        close(kcrit, 1.56 - 0.75 * (24.0f64 / 21.645).sqrt());
    }

    #[test]
    fn tension_bending() {
        let r = check_member(
            &beam(100.0, 200.0),
            &DesignForces {
                n: 50.0,
                m_y: 4.0,
                ..Default::default()
            },
            LoadDuration::ShortTerm,
        );
        // ft0,d = 0.9·14.5/1.3 = 10.0385, kh(200)=1; σt = 2.5; fm,d = 16.615; σm = 6.0
        close(find(&r, "6.17").utilization, 2.5 / 10.0385 + 6.0 / 16.6154);
    }
}
