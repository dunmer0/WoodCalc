//! Structuri spațiale libere din bare de lemn (garaje pe stâlpi, foișoare, copertine…).
//!
//! Flux de calcul:
//! 1. modelul: noduri, bare (cu secțiuni pe grupe, articulații la capete, rotirea secțiunii),
//!    reazeme pe grade de libertate;
//! 2. încărcări pe acțiunile proiectului: greutatea proprie a barelor (la prima acțiune permanentă),
//!    suprafețe care își împart încărcarea pe barele din planul lor (permanentă, zăpadă CR 1-1-3
//!    cu μ1 după panta suprafeței, vânt CR 1-1-4 cu c_p dat, presiune normală), încărcări pe bare
//!    și în noduri;
//! 3. calcul static spațial cu element finit de bară (`wc-frame3d`), câte o dată pe acțiune;
//! 4. combinațiile SLU CR 0 prin suprapunere și verificările EC5 (cap. 6) pe fiecare bară, în
//!    stațiile cele mai solicitate; SLS: săgeata față de coarda dintre reazemele elementului (sau a consolei).
//!
//! Împărțirea încărcării unei suprafețe: fiecare punct al suprafeței merge la cea mai apropiată
//! bară purtătoare din planul ei. Implicit purtătoarele sunt barele paralele cele mai numeroase
//! pe drepte distincte (căpriorii, dacă sunt cel puțin 3), altfel toate barele din plan (de ex. la un foișor, fața
//! triunghiulară se împarte pe cei doi căpriori de colț și pe cosoroabă, ca la metoda plicului).

pub mod climate;
pub mod elements;
pub mod faces;
pub mod library;
pub mod nodes;
pub mod overhang;
pub mod panels;
pub mod roof;
pub mod spaced;
pub mod sway;
pub mod templates;
pub mod walls;

use crate::structure3d::elements::{spans, Demand};
use crate::structure3d::sway::{sway_posts, vertical, SwayPost};
use wc_actions::Combination;
use wc_common::geom::{dot3, norm3, sub3};
use wc_common::units::{kn, knm, m};
use wc_ec5::sls::{check_deflection_general, BeamScheme, DeflectionInput};
use wc_ec5::{check_built_up, check_member, DesignForces, MemberDesign, MemberReport};
use wc_frame3d::{BarLoad, BarPoint, CaseResult, Dir, LoadCase, Model, NodeLoad, Station};
use wc_materials::coefficients as coef;

// ---------- suprafețe ----------

// ---------- combinații și verificări ----------

fn combine(cases: &[CaseResult], factors: &[f64], b: usize, s: usize) -> Station {
    let mut o = Station::default();
    for (a, c) in cases.iter().enumerate() {
        let f = factors.get(a).copied().unwrap_or(0.0);
        if f == 0.0 {
            continue;
        }
        let x = &c.bars[b].stations[s];
        o.x = x.x;
        o.n += f * x.n;
        o.vy += f * x.vy;
        o.vz += f * x.vz;
        o.t += f * x.t;
        o.my += f * x.my;
        o.mz += f * x.mz;
        for k in 0..3 {
            o.u[k] += f * x.u[k];
        }
        o.w[0] += f * x.w[0];
        o.w[1] += f * x.w[1];
    }
    o.x = cases[0].bars[b].stations[s].x;
    o
}

/// Cazul de încărcare Σ fᵢ·cazᵢ (pentru calculul neliniar al unei combinații).
fn scaled_sum(cases: &[LoadCase], factors: &[f64]) -> LoadCase {
    let mut o = LoadCase::default();
    for (c, &f) in cases.iter().zip(factors) {
        if f == 0.0 {
            continue;
        }
        o.bar_loads.extend(c.bar_loads.iter().map(|l| BarLoad {
            q1: l.q1 * f,
            q2: l.q2 * f,
            ..*l
        }));
        o.bar_points
            .extend(c.bar_points.iter().map(|p| BarPoint { f: p.f * f, ..*p }));
        o.node_loads.extend(c.node_loads.iter().map(|n| NodeLoad {
            f: n.f.map(|x| x * f),
            ..*n
        }));
    }
    o
}

fn forces_of(s: &Station) -> DesignForces {
    DesignForces {
        n: kn(s.n),
        m_y: knm(s.my),
        m_z: knm(s.mz),
        v_z: kn(s.vz),
        v_y: kn(s.vy),
        m_x: knm(s.t),
    }
}

