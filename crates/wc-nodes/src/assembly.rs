//! Piesă metalică liberă (editorul de plăci 3D): plăci plane oarecare în spațiu, sudate între ele,
//! piese de lemn prinse cu tije prin plăci, ancore în beton sub o placă.
//!
//! Modelul:
//! - piesa metalică (toate plăcile sudate) e un corp rigid fix; fiecare piesă de lemn e un corp
//!   rigid cu 6 grade de libertate, încărcat cu eforturile ei în punctul de referință;
//! - fiecare tijă e un arc între piesă și placă: Ku = 2/3·Kser pe plan în planul plăcii
//!   (elasto-plastic, plafonat la Fv,Rd pentru modurile ductile) și o rigiditate axială în lungul
//!   tijei; capătul unei piese care apasă pe o placă e un contact doar la compresiune;
//! - forțele din tije și contacte încarcă plăcile; fiecare placă își duce forțele (cu ale plăcilor
//!   sudate pe ea) prin sudura de pe placa-părinte, până la placa-rădăcină;
//! - placa-rădăcină cu ancore stă pe beton: corp rigid pe resorturi de beton (doar compresiune,
//!   pe aria efectivă EN 1993-1-8 6.2.5) și ancore (doar întindere).
//!
//! Unități în interior: N, mm, Nmm. La granița JSON: kN, kNm, mm.

use serde::{Deserialize, Serialize};
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_connections::axial::{axial_capacity, GAMMA_M2};
use wc_connections::fastener::{Fastener, FastenerKind};
use wc_connections::joint::{fastener_shear, JointMember, JointSpec, JointType};
use wc_connections::slip::k_ser;
use wc_connections::spacing::{k_ef, min_spacing};
use wc_materials::coefficients::{gamma_m, k_mod, GAMMA_M_CONNECTIONS};
use wc_materials::StrengthClass;

use crate::anchors::{check_group, GroupLoad};
use crate::brittle::{block_shear, splitting};
use crate::geometry::{area, inside, P2};
use crate::node::{closest_pair, hole_steel, opposite_check};
use crate::rest::{contact, Contact};
use crate::shoe::{Anchors, Hole3, Plate3, PlateItem};
use crate::solver::solve_dense;
use crate::steel::{bearing_c, f_jd, fillet_rd, l_eff_row, t_stub, GAMMA_M0};
use crate::v3::*;

mod shellfe;
mod timberfe;

fn default_weld() -> f64 {
    4.0
}
fn default_length() -> f64 {
    600.0
}

/// O placă plană: fața din mijloc e planul (origine, u, v); conturul în coordonatele (u, v).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmPlate {
    pub name: String,
    pub t: f64,
    pub origin: V3,
    pub u: V3,
    pub v: V3,
    pub outline: Vec<P2>,
    /// Placa pe care e sudată (lipsă = placă-rădăcină)
    #[serde(default)]
    pub parent: Option<usize>,
    /// Grosimea sudurii de colț a [mm] (cordon pe ambele fețe la plăcile perpendiculare)
    #[serde(default = "default_weld")]
    pub weld_a: f64,
}

/// O piesă de lemn: capătul (centrul feței de capăt) în `origin`, axa `axis` dinspre nod spre
/// piesă, înălțimea h în direcția `up`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmMember {
    pub name: String,
    pub material: StrengthClass,
    pub b: f64,
    pub h: f64,
    pub origin: V3,
    pub axis: V3,
    pub up: V3,
    /// Lungimea desenată [mm]
    #[serde(default = "default_length")]
    pub length: f64,
    /// Piesa trece prin nod (fără capăt în nod)
    #[serde(default)]
    pub continuous: bool,
}

/// Alcătuirea unui grup de tije față de piesă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AsmLayout {
    /// Placa pe o față a piesei, o tăietură (holzșuruburi, cuie; buloane cu piuliță)
    Single,
    /// Bulon / dorn prin piesă și prin două plăci, câte una pe fiecare față (două tăieri)
    Through { plate2: usize },
    /// Placa în fanta piesei (două tăieri)
    Slot,
}

/// Un grup de tije între o placă și o piesă; pozițiile în coordonatele plăcii.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmGroup {
    pub plate: usize,
    pub member: usize,
    pub fastener: Fastener,
    pub layout: AsmLayout,
    pub points: Vec<P2>,
    /// Găuri decalate (plăcuță perforată): distanța dintre tije după elipsa a1, a2, nu separat pe
    /// rând și între rânduri
    #[serde(default)]
    pub staggered: bool,
}

/// Capătul piesei apasă pe placă (contact doar la compresiune).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AsmContact {
    pub member: usize,
    pub plate: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblySpec {
    pub plates: Vec<AsmPlate>,
    pub members: Vec<AsmMember>,
    #[serde(default)]
    pub groups: Vec<AsmGroup>,
    #[serde(default)]
    pub contacts: Vec<AsmContact>,
    /// Ancorele, sub placa `anchor_plate` (pozițiile în coordonatele ei); normala plăcii arată
    /// dinspre beton spre piesă
    #[serde(default)]
    pub anchors: Option<Anchors>,
    #[serde(default)]
    pub anchor_plate: usize,
    #[serde(default = "crate::defaults::fy")]
    pub f_y: f64,
    #[serde(default = "crate::defaults::fu")]
    pub f_u: f64,
    pub service_class: ServiceClass,
    #[serde(default = "wc_common::defaults::yes")]
    pub plastic: bool,
    #[serde(default = "crate::defaults::slip")]
    pub slip_limit: f64,
    /// Plăcile în element finit (shell: membrană + încovoiere), legate prin suduri; altfel
    /// piesa metalică e un corp rigid
    #[serde(default = "wc_common::defaults::yes")]
    pub fe: bool,
    /// Lemnul din zona tijelor în element finit (ortotrop, în plan)
    #[serde(default = "wc_common::defaults::yes")]
    pub fe_timber: bool,
    /// Piesa-reazem: e ținută fix și preia eforturile neechilibrate; piesa metalică devine
    /// liberă (nod de fermă / șarpantă). Lipsă = piesa metalică e fixă sau stă pe ancore.
    #[serde(default)]
    pub support: Option<usize>,
    /// Grinda care stă pe stâlp (din nod): apăsarea trece prin contact
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<Contact>,
    /// Când se verifică distanțele minime ale tijelor (EC5 Tabel 8.2–8.6)
    #[serde(default)]
    pub spacing: SpacingCheck,
    /// Plăcile FE elastic-perfect plastice (altfel elastice)
    #[serde(default = "wc_common::defaults::yes")]
    pub plate_plastic: bool,
    /// Flambajul local al plăcilor FE (analiză liniară de flambaj)
    #[serde(default = "wc_common::defaults::yes")]
    pub plate_buckling: bool,
    /// Rafinare adaptivă: plăcile cu eroarea estimată (ZZ) peste 15% se recalculează cu ochiul
    /// înjumătățit (de cel mult două ori)
    #[serde(default)]
    pub fe_adaptive: bool,
}

/// Verificarea distanțelor minime: depinde de unghiul forței, deci se face pe fiecare ipoteză.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpacingCheck {
    /// În toate ipotezele
    #[default]
    All,
    /// Doar unde grupul e încărcat semnificativ (tija cea mai solicitată ≥ 10% din Fv,Rd)
    Loaded,
    /// Nu se verifică (le verifică inginerul)
    Off,
}

/// Rețeaua FE a unei piese de lemn, pentru desen (nodurile în planul de mijloc).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimberMesh3 {
    pub member: usize,
    pub nodes: Vec<V3>,
    pub tris: Vec<[usize; 3]>,
    pub normal: V3,
    pub t: f64,
}

/// Eforturile pe care o piesă le transmite nodului, în capătul ei: N în lungul axei (< 0
/// compresiune), V după `up`, Vb după b = axa × up, M în jurul lui b, Mb în jurul lui up
/// [kN, kNm].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct AsmForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v: f64,
    #[serde(default)]
    pub vb: f64,
    #[serde(default)]
    pub m: f64,
    #[serde(default)]
    pub mb: f64,
    /// Apăsarea prin contact (vezi [`crate::MemberForces::p`]) [kN]
    #[serde(default, skip_serializing_if = "crate::node::zero")]
    pub p: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmCase {
    pub name: String,
    pub duration: LoadDuration,
    pub forces: Vec<AsmForces>,
}

/// Rezultatul unei tije [kN].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmFastenerResult {
    pub group: usize,
    pub f_lat: f64,
    pub f_ax: f64,
    pub rd: f64,
    pub alpha: f64,
    pub utilization: f64,
    pub plastic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    pub groups: Vec<(String, Vec<CheckResult>)>,
    pub fasteners: Vec<AsmFastenerResult>,
    /// Reacțiunea totală pe plăcile-rădăcină: Fx, Fy, Fz [kN], Mx, My, Mz [kNm] (în origine)
    pub reaction: [f64; 6],
    /// Presiunea pe beton în punctele ariei efective [N/mm²] (pentru desen)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bearing: Vec<(P2, f64)>,
    pub converged: bool,
    pub mechanism: bool,
    pub utilization: f64,
    /// Tensiunea von Mises pe triunghiurile fiecărei plăci (FE) [N/mm²]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_vm: Vec<Vec<f64>>,
    /// Utilizarea lemnului pe triunghiurile fiecărei rețele (în ordinea `timber` din raport)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timber_util: Vec<Vec<f64>>,
    /// Deplasările nodurilor plăcilor FE [mm] (pentru forma deformată)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_u: Vec<Vec<V3>>,
    /// Mișcarea fiecărei piese de lemn: translația [mm] și rotirea [rad] în capătul ei
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_q: Vec<[f64; 6]>,
    /// Deplasările FE ale oțelului (interne, pentru iterația plastică)
    #[serde(skip)]
    pub(crate) fe_u: Vec<f64>,
    /// Factorii secanți ai triunghiurilor după curgere (gol = elastic)
    #[serde(skip)]
    pub(crate) fe_ef: Vec<Vec<f64>>,
    /// Multiplicatorul critic de flambaj local al plăcilor (LBA), dacă s-a calculat
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha_cr: Option<f64>,
    /// Forma de flambaj (deplasările nodurilor plăcilor, normalizate la 1)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_buckle: Vec<Vec<V3>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyReport {
    pub plates: Vec<Plate3>,
    pub holes: Vec<Hole3>,
    /// Colțurile cutiei fiecărei piese de lemn
    pub members: Vec<Vec<V3>>,
    /// Cordoanele de sudură (capetele)
    pub welds: Vec<[V3; 2]>,
    pub items: Vec<PlateItem>,
    pub mass: f64,
    pub geometry: Vec<CheckResult>,
    pub cases: Vec<AsmCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
    /// Rețelele FE ale plăcilor (goale pentru plăcile rigide/fixe)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meshes: Vec<crate::fe::PlateMesh>,
    /// Rețelele FE ale pieselor de lemn
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timber: Vec<TimberMesh3>,
}

/// Câte ipoteze își păstrează câmpurile FE în raport.
const FIELD_CASES: usize = 12;

fn round4(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let m = 10f64.powi(3 - x.abs().log10().floor() as i32);
    (x * m).round() / m
}

fn ratio(e: f64, r: f64) -> f64 {
    if r > 0.0 {
        e / r
    } else if e > 1e-9 {
        f64::INFINITY
    } else {
        0.0
    }
}

/// Distanța de la un punct la un segment (2D).
fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
}

/// Distanța de la un punct din interior la conturul poligonului.
fn edge_dist(poly: &[P2], p: P2) -> f64 {
    (0..poly.len())
        .map(|i| seg_dist(p, poly[i], poly[(i + 1) % poly.len()]))
        .fold(f64::INFINITY, f64::min)
}

/// Părțile segmentului a–b din interiorul poligonului.
fn clip_segment(poly: &[P2], a: P2, b: P2) -> Vec<(P2, P2)> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let mut ts = vec![0.0, 1.0];
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let e = [q[0] - p[0], q[1] - p[1]];
        let den = d[0] * e[1] - d[1] * e[0];
        if den.abs() < 1e-12 {
            continue;
        }
        let w = [p[0] - a[0], p[1] - a[1]];
        let t = (w[0] * e[1] - w[1] * e[0]) / den;
        let s = (w[0] * d[1] - w[1] * d[0]) / den;
        if (0.0..=1.0).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&s) {
            ts.push(t);
        }
    }
    ts.sort_by(|x, y| x.total_cmp(y));
    let at = |t: f64| [a[0] + t * d[0], a[1] + t * d[1]];
    let mut out: Vec<(P2, P2)> = Vec::new();
    for w in ts.windows(2) {
        if w[1] - w[0] < 1e-9 {
            continue;
        }
        let mid = at(0.5 * (w[0] + w[1]));
        // pe contur (muchii comune) contează ca interior
        if inside(poly, mid) || edge_dist(poly, mid) < 1e-6 {
            match out.last_mut() {
                Some(last) if (last.1[0] - at(w[0])[0]).hypot(last.1[1] - at(w[0])[1]) < 1e-9 => {
                    last.1 = at(w[1])
                }
                _ => out.push((at(w[0]), at(w[1]))),
            }
        }
    }
    out
}

/// Linie cu pondere (lungime × pondere = „aria” pe care se integrează) în coordonatele unui plan.
#[derive(Debug, Clone, Copy)]
struct WLine {
    a: P2,
    b: P2,
    w: f64,
}

/// Integralele ∫1, ∫u, ∫v, ∫u², ∫uv, ∫v² pe liniile ponderate.
fn moments(lines: &[WLine]) -> [f64; 6] {
    let mut s = [0.0; 6];
    for l in lines {
        let len = (l.b[0] - l.a[0]).hypot(l.b[1] - l.a[1]) * l.w;
        let (u0, v0, u1, v1) = (l.a[0], l.a[1], l.b[0], l.b[1]);
        s[0] += len;
        s[1] += len * (u0 + u1) / 2.0;
        s[2] += len * (v0 + v1) / 2.0;
        s[3] += len * (u0 * u0 + u0 * u1 + u1 * u1) / 3.0;
        s[4] += len * (2.0 * u0 * v0 + u0 * v1 + u1 * v0 + 2.0 * u1 * v1) / 6.0;
        s[5] += len * (v0 * v0 + v0 * v1 + v1 * v1) / 3.0;
    }
    s
}

/// Rezolvă un sistem 3×3 mic, cu o regularizare foarte mică; întoarce soluția și dacă sistemul
/// reproduce încărcarea (altfel direcția lipsă nu poate prelua efortul).
fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> (Option<[f64; 3]>, bool) {
    let tr = (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()).max(1e-30);
    let mut k: Vec<Vec<f64>> = a.iter().map(|r| r.to_vec()).collect();
    for (i, row) in k.iter_mut().enumerate() {
        row[i] += 1e-10 * tr;
    }
    match solve_dense(k, b.to_vec()) {
        Some(x) => {
            let x = [x[0], x[1], x[2]];
            let mut ok = true;
            let bn = b.iter().map(|v| v.abs()).fold(0.0, f64::max);
            for i in 0..3 {
                let r: f64 = (0..3).map(|j| a[i][j] * x[j]).sum::<f64>() - b[i];
                if r.abs() > 0.01 * bn + 1e-6 {
                    ok = false;
                }
            }
            (Some(x), ok)
        }
        None => (None, false),
    }
}

