//! Bară de oțel cu eforturi pe ambele axe (stâlp, grindă, contravântuire dintr-o structură
//! spațială), SR EN 1993-1-1:2006 + NA:2008:
//!
//! - clasa secțiunii (Tabel 5.2); la compresiune inima se clasifică uniform comprimată;
//! - rezistența secțiunii: N (6.2.3, 6.2.4), My și Mz (6.2.5), Vz și Vy (6.2.6), M + V (6.2.8),
//!   N + My + Mz cu însumarea liniară, acoperitoare (6.2.1(7));
//! - flambajul prin încovoiere pe y-y și z-z (6.3.1, curbele din Tabelul 6.2);
//! - flambajul prin încovoiere-răsucire (6.3.2, ca la grinzi);
//! - bara comprimată și încovoiată (6.3.3, (6.61) și (6.62)), cu factorii de interacțiune din
//!   Anexa B (metoda 2) și Cmy = Cmz = CmLT = 1,0, acoperitor.
//!
//! Secțiunile de clasa 4 nu se calculează (apar cu o verificare nesatisfăcută). Torsiunea se
//! verifică doar la țevi (6.2.7, Saint-Venant); la profilele deschise se semnalează.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use wc_common::{utilization, v, CheckResult};

use crate::ec3::{
    c1_of, ltb, moment_with_shear, resistance, SectionResistance, SteelGrade, E, GAMMA_M0, GAMMA_M1,
};
use crate::profiles::{ISection, Shape};

/// Eforturile de calcul într-o secțiune [kN, kNm]; N pozitiv = întindere.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SteelForces {
    pub n: f64,
    pub vy: f64,
    pub vz: f64,
    pub t: f64,
    pub my: f64,
    pub mz: f64,
}

/// Lungimile de calcul ale barei [m].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SteelLengths {
    /// Flambaj în planul inimii (în jurul axei tari y-y)
    pub l_y: f64,
    /// Flambaj în jurul axei slabe z-z
    pub l_z: f64,
    /// Între legăturile laterale ale tălpii comprimate; `None` = ținută continuu
    pub l_ltb: Option<f64>,
    /// C1 din forma diagramei de moment pe tronson (1 = moment constant, acoperitor)
    pub c1: f64,
}

/// Caracteristicile secțiunii pe care `ISection` nu le are: axa slabă și ariile de forfecare.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeakAxis {
    /// Wel,z și Wpl,z [mm³]
    pub wel_z: f64,
    pub wpl_z: f64,
    /// Av,y [mm²]
    pub av_y: f64,
}

pub fn weak_axis(s: &ISection) -> WeakAxis {
    let d = s.dims;
    match s.shape {
        Shape::I => WeakAxis {
            wel_z: s.iz / (d.b / 2.0),
            // fără racordări (acoperitor)
            wpl_z: d.tf * d.b * d.b / 2.0 + (d.h - 2.0 * d.tf) * d.tw * d.tw / 4.0,
            av_y: 2.0 * d.b * d.tf,
        },
        // U: nesimetric față de z-z; se rămâne la modulul elastic al fibrei celei mai depărtate
        Shape::Channel => {
            let w = s.iz / (d.b - s.centroid).max(s.centroid).max(1.0);
            WeakAxis {
                wel_z: w,
                wpl_z: w,
                av_y: 2.0 * d.b * d.tf,
            }
        }
        Shape::Rhs => {
            let t = d.tw;
            WeakAxis {
                wel_z: s.iz / (d.b / 2.0),
                wpl_z: (d.h * d.b * d.b - (d.h - 2.0 * t) * (d.b - 2.0 * t).powi(2)) / 4.0,
                av_y: s.a * d.b / (d.b + d.h),
            }
        }
        Shape::Chs => WeakAxis {
            wel_z: s.wel_y,
            wpl_z: s.wpl_y,
            av_y: s.av_z,
        },
    }
}

