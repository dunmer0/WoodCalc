//! Rezistențe EC3 pentru grinzi dublu T laminate, încovoiere după axa tare.
//! SR EN 1993-1-1:2006 + NA:2008 (γM0 = γM1 = 1,00; curbele LTB din NA Tab. 6.5, λ̄LT,0 = 0,4,
//! β = 0,75, factorul f cu kc).

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use crate::profiles::{ISection, Shape};

pub const E: f64 = 210_000.0;
pub const G: f64 = 81_000.0;
/// NA:2008, 6.1 (1)
pub const GAMMA_M0: f64 = 1.0;
pub const GAMMA_M1: f64 = 1.0;
/// NA 6.3.2.3: λ̄LT,0 și β
pub const LAMBDA_LT0: f64 = 0.4;
pub const BETA_LT: f64 = 0.75;
/// η din EN 1993-1-5 5.1 — se ia 1,0 (acoperitor)
pub const ETA: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SteelGrade {
    S235,
    S275,
    S355,
}

impl SteelGrade {
    /// fy după grosime, Tabel 3.1 (laminate la cald, EN 10025-2) [N/mm²]
    pub fn fy(self, t: f64) -> f64 {
        let (a, b) = match self {
            SteelGrade::S235 => (235.0, 215.0),
            SteelGrade::S275 => (275.0, 255.0),
            SteelGrade::S355 => (355.0, 335.0),
        };
        if t <= 40.0 {
            a
        } else {
            b
        }
    }
    pub fn fu(self, t: f64) -> f64 {
        let (a, b) = match self {
            SteelGrade::S235 => (360.0, 360.0),
            SteelGrade::S275 => (430.0, 410.0),
            SteelGrade::S355 => (490.0, 470.0),
        };
        if t <= 40.0 {
            a
        } else {
            b
        }
    }
}

/// Rezistențele secțiunii (calculate o singură dată).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SectionResistance {
    pub fy: f64,
    pub epsilon: f64,
    pub flange_ratio: f64,
    pub web_ratio: f64,
    pub flange_class: u8,
    pub web_class: u8,
    pub class: u8,
    /// Wpl (clasa 1, 2) sau Wel (clasa 3, 4) [mm³]
    pub w_y: f64,
    /// Mc,Rd [kNm], 6.2.5
    pub mc_rd: f64,
    /// Av [mm²] și Vpl,Rd [kN], 6.2.6
    pub av: f64,
    pub vpl_rd: f64,
    /// hw/tw și limita 72ε/η peste care trebuie verificat voalarea din forfecare
    pub hw_tw: f64,
    pub shear_buckling_limit: f64,
}

fn class_of(ratio: f64, lim: [f64; 3]) -> u8 {
    if ratio <= lim[0] {
        1
    } else if ratio <= lim[1] {
        2
    } else if ratio <= lim[2] {
        3
    } else {
        4
    }
}

