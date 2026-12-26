//! Element finit de placă subțire (shell plan) pe triunghi: membrană CST + încovoiere DKT
//! (Discrete Kirchhoff Triangle, Batoz 1980), 6 grade de libertate pe nod.
//!
//! În reperul local al plăcii gradele de libertate ale unui nod sunt (u, v, w, θx, θy, θz), cu
//! θx = ∂w/∂y și θy = −∂w/∂x (rotirile adevărate în jurul axelor x, y); θz („drilling”) are doar
//! o rigiditate fictivă mică. În reperul global, aceleași componente se rotesc cu matricea plăcii.
#![allow(clippy::needless_range_loop)]

use crate::fe::{Skyline, E_STEEL, NU_STEEL};
use crate::geometry::P2;

/// Funcțiile de formă pătratice ale triunghiului cu 6 noduri (4 pe latura 2-3, 5 pe 3-1, 6 pe
/// 1-2), în coordonatele naturale (ξ, η).
fn n6(xi: f64, eta: f64) -> [f64; 6] {
    let l = 1.0 - xi - eta;
    [
        l * (2.0 * l - 1.0),
        xi * (2.0 * xi - 1.0),
        eta * (2.0 * eta - 1.0),
        4.0 * xi * eta,
        4.0 * eta * l,
        4.0 * xi * l,
    ]
}

/// βx, βy (rotirile normalei, β = −∇w) ca funcții liniare de gradele de libertate
/// (w, θx, θy) ale celor trei noduri.
pub(crate) fn dkt_h(p: [P2; 3], xi: f64, eta: f64) -> ([f64; 9], [f64; 9]) {
    let n = n6(xi, eta);
    // laturile k = 4, 5, 6 ↔ ij = 23, 31, 12
    let sides = [(1, 2), (2, 0), (0, 1)];
    let mut a = [0.0; 3];
    let mut b = [0.0; 3];
    let mut c = [0.0; 3];
    let mut d = [0.0; 3];
    let mut e = [0.0; 3];
    for (k, &(i, j)) in sides.iter().enumerate() {
        let xij = p[i][0] - p[j][0];
        let yij = p[i][1] - p[j][1];
        let l2 = xij * xij + yij * yij;
        a[k] = -xij / l2;
        b[k] = 0.75 * xij * yij / l2;
        c[k] = (0.25 * xij * xij - 0.5 * yij * yij) / l2;
        d[k] = -yij / l2;
        e[k] = (0.25 * yij * yij - 0.5 * xij * xij) / l2;
    }
    // indici: 4 → 0, 5 → 1, 6 → 2
    let (n1, n2, n3, n4, n5, n6_) = (n[0], n[1], n[2], n[3], n[4], n[5]);
    let hx = [
        1.5 * (a[2] * n6_ - a[1] * n5),
        b[1] * n5 + b[2] * n6_,
        n1 - c[1] * n5 - c[2] * n6_,
        1.5 * (a[0] * n4 - a[2] * n6_),
        b[2] * n6_ + b[0] * n4,
        n2 - c[2] * n6_ - c[0] * n4,
        1.5 * (a[1] * n5 - a[0] * n4),
        b[0] * n4 + b[1] * n5,
        n3 - c[0] * n4 - c[1] * n5,
    ];
    let hy = [
        1.5 * (d[2] * n6_ - d[1] * n5),
        -n1 + e[1] * n5 + e[2] * n6_,
        -b[1] * n5 - b[2] * n6_,
        1.5 * (d[0] * n4 - d[2] * n6_),
        -n2 + e[2] * n6_ + e[0] * n4,
        -b[2] * n6_ - b[0] * n4,
        1.5 * (d[1] * n5 - d[0] * n4),
        -n3 + e[0] * n4 + e[1] * n5,
        -b[0] * n4 - b[1] * n5,
    ];
    (hx, hy)
}

