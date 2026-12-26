//! Placa de bază pe beton: zona comprimată, ancorele întinse și efectul de pârghie.

use crate::anchors::{check_group, GroupLoad};
use crate::geometry::{inside, P2};
use crate::shoe::Anchors;
use crate::steel::{bearing_c, f_jd, l_eff_row, t_stub};
use wc_common::{v, CheckResult};

use super::*;

/// Placa de bază pe beton: resorturi de beton pe aria efectivă și ancore. Întoarce verificările
/// și presiunile (pentru desen).
pub(super) fn base_plate(
    sp: &AssemblySpec,
    pr: &Prepared,
    i: usize,
    a: &Anchors,
    w: &Wrench,
    point_loads: &[Vec<(V3, V3)>],
    notes: &mut Vec<String>,
) -> (Vec<CheckResult>, Vec<(P2, f64)>) {
    let pl = &sp.plates[i];
    let f = &pr.frames[i];
    let mut ch = Vec::new();
    let fjd = f_jd(a.f_ck);
    let c = bearing_c(pl.t, sp.f_y, fjd);
    // amprentele: sudurile copiilor (± t/2) și contactele directe
    let mut feet: Vec<(P2, P2, f64)> = Vec::new();
    let mut aw = 0.0f64;
    for (j, ws) in pr.welds.iter().enumerate() {
        for (t, wj) in ws {
            if *t != i {
                continue;
            }
            aw = aw.max(sp.plates[j].weld_a);
            if wj.lap {
                feet.extend(wj.cordons.iter().map(|l| (l.a, l.b, 0.0)));
            } else {
                // mijlocul grosimii: media celor două linii ale secțiunii
                for pair in wj.section.chunks(2) {
                    if let [l0, l1] = pair {
                        let mid = |a: P2, b: P2| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                        feet.push((mid(l0.a, l1.a), mid(l0.b, l1.b), sp.plates[j].t / 2.0));
                    }
                }
            }
        }
    }
    for (pf, p) in &point_loads[i] {
        let _ = pf;
        let l = f.local(*p);
        feet.push(([l[0], l[1]], [l[0], l[1]], 0.0));
    }
    // rețeaua ariei efective
    let (mut u0, mut u1, mut v0, mut v1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for q in &pl.outline {
        u0 = u0.min(q[0]);
        u1 = u1.max(q[0]);
        v0 = v0.min(q[1]);
        v1 = v1.max(q[1]);
    }
    let hc = ((u1 - u0).min(v1 - v0) / 40.0).clamp(2.0, 10.0);
    let mut cells: Vec<P2> = Vec::new();
    let nu = ((u1 - u0) / hc).ceil() as usize;
    let nv = ((v1 - v0) / hc).ceil() as usize;
    for iu in 0..nu {
        for iv in 0..nv {
            let p = [u0 + (iu as f64 + 0.5) * hc, v0 + (iv as f64 + 0.5) * hc];
            if !inside(&pl.outline, p) {
                continue;
            }
            if feet.is_empty() || feet.iter().any(|(a, b, h)| seg_dist(p, *a, *b) <= h + c) {
                cells.push(p);
            }
        }
    }
    let a_eff = cells.len() as f64 * hc * hc;
    let kc = 100.0 * hc * hc;
    let des_h = a.design.as_ref().map(|d| d.h_ef).unwrap_or(10.0 * a.d);
    let ka = crate::fe::E_STEEL * crate::steel::stress_area(a.d) / (des_h + pl.t);
    for p in &a.positions {
        if !inside(&pl.outline, *p) {
            ch.push(CheckResult::new_or_zero(
                "ancore",
                "Ancorele sunt pe placa de bază",
                f64::INFINITY,
                vec![v("u", p[0], "mm"), v("v", p[1], "mm")],
            ));
        }
    }
    // încărcarea pe placă: forța pe care piesa o dă plăcii
    let fl = f.comps(w.f);
    let ml = f.comps(w.moment_about(f.o));
    let rhs = [fl[2], -ml[1], ml[0]];
    let mut conc = vec![true; cells.len()];
    let mut anch = vec![true; a.positions.len()];
    let mut x = [0.0; 3];
    let mut ok = false;
    for _ in 0..60 {
        let mut k = [[0.0; 3]; 3];
        let mut add = |p: P2, kk: f64| {
            let r = [1.0, p[0], p[1]];
            for a_ in 0..3 {
                for b in 0..3 {
                    k[a_][b] += kk * r[a_] * r[b];
                }
            }
        };
        for (j, p) in cells.iter().enumerate() {
            if conc[j] {
                add(*p, kc);
            }
        }
        for (j, p) in a.positions.iter().enumerate() {
            if anch[j] {
                add(*p, ka);
            }
        }
        let (sol, good) = solve3(k, rhs);
        let Some(s) = sol else { break };
        if !good {
            break;
        }
        x = s;
        let dl = |p: &P2| x[0] + x[1] * p[0] + x[2] * p[1];
        let mut flips = false;
        for (j, p) in cells.iter().enumerate() {
            let on = dl(p) < 0.0;
            if on != conc[j] {
                conc[j] = on;
                flips = true;
            }
        }
        for (j, p) in a.positions.iter().enumerate() {
            let on = dl(p) > 0.0;
            if on != anch[j] {
                anch[j] = on;
                flips = true;
            }
        }
        if !flips {
            ok = true;
            break;
        }
    }
    let dl = |p: &P2| x[0] + x[1] * p[0] + x[2] * p[1];
    let mut sigma_max = 0.0f64;
    let mut pts = Vec::new();
    let mut c_force = 0.0;
    for (j, p) in cells.iter().enumerate() {
        let s = if conc[j] {
            (-dl(p) * 100.0).max(0.0)
        } else {
            0.0
        };
        sigma_max = sigma_max.max(s);
        c_force += s * hc * hc;
        pts.push((*p, (s * 100.0).round() / 100.0));
    }
    let tensions: Vec<f64> = a
        .positions
        .iter()
        .enumerate()
        .map(|(j, p)| {
            if anch[j] {
                (ka * dl(p)).max(0.0) / 1000.0
            } else {
                0.0
            }
        })
        .collect();
    if !ok {
        ch.push(CheckResult::new_or_zero(
            "EN 1993-1-8 6.2.5",
            "Placa de bază e în echilibru pe beton și ancore",
            f64::INFINITY,
            vec![v("N", fl[2] / 1000.0, "kN")],
        ));
        return (ch, pts);
    }
    if c_force > 0.0 {
        ch.push(CheckResult::new_or_zero(
            "EN 1993-1-8 6.2.5",
            "Strivirea betonului sub placă (presiunea maximă, elastic)",
            ratio(sigma_max, fjd),
            vec![
                v("C", c_force / 1000.0, "kN"),
                v("A_eff", a_eff, "mm²"),
                v("c", c, "mm"),
                v("σ_max", sigma_max, "N/mm²"),
                v("fjd", fjd, "N/mm²"),
            ],
        ));
    }
    let shear = [fl[0] / 1000.0, fl[1] / 1000.0];
    if ml[2].abs() > 0.05e6 {
        notes.push(format!(
            "{}: torsiune în planul plăcii de {:.2} kNm, neluată pe ancore.",
            pl.name,
            ml[2] / 1e6
        ));
    }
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
            let nn = a.positions.len().max(1) as f64;
            let vs = shear[0].hypot(shear[1]) / nn;
            let tmax = tensions.iter().cloned().fold(0.0, f64::max);
            ch.push(CheckResult::new_or_zero(
                "SR EN 1992-4 (7.55)",
                format!("Ancora cea mai solicitată ({})", a.label),
                crate::steel::anchor_interaction(tmax, n_rd, vs, v_rd),
                vec![
                    v("N_Ed", tmax, "kN"),
                    v("N_Rd", n_rd, "kN"),
                    v("V_Ed", vs, "kN"),
                    v("V_Rd", v_rd, "kN"),
                ],
            ));
        }
    }
    // T-stub în jurul ancorelor întinse
    let n_rd_s = a
        .design
        .as_ref()
        .map(|d| crate::steel::anchor_rd(a.d, d, a.f_ck).n_rd_s)
        .unwrap_or(n_rd)
        * 1000.0;
    let mut ut = 0.0f64;
    let mut tv = Vec::new();
    for (j, p) in a.positions.iter().enumerate() {
        let t = tensions[j] * 1000.0;
        if t <= 0.0 {
            continue;
        }
        let mut m = f64::INFINITY;
        for (aa, bb, h) in &feet {
            m = m.min(seg_dist(*p, *aa, *bb) - h);
        }
        let m = (m - 0.8 * aw * 2f64.sqrt()).max(1.0);
        if !m.is_finite() {
            continue;
        }
        let e = edge_dist(&pl.outline, *p);
        let l = l_eff_row(m, e, 2.0 * std::f64::consts::PI * m);
        let ts = t_stub(l, pl.t, sp.f_y, m, e, 1, n_rd_s);
        let u = ratio(t, ts.f_t_rd);
        if u > ut {
            ut = u;
            tv = vec![
                v("F_t,Ed", t / 1000.0, "kN"),
                v("m", ts.m, "mm"),
                v("l_eff", ts.l_eff, "mm"),
                v("F_T,1,Rd", ts.mode1 / 1000.0, "kN"),
                v("F_T,2,Rd", ts.mode2 / 1000.0, "kN"),
                v("F_T,3,Rd", ts.mode3 / 1000.0, "kN"),
            ];
        }
    }
    if !tv.is_empty() {
        ch.push(CheckResult::new_or_zero(
            "EN 1993-1-8 6.2.4",
            "Placa de bază la încovoiere în jurul ancorei (T-stub)",
            ut,
            tv,
        ));
    }
    (ch, pts)
}
