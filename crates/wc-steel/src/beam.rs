//! Grinda metalică simplu rezemată (din planul clădirii): încărcări pe acțiuni, combinații CR 0,
//! verificări EC3 în secțiuni (M, V, M+V), flambaj prin încovoiere-răsucire pe tronsoanele dintre
//! legăturile laterale și săgeți (EN 1990 A1.4, limite de proiect).

use wc_actions::combinations::{sls, uls};
use wc_actions::{Action, ActionKind, Combination, CombinationKind};

use crate::ec3::{
    channel_torsion, ltb, moment_with_shear, resistance, web_bearing, ChannelTorsion, LoadPosition,
    LtbResult, E,
};
use crate::profiles::profile;

mod types;
pub use types::*;
#[cfg(test)]
mod tests;

/// Eforturile și săgeata dintr-o acțiune, în stații.
struct ActionEffects {
    m: Vec<f64>,
    v: Vec<f64>,
    w: Vec<f64>,
    r: (f64, f64),
}

/// Săgeata [mm] în x [m] din forța P [kN] la a [m], grindă simplu rezemată de lungime l [m].
fn w_point(p: f64, a: f64, x: f64, l: f64, ei: f64) -> f64 {
    let (p, a, x, l) = (p * 1e3, a * 1e3, x * 1e3, l * 1e3);
    let (a, x) = if x <= a { (a, x) } else { (l - a, l - x) };
    let b = l - a;
    p * b * x * (l * l - b * b - x * x) / (6.0 * ei * l)
}

fn effects(loads: &[SteelLoadKind], xs: &[f64], l: f64, ei: f64) -> ActionEffects {
    let mut ra = 0.0;
    let mut rb = 0.0;
    for ld in loads {
        match *ld {
            SteelLoadKind::Line { q, x1, x2 } => {
                let f = q * (x2 - x1);
                let c = 0.5 * (x1 + x2);
                ra += f * (l - c) / l;
                rb += f * c / l;
            }
            SteelLoadKind::Point { p, x } => {
                ra += p * (l - x) / l;
                rb += p * x / l;
            }
        }
    }
    let mut m = Vec::with_capacity(xs.len());
    let mut v = Vec::with_capacity(xs.len());
    let mut w = Vec::with_capacity(xs.len());
    for &x in xs {
        let (mut mi, mut vi, mut wi) = (ra * x, ra, 0.0);
        for ld in loads {
            match *ld {
                SteelLoadKind::Line { q, x1, x2 } => {
                    let s = x.clamp(x1, x2) - x1;
                    vi -= q * s;
                    mi -= q * s * (x - x1 - s / 2.0);
                    let n = 16;
                    let h = (x2 - x1) / n as f64;
                    if h > 0.0 {
                        for k in 0..=n {
                            let c = if k == 0 || k == n {
                                1.0
                            } else if k % 2 == 1 {
                                4.0
                            } else {
                                2.0
                            };
                            wi += c * h / 3.0 * w_point(q, x1 + k as f64 * h, x, l, ei);
                        }
                    }
                }
                SteelLoadKind::Point { p, x: a } => {
                    if a < x {
                        vi -= p;
                        mi -= p * (x - a);
                    }
                    wi += w_point(p, a, x, l, ei);
                }
            }
        }
        m.push(mi);
        v.push(vi);
        w.push(wi);
    }
    ActionEffects {
        m,
        v,
        w,
        r: (ra, rb),
    }
}

fn combine(
    c: &Combination,
    eff: &[ActionEffects],
    pick: impl Fn(&ActionEffects) -> &Vec<f64>,
) -> Vec<f64> {
    let n = pick(&eff[0]).len();
    (0..n)
        .map(|i| c.factors.iter().zip(eff).map(|(f, e)| f * pick(e)[i]).sum())
        .collect()
}

fn check(
    name: &str,
    reference: &str,
    demand: f64,
    capacity: f64,
    unit: &str,
    combo: &str,
    x: f64,
) -> SteelCheck {
    SteelCheck {
        name: name.into(),
        reference: reference.into(),
        demand,
        capacity,
        unit: unit.into(),
        // JSON nu are ∞: o capacitate nulă dă o utilizare mare, dar finită
        utilization: if capacity > 1e-9 {
            demand.abs() / capacity
        } else if demand.abs() > 1e-9 {
            99.0
        } else {
            0.0
        },
        combo: combo.into(),
        x,
    }
}

