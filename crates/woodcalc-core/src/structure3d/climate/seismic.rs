//! Seismul pe structură: masele din încărcările gravitaționale și forțele laterale echivalente
//! (P100-1).

use crate::structure3d::{DrawnLoad, Structure3dInput};
use serde::{Deserialize, Serialize};
use wc_actions::{Action, ActionKind};
use wc_common::geom::{add3, norm3, scale3, sub3, V3};
use wc_frame3d::{BarLoad, Dir, LoadCase};

use super::*;

/// Rezumatul seismului.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeismicInfo {
    /// W = Σ G + Σ ψ2·Q [kN]
    pub weight: f64,
    pub coefficient: f64,
    /// Fb = c·W [kN]
    pub base_shear: f64,
}

/// Un element de masă: încărcare verticală liniar distribuită pe un interval de bară, sau o forță.
pub(super) enum Mass {
    Line {
        bar: usize,
        a: f64,
        b: f64,
        q1: f64,
        q2: f64,
    },
    Node {
        node: usize,
        f: f64,
    },
    Point {
        bar: usize,
        at: f64,
        f: f64,
    },
}

/// Forțele seismice din masele cazurilor `cases` (câte unul pe acțiune a proiectului).
pub(crate) fn seismic_cases(
    inp: &Structure3dInput,
    cases: &[LoadCase],
    warnings: &mut Vec<String>,
) -> (Vec<Generated>, Option<SeismicInfo>) {
    let Some(site) = inp.seismic else {
        return (Vec::new(), None);
    };
    let mut masses: Vec<Mass> = Vec::new();
    for (a, c) in inp.actions.iter().zip(cases) {
        let psi = if a.kind.is_permanent() {
            1.0
        } else if a.kind.is_seismic() {
            0.0
        } else {
            a.kind.psi().psi2
        };
        if psi == 0.0 {
            continue;
        }
        for l in c.bar_loads.iter().filter(|l| l.dir == Dir::Z) {
            let b = &inp.bars[l.bar];
            let (pi, pj) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
            let len = norm3(sub3(pj, pi));
            let k = if l.projected {
                (pj[0] - pi[0]).hypot(pj[1] - pi[1]) / len.max(1e-9)
            } else {
                1.0
            };
            let (q1, q2) = ((-l.q1 * psi * k).max(0.0), (-l.q2 * psi * k).max(0.0));
            if q1 + q2 > 0.0 {
                masses.push(Mass::Line {
                    bar: l.bar,
                    a: l.a.clamp(0.0, len),
                    b: l.b.unwrap_or(len).clamp(0.0, len),
                    q1,
                    q2,
                });
            }
        }
        for p in c.bar_points.iter().filter(|p| p.dir == Dir::Z && p.f < 0.0) {
            masses.push(Mass::Point {
                bar: p.bar,
                at: p.at,
                f: -p.f * psi,
            });
        }
        for n in c.node_loads.iter().filter(|n| n.f[2] < 0.0) {
            masses.push(Mass::Node {
                node: n.node,
                f: -n.f[2] * psi,
            });
        }
    }
    let at = |bar: usize, x: f64| {
        let b = &inp.bars[bar];
        let (pi, pj) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
        let l = norm3(sub3(pj, pi)).max(1e-9);
        add3(pi, scale3(sub3(pj, pi), x / l))
    };
    // (greutatea, poziția) pe fiecare element
    let lumped: Vec<(f64, V3)> = masses
        .iter()
        .map(|m| match *m {
            Mass::Line { bar, a, b, q1, q2 } => {
                let f = 0.5 * (q1 + q2) * (b - a);
                let x = if q1 + q2 > 0.0 {
                    a + (b - a) * (q1 + 2.0 * q2) / (3.0 * (q1 + q2))
                } else {
                    a
                };
                (f, at(bar, x))
            }
            Mass::Point { bar, at: x, f } => (f, at(bar, x)),
            Mass::Node { node, f } => (f, inp.nodes[node].v()),
        })
        .collect();
    let w: f64 = lumped.iter().map(|m| m.0).sum();
    if w <= 1e-9 {
        return (Vec::new(), None);
    }
    let c = site.coefficient();
    let fb = c * w;
    let z0 = inp
        .supports
        .iter()
        .filter_map(|s| inp.nodes.get(s.node))
        .map(|n| n.z)
        .chain(inp.walls.iter().map(|w| w.z))
        .fold(f64::MAX, f64::min);
    let z_min = lumped.iter().map(|m| m.1[2]).fold(f64::MAX, f64::min);
    let z0 = if z0.is_finite() && z0 < f64::MAX {
        z0.min(z_min)
    } else {
        z_min
    };
    let szw: f64 = lumped.iter().map(|m| m.0 * (m.1[2] - z0)).sum();
    // toate masele la aceeași cotă: distribuție uniformă
    let eta = move |p: V3| {
        if szw > 1e-6 * w {
            (p[2] - z0) * w / szw
        } else {
            1.0
        }
    };
    // excentricitatea accidentală: factor liniar (1 + τ·(y − yc)) cu momentul F·0,05·L
    let tors = |ax: usize| {
        let sf: f64 = lumped.iter().map(|m| m.0 * eta(m.1)).sum();
        let yc = lumped.iter().map(|m| m.0 * eta(m.1) * m.1[ax]).sum::<f64>() / sf;
        let i2 = lumped
            .iter()
            .map(|m| m.0 * eta(m.1) * (m.1[ax] - yc).powi(2))
            .sum::<f64>()
            / sf;
        let (lo, hi) = lumped.iter().fold((f64::MAX, f64::MIN), |a, m| {
            (a.0.min(m.1[ax]), a.1.max(m.1[ax]))
        });
        let t = if i2 > 1e-6 {
            0.05 * (hi - lo) / i2
        } else {
            0.0
        };
        (yc, t)
    };
    // forța pe X se excentrează pe Y și invers
    let (tx, ty) = (tors(1), tors(0));
    let mut out = Vec::new();
    for main in 0..2 {
        for sm in [1.0, -1.0] {
            for so in [1.0, -1.0] {
                let (fx, fy) = if main == 0 {
                    (sm, 0.3 * so)
                } else {
                    (0.3 * so, sm)
                };
                // semnul excentricității alternează cu direcția secundară
                let g = |p: V3| -> [f64; 2] {
                    let e = c * eta(p);
                    [
                        fx * e * (1.0 + so * tx.1 * (p[1] - tx.0)),
                        fy * e * (1.0 + so * ty.1 * (p[0] - ty.0)),
                    ]
                };
                let mut case = LoadCase::default();
                let mut drawn = Vec::new();
                for m in &masses {
                    match *m {
                        Mass::Line { bar, a, b, q1, q2 } => {
                            let (g1, g2) = (g(at(bar, a)), g(at(bar, b)));
                            for (ax, dir) in [(0, Dir::X), (1, Dir::Y)] {
                                case.bar_loads.push(BarLoad {
                                    bar,
                                    q1: q1 * g1[ax],
                                    q2: q2 * g2[ax],
                                    a,
                                    b: Some(b),
                                    dir,
                                    projected: false,
                                });
                            }
                            drawn.push(DrawnLoad {
                                bar,
                                a,
                                b,
                                q: [
                                    0.5 * (q1 * g1[0] + q2 * g2[0]),
                                    0.5 * (q1 * g1[1] + q2 * g2[1]),
                                    0.0,
                                ],
                            });
                        }
                        Mass::Point { bar, at: x, f } => {
                            let e = g(at(bar, x));
                            for (ax, dir) in [(0, Dir::X), (1, Dir::Y)] {
                                case.bar_points.push(wc_frame3d::BarPoint {
                                    bar,
                                    f: f * e[ax],
                                    at: x,
                                    dir,
                                });
                            }
                        }
                        Mass::Node { node, f } => {
                            let e = g(inp.nodes[node].v());
                            case.node_loads.push(wc_frame3d::NodeLoad {
                                node,
                                f: [f * e[0], f * e[1], 0.0, 0.0, 0.0, 0.0],
                            });
                        }
                    }
                }
                let sg = |x: f64| if x > 0.0 { "+" } else { "−" };
                let name = if main == 0 {
                    format!("E{}X{}0,3Y", sg(sm), sg(so))
                } else {
                    format!("E{}Y{}0,3X", sg(sm), sg(so))
                };
                out.push(Generated {
                    action: Action {
                        name,
                        kind: ActionKind::Seismic,
                        duration: None,
                        exclusive_group: Some("seism".into()),
                    },
                    base: Vec::new(),
                    case,
                    drawn,
                });
            }
        }
    }
    if site.dissipative() {
        warnings.push("Seism: la DCM / DCH îmbinările se verifică separat, cu βsd și γRd (NP 005 4.5.1); structura 3D verifică doar barele.".into());
    }
    (
        out,
        Some(SeismicInfo {
            weight: w,
            coefficient: c,
            base_shear: fb,
        }),
    )
}
