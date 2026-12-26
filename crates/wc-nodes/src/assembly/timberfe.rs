//! Lemnul în element finit: zona de capăt a fiecărei piese (unde sunt tijele) e o rețea de
//! triunghiuri în stare plană de tensiune, ortotropă (fibrele în lungul piesei), în planul feței
//! străpunse de tije, cu grosimea piesei în lungul tijelor.
//!
//! Piesa rămâne un corp rigid (6 grade de libertate); rețeaua dă doar deformația locală față de
//! secțiunea „de prindere” (la 2·lățimea feței după ultima tijă, sau la ambele capete ale
//! zonei pentru piesele continue), unde e legată rigid de corp. Fiecare tijă se prinde de rețea
//! printr-un inel rigid care se poate roti; rețeaua se condensează pe punctele tijelor (2 grade
//! de libertate în plan pe tijă). Contactul pe capăt rămâne pe corpul rigid.
#![allow(clippy::needless_range_loop)]

use super::*;
use crate::fe::{mesh_polygon, PlateMesh, Skyline};
use crate::shell::{cst_b, Triplets};

/// Raportul E0 / E90 (EN 338: E90,mean ≈ E0,mean / 30)
const E0_E90: f64 = 30.0;
/// Coeficientul de fisurare la forfecare (EC5 6.1.7(2), lemn masiv și lamelat)
const K_CR: f64 = 0.67;

pub(super) struct TimberFe {
    pub member: usize,
    /// Axele planului: fibrele (s) și lățimea feței (y); normala = direcția tijelor
    pub e: V3,
    pub w: V3,
    pub nrm: V3,
    pub t: f64,
    pub mesh: PlateMesh,
    /// Gradele de libertate în plan ale nodurilor (NONE = prinse de corp)
    dof: Vec<[usize; 2]>,
    /// Tija → punctul ei din rețea (indice în `k`)
    pub fx_point: Vec<(usize, usize)>,
    /// Rigiditatea condensată pe punctele tijelor (2p × 2p)
    pub k: Vec<Vec<f64>>,
    x: Vec<Vec<f64>>,
    d: [[f64; 3]; 3],
    /// Zonele găurilor și ale secțiunii de prindere, excluse din verificări
    pub holes: Vec<(P2, f64)>,
    pub clamp: Vec<f64>,
}

const NONE: usize = usize::MAX;

impl TimberFe {
    pub fn npts(&self) -> usize {
        self.k.len() / 2
    }

