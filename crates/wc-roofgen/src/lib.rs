//! Generarea acoperișului pe un contur oarecare de pereți, cu toate apele la aceeași pantă.
//!
//! Regula de desen a acoperișurilor cu pante egale: fiecare perete are apa lui, iar două ape se
//! întâlnesc pe bisectoarea unghiului dintre pereți (la 45° în plan la colțuri drepte). Geometric,
//! asta e scheletul drept al conturului (straight skeleton): fiecare latură se deplasează spre
//! interior cu aceeași viteză, iar cota unui punct = distanța parcursă × tg α.
//!
//! Liniile acoperișului:
//! - **coamă**: muchie orizontală între două ape;
//! - **căprior de colț** (muchie convexă, apa „cade” de o parte și de alta);
//! - **dolie** (muchie concavă, apele se strâng spre ea), pornește din colțurile intrânde.
//!
//! Pana intermediară la distanța `d` de cosoroabă (pe orizontală) e conturul tăiat la cota d·tg α:
//! un inel paralel cu pereții.

use geo_straight_skeleton::Skeleton;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Ridge,
    Hip,
    Valley,
}

/// O muchie a acoperișului (între două ape), cu capetele în 3D [m] (z peste cosoroabe).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofLine {
    pub kind: LineKind,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub plan_length: f64,
    pub true_length: f64,
    /// Panta muchiei [°] (0 la coame)
    pub slope_deg: f64,
    /// Apele (indexurile pereților) de o parte și de alta
    pub faces: [usize; 2],
    /// Capătul de jos pornește dintr-un colț al conturului (pentru căpriori de colț și dolii)
    pub from_corner: Option<usize>,
}

/// Apa unui perete.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofFace {
    /// Peretele: de la punctul `wall` la următorul
    pub wall: usize,
    pub wall_length: f64,
    /// Conturul apei, în sens trigonometric, cu cotele
    pub polygon: Vec<[f64; 3]>,
    /// Aria în plan și pe pantă [m²]
    pub area_plan: f64,
    pub area_true: f64,
    /// Cea mai mare distanță pe orizontală de la perete la muchia de sus a apei [m]
    pub depth: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneratedRoof {
    pub slope_deg: f64,
    /// Conturul pereților, în sens trigonometric
    pub outline: Vec<[f64; 2]>,
    /// Colțurile intrânde (indexurile punctelor)
    pub reflex: Vec<usize>,
    pub faces: Vec<RoofFace>,
    pub lines: Vec<RoofLine>,
    /// Cota cea mai mare a acoperișului peste cosoroabe [m]
    pub max_height: f64,
    /// Cea mai mare proiecție a unei ape (căpriorul cel mai lung, fără streașină) [m]
    pub max_depth: f64,
    /// Inelul (inelele) penei intermediare, dacă s-a cerut
    pub purlin_rings: Vec<Vec<[f64; 2]>>,
    pub area_plan: f64,
    pub area_true: f64,
}

fn area(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Distanța cu semn de la punct la dreapta unui perete (pozitivă spre interior, sens trigonometric).
fn inward(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy);
    (dx * (p[1] - a[1]) - dy * (p[0] - a[0])) / l
}

