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
    in_m, in_mm, in_mm2, in_n_mm2, kn, knm, mm, n_mm2, ratio, serde_kn, serde_knm, serde_mm,
    serde_n_mm2, serde_opt_m, Force, Length, Moment, Pressure,
};
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_materials::coefficients as coef;
use wc_materials::{MaterialKind, RectSection, StrengthClass};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DesignForces {
    #[serde(with = "serde_kn", default = "zero_force")]
    pub n: Force,
    #[serde(with = "serde_knm", default = "zero_moment")]
    pub m_y: Moment,
    #[serde(with = "serde_knm", default = "zero_moment")]
    pub m_z: Moment,
    #[serde(with = "serde_kn", default = "zero_force")]
    pub v_z: Force,
    #[serde(with = "serde_kn", default = "zero_force")]
    pub v_y: Force,
    /// Moment de torsiune [kNm]
    #[serde(with = "serde_knm", default = "zero_moment")]
    pub m_x: Moment,
}

fn zero_force() -> Force {
    kn(0.0)
}
fn zero_moment() -> Moment {
    knm(0.0)
}

impl Default for DesignForces {
    fn default() -> Self {
        Self {
            n: kn(0.0),
            m_y: knm(0.0),
            m_z: knm(0.0),
            v_z: kn(0.0),
            v_y: kn(0.0),
            m_x: knm(0.0),
        }
    }
}

impl DesignForces {
    pub fn scaled(&self, f: f64) -> Self {
        Self {
            n: self.n * f,
            m_y: self.m_y * f,
            m_z: self.m_z * f,
            v_z: self.v_z * f,
            v_y: self.v_y * f,
            m_x: self.m_x * f,
        }
    }
    pub fn add(&self, o: &Self) -> Self {
        Self {
            n: self.n + o.n,
            m_y: self.m_y + o.m_y,
            m_z: self.m_z + o.m_z,
            v_z: self.v_z + o.v_z,
            v_y: self.v_y + o.v_y,
            m_x: self.m_x + o.m_x,
        }
    }
}

/// Date de stabilitate. `None` = bara este blocată pe direcția respectivă.
/// În JSON lungimile sunt în m.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Stability {
    /// Lungimea de flambaj pentru flambajul față de axa y-y (în planul lui h)
    #[serde(with = "serde_opt_m", default)]
    pub l_ef_y: Option<Length>,
    /// Lungimea de flambaj pentru flambajul față de axa z-z (în planul lui b)
    #[serde(with = "serde_opt_m", default)]
    pub l_ef_z: Option<Length>,
    /// Lungimea efectivă pentru deversare (EC5 Tabel 6.1). Cu `ltb_case`, este distanța dintre
    /// legăturile laterale ℓ, iar lungimea efectivă rezultă din tabel.
    #[serde(with = "serde_opt_m", default)]
    pub l_ef_ltb: Option<Length>,
    /// Coeficientul lungimii de flambaj β pe y-y: L_f = β·L (`l_ef_y` devine lungimea barei L)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beta_y: Option<f64>,
    /// Coeficientul lungimii de flambaj β pe z-z
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beta_z: Option<f64>,
    /// Rezemarea și încărcarea pentru deversare (EC5 Tabel 6.1)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ltb_case: Option<LtbCase>,
}

/// Condițiile de capăt la flambaj (lungimea de flambaj Euler L_f = β·L).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndConditions {
    /// articulat – articulat, β = 1,0
    PinnedPinned,
    /// încastrat – articulat, β = 0,7
    FixedPinned,
    /// încastrat – încastrat, β = 0,5
    FixedFixed,
    /// încastrat – liber (consolă), β = 2,0
    FixedFree,
    /// încastrat – încastrat cu deplasare laterală liberă, β = 1,0
    FixedSway,
    /// încastrat – articulat cu deplasare laterală liberă, β = 2,0
    PinnedSway,
}

impl EndConditions {
    /// β teoretic (Euler), pentru încastrări perfecte
    pub fn beta(self) -> f64 {
        match self {
            EndConditions::PinnedPinned | EndConditions::FixedSway => 1.0,
            EndConditions::FixedPinned => 0.7,
            EndConditions::FixedFixed => 0.5,
            EndConditions::FixedFree | EndConditions::PinnedSway => 2.0,
        }
    }
}

