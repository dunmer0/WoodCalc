//! Elemente continue în structura 3D: barele coliniare, legate rigid cap la cap (împărțite doar
//! pentru că în nod se prinde altă piesă), se verifică drept un singur element. Lungimile de
//! flambaj, de deversare și deschiderea pentru săgeată se măsoară între nodurile în care elementul
//! e ținut lateral pe direcția respectivă, nu între toate nodurile.
//!
//! Un nod intern ține elementul dacă restul structurii e destul de rigid acolo. Rigiditatea C se
//! calculează cu o forță unitară în nod, pe modelul în care barele paralele cu elementul au
//! rigiditatea la încovoiere neglijabilă (nici elementul și nici vecinii lui, care ar flamba
//! odată cu el, nu se sprijină pe ei înșiși):
//! - flambaj și deversare: C ≥ ks·N_d/a, ks = 4 (EC5 9.2.5.2 (9.34)), a = distanța până la cel mai
//!   apropiat reazem lateral; la deversare N_d include și forța din talpa comprimată, M_y/h;
//!   în plus C ≥ 48·E·I/L³ (la compresiuni mici, un nod moale nu trece drept reazem);
//! - săgeată: C ≥ 10 × rigiditatea la mijloc a elementului între reazemele vecine, 48·E·I/L³.
//!
//! Capetele elementului se consideră ținute (nodurile deplasabile se tratează prin β).

use serde::{Deserialize, Serialize};
use wc_common::geom::{dot3, norm3, scale3, sub3, V3};
use wc_frame3d::{LoadCase, Model, NodeLoad};

/// Coeficientul ks din EC5 (9.34)
const KS: f64 = 4.0;
/// De câte ori mai rigid decât elementul trebuie să fie un nod ca să fie reazem pentru săgeată
const K_DEFL: f64 = 10.0;
/// Factorul rigidității la încovoiere a barelor paralele cu elementul
const SOFT: f64 = 1e-4;

/// Un element: barele lui, în ordine, și nodurile (cu unul mai multe decât barele).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub bars: Vec<usize>,
    pub nodes: Vec<usize>,
    /// Poziția nodurilor de-a lungul elementului [m]
    pub at: Vec<f64>,
}

impl Element {
    pub fn length(&self) -> f64 {
        *self.at.last().unwrap_or(&0.0)
    }
}

/// Solicitarea unui element, pentru cerința de rigiditate a reazemelor laterale.
#[derive(Debug, Clone, Copy, Default)]
pub struct Demand {
    /// Compresiunea maximă [kN]
    pub n: f64,
    /// Forța maximă în partea comprimată a secțiunii, N + M_y/h [kN]
    pub flange: f64,
}

/// Între ce noduri ale elementului (indici în `Element::nodes`) stă fiecare bară, pe direcții.
#[derive(Debug, Clone, PartialEq)]
pub struct Spans {
    /// flambaj în planul lui h (deplasare pe z local)
    pub y: Vec<(usize, usize)>,
    /// flambaj în planul lui b (deplasare pe y local)
    pub z: Vec<(usize, usize)>,
    pub ltb: Vec<(usize, usize)>,
    /// săgeata pe y local și pe z local
    pub defl: [Vec<(usize, usize)>; 2],
}

fn dir(m: &Model, b: usize) -> V3 {
    let d = sub3(m.nodes[m.bars[b].j].v(), m.nodes[m.bars[b].i].v());
    scale3(d, 1.0 / norm3(d).max(1e-12))
}

