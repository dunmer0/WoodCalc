//! Cadre spațiale din bare (element finit de bară Timoshenko, 6 grade de libertate pe nod).
//!
//! Unități la graniță (JSON): coordonate și distanțe în m; E, G în N/mm²; A în mm²; I în mm⁴;
//! forțe în kN, momente în kNm, încărcări liniare în kN/m; deplasări în mm, rotiri în rad.
//!
//! Axe locale ale unei bare: x de la nodul i la nodul j; z local = proiecția verticalei globale
//! (Z) pe planul perpendicular pe bară, adică „în sus” (pe direcția lui h a secțiunii); y = z × x.
//! La barele verticale z local = X global. `roll_deg` rotește y, z în jurul lui x.
//!
//! Eforturi în secțiune (pe fața pozitivă): N > 0 întindere; My > 0 întinde fibra de la −z
//! (de jos), Mz > 0 întinde fibra de la −y; Vy, Vz pe direcțiile y, z locale; T = torsiune.
//!
//! Fiecare bară se împarte în `segments` elemente finite (plus noduri la forțele concentrate);
//! articulațiile de la capete eliberează My și Mz (torsiunea se transmite, ca bara să nu se poată
//! roti liber în jurul axei ei). Rotirile nodurilor pe care nu le leagă nicio bară (toate articulate)
//! primesc un resort decuplat; orice alt pivot nul înseamnă mecanism.

// cod de matrice: indicii expliciți sunt mai clari decât iteratorii
#![allow(clippy::needless_range_loop)]

pub mod element;
pub mod second_order;
pub mod skyline;

use serde::{Deserialize, Serialize};
use wc_common::geom::{cross3, dot3, norm3, scale3, sub3, unit3, V3};

use element::{Props, M12, V12};
use skyline::{PivotAction, Skyline};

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
    fn spring(&self, q: usize) -> Option<f64> {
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
fn end_springs(e: &EndSprings, hinge: bool, off: usize) -> Vec<(usize, f64)> {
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

/// Placă legată de structură în nodurile conturului, cu rigiditate doar la forfecare în planul ei
/// (câmp de forfecare: compresiunile și întinderile rămân în barele de pe margini). Lunecarea
/// unghiulară γ e a deplasării liniare celei mai apropiate de deplasările nodurilor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShearPanel {
    /// Nodurile conturului, în ordine
    pub nodes: Vec<usize>,
    /// Axele plăcii, unitare și perpendiculare
    pub u: V3,
    pub v: V3,
    /// Aria [m²]
    pub area: f64,
    /// Rigiditatea la forfecare G·t, cu lunecarea prinderilor [kN/m]
    pub gt: f64,
}

/// Placa pregătită pentru asamblare: nodurile cu bare și coeficienții lui γ [1/m] pe axele globale.
struct PanelB {
    nodes: Vec<(usize, V3)>,
}

fn panel_b(m: &Model, p: &ShearPanel, active: &dyn Fn(usize) -> bool) -> PanelB {
    let mut nodes: Vec<usize> = p.nodes.iter().copied().filter(|&n| active(n)).collect();
    nodes.sort_unstable();
    nodes.dedup();
    let n = nodes.len() as f64;
    let xy: Vec<[f64; 2]> = nodes
        .iter()
        .map(|&k| [dot3(m.nodes[k].v(), p.u), dot3(m.nodes[k].v(), p.v)])
        .collect();
    let c = xy
        .iter()
        .fold([0.0; 2], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n]);
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for q in &xy {
        let (x, y) = (q[0] - c[0], q[1] - c[1]);
        sxx += x * x;
        sxy += x * y;
        syy += y * y;
    }
    let det = sxx * syy - sxy * sxy;
    if nodes.len() < 3 || det < 1e-9 {
        return PanelB { nodes: Vec::new() };
    }
    PanelB {
        nodes: nodes
            .iter()
            .zip(&xy)
            .map(|(&k, q)| {
                let (x, y) = (q[0] - c[0], q[1] - c[1]);
                // γ = ∂u/∂y + ∂v/∂x
                let bu = (sxx * y - sxy * x) / det;
                let bv = (syy * x - sxy * y) / det;
                (k, std::array::from_fn(|i| bu * p.u[i] + bv * p.v[i]))
            })
            .collect(),
    }
}

impl PanelB {
    /// Ecuațiile plăcii și coeficienții lui γ pe ele
    fn eqs(&self, eq: &[[Option<usize>; 6]]) -> Vec<(usize, f64)> {
        self.nodes
            .iter()
            .flat_map(|(n, g)| (0..3).filter_map(|q| eq[*n][q].map(|e| (e, g[q]))))
            .collect()
    }

    fn assemble(&self, p: &ShearPanel, eq: &[[Option<usize>; 6]], k: &mut Skyline) {
        let list = self.eqs(eq);
        for &(ea, ga) in &list {
            for &(eb, gb) in &list {
                if eb <= ea {
                    k.add(ea, eb, p.gt * p.area * ga * gb);
                }
            }
        }
    }