pub fn resistance(s: &ISection, grade: SteelGrade) -> SectionResistance {
    let d = s.dims;
    let fy = grade.fy(d.tf.max(d.tw));
    let eps = (235.0 / fy).sqrt();
    // Tabel 5.2: talpa în consolă (comprimată), inima la încovoiere
    let (cf, cw, fc, wc) = match s.shape {
        Shape::I | Shape::Channel => {
            let cf = match s.shape {
                Shape::I => (d.b - d.tw - 2.0 * d.r) / 2.0 / d.tf,
                _ => (d.b - d.tw - d.r) / d.tf,
            };
            let cw = (d.h - 2.0 * d.tf - 2.0 * d.r) / d.tw;
            (
                cf,
                cw,
                class_of(cf, [9.0 * eps, 10.0 * eps, 14.0 * eps]),
                class_of(cw, [72.0 * eps, 83.0 * eps, 124.0 * eps]),
            )
        }
        // talpa comprimată = perete interior: c = b − 3t (Tabel 5.2, nota)
        Shape::Rhs => {
            let cf = (d.b - 3.0 * d.tw) / d.tw;
            let cw = (d.h - 3.0 * d.tw) / d.tw;
            (
                cf,
                cw,
                class_of(cf, [33.0 * eps, 38.0 * eps, 42.0 * eps]),
                class_of(cw, [72.0 * eps, 83.0 * eps, 124.0 * eps]),
            )
        }
        Shape::Chs => {
            let r = d.h / d.tw;
            let e2 = eps * eps;
            let c = class_of(r, [50.0 * e2, 70.0 * e2, 90.0 * e2]);
            (r, r, c, c)
        }
    };
    let class = fc.max(wc);
    let w_y = if class <= 2 { s.wpl_y } else { s.wel_y };
    let (av, hw_tw, limit) = match s.shape {
        Shape::I | Shape::Channel => {
            let hw = d.h - 2.0 * d.tf;
            let av = if s.shape == Shape::I {
                s.av_z.max(ETA * hw * d.tw)
            } else {
                s.av_z
            };
            (av, hw / d.tw, 72.0 * eps / ETA)
        }
        Shape::Rhs => (s.av_z, (d.h - 2.0 * d.tw) / d.tw, 72.0 * eps / ETA),
        Shape::Chs => (s.av_z, 0.0, f64::INFINITY),
    };
    SectionResistance {
        fy,
        epsilon: eps,
        flange_ratio: cf,
        web_ratio: cw,
        flange_class: fc,
        web_class: wc,
        class,
        w_y,
        mc_rd: w_y * fy / GAMMA_M0 * 1e-6,
        av,
        vpl_rd: av * fy / 3f64.sqrt() / GAMMA_M0 * 1e-3,
        hw_tw,
        shear_buckling_limit: limit,
    }
}

/// My,V,Rd [kNm] cu forfecarea VEd [kN] (6.2.8): reducere doar peste 0,5·Vpl,Rd.
pub fn moment_with_shear(s: &ISection, r: &SectionResistance, v_ed: f64) -> (f64, f64) {
    let ratio = v_ed.abs() / r.vpl_rd;
    if ratio <= 0.5 {
        return (r.mc_rd, 0.0);
    }
    let rho = (2.0 * ratio - 1.0).powi(2);
    if matches!(s.shape, Shape::Rhs | Shape::Chs) {
        // 6.2.8(3): fy redus pe aria de forfecare; acoperitor pe toată secțiunea
        return ((1.0 - rho) * r.mc_rd, rho);
    }
    let hw = s.dims.h - 2.0 * s.dims.tf;
    let aw = hw * s.dims.tw;
    let w = (r.w_y - rho * aw * aw / (4.0 * s.dims.tw)).max(0.0);
    ((w * r.fy / GAMMA_M0 * 1e-6).min(r.mc_rd), rho)
}

/// Poziția încărcării față de centrul de tăiere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LoadPosition {
    /// Pe talpa superioară (destabilizator) — pereții și planșeele stau pe grindă
    #[default]
    Top,
    Center,
    Bottom,
}

/// Rezultatul flambajului prin încovoiere-răsucire pe un tronson.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LtbResult {
    /// Lungimea tronsonului între legături laterale [m]
    pub length: f64,
    pub c1: f64,
    pub c2: f64,
    /// zg [mm], pozitiv = destabilizator
    pub zg: f64,
    pub mcr: f64,
    pub lambda: f64,
    pub curve: char,
    pub alpha: f64,
    pub chi: f64,
    pub kc: f64,
    pub f: f64,
    pub chi_mod: f64,
    /// Mb,Rd [kNm]
    pub mb_rd: f64,
    /// Nu e necesară verificarea (λ̄ ≤ 0,4 sau MEd/Mcr ≤ 0,16)
    pub skipped: bool,
}

