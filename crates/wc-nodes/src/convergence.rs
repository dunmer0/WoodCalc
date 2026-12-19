//! Teste de convergență în norma energetică pentru elementele finite ale nodului.
//!
//! Pe o placă pătrată cu soluție exactă cunoscută se calculează eroarea în norma energetică
//! ‖u − u_h‖²_E = ∫ (ε − ε_h)ᵀ D (ε − ε_h) pe rețele tot mai fine (h, h/2, h/4, h/8) și se
//! verifică ordinul de convergență: 1 pentru triunghiul CST (membrana oțelului și a lemnului
//! ortotrop) și pentru încovoierea DKT, 2 pentru săgeata la mijloc.
#![cfg(test)]
#![allow(clippy::needless_range_loop)]

use std::f64::consts::PI;

use crate::fe::{mesh_polygon, PlateMesh, Skyline, E_STEEL, NU_STEEL};
use crate::geometry::P2;
use crate::shell::{cst_b, dkt_b};

const L: f64 = 100.0;
const NONE: usize = usize::MAX;

/// Dunavant, gradul 4: (ξ, η, pondere); ponderile însumează 1 (se înmulțesc cu aria).
const QUAD6: [(f64, f64, f64); 6] = [
    (0.445948490915965, 0.445948490915965, 0.223381589678011),
    (0.108103018168070, 0.445948490915965, 0.223381589678011),
    (0.445948490915965, 0.108103018168070, 0.223381589678011),
    (0.091576213509771, 0.091576213509771, 0.109951743655322),
    (0.816847572980459, 0.091576213509771, 0.109951743655322),
    (0.091576213509771, 0.816847572980459, 0.109951743655322),
];

fn rect() -> Vec<P2> {
    vec![[0.0, 0.0], [L, 0.0], [L, L], [0.0, L]]
}

fn at(p: [P2; 3], xi: f64, eta: f64) -> P2 {
    [
        p[0][0] + xi * (p[1][0] - p[0][0]) + eta * (p[2][0] - p[0][0]),
        p[0][1] + xi * (p[1][1] - p[0][1]) + eta * (p[2][1] - p[0][1]),
    ]
}

fn tri(mesh: &PlateMesh, t: usize) -> [P2; 3] {
    let t3 = mesh.tris[t];
    [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]]
}

fn area(p: [P2; 3]) -> f64 {
    0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]))
        .abs()
}

fn on_edge(p: P2) -> (bool, bool) {
    let e = 1e-6;
    (p[0] < e || p[0] > L - e, p[1] < e || p[1] > L - e)
}

/// Numerotarea gradelor libere și matricea skyline goală pentru `per` grade pe nod.
fn numbering(
    mesh: &PlateMesh,
    per: usize,
    fixed: impl Fn(P2, usize) -> bool,
) -> (Vec<usize>, usize) {
    let mut map = vec![NONE; per * mesh.nodes.len()];
    let mut n = 0;
    for (i, p) in mesh.nodes.iter().enumerate() {
        for c in 0..per {
            if !fixed(*p, c) {
                map[per * i + c] = n;
                n += 1;
            }
        }
    }
    (map, n)
}

fn skyline(mesh: &PlateMesh, per: usize, map: &[usize], n: usize) -> Skyline {
    let mut first: Vec<usize> = (0..n).collect();
    for t3 in &mesh.tris {
        let ds: Vec<usize> = t3
            .iter()
            .flat_map(|&v| (0..per).map(move |c| per * v + c))
            .map(|d| map[d])
            .filter(|&d| d != NONE)
            .collect();
        let lo = ds.iter().copied().min().unwrap_or(0);
        for &d in &ds {
            first[d] = first[d].min(lo);
        }
    }
    Skyline::new(first)
}

