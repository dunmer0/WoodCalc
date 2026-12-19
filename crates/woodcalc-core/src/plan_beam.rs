//! Grinda de lemn din planul clădirii: pe ea stau pereți de la etaj și / sau reazemă un planșeu.
//! Încărcările se generează din elementele care stau pe ea (pe acțiunile proiectului), grinda se
//! calculează ca element obișnuit, iar reacțiunile ei coboară ca forțe concentrate pe pereții de
//! reazem.

use serde::{Deserialize, Serialize};
use wc_actions::Action;
use wc_common::units::in_kn;
use wc_statics::LoadDirection;

use crate::beam_analysis::{
    analyze_beam, AnalysisError, BeamAnalysis, BeamAnalysisInput, BeamElement, ElementLoad,
    LoadSpec,
};
use crate::floor::{floor_support_reaction, FloorInput};
use crate::wall::{base_loads, WallInput};
use wc_steel::beam::{SteelLoad, SteelLoadKind};
use wc_steel::{analyze_steel_beam, SteelBeam, SteelBeamInput, SteelBeamResult};

/// Un perete de sus care stă pe grindă între abscisele `x1` și `x2` [m, de la reazemul stâng].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamWallLoad {
    pub wall: Box<WallInput>,
    pub x1: f64,
    pub x2: f64,
}

