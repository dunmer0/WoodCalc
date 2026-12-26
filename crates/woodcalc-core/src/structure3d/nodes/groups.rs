//! Toate nodurile structurii, grupate pe alcătuiri identice (aceleași piese, aceleași unghiuri),
//! cu eforturile fiecărui loc.

use crate::joints::nodes::{NodeAnalysisInput, NodeFromModel};
use crate::joints::seat::{on_purlin, OnPurlin};
use crate::structure3d::{analyze_structure3d, surface_carriers, Structure3dInput};
use serde::{Deserialize, Serialize};
use wc_common::geom::{cross3, norm3, V3};
use wc_nodes::{Link, MemberForces};

use super::*;

/// Un nod al structurii, în planul în care se face îmbinarea.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JointPlace {
    pub node: usize,
    pub normal: V3,
    /// Cu cât se rotesc piesele din `joint` în planul acestui nod [°]
    pub turn: f64,
}

/// Noduri cu aceleași eforturi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLoads {
    pub places: Vec<JointPlace>,
    /// `forces[acțiune][piesă]`, în ordinea pieselor din `joint`
    pub forces: Vec<Vec<MemberForces>>,
}

/// O îmbinare care se repetă în structură: aceleași secțiuni, la aceleași unghiuri (rotite sau
/// oglindite), cu eforturile fiecărui nod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointGroup {
    /// Amprenta geometriei: aceeași = îmbinarea se poate păstra
    pub key: String,
    /// Planul nodului e vertical (stâlp, grindă, contrafișă), nu înclinat sau orizontal
    pub vertical: bool,
    /// Primul nod al grupului, cu eforturile lui
    pub joint: NodeFromModel,
    pub loads: Vec<JointLoads>,
}

/// Planele în care se detaliază nodul: întâi cele verticale, apoi cele cu mai multe bare, până
/// când fiecare bară e prinsă într-unul. Barele `seated` (căpriori așezați pe pane) au îmbinarea
/// lor (`crate::joints::seat`) și nu intră aici.
pub(super) fn detail_planes(inp: &Structure3dInput, n: usize, seated: &OnPurlin) -> Vec<NodePlane> {
    let mut planes = structure_node_planes(inp, n);
    if seated.all().next().is_some() {
        let dirs: Vec<(usize, V3)> = incident(inp, n).iter().map(|x| (x.bar, x.d)).collect();
        let dir = |b: usize| dirs.iter().find(|x| x.0 == b).map(|x| x.1);
        let upright = |b: usize| dir(b).is_some_and(|d| d[2].abs() > 0.99);
        planes.retain_mut(|p| {
            let mut off: Vec<usize> = seated.alone.iter().flat_map(|s| s.1.clone()).collect();
            for (purlin, bars) in &seated.tied {
                if p.bars.contains(purlin) {
                    off.extend(bars);
                } else if p.bars.iter().any(|b| bars.contains(b)) {
                    // stau pe pană, iar pana pe stâlp
                    off.extend(p.bars.iter().filter(|&&b| upright(b)));
                }
            }
            p.bars.retain(|b| !off.contains(b));
            let names: Vec<String> = p.bars.iter().map(|&k| bar_name(inp, k)).collect();
            let what = p.label.split(':').next().unwrap_or_default();
            p.label = format!("{what}: {}", names.join(", "));
            // rămân cel puțin două bare care nu sunt în prelungire
            let Some(first) = p.bars.first().and_then(|&b| dir(b)) else {
                return false;
            };
            p.bars
                .iter()
                .filter_map(|&b| dir(b))
                .any(|d| norm3(cross3(first, d)) > 0.05)
        });
    }
    let vertical = |p: &NodePlane| p.normal[2].abs() < 1e-3;
    planes.sort_by_key(|p| (!vertical(p), std::cmp::Reverse(p.bars.len())));
    let mut held: Vec<usize> = Vec::new();
    planes.retain(|p| {
        let new = p.bars.iter().any(|b| !held.contains(b));
        if new {
            held.extend(&p.bars);
        }
        new
    });
    planes
}

/// Unghiul adus în [0, p), cu zero și p considerate egale.
pub(super) fn fold(a: f64, p: f64) -> f64 {
    let r = a.rem_euclid(p);
    if p - r < 0.02 {
        0.0
    } else {
        r
    }
}

