//! Modelul de cadru plan și rezolvarea lui.
//!
//! Convenții:
//! - axa globală x spre dreapta, z în sus; rotații pozitive în sens trigonometric
//! - axa locală a barei: x de la nodul `i` la nodul `j`, z rotit cu +90° față de x
//! - eforturi în secțiune: N pozitiv = întindere, M pozitiv = fibra de jos (locală) întinsă,
//!   V pozitiv când pe fața din stânga acționează în sensul z local

use serde::{Deserialize, Serialize};
use wc_common::units::{
    kn, knm, m, serde_kn, serde_kn_per_m, serde_knm, serde_m, serde_mm, serde_mm2, serde_mm4,
    serde_n_mm2, serde_opt_m, Area, Force, Length, LineLoad, Moment, Pressure, SecondMoment,
};

use crate::linalg::solve_dense;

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
    #[serde(default = "kappa_rect")]
    pub shear_factor: f64,
    #[serde(default)]
    pub hinge_i: bool,
    #[serde(default)]
    pub hinge_j: bool,
    /// Articulații interioare (de tip Gerber): distanțele de la nodul i, în lungul barei [m]
    #[serde(default)]
    pub hinges: Vec<f64>,
}

fn kappa_rect() -> f64 {
    5.0 / 6.0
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
        #[serde(with = "serde_m", default = "zero_len")]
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

fn zero_len() -> Length {
    m(0.0)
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

fn default_segments() -> usize {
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

// ---------------------------------------------------------------------------
// Implementare (SI: N, m, Pa)

fn newtons(v: f64) -> Force {
    kn(v / 1000.0)
}
fn newton_meters(v: f64) -> Moment {
    knm(v / 1000.0)
}

struct Geo {
    xi: f64,
    zi: f64,
    len: f64,
    c: f64,
    s: f64,
}

/// Încărcare locală distribuită pe un segment: (px1, pz1, px2, pz2) [N/m], z local în sus.
type SegLoad = [f64; 4];

struct Segment {
    member: usize,
    x0: f64,
    x1: f64,
    n0: usize,
    n1: usize,
    hinge0: bool,
    hinge1: bool,
    load: SegLoad,
}

fn local_components(dir: LoadDirection, q: f64, c: f64, s: f64) -> (f64, f64) {
    // q > 0 = în jos (gravitație) sau spre −z local (perpendicular)
    match dir {
        LoadDirection::GravityLength => (-q * s, -q * c),
        LoadDirection::GravityProjected => {
            let ql = q * c.abs();
            (-ql * s, -ql * c)
        }
        LoadDirection::Perpendicular => (0.0, -q),
        LoadDirection::Horizontal => (q * c, -q * s),
    }
}

/// Matricea de rigiditate locală (6×6) a unei bare Timoshenko și vectorul
/// forțelor de încastrare perfectă.
#[allow(clippy::too_many_arguments)]
fn element(
    e: f64,
    g: f64,
    a: f64,
    iy: f64,
    kappa: f64,
    l: f64,
    load: &SegLoad,
) -> ([[f64; 6]; 6], [f64; 6]) {
    let phi = if kappa > 0.0 && g.is_finite() && g > 0.0 {
        12.0 * e * iy / (kappa * g * a * l * l)
    } else {
        0.0
    };
    let ea = e * a / l;
    let b = e * iy / (l * l * l * (1.0 + phi));
    let mut k = [[0.0; 6]; 6];
    k[0][0] = ea;
    k[0][3] = -ea;
    k[3][0] = -ea;
    k[3][3] = ea;
    let kb = [
        [12.0, 6.0 * l, -12.0, 6.0 * l],
        [6.0 * l, (4.0 + phi) * l * l, -6.0 * l, (2.0 - phi) * l * l],
        [-12.0, -6.0 * l, 12.0, -6.0 * l],
        [6.0 * l, (2.0 - phi) * l * l, -6.0 * l, (4.0 + phi) * l * l],
    ];
    let idx = [1, 2, 4, 5];
    for (r, &ri) in idx.iter().enumerate() {
        for (c, &ci) in idx.iter().enumerate() {
            k[ri][ci] = b * kb[r][c];
        }
    }
    // Forțe de încastrare perfectă (reacțiunile barei încastrate la încărcare)
    let [px1, pz1, px2, pz2] = *load;
    let mut f = [0.0; 6];
    f[0] = -l * (2.0 * px1 + px2) / 6.0;
    f[3] = -l * (px1 + 2.0 * px2) / 6.0;
    let (qu, qt) = (pz1, pz2 - pz1); // uniformă + triunghiulară crescătoare spre j
    f[1] = -qu * l / 2.0 - 3.0 * qt * l / 20.0;
    f[4] = -qu * l / 2.0 - 7.0 * qt * l / 20.0;
    f[2] = -qu * l * l / 12.0 - qt * l * l / 30.0;
    f[5] = qu * l * l / 12.0 + qt * l * l / 20.0;

    (k, f)
}

/// Elementul cu articulații la capete, prin condensare statică a rotațiilor eliberate.
#[allow(clippy::too_many_arguments)]
fn element_condensed(
    e: f64,
    g: f64,
    a: f64,
    iy: f64,
    kappa: f64,
    l: f64,
    load: &SegLoad,
    h0: bool,
    h1: bool,
) -> ([[f64; 6]; 6], [f64; 6]) {
    let (mut k, mut f) = element(e, g, a, iy, kappa, l, load);
    for (released, r) in [(h0, 2usize), (h1, 5usize)] {
        if !released || k[r][r].abs() == 0.0 {
            continue;
        }
        let krr = k[r][r];
        let col: Vec<f64> = (0..6).map(|x| k[x][r]).collect();
        let row: Vec<f64> = (0..6).map(|x| k[r][x]).collect();
        let fr = f[r];
        for a_ in 0..6 {
            for b_ in 0..6 {
                k[a_][b_] -= col[a_] * row[b_] / krr;
            }
            f[a_] -= col[a_] * fr / krr;
        }
        for x in 0..6 {
            k[r][x] = 0.0;
            k[x][r] = 0.0;
        }
        f[r] = 0.0;
    }
    (k, f)
}

fn transform(c: f64, s: f64) -> [[f64; 6]; 6] {
    let mut t = [[0.0; 6]; 6];
    for o in [0usize, 3] {
        t[o][o] = c;
        t[o][o + 1] = s;
        t[o + 1][o] = -s;
        t[o + 1][o + 1] = c;
        t[o + 2][o + 2] = 1.0;
    }
    t
}

fn mat_vec(a: &[[f64; 6]; 6], v: &[f64; 6]) -> [f64; 6] {
    let mut r = [0.0; 6];
    for i in 0..6 {
        r[i] = (0..6).map(|j| a[i][j] * v[j]).sum();
    }
    r
}

fn mat_t_vec(a: &[[f64; 6]; 6], v: &[f64; 6]) -> [f64; 6] {
    let mut r = [0.0; 6];
    for i in 0..6 {
        r[i] = (0..6).map(|j| a[j][i] * v[j]).sum();
    }
    r
}

/// Rezolvă cadrul pentru un caz de încărcare.
pub fn solve(frame: &Frame, lc: &LoadCase) -> Result<FrameResult, StaticsError> {
    let nn = frame.nodes.len();
    let mut geo = Vec::with_capacity(frame.members.len());
    for (mi, mb) in frame.members.iter().enumerate() {
        if mb.i >= nn || mb.j >= nn {
            return Err(StaticsError::BadNode { member: mi });
        }
        let (a, b) = (frame.nodes[mb.i], frame.nodes[mb.j]);
        let (dx, dz) = ((b.x - a.x).value, (b.z - a.z).value);
        let len = (dx * dx + dz * dz).sqrt();
        if len < 1e-9 {
            return Err(StaticsError::ZeroLength { member: mi });
        }
        geo.push(Geo {
            xi: a.x.value,
            zi: a.z.value,
            len,
            c: dx / len,
            s: dz / len,
        });
    }

    // Puncte de divizare pe fiecare bară
    let nseg = frame.segments.max(1);
    let mut cuts: Vec<Vec<f64>> = geo
        .iter()
        .map(|g| (0..=nseg).map(|k| g.len * k as f64 / nseg as f64).collect())
        .collect();
    for (mi, mb) in frame.members.iter().enumerate() {
        for &h in &mb.hinges {
            if h <= 1e-9 || h >= geo[mi].len - 1e-9 {
                return Err(StaticsError::HingeOutsideMember { member: mi });
            }
            cuts[mi].push(h);
        }
    }
    for (li, (mi, ld)) in lc.member_loads.iter().enumerate() {
        let g = geo.get(*mi).ok_or(StaticsError::BadMember { load: li })?;
        let mut add = |x: f64| -> Result<(), StaticsError> {
            if x < -1e-9 || x > g.len + 1e-9 {
                return Err(StaticsError::LoadOutsideMember { member: *mi });
            }
            cuts[*mi].push(x.clamp(0.0, g.len));
            Ok(())
        };
        match ld {
            MemberLoad::Distributed { a, b, .. } => {
                add(a.value)?;
                add(b.map(|b| b.value).unwrap_or(g.len))?;
            }
            MemberLoad::Point { at, .. } => add(at.value)?,
        }
    }
    for c in cuts.iter_mut() {
        c.sort_by(f64::total_cmp);
        c.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    }

    // Noduri: originale + interne
    let mut coords: Vec<(f64, f64)> = frame.nodes.iter().map(|n| (n.x.value, n.z.value)).collect();
    let mut segs: Vec<Segment> = Vec::new();
    for (mi, (mb, g)) in frame.members.iter().zip(&geo).enumerate() {
        let c = &cuts[mi];
        let mut prev = mb.i;
        for k in 1..c.len() {
            let next = if k == c.len() - 1 {
                mb.j
            } else {
                coords.push((g.xi + g.c * c[k], g.zi + g.s * c[k]));
                coords.len() - 1
            };
            segs.push(Segment {
                member: mi,
                x0: c[k - 1],
                x1: c[k],
                n0: prev,
                n1: next,
                hinge0: k == 1 && mb.hinge_i,
                hinge1: (k == c.len() - 1 && mb.hinge_j)
                    || mb.hinges.iter().any(|&h| (h - c[k]).abs() < 1e-9),
                load: [0.0; 4],
            });
            prev = next;
        }
    }

    // Încărcări distribuite pe segmente; forțe concentrate în noduri
    let ndof = coords.len() * 3;
    let mut fglob = vec![0.0; ndof];
    for (mi, ld) in &lc.member_loads {
        let g = &geo[*mi];
        match *ld {
            MemberLoad::Distributed {
                q_start,
                q_end,
                a,
                b,
                direction,
            } => {
                let (a, b) = (a.value, b.map(|b| b.value).unwrap_or(g.len));
                if b - a < 1e-12 {
                    continue;
                }
                let q_at =
                    |x: f64| q_start.value + (q_end.value - q_start.value) * (x - a) / (b - a);
                for sg in segs
                    .iter_mut()
                    .filter(|s| s.member == *mi && s.x0 >= a - 1e-9 && s.x1 <= b + 1e-9)
                {
                    let (px1, pz1) = local_components(direction, q_at(sg.x0), g.c, g.s);
                    let (px2, pz2) = local_components(direction, q_at(sg.x1), g.c, g.s);
                    sg.load[0] += px1;
                    sg.load[1] += pz1;
                    sg.load[2] += px2;
                    sg.load[3] += pz2;
                }
            }
            MemberLoad::Point {
                force,
                at,
                direction,
            } => {
                let x = at.value.clamp(0.0, g.len);
                let node = segs
                    .iter()
                    .filter(|s| s.member == *mi)
                    .find_map(|s| {
                        if (s.x0 - x).abs() < 1e-9 {
                            Some(s.n0)
                        } else if (s.x1 - x).abs() < 1e-9 {
                            Some(s.n1)
                        } else {
                            None
                        }
                    })
                    .expect("punctul de aplicare este nod de segment");
                let (pl, pz) = local_components(direction, force.value, g.c, g.s);
                // local → global
                fglob[node * 3] += pl * g.c - pz * g.s;
                fglob[node * 3 + 1] += pl * g.s + pz * g.c;
            }
        }
    }
    for nl in &lc.nodal_loads {
        if nl.node < nn {
            fglob[nl.node * 3] += nl.fx.value;
            fglob[nl.node * 3 + 1] += nl.fz.value;
            fglob[nl.node * 3 + 2] += nl.my.value;
        }
    }

    // Asamblare
    let mut kg = vec![vec![0.0; ndof]; ndof];
    let mut seg_data = Vec::with_capacity(segs.len());
    for sg in &segs {
        let mb = &frame.members[sg.member];
        let g = &geo[sg.member];
        let l = sg.x1 - sg.x0;
        let (kl, fl) = element_condensed(
            mb.e.value,
            mb.g.value,
            mb.area.value,
            mb.inertia.value,
            mb.shear_factor,
            l,
            &sg.load,
            sg.hinge0,
            sg.hinge1,
        );
        let t = transform(g.c, g.s);
        // K_g = Tᵀ K T
        let mut kt = [[0.0; 6]; 6];
        for i in 0..6 {
            for j in 0..6 {
                kt[i][j] = (0..6).map(|q| kl[i][q] * t[q][j]).sum();
            }
        }
        let mut kgl = [[0.0; 6]; 6];
        for i in 0..6 {
            for j in 0..6 {
                kgl[i][j] = (0..6).map(|q| t[q][i] * kt[q][j]).sum();
            }
        }
        let fgl = mat_t_vec(&t, &fl);
        let dofs = [
            sg.n0 * 3,
            sg.n0 * 3 + 1,
            sg.n0 * 3 + 2,
            sg.n1 * 3,
            sg.n1 * 3 + 1,
            sg.n1 * 3 + 2,
        ];
        for i in 0..6 {
            fglob[dofs[i]] -= fgl[i];
            for j in 0..6 {
                kg[dofs[i]][dofs[j]] += kgl[i][j];
            }
        }
        seg_data.push((kl, fl, t, dofs));
    }

    // Condiții de rezemare; rotațiile fără rigiditate (toate barele articulate) se blochează
    let mut fixed = vec![false; ndof];
    for sp in &frame.supports {
        if sp.node < nn {
            fixed[sp.node * 3] |= sp.ux;
            fixed[sp.node * 3 + 1] |= sp.uz;
            fixed[sp.node * 3 + 2] |= sp.ry;
        }
    }
    let diag_scale = (0..ndof)
        .map(|d| kg[d][d].abs())
        .fold(0.0, f64::max)
        .max(1.0);
    let mut free_rot_zero = vec![false; ndof];
    for n in 0..coords.len() {
        let d = n * 3 + 2;
        if !fixed[d] && kg[d][d].abs() < diag_scale * 1e-14 {
            free_rot_zero[d] = true;
        }
    }
    let free: Vec<usize> = (0..ndof)
        .filter(|&d| !fixed[d] && !free_rot_zero[d])
        .collect();
    let mut a: Vec<Vec<f64>> = free
        .iter()
        .map(|&r| free.iter().map(|&c| kg[r][c]).collect())
        .collect();
    let mut b: Vec<f64> = free.iter().map(|&r| fglob[r]).collect();
    let x = solve_dense(&mut a, &mut b).ok_or(StaticsError::Unstable)?;
    let mut u = vec![0.0; ndof];
    for (k, &d) in free.iter().enumerate() {
        u[d] = x[k];
    }

    // Reacțiuni: R = K u − F la gradele blocate
    let mut reactions = Vec::new();
    for sp in &frame.supports {
        if sp.node >= nn {
            continue;
        }
        let r = |d: usize| -> f64 { (0..ndof).map(|c| kg[d][c] * u[c]).sum::<f64>() - fglob[d] };
        let base = sp.node * 3;
        reactions.push(Reaction {
            node: sp.node,
            fx: newtons(if sp.ux { r(base) } else { 0.0 }),
            fz: newtons(if sp.uz { r(base + 1) } else { 0.0 }),
            my: newton_meters(if sp.ry { r(base + 2) } else { 0.0 }),
        });
    }

    // Eforturi în stații
    let mut members: Vec<MemberResult> = geo
        .iter()
        .map(|g| MemberResult {
            length: m(g.len),
            stations: Vec::new(),
        })
        .collect();
    for (sg, (kl, fl, t, dofs)) in segs.iter().zip(&seg_data) {
        let ug: [f64; 6] = std::array::from_fn(|k| u[dofs[k]]);
        let ul = mat_vec(t, &ug);
        let ku = mat_vec(kl, &ul);
        let fe: [f64; 6] = std::array::from_fn(|k| ku[k] + fl[k]);
        let mk = |x: f64, n: f64, v: f64, mo: f64, ux: f64, wz: f64| Station {
            x: m(x),
            n: newtons(n),
            v: newtons(v),
            m: newton_meters(mo),
            w: m(wz),
            u: m(ux),
        };
        let st = &mut members[sg.member].stations;
        st.push(mk(sg.x0, -fe[0], fe[1], -fe[2], ul[0], ul[1]));
        st.push(mk(sg.x1, fe[3], -fe[4], fe[5], ul[3], ul[4]));
    }
    Ok(FrameResult { members, reactions })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_common::units::{in_kn, in_knm, in_mm, kn_per_m, mm2, mm4, n_mm2};

    fn beam_member(i: usize, j: usize, shear: bool) -> Member {
        Member {
            i,
            j,
            e: n_mm2(11000.0),
            g: n_mm2(690.0),
            area: mm2(100.0 * 200.0),
            inertia: mm4(100.0 * 200f64.powi(3) / 12.0),
            shear_factor: if shear { 5.0 / 6.0 } else { 0.0 },
            hinge_i: false,
            hinge_j: false,
            hinges: vec![],
        }
    }

    fn ss_beam(l: f64, shear: bool) -> Frame {
        Frame {
            nodes: vec![Node::new(m(0.0), m(0.0)), Node::new(m(l), m(0.0))],
            members: vec![beam_member(0, 1, shear)],
            supports: vec![Support::pinned(0), Support::roller(1)],
            segments: 20,
        }
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol * b.abs().max(1.0), "{a} != {b}");
    }

    fn max_by<F: Fn(&Station) -> f64>(r: &MemberResult, f: F) -> f64 {
        r.stations.iter().map(f).fold(f64::NEG_INFINITY, f64::max)
    }

    #[test]
    fn simply_supported_udl() {
        // q = 2 kN/m, L = 4 m: M = qL²/8 = 4 kNm, R = 4 kN, w = 5qL⁴/384EI = 9.0909 mm
        let f = ss_beam(4.0, false);
        let lc = LoadCase {
            member_loads: vec![(
                0,
                MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength),
            )],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        let mr = &r.members[0];
        close(max_by(mr, |s| in_knm(s.m)), 4.0, 1e-9);
        close(in_kn(mr.stations[0].v), 4.0, 1e-9);
        close(in_kn(mr.stations.last().unwrap().v), -4.0, 1e-9);
        close(-max_by(mr, |s| -in_mm(s.w)), -9.0909, 1e-4);
        close(in_kn(r.reactions[0].fz), 4.0, 1e-9);
        close(in_kn(r.reactions[1].fz), 4.0, 1e-9);
    }

    #[test]
    fn shear_deformation_added() {
        // w_v = q L² / (8 κ G A) = 2·4000² /(8·(5/6)·690·20000) = 0.3478 mm
        let f = ss_beam(4.0, true);
        let lc = LoadCase {
            member_loads: vec![(
                0,
                MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength),
            )],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        let wmax = -max_by(&r.members[0], |s| -in_mm(s.w));
        close(wmax, -(9.0909 + 0.34783), 1e-4);
    }

    #[test]
    fn point_load_midspan() {
        // P = 10 kN la L/2, L = 4: M = PL/4 = 10, salt de V
        let f = ss_beam(4.0, false);
        let lc = LoadCase {
            member_loads: vec![(
                0,
                MemberLoad::Point {
                    force: kn(10.0),
                    at: m(2.0),
                    direction: LoadDirection::GravityLength,
                },
            )],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        let mr = &r.members[0];
        close(max_by(mr, |s| in_knm(s.m)), 10.0, 1e-9);
        let at_mid: Vec<f64> = mr
            .stations
            .iter()
            .filter(|s| (in_mm(s.x) - 2000.0).abs() < 1e-6)
            .map(|s| in_kn(s.v))
            .collect();
        assert!(at_mid.contains(&5.0) || at_mid.iter().any(|v| (v - 5.0).abs() < 1e-9));
        assert!(at_mid.iter().any(|v| (v + 5.0).abs() < 1e-9));
    }

    #[test]
    fn two_span_continuous() {
        // Grindă continuă pe 2 deschideri egale L=4, q=2: M reazem intermediar = −qL²/8 = −4, R_mijloc = 1.25 qL = 10
        let f = Frame {
            nodes: vec![
                Node::new(m(0.0), m(0.0)),
                Node::new(m(4.0), m(0.0)),
                Node::new(m(8.0), m(0.0)),
            ],
            members: vec![beam_member(0, 1, false), beam_member(1, 2, false)],
            supports: vec![Support::pinned(0), Support::roller(1), Support::roller(2)],
            segments: 10,
        };
        let q = MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength);
        let lc = LoadCase {
            member_loads: vec![(0, q), (1, q)],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        close(in_knm(r.members[0].stations.last().unwrap().m), -4.0, 1e-9);
        close(in_kn(r.reactions[1].fz), 10.0, 1e-9);
        close(in_kn(r.reactions[0].fz), 3.0, 1e-9);
    }

    #[test]
    fn cantilever_point() {
        // Consolă L=2, P=3 la capăt: M încastrare = −6, w = PL³/3EI
        let f = Frame {
            nodes: vec![Node::new(m(0.0), m(0.0)), Node::new(m(2.0), m(0.0))],
            members: vec![beam_member(0, 1, false)],
            supports: vec![Support::fixed(0)],
            segments: 4,
        };
        let lc = LoadCase {
            member_loads: vec![(
                0,
                MemberLoad::Point {
                    force: kn(3.0),
                    at: m(2.0),
                    direction: LoadDirection::GravityLength,
                },
            )],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        close(in_knm(r.members[0].stations[0].m), -6.0, 1e-9);
        let ei = 11000.0 * 100.0 * 200f64.powi(3) / 12.0;
        close(
            in_mm(r.members[0].stations.last().unwrap().w),
            -3000.0 * 2000f64.powi(3) / (3.0 * ei),
            1e-9,
        );
        close(in_knm(r.reactions[0].my), 6.0, 1e-9);
    }

    #[test]
    fn inclined_rafter_projected_load() {
        // Căprior înclinat la 30°, proiecție L=4, zăpadă 2 kN/m pe proiecție: M max = qL²/8 = 4 kNm,
        // reacțiuni verticale 4 kN; N variază liniar
        let ang = 30f64.to_radians();
        let f = Frame {
            nodes: vec![
                Node::new(m(0.0), m(0.0)),
                Node::new(m(4.0), m(4.0 * ang.tan())),
            ],
            members: vec![beam_member(0, 1, false)],
            supports: vec![Support::pinned(0), Support::roller(1)],
            segments: 20,
        };
        let lc = LoadCase {
            member_loads: vec![(
                0,
                MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityProjected),
            )],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        close(max_by(&r.members[0], |s| in_knm(s.m)), 4.0, 1e-9);
        close(
            in_kn(r.reactions[0].fz) + in_kn(r.reactions[1].fz),
            8.0,
            1e-9,
        );
        close(
            in_kn(r.reactions[1].fz),
            4.0 / ang.cos().powi(2) * ang.cos().powi(2),
            1e-9,
        );
    }

    #[test]
    fn hinge_makes_gerber_beam() {
        // Consolă încastrată + bară articulată rezemată simplu: articulația are M = 0
        let f = Frame {
            nodes: vec![
                Node::new(m(0.0), m(0.0)),
                Node::new(m(2.0), m(0.0)),
                Node::new(m(5.0), m(0.0)),
            ],
            members: vec![
                beam_member(0, 1, false),
                Member {
                    hinge_i: true,
                    ..beam_member(1, 2, false)
                },
            ],
            supports: vec![Support::fixed(0), Support::roller(2)],
            segments: 6,
        };
        let q = MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength);
        let lc = LoadCase {
            member_loads: vec![(0, q), (1, q)],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        close(in_knm(r.members[1].stations[0].m), 0.0, 1e-9);
        close(in_kn(r.reactions[1].fz), 3.0, 1e-9); // qL/2 pe bara de 3 m
    }

    #[test]
    fn mechanism_detected() {
        let f = Frame {
            nodes: vec![Node::new(m(0.0), m(0.0)), Node::new(m(4.0), m(0.0))],
            members: vec![beam_member(0, 1, false)],
            supports: vec![Support::roller(0), Support::roller(1)],
            segments: 2,
        };
        assert_eq!(solve(&f, &LoadCase::default()), Err(StaticsError::Unstable));
    }
}
