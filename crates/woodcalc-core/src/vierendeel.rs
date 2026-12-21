//! Grindă Vierendeel: două tălpi continue legate prin montanți, fără diagonale (buiandrugul
//! panourilor PAECO: rândul de module scurte de deasupra golului, cu tălpile continue).
//!
//! Model: cadru plan pe o față a peretelui, rezolvat cu metoda deplasărilor (`wc-statics`).
//! Talpa de jos e simplu rezemată la capete (pe montanții de lângă gol), încărcarea uniformă
//! e pe talpa de sus. Nodurile montant–talpă pot fi:
//! - **rigide** (limita superioară a conlucrării);
//! - **articulate** (tălpile lucrează separat, legate doar prin forțe axiale în montanți);
//! - **semi-rigide**: arc de rotație k_r [kNm/rad] la fiecare capăt de montant, modelat ca o
//!   bară scurtă cu EI = k_r·ℓ (rotația θ = M·ℓ/EI = M/k_r).
//!
//! Prinderea montant–talpă cu șuruburi axiale (prin talpă, în capul montantului): momentul din
//! nod se preia printr-un cuplu de forțe axiale pe cele două rânduri de șuruburi, la brațul z;
//! F_ax = (|M|/z + max(N, 0)/2) / n pe rând, verificat la smulgere (EC5 8.7.2) și la ruperea tijei.
//!
//! Opțional, câmpurile pot primi diagonale de lemn (articulate la capete, prinse cu șuruburi de
//! montanți): buiandrugul devine o grindă cu zăbrele cu tălpi continue, iar efectul de cadru din
//! noduri scade mult. Diagonalele sunt simetrice față de mijloc: Pratt (coboară spre mijloc,
//! întinse la încărcări gravitaționale) sau Howe (urcă spre mijloc, comprimate).

use serde::{Deserialize, Serialize};
use wc_actions::Combination;
use wc_common::units::{in_kn, in_knm, in_m, in_mm, kn, kn_per_m, knm, m, mm2, mm4};
use wc_common::{v, CheckResult};
use wc_connections::axial::axial_capacity;
use wc_connections::Fastener;
use wc_ec5::{DesignForces, MemberDesign, Stability};
use wc_materials::coefficients::{k_mod, GAMMA_M_CONNECTIONS};
use wc_statics::{solve, Frame, LoadCase, LoadDirection, Member, MemberLoad, Node, Support};

use wc_connections::joint::JointCase;
use wc_connections::{check_joint, JointMember, JointSpec, JointType};

use crate::joints::RoofJointResult;
use crate::wall::{envelope, WallMemberResult};

/// Lungimea barelor-arc care modelează rigiditatea nodurilor semi-rigide [m].
const SPRING_LEN: f64 = 0.005;

/// Nodurile dintre montanți și tălpi.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VierendeelJoint {
    Rigid,
    Pinned,
    /// Arc de rotație la fiecare capăt de montant [kNm/rad]
    Spring {
        k_r: f64,
    },
    /// Arc de rotație calculat din șuruburile axiale ale nodului:
    /// k_r = 2·n·K_ser,ax·(z/2)², cu K_ser,ax = 25·d·ℓef [N/mm] (valoare uzuală din ETA)
    Screwed,
}

/// Rigiditatea axială de serviciu a unui șurub, K_ser,ax = 25·d·ℓef [N/mm] (ordinul de mărime
/// din agrementele tehnice europene ale șuruburilor; EC5 nu dă o relație).
pub fn screw_axial_k_ser(f: &Fastener, t_pen: f64) -> f64 {
    let l_ef = (f.thread_length().min(t_pen) - f.d).max(0.0);
    25.0 * f.d * l_ef
}

/// Rigiditatea la rotație a nodului cu șuruburi [kNm/rad] (stare limită ultimă: Ku = 2/3·Kser).
pub fn screwed_joint_k_r(spec: &VierendeelSpec) -> Option<f64> {
    screwed_joint_k_r_at(spec, ChordLevel::Top)
}

pub(crate) fn screwed_joint_k_r_at(spec: &VierendeelSpec, chord: ChordLevel) -> Option<f64> {
    let sc = spec.screws.as_ref()?;
    let t_head = spec.screw_head_thickness(chord);
    let t_pen = (sc.fastener.length - t_head).max(0.0);
    let k = screw_axial_k_ser(&sc.fastener, t_pen) * 2.0 / 3.0;
    let r = sc.lever / 2.0;
    Some(2.0 * sc.per_row.max(1) as f64 * k * r * r / 1e6)
}

/// Prinderea montant–talpă cu șuruburi axiale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VierendeelScrews {
    pub fastener: Fastener,
    /// Șuruburi pe fiecare din cele două rânduri (de o parte și de alta a axei montantului)
    pub per_row: usize,
    /// Distanța dintre rânduri, în planul peretelui [mm]
    pub lever: f64,
}

/// Sensul diagonalelor din câmpuri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagonalPattern {
    /// Coboară spre mijloc (întinse sub încărcări gravitaționale)
    #[default]
    Pratt,
    /// Urcă spre mijloc (comprimate)
    Howe,
}

/// Diagonalele din câmpurile buiandrugului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelDiagonals {
    pub member: MemberDesign,
    #[serde(default)]
    pub pattern: DiagonalPattern,
    /// Șuruburi la fiecare capăt al diagonalei, în montant
    pub fastener: Fastener,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelSpec {
    /// Distanța dintre axele tălpilor [m]
    pub depth: f64,
    /// Câmpuri între montanți (montanți = câmpuri + 1, inclusiv cei de la reazeme)
    pub panels: usize,
    /// Un strat al tălpii (b = lățimea pe grosimea peretelui, h = înălțimea în elevație)
    pub chord: MemberDesign,
    /// Straturi neîncleiate pe fiecare talpă
    #[serde(default = "wc_common::defaults::one_usize")]
    pub chord_layers: usize,
    /// Montantul (grupul de pe o față): b în planul peretelui, h pe grosimea lui
    pub post: MemberDesign,
    pub joint: VierendeelJoint,
    #[serde(default)]
    pub screws: Option<VierendeelScrews>,
    /// Diagonale în câmpuri (`None` = Vierendeel pur, doar cadru)
    #[serde(default)]
    pub diagonals: Option<VierendeelDiagonals>,
    /// Talpa de jos, dacă diferă de cea de sus (`None` = aceeași secțiune)
    #[serde(default)]
    pub bottom_chord: Option<MemberDesign>,
    /// Tălpile continuă peste modulele vecine și reazemă și pe montanții lor de la capăt
    /// (`None` = buiandrug simplu rezemat între montanții golului)
    #[serde(default)]
    pub over_modules: Option<OverModules>,
    /// Rânduri de module suprapuse peste primul, de jos în sus (gol = un singur rând). Între
    /// două rânduri talpa e comună (talpa de sus a rândului de jos + talpa de jos a celui de
    /// deasupra, prinse între ele); montanții fiecărui rând pot fi pe alte verticale.
    #[serde(default)]
    pub upper_rows: Vec<VierendeelRow>,
    /// Straturi pe talpa de jos (`None` = ca talpa de sus, `chord_layers`)
    #[serde(default)]
    pub bottom_chord_layers: Option<usize>,
    /// Straturi pe fiecare talpă dintre rânduri (`None` = straturile tălpii de sus + ale celei
    /// de jos: talpa de sus a modulului de dedesubt și talpa de jos a celui de deasupra)
    #[serde(default)]
    pub mid_chord_layers: Option<usize>,
}

