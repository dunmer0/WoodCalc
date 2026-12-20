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

// ---------------------------------------------------------------------------------------------
// Planșee în plan

/// Un planșeu desenat în plan: un dreptunghi (pe direcția grinzilor), rezemat pe pereții
/// nivelului `level` (planșeul de peste nivelul acela).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanFloor {
    pub id: String,
    pub level: String,
    /// Două colțuri opuse ale dreptunghiului (axe X / Y)
    pub a: Pt,
    pub b: Pt,
    /// Grinzile pe direcția X (altfel pe Y)
    pub span_x: bool,
}

/// Un perete pe care reazemă planșeul.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorSupport {
    pub wall: String,
    /// Indicele reazemului, de la 0 (primul capăt) la `spans.len()` (ultimul capăt)
    pub index: usize,
    /// Poziția axei peretelui pe direcția grinzilor, de la marginea planșeului [m]
    pub at: f64,
    /// Lungimea pe care planșeul stă pe perete [m]
    pub width: f64,
    /// Porțiunea de reazem, ca abscise pe peretele de reazem, de la capătul lui `a` [m]
    #[serde(default)]
    pub from: f64,
    #[serde(default)]
    pub to: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorLayout {
    pub id: String,
    /// Deschiderile grinzilor, între axele pereților de reazem [m]
    pub spans: Vec<f64>,
    pub supports: Vec<FloorSupport>,
    /// Lățimea planșeului, perpendicular pe grinzi [m]
    pub width: f64,
    /// Aria în plan [m²]
    pub area: f64,
    pub warnings: Vec<String>,
}

fn floor_frame(f: &PlanFloor) -> ((f64, f64), (f64, f64)) {
    // (u0, u1) pe direcția grinzilor, (v0, v1) perpendicular
    let (x0, x1) = (f.a.x.min(f.b.x), f.a.x.max(f.b.x));
    let (y0, y1) = (f.a.y.min(f.b.y), f.a.y.max(f.b.y));
    if f.span_x {
        ((x0, x1), (y0, y1))
    } else {
        ((y0, y1), (x0, x1))
    }
}

/// Reazemele planșeului: pereții nivelului perpendiculari pe grinzi care traversează dreptunghiul
/// (pe cel puțin jumătate din lățime sau 0,5 m). Pereții cu axa la aceeași poziție (± 5 cm) sunt
/// același reazem.
pub fn floor_layout(f: &PlanFloor, walls: &[&PlanWall]) -> FloorLayout {
    let ((u0, u1), (v0, v1)) = floor_frame(f);
    let width = v1 - v0;
    let length = u1 - u0;
    let mut warnings = Vec::new();
    let uv = |p: Pt| if f.span_x { (p.x, p.y) } else { (p.y, p.x) };
    struct Cand {
        id: String,
        u: f64,
        width: f64,
        from: f64,
        to: f64,
    }
    let mut cands: Vec<Cand> = Vec::new();
    for w in walls {
        let want = if f.span_x {
            WallDirection::Y
        } else {
            WallDirection::X
        };
        if direction(w) != want || w.length() < TOL {
            continue;
        }
        let (ua, va) = uv(w.a);
        let (ub, vb) = uv(w.b);
        let u = (ua + ub) / 2.0;
        let tol = (w.thickness / 2000.0).max(0.05);
        if u < u0 - tol || u > u1 + tol {
            continue;
        }
        let (o0, o1) = (va.min(vb).max(v0), vb.max(va).min(v1));
        let ov = o1 - o0;
        if ov < (0.5 * width).min(0.5) {
            continue;
        }
        let xy = |v: f64| {
            if f.span_x {
                Pt::new(u, v)
            } else {
                Pt::new(v, u)
            }
        };
        let (s0, s1) = (w.station(xy(o0)), w.station(xy(o1)));
        cands.push(Cand {
            id: w.id.clone(),
            u,
            width: ov,
            from: s0.min(s1),
            to: s0.max(s1),
        });
    }
    cands.sort_by(|a, b| a.u.total_cmp(&b.u));
    // reazeme: grupuri de pereți la aceeași poziție
    // (id, lățimea de reazem, de la, până la)
    type Item = (String, f64, f64, f64);
    let mut lines: Vec<(f64, Vec<Item>)> = Vec::new();
    for c in cands {
        let item = (c.id, c.width, c.from, c.to);
        match lines.last_mut() {
            Some((u, ws)) if (c.u - *u).abs() < 0.05 => ws.push(item),
            _ => lines.push((c.u, vec![item])),
        }
    }
    if lines.len() < 2 {
        warnings.push(
            "Planșeul nu are pereți de reazem la ambele capete (perpendiculari pe grinzi)."
                .to_string(),
        );
    } else {
        let (first, last) = (lines[0].0, lines[lines.len() - 1].0);
        if first - u0 > 0.3 || u1 - last > 0.3 {
            warnings.push(format!(
                "Planșeul iese în consolă peste reazemele de capăt ({:.2} m / {:.2} m); consola nu \
                 se calculează din plan.",
                (first - u0).max(0.0),
                (u1 - last).max(0.0)
            ));
        }
        for (u, ws) in &lines {
            let cover: f64 = ws.iter().map(|x| x.1).sum();
            if cover < 0.9 * width {
                warnings.push(format!(
                    "Reazemul de la {:.2} m acoperă doar {:.2} m din {:.2} m lățime (goluri sau \
                     pereți lipsă): restul trebuie rezemat pe o grindă.",
                    u - u0,
                    cover,
                    width
                ));
            }
        }
    }
    let spans: Vec<f64> = lines.windows(2).map(|p| p[1].0 - p[0].0).collect();
    let supports = lines
        .iter()
        .enumerate()
        .flat_map(|(i, (u, ws))| {
            ws.iter().map(move |(id, w, from, to)| FloorSupport {
                wall: id.clone(),
                index: i,
                at: u - u0,
                width: *w,
                from: *from,
                to: *to,
            })
        })
        .collect();
    FloorLayout {
        id: f.id.clone(),
        spans,
        supports,
        width,
        area: width * length,
        warnings,
    }
}

