//! Desenul de execuție al unei piese: vederea laterală și cea de sus, cu capetele tăiate, găurile
//! și crestăturile cotate de la capătul piesei.

use wc_common::geom::{dot3, sub3, P2};
use wc_takeoff::{HoleAxis, Part, PartHole};

use crate::dxf::Detail;
use crate::solid::Solid;
use crate::view::chain;
use crate::{text_width, Entity, Layer};

/// Lățimea pe hârtie în care trebuie să încapă o piesă [mm]
const WIDTH: f64 = 170.0;
/// La fel, pentru piesele cu crestături, care se desenează singure pe rând
const WIDE: f64 = 300.0;
const SCALES: [f64; 6] = [2.0, 5.0, 10.0, 20.0, 25.0, 50.0];
const TXT: f64 = 2.2;

struct Sketch {
    s: f64,
    e: Vec<Entity>,
}

impl Sketch {
    fn line(&mut self, a: P2, b: P2, l: Layer) {
        self.e.push(Entity::Line { a, b, l });
    }
    fn text(&mut self, p: P2, s: impl Into<String>, anchor: f64, angle: f64, l: Layer, h: f64) {
        self.e.push(Entity::Text {
            p,
            h: h * self.s,
            s: s.into(),
            anchor,
            angle,
            l,
        });
    }
    /// Cotă orizontală între x-urile `a` și `b`, cu linia la `y` și liniile ajutătoare din `from`
    fn hdim(&mut self, a: f64, b: f64, y: f64, from: f64, label: &str, raised: bool) {
        let g = self.s;
        let dir = if y < from { -1.0 } else { 1.0 };
        self.line([a, y], [b, y], Layer::Cote);
        for x in [a, b] {
            self.line([x, from + dir * g], [x, y + dir * 1.3 * g], Layer::Cote);
            self.line(
                [x - 0.8 * g, y - 0.8 * g],
                [x + 0.8 * g, y + 0.8 * g],
                Layer::Cote,
            );
        }
        let up = if raised { 3.6 } else { 0.8 };
        self.text(
            [(a + b) / 2.0, y + up * g],
            label,
            0.5,
            0.0,
            Layer::Cote,
            TXT,
        );
    }
    fn vdim(&mut self, a: f64, b: f64, x: f64, from: f64, label: &str) {
        let g = self.s;
        let dir = if x < from { -1.0 } else { 1.0 };
        self.line([x, a], [x, b], Layer::Cote);
        for y in [a, b] {
            self.line([from + dir * g, y], [x + dir * 1.3 * g, y], Layer::Cote);
            self.line(
                [x - 0.8 * g, y - 0.8 * g],
                [x + 0.8 * g, y + 0.8 * g],
                Layer::Cote,
            );
        }
        self.text(
            [x - 0.8 * g, (a + b) / 2.0],
            label,
            0.5,
            90.0,
            Layer::Cote,
            TXT,
        );
    }
    /// Lanț de cote pe orizontală; textele care nu încap urcă pe al doilea rând
    fn hchain(&mut self, xs: &[f64], y: f64, from: f64) {
        let mut raised = false;
        for (a, b, label) in chain(xs) {
            let narrow = text_width(&label, TXT * self.s) > b - a;
            raised = narrow && !raised;
            self.hdim(a, b, y, from, &label, raised);
        }
    }
}