    /// Fluxul de forfecare; adaugă forțele plăcii la echilibrul nodurilor și corectează barele de
    /// pe margini.
    fn recover(
        &self,
        m: &Model,
        p: &ShearPanel,
        disp: &dyn Fn(usize) -> [f64; 6],
        reac: &mut [[f64; 6]],
        bars: &mut [BarResult],
    ) -> f64 {
        let gamma: f64 = self
            .nodes
            .iter()
            .map(|(n, g)| {
                let d = disp(*n);
                dot3([d[0], d[1], d[2]], *g)
            })
            .sum();
        let flow = p.gt * gamma;
        let force: Vec<(usize, V3)> = self
            .nodes
            .iter()
            .map(|(n, g)| (*n, scale3(*g, -flow * p.area)))
            .collect();
        for (n, f) in &force {
            for q in 0..3 {
                reac[*n][q] -= f[q];
            }
        }
        edge_axial(m, p, &force, bars);
        flow
    }
}

/// Barele de pe marginile unei plăci primesc forfecarea distribuit, nu doar în noduri: corectează
/// efortul axial pe lungimea marginii (în medie zero, la capete ±v·L/2). `force` = forța plăcii
/// asupra fiecărui nod al ei.
fn edge_axial(m: &Model, p: &ShearPanel, force: &[(usize, V3)], bars: &mut [BarResult]) {
    for q in 0..p.nodes.len() {
        let (a, b) = (
            m.nodes[p.nodes[q]].v(),
            m.nodes[p.nodes[(q + 1) % p.nodes.len()]].v(),
        );
        let l = norm3(sub3(b, a));
        if l < 1e-6 {
            continue;
        }
        let e = scale3(sub3(b, a), 1.0 / l);
        let on = |x: V3| {
            let d = sub3(x, a);
            let t = dot3(d, e);
            (norm3(sub3(d, scale3(e, t))) < 0.02 && t > -0.02 && t < l + 0.02).then_some(t)
        };
        let f: Vec<(f64, f64)> = force
            .iter()
            .filter_map(|(n, f)| on(m.nodes[*n].v()).map(|t| (t, dot3(*f, e))))
            .collect();
        let total: f64 = f.iter().map(|x| x.1).sum();
        for (k, bar) in m.bars.iter().enumerate() {
            let (Some(ti), Some(tj)) = (on(m.nodes[bar.i].v()), on(m.nodes[bar.j].v())) else {
                continue;
            };
            let mid = (ti + tj) / 2.0;
            let before: f64 = f.iter().filter(|x| x.0 < mid).map(|x| x.1).sum();
            let len = bars[k].length.max(1e-9);
            for s in bars[k].stations.iter_mut() {
                let t = ti + (tj - ti) * s.x / len;
                s.n += before - total * t / l;
            }
        }
    }
}

