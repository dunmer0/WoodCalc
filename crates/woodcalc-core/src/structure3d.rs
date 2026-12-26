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

pub mod assumptions;
pub mod climate;
pub mod elements;
pub mod faces;
pub mod library;
pub mod nodes;
pub mod overhang;
pub mod panels;
pub mod roof;
pub mod saf;
pub mod spaced;
pub mod sway;
pub mod templates;
pub mod walls;

mod checks;
mod loads;
mod model;
mod solve;
mod stability;
#[cfg(test)]
mod tests;
mod tributary;
mod types;

pub use model::*;
pub use tributary::*;
pub use types::*;

use wc_common::geom::{norm3, sub3};
use wc_frame3d::CaseResult;

use checks::{BarCtx, Members};
use loads::Loads;
use solve::Solution;
use stability::*;

/// Lungimea fiecărei bare [m] (0 dacă nodurile ei nu există).
fn bar_lengths(inp: &Structure3dInput) -> Vec<f64> {
    (0..inp.bars.len())
        .map(|b| {
            let bar = &inp.bars[b];
            if bar.i >= inp.nodes.len() || bar.j >= inp.nodes.len() {
                0.0
            } else {
                norm3(sub3(inp.nodes[bar.j].v(), inp.nodes[bar.i].v()))
            }
        })
        .collect()
}

pub fn analyze_structure3d(
    inp: &Structure3dInput,
) -> Result<Structure3dAnalysis, Structure3dError> {
    if inp.bars.is_empty() {
        return Err(Structure3dError::Empty);
    }
    if inp.actions.is_empty() {
        return Err(Structure3dError::NoActions);
    }
    let own_supports = inp.supports.len();
    let coupled = walls::with_supports(inp);
    let inp = coupled.as_ref();
    let model = frame_model(inp)?;
    let na = inp.actions.len();
    let mut warnings = walls::warnings(inp);
    let lengths = bar_lengths(inp);

    let Loads {
        mut cases,
        mut drawn,
        self_weight,
        surfaces,
        trs,
    } = loads::project_loads(inp, &model, &lengths, &mut warnings)?;
    // cazurile generate: vânt pe zone, zăpadă aglomerată, seism
    let gen = climate::generate(inp, &trs, &cases, &mut warnings);
    let climate::Extended {
        actions,
        base,
        seismic,
        combos,
    } = climate::extend(inp, gen, &mut cases, &mut drawn);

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
    let sol = solve::solve_structure(inp, &model, &cases, &combos, &plates, &mut warnings)?;

    // SLU și SLS pe bare
    let mem = checks::members(inp, &sol, &combos, &mut warnings)?;
    let cx = BarCtx::new(
        inp, &model, &sol, &mem, &combos, &actions, &base, &lengths, &held,
    );
    let bars_out: Vec<BarCheck> = (0..inp.bars.len())
        .map(|b| checks::bar_check(&cx, b))
        .collect();
    let plate_results = panels::check(
        inp,
        &plates,
        &combos,
        |k, ci| sol.panel_flow(&combos, k, ci),
        |k| sol.results.iter().map(|r| r.panels[k]).collect(),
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
    if let Some(a) = sol.stability.as_ref().and_then(|s| s.alpha_cr) {
        max_utilization = f64::max(max_utilization, 1.0 / a);
    }
    max_utilization = plate_results
        .iter()
        .map(|p| p.utilization)
        .fold(max_utilization, f64::max);

    // reacțiuni
    let mut reactions = sol.reactions(inp, &combos, &base);
    let wall_reactions = walls::reactions(inp, &actions, &base, &sol.results, &reactions);
    warnings.extend(walls::loose(inp, &wall_reactions));
    // reazemele adăugate de pereți se văd la pereți, nu în lista celor desenate
    reactions.truncate(own_supports);

    let snow_drifts = climate::drift_info(inp);
    let Solution {
        results,
        results_sls,
        stability,
        combo_slack,
        case_slack,
        combo_lifted,
        ..
    } = sol;
    let Members { els, sway, .. } = mem;
    let many = actions.len() > na;
    let results = if many {
        results.into_iter().map(rounded).collect()
    } else {
        results
    };
    let round_all = |v: Vec<CaseResult>| -> Vec<CaseResult> {
        if many {
            v.into_iter().map(rounded).collect()
        } else {
            v
        }
    };
    let mut sls_combos =
        wc_actions::combinations::sls(&actions, wc_actions::CombinationKind::SlsCharacteristic);
    sls_combos.extend(wc_actions::combinations::sls(
        &actions,
        wc_actions::CombinationKind::SlsQuasiPermanent,
    ));
    let assumptions = assumptions::assumptions(inp, stability.as_ref());
    Ok(Structure3dAnalysis {
        assumptions,
        cases_sls: results_sls.map(round_all),
        sls_combos,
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
