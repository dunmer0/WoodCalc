//! Sistemul unei ipoteze: legăturile, echilibrul prin iterații și forțele din tije și contacte.

use crate::solver::solve_dense;
use wc_materials::coefficients::k_mod;

use super::*;

impl<'a> System<'a> {
    pub(super) fn new(
        sp: &'a AssemblySpec,
        pr: &'a Prepared,
        sh: Option<&'a shellfe::ShellModel>,
        c: &AsmCase,
    ) -> Self {
        let nm = sp.members.len();
        let ndof = 6 * nm + pr.nd;
        // încărcările pieselor [N, Nmm]
        let mut load = vec![0.0; ndof];
        for (i, m) in sp.members.iter().enumerate() {
            let f = c.forces.get(i).copied().unwrap_or_default();
            let (e, nh, bd) = pr.mframes[i];
            let fv = add3(add3(scale3(e, f.n), scale3(nh, f.v)), scale3(bd, f.vb));
            let mv = add3(scale3(bd, f.m), scale3(nh, f.mb));
            for k in 0..3 {
                load[6 * i + k] = fv[k] * 1000.0;
                load[6 * i + 3 + k] = mv[k] * 1e6;
            }
            let _ = m;
        }
        let kmods: Vec<f64> = sp
            .members
            .iter()
            .map(|m| k_mod(m.material.kind(), sp.service_class, c.duration))
            .collect();

        let cps = contact_points(sp, pr);
        let support = sp.support.filter(|&s| s < nm);
        // piesa metalică liberă și rigidă: 6 grade de libertate proprii (referința în origine)
        let rigid_steel = (sh.is_none() && support.is_some()).then_some(ndof);
        let ntot = ndof + sh.map(|s| s.m).unwrap_or(0) + if rigid_steel.is_some() { 6 } else { 0 };
        if let Some(s) = support {
            for k in 0..6 {
                load[6 * s + k] = 0.0;
            }
        }
        load.resize(ntot, 0.0);
        // interfața FE a punctului k al tijei i, a contactului i (NONE = placă rigidă)
        let pt_if = |i: usize, k: usize| sh.map(|s| s.fast[i][k]).unwrap_or(usize::MAX);
        let ct_if = |i: usize| sh.map(|s| s.contact[i]).unwrap_or(usize::MAX);
        // deplasarea relativă a fiecărui punct de tijă: piesa (corp rigid + deformația locală a
        // lemnului în FE) minus placa (FE) — ca termeni (grad, coeficient 3D)
        let pms: Vec<Vec<Vec<(usize, V3)>>> = pr
            .fx
            .iter()
            .enumerate()
            .map(|(i, f)| {
                f.points
                    .iter()
                    .enumerate()
                    .map(|(k, (_, p))| {
                        let t = tmat(*p, sp.members[f.member].origin);
                        let mut v: Vec<(usize, V3)> = (0..6)
                            .map(|j| (6 * f.member + j, [t[0][j], t[1][j], t[2][j]]))
                            .collect();
                        if let Some((b, e, w)) = pr.fx_delta[i] {
                            v.push((6 * nm + b, e));
                            v.push((6 * nm + b + 1, w));
                        }
                        let fi = pt_if(i, k);
                        if fi != usize::MAX {
                            for c in 0..3 {
                                let mut u = [0.0; 3];
                                u[c] = -1.0;
                                v.push((ndof + fi + c, u));
                            }
                        } else if let Some(sb) = rigid_steel {
                            let ts = tmat(*p, [0.0; 3]);
                            v.extend((0..6).map(|j| (sb + j, [-ts[0][j], -ts[1][j], -ts[2][j]])));
                        }
                        v
                    })
                    .collect()
            })
            .collect();
        // contactele, la fel: piesa minus placa (y în lungul lui dir, sau corpul rigid liber)
        let cpms: Vec<Vec<(usize, V3)>> = cps
            .iter()
            .enumerate()
            .map(|(i, cp)| {
                let t = tmat(cp.p, sp.members[cp.member].origin);
                let mut v: Vec<(usize, V3)> = (0..6)
                    .map(|j| (6 * cp.member + j, [t[0][j], t[1][j], t[2][j]]))
                    .collect();
                let f = ct_if(i);
                if f != usize::MAX {
                    v.push((ndof + f, scale3(cp.dir, -1.0)));
                } else if let Some(sb) = rigid_steel {
                    let ts = tmat(cp.p, [0.0; 3]);
                    v.extend((0..6).map(|j| (sb + j, [-ts[0][j], -ts[1][j], -ts[2][j]])));
                }
                v
            })
            .collect();
        System {
            sp,
            pr,
            sh,
            ndof,
            ntot,
            support,
            load,
            kmods,
            cps,
            pms,
            cpms,
        }
    }

