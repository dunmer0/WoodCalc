//! Rezistența la foc a barelor din lemn, SR EN 1995-1-2:2004, metoda secțiunii reduse (4.2.2).
//!
//! - adâncimea de carbonizare de calcul: d_char,n = β_n · t (3.2), cu β_n din Tabelul 3.1
//!   (0,8 mm/min lemn masiv de rășinoase, 0,7 mm/min lemn lamelat și LVL); β_n ține cont și
//!   de rotunjirea colțurilor;
//! - adâncimea efectivă: d_ef = d_char,n + k_0 · d_0 (4.1), d_0 = 7 mm, k_0 = t/20 în primele
//!   20 de minute și 1,0 apoi (suprafețe neprotejate, Tabel 4.1);
//! - secțiunea rămasă: fiecare față expusă pierde d_ef;
//! - rezistențele: f_d,fi = k_mod,fi · k_fi · f_k / γ_M,fi (2.1), cu k_mod,fi = 1,0 (4.2.2(5)),
//!   γ_M,fi = 1,0 și k_fi = 1,25 lemn masiv, 1,15 lemn lamelat, 1,1 LVL (Tabel 2.1); la
//!   flambaj și deversare E și G de 5% se înmulțesc cu același k_fi, deci zveltețea relativă
//!   se calculează ca la rece, pe secțiunea rămasă;
//! - compresiunea perpendiculară pe fibre nu se verifică la foc (4.3.1(1)).
//!
//! Se verifică doar lemnul neprotejat, cu eforturile din gruparea de incendiu (vezi
//! `wc_actions::combinations::fire`). Îmbinările, piesele metalice și protecțiile (placări,
//! vopsele) nu intră aici.

use serde::{Deserialize, Serialize};
use wc_common::units::{in_mm, mm, Pressure};
use wc_common::{v, CheckResult, LoadDuration};
use wc_materials::{MaterialKind, RectSection};

use crate::uls::{check_section_with, DesignForces, DesignStrengths, MemberDesign, MemberReport};

/// d_0 din (4.1) [mm]
pub const D_0: f64 = 7.0;

/// Verificarea la foc cerută pentru un element.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FireDesign {
    /// Durata de expunere la focul standard [min]: 30 pentru R30, 60 pentru R60
    pub minutes: f64,
    /// Fețele expuse; lipsă = trei fețe (fața de sus acoperită)
    #[serde(default)]
    pub exposure: FireExposure,
    /// Variabila predominantă intră cu valoarea frecventă ψ1 (acoperitor); `false` = ψ2
    #[serde(default = "wc_common::defaults::yes")]
    pub frequent_leading: bool,
}

/// Fețele secțiunii expuse la foc. „Sus” și „jos” sunt fețele late b, pe direcția lui h.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FireExposure {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl FireExposure {
    /// Grindă sau căprior sub un planșeu ori o învelitoare: jos și pe cele două fețe laterale
    pub const THREE: Self = Self {
        top: false,
        bottom: true,
        left: true,
        right: true,
    };
    /// Stâlp sau grindă liberă: toate fețele
    pub const FOUR: Self = Self {
        top: true,
        bottom: true,
        left: true,
        right: true,
    };
    fn count(a: bool, b: bool) -> f64 {
        a as u8 as f64 + b as u8 as f64
    }
}

impl Default for FireExposure {
    fn default() -> Self {
        Self::THREE
    }
}

/// β_n [mm/min], SR EN 1995-1-2 Tabel 3.1 (rășinoase, ρ_k ≥ 290 kg/m³; LVL cu ρ_k ≥ 480 kg/m³).
pub fn beta_n(kind: MaterialKind) -> f64 {
    match kind {
        MaterialKind::Solid => 0.8,
        MaterialKind::Glulam | MaterialKind::Lvl => 0.7,
    }
}

