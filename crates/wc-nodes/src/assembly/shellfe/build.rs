//! Construirea modelului de plăci: rețelele, „păianjenii” tijelor și ai ancorelor, numerotarea
//! gradelor de libertate, matricea de rigiditate cu legăturile ei și condensarea pe interfață.

use super::*;

/// Inelul rigid de noduri (care se poate roti) prin care o tijă sau o ancoră se prinde de placă.
struct Spider {
    plate: usize,
    /// Centrul (global)
    c3: V3,
    ring: Vec<usize>,
}

/// Plăcile împărțite în triunghiuri, cu gradele de libertate ale nodurilor lor.
struct Plates<'a> {
    sp: &'a AssemblySpec,
    pr: &'a Prepared,
    /// Placa prinsă cu ancore
    anchored: Option<usize>,
    meshes: Vec<PlateMesh>,
    /// Offsetul gradelor de libertate ale fiecărei plăci (NONE = fixă)
    off: Vec<usize>,
    /// Câte grade de libertate au nodurile plăcilor (6 pe nod)
    nodal: usize,
    /// Grosimea cea mai mare, la care se raportează penalizările
    t_ref: f64,
    /// Penalizarea legăturilor la deplasare și la rotire
    kp: f64,
    kr: f64,
}

/// Păianjenii, cu zonele găurilor lor.
struct Spiders {
    list: Vec<Spider>,
    /// Pe fiecare placă: centrul și raza zonei fiecărei găuri
    holes: Vec<Vec<(P2, f64)>>,
    /// Păianjenul fiecărui punct al fiecărei tije (NONE = placă fixă)
    fasteners: Vec<Vec<usize>>,
    /// Păianjenul fiecărei ancore
    anchors: Vec<usize>,
    /// Rigiditatea ancorei la întindere și la forfecare [N/mm]
    ka: f64,
    ks: f64,
}

/// Numerotarea: întâi gradele care se elimină (nodurile plăcilor, apoi rotirile păianjenilor),
/// după ele cele de interfață, care rămân după condensare.
struct Numbering {
    /// Prima rotire a păianjenilor
    rot0: usize,
    /// Câte grade se elimină
    nb: usize,
    /// Câte grade are interfața
    m: usize,
    /// Interfața (3 translații) a fiecărui păianjen
    sp_if: Vec<usize>,
    /// Interfața fiecărui punct al fiecărei tije (NONE = placă fixă)
    fast: Vec<Vec<usize>>,
    /// Interfața fiecărei ancore
    anch: Vec<usize>,
    /// Piesa liberă: placa, interfața (6 grade), nodurile legate de ea și punctul de referință
    reference: Option<(usize, usize, Vec<usize>, V3)>,
    /// Interfața fiecărui punct de contact (NONE = placă fixă)
    contact: Vec<usize>,
    /// Betonul: (interfață, nodul plăcii, rigiditatea [N/mm], aria aferentă [mm²])
    conc: Vec<(usize, usize, f64, f64)>,
}

/// Ce rămâne după condensare: rigiditatea pe interfață, K_BB⁻¹·K_BI și K_BB factorizată.
struct Condensed {
    s: Vec<Vec<f64>>,
    x: Vec<Vec<f64>>,
    kbb: Skyline,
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
        let plates = Plates::new(sp, pr)?;
        let spiders = plates.spiders();
        let num = plates.numbering(&spiders, cps);

        let mut tr = Triplets::default();
        plates.stiffness(&mut tr, ef_in);
        plates.spider_rows(&mut tr, &spiders, &num);
        plates.reference_rows(&mut tr, &num);
        plates.contact_rows(&mut tr, cps, &num);
        plates.concrete_rows(&mut tr, &num);
        let ties = plates.weld_ties(&mut tr);

        let map = num.renumber(&tr);
        let Condensed { s, x, kbb } = num.condense(tr, &map)?;

        let Plates {
            meshes,
            off,
            kp,
            kr,
            ..
        } = plates;
        let ef = match ef_in {
            Some(e) => e.to_vec(),
            None => meshes.iter().map(|m| vec![1.0; m.tris.len()]).collect(),
        };
        let (free_tri, free_node) = free_zones(&meshes, &spiders.holes);
        Ok(ShellModel {
            meshes,
            off,
            nb: num.nb,
            m: num.m,
            s,
            x,
            fast: num.fast,
            contact: num.contact,
            conc: num.conc,
            anch: num.anch,
            ka: spiders.ka,
            ks: spiders.ks,
            ties,
            kp,
            kr,
            free_tri,
            free_node,
            ef,
            kbb,
            map,
        })
    }
}

