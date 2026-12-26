//! Datele unei îmbinări cu tije (tipul, piesele, alcătuirea) și rezultatele verificării.

use crate::capacity::Mode;
use crate::fastener::Fastener;
use serde::{Deserialize, Serialize};
use wc_common::{CheckResult, LoadDuration, ServiceClass, Value};
use wc_materials::StrengthClass;

/// Alcătuirea îmbinării.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JointType {
    /// Lemn-lemn, o tăietură: piesa 1 sub cap, piesa 2 în vârf
    TimberSingle,
    /// Lemn-lemn, două tăieri: piesa 1 = cele două piese laterale (fiecare de grosime t),
    /// piesa 2 = piesa centrală
    TimberDouble,
    /// Oțel-lemn, o tăietură: placă de oțel pe o față a piesei 1 (și piesa de beton a unei ancore)
    SteelSingle { plate_t: f64 },
    /// Oțel-lemn, două plăci exterioare, piesa 1 la mijloc (buloane / dorni)
    SteelOuter { plate_t: f64 },
    /// Oțel-lemn, placă în fanta piesei 1 (t = lățimea totală a piesei 1)
    SteelCenter { plate_t: f64 },
}

impl JointType {
    pub fn is_steel(&self) -> bool {
        !matches!(self, JointType::TimberSingle | JointType::TimberDouble)
    }
    pub fn shear_planes(&self) -> usize {
        match self {
            JointType::TimberSingle | JointType::SteelSingle { .. } => 1,
            _ => 2,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            JointType::TimberSingle => "lemn-lemn, o tăietură",
            JointType::TimberDouble => "lemn-lemn, două tăieri",
            JointType::SteelSingle { .. } => "oțel-lemn, o tăietură",
            JointType::SteelOuter { .. } => "oțel-lemn, plăci exterioare",
            JointType::SteelCenter { .. } => "oțel-lemn, placă în fantă",
        }
    }
}

/// O piesă de lemn din îmbinare. Dimensiuni în mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JointMember {
    pub material: StrengthClass,
    /// Grosimea străpunsă de tije [mm]
    pub t: f64,
    /// Înălțimea piesei, perpendicular pe fibre, în planul îmbinării [mm]
    pub h: f64,
}

/// Datele îmbinării.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointSpec {
    pub joint: JointType,
    pub fastener: Fastener,
    pub member1: JointMember,
    /// Piesa 2 (doar lemn-lemn)
    #[serde(default)]
    pub member2: Option<JointMember>,
    /// Unghiul dintre fibrele piesei 2 și ale piesei 1 [°]
    #[serde(default)]
    pub angle_deg: f64,
    #[serde(default)]
    pub both_faces: bool,
    pub rows: usize,
    pub per_row: usize,
    /// a1 (în lungul fibrelor), a2 (între rânduri), a3 (până la capătul piesei 1) [mm]
    pub a1: f64,
    pub a2: f64,
    pub a3: f64,
    pub service_class: ServiceClass,
    /// Verificările NP 005 pentru îmbinări disipative (DCM / DCH)
    #[serde(default)]
    pub seismic: bool,
    /// Îmbinarea e la capătul piesei 2 (forța ⊥ fibre merge pe o singură parte, EC5 8.1.4(2))
    #[serde(default)]
    pub member2_end: bool,
    /// Distanțele dintre găuri sunt date de piesa metalică (agrementul producătorului, ETA):
    /// nu se mai compară cu minimele EC5
    #[serde(default)]
    pub skip_spacing: bool,
    /// Banda metalică (ancoră de căprior, platbandă): se verifică la întindere pe secțiunea netă
    #[serde(default)]
    pub strap: Option<Strap>,
    /// Piesa 1 se termină în îmbinare, la a3 de prima tijă: la oțel-lemn, cu N > 0 (întindere,
    /// tijele trag lemnul spre capăt), se verifică ruperea în bloc și forfecarea în rând (Anexa A)
    #[serde(default = "wc_common::defaults::yes")]
    pub end_tearing: bool,
}

/// Bandă metalică perforată. Dimensiuni în mm, fu în N/mm².
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Strap {
    pub width: f64,
    pub t: f64,
    pub hole_d: f64,
    /// Găuri pe o secțiune transversală
    pub holes_across: usize,
    pub f_u: f64,
}

impl Strap {
    /// Ruperea pe secțiunea netă: 0,9·fu·Anet / γM2 (SR EN 1993-1-1 6.2.3) [N]
    pub fn n_rd(&self) -> f64 {
        let a = (self.width - self.holes_across as f64 * self.hole_d).max(0.0) * self.t;
        0.9 * self.f_u * a / crate::axial::GAMMA_M2
    }
}

/// O ipoteză de calcul pentru îmbinare (valori de calcul). Forțe în kN, moment în kNm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointCase {
    pub name: String,
    pub duration: LoadDuration,
    /// În lungul fibrelor piesei 1
    #[serde(default)]
    pub n: f64,
    /// Perpendicular pe fibrele piesei 1, în planul îmbinării
    #[serde(default)]
    pub v: f64,
    /// Momentul în centrul grupului
    #[serde(default)]
    pub m: f64,
    /// Forța axială totală în tije (întindere ≥ 0)
    #[serde(default)]
    pub f_ax: f64,
    /// Ipoteza vine din gruparea seismică (la îmbinările disipative se aplică βsd)
    #[serde(default)]
    pub seismic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    /// Forța laterală pe tija cea mai solicitată [kN] și unghiurile ei față de fibre [°]
    pub f_max: f64,
    pub alpha1: f64,
    pub alpha2: f64,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointReport {
    pub title: String,
    /// Numărul total de tije și planurile de forfecare pe tijă
    pub fasteners: usize,
    pub shear_planes: usize,
    /// Distanța la margine rezultată (grup centrat) [mm]
    pub a4: f64,
    /// Mărimi pentru raport: d, My,Rk, fh, Fax,Rk, Kser …
    pub values: Vec<Value>,
    /// Modurile de cedare la unghiul din ipoteza determinantă (pe un plan, kN)
    pub modes: Vec<Mode>,
    /// Fv,Rk pe tijă (toate planurile) la unghiul determinant [kN]
    pub f_v_rk: f64,
    /// Kser pe tijă și plan [N/mm] și rigiditatea întregii îmbinări [kN/mm]
    pub k_ser: f64,
    pub k_ser_joint: f64,
    /// Verificări care nu depind de ipoteză (grosimi, pătrunderi, NP 005)
    pub geometry: Vec<CheckResult>,
    pub cases: Vec<JointCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
}