/// k_fi, SR EN 1995-1-2 Tabel 2.1.
pub fn k_fi(kind: MaterialKind) -> f64 {
    match kind {
        MaterialKind::Solid => 1.25,
        MaterialKind::Glulam => 1.15,
        MaterialKind::Lvl => 1.1,
    }
}

/// Carbonizarea la timpul `minutes`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Charring {
    pub minutes: f64,
    /// β_n [mm/min]
    pub beta_n: f64,
    /// d_char,n = β_n · t [mm]
    pub d_char: f64,
    pub k_0: f64,
    /// d_ef = d_char,n + k_0 · d_0 [mm]
    pub d_ef: f64,
}

pub fn charring(kind: MaterialKind, minutes: f64) -> Charring {
    let t = minutes.max(0.0);
    let beta_n = beta_n(kind);
    let d_char = beta_n * t;
    let k_0 = (t / 20.0).min(1.0);
    Charring {
        minutes: t,
        beta_n,
        d_char,
        k_0,
        d_ef: d_char + k_0 * D_0,
    }
}

/// Dimensiunile rămase (b, h) [mm]; pot ieși negative dacă secțiunea se consumă.
pub fn residual(section: &RectSection, exposure: FireExposure, d_ef: f64) -> (f64, f64) {
    (
        in_mm(section.b) - d_ef * FireExposure::count(exposure.left, exposure.right),
        in_mm(section.h) - d_ef * FireExposure::count(exposure.top, exposure.bottom),
    )
}

/// Rezistențele de calcul la foc, f_d,fi = k_fi · f_k (k_mod,fi = 1, γ_M,fi = 1). Efectul de
/// scară se ia pentru secțiunea întreagă (acoperitor), fără k_sys.
pub fn fire_strengths(m: &MemberDesign) -> DesignStrengths {
    let kind = m.material.kind();
    let kfi = k_fi(kind);
    // rezistențele caracteristice cu efectul de scară: cele de calcul la rece, cu factorul lor scos
    let mut cold = m.clone();
    cold.k_sys = 1.0;
    let d = crate::uls::design_strengths(&cold, LoadDuration::Permanent);
    let back = kfi * d.gamma_m / d.k_mod;
    let f = |x: Pressure| x * back;
    DesignStrengths {
        k_mod: 1.0,
        gamma_m: 1.0,
        f_m_y_d: f(d.f_m_y_d),
        f_m_z_d: f(d.f_m_z_d),
        f_t0_d: f(d.f_t0_d),
        f_c0_d: f(d.f_c0_d),
        f_c90_d: f(d.f_c90_d),
        f_v_d: f(d.f_v_d),
        f_v_y_d: d.f_v_y_d.map(f),
    }
}

/// Verificarea la foc a unei secțiuni, pentru un set de eforturi din gruparea de incendiu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FireReport {
    pub charring: Charring,
    pub k_fi: f64,
    /// Secțiunea rămasă [mm]; 0 dacă s-a consumat
    pub b_fi: f64,
    pub h_fi: f64,
    /// Verificările pe secțiunea rămasă, cu rezistențele la foc
    pub report: MemberReport,
}