/// Un rând de module suprapus peste primul.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VierendeelRow {
    /// Distanța dintre axele tălpilor rândului [m]
    pub depth: f64,
    /// Câmpuri între montanții rândului (`None` = ca primul rând)
    #[serde(default)]
    pub panels: Option<usize>,
}

impl VierendeelRow {
    pub fn new(depth: f64) -> Self {
        Self {
            depth,
            panels: None,
        }
    }
}

impl VierendeelSpec {
    /// Distanțele dintre axele tălpilor, pe rânduri, de jos în sus [m].
    pub fn row_depths(&self) -> Vec<f64> {
        std::iter::once(self.depth)
            .chain(self.upper_rows.iter().map(|r| r.depth))
            .collect()
    }
    /// Câmpurile dintre montanți, pe rânduri, de jos în sus.
    pub fn row_panels(&self) -> Vec<usize> {
        let n = self.panels.max(1);
        std::iter::once(n)
            .chain(self.upper_rows.iter().map(|r| r.panels.unwrap_or(n).max(1)))
            .collect()
    }
    /// Distanța dintre axele tălpii de jos și a celei de sus [m].
    pub fn total_depth(&self) -> f64 {
        self.row_depths().iter().sum()
    }
    pub fn top_layers(&self) -> usize {
        self.chord_layers.max(1)
    }
    pub fn bottom_layers(&self) -> usize {
        self.bottom_chord_layers.unwrap_or(self.chord_layers).max(1)
    }
    pub fn mid_layers(&self) -> usize {
        self.mid_chord_layers
            .unwrap_or(self.top_layers() + self.bottom_layers())
            .max(1)
    }
    /// Grosimea tălpii străbătute de șuruburile capului de montant [mm]: toate straturile la
    /// talpa de sus / de jos; la o talpă dintre rânduri, doar jumătatea dinspre montant (talpa
    /// propriului modul).
    fn screw_head_thickness(&self, chord: ChordLevel) -> f64 {
        let h = |md: &MemberDesign| in_mm(md.section.h);
        match chord {
            ChordLevel::Top => h(&self.chord) * self.top_layers() as f64,
            ChordLevel::Bottom => {
                h(self.bottom_chord.as_ref().unwrap_or(&self.chord)) * self.bottom_layers() as f64
            }
            ChordLevel::Mid => h(&self.chord) * self.mid_layers().div_ceil(2) as f64,
        }
    }
}

/// Talpa în care intră capătul unui montant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChordLevel {
    Bottom,
    Mid,
    Top,
}

/// Prelungirea tălpilor peste modulele de lângă gol: lungimea peste modulul din stânga /
/// dreapta [m], între axa montantului de lângă gol și axa montantului de la capătul modulului.
/// Buiandrugul devine o grindă continuă pe patru reazeme (montanții modulelor), cu montanți și
/// la capete; încărcarea de pe talpa de sus e pe toată lungimea.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverModules {
    pub left: f64,
    pub right: f64,
}

/// Eforturile maxime într-un nod montant–talpă.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelJointResult {
    pub combination: String,
    /// Momentul [kNm], forța axială din montant (+ întindere) [kN], forța tăietoare [kN]
    pub m: f64,
    pub n: f64,
    pub v: f64,
    pub checks: Vec<CheckResult>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelResult {
    pub span: f64,
    /// Rigiditatea la rotație a nodurilor folosită [kNm/rad] (None = rigide / articulate)
    pub k_r: Option<f64>,
    /// Distanța dintre axele tălpii de jos și a celei de sus [m]
    pub depth: f64,
    /// Rânduri de module suprapuse
    #[serde(default = "wc_common::defaults::one_usize")]
    pub rows: usize,
    pub panels: usize,
    /// Săgeata la mijloc pe acțiuni [mm] (caracteristic, instantaneu)
    pub deflection: Vec<f64>,
    pub top_chord: WallMemberResult,
    pub bottom_chord: WallMemberResult,
    /// Tălpile dintre rânduri (cea mai solicitată), la rânduri suprapuse
    #[serde(default)]
    pub mid_chords: Option<WallMemberResult>,
    pub posts: WallMemberResult,
    pub joint: VierendeelJointResult,
    /// Diagonalele (cea mai solicitată) și prinderea lor
    #[serde(default)]
    pub diagonals: Option<WallMemberResult>,
    #[serde(default)]
    pub diagonal_joint: Option<RoofJointResult>,
    pub max_utilization: f64,
}

/// Rezultatele cadrului sub q = 1 kN/m: stațiile barelor pe grupuri (talpă sus, jos, montanți)
/// și săgeata la mijloc [mm].
pub(crate) struct UnitFrame {
    pub top: Vec<Vec<(f64, f64, f64, f64)>>,
    pub bottom: Vec<Vec<(f64, f64, f64, f64)>>,
    /// Tălpile dintre rânduri (gol la un singur rând)
    pub mid: Vec<Vec<(f64, f64, f64, f64)>>,
    pub posts: Vec<Vec<(f64, f64, f64, f64)>>,
    /// La capetele montanților: (N, V, M) [kN, kN, kNm] și talpa în care intră capătul
    pub post_ends: Vec<(f64, f64, f64, ChordLevel)>,
    pub diagonals: Vec<Vec<(f64, f64, f64, f64)>>,
    /// Săgeata la mijloc sub q = 1 kN/m [mm]
    pub deflection: f64,
    /// Cel mai lung câmp de talpă (între două noduri) [m]
    pub l_field: f64,
}

