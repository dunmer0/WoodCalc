//! Plăci metalice perforate (plăci multi-cui) pe ambele fețe ale îmbinării, SR EN 1995-1-1 8.8.
//!
//! Proprietățile plăcii (EN 14545, încercate după EN 1075) le dă producătorul; aici se calculează
//! rezistența de ancorare la unghiurile α și β (8.42–8.44), ancorarea (8.45–8.52) și capacitatea
//! plăcii pe o linie de îmbinare (8.53–8.60). Unități: N, mm, N/mm² (ancorare), N/mm (placă).

use serde::{Deserialize, Serialize};
use wc_common::{utilization, v, CheckResult};

/// γM pentru plăcile metalice perforate (EC5 Tabel 2.3).
pub const GAMMA_M_PUNCHED: f64 = 1.25;
/// Fâșia de lângă marginile lemnului care nu intră în aria efectivă (8.8.2) [mm].
pub const EDGE_STRIP: f64 = 5.0;

/// Proprietățile caracteristice ale unui tip de placă (din declarația producătorului).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PunchedPlate {
    #[serde(default)]
    pub name: String,
    /// Grosimea nominală [mm]
    pub t: f64,
    /// Rezistențele de ancorare f_a,0,0 și f_a,90,90 [N/mm²]
    pub f_a00: f64,
    pub f_a9090: f64,
    /// Constantele k1, k2 [N/mm² pe grad] și α0 [°] din (8.44)
    #[serde(default)]
    pub k1: f64,
    #[serde(default)]
    pub k2: f64,
    #[serde(default)]
    pub alpha0: f64,
    /// Capacitățile plăcii pe unitatea de lățime [N/mm]: întindere, compresiune, forfecare, pe
    /// direcția x (principală) și pe y
    pub f_t0: f64,
    pub f_c0: f64,
    pub f_v0: f64,
    pub f_t90: f64,
    pub f_c90: f64,
    pub f_v90: f64,
    /// γ0 [°] și k_v din (8.56), (8.60)
    #[serde(default)]
    pub gamma0: f64,
    #[serde(default)]
    pub k_v: f64,
    /// Modulul de lunecare pe unitatea de arie efectivă [N/mm³] (0 = lunecarea nu se ia în calcul)
    #[serde(default)]
    pub k_ser: f64,
}

impl PunchedPlate {
    /// f_a,α,0,k (8.44): placa la unghiul α față de forță, forța în lungul fibrelor.
    pub fn f_a_alpha0(&self, alpha: f64) -> f64 {
        let a = fold90(alpha);
        if a <= self.alpha0 {
            self.f_a00 + self.k1 * a
        } else {
            self.f_a00 + self.k1 * self.alpha0 + self.k2 * (a - self.alpha0)
        }
    }

    /// f_a,α,β,k (8.42), (8.43): α = unghiul dintre direcția x a plăcii și forță, β = unghiul
    /// dintre fibre și forță [°].
    pub fn f_a(&self, alpha: f64, beta: f64) -> f64 {
        let (a, b) = (fold90(alpha), fold90(beta));
        let by_sin = self.f_a00 - (self.f_a00 - self.f_a9090) * a.max(b).to_radians().sin();
        if b <= 45.0 {
            let fa0 = self.f_a_alpha0(a);
            (fa0 - (fa0 - self.f_a9090) * b / 45.0).max(by_sin)
        } else {
            by_sin
        }
    }
}

/// Unghiul adus în 0…90°.
fn fold90(a: f64) -> f64 {
    let a = a.abs() % 180.0;
    if a > 90.0 {
        180.0 - a
    } else {
        a
    }
}

/// Aria efectivă a unei plăci pe capătul unei piese: placa acoperă lungimea `length` de la capăt,
/// pe toată înălțimea `h`, fără fâșiile de 5 mm de la margini și fără 6·t de la capăt (8.8.2).
/// Întoarce (A_ef, h_ef). La o piesă continuă (`end` = false) nu se scade nimic la capăt.
pub fn effective_area(length: f64, h: f64, t: f64, end: bool) -> (f64, f64) {
    let h_ef = (h - 2.0 * EDGE_STRIP).max(0.0);
    let l_ef = (length - if end { 6.0 * t } else { 0.0 }).max(0.0);
    (h_ef * l_ef, h_ef)
}

