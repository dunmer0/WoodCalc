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

use wc_common::{v, CheckResult, Value};
use wc_connections::slip::k_ser;
use wc_connections::spacing::{k_ef, min_spacing, opposite_faces, pair_distance};
use wc_connections::{Fastener, FastenerKind, FastenerShear, JointMember, JointSpec, JointType};
use wc_materials::coefficients::GAMMA_M_CONNECTIONS;

use crate::body::{Body, RigidBody};
use crate::fe::{mesh_polygon, FePlate};
use crate::geometry::{add, dir, dot, hull_with_margin, inside, perp, scale, P2};
use crate::perforated::resolve;
use crate::plies::{flush, on_plate, on_timber, Held, Shear};
use crate::rest::contact;

/// γM0 pentru oțelul plăcii (SR EN 1993-1-1 6.1).
pub use wc_materials::steel::GAMMA_M0;

mod case;
mod types;
use case::*;
pub use types::*;
#[cfg(test)]
pub(crate) mod tests;

fn single(n: &usize) -> bool {
    *n <= 1
}

pub(crate) fn zero(x: &f64) -> bool {
    *x == 0.0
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
        wc_common::cancel::point();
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
