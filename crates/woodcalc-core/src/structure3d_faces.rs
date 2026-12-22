//! Șarpanta în patru ape sau pe contur transformată în structură spațială liberă, din apele
//! generate (wc-roofgen): căpriori pe fiecare apă la interaxul lor, căpriori de colț și de dolie,
//! coame, inelul penei intermediare cu popii lui și popi sub coamă.
//!
//! Alegerile de modelare (se pot schimba pe fiecare bară după conversie):
//! - axele barelor se intersectează; cota 0 = axa căpriorului în dreptul axei peretelui;
//!   streașina nu e modelată (căpriorii pornesc din axa peretelui);
//! - căpriorii stau articulat pe pereți (ținuți pe X, Y, Z), sunt continui peste pană și
//!   articulați sus, pe căpriorul de colț / dolie / coamă;
//! - căpriorii de colț, doliile, coamele și pana sunt continui; la capetele de jos ale
//!   căpriorilor de colț și ale doliilor, reazem articulat pe colțul pereților; coama pe un
//!   fronton stă articulat pe perete;
//! - popii (sub colțurile inelului penei și pe laturi la cel mult interaxul cadrelor, sub coamă
//!   la capete și la același interax) sunt articulați la ambele capete și la bază;
//! - căpriorii sunt ținuți din plan de șipci / astereală (β_z), ca în calculul șarpantei.

use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{MemberDesign, Stability};
use wc_frame3d::{Node, Support};
use wc_roofgen::{generate_slopes, GeneratedRoof, LineKind, GABLE};

use crate::roof::{PurlinRoofInput, RoofGeometry};
use crate::structure3d::{SectionGroup, Surface};
use crate::structure3d_templates::{roof_loads, Builder, TemplateActions, TemplateModel};

fn sec(name: &str, m: &MemberDesign, sls: Option<DeflectionCategory>) -> SectionGroup {
    SectionGroup {
        name: name.into(),
        member: MemberDesign {
            stability: Stability::default(),
            ..m.clone()
        },
        sls,
        pieces: 1,
    }
}

type P3 = [f64; 3];