fn default_segments() -> usize {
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

/// Axele locale ale barei (rândurile: x, y, z locale în coordonate globale).
pub fn bar_axes(model: &Model, b: usize) -> Option<[[f64; 3]; 3]> {
    let bar = &model.bars[b];
    model.nodes.get(bar.i)?;
    model.nodes.get(bar.j)?;
    let (pi, pj) = bar_ends(model, b);
    Some(axes(pi, pj, bar.roll_deg))
}

/// Capetele axei barei (nodurile + excentricitățile)
pub fn bar_ends(model: &Model, b: usize) -> (V3, V3) {
    let bar = &model.bars[b];
    let add = |p: V3, e: Option<V3>| e.map_or(p, |e| [p[0] + e[0], p[1] + e[1], p[2] + e[2]]);
    (
        add(model.nodes[bar.i].v(), bar.ecc_i),
        add(model.nodes[bar.j].v(), bar.ecc_j),
    )
}

/// Brațul rigid nod → capăt: u_capăt = u_nod + θ_nod × e, θ_capăt = θ_nod.
/// Matricea 12×12 care duce deplasările nodurilor în deplasările capetelor segmentului.
fn arm_matrix(ea: Option<V3>, eb: Option<V3>) -> Option<M12> {
    if ea.is_none() && eb.is_none() {
        return None;
    }
    let mut t = [[0.0; 12]; 12];
    for (k, row) in t.iter_mut().enumerate() {
        row[k] = 1.0;
    }
    for (off, e) in [(0, ea), (6, eb)] {
        let Some(e) = e else { continue };
        // θ × e = A·θ
        let a = [[0.0, e[2], -e[1]], [-e[2], 0.0, e[0]], [e[1], -e[0], 0.0]];
        for r in 0..3 {
            for c in 0..3 {
                t[off + r][off + 3 + c] = a[r][c];
            }
        }
    }
    Some(t)
}
fn mat_t_k_t(t: &M12, k: &M12) -> M12 {
    let mut kt = [[0.0; 12]; 12];
    for r in 0..12 {
        for c in 0..12 {
            kt[r][c] = (0..12).map(|q| k[r][q] * t[q][c]).sum();
        }
    }
    let mut o = [[0.0; 12]; 12];
    for r in 0..12 {
        for c in 0..12 {
            o[r][c] = (0..12).map(|q| t[q][r] * kt[q][c]).sum();
        }
    }
    o
}
fn mul_t(t: &M12, v: &V12) -> V12 {
    std::array::from_fn(|r| (0..12).map(|q| t[r][q] * v[q]).sum())
}
fn mul_tt(t: &M12, v: &V12) -> V12 {
    std::array::from_fn(|r| (0..12).map(|q| t[q][r] * v[q]).sum())
}

pub fn axes(pi: V3, pj: V3, roll_deg: f64) -> [[f64; 3]; 3] {
    let ex = unit3(sub3(pj, pi), [1.0, 0.0, 0.0]);
    let up = [0.0, 0.0, 1.0];
    let ez0 = if dot3(ex, up).abs() > 0.999 {
        // bară verticală: z local = X global (proiectat)
        let r = [1.0, 0.0, 0.0];
        unit3(sub3(r, scale3(ex, dot3(r, ex))), [0.0, 1.0, 0.0])
    } else {
        unit3(sub3(up, scale3(ex, dot3(up, ex))), [0.0, 0.0, 1.0])
    };
    let ey0 = cross3(ez0, ex);
    let (s, c) = roll_deg.to_radians().sin_cos();
    let ey = [
        c * ey0[0] + s * ez0[0],
        c * ey0[1] + s * ez0[1],
        c * ey0[2] + s * ez0[2],
    ];
    let ez = [
        -s * ey0[0] + c * ez0[0],
        -s * ey0[1] + c * ez0[1],
        -s * ey0[2] + c * ez0[2],
    ];
    [ex, ey, ez]
}

pub fn bar_length(model: &Model, b: usize) -> f64 {
    let (pi, pj) = bar_ends(model, b);
    norm3(sub3(pj, pi))
}

fn props(b: &Bar) -> Props {
    Props {
        e: b.e * 1e3,
        g: b.g * 1e3,
        a: b.area * 1e-6,
        iy: b.iy * 1e-12,
        iz: b.iz * 1e-12,
        it: b.it * 1e-12,
        kappa: b.kappa,
        shear_y: b.shear_y,
    }
}

/// Vectorul local al unei încărcări unitare pe direcția `d` (cu factorul de proiecție).
fn load_vector(r: &[[f64; 3]; 3], d: Dir, projected: bool) -> [f64; 3] {
    let g = match d {
        Dir::X => [1.0, 0.0, 0.0],
        Dir::Y => [0.0, 1.0, 0.0],
        Dir::Z => [0.0, 0.0, 1.0],
        Dir::LocalX => return [1.0, 0.0, 0.0],
        Dir::LocalY => return [0.0, 1.0, 0.0],
        Dir::LocalZ => return [0.0, 0.0, 1.0],
    };
    let k = if projected {
        (1.0 - dot3(r[0], g).powi(2)).max(0.0).sqrt()
    } else {
        1.0
    };
    [dot3(r[0], g) * k, dot3(r[1], g) * k, dot3(r[2], g) * k]
}

struct Segment {
    bar: usize,
    na: usize,
    nb: usize,
    x0: f64,
    x1: f64,
    /// Arcurile capetelor segmentului (grad de libertate 0…11, rigiditate; 0 = eliberat)
    springs: Vec<(usize, f64)>,
    /// Brațele rigide ale capetelor (bară excentrică): deplasări noduri → capete
    arm: Option<M12>,
}

/// Rezolvă modelul pentru toate cazurile de încărcare (o singură factorizare), liniar: barele
/// doar întinse lucrează și la compresiune.
pub fn solve(model: &Model, cases: &[LoadCase]) -> Result<Vec<CaseResult>, FrameError> {
    solve_inner(model, cases, cases, &[], &[])
}

/// Rezultatul unui caz cu bare doar întinse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NonlinearResult {
    pub result: CaseResult,
    /// Barele doar întinse ieșite din lucru (ar fi comprimate)
    pub slack: Vec<usize>,
    /// Reazemele (indici în `Model::supports`) care se ridică: nu mai transmit forța verticală
    pub lifted: Vec<usize>,
    pub iterations: usize,
    pub converged: bool,
}

