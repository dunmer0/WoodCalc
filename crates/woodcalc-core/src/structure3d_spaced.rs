//! Piese distanțate cu fururi în structura 3D (EC5 Anexa C.3, `wc_ec5::spaced`): câte fururi are
//! fiecare element, rigiditatea lui la forfecare și prinderea fururilor.
//!
//! Fururile se pun la capetele elementului continuu (nu ale fiecărei bare) și între ele, la cel
//! mult `step`, cu cel puțin trei câmpuri (C.3.1(2)). La elementele scurte, câmpurile se reduc
//! ca fururile să nu se suprapună.

use crate::structure3d::{SectionGroup, Structure3dInput};
use crate::structure3d_elements::Element;
use serde::{Deserialize, Serialize};
use wc_common::units::in_mm;
use wc_common::{v, CheckResult, LoadDuration};
use wc_connections::fastener::{Fastener, FastenerKind};
use wc_connections::joint::{check_joint, JointCase, JointMember, JointSpec, JointType};
use wc_connections::spacing::{min_spacing, opposite_faces};
use wc_ec5::spaced::{PackJoint, SpacedColumn};
use wc_ec5::MemberDesign;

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

impl PieceSpacing {
    /// Câmpurile dintre fururi pe un element de lungime `l` [mm]
    pub fn bays(&self, l: f64) -> usize {
        let run = (l - self.pack).max(0.0);
        let want = (run / (self.step * 1e3).max(1.0) - 1e-6).ceil().max(3.0);
        let fit = (run / self.pack.max(1.0)).floor().max(1.0);
        want.min(fit) as usize
    }
}

/// Alcătuirea elementului de lungime `l` [mm]; `None` = piese alăturate sau o singură piesă.
pub fn column(g: &SectionGroup, l: f64) -> Option<SpacedColumn> {
    let s = g.spaced()?;
    let c = SpacedColumn {
        n: g.pieces,
        t: in_mm(g.member.section.b),
        h: in_mm(g.member.section.h),
        gap: s.gap,
        l2: s.pack,
        l1: ((l - s.pack) / s.bays(l) as f64).max(1.0),
        joint: s.joint,
    };
    Some(c)
}

/// Alcătuirea fiecărei bare, după elementul continuu din care face parte.
pub(crate) fn columns(inp: &Structure3dInput, els: &[Element]) -> Vec<Option<SpacedColumn>> {
    let mut out = vec![None; inp.bars.len()];
    for e in els {
        let c = column(&inp.sections[inp.bars[e.bars[0]].section], e.length() * 1e3);
        for &b in &e.bars {
            out[b] = c;
        }
    }
    out
}

/// Greutatea fururilor raportată la cea a pieselor
pub(crate) fn pack_weight(c: &SpacedColumn, l: f64) -> f64 {
    let packs = (((l - c.l2) / c.l1).round() + 1.0).max(1.0);
    packs * c.l2 * c.gap * (c.n as f64 - 1.0) / (l.max(1.0) * c.n as f64 * c.t)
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
    let rho = wc_common::units::in_kg_m3(m.material.props().rho_k);
    let a3 = min_spacing(f, rho, 0.0, false).a3_t;
    let a1 = if per_row > 1 {
        ((c.l2 - 2.0 * a3) / (per_row as f64 - 1.0)).max(0.1)
    } else {
        a3
    };
    let bolt = matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel);
    let spec = JointSpec {
        joint: JointType::TimberSingle,
        fastener: *f,
        member1: JointMember {
            material: m.material,
            t: c.t,
            h: c.h,
        },
        // bulonul trece prin toată furura și e solicitat invers de cele două piese: fiecărui plan
        // îi rămâne jumătate din grosimea ei
        member2: Some(JointMember {
            material: m.material,
            t: if bolt { c.gap / 2.0 } else { c.gap },
            h: c.h,
        }),
        angle_deg: 0.0,
        both_faces: false,
        rows,
        per_row,
        a1,
        a2: c.h / (rows as f64 + 1.0),
        a3: if per_row > 1 { a3 } else { c.l2 / 2.0 },
        service_class: m.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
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
    let mut rules = r.geometry;
    let mut out = Vec::new();
    for k in r.cases.into_iter().flat_map(|c| c.checks) {
        if k.reference.starts_with("EC5 8.2") {
            if t < 1e-3 {
                continue;
            }
            out.push(CheckResult {
                title: "Prinderea fururilor, tija cea mai solicitată".into(),
                values: [
                    v("T", t / 1e3, "kN/plan"),
                    v("n", (rows * per_row) as f64, "tije/plan"),
                ]
                .into_iter()
                .chain(k.values)
                .collect(),
                ..k
            });
        } else {
            rules.push(CheckResult {
                title: "Distanțele dintre tijele fururilor".into(),
                ..k
            });
        }
    }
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
        let pen = (f.length - c.t).clamp(0.0, c.gap);
        let (u, reference) = opposite_faces(f, c.gap, pen);
        rules.push(CheckResult::new(
            reference,
            "Tijele din cele două fețe ale fururii nu se lovesc",
            u,
            vec![
                v("a", c.gap, "mm"),
                v("t_pen", pen, "mm"),
                v("d", f.d, "mm"),
            ],
        ));
    }
    out.extend(rules.into_iter().filter(|k| k.utilization > 1.0 + 1e-9));
    out
}