/// Câmpul elastic pe un grup de linii (sudură sau secțiune), din forța și momentul în planul
/// (u, v, n) față de originea planului. Întoarce funcția (u, v) → [fu, fv, fn] pe unitatea de
/// „arie” și dacă grupul preia tot efortul.
fn line_field(lines: &[WLine], f: V3, m: V3) -> (impl Fn(P2) -> V3, bool) {
    let s = moments(lines);
    // normal: fn = a + b·u + c·v; ∫fn = Fn, ∫v·fn = Mu, −∫u·fn = Mv
    let (xn, okn) = solve3(
        [[s[0], s[1], s[2]], [s[1], s[3], s[4]], [s[2], s[4], s[5]]],
        [f[2], -m[1], m[0]],
    );
    // în plan: fu = Au − ω·v, fv = Av + ω·u; ∫fu = Fu, ∫fv = Fv, ∫(u·fv − v·fu) = Mn
    let (xt, okt) = solve3(
        [
            [s[0], 0.0, -s[2]],
            [0.0, s[0], s[1]],
            [-s[2], s[1], s[3] + s[5]],
        ],
        [f[0], f[1], m[2]],
    );
    let xn = xn.unwrap_or([0.0; 3]);
    let xt = xt.unwrap_or([0.0; 3]);
    (
        move |p: P2| {
            [
                xt[0] - xt[2] * p[1],
                xt[1] + xt[2] * p[0],
                xn[0] + xn[1] * p[0] + xn[2] * p[1],
            ]
        },
        okn && okt,
    )
}

/// Sudura unei plăci-copil pe placa-părinte (coordonatele plăcii-părinte).
#[derive(Debug, Clone, Default)]
struct Weld {
    /// Cordoanele (linii, pondere 1)
    cordons: Vec<WLine>,
    /// Secțiunea plăcii-copil la sudură: două linii Gauss pe fiecare muchie (pondere t/2)
    section: Vec<WLine>,
    /// Punctele extreme ale secțiunii (fibrele ±t/2), pentru tensiuni
    fibers: Vec<P2>,
    /// Lungimea sudată (o dată, nu pe cordoane) [mm]
    length: f64,
    lap: bool,
    /// Muchiile sudate în coordonatele plăcii-copil (pentru legăturile FE)
    edges_child: Vec<(P2, P2)>,
}

fn find_weld(child: &AsmPlate, cf: &Frame, parent: &AsmPlate, pf: &Frame) -> Weld {
    let mut w = Weld::default();
    let n = child.outline.len();
    let tol = parent.t / 2.0 + child.t / 2.0 + 1.5;
    let lap = dot3(cf.n, pf.n).abs() > 0.7;
    w.lap = lap;
    // direcția grosimii copilului, proiectată în planul părintelui
    let wn = pf.comps(cf.n);
    let wdir = {
        let l = wn[0].hypot(wn[1]);
        if l > 1e-9 {
            [wn[0] / l, wn[1] / l]
        } else {
            [0.0, 0.0]
        }
    };
    for i in 0..n {
        let a3 = cf.to_global(child.outline[i]);
        let b3 = cf.to_global(child.outline[(i + 1) % n]);
        let (la, lb) = (pf.local(a3), pf.local(b3));
        if la[2].abs() > tol || lb[2].abs() > tol || la[2] * lb[2] < -1e-6 {
            continue;
        }
        if !lap && (la[2].abs() < parent.t / 2.0 - 1.0 || lb[2].abs() < parent.t / 2.0 - 1.0) {
            // muchia trece prin placă, nu stă pe fața ei
            continue;
        }
        for (a, b) in clip_segment(&parent.outline, [la[0], la[1]], [lb[0], lb[1]]) {
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < 1.0 {
                continue;
            }
            w.length += len;
            {
                let (ca, cb) = (child.outline[i], child.outline[(i + 1) % n]);
                let d2 = [lb[0] - la[0], lb[1] - la[1]];
                let l2 = (d2[0] * d2[0] + d2[1] * d2[1]).max(1e-12);
                let at = |q: P2| {
                    let s = ((q[0] - la[0]) * d2[0] + (q[1] - la[1]) * d2[1]) / l2;
                    [ca[0] + s * (cb[0] - ca[0]), ca[1] + s * (cb[1] - ca[1])]
                };
                w.edges_child.push((at(a), at(b)));
            }
            if lap {
                w.cordons.push(WLine { a, b, w: 1.0 });
            } else {
                let off = (child.t + child.weld_a) / 2.0;
                let g = child.t / (2.0 * 3f64.sqrt());
                for s in [-1.0, 1.0] {
                    let sh = |p: P2, d: f64| [p[0] + s * d * wdir[0], p[1] + s * d * wdir[1]];
                    w.cordons.push(WLine {
                        a: sh(a, off),
                        b: sh(b, off),
                        w: 1.0,
                    });
                    w.section.push(WLine {
                        a: sh(a, g),
                        b: sh(b, g),
                        w: child.t / 2.0,
                    });
                    w.fibers.push(sh(a, child.t / 2.0));
                    w.fibers.push(sh(b, child.t / 2.0));
                }
            }
        }
    }
    w
}

/// Datele unei tije pregătite pentru calcul.
#[derive(Debug, Clone)]
struct Fx {
    group: usize,
    member: usize,
    /// Punctele de pe plăci (1 sau 2) și plăcile
    points: Vec<(usize, V3)>,
    nrm: V3,
    /// Rigiditatea laterală și axială a unui arc (pe punct) [N/mm]
    k_lat: f64,
    k_ax: f64,
    js: JointSpec,
    /// Coordonatele pe piesă: s în lungul fibrelor, y transversal pe față
    s: f64,
    y: f64,
    face: f64,
    t_pen: f64,
}

/// Eroarea estimată a tensiunilor peste care rafinarea adaptivă micșorează ochiul
const ZZ_TARGET: f64 = 0.15;
/// Limita de noduri FE pe toate plăcile, ca rafinarea să nu facă un calcul prea lung
const ADAPT_MAX_NODES: usize = 40_000;

struct Prepared {
    frames: Vec<Frame>,
    mframes: Vec<(V3, V3, V3)>,
    fx: Vec<Fx>,
    /// Sudurile fiecărei plăci pe placa-părinte și pe celelalte plăci de deasupra ei
    welds: Vec<Vec<(usize, Weld)>>,
    order: Vec<usize>,
    kef: Vec<(usize, f64)>,
    shell: Option<shellfe::ShellModel>,
    /// Lemnul în FE: modelele, gradele de libertate δ (în plan) ale fiecărei tije
    /// (indice după cele 6·nm ale pieselor, axele e, w) și numărul lor
    timber: Vec<timberfe::TimberFe>,
    fx_delta: Vec<Option<(usize, V3, V3)>>,
    nd: usize,
    /// Factorul ochiului pe fiecare placă (rafinarea adaptivă); lipsă = 1
    mesh_scale: Vec<f64>,
}

fn member_axes(m: &AsmMember) -> (V3, V3, V3) {
    let e = unit3(m.axis, [1.0, 0.0, 0.0]);
    let up = sub3(m.up, scale3(e, dot3(m.up, e)));
    let nh = unit3(
        up,
        if e[2].abs() < 0.9 {
            unit3(cross3(cross3(e, [0.0, 0.0, 1.0]), e), [0.0, 0.0, 1.0])
        } else {
            [1.0, 0.0, 0.0]
        },
    );
    let bd = cross3(e, nh);
    (e, nh, bd)
}

fn plate_area(p: &AsmPlate) -> f64 {
    area(&p.outline).abs()
}

