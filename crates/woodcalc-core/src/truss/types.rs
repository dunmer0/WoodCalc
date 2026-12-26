//! Datele de intrare și rezultatele calculului unei ferme.

use crate::beam_analysis::{AnalysisError, ElementLoad, SnowDetail};
use crate::joints::{TrussJoints, TrussNodeGroup};
use crate::roof::{RafterWindCase, RoofError};
use serde::{Deserialize, Serialize};
use wc_actions::{Action, Combination};
use wc_common::CheckResult;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{MemberDesign, MemberReport, Stability};
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::SnowSite;
use wc_loads::wind::WindSite;
use wc_truss::{Role, TrussLayout, TrussType};

fn truss_sls() -> DeflectionCategory {
    DeflectionCategory::TrussOtherJoints
}

/// Secțiunile barelor, pe roluri.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussMembers {
    pub top_chord: MemberDesign,
    pub bottom_chord: MemberDesign,
    pub diagonal: MemberDesign,
    pub vertical: MemberDesign,
    /// Clește / grindă de tavan (ferma de mansardă)
    #[serde(default = "crate::roof::default_collar")]
    pub collar: MemberDesign,
}

impl TrussMembers {
    pub fn of(&self, r: Role) -> &MemberDesign {
        match r {
            Role::TopChord => &self.top_chord,
            Role::BottomChord => &self.bottom_chord,
            Role::Diagonal => &self.diagonal,
            Role::Vertical => &self.vertical,
            Role::Collar => &self.collar,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussInput {
    pub name: String,
    pub truss: TrussType,
    pub members: TrussMembers,
    /// Distanța dintre ferme [m] (lățimea aferentă)
    pub spacing: f64,
    /// Învelitoare, astereală / șipci, pe suprafața acoperișului [kN/m²] (permanentă)
    #[serde(default)]
    pub roof_dead_load: f64,
    /// Tavan, termoizolație atârnate de talpa inferioară [kN/m²] (permanentă)
    #[serde(default)]
    pub ceiling_dead_load: f64,
    /// Încărcări suplimentare pe talpa superioară; abscisele pe orizontală, de la capătul
    /// streașinii (la fermele de acoperiș se pun pe ambele ape)
    #[serde(default)]
    pub top_loads: Vec<ElementLoad>,
    /// Încărcări suplimentare pe talpa inferioară; abscisele de la reazemul din stânga
    #[serde(default)]
    pub bottom_loads: Vec<ElementLoad>,
    /// Zăpada din datele proiectului (la fermele de acoperiș: cazurile (i) și (ii))
    #[serde(default = "wc_common::defaults::yes")]
    pub auto_snow: bool,
    /// Vântul din datele proiectului, pe toate zonele (doar fermele de acoperiș)
    #[serde(default = "wc_common::defaults::yes")]
    pub auto_wind: bool,
    /// Tălpi continue în noduri; altfel toate nodurile sunt articulate
    #[serde(default = "wc_common::defaults::yes")]
    pub continuous_chords: bool,
    /// Distanța dintre legăturile laterale ale tălpii superioare (pane, șipci cu contravântuiri)
    /// [m]; implicit lungimea barei
    #[serde(default)]
    pub top_lateral: Option<f64>,
    /// Distanța dintre legăturile laterale ale tălpii inferioare [m]; implicit lungimea barei
    #[serde(default)]
    pub bottom_lateral: Option<f64>,
    #[serde(default = "truss_sls")]
    pub sls_category: DeflectionCategory,
    pub actions: Vec<Action>,
    #[serde(default)]
    pub snow: Option<SnowSite>,
    #[serde(default)]
    pub wind: Option<WindSite>,
    /// Acțiunea seismică simplificată (P100-1): forța orizontală c·(G + 0,4·S) pe căpriori / bare
    #[serde(default)]
    pub seismic: Option<SeismicSite>,
    /// Nodurile (plăci și tije) și lunecarea lor în săgeată
    #[serde(default)]
    pub joints: TrussJoints,
}

/// Rezultatul unei bare (înfășurătoarea combinațiilor SLU).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussBarResult {
    pub name: String,
    pub role: Role,
    /// Lungimea barei [m]
    pub length: f64,
    /// Lungimile de flambaj / deversare folosite
    pub stability: Stability,
    /// Efortul axial de calcul maxim (întindere) și minim (compresiune) din combinațiile SLU [kN]
    pub n_max: f64,
    pub n_min: f64,
    /// Momentul încovoietor maxim în valoare absolută [kNm]
    pub m_max: f64,
    /// Combinația determinantă (index în `combos`)
    pub combo: usize,
    /// Stația determinantă: distanța de la nodul i [m] și eforturile acolo [kN, kNm]
    pub x: f64,
    pub n: f64,
    pub m: f64,
    pub v: f64,
    pub report: MemberReport,
    pub max_utilization: f64,
    /// Efortul axial la mijlocul barei, pe acțiuni [kN] (pentru îmbinări)
    pub n_per_action: Vec<f64>,
}

/// Eforturile unei bare într-o combinație (pentru desen).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarForces {
    /// Efortul axial la mijlocul barei [kN], pozitiv = întindere
    pub n: f64,
    /// Momentul în stații: [poziția relativă 0…1 de la nodul i, M kNm]
    pub m: Vec<[f64; 2]>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussCombo {
    pub combination: Combination,
    pub bars: Vec<BarForces>,
    /// Reacțiunile [fx, fz] [kN] pe fiecare reazem, de la stânga la dreapta (fz pozitiv în sus)
    pub reactions: Vec<[f64; 2]>,
    pub max_utilization: f64,
}

/// Reacțiunile de calcul extreme pe un reazem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SupportSummary {
    /// Apăsarea maximă [kN] și combinația
    pub down: f64,
    pub down_combo: String,
    /// Reacțiunea minimă [kN]; negativă = ridicare (ancorare necesară)
    pub up: f64,
    pub up_combo: String,
    /// Forța orizontală maximă în valoare absolută [kN]
    pub horizontal: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussSls {
    pub checks: Vec<CheckResult>,
    /// Abscisa săgeții maxime [m]
    pub x: f64,
    /// Săgeata finală netă în stațiile tălpii inferioare: [x m, w mm]
    pub curve: Vec<[f64; 2]>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussAnalysis {
    pub layout: TrussLayout,
    pub actions: Vec<Action>,
    pub bars: Vec<TrussBarResult>,
    pub combos: Vec<TrussCombo>,
    pub governing: Option<usize>,
    pub sls: TrussSls,
    /// Reacțiunile extreme pe fiecare reazem (ordinea din `layout.supports`)
    pub supports: Vec<SupportSummary>,
    /// Reacțiunile pe acțiuni: reazem × [fx, fz] [kN]
    pub action_reactions: Vec<Vec<[f64; 2]>>,
    pub snow: Vec<SnowDetail>,
    /// Forța seismică pe prima bară a tălpii superioare (pentru afișare)
    #[serde(default)]
    pub seismic: Option<crate::beam_analysis::SeismicDetail>,
    pub wind_cases: Vec<RafterWindCase>,
    /// Greutatea proprie a fermei [kN]
    pub self_weight: f64,
    /// Grupurile de tije din noduri (gol dacă îmbinările nu se calculează)
    #[serde(default)]
    pub joints: Vec<TrussNodeGroup>,
    pub max_utilization: f64,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum TrussAnalysisError {
    Geometry(String),
    Analysis(AnalysisError),
}

impl std::fmt::Display for TrussAnalysisError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrussAnalysisError::Geometry(s) => write!(f, "{s}"),
            TrussAnalysisError::Analysis(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for TrussAnalysisError {}

impl From<AnalysisError> for TrussAnalysisError {
    fn from(e: AnalysisError) -> Self {
        TrussAnalysisError::Analysis(e)
    }
}

impl From<RoofError> for TrussAnalysisError {
    fn from(e: RoofError) -> Self {
        match e {
            RoofError::Geometry(s) => TrussAnalysisError::Geometry(s),
            RoofError::Analysis(a) => TrussAnalysisError::Analysis(a),
        }
    }
}

impl From<wc_statics::StaticsError> for TrussAnalysisError {
    fn from(e: wc_statics::StaticsError) -> Self {
        TrussAnalysisError::Analysis(e.into())
    }
}

impl From<wc_statics::BeamError> for TrussAnalysisError {
    fn from(e: wc_statics::BeamError) -> Self {
        TrussAnalysisError::Analysis(e.into())
    }
}