pub fn analyze_structure3d(
    inp: &Structure3dInput,
) -> Result<Structure3dAnalysis, Structure3dError> {
    if inp.bars.is_empty() {
        return Err(Structure3dError::Empty);
    }
    let own_supports = inp.supports.len();
    let coupled = walls::with_supports(inp);
    let inp = coupled.as_ref();
    let model = frame_model(inp)?;
    let na = inp.actions.len();
    let mut cases: Vec<LoadCase> = vec![LoadCase::default(); na];
    let mut drawn: Vec<Vec<DrawnLoad>> = vec![Vec::new(); na];
    let mut warnings = walls::warnings(inp);
    let lengths: Vec<f64> = (0..inp.bars.len())
        .map(|b| {
            let bar = &inp.bars[b];
            if bar.i >= inp.nodes.len() || bar.j >= inp.nodes.len() {
                0.0
            } else {
                norm3(sub3(inp.nodes[bar.j].v(), inp.nodes[bar.i].v()))
            }
        })
        .collect();

    // greutatea proprie (la piesele distanțate, cu fururile)
    let mut self_weight = 0.0;
    if inp.self_weight {
        let mut packs = vec![0.0; inp.bars.len()];
        for e in elements_of(inp, &model) {
            let l = e.length() * 1e3;
            if let Some(c) = spaced::spaced_column(&inp.sections[inp.bars[e.bars[0]].section], l) {
                for &b in &e.bars {
                    packs[b] = spaced::pack_weight(&c, l);
                }
            }
        }
        match inp.actions.iter().position(|a| a.kind.is_permanent()) {
            Some(g) => {
                for (b, bar) in inp.bars.iter().enumerate() {
                    let w = inp.sections[bar.section].design().weight_per_m() * (1.0 + packs[b]);
                    self_weight += w * lengths[b];
                    cases[g].bar_loads.push(BarLoad {
                        bar: b,
                        q1: -w,
                        q2: -w,
                        a: 0.0,
                        b: None,
                        dir: Dir::Z,
                        projected: false,
                    });
                    drawn[g].push(DrawnLoad {
                        bar: b,
                        a: 0.0,
                        b: lengths[b],
                        q: [0.0, 0.0, -w],
                    });
                }
            }
            None => warnings.push(
                "Nu există nicio acțiune permanentă: greutatea proprie nu s-a adăugat.".into(),
            ),
        }
    }
    // suprafețe
    let mut surfaces = Vec::new();
    let mut trs = Vec::new();
    for si in 0..inp.surfaces.len() {
        let (info, tr) = surface_loads(inp, si, &mut cases, &mut drawn)?;
        if info.lost {
            warnings.push(format!(
                "Suprafața „{}” nu are bare purtătoare în planul ei: încărcarea ei nu s-a aplicat.",
                inp.surfaces[si].name
            ));
        }
        surfaces.push(info);
        trs.push((si, tr));
    }
    if inp.surfaces.iter().any(|s| {
        s.loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Snow { .. }))
    }) && inp.snow.is_none()
    {
        warnings.push(
            "Lipsesc datele de zăpadă ale proiectului: zăpada de pe suprafețe nu s-a aplicat."
                .into(),
        );
    }
    if inp.surfaces.iter().any(|s| {
        s.loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Wind { .. }))
    }) && inp.wind.is_none()
    {
        warnings.push(
            "Lipsesc datele de vânt ale proiectului: vântul de pe suprafețe nu s-a aplicat.".into(),
        );
    }
    // încărcări directe
    for l in &inp.bar_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o încărcare pe bara {}", l.bar + 1),
            });
        }
        cases[l.action].bar_loads.push(BarLoad {
            bar: l.bar,
            q1: l.q1,
            q2: l.q2.unwrap_or(l.q1),
            a: l.a,
            b: l.b,
            dir: l.dir,
            projected: l.projected,
        });
    }
    for l in &inp.point_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o forță pe bara {}", l.bar + 1),
            });
        }
        cases[l.action].bar_points.push(BarPoint {
            bar: l.bar,
            f: l.f,
            at: l.at,
            dir: l.dir,
        });
    }
    for l in &inp.node_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o forță în nodul {}", l.node + 1),
            });
        }
        cases[l.action].node_loads.push(NodeLoad {
            node: l.node,
            f: l.f,
        });
    }

    // cazurile generate: vânt pe zone, zăpadă aglomerată, seism
    let gen = climate::generate(inp, &trs, &cases, &mut warnings);
    let climate::Extended {
        actions,
        base,
        seismic,
        combos,
    } = climate::extend(inp, gen, &mut cases, &mut drawn);

    let ferr = |e: wc_frame3d::FrameError| Structure3dError::Frame(e.to_string());
    // bare doar întinse: fiecare acțiune și fiecare combinație SLU se calculează separat, cu
    // barele comprimate scoase din lucru (fără suprapunere de efecte)
    let lifts = inp.supports.iter().any(|s| s.compression_only && s.uz);
    let nonlinear = lifts
        || inp
            .bars
            .iter()
            .any(|b| b.tension_only || b.compression_only);
    // îmbinări semi-rigide și piese prinse cu tije: la SLU lunecarea Ku = 2/3·Kser (EC5 2.2.2), la SLS Kser
    let semi = inp
        .bars
        .iter()
        .any(|b| has_springs(&b.end_i) || has_springs(&b.end_j))
        || inp.sections.iter().any(|g| g.joined().is_some());
    let plates = panels::prepare(inp);
    for p in &plates {
        if let Some(why) = &p.idle {
            warnings.push(format!(
                "Placa de pe suprafața „{}” nu contravântuiește: {why}.",
                inp.surfaces[p.surface].name
            ));
        }
    }
    let held = panels::held_bars(inp, &plates);
    let semi = semi || plates.iter().any(|p| p.idle.is_none());
    let model_u = if semi {
        let mut u = uls_model(&model, &plates);
        set_built_up(inp, &mut u, true);
        u
    } else {
        model.clone()
    };
    let mut combo_lifted: Vec<Vec<usize>> = Vec::new();
    let (results, results_sls, case_slack, combo_results, combo_slack) = if nonlinear {
        let per = wc_frame3d::solve_unilateral(&model_u, &cases, &cases, false).map_err(ferr)?;
        let per_s = if semi {
            Some(wc_frame3d::solve_unilateral(&model, &cases, &cases, false).map_err(ferr)?)
        } else {
            None
        };
        let combo_cases: Vec<LoadCase> = if inp.second_order {
            Vec::new() // combinațiile se calculează mai jos, la ordinul 2
        } else {
            combos
                .iter()
                .map(|c| scaled_sum(&cases, &c.factors))
                .collect()
        };
        let per_c =
            wc_frame3d::solve_unilateral(&model_u, &combo_cases, &cases, true).map_err(ferr)?;
        if per
            .iter()
            .chain(&per_c)
            .chain(per_s.iter().flatten())
            .any(|r| !r.converged)
        {
            warnings.push("Barele sau reazemele care lucrează într-un singur sens nu s-au stabilizat într-o combinație: rezultatele ei sunt aproximative.".into());
        }
        let case_slack: Vec<Vec<usize>> = per.iter().map(|r| r.slack.clone()).collect();
        let lifted: Vec<Vec<usize>> = per_c.iter().map(|r| r.lifted.clone()).collect();
        let ups: Vec<(usize, usize, f64)> = lifted
            .iter()
            .enumerate()
            .flat_map(|(ci, l)| l.iter().map(move |&si| (ci, si)))
            .map(|(ci, si)| {
                let n = inp.supports[si].node;
                (ci, si, per_c[ci].result.displacements[n][2])
            })
            .collect();
        lift_warnings(inp, &combos, &ups, &mut warnings);
        combo_lifted = lifted;
        let combo_slack: Vec<Vec<usize>> = per_c.iter().map(|r| r.slack.clone()).collect();
        (
            per.into_iter().map(|r| r.result).collect::<Vec<_>>(),
            per_s.map(|v| v.into_iter().map(|r| r.result).collect::<Vec<_>>()),
            case_slack,
            Some(per_c.into_iter().map(|r| r.result).collect::<Vec<_>>()),
            combo_slack,
        )
    } else {
        (
            wc_frame3d::solve(&model_u, &cases).map_err(ferr)?,
            if semi {
                Some(wc_frame3d::solve(&model, &cases).map_err(ferr)?)
            } else {
                None
            },
            Vec::new(),
            None,
            Vec::new(),
        )
    };
    let results_sls = results_sls.as_ref().unwrap_or(&results);
    // ordinul 2: fiecare combinație cu înclinarea structurii în patru sensuri
    let phi = structure_phi(inp);
    let so = if inp.second_order {
        let combo_cases: Vec<LoadCase> = combos
            .iter()
            .map(|c| scaled_sum(&cases, &c.factors))
            .collect();
        Some(second_order_runs(&model_u, &cases, &combo_cases, phi, nonlinear).map_err(ferr)?)
    } else {
        None
    };
    if let Some(so) = so.as_ref().filter(|_| lifts) {
        let ups: Vec<(usize, usize, f64)> = so
            .runs
            .iter()
            .enumerate()
            .flat_map(|(ci, v)| {
                v.iter()
                    .flat_map(move |r| r.lifted.iter().map(move |l| (ci, l.0, l.1)))
            })
            .collect();
        lift_warnings(inp, &combos, &ups, &mut warnings);
        combo_lifted = so
            .runs
            .iter()
            .map(|v| {
                let mut l: Vec<usize> = v
                    .iter()
                    .flat_map(|r| r.lifted.iter().map(|x| x.0))
                    .collect();
                l.sort_unstable();
                l.dedup();
                l
            })
            .collect();
    }
    let combo_slack = match &so {
        Some(so) if nonlinear => so
            .runs
            .iter()
            .map(|v| v.first().map_or(Vec::new(), |r| r.slack.clone()))
            .collect(),
        _ => combo_slack,
    };
    let stability = so.as_ref().map(|so| {
        let unstable: Vec<usize> = (0..combos.len())
            .filter(|&c| so.runs[c].iter().any(|r| !r.stable))
            .collect();
        if so.runs.iter().flatten().any(|r| !r.converged) {
            warnings.push("Ordinul 2: calculul nu s-a stabilizat într-o combinație, rezultatele ei sunt aproximative.".into());
        }
        if let Some(&c) = unstable.first() {
            warnings.push(format!(
                "Structura își pierde stabilitatea în {} din {} combinații SLU (de ex. {}). Mai pune contravântuiri sau noduri rigide, ori mărește secțiunile. Pentru combinațiile acestea eforturile afișate sunt cele de ordinul 1.",
                unstable.len(),
                combos.len(),
                combos[c].name
            ));
        }
        StabilityInfo {
            phi,
            alpha_cr: so.alpha.map(|a| a.0),
            combo: so.alpha.map(|a| a.1),
            unstable,
        }
    });

    // SLU
    let mut bars_out = Vec::with_capacity(inp.bars.len());
    // capete libere: nod cu o singură bară și fără reazem
    let mut degree = vec![0usize; inp.nodes.len()];
    for b in &inp.bars {
        degree[b.i] += 1;
        degree[b.j] += 1;
    }
    let supported: Vec<bool> = (0..inp.nodes.len())
        .map(|n| inp.supports.iter().any(|s| s.node == n))
        .collect();
    let free = |n: usize| degree[n] == 1 && !supported[n];
    // eforturile combinate, pe bare, combinații și sensuri ale înclinării (la ordinul 2)
    let variants = if so.is_some() { SWAYS.len() } else { 1 };
    let stations = |b: usize, ci: usize, v: usize| -> Vec<Station> {
        if let Some(so) = &so {
            return so.runs[ci][v].forces[b]
                .iter()
                .zip(&results[0].bars[b].stations)
                .map(|(f, s)| Station {
                    x: s.x,
                    n: f[0] as f64,
                    vy: f[1] as f64,
                    vz: f[2] as f64,
                    t: f[3] as f64,
                    my: f[4] as f64,
                    mz: f[5] as f64,
                    ..Default::default()
                })
                .collect();
        }
        match &combo_results {
            Some(cr) => cr[ci].bars[b].stations.clone(),
            None => (0..results.first().map_or(0, |r| r.bars[b].stations.len()))
                .map(|s| combine(&results, &combos[ci].factors, b, s))
                .collect(),
        }
    };
    // elementele continue și deschiderile lor
    let els = elements_of(inp, &model_u);
    let columns = spaced::columns(inp, &els);
    let demand: Vec<Demand> = els
        .iter()
        .map(|e| {
            let mut d = Demand::default();
            if e.bars.len() < 2 && !vertical(&model_u, e) {
                return d;
            }
            let h = wc_common::units::in_mm(
                inp.sections[inp.bars[e.bars[0]].section].design().section.h,
            ) * 1e-3;
            for &b in &e.bars {
                for (ci, v) in states(combos.len(), variants) {
                    for s in stations(b, ci, v) {
                        d.n = d.n.max(-s.n);
                        d.flange = d.flange.max((-s.n).max(0.0) + s.my.abs() / h);
                    }
                }
            }
            d
        })
        .collect();
    let el_spans = spans(&model_u, &els, &demand).map_err(ferr)?;
    // la ordinul 2, deplasarea laterală e deja în eforturi
    let sway: Vec<SwayPost> = if so.is_some() {
        Vec::new()
    } else {
        sway_posts(&model_u, &els, &demand, &el_spans)
    }
    .into_iter()
    .filter(|s| {
        let bar = &inp.bars[els[s.element].bars[0]];
        // β dat de utilizator acoperă deja deplasarea
        s.beta > 1.05 * if s.strong { bar.beta_y } else { bar.beta_z }
    })
    .collect();
    for (dir, axis) in ["X", "Y"].iter().enumerate() {
        let names: Vec<String> = sway
            .iter()
            .filter(|s| s.dir == dir)
            .map(|s| {
                let b = els[s.element].bars[0];
                let name = match inp.bars[b].name.trim() {
                    "" => format!("Bara {}", b + 1),
                    n => n.to_string(),
                };
                format!(
                    "{name} (β{} ≥ {})",
                    if s.strong { "y" } else { "z" },
                    format!("{:.2}", s.beta).replace('.', ",")
                )
            })
            .collect();
        if !names.is_empty() {
            warnings.push(format!(
                "Pe direcția {axis} structura nu e contravântuită și capetele acestor stâlpi se pot deplasa lateral: {}. Flambajul lor e calculat cu un β prea mic: mărește β sau adaugă contravântuiri.",
                names.join(", ")
            ));
        }
    }
    // bara → (elementul, poziția în element)
    let mut place = vec![(0, 0); inp.bars.len()];
    for (k, e) in els.iter().enumerate() {
        for (q, &b) in e.bars.iter().enumerate() {
            place[b] = (k, q);
        }
    }
    #[allow(clippy::needless_range_loop)]
    for b in 0..inp.bars.len() {
        let (ke, q) = place[b];
        let (el, sp) = (&els[ke], &el_spans[ke]);
        let len = |s: (usize, usize)| el.at[s.1] - el.at[s.0];
        let md = member_of(inp, b, len(sp.y[q]), len(sp.z[q]), len(sp.ltb[q]), held[b]);
        let sec = md.section;
        let (a_, wy, wz) = (
            wc_common::units::in_mm2(sec.area()),
            wc_common::units::in_mm3(sec.w_y()),
            wc_common::units::in_mm3(sec.w_z()),
        );
        let group = &inp.sections[inp.bars[b].section];
        let col = columns[b].as_ref().map(|c| &c.0);
        // barele din mai multe piese se verifică pornind de la o piesă
        let one = MemberDesign {
            section: group.member.section,
            ..md.clone()
        };
        let check = |f: &DesignForces, dur: wc_common::LoadDuration| {
            let Some(c) = col else {
                return check_member(&md, f, dur);
            };
            let mut r = check_built_up(&one, c, f, dur);
            r.checks
                .extend(spaced::connection_checks(group, c, &one, f, dur));
            r.max_utilization = r.checks.iter().map(|k| k.utilization).fold(0.0, f64::max);
            r.ok = r.max_utilization <= 1.0 + 1e-9;
            r
        };
        let lz = md.stability.l_ef_z.map_or(0.0, wc_common::units::in_mm);
        // doar pentru alegerea stațiilor, deci o singură durată
        const ANY: wc_common::LoadDuration = wc_common::LoadDuration::ShortTerm;
        let ns = results.first().map_or(0, |r| r.bars[b].stations.len());
        // stațiile candidate: tensiunea normală maximă, forța tăietoare maximă, N maxim, T maxim
        let sigma = |s: &Station| {
            let z = match col {
                Some(c) => c.bending_stress(s.mz * 1e6, s.vy * 1e3, lz, ANY),
                None => s.mz.abs() / wz * 1e6,
            };
            s.n.abs() * 1e3 / a_ + s.my.abs() / wy * 1e6 + z
        };
        // întinderea medie din piesa de margine a unei bare din mai multe piese: crește când N scade
        let pull = |s: &Station| {
            col.map_or(0.0, |c| {
                (s.n * 1e3 / a_ + c.outer_stress(s.mz * 1e6, lz, ANY)).max(0.0)
            })
        };
        let mut cands: Vec<(f64, usize, usize, Station)> = Vec::new();
        for (ci, v) in states(combos.len(), variants) {
            let st = stations(b, ci, v);
            let mut cand: Vec<usize> = Vec::new();
            let mut push_max = |f: &dyn Fn(&Station) -> f64| {
                if let Some((k, _)) = st
                    .iter()
                    .enumerate()
                    .max_by(|x, y| f(x.1).total_cmp(&f(y.1)))
                {
                    if !cand.contains(&k) {
                        cand.push(k);
                    }
                }
            };
            push_max(&sigma);
            push_max(&|s: &Station| s.vz.hypot(s.vy));
            push_max(&|s: &Station| -s.n);
            push_max(&|s: &Station| s.t.abs());
            if col.is_some() {
                push_max(&pull);
            }
            cands.extend(cand.into_iter().map(|k| (sigma(&st[k]), ci, v, st[k])));
        }
        // de la cea mai solicitată; o stare cu toate eforturile mai mici decât ale alteia deja
        // verificate (același sens al lui N, aceeași durată) nu poate fi determinantă
        cands.sort_by(|x, y| y.0.total_cmp(&x.0));
        let covers = |a: &Station, b: &Station| {
            let ge = |x: f64, y: f64| x.abs() >= y.abs();
            (a.n >= 0.0) == (b.n >= 0.0)
                && ge(a.n, b.n)
                && ge(a.my, b.my)
                && ge(a.mz, b.mz)
                && ge(a.vy, b.vy)
                && ge(a.vz, b.vz)
                && ge(a.t, b.t)
                && pull(a) >= pull(b)
        };
        let mut done: Vec<(wc_common::LoadDuration, Station)> = Vec::new();
        let mut best: Option<(f64, usize, usize, Station, MemberReport)> = None;
        for (_, ci, v, st) in cands {
            let dur = combos[ci].duration;
            if done.iter().any(|(d, s)| *d == dur && covers(s, &st)) {
                continue;
            }
            let rep = check(&forces_of(&st), dur);
            let better = best.as_ref().is_none_or(|x| {
                rep.max_utilization > x.0 + 1e-12
                    || ((rep.max_utilization - x.0).abs() <= 1e-12 && (ci, v) < (x.1, x.2))
            });
            if better {
                best = Some((rep.max_utilization, ci, v, st, rep));
            }
            done.push((dur, st));
        }
        // SLS
        let (mut sls, mut sls_u, mut sls_x) = (Vec::new(), 0.0, 0.0);
        let (mut cantilever, mut sls_span) = (false, lengths[b]);
        if let Some(cat) = inp.sections[inp.bars[b].section].sls {
            let kdef = coef::k_def(md.material.kind(), md.service_class);
            let r = model_axes(&model, b);
            // bara e parcursă în sensul elementului?
            let forward = el.nodes[q] == inp.bars[b].i;
            for comp in 0..2 {
                let (k0, k1) = sp.defl[comp][q];
                let (n0, n1) = (el.nodes[k0], el.nodes[k1]);
                let span = el.at[k1] - el.at[k0];
                let console = free(n0) || free(n1);
                let dinp = DeflectionInput {
                    material: md.material,
                    service_class: md.service_class,
                    section: md.section,
                    scheme: if console {
                        BeamScheme::Cantilever
                    } else {
                        BeamScheme::SimplySupported
                    },
                    span: m(span),
                    category: cat,
                    provisional: false,
                    precamber: m(0.0),
                    inst_limit: None,
                };
                for s in 0..ns {
                    for sign in [-1.0, 1.0] {
                        let w: Vec<f64> = results_sls
                            .iter()
                            .map(|c| {
                                let st = &c.bars[b].stations[s];
                                // deplasarea axei elementului (cu excentricitatea ei) în nodul k
                                let d = |k: usize| {
                                    let e = k.min(el.bars.len() - 1);
                                    let bar = el.bars[e];
                                    let st = &c.bars[bar].stations;
                                    // capătul i al barei e în nodul k?
                                    if inp.bars[bar].i == el.nodes[k] {
                                        st[0].u
                                    } else {
                                        st[st.len() - 1].u
                                    }
                                };
                                let base = if console {
                                    // consolă: față de capătul ținut
                                    d(if free(n0) { k1 } else { k0 })
                                } else {
                                    let x = if forward {
                                        el.at[q] + st.x
                                    } else {
                                        el.at[q + 1] - st.x
                                    };
                                    let t = (x - el.at[k0]) / span;
                                    let (a, b) = (d(k0), d(k1));
                                    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
                                };
                                sign * dot3(sub3(st.u, base), r[comp + 1])
                            })
                            .collect();
                        let (w, worst) = climate::collapse_sls(inp, &base, &w);
                        let creep = |i: usize, psi: f64| psi * kdef * w[i];
                        let chk = check_deflection_general(&dinp, &inp.actions, &w, kdef, &creep);
                        let u = chk.iter().map(|c| c.utilization).fold(0.0, f64::max);
                        if u > sls_u || sls.is_empty() {
                            sls_u = u;
                            cantilever = console;
                            sls_span = span;
                            sls_x = results_sls[0].bars[b].stations[s].x;
                            sls = chk
                                .into_iter()
                                .map(|mut c| {
                                    // numele cazului generat determinant în locul acțiunii de bază
                                    for &(i, g) in &worst {
                                        c.title = c.title.replace(
                                            &format!("(predominantă: {})", inp.actions[i].name),
                                            &format!("(predominantă: {})", actions[g].name),
                                        );
                                    }
                                    c.title = format!(
                                        "{} · pe {}",
                                        c.title,
                                        if comp == 1 {
                                            "direcția h"
                                        } else {
                                            "direcția b"
                                        }
                                    );
                                    c
                                })
                                .collect();
                        }
                    }
                }
            }
        }
        let (u, ci, v, st, rep) = match best {
            Some(x) => x,
            None => {
                let rep = check(&DesignForces::default(), wc_common::LoadDuration::Permanent);
                (rep.max_utilization, 0, 0, Station::default(), rep)
            }
        };
        bars_out.push(BarCheck {
            length: lengths[b],
            element: ke,
            l_y: md.stability.l_ef_y.map_or(0.0, wc_common::units::in_m),
            l_z: md.stability.l_ef_z.map_or(0.0, wc_common::units::in_m),
            l_ltb: md.stability.l_ef_ltb.map(wc_common::units::in_m),
            sls_span,
            max_utilization: u,
            combo: ci,
            sway: so.as_ref().map(|_| SWAYS[v].2.to_string()),
            stations: (so.is_some() || combo_results.is_some()).then(|| stations(b, ci, v)),
            x: st.x,
            forces: forces_of(&st),
            report: rep,
            sls,
            sls_utilization: sls_u,
            sls_x,
            cantilever,
        });
    }
    let plate_results = panels::check(
        inp,
        &plates,
        &combos,
        |k, ci| match (&so, &combo_results) {
            // la ordinul 2, sensul înclinării cu fluxul cel mai mare
            (Some(so), _) => so.runs[ci].iter().map(|r| r.panels[k]).fold(0.0, |a, v| {
                if v.abs() > a.abs() {
                    v
                } else {
                    a
                }
            }),
            (None, Some(cr)) => cr[ci].panels[k],
            (None, None) => results
                .iter()
                .zip(&combos[ci].factors)
                .map(|(r, f)| r.panels[k] * f)
                .sum(),
        },
        |k| results.iter().map(|r| r.panels[k]).collect(),
    );
    let (mut max_utilization, governing_bar) = bars_out
        .iter()
        .enumerate()
        .map(|(k, b)| (b.max_utilization.max(b.sls_utilization), k))
        .fold((0.0, None), |acc, (u, k)| {
            if u > acc.0 || acc.1.is_none() {
                (u, Some(k))
            } else {
                acc
            }
        });

    // α_cr sub 1 = structură instabilă: și ea depășește 100%
    if let Some(a) = stability.as_ref().and_then(|s| s.alpha_cr) {
        max_utilization = f64::max(max_utilization, 1.0 / a);
    }
    max_utilization = plate_results
        .iter()
        .map(|p| p.utilization)
        .fold(max_utilization, f64::max);

    // reacțiuni
    let mut reactions: Vec<ReactionEnvelope> = inp
        .supports
        .iter()
        .enumerate()
        .map(|(si, s)| {
            let per_case: Vec<[f64; 6]> = results.iter().map(|r| r.reactions[si].f).collect();
            let mut mx = [f64::MIN; 6];
            let mut mn = [f64::MAX; 6];
            for (ci, c) in combos.iter().enumerate() {
                for q in 0..6 {
                    let mut add = |v: f64| {
                        mx[q] = mx[q].max(v);
                        mn[q] = mn[q].min(v);
                    };
                    match (&so, &combo_results) {
                        (Some(so), _) => so.runs[ci].iter().for_each(|r| add(r.reactions[si][q])),
                        (_, Some(cr)) => add(cr[ci].reactions[si].f[q]),
                        _ => add(per_case.iter().zip(&c.factors).map(|(r, f)| r[q] * f).sum()),
                    }
                }
            }
            if combos.is_empty() {
                mx = [0.0; 6];
                mn = [0.0; 6];
            }
            ReactionEnvelope {
                node: s.node,
                max: mx,
                min: mn,
                per_action: climate::collapse_reactions(inp, &base, &per_case),
            }
        })
        .collect();
    let wall_reactions = walls::reactions(inp, &actions, &base, &results, &reactions);
    warnings.extend(walls::loose(inp, &wall_reactions));
    // reazemele adăugate de pereți se văd la pereți, nu în lista celor desenate
    reactions.truncate(own_supports);

    let snow_drifts = climate::drift_info(inp);
    let results = if actions.len() > na {
        results.into_iter().map(rounded).collect()
    } else {
        results
    };
    Ok(Structure3dAnalysis {
        actions,
        seismic,
        stability,
        snow_drifts,
        overhangs: climate::overhang_info(inp, &trs),
        combos,
        cases: results,
        bars: bars_out,
        elements: els,
        max_utilization,
        governing_bar,
        reactions,
        surfaces,
        self_weight,
        loads: drawn,
        warnings,
        combo_slack,
        case_slack,
        combo_lifted,
        sway_posts: sway,
        panels: plate_results,
        walls: wall_reactions,
    })
}

