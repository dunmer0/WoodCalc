//! Sudurile dintre plăci: linia comună a două plăci, caracteristicile ei și eforturile din sudură.

use crate::geometry::{inside, P2};
use crate::solver::solve_dense;

use super::*;

pub(super) fn round4(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let m = 10f64.powi(3 - x.abs().log10().floor() as i32);
    (x * m).round() / m
}

pub(super) fn ratio(e: f64, r: f64) -> f64 {
    if r > 0.0 {
        e / r
    } else if e > 1e-9 {
        f64::INFINITY
    } else {
        0.0
    }
}

/// Distanța de la un punct la un segment (2D).
pub(super) fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    wc_common::geom::seg_dist(p, a, b).0
}

/// Distanța de la un punct din interior la conturul poligonului.
pub(super) fn edge_dist(poly: &[P2], p: P2) -> f64 {
    (0..poly.len())
        .map(|i| seg_dist(p, poly[i], poly[(i + 1) % poly.len()]))
        .fold(f64::INFINITY, f64::min)
}

/// Părțile segmentului a–b din interiorul poligonului.
pub(super) fn clip_segment(poly: &[P2], a: P2, b: P2) -> Vec<(P2, P2)> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let mut ts = vec![0.0, 1.0];
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let e = [q[0] - p[0], q[1] - p[1]];
        let den = d[0] * e[1] - d[1] * e[0];
        if den.abs() < 1e-12 {
            continue;
        }
        let w = [p[0] - a[0], p[1] - a[1]];
        let t = (w[0] * e[1] - w[1] * e[0]) / den;
        let s = (w[0] * d[1] - w[1] * d[0]) / den;
        if (0.0..=1.0).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&s) {
            ts.push(t);
        }
    }
    ts.sort_by(|x, y| x.total_cmp(y));
    let at = |t: f64| [a[0] + t * d[0], a[1] + t * d[1]];
    let mut out: Vec<(P2, P2)> = Vec::new();
    for w in ts.windows(2) {
        if w[1] - w[0] < 1e-9 {
            continue;
        }
        let mid = at(0.5 * (w[0] + w[1]));
        // pe contur (muchii comune) contează ca interior
        if inside(poly, mid) || edge_dist(poly, mid) < 1e-6 {
            match out.last_mut() {
                Some(last) if (last.1[0] - at(w[0])[0]).hypot(last.1[1] - at(w[0])[1]) < 1e-9 => {
                    last.1 = at(w[1])
                }
                _ => out.push((at(w[0]), at(w[1]))),
            }
        }
    }
    out
}

/// Linie cu pondere (lungime × pondere = „aria” pe care se integrează) în coordonatele unui plan.
#[derive(Debug, Clone, Copy)]
pub(super) struct WLine {
    pub(super) a: P2,
    pub(super) b: P2,
    pub(super) w: f64,
}

/// Integralele ∫1, ∫u, ∫v, ∫u², ∫uv, ∫v² pe liniile ponderate.
fn moments(lines: &[WLine]) -> [f64; 6] {
    let mut s = [0.0; 6];
    for l in lines {
        let len = (l.b[0] - l.a[0]).hypot(l.b[1] - l.a[1]) * l.w;
        let (u0, v0, u1, v1) = (l.a[0], l.a[1], l.b[0], l.b[1]);
        s[0] += len;
        s[1] += len * (u0 + u1) / 2.0;
        s[2] += len * (v0 + v1) / 2.0;
        s[3] += len * (u0 * u0 + u0 * u1 + u1 * u1) / 3.0;
        s[4] += len * (2.0 * u0 * v0 + u0 * v1 + u1 * v0 + 2.0 * u1 * v1) / 6.0;
        s[5] += len * (v0 * v0 + v0 * v1 + v1 * v1) / 3.0;
    }
    s
}

/// Rezolvă un sistem 3×3 mic, cu o regularizare foarte mică; întoarce soluția și dacă sistemul
/// reproduce încărcarea (altfel direcția lipsă nu poate prelua efortul).
pub(super) fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> (Option<[f64; 3]>, bool) {
    let tr = (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()).max(1e-30);
    let mut k: Vec<Vec<f64>> = a.iter().map(|r| r.to_vec()).collect();
    for (i, row) in k.iter_mut().enumerate() {
        row[i] += 1e-10 * tr;
    }
    match solve_dense(k, b.to_vec()) {
        Some(x) => {
            let x = [x[0], x[1], x[2]];
            let mut ok = true;
            let bn = b.iter().map(|v| v.abs()).fold(0.0, f64::max);
            for i in 0..3 {
                let r: f64 = (0..3).map(|j| a[i][j] * x[j]).sum::<f64>() - b[i];
                if r.abs() > 0.01 * bn + 1e-6 {
                    ok = false;
                }
            }
            (Some(x), ok)
        }
        None => (None, false),
    }
}