    pub fn build(sp: &AssemblySpec, pr: &Prepared, mi: usize) -> Option<Result<TimberFe, String>> {
        let m = &sp.members[mi];
        let ids: Vec<usize> = (0..pr.fx.len())
            .filter(|&i| pr.fx[i].member == mi)
            .collect();
        if ids.is_empty() {
            return None;
        }
        let nrm = pr.fx[ids[0]].nrm;
        if ids.iter().any(|&i| dot3(pr.fx[i].nrm, nrm).abs() < 0.99) {
            return Some(Err(format!(
                "{}: tijele nu sunt toate paralele (lemnul rămâne rigid)",
                m.name
            )));
        }
        let (e, nh, bd) = pr.mframes[mi];
        let (t, face, w) = if dot3(nrm, bd).abs() >= dot3(nrm, nh).abs() {
            (m.b, m.h, nh)
        } else {
            (m.h, m.b, bd)
        };
        // punctele tijelor în (s, y)
        let mut pts: Vec<P2> = Vec::new();
        let mut fx_point = Vec::new();
        let mut dmax = 0.0f64;
        for &i in &ids {
            let r = sub3(pr.fx[i].points[0].1, m.origin);
            let q = [dot3(r, e), dot3(r, w)];
            dmax = dmax.max(sp.groups[pr.fx[i].group].fastener.d);
            let k = match pts
                .iter()
                .position(|p| (p[0] - q[0]).hypot(p[1] - q[1]) < 1.0)
            {
                Some(k) => k,
                None => {
                    pts.push(q);
                    pts.len() - 1
                }
            };
            fx_point.push((i, k));
        }
        let smin = pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let smax = pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        let s1 = smax + 2.0 * face;
        let s0 = if m.continuous {
            smin - 2.0 * face
        } else {
            0.0f64.min(smin - 2.0 * dmax)
        };
        let outline = vec![
            [s0, -face / 2.0],
            [s1, -face / 2.0],
            [s1, face / 2.0],
            [s0, face / 2.0],
        ];
        let h = (face / 10.0).clamp(4.0, 12.0);
        let mesh = mesh_polygon(&outline, h);
        if mesh.tris.is_empty() {
            return Some(Err(format!(
                "{}: rețeaua lemnului nu se poate face",
                m.name
            )));
        }
        let mut clamp = vec![s1];
        if m.continuous {
            clamp.push(s0);
        }
        let held = |p: P2| clamp.iter().any(|c| (p[0] - c).abs() < 1e-6);
        let mut nb = 0;
        let dof: Vec<[usize; 2]> = mesh
            .nodes
            .iter()
            .map(|p| {
                if held(*p) {
                    [NONE, NONE]
                } else {
                    nb += 2;
                    [nb - 2, nb - 1]
                }
            })
            .collect();
        // inelele tijelor: 2 grade pe interfață + rotirea internă
        let rot0 = nb;
        nb += pts.len();
        let np = pts.len();
        let iface = |k: usize| nb + 2 * k;
        let props = m.material.props();
        let e0 = wc_common::units::in_n_mm2(props.e0_mean);
        let g = wc_common::units::in_n_mm2(props.g_mean);
        let e90 = e0 / E0_E90;
        let (n12, n21) = (0.35, 0.35 / E0_E90);
        let c = 1.0 / (1.0 - n12 * n21);
        let d = [
            [e0 * c, n21 * e0 * c, 0.0],
            [n12 * e90 * c, e90 * c, 0.0],
            [0.0, 0.0, g],
        ];
        let mut tr = Triplets::default();
        for t3 in &mesh.tris {
            let p = [mesh.nodes[t3[0]], mesh.nodes[t3[1]], mesh.nodes[t3[2]]];
            let (bm, ar) = cst_b(p);
            let ar = ar.abs();
            for r in 0..6 {
                for cc in 0..6 {
                    let mut s = 0.0;
                    for a in 0..3 {
                        for b in 0..3 {
                            s += bm[a][r] * d[a][b] * bm[b][cc];
                        }
                    }
                    let (i, j) = (dof[t3[r / 2]][r % 2], dof[t3[cc / 2]][cc % 2]);
                    if i != NONE && j != NONE && i >= j {
                        tr.add(i, j, s * ar * t);
                    }
                }
            }
        }
        let kp = 1e3 * e0 * t;
        for (k, q) in pts.iter().enumerate() {
            let rr = (0.6 * dmax).max(0.75 * mesh.h);
            let mut near: Vec<(f64, usize)> = mesh
                .nodes
                .iter()
                .enumerate()
                .map(|(i, n)| ((n[0] - q[0]).hypot(n[1] - q[1]), i))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut ring: Vec<usize> = near.iter().filter(|x| x.0 <= rr).map(|x| x.1).collect();
            if ring.len() < 3 {
                ring = near.iter().take(3).map(|x| x.1).collect();
            }
            for n in ring {
                let r = [mesh.nodes[n][0] - q[0], mesh.nodes[n][1] - q[1]];
                // u_n − u_m + θ·r_y = 0; v_n − v_m − θ·r_x = 0
                for (c2, th) in [(0usize, r[1]), (1, -r[0])] {
                    let row = [(dof[n][c2], 1.0), (iface(k) + c2, -1.0), (rot0 + k, th)];
                    let row: Vec<(usize, f64)> =
                        row.iter().copied().filter(|x| x.0 != NONE).collect();
                    tr.add_penalty(&row, kp);
                }
            }
            tr.add(rot0 + k, rot0 + k, 1e-9 * e0 * t * face * face);
        }
        // condensarea pe interfață
        let m2 = 2 * np;
        let mut first: Vec<usize> = (0..nb).collect();
        let mut kib: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m2];
        let mut kii = vec![vec![0.0; m2]; m2];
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
            return Some(Err(format!("{}: rețeaua lemnului e singulară", m.name)));
        }
        let x: Vec<Vec<f64>> = kib
            .iter()
            .map(|col| {
                let mut b = vec![0.0; nb];
                for &(j, v) in col {
                    b[j] += v;
                }
                kbb.solve(&mut b);
                b
            })
            .collect();
        let mut k = kii;
        for a in 0..m2 {
            for b in 0..m2 {
                let s: f64 = kib[b].iter().map(|&(j, v)| v * x[a][j]).sum();
                k[b][a] -= s;
            }
        }
        for a in 0..m2 {
            for b in 0..a {
                let v = 0.5 * (k[a][b] + k[b][a]);
                k[a][b] = v;
                k[b][a] = v;
            }
        }
        let holes = pts.iter().map(|p| (*p, 1.5 * dmax)).collect();
        Some(Ok(TimberFe {
            member: mi,
            e,
            w,
            nrm,
            t,
            mesh,
            dof,
            fx_point,
            k,
            x,
            d,
            holes,
            clamp,
        }))
    }

    /// Tensiunile (σ0 în lungul fibrelor, σ90, τ) pe fiecare triunghi, din deplasările
    /// punctelor tijelor (2 pe punct, în axele e, w) [N/mm²].
    pub fn stresses(&self, delta: &[f64]) -> Vec<[f64; 3]> {
        let nb = self.x.first().map(|c| c.len()).unwrap_or(0);
        let mut u = vec![0.0; nb];
        for (a, xa) in self.x.iter().enumerate() {
            let v = delta[a];
            if v != 0.0 {
                for (j, x) in xa.iter().enumerate() {
                    u[j] -= x * v;
                }
            }
        }
        let val = |d: usize| if d == NONE { 0.0 } else { u[d] };
        self.mesh
            .tris
            .iter()
            .map(|t3| {
                let p = [
                    self.mesh.nodes[t3[0]],
                    self.mesh.nodes[t3[1]],
                    self.mesh.nodes[t3[2]],
                ];
                let (bm, _) = cst_b(p);
                let ue: Vec<f64> = (0..6).map(|k| val(self.dof[t3[k / 2]][k % 2])).collect();
                let eps: Vec<f64> = (0..3)
                    .map(|r| (0..6).map(|c| bm[r][c] * ue[c]).sum())
                    .collect();
                std::array::from_fn(|r| (0..3).map(|c| self.d[r][c] * eps[c]).sum())
            })
            .collect()
    }

    /// Verificările lemnului din FE (elastic, în afara zonei tijelor și a secțiunii de
    /// prindere) și utilizarea pe fiecare triunghi (pentru desen).
    pub fn checks(
        &self,
        sp: &AssemblySpec,
        delta: &[f64],
        kmod: f64,
    ) -> (Vec<CheckResult>, Vec<f64>) {
        let m = &sp.members[self.member];
        let props = m.material.props();
        let gm = gamma_m(m.material.kind());
        let fd = |x: f64| kmod * x / gm;
        use wc_common::units::in_n_mm2;
        let (ft0, fc0, ft90, fc90, fv) = (
            fd(in_n_mm2(props.f_t0_k)),
            fd(in_n_mm2(props.f_c0_k)),
            fd(in_n_mm2(props.f_t90_k)),
            fd(in_n_mm2(props.f_c90_k)),
            fd(in_n_mm2(props.f_v_k)) * K_CR,
        );
        let st = self.stresses(delta);
        let mut util = Vec::with_capacity(st.len());
        let mut worst = [0.0f64; 4]; // σt0, σc0, σt90, τ
        for (ti, s) in st.iter().enumerate() {
            let t3 = self.mesh.tris[ti];
            let c = [
                (self.mesh.nodes[t3[0]][0] + self.mesh.nodes[t3[1]][0] + self.mesh.nodes[t3[2]][0])
                    / 3.0,
                (self.mesh.nodes[t3[0]][1] + self.mesh.nodes[t3[1]][1] + self.mesh.nodes[t3[2]][1])
                    / 3.0,
            ];
            // pentru desen: σ0, compresiunea ⟂ și forfecarea (întinderea ⟂ fibre elastică are
            // vârfuri locale lângă tije; EC5 o tratează prin distanțe și 8.1.4)
            let u = (s[0].max(0.0) / ft0)
                .max(-s[0].min(0.0) / fc0)
                .max(-s[1].min(0.0) / fc90)
                .max(s[2].abs() / fv);
            util.push(u);
            let excluded = self
                .holes
                .iter()
                .any(|(h, r)| (c[0] - h[0]).hypot(c[1] - h[1]) < *r)
                || self
                    .clamp
                    .iter()
                    .any(|x| (c[0] - x).abs() < 1.5 * self.mesh.h);
            if excluded {
                continue;
            }
            worst[0] = worst[0].max(s[0]);
            worst[1] = worst[1].max(-s[0]);
            worst[2] = worst[2].max(s[1]);
            worst[3] = worst[3].max(s[2].abs());
        }
        let note = "element finit, elastic";
        let ch = vec![
            CheckResult::new_or_zero(
                "EC5 6.1.2 / 6.1.4",
                format!("Lemnul în zona tijelor: σ în lungul fibrelor ({note})"),
                ratio(worst[0], ft0).max(ratio(worst[1], fc0)),
                vec![
                    v("σt,0,d", worst[0], "N/mm²"),
                    v("ft,0,d", ft0, "N/mm²"),
                    v("σc,0,d", worst[1], "N/mm²"),
                    v("fc,0,d", fc0, "N/mm²"),
                    v("σt,90,d (inf.)", worst[2], "N/mm²"),
                    v("ft,90,d", ft90, "N/mm²"),
                ],
            ),
            CheckResult::new_or_zero(
                "EC5 6.1.7",
                format!("Lemnul în zona tijelor: forfecare ({note})"),
                ratio(worst[3], fv),
                vec![v("τd", worst[3], "N/mm²"), v("kcr·fv,d", fv, "N/mm²")],
            ),
        ];
        (ch, util)
    }

    /// Rețeaua pentru desen: nodurile în 3D, în planul de mijloc al piesei.
    pub fn mesh3(&self, sp: &AssemblySpec) -> TimberMesh3 {
        let o = sp.members[self.member].origin;
        // planul de mijloc: prin axa piesei
        TimberMesh3 {
            member: self.member,
            nodes: self
                .mesh
                .nodes
                .iter()
                .map(|p| add3(o, add3(scale3(self.e, p[0]), scale3(self.w, p[1]))))
                .collect(),
            tris: self.mesh.tris.clone(),
            normal: self.nrm,
            t: self.t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::u_shoe;
    use super::*;
    use wc_common::LoadDuration;

    fn case(f: AsmForces) -> AsmCase {
        AsmCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: vec![f],
        }
    }

    /// Stâlpul întins prin 2 buloane: lemnul flexibil nu schimbă forțele (simetrie), iar
    /// departe de tije σ0 ≈ N/A.
    #[test]
    fn timber_fe_tension_far_field() {
        let mut s = u_shoe();
        s.fe = true;
        s.fe_timber = true;
        let r = check_assembly(
            &s,
            &[case(AsmForces {
                n: 20.0,
                ..Default::default()
            })],
        );
        let c = &r.cases[0];
        assert!(c.converged && !c.mechanism, "{c:?}");
        assert_eq!(r.timber.len(), 1);
        let sum: f64 = c.fasteners.iter().map(|f| f.f_lat).sum();
        assert!((sum - 20.0).abs() < 0.2, "{sum}");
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
        let s0 = all
            .iter()
            .find(|x| x.title.contains("în lungul fibrelor"))
            .unwrap();
        let st = s0
            .values
            .iter()
            .find(|v| v.symbol == "σt,0,d")
            .unwrap()
            .value;
        let n_a = 20_000.0 / (100.0 * 160.0);
        assert!(st > 0.9 * n_a && st < 6.0 * n_a, "{st} vs {n_a}");
        assert_eq!(c.timber_util.len(), 1);
    }
}