/// Verifică piesa metalică pentru ipotezele date.
pub fn check_assembly(sp: &AssemblySpec, given: &[AsmCase]) -> AssemblyReport {
    // ce trece prin contactul dintre grindă și stâlp nu mai trece prin tije
    let relieved: Vec<AsmCase>;
    let cases = match &sp.rest {
        Some(q) => {
            relieved = given
                .iter()
                .map(|c| {
                    let mut c = c.clone();
                    q.relieve_ends(&mut c.forces);
                    c
                })
                .collect();
            &relieved[..]
        }
        None => given,
    };
    let mut notes: Vec<String> = Vec::new();
    let mut geometry: Vec<CheckResult> = Vec::new();
    let np = sp.plates.len();
    let nm = sp.members.len();
    let frames: Vec<Frame> = sp
        .plates
        .iter()
        .map(|p| Frame::new(p.origin, p.u, p.v))
        .collect();
    let mframes: Vec<(V3, V3, V3)> = sp.members.iter().map(member_axes).collect();

    for p in &sp.plates {
        if p.outline.len() < 3 || plate_area(p) < 1.0 || p.t <= 0.0 {
            geometry.push(CheckResult::new_or_zero(
                "placă",
                format!("{}: conturul are cel puțin 3 colțuri și grosime", p.name),
                f64::INFINITY,
                vec![],
            ));
        }
    }
    // ordinea plăcilor (rădăcini întâi); ciclurile și părinții lipsă
    let mut depth = vec![usize::MAX; np];
    #[allow(clippy::needless_range_loop)]
    for i in 0..np {
        let mut j = i;
        let mut d = 0;
        let mut ok = true;
        while let Some(p) = sp.plates[j].parent {
            if p >= np || p == j || d > np {
                ok = false;
                break;
            }
            j = p;
            d += 1;
        }
        if ok {
            depth[i] = d;
        } else {
            geometry.push(CheckResult::new_or_zero(
                "placă",
                format!(
                    "{}: placa-părinte nu există sau sudurile fac un cerc",
                    sp.plates[i].name
                ),
                f64::INFINITY,
                vec![],
            ));
        }
    }
    let mut order: Vec<usize> = (0..np).filter(|&i| depth[i] != usize::MAX).collect();
    order.sort_by_key(|&i| depth[i]);

    let mut welds: Vec<Vec<(usize, Weld)>> = vec![Vec::new(); np];
    for &i in &order {
        let mut anc = sp.plates[i].parent;
        while let Some(p) = anc {
            let w = find_weld(&sp.plates[i], &frames[i], &sp.plates[p], &frames[p]);
            if Some(p) == sp.plates[i].parent && w.cordons.is_empty() {
                geometry.push(CheckResult::new_or_zero(
                    "sudură",
                    format!(
                        "{}: nicio muchie nu stă pe fața plăcii {} (sudura lipsește)",
                        sp.plates[i].name, sp.plates[p].name
                    ),
                    f64::INFINITY,
                    vec![],
                ));
            }
            if !w.cordons.is_empty() {
                welds[i].push((p, w));
            }
            anc = sp.plates[p].parent;
        }
    }

    // capătul piesei: în origine, perpendicular pe axă, sau tăiat pe fața plăcii pe care apasă
    let end_s = |mi: usize, y: f64, z: f64| -> f64 {
        let m = &sp.members[mi];
        let (e, nh, bd) = mframes[mi];
        for c in sp
            .contacts
            .iter()
            .filter(|c| c.member == mi && c.plate < np)
        {
            let pf = &frames[c.plate];
            let den = dot3(e, pf.n);
            if den.abs() < 0.1 {
                continue;
            }
            let p0 = add3(m.origin, add3(scale3(nh, y), scale3(bd, z)));
            let side = if pf.local(m.origin)[2] >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let gap = pf.local(p0)[2] - side * sp.plates[c.plate].t / 2.0;
            return -gap / den;
        }
        0.0
    };
    // ---- tijele ----
    let mut fx: Vec<Fx> = Vec::new();
    for (gi, g) in sp.groups.iter().enumerate() {
        if g.plate >= np || g.member >= nm {
            geometry.push(CheckResult::new_or_zero(
                "tije",
                format!("Grupul {}: placa sau piesa nu există", gi + 1),
                f64::INFINITY,
                vec![],
            ));
            continue;
        }
        let pl = &sp.plates[g.plate];
        let fr = &frames[g.plate];
        let m = &sp.members[g.member];
        let (e, nh, bd) = mframes[g.member];
        let nrm = fr.n;
        // fața străpunsă: grosimea în lungul tijei și lățimea feței
        let (tm, face, wdir) = if dot3(nrm, bd).abs() >= dot3(nrm, nh).abs() {
            (m.b, m.h, nh)
        } else {
            (m.h, m.b, bd)
        };
        let rho_m = wc_common::units::in_kg_m3(m.material.props().rho_mean);
        let (joint, planes, plate2) = match g.layout {
            AsmLayout::Single => (JointType::SteelSingle { plate_t: pl.t }, 1.0, None),
            AsmLayout::Through { plate2 } => {
                if plate2 >= np || plate2 == g.plate {
                    geometry.push(CheckResult::new_or_zero(
                        "tije",
                        format!("Grupul {}: a doua placă nu există", gi + 1),
                        f64::INFINITY,
                        vec![],
                    ));
                    continue;
                }
                (JointType::SteelOuter { plate_t: pl.t }, 2.0, Some(plate2))
            }
            AsmLayout::Slot => (JointType::SteelCenter { plate_t: pl.t }, 2.0, None),
        };
        let js = JointSpec {
            joint,
            fastener: g.fastener,
            member1: JointMember {
                material: m.material,
                t: tm,
                h: face,
            },
            member2: None,
            angle_deg: 0.0,
            both_faces: false,
            rows: 1,
            per_row: g.points.len().max(1),
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            service_class: sp.service_class,
            seismic: false,
            member2_end: false,
            skip_spacing: true,
            strap: None,
        };
        let ks = k_ser(&g.fastener, rho_m, None) * planes;
        let ku = ks * 2.0 / 3.0;
        let t_pen = match g.layout {
            AsmLayout::Single => (g.fastener.length - pl.t).clamp(0.0, tm),
            _ => tm,
        };
        let springs = if plate2.is_some() { 2.0 } else { 1.0 };
        let k_lat = ku / springs;
        let k_ax = match (g.layout, g.fastener.kind) {
            (AsmLayout::Single, FastenerKind::Screw) => {
                // Kser,ax ≈ 25·d·ℓef (orientativ)
                25.0 * g.fastener.d * t_pen.max(g.fastener.d)
            }
            (AsmLayout::Single, FastenerKind::Dowel) => 0.01 * k_lat,
            (AsmLayout::Single, k) if k.is_nail() => 0.2 * k_lat,
            _ => k_lat,
        };
        for &pt in &g.points {
            let p = fr.to_global(pt);
            if !inside(&pl.outline, pt) {
                geometry.push(CheckResult::new_or_zero(
                    "tije",
                    format!("{}: o tijă e în afara plăcii", pl.name),
                    f64::INFINITY,
                    vec![v("u", pt[0], "mm"), v("v", pt[1], "mm")],
                ));
            }
            let mut points = vec![(g.plate, p)];
            if let Some(p2) = plate2 {
                let f2 = &frames[p2];
                let den = dot3(nrm, f2.n);
                if den.abs() < 1e-6 {
                    geometry.push(CheckResult::new_or_zero(
                        "tije",
                        format!("Grupul {}: plăcile nu sunt paralele", gi + 1),
                        f64::INFINITY,
                        vec![],
                    ));
                    continue;
                }
                let tt = dot3(sub3(f2.o, p), f2.n) / den;
                points.push((p2, add3(p, scale3(nrm, tt))));
            }
            let rel = sub3(p, m.origin);
            fx.push(Fx {
                group: gi,
                member: g.member,
                points,
                nrm,
                k_lat,
                k_ax,
                js: js.clone(),
                s: dot3(rel, e) - end_s(g.member, dot3(rel, nh), dot3(rel, bd)),
                y: dot3(rel, wdir),
                face,
                t_pen,
            });
        }
    }
    // cuie / șuruburi din plăci pe fețe opuse, în aceleași poziții
    for (a, ga) in sp.groups.iter().enumerate() {
        for (b, gb) in sp.groups.iter().enumerate().skip(a + 1) {
            if ga.member != gb.member
                || ga.layout != AsmLayout::Single
                || gb.layout != AsmLayout::Single
                || matches!(ga.fastener.kind, FastenerKind::Bolt | FastenerKind::Dowel)
            {
                continue;
            }
            let of = |g: usize| fx.iter().filter(move |f| f.group == g);
            let meet = of(a).any(|x| {
                of(b).any(|y| {
                    let d = sub3(y.points[0].1, x.points[0].1);
                    let along = dot3(d, x.nrm);
                    let side = norm3(sub3(d, scale3(x.nrm, along)));
                    along.abs() > x.js.member1.t && side < ga.fastener.d + gb.fastener.d
                })
            });
            if let (true, Some(x), Some(y)) = (meet, of(a).next(), of(b).next()) {
                geometry.push(opposite_check(
                    &ga.fastener,
                    x.js.member1.t,
                    x.t_pen.max(y.t_pen),
                    &sp.members[ga.member].name,
                ));
            }
        }
    }
    // nef: tijele pe un rând paralel cu fibrele
    let mut kef: Vec<(usize, f64)> = Vec::new();
    for gi in 0..sp.groups.len() {
        let pts: Vec<&Fx> = fx.iter().filter(|f| f.group == gi).collect();
        let mut best = (1usize, 0.0f64);
        for a in &pts {
            let mut row: Vec<f64> = pts
                .iter()
                .filter(|b| (b.y - a.y).abs() < 1.0)
                .map(|b| b.s)
                .collect();
            row.sort_by(|x, y| x.total_cmp(y));
            if row.len() > best.0 {
                let a1 = row
                    .windows(2)
                    .map(|w| w[1] - w[0])
                    .fold(f64::INFINITY, f64::min);
                best = (row.len(), a1);
            }
        }
        kef.push(best);
    }

    // ---- contactele ----
    for c in &sp.contacts {
        if c.member >= nm || c.plate >= np {
            geometry.push(CheckResult::new_or_zero(
                "contact",
                "Contactul are o piesă sau o placă inexistentă",
                f64::INFINITY,
                vec![],
            ));
        }
    }

    let mut prep = Prepared {
        frames,
        mframes,
        fx,
        welds,
        order,
        kef,
        shell: None,
        timber: Vec::new(),
        fx_delta: Vec::new(),
        nd: 0,
        mesh_scale: Vec::new(),
    };
    prep.fx_delta = vec![None; prep.fx.len()];
    if sp.fe_timber && geometry.iter().all(|c| c.utilization.is_finite()) {
        for mi in 0..nm {
            match timberfe::TimberFe::build(sp, &prep, mi) {
                Some(Ok(t)) => {
                    let base = prep.nd;
                    for &(fi, k) in &t.fx_point {
                        prep.fx_delta[fi] = Some((base + 2 * k, t.e, t.w));
                    }
                    prep.nd += 2 * t.npts();
                    prep.timber.push(t);
                }
                Some(Err(e)) => notes.push(e),
                None => {}
            }
        }
    }
    if sp.fe && geometry.iter().all(|c| c.utilization.is_finite()) {
        let cps = contact_points(sp, &prep);
        match shellfe::ShellModel::build(sp, &prep, &cps) {
            Ok(m) => prep.shell = Some(m),
            Err(e) => notes.push(format!(
                "Elementele finite nu s-au putut folosi ({e}); piesa metalică e luată rigidă."
            )),
        }
    }

    // ---- desen și extras ----
    let mut plates3 = Vec::new();
    let mut items = Vec::new();
    let mut mass = 0.0;
    for (i, p) in sp.plates.iter().enumerate() {
        let f = &prep.frames[i];
        let (mut u0, mut u1, mut v0, mut v1) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for q in &p.outline {
            u0 = u0.min(q[0]);
            u1 = u1.max(q[0]);
            v0 = v0.min(q[1]);
            v1 = v1.max(q[1]);
        }
        let kg = plate_area(p) * p.t * 7.85e-6;
        mass += kg;
        plates3.push(Plate3 {
            name: p.name.clone(),
            kind: if p.parent.is_none() {
                "base".into()
            } else {
                "plate".into()
            },
            outline: p.outline.iter().map(|q| f.to_global(*q)).collect(),
            normal: f.n,
            t: p.t,
            width: (v1 - v0).max(0.0),
            length: (u1 - u0).max(0.0),
        });
        items.push(PlateItem {
            label: format!(
                "{}: PL {:.0} × {:.0} × {:.0} mm{} · {:.2} kg",
                p.name,
                p.t,
                (u1 - u0).max(0.0),
                (v1 - v0).max(0.0),
                if p.outline.len() > 4 { " (contur)" } else { "" },
                kg
            ),
            count: 1,
        });
    }
    let mut holes = Vec::new();
    for f in &prep.fx {
        let g = &sp.groups[f.group];
        let len = match g.layout {
            AsmLayout::Through { .. } => {
                let (a, b) = (f.points[0].1, f.points[1].1);
                norm3(sub3(b, a)) + 2.0 * sp.plates[g.plate].t
            }
            AsmLayout::Slot => f.t_pen.max(g.fastener.d),
            AsmLayout::Single => g.fastener.length,
        };
        // tija intră în piesă: dinspre placă spre centrul piesei
        let m = &sp.members[f.member];
        let p0 = f.points[0].1;
        let to_m = dot3(sub3(m.origin, p0), f.nrm);
        let dir = if to_m >= 0.0 {
            f.nrm
        } else {
            scale3(f.nrm, -1.0)
        };
        let start = match g.layout {
            AsmLayout::Slot => sub3(p0, scale3(dir, len / 2.0)),
            _ => sub3(p0, scale3(dir, sp.plates[g.plate].t)),
        };
        holes.push(Hole3 {
            p: start,
            dir,
            length: len,
            d: g.fastener.d,
            kind: format!("{:?}", g.fastener.kind).to_lowercase(),
        });
    }
    let members3: Vec<Vec<V3>> = sp
        .members
        .iter()
        .zip(&prep.mframes)
        .map(|(m, &(e, nh, bd))| {
            let s0 = if m.continuous { -m.length } else { 0.0 };
            let mut c = Vec::with_capacity(8);
            for s in [s0, m.length] {
                for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    c.push(add3(
                        m.origin,
                        add3(
                            scale3(e, s),
                            add3(scale3(nh, a * m.h / 2.0), scale3(bd, b * m.b / 2.0)),
                        ),
                    ));
                }
            }
            c
        })
        .collect();
    let mut welds3 = Vec::new();
    for (i, ws) in prep.welds.iter().enumerate() {
        for (p, w) in ws {
            let f = &prep.frames[*p];
            // pe fața plăcii-țintă dinspre placa sudată
            let side = if f.local(prep.frames[i].o)[2] >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let lift = side * sp.plates[*p].t / 2.0;
            for l in &w.cordons {
                let a = add3(f.to_global(l.a), scale3(f.n, lift));
                let b = add3(f.to_global(l.b), scale3(f.n, lift));
                welds3.push([a, b]);
            }
        }
    }

    // ---- ipotezele ----
    // ipotezele sunt independente: se calculează în paralel
    let run_all = |prep: &Prepared, notes: &mut Vec<String>| -> Vec<AsmCaseResult> {
        let nth = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 16)
            .min(cases.len().max(1));
        let one = |c: &AsmCase, notes: &mut Vec<String>| {
            let r = run_case(sp, prep, c, notes);
            if sp.plate_plastic && prep.shell.is_some() {
                shellfe::plastic_case(sp, prep, c, r, notes)
            } else {
                r
            }
        };
        let mut slots: Vec<Option<(AsmCaseResult, Vec<String>)>> = vec![None; cases.len()];
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..nth)
                .map(|_| {
                    scope.spawn(|| {
                        let mut got = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= cases.len() {
                                break;
                            }
                            let mut n = Vec::new();
                            let r = one(&cases[i], &mut n);
                            got.push((i, r, n));
                        }
                        got
                    })
                })
                .collect();
            for h in handles {
                for (i, r, n) in h.join().expect("fir de calcul") {
                    slots[i] = Some((r, n));
                }
            }
        });
        let mut out = Vec::with_capacity(cases.len());
        for s in slots.into_iter().flatten() {
            notes.extend(s.1);
            out.push(s.0);
        }
        out
    };
    let mut case_notes = Vec::new();
    let mut out = run_all(&prep, &mut case_notes);
    // rafinarea adaptivă după estimatorul ZZ (Larson & Bengzon, cap. 4): ochiul se
    // înjumătățește pe plăcile cu eroarea mare, apoi ipotezele se recalculează
    if sp.fe_adaptive {
        for _ in 0..2 {
            let Some(sh) = prep.shell.as_ref() else { break };
            let np = sp.plates.len();
            let mut worst = vec![0.0f64; np];
            for r in &out {
                if r.fe_u.is_empty() {
                    continue;
                }
                for (pl, (z, _)) in sh.zz_plates(sp, &prep, &r.fe_u).into_iter().enumerate() {
                    worst[pl] = worst[pl].max(z);
                }
            }
            let nodes: usize = sh.report_meshes().iter().map(|m| m.nodes.len()).sum();
            if prep.mesh_scale.len() != np {
                prep.mesh_scale = vec![1.0; np];
            }
            let mut changed = Vec::new();
            let meshes = sh.report_meshes();
            for (pl, &w) in worst.iter().enumerate() {
                let h = meshes.get(pl).map_or(0.0, |m| m.h);
                if w > ZZ_TARGET && h >= 4.0 && nodes * 4 <= ADAPT_MAX_NODES {
                    prep.mesh_scale[pl] *= 0.5;
                    changed.push(format!(
                        "{} ({:.0}% → ochi {:.1} mm)",
                        sp.plates[pl].name,
                        100.0 * worst[pl],
                        h / 2.0
                    ));
                }
            }
            if changed.is_empty() {
                break;
            }
            let cps = contact_points(sp, &prep);
            match shellfe::ShellModel::build(sp, &prep, &cps) {
                Ok(m) => prep.shell = Some(m),
                Err(_) => break,
            }
            notes.push(format!(
                "Rafinare adaptivă după eroarea estimată (ZZ > {:.0}%): {}.",
                100.0 * ZZ_TARGET,
                changed.join(", ")
            ));
            case_notes.clear();
            out = run_all(&prep, &mut case_notes);
        }
    }
    notes.extend(case_notes);
    if sp.plate_buckling {
        if let Some(el) = prep.shell.as_ref() {
            shellfe::buckling_cases(sp, &prep, el, &mut out, &mut notes);
        }
    }
    if let Some(q) = &sp.rest {
        for (r, c) in out.iter_mut().zip(given) {
            let p = c.forces.get(q.post).map_or(0.0, |f| f.p);
            if let Some(k) = q.check(p, sp.service_class, c.duration) {
                r.utilization = r.utilization.max(k.utilization);
                r.groups.push(("Contact".into(), vec![k]));
            }
        }
    }
    let mut governing = None;
    let mut max_u = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    for (i, r) in out.iter().enumerate() {
        if governing.is_none() || r.utilization > out[governing.unwrap_or(0)].utilization {
            governing = Some(i);
        }
        max_u = max_u.max(r.utilization);
    }
    // câmpurile (tensiuni, deplasări pe noduri) sunt mari: se păstrează doar pentru cele mai
    // solicitate ipoteze, rotunjite la 4 cifre semnificative
    let mut rank: Vec<usize> = (0..out.len()).collect();
    rank.sort_by(|&a, &b| out[b].utilization.total_cmp(&out[a].utilization));
    for (k, &i) in rank.iter().enumerate() {
        let r = &mut out[i];
        if k < FIELD_CASES {
            for v in r.plate_vm.iter_mut().chain(r.timber_util.iter_mut()) {
                v.iter_mut().for_each(|x| *x = round4(*x));
            }
            for v in r.plate_u.iter_mut() {
                v.iter_mut()
                    .for_each(|p| p.iter_mut().for_each(|x| *x = round4(*x)));
            }
        } else {
            r.plate_vm.iter_mut().for_each(Vec::clear);
            r.timber_util.iter_mut().for_each(Vec::clear);
            r.plate_u.iter_mut().for_each(Vec::clear);
        }
    }
    if out.len() > FIELD_CASES && (prep.shell.is_some() || !prep.timber.is_empty()) {
        notes.push(format!("Tensiunile pe elemente finite se afișează pentru cele mai solicitate {FIELD_CASES} ipoteze; verificările se fac în toate."));
    }
    notes.sort();
    notes.dedup();
    match sp.spacing {
        SpacingCheck::All => {}
        SpacingCheck::Loaded => notes.push("Distanțele minime ale tijelor se verifică doar în ipotezele în care grupul e încărcat semnificativ (tija cea mai solicitată ≥ 10% din Fv,Rd).".into()),
        SpacingCheck::Off => notes.push("Distanțele minime ale tijelor NU sunt verificate (alegerea utilizatorului): trebuie verificate separat (EC5 Tabel 8.2–8.6).".into()),
    }
    if !prep.timber.is_empty() {
        notes.push("Lemnul din zona tijelor e în element finit: stare plană de tensiune ortotropă (E90 = E0/30, G), în planul feței străpunse, legat rigid de piesă la 2·lățimea feței după ultima tijă. σ0 și τ verificate elastic în afara zonei 1,5·d din jurul tijelor; întinderea ⟂ fibre e doar informativă (EC5 o acoperă prin distanțele minime și 8.1.4). Contactul pe capăt rămâne pe piesa rigidă.".into());
    }
    if prep.shell.is_some() {
        notes.push(if sp.plate_plastic {
            "Plăcile sunt elemente finite shell (membrană CST + încovoiere DKT), sudate rigid pe muchii; tijele și ancorele se prind prin inele rigide care se pot roti. Oțelul e elastic-perfect plastic (metoda secantei pe fiecare triunghi, criteriul Ilyushin n² + |m| ≤ 1); unde placa curge se verifică deformația plastică ≤ 5% (EN 1993-1-5 C.8), în afara zonei găurilor. Sudurile din forțele de pe muchie.".into()
        } else {
            "Plăcile sunt elemente finite shell (membrană CST + încovoiere DKT, elastic), sudate rigid pe muchii; tijele și ancorele se prind prin inele rigide care se pot roti. Tensiunea von Mises e verificată elastic (acoperitor față de calculul plastic), în afara zonei găurilor; sudurile din forțele de pe muchie.".into()
        });
    }
    notes.push(format!(
        "{}; piesele de lemn sunt corpuri rigide legate de plăci prin tije-arc (Ku = 2/3·Kser{}).",
        if prep.shell.is_some() {
            "Piesa metalică e în element finit"
        } else {
            "Piesa metalică e un corp rigid"
        },
        if sp.plastic {
            ", plasticizare la Fv,Rd pentru modurile ductile"
        } else {
            ""
        }
    ));
    if sp.anchors.is_some() && prep.shell.is_some() {
        notes.push("Betonul sub placa de bază: un resort doar la compresiune sub fiecare nod (k = 100 N/mm³), presiunea maximă elastică comparată cu fjd (acoperitor); ancorele doar la întindere în lungul lor și la forfecare. Frecarea nu se ia în calcul.".into());
    } else if sp.anchors.is_some() {
        notes.push("Betonul sub placa de bază: resorturi doar la compresiune pe aria efectivă (c din EN 1993-1-8 6.2.5), k = 100 N/mm³; presiunea maximă elastică comparată cu fjd (acoperitor). Forfecarea merge pe ancore, frecarea nu se ia în calcul.".into());
    }
    AssemblyReport {
        plates: plates3,
        holes,
        members: members3,
        welds: welds3,
        items,
        mass,
        geometry,
        cases: out,
        governing,
        max_utilization: max_u,
        notes,
        meshes: prep
            .shell
            .as_ref()
            .map(|m| m.report_meshes())
            .unwrap_or_default(),
        timber: prep.timber.iter().map(|t| t.mesh3(sp)).collect(),
    }
}