/// C1 din forma momentului pe tronson (|M| maxim și la sferturi), formula de tip Cb, ≤ 2,5.
pub fn c1_of(m_max: f64, m_a: f64, m_b: f64, m_c: f64) -> f64 {
    let d = 2.5 * m_max + 3.0 * m_a + 4.0 * m_b + 3.0 * m_c;
    if d <= 1e-12 {
        return 1.0;
    }
    (12.5 * m_max / d).clamp(1.0, 2.5)
}

/// Momentul critic elastic (formula cu 3 factori, k = kw = 1) [kNm].
pub fn mcr(s: &ISection, length_m: f64, c1: f64, c2: f64, zg: f64) -> f64 {
    let l = length_m * 1000.0;
    let pe = PI * PI * E * s.iz / (l * l);
    let term = s.iw / s.iz + l * l * G * s.it / (PI * PI * E * s.iz) + (c2 * zg).powi(2);
    c1 * pe * (term.sqrt() - c2 * zg) * 1e-6
}

/// Curba LTB: dublu T laminat după NA Tabel 6.5 (h/b ≤ 2 → b, > 2 → c); U = „alte secțiuni”
/// din Tabelul 6.4 → d, cu metoda generală 6.3.2.2.
pub fn ltb_curve(s: &ISection) -> (char, f64) {
    if s.shape != Shape::I {
        ('d', 0.76)
    } else if s.dims.h / s.dims.b <= 2.0 {
        ('b', 0.34)
    } else {
        ('c', 0.49)
    }
}

/// 6.3.2.3 cu factorul f (kc = 1/√C1, NA Tabel 6.6).
pub fn ltb(
    s: &ISection,
    r: &SectionResistance,
    length_m: f64,
    c1: f64,
    c2: f64,
    zg: f64,
    m_ed: f64,
) -> LtbResult {
    let m_cr = mcr(s, length_m, c1, c2, zg);
    let lambda = (r.w_y * r.fy * 1e-6 / m_cr).sqrt();
    let (curve, alpha) = ltb_curve(s);
    // U: metoda generală 6.3.2.2 (λ̄LT,0 = 0,2, β = 1, fără f)
    let general = s.shape != Shape::I;
    let l0 = if general { 0.2 } else { LAMBDA_LT0 };
    let skipped = lambda <= l0 || m_ed.abs() <= l0 * l0 * m_cr;
    let (chi, kc, f, chi_mod) = if lambda <= l0 {
        (1.0, 1.0, 1.0, 1.0)
    } else if general {
        let phi = 0.5 * (1.0 + alpha * (lambda - 0.2) + lambda * lambda);
        let chi = (1.0 / (phi + (phi * phi - lambda * lambda).sqrt())).min(1.0);
        (chi, 1.0, 1.0, chi)
    } else {
        let phi = 0.5 * (1.0 + alpha * (lambda - LAMBDA_LT0) + BETA_LT * lambda * lambda);
        let chi = (1.0 / (phi + (phi * phi - BETA_LT * lambda * lambda).sqrt()))
            .min(1.0)
            .min(1.0 / (lambda * lambda));
        let kc = (1.0 / c1.sqrt()).min(1.0);
        let f = (1.0 - 0.5 * (1.0 - kc) * (1.0 - 2.0 * (lambda - 0.8).powi(2))).min(1.0);
        let chi_mod = (chi / f).min(1.0).min(1.0 / (lambda * lambda));
        (chi, kc, f, chi_mod)
    };
    let chi_use = if skipped { 1.0 } else { chi_mod };
    LtbResult {
        length: length_m,
        c1,
        c2,
        zg,
        mcr: m_cr,
        lambda,
        curve,
        alpha,
        chi,
        kc,
        f,
        chi_mod,
        mb_rd: chi_use * r.w_y * r.fy / GAMMA_M1 * 1e-6,
        skipped,
    }
}

