//! Datele rezemării căpriorului pe pană (chertare, șuruburi, plăci) și rezultatele verificării.

use crate::fastener::Fastener;
use serde::{Deserialize, Serialize};
use wc_common::{CheckResult, LoadDuration, ServiceClass};
use wc_materials::StrengthClass;

/// Unde stă căpriorul pe pană.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatPosition {
    /// Capătul de jos: căpriorul urcă de la pană
    Eave,
    /// Căpriorul trece peste pană
    Over,
    /// Capătul de sus, singur pe toată lățimea penei
    Top,
    /// Capătul de sus la coamă, cu perechea lui: fiecare pe jumătate din pană
    Ridge,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeatMember {
    pub material: StrengthClass,
    /// Lățimea și înălțimea [mm]
    pub b: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatSpec {
    pub position: SeatPosition,
    pub rafter: SeatMember,
    pub purlin: SeatMember,
    /// Panta căpriorului [°]
    pub slope_deg: f64,
    /// Adâncimea crestăturii, perpendicular pe căprior [mm]
    pub depth: f64,
    pub fastener: Fastener,
    /// Șuruburi pe un căprior, unul lângă altul pe lățimea lui, la distanța a2 [mm]
    pub count: usize,
    pub a2: f64,
    /// Înclinarea șurubului față de verticală [°]: 0 = vertical, panta = perpendicular pe căprior
    pub tilt_deg: f64,
    /// Unde intră șurubul în pană, față de axa ei, spre streașină [mm]
    pub screw_u: f64,
    /// Cât trece căpriorul de axa penei, pe orizontală, la capătul de jos sau de sus [mm]
    pub tail: f64,
    /// kc,90 al penei (EC5 6.1.5)
    #[serde(default = "wc_common::defaults::one")]
    pub k_c90: f64,
    pub service_class: ServiceClass,
    /// Plăcuțe-ancoră pană-căprior, una pe fiecare față a căpriorului: duc ridicarea din vânt
    #[serde(default)]
    pub anchor: Option<SeatAnchor>,
}

/// Două plăcuțe-ancoră identice, cu valorile din agrementul lor pentru direcția F1 (în lungul lor).
/// Agrementul nu dă capacitate pe orizontală, deci împingerea rămâne în șuruburi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatAnchor {
    pub model: String,
    /// Lungimea unei plăcuțe [mm]
    pub length: f64,
    /// Cuiele unei plăcuțe, pe ambele piese
    pub nails: usize,
    /// Capacitatea caracteristică a cuielor și a tablei, pentru amândouă plăcuțele, la ρk 350 [kN]
    pub f_nail_k: f64,
    pub f_steel_k: f64,
    #[serde(default)]
    pub eta: String,
}

/// Ultimul cui e la atât de capătul plăcuței [mm] (ETA-08/0186, anexa A)
pub(super) const ANCHOR_END: f64 = 20.0;

/// Forțele căpriorului pe pană și eforturile lui lângă reazem, la o ipoteză (sau pe o acțiune).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SeatForces {
    /// Apasă pe pană (+) [kN]
    #[serde(default)]
    pub fv: f64,
    /// Orizontal, spre streașină (+) [kN]
    #[serde(default)]
    pub fh: f64,
    /// În lungul penei [kN]
    #[serde(default)]
    pub fl: f64,
    /// F_h al căpriorului pereche de la coamă (+ spre streașina lui) [kN]
    #[serde(default)]
    pub fh_mate: f64,
    /// Căpriorul care trece peste pană: N (+ întindere), V de o parte și de alta, M pe reazem
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v1: f64,
    #[serde(default)]
    pub v2: f64,
    #[serde(default)]
    pub m: f64,
}

impl SeatForces {
    /// Toate forțele, la rând
    pub fn row(&self) -> [f64; 8] {
        [
            self.fv,
            self.fh,
            self.fl,
            self.fh_mate,
            self.n,
            self.v1,
            self.v2,
            self.m,
        ]
    }
    /// self + k·o
    pub fn plus(&self, o: &Self, k: f64) -> Self {
        Self {
            fv: self.fv + k * o.fv,
            fh: self.fh + k * o.fh,
            fl: self.fl + k * o.fl,
            fh_mate: self.fh_mate + k * o.fh_mate,
            n: self.n + k * o.n,
            v1: self.v1 + k * o.v1,
            v2: self.v2 + k * o.v2,
            m: self.m + k * o.m,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatCase {
    pub name: String,
    pub duration: LoadDuration,
    #[serde(flatten)]
    pub forces: SeatForces,
}

/// Geometria rezultată [mm].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeatGeometry {
    /// Lungimea de rezemare s, pe orizontală, și adâncimea crestăturii folosită
    pub seat: f64,
    pub depth: f64,
    /// Înălțimea rămasă a căpriorului în dreptul crestăturii
    pub h_ef: f64,
    /// Lungimea șurubului în căprior și în pană
    pub l_rafter: f64,
    pub l_purlin: f64,
    /// De la șurub (la mijlocul căpriorului) la capătul căpriorului, în lungul fibrelor
    pub a3: f64,
    /// De la mijlocul șurubului din pană la muchia ei dinspre streașină și la cea opusă
    pub edge_out: f64,
    pub edge_in: f64,
    /// Vârful șurubului: poziția față de axa penei și adâncimea sub fața ei de sus
    pub tip_u: f64,
    pub tip_z: f64,
    /// Cât stă axa căpriorului peste axa penei, perpendicular pe căprior
    pub rise: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatCaseResult {
    pub name: String,
    #[serde(flatten)]
    pub forces: SeatForces,
    /// Contactul pe pană, forța laterală și cea axială pe un șurub [kN]
    pub contact: f64,
    pub lateral: f64,
    pub axial: f64,
    pub checks: Vec<CheckResult>,
    /// Fără distanțele minime ale șuruburilor, aceleași în toate ipotezele
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatReport {
    pub geometry: SeatGeometry,
    pub layout: Vec<CheckResult>,
    pub cases: Vec<SeatCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    /// Rigiditatea la lunecare a tuturor șuruburilor, Kser (EC5 7.1) [kN/mm]
    pub k_ser: f64,
    pub notes: Vec<String>,
}