/// Clasa secțiunii uniform comprimate (Tabel 5.2): inima ca perete interior comprimat.
pub fn compression_class(s: &ISection, r: &SectionResistance) -> u8 {
    let d = s.dims;
    let eps = r.epsilon;
    let class = |ratio: f64, lim: [f64; 3]| -> u8 {
        if ratio <= lim[0] {
            1
        } else if ratio <= lim[1] {
            2
        } else if ratio <= lim[2] {
            3
        } else {
            4
        }
    };
    let inner = [33.0 * eps, 38.0 * eps, 42.0 * eps];
    match s.shape {
        Shape::I | Shape::Channel => r
            .flange_class
            .max(class((d.h - 2.0 * d.tf - 2.0 * d.r) / d.tw, inner)),
        Shape::Rhs => class((d.h.max(d.b) - 3.0 * d.tw) / d.tw, inner),
        Shape::Chs => r.class,
    }
}

/// Curba de flambaj (Tabel 6.2) și factorul de imperfecțiune α, pe y-y și pe z-z.
pub fn buckling_curves(s: &ISection) -> [(char, f64); 2] {
    let d = s.dims;
    match s.shape {
        Shape::I => {
            if d.h / d.b > 1.2 {
                if d.tf <= 40.0 {
                    [('a', 0.21), ('b', 0.34)]
                } else {
                    [('b', 0.34), ('c', 0.49)]
                }
            } else if d.tf <= 100.0 {
                [('b', 0.34), ('c', 0.49)]
            } else {
                [('d', 0.76), ('d', 0.76)]
            }
        }
        Shape::Channel => [('c', 0.49), ('c', 0.49)],
        // țevi finisate la cald (EN 10210)
        Shape::Rhs | Shape::Chs => [('a', 0.21), ('a', 0.21)],
    }
}

/// Flambajul prin încovoiere pe o axă (6.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Buckling {
    /// Lungimea de flambaj [m]
    pub length: f64,
    /// Ncr [kN]
    pub ncr: f64,
    pub lambda: f64,
    pub curve: char,
    pub chi: f64,
    /// Nb,Rd [kN]
    pub nb_rd: f64,
}

pub fn buckling(
    s: &ISection,
    fy: f64,
    inertia: f64,
    length_m: f64,
    curve: (char, f64),
) -> Buckling {
    let l = (length_m * 1000.0).max(1.0);
    let ncr = PI * PI * E * inertia / (l * l) * 1e-3;
    let nrk = s.a * fy * 1e-3;
    let lambda = (nrk / ncr).sqrt();
    let chi = if lambda <= 0.2 {
        1.0
    } else {
        let phi = 0.5 * (1.0 + curve.1 * (lambda - 0.2) + lambda * lambda);
        (1.0 / (phi + (phi * phi - lambda * lambda).sqrt())).min(1.0)
    };
    Buckling {
        length: length_m,
        ncr,
        lambda,
        curve: curve.0,
        chi,
        nb_rd: chi * nrk / GAMMA_M1,
    }
}

/// Bara pregătită: tot ce nu depinde de eforturi.
#[derive(Debug, Clone, PartialEq)]
pub struct SteelMember {
    pub section: ISection,
    pub grade: SteelGrade,
    pub r: SectionResistance,
    pub weak: WeakAxis,
    pub lengths: SteelLengths,
    pub by: Buckling,
    pub bz: Buckling,
    /// Clasa la încovoiere și clasa cu secțiunea uniform comprimată
    pub class_c: u8,
}

impl SteelMember {
    pub fn new(section: ISection, grade: SteelGrade, lengths: SteelLengths) -> Self {
        let r = resistance(&section, grade);
        let weak = weak_axis(&section);
        let curves = buckling_curves(&section);
        let by = buckling(&section, r.fy, section.iy, lengths.l_y, curves[0]);
        let bz = buckling(&section, r.fy, section.iz, lengths.l_z, curves[1]);
        let class_c = compression_class(&section, &r);
        Self {
            section,
            grade,
            r,
            weak,
            lengths,
            by,
            bz,
            class_c,
        }
    }

    /// Npl,Rd [kN]
    pub fn npl_rd(&self) -> f64 {
        self.section.a * self.r.fy / GAMMA_M0 * 1e-3
    }

