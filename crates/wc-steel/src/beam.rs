//! Grinda metalică simplu rezemată (din planul clădirii): încărcări pe acțiuni, combinații CR 0,
//! verificări EC3 în secțiuni (M, V, M+V), flambaj prin încovoiere-răsucire pe tronsoanele dintre
//! legăturile laterale și săgeți (EN 1990 A1.4, limite de proiect).

use serde::{Deserialize, Serialize};
use wc_actions::combinations::{sls, uls};
use wc_actions::{Action, ActionKind, Combination, CombinationKind};

use crate::ec3::{
    channel_torsion, ltb, moment_with_shear, resistance, web_bearing, ChannelTorsion, LoadPosition,
    LtbResult, SectionResistance, SteelGrade, WebBearing, E,
};
use crate::profiles::{profile, ISection};

/// O încărcare pe grindă, în sens gravitațional (pozitiv în jos) [kN/m, kN; x în m de la stânga].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SteelLoadKind {
    Line { q: f64, x1: f64, x2: f64 },
    Point { p: f64, x: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SteelLoad {
    pub action: usize,
    pub load: SteelLoadKind,
}

/// Legăturile laterale ale tălpii comprimate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LateralRestraint {
    /// Doar la reazeme (furcă)
    #[default]
    Ends,
    /// Legături la distanța dată [m] (ex. grinzile planșeului prinse de talpă)
    Spacing { spacing: f64 },
    /// Talpa comprimată legată continuu: fără flambaj prin încovoiere-răsucire
    Continuous,
}

