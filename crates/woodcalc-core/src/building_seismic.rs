//! Seism global simplificat (metoda forțelor laterale echivalente, P100-1/2013 4.5.3.2):
//! greutatea clădirii se adună din elementele proiectului, Fb = c·W, iar Fb se împarte pe
//! pereții de pe fiecare direcție proporțional cu o pondere (lungimea plină a peretelui sau o
//! rigiditate dată). Planșeul (cu OSB) se consideră șaibă rigidă, fără torsiune de ansamblu.
//!
//! W = Σ (Gk + Σ ψ2,i·Qk,i) pe fiecare element: fiecare sursă dă forța verticală totală pe
//! acțiuni (ex. reacțiunile pe un modul înmulțite cu numărul de module).

use serde::{Deserialize, Serialize};
use wc_actions::Action;
use wc_loads::seismic::SeismicSite;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    X,
    Y,
}

/// O sursă de masă: forța verticală pe acțiuni [kN] pe o bucată, înmulțită cu `count`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MassSource {
    pub name: String,
    pub actions: Vec<Action>,
    pub vertical: Vec<f64>,
    pub count: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeismicWall {
    pub name: String,
    pub direction: Direction,
    /// Ponderea la împărțire (ex. lungimea plină [m] sau rigiditatea)
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingSeismicInput {
    pub site: SeismicSite,
    pub masses: Vec<MassSource>,
    pub walls: Vec<SeismicWall>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MassResult {
    pub name: String,
    /// G + Σψ2·Q pe o bucată [kN]
    pub weight_one: f64,
    pub count: f64,
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallShare {
    pub name: String,
    pub direction: Direction,
    pub share: f64,
    /// Forța seismică de calcul la partea de sus a peretelui [kN] (± pe direcție)
    pub force: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildingSeismic {
    pub masses: Vec<MassResult>,
    pub weight: f64,
    /// Masa [t]
    pub mass: f64,
    pub coefficient: f64,
    pub base_shear: f64,
    pub walls: Vec<WallShare>,
    pub notes: Vec<String>,
}

pub fn analyze_building_seismic(inp: &BuildingSeismicInput) -> BuildingSeismic {
    let masses: Vec<MassResult> = inp
        .masses
        .iter()
        .map(|m| {
            let w: f64 = m
                .actions
                .iter()
                .zip(&m.vertical)
                .map(|(a, v)| {
                    let psi = if a.kind.is_permanent() {
                        1.0
                    } else if a.kind.is_seismic() {
                        0.0
                    } else {
                        a.kind.psi().psi2
                    };
                    // ridicarea din vânt nu scade masa (ψ2 = 0 oricum)
                    psi * v
                })
                .sum::<f64>()
                .max(0.0);
            MassResult {
                name: m.name.clone(),
                weight_one: w,
                count: m.count,
                weight: w * m.count,
            }
        })
        .collect();
    let weight: f64 = masses.iter().map(|m| m.weight).sum();
    let c = inp.site.coefficient();
    let fb = c * weight;
    let mut notes = Vec::new();
    let mut walls = Vec::new();
    for dir in [Direction::X, Direction::Y] {
        let total: f64 = inp
            .walls
            .iter()
            .filter(|w| w.direction == dir)
            .map(|w| w.weight.max(0.0))
            .sum();
        if total <= 0.0 {
            notes.push(format!(
                "Pe direcția {dir:?} nu e niciun perete care să preia forța seismică."
            ));
            continue;
        }
        for w in inp.walls.iter().filter(|w| w.direction == dir) {
            let share = w.weight.max(0.0) / total;
            walls.push(WallShare {
                name: w.name.clone(),
                direction: dir,
                share,
                force: fb * share,
            });
        }
    }
    BuildingSeismic {
        masses,
        weight,
        mass: weight / 9.81,
        coefficient: c,
        base_shear: fb,
        walls,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_actions::ActionKind;

    #[test]
    fn base_shear_and_shares() {
        let site = SeismicSite {
            a_g: 0.2,
            importance: wc_loads::snow::ImportanceClass::III,
            q: 1.5,
            ductility: Default::default(),
            beta0: 2.5,
            lambda: 1.0,
            coefficient: None,
        };
        let inp = BuildingSeismicInput {
            site,
            masses: vec![MassSource {
                name: "acoperiș".into(),
                actions: vec![
                    Action::new("G", ActionKind::Permanent),
                    Action::new("S", ActionKind::Snow),
                    Action::new("W", ActionKind::Wind),
                ],
                vertical: vec![10.0, 5.0, -3.0],
                count: 10.0,
            }],
            walls: vec![
                SeismicWall {
                    name: "A".into(),
                    direction: Direction::X,
                    weight: 3.0,
                },
                SeismicWall {
                    name: "B".into(),
                    direction: Direction::X,
                    weight: 1.0,
                },
                SeismicWall {
                    name: "C".into(),
                    direction: Direction::Y,
                    weight: 2.0,
                },
            ],
        };
        let r = analyze_building_seismic(&inp);
        // W = 10·(10 + 0,4·5) = 120 kN
        assert!((r.weight - 120.0).abs() < 1e-9);
        let c = r.coefficient;
        assert!((r.base_shear - 120.0 * c).abs() < 1e-9);
        let a = r.walls.iter().find(|w| w.name == "A").unwrap();
        assert!((a.force - 0.75 * r.base_shear).abs() < 1e-9);
        let cc = r.walls.iter().find(|w| w.name == "C").unwrap();
        assert!((cc.force - r.base_shear).abs() < 1e-9);
    }
}
