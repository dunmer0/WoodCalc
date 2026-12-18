//! Vectori 3D simpli pentru piesele metalice din plăci.

pub type V3 = [f64; 3];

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
/// Versorul lui `a` (sau `fallback` pentru vectorul nul).
pub fn unit3(a: V3, fallback: V3) -> V3 {
    let n = norm3(a);
    if n > 1e-12 {
        scale3(a, 1.0 / n)
    } else {
        fallback
    }
}

/// Un reper ortonormat: originea, axele u, v în plan și normala n = u × v.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub o: V3,
    pub u: V3,
    pub v: V3,
    pub n: V3,
}

impl Frame {
    /// Din origine și două direcții aproximative (v se face perpendicular pe u).
    pub fn new(o: V3, u: V3, v: V3) -> Self {
        let u = unit3(u, [1.0, 0.0, 0.0]);
        let mut n = cross3(u, v);
        if norm3(n) < 1e-9 {
            // v paralel cu u: alege o perpendiculară oarecare
            let t = if u[2].abs() < 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            n = cross3(u, t);
        }
        let n = unit3(n, [0.0, 0.0, 1.0]);
        let v = cross3(n, u);
        Frame { o, u, v, n }
    }
    pub fn to_global(&self, p: [f64; 2]) -> V3 {
        add3(self.o, add3(scale3(self.u, p[0]), scale3(self.v, p[1])))
    }
    /// Coordonatele (u, v, n) ale unui punct.
    pub fn local(&self, p: V3) -> V3 {
        let d = sub3(p, self.o);
        [dot3(d, self.u), dot3(d, self.v), dot3(d, self.n)]
    }
    /// Componentele (u, v, n) ale unui vector.
    pub fn comps(&self, a: V3) -> V3 {
        [dot3(a, self.u), dot3(a, self.v), dot3(a, self.n)]
    }
}

/// O forță și un moment (față de originea globală) [N, Nmm].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Wrench {
    pub f: V3,
    pub m: V3,
}

impl Wrench {
    pub fn at(f: V3, p: V3) -> Self {
        Wrench { f, m: cross3(p, f) }
    }
    pub fn add(&mut self, w: Wrench) {
        self.f = add3(self.f, w.f);
        self.m = add3(self.m, w.m);
    }
    /// Momentul față de punctul `p`.
    pub fn moment_about(&self, p: V3) -> V3 {
        sub3(self.m, cross3(p, self.f))
    }
}