/// Nodul plan (fermă, șarpantă) ca piesă liberă: planul nodului devine planul x–z (y-ul nodului
/// → z), grosimea pieselor în lungul lui y; plăcile după poziția lor (în fantă, pe o față, pe
/// ambele fețe), tijele în pozițiile din nod; piesa-reazem a nodului devine piesa ținută fix.
pub fn node_to_assembly(ns: &crate::node::NodeSpec) -> Result<AssemblySpec, String> {
    use crate::node::{check_node, group_local, unheld_members, Link, PlatePosition};
    // placa perforată: conturul și tijele din găurile ei
    let (resolved, _) = crate::perforated::resolve(ns);
    if let Some(&i) = unheld_members(ns, &resolved).first() {
        return Err(format!(
            "{}: nicio gaură a plăcii perforate nu cade pe piesă",
            ns.members[i].name
        ));
    }
    let mut ns = resolved;
    // de aici se ia doar conturul plăcii: rețeaua FE plană ar fi timp pierdut
    if let Some(p) = &mut ns.plate {
        p.fe = false;
    }
    let ns = &ns;
    let Some(pl) = ns.plate.as_ref() else {
        return Err("nodul nu are placă metalică".into());
    };
    let rep = check_node(ns, &[]);
    if rep.outline.len() < 3 {
        return Err("conturul plăcii nu se poate face".into());
    }
    let bmax = ns.members.iter().map(|m| m.b).fold(0.0, f64::max);
    let off = bmax / 2.0 + pl.t / 2.0;
    let plate = |name: &str, y: f64| AsmPlate {
        name: name.into(),
        t: pl.t,
        origin: [0.0, y, 0.0],
        u: [1.0, 0.0, 0.0],
        v: [0.0, 0.0, 1.0],
        outline: rep.outline.clone(),
        parent: None,
        weld_a: default_weld(),
    };
    let plates = match pl.position {
        PlatePosition::Slot => vec![plate("Placa (în fantă)", 0.0)],
        PlatePosition::OuterOne => vec![plate("Placa", -off)],
        PlatePosition::OuterBoth | PlatePosition::BothFacesSingle => {
            vec![plate("Placa 1", -off), plate("Placa 2", off)]
        }
    };
    let mut members = Vec::new();
    let mut groups = Vec::new();
    for (mi, m) in ns.members.iter().enumerate() {
        let a = m.angle_deg.to_radians();
        let e = [a.cos(), 0.0, a.sin()];
        let up = [-a.sin(), 0.0, a.cos()];
        let s0 = if m.continuous { 0.0 } else { m.end };
        members.push(AsmMember {
            name: m.name.clone(),
            material: m.material,
            b: m.b,
            h: m.h,
            origin: scale3(e, s0),
            axis: e,
            up,
            length: 600.0f64.max(4.0 * m.h),
            continuous: m.continuous,
        });
        for g in m.groups() {
            if let Link::Timber { .. } = g.link {
                return Err(format!(
                    "{}: prinderea lemn–lemn nu e încă în piesa liberă",
                    m.name
                ));
            }
            let pts: Vec<P2> = group_local(m, g)
                .into_iter()
                .map(|(x, y, _)| [x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos()])
                .collect();
            let pos = g.plate_position.unwrap_or(pl.position);
            let two = plates.len() == 2;
            let mut push = |plate: usize, layout: AsmLayout| {
                groups.push(AsmGroup {
                    plate,
                    member: mi,
                    fastener: g.fastener,
                    layout,
                    points: pts.clone(),
                    staggered: pl.perforated.is_some(),
                })
            };
            match pos {
                PlatePosition::Slot if !two => push(0, AsmLayout::Slot),
                PlatePosition::OuterOne => push(0, AsmLayout::Single),
                PlatePosition::OuterBoth if two => push(0, AsmLayout::Through { plate2: 1 }),
                PlatePosition::BothFacesSingle if two => {
                    push(0, AsmLayout::Single);
                    push(1, AsmLayout::Single);
                }
                _ => {
                    return Err(format!(
                        "{}: alcătuirea grupului nu se potrivește cu poziția plăcii",
                        m.name
                    ))
                }
            }
        }
    }
    Ok(AssemblySpec {
        spacing: SpacingCheck::All,
        plate_plastic: true,
        plate_buckling: true,
        fe_adaptive: false,
        plates,
        members,
        groups,
        contacts: vec![],
        anchors: None,
        anchor_plate: 0,
        f_y: pl.f_y,
        f_u: pl.f_u,
        service_class: ns.service_class,
        plastic: ns.plastic,
        slip_limit: ns.slip_limit,
        fe: true,
        fe_timber: true,
        support: (ns.bearing < ns.members.len()).then_some(ns.bearing),
        rest: contact(ns),
    })
}

/// Eforturile nodului (în originea nodului) aduse în capătul fiecărei piese.
pub fn node_forces(ns: &crate::node::NodeSpec, f: &[crate::node::MemberForces]) -> Vec<AsmForces> {
    ns.members
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let x = f.get(i).copied().unwrap_or_default();
            let s0 = if m.continuous { 0.0 } else { m.end };
            AsmForces {
                n: x.n,
                v: x.v,
                vb: 0.0,
                m: x.m - s0 * x.v / 1000.0,
                mb: 0.0,
                p: x.p,
            }
        })
        .collect()
}

/// Papucul dintr-un șablon ca piesă liberă (punct de plecare în editor): placa de bază, plăcile
/// laterale și rigidizările ca plăci, tijele în coordonatele plăcilor laterale.
pub fn shoe_to_assembly(sh: &crate::shoe::ShoeSpec) -> AssemblySpec {
    use crate::node::{check_node, PlatePosition};
    use crate::shoe::{gusset_xs, node_spec, side_outline};
    let b2 = sh.member.b / 2.0;
    let ys = b2 + sh.side.t / 2.0;
    let bp = &sh.base;
    let (x0, x1) = (bp.offset_x - bp.length / 2.0, bp.offset_x + bp.length / 2.0);
    let mut plates = vec![AsmPlate {
        name: "Placa de bază".into(),
        t: bp.t,
        origin: [0.0, 0.0, -bp.t / 2.0],
        u: [1.0, 0.0, 0.0],
        v: [0.0, 1.0, 0.0],
        outline: vec![
            [x0, -bp.width / 2.0],
            [x1, -bp.width / 2.0],
            [x1, bp.width / 2.0],
            [x0, bp.width / 2.0],
        ],
        parent: None,
        weld_a: sh.weld_a,
    }];
    let so = side_outline(sh);
    for (k, y) in [(1, -ys), (2, ys)] {
        plates.push(AsmPlate {
            name: format!("Placa laterală {k}"),
            t: sh.side.t,
            origin: [0.0, y, 0.0],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 0.0, 1.0],
            outline: so.clone(),
            parent: Some(0),
            weld_a: sh.weld_a,
        });
    }
    if let Some(g) = &sh.gussets {
        let yo = b2 + sh.side.t;
        for (i, x) in gusset_xs(sh).into_iter().enumerate() {
            for (side, s) in [(1usize, -1.0), (2usize, 1.0)] {
                plates.push(AsmPlate {
                    name: format!("Rigidizare {}.{}", side, i + 1),
                    t: g.t,
                    origin: [x, 0.0, 0.0],
                    u: [0.0, 1.0, 0.0],
                    v: [0.0, 0.0, 1.0],
                    outline: vec![[s * yo, 0.0], [s * (yo + g.width), 0.0], [s * yo, g.height]],
                    parent: Some(side),
                    weld_a: sh.weld_a,
                });
            }
        }
    }
    let th = sh.member.angle_deg.to_radians();
    let node = check_node(&node_spec(sh), &[]);
    let mut groups = Vec::new();
    let mut k = 0;
    for g in &sh.groups {
        let n = g.rows.max(1) * g.per_row.max(1);
        let points: Vec<P2> = node.bolts.iter().skip(k).take(n).map(|b| b.p).collect();
        k += n;
        if g.plate_position == Some(PlatePosition::BothFacesSingle) {
            for plate in [1, 2] {
                groups.push(AsmGroup {
                    plate,
                    member: 0,
                    fastener: g.fastener,
                    layout: AsmLayout::Single,
                    points: points.clone(),
                    staggered: false,
                });
            }
        } else {
            groups.push(AsmGroup {
                plate: 1,
                member: 0,
                fastener: g.fastener,
                layout: AsmLayout::Through { plate2: 2 },
                points,
                staggered: false,
            });
        }
    }
    AssemblySpec {
        rest: None,
        spacing: SpacingCheck::All,
        plate_plastic: true,
        plate_buckling: true,
        fe_adaptive: false,
        plates,
        members: vec![AsmMember {
            name: "Piesa".into(),
            material: sh.member.material,
            b: sh.member.b,
            h: sh.member.h,
            origin: [0.0, 0.0, 0.0],
            axis: [th.sin(), 0.0, th.cos()],
            up: [-th.cos(), 0.0, th.sin()],
            length: sh.side.length + 250.0,
            continuous: false,
        }],
        groups,
        contacts: vec![AsmContact {
            member: 0,
            plate: 0,
        }],
        anchors: sh.anchors.clone(),
        anchor_plate: 0,
        f_y: sh.f_y,
        f_u: sh.f_u,
        service_class: sh.service_class,
        plastic: sh.plastic,
        slip_limit: sh.slip_limit,
        fe: true,
        fe_timber: true,
        support: None,
    }
}

/// Eforturile papucului (N, V în planul plăcilor laterale, M, V lateral) ca eforturi pe piesa
/// liberă din [`shoe_to_assembly`].
pub fn shoe_forces(f: &crate::shoe::ShoeForces) -> AsmForces {
    AsmForces {
        n: f.n,
        v: f.v,
        vb: -f.v_lat,
        m: f.m,
        mb: 0.0,
        p: 0.0,
    }
}

/// Matricea 3×6 care dă deplasarea punctului `p` din (t, θ) ale corpului cu referința `o`.
fn tmat(p: V3, o: V3) -> [[f64; 6]; 3] {
    let r = sub3(p, o);
    // d = t + θ × r = t − r × θ
    [
        [1.0, 0.0, 0.0, 0.0, r[2], -r[1]],
        [0.0, 1.0, 0.0, -r[2], 0.0, r[0]],
        [0.0, 0.0, 1.0, r[1], -r[0], 0.0],
    ]
}

/// Arc 3D: rigiditatea laterală (în planul ⟂ n) și axială.
fn spring_k(nrm: V3, k_lat: f64, k_ax: f64) -> [[f64; 3]; 3] {
    let mut k = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let nn = nrm[i] * nrm[j];
            k[i][j] = k_lat * ((if i == j { 1.0 } else { 0.0 }) - nn) + k_ax * nn;
        }
    }
    k
}

fn mat_vec(k: &[[f64; 3]; 3], d: V3) -> V3 {
    [dot3(k[0], d), dot3(k[1], d), dot3(k[2], d)]
}

/// Unghiul 0…90° dintre o direcție și fibre.
fn alpha_to(e: V3, f: V3) -> f64 {
    let n = norm3(f);
    if n < 1e-12 {
        return 0.0;
    }
    (dot3(e, f).abs() / n).clamp(0.0, 1.0).acos().to_degrees()
}

/// Fv,Rd al unei tije (toate planurile) la unghiul α [N], și dacă modul e ductil.
fn lateral_rd(f: &Fx, kef: (usize, f64), alpha: f64, kmod: f64) -> (f64, bool, String) {
    let fs = fastener_shear(&f.js, alpha, 0.0);
    let k = if kef.0 > 1 {
        k_ef(&f.js.fastener, kef.0, kef.1, alpha)
    } else {
        1.0
    };
    let (mode, ductile) = fs
        .cap
        .modes
        .iter()
        .min_by(|a, b| a.value.total_cmp(&b.value))
        .map(|m| (m.name.clone(), m.ductile))
        .unwrap_or_default();
    (
        kmod * fs.planes as f64 * fs.cap.f_v_rk * k / GAMMA_M_CONNECTIONS,
        ductile,
        mode,
    )
}

/// Un punct de contact pe fața de capăt a unei piese.
struct Cp {
    member: usize,
    plate: usize,
    p: V3,
    dir: V3,
    k: f64,
}

/// Contactele: 5 × 5 puncte pe fața de capăt, aduse în lungul axei pe fața plăcii.
fn contact_points(sp: &AssemblySpec, pr: &Prepared) -> Vec<Cp> {
    let nm = sp.members.len();
    let mut cps: Vec<Cp> = Vec::new();
    for ct in &sp.contacts {
        if ct.member >= nm || ct.plate >= sp.plates.len() {
            continue;
        }
        let m = &sp.members[ct.member];
        let (_, nh, bd) = pr.mframes[ct.member];
        let pf = &pr.frames[ct.plate];
        let side = if pf.local(m.origin)[2] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let dir = scale3(pf.n, side);
        let n = 5;
        let k = 100.0 * m.b * m.h / (n * n) as f64;
        for i in 0..n {
            for j in 0..n {
                let y = (i as f64 / (n - 1) as f64 - 0.5) * m.h;
                let z = (j as f64 / (n - 1) as f64 - 0.5) * m.b;
                // punctul feței de capăt adus în lungul axei pe fața plăcii (capăt tăiat
                // paralel cu placa)
                let p0 = add3(m.origin, add3(scale3(nh, y), scale3(bd, z)));
                let (e, _, _) = pr.mframes[ct.member];
                let den = dot3(e, pf.n);
                let gap = pf.local(p0)[2] - side * sp.plates[ct.plate].t / 2.0;
                let p = if den.abs() > 0.1 {
                    sub3(p0, scale3(e, gap / den))
                } else {
                    p0
                };
                cps.push(Cp {
                    member: ct.member,
                    plate: ct.plate,
                    p,
                    dir,
                    k,
                });
            }
        }
    }
    cps
}

/// Cedările fragile ale lemnului: despicarea (EC5 8.1.4) și ruperea în bloc (Anexa A).
/// `on_timber` = forța laterală a fiecărei tije pe lemn [N].
fn brittle_checks(
    sp: &AssemblySpec,
    pr: &Prepared,
    mi: usize,
    on_timber: &[V3],
    kmod: f64,
    out: &mut Vec<CheckResult>,
) {
    /// Sub atât [N] forța e zgomot numeric
    const NOISE: f64 = 1.0;
    let m = &sp.members[mi];
    let (e, nh, bd) = pr.mframes[mi];
    let props = m.material.props();
    // tijele piesei pe grupuri, cu fața străpunsă: direcția y a feței și lățimea piesei ⟂ pe ea
    struct Set {
        fx: Vec<usize>,
        on_b: bool,
        s: (f64, f64),
    }
    let mut sets: Vec<Set> = Vec::new();
    for gi in (0..sp.groups.len()).filter(|&g| sp.groups[g].member == mi) {
        let fx: Vec<usize> = (0..pr.fx.len()).filter(|&i| pr.fx[i].group == gi).collect();
        let Some(&first) = fx.first() else { continue };
        let f0 = &pr.fx[first];
        // fața laterală (y pe h) sau fața de sus / de jos (y pe b)
        let on_b = dot3(f0.nrm, bd).abs() < dot3(f0.nrm, nh).abs();
        let s = fx
            .iter()
            .map(|&i| pr.fx[i].s)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |a, s| {
                (a.0.min(s), a.1.max(s))
            });
        // ruperea în bloc: pe fiecare față, cu forța dusă de tijele ei
        if !m.continuous {
            let n = -fx.iter().map(|&i| dot3(on_timber[i], e)).sum::<f64>();
            let pts: Vec<P2> = fx.iter().map(|&i| [pr.fx[i].s, pr.fx[i].y]).collect();
            if n > NOISE {
                out.extend(block_shear(
                    &f0.js,
                    &pts,
                    n,
                    1.0,
                    wc_common::units::in_n_mm2(props.f_t0_k),
                    wc_common::units::in_n_mm2(props.f_v_k),
                    kmod,
                    format!(
                        "Ruperea în bloc a lemnului din dreptul tijelor ({})",
                        sp.plates[sp.groups[gi].plate].name
                    ),
                ));
            }
        }
        // despicarea: grupurile din același loc (cele două fețe) împing împreună
        let near = |q: &Set| {
            let depth = if on_b { m.b } else { m.h };
            q.on_b == on_b && s.0 - q.s.1 < depth && q.s.0 - s.1 < depth
        };
        let mut joined = Set { fx, on_b, s };
        while let Some(k) = sets.iter().position(near) {
            let q = sets.swap_remove(k);
            joined.s = (joined.s.0.min(q.s.0), joined.s.1.max(q.s.1));
            joined.fx.extend(q.fx);
        }
        sets.push(joined);
    }
    for q in &sets {
        let (dir, depth, width) = if q.on_b {
            (bd, m.b, m.h)
        } else {
            (nh, m.h, m.b)
        };
        let fy: f64 = q.fx.iter().map(|&i| dot3(on_timber[i], dir)).sum();
        if fy.abs() > NOISE {
            out.extend(splitting(
                width,
                depth,
                q.fx.iter().map(|&i| pr.fx[i].y),
                fy,
                if m.continuous { 0.5 } else { 1.0 },
                kmod,
                &m.name,
            ));
        }
    }
}