/// Matricea curburilor (κx, κy, 2κxy) = B·u_b în punctul (ξ, η); derivatele funcțiilor
/// pătratice se iau prin diferențe centrale (exacte pentru polinoame de gradul 2).
pub(crate) fn dkt_b(p: [P2; 3], xi: f64, eta: f64) -> [[f64; 9]; 3] {
    let hs = 0.25;
    let (hx_xp, hy_xp) = dkt_h(p, xi + hs, eta);
    let (hx_xm, hy_xm) = dkt_h(p, xi - hs, eta);
    let (hx_ep, hy_ep) = dkt_h(p, xi, eta + hs);
    let (hx_em, hy_em) = dkt_h(p, xi, eta - hs);
    let x21 = p[1][0] - p[0][0];
    let y21 = p[1][1] - p[0][1];
    let x31 = p[2][0] - p[0][0];
    let y31 = p[2][1] - p[0][1];
    let det = x21 * y31 - x31 * y21;
    let mut bm = [[0.0; 9]; 3];
    for k in 0..9 {
        let hx_xi = (hx_xp[k] - hx_xm[k]) / (2.0 * hs);
        let hx_eta = (hx_ep[k] - hx_em[k]) / (2.0 * hs);
        let hy_xi = (hy_xp[k] - hy_xm[k]) / (2.0 * hs);
        let hy_eta = (hy_ep[k] - hy_em[k]) / (2.0 * hs);
        // ∂/∂x = (y31·∂ξ − y21·∂η)/det, ∂/∂y = (−x31·∂ξ + x21·∂η)/det
        let dx = |a: f64, b: f64| (y31 * a - y21 * b) / det;
        let dy = |a: f64, b: f64| (-x31 * a + x21 * b) / det;
        bm[0][k] = dx(hx_xi, hx_eta);
        bm[1][k] = dy(hy_xi, hy_eta);
        bm[2][k] = dy(hx_xi, hx_eta) + dx(hy_xi, hy_eta);
    }
    bm
}

pub(crate) fn plane_d(t: f64) -> [[f64; 3]; 3] {
    let c = E_STEEL * t / (1.0 - NU_STEEL * NU_STEEL);
    [
        [c, c * NU_STEEL, 0.0],
        [c * NU_STEEL, c, 0.0],
        [0.0, 0.0, c * (1.0 - NU_STEEL) / 2.0],
    ]
}

/// Matricea membranei CST (3×6, pe (u1, v1, u2, v2, u3, v3)) și aria (cu semn).
pub(crate) fn cst_b(p: [P2; 3]) -> ([[f64; 6]; 3], f64) {
    let [a, b, c] = p;
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    let by = [b[1] - c[1], c[1] - a[1], a[1] - b[1]];
    let cx = [c[0] - b[0], a[0] - c[0], b[0] - a[0]];
    let mut bm = [[0.0; 6]; 3];
    for k in 0..3 {
        bm[0][2 * k] = by[k] / det;
        bm[1][2 * k + 1] = cx[k] / det;
        bm[2][2 * k] = cx[k] / det;
        bm[2][2 * k + 1] = by[k] / det;
    }
    (bm, det / 2.0)
}

const GAUSS3: [(f64, f64); 3] = [(0.5, 0.0), (0.5, 0.5), (0.0, 0.5)];

