//! Modelul de bare 3D (noduri, reazeme, bare, încărcări) și rezultatele calculului.

use serde::{Deserialize, Serialize};
use wc_common::geom::V3;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Node {
    pub fn v(&self) -> V3 {
        [self.x, self.y, self.z]
    }
}

/// Reazem: gradele de libertate blocate (axe globale).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Support {
    pub node: usize,
    #[serde(default)]
    pub ux: bool,
    #[serde(default)]
    pub uy: bool,
    #[serde(default)]
    pub uz: bool,
    #[serde(default)]
    pub rx: bool,
    #[serde(default)]
    pub ry: bool,
    #[serde(default)]
    pub rz: bool,
    /// Rigiditățile reazemului elastic pe gradele blocate: translații [kN/mm], rotiri [kNm/rad];
    /// `None` = rigid
    #[serde(default)]
    pub k: [Option<f64>; 6],
    /// Reazem care doar apasă: nu ține la smulgere (în calculul neliniar, reacțiunea verticală
    /// în jos îl scoate din lucru pe direcția Z)
    #[serde(default)]
    pub compression_only: bool,
}

impl Support {
    /// Reazem din rigidități elastice pe gradul `q`? (0 sau negativ = liber)
    pub(super) fn spring(&self, q: usize) -> Option<f64> {
        self.k[q].map(|k| if q < 3 { k.max(0.0) * 1e3 } else { k.max(0.0) })
    }
    pub fn dofs(&self) -> [bool; 6] {
        [self.ux, self.uy, self.uz, self.rx, self.ry, self.rz]
    }
    pub fn pinned(node: usize) -> Self {
        Self {
            node,
            ux: true,
            uy: true,
            uz: true,
            ..Default::default()
        }
    }
    pub fn fixed(node: usize) -> Self {
        Self {
            node,
            ux: true,
            uy: true,
            uz: true,
            rx: true,
            ry: true,
            rz: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub i: usize,
    pub j: usize,
    /// E [N/mm²]
    pub e: f64,
    /// G [N/mm²]
    pub g: f64,
    /// A [mm²]
    pub area: f64,
    /// Iy [mm⁴] (axa tare a secțiunii, încovoiere de-a lungul lui h = z local)
    pub iy: f64,
    /// Iz [mm⁴]
    pub iz: f64,
    /// It [mm⁴]
    pub it: f64,
    #[serde(default = "wc_common::defaults::kappa_rect")]
    pub kappa: f64,
    /// Rigiditatea la forfecare S în planul lui b (xy local) [kN], pe lângă G·κ·A: stâlpii din
    /// piese distanțate cu fururi (0 = infinită)
    #[serde(default)]
    pub shear_y: f64,
    #[serde(default)]
    pub hinge_i: bool,
    #[serde(default)]
    pub hinge_j: bool,
    /// Rotirea secțiunii în jurul axei barei [°]
    #[serde(default)]
    pub roll_deg: f64,
    /// Legăturile elastice ale capetelor (îmbinări semi-rigide), în axele locale ale barei
    #[serde(default)]
    pub end_i: EndSprings,
    #[serde(default)]
    pub end_j: EndSprings,
    /// Bară doar întinsă (tirant, contravântuire din oțel sau lemn subțire): în calculul neliniar
    /// (`solve_unilateral`) iese din lucru când ar fi comprimată
    #[serde(default)]
    pub tension_only: bool,
    /// Bară doar comprimată (șpraiț, contact): iese din lucru când ar fi întinsă
    #[serde(default)]
    pub compression_only: bool,
    /// Excentricitatea capetelor [m], în coordonate globale: axa barei pornește din
    /// nod + e, legată de nod printr-un braț rigid (de ex. căprior așezat pe pană)
    #[serde(default)]
    pub ecc_i: Option<V3>,
    #[serde(default)]
    pub ecc_j: Option<V3>,
}

/// Legătura elastică a unui capăt de bară, pe gradele de libertate locale: `None` = rigidă,
/// `Some(k)` = arc (0 = eliberată). Translații [kN/mm] (lunecarea îmbinării, de ex. n·Kser),
/// rotiri [kNm/rad].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct EndSprings {
    #[serde(default)]
    pub ux: Option<f64>,
    #[serde(default)]
    pub uy: Option<f64>,
    #[serde(default)]
    pub uz: Option<f64>,
    #[serde(default)]
    pub rx: Option<f64>,
    #[serde(default)]
    pub ry: Option<f64>,
    #[serde(default)]
    pub rz: Option<f64>,
}

impl EndSprings {
    /// (grad de libertate local 0…5, rigiditate în kN/m sau kNm/rad)
    fn list(&self) -> Vec<(usize, f64)> {
        [self.ux, self.uy, self.uz, self.rx, self.ry, self.rz]
            .iter()
            .enumerate()
            .filter_map(|(d, k)| k.map(|k| (d, if d < 3 { k.max(0.0) * 1e3 } else { k.max(0.0) })))
            .collect()
    }
}

/// Arcurile unui capăt: legăturile date, cu articulația (My, Mz eliberate) peste ele.
pub(super) fn end_springs(e: &EndSprings, hinge: bool, off: usize) -> Vec<(usize, f64)> {
    let mut v: Vec<(usize, f64)> = e
        .list()
        .into_iter()
        .filter(|(d, _)| !(hinge && (*d == 4 || *d == 5)))
        .collect();
    if hinge {
        v.extend([(4, 0.0), (5, 0.0)]);
    }
    v.into_iter().map(|(d, k)| (d + off, k)).collect()
}

/// Direcția unei încărcări pe bară.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dir {
    X,
    Y,
    Z,
    LocalX,
    LocalY,
    LocalZ,
}