/// Generează acoperișul. `purlin_x` = distanța pe orizontală de la cosoroabă la pana intermediară.
pub fn generate(
    outline: &[[f64; 2]],
    slope_deg: f64,
    purlin_x: Option<f64>,
) -> Result<GeneratedRoof, String> {
    if !(5.0..80.0).contains(&slope_deg) {
        return Err("panta trebuie să fie între 5° și 80°".into());
    }
    let mut pts: Vec<[f64; 2]> = outline.to_vec();
    if pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
        pts.pop();
    }
    if pts.len() < 3 {
        return Err("conturul are nevoie de cel puțin 3 colțuri".into());
    }
    if area(&pts) < 0.0 {
        pts.reverse();
    }
    let n = pts.len();
    let sk = Skeleton::build(std::slice::from_ref(&pts)).map_err(|e| match e {
        geo_straight_skeleton::SkeletonError::SelfIntersection { .. } => {
            "conturul se intersectează cu el însuși".to_string()
        }
        e => format!("conturul nu e valid: {e}"),
    })?;
    let tan = slope_deg.to_radians().tan();
    let v3 = |i: usize| {
        let v = sk.vertices[i];
        [v[0], v[1], v[2] * tan]
    };
    let wall_of = |f: &geo_straight_skeleton::Face| f.edge.0.min(n - 1);
    let cross = |i: usize| {
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    };
    let reflex: Vec<usize> = (0..n).filter(|&i| cross(i) < -1e-12).collect();

    // apele
    let mut faces = Vec::new();
    let mut face_of_wall = vec![usize::MAX; n];
    for f in &sk.faces {
        let w = wall_of(f);
        let poly: Vec<[f64; 3]> = f.vertices.iter().map(|&i| v3(i)).collect();
        let plan: Vec<[f64; 2]> = poly.iter().map(|p| [p[0], p[1]]).collect();
        let ap = area(&plan).abs();
        let depth = f
            .vertices
            .iter()
            .map(|&i| sk.vertices[i][2])
            .fold(0.0, f64::max);
        face_of_wall[w] = faces.len();
        faces.push(RoofFace {
            wall: w,
            wall_length: dist(pts[w], pts[(w + 1) % n]),
            polygon: poly,
            area_plan: ap,
            area_true: ap / slope_deg.to_radians().cos(),
            depth,
        });
    }

    // muchiile: fiecare arc al scheletului, cu cele două ape vecine
    let mut lines = Vec::new();
    for (a, b) in sk.arcs() {
        let mut fs = Vec::new();
        for f in &sk.faces {
            let m = f.vertices.len();
            if (0..m).any(|i| {
                let (x, y) = (f.vertices[i], f.vertices[(i + 1) % m]);
                (x == a && y == b) || (x == b && y == a)
            }) {
                fs.push(wall_of(f));
            }
        }
        if fs.len() != 2 {
            continue;
        }
        let (pa, pb) = (v3(a), v3(b));
        // capătul de jos primul
        let (pa, pb, ia) = if pa[2] <= pb[2] {
            (pa, pb, a)
        } else {
            (pb, pa, b)
        };
        let plan_length = (pb[0] - pa[0]).hypot(pb[1] - pa[1]);
        if plan_length < 1e-6 {
            continue;
        }
        let dz = pb[2] - pa[2];
        let from_corner = (ia < n && sk.vertices[ia][2] <= 1e-12).then_some(ia);
        let kind = if dz.abs() < 1e-6 * (1.0 + plan_length) {
            LineKind::Ridge
        } else if let Some(c) = from_corner {
            if reflex.contains(&c) {
                LineKind::Valley
            } else {
                LineKind::Hip
            }
        } else {
            // muchie înclinată din interior: convexă (căprior de colț) dacă, lângă ea, fiecare apă
            // e sub planul celeilalte
            let (w0, w1) = (fs[0], fs[1]);
            let mid = [(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0];
            let f0 = &faces[face_of_wall[w0]];
            let c0 = f0
                .polygon
                .iter()
                .fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
            let k = f0.polygon.len() as f64;
            let c0 = [c0[0] / k, c0[1] / k];
            let d = dist(mid, c0).max(1e-9);
            let e = (1e-3 * plan_length).min(0.01);
            let p = [
                mid[0] + (c0[0] - mid[0]) / d * e,
                mid[1] + (c0[1] - mid[1]) / d * e,
            ];
            let h0 = inward(p, pts[w0], pts[(w0 + 1) % n]);
            let h1 = inward(p, pts[w1], pts[(w1 + 1) % n]);
            if h1 > h0 {
                LineKind::Hip
            } else {
                LineKind::Valley
            }
        };
        let true_length = plan_length.hypot(dz);
        lines.push(RoofLine {
            kind,
            a: pa,
            b: pb,
            plan_length,
            true_length,
            slope_deg: dz.atan2(plan_length).to_degrees(),
            faces: [fs[0], fs[1]],
            from_corner,
        });
    }
    let max_depth = faces.iter().map(|f| f.depth).fold(0.0, f64::max);
    let purlin_rings = match purlin_x {
        Some(d) if d > 0.0 && d < max_depth => sk
            .offset(d)
            .map_err(|_| "inelul penei intermediare nu s-a putut calcula".to_string())?,
        _ => vec![],
    };
    let area_plan = area(&pts);
    Ok(GeneratedRoof {
        slope_deg,
        outline: pts,
        reflex,
        area_true: faces.iter().map(|f| f.area_true).sum(),
        faces,
        lines,
        max_height: max_depth * tan,
        max_depth,
        purlin_rings,
        area_plan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(r: &GeneratedRoof, k: LineKind) -> usize {
        r.lines.iter().filter(|l| l.kind == k).count()
    }

    #[test]
    fn rectangle_is_a_hip_roof() {
        let r = generate(
            &[[0.0, 0.0], [12.0, 0.0], [12.0, 8.0], [0.0, 8.0]],
            30.0,
            Some(2.0),
        )
        .unwrap();
        assert_eq!(count(&r, LineKind::Ridge), 1);
        assert_eq!(count(&r, LineKind::Hip), 4);
        assert_eq!(count(&r, LineKind::Valley), 0);
        let ridge = r.lines.iter().find(|l| l.kind == LineKind::Ridge).unwrap();
        assert!((ridge.plan_length - 4.0).abs() < 1e-9);
        assert!((r.max_depth - 4.0).abs() < 1e-9);
        let hip = r.lines.iter().find(|l| l.kind == LineKind::Hip).unwrap();
        assert!((hip.plan_length - 4.0 * 2f64.sqrt()).abs() < 1e-9);
        // pana-inel: dreptunghiul 8 × 4 la 2 m de pereți
        assert_eq!(r.purlin_rings.len(), 1);
        assert!((area(&r.purlin_rings[0]) - 32.0).abs() < 1e-9);
        assert!((r.area_plan - 96.0).abs() < 1e-9);
        assert!((r.area_true - 96.0 / 30f64.to_radians().cos()).abs() < 1e-9);
    }

    #[test]
    fn l_shape_has_one_valley_at_45() {
        // L: 12 × 8 cu o aripă de 6 m lățime, 6 m în jos
        let l = [
            [0.0, 0.0],
            [6.0, 0.0],
            [6.0, 6.0],
            [12.0, 6.0],
            [12.0, 14.0],
            [0.0, 14.0],
        ];
        let r = generate(&l, 35.0, None).unwrap();
        assert_eq!(r.reflex.len(), 1);
        let valleys: Vec<_> = r
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::Valley)
            .collect();
        assert_eq!(valleys.len(), 1);
        let v = valleys[0];
        assert_eq!(v.from_corner, Some(2));
        // la 45° în plan, până la coama aripii (3 m de pereții ei)
        let (dx, dy) = (v.b[0] - v.a[0], v.b[1] - v.a[1]);
        assert!((dx.abs() - dy.abs()).abs() < 1e-9);
        assert!((v.plan_length - 3.0 * 2f64.sqrt()).abs() < 1e-9);
        // 5 colțuri ieșinde + muchia din interior unde apa peretelui din stânga întâlnește apa de sus
        assert_eq!(count(&r, LineKind::Hip), 6);
        assert_eq!(
            r.lines
                .iter()
                .filter(|l| l.kind == LineKind::Hip && l.from_corner.is_none())
                .count(),
            1
        );
        assert!((r.max_depth - 4.0).abs() < 1e-9);
    }

    #[test]
    fn clockwise_input_and_errors() {
        let r = generate(
            &[[0.0, 0.0], [0.0, 8.0], [12.0, 8.0], [12.0, 0.0]],
            30.0,
            None,
        )
        .unwrap();
        assert_eq!(count(&r, LineKind::Hip), 4);
        assert!(generate(&[[0.0, 0.0], [1.0, 0.0]], 30.0, None).is_err());
        assert!(generate(
            &[[0.0, 0.0], [4.0, 4.0], [4.0, 0.0], [0.0, 4.0]],
            30.0,
            None
        )
        .is_err());
    }
}