/// Fiecare caz separat, cu barele care lucrează într-un singur sens (doar întinse / doar
/// comprimate) scoase din lucru când ar fi solicitate invers (iterații pe setul activ). Cu
/// `lift`, și reazemele care doar apasă se desprind când ar trage. Discretizarea e aceeași pentru
/// toate cazurile din `mesh_cases` (stațiile barelor se pot combina între cazuri).
pub fn solve_unilateral(
    model: &Model,
    cases: &[LoadCase],
    mesh_cases: &[LoadCase],
    lift: bool,
) -> Result<Vec<NonlinearResult>, FrameError> {
    let nb = model.bars.len();
    let ns = model.supports.len();
    let axes: Vec<[[f64; 3]; 3]> = (0..nb)
        .map(|b| bar_axes(model, b).unwrap_or([[1.0, 0.0, 0.0]; 3]))
        .collect();
    // legăturile unilaterale: barele 0…nb, apoi reazemele; semnul forței admise
    let sign: Vec<Option<f64>> = model
        .bars
        .iter()
        .map(|b| match (b.tension_only, b.compression_only) {
            (true, false) => Some(1.0),
            (false, true) => Some(-1.0),
            _ => None,
        })
        .chain(
            model
                .supports
                .iter()
                .map(|s| (lift && s.compression_only && s.uz).then_some(1.0)),
        )
        .collect();
    let mut out = Vec::with_capacity(cases.len());
    for c in cases {
        let mut inactive = vec![false; nb + ns];
        let mut it = 0;
        let mut converged = false;
        // (starea, legătura) încercate la reactivare: una care s-a reactivat și apoi a ieșit
        // iar din lucru în aceeași stare nu se mai reactivează (altfel setul oscilează)
        let mut tried: std::collections::HashSet<(Vec<bool>, usize)> = Default::default();
        let mut last_react: Option<(Vec<bool>, usize)> = None;
        let mut res = loop {
            it += 1;
            let r = solve_inner(
                model,
                std::slice::from_ref(c),
                mesh_cases,
                &inactive[..nb],
                &inactive[nb..],
            )?
            .remove(0);
            // 1. legăturile active solicitate invers ies din lucru (toate odată)
            let wrong: Vec<usize> = (0..nb + ns)
                .filter(|&e| !inactive[e])
                .filter(|&e| {
                    let Some(sg) = sign[e] else { return false };
                    let f = if e < nb {
                        let st = &r.bars[e].stations;
                        st.iter().map(|s| s.n).sum::<f64>() / (st.len().max(1) as f64)
                    } else {
                        r.reactions[e - nb].f[2]
                    };
                    sg * f < -1e-6
                })
                .collect();
            if !wrong.is_empty() {
                if let Some((state, e)) = last_react.take() {
                    if wrong.contains(&e) {
                        tried.insert((state, e));
                    }
                }
                for e in wrong {
                    inactive[e] = true;
                }
            } else {
                // 2. cea mai deformată legătură ieșită din lucru revine (una pe iterație)
                let mut best: Option<(usize, f64)> = None;
                for e in (0..nb + ns).filter(|&e| inactive[e]) {
                    let sg = sign[e].unwrap_or(1.0);
                    let strain = if e < nb {
                        let bar = &model.bars[e];
                        let (di, dj) = (r.displacements[bar.i], r.displacements[bar.j]);
                        let el: f64 = (0..3).map(|q| (dj[q] - di[q]) * axes[e][0][q]).sum();
                        sg * el / (bar_length(model, e) * 1e3)
                    } else {
                        // nodul coboară la loc pe reazem (față de 1 m)
                        -r.displacements[model.supports[e - nb].node][2] * 1e-3
                    };
                    // prag: deformația specifică 10⁻⁶ (sub ea e zgomot numeric)
                    if strain > 1e-6
                        && !tried.contains(&(inactive.clone(), e))
                        && best.is_none_or(|x| strain > x.1)
                    {
                        best = Some((e, strain));
                    }
                }
                match best {
                    Some((e, _)) => {
                        last_react = Some((inactive.clone(), e));
                        inactive[e] = false;
                    }
                    None => {
                        converged = true;
                        break r;
                    }
                }
            }
            if it >= 60 {
                break r;
            }
        };
        let lifted: Vec<usize> = (0..ns).filter(|&s| inactive[nb + s]).collect();
        for &s in &lifted {
            // forța din arcul foarte moale (LIFT_K) rămâne doar ca să închidă echilibrul numeric
            res.reactions[s].f[2] = 0.0;
        }
        out.push(NonlinearResult {
            result: res,
            slack: (0..nb).filter(|&b| inactive[b]).collect(),
            lifted,
            iterations: it,
            converged,
        });
    }
    Ok(out)
}

/// Arcul axial al unei bare ieșite din lucru: 10⁻⁶·EA/L
fn soft_axial(bar: &Bar, l: f64) -> f64 {
    let p = props(bar);
    1e-6 * p.e * p.a / l
}

/// Arcul vertical al unui reazem desprins [kN/m]: mic față de structură, dar destul ca modelul să
/// nu devină mecanism când se ridică tot.
const LIFT_K: f64 = 1e-2;

/// Modelul verificat și împărțit în elemente finite.
struct Mesh {
    axes_v: Vec<[[f64; 3]; 3]>,
    lengths: Vec<f64>,
    segments: Vec<Segment>,
    bar_segs: Vec<std::ops::Range<usize>>,
    mesh_pos: Vec<V3>,
    /// pentru nodurile interne: (bara, x)
    mesh_origin: Vec<(usize, f64)>,
}