/// sin(a·x)·sin(b·y): valoarea, gradientul și hessiana (xx, xy, yy).
fn ss(a: f64, b: f64, p: P2) -> (f64, [f64; 2], [f64; 3]) {
    let (sx, cx) = (a * p[0]).sin_cos();
    let (sy, cy) = (b * p[1]).sin_cos();
    (
        sx * sy,
        [a * cx * sy, b * sx * cy],
        [-a * a * sx * sy, a * b * cx * cy, -b * b * sx * sy],
    )
}

/// Membrana CST cu soluția fabricată u = A·sin(πx/L)·sin(πy/L), v = A·sin(2πx/L)·sin(πy/L),
/// fixată pe contur; forța masică din ecuațiile de echilibru. Întoarce (h, eroarea energetică
/// relativă) pe rețele succesive.
fn membrane_errors(d: [[f64; 3]; 3], hs: &[f64]) -> Vec<(f64, f64)> {
    let amp = 0.1;
    let k = PI / L;
    let field = |p: P2| {
        let (u, gu, hu) = ss(k, k, p);
        let (v, gv, hv) = ss(2.0 * k, k, p);
        (
            [amp * u, amp * v],
            [gu, gv].map(|g| g.map(|x| amp * x)),
            [hu, hv].map(|h| h.map(|x| amp * x)),
        )
    };
    // ε = (u,x ; v,y ; u,y + v,x)
    let strain = |p: P2| {
        let (_, g, _) = field(p);
        [g[0][0], g[1][1], g[0][1] + g[1][0]]
    };
    // b = −div σ
    let body = |p: P2| {
        let (_, _, h) = field(p);
        let (uxx, uxy, uyy) = (h[0][0], h[0][1], h[0][2]);
        let (vxx, vxy, vyy) = (h[1][0], h[1][1], h[1][2]);
        let sx_x = d[0][0] * uxx + d[0][1] * vxy;
        let sy_y = d[1][0] * uxy + d[1][1] * vyy;
        let txy_x = d[2][2] * (uxy + vxx);
        let txy_y = d[2][2] * (uyy + vxy);
        [-(sx_x + txy_y), -(txy_x + sy_y)]
    };
    hs.iter()
        .map(|&h| {
            let mesh = mesh_polygon(&rect(), h);
            let (map, n) = numbering(&mesh, 2, |p, _| {
                let (ex, ey) = on_edge(p);
                ex || ey
            });
            let mut ks = skyline(&mesh, 2, &map, n);
            let mut f = vec![0.0; n];
            for t in 0..mesh.tris.len() {
                let p = tri(&mesh, t);
                let (bm, ar) = cst_b(p);
                let ar = ar.abs();
                let dof = |r: usize| map[2 * mesh.tris[t][r / 2] + r % 2];
                for r in 0..6 {
                    for c in 0..=r {
                        let mut s = 0.0;
                        for a in 0..3 {
                            for b in 0..3 {
                                s += bm[a][r] * d[a][b] * bm[b][c];
                            }
                        }
                        let (i, j) = (dof(r), dof(c));
                        if i != NONE && j != NONE {
                            ks.add(i, j, s * ar);
                        }
                    }
                }
                for &(xi, eta, w) in &QUAD6 {
                    let b = body(at(p, xi, eta));
                    let nn = [1.0 - xi - eta, xi, eta];
                    for r in 0..6 {
                        let i = dof(r);
                        if i != NONE {
                            f[i] += w * ar * nn[r / 2] * b[r % 2];
                        }
                    }
                }
            }
            assert!(ks.factor());
            ks.solve(&mut f);
            let (mut err, mut tot) = (0.0, 0.0);
            for t in 0..mesh.tris.len() {
                let p = tri(&mesh, t);
                let (bm, ar) = cst_b(p);
                let ar = ar.abs();
                let mut ue = [0.0; 6];
                for r in 0..6 {
                    let i = map[2 * mesh.tris[t][r / 2] + r % 2];
                    if i != NONE {
                        ue[r] = f[i];
                    }
                }
                let eh: Vec<f64> = (0..3)
                    .map(|a| (0..6).map(|c| bm[a][c] * ue[c]).sum())
                    .collect();
                for &(xi, eta, w) in &QUAD6 {
                    let e = strain(at(p, xi, eta));
                    let de = [e[0] - eh[0], e[1] - eh[1], e[2] - eh[2]];
                    for a in 0..3 {
                        for b in 0..3 {
                            err += w * ar * de[a] * d[a][b] * de[b];
                            tot += w * ar * e[a] * d[a][b] * e[b];
                        }
                    }
                }
            }
            (h, (err / tot).sqrt())
        })
        .collect()
}

