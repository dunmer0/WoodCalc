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

use wc_common::math::rank_key;
use wc_common::{v, CheckResult, Value};
use wc_connections::spacing::{k_ef, opposite_faces, pair_distance};
use wc_connections::{Fastener, FastenerKind, FastenerShear, JointMember, JointSpec, JointType};
use wc_materials::coefficients::GAMMA_M_CONNECTIONS;

use crate::body::{Body, RigidBody};
use crate::geometry::{add, dir, dot, perp, scale, P2};
use crate::perforated::resolve;
use crate::plies::{Held, Shear};
use crate::rest::contact;

/// γM0 pentru oțelul plăcii (SR EN 1993-1-1 6.1).
pub use wc_materials::steel::GAMMA_M0;

mod case;
mod prepare;
mod types;
use case::*;
use prepare::*;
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
            end_tearing: false,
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
    let (shapes, pockets) = crate::fit::outlines(spec);
    let spec = &crate::fit::fitted(spec);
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
            shapes,
            pockets,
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

    // ---------------- tijele, grupurile și placa ----------------
    let Layout {
        bolts,
        bolt_local,
        prepared,
        groups_info,
        pieces,
    } = layout(spec, &members, &mut geometry, &mut notes);
    tie_check(spec, &prepared, plate_fixed, bearing, &mut geometry);
    let outline = plate_outline(spec, &prepared, &bolts, &mut geometry, &mut notes);
    group_geometry(spec, &members, &prepared, &bolts, &mut geometry);

    // ---------------- ipotezele ----------------
    let fe_plate = fe_plate(spec, &prepared, &bolts, &outline, plate_fixed, &mut notes);
    let rigid = RigidBody;
    let mut bodies: Vec<&dyn Body> = (0..nm).map(|_| &rigid as &dyn Body).collect();
    if has_plate {
        match &fe_plate {
            Some(f) => bodies.push(f),
            None => bodies.push(&rigid),
        }
    }
    let mut out_cases = Vec::with_capacity(cases.len());
    let rest = contact(spec);
    let fits = crate::fit::contacts(spec);
    geometry.extend(crate::fit::geometry(&fits));
    let solve = |mut left: NodeCase| {
        if let Some(q) = &rest {
            q.relieve(&mut left.forces);
        }
        run_case(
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
        )
    };
    for c in cases {
        wc_common::cancel::point();
        let mut left = c.clone();
        let mut seated =
            crate::fit::relieve_all(&fits, &mut left.forces, spec.service_class, c.duration);
        let mut r = solve(left);
        // Contactul capetelor așezate e o cale în plus: starea cu toate forțele în tije rămâne
        // în echilibru, deci unde ipoteza nu trece cu el se ia aceea, dacă e mai bună.
        if !seated.is_empty() {
            let pressed = seated.iter().map(|(_, k)| k.utilization);
            let with = pressed.fold(case_rank(&r), f64::max);
            if with > 1.0 {
                let plain = solve(c.clone());
                if case_rank(&plain) < with {
                    r = plain;
                    seated.clear();
                }
            }
        }
        let press = rest.as_ref().and_then(|q| {
            let p = c.forces.get(q.post)?.p;
            Some((q.post, q.check(p, spec.service_class, c.duration)?))
        });
        if let Some((post, k)) = press {
            r.utilization = r.utilization.max(k.utilization);
            r.members[post].utilization = r.members[post].utilization.max(k.utilization);
            r.members[post].checks.push(k);
        }
        for (mi, k) in seated {
            r.utilization = r.utilization.max(k.utilization);
            r.members[mi].utilization = r.members[mi].utilization.max(k.utilization);
            r.members[mi].checks.push(k);
        }
        out_cases.push(r);
    }
    let gov = governing(&out_cases);
    if let (Some(i), Some(p)) = (&perforated, &spec.plate) {
        notes.push(format!(
            "Plăcuța perforată: tijele stau în găurile care cad pe fiecare piesă la distanțele minime de capăt și margine; la găurile decalate distanța dintre tije se compară cu elipsa a1, a2. Tabla e modelată plină, cu limita echivalentă {:.0} N/mm² din secțiunea netă (EN 1993-1-1 6.2.3, fu = {:.0} N/mm²).",
            i.f_y_eq, p.f_u
        ));
    }
    let case_max = out_cases.iter().map(|r| r.utilization).fold(0.0, f64::max);
    let geo_max = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);

    method_notes(
        spec,
        &prepared,
        rest.is_some(),
        fe_plate.is_some(),
        &mut notes,
    );
    fit_notes(&fits, &mut notes);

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
        shapes,
        pockets,
    }
}

/// Utilizarea după care se compară două stări ale aceleiași ipoteze (mecanismul e cel mai rău).
fn case_rank(r: &NodeCaseResult) -> f64 {
    if r.mechanism {
        f64::INFINITY
    } else {
        r.utilization
    }
}

/// Ipoteza determinantă după capacitate (distanțele minime depind doar de unghiuri).
fn governing(out_cases: &[NodeCaseResult]) -> Option<(usize, f64)> {
    let mut gov: Option<(usize, f64)> = None;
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
        // prima dintre ipotezele egale până la zgomotul de calcul
        if gov.is_none_or(|(_, u)| rank_key(cap) > rank_key(u)) {
            gov = Some((i, cap));
        }
    }
    gov
}

/// Observațiile despre capetele așezate pe altă piesă.
pub(crate) fn fit_notes(fits: &[crate::fit::FitContact], notes: &mut Vec<String>) {
    if fits.iter().any(|c| c.step.is_none()) {
        notes.push("Capăt tăiat la fața piesei pe care stă: apăsarea perpendiculară pe față trece prin contact (fără frecare), iar tijele duc forța din lungul feței, momentul și întinderea. Cere tăietură strânsă, fără spațiu între piese.".into());
    }
    if fits.iter().any(|c| c.step.is_some()) {
        notes.push("Capăt chertat (prag): compresiunea din axa piesei trece prin prag, iar tijele duc forța tăietoare, momentul și întinderea. Secțiunea slăbită de prag a piesei care primește nu se verifică aici; lemnul din fața pragului se ia cel mult 8·t_v.".into());
    }
    if !fits.is_empty() {
        notes.push("Contactul e o cale în plus față de tije: într-o ipoteză care nu trece cu el, verificarea se face cu toate forțele în tije (ca la piesele neașezate), dacă așa iese mai bine. Verificările de contact apar doar în ipotezele în care el a fost luat în calcul.".into());
    }
}

/// Observațiile despre metoda de calcul folosită.
fn method_notes(
    spec: &NodeSpec,
    prepared: &[Prepared],
    rest: bool,
    fe_plate: bool,
    notes: &mut Vec<String>,
) {
    let has_plate = spec.plate.is_some();
    if prepared.iter().any(|g| g.target.is_some()) {
        notes.push(
            "Lemn-lemn: distanțele minime și nef se verifică în piesa care poartă grupul; în piesa-țintă se verifică despicarea (8.1.4)."
                .into(),
        );
    }
    if rest {
        notes.push("Grinda stă pe stâlp: apăsarea trece prin contact, iar tijele duc doar forța orizontală, momentul și ridicarea.".into());
    }
    if spec.plastic {
        notes.push(format!(
            "Redistribuire plastică: tijele cu mod de cedare ductil (cu articulații plastice) rămân la Fv,Rd și preiau lunecare până la {:.0} mm (valoare aleasă, de confirmat); cele cu mod fragil rămân elastice.",
            spec.slip_limit
        ));
    }
    if fe_plate {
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
}
