//! Echilibrul nodului: corpuri legate prin arce (tijele), un corp fix, forțe pe corpuri.
//! Elastic sau elasto-plastic: întâi metoda Newton (matricea tangentă a tijelor plafonate,
//! cu căutare liniară), iar dacă nu converge, metoda secantei (tijele ajunse la capacitate
//! rămân cu forța plafonată, iar restul preiau diferența).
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

/// Starea unei tije pentru deplasările `q`: lunecarea, forța pe corpul `a`, matricea tangentă
/// T = −∂f/∂δ (2×2) și dacă e plafonată.
struct SpringState {
    d: P2,
    f: P2,
    t: [[f64; 2]; 2],
    plastic: bool,
}

fn slip_of(m: &[Terms; 2], q: &[f64]) -> P2 {
    let mut d = [0.0; 2];
    for c in 0..2 {
        d[c] = m[0][c].iter().map(|&(i, v)| v * q[i]).sum::<f64>()
            - m[1][c].iter().map(|&(i, v)| v * q[i]).sum::<f64>();
    }
    d
}

fn spring_state(s: &Spring, m: &[Terms; 2], q: &[f64], plastic: bool) -> SpringState {
    let d = slip_of(m, q);
    let dn = norm(d);
    if let (Some(cap), true) = (&s.cap, plastic && dn > 0.0) {
        let nv = [d[0] / dn, d[1] / dn];
        let r = cap([-nv[0], -nv[1]]);
        if s.k * dn > r {
            // f = −r·n ; ∂f/∂δ = −(r/|δ|)(I − n nᵀ) (variația plafonului cu direcția neglijată);
            // un mic termen axial ține matricea nesingulară
            let a = r / dn;
            let eps = 1e-4 * s.k;
            let mut t = [[0.0; 2]; 2];
            for i in 0..2 {
                for j in 0..2 {
                    let id = if i == j { 1.0 } else { 0.0 };
                    t[i][j] = a * (id - nv[i] * nv[j]) + eps * nv[i] * nv[j];
                }
            }
            return SpringState {
                d,
                f: [-r * nv[0], -r * nv[1]],
                t,
                plastic: true,
            };
        }
    }
    SpringState {
        d,
        f: [-s.k * d[0], -s.k * d[1]],
        t: [[s.k, 0.0], [0.0, s.k]],
        plastic: false,
    }
}

/// Metoda Newton–Raphson pentru tijele elasto-plastice: R(q) = F − K_corp·q + Σ Mᵀ f(δ) = 0,
/// cu matricea tangentă K_corp + Σ Mᵀ T M și căutare liniară (înjumătățirea pasului).
/// Întoarce deplasările și numărul de iterații, sau `None` dacă nu converge (colaps plastic,
/// mecanism) — atunci se folosește metoda secantei.
fn newton_solve(
    bodies: &[&dyn Body],
    base: &[Option<usize>],
    springs: &[Spring],
    maps: &[[Terms; 2]],
    rhs: &[f64],
    n: usize,
) -> Option<(Vec<f64>, usize)> {
    const MAX_IT: usize = 50;
    let mut kb = vec![vec![0.0; n]; n];
    for (bi, b) in bodies.iter().enumerate() {
        if let Some(b0) = base[bi] {
            for (i, j, v) in b.stiffness() {
                kb[b0 + i][b0 + j] += v;
            }
        }
    }
    let terms_of = |m: &[Terms; 2], c: usize| -> Vec<(usize, f64)> {
        let mut t = m[0][c].clone();
        t.extend(m[1][c].iter().map(|&(i, v)| (i, -v)));
        t
    };
    let residual = |q: &[f64]| -> (Vec<f64>, Vec<SpringState>) {
        let mut r = rhs.to_vec();
        for i in 0..n {
            let s: f64 = (0..n).map(|j| kb[i][j] * q[j]).sum();
            r[i] -= s;
        }
        let states: Vec<SpringState> = springs
            .iter()
            .zip(maps)
            .map(|(s, m)| spring_state(s, m, q, true))
            .collect();
        for (m, st) in maps.iter().zip(&states) {
            for c in 0..2 {
                for &(i, v) in &terms_of(m, c) {
                    r[i] += v * st.f[c];
                }
            }
        }
        (r, states)
    };
    let nrm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let f_ref = nrm(rhs).max(1e-9);
    // pornirea: soluția elastică
    let mut k0 = kb.clone();
    for (s, m) in springs.iter().zip(maps) {
        for c in 0..2 {
            let t = terms_of(m, c);
            for &(i, vi) in &t {
                for &(j, vj) in &t {
                    k0[i][j] += s.k * vi * vj;
                }
            }
        }
    }
    let mut q = solve_dense(k0, rhs.to_vec())?;
    let (mut r, mut states) = residual(&q);
    let mut rn = nrm(&r);
    for it in 1..=MAX_IT {
        if rn <= 1e-10 * f_ref {
            return Some((q, it));
        }
        let mut kt = kb.clone();
        for (m, st) in maps.iter().zip(&states) {
            let tx = terms_of(m, 0);
            let ty = terms_of(m, 1);
            let tt = [&tx, &ty];
            for a in 0..2 {
                for b in 0..2 {
                    let tab = st.t[a][b];
                    if tab == 0.0 {
                        continue;
                    }
                    for &(i, vi) in tt[a] {
                        for &(j, vj) in tt[b] {
                            kt[i][j] += tab * vi * vj;
                        }
                    }
                }
            }
        }
        let dq = solve_dense(kt, r.clone())?;
        // căutarea liniară: pasul se înjumătățește până scade dezechilibrul
        let mut alpha = 1.0;
        let mut accepted = false;
        for _ in 0..12 {
            let qt: Vec<f64> = q.iter().zip(&dq).map(|(a, b)| a + alpha * b).collect();
            let (rt, st) = residual(&qt);
            let rtn = nrm(&rt);
            if rtn < rn {
                q = qt;
                r = rt;
                states = st;
                rn = rtn;
                accepted = true;
                break;
            }
            alpha *= 0.5;
        }
        if !accepted {
            return None;
        }
    }
    (rn <= 1e-10 * f_ref).then_some((q, MAX_IT))
}

