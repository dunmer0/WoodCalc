//! Distanțe minime între tije și față de capete / margini, și numărul efectiv nef.
//!
//! Notații EC5 Fig. 8.7: a1 în lungul fibrelor, a2 perpendicular pe fibre, a3 față de capăt,
//! a4 față de margine; indicele t = capăt / margine solicitată, c = nesolicitată.

use serde::{Deserialize, Serialize};

use crate::fastener::Fastener;

/// Distanțele minime [mm].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MinSpacing {
    pub a1: f64,
    pub a2: f64,
    pub a3_t: f64,
    pub a3_c: f64,
    pub a4_t: f64,
    pub a4_c: f64,
    /// Referința tabelului
    pub table: &'static str,
}

/// Distanțele minime pentru unghiul α dintre forță și fibre.
/// `steel` = îmbinare oțel-lemn (la cuie a1 și a2 se înmulțesc cu 0,7, EC5 8.3.1.4(1)).
pub fn min_spacing(f: &Fastener, rho_k: f64, alpha_deg: f64, steel: bool) -> MinSpacing {
    spacing_table(f, rho_k, alpha_deg, steel, false)
}

/// Distanțele minime ale unui șurub lemn pe lemn. Șuruburile din ETA-11/0030, oricât de groase, se
/// bat la distanțele cuielor din Tabelul 8.2 (cu sau fără găuri), nu la cele ale buloanelor.
pub fn screw_spacing(f: &Fastener, rho_k: f64, alpha_deg: f64) -> MinSpacing {
    spacing_table(f, rho_k, alpha_deg, false, f.is_eta_screw())
}

fn spacing_table(
    f: &Fastener,
    rho_k: f64,
    alpha_deg: f64,
    steel: bool,
    as_nails: bool,
) -> MinSpacing {
    let a = alpha_deg.to_radians();
    let (c, s) = (a.cos().abs(), a.sin().abs());
    let d = f.d_ef();
    if f.nail_rules() || as_nails {
        let d = f.d;
        let small = d < 5.0;
        let mut out = if f.predrilled {
            MinSpacing {
                a1: (4.0 + c) * d,
                a2: (3.0 + s) * d,
                a3_t: (7.0 + 5.0 * c) * d,
                a3_c: 7.0 * d,
                a4_t: if small {
                    (3.0 + 2.0 * s) * d
                } else {
                    (3.0 + 4.0 * s) * d
                },
                a4_c: 3.0 * d,
                table: "EC5 Tabel 8.2 (cu găuri)",
            }
        } else if rho_k <= 420.0 {
            MinSpacing {
                a1: if small {
                    (5.0 + 5.0 * c) * d
                } else {
                    (5.0 + 7.0 * c) * d
                },
                a2: 5.0 * d,
                a3_t: (10.0 + 5.0 * c) * d,
                a3_c: 10.0 * d,
                a4_t: if small {
                    (5.0 + 2.0 * s) * d
                } else {
                    (5.0 + 5.0 * s) * d
                },
                a4_c: 5.0 * d,
                table: "EC5 Tabel 8.2 (fără găuri, ρk ≤ 420)",
            }
        } else {
            MinSpacing {
                a1: (7.0 + 8.0 * c) * d,
                a2: 7.0 * d,
                a3_t: (15.0 + 5.0 * c) * d,
                a3_c: 15.0 * d,
                a4_t: if small {
                    (7.0 + 2.0 * s) * d
                } else {
                    (7.0 + 5.0 * s) * d
                },
                a4_c: 7.0 * d,
                table: "EC5 Tabel 8.2 (fără găuri, 420 < ρk ≤ 500)",
            }
        };
        if steel {
            out.a1 *= 0.7;
            out.a2 *= 0.7;
        }
        return out;
    }
    let a4_t = ((2.0 + 2.0 * s) * d).max(3.0 * d);
    match f.kind {
        crate::FastenerKind::Dowel => MinSpacing {
            a1: (3.0 + 2.0 * c) * d,
            a2: 3.0 * d,
            a3_t: (7.0 * d).max(80.0),
            a3_c: ((7.0 * d).max(80.0) * s).max(3.0 * d),
            a4_t,
            a4_c: 3.0 * d,
            table: "EC5 Tabel 8.5",
        },
        _ => MinSpacing {
            a1: (4.0 + c) * d,
            a2: 4.0 * d,
            a3_t: (7.0 * d).max(80.0),
            a3_c: ((1.0 + 6.0 * s) * d).max(4.0 * d),
            a4_t,
            a4_c: 3.0 * d,
            table: "EC5 Tabel 8.4",
        },
    }
}

/// Depărtarea dintre două tije raportată la minime: `along` în lungul fibrelor, `across`
/// perpendicular; ≥ 1 = destul de departe. Pe același rând decide a1, pe aceeași coloană a2, iar la
/// găurile decalate elipsa de semiaxe a1 și a2 (EC5 dă doar cele două direcții).
pub fn pair_distance(along: f64, across: f64, a1: f64, a2: f64) -> f64 {
    (along / a1.max(1e-9)).hypot(across / a2.max(1e-9))
}

