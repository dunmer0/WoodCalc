//! Nodul: piese, placă, grupuri de tije, ipoteze → forțele pe fiecare tijă și verificările
//! EC5 cap. 8 (tije, distanțe, despicare, secțiunea netă, ruperea în bloc) și EN 1993-1-8
//! (forfecarea tijei, strivirea găurii în placă, secțiunea netă a plăcii).
//!
//! Convenții:
//! - originea nodului e punctul de intersecție al axelor; unghiurile în grade, trigonometric;
//! - piesa `i` are axa pe direcția `angle_deg`, orientată **dinspre nod spre piesă**; axa locală
//!   x = în lungul piesei (fibrele), y = perpendiculara la stânga;
//! - eforturile pe piesă (N, V, M) sunt forțele cu care restul structurii trage de piesă, raportate
//!   la originea nodului: N > 0 întindere (trage piesa dinspre nod), V pe axa y locală, M
//!   trigonometric. La reazem se raportează în aceeași convenție forțele necesare echilibrului.

use serde::{Deserialize, Serialize};
use wc_common::utilization;
use wc_common::{v, CheckResult, LoadDuration, ServiceClass, Value};
use wc_connections::axial::GAMMA_M2;
use wc_connections::slip::k_ser;
use wc_connections::spacing::{k_ef, min_spacing, opposite_faces, pair_distance};
use wc_connections::{Fastener, FastenerKind, FastenerShear, JointMember, JointSpec, JointType};
use wc_materials::coefficients::{gamma_m, k_mod, GAMMA_M_CONNECTIONS};
use wc_materials::StrengthClass;

use crate::body::{Body, RigidBody};
use crate::brittle::{block_shear, splitting};
use crate::fe::{mesh_polygon, FePlate, PlateMesh};
use crate::geometry::{
    add, chord_length, dir, dot, hull_with_margin, inside, norm, perp, ray_to_edge, scale, sub, P2,
};
use crate::perforated::{resolve, PerforatedInfo, PerforatedPlate, PITCH};
use crate::plies::{flush, on_plate, on_timber, Held, Shear};
use crate::rest::{contact, PostRest};
use crate::solver::{solve, Load, Solution, Spring};

/// γM0 pentru oțelul plăcii (SR EN 1993-1-1 6.1).
pub use wc_materials::steel::GAMMA_M0;

/// Poziția plăcii față de piese.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatePosition {
    /// O placă în fanta pieselor (două tăieri)
    Slot,
    /// Câte o placă pe fiecare față (două tăieri, lemnul la mijloc)
    OuterBoth,
    /// O singură placă pe o față (o tăietură)
    OuterOne,
    /// Câte o placă pe fiecare față, cu tije separate din fiecare parte (cuie / șuruburi, o
    /// tăietură pe față); fiecare poziție are două tije, una pe fiecare față
    BothFacesSingle,
}

/// Placa metalică de formă oarecare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodePlate {
    pub position: PlatePosition,
    /// Grosimea unei plăci [mm]
    pub t: f64,
    #[serde(default = "crate::defaults::fy")]
    pub f_y: f64,
    #[serde(default = "crate::defaults::fu")]
    pub f_u: f64,
    /// Conturul [mm], coordonate globale. Gol = generat automat în jurul găurilor.
    #[serde(default)]
    pub outline: Vec<P2>,
    /// Distanța de la găuri la marginea conturului generat automat [mm] (0 = 2·d0)
    #[serde(default)]
    pub margin: f64,
    /// Placa în elemente finite (tensiuni von Mises); altfel corp rigid
    #[serde(default)]
    pub fe: bool,
    /// Latura ochiului rețelei [mm] (0 = automat)
    #[serde(default)]
    pub mesh: f64,
    /// Plăcuță perforată din catalog: conturul și pozițiile tijelor vin din găurile ei
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perforated: Option<PerforatedPlate>,
}

/// Cu ce se leagă tijele unei piese.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Link {
    /// De placa metalică
    Plate,
    /// Direct de altă piesă de lemn
    Timber {
        target: usize,
        /// Două tăieri
        #[serde(default)]
        double: bool,
        /// La două tăieri: piesa aceasta e cea centrală (altfel e dublă, pe lateralele țintei)
        #[serde(default)]
        center: bool,
    },
}

/// Grup de tije pe o piesă: `rows` rânduri paralele cu fibrele, câte `per_row` tije.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FastenerGroup {
    pub fastener: Fastener,
    pub link: Link,
    pub rows: usize,
    pub per_row: usize,
    /// a1 (în lungul fibrelor), a2 (între rânduri) [mm]
    pub a1: f64,
    pub a2: f64,
    /// Piese care se termină în nod: distanța de la capăt la prima coloană de tije (a3).
    /// Piese continue: poziția centrului grupului pe axa piesei, față de nod.
    pub a3: f64,
    /// Deplasarea centrului rândurilor față de axa piesei, pe y local [mm]
    #[serde(default)]
    pub offset: f64,
    /// Alcătuirea față de placă pentru acest grup (ex. holzșuruburi din fiecare față lângă tije
    /// filetate care trec prin tot); lipsă = poziția plăcii
    #[serde(default)]
    pub plate_position: Option<PlatePosition>,
    /// Pozițiile tijelor în axele piesei [mm], când nu sunt pe rânduri regulate (găurile unei
    /// plăcuțe perforate); gol = din rânduri și distanțe
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<P2>,
}

/// O piesă de lemn din nod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeMember {
    pub name: String,
    pub material: StrengthClass,
    /// Grosimea (străpunsă de tije) și înălțimea secțiunii [mm]
    pub b: f64,
    pub h: f64,
    /// Bucăți identice la distanța `gap` [mm]; atunci `b` e grosimea uneia ([`crate::plies`])
    #[serde(default = "crate::defaults::one_piece", skip_serializing_if = "single")]
    pub pieces: usize,
    #[serde(default, skip_serializing_if = "zero")]
    pub gap: f64,
    /// Direcția axei, dinspre nod spre piesă [°]
    pub angle_deg: f64,
    /// Piesa trece prin nod (talpă continuă); altfel se termină la `end`
    #[serde(default)]
    pub continuous: bool,
    /// Distanța de la nod la capătul piesei, pe axa ei [mm]
    #[serde(default)]
    pub end: f64,
    /// Capătul tăiat oblic: unghiul feței de capăt față de perpendiculara pe axă [°]; capătul e
    /// la `end + y·tan(unghi)` pe rândul de la y local
    #[serde(default)]
    pub end_cut_deg: f64,
    #[serde(default)]
    pub group: Option<FastenerGroup>,
    /// Alte grupuri de tije pe aceeași piesă (alt tip de tijă, altă alcătuire)
    #[serde(default)]
    pub extra_groups: Vec<FastenerGroup>,
}

impl NodeMember {
    /// Toate grupurile de tije ale piesei.
    pub fn groups(&self) -> impl Iterator<Item = &FastenerGroup> {
        self.group.iter().chain(self.extra_groups.iter())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeSpec {
    pub members: Vec<NodeMember>,
    #[serde(default)]
    pub plate: Option<NodePlate>,
    /// Piesa-reazem (preia forțele neechilibrate); `members.len()` = placa e fixă (piesă
    /// metalică ancorată: papuc, aparat de reazem)
    #[serde(default)]
    pub bearing: usize,
    pub service_class: ServiceClass,
    /// Redistribuire plastică între tije (doar tijele cu mod de cedare ductil)
    #[serde(default = "wc_common::defaults::yes")]
    pub plastic: bool,
    /// Lunecarea ultimă admisă a unei tije plasticizate [mm]
    #[serde(default = "crate::defaults::slip")]
    pub slip_limit: f64,
    /// Grinda stă pe stâlp: apăsarea trece prin contact, nu prin tije
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<PostRest>,
}

/// Eforturile pe o piesă, în originea nodului (kN, kNm).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MemberForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v: f64,
    #[serde(default)]
    pub m: f64,
    /// La stâlpul pe care stă grinda: apăsarea prin contact (> 0 = se apasă) [kN]
    #[serde(default, skip_serializing_if = "zero")]
    pub p: f64,
}

fn single(n: &usize) -> bool {
    *n <= 1
}

pub(crate) fn zero(x: &f64) -> bool {
    *x == 0.0
}

/// O ipoteză de calcul: eforturile de calcul pe fiecare piesă (aceeași ordine ca `members`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeCase {
    pub name: String,
    pub duration: LoadDuration,
    pub forces: Vec<MemberForces>,
}

