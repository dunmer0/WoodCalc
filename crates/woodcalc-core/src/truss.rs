//! Ferme de lemn: ferme de acoperiș și grinzi cu zăbrele cu tălpi paralele.
//!
//! Flux de calcul:
//! 1. geometria din `wc-truss` (noduri, bare, roluri);
//! 2. încărcările pe tălpi se pregătesc exact ca la căpriori / grinzi (`prepare_beam`): învelitoare,
//!    zăpadă CR 1-1-3 (cazurile (i) și (ii) pe cele două ape), vânt CR 1-1-4 pe zone și fâșii,
//!    încărcări ale utilizatorului; plus greutatea proprie a tuturor barelor;
//! 3. modelul static: bare 2D cu tălpi continue în noduri (sau toate nodurile articulate),
//!    zăbrele articulate la capete, reazem fix la stânga și simplu la dreapta;
//! 4. pe fiecare acțiune: calcul static; apoi combinațiile SLU CR 0 și verificările EC5 în
//!    fiecare stație a fiecărei bare (întindere / compresiune cu încovoiere, flambaj, deversare,
//!    forfecare); SLS: săgeata tălpii inferioare (fără lunecarea în îmbinări, vezi etapa 5).

use wc_actions::{combinations, Action, ActionKind};
use wc_common::units::{in_kn, in_knm, in_m, in_mm, kn, m, mm};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection_with_slip, BeamScheme, DeflectionInput};
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport, Stability};
use wc_statics::{solve, BeamModel, FrameResult, LoadCase, LoadDirection, MemberLoad, SupportKind};
use wc_truss::{layout, Role};

use crate::beam_analysis::{
    prepare_beam, self_weight_of, AnalysisError, BeamAnalysisInput, BeamElement, ElementLoad,
    LoadSpec, SlsOptions,
};
use crate::roof::pair::mirror_load;

mod joints;
mod model;
mod types;
mod wind;
use joints::*;
pub use model::*;
pub use types::*;
use wind::*;
#[cfg(test)]
mod tests;

