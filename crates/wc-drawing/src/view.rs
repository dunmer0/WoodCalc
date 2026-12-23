//! O vedere ortogonală a pieselor: linii vizibile, cote pe axe, mărci.

use serde::{Deserialize, Serialize};
use wc_common::geom::{cross3, dot3, unit3, P2, V3};
use wc_takeoff::{takeoff::Marks, ExportModel, Part, Source};

use crate::solid::Solid;
use crate::{text_width, Entity, Layer};

/// Ce se desenează: sursele, axele vederii (`u` spre dreapta, `v` în sus) și secțiunea.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewSpec {
    pub title: String,
    /// Id-urile surselor
    pub sources: Vec<String>,
    pub u: V3,
    pub v: V3,
    /// Secțiune: se văd doar punctele cu w ≤ `cut` (w = u × v, spre privitor) [m]
    #[serde(default)]
    pub cut: Option<f64>,
    /// Cote (fals la axonometrii)
    #[serde(default = "yes")]
    pub dims: bool,
}

fn yes() -> bool {
    true
}

/// Vederea în mm reali (scara 1:1), cu originea în colțul din stânga jos al pieselor.
#[derive(Debug, Clone)]
pub struct View {
    pub title: String,
    pub lines: Vec<[P2; 2]>,
    /// Marca, mijlocul piesei vizibile, unghiul piesei în vedere [°] și lungimea ei vizibilă
    pub labels: Vec<(String, P2, f64, f64)>,
    /// Numele surselor (pereții, în plan): mijlocul și unghiul [°]
    pub names: Vec<(String, P2, f64)>,
    pub size: P2,
    /// Pozițiile cotate, pe orizontală și pe verticală [mm]
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
}

/// Înălțimea numelor de pereți pe plan [mm]
const NAME: f64 = 3.5;

struct Item<'a> {
    source: &'a Source,
    part: &'a Part,
    solid: Solid,
    /// Conturul în plan: min și max pe u, v, și maximul pe w
    lo: P2,
    hi: P2,
    w1: f64,
}

