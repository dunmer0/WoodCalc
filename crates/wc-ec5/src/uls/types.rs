//! Datele verificării la SLU: eforturile de calcul, lungimile de flambaj, rezemarea, elementul
//! și raportul verificărilor.

use serde::{Deserialize, Serialize};
use wc_common::units::{
    in_m, kn, knm, serde_kn, serde_knm, serde_mm, serde_n_mm2, serde_opt_m, Force, Length, Moment,
    Pressure,
};
use wc_common::{CheckResult, LoadDuration, ServiceClass};
use wc_materials::{RectSection, StrengthClass};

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

pub(super) fn zero_force() -> Force {
    kn(0.0)
}

pub(super) fn zero_moment() -> Moment {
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
    /// Rezistența la forfecare pe direcția lui b, când diferă de `f_v_d` (LVL pe cant)
    #[serde(
        with = "wc_common::units::serde_opt_n_mm2",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub f_v_y_d: Option<Pressure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberReport {
    pub duration: LoadDuration,
    pub strengths: DesignStrengths,
    pub checks: Vec<CheckResult>,
    pub max_utilization: f64,
    pub ok: bool,
}
