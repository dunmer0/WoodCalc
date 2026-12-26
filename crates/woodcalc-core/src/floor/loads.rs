//! Încărcările planșeului: pe suprafață, liniare (și din popii șarpantei care stau pe el) și
//! din pereții de la etaj.

use wc_actions::Action;
use wc_statics::LoadDirection;

use crate::beam_analysis::{AnalysisError, ElementLoad, LoadSpec};

use super::*;

/// Încărcarea de la baza unui perete care stă pe planșeu.
pub(super) struct WallLoad {
    pub name: String,
    /// Peretele e paralel cu grinzile (stă pe o singură grindă).
    pub along: bool,
    /// Poziția peretelui care trece peste grinzi [m].
    pub x: f64,
    /// Capetele peretelui paralel cu grinzile [m].
    pub x1: f64,
    pub x2: f64,
    /// (acțiune, q [kN/m])
    pub per: Vec<(usize, f64)>,
}

/// Tot ce încarcă planșeul, pe acțiunile lui.
pub(super) struct FloorLoads {
    /// Acțiunile planșeului, plus cele aduse de popi și de pereți.
    pub actions: Vec<Action>,
    /// Încărcările liniare perpendiculare pe grinzi [kN/m].
    pub lines: Vec<FloorLineLoad>,
    /// Încărcările pe suprafață.
    pub area: Vec<ElementLoad>,
    pub walls: Vec<WallLoad>,
    /// Acțiunea permanentă pe care se pune greutatea proprie.
    pub g_action: Option<usize>,
}

impl FloorLoads {
    /// Forța pe o grindă dintr-o încărcare liniară: q·interax·partea grupului.
    pub fn point_loads(&self, w: f64) -> Vec<ElementLoad> {
        self.lines
            .iter()
            .map(|l| ElementLoad {
                action: l.action,
                load: LoadSpec::Point {
                    value: l.value * w,
                    x: l.x,
                    direction: LoadDirection::GravityLength,
                },
            })
            .collect()
    }

    /// Pereții care trec peste grinzi: forță concentrată pe fiecare grindă (q × interax),
    /// înmulțită cu `share`.
    pub fn cross_loads(&self, s: f64, share: f64) -> Vec<ElementLoad> {
        self.walls
            .iter()
            .filter(|w| !w.along)
            .flat_map(|WallLoad { x, per, .. }| {
                per.iter().map(move |(k, q)| ElementLoad {
                    action: *k,
                    load: LoadSpec::Point {
                        value: q * s * share,
                        x: *x,
                        direction: LoadDirection::GravityLength,
                    },
                })
            })
            .collect()
    }
}

/// Strânge încărcările planșeului; notele explică de unde vin cele aduse de popi și de pereți.
pub(super) fn floor_loads(
    inp: &FloorInput,
    notes: &mut Vec<String>,
) -> Result<FloorLoads, AnalysisError> {
    // acțiunile planșeului + cele din șarpanta ai cărei popi stau pe el
    let mut actions = inp.actions.clone();
    let mut lines: Vec<FloorLineLoad> = inp.line_loads.clone();
    if let Some(fp) = &inp.posts {
        post_line(inp, fp, &mut actions, &mut lines, notes)?;
    }
    let g_action = actions.iter().position(|a| a.kind.is_permanent());
    let area_loads: Vec<ElementLoad> = inp
        .loads
        .iter()
        .map(|l| ElementLoad {
            action: l.action,
            load: LoadSpec::Area {
                value: l.value,
                direction: LoadDirection::GravityLength,
            },
        })
        .collect();
    let walls = wall_loads(inp, &mut actions)?;
    wall_notes(&walls, notes);
    Ok(FloorLoads {
        actions,
        lines,
        area: area_loads,
        walls,
        g_action,
    })
}

/// Popii unei șarpante care stau pe planșeu: forța lor, ca încărcare liniară pe talpă.
fn post_line(
    inp: &FloorInput,
    fp: &FloorPosts,
    actions: &mut Vec<Action>,
    lines: &mut Vec<FloorLineLoad>,
    notes: &mut Vec<String>,
) -> Result<(), AnalysisError> {
    let total: f64 = inp.spans.iter().sum();
    if fp.x <= 0.0 || fp.x >= total {
        return Err(AnalysisError::Invalid(format!(
            "popii trebuie să stea în deschidere (0 < x < {total:.2} m)"
        )));
    }
    let pl =
        crate::roof::post_line_loads(&fp.roof, fp.purlin, 1.0).map_err(AnalysisError::Invalid)?;
    for (k, a) in pl.actions.iter().enumerate() {
        let v = pl.p.get(k).copied().unwrap_or(0.0) / pl.spacing;
        if v.abs() < 1e-12 {
            continue;
        }
        let idx = match actions
            .iter()
            .position(|x| x.name == a.name && x.kind == a.kind)
        {
            Some(i) => i,
            None => {
                actions.push(a.clone());
                actions.len() - 1
            }
        };
        lines.push(FloorLineLoad {
            action: idx,
            x: fp.x,
            value: v,
        });
    }
    notes.push(format!(
        "{}: forța popului cel mai încărcat / lățimea lui aferentă {:.2} m, pe talpă la x = {:.2} m.",
        pl.label, pl.spacing, fp.x
    ));
    Ok(())
}

/// Pereții de sus: încărcarea de la baza lor, pe acțiunile planșeului (cele lipsă se adaugă).
fn wall_loads(inp: &FloorInput, actions: &mut Vec<Action>) -> Result<Vec<WallLoad>, AnalysisError> {
    let mut wall_loads = Vec::new();
    let total: f64 = inp.spans.iter().sum();
    for fw in &inp.walls {
        let (r, q) = crate::wall::base_loads(&fw.wall)
            .map_err(|e| AnalysisError::Source(format!("peretele „{}”: {e}", fw.wall.name)))?;
        let mut per = Vec::new();
        for (a, qa) in r.actions.iter().zip(q) {
            if qa.abs() < 1e-9 {
                continue;
            }
            let k = match actions
                .iter()
                .position(|x| x.name == a.name && x.kind == a.kind)
            {
                Some(k) => k,
                None => {
                    actions.push(a.clone());
                    actions.len() - 1
                }
            };
            per.push((k, qa));
        }
        let clamp = |x: f64| x.clamp(0.0, total);
        let (x1, x2) = (clamp(fw.x1.min(fw.x2)), clamp(fw.x1.max(fw.x2)));
        wall_loads.push(WallLoad {
            name: fw.wall.name.clone(),
            along: fw.along,
            x: clamp(fw.x),
            x1,
            x2,
            per,
        });
    }
    Ok(wall_loads)
}

fn wall_notes(wall_loads: &[WallLoad], notes: &mut Vec<String>) {
    for WallLoad {
        name,
        along,
        x,
        x1,
        x2,
        ..
    } in wall_loads
    {
        notes.push(if *along {
            format!(
                "Peretele „{name}” e paralel cu grinzile și stă pe o singură grindă (între {x1:.2} \
                 și {x2:.2} m): grinda de sub el e verificată separat. Reacțiunea ei e concentrată \
                 la capete și nu intră în reacțiunile pe metru."
            )
        } else {
            format!(
                "Peretele „{name}” trece peste grinzi la x = {x:.2} m: forță concentrată pe fiecare \
                 grindă (încărcarea de la baza peretelui × interax), acoperitor dacă peretele e mai \
                 scurt decât planșeul."
            )
        });
    }
}