/// Capetele diagonalelor (nodul de jos, nodul de sus) pe câmpuri, după schemă; la un număr
/// impar de câmpuri cel din mijloc rămâne fără diagonală (forța tăietoare e nulă la încărcarea
/// simetrică).
fn diagonal_ends(n: usize, pattern: DiagonalPattern) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for k in 0..n {
        let left = 2 * k + 1 < n;
        let right = 2 * k + 1 > n;
        // (x-ul nodului de jos, x-ul nodului de sus)
        let e = match (pattern, left, right) {
            (DiagonalPattern::Pratt, true, _) => (k + 1, k),
            (DiagonalPattern::Pratt, _, true) => (k, k + 1),
            (DiagonalPattern::Howe, true, _) => (k, k + 1),
            (DiagonalPattern::Howe, _, true) => (k + 1, k),
            _ => continue,
        };
        out.push(e);
    }
    out
}

fn props(md: &MemberDesign, layers: f64) -> (f64, f64, f64, f64) {
    let p = md.material.props();
    let b = in_mm(md.section.b);
    let h = in_mm(md.section.h);
    (
        wc_common::units::in_n_mm2(p.e0_mean),
        wc_common::units::in_n_mm2(p.g_mean),
        b * h * layers,
        b * h * h * h / 12.0 * layers,
    )
}

pub(crate) fn unit_frame(spec: &VierendeelSpec, span: f64) -> Result<UnitFrame, String> {
    let depths = spec.row_depths();
    let row_n = spec.row_panels();
    if depths.iter().any(|d| *d <= 2.0 * SPRING_LEN + 1e-6) {
        return Err("fiecare rând al buiandrugului are nevoie de o înălțime pozitivă".into());
    }
    let rows = depths.len();
    let (ec, gc, ac, ic) = props(&spec.chord, spec.top_layers() as f64);
    let (eb, gb, ab, ib) = props(
        spec.bottom_chord.as_ref().unwrap_or(&spec.chord),
        spec.bottom_layers() as f64,
    );
    let (em, gm, am, im) = props(&spec.chord, spec.mid_layers() as f64);
    // montantul se încovoaie în planul peretelui: înălțimea secțiunii e b
    let pp = spec.post.material.props();
    let (bp, hp) = (in_mm(spec.post.section.b), in_mm(spec.post.section.h));
    let (ep, gp, ap, ip) = (
        wc_common::units::in_n_mm2(pp.e0_mean),
        wc_common::units::in_n_mm2(pp.g_mean),
        bp * hp,
        hp * bp * bp * bp / 12.0,
    );
    let mem = |i: usize,
               j: usize,
               e: f64,
               g: f64,
               ar: f64,
               inr: f64,
               kappa: f64,
               hinges: (bool, bool)| Member {
        i,
        j,
        e: wc_common::units::n_mm2(e),
        g: wc_common::units::n_mm2(g),
        area: mm2(ar),
        inertia: mm4(inr),
        shear_factor: kappa,
        hinge_i: hinges.0,
        hinge_j: hinges.1,
        hinges: vec![],
    };
    // abscisele nodurilor: (capătul modulului din stânga), nodurile golului, (capătul din dreapta)
    let (left, right) = spec
        .over_modules
        .map_or((0.0, 0.0), |o| (o.left.max(0.0), o.right.max(0.0)));
    // abscisele montanților pe rânduri: (capătul modulului din stânga), montanții de peste gol,
    // (capătul din dreapta)
    let row_xs: Vec<Vec<f64>> = row_n
        .iter()
        .map(|&n| {
            let mut xs = Vec::new();
            if left > 1e-6 {
                xs.push(-left);
            }
            for k in 0..=n {
                xs.push(k as f64 * span / n as f64);
            }
            if right > 1e-6 {
                xs.push(span + right);
            }
            xs
        })
        .collect();
    // cotele tălpilor: 0 (jos), apoi cumulat pe rânduri
    let mut zs = vec![0.0];
    for d in &depths {
        zs.push(zs.last().copied().unwrap_or(0.0) + d);
    }
    // nodurile fiecărei tălpi: montanții rândului de dedesubt și ai celui de deasupra; talpa de
    // jos are și un nod la mijlocul golului (săgeata)
    let same = |p: f64, q: f64| (p - q).abs() < 1e-6;
    let mut level_x: Vec<Vec<f64>> = Vec::new();
    let mut level_node: Vec<Vec<usize>> = Vec::new();
    let mut nodes = Vec::new();
    for level in 0..=rows {
        let mut xs: Vec<f64> = Vec::new();
        if level > 0 {
            xs.extend(&row_xs[level - 1]);
        }
        if level < rows {
            xs.extend(&row_xs[level]);
        }
        if level == 0 {
            xs.push(span / 2.0);
        }
        xs.sort_by(f64::total_cmp);
        xs.dedup_by(|p, q| same(*p, *q));
        let mut ids = Vec::new();
        for &x in &xs {
            ids.push(nodes.len());
            nodes.push(Node::new(m(x), m(zs[level])));
        }
        level_x.push(xs);
        level_node.push(ids);
    }
    let at = |level: usize, x: f64| -> usize {
        let k = level_x[level]
            .iter()
            .position(|&p| same(p, x))
            .expect("nodul există pe talpă");
        level_node[level][k]
    };
    let mut members = Vec::new();
    let (mut bot_idx, mut mid_idx, mut top_idx) = (Vec::new(), Vec::new(), Vec::new());
    let mut mid_bar_bottom = None;
    for (level, ids) in level_node.iter().enumerate() {
        let (e, g, ar, inr) = if level == 0 {
            (eb, gb, ab, ib)
        } else if level == rows {
            (ec, gc, ac, ic)
        } else {
            (em, gm, am, im)
        };
        for k in 0..ids.len() - 1 {
            let idx = members.len();
            members.push(mem(
                ids[k],
                ids[k + 1],
                e,
                g,
                ar,
                inr,
                5.0 / 6.0,
                (false, false),
            ));
            if level == 0 {
                if same(level_x[0][k + 1], span / 2.0) {
                    mid_bar_bottom = Some(idx);
                }
                bot_idx.push(idx);
            } else if level == rows {
                top_idx.push(idx);
            } else {
                mid_idx.push(idx);
            }
        }
    }
    let l_field = level_x
        .iter()
        .flat_map(|xs| xs.windows(2).map(|w| w[1] - w[0]))
        .fold(0.0, f64::max);
    let level_of = |l: usize| {
        if l == 0 {
            ChordLevel::Bottom
        } else if l == rows {
            ChordLevel::Top
        } else {
            ChordLevel::Mid
        }
    };
    let pinned = spec.joint == VierendeelJoint::Pinned;
    let k_at = |c: ChordLevel| -> Result<Option<f64>, String> {
        let k = match spec.joint {
            VierendeelJoint::Spring { k_r } => Some(k_r),
            VierendeelJoint::Screwed => Some(
                screwed_joint_k_r_at(spec, c)
                    .ok_or("nodurile cu șuruburi au nevoie de datele șuruburilor")?,
            ),
            _ => None,
        };
        if k.is_some_and(|k| k <= 0.0) {
            return Err("rigiditatea nodurilor k_r trebuie să fie pozitivă".into());
        }
        Ok(k)
    };
    // EI = k_r·ℓ [N·mm²] din k_r [kNm/rad]
    let spring_i = |k_r: f64| k_r.min(1e5) * 1e6 * SPRING_LEN * 1000.0 / ep;
    let mut post_idx = Vec::new();
    let mut post_levels = Vec::new();
    for row in 0..rows {
        let (lb, lt) = (level_of(row), level_of(row + 1));
        let (kb, kt) = (k_at(lb)?, k_at(lt)?);
        for &x in &row_xs[row] {
            let (nb_, nt_) = (at(row, x), at(row + 1, x));
            let (z0, z1) = (zs[row], zs[row + 1]);
            let mut i0 = nb_;
            if let Some(k_r) = kb {
                let b1 = nodes.len();
                nodes.push(Node::new(m(x), m(z0 + SPRING_LEN)));
                members.push(mem(
                    nb_,
                    b1,
                    ep,
                    gp,
                    ap * 10.0,
                    spring_i(k_r),
                    0.0,
                    (false, false),
                ));
                i0 = b1;
            }
            let mut i1 = nt_;
            let mut top_spring = None;
            if let Some(k_r) = kt {
                let t1 = nodes.len();
                nodes.push(Node::new(m(x), m(z1 - SPRING_LEN)));
                top_spring = Some((t1, k_r));
                i1 = t1;
            }
            post_idx.push(members.len());
            post_levels.push((lb, lt));
            members.push(mem(i0, i1, ep, gp, ap, ip, 5.0 / 6.0, (pinned, pinned)));
            if let Some((t1, k_r)) = top_spring {
                members.push(mem(
                    t1,
                    nt_,
                    ep,
                    gp,
                    ap * 10.0,
                    spring_i(k_r),
                    0.0,
                    (false, false),
                ));
            }
        }
    }
    let mut diag_idx = Vec::new();
    if let Some(dg) = &spec.diagonals {
        let (ed, gd, ad, id) = props(&dg.member, 1.0);
        for (row, &n) in row_n.iter().enumerate() {
            let xk = |k: usize| k as f64 * span / n as f64;
            for (xb, xt) in diagonal_ends(n, dg.pattern) {
                diag_idx.push(members.len());
                members.push(mem(
                    at(row, xk(xb)),
                    at(row + 1, xk(xt)),
                    ed,
                    gd,
                    ad,
                    id,
                    5.0 / 6.0,
                    (true, true),
                ));
            }
        }
    }
    let mut supports = vec![Support::pinned(at(0, 0.0)), Support::roller(at(0, span))];
    if left > 1e-6 {
        supports.push(Support::roller(at(0, -left)));
    }
    if right > 1e-6 {
        supports.push(Support::roller(at(0, span + right)));
    }
    if pinned && diag_idx.is_empty() {
        // fără rigiditate în noduri tălpile de deasupra ar putea luneca: le blocăm orizontal
        // la un capăt
        for ids in level_node.iter().skip(1) {
            supports.push(Support {
                node: ids[0],
                ux: true,
                uz: false,
                ry: false,
            });
        }
    }
    let frame = Frame {
        nodes,
        members,
        supports,
        segments: 10,
    };
    let lc = LoadCase {
        member_loads: top_idx
            .iter()
            .map(|&i| {
                (
                    i,
                    MemberLoad::uniform(kn_per_m(1.0), LoadDirection::GravityLength),
                )
            })
            .collect(),
        nodal_loads: vec![],
    };
    let r = solve(&frame, &lc).map_err(|e| e.to_string())?;
    let st = |i: &usize| -> Vec<(f64, f64, f64, f64)> {
        r.members[*i]
            .stations
            .iter()
            .map(|s| (in_m(s.x), in_kn(s.n), in_kn(s.v), in_knm(s.m)))
            .collect()
    };
    // săgeata la mijlocul golului, pe talpa de jos
    let deflection = mid_bar_bottom
        .and_then(|i| r.members[i].stations.last())
        .map_or(0.0, |x| -in_mm(x.w));
    let mut post_ends = Vec::new();
    for (&i, &(lb, lt)) in post_idx.iter().zip(&post_levels) {
        let s = &r.members[i].stations;
        if let Some(e) = s.first() {
            post_ends.push((in_kn(e.n), in_kn(e.v), in_knm(e.m), lb));
        }
        if let Some(e) = s.last() {
            post_ends.push((in_kn(e.n), in_kn(e.v), in_knm(e.m), lt));
        }
    }
    Ok(UnitFrame {
        bottom: bot_idx.iter().map(st).collect(),
        mid: mid_idx.iter().map(st).collect(),
        top: top_idx.iter().map(st).collect(),
        posts: post_idx.iter().map(st).collect(),
        post_ends,
        diagonals: diag_idx.iter().map(st).collect(),
        deflection,
        l_field,
    })
}