/// Rezolvă nodul. `fixed` = indicele corpului fix. `max_iter` > 1 activează plasticizarea.
pub fn solve(
    bodies: &[&dyn Body],
    fixed: usize,
    springs: &[Spring],
    loads: &[Load],
    max_iter: usize,
) -> Solution {
    solve_with(bodies, fixed, springs, loads, max_iter, true)
}

/// Ca [`solve`]; `use_newton = false` folosește doar metoda secantei.
pub fn solve_with(
    bodies: &[&dyn Body],
    fixed: usize,
    springs: &[Spring],
    loads: &[Load],
    max_iter: usize,
    use_newton: bool,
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

    let newton = if use_newton && max_iter > 1 && springs.iter().any(|s| s.cap.is_some()) {
        newton_solve(bodies, &base, springs, &maps, &rhs, n)
    } else {
        None
    };

    let mut k_sec: Vec<f64> = springs.iter().map(|s| s.k).collect();
    let mut sol = Solution {
        slip: vec![[0.0; 2]; springs.len()],
        force: vec![[0.0; 2]; springs.len()],
        plastic: vec![false; springs.len()],
        ..Default::default()
    };
    let iters = max_iter.max(1);
    let mut q = vec![0.0; n];
    if let Some((qn, it)) = newton {
        q = qn;
        for (si, s) in springs.iter().enumerate() {
            let st = spring_state(s, &maps[si], &q, true);
            sol.slip[si] = st.d;
            sol.force[si] = st.f;
            sol.plastic[si] = st.plastic;
        }
        sol.iterations = it;
        sol.converged = true;
    }
    for it in 0..iters {
        if sol.converged {
            break;
        }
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
    fn newton_matches_secant_in_fewer_iterations() {
        // grup de 6 tije sub forță excentrică: mai multe ajung la plafon
        let cap = |_: P2| 1500.0;
        let pts = [
            [0.0, 0.0],
            [60.0, 0.0],
            [120.0, 0.0],
            [0.0, 80.0],
            [60.0, 80.0],
            [120.0, 80.0],
        ];
        let springs: Vec<Spring> = pts
            .iter()
            .map(|&p| Spring {
                a: 1,
                b: 0,
                p,
                k: 2000.0,
                cap: Some(Box::new(cap)),
            })
            .collect();
        let loads = [Load {
            body: 1,
            f: [3000.0, 7000.0],
            m: 2.0e5,
        }];
        let nw = solve_with(&rigid(2), 0, &springs, &loads, 200, true);
        let sc = solve_with(&rigid(2), 0, &springs, &loads, 200, false);
        assert!(nw.converged && sc.converged, "{nw:?} {sc:?}");
        assert!(nw.plastic.iter().any(|&p| p), "{nw:?}");
        assert!(nw.residual < 1e-8, "{}", nw.residual);
        assert!(
            nw.iterations < sc.iterations,
            "{} vs {}",
            nw.iterations,
            sc.iterations
        );
        for (a, b) in nw.force.iter().zip(&sc.force) {
            assert!(
                norm([a[0] - b[0], a[1] - b[1]]) < 0.01 * 1500.0,
                "{a:?} {b:?}"
            );
        }
    }

    #[test]
    fn plastic_collapse_falls_back_to_secant() {
        // încărcarea depășește suma plafoanelor → Newton nu converge, secanta raportează
        // dezechilibrul
        let cap = |_: P2| 1000.0;
        let springs: Vec<Spring> = [[0.0, 0.0], [50.0, 0.0]]
            .iter()
            .map(|&p| Spring {
                a: 1,
                b: 0,
                p,
                k: 1000.0,
                cap: Some(Box::new(cap)),
            })
            .collect();
        let loads = [Load {
            body: 1,
            f: [0.0, 5000.0],
            m: 0.0,
        }];
        let s = solve(&rigid(2), 0, &springs, &loads, 200);
        assert!(s.residual > 0.01 || s.mechanism, "{s:?}");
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
