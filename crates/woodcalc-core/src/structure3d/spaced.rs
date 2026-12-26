//! Bare din mai multe piese în structura 3D: distanțate cu fururi (EC5 Anexa C.3, `wc_ec5::spaced`)
//! sau alăturate și prinse mecanic (Anexa C.2, `wc_ec5::joined`). Aici se pun alcătuirea fiecărui
//! element, rigiditatea lui pentru calculul static și verificarea tijelor.
//!
//! Fururile se pun la capetele elementului continuu (nu ale fiecărei bare) și între ele, la cel
//! mult `step`, cu cel puțin trei câmpuri (C.3.1(2)). La elementele scurte, câmpurile se reduc
//! ca fururile să nu se suprapună.

use crate::structure3d::elements::Element;
use crate::structure3d::{SectionGroup, Structure3dInput};
use serde::{Deserialize, Serialize};
use wc_common::units::{in_kg_m3, in_mm, in_n_mm2};
use wc_common::{v, CheckResult, LoadDuration};
use wc_connections::fastener::{Fastener, FastenerKind};
use wc_connections::joint::{check_joint, JointCase, JointMember, JointSpec, JointType};
use wc_connections::slip::k_ser;
use wc_connections::spacing::{min_spacing, opposite_faces};
use wc_ec5::joined::JoinedPieces;
use wc_ec5::spaced::{PackJoint, SpacedColumn};
use wc_ec5::{BuiltUp, DesignForces, MemberDesign};
use wc_materials::coefficients::k_def;

/// Distanța dintre piesele unei grupe de secțiuni și fururile dintre ele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PieceSpacing {
    /// Distanța liberă dintre piese = grosimea fururii [mm]
    pub gap: f64,
    /// Lungimea fururii în lungul piesei [mm]
    pub pack: f64,
    /// Interaxul maxim al fururilor [m]
    pub step: f64,
    pub joint: PackJoint,
    /// Tijele de pe fiecare plan dintre o piesă și o furură (nu la lipire)
    #[serde(default)]
    pub fasteners: Option<PackFasteners>,
}

/// Tijele dintre o piesă și o furură: `rows` rânduri a câte `per_row` în lungul fibrelor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PackFasteners {
    pub fastener: Fastener,
    pub rows: usize,
    pub per_row: usize,
}

/// Prinderea pieselor alăturate: `rows` rânduri de tije pe fiecare plan, la pasul `step` [mm].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PieceJoining {
    pub fastener: Fastener,
    pub rows: usize,
    pub step: f64,
}

impl PieceSpacing {
    /// Câmpurile dintre fururi pe un element de lungime `l` [mm]
    pub fn bays(&self, l: f64) -> usize {
        let run = (l - self.pack).max(0.0);
        let want = (run / (self.step * 1e3).max(1.0) - 1e-6).ceil().max(3.0);
        let fit = (run / self.pack.max(1.0)).floor().max(1.0);
        want.min(fit) as usize
    }
}

/// Stâlpul distanțat pentru un element de lungime `l` [mm]
pub(crate) fn spaced_column(g: &SectionGroup, l: f64) -> Option<SpacedColumn> {
    let s = g.spaced()?;
    Some(SpacedColumn {
        n: g.pieces,
        t: in_mm(g.member.section.b),
        h: in_mm(g.member.section.h),
        gap: s.gap,
        l2: s.pack,
        l1: ((l - s.pack) / s.bays(l) as f64).max(1.0),
        joint: s.joint,
    })
}

fn joined_pieces(g: &SectionGroup) -> Option<JoinedPieces> {
    let j = g.joined()?;
    let p = g.member.material.props();
    let rho = in_kg_m3(p.rho_mean);
    Some(JoinedPieces {
        n: g.pieces,
        t: in_mm(g.member.section.b),
        h: in_mm(g.member.section.h),
        step: j.step.max(1.0),
        rows: j.rows.max(1),
        k_ser: k_ser(&j.fastener, rho, Some(rho)),
        e: in_n_mm2(p.e0_mean),
        kdef: k_def(g.member.material.kind(), g.member.service_class),
    })
}

/// Alcătuirea elementului de lungime `l` [mm]; `None` = o singură piesă sau piese lipite.
pub fn column(g: &SectionGroup, l: f64) -> Option<BuiltUp> {
    spaced_column(g, l)
        .map(BuiltUp::from)
        .or_else(|| joined_pieces(g).map(BuiltUp::from))
}

/// Alcătuirea fiecărei bare, după elementul continuu din care face parte, și lungimea lui [mm].
pub(crate) fn columns(inp: &Structure3dInput, els: &[Element]) -> Vec<Option<(BuiltUp, f64)>> {
    let mut out = vec![None; inp.bars.len()];
    for e in els {
        let l = e.length() * 1e3;
        let c = column(&inp.sections[inp.bars[e.bars[0]].section], l).map(|c| (c, l));
        for &b in &e.bars {
            out[b] = c;
        }
    }
    out
}

