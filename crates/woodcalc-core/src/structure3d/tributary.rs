//! Suprafețele încărcate: planul suprafeței, barele care o poartă și împărțirea încărcării pe
//! ele (fâșii aferente), cu golurile și zonele de presiune.

use wc_common::geom::{add3, cross3, dot3, inside, norm3, scale3, seg_dist, sub3, unit3, V3};
use wc_frame3d::{BarLoad, BarPoint, Dir, LoadCase};
use wc_loads::snow::mu1;

use super::*;

#[derive(Debug, Clone)]
pub(crate) struct Plane {
    pub o: V3,
    pub n: V3,
    pub u: V3,
    pub v: V3,
}

impl Plane {
    pub(crate) fn to3(&self, p: [f64; 2]) -> V3 {
        add3(self.o, add3(scale3(self.u, p[0]), scale3(self.v, p[1])))
    }
    pub(crate) fn to2(&self, p: V3) -> [f64; 2] {
        let d = sub3(p, self.o);
        [dot3(d, self.u), dot3(d, self.v)]
    }
    fn dist(&self, p: V3) -> f64 {
        dot3(sub3(p, self.o), self.n)
    }
}

pub(crate) fn plane_of(pts: &[V3]) -> Option<(Plane, f64)> {
    // normala Newell
    let mut n = [0.0; 3];
    for k in 0..pts.len() {
        let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let area = 0.5 * norm3(n);
    if area < 1e-6 {
        return None;
    }
    let mut n = scale3(n, 0.5 / area);
    if n[2] < -1e-9 {
        n = scale3(n, -1.0);
    }
    let z = [0.0, 0.0, 1.0];
    let u = if n[2].abs() > 0.9999 {
        [1.0, 0.0, 0.0]
    } else {
        unit3(cross3(z, n), [1.0, 0.0, 0.0])
    };
    let v = cross3(n, u);
    let c = scale3(
        pts.iter()
            .fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]),
        1.0 / pts.len() as f64,
    );
    Some((Plane { o: c, n, u, v }, area))
}

/// Barele din planul suprafeței care intră în contur (capetele la cel mult 2 cm de plan).
pub(crate) fn bars_in_surface(inp: &Structure3dInput, pl: &Plane, poly: &[[f64; 2]]) -> Vec<usize> {
    let mut out = Vec::new();
    for (k, b) in inp.bars.iter().enumerate() {
        let (pi, pj) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
        if pl.dist(pi).abs() > 0.02 || pl.dist(pj).abs() > 0.02 {
            continue;
        }
        let (a, c) = (pl.to2(pi), pl.to2(pj));
        // în contur sau pe marginea lui: un punct de pe bară la cel mult 2 cm de contur
        let on = (0..=10).any(|s| {
            let t = s as f64 / 10.0;
            let p = [a[0] + t * (c[0] - a[0]), a[1] + t * (c[1] - a[1])];
            inside(poly, p)
                || (0..poly.len())
                    .any(|e| seg_dist(p, poly[e], poly[(e + 1) % poly.len()]).0 < 0.02)
        });
        // o bară doar atinsă într-un colț nu contează: cere ca mijlocul să fie în contur sau pe margine
        let mid = [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0];
        let mid_ok = inside(poly, mid)
            || (0..poly.len()).any(|e| seg_dist(mid, poly[e], poly[(e + 1) % poly.len()]).0 < 0.02);
        if on && mid_ok {
            out.push(k);
        }
    }
    out
}

/// Purtătoarele implicite: grupul de bare paralele pe cele mai multe drepte distincte (cel puțin 3,
/// ca un rând de căpriori), altfel toate barele din plan.
fn auto_carriers(inp: &Structure3dInput, cands: &[usize]) -> Vec<usize> {
    let dir = |k: usize| {
        let b = &inp.bars[k];
        unit3(
            sub3(inp.nodes[b.j].v(), inp.nodes[b.i].v()),
            [1.0, 0.0, 0.0],
        )
    };
    // numărul de drepte distincte dintr-un grup de bare paralele (o grindă împărțită în mai
    // multe bare e o singură dreaptă)
    let lines = |g: &[usize]| {
        let mut reps: Vec<usize> = Vec::new();
        for &k in g {
            let p = inp.nodes[inp.bars[k].i].v();
            let same = reps.iter().any(|&r| {
                let a = inp.nodes[inp.bars[r].i].v();
                let d = dir(r);
                let w = sub3(p, a);
                norm3(sub3(w, scale3(d, dot3(w, d)))) < 0.01
            });
            if !same {
                reps.push(k);
            }
        }
        reps.len()
    };
    let mut best: Vec<usize> = Vec::new();
    let mut best_lines = 0;
    for &k in cands {
        let d = dir(k);
        let g: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|&q| dot3(dir(q), d).abs() > 0.996)
            .collect();
        let nl = lines(&g);
        if nl > best_lines {
            best_lines = nl;
            best = g;
        }
    }
    if best_lines >= 3 {
        best
    } else {
        cands.to_vec()
    }
}