/// Placa simplu rezemată sub q = q₀·sin(πx/L)·sin(πy/L) (soluția Navier exactă), cu DKT.
/// Întoarce (h, eroarea energetică relativă a curburilor, eroarea relativă a săgeții la mijloc).
fn dkt_errors(hs: &[f64]) -> Vec<(f64, f64, f64)> {
    let t: f64 = 10.0;
    let dd = E_STEEL * t.powi(3) / (12.0 * (1.0 - NU_STEEL * NU_STEEL));
    let db = [
        [dd, dd * NU_STEEL, 0.0],
        [dd * NU_STEEL, dd, 0.0],
        [0.0, 0.0, dd * (1.0 - NU_STEEL) / 2.0],
    ];
    let q0 = 0.01; // N/mm²
    let k = PI / L;
    let w0 = q0 / (dd * (2.0 * k * k).powi(2));
    // κ = (βx,x ; βy,y ; βx,y + βy,x), β = −∇w
    let curv = |p: P2| {
        let (_, _, hw) = ss(k, k, p);
        [-w0 * hw[0], -w0 * hw[2], -2.0 * w0 * hw[1]]
    };
    hs.iter()
        .map(|&h| {
            let mesh = mesh_polygon(&rect(), h);
            // simplu rezemat „tare”: w = 0 și rotirea în lungul laturii = 0
            // (latura x = ct are tangenta y: θx = ∂w/∂y = 0; latura y = ct: θy = 0)
            let (map, n) = numbering(&mesh, 3, |p, c| {
                let (ex, ey) = on_edge(p);
                match c {
                    0 => ex || ey,
                    1 => ex,
                    _ => ey,
                }
            });
            let mut ks = skyline(&mesh, 3, &map, n);
            let mut f = vec![0.0; n];
            for e in 0..mesh.tris.len() {
                let p = tri(&mesh, e);
                let ar = area(p);
                let dof = |r: usize| map[3 * mesh.tris[e][r / 3] + r % 3];
                for &(xi, eta) in &[(0.5, 0.0), (0.5, 0.5), (0.0, 0.5)] {
                    let bm = dkt_b(p, xi, eta);
                    for r in 0..9 {
                        for c in 0..=r {
                            let mut s = 0.0;
                            for a in 0..3 {
                                for b in 0..3 {
                                    s += bm[a][r] * db[a][b] * bm[b][c];
                                }
                            }
                            let (i, j) = (dof(r), dof(c));
                            if i != NONE && j != NONE {
                                ks.add(i, j, s * ar / 3.0);
                            }
                        }
                    }
                }
                // încărcarea pe w cu funcțiile liniare
                for &(xi, eta, w) in &QUAD6 {
                    let (s, _, _) = ss(k, k, at(p, xi, eta));
                    let nn = [1.0 - xi - eta, xi, eta];
                    for v in 0..3 {
                        let i = dof(3 * v);
                        if i != NONE {
                            f[i] += w * ar * nn[v] * q0 * s;
                        }
                    }
                }
            }
            assert!(ks.factor());
            ks.solve(&mut f);
            let (mut err, mut tot) = (0.0, 0.0);
            for e in 0..mesh.tris.len() {
                let p = tri(&mesh, e);
                let ar = area(p);
                let mut ue = [0.0; 9];
                for r in 0..9 {
                    let i = map[3 * mesh.tris[e][r / 3] + r % 3];
                    if i != NONE {
                        ue[r] = f[i];
                    }
                }
                for &(xi, eta, w) in &QUAD6 {
                    let bm = dkt_b(p, xi, eta);
                    let kh: Vec<f64> = (0..3)
                        .map(|a| (0..9).map(|c| bm[a][c] * ue[c]).sum())
                        .collect();
                    let ke = curv(at(p, xi, eta));
                    let dk = [ke[0] - kh[0], ke[1] - kh[1], ke[2] - kh[2]];
                    for a in 0..3 {
                        for b in 0..3 {
                            err += w * ar * dk[a] * db[a][b] * dk[b];
                            tot += w * ar * ke[a] * db[a][b] * ke[b];
                        }
                    }
                }
            }
            let mid = mesh
                .nodes
                .iter()
                .position(|p| (p[0] - L / 2.0).abs() < 1e-6 && (p[1] - L / 2.0).abs() < 1e-6)
                .expect("nod la mijloc");
            let wc = f[map[3 * mid]];
            (h, (err / tot).sqrt(), (wc - w0).abs() / w0)
        })
        .collect()
}