pub fn analyze_truss(inp: &TrussInput) -> Result<TrussAnalysis, TrussAnalysisError> {
    let t = layout(&inp.truss).map_err(|e| TrussAnalysisError::Geometry(e.to_string()))?;
    if inp.spacing.is_nan() || inp.spacing <= 0.0 {
        return Err(TrussAnalysisError::Geometry(
            "Distanța dintre ferme trebuie să fie pozitivă".into(),
        ));
    }
    let roof = t.is_roof();
    let nb = t.bars.len();
    let x_ref = t.nodes[t.supports[0].node][0];
    let ridge = ridge_x(&t);
    let has_span = |b: &usize| (bar_x(&t, *b).1 - bar_x(&t, *b).0).abs() > 1e-6;
    let of_role = |r: Role| -> Vec<usize> {
        (0..nb)
            .filter(|&b| t.bars[b].role == r)
            .filter(has_span)
            .collect()
    };
    let top = of_role(Role::TopChord);
    let bottom: Vec<usize> = t.bottom.iter().copied().filter(has_span).collect();
    let collar = of_role(Role::Collar);
    // (bara, pe apa din stânga)
    let top_sides: Vec<(usize, bool)> = top
        .iter()
        .map(|&b| {
            let (a, c) = bar_x(&t, b);
            (b, (a + c) / 2.0 < ridge)
        })
        .collect();

    // ---------------- acțiunile și încărcările pe bare ----------------
    let mut actions = inp.actions.clone();
    let g_idx = find_or_add(&mut actions, ActionKind::Permanent, "G");
    for (i, l) in inp.top_loads.iter().chain(&inp.bottom_loads).enumerate() {
        if l.action >= actions.len() {
            return Err(AnalysisError::BadAction { load: i }.into());
        }
    }
    let mut per_bar: Vec<Vec<ElementLoad>> = vec![Vec::new(); nb];
    let area = |value: f64| ElementLoad {
        action: g_idx,
        load: LoadSpec::Area {
            value,
            direction: LoadDirection::GravityLength,
        },
    };
    if inp.roof_dead_load != 0.0 {
        for &b in &top {
            per_bar[b].push(area(inp.roof_dead_load));
        }
    }
    // tavanul: pe clește (mansardă) sau pe talpa inferioară
    if inp.ceiling_dead_load != 0.0 {
        for &b in if collar.is_empty() { &bottom } else { &collar } {
            per_bar[b].push(area(inp.ceiling_dead_load));
        }
    }
    distribute(&inp.top_loads, &t, &top, x_ref, &mut per_bar);
    distribute(&inp.bottom_loads, &t, &bottom, x_ref, &mut per_bar);
    let manual_snow = inp
        .top_loads
        .iter()
        .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
    let manual_wind = inp
        .top_loads
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Wind);
    let mut wind_cases = Vec::new();
    if roof && inp.auto_wind && !manual_wind {
        wind_cases = truss_wind(
            inp.wind,
            inp.spacing,
            &t,
            &top_sides,
            &mut actions,
            &mut per_bar,
        )?;
    }
    if inp.auto_snow && !manual_snow {
        // (i) μ1 pe toată talpa; la acoperișul în pantă și (ii): 0,5·μ1 pe apa din stânga
        let si = find_or_add(&mut actions, ActionKind::Snow, "S");
        let sii = roof.then(|| {
            let group = actions[si]
                .exclusive_group
                .clone()
                .unwrap_or_else(|| "zăpadă".into());
            actions[si].exclusive_group = Some(group);
            let s2 = actions[si].clone();
            actions.push(Action {
                name: format!("{} (ii)", s2.name),
                ..s2
            });
            actions.len() - 1
        });
        for &(b, left) in &top_sides {
            let snow = |action, factor| ElementLoad {
                action,
                load: LoadSpec::Snow {
                    alpha_deg: Some(t.bar_slope_deg(b)),
                    factor,
                },
            };
            per_bar[b].push(snow(si, 1.0));
            if let Some(sii) = sii {
                per_bar[b].push(snow(sii, if left { 0.5 } else { 1.0 }));
            }
        }
    }
    // zăpada manuală fără unghi: panta barei
    for (b, list) in per_bar.iter_mut().enumerate() {
        for l in list.iter_mut() {
            if let LoadSpec::Snow {
                alpha_deg: ref mut a @ None,
                ..
            } = l.load
            {
                *a = Some(t.bar_slope_deg(b));
            }
        }
    }

    // seismul: două acțiuni AE+ / AE− în lista fermei (barele le preiau prin nume)
    if inp.seismic.is_some() {
        for name in ["AE+", "AE−"] {
            if actions
                .iter()
                .filter(|a| a.kind == ActionKind::Seismic)
                .count()
                < 2
            {
                actions.push(Action::new(name, ActionKind::Seismic).in_group("seism"));
            }
        }
    }

    // fiecare bară încărcată: grindă pe două reazeme, orientată spre +x (oglindită dacă bara
    // e desenată de la dreapta la stânga), apoi încărcările pe bara din fermă
    let n_act = actions.len();
    let mut lcs: Vec<LoadCase> = vec![LoadCase::default(); n_act];
    let mut snow = Vec::new();
    let mut seismic = None;
    for (b, loads) in per_bar.into_iter().enumerate() {
        if loads.is_empty() {
            continue;
        }
        let bar = &t.bars[b];
        let (pi, pj) = (t.nodes[bar.i], t.nodes[bar.j]);
        let mirrored = pj[0] < pi[0];
        let dz = if mirrored {
            pi[1] - pj[1]
        } else {
            pj[1] - pi[1]
        };
        let proj = (pj[0] - pi[0]).abs();
        let beam = BeamModel {
            supports: vec![SupportKind::Pinned; 2],
            spans: vec![m(proj)],
            cantilever_left: None,
            cantilever_right: None,
            slope_deg: dz.atan2(proj).to_degrees(),
            hinges: vec![],
        };
        let prep = prepare_beam(&BeamAnalysisInput {
            element: BeamElement {
                name: format!("{} · {}", inp.name, bar.name),
                member: inp.members.of(bar.role).clone(),
                beam: beam.clone(),
                tributary_width: Some(m(inp.spacing)),
                self_weight: false,
                auto_snow: false,
                auto_wind: None,
                auto_seismic: inp.seismic.is_some(),
                loads,
                sls: SlsOptions {
                    category: inp.sls_category,
                    provisional: false,
                    precamber: m(0.0),
                },
                panel: None,
                deck: None,
            },
            actions: actions.clone(),
            snow: inp.snow,
            wind: inp.wind,
            seismic: inp.seismic,
        })?;
        if snow.is_empty() && bar.role == Role::TopChord {
            snow = prep.snow.clone();
        }
        if seismic.is_none() && bar.role == Role::TopChord {
            seismic = prep.seismic;
        }
        for (la, a) in prep.actions.iter().enumerate() {
            let ga = actions
                .iter()
                .position(|x| x.name == a.name)
                .expect("acțiunile barei vin din lista fermei");
            let lc = beam.load_case(&prep.per_action[la])?;
            for (_, ld) in lc.member_loads {
                let ld = if mirrored { mirror_load(ld) } else { ld };
                lcs[ga].member_loads.push((b, ld));
            }
        }
    }
    // greutatea proprie a barelor
    let mut self_weight = 0.0;
    for (bi, b) in t.bars.iter().enumerate() {
        let q = self_weight_of(inp.members.of(b.role));
        self_weight += wc_common::units::in_kn_per_m(q) * t.bar_length(bi);
        lcs[g_idx]
            .member_loads
            .push((bi, MemberLoad::uniform(q, LoadDirection::GravityLength)));
    }

    // doar acțiunile care încarcă efectiv ferma
    let used: Vec<usize> = (0..n_act)
        .filter(|&a| lcs[a].member_loads.iter().any(|(_, l)| is_nonzero(l)))
        .collect();
    let remap = |i: Option<usize>| i.and_then(|i| used.iter().position(|&u| u == i));
    for c in &mut wind_cases {
        c.action_pressure = remap(c.action_pressure);
        c.action_suction = remap(c.action_suction);
        c.actions_mixed = c
            .actions_mixed
            .iter()
            .filter_map(|&a| remap(Some(a)))
            .collect();
    }
    let actions: Vec<Action> = used.iter().map(|&a| actions[a].clone()).collect();
    let mut lcs: Vec<LoadCase> = used.iter().map(|&a| lcs[a].clone()).collect();

    // aceleași puncte de divizare în toate cazurile (stațiile se pot suprapune)
    let mut cuts: Vec<(usize, f64)> = Vec::new();
    for lc in &lcs {
        for (bi, l) in &lc.member_loads {
            match *l {
                MemberLoad::Point { at, .. } => cuts.push((*bi, at.value)),
                MemberLoad::Distributed { a, b, .. } => {
                    cuts.push((*bi, a.value));
                    if let Some(b) = b {
                        cuts.push((*bi, b.value));
                    }
                }
            }
        }
    }
    cuts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    cuts.dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9);
    for lc in &mut lcs {
        for &(bi, x) in &cuts {
            lc.member_loads.push((
                bi,
                MemberLoad::Point {
                    force: kn(0.0),
                    at: m(x),
                    direction: LoadDirection::GravityLength,
                },
            ));
        }
    }

    // ---------------- calcul static pe acțiuni ----------------
    let frame = truss_frame(&t, &inp.members, inp.continuous_chords);
    let results: Vec<FrameResult> = lcs
        .iter()
        .map(|lc| solve(&frame, lc))
        .collect::<Result<_, _>>()?;
    let ns = t.supports.len();
    let action_reactions: Vec<Vec<[f64; 2]>> = results
        .iter()
        .map(|r| {
            (0..ns)
                .map(|s| [in_kn(r.reactions[s].fx), in_kn(r.reactions[s].fz)])
                .collect()
        })
        .collect();

    // ---------------- SLU ----------------
    let designs: Vec<MemberDesign> = t
        .bars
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
        .collect();
    let combos = combinations::uls(&actions);
    let mut out_combos = Vec::with_capacity(combos.len());
    // cel mai defavorabil rezultat pe bară: (utilizare, combinație, stație, n, m, v, raport)
    type Worst = (f64, usize, f64, f64, f64, f64, MemberReport);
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

    let summary = |s: usize| {
        let mut r = SupportSummary {
            down: f64::MIN,
            down_combo: String::new(),
            up: f64::MAX,
            up_combo: String::new(),
            horizontal: 0.0,
        };
        for c in &out_combos {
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
    };
    let supports: Vec<SupportSummary> = (0..ns).map(summary).collect();

    // ---------------- Îmbinările din noduri ----------------
    let (joints, compliance) = if inp.joints.enabled {
        truss_joints(&t, &frame, &results, &combos, inp)
    } else {
        (vec![], vec![0.0; t.bars.len()])
    };
    // lunecarea: aceleași bare cu rigiditatea axială redusă (L/EA + Σ 1/Kser la capete)
    let slip_results: Option<Vec<FrameResult>> =
        if inp.joints.enabled && inp.joints.slip && compliance.iter().any(|c| *c > 0.0) {
            let mut fs = frame.clone();
            for (bi, mb) in fs.members.iter_mut().enumerate() {
                let l = t.bar_length(bi) * 1000.0;
                let ea = wc_common::units::in_n_mm2(mb.e) * wc_common::units::in_mm2(mb.area);
                let base = l / ea;
                mb.area *= base / (base + compliance[bi]);
            }
            Some(
                lcs.iter()
                    .map(|lc| solve(&fs, lc))
                    .collect::<Result<_, _>>()?,
            )
        } else {
            None
        };

    // ---------------- SLS: săgeata tălpii inferioare ----------------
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
        let ma = bar_x(&t, a).0 + bar_x(&t, a).1;
        let mb = bar_x(&t, b).0 + bar_x(&t, b).1;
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
            let w_slip: Vec<_> = match &slip_results {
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
            let checks = check_deflection_with_slip(&dinp, &actions, &w_inst, &w_slip, 1.0);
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
    let sls = TrussSls {
        checks,
        x: sls_x,
        curve,
        max_utilization: sls_util,
    };

    let uls_max = bars
        .iter()
        .map(|b| b.max_utilization)
        .chain(joints.iter().map(|j| j.utilization))
        .fold(0.0, f64::max);
    let max_utilization = uls_max.max(sls.max_utilization);
    Ok(TrussAnalysis {
        layout: t,
        actions,
        bars,
        combos: out_combos,
        governing,
        sls,
        supports,
        action_reactions,
        snow,
        seismic,
        wind_cases,
        self_weight,
        joints,
        max_utilization,
        ok: max_utilization <= 1.0 + 1e-9,
    })
}
