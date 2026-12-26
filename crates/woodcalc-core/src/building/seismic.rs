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
    /// Înălțimea clădirii de la fundație [m], pentru T₁ = C_t·H^(3/4)
    #[serde(default)]
    pub height: Option<f64>,
    /// Rigiditatea laterală totală a pereților pe X și pe Y [kN/mm], pentru T₁ = 2π·√(m/K)
    #[serde(default)]
    pub stiffness_x: Option<f64>,
    #[serde(default)]
    pub stiffness_y: Option<f64>,
    /// Perioada de colț T_C a spectrului [s] (P100-1: 0,7 / 1,0 / 1,6); lipsă = 0,7
    #[serde(default)]
    pub t_c: Option<f64>,
}

/// Perioada fundamentală estimată.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeriodResult {
    /// T₁ = C_t·H^(3/4), C_t = 0,05 [s]
    pub empirical: Option<f64>,
    /// T₁ = 2π·√(m/K) pe X și pe Y, cu toată masa pe un singur nivel [s]
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub t_c: f64,
    /// T₁ ≤ T_C: forța din platoul spectrului (cum se calculează) e corectă
    pub plateau_ok: bool,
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
    #[serde(default)]
    pub period: Option<PeriodResult>,
    pub notes: Vec<String>,
}

/// Perioada fundamentală: formula empirică (P100-1/2013 și EN 1998-1 4.3.3.2.2, C_t = 0,05
/// pentru alte structuri) și oscilatorul cu un grad de libertate m, K pe fiecare direcție.
pub fn fundamental_period(
    mass_t: f64,
    height: Option<f64>,
    kx: Option<f64>,
    ky: Option<f64>,
    t_c: Option<f64>,
) -> Option<PeriodResult> {
    if height.is_none() && kx.is_none() && ky.is_none() {
        return None;
    }
    let empirical = height.filter(|h| *h > 0.0).map(|h| 0.05 * h.powf(0.75));
    // m [t] = 1000 kg, K [kN/mm] = 1e6 N/m
    let sdof = |k: Option<f64>| {
        k.filter(|k| *k > 0.0)
            .map(|k| 2.0 * std::f64::consts::PI * (mass_t * 1000.0 / (k * 1e6)).sqrt())
    };
    let (x, y) = (sdof(kx), sdof(ky));
    let t_c = t_c.unwrap_or(0.7);
    let t_max = [empirical, x, y].into_iter().flatten().fold(0.0, f64::max);
    Some(PeriodResult {
        empirical,
        x,
        y,
        t_c,
        plateau_ok: t_max <= t_c,
    })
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
    let period = fundamental_period(
        weight / wc_common::GRAVITY,
        inp.height,
        inp.stiffness_x,
        inp.stiffness_y,
        inp.t_c,
    );
    if let Some(p) = &period {
        if !p.plateau_ok {
            notes.push(format!(
                "T₁ trece de T_C = {:.2} s: forța din platou e acoperitoare (spectrul scade după T_C).",
                p.t_c
            ));
        }
    }
    BuildingSeismic {
        masses,
        weight,
        mass: weight / wc_common::GRAVITY,
        coefficient: c,
        base_shear: fb,
        walls,
        period,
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
            height: None,
            stiffness_x: None,
            stiffness_y: None,
            t_c: None,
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

    #[test]
    fn period_estimates() {
        // H = 7 m: 0,05·7^0,75 = 0,215 s; m = 50 t, K = 20 kN/mm: 2π·√(50 000 / 2e7) = 0,314 s
        let p = fundamental_period(50.0, Some(7.0), Some(20.0), None, None).unwrap();
        assert!((p.empirical.unwrap() - 0.05 * 7f64.powf(0.75)).abs() < 1e-12);
        assert!((p.x.unwrap() - 0.3142).abs() < 1e-3);
        assert!(p.y.is_none() && p.plateau_ok);
        assert!(fundamental_period(50.0, None, None, None, None).is_none());
        let soft = fundamental_period(50.0, None, Some(1.0), None, Some(0.7)).unwrap();
        assert!(!soft.plateau_ok);
    }
}
