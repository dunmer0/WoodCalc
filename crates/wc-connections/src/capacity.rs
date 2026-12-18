//! Capacitatea laterală a unei tije pe un plan de forfecare (EC5 8.2), în N.

use serde::{Deserialize, Serialize};

use crate::fastener::Fastener;

/// Rezistența la strivire locală (portanța) fh,k [N/mm²] în lemn masiv / lamelat de rășinoase.
///
/// - cuie d ≤ 8 mm și șuruburi d_ef ≤ 6 mm: (8.15) fără găuri, (8.16) cu găuri; unghiul nu contează;
/// - buloane, dorni, șuruburi d_ef > 6 mm, cuie d > 8 mm: (8.32) și (8.31) cu k90 (8.33) pentru
///   rășinoase.
pub fn f_h_k(f: &Fastener, rho_k: f64, alpha_deg: f64) -> f64 {
    let d = f.d_ef();
    // ETA-11/0030: șuruburi ⟂ fibre, fh independent de direcția forței, cu d exterior
    if f.nail_rules() || f.is_eta_screw() {
        if f.predrilled {
            0.082 * (1.0 - 0.01 * d) * rho_k
        } else {
            0.082 * rho_k * d.powf(-0.3)
        }
    } else {
        let fh0 = 0.082 * (1.0 - 0.01 * d) * rho_k;
        let k90 = 1.35 + 0.015 * d;
        let a = alpha_deg.to_radians();
        fh0 / (k90 * a.sin().powi(2) + a.cos().powi(2))
    }
}

/// Un mod de cedare Johansen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mode {
    /// Litera din EC5, ex. „8.6 (d)”
    pub name: String,
    /// Capacitatea pe un plan de forfecare [N]
    pub value: f64,
    /// Mod ductil (cu articulații plastice în tijă) – NP 005 (4.4)
    pub ductile: bool,
}

/// Configurația pentru formulele Johansen, cu grosimile efective deja stabilite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShearConfig {
    /// Lemn-lemn, o tăietură (8.6): t1 sub cap, t2 pătrunderea / piesa a doua
    TimberSingle {
        t1: f64,
        t2: f64,
        fh1: f64,
        fh2: f64,
    },
    /// Lemn-lemn, două tăieri (8.7): t1 piesele laterale, t2 piesa centrală
    TimberDouble {
        t1: f64,
        t2: f64,
        fh1: f64,
        fh2: f64,
    },
    /// Oțel-lemn, o tăietură (8.9 placă subțire, 8.10 groasă): t1 lemnul
    SteelSingle { t_steel: f64, t1: f64, fh: f64 },
    /// Oțel-lemn, placă centrală, două tăieri (8.11): t1 lemnul de pe fiecare parte
    SteelCenter { t1: f64, fh: f64 },
    /// Oțel-lemn, două plăci exterioare (8.12 subțiri, 8.13 groase): t2 lemnul central
    SteelOuter { t_steel: f64, t2: f64, fh: f64 },
}

/// Rezultatul: modurile și capacitatea caracteristică pe un plan de forfecare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShearCapacity {
    pub modes: Vec<Mode>,
    /// Fv,Rk pe un plan de forfecare [N]
    pub f_v_rk: f64,
    /// Capacitatea modurilor ductile, respectiv neductile (NP 005 4.4) [N]
    pub ductile: f64,
    pub brittle: f64,
}

struct Ctx {
    my: f64,
    d: f64,
    rope: f64,
    rope_limit: f64,
}

impl Ctx {
    /// Partea Johansen + efectul de frânghie Fax,Rk/4, limitat la `rope_limit` × partea Johansen.
    fn with_rope(&self, johansen: f64) -> f64 {
        johansen + (self.rope / 4.0).min(self.rope_limit * johansen).max(0.0)
    }
}

fn mode(name: &str, value: f64, ductile: bool) -> Mode {
    Mode {
        name: name.into(),
        value,
        ductile,
    }
}

fn summarize(modes: Vec<Mode>) -> ShearCapacity {
    let min_of = |p: &dyn Fn(&Mode) -> bool| {
        modes
            .iter()
            .filter(|m| p(m))
            .map(|m| m.value)
            .fold(f64::INFINITY, f64::min)
    };
    let f_v_rk = min_of(&|_| true);
    let ductile = min_of(&|m| m.ductile);
    let brittle = min_of(&|m| !m.ductile);
    ShearCapacity {
        modes,
        f_v_rk,
        ductile,
        brittle,
    }
}

