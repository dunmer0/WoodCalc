//! Verificările fermei: barele la SLU pe toate combinațiile, reacțiunile pe reazeme și săgeata
//! tălpii inferioare (SLS).

use wc_actions::{Action, Combination};
use wc_common::units::{in_kn, in_knm, in_m, in_mm, kn, m, mm};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection_with_slip, BeamScheme, DeflectionInput};
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport, Stability};
use wc_statics::FrameResult;
use wc_truss::{Role, TrussLayout};

use super::*;

/// Cel mai defavorabil rezultat pe bară: (utilizare, combinație, stație, n, m, v, raport).
type Worst = (f64, usize, f64, f64, f64, f64, MemberReport);
/// Înfășurătoarea pe bară: (N maxim, N minim, |M| maxim).
type Envelope = (f64, f64, f64);

/// Rezultatul verificărilor la SLU.
pub(super) struct Uls {
    pub combos: Vec<TrussCombo>,
    /// Combinația cu utilizarea cea mai mare.
    pub governing: Option<usize>,
    pub bars: Vec<TrussBarResult>,
    pub supports: Vec<SupportSummary>,
}

/// SLU: fiecare bară, în fiecare stație, pe fiecare combinație; apoi reacțiunile pe reazeme.
pub(super) fn check_uls(
    inp: &TrussInput,
    t: &TrussLayout,
    combos: &[Combination],
    results: &[FrameResult],
    action_reactions: &[Vec<[f64; 2]>],
) -> Uls {
    let designs = bar_designs(inp, t);
    let (out_combos, worst, n_env) = combine(t, combos, results, &designs, action_reactions);
    let governing = out_combos
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.max_utilization.total_cmp(&b.1.max_utilization))
        .map(|(i, _)| i);

    let bars: Vec<TrussBarResult> = t
        .bars
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let (u, combo, x, n, mo, v, report) =
                worst[bi].clone().expect("cel puțin o combinație");
            let st = &results.first().expect("acțiuni").members[bi].stations;
            let mid = st.len() / 2;
            TrussBarResult {
                name: b.name.clone(),
                role: b.role,
                length: t.bar_length(bi),
                stability: designs[bi].stability,
                n_max: n_env[bi].0,
                n_min: n_env[bi].1,
                m_max: n_env[bi].2,
                combo,
                x,
                n,
                m: mo,
                v,
                report,
                max_utilization: u,
                n_per_action: results
                    .iter()
                    .map(|r| in_kn(r.members[bi].stations[mid].n))
                    .collect(),
            }
        })
        .collect();
    let supports = (0..t.supports.len())
        .map(|s| support_summary(&out_combos, s))
        .collect();
    Uls {
        combos: out_combos,
        governing,
        bars,
        supports,
    }
}

/// Barele ca piese de verificat: flambaj în plan pe lungimea barei, din plan pe distanța
/// dintre legăturile laterale ale tălpilor (sau tot pe lungimea barei).
fn bar_designs(inp: &TrussInput, t: &TrussLayout) -> Vec<MemberDesign> {
    t.bars
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let len = t.bar_length(bi);
            let lateral = match b.role {
                Role::TopChord => inp.top_lateral,
                Role::BottomChord => inp.bottom_lateral,
                _ => None,
            };
            let mut d = inp.members.of(b.role).clone();
            let chord = matches!(b.role, Role::TopChord | Role::BottomChord);
            let lz = m(lateral.filter(|l| *l > 0.0).unwrap_or(len));
            d.stability = Stability {
                l_ef_y: Some(m(len)),
                l_ef_z: Some(lz),
                l_ef_ltb: chord.then_some(lz),
                ..Default::default()
            };
            d.bearing = None;
            d
        })
        .collect()
}

/// Eforturile de calcul și verificările EC5 pe fiecare combinație; ține minte, pe fiecare bară,
/// rezultatul cel mai defavorabil și înfășurătoarea eforturilor.
fn combine(
    t: &TrussLayout,
    combos: &[Combination],
    results: &[FrameResult],
    designs: &[MemberDesign],
    action_reactions: &[Vec<[f64; 2]>],
) -> (Vec<TrussCombo>, Vec<Option<Worst>>, Vec<Envelope>) {
    let ns = t.supports.len();
    let mut out_combos = Vec::with_capacity(combos.len());
    let mut worst: Vec<Option<Worst>> = vec![None; t.bars.len()];
    let mut n_env = vec![(0.0f64, 0.0f64, 0.0f64); t.bars.len()];
    for (ci, c) in combos.iter().enumerate() {
        let mut bars = Vec::with_capacity(t.bars.len());
        let mut cmax = 0.0f64;
        for bi in 0..t.bars.len() {
            let st0 = &results[0].members[bi].stations;
            let len = in_m(results[0].members[bi].length);
            let mut mpts = Vec::with_capacity(st0.len());
            let mut util = 0.0f64;
            let mut n_mid = 0.0;
            for k in 0..st0.len() {
                let (mut n, mut v, mut mo) = (0.0, 0.0, 0.0);
                for (a, f) in c.factors.iter().enumerate() {
                    if *f != 0.0 {
                        let s = &results[a].members[bi].stations[k];
                        n += f * in_kn(s.n);
                        v += f * in_kn(s.v);
                        mo += f * in_knm(s.m);
                    }
                }
                let x = in_m(st0[k].x);
                mpts.push([x / len, mo]);
                if k == st0.len() / 2 {
                    n_mid = n;
                }
                let e = &mut n_env[bi];
                e.0 = e.0.max(n);
                e.1 = e.1.min(n);
                e.2 = e.2.max(mo.abs());
                let rep = check_member(
                    &designs[bi],
                    &DesignForces {
                        n: kn(n),
                        m_y: wc_common::units::knm(mo),
                        v_z: kn(v),
                        ..Default::default()
                    },
                    c.duration,
                );
                util = util.max(rep.max_utilization);
                if worst[bi].as_ref().is_none_or(|w| rep.max_utilization > w.0) {
                    worst[bi] = Some((rep.max_utilization, ci, x, n, mo, v, rep));
                }
            }
            cmax = cmax.max(util);
            bars.push(BarForces {
                n: n_mid,
                m: mpts,
                utilization: util,
            });
        }
        let mut reactions = vec![[0.0; 2]; ns];
        for (a, f) in c.factors.iter().enumerate() {
            for s in 0..ns {
                for k in 0..2 {
                    reactions[s][k] += f * action_reactions[a][s][k];
                }
            }
        }
        out_combos.push(TrussCombo {
            combination: c.clone(),
            bars,
            reactions,
            max_utilization: cmax,
        });
    }
    (out_combos, worst, n_env)
}