/// Ancorarea unei plăci (8.45–8.52). `f` = forța pe o placă [N], `m` = momentul pe o placă [Nmm],
/// `a_ef`, `h_ef` = aria efectivă și înălțimea ei, `alpha`, `beta` [°].
#[allow(clippy::too_many_arguments)]
pub fn anchorage(
    p: &PunchedPlate,
    f: f64,
    m: f64,
    a_ef: f64,
    h_ef: f64,
    alpha: f64,
    beta: f64,
    kmod: f64,
    title: impl Into<String>,
) -> CheckResult {
    let tau_f = utilization(f.abs(), a_ef) * 1.0;
    // (8.48), (8.49): W_p aproximat
    let d = if h_ef > 0.0 {
        ((a_ef / h_ef).powi(2) + h_ef * h_ef).sqrt()
    } else {
        0.0
    };
    let w_p = a_ef * d / 4.0;
    let tau_m = utilization(m.abs(), w_p);
    let fa = p.f_a(alpha, beta);
    let fa_d = kmod * fa / GAMMA_M_PUNCHED;
    let fa00_d = kmod * p.f_a00 / GAMMA_M_PUNCHED;
    let u = utilization(tau_f, fa_d).powi(2) + utilization(tau_m, fa00_d).powi(2);
    let mut vals = vec![
        v("F_A,Ed", f.abs() / 1000.0, "kN"),
        v("A_ef", a_ef, "mm²"),
        v("τ_F,d", tau_f, "N/mm²"),
        v("α", fold90(alpha), "°"),
        v("β", fold90(beta), "°"),
        v("f_a,α,β,k", fa, "N/mm²"),
        v("kmod", kmod, ""),
        v("γM", GAMMA_M_PUNCHED, ""),
        v("f_a,α,β,d", fa_d, "N/mm²"),
    ];
    if m.abs() > 0.0 {
        vals.extend([
            v("M_A,Ed", m.abs() / 1e6, "kNm"),
            v("W_p", w_p, "mm³"),
            v("τ_M,d", tau_m, "N/mm²"),
            v("f_a,0,0,d", fa00_d, "N/mm²"),
        ]);
    }
    CheckResult::new_or_zero("EC5 8.8.5.1 (8.52)", title, u, vals)
}

