//! Planșeu din grinzi de lemn (sistemul PAECO):
//! - **dulapi** simpli (ex. 50×200 / 50×250 la 50–70 cm);
//! - **panou** cu cadru dublu culcat: fața de jos din dulapi mai înalți (ex. 50×150 / 50×200),
//!   fața de sus din rigle 50×100, legate prin traverse; la îmbinarea modulelor grinzile se
//!   dublează (câte `per_face` piese pe fiecare față), interaxul = lățimea modulului.
//!
//! La panou fețele sunt legate prin traverse, deci au aceeași săgeată, dar nu lucrează compus:
//! încărcarea se împarte după rigiditatea la încovoiere, EI_jos / (EI_jos + EI_sus). Miezul
//! (paie) nu se ia în calcul.
//!
//! Fiecare grup de grinzi se calculează ca grindă (SLU, reazeme, săgeți EC5 / NB Tabel 7.3),
//! iar planșeul se verifică la vibrații după EC5 7.3.3 (clădiri de locuit).

pub mod deck;
pub mod diaphragm;
use wc_actions::Action;
use wc_common::units::m;
use wc_ec5::MemberDesign;
use wc_statics::{BeamModel, SupportKind};

use crate::beam_analysis::{AnalysisError, SlsOptions};
use crate::floor::deck::DeckModel;

mod groups;
mod loads;
#[cfg(test)]
mod tests;
mod types;
mod vibration;

pub use types::*;
pub use vibration::{b_from_a, plate_modes};

use groups::{FloorCtx, MainGroups};

/// Grupurile de grinzi de pe un interax: (nume, o piesă, câte piese), cu nota despre alcătuire.
fn group_specs(inp: &FloorInput) -> (Vec<(String, MemberDesign, usize)>, &'static str) {
    match &inp.kind {
        FloorKind::Joists => (vec![("Grinda planșeului".into(), inp.joist.clone(), 1)], ""),
        FloorKind::Panel { top, per_face, .. } => {
            let n = (*per_face).max(1);
            (
                vec![
                    (
                        format!("Fața de jos a panoului ({n} piese la îmbinare)"),
                        inp.joist.clone(),
                        n,
                    ),
                    (
                        format!("Fața de sus a panoului ({n} piese la îmbinare)"),
                        top.clone(),
                        n,
                    ),
                ],
                "Panou cu cadru dublu: fețele au aceeași săgeată (legate prin traverse), fără \
                 conlucrare; încărcarea se împarte după EI. Miezul (paie) nu se ia în calcul.",
            )
        }
    }
}

/// Schema statică a grinzilor: grindă continuă pe reazemele planșeului.
fn floor_beam(inp: &FloorInput) -> BeamModel {
    let n_sp = inp.spans.len().max(1);
    BeamModel {
        spans: inp.spans.iter().map(|x| m(*x)).collect(),
        supports: (0..=n_sp)
            .map(|k| {
                if k == 0 {
                    SupportKind::Pinned
                } else {
                    SupportKind::Roller
                }
            })
            .collect(),
        cantilever_left: None,
        cantilever_right: None,
        slope_deg: 0.0,
        hinges: vec![],
    }
}

/// Grinda compusă dulap + OSB (EC5 Anexa B), doar la dulapi simpli.
fn deck_model(
    inp: &FloorInput,
    s: f64,
    notes: &mut Vec<String>,
) -> Result<Option<DeckModel>, AnalysisError> {
    Ok(match (&inp.kind, &inp.deck) {
        (FloorKind::Joists, Some(d)) => {
            let spans: Vec<f64> = inp.spans.iter().map(|x| x * 1000.0).collect();
            let dm =
                DeckModel::new(d, &inp.joist, s * 1000.0, &spans).map_err(AnalysisError::Deck)?;
            notes.push(format!(
                "Dulap + OSB {:.0} mm lucrând compus (EC5 Anexa B, metoda γ): b_ef = {:.0} mm, \
                 K_ser = {:.0} N/mm pe tijă, γ₁ = {:.2}, (EI)_ef = {:.0} kNm² față de {:.0} kNm² la \
                 dulapul singur. La SLU K_u = 2/3·K_ser, stările t = 0 și t = ∞; săgețile cu fluajul \
                 pe fiecare material (OSB/3 k_def = {:.2}).",
                d.t,
                dm.b_ef,
                dm.k_ser,
                dm.sls_inst.gamma[0],
                dm.sls_inst.ei_ef / 1e9,
                dm.ei_joist / 1e9,
                dm.beam.top.map_or(0.0, |x| x.0.kdef),
            ));
            Some(dm)
        }
        (FloorKind::Panel { .. }, Some(_)) => {
            notes.push(
                "Placa compusă se ia în calcul doar la dulapi simpli; la panou e ignorată.".into(),
            );
            None
        }
        _ => None,
    })
}