fn run_case(
    sp: &AssemblySpec,
    pr: &Prepared,
    c: &AsmCase,
    notes: &mut Vec<String>,
) -> AsmCaseResult {
    run_case_with(sp, pr, pr.shell.as_ref(), c, notes)
}

/// Ipoteza cu un model FE al oțelului dat (cel elastic sau unul plastificat).
fn run_case_with(
    sp: &AssemblySpec,
    pr: &Prepared,
    sh: Option<&shellfe::ShellModel>,
    c: &AsmCase,
    notes: &mut Vec<String>,
) -> AsmCaseResult {
    let nm = sp.members.len();
    let ndof = 6 * nm + pr.nd;
    let mut groups: Vec<(String, Vec<CheckResult>)> = Vec::new();
    // încărcările pieselor [N, Nmm]
    let mut load = vec![0.0; ndof];
    for (i, m) in sp.members.iter().enumerate() {
        let f = c.forces.get(i).copied().unwrap_or_default();
        let (e, nh, bd) = pr.mframes[i];
        let fv = add3(add3(scale3(e, f.n), scale3(nh, f.v)), scale3(bd, f.vb));
        let mv = add3(scale3(bd, f.m), scale3(nh, f.mb));
        for k in 0..3 {
            load[6 * i + k] = fv[k] * 1000.0;
            load[6 * i + 3 + k] = mv[k] * 1e6;
        }
        let _ = m;
    }
    let kmods: Vec<f64> = sp
        .members
        .iter()
        .map(|m| k_mod(m.material.kind(), sp.service_class, c.duration))
        .collect();

    let cps = contact_points(sp, pr);
    let support = sp.support.filter(|&s| s < nm);
    // piesa metalică liberă și rigidă: 6 grade de libertate proprii (referința în origine)
    let rigid_steel = (sh.is_none() && support.is_some()).then_some(ndof);
    let ntot = ndof + sh.map(|s| s.m).unwrap_or(0) + if rigid_steel.is_some() { 6 } else { 0 };
    if let Some(s) = support {
        for k in 0..6 {
            load[6 * s + k] = 0.0;
        }
    }
    load.resize(ntot, 0.0);
    let mut conc_on: Vec<bool> = sh.map(|s| vec![true; s.conc.len()]).unwrap_or_default();
    let mut anch_on: Vec<bool> = sh.map(|s| vec![true; s.anch.len()]).unwrap_or_default();
    // interfața FE a punctului k al tijei i, a contactului i (NONE = placă rigidă)
    let pt_if = |i: usize, k: usize| sh.map(|s| s.fast[i][k]).unwrap_or(usize::MAX);
    let ct_if = |i: usize| sh.map(|s| s.contact[i]).unwrap_or(usize::MAX);
    // deplasarea relativă a fiecărui punct de tijă: piesa (corp rigid + deformația locală a
    // lemnului în FE) minus placa (FE) — ca termeni (grad, coeficient 3D)
    let pms: Vec<Vec<Vec<(usize, V3)>>> = pr
        .fx
        .iter()
        .enumerate()
        .map(|(i, f)| {
            f.points
                .iter()
                .enumerate()
                .map(|(k, (_, p))| {
                    let t = tmat(*p, sp.members[f.member].origin);
                    let mut v: Vec<(usize, V3)> = (0..6)
                        .map(|j| (6 * f.member + j, [t[0][j], t[1][j], t[2][j]]))
                        .collect();
                    if let Some((b, e, w)) = pr.fx_delta[i] {
                        v.push((6 * nm + b, e));
                        v.push((6 * nm + b + 1, w));
                    }
                    let fi = pt_if(i, k);
                    if fi != usize::MAX {
                        for c in 0..3 {
                            let mut u = [0.0; 3];
                            u[c] = -1.0;
                            v.push((ndof + fi + c, u));
                        }
                    } else if let Some(sb) = rigid_steel {
                        let ts = tmat(*p, [0.0; 3]);
                        v.extend((0..6).map(|j| (sb + j, [-ts[0][j], -ts[1][j], -ts[2][j]])));
                    }
                    v
                })
                .collect()
        })
        .collect();
    let pm_disp = |q: &[f64], pm: &[(usize, V3)]| -> V3 {
        pm.iter()
            .fold([0.0; 3], |a, &(d, c)| add3(a, scale3(c, q[d])))
    };
    // contactele, la fel: piesa minus placa (y în lungul lui dir, sau corpul rigid liber)
    let cpms: Vec<Vec<(usize, V3)>> = cps
        .iter()
        .enumerate()
        .map(|(i, cp)| {
            let t = tmat(cp.p, sp.members[cp.member].origin);
            let mut v: Vec<(usize, V3)> = (0..6)
                .map(|j| (6 * cp.member + j, [t[0][j], t[1][j], t[2][j]]))
                .collect();
            let f = ct_if(i);
            if f != usize::MAX {
                v.push((ndof + f, scale3(cp.dir, -1.0)));
            } else if let Some(sb) = rigid_steel {
                let ts = tmat(cp.p, [0.0; 3]);
                v.extend((0..6).map(|j| (sb + j, [-ts[0][j], -ts[1][j], -ts[2][j]])));
            }
            v
        })
        .collect();
    let rel_n = |q: &[f64], i: usize| -> f64 { dot3(pm_disp(q, &cpms[i]), cps[i].dir) };

    let nf = pr.fx.len();
    let mut k_lat: Vec<f64> = pr.fx.iter().map(|f| f.k_lat).collect();
    let mut active: Vec<bool> = vec![true; cps.len()];
    let mut q = vec![0.0; ntot];
    let mut converged = false;
    let mut singular = false;
    let mut caps: Vec<(f64, bool, String, f64)> = vec![(0.0, false, String::new(), 0.0); nf];
    for it in 0..150 {
        let mut kg = vec![vec![0.0; ntot]; ntot];
        for (i, f) in pr.fx.iter().enumerate() {
            let k = spring_k(f.nrm, k_lat[i], f.k_ax);
            for pm in &pms[i] {
                for &(a, ca) in pm {
                    let kc = mat_vec(&k, ca);
                    for &(b, cb) in pm {
                        kg[a][b] += dot3(kc, cb);
                    }
                }
            }
        }
        // lemnul în FE: rigiditatea condensată pe δ
        {
            let mut base = 6 * nm;
            for t in &pr.timber {
                let n2 = t.k.len();
                for a in 0..n2 {
                    for b in 0..n2 {
                        kg[base + a][base + b] += t.k[a][b];
                    }
                }
                base += n2;
            }
        }
        for (i, cp) in cps.iter().enumerate() {
            if active[i] {
                for &(a, ca) in &cpms[i] {
                    let ka = cp.k * dot3(ca, cp.dir);
                    for &(b, cb) in &cpms[i] {
                        kg[a][b] += ka * dot3(cb, cp.dir);
                    }
                }
            }
        }
        if let Some(s) = sh {
            for a in 0..s.m {
                for b in 0..s.m {
                    kg[ndof + a][ndof + b] += s.s[a][b];
                }
            }
            for (k, c) in s.conc.iter().enumerate() {
                if conc_on[k] {
                    kg[ndof + c.0][ndof + c.0] += c.2;
                }
            }
            let nrm = pr.frames[sp.anchor_plate.min(sp.plates.len().saturating_sub(1))].n;
            for (k, &fi) in s.anch.iter().enumerate() {
                let ka = if anch_on[k] { s.ka } else { 0.0 };
                let km = spring_k(nrm, s.ks, ka);
                for a in 0..3 {
                    for b in 0..3 {
                        kg[ndof + fi + a][ndof + fi + b] += km[a][b];
                    }
                }
            }
        }
        // o rigiditate foarte mică pe fiecare grad de libertate (piesele fără legături ies
        // „mecanism” prin deplasări uriașe, nu prin matrice singulară)
        for (i, row) in kg.iter_mut().enumerate() {
            row[i] += 1e-6;
        }
        // piesa-reazem: ținută fix
        if let Some(sm) = support {
            for d in 6 * sm..6 * sm + 6 {
                for (r, row) in kg.iter_mut().enumerate() {
                    row[d] = 0.0;
                    if r == d {
                        row.iter_mut().for_each(|x| *x = 0.0);
                    }
                }
                kg[d][d] = 1.0;
            }
        }
        // F_resort pe piesă = −K·d ⇒ K·q = încărcarea
        let Some(sol) = solve_dense(kg, load.clone()) else {
            singular = true;
            break;
        };
        q = sol;
        let mut change = 0.0f64;
        let mut new_k = k_lat.clone();
        for (i, f) in pr.fx.iter().enumerate() {
            // deplasarea laterală medie a tijei
            let mut dl = [0.0; 3];
            for (kp_, _) in f.points.iter().enumerate() {
                let d = pm_disp(&q, &pms[i][kp_]);
                let lat = sub3(d, scale3(f.nrm, dot3(d, f.nrm)));
                dl = add3(dl, scale3(lat, 1.0 / f.points.len() as f64));
            }
            let (e, _, _) = pr.mframes[f.member];
            let alpha = alpha_to(e, dl);
            let (rd, ductile, mode) = lateral_rd(f, pr.kef[f.group], alpha, kmods[f.member]);
            caps[i] = (rd, ductile, mode, alpha);
            let springs = f.points.len() as f64;
            let fl = f.k_lat * norm3(dl) * springs;
            let kk = if sp.plastic && ductile && fl > rd && norm3(dl) > 0.0 {
                rd / springs / norm3(dl)
            } else {
                f.k_lat
            };
            let kk = if it > 10 { 0.5 * (k_lat[i] + kk) } else { kk };
            change = change.max((kk - k_lat[i]).abs() / f.k_lat);
            new_k[i] = kk;
        }
        let mut flips = false;
        for (i, act) in active.iter_mut().enumerate() {
            let a = rel_n(&q, i) < 0.0;
            if a != *act {
                flips = true;
                *act = a;
            }
        }
        if let Some(s) = sh {
            for (k, c) in s.conc.iter().enumerate() {
                let on = q[ndof + c.0] < 0.0;
                if on != conc_on[k] {
                    conc_on[k] = on;
                    flips = true;
                }
            }
            let nrm = pr.frames[sp.anchor_plate.min(sp.plates.len().saturating_sub(1))].n;
            for (k, &fi) in s.anch.iter().enumerate() {
                let on = dot3([q[ndof + fi], q[ndof + fi + 1], q[ndof + fi + 2]], nrm) > 0.0;
                if on != anch_on[k] {
                    anch_on[k] = on;
                    flips = true;
                }
            }
        }
        k_lat = new_k;
        if change < 1e-5 && !flips {
            converged = true;
            break;
        }
    }

    // forțele pe tije, pe plăci
    let mut plate_loads: Vec<Wrench> = vec![Wrench::default(); sp.plates.len()];
    let mut point_loads: Vec<Vec<(V3, V3)>> = vec![Vec::new(); sp.plates.len()];
    let mut fres: Vec<AsmFastenerResult> = Vec::with_capacity(nf);
    // forța laterală a fiecărei tije pe lemn [N]
    let mut on_timber: Vec<V3> = Vec::with_capacity(nf);
    let mut max_slip = 0.0f64;
    let mut plate_bearing: Vec<(usize, f64, P2, f64)> = Vec::new();
    for (i, f) in pr.fx.iter().enumerate() {
        let ks = spring_k(f.nrm, k_lat[i], f.k_ax);
        let mut flat = [0.0; 3];
        let mut fax = 0.0;
        let mut dl_max = 0.0f64;
        for (kp_, (pi, p)) in f.points.iter().enumerate() {
            let d = pm_disp(&q, &pms[i][kp_]);
            let fp = mat_vec(&ks, d); // forța pe placă
            plate_loads[*pi].add(Wrench::at(fp, *p));
            point_loads[*pi].push((fp, *p));
            let lat = sub3(fp, scale3(f.nrm, dot3(fp, f.nrm)));
            flat = add3(flat, lat);
            fax += dot3(fp, f.nrm);
            let dl = sub3(d, scale3(f.nrm, dot3(d, f.nrm)));
            dl_max = dl_max.max(norm3(dl));
            // strivirea găurii din placă
            let fr = &pr.frames[*pi];
            let l = fr.local(*p);
            plate_bearing.push((*pi, norm3(lat), [l[0], l[1]], sp.groups[f.group].fastener.d));
        }
        on_timber.push(scale3(flat, -1.0));
        let (rd, ductile, _, alpha) = caps[i].clone();
        let plastic = sp.plastic && ductile && k_lat[i] < f.k_lat * 0.999;
        if plastic {
            max_slip = max_slip.max(dl_max);
        }
        fres.push(AsmFastenerResult {
            group: f.group,
            f_lat: norm3(flat) / 1000.0,
            f_ax: fax.abs() / 1000.0,
            rd: rd / 1000.0,
            alpha,
            utilization: ratio(norm3(flat), rd),
            plastic,
        });
    }
    let mut contact_force: Vec<(usize, usize, f64)> = Vec::new();
    for (i, cp) in cps.iter().enumerate() {
        if !active[i] {
            continue;
        }
        let fn_ = cp.k * rel_n(&q, i); // < 0: compresiune
        let fp = scale3(cp.dir, fn_);
        plate_loads[cp.plate].add(Wrench::at(fp, cp.p));
        point_loads[cp.plate].push((fp, cp.p));
        match contact_force
            .iter_mut()
            .find(|x| x.0 == cp.member && x.1 == cp.plate)
        {
            Some(x) => x.2 += -fn_,
            None => contact_force.push((cp.member, cp.plate, -fn_)),
        }
    }
    // echilibrul pieselor
    let mut mechanism = singular || !converged;
    for (i, m) in sp.members.iter().enumerate() {
        let tr = norm3([q[6 * i], q[6 * i + 1], q[6 * i + 2]]);
        if tr > 50.0 {
            mechanism = true;
            notes.push(format!(
                "{}: piesa nu e ținută în toate direcțiile (deplasare {:.0} mm): adaugă tije sau un contact.",
                m.name, tr
            ));
        }
    }
    if max_slip > sp.slip_limit {
        mechanism = true;
    }

    // ---- lemnul și tijele ----
    let mut timber_util: Vec<Vec<f64>> = Vec::new();
    for (mi, m) in sp.members.iter().enumerate() {
        let mut ch: Vec<CheckResult> = Vec::new();
        let (e, _, _) = pr.mframes[mi];
        let props = m.material.props();
        let rho_k = wc_common::units::in_kg_m3(props.rho_k);
        let gm_t = gamma_m(m.material.kind());
        for (gi, g) in sp.groups.iter().enumerate() {
            if g.member != mi {
                continue;
            }
            let idx: Vec<usize> = (0..nf).filter(|&i| pr.fx[i].group == gi).collect();
            if idx.is_empty() {
                continue;
            }
            let title = format!(
                "{} Ø{} în {} ({})",
                g.fastener.kind.label(),
                g.fastener.d,
                sp.plates[g.plate].name,
                match g.layout {
                    AsmLayout::Single => "o tăietură",
                    AsmLayout::Through { .. } => "plăci pe ambele fețe",
                    AsmLayout::Slot => "placă în fantă",
                }
            );
            // capacitatea laterală (+ axială)
            let worst = idx
                .iter()
                .copied()
                .max_by(|&a, &b| fres[a].utilization.total_cmp(&fres[b].utilization))
                .unwrap_or(idx[0]);
            let r = &fres[worst];
            let f = &pr.fx[worst];
            let fk = g.fastener.kind;
            let lat_u = r.utilization;
            let mut u = lat_u;
            let mut vals = vec![
                v("F_v,Ed", r.f_lat, "kN"),
                v("α", r.alpha, "°"),
                v("F_v,Rd", r.rd, "kN"),
                v("kmod", kmods[mi], ""),
            ];
            let axial_kind = matches!(
                fk,
                FastenerKind::Screw | FastenerKind::NailRing | FastenerKind::NailSmooth
            ) || (fk == FastenerKind::Bolt && g.layout == AsmLayout::Single);
            if axial_kind && g.layout == AsmLayout::Single {
                let ang = 90.0 - alpha_to(e, f.nrm);
                let fc90 = wc_common::units::in_n_mm2(props.f_c90_k);
                let ax = axial_capacity(&g.fastener, rho_k, 2000.0, f.t_pen, 1e3, ang, fc90);
                let rax = (kmods[mi] * ax.f_ax_rk / GAMMA_M_CONNECTIONS).min(ax.steel_rd);
                let fax_max = idx.iter().map(|&i| fres[i].f_ax).fold(0.0, f64::max);
                let ua = ratio(fax_max * 1000.0, rax);
                u = match fk {
                    FastenerKind::NailSmooth => lat_u + ua,
                    FastenerKind::Bolt => lat_u.max(ua),
                    _ => (lat_u * lat_u + ua * ua).sqrt(),
                };
                vals.push(v("F_ax,Ed", fax_max, "kN"));
                vals.push(v("F_ax,Rd", rax / 1000.0, "kN"));
            }
            ch.push(CheckResult::new_or_zero(
                if axial_kind && g.layout == AsmLayout::Single {
                    "EC5 8.2.3, 8.7.3"
                } else {
                    "EC5 8.2.3"
                },
                format!("{title}: tija cea mai solicitată"),
                u,
                vals,
            ));
            // distanțele (EC5 Tabel 8.2 / 8.4 / 8.5), la unghiul și sensul forței din ipoteză
            let spacing_on = match sp.spacing {
                SpacingCheck::All => true,
                SpacingCheck::Loaded => lat_u >= 0.10,
                SpacingCheck::Off => false,
            };
            if !spacing_on {
                continue;
            }
            let steel = true;
            let mut req = [0.0f64; 4];
            let mut have = [f64::INFINITY; 4];
            for &i in &idx {
                let fi = &pr.fx[i];
                let fl = fres[i].f_lat;
                let alpha = fres[i].alpha;
                let ms = min_spacing(&g.fastener, rho_k, alpha, steel);
                req[0] = req[0].max(ms.a1);
                req[1] = req[1].max(ms.a2);
                // forța tijei pe lemn: opusă celei pe placă
                let d = pm_disp(&q, &pms[i][0]);
                let to_end = dot3(d, e) < 0.0 && fl > 1e-6;
                let (_, nh, bd) = pr.mframes[mi];
                let wdir = if dot3(fi.nrm, bd).abs() >= dot3(fi.nrm, nh).abs() {
                    nh
                } else {
                    bd
                };
                let to_edge = dot3(d, wdir) * fi.y.signum() > 0.0 && fl > 1e-6;
                if !sp.members[mi].continuous {
                    req[2] = req[2].max(if to_end { ms.a3_t } else { ms.a3_c });
                    have[2] = have[2].min(fi.s);
                }
                req[3] = req[3].max(if to_edge { ms.a4_t } else { ms.a4_c });
                have[3] = have[3].min(fi.face / 2.0 - fi.y.abs());
                for &j in &idx {
                    if j == i || g.staggered {
                        continue;
                    }
                    let fj = &pr.fx[j];
                    if (fj.y - fi.y).abs() < 1.0 {
                        have[0] = have[0].min((fj.s - fi.s).abs());
                    } else {
                        have[1] = have[1].min((fj.y - fi.y).abs());
                    }
                }
            }
            let names = ["a1", "a2", "a3", "a4"];
            let mut us = 0.0f64;
            let mut sv = Vec::new();
            for k in 0..4 {
                if have[k].is_finite() {
                    us = us.max(ratio(req[k], have[k].max(0.0)));
                    sv.push(v(names[k], have[k], "mm"));
                    sv.push(v(&format!("{},min", names[k]), req[k], "mm"));
                }
            }
            if g.staggered {
                let pts: Vec<P2> = idx.iter().map(|&i| [pr.fx[i].s, pr.fx[i].y]).collect();
                if let Some((u, pair)) = closest_pair(&pts, req[0], req[1]) {
                    us = us.max(u);
                    sv.extend(pair);
                }
            }
            if !sv.is_empty() {
                ch.push(CheckResult::new_or_zero(
                    "EC5 Tabel 8.2–8.6",
                    format!("{title}: distanțe minime"),
                    us,
                    sv,
                ));
            }
        }
        brittle_checks(sp, pr, mi, &on_timber, kmods[mi], &mut ch);
        // contactul pe capăt (EC5 6.16)
        for &(cm, cpl, fc) in &contact_force {
            if cm != mi || fc <= 0.0 {
                continue;
            }
            let pf = &pr.frames[cpl];
            let theta = alpha_to(e, pf.n);
            let th = theta.to_radians();
            let a = m.b * m.h / th.cos().max(0.1);
            let sigma = fc / a;
            let fc0d = kmods[mi] * wc_common::units::in_n_mm2(props.f_c0_k) / gm_t;
            let fc90d = kmods[mi] * wc_common::units::in_n_mm2(props.f_c90_k) / gm_t;
            let fca = fc0d / (fc0d / fc90d * th.sin().powi(2) + th.cos().powi(2));
            ch.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                format!("Capătul piesei apasă pe {}", sp.plates[cpl].name),
                ratio(sigma, fca),
                vec![
                    v("F_c", fc / 1000.0, "kN"),
                    v("A", a, "mm²"),
                    v("σc,α,d", sigma, "N/mm²"),
                    v("α", theta, "°"),
                    v("fc,α,d", fca, "N/mm²"),
                ],
            ));
        }
        // întinderea pe secțiunea netă
        let nf_ = c.forces.get(mi).map(|f| f.n).unwrap_or(0.0);
        if nf_ > 0.0 {
            let mut worst = 0.0f64;
            for fi in pr.fx.iter().filter(|f| f.member == mi) {
                let g = &sp.groups[fi.group];
                let hole = match g.fastener.kind {
                    FastenerKind::Bolt => g.fastener.d + 1.0,
                    FastenerKind::Dowel => g.fastener.d,
                    _ if g.fastener.d > 6.0 => g.fastener.d,
                    _ => 0.0,
                };
                let depth = match g.layout {
                    AsmLayout::Single => fi.t_pen,
                    _ => fi.js.member1.t,
                };
                let sec: f64 = pr
                    .fx
                    .iter()
                    .filter(|o| o.member == mi && (o.s - fi.s).abs() < g.fastener.d)
                    .map(|_| hole * depth)
                    .sum();
                let slot = if g.layout == AsmLayout::Slot {
                    (sp.plates[g.plate].t + 2.0) * fi.face
                } else {
                    0.0
                };
                worst = worst.max(sec + slot);
            }
            let an = m.b * m.h - worst;
            let ft = kmods[mi] * wc_common::units::in_n_mm2(props.f_t0_k) / gm_t;
            let s = nf_ * 1000.0 / an.max(1.0);
            ch.push(CheckResult::new_or_zero(
                "EC5 6.1.2",
                "Întinderea pe secțiunea netă",
                ratio(s, ft),
                vec![
                    v("N", nf_, "kN"),
                    v("A_net", an, "mm²"),
                    v("σt,0,d", s, "N/mm²"),
                    v("ft,0,d", ft, "N/mm²"),
                ],
            ));
        }
        if max_slip > sp.slip_limit {
            ch.push(CheckResult::new_or_zero(
                "nod",
                "Lunecarea tijelor plasticizate",
                ratio(max_slip, sp.slip_limit),
                vec![v("δ", max_slip, "mm"), v("δu", sp.slip_limit, "mm")],
            ));
        }
        if let Some((ti, t)) = pr.timber.iter().enumerate().find(|x| x.1.member == mi) {
            let base = 6 * nm + pr.timber[..ti].iter().map(|x| x.k.len()).sum::<usize>();
            let (tc, tu) = t.checks(sp, &q[base..base + t.k.len()], kmods[mi]);
            ch.extend(tc);
            timber_util.push(tu);
        }
        if !ch.is_empty() {
            groups.push((m.name.clone(), ch));
        }
    }

    // ---- plăcile și sudurile ----
    let np = sp.plates.len();
    let fyd = sp.f_y / GAMMA_M0;
    let mut steel_checks: Vec<CheckResult> = Vec::new();
    for &i in &pr.order {
        let pl = &sp.plates[i];
        // strivirea găurilor (EN 1993-1-8 Tabel 3.4, k1 = 2,5, αb = min(e/3d0; 1))
        let mut ub = 0.0f64;
        let mut ub_vals = Vec::new();
        for &(pi, f, p, d) in &plate_bearing {
            if pi != i {
                continue;
            }
            let fake = Fastener::new(FastenerKind::Bolt, d, 0.0, 800.0);
            let d0 = hole_steel(&fake);
            let e = edge_dist(&pl.outline, p);
            let ab = (e / (3.0 * d0)).min(1.0);
            let fb = 2.5 * ab * sp.f_u * d * pl.t / GAMMA_M2;
            let u = ratio(f, fb);
            if u > ub {
                ub = u;
                ub_vals = vec![
                    v("F_b,Ed", f / 1000.0, "kN"),
                    v("e", e, "mm"),
                    v("d0", d0, "mm"),
                    v("αb", ab, ""),
                    v("F_b,Rd", fb / 1000.0, "kN"),
                ];
            }
        }
        if !ub_vals.is_empty() {
            steel_checks.push(CheckResult::new_or_zero(
                "EN 1993-1-8 Tabel 3.4",
                format!("{}: strivirea găurilor", pl.name),
                ub,
                ub_vals,
            ));
        }
    }
    // subarborii (placa și plăcile sudate pe ea, în jos)
    let mut sub_list: Vec<Vec<usize>> = (0..np).map(|i| vec![i]).collect();
    for &i in pr.order.iter().rev() {
        if let Some(p) = sp.plates[i].parent {
            let v = sub_list[i].clone();
            sub_list[p].extend(v);
        }
    }
    // legătura placă → placă-părinte: grupul de suduri cuprinde cordoanele tuturor plăcilor din
    // subarbore care ating placa-părinte (ex. rigidizările pe placa de bază); partea dusă de
    // ele trece direct și nu mai trece prin sudura lor pe placa de deasupra
    let mut transfer: Vec<Wrench> = vec![Wrench::default(); np];
    let mut root_load: Vec<Wrench> = vec![Wrench::default(); np];
    for &c in pr.order.iter().filter(|_| sh.is_none()) {
        let Some(p) = sp.plates[c].parent else {
            continue;
        };
        let pf = &pr.frames[p];
        let mut w = Wrench::default();
        for &y in &sub_list[c] {
            w.add(plate_loads[y]);
            w.f = sub3(w.f, transfer[y].f);
            w.m = sub3(w.m, transfer[y].m);
        }
        let mut cords: Vec<(usize, WLine)> = Vec::new();
        let mut secs: Vec<WLine> = Vec::new();
        let mut fibers: Vec<(usize, P2)> = Vec::new();
        let mut lengths = 0.0;
        for &y in &sub_list[c] {
            for (t, wd) in &pr.welds[y] {
                if *t != p {
                    continue;
                }
                cords.extend(wd.cordons.iter().map(|l| (y, *l)));
                secs.extend(wd.section.iter().copied());
                fibers.extend(wd.fibers.iter().map(|q| (y, *q)));
                lengths += wd.length;
            }
        }
        if cords.is_empty() {
            continue;
        }
        let others: Vec<&str> = {
            let mut o: Vec<usize> = cords.iter().map(|x| x.0).filter(|&y| y != c).collect();
            o.sort();
            o.dedup();
            o.iter().map(|&y| sp.plates[y].name.as_str()).collect()
        };
        let fl = pf.comps(w.f);
        let ml = pf.comps(w.moment_about(pf.o));
        let lines: Vec<WLine> = cords.iter().map(|x| x.1).collect();
        let (field, ok) = line_field(&lines, fl, ml);
        let mut uw = 0.0f64;
        let (mut fmax, mut fr_gov, mut a_gov) = (0.0f64, 0.0, 0.0);
        for (y, l) in &cords {
            let fwr = fillet_rd(sp.plates[*y].weld_a, sp.f_u);
            for q in [l.a, l.b] {
                let f = norm3(field(q));
                if ratio(f, fwr) >= uw {
                    uw = ratio(f, fwr);
                    fmax = f;
                    fr_gov = fwr;
                    a_gov = sp.plates[*y].weld_a;
                }
            }
        }
        let lap = pr.welds[c].iter().any(|(t, wd)| *t == p && wd.lap);
        steel_checks.push(CheckResult::new_or_zero(
            "EN 1993-1-8 4.5.3.3",
            format!(
                "Sudura {}{} pe {} ({})",
                sp.plates[c].name,
                if others.is_empty() {
                    String::new()
                } else {
                    format!(" + {}", others.join(", "))
                },
                sp.plates[p].name,
                if lap {
                    "de jur împrejur"
                } else {
                    "pe ambele fețe"
                }
            ),
            if ok { uw } else { f64::INFINITY },
            vec![
                v("L", lengths, "mm"),
                v("a", a_gov, "mm"),
                v("F", norm3(w.f) / 1000.0, "kN"),
                v("f_w,Ed", fmax, "N/mm"),
                v("F_w,Rd", fr_gov, "N/mm"),
            ],
        ));
        if !ok {
            notes.push(format!(
                "Sudura {} pe {} nu poate prelua momentul (cordoane pe o singură linie).",
                sp.plates[c].name, sp.plates[p].name
            ));
        }
        // ce trece direct prin cordoanele plăcilor de mai jos
        for y in sub_list[c].iter().copied().filter(|&y| y != c) {
            let mut t = Wrench::default();
            for (_, l) in cords.iter().filter(|x| x.0 == y) {
                let len = (l.b[0] - l.a[0]).hypot(l.b[1] - l.a[1]);
                let mid = [(l.a[0] + l.b[0]) / 2.0, (l.a[1] + l.b[1]) / 2.0];
                for (q, k) in [(l.a, 1.0), (mid, 4.0), (l.b, 1.0)] {
                    let fq = field(q);
                    let fg = add3(
                        add3(scale3(pf.u, fq[0]), scale3(pf.v, fq[1])),
                        scale3(pf.n, fq[2]),
                    );
                    t.add(Wrench::at(scale3(fg, len * k / 6.0), pf.to_global(q)));
                }
            }
            transfer[y].add(t);
        }
        // secțiunea plăcilor la sudură (von Mises)
        if !secs.is_empty() {
            let (sf, ok2) = line_field(&secs, fl, ml);
            let mut per: Vec<(usize, f64, f64, f64)> = Vec::new();
            for (y, q) in &fibers {
                let s3 = sf(*q);
                let vm = (s3[2] * s3[2] + 3.0 * (s3[0] * s3[0] + s3[1] * s3[1])).sqrt();
                match per.iter_mut().find(|x| x.0 == *y) {
                    Some(x) if x.1 >= vm => {}
                    Some(x) => *x = (*y, vm, s3[2], s3[0].hypot(s3[1])),
                    None => per.push((*y, vm, s3[2], s3[0].hypot(s3[1]))),
                }
            }
            for (y, vm, sn, st) in per {
                steel_checks.push(CheckResult::new_or_zero(
                    "EN 1993-1-1 6.2.1 (6.1)",
                    format!(
                        "{}: secțiunea plăcii la sudura pe {}",
                        sp.plates[y].name, sp.plates[p].name
                    ),
                    if ok2 { ratio(vm, fyd) } else { f64::INFINITY },
                    vec![
                        v("σ", sn, "N/mm²"),
                        v("τ", st, "N/mm²"),
                        v("σ_vm", vm, "N/mm²"),
                        v("fy/γM0", fyd, "N/mm²"),
                    ],
                ));
            }
        }
    }
    // ce ajunge pe fiecare placă-rădăcină
    for &i in &pr.order {
        if sp.plates[i].parent.is_none() {
            for &y in &sub_list[i] {
                root_load[i].add(plate_loads[y]);
            }
        }
    }
    let mut plate_vm = Vec::new();
    let mut plate_u = Vec::new();
    let mut fe_u = Vec::new();
    if let Some(s) = sh {
        let u_fe = s.recover(&q[ndof..]);
        plate_u = s.node_disp(&u_fe);
        let (ch, vm) = s.steel_checks(sp, pr, &u_fe);
        steel_checks.extend(ch);
        plate_vm = vm;
        fe_u = u_fe;
    }
    if !steel_checks.is_empty() {
        groups.push(("Plăcile și sudurile".into(), steel_checks));
    }

    // ---- reazemele ----
    let mut reaction = Wrench::default();
    let mut bearing_pts: Vec<(P2, f64)> = Vec::new();
    for &i in &pr.order {
        if sp.plates[i].parent.is_some() {
            continue;
        }
        reaction.add(root_load[i]);
        match &sp.anchors {
            Some(a) if sp.anchor_plate == i && sh.is_some_and(|s| !s.anch.is_empty()) => {
                let s = sh.unwrap();
                let (ch, pts) = s.base_checks(sp, pr, a, &q[ndof..], &conc_on, &anch_on);
                bearing_pts = pts;
                groups.push((format!("{}: beton și ancore", sp.plates[i].name), ch));
            }
            Some(a) if sp.anchor_plate == i => {
                let (ch, pts) = base_plate(sp, pr, i, a, &root_load[i], &point_loads, notes);
                bearing_pts = pts;
                groups.push((format!("{}: beton și ancore", sp.plates[i].name), ch));
            }
            _ if support.is_some() => {}
            _ => notes.push(format!(
                "{} nu are ancore: e considerată prinsă rigid (reacțiunea în rezultate).",
                sp.plates[i].name
            )),
        }
    }
    if support.is_some() && sp.anchors.is_none() {
        // reacțiunea = ce trebuie să dea piesa-reazem: minus suma eforturilor aplicate
        reaction = Wrench::default();
        for (i, m) in sp.members.iter().enumerate() {
            let f = [load[6 * i], load[6 * i + 1], load[6 * i + 2]];
            let mm = [load[6 * i + 3], load[6 * i + 4], load[6 * i + 5]];
            let mut w = Wrench::at(f, m.origin);
            w.m = add3(w.m, mm);
            reaction.add(w);
        }
    }
    let mut utilization = groups
        .iter()
        .flat_map(|g| g.1.iter().map(|c| c.utilization))
        .fold(0.0, f64::max);
    if mechanism {
        utilization = f64::INFINITY;
        groups.push((
            "Echilibru".into(),
            vec![CheckResult::new_or_zero(
                "nod",
                "Piesele sunt ținute (fără mecanism)",
                f64::INFINITY,
                vec![v("δ", max_slip, "mm")],
            )],
        ));
    }
    AsmCaseResult {
        name: c.name.clone(),
        duration: c.duration,
        groups,
        fasteners: fres,
        reaction: [
            -reaction.f[0] / 1000.0,
            -reaction.f[1] / 1000.0,
            -reaction.f[2] / 1000.0,
            -reaction.m[0] / 1e6,
            -reaction.m[1] / 1e6,
            -reaction.m[2] / 1e6,
        ],
        bearing: bearing_pts,
        converged,
        mechanism,
        utilization,
        plate_vm,
        timber_util,
        plate_u,
        member_q: (0..nm)
            .map(|i| std::array::from_fn(|k| q[6 * i + k]))
            .collect(),
        fe_u,
        fe_ef: Vec::new(),
        alpha_cr: None,
        plate_buckle: Vec::new(),
    }
}

