//! Cadre spațiale din bare (element finit de bară Timoshenko, 6 grade de libertate pe nod).
//!
//! Unități la graniță (JSON): coordonate și distanțe în m; E, G în N/mm²; A în mm²; I în mm⁴;
//! forțe în kN, momente în kNm, încărcări liniare în kN/m; deplasări în mm, rotiri în rad.
//!
//! Axe locale ale unei bare: x de la nodul i la nodul j; z local = proiecția verticalei globale
//! (Z) pe planul perpendicular pe bară, adică „în sus” (pe direcția lui h a secțiunii); y = z × x.
//! La barele verticale z local = X global. `roll_deg` rotește y, z în jurul lui x.
//!
//! Eforturi în secțiune (pe fața pozitivă): N > 0 întindere; My > 0 întinde fibra de la −z
//! (de jos), Mz > 0 întinde fibra de la −y; Vy, Vz pe direcțiile y, z locale; T = torsiune.
//!
//! Fiecare bară se împarte în `segments` elemente finite (plus noduri la forțele concentrate);
//! articulațiile de la capete eliberează My și Mz (torsiunea se transmite, ca bara să nu se poată
//! roti liber în jurul axei ei). Rotirile nodurilor pe care nu le leagă nicio bară (toate articulate)
//! primesc un resort decuplat; orice alt pivot nul înseamnă mecanism.

// cod de matrice: indicii expliciți sunt mai clari decât iteratorii
#![allow(clippy::needless_range_loop)]

pub mod element;
pub mod second_order;
pub mod skyline;

use serde::{Deserialize, Serialize};
use wc_common::geom::{cross3, dot3, norm3, scale3, sub3, unit3, V3};

use element::{Props, M12, V12};
use skyline::{PivotAction, Skyline};

/// Axele locale ale barei (rândurile: x, y, z locale în coordonate globale).
pub fn bar_axes(model: &Model, b: usize) -> Option<[[f64; 3]; 3]> {
    let bar = &model.bars[b];
    model.nodes.get(bar.i)?;
    model.nodes.get(bar.j)?;
    let (pi, pj) = bar_ends(model, b);
    Some(axes(pi, pj, bar.roll_deg))
}

/// Capetele axei barei (nodurile + excentricitățile)
pub fn bar_ends(model: &Model, b: usize) -> (V3, V3) {
    let bar = &model.bars[b];
    let add = |p: V3, e: Option<V3>| e.map_or(p, |e| [p[0] + e[0], p[1] + e[1], p[2] + e[2]]);
    (
        add(model.nodes[bar.i].v(), bar.ecc_i),
        add(model.nodes[bar.j].v(), bar.ecc_j),
    )
}

/// Brațul rigid nod → capăt: u_capăt = u_nod + θ_nod × e, θ_capăt = θ_nod.
/// Matricea 12×12 care duce deplasările nodurilor în deplasările capetelor segmentului.
fn arm_matrix(ea: Option<V3>, eb: Option<V3>) -> Option<M12> {
    if ea.is_none() && eb.is_none() {
        return None;
    }
    let mut t = [[0.0; 12]; 12];
    for (k, row) in t.iter_mut().enumerate() {
        row[k] = 1.0;
    }
    for (off, e) in [(0, ea), (6, eb)] {
        let Some(e) = e else { continue };
        // θ × e = A·θ
        let a = [[0.0, e[2], -e[1]], [-e[2], 0.0, e[0]], [e[1], -e[0], 0.0]];
        for r in 0..3 {
            for c in 0..3 {
                t[off + r][off + 3 + c] = a[r][c];
            }
        }
    }
    Some(t)
}
fn mat_t_k_t(t: &M12, k: &M12) -> M12 {
    let mut kt = [[0.0; 12]; 12];
    for r in 0..12 {
        for c in 0..12 {
            kt[r][c] = (0..12).map(|q| k[r][q] * t[q][c]).sum();
        }
    }
    let mut o = [[0.0; 12]; 12];
    for r in 0..12 {
        for c in 0..12 {
            o[r][c] = (0..12).map(|q| t[q][r] * kt[q][c]).sum();
        }
    }
    o
}
fn mul_t(t: &M12, v: &V12) -> V12 {
    std::array::from_fn(|r| (0..12).map(|q| t[r][q] * v[q]).sum())
}
fn mul_tt(t: &M12, v: &V12) -> V12 {
    std::array::from_fn(|r| (0..12).map(|q| t[q][r] * v[q]).sum())
}