/// Stațiile unui grup de bare, pe acțiuni: forțele unitare × q_a (cu împărțirea pe straturi).
fn group_stations(
    group: &[Vec<(f64, f64, f64, f64)>],
    q: &[f64],
    layers: f64,
    in_plane_z: bool,
) -> Vec<(f64, Vec<DesignForces>)> {
    let mut out = Vec::new();
    for bar in group {
        for &(x, n, vv, mm) in bar {
            let per: Vec<DesignForces> = q
                .iter()
                .map(|qa| {
                    let (n, vv, mm) = (n * qa / layers, vv * qa / layers, mm * qa / layers);
                    if in_plane_z {
                        DesignForces {
                            n: kn(n),
                            m_z: knm(mm),
                            v_y: kn(vv),
                            ..Default::default()
                        }
                    } else {
                        DesignForces {
                            n: kn(n),
                            m_y: knm(mm),
                            v_z: kn(vv),
                            ..Default::default()
                        }
                    }
                })
                .collect();
            out.push((x, per));
        }
    }
    out
}

/// Calculul grinzii Vierendeel de deschidere `span` [m] sub încărcarea uniformă de pe talpa de
/// sus `q` [kN/m, pe acțiuni].
pub fn analyze_vierendeel(
    spec: &VierendeelSpec,
    span: f64,
    q: &[f64],
    combos: &[Combination],
) -> Result<VierendeelResult, String> {
    if spec.depth <= 0.0 || span <= 0.0 {
        return Err("buiandrugul Vierendeel are nevoie de deschidere și înălțime pozitive".into());
    }
    let n = spec.panels.max(1);
    let a = span / n as f64;
    let u = unit_frame(spec, span)?;
    let depths = spec.row_depths();
    let rows = depths.len();
    let h_post = depths.iter().copied().fold(0.0, f64::max);
    let chord_member = |md: &MemberDesign, l: f64| {
        let mut c = md.clone();
        c.stability = Stability {
            l_ef_y: Some(m(l)),
            l_ef_z: Some(m(l)),
            l_ef_ltb: None,
            ..Default::default()
        };
        c.bearing = None;
        c
    };
    let mut post_m = spec.post.clone();
    post_m.stability = Stability {
        l_ef_y: Some(m(h_post)),
        l_ef_z: Some(m(h_post)),
        l_ef_ltb: None,
        ..Default::default()
    };
    post_m.bearing = None;
    let joint_desc = match spec.joint {
        VierendeelJoint::Rigid => "noduri rigide".to_string(),
        VierendeelJoint::Pinned => "noduri articulate".to_string(),
        VierendeelJoint::Spring { k_r } => format!("noduri semi-rigide, k_r = {k_r:.0} kNm/rad"),
        VierendeelJoint::Screwed => format!(
            "noduri semi-rigide din șuruburi, k_r = {:.0} kNm/rad",
            screwed_joint_k_r(spec).unwrap_or(0.0)
        ),
    };
    let lay = |layers: usize| {
        if layers > 1 {
            format!(", {layers} straturi neîncleiate (1/{layers} din eforturi pe strat)")
        } else {
            String::new()
        }
    };
    let (ext_l, ext_r) = spec
        .over_modules
        .map_or((0.0, 0.0), |o| (o.left.max(0.0), o.right.max(0.0)));
    let l_field = u.l_field;
    let over = if ext_l > 1e-6 || ext_r > 1e-6 {
        format!(
            "; continuă peste module ({ext_l:.2} m stânga, {ext_r:.2} m dreapta), reazemă pe montanții lor"
        )
    } else {
        String::new()
    };
    let row_n = spec.row_panels();
    let stacked = if rows > 1 {
        let per_row = if row_n.iter().all(|&k| k == n) {
            String::new()
        } else {
            format!(
                ", câmpuri pe rânduri {}",
                row_n
                    .iter()
                    .map(|k| k.to_string())
                    .collect::<Vec<_>>()
                    .join(" / ")
            )
        };
        format!(
            "; {rows} rânduri de module suprapuse ({} m între axele tălpilor{per_row})",
            depths
                .iter()
                .map(|d| format!("{d:.2}"))
                .collect::<Vec<_>>()
                .join(" + ")
        )
    } else {
        String::new()
    };
    let (lt, lb, lm) = (spec.top_layers(), spec.bottom_layers(), spec.mid_layers());
    let top_chord = envelope(
        "Talpa de sus a buiandrugului Vierendeel".into(),
        format!(
            "continuă pe {span:.2} m, {n} câmpuri de {a:.2} m, flambaj pe câmp{}; {joint_desc}{over}{stacked}",
            lay(lt)
        ),
        &chord_member(&spec.chord, l_field),
        combos,
        &group_stations(&u.top, q, lt as f64, false),
    );
    let bottom_chord = envelope(
        "Talpa de jos a buiandrugului Vierendeel".into(),
        if over.is_empty() {
            format!(
                "continuă, simplu rezemată la capete pe {span:.2} m{}",
                lay(lb)
            )
        } else {
            format!("continuă pe {span:.2} m{}{over}", lay(lb))
        },
        &chord_member(spec.bottom_chord.as_ref().unwrap_or(&spec.chord), l_field),
        combos,
        &group_stations(&u.bottom, q, lb as f64, false),
    );
    let mid_chords = (!u.mid.is_empty()).then(|| {
        envelope(
            "Tălpile dintre rândurile buiandrugului Vierendeel".into(),
            format!(
                "{} tălpi comune între rânduri (talpa modulului de jos + a celui de sus), continue pe {span:.2} m{}",
                rows - 1,
                lay(lm)
            ),
            &chord_member(&spec.chord, l_field),
            combos,
            &group_stations(&u.mid, q, lm as f64, false),
        )
    });
    let posts = envelope(
        "Montanții buiandrugului Vierendeel".into(),
        format!(
            "{} montanți{}, h = {h_post:.2} m; încovoiere în planul peretelui din cadrul Vierendeel",
            u.posts.len(),
            if rows > 1 { String::new() } else { format!(" la {a:.2} m") },
        ),
        &post_m,
        combos,
        &group_stations(&u.posts, q, 1.0, true),
    );

    let (diagonals, diagonal_joint) = match &spec.diagonals {
        Some(dg) if !u.diagonals.is_empty() => {
            // cea mai lungă diagonală dintre rânduri
            let (da, dd) = spec
                .row_panels()
                .iter()
                .zip(&depths)
                .map(|(&k, &d)| (span / k as f64, d))
                .max_by(|x, y| x.0.hypot(x.1).total_cmp(&y.0.hypot(y.1)))
                .unwrap_or((a, spec.depth));
            let (dm, dj) = diagonal_checks(spec, dg, da, dd, q, combos, &u.diagonals);
            (Some(dm), Some(dj))
        }
        _ => (None, None),
    };

    // nodul cel mai solicitat (după moment, apoi după întindere)
    let mut best: Option<VierendeelJointResult> = None;
    for c in combos {
        let qd: f64 = c.factors.iter().zip(q).map(|(f, x)| f * x).sum();
        for &(nn, vv, mm, lvl) in &u.post_ends {
            let (nd, vd, md) = (nn * qd, vv * qd, mm * qd);
            let checks = joint_checks(spec, c, nd, md, spec.screw_head_thickness(lvl));
            let ut = checks.iter().map(|x| x.utilization).fold(0.0, f64::max);
            let key = if spec.screws.is_some() { ut } else { md.abs() };
            let cur = best.as_ref().map(|b| {
                if spec.screws.is_some() {
                    b.max_utilization
                } else {
                    b.m.abs()
                }
            });
            if cur.is_none_or(|b| key > b) {
                best = Some(VierendeelJointResult {
                    combination: c.name.clone(),
                    m: md,
                    n: nd,
                    v: vd,
                    checks,
                    max_utilization: ut,
                });
            }
        }
    }
    let joint = best.unwrap_or(VierendeelJointResult {
        combination: String::new(),
        m: 0.0,
        n: 0.0,
        v: 0.0,
        checks: vec![],
        max_utilization: 0.0,
    });
    let max_utilization = [
        top_chord.max_utilization,
        bottom_chord.max_utilization,
        mid_chords.as_ref().map_or(0.0, |x| x.max_utilization),
        posts.max_utilization,
        joint.max_utilization,
        diagonals.as_ref().map_or(0.0, |d| d.max_utilization),
        diagonal_joint
            .as_ref()
            .map_or(0.0, |j| j.report.max_utilization),
    ]
    .into_iter()
    .fold(0.0, f64::max);
    let k_r = match spec.joint {
        VierendeelJoint::Spring { k_r } => Some(k_r),
        VierendeelJoint::Screwed => screwed_joint_k_r(spec),
        _ => None,
    };
    Ok(VierendeelResult {
        span,
        k_r,
        depth: spec.total_depth(),
        rows,
        panels: n,
        deflection: q.iter().map(|x| u.deflection * x).collect(),
        top_chord,
        bottom_chord,
        mid_chords,
        posts,
        joint,
        diagonals,
        diagonal_joint,
        max_utilization,
    })
}