/// Matricea de rigiditate locală 18×18, pe nod (u, v, w, θx, θy, θz).
pub(crate) fn shell_k_local(p: [P2; 3], t: f64) -> [[f64; 18]; 18] {
    let mut k = [[0.0; 18]; 18];
    // membrana
    let (bm, area) = cst_b(p);
    let area = area.abs();
    let dm = plane_d(t);
    let mdof = |i: usize| 6 * (i / 2) + i % 2;
    for r in 0..6 {
        for c in 0..6 {
            let mut s = 0.0;
            for a in 0..3 {
                for b in 0..3 {
                    s += bm[a][r] * dm[a][b] * bm[b][c];
                }
            }
            k[mdof(r)][mdof(c)] += s * area;
        }
    }
    // încovoierea
    let db = plane_d(1.0).map(|r| r.map(|x| x * t * t * t / 12.0));
    let bdof = |i: usize| 6 * (i / 3) + 2 + i % 3;
    for &(xi, eta) in &GAUSS3 {
        let b = dkt_b(p, xi, eta);
        let w = area / 3.0;
        for r in 0..9 {
            for c in 0..9 {
                let mut s = 0.0;
                for a in 0..3 {
                    for bb in 0..3 {
                        s += b[a][r] * db[a][bb] * b[bb][c];
                    }
                }
                k[bdof(r)][bdof(c)] += s * w;
            }
        }
    }
    // rotirea în plan: rigiditate fictivă mică
    let kd = 1e-4 * E_STEEL * t * area / 3.0;
    for i in 0..3 {
        k[6 * i + 5][6 * i + 5] += kd;
    }
    k
}

/// Tensiunile pe cele două fețe în centrul triunghiului: (σx, σy, τxy) sus și jos [N/mm²],
/// din deplasările locale (18).
pub(crate) fn shell_stress(p: [P2; 3], t: f64, ul: &[f64; 18]) -> [[f64; 3]; 2] {
    let (bm, _) = cst_b(p);
    let um: Vec<f64> = (0..6).map(|i| ul[6 * (i / 2) + i % 2]).collect();
    let ub: Vec<f64> = (0..9).map(|i| ul[6 * (i / 3) + 2 + i % 3]).collect();
    let eps: Vec<f64> = (0..3)
        .map(|r| (0..6).map(|c| bm[r][c] * um[c]).sum())
        .collect();
    let b = dkt_b(p, 1.0 / 3.0, 1.0 / 3.0);
    let kap: Vec<f64> = (0..3)
        .map(|r| (0..9).map(|c| b[r][c] * ub[c]).sum())
        .collect();
    let d1 = plane_d(1.0);
    let mut out = [[0.0; 3]; 2];
    for (f, z) in [(0usize, t / 2.0), (1, -t / 2.0)] {
        for r in 0..3 {
            // κ = −∇²w: deformația pe fața z este ε − z·κ… (β = −∇w ⇒ ε_z = ε + z·κ)
            let e: Vec<f64> = (0..3).map(|c| eps[c] + z * kap[c]).collect();
            out[f][r] = (0..3).map(|c| d1[r][c] * e[c]).sum();
        }
    }
    out
}

/// Asamblor de triplete pentru o matrice simetrică (doar partea inferioară e păstrată).
#[derive(Default)]
pub(crate) struct Triplets {
    pub t: Vec<(usize, usize, f64)>,
}

impl Triplets {
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        if v != 0.0 && i >= j {
            self.t.push((i, j, v));
        } else if v != 0.0 {
            self.t.push((j, i, v));
        }
    }
    /// Adaugă c·aᵀ·a (o legătură liniară Σ a_k·u_k = 0 prin penalizare, sau un resort).
    pub fn add_penalty(&mut self, a: &[(usize, f64)], c: f64) {
        for &(i, ai) in a {
            for &(j, aj) in a {
                if i >= j {
                    self.add(i, j, c * ai * aj);
                }
            }
        }
    }
}

/// Blocurile condensării statice: primele `nb` grade de libertate se elimină, restul se păstrează.
pub(crate) struct Blocks {
    /// K_BB, nefactorizată
    pub kbb: Skyline,
    /// K_IB: pe fiecare grad păstrat, termenii (grad eliminat, valoare)
    pub kib: Vec<Vec<(usize, f64)>>,
    /// K_II, plină
    pub kii: Vec<Vec<f64>>,
}

