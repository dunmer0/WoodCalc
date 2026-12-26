//! Diafragma peretelui din plăci colaborante (EC5 9.2.4.2 metoda A, 9.2.4.3 metoda B): panourile
//! pline dintre goluri, capacitatea lor și ancorarea la capete.

use wc_actions::ActionKind;
use wc_common::math::argmax_by;
use wc_common::{v, CheckResult};
use wc_connections::panel::{
    panel_fastener_capacity, panel_fastener_design, panel_fastener_rules, sheet_ci, sheet_counts,
    PanelFastenerCapacity, Sheathing, EDGE_FASTENER_FACTOR,
};

use super::anchorage::anchorage;
use super::context::{WallCtx, WallParts};
use super::{RackingMethod, RackingPanel, RackingResult, RackingSegment, WallError};

/// O față placată: placa, distanța dintre tije [m] și capacitatea unei tije.
type Face = (Sheathing, f64, PanelFastenerCapacity);
/// Capacitatea panourilor [kN] cu toate fețele, perechile (kd, ki,q) și Ff,Rd pe prima față.
type SegCapacity = (Vec<f64>, Vec<(f64, f64)>, f64);
/// Combinația care hotărăște: (gradul de utilizare, numele, Ff,Rd, Fv,Ed, Fv,Rd, capacitățile
/// panourilor, factorii k).
type RackingBest = (f64, String, f64, f64, f64, Vec<f64>, Vec<(f64, f64)>);