fn mesh(
    model: &Model,
    cases: &[LoadCase],
    mesh_cases: &[LoadCase],
    inactive: &[bool],
) -> Result<Mesh, FrameError> {
    let nn = model.nodes.len();
    for s in &model.supports {
        if s.node >= nn {
            return Err(FrameError::BadSupport { node: s.node });
        }
    }
    let mut axes_v = Vec::with_capacity(model.bars.len());
    let mut lengths = Vec::with_capacity(model.bars.len());
    for (b, bar) in model.bars.iter().enumerate() {
        if bar.i >= nn || bar.j >= nn || bar.i == bar.j {
            return Err(FrameError::BadNode { bar: b });
        }
        let l = bar_length(model, b);
        if l < 1e-6 {
            return Err(FrameError::ZeroLength { bar: b });
        }
        lengths.push(l);
        axes_v.push(bar_axes(model, b).unwrap());
    }
    for c in cases {
        for bl in &c.bar_loads {
            if bl.bar >= model.bars.len() {
                return Err(FrameError::BadLoad { bar: bl.bar });
            }
        }
        for bp in &c.bar_points {
            if bp.bar >= model.bars.len() || bp.at < -1e-9 || bp.at > lengths[bp.bar] + 1e-9 {
                return Err(FrameError::BadLoad { bar: bp.bar });
            }
        }
        for nl in &c.node_loads {
            if nl.node >= nn {
                return Err(FrameError::BadSupport { node: nl.node });
            }
        }
    }

    // ---- discretizarea ----
    let nseg = model.segments.max(1);
    let mut mesh_pos: Vec<V3> = model.nodes.iter().map(|n| n.v()).collect();
    let mut mesh_origin: Vec<(usize, f64)> = Vec::new(); // pentru nodurile interne: (bară, x)
    let mut segments: Vec<Segment> = Vec::new();
    let mut bar_segs: Vec<std::ops::Range<usize>> = Vec::new();
    for (b, bar) in model.bars.iter().enumerate() {
        let l = lengths[b];
        let mut xs: Vec<f64> = (0..=nseg).map(|k| l * k as f64 / nseg as f64).collect();
        for c in mesh_cases.iter().chain(cases) {
            for p in c.bar_points.iter().filter(|p| p.bar == b) {
                xs.push(p.at.clamp(0.0, l));
            }
        }
        xs.sort_by(|a, c| a.partial_cmp(c).unwrap());
        let tol = (l * 1e-4).max(1e-5);
        let mut clean: Vec<f64> = Vec::new();
        for x in xs {
            if clean.last().is_none_or(|&p| x - p > tol) {
                clean.push(x);
            }
        }
        *clean.last_mut().unwrap() = l;
        if clean.len() < 2 {
            clean = vec![0.0, l];
        }
        let (pi, pj) = bar_ends(model, b);
        let dirv = scale3(sub3(pj, pi), 1.0 / l);
        let mut ids = vec![bar.i];
        for &x in &clean[1..clean.len() - 1] {
            ids.push(mesh_pos.len());
            mesh_pos.push([
                pi[0] + dirv[0] * x,
                pi[1] + dirv[1] * x,
                pi[2] + dirv[2] * x,
            ]);
            mesh_origin.push((b, x));
        }
        ids.push(bar.j);
        let first = segments.len();
        let ns = clean.len() - 1;
        for k in 0..ns {
            let mut springs = Vec::new();
            if k == 0 {
                springs.extend(end_springs(&bar.end_i, bar.hinge_i, 0));
            }
            if k == ns - 1 {
                springs.extend(end_springs(&bar.end_j, bar.hinge_j, 6));
                if inactive.get(b).copied().unwrap_or(false) {
                    // ieșită din lucru: un arc axial foarte moale (10⁻⁶·EA/L) în loc de
                    // eliberare, ca structura să nu devină mecanism când toate barele doar
                    // întinse ale unei contravântuiri sunt comprimate (de ex. sub G singură)
                    springs.retain(|s| s.0 != 6);
                    springs.push((6, soft_axial(bar, l)));
                }
            }
            segments.push(Segment {
                bar: b,
                na: ids[k],
                nb: ids[k + 1],
                x0: clean[k],
                x1: clean[k + 1],
                springs,
                arm: arm_matrix(
                    if k == 0 { bar.ecc_i } else { None },
                    if k == ns - 1 { bar.ecc_j } else { None },
                ),
            });
        }
        bar_segs.push(first..segments.len());
    }
    Ok(Mesh {
        axes_v,
        lengths,
        segments,
        bar_segs,
        mesh_pos,
        mesh_origin,
    })
}