/// Schema de rezemare și încărcare din EC5 Tabel 6.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LtbSupport {
    /// simplu rezemată, moment constant: ℓef/ℓ = 1,0
    SimpleConstantMoment,
    /// simplu rezemată, încărcare uniform distribuită: 0,9
    SimpleUniform,
    /// simplu rezemată, forță concentrată la mijloc: 0,8
    SimpleMidPoint,
    /// consolă, încărcare uniform distribuită: 0,5
    CantileverUniform,
    /// consolă, forță concentrată la capătul liber: 0,8
    CantileverEndPoint,
}

impl LtbSupport {
    pub fn ratio(self) -> f64 {
        match self {
            LtbSupport::SimpleConstantMoment => 1.0,
            LtbSupport::SimpleUniform => 0.9,
            LtbSupport::SimpleMidPoint | LtbSupport::CantileverEndPoint => 0.8,
            LtbSupport::CantileverUniform => 0.5,
        }
    }
}

/// Unde e aplicată încărcarea pe înălțimea secțiunii (nota din EC5 Tabel 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadLevel {
    /// în centrul de greutate
    #[default]
    Centroid,
    /// pe fața comprimată: ℓef + 2h
    Compressed,
    /// pe fața întinsă: ℓef − 0,5h
    Tensioned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LtbCase {
    pub support: LtbSupport,
    #[serde(default)]
    pub level: LoadLevel,
}

impl LtbCase {
    /// ℓef din ℓ (distanța dintre legăturile laterale) și înălțimea secțiunii h
    pub fn effective(self, l: Length, h: Length) -> Length {
        let add = match self.level {
            LoadLevel::Centroid => 0.0,
            LoadLevel::Compressed => 2.0,
            LoadLevel::Tensioned => -0.5,
        };
        let le = l * self.support.ratio() + h * add;
        if le < l * 0.1 {
            l * 0.1
        } else {
            le
        }
    }
}

impl Stability {
    /// Lungimile efective, cu β și Tabelul 6.1 aplicate (fără coeficienți rămași).
    pub fn effective(&self, h: Length) -> Stability {
        Stability {
            l_ef_y: self.l_ef_y.map(|l| l * self.beta_y.unwrap_or(1.0)),
            l_ef_z: self.l_ef_z.map(|l| l * self.beta_z.unwrap_or(1.0)),
            l_ef_ltb: self
                .l_ef_ltb
                .map(|l| self.ltb_case.map_or(l, |c| c.effective(l, h))),
            beta_y: None,
            beta_z: None,
            ltb_case: None,
        }
    }
}

/// Rezemare pentru verificarea la compresiune perpendiculară pe fibre (EC5 6.1.5).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bearing {
    /// Reacțiunea de calcul [kN]
    #[serde(with = "serde_kn")]
    pub force: Force,
    /// Lungimea de rezemare l [mm]
    #[serde(with = "serde_mm")]
    pub length: Length,
    /// Majorarea lungimii de contact (max 30 mm pe fiecare parte, EC5 6.1.5(1)) [mm, total]
    #[serde(with = "serde_mm", default = "wc_common::defaults::zero_length")]
    pub extension: Length,
    /// kc,90 (1.0 implicit; 1.5 / 1.75 pentru reazeme discrete conform 6.1.5(4))
    #[serde(default = "wc_common::defaults::one")]
    pub k_c90: f64,
    /// Crestătura grinzii în dreptul reazemului (EC5 6.5.2)
    #[serde(default)]
    pub notch: Option<Notch>,
}

/// Crestătură dreptunghiulară sau teșită la capătul grinzii, în dreptul reazemului (EC5 6.5.2,
/// Figura 6.11). Dimensiunile în mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Notch {
    /// Înălțimea rămasă în dreptul reazemului h_ef [mm]
    pub h_ef: f64,
    /// Distanța de la axa reacțiunii până la colțul crestăturii x [mm]
    #[serde(default)]
    pub x: f64,
    /// Panta teșiturii 1:i (0 = crestătură dreaptă)
    #[serde(default)]
    pub i: f64,
    /// Crestătura e pe fața opusă reazemului (sus, la o grindă rezemată jos): k_v = 1 (6.61)
    #[serde(default)]
    pub opposite: bool,
}

