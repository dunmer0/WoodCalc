//! Drumul încărcărilor prin clădire: grinzile din plan, pereții de pe grinzi și de pe planșee.

use serde::{Deserialize, Serialize};

use super::*;

/// O grindă desenată în plan, pe nivelul `level` (la partea de sus a pereților lui, ca un reazem
/// de planșeu). Pereții de pe nivelul de deasupra pot sta pe ea.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanBeam {
    pub id: String,
    pub level: String,
    pub a: Pt,
    pub b: Pt,
    /// Lățimea secțiunii [mm]
    pub width: f64,
}

impl PlanBeam {
    /// Grinda ca segment pe axă (pentru geometrie)
    pub fn as_wall(&self) -> PlanWall {
        PlanWall {
            id: self.id.clone(),
            level: self.level.clone(),
            a: self.a,
            b: self.b,
            thickness: self.width,
        }
    }
}

/// Un capăt de grindă rezemat pe un perete.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamSupport {
    pub beam: String,
    /// 0 = capătul `a`, 1 = capătul `b`
    pub end: usize,
    pub wall: String,
    /// Poziția pe perete, de la capătul lui `a` [m]
    pub at: f64,
}

/// Pereții pe care reazemă capetele grinzii (pereți ai aceluiași nivel, neparaleli cu ea, a căror
/// axă trece la cel mult jumătate din grosime + 5 cm de capăt).
pub fn beam_supports(beam: &PlanBeam, walls: &[&PlanWall]) -> Vec<BeamSupport> {
    let bw = beam.as_wall();
    let mut out = Vec::new();
    for (end, p) in [beam.a, beam.b].into_iter().enumerate() {
        let best = walls
            .iter()
            .filter(|w| !collinear(w, &bw) && w.length() >= TOL)
            .filter_map(|w| {
                let s = w.station(p).clamp(0.0, w.length());
                let d = w.at(s).dist(p);
                (d <= w.thickness / 2000.0 + 0.05).then_some((d, w, s))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, w, s)) = best {
            out.push(BeamSupport {
                beam: beam.id.clone(),
                end,
                wall: w.id.clone(),
                at: s,
            });
        }
    }
    out
}

/// Un perete de sus pe o grindă: porțiunea de pe perete și cea de pe grindă [m].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallOnBeam {
    pub upper: String,
    pub beam: String,
    pub from: f64,
    pub to: f64,
    /// Abscisele pe grindă, de la capătul ei `a`
    pub x1: f64,
    pub x2: f64,
}

/// Un perete de sus care stă direct pe un planșeu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallOnFloor {
    pub upper: String,
    pub floor: String,
    /// Paralel cu grinzile planșeului
    pub along: bool,
    /// Poziția de la primul reazem al planșeului, pe direcția grinzilor [m]
    pub x: f64,
    pub x1: f64,
    pub x2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BuildingInput {
    pub levels: Vec<Level>,
    pub walls: Vec<PlanWall>,
    #[serde(default)]
    pub floors: Vec<PlanFloor>,
    #[serde(default)]
    pub beams: Vec<PlanBeam>,
}

/// Tot drumul încărcărilor din plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadPaths {
    /// Reazemele planșeelor (pereți sau grinzi; id-ul grinzii apare în `FloorSupport::wall`)
    pub floors: Vec<FloorLayout>,
    /// Pereți de sus pe pereți de jos
    pub stacks: Vec<StackLink>,
    pub on_beams: Vec<WallOnBeam>,
    pub on_floors: Vec<WallOnFloor>,
    pub beam_supports: Vec<BeamSupport>,
    pub warnings: Vec<String>,
}

pub fn load_paths(input: &BuildingInput) -> LoadPaths {
    let mut warnings = Vec::new();
    let beams_as: Vec<PlanWall> = input.beams.iter().map(|b| b.as_wall()).collect();
    // planșeele: pe pereții și grinzile nivelului lor
    let floors: Vec<FloorLayout> = input
        .floors
        .iter()
        .map(|f| {
            let on: Vec<&PlanWall> = input
                .walls
                .iter()
                .chain(beams_as.iter())
                .filter(|w| w.level == f.level)
                .collect();
            floor_layout(f, &on)
        })
        .collect();
    let st = stacking(&PlanInput {
        levels: input.levels.clone(),
        walls: input.walls.clone(),
    });
    let mut on_beams = Vec::new();
    let mut on_floors = Vec::new();
    for up in &input.walls {
        let Some(below) = level_below(&input.levels, &up.level) else {
            continue;
        };
        let mut covered: f64 = st
            .links
            .iter()
            .filter(|l| l.upper == up.id)
            .map(|l| l.to - l.from)
            .sum();
        for bm in beams_as.iter().filter(|b| b.level == below.id) {
            if let Some((from, to)) = overlap(up, bm) {
                covered += to - from;
                let (s1, s2) = (bm.station(up.at(from)), bm.station(up.at(to)));
                on_beams.push(WallOnBeam {
                    upper: up.id.clone(),
                    beam: bm.id.clone(),
                    from,
                    to,
                    x1: s1.min(s2),
                    x2: s1.max(s2),
                });
            }
        }
        if covered > 0.5 * up.length() {
            continue;
        }
        // pe planșeu: planșeul nivelului de jos care conține mijlocul peretelui
        let mid = up.at(up.length() / 2.0);
        let hit = input.floors.iter().zip(&floors).find(|(f, _)| {
            f.level == below.id
                && mid.x >= f.a.x.min(f.b.x) - TOL
                && mid.x <= f.a.x.max(f.b.x) + TOL
                && mid.y >= f.a.y.min(f.b.y) - TOL
                && mid.y <= f.a.y.max(f.b.y) + TOL
        });
        let Some((f, lay)) = hit else { continue };
        let Some(first) = lay.supports.first() else {
            continue;
        };
        let ((u0, _), _) = floor_frame(f);
        let u = |p: Pt| (if f.span_x { p.x } else { p.y }) - u0 - first.at;
        let along = direction(up)
            == if f.span_x {
                WallDirection::X
            } else {
                WallDirection::Y
            };
        let (ua, ub) = (u(up.a), u(up.b));
        on_floors.push(WallOnFloor {
            upper: up.id.clone(),
            floor: f.id.clone(),
            along,
            x: u(mid),
            x1: ua.min(ub),
            x2: ua.max(ub),
        });
    }
    let mut beam_sup = Vec::new();
    for bm in &input.beams {
        let on: Vec<&PlanWall> = input.walls.iter().filter(|w| w.level == bm.level).collect();
        let s = beam_supports(bm, &on);
        if s.len() < 2 {
            warnings.push(format!(
                "Grinda {} nu reazemă pe pereți la ambele capete.",
                bm.id
            ));
        }
        beam_sup.extend(s);
    }
    LoadPaths {
        floors,
        stacks: st.links,
        on_beams,
        on_floors,
        beam_supports: beam_sup,
        warnings,
    }
}
