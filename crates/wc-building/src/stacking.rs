//! Suprapunerea pereților între niveluri: ce perete stă pe ce perete.

use serde::{Deserialize, Serialize};

use super::*;

/// Peretele de sus `upper` stă (pe porțiunea `from`–`to` a lui) peste peretele de jos `lower`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackLink {
    pub upper: String,
    pub lower: String,
    /// Intervalul pe peretele de sus, de la capătul lui `a` [m]
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackAnalysis {
    pub links: Vec<StackLink>,
    /// Pereți de sus (sau porțiuni) fără perete dedesubt: reazemă pe planșeu / grindă
    pub unsupported: Vec<(String, f64)>,
}

/// Nivelul imediat de sub `level` (cota cea mai mare mai mică decât a lui).
pub fn level_below<'a>(levels: &'a [Level], level: &str) -> Option<&'a Level> {
    let l = levels.iter().find(|l| l.id == level)?;
    levels
        .iter()
        .filter(|x| x.elevation < l.elevation - 1e-9)
        .max_by(|a, b| a.elevation.total_cmp(&b.elevation))
}

/// Ce perete de jos se află sub fiecare perete de sus (pe nivelul imediat inferior).
pub fn stacking(input: &PlanInput) -> StackAnalysis {
    let mut links = Vec::new();
    let mut unsupported = Vec::new();
    for up in &input.walls {
        let Some(below) = level_below(&input.levels, &up.level) else {
            continue;
        };
        let mut covered = 0.0;
        for low in input.walls.iter().filter(|w| w.level == below.id) {
            if let Some((from, to)) = overlap(up, low) {
                covered += to - from;
                links.push(StackLink {
                    upper: up.id.clone(),
                    lower: low.id.clone(),
                    from,
                    to,
                });
            }
        }
        let free = up.length() - covered;
        if free > 0.05 {
            unsupported.push((up.id.clone(), free));
        }
    }
    StackAnalysis { links, unsupported }
}