/// Diagonala cea mai solicitată (întindere / compresiune, flambaj pe toată lungimea) și
/// prinderea ei cu șuruburi în montant.
fn diagonal_checks(
    spec: &VierendeelSpec,
    dg: &VierendeelDiagonals,
    a: f64,
    depth: f64,
    q: &[f64],
    combos: &[Combination],
    bars: &[Vec<(f64, f64, f64, f64)>],
) -> (WallMemberResult, RoofJointResult) {
    // cea mai lungă diagonală (rândul cel mai înalt)
    let len = a.hypot(depth);
    let alpha = depth.atan2(a).to_degrees();
    let mut dm = dg.member.clone();
    dm.stability = Stability {
        l_ef_y: Some(m(len)),
        l_ef_z: Some(m(len)),
        l_ef_ltb: None,
        ..Default::default()
    };
    dm.bearing = None;
    let (b, h) = (in_mm(dg.member.section.b), in_mm(dg.member.section.h));
    let pat = match dg.pattern {
        DiagonalPattern::Pratt => "Pratt, coboară spre mijloc",
        DiagonalPattern::Howe => "Howe, urcă spre mijloc",
    };
    let member = envelope(
        "Diagonalele buiandrugului".into(),
        format!(
            "{}×{} mm, {} diagonale ({pat}), L = {len:.2} m la {alpha:.0}°; articulate la capete, \
             flambaj pe toată lungimea",
            b,
            h,
            bars.len()
        ),
        &dm,
        combos,
        &group_stations(bars, q, 1.0, false),
    );
    // forța axială unitară cea mai mare (în valoare absolută), pe diagonala determinantă
    let n_unit = bars
        .iter()
        .filter_map(|b| b.first().map(|x| x.1))
        .max_by(|x, y| x.abs().total_cmp(&y.abs()))
        .unwrap_or(0.0);
    let rho = wc_common::units::in_kg_m3(dg.member.material.props().rho_k);
    let min = wc_connections::spacing::min_spacing(&dg.fastener, rho, 0.0, false);
    let a2 = min.a2.max(h / 3.0);
    let rows = if dg.count >= 2 && h >= a2 + 2.0 * min.a4_t {
        2
    } else {
        1
    };
    let js = JointSpec {
        joint: JointType::TimberSingle,
        fastener: dg.fastener,
        member1: JointMember {
            material: dg.member.material,
            t: b,
            h,
        },
        member2: Some(JointMember {
            material: spec.post.material,
            t: in_mm(spec.post.section.h),
            h: in_mm(spec.post.section.b),
        }),
        angle_deg: 90.0 - alpha,
        both_faces: false,
        rows,
        per_row: dg.count.max(1).div_ceil(rows),
        a1: min.a1,
        a2,
        a3: min.a3_t,
        service_class: dg.member.service_class,
        seismic: false,
        member2_end: true,
        skip_spacing: false,
        strap: None,
    };
    let cases: Vec<JointCase> = combos
        .iter()
        .map(|c| {
            let qd: f64 = c.factors.iter().zip(q).map(|(f, x)| f * x).sum();
            JointCase {
                name: c.name.clone(),
                duration: c.duration,
                seismic: c.kind == wc_actions::CombinationKind::UlsSeismic,
                n: n_unit * qd,
                v: 0.0,
                m: 0.0,
                f_ax: 0.0,
            }
        })
        .filter(|c| c.n.abs() > 1e-9)
        .collect();
    let mut report = check_joint(&js, &cases);
    // distanțele la margini în lățimea montantului (în planul peretelui): cel puțin un șir de
    // tije trebuie să încapă între marginea solicitată și cea nesolicitată
    let post_b = in_mm(spec.post.section.b);
    let rho_p = wc_common::units::in_kg_m3(spec.post.material.props().rho_k);
    let mp = wc_connections::spacing::min_spacing(&dg.fastener, rho_p, 90.0 - alpha, false);
    let need = mp.a4_t + mp.a4_c;
    let u_edge = if post_b > 0.0 {
        need / post_b
    } else {
        f64::INFINITY
    };
    report.geometry.push(CheckResult {
        reference: format!("{} · montantul (piesa 2)", mp.table),
        title: "Distanțele la margini în lățimea montantului: a4,t + a4,c ≤ b".into(),
        utilization: u_edge,
        values: vec![
            v("a4,t", mp.a4_t, "mm"),
            v("a4,c", mp.a4_c, "mm"),
            v("b montant", post_b, "mm"),
        ],
    });
    report.max_utilization = report.max_utilization.max(u_edge);
    (
        member,
        RoofJointResult {
            name: "Prinderea diagonalei de buiandrug".into(),
            description: format!(
                "diagonală de lemn prinsă cu {} șuruburi în montant la fiecare capăt, la {:.0}° \
                 față de fibrele montantului",
                dg.count,
                90.0 - alpha
            ),
            spec: js,
            report,
        },
    )
}

