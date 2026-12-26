//! Încărcările care vin pe talpa superioară de la acoperiș, fermă sau peretele de deasupra și
//! încărcarea pe care peretele o dă mai departe la bază.

use wc_actions::Action;

use super::{analyze_wall, WallAnalysis, WallError, WallFrame, WallInput, WallSide, WallSource};
use crate::roof::{analyze_purlin_roof, post_line_loads, PurlinRoofInput};
use crate::truss::analyze_truss;

/// Reacțiunile acoperișului pe perete: acțiunile sursei și q [kN/m] pe fiecare, plus distanța
/// dintre căpriori / ferme și împingerea pe acțiuni.
pub(super) struct SourceLoads {
    pub label: String,
    pub actions: Vec<Action>,
    pub q: Vec<f64>,
    pub h: Vec<f64>,
    pub spacing: f64,
    /// Forța orizontală în planul peretelui de sus, pe acțiuni [kN] (doar la `WallSource::Wall`)
    pub racking: Vec<f64>,
    /// Înălțimea peretelui de sus [m]: brațul suplimentar al forței `racking`
    pub lever: f64,
}

pub(super) fn source_loads(src: &WallSource, wall_length: f64) -> Result<SourceLoads, WallError> {
    match src {
        WallSource::RoofPosts { roof, purlin } => {
            let pl = post_line_loads(roof, *purlin, wall_length).map_err(WallError::Source)?;
            let (actions, p, a) = (pl.actions, pl.p, pl.spacing);
            Ok(SourceLoads {
                label: pl.label,
                actions,
                q: p.iter().map(|v| v / a).collect(),
                h: Vec::new(),
                spacing: a,
                racking: Vec::new(),
                lever: 0.0,
            })
        }
        WallSource::Roof { roof, side } => {
            let r = analyze_purlin_roof(roof).map_err(|e| WallError::Source(e.to_string()))?;
            let right = *side == WallSide::Right && r.wall_plates.len() > 1;
            let plate = r
                .wall_plates
                .get(if right { 1 } else { 0 })
                .ok_or_else(|| WallError::Source("șarpanta nu are cosoroabe calculate".into()))?;
            let actions = if right {
                r.rafter_right
                    .as_ref()
                    .map(|a| a.actions.clone())
                    .unwrap_or_else(|| r.rafter.actions.clone())
            } else {
                r.rafter.actions.clone()
            };
            // la panouri PAECO reacțiunile sunt pe căpriorul unei fețe (fâșie de jumătate de modul)
            let s = roof.geometry.rafter_spacing
                / if roof.panel.as_ref().is_some_and(|p| p.girder.is_none()) {
                    2.0
                } else {
                    1.0
                };
            Ok(SourceLoads {
                label: format!("{} · {}", roof.name, plate.name.to_lowercase()),
                actions,
                q: plate.v_per_action.iter().map(|v| v / s).collect(),
                h: plate.h_per_action.iter().map(|h| h / s).collect(),
                spacing: s,
                racking: Vec::new(),
                lever: 0.0,
            })
        }
        WallSource::Truss { truss, side } => {
            let r = analyze_truss(truss).map_err(|e| WallError::Source(e.to_string()))?;
            // reazemul de la capăt: primul (stânga) sau ultimul (dreapta)
            let k = if *side == WallSide::Right {
                r.layout.supports.len() - 1
            } else {
                0
            };
            let s = truss.spacing;
            Ok(SourceLoads {
                label: format!(
                    "{} · reazemul din {}",
                    truss.name,
                    if k == 0 { "stânga" } else { "dreapta" }
                ),
                actions: r.actions.clone(),
                q: r.action_reactions.iter().map(|x| x[k][1] / s).collect(),
                h: r.action_reactions
                    .iter()
                    .map(|x| x[k][0].abs() / s)
                    .collect(),
                spacing: s,
                racking: Vec::new(),
                lever: 0.0,
            })
        }
        WallSource::Wall { wall } => {
            let (r, q) = base_loads(wall)?;
            Ok(SourceLoads {
                label: format!("peretele de sus „{}”", wall.name),
                actions: r.actions.clone(),
                q,
                h: Vec::new(),
                // modulele etajului cad peste cele de jos: încărcare continuă pe talpă (distanța
                // dintre încărcări se poate da manual dacă montanții nu se suprapun)
                spacing: 0.0,
                racking: r.loads.iter().map(|l| l.h).collect(),
                lever: wall.height,
            })
        }
    }
}

/// Reacțiunile șarpantei pe un metru de streașină, stânga și dreapta: (acțiunea, q [kN/m]).
pub(crate) fn roof_eaves(roof: &PurlinRoofInput) -> Result<[Vec<(Action, f64)>; 2], WallError> {
    let side = |side: WallSide| {
        let sl = source_loads(
            &WallSource::Roof {
                roof: Box::new(roof.clone()),
                side,
            },
            1.0,
        )?;
        Ok(sl.actions.into_iter().zip(sl.q).collect())
    };
    Ok([side(WallSide::Left)?, side(WallSide::Right)?])
}

/// Greutatea proprie a peretelui uniformizată pe lungime [kN/m]: umplutura, montanții tuturor
/// fețelor, tălpile.
pub fn self_weight_line(wall: &WallInput) -> f64 {
    let (per_pos, faces) = match wall.frame {
        WallFrame::Single => (1.0, 1.0),
        WallFrame::Double { studs_per_face, .. } => (2.0 * studs_per_face.max(1) as f64, 2.0),
    };
    let layers = wall.top_plate_layers.clamp(1, 3) as f64;
    wall.dead_load * wall.height
        + wall.members.stud.weight_per_m() * wall.height * per_pos / wall.stud_spacing
        + faces
            * (wall.members.top_plate.weight_per_m() * layers
                + wall.members.bottom_plate.weight_per_m())
}

/// Încărcarea liniară verticală de la baza unui perete, pe acțiuni [kN/m]: tot ce e pe talpa lui
/// superioară plus greutatea proprie (umplutura, montanții tuturor fețelor, tălpile), uniformizată
/// pe lungime (și forțele concentrate, dacă nu coboară punctual, `carried`). Întoarce și analiza
/// peretelui (acțiunile și forța orizontală din planul lui).
pub fn base_loads(wall: &WallInput) -> Result<(WallAnalysis, Vec<f64>), WallError> {
    let r = analyze_wall(wall).map_err(|e| WallError::Source(e.to_string()))?;
    let g_self = self_weight_line(wall);
    let g = r.actions.iter().position(|a| a.kind.is_permanent());
    let q = r
        .loads
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let points: f64 = wall
                .point_loads
                .iter()
                .zip(&r.base.points)
                .filter(|(p, _)| !p.carried)
                .filter_map(|(_, b)| b.values.get(k))
                .sum();
            l.q_top + points / wall.length + if Some(k) == g { g_self } else { 0.0 }
        })
        .collect();
    Ok((r, q))
}