pub fn build(m: &ExportModel, marks: &Marks, spec: &ViewSpec) -> View {
    let u = unit3(spec.u, [1.0, 0.0, 0.0]);
    let v = unit3(spec.v, [0.0, 0.0, 1.0]);
    let w = cross3(u, v);
    let items: Vec<Item> = m
        .sources
        .iter()
        .filter(|s| spec.sources.contains(&s.id))
        .flat_map(|s| s.parts.iter().map(move |p| (s, p)))
        .filter_map(|(source, part)| {
            let mut solid = Solid::from_part(part);
            if let Some(c) = spec.cut {
                solid = solid.clip(w, c);
            }
            if solid.is_empty() {
                return None;
            }
            let (mut lo, mut hi, mut w1) = ([f64::MAX; 2], [f64::MIN; 2], f64::MIN);
            for p in solid.points() {
                let q = [dot3(p, u), dot3(p, v)];
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
                w1 = w1.max(dot3(p, w));
            }
            Some(Item {
                source,
                part,
                solid,
                lo,
                hi,
                w1,
            })
        })
        .collect();
    let lo = items
        .iter()
        .fold([f64::MAX; 2], |a, i| [a[0].min(i.lo[0]), a[1].min(i.lo[1])]);
    let hi = items
        .iter()
        .fold([f64::MIN; 2], |a, i| [a[0].max(i.hi[0]), a[1].max(i.hi[1])]);
    if items.is_empty() {
        return View {
            title: spec.title.clone(),
            lines: vec![],
            labels: vec![],
            names: vec![],
            size: [0.0; 2],
            xs: vec![],
            ys: vec![],
        };
    }
    let to = |p: V3| [(dot3(p, u) - lo[0]) * 1000.0, (dot3(p, v) - lo[1]) * 1000.0];

    let mut lines: Vec<[P2; 2]> = Vec::new();
    let mut labels = Vec::new();
    for it in &items {
        let mut best: (f64, P2, f64) = (0.0, [0.0; 2], 0.0);
        for [a, b] in it.solid.edges() {
            let (pa, pb) = (to(a), to(b));
            let len = (pb[0] - pa[0]).hypot(pb[1] - pa[1]);
            if len < 0.5 {
                continue; // muchie văzută din capăt
            }
            let mut hidden: Vec<(f64, f64)> = Vec::new();
            let wmin = dot3(a, w).min(dot3(b, w));
            let (ea, eb) = ([dot3(a, u), dot3(a, v)], [dot3(b, u), dot3(b, v)]);
            for o in &items {
                if o.w1 <= wmin + 1e-4
                    || (0..2).any(|k| {
                        o.hi[k] <= ea[k].min(eb[k]) - 1e-6 || o.lo[k] >= ea[k].max(eb[k]) + 1e-6
                    })
                {
                    continue;
                }
                hidden.extend(o.solid.shadow(a, b, w));
            }
            for (t0, t1) in visible(hidden) {
                if (t1 - t0) * len < 0.5 {
                    continue;
                }
                let at = |t: f64| [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
                let seg = [at(t0), at(t1)];
                if !lines.iter().rev().take(400).any(|s| same_seg(s, &seg)) {
                    lines.push(seg);
                }
                let l = (t1 - t0) * len;
                if l > best.0 {
                    let mid = at((t0 + t1) / 2.0);
                    best = (l, mid, (pb[1] - pa[1]).atan2(pb[0] - pa[0]).to_degrees());
                }
            }
        }
        if best.0 > 0.0 {
            // de pe muchie spre axa piesei
            let ang = best.2.to_radians();
            let c = [
                ((it.lo[0] + it.hi[0]) / 2.0 - lo[0]) * 1000.0,
                ((it.lo[1] + it.hi[1]) / 2.0 - lo[1]) * 1000.0,
            ];
            let off = (c[0] - best.1[0]) * -ang.sin() + (c[1] - best.1[1]) * ang.cos();
            let p = [best.1[0] - ang.sin() * off, best.1[1] + ang.cos() * off];
            let mut a = best.2;
            if a > 90.0 + 1e-6 {
                a -= 180.0;
            } else if a <= -90.0 + 1e-6 {
                a += 180.0;
            }
            labels.push((marks.of(it.part), p, a, best.0));
        }
    }

    // în secțiune (planul), numele fiecărei surse la mijlocul ei
    let mut names = Vec::new();
    if spec.cut.is_some() {
        for g in items.chunk_by(|a, b| std::ptr::eq(a.source, b.source)) {
            let mid = |k: usize| {
                let a = g.iter().map(|i| i.lo[k]).fold(f64::MAX, f64::min);
                let b = g.iter().map(|i| i.hi[k]).fold(f64::MIN, f64::max);
                ((a + b) / 2.0 - lo[k]) * 1000.0
            };
            let along = |p: &Part| dot3(p.x, u).hypot(dot3(p.x, v)) * p.length;
            let long = g
                .iter()
                .map(|i| i.part)
                .max_by(|a, b| along(a).total_cmp(&along(b)))
                .expect("grupa are piese");
            let mut a = dot3(long.x, v).atan2(dot3(long.x, u)).to_degrees();
            if a > 90.0 + 1e-6 {
                a -= 180.0;
            } else if a <= -90.0 + 1e-6 {
                a += 180.0;
            }
            // „Parter · P1” → „P1”: nivelul e în titlul planșei
            let name = g[0].source.name.rsplit(" · ").next().unwrap_or_default();
            names.push((name.to_string(), [mid(0), mid(1)], a));
        }
    }

    // cotele: axele pieselor paralele cu cealaltă direcție sau văzute din capăt
    let axis_positions = |k: usize| {
        let (d, other) = if k == 0 { (u, v) } else { (v, u) };
        let mut ps: Vec<f64> = items
            .iter()
            .filter(|i| {
                dot3(i.part.x, d).abs() < 0.02
                    && (dot3(i.part.x, other).abs() > 0.5 || dot3(i.part.x, w).abs() > 0.98)
            })
            .map(|i| ((i.lo[k] + i.hi[k]) / 2.0 - lo[k]) * 1000.0)
            .collect();
        ps.sort_by(f64::total_cmp);
        ps.dedup_by(|a, b| (*a - *b).abs() < 5.0);
        ps
    };
    let (xs, ys) = if spec.dims {
        (axis_positions(0), axis_positions(1))
    } else {
        (vec![], vec![])
    };
    View {
        title: spec.title.clone(),
        lines,
        labels,
        names,
        size: [(hi[0] - lo[0]) * 1000.0, (hi[1] - lo[1]) * 1000.0],
        xs,
        ys,
    }
}

fn same_seg(a: &[P2; 2], b: &[P2; 2]) -> bool {
    let n = |p: P2, q: P2| (p[0] - q[0]).abs() < 0.5 && (p[1] - q[1]).abs() < 0.5;
    (n(a[0], b[0]) && n(a[1], b[1])) || (n(a[0], b[1]) && n(a[1], b[0]))
}

/// Complementul intervalelor ascunse în [0, 1]
fn visible(mut hidden: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut t = 0.0;
    for (a, b) in hidden {
        if a > t {
            out.push((t, a));
        }
        t = f64::max(t, b);
    }
    if t < 1.0 {
        out.push((t, 1.0));
    }
    out
}

/// Cote grupate: pașii egali consecutivi (cel puțin 3) devin „n×pas=total”.
pub fn chain(ps: &[f64]) -> Vec<(f64, f64, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < ps.len() {
        let d = ps[i + 1] - ps[i];
        let mut j = i + 1;
        while j + 1 < ps.len() && (ps[j + 1] - ps[j] - d).abs() < 3.0 {
            j += 1;
        }
        let n = j - i;
        if n >= 3 {
            let total = ps[j] - ps[i];
            out.push((
                ps[i],
                ps[j],
                format!("{n}×{:.0}={:.0}", total / n as f64, total),
            ));
            i = j;
        } else {
            out.push((ps[i], ps[i + 1], format!("{d:.0}")));
            i += 1;
        }
    }
    out
}

/// Spațiul din stânga și de jos pentru cote, și de sus pentru titlu [mm pe hârtie]
pub const DIM_ROOM: f64 = 20.0;
pub const TITLE_ROOM: f64 = 10.0;
const TXT: f64 = 2.5;

impl View {
    /// Dimensiunea pe hârtie la scara 1:`s`, cu cote și titlu
    pub fn paper_size(&self, s: f64) -> P2 {
        [
            self.size[0] / s + DIM_ROOM + 6.0,
            self.size[1] / s + DIM_ROOM + TITLE_ROOM,
        ]
    }

    /// Entitățile pe hârtie la scara 1:`s`, cu colțul din stânga jos în `at`
    pub fn entities(&self, s: f64, at: P2) -> Vec<Entity> {
        let o = [at[0] + DIM_ROOM, at[1] + DIM_ROOM];
        let p = |q: P2| [o[0] + q[0] / s, o[1] + q[1] / s];
        let mut out: Vec<Entity> = self
            .lines
            .iter()
            .map(|l| Entity::Line {
                a: p(l[0]),
                b: p(l[1]),
                l: Layer::Lemn,
            })
            .collect();
        let (wd, hg) = (self.size[0] / s, self.size[1] / s);
        if self.xs.len() + self.ys.len() > 0 {
            let full = |ps: &[f64], end: f64| {
                let mut q = ps.to_vec();
                if q.first().is_none_or(|x| *x > 5.0) {
                    q.insert(0, 0.0);
                }
                if q.last().is_none_or(|x| *x < end - 5.0) {
                    q.push(end);
                }
                q
            };
            for (k, ps, end) in [(0, &self.xs, self.size[0]), (1, &self.ys, self.size[1])] {
                let c = chain(&full(ps, end));
                if c.len() > 1 && c.len() <= 40 {
                    dims(&mut out, k, &c, s, o, 6.0);
                }
                dims(&mut out, k, &[(0.0, end, format!("{end:.0}"))], s, o, 14.0);
            }
        }
        // numele stă lângă perete, spre interiorul planului
        for (name, q, ang) in &self.names {
            let r = ang.to_radians();
            let n = [-r.sin(), r.cos()];
            let inside = (self.size[0] / 2.0 - q[0]) * n[0] + (self.size[1] / 2.0 - q[1]) * n[1];
            // rândul se scrie de la linia de bază în sus
            let off = if inside < -1.0 { -4.0 - NAME } else { 4.0 };
            let c = p(*q);
            out.push(Entity::Text {
                p: [c[0] + n[0] * off, c[1] + n[1] * off],
                h: NAME,
                s: name.clone(),
                anchor: 0.5,
                angle: *ang,
                l: Layer::Texte,
            });
        }
        // mărcile: fără suprapuneri, dar fiecare marcă măcar o dată dacă încape
        let mut placed: Vec<[f64; 4]> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        let mut order: Vec<&(String, P2, f64, f64)> = self.labels.iter().collect();
        order.sort_by(|a, b| b.3.total_cmp(&a.3));
        for first in [true, false] {
            for (mark, q, ang, len) in &order {
                if seen.contains(&mark.as_str()) == first || (!first && len / s < 14.0) {
                    continue;
                }
                let c = p(*q);
                let half = text_width(mark, TXT) / 2.0 + 0.6;
                let r = ang.to_radians();
                let (ex, ey) = (
                    half * r.cos().abs() + TXT * 0.7 * r.sin().abs(),
                    half * r.sin().abs() + TXT * 0.7 * r.cos().abs(),
                );
                let b = [c[0] - ex, c[1] - ey, c[0] + ex, c[1] + ey];
                if placed
                    .iter()
                    .any(|a| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3])
                {
                    continue;
                }
                placed.push(b);
                if first {
                    seen.push(mark);
                }
                out.push(Entity::Text {
                    p: [c[0] + r.sin() * TXT * 0.36, c[1] - r.cos() * TXT * 0.36],
                    h: TXT,
                    s: mark.clone(),
                    anchor: 0.5,
                    angle: *ang,
                    l: Layer::Marci,
                });
            }
        }
        out.push(Entity::Text {
            p: [o[0] + wd / 2.0, o[1] + hg + 4.0],
            h: 3.5,
            s: format!("{} · 1:{s:.0}", self.title),
            anchor: 0.5,
            angle: 0.0,
            l: Layer::Texte,
        });
        out
    }
}

