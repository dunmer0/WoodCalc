//! Modelul clădirii în plan.
//!
//! Pereții sunt segmente pe axa lor, desenate pe un nivel. Din geometrie se obțin lungimea
//! fiecărui perete (de la capăt la capăt, pe axă), direcția lui pentru seismul global (X / Y) și
//! nodurile dintre pereți (colț, T, cruce). Funcțiile sunt pur geometrice: calculul pereților
//! rămâne în `woodcalc-core`, cu datele generate din plan.

use serde::{Deserialize, Serialize};

/// Toleranța geometrică [m]: capete la mai puțin de atât se consideră în același punct.
pub const TOL: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn dist(self, o: Pt) -> f64 {
        (self.x - o.x).hypot(self.y - o.y)
    }
}

/// Un nivel al clădirii.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub id: String,
    pub name: String,
    /// Cota la fața superioară a planșeului de sub nivel (talpa inferioară a pereților) [m]
    pub elevation: f64,
    /// Înălțimea pereților de pe nivel (între tălpi) [m]
    pub height: f64,
}

/// Un perete desenat în plan, pe axa lui.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanWall {
    pub id: String,
    pub level: String,
    pub a: Pt,
    pub b: Pt,
    /// Grosimea peretelui [mm]
    pub thickness: f64,
}

