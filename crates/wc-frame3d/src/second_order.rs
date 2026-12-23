//! Calculul de ordinul 2 (P-Δ) al unei combinații, cu imperfecțiunea de înclinare a structurii.
//!
//! Rigiditatea K + Kg(N) se face pentru fiecare combinație din eforturile axiale ale ei. Ca să
//! meargă repede, nodurile interne ale barelor se elimină bară cu bară, iar sistemul global are doar
//! nodurile modelului. O matrice cu pivoți negativi înseamnă că structura și-a pierdut stabilitatea
//! (α_cr < 1 pentru combinația aceea).
//!
//! Înclinarea inițială φ pe o direcție orizontală d (u₀ = φ·z·d) intră prin forțele echivalente
//! −Kg·u₀: fiecare segment comprimat împinge cu N·φ la capătul de sus și trage la cel de jos.
//!
//! Barele și reazemele care lucrează într-un singur sens ies din lucru ca în `solve_unilateral`, cu
//! setul activ găsit separat pentru fiecare sens al înclinării. Plăcile (`ShearPanel`) intră doar cu
//! rigiditatea la forfecare.

use std::collections::HashMap;

use crate::element::{self, M12, V12};
use crate::skyline::{PivotAction, Skyline};
use crate::*;

type M6 = [[f64; 6]; 6];

/// Eliminarea unui nod intern al barei: u_m = b − X·[u_start, u_capăt]
struct Elim {
    inv: M6,
    x: [[f64; 12]; 6],
}

struct BarFactor {
    /// Rigiditatea segmentelor, cu arcurile condensate
    kc: Vec<M12>,
    /// Matricea necondensată (pentru condensarea încărcărilor)
    kl: Vec<M12>,
    elim: Vec<Elim>,
}

/// Structura factorizată pentru un set de eforturi axiale și de bare active.
struct Factor {
    bars: Vec<BarFactor>,
    k: Skyline,
    negative: usize,
}

/// Modelul pregătit pentru combinații multe.
pub struct SecondOrder<'a> {
    model: &'a Model,
    mesh: Mesh,
    kl: Vec<M12>,
    arms: Vec<Option<M12>>,
    eq: Vec<[Option<usize>; 6]>,
    first: Vec<usize>,
    fixed: Vec<bool>,
    /// Arcurile reazemelor elastice: (ecuația, rigiditatea)
    springs: Vec<(usize, f64)>,
    /// Reazemele rigide care doar apasă: (reazemul, ecuația lui Z)
    lift: Vec<(usize, usize)>,
    panels: Vec<PanelB>,
}

/// Starea unei combinații, pentru un sens al înclinării.
#[derive(Debug, Clone)]
pub struct State {
    pub result: CaseResult,
    /// Barele doar întinse ieșite din lucru
    pub slack: Vec<usize>,
    /// Reazemele care doar apasă, desprinse
    pub lifted: Vec<usize>,
    pub converged: bool,
    /// `false` = echilibrul e instabil: `result` e cel de ordinul 1
    pub stable: bool,
    /// Eforturile axiale pe segmente, pentru `critical_factor`
    n: Vec<f64>,
}

/// Factorizările de ordinul 1 pe seturi de bare active, refolosite între combinații.
#[derive(Default)]
pub struct Cache(HashMap<Vec<bool>, Factor>);

/// Inversa unei matrice simetrice 6×6 și numărul pivoților negativi.
fn invert6(m: &M6) -> (M6, usize) {
    let mut a = *m;
    let mut inv = [[0.0; 6]; 6];
    for (i, r) in inv.iter_mut().enumerate() {
        r[i] = 1.0;
    }
    let mut neg = 0;
    for p in 0..6 {
        let mut d = a[p][p];
        if d <= 1e-14 * m[p][p].abs() {
            neg += 1;
            d = d.min(-1e-14 * m[p][p].abs().max(1e-12));
        }
        for c in 0..6 {
            a[p][c] /= d;
            inv[p][c] /= d;
        }
        for r in 0..6 {
            let f = a[r][p];
            if r != p && f != 0.0 {
                for c in 0..6 {
                    a[r][c] -= f * a[p][c];
                    inv[r][c] -= f * inv[p][c];
                }
            }
        }
    }
    (inv, neg)
}