fn keep_worse(slot: &mut Option<SteelCheck>, c: SteelCheck) {
    if slot.as_ref().is_none_or(|s| c.utilization > s.utilization) {
        *slot = Some(c);
    }
}

pub fn analyze_steel_beam(inp: &SteelBeamInput) -> Result<SteelBeamResult, SteelError> {
    let b = &inp.beam;
    let sec = profile(&b.profile).ok_or_else(|| SteelError::UnknownProfile(b.profile.clone()))?;
    if b.span <= 0.0 {
        return Err(SteelError::BadSpan);
    }
    let l = b.span;
    let res = resistance(&sec, b.grade);
    let ei = E * sec.iy;
    let mut notes = Vec::new();

    let mut actions = inp.actions.clone();
    let mut per_action: Vec<Vec<SteelLoadKind>> = vec![Vec::new(); actions.len()];
    for (k, ld) in b.loads.iter().enumerate() {
        let slot = per_action
            .get_mut(ld.action)
            .ok_or(SteelError::BadAction(k))?;
        let clamp = |x: f64| x.clamp(0.0, l);
        slot.push(match ld.load {
            SteelLoadKind::Line { q, x1, x2 } => SteelLoadKind::Line {
                q,
                x1: clamp(x1.min(x2)),
                x2: clamp(x1.max(x2)),
            },
            SteelLoadKind::Point { p, x } => SteelLoadKind::Point { p, x: clamp(x) },
        });
    }
    let g = sec.a * 1e-6 * 78.5;
    if b.self_weight {
        let k = match actions.iter().position(|a| a.kind.is_permanent()) {
            Some(k) => k,
            None => {
                actions.push(Action::new("Greutate proprie", ActionKind::Permanent));
                per_action.push(Vec::new());
                actions.len() - 1
            }
        };
        per_action[k].push(SteelLoadKind::Line {
            q: g,
            x1: 0.0,
            x2: l,
        });
    }

    // stații: uniforme + capetele încărcărilor
    let mut xs: Vec<f64> = (0..=80).map(|i| l * i as f64 / 80.0).collect();
    for lds in &per_action {
        for ld in lds {
            match *ld {
                SteelLoadKind::Line { x1, x2, .. } => xs.extend([x1, x2]),
                SteelLoadKind::Point { x, .. } => {
                    xs.extend([(x - 1e-6).max(0.0), (x + 1e-6).min(l)])
                }
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let eff: Vec<ActionEffects> = per_action
        .iter()
        .map(|lds| effects(lds, &xs, l, ei))
        .collect();

    // SLU
    let mut c_m = None;
    let mut c_v = None;
    let mut c_mv = None;
    let mut c_ltb: Option<SteelCheck> = None;
    let mut ltb_best: (f64, Vec<LtbResult>) = (-1.0, Vec::new());
    let mut env: Vec<EnvelopePoint> = xs
        .iter()
        .map(|&x| EnvelopePoint {
            x,
            m_max: 0.0,
            m_min: 0.0,
            v_max: 0.0,
            v_min: 0.0,
        })
        .collect();
    let segs: Vec<(f64, f64)> = match b.restraint {
        _ if sec.shape == crate::profiles::Shape::Chs => Vec::new(),
        LateralRestraint::Continuous => Vec::new(),
        LateralRestraint::Ends => vec![(0.0, l)],
        LateralRestraint::Spacing { spacing } => {
            let n = ((l / spacing.max(0.05)).ceil() as usize).max(1);
            (0..n)
                .map(|i| (l * i as f64 / n as f64, l * (i + 1) as f64 / n as f64))
                .collect()
        }
    };
    let zg0 = match b.load_position {
        LoadPosition::Top => sec.dims.h / 2.0,
        LoadPosition::Center => 0.0,
        LoadPosition::Bottom => -sec.dims.h / 2.0,
    };
    let web_end = web_bearing(&sec, res.fy, b.bearing, true);
    let web_in = web_bearing(&sec, res.fy, b.bearing, false);
    let mut c_web = None;
    let mut c_web_in = None;
    let mut c_web_mv = None;
    let torsion_e = (sec.shape == crate::profiles::Shape::Channel && !b.torsion_restrained)
        .then_some(sec.dims.b / 2.0 - sec.shear_centre);
    let mut c_tor: Option<SteelCheck> = None;
    let mut c_tor_v = None;
    let mut c_tor_tau = None;
    let mut tor_best: Option<ChannelTorsion> = None;
    let combos = uls(&actions);
    for c in &combos {
        let m = combine(c, &eff, |e| &e.m);
        let v = combine(c, &eff, |e| &e.v);
        for (i, p) in env.iter_mut().enumerate() {
            p.m_max = p.m_max.max(m[i]);
            p.m_min = p.m_min.min(m[i]);
            p.v_max = p.v_max.max(v[i]);
            p.v_min = p.v_min.min(v[i]);
        }
        let (im, _) = m.iter().enumerate().fold((0, 0.0f64), |acc, (i, &x)| {
            if x.abs() > acc.1 {
                (i, x.abs())
            } else {
                acc
            }
        });
        let (iv, _) = v.iter().enumerate().fold((0, 0.0f64), |acc, (i, &x)| {
            if x.abs() > acc.1 {
                (i, x.abs())
            } else {
                acc
            }
        });
        keep_worse(
            &mut c_m,
            check(
                "Încovoiere My",
                "SR EN 1993-1-1 6.2.5",
                m[im].abs(),
                res.mc_rd,
                "kNm",
                &c.name,
                xs[im],
            ),
        );
        keep_worse(
            &mut c_v,
            check(
                "Forfecare Vz",
                "6.2.6",
                v[iv].abs(),
                res.vpl_rd,
                "kN",
                &c.name,
                xs[iv],
            ),
        );
        // inima la reazeme (tipul c) și sub forțele din câmp (tipul a)
        if let Some(w) = &web_end {
            let r_ed = v[0].abs().max(v[v.len() - 1].abs());
            let x = if v[0].abs() >= v[v.len() - 1].abs() {
                0.0
            } else {
                l
            };
            keep_worse(
                &mut c_web,
                check(
                    "Inima la reazem (forță transversală)",
                    "SR EN 1993-1-5 6.2–6.5 (tip c)",
                    r_ed,
                    w.f_rd,
                    "kN",
                    &c.name,
                    x,
                ),
            );
        }
        if let Some(w) = &web_in {
            for k in 1..xs.len() {
                if xs[k] - xs[k - 1] < 1e-5 && xs[k] > 1e-3 && xs[k] < l - 1e-3 {
                    let f = (v[k - 1] - v[k]).abs();
                    if f > 1e-6 {
                        keep_worse(
                            &mut c_web_in,
                            check(
                                "Inima sub forța concentrată",
                                "SR EN 1993-1-5 6.2–6.5 (tip a)",
                                f,
                                w.f_rd,
                                "kN",
                                &c.name,
                                xs[k],
                            ),
                        );
                        // EN 1993-1-5 7.2: F/FR + 0,8·M/MR ≤ 1,4
                        let eta = f / w.f_rd + 0.8 * m[k].abs() / res.mc_rd;
                        let mut ch = check(
                            "Forță concentrată + încovoiere",
                            "SR EN 1993-1-5 7.2: η2 + 0,8·η1 ≤ 1,4",
                            eta,
                            1.4,
                            "",
                            &c.name,
                            xs[k],
                        );
                        ch.utilization = eta / 1.4;
                        keep_worse(&mut c_web_mv, ch);
                    }
                }
            }
        }
        for i in 0..xs.len() {
            let (mv, rho) = moment_with_shear(&sec, &res, v[i]);
            if rho > 0.0 {
                keep_worse(
                    &mut c_mv,
                    check(
                        "Încovoiere cu forfecare",
                        "6.2.8",
                        m[i].abs(),
                        mv,
                        "kNm",
                        &c.name,
                        xs[i],
                    ),
                );
            }
        }
        // LTB pe tronsoane
        let mut seg_res = Vec::new();
        let mut worst = 0.0f64;
        for &(a, bb) in &segs {
            let at = |f: f64| wc_common::math::interp_xy(&xs, &m, a + f * (bb - a));
            let in_seg: Vec<f64> = xs
                .iter()
                .zip(&m)
                .filter(|(x, _)| **x >= a - 1e-9 && **x <= bb + 1e-9)
                .map(|(_, &mm)| mm)
                .collect();
            let m_ed = in_seg
                .iter()
                .fold(0.0f64, |acc, &x| if x.abs() > acc.abs() { x } else { acc });
            if m_ed.abs() < 1e-9 {
                continue;
            }
            let c1 = crate::ec3::c1_of(m_ed.abs(), at(0.25).abs(), at(0.5).abs(), at(0.75).abs());
            // încărcarea în sus (moment negativ) face talpa de jos comprimată: poziția se inversează
            let zg = if m_ed < 0.0 { -zg0 } else { zg0 };
            let r = ltb(&sec, &res, bb - a, c1, 0.454, zg, m_ed);
            let u = m_ed.abs() / r.mb_rd;
            if !r.skipped {
                let xm = xs
                    .iter()
                    .zip(&m)
                    .filter(|(x, _)| **x >= a - 1e-9 && **x <= bb + 1e-9)
                    .find(|(_, &mm)| (mm - m_ed).abs() < 1e-12)
                    .map_or(a, |(x, _)| *x);
                keep_worse(
                    &mut c_ltb,
                    check(
                        "Flambaj prin încovoiere-răsucire",
                        if sec.shape == crate::profiles::Shape::Channel {
                            "6.3.2.2 (curba d)"
                        } else {
                            "6.3.2.3 (NA: curbe Tab. 6.5, f cu kc)"
                        },
                        m_ed.abs(),
                        r.mb_rd,
                        "kNm",
                        &c.name,
                        xm,
                    ),
                );
            }
            worst = worst.max(u);
            seg_res.push(r);
        }
        // torsiunea la U: sarcina pe mijlocul tălpii, m = q_echiv · e
        if let Some(e) = torsion_e {
            let m_ed = m[im].abs();
            let q_eq = 8.0 * m_ed / (l * l);
            let t = channel_torsion(&sec, &res, e, q_eq * e / 1000.0, l);
            let m_ref = seg_res
                .iter()
                .filter(|r| !r.skipped)
                .map(|r| r.mb_rd)
                .fold(res.mc_rd, f64::min);
            let u = m_ed / m_ref + t.m_flange / t.m_flange_rd;
            if c_tor
                .as_ref()
                .is_none_or(|x: &SteelCheck| u > x.utilization)
            {
                let mut ch = check(
                    "Încovoiere + torsiune (U)",
                    "6.2.1(7) liniar; bimoment cu capete furcă",
                    u,
                    1.0,
                    "",
                    &c.name,
                    xs[im],
                );
                ch.utilization = u;
                c_tor = Some(ch);
                tor_best = Some(t);
            }
            keep_worse(
                &mut c_tor_tau,
                check(
                    "Tensiunea din torsiunea liberă τt (U)",
                    "6.2.7(9): τt,Ed ≤ 1,25·fy/(√3·γM0)",
                    t.tau_t,
                    1.25 * res.fy / 3f64.sqrt() / crate::ec3::GAMMA_M0,
                    "N/mm²",
                    &c.name,
                    0.0,
                ),
            );
            // Vpl,T,Rd = 0 înseamnă că τt depășește singur limita (verificarea de mai sus)
            if t.vpl_t_rd > 0.0 {
                keep_worse(
                    &mut c_tor_v,
                    check(
                        "Forfecare cu torsiune (U)",
                        "6.2.7(9)",
                        v[iv].abs(),
                        t.vpl_t_rd,
                        "kN",
                        &c.name,
                        xs[iv],
                    ),
                );
            }
        }
        if worst > ltb_best.0 {
            ltb_best = (worst, seg_res);
        }
    }

    // SLS caracteristic
    let sls_c = sls(&actions, CombinationKind::SlsCharacteristic);
    let mut c_wt = None;
    let mut c_wq = None;
    let mut defl = Vec::new();
    let mut defl_max = -1.0f64;
    for c in &sls_c {
        let w = combine(c, &eff, |e| &e.w);
        let var = Combination {
            factors: c
                .factors
                .iter()
                .zip(&actions)
                .map(|(f, a)| if a.kind.is_permanent() { 0.0 } else { *f })
                .collect(),
            ..c.clone()
        };
        let wq = combine(&var, &eff, |e| &e.w);
        let (iw, wm) = w.iter().enumerate().fold((0, 0.0f64), |acc, (i, &x)| {
            if x.abs() > acc.1.abs() {
                (i, x)
            } else {
                acc
            }
        });
        let (iq, wqm) = wq.iter().enumerate().fold((0, 0.0f64), |acc, (i, &x)| {
            if x.abs() > acc.1.abs() {
                (i, x)
            } else {
                acc
            }
        });
        keep_worse(
            &mut c_wt,
            check(
                &format!("Săgeată totală (L/{})", b.limit_total),
                "EN 1990 A1.4 (NA 7.2.1)",
                wm.abs(),
                l * 1000.0 / b.limit_total,
                "mm",
                &c.name,
                xs[iw],
            ),
        );
        if var.factors.iter().any(|f| *f > 0.0) {
            keep_worse(
                &mut c_wq,
                check(
                    &format!("Săgeată din variabile (L/{})", b.limit_variable),
                    "EN 1990 A1.4 (NA 7.2.1)",
                    wqm.abs(),
                    l * 1000.0 / b.limit_variable,
                    "mm",
                    &c.name,
                    xs[iq],
                ),
            );
        }
        if wm.abs() > defl_max {
            defl_max = wm.abs();
            defl = xs.iter().copied().zip(w.iter().copied()).collect();
        }
    }

    let has_in = c_web_in.is_some();
    let mut checks: Vec<SteelCheck> = [
        c_m, c_v, c_mv, c_ltb, c_tor, c_tor_tau, c_tor_v, c_web, c_web_in, c_web_mv, c_wt, c_wq,
    ]
    .into_iter()
    .flatten()
    .collect();
    if res.class >= 3 {
        notes.push(format!(
            "Secțiunea e de clasa {} (talpa c/t = {:.1}, inima c/t = {:.1}, ε = {:.2}): se lucrează cu Wel.",
            res.class, res.flange_ratio, res.web_ratio, res.epsilon
        ));
    }
    if res.class == 4 {
        notes.push("Clasa 4 cere secțiunea eficace (EN 1993-1-5), care nu e calculată: rezultatul nu e sigur.".into());
    }
    if res.hw_tw > res.shear_buckling_limit {
        notes.push("hw/tw depășește 72ε/η: trebuie verificată voalarea inimii din forfecare (EN 1993-1-5).".into());
    }
    if sec.shape == crate::profiles::Shape::Channel {
        notes.push(format!(
            "Profil U: centrul de tăiere e la {:.0} mm în afara inimii. {} LTB după 6.3.2.2, curba d.",
            -sec.shear_centre,
            if b.torsion_restrained {
                "Răsucirea e considerată împiedicată (sau sarcina trece prin centrul de tăiere): torsiunea nu se verifică."
            } else {
                "Sarcina e luată la mijlocul tălpii: torsiune cu capete furcă (bimoment → încovoierea tălpilor, τ din torsiunea liberă), suprapusă liniar cu încovoierea."
            }
        ));
    }
    match b.restraint {
        _ if sec.shape == crate::profiles::Shape::Chs => notes.push(
            "Țeavă rotundă: nu are flambaj prin încovoiere-răsucire.".into(),
        ),
        LateralRestraint::Continuous => notes.push(
            "Talpa comprimată e considerată legată continuu: flambajul prin încovoiere-răsucire nu se verifică.".into(),
        ),
        _ if c_ltb_is_none(&checks) && !combos.is_empty() => notes.push(
            "Flambajul prin încovoiere-răsucire nu e necesar (λ̄LT ≤ 0,4 sau MEd/Mcr ≤ 0,16, 6.3.2.2(4)).".into(),
        ),
        _ => {}
    }
    notes.push(format!(
        "Rezemarea pe lemn: strivirea tălpii pereților sub reacțiune se verifică la pereți. Inima la reazem: lungime de rezemare {:.0} mm, fără rigidizări{}.",
        b.bearing,
        if web_end.is_none() { " (la țevi nu se verifică aici)" } else { "" }
    ));
    if checks.is_empty() {
        checks.push(check("Fără încărcări", "—", 0.0, 1.0, "", "—", 0.0));
    }
    let max_utilization = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
    let reactions = eff.iter().map(|e| e.r).collect();
    Ok(SteelBeamResult {
        profile: sec,
        section: res,
        actions,
        self_weight: if b.self_weight { g } else { 0.0 },
        checks,
        ltb: ltb_best.1,
        web: web_end
            .into_iter()
            .chain(web_in.filter(|_| has_in))
            .collect(),
        torsion: tor_best,
        envelope: env,
        deflection: defl,
        reactions,
        max_utilization,
        ok: max_utilization <= 1.0,
        notes,
    })
}

fn c_ltb_is_none(checks: &[SteelCheck]) -> bool {
    !checks.iter().any(|c| c.reference.starts_with("6.3.2"))
}
