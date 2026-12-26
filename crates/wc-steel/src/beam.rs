//! Grinda metalică simplu rezemată (din planul clădirii): încărcări pe acțiuni, combinații CR 0,
//! verificări EC3 în secțiuni (M, V, M+V), flambaj prin încovoiere-răsucire pe tronsoanele dintre
//! legăturile laterale și săgeți (EN 1990 A1.4, limite de proiect).

use wc_actions::combinations::{sls, uls};
use wc_actions::{Action, ActionKind, Combination, CombinationKind};

use crate::ec3::{
    channel_torsion, ltb, moment_with_shear, resistance, web_bearing, ChannelTorsion, LoadPosition,
    LtbResult, SectionResistance, WebBearing, E,
};
use crate::profiles::{profile, ISection};

mod types;
mod uls;
pub use types::*;
use uls::{Beam, Governing};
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

    let mut actions = inp.actions.clone();
    let g = sec.a * 1e-6 * 78.5;
    let per_action = loads_by_action(b, &mut actions, g)?;
    let xs = stations(l, &per_action);
    let eff: Vec<ActionEffects> = per_action
        .iter()
        .map(|lds| effects(lds, &xs, l, ei))
        .collect();

    let beam = Beam::new(b, &sec, &res, &xs);
    let mut gov = Governing::new(&xs);
    // fără nicio acțiune nu e nimic de combinat
    let combos = if actions.is_empty() {
        Vec::new()
    } else {
        uls(&actions)
    };
    for c in &combos {
        beam.combination(c, &eff, &mut gov);
    }
    let (c_wt, c_wq, defl) = deflections(b, &actions, &eff, &xs);

    let Governing {
        c_m,
        c_v,
        c_mv,
        c_ltb,
        ltb_best,
        env,
        c_web,
        c_web_in,
        c_web_mv,
        c_tor,
        c_tor_v,
        c_tor_tau,
        tor_best,
    } = gov;
    let Beam {
        web_end, web_in, ..
    } = beam;
    let has_in = c_web_in.is_some();
    let mut checks: Vec<SteelCheck> = [
        c_m, c_v, c_mv, c_ltb, c_tor, c_tor_tau, c_tor_v, c_web, c_web_in, c_web_mv, c_wt, c_wq,
    ]
    .into_iter()
    .flatten()
    .collect();
    let notes = method_notes(
        b,
        &sec,
        &res,
        &checks,
        !combos.is_empty(),
        web_end.is_some(),
    );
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

/// Stația cu valoarea cea mai mare în modul și valoarea ei, cu semn (prima, la egalitate).
fn abs_max(v: &[f64]) -> (usize, f64) {
    v.iter().enumerate().fold((0, 0.0f64), |acc, (i, &x)| {
        if x.abs() > acc.1.abs() {
            (i, x)
        } else {
            acc
        }
    })
}

/// Încărcările pe acțiuni, aduse pe deschidere; greutatea proprie `g` [kN/m] merge pe prima
/// acțiune permanentă, adăugată dacă lipsește.
fn loads_by_action(
    b: &SteelBeam,
    actions: &mut Vec<Action>,
    g: f64,
) -> Result<Vec<Vec<SteelLoadKind>>, SteelError> {
    let l = b.span;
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
    Ok(per_action)
}

/// Stațiile: uniforme, plus capetele încărcărilor.
fn stations(l: f64, per_action: &[Vec<SteelLoadKind>]) -> Vec<f64> {
    let mut xs: Vec<f64> = (0..=80).map(|i| l * i as f64 / 80.0).collect();
    for lds in per_action {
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
    xs
}

/// SLS caracteristic: săgeata totală, cea din acțiunile variabile și deformata cea mai mare.
fn deflections(
    b: &SteelBeam,
    actions: &[Action],
    eff: &[ActionEffects],
    xs: &[f64],
) -> (Option<SteelCheck>, Option<SteelCheck>, Vec<(f64, f64)>) {
    if actions.is_empty() {
        return (None, None, Vec::new());
    }
    let l = b.span;
    let sls_c = sls(actions, CombinationKind::SlsCharacteristic);
    let mut c_wt = None;
    let mut c_wq = None;
    let mut defl = Vec::new();
    let mut defl_max = -1.0f64;
    for c in &sls_c {
        let w = combine(c, eff, |e| &e.w);
        let var = Combination {
            factors: c
                .factors
                .iter()
                .zip(actions)
                .map(|(f, a)| if a.kind.is_permanent() { 0.0 } else { *f })
                .collect(),
            ..c.clone()
        };
        let wq = combine(&var, eff, |e| &e.w);
        let (iw, wm) = abs_max(&w);
        let (iq, wqm) = abs_max(&wq);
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
    (c_wt, c_wq, defl)
}

/// Observațiile din raport: clasa secțiunii, voalarea, profilul U, legăturile laterale, rezemarea.
fn method_notes(
    b: &SteelBeam,
    sec: &ISection,
    res: &SectionResistance,
    checks: &[SteelCheck],
    has_combos: bool,
    web_checked: bool,
) -> Vec<String> {
    let mut notes = Vec::new();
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
        _ if c_ltb_is_none(checks) && has_combos => notes.push(
            "Flambajul prin încovoiere-răsucire nu e necesar (λ̄LT ≤ 0,4 sau MEd/Mcr ≤ 0,16, 6.3.2.2(4)).".into(),
        ),
        _ => {}
    }
    notes.push(format!(
        "Rezemarea pe lemn: strivirea tălpii pereților sub reacțiune se verifică la pereți. Inima la reazem: lungime de rezemare {:.0} mm, fără rigidizări{}.",
        b.bearing,
        if !web_checked { " (la țevi nu se verifică aici)" } else { "" }
    ));
    notes
}

fn c_ltb_is_none(checks: &[SteelCheck]) -> bool {
    !checks.iter().any(|c| c.reference.starts_with("6.3.2"))
}