pub fn axes(pi: V3, pj: V3, roll_deg: f64) -> [[f64; 3]; 3] {
    let ex = unit3(sub3(pj, pi), [1.0, 0.0, 0.0]);
    let up = [0.0, 0.0, 1.0];
    let ez0 = if dot3(ex, up).abs() > 0.999 {
        // bară verticală: z local = X global (proiectat)
        let r = [1.0, 0.0, 0.0];
        unit3(sub3(r, scale3(ex, dot3(r, ex))), [0.0, 1.0, 0.0])
    } else {
        unit3(sub3(up, scale3(ex, dot3(up, ex))), [0.0, 0.0, 1.0])
    };
    let ey0 = cross3(ez0, ex);
    let (s, c) = roll_deg.to_radians().sin_cos();
    let ey = [
        c * ey0[0] + s * ez0[0],
        c * ey0[1] + s * ez0[1],
        c * ey0[2] + s * ez0[2],
    ];
    let ez = [
        -s * ey0[0] + c * ez0[0],
        -s * ey0[1] + c * ez0[1],
        -s * ey0[2] + c * ez0[2],
    ];
    [ex, ey, ez]
}

pub fn bar_length(model: &Model, b: usize) -> f64 {
    let (pi, pj) = bar_ends(model, b);
    norm3(sub3(pj, pi))
}

fn props(b: &Bar) -> Props {
    Props {
        e: b.e * 1e3,
        g: b.g * 1e3,
        a: b.area * 1e-6,
        iy: b.iy * 1e-12,
        iz: b.iz * 1e-12,
        it: b.it * 1e-12,
        kappa: b.kappa,
        shear_y: b.shear_y,
    }
}

/// Vectorul local al unei încărcări unitare pe direcția `d` (cu factorul de proiecție).
fn load_vector(r: &[[f64; 3]; 3], d: Dir, projected: bool) -> [f64; 3] {
    let g = match d {
        Dir::X => [1.0, 0.0, 0.0],
        Dir::Y => [0.0, 1.0, 0.0],
        Dir::Z => [0.0, 0.0, 1.0],
        Dir::LocalX => return [1.0, 0.0, 0.0],
        Dir::LocalY => return [0.0, 1.0, 0.0],
        Dir::LocalZ => return [0.0, 0.0, 1.0],
    };
    let k = if projected {
        (1.0 - dot3(r[0], g).powi(2)).max(0.0).sqrt()
    } else {
        1.0
    };
    [dot3(r[0], g) * k, dot3(r[1], g) * k, dot3(r[2], g) * k]
}

/// Rezolvă modelul pentru toate cazurile de încărcare (o singură factorizare), liniar: barele
/// doar întinse lucrează și la compresiune.
pub fn solve(model: &Model, cases: &[LoadCase]) -> Result<Vec<CaseResult>, FrameError> {
    solve_inner(model, cases, cases, &[], &[])
}

/// Rezultatul unui caz cu bare doar întinse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NonlinearResult {
    pub result: CaseResult,
    /// Barele doar întinse ieșite din lucru (ar fi comprimate)
    pub slack: Vec<usize>,
    /// Reazemele (indici în `Model::supports`) care se ridică: nu mai transmit forța verticală
    pub lifted: Vec<usize>,
    pub iterations: usize,
    pub converged: bool,
}

