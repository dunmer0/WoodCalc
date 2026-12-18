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

pub mod weighted;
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
    /// Panta apei [°] (90 = fronton: peretele urcă până sub acoperiș, apa nu există)
    #[serde(default)]
    pub slope_deg: f64,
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
    /// Panta cea mai mică a apelor [°]
    pub slope_deg: f64,
    /// Panta fiecărui perete [°] (90 = fronton)
    #[serde(default)]
    pub slopes: Vec<f64>,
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

/// Generează acoperișul cu aceeași pantă pe toți pereții. `purlin_x` = distanța pe orizontală
/// de la cosoroabă la pana intermediară.
pub fn generate(
    outline: &[[f64; 2]],
    slope_deg: f64,
    purlin_x: Option<f64>,
) -> Result<GeneratedRoof, String> {
    let n = clean(outline)?.len();
    generate_slopes(
        outline,
        &vec![slope_deg; n],
        purlin_x.map(|d| d * slope_deg.to_radians().tan()),
    )
}

/// Conturul curățat (fără punctul de închidere repetat), în sens trigonometric.
fn clean(outline: &[[f64; 2]]) -> Result<Vec<[f64; 2]>, String> {
    let mut pts: Vec<[f64; 2]> = outline.to_vec();
    if pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
        pts.pop();
    }
    if pts.len() < 3 {
        return Err("conturul are nevoie de cel puțin 3 colțuri".into());
    }
    Ok(pts)
}

/// Nodurile (x, y, z), arcele (nod, nod, apă, apă) și apele (noduri, începând cu colțurile).
type SkelParts = (
    Vec<[f64; 3]>,
    Vec<(usize, usize, usize, usize)>,
    Vec<Vec<usize>>,
);

/// Panta care înseamnă fronton (perete vertical până sub acoperiș).
pub const GABLE: f64 = 90.0;