/// Cuie / șuruburi bătute din ambele fețe în aceleași poziții, într-o piesă de grosime `b`, cu
/// pătrunderea `t_pen`: utilizarea și referința. Cuiele se pot suprapune dacă b − t_pen > 4d
/// (EC5 8.3.1.1(7)); șuruburile groase nu trebuie să se întâlnească.
pub fn opposite_faces(f: &Fastener, b: f64, t_pen: f64) -> (f64, &'static str) {
    if f.nail_rules() {
        (4.0 * f.d / (b - t_pen).max(1e-9), "EC5 8.3.1.1(7)")
    } else {
        (2.0 * t_pen / b.max(1e-9), "geometrie")
    }
}

/// Raportul nef / n pentru un rând de `n` tije în lungul fibrelor, la distanța a1, cu forța la
/// unghiul α față de fibre. α = 0: (8.17) cuie / (8.34) buloane; α = 90°: nef = n; între ele se
/// interpolează liniar (EC5 8.5.1.1(4)).
pub fn k_ef(f: &Fastener, n: usize, a1: f64, alpha_deg: f64) -> f64 {
    if n <= 1 {
        return 1.0;
    }
    let nn = n as f64;
    let d = f.d_ef();
    let nef0 = if f.nail_rules() {
        // Tabel 8.1: kef după a1
        let r = a1 / f.d;
        let pts: &[(f64, f64)] = if f.predrilled {
            &[(4.0, 0.5), (7.0, 0.7), (10.0, 0.85), (14.0, 1.0)]
        } else {
            &[(7.0, 0.7), (10.0, 0.85), (14.0, 1.0)]
        };
        let kef = wc_common::math::interp_table(pts, r);
        nn.powf(kef)
    } else {
        nn.min(nn.powf(0.9) * (a1 / (13.0 * d)).powf(0.25))
    };
    let t = (alpha_deg.abs().min(90.0)) / 90.0;
    (nef0 + (nn - nef0) * t) / nn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FastenerKind;

    #[test]
    fn bolt_spacing_table_8_4() {
        let b = Fastener::bolt(12.0, 400.0);
        let s = min_spacing(&b, 350.0, 0.0, false);
        assert!((s.a1 - 60.0).abs() < 1e-9);
        assert!((s.a2 - 48.0).abs() < 1e-9);
        assert!((s.a3_t - 84.0).abs() < 1e-9);
        assert!((s.a4_t - 36.0).abs() < 1e-9);
        let s = min_spacing(&b, 350.0, 90.0, false);
        assert!((s.a1 - 48.0).abs() < 1e-9);
        assert!((s.a4_t - 48.0).abs() < 1e-9);
    }

    #[test]
    fn eta_screw_spacing_as_nails() {
        // ETA-11/0030, Ø8: fără găuri a1 = 12d, a3,t = 15d, a3,c = 10d; cu găuri 5d, 12d, 7d
        let mut f = Fastener::new(FastenerKind::Screw, 8.0, 200.0, 1000.0);
        f.m_y_k_nm = Some(20.1);
        let s = screw_spacing(&f, 350.0, 0.0);
        assert_eq!((s.a1, s.a3_t, s.a3_c), (96.0, 120.0, 80.0));
        f.predrilled = true;
        let s = screw_spacing(&f, 350.0, 0.0);
        assert_eq!((s.a1, s.a3_t, s.a3_c), (40.0, 96.0, 56.0));
    }

    #[test]
    fn nail_spacing() {
        let n = Fastener::new(FastenerKind::NailSmooth, 4.0, 100.0, 600.0);
        let s = min_spacing(&n, 350.0, 0.0, false);
        assert!((s.a1 - 40.0).abs() < 1e-9);
        assert!((s.a3_t - 60.0).abs() < 1e-9);
        let s = min_spacing(&n, 350.0, 0.0, true);
        assert!((s.a1 - 28.0).abs() < 1e-9);
    }

    #[test]
    fn nef_bolts() {
        // 4 buloane M12 la a1 = 84 (7d): nef = 4^0,9·(84/156)^0,25 = 3,48·0,8566 = 2,98
        let b = Fastener::bolt(12.0, 400.0);
        let k = k_ef(&b, 4, 84.0, 0.0);
        assert!((k * 4.0 - 4f64.powf(0.9) * (84.0f64 / 156.0).powf(0.25)).abs() < 1e-9);
        assert_eq!(k_ef(&b, 4, 84.0, 90.0), 1.0);
        assert_eq!(k_ef(&b, 1, 84.0, 0.0), 1.0);
    }

    #[test]
    fn nef_nails() {
        let n = Fastener::new(FastenerKind::NailSmooth, 4.0, 100.0, 600.0);
        // a1 = 10d → kef = 0,85
        let k = k_ef(&n, 5, 40.0, 0.0);
        assert!((k * 5.0 - 5f64.powf(0.85)).abs() < 1e-9);
        assert_eq!(k_ef(&n, 5, 56.0, 0.0), 1.0);
    }
}