impl PlanWall {
    pub fn length(&self) -> f64 {
        self.a.dist(self.b)
    }
    /// Unghiul axei față de X, în [0°, 180°)
    pub fn angle_deg(&self) -> f64 {
        let a = (self.b.y - self.a.y)
            .atan2(self.b.x - self.a.x)
            .to_degrees();
        let a = a.rem_euclid(180.0);
        if a >= 180.0 - 1e-9 {
            0.0
        } else {
            a
        }
    }
    /// Abscisa proiecției punctului pe axă, de la capătul `a` [m]
    pub fn station(&self, p: Pt) -> f64 {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let l = self.length();
        if l == 0.0 {
            return 0.0;
        }
        ((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / l
    }
    /// Distanța punctului față de axă (dreapta suport) [m]
    pub fn offset(&self, p: Pt) -> f64 {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let l = self.length();
        if l == 0.0 {
            return p.dist(self.a);
        }
        ((p.x - self.a.x) * dy - (p.y - self.a.y) * dx).abs() / l
    }
    /// Punctul de pe axă la abscisa `s` de la capătul `a`
    pub fn at(&self, s: f64) -> Pt {
        let l = self.length();
        let t = if l == 0.0 { 0.0 } else { s / l };
        Pt::new(
            self.a.x + t * (self.b.x - self.a.x),
            self.a.y + t * (self.b.y - self.a.y),
        )
    }
}

/// Direcția peretelui pentru seismul global.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallDirection {
    X,
    Y,
    /// Perete oblic (mai mult de `ORTHO_TOL_DEG` față de X și Y): nu se atribuie automat
    Oblique,
}

/// Abaterea maximă față de X / Y pentru care peretele se consideră pe acea direcție [°]
pub const ORTHO_TOL_DEG: f64 = 10.0;

pub fn direction(w: &PlanWall) -> WallDirection {
    let a = w.angle_deg();
    if a <= ORTHO_TOL_DEG || a >= 180.0 - ORTHO_TOL_DEG {
        WallDirection::X
    } else if (a - 90.0).abs() <= ORTHO_TOL_DEG {
        WallDirection::Y
    } else {
        WallDirection::Oblique
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointKind {
    /// Doi pereți care se întâlnesc la capete
    Corner,
    /// Capătul unui perete pe lungimea altuia
    Tee,
    /// Doi pereți care se intersectează pe lungime
    Cross,
    /// Capăt liber (niciun alt perete)
    Free,
    /// Doi pereți în prelungire, capăt la capăt
    Inline,
    /// Trei sau mai mulți pereți în același punct
    Multi,
}

/// Un nod între pereții aceluiași nivel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub kind: JointKind,
    pub at: Pt,
    /// Pereții din nod (id-uri)
    pub walls: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallGeometry {
    pub id: String,
    pub length: f64,
    pub angle_deg: f64,
    pub direction: WallDirection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PlanInput {
    pub levels: Vec<Level>,
    pub walls: Vec<PlanWall>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelPlan {
    pub level: String,
    pub joints: Vec<Joint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanAnalysis {
    pub walls: Vec<WallGeometry>,
    pub levels: Vec<LevelPlan>,
    /// Probleme de geometrie (pereți de lungime zero, nivel inexistent …)
    pub warnings: Vec<String>,
}

fn collinear(a: &PlanWall, b: &PlanWall) -> bool {
    let d = (a.angle_deg() - b.angle_deg()).abs();
    d.min(180.0 - d) < 1.0
}

/// Intersecția axelor a doi pereți, cu abscisele pe fiecare; `None` dacă sunt paralele.
fn intersect(p: &PlanWall, q: &PlanWall) -> Option<(Pt, f64, f64)> {
    let (rx, ry) = (p.b.x - p.a.x, p.b.y - p.a.y);
    let (sx, sy) = (q.b.x - q.a.x, q.b.y - q.a.y);
    let den = rx * sy - ry * sx;
    if den.abs() < 1e-12 {
        return None;
    }
    let (qx, qy) = (q.a.x - p.a.x, q.a.y - p.a.y);
    let t = (qx * sy - qy * sx) / den;
    let u = (qx * ry - qy * rx) / den;
    let at = Pt::new(p.a.x + t * rx, p.a.y + t * ry);
    Some((at, t * p.length(), u * q.length()))
}

/// Nodurile dintre pereții unui nivel.
pub fn joints(walls: &[&PlanWall]) -> Vec<Joint> {
    // punctele de interes: capetele + intersecțiile pe lungime
    let mut out: Vec<Joint> = Vec::new();
    let mut push = |at: Pt, ids: Vec<String>, kind: Option<JointKind>| {
        if let Some(j) = out.iter_mut().find(|j| j.at.dist(at) < TOL) {
            for id in ids {
                if !j.walls.contains(&id) {
                    j.walls.push(id);
                }
            }
            if kind == Some(JointKind::Cross) {
                j.kind = JointKind::Cross;
            }
        } else {
            out.push(Joint {
                kind: kind.unwrap_or(JointKind::Free),
                at,
                walls: ids,
            });
        }
    };
    for w in walls {
        for end in [w.a, w.b] {
            push(end, vec![w.id.clone()], None);
        }
    }
    for (i, p) in walls.iter().enumerate() {
        for q in &walls[i + 1..] {
            if collinear(p, q) {
                continue;
            }
            let Some((at, sp, sq)) = intersect(p, q) else {
                continue;
            };
            let inside = |s: f64, l: f64| s > TOL && s < l - TOL;
            let on = |s: f64, l: f64| s > -TOL && s < l + TOL;
            if inside(sp, p.length()) && inside(sq, q.length()) {
                push(at, vec![p.id.clone(), q.id.clone()], Some(JointKind::Cross));
            } else if on(sp, p.length()) && on(sq, q.length()) {
                push(at, vec![p.id.clone(), q.id.clone()], None);
            }
        }
    }
    // capete de pereți care cad pe lungimea unui perete paralel nu formează nod; restul se clasifică
    let lookup = |id: &str| walls.iter().find(|w| w.id == id).copied();
    for j in &mut out {
        if j.kind == JointKind::Cross {
            continue;
        }
        let ends = j
            .walls
            .iter()
            .filter(|id| lookup(id).is_some_and(|w| w.a.dist(j.at) < TOL || w.b.dist(j.at) < TOL))
            .count();
        let n = j.walls.len();
        j.kind = match n {
            0 | 1 => JointKind::Free,
            2 if ends == 2 => {
                let (a, b) = (lookup(&j.walls[0]).unwrap(), lookup(&j.walls[1]).unwrap());
                if collinear(a, b) {
                    JointKind::Inline
                } else {
                    JointKind::Corner
                }
            }
            2 => JointKind::Tee,
            _ => JointKind::Multi,
        };
    }
    out
}

pub fn analyze(input: &PlanInput) -> PlanAnalysis {
    let mut warnings = Vec::new();
    let walls = input
        .walls
        .iter()
        .map(|w| {
            if w.length() < TOL {
                warnings.push(format!("Peretele {} are lungimea zero.", w.id));
            }
            if !input.levels.iter().any(|l| l.id == w.level) {
                warnings.push(format!("Peretele {} e pe un nivel care nu există.", w.id));
            }
            WallGeometry {
                id: w.id.clone(),
                length: w.length(),
                angle_deg: w.angle_deg(),
                direction: direction(w),
            }
        })
        .collect();
    let levels = input
        .levels
        .iter()
        .map(|l| {
            let on: Vec<&PlanWall> = input
                .walls
                .iter()
                .filter(|w| w.level == l.id && w.length() >= TOL)
                .collect();
            LevelPlan {
                level: l.id.clone(),
                joints: joints(&on),
            }
        })
        .collect();
    PlanAnalysis {
        walls,
        levels,
        warnings,
    }
}

/// Porțiunea peretelui `upper` care stă deasupra peretelui `lower` (aceeași axă în plan, în
/// limita a jumătate din grosimea lui `lower`), ca interval de abscise pe `upper` [m].
pub fn overlap(upper: &PlanWall, lower: &PlanWall) -> Option<(f64, f64)> {
    if !collinear(upper, lower) {
        return None;
    }
    let tol = (lower.thickness / 2000.0).max(TOL);
    if lower.offset(upper.a) > tol || lower.offset(upper.b) > tol {
        return None;
    }
    let (s1, s2) = (upper.station(lower.a), upper.station(lower.b));
    let (lo, hi) = (s1.min(s2).max(0.0), s1.max(s2).min(upper.length()));
    (hi - lo > TOL).then_some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(id: &str, a: (f64, f64), b: (f64, f64)) -> PlanWall {
        PlanWall {
            id: id.into(),
            level: "P".into(),
            a: Pt::new(a.0, a.1),
            b: Pt::new(b.0, b.1),
            thickness: 400.0,
        }
    }

    fn kind_at(js: &[Joint], x: f64, y: f64) -> JointKind {
        js.iter()
            .find(|j| j.at.dist(Pt::new(x, y)) < TOL)
            .map(|j| j.kind)
            .unwrap()
    }

    #[test]
    fn length_angle_direction() {
        let a = w("a", (0.0, 0.0), (3.0, 4.0));
        assert!((a.length() - 5.0).abs() < 1e-12);
        assert_eq!(direction(&w("x", (5.0, 1.0), (0.0, 1.0))), WallDirection::X);
        assert_eq!(direction(&w("y", (0.0, 0.0), (0.1, 4.0))), WallDirection::Y);
        assert_eq!(direction(&a), WallDirection::Oblique);
        assert!((w("x", (5.0, 0.0), (0.0, 0.0)).angle_deg()).abs() < 1e-9);
    }

    #[test]
    fn rectangle_with_partition() {
        // dreptunghi 10×6 cu un perete interior din peretele de jos până în cel de sus
        let ws = [
            w("s", (0.0, 0.0), (10.0, 0.0)),
            w("e", (10.0, 0.0), (10.0, 6.0)),
            w("n", (10.0, 6.0), (0.0, 6.0)),
            w("v", (0.0, 6.0), (0.0, 0.0)),
            w("i", (4.0, 0.0), (4.0, 6.0)),
            w("c", (2.0, 3.0), (6.0, 3.0)),
        ];
        let refs: Vec<&PlanWall> = ws.iter().collect();
        let js = joints(&refs);
        assert_eq!(kind_at(&js, 0.0, 0.0), JointKind::Corner);
        assert_eq!(kind_at(&js, 10.0, 6.0), JointKind::Corner);
        assert_eq!(kind_at(&js, 4.0, 0.0), JointKind::Tee);
        assert_eq!(kind_at(&js, 4.0, 6.0), JointKind::Tee);
        assert_eq!(kind_at(&js, 4.0, 3.0), JointKind::Cross);
        assert_eq!(kind_at(&js, 2.0, 3.0), JointKind::Free);
    }

    #[test]
    fn inline_walls() {
        let ws = [
            w("a", (0.0, 0.0), (4.0, 0.0)),
            w("b", (4.0, 0.0), (9.0, 0.0)),
        ];
        let refs: Vec<&PlanWall> = ws.iter().collect();
        assert_eq!(kind_at(&joints(&refs), 4.0, 0.0), JointKind::Inline);
    }

    #[test]
    fn overlap_upper_on_lower() {
        let low = w("l", (0.0, 0.0), (10.0, 0.0));
        let up = w("u", (6.0, 0.1), (12.0, 0.1));
        let (a, b) = overlap(&up, &low).unwrap();
        assert!(a.abs() < 1e-9 && (b - 4.0).abs() < 1e-9);
        assert!(overlap(&w("u", (0.0, 1.0), (5.0, 1.0)), &low).is_none());
        assert!(overlap(&w("u", (0.0, 0.0), (0.0, 5.0)), &low).is_none());
    }

    #[test]
    fn analyze_warnings() {
        let input = PlanInput {
            levels: vec![Level {
                id: "P".into(),
                name: "Parter".into(),
                elevation: 0.0,
                height: 2.5,
            }],
            walls: vec![
                w("a", (0.0, 0.0), (0.0, 0.0)),
                PlanWall {
                    level: "X".into(),
                    ..w("b", (0.0, 0.0), (1.0, 0.0))
                },
            ],
        };
        let r = analyze(&input);
        assert_eq!(r.warnings.len(), 2);
        assert_eq!(r.levels[0].joints.len(), 0);
        let js = serde_json::to_string(&r).unwrap();
        assert!(js.contains("\"direction\":\"X\""));
    }
}
