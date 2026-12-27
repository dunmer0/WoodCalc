//! Nodul plan și papucul aduse la forma unui ansamblu 3D (aceleași piese, plăci și tije).

use crate::geometry::P2;
use crate::rest::contact;

use super::*;

/// Nodul plan (fermă, șarpantă) ca piesă liberă: planul nodului devine planul x–z (y-ul nodului
/// → z), grosimea pieselor în lungul lui y; plăcile după poziția lor (în fantă, pe o față, pe
/// ambele fețe), tijele în pozițiile din nod; piesa-reazem a nodului devine piesa ținută fix.
pub fn node_to_assembly(ns: &crate::node::NodeSpec) -> Result<AssemblySpec, String> {
    use crate::node::{check_node, group_local, unheld_members, Link, PlatePosition};
    // placa perforată: conturul și tijele din găurile ei
    let ns = &crate::fit::fitted(ns);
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
    if let Some(m) = ns.members.iter().find(|m| m.split()) {
        return Err(format!(
            "{}: piesele distanțate se calculează în plan",
            m.name
        ));
    }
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
            end_tan: if m.continuous {
                0.0
            } else {
                m.end_cut_deg.to_radians().tan()
            },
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
    let fits = crate::fit::contacts(ns);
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
        fit_ends: if fits.is_empty() {
            vec![]
        } else {
            let end = |m: &crate::node::NodeMember| if m.continuous { 0.0 } else { m.end };
            ns.members.iter().map(end).collect()
        },
        fits,
    })
}

/// Eforturile nodului (în originea nodului) aduse în capătul fiecărei piese.
pub fn node_forces(ns: &crate::node::NodeSpec, f: &[crate::node::MemberForces]) -> Vec<AsmForces> {
    let ns = &crate::fit::fitted(ns);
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
        fits: vec![],
        fit_ends: vec![],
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
            end_tan: 0.0,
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