    /// Depărtarea (> 0) sau apropierea contactului `i`, în lungul normalei lui.
    fn rel_n(&self, q: &[f64], i: usize) -> f64 {
        dot3(pm_disp(q, &self.cpms[i]), self.cps[i].dir)
    }

    /// Matricea de rigiditate, cu rigiditățile tijelor și cu legăturile care lucrează acum.
    fn stiffness(
        &self,
        k_lat: &[f64],
        active: &[bool],
        conc_on: &[bool],
        anch_on: &[bool],
    ) -> Vec<Vec<f64>> {
        let System {
            sp,
            pr,
            sh,
            ndof,
            ntot,
            support,
            ref cps,
            ref pms,
            ref cpms,
            ..
        } = *self;
        let nm = sp.members.len();
        let mut kg = vec![vec![0.0; ntot]; ntot];
        for (i, f) in pr.fx.iter().enumerate() {
            let k = spring_k(f.nrm, k_lat[i], f.k_ax);
            for pm in &pms[i] {
                for &(a, ca) in pm {
                    let kc = mat_vec(&k, ca);
                    for &(b, cb) in pm {
                        kg[a][b] += dot3(kc, cb);
                    }
                }
            }
        }
        // lemnul în FE: rigiditatea condensată pe δ
        {
            let mut base = 6 * nm;
            for t in &pr.timber {
                let n2 = t.k.len();
                for a in 0..n2 {
                    for b in 0..n2 {
                        kg[base + a][base + b] += t.k[a][b];
                    }
                }
                base += n2;
            }
        }
        for (i, cp) in cps.iter().enumerate() {
            if active[i] {
                for &(a, ca) in &cpms[i] {
                    let ka = cp.k * dot3(ca, cp.dir);
                    for &(b, cb) in &cpms[i] {
                        kg[a][b] += ka * dot3(cb, cp.dir);
                    }
                }
            }
        }
        if let Some(s) = sh {
            for a in 0..s.m {
                for b in 0..s.m {
                    kg[ndof + a][ndof + b] += s.s[a][b];
                }
            }
            for (k, c) in s.conc.iter().enumerate() {
                if conc_on[k] {
                    kg[ndof + c.0][ndof + c.0] += c.2;
                }
            }
            let nrm = pr.frames[sp.anchor_plate.min(sp.plates.len().saturating_sub(1))].n;
            for (k, &fi) in s.anch.iter().enumerate() {
                let ka = if anch_on[k] { s.ka } else { 0.0 };
                let km = spring_k(nrm, s.ks, ka);
                for a in 0..3 {
                    for b in 0..3 {
                        kg[ndof + fi + a][ndof + fi + b] += km[a][b];
                    }
                }
            }
        }
        // o rigiditate foarte mică pe fiecare grad de libertate (piesele fără legături ies
        // „mecanism” prin deplasări uriașe, nu prin matrice singulară)
        for (i, row) in kg.iter_mut().enumerate() {
            row[i] += 1e-6;
        }
        // piesa-reazem: ținută fix
        if let Some(sm) = support {
            for d in 6 * sm..6 * sm + 6 {
                for (r, row) in kg.iter_mut().enumerate() {
                    row[d] = 0.0;
                    if r == d {
                        row.iter_mut().for_each(|x| *x = 0.0);
                    }
                }
                kg[d][d] = 1.0;
            }
        }
        kg
    }