/// Forțele echivalente pe segmente, în axe locale (necondensate).
fn segment_loads(
    c: &LoadCase,
    axes_v: &[[[f64; 3]; 3]],
    lengths: &[f64],
    segments: &[Segment],
    bar_segs: &[std::ops::Range<usize>],
) -> Vec<V12> {
    let mut pseg: Vec<V12> = vec![[0.0; 12]; segments.len()];
    for bl in &c.bar_loads {
        let l = lengths[bl.bar];
        let a = bl.a.clamp(0.0, l);
        let b = bl.b.unwrap_or(l).clamp(0.0, l);
        if b <= a {
            continue;
        }
        let u = load_vector(&axes_v[bl.bar], bl.dir, bl.projected);
        let q_at = |x: f64| bl.q1 + (bl.q2 - bl.q1) * (x - a) / (b - a);
        for si in bar_segs[bl.bar].clone() {
            let s = &segments[si];
            let (o0, o1) = (a.max(s.x0), b.min(s.x1));
            if o1 <= o0 {
                continue;
            }
            let (qa, qb) = (q_at(o0), q_at(o1));
            element::add_linear(
                &mut pseg[si],
                s.x1 - s.x0,
                o0 - s.x0,
                o1 - s.x0,
                scale3(u, qa),
                scale3(u, qb),
            );
        }
    }
    for bp in &c.bar_points {
        let u = load_vector(&axes_v[bp.bar], bp.dir, false);
        let l = lengths[bp.bar];
        let at = bp.at.clamp(0.0, l);
        if let Some(si) = bar_segs[bp.bar]
            .clone()
            .find(|&si| at <= segments[si].x1 + 1e-9)
        {
            let s = &segments[si];
            element::add_point(&mut pseg[si], s.x1 - s.x0, at - s.x0, scale3(u, bp.f));
        }
    }
    pseg
}

