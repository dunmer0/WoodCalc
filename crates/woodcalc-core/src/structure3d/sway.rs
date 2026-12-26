//! Stâlpi al căror capăt se poate deplasa lateral. Verificarea barelor consideră capetele unui
//! element ținute (β = 1); la o structură fără contravântuiri, sau ținută doar prin încovoierea
//! stâlpilor (contrafișe scurte, stâlpi încastrați), lungimea de flambaj e mai mare.
//!
//! Pe fiecare direcție orizontală se pune la fiecare stâlp perechea de forțe N/L la capete
//! (efectul înclinării lui) și se citește deplasarea relativă δ, cu factorul
//! α = L/δ (metoda din EN 1993-1-1 5.2.1(4), aceeași mecanică la lemn):
//! - cu stâlpii fără rigiditate la încovoiere, α arată doar contravântuirea. α ≥ 4 (ks din
//!   EC5 9.2.5.2) = capetele sunt ținute;
//! - cu structura întreagă, α/(1,2·γM) ≥ 10 = efectele de ordinul 2 rămân sub 10%, deplasarea se
//!   neglijează (DIN EN 1995-1-1/NA 5.4.4, EN 1993-1-1 5.2.1(3));
//! - altfel, cu structura întreagă, N_cr ≈ α·N/1,2 (1,2 = 3/(π²/4), exact la consolă) și
//!   β = π·√(E·I/N_cr)/L.

use crate::structure3d::elements::{Demand, Element, Spans};
use serde::{Deserialize, Serialize};
use wc_common::geom::{norm3, sub3};
use wc_frame3d::{LoadCase, Model, NodeLoad};

/// Factorul de la care contravântuirea ține capetele stâlpilor
const HELD: f64 = 4.0;
/// Factorul (cu rigidități de calcul) de la care efectele de ordinul 2 se neglijează
const SMALL: f64 = 10.0;
/// N_cr din deplasarea de ordinul 1: α supraevaluează cu 3/(π²/4) la consolă
const HORNE: f64 = 1.2;
/// γM pentru rigidități
const GAMMA_E: f64 = 1.3;
/// Rigiditatea la încovoiere rămasă stâlpilor când se judecă doar contravântuirea
const SOFT: f64 = 1e-4;

/// Un stâlp deplasabil pe o direcție.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwayPost {
    /// Indicele elementului
    pub element: usize,
    /// Direcția globală pe care se deplasează: 0 = X, 1 = Y
    pub dir: usize,
    /// Flambajul e în planul lui h (β_y), altfel în planul lui b (β_z)
    pub strong: bool,
    /// Factorul critic al structurii la stâlpul acesta
    pub alpha: f64,
    /// Coeficientul de flambaj necesar
    pub beta: f64,
}

pub(crate) fn vertical(m: &Model, e: &Element) -> bool {
    let (a, b) = (e.nodes[0], e.nodes[e.nodes.len() - 1]);
    let d = sub3(m.nodes[b].v(), m.nodes[a].v());
    d[2].abs() > 0.98 * norm3(d)
}

/// δ/L pe fiecare direcție, pentru fiecare stâlp.
fn drifts(m: &Model, els: &[Element], posts: &[(usize, f64)]) -> Option<[Vec<f64>; 2]> {
    let ends = |k: usize| {
        let n = &els[k].nodes;
        let (a, b) = (n[0], n[n.len() - 1]);
        if m.nodes[a].z < m.nodes[b].z {
            (a, b)
        } else {
            (b, a)
        }
    };
    let cases: Vec<LoadCase> = (0..2)
        .map(|c| LoadCase {
            node_loads: posts
                .iter()
                .flat_map(|&(k, n)| {
                    let (lo, hi) = ends(k);
                    [(hi, 1.0), (lo, -1.0)].map(|(node, s)| {
                        let mut f = [0.0; 6];
                        f[c] = s * n;
                        NodeLoad { node, f }
                    })
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    let r = wc_frame3d::solve(m, &cases).ok()?;
    let of = |c: usize| {
        posts
            .iter()
            .map(|&(k, _)| {
                let (lo, hi) = ends(k);
                let u = &r[c].displacements;
                (u[hi][c] - u[lo][c]) / (els[k].length() * 1e3)
            })
            .collect()
    };
    Some([of(0), of(1)])
}

/// Stâlpii deplasabili. `spans` = deschiderile din verificare, la care se raportează β.
pub(crate) fn sway_posts(
    m: &Model,
    els: &[Element],
    demand: &[Demand],
    spans: &[Spans],
) -> Vec<SwayPost> {
    let posts: Vec<(usize, f64)> = (0..els.len())
        .filter(|&k| demand[k].n > 0.1 && vertical(m, &els[k]))
        .map(|k| (k, demand[k].n))
        .collect();
    if posts.is_empty() {
        return Vec::new();
    }
    let mut whole = m.clone();
    // forțe doar în noduri: un element finit pe bară e exact
    whole.segments = 1;
    for bar in whole.bars.iter_mut() {
        // dintr-o cruce de tiranți lucrează doar unul
        if bar.tension_only || bar.compression_only {
            bar.area *= 0.5;
        }
    }
    let mut braced = whole.clone();
    for &(k, _) in &posts {
        for &b in &els[k].bars {
            braced.bars[b].iy *= SOFT;
            braced.bars[b].iz *= SOFT;
        }
    }
    let (Some(d0), Some(d1)) = (drifts(&braced, els, &posts), drifts(&whole, els, &posts)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in 0..2 {
        for (p, &(k, n)) in posts.iter().enumerate() {
            let alpha = 1.0 / d1[dir][p].max(1e-9);
            if d0[dir][p] * HELD <= 1.0 || alpha >= SMALL * HORNE * GAMMA_E {
                continue;
            }
            let b = els[k].bars[0];
            let Some(ax) = wc_frame3d::bar_axes(m, b) else {
                continue;
            };
            let strong = ax[2][dir].abs() >= ax[1][dir].abs();
            let bar = &m.bars[b];
            let sp = if strong { &spans[k].y } else { &spans[k].z };
            let l = sp
                .iter()
                .map(|s| els[k].at[s.1] - els[k].at[s.0])
                .fold(0.0, f64::max);
            let ei = bar.e * if strong { bar.iy } else { bar.iz };
            let mut n_cr = alpha * n * 1e3 / HORNE;
            // la piesele distanțate, lunecarea fururilor (1/S) intră separat în λ_ef (EC5 C.10)
            if !strong && bar.shear_y > 0.0 {
                n_cr = 1.0 / (1.0 / n_cr - 1e-3 / bar.shear_y).max(1e-12);
            }
            let beta = std::f64::consts::PI * (ei / n_cr).sqrt() / (l * 1e3);
            if beta > 1.0 {
                out.push(SwayPost {
                    element: k,
                    dir,
                    strong,
                    alpha,
                    beta,
                });
            }
        }
    }
    out
}