fn rates(e: &[f64], h: &[f64]) -> Vec<f64> {
    e.windows(2)
        .zip(h.windows(2))
        .map(|(e, h)| (e[0] / e[1]).ln() / (h[0] / h[1]).ln())
        .collect()
}

const HS: [f64; 4] = [25.0, 12.5, 6.25, 3.125];

#[test]
fn cst_steel_energy_norm_rate_one() {
    let c = E_STEEL / (1.0 - NU_STEEL * NU_STEEL);
    let d = [
        [c, c * NU_STEEL, 0.0],
        [c * NU_STEEL, c, 0.0],
        [0.0, 0.0, c * (1.0 - NU_STEEL) / 2.0],
    ];
    let r = membrane_errors(d, &HS);
    let e: Vec<f64> = r.iter().map(|x| x.1).collect();
    let p = rates(&e, &HS);
    eprintln!("CST oțel: erori {e:?}, ordine {p:?}");
    assert!(e.windows(2).all(|w| w[1] < w[0]));
    let last = *p.last().unwrap();
    assert!((0.9..1.2).contains(&last), "{p:?}");
    assert!(e[3] < 0.1, "{e:?}");
}

#[test]
fn cst_orthotropic_timber_energy_norm_rate_one() {
    // lemn C24 în planul fibrei: E0 11 000, E90 = E0/30, G 690, ν12 0,35 (ca în timberfe)
    let (e0, g) = (11_000.0, 690.0);
    let e90 = e0 / 30.0;
    let (n12, n21) = (0.35, 0.35 / 30.0);
    let c = 1.0 / (1.0 - n12 * n21);
    let d = [
        [e0 * c, n21 * e0 * c, 0.0],
        [n12 * e90 * c, e90 * c, 0.0],
        [0.0, 0.0, g],
    ];
    let r = membrane_errors(d, &HS);
    let e: Vec<f64> = r.iter().map(|x| x.1).collect();
    let p = rates(&e, &HS);
    eprintln!("CST lemn: erori {e:?}, ordine {p:?}");
    assert!(e.windows(2).all(|w| w[1] < w[0]));
    let last = *p.last().unwrap();
    assert!((0.9..1.2).contains(&last), "{p:?}");
}

#[test]
fn dkt_plate_energy_norm_rate_one_and_deflection_rate_two() {
    let r = dkt_errors(&HS);
    let e: Vec<f64> = r.iter().map(|x| x.1).collect();
    let w: Vec<f64> = r.iter().map(|x| x.2).collect();
    let pe = rates(&e, &HS);
    let pw = rates(&w, &HS);
    eprintln!("DKT: erori energie {e:?} ordine {pe:?}; săgeată {w:?} ordine {pw:?}");
    assert!(e.windows(2).all(|x| x[1] < x[0]));
    assert!((0.9..1.3).contains(pe.last().unwrap()), "{pe:?}");
    assert!(*pw.last().unwrap() > 1.7, "{pw:?}");
    assert!(w[3] < 0.01, "{w:?}");
}