/// Rigiditatea unei bare din mai multe piese pe direcția în care se înșiră ele: momentul de inerție
/// al întregului, iar lunecarea prinderii ca deformație din forfecare. Valori de scurtă durată, ca
/// E_mean; fluajul intră separat (k_def). `ultimate` = K_u în loc de K_ser la piesele alăturate.
pub(crate) fn set_stiffness(bar: &mut wc_frame3d::Bar, c: &BuiltUp, l: f64, ultimate: bool) {
    let (iz, s) = match c {
        BuiltUp::Spaced(c) => (
            c.i_tot(),
            c.shear_stiffness(bar.e, LoadDuration::MediumTerm),
        ),
        BuiltUp::Joined(c) => c.frame_stiffness(l, ultimate),
    };
    bar.iz = iz;
    bar.shear_y = s / 1000.0;
}

/// Verificările tijelor dintre piese, pentru o combinație.
pub(crate) fn connection_checks(
    g: &SectionGroup,
    c: &BuiltUp,
    m: &MemberDesign,
    f: &DesignForces,
    duration: LoadDuration,
) -> Vec<CheckResult> {
    match (c, g.spaced(), g.joined()) {
        (BuiltUp::Spaced(c), Some(s), _) => {
            fastener_checks(s, c, m, c.pack_force(m, f, duration).t_pack, duration)
        }
        (BuiltUp::Joined(c), _, Some(j)) => joining_checks(j, c, m, f, duration),
        _ => Vec::new(),
    }
}

/// Greutatea fururilor raportată la cea a pieselor
pub(crate) fn pack_weight(c: &SpacedColumn, l: f64) -> f64 {
    let packs = (((l - c.l2) / c.l1).round() + 1.0).max(1.0);
    packs * c.l2 * c.gap * (c.n as f64 - 1.0) / (l.max(1.0) * c.n as f64 * c.t)
}

/// Un plan de prindere între două piese paralele.
struct Plane {
    t1: f64,
    t2: f64,
    h: f64,
    rows: usize,
    per_row: usize,
    a1: f64,
    a3: f64,
}

/// Capacitatea tijelor de pe un plan, cu forța `t` [N] în lungul fibrelor, și regulile de alcătuire
/// (grosimi, distanțe).
fn plane_checks(
    f: &Fastener,
    m: &MemberDesign,
    p: &Plane,
    t: f64,
    duration: LoadDuration,
    what: &str,
) -> (Vec<CheckResult>, Vec<CheckResult>) {
    let side = |t: f64| JointMember {
        material: m.material,
        t,
        h: p.h,
    };
    let spec = JointSpec {
        joint: JointType::TimberSingle,
        fastener: *f,
        member1: side(p.t1),
        member2: Some(side(p.t2)),
        angle_deg: 0.0,
        both_faces: false,
        rows: p.rows,
        per_row: p.per_row,
        a1: p.a1,
        a2: p.h / (p.rows as f64 + 1.0),
        a3: p.a3,
        service_class: m.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let r = check_joint(
        &spec,
        &[JointCase {
            name: String::new(),
            duration,
            n: t / 1e3,
            v: 0.0,
            m: 0.0,
            f_ax: 0.0,
            seismic: false,
        }],
    );
    let (mut load, mut rules) = (Vec::new(), r.geometry);
    for k in r.cases.into_iter().flat_map(|c| c.checks) {
        if !k.reference.starts_with("EC5 8.2") {
            rules.push(CheckResult {
                title: format!("Distanțele dintre {what}"),
                ..k
            });
        } else if t >= 1e-3 {
            load.push(k);
        }
    }
    (load, rules)
}

/// Tijele din cele două fețe ale unei piese de grosime `t` [mm], în care pătrund cu `f.length − head`
fn both_sides(f: &Fastener, t: f64, head: f64, title: &str) -> CheckResult {
    let pen = (f.length - head).clamp(0.0, t);
    let (u, reference) = opposite_faces(f, t, pen);
    CheckResult::new(
        reference,
        title,
        u,
        vec![v("a", t, "mm"), v("t_pen", pen, "mm"), v("d", f.d, "mm")],
    )
}

fn broken(rules: Vec<CheckResult>) -> impl Iterator<Item = CheckResult> {
    rules.into_iter().filter(|k| k.utilization > 1.0 + 1e-9)
}

fn through(f: &Fastener) -> bool {
    matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel)
}