impl<'a> Plates<'a> {
    /// Rețeaua fiecărei plăci și gradele de libertate ale nodurilor ei.
    fn new(sp: &'a AssemblySpec, pr: &'a Prepared) -> Result<Self, String> {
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
            let pitch = min_pitch(pr, i);
            // ochiul: după aria plăcii, dar nu mai mare decât pasul minim al tijelor de pe ea;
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
        Ok(Plates {
            sp,
            pr,
            anchored,
            meshes,
            off,
            nodal: nb,
            t_ref,
            kp,
            kr,
        })
    }

    /// Gradul de libertate `c` (0–2 deplasări, 3–5 rotiri) al nodului `n` de pe placa `pl`.
    fn dof(&self, pl: usize, n: usize, c: usize) -> usize {
        if self.off[pl] == NONE {
            NONE
        } else {
            self.off[pl] + 6 * n + c
        }
    }

    /// Inelul de noduri din jurul punctului `c` al plăcii `pl`, pentru o tijă de diametru `d`.
    fn ring(&self, pl: usize, c: P2, d: f64) -> Vec<usize> {
        let mesh = &self.meshes[pl];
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
    }

    /// Păianjenii tijelor și ai ancorelor.
    fn spiders(&self) -> Spiders {
        let Plates {
            sp,
            pr,
            anchored,
            ref meshes,
            ref off,
            ..
        } = *self;
        let np = sp.plates.len();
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
                let rr = hole_zone(d, meshes[pl].h);
                holes[pl].push((c, rr));
                if off[pl] == NONE {
                    v.push(NONE);
                    continue;
                }
                v.push(spiders.len());
                spiders.push(Spider {
                    plate: pl,
                    c3: p3,
                    ring: self.ring(pl, c, d),
                });
            }
            fsp.push(v);
        }
        let mut asp: Vec<usize> = Vec::new();
        let (mut ka, mut ks) = (0.0, 0.0);
        if let (Some(ap), Some(a)) = (anchored, sp.anchors.as_ref()) {
            let pl = &sp.plates[ap];
            let des_h = a.design.as_ref().map(|d| d.h_ef).unwrap_or(10.0 * a.d);
            ka = E_STEEL * crate::steel::stress_area(a.d) / (des_h + pl.t);
            ks = ka;
            for p in &a.positions {
                let rr = hole_zone(a.d, meshes[ap].h);
                holes[ap].push((*p, rr));
                asp.push(spiders.len());
                spiders.push(Spider {
                    plate: ap,
                    c3: pr.frames[ap].to_global(*p),
                    ring: self.ring(ap, *p, a.d),
                });
            }
        }
        Spiders {
            list: spiders,
            holes,
            fasteners: fsp,
            anchors: asp,
            ka,
            ks,
        }
    }

    /// Numerotarea rotirilor păianjenilor și a interfeței.
    fn numbering(&self, spiders: &Spiders, cps: &[Cp]) -> Numbering {
        let Plates {
            sp,
            pr,
            anchored,
            ref meshes,
            ref off,
            ..
        } = *self;
        // rotirile păianjenilor: interne, după nodurile plăcilor
        let rot0 = self.nodal;
        let nb = rot0 + 3 * spiders.list.len();

        // ---- interfața ----
        let mut m = 0;
        let sp_if: Vec<usize> = spiders
            .list
            .iter()
            .map(|_| {
                m += 3;
                m - 3
            })
            .collect();
        let fast: Vec<Vec<usize>> = spiders
            .fasteners
            .iter()
            .map(|v| {
                v.iter()
                    .map(|&s| if s == NONE { NONE } else { sp_if[s] })
                    .collect()
            })
            .collect();
        let anch: Vec<usize> = spiders.anchors.iter().map(|&s| sp_if[s]).collect();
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
                let ring = self.ring(r, c, 0.0);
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
        Numbering {
            rot0,
            nb,
            m,
            sp_if,
            fast,
            anch,
            reference,
            contact,
            conc,
        }
    }

    /// Rigiditatea triunghiurilor, adusă în axele globale.
    fn stiffness(&self, tr: &mut Triplets, ef_in: Option<&[Vec<f64>]>) {
        let Plates {
            sp,
            pr,
            ref meshes,
            ref off,
            ..
        } = *self;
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
                                let (r, c) = (self.dof(pl, na, ca + i), self.dof(pl, nbb, cb + j));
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
                    tr.add(self.dof(pl, n, c), self.dof(pl, n, c), 1e-6 * E_STEEL * t);
                    tr.add(
                        self.dof(pl, n, c + 3),
                        self.dof(pl, n, c + 3),
                        1e-6 * E_STEEL * t * t * t,
                    );
                }
            }
        }
    }

    /// Păianjenii: u_n − u_m − θ_m × r = 0 pe fiecare nod al inelului.
    fn spider_rows(&self, tr: &mut Triplets, spiders: &Spiders, num: &Numbering) {
        let Plates {
            pr,
            ref meshes,
            kp,
            t_ref,
            ..
        } = *self;
        for (si, s) in spiders.list.iter().enumerate() {
            let rot = num.rot0 + 3 * si;
            let im = num.gi(num.sp_if[si]);
            let fr = &pr.frames[s.plate];
            for &n in &s.ring {
                let r = sub3(fr.to_global(meshes[s.plate].nodes[n]), s.c3);
                for k in 0..3 {
                    let ct = cross_terms(rot, r, k);
                    let row = vec![
                        (self.dof(s.plate, n, k), 1.0),
                        (im + k, -1.0),
                        (ct[0].0, -ct[0].1),
                        (ct[1].0, -ct[1].1),
                    ];
                    add_row(tr, &row, kp);
                }
            }
            for k in 0..3 {
                tr.add(rot + k, rot + k, 1e-6 * E_STEEL * t_ref.powi(3));
            }
        }
    }

    /// Piesa liberă: nodurile din mijlocul plăcii-rădăcină urmăresc referința de pe interfață.
    fn reference_rows(&self, tr: &mut Triplets, num: &Numbering) {
        let Plates {
            pr, ref meshes, kp, ..
        } = *self;
        if let Some((r, iface, ring, c3)) = &num.reference {
            let fr = &pr.frames[*r];
            let rot = num.gi(iface + 3);
            for &n in ring {
                let rr = sub3(fr.to_global(meshes[*r].nodes[n]), *c3);
                for k in 0..3 {
                    let ct = cross_terms(rot, rr, k);
                    let row = vec![
                        (self.dof(*r, n, k), 1.0),
                        (num.gi(*iface) + k, -1.0),
                        (ct[0].0, -ct[0].1),
                        (ct[1].0, -ct[1].1),
                    ];
                    add_row(tr, &row, kp);
                }
            }
        }
    }

    /// Contactele: y − Σ N_i·dir·u_i = 0.
    fn contact_rows(&self, tr: &mut Triplets, cps: &[Cp], num: &Numbering) {
        let Plates {
            pr, ref meshes, kp, ..
        } = *self;
        for (ci, cp) in cps.iter().enumerate() {
            if num.contact[ci] == NONE {
                continue;
            }
            let l = pr.frames[cp.plate].local(cp.p);
            let (t3, w) = locate(&meshes[cp.plate], [l[0], l[1]]);
            let mut row = vec![(num.gi(num.contact[ci]), 1.0)];
            for (k, &n) in t3.iter().enumerate() {
                for c in 0..3 {
                    row.push((self.dof(cp.plate, n, c), -w[k] * cp.dir[c]));
                }
            }
            add_row(tr, &row, kp);
        }
    }

    /// Betonul: y − n·u = 0 sub fiecare nod al plăcii cu ancore.
    fn concrete_rows(&self, tr: &mut Triplets, num: &Numbering) {
        let Plates {
            pr, anchored, kp, ..
        } = *self;
        if let Some(ap) = anchored {
            let nrm = pr.frames[ap].n;
            for &(iface, n, _, _) in &num.conc {
                let mut row = vec![(num.gi(iface), 1.0)];
                for c in 0..3 {
                    row.push((self.dof(ap, n, c), -nrm[c]));
                }
                add_row(tr, &row, kp);
            }
        }
    }

    /// Sudurile: nodurile muchiei copilului urmăresc fața plăcii-țintă.
    fn weld_ties(&self, tr: &mut Triplets) -> Vec<Tie> {
        let Plates {
            pr,
            ref meshes,
            kp,
            kr,
            ..
        } = *self;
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
                            let mut row = vec![(self.dof(c, n, k3), 1.0)];
                            for (j, &pn) in t3.iter().enumerate() {
                                row.push((self.dof(*target, pn, k3), -wt[j]));
                                let base = self.dof(*target, pn, 3);
                                if base != NONE {
                                    for (d, v) in cross_terms(base, r, k3) {
                                        row.push((d, -wt[j] * v));
                                    }
                                }
                            }
                            rows.push(row);
                        }
                        for k3 in 0..3 {
                            let mut row = vec![(self.dof(c, n, 3 + k3), 1.0)];
                            for (j, &pn) in t3.iter().enumerate() {
                                row.push((self.dof(*target, pn, 3 + k3), -wt[j]));
                            }
                            rows.push(row);
                        }
                        for (k3, row) in rows.iter().enumerate() {
                            add_row(tr, row, if k3 < 3 { kp } else { kr });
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
        ties
    }
}