/// Forța orizontală din planul peretelui preluată de plăcile de pe fețe.
pub(super) fn sheathing_racking(cx: &WallCtx, out: &mut WallParts) -> Result<(), WallError> {
    let WallCtx {
        inp,
        h,
        s,
        actions,
        loads,
        combos,
        g_idx,
        wall_g,
        st,
        sheathed,
        facade,
        facade_action,
        ..
    } = *cx;
    let na = actions.len();

    if !sheathed {
        return Err(WallError::Geometry(
            "peretele preia forțe orizontale în plan, dar nu are plăci colaborante".into(),
        ));
    }
    let sh = &inp.sheathing;
    let method = inp.racking.method;
    let (faces, cap, cap2) = sheathed_faces(cx);
    let same_faces = cap2.is_none();
    for (panel, _, c) in faces.iter().take(if same_faces { 1 } else { 2 }) {
        out.rules.extend(panel_fastener_rules(panel, c));
    }
    let mut segments = full_segments(cx)?;
    let rho_frame = wc_common::units::in_kg_m3(st.material.props().rho_k);
    // greutatea permanentă pe metru de perete (q_i la metoda B, cu γG = 1,0)
    let wall_per_m = wall_g / s * h;
    let seg_capacity = |segments: &[RackingSegment], dur, q_i| {
        segment_capacity(cx, &faces, same_faces, segments, dur, q_i)
    };
    // capacitatea / forța pentru fiecare combinație
    let mut best: Option<RackingBest> = None;
    let mut no_kmod = false;
    for c in combos {
        let fv: f64 = c.factors.iter().zip(loads).map(|(f, l)| f * l.h).sum();
        if fv.abs() < 1e-9 {
            continue;
        }
        // q_i: doar acțiunile permanente (γ = 1,0) și efectul net al vântului (9.2.4.3.2(5))
        let q_i: f64 = (0..na)
            .map(|a| {
                if actions[a].kind.is_permanent() {
                    loads[a].q_top + if a == g_idx { wall_per_m } else { 0.0 }
                } else if actions[a].kind == ActionKind::Wind {
                    c.factors[a] * loads[a].q_top_uplift.min(0.0)
                } else {
                    0.0
                }
            })
            .sum();
        let Some((per_seg, kk, ff_rd)) = seg_capacity(&segments, c.duration, q_i) else {
            no_kmod = true;
            continue;
        };
        let rd: f64 = per_seg.iter().sum();
        let u = fv.abs() / rd;
        if best.as_ref().is_none_or(|b| u > b.0) {
            best = Some((u, c.name.clone(), ff_rd, fv.abs(), rd, per_seg, kk));
        }
    }
    if no_kmod {
        return Err(WallError::Geometry(
            "OSB/3 nu se poate folosi în clasa de exploatare 3 (EC5 Tabel 3.1)".into(),
        ));
    }
    if let Some((_, _, _, _, rd, per_seg, kk)) = &best {
        for (k, g) in segments.iter_mut().enumerate() {
            g.share = if *rd > 0.0 { per_seg[k] / rd } else { 0.0 };
            g.f_v_rd = per_seg[k];
            if method == RackingMethod::B {
                g.k_d = Some(kk[k].0);
                g.k_iq = Some(kk[k].1);
            }
        }
    }
    let (u, combo, ff_rd, fv, rd) = best
        .as_ref()
        .map(|b| (b.0, b.1.clone(), b.2, b.3, b.4))
        .unwrap_or((0.0, String::new(), 0.0, 0.0, 0.0));
    let (s0, k_s) = if method == RackingMethod::B {
        let s0 = 9.7 * sh.panel.fastener.d / rho_frame;
        (
            Some(s0),
            Some(1.0 / (0.86 * sh.spacing / 1000.0 / s0 + 0.57)),
        )
    } else {
        (None, None)
    };
    // ancorarea la capete și compresiunea în montantul de capăt, pe acțiuni
    // (panoul cu raportul share·h/L cel mai mare)
    let k_t = |g: &RackingSegment| g.share * h / (g.x2 - g.x1);
    let worst = argmax_by(&segments, k_t).unwrap_or(0);
    let kt = k_t(&segments[worst]);
    let end_trib = s / 2.0;
    let n_end: Vec<f64> = (0..na)
        .map(|a| {
            kt * (loads[a].h.abs() + loads[a].h_ot.abs())
                + (loads[a].q_top + loads[a].q_face) * end_trib
        })
        .collect();
    let t_end: Vec<f64> = (0..na)
        .map(|a| {
            kt * (loads[a].h.abs() + loads[a].h_ot.abs())
                - loads[a].q_top_uplift * end_trib
                - if a == g_idx { wall_g / 2.0 * h } else { 0.0 }
        })
        .collect();
    for g in &mut segments {
        let kg = k_t(g);
        for c in combos {
            let fv: f64 = c
                .factors
                .iter()
                .zip(loads)
                .map(|(f, l)| f * l.h.abs())
                .sum();
            g.f_v_ed = g.f_v_ed.max(fv * g.share);
            let ft: f64 = (0..na)
                .map(|a| {
                    c.factors[a]
                        * (kg * loads[a].h.abs()
                            - loads[a].q_top_uplift * end_trib
                            - if a == g_idx { wall_g / 2.0 * h } else { 0.0 })
                })
                .sum();
            g.f_t_ed = g.f_t_ed.max(ft);
        }
    }
    let checks = racking_checks(cx, &segments, faces.len(), (u, fv, rd, ff_rd), (s0, k_s));
    let seg_w = &segments[worst];
    let per_anchor_h = seg_w.share / (seg_w.x2 - seg_w.x1) * inp.racking.anchor_spacing;
    anchorage(cx, &n_end, &t_end, per_anchor_h, out);

    let max_u = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    let stiffness = racking_stiffness(cx, &faces, &segments);
    out.racking = Some(RackingResult {
        stiffness,
        facade_pressure: facade.0,
        facade_force: facade.1,
        wind_action: facade_action,
        method,
        fastener: cap,
        fastener2: cap2,
        s0,
        k_s,
        segments,
        combination: combo,
        f_f_rd: ff_rd,
        f_v_ed: fv,
        f_v_rd: rd,
        checks,
        max_utilization: max_u,
    });
    Ok(())
}

/// Rigiditatea peretelui la forța orizontală de la talpa de sus [kN/mm]. Fiecare placă b × h care
/// contribuie e un câmp de forfecare cu 1/(G·t)ef = 1/(G·t) + 2·(b + h)·s/(Kser·b·h) (placa în
/// serie cu lunecarea tijelor de pe contur, ca la plăcile din structura 3D); rigiditatea ei e
/// (G·t)ef·b/h, iar plăcile și fețele se adună. Ancorajele și strivirea tălpilor nu sunt cuprinse.
fn racking_stiffness(cx: &WallCtx, faces: &[Face], segments: &[RackingSegment]) -> f64 {
    let h = cx.h;
    let rho = wc_common::units::in_kg_m3(cx.st.material.props().rho_mean);
    faces
        .iter()
        .map(|(panel, spacing, _)| {
            let ks = wc_connections::slip::k_ser(&panel.fastener, rho, Some(rho));
            let sheet = 1.0 / (panel.kind.g_mean() * panel.t);
            segments
                .iter()
                .flat_map(|g| &g.panels)
                .filter(|p| p.counts && p.b > 1e-6)
                .map(|p| {
                    // spacing în m → mm
                    let slip = 2.0 * (p.b + h) * spacing * 1e3 / (ks * p.b * h * 1e3);
                    p.b / h / (sheet + slip)
                })
                .sum::<f64>()
        })
        .sum::<f64>()
        / 1e3
}