/// Câmpul elastic pe un grup de linii (sudură sau secțiune), din forța și momentul în planul
/// (u, v, n) față de originea planului. Întoarce funcția (u, v) → [fu, fv, fn] pe unitatea de
/// „arie” și dacă grupul preia tot efortul.
pub(super) fn line_field(lines: &[WLine], f: V3, m: V3) -> (impl Fn(P2) -> V3, bool) {
    let s = moments(lines);
    // normal: fn = a + b·u + c·v; ∫fn = Fn, ∫v·fn = Mu, −∫u·fn = Mv
    let (xn, okn) = solve3(
        [[s[0], s[1], s[2]], [s[1], s[3], s[4]], [s[2], s[4], s[5]]],
        [f[2], -m[1], m[0]],
    );
    // în plan: fu = Au − ω·v, fv = Av + ω·u; ∫fu = Fu, ∫fv = Fv, ∫(u·fv − v·fu) = Mn
    let (xt, okt) = solve3(
        [
            [s[0], 0.0, -s[2]],
            [0.0, s[0], s[1]],
            [-s[2], s[1], s[3] + s[5]],
        ],
        [f[0], f[1], m[2]],
    );
    let xn = xn.unwrap_or([0.0; 3]);
    let xt = xt.unwrap_or([0.0; 3]);
    (
        move |p: P2| {
            [
                xt[0] - xt[2] * p[1],
                xt[1] + xt[2] * p[0],
                xn[0] + xn[1] * p[0] + xn[2] * p[1],
            ]
        },
        okn && okt,
    )
}

/// Sudura unei plăci-copil pe placa-părinte (coordonatele plăcii-părinte).
#[derive(Debug, Clone, Default)]
pub(super) struct Weld {
    /// Cordoanele (linii, pondere 1)
    pub(super) cordons: Vec<WLine>,
    /// Secțiunea plăcii-copil la sudură: două linii Gauss pe fiecare muchie (pondere t/2)
    pub(super) section: Vec<WLine>,
    /// Punctele extreme ale secțiunii (fibrele ±t/2), pentru tensiuni
    pub(super) fibers: Vec<P2>,
    /// Lungimea sudată (o dată, nu pe cordoane) [mm]
    pub(super) length: f64,
    pub(super) lap: bool,
    /// Muchiile sudate în coordonatele plăcii-copil (pentru legăturile FE)
    pub(super) edges_child: Vec<(P2, P2)>,
}

pub(super) fn find_weld(child: &AsmPlate, cf: &Frame, parent: &AsmPlate, pf: &Frame) -> Weld {
    let mut w = Weld::default();
    let n = child.outline.len();
    let tol = parent.t / 2.0 + child.t / 2.0 + 1.5;
    let lap = dot3(cf.n, pf.n).abs() > 0.7;
    w.lap = lap;
    // direcția grosimii copilului, proiectată în planul părintelui
    let wn = pf.comps(cf.n);
    let wdir = {
        let l = wn[0].hypot(wn[1]);
        if l > 1e-9 {
            [wn[0] / l, wn[1] / l]
        } else {
            [0.0, 0.0]
        }
    };
    for i in 0..n {
        let a3 = cf.to_global(child.outline[i]);
        let b3 = cf.to_global(child.outline[(i + 1) % n]);
        let (la, lb) = (pf.local(a3), pf.local(b3));
        if la[2].abs() > tol || lb[2].abs() > tol || la[2] * lb[2] < -1e-6 {
            continue;
        }
        if !lap && (la[2].abs() < parent.t / 2.0 - 1.0 || lb[2].abs() < parent.t / 2.0 - 1.0) {
            // muchia trece prin placă, nu stă pe fața ei
            continue;
        }
        for (a, b) in clip_segment(&parent.outline, [la[0], la[1]], [lb[0], lb[1]]) {
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < 1.0 {
                continue;
            }
            w.length += len;
            {
                let (ca, cb) = (child.outline[i], child.outline[(i + 1) % n]);
                let d2 = [lb[0] - la[0], lb[1] - la[1]];
                let l2 = (d2[0] * d2[0] + d2[1] * d2[1]).max(1e-12);
                let at = |q: P2| {
                    let s = ((q[0] - la[0]) * d2[0] + (q[1] - la[1]) * d2[1]) / l2;
                    [ca[0] + s * (cb[0] - ca[0]), ca[1] + s * (cb[1] - ca[1])]
                };
                w.edges_child.push((at(a), at(b)));
            }
            if lap {
                w.cordons.push(WLine { a, b, w: 1.0 });
            } else {
                let off = (child.t + child.weld_a) / 2.0;
                let g = child.t / (2.0 * 3f64.sqrt());
                for s in [-1.0, 1.0] {
                    let sh = |p: P2, d: f64| [p[0] + s * d * wdir[0], p[1] + s * d * wdir[1]];
                    w.cordons.push(WLine {
                        a: sh(a, off),
                        b: sh(b, off),
                        w: 1.0,
                    });
                    w.section.push(WLine {
                        a: sh(a, g),
                        b: sh(b, g),
                        w: child.t / 2.0,
                    });
                    w.fibers.push(sh(a, child.t / 2.0));
                    w.fibers.push(sh(b, child.t / 2.0));
                }
            }
        }
    }
    w
}