/// Fiecare caz separat, cu barele care lucrează într-un singur sens (doar întinse / doar
/// comprimate) scoase din lucru când ar fi solicitate invers (iterații pe setul activ). Cu
/// `lift`, și reazemele care doar apasă se desprind când ar trage. Discretizarea e aceeași pentru
/// toate cazurile din `mesh_cases` (stațiile barelor se pot combina între cazuri).
pub fn solve_unilateral(
    model: &Model,
    cases: &[LoadCase],
    mesh_cases: &[LoadCase],
    lift: bool,
) -> Result<Vec<NonlinearResult>, FrameError> {
    let nb = model.bars.len();
    let ns = model.supports.len();
    let axes: Vec<[[f64; 3]; 3]> = (0..nb)
        .map(|b| bar_axes(model, b).unwrap_or([[1.0, 0.0, 0.0]; 3]))
        .collect();
    // legăturile unilaterale: barele 0…nb, apoi reazemele; semnul forței admise
    let sign: Vec<Option<f64>> = model
        .bars
        .iter()
        .map(|b| match (b.tension_only, b.compression_only) {
            (true, false) => Some(1.0),
            (false, true) => Some(-1.0),
            _ => None,
        })
        .chain(
            model
                .supports
                .iter()
                .map(|s| (lift && s.compression_only && s.uz).then_some(1.0)),
        )
        .collect();
    let mut out = Vec::with_capacity(cases.len());
    for c in cases {
        let mut inactive = vec![false; nb + ns];
        let mut it = 0;
        let mut converged = false;
        // (starea, legătura) încercate la reactivare: una care s-a reactivat și apoi a ieșit
        // iar din lucru în aceeași stare nu se mai reactivează (altfel setul oscilează)
        let mut tried: std::collections::HashSet<(Vec<bool>, usize)> = Default::default();
        let mut last_react: Option<(Vec<bool>, usize)> = None;
        let mut res = loop {
            it += 1;
            let r = solve_inner(
                model,
                std::slice::from_ref(c),
                mesh_cases,
                &inactive[..nb],
                &inactive[nb..],
            )?
            .remove(0);
            // 1. legăturile active solicitate invers ies din lucru (toate odată)
            let wrong: Vec<usize> = (0..nb + ns)
                .filter(|&e| !inactive[e])
                .filter(|&e| {
                    let Some(sg) = sign[e] else { return false };
                    let f = if e < nb {
                        let st = &r.bars[e].stations;
                        st.iter().map(|s| s.n).sum::<f64>() / (st.len().max(1) as f64)
                    } else {
                        r.reactions[e - nb].f[2]
                    };
                    sg * f < -1e-6
                })
                .collect();
            if !wrong.is_empty() {
                if let Some((state, e)) = last_react.take() {
                    if wrong.contains(&e) {
                        tried.insert((state, e));
                    }
                }
                for e in wrong {
                    inactive[e] = true;
                }
            } else {
                // 2. cea mai deformată legătură ieșită din lucru revine (una pe iterație)
                let mut best: Option<(usize, f64)> = None;
                for e in (0..nb + ns).filter(|&e| inactive[e]) {
                    let sg = sign[e].unwrap_or(1.0);
                    let strain = if e < nb {
                        let bar = &model.bars[e];
                        let (di, dj) = (r.displacements[bar.i], r.displacements[bar.j]);
                        let el: f64 = (0..3).map(|q| (dj[q] - di[q]) * axes[e][0][q]).sum();
                        sg * el / (bar_length(model, e) * 1e3)
                    } else {
                        // nodul coboară la loc pe reazem (față de 1 m)
                        -r.displacements[model.supports[e - nb].node][2] * 1e-3
                    };
                    // prag: deformația specifică 10⁻⁶ (sub ea e zgomot numeric)
                    if strain > 1e-6
                        && !tried.contains(&(inactive.clone(), e))
                        && best.is_none_or(|x| strain > x.1)
                    {
                        best = Some((e, strain));
                    }
                }
                match best {
                    Some((e, _)) => {
                        last_react = Some((inactive.clone(), e));
                        inactive[e] = false;
                    }
                    None => {
                        converged = true;
                        break r;
                    }
                }
            }
            if it >= 60 {
                break r;
            }
        };
        let lifted: Vec<usize> = (0..ns).filter(|&s| inactive[nb + s]).collect();
        for &s in &lifted {
            // forța din arcul foarte moale (LIFT_K) rămâne doar ca să închidă echilibrul numeric
            res.reactions[s].f[2] = 0.0;
        }
        out.push(NonlinearResult {
            result: res,
            slack: (0..nb).filter(|&b| inactive[b]).collect(),
            lifted,
            iterations: it,
            converged,
        });
    }
    Ok(out)
}

/// Arcul axial al unei bare ieșite din lucru: 10⁻⁶·EA/L
fn soft_axial(bar: &Bar, l: f64) -> f64 {
    let p = props(bar);
    1e-6 * p.e * p.a / l
}

