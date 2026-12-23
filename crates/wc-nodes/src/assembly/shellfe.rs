//! Piesa metalică în element finit: fiecare placă e o rețea de triunghiuri shell (membrană CST +
//! încovoiere DKT, [`crate::shell`]); plăcile sudate se leagă rigid pe muchia sudată (nodurile
//! muchiei copilului urmăresc fața plăcii-părinte, cu brațul grosimii); tijele, ancorele și
//! contactele se prind de plăci prin „păianjeni” (inel rigid care se poate roti) sau prin
//! interpolare pe triunghi; betonul e câte un resort doar la compresiune sub fiecare nod al
//! plăcii cu ancore.
//!
//! Tot oțelul se condensează static o singură dată pe gradele de libertate „de interfață”
//! (punctele tijelor, ancorelor, contactelor și ale betonului), așa că iterațiile neliniare
//! (plasticizarea tijelor, contactul, betonul, ancorele) lucrează doar pe o matrice mică.

#![allow(clippy::needless_range_loop)]

use super::*;
use crate::fe::{mesh_polygon, PlateMesh, Skyline, E_STEEL};
use crate::geometry::{cross, norm, sub};
use crate::recovery::{l2_project, von_mises, zz_estimate};
use crate::shell::{shell_k_local, shell_stress, Triplets};

const NONE: usize = usize::MAX;

/// O legătură de sudură: nodul copilului de pe muchie, cu cele 6 rânduri ale constrângerii
/// (3 translații, 3 rotiri).
struct Tie {
    child: usize,
    target: usize,
    rows: Vec<Vec<(usize, f64)>>,
    /// Poziția nodului (globală)
    pos: V3,
}

pub(super) struct ShellModel {
    pub meshes: Vec<PlateMesh>,
    /// Offsetul gradelor de libertate ale fiecărei plăci (NONE = fixă sau fără rețea)
    off: Vec<usize>,
    nb: usize,
    pub m: usize,
    /// Rigiditatea condensată pe interfață (m × m)
    pub s: Vec<Vec<f64>>,
    /// K_BB⁻¹·K_BI pe coloane (u_B = −Σ x_j·u_I,j)
    x: Vec<Vec<f64>>,
    /// Interfața (3 translații) a fiecărui punct al fiecărei tije (NONE = placă fixă)
    pub fast: Vec<Vec<usize>>,
    /// Interfața (deplasarea în lungul direcției) a fiecărui punct de contact
    pub contact: Vec<usize>,
    /// Betonul: (interfață, nodul plăcii, rigiditatea [N/mm], aria aferentă [mm²])
    pub conc: Vec<(usize, usize, f64, f64)>,
    /// Ancorele: interfața (3 translații)
    pub anch: Vec<usize>,
    /// Rigiditatea ancorei la întindere și la forfecare [N/mm]
    pub ka: f64,
    pub ks: f64,
    ties: Vec<Tie>,
    kp: f64,
    kr: f64,
    /// Zonele găurilor (centru, rază) pe fiecare placă: excluse din verificarea tensiunilor
    pub holes: Vec<Vec<(P2, f64)>>,
    /// Factorul rigidității secante a fiecărui triunghi (1 = elastic; < 1 = curs, oțel
    /// elastic-perfect plastic prin metoda secantei)
    pub ef: Vec<Vec<f64>>,
    /// K_BB factorizată (numerotarea RCM) și harta numerotare inițială → RCM
    kbb: Skyline,
    map: Vec<usize>,
}

/// Deformația plastică limită (EN 1993-1-5 Anexa C.8, nota 1: 5%).
pub(super) const EPS_PL_LIM: f64 = 0.05;

/// Latura ochiului unei plăci: ~250 de pătrate, între 5 și 20 mm, cel puțin 3 pe latura mică.
fn mesh_h(p: &AsmPlate) -> f64 {
    let (mut u0, mut u1, mut v0, mut v1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for q in &p.outline {
        u0 = u0.min(q[0]);
        u1 = u1.max(q[0]);
        v0 = v0.min(q[1]);
        v1 = v1.max(q[1]);
    }
    let small = (u1 - u0).min(v1 - v0);
    (plate_area(p) / 250.0)
        .sqrt()
        .clamp(5.0, 20.0)
        .min(small / 3.0)
        .max(2.0)
}

/// Triunghiul care conține punctul (sau cel mai apropiat) și coordonatele baricentrice.
fn locate(mesh: &PlateMesh, p: P2) -> ([usize; 3], [f64; 3]) {
    let mut best = (f64::INFINITY, 0usize, [0.0; 3]);
    for (ti, t3) in mesh.tris.iter().enumerate() {
        let [a, b, c] = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if det.abs() < 1e-12 {
            continue;
        }
        let l1 = ((p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1])) / det;
        let l2 = ((b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])) / det;
        let l0 = 1.0 - l1 - l2;
        let out = (-l0).max(-l1).max(-l2).max(0.0);
        if out < best.0 {
            best = (out, ti, [l0, l1, l2]);
            if out == 0.0 {
                break;
            }
        }
    }
    let mut w = best.2;
    if best.0 > 0.0 {
        // în afara rețelei: proiecție pe triunghi (coordonate tăiate la [0, 1])
        for x in w.iter_mut() {
            *x = x.max(0.0);
        }
        let s: f64 = w.iter().sum::<f64>().max(1e-12);
        for x in w.iter_mut() {
            *x /= s;
        }
    }
    (mesh.tris[best.1], w)
}

/// Ordinea Cuthill–McKee inversă a unui graf (pe componente, fiecare pornind dintr-un nod
/// aproape periferic).
fn rcm(adj: &[Vec<usize>]) -> Vec<usize> {
    let n = adj.len();
    let mut seen = vec![false; n];
    let mut out = Vec::with_capacity(n);
    let bfs = |start: usize, seen: &mut Vec<bool>, mark: bool| -> Vec<usize> {
        let mut local = vec![start];
        let mut vis = vec![start];
        seen[start] = true;
        let mut i = 0;
        while i < local.len() {
            let u = local[i];
            i += 1;
            let mut nb: Vec<usize> = adj[u].iter().copied().filter(|&w| !seen[w]).collect();
            nb.sort_by_key(|&w| adj[w].len());
            for w in nb {
                if !seen[w] {
                    seen[w] = true;
                    local.push(w);
                    vis.push(w);
                }
            }
        }
        if !mark {
            for v in vis {
                seen[v] = false;
            }
        }
        local
    };
    for s0 in 0..n {
        if seen[s0] {
            continue;
        }
        // nodul de pornire: capătul unei parcurgeri (aproape periferic)
        let probe = bfs(s0, &mut seen, false);
        let far = *probe.last().unwrap_or(&s0);
        let comp = bfs(far, &mut seen, true);
        out.extend(comp);
    }
    out.reverse();
    out
}

/// Termenii lui (θ × r)[k] pe rotirile cu baza `rot` (coeficientul fiecărei rotiri).
fn cross_terms(rot: usize, r: V3, k: usize) -> [(usize, f64); 2] {
    match k {
        0 => [(rot + 1, r[2]), (rot + 2, -r[1])],
        1 => [(rot + 2, r[0]), (rot, -r[2])],
        _ => [(rot, r[1]), (rot + 1, -r[0])],
    }
}

fn add_row(tr: &mut Triplets, row: &[(usize, f64)], k: f64) {
    let r: Vec<(usize, f64)> = row.iter().copied().filter(|x| x.0 != NONE).collect();
    tr.add_penalty(&r, k);
}

/// Nodurile alese stau pe o singură dreaptă?
fn collinear(nodes: &[P2], pick: &[usize], h: f64) -> bool {
    let a = nodes[pick[0]];
    let b = pick
        .iter()
        .map(|&i| sub(nodes[i], a))
        .fold([0.0; 2], |m, d| if norm(d) > norm(m) { d } else { m });
    pick.iter()
        .all(|&i| cross(sub(nodes[i], a), b).abs() <= 0.05 * h * norm(b).max(1e-9))
}

impl ShellModel {
    pub fn build(sp: &AssemblySpec, pr: &Prepared, cps: &[Cp]) -> Result<ShellModel, String> {
        Self::build_with(sp, pr, cps, None)
    }