    /// Echilibrul, prin iterații: tijele ductile trecute de capacitate se înmoaie (rigiditate
    /// secantă), iar contactele, betonul și ancorele lucrează într-un singur sens.
    pub(super) fn solve(&self) -> State {
        let System {
            sp,
            pr,
            sh,
            ndof,
            ntot,
            ref load,
            ref kmods,
            ref cps,
            ref pms,
            ..
        } = *self;
        let rel_n = |q: &[f64], i: usize| self.rel_n(q, i);
        let mut conc_on: Vec<bool> = sh.map(|s| vec![true; s.conc.len()]).unwrap_or_default();
        let mut anch_on: Vec<bool> = sh.map(|s| vec![true; s.anch.len()]).unwrap_or_default();
        let nf = pr.fx.len();
        let mut k_lat: Vec<f64> = pr.fx.iter().map(|f| f.k_lat).collect();
        let mut active: Vec<bool> = vec![true; cps.len()];
        let mut q = vec![0.0; ntot];
        let mut converged = false;
        let mut singular = false;
        let mut caps: Vec<(f64, bool, String, f64)> = vec![(0.0, false, String::new(), 0.0); nf];
        for it in 0..150 {
            let kg = self.stiffness(&k_lat, &active, &conc_on, &anch_on);
            // F_resort pe piesă = −K·d ⇒ K·q = încărcarea
            let Some(sol) = solve_dense(kg, load.clone()) else {
                singular = true;
                break;
            };
            q = sol;
            let mut change = 0.0f64;
            let mut new_k = k_lat.clone();
            for (i, f) in pr.fx.iter().enumerate() {
                // deplasarea laterală medie a tijei
                let mut dl = [0.0; 3];
                for (kp_, _) in f.points.iter().enumerate() {
                    let d = pm_disp(&q, &pms[i][kp_]);
                    let lat = sub3(d, scale3(f.nrm, dot3(d, f.nrm)));
                    dl = add3(dl, scale3(lat, 1.0 / f.points.len() as f64));
                }
                let (e, _, _) = pr.mframes[f.member];
                let alpha = alpha_to(e, dl);
                let (rd, ductile, mode) = lateral_rd(f, pr.kef[f.group], alpha, kmods[f.member]);
                caps[i] = (rd, ductile, mode, alpha);
                let springs = f.points.len() as f64;
                let fl = f.k_lat * norm3(dl) * springs;
                let kk = if sp.plastic && ductile && fl > rd && norm3(dl) > 0.0 {
                    rd / springs / norm3(dl)
                } else {
                    f.k_lat
                };
                let kk = if it > 10 { 0.5 * (k_lat[i] + kk) } else { kk };
                change = change.max((kk - k_lat[i]).abs() / f.k_lat);
                new_k[i] = kk;
            }
            let mut flips = false;
            for (i, act) in active.iter_mut().enumerate() {
                let a = rel_n(&q, i) < 0.0;
                if a != *act {
                    flips = true;
                    *act = a;
                }
            }
            if let Some(s) = sh {
                for (k, c) in s.conc.iter().enumerate() {
                    let on = q[ndof + c.0] < 0.0;
                    if on != conc_on[k] {
                        conc_on[k] = on;
                        flips = true;
                    }
                }
                let nrm = pr.frames[sp.anchor_plate.min(sp.plates.len().saturating_sub(1))].n;
                for (k, &fi) in s.anch.iter().enumerate() {
                    let on = dot3([q[ndof + fi], q[ndof + fi + 1], q[ndof + fi + 2]], nrm) > 0.0;
                    if on != anch_on[k] {
                        anch_on[k] = on;
                        flips = true;
                    }
                }
            }
            k_lat = new_k;
            if change < 1e-5 && !flips {
                converged = true;
                break;
            }
        }
        State {
            q,
            k_lat,
            active,
            conc_on,
            anch_on,
            caps,
            converged,
            singular,
        }
    }

