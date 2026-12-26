//! Datele de intrare și rezultatele calculului unei grinzi metalice.

use crate::ec3::{
    ChannelTorsion, LoadPosition, LtbResult, SectionResistance, SteelGrade, WebBearing,
};
use crate::profiles::ISection;
use serde::{Deserialize, Serialize};
use wc_actions::Action;

/// O încărcare pe grindă, în sens gravitațional (pozitiv în jos) [kN/m, kN; x în m de la stânga].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SteelLoadKind {
    Line { q: f64, x1: f64, x2: f64 },
    Point { p: f64, x: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SteelLoad {
    pub action: usize,
    pub load: SteelLoadKind,
}

/// Legăturile laterale ale tălpii comprimate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LateralRestraint {
    /// Doar la reazeme (furcă)
    #[default]
    Ends,
    /// Legături la distanța dată [m] (ex. grinzile planșeului prinse de talpă)
    Spacing { spacing: f64 },
    /// Talpa comprimată legată continuu: fără flambaj prin încovoiere-răsucire
    Continuous,
}

pub(super) fn l250() -> f64 {
    250.0
}

pub(super) fn l300() -> f64 {
    300.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelBeam {
    pub name: String,
    /// Numele profilului din catalog („IPE 240”)
    pub profile: String,
    pub grade: SteelGrade,
    /// Deschiderea [m]
    pub span: f64,
    #[serde(default)]
    pub restraint: LateralRestraint,
    #[serde(default)]
    pub load_position: LoadPosition,
    #[serde(default = "wc_common::defaults::yes")]
    pub self_weight: bool,
    /// Limita săgeții totale (combinația caracteristică) L / …
    #[serde(default = "l250")]
    pub limit_total: f64,
    /// Limita săgeții din acțiunile variabile L / …
    #[serde(default = "l300")]
    pub limit_variable: f64,
    #[serde(default)]
    pub loads: Vec<SteelLoad>,
    /// Lungimea de rezemare la capete [mm] (pentru inima la forțe concentrate)
    #[serde(default = "l100")]
    pub bearing: f64,
    /// La U: răsucirea e împiedicată (ex. două U prinse spate în spate) sau sarcina trece prin
    /// centrul de tăiere; altfel sarcina e la mijlocul tălpii și se verifică torsiunea
    #[serde(default)]
    pub torsion_restrained: bool,
}

pub(super) fn l100() -> f64 {
    100.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelBeamInput {
    pub beam: SteelBeam,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelCheck {
    pub name: String,
    pub reference: String,
    pub demand: f64,
    pub capacity: f64,
    pub unit: String,
    pub utilization: f64,
    pub combo: String,
    /// Abscisa [m]
    pub x: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnvelopePoint {
    pub x: f64,
    pub m_max: f64,
    pub m_min: f64,
    pub v_max: f64,
    pub v_min: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelBeamResult {
    pub profile: ISection,
    pub section: SectionResistance,
    /// Acțiunile (cu greutatea proprie adăugată dacă proiectul nu are acțiune permanentă)
    pub actions: Vec<Action>,
    /// Greutatea proprie [kN/m]
    pub self_weight: f64,
    pub checks: Vec<SteelCheck>,
    /// Tronsoanele LTB în combinația care le solicită cel mai mult
    pub ltb: Vec<LtbResult>,
    /// Inima la reazem (capăt) și sub forțele concentrate din câmp
    #[serde(default)]
    pub web: Vec<WebBearing>,
    /// Torsiunea la U (combinația cea mai defavorabilă)
    #[serde(default)]
    pub torsion: Option<ChannelTorsion>,
    pub envelope: Vec<EnvelopePoint>,
    /// Săgeata totală în combinația caracteristică cea mai defavorabilă [(x m, w mm)]
    pub deflection: Vec<(f64, f64)>,
    /// Reacțiunile caracteristice pe acțiuni [kN] (stânga, dreapta), pozitiv în sus
    pub reactions: Vec<(f64, f64)>,
    pub max_utilization: f64,
    pub ok: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum SteelError {
    UnknownProfile(String),
    BadSpan,
    BadAction(usize),
}

impl std::fmt::Display for SteelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SteelError::UnknownProfile(p) => write!(f, "profilul „{p}” nu e în catalog"),
            SteelError::BadSpan => write!(f, "deschiderea trebuie să fie pozitivă"),
            SteelError::BadAction(k) => write!(f, "încărcarea {k} are o acțiune inexistentă"),
        }
    }
}
