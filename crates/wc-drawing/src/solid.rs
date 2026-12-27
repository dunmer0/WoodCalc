//! Piese ca poliedre convexe: paralelipipedul tăiat de planele capetelor și de planul de secțiune.

use wc_common::geom::{add3, cross3, dot3, norm3, scale3, sub3, unit3, V3};
use wc_takeoff::Part;

#[derive(Debug, Clone)]
pub struct Face {
    /// Normala spre exterior; punctele fețelor îndeplinesc n·p = c
    pub n: V3,
    pub c: f64,
    pub pts: Vec<V3>,
}

#[derive(Debug, Clone)]
pub struct Solid {
    pub faces: Vec<Face>,
}

const EPS: f64 = 1e-7;

impl Solid {
    pub fn from_part(p: &Part) -> Self {
        let c = p.corners();
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let mid = scale3(c.iter().fold([0.0; 3], |a, q| add3(a, *q)), 1.0 / 8.0);
        let faces = quads
            .iter()
            .map(|q| {
                let mut pts: Vec<V3> = q.iter().map(|k| c[*k]).collect();
                let mut n = unit3(
                    cross3(sub3(pts[1], pts[0]), sub3(pts[2], pts[1])),
                    [0.0, 0.0, 1.0],
                );
                if dot3(n, sub3(pts[0], mid)) < 0.0 {
                    n = scale3(n, -1.0);
                    pts.reverse();
                }
                Face {
                    n,
                    c: dot3(n, pts[0]),
                    pts,
                }
            })
            .collect();
        let mut s = Self { faces };
        for k in &p.cuts {
            // se păstrează partea dinspre interiorul piesei: n·(p − q) ≥ 0
            let n = scale3(unit3(k.n, p.x), -1.0);
            s = s.clip(n, dot3(n, k.q));
        }
        s
    }

    pub fn is_empty(&self) -> bool {
        self.faces.len() < 4
    }

    /// Partea cu n·p ≤ c
    pub fn clip(&self, n: V3, c: f64) -> Self {
        let mut faces = Vec::new();
        let mut cap: Vec<V3> = Vec::new();
        let mut cut = false;
        for f in &self.faces {
            let d: Vec<f64> = f.pts.iter().map(|p| dot3(n, *p) - c).collect();
            let mut pts = Vec::new();
            for i in 0..f.pts.len() {
                let j = (i + 1) % f.pts.len();
                if d[i] <= EPS {
                    pts.push(f.pts[i]);
                    if d[i] >= -EPS {
                        cap.push(f.pts[i]);
                    }
                } else {
                    cut = true;
                }
                if (d[i] < -EPS && d[j] > EPS) || (d[i] > EPS && d[j] < -EPS) {
                    let t = d[i] / (d[i] - d[j]);
                    let q = add3(f.pts[i], scale3(sub3(f.pts[j], f.pts[i]), t));
                    pts.push(q);
                    cap.push(q);
                }
            }
            if pts.len() >= 3 && !pts.iter().all(|p| (dot3(n, *p) - c).abs() <= EPS) {
                faces.push(Face {
                    n: f.n,
                    c: f.c,
                    pts,
                });
            }
        }
        if !cut {
            return self.clone();
        }
        // capacul: punctele de pe plan, ordonate în jurul centrului
        let mut uniq: Vec<V3> = Vec::new();
        for p in cap {
            if !uniq.iter().any(|q| norm3(sub3(*q, p)) < 1e-6) {
                uniq.push(p);
            }
        }
        if uniq.len() >= 3 {
            let mid = scale3(
                uniq.iter().fold([0.0; 3], |a, q| add3(a, *q)),
                1.0 / uniq.len() as f64,
            );
            let u = unit3(sub3(uniq[0], mid), [1.0, 0.0, 0.0]);
            let v = cross3(n, u);
            let ang = |p: &V3| {
                let d = sub3(*p, mid);
                dot3(d, v).atan2(dot3(d, u))
            };
            uniq.sort_by(|a, b| ang(a).total_cmp(&ang(b)));
            faces.push(Face { n, c, pts: uniq });
        }
        Self { faces }
    }

    pub fn volume(&self) -> f64 {
        let o = match self.faces.first().and_then(|f| f.pts.first()) {
            Some(p) => *p,
            None => return 0.0,
        };
        self.faces
            .iter()
            .flat_map(|f| {
                (1..f.pts.len().saturating_sub(1)).map(move |i| {
                    dot3(
                        sub3(f.pts[0], o),
                        cross3(sub3(f.pts[i], o), sub3(f.pts[i + 1], o)),
                    ) / 6.0
                })
            })
            .sum()
    }