/// Reacțiunile extreme pe un reazem, din toate combinațiile.
fn support_summary(out_combos: &[TrussCombo], s: usize) -> SupportSummary {
    let mut r = SupportSummary {
        down: f64::MIN,
        down_combo: String::new(),
        up: f64::MAX,
        up_combo: String::new(),
        horizontal: 0.0,
    };
    for c in out_combos {
        let [fx, fz] = c.reactions[s];
        if fz > r.down {
            r.down = fz;
            r.down_combo = c.combination.name.clone();
        }
        if fz < r.up {
            r.up = fz;
            r.up_combo = c.combination.name.clone();
        }
        r.horizontal = r.horizontal.max(fx.abs());
    }
    r
}

/// SLS: săgeata tălpii inferioare, în fiecare stație a barelor ei. `slip_results` sunt
/// rezultatele cu lunecarea îmbinărilor, dacă se ia în calcul.
pub(super) fn bottom_chord_sls(
    inp: &TrussInput,
    t: &TrussLayout,
    actions: &[Action],
    results: &[FrameResult],
    slip_results: Option<&[FrameResult]>,
) -> TrussSls {
    let bd = &inp.members.bottom_chord;
    let dinp = DeflectionInput {
        material: bd.material,
        service_class: bd.service_class,
        section: bd.section,
        scheme: BeamScheme::SimplySupported,
        // cea mai mare deschidere dintre reazeme
        span: m(t
            .supports
            .windows(2)
            .map(|w| t.nodes[w[1].node][0] - t.nodes[w[0].node][0])
            .fold(0.0, f64::max)),
        category: inp.sls_category,
        provisional: false,
        precamber: mm(0.0),
        inst_limit: None,
    };
    let mut sls_worst: Option<(Vec<CheckResult>, f64, f64)> = None;
    let mut curve = Vec::new();
    let mut bottom_bars = t.bottom.clone();
    bottom_bars.sort_by(|&a, &b| {
        let ma = bar_x(t, a).0 + bar_x(t, a).1;
        let mb = bar_x(t, b).0 + bar_x(t, b).1;
        ma.total_cmp(&mb)
    });
    for &bi in &bottom_bars {
        let (pi, pj) = (t.nodes[t.bars[bi].i], t.nodes[t.bars[bi].j]);
        let len = t.bar_length(bi);
        let (c, s) = ((pj[0] - pi[0]) / len, (pj[1] - pi[1]) / len);
        for (k, st) in results[0].members[bi].stations.iter().enumerate() {
            // deplasarea pe verticală (pozitiv în jos), din deplasările locale u, w
            let w_inst: Vec<_> = results
                .iter()
                .map(|r| {
                    let q = &r.members[bi].stations[k];
                    mm((-(in_mm(q.u) * s + in_mm(q.w) * c)).max(0.0))
                })
                .collect();
            let w_slip: Vec<_> = match slip_results {
                Some(sr) => sr
                    .iter()
                    .zip(&w_inst)
                    .map(|(r, w0)| {
                        let q = &r.members[bi].stations[k];
                        let v = -(in_mm(q.u) * s + in_mm(q.w) * c);
                        mm((v.max(0.0) - in_mm(*w0)).max(0.0))
                    })
                    .collect(),
                None => vec![],
            };
            // plăci de oțel: kdef al lemnului (fără dublare, EC5 2.3.2.2(3) e pentru lemn-lemn)
            let checks = check_deflection_with_slip(&dinp, actions, &w_inst, &w_slip, 1.0);
            let util = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
            let x = pi[0] + in_m(st.x) * c;
            let w_fin = checks
                .get(1)
                .and_then(|c| c.values.iter().find(|v| v.symbol == "w_net,fin"))
                .map(|v| v.value)
                .unwrap_or(0.0);
            curve.push([x, w_fin]);
            if sls_worst.as_ref().is_none_or(|(_, u, _)| util > *u) {
                sls_worst = Some((checks, util, x));
            }
        }
    }
    let (checks, sls_util, sls_x) = sls_worst.unwrap_or((vec![], 0.0, 0.0));
    TrussSls {
        checks,
        x: sls_x,
        curve,
        max_utilization: sls_util,
    }
}