impl<'a> SecondOrder<'a> {
    pub fn new(model: &'a Model, mesh_cases: &[LoadCase]) -> Result<Self, FrameError> {
        let mesh = mesh(model, &[], mesh_cases, &[])?;
        let nn = model.nodes.len();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nn];
        for b in &model.bars {
            adj[b.i].push(b.j);
            adj[b.j].push(b.i);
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
        let mut held = vec![[false; 6]; nn];
        // reazemele elastice și cele care doar apasă rămân ecuații
        for s in &model.supports {
            for (q, d) in s.dofs().into_iter().enumerate() {
                held[s.node][q] |= d && s.spring(q).is_none() && !(q == 2 && s.compression_only);
            }
        }
        let mut eq = vec![[None; 6]; nn];
        let mut owner = Vec::new();
        for n in rcm(&adj) {
            if adj[n].is_empty() {
                continue;
            }
            for k in 0..6 {
                if !held[n][k] {
                    eq[n][k] = Some(owner.len());
                    owner.push((n, k));
                }
            }
        }
        let mut springs = Vec::new();
        let mut lift = Vec::new();
        for (si, s) in model.supports.iter().enumerate() {
            for (q, d) in s.dofs().into_iter().enumerate() {
                let Some(e) = eq[s.node][q].filter(|_| d) else {
                    continue;
                };
                if q == 2 && s.compression_only {
                    lift.push((si, e));
                } else if let Some(k) = s.spring(q) {
                    springs.push((e, k));
                }
            }
        }
        let mut first: Vec<usize> = (0..owner.len()).collect();
        for b in &model.bars {
            let es = || eq[b.i].iter().chain(eq[b.j].iter()).flatten().copied();
            if let Some(mn) = es().min() {
                for e in es() {
                    first[e] = first[e].min(mn);
                }
            }
        }
        for p in &panels {
            let es = p.eqs(&eq);
            if let Some(mn) = es.iter().map(|x| x.0).min() {
                for (e, _) in es {
                    first[e] = first[e].min(mn);
                }
            }
        }
        let kl = mesh
            .segments
            .iter()
            .map(|s| element::local_stiffness(&props(&model.bars[s.bar]), s.x1 - s.x0))
            .collect();
        let arms = model
            .bars
            .iter()
            .map(|b| arm_matrix(b.ecc_i, b.ecc_j))
            .collect();
        let mut out = Self {
            model,
            mesh,
            kl,
            arms,
            eq,
            fixed: vec![false; first.len()],
            first,
            springs,
            lift,
            panels,
        };
        // rotirile nodurilor articulate pe toate barele se blochează (ca la ordinul 1)
        let (_, mut k, _) = out.assemble(None, &[]);
        for &(_, e) in &out.lift {
            k.add(e, e, 1e9); // aici în lucru
        }
        k.factor(&|_, z: &[f64]| {
            let (mut rot, mut tr) = (0.0_f64, 0.0_f64);
            for (e, v) in z.iter().enumerate() {
                if owner[e].1 >= 3 {
                    rot = rot.max(v.abs())
                } else {
                    tr = tr.max(v.abs())
                }
            }
            if tr <= 1e-6 * rot {
                PivotAction::Restrain
            } else {
                PivotAction::Fail
            }
        })
        .map_err(|e| FrameError::Mechanism {
            node: Some(owner[e].0),
            bar: None,
            at: 0.0,
            dof: owner[e].1,
        })?;
        out.fixed = k.restrained.clone();
        Ok(out)
    }