/// Generează acoperișul cu panta fiecărui perete (`slopes[i]` = peretele de la punctul i la
/// i+1; 90° = fronton). `purlin_z` = cota penei intermediare peste cosoroabe.
pub fn generate_slopes(
    outline: &[[f64; 2]],
    slopes: &[f64],
    purlin_z: Option<f64>,
) -> Result<GeneratedRoof, String> {
    let mut pts = clean(outline)?;
    let n = pts.len();
    if slopes.len() != n {
        return Err(format!(
            "conturul are {n} pereți, dar s-au dat {} pante",
            slopes.len()
        ));
    }
    let mut slopes = slopes.to_vec();
    if area(&pts) < 0.0 {
        pts.reverse();
        // peretele i (de la i la i+1) devine peretele n-2-i după inversare
        let old = slopes.clone();
        for (i, s) in slopes.iter_mut().enumerate() {
            *s = old[(2 * n - 2 - i) % n];
        }
    }
    for &a in &slopes {
        if !((5.0..80.0).contains(&a) || (a - GABLE).abs() < 1e-9) {
            return Err("pantele trebuie să fie între 5° și 80° (sau 90° pentru fronton)".into());
        }
    }
    if slopes.iter().all(|a| (a - GABLE).abs() < 1e-9) {
        return Err("cel puțin un perete trebuie să aibă apă".into());
    }
    let main = slopes
        .iter()
        .copied()
        .filter(|a| (a - GABLE).abs() > 1e-9)
        .fold(f64::NAN, |m, a| if m.is_nan() || a < m { a } else { m });
    let equal = slopes.iter().all(|a| (a - slopes[0]).abs() < 1e-9);
    let cross = |i: usize| {
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    };
    let reflex: Vec<usize> = (0..n).filter(|&i| cross(i) < -1e-12).collect();
    let tan_of = |w: usize| slopes[w].to_radians().tan();

    // nodurile (x, y, z), arcele (a, b, apă, apă) și apele (noduri, începând cu colțurile)
    let (nodes, arcs, face_nodes): SkelParts = if equal {
        let sk = Skeleton::build(std::slice::from_ref(&pts)).map_err(|e| match e {
            geo_straight_skeleton::SkeletonError::SelfIntersection { .. } => {
                "conturul se intersectează cu el însuși".to_string()
            }
            e => format!("conturul nu e valid: {e}"),
        })?;
        let tan = tan_of(0);
        let nodes: Vec<[f64; 3]> = sk
            .vertices
            .iter()
            .map(|v| [v[0], v[1], v[2] * tan])
            .collect();
        let wall_of = |f: &geo_straight_skeleton::Face| f.edge.0.min(n - 1);
        let mut faces = vec![Vec::new(); n];
        for f in &sk.faces {
            faces[wall_of(f)] = f.vertices.clone();
        }
        let mut arcs = Vec::new();
        for (a, b) in sk.arcs() {
            let fs: Vec<usize> = sk
                .faces
                .iter()
                .filter(|f| {
                    let m = f.vertices.len();
                    (0..m).any(|i| {
                        let (x, y) = (f.vertices[i], f.vertices[(i + 1) % m]);
                        (x == a && y == b) || (x == b && y == a)
                    })
                })
                .map(wall_of)
                .collect();
            if fs.len() == 2 {
                arcs.push((a, b, fs[0], fs[1]));
            }
        }
        (nodes, arcs, faces)
    } else {
        if self_intersects(&pts) {
            return Err("conturul se intersectează cu el însuși".into());
        }
        let speed: Vec<f64> = (0..n)
            .map(|w| {
                if (slopes[w] - GABLE).abs() < 1e-9 {
                    0.0
                } else {
                    1.0 / tan_of(w)
                }
            })
            .collect();
        let sk = weighted::build(&pts, &speed)?;
        (sk.nodes, sk.arcs, sk.faces)
    };
    let gable = |w: usize| (slopes[w] - GABLE).abs() < 1e-9;

    // apele
    let mut faces = Vec::new();
    let mut face_of_wall = vec![usize::MAX; n];
    for (w, fv) in face_nodes.iter().enumerate() {
        let poly: Vec<[f64; 3]> = fv.iter().map(|&i| nodes[i]).collect();
        let plan: Vec<[f64; 2]> = poly.iter().map(|p| [p[0], p[1]]).collect();
        let ap = if gable(w) { 0.0 } else { area(&plan).abs() };
        let depth = if gable(w) {
            0.0
        } else {
            fv.iter().map(|&i| nodes[i][2]).fold(0.0, f64::max) / tan_of(w)
        };
        face_of_wall[w] = faces.len();
        faces.push(RoofFace {
            wall: w,
            wall_length: dist(pts[w], pts[(w + 1) % n]),
            slope_deg: slopes[w],
            polygon: poly,
            area_plan: ap,
            area_true: if gable(w) {
                0.0
            } else {
                ap / slopes[w].to_radians().cos()
            },
            depth,
        });
    }

    // muchiile: fiecare arc al scheletului, cu cele două ape vecine
    let mut lines = Vec::new();
    for &(a, b, w0, w1) in &arcs {
        // marginea frontonului (streașina înclinată) nu e o muchie între ape
        if gable(w0) || gable(w1) {
            continue;
        }
        let (pa, pb) = (nodes[a], nodes[b]);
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
        let from_corner = (ia < n && nodes[ia][2] <= 1e-9).then_some(ia);
        let kind = if dz.abs() < 1e-6 * (1.0 + plan_length) {
            LineKind::Ridge
        } else if let Some(c) = from_corner {
            if reflex.contains(&c) {
                LineKind::Valley
            } else {
                LineKind::Hip
            }
        } else {
            // muchie înclinată din interior: convexă (căprior de colț) dacă apa de o parte e sub
            // planul celeilalte (acoperișul = minimul planelor lângă muchie), concavă invers
            let mid = [(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0];
            let (ux, uy) = ((pb[0] - pa[0]) / plan_length, (pb[1] - pa[1]) / plan_length);
            let e = (1e-3 * plan_length).min(0.01);
            let h = |w: usize, p: [f64; 2]| inward(p, pts[w], pts[(w + 1) % n]) * tan_of(w);
            let f0: Vec<[f64; 2]> = faces[face_of_wall[w0]]
                .polygon
                .iter()
                .map(|q| [q[0], q[1]])
                .collect();
            let side = [
                [mid[0] - uy * e, mid[1] + ux * e],
                [mid[0] + uy * e, mid[1] - ux * e],
            ];
            let p0 = side.iter().copied().find(|&p| inside(p, &f0));
            let hip = match p0 {
                Some(p) => h(w0, p) < h(w1, p),
                // apa 0 nu se găsește lângă mijloc: partea cealaltă e a apei 1
                None => {
                    let p = side[0];
                    h(w1, p).min(h(w0, p)) == h(w1, p)
                }
            };
            if hip {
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
            faces: [w0, w1],
            from_corner,
        });
    }
    let max_depth = faces.iter().map(|f| f.depth).fold(0.0, f64::max);
    let max_height = nodes.iter().map(|p| p[2]).fold(0.0, f64::max);
    let purlin_rings = match purlin_z {
        Some(z) if z > 1e-6 && z < max_height - 1e-6 => contour(&faces, z, gable),
        _ => vec![],
    };
    let area_plan = area(&pts);
    Ok(GeneratedRoof {
        slope_deg: main,
        slopes,
        outline: pts,
        reflex,
        area_true: faces.iter().map(|f| f.area_true).sum(),
        faces,
        lines,
        max_height,
        max_depth,
        purlin_rings,
        area_plan,
    })
}

/// Punctul e în poligon (raza orizontală).
fn inside(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                c = !c;
            }
        }
    }
    c
}