pub(crate) fn joint_checks(
    spec: &VierendeelSpec,
    c: &Combination,
    n: f64,
    mo: f64,
    t_head: f64,
) -> Vec<CheckResult> {
    let Some(sc) = &spec.screws else {
        return vec![];
    };
    if spec.joint == VierendeelJoint::Pinned {
        return vec![];
    }
    let per_row = sc.per_row.max(1) as f64;
    let z = sc.lever.max(1.0) / 1000.0;
    let f_ax = (mo.abs() / z + n.max(0.0) / 2.0) / per_row;
    let t_pen = (sc.fastener.length - t_head).max(0.0);
    let rho = |md: &MemberDesign| wc_common::units::in_kg_m3(md.material.props().rho_k);
    let cap = axial_capacity(
        &sc.fastener,
        rho(&spec.post),
        rho(&spec.chord),
        t_pen,
        t_head,
        0.0,
        wc_common::units::in_n_mm2(spec.post.material.props().f_c90_k),
    );
    let kmod = k_mod(
        spec.post.material.kind(),
        spec.post.service_class,
        c.duration,
    );
    let rd = (kmod * cap.f_ax_rk / GAMMA_M_CONNECTIONS).min(cap.steel_rd) / 1000.0;
    vec![CheckResult {
        reference: format!(
            "{} · axial în capul montantului (fibre ∥ axa șurubului)",
            cap.reference
        ),
        title: "Șuruburile nodului montant–talpă: F_ax = (|M|/z + N⁺/2)/n ≤ F_ax,Rd".into(),
        utilization: if rd > 0.0 { f_ax / rd } else { f64::INFINITY },
        values: vec![
            v("M_Ed", mo.abs(), "kNm"),
            v("N_Ed", n, "kN"),
            v("z", sc.lever, "mm"),
            v("n/rând", per_row, ""),
            v("F_ax,Ed", f_ax, "kN"),
            v("F_ax,Rd", rd, "kN"),
            v("pătrundere", t_pen, "mm"),
        ],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::tests::md_sc1 as md;
    use wc_actions::{combinations, ActionKind};
    use wc_connections::FastenerKind;

    fn spec(joint: VierendeelJoint) -> VierendeelSpec {
        VierendeelSpec {
            depth: 0.9,
            panels: 4,
            chord: md(100.0, 50.0),
            chord_layers: 2,
            post: md(100.0, 100.0),
            joint,
            screws: Some(VierendeelScrews {
                fastener: Fastener::new(FastenerKind::Screw, 8.0, 200.0, 800.0),
                per_row: 2,
                lever: 60.0,
            }),
            diagonals: None,
            bottom_chord: None,
            over_modules: None,
            upper_rows: vec![],
            bottom_chord_layers: None,
            mid_chord_layers: None,
        }
    }

    fn run(joint: VierendeelJoint) -> VierendeelResult {
        let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
        let combos = combinations::uls_fundamental(&actions);
        analyze_vierendeel(&spec(joint), 2.4, &[5.0], &combos).unwrap()
    }

    #[test]
    fn pinned_joints_split_load_between_chords() {
        // articulat: cele două tălpi (aceeași rigiditate) se încovoaie la fel, câte q·L²/16
        let r = run(VierendeelJoint::Pinned);
        let m_tot = 1.35 * 5.0 * 2.4 * 2.4 / 8.0;
        let m_top = in_knm(r.top_chord.forces.m_y).abs() * 2.0;
        let m_bot = in_knm(r.bottom_chord.forces.m_y).abs() * 2.0;
        assert!(
            (m_top + m_bot - m_tot).abs() / m_tot < 0.05,
            "{m_top} {m_bot} {m_tot}"
        );
        assert!(r.joint.checks.is_empty());
    }

    #[test]
    fn rigid_joints_carry_load_by_frame_action() {
        let p = run(VierendeelJoint::Pinned);
        let r = run(VierendeelJoint::Rigid);
        let s = run(VierendeelJoint::Spring { k_r: 50.0 });
        // nodurile rigide reduc săgeata și momentele din tălpi; arcul e între cele două
        assert!(r.deflection[0] < s.deflection[0] && s.deflection[0] < p.deflection[0]);
        assert!(r.deflection[0] > 0.0);
        assert!(in_knm(r.top_chord.forces.m_y).abs() < in_knm(p.top_chord.forces.m_y).abs());
        // tălpile iau forțe axiale (cuplul), montanții moment
        assert!(in_kn(r.top_chord.forces.n) < 0.0 || in_kn(r.bottom_chord.forces.n) > 0.0);
        assert!(r.joint.m.abs() > 0.0 && !r.joint.checks.is_empty());
    }

    #[test]
    fn very_stiff_spring_matches_rigid() {
        let r = run(VierendeelJoint::Rigid);
        let s = run(VierendeelJoint::Spring { k_r: 1e4 });
        assert!((r.deflection[0] - s.deflection[0]).abs() / r.deflection[0] < 0.02);
    }
    #[test]
    fn screwed_joint_stiffness() {
        let sp = spec(VierendeelJoint::Screwed);
        // Ø8×200, talpa 2×50: pătrundere 100, ℓef = min(120, 100) − 8 = 92 mm
        let k = 25.0 * 8.0 * 92.0 * 2.0 / 3.0;
        let exp = 2.0 * 2.0 * k * 30.0 * 30.0 / 1e6;
        assert!((screwed_joint_k_r(&sp).unwrap() - exp).abs() < 1e-9);
        let r = run(VierendeelJoint::Screwed);
        assert!((r.k_r.unwrap() - exp).abs() < 1e-9);
    }

    #[test]
    fn diagonals_turn_it_into_a_truss() {
        let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
        let combos = combinations::uls_fundamental(&actions);
        let mut sp = spec(VierendeelJoint::Screwed);
        let plain = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        sp.diagonals = Some(VierendeelDiagonals {
            member: md(50.0, 100.0),
            pattern: DiagonalPattern::Pratt,
            fastener: Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
            count: 4,
        });
        let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert!(r.deflection[0] < plain.deflection[0] / 2.0);
        assert!(r.joint.m.abs() < plain.joint.m.abs() / 2.0);
        // Pratt: diagonalele marginale întinse; forța ≈ V/sin α cu V = q·L/2 − reacțiunea câmpului
        let d = r.diagonals.as_ref().unwrap();
        assert!(in_kn(d.forces.n) > 0.0, "{}", in_kn(d.forces.n));
        let a = 0.6_f64;
        let sin_a = 0.9 / a.hypot(0.9);
        let v = 1.35 * 5.0 * (2.4 / 2.0 - a / 2.0);
        assert!(in_kn(d.forces.n) < v / sin_a * 1.1);
        assert!(r.diagonal_joint.is_some());
        // Howe: comprimate
        if let Some(dg) = &mut sp.diagonals {
            dg.pattern = DiagonalPattern::Howe;
        }
        let h = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert!(in_kn(h.diagonals.unwrap().forces.n) < 0.0);
        // număr impar de câmpuri: cel din mijloc fără diagonală
        assert_eq!(
            diagonal_ends(3, DiagonalPattern::Pratt),
            vec![(1, 0), (2, 3)]
        );
    }

    #[test]
    fn chords_over_the_modules() {
        let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
        let combos = combinations::uls_fundamental(&actions);
        let mut sp = spec(VierendeelJoint::Rigid);
        let plain = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        sp.over_modules = Some(OverModules {
            left: 0.8,
            right: 0.6,
        });
        let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        // continuitatea peste reazemele de lângă gol scade săgeata din mijloc
        assert!(
            r.deflection[0] < plain.deflection[0],
            "{} {}",
            r.deflection[0],
            plain.deflection[0]
        );
        assert!(r.deflection[0] > 0.0);
        // montanți și la capetele modulelor
        assert!(
            r.posts.description.starts_with("7 montanți"),
            "{}",
            r.posts.description
        );
        assert!(r.top_chord.description.contains("peste module"));
    }

    #[test]
    fn diagonal_screws_must_fit_in_the_post_width() {
        let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
        let combos = combinations::uls_fundamental(&actions);
        let mut sp = spec(VierendeelJoint::Screwed);
        sp.diagonals = Some(VierendeelDiagonals {
            member: md(50.0, 150.0),
            pattern: DiagonalPattern::Howe,
            fastener: Fastener::new(FastenerKind::Screw, 8.0, 160.0, 800.0),
            count: 4,
        });
        sp.post = md(50.0, 150.0);
        let thin = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        let edge = |r: &VierendeelResult| {
            r.diagonal_joint
                .as_ref()
                .unwrap()
                .report
                .geometry
                .iter()
                .find(|c| c.title.contains("lățimea montantului"))
                .unwrap()
                .utilization
        };
        assert!(edge(&thin) > 1.0, "{}", edge(&thin));
        sp.post = md(100.0, 150.0);
        if let Some(dg) = &mut sp.diagonals {
            dg.fastener.predrilled = true;
        }
        let wide = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert!(edge(&wide) <= 1.0, "{}", edge(&wide));
    }

    #[test]
    fn stacked_rows_share_a_middle_chord() {
        let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
        let combos = combinations::uls_fundamental(&actions);
        let one = analyze_vierendeel(&spec(VierendeelJoint::Rigid), 2.4, &[5.0], &combos).unwrap();
        assert_eq!(one.rows, 1);
        assert!(one.mid_chords.is_none());
        // aceeași înălțime totală, împărțită în două rânduri: montanți mai scurți + o talpă în
        // plus → mai rigid
        let mut sp = spec(VierendeelJoint::Rigid);
        sp.depth = 0.45;
        sp.upper_rows = vec![VierendeelRow::new(0.45)];
        let two = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert_eq!(two.rows, 2);
        assert!((two.depth - 0.9).abs() < 1e-9);
        assert!(two.deflection[0] < one.deflection[0] && two.deflection[0] > 0.0);
        let mid = two.mid_chords.as_ref().unwrap();
        assert!(
            mid.description.contains("4 straturi"),
            "{}",
            mid.description
        );
        assert!(two.posts.description.starts_with("10 montanți"));
        // două rânduri de câte 0.9 m: săgeata aproape la jumătate (la Vierendeel domină
        // încovoierea locală a tălpilor pe câmp, nu înălțimea totală)
        sp.depth = 0.9;
        sp.upper_rows = vec![VierendeelRow::new(0.9)];
        let tall = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert!(
            tall.deflection[0] < one.deflection[0] * 0.6,
            "{} {} {}",
            tall.deflection[0],
            two.deflection[0],
            one.deflection[0]
        );
        assert!(tall.top_chord.description.contains("2 rânduri"));
        // cu noduri articulate cadrul rămâne stabil (tălpile blocate orizontal la un capăt)
        sp.joint = VierendeelJoint::Pinned;
        let p = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        // trei tălpi egale ca rigiditate pe strat: momentul total q·L²/8 se împarte între ele
        let m_tot = 1.35 * 5.0 * 2.4 * 2.4 / 8.0;
        let per_layer = |r: &WallMemberResult| in_knm(r.forces.m_y).abs();
        let sum = per_layer(&p.top_chord) * 2.0
            + per_layer(&p.bottom_chord) * 2.0
            + per_layer(p.mid_chords.as_ref().unwrap()) * 4.0;
        assert!((sum - m_tot).abs() / m_tot < 0.05, "{sum} {m_tot}");
    }

    #[test]
    fn chord_layers_set_separately() {
        let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
        let combos = combinations::uls_fundamental(&actions);
        let mut sp = spec(VierendeelJoint::Screwed);
        sp.chord_layers = 1;
        let single = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        sp.bottom_chord_layers = Some(2);
        let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert!(r.bottom_chord.description.contains("2 straturi"));
        assert!(!r.top_chord.description.contains("straturi"));
        assert!(r.deflection[0] < single.deflection[0]);
        assert!(r.bottom_chord.max_utilization < single.bottom_chord.max_utilization);
        // talpa dintre rânduri: șuruburile fiecărui rând trec doar prin talpa propriului modul
        sp.mid_chord_layers = Some(2);
        assert_eq!(sp.screw_head_thickness(ChordLevel::Mid), 50.0);
        assert_eq!(sp.screw_head_thickness(ChordLevel::Bottom), 100.0);
        assert_eq!(sp.screw_head_thickness(ChordLevel::Top), 50.0);
        assert_eq!(sp.mid_layers(), 2);
        sp.mid_chord_layers = None;
        assert_eq!(sp.mid_layers(), 3);
    }

    #[test]
    fn rows_with_their_own_post_spacing() {
        let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
        let combos = combinations::uls_fundamental(&actions);
        let mut sp = spec(VierendeelJoint::Screwed);
        sp.depth = 0.45;
        sp.upper_rows = vec![VierendeelRow::new(0.4)];
        let same = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        // rândul de sus cu 5 câmpuri (montanți pe alte verticale decât cei 4 de jos)
        sp.upper_rows[0].panels = Some(5);
        let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert!(
            r.posts.description.starts_with("11 montanți"),
            "{}",
            r.posts.description
        );
        assert!(r.top_chord.description.contains("4 / 5"));
        assert!(r.deflection[0] > 0.0);
        // un montant în plus în rândul de sus: puțin mai rigid
        assert!(
            r.deflection[0] < same.deflection[0] * 1.05,
            "{} {}",
            r.deflection[0],
            same.deflection[0]
        );
        // număr impar de câmpuri jos: săgeata tot la mijlocul golului
        sp.panels = 3;
        sp.upper_rows[0].panels = None;
        let odd = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
        assert!(odd.deflection[0] > 0.0);
    }
}