/// Încărcare distribuită liniar variabilă pe bară, între `a` și `b` (m de la nodul i, pe bară).
/// `projected`: valoarea e dată pe proiecția barei pe planul perpendicular pe direcție (zăpada pe
/// orizontală); altfel pe lungimea barei.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BarLoad {
    pub bar: usize,
    pub q1: f64,
    pub q2: f64,
    #[serde(default)]
    pub a: f64,
    #[serde(default)]
    pub b: Option<f64>,
    pub dir: Dir,
    #[serde(default)]
    pub projected: bool,
}

/// Forță concentrată pe bară, la `at` m de nodul i.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BarPoint {
    pub bar: usize,
    pub f: f64,
    pub at: f64,
    pub dir: Dir,
}

/// Forțe [kN] și momente [kNm] în nod, axe globale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NodeLoad {
    pub node: usize,
    pub f: [f64; 6],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LoadCase {
    #[serde(default)]
    pub bar_loads: Vec<BarLoad>,
    #[serde(default)]
    pub bar_points: Vec<BarPoint>,
    #[serde(default)]
    pub node_loads: Vec<NodeLoad>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub nodes: Vec<Node>,
    pub bars: Vec<Bar>,
    pub supports: Vec<Support>,
    /// Numărul de elemente finite pe bară
    #[serde(default = "default_segments")]
    pub segments: usize,
    /// Plăcile care lucrează la forfecare în planul lor (OSB, placaj)
    #[serde(default)]
    pub panels: Vec<ShearPanel>,
}

pub(super) fn default_segments() -> usize {
    8
}

/// Eforturi și deplasări într-o stație a barei.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Station {
    /// Distanța de la nodul i [m]
    pub x: f64,
    pub n: f64,
    pub vy: f64,
    pub vz: f64,
    pub t: f64,
    pub my: f64,
    pub mz: f64,
    /// Deplasarea în axe globale [mm]
    pub u: V3,
    /// Săgeata față de coarda barei (deplasarea capetelor scăzută), pe y și z locale [mm]
    pub w: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarResult {
    pub length: f64,
    /// Stațiile vin în perechi la nodurile interne (sfârșit de segment, început de segment);
    /// sunt aceleași pentru toate cazurile de încărcare (suprapunere de efecte).
    pub stations: Vec<Station>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Reaction {
    pub node: usize,
    /// Fx, Fy, Fz [kN], Mx, My, Mz [kNm], axe globale (forța reazemului pe structură)
    pub f: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaseResult {
    pub bars: Vec<BarResult>,
    pub reactions: Vec<Reaction>,
    /// Deplasările nodurilor modelului: ux, uy, uz [mm], rx, ry, rz [rad]
    pub displacements: Vec<[f64; 6]>,
    /// Fluxul de forfecare din fiecare placă [kN/m]
    #[serde(default)]
    pub panels: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FrameError {
    BadNode {
        bar: usize,
    },
    ZeroLength {
        bar: usize,
    },
    BadLoad {
        bar: usize,
    },
    BadSupport {
        node: usize,
    },
    /// Mecanism: nodul modelului (sau bara și distanța, pentru un nod intern) și direcția
    Mechanism {
        node: Option<usize>,
        bar: Option<usize>,
        at: f64,
        dof: usize,
    },
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const D: [&str; 6] = ["X", "Y", "Z", "rotire X", "rotire Y", "rotire Z"];
        match self {
            FrameError::BadNode { bar } => write!(f, "bara {} leagă un nod inexistent", bar + 1),
            FrameError::ZeroLength { bar } => write!(f, "bara {} are lungime nulă", bar + 1),
            FrameError::BadLoad { bar } => write!(f, "o încărcare e pe bara {}, care nu există sau e în afara ei", bar + 1),
            FrameError::BadSupport { node } => write!(f, "reazem pe nodul {}, care nu există", node + 1),
            FrameError::Mechanism { node: Some(n), dof, .. } => write!(
                f,
                "structura e mecanism: nodul {} se poate deplasa liber pe {} (lipsesc contravântuiri, reazeme sau sunt prea multe articulații)",
                n + 1,
                D[*dof]
            ),
            FrameError::Mechanism { bar, at, dof, .. } => write!(
                f,
                "structura e mecanism: bara {} (la {:.2} m) se poate deplasa liber pe {}",
                bar.map(|b| b + 1).unwrap_or(0),
                at,
                D[*dof]
            ),
        }
    }
}

impl std::error::Error for FrameError {}