/// `inactive[b]` = bara b iese din lucru axial (capătul j cu un arc axial foarte moale).
fn solve_inner(
    model: &Model,
    cases: &[LoadCase],
    mesh_cases: &[LoadCase],
    inactive: &[bool],
    lifted: &[bool],
) -> Result<Vec<CaseResult>, FrameError> {
    let nn = model.nodes.len();
    let Mesh {
        axes_v,
        lengths,
        segments,
        bar_segs,
        mesh_pos,
        mesh_origin,
    } = mesh(model, cases, mesh_cases, inactive)?;
    let nm = mesh_pos.len();

    // ---- numerotarea (Cuthill–McKee invers) ----
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nm];
    for s in &segments {
        adj[s.na].push(s.nb);
        adj[s.nb].push(s.na);
    }
    let has_bar: Vec<bool> = adj.iter().map(|a| !a.is_empty()).collect();
    let panels: Vec<PanelB> = model
        .panels
        .iter()
        .map(|p| panel_b(model, p, &|n| n < nn && has_bar[n]))
        .collect();
    for p in &panels {
        for (a, _) in &p.nodes {
            adj[*a].extend(p.nodes.iter().map(|x| x.0).filter(|b| b != a));
        }
    }
    for a in adj.iter_mut() {
        a.sort_unstable();
        a.dedup();
    }
    let order = rcm(&adj);
    let mut supported = vec![[false; 6]; nm];
    // reazemul elastic: gradul rămâne liber, cu un arc pe diagonală
    let mut sup_springs: Vec<(usize, usize, usize, f64)> = Vec::new(); // (reazem, nod, grad, k)
    for (si, s) in model.supports.iter().enumerate() {
        let d = s.dofs();
        for k in 0..6 {
            if !d[k] {
                continue;
            }
            if k == 2 && lifted.get(si).copied().unwrap_or(false) {
                sup_springs.push((si, s.node, k, LIFT_K));
            } else if let Some(c) = s.spring(k) {
                sup_springs.push((si, s.node, k, c));
            } else {
                supported[s.node][k] = true;
            }
        }
    }
    // ecuațiile: noduri active (cu bare), grade de libertate nerezemate
    let mut eq: Vec<[Option<usize>; 6]> = vec![[None; 6]; nm];
    let mut eq_owner: Vec<(usize, usize)> = Vec::new();
    for &n in &order {
        if adj[n].is_empty() {
            continue;
        }
        for k in 0..6 {
            if !supported[n][k] {
                eq[n][k] = Some(eq_owner.len());
                eq_owner.push((n, k));
            }
        }
    }
    let neq = eq_owner.len();
    let mut first: Vec<usize> = (0..neq).collect();
    for s in &segments {
        let es: Vec<usize> = eq[s.na]
            .iter()
            .chain(eq[s.nb].iter())
            .flatten()
            .copied()
            .collect();
        if let Some(&mn) = es.iter().min() {
            for &e in &es {
                first[e] = first[e].min(mn);
            }
        }
    }
    for p in &panels {
        let es: Vec<usize> = p.eqs(&eq).iter().map(|x| x.0).collect();
        if let Some(&mn) = es.iter().min() {
            for &e in &es {
                first[e] = first[e].min(mn);
            }
        }
    }
    let mut k = Skyline::new(first);

    // ---- asamblarea ----
    let mut kloc: Vec<M12> = Vec::with_capacity(segments.len());
    for s in &segments {
        let kl = element::local_stiffness(&props(&model.bars[s.bar]), s.x1 - s.x0);
        let (kc, _) = element::condense_springs(&kl, &[0.0; 12], &s.springs);
        let mut kg = element::stiffness_global(&axes_v[s.bar], &kc);
        if let Some(t) = &s.arm {
            kg = mat_t_k_t(t, &kg);
        }
        let es = seg_eqs(&eq, s);
        for a in 0..12 {
            let Some(ea) = es[a] else { continue };
            for b in 0..=a {
                let Some(eb) = es[b] else { continue };
                if kg[a][b] != 0.0 {
                    k.add(ea, eb, kg[a][b]);
                }
            }
        }
        kloc.push(kl);
    }
    for (p, b) in model.panels.iter().zip(&panels) {
        b.assemble(p, &eq, &mut k);
    }
    for &(_, n, q, c) in &sup_springs {
        if let Some(e) = eq[n][q] {
            k.add(e, e, c);
        }
    }
    // pivot nul: dacă modul liber e doar o rotire (nod în care toate barele sunt articulate),
    // gradul de libertate se blochează; dacă modul are și translații, e mecanism
    k.factor(&|_, z: &[f64]| {
        let mut rot = 0.0_f64;
        let mut tr = 0.0_f64;
        for (e, v) in z.iter().enumerate() {
            if eq_owner[e].1 >= 3 {
                rot = rot.max(v.abs())
            } else {
                tr = tr.max(v.abs())
            }
        }
        // translații [m] față de rotiri [rad]: 1e-6 m la 1 rad
        if tr <= 1e-6 * rot {
            PivotAction::Restrain
        } else {
            PivotAction::Fail
        }
    })
    .map_err(|e| {
        let (n, dof) = eq_owner[e];
        if n < nn {
            FrameError::Mechanism {
                node: Some(n),
                bar: None,
                at: 0.0,
                dof,
            }
        } else {
            let (b, x) = mesh_origin[n - nn];
            FrameError::Mechanism {
                node: None,
                bar: Some(b),
                at: x,
                dof,
            }
        }
    })?;

    // ---- cazurile de încărcare ----
    let mut out = Vec::with_capacity(cases.len());
    for c in cases {
        let pseg = segment_loads(c, &axes_v, &lengths, &segments, &bar_segs);
        let mut rhs = vec![0.0; neq];
        let mut pcond: Vec<V12> = Vec::with_capacity(segments.len());
        let mut kcond: Vec<M12> = Vec::with_capacity(segments.len());
        for (si, s) in segments.iter().enumerate() {
            let (kc, p) = element::condense_springs(&kloc[si], &pseg[si], &s.springs);
            let mut pg = element::to_global(&axes_v[s.bar], &p);
            if let Some(t) = &s.arm {
                pg = mul_tt(t, &pg);
            }
            let es = seg_eqs(&eq, s);
            for a in 0..12 {
                if let Some(e) = es[a] {
                    rhs[e] += pg[a];
                }
            }
            pcond.push(p);
            kcond.push(kc);
        }
        let mut node_p = vec![[0.0; 6]; nn];
        for nl in &c.node_loads {
            for kk in 0..6 {
                node_p[nl.node][kk] += nl.f[kk];
                if let Some(e) = eq[nl.node][kk] {
                    rhs[e] += nl.f[kk];
                }
            }
        }
        let x = k.solve(&rhs);
        let disp =
            |n: usize| -> [f64; 6] { std::array::from_fn(|kk| eq[n][kk].map_or(0.0, |e| x[e])) };

        let mut reac = vec![[0.0; 6]; nn];
        let mut bars_out: Vec<BarResult> = Vec::with_capacity(model.bars.len());
        for (b, bar) in model.bars.iter().enumerate() {
            let r = &axes_v[b];
            // deplasările capetelor axei (prin brațele rigide)
            let end_disp = |n: usize, e: Option<V3>| -> [f64; 6] {
                let d = disp(n);
                let Some(e) = e else { return d };
                let th = [d[3], d[4], d[5]];
                let c = cross3(th, e);
                [d[0] + c[0], d[1] + c[1], d[2] + c[2], d[3], d[4], d[5]]
            };
            let di = end_disp(bar.i, bar.ecc_i);
            let dj = end_disp(bar.j, bar.ecc_j);
            let ui = [di[0], di[1], di[2]];
            let uj = [dj[0], dj[1], dj[2]];
            let l = lengths[b];
            let mut st = Vec::new();
            for si in bar_segs[b].clone() {
                let s = &segments[si];
                let mut ug = [0.0; 12];
                ug[..6].copy_from_slice(&disp(s.na));
                ug[6..].copy_from_slice(&disp(s.nb));
                if let Some(t) = &s.arm {
                    ug = mul_t(t, &ug);
                }
                let da: [f64; 6] = std::array::from_fn(|q| ug[q]);
                let db: [f64; 6] = std::array::from_fn(|q| ug[6 + q]);
                let ul = element::to_local(r, &ug);
                let kf = element::mul(&kcond[si], &ul);
                let f: V12 = std::array::from_fn(|q| kf[q] - pcond[si][q]);
                let mut fg = element::to_global(r, &f);
                if let Some(t) = &s.arm {
                    fg = mul_tt(t, &fg);
                }
                for q in 0..6 {
                    if s.na < nn {
                        reac[s.na][q] += fg[q];
                    }
                    if s.nb < nn {
                        reac[s.nb][q] += fg[6 + q];
                    }
                }
                let mk = |x: f64, sgn: f64, off: usize, d: [f64; 6]| {
                    let u = [d[0], d[1], d[2]];
                    let t = x / l;
                    let chord = [
                        ui[0] + (uj[0] - ui[0]) * t,
                        ui[1] + (uj[1] - ui[1]) * t,
                        ui[2] + (uj[2] - ui[2]) * t,
                    ];
                    let rel = sub3(u, chord);
                    Station {
                        x,
                        n: sgn * f[off],
                        vy: sgn * f[off + 1],
                        vz: sgn * f[off + 2],
                        t: sgn * f[off + 3],
                        my: -sgn * f[off + 4],
                        mz: sgn * f[off + 5],
                        u: scale3(u, 1000.0),
                        w: [dot3(rel, r[1]) * 1000.0, dot3(rel, r[2]) * 1000.0],
                    }
                };
                st.push(mk(s.x0, -1.0, 0, da));
                st.push(mk(s.x1, 1.0, 6, db));
            }
            bars_out.push(BarResult {
                length: l,
                stations: st,
            });
        }
        let mut flows = Vec::with_capacity(panels.len());
        for (p, b) in model.panels.iter().zip(&panels) {
            flows.push(b.recover(model, p, &disp, &mut reac, &mut bars_out));
        }
        let mut spring_f = vec![[None; 6]; model.supports.len()];
        for &(si, n, q, c) in &sup_springs {
            spring_f[si][q] = Some(-c * disp(n)[q]);
        }
        let reactions = model
            .supports
            .iter()
            .zip(&spring_f)
            .map(|(s, sf)| {
                let d = s.dofs();
                Reaction {
                    node: s.node,
                    f: std::array::from_fn(|q| {
                        if let Some(f) = sf[q] {
                            f
                        } else if d[q] {
                            reac[s.node][q] - node_p[s.node][q]
                        } else {
                            0.0
                        }
                    }),
                }
            })
            .collect();
        let displacements = (0..nn)
            .map(|n| {
                let d = disp(n);
                [
                    d[0] * 1000.0,
                    d[1] * 1000.0,
                    d[2] * 1000.0,
                    d[3],
                    d[4],
                    d[5],
                ]
            })
            .collect();
        out.push(CaseResult {
            bars: bars_out,
            reactions,
            displacements,
            panels: flows,
        });
    }
    Ok(out)
}