/// Conturul se intersectează cu el însuși (două laturi neînvecinate se taie).
fn self_intersects(pts: &[[f64; 2]]) -> bool {
    let n = pts.len();
    let seg = |i: usize| (pts[i], pts[(i + 1) % n]);
    let orient = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    for i in 0..n {
        for j in (i + 1)..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let ((a, b), (c, d)) = (seg(i), seg(j));
            let (o1, o2) = (orient(a, b, c), orient(a, b, d));
            let (o3, o4) = (orient(c, d, a), orient(c, d, b));
            if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
                return true;
            }
        }
    }
    false
}

/// Curba de nivel la cota `z` (inelul penei): pe fiecare apă, segmentele unde planul orizontal
/// taie apa, legate apoi în inele.
fn contour(faces: &[RoofFace], z: f64, gable: impl Fn(usize) -> bool) -> Vec<Vec<[f64; 2]>> {
    let mut segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for f in faces {
        if gable(f.wall) {
            continue;
        }
        let m = f.polygon.len();
        let mut cuts: Vec<[f64; 2]> = Vec::new();
        for i in 0..m {
            let (a, b) = (f.polygon[i], f.polygon[(i + 1) % m]);
            if (a[2] - z) * (b[2] - z) < 0.0 {
                let t = (z - a[2]) / (b[2] - a[2]);
                cuts.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
            }
        }
        if cuts.len() < 2 {
            continue;
        }
        // de-a lungul liniei de nivel (paralelă cu peretele)
        let (p0, p1) = (f.polygon[0], f.polygon[1]);
        let d = [p1[0] - p0[0], p1[1] - p0[1]];
        cuts.sort_by(|u, v| (u[0] * d[0] + u[1] * d[1]).total_cmp(&(v[0] * d[0] + v[1] * d[1])));
        for pair in cuts.chunks(2) {
            if pair.len() == 2 && dist(pair[0], pair[1]) > 1e-9 {
                segs.push((pair[0], pair[1]));
            }
        }
    }
    let tol = 1e-6;
    let mut rings = Vec::new();
    while let Some((a, b)) = segs.pop() {
        let mut ring = vec![a, b];
        loop {
            let last = *ring.last().unwrap();
            if dist(last, ring[0]) < tol {
                ring.pop();
                break;
            }
            let Some(k) = segs
                .iter()
                .position(|s| dist(s.0, last) < tol || dist(s.1, last) < tol)
            else {
                break;
            };
            let s = segs.swap_remove(k);
            ring.push(if dist(s.0, last) < tol { s.1 } else { s.0 });
        }
        if ring.len() >= 3 {
            if area(&ring) < 0.0 {
                ring.reverse();
            }
            rings.push(ring);
        }
    }
    rings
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

    fn summary(r: &GeneratedRoof) -> (usize, usize, usize) {
        (
            count(r, LineKind::Ridge),
            count(r, LineKind::Hip),
            count(r, LineKind::Valley),
        )
    }

    const RECT: [[f64; 2]; 4] = [[0.0, 0.0], [12.0, 0.0], [12.0, 8.0], [0.0, 8.0]];

    #[test]
    fn weighted_matches_equal_slopes() {
        // pante practic egale, dar pe drumul ponderat: același acoperiș ca scheletul obișnuit
        let shapes: Vec<Vec<[f64; 2]>> = vec![
            RECT.to_vec(),
            vec![
                [0.0, 0.0],
                [6.0, 0.0],
                [6.0, 6.0],
                [12.0, 6.0],
                [12.0, 14.0],
                [0.0, 14.0],
            ],
            // T
            vec![
                [4.0, 0.0],
                [10.0, 0.0],
                [10.0, 6.0],
                [14.0, 6.0],
                [14.0, 14.0],
                [0.0, 14.0],
                [0.0, 6.0],
                [4.0, 6.0],
            ],
            // U
            vec![
                [0.0, 0.0],
                [5.0, 0.0],
                [5.0, 6.0],
                [9.0, 6.0],
                [9.0, 0.0],
                [14.0, 0.0],
                [14.0, 12.0],
                [0.0, 12.0],
            ],
        ];
        for sh in shapes {
            let eq = generate(&sh, 35.0, Some(1.5)).unwrap();
            let mut sl = vec![35.0; sh.len()];
            sl[0] = 35.000_001;
            let w = generate_slopes(&sh, &sl, Some(1.5 * 35f64.to_radians().tan())).unwrap();
            assert_eq!(summary(&eq), summary(&w), "{sh:?}");
            assert!((eq.max_height - w.max_height).abs() < 1e-4);
            assert!((eq.area_true - w.area_true).abs() < 1e-3);
            let ra: f64 = eq.purlin_rings.iter().map(|r| area(r)).sum();
            let rb: f64 = w.purlin_rings.iter().map(|r| area(r)).sum();
            assert!((ra - rb).abs() < 1e-3, "{ra} {rb}");
        }
    }

    #[test]
    fn steeper_ends() {
        // apele lungi 35°, fronturile 50°: ca la acoperișul în patru ape cu fronturi mai abrupte
        let r = generate_slopes(&RECT, &[35.0, 50.0, 35.0, 50.0], None).unwrap();
        assert_eq!(summary(&r), (1, 4, 0));
        let h = 4.0 * 35f64.to_radians().tan();
        let end_run = h / 50f64.to_radians().tan();
        assert!((r.max_height - h).abs() < 1e-4);
        let ridge = r.lines.iter().find(|l| l.kind == LineKind::Ridge).unwrap();
        assert!((ridge.plan_length - (12.0 - 2.0 * end_run)).abs() < 1e-4);
        let hip = r.lines.iter().find(|l| l.kind == LineKind::Hip).unwrap();
        assert!((hip.plan_length - 4f64.hypot(end_run)).abs() < 1e-4);
        assert!((r.faces[1].depth - end_run).abs() < 1e-4);
    }

    #[test]
    fn gables_give_a_duopitch() {
        let r = generate_slopes(&RECT, &[30.0, GABLE, 30.0, GABLE], Some(1.0)).unwrap();
        // doar coama; marginile frontoanelor nu sunt muchii între ape
        assert_eq!(summary(&r), (1, 0, 0));
        let ridge = &r.lines[0];
        assert!((ridge.plan_length - 12.0).abs() < 1e-4);
        assert!((r.max_height - 4.0 * 30f64.to_radians().tan()).abs() < 1e-4);
        assert!((r.area_plan - 96.0).abs() < 1e-9);
        assert!((r.faces[0].area_plan - 48.0).abs() < 1e-3);
        assert_eq!(r.faces[1].area_plan, 0.0);
        // pana: două linii între frontoane, deci un inel care se închide pe frontoane
        assert_eq!(r.purlin_rings.len(), 0);
    }

    #[test]
    fn l_with_gable_wing_and_different_slope() {
        // L cu aripa (jos) în fronton și apa de sus mai abruptă
        let l = [
            [0.0, 0.0],
            [6.0, 0.0],
            [6.0, 6.0],
            [12.0, 6.0],
            [12.0, 14.0],
            [0.0, 14.0],
        ];
        let r = generate_slopes(&l, &[GABLE, 35.0, 35.0, 35.0, 45.0, 35.0], None).unwrap();
        assert_eq!(count(&r, LineKind::Valley), 1);
        let v = r.lines.iter().find(|l| l.kind == LineKind::Valley).unwrap();
        assert_eq!(v.from_corner, Some(2));
        assert!(r.max_height > 0.0);
        let total: f64 = r.faces.iter().map(|f| f.area_plan).sum();
        assert!(
            (total - r.area_plan).abs() < 1e-3,
            "{total} vs {}",
            r.area_plan
        );
    }
}
