//! Verificările barelor: elementele continue cu deschiderile lor, starea de eforturi
//! determinantă a fiecărei bare la SLU (EC5 cap. 6) și săgețile la SLS.

use wc_actions::{Action, Combination, CombinationKind};
use wc_common::geom::{dot3, sub3};
use wc_common::units::{kn, knm, m};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection_general, BeamScheme, DeflectionInput};
use wc_ec5::{check_built_up, check_member, BuiltUp, DesignForces, MemberDesign, MemberReport};
use wc_frame3d::{Model, Station};
use wc_materials::coefficients as coef;

use crate::structure3d::elements::{spans, Demand, Element, Spans};
use crate::structure3d::solve::{ferr, Solution};
use crate::structure3d::sway::{sway_posts, vertical, SwayPost};

use super::*;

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

fn model_axes(model: &Model, b: usize) -> [[f64; 3]; 3] {
    wc_frame3d::bar_axes(model, b).unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
}

/// Elementele continue ale structurii și ce se știe despre ele înainte de verificarea barelor.
pub(super) struct Members {
    pub els: Vec<Element>,
    /// Pe bare: stâlpul din piese distanțate sau prinse cu tije din care face parte bara.
    pub columns: Vec<Option<(BuiltUp, f64)>>,
    /// Deschiderile fiecărui element: flambaj, deversare, săgeți.
    pub spans: Vec<Spans>,
    /// Stâlpii ale căror capete se pot deplasa lateral.
    pub sway: Vec<SwayPost>,
}

/// Elementele continue, deschiderile lor și stâlpii cu noduri deplasabile.
pub(super) fn members(
    inp: &Structure3dInput,
    sol: &Solution,
    combos: &[Combination],
    warnings: &mut Vec<String>,
) -> Result<Members, Structure3dError> {
    let model_u = &sol.model_u;
    let els = elements_of(inp, model_u);
    let columns = spaced::columns(inp, &els);
    let demand = axial_demand(inp, sol, combos, &els);
    let el_spans = spans(model_u, &els, &demand).map_err(ferr)?;
    // la ordinul 2, deplasarea laterală e deja în eforturi
    let sway: Vec<SwayPost> = if sol.so.is_some() {
        Vec::new()
    } else {
        sway_posts(model_u, &els, &demand, &el_spans)
    }
    .into_iter()
    .filter(|s| {
        let bar = &inp.bars[els[s.element].bars[0]];
        // β dat de utilizator acoperă deja deplasarea
        s.beta > 1.05 * if s.strong { bar.beta_y } else { bar.beta_z }
    })
    .collect();
    sway_warnings(inp, &els, &sway, warnings);
    Ok(Members {
        els,
        columns,
        spans: el_spans,
        sway,
    })
}

/// Compresiunea maximă din fiecare element (în bară și în talpa comprimată), din toate
/// combinațiile: de ea depinde ce reazeme laterale îl țin.
fn axial_demand(
    inp: &Structure3dInput,
    sol: &Solution,
    combos: &[Combination],
    els: &[Element],
) -> Vec<Demand> {
    let model_u = &sol.model_u;
    els.iter()
        .map(|e| {
            let mut d = Demand::default();
            if e.bars.len() < 2 && !vertical(model_u, e) {
                return d;
            }
            let h = wc_common::units::in_mm(
                inp.sections[inp.bars[e.bars[0]].section].design().section.h,
            ) * 1e-3;
            for &b in &e.bars {
                for (ci, v) in states(combos.len(), sol.variants()) {
                    for s in sol.stations(combos, b, ci, v) {
                        d.n = d.n.max(-s.n);
                        d.flange = d.flange.max((-s.n).max(0.0) + s.my.abs() / h);
                    }
                }
            }
            d
        })
        .collect()
}

/// Avertizările pentru stâlpii ale căror capete se pot deplasa lateral, pe fiecare direcție.
fn sway_warnings(
    inp: &Structure3dInput,
    els: &[Element],
    sway: &[SwayPost],
    warnings: &mut Vec<String>,
) {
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
}