/// Grupează barele în elemente. `section[b]` = grupa de secțiuni a barei.
pub fn elements(m: &Model, section: &[usize]) -> Vec<Element> {
    let nb = m.bars.len();
    let mut at_node: Vec<Vec<usize>> = vec![Vec::new(); m.nodes.len()];
    for (b, bar) in m.bars.iter().enumerate() {
        at_node[bar.i].push(b);
        at_node[bar.j].push(b);
    }
    let axes: Vec<_> = (0..nb).map(|b| wc_frame3d::bar_axes(m, b)).collect();
    let rigid_at = |b: usize, n: usize| {
        let bar = &m.bars[b];
        let (hinge, spring) = if bar.i == n {
            (bar.hinge_i, bar.end_i)
        } else {
            (bar.hinge_j, bar.end_j)
        };
        !hinge && spring == Default::default()
    };
    let out_dir = |b: usize, n: usize| {
        let d = dir(m, b);
        if m.bars[b].i == n {
            d
        } else {
            scale3(d, -1.0)
        }
    };
    // excentricitatea din calcul (axe globale) trebuie să fie aceeași pe tot elementul
    let ecc = |b: usize| m.bars[b].ecc_i.unwrap_or([0.0; 3]);
    let same_ecc = |b: usize, c: usize| norm3(sub3(ecc(b), ecc(c))) < 1e-3;
    let next = |b: usize, n: usize| -> Option<usize> {
        if !rigid_at(b, n) {
            return None;
        }
        at_node[n].iter().copied().find(|&c| {
            c != b
                && section[c] == section[b]
                && m.bars[c].tension_only == m.bars[b].tension_only
                && m.bars[c].compression_only == m.bars[b].compression_only
                && same_ecc(b, c)
                && rigid_at(c, n)
                && dot3(out_dir(b, n), out_dir(c, n)) < -0.9998
                && match (&axes[b], &axes[c]) {
                    (Some(p), Some(q)) => dot3(p[2], q[2]).abs() > 0.999,
                    _ => false,
                }
        })
    };
    let other = |b: usize, n: usize| {
        if m.bars[b].i == n {
            m.bars[b].j
        } else {
            m.bars[b].i
        }
    };
    let mut seen = vec![false; nb];
    let mut out = Vec::new();
    for b0 in 0..nb {
        if seen[b0] {
            continue;
        }
        // până la primul capăt, apoi înapoi
        let (mut b, mut n) = (b0, m.bars[b0].i);
        let mut guard = 0;
        while let Some(c) = next(b, n) {
            guard += 1;
            if seen[c] || next(c, n) != Some(b) || guard > nb {
                break;
            }
            n = other(c, n);
            b = c;
        }
        let mut e = Element {
            bars: vec![b],
            nodes: vec![n, other(b, n)],
            at: vec![0.0, wc_frame3d::bar_length(m, b)],
        };
        seen[b] = true;
        n = other(b, n);
        while let Some(c) = next(b, n) {
            if seen[c] || next(c, n) != Some(b) {
                break;
            }
            seen[c] = true;
            n = other(c, n);
            e.bars.push(c);
            e.nodes.push(n);
            e.at.push(e.length() + wc_frame3d::bar_length(m, c));
            b = c;
        }
        out.push(e);
    }
    out
}

