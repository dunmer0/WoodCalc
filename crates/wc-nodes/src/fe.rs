//! Placa metalică în elemente finite: triunghiuri cu deformație constantă (CST) în stare plană
//! de tensiune, pe o rețea regulată în interiorul conturului.
//!
//! Placa intră în rezolvitorul nodului ca un corp ([`Body`]) cu gradele de libertate în punctele
//! de prindere ale tijelor: fiecare tijă se leagă de un punct „master” unit prin arce rigide de
//! nodurile rețelei din jurul găurii (păianjen); restul nodurilor plăcii se condensează static.
//! Așa iterațiile plastice pe tije rămân ieftine, iar tensiunile din placă se refac la final.
#![allow(clippy::needless_range_loop)]

use serde::{Deserialize, Serialize};

use crate::body::{Body, PointMap};
use crate::geometry::{inside, P2};

pub const E_STEEL: f64 = 210_000.0;
pub const NU_STEEL: f64 = 0.3;

/// Rețeaua plăcii (pentru desen): nodurile și triunghiurile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PlateMesh {
    pub nodes: Vec<P2>,
    pub tris: Vec<[usize; 3]>,
    /// Latura ochiului [mm]
    pub h: f64,
}

/// Rețea regulată (pătrate împărțite în două triunghiuri) în interiorul poligonului; se păstrează
/// pătratele cu centrul în interior (contur în trepte de mărimea ochiului).
pub fn mesh_polygon(outline: &[P2], h: f64) -> PlateMesh {
    if outline.len() < 3 || h <= 0.0 {
        return PlateMesh::default();
    }
    let x0 = outline.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let x1 = outline
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let y0 = outline.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let y1 = outline
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let nx = ((x1 - x0) / h).ceil().max(1.0) as usize;
    let ny = ((y1 - y0) / h).ceil().max(1.0) as usize;
    let hx = (x1 - x0) / nx as f64;
    let hy = (y1 - y0) / ny as f64;
    let mut id = vec![usize::MAX; (nx + 1) * (ny + 1)];
    let mut nodes = Vec::new();
    let mut tris = Vec::new();
    let gid = |i: usize, j: usize| j * (nx + 1) + i;
    // celulele păstrate
    let mut keep = vec![false; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            // celula atinsă de contur (centrul sau un colț înăuntru): nodurile din afară se mută
            // apoi pe contur, deci marginea iese dreaptă, nu în trepte
            let c = [x0 + (i as f64 + 0.5) * hx, y0 + (j as f64 + 0.5) * hy];
            let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            keep[j * nx + i] = inside(outline, c)
                || corners.iter().any(|&(a, b)| {
                    let q = [x0 + (i as f64 + a) * hx, y0 + (j as f64 + b) * hy];
                    inside(outline, q) && edge_gap(outline, q) > 0.05 * hx.min(hy)
                });
        }
    }
    // numerotarea nodurilor pe rânduri (bandă îngustă)
    for j in 0..=ny {
        for i in 0..=nx {
            let used = [
                (i, j),
                (i.wrapping_sub(1), j),
                (i, j.wrapping_sub(1)),
                (i.wrapping_sub(1), j.wrapping_sub(1)),
            ]
            .iter()
            .any(|&(ci, cj)| ci < nx && cj < ny && keep[cj * nx + ci]);
            if used {
                id[gid(i, j)] = nodes.len();
                nodes.push([x0 + i as f64 * hx, y0 + j as f64 * hy]);
            }
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            if !keep[j * nx + i] {
                continue;
            }
            let a = id[gid(i, j)];
            let b = id[gid(i + 1, j)];
            let c = id[gid(i + 1, j + 1)];
            let d = id[gid(i, j + 1)];
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    snap_to_outline(outline, &mut nodes, &mut tris, hx.min(hy));
    PlateMesh {
        nodes,
        tris,
        h: hx.max(hy),
    }
}

/// Distanța de la punct la cel mai apropiat segment al conturului.
fn edge_gap(outline: &[P2], p: P2) -> f64 {
    let n = outline.len();
    (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a[0] + t * d[0] - p[0]).hypot(a[1] + t * d[1] - p[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// Nodurile din afara conturului (rețeaua în trepte) se mută pe cel mai apropiat punct al
/// conturului, ca marginile oblice să fie drepte; triunghiurile turtite sau întoarse se scot,
/// iar nodurile rămase fără triunghi se renumerotează.
fn snap_to_outline(outline: &[P2], nodes: &mut Vec<P2>, tris: &mut Vec<[usize; 3]>, h: f64) {
    let n = outline.len();
    let closest = |p: P2| -> P2 {
        let mut best = (f64::INFINITY, p);
        for i in 0..n {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [a[0] + t * d[0], a[1] + t * d[1]];
            let dist = (q[0] - p[0]).hypot(q[1] - p[1]);
            if dist < best.0 {
                best = (dist, q);
            }
        }
        best.1
    };
    let mut moved = false;
    for p in nodes.iter_mut() {
        if !inside(outline, *p) {
            let q = closest(*p);
            if (q[0] - p[0]).hypot(q[1] - p[1]) > 1e-9 {
                *p = q;
                moved = true;
            }
        }
    }
    if !moved {
        return;
    }
    let signed = |t: &[usize; 3]| {
        let [a, b, c] = [nodes[t[0]], nodes[t[1]], nodes[t[2]]];
        ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) / 2.0
    };
    tris.retain(|t| signed(t) > 0.08 * h * h);
    let mut used = vec![usize::MAX; nodes.len()];
    let mut out = Vec::new();
    for t in tris.iter_mut() {
        for k in t.iter_mut() {
            if used[*k] == usize::MAX {
                used[*k] = out.len();
                out.push(nodes[*k]);
            }
            *k = used[*k];
        }
    }
    *nodes = out;
}

/// Matricea B (3×6) și aria unui triunghi CST.
fn cst_b(p: [P2; 3]) -> ([[f64; 6]; 3], f64) {
    let [a, b, c] = p;
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    let area = det / 2.0;
    let by = [b[1] - c[1], c[1] - a[1], a[1] - b[1]];
    let cx = [c[0] - b[0], a[0] - c[0], b[0] - a[0]];
    let mut bm = [[0.0; 6]; 3];
    for k in 0..3 {
        bm[0][2 * k] = by[k] / det;
        bm[1][2 * k + 1] = cx[k] / det;
        bm[2][2 * k] = cx[k] / det;
        bm[2][2 * k + 1] = by[k] / det;
    }
    (bm, area)
}

fn d_matrix() -> [[f64; 3]; 3] {
    let c = E_STEEL / (1.0 - NU_STEEL * NU_STEEL);
    [
        [c, c * NU_STEEL, 0.0],
        [c * NU_STEEL, c, 0.0],
        [0.0, 0.0, c * (1.0 - NU_STEEL) / 2.0],
    ]
}

/// Matrice simetrică în format „skyline” pe rânduri (partea inferioară), cu factorizare LDLᵀ.
#[derive(Debug, Clone)]
pub struct Skyline {
    first: Vec<usize>,
    start: Vec<usize>,
    a: Vec<f64>,
    d: Vec<f64>,
}

impl Skyline {
    /// `first[i]` = prima coloană nenulă a rândului i (≤ i).
    pub fn new(first: Vec<usize>) -> Self {
        let mut start = Vec::with_capacity(first.len() + 1);
        let mut s = 0;
        for (i, &f) in first.iter().enumerate() {
            start.push(s);
            s += i + 1 - f;
        }
        start.push(s);
        Skyline {
            first,
            start,
            a: vec![0.0; s],
            d: vec![],
        }
    }
    fn idx(&self, i: usize, j: usize) -> usize {
        self.start[i] + j - self.first[i]
    }
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        let (i, j) = if i >= j { (i, j) } else { (j, i) };
        let k = self.idx(i, j);
        self.a[k] += v;
    }
    /// LDLᵀ pe loc; `false` dacă un pivot e ≤ 0 (matrice singulară / nedefinită).
    pub fn factor(&mut self) -> bool {
        let n = self.first.len();
        let mut d = vec![0.0; n];
        let scale = (0..n)
            .map(|i| self.a[self.idx(i, i)].abs())
            .fold(0.0, f64::max)
            .max(1e-30);
        let mut w = Vec::new();
        for i in 0..n {
            let fi = self.first[i];
            w.clear();
            // w_ij = a_ij − Σ_k w_ik·L_jk, apoi L_ij = w_ij / d_j
            for j in fi..i {
                let fj = self.first[j];
                let k0 = fi.max(fj);
                let sj = self.start[j];
                let lj = &self.a[sj + k0 - fj..sj + j - fj];
                let dot: f64 = w[k0 - fi..j - fi].iter().zip(lj).map(|(x, l)| x * l).sum();
                w.push(self.a[self.start[i] + j - fi] - dot);
            }
            let mut dii = self.a[self.idx(i, i)];
            for j in fi..i {
                let l = w[j - fi] / d[j];
                dii -= w[j - fi] * l;
                let k = self.idx(i, j);
                self.a[k] = l;
            }
            if dii <= 1e-12 * scale {
                return false;
            }
            d[i] = dii;
        }
        self.d = d;
        true
    }
    pub fn solve(&self, b: &mut [f64]) {
        let n = self.first.len();
        for i in 0..n {
            let fi = self.first[i];
            let row = &self.a[self.start[i]..self.start[i] + (i - fi)];
            let s: f64 = row.iter().zip(&b[fi..i]).map(|(l, x)| l * x).sum();
            b[i] -= s;
        }
        for i in 0..n {
            b[i] /= self.d[i];
        }
        for i in (0..n).rev() {
            let fi = self.first[i];
            let bi = b[i];
            let row = &self.a[self.start[i]..self.start[i] + (i - fi)];
            for (x, l) in b[fi..i].iter_mut().zip(row) {
                *x -= l * bi;
            }
        }
    }
}

/// Placa FE condensată pe punctele de prindere.
pub struct FePlate {
    pub mesh: PlateMesh,
    /// Grosimea totală (toate plăcile identice ale nodului) [mm]
    pub t: f64,
    /// Punctele de prindere (centrele găurilor)
    pub points: Vec<P2>,
    /// Rigiditatea condensată (2m × 2m)
    k_red: Vec<Vec<f64>>,
    /// Factorizarea plăcii cu păianjenii (punctele master ținute)
    kpp: Skyline,
    /// K_pm pe coloane: (dof intern, [coef. pentru u_mx, u_my]) pe fiecare master
    coupling: Vec<Vec<(usize, [f64; 2])>>,
}

/// Coloanele K_pm ale unui păianjen: nodurile (−k pe direcția proprie) și rotirea θ.
fn spider_coupling(
    mesh: &PlateMesh,
    p: P2,
    s: &[usize],
    th: usize,
    k: f64,
) -> Vec<(usize, [f64; 2])> {
    let mut out = Vec::with_capacity(2 * s.len() + 1);
    let mut tk = [0.0, 0.0];
    for &n in s {
        out.push((2 * n, [-k, 0.0]));
        out.push((2 * n + 1, [0.0, -k]));
        tk[0] -= k * (mesh.nodes[n][1] - p[1]);
        tk[1] += k * (mesh.nodes[n][0] - p[0]);
    }
    out.push((th, tk));
    out
}

impl FePlate {
    /// `points` și `radii` = centrele și razele găurilor de prindere.
    pub fn new(mesh: PlateMesh, t: f64, points: &[P2], radii: &[f64]) -> Option<Self> {
        let nn = mesh.nodes.len();
        if nn < 3 || points.is_empty() {
            return None;
        }
        let k_spider = E_STEEL * t;
        // păianjenii: nodurile din cercul r + h/2 (cel puțin 3, cele mai apropiate)
        let spiders: Vec<Vec<usize>> = points
            .iter()
            .zip(radii)
            .map(|(p, r)| {
                let rr = r + 0.6 * mesh.h;
                let mut near: Vec<(f64, usize)> = mesh
                    .nodes
                    .iter()
                    .enumerate()
                    .map(|(i, q)| ((q[0] - p[0]).hypot(q[1] - p[1]), i))
                    .collect();
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut s: Vec<usize> = near.iter().filter(|x| x.0 <= rr).map(|x| x.1).collect();
                if s.len() < 3 {
                    s = near.iter().take(3).map(|x| x.1).collect();
                }
                s
            })
            .collect();
        // profilul: din triunghiuri; după nodurile plăcii, câte o rotire liberă θ pe fiecare
        // păianjen (inel rigid care se poate roti: șurubul transmite forță, nu moment)
        let ndof = 2 * nn;
        let m = points.len();
        let mut first: Vec<usize> = (0..ndof + m).collect();
        for t3 in &mesh.tris {
            let lo = t3.iter().map(|&n| 2 * n).min().unwrap_or(0);
            for &n in t3 {
                for c in 0..2 {
                    let i = 2 * n + c;
                    first[i] = first[i].min(lo);
                }
            }
        }
        for (a, s) in spiders.iter().enumerate() {
            first[ndof + a] = s.iter().map(|&n| 2 * n).min().unwrap_or(ndof + a);
        }
        let mut kpp = Skyline::new(first);
        let dm = d_matrix();
        for t3 in &mesh.tris {
            let (bm, area) = cst_b([mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]]);
            let area = area.abs();
            // k = Bᵀ D B · A · t
            let mut db = [[0.0; 6]; 3];
            for r in 0..3 {
                for c in 0..6 {
                    db[r][c] = (0..3).map(|k| dm[r][k] * bm[k][c]).sum();
                }
            }
            let dof = |k: usize| 2 * t3[k / 2] + k % 2;
            for r in 0..6 {
                for c in 0..=r {
                    let v: f64 = (0..3).map(|k| bm[k][r] * db[k][c]).sum::<f64>() * area * t;
                    kpp.add(dof(r), dof(c), v);
                }
            }
        }
        // resortul nodului n: w = u_n + θ·(r_y, −r_x) − u_m, r = x_n − x_m
        for (a, s) in spiders.iter().enumerate() {
            let th = ndof + a;
            for &n in s {
                let r = [
                    mesh.nodes[n][0] - points[a][0],
                    mesh.nodes[n][1] - points[a][1],
                ];
                kpp.add(2 * n, 2 * n, k_spider);
                kpp.add(2 * n + 1, 2 * n + 1, k_spider);
                kpp.add(th, 2 * n, k_spider * r[1]);
                kpp.add(th, 2 * n + 1, -k_spider * r[0]);
                kpp.add(th, th, k_spider * (r[0] * r[0] + r[1] * r[1]));
            }
        }
        if !kpp.factor() {
            return None;
        }
        let coupling: Vec<Vec<(usize, [f64; 2])>> = spiders
            .iter()
            .enumerate()
            .map(|(a, s)| spider_coupling(&mesh, points[a], s, ndof + a, k_spider))
            .collect();
        // condensarea: K_red = K_mm − K_mp·K_pp⁻¹·K_pm
        let mut k_red = vec![vec![0.0; 2 * m]; 2 * m];
        for (a, s) in spiders.iter().enumerate() {
            for c in 0..2 {
                k_red[2 * a + c][2 * a + c] += k_spider * s.len() as f64;
            }
        }
        for a in 0..m {
            for c in 0..2 {
                let mut x = vec![0.0; ndof + m];
                for &(d, v) in &coupling[a] {
                    x[d] = v[c];
                }
                kpp.solve(&mut x);
                for (b, cb) in coupling.iter().enumerate() {
                    for c2 in 0..2 {
                        let s2: f64 = cb.iter().map(|&(d, v)| v[c2] * x[d]).sum();
                        k_red[2 * b + c2][2 * a + c] -= s2;
                    }
                }
            }
        }
        // simetrizare numerică
        for i in 0..2 * m {
            for j in 0..i {
                let v = 0.5 * (k_red[i][j] + k_red[j][i]);
                k_red[i][j] = v;
                k_red[j][i] = v;
            }
        }
        Some(FePlate {
            mesh,
            t,
            points: points.to_vec(),
            k_red,
            kpp,
            coupling,
        })
    }

    /// Deplasările nodurilor plăcii din deplasările punctelor master.
    pub fn recover(&self, q: &[f64]) -> Vec<f64> {
        let ndof = 2 * self.mesh.nodes.len();
        let mut x = vec![0.0; ndof + self.points.len()];
        for (a, cp) in self.coupling.iter().enumerate() {
            let qa = [
                q.get(2 * a).copied().unwrap_or(0.0),
                q.get(2 * a + 1).copied().unwrap_or(0.0),
            ];
            for &(d, v) in cp {
                x[d] -= v[0] * qa[0] + v[1] * qa[1];
            }
        }
        self.kpp.solve(&mut x);
        x
    }

    /// Tensiunile (σx, σy, τxy) pe fiecare triunghi [N/mm²].
    pub fn stresses(&self, u: &[f64]) -> Vec<[f64; 3]> {
        let dm = d_matrix();
        self.mesh
            .tris
            .iter()
            .map(|t3| {
                let (bm, _) = cst_b([
                    self.mesh.nodes[t3[0]],
                    self.mesh.nodes[t3[1]],
                    self.mesh.nodes[t3[2]],
                ]);
                let ue: Vec<f64> = (0..6).map(|k| u[2 * t3[k / 2] + k % 2]).collect();
                let eps: Vec<f64> = (0..3)
                    .map(|r| (0..6).map(|c| bm[r][c] * ue[c]).sum())
                    .collect();
                let mut s = [0.0; 3];
                for r in 0..3 {
                    s[r] = (0..3).map(|k| dm[r][k] * eps[k]).sum();
                }
                s
            })
            .collect()
    }

    /// Tensiunea von Mises pe fiecare triunghi [N/mm²].
    pub fn von_mises(&self, u: &[f64]) -> Vec<f64> {
        self.stresses(u)
            .into_iter()
            .map(crate::recovery::von_mises)
            .collect()
    }

    /// Tensiunile netezite (proiecția L²) în nodurile rețelei și estimatorul ZZ al erorii.
    pub fn smoothed(&self, u: &[f64]) -> (Vec<[f64; 3]>, crate::recovery::ZzEstimate) {
        let el = self.stresses(u);
        let nod = crate::recovery::l2_project(&self.mesh.nodes, &self.mesh.tris, &el);
        let zz = crate::recovery::zz_estimate(&self.mesh.nodes, &self.mesh.tris, &el, &nod);
        (nod, zz)
    }

    pub fn centroid(&self, t: usize) -> P2 {
        let t3 = self.mesh.tris[t];
        let p = |k: usize| self.mesh.nodes[t3[k]];
        [
            (p(0)[0] + p(1)[0] + p(2)[0]) / 3.0,
            (p(0)[1] + p(1)[1] + p(2)[1]) / 3.0,
        ]
    }
}

impl Body for FePlate {
    fn dofs(&self) -> usize {
        2 * self.points.len()
    }
    fn point_map(&self, p: P2) -> PointMap {
        let a = self
            .points
            .iter()
            .enumerate()
            .min_by(|x, y| {
                let dx = (x.1[0] - p[0]).hypot(x.1[1] - p[1]);
                let dy = (y.1[0] - p[0]).hypot(y.1[1] - p[1]);
                dx.total_cmp(&dy)
            })
            .map(|x| x.0)
            .unwrap_or(0);
        PointMap {
            x: vec![(2 * a, 1.0)],
            y: vec![(2 * a + 1, 1.0)],
        }
    }
    fn stiffness(&self) -> Vec<(usize, usize, f64)> {
        let n = self.k_red.len();
        let mut out = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                if self.k_red[i][j] != 0.0 {
                    out.push((i, j, self.k_red[i][j]));
                }
            }
        }
        out
    }
    fn load_dofs(&self) -> Option<[usize; 3]> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f64, h: f64) -> Vec<P2> {
        vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
    }

    #[test]
    fn skyline_solves_spd_system() {
        // [4 1 0; 1 3 1; 0 1 2] x = [1 2 3]
        let mut s = Skyline::new(vec![0, 0, 1]);
        s.add(0, 0, 4.0);
        s.add(1, 0, 1.0);
        s.add(1, 1, 3.0);
        s.add(2, 1, 1.0);
        s.add(2, 2, 2.0);
        assert!(s.factor());
        let mut b = vec![1.0, 2.0, 3.0];
        s.solve(&mut b);
        let r = [
            4.0 * b[0] + b[1] - 1.0,
            b[0] + 3.0 * b[1] + b[2] - 2.0,
            b[1] + 2.0 * b[2] - 3.0,
        ];
        assert!(r.iter().all(|x| x.abs() < 1e-12), "{r:?}");
    }

    #[test]
    fn mesh_covers_rectangle() {
        let m = mesh_polygon(&rect(100.0, 50.0), 10.0);
        assert_eq!(m.nodes.len(), 11 * 6);
        assert_eq!(m.tris.len(), 2 * 10 * 5);
    }

    #[test]
    fn bar_in_tension_has_uniform_stress() {
        // placă 300 × 60 × 10, trasă între două „găuri” la capete: σ ≈ F / (b·t) în mijloc
        let mesh = mesh_polygon(&rect(300.0, 60.0), 5.0);
        let pts = [[20.0, 30.0], [280.0, 30.0]];
        let fe = FePlate::new(mesh, 10.0, &pts, &[9.0, 9.0]).unwrap();
        // forța: punctul 1 fix (deplasare 0), punctul 2 tras cu F: rezolvăm K_red pe dofs 2,3
        let f = 60_000.0;
        let k = &fe.k_red;
        // punctul 1 fix; prin simetrie, doar u2x (rotația în jurul punctului 1 e liberă: articulație)
        let ux = f / k[2][2];
        let uy = 0.0;
        let q = [0.0, 0.0, ux, uy];
        let u = fe.recover(&q);
        let vm = fe.von_mises(&u);
        let mid: Vec<f64> = (0..fe.mesh.tris.len())
            .filter(|&t| (fe.centroid(t)[0] - 150.0).abs() < 10.0)
            .map(|t| vm[t])
            .collect();
        let avg = mid.iter().sum::<f64>() / mid.len() as f64;
        let exact = f / (60.0 * 10.0);
        assert!((avg - exact).abs() / exact < 0.03, "{avg} vs {exact}");
        // alungirea: F·L/(E·A) pe distanța dintre găuri, plus păianjenii (rigizi)
        let el = f * 260.0 / (E_STEEL * 600.0);
        assert!((ux - el).abs() / el < 0.15, "{ux} vs {el}");
    }

    #[test]
    fn cantilever_plate_bending_stress() {
        // placă 400 × 100 × 10, prinsă de două găuri la stânga, forță transversală la dreapta:
        // în secțiunea x = 200, σ = M / W, M = F·(380 − 200), W = t·h²/6
        let mesh = mesh_polygon(&rect(400.0, 100.0), 5.0);
        let pts = [[20.0, 20.0], [20.0, 80.0], [380.0, 50.0]];
        let fe = FePlate::new(mesh, 10.0, &pts, &[7.0, 7.0, 7.0]).unwrap();
        let f = 5000.0;
        // punctele 1, 2 fixe; punctul 3 liber pe (x, y): K_red 2×2 pe dofs 4, 5
        let k = &fe.k_red;
        let (a, b, c, d) = (k[4][4], k[4][5], k[5][4], k[5][5]);
        let det = a * d - b * c;
        let ux = -b * f / det;
        let uy = a * f / det;
        let u = fe.recover(&[0.0, 0.0, 0.0, 0.0, ux, uy]);
        let vm = fe.von_mises(&u);
        let max = (0..fe.mesh.tris.len())
            .filter(|&t| (fe.centroid(t)[0] - 200.0).abs() < 4.0)
            .map(|t| vm[t])
            .fold(0.0, f64::max);
        let exact = f * 180.0 / (10.0 * 100.0 * 100.0 / 6.0);
        // săgeata Timoshenko: F·L³/(3EI) + F·L/(κ·G·A), L = 360
        let i = 10.0 * 100f64.powi(3) / 12.0;
        let w =
            f * 360f64.powi(3) / (3.0 * E_STEEL * i) + f * 360.0 / (5.0 / 6.0 * 80_769.0 * 1000.0);
        assert!((uy - w).abs() / w < 0.15, "{uy} vs {w}");
        assert!(ux.abs() < 0.01 * uy);
        assert!((max - exact).abs() / exact < 0.1, "{max} vs {exact}");
        // netezit: pe fibra extremă din x = 200 tensiunea nodală dă M/W
        let (nod, zz) = fe.smoothed(&u);
        let edge = fe
            .mesh
            .nodes
            .iter()
            .zip(&nod)
            .filter(|(p, _)| (p[0] - 200.0).abs() < 1e-6 && (p[1] < 1e-6 || p[1] > 100.0 - 1e-6))
            .map(|(_, s)| crate::recovery::von_mises(*s))
            .fold(0.0, f64::max);
        assert!((edge - exact).abs() / exact < 0.03, "{edge} vs {exact}");
        assert!(zz.relative > 0.0 && zz.relative < 0.2);
    }

    #[test]
    fn skyline_random() {
        // matrice bandă cu profil neregulat, comparată cu eliminarea Gauss densă
        let n = 40;
        let first: Vec<usize> = (0..n)
            .map(|i: usize| i.saturating_sub(1 + (i * 7) % 9))
            .collect();
        let mut s = Skyline::new(first.clone());
        let mut dense = vec![vec![0.0; n]; n];
        for i in 0..n {
            for j in first[i]..i {
                let v = ((i * 31 + j * 17) % 13) as f64 / 13.0 - 0.5;
                s.add(i, j, v);
                dense[i][j] += v;
                dense[j][i] += v;
            }
            s.add(i, i, 20.0);
            dense[i][i] += 20.0;
        }
        assert!(s.factor());
        let b: Vec<f64> = (0..n).map(|i| (i as f64).sin()).collect();
        let mut x = b.clone();
        s.solve(&mut x);
        let xd = crate::solver::solve_dense(dense, b).unwrap();
        for i in 0..n {
            assert!((x[i] - xd[i]).abs() < 1e-10, "{i}: {} {}", x[i], xd[i]);
        }
    }
}