/// Placa de bază pe beton: resorturi de beton pe aria efectivă și ancore. Întoarce verificările
/// și presiunile (pentru desen).
fn base_plate(
    sp: &AssemblySpec,
    pr: &Prepared,
    i: usize,
    a: &Anchors,
    w: &Wrench,
    point_loads: &[Vec<(V3, V3)>],
    notes: &mut Vec<String>,
) -> (Vec<CheckResult>, Vec<(P2, f64)>) {
    let pl = &sp.plates[i];
    let f = &pr.frames[i];
    let mut ch = Vec::new();
    let fjd = f_jd(a.f_ck);
    let c = bearing_c(pl.t, sp.f_y, fjd);
    // amprentele: sudurile copiilor (± t/2) și contactele directe
    let mut feet: Vec<(P2, P2, f64)> = Vec::new();
    let mut aw = 0.0f64;
    for (j, ws) in pr.welds.iter().enumerate() {
        for (t, wj) in ws {
            if *t != i {
                continue;
            }
            aw = aw.max(sp.plates[j].weld_a);
            if wj.lap {
                feet.extend(wj.cordons.iter().map(|l| (l.a, l.b, 0.0)));
            } else {
                // mijlocul grosimii: media celor două linii ale secțiunii
                for pair in wj.section.chunks(2) {
                    if let [l0, l1] = pair {
                        let mid = |a: P2, b: P2| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                        feet.push((mid(l0.a, l1.a), mid(l0.b, l1.b), sp.plates[j].t / 2.0));
                    }
                }
            }
        }
    }
    for (pf, p) in &point_loads[i] {
        let _ = pf;
        let l = f.local(*p);
        feet.push(([l[0], l[1]], [l[0], l[1]], 0.0));
    }
    // rețeaua ariei efective
    let (mut u0, mut u1, mut v0, mut v1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for q in &pl.outline {
        u0 = u0.min(q[0]);
        u1 = u1.max(q[0]);
        v0 = v0.min(q[1]);
        v1 = v1.max(q[1]);
    }
    let hc = ((u1 - u0).min(v1 - v0) / 40.0).clamp(2.0, 10.0);
    let mut cells: Vec<P2> = Vec::new();
    let nu = ((u1 - u0) / hc).ceil() as usize;
    let nv = ((v1 - v0) / hc).ceil() as usize;
    for iu in 0..nu {
        for iv in 0..nv {
            let p = [u0 + (iu as f64 + 0.5) * hc, v0 + (iv as f64 + 0.5) * hc];
            if !inside(&pl.outline, p) {
                continue;
            }
            if feet.is_empty() || feet.iter().any(|(a, b, h)| seg_dist(p, *a, *b) <= h + c) {
                cells.push(p);
            }
        }
    }
    let a_eff = cells.len() as f64 * hc * hc;
    let kc = 100.0 * hc * hc;
    let des_h = a.design.as_ref().map(|d| d.h_ef).unwrap_or(10.0 * a.d);
    let ka = 210_000.0 * crate::steel::stress_area(a.d) / (des_h + pl.t);
    for p in &a.positions {
        if !inside(&pl.outline, *p) {
            ch.push(CheckResult::new_or_zero(
                "ancore",
                "Ancorele sunt pe placa de bază",
                f64::INFINITY,
                vec![v("u", p[0], "mm"), v("v", p[1], "mm")],
            ));
        }
    }
    // încărcarea pe placă: forța pe care piesa o dă plăcii
    let fl = f.comps(w.f);
    let ml = f.comps(w.moment_about(f.o));
    let rhs = [fl[2], -ml[1], ml[0]];
    let mut conc = vec![true; cells.len()];
    let mut anch = vec![true; a.positions.len()];
    let mut x = [0.0; 3];
    let mut ok = false;
    for _ in 0..60 {
        let mut k = [[0.0; 3]; 3];
        let mut add = |p: P2, kk: f64| {
            let r = [1.0, p[0], p[1]];
            for a_ in 0..3 {
                for b in 0..3 {
                    k[a_][b] += kk * r[a_] * r[b];
                }
            }
        };
        for (j, p) in cells.iter().enumerate() {
            if conc[j] {
                add(*p, kc);
            }
        }
        for (j, p) in a.positions.iter().enumerate() {
            if anch[j] {
                add(*p, ka);
            }
        }
        let (sol, good) = solve3(k, rhs);
        let Some(s) = sol else { break };
        if !good {
            break;
        }
        x = s;
        let dl = |p: &P2| x[0] + x[1] * p[0] + x[2] * p[1];
        let mut flips = false;
        for (j, p) in cells.iter().enumerate() {
            let on = dl(p) < 0.0;
            if on != conc[j] {
                conc[j] = on;
                flips = true;
            }
        }
        for (j, p) in a.positions.iter().enumerate() {
            let on = dl(p) > 0.0;
            if on != anch[j] {
                anch[j] = on;
                flips = true;
            }
        }
        if !flips {
            ok = true;
            break;
        }
    }
    let dl = |p: &P2| x[0] + x[1] * p[0] + x[2] * p[1];
    let mut sigma_max = 0.0f64;
    let mut pts = Vec::new();
    let mut c_force = 0.0;
    for (j, p) in cells.iter().enumerate() {
        let s = if conc[j] {
            (-dl(p) * 100.0).max(0.0)
        } else {
            0.0
        };
        sigma_max = sigma_max.max(s);
        c_force += s * hc * hc;
        pts.push((*p, (s * 100.0).round() / 100.0));
    }
    let tensions: Vec<f64> = a
        .positions
        .iter()
        .enumerate()
        .map(|(j, p)| {
            if anch[j] {
                (ka * dl(p)).max(0.0) / 1000.0
            } else {
                0.0
            }
        })
        .collect();
    if !ok {
        ch.push(CheckResult::new_or_zero(
            "EN 1993-1-8 6.2.5",
            "Placa de bază e în echilibru pe beton și ancore",
            f64::INFINITY,
            vec![v("N", fl[2] / 1000.0, "kN")],
        ));
        return (ch, pts);
    }
    if c_force > 0.0 {
        ch.push(CheckResult::new_or_zero(
            "EN 1993-1-8 6.2.5",
            "Strivirea betonului sub placă (presiunea maximă, elastic)",
            ratio(sigma_max, fjd),
            vec![
                v("C", c_force / 1000.0, "kN"),
                v("A_eff", a_eff, "mm²"),
                v("c", c, "mm"),
                v("σ_max", sigma_max, "N/mm²"),
                v("fjd", fjd, "N/mm²"),
            ],
        ));
    }
    let shear = [fl[0] / 1000.0, fl[1] / 1000.0];
    if ml[2].abs() > 0.05e6 {
        notes.push(format!(
            "{}: torsiune în planul plăcii de {:.2} kNm, neluată pe ancore.",
            pl.name,
            ml[2] / 1e6
        ));
    }
    let (n_rd, v_rd, _) = a.rd();
    match &a.design {
        Some(d) => {
            let r = check_group(
                &a.positions,
                a.d,
                d,
                a.f_ck,
                &a.concrete,
                &GroupLoad {
                    tensions: tensions.clone(),
                    shear,
                },
            );
            ch.extend(r.checks);
        }
        None => {
            let nn = a.positions.len().max(1) as f64;
            let vs = shear[0].hypot(shear[1]) / nn;
            let tmax = tensions.iter().cloned().fold(0.0, f64::max);
            ch.push(CheckResult::new_or_zero(
                "SR EN 1992-4 (7.55)",
                format!("Ancora cea mai solicitată ({})", a.label),
                crate::steel::anchor_interaction(tmax, n_rd, vs, v_rd),
                vec![
                    v("N_Ed", tmax, "kN"),
                    v("N_Rd", n_rd, "kN"),
                    v("V_Ed", vs, "kN"),
                    v("V_Rd", v_rd, "kN"),
                ],
            ));
        }
    }
    // T-stub în jurul ancorelor întinse
    let n_rd_s = a
        .design
        .as_ref()
        .map(|d| crate::steel::anchor_rd(a.d, d, a.f_ck).n_rd_s)
        .unwrap_or(n_rd)
        * 1000.0;
    let mut ut = 0.0f64;
    let mut tv = Vec::new();
    for (j, p) in a.positions.iter().enumerate() {
        let t = tensions[j] * 1000.0;
        if t <= 0.0 {
            continue;
        }
        let mut m = f64::INFINITY;
        for (aa, bb, h) in &feet {
            m = m.min(seg_dist(*p, *aa, *bb) - h);
        }
        let m = (m - 0.8 * aw * 2f64.sqrt()).max(1.0);
        if !m.is_finite() {
            continue;
        }
        let e = edge_dist(&pl.outline, *p);
        let l = l_eff_row(m, e, 2.0 * std::f64::consts::PI * m);
        let ts = t_stub(l, pl.t, sp.f_y, m, e, 1, n_rd_s);
        let u = ratio(t, ts.f_t_rd);
        if u > ut {
            ut = u;
            tv = vec![
                v("F_t,Ed", t / 1000.0, "kN"),
                v("m", ts.m, "mm"),
                v("l_eff", ts.l_eff, "mm"),
                v("F_T,1,Rd", ts.mode1 / 1000.0, "kN"),
                v("F_T,2,Rd", ts.mode2 / 1000.0, "kN"),
                v("F_T,3,Rd", ts.mode3 / 1000.0, "kN"),
            ];
        }
    }
    if !tv.is_empty() {
        ch.push(CheckResult::new_or_zero(
            "EN 1993-1-8 6.2.4",
            "Placa de bază la încovoiere în jurul ancorei (T-stub)",
            ut,
            tv,
        ));
    }
    (ch, pts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f64, h: f64) -> Vec<P2> {
        vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
    }

    fn bolt() -> Fastener {
        Fastener::new(FastenerKind::Bolt, 16.0, 200.0, 800.0)
    }

    /// U simplu: placă de bază 300×200, două plăci laterale verticale (în planul x–z, la
    /// y = ±(b/2 + t/2)), piesa verticală 100×160 între ele, prinsă cu 2 buloane prin tot.
    pub(super) fn u_shoe() -> AssemblySpec {
        let b = 100.0;
        let t = 10.0;
        let base = AsmPlate {
            name: "Placa de bază".into(),
            t: 15.0,
            origin: [0.0, 0.0, 7.5],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 1.0, 0.0],
            outline: vec![
                [-150.0, -100.0],
                [150.0, -100.0],
                [150.0, 100.0],
                [-150.0, 100.0],
            ],
            parent: None,
            weld_a: 4.0,
        };
        let side = |name: &str, y: f64| AsmPlate {
            name: name.into(),
            t,
            origin: [-80.0, y, 15.0],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 0.0, 1.0],
            outline: rect(160.0, 200.0),
            parent: Some(0),
            weld_a: 5.0,
        };
        AssemblySpec {
            rest: None,
            spacing: SpacingCheck::All,
            plate_plastic: true,
            plate_buckling: true,
            fe_adaptive: false,
            plates: vec![
                base,
                side("Laterala 1", -(b / 2.0 + t / 2.0)),
                side("Laterala 2", b / 2.0 + t / 2.0),
            ],
            members: vec![AsmMember {
                name: "Stâlp".into(),
                material: StrengthClass::C24,
                b,
                h: 160.0,
                origin: [0.0, 0.0, 15.0],
                axis: [0.0, 0.0, 1.0],
                up: [1.0, 0.0, 0.0],
                length: 600.0,
                continuous: false,
            }],
            groups: vec![AsmGroup {
                plate: 1,
                member: 0,
                fastener: bolt(),
                layout: AsmLayout::Through { plate2: 2 },
                points: vec![[80.0, 70.0], [80.0, 160.0]],
                staggered: false,
            }],
            contacts: vec![AsmContact {
                member: 0,
                plate: 0,
            }],
            anchors: None,
            anchor_plate: 0,
            f_y: 235.0,
            f_u: 360.0,
            service_class: ServiceClass::SC2,
            plastic: true,
            slip_limit: 10.0,
            fe: false,
            fe_timber: false,
            support: None,
        }
    }

    fn case(f: AsmForces) -> AsmCase {
        AsmCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: vec![f],
        }
    }

    #[test]
    fn clip_segment_to_polygon() {
        let poly = rect(100.0, 50.0);
        let s = clip_segment(&poly, [-20.0, 10.0], [150.0, 10.0]);
        assert_eq!(s.len(), 1);
        assert!((s[0].0[0] - 0.0).abs() < 1e-9 && (s[0].1[0] - 100.0).abs() < 1e-9);
        // pe contur
        let s = clip_segment(&poly, [10.0, 0.0], [90.0, 0.0]);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn weld_group_bending_matches_section_modulus() {
        // linie de 100 mm, pereche de cordoane la ±10: moment în jurul axei u
        let lines = [
            WLine {
                a: [-50.0, -10.0],
                b: [50.0, -10.0],
                w: 1.0,
            },
            WLine {
                a: [-50.0, 10.0],
                b: [50.0, 10.0],
                w: 1.0,
            },
        ];
        // Mu = 1e5 Nmm → fn = ±Mu·v/I, I = 2·100·100 = 20000
        let (f, ok) = line_field(&lines, [0.0, 0.0, 0.0], [1e5, 0.0, 0.0]);
        assert!(ok);
        assert!(
            (f([0.0, 10.0])[2] - 50.0).abs() < 1e-6,
            "{:?}",
            f([0.0, 10.0])
        );
        // în plan: Mn = 1e5 → torsiune polară
        let (f, ok) = line_field(&lines, [0.0, 0.0, 0.0], [0.0, 0.0, 1e5]);
        assert!(ok);
        let ip = 2.0 * (100f64.powi(3) / 12.0) + 20000.0;
        assert!((f([50.0, 10.0])[1] - 1e5 * 50.0 / ip).abs() < 1e-6);
        // o singură linie nu preia moment în jurul ei
        let (_, ok) = line_field(&lines[..1], [0.0, 0.0, 0.0], [1e5, 0.0, 0.0]);
        assert!(!ok);
    }

    #[test]
    fn u_shoe_compression_goes_to_contact() {
        let s = u_shoe();
        let r = check_assembly(
            &s,
            &[case(AsmForces {
                n: -20.0,
                ..Default::default()
            })],
        );
        assert!(
            r.geometry.iter().all(|c| c.utilization < 1.0),
            "{:?}",
            r.geometry
        );
        let c = &r.cases[0];
        assert!(c.converged && !c.mechanism, "{c:?}");
        // compresiunea centrică: aproape totul prin contact
        assert!(
            c.fasteners.iter().all(|f| f.f_lat < 0.5),
            "{:?}",
            c.fasteners
        );
        assert!((c.reaction[2] - 20.0).abs() < 0.01, "{:?}", c.reaction);
        // sudurile plăcilor laterale găsite
        assert_eq!(r.welds.len(), 4);
    }

    #[test]
    fn u_shoe_uplift_and_shear_through_bolts_and_welds() {
        let s = u_shoe();
        let f = AsmForces {
            n: 10.0,
            v: 4.0,
            ..Default::default()
        };
        let r = check_assembly(&s, &[case(f)]);
        let c = &r.cases[0];
        assert!(c.converged && !c.mechanism, "{c:?}");
        // 2 buloane preiau întinderea, forța tăietoare și momentul ei față de buloane
        // (V aplicată la capăt, buloanele la 70…160 mm deasupra): rezultanta √(10² + 4²)
        let sum: f64 = c.fasteners.iter().map(|f| f.f_lat).sum();
        assert!(sum > 10.77 && sum < 16.0, "{:?}", c.fasteners);
        // reacțiunea = minus forța transmisă
        assert!(
            (c.reaction[2] + 10.0).abs() < 0.01 && (c.reaction[0] + 4.0).abs() < 0.01,
            "{:?}",
            c.reaction
        );
        let welds: Vec<&CheckResult> = c
            .groups
            .iter()
            .flat_map(|g| g.1.iter())
            .filter(|x| x.title.starts_with("Sudura"))
            .collect();
        assert_eq!(welds.len(), 2);
        // fiecare placă laterală ia jumătate: 5 kN întindere + 2 kN tăietoare la 115 mm
        // deasupra sudurii (centrul tijelor) → cordoanele 2×160 mm
        let fw = fillet_rd(5.0, 360.0);
        for w in welds {
            assert!(w.utilization > 0.0 && w.utilization < 1.0);
            let f_ed = w
                .values
                .iter()
                .find(|x| x.symbol == "f_w,Ed")
                .unwrap()
                .value;
            // întindere 5000/320 = 15,6 N/mm; moment 2000·115 pe secțiunea 2 cordoane: I_u
            let expected_min = 5000.0 / 320.0;
            assert!(f_ed > expected_min && f_ed < fw, "{f_ed}");
        }
    }

    #[test]
    fn base_plate_with_anchors_takes_uplift() {
        let mut s = u_shoe();
        s.anchors = Some(Anchors {
            label: "M16".into(),
            d: 16.0,
            positions: vec![
                [-120.0, -70.0],
                [120.0, -70.0],
                [120.0, 70.0],
                [-120.0, 70.0],
            ],
            n_rd: 20.0,
            v_rd: 15.0,
            f_ck: 25.0,
            design: None,
            concrete: Default::default(),
        });
        let r = check_assembly(
            &s,
            &[case(AsmForces {
                n: 10.0,
                ..Default::default()
            })],
        );
        let c = &r.cases[0];
        let g = c
            .groups
            .iter()
            .find(|g| g.0.contains("beton"))
            .expect("grup beton");
        let anc = g.1.iter().find(|x| x.title.contains("Ancora")).unwrap();
        // 10 kN pe 4 ancore = 2,5 kN fiecare: (2,5/20)^1,5
        let n = anc
            .values
            .iter()
            .find(|x| x.symbol == "N_Ed")
            .unwrap()
            .value;
        assert!((n - 2.5).abs() < 0.05, "{anc:?}");
        // compresiune: betonul
        let r = check_assembly(
            &s,
            &[case(AsmForces {
                n: -30.0,
                m: 2.0,
                ..Default::default()
            })],
        );
        let g = r.cases[0]
            .groups
            .iter()
            .find(|g| g.0.contains("beton"))
            .unwrap();
        assert!(
            g.1.iter().any(|x| x.title.contains("Strivirea betonului")),
            "{g:?}"
        );
    }
}
#[cfg(test)]
mod cmp_shoe {
    use super::*;
    use crate::shoe::{check_shoe, template_inclined_post, ShoeCase, ShoeForces};