/// Capacitatea plăcii pe o linie de îmbinare (8.53–8.60). `f` = forța pe o placă [N] (pozitivă =
/// îndepărtează piesele), la unghiul `alpha` față de direcția x a plăcii; `length` = dimensiunea
/// plăcii în lungul liniei [mm]; `gamma` = unghiul dintre direcția x și linie [°]. kmod = 1.
pub fn plate_capacity(
    p: &PunchedPlate,
    f: f64,
    alpha: f64,
    length: f64,
    gamma: f64,
    title: impl Into<String>,
) -> CheckResult {
    let (a, g) = (alpha.to_radians(), gamma.to_radians());
    let (fx, fy) = (f * a.cos(), f * a.sin());
    let fn0 = if fx > 0.0 { p.f_t0 } else { p.f_c0 };
    let fn90 = if fy > 0.0 { p.f_t90 } else { p.f_c90 };
    let k = if fx > 0.0 {
        1.0 + p.k_v * (2.0 * g).sin()
    } else {
        1.0
    };
    let g0 = p.gamma0.to_radians();
    let fx_rk = (fn0 * length * (g - g0 * (2.0 * g).sin()).sin())
        .abs()
        .max((p.f_v0 * length * g.cos()).abs());
    let fy_rk = (fn90 * length * g.cos())
        .abs()
        .max((k * p.f_v90 * length * g.sin()).abs());
    let (fx_rd, fy_rd) = (fx_rk / GAMMA_M_PUNCHED, fy_rk / GAMMA_M_PUNCHED);
    let u = utilization(fx.abs(), fx_rd).powi(2) + utilization(fy.abs(), fy_rd).powi(2);
    CheckResult::new_or_zero(
        "EC5 8.8.5.2 (8.55)",
        title,
        u,
        vec![
            v("F_x,Ed", fx / 1000.0, "kN"),
            v("F_y,Ed", fy / 1000.0, "kN"),
            v("ℓ", length, "mm"),
            v("γ", gamma, "°"),
            v("F_x,Rd", fx_rd / 1000.0, "kN"),
            v("F_y,Rd", fy_rd / 1000.0, "kN"),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate() -> PunchedPlate {
        PunchedPlate {
            name: "test".into(),
            t: 1.0,
            f_a00: 2.0,
            f_a9090: 1.0,
            k1: -0.01,
            k2: -0.005,
            alpha0: 30.0,
            f_t0: 120.0,
            f_c0: 80.0,
            f_v0: 50.0,
            f_t90: 60.0,
            f_c90: 40.0,
            f_v90: 30.0,
            gamma0: 10.0,
            k_v: 0.3,
            k_ser: 0.0,
        }
    }

    #[test]
    fn anchorage_strength_at_the_corners() {
        let p = plate();
        assert_eq!(p.f_a(0.0, 0.0), 2.0);
        assert!((p.f_a(90.0, 90.0) - 1.0).abs() < 1e-12);
        // (8.44): α = 20 ≤ α0 → 2 − 0,2; α = 60 → 2 − 0,3 − 0,15
        assert!((p.f_a_alpha0(20.0) - 1.8).abs() < 1e-12);
        assert!((p.f_a_alpha0(60.0) - 1.55).abs() < 1e-12);
        // (8.42), β = 0: max(f_a,α,0; f_a00 − Δ·sin α); la α = 60: max(1,55; 2 − 0,866) = 1,55
        assert!((p.f_a(60.0, 0.0) - 1.55).abs() < 1e-12);
        // (8.43), β = 60 > 45: 2 − 1·sin 60
        assert!((p.f_a(0.0, 60.0) - (2.0 - 60f64.to_radians().sin())).abs() < 1e-12);
        // β = 30, α = 0: max(2 − 1·30/45; 2 − sin 30) = max(1,333; 1,5)
        assert!((p.f_a(0.0, 30.0) - 1.5).abs() < 1e-12);
    }

    #[test]
    fn anchorage_by_hand() {
        let p = plate();
        // placă pe 150 mm de capăt, piesă de 100: A_ef = (100 − 10)·(150 − 6) = 12960 mm²
        let (a, h) = effective_area(150.0, 100.0, 1.0, true);
        assert_eq!((a, h), (12960.0, 90.0));
        // 10 kN pe placă: τ = 0,7716; f_a,d = 0,9·2/1,25 = 1,44 → (0,5358)² = 0,2871
        let c = anchorage(&p, 10_000.0, 0.0, a, h, 0.0, 0.0, 0.9, "");
        assert!((c.utilization - (10_000.0 / 12960.0 / 1.44f64).powi(2)).abs() < 1e-12);
        // cu moment: W_p = A·d/4, d = √(144² + 90²)
        let c2 = anchorage(&p, 10_000.0, 2e5, a, h, 0.0, 0.0, 0.9, "");
        let wp = a * (144f64.powi(2) + 90f64.powi(2)).sqrt() / 4.0;
        let exp = c.utilization + (2e5 / wp / 1.44f64).powi(2);
        assert!((c2.utilization - exp).abs() < 1e-12);
    }

    #[test]
    fn plate_capacity_on_a_splice_and_on_a_chord_line() {
        let p = plate();
        // înnădire: linia ⟂ pe direcția x (γ = 90°), întindere în lungul lui x
        // F_x,Rk = f_t0·ℓ·sin(90° − γ0·sin 180°) = 120·100
        let c = plate_capacity(&p, 6000.0, 0.0, 100.0, 90.0, "");
        assert!((c.utilization - (6000.0 / (12000.0 / 1.25f64)).powi(2)).abs() < 1e-9);
        // linia în lungul lui x (γ = 0): forfecare pe x, întindere pe y
        let c = plate_capacity(&p, 5000.0, 90.0, 200.0, 0.0, "");
        assert!((c.utilization - (5000.0 / (60.0 * 200.0 / 1.25f64)).powi(2)).abs() < 1e-9);
        let c = plate_capacity(&p, 5000.0, 0.0, 200.0, 0.0, "");
        assert!((c.utilization - (5000.0 / (50.0 * 200.0 / 1.25f64)).powi(2)).abs() < 1e-9);
        // compresiune pe y: f_c,90
        let c = plate_capacity(&p, 5000.0, -90.0, 200.0, 0.0, "");
        assert!((c.utilization - (5000.0 / (40.0 * 200.0 / 1.25f64)).powi(2)).abs() < 1e-9);
    }
}
