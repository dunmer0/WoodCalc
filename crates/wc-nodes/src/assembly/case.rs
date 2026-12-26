//! O ipoteză de încărcare a ansamblului: echilibrul pieselor pe arcurile tijelor și pe contacte,
//! eforturile din plăci (element finit) și verificările.

use crate::brittle::{block_shear, splitting};
use crate::geometry::P2;
use crate::node::{closest_pair, hole_steel};
use crate::solver::solve_dense;
use crate::steel::{fillet_rd, GAMMA_M0};
use wc_common::{v, CheckResult};
use wc_connections::axial::{axial_capacity, GAMMA_M2};
use wc_connections::fastener::{Fastener, FastenerKind};
use wc_connections::joint::fastener_shear;
use wc_connections::spacing::{k_ef, min_spacing};
use wc_materials::coefficients::{gamma_m, k_mod, GAMMA_M_CONNECTIONS};

use super::*;

/// Matricea 3×6 care dă deplasarea punctului `p` din (t, θ) ale corpului cu referința `o`.
fn tmat(p: V3, o: V3) -> [[f64; 6]; 3] {
    let r = sub3(p, o);
    // d = t + θ × r = t − r × θ
    [
        [1.0, 0.0, 0.0, 0.0, r[2], -r[1]],
        [0.0, 1.0, 0.0, -r[2], 0.0, r[0]],
        [0.0, 0.0, 1.0, r[1], -r[0], 0.0],
    ]
}

/// Arc 3D: rigiditatea laterală (în planul ⟂ n) și axială.
fn spring_k(nrm: V3, k_lat: f64, k_ax: f64) -> [[f64; 3]; 3] {
    let mut k = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let nn = nrm[i] * nrm[j];
            k[i][j] = k_lat * ((if i == j { 1.0 } else { 0.0 }) - nn) + k_ax * nn;
        }
    }
    k
}

fn mat_vec(k: &[[f64; 3]; 3], d: V3) -> V3 {
    [dot3(k[0], d), dot3(k[1], d), dot3(k[2], d)]
}

/// Unghiul 0…90° dintre o direcție și fibre.
fn alpha_to(e: V3, f: V3) -> f64 {
    let n = norm3(f);
    if n < 1e-12 {
        return 0.0;
    }
    (dot3(e, f).abs() / n).clamp(0.0, 1.0).acos().to_degrees()
}

/// Fv,Rd al unei tije (toate planurile) la unghiul α [N], și dacă modul e ductil.
fn lateral_rd(f: &Fx, kef: (usize, f64), alpha: f64, kmod: f64) -> (f64, bool, String) {
    let fs = fastener_shear(&f.js, alpha, 0.0);
    let k = if kef.0 > 1 {
        k_ef(&f.js.fastener, kef.0, kef.1, alpha)
    } else {
        1.0
    };
    let (mode, ductile) = fs
        .cap
        .modes
        .iter()
        .min_by(|a, b| a.value.total_cmp(&b.value))
        .map(|m| (m.name.clone(), m.ductile))
        .unwrap_or_default();
    (
        kmod * fs.planes as f64 * fs.cap.f_v_rk * k / GAMMA_M_CONNECTIONS,
        ductile,
        mode,
    )
}

/// Un punct de contact pe fața de capăt a unei piese.
pub(super) struct Cp {
    member: usize,
    pub(super) plate: usize,
    pub(super) p: V3,
    pub(super) dir: V3,
    k: f64,
}