    /// Pop înclinat întins: papucul din șablon și aceeași piesă ca plăci libere dau aceleași
    /// forțe pe tije și pe ancore (la compresiune piesa liberă ia și momentul prin contact).
    #[test]
    fn template_shoe_matches_free_assembly_in_tension() {
        let sh = template_inclined_post();
        let f = ShoeForces {
            n: 5.0,
            v: 3.0,
            m: 0.0,
            v_lat: 0.0,
        };
        let r1 = check_shoe(
            &sh,
            &[ShoeCase {
                name: "c".into(),
                duration: LoadDuration::ShortTerm,
                forces: f,
            }],
        );
        let mut a = shoe_to_assembly(&sh);
        a.fe = false;
        let r2 = check_assembly(
            &a,
            &[AsmCase {
                name: "c".into(),
                duration: LoadDuration::ShortTerm,
                forces: vec![shoe_forces(&f)],
            }],
        );
        assert!(
            r2.geometry.iter().all(|c| c.utilization <= 1.0),
            "{:?}",
            r2.geometry
        );
        assert_eq!(r2.welds.len(), 4);
        let rod1 = r1.node.cases[0].bolts[0].f_abs;
        let rod2 = r2.cases[0].fasteners[0].f_lat;
        assert!((rod1 - rod2).abs() / rod1 < 0.05, "{rod1} {rod2}");
        let anchor = |groups: &[(String, Vec<CheckResult>)]| {
            groups
                .iter()
                .flat_map(|g| g.1.iter())
                .find(|c| c.title.contains("Ancora"))
                .and_then(|c| c.values.iter().find(|x| x.symbol == "N_Ed"))
                .map(|x| x.value)
                .unwrap_or(0.0)
        };
        let (n1, n2) = (anchor(&r1.cases[0].groups), anchor(&r2.cases[0].groups));
        assert!((n1 - n2).abs() < 0.05 * n1, "{n1} {n2}");
        // aceeași piesă în element finit: plăcile se deformează, forțele se schimbă puțin
        let mut fe = a.clone();
        fe.fe = true;
        let r3 = check_assembly(
            &fe,
            &[AsmCase {
                name: "c".into(),
                duration: LoadDuration::ShortTerm,
                forces: vec![shoe_forces(&f)],
            }],
        );
        assert!(!r3.meshes.is_empty());
        let rod3 = r3.cases[0].fasteners[0].f_lat;
        assert!((rod1 - rod3).abs() / rod1 < 0.15, "{rod1} {rod3}");
        let n3 = anchor(&r3.cases[0].groups);
        // efectul de pârghie (placa de bază se încovoaie) mărește forța din ancore
        assert!(n3 > 0.95 * n1 && n3 < 2.0 * n1, "{n1} {n3}");
    }
}

