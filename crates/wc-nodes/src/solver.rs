//! Echilibrul nodului: corpuri legate prin arce (tijele), un corp fix, forțe pe corpuri.
//! Elastic sau elasto-plastic (metoda secantei: tijele ajunse la capacitate rămân cu forța
//! plafonată, iar restul preiau diferența).
#![allow(clippy::needless_range_loop)]

use crate::body::{Body, PointMap};
use crate::geometry::{norm, P2};

/// O tijă-arc între corpurile `a` și `b`, în punctul `p`.
pub struct Spring {
    pub a: usize,
    pub b: usize,
    pub p: P2,
    /// Rigiditatea [N/mm]
    pub k: f64,
    /// Plafonul forței pentru direcția dată (versor al forței pe corpul `a`) [N]; `None` = elastic
    pub cap: Option<Box<dyn Fn(P2) -> f64>>,
}

/// O încărcare pe un corp: forță [N] și moment în origine [Nmm].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Load {
    pub body: usize,
    pub f: P2,
    pub m: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Solution {
    /// Gradele de libertate pe corpuri (cel fix are zero)
    pub q: Vec<Vec<f64>>,
    /// Pe tije: lunecarea relativă δ = u_a − u_b [mm] și forța pe corpul `a` [N]
    pub slip: Vec<P2>,
    pub force: Vec<P2>,
    /// Tija a ajuns la plafon
    pub plastic: Vec<bool>,
    pub iterations: usize,
    pub converged: bool,
    /// Sistemul e mecanism (corp prins insuficient)
    pub mechanism: bool,
    /// Dezechilibrul rămas, raportat la încărcare (> 1%: tijele plafonate nu pot echilibra
    /// încărcarea = colaps plastic)
    pub residual: f64,
}

/// Rezolvarea prin eliminare Gauss cu pivotare parțială; `None` dacă matricea e singulară.
pub fn solve_dense(mut k: Vec<Vec<f64>>, mut f: Vec<f64>) -> Option<Vec<f64>> {
    let n = f.len();
    let scale = (0..n).map(|i| k[i][i].abs()).fold(0.0, f64::max).max(1e-30);
    for c in 0..n {
        let piv = (c..n).max_by(|&i, &j| k[i][c].abs().total_cmp(&k[j][c].abs()))?;
        if k[piv][c].abs() < 1e-12 * scale {
            return None;
        }
        k.swap(c, piv);
        f.swap(c, piv);
        for r in c + 1..n {
            let m = k[r][c] / k[c][c];
            if m != 0.0 {
                for j in c..n {
                    k[r][j] -= m * k[c][j];
                }
                f[r] -= m * f[c];
            }
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|j| k[r][j] * x[j]).sum();
        x[r] = (f[r] - s) / k[r][r];
    }
    Some(x)
}

/// Deplasarea (x, y) a unui punct ca termeni (grad global, coeficient).
type Terms = [Vec<(usize, f64)>; 2];

fn mapped(pm: &PointMap, base: usize) -> Terms {
    [
        pm.x.iter().map(|&(i, c)| (base + i, c)).collect(),
        pm.y.iter().map(|&(i, c)| (base + i, c)).collect(),
    ]
}