/// Fețele placate, cu capacitatea tijelor; `cap2` doar dacă a doua față e altfel decât prima.
fn sheathed_faces(
    cx: &WallCtx,
) -> (
    Vec<Face>,
    PanelFastenerCapacity,
    Option<PanelFastenerCapacity>,
) {
    let (sh, st) = (&cx.inp.sheathing, cx.st);
    let mut faces: Vec<(Sheathing, f64, PanelFastenerCapacity)> = Vec::new();
    let cap = panel_fastener_capacity(&sh.panel, st.material);
    faces.push((sh.panel, sh.spacing / 1000.0, cap.clone()));
    let mut cap2 = None;
    if sh.sides >= 2 {
        match sh.second {
            Some(f2) if f2.panel != sh.panel || (f2.spacing - sh.spacing).abs() > 1e-9 => {
                let c2 = panel_fastener_capacity(&f2.panel, st.material);
                faces.push((f2.panel, f2.spacing / 1000.0, c2.clone()));
                cap2 = Some(c2);
            }
            _ => faces.push(faces[0].clone()),
        }
    }
    (faces, cap, cap2)
}

/// Panourile pline dintre goluri, împărțite în plăci de lățimea dată (EC5 9.2.4.2(2)–(4)).
fn full_segments(cx: &WallCtx) -> Result<Vec<RackingSegment>, WallError> {
    let (inp, h) = (cx.inp, cx.h);
    let (sh, len) = (&inp.sheathing, inp.length);
    let mut cuts: Vec<(f64, f64)> = inp.openings.iter().map(|o| (o.x, o.x + o.width)).collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut segs = Vec::new();
    let mut x = 0.0_f64;
    for (a, b) in cuts.iter().chain(std::iter::once(&(len, len))) {
        if *a > x + 1e-9 {
            segs.push((x, *a));
        }
        x = x.max(*b);
    }
    let pw = if sh.panel_width > 0.0 {
        sh.panel_width
    } else {
        1.25
    };
    let segments: Vec<RackingSegment> = segs
        .iter()
        .map(|&(x1, x2)| {
            let l = x2 - x1;
            let full = ((l / pw) + 1e-9).floor() as usize;
            let mut widths = vec![pw; full];
            let rest = l - full as f64 * pw;
            if rest > 1e-6 {
                widths.push(rest);
            }
            let panels: Vec<RackingPanel> = widths
                .iter()
                .map(|&b| RackingPanel {
                    b,
                    c: sheet_ci(b, h),
                    counts: sheet_counts(b, h),
                })
                .collect();
            let sum_bc = panels.iter().filter(|p| p.counts).map(|p| p.b * p.c).sum();
            RackingSegment {
                x1,
                x2,
                panels,
                sum_bc,
                share: 0.0,
                f_v_ed: 0.0,
                f_t_ed: 0.0,
                f_v_rd: 0.0,
                k_d: None,
                k_iq: None,
            }
        })
        .collect();
    if segments.iter().all(|g| g.sum_bc <= 0.0) {
        return Err(WallError::Geometry(
            "niciun panou plin nu are lățimea ≥ h/4 (EC5 9.2.4.2(2)); diafragma nu are capacitate"
                .into(),
        ));
    }
    Ok(segments)
}