/// Tijele dintre piesele alăturate, pe planul cel mai solicitat (EC5 C.2.2, Anexa B (B.10)).
fn joining_checks(
    j: &PieceJoining,
    c: &JoinedPieces,
    m: &MemberDesign,
    f: &DesignForces,
    duration: LoadDuration,
) -> Vec<CheckResult> {
    let q = c.slip_force(m, f, duration);
    // o piesă din mijloc e împinsă invers de tijele de pe cele două fețe: la buloanele care trec
    // prin tot, fiecărui plan îi rămâne jumătate din grosimea ei
    let inner = |k: bool| {
        if k && through(&j.fastener) {
            c.t / 2.0
        } else {
            c.t
        }
    };
    let rho = in_kg_m3(m.material.props().rho_k);
    // două tije la rând: distanța a1 și nef la pasul lor
    let plane = Plane {
        t1: inner(c.n > 3),
        t2: inner(c.n > 2),
        h: c.h,
        rows: c.rows,
        per_row: 2,
        a1: c.step,
        a3: min_spacing(&j.fastener, rho, 0.0, false).a3_t,
    };
    let t = q.f * (2 * c.rows) as f64;
    let (load, mut rules) = plane_checks(
        &j.fastener,
        m,
        &plane,
        t,
        duration,
        "tijele care prind piesele",
    );
    if c.n == 3 && !through(&j.fastener) {
        rules.push(both_sides(
            &j.fastener,
            c.t,
            c.t,
            "Tijele din cele două fețe ale piesei din mijloc nu se lovesc",
        ));
    }
    load.into_iter()
        .map(|k| CheckResult {
            reference: format!("EC5 C.2.2 (C.5), Anexa B (B.10), {}", &k.reference[4..]),
            title: "Prinderea dintre piesele alăturate, pe o tijă".into(),
            values: [
                v("Vd", q.v_d / 1e3, "kN"),
                v("Vy", q.v_y / 1e3, "kN"),
                v("s", c.step / c.rows as f64, "mm"),
            ]
            .into_iter()
            .chain(k.values)
            .collect(),
            ..k
        })
        .chain(broken(rules))
        .collect()
}

/// Prinderea fururilor, cu forța `t` [N] pe planul cel mai solicitat. Condițiile de alcătuire apar
/// doar dacă nu sunt respectate.
pub(crate) fn fastener_checks(
    s: &PieceSpacing,
    c: &SpacedColumn,
    m: &MemberDesign,
    t: f64,
    duration: LoadDuration,
) -> Vec<CheckResult> {
    if s.joint == PackJoint::Glued {
        return Vec::new();
    }
    let Some(pf) = &s.fasteners else {
        return vec![CheckResult::new(
            "EC5 C.3.1(2)",
            "Lipsesc tijele care prind fururile",
            f64::INFINITY,
            vec![],
        )];
    };
    let (rows, per_row) = (pf.rows.max(1), pf.per_row.max(1));
    let f = &pf.fastener;
    let rho = in_kg_m3(m.material.props().rho_k);
    let a3 = min_spacing(f, rho, 0.0, false).a3_t;
    let a1 = if per_row > 1 {
        ((c.l2 - 2.0 * a3) / (per_row as f64 - 1.0)).max(0.1)
    } else {
        a3
    };
    let bolt = through(f);
    // bulonul trece prin toată furura și e solicitat invers de cele două piese: fiecărui plan îi
    // rămâne jumătate din grosimea ei
    let plane = Plane {
        t1: c.t,
        t2: if bolt { c.gap / 2.0 } else { c.gap },
        h: c.h,
        rows,
        per_row,
        a1,
        a3: if per_row > 1 { a3 } else { c.l2 / 2.0 },
    };
    let (load, mut rules) = plane_checks(f, m, &plane, t, duration, "tijele fururilor");
    let mut out: Vec<CheckResult> = load
        .into_iter()
        .map(|k| CheckResult {
            title: "Prinderea fururilor, tija cea mai solicitată".into(),
            values: [
                v("T", t / 1e3, "kN/plan"),
                v("n", (rows * per_row) as f64, "tije/plan"),
            ]
            .into_iter()
            .chain(k.values)
            .collect(),
            ..k
        })
        .collect();
    let least = |have: usize, need: usize, title: &str| {
        CheckResult::new(
            "EC5 C.3.1(2)",
            title,
            need as f64 / have as f64,
            vec![v("n", have as f64, ""), v("nmin", need as f64, "")],
        )
    };
    if bolt {
        rules.push(least(rows * per_row, 2, "Cel puțin două buloane pe plan"));
    } else {
        rules.push(least(
            per_row,
            4,
            "Cel puțin patru cuie pe rând, în lungul piesei",
        ));
        // aceeași furură primește tije din ambele părți
        rules.push(both_sides(
            f,
            c.gap,
            c.t,
            "Tijele din cele două fețe ale fururii nu se lovesc",
        ));
    }
    out.extend(broken(rules));
    out
}