/// Arcul vertical al unui reazem desprins [kN/m]: mic față de structură, dar destul ca modelul să
/// nu devină mecanism când se ridică tot.
const LIFT_K: f64 = 1e-2;

/// `inactive[b]` = bara b iese din lucru axial (capătul j cu un arc axial foarte moale).
fn solve_inner(
    model: &Model,
    cases: &[LoadCase],
    mesh_cases: &[LoadCase],
    inactive: &[bool],
    lifted: &[bool],
) -> Result<Vec<CaseResult>, FrameError> {
    let nn = model.nodes.len();
    let Mesh {
        axes_v,
        lengths,
        segments,
        bar_segs,
        mesh_pos,
        mesh_origin,
    } = mesh(model, cases, mesh_cases, inactive)?;
    let nm = mesh_pos.len();

    // ---- numerotarea (Cuthill–McKee invers) ----
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nm];
    for s in &segments {
        adj[s.na].push(s.nb);
        adj[s.nb].push(s.na);
    }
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
    let order = rcm(&adj);
    let mut supported = vec![[false; 6]; nm];
    // reazemul elastic: gradul rămâne liber, cu un arc pe diagonală
    let mut sup_springs: Vec<(usize, usize, usize, f64)> = Vec::new(); // (reazem, nod, grad, k)
    for (si, s) in model.supports.iter().enumerate() {
        let d = s.dofs();
        for k in 0..6 {
            if !d[k] {
                continue;
            }
            if k == 2 && lifted.get(si).copied().unwrap_or(false) {
                sup_springs.push((si, s.node, k, LIFT_K));
            } else if let Some(c) = s.spring(k) {
                sup_springs.push((si, s.node, k, c));
            } else {
                supported[s.node][k] = true;
            }
        }
    }
    // ecuațiile: noduri active (cu bare), grade de libertate nerezemate
    let mut eq: Vec<[Option<usize>; 6]> = vec![[None; 6]; nm];
    let mut eq_owner: Vec<(usize, usize)> = Vec::new();
    for &n in &order {
        if adj[n].is_empty() {
            continue;
        }
        for k in 0..6 {
            if !supported[n][k] {
                eq[n][k] = Some(eq_owner.len());
                eq_owner.push((n, k));
            }
        }
    }
    let neq = eq_owner.len();
    let mut first: Vec<usize> = (0..neq).collect();
    for s in &segments {
        let es: Vec<usize> = eq[s.na]
            .iter()
            .chain(eq[s.nb].iter())
            .flatten()
            .copied()
            .collect();
        if let Some(&mn) = es.iter().min() {
            for &e in &es {
                first[e] = first[e].min(mn);
            }
        }
    }
    for p in &panels {
        let es: Vec<usize> = p.eqs(&eq).iter().map(|x| x.0).collect();
        if let Some(&mn) = es.iter().min() {
            for &e in &es {
                first[e] = first[e].min(mn);
            }
        }
    }
    let mut k = Skyline::new(first);

    // ---- asamblarea ----
    let mut kloc: Vec<M12> = Vec::with_capacity(segments.len());
    for s in &segments {
        let kl = element::local_stiffness(&props(&model.bars[s.bar]), s.x1 - s.x0);
        let (kc, _) = element::condense_springs(&kl, &[0.0; 12], &s.springs);
        let mut kg = element::stiffness_global(&axes_v[s.bar], &kc);
        if let Some(t) = &s.arm {
            kg = mat_t_k_t(t, &kg);
        }
        let es = seg_eqs(&eq, s);
        for a in 0..12 {
            let Some(ea) = es[a] else { continue };
            for b in 0..=a {
                let Some(eb) = es[b] else { continue };
                if kg[a][b] != 0.0 {
                    k.add(ea, eb, kg[a][b]);
                }
            }
        }
        kloc.push(kl);
    }
    for (p, b) in model.panels.iter().zip(&panels) {
        b.assemble(p, &eq, &mut k);
    }
    for &(_, n, q, c) in &sup_springs {
        if let Some(e) = eq[n][q] {
            k.add(e, e, c);
        }
    }
    // pivot nul: dacă modul liber e doar o rotire (nod în care toate barele sunt articulate),
    // gradul de libertate se blochează; dacă modul are și translații, e mecanism
    k.factor(&|_, z: &[f64]| {
        let mut rot = 0.0_f64;
        let mut tr = 0.0_f64;
        for (e, v) in z.iter().enumerate() {
            if eq_owner[e].1 >= 3 {
                rot = rot.max(v.abs())
            } else {
                tr = tr.max(v.abs())
            }
        }
        // translații [m] față de rotiri [rad]: 1e-6 m la 1 rad
        if tr <= 1e-6 * rot {
            PivotAction::Restrain
        } else {
            PivotAction::Fail
        }
    })
    .map_err(|e| {
        let (n, dof) = eq_owner[e];
        if n < nn {
            FrameError::Mechanism {
                node: Some(n),
                bar: None,
                at: 0.0,
                dof,
            }
        } else {
            let (b, x) = mesh_origin[n - nn];
            FrameError::Mechanism {
                node: None,
                bar: Some(b),
                at: x,
                dof,
            }
        }
    })?;

    // ---- cazurile de încărcare ----
    let mut out = Vec::with_capacity(cases.len());
    for c in cases {
        let pseg = segment_loads(c, &axes_v, &lengths, &segments, &bar_segs);
        let mut rhs = vec![0.0; neq];
        let mut pcond: Vec<V12> = Vec::with_capacity(segments.len());
        let mut kcond: Vec<M12> = Vec::with_capacity(segments.len());
        for (si, s) in segments.iter().enumerate() {
            let (kc, p) = element::condense_springs(&kloc[si], &pseg[si], &s.springs);
            let mut pg = element::to_global(&axes_v[s.bar], &p);
            if let Some(t) = &s.arm {
                pg = mul_tt(t, &pg);
            }
            let es = seg_eqs(&eq, s);
            for a in 0..12 {
                if let Some(e) = es[a] {
                    rhs[e] += pg[a];
                }
            }
            pcond.push(p);
            kcond.push(kc);
        }
        let mut node_p = vec![[0.0; 6]; nn];
        for nl in &c.node_loads {
            for kk in 0..6 {
                node_p[nl.node][kk] += nl.f[kk];
                if let Some(e) = eq[nl.node][kk] {
                    rhs[e] += nl.f[kk];
                }
            }
        }
        let x = k.solve(&rhs);
        let disp =
            |n: usize| -> [f64; 6] { std::array::from_fn(|kk| eq[n][kk].map_or(0.0, |e| x[e])) };

        let mut reac = vec![[0.0; 6]; nn];
        let mut bars_out: Vec<BarResult> = Vec::with_capacity(model.bars.len());
        for (b, bar) in model.bars.iter().enumerate() {
            let r = &axes_v[b];
            // deplasările capetelor axei (prin brațele rigide)
            let end_disp = |n: usize, e: Option<V3>| -> [f64; 6] {
                let d = disp(n);
                let Some(e) = e else { return d };
                let th = [d[3], d[4], d[5]];
                let c = cross3(th, e);
                [d[0] + c[0], d[1] + c[1], d[2] + c[2], d[3], d[4], d[5]]
            };
            let di = end_disp(bar.i, bar.ecc_i);
            let dj = end_disp(bar.j, bar.ecc_j);
            let ui = [di[0], di[1], di[2]];
            let uj = [dj[0], dj[1], dj[2]];
            let l = lengths[b];
            let mut st = Vec::new();
            for si in bar_segs[b].clone() {
                let s = &segments[si];
                let mut ug = [0.0; 12];
                ug[..6].copy_from_slice(&disp(s.na));
                ug[6..].copy_from_slice(&disp(s.nb));
                if let Some(t) = &s.arm {
                    ug = mul_t(t, &ug);
                }
                let da: [f64; 6] = std::array::from_fn(|q| ug[q]);
                let db: [f64; 6] = std::array::from_fn(|q| ug[6 + q]);
                let ul = element::to_local(r, &ug);
                let kf = element::mul(&kcond[si], &ul);
                let f: V12 = std::array::from_fn(|q| kf[q] - pcond[si][q]);
                let mut fg = element::to_global(r, &f);
                if let Some(t) = &s.arm {
                    fg = mul_tt(t, &fg);
                }
                for q in 0..6 {
                    if s.na < nn {
                        reac[s.na][q] += fg[q];
                    }
                    if s.nb < nn {
                        reac[s.nb][q] += fg[6 + q];
                    }
                }
                let mk = |x: f64, sgn: f64, off: usize, d: [f64; 6]| {
                    let u = [d[0], d[1], d[2]];
                    let t = x / l;
                    let chord = [
                        ui[0] + (uj[0] - ui[0]) * t,
                        ui[1] + (uj[1] - ui[1]) * t,
                        ui[2] + (uj[2] - ui[2]) * t,
                    ];
                    let rel = sub3(u, chord);
                    Station {
                        x,
                        n: sgn * f[off],
                        vy: sgn * f[off + 1],
                        vz: sgn * f[off + 2],
                        t: sgn * f[off + 3],
                        my: -sgn * f[off + 4],
                        mz: sgn * f[off + 5],
                        u: scale3(u, 1000.0),
                        w: [dot3(rel, r[1]) * 1000.0, dot3(rel, r[2]) * 1000.0],
                    }
                };
                st.push(mk(s.x0, -1.0, 0, da));
                st.push(mk(s.x1, 1.0, 6, db));
            }
            bars_out.push(BarResult {
                length: l,
                stations: st,
            });
        }
        let mut flows = Vec::with_capacity(panels.len());
        for (p, b) in model.panels.iter().zip(&panels) {
            flows.push(b.recover(model, p, &disp, &mut reac, &mut bars_out));
        }
        let mut spring_f = vec![[None; 6]; model.supports.len()];
        for &(si, n, q, c) in &sup_springs {
            spring_f[si][q] = Some(-c * disp(n)[q]);
        }
        let reactions = model
            .supports
            .iter()
            .zip(&spring_f)
            .map(|(s, sf)| {
                let d = s.dofs();
                Reaction {
                    node: s.node,
                    f: std::array::from_fn(|q| {
                        if let Some(f) = sf[q] {
                            f
                        } else if d[q] {
                            reac[s.node][q] - node_p[s.node][q]
                        } else {
                            0.0
                        }
                    }),
                }
            })
            .collect();
        let displacements = (0..nn)
            .map(|n| {
                let d = disp(n);
                [
                    d[0] * 1000.0,
                    d[1] * 1000.0,
                    d[2] * 1000.0,
                    d[3],
                    d[4],
                    d[5],
                ]
            })
            .collect();
        out.push(CaseResult {
            bars: bars_out,
            reactions,
            displacements,
            panels: flows,
        });
    }
    Ok(out)
}