    pub fn points(&self) -> impl Iterator<Item = V3> + '_ {
        self.faces.iter().flat_map(|f| f.pts.iter().copied())
    }

    /// Muchiile, fiecare o singură dată
    pub fn edges(&self) -> Vec<[V3; 2]> {
        let mut out: Vec<[V3; 2]> = Vec::new();
        let same = |a: V3, b: V3| norm3(sub3(a, b)) < 1e-6;
        for f in &self.faces {
            for i in 0..f.pts.len() {
                let (a, b) = (f.pts[i], f.pts[(i + 1) % f.pts.len()]);
                if same(a, b) {
                    continue;
                }
                if !out
                    .iter()
                    .any(|e| (same(e[0], a) && same(e[1], b)) || (same(e[0], b) && same(e[1], a)))
                {
                    out.push([a, b]);
                }
            }
        }
        out
    }

    /// Porțiunea [t0, t1] din segmentul `a`–`b` acoperită de corp pentru un privitor aflat în
    /// direcția `w` (`None` = nu acoperă nimic). Atingerile (fețe lipite) nu acoperă.
    pub fn shadow(&self, a: V3, b: V3, w: V3) -> Option<(f64, f64)> {
        const TOL: f64 = 2e-4; // m
        let e = sub3(b, a);
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        // semiplanele k·t ≤ r
        let mut half = |k: f64, r: f64| {
            if k.abs() < 1e-12 {
                if r < 0.0 {
                    t0 = 2.0; // imposibil
                }
            } else if k > 0.0 {
                t1 = t1.min(r / k);
            } else {
                t0 = t0.max(r / k);
            }
        };
        // s = distanța spre privitor: limitele de jos și de sus, funcții liniare de t (p + q·t)
        let mut lo: Vec<P> = vec![(TOL, 0.0)];
        let mut hi: Vec<P> = Vec::new();
        for f in &self.faces {
            let (ka, kb) = (dot3(f.n, e), dot3(f.n, w));
            let r = f.c - TOL - dot3(f.n, a);
            if kb.abs() < 1e-9 {
                half(ka, r);
            } else if kb > 0.0 {
                hi.push((r / kb, -ka / kb));
            } else {
                lo.push((r / kb, -ka / kb));
            }
        }
        for l in &lo {
            for h in &hi {
                half(l.1 - h.1, h.0 - l.0);
            }
        }
        (t1 - t0 > 1e-9).then_some((t0, t1))
    }
}

type P = (f64, f64);

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use wc_takeoff::CutPlane;

    pub fn bar(o: V3, x: V3, y: V3, l: f64) -> Part {
        Part {
            name: "b".into(),
            group: "Grinzi".into(),
            material: "C24".into(),
            b: 100.0,
            h: 200.0,
            length: l,
            angles: String::new(),
            o,
            x,
            y,
            z: cross3(x, y),
            cuts: vec![],
            holes: vec![],
            notches: vec![],
        }
    }

    #[test]
    fn mitre_cut_removes_half_wedge() {
        let mut p = bar([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0);
        assert!((Solid::from_part(&p).volume() - 0.04).abs() < 1e-12);
        // capăt la 45° pe înălțimea de 200: se pierde 0,2·0,2/2·0,1
        let s = 0.5f64.sqrt();
        p.cuts.push(CutPlane {
            n: [s, 0.0, s],
            q: [0.0, 0.0, 0.1],
        });
        let c = Solid::from_part(&p);
        assert!((c.volume() - 0.038).abs() < 1e-9, "{}", c.volume());
        assert_eq!(c.faces.len(), 6);
        assert_eq!(c.edges().len(), 12);
    }

    #[test]
    fn beam_above_hides_middle_of_lower_edge() {
        let low = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0]];
        let top = Solid::from_part(&bar(
            [2.0, -1.0, 1.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            2.0,
        ));
        let (a, b) = top.shadow(low[0], low[1], [0.0, 0.0, 1.0]).unwrap();
        assert!((a * 4.0 - 1.95).abs() < 1e-3 && (b * 4.0 - 2.05).abs() < 1e-3);
        // privit de jos, grinda e în spate
        assert!(top.shadow(low[0], low[1], [0.0, 0.0, -1.0]).is_none());
    }
}
