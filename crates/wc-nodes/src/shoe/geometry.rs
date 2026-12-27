//! Geometria papucului: plăcile în spațiu, găurile și nodul plan echivalent.

use crate::geometry::P2;
use crate::node::{Link, MemberForces, NodeMember, NodePlate, NodeReport, NodeSpec, PlatePosition};

use super::*;

/// Axele piesei în planul x–z: axa e (dinspre placă spre piesă) și perpendiculara n.
fn axes(theta_deg: f64) -> (P2, P2) {
    let t = theta_deg.to_radians();
    let e = [t.sin(), t.cos()];
    let n = [-t.cos(), t.sin()];
    (e, n)
}

/// Punctul de coordonate piesă (s, u) în planul x–z.
fn xz(e: P2, n: P2, s: f64, u: f64) -> P2 {
    [s * e[0] + u * n[0], s * e[1] + u * n[1]]
}

/// Conturul plăcii laterale în planul x–z (fața de jos pe placa de bază).
pub(crate) fn side_outline(sp: &ShoeSpec) -> Vec<P2> {
    let (e, n) = axes(sp.member.angle_deg);
    let tan = sp.member.angle_deg.to_radians().tan();
    let h2 = sp.side.height / 2.0;
    let l = sp.side.length;
    // capătul piesei, tăiat paralel cu placa: s0(u) = −u·tanθ
    let s0 = |u: f64| -u * tan;
    vec![
        xz(e, n, s0(-h2), -h2),
        xz(e, n, s0(-h2) + l, -h2),
        xz(e, n, s0(h2) + l, h2),
        xz(e, n, s0(h2), h2),
    ]
}

/// Nodul plan echivalent: piesa (unghiul axei față de x) legată de plăcile laterale fixe.
/// Capetele tălpii plăcilor laterale (sudura pe placa de bază), pe x [mm].
fn foot(sp: &ShoeSpec) -> (f64, f64) {
    let xs: Vec<f64> = side_outline(sp)
        .iter()
        .filter(|p| p[1].abs() < 1e-6)
        .map(|p| p[0])
        .collect();
    (
        xs.iter().cloned().fold(f64::INFINITY, f64::min),
        xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    )
}

/// Pozițiile pe x ale rigidizărilor (aceleași pe ambele plăci laterale), pe talpa plăcii.
pub(crate) fn gusset_xs(sp: &ShoeSpec) -> Vec<f64> {
    let Some(g) = &sp.gussets else {
        return Vec::new();
    };
    let (f0, f1) = foot(sp);
    let n = g.count;
    (0..n)
        .map(|i| {
            if n == 1 {
                (f0 + f1) / 2.0
            } else {
                f0 + g.t / 2.0 + (f1 - f0 - g.t) * i as f64 / (n as f64 - 1.0)
            }
        })
        .collect()
}

pub(crate) fn node_spec(sp: &ShoeSpec) -> NodeSpec {
    let phi = 90.0 - sp.member.angle_deg;
    let mut groups = sp.groups.clone();
    for g in &mut groups {
        g.link = Link::Plate;
        if g.plate_position.is_none() {
            g.plate_position = Some(PlatePosition::OuterBoth);
        }
    }
    let mut it = groups.into_iter();
    NodeSpec {
        members: vec![NodeMember {
            name: "Piesa".into(),
            material: sp.member.material,
            b: sp.member.b,
            h: sp.member.h,
            angle_deg: phi,
            continuous: false,
            end: 0.0,
            // capătul tăiat paralel cu placa de bază: s0(y) = −y·tanθ
            end_cut_deg: -sp.member.angle_deg,
            fit: None,
            group: it.next(),
            extra_groups: it.collect(),
            pieces: 1,
            gap: 0.0,
        }],
        plate: Some(NodePlate {
            position: PlatePosition::OuterBoth,
            t: sp.side.t,
            f_y: sp.f_y,
            f_u: sp.f_u,
            outline: side_outline(sp),
            margin: 0.0,
            fe: false,
            mesh: 0.0,
            perforated: None,
        }),
        bearing: 1,
        service_class: sp.service_class,
        plastic: sp.plastic,
        slip_limit: sp.slip_limit,
        rest: None,
    }
}

/// Forța totală din piesă în planul x–z [kN] și momentul în origine [kNm].
pub(super) fn member_force(sp: &ShoeSpec, f: &ShoeForces) -> (P2, f64) {
    let (e, n) = axes(sp.member.angle_deg);
    ([f.n * e[0] + f.v * n[0], f.n * e[1] + f.v * n[1]], f.m)
}

/// Împarte forța: compresiunea normală pe placă trece prin contact, restul prin tije. Întoarce
/// (forța pe contact [kN, ≤ 0 pe z], eforturile pe tije în axele piesei).
pub(super) fn split(sp: &ShoeSpec, f: &ShoeForces) -> (f64, MemberForces) {
    let (fv, m) = member_force(sp, f);
    let contact = fv[1].min(0.0);
    let rest = [fv[0], fv[1] - contact];
    let (e, n) = axes(sp.member.angle_deg);
    // în nod, axa piesei e la 90° − θ față de x: e_nod = e, n_nod = perp(e) = n
    let nn = rest[0] * e[0] + rest[1] * e[1];
    let vv = rest[0] * n[0] + rest[1] * n[1];
    (
        contact,
        MemberForces {
            n: nn,
            v: vv,
            m,
            p: 0.0,
        },
    )
}