fn seg_eqs(eq: &[[Option<usize>; 6]], s: &Segment) -> [Option<usize>; 12] {
    std::array::from_fn(|a| if a < 6 { eq[s.na][a] } else { eq[s.nb][a - 6] })
}

/// Ordinea Cuthill–McKee inversă (lățime de bandă mică), pe fiecare componentă conexă.
fn rcm(adj: &[Vec<usize>]) -> Vec<usize> {
    let n = adj.len();
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut by_deg: Vec<usize> = (0..n).collect();
    by_deg.sort_by_key(|&v| adj[v].len());
    for &s0 in &by_deg {
        if seen[s0] {
            continue;
        }
        // nod pseudo-periferic: capătul celui mai lung BFS
        let start = farthest(adj, s0);
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(start);
        seen[start] = true;
        while let Some(v) = queue.pop_front() {
            order.push(v);
            let mut nb: Vec<usize> = adj[v].iter().copied().filter(|&w| !seen[w]).collect();
            nb.sort_by_key(|&w| adj[w].len());
            for w in nb {
                seen[w] = true;
                queue.push_back(w);
            }
        }
    }
    order.reverse();
    order
}

fn farthest(adj: &[Vec<usize>], s: usize) -> usize {
    let mut dist = vec![usize::MAX; adj.len()];
    let mut q = std::collections::VecDeque::new();
    dist[s] = 0;
    q.push_back(s);
    let mut last = s;
    while let Some(v) = q.pop_front() {
        last = v;
        for &w in &adj[v] {
            if dist[w] == usize::MAX {
                dist[w] = dist[v] + 1;
                q.push_back(w);
            }
        }
    }
    last
}

#[cfg(test)]
mod tests;