/// Rezolvă nodul. `fixed` = indicele corpului fix. `max_iter` > 1 activează plasticizarea.
pub fn solve(
    bodies: &[&dyn Body],
    fixed: usize,
    springs: &[Spring],
    loads: &[Load],
    max_iter: usize,
) -> Solution {
    // numerotarea gradelor de libertate
    let mut base = vec![None; bodies.len()];
    let mut n = 0;
    for (i, b) in bodies.iter().enumerate() {
        if i != fixed {
            base[i] = Some(n);
            n += b.dofs();
        }
    }
    // pentru fiecare tijă: maparea deplasării în gradele globale pentru capetele a și b
    let maps: Vec<[Terms; 2]> = springs
        .iter()
        .map(|s| {
            let m = |body: usize| match base[body] {
                Some(b0) => mapped(&bodies[body].point_map(s.p), b0),
                None => [vec![], vec![]],
            };
            [m(s.a), m(s.b)]
        })
        .collect();
    let mut rhs = vec![0.0; n];
    for l in loads {
        if let (Some(b0), Some(d)) = (base[l.body], bodies[l.body].load_dofs()) {
            rhs[b0 + d[0]] += l.f[0];
            rhs[b0 + d[1]] += l.f[1];
            rhs[b0 + d[2]] += l.m;
        }
    }
    let k_ref = springs.iter().map(|s| s.k).fold(0.0, f64::max).max(1.0);

    let mut k_sec: Vec<f64> = springs.iter().map(|s| s.k).collect();
    let mut sol = Solution {
        slip: vec![[0.0; 2]; springs.len()],
        force: vec![[0.0; 2]; springs.len()],
        plastic: vec![false; springs.len()],
        ..Default::default()
    };
    let iters = max_iter.max(1);
    let mut q = vec![0.0; n];
    for it in 0..iters {
        let mut k = vec![vec![0.0; n]; n];
        for (bi, b) in bodies.iter().enumerate() {
            if let Some(b0) = base[bi] {
                for (i, j, v) in b.stiffness() {
                    k[b0 + i][b0 + j] += v;
                }
            }
        }
        for (si, m) in maps.iter().enumerate() {
            // δ_c = Σ_a − Σ_b ; energia ½·k·δ²
            for c in 0..2 {
                let mut terms: Vec<(usize, f64)> = m[0][c].clone();
                terms.extend(m[1][c].iter().map(|&(i, v)| (i, -v)));
                for &(i, vi) in &terms {
                    for &(j, vj) in &terms {
                        k[i][j] += k_sec[si] * vi * vj;
                    }
                }
            }
        }
        match solve_dense(k, rhs.clone()) {
            Some(x) => q = x,
            None => {
                sol.mechanism = true;
                break;
            }
        }
        // lunecările și noile rigidități secante
        let mut changed = false;
        for (si, s) in springs.iter().enumerate() {
            let m = &maps[si];
            let mut d = [0.0; 2];
            for c in 0..2 {
                d[c] = m[0][c].iter().map(|&(i, v)| v * q[i]).sum::<f64>()
                    - m[1][c].iter().map(|&(i, v)| v * q[i]).sum::<f64>();
            }
            sol.slip[si] = d;
            let dn = norm(d);
            let mut ks = s.k;
            let mut pl = false;
            if let (Some(cap), true) = (&s.cap, iters > 1 && dn > 0.0) {
                let fdir = [-d[0] / dn, -d[1] / dn];
                let r = cap(fdir);
                if s.k * dn > r {
                    ks = (r / dn).max(s.k * 1e-6);
                    pl = true;
                }
            }
            // relaxare după primele iterații (metoda secantei poate oscila între tije)
            let omega = if it < 10 { 1.0 } else { 0.5 };
            let ks = if pl {
                k_sec[si] + omega * (ks - k_sec[si])
            } else {
                ks
            };
            if (ks - k_sec[si]).abs() > 1e-4 * s.k {
                changed = true;
            }
            k_sec[si] = ks;
            sol.plastic[si] = pl;
            sol.force[si] = [-ks * d[0], -ks * d[1]];
        }
        sol.iterations = it + 1;
        if !changed {
            sol.converged = true;
            break;
        }
    }
    // echilibrul cu forțele reale din tije (la tijele plafonate forța e plafonul)
    if !sol.mechanism {
        let mut r = rhs.clone();
        for (si, m) in maps.iter().enumerate() {
            let f = sol.force[si];
            for c in 0..2 {
                // forța pe corpul a este f, pe corpul b este −f; lucrul virtual pe δq
                for &(i, v) in &m[0][c] {
                    r[i] += v * f[c];
                }
                for &(i, v) in &m[1][c] {
                    r[i] -= v * f[c];
                }
            }
        }
        // forțele interioare ale corpurilor deformabile (placa în elemente finite)
        for (bi, b) in bodies.iter().enumerate() {
            if let Some(b0) = base[bi] {
                for (i, j, v) in b.stiffness() {
                    r[b0 + i] -= v * q[b0 + j];
                }
            }
        }
        // rotațiile corpurilor rigide se scalează cu o lungime de referință (momente → forțe)
        let l_ref = springs.iter().map(|s| norm(s.p)).fold(1.0, f64::max);
        let mut scale = vec![1.0; n];
        for (bi, b) in bodies.iter().enumerate() {
            if let (Some(b0), Some(d)) = (base[bi], b.load_dofs()) {
                scale[b0 + d[2]] = 1.0 / l_ref;
            }
        }
        let nrm = |v: &[f64]| {
            v.iter()
                .zip(&scale)
                .map(|(x, s)| (x * s).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        sol.residual = nrm(&r) / nrm(&rhs).max(1e-9);
    }
    // deplasări uriașe = mecanism (elastic) sau colaps plastic
    let max_slip = sol.slip.iter().map(|d| norm(*d)).fold(0.0, f64::max);
    if !sol.mechanism && max_slip * k_ref > 1e12 {
        sol.mechanism = true;
    }
    sol.q = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| match base[i] {
            Some(b0) => q[b0..b0 + b.dofs()].to_vec(),
            None => vec![0.0; b.dofs()],
        })
        .collect();
    sol
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::RigidBody;

    fn rigid(n: usize) -> Vec<&'static dyn Body> {
        (0..n).map(|_| &RigidBody as &dyn Body).collect()
    }

    #[test]
    fn two_springs_share_by_stiffness() {
        // corpul 1 prins de corpul fix 0 prin două tije cu rigidități 1:3, forța în centrul
        // de rigiditate → 25% / 75%
        let springs = vec![
            Spring {
                a: 1,
                b: 0,
                p: [-30.0, 0.0],
                k: 1000.0,
                cap: None,
            },
            Spring {
                a: 1,
                b: 0,
                p: [10.0, 0.0],
                k: 3000.0,
                cap: None,
            },
        ];
        let loads = [Load {
            body: 1,
            f: [0.0, 4000.0],
            m: 0.0,
        }];
        let s = solve(&rigid(2), 0, &springs, &loads, 1);
        assert!(!s.mechanism);
        // forța pe corpul 1 de la tije echilibrează încărcarea
        let fy: f64 = s.force.iter().map(|f| f[1]).sum();
        assert!((fy + 4000.0).abs() < 1e-6);
        assert!((s.force[0][1] + 1000.0).abs() < 1e-6);
        assert!((s.force[1][1] + 3000.0).abs() < 1e-6);
    }

    #[test]
    fn plastic_redistribution() {
        // două tije egale, forța excentrică: elastic 75/25; plafonul 2,5 kN pe tijă → 2,5 / 1,5
        // (momentul nu mai e echilibrat de cele două arce → corpul se rotește doar cât trebuie)
        let cap = |_: P2| 2500.0;
        let springs = vec![
            Spring {
                a: 1,
                b: 0,
                p: [0.0, 0.0],
                k: 1000.0,
                cap: Some(Box::new(cap)),
            },
            Spring {
                a: 1,
                b: 0,
                p: [100.0, 0.0],
                k: 1000.0,
                cap: Some(Box::new(cap)),
            },
            // a treia tijă departe, pe direcția x: ține rotația
            Spring {
                a: 1,
                b: 0,
                p: [50.0, 200.0],
                k: 1000.0,
                cap: None,
            },
        ];
        let loads = [Load {
            body: 1,
            f: [0.0, 4000.0],
            m: 0.0,
        }];
        let el = solve(&rigid(2), 0, &springs, &loads, 1);
        let pl = solve(&rigid(2), 0, &springs, &loads, 200);
        assert!(pl.converged, "{pl:?}");
        let fmax = |s: &Solution| s.force.iter().map(|f| norm(*f)).fold(0.0, f64::max);
        assert!(fmax(&pl) <= 2500.0 + 1.0);
        assert!(fmax(&el) <= 4000.0);
        assert!(pl.residual < 1e-6, "{}", pl.residual);
        assert!(el.residual < 1e-9);
        let fy: f64 = pl.force.iter().map(|f| f[1]).sum();
        assert!((fy + 4000.0).abs() < 1.0);
    }

    #[test]
    fn single_spring_with_moment_is_mechanism() {
        let springs = vec![Spring {
            a: 1,
            b: 0,
            p: [0.0, 0.0],
            k: 1000.0,
            cap: None,
        }];
        let loads = [Load {
            body: 1,
            f: [0.0, 0.0],
            m: 1e5,
        }];
        let s = solve(&rigid(2), 0, &springs, &loads, 1);
        assert!(s.mechanism);
    }
}