/// Geometria 3D (plăci, găuri, piesa) și extrasul de plăci.
pub(super) fn geometry3(
    sp: &ShoeSpec,
    node: &NodeReport,
) -> (Vec<Plate3>, Vec<Hole3>, Vec<[f64; 3]>, Vec<PlateItem>) {
    let b2 = sp.member.b / 2.0;
    let ys = b2 + sp.side.t / 2.0;
    let mut plates = Vec::new();
    let bp = &sp.base;
    let (x0, x1) = (bp.offset_x - bp.length / 2.0, bp.offset_x + bp.length / 2.0);
    let (y0, y1) = (-bp.width / 2.0, bp.width / 2.0);
    let zb = -bp.t / 2.0;
    plates.push(Plate3 {
        name: "Placa de bază".into(),
        kind: "base".into(),
        outline: vec![[x0, y0, zb], [x1, y0, zb], [x1, y1, zb], [x0, y1, zb]],
        normal: [0.0, 0.0, 1.0],
        t: bp.t,
        width: bp.width,
        length: bp.length,
    });
    let so = side_outline(sp);
    let zs: Vec<f64> = so.iter().map(|p| p[1]).collect();
    let sz1 = zs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    for (k, y) in [(1, -ys), (2, ys)] {
        plates.push(Plate3 {
            name: format!("Placa laterală {k}"),
            kind: "side".into(),
            outline: so.iter().map(|p| [p[0], y, p[1]]).collect(),
            normal: [0.0, 1.0, 0.0],
            t: sp.side.t,
            width: sp.side.height,
            length: sp.side.length,
        });
    }
    let mut items = vec![
        PlateItem {
            label: format!("PL{}×{} L={}", bp.t, bp.width, bp.length),
            count: 1,
        },
        PlateItem {
            label: format!("PL{}×{} L={}", sp.side.t, sp.side.height, sp.side.length),
            count: 2,
        },
    ];
    if let Some(g) = &sp.gussets {
        let yo = b2 + sp.side.t;
        for x in gusset_xs(sp) {
            for s in [-1.0, 1.0] {
                plates.push(Plate3 {
                    name: "Rigidizare".into(),
                    kind: "gusset".into(),
                    outline: vec![
                        [x, s * yo, 0.0],
                        [x, s * (yo + g.width), 0.0],
                        [x, s * yo, g.height],
                    ],
                    normal: [1.0, 0.0, 0.0],
                    t: g.t,
                    width: g.width,
                    length: g.height,
                });
            }
        }
        if g.count > 0 {
            items.push(PlateItem {
                label: format!("PL{}×{} L={}", g.t, g.width, g.height),
                count: 2 * g.count,
            });
        }
    }
    // tijele: din nodul plan (x, z), pe toată lățimea sau din fiecare față
    let mut holes = Vec::new();
    let mut k = 0;
    for g in &sp.groups {
        let n = g.rows.max(1) * g.per_row.max(1);
        let through = g.plate_position != Some(PlatePosition::BothFacesSingle);
        for b in node.bolts.iter().skip(k).take(n) {
            if through {
                holes.push(Hole3 {
                    p: [b.p[0], -(b2 + sp.side.t + 10.0), b.p[1]],
                    dir: [0.0, 1.0, 0.0],
                    length: sp.member.b + 2.0 * sp.side.t + 20.0,
                    d: g.fastener.d,
                    kind: "rod".into(),
                });
            } else {
                let len = if g.fastener.length > 0.0 {
                    g.fastener.length
                } else {
                    b2
                };
                for s in [-1.0, 1.0] {
                    holes.push(Hole3 {
                        p: [b.p[0], s * (b2 + sp.side.t), b.p[1]],
                        dir: [0.0, -s, 0.0],
                        length: len.min(sp.member.b),
                        d: g.fastener.d,
                        kind: "screw".into(),
                    });
                }
            }
        }
        k += n;
    }
    if let Some(a) = &sp.anchors {
        for p in &a.positions {
            holes.push(Hole3 {
                p: [p[0], p[1], 0.0],
                dir: [0.0, 0.0, -1.0],
                length: 120.0,
                d: a.d,
                kind: "anchor".into(),
            });
        }
    }
    // piesa: cutia de la capătul tăiat, pe o lungime cât plăcile laterale + 250 mm
    let (e, n) = axes(sp.member.angle_deg);
    let tan = sp.member.angle_deg.to_radians().tan();
    let lm = sp.side.length + 250.0;
    let h2 = sp.member.h / 2.0;
    let mut member = Vec::new();
    for (s_add, u) in [(0.0, -h2), (lm, -h2), (lm, h2), (0.0, h2)] {
        let p = xz(e, n, -u * tan + s_add, u);
        member.push([p[0], -b2, p[1]]);
    }
    for i in 0..4 {
        let p = member[i];
        member.push([p[0], b2, p[2]]);
    }
    let _ = sz1;
    (plates, holes, member, items)
}