/// Verifică bara la foc: secțiunea redusă, rezistențele f_d,fi, aceleași lungimi de flambaj și
/// de deversare ca la rece (dacă legăturile laterale cedează la foc, lungimile trebuie date
/// fără ele, SR EN 1995-1-2 4.3.2). Reazemul (compresiunea ⊥ fibre, crestătura) nu se verifică.
pub fn check_member_fire(m: &MemberDesign, fire: &FireDesign, f: &DesignForces) -> FireReport {
    let kind = m.material.kind();
    let ch = charring(kind, fire.minutes);
    let (b_fi, h_fi) = residual(&m.section, fire.exposure, ch.d_ef);
    let strengths = fire_strengths(m);
    let kfi = k_fi(kind);
    let size = CheckResult {
        reference: "EC5-1-2 4.2.2 (4.1), 3.4.2 (3.2)".into(),
        title: "Secțiunea rămasă după carbonizare".into(),
        utilization: 0.0,
        values: vec![
            v("t", ch.minutes, "min"),
            v("βn", ch.beta_n, "mm/min"),
            v("dchar,n", ch.d_char, "mm"),
            v("k0", ch.k_0, "-"),
            v("def", ch.d_ef, "mm"),
            v("bfi", b_fi.max(0.0), "mm"),
            v("hfi", h_fi.max(0.0), "mm"),
            v("kfi", kfi, "-"),
        ],
    };
    // sub 1 mm rămas, secțiunea se consideră consumată
    if b_fi < 1.0 || h_fi < 1.0 {
        let (b, h) = (in_mm(m.section.b), in_mm(m.section.h));
        let used = ((b - b_fi) / b).max((h - h_fi) / h).max(1.0);
        let checks = vec![CheckResult {
            utilization: used,
            title: "Secțiunea se consumă prin carbonizare".into(),
            ..size
        }];
        return FireReport {
            charring: ch,
            k_fi: kfi,
            b_fi: 0.0,
            h_fi: 0.0,
            report: MemberReport {
                duration: LoadDuration::Instantaneous,
                strengths,
                checks,
                max_utilization: used,
                ok: false,
            },
        };
    }
    let mut reduced = m.clone();
    reduced.section = RectSection {
        b: mm(b_fi),
        h: mm(h_fi),
    };
    reduced.bearing = None;
    let mut report = check_section_with(&reduced, None, f, LoadDuration::Instantaneous, strengths);
    for c in &mut report.checks {
        c.reference = format!("{} · EC5-1-2 4.2.2", c.reference);
    }
    report.checks.insert(0, size);
    FireReport {
        charring: ch,
        k_fi: kfi,
        b_fi,
        h_fi,
        report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uls::{check_member, Stability};
    use wc_common::units::{in_n_mm2, kn, knm, m};
    use wc_common::ServiceClass;
    use wc_materials::StrengthClass;

    fn member(material: StrengthClass, b: f64, h: f64) -> MemberDesign {
        MemberDesign {
            material,
            section: RectSection::mm(b, h),
            service_class: ServiceClass::SC1,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        }
    }

    fn fire(minutes: f64, exposure: FireExposure) -> FireDesign {
        FireDesign {
            minutes,
            exposure,
            frequent_leading: true,
        }
    }

    #[test]
    fn charring_depths() {
        // lemn masiv, R30: 0,8·30 + 7 = 31 mm; R60: 55 mm
        let c = charring(MaterialKind::Solid, 30.0);
        assert!((c.d_char - 24.0).abs() < 1e-12 && (c.d_ef - 31.0).abs() < 1e-12);
        assert!((charring(MaterialKind::Solid, 60.0).d_ef - 55.0).abs() < 1e-12);
        // lamelat, R30: 0,7·30 + 7 = 28 mm; LVL la fel
        assert!((charring(MaterialKind::Glulam, 30.0).d_ef - 28.0).abs() < 1e-12);
        assert!((charring(MaterialKind::Lvl, 60.0).d_ef - 49.0).abs() < 1e-12);
        // sub 20 de minute k0 = t/20
        let c = charring(MaterialKind::Solid, 10.0);
        assert!((c.k_0 - 0.5).abs() < 1e-12 && (c.d_ef - 11.5).abs() < 1e-12);
    }

    #[test]
    fn residual_section() {
        let s = RectSection::mm(140.0, 240.0);
        assert_eq!(residual(&s, FireExposure::THREE, 31.0), (78.0, 209.0));
        assert_eq!(residual(&s, FireExposure::FOUR, 31.0), (78.0, 178.0));
        let one = FireExposure {
            top: false,
            bottom: true,
            left: false,
            right: false,
        };
        assert_eq!(residual(&s, one, 31.0), (140.0, 209.0));
    }

    #[test]
    fn beam_r30_by_hand() {
        // grindă GL24h 140×240, expusă pe trei fețe, R30, M = 12 kNm, V = 10 kN
        let md = member(StrengthClass::GL24h, 140.0, 240.0);
        let f = DesignForces {
            m_y: knm(12.0),
            v_z: kn(10.0),
            ..Default::default()
        };
        let r = check_member_fire(&md, &fire(30.0, FireExposure::THREE), &f);
        // d_ef = 28 → 84 × 212
        assert_eq!((r.b_fi, r.h_fi), (84.0, 212.0));
        // f_m,d,fi = 1,15 · 24 · kh, kh = (600/240)^0,1 pe secțiunea întreagă
        let kh = 2.5f64.powf(0.1);
        assert!((in_n_mm2(r.report.strengths.f_m_y_d) - 1.15 * 24.0 * kh).abs() < 1e-9);
        assert!((in_n_mm2(r.report.strengths.f_v_d) - 1.15 * 3.5).abs() < 1e-9);
        let sigma = 12e6 / (84.0 * 212.0 * 212.0 / 6.0);
        let bend = r
            .report
            .checks
            .iter()
            .find(|c| c.title == "Încovoiere")
            .unwrap();
        assert!((bend.utilization - sigma / (1.15 * 24.0 * kh)).abs() < 1e-9);
        assert!(bend.reference.contains("EC5-1-2"));
        let tau = 1.5 * 10e3 / (0.67 * 84.0 * 212.0);
        let shear = r
            .report
            .checks
            .iter()
            .find(|c| c.title == "Forfecare (Vz)")
            .unwrap();
        assert!((shear.utilization - tau / (1.15 * 3.5)).abs() < 1e-9);
        assert_eq!(
            r.report.checks[0].title,
            "Secțiunea rămasă după carbonizare"
        );
    }

    #[test]
    fn column_buckles_on_the_residual_section() {
        // stâlp C24 160×160, L = 3 m, patru fețe, R30: rămâne 98×98
        let mut md = member(StrengthClass::C24, 160.0, 160.0);
        md.stability.l_ef_y = Some(m(3.0));
        md.stability.l_ef_z = Some(m(3.0));
        let f = DesignForces {
            n: kn(-40.0),
            ..Default::default()
        };
        let r = check_member_fire(&md, &fire(30.0, FireExposure::FOUR), &f);
        assert_eq!((r.b_fi, r.h_fi), (98.0, 98.0));
        let lambda = 3000.0 / (98.0 / 12f64.sqrt());
        let rel = lambda / std::f64::consts::PI * (21.0f64 / 7400.0).sqrt();
        let k = 0.5 * (1.0 + 0.2 * (rel - 0.3) + rel * rel);
        let kc = 1.0 / (k + (k * k - rel * rel).sqrt());
        let util = 40e3 / (98.0 * 98.0) / (kc * 1.25 * 21.0);
        assert!((r.report.max_utilization - util).abs() < 1e-9, "{util}");
        // la rece aceeași forță abia se simte
        let cold = check_member(&md, &f, LoadDuration::Permanent);
        assert!(cold.max_utilization < 0.5 * r.report.max_utilization);
    }

    #[test]
    fn thin_piece_burns_through() {
        // 50 mm lățime, foc pe ambele fețe laterale, R30: 2·31 > 50
        let md = member(StrengthClass::C24, 50.0, 200.0);
        let r = check_member_fire(
            &md,
            &fire(30.0, FireExposure::THREE),
            &DesignForces::default(),
        );
        assert!(!r.report.ok);
        assert_eq!(r.b_fi, 0.0);
        assert!((r.report.max_utilization - 62.0 / 50.0).abs() < 1e-12);
    }

    #[test]
    fn json_defaults() {
        let f: FireDesign = serde_json::from_str(r#"{"minutes":30}"#).unwrap();
        assert_eq!(f.exposure, FireExposure::THREE);
        assert!(f.frequent_leading);
    }
}