/// Un planșeu care reazemă pe grindă (reazemul `support` al grinzilor lui), între `x1` și `x2`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamFloorLoad {
    pub floor: Box<FloorInput>,
    pub support: usize,
    pub x1: f64,
    pub x2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanBeamInput {
    /// Grinda (secțiune, deschidere, SLS); încărcările ei se înlocuiesc cu cele generate
    pub element: BeamElement,
    #[serde(default)]
    pub walls: Vec<BeamWallLoad>,
    #[serde(default)]
    pub floors: Vec<BeamFloorLoad>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanBeamResult {
    /// Încărcările generate (indicii acțiunilor sunt cei din `actions` de la intrare)
    pub loads: Vec<ElementLoad>,
    /// Reacțiunile caracteristice pe acțiuni [kN], inclusiv greutatea proprie: (stânga, dreapta)
    pub reactions: Vec<(f64, f64)>,
    pub analysis: BeamAnalysis,
    pub notes: Vec<String>,
}

fn find(actions: &[Action], a: &Action) -> Option<usize> {
    actions
        .iter()
        .position(|x| x.name == a.name && x.kind == a.kind)
}

/// Încărcările liniare din pereții și planșeele de pe grindă: (acțiune, q [kN/m], x1, x2).
type RangeLoad = (usize, f64, f64, f64);

fn generated_loads(
    walls: &[BeamWallLoad],
    floors: &[BeamFloorLoad],
    actions: &[Action],
) -> Result<(Vec<RangeLoad>, Vec<String>), AnalysisError> {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let mut range = |action: usize, q: f64, x1: f64, x2: f64| {
        if q.abs() > 1e-9 && x2 > x1 {
            out.push((action, q, x1, x2));
        }
    };
    for w in walls {
        let (r, q) = base_loads(&w.wall)
            .map_err(|e| AnalysisError::Source(format!("peretele „{}”: {e}", w.wall.name)))?;
        for (a, qa) in r.actions.iter().zip(q) {
            match find(actions, a) {
                Some(k) => range(k, qa, w.x1.min(w.x2), w.x1.max(w.x2)),
                None if qa.abs() > 1e-9 => notes.push(format!(
                    "Acțiunea „{}” de pe peretele „{}” nu e în proiect și nu s-a luat pe grindă.",
                    a.name, w.wall.name
                )),
                None => {}
            }
        }
        notes.push(format!(
            "Pe grindă stă peretele „{}” între {:.2} și {:.2} m (încărcarea de la baza lui).",
            w.wall.name, w.x1, w.x2
        ));
    }
    for f in floors {
        let rs = floor_support_reaction(&f.floor, f.support)?;
        for (a, q) in rs {
            if let Some(k) = find(actions, &a) {
                range(k, q, f.x1.min(f.x2), f.x1.max(f.x2));
            }
        }
        notes.push(format!(
            "Pe grindă reazemă planșeul „{}” (reazemul {}) între {:.2} și {:.2} m.",
            f.floor.name, f.support, f.x1, f.x2
        ));
    }
    Ok((out, notes))
}

pub fn analyze_plan_beam(inp: &PlanBeamInput) -> Result<PlanBeamResult, AnalysisError> {
    let (ranges, notes) = generated_loads(&inp.walls, &inp.floors, &inp.actions)?;
    let loads: Vec<ElementLoad> = ranges
        .into_iter()
        .map(|(action, value, x1, x2)| ElementLoad {
            action,
            load: LoadSpec::LineRange {
                value,
                value_end: None,
                x1,
                x2,
                direction: LoadDirection::GravityLength,
            },
        })
        .collect();
    let mut element = inp.element.clone();
    element.loads = loads.clone();
    let analysis = analyze_beam(&BeamAnalysisInput {
        element,
        actions: inp.actions.clone(),
        snow: None,
        wind: None,
        seismic: None,
    })?;
    let reactions = inp
        .actions
        .iter()
        .map(|a| {
            analysis
                .actions
                .iter()
                .position(|x| x.name == a.name && x.kind == a.kind)
                .map_or((0.0, 0.0), |k| {
                    let rs = &analysis.action_reactions[k];
                    (
                        rs.first().map_or(0.0, |r| in_kn(r.fz)),
                        rs.last().map_or(0.0, |r| in_kn(r.fz)),
                    )
                })
        })
        .collect();
    Ok(PlanBeamResult {
        loads,
        reactions,
        analysis,
        notes,
    })
}

/// Grinda metalică din plan: aceleași încărcări generate, verificată după EC3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanSteelBeamInput {
    /// Grinda (profil, oțel, deschidere, legături); încărcările ei se înlocuiesc cu cele generate
    pub beam: SteelBeam,
    #[serde(default)]
    pub walls: Vec<BeamWallLoad>,
    #[serde(default)]
    pub floors: Vec<BeamFloorLoad>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanSteelBeamResult {
    pub loads: Vec<SteelLoad>,
    /// Reacțiunile caracteristice pe acțiunile de la intrare [kN] (stânga, dreapta)
    pub reactions: Vec<(f64, f64)>,
    pub analysis: SteelBeamResult,
    pub notes: Vec<String>,
}

pub fn analyze_plan_steel_beam(
    inp: &PlanSteelBeamInput,
) -> Result<PlanSteelBeamResult, AnalysisError> {
    let (ranges, notes) = generated_loads(&inp.walls, &inp.floors, &inp.actions)?;
    let loads: Vec<SteelLoad> = ranges
        .into_iter()
        .map(|(action, q, x1, x2)| SteelLoad {
            action,
            load: SteelLoadKind::Line { q, x1, x2 },
        })
        .collect();
    let mut beam = inp.beam.clone();
    beam.loads = loads.clone();
    let analysis = analyze_steel_beam(&SteelBeamInput {
        beam,
        actions: inp.actions.clone(),
    })
    .map_err(|e| AnalysisError::Source(e.to_string()))?;
    // greutatea proprie e pe prima acțiune permanentă sau pe una nouă, la coadă
    let mut reactions: Vec<(f64, f64)> = analysis.reactions[..inp.actions.len()].to_vec();
    if let (Some(extra), Some(k)) = (
        analysis.reactions.get(inp.actions.len()),
        inp.actions.iter().position(|a| a.kind.is_permanent()),
    ) {
        reactions[k].0 += extra.0;
        reactions[k].1 += extra.1;
    }
    Ok(PlanSteelBeamResult {
        loads,
        reactions,
        analysis,
        notes,
    })
}
