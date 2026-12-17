//! Tije solicitate axial: smulgerea cuielor (8.3.2) și a șuruburilor (8.7.2), buloane întinse
//! (strivirea sub șaibă 8.5.2 și ruperea tijei).

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::fastener::{Fastener, FastenerKind};

/// γM2 pentru ruperea tijei din oțel la întindere (SR EN 1993-1-8).
pub const GAMMA_M2: f64 = 1.25;

/// Capacitatea axială a unei tije.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxialCapacity {
    /// Partea din lemn (smulgere / strivire sub șaibă), caracteristică [N]
    pub f_ax_rk: f64,
    /// Ruperea tijei la întindere, de calcul [N] (deja împărțită la γM2)
    pub steel_rd: f64,
    /// Referința EC5 a părții din lemn
    pub reference: String,
    /// Explicație scurtă (ex. pătrunderea insuficientă)
    pub note: String,
}

/// Capacitatea axială pentru o tijă.
///
/// - `rho_point` / `rho_head`: ρk al piesei în care intră vârful, respectiv al celei de sub cap;
/// - `t_pen`: pătrunderea în piesa din vârf [mm]; `t_head`: grosimea piesei de sub cap [mm];
/// - `screw_angle_deg`: unghiul dintre axa șurubului și fibre (90° = perpendicular);
/// - `f_c90_k`: rezistența la compresiune ⊥ fibre a piesei de sub șaibă (buloane).
pub fn axial_capacity(
    f: &Fastener,
    rho_point: f64,
    rho_head: f64,
    t_pen: f64,
    t_head: f64,
    screw_angle_deg: f64,
    f_c90_k: f64,
) -> AxialCapacity {
    let d = f.d;
    let steel_rd = 0.9 * f.f_u * f.tensile_area() / GAMMA_M2;
    match f.kind {
        FastenerKind::NailSmooth => {
            let fax = 20e-6 * rho_point * rho_point;
            let fhead = 70e-6 * rho_head * rho_head;
            let red = if t_pen < 8.0 * d {
                0.0
            } else if t_pen < 12.0 * d {
                t_pen / (4.0 * d) - 2.0
            } else {
                1.0
            };
            let v = (fax * d * t_pen).min(fax * d * t_head + fhead * f.head_d().powi(2)) * red;
            AxialCapacity {
                f_ax_rk: v,
                steel_rd,
                reference: "EC5 8.3.2 (8.24)".into(),
                note: if red < 1.0 {
                    format!("pătrundere {t_pen:.0} mm < 12d: factor {red:.2}")
                } else {
                    String::new()
                },
            }
        }
        FastenerKind::NailRing => {
            let s = |r: f64| (r / 350.0).powi(2);
            let fax = f.f_ax_k.unwrap_or(4.5 * s(rho_point));
            let fhead = f.f_head_k.unwrap_or(9.0 * s(rho_head));
            let red = if t_pen < 6.0 * d {
                0.0
            } else if t_pen < 8.0 * d {
                t_pen / (2.0 * d) - 3.0
            } else {
                1.0
            };
            let v = (fax * d * t_pen).min(fhead * f.head_d().powi(2)) * red;
            AxialCapacity {
                f_ax_rk: v,
                steel_rd,
                reference: "EC5 8.3.2 (8.23)".into(),
                note: if f.f_ax_k.is_none() {
                    "fax,k / fhead,k orientative; se iau din declarația producătorului (SR EN 14592)"
                        .into()
                } else {
                    String::new()
                },
            }
        }
        FastenerKind::Screw => {
            let l_ef = (f.thread_length().min(t_pen) - d).max(0.0);
            let fax_k = 3.6e-3 * rho_point.powf(1.5);
            let a = screw_angle_deg.to_radians();
            let fax_a = fax_k / (a.sin().powi(2) + 1.5 * a.cos().powi(2));
            AxialCapacity {
                f_ax_rk: (PI * d * l_ef).powf(0.8) * fax_a,
                steel_rd,
                reference: "EC5 8.7.2 (8.38)–(8.40)".into(),
                note: format!("lungime filetată efectivă ℓef = {l_ef:.0} mm"),
            }
        }
        FastenerKind::Bolt => {
            let dw = f.washer_d();
            let aw = (PI / 4.0 * (dw * dw - (d + 1.0).powi(2))).max(0.0);
            AxialCapacity {
                f_ax_rk: 3.0 * f_c90_k * aw,
                steel_rd,
                reference: "EC5 8.5.2(2) (3·fc,90,k sub șaibă)".into(),
                note: format!("șaibă Ø{dw:.0} mm"),
            }
        }
        FastenerKind::Dowel => AxialCapacity {
            f_ax_rk: 0.0,
            steel_rd: 0.0,
            reference: "EC5 8.6".into(),
            note: "dornii nu preiau forțe axiale".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_nail_withdrawal() {
        // cui 4×100, ρk 350, pătrundere 60 mm (15d), t sub cap 40, cap 8 mm
        let n = Fastener::new(FastenerKind::NailSmooth, 4.0, 100.0, 600.0);
        let r = axial_capacity(&n, 350.0, 350.0, 60.0, 40.0, 90.0, 2.5);
        let fax = 20e-6 * 350.0f64.powi(2);
        let fhead = 70e-6 * 350.0f64.powi(2);
        let exp = (fax * 4.0 * 60.0).min(fax * 4.0 * 40.0 + fhead * 64.0);
        assert!((r.f_ax_rk - exp).abs() < 1e-9);
        // sub 8d nu se ia în calcul
        let r = axial_capacity(&n, 350.0, 350.0, 30.0, 40.0, 90.0, 2.5);
        assert_eq!(r.f_ax_rk, 0.0);
    }

    #[test]
    fn bolt_washer() {
        // M12, șaibă 36, C24 fc90 = 2,5: 3·2,5·π/4·(36² − 13²) = 6638 N
        let b = Fastener::bolt(12.0, 400.0);
        let r = axial_capacity(&b, 350.0, 350.0, 0.0, 0.0, 90.0, 2.5);
        assert!((r.f_ax_rk - 3.0 * 2.5 * PI / 4.0 * (36.0 * 36.0 - 169.0)).abs() < 1e-6);
        // tija: 0,9·400·84,3/1,25 ≈ 24,3 kN
        assert!((r.steel_rd - 24_280.0).abs() < 200.0, "{}", r.steel_rd);
    }

    #[test]
    fn screw_withdrawal() {
        // șurub 8×200, filet 120, pătrundere 100, ρk 350, perpendicular pe fibre
        let mut s = Fastener::new(FastenerKind::Screw, 8.0, 200.0, 800.0);
        s.thread_length = Some(120.0);
        let r = axial_capacity(&s, 350.0, 350.0, 100.0, 100.0, 90.0, 2.5);
        let exp = (PI * 8.0 * 92.0f64).powf(0.8) * 3.6e-3 * 350.0f64.powf(1.5);
        assert!((r.f_ax_rk - exp).abs() < 1e-6);
    }
}