    fn springs(&self, si: usize, inactive: &[bool]) -> Vec<(usize, f64)> {
        let s = &self.mesh.segments[si];
        let mut v = s.springs.clone();
        if inactive.get(s.bar).copied().unwrap_or(false) && si + 1 == self.mesh.bar_segs[s.bar].end
        {
            v.retain(|q| q.0 != 6);
            v.push((
                6,
                soft_axial(&self.model.bars[s.bar], self.mesh.lengths[s.bar]),
            ));
        }
        v
    }

    /// Rigiditatea globală pe nodurile modelului; `n` = eforturile axiale pe segmente.
    fn assemble(&self, n: Option<&[f64]>, inactive: &[bool]) -> (Vec<BarFactor>, Skyline, usize) {
        let mut k = Skyline::new(self.first.clone());
        let mut neg = 0;
        let mut bars = Vec::with_capacity(self.model.bars.len());
        for (b, bar) in self.model.bars.iter().enumerate() {
            let segs = self.mesh.bar_segs[b].clone();
            let (mut kls, mut kcs) = (Vec::with_capacity(segs.len()), Vec::new());
            for si in segs {
                let s = &self.mesh.segments[si];
                let mut kl = self.kl[si];
                if let Some(n) = n {
                    let l = s.x1 - s.x0;
                    let phi = element::shear_ratios(&props(bar), l);
                    element::add_geometric(&mut kl, l, n[si], phi);
                }
                let sp = self.springs(si, inactive);
                kcs.push(element::condense_springs(&kl, &[0.0; 12], &sp).0);
                kls.push(kl);
            }
            let mut acc = kcs[0];
            let mut elim = Vec::with_capacity(kcs.len() - 1);
            for kn in &kcs[1..] {
                // nodul din mijloc: capătul lui `acc` și începutul lui `kn`
                let mm: M6 =
                    std::array::from_fn(|r| std::array::from_fn(|c| acc[6 + r][6 + c] + kn[r][c]));
                let (inv, ng) = invert6(&mm);
                neg += ng;
                // legătura mijlocului cu [start, capăt]
                let mo: [[f64; 12]; 6] = std::array::from_fn(|r| {
                    std::array::from_fn(|c| if c < 6 { acc[6 + r][c] } else { kn[r][c] })
                });
                let x: [[f64; 12]; 6] = std::array::from_fn(|r| {
                    std::array::from_fn(|c| (0..6).map(|q| inv[r][q] * mo[q][c]).sum())
                });
                let mut o = [[0.0; 12]; 12];
                for r in 0..12 {
                    for c in 0..12 {
                        let base = match (r < 6, c < 6) {
                            (true, true) => acc[r][c],
                            (false, false) => kn[r][c],
                            _ => 0.0,
                        };
                        o[r][c] = base - (0..6).map(|q| mo[q][r] * x[q][c]).sum::<f64>();
                    }
                }
                acc = o;
                elim.push(Elim { inv, x });
            }
            let mut kg = element::stiffness_global(&self.mesh.axes_v[b], &acc);
            if let Some(t) = &self.arms[b] {
                kg = mat_t_k_t(t, &kg);
            }
            let es = self.bar_eqs(bar);
            for r in 0..12 {
                let Some(er) = es[r] else { continue };
                for c in 0..=r {
                    let Some(ec) = es[c] else { continue };
                    if kg[r][c] != 0.0 {
                        k.add(er, ec, kg[r][c]);
                    }
                }
            }
            bars.push(BarFactor {
                kc: kcs,
                kl: kls,
                elim,
            });
        }
        for (p, b) in self.model.panels.iter().zip(&self.panels) {
            b.assemble(p, &self.eq, &mut k);
        }
        for &(e, c) in &self.springs {
            k.add(e, e, c);
        }
        (bars, k, neg)
    }

    fn bar_eqs(&self, bar: &Bar) -> [Option<usize>; 12] {
        std::array::from_fn(|a| {
            if a < 6 {
                self.eq[bar.i][a]
            } else {
                self.eq[bar.j][a - 6]
            }
        })
    }