/// Pune piesele în ordinea canonică (reazemul, apoi trigonometric de la el) și întoarce amprenta
/// geometriei, cu unghiul de la care se măsoară. Nodurile identice, și rotite, ajung cu aceeași
/// amprentă și aceeași ordine.
pub(super) fn canonical(j: &mut NodeFromModel) -> (String, f64) {
    let NodeAnalysisInput { spec, forces, .. } = &mut j.input;
    let bearing = spec.bearing;
    let base0 = spec.members[bearing].angle_deg;
    // reazemul continuu n-are capăt: ambele sensuri sunt la fel de bune
    let bases = if spec.members[bearing].continuous {
        vec![base0, base0 + 180.0]
    } else {
        vec![base0]
    };
    let view = |base: f64| {
        let mut order: Vec<(bool, i64, usize, f64)> = spec
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let period = if m.continuous { 180.0 } else { 360.0 };
                let rel = fold(m.angle_deg - base, period);
                (i != bearing, (rel * 10.0 + 0.137).round() as i64, i, rel)
            })
            .collect();
        order.sort_by_key(|o| (o.0, o.1));
        let key: Vec<String> = order
            .iter()
            .map(|&(_, a, i, _)| {
                let m = &spec.members[i];
                format!(
                    "{:?} {:.0}x{:.0}{} {a} {}{:.0}",
                    m.material,
                    m.b,
                    m.h,
                    if m.split() {
                        format!(" {}/{:.0}", m.pieces, m.gap)
                    } else {
                        String::new()
                    },
                    if m.continuous { "c" } else { "" },
                    m.end
                )
            })
            .collect();
        (key.join("; "), base, order)
    };
    let mut best = view(bases[0]);
    for &b in &bases[1..] {
        let v = view(b);
        if v.0 < best.0 {
            best = v;
        }
    }
    let (key, base, order) = best;
    // piesele continue își iau sensul din ordinea canonică; N și V se întorc cu ele
    let turned: Vec<bool> = order
        .iter()
        .map(|&(_, _, i, rel)| (spec.members[i].angle_deg - base - rel).to_radians().cos() < 0.0)
        .collect();
    spec.members = order
        .iter()
        .zip(&turned)
        .map(|(&(_, _, i, _), &t)| {
            let mut m = spec.members[i].clone();
            if t {
                m.angle_deg += if m.angle_deg > 0.0 { -180.0 } else { 180.0 };
            }
            m
        })
        .collect();
    for row in forces.iter_mut() {
        *row = order
            .iter()
            .zip(&turned)
            .map(|(&(_, _, i, _), &t)| {
                let f = row[i];
                let s = if t { -1.0 } else { 1.0 };
                MemberForces {
                    n: s * f.n,
                    v: s * f.v,
                    m: f.m,
                    p: f.p,
                }
            })
            .collect();
    }
    if let Some(r) = &mut spec.rest {
        r.post = order.iter().position(|o| o.2 == r.post).unwrap_or(0);
    }
    let on = if spec.rest.is_some() {
        " pe stâlp"
    } else {
        ""
    };
    // reazemul e acum primul
    spec.bearing = 0;
    for m in &mut spec.members {
        if let Some(g) = &mut m.group {
            if let Link::Timber { target, .. } = &mut g.link {
                *target = 0;
            }
        }
    }
    (format!("{:?} {key}{on}", spec.service_class), base)
}

/// Toate îmbinările structurii, cu alcătuirea `kind`, grupate pe noduri identice. Nodurile unde
/// se întâlnesc mai multe plane au câte o îmbinare în fiecare plan necesar.
pub fn structure_joints(
    inp: &Structure3dInput,
    kind: Node3dKind,
) -> Result<Vec<JointGroup>, String> {
    /// Eforturi mai apropiate de atât [kN, kNm] sunt aceleași
    const SAME: f64 = 0.005;
    let an = analyze_structure3d(&first_order(inp)).map_err(|e| e.to_string())?;
    let mut out: Vec<JointGroup> = Vec::new();
    // unghiul de bază al primului nod din fiecare grup
    let mut bases: Vec<f64> = Vec::new();
    let carriers = surface_carriers(inp);
    for n in 0..inp.nodes.len() {
        // îmbinările de aici sunt între piese de lemn
        if super::has_steel(inp, n) {
            continue;
        }
        let seats = on_purlin(inp, &carriers, n);
        for plane in detail_planes(inp, n, &seats) {
            let vertical = plane.normal[2].abs() < 1e-3;
            // și din spate: nodurile simetrice sunt aceeași îmbinare
            let mut best: Option<(String, f64, NodePlane, NodeFromModel)> = None;
            for side in [plane.clone(), plane.flipped()] {
                let Ok(mut j) = node_in_plane(inp, &an, n, &side, kind, &seats) else {
                    continue;
                };
                let (key, base) = canonical(&mut j);
                if best.as_ref().is_none_or(|b| key < b.0) {
                    best = Some((key, base, side, j));
                }
            }
            let Some((key, base, side, joint)) = best else {
                continue;
            };
            let place = |first: f64| JointPlace {
                node: n,
                normal: side.normal,
                turn: (base - first + 180.0).rem_euclid(360.0) - 180.0,
            };
            let forces = joint.input.forces.clone();
            let Some(k) = out
                .iter()
                .position(|g| g.key == key && g.vertical == vertical)
            else {
                bases.push(base);
                out.push(JointGroup {
                    key,
                    vertical,
                    joint,
                    loads: vec![JointLoads {
                        places: vec![place(base)],
                        forces,
                    }],
                });
                continue;
            };
            let (g, place) = (&mut out[k], place(bases[k]));
            let same = |l: &JointLoads| {
                l.forces
                    .iter()
                    .flatten()
                    .zip(forces.iter().flatten())
                    .all(|(a, b)| {
                        (a.n - b.n).abs() < SAME
                            && (a.v - b.v).abs() < SAME
                            && (a.m - b.m).abs() < SAME
                            && (a.p - b.p).abs() < SAME
                    })
            };
            match g.loads.iter_mut().find(|l| same(l)) {
                Some(l) => l.places.push(place),
                None => g.loads.push(JointLoads {
                    places: vec![place],
                    forces,
                }),
            }
        }
    }
    // grupul are o singură listă de acțiuni: extremele oricăruia dintre nodurile lui
    for g in &mut out {
        let all: Vec<_> = g.loads.iter().map(|l| efforts(&l.forces)).collect();
        let keep = extreme_cases(inp.actions.len(), &g.joint.input.actions, &all);
        pick(&mut g.joint.input.actions, &keep);
        pick(&mut g.joint.input.forces, &keep);
        for l in &mut g.loads {
            pick(&mut l.forces, &keep);
        }
    }
    Ok(out)
}