/// Contactele: 5 × 5 puncte pe fața de capăt, aduse în lungul axei pe fața plăcii.
pub(super) fn contact_points(sp: &AssemblySpec, pr: &Prepared) -> Vec<Cp> {
    let nm = sp.members.len();
    let mut cps: Vec<Cp> = Vec::new();
    for ct in &sp.contacts {
        if ct.member >= nm || ct.plate >= sp.plates.len() {
            continue;
        }
        let m = &sp.members[ct.member];
        let (_, nh, bd) = pr.mframes[ct.member];
        let pf = &pr.frames[ct.plate];
        let side = if pf.local(m.origin)[2] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let dir = scale3(pf.n, side);
        let n = 5;
        let k = 100.0 * m.b * m.h / (n * n) as f64;
        for i in 0..n {
            for j in 0..n {
                let y = (i as f64 / (n - 1) as f64 - 0.5) * m.h;
                let z = (j as f64 / (n - 1) as f64 - 0.5) * m.b;
                // punctul feței de capăt adus în lungul axei pe fața plăcii (capăt tăiat
                // paralel cu placa)
                let p0 = add3(m.origin, add3(scale3(nh, y), scale3(bd, z)));
                let (e, _, _) = pr.mframes[ct.member];
                let den = dot3(e, pf.n);
                let gap = pf.local(p0)[2] - side * sp.plates[ct.plate].t / 2.0;
                let p = if den.abs() > 0.1 {
                    sub3(p0, scale3(e, gap / den))
                } else {
                    p0
                };
                cps.push(Cp {
                    member: ct.member,
                    plate: ct.plate,
                    p,
                    dir,
                    k,
                });
            }
        }
    }
    cps
}

/// Cedările fragile ale lemnului: despicarea (EC5 8.1.4) și ruperea în bloc (Anexa A).
/// `on_timber` = forța laterală a fiecărei tije pe lemn [N].
fn brittle_checks(
    sp: &AssemblySpec,
    pr: &Prepared,
    mi: usize,
    on_timber: &[V3],
    kmod: f64,
    out: &mut Vec<CheckResult>,
) {
    /// Sub atât [N] forța e zgomot numeric
    const NOISE: f64 = 1.0;
    let m = &sp.members[mi];
    let (e, nh, bd) = pr.mframes[mi];
    let props = m.material.props();
    // tijele piesei pe grupuri, cu fața străpunsă: direcția y a feței și lățimea piesei ⟂ pe ea
    struct Set {
        fx: Vec<usize>,
        on_b: bool,
        s: (f64, f64),
    }
    let mut sets: Vec<Set> = Vec::new();
    for gi in (0..sp.groups.len()).filter(|&g| sp.groups[g].member == mi) {
        let fx: Vec<usize> = (0..pr.fx.len()).filter(|&i| pr.fx[i].group == gi).collect();
        let Some(&first) = fx.first() else { continue };
        let f0 = &pr.fx[first];
        // fața laterală (y pe h) sau fața de sus / de jos (y pe b)
        let on_b = dot3(f0.nrm, bd).abs() < dot3(f0.nrm, nh).abs();
        let s = fx
            .iter()
            .map(|&i| pr.fx[i].s)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |a, s| {
                (a.0.min(s), a.1.max(s))
            });
        // ruperea în bloc: pe fiecare față, cu forța dusă de tijele ei
        if !m.continuous {
            let n = -fx.iter().map(|&i| dot3(on_timber[i], e)).sum::<f64>();
            let pts: Vec<P2> = fx.iter().map(|&i| [pr.fx[i].s, pr.fx[i].y]).collect();
            if n > NOISE {
                out.extend(block_shear(
                    &f0.js,
                    &pts,
                    n,
                    1.0,
                    wc_common::units::in_n_mm2(props.f_t0_k),
                    wc_common::units::in_n_mm2(props.f_v_k),
                    kmod,
                    format!(
                        "Ruperea în bloc a lemnului din dreptul tijelor ({})",
                        sp.plates[sp.groups[gi].plate].name
                    ),
                ));
            }
        }
        // despicarea: grupurile din același loc (cele două fețe) împing împreună
        let near = |q: &Set| {
            let depth = if on_b { m.b } else { m.h };
            q.on_b == on_b && s.0 - q.s.1 < depth && q.s.0 - s.1 < depth
        };
        let mut joined = Set { fx, on_b, s };
        while let Some(k) = sets.iter().position(near) {
            let q = sets.swap_remove(k);
            joined.s = (joined.s.0.min(q.s.0), joined.s.1.max(q.s.1));
            joined.fx.extend(q.fx);
        }
        sets.push(joined);
    }
    for q in &sets {
        let (dir, depth, width) = if q.on_b {
            (bd, m.b, m.h)
        } else {
            (nh, m.h, m.b)
        };
        let fy: f64 = q.fx.iter().map(|&i| dot3(on_timber[i], dir)).sum();
        if fy.abs() > NOISE {
            out.extend(splitting(
                width,
                depth,
                q.fx.iter().map(|&i| pr.fx[i].y),
                fy,
                if m.continuous { 0.5 } else { 1.0 },
                kmod,
                &m.name,
            ));
        }
    }
}