fn t() -> bool {
    true
}
fn l250() -> f64 {
    250.0
}
fn l300() -> f64 {
    300.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelBeam {
    pub name: String,
    /// Numele profilului din catalog („IPE 240”)
    pub profile: String,
    pub grade: SteelGrade,
    /// Deschiderea [m]
    pub span: f64,
    #[serde(default)]
    pub restraint: LateralRestraint,
    #[serde(default)]
    pub load_position: LoadPosition,
    #[serde(default = "t")]
    pub self_weight: bool,
    /// Limita săgeții totale (combinația caracteristică) L / …
    #[serde(default = "l250")]
    pub limit_total: f64,
    /// Limita săgeții din acțiunile variabile L / …
    #[serde(default = "l300")]
    pub limit_variable: f64,
    #[serde(default)]
    pub loads: Vec<SteelLoad>,
    /// Lungimea de rezemare la capete [mm] (pentru inima la forțe concentrate)
    #[serde(default = "l100")]
    pub bearing: f64,
    /// La U: răsucirea e împiedicată (ex. două U prinse spate în spate) sau sarcina trece prin
    /// centrul de tăiere; altfel sarcina e la mijlocul tălpii și se verifică torsiunea
    #[serde(default)]
    pub torsion_restrained: bool,
}

fn l100() -> f64 {
    100.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelBeamInput {
    pub beam: SteelBeam,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelCheck {
    pub name: String,
    pub reference: String,
    pub demand: f64,
    pub capacity: f64,
    pub unit: String,
    pub utilization: f64,
    pub combo: String,
    /// Abscisa [m]
    pub x: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnvelopePoint {
    pub x: f64,
    pub m_max: f64,
    pub m_min: f64,
    pub v_max: f64,
    pub v_min: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelBeamResult {
    pub profile: ISection,
    pub section: SectionResistance,
    /// Acțiunile (cu greutatea proprie adăugată dacă proiectul nu are acțiune permanentă)
    pub actions: Vec<Action>,
    /// Greutatea proprie [kN/m]
    pub self_weight: f64,
    pub checks: Vec<SteelCheck>,
    /// Tronsoanele LTB în combinația care le solicită cel mai mult
    pub ltb: Vec<LtbResult>,
    /// Inima la reazem (capăt) și sub forțele concentrate din câmp
    #[serde(default)]
    pub web: Vec<WebBearing>,
    /// Torsiunea la U (combinația cea mai defavorabilă)
    #[serde(default)]
    pub torsion: Option<ChannelTorsion>,
    pub envelope: Vec<EnvelopePoint>,
    /// Săgeata totală în combinația caracteristică cea mai defavorabilă [(x m, w mm)]
    pub deflection: Vec<(f64, f64)>,
    /// Reacțiunile caracteristice pe acțiuni [kN] (stânga, dreapta), pozitiv în sus
    pub reactions: Vec<(f64, f64)>,
    pub max_utilization: f64,
    pub ok: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum SteelError {
    UnknownProfile(String),
    BadSpan,
    BadAction(usize),
}

impl std::fmt::Display for SteelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SteelError::UnknownProfile(p) => write!(f, "profilul „{p}” nu e în catalog"),
            SteelError::BadSpan => write!(f, "deschiderea trebuie să fie pozitivă"),
            SteelError::BadAction(k) => write!(f, "încărcarea {k} are o acțiune inexistentă"),
        }
    }
}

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

fn interp(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    match xs.iter().position(|&a| a >= x) {
        Some(0) | None => ys[if x <= xs[0] { 0 } else { ys.len() - 1 }],
        Some(k) => {
            let t = (x - xs[k - 1]) / (xs[k] - xs[k - 1]).max(1e-12);
            ys[k - 1] + t * (ys[k] - ys[k - 1])
        }
    }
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
        .then(|| sec.dims.b / 2.0 - sec.shear_centre);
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
            let at = |f: f64| interp(&xs, &m, a + f * (bb - a));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn beam(profile: &str, span: f64, loads: Vec<SteelLoad>) -> SteelBeamInput {
        SteelBeamInput {
            beam: SteelBeam {
                name: "G1".into(),
                profile: profile.into(),
                grade: SteelGrade::S235,
                span,
                restraint: LateralRestraint::Ends,
                load_position: LoadPosition::Top,
                self_weight: false,
                limit_total: 250.0,
                limit_variable: 300.0,
                loads,
                bearing: 100.0,
                torsion_restrained: false,
            },
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("Q", ActionKind::ImposedResidential),
            ],
        }
    }

    #[test]
    fn uniform_load_moment_reaction_deflection() {
        let inp = beam(
            "IPE 240",
            5.0,
            vec![
                SteelLoad {
                    action: 0,
                    load: SteelLoadKind::Line {
                        q: 5.0,
                        x1: 0.0,
                        x2: 5.0,
                    },
                },
                SteelLoad {
                    action: 1,
                    load: SteelLoadKind::Line {
                        q: 4.0,
                        x1: 0.0,
                        x2: 5.0,
                    },
                },
            ],
        );
        let r = analyze_steel_beam(&inp).unwrap();
        // q_d = 1,35·5 + 1,5·4 = 12,75 → M = 39,8 kNm, V = 31,9 kN
        let m = r
            .checks
            .iter()
            .find(|c| c.reference.ends_with("6.2.5"))
            .unwrap();
        assert!((m.demand - 12.75 * 25.0 / 8.0).abs() < 0.05, "{}", m.demand);
        let v = r.checks.iter().find(|c| c.reference == "6.2.6").unwrap();
        assert!((v.demand - 12.75 * 2.5).abs() < 0.05);
        assert!((r.reactions[0].0 - 12.5).abs() < 1e-9 && (r.reactions[1].1 - 10.0).abs() < 1e-9);
        // w = 5 q L⁴ / 384 EI cu q = 9 kN/m
        let w = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Săgeată totală"))
            .unwrap();
        let exact = 5.0 * 9.0 * 5000f64.powi(4) / (384.0 * E * r.profile.iy);
        assert!(
            (w.demand - exact).abs() / exact < 0.005,
            "{} {}",
            w.demand,
            exact
        );
        // IPE 240 pe 5 m doar la capete, sarcina sus: LTB guvernează
        let lt = r
            .checks
            .iter()
            .find(|c| c.reference.starts_with("6.3.2"))
            .unwrap();
        assert!(lt.capacity < m.capacity);
        assert!(r.ltb[0].c1 > 1.1 && r.ltb[0].c1 < 1.16);
    }

    #[test]
    fn point_load_and_restraints() {
        let mut inp = beam(
            "HEB 200",
            4.0,
            vec![SteelLoad {
                action: 0,
                load: SteelLoadKind::Point { p: 50.0, x: 1.0 },
            }],
        );
        let r = analyze_steel_beam(&inp).unwrap();
        let m = r
            .checks
            .iter()
            .find(|c| c.reference.ends_with("6.2.5"))
            .unwrap();
        assert!((m.demand - 1.35 * 50.0 * 0.75).abs() < 0.05);
        assert!((m.x - 1.0).abs() < 1e-3);
        assert!((r.reactions[0].0 - 37.5).abs() < 1e-9);
        inp.beam.restraint = LateralRestraint::Continuous;
        let r2 = analyze_steel_beam(&inp).unwrap();
        assert!(!r2.checks.iter().any(|c| c.reference.starts_with("6.3.2")));
    }

    #[test]
    fn channel_torsion_and_web_checks() {
        let mut inp = beam(
            "UPE 200",
            3.0,
            vec![SteelLoad {
                action: 0,
                load: SteelLoadKind::Line {
                    q: 4.0,
                    x1: 0.0,
                    x2: 3.0,
                },
            }],
        );
        let r = analyze_steel_beam(&inp).unwrap();
        let t = r
            .checks
            .iter()
            .find(|c| c.name.contains("torsiune (U)"))
            .unwrap();
        let m = r
            .checks
            .iter()
            .find(|c| c.reference.ends_with("6.2.5"))
            .unwrap();
        assert!(t.utilization > m.utilization);
        assert!(r.torsion.unwrap().e > 40.0);
        assert!(r
            .checks
            .iter()
            .any(|c| c.name.starts_with("Inima la reazem")));
        inp.beam.torsion_restrained = true;
        let r2 = analyze_steel_beam(&inp).unwrap();
        assert!(!r2.checks.iter().any(|c| c.name.contains("torsiune")));
        // țeava: fără LTB la CHS, fără verificarea inimii
        inp.beam.profile = "CHS 114.3x5".into();
        let r3 = analyze_steel_beam(&inp).unwrap();
        assert!(!r3
            .checks
            .iter()
            .any(|c| c.reference.starts_with("6.3.2") || c.name.starts_with("Inima")));
        inp.beam.profile = "RHS 200x100x5".into();
        let r4 = analyze_steel_beam(&inp).unwrap();
        assert!(r4.max_utilization > 0.0 && r4.section.class <= 3);
    }

    #[test]
    fn point_load_web_check() {
        let inp = beam(
            "IPE 200",
            4.0,
            vec![SteelLoad {
                action: 0,
                load: SteelLoadKind::Point { p: 50.0, x: 2.0 },
            }],
        );
        let r = analyze_steel_beam(&inp).unwrap();
        let w = r
            .checks
            .iter()
            .find(|c| c.name == "Inima sub forța concentrată")
            .unwrap();
        assert!((w.demand - 67.5).abs() < 0.01, "{}", w.demand);
        assert_eq!(r.web.len(), 2);
        let i = r
            .checks
            .iter()
            .find(|c| c.name == "Forță concentrată + încovoiere")
            .unwrap();
        let m = 67.5 * 4.0 / 4.0;
        assert!((i.demand - (67.5 / r.web[1].f_rd + 0.8 * m / r.section.mc_rd)).abs() < 1e-3);
    }

    #[test]
    fn self_weight_added_to_permanent() {
        let mut inp = beam("IPE 200", 4.0, vec![]);
        inp.beam.self_weight = true;
        let r = analyze_steel_beam(&inp).unwrap();
        assert!((r.self_weight - 0.2236).abs() < 0.003);
        assert!((r.reactions[0].0 - r.self_weight * 2.0).abs() < 1e-9);
        assert_eq!(r.actions.len(), 2);
    }
}