    fn factor(&self, n: Option<&[f64]>, inactive: &[bool]) -> Factor {
        let (bars, mut k, neg) = self.assemble(n, inactive);
        let mut fixed = self.fixed.clone();
        for &(s, e) in &self.lift {
            let lifted = inactive[self.model.bars.len() + s];
            // reazemul în lucru: rigid sau cu arcul lui; desprins: un arc foarte moale
            match (lifted, self.model.supports[s].spring(2)) {
                (true, _) => k.add(e, e, LIFT_K),
                (false, Some(c)) => k.add(e, e, c),
                (false, None) => fixed[e] = true,
            }
        }
        let negative = neg + k.factor_indefinite(&fixed);
        Factor { bars, k, negative }
    }

    fn solve(
        &self,
        f: &Factor,
        inactive: &[bool],
        pseg: &[V12],
        node_p: &[[f64; 6]],
    ) -> CaseResult {
        let mut rhs = vec![0.0; self.first.len()];
        for (n, p) in node_p.iter().enumerate() {
            for q in 0..6 {
                if let Some(e) = self.eq[n][q] {
                    rhs[e] += p[q];
                }
            }
        }
        // încărcările, eliminate bară cu bară
        let mut pcs: Vec<V12> = Vec::with_capacity(pseg.len());
        let mut mids: Vec<Vec<[f64; 6]>> = Vec::with_capacity(self.model.bars.len());
        for (b, bar) in self.model.bars.iter().enumerate() {
            let segs = self.mesh.bar_segs[b].clone();
            let bf = &f.bars[b];
            let p0 = pcs.len();
            for (q, si) in segs.enumerate() {
                let sp = self.springs(si, inactive);
                pcs.push(element::condense_springs(&bf.kl[q], &pseg[si], &sp).1);
            }
            let ps = &pcs[p0..];
            let mut acc = ps[0];
            let mut mid = Vec::with_capacity(bf.elim.len());
            for (e, pn) in bf.elim.iter().zip(&ps[1..]) {
                let pm: [f64; 6] = std::array::from_fn(|q| acc[6 + q] + pn[q]);
                acc = std::array::from_fn(|c| {
                    let base = if c < 6 { acc[c] } else { pn[c] };
                    base - (0..6).map(|q| e.x[q][c] * pm[q]).sum::<f64>()
                });
                mid.push(std::array::from_fn(|r| {
                    (0..6).map(|q| e.inv[r][q] * pm[q]).sum()
                }));
            }
            mids.push(mid);
            let mut pg = element::to_global(&self.mesh.axes_v[b], &acc);
            if let Some(t) = &self.arms[b] {
                pg = mul_tt(t, &pg);
            }
            for (e, v) in self.bar_eqs(bar).iter().zip(&pg) {
                if let Some(e) = e {
                    rhs[*e] += v;
                }
            }
        }
        let x = f.k.solve(&rhs);
        let disp =
            |n: usize| -> [f64; 6] { std::array::from_fn(|q| self.eq[n][q].map_or(0.0, |e| x[e])) };
        let mut reac = vec![[0.0; 6]; self.model.nodes.len()];
        let mut bars = Vec::with_capacity(self.model.bars.len());
        for (b, bar) in self.model.bars.iter().enumerate() {
            let r = &self.mesh.axes_v[b];
            let l = self.mesh.lengths[b];
            let segs = self.mesh.bar_segs[b].clone();
            let bf = &f.bars[b];
            let mut ug = [0.0; 12];
            ug[..6].copy_from_slice(&disp(bar.i));
            ug[6..].copy_from_slice(&disp(bar.j));
            if let Some(t) = &self.arms[b] {
                ug = mul_t(t, &ug);
            }
            let ul = element::to_local(r, &ug);
            // deplasările nodurilor barei, de la capăt spre început
            let ns = segs.len();
            let start: [f64; 6] = std::array::from_fn(|q| ul[q]);
            let mut u = vec![[0.0; 6]; ns + 1];
            u[0] = start;
            u[ns] = std::array::from_fn(|q| ul[6 + q]);
            for k in (1..ns).rev() {
                let e = &bf.elim[k - 1];
                let m = mids[b][k - 1];
                let next = u[k + 1];
                u[k] = std::array::from_fn(|q| {
                    m[q] - (0..6)
                        .map(|c| e.x[q][c] * start[c] + e.x[q][6 + c] * next[c])
                        .sum::<f64>()
                });
            }
            let glob = |v: [f64; 6]| -> V3 {
                std::array::from_fn(|c| (0..3).map(|q| r[q][c] * v[q]).sum::<f64>() * 1e3)
            };
            let mut st = Vec::with_capacity(2 * ns);
            for (k, si) in segs.enumerate() {
                let s = &self.mesh.segments[si];
                let ue: V12 =
                    std::array::from_fn(|q| if q < 6 { u[k][q] } else { u[k + 1][q - 6] });
                let kf = element::mul(&bf.kc[k], &ue);
                let fl: V12 = std::array::from_fn(|q| kf[q] - pcs[si][q]);
                for (end, node, off) in [(0, bar.i, 0), (ns - 1, bar.j, 6)] {
                    if k != end {
                        continue;
                    }
                    let mut only = [0.0; 12];
                    only[off..off + 6].copy_from_slice(&fl[off..off + 6]);
                    let mut g = element::to_global(r, &only);
                    if let Some(t) = &self.arms[b] {
                        g = mul_tt(t, &g);
                    }
                    for q in 0..6 {
                        reac[node][q] += g[off + q];
                    }
                }
                for (x, sgn, off, d) in [(s.x0, -1.0, 0, u[k]), (s.x1, 1.0, 6, u[k + 1])] {
                    let t = x / l;
                    let rel = |c: usize| (d[c] - (u[0][c] + (u[ns][c] - u[0][c]) * t)) * 1000.0;
                    st.push(Station {
                        x,
                        n: sgn * fl[off],
                        vy: sgn * fl[off + 1],
                        vz: sgn * fl[off + 2],
                        t: sgn * fl[off + 3],
                        my: -sgn * fl[off + 4],
                        mz: sgn * fl[off + 5],
                        u: glob(d),
                        w: [rel(1), rel(2)],
                    });
                }
            }
            bars.push(BarResult {
                length: l,
                stations: st,
            });
        }
        let panels = self
            .model
            .panels
            .iter()
            .zip(&self.panels)
            .map(|(p, b)| b.recover(self.model, p, &disp, &mut reac, &mut bars))
            .collect();
        CaseResult {
            bars,
            panels,
            reactions: self
                .model
                .supports
                .iter()
                .enumerate()
                .map(|(si, s)| {
                    let d = s.dofs();
                    let up = inactive[self.model.bars.len() + si];
                    Reaction {
                        node: s.node,
                        f: std::array::from_fn(|q| {
                            if d[q] && !(q == 2 && up) {
                                reac[s.node][q] - node_p[s.node][q]
                            } else {
                                0.0
                            }
                        }),
                    }
                })
                .collect(),
            displacements: (0..self.model.nodes.len())
                .map(|n| {
                    let d = disp(n);
                    std::array::from_fn(|q| if q < 3 { d[q] * 1e3 } else { d[q] })
                })
                .collect(),
        }
    }