/// Ce le trebuie verificărilor unei bare.
pub(super) struct BarCtx<'a> {
    pub inp: &'a Structure3dInput,
    /// Modelul cu rigiditățile de la SLS.
    pub model: &'a Model,
    pub sol: &'a Solution,
    pub mem: &'a Members,
    pub combos: &'a [Combination],
    /// Acțiunile proiectului, urmate de cele generate.
    pub actions: &'a [Action],
    /// Acțiunile de bază ale fiecărei acțiuni generate.
    pub base: &'a [Vec<usize>],
    pub lengths: &'a [f64],
    /// Barele ținute lateral de plăci.
    pub held: &'a [bool],
    /// bara → (elementul, poziția în element)
    place: Vec<(usize, usize)>,
    /// Capete libere: noduri cu o singură bară și fără reazem.
    free: Vec<bool>,
}

impl<'a> BarCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        inp: &'a Structure3dInput,
        model: &'a Model,
        sol: &'a Solution,
        mem: &'a Members,
        combos: &'a [Combination],
        actions: &'a [Action],
        base: &'a [Vec<usize>],
        lengths: &'a [f64],
        held: &'a [bool],
    ) -> Self {
        let mut degree = vec![0usize; inp.nodes.len()];
        for b in &inp.bars {
            degree[b.i] += 1;
            degree[b.j] += 1;
        }
        let supported: Vec<bool> = (0..inp.nodes.len())
            .map(|n| inp.supports.iter().any(|s| s.node == n))
            .collect();
        let free = (0..inp.nodes.len())
            .map(|n| degree[n] == 1 && !supported[n])
            .collect();
        let els = &mem.els;
        let mut place = vec![(0, 0); inp.bars.len()];
        for (k, e) in els.iter().enumerate() {
            for (q, &b) in e.bars.iter().enumerate() {
                place[b] = (k, q);
            }
        }
        BarCtx {
            inp,
            model,
            sol,
            mem,
            combos,
            actions,
            base,
            lengths,
            held,
            place,
            free,
        }
    }
}

/// Verificarea unei bare: SLU în starea de eforturi determinantă și săgețile la SLS.
pub(super) fn bar_check(cx: &BarCtx, b: usize) -> BarCheck {
    wc_common::cancel::point();
    let BarCtx { inp, sol, mem, .. } = *cx;
    let (ke, q) = cx.place[b];
    let (el, sp) = (&mem.els[ke], &mem.spans[ke]);
    let len = |s: (usize, usize)| el.at[s.1] - el.at[s.0];
    let md = member_of(
        inp,
        b,
        len(sp.y[q]),
        len(sp.z[q]),
        len(sp.ltb[q]),
        cx.held[b],
    );
    let steel = inp.sections[inp.bars[b].section].steel_profile();
    let (u, ci, v, st, rep) = match &steel {
        Some((p, grade)) => steel_state(cx, b, &md, p, *grade),
        None => governing_state(cx, b, &md),
    };
    let sls = bar_sls(cx, b, &md, steel.is_some());
    let fire = if steel.is_some() {
        None
    } else {
        fire_state(cx, b, &md)
    };
    BarCheck {
        length: cx.lengths[b],
        element: ke,
        l_y: md.stability.l_ef_y.map_or(0.0, wc_common::units::in_m),
        l_z: md.stability.l_ef_z.map_or(0.0, wc_common::units::in_m),
        l_ltb: md.stability.l_ef_ltb.map(wc_common::units::in_m),
        sls_span: sls.span,
        max_utilization: u.max(fire.as_ref().map_or(0.0, |f| f.max_utilization)),
        combo: ci,
        sway: sol.so.as_ref().map(|_| SWAYS[v].2.to_string()),
        stations: (sol.so.is_some() || sol.combo_results.is_some())
            .then(|| sol.stations(cx.combos, b, ci, v)),
        x: st.x,
        forces: forces_of(&st),
        report: rep,
        sls: sls.checks,
        sls_utilization: sls.utilization,
        sls_x: sls.x,
        cantilever: sls.cantilever,
        fire,
    }
}

