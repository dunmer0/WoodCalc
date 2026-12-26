//! Modelul de cadru plan (noduri, reazeme, bare, încărcări) și rezultatele calculului.

use serde::{Deserialize, Serialize};
use wc_common::units::{
    m, serde_kn, serde_kn_per_m, serde_knm, serde_m, serde_mm, serde_mm2, serde_mm4, serde_n_mm2,
    serde_opt_m, Area, Force, Length, LineLoad, Moment, Pressure, SecondMoment,
};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Node {
    #[serde(with = "serde_m")]
    pub x: Length,
    #[serde(with = "serde_m")]
    pub z: Length,
}

impl Node {
    pub fn new(x: Length, z: Length) -> Self {
        Self { x, z }
    }
}

/// Reazem: gradele de libertate blocate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Support {
    pub node: usize,
    pub ux: bool,
    pub uz: bool,
    pub ry: bool,
}

impl Support {
    pub fn pinned(node: usize) -> Self {
        Self {
            node,
            ux: true,
            uz: true,
            ry: false,
        }
    }
    pub fn roller(node: usize) -> Self {
        Self {
            node,
            ux: false,
            uz: true,
            ry: false,
        }
    }
    pub fn fixed(node: usize) -> Self {
        Self {
            node,
            ux: true,
            uz: true,
            ry: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub i: usize,
    pub j: usize,
    #[serde(with = "serde_n_mm2")]
    pub e: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub g: Pressure,
    #[serde(with = "serde_mm2")]
    pub area: Area,
    #[serde(with = "serde_mm4")]
    pub inertia: SecondMoment,
    /// Factorul de formă pentru forfecare (5/6 pentru dreptunghi). 0 = fără deformație din forfecare.
    #[serde(default = "wc_common::defaults::kappa_rect")]
    pub shear_factor: f64,
    #[serde(default)]
    pub hinge_i: bool,
    #[serde(default)]
    pub hinge_j: bool,
    /// Articulații interioare (de tip Gerber): distanțele de la nodul i, în lungul barei [m]
    #[serde(default)]
    pub hinges: Vec<f64>,
}

/// Direcția unei încărcări pe bară.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadDirection {
    /// Verticală în jos, dată pe proiecția orizontală (zăpadă)
    GravityProjected,
    /// Verticală în jos, dată pe lungimea barei (greutate proprie, învelitoare)
    GravityLength,
    /// Perpendiculară pe bară, pozitiv spre −z local (presiune de vânt pe o bară cu z local în sus)
    Perpendicular,
    /// Orizontală, pozitiv spre +x global (forțe de legătură, împingeri)
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MemberLoad {
    /// Încărcare distribuită liniar variabilă între `a` și `b` (distanțe de la nodul i, pe bară).
    /// `b = None` înseamnă până la capătul barei.
    Distributed {
        #[serde(with = "serde_kn_per_m")]
        q_start: LineLoad,
        #[serde(with = "serde_kn_per_m")]
        q_end: LineLoad,
        #[serde(with = "serde_m", default = "wc_common::defaults::zero_length")]
        a: Length,
        #[serde(with = "serde_opt_m", default)]
        b: Option<Length>,
        direction: LoadDirection,
    },
    /// Forță concentrată la distanța `at` de nodul i (pe bară).
    Point {
        #[serde(with = "serde_kn")]
        force: Force,
        #[serde(with = "serde_m")]
        at: Length,
        direction: LoadDirection,
    },
}

impl MemberLoad {
    pub fn uniform(q: LineLoad, direction: LoadDirection) -> Self {
        MemberLoad::Distributed {
            q_start: q,
            q_end: q,
            a: m(0.0),
            b: None,
            direction,
        }
    }
}

/// Forțe aplicate direct în noduri (axe globale; fz pozitiv în sus).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NodalLoad {
    pub node: usize,
    #[serde(with = "serde_kn")]
    pub fx: Force,
    #[serde(with = "serde_kn")]
    pub fz: Force,
    #[serde(with = "serde_knm")]
    pub my: Moment,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LoadCase {
    #[serde(default)]
    pub member_loads: Vec<(usize, MemberLoad)>,
    #[serde(default)]
    pub nodal_loads: Vec<NodalLoad>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub nodes: Vec<Node>,
    pub members: Vec<Member>,
    pub supports: Vec<Support>,
    /// Numărul minim de segmente în care se împarte fiecare bară
    #[serde(default = "default_segments")]
    pub segments: usize,
}

pub(super) fn default_segments() -> usize {
    20
}

/// Eforturi și deplasări într-o stație de pe bară.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Station {
    /// Distanța de la nodul i, pe bară
    #[serde(with = "serde_m")]
    pub x: Length,
    #[serde(with = "serde_kn")]
    pub n: Force,
    #[serde(with = "serde_kn")]
    pub v: Force,
    #[serde(with = "serde_knm")]
    pub m: Moment,
    /// Deplasarea transversală (z local), pozitiv în sus
    #[serde(with = "serde_mm")]
    pub w: Length,
    /// Deplasarea axială (x local)
    #[serde(with = "serde_mm")]
    pub u: Length,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// Stațiile vin în perechi la fiecare nod intern (sfârșitul unui segment și începutul
/// următorului), deci un salt de forță tăietoare apare ca două stații cu același `x`.
/// Pentru aceeași bară și aceleași puncte de divizare, stațiile sunt identice între
/// cazurile de încărcare, ceea ce permite suprapunerea efectelor.
pub struct MemberResult {
    #[serde(with = "serde_m")]
    pub length: Length,
    pub stations: Vec<Station>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reaction {
    pub node: usize,
    #[serde(with = "serde_kn")]
    pub fx: Force,
    #[serde(with = "serde_kn")]
    pub fz: Force,
    #[serde(with = "serde_knm")]
    pub my: Moment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameResult {
    pub members: Vec<MemberResult>,
    pub reactions: Vec<Reaction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum StaticsError {
    BadNode { member: usize },
    ZeroLength { member: usize },
    BadMember { load: usize },
    LoadOutsideMember { member: usize },
    HingeOutsideMember { member: usize },
    Unstable,
}

impl std::fmt::Display for StaticsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StaticsError::BadNode { member } => {
                write!(f, "bara {member} se referă la un nod inexistent")
            }
            StaticsError::ZeroLength { member } => write!(f, "bara {member} are lungime nulă"),
            StaticsError::BadMember { load } => {
                write!(f, "încărcarea {load} se referă la o bară inexistentă")
            }
            StaticsError::HingeOutsideMember { member } => {
                write!(
                    f,
                    "articulația de pe bara {member} trebuie să fie în interiorul barei"
                )
            }
            StaticsError::LoadOutsideMember { member } => {
                write!(f, "o încărcare de pe bara {member} iese în afara barei")
            }
            StaticsError::Unstable => write!(
                f,
                "structura este instabilă (mecanism) – verifică reazemele și articulațiile"
            ),
        }
    }
}

impl std::error::Error for StaticsError {}
