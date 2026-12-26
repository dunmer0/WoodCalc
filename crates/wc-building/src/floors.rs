//! Planșeele din plan: încăperea, reazemele pe pereți și împărțirea în deschideri.

use serde::{Deserialize, Serialize};

use super::*;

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

pub(super) fn floor_frame(f: &PlanFloor) -> ((f64, f64), (f64, f64)) {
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