    fn axial(&self, r: &CaseResult) -> Vec<f64> {
        r.bars
            .iter()
            .flat_map(|b| b.stations.chunks(2).map(|c| 0.5 * (c[0].n + c[1].n)))
            .collect()
    }

    /// Semnul forței admise de o legătură care lucrează într-un singur sens: barele 0…nb, apoi
    /// reazemele
    fn sign(&self, e: usize) -> Option<f64> {
        let nb = self.model.bars.len();
        if e >= nb {
            let s = &self.model.supports[e - nb];
            return (s.compression_only && s.uz).then_some(1.0);
        }
        let b = &self.model.bars[e];
        match (b.tension_only, b.compression_only) {
            (true, false) => Some(1.0),
            (false, true) => Some(-1.0),
            _ => None,
        }
    }

    /// Barele și reazemele modelului
    fn links(&self) -> usize {
        self.model.bars.len() + self.model.supports.len()
    }

    /// Schimbă setul de bare și reazeme active după rezultat; `false` = setul e deja cel corect.
    fn update_set(
        &self,
        r: &CaseResult,
        inactive: &mut [bool],
        tried: &mut Vec<(Vec<bool>, usize)>,
    ) -> bool {
        let nb = self.model.bars.len();
        let wrong: Vec<usize> = (0..inactive.len())
            .filter(|&e| !inactive[e])
            .filter(|&e| {
                let Some(sg) = self.sign(e) else { return false };
                let f = if e < nb {
                    let st = &r.bars[e].stations;
                    st.iter().map(|s| s.n).sum::<f64>() / (st.len() as f64)
                } else {
                    r.reactions[e - nb].f[2]
                };
                sg * f < -1e-6
            })
            .collect();
        if !wrong.is_empty() {
            for e in wrong {
                inactive[e] = true;
            }
            return true;
        }
        let best = (0..inactive.len())
            .filter(|&e| inactive[e])
            .map(|e| {
                let strain = if e < nb {
                    let bar = &self.model.bars[e];
                    let (di, dj) = (r.displacements[bar.i], r.displacements[bar.j]);
                    let el: f64 = (0..3)
                        .map(|q| (dj[q] - di[q]) * self.mesh.axes_v[e][0][q])
                        .sum();
                    self.sign(e).unwrap_or(1.0) * el / (self.mesh.lengths[e] * 1e3)
                } else {
                    // nodul coboară la loc pe reazem (față de 1 m)
                    -r.displacements[self.model.supports[e - nb].node][2] * 1e-3
                };
                (e, strain)
            })
            .filter(|&(b, e)| e > 1e-6 && !tried.iter().any(|t| t.1 == b && t.0 == *inactive))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((b, _)) => {
                // aceeași bară nu se reactivează de două ori din aceeași stare
                tried.push((inactive.to_vec(), b));
                inactive[b] = false;
                true
            }
            None => false,
        }
    }

    /// Încărcările pe segmente cu forțele echivalente înclinării, din eforturile axiale `n`
    fn with_sway(&self, base: &[V12], n: &[f64], sway: [f64; 2]) -> Vec<V12> {
        let mut p = base.to_vec();
        for (si, s) in self.mesh.segments.iter().enumerate() {
            let r = &self.mesh.axes_v[s.bar];
            for (q, ax) in [(1, r[1]), (2, r[2])] {
                let slope = r[0][2] * (sway[0] * ax[0] + sway[1] * ax[1]);
                p[si][q] += n[si] * slope;
                p[si][q + 6] -= n[si] * slope;
            }
        }
        p
    }

    fn loads(&self, c: &LoadCase) -> (Vec<V12>, Vec<[f64; 6]>) {
        let ms = &self.mesh;
        let base = segment_loads(c, &ms.axes_v, &ms.lengths, &ms.segments, &ms.bar_segs);
        let mut node_p = vec![[0.0; 6]; self.model.nodes.len()];
        for l in &c.node_loads {
            for q in 0..6 {
                node_p[l.node][q] += l.f[q];
            }
        }
        (base, node_p)
    }

    /// O combinație cu mai multe sensuri ale înclinării. Fără bare doar întinse, rigiditatea se
    /// face o singură dată, cu eforturile axiale ale combinației neînclinate (înclinarea le schimbă
    /// foarte puțin).
    pub fn combinations(&self, c: &LoadCase, sways: &[[f64; 2]], cache: &mut Cache) -> Vec<State> {
        if (0..self.links()).any(|e| self.sign(e).is_some()) {
            return sways
                .iter()
                .map(|&s| self.combination(c, s, cache))
                .collect();
        }
        let s0 = self.combination(c, [0.0, 0.0], cache);
        let inactive = vec![false; self.links()];
        let (base, node_p) = self.loads(c);
        let f = self.factor(s0.stable.then_some(&s0.n[..]), &inactive);
        sways
            .iter()
            .map(|&sw| State {
                result: self.solve(&f, &inactive, &self.with_sway(&base, &s0.n, sw), &node_p),
                ..s0.clone()
            })
            .collect()
    }

    /// O combinație cu încărcarea `c` și înclinarea `sway` = φ·(dx, dy).
    pub fn combination(&self, c: &LoadCase, sway: [f64; 2], cache: &mut Cache) -> State {
        let (base, node_p) = self.loads(c);
        let with_sway = |n: &[f64]| self.with_sway(&base, n, sway);
        let nb = self.model.bars.len();
        let mut inactive = vec![false; self.links()];
        let nonlinear = (0..self.links()).any(|e| self.sign(e).is_some());
        let mut first = |inactive: &Vec<bool>, p: &[V12]| {
            let f = cache
                .0
                .entry(inactive.clone())
                .or_insert_with(|| self.factor(None, inactive));
            self.solve(f, inactive, p, &node_p)
        };
        // ordinul 1
        let mut res = first(&inactive, &base);
        let mut n = self.axial(&res);
        let mut converged = true;
        let mut tried = Vec::new();
        if nonlinear {
            converged = false;
            for _ in 0..60 {
                res = first(&inactive, &with_sway(&n));
                n = self.axial(&res);
                if !self.update_set(&res, &mut inactive, &mut tried) {
                    converged = true;
                    break;
                }
            }
        }
        // ordinul 2
        let mut stable = true;
        let mut settled = false;
        for _ in 0..12 {
            let f = self.factor(Some(&n), &inactive);
            if f.negative > 0 {
                stable = false;
                break;
            }
            let r = self.solve(&f, &inactive, &with_sway(&n), &node_p);
            let n1 = self.axial(&r);
            let big = n1.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
            let diff = n
                .iter()
                .zip(&n1)
                .fold(0.0_f64, |a, (x, y)| a.max((x - y).abs()));
            n = n1;
            res = r;
            let changed = nonlinear && self.update_set(&res, &mut inactive, &mut tried);
            if !changed && diff <= 0.01 * big + 1e-6 {
                settled = true;
                break;
            }
        }
        State {
            result: res,
            slack: (0..nb).filter(|&b| inactive[b]).collect(),
            lifted: (nb..inactive.len())
                .filter(|&e| inactive[e])
                .map(|e| e - nb)
                .collect(),
            converged: converged && (settled || !stable),
            stable,
            n,
        }
    }

    /// Factorul critic α_cr al stării: de câte ori pot crește toate eforturile axiale până la
    /// pierderea stabilității. `None` dacă e peste `cap`.
    pub fn critical_factor(&self, s: &State, cap: f64) -> Option<f64> {
        let mut inactive = vec![false; self.links()];
        for &b in &s.slack {
            inactive[b] = true;
        }
        for &k in &s.lifted {
            inactive[self.model.bars.len() + k] = true;
        }
        let unstable = |a: f64| {
            let n: Vec<f64> = s.n.iter().map(|x| x * a).collect();
            self.factor(Some(&n), &inactive).negative > 0
        };
        if !unstable(cap) {
            return None;
        }
        let (mut lo, mut hi) = (cap * 1e-4, cap);
        while hi / lo > 1.001 {
            let mid = (lo * hi).sqrt();
            if unstable(mid) {
                hi = mid
            } else {
                lo = mid
            }
        }
        Some(lo)
    }
}
