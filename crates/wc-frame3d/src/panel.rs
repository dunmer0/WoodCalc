//! Panouri de forfecare (diafragme) prinse între patru noduri: rigiditatea lor în model.

use serde::{Deserialize, Serialize};
use skyline::Skyline;
use wc_common::geom::{dot3, norm3, scale3, sub3, V3};

use super::*;

/// Placă legată de structură în nodurile conturului, cu rigiditate doar la forfecare în planul ei
/// (câmp de forfecare: compresiunile și întinderile rămân în barele de pe margini). Lunecarea
/// unghiulară γ e a deplasării liniare celei mai apropiate de deplasările nodurilor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShearPanel {
    /// Nodurile conturului, în ordine
    pub nodes: Vec<usize>,
    /// Axele plăcii, unitare și perpendiculare
    pub u: V3,
    pub v: V3,
    /// Aria [m²]
    pub area: f64,
    /// Rigiditatea la forfecare G·t, cu lunecarea prinderilor [kN/m]
    pub gt: f64,
}

/// Placa pregătită pentru asamblare: nodurile cu bare și coeficienții lui γ [1/m] pe axele globale.
pub(super) struct PanelB {
    pub(super) nodes: Vec<(usize, V3)>,
}

/// Diafragmele pregătite pentru asamblare. `adj` vine cu vecinii prin bare ai fiecărui nod și
/// primește vecinii prin diafragme; la ieșire listele sunt sortate și fără repetiții.
pub(super) fn panels_with_adjacency(model: &Model, adj: &mut [Vec<usize>]) -> Vec<PanelB> {
    let nn = model.nodes.len();
    let has_bar: Vec<bool> = adj.iter().map(|a| !a.is_empty()).collect();
    let panels: Vec<PanelB> = model
        .panels
        .iter()
        .map(|p| panel_b(model, p, &|n| n < nn && has_bar[n]))
        .collect();
    for p in &panels {
        for (a, _) in &p.nodes {
            adj[*a].extend(p.nodes.iter().map(|x| x.0).filter(|b| b != a));
        }
    }
    for a in adj.iter_mut() {
        a.sort_unstable();
        a.dedup();
    }
    panels
}

fn panel_b(m: &Model, p: &ShearPanel, active: &dyn Fn(usize) -> bool) -> PanelB {
    let mut nodes: Vec<usize> = p.nodes.iter().copied().filter(|&n| active(n)).collect();
    nodes.sort_unstable();
    nodes.dedup();
    let n = nodes.len() as f64;
    let xy: Vec<[f64; 2]> = nodes
        .iter()
        .map(|&k| [dot3(m.nodes[k].v(), p.u), dot3(m.nodes[k].v(), p.v)])
        .collect();
    let c = xy
        .iter()
        .fold([0.0; 2], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n]);
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for q in &xy {
        let (x, y) = (q[0] - c[0], q[1] - c[1]);
        sxx += x * x;
        sxy += x * y;
        syy += y * y;
    }
    let det = sxx * syy - sxy * sxy;
    if nodes.len() < 3 || det < 1e-9 {
        return PanelB { nodes: Vec::new() };
    }
    PanelB {
        nodes: nodes
            .iter()
            .zip(&xy)
            .map(|(&k, q)| {
                let (x, y) = (q[0] - c[0], q[1] - c[1]);
                // γ = ∂u/∂y + ∂v/∂x
                let bu = (sxx * y - sxy * x) / det;
                let bv = (syy * x - sxy * y) / det;
                (k, std::array::from_fn(|i| bu * p.u[i] + bv * p.v[i]))
            })
            .collect(),
    }
}

impl PanelB {
    /// Ecuațiile plăcii și coeficienții lui γ pe ele
    pub(super) fn eqs(&self, eq: &[[Option<usize>; 6]]) -> Vec<(usize, f64)> {
        self.nodes
            .iter()
            .flat_map(|(n, g)| (0..3).filter_map(|q| eq[*n][q].map(|e| (e, g[q]))))
            .collect()
    }

    pub(super) fn assemble(&self, p: &ShearPanel, eq: &[[Option<usize>; 6]], k: &mut Skyline) {
        let list = self.eqs(eq);
        for &(ea, ga) in &list {
            for &(eb, gb) in &list {
                if eb <= ea {
                    k.add(ea, eb, p.gt * p.area * ga * gb);
                }
            }
        }
    }

    /// Fluxul de forfecare; adaugă forțele plăcii la echilibrul nodurilor și corectează barele de
    /// pe margini.
    pub(super) fn recover(
        &self,
        m: &Model,
        p: &ShearPanel,
        disp: &dyn Fn(usize) -> [f64; 6],
        reac: &mut [[f64; 6]],
        bars: &mut [BarResult],
    ) -> f64 {
        let gamma: f64 = self
            .nodes
            .iter()
            .map(|(n, g)| {
                let d = disp(*n);
                dot3([d[0], d[1], d[2]], *g)
            })
            .sum();
        let flow = p.gt * gamma;
        let force: Vec<(usize, V3)> = self
            .nodes
            .iter()
            .map(|(n, g)| (*n, scale3(*g, -flow * p.area)))
            .collect();
        for (n, f) in &force {
            for q in 0..3 {
                reac[*n][q] -= f[q];
            }
        }
        edge_axial(m, p, &force, bars);
        flow
    }
}

/// Barele de pe marginile unei plăci primesc forfecarea distribuit, nu doar în noduri: corectează
/// efortul axial pe lungimea marginii (în medie zero, la capete ±v·L/2). `force` = forța plăcii
/// asupra fiecărui nod al ei.
pub(super) fn edge_axial(m: &Model, p: &ShearPanel, force: &[(usize, V3)], bars: &mut [BarResult]) {
    for q in 0..p.nodes.len() {
        let (a, b) = (
            m.nodes[p.nodes[q]].v(),
            m.nodes[p.nodes[(q + 1) % p.nodes.len()]].v(),
        );
        let l = norm3(sub3(b, a));
        if l < 1e-6 {
            continue;
        }
        let e = scale3(sub3(b, a), 1.0 / l);
        let on = |x: V3| {
            let d = sub3(x, a);
            let t = dot3(d, e);
            (norm3(sub3(d, scale3(e, t))) < 0.02 && t > -0.02 && t < l + 0.02).then_some(t)
        };
        let f: Vec<(f64, f64)> = force
            .iter()
            .filter_map(|(n, f)| on(m.nodes[*n].v()).map(|t| (t, dot3(*f, e))))
            .collect();
        let total: f64 = f.iter().map(|x| x.1).sum();
        for (k, bar) in m.bars.iter().enumerate() {
            let (Some(ti), Some(tj)) = (on(m.nodes[bar.i].v()), on(m.nodes[bar.j].v())) else {
                continue;
            };
            let mid = (ti + tj) / 2.0;
            let before: f64 = f.iter().filter(|x| x.0 < mid).map(|x| x.1).sum();
            let len = bars[k].length.max(1e-9);
            for s in bars[k].stations.iter_mut() {
                let t = ti + (tj - ti) * s.x / len;
                s.n += before - total * t / l;
            }
        }
    }
}