    /// Ca `build`, cu factorii rigidității secante pe triunghiuri (iterația plastică).
    pub fn build_with(
        sp: &AssemblySpec,
        pr: &Prepared,
        cps: &[Cp],
        ef_in: Option<&[Vec<f64>]>,
    ) -> Result<ShellModel, String> {
        let np = sp.plates.len();
        let anchored = sp
            .anchors
            .as_ref()
            .filter(|a| !a.positions.is_empty() && sp.anchor_plate < np)
            .map(|_| sp.anchor_plate);
        let t_ref = sp.plates.iter().map(|p| p.t).fold(1.0, f64::max);
        let kp = 1e3 * E_STEEL * t_ref;
        let kr = kp * t_ref * t_ref;
        let mut meshes = vec![PlateMesh::default(); np];
        let mut off = vec![NONE; np];
        let mut nb = 0;
        if pr.order.len() != np {
            return Err("plăcile nu formează un arbore".into());
        }
        for &i in &pr.order {
            let p = &sp.plates[i];
            // ochiul: după aria plăcii, dar nu mai mare decât pasul minim al tijelor de pe ea
            let pts: Vec<V3> = pr
                .fx
                .iter()
                .flat_map(|f| f.points.iter().filter(|q| q.0 == i).map(|q| q.1))
                .collect();
            let mut pitch = f64::INFINITY;
            for (a, pa) in pts.iter().enumerate() {
                for pb in &pts[a + 1..] {
                    let d = norm3(sub3(*pa, *pb));
                    if d > 1.0 {
                        pitch = pitch.min(d);
                    }
                }
            }
            // rafinarea adaptivă micșorează ochiul plăcilor cu eroarea estimată mare
            let scale = pr.mesh_scale.get(i).copied().unwrap_or(1.0);
            let mesh = mesh_polygon(&p.outline, mesh_h(p).min(pitch.max(5.0)) * scale);
            if mesh.tris.is_empty() {
                return Err(format!("{}: rețeaua nu se poate face", p.name));
            }
            let free = sp.support.is_some() && anchored.is_none();
            let fixed = p.parent.is_none() && anchored != Some(i) && !free;
            if !fixed {
                off[i] = nb;
                nb += 6 * mesh.nodes.len();
            }
            meshes[i] = mesh;
        }
        let dof = |pl: usize, n: usize, c: usize| -> usize {
            if off[pl] == NONE {
                NONE
            } else {
                off[pl] + 6 * n + c
            }
        };

        // ---- păianjenii (tije, ancore): inelul de noduri ----
        struct Spider {
            plate: usize,
            c3: V3,
            ring: Vec<usize>,
        }
        let ring_of = |pl: usize, c: P2, d: f64| -> Vec<usize> {
            let mesh = &meshes[pl];
            let rr = (0.6 * (d + 2.0)).max(0.75 * mesh.h);
            let mut near: Vec<(f64, usize)> = mesh
                .nodes
                .iter()
                .enumerate()
                .map(|(i, q)| ((q[0] - c[0]).hypot(q[1] - c[1]), i))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut s: Vec<usize> = near.iter().filter(|x| x.0 <= rr).map(|x| x.1).collect();
            // inelul trebuie să țină rotirea pe orice axă: cel puțin 3 noduri necoliniare (un punct
            // căzut exact pe un nod are cei mai apropiați vecini pe aceeași linie)
            for x in near.iter().skip(s.len()) {
                if s.len() >= 3 && !collinear(&mesh.nodes, &s, mesh.h) {
                    break;
                }
                s.push(x.1);
            }
            s
        };
        let mut spiders: Vec<Spider> = Vec::new();
        let mut holes: Vec<Vec<(P2, f64)>> = vec![Vec::new(); np];
        // tijele: indicele păianjenului pe fiecare punct (NONE = placă fixă)
        let mut fsp: Vec<Vec<usize>> = Vec::new();
        for f in &pr.fx {
            let d = sp.groups[f.group].fastener.d;
            let mut v = Vec::new();
            for &(pl, p3) in &f.points {
                let l = pr.frames[pl].local(p3);
                let c = [l[0], l[1]];
                let rr =
                    (d + 2.0).max(0.6 * (d + 2.0).max(0.75 * meshes[pl].h) + 0.5 * meshes[pl].h);
                holes[pl].push((c, rr));
                if off[pl] == NONE {
                    v.push(NONE);
                    continue;
                }
                v.push(spiders.len());
                spiders.push(Spider {
                    plate: pl,
                    c3: p3,
                    ring: ring_of(pl, c, d),
                });
            }
            fsp.push(v);
        }
        let mut asp: Vec<usize> = Vec::new();
        let (mut ka, mut ks) = (0.0, 0.0);
        if let (Some(ap), Some(a)) = (anchored, sp.anchors.as_ref()) {
            let pl = &sp.plates[ap];
            let des_h = a.design.as_ref().map(|d| d.h_ef).unwrap_or(10.0 * a.d);
            ka = 210_000.0 * crate::steel::stress_area(a.d) / (des_h + pl.t);
            ks = ka;
            for p in &a.positions {
                let rr = (a.d + 2.0)
                    .max(0.6 * (a.d + 2.0).max(0.75 * meshes[ap].h) + 0.5 * meshes[ap].h);
                holes[ap].push((*p, rr));
                asp.push(spiders.len());
                spiders.push(Spider {
                    plate: ap,
                    c3: pr.frames[ap].to_global(*p),
                    ring: ring_of(ap, *p, a.d),
                });
            }
        }
        // rotirile păianjenilor: interne, după nodurile plăcilor
        let rot0 = nb;
        nb += 3 * spiders.len();

        // ---- interfața ----
        let mut m = 0;
        let sp_if: Vec<usize> = spiders
            .iter()
            .map(|_| {
                m += 3;
                m - 3
            })
            .collect();
        let fast: Vec<Vec<usize>> = fsp
            .iter()
            .map(|v| {
                v.iter()
                    .map(|&s| if s == NONE { NONE } else { sp_if[s] })
                    .collect()
            })
            .collect();
        let anch: Vec<usize> = asp.iter().map(|&s| sp_if[s]).collect();
        // piesa metalică liberă (nod cu piesă-reazem): o referință cu 6 grade pe interfață,
        // legată de câteva noduri din mijlocul primei plăci-rădăcină
        let reference: Option<(usize, usize, Vec<usize>, V3)> =
            if sp.support.is_some() && anchored.is_none() {
                let r = pr.order[0];
                let mesh = &meshes[r];
                let nn = mesh.nodes.len() as f64;
                let c = [
                    mesh.nodes.iter().map(|p| p[0]).sum::<f64>() / nn,
                    mesh.nodes.iter().map(|p| p[1]).sum::<f64>() / nn,
                ];
                let ring = ring_of(r, c, 0.0);
                let iface = m;
                m += 6;
                Some((r, iface, ring, pr.frames[r].to_global(c)))
            } else {
                None
            };
        let mut contact = Vec::with_capacity(cps.len());
        for cp in cps {
            if off[cp.plate] == NONE {
                contact.push(NONE);
            } else {
                contact.push(m);
                m += 1;
            }
        }
        let mut conc = Vec::new();
        if let Some(ap) = anchored {
            let mesh = &meshes[ap];
            let mut trib = vec![0.0; mesh.nodes.len()];
            for t3 in &mesh.tris {
                let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
                let a = area(&p).abs();
                for &n in t3 {
                    trib[n] += a / 3.0;
                }
            }
            for (n, &a) in trib.iter().enumerate() {
                if a > 0.0 {
                    conc.push((m, n, 100.0 * a, a));
                    m += 1;
                }
            }
        }
        let gi = |i: usize| nb + i;

        // ---- rigiditatea ----
        let mut tr = Triplets::default();
        for &pl in &pr.order {
            if off[pl] == NONE {
                continue;
            }
            let fr = &pr.frames[pl];
            let rmat = [fr.u, fr.v, fr.n];
            let t = sp.plates[pl].t;
            let mesh = &meshes[pl];
            for (ti, t3) in mesh.tris.iter().enumerate() {
                let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
                let mut kl = shell_k_local(p, t);
                let f = ef_in
                    .and_then(|e| e.get(pl))
                    .and_then(|e| e.get(ti))
                    .copied()
                    .unwrap_or(1.0);
                if f != 1.0 {
                    kl.iter_mut()
                        .for_each(|row| row.iter_mut().for_each(|x| *x *= f));
                }
                // K_g(a,b) = Rᵀ·K_l(a,b)·R pe blocuri 3×3
                for a in 0..6 {
                    for b in 0..6 {
                        let mut blk = [[0.0; 3]; 3];
                        for i in 0..3 {
                            for j in 0..3 {
                                blk[i][j] = kl[3 * a + i][3 * b + j];
                            }
                        }
                        let mut g = [[0.0; 3]; 3];
                        for i in 0..3 {
                            for j in 0..3 {
                                let mut s = 0.0;
                                for k in 0..3 {
                                    for l in 0..3 {
                                        s += rmat[k][i] * blk[k][l] * rmat[l][j];
                                    }
                                }
                                g[i][j] = s;
                            }
                        }
                        let (na, ca) = (t3[a / 2], 3 * (a % 2));
                        let (nbb, cb) = (t3[b / 2], 3 * (b % 2));
                        for i in 0..3 {
                            for j in 0..3 {
                                let (r, c) = (dof(pl, na, ca + i), dof(pl, nbb, cb + j));
                                if r >= c {
                                    tr.add(r, c, g[i][j]);
                                }
                            }
                        }
                    }
                }
            }
            // un resort foarte mic spre teren (doar pentru plăcile fără legături)
            for n in 0..mesh.nodes.len() {
                for c in 0..3 {
                    tr.add(dof(pl, n, c), dof(pl, n, c), 1e-6 * E_STEEL * t);
                    tr.add(
                        dof(pl, n, c + 3),
                        dof(pl, n, c + 3),
                        1e-6 * E_STEEL * t * t * t,
                    );
                }
            }
        }
        // păianjenii: u_n − u_m − θ_m × r = 0
        for (si, s) in spiders.iter().enumerate() {
            let rot = rot0 + 3 * si;
            let im = gi(sp_if[si]);
            let fr = &pr.frames[s.plate];
            for &n in &s.ring {
                let r = sub3(fr.to_global(meshes[s.plate].nodes[n]), s.c3);
                for k in 0..3 {
                    let ct = cross_terms(rot, r, k);
                    let row = vec![
                        (dof(s.plate, n, k), 1.0),
                        (im + k, -1.0),
                        (ct[0].0, -ct[0].1),
                        (ct[1].0, -ct[1].1),
                    ];
                    add_row(&mut tr, &row, kp);
                }
            }
            for k in 0..3 {
                tr.add(rot + k, rot + k, 1e-6 * E_STEEL * t_ref.powi(3));
            }
        }
        if let Some((r, iface, ring, c3)) = &reference {
            let fr = &pr.frames[*r];
            let rot = gi(iface + 3);
            for &n in ring {
                let rr = sub3(fr.to_global(meshes[*r].nodes[n]), *c3);
                for k in 0..3 {
                    let ct = cross_terms(rot, rr, k);
                    let row = vec![
                        (dof(*r, n, k), 1.0),
                        (gi(*iface) + k, -1.0),
                        (ct[0].0, -ct[0].1),
                        (ct[1].0, -ct[1].1),
                    ];
                    add_row(&mut tr, &row, kp);
                }
            }
        }
        // contactele: y − Σ N_i·dir·u_i = 0
        for (ci, cp) in cps.iter().enumerate() {
            if contact[ci] == NONE {
                continue;
            }
            let l = pr.frames[cp.plate].local(cp.p);
            let (t3, w) = locate(&meshes[cp.plate], [l[0], l[1]]);
            let mut row = vec![(gi(contact[ci]), 1.0)];
            for (k, &n) in t3.iter().enumerate() {
                for c in 0..3 {
                    row.push((dof(cp.plate, n, c), -w[k] * cp.dir[c]));
                }
            }
            add_row(&mut tr, &row, kp);
        }
        // betonul: y − n·u = 0
        if let Some(ap) = anchored {
            let nrm = pr.frames[ap].n;
            for &(iface, n, _, _) in &conc {
                let mut row = vec![(gi(iface), 1.0)];
                for c in 0..3 {
                    row.push((dof(ap, n, c), -nrm[c]));
                }
                add_row(&mut tr, &row, kp);
            }
        }
        // sudurile: nodurile muchiei copilului urmăresc fața plăcii-țintă
        let mut ties = Vec::new();
        for &c in &pr.order {
            let mesh_c = &meshes[c];
            let fc = &pr.frames[c];
            for (target, w) in &pr.welds[c] {
                let ft = &pr.frames[*target];
                let mut taken = vec![false; mesh_c.nodes.len()];
                for &(a, b) in &w.edges_child {
                    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                    if len < 1e-9 {
                        continue;
                    }
                    let dir2 = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
                    let mut on: Vec<(f64, usize)> = Vec::new();
                    for (n, q) in mesh_c.nodes.iter().enumerate() {
                        if taken[n] || seg_dist(*q, a, b) > 0.55 * mesh_c.h {
                            continue;
                        }
                        let s = (q[0] - a[0]) * dir2[0] + (q[1] - a[1]) * dir2[1];
                        if s < -0.5 * mesh_c.h || s > len + 0.5 * mesh_c.h {
                            continue;
                        }
                        taken[n] = true;
                        on.push((s.clamp(0.0, len), n));
                    }
                    on.sort_by(|x, y| x.0.total_cmp(&y.0));
                    for &(_, n) in &on {
                        let c3 = fc.to_global(mesh_c.nodes[n]);
                        let lt = ft.local(c3);
                        let (t3, wt) = locate(&meshes[*target], [lt[0], lt[1]]);
                        let r = sub3(c3, ft.to_global([lt[0], lt[1]]));
                        let mut rows = Vec::with_capacity(6);
                        for k3 in 0..3 {
                            let mut row = vec![(dof(c, n, k3), 1.0)];
                            for (j, &pn) in t3.iter().enumerate() {
                                row.push((dof(*target, pn, k3), -wt[j]));
                                let base = dof(*target, pn, 3);
                                if base != NONE {
                                    for (d, v) in cross_terms(base, r, k3) {
                                        row.push((d, -wt[j] * v));
                                    }
                                }
                            }
                            rows.push(row);
                        }
                        for k3 in 0..3 {
                            let mut row = vec![(dof(c, n, 3 + k3), 1.0)];
                            for (j, &pn) in t3.iter().enumerate() {
                                row.push((dof(*target, pn, 3 + k3), -wt[j]));
                            }
                            rows.push(row);
                        }
                        for (k3, row) in rows.iter().enumerate() {
                            add_row(&mut tr, row, if k3 < 3 { kp } else { kr });
                        }
                        ties.push(Tie {
                            child: c,
                            target: *target,
                            rows,
                            pos: c3,
                        });
                    }
                }
            }
        }

        // ---- renumerotarea (Cuthill–McKee invers) pe „unități” (nod de placă = 6 grade,
        // rotirea unui păianjen = 3 grade), ca profilul matricei să rămână îngust ----
        let unit_of = |d: usize| -> usize {
            if d < rot0 {
                d / 6
            } else {
                rot0 / 6 + (d - rot0) / 3
            }
        };
        let nu = rot0 / 6 + spiders.len();
        let unit_start = |u: usize| -> (usize, usize) {
            if u < rot0 / 6 {
                (6 * u, 6)
            } else {
                (rot0 + 3 * (u - rot0 / 6), 3)
            }
        };
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nu];
        for &(i, j, _) in &tr.t {
            if i < nb && j < nb {
                let (a, b) = (unit_of(i), unit_of(j));
                if a != b {
                    adj[a].push(b);
                    adj[b].push(a);
                }
            }
        }
        for a in adj.iter_mut() {
            a.sort_unstable();
            a.dedup();
        }
        let order = rcm(&adj);
        let mut map = vec![0usize; nb];
        let mut next = 0;
        for &u in &order {
            let (st, sz) = unit_start(u);
            for k in 0..sz {
                map[st + k] = next;
                next += 1;
            }
        }
        let remap = |d: usize| if d < nb { map[d] } else { d };