/// Situația de incendiu: bara se verifică pe secțiunea rămasă, în toate combinațiile de incendiu
/// și în fiecare stație. Barele din piese distanțate sau prinse cu tije nu se verifică la foc.
fn fire_state(cx: &BarCtx, b: usize, md: &MemberDesign) -> Option<BarFire> {
    let BarCtx {
        inp, sol, combos, ..
    } = *cx;
    let fd = inp.sections[inp.bars[b].section].fire?;
    if cx.mem.columns[b].is_some() {
        return None;
    }
    let mut best: Option<BarFire> = None;
    for (ci, v) in states(combos.len(), sol.variants()) {
        if combos[ci].kind != CombinationKind::Fire {
            continue;
        }
        for st in sol.stations(combos, b, ci, v) {
            let forces = forces_of(&st);
            let report = wc_ec5::check_member_fire(md, &fd, &forces);
            let u = report.report.max_utilization;
            if best.as_ref().is_none_or(|x| u > x.max_utilization + 1e-12) {
                best = Some(BarFire {
                    combo: ci,
                    x: st.x,
                    forces,
                    report,
                    max_utilization: u,
                });
            }
        }
    }
    best
}

/// SLU: starea de eforturi determinantă a barei, căutată printre stațiile cele mai solicitate
/// din fiecare combinație. Întoarce (utilizarea, combinația, sensul înclinării, stația, raportul).
fn governing_state(
    cx: &BarCtx,
    b: usize,
    md: &MemberDesign,
) -> (f64, usize, usize, Station, MemberReport) {
    let BarCtx {
        inp, sol, combos, ..
    } = *cx;
    let sec = md.section;
    let (a_, wy, wz) = (
        wc_common::units::in_mm2(sec.area()),
        wc_common::units::in_mm3(sec.w_y()),
        wc_common::units::in_mm3(sec.w_z()),
    );
    let group = &inp.sections[inp.bars[b].section];
    let col = cx.mem.columns[b].as_ref().map(|c| &c.0);
    // barele din mai multe piese se verifică pornind de la o piesă
    let one = MemberDesign {
        section: group.member.section,
        ..md.clone()
    };
    let check = |f: &DesignForces, dur: wc_common::LoadDuration| {
        let Some(c) = col else {
            return check_member(md, f, dur);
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
    for (ci, v) in states(combos.len(), sol.variants()) {
        // combinațiile de incendiu se verifică separat, pe secțiunea rămasă
        if combos[ci].kind == CombinationKind::Fire {
            continue;
        }
        let st = sol.stations(combos, b, ci, v);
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
    match best {
        Some(x) => x,
        None => {
            let rep = check(&DesignForces::default(), wc_common::LoadDuration::Permanent);
            (rep.max_utilization, 0, 0, Station::default(), rep)
        }
    }
}

/// SLU pentru o bară de oțel (SR EN 1993-1-1): toate stațiile din toate combinațiile, cu
/// lungimile de flambaj și de deversare ale elementului din care face parte.
fn steel_state(
    cx: &BarCtx,
    b: usize,
    md: &MemberDesign,
    profile: &wc_steel::ISection,
    grade: wc_steel::SteelGrade,
) -> (f64, usize, usize, Station, MemberReport) {
    use wc_steel::member::{c1_from_moments, SteelForces, SteelLengths, SteelMember};
    let BarCtx { sol, combos, .. } = *cx;
    let len = |l: Option<wc_common::units::Length>| l.map(wc_common::units::in_m);
    let (l_y, l_z) = (
        len(md.stability.l_ef_y).unwrap_or(cx.lengths[b]),
        len(md.stability.l_ef_z).unwrap_or(cx.lengths[b]),
    );
    // la o legătură laterală continuă (l_z = 0) nu există flambaj pe z-z
    let l_ltb = len(md.stability.l_ef_ltb).filter(|l| *l > 1e-6);
    let member = |c1: f64| {
        SteelMember::new(
            profile.clone(),
            grade,
            SteelLengths {
                l_y: l_y.max(1e-3),
                l_z: l_z.max(1e-3),
                l_ltb,
                c1,
            },
        )
    };
    // raportul gol (rezistențele lemnului nu se folosesc), cu verificările oțelului
    let blank = |checks: Vec<CheckResult>, dur| {
        let mut r = check_member(md, &DesignForces::default(), dur);
        r.max_utilization = checks.iter().map(|k| k.utilization).fold(0.0, f64::max);
        r.ok = r.max_utilization <= 1.0 + 1e-9;
        r.checks = checks;
        r
    };
    let mut best: Option<(f64, usize, usize, Station, MemberReport)> = None;
    for (ci, v) in states(combos.len(), sol.variants()) {
        let st = sol.stations(combos, b, ci, v);
        // C1 din forma momentului pe bară doar când bara e tot tronsonul dintre legături
        let whole = l_ltb.is_some_and(|l| (l - cx.lengths[b]).abs() < 1e-6);
        let c1 = if whole {
            c1_from_moments(&st.iter().map(|s| s.my).collect::<Vec<_>>())
        } else {
            1.0
        };
        let m = member(c1);
        for s in &st {
            let checks = m.check(&SteelForces {
                n: s.n,
                vy: s.vy,
                vz: s.vz,
                t: s.t,
                my: s.my,
                mz: s.mz,
            });
            let u = checks.iter().map(|k| k.utilization).fold(0.0, f64::max);
            if best.as_ref().is_none_or(|x| u > x.0 + 1e-12) {
                best = Some((u, ci, v, *s, blank(checks, combos[ci].duration)));
            }
        }
    }
    best.unwrap_or_else(|| {
        let rep = blank(Vec::new(), wc_common::LoadDuration::Permanent);
        (0.0, 0, 0, Station::default(), rep)
    })
}

/// Săgețile unei bare la SLS.
struct BarSls {
    checks: Vec<CheckResult>,
    utilization: f64,
    /// Stația determinantă [m].
    x: f64,
    cantilever: bool,
    /// Deschiderea față de care se judecă săgeata [m].
    span: f64,
}

/// SLS: săgeata barei față de coarda dintre reazemele elementului (sau față de capătul ținut,
/// la consolă), pe cele două direcții ale secțiunii, în fiecare stație și în ambele sensuri.
fn bar_sls(cx: &BarCtx, b: usize, md: &MemberDesign, steel: bool) -> BarSls {
    let BarCtx { inp, sol, mem, .. } = *cx;
    let (ke, q) = cx.place[b];
    let (el, sp) = (&mem.els[ke], &mem.spans[ke]);
    let results_sls = sol.sls();
    let ns = sol.results.first().map_or(0, |r| r.bars[b].stations.len());
    let (mut sls, mut sls_u, mut sls_x) = (Vec::new(), 0.0, 0.0);
    let (mut cantilever, mut sls_span) = (false, cx.lengths[b]);
    if let Some(cat) = inp.sections[inp.bars[b].section].sls {
        // oțelul nu are fluaj
        let kdef = if steel {
            0.0
        } else {
            coef::k_def(md.material.kind(), md.service_class)
        };
        let r = model_axes(cx.model, b);
        // bara e parcursă în sensul elementului?
        let forward = el.nodes[q] == inp.bars[b].i;
        for comp in 0..2 {
            let (k0, k1) = sp.defl[comp][q];
            let (n0, n1) = (el.nodes[k0], el.nodes[k1]);
            let span = el.at[k1] - el.at[k0];
            let console = cx.free[n0] || cx.free[n1];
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
                                d(if cx.free[n0] { k1 } else { k0 })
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
                    let (w, worst) = climate::collapse_sls(inp, cx.base, &w);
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
                                        &format!("(predominantă: {})", cx.actions[g].name),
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
    BarSls {
        checks: sls,
        utilization: sls_u,
        x: sls_x,
        cantilever,
        span: sls_span,
    }
}