/// Rigiditatea structurii în nodurile interne ale elementelor, pe y și z local [kN/mm]:
/// `[element][nod][direcție]`. Fără elemente cu noduri interne nu se rezolvă nimic.
fn node_stiffness(
    m: &Model,
    els: &[Element],
) -> Result<Vec<Vec<[f64; 2]>>, wc_frame3d::FrameError> {
    let mut out: Vec<Vec<[f64; 2]>> = els.iter().map(|e| vec![[0.0; 2]; e.nodes.len()]).collect();
    let mut todo: Vec<usize> = (0..els.len()).filter(|&k| els[k].bars.len() > 1).collect();
    while let Some(&k0) = todo.first() {
        let d0 = dir(m, els[k0].bars[0]);
        let parallel = |b: usize| dot3(dir(m, b), d0).abs() > 0.9998;
        let (now, later): (Vec<usize>, Vec<usize>) =
            todo.iter().partition(|&&k| parallel(els[k].bars[0]));
        todo = later;
        let mut soft = m.clone();
        // forțe doar în noduri: un element finit pe bară e exact
        soft.segments = 1;
        for (b, bar) in soft.bars.iter_mut().enumerate() {
            if parallel(b) {
                bar.iy *= SOFT;
                bar.iz *= SOFT;
            }
            // dintr-o cruce de tiranți lucrează doar unul
            if bar.tension_only || bar.compression_only {
                bar.area *= 0.5;
            }
        }
        let mut cases = Vec::new();
        let mut what = Vec::new();
        for &k in &now {
            let Some(ax) = wc_frame3d::bar_axes(m, els[k].bars[0]) else {
                continue;
            };
            let inner = els[k].nodes.len() - 1;
            for (q, &node) in els[k].nodes.iter().enumerate().take(inner).skip(1) {
                for c in 0..2 {
                    let d = ax[c + 1];
                    cases.push(LoadCase {
                        node_loads: vec![NodeLoad {
                            node,
                            f: [d[0], d[1], d[2], 0.0, 0.0, 0.0],
                        }],
                        ..Default::default()
                    });
                    what.push((k, q, c, d));
                }
            }
        }
        let res = wc_frame3d::solve(&soft, &cases)?;
        for ((k, q, c, d), r) in what.into_iter().zip(res) {
            let u = r.displacements[els[k].nodes[q]];
            out[k][q][c] = 1.0 / dot3([u[0], u[1], u[2]], d).max(1e-9);
        }
    }
    Ok(out)
}

/// Alege reazemele, de la cel mai rigid nod la cel mai slab; `need(stânga, dreapta)` = rigiditatea
/// cerută [kN/mm] pentru distanțele [m] până la reazemele vecine deja acceptate.
fn spans_of(e: &Element, c: &[f64], need: impl Fn(f64, f64) -> f64) -> Vec<(usize, usize)> {
    let n = e.nodes.len();
    let mut held = vec![false; n];
    held[0] = true;
    held[n - 1] = true;
    let mut order: Vec<usize> = (1..n - 1).collect();
    order.sort_by(|&a, &b| c[b].total_cmp(&c[a]));
    for q in order {
        let l = (0..q).rev().find(|&k| held[k]).unwrap_or(0);
        let r = (q + 1..n).find(|&k| held[k]).unwrap_or(n - 1);
        // un nod fără nicio altă piesă are doar rigiditatea neglijabilă a elementului „înmuiat”
        held[q] = c[q] > need(e.at[q] - e.at[l], e.at[r] - e.at[q]).max(1e-6);
    }
    (0..n - 1)
        .map(|b| {
            (
                (0..=b).rev().find(|&k| held[k]).unwrap_or(0),
                (b + 1..n).find(|&k| held[k]).unwrap_or(n - 1),
            )
        })
        .collect()
}

/// Deschiderile fiecărei bare din fiecare element.
pub fn spans(
    m: &Model,
    els: &[Element],
    demand: &[Demand],
) -> Result<Vec<Spans>, wc_frame3d::FrameError> {
    let st = node_stiffness(m, els)?;
    Ok(els
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let bar = &m.bars[e.bars[0]];
            let cy: Vec<f64> = st[k].iter().map(|x| x[0]).collect();
            let cz: Vec<f64> = st[k].iter().map(|x| x[1]).collect();
            // k·48·E·I/L³ [kN/mm], cu E·I în kN·mm²
            let beam = |k: f64, i: f64| {
                move |l: f64, r: f64| k * 48.0 * bar.e * 1e-3 * i / ((l + r) * 1e3).powi(3)
            };
            let brace = |n: f64, i: f64| {
                move |l: f64, r: f64| (KS * n / (l.min(r) * 1e3)).max(beam(1.0, i)(l, r))
            };
            Spans {
                y: spans_of(e, &cz, brace(demand[k].n, bar.iy)),
                z: spans_of(e, &cy, brace(demand[k].n, bar.iz)),
                ltb: spans_of(e, &cy, brace(demand[k].flange, bar.iz)),
                defl: [
                    spans_of(e, &cy, beam(K_DEFL, bar.iz)),
                    spans_of(e, &cz, beam(K_DEFL, bar.iy)),
                ],
            }
        })
        .collect())
}