/// Interpolarea liniară între placa subțire (t ≤ 0,5·d) și cea groasă (t ≥ d), EC5 8.2.3(1).
fn steel_blend(t_steel: f64, d: f64, thin: ShearCapacity, thick: ShearCapacity) -> ShearCapacity {
    let k = ((t_steel - 0.5 * d) / (0.5 * d)).clamp(0.0, 1.0);
    let lerp = |a: f64, b: f64| a + (b - a) * k;
    let mut modes = Vec::new();
    if k < 1.0 {
        modes.extend(thin.modes.iter().cloned());
    }
    if k > 0.0 {
        modes.extend(thick.modes.iter().cloned());
    }
    ShearCapacity {
        modes,
        f_v_rk: lerp(thin.f_v_rk, thick.f_v_rk),
        ductile: lerp(thin.ductile, thick.ductile),
        brittle: lerp(thin.brittle, thick.brittle),
    }
}

/// Modurile de cedare Johansen. `fax_rk` = capacitatea la smulgere pentru efectul de frânghie [N].
pub fn johansen(f: &Fastener, cfg: ShearConfig, fax_rk: f64) -> ShearCapacity {
    let c = Ctx {
        my: f.m_y_rk(),
        d: f.d_ef(),
        rope: fax_rk,
        rope_limit: f.rope_limit(),
    };
    let (my, d) = (c.my, c.d);
    match cfg {
        ShearConfig::TimberSingle { t1, t2, fh1, fh2 } => {
            let b = fh2 / fh1;
            let r = t2 / t1;
            let modes = vec![
                mode("8.6 (a)", fh1 * t1 * d, false),
                mode("8.6 (b)", fh2 * t2 * d, false),
                mode(
                    "8.6 (c)",
                    c.with_rope(
                        fh1 * t1 * d / (1.0 + b)
                            * ((b + 2.0 * b * b * (1.0 + r + r * r) + b.powi(3) * r * r).sqrt()
                                - b * (1.0 + r)),
                    ),
                    false,
                ),
                mode(
                    "8.6 (d)",
                    c.with_rope(
                        1.05 * fh1 * t1 * d / (2.0 + b)
                            * ((2.0 * b * (1.0 + b)
                                + 4.0 * b * (2.0 + b) * my / (fh1 * d * t1 * t1))
                                .sqrt()
                                - b),
                    ),
                    true,
                ),
                mode(
                    "8.6 (e)",
                    c.with_rope(
                        1.05 * fh1 * t2 * d / (1.0 + 2.0 * b)
                            * ((2.0 * b * b * (1.0 + b)
                                + 4.0 * b * (1.0 + 2.0 * b) * my / (fh1 * d * t2 * t2))
                                .sqrt()
                                - b),
                    ),
                    true,
                ),
                mode(
                    "8.6 (f)",
                    c.with_rope(1.15 * (2.0 * b / (1.0 + b)).sqrt() * (2.0 * my * fh1 * d).sqrt()),
                    true,
                ),
            ];
            summarize(modes)
        }
        ShearConfig::TimberDouble { t1, t2, fh1, fh2 } => {
            let b = fh2 / fh1;
            let modes = vec![
                mode("8.7 (g)", fh1 * t1 * d, false),
                mode("8.7 (h)", 0.5 * fh2 * t2 * d, false),
                mode(
                    "8.7 (j)",
                    c.with_rope(
                        1.05 * fh1 * t1 * d / (2.0 + b)
                            * ((2.0 * b * (1.0 + b)
                                + 4.0 * b * (2.0 + b) * my / (fh1 * d * t1 * t1))
                                .sqrt()
                                - b),
                    ),
                    true,
                ),
                mode(
                    "8.7 (k)",
                    c.with_rope(1.15 * (2.0 * b / (1.0 + b)).sqrt() * (2.0 * my * fh1 * d).sqrt()),
                    true,
                ),
            ];
            summarize(modes)
        }
        ShearConfig::SteelSingle { t_steel, t1, fh } => {
            let thin = summarize(vec![
                mode("8.9 (a)", 0.4 * fh * t1 * d, false),
                mode(
                    "8.9 (b)",
                    c.with_rope(1.15 * (2.0 * my * fh * d).sqrt()),
                    true,
                ),
            ]);
            let thick = summarize(vec![
                mode("8.10 (c)", fh * t1 * d, false),
                mode(
                    "8.10 (d)",
                    c.with_rope(fh * t1 * d * ((2.0 + 4.0 * my / (fh * d * t1 * t1)).sqrt() - 1.0)),
                    true,
                ),
                mode("8.10 (e)", c.with_rope(2.3 * (my * fh * d).sqrt()), true),
            ]);
            steel_blend(t_steel, d, thin, thick)
        }
        ShearConfig::SteelCenter { t1, fh } => summarize(vec![
            mode("8.11 (f)", fh * t1 * d, false),
            mode(
                "8.11 (g)",
                c.with_rope(fh * t1 * d * ((2.0 + 4.0 * my / (fh * d * t1 * t1)).sqrt() - 1.0)),
                true,
            ),
            mode("8.11 (h)", c.with_rope(2.3 * (my * fh * d).sqrt()), true),
        ]),
        ShearConfig::SteelOuter { t_steel, t2, fh } => {
            let thin = summarize(vec![
                mode("8.12 (j)", 0.5 * fh * t2 * d, false),
                mode(
                    "8.12 (k)",
                    c.with_rope(1.15 * (2.0 * my * fh * d).sqrt()),
                    true,
                ),
            ]);
            let thick = summarize(vec![
                mode("8.13 (l)", 0.5 * fh * t2 * d, false),
                mode("8.13 (m)", c.with_rope(2.3 * (my * fh * d).sqrt()), true),
            ]);
            steel_blend(t_steel, d, thin, thick)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fastener::FastenerKind;

    #[test]
    fn fh_bolt_angle() {
        // M12, ρk = 350: fh,0 = 0,082·0,88·350 = 25,26; k90 = 1,53; fh,90 = 16,51
        let b = Fastener::bolt(12.0, 400.0);
        let f0 = f_h_k(&b, 350.0, 0.0);
        assert!((f0 - 25.256).abs() < 1e-3, "{f0}");
        let f90 = f_h_k(&b, 350.0, 90.0);
        assert!((f90 - 25.256 / 1.53).abs() < 1e-3, "{f90}");
    }

    #[test]
    fn fh_nail() {
        // cui 4 mm fără găuri, ρk = 350: 0,082·350·4^-0,3 = 18,94
        let n = Fastener::new(FastenerKind::NailSmooth, 4.0, 100.0, 600.0);
        assert!((f_h_k(&n, 350.0, 0.0) - 18.94).abs() < 0.01);
        assert_eq!(f_h_k(&n, 350.0, 0.0), f_h_k(&n, 350.0, 90.0));
    }

    #[test]
    fn timber_single_bolt_reference() {
        // M12 4.6, C24 (ρk 350), t1 = t2 = 45 mm, α = 0, fără efect de frânghie.
        // Calcul de mână: fh = 25,26; My = 76 745; mod (d) = 1,05·25,26·45·12/3·(√(4 + 12·My/(fh·d·t²)) − 1)
        let b = Fastener::bolt(12.0, 400.0);
        let fh = f_h_k(&b, 350.0, 0.0);
        let r = johansen(
            &b,
            ShearConfig::TimberSingle {
                t1: 45.0,
                t2: 45.0,
                fh1: fh,
                fh2: fh,
            },
            0.0,
        );
        let my = b.m_y_rk();
        let md = 1.05 * fh * 45.0 * 12.0 / 3.0
            * ((4.0 + 12.0 * my / (fh * 12.0 * 45.0 * 45.0)).sqrt() - 1.0);
        let mf = 1.15 * (2.0 * my * fh * 12.0).sqrt();
        let mc = fh * 45.0 * 12.0 / 2.0 * ((1.0f64 + 2.0 * 3.0 + 1.0).sqrt() - 2.0);
        let expected = md.min(mf).min(mc).min(fh * 45.0 * 12.0);
        assert!(
            (r.f_v_rk - expected).abs() < 1e-6,
            "{} vs {expected}",
            r.f_v_rk
        );
        // valoare de ordinul a 6 kN pe tăietură
        assert!(r.f_v_rk > 5_000.0 && r.f_v_rk < 8_000.0, "{}", r.f_v_rk);
    }

    #[test]
    fn rope_effect_is_capped() {
        let b = Fastener::bolt(12.0, 400.0);
        let fh = f_h_k(&b, 350.0, 0.0);
        let cfg = ShearConfig::SteelCenter { t1: 60.0, fh };
        let none = johansen(&b, cfg, 0.0);
        let huge = johansen(&b, cfg, 1e9);
        // la buloane efectul de frânghie e cel mult 25% din partea Johansen
        let h0 = none
            .modes
            .iter()
            .find(|m| m.name == "8.11 (h)")
            .unwrap()
            .value;
        let h1 = huge
            .modes
            .iter()
            .find(|m| m.name == "8.11 (h)")
            .unwrap()
            .value;
        assert!((h1 / h0 - 1.25).abs() < 1e-9);
        // modul (f) (strivire) nu are efect de frânghie
        assert_eq!(none.modes[0].value, huge.modes[0].value);
    }

    #[test]
    fn steel_plate_interpolation() {
        let b = Fastener::bolt(12.0, 400.0);
        let fh = f_h_k(&b, 350.0, 0.0);
        let cap = |t| {
            johansen(
                &b,
                ShearConfig::SteelSingle {
                    t_steel: t,
                    t1: 80.0,
                    fh,
                },
                0.0,
            )
            .f_v_rk
        };
        let thin = cap(6.0);
        let thick = cap(12.0);
        assert!(thick > thin);
        assert!((cap(9.0) - (thin + thick) / 2.0).abs() < 1e-6);
        assert_eq!(cap(3.0), thin);
    }
}
