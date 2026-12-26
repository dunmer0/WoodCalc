//! Barele acoperișului generat pe ape: muchiile, căpriorii și pana cu popii ei ca segmente, apoi
//! împărțirea lor la intersecții, nodurile, reazemele și suprafețele.

use super::*;
use crate::structure3d::ZonedLoad;

/// Indicii secțiunilor din model, în ordinea din `from_generated`.
const S_RAF: usize = 0;
const S_HIP: usize = 1;
const S_PUR: usize = 2;
const S_POST: usize = 3;

/// Acoperișul generat, cu streașina lui.
pub(super) struct Shape<'a> {
    roof: &'a GeneratedRoof,
    g: &'a RoofGeometry,
    /// Marginea streașinii sub fiecare colț al conturului (gol = fără streașină)
    tips: Vec<P3>,
    /// Cât coboară streașina sub cota 0 [m]
    drop: f64,
    /// Apele, cu colțurile de pe pereți duse la marginea streașinii
    polygons: Vec<Vec<P3>>,
}

/// Axele unei ape în plan: în lungul peretelui ei și spre interior.
struct FaceAxes {
    a: [f64; 2],
    t: [f64; 2],
    n: [f64; 2],
    tan: f64,
    poly: Vec<[f64; 2]>,
}

impl<'a> Shape<'a> {
    pub fn new(roof: &'a GeneratedRoof, g: &'a RoofGeometry, warnings: &mut Vec<String>) -> Self {
        let mut drop = g.overhang.max(0.0) * g.tan();
        let tips = if drop > 1e-3 {
            eave_tips(roof, drop).unwrap_or_else(|why| {
                warnings.push(format!("Streașina nu s-a pus în modelul 3D: {why}."));
                Vec::new()
            })
        } else {
            Vec::new()
        };
        if tips.is_empty() {
            drop = 0.0;
        }
        let mut shape = Shape {
            roof,
            g,
            tips,
            drop,
            polygons: Vec::new(),
        };
        shape.polygons = roof
            .faces
            .iter()
            .map(|f| f.polygon.iter().map(|&p| shape.to_tip(p)).collect())
            .collect();
        shape
    }

    fn gable(&self, w: usize) -> bool {
        (self.roof.slopes.get(w).copied().unwrap_or(0.0) - GABLE).abs() < 1e-9
    }

    /// Colțul conturului de sub punctul p (la cota 0).
    fn corner(&self, p: P3) -> Option<usize> {
        (p[2].abs() < 1e-6 && !self.tips.is_empty())
            .then(|| {
                self.roof
                    .outline
                    .iter()
                    .position(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 1e-3)
            })
            .flatten()
    }

    fn to_tip(&self, p: P3) -> P3 {
        self.corner(p).map_or(p, |i| self.tips[i])
    }

    /// Un punct din plan pe un perete de streașină?
    fn on_eave_wall(&self, p: P3) -> bool {
        let outline = &self.roof.outline;
        let nw = outline.len();
        (0..nw).any(|w| {
            let (a, b) = (outline[w], outline[(w + 1) % nw]);
            !self.gable(w) && wc_common::geom::seg_dist([p[0], p[1]], a, b).0 < 1e-3
        })
    }

