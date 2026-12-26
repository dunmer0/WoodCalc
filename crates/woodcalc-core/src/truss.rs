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

use wc_actions::combinations;
use wc_common::units::in_kn;
use wc_statics::{solve, FrameResult};
use wc_truss::layout;

mod checks;
mod joints;
mod loads;
mod model;
#[cfg(test)]
mod tests;
mod types;
mod wind;

pub use model::*;
pub use types::*;

use checks::Uls;
use joints::*;
use loads::TrussLoads;
use wind::*;

pub fn analyze_truss(inp: &TrussInput) -> Result<TrussAnalysis, TrussAnalysisError> {
    wc_common::cancel::point();
    let t = layout(&inp.truss).map_err(|e| TrussAnalysisError::Geometry(e.to_string()))?;
    if inp.spacing.is_nan() || inp.spacing <= 0.0 {
        return Err(TrussAnalysisError::Geometry(
            "Distanța dintre ferme trebuie să fie pozitivă".into(),
        ));
    }
    let TrussLoads {
        actions,
        cases,
        wind_cases,
        snow,
        seismic,
        self_weight,
    } = loads::truss_loads(inp, &t)?;

    // calcul static pe acțiuni
    let frame = truss_frame(&t, &inp.members, inp.continuous_chords);
    let results: Vec<FrameResult> = cases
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

    let combos = combinations::uls(&actions);
    let Uls {
        combos: out_combos,
        governing,
        bars,
        supports,
    } = checks::check_uls(inp, &t, &combos, &results, &action_reactions);

    // îmbinările din noduri și lunecarea lor
    let (joints, compliance) = if inp.joints.enabled {
        truss_joints(&t, &frame, &results, &combos, inp)
    } else {
        (vec![], vec![0.0; t.bars.len()])
    };
    let slip = slip_results(inp, &t, &frame, &cases, &compliance)?;
    let sls = checks::bottom_chord_sls(inp, &t, &actions, &results, slip.as_deref());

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