/// Rezistența inimii la forțe transversale (EN 1993-1-5 cap. 6), fără rigidizări.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WebBearing {
    /// La capăt (tipul c) sau în câmp (tipul a)
    pub end: bool,
    /// Lungimea de rezemare ss [mm]
    pub ss: f64,
    pub kf: f64,
    /// Fcr [kN]
    pub f_cr: f64,
    pub ly: f64,
    pub lambda: f64,
    pub chi: f64,
    pub l_eff: f64,
    /// FRd [kN]
    pub f_rd: f64,
}

/// Datele inimii pentru forțe transversale (EN 1993-1-5 cap. 6) [mm, N/mm²].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatchInput {
    pub hw: f64,
    pub tw: f64,
    pub tf: f64,
    /// Lățimea tălpii luată în m1 (limitată la 15·ε·tf de fiecare parte a inimii, 6.5(1))
    pub bf: f64,
    pub fyw: f64,
    pub fyf: f64,
    pub ss: f64,
    /// Distanța de la capătul grinzii la marginea rezemării (tipul c)
    pub c: f64,
    pub end: bool,
    /// Distanța dintre rigidizările transversale (None = fără rigidizări)
    pub a: Option<f64>,
    pub gamma_m1: f64,
}

/// EN 1993-1-5 6.1–6.5: tipul a (în câmp) sau c (la capăt).
pub fn patch_resistance(p: &PatchInput) -> WebBearing {
    let PatchInput {
        hw,
        tw,
        tf,
        bf,
        fyw,
        fyf,
        ss,
        c,
        end,
        a,
        gamma_m1,
    } = *p;
    let ss = ss.max(0.0);
    // Figura 6.1
    let kf = if end {
        (2.0 + 6.0 * (ss + c) / hw).min(6.0)
    } else {
        6.0 + 2.0 * a.map_or(0.0, |a| (hw / a).powi(2))
    };
    // (6.5)
    let f_cr = 0.9 * kf * E * tw.powi(3) / hw;
    // (6.8), (6.9)
    let m1 = fyf * bf / (fyw * tw);
    let ly_for = |m2: f64| {
        // (6.10): tipurile a, b
        let la = ss + 2.0 * tf * (1.0 + (m1 + m2).sqrt());
        let ly = if end {
            // (6.11)–(6.13); în Comentariul EN 1993-1-5 ℓy = min((6.10), (6.11), (6.12))
            let le = (kf * E * tw * tw / (2.0 * fyw * hw)).min(ss + c);
            (le + tf * (m1 / 2.0 + (le / tf).powi(2) + m2).sqrt())
                .min(le + tf * (m1 + m2).sqrt())
                .min(la)
        } else {
            la
        };
        a.map_or(ly, |a| ly.min(a))
    };
    // m2 = 0 dacă λF ≤ 0,5
    let mut ly = ly_for(0.02 * (hw / tf).powi(2));
    let mut lambda = (ly * tw * fyw / f_cr).sqrt();
    if lambda <= 0.5 {
        ly = ly_for(0.0);
        lambda = (ly * tw * fyw / f_cr).sqrt();
    }
    // (6.3), (6.2), (6.1)
    let chi = (0.5 / lambda).min(1.0);
    let l_eff = chi * ly;
    WebBearing {
        end,
        ss,
        kf,
        f_cr: f_cr * 1e-3,
        ly,
        lambda,
        chi,
        l_eff,
        f_rd: fyw * l_eff * tw / gamma_m1 * 1e-3,
    }
}

/// Pentru dublu T și U laminate; `None` la țevi (nu se verifică aici).
pub fn web_bearing(s: &ISection, fy: f64, ss: f64, end: bool) -> Option<WebBearing> {
    if !matches!(s.shape, Shape::I | Shape::Channel) {
        return None;
    }
    let d = s.dims;
    let eps = (235.0 / fy).sqrt();
    let side = 15.0 * eps * d.tf;
    let bf = match s.shape {
        Shape::I => d.tw + 2.0 * ((d.b - d.tw) / 2.0).min(side),
        _ => d.tw + (d.b - d.tw).min(side),
    };
    Some(patch_resistance(&PatchInput {
        hw: d.h - 2.0 * d.tf,
        tw: d.tw,
        tf: d.tf,
        bf,
        fyw: fy,
        fyf: fy,
        ss,
        c: 0.0,
        end,
        a: None,
        gamma_m1: GAMMA_M1,
    }))
}

