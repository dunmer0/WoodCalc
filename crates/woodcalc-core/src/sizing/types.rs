//! Datele dimensionării automate: modelul, piesele care se pot schimba, opțiunile și rezultatul.

use crate::beam_analysis::BeamAnalysisInput;
use crate::floor::FloorInput;
use crate::roof::PurlinRoofInput;
use crate::structure3d::Structure3dInput;
use crate::truss::TrussInput;
use crate::wall::WallInput;
use serde::{Deserialize, Serialize};
use wc_ec5::MemberDesign;

/// Modelul de dimensionat, cu datele complete de calcul (ca la comanda lui de analiză).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", content = "input", rename_all = "snake_case")]
pub enum DesignModel {
    Element(Box<BeamAnalysisInput>),
    Roof(Box<PurlinRoofInput>),
    Truss(Box<TrussInput>),
    Wall(Box<WallInput>),
    Floor(Box<FloorInput>),
    Structure(Box<Structure3dInput>),
}

/// Ce se poate schimba la o piesă.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeMode {
    Free,
    KeepB,
    KeepH,
    Square,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slot {
    pub key: String,
    pub label: String,
    pub material: wc_materials::StrengthClass,
    /// Secțiunea unei piese [mm]
    pub b: f64,
    pub h: f64,
    /// Piese alăturate
    pub pieces: usize,
    /// Utilizarea maximă a verificărilor care depind de secțiunea piesei
    pub utilization: f64,
    /// Volumul de lemn [m³]; `None` = nu se poate estima
    pub volume: Option<f64>,
    /// Modul implicit la dimensionare
    pub mode: SizeMode,
}

/// La ce se referă volumul.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeScope {
    /// Toată structura
    Total,
    /// O bucată (un element, o fermă)
    Piece,
    /// O fâșie de planșeu cu lățimea de 1 m
    Strip,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DesignSummary {
    pub slots: Vec<Slot>,
    /// Utilizarea maximă a modelului, cu tot cu îmbinări
    pub max_utilization: f64,
    /// Utilizarea maximă a pieselor
    pub members_utilization: f64,
    /// Utilizarea maximă a verificărilor care nu țin de o piesă (îmbinări, diafragmă, reguli)
    pub other_utilization: Option<f64>,
    pub volume: Option<f64>,
    pub scope: VolumeScope,
    /// Aria aferentă volumului, în plan [m²] (la pereți, aria fațadei)
    pub area: Option<f64>,
}

/// Dimensiunile disponibile [mm].
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SizeList {
    pub widths: Vec<f64>,
    pub heights: Vec<f64>,
}

impl SizingOptions {
    /// Lista de dimensiuni a materialului.
    pub fn sizes(&self, kind: wc_materials::MaterialKind) -> &SizeList {
        match kind {
            wc_materials::MaterialKind::Solid => &self.solid,
            wc_materials::MaterialKind::Glulam => &self.glulam,
            wc_materials::MaterialKind::Lvl => &self.lvl,
        }
    }
}

pub(crate) fn lvl_sizes() -> SizeList {
    SizeList {
        widths: vec![27.0, 33.0, 39.0, 45.0, 51.0, 57.0, 63.0, 75.0],
        heights: vec![
            200.0, 220.0, 240.0, 260.0, 300.0, 360.0, 400.0, 450.0, 500.0, 600.0,
        ],
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SlotRule {
    pub key: String,
    pub mode: SizeMode,
    #[serde(default)]
    pub b_min: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SizingOptions {
    /// Pragul de utilizare (0,85 = 85%)
    pub target: f64,
    pub solid: SizeList,
    pub glulam: SizeList,
    /// LVL: grosimi de placă și înălțimi uzuale, dacă interfața nu le trimite
    #[serde(default = "lvl_sizes")]
    pub lvl: SizeList,
    /// Regulile pieselor; o piesă fără regulă folosește modul implicit
    #[serde(default)]
    pub rules: Vec<SlotRule>,
    /// Aceeași lățime b la toate piesele care se schimbă (ferme cu plăci pe fețe)
    #[serde(default)]
    pub same_width: bool,
    #[serde(default = "default_ratio")]
    pub ratio_max: f64,
    #[serde(default = "default_runs")]
    pub max_runs: usize,
    /// După secțiuni, alege și numărul de tije al îmbinărilor date de utilizator
    #[serde(default = "wc_common::defaults::yes")]
    pub joints: bool,
}

pub(super) fn default_ratio() -> f64 {
    5.0
}

pub(super) fn default_runs() -> usize {
    80
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SizingResult {
    pub before: DesignSummary,
    pub after: DesignSummary,
    /// Piesele la care nicio dimensiune din listă nu trece
    pub failed: Vec<String>,
    pub runs: usize,
    /// S-a oprit la limita de rulări: secțiunile pot să nu fie cele mai mici
    pub truncated: bool,
    /// Grupurile de tije dimensionate odată cu secțiunile (gol dacă modelul nu are sau nu s-a cerut)
    pub joints: Vec<JointChange>,
}

/// Un grup de tije, înainte și după dimensionare.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JointChange {
    pub key: String,
    pub label: String,
    pub rows: usize,
    /// Tije pe rând
    pub before: usize,
    pub after: usize,
    /// Utilizarea de capacitate (fără distanțele minime), cu secțiunile noi
    pub utilization_before: f64,
    pub utilization_after: f64,
    /// Nici numărul cel mai mare de tije pe rând nu ajunge
    pub failed: bool,
}

pub(super) struct SlotMut<'a> {
    pub(super) key: String,
    pub(super) label: String,
    pub(super) member: &'a mut MemberDesign,
    pub(super) pieces: usize,
    pub(super) mode: SizeMode,
}