/// Camera în care cade punctul: dreptunghiul dintre cele mai apropiate axe de pereți pe ±X și ±Y.
/// Merge pentru camere dreptunghiulare cu pereți ortogonali; `None` dacă pe o direcție nu e
/// niciun perete.
pub fn room_at(p: Pt, walls: &[&PlanWall]) -> Option<(Pt, Pt)> {
    let mut xp = f64::INFINITY;
    let mut xm = f64::NEG_INFINITY;
    let mut yp = f64::INFINITY;
    let mut ym = f64::NEG_INFINITY;
    for w in walls {
        let (lo_x, hi_x) = (w.a.x.min(w.b.x), w.a.x.max(w.b.x));
        let (lo_y, hi_y) = (w.a.y.min(w.b.y), w.a.y.max(w.b.y));
        match direction(w) {
            WallDirection::Y if p.y >= lo_y - TOL && p.y <= hi_y + TOL => {
                let x = w.at(w.station(Pt::new(w.a.x, p.y))).x;
                if x > p.x {
                    xp = xp.min(x);
                } else {
                    xm = xm.max(x);
                }
            }
            WallDirection::X if p.x >= lo_x - TOL && p.x <= hi_x + TOL => {
                let y = w.at(w.station(Pt::new(p.x, w.a.y))).y;
                if y > p.y {
                    yp = yp.min(y);
                } else {
                    ym = ym.max(y);
                }
            }
            _ => {}
        }
    }
    (xp.is_finite() && xm.is_finite() && yp.is_finite() && ym.is_finite())
        .then(|| (Pt::new(xm, ym), Pt::new(xp, yp)))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct FloorsInput {
    pub walls: Vec<PlanWall>,
    pub floors: Vec<PlanFloor>,
}

/// Reazemele tuturor planșeelor (fiecare pe pereții nivelului lui).
pub fn floor_layouts(input: &FloorsInput) -> Vec<FloorLayout> {
    input
        .floors
        .iter()
        .map(|f| {
            let on: Vec<&PlanWall> = input.walls.iter().filter(|w| w.level == f.level).collect();
            floor_layout(f, &on)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Pereții de la etaj pe cei de jos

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

// ---------------------------------------------------------------------------------------------
// Grinzi și drumul încărcărilor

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

    fn house() -> Vec<PlanWall> {
        vec![
            w("s", (0.0, 0.0), (10.0, 0.0)),
            w("e", (10.0, 0.0), (10.0, 6.0)),
            w("n", (10.0, 6.0), (0.0, 6.0)),
            w("v", (0.0, 6.0), (0.0, 0.0)),
            w("i", (4.0, 0.0), (4.0, 6.0)),
        ]
    }

    #[test]
    fn floor_spans_over_interior_wall() {
        let ws = house();
        let refs: Vec<&PlanWall> = ws.iter().collect();
        let f = PlanFloor {
            id: "f".into(),
            level: "P".into(),
            a: Pt::new(0.0, 0.0),
            b: Pt::new(10.0, 6.0),
            span_x: true,
        };
        let l = floor_layout(&f, &refs);
        assert_eq!(l.spans.len(), 2);
        assert!((l.spans[0] - 4.0).abs() < 1e-9 && (l.spans[1] - 6.0).abs() < 1e-9);
        let idx: Vec<(String, usize)> = l
            .supports
            .iter()
            .map(|s| (s.wall.clone(), s.index))
            .collect();
        assert_eq!(idx, vec![("v".into(), 0), ("i".into(), 1), ("e".into(), 2)]);
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert!((l.width - 6.0).abs() < 1e-9 && (l.area - 60.0).abs() < 1e-9);
        // pe Y: reazemă pe pereții lungi, o deschidere de 6 m
        let f = PlanFloor { span_x: false, ..f };
        let l = floor_layout(&f, &refs);
        assert_eq!(l.spans, vec![6.0]);
        assert_eq!(l.supports.len(), 2);
    }

    #[test]
    fn floor_partial_support_warns() {
        let mut ws = house();
        ws[4] = w("i", (4.0, 0.0), (4.0, 4.0)); // peretele interior acoperă 4 din 6 m
        let refs: Vec<&PlanWall> = ws.iter().collect();
        let f = PlanFloor {
            id: "f".into(),
            level: "P".into(),
            a: Pt::new(0.0, 0.0),
            b: Pt::new(10.0, 6.0),
            span_x: true,
        };
        let l = floor_layout(&f, &refs);
        assert_eq!(l.spans.len(), 2);
        assert_eq!(l.warnings.len(), 1);
    }

    #[test]
    fn room_detection() {
        let ws = house();
        let refs: Vec<&PlanWall> = ws.iter().collect();
        let (a, b) = room_at(Pt::new(6.0, 2.0), &refs).unwrap();
        assert_eq!((a.x, a.y, b.x, b.y), (4.0, 0.0, 10.0, 6.0));
        let (a, b) = room_at(Pt::new(1.0, 5.0), &refs).unwrap();
        assert_eq!((a.x, b.x), (0.0, 4.0));
        assert!(room_at(Pt::new(12.0, 2.0), &refs).is_none());
    }

    #[test]
    fn upper_walls_on_lower() {
        let lv = |id: &str, z: f64| Level {
            id: id.into(),
            name: id.into(),
            elevation: z,
            height: 2.5,
        };
        let mut walls = house();
        let mut up = w("u1", (0.0, 0.0), (10.0, 0.0));
        up.level = "E".into();
        let mut up2 = w("u2", (6.0, 2.0), (6.0, 6.0)); // pe planșeu, fără perete dedesubt
        up2.level = "E".into();
        walls.push(up);
        walls.push(up2);
        let input = PlanInput {
            levels: vec![lv("E", 2.8), lv("P", 0.0)],
            walls,
        };
        assert_eq!(level_below(&input.levels, "E").unwrap().id, "P");
        assert!(level_below(&input.levels, "P").is_none());
        let r = stacking(&input);
        assert_eq!(r.links.len(), 1);
        assert_eq!(
            (r.links[0].upper.as_str(), r.links[0].lower.as_str()),
            ("u1", "s")
        );
        assert_eq!(r.unsupported.len(), 1);
        assert!((r.unsupported[0].1 - 4.0).abs() < 1e-9);
    }

    #[test]
    fn load_paths_beam_and_floor() {
        let lv = |id: &str, z: f64| Level {
            id: id.into(),
            name: id.into(),
            elevation: z,
            height: 2.5,
        };
        let mut walls = house();
        walls.pop(); // fără peretele interior
        let mut on_beam = w("u1", (4.0, 1.0), (4.0, 5.0));
        on_beam.level = "E".into();
        let mut on_floor = w("u2", (7.0, 1.0), (7.0, 5.0));
        on_floor.level = "E".into();
        walls.push(on_beam);
        walls.push(on_floor);
        let input = BuildingInput {
            levels: vec![lv("P", 0.0), lv("E", 2.8)],
            walls,
            floors: vec![PlanFloor {
                id: "f".into(),
                level: "P".into(),
                a: Pt::new(0.0, 0.0),
                b: Pt::new(10.0, 6.0),
                span_x: true,
            }],
            beams: vec![PlanBeam {
                id: "g".into(),
                level: "P".into(),
                a: Pt::new(4.0, 0.0),
                b: Pt::new(4.0, 6.0),
                width: 160.0,
            }],
        };
        let r = load_paths(&input);
        // grinda: reazem intermediar al planșeului
        assert_eq!(r.floors[0].spans.len(), 2);
        let sup = r.floors[0].supports.iter().find(|s| s.wall == "g").unwrap();
        assert_eq!(sup.index, 1);
        assert!((sup.from - 0.0).abs() < 1e-9 && (sup.to - 6.0).abs() < 1e-9);
        // capetele grinzii pe pereții s și n
        let ends: Vec<&str> = r.beam_supports.iter().map(|b| b.wall.as_str()).collect();
        assert_eq!(ends, vec!["s", "n"]);
        assert!(r.warnings.is_empty());
        // u1 pe grindă între 1 și 5 m
        assert_eq!(r.on_beams.len(), 1);
        assert!((r.on_beams[0].x1 - 1.0).abs() < 1e-9 && (r.on_beams[0].x2 - 5.0).abs() < 1e-9);
        // u2 pe planșeu, perpendicular pe grinzi (grinzile pe X, peretele pe Y), la 7 m de reazemul 0
        assert_eq!(r.on_floors.len(), 1);
        let f = &r.on_floors[0];
        assert!(!f.along && (f.x - 7.0).abs() < 1e-9);
    }
}