impl Numbering {
    /// Gradul din matrice al gradului de interfață `i`.
    fn gi(&self, i: usize) -> usize {
        self.nb + i
    }

    /// Renumerotarea gradelor eliminate (Cuthill–McKee invers) pe „unități” (nod de placă = 6
    /// grade, rotirea unui păianjen = 3 grade), ca profilul matricei să rămână îngust. Întoarce
    /// harta numerotare inițială → numerotare nouă.
    fn renumber(&self, tr: &Triplets) -> Vec<usize> {
        let (rot0, nb) = (self.rot0, self.nb);
        let unit_of = |d: usize| -> usize {
            if d < rot0 {
                d / 6
            } else {
                rot0 / 6 + (d - rot0) / 3
            }
        };
        let nu = rot0 / 6 + (nb - rot0) / 3;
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
        map
    }

    /// Condensarea statică pe interfață, cu gradele eliminate în numerotarea `map`.
    fn condense(&self, mut tr: Triplets, map: &[usize]) -> Result<Condensed, String> {
        let (nb, m) = (self.nb, self.m);
        let remap = |d: usize| if d < nb { map[d] } else { d };
        for t in tr.t.iter_mut() {
            let (a, b) = (remap(t.0), remap(t.1));
            *t = (a.max(b), a.min(b), t.2);
        }
        let Blocks {
            mut kbb,
            mut kib,
            kii,
        } = tr.blocks(nb, m);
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
        let s = condensed(kii, &kib, &x);
        Ok(Condensed { s, x, kbb })
    }
}