/// k_v, EC5 (6.62)–(6.63). `h` [mm] înălțimea grinzii.
pub fn notch_k_v(n: &Notch, h: f64, kind: MaterialKind) -> f64 {
    if n.opposite {
        return 1.0;
    }
    let k_n = match kind {
        MaterialKind::Solid => 5.0,
        MaterialKind::Glulam => 6.5,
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

/// k_shape la torsiune, EC5 (6.15), secțiune dreptunghiulară.
pub fn k_shape_rect(s: &RectSection) -> f64 {
    let (a, b) = (in_mm(s.b), in_mm(s.h));
    let (small, big) = if a <= b { (a, b) } else { (b, a) };
    (1.0 + 0.15 * big / small).min(2.0)
}

/// Tensiunea maximă din torsiune pe secțiunea dreptunghiulară [N/mm²]:
/// τ = T·(3 + 1,8·b/h)/(h·b²), b latura mică (Roark, eroare < 5%). `t` [N·mm].
pub fn torsion_stress_rect(s: &RectSection, t: f64) -> f64 {
    let (a, b) = (in_mm(s.b), in_mm(s.h));
    let (small, big) = if a <= b { (a, b) } else { (b, a) };
    t.abs() * (3.0 + 1.8 * small / big) / (big * small * small)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberDesign {
    pub material: StrengthClass,
    pub section: RectSection,
    pub service_class: ServiceClass,
    /// ksys, EC5 6.6 (1.0 implicit, 1.1 pentru sisteme de elemente similare)
    #[serde(default = "wc_common::defaults::one")]
    pub k_sys: f64,
    #[serde(default)]
    pub stability: Stability,
    #[serde(default)]
    pub bearing: Option<Bearing>,
}

impl MemberDesign {
    /// Același element din `n` piese alăturate (secțiunea de `n` ori mai lată, minim 1).
    pub fn widened(&self, n: usize) -> Self {
        let mut m = self.clone();
        m.section = self.section.widened(n.max(1) as f64);
        m
    }
    /// Greutatea proprie pe metru liniar [kN/m].
    pub fn weight_per_m(&self) -> f64 {
        in_m(self.section.b)
            * in_m(self.section.h)
            * wc_common::units::in_kg_m3(self.material.props().rho_mean)
            * wc_common::GRAVITY
            / 1000.0
    }
}

/// Rezistențele de calcul folosite (în JSON: N/mm²).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DesignStrengths {
    pub k_mod: f64,
    pub gamma_m: f64,
    #[serde(with = "serde_n_mm2")]
    pub f_m_y_d: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_m_z_d: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_t0_d: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_c0_d: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_c90_d: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_v_d: Pressure,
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
    let fd = |fk: Pressure| fk * (k_mod * m.k_sys / gm);
    let s = m.section;
    DesignStrengths {
        k_mod,
        gamma_m: gm,
        f_m_y_d: fd(p.f_m_k) * coef::k_h(kind, s.h, p.rho_k),
        f_m_z_d: fd(p.f_m_k) * coef::k_h(kind, s.b, p.rho_k),
        f_t0_d: fd(p.f_t0_k) * coef::k_h(kind, s.max_dim(), p.rho_k),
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
        MaterialKind::Glulam => {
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
    let d = design_strengths(m, duration);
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
    for (vf, axis) in [(f.v_z, "z"), (f.v_y, "y")] {
        if wc_common::units::in_kn(vf).abs() > EPS {
            let tau: Pressure = vf.abs() / a_ef * 1.5;
            checks.push(CheckResult {
                reference: "EC5 6.1.7 (6.13)".into(),
                title: format!("Forfecare (V{axis})"),
                utilization: r(tau, d.f_v_d),
                values: vec![
                    v("kcr", kcr, "-"),
                    stress("τd", tau),
                    stress("fv,d", d.f_v_d),
                ],
            });
        }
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
    let tq = wc_common::units::in_knm(f.m_x).abs() * 1e6;
    if tq > EPS {
        // piesele se răsucesc fiecare în parte
        let (one, share) = sp.map_or((s, 1.0), |c| (m.section, 1.0 / c.n() as f64));
        let tau_t = torsion_stress_rect(&one, tq * share);
        let ks = k_shape_rect(&one);
        let fv = in_n_mm2(d.f_v_d);
        checks.push(CheckResult {
            reference: "EC5 6.1.8 (6.14), (6.15)".into(),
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
        let ty = (wc_common::units::in_kn(f.v_y).abs() * 1e3 * 1.5 / in_mm2(a_ef)) / fv;
        let tz = (wc_common::units::in_kn(f.v_z).abs() * 1e3 * 1.5 / in_mm2(a_ef)) / fv;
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

#[cfg(test)]
mod tests {
    use super::*;
    use wc_common::units::m as meters;

    fn beam(b: f64, h: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(b, h),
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
    fn notch_k_v_hand_calculation() {
        // h = 200, h_ef = 150 (α = 0,75), x = 50, crestătură dreaptă, lemn masiv
        let n = Notch {
            h_ef: 150.0,
            x: 50.0,
            i: 0.0,
            opposite: false,
        };
        let kv = notch_k_v(&n, 200.0, MaterialKind::Solid);
        let den = 200f64.sqrt()
            * ((0.75f64 * 0.25).sqrt() + 0.8 * 50.0 / 200.0 * (1.0 / 0.75 - 0.5625f64).sqrt());
        assert!(
            (kv - 5.0 / den).abs() < 1e-12 && (kv - 0.5809).abs() < 1e-3,
            "{kv}"
        );
        // teșitura mărește k_v; crestătura sus (opusă reazemului) → 1
        assert!(notch_k_v(&Notch { i: 4.0, ..n }, 200.0, MaterialKind::Solid) > kv);
        assert_eq!(
            notch_k_v(
                &Notch {
                    opposite: true,
                    ..n
                },
                200.0,
                MaterialKind::Solid
            ),
            1.0
        );

        let mut m = beam(100.0, 200.0);
        m.bearing = Some(Bearing {
            force: kn(10.0),
            length: mm(100.0),
            extension: mm(0.0),
            k_c90: 1.0,
            notch: Some(n),
        });
        let f = DesignForces {
            v_z: kn(10.0),
            ..Default::default()
        };
        let r = check_member(&m, &f, LoadDuration::MediumTerm);
        let c = r
            .checks
            .iter()
            .find(|c| c.reference.starts_with("EC5 6.5.2"))
            .unwrap();
        let fv = in_n_mm2(r.strengths.f_v_d);
        let tau = 1.5 * 10e3 / (0.67 * 100.0 * 150.0);
        assert!((c.utilization - tau / (kv * fv)).abs() < 1e-9);
    }

    #[test]
    fn torsion_rectangle() {
        let s = RectSection::mm(100.0, 200.0);
        assert!((torsion_stress_rect(&s, 1e6) - 1e6 * 3.9 / (200.0 * 1e4)).abs() < 1e-12);
        assert!((k_shape_rect(&s) - 1.3).abs() < 1e-12);
        assert!((k_shape_rect(&RectSection::mm(50.0, 300.0)) - 1.9).abs() < 1e-12);
        let f = DesignForces {
            m_x: knm(1.0),
            v_z: kn(10.0),
            ..Default::default()
        };
        let r = check_member(&beam(100.0, 200.0), &f, LoadDuration::MediumTerm);
        let t = r.checks.iter().find(|c| c.title == "Torsiune").unwrap();
        let fv = in_n_mm2(r.strengths.f_v_d);
        assert!((t.utilization - 1.95 / (1.3 * fv)).abs() < 1e-9);
        let i = r
            .checks
            .iter()
            .find(|c| c.title == "Torsiune + forfecare")
            .unwrap();
        let tz = 1.5 * 10e3 / (0.67 * 2e4) / fv;
        assert!((i.utilization - (t.utilization + tz * tz)).abs() < 1e-9);
    }

    #[test]
    fn bending_c24() {
        // fm,d = 0.8·24/1.3 = 14.769; σ = 8e6/(100·200²/6) = 12.0
        let r = check_member(
            &beam(100.0, 200.0),
            &DesignForces {
                m_y: knm(8.0),
                ..Default::default()
            },
            LoadDuration::MediumTerm,
        );
        close(in_n_mm2(r.strengths.f_m_y_d), 14.7692);
        close(find(&r, "6.1.6").utilization, 12.0 / 14.7692);
    }

    #[test]
    fn shear_c24() {
        // τ = 1.5·10000/(0.67·100·200) = 1.1194; fv,d = 0.8·4/1.3 = 2.4615
        let r = check_member(
            &beam(100.0, 200.0),
            &DesignForces {
                v_z: kn(10.0),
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
        m.stability.l_ef_y = Some(meters(3.0));
        m.stability.l_ef_z = Some(meters(3.0));
        let r = check_member(
            &m,
            &DesignForces {
                n: kn(-30.0),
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
                m_y: knm(1.0),
                ..Default::default()
            },
            LoadDuration::MediumTerm,
        );
        assert!(in_n_mm2(r.strengths.f_m_y_d) > 14.7692);
    }

    #[test]
    fn ltb_solid() {
        // 60x240, lef = 4 m: σcrit = 0.78·60²·7400/(240·4000) = 21.645; λrel,m = 1.0530; kcrit = 0.7703
        let mut m = beam(60.0, 240.0);
        m.stability.l_ef_ltb = Some(meters(4.0));
        let r = check_member(
            &m,
            &DesignForces {
                m_y: knm(5.0),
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
                n: kn(50.0),
                m_y: knm(4.0),
                ..Default::default()
            },
            LoadDuration::ShortTerm,
        );
        // ft0,d = 0.9·14.5/1.3 = 10.0385, kh(200)=1; σt = 2.5; fm,d = 16.615; σm = 6.0
        close(find(&r, "6.17").utilization, 2.5 / 10.0385 + 6.0 / 16.6154);
    }

    #[test]
    fn json_in_engineering_units() {
        let json = r#"{"material":"C24","section":{"b":100,"h":200},"service_class":"SC1",
                       "stability":{"l_ef_y":3.0,"l_ef_z":null}}"#;
        let m: MemberDesign = serde_json::from_str(json).unwrap();
        assert_eq!(m.stability.l_ef_y, Some(meters(3.0)));
        let f: DesignForces = serde_json::from_str(r#"{"n":-30,"m_y":2.5}"#).unwrap();
        close(wc_common::units::in_knm(f.m_y), 2.5);
        let out = serde_json::to_value(check_member(&m, &f, LoadDuration::MediumTerm)).unwrap();
        close(out["strengths"]["f_m_y_d"].as_f64().unwrap(), 14.7692);
    }

    #[test]
    fn beta_scales_buckling_length() {
        let mut a = beam(100.0, 100.0);
        a.stability.l_ef_y = Some(meters(1.5));
        a.stability.l_ef_z = Some(meters(1.5));
        a.stability.beta_y = Some(EndConditions::FixedFree.beta());
        a.stability.beta_z = Some(2.0);
        let mut b = beam(100.0, 100.0);
        b.stability.l_ef_y = Some(meters(3.0));
        b.stability.l_ef_z = Some(meters(3.0));
        let f = DesignForces {
            n: kn(-20.0),
            ..Default::default()
        };
        let ra = check_member(&a, &f, LoadDuration::MediumTerm);
        let rb = check_member(&b, &f, LoadDuration::MediumTerm);
        let u = |r: &MemberReport| find(r, "6.23").utilization;
        assert!((u(&ra) - u(&rb)).abs() < 1e-12);
        let c = find(&ra, "6.23");
        assert!(c
            .values
            .iter()
            .any(|v| v.symbol == "βy" && (v.value - 2.0).abs() < 1e-12));
    }

    #[test]
    fn ltb_table_6_1() {
        let h = mm(200.0);
        let l = meters(4.0);
        let c = |support, level| LtbCase { support, level }.effective(l, h);
        assert!((in_m(c(LtbSupport::SimpleUniform, LoadLevel::Centroid)) - 3.6).abs() < 1e-12);
        assert!((in_m(c(LtbSupport::SimpleUniform, LoadLevel::Compressed)) - 4.0).abs() < 1e-12);
        assert!((in_m(c(LtbSupport::SimpleMidPoint, LoadLevel::Tensioned)) - 3.1).abs() < 1e-12);
        assert!((in_m(c(LtbSupport::CantileverUniform, LoadLevel::Centroid)) - 2.0).abs() < 1e-12);
        // în verificare: ℓef din tabel = verificare cu ℓef dat direct
        let mut a = beam(60.0, 240.0);
        a.stability.l_ef_ltb = Some(l);
        a.stability.ltb_case = Some(LtbCase {
            support: LtbSupport::SimpleUniform,
            level: LoadLevel::Compressed,
        });
        let mut b = beam(60.0, 240.0);
        b.stability.l_ef_ltb = Some(meters(4.0 * 0.9 + 0.48));
        let f = DesignForces {
            m_y: knm(4.0),
            ..Default::default()
        };
        let u = |m: &MemberDesign| {
            find(&check_member(m, &f, LoadDuration::MediumTerm), "6.33").utilization
        };
        assert!((u(&a) - u(&b)).abs() < 1e-12);
    }
}