    /// Clasa pentru starea de eforturi: cu o compresiune care contează (peste 5% din Npl,Rd),
    /// clasa secțiunii uniform comprimate, acoperitor.
    pub fn class_for(&self, f: &SteelForces) -> u8 {
        if -f.n > 0.05 * self.npl_rd() {
            self.r.class.max(self.class_c)
        } else {
            self.r.class
        }
    }

    /// Verificările barei pentru eforturile dintr-o secțiune.
    pub fn check(&self, f: &SteelForces) -> Vec<CheckResult> {
        let s = &self.section;
        let r = &self.r;
        let fy = r.fy;
        let class = self.class_for(f);
        let mut out = Vec::new();
        if class >= 4 {
            out.push(CheckResult::new(
                "EC3 5.5, Tabel 5.2",
                "Secțiune de clasa 4 (pereți zvelți): nu se calculează aici, alege alt profil",
                f64::INFINITY,
                vec![v("clasa", 4.0, "")],
            ));
            return out;
        }
        let plastic = class <= 2;
        let npl = self.npl_rd();
        let my_rd = if plastic { s.wpl_y } else { s.wel_y } * fy / GAMMA_M0 * 1e-6;
        let mz_rd = if plastic {
            self.weak.wpl_z
        } else {
            self.weak.wel_z
        } * fy
            / GAMMA_M0
            * 1e-6;
        let vz_rd = r.vpl_rd;
        let vy_rd = self.weak.av_y * fy / 3f64.sqrt() / GAMMA_M0 * 1e-3;
        let (n, my, mz) = (f.n, f.my.abs(), f.mz.abs());

        // --- secțiunea ---
        if n > 1e-9 {
            out.push(CheckResult::new(
                "EC3 6.2.3 (6.5)",
                "Întindere",
                utilization(n, npl),
                vec![v("N_Ed", n, "kN"), v("N_pl,Rd", npl, "kN")],
            ));
        } else if n < -1e-9 {
            out.push(CheckResult::new(
                "EC3 6.2.4 (6.9)",
                "Compresiune (secțiune)",
                utilization(-n, npl),
                vec![v("N_Ed", -n, "kN"), v("N_c,Rd", npl, "kN")],
            ));
        }
        if f.vz.abs() > 1e-9 {
            out.push(CheckResult::new(
                "EC3 6.2.6 (6.17)",
                "Forță tăietoare V_z",
                utilization(f.vz.abs(), vz_rd),
                vec![v("V_z,Ed", f.vz.abs(), "kN"), v("V_pl,z,Rd", vz_rd, "kN")],
            ));
        }
        if f.vy.abs() > 1e-9 {
            out.push(CheckResult::new(
                "EC3 6.2.6 (6.17)",
                "Forță tăietoare V_y",
                utilization(f.vy.abs(), vy_rd),
                vec![v("V_y,Ed", f.vy.abs(), "kN"), v("V_pl,y,Rd", vy_rd, "kN")],
            ));
        }
        // momentele capabile reduse de forța tăietoare mare (6.2.8)
        let my_v = moment_with_shear(s, r, f.vz).0.min(my_rd);
        let rho_y = {
            let q = f.vy.abs() / vy_rd.max(1e-9);
            if q > 0.5 {
                (2.0 * q - 1.0).powi(2).min(1.0)
            } else {
                0.0
            }
        };
        let mz_v = mz_rd * (1.0 - rho_y);
        if my > 1e-9 {
            out.push(CheckResult::new(
                if my_v < my_rd - 1e-9 {
                    "EC3 6.2.8"
                } else {
                    "EC3 6.2.5 (6.12)"
                },
                "Încovoiere M_y",
                utilization(my, my_v),
                vec![v("M_y,Ed", my, "kNm"), v("M_y,Rd", my_v, "kNm")],
            ));
        }
        if mz > 1e-9 {
            out.push(CheckResult::new(
                if rho_y > 0.0 {
                    "EC3 6.2.8"
                } else {
                    "EC3 6.2.5 (6.12)"
                },
                "Încovoiere M_z",
                utilization(mz, mz_v),
                vec![v("M_z,Ed", mz, "kNm"), v("M_z,Rd", mz_v, "kNm")],
            ));
        }
        let acting = [n.abs() > 1e-9, my > 1e-9, mz > 1e-9]
            .iter()
            .filter(|x| **x)
            .count();
        if acting >= 2 {
            let u = utilization(n.abs(), npl) + utilization(my, my_v) + utilization(mz, mz_v);
            out.push(CheckResult::new(
                "EC3 6.2.1 (6.2)",
                "N + M_y + M_z pe secțiune (însumare liniară)",
                u,
                vec![
                    v("N_Ed/N_Rd", utilization(n.abs(), npl), ""),
                    v("M_y,Ed/M_y,Rd", utilization(my, my_v), ""),
                    v("M_z,Ed/M_z,Rd", utilization(mz, mz_v), ""),
                ],
            ));
        }
        if f.t.abs() > 1e-6 {
            match s.shape {
                Shape::Rhs | Shape::Chs => {
                    let d = s.dims;
                    // Bredt: τ = T / (2·Am·t)
                    let am = if s.shape == Shape::Chs {
                        PI * (d.h - d.tw).powi(2) / 4.0
                    } else {
                        (d.h - d.tw) * (d.b - d.tw)
                    };
                    let t_rd = 2.0 * am * d.tw * fy / 3f64.sqrt() / GAMMA_M0 * 1e-6;
                    out.push(CheckResult::new(
                        "EC3 6.2.7 (6.23)",
                        "Torsiune",
                        utilization(f.t.abs(), t_rd),
                        vec![v("T_Ed", f.t.abs(), "kNm"), v("T_Rd", t_rd, "kNm")],
                    ));
                }
                _ => {
                    // profil deschis: doar tensiunea din torsiunea Saint-Venant, pe peretele cel mai gros
                    let tmax = s.dims.tf.max(s.dims.tw);
                    let tau = f.t.abs() * 1e6 * tmax / s.it.max(1.0);
                    let lim = fy / 3f64.sqrt() / GAMMA_M0;
                    out.push(CheckResult::new(
                        "EC3 6.2.7",
                        "Torsiune la profil deschis (doar Saint-Venant; răsucirea împiedicată nu e cuprinsă)",
                        utilization(tau, lim),
                        vec![v("τ_t,Ed", tau, "N/mm²"), v("f_y/√3", lim, "N/mm²")],
                    ));
                }
            }
        }

        // --- stabilitatea ---
        let nc = (-n).max(0.0);
        let lt = self
            .lengths
            .l_ltb
            .filter(|_| my > 1e-9)
            .map(|l| ltb(s, r, l, self.lengths.c1.max(1.0), 0.0, 0.0, my));
        // la clasa 3 momentul capabil la deversare se ia cu Wel
        let w_ratio = if plastic { 1.0 } else { s.wel_y / r.w_y };
        let mb_rd = lt.map_or(my_rd, |l| (l.mb_rd * w_ratio).min(my_rd));
        if let Some(l) = lt.filter(|l| !l.skipped) {
            out.push(CheckResult::new(
                "EC3 6.3.2.3 (6.57), NA",
                "Flambaj prin încovoiere-răsucire",
                utilization(my, mb_rd),
                vec![
                    v("M_y,Ed", my, "kNm"),
                    v("M_b,Rd", mb_rd, "kNm"),
                    v("L_LT", l.length, "m"),
                    v("M_cr", l.mcr, "kNm"),
                    v("λ̄_LT", l.lambda, ""),
                    v("χ_LT", l.chi_mod, ""),
                ],
            ));
        }
        if nc > 1e-9 {
            for (b, axis) in [(&self.by, "y-y"), (&self.bz, "z-z")] {
                out.push(CheckResult::new(
                    "EC3 6.3.1 (6.46)",
                    format!("Flambaj prin încovoiere {axis} (curba {})", b.curve),
                    utilization(nc, b.nb_rd),
                    vec![
                        v("N_Ed", nc, "kN"),
                        v("N_b,Rd", b.nb_rd, "kN"),
                        v("L_cr", b.length, "m"),
                        v("N_cr", b.ncr, "kN"),
                        v("λ̄", b.lambda, ""),
                        v("χ", b.chi, ""),
                    ],
                ));
            }
            if my > 1e-9 || mz > 1e-9 {
                let (ny, nz) = (nc / self.by.nb_rd, nc / self.bz.nb_rd);
                let (ly, lz) = (self.by.lambda, self.bz.lambda);
                let closed = matches!(s.shape, Shape::Rhs | Shape::Chs);
                // Anexa B, cu Cmy = Cmz = CmLT = 1,0
                let (kyy, kzz) = if plastic {
                    (
                        (1.0 + (ly - 0.2) * ny).min(1.0 + 0.8 * ny),
                        if closed {
                            (1.0 + (lz - 0.2) * nz).min(1.0 + 0.8 * nz)
                        } else {
                            (1.0 + (2.0 * lz - 0.6) * nz).min(1.0 + 1.4 * nz)
                        },
                    )
                } else {
                    (
                        (1.0 + 0.6 * ly * ny).min(1.0 + 0.6 * ny),
                        (1.0 + 0.6 * lz * nz).min(1.0 + 0.6 * nz),
                    )
                };
                let kyz = if plastic { 0.6 * kzz } else { kzz };
                // bare sensibile la deformații de răsucire (profile deschise, nelegate lateral): Tabel B.2
                let torsional = !closed && self.lengths.l_ltb.is_some();
                let kzy = if !torsional {
                    if plastic {
                        0.6 * kyy
                    } else {
                        0.8 * kyy
                    }
                } else {
                    let c = if plastic { 0.1 } else { 0.05 };
                    let k = (1.0 - c * lz / 0.75 * nz).max(1.0 - c / 0.75 * nz);
                    if plastic && lz < 0.4 {
                        (0.6 + lz).min(1.0 - c * lz / 0.75 * nz)
                    } else {
                        k
                    }
                };
                let (uy, uz) = (my / mb_rd.max(1e-12), mz / mz_rd.max(1e-12));
                let u1 = ny + kyy * uy + kyz * uz;
                let u2 = nz + kzy * uy + kzz * uz;
                out.push(CheckResult::new(
                    "EC3 6.3.3 (6.61), Anexa B",
                    "Compresiune cu încovoiere, flambaj y-y",
                    u1,
                    vec![
                        v("N_Ed/N_b,y,Rd", ny, ""),
                        v("k_yy", kyy, ""),
                        v("M_y,Ed/M_b,Rd", uy, ""),
                        v("k_yz", kyz, ""),
                        v("M_z,Ed/M_z,Rd", uz, ""),
                    ],
                ));
                out.push(CheckResult::new(
                    "EC3 6.3.3 (6.62), Anexa B",
                    "Compresiune cu încovoiere, flambaj z-z",
                    u2,
                    vec![
                        v("N_Ed/N_b,z,Rd", nz, ""),
                        v("k_zy", kzy, ""),
                        v("M_y,Ed/M_b,Rd", uy, ""),
                        v("k_zz", kzz, ""),
                        v("M_z,Ed/M_z,Rd", uz, ""),
                    ],
                ));
            }
        }
        out
    }
}

