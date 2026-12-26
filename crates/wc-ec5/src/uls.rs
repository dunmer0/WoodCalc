//! Verificări SLU ale barelor din lemn cu secțiune dreptunghiulară
//! (SR EN 1995-1-1, cap. 6), pornind de la eforturi de calcul date.
//!
//! Convenții de semn (mărimile sunt tipizate cu `uom`; în JSON apar în
//! kN, kNm, m pentru lungimi de calcul și mm pentru dimensiuni):
//! - `n`: pozitiv = întindere, negativ = compresiune
//! - `m_y`: moment față de axa tare (încovoiere în planul lui `h`)
//! - `m_z`: moment față de axa slabă
//! - `v_z`, `v_y`: forțe tăietoare pe direcția lui `h`, respectiv `b`
//! - `m_x`: moment de torsiune (în jurul axei barei)

use serde::{Deserialize, Serialize};

use crate::builtup::BuiltUp;
use crate::spaced::SpacedColumn;
use wc_common::units::{
    in_m, in_mm, in_mm2, in_n_mm2, mm, n_mm2, ratio, serde_n_mm2, Length, Pressure,
};
use wc_common::{v, CheckResult, LoadDuration};
use wc_materials::coefficients as coef;
use wc_materials::{MaterialKind, RectSection};

mod types;
pub use types::*;
#[cfg(test)]
mod tests;

/// k_v, EC5 (6.62)–(6.63). `h` [mm] înălțimea grinzii.
pub fn notch_k_v(n: &Notch, h: f64, kind: MaterialKind) -> f64 {
    if n.opposite {
        return 1.0;
    }
    let k_n = match kind {
        MaterialKind::Solid => 5.0,
        MaterialKind::Glulam => 6.5,
        MaterialKind::Lvl => 4.5,
    };
    let alpha = (n.h_ef / h).clamp(1e-6, 1.0);
    if alpha >= 1.0 - 1e-12 {
        return 1.0;
    }
    let num = k_n * (1.0 + 1.1 * n.i.max(0.0).powf(1.5) / h.sqrt());
    let den = h.sqrt()
        * ((alpha * (1.0 - alpha)).sqrt()
            + 0.8 * n.x.max(0.0) / h * (1.0 / alpha - alpha * alpha).sqrt());
    (num / den).min(1.0)
}

/// k_shape la torsiune, secțiune dreptunghiulară: EC5 (6.15) în forma din amendamentul
/// A2:2014, min(1 + 0,05·h/b; 1,3). Forma din 2004, min(1 + 0,15·h/b; 2,0), dădea rezistențe
/// mai mari și a fost înlocuită.
pub fn k_shape_rect(s: &RectSection) -> f64 {
    let (a, b) = (in_mm(s.b), in_mm(s.h));
    let (small, big) = if a <= b { (a, b) } else { (b, a) };
    (1.0 + 0.05 * big / small).min(1.3)
}

/// Tensiunea maximă din torsiune pe secțiunea dreptunghiulară [N/mm²]:
/// τ = T·(3 + 1,8·b/h)/(h·b²), b latura mică (Roark, eroare < 5%). `t` [N·mm].
pub fn torsion_stress_rect(s: &RectSection, t: f64) -> f64 {
    let (a, b) = (in_mm(s.b), in_mm(s.h));
    let (small, big) = if a <= b { (a, b) } else { (b, a) };
    t.abs() * (3.0 + 1.8 * small / big) / (big * small * small)
}

