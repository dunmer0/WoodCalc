//! Geometrie plană: vectori, poligoane (conturul plăcii), înfășurătoarea convexă.

pub use wc_common::geom::{add, cross, dir, dot, norm, perp, polygon_area as area, scale, sub, P2};

/// Punctul e în interiorul poligonului (regula par-impar)?
pub fn inside(poly: &[P2], p: P2) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
            if p[0] < x {
                c = !c;
            }
        }
        j = i;
    }
    c
}

/// Distanța de la `p`, pe direcția `d` (versor), până la conturul poligonului (prima intersecție);
/// `None` dacă raza nu intersectează conturul.
pub fn ray_to_edge(poly: &[P2], p: P2, d: P2) -> Option<f64> {
    let n = poly.len();
    let mut best: Option<f64> = None;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let e = sub(b, a);
        let den = cross(d, e);
        if den.abs() < 1e-12 {
            continue;
        }
        let ap = sub(a, p);
        let t = cross(ap, e) / den;
        let u = cross(ap, d) / den;
        if t >= -1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u) {
            best = Some(best.map_or(t, |b: f64| b.min(t)));
        }
    }
    best
}

/// Lungimea totală a dreptei prin `p` cu direcția `d` care cade în interiorul poligonului
/// (secțiunea plăcii pe acea linie) [mm].
pub fn chord_length(poly: &[P2], p: P2, d: P2) -> f64 {
    let n = poly.len();
    let mut ts = Vec::new();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let e = sub(b, a);
        let den = cross(d, e);
        if den.abs() < 1e-12 {
            continue;
        }
        let ap = sub(a, p);
        let t = cross(ap, e) / den;
        let u = cross(ap, d) / den;
        if (0.0..1.0).contains(&u) {
            ts.push(t);
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| c[1] - c[0])
        .sum()
}

/// Înfășurătoarea convexă (Andrew), în sens trigonometric.
pub fn convex_hull(pts: &[P2]) -> Vec<P2> {
    let mut p: Vec<P2> = pts.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    if p.len() < 3 {
        return p;
    }
    let mut lower: Vec<P2> = Vec::new();
    for &q in &p {
        while lower.len() >= 2
            && cross(
                sub(lower[lower.len() - 1], lower[lower.len() - 2]),
                sub(q, lower[lower.len() - 2]),
            ) <= 0.0
        {
            lower.pop();
        }
        lower.push(q);
    }
    let mut upper: Vec<P2> = Vec::new();
    for &q in p.iter().rev() {
        while upper.len() >= 2
            && cross(
                sub(upper[upper.len() - 1], upper[upper.len() - 2]),
                sub(q, upper[upper.len() - 2]),
            ) <= 0.0
        {
            upper.pop();
        }
        upper.push(q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Conturul implicit al plăcii: înfășurătoarea convexă a găurilor, depărtată cu `margin` (opt
/// direcții în jurul fiecărei găuri).
pub fn hull_with_margin(pts: &[P2], margin: f64) -> Vec<P2> {
    let mut all = Vec::with_capacity(pts.len() * 8);
    for &p in pts {
        for k in 0..8 {
            let a = k as f64 * 45.0 + 22.5;
            // raza circumscrisă octogonului, ca latura să fie la `margin`
            let r = margin / (22.5f64.to_radians()).cos();
            all.push(add(p, scale(dir(a), r)));
        }
    }
    convex_hull(&all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<P2> {
        vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]
    }

    #[test]
    fn inside_and_rays() {
        let s = square();
        assert!(inside(&s, [50.0, 50.0]));
        assert!(!inside(&s, [150.0, 50.0]));
        assert!((ray_to_edge(&s, [30.0, 50.0], [1.0, 0.0]).unwrap() - 70.0).abs() < 1e-9);
        assert!((chord_length(&s, [30.0, 50.0], [0.0, 1.0]) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn hull() {
        let h = convex_hull(&[[0.0, 0.0], [1.0, 1.0], [2.0, 0.0], [1.0, 0.2], [1.0, -1.0]]);
        assert_eq!(h.len(), 4);
        assert!(area(&h) > 0.0);
        let m = hull_with_margin(&[[0.0, 0.0], [100.0, 0.0]], 20.0);
        assert!(inside(&m, [-19.0, 0.0]) && !inside(&m, [-21.0, 0.0]));
    }
}