/// Torsiunea grinzii U încărcate pe talpă (excentric față de centrul de tăiere), capete furcă,
/// moment de torsiune uniform distribuit m [kNm/m].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChannelTorsion {
    /// Excentricitatea față de centrul de tăiere [mm]
    pub e: f64,
    /// a = √(E·Iw / G·It) [m]
    pub a: f64,
    pub m: f64,
    /// Bimomentul maxim [kNm²] și momentul în talpă B / (h − tf) [kNm]
    pub bimoment: f64,
    pub m_flange: f64,
    pub m_flange_rd: f64,
    /// Momentul de torsiune la reazem [kNm] și τt din partea lui de torsiune liberă [N/mm²]
    pub t_support: f64,
    pub tau_t: f64,
    /// Vpl,T,Rd [kN] (6.2.7(9), fără τw)
    pub vpl_t_rd: f64,
}

pub fn channel_torsion(
    s: &ISection,
    r: &SectionResistance,
    e: f64,
    m: f64,
    span: f64,
) -> ChannelTorsion {
    let d = s.dims;
    let a = (E * s.iw / (G * s.it)).sqrt() / 1000.0;
    let bimoment = m * a * a * (1.0 - 1.0 / (span / (2.0 * a)).cosh());
    let m_flange = bimoment / ((d.h - d.tf) / 1000.0);
    let m_flange_rd = d.tf * d.b * d.b / 4.0 * r.fy / GAMMA_M0 * 1e-6;
    let t_support = m * span / 2.0;
    // la reazem, partea de torsiune liberă (Saint-Venant): T − m·a·tanh(L/2a)
    let t_sv = (t_support - m * a * (span / (2.0 * a)).tanh()).max(0.0);
    let tau_t = t_sv * 1e6 * d.tf.max(d.tw) / s.it;
    let tau_rd = r.fy / 3f64.sqrt() / GAMMA_M0;
    let vpl_t_rd = (1.0 - tau_t / (1.25 * tau_rd)).max(0.0).sqrt() * r.vpl_rd;
    ChannelTorsion {
        e,
        a,
        m,
        bimoment,
        m_flange,
        m_flange_rd,
        t_support,
        tau_t,
        vpl_t_rd,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::profile;

    #[test]
    fn ipe200_s235_class_and_resistances() {
        let s = profile("IPE 200").unwrap();
        let r = resistance(&s, SteelGrade::S235);
        assert_eq!(r.class, 1);
        assert!((r.mc_rd - 51.8).abs() < 0.3, "{}", r.mc_rd);
        assert!((r.vpl_rd - 190.0).abs() < 3.0, "{}", r.vpl_rd);
    }

    #[test]
    fn mcr_ipe300_uniform_load_top_flange() {
        // IPE 300, L = 6 m, sarcină uniformă pe talpa de sus: C1 1,127, C2 0,454, zg 150 mm.
        // Calcul de mână cu aceleași formule: Mcr ≈ 78,7 kNm.
        let s = profile("IPE 300").unwrap();
        let m = mcr(&s, 6.0, 1.127, 0.454, 150.0);
        assert!((m - 78.7).abs() < 1.0, "{m}");
        // fără destabilizare e mai mare
        assert!(mcr(&s, 6.0, 1.127, 0.454, 0.0) > m * 1.2);
    }

    #[test]
    fn channels_use_general_method_curve_d() {
        let s = profile("UPE 200").unwrap();
        let r = resistance(&s, SteelGrade::S235);
        assert_eq!(ltb_curve(&s).0, 'd');
        let t = ltb(&s, &r, 3.0, 1.13, 0.454, 100.0, 20.0);
        // curba d e mai severă decât curba b a unui dublu T cu aceeași zveltețe
        assert!(t.chi < 0.8 && t.f == 1.0);
        let u = profile("UPN 200").unwrap();
        assert!(resistance(&u, SteelGrade::S235).class <= 2);
    }

    #[test]
    fn patch_load_worked_example_commentary_15_1() {
        // Comentariul EN 1993-1-5 (JRC 2007), exemplul 15.1: forța de lansare pe inima unui pod
        // hw 2846, tw 22, tf 26, bf 392 (limitată), fy 420, ss 500, a 7400, γM1 1,1
        // → kF 6,30 · Fcr 4,45 MN · m1 17,8 · m2 240 · ℓy 1,38 m · λF 1,69 · χF 0,296 · FRd 3,43 MN
        let w = patch_resistance(&PatchInput {
            hw: 2846.0,
            tw: 22.0,
            tf: 26.0,
            bf: 392.0,
            fyw: 420.0,
            fyf: 420.0,
            ss: 500.0,
            c: 0.0,
            end: false,
            a: Some(7400.0),
            gamma_m1: 1.1,
        });
        assert!((w.kf - 6.30).abs() < 0.005, "{}", w.kf);
        assert!((w.f_cr / 1000.0 - 4.45).abs() < 0.01, "{}", w.f_cr);
        assert!((w.ly - 1380.0).abs() < 10.0, "{}", w.ly);
        assert!((w.lambda - 1.69).abs() < 0.01, "{}", w.lambda);
        assert!((w.chi - 0.296).abs() < 0.002, "{}", w.chi);
        assert!((w.f_rd / 1000.0 - 3.43).abs() < 0.02, "{}", w.f_rd);
    }

    #[test]
    fn web_bearing_ipe300_end() {
        // IPE 300 S235, reazem de capăt ss = 100 mm: kF 4,3, FRd de ordinul 230–260 kN
        let s = profile("IPE 300").unwrap();
        let w = web_bearing(&s, 235.0, 100.0, true).unwrap();
        assert!((w.kf - (2.0 + 6.0 * 100.0 / 278.6)).abs() < 1e-6);
        assert!(w.f_rd > 150.0 && w.f_rd < 300.0, "{}", w.f_rd);
        // în câmp e mai mare decât la capăt
        let w2 = web_bearing(&s, 235.0, 100.0, false).unwrap();
        assert!(w2.f_rd > w.f_rd);
        assert!(web_bearing(&profile("SHS 100x100x5").unwrap(), 235.0, 100.0, true).is_none());
    }

    #[test]
    fn channel_torsion_long_span_tends_to_beam_formula() {
        let s = profile("UPE 200").unwrap();
        let r = resistance(&s, SteelGrade::S235);
        let t = channel_torsion(&s, &r, 60.0, 1.0, 20.0);
        // L ≫ a: B → m·a²
        assert!((t.bimoment - t.a * t.a).abs() / (t.a * t.a) < 0.01);
        // L ≪ a: B → m·L²/8 (încovoierea tălpilor)
        let t2 = channel_torsion(&s, &r, 60.0, 1.0, 0.05);
        assert!((t2.bimoment - 0.05f64.powi(2) / 8.0).abs() / (0.05f64.powi(2) / 8.0) < 0.01);
    }

    #[test]
    fn c1_shapes() {
        // uniformă: M la sferturi 0,75 / 1 / 0,75 → 1,136 (exact 1,127)
        assert!((c1_of(1.0, 0.75, 1.0, 0.75) - 1.136).abs() < 0.01);
        // forță la mijloc → 1,32 (exact 1,348)
        assert!((c1_of(1.0, 0.5, 1.0, 0.5) - 1.316).abs() < 0.01);
    }
}