/// C1 pentru deversare din momentele M_y ale barei în stații (maxim și la sferturi).
pub fn c1_from_moments(m: &[f64]) -> f64 {
    if m.len() < 5 {
        return 1.0;
    }
    let at = |t: f64| m[((m.len() - 1) as f64 * t).round() as usize].abs();
    let mx = m.iter().fold(0.0_f64, |a, x| a.max(x.abs()));
    c1_of(mx, at(0.25), at(0.5), at(0.75))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::profile;

    fn lengths(l: f64) -> SteelLengths {
        SteelLengths {
            l_y: l,
            l_z: l,
            l_ltb: Some(l),
            c1: 1.0,
        }
    }

    #[test]
    fn heb200_column_buckling() {
        // HEB 200, S235, L = 4 m: h/b = 1 → curbele b (y-y) și c (z-z)
        let m = SteelMember::new(profile("HEB 200").unwrap(), SteelGrade::S235, lengths(4.0));
        assert_eq!((m.by.curve, m.bz.curve), ('b', 'c'));
        // A = 78,1 cm², Iz = 2003 cm⁴ → Ncr,z = π²·210000·2003e4/4000² = 2595 kN
        assert!((m.bz.ncr / 2595.0 - 1.0).abs() < 0.01, "{}", m.bz.ncr);
        // λ̄z = √(7810·235/2595e3) = 0,841; curba c: Φ = 1,011, χ = 0,636 → Nb,Rd ≈ 1167 kN
        assert!((m.bz.lambda - 0.841).abs() < 0.005, "{}", m.bz.lambda);
        assert!((m.bz.chi - 0.636).abs() < 0.005, "{}", m.bz.chi);
        assert!((m.bz.nb_rd / 1167.0 - 1.0).abs() < 0.01, "{}", m.bz.nb_rd);
        let c = m.check(&SteelForces {
            n: -600.0,
            ..Default::default()
        });
        let u = c.iter().map(|x| x.utilization).fold(0.0, f64::max);
        assert!((u - 600.0 / m.bz.nb_rd).abs() < 1e-9);
        // fără moment nu apare interacțiunea
        assert!(!c.iter().any(|x| x.reference.contains("6.3.3")));
    }

    #[test]
    fn beam_column_interaction_is_above_its_parts() {
        let m = SteelMember::new(profile("IPE 240").unwrap(), SteelGrade::S235, lengths(3.0));
        let c = m.check(&SteelForces {
            n: -100.0,
            my: 30.0,
            mz: 2.0,
            vz: 20.0,
            ..Default::default()
        });
        let get = |r: &str| {
            c.iter()
                .find(|x| x.reference.contains(r))
                .unwrap_or_else(|| panic!("{r} lipsește: {c:?}"))
                .utilization
        };
        let (u1, u2) = (get("(6.61)"), get("(6.62)"));
        let (ny, nz) = (100.0 / m.by.nb_rd, 100.0 / m.bz.nb_rd);
        let ltb = get("6.3.2.3");
        assert!(u1 > ny + ltb && u2 > nz, "{u1} {u2}");
        // secțiunea: suma liniară
        assert!(get("(6.2)") > get("(6.12)"));
        // întinderea nu flambează
        let t = m.check(&SteelForces {
            n: 100.0,
            ..Default::default()
        });
        assert_eq!(t.len(), 1);
        assert!((t[0].utilization - 100.0 / (3912.0 * 0.235)).abs() < 0.01);
    }

    #[test]
    fn slender_web_in_compression_is_class_4() {
        // IPE 600, S355: inima comprimată uniform e de clasa 4
        let m = SteelMember::new(profile("IPE 600").unwrap(), SteelGrade::S355, lengths(3.0));
        assert_eq!(m.r.class, 1);
        assert_eq!(m.class_c, 4);
        let c = m.check(&SteelForces {
            n: -2000.0,
            ..Default::default()
        });
        assert!(c[0].utilization.is_infinite());
        // doar încovoiată, se calculează
        let b = m.check(&SteelForces {
            my: 100.0,
            ..Default::default()
        });
        assert!(b.iter().all(|x| x.utilization.is_finite()));
    }

    #[test]
    fn tube_weak_axis_and_torsion() {
        let s = crate::tubes::tubes()
            .into_iter()
            .find(|s| s.shape == Shape::Rhs && s.dims.h > s.dims.b)
            .unwrap();
        let w = weak_axis(&s);
        assert!(w.wpl_z > w.wel_z && w.wpl_z < s.wpl_y);
        let m = SteelMember::new(s, SteelGrade::S235, lengths(2.0));
        let c = m.check(&SteelForces {
            t: 1.0,
            ..Default::default()
        });
        assert!(c[0].reference.contains("6.2.7") && c[0].utilization > 0.0);
    }
}