/// Capacitatea fiecărui panou pentru o durată de încărcare și o încărcare verticală q_i [kN/m].
/// `None` dacă placa nu are k_mod în clasa de exploatare a peretelui.
fn segment_capacity(
    cx: &WallCtx,
    faces: &[Face],
    same_faces: bool,
    segments: &[RackingSegment],
    dur: wc_common::LoadDuration,
    q_i: f64,
) -> Option<SegCapacity> {
    let (inp, h, st) = (cx.inp, cx.h, cx.st);
    let (sh, method) = (&inp.sheathing, inp.racking.method);
    let rho_frame = wc_common::units::in_kg_m3(st.material.props().rho_k);
    let mut per_face: Vec<Vec<f64>> = Vec::new();
    let mut ks_ff = (Vec::new(), 0.0);
    for (k, (panel, sp, c)) in faces.iter().enumerate() {
        let ff = panel_fastener_design(c, panel.kind, st.service_class, dur)? / 1000.0;
        let mut row = Vec::new();
        let mut kk = Vec::new();
        for g in segments {
            let b: f64 = g.panels.iter().filter(|p| p.counts).map(|p| p.b).sum();
            match method {
                RackingMethod::A => {
                    row.push(EDGE_FASTENER_FACTOR * ff * g.sum_bc / sp);
                    kk.push((1.0, 1.0));
                }
                RackingMethod::B => {
                    if b <= 0.0 {
                        row.push(0.0);
                        kk.push((0.0, 1.0));
                        continue;
                    }
                    let s0 = 9.7 * panel.fastener.d / rho_frame;
                    let ks = 1.0 / (0.86 * sp / s0 + 0.57);
                    let kd = if b / h <= 1.0 {
                        b / h
                    } else if b <= 4.8 {
                        (b / h).powf(0.4)
                    } else {
                        (4.8 / h).powf(0.4)
                    };
                    let q = q_i.max(0.0);
                    let kiq = 1.0 + (0.083 * q - 0.0008 * q * q) * (2.4 / b).powf(0.4);
                    row.push(ff * b / s0 * kd * kiq * ks);
                    kk.push((kd, kiq));
                }
            }
        }
        if k == 0 {
            ks_ff = (
                kk,
                if method == RackingMethod::A {
                    EDGE_FASTENER_FACTOR * ff
                } else {
                    ff
                },
            );
        }
        per_face.push(row);
    }
    let total: Vec<f64> = (0..segments.len())
        .map(|i| {
            if per_face.len() == 1 {
                return per_face[0][i];
            }
            let (a, b) = (per_face[0][i], per_face[1][i]);
            let (hi, lo) = (a.max(b), a.min(b));
            match method {
                // 9.2.4.2(7): aceeași placă → suma; plăci diferite → 75% / 50% din cea slabă
                RackingMethod::A if same_faces => a + b,
                RackingMethod::A => hi + if sh.similar_slip { 0.75 } else { 0.5 } * lo,
                // 9.2.4.3.2 (9.30b): kn = (Fmax + 0,5·Fmin) / Fmax
                RackingMethod::B => hi + 0.5 * lo,
            }
        })
        .collect();
    Some((total, ks_ff.0, ks_ff.1))
}

/// Verificarea diafragmei, cu valorile intermediare ale metodei alese.
fn racking_checks(
    cx: &WallCtx,
    segments: &[RackingSegment],
    n_faces: usize,
    (u, fv, rd, ff_rd): (f64, f64, f64, f64),
    (s0, k_s): (Option<f64>, Option<f64>),
) -> Vec<CheckResult> {
    let sh = &cx.inp.sheathing;
    let total_b: f64 = segments
        .iter()
        .flat_map(|g| g.panels.iter())
        .filter(|p| p.counts)
        .map(|p| p.b)
        .sum();
    let total_bc: f64 = segments.iter().map(|g| g.sum_bc).sum();
    let mut vals = vec![v("Fv,Ed", fv, "kN"), v("Fv,Rd", rd, "kN")];
    match cx.inp.racking.method {
        RackingMethod::A => {
            vals.extend([
                v("Ff,Rd (×1,2)", ff_rd, "kN"),
                v("Σbi·ci", total_bc, "m"),
                v("s", sh.spacing, "mm"),
                v("fețe", n_faces as f64, ""),
            ]);
            vec![CheckResult::new(
                "EC5 9.2.4.2 (9.20)–(9.22)",
                "Diafragma peretelui (metoda A): Fv,Ed ≤ Fv,Rd",
                u,
                vals,
            )]
        }
        RackingMethod::B => {
            vals.extend([
                v("Ff,Rd", ff_rd, "kN"),
                v("Σbi", total_b, "m"),
                v("s0", s0.unwrap_or(0.0) * 1000.0, "mm"),
                v("ks", k_s.unwrap_or(0.0), ""),
                v("fețe", n_faces as f64, ""),
            ]);
            vec![CheckResult::new(
                "EC5 9.2.4.3 (9.24)–(9.30), A1",
                "Diafragma peretelui (metoda B): Fv,Ed ≤ Fv,Rd",
                u,
                vals,
            )]
        }
    }
}
