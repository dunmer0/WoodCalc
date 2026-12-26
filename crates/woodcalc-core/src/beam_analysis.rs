//! Analiza completă a unui element de tip grindă (grindă simplă, continuă, consolă, căprior):
//! încărcări pe acțiuni → calcul static → combinații CR 0 → verificări EC5 în fiecare
//! stație, săgeți SLS și verificarea reazemelor.

use wc_actions::combinations;
use wc_common::math::argmax_by;
use wc_common::units::{clean, in_m, kn, m};
use wc_statics::{solve, BeamLoad, FrameResult, LoadDirection};

mod checks;
mod prepare;
#[cfg(test)]
mod tests;
mod types;

pub use prepare::*;
pub use types::*;

use checks::{PanelChords, Solved};

pub fn analyze_beam(inp: &BeamAnalysisInput) -> Result<BeamAnalysis, AnalysisError> {
    wc_common::cancel::point();
    analyze_prepared(&inp.element, prepare_beam(inp)?)
}

/// Aceleași puncte de divizare pentru toate acțiunile (și pentru forțele adăugate ulterior):
/// fiecare acțiune primește o forță nulă acolo unde alta are o forță concentrată.
fn align_point_loads(per_action: &mut [Vec<BeamLoad>]) {
    let mut xs: Vec<f64> = per_action
        .iter()
        .flatten()
        .filter_map(|l| match *l {
            BeamLoad::Point { x, .. } => Some(x.value),
            _ => None,
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    for list in per_action.iter_mut() {
        let have: Vec<f64> = list
            .iter()
            .filter_map(|l| match *l {
                BeamLoad::Point { x, .. } => Some(x.value),
                _ => None,
            })
            .collect();
        for &x in xs
            .iter()
            .filter(|x| !have.iter().any(|h| (h - **x).abs() < 1e-9))
        {
            list.push(BeamLoad::Point {
                p: kn(0.0),
                x: m(x),
                direction: LoadDirection::GravityLength,
            });
        }
    }
}

/// A doua parte: calcul static pe acțiuni, combinații CR 0, verificări EC5.
/// Se pot adăuga încărcări în `per_action` între cele două etape (ex. forțe de legătură).
pub fn analyze_prepared(
    el: &BeamElement,
    prep: PreparedBeam,
) -> Result<BeamAnalysis, AnalysisError> {
    let PreparedBeam {
        actions,
        mut per_action,
        self_weight: sw,
        snow,
        wind,
        wall_wind,
        snow_drift,
        seismic,
    } = prep;
    align_point_loads(&mut per_action);

    let panel_model = panel_model_of(el)?;
    let deck_model = deck_model_of(el)?;
    let stiffness = match (&el.panel, &panel_model) {
        (Some(pg), Some(pm)) => crate::panel::equivalent_stiffness(pg, &el.member, pm),
        _ => element_stiffness(el)?,
    };
    let frame = el.beam.to_frame(stiffness)?;
    let parts = el.beam.parts();
    let cos = el.beam.slope_deg.to_radians().cos();
    let support_nodes = el.beam.support_nodes();
    let node_x: Vec<f64> = std::iter::once(0.0)
        .chain(parts.iter().map(|p| in_m(p.x_start + p.projected)))
        .collect();
    let support_x: Vec<f64> = support_nodes.iter().map(|&n| clean(node_x[n])).collect();

    let results: Vec<FrameResult> = per_action
        .iter()
        .map(|loads| {
            el.beam
                .load_case(loads)
                .map_err(AnalysisError::from)
                .and_then(|lc| Ok(solve(&frame, &lc)?))
        })
        .collect::<Result<_, _>>()?;

    let action_reactions: Vec<Vec<SupportReaction>> = results
        .iter()
        .map(|res| {
            (0..support_nodes.len())
                .map(|si| SupportReaction {
                    x: m(support_x[si]),
                    fz: res.reactions[si].fz,
                    fx: res.reactions[si].fx,
                    my: res.reactions[si].my,
                })
                .collect()
        })
        .collect();

    let sv = Solved {
        el,
        actions: &actions,
        parts: &parts,
        cos,
        results: &results,
        support_x: &support_x,
        panel_model: panel_model.as_ref(),
        deck_model: deck_model.as_ref(),
    };
    // SLU
    let mut chords = PanelChords::default();
    let out: Vec<ComboAnalysis> = combinations::uls(&actions)
        .into_iter()
        .map(|c| checks::combo_analysis(&sv, c, &mut chords))
        .collect();
    let governing = argmax_by(&out, |c| c.report.max_utilization);
    // SLS
    let sls: Vec<PartSls> = parts
        .iter()
        .map(|part| checks::part_sls(&sv, part))
        .collect();

    let uls_max = out
        .iter()
        .map(|c| c.report.max_utilization)
        .fold(0.0, f64::max);
    let sls_max = sls
        .iter()
        .flat_map(|s| s.checks.iter())
        .map(|c| c.utilization)
        .fold(0.0, f64::max);
    // situația de incendiu: secțiunea simplă, cu gruparea accidentală
    let fire = el
        .fire
        .filter(|_| el.panel.is_none() && el.deck.is_none())
        .map(|fd| checks::fire_analysis(&sv, fd));
    let panel = match (&el.panel, panel_model) {
        (Some(pg), Some(pm)) => Some(checks::panel_result(el, pg, pm, &out, chords)),
        _ => None,
    };
    let max_utilization = uls_max
        .max(sls_max)
        .max(panel.as_ref().map_or(0.0, |p| p.max_utilization))
        .max(fire.as_ref().map_or(0.0, |f| f.max_utilization));
    Ok(BeamAnalysis {
        panel,
        deck: deck_model,
        fire,
        parts,
        support_x,
        actions,
        self_weight: sw,
        combos: out,
        governing,
        action_reactions,
        sls,
        snow,
        wind,
        wall_wind,
        snow_drift,
        seismic,
        max_utilization,
        ok: max_utilization <= 1.0 + 1e-9,
    })
}