impl Triplets {
    /// Împarte matricea în blocurile condensării: `nb` grade eliminate, apoi `m` păstrate.
    pub fn blocks(&self, nb: usize, m: usize) -> Blocks {
        let mut first: Vec<usize> = (0..nb).collect();
        let mut kib: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
        let mut kii = vec![vec![0.0; m]; m];
        for &(i, j, _) in &self.t {
            if i < nb {
                first[i] = first[i].min(j);
            }
        }
        let mut kbb = Skyline::new(first);
        for &(i, j, v) in &self.t {
            if i < nb {
                kbb.add(i, j, v);
            } else if j < nb {
                kib[i - nb].push((j, v));
            } else {
                kii[i - nb][j - nb] += v;
                if i != j {
                    kii[j - nb][i - nb] += v;
                }
            }
        }
        Blocks { kbb, kib, kii }
    }
}

/// Matricea condensată K_II − K_IB·X, simetrizată; `x[a]` = K_BB⁻¹·(coloana `a` din K_BI).
pub(crate) fn condensed(
    kii: Vec<Vec<f64>>,
    kib: &[Vec<(usize, f64)>],
    x: &[Vec<f64>],
) -> Vec<Vec<f64>> {
    let m = kii.len();
    let mut s = kii;
    for a in 0..m {
        for b in 0..m {
            let d: f64 = kib[b].iter().map(|&(j, v)| v * x[a][j]).sum();
            s[b][a] -= d;
        }
    }
    for a in 0..m {
        for b in 0..a {
            let v = 0.5 * (s[a][b] + s[b][a]);
            s[a][b] = v;
            s[b][a] = v;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri() -> [P2; 3] {
        [[3.0, 1.0], [17.0, 4.0], [6.0, 12.0]]
    }

    /// DKT reproduce exact un w pătratic: β = −∇w.
    #[test]
    fn dkt_reproduces_quadratic_w() {
        let p = tri();
        // w, ∂w/∂x, ∂w/∂y pentru x²/2, xy, y²/2
        type Field = fn(P2) -> (f64, f64, f64);
        let fields: [Field; 3] = [
            |q| (q[0] * q[0] / 2.0, q[0], 0.0),
            |q| (q[0] * q[1], q[1], q[0]),
            |q| (q[1] * q[1] / 2.0, 0.0, q[1]),
        ];
        for f in fields {
            let mut u = [0.0; 9];
            for i in 0..3 {
                let (w, wx, wy) = f(p[i]);
                u[3 * i] = w;
                u[3 * i + 1] = wy; // θx = ∂w/∂y
                u[3 * i + 2] = -wx; // θy = −∂w/∂x
            }
            for &(xi, eta) in &[(0.2, 0.3), (0.5, 0.1), (0.1, 0.7)] {
                let (hx, hy) = dkt_h(p, xi, eta);
                let x = p[0][0] + xi * (p[1][0] - p[0][0]) + eta * (p[2][0] - p[0][0]);
                let y = p[0][1] + xi * (p[1][1] - p[0][1]) + eta * (p[2][1] - p[0][1]);
                let (_, wx, wy) = f([x, y]);
                let bx: f64 = (0..9).map(|k| hx[k] * u[k]).sum();
                let by: f64 = (0..9).map(|k| hy[k] * u[k]).sum();
                assert!((bx + wx).abs() < 1e-9, "βx {bx} vs {}", -wx);
                assert!((by + wy).abs() < 1e-9, "βy {by} vs {}", -wy);
            }
        }
    }

    #[test]
    fn shell_rigid_modes_have_no_energy() {
        let p = tri();
        let k = shell_k_local(p, 10.0);
        // translații, rotiri rigide (fără drilling)
        let modes: Vec<[f64; 18]> = vec![
            {
                let mut u = [0.0; 18];
                for i in 0..3 {
                    u[6 * i + 2] = 1.0;
                }
                u
            },
            {
                // rotire în jurul lui x: w = y, θx = 1
                let mut u = [0.0; 18];
                for i in 0..3 {
                    u[6 * i + 2] = p[i][1];
                    u[6 * i + 3] = 1.0;
                }
                u
            },
            {
                // rotire în jurul lui y: w = −x, θy = 1
                let mut u = [0.0; 18];
                for i in 0..3 {
                    u[6 * i + 2] = -p[i][0];
                    u[6 * i + 4] = 1.0;
                }
                u
            },
            {
                // rotire în plan: u = −y, v = x (fără θz: are doar resortul fictiv)
                let mut u = [0.0; 18];
                for i in 0..3 {
                    u[6 * i] = -p[i][1];
                    u[6 * i + 1] = p[i][0];
                }
                u
            },
        ];
        let kmax = (0..18).map(|i| k[i][i]).fold(0.0, f64::max);
        for u in modes {
            for r in 0..18 {
                let f: f64 = (0..18).map(|c| k[r][c] * u[c]).sum();
                assert!(f.abs() < 1e-8 * kmax * 20.0, "forță {f}");
            }
        }
    }

    /// Placă pătrată simplu rezemată, încărcare uniformă: w_max = 0,00406·q·a⁴/D.
    #[test]
    fn simply_supported_square_plate() {
        let a = 1000.0;
        let t = 10.0;
        let q = 0.01; // N/mm²
        let outline = vec![[0.0, 0.0], [a, 0.0], [a, a], [0.0, a]];
        let mesh = crate::fe::mesh_polygon(&outline, a / 16.0);
        let nn = mesh.nodes.len();
        let mut tr = Triplets::default();
        for t3 in &mesh.tris {
            let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
            let k = shell_k_local(p, t);
            for r in 0..18 {
                for c in 0..18 {
                    let (i, j) = (6 * t3[r / 6] + r % 6, 6 * t3[c / 6] + c % 6);
                    if i >= j {
                        tr.add(i, j, k[r][c]);
                    }
                }
            }
        }
        let big = 1e12;
        let mut f = vec![0.0; 6 * nn];
        for (i, nd) in mesh.nodes.iter().enumerate() {
            let edge = nd[0] < 1e-6 || nd[1] < 1e-6 || nd[0] > a - 1e-6 || nd[1] > a - 1e-6;
            if edge {
                tr.add(6 * i + 2, 6 * i + 2, big);
            }
            // membrana și drilling: ținute
            for c in [0, 1, 5] {
                tr.add(6 * i + c, 6 * i + c, big);
            }
        }
        for t3 in &mesh.tris {
            let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
            let (_, ar) = cst_b(p);
            for &n in t3 {
                f[6 * n + 2] += q * ar.abs() / 3.0;
            }
        }
        let mut first: Vec<usize> = (0..6 * nn).collect();
        for &(i, j, _) in &tr.t {
            first[i] = first[i].min(j);
        }
        let mut sk = Skyline::new(first);
        for &(i, j, v) in &tr.t {
            sk.add(i, j, v);
        }
        assert!(sk.factor());
        sk.solve(&mut f);
        let dd = E_STEEL * t * t * t / (12.0 * (1.0 - NU_STEEL * NU_STEEL));
        let w_ref = 0.00406 * q * a.powi(4) / dd;
        let c = mesh
            .nodes
            .iter()
            .position(|n| (n[0] - a / 2.0).abs() < 1e-6 && (n[1] - a / 2.0).abs() < 1e-6)
            .unwrap();
        let w = f[6 * c + 2];
        assert!((w / w_ref - 1.0).abs() < 0.03, "w {w} vs {w_ref}");
        // momentul la centru: Mx = 0,0479·q·a² ⇒ σ = 6M/t²
        let s_ref = 6.0 * 0.0479 * q * a * a / (t * t);
        let mut smax = 0.0f64;
        for t3 in &mesh.tris {
            let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
            let mut ul = [0.0; 18];
            for k in 0..18 {
                ul[k] = f[6 * t3[k / 6] + k % 6];
            }
            let s = shell_stress(p, t, &ul);
            smax = smax.max(s[0][0].abs());
        }
        assert!((smax / s_ref - 1.0).abs() < 0.08, "σ {smax} vs {s_ref}");
    }
}