/// Calculul planșeului: încărcările, grupurile de grinzi de pe un interax, grinzile de sub
/// pereții paraleli cu ele, reacțiunile pe reazeme și vibrațiile.
pub fn analyze_floor(inp: &FloorInput) -> Result<FloorAnalysis, AnalysisError> {
    let mut notes = Vec::new();
    let s = inp.spacing.max(0.05);
    let (groups_spec, kind_note) = group_specs(inp);
    if !kind_note.is_empty() {
        notes.push(kind_note.to_string());
    }
    let beam = floor_beam(inp);
    let loads = loads::floor_loads(inp, &mut notes)?;
    let deck_model = deck_model(inp, s, &mut notes)?;
    let cx = FloorCtx {
        inp,
        s,
        beam: &beam,
        loads: &loads,
        sls_opt: SlsOptions {
            category: inp.sls,
            provisional: false,
            precamber: wc_common::units::mm(0.0),
        },
    };
    let MainGroups {
        mut groups,
        ei_sum,
        sw_total,
        along_template,
    } = match &inp.kind {
        FloorKind::Panel {
            top,
            per_face,
            girder: Some(gd),
        } => groups::vierendeel_panel(&cx, top, *per_face, gd, &mut notes)?,
        _ => groups::joist_groups(&cx, &groups_spec, deck_model.as_ref())?,
    };
    let n_main = groups.len();
    if let Some(tpl) = &along_template {
        groups::beams_under_walls(&cx, tpl, &mut groups)?;
    }
    let reactions = groups::line_reactions(&groups[..n_main], s);

    let vibration = inp
        .vibration
        .map(|vb| vibration::check_vibration(inp, vb, s, ei_sum, sw_total));
    if vibration.is_some() {
        notes.push(
            "Vibrații (EC5 7.3.3): masa doar din acțiunile permanente; săgeata sub 1 kN pe un \
             interax, cu repartiția transversală a plăcii k_dist = max(0,38 − 0,08·ln(14·(EI)_b/s⁴); \
             0,30) (relația din anexa națională britanică, EC5 nu dă una)."
                .into(),
        );
    }

    let diaphragm = inp
        .diaphragm
        .as_ref()
        .map(|d| diaphragm::check_diaphragm(inp, d));
    let max_utilization = groups
        .iter()
        .map(|g| g.analysis.max_utilization)
        .chain(diaphragm.iter().map(|d| d.max_utilization))
        .chain(
            vibration
                .iter()
                .flat_map(|vb| vb.checks.iter().map(|c| c.utilization)),
        )
        .fold(0.0, f64::max);
    Ok(FloorAnalysis {
        groups,
        reactions,
        vibration,
        deck: deck_model,
        diaphragm,
        notes,
        ok: max_utilization <= 1.0,
        max_utilization,
    })
}

/// Reacțiunile planșeului pe un reazem, ca încărcare liniară [kN/m] pe acțiuni.
pub fn floor_reaction(inp: &FloorInput, right: bool) -> Result<Vec<(Action, f64)>, AnalysisError> {
    let r = analyze_floor(inp)?;
    Ok(r.reactions
        .into_iter()
        .map(|x| (x.action, if right { x.right } else { x.left }))
        .collect())
}

/// Reacțiunea pe reazemul `index` (0 = stânga, apoi reazemele intermediare, ultimul = dreapta).
pub fn floor_support_reaction(
    inp: &FloorInput,
    index: usize,
) -> Result<Vec<(Action, f64)>, AnalysisError> {
    let r = analyze_floor(inp)?;
    Ok(r.reactions
        .into_iter()
        .map(|x| {
            let v = x.supports.get(index).copied().unwrap_or(0.0);
            (x.action, v)
        })
        .collect())
}
