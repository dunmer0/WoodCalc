//! Modelul de bare al fermei și împărțirea încărcărilor de pe tălpi pe barele lor.

use crate::beam_analysis::{ElementLoad, LoadSpec};
use wc_actions::{Action, ActionKind};
use wc_common::units::m;
use wc_statics::{Frame, Member, MemberLoad, Node, Support};
use wc_truss::{layout, Role, SupportType, TrussLayout, TrussType};

use super::*;

/// Doar geometria fermei (noduri + bare), fără calcul: pentru desenul 3D al clădirii.
pub fn truss_layout(t: &TrussType) -> Result<TrussLayout, String> {
    layout(t).map_err(|e| e.to_string())
}

/// Prinderile la capetele barelor: [i, j], `true` = articulat.
///
/// Zăbrelele sunt articulate. O bară de talpă (sau clește) e prinsă rigid într-un nod dacă acolo
/// continuă în linie dreaptă (sub ~5°) o bară din aceeași talpă: tălpile trec continuu peste
/// noduri, iar la reazemul fermei de acoperiș și la coamă rezultă articulații. Fără tălpi
/// continue, rămân rigide doar tălpile care susțin o consolă (streașina). Alegerea utilizatorului
/// are prioritate.
pub fn end_hinges(t: &TrussLayout, continuous: bool) -> Vec<[bool; 2]> {
    let dir = |b: usize, from: usize| {
        let bar = &t.bars[b];
        let other = if bar.i == from { bar.j } else { bar.i };
        let (a, c) = (t.nodes[from], t.nodes[other]);
        let l = ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt();
        [(c[0] - a[0]) / l, (c[1] - a[1]) / l]
    };
    let degree = |n: usize| t.bars.iter().filter(|b| b.i == n || b.j == n).count();
    let far = |b: usize, n: usize| {
        if t.bars[b].i == n {
            t.bars[b].j
        } else {
            t.bars[b].i
        }
    };
    let chord = |r: Role| matches!(r, Role::TopChord | Role::BottomChord | Role::Collar);
    t.bars
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let auto = |node: usize| -> bool {
                if !chord(b.role) {
                    return true;
                }
                let d = dir(bi, node);
                let partner = t.bars.iter().enumerate().find(|(oi, o)| {
                    *oi != bi && o.role == b.role && (o.i == node || o.j == node) && {
                        let e = dir(*oi, node);
                        d[0] * e[0] + d[1] * e[1] < -0.996
                    }
                });
                match partner {
                    None => true,
                    Some(_) if continuous => false,
                    // noduri articulate: rămâne continuă doar talpa care ține o consolă
                    Some((oi, _)) => !(degree(far(bi, node)) == 1 || degree(far(oi, node)) == 1),
                }
            };
            [
                b.hinge_i.unwrap_or_else(|| auto(b.i)),
                b.hinge_j.unwrap_or_else(|| auto(b.j)),
            ]
        })
        .collect()
}

/// Modelul static al fermei.
pub(super) fn truss_frame(t: &TrussLayout, members: &TrussMembers, continuous: bool) -> Frame {
    let nodes = t
        .nodes
        .iter()
        .map(|p| Node::new(m(p[0]), m(p[1])))
        .collect();
    let hinges = end_hinges(t, continuous);
    let out: Vec<Member> = t
        .bars
        .iter()
        .zip(&hinges)
        .map(|(b, h)| {
            let d = members.of(b.role);
            let p = d.material.props();
            Member {
                i: b.i,
                j: b.j,
                e: p.e0_mean,
                g: p.g_mean,
                area: d.section.area(),
                inertia: d.section.i_y(),
                shear_factor: 5.0 / 6.0,
                hinge_i: h[0],
                hinge_j: h[1],
                hinges: vec![],
            }
        })
        .collect();
    Frame {
        nodes,
        members: out,
        supports: t
            .supports
            .iter()
            .map(|s| match s.kind {
                SupportType::Pinned => Support::pinned(s.node),
                SupportType::Roller => Support::roller(s.node),
            })
            .collect(),
        segments: 6,
    }
}

pub(super) fn find_or_add(actions: &mut Vec<Action>, kind: ActionKind, name: &str) -> usize {
    match actions.iter().position(|a| a.kind == kind) {
        Some(i) => i,
        None => {
            actions.push(Action::new(name, kind));
            actions.len() - 1
        }
    }
}

pub(super) fn is_nonzero(l: &MemberLoad) -> bool {
    match *l {
        MemberLoad::Distributed { q_start, q_end, .. } => {
            q_start.value != 0.0 || q_end.value != 0.0
        }
        MemberLoad::Point { force, .. } => force.value != 0.0,
    }
}

/// Abscisele capetelor barei (x_i, x_j).
pub(super) fn bar_x(t: &TrussLayout, b: usize) -> (f64, f64) {
    (t.nodes[t.bars[b].i][0], t.nodes[t.bars[b].j][0])
}

/// O încărcare dată pe talpă (x de la reazemul din stânga) transformată pe bară
/// (x pe orizontală de la nodul i al barei). `None` dacă nu cade pe bară.
fn on_bar(l: &ElementLoad, (xi, xj): (f64, f64), x_ref: f64) -> Option<ElementLoad> {
    let (lo, hi) = (xi.min(xj), xi.max(xj));
    let local = |x: f64| (x - xi).abs();
    let load = match l.load {
        LoadSpec::LineRange {
            value,
            value_end,
            x1,
            x2,
            direction,
        } => {
            let (g1, g2) = (x_ref + x1, x_ref + x2);
            let v2 = value_end.unwrap_or(value);
            let q = |x: f64| {
                if (g2 - g1).abs() < 1e-12 {
                    value
                } else {
                    value + (v2 - value) * (x - g1) / (g2 - g1)
                }
            };
            let (a, b) = (g1.min(g2).max(lo), g1.max(g2).min(hi));
            if b - a < 1e-9 {
                return None;
            }
            LoadSpec::LineRange {
                value: q(a),
                value_end: Some(q(b)),
                x1: local(a),
                x2: local(b),
                direction,
            }
        }
        LoadSpec::Point {
            value,
            x,
            direction,
        } => {
            let g = x_ref + x;
            if g < lo - 1e-9 || g > hi + 1e-9 {
                return None;
            }
            LoadSpec::Point {
                value,
                x: local(g),
                direction,
            }
        }
        other => other,
    };
    Some(ElementLoad {
        action: l.action,
        load,
    })
}

/// Pune încărcările date pe o talpă pe barele ei (o forță concentrată doar pe prima bară).
pub(super) fn distribute(
    loads: &[ElementLoad],
    t: &TrussLayout,
    bars: &[usize],
    x_ref: f64,
    per_bar: &mut [Vec<ElementLoad>],
) {
    for l in loads {
        for &b in bars {
            if let Some(x) = on_bar(l, bar_x(t, b), x_ref) {
                per_bar[b].push(x);
                if matches!(l.load, LoadSpec::Point { .. }) {
                    break;
                }
            }
        }
    }
}