/// Avertizările pentru reazemele care se ridică: (combinația, reazemul, deplasarea în sus [mm]).
fn lift_warnings(
    inp: &Structure3dInput,
    combos: &[Combination],
    ups: &[(usize, usize, f64)],
    warnings: &mut Vec<String>,
) {
    for (si, s) in inp.supports.iter().enumerate() {
        // combinația în care nodul se ridică cel mai mult
        let worst = ups
            .iter()
            .filter(|x| x.1 == si)
            .max_by(|a, b| a.2.total_cmp(&b.2));
        if let Some(&(ci, _, u)) = worst {
            warnings.push(format!(
                "Reazemul din nodul {} se ridică {} în {}: are nevoie de ancoraj la smulgere.",
                s.node + 1,
                if u > 100.0 {
                    "(nimic nu îl mai ține)".to_string()
                } else {
                    format!("cu {u:.1} mm")
                },
                combos[ci].name
            ));
        }
    }
}

/// Rezultatul cu 7 cifre semnificative: cu multe cazuri generate, transferul spre interfață
/// rămâne mic.
fn rounded(mut r: CaseResult) -> CaseResult {
    let f = |x: &mut f64| *x = (*x as f32).to_string().parse().unwrap_or(*x);
    for s in r.bars.iter_mut().flat_map(|b| b.stations.iter_mut()) {
        for x in [
            &mut s.n, &mut s.vy, &mut s.vz, &mut s.t, &mut s.my, &mut s.mz,
        ] {
            f(x);
        }
        s.u.iter_mut().chain(s.w.iter_mut()).for_each(f);
    }
    r
}

fn model_axes(model: &Model, b: usize) -> [[f64; 3]; 3] {
    wc_frame3d::bar_axes(model, b).unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
}

#[cfg(test)]
mod tests;

mod model;
mod stability;
mod tributary;
mod types;
pub use model::*;
use stability::*;
pub use tributary::*;
pub use types::*;