/// O tijă, pentru desen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoltInfo {
    pub member: usize,
    pub p: P2,
    pub d: f64,
}

/// Rezultatul pe o tijă într-o ipoteză.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoltResult {
    /// Forța cu care tija apasă pe piesa ei [kN]
    pub f: P2,
    pub f_abs: f64,
    /// Unghiul forței față de fibrele piesei / ale piesei-țintă [°]
    pub alpha1: f64,
    pub alpha2: f64,
    /// Fv,Rd pe tijă (toate planurile, cu nef) [kN]
    pub rd: f64,
    pub utilization: f64,
    pub plastic: bool,
    /// Lunecarea [mm]
    pub slip: f64,
    pub mode: String,
    pub ductile: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberChecks {
    pub member: usize,
    pub name: String,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    pub bolts: Vec<BoltResult>,
    /// Eforturile necesare la piesa-reazem [kN, kNm]
    pub reaction: MemberForces,
    pub members: Vec<MemberChecks>,
    pub plate: Vec<CheckResult>,
    /// Deplasările corpurilor (ux, uy [mm], θ [mrad]); ultima e placa, dacă există
    pub displacements: Vec<[f64; 3]>,
    pub plastic_bolts: usize,
    pub converged: bool,
    pub mechanism: bool,
    pub utilization: f64,
    /// Placa în elemente finite: tensiunea von Mises pe fiecare triunghi [N/mm²]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_vm: Vec<f64>,
    /// Von Mises netezit (proiecția L²) în nodurile rețelei [N/mm²]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_vm_nodes: Vec<f64>,
    /// Eroarea relativă estimată a tensiunilor (Zienkiewicz–Zhu), 0..1
    #[serde(default)]
    pub plate_zz: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupInfo {
    pub member: usize,
    pub title: String,
    pub fasteners: usize,
    pub shear_planes: usize,
    /// Kser pe tijă (toate planurile) [N/mm] și Ku = 2/3·Kser
    pub k_ser: f64,
    pub k_u: f64,
    pub values: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeReport {
    pub bolts: Vec<BoltInfo>,
    /// Conturul plăcii folosit (dat sau generat)
    pub outline: Vec<P2>,
    pub groups: Vec<GroupInfo>,
    pub geometry: Vec<CheckResult>,
    pub cases: Vec<NodeCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
    /// Rețeaua plăcii în elemente finite (pentru desen)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate_mesh: Option<PlateMesh>,
    /// Plăcuța perforată: poziția folosită și toate găurile ei
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perforated: Option<PerforatedInfo>,
}

/// Unghiul 0…90° dintre o direcție (versor) și fibrele de unghi `grain_deg`.
fn grain_angle(d: P2, grain_deg: f64) -> f64 {
    wc_common::geom::fold_to_grain(d[1].atan2(d[0]).to_degrees() - grain_deg)
}

/// Diametrul găurii în placa de oțel (SR EN 1090-2: +1 mm până la M14, +2 până la M24, apoi +3).
/// Raza zonei din jurul unei găuri în care tensiunile plăcii FE sunt doar informative (= d0).
fn hole_zone(prepared: &[Prepared], bolts: &[BoltInfo], p: P2) -> f64 {
    prepared
        .iter()
        .filter(|q| q.steel)
        .filter(|q| {
            q.bolts
                .iter()
                .any(|&b| (bolts[b].p[0] - p[0]).hypot(bolts[b].p[1] - p[1]) < 1e-6)
        })
        .map(|q| hole_steel(&q.group.fastener))
        .fold(0.0, f64::max)
}

pub fn hole_steel(f: &Fastener) -> f64 {
    if f.kind == FastenerKind::Dowel {
        f.d
    } else if f.d <= 14.0 {
        f.d + 1.0
    } else if f.d <= 24.0 {
        f.d + 2.0
    } else {
        f.d + 3.0
    }
}

/// Golul din lemn la secțiunea netă: buloane d+1 (EC5 10.4.3), dorni d, cuie / șuruburi ≤ 6 mm
/// nu se scad.
fn hole_timber(f: &Fastener) -> f64 {
    match f.kind {
        FastenerKind::Bolt => f.d + 1.0,
        FastenerKind::Dowel => f.d,
        _ if f.d > 6.0 => f.d,
        _ => 0.0,
    }
}

struct Member {
    e: P2,
    n: P2,
}

impl Member {
    fn to_global(&self, x: f64, y: f64) -> P2 {
        add(scale(self.e, x), scale(self.n, y))
    }
    fn local(&self, p: P2) -> (f64, f64) {
        (dot(p, self.e), dot(p, self.n))
    }
}

/// Pozițiile locale (x, y) ale tijelor unui grup, cu indicele coloanei (0 = cea mai apropiată de
/// nod).
pub(crate) fn group_local(m: &NodeMember, g: &FastenerGroup) -> Vec<(f64, f64, usize)> {
    if !g.points.is_empty() {
        let first = g.points.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
        return g
            .points
            .iter()
            .map(|q| (q[0], q[1], usize::from(q[0] - first > 1.0)))
            .collect();
    }
    let rows = g.rows.max(1);
    let per = g.per_row.max(1);
    let mut out = Vec::with_capacity(rows * per);
    for j in 0..rows {
        let y = g.offset + (j as f64 - (rows as f64 - 1.0) / 2.0) * g.a2;
        for i in 0..per {
            let x = if m.continuous {
                g.a3 + (i as f64 - (per as f64 - 1.0) / 2.0) * g.a1
            } else {
                m.end + y * m.end_cut_deg.to_radians().tan() + g.a3 + i as f64 * g.a1
            };
            out.push((x, y, i));
        }
    }
    out
}

/// Tijele bătute din cele două fețe în aceleași poziții.
pub(crate) fn opposite_check(f: &Fastener, b: f64, t_pen: f64, name: &str) -> CheckResult {
    let (u, reference) = opposite_faces(f, b, t_pen);
    CheckResult::new_or_zero(
        reference,
        format!("{name}: tijele din cele două fețe nu se lovesc"),
        u,
        vec![v("b", b, "mm"), v("t_pen", t_pen, "mm"), v("d", f.d, "mm")],
    )
}

/// Perechea cea mai apropiată dintr-un grup cu poziții decalate, față de a1 și a2 cerute.
pub(crate) fn closest_pair(points: &[P2], a1: f64, a2: f64) -> Option<(f64, Vec<Value>)> {
    let mut best: Option<(f64, P2)> = None;
    for (i, p) in points.iter().enumerate() {
        for q in &points[i + 1..] {
            let d = [(p[0] - q[0]).abs(), (p[1] - q[1]).abs()];
            let r = pair_distance(d[0], d[1], a1, a2);
            if best.is_none_or(|b| r < b.0) {
                best = Some((r, d));
            }
        }
    }
    best.map(|(r, d)| {
        let vals = vec![
            v("Δ∥", d[0], "mm"),
            v("Δ⊥", d[1], "mm"),
            v("a1,min", a1, "mm"),
            v("a2,min", a2, "mm"),
        ];
        (1.0 / r.max(1e-9), vals)
    })
}

/// Datele unui grup pregătite pentru calcul.
struct Prepared {
    member: usize,
    group: FastenerGroup,
    /// Poziția plăcii pentru acest grup
    position: Option<PlatePosition>,
    /// Corpul de care se leagă (placa sau piesa-țintă)
    other: usize,
    /// Piesa-țintă de lemn
    target: Option<usize>,
    shear: Shear,
    /// Grosimea prinsă din piesă și din țintă, la piesele distanțate
    held: Option<Held>,
    k_u: f64,
    steel: bool,
    /// Indicii tijelor (în lista globală)
    bolts: Vec<usize>,
}

fn joint_spec(spec: &NodeSpec, mi: usize, g: &FastenerGroup) -> (JointSpec, Option<usize>, bool) {
    let m = &spec.members[mi];
    let jm = |m: &NodeMember| JointMember {
        material: m.material,
        t: m.b,
        h: m.h,
    };
    let (joint, member1, member2, target, swapped) = match g.link {
        Link::Plate => {
            let p = spec.plate.as_ref();
            let t = p.map(|p| p.t).unwrap_or(5.0);
            let j = match g
                .plate_position
                .or(p.map(|p| p.position))
                .unwrap_or(PlatePosition::Slot)
            {
                PlatePosition::Slot => JointType::SteelCenter { plate_t: t },
                PlatePosition::OuterBoth => JointType::SteelOuter { plate_t: t },
                PlatePosition::OuterOne | PlatePosition::BothFacesSingle => {
                    JointType::SteelSingle { plate_t: t }
                }
            };
            (j, jm(m), None, None, false)
        }
        Link::Timber {
            target,
            double,
            center,
        } => {
            let tm = &spec.members[target.min(spec.members.len() - 1)];
            if !double {
                (
                    JointType::TimberSingle,
                    jm(m),
                    Some(jm(tm)),
                    Some(target),
                    false,
                )
            } else if !center {
                (
                    JointType::TimberDouble,
                    jm(m),
                    Some(jm(tm)),
                    Some(target),
                    false,
                )
            } else {
                (
                    JointType::TimberDouble,
                    jm(tm),
                    Some(jm(m)),
                    Some(target),
                    true,
                )
            }
        }
    };
    (
        JointSpec {
            joint,
            fastener: g.fastener,
            member1,
            member2,
            angle_deg: 0.0,
            both_faces: false,
            rows: g.rows.max(1),
            per_row: g.per_row.max(1),
            a1: g.a1,
            a2: g.a2,
            a3: g.a3,
            service_class: spec.service_class,
            seismic: false,
            member2_end: false,
            skip_spacing: false,
            strap: None,
        },
        target,
        swapped,
    )
}

/// Capacitatea unei tije a grupului `pg` pentru forța de direcție `d` (pe piesa grupului).
/// Întoarce (Fv,Rd [N], α piesă, α țintă, capacitatea Johansen, nef/n).
fn bolt_rd(
    spec: &NodeSpec,
    pg: &Prepared,
    g: &FastenerGroup,
    d: P2,
    kmod: f64,
) -> (f64, f64, f64, FastenerShear, f64) {
    let am = grain_angle(d, spec.members[pg.member].angle_deg);
    let at = pg
        .target
        .map(|t| grain_angle(d, spec.members[t].angle_deg))
        .unwrap_or(0.0);
    let fs = pg.shear.at(am, at);
    let kef = k_ef(&g.fastener, g.per_row.max(1), g.a1, am);
    let rd = pg.shear.faces * kmod * fs.planes as f64 * fs.cap.f_v_rk * kef / GAMMA_M_CONNECTIONS;
    (rd, am, at, fs, kef)
}

fn governing_mode(fs: &FastenerShear) -> (String, bool) {
    fs.cap
        .modes
        .iter()
        .min_by(|a, b| a.value.total_cmp(&b.value))
        .map(|m| (m.name.clone(), m.ductile))
        .unwrap_or_default()
}

/// Piesele care trebuiau prinse de placa perforată, dar nu au nicio gaură pe ele.
pub(crate) fn unheld_members(given: &NodeSpec, resolved: &NodeSpec) -> Vec<usize> {
    (0..given.members.len())
        .filter(|&i| given.members[i].group.is_some() && resolved.members[i].group.is_none())
        .collect()
}

/// Verifică nodul pentru ipotezele date.
pub fn check_node(spec: &NodeSpec, cases: &[NodeCase]) -> NodeReport {
    let (resolved, perforated) = resolve(spec);
    let unheld = unheld_members(spec, &resolved);
    let spec = &resolved;
    let nm = spec.members.len();
    let mut notes = Vec::new();
    let mut geometry = Vec::new();
    if nm == 0 {
        return NodeReport {
            bolts: vec![],
            outline: vec![],
            groups: vec![],
            geometry,
            cases: vec![],
            governing: None,
            max_utilization: 0.0,
            notes: vec!["Nodul nu are piese.".into()],
            plate_mesh: None,
            perforated,
        };
    }
    for mi in unheld {
        geometry.push(CheckResult::new_or_zero(
            "placă perforată",
            format!(
                "{}: nicio gaură a plăcii nu cade pe piesă la distanțele minime (placă mai lungă sau altă poziție)",
                spec.members[mi].name
            ),
            f64::INFINITY,
            vec![],
        ));
    }
    let has_plate = spec.plate.is_some();
    let plate_fixed = has_plate && spec.bearing >= nm;
    let bearing = if plate_fixed {
        nm
    } else {
        spec.bearing.min(nm - 1)
    };
    let members: Vec<Member> = spec
        .members
        .iter()
        .map(|m| {
            let e = dir(m.angle_deg);
            Member { e, n: perp(e) }
        })
        .collect();
    let plate_body = nm;

    // ---------------- tijele și grupurile ----------------
    let mut bolts: Vec<BoltInfo> = Vec::new();
    let mut bolt_local: Vec<(f64, f64, usize)> = Vec::new();
    let mut prepared: Vec<Prepared> = Vec::new();
    let mut groups_info = Vec::new();
    let mut pieces = vec![1usize; nm];
    let mut connected = vec![false; nm];
    if !plate_fixed {
        connected[bearing] = true;
    }
    let all_groups: Vec<(usize, &NodeMember, &FastenerGroup)> = spec
        .members
        .iter()
        .enumerate()
        .flat_map(|(mi, mm)| mm.groups().map(move |g| (mi, mm, g)))
        .collect();
    for (mi, mm, g) in all_groups {
        if let Link::Timber { target, .. } = g.link {
            if target >= nm || target == mi {
                geometry.push(CheckResult::new_or_zero(
                    "nod",
                    format!("{}: piesa-țintă a tijelor nu există", mm.name),
                    f64::INFINITY,
                    vec![],
                ));
                continue;
            }
        } else if !has_plate {
            geometry.push(CheckResult::new_or_zero(
                "nod",
                format!(
                    "{}: tijele se prind de placă, dar nodul nu are placă",
                    mm.name
                ),
                f64::INFINITY,
                vec![],
            ));
            continue;
        }
        let (js, target, swapped) = joint_spec(spec, mi, g);
        if let Link::Timber {
            target,
            double: true,
            center,
        } = g.link
        {
            if center {
                pieces[target] = 2;
            } else {
                pieces[mi] = 2;
            }
        }
        let steel = js.joint.is_steel();
        let position = if steel {
            g.plate_position.or(spec.plate.as_ref().map(|p| p.position))
        } else {
            None
        };
        // tije separate din fiecare față
        let rods = if position == Some(PlatePosition::BothFacesSingle) {
            2.0
        } else {
            1.0
        };
        let label = js.joint.label();
        let apart = match (g.link, position, &spec.plate) {
            (
                Link::Timber {
                    target,
                    double,
                    center,
                },
                ..,
            ) => on_timber(
                mm,
                &spec.members[target],
                double,
                center,
                &js,
                &mut geometry,
                &mut notes,
            ),
            (Link::Plate, Some(pos), Some(p)) => {
                on_plate(mm, pos, p.t, &js, &mut geometry, &mut notes)
            }
            _ => None,
        };
        let (shear, held) = match apart {
            Some((s, h)) => (s, Some(h)),
            None => (Shear::new(js, swapped, rods), None),
        };
        let label = if steel { label.into() } else { shear.label() };
        let rho_m = |m: &NodeMember| wc_common::units::in_kg_m3(m.material.props().rho_mean);
        let planes = shear.planes;
        let ks = k_ser(
            &g.fastener,
            rho_m(mm),
            target.map(|t| rho_m(&spec.members[t])),
        ) * planes as f64
            * shear.faces;
        let start = bolts.len();
        for (x, y, col) in group_local(mm, g) {
            bolts.push(BoltInfo {
                member: mi,
                p: members[mi].to_global(x, y),
                d: g.fastener.d,
            });
            bolt_local.push((x, y, col));
        }
        let other = match target {
            Some(t) => t,
            None => plate_body,
        };
        groups_info.push(GroupInfo {
            member: mi,
            title: format!(
                "{}: {} Ø{} · {} · {} × {}",
                mm.name,
                g.fastener.kind.label(),
                g.fastener.d,
                label,
                g.rows.max(1),
                g.per_row.max(1)
            ),
            fasteners: ((bolts.len() - start) as f64 * rods) as usize,
            shear_planes: planes,
            k_ser: ks,
            k_u: ks * 2.0 / 3.0,
            values: vec![
                v("Kser", ks, "N/mm"),
                v("Ku", ks * 2.0 / 3.0, "N/mm"),
                v("n", (bolts.len() - start) as f64, ""),
            ],
        });
        prepared.push(Prepared {
            member: mi,
            group: g.clone(),
            position,
            other,
            target,
            shear,
            held,
            k_u: ks * 2.0 / 3.0,
            steel,
            bolts: (start..bolts.len()).collect(),
        });
    }
    // legătura fiecărei piese cu reazemul (prin placă sau prin alte piese)
    let mut plate_linked = plate_fixed;
    loop {
        let mut changed = false;
        for pg in &prepared {
            let o_conn = if pg.target.is_some() {
                connected[pg.other]
            } else {
                plate_linked
            };
            if connected[pg.member] && !o_conn {
                if pg.target.is_some() {
                    connected[pg.other] = true;
                } else {
                    plate_linked = true;
                }
                changed = true;
            } else if o_conn && !connected[pg.member] {
                connected[pg.member] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (mi, c) in connected.iter().enumerate() {
        if !c {
            geometry.push(CheckResult::new_or_zero(
                "nod",
                format!(
                    "{}: piesa nu e legată de reazem (fără tije sau lanț întrerupt)",
                    spec.members[mi].name
                ),
                f64::INFINITY,
                vec![],
            ));
        }
    }

    // ---------------- placa ----------------
    let outline: Vec<P2> = match &spec.plate {
        Some(p) if p.outline.len() >= 3 => p.outline.clone(),
        Some(p) => {
            let plate_bolts: Vec<P2> = prepared
                .iter()
                .filter(|g| g.steel)
                .flat_map(|g| g.bolts.iter().map(|&b| bolts[b].p))
                .collect();
            let d0 = prepared
                .iter()
                .filter(|g| g.steel)
                .map(|g| hole_steel(&g.group.fastener))
                .fold(0.0, f64::max);
            let margin = if p.margin > 0.0 { p.margin } else { 2.0 * d0 };
            if !plate_bolts.is_empty() {
                notes.push(format!(
                    "Conturul plăcii a fost generat automat, la {margin:.0} mm de găuri."
                ));
            }
            hull_with_margin(&plate_bolts, margin)
        }
        None => vec![],
    };
    if has_plate && outline.len() >= 3 {
        let outside: Vec<usize> = prepared
            .iter()
            .filter(|g| g.steel)
            .flat_map(|g| g.bolts.iter().copied())
            .filter(|&b| !inside(&outline, bolts[b].p))
            .collect();
        if !outside.is_empty() {
            geometry.push(CheckResult::new_or_zero(
                "nod",
                "Găurile cad în interiorul plăcii",
                f64::INFINITY,
                vec![v("tije în afară", outside.len() as f64, "")],
            ));
        }
    }

    // ---------------- verificări geometrice pe grupuri ----------------
    geometry.extend(flush(spec));
    for pg in &prepared {
        let m = &spec.members[pg.member];
        let g = &pg.group;
        let ext = (g.rows.max(1) as f64 - 1.0) * g.a2 / 2.0 + g.offset.abs();
        if ext >= m.h / 2.0 {
            geometry.push(CheckResult::new_or_zero(
                "EC5 8.5.1",
                format!("{}: rândurile încap pe înălțimea piesei", m.name),
                f64::INFINITY,
                vec![v("h", m.h, "mm"), v("extindere", 2.0 * ext, "mm")],
            ));
        }
        if !m.continuous && g.a3 <= 0.0 {
            geometry.push(CheckResult::new_or_zero(
                "EC5 8.5.1",
                format!("{}: prima tijă e după capătul piesei", m.name),
                f64::INFINITY,
                vec![v("a3", g.a3, "mm")],
            ));
        }
        // buloanele prin piese intercalate trebuie să cadă și în țintă
        if let (Some(t), Some(_)) = (pg.target, pg.held) {
            let half = spec.members[t].h / 2.0;
            let far = pg
                .bolts
                .iter()
                .map(|&b| members[t].local(bolts[b].p).1.abs())
                .fold(0.0, f64::max);
            let rho = wc_common::units::in_kg_m3(spec.members[t].material.props().rho_k);
            let need = min_spacing(&g.fastener, rho, 0.0, false).a4_c;
            geometry.push(CheckResult::new_or_zero(
                "EC5 8.5.1",
                format!(
                    "{}: distanța tijelor la marginea piesei {}",
                    m.name, spec.members[t].name
                ),
                if far < half {
                    need / (half - far)
                } else {
                    f64::INFINITY
                },
                vec![v("a4", half - far, "mm"), v("a4,min", need, "mm")],
            ));
        }
        if let (Some(PlatePosition::BothFacesSingle), Some(p), false) =
            (pg.position, &spec.plate, m.split())
        {
            let t_pen = (g.fastener.length - p.t).clamp(0.0, m.b);
            geometry.push(opposite_check(&g.fastener, m.b, t_pen, &m.name));
        }
        if let (true, Some(p)) = (pg.steel, &spec.plate) {
            if pg.position == Some(PlatePosition::Slot) && !m.split() && p.t + 2.0 >= m.b {
                geometry.push(CheckResult::new_or_zero(
                    "nod",
                    format!("{}: fanta pentru placă încape în grosimea piesei", m.name),
                    f64::INFINITY,
                    vec![v("b", m.b, "mm"), v("t + 2", p.t + 2.0, "mm")],
                ));
            }
        }
    }

    // ---------------- ipotezele ----------------
    // placa în elemente finite: doar dacă nu e ea reazemul (altfel n-are de ce se ține)
    let fe_plate: Option<FePlate> = match &spec.plate {
        Some(p) if p.fe && !plate_fixed && outline.len() >= 3 => {
            let mut pts: Vec<P2> = Vec::new();
            let mut radii: Vec<f64> = Vec::new();
            for pg in prepared.iter().filter(|q| q.steel) {
                let r = hole_steel(&pg.group.fastener) / 2.0;
                for &b in &pg.bolts {
                    let bp = bolts[b].p;
                    if !pts
                        .iter()
                        .any(|q| (q[0] - bp[0]).hypot(q[1] - bp[1]) < 1e-6)
                    {
                        pts.push(bp);
                        radii.push(r);
                    }
                }
            }
            let n_plates = match p.position {
                PlatePosition::OuterBoth | PlatePosition::BothFacesSingle => 2.0,
                _ => 1.0,
            };
            let area = crate::geometry::area(&outline).abs();
            let d_min = radii.iter().cloned().fold(f64::INFINITY, f64::min) * 2.0;
            let h = if p.mesh > 0.0 {
                p.mesh
            } else {
                (area / 2500.0)
                    .sqrt()
                    .clamp(3.0, 15.0)
                    .min(d_min.max(6.0) / 1.5)
            };
            let fe = FePlate::new(mesh_polygon(&outline, h), p.t * n_plates, &pts, &radii);
            if fe.is_none() {
                notes.push(
                    "Placa în elemente finite nu s-a putut construi (contur sau găuri nepotrivite): s-a folosit placa rigidă."
                        .into(),
                );
            }
            fe
        }
        _ => None,
    };
    let rigid = RigidBody;
    let mut bodies: Vec<&dyn Body> = (0..nm).map(|_| &rigid as &dyn Body).collect();
    if has_plate {
        match &fe_plate {
            Some(f) => bodies.push(f),
            None => bodies.push(&rigid),
        }
    }
    let mut out_cases = Vec::with_capacity(cases.len());
    let mut gov: Option<(usize, f64)> = None;
    let rest = contact(spec);
    for c in cases {
        let mut left = c.clone();
        if let Some(q) = &rest {
            q.relieve(&mut left.forces);
        }
        let mut r = run_case(
            spec,
            &members,
            &prepared,
            &bolts,
            &bolt_local,
            &pieces,
            &outline,
            &bodies,
            bearing,
            &left,
            fe_plate.as_ref(),
        );
        let press = rest.as_ref().and_then(|q| {
            let p = c.forces.get(q.post)?.p;
            Some((q.post, q.check(p, spec.service_class, c.duration)?))
        });
        if let Some((post, k)) = press {
            r.utilization = r.utilization.max(k.utilization);
            r.members[post].utilization = r.members[post].utilization.max(k.utilization);
            r.members[post].checks.push(k);
        }
        out_cases.push(r);
    }
    // ipoteza determinantă după capacitate (distanțele minime depind doar de unghiuri)
    for (i, r) in out_cases.iter().enumerate() {
        let cap = if r.mechanism || r.utilization.is_infinite() {
            f64::INFINITY
        } else {
            r.members
                .iter()
                .flat_map(|m| m.checks.iter())
                .chain(r.plate.iter())
                .filter(|c| !c.title.starts_with("Distanțe"))
                .map(|c| c.utilization)
                .fold(0.0, f64::max)
        };
        if gov.is_none_or(|(_, u)| cap > u) {
            gov = Some((i, cap));
        }
    }
    if let (Some(i), Some(p)) = (&perforated, &spec.plate) {
        notes.push(format!(
            "Plăcuța perforată: tijele stau în găurile care cad pe fiecare piesă la distanțele minime de capăt și margine; la găurile decalate distanța dintre tije se compară cu elipsa a1, a2. Tabla e modelată plină, cu limita echivalentă {:.0} N/mm² din secțiunea netă (EN 1993-1-1 6.2.3, fu = {:.0} N/mm²).",
            i.f_y_eq, p.f_u
        ));
    }
    let case_max = out_cases.iter().map(|r| r.utilization).fold(0.0, f64::max);
    let geo_max = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);

    if prepared.iter().any(|g| g.target.is_some()) {
        notes.push(
            "Lemn-lemn: distanțele minime și nef se verifică în piesa care poartă grupul; în piesa-țintă se verifică despicarea (8.1.4)."
                .into(),
        );
    }
    if rest.is_some() {
        notes.push("Grinda stă pe stâlp: apăsarea trece prin contact, iar tijele duc doar forța orizontală, momentul și ridicarea.".into());
    }
    if spec.plastic {
        notes.push(format!(
            "Redistribuire plastică: tijele cu mod de cedare ductil (cu articulații plastice) rămân la Fv,Rd și preiau lunecare până la {:.0} mm (valoare aleasă, de confirmat); cele cu mod fragil rămân elastice.",
            spec.slip_limit
        ));
    }
    if fe_plate.is_some() {
        notes.push(
            "Placa în elemente finite: triunghiuri CST în stare plană de tensiune (E = 210 000 N/mm², ν = 0,3), rețea regulată în interiorul conturului (margine în trepte); fiecare tijă se prinde de nodurile din jurul găurii (păianjen rigid), găurile nu sunt decupate din rețea. Tensiunea von Mises se compară cu fy/γM0 în afara zonei găurilor (r < d0); la găuri decid strivirea și secțiunea netă."
                .into(),
        );
    } else if has_plate {
        notes.push(
            "Placa e corp rigid în această etapă: se verifică strivirea găurilor, secțiunea netă în dreptul fiecărei piese și forfecarea tijelor; tensiunile din restul plăcii vin cu modelul în elemente finite."
                .into(),
        );
    }
    notes.push(
        "Rigiditatea tijelor: Ku = 2/3·Kser (EC5 7.1, 2.2.2), aceeași pe orice direcție; forțele se împart după rigiditate și poziție."
            .into(),
    );

    NodeReport {
        bolts,
        outline,
        groups: groups_info,
        geometry,
        max_utilization: geo_max.max(case_max),
        governing: gov.map(|g| g.0),
        cases: out_cases,
        notes,
        plate_mesh: fe_plate.map(|f| f.mesh),
        perforated,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_case(
    spec: &NodeSpec,
    members: &[Member],
    prepared: &[Prepared],
    bolts: &[BoltInfo],
    bolt_local: &[(f64, f64, usize)],
    pieces: &[usize],
    outline: &[P2],
    bodies: &[&dyn Body],
    bearing: usize,
    c: &NodeCase,
    fe: Option<&FePlate>,
) -> NodeCaseResult {
    let nm = members.len();
    let kmod_of = |mi: usize| {
        k_mod(
            spec.members[mi].material.kind(),
            spec.service_class,
            c.duration,
        )
    };
    // arcele
    let mut springs = Vec::with_capacity(bolts.len());
    let mut spring_group = Vec::with_capacity(bolts.len());
    for (gi, pg) in prepared.iter().enumerate() {
        let g = pg.group.clone();
        let kmod = kmod_of(pg.member);
        for &b in &pg.bolts {
            let cap: Option<Box<dyn Fn(P2) -> f64>> = if spec.plastic {
                let shear = pg.shear.clone();
                let g = g.clone();
                let ang_m = spec.members[pg.member].angle_deg;
                let ang_t = pg.target.map(|t| spec.members[t].angle_deg);
                Some(Box::new(move |d: P2| {
                    let am = grain_angle(d, ang_m);
                    let at = ang_t.map(|a| grain_angle(d, a)).unwrap_or(0.0);
                    let fs = shear.at(am, at);
                    let ductile = fs
                        .cap
                        .modes
                        .iter()
                        .min_by(|a, b| a.value.total_cmp(&b.value))
                        .map(|m| m.ductile)
                        .unwrap_or(false);
                    if !ductile {
                        return f64::INFINITY;
                    }
                    let kef = k_ef(&g.fastener, g.per_row.max(1), g.a1, am);
                    shear.faces * kmod * fs.planes as f64 * fs.cap.f_v_rk * kef
                        / GAMMA_M_CONNECTIONS
                }))
            } else {
                None
            };
            springs.push(Spring {
                a: pg.member,
                b: pg.other,
                p: bolts[b].p,
                k: pg.k_u,
                cap,
            });
            spring_group.push(gi);
        }
    }
    let mut loads = Vec::new();
    for (mi, m) in members.iter().enumerate() {
        if mi == bearing {
            continue;
        }
        let f = c.forces.get(mi).copied().unwrap_or_default();
        loads.push(Load {
            body: mi,
            f: scale(add(scale(m.e, f.n), scale(m.n, f.v)), 1000.0),
            m: f.m * 1e6,
        });
    }
    let sol: Solution = solve(
        bodies,
        bearing,
        &springs,
        &loads,
        if spec.plastic { 600 } else { 1 },
    );

    // reacțiunea la piesa-reazem: forțele tijelor pe ea, cu semn schimbat
    let mut fb = [0.0; 2];
    let mut mb = 0.0;
    for (si, s) in springs.iter().enumerate() {
        let f = sol.force[si];
        let f_on = if s.a == bearing {
            Some(f)
        } else if s.b == bearing {
            Some(scale(f, -1.0))
        } else {
            None
        };
        if let Some(f) = f_on {
            fb = add(fb, f);
            mb += s.p[0] * f[1] - s.p[1] * f[0];
        }
    }
    // la placa fixă: în axele globale (n pe x, v pe y)
    let (ex, ny) = match members.get(bearing) {
        Some(b) => (b.e, b.n),
        None => ([1.0, 0.0], [0.0, 1.0]),
    };
    let reaction = MemberForces {
        n: -dot(fb, ex) / 1000.0,
        v: -dot(fb, ny) / 1000.0,
        m: -mb / 1e6,
        p: 0.0,
    };

    // ---------------- tijele ----------------
    let mut bolt_res = Vec::with_capacity(bolts.len());
    for (si, &gi) in spring_group.iter().enumerate() {
        let pg = &prepared[gi];
        let g = &pg.group;
        let f = sol.force[si];
        let fa = norm(f);
        let d = if fa > 0.0 {
            scale(f, 1.0 / fa)
        } else {
            members[pg.member].e
        };
        let (rd, am, at, fs, _) = bolt_rd(spec, pg, g, d, kmod_of(pg.member));
        let (mode, ductile) = governing_mode(&fs);
        bolt_res.push(BoltResult {
            f: scale(f, 1e-3),
            f_abs: fa / 1000.0,
            alpha1: am,
            alpha2: at,
            rd: rd / 1000.0,
            utilization: utilization(fa, rd),
            plastic: sol.plastic[si],
            slip: norm(sol.slip[si]),
            mode,
            ductile,
        });
    }

    // ---------------- verificări pe piese ----------------
    let mut member_checks: Vec<MemberChecks> = (0..nm)
        .map(|mi| MemberChecks {
            member: mi,
            name: spec.members[mi].name.clone(),
            checks: vec![],
            utilization: 0.0,
        })
        .collect();
    if sol.mechanism {
        member_checks[bearing.min(nm - 1)].checks.push(CheckResult::new_or_zero(
            "nod",
            "Nodul e mecanism (piesă prinsă cu o singură tijă sau încărcare peste capacitatea plastică)",
            f64::INFINITY,
            vec![],
        ));
    }
    // colaps: tijele plafonate nu echilibrează încărcarea, sau lunecările cresc nemărginit
    let slip_max = sol.slip.iter().map(|d| norm(*d)).fold(0.0, f64::max);
    let collapse = !sol.mechanism
        && (sol.residual > 1e-2 || (spec.plastic && slip_max > 50.0 * spec.slip_limit.max(1.0)));
    if collapse {
        member_checks[bearing.min(nm - 1)]
            .checks
            .push(CheckResult::new_or_zero(
                "nod (redistribuire plastică)",
                "Colaps plastic: tijele ajunse la Fv,Rd nu mai pot echilibra încărcarea",
                1.0 + sol.residual,
                vec![
                    v("dezechilibru", sol.residual * 100.0, "%"),
                    v("δ_max", slip_max.min(1e4), "mm"),
                ],
            ));
    }
    let mut plate_checks = Vec::new();
    let mut steel_bolt = vec![false; bolts.len()];
    for q in prepared.iter().filter(|q| q.steel) {
        for &b in &q.bolts {
            steel_bolt[b] = true;
        }
    }
    for pg in prepared {
        let mi = pg.member;
        let m = &spec.members[mi];
        let mem = &members[mi];
        let g = &pg.group;
        let f = &g.fastener;
        let kmod = kmod_of(mi);
        let props = m.material.props();
        let rho_k = wc_common::units::in_kg_m3(props.rho_k);
        let range = || pg.bolts.iter().copied();
        // forțele tijelor pe piesă, în coordonate locale
        let fl: Vec<(f64, f64)> = range()
            .map(|b| {
                let ff = sol.force[b];
                (dot(ff, mem.e), dot(ff, mem.n))
            })
            .collect();

        // 1. capacitatea laterală
        let (_, wb) = range()
            .map(|b| (b, &bolt_res[b]))
            .max_by(|a, b| a.1.utilization.total_cmp(&b.1.utilization))
            .unwrap();
        let mut vals = vec![v("F_v,Ed", wb.f_abs, "kN"), v("α", wb.alpha1, "°")];
        if pg.target.is_some() {
            vals.push(v("α țintă", wb.alpha2, "°"));
        }
        vals.extend([
            v("kmod", kmod, ""),
            v("Fv,Rd", wb.rd, "kN"),
            v("lunecare", wb.slip, "mm"),
        ]);
        let n_pl = range().filter(|&b| sol.plastic[b]).count();
        if n_pl > 0 {
            vals.push(v("tije plastice", n_pl as f64, ""));
        }
        member_checks[mi].checks.push(CheckResult::new_or_zero(
            format!("EC5 8.2 ({})", wb.mode),
            "Capacitatea laterală a tijei celei mai solicitate",
            wb.utilization,
            vals,
        ));
        if spec.plastic && n_pl > 0 && !collapse {
            let s_max = range().map(|b| bolt_res[b].slip).fold(0.0, f64::max);
            member_checks[mi].checks.push(CheckResult::new_or_zero(
                "nod (redistribuire plastică)",
                "Lunecarea tijelor plasticizate",
                s_max / spec.slip_limit.max(1e-9),
                vec![v("δ_max", s_max, "mm"), v("δ_u", spec.slip_limit, "mm")],
            ));
        }

        // 2. distanțele minime în piesă, la unghiul fiecărei tije
        let rows = g.rows.max(1);
        let per = g.per_row.max(1);
        let mut need = [0.0f64; 4];
        let mut a3_lab = "a3,c";
        let mut a4_lab = "a4,c";
        let y_top = g.offset + (rows as f64 - 1.0) * g.a2 / 2.0;
        let y_bot = g.offset - (rows as f64 - 1.0) * g.a2 / 2.0;
        let a4_top = m.h / 2.0 - y_top;
        let a4_bot = m.h / 2.0 + y_bot;
        let mut a4_have = a4_top.min(a4_bot);
        for (k, &b) in pg.bolts.iter().enumerate() {
            let br = &bolt_res[b];
            let ms = min_spacing(f, rho_k, br.alpha1, pg.steel);
            need[0] = need[0].max(ms.a1);
            need[1] = need[1].max(ms.a2);
            let (fx, fy) = fl[k];
            if !m.continuous && bolt_local[b].2 == 0 {
                // capătul e spre nod (−x): solicitat dacă tija împinge lemnul spre capăt
                if fx < 0.0 {
                    need[2] = need[2].max(ms.a3_t);
                    a3_lab = "a3,t";
                } else {
                    need[2] = need[2].max(ms.a3_c);
                }
            }
            // marginea spre care împinge tija e solicitată
            let (have, loaded) = if fy > 0.0 {
                (a4_top, true)
            } else if fy < 0.0 {
                (a4_bot, true)
            } else {
                (a4_top.min(a4_bot), false)
            };
            let req = if loaded { ms.a4_t } else { ms.a4_c };
            if loaded && req / have.max(1e-9) > need[3] / a4_have.max(1e-9) {
                a4_lab = "a4,t";
                a4_have = have;
            }
            need[3] = need[3].max(req * a4_have.max(1e-9) / have.max(1e-9));
        }
        let ms_table = min_spacing(f, rho_k, 0.0, pg.steel).table;
        let mut vals = Vec::new();
        let mut u_sp = 0.0f64;
        let mut push = |name: &str, have: f64, req: f64, used: bool| {
            if used {
                u_sp = u_sp.max(req / have.max(1e-9));
                vals.push(v(name, have, "mm"));
                vals.push(v(&format!("{name},min"), req, "mm"));
            }
        };
        push("a1", g.a1, need[0], per > 1 && g.points.is_empty());
        push("a2", g.a2, need[1], rows > 1 && g.points.is_empty());
        push(a3_lab, g.a3, need[2], !m.continuous);
        push(a4_lab, a4_have, need[3], true);
        if let Some((u, pair)) = closest_pair(&g.points, need[0], need[1]) {
            u_sp = u_sp.max(u);
            vals.extend(pair);
        }
        member_checks[mi].checks.push(CheckResult::new_or_zero(
            ms_table,
            "Distanțe minime în piesă",
            u_sp,
            vals,
        ));

        // 3. despicarea piesei (8.1.4)
        let b_tot = pg.held.map_or(m.b * pieces[mi] as f64, |h| h.0);
        let fy_sum: f64 = fl.iter().map(|x| x.1).sum();
        if let Some(r) = splitting(
            b_tot,
            m.h,
            range().map(|b| bolt_local[b].1),
            fy_sum,
            if m.continuous { 0.5 } else { 1.0 },
            kmod,
            &m.name,
        ) {
            member_checks[mi].checks.push(r);
        }
        // în piesa-țintă (lemn-lemn)
        if let Some(t) = pg.target {
            let tm = &members[t];
            let tsm = &spec.members[t];
            let fyt: f64 = range().map(|b| -dot(sol.force[b], tm.n)).sum();
            let ys = range().map(|b| tm.local(bolts[b].p).1);
            let b_t = pg.held.map_or(tsm.b * pieces[t] as f64, |h| h.1);
            if let Some(r) = splitting(
                b_t,
                tsm.h,
                ys,
                fyt,
                if tsm.continuous { 0.5 } else { 1.0 },
                kmod_of(t),
                &format!("{} (de la {})", tsm.name, m.name),
            ) {
                member_checks[t].checks.push(r);
            }
        }

        // 4. secțiunea netă a piesei la întindere
        let n_g = -fl.iter().map(|x| x.0).sum::<f64>(); // > 0: piesa trage de nod
        let slot = match (&spec.plate, pg.steel) {
            (Some(p), true) if pg.position == Some(PlatePosition::Slot) && !m.split() => p.t + 2.0,
            _ => 0.0,
        };
        if n_g > 0.0 && !m.continuous {
            let d0 = hole_timber(f);
            let width = pg.held.map_or((m.b - slot) * pieces[mi] as f64, |h| h.0);
            let a_net = (m.h - rows as f64 * d0).max(0.0) * width;
            let ft = kmod * wc_common::units::in_n_mm2(props.f_t0_k) / gamma_m(m.material.kind());
            member_checks[mi].checks.push(CheckResult::new_or_zero(
                "EC5 6.1.2, 5.2(3)",
                "Întinderea pe secțiunea netă a piesei",
                utilization(n_g / a_net.max(1e-9), ft),
                vec![
                    v("N", n_g / 1000.0, "kN"),
                    v("A_net", a_net, "mm²"),
                    v("σt,0,d", n_g / a_net.max(1e-9), "N/mm²"),
                    v("ft,0,d", ft, "N/mm²"),
                ],
            ));
        }

        // 5. ruperea în bloc (Anexa A), oțel-lemn, piesă întinsă care se termină în nod
        if pg.steel && !m.continuous {
            let pts: Vec<P2> = range()
                .map(|b| {
                    let (x, y, _) = bolt_local[b];
                    [x - m.end - y * m.end_cut_deg.to_radians().tan(), y]
                })
                .collect();
            if let Some(r) = block_shear(
                &pg.shear.spec,
                &pts,
                n_g,
                pg.shear.faces,
                wc_common::units::in_n_mm2(props.f_t0_k),
                wc_common::units::in_n_mm2(props.f_v_k),
                kmod,
                "Ruperea în bloc a lemnului din dreptul tijelor",
            ) {
                member_checks[mi].checks.push(r);
            }
        }

        // 6. oțelul: forfecarea tijei și strivirea găurii în placă
        if let (true, Some(p)) = (pg.steel, &spec.plate) {
            let d0 = hole_steel(f);
            let planes = pg.shear.planes as f64 * pg.shear.faces;
            let n_plates = match pg.position.unwrap_or(p.position) {
                PlatePosition::OuterBoth | PlatePosition::BothFacesSingle => 2.0,
                _ => 1.0,
            };
            if matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel) {
                let a = if f.kind == FastenerKind::Bolt {
                    f.tensile_area()
                } else {
                    std::f64::consts::PI * f.d * f.d / 4.0
                };
                let fv_rd = 0.6 * f.f_u * a / GAMMA_M2;
                let fmax = range().map(|b| norm(sol.force[b])).fold(0.0, f64::max) / planes;
                plate_checks.push(CheckResult::new_or_zero(
                    "SR EN 1993-1-8 Tabel 3.4",
                    format!("{}: forfecarea tijei (pe plan)", m.name),
                    utilization(fmax, fv_rd),
                    vec![
                        v("F_v,Ed", fmax / 1000.0, "kN"),
                        v("A", a, "mm²"),
                        v("F_v,Rd", fv_rd / 1000.0, "kN"),
                    ],
                ));
            }
            // strivirea în placă, gaura cea mai defavorabilă
            let mut worst: Option<(f64, Vec<Value>)> = None;
            for b in range() {
                let ff = scale(sol.force[b], -1.0); // forța tijei pe placă
                let fa = norm(ff);
                if fa <= 0.0 {
                    continue;
                }
                let dd = scale(ff, 1.0 / fa);
                let pp = bolts[b].p;
                let e1 = if outline.len() >= 3 {
                    ray_to_edge(outline, pp, dd).unwrap_or(0.0)
                } else {
                    3.0 * d0
                };
                let p1 = bolts
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != b && steel_bolt[*i])
                    .filter_map(|(_, o)| {
                        let r = sub(o.p, pp);
                        let along = dot(r, dd);
                        (along > 0.0 && dot(r, perp(dd)).abs() < d0).then_some(along)
                    })
                    .fold(f64::INFINITY, f64::min);
                let e2 = if outline.len() >= 3 {
                    let n = perp(dd);
                    ray_to_edge(outline, pp, n)
                        .unwrap_or(0.0)
                        .min(ray_to_edge(outline, pp, scale(n, -1.0)).unwrap_or(0.0))
                } else {
                    1.5 * d0
                };
                let mut ad = e1 / (3.0 * d0);
                if p1.is_finite() {
                    ad = ad.min(p1 / (3.0 * d0) - 0.25);
                }
                let ab = ad.min(f.f_u / p.f_u).clamp(0.0, 1.0);
                let k1 = (2.8 * e2 / d0 - 1.7).clamp(0.0, 2.5);
                let fb_rd = k1 * ab * p.f_u * f.d * p.t / GAMMA_M2;
                let fe = fa / n_plates;
                let u = utilization(fe, fb_rd);
                if worst.as_ref().is_none_or(|w| u > w.0) {
                    let mut vals = vec![
                        v("F_b,Ed", fe / 1000.0, "kN"),
                        v("e1", e1, "mm"),
                        v("e2", e2, "mm"),
                    ];
                    if p1.is_finite() {
                        vals.push(v("p1", p1, "mm"));
                    }
                    vals.extend([
                        v("d0", d0, "mm"),
                        v("k1", k1, ""),
                        v("αb", ab, ""),
                        v("F_b,Rd", fb_rd / 1000.0, "kN"),
                    ]);
                    worst = Some((u, vals));
                }
            }
            if let Some((u, vals)) = worst {
                plate_checks.push(CheckResult::new_or_zero(
                    "SR EN 1993-1-8 Tabel 3.4",
                    format!("{}: strivirea găurii în placă", m.name),
                    u,
                    vals,
                ));
            }
            // secțiunea plăcii în dreptul primei coloane de tije
            if outline.len() >= 3 {
                let x0 = range()
                    .map(|b| bolt_local[b].0)
                    .fold(f64::INFINITY, f64::min);
                let x_cut = x0 - 0.0;
                let pc = mem.to_global(x_cut, 0.0);
                let l = chord_length(outline, pc, mem.n);
                let (holes, d0) = match &p.perforated {
                    Some(pf) => (l / PITCH, pf.hole_d),
                    None => (rows as f64, d0),
                };
                let a_g = l * p.t * n_plates;
                let a_n = (l - holes * d0).max(0.0) * p.t * n_plates;
                let fsum = range().fold([0.0; 2], |acc, b| add(acc, sol.force[b]));
                let ned = norm(fsum);
                let rd = (a_g * p.f_y / GAMMA_M0).min(0.9 * a_n * p.f_u / GAMMA_M2);
                plate_checks.push(CheckResult::new_or_zero(
                    "SR EN 1993-1-1 6.2.3",
                    format!("{}: secțiunea plăcii la prima coloană de tije", m.name),
                    utilization(ned, rd),
                    vec![
                        v("F_Ed", ned / 1000.0, "kN"),
                        v("L", l, "mm"),
                        v("A", a_g, "mm²"),
                        v("A_net", a_n, "mm²"),
                        v("N_Rd", rd / 1000.0, "kN"),
                    ],
                ));
            }
        }
    }
    // placa în elemente finite: tensiunile von Mises
    let mut plate_vm = Vec::new();
    let mut plate_vm_nodes = Vec::new();
    let mut plate_zz = 0.0;
    if let (Some(fe), Some(p), false) = (fe, &spec.plate, sol.mechanism) {
        let q = &sol.q[nm];
        let u = fe.recover(q);
        let vm = fe.von_mises(&u);
        // zona găurilor (r < d0 de la centru) e informativă: acolo decid strivirea și secțiunea netă
        let near_hole = |t: usize| {
            let c = fe.centroid(t);
            fe.points
                .iter()
                .any(|b| (c[0] - b[0]).hypot(c[1] - b[1]) < hole_zone(prepared, bolts, *b))
        };
        let (mut far, mut near) = (0.0f64, 0.0f64);
        for (t, &s) in vm.iter().enumerate() {
            if near_hole(t) {
                near = near.max(s);
            } else {
                far = far.max(s);
            }
        }
        // tensiunile netezite (proiecția L²) în noduri și estimatorul de eroare ZZ
        let (nodal, zz) = fe.smoothed(&u);
        let near_node = |p2: [f64; 2]| {
            fe.points
                .iter()
                .any(|b| (p2[0] - b[0]).hypot(p2[1] - b[1]) < hole_zone(prepared, bolts, *b))
        };
        let far_nodal = fe
            .mesh
            .nodes
            .iter()
            .zip(&nodal)
            .filter(|(p2, _)| !near_node(**p2))
            .map(|(_, s)| crate::recovery::von_mises(*s))
            .fold(0.0f64, f64::max);
        // estimatorul în afara găurilor, unde se face verificarea (la găuri tensiunea e singulară)
        plate_zz = zz.relative_on(|t| !near_hole(t));
        plate_vm_nodes = nodal
            .iter()
            .map(|s| (crate::recovery::von_mises(*s) * 10.0).round() / 10.0)
            .collect();
        let f_d = p.f_y / GAMMA_M0;
        plate_checks.push(CheckResult::new_or_zero(
            "SR EN 1993-1-1 6.2.1 (6.1), MEF",
            "Placa (elemente finite): tensiunea von Mises în afara găurilor",
            utilization(far, f_d),
            vec![
                v("σ_vm,max", far, "N/mm²"),
                v("σ_vm la găuri", near, "N/mm²"),
                v("fy/γM0", f_d, "N/mm²"),
                v("ochi", fe.mesh.h, "mm"),
                v("σ_vm netezit", far_nodal, "N/mm²"),
                v("eroare ZZ", 100.0 * plate_zz, "%"),
            ],
        ));
        plate_vm = vm.iter().map(|x| (x * 10.0).round() / 10.0).collect();
    }
    for mc in &mut member_checks {
        mc.utilization = mc.checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    }
    let utilization = member_checks
        .iter()
        .map(|m| m.utilization)
        .chain(plate_checks.iter().map(|c| c.utilization))
        .fold(0.0, f64::max);
    NodeCaseResult {
        name: c.name.clone(),
        duration: c.duration,
        plastic_bolts: sol.plastic.iter().filter(|p| **p).count(),
        bolts: bolt_res,
        reaction,
        members: member_checks,
        plate: plate_checks,
        displacements: sol
            .q
            .iter()
            .map(|q| {
                if q.len() == 3 {
                    [q[0], q[1], q[2] * 1000.0]
                } else {
                    // placa FE: media punctelor de prindere
                    let m = (q.len() / 2).max(1) as f64;
                    let sx: f64 = q.iter().step_by(2).sum();
                    let sy: f64 = q.iter().skip(1).step_by(2).sum();
                    [sx / m, sy / m, 0.0]
                }
            })
            .collect(),
        converged: sol.converged && !collapse,
        mechanism: sol.mechanism,
        plate_vm,
        plate_vm_nodes,
        plate_zz,
        utilization: if sol.mechanism || collapse {
            f64::INFINITY
        } else {
            utilization
        },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn c24(name: &str, angle: f64, continuous: bool, group: Option<FastenerGroup>) -> NodeMember {
        NodeMember {
            name: name.into(),
            material: StrengthClass::C24,
            b: 100.0,
            h: 160.0,
            angle_deg: angle,
            continuous,
            end: if continuous { 0.0 } else { 60.0 },
            group,
            extra_groups: vec![],
            end_cut_deg: 0.0,
            pieces: 1,
            gap: 0.0,
        }
    }

    fn bolts(rows: usize, per: usize, link: Link) -> FastenerGroup {
        FastenerGroup {
            fastener: Fastener::bolt(12.0, 400.0),
            link,
            rows,
            per_row: per,
            a1: 84.0,
            a2: 60.0,
            a3: 100.0,
            offset: 0.0,
            plate_position: None,
            points: vec![],
        }
    }

    fn plate() -> NodePlate {
        NodePlate {
            position: PlatePosition::Slot,
            t: 8.0,
            f_y: 235.0,
            f_u: 360.0,
            outline: vec![],
            margin: 0.0,
            fe: false,
            mesh: 0.0,
            perforated: None,
        }
    }

    /// Talpă continuă (reazem) + diagonală la 45°, ambele prinse de placă.
    pub(crate) fn truss_node() -> NodeSpec {
        let mut chord_group = bolts(2, 2, Link::Plate);
        chord_group.a3 = 0.0;
        NodeSpec {
            members: vec![
                c24("talpă", 0.0, true, Some(chord_group)),
                c24("diagonală", 45.0, false, Some(bolts(2, 2, Link::Plate))),
            ],
            plate: Some(plate()),
            bearing: 0,
            service_class: ServiceClass::SC1,
            plastic: false,
            slip_limit: 10.0,
            rest: None,
        }
    }

    pub(crate) fn case(n: f64) -> NodeCase {
        NodeCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: vec![
                MemberForces::default(),
                MemberForces {
                    n,
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    #[ignore]
    fn print_report() {
        let mut s = truss_node();
        s.plastic = true;
        let mut c = case(60.0);
        c.forces[1].m = 1.0;
        let r = check_node(&s, &[c]);
        println!("{}", serde_json::to_string_pretty(&r).unwrap());
    }

    #[test]
    fn equilibrium_and_reaction() {
        let s = truss_node();
        let r = check_node(&s, &[case(20.0)]);
        let c = &r.cases[0];
        assert!(!c.mechanism, "{c:?}");
        assert!(
            r.geometry.iter().all(|g| g.utilization.is_finite()),
            "{:?}",
            r.geometry
        );
        // reacțiunea pe talpă: forța diagonalei (20 kN la 45°) proiectată pe axa tălpii, cu semn
        // schimbat: N = −20·cos45, V = −20·sin45
        let k = 20.0 / 2f64.sqrt();
        assert!((c.reaction.n + k).abs() < 1e-6, "{:?}", c.reaction);
        assert!((c.reaction.v + k).abs() < 1e-6);
        // cele 4 tije ale diagonalei, simetrice față de axa ei, iau câte 5 kN în lungul fibrelor
        for b in &c.bolts[4..8] {
            assert!((b.f_abs - 5.0).abs() < 0.2, "{b:?}");
            assert!(b.alpha1 < 3.0);
        }
        // forța pe tijele tălpii e la ~45° față de fibrele ei
        assert!(c.bolts[..4].iter().all(|b| (b.alpha1 - 45.0).abs() < 15.0));
        assert!(c.utilization.is_finite() && c.utilization > 0.0);
        assert!(!r.outline.is_empty());
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("Despicarea"));
    }

    #[test]
    fn plastic_never_increases_peak() {
        let mut s = truss_node();
        // moment mare pe diagonală → tijele de colț se plasticizează
        let mut c = case(10.0);
        c.forces[1].m = 1.5;
        let el = check_node(&s, std::slice::from_ref(&c));
        s.plastic = true;
        let pl = check_node(&s, &[c]);
        let peak = |r: &NodeReport| {
            r.cases[0]
                .bolts
                .iter()
                .map(|b| b.utilization)
                .fold(0.0, f64::max)
        };
        assert!(peak(&pl) <= peak(&el) + 1e-6);
        assert!(pl.cases[0].converged);
    }

    #[test]
    fn plastic_collapse_flagged() {
        let mut s = truss_node();
        s.plastic = true;
        // 4 buloane M12 nu pot duce 80 kN
        let r = check_node(&s, &[case(80.0)]);
        assert!(r.cases[0].utilization.is_infinite());
        assert!(!r.cases[0].converged);
    }

    #[test]
    fn timber_to_timber() {
        // diagonală dublă pe lateralele tălpii, două tăieri, fără placă
        let mut chord = c24("talpă", 0.0, true, None);
        chord.b = 80.0;
        let mut d = c24(
            "diagonală",
            135.0,
            false,
            Some(bolts(
                1,
                2,
                Link::Timber {
                    target: 0,
                    double: true,
                    center: false,
                },
            )),
        );
        d.b = 50.0;
        let s = NodeSpec {
            members: vec![chord, d],
            plate: None,
            bearing: 0,
            service_class: ServiceClass::SC2,
            plastic: true,
            slip_limit: 10.0,
            rest: None,
        };
        let r = check_node(&s, &[case(-8.0)]);
        let c = &r.cases[0];
        assert!(!c.mechanism);
        assert_eq!(r.bolts.len(), 2);
        assert!(c.members[0]
            .checks
            .iter()
            .any(|k| k.title.contains("Despicarea talpă")));
        assert!((c.bolts[0].f_abs - 4.0).abs() < 0.2);
    }

    #[test]
    fn unconnected_member_flagged() {
        let mut s = truss_node();
        s.members[1].group = None;
        let r = check_node(&s, &[case(5.0)]);
        assert!(r.geometry.iter().any(|g| g.utilization.is_infinite()));
        assert!(r.cases[0].mechanism);
    }

    #[test]
    fn fe_plate_matches_rigid_plate_forces_and_gives_stresses() {
        let rigid = truss_node();
        let mut fe = truss_node();
        fe.plate.as_mut().unwrap().fe = true;
        let cases = [case(-20.0)];
        let rr = check_node(&rigid, &cases);
        let rf = check_node(&fe, &cases);
        assert!(rf.plate_mesh.is_some());
        let c = &rf.cases[0];
        assert!(!c.mechanism && c.converged, "{c:?}");
        assert_eq!(c.plate_vm.len(), rf.plate_mesh.as_ref().unwrap().tris.len());
        assert_eq!(
            c.plate_vm_nodes.len(),
            rf.plate_mesh.as_ref().unwrap().nodes.len()
        );
        assert!(c.plate_zz > 0.0 && c.plate_zz < 0.5, "{}", c.plate_zz);
        // forța totală pe tijele diagonalei rămâne 20 kN
        let sum = |r: &NodeReport| -> f64 {
            r.cases[0]
                .bolts
                .iter()
                .zip(&r.bolts)
                .filter(|(_, i)| i.member == 1)
                .map(|(b, _)| {
                    b.f[0] * (45f64.to_radians().cos()) + b.f[1] * (45f64.to_radians().sin())
                })
                .sum::<f64>()
        };
        assert!((sum(&rf).abs() - 20.0).abs() < 0.05, "{}", sum(&rf));
        assert!((sum(&rr).abs() - 20.0).abs() < 0.05);
        let vm = c
            .plate
            .iter()
            .find(|k| k.title.contains("von Mises"))
            .expect("FE check");
        assert!(vm.utilization > 0.0 && vm.utilization.is_finite());
    }
}