/// Părțile din segmentul a–b rămase în afara unui contur convex (crestătura), ca parametri t
fn outside(a: P2, b: P2, poly: &[P2]) -> Vec<(f64, f64)> {
    let n = poly.len();
    if n < 3 {
        return vec![(0.0, 1.0)];
    }
    let area: f64 = (0..n)
        .map(|i| {
            let (p, q) = (poly[i], poly[(i + 1) % n]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    let sg = if area >= 0.0 { 1.0 } else { -1.0 };
    // înăuntru (sau pe margine, la jumătate de milimetru) pe intervalul [t0, t1]
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let e = [q[0] - p[0], q[1] - p[1]];
        let len = e[0].hypot(e[1]).max(1e-9);
        let side = |r: P2| sg * (e[0] * (r[1] - p[1]) - e[1] * (r[0] - p[0])) / len + 0.5;
        let (da, db) = (side(a), side(b));
        if da < 0.0 && db < 0.0 {
            return vec![(0.0, 1.0)];
        }
        if da < 0.0 {
            t0 = t0.max(da / (da - db));
        } else if db < 0.0 {
            t1 = t1.min(da / (da - db));
        }
    }
    if t1 - t0 < 1e-6 {
        return vec![(0.0, 1.0)];
    }
    let mut out = Vec::new();
    if t0 > 1e-6 {
        out.push((0.0, t0));
    }
    if t1 < 1.0 - 1e-6 {
        out.push((t1, 1.0));
    }
    out
}

/// Desenul unei piese, cu titlul ei (marca, secțiunea, lungimea, bucățile).
pub fn piece(p: &Part, mark: &str, count: u32) -> Detail {
    let solid = Solid::from_part(p);
    // în axele piesei, în mm
    let local = |q: [f64; 3]| {
        let d = sub3(q, p.o);
        [
            dot3(d, p.x) * 1000.0,
            dot3(d, p.y) * 1000.0,
            dot3(d, p.z) * 1000.0,
        ]
    };
    let edges: Vec<[[f64; 3]; 2]> = solid
        .edges()
        .iter()
        .map(|e| [local(e[0]), local(e[1])])
        .collect();
    let pts: Vec<[f64; 3]> = edges.iter().flatten().copied().collect();
    let (x0, x1) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
    let len = (x1 - x0).max(1.0);
    let s = SCALES
        .into_iter()
        .find(|s| len / s <= if p.notches.is_empty() { WIDTH } else { WIDE })
        .unwrap_or(50.0);
    let mut k = Sketch { s, e: Vec::new() };
    let g = s;
    let (hb, hh) = (p.b / 2.0, p.h / 2.0);
    // vederea laterală (x–z) sus, cea de sus (x–y) dedesubt
    // capetele pe muchia de sus și pe cea de jos a vederii laterale
    let edge = |z: f64| {
        pts.iter()
            .filter(|q| (q[2] - z).abs() < 0.5)
            .fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])))
    };
    let (up, low) = (edge(hh), edge(-hh));
    let skew = |e: (f64, f64)| e.0 < e.1 && ((e.0 - x0).abs() > 1.0 || (e.1 - x1).abs() > 1.0);
    let notched = !p.notches.is_empty();
    // rândurile de cote de sub vederea laterală, apoi notele crestăturilor
    let below = 1.0 + f64::from(u8::from(notched)) + f64::from(u8::from(skew(low)));
    let gap = (7.0 * below + if notched { 5.0 } else { 0.0 } + 12.0) * g;
    let top_at = -(hh + gap + hb);
    let notches: Vec<Vec<P2>> = p.notches.iter().map(|n| n.outline.clone()).collect();
    let mut seen: Vec<[P2; 2]> = Vec::new();
    for (view, dy, cut) in [(2usize, 0.0, true), (1usize, top_at, false)] {
        for e in &edges {
            let (a, b) = ([e[0][0], e[0][view]], [e[1][0], e[1][view]]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) < 0.5 {
                continue;
            }
            let mut parts = vec![(0.0, 1.0)];
            if cut {
                for n in &notches {
                    parts = parts
                        .iter()
                        .flat_map(|&(t0, t1)| {
                            let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                            outside(at(t0), at(t1), n)
                                .into_iter()
                                .map(move |(u0, u1)| (t0 + (t1 - t0) * u0, t0 + (t1 - t0) * u1))
                        })
                        .collect();
                }
            }
            for (t0, t1) in parts {
                let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t + dy];
                let seg = [at(t0), at(t1)];
                let same = |q: &[P2; 2]| {
                    let n = |u: P2, v: P2| (u[0] - v[0]).abs() < 0.3 && (u[1] - v[1]).abs() < 0.3;
                    (n(q[0], seg[0]) && n(q[1], seg[1])) || (n(q[0], seg[1]) && n(q[1], seg[0]))
                };
                if !seen.iter().any(same) {
                    seen.push(seg);
                    k.line(seg[0], seg[1], Layer::Lemn);
                }
            }
        }
    }
    // crestăturile: muchiile din interiorul piesei
    for n in &notches {
        for i in 0..n.len() {
            let (a, b) = (n[i], n[(i + 1) % n.len()]);
            let inside = |q: P2| q[1].abs() < hh - 0.5;
            if !(inside(a) || inside(b) || (a[1] - b[1]).abs() > 1.0) {
                continue;
            }
            // doar partea din lungimea piesei
            let at = |x: f64| {
                let t = if (b[0] - a[0]).abs() < 1e-9 {
                    0.0
                } else {
                    (x - a[0]) / (b[0] - a[0])
                };
                [x, a[1] + (b[1] - a[1]) * t]
            };
            let fit = |q: P2| {
                if q[0] < x0 {
                    at(x0)
                } else if q[0] > x1 {
                    at(x1)
                } else {
                    q
                }
            };
            if a[0].max(b[0]) >= x0 && a[0].min(b[0]) <= x1 {
                k.line(fit(a), fit(b), Layer::Lemn);
            }
        }
    }
    k.line([x0 - 4.0 * g, 0.0], [x1 + 4.0 * g, 0.0], Layer::Axe);
    k.line([x0 - 4.0 * g, top_at], [x1 + 4.0 * g, top_at], Layer::Axe);

    // sus: muchia de sus, dacă e mai scurtă decât piesa
    if skew(up) {
        k.hchain(&ends(x0, up, x1), hh + 6.0 * g, hh);
    }
    // jos: crestăturile, muchia de jos și lungimea întreagă
    let mut y = -hh - 6.0 * g;
    // fiecare crestătură: de unde până unde ține pe fața piesei
    let span = |n: &Vec<P2>| {
        let (a, b) = n
            .iter()
            .fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
        (a.clamp(x0, x1), b.clamp(x0, x1))
    };
    let mut marks: Vec<f64> = notches
        .iter()
        .flat_map(|n| {
            let (a, b) = span(n);
            [a, b]
        })
        .filter(|x| x - x0 > 2.0 && x1 - x > 2.0)
        .collect();
    if notched {
        marks.extend([x0, x1]);
        k.hchain(&sorted(marks), y, -hh);
        y -= 7.0 * g;
    }
    if skew(low) {
        k.hchain(&ends(x0, low, x1), y, -hh);
        y -= 7.0 * g;
    }
    k.hdim(x0, x1, y, -hh, &format!("{len:.0}"), false);
    k.vdim(-hh, hh, x0 - 6.0 * g, x0, &format!("{:.0}", p.h));
    k.vdim(
        top_at - hb,
        top_at + hb,
        x0 - 6.0 * g,
        x0,
        &format!("{:.0}", p.b),
    );
    // nota fiecărei crestături, sub cote, în dreptul ei
    for n in &p.notches {
        let (a, b) = span(&n.outline);
        let left = (a + b) / 2.0 < (x0 + x1) / 2.0;
        k.text(
            [if left { a } else { b }, y - 5.0 * g],
            &n.note,
            if left { 0.0 } else { 1.0 },
            0.0,
            Layer::Cote,
            TXT,
        );
    }

    // găurile: în vederea din care se dau, cu cotele de la capătul din stânga
    for (axis, dy, half) in [(HoleAxis::Y, 0.0, hh), (HoleAxis::Z, top_at, hb)] {
        let hs: Vec<&PartHole> = p.holes.iter().filter(|h| h.axis == axis).collect();
        if hs.is_empty() {
            continue;
        }
        let across = |h: &PartHole| if axis == HoleAxis::Y { h.z } else { h.y };
        for h in &hs {
            let c = [h.x, across(h) + dy];
            let r = h.d / 2.0;
            k.e.push(Entity::Circle {
                c,
                r,
                l: Layer::Metal,
            });
            k.line([c[0] - 1.6 * r, c[1]], [c[0] + 1.6 * r, c[1]], Layer::Metal);
            k.line([c[0], c[1] - 1.6 * r], [c[0], c[1] + 1.6 * r], Layer::Metal);
        }
        let mut xs: Vec<f64> = hs.iter().map(|h| h.x).collect();
        xs.extend([x0, x1]);
        // în vederea de sus cotele stau sub ea, în cea laterală deasupra
        let at = if axis == HoleAxis::Y {
            hh + if skew(up) { 13.0 } else { 6.0 } * g
        } else {
            dy - half - 6.0 * g
        };
        k.hchain(
            &sorted(xs),
            at,
            dy + if axis == HoleAxis::Y { half } else { -half },
        );
        // de-a latul, la prima gaură: margine, rânduri, margine
        let mut zs: Vec<f64> = hs.iter().map(|h| across(h)).collect();
        zs.extend([-half, half]);
        let zs = sorted(zs);
        let xd = x1 + 6.0 * g;
        for w in zs.windows(2) {
            k.line([xd, w[0] + dy], [xd, w[1] + dy], Layer::Cote);
            for z in w {
                k.line(
                    [xd - 0.8 * g, z + dy - 0.8 * g],
                    [xd + 0.8 * g, z + dy + 0.8 * g],
                    Layer::Cote,
                );
            }
            k.text(
                [xd + 1.2 * g, (w[0] + w[1]) / 2.0 + dy - 0.9 * g],
                format!("{:.0}", w[1] - w[0]),
                0.0,
                0.0,
                Layer::Cote,
                TXT,
            );
        }
        let ds = sorted(hs.iter().map(|h| h.d).collect());
        let d: Vec<String> = ds.iter().map(|d| format!("Ø{d:.0}")).collect();
        k.text(
            [x1 + 6.0 * g, dy + half + 2.0 * g],
            format!("{} găuri {}", hs.len(), d.join(", ")),
            0.0,
            0.0,
            Layer::Metal,
            TXT,
        );
    }
    let side_holes = p.holes.iter().any(|h| h.axis == HoleAxis::Y);
    let above = f64::from(u8::from(skew(up))) + f64::from(u8::from(side_holes));
    k.text(
        [x0, hh + (above * 7.0 + 4.0) * g],
        "Vedere laterală",
        0.0,
        0.0,
        Layer::Texte,
        TXT,
    );
    k.text(
        [x0, top_at + hb + 3.0 * g],
        "Vedere de sus",
        0.0,
        0.0,
        Layer::Texte,
        TXT,
    );

    // în mm pe hârtie, cu colțul din stânga jos în origine
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    let mut grow = |q: P2| {
        for i in 0..2 {
            lo[i] = lo[i].min(q[i]);
            hi[i] = hi[i].max(q[i]);
        }
    };
    for e in &k.e {
        match e {
            Entity::Line { a, b, .. } => {
                grow(*a);
                grow(*b);
            }
            Entity::Circle { c, r, .. } => {
                grow([c[0] - r, c[1] - r]);
                grow([c[0] + r, c[1] + r]);
            }
            Entity::Text {
                p, h, s, anchor, ..
            } => {
                let w = text_width(s, *h);
                grow([p[0] - w * anchor, p[1] - 0.3 * h]);
                grow([p[0] + w * (1.0 - anchor), p[1] + h]);
            }
            Entity::Logo { .. } => {}
        }
    }
    let entities =
        k.e.iter()
            .map(|e| e.placed(1.0 / s, [-lo[0] / s, -lo[1] / s]))
            .collect();
    let cuts = if p.angles.is_empty() {
        String::new()
    } else {
        format!(" · {}", p.angles)
    };
    Detail {
        title: format!(
            "{mark} · {} · {:.0}×{:.0} {} · L = {len:.0} mm · {count} buc.{cuts}",
            p.group, p.b, p.h, p.material
        ),
        w: (hi[0] - lo[0]) / s,
        h: (hi[1] - lo[1]) / s,
        real: s,
        entities,
    }
}

fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    v
}

/// Capetele piesei și ale unei muchii, ca poziții de cotat
fn ends(x0: f64, e: (f64, f64), x1: f64) -> Vec<f64> {
    sorted(vec![x0, e.0, e.1, x1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::tests::bar;
    use wc_takeoff::{CutPlane, PartNotch};

    fn texts(d: &Detail) -> Vec<&str> {
        d.entities
            .iter()
            .filter_map(|e| match e {
                Entity::Text { s, .. } => Some(s.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn mitred_piece_has_both_edge_lengths() {
        // grindă 100×200 de 2 m, tăiată la 45° la capătul din dreapta
        let mut p = bar([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0);
        let r = std::f64::consts::FRAC_1_SQRT_2;
        p.cuts.push(CutPlane {
            n: [-r, 0.0, -r],
            q: [2.0, 0.0, -0.1],
        });
        let d = piece(&p, "L1", 4);
        let t = texts(&d);
        assert!(d.title.contains("L1") && d.title.contains("4 buc."));
        // lungimea întreagă și muchia de sus, mai scurtă cu înălțimea secțiunii
        assert!(t.contains(&"2000") && t.contains(&"1800"), "{t:?}");
        assert!(d.w <= WIDTH + 40.0);
    }

    #[test]
    fn holes_and_notches_are_dimensioned_from_the_left_end() {
        let mut p = bar([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 3.0);
        for x in [100.0, 200.0] {
            p.holes.push(PartHole {
                x,
                y: 0.0,
                z: 40.0,
                axis: HoleAxis::Y,
                d: 13.0,
            });
        }
        p.notches.push(PartNotch {
            outline: vec![[1500.0, -100.0], [1560.0, -100.0], [1560.0, -65.0]],
            note: "crestătură 30".into(),
        });
        let d = piece(&p, "L2", 1);
        let t = texts(&d);
        for want in [
            "100",
            "2800",
            "1500",
            "60",
            "1440",
            "crestătură 30",
            "2 găuri Ø13",
        ] {
            assert!(t.contains(&want), "{want}: {t:?}");
        }
        // marginile de-a latul: 140 sub gaură, 60 deasupra
        assert!(t.contains(&"140"));
        // muchia de jos e întreruptă în dreptul crestăturii: întregi rămân cea de sus și cele
        // două din vederea de sus
        let whole = d
            .entities
            .iter()
            .filter(|e| {
                matches!(e, Entity::Line { a, b, l: Layer::Lemn }
                    if (a[1] - b[1]).abs() < 1e-6 && (a[0] - b[0]).abs() * d.real > 2900.0)
            })
            .count();
        assert_eq!(whole, 3);
    }

    #[test]
    fn segment_outside_a_notch() {
        let tri = [[10.0, 0.0], [20.0, 0.0], [20.0, 5.0]];
        let o = outside([0.0, 0.0], [30.0, 0.0], &tri);
        assert_eq!(o.len(), 2);
        assert!((o[0].1 - 0.32).abs() < 0.04 && (o[1].0 - 0.68).abs() < 0.04);
        assert_eq!(outside([0.0, 9.0], [30.0, 9.0], &tri), vec![(0.0, 1.0)]);
    }
}