        // ---- condensarea ----
        let mut first: Vec<usize> = (0..nb).collect();
        let mut kib: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
        let mut kii = vec![vec![0.0; m]; m];
        for t in tr.t.iter_mut() {
            let (a, b) = (remap(t.0), remap(t.1));
            *t = (a.max(b), a.min(b), t.2);
        }
        for &(i, j, _) in &tr.t {
            if i < nb {
                first[i] = first[i].min(j);
            }
        }
        let mut kbb = Skyline::new(first);
        for &(i, j, v) in &tr.t {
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
        if !kbb.factor() {
            return Err("matricea plăcilor e singulară".into());
        }
        // coloanele K_BB⁻¹·K_BI, pe mai multe fire
        let solve_col = |col: &Vec<(usize, f64)>| -> Vec<f64> {
            let mut b = vec![0.0; nb];
            for &(j, v) in col {
                b[j] += v;
            }
            kbb.solve(&mut b);
            // înapoi în numerotarea inițială
            (0..nb).map(|j| b[map[j]]).collect()
        };
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 16);
        let chunk = m.div_ceil(threads).max(1);
        let x: Vec<Vec<f64>> = std::thread::scope(|sc| {
            let hs: Vec<_> = kib
                .chunks(chunk)
                .map(|cs| sc.spawn(move || cs.iter().map(solve_col).collect::<Vec<_>>()))
                .collect();
            hs.into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect()
        });
        if x.len() != m {
            return Err("calculul pe fire a eșuat".into());
        }
        let mut inv = vec![0usize; nb];
        for (o, &n) in map.iter().enumerate() {
            inv[n] = o;
        }
        for col in kib.iter_mut() {
            for e in col.iter_mut() {
                e.0 = inv[e.0];
            }
        }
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
        let ef = match ef_in {
            Some(e) => e.to_vec(),
            None => meshes.iter().map(|m| vec![1.0; m.tris.len()]).collect(),
        };
        Ok(ShellModel {
            meshes,
            off,
            nb,
            m,
            s,
            x,
            fast,
            contact,
            conc,
            anch,
            ka,
            ks,
            ties,
            kp,
            kr,
            holes,
            ef,
            kbb,
            map,
        })
    }

    /// Toate deplasările (interne + interfață) din cele ale interfeței.
    pub fn recover(&self, ui: &[f64]) -> Vec<f64> {
        let mut u = vec![0.0; self.nb + self.m];
        for (a, xa) in self.x.iter().enumerate() {
            let v = ui[a];
            if v == 0.0 {
                continue;
            }
            for (j, x) in xa.iter().enumerate() {
                u[j] -= x * v;
            }
        }
        u[self.nb..].copy_from_slice(ui);
        u
    }

    /// von Mises (maximul celor două fețe) pe fiecare triunghi al fiecărei plăci [N/mm²],
    /// cu rigiditatea secantă (tensiunea reală în curgere).
    pub fn stresses(&self, sp: &AssemblySpec, pr: &Prepared, u: &[f64]) -> Vec<Vec<f64>> {
        self.face_stress(sp, pr, u)
            .iter()
            .enumerate()
            .map(|(pl, v)| {
                v.iter()
                    .enumerate()
                    .map(|(ti, s)| self.ef[pl][ti] * von_mises(s[0]).max(von_mises(s[1])))
                    .collect()
            })
            .collect()
    }

    /// Starea fiecărui triunghi: (φ Ilyushin = n² + |m| cu tensiunile secante, deformația
    /// plastică echivalentă pe fețe). n = σ_vm,membrană/fyd, m = σ_vm,încovoiere/(1,5·fyd).
    pub fn plastic_state(
        &self,
        sp: &AssemblySpec,
        pr: &Prepared,
        u: &[f64],
    ) -> Vec<Vec<(f64, f64)>> {
        let fyd = sp.f_y / GAMMA_M0;
        self.face_stress(sp, pr, u)
            .iter()
            .enumerate()
            .map(|(pl, v)| {
                v.iter()
                    .enumerate()
                    .map(|(ti, s)| {
                        let f = self.ef[pl][ti];
                        let mem: [f64; 3] = std::array::from_fn(|k| f * (s[0][k] + s[1][k]) / 2.0);
                        let ben: [f64; 3] = std::array::from_fn(|k| f * (s[0][k] - s[1][k]) / 2.0);
                        let n = von_mises(mem) / fyd;
                        let m = von_mises(ben) / (1.5 * fyd);
                        // deformația totală echivalentă (din tensiunea elastică E·ε) minus partea elastică
                        let eps = von_mises(s[0]).max(von_mises(s[1])) / E_STEEL;
                        let eps_pl = if f < 1.0 {
                            (eps - fyd / E_STEEL).max(0.0)
                        } else {
                            0.0
                        };
                        (n * n + m, eps_pl)
                    })
                    .collect()
            })
            .collect()
    }

    /// Flambajul local (analiză liniară de flambaj, LBA): (K + α·K_G)·φ = 0 pe gradele interne
    /// ale oțelului, cu punctele de prindere (tije, ancore, contacte) ținute pe loc. K_G din
    /// tensiunile de membrană ale ipotezei, cu panta plăcii din rotirile DKT. Întoarce cel mai
    /// mic α_cr > 0 și forma de flambaj (deplasările nodurilor, normalizate la 1).
    pub fn buckling(
        &self,
        sp: &AssemblySpec,
        pr: &Prepared,
        u: &[f64],
    ) -> Option<(f64, Vec<Vec<V3>>)> {
        let nb = self.nb;
        if nb == 0 {
            return None;
        }
        let fs = self.face_stress(sp, pr, u);
        // K_G pe rotiri (globale), ca triplete
        let mut kg: Vec<(usize, usize, f64)> = Vec::new();
        for (pl, mesh) in self.meshes.iter().enumerate() {
            if self.off[pl] == NONE {
                continue;
            }
            let fr = &pr.frames[pl];
            let t = sp.plates[pl].t;
            for (ti, t3) in mesh.tris.iter().enumerate() {
                let f = self.ef[pl][ti];
                let s = fs[pl][ti];
                let (sx, sy, txy) = (
                    f * (s[0][0] + s[1][0]) / 2.0,
                    f * (s[0][1] + s[1][1]) / 2.0,
                    f * (s[0][2] + s[1][2]) / 2.0,
                );
                let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
                let area = ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1])
                    - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]))
                    .abs()
                    / 2.0;
                // ∇w = (−θy, θx): energia σx·θy² + σy·θx² − 2τ·θx·θy → Q pe (θx, θy)
                let q = [[sy, -txy], [-txy, sx]];
                // Q global = R2ᵀ·Q·R2, R2 = rândurile u, v
                let r2 = [fr.u, fr.v];
                let mut qg = [[0.0; 3]; 3];
                for i in 0..3 {
                    for j in 0..3 {
                        qg[i][j] = (0..2)
                            .map(|a| (0..2).map(|b| r2[a][i] * q[a][b] * r2[b][j]).sum::<f64>())
                            .sum();
                    }
                }
                for a in 0..3 {
                    for b in 0..3 {
                        let mab = t * area / 12.0 * if a == b { 2.0 } else { 1.0 };
                        for i in 0..3 {
                            for j in 0..3 {
                                let v = mab * qg[i][j];
                                if v != 0.0 {
                                    kg.push((
                                        self.off[pl] + 6 * t3[a] + 3 + i,
                                        self.off[pl] + 6 * t3[b] + 3 + j,
                                        v,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        if kg.is_empty() {
            return None;
        }
        // G = −K_G (pe numerotarea inițială)
        let gmul = |x: &[f64]| -> Vec<f64> {
            let mut y = vec![0.0; nb];
            for &(i, j, v) in &kg {
                y[i] -= v * x[j];
            }
            y
        };
        let ksolve = |b: &[f64]| -> Vec<f64> {
            let mut w = vec![0.0; nb];
            for (o, &v) in b.iter().enumerate() {
                w[self.map[o]] = v;
            }
            self.kbb.solve(&mut w);
            (0..nb).map(|o| w[self.map[o]]).collect()
        };
        // iterația în subspațiu
        let p = 8.min(nb);
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64) - 0.5
        };
        let mut x: Vec<Vec<f64>> = (0..p).map(|_| (0..nb).map(|_| rnd()).collect()).collect();
        let mut best = f64::INFINITY;
        let mut mode: Vec<f64> = Vec::new();
        for _ in 0..60 {
            let y: Vec<Vec<f64>> = x.iter().map(|xi| gmul(xi)).collect();
            let xn: Vec<Vec<f64>> = y.iter().map(|yi| ksolve(yi)).collect();
            let gx: Vec<Vec<f64>> = xn.iter().map(|xi| gmul(xi)).collect();
            let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
            let kr: Vec<Vec<f64>> = (0..p)
                .map(|i| (0..p).map(|j| dot(&xn[i], &y[j])).collect())
                .collect();
            let gr: Vec<Vec<f64>> = (0..p)
                .map(|i| (0..p).map(|j| dot(&xn[i], &gx[j])).collect())
                .collect();
            let Some((mu, z)) = gen_eig(&kr, &gr) else {
                break;
            };
            // μ = 1/α; cel mai mare μ > 0 ↔ cel mai mic α > 0
            let mut lam = f64::INFINITY;
            let mut k_best = None;
            for (k, &m) in mu.iter().enumerate() {
                if m > 1e-12 && 1.0 / m < lam {
                    lam = 1.0 / m;
                    k_best = Some(k);
                }
            }
            // vectorii Ritz noi
            let mut xs: Vec<Vec<f64>> = (0..p)
                .map(|k| {
                    let mut v = vec![0.0; nb];
                    for i in 0..p {
                        let c = z[i][k];
                        for (vv, xx) in v.iter_mut().zip(&xn[i]) {
                            *vv += c * xx;
                        }
                    }
                    let n = v.iter().map(|a| a * a).sum::<f64>().sqrt().max(1e-300);
                    v.iter_mut().for_each(|a| *a /= n);
                    v
                })
                .collect();
            if let Some(k) = k_best {
                mode = xs[k].clone();
            }
            let conv = (lam - best).abs() <= 1e-4 * lam.abs().max(1e-9);
            best = lam;
            std::mem::swap(&mut x, &mut xs);
            if conv && lam.is_finite() {
                break;
            }
        }
        if !best.is_finite() || mode.is_empty() {
            return Some((f64::INFINITY, Vec::new()));
        }
        // forma: deplasările plăcilor, normalizate
        let mut full = mode;
        full.resize(nb + self.m, 0.0);
        let mut shape = self.node_disp(&full);
        let mx = shape
            .iter()
            .flatten()
            .map(|d| norm3(*d))
            .fold(0.0, f64::max)
            .max(1e-300);
        shape
            .iter_mut()
            .flatten()
            .for_each(|d| *d = scale3(*d, 1.0 / mx));
        Some((best, shape))
    }

    /// Tensiunile pe cele două fețe ale fiecărui triunghi, cu rigiditatea elastică (E·ε).
    fn face_stress(&self, sp: &AssemblySpec, pr: &Prepared, u: &[f64]) -> Vec<Vec<[[f64; 3]; 2]>> {
        let mut out = vec![Vec::new(); sp.plates.len()];
        for (pl, mesh) in self.meshes.iter().enumerate() {
            if self.off[pl] == NONE {
                continue;
            }
            let fr = &pr.frames[pl];
            let rmat = [fr.u, fr.v, fr.n];
            let t = sp.plates[pl].t;
            out[pl] = mesh
                .tris
                .iter()
                .map(|t3| {
                    let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
                    let mut ul = [0.0; 18];
                    for (k, &n) in t3.iter().enumerate() {
                        for blk in 0..2 {
                            let g: V3 =
                                std::array::from_fn(|c| u[self.off[pl] + 6 * n + 3 * blk + c]);
                            for (i, r) in rmat.iter().enumerate() {
                                ul[6 * k + 3 * blk + i] = dot3(*r, g);
                            }
                        }
                    }
                    shell_stress(p, t, &ul)
                })
                .collect();
        }
        out
    }

    /// Sudurile: efortul total pe fiecare sudură (copil → țintă) din forțele legăturilor FE,
    /// distribuit apoi pe cordoane ca un grup de suduri (liniar elastic, ca în calculul de
    /// mână EN 1993-1-8; vârfurile de la capetele unei legături rigide se redistribuie în
    /// realitate prin plasticizarea sudurii). Întoarce (copil, țintă, f_w,Ed max [N/mm],
    /// lungimea [mm], grupul preia tot efortul).
    pub fn weld_forces(&self, pr: &Prepared, u: &[f64]) -> Vec<(usize, usize, f64, f64, bool)> {
        let mut acc: Vec<(usize, usize, Wrench)> = Vec::new();
        for t in &self.ties {
            let g: Vec<f64> = t
                .rows
                .iter()
                .map(|row| {
                    row.iter()
                        .filter(|x| x.0 != NONE)
                        .map(|&(d, c)| c * u[d])
                        .sum()
                })
                .collect();
            let f: V3 = [-self.kp * g[0], -self.kp * g[1], -self.kp * g[2]];
            let mo: V3 = [-self.kr * g[3], -self.kr * g[4], -self.kr * g[5]];
            let mut w = Wrench::at(f, t.pos);
            w.m = add3(w.m, mo);
            match acc.iter_mut().find(|x| x.0 == t.child && x.1 == t.target) {
                Some(x) => x.2.add(w),
                None => acc.push((t.child, t.target, w)),
            }
        }
        let mut out = Vec::new();
        for (c, tg, w) in acc {
            let Some((_, wd)) = pr.welds[c].iter().find(|x| x.0 == tg) else {
                continue;
            };
            let pf = &pr.frames[tg];
            let fl = pf.comps(w.f);
            let ml = pf.comps(w.moment_about(pf.o));
            let (field, ok) = line_field(&wd.cordons, fl, ml);
            let mut fmax = 0.0f64;
            for l in &wd.cordons {
                for q in [l.a, l.b] {
                    fmax = fmax.max(norm3(field(q)));
                }
            }
            out.push((c, tg, fmax, wd.length, ok));
        }
        out
    }

    /// Deplasările (translațiile globale) nodurilor fiecărei plăci [mm] (goale pentru cele fixe).
    pub fn node_disp(&self, u: &[f64]) -> Vec<Vec<V3>> {
        self.meshes
            .iter()
            .enumerate()
            .map(|(pl, m)| {
                if self.off[pl] == NONE {
                    return Vec::new();
                }
                (0..m.nodes.len())
                    .map(|n| {
                        let b = self.off[pl] + 6 * n;
                        [u[b], u[b + 1], u[b + 2]]
                    })
                    .collect()
            })
            .collect()
    }

    /// Plăcile pentru desen: doar cele calculate (fără plăcile-rădăcină fixe).
    pub fn report_meshes(&self) -> Vec<PlateMesh> {
        self.meshes
            .iter()
            .enumerate()
            .map(|(i, m)| {
                if self.off[i] == NONE {
                    PlateMesh::default()
                } else {
                    m.clone()
                }
            })
            .collect()
    }

    /// Verificările oțelului din FE: tensiunea von Mises în fiecare placă (în afara zonelor
    /// găurilor) și sudurile din forțele legăturilor.
    /// Eroarea estimată a tensiunilor (Zienkiewicz–Zhu) pe fiecare placă, în afara găurilor,
    /// și von Mises maxim din tensiunile netezite (proiecția L², pe ambele fețe). Tensiunile
    /// elastice (E·ε), ca estimatorul să arate calitatea rețelei, nu curgerea.
    pub fn zz_plates(&self, sp: &AssemblySpec, pr: &Prepared, u: &[f64]) -> Vec<(f64, f64)> {
        let fs = self.face_stress(sp, pr, u);
        self.meshes
            .iter()
            .enumerate()
            .map(|(pl, mesh)| {
                if fs[pl].is_empty() {
                    return (0.0, 0.0);
                }
                let in_hole = |p: P2| {
                    self.holes[pl]
                        .iter()
                        .any(|(h, r)| (p[0] - h[0]).hypot(p[1] - h[1]) < *r)
                };
                let cen = |t3: &[usize; 3]| {
                    [
                        (mesh.nodes[t3[0]][0] + mesh.nodes[t3[1]][0] + mesh.nodes[t3[2]][0]) / 3.0,
                        (mesh.nodes[t3[0]][1] + mesh.nodes[t3[1]][1] + mesh.nodes[t3[2]][1]) / 3.0,
                    ]
                };
                let (mut e2, mut s2, mut vm) = (0.0f64, 0.0f64, 0.0f64);
                for face in 0..2 {
                    let el: Vec<[f64; 3]> = fs[pl].iter().map(|f| f[face]).collect();
                    let nod = l2_project(&mesh.nodes, &mesh.tris, &el);
                    let z = zz_estimate(&mesh.nodes, &mesh.tris, &el, &nod);
                    for (k, t3) in mesh.tris.iter().enumerate() {
                        if !in_hole(cen(t3)) {
                            e2 += z.per_element[k].powi(2);
                            s2 += z.norm_element[k].powi(2);
                        }
                    }
                    for (p, sn) in mesh.nodes.iter().zip(&nod) {
                        if !in_hole(*p) {
                            vm = vm.max(von_mises(*sn));
                        }
                    }
                }
                (if s2 > 0.0 { (e2 / s2).sqrt() } else { 0.0 }, vm)
            })
            .collect()
    }

    pub fn steel_checks(
        &self,
        sp: &AssemblySpec,
        pr: &Prepared,
        u: &[f64],
    ) -> (Vec<CheckResult>, Vec<Vec<f64>>) {
        let fyd = sp.f_y / GAMMA_M0;
        let vm = self.stresses(sp, pr, u);
        let st = self.plastic_state(sp, pr, u);
        let zz = self.zz_plates(sp, pr, u);
        let mut ch = Vec::new();
        for &pl in &pr.order {
            if vm[pl].is_empty() {
                continue;
            }
            let mesh = &self.meshes[pl];
            let (mut best, mut phi, mut eps) = (0.0f64, 0.0f64, 0.0f64);
            let mut yielded = false;
            for (ti, t3) in mesh.tris.iter().enumerate() {
                let c = [
                    (mesh.nodes[t3[0]][0] + mesh.nodes[t3[1]][0] + mesh.nodes[t3[2]][0]) / 3.0,
                    (mesh.nodes[t3[0]][1] + mesh.nodes[t3[1]][1] + mesh.nodes[t3[2]][1]) / 3.0,
                ];
                yielded |= self.ef[pl][ti] < 1.0;
                if self.holes[pl]
                    .iter()
                    .any(|(h, r)| (c[0] - h[0]).hypot(c[1] - h[1]) < *r)
                {
                    continue;
                }
                best = best.max(vm[pl][ti]);
                phi = phi.max(st[pl][ti].0);
                eps = eps.max(st[pl][ti].1);
            }
            let name = &sp.plates[pl].name;
            if sp.plate_plastic {
                ch.push(CheckResult::new_or_zero(
                    "EN 1993-1-1 6.2.1, 6.2.9 (Ilyushin)",
                    format!("{name}: secțiunea plăcii, membrană + încovoiere (FE shell, elastic-plastic)"),
                    // după curgere φ rămâne ≈ 1: placa e plastificată local, deformația decide
                    if yielded && phi <= 1.05 { phi.min(1.0) } else { phi },
                    vec![
                        v("φ = n² + |m|", phi, "-"),
                        v("σ_vm,max", best, "N/mm²"),
                        v("fy/γM0", fyd, "N/mm²"),
                        v("t", sp.plates[pl].t, "mm"),
                        v("ochi", mesh.h, "mm"),
                        v("eroare ZZ (elastic)", 100.0 * zz[pl].0, "%"),
                    ],
                ));
                if yielded {
                    ch.push(CheckResult::new_or_zero(
                        "EN 1993-1-5 C.8 (1)",
                        format!("{name}: deformația plastică (FE shell)"),
                        ratio(eps, EPS_PL_LIM),
                        vec![
                            v("ε_pl,max", eps * 100.0, "%"),
                            v("ε_lim", EPS_PL_LIM * 100.0, "%"),
                        ],
                    ));
                }
            } else {
                ch.push(CheckResult::new_or_zero(
                    "EN 1993-1-1 6.2.1 (6.1)",
                    format!("{name}: tensiunea von Mises (element finit shell, elastic)"),
                    ratio(best, fyd),
                    vec![
                        v("σ_vm,max", best, "N/mm²"),
                        v("fy/γM0", fyd, "N/mm²"),
                        v("t", sp.plates[pl].t, "mm"),
                        v("ochi", mesh.h, "mm"),
                        v("σ_vm netezit", zz[pl].1, "N/mm²"),
                        v("eroare ZZ", 100.0 * zz[pl].0, "%"),
                    ],
                ));
            }
        }
        for (c, t, fw, len, ok) in self.weld_forces(pr, u) {
            let pc = &sp.plates[c];
            let fwr = fillet_rd(pc.weld_a, sp.f_u);
            let lap = pr.welds[c].iter().any(|(tt, w)| *tt == t && w.lap);
            ch.push(CheckResult::new_or_zero(
                "EN 1993-1-8 4.5.3.3",
                format!(
                    "Sudura {} pe {} ({}, efort din FE)",
                    pc.name,
                    sp.plates[t].name,
                    if lap {
                        "de jur împrejur"
                    } else {
                        "pe ambele fețe"
                    }
                ),
                if ok { ratio(fw, fwr) } else { f64::INFINITY },
                vec![
                    v("L", len, "mm"),
                    v("a", pc.weld_a, "mm"),
                    v("f_w,Ed", fw, "N/mm"),
                    v("F_w,Rd", fwr, "N/mm"),
                ],
            ));
        }
        (ch, vm)
    }

    /// Betonul și ancorele plăcii de bază din FE.
    pub fn base_checks(
        &self,
        sp: &AssemblySpec,
        pr: &Prepared,
        a: &Anchors,
        qi: &[f64],
        conc_on: &[bool],
        anch_on: &[bool],
    ) -> (Vec<CheckResult>, Vec<(P2, f64)>) {
        let i = sp.anchor_plate;
        let f = &pr.frames[i];
        let mut ch = Vec::new();
        let fjd = f_jd(a.f_ck);
        let mut sigma_max = 0.0f64;
        let mut c_force = 0.0;
        let mut a_c = 0.0;
        let mut pts = Vec::new();
        for (k, &(iface, n, kc, ar)) in self.conc.iter().enumerate() {
            let y = qi[iface];
            let s = if conc_on[k] && y < 0.0 {
                -y * kc / ar
            } else {
                0.0
            };
            if s > 0.0 {
                a_c += ar;
            }
            sigma_max = sigma_max.max(s);
            c_force += s * ar;
            pts.push((self.meshes[i].nodes[n], (s * 100.0).round() / 100.0));
        }
        if c_force > 0.0 {
            ch.push(CheckResult::new_or_zero(
                "EN 1993-1-8 6.2.5",
                "Strivirea betonului sub placă (presiunea maximă, FE elastic)",
                ratio(sigma_max, fjd),
                vec![
                    v("C", c_force / 1000.0, "kN"),
                    v("A_c", a_c, "mm²"),
                    v("σ_max", sigma_max, "N/mm²"),
                    v("fjd", fjd, "N/mm²"),
                ],
            ));
        }
        let mut tensions = Vec::new();
        let mut shears: Vec<[f64; 2]> = Vec::new();
        for (j, &iface) in self.anch.iter().enumerate() {
            let ug = [qi[iface], qi[iface + 1], qi[iface + 2]];
            let l = f.comps(ug);
            let t = if anch_on[j] && l[2] > 0.0 {
                self.ka * l[2]
            } else {
                0.0
            };
            tensions.push(t / 1000.0);
            shears.push([self.ks * l[0] / 1000.0, self.ks * l[1] / 1000.0]);
        }
        let shear = [
            shears.iter().map(|s| s[0]).sum::<f64>(),
            shears.iter().map(|s| s[1]).sum::<f64>(),
        ];
        let (n_rd, v_rd, _) = a.rd();
        match &a.design {
            Some(d) => {
                let r = check_group(
                    &a.positions,
                    a.d,
                    d,
                    a.f_ck,
                    &a.concrete,
                    &GroupLoad {
                        tensions: tensions.clone(),
                        shear,
                    },
                );
                ch.extend(r.checks);
            }
            None => {
                let mut worst = (0.0f64, 0.0, 0.0);
                for (t, s) in tensions.iter().zip(&shears) {
                    let vs = s[0].hypot(s[1]);
                    let u = crate::steel::anchor_interaction(*t, n_rd, vs, v_rd);
                    if u >= worst.0 {
                        worst = (u, *t, vs);
                    }
                }
                ch.push(CheckResult::new_or_zero(
                    "SR EN 1992-4 (7.55)",
                    format!("Ancora cea mai solicitată ({})", a.label),
                    worst.0,
                    vec![
                        v("N_Ed", worst.1, "kN"),
                        v("N_Rd", n_rd, "kN"),
                        v("V_Ed", worst.2, "kN"),
                        v("V_Rd", v_rd, "kN"),
                    ],
                ));
            }
        }
        (ch, pts)
    }
}

/// Câte ipoteze (cele mai solicitate în plăci) primesc analiza de flambaj.
pub(super) const BUCKLE_CASES: usize = 3;

/// Factorul de reducere χ (EN 1993-1-1 6.3.1.2, curba c, α = 0,49) pentru zvelteţea λ̄.
pub(super) fn chi_c(lam: f64) -> f64 {
    if lam <= 0.2 {
        return 1.0;
    }
    let ph = 0.5 * (1.0 + 0.49 * (lam - 0.2) + lam * lam);
    (1.0 / (ph + (ph * ph - lam * lam).max(0.0).sqrt())).min(1.0)
}

/// Flambajul local pe cele mai solicitate ipoteze: α_cr din LBA, α_ult = 1/√φ_max (secțiunea
/// plăcii, în afara găurilor), λ̄ = √(α_ult/α_cr), χ pe curba c; utilizarea = 1/(χ·α_ult).
pub(super) fn buckling_cases(
    sp: &AssemblySpec,
    pr: &Prepared,
    el: &ShellModel,
    out: &mut [AsmCaseResult],
    notes: &mut Vec<String>,
) {
    let phi_of = |m: &ShellModel, u: &[f64]| -> f64 {
        let st = m.plastic_state(sp, pr, u);
        let mut best = 0.0f64;
        for (pl, mesh) in m.meshes.iter().enumerate() {
            for (ti, t3) in mesh.tris.iter().enumerate() {
                let cx = (mesh.nodes[t3[0]][0] + mesh.nodes[t3[1]][0] + mesh.nodes[t3[2]][0]) / 3.0;
                let cy = (mesh.nodes[t3[0]][1] + mesh.nodes[t3[1]][1] + mesh.nodes[t3[2]][1]) / 3.0;
                if m.holes[pl]
                    .iter()
                    .any(|(h, r)| (cx - h[0]).hypot(cy - h[1]) < *r)
                {
                    continue;
                }
                if let Some(s) = st.get(pl).and_then(|v| v.get(ti)) {
                    best = best.max(s.0);
                }
            }
        }
        best
    };
    let mut rank: Vec<(usize, f64)> = out
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.fe_u.is_empty() && !r.mechanism)
        .map(|(i, r)| {
            let m_own;
            let m = if r.fe_ef.is_empty() {
                el
            } else {
                match ShellModel::build_with(sp, pr, &contact_points(sp, pr), Some(&r.fe_ef)) {
                    Ok(x) => {
                        m_own = x;
                        &m_own
                    }
                    Err(_) => el,
                }
            };
            (i, phi_of(m, &r.fe_u))
        })
        .collect();
    rank.sort_by(|a, b| b.1.total_cmp(&a.1));
    // + ipoteza determinantă (cea afișată implicit), dacă nu e deja printre ele
    // aceeași regulă ca în raport: prima ipoteză cu utilizarea maximă
    let mut gov: Option<usize> = None;
    for (i, r) in out.iter().enumerate() {
        if gov.is_none_or(|g| r.utilization > out[g].utilization) {
            gov = Some(i);
        }
    }
    let mut pick: Vec<(usize, f64)> = rank.iter().take(BUCKLE_CASES).copied().collect();
    if let Some(g) = gov {
        if !pick.iter().any(|p| p.0 == g) {
            if let Some(&x) = rank.iter().find(|p| p.0 == g) {
                pick.push(x);
            }
        }
    }
    let cps = contact_points(sp, pr);
    for &(i, phi) in &pick {
        let r = &mut out[i];
        let own;
        let m = if r.fe_ef.is_empty() {
            el
        } else {
            match ShellModel::build_with(sp, pr, &cps, Some(&r.fe_ef)) {
                Ok(x) => {
                    own = x;
                    &own
                }
                Err(_) => continue,
            }
        };
        let Some((acr, shape)) = m.buckling(sp, pr, &r.fe_u) else {
            continue;
        };
        let a_ult = if phi > 1e-12 {
            1.0 / phi.sqrt()
        } else {
            f64::INFINITY
        };
        let (lam, chi, u) = if acr.is_finite() && a_ult.is_finite() {
            let lam = (a_ult / acr).sqrt();
            let chi = chi_c(lam);
            (lam, chi, 1.0 / (chi * a_ult))
        } else {
            (0.0, 1.0, if a_ult.is_finite() { 1.0 / a_ult } else { 0.0 })
        };
        let ch = CheckResult::new_or_zero(
            "EN 1993-1-1 5.2.1, 6.3.1.2 (curba c) · EN 1993-1-5 Anexa C",
            "Flambajul local al plăcilor (analiză liniară de flambaj pe FE shell)",
            u,
            vec![
                v("α_cr", if acr.is_finite() { acr } else { 1e9 }, "-"),
                v("α_ult", if a_ult.is_finite() { a_ult } else { 1e9 }, "-"),
                v("λ̄", lam, "-"),
                v("χ", chi, "-"),
            ],
        );
        r.utilization = r.utilization.max(u);
        match r.groups.iter_mut().find(|g| g.0 == "Plăcile și sudurile") {
            Some(g) => g.1.push(ch),
            None => r.groups.push(("Plăcile și sudurile".into(), vec![ch])),
        }
        r.alpha_cr = Some(acr);
        r.plate_buckle = shape;
    }
    if !rank.is_empty() {
        notes.push(format!(
            "Flambajul local al plăcilor: analiză liniară de flambaj (LBA) pe modelul shell, cu tijele, ancorele și contactele ținute pe loc, pentru cele mai solicitate {} ipoteze (și cea determinantă); α_ult = 1/√φ, λ̄ = √(α_ult/α_cr), χ pe curba c (α = 0,49). La α_cr ≥ 25 flambajul practic nu contează.",
            BUCKLE_CASES.min(rank.len())
        ));
    }
}

/// Problema generalizată mică A·z = (1/μ)·B·z, A simetrică pozitiv definită: întoarce μ și
/// vectorii z (pe coloane), din Cholesky A = L·Lᵀ și Jacobi pe L⁻¹·B·L⁻ᵀ.
fn gen_eig(a: &[Vec<f64>], b: &[Vec<f64>]) -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let s: f64 = a[i][j] - (0..j).map(|k| l[i][k] * l[j][k]).sum::<f64>();
            if i == j {
                if s <= 0.0 {
                    return None;
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    // L⁻¹ (inferior)
    let mut li = vec![vec![0.0; n]; n];
    for c in 0..n {
        for i in 0..n {
            let mut s = if i == c { 1.0 } else { 0.0 };
            for k in 0..i {
                s -= l[i][k] * li[k][c];
            }
            li[i][c] = s / l[i][i];
        }
    }
    // C = L⁻¹·B·L⁻ᵀ
    let mut c = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            let mut s = 0.0;
            for k in 0..n {
                for m in 0..n {
                    s += li[i][k] * 0.5 * (b[k][m] + b[m][k]) * li[j][m];
                }
            }
            c[i][j] = s;
        }
    }
    // Jacobi
    let mut v = vec![vec![0.0; n]; n];
    for (i, r) in v.iter_mut().enumerate() {
        r[i] = 1.0;
    }
    for _ in 0..100 {
        let mut off = 0.0;
        for i in 0..n {
            for j in i + 1..n {
                off += c[i][j] * c[i][j];
            }
        }
        if off < 1e-24 {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if c[p][q].abs() < 1e-300 {
                    continue;
                }
                let th = 0.5 * (2.0 * c[p][q]).atan2(c[q][q] - c[p][p]);
                let (s, co) = th.sin_cos();
                for k in 0..n {
                    let (ckp, ckq) = (c[k][p], c[k][q]);
                    c[k][p] = co * ckp - s * ckq;
                    c[k][q] = s * ckp + co * ckq;
                }
                for k in 0..n {
                    let (cpk, cqk) = (c[p][k], c[q][k]);
                    c[p][k] = co * cpk - s * cqk;
                    c[q][k] = s * cpk + co * cqk;
                }
                for k in 0..n {
                    let (vkp, vkq) = (v[k][p], v[k][q]);
                    v[k][p] = co * vkp - s * vkq;
                    v[k][q] = s * vkp + co * vkq;
                }
            }
        }
    }
    let mu: Vec<f64> = (0..n).map(|i| c[i][i]).collect();
    // z = L⁻ᵀ·v
    let mut z = vec![vec![0.0; n]; n];
    for i in 0..n {
        for k in 0..n {
            z[i][k] = (0..n).map(|m| li[m][i] * v[m][k]).sum();
        }
    }
    Some((mu, z))
}