/// Pasul minim dintre punctele tijelor de pe placa `i`.
fn min_pitch(pr: &Prepared, i: usize) -> f64 {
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
    pitch
}

/// Raza zonei din jurul unei găuri de diametru `d`, pe o rețea cu ochiul `h`: acolo tensiunile
/// sunt ale păianjenului, nu ale plăcii, și nu intră în verificare.
fn hole_zone(d: f64, h: f64) -> f64 {
    (d + 2.0).max(0.6 * (d + 2.0).max(0.75 * h) + 0.5 * h)
}

/// Triunghiurile (după centrul lor) și nodurile fiecărei plăci din afara zonelor găurilor.
fn free_zones(meshes: &[PlateMesh], holes: &[Vec<(P2, f64)>]) -> (Vec<Vec<bool>>, Vec<Vec<bool>>) {
    let outside = |pl: usize, p: P2| {
        !holes[pl]
            .iter()
            .any(|(h, r): &(P2, f64)| (p[0] - h[0]).hypot(p[1] - h[1]) < *r)
    };
    let free_tri = meshes
        .iter()
        .enumerate()
        .map(|(pl, m)| m.tris.iter().map(|t3| outside(pl, centre(m, t3))).collect())
        .collect();
    let free_node = meshes
        .iter()
        .enumerate()
        .map(|(pl, m)| m.nodes.iter().map(|&p| outside(pl, p)).collect())
        .collect();
    (free_tri, free_node)
}