/// Barele care poartă suprafețele încărcate (căpriori, grinzișoare), fără repetare.
pub fn surface_carriers(inp: &Structure3dInput) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for s in &inp.surfaces {
        if s.nodes.len() < 3 || s.nodes.iter().any(|&n| n >= inp.nodes.len()) {
            continue;
        }
        let pts: Vec<V3> = s.nodes.iter().map(|&n| inp.nodes[n].v()).collect();
        let Some((pl, _)) = plane_of(&pts) else {
            continue;
        };
        let poly: Vec<[f64; 2]> = pts.iter().map(|&p| pl.to2(p)).collect();
        let bars = match &s.carriers {
            Some(c) => c.iter().copied().filter(|&k| k < inp.bars.len()).collect(),
            None => auto_carriers(inp, &bars_in_surface(inp, &pl, &poly)),
        };
        for k in bars {
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// Barele care preiau o forță concentrată din punctul `p`: cea mai apropiată și, dacă există, cea
/// mai apropiată de partea cealaltă, cu regula pârghiei. Întoarce (bara, poziția 0…1, partea).
fn point_carriers(segs: &[([f64; 2], [f64; 2], f64)], p: [f64; 2]) -> Vec<(usize, f64, f64)> {
    let feet: Vec<(f64, f64, [f64; 2])> = segs
        .iter()
        .map(|(a, c, _)| {
            let (d, t) = seg_dist(p, *a, *c);
            let q = [
                a[0] + t * (c[0] - a[0]) - p[0],
                a[1] + t * (c[1] - a[1]) - p[1],
            ];
            (d, t, q)
        })
        .collect();
    let min = |f: &dyn Fn(usize) -> bool| {
        (0..feet.len())
            .filter(|&k| f(k))
            .min_by(|&a, &b| feet[a].0.total_cmp(&feet[b].0))
    };
    let Some(k1) = min(&|_| true) else {
        return Vec::new();
    };
    let (d1, t1, q1) = feet[k1];
    // pe o bară (sub 1 mm): toată forța pe ea
    let other = (d1 > 1e-3)
        .then(|| {
            min(&|k| {
                let (d, _, q) = feet[k];
                // opus: unghiul dintre picioarele perpendicularelor aproape de 180°
                q[0] * q1[0] + q[1] * q1[1] < -0.9 * d * d1
            })
        })
        .flatten();
    match other {
        Some(k2) => {
            let (d2, t2, _) = feet[k2];
            vec![(k1, t1, d2 / (d1 + d2)), (k2, t2, d1 / (d1 + d2))]
        }
        None => vec![(k1, t1, 1.0)],
    }
}

pub(crate) const BINS: usize = 16;

/// O celulă de arie a unei suprafețe și bara purtătoare la care merge.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cell {
    /// indicele în `carriers`
    pub k: usize,
    /// intervalul (din `BINS`) în lungul barei
    pub bin: usize,
    /// centrul celulei, în planul suprafeței
    pub p: [f64; 2],
    /// aria [m²]
    pub a: f64,
    /// partea acoperită de goluri: toate; doar cele fără fereastră
    pub open: [f64; 2],
}

/// O suprafață împărțită pe barele purtătoare.
pub(crate) struct Tributary {
    pub pl: Plane,
    pub poly: Vec<[f64; 2]>,
    pub area: f64,
    pub slope_deg: f64,
    pub carriers: Vec<usize>,
    /// lungimile purtătoarelor [m]
    pub lengths: Vec<f64>,
    pub cells: Vec<Cell>,
    /// colțul din care se măsoară golurile și zonele, dimensiunile dreptunghiului circumscris
    pub corner: [f64; 2],
    pub size: [f64; 2],
    /// dimensiunile unei celule
    pub cell: [f64; 2],
    segs: Vec<([f64; 2], [f64; 2], f64)>,
}

impl Tributary {
    /// Ce parte din celulă ia o încărcare: fără goluri, doar în zona ei. O zonă dată explicit nu se
    /// mai scade cu golurile (de ex. greutatea ferestrei); golurile cu fereastră scot doar
    /// învelitoarea.
    pub fn weight(&self, c: &Cell, ld: &ZonedLoad) -> f64 {
        match ld.zone {
            Some(z) => {
                let q = [c.p[0] - self.corner[0], c.p[1] - self.corner[1]];
                z.cover(q, self.cell)
            }
            None => 1.0 - c.open[!matches!(ld.load, SurfaceLoad::Area { .. }) as usize],
        }
    }

    /// Forța pe unitatea de lungime dată de `f` [kN/m²] pe aria `da` a intervalului `bin` al purtătoarei `k`
    pub fn push(
        &self,
        k: usize,
        bin: usize,
        total: V3,
        case: &mut LoadCase,
        drawn: &mut Vec<DrawnLoad>,
    ) {
        let dl = self.lengths[k] / BINS as f64;
        let bar = self.carriers[k];
        let (a, b) = (bin as f64 * dl, (bin + 1) as f64 * dl);
        let q = scale3(total, 1.0 / dl);
        for (c, dir) in [(0usize, Dir::X), (1, Dir::Y), (2, Dir::Z)] {
            if q[c].abs() > 1e-12 {
                case.bar_loads.push(BarLoad {
                    bar,
                    q1: q[c],
                    q2: q[c],
                    a,
                    b: Some(b),
                    dir,
                    projected: false,
                });
            }
        }
        drawn.push(DrawnLoad { bar, a, b, q });
    }
}

/// Împarte suprafața pe purtătoare: fiecare celulă merge la cea mai apropiată bară. Fără
/// purtătoare, `cells` e gol.
pub(crate) fn tributary(
    inp: &Structure3dInput,
    si: usize,
    with_cells: bool,
) -> Result<Tributary, Structure3dError> {
    let s = &inp.surfaces[si];
    let bad = |why: &str| Structure3dError::BadSurface {
        surface: si,
        why: why.into(),
    };
    if s.nodes.len() < 3 {
        return Err(bad("conturul are mai puțin de 3 noduri"));
    }
    if s.nodes.iter().any(|&n| n >= inp.nodes.len()) {
        return Err(bad("un nod al conturului nu există"));
    }
    let pts: Vec<V3> = s.nodes.iter().map(|&n| inp.nodes[n].v()).collect();
    let (pl, area) = plane_of(&pts).ok_or_else(|| bad("conturul are arie nulă"))?;
    if pts.iter().any(|&p| pl.dist(p).abs() > 0.02) {
        return Err(bad("nodurile conturului nu sunt în același plan"));
    }
    let poly: Vec<[f64; 2]> = pts.iter().map(|&p| pl.to2(p)).collect();
    let carriers: Vec<usize> = match &s.carriers {
        Some(c) => c.iter().copied().filter(|&k| k < inp.bars.len()).collect(),
        None => auto_carriers(inp, &bars_in_surface(inp, &pl, &poly)),
    };
    let slope_deg = pl.n[2].abs().clamp(0.0, 1.0).acos().to_degrees();
    let segs: Vec<([f64; 2], [f64; 2], f64)> = carriers
        .iter()
        .map(|&k| {
            let b = &inp.bars[k];
            let (a, c) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
            (pl.to2(a), pl.to2(c), norm3(sub3(c, a)))
        })
        .collect();
    let mut cells = Vec::new();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &poly {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let h = (area / 20000.0).sqrt().max(0.01);
    let nx = ((x1 - x0) / h).ceil().max(1.0) as usize;
    let ny = ((y1 - y0) / h).ceil().max(1.0) as usize;
    let (hx, hy) = ((x1 - x0) / nx as f64, (y1 - y0) / ny as f64);
    if with_cells {
        let mut total = 0.0;
        for ix in 0..nx {
            for iy in 0..ny {
                let p = [x0 + (ix as f64 + 0.5) * hx, y0 + (iy as f64 + 0.5) * hy];
                if !inside(&poly, p) {
                    continue;
                }
                let mut best = (f64::MAX, 0usize, 0.0);
                for (k, (a, c, _)) in segs.iter().enumerate() {
                    let (d, t) = seg_dist(p, *a, *c);
                    if d < best.0 - 1e-9 {
                        best = (d, k, t);
                    }
                }
                let q = [p[0] - x0, p[1] - y0];
                let cov = |all: bool| {
                    s.openings
                        .iter()
                        .filter(|o| all || !o.glazed)
                        .map(|o| o.rect.cover(q, [hx, hy]))
                        .sum::<f64>()
                        .min(1.0)
                };
                cells.push(Cell {
                    k: best.1,
                    bin: ((best.2 * BINS as f64) as usize).min(BINS - 1),
                    p,
                    a: hx * hy,
                    open: [cov(true), cov(false)],
                });
                total += hx * hy;
            }
        }
        // corecția ariei (grila aproximează conturul)
        if total > 0.0 {
            for c in cells.iter_mut() {
                c.a *= area / total;
            }
        }
    }
    Ok(Tributary {
        pl,
        poly,
        area,
        slope_deg,
        lengths: segs.iter().map(|s| s.2).collect(),
        carriers,
        cells,
        corner: [x0, y0],
        size: [x1 - x0, y1 - y0],
        cell: [hx, hy],
        segs,
    })
}

/// Încărcările unei suprafețe, pe acțiuni. Întoarce informația despre suprafață. Cu vântul pe
/// zone (`wind_zones`), încărcările de vânt ale suprafețelor se pun separat (`structure3d_climate`).
pub(super) fn surface_loads(
    inp: &Structure3dInput,
    si: usize,
    cases: &mut [LoadCase],
    drawn: &mut [Vec<DrawnLoad>],
) -> Result<(SurfaceInfo, Tributary), Structure3dError> {
    let s = &inp.surfaces[si];
    let tr = tributary(inp, si, !s.loads.is_empty() || !s.openings.is_empty())?;
    let cos_a = tr.pl.n[2].abs();
    let slope = tr.slope_deg;
    let snow = inp
        .snow
        .map(|site| site.roof_load(mu1(slope, site.snow_guards)));
    // γIw·qp(ze), CR 1-1-4 (3.1)
    let site_w = climate::wind_site(inp);
    let qp = site_w.map(|w| w.profile().qp);
    let info = SurfaceInfo {
        area: tr.area,
        openings: tr.cells.iter().map(|c| c.open[0] * c.a).sum(),
        origin: tr.pl.to3(tr.corner),
        u: tr.pl.u,
        v: tr.pl.v,
        size: tr.size,
        slope_deg: slope,
        normal: tr.pl.n,
        carriers: tr.carriers.clone(),
        snow,
        qp,
        lost: tr.carriers.is_empty() && !s.loads.is_empty(),
    };
    if tr.carriers.is_empty() || s.loads.is_empty() {
        return Ok((info, tr));
    }
    for ld in &s.loads {
        let a = ld.load.action();
        if a >= cases.len() {
            return Err(Structure3dError::BadAction {
                what: format!("suprafața {}", si + 1),
            });
        }
        // vectorul forței pe unitatea de arie a suprafeței [kN/m²], global
        let f: V3 = match ld.load {
            SurfaceLoad::Area {
                value, projected, ..
            } => [0.0, 0.0, -value * if projected { cos_a } else { 1.0 }],
            SurfaceLoad::Snow { factor, .. } => match snow {
                Some(sv) => [0.0, 0.0, -sv * factor * cos_a],
                None => continue,
            },
            SurfaceLoad::Wind { .. } if inp.wind_zones.is_some() => continue,
            SurfaceLoad::Wind { cp, .. } => match site_w {
                Some(w) => scale3(tr.pl.n, -w.design_qp() * cp),
                None => continue,
            },
            SurfaceLoad::Normal { value, .. } => scale3(tr.pl.n, -value),
            SurfaceLoad::Point { value, x, y, .. } => {
                let p = [tr.corner[0] + x, tr.corner[1] + y];
                for (k, t, part) in point_carriers(&tr.segs, p) {
                    cases[a].bar_points.push(BarPoint {
                        bar: tr.carriers[k],
                        f: -value * part,
                        at: t * tr.lengths[k],
                        dir: Dir::Z,
                    });
                }
                continue;
            }
        };
        // aria aferentă barelor, pe intervale
        let mut bins = vec![[0.0_f64; BINS]; tr.carriers.len()];
        for c in &tr.cells {
            bins[c.k][c.bin] += c.a * tr.weight(c, ld);
        }
        for (k, bk) in bins.iter().enumerate() {
            for (q, &da) in bk.iter().enumerate() {
                if da > 0.0 {
                    tr.push(k, q, scale3(f, da), &mut cases[a], &mut drawn[a]);
                }
            }
        }
    }
    Ok((info, tr))
}
