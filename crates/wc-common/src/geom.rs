//! Vectori 2D și 3D simpli, ca tablouri `[f64; N]`, folosiți de toate crate-urile
//! (plăci și noduri, generatorul de acoperișuri, planul clădirii).

/// Punct sau vector în plan.
pub type P2 = [f64; 2];
/// Punct sau vector în spațiu.
pub type V3 = [f64; 3];

pub fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn scale(a: P2, k: f64) -> P2 {
    [a[0] * k, a[1] * k]
}
pub fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
/// Produsul vectorial plan (componenta z).
pub fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub fn norm(a: P2) -> f64 {
    a[0].hypot(a[1])
}
/// Distanța dintre două puncte.
pub fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Versorul direcției de unghi `deg` (în grade, trigonometric).
pub fn dir(deg: f64) -> P2 {
    let a = deg.to_radians();
    [a.cos(), a.sin()]
}
/// Perpendiculara la stânga.
pub fn perp(a: P2) -> P2 {
    [-a[1], a[0]]
}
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
/// Distanța de la `p` la segmentul `a`–`b` și poziția relativă (0…1) a celui mai apropiat punct.
pub fn seg_dist(p: P2, a: P2, b: P2) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1]), t)
}
/// Aria cu semn a poligonului (pozitivă pentru parcurgere trigonometrică).
pub fn polygon_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| cross(poly[i], poly[(i + 1) % n]))
        .sum::<f64>()
        / 2.0
}
/// Aria (pozitivă) a triunghiului.
pub fn triangle_area(p: [P2; 3]) -> f64 {
    0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]))
        .abs()
}

pub fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale3(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross3(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn norm3(a: V3) -> f64 {
    dot3(a, a).sqrt()
}
/// Distanța dintre două puncte din spațiu.
pub fn dist3(a: V3, b: V3) -> f64 {
    norm3(sub3(a, b))
}
/// Punctul de pe segmentul `a`–`b` la poziția relativă `t`.
pub fn lerp3(a: V3, b: V3, t: f64) -> V3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
/// Versorul lui `a` (sau `fallback` pentru vectorul nul).
pub fn unit3(a: V3, fallback: V3) -> V3 {
    let n = norm3(a);
    if n > 1e-12 {
        scale3(a, 1.0 / n)
    } else {
        fallback
    }
}

/// Unghiul 0…90° dintre o direcție și fibre, din diferența lor de unghi în grade.
pub fn fold_to_grain(delta_deg: f64) -> f64 {
    let a = delta_deg.rem_euclid(180.0);
    if a > 90.0 {
        180.0 - a
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas() {
        let sq = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]];
        assert_eq!(polygon_area(&sq), 2.0);
        assert_eq!(triangle_area([[0.0, 0.0], [2.0, 0.0], [0.0, 1.0]]), 1.0);
    }

    #[test]
    fn polygon_queries() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(inside(&sq, [5.0, 5.0]) && !inside(&sq, [15.0, 5.0]));
        assert!(!inside(&sq[..2], [5.0, 0.0]));
        let (d, t) = seg_dist([5.0, 3.0], [0.0, 0.0], [10.0, 0.0]);
        assert_eq!((d, t), (3.0, 0.5));
        assert_eq!(seg_dist([-4.0, 3.0], [0.0, 0.0], [10.0, 0.0]), (5.0, 0.0));
    }

    #[test]
    fn grain() {
        assert_eq!(fold_to_grain(30.0), 30.0);
        assert_eq!(fold_to_grain(150.0), 30.0);
        assert_eq!(fold_to_grain(-30.0), 30.0);
        assert_eq!(fold_to_grain(270.0), 90.0);
    }
}