#[cfg(test)]
mod cmp_node {
    use super::*;
    use crate::node::check_node;
    use crate::node::tests::{case, truss_node};

    /// Nodul de fermă: calculul vechi (placă rigidă, în plan) și piesa liberă (rigidă, apoi FE)
    /// dau aceleași forțe pe tije; piesa-reazem preia restul.
    #[test]
    fn truss_node_matches_free_assembly() {
        let ns = truss_node();
        let c = case(20.0);
        let r1 = check_node(&ns, std::slice::from_ref(&c));
        let mut a = node_to_assembly(&ns).unwrap();
        let ac = AsmCase {
            name: "c".into(),
            duration: c.duration,
            forces: node_forces(&ns, &c.forces),
        };
        a.fe = false;
        a.fe_timber = false;
        let r2 = check_assembly(&a, std::slice::from_ref(&ac));
        assert!(
            r2.geometry.iter().all(|g| g.utilization.is_finite()),
            "{:?}",
            r2.geometry
        );
        let c2 = &r2.cases[0];
        assert!(c2.converged && !c2.mechanism, "{c2:?} {:?}", r2.notes);
        let mut f1: Vec<f64> = r1.cases[0].bolts.iter().map(|b| b.f_abs).collect();
        let mut f2: Vec<f64> = c2.fasteners.iter().map(|f| f.f_lat).collect();
        f1.sort_by(|a, b| a.total_cmp(b));
        f2.sort_by(|a, b| a.total_cmp(b));
        assert_eq!(f1.len(), f2.len());
        for (x, y) in f1.iter().zip(&f2) {
            assert!((x - y).abs() < 0.03 * f1.last().unwrap(), "{f1:?} {f2:?}");
        }
        // reacțiunea: 20 kN la 45°
        let rr = c2.reaction;
        assert!((rr[0].hypot(rr[2]) - 20.0).abs() < 0.05, "{rr:?}");
        // același nod în FE (plăci shell, lemn ortotrop): forțele se schimbă puțin
        a.fe = true;
        a.fe_timber = true;
        let r3 = check_assembly(&a, &[ac]);
        assert!(
            r3.notes.iter().all(|n| !n.contains("nu s-au putut")),
            "{:?}",
            r3.notes
        );
        let c3 = &r3.cases[0];
        assert!(c3.converged && !c3.mechanism, "{:?}", r3.notes);
        let s1: f64 = f1.iter().sum();
        let s3: f64 = c3.fasteners.iter().map(|f| f.f_lat).sum();
        assert!((s1 - s3).abs() < 0.15 * s1, "{s1} {s3}");
        assert!(c3.plate_vm.iter().any(|v| !v.is_empty()));
    }

    #[test]
    fn brittle_checks_match_the_planar_node() {
        use crate::node::PlatePosition::*;
        let find = |c: &[CheckResult], r: &str| -> Vec<f64> {
            c.iter()
                .filter(|k| k.reference.starts_with(r))
                .map(|k| k.utilization)
                .collect()
        };
        for pos in [Slot, OuterBoth, OuterOne, BothFacesSingle] {
            let mut ns = truss_node();
            ns.plate.as_mut().unwrap().position = pos;
            if matches!(pos, OuterOne | BothFacesSingle) {
                for m in &mut ns.members {
                    let f = &mut m.group.as_mut().unwrap().fastener;
                    *f = Fastener::new(FastenerKind::Screw, 8.0, 50.0, 600.0);
                }
            }
            // sub capacitatea tijelor, ca forțele să fie aceleași în ambele calcule
            let mut c = case(4.0);
            c.forces[1].v = 1.0;
            let r1 = check_node(&ns, std::slice::from_ref(&c));
            let mut a = node_to_assembly(&ns).unwrap();
            a.fe = false;
            a.fe_timber = false;
            let ac = AsmCase {
                name: "c".into(),
                duration: c.duration,
                forces: node_forces(&ns, &c.forces),
            };
            let r2 = check_assembly(&a, &[ac]);
            for (mi, m) in ns.members.iter().enumerate() {
                let p = &r1.cases[0].members[mi].checks;
                let q = &r2.cases[0].groups.iter().find(|g| g.0 == m.name).unwrap().1;
                let (s1, s2) = (find(p, "EC5 8.1.4"), find(q, "EC5 8.1.4"));
                assert_eq!((s1.len(), s2.len()), (1, 1), "{pos:?} {}", m.name);
                assert!(
                    (s1[0] - s2[0]).abs() < 0.01 * s1[0],
                    "{pos:?} {s1:?} {s2:?}"
                );
                let (b1, b2) = (find(p, "EC5 Anexa A"), find(q, "EC5 Anexa A"));
                // pe două fețe, calculul 3D verifică fiecare față cu forța ei
                let faces = if pos == BothFacesSingle { 2 } else { 1 };
                let n = if m.continuous { 0 } else { 1 };
                assert_eq!((b1.len(), b2.len()), (n, n * faces), "{pos:?} {}", m.name);
                for x in &b2 {
                    assert!((b1[0] - x).abs() < 0.01 * x, "{pos:?} {b1:?} {b2:?}");
                }
            }
        }
    }
}