pub fn design_strengths(m: &MemberDesign, duration: LoadDuration) -> DesignStrengths {
    let kind = m.material.kind();
    let p = m.material.props();
    let k_mod = coef::k_mod(kind, m.service_class, duration);
    let gm = coef::gamma_m(kind);
    let fd = |fk: Pressure| fk * (k_mod * m.k_sys / gm);
    let s = m.section;
    if let Some(lvl) = m.material.lvl() {
        // LVL pe cant: kh după înălțime la încovoierea pe axa tare, rezistențele „flat” la
        // încovoierea și forfecarea pe axa slabă; kl din lungimea piesei, când se știe (lungimea
        // de flambaj cea mai mare), și doar ca reducere
        let length = [m.stability.l_ef_y, m.stability.l_ef_z]
            .into_iter()
            .flatten()
            .fold(None, |a: Option<Length>, l| Some(a.map_or(l, |a| a.max(l))));
        let k_l = length.map_or(1.0, |l| coef::k_l_lvl(l, lvl.s).min(1.0));
        return DesignStrengths {
            k_mod,
            gamma_m: gm,
            f_m_y_d: fd(p.f_m_k) * coef::k_h_lvl(s.h, lvl.s),
            f_m_z_d: fd(n_mm2(lvl.f_m_flat_k)),
            f_t0_d: fd(p.f_t0_k) * k_l,
            f_c0_d: fd(p.f_c0_k),
            f_c90_d: fd(p.f_c90_k),
            f_v_d: fd(p.f_v_k),
            f_v_y_d: Some(fd(n_mm2(lvl.f_v_flat_k))),
        };
    }
    DesignStrengths {
        k_mod,
        gamma_m: gm,
        f_m_y_d: fd(p.f_m_k) * coef::k_h(kind, s.h, p.rho_k),
        f_m_z_d: fd(p.f_m_k) * coef::k_h(kind, s.b, p.rho_k),
        f_t0_d: fd(p.f_t0_k) * coef::k_h(kind, s.max_dim(), p.rho_k),
        f_c0_d: fd(p.f_c0_k),
        f_c90_d: fd(p.f_c90_k),
        f_v_d: fd(p.f_v_k),
        f_v_y_d: None,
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
    f_c0_k: Pressure,
    e0_05: Pressure,
    l_ef: Length,
    radius: Length,
) -> BucklingCoefs {
    buckling_at(kind, f_c0_k, e0_05, ratio(l_ef / radius))
}

/// Coeficienții de flambaj pentru o zveltețe dată (la stâlpii compuși, λ_ef din Anexa C).
pub fn buckling_at(
    kind: MaterialKind,
    f_c0_k: Pressure,
    e0_05: Pressure,
    lambda: f64,
) -> BucklingCoefs {
    let lambda_rel = lambda / std::f64::consts::PI * ratio(f_c0_k / e0_05).sqrt();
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
    #[serde(with = "serde_n_mm2")]
    pub sigma_m_crit: Pressure,
    pub lambda_rel_m: f64,
    pub k_crit: f64,
}

pub fn lateral_torsional(m: &MemberDesign, l_ef: Length) -> LtbCoefs {
    lateral_torsional_scaled(m, l_ef, 1.0)
}

/// `factor` = de câte ori crește σ_m,crit față de secțiunea `m` (piese prinse între ele)
fn lateral_torsional_scaled(m: &MemberDesign, l_ef: Length, factor: f64) -> LtbCoefs {
    let p = m.material.props();
    let s = m.section;
    let sigma_m_crit: Pressure = match m.material.kind() {
        // (6.32) lemn masiv de rășinoase cu secțiune dreptunghiulară
        MaterialKind::Solid => p.e0_05 * (s.b * s.b) / (s.h * l_ef) * 0.78,
        // (6.31) formula generală
        MaterialKind::Glulam | MaterialKind::Lvl => {
            (p.e0_05 * s.i_z() * p.g_05 * s.i_tor()).sqrt() / (l_ef * s.w_y())
                * std::f64::consts::PI
        }
    } * factor;
    let lambda_rel_m = ratio(p.f_m_k / sigma_m_crit).sqrt();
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

fn stress(symbol: &str, x: Pressure) -> wc_common::Value {
    v(symbol, in_n_mm2(x), "N/mm²")
}

/// Verifică o bară pentru un set de eforturi de calcul și clasa de durată a combinației.
pub fn check_member(m: &MemberDesign, f: &DesignForces, duration: LoadDuration) -> MemberReport {
    check_section(m, None, f, duration)
}

/// Verifică un stâlp din piese distanțate cu fururi (EC5 Anexa C.3). `m.section` = o piesă, cu
/// lățimea b pe direcția distanței dintre piese; `l_ef_z` = lungimea de flambaj pe direcția asta.
pub fn check_spaced(
    m: &MemberDesign,
    sp: &SpacedColumn,
    f: &DesignForces,
    duration: LoadDuration,
) -> MemberReport {
    check_section(m, Some(&BuiltUp::Spaced(*sp)), f, duration)
}

/// Verifică o secțiune din mai multe piese, distanțate (Anexa C.3) sau alăturate și prinse mecanic
/// (Anexa C.2). `m.section` = o piesă, cu lățimea b pe direcția în care se înșiră piesele.
pub fn check_built_up(
    m: &MemberDesign,
    c: &BuiltUp,
    f: &DesignForces,
    duration: LoadDuration,
) -> MemberReport {
    check_section(m, Some(c), f, duration)
}

fn check_section(
    m: &MemberDesign,
    sp: Option<&BuiltUp>,
    f: &DesignForces,
    duration: LoadDuration,
) -> MemberReport {
    check_section_with(m, sp, f, duration, design_strengths(m, duration))
}

/// Verificările secțiunii cu rezistențele de calcul date (situația normală sau cea de incendiu).
pub(crate) fn check_section_with(
    m: &MemberDesign,
    sp: Option<&BuiltUp>,
    f: &DesignForces,
    duration: LoadDuration,
    d: DesignStrengths,
) -> MemberReport {
    let given = m.stability;
    let resolved = MemberDesign {
        stability: given.effective(m.section.h),
        ..m.clone()
    };
    let m = &resolved;
    let kind = m.material.kind();
    let p = m.material.props();
    // la mai multe piese: aria, forfecarea și direcția h, ca la n piese alăturate
    let s = match sp {
        Some(c) => m.section.widened(c.n() as f64),
        None => m.section,
    };
    let km = coef::K_M_RECT;
    let mut checks = Vec::new();

    let sigma_my: Pressure = f.m_y.abs() / s.w_y();
    let sigma_mz: Pressure = match sp {
        Some(c) => n_mm2(c.bending_stress(
            wc_common::units::in_knm(f.m_z) * 1e6,
            wc_common::units::in_kn(f.v_y) * 1e3,
            m.stability.l_ef_z.map_or(0.0, in_mm),
            duration,
        )),
        None => f.m_z.abs() / s.w_z(),
    };
    let sigma_n: Pressure = f.n.abs() / s.area();
    let r = |a: Pressure, b: Pressure| ratio(a / b);
    let has_m = in_n_mm2(sigma_my) > EPS || in_n_mm2(sigma_mz) > EPS;
    let bend_terms = |sy: Pressure, sz: Pressure| {
        (
            r(sy, d.f_m_y_d) + km * r(sz, d.f_m_z_d),
            km * r(sy, d.f_m_y_d) + r(sz, d.f_m_z_d),
        )
    };
    let n_kn = wc_common::units::in_kn(f.n);

    if n_kn > EPS {
        // Întindere paralelă cu fibrele
        checks.push(CheckResult {
            reference: "EC5 6.1.2 (6.1)".into(),
            title: "Întindere paralelă cu fibrele".into(),
            utilization: r(sigma_n, d.f_t0_d),
            values: vec![stress("σt,0,d", sigma_n), stress("ft,0,d", d.f_t0_d)],
        });
        if has_m {
            let (a, b) = bend_terms(sigma_my, sigma_mz);
            let t = r(sigma_n, d.f_t0_d);
            checks.push(CheckResult {
                reference: "EC5 6.2.3 (6.17)/(6.18)".into(),
                title: "Întindere cu încovoiere".into(),
                utilization: (t + a).max(t + b),
                values: vec![
                    stress("σt,0,d", sigma_n),
                    stress("σm,y,d", sigma_my),
                    stress("σm,z,d", sigma_mz),
                ],
            });
        }
    } else if n_kn < -EPS {
        // Compresiune paralelă cu fibrele
        checks.push(CheckResult {
            reference: "EC5 6.1.4 (6.2)".into(),
            title: "Compresiune paralelă cu fibrele".into(),
            utilization: r(sigma_n, d.f_c0_d),
            values: vec![stress("σc,0,d", sigma_n), stress("fc,0,d", d.f_c0_d)],
        });
        let by = m
            .stability
            .l_ef_y
            .map(|l| buckling(kind, p.f_c0_k, p.e0_05, l, s.r_y()));
        let bz = m.stability.l_ef_z.map(|l| match sp {
            Some(c) => buckling_at(kind, p.f_c0_k, p.e0_05, c.lambda_ef(in_mm(l), duration)),
            None => buckling(kind, p.f_c0_k, p.e0_05, l, s.r_z()),
        });
        let lr = |b: &Option<BucklingCoefs>| b.map(|b| b.lambda_rel).unwrap_or(0.0);
        let (a, b) = bend_terms(sigma_my, sigma_mz);
        if lr(&by) <= 0.3 && lr(&bz) <= 0.3 {
            if has_m {
                let c = r(sigma_n, d.f_c0_d).powi(2);
                checks.push(CheckResult {
                    reference: "EC5 6.2.4 (6.19)/(6.20)".into(),
                    title: "Compresiune cu încovoiere".into(),
                    utilization: (c + a).max(c + b),
                    values: vec![
                        stress("σc,0,d", sigma_n),
                        stress("σm,y,d", sigma_my),
                        stress("σm,z,d", sigma_mz),
                    ],
                });
            }
        } else {
            let kcy = by.map(|b| b.k_c).unwrap_or(1.0);
            let kcz = bz.map(|b| b.k_c).unwrap_or(1.0);
            let mut vals = vec![stress("σc,0,d", sigma_n)];
            if let Some(b) = by {
                vals.extend([
                    v("Lf,y", in_m(m.stability.l_ef_y.unwrap()), "m"),
                    v("βy", given.beta_y.unwrap_or(1.0), "-"),
                    v("λy", b.lambda, "-"),
                    v("λrel,y", b.lambda_rel, "-"),
                    v("kc,y", b.k_c, "-"),
                ]);
            }
            let mut vals_z = None;
            if let Some(b) = bz {
                let lz = m.stability.l_ef_z.unwrap();
                let length = [
                    v("Lf,z", in_m(lz), "m"),
                    v("βz", given.beta_z.unwrap_or(1.0), "-"),
                ];
                let rel = v("λrel,z", b.lambda_rel, "-");
                let kc = v("kc,z", b.k_c, "-");
                if let Some(c) = sp {
                    // λ_ef are mărimile ei: verificarea pe z le arată doar pe acestea
                    let mut z = vec![stress("σc,0,d", sigma_n), v("λef", b.lambda, "-"), kc];
                    z.extend(length);
                    z.extend(c.lambda_values(in_mm(lz), duration));
                    z.push(rel);
                    vals_z = Some(z);
                } else {
                    vals.extend(length);
                    vals.extend([v("λz", b.lambda, "-"), rel, kc]);
                }
            }
            checks.push(CheckResult {
                reference: "EC5 6.3.2 (6.23)".into(),
                title: "Flambaj față de axa y-y (cu încovoiere)".into(),
                utilization: r(sigma_n, d.f_c0_d) / kcy + a,
                values: vals.clone(),
            });
            checks.push(CheckResult {
                reference: sp
                    .map_or("EC5 6.3.2 (6.24)", |c| c.buckling_label().0)
                    .into(),
                title: sp
                    .map_or("Flambaj față de axa z-z (cu încovoiere)", |c| {
                        c.buckling_label().1
                    })
                    .into(),
                utilization: r(sigma_n, d.f_c0_d) / kcz + b,
                values: vals_z.unwrap_or(vals),
            });
        }
    }

    if has_m && n_kn.abs() <= EPS {
        let (a, b) = bend_terms(sigma_my, sigma_mz);
        checks.push(CheckResult {
            reference: "EC5 6.1.6 (6.11)/(6.12)".into(),
            title: "Încovoiere".into(),
            utilization: a.max(b),
            values: vec![
                stress("σm,y,d", sigma_my),
                stress("fm,y,d", d.f_m_y_d),
                stress("σm,z,d", sigma_mz),
                stress("fm,z,d", d.f_m_z_d),
            ],
        });
    }

    // Deversare
    if let (Some(l), true) = (m.stability.l_ef_ltb, in_n_mm2(sigma_my) > EPS) {
        let k = sp.map_or(1.0, |c| c.ltb_factor(in_mm(l), duration));
        let lt = lateral_torsional_scaled(m, l, k);
        let mut vals = vec![
            v("Lef", in_m(l), "m"),
            stress("σm,crit", lt.sigma_m_crit),
            v("λrel,m", lt.lambda_rel_m, "-"),
            v("kcrit", lt.k_crit, "-"),
            stress("σm,d", sigma_my),
        ];
        let (reference, title, util) = if n_kn < -EPS {
            let kcz = m
                .stability
                .l_ef_z
                .map(|lz| match sp {
                    Some(c) => {
                        let l = c.lambda_ef(in_mm(lz), duration);
                        buckling_at(kind, p.f_c0_k, p.e0_05, l).k_c
                    }
                    None => buckling(kind, p.f_c0_k, p.e0_05, lz, s.r_z()).k_c,
                })
                .unwrap_or(1.0);
            vals.push(v("kc,z", kcz, "-"));
            (
                "EC5 6.3.3 (6.35)",
                "Deversare cu compresiune",
                (r(sigma_my, d.f_m_y_d) / lt.k_crit).powi(2) + r(sigma_n, d.f_c0_d) / kcz,
            )
        } else {
            (
                "EC5 6.3.3 (6.33)",
                "Deversare",
                r(sigma_my, d.f_m_y_d) / lt.k_crit,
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
    let a_ef = s.area() * kcr;
    // la LVL, forfecarea pe direcția lui b are rezistența ei (f_v,0,flat)
    let f_v_y_d = d.f_v_y_d.unwrap_or(d.f_v_d);
    for (vf, axis, fv) in [(f.v_z, "z", d.f_v_d), (f.v_y, "y", f_v_y_d)] {
        if wc_common::units::in_kn(vf).abs() > EPS {
            let tau: Pressure = vf.abs() / a_ef * 1.5;
            checks.push(CheckResult {
                reference: "EC5 6.1.7 (6.13)".into(),
                title: format!("Forfecare (V{axis})"),
                utilization: r(tau, fv),
                values: vec![v("kcr", kcr, "-"), stress("τd", tau), stress("fv,d", fv)],
            });
        }
    }
    let torque = wc_common::units::in_knm(f.m_x).abs() * 1e6;
    // Forfecare pe ambele direcții deodată. EC5 nu dă regula; se folosește forma pătratică
    // din DIN EN 1995-1-1/NA (NCI la 6.1.7). Cu torsiune, cele două forfecări intră în
    // interacțiunea de mai jos, deci verificarea aceasta ar fi o dublură.
    let shear_ratio =
        |vf, fv| wc_common::units::in_kn(vf).abs() * 1e3 * 1.5 / in_mm2(a_ef) / in_n_mm2(fv);
    let (ty, tz) = (shear_ratio(f.v_y, f_v_y_d), shear_ratio(f.v_z, d.f_v_d));
    let both_shears =
        wc_common::units::in_kn(f.v_y).abs() > EPS && wc_common::units::in_kn(f.v_z).abs() > EPS;
    if both_shears && torque <= EPS {
        checks.push(CheckResult {
            reference: "EC5 6.1.7 (combinare după DIN EN 1995-1-1/NA)".into(),
            title: "Forfecare pe două direcții (Vy + Vz)".into(),
            utilization: ty * ty + tz * tz,
            values: vec![v("τy/fv", ty, "-"), v("τz/fv", tz, "-")],
        });
    }

    // Crestătura de la reazem (6.5.2): τ = 1,5·V/(b_ef·h_ef) ≤ k_v·f_v,d, b_ef = k_cr·b
    if let Some(n) = m.bearing.and_then(|b| b.notch) {
        let vz = wc_common::units::in_kn(f.v_z).abs() * 1e3;
        if vz > EPS && n.h_ef > 0.0 {
            let h = in_mm(s.h);
            let kv = notch_k_v(&n, h, kind);
            let tau = 1.5 * vz / (kcr * in_mm(s.b) * n.h_ef);
            let fv = in_n_mm2(d.f_v_d);
            checks.push(CheckResult {
                reference: if n.opposite {
                    "EC5 6.5.2 (6.60), (6.61)".into()
                } else {
                    "EC5 6.5.2 (6.60), (6.62)".into()
                },
                title: "Forfecare la crestătura de la reazem".into(),
                utilization: tau / (kv * fv),
                values: vec![
                    v("h_ef", n.h_ef, "mm"),
                    v("α", n.h_ef / h, "-"),
                    v("x", n.x, "mm"),
                    v("i", n.i, "-"),
                    v("k_v", kv, "-"),
                    v("kcr", kcr, "-"),
                    v("τd", tau, "N/mm²"),
                    v("k_v·fv,d", kv * fv, "N/mm²"),
                ],
            });
        }
    }

    // Torsiune (6.1.8) și interacțiunea cu forfecarea
    let tq = torque;
    if tq > EPS {
        // piesele se răsucesc fiecare în parte
        let (one, share) = sp.map_or((s, 1.0), |c| (m.section, 1.0 / c.n() as f64));
        let tau_t = torsion_stress_rect(&one, tq * share);
        let ks = k_shape_rect(&one);
        let fv = in_n_mm2(d.f_v_d);
        checks.push(CheckResult {
            reference: "EC5 6.1.8 (6.14), (6.15) cu A2:2014".into(),
            title: "Torsiune".into(),
            utilization: tau_t / (ks * fv),
            values: vec![
                v("T", tq / 1e6, "kNm"),
                v("τtor,d", tau_t, "N/mm²"),
                v("kshape", ks, "-"),
                stress("fv,d", d.f_v_d),
            ],
        });
        // EC5 nu dă interacțiunea; se folosește forma din DIN EN 1995-1-1/NA (NCI la 6.1.8)
        if ty + tz > EPS {
            checks.push(CheckResult {
                reference: "EC5 6.1.7 + 6.1.8 (interacțiune după DIN EN 1995-1-1/NA)".into(),
                title: "Torsiune + forfecare".into(),
                utilization: tau_t / (ks * fv) + ty * ty + tz * tz,
                values: vec![
                    v("τtor/(kshape·fv)", tau_t / (ks * fv), "-"),
                    v("τy/fv", ty, "-"),
                    v("τz/fv", tz, "-"),
                ],
            });
        }
    }

    if let Some(c) = sp {
        checks.extend(c.checks(m, f, &d, duration));
    }

    // Compresiune perpendiculară pe fibre
    if let Some(bg) = m.bearing {
        let ext = bg.extension.max(mm(0.0)).min(mm(60.0));
        let a_ef = s.b * (bg.length + ext);
        let sigma: Pressure = bg.force.abs() / a_ef;
        checks.push(CheckResult {
            reference: "EC5 6.1.5 (6.3)".into(),
            title: "Compresiune perpendiculară pe fibre (reazem)".into(),
            utilization: r(sigma, d.f_c90_d) / bg.k_c90,
            values: vec![
                v("Aef", in_mm2(a_ef), "mm²"),
                stress("σc,90,d", sigma),
                v("kc,90", bg.k_c90, "-"),
                stress("fc,90,d", d.f_c90_d),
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