    /// Muchiile: coame, căpriori de colț, dolii.
    pub fn edges(&self, segs: &mut Vec<Seg>, supports_at: &mut Vec<P3>) {
        let roof = self.roof;
        let outline = &roof.outline;
        let nw = outline.len();
        let (mut nr, mut nh, mut nv) = (0, 0, 0);
        for l in &roof.lines {
            if dist3(l.a, l.b) < 1e-3 {
                continue;
            }
            let name = match l.kind {
                LineKind::Ridge => {
                    nr += 1;
                    format!("Coamă {nr}")
                }
                LineKind::Hip => {
                    nh += 1;
                    format!("Căprior de colț {nh}")
                }
                LineKind::Valley => {
                    nv += 1;
                    format!("Dolie {nv}")
                }
            };
            let section = if l.kind == LineKind::Ridge {
                S_PUR
            } else {
                S_HIP
            };
            segs.push(Seg {
                a: self.to_tip(l.a),
                b: self.to_tip(l.b),
                section,
                name,
                hinge_a: false,
                hinge_b: false,
                face: None,
                restraint_z: None,
            });
            // capetele pe pereți (z = 0) sau coama pe fronton
            for p in [l.a, l.b] {
                let on_gable = (0..nw).any(|w| {
                    self.gable(w) && {
                        let (a, b) = (outline[w], outline[(w + 1) % nw]);
                        let e = [b[0] - a[0], b[1] - a[1]];
                        let le = e[0].hypot(e[1]);
                        let t = ((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / (le * le);
                        let q = [a[0] + t * e[0], a[1] + t * e[1]];
                        (-1e-6..=1.0 + 1e-6).contains(&t) && (q[0] - p[0]).hypot(q[1] - p[1]) < 1e-3
                    }
                });
                if p[2].abs() < 1e-6 || on_gable {
                    supports_at.push(p);
                }
            }
        }
    }

    /// Axele apei `fi`; `None` dacă peretele ei nu are lungime.
    fn axes(&self, fi: usize, f: &RoofFace) -> Option<FaceAxes> {
        let outline = &self.roof.outline;
        let nw = outline.len();
        let polygons = &self.polygons;
        let w = f.wall;
        let (a, b) = (outline[w], outline[(w + 1) % nw]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let lw = e[0].hypot(e[1]);
        if lw < 1e-6 {
            return None;
        }
        let t = [e[0] / lw, e[1] / lw];
        let n = [-t[1], t[0]]; // spre interior (contur în sens trigonometric)
        let tan = f.slope_deg.to_radians().tan();
        let poly: Vec<[f64; 2]> = polygons[fi].iter().map(|p| [p[0], p[1]]).collect();
        Some(FaceAxes { a, t, n, tan, poly })
    }

    /// Căpriorii pe fiecare apă, perpendiculari pe perete, pe toată întinderea apei: de la perete
    /// (sau de la dolie, ciungii) până la muchia de sus; cu streașină, încep de la marginea ei.
    /// La un fronton, un căprior stă chiar pe marginea apei.
    pub fn rafters(&self, segs: &mut Vec<Seg>, supports_at: &mut Vec<P3>) {
        let Shape { roof, g, drop, .. } = *self;
        let mut nraf = 0;
        for (fi, f) in roof.faces.iter().enumerate() {
            if (f.slope_deg - GABLE).abs() < 1e-9 || f.polygon.len() < 3 {
                continue;
            }
            let Some(ax) = self.axes(fi, f) else {
                continue;
            };
            let eave = -drop / ax.tan;
            let lb_b = g.batten_spacing.filter(|x| *x > 0.0);
            let sp = g.rafter_spacing.max(0.1);
            for mut s0 in ax.stations(sp) {
                // nu exact printr-un colț al apei
                if ax.poly.iter().any(|q| (ax.along(*q) - s0).abs() < 1e-4) {
                    s0 += 2e-4;
                }
                let ds = ax.crossings(s0);
                for pair in ds.chunks(2) {
                    let &[mut d0, d1] = pair else { continue };
                    if d1 - d0 < 0.05 {
                        continue;
                    }
                    if d0 < -1e-6 {
                        // în afara pereților (colțul streașinii) sau abia intrat peste perete: nu are
                        // al doilea reazem, streașina de acolo stă pe căpriorul de colț
                        if d1 < 0.3 || !self.on_eave_wall(ax.point(s0, 0.0)) {
                            continue;
                        }
                        // ciungul care ar începe pe dolie chiar lângă perete începe de pe perete
                        if d0 > eave + 1e-6 && d0 > -0.1 {
                            d0 = 0.0;
                        }
                    }
                    let on_wall = d0 < 1e-6;
                    let on_valley = d0.abs() > 1e-6 && (d0 - eave).abs() > 1e-6;
                    nraf += 1;
                    segs.push(Seg {
                        a: ax.point(s0, d0),
                        b: ax.point(s0, d1),
                        section: S_RAF,
                        name: format!("{} {nraf}", if on_wall { "Căprior" } else { "Ciung" }),
                        hinge_a: on_valley,
                        hinge_b: true,
                        face: Some(fi),
                        restraint_z: Some(lb_b.unwrap_or(0.0)),
                    });
                    if on_wall {
                        supports_at.push(ax.point(s0, 0.0));
                    }
                }
            }
        }
    }

    /// Pana intermediară (inelul), cu vârfurile popilor ei (x, y, z).
    pub fn purlins(&self, open_purlins: Option<&[Vec<[f64; 2]>]>, segs: &mut Vec<Seg>) -> Vec<P3> {
        let Shape { roof, g, .. } = *self;
        let fs = g.frame_spacing.max(0.5);
        let mut posts: Vec<[f64; 3]> = Vec::new(); // (x, y, z vârf)
        let pz = g.purlin_x.filter(|x| *x > 0.05).map(|px| px * g.tan());
        if let Some(z) = pz {
            let closed = open_purlins.is_none();
            let rings: Vec<Vec<[f64; 2]>> =
                open_purlins.map_or_else(|| roof.purlin_rings.clone(), <[_]>::to_vec);
            let many = rings.len() > 1;
            for (ri, ring) in rings.iter().enumerate() {
                let k = ring.len();
                let edges = if closed { k } else { k.saturating_sub(1) };
                if !closed {
                    if let Some(last) = ring.last() {
                        posts.push([last[0], last[1], z]);
                    }
                }
                for i in 0..edges {
                    let (p, q) = (ring[i], ring[(i + 1) % k]);
                    let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                    if len < 1e-3 {
                        continue;
                    }
                    segs.push(Seg {
                        a: [p[0], p[1], z],
                        b: [q[0], q[1], z],
                        section: S_PUR,
                        name: format!(
                            "Pană{} · {}",
                            if many {
                                format!(" {}", ri + 1)
                            } else {
                                String::new()
                            },
                            i + 1
                        ),
                        hinge_a: false,
                        hinge_b: false,
                        face: None,
                        restraint_z: None,
                    });
                    posts.push([p[0], p[1], z]);
                    for s in inner_stations(len, fs) {
                        let u = s / len;
                        posts.push([p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u, z]);
                    }
                }
            }
        }
        posts
    }

    /// Popi sub coame (pana de coamă): la capete și la interaxul cadrelor.
    pub fn ridge_posts(&self, posts: &mut Vec<P3>) {
        let Shape { roof, g, .. } = *self;
        let fs = g.frame_spacing.max(0.5);
        if g.ridge_purlin {
            for l in roof.lines.iter().filter(|l| l.kind == LineKind::Ridge) {
                let len = dist3(l.a, l.b);
                posts.push(l.a);
                posts.push(l.b);
                for s in inner_stations(len, fs) {
                    posts.push(lerp3(l.a, l.b, s / len));
                }
            }
            // acoperiș piramidal: vârful fără coamă
            if !roof.lines.iter().any(|l| l.kind == LineKind::Ridge) {
                if let Some(top) = roof
                    .lines
                    .iter()
                    .flat_map(|l| [l.a, l.b])
                    .max_by(|a, b| a[2].total_cmp(&b[2]))
                {
                    posts.push(top);
                }
            }
        }
    }

    /// Barele: segmentele împărțite în punctele lor de tăiere. Întoarce barele care poartă
    /// fiecare apă.
    pub fn bars(&self, segs: &[Seg], cuts: &[Vec<f64>], b: &mut Builder) -> Vec<Vec<usize>> {
        let Shape {
            roof, ref polygons, ..
        } = *self;
        let mut face_bars: Vec<Vec<usize>> = vec![Vec::new(); roof.faces.len()];
        for (i, s) in segs.iter().enumerate() {
            let mut ts = cuts[i].clone();
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|a, b| (*a - *b).abs() * dist3(s.a, s.b) < 1e-3);
            let ids: Vec<usize> = ts.iter().map(|&t| node_at(b, lerp3(s.a, s.b, t))).collect();
            let parts = ids.len() - 1;
            for w in 0..parts {
                if ids[w] == ids[w + 1] {
                    continue;
                }
                let name = if parts > 1 {
                    format!("{} · {}", s.name, w + 1)
                } else {
                    s.name.clone()
                };
                let k = b.bar(
                    name,
                    ids[w],
                    ids[w + 1],
                    s.section,
                    s.hinge_a && w == 0,
                    s.hinge_b && w == parts - 1,
                );
                if s.restraint_z.is_some() {
                    b.bars[k].restraint_z = s.restraint_z;
                }
                if let Some(f) = s.face {
                    face_bars[f].push(k);
                } else if let Some(tip) = [(s.a, 0), (s.b, parts - 1)]
                    .into_iter()
                    .find_map(|(q, part)| (q[2] < -1e-6 && part == w).then_some(q))
                {
                    // capătul de streașină al căpriorului de colț / doliei poartă colțul apelor lui
                    for (f, poly) in polygons.iter().enumerate() {
                        if poly.iter().any(|q| dist3(*q, tip) < 1e-6) {
                            face_bars[f].push(k);
                        }
                    }
                }
            }
        }
        face_bars
    }

    /// Suprafețele (apele), cu barele care le poartă.
    pub fn surfaces(
        &self,
        face_bars: &[Vec<usize>],
        loads: Vec<ZonedLoad>,
        b: &mut Builder,
    ) -> Vec<Surface> {
        let Shape {
            roof, ref polygons, ..
        } = *self;
        let mut surfaces = Vec::new();
        for (fi, f) in roof.faces.iter().enumerate() {
            if (f.slope_deg - GABLE).abs() < 1e-9 || f.polygon.len() < 3 {
                continue;
            }
            let nodes: Vec<usize> = polygons[fi].iter().map(|&p| node_at(b, p)).collect();
            surfaces.push(Surface {
                name: format!("Apa {}", fi + 1),
                nodes,
                carriers: (!face_bars[fi].is_empty()).then(|| face_bars[fi].clone()),
                loads: loads.clone(),
                openings: Vec::new(),
                bracing: None,
            });
        }
        surfaces
    }
}

impl FaceAxes {
    fn along(&self, q: [f64; 2]) -> f64 {
        (q[0] - self.a[0]) * self.t[0] + (q[1] - self.a[1]) * self.t[1]
    }

    fn inward(&self, q: [f64; 2]) -> f64 {
        (q[0] - self.a[0]) * self.n[0] + (q[1] - self.a[1]) * self.n[1]
    }

    /// Punctul de pe apă la `s0` în lungul peretelui și la `d` de la el.
    fn point(&self, s0: f64, d: f64) -> P3 {
        let FaceAxes { a, t, n, tan, .. } = *self;
        [
            a[0] + t[0] * s0 + n[0] * d,
            a[1] + t[1] * s0 + n[1] * d,
            d * tan,
        ]
    }

    /// Pozițiile căpriorilor în lungul peretelui, la interaxul `sp`.
    fn stations(&self, sp: f64) -> Vec<f64> {
        let poly = &self.poly;
        let (smin, smax) = poly.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| {
            (lo.min(self.along(*q)), hi.max(self.along(*q)))
        });
        // marginile ⟂ pe perete: frontoanele
        let verge = |s: f64| {
            (0..poly.len()).any(|i| {
                let (q0, q1) = (poly[i], poly[(i + 1) % poly.len()]);
                (self.along(q0) - s).abs() < 1e-6
                    && (self.along(q1) - s).abs() < 1e-6
                    && (self.inward(q1) - self.inward(q0)).abs() > 0.1
            })
        };
        let (v0, v1) = (verge(smin), verge(smax));
        let k0 = (smin / sp).floor() as i64;
        let k1 = (smax / sp).ceil() as i64;
        let mut stations: Vec<f64> = (k0..=k1)
            .map(|k| k as f64 * sp)
            .filter(|s| {
                *s > smin + if v0 { 0.15 } else { 1e-3 } && *s < smax - if v1 { 0.15 } else { 1e-3 }
            })
            .collect();
        if v0 {
            stations.insert(0, smin + 2e-4);
        }
        if v1 {
            stations.push(smax - 2e-4);
        }
        stations
    }

    /// Intersecțiile dreptei de la `s0` cu laturile apei, ca distanțe de la perete, crescător.
    fn crossings(&self, s0: f64) -> Vec<f64> {
        let poly = &self.poly;
        let mut ds: Vec<f64> = Vec::new();
        for i in 0..poly.len() {
            let (q0, q1) = (poly[i], poly[(i + 1) % poly.len()]);
            let (u0, u1) = (self.along(q0) - s0, self.along(q1) - s0);
            if (u0 > 0.0) == (u1 > 0.0) {
                continue;
            }
            let r = u0 / (u0 - u1);
            ds.push(self.inward(q0) + (self.inward(q1) - self.inward(q0)) * r);
        }
        ds.sort_by(f64::total_cmp);
        ds
    }
}

/// Popii: de la cota 0 până la vârfurile date, fără dubluri și fără cei prea scurți.
pub(super) fn posts(posts: Vec<P3>, segs: &mut Vec<Seg>, supports_at: &mut Vec<P3>) {
    let mut seen: Vec<P3> = Vec::new();
    let mut np = 0;
    for p in posts {
        if p[2] < 0.3 || seen.iter().any(|q| dist3(*q, p) < 1e-3) {
            continue;
        }
        seen.push(p);
        np += 1;
        let base = [p[0], p[1], 0.0];
        segs.push(Seg {
            a: base,
            b: p,
            section: S_POST,
            name: format!("Pop {np}"),
            hinge_a: true,
            hinge_b: true,
            face: None,
            restraint_z: None,
        });
        supports_at.push(base);
    }
}

/// Împărțirea la intersecții: punctele de tăiere de pe fiecare segment (0 și 1 = capetele).
pub(super) fn cuts(segs: &[Seg], supports_at: &[P3]) -> Vec<Vec<f64>> {
    let mut cuts: Vec<Vec<f64>> = segs.iter().map(|_| vec![0.0, 1.0]).collect();
    for i in 0..segs.len() {
        let (a1, d1) = (segs[i].a, sub3(segs[i].b, segs[i].a));
        let l1 = dot3(d1, d1);
        for j in 0..segs.len() {
            if i == j {
                continue;
            }
            // capetele celuilalt segment pe acesta
            for p in [segs[j].a, segs[j].b] {
                let t = dot3(sub3(p, a1), d1) / l1;
                if t > 1e-6 && t < 1.0 - 1e-6 && dist3(lerp3(segs[i].a, segs[i].b, t), p) < 1e-3 {
                    cuts[i].push(t);
                }
            }
            if j < i {
                continue;
            }
            // încrucișări
            let (a2, d2) = (segs[j].a, sub3(segs[j].b, segs[j].a));
            let (a11, a22, a12) = (l1, dot3(d2, d2), dot3(d1, d2));
            let det = a11 * a22 - a12 * a12;
            if det < 1e-9 * a11 * a22 {
                continue;
            }
            let r = sub3(a2, a1);
            let t = (dot3(r, d1) * a22 - dot3(r, d2) * a12) / det;
            let u = (dot3(r, d1) * a12 - dot3(r, d2) * a11) / det;
            if !(1e-6..=1.0 - 1e-6).contains(&t) || !(1e-6..=1.0 - 1e-6).contains(&u) {
                continue;
            }
            if dist3(
                lerp3(segs[i].a, segs[i].b, t),
                lerp3(segs[j].a, segs[j].b, u),
            ) < 1e-3
            {
                cuts[i].push(t);
                cuts[j].push(u);
            }
        }
    }
    // reazemele de sub căpriorii cu streașină
    for (s, c) in segs.iter().zip(cuts.iter_mut()) {
        let d = sub3(s.b, s.a);
        for &p in supports_at {
            let t = dot3(sub3(p, s.a), d) / dot3(d, d);
            if t > 1e-6 && t < 1.0 - 1e-6 && dist3(lerp3(s.a, s.b, t), p) < 1e-3 {
                c.push(t);
            }
        }
    }
    cuts
}

/// Nodul din punctul `p`, adăugat dacă lipsește.
fn node_at(b: &mut Builder, p: P3) -> usize {
    if let Some(k) = b
        .nodes
        .iter()
        .position(|n| dist3([n.x, n.y, n.z], p) < 1e-3)
    {
        return k;
    }
    b.nodes.push(Node {
        x: p[0],
        y: p[1],
        z: p[2],
    });
    b.nodes.len() - 1
}

/// Reazemele articulate din punctele date.
pub(super) fn supports(supports_at: Vec<P3>, b: &mut Builder) -> Vec<Support> {
    let mut supports: Vec<Support> = Vec::new();
    for p in supports_at {
        let n = node_at(b, p);
        if !supports.iter().any(|s| s.node == n) {
            supports.push(Support::pinned(n));
        }
    }
    supports
}

/// Un colț al unei ape fără nicio bară (nu se întâmplă de obicei) e ținut complet.
pub(super) fn hold_unused(b: &Builder, supports: &mut Vec<Support>) {
    let used: Vec<bool> = (0..b.nodes.len())
        .map(|n| b.bars.iter().any(|x| x.i == n || x.j == n))
        .collect();
    for (n, u) in used.iter().enumerate() {
        if !u && !supports.iter().any(|s| s.node == n) {
            supports.push(Support {
                node: n,
                ux: true,
                uy: true,
                uz: true,
                rx: true,
                ry: true,
                rz: true,
                ..Default::default()
            });
        }
    }
}
