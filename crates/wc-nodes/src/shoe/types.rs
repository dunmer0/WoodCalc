//! Datele de intrare și rezultatele calculului unui papuc metalic.

use crate::anchors::ConcreteBlock;
use crate::geometry::P2;
use crate::node::{FastenerGroup, NodeReport};
use crate::steel::{anchor_rd, AnchorDesign, AnchorRd};
use serde::{Deserialize, Serialize};
use wc_common::{CheckResult, LoadDuration, ServiceClass};
use wc_materials::StrengthClass;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeMember {
    pub material: StrengthClass,
    /// Lățimea (între plăcile laterale) și înălțimea secțiunii [mm]
    pub b: f64,
    pub h: f64,
    /// Înclinarea axei față de normala pe placa de bază [°]
    #[serde(default)]
    pub angle_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SidePlates {
    pub t: f64,
    /// Înălțimea plăcii, perpendicular pe axa piesei [mm]
    pub height: f64,
    /// Lungimea în lungul piesei, de la placa de bază [mm]
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BasePlate {
    pub t: f64,
    /// Dimensiunea pe x (în planul plăcilor laterale) și pe y [mm]
    pub length: f64,
    pub width: f64,
    /// Deplasarea centrului plăcii pe x față de origine [mm]
    #[serde(default)]
    pub offset_x: f64,
}

/// Rigidizări triunghiulare pe fața exterioară a plăcilor laterale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gussets {
    /// Pe fiecare placă laterală
    pub count: usize,
    pub t: f64,
    /// Lățimea (pe y, pe placa de bază) și înălțimea (pe z) [mm]
    pub width: f64,
    pub height: f64,
}

/// Ancore în beton, cu rezistențele de calcul din ETA (pe ancoră).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchors {
    /// Denumirea (ex. „fischer FAZ II M20”)
    #[serde(default)]
    pub label: String,
    pub d: f64,
    /// Pozițiile pe placa de bază (x, y) [mm]
    pub positions: Vec<P2>,
    /// NRd și VRd pe ancoră [kN]
    pub n_rd: f64,
    pub v_rd: f64,
    /// Rezistența caracteristică a betonului fck [N/mm²]
    pub f_ck: f64,
    /// Dacă e dat, NRd / VRd se calculează (SR EN 1992-4, ancoră singură) în loc de n_rd / v_rd
    #[serde(default)]
    pub design: Option<AnchorDesign>,
    /// Blocul de beton: grosimea și marginile (pentru calculul pe grup din SR EN 1992-4)
    #[serde(default)]
    pub concrete: ConcreteBlock,
}

impl Anchors {
    /// NRd, VRd ale unei ancore singure (calculate din `design` sau date) [kN].
    pub fn rd(&self) -> (f64, f64, Option<AnchorRd>) {
        match &self.design {
            Some(d) => {
                let r = anchor_rd(self.d, d, self.f_ck);
                (r.n_rd, r.v_rd, Some(r))
            }
            None => (self.n_rd, self.v_rd, None),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeSpec {
    pub member: ShoeMember,
    pub service_class: ServiceClass,
    pub side: SidePlates,
    pub base: BasePlate,
    #[serde(default)]
    pub gussets: Option<Gussets>,
    #[serde(default = "crate::defaults::fy")]
    pub f_y: f64,
    #[serde(default = "crate::defaults::fu")]
    pub f_u: f64,
    /// Grosimea sudurii de colț a plăcilor laterale pe placa de bază [mm]
    pub weld_a: f64,
    /// Grupurile de tije prin plăcile laterale; `a3` = de la capătul piesei, `plate_position`
    /// = outer_both (tije prin tot) sau both_faces_single (holzșuruburi din fiecare față)
    pub groups: Vec<FastenerGroup>,
    #[serde(default)]
    pub anchors: Option<Anchors>,
    #[serde(default = "wc_common::defaults::yes")]
    pub plastic: bool,
    #[serde(default = "crate::defaults::slip")]
    pub slip_limit: f64,
}

/// Eforturile din piesă la placa de bază (kN, kNm): N > 0 întindere, V în planul plăcilor
/// laterale (perpendicular pe axă), M în același plan, V_lat transversal (pe y).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ShoeForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v: f64,
    #[serde(default)]
    pub m: f64,
    #[serde(default)]
    pub v_lat: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeCase {
    pub name: String,
    pub duration: LoadDuration,
    pub forces: ShoeForces,
}

/// O placă, pentru desen și extras: conturul 3D (fața din mijloc) și grosimea.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plate3 {
    pub name: String,
    pub kind: String,
    pub outline: Vec<[f64; 3]>,
    /// Normala feței (versor) și grosimea [mm]
    pub normal: [f64; 3],
    pub t: f64,
    /// Lățimea × lungimea dreptunghiului circumscris, pentru extras [mm]
    pub width: f64,
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hole3 {
    pub p: [f64; 3],
    /// Direcția tijei (versor) și lungimea desenată [mm]
    pub dir: [f64; 3],
    pub length: f64,
    pub d: f64,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlateItem {
    pub label: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    /// Forța pe contact (compresiune pe placa de bază) și pe tije [kN]
    pub contact: f64,
    pub groups: Vec<(String, Vec<CheckResult>)>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeReport {
    pub plates: Vec<Plate3>,
    pub holes: Vec<Hole3>,
    /// Piesa de lemn (colțurile cutiei, pentru desen)
    pub member: Vec<[f64; 3]>,
    pub items: Vec<PlateItem>,
    /// Tijele din lemn: nodul plan (piesa + plăcile laterale fixe)
    pub node: NodeReport,
    pub cases: Vec<ShoeCaseResult>,
    pub geometry: Vec<CheckResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
}