/// O linie de cotă pe orizontală (`k` = 0, sub desen) sau pe verticală (`k` = 1, în stânga)
fn dims(out: &mut Vec<Entity>, k: usize, c: &[(f64, f64, String)], s: f64, o: P2, off: f64) {
    let at = |t: f64, d: f64| -> P2 {
        if k == 0 {
            [o[0] + t / s, o[1] - d]
        } else {
            [o[0] - d, o[1] + t / s]
        }
    };
    let line = |out: &mut Vec<Entity>, a: P2, b: P2| {
        out.push(Entity::Line {
            a,
            b,
            l: Layer::Cote,
        })
    };
    if let (Some(a), Some(b)) = (c.first(), c.last()) {
        line(out, at(a.0, off), at(b.1, off));
    }
    let tick = |out: &mut Vec<Entity>, t: f64| {
        let q = at(t, off);
        line(out, at(t, 2.0), at(t, off + 1.5));
        line(out, [q[0] - 0.9, q[1] - 0.9], [q[0] + 0.9, q[1] + 0.9]);
    };
    let mut raised = false;
    for (i, (a, b, txt)) in c.iter().enumerate() {
        if i == 0 {
            tick(out, *a);
        }
        tick(out, *b);
        // textul care nu încape între repere se ridică pe al doilea rând
        let h = 2.2;
        let narrow = text_width(txt, h) > (b - a) / s;
        let up = narrow && !raised;
        raised = up;
        let d = if up { off - 3.4 } else { off - 0.8 };
        if narrow && (b - a) / s < 1.6 {
            continue;
        }
        out.push(Entity::Text {
            p: at((a + b) / 2.0, d),
            h,
            s: txt.clone(),
            anchor: 0.5,
            angle: if k == 0 { 0.0 } else { 90.0 },
            l: Layer::Cote,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_steps_are_grouped() {
        let c = chain(&[0.0, 300.0, 1200.0, 2100.0, 3000.0, 3200.0]);
        let t: Vec<&str> = c.iter().map(|x| x.2.as_str()).collect();
        assert_eq!(t, ["300", "3×900=2700", "200"]);
    }

    #[test]
    fn complement() {
        assert_eq!(
            visible(vec![(0.5, 0.7), (0.0, 0.2), (0.6, 1.0)]),
            vec![(0.2, 0.5)]
        );
        assert_eq!(visible(vec![]), vec![(0.0, 1.0)]);
    }
}