fn seg_eqs(eq: &[[Option<usize>; 6]], s: &Segment) -> [Option<usize>; 12] {
    std::array::from_fn(|a| if a < 6 { eq[s.na][a] } else { eq[s.nb][a - 6] })
}

/// Ordinea Cuthill–McKee inversă (lățime de bandă mică), pe fiecare componentă conexă.
fn rcm(adj: &[Vec<usize>]) -> Vec<usize> {
    let n = adj.len();
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut by_deg: Vec<usize> = (0..n).collect();
    by_deg.sort_by_key(|&v| adj[v].len());
    for &s0 in &by_deg {
        if seen[s0] {
            continue;
        }
        // nod pseudo-periferic: capătul celui mai lung BFS
        let start = farthest(adj, s0);
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(start);
        seen[start] = true;
        while let Some(v) = queue.pop_front() {
            order.push(v);
            let mut nb: Vec<usize> = adj[v].iter().copied().filter(|&w| !seen[w]).collect();
            nb.sort_by_key(|&w| adj[w].len());
            for w in nb {
                seen[w] = true;
                queue.push_back(w);
            }
        }
    }
    order.reverse();
    order
}

fn farthest(adj: &[Vec<usize>], s: usize) -> usize {
    let mut dist = vec![usize::MAX; adj.len()];
    let mut q = std::collections::VecDeque::new();
    dist[s] = 0;
    q.push_back(s);
    let mut last = s;
    while let Some(v) = q.pop_front() {
        last = v;
        for &w in &adj[v] {
            if dist[w] == usize::MAX {
                dist[w] = dist[v] + 1;
                q.push_back(w);
            }
        }
    }
    last
}

#[cfg(test)]
mod tests;

mod mesh;
mod panel;
mod types;
use mesh::*;
pub use panel::*;
pub use types::*;