/// Un segment de bară înainte de împărțirea la intersecții.
struct Seg {
    a: P3,
    b: P3,
    section: usize,
    name: String,
    hinge_a: bool,
    hinge_b: bool,
    /// Apa (pentru căpriori: purtătorii suprafeței)
    face: Option<usize>,
    /// β_z (căpriori ținuți de șipci)
    beta_z: Option<f64>,
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
fn dist(a: P3, b: P3) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

/// Intersecția razei p + d·n (în plan) cu latura a–b: distanța d, dacă există.
fn ray_hit(p: [f64; 2], n: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<f64> {
    let e = [b[0] - a[0], b[1] - a[1]];
    let den = n[0] * e[1] - n[1] * e[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let w = [a[0] - p[0], a[1] - p[1]];
    let d = (w[0] * e[1] - w[1] * e[0]) / den;
    let s = (w[0] * n[1] - w[1] * n[0]) / den;
    (d > 1e-6 && (-1e-9..=1.0 + 1e-9).contains(&s)).then_some(d)
}

/// Pozițiile egale între a și b cu pasul cel mult s (fără capete).
fn inner_stations(len: f64, s: f64) -> Vec<f64> {
    let n = (len / s.max(0.1) - 1e-6).ceil().max(1.0) as usize;
    (1..n).map(|i| len * i as f64 / n as f64).collect()
}

/// Acoperișul generat din datele șarpantei (contur sau patru ape) și panta principală.
pub fn generated_for(inp: &PurlinRoofInput) -> Result<Option<GeneratedRoof>, String> {
    let g = &inp.geometry;
    let pz = g.purlin_x.filter(|x| *x > 0.05).map(|px| px * g.tan());
    if let Some(o) = &inp.outline {
        let p = &o.points;
        let closed = p.len() > 1 && {
            let (f, l) = (p[0], p[p.len() - 1]);
            (f[0] - l[0]).hypot(f[1] - l[1]) < 1e-9
        };
        let n = p.len() - usize::from(closed);
        let slopes: Vec<f64> = (0..n)
            .map(|i| o.slopes.get(i).copied().flatten().unwrap_or(g.slope_deg))
            .collect();
        return generate_slopes(p, &slopes, pz).map(Some);
    }
    if let Some(h) = &inp.hip {
        let (l, w) = (h.length, g.span);
        let e = h.end_slope_deg.unwrap_or(g.slope_deg);
        let pts = [[0.0, 0.0], [l, 0.0], [l, w], [0.0, w]];
        return generate_slopes(&pts, &[g.slope_deg, e, g.slope_deg, e], pz).map(Some);
    }
    Ok(None)
}

/// Structura spațială a unui acoperiș generat pe ape (patru ape / contur).
pub fn from_generated(
    roof: &GeneratedRoof,
    inp: &PurlinRoofInput,
    hip: &MemberDesign,
    actions: &TemplateActions,
) -> Result<TemplateModel, String> {
    let g: &RoofGeometry = &inp.geometry;
    let m = &inp.members;
    let rr = Some(DeflectionCategory::RaftersAndPurlins);
    let sections = vec![
        sec("Căpriori", &m.rafter, rr),
        sec("Căpriori de colț și dolii", hip, rr),
        sec("Coame și pane", &m.purlin, rr),
        sec("Popi", &m.post, None),
    ];
    let (s_raf, s_hip, s_pur, s_post) = (0, 1, 2, 3);
    let outline = &roof.outline;
    let nw = outline.len();
    let gable = |w: usize| (roof.slopes.get(w).copied().unwrap_or(0.0) - GABLE).abs() < 1e-9;
    let mut segs: Vec<Seg> = Vec::new();
    let mut supports_at: Vec<P3> = Vec::new();

    // muchiile: coame, căpriori de colț, dolii
    let (mut nr, mut nh, mut nv) = (0, 0, 0);
    for l in &roof.lines {
        if dist(l.a, l.b) < 1e-3 {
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
            s_pur
        } else {
            s_hip
        };
        segs.push(Seg {
            a: l.a,
            b: l.b,
            section,
            name,
            hinge_a: false,
            hinge_b: false,
            face: None,
            beta_z: None,
        });
        // capetele pe pereți (z = 0) sau coama pe fronton
        for p in [l.a, l.b] {
            let on_gable = (0..nw).any(|w| {
                gable(w) && {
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

    // căpriorii pe fiecare apă, perpendiculari pe perete, până la muchia de sus a apei
    let mut nraf = 0;
    for (fi, f) in roof.faces.iter().enumerate() {
        if (f.slope_deg - GABLE).abs() < 1e-9 || f.polygon.len() < 3 {
            continue;
        }
        let w = f.wall;
        let (a, b) = (outline[w], outline[(w + 1) % nw]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let lw = e[0].hypot(e[1]);
        if lw < 1e-6 {
            continue;
        }
        let t = [e[0] / lw, e[1] / lw];
        let n = [-t[1], t[0]]; // spre interior (contur în sens trigonometric)
        let tan = f.slope_deg.to_radians().tan();
        let poly: Vec<[f64; 2]> = f.polygon.iter().map(|p| [p[0], p[1]]).collect();
        let lb_b = g.batten_spacing.filter(|x| *x > 0.0);
        for s in inner_stations(lw, g.rafter_spacing) {
            let p0 = [a[0] + t[0] * s, a[1] + t[1] * s];
            let mut best: Option<f64> = None;
            for k in 0..poly.len() {
                let (q0, q1) = (poly[k], poly[(k + 1) % poly.len()]);
                // latura de la perete nu contează
                let on_wall =
                    |q: [f64; 2]| ((q[0] - a[0]) * n[0] + (q[1] - a[1]) * n[1]).abs() < 1e-6;
                if on_wall(q0) && on_wall(q1) {
                    continue;
                }
                if let Some(d) = ray_hit(p0, n, q0, q1) {
                    best = Some(best.map_or(d, |b: f64| b.min(d)));
                }
            }
            let Some(d) = best else { continue };
            if d < 0.05 {
                continue;
            }
            nraf += 1;
            let pa = [p0[0], p0[1], 0.0];
            let pb = [p0[0] + n[0] * d, p0[1] + n[1] * d, d * tan];
            let lt = d / f.slope_deg.to_radians().cos();
            segs.push(Seg {
                a: pa,
                b: pb,
                section: s_raf,
                name: format!("Căprior {nraf}"),
                hinge_a: false,
                hinge_b: true,
                face: Some(fi),
                beta_z: Some(lb_b.map_or(0.0, |x| (x / lt).min(1.0))),
            });
            supports_at.push(pa);
        }
    }

    // pana intermediară (inelul) cu popii ei
    let fs = g.frame_spacing.max(0.5);
    let mut posts: Vec<[f64; 3]> = Vec::new(); // (x, y, z vârf)
    let pz = g.purlin_x.filter(|x| *x > 0.05).map(|px| px * g.tan());
    if let Some(z) = pz {
        for (ri, ring) in roof.purlin_rings.iter().enumerate() {
            let k = ring.len();
            for i in 0..k {
                let (p, q) = (ring[i], ring[(i + 1) % k]);
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                if len < 1e-3 {
                    continue;
                }
                segs.push(Seg {
                    a: [p[0], p[1], z],
                    b: [q[0], q[1], z],
                    section: s_pur,
                    name: format!(
                        "Pană{} · {}",
                        if roof.purlin_rings.len() > 1 {
                            format!(" {}", ri + 1)
                        } else {
                            String::new()
                        },
                        i + 1
                    ),
                    hinge_a: false,
                    hinge_b: false,
                    face: None,
                    beta_z: None,
                });
                posts.push([p[0], p[1], z]);
                for s in inner_stations(len, fs) {
                    let u = s / len;
                    posts.push([p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u, z]);
                }
            }
        }
    }
    // popi sub coame (pana de coamă): la capete și la interaxul cadrelor
    if g.ridge_purlin {
        for l in roof.lines.iter().filter(|l| l.kind == LineKind::Ridge) {
            let len = dist(l.a, l.b);
            posts.push(l.a);
            posts.push(l.b);
            for s in inner_stations(len, fs) {
                posts.push(lerp(l.a, l.b, s / len));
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
    let mut seen: Vec<P3> = Vec::new();
    let mut np = 0;
    for p in posts {
        if p[2] < 0.3 || seen.iter().any(|q| dist(*q, p) < 1e-3) {
            continue;
        }
        seen.push(p);
        np += 1;
        let base = [p[0], p[1], 0.0];
        segs.push(Seg {
            a: base,
            b: p,
            section: s_post,
            name: format!("Pop {np}"),
            hinge_a: true,
            hinge_b: true,
            face: None,
            beta_z: None,
        });
        supports_at.push(base);
    }

    // împărțirea la intersecții: punctele de pe fiecare segment
    let mut b = Builder {
        nodes: Vec::new(),
        bars: Vec::new(),
    };
    let mut cuts: Vec<Vec<f64>> = segs.iter().map(|_| vec![0.0, 1.0]).collect();
    for i in 0..segs.len() {
        let (a1, d1) = (segs[i].a, sub(segs[i].b, segs[i].a));
        let l1 = dot(d1, d1);
        for j in 0..segs.len() {
            if i == j {
                continue;
            }
            // capetele celuilalt segment pe acesta
            for p in [segs[j].a, segs[j].b] {
                let t = dot(sub(p, a1), d1) / l1;
                if t > 1e-6 && t < 1.0 - 1e-6 && dist(lerp(segs[i].a, segs[i].b, t), p) < 1e-3 {
                    cuts[i].push(t);
                }
            }
            if j < i {
                continue;
            }
            // încrucișări
            let (a2, d2) = (segs[j].a, sub(segs[j].b, segs[j].a));
            let (a11, a22, a12) = (l1, dot(d2, d2), dot(d1, d2));
            let det = a11 * a22 - a12 * a12;
            if det < 1e-9 * a11 * a22 {
                continue;
            }
            let r = sub(a2, a1);
            let t = (dot(r, d1) * a22 - dot(r, d2) * a12) / det;
            let u = (dot(r, d1) * a12 - dot(r, d2) * a11) / det;
            if !(1e-6..=1.0 - 1e-6).contains(&t) || !(1e-6..=1.0 - 1e-6).contains(&u) {
                continue;
            }
            if dist(lerp(segs[i].a, segs[i].b, t), lerp(segs[j].a, segs[j].b, u)) < 1e-3 {
                cuts[i].push(t);
                cuts[j].push(u);
            }
        }
    }
    let node_at = |b: &mut Builder, p: P3| -> usize {
        if let Some(k) = b.nodes.iter().position(|n| dist([n.x, n.y, n.z], p) < 1e-3) {
            return k;
        }
        b.nodes.push(Node {
            x: p[0],
            y: p[1],
            z: p[2],
        });
        b.nodes.len() - 1
    };
    let mut face_bars: Vec<Vec<usize>> = vec![Vec::new(); roof.faces.len()];
    for (i, s) in segs.iter().enumerate() {
        let mut ts = cuts[i].clone();
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() * dist(s.a, s.b) < 1e-3);
        let ids: Vec<usize> = ts
            .iter()
            .map(|&t| node_at(&mut b, lerp(s.a, s.b, t)))
            .collect();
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
            if let Some(bz) = s.beta_z {
                b.bars[k].beta_z = bz;
            }
            if let Some(f) = s.face {
                face_bars[f].push(k);
            }
        }
    }
    // reazemele
    let mut supports: Vec<Support> = Vec::new();
    for p in supports_at {
        let n = node_at(&mut b, p);
        if !supports.iter().any(|s| s.node == n) {
            supports.push(Support::pinned(n));
        }
    }
    // suprafețele (apele)
    let loads = roof_loads(actions, inp.dead_load);
    let mut surfaces = Vec::new();
    for (fi, f) in roof.faces.iter().enumerate() {
        if (f.slope_deg - GABLE).abs() < 1e-9 || f.polygon.len() < 3 {
            continue;
        }
        let nodes: Vec<usize> = f.polygon.iter().map(|&p| node_at(&mut b, p)).collect();
        surfaces.push(Surface {
            name: format!("Apa {}", fi + 1),
            nodes,
            carriers: (!face_bars[fi].is_empty()).then(|| face_bars[fi].clone()),
            loads: loads.clone(),
        });
    }
    // un colț al unei ape fără nicio bară (nu se întâmplă de obicei) e ținut complet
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
            });
        }
    }
    if b.bars.is_empty() {
        return Err("acoperișul generat nu are bare".into());
    }
    Ok(TemplateModel {
        nodes: b.nodes,
        bars: b.bars,
        sections,
        supports,
        surfaces,
    })
}
