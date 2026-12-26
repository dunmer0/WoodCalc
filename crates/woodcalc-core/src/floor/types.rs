//! Datele de intrare și rezultatele calculului unui planșeu.

use crate::beam_analysis::BeamAnalysis;
use serde::{Deserialize, Serialize};
use wc_actions::Action;
use wc_common::CheckResult;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::MemberDesign;

/// Alcătuirea planșeului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FloorKind {
    /// Dulapi simpli, câte unul la fiecare interax
    Joists,
    /// Panou cu cadru dublu: `joist` = o piesă a feței de jos, `top` = o piesă a feței de sus,
    /// `per_face` piese pe fiecare față la îmbinarea modulelor
    Panel {
        top: MemberDesign,
        #[serde(default = "wc_common::defaults::two_usize")]
        per_face: usize,
        /// Fețele lucrează împreună ca grindă Vierendeel pe grosime (traversele = montanți);
        /// `None` = fețe fără conlucrare, încărcarea împărțită după EI
        #[serde(default)]
        girder: Option<Box<crate::panel::PanelGirder>>,
    },
}

/// O încărcare pe suprafață [kN/m²] pe o acțiune.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloorLoad {
    pub action: usize,
    pub value: f64,
}

/// Modurile unei plăci ortotrope dreptunghiulare simplu rezemate pe contur (Navier).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateModes {
    pub f11: f64,
    /// Numărul modurilor cu f_mn < f_lim
    pub n40: usize,
}

/// Datele pentru verificarea la vibrații (EC5 7.3.3).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloorVibration {
    /// Lățimea planșeului, perpendicular pe grinzi [m]
    pub width: f64,
    /// Rigiditatea plăcii de deasupra perpendicular pe grinzi, (EI)_b [Nm²/m]
    pub deck_ei: f64,
    /// Limita săgeții sub 1 kN, a [mm/kN] (NB: 1,0 … 1,6)
    #[serde(default = "a_default")]
    pub a: f64,
    /// Fracțiunea din amortizarea critică ζ (EC5 7.3.1(3): 0,01)
    #[serde(default = "zeta_default")]
    pub damping: f64,
}

fn a_default() -> f64 {
    1.5
}

fn zeta_default() -> f64 {
    0.01
}

/// Un perete (de la etaj) care stă pe planșeu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorWallLoad {
    pub wall: Box<crate::wall::WallInput>,
    /// Peretele e paralel cu grinzile (stă pe o singură grindă, între `x1` și `x2`); altfel e
    /// perpendicular și trece peste toate grinzile la `x`
    #[serde(default)]
    pub along: bool,
    /// Poziția peretelui perpendicular, de la primul reazem [m]
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub x1: f64,
    #[serde(default)]
    pub x2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorInput {
    pub name: String,
    #[serde(flatten)]
    pub kind: FloorKind,
    /// O piesă a grinzii (la panou: a feței de jos)
    pub joist: MemberDesign,
    /// Deschiderile [m] (simplu rezemat: una)
    pub spans: Vec<f64>,
    /// Interaxul grinzilor / lățimea modulului [m]
    pub spacing: f64,
    /// Încărcări pe suprafață [kN/m²], pe acțiuni (greutatea grinzilor se adaugă automat)
    #[serde(default)]
    pub loads: Vec<FloorLoad>,
    pub sls: DeflectionCategory,
    #[serde(default)]
    pub vibration: Option<FloorVibration>,
    /// Placă OSB prinsă cu tije de dulapi, lucrând compus (EC5 Anexa B); doar la dulapi simpli
    #[serde(default)]
    pub deck: Option<crate::floor::deck::DeckComposite>,
    /// Pereți de la etaj care stau direct pe planșeu
    #[serde(default)]
    pub walls: Vec<FloorWallLoad>,
    pub actions: Vec<Action>,
    /// Încărcări liniare perpendiculare pe grinzi (pereți, tălpi de popi) [kN/m], la abscisa x
    #[serde(default)]
    pub line_loads: Vec<FloorLineLoad>,
    /// Popii unei șarpante pe scaune care stau pe planșeu (pe o talpă, perpendicular pe grinzi)
    #[serde(default)]
    pub posts: Option<FloorPosts>,
    /// Planșeul ca diafragmă orizontală (EC5 9.2.3.2)
    #[serde(default)]
    pub diaphragm: Option<crate::floor::diaphragm::FloorDiaphragm>,
}

/// Încărcare liniară perpendiculară pe grinzi [kN/m], la x [m] de la reazemul din stânga.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloorLineLoad {
    pub action: usize,
    pub x: f64,
    pub value: f64,
}

/// Linia de popi a unei șarpante care reazemă pe planșeu prin talpa popilor, la x [m] de la
/// reazemul din stânga: forța popului / distanța dintre popi, ca încărcare liniară (talpa o
/// repartizează pe grinzi).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorPosts {
    pub roof: Box<crate::roof::PurlinRoofInput>,
    #[serde(default)]
    pub purlin: crate::roof::PostLine,
    pub x: f64,
}

/// Rezultatul pe un grup de grinzi (o față).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorGroup {
    pub name: String,
    /// Piese în grup și partea din încărcare preluată
    pub pieces: usize,
    pub share: f64,
    pub analysis: BeamAnalysis,
}

/// Reacțiunea planșeului pe reazem, pe acțiuni [kN/m de reazem] (caracteristic).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorReaction {
    pub action: Action,
    pub left: f64,
    pub right: f64,
    /// Suma reacțiunilor de pe toate reazemele (greutatea pe metru de lățime a planșeului)
    #[serde(default)]
    pub total: f64,
    /// Reacțiunile pe fiecare reazem, de la stânga la dreapta (inclusiv cele intermediare)
    #[serde(default)]
    pub supports: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VibrationResult {
    pub mass: f64,
    pub ei_l: f64,
    pub f1: f64,
    /// f₁ din modelul de placă ortotropă rezemată pe contur [Hz]
    #[serde(default)]
    pub f1_plate: Option<f64>,
    /// Numărul modurilor plăcii sub 40 Hz (de comparat cu n₄₀ din (7.7))
    #[serde(default)]
    pub n40_plate: Option<usize>,
    pub w: f64,
    pub k_dist: f64,
    pub v: Option<f64>,
    pub v_lim: Option<f64>,
    pub checks: Vec<CheckResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorAnalysis {
    pub groups: Vec<FloorGroup>,
    pub reactions: Vec<FloorReaction>,
    pub vibration: Option<VibrationResult>,
    /// Modelul grinzii compuse dulap + OSB (dacă e dată placa)
    #[serde(default)]
    pub deck: Option<crate::floor::deck::DeckModel>,
    /// Verificarea diafragmei orizontale
    #[serde(default)]
    pub diaphragm: Option<crate::floor::diaphragm::DiaphragmResult>,
    pub notes: Vec<String>,
    pub max_utilization: f64,
    pub ok: bool,
}