pub(super) fn run_case(
    sp: &AssemblySpec,
    pr: &Prepared,
    c: &AsmCase,
    notes: &mut Vec<String>,
) -> AsmCaseResult {
    run_case_with(sp, pr, pr.shell.as_ref(), c, notes)
}

/// Ipoteza cu un model FE al oțelului dat (cel elastic sau unul plastificat).
pub(super) fn run_case_with(
    sp: &AssemblySpec,
    pr: &Prepared,
    sh: Option<&shellfe::ShellModel>,
    c: &AsmCase,
    notes: &mut Vec<String>,
) -> AsmCaseResult {
    let nm = sp.members.len();
    let ndof = 6 * nm + pr.nd;
    let mut groups: Vec<(String, Vec<CheckResult>)> = Vec::new();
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
    let mut conc_on: Vec<bool> = sh.map(|s| vec![true; s.conc.len()]).unwrap_or_default();
    let mut anch_on: Vec<bool> = sh.map(|s| vec![true; s.anch.len()]).unwrap_or_default();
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
    let pm_disp = |q: &[f64], pm: &[(usize, V3)]| -> V3 {
        pm.iter()
            .fold([0.0; 3], |a, &(d, c)| add3(a, scale3(c, q[d])))
    };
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
    let rel_n = |q: &[f64], i: usize| -> f64 { dot3(pm_disp(q, &cpms[i]), cps[i].dir) };

    let nf = pr.fx.len();
    let mut k_lat: Vec<f64> = pr.fx.iter().map(|f| f.k_lat).collect();
    let mut active: Vec<bool> = vec![true; cps.len()];
    let mut q = vec![0.0; ntot];
    let mut converged = false;
    let mut singular = false;
    let mut caps: Vec<(f64, bool, String, f64)> = vec![(0.0, false, String::new(), 0.0); nf];
    for it in 0..150 {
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
            let d = pm_disp(&q, &pms[i][kp_]);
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
        let fn_ = cp.k * rel_n(&q, i); // < 0: compresiune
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
    // echilibrul pieselor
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

    // ---- lemnul și tijele ----
    let mut timber_util: Vec<Vec<f64>> = Vec::new();
    for (mi, m) in sp.members.iter().enumerate() {
        let mut ch: Vec<CheckResult> = Vec::new();
        let (e, _, _) = pr.mframes[mi];
        let props = m.material.props();
        let rho_k = wc_common::units::in_kg_m3(props.rho_k);
        let gm_t = gamma_m(m.material.kind());
        for (gi, g) in sp.groups.iter().enumerate() {
            if g.member != mi {
                continue;
            }
            let idx: Vec<usize> = (0..nf).filter(|&i| pr.fx[i].group == gi).collect();
            if idx.is_empty() {
                continue;
            }
            let title = format!(
                "{} Ø{} în {} ({})",
                g.fastener.kind.label(),
                g.fastener.d,
                sp.plates[g.plate].name,
                match g.layout {
                    AsmLayout::Single => "o tăietură",
                    AsmLayout::Through { .. } => "plăci pe ambele fețe",
                    AsmLayout::Slot => "placă în fantă",
                }
            );
            // capacitatea laterală (+ axială)
            let worst = idx
                .iter()
                .copied()
                .max_by(|&a, &b| fres[a].utilization.total_cmp(&fres[b].utilization))
                .unwrap_or(idx[0]);
            let r = &fres[worst];
            let f = &pr.fx[worst];
            let fk = g.fastener.kind;
            let lat_u = r.utilization;
            let mut u = lat_u;
            let mut vals = vec![
                v("F_v,Ed", r.f_lat, "kN"),
                v("α", r.alpha, "°"),
                v("F_v,Rd", r.rd, "kN"),
                v("kmod", kmods[mi], ""),
            ];
            let axial_kind = matches!(
                fk,
                FastenerKind::Screw | FastenerKind::NailRing | FastenerKind::NailSmooth
            ) || (fk == FastenerKind::Bolt && g.layout == AsmLayout::Single);
            if axial_kind && g.layout == AsmLayout::Single {
                let ang = 90.0 - alpha_to(e, f.nrm);
                let fc90 = wc_common::units::in_n_mm2(props.f_c90_k);
                let ax = axial_capacity(&g.fastener, rho_k, 2000.0, f.t_pen, 1e3, ang, fc90);
                let rax = (kmods[mi] * ax.f_ax_rk / GAMMA_M_CONNECTIONS).min(ax.steel_rd);
                let fax_max = idx.iter().map(|&i| fres[i].f_ax).fold(0.0, f64::max);
                let ua = ratio(fax_max * 1000.0, rax);
                u = match fk {
                    FastenerKind::NailSmooth => lat_u + ua,
                    FastenerKind::Bolt => lat_u.max(ua),
                    _ => (lat_u * lat_u + ua * ua).sqrt(),
                };
                vals.push(v("F_ax,Ed", fax_max, "kN"));
                vals.push(v("F_ax,Rd", rax / 1000.0, "kN"));
            }
            ch.push(CheckResult::new_or_zero(
                if axial_kind && g.layout == AsmLayout::Single {
                    "EC5 8.2.3, 8.7.3"
                } else {
                    "EC5 8.2.3"
                },
                format!("{title}: tija cea mai solicitată"),
                u,
                vals,
            ));
            // distanțele (EC5 Tabel 8.2 / 8.4 / 8.5), la unghiul și sensul forței din ipoteză
            let spacing_on = match sp.spacing {
                SpacingCheck::All => true,
                SpacingCheck::Loaded => lat_u >= 0.10,
                SpacingCheck::Off => false,
            };
            if !spacing_on {
                continue;
            }
            let steel = true;
            let mut req = [0.0f64; 4];
            let mut have = [f64::INFINITY; 4];
            for &i in &idx {
                let fi = &pr.fx[i];
                let fl = fres[i].f_lat;
                let alpha = fres[i].alpha;
                let ms = min_spacing(&g.fastener, rho_k, alpha, steel);
                req[0] = req[0].max(ms.a1);
                req[1] = req[1].max(ms.a2);
                // forța tijei pe lemn: opusă celei pe placă
                let d = pm_disp(&q, &pms[i][0]);
                let to_end = dot3(d, e) < 0.0 && fl > 1e-6;
                let (_, nh, bd) = pr.mframes[mi];
                let wdir = if dot3(fi.nrm, bd).abs() >= dot3(fi.nrm, nh).abs() {
                    nh
                } else {
                    bd
                };
                let to_edge = dot3(d, wdir) * fi.y.signum() > 0.0 && fl > 1e-6;
                if !sp.members[mi].continuous {
                    req[2] = req[2].max(if to_end { ms.a3_t } else { ms.a3_c });
                    have[2] = have[2].min(fi.s);
                }
                req[3] = req[3].max(if to_edge { ms.a4_t } else { ms.a4_c });
                have[3] = have[3].min(fi.face / 2.0 - fi.y.abs());
                for &j in &idx {
                    if j == i || g.staggered {
                        continue;
                    }
                    let fj = &pr.fx[j];
                    if (fj.y - fi.y).abs() < 1.0 {
                        have[0] = have[0].min((fj.s - fi.s).abs());
                    } else {
                        have[1] = have[1].min((fj.y - fi.y).abs());
                    }
                }
            }
            let names = ["a1", "a2", "a3", "a4"];
            let mut us = 0.0f64;
            let mut sv = Vec::new();
            for k in 0..4 {
                if have[k].is_finite() {
                    us = us.max(ratio(req[k], have[k].max(0.0)));
                    sv.push(v(names[k], have[k], "mm"));
                    sv.push(v(&format!("{},min", names[k]), req[k], "mm"));
                }
            }
            if g.staggered {
                let pts: Vec<P2> = idx.iter().map(|&i| [pr.fx[i].s, pr.fx[i].y]).collect();
                if let Some((u, pair)) = closest_pair(&pts, req[0], req[1]) {
                    us = us.max(u);
                    sv.extend(pair);
                }
            }
            if !sv.is_empty() {
                ch.push(CheckResult::new_or_zero(
                    "EC5 Tabel 8.2–8.6",
                    format!("{title}: distanțe minime"),
                    us,
                    sv,
                ));
            }
        }
        brittle_checks(sp, pr, mi, &on_timber, kmods[mi], &mut ch);
        // contactul pe capăt (EC5 6.16)
        for &(cm, cpl, fc) in &contact_force {
            if cm != mi || fc <= 0.0 {
                continue;
            }
            let pf = &pr.frames[cpl];
            let theta = alpha_to(e, pf.n);
            let th = theta.to_radians();
            let a = m.b * m.h / th.cos().max(0.1);
            let sigma = fc / a;
            let fc0d = kmods[mi] * wc_common::units::in_n_mm2(props.f_c0_k) / gm_t;
            let fc90d = kmods[mi] * wc_common::units::in_n_mm2(props.f_c90_k) / gm_t;
            let fca = fc0d / (fc0d / fc90d * th.sin().powi(2) + th.cos().powi(2));
            ch.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                format!("Capătul piesei apasă pe {}", sp.plates[cpl].name),
                ratio(sigma, fca),
                vec![
                    v("F_c", fc / 1000.0, "kN"),
                    v("A", a, "mm²"),
                    v("σc,α,d", sigma, "N/mm²"),
                    v("α", theta, "°"),
                    v("fc,α,d", fca, "N/mm²"),
                ],
            ));
        }
        // întinderea pe secțiunea netă
        let nf_ = c.forces.get(mi).map(|f| f.n).unwrap_or(0.0);
        if nf_ > 0.0 {
            let mut worst = 0.0f64;
            for fi in pr.fx.iter().filter(|f| f.member == mi) {
                let g = &sp.groups[fi.group];
                let hole = match g.fastener.kind {
                    FastenerKind::Bolt => g.fastener.d + 1.0,
                    FastenerKind::Dowel => g.fastener.d,
                    _ if g.fastener.d > 6.0 => g.fastener.d,
                    _ => 0.0,
                };
                let depth = match g.layout {
                    AsmLayout::Single => fi.t_pen,
                    _ => fi.js.member1.t,
                };
                let sec: f64 = pr
                    .fx
                    .iter()
                    .filter(|o| o.member == mi && (o.s - fi.s).abs() < g.fastener.d)
                    .map(|_| hole * depth)
                    .sum();
                let slot = if g.layout == AsmLayout::Slot {
                    (sp.plates[g.plate].t + 2.0) * fi.face
                } else {
                    0.0
                };
                worst = worst.max(sec + slot);
            }
            let an = m.b * m.h - worst;
            let ft = kmods[mi] * wc_common::units::in_n_mm2(props.f_t0_k) / gm_t;
            let s = nf_ * 1000.0 / an.max(1.0);
            ch.push(CheckResult::new_or_zero(
                "EC5 6.1.2",
                "Întinderea pe secțiunea netă",
                ratio(s, ft),
                vec![
                    v("N", nf_, "kN"),
                    v("A_net", an, "mm²"),
                    v("σt,0,d", s, "N/mm²"),
                    v("ft,0,d", ft, "N/mm²"),
                ],
            ));
        }
        if max_slip > sp.slip_limit {
            ch.push(CheckResult::new_or_zero(
                "nod",
                "Lunecarea tijelor plasticizate",
                ratio(max_slip, sp.slip_limit),
                vec![v("δ", max_slip, "mm"), v("δu", sp.slip_limit, "mm")],
            ));
        }
        if let Some((ti, t)) = pr.timber.iter().enumerate().find(|x| x.1.member == mi) {
            let base = 6 * nm + pr.timber[..ti].iter().map(|x| x.k.len()).sum::<usize>();
            let (tc, tu) = t.checks(sp, &q[base..base + t.k.len()], kmods[mi]);
            ch.extend(tc);
            timber_util.push(tu);
        }
        if !ch.is_empty() {
            groups.push((m.name.clone(), ch));
        }
    }

    // ---- plăcile și sudurile ----
    let np = sp.plates.len();
    let fyd = sp.f_y / GAMMA_M0;
    let mut steel_checks: Vec<CheckResult> = Vec::new();
    for &i in &pr.order {
        let pl = &sp.plates[i];
        // strivirea găurilor (EN 1993-1-8 Tabel 3.4, k1 = 2,5, αb = min(e/3d0; 1))
        let mut ub = 0.0f64;
        let mut ub_vals = Vec::new();
        for &(pi, f, p, d) in &plate_bearing {
            if pi != i {
                continue;
            }
            let fake = Fastener::new(FastenerKind::Bolt, d, 0.0, 800.0);
            let d0 = hole_steel(&fake);
            let e = edge_dist(&pl.outline, p);
            let ab = (e / (3.0 * d0)).min(1.0);
            let fb = 2.5 * ab * sp.f_u * d * pl.t / GAMMA_M2;
            let u = ratio(f, fb);
            if u > ub {
                ub = u;
                ub_vals = vec![
                    v("F_b,Ed", f / 1000.0, "kN"),
                    v("e", e, "mm"),
                    v("d0", d0, "mm"),
                    v("αb", ab, ""),
                    v("F_b,Rd", fb / 1000.0, "kN"),
                ];
            }
        }
        if !ub_vals.is_empty() {
            steel_checks.push(CheckResult::new_or_zero(
                "EN 1993-1-8 Tabel 3.4",
                format!("{}: strivirea găurilor", pl.name),
                ub,
                ub_vals,
            ));
        }
    }
    // subarborii (placa și plăcile sudate pe ea, în jos)
    let mut sub_list: Vec<Vec<usize>> = (0..np).map(|i| vec![i]).collect();
    for &i in pr.order.iter().rev() {
        if let Some(p) = sp.plates[i].parent {
            let v = sub_list[i].clone();
            sub_list[p].extend(v);
        }
    }
    // legătura placă → placă-părinte: grupul de suduri cuprinde cordoanele tuturor plăcilor din
    // subarbore care ating placa-părinte (ex. rigidizările pe placa de bază); partea dusă de
    // ele trece direct și nu mai trece prin sudura lor pe placa de deasupra
    let mut transfer: Vec<Wrench> = vec![Wrench::default(); np];
    let mut root_load: Vec<Wrench> = vec![Wrench::default(); np];
    for &c in pr.order.iter().filter(|_| sh.is_none()) {
        let Some(p) = sp.plates[c].parent else {
            continue;
        };
        let pf = &pr.frames[p];
        let mut w = Wrench::default();
        for &y in &sub_list[c] {
            w.add(plate_loads[y]);
            w.f = sub3(w.f, transfer[y].f);
            w.m = sub3(w.m, transfer[y].m);
        }
        let mut cords: Vec<(usize, WLine)> = Vec::new();
        let mut secs: Vec<WLine> = Vec::new();
        let mut fibers: Vec<(usize, P2)> = Vec::new();
        let mut lengths = 0.0;
        for &y in &sub_list[c] {
            for (t, wd) in &pr.welds[y] {
                if *t != p {
                    continue;
                }
                cords.extend(wd.cordons.iter().map(|l| (y, *l)));
                secs.extend(wd.section.iter().copied());
                fibers.extend(wd.fibers.iter().map(|q| (y, *q)));
                lengths += wd.length;
            }
        }
        if cords.is_empty() {
            continue;
        }
        let others: Vec<&str> = {
            let mut o: Vec<usize> = cords.iter().map(|x| x.0).filter(|&y| y != c).collect();
            o.sort();
            o.dedup();
            o.iter().map(|&y| sp.plates[y].name.as_str()).collect()
        };
        let fl = pf.comps(w.f);
        let ml = pf.comps(w.moment_about(pf.o));
        let lines: Vec<WLine> = cords.iter().map(|x| x.1).collect();
        let (field, ok) = line_field(&lines, fl, ml);
        let mut uw = 0.0f64;
        let (mut fmax, mut fr_gov, mut a_gov) = (0.0f64, 0.0, 0.0);
        for (y, l) in &cords {
            let fwr = fillet_rd(sp.plates[*y].weld_a, sp.f_u);
            for q in [l.a, l.b] {
                let f = norm3(field(q));
                if ratio(f, fwr) >= uw {
                    uw = ratio(f, fwr);
                    fmax = f;
                    fr_gov = fwr;
                    a_gov = sp.plates[*y].weld_a;
                }
            }
        }
        let lap = pr.welds[c].iter().any(|(t, wd)| *t == p && wd.lap);
        steel_checks.push(CheckResult::new_or_zero(
            "EN 1993-1-8 4.5.3.3",
            format!(
                "Sudura {}{} pe {} ({})",
                sp.plates[c].name,
                if others.is_empty() {
                    String::new()
                } else {
                    format!(" + {}", others.join(", "))
                },
                sp.plates[p].name,
                if lap {
                    "de jur împrejur"
                } else {
                    "pe ambele fețe"
                }
            ),
            if ok { uw } else { f64::INFINITY },
            vec![
                v("L", lengths, "mm"),
                v("a", a_gov, "mm"),
                v("F", norm3(w.f) / 1000.0, "kN"),
                v("f_w,Ed", fmax, "N/mm"),
                v("F_w,Rd", fr_gov, "N/mm"),
            ],
        ));
        if !ok {
            notes.push(format!(
                "Sudura {} pe {} nu poate prelua momentul (cordoane pe o singură linie).",
                sp.plates[c].name, sp.plates[p].name
            ));
        }
        // ce trece direct prin cordoanele plăcilor de mai jos
        for y in sub_list[c].iter().copied().filter(|&y| y != c) {
            let mut t = Wrench::default();
            for (_, l) in cords.iter().filter(|x| x.0 == y) {
                let len = (l.b[0] - l.a[0]).hypot(l.b[1] - l.a[1]);
                let mid = [(l.a[0] + l.b[0]) / 2.0, (l.a[1] + l.b[1]) / 2.0];
                for (q, k) in [(l.a, 1.0), (mid, 4.0), (l.b, 1.0)] {
                    let fq = field(q);
                    let fg = add3(
                        add3(scale3(pf.u, fq[0]), scale3(pf.v, fq[1])),
                        scale3(pf.n, fq[2]),
                    );
                    t.add(Wrench::at(scale3(fg, len * k / 6.0), pf.to_global(q)));
                }
            }
            transfer[y].add(t);
        }
        // secțiunea plăcilor la sudură (von Mises)
        if !secs.is_empty() {
            let (sf, ok2) = line_field(&secs, fl, ml);
            let mut per: Vec<(usize, f64, f64, f64)> = Vec::new();
            for (y, q) in &fibers {
                let s3 = sf(*q);
                let vm = (s3[2] * s3[2] + 3.0 * (s3[0] * s3[0] + s3[1] * s3[1])).sqrt();
                match per.iter_mut().find(|x| x.0 == *y) {
                    Some(x) if x.1 >= vm => {}
                    Some(x) => *x = (*y, vm, s3[2], s3[0].hypot(s3[1])),
                    None => per.push((*y, vm, s3[2], s3[0].hypot(s3[1]))),
                }
            }
            for (y, vm, sn, st) in per {
                steel_checks.push(CheckResult::new_or_zero(
                    "EN 1993-1-1 6.2.1 (6.1)",
                    format!(
                        "{}: secțiunea plăcii la sudura pe {}",
                        sp.plates[y].name, sp.plates[p].name
                    ),
                    if ok2 { ratio(vm, fyd) } else { f64::INFINITY },
                    vec![
                        v("σ", sn, "N/mm²"),
                        v("τ", st, "N/mm²"),
                        v("σ_vm", vm, "N/mm²"),
                        v("fy/γM0", fyd, "N/mm²"),
                    ],
                ));
            }
        }
    }
    // ce ajunge pe fiecare placă-rădăcină
    for &i in &pr.order {
        if sp.plates[i].parent.is_none() {
            for &y in &sub_list[i] {
                root_load[i].add(plate_loads[y]);
            }
        }
    }
    let mut plate_vm = Vec::new();
    let mut plate_u = Vec::new();
    let mut fe_u = Vec::new();
    let mut fe = FeDigest::default();
    if let Some(s) = sh {
        let u_fe = s.recover(&q[ndof..]);
        plate_u = s.node_disp(&u_fe);
        let (ch, vm, digest) = s.steel_checks(sp, pr, &u_fe);
        steel_checks.extend(ch);
        plate_vm = vm;
        fe_u = u_fe;
        fe = digest;
    }
    if !steel_checks.is_empty() {
        groups.push(("Plăcile și sudurile".into(), steel_checks));
    }

    // ---- reazemele ----
    let mut reaction = Wrench::default();
    let mut bearing_pts: Vec<(P2, f64)> = Vec::new();
    for &i in &pr.order {
        if sp.plates[i].parent.is_some() {
            continue;
        }
        reaction.add(root_load[i]);
        match &sp.anchors {
            Some(a) if sp.anchor_plate == i && sh.is_some_and(|s| !s.anch.is_empty()) => {
                let s = sh.unwrap();
                let (ch, pts) = s.base_checks(sp, pr, a, &q[ndof..], &conc_on, &anch_on);
                bearing_pts = pts;
                groups.push((format!("{}: beton și ancore", sp.plates[i].name), ch));
            }
            Some(a) if sp.anchor_plate == i => {
                let (ch, pts) = base_plate(sp, pr, i, a, &root_load[i], &point_loads, notes);
                bearing_pts = pts;
                groups.push((format!("{}: beton și ancore", sp.plates[i].name), ch));
            }
            _ if support.is_some() => {}
            _ => notes.push(format!(
                "{} nu are ancore: e considerată prinsă rigid (reacțiunea în rezultate).",
                sp.plates[i].name
            )),
        }
    }
    if support.is_some() && sp.anchors.is_none() {
        // reacțiunea = ce trebuie să dea piesa-reazem: minus suma eforturilor aplicate
        reaction = Wrench::default();
        for (i, m) in sp.members.iter().enumerate() {
            let f = [load[6 * i], load[6 * i + 1], load[6 * i + 2]];
            let mm = [load[6 * i + 3], load[6 * i + 4], load[6 * i + 5]];
            let mut w = Wrench::at(f, m.origin);
            w.m = add3(w.m, mm);
            reaction.add(w);
        }
    }
    let mut utilization = groups
        .iter()
        .flat_map(|g| g.1.iter().map(|c| c.utilization))
        .fold(0.0, f64::max);
    if mechanism {
        utilization = f64::INFINITY;
        groups.push((
            "Echilibru".into(),
            vec![CheckResult::new_or_zero(
                "nod",
                "Piesele sunt ținute (fără mecanism)",
                f64::INFINITY,
                vec![v("δ", max_slip, "mm")],
            )],
        ));
    }
    AsmCaseResult {
        name: c.name.clone(),
        duration: c.duration,
        groups,
        fasteners: fres,
        reaction: [
            -reaction.f[0] / 1000.0,
            -reaction.f[1] / 1000.0,
            -reaction.f[2] / 1000.0,
            -reaction.m[0] / 1e6,
            -reaction.m[1] / 1e6,
            -reaction.m[2] / 1e6,
        ],
        bearing: bearing_pts,
        converged,
        mechanism,
        utilization,
        plate_vm,
        timber_util,
        plate_u,
        member_q: (0..nm)
            .map(|i| std::array::from_fn(|k| q[6 * i + k]))
            .collect(),
        fe_u,
        fe_ef: Vec::new(),
        fe,
        alpha_cr: None,
        plate_buckle: Vec::new(),
    }
}
