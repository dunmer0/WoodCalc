//! Desenul 3D și extrasul piesei metalice.

use crate::shoe::{Hole3, Plate3, PlateItem};

use super::*;

pub(super) struct Drawing {
    pub plates: Vec<Plate3>,
    pub items: Vec<PlateItem>,
    /// Masa plăcilor [kg].
    pub mass: f64,
    pub holes: Vec<Hole3>,
    /// Colțurile fiecărei piese de lemn.
    pub members: Vec<Vec<V3>>,
    pub welds: Vec<[V3; 2]>,
}

pub(super) fn drawing(sp: &AssemblySpec, prep: &Prepared) -> Drawing {
    let (plates, items, mass) = plates(sp, prep);
    Drawing {
        plates,
        items,
        mass,
        holes: holes(sp, prep),
        members: members(sp, prep),
        welds: welds(sp, prep),
    }
}

/// Plăcile în spațiu, cu extrasul și masa lor.
fn plates(sp: &AssemblySpec, prep: &Prepared) -> (Vec<Plate3>, Vec<PlateItem>, f64) {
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
    (plates3, items, mass)
}

/// Tijele: de unde pornesc, încotro și cât de lungi sunt.
fn holes(sp: &AssemblySpec, prep: &Prepared) -> Vec<Hole3> {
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
    holes
}

/// Colțurile pieselor de lemn (cele două capete, câte patru).
fn members(sp: &AssemblySpec, prep: &Prepared) -> Vec<Vec<V3>> {
    sp.members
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
                            // capătul din nod tăiat oblic (la fața piesei pe care stă)
                            scale3(
                                e,
                                if s == 0.0 {
                                    a * m.h / 2.0 * m.end_tan
                                } else {
                                    s
                                },
                            ),
                            add3(scale3(nh, a * m.h / 2.0), scale3(bd, b * m.b / 2.0)),
                        ),
                    ));
                }
            }
            c
        })
        .collect()
}

/// Cordoanele de sudură, pe fața plăcii-țintă dinspre placa sudată.
fn welds(sp: &AssemblySpec, prep: &Prepared) -> Vec<[V3; 2]> {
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
    welds3
}