    /// Forțele din tije și din contacte, pe plăci și pe lemn.
    pub(super) fn forces(&self, st: &State) -> Forces {
        let System {
            sp,
            pr,
            ref cps,
            ref pms,
            ..
        } = *self;
        let State {
            ref q,
            ref k_lat,
            ref active,
            ref caps,
            ..
        } = *st;
        let rel_n = |q: &[f64], i: usize| self.rel_n(q, i);
        let nf = pr.fx.len();
        // forțele pe tije, pe plăci
        let mut plate_loads: Vec<Wrench> = vec![Wrench::default(); sp.plates.len()];
        let mut point_loads: Vec<Vec<(V3, V3)>> = vec![Vec::new(); sp.plates.len()];
        let mut fres: Vec<AsmFastenerResult> = Vec::with_capacity(nf);
        // forța laterală a fiecărei tije pe lemn [N]
        let mut on_timber: Vec<V3> = Vec::with_capacity(nf);
        let mut max_slip = 0.0f64;
        let mut plate_bearing: Vec<(usize, f64, P2, f64)> = Vec::new();
        for (i, f) in pr.fx.iter().enumerate() {
            let ks = spring_k(f.nrm, k_lat[i], f.k_ax);
            let mut flat = [0.0; 3];
            let mut fax = 0.0;
            let mut dl_max = 0.0f64;
            for (kp_, (pi, p)) in f.points.iter().enumerate() {
                let d = pm_disp(q, &pms[i][kp_]);
                let fp = mat_vec(&ks, d); // forța pe placă
                plate_loads[*pi].add(Wrench::at(fp, *p));
                point_loads[*pi].push((fp, *p));
                let lat = sub3(fp, scale3(f.nrm, dot3(fp, f.nrm)));
                flat = add3(flat, lat);
                fax += dot3(fp, f.nrm);
                let dl = sub3(d, scale3(f.nrm, dot3(d, f.nrm)));
                dl_max = dl_max.max(norm3(dl));
                // strivirea găurii din placă
                let fr = &pr.frames[*pi];
                let l = fr.local(*p);
                plate_bearing.push((*pi, norm3(lat), [l[0], l[1]], sp.groups[f.group].fastener.d));
            }
            on_timber.push(scale3(flat, -1.0));
            let (rd, ductile, _, alpha) = caps[i].clone();
            let plastic = sp.plastic && ductile && k_lat[i] < f.k_lat * 0.999;
            if plastic {
                max_slip = max_slip.max(dl_max);
            }
            fres.push(AsmFastenerResult {
                group: f.group,
                f_lat: norm3(flat) / 1000.0,
                f_ax: fax.abs() / 1000.0,
                rd: rd / 1000.0,
                alpha,
                utilization: ratio(norm3(flat), rd),
                plastic,
            });
        }
        let mut contact_force: Vec<(usize, usize, f64)> = Vec::new();
        for (i, cp) in cps.iter().enumerate() {
            if !active[i] {
                continue;
            }
            let fn_ = cp.k * rel_n(q, i); // < 0: compresiune
            let fp = scale3(cp.dir, fn_);
            plate_loads[cp.plate].add(Wrench::at(fp, cp.p));
            point_loads[cp.plate].push((fp, cp.p));
            match contact_force
                .iter_mut()
                .find(|x| x.0 == cp.member && x.1 == cp.plate)
            {
                Some(x) => x.2 += -fn_,
                None => contact_force.push((cp.member, cp.plate, -fn_)),
            }
        }
        Forces {
            plate_loads,
            point_loads,
            fres,
            on_timber,
            max_slip,
            plate_bearing,
            contact_force,
        }
    }

    /// Echilibrul pieselor: fără soluție, cu deplasări uriașe sau cu lunecare peste limită,
    /// ansamblul e un mecanism.
    pub(super) fn mechanism(&self, st: &State, max_slip: f64, notes: &mut Vec<String>) -> bool {
        let sp = self.sp;
        let State {
            ref q,
            converged,
            singular,
            ..
        } = *st;
        let mut mechanism = singular || !converged;
        for (i, m) in sp.members.iter().enumerate() {
            let tr = norm3([q[6 * i], q[6 * i + 1], q[6 * i + 2]]);
            if tr > 50.0 {
                mechanism = true;
                notes.push(format!(
                "{}: piesa nu e ținută în toate direcțiile (deplasare {:.0} mm): adaugă tije sau un contact.",
                m.name, tr
            ));
            }
        }
        if max_slip > sp.slip_limit {
            mechanism = true;
        }
        mechanism
    }
}