/// Iterația plastică a unei ipoteze (metoda secantei, oțel elastic-perfect plastic): triunghiurile
/// cu φ > 1 își scad rigiditatea până când φ ≈ 1; rețeaua se recondensează și ipoteza se reface.
/// Zonele găurilor (inelele rigide ale tijelor concentrează artificial tensiunile) curg și ele,
/// dar nu decid convergența și nici colapsul.
pub(super) fn plastic_case(
    sp: &AssemblySpec,
    pr: &Prepared,
    c: &AsmCase,
    mut r: AsmCaseResult,
    notes: &mut Vec<String>,
) -> AsmCaseResult {
    const TOL: f64 = 0.04;
    const MAX_IT: usize = 25;
    let Some(elastic) = pr.shell.as_ref() else {
        return r;
    };
    if r.fe_u.is_empty() {
        return r;
    }
    let st0 = elastic.plastic_state(sp, pr, &r.fe_u);
    if !st0.iter().flatten().any(|s| s.0 > 1.0 + TOL) {
        return r;
    }
    // triunghiurile din afara găurilor
    let free: Vec<Vec<bool>> = elastic
        .meshes
        .iter()
        .enumerate()
        .map(|(pl, mesh)| {
            mesh.tris
                .iter()
                .map(|t3| {
                    let cx =
                        (mesh.nodes[t3[0]][0] + mesh.nodes[t3[1]][0] + mesh.nodes[t3[2]][0]) / 3.0;
                    let cy =
                        (mesh.nodes[t3[0]][1] + mesh.nodes[t3[1]][1] + mesh.nodes[t3[2]][1]) / 3.0;
                    !elastic.holes[pl]
                        .iter()
                        .any(|(h, rr)| (cx - h[0]).hypot(cy - h[1]) < *rr)
                })
                .collect()
        })
        .collect();
    let cps = contact_points(sp, pr);
    let mut ef = elastic.ef.clone();
    let mut st = st0;
    let mut converged = false;
    for _ in 0..MAX_IT {
        let mut done = true;
        for (pl, v) in st.iter().enumerate() {
            for (ti, &(phi, _)) in v.iter().enumerate() {
                let f = ef[pl][ti];
                if free[pl][ti] && (phi > 1.0 + TOL || (f < 1.0 && phi < 1.0 - TOL)) {
                    done = false;
                }
                if phi > 1.0 || f < 1.0 {
                    ef[pl][ti] = (f / phi.max(1e-6).powf(0.6)).clamp(1e-3, 1.0);
                }
            }
        }
        if done {
            converged = true;
            break;
        }
        let m = match ShellModel::build_with(sp, pr, &cps, Some(&ef)) {
            Ok(m) => m,
            Err(e) => {
                notes.push(format!("Iterația plastică a plăcilor s-a oprit: {e}"));
                break;
            }
        };
        r = run_case_with(sp, pr, Some(&m), c, notes);
        r.fe_ef = ef.clone();
        if r.mechanism || r.fe_u.is_empty() {
            // mecanism din tije / reazeme: rezultatul ipotezei îl spune deja
            return r;
        }
        st = m.plastic_state(sp, pr, &r.fe_u);
    }
    if !converged {
        // colaps: în afara găurilor, curgerea a mers până la rigiditate ~0 sau deformații uriașe
        let collapse = st.iter().enumerate().any(|(pl, v)| {
            v.iter()
                .enumerate()
                .any(|(ti, s)| free[pl][ti] && (ef[pl][ti] <= 2e-3 || s.1 > 10.0 * EPS_PL_LIM))
        });
        if collapse {
            r.mechanism = true;
            r.utilization = f64::INFINITY;
            notes.push(format!(
                "{}: plăcile nu mai preiau încărcarea (curgere întinsă, mecanism plastic).",
                c.name
            ));
        } else {
            notes.push(format!(
                "{}: iterația plastică a plăcilor nu a convergit complet ({MAX_IT} pași); rezultatul e aproximativ.",
                c.name
            ));
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::super::tests::u_shoe;
    use super::*;

    fn case(f: AsmForces) -> AsmCase {
        AsmCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: vec![f],
        }
    }

    fn val(c: &CheckResult, s: &str) -> f64 {
        c.values.iter().find(|x| x.symbol == s).unwrap().value
    }

    /// Cu placa de bază fixă, FE dă aceleași forțe în tije ca modelul rigid (plăcile laterale
    /// sunt rigide în planul lor), iar sudurile și tensiunile sunt de ordinul celor analitice.
    #[test]
    fn fe_u_shoe_matches_rigid_model() {
        let f = AsmForces {
            n: 10.0,
            v: 4.0,
            ..Default::default()
        };
        let rigid = check_assembly(&u_shoe(), &[case(f)]);
        let mut s = u_shoe();
        s.fe = true;
        let t0 = std::time::Instant::now();
        let r = check_assembly(&s, &[case(f)]);
        let dt = t0.elapsed();
        assert!(
            r.notes.iter().all(|n| !n.contains("nu s-au putut")),
            "{:?}",
            r.notes
        );
        let c = &r.cases[0];
        assert!(c.converged && !c.mechanism, "{c:?}");
        let a: f64 = rigid.cases[0].fasteners.iter().map(|f| f.f_lat).sum();
        let b: f64 = c.fasteners.iter().map(|f| f.f_lat).sum();
        assert!((a - b).abs() < 0.05 * a, "rigid {a} FE {b}");
        assert_eq!(c.plate_vm.len(), 3);
        assert!(!c.plate_vm[1].is_empty() && c.plate_vm[0].is_empty());
        let all: Vec<&CheckResult> = c.groups.iter().flat_map(|g| g.1.iter()).collect();
        for x in &all {
            eprintln!(
                "{} {:.3} {:?}",
                x.title,
                x.utilization,
                x.values
                    .iter()
                    .map(|v| (v.symbol.clone(), v.value))
                    .collect::<Vec<_>>()
            );
        }
        let rw: Vec<f64> = rigid.cases[0]
            .groups
            .iter()
            .flat_map(|g| g.1.iter())
            .filter(|x| x.title.starts_with("Sudura"))
            .map(|x| val(x, "f_w,Ed"))
            .collect();
        let fw: Vec<f64> = all
            .iter()
            .filter(|x| x.title.starts_with("Sudura"))
            .map(|x| val(x, "f_w,Ed"))
            .collect();
        assert_eq!(fw.len(), 2);
        eprintln!("sudura rigid {rw:?} FE {fw:?}, timp {dt:?}");
        for w in &fw {
            assert!(*w > 0.7 * rw[0] && *w < 2.5 * rw[0], "{w} vs {:?}", rw);
        }
    }

    /// Plăcile laterale ca console în planul lor: momentul M în jurul lui y se împarte pe două
    /// plăci; la sudură σ ≈ (M/2)/(t·L²/6).
    #[test]
    fn fe_side_plates_in_plane_bending() {
        let mut s = u_shoe();
        s.fe = true;
        s.contacts.clear();
        let r = check_assembly(
            &s,
            &[case(AsmForces {
                m: 1.0,
                ..Default::default()
            })],
        );
        let c = &r.cases[0];
        assert!(c.converged && !c.mechanism, "{c:?}");
        let all: Vec<&CheckResult> = c.groups.iter().flat_map(|g| g.1.iter()).collect();
        let x = all
            .iter()
            .find(|x| x.title.starts_with("Laterala 1: secțiunea"))
            .unwrap();
        let s_ref = 0.5e6 / (10.0 * 160.0 * 160.0 / 6.0);
        let s_fe = val(x, "σ_vm,max");
        assert!(
            s_fe > 0.9 * s_ref && s_fe < 1.6 * s_ref,
            "{s_fe} vs {s_ref}"
        );
    }

    /// Estimatorul ZZ apare în verificarea plăcii; rafinarea adaptivă îl coboară și păstrează
    /// tensiunea de încovoiere a lateralei.
    #[test]
    fn fe_adaptive_refinement_lowers_zz() {
        let run = |adaptive: bool| {
            let mut s = u_shoe();
            s.fe = true;
            s.plate_plastic = false;
            s.plate_buckling = false;
            s.fe_adaptive = adaptive;
            s.contacts.clear();
            let r = check_assembly(
                &s,
                &[case(AsmForces {
                    m: 1.0,
                    ..Default::default()
                })],
            );
            let c = r.cases[0].clone();
            assert!(c.converged && !c.mechanism, "{c:?}");
            let x = c
                .groups
                .iter()
                .flat_map(|g| g.1.iter())
                .find(|x| x.title.starts_with("Laterala 1:") && x.title.contains("von Mises"))
                .unwrap()
                .clone();
            (
                val(&x, "eroare ZZ"),
                val(&x, "σ_vm,max"),
                val(&x, "ochi"),
                r.notes.clone(),
            )
        };
        let (z0, s0, h0, _) = run(false);
        let (z1, s1, h1, notes) = run(true);
        eprintln!("ZZ {z0:.1}% → {z1:.1}%, σ {s0:.1} → {s1:.1}, ochi {h0} → {h1}");
        assert!(z0 > 0.0);
        if z0 > 100.0 * ZZ_TARGET {
            assert!(h1 < h0 && z1 < z0, "{notes:?}");
            assert!(notes.iter().any(|n| n.contains("Rafinare adaptivă")));
        }
        let s_ref = 0.5e6 / (10.0 * 160.0 * 160.0 / 6.0);
        assert!(s1 > 0.9 * s_ref && s1 < 1.6 * s_ref, "{s1} vs {s_ref}");
    }

    /// Placă de bază pe beton cu ancore, la smulgere: ancorele preiau toată întinderea, iar
    /// placa se încovoaie (tensiuni de încovoiere în placa de bază).
    #[test]
    fn fe_base_plate_uplift() {
        let mut s = u_shoe();
        s.fe = true;
        s.anchors = Some(Anchors {
            label: "M16".into(),
            d: 16.0,
            positions: vec![
                [-120.0, -70.0],
                [120.0, -70.0],
                [120.0, 70.0],
                [-120.0, 70.0],
            ],
            n_rd: 20.0,
            v_rd: 15.0,
            f_ck: 25.0,
            design: None,
            concrete: Default::default(),
        });
        let t0 = std::time::Instant::now();
        let r = check_assembly(
            &s,
            &[case(AsmForces {
                n: 20.0,
                ..Default::default()
            })],
        );
        eprintln!("timp {:?}", t0.elapsed());
        let c = &r.cases[0];
        assert!(c.converged && !c.mechanism, "{c:?}");
        let all: Vec<&CheckResult> = c.groups.iter().flat_map(|g| g.1.iter()).collect();
        for x in &all {
            eprintln!(
                "{} {:.3} {:?}",
                x.title,
                x.utilization,
                x.values
                    .iter()
                    .map(|v| (v.symbol.clone(), v.value))
                    .collect::<Vec<_>>()
            );
        }
        let anc = all.iter().find(|x| x.title.starts_with("Ancora")).unwrap();
        // 4 ancore, simetric: 5 kN fiecare (+ efectul de pârghie: ≥ 5)
        let n = val(anc, "N_Ed");
        assert!((4.9..8.0).contains(&n), "{n}");
        let base = all
            .iter()
            .find(|x| x.title.starts_with("Placa de bază: secțiunea"))
            .unwrap();
        assert!(val(base, "σ_vm,max") > 5.0);
    }

    /// Plasticitatea: momentul peste cel elastic al plăcilor laterale (în planul lor) se
    /// preia prin curgere (până la ~1,5·M_el), cu deformație plastică mică.
    #[test]
    fn fe_side_plates_yield_in_plane() {
        let mut s = u_shoe();
        s.fe = true;
        s.fe_timber = false;
        s.contacts.clear();
        for g in s.groups.iter_mut() {
            g.fastener.d = 24.0; // tije tari: cedează placa, nu tijele
        }
        let run = |m: f64| {
            let r = check_assembly(
                &s,
                &[case(AsmForces {
                    m,
                    ..Default::default()
                })],
            );
            let c = r.cases[0].clone();
            let all: Vec<CheckResult> = c.groups.iter().flat_map(|g| g.1.clone()).collect();
            let phi = all
                .iter()
                .filter(|x| x.title.contains("secțiunea plăcii"))
                .map(|x| val(x, "φ = n² + |m|"))
                .fold(0.0, f64::max);
            let eps = all
                .iter()
                .filter(|x| x.title.contains("deformația plastică"))
                .map(|x| val(x, "ε_pl,max"))
                .fold(0.0, f64::max);
            eprintln!(
                "M {m}: φ {phi:.3} ε {eps:.3}% mech {} {:?}",
                c.mechanism,
                r.notes
                    .iter()
                    .filter(|n| n.contains("plast"))
                    .collect::<Vec<_>>()
            );
            (phi, eps, c.mechanism)
        };
        let (p1, e1, m1) = run(5.0);
        assert!(p1 < 1.0 && e1 == 0.0 && !m1);
        let (p2, e2, m2) = run(25.0);
        assert!(!m2 && p2 <= 1.05 && e2 > 0.0 && e2 < 5.0, "{p2} {e2}");
        let (_, _, m3) = run(34.0);
        assert!(m3, "peste M_pl ≈ 30 kNm placa trebuie să cedeze");
    }

    /// Flambajul: plăcile laterale subțiri (4 mm) comprimate prin tije la 280 mm deasupra
    /// sudurii: stâlp încastrat jos, articulat la tije → P_cr ≈ 2,046·π²·EI/L² pe placă
    /// (≈ 92 kN pe două plăci, ceva mai mult ca placă lată).
    #[test]
    fn fe_thin_side_plates_buckle() {
        let mut s = u_shoe();
        s.fe = true;
        s.fe_timber = false;
        s.contacts.clear();
        for p in s.plates.iter_mut().skip(1) {
            p.t = 4.0;
            p.outline = vec![[0.0, 0.0], [160.0, 0.0], [160.0, 300.0], [0.0, 300.0]];
            p.origin[1] = p.origin[1].signum() * 52.0;
        }
        s.groups[0].points = vec![[40.0, 280.0], [120.0, 280.0]];
        let r = check_assembly(
            &s,
            &[case(AsmForces {
                n: -10.0,
                ..Default::default()
            })],
        );
        let c = &r.cases[0];
        let acr = c.alpha_cr.expect("flambaj calculat");
        eprintln!("α_cr {acr} → P_cr {} kN", 10.0 * acr);
        let p_cr = 10.0 * acr;
        assert!((80.0..125.0).contains(&p_cr), "{p_cr}");
        assert!(!c.plate_buckle.is_empty());
        let all: Vec<&CheckResult> = c.groups.iter().flat_map(|g| g.1.iter()).collect();
        assert!(all.iter().any(|x| x.title.starts_with("Flambajul local")));
    }
}
