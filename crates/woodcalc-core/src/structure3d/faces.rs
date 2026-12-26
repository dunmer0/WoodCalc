//! Șarpanta în patru ape, pe contur sau cu aripă (dolie) transformată în structură spațială liberă, din apele
//! generate (wc-roofgen): căpriori pe fiecare apă la interaxul lor, căpriori de colț și de dolie,
//! coame, inelul penei intermediare cu popii lui și popi sub coamă.
//!
//! Alegerile de modelare (se pot schimba pe fiecare bară după conversie):
//! - axele barelor se intersectează; cota 0 = axa căpriorului în dreptul axei peretelui;
//! - streașina e la aceeași cotă pe tot conturul: cea dată e a pantei principale, iar o apă mai
//!   abruptă are streașina mai scurtă în plan, ca marginile să se întâlnească la colțuri; la
//!   frontoane nu iese nimic în afara peretelui. Căpriorii, căpriorii de colț și doliile continuă în
//!   consolă până la ea; colțul streașinii, unde căpriorii nu mai au perete, stă pe căpriorul de colț;
//! - căpriorii stau articulat pe pereți (ținuți pe X, Y, Z), sunt continui peste pană și
//!   articulați sus, pe căpriorul de colț / dolie / coamă;
//! - căpriorii de colț, doliile, coamele și pana sunt continui; la capetele de jos ale
//!   căpriorilor de colț și ale doliilor, reazem articulat pe colțul pereților; coama pe un
//!   fronton stă articulat pe perete;
//! - popii (sub colțurile inelului penei și pe laturi la cel mult interaxul cadrelor, sub coamă
//!   la capete și la același interax) sunt articulați la ambele capete și la bază;
//! - căpriorii sunt ținuți din plan de șipci / astereală (β_z), ca în calculul șarpantei.

use wc_ec5::sls::DeflectionCategory;
use wc_ec5::MemberDesign;
use wc_frame3d::{Node, Support};
use wc_roofgen::{generate_slopes, GeneratedRoof, LineKind, RoofFace, RoofLine, GABLE};

use crate::roof::{PurlinRoofInput, RoofGeometry};
use crate::structure3d::templates::{
    roof_loads, roof_section, Builder, TemplateActions, TemplateModel,
};
use crate::structure3d::Surface;

use wc_common::geom::{dist3, dot3, lerp3, sub3, V3 as P3};
/// O linie frântă în plan (pana) [m]
pub type Polyline = Vec<[f64; 2]>;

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
    /// Interaxul șipcilor care țin căpriorul lateral [m]; 0 = astereală continuă
    restraint_z: Option<f64>,
}

/// Pozițiile egale pe lungimea `len` cu pasul cel mult s (fără capete).
fn inner_stations(len: f64, s: f64) -> Vec<f64> {
    let n = (len / s.max(0.1) - 1e-6).ceil().max(1.0) as usize;
    (1..n).map(|i| len * i as f64 / n as f64).collect()
}

/// Acoperișul generat din datele șarpantei (contur sau patru ape) și panta principală.
pub fn generated_for(inp: &PurlinRoofInput) -> Result<Option<GeneratedRoof>, String> {
    if inp.valley.is_some() {
        return valley_roof(inp).map(|(r, _)| Some(r));
    }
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

fn face(wall: usize, slope_deg: f64, polygon: Vec<P3>, outline: &[[f64; 2]]) -> RoofFace {
    let (a, b) = (outline[wall], outline[(wall + 1) % outline.len()]);
    RoofFace {
        wall,
        wall_length: (b[0] - a[0]).hypot(b[1] - a[1]),
        slope_deg,
        polygon,
        area_plan: 0.0,
        area_true: 0.0,
        depth: 0.0,
    }
}

fn line(kind: LineKind, a: P3, b: P3) -> RoofLine {
    let plan = (b[0] - a[0]).hypot(b[1] - a[1]);
    RoofLine {
        kind,
        a,
        b,
        plan_length: plan,
        true_length: dist3(a, b),
        slope_deg: (b[2] - a[2]).abs().atan2(plan).to_degrees(),
        faces: [0, 0],
        from_corner: None,
    }
}

/// Șarpanta în două ape cu frontoane și aripa (aripile) cu dolie, construită direct (pante egale,
/// dolia la 45° în plan). Aripa e la mijlocul lungimii, cu fronton la capăt; lungimea ei în afara
/// peretelui = deschiderea ei (calculul cu dolie nu are lungimea aripii; alegerea lui Claude).
/// Întoarce acoperișul și pana (linii deschise, la cota ei).
pub fn valley_roof(inp: &PurlinRoofInput) -> Result<(GeneratedRoof, Vec<Polyline>), String> {
    let g = &inp.geometry;
    let v = inp.valley.as_ref().ok_or("fără aripă")?;
    let l = crate::roof::roof_layout(g)
        .map_err(|e| e.to_string())?
        .purlin_length;
    let (s, tan, al) = (g.span, g.tan(), g.slope_deg);
    let w = v.wing_span.min(s).min(l - 1.0);
    if w < 1.0 {
        return Err("acoperișul principal e prea scurt pentru aripă".into());
    }
    let (xa, xb, xc, lw) = (l / 2.0 - w / 2.0, l / 2.0 + w / 2.0, l / 2.0, w);
    let (h, hw) = (s / 2.0 * tan, w / 2.0 * tan);
    let two = v.valleys >= 2;
    // conturul, în sens trigonometric: latura de jos (y = 0), capătul din dreapta, latura de sus
    let mut outline: Vec<[f64; 2]> = vec![[0.0, 0.0]];
    let mut slopes: Vec<f64> = Vec::new();
    if two {
        outline.extend([[xa, 0.0], [xa, -lw], [xb, -lw], [xb, 0.0]]);
        slopes.extend([al, al, GABLE, al]);
    }
    slopes.push(al);
    outline.extend([
        [l, 0.0],
        [l, s],
        [xb, s],
        [xb, s + lw],
        [xa, s + lw],
        [xa, s],
        [0.0, s],
    ]);
    slopes.extend([GABLE, al, al, GABLE, al, al, GABLE]);
    let idx = |p: [f64; 2]| {
        outline
            .iter()
            .position(|q| (q[0] - p[0]).abs() < 1e-9 && (q[1] - p[1]).abs() < 1e-9)
            .unwrap()
    };
    let mut faces = Vec::new();
    let mut lines = vec![line(LineKind::Ridge, [0.0, s / 2.0, h], [l, s / 2.0, h])];
    let mut purlins: Vec<Vec<[f64; 2]>> = Vec::new();
    let px = g.purlin_x.filter(|x| *x > 0.05 && *x < s / 2.0 - 0.05);
    // o latură principală (y0 = peretele, sg = +1 spre interior pe y), cu aripă sau fără
    for (y0, sg, wing) in [(0.0, 1.0, two), (s, -1.0, true)] {
        let ym = s / 2.0;
        let vy = y0 + sg * w / 2.0; // vârful doliilor
        let vtx = [xc, vy, hw];
        let (c0, c1) = if sg > 0.0 {
            ([0.0, y0], [l, y0])
        } else {
            ([l, y0], [0.0, y0])
        };
        let wall0 = if wing {
            if sg > 0.0 {
                idx([0.0, 0.0])
            } else {
                idx([l, s])
            }
        } else {
            idx([0.0, 0.0])
        };
        let mut poly: Vec<P3> = vec![[c0[0], c0[1], 0.0]];
        if wing {
            let (p, q) = if sg > 0.0 {
                ([xa, y0], [xb, y0])
            } else {
                ([xb, y0], [xa, y0])
            };
            poly.extend([[p[0], p[1], 0.0], vtx, [q[0], q[1], 0.0]]);
            lines.push(line(LineKind::Valley, [p[0], p[1], 0.0], vtx));
            lines.push(line(LineKind::Valley, [q[0], q[1], 0.0], vtx));
            // aripa: două ape și coama ei
            let ye = y0 - sg * lw;
            let end = [xc, ye, hw];
            lines.push(line(LineKind::Ridge, vtx, end));
            // apa aripii dinspre x mic (peretele x = xa) și dinspre x mare (x = xb)
            // pereții aripii: cel de la x = xa și cel de la x = xb (în sensul conturului)
            let (wa, wb) = if sg > 0.0 {
                (idx([xa, 0.0]), idx([xb, -lw]))
            } else {
                (idx([xa, s + lw]), idx([xb, s]))
            };
            let fa = vec![[xa, y0, 0.0], [xa, ye, 0.0], end, vtx];
            let fb = vec![[xb, ye, 0.0], [xb, y0, 0.0], vtx, end];
            faces.push(face(
                wa,
                al,
                if sg > 0.0 {
                    fa
                } else {
                    fa.into_iter().rev().collect()
                },
                &outline,
            ));
            faces.push(face(
                wb,
                al,
                if sg > 0.0 {
                    fb
                } else {
                    fb.into_iter().rev().collect()
                },
                &outline,
            ));
        }
        poly.extend([[c1[0], c1[1], 0.0], [c1[0], ym, h], [c0[0], ym, h]]);
        faces.push(face(wall0, al, poly, &outline));
        // pana pe această latură (cu ocolul pe aripă, dacă e sub coama ei)
        if let Some(px) = px {
            let yp = y0 + sg * px;
            if wing && px < w / 2.0 - 0.05 {
                let ye = y0 - sg * lw;
                purlins.push(vec![[0.0, yp], [xa + px, yp], [xa + px, ye]]);
                purlins.push(vec![[xb - px, ye], [xb - px, yp], [l, yp]]);
            } else {
                purlins.push(vec![[0.0, yp], [l, yp]]);
            }
        }
    }
    let roof = GeneratedRoof {
        slope_deg: al,
        slopes,
        outline,
        reflex: Vec::new(),
        faces,
        lines,
        max_height: h,
        max_depth: s / 2.0,
        purlin_rings: Vec::new(),
        area_plan: 0.0,
        area_true: 0.0,
    };
    Ok((roof, purlins))
}

/// Colțurile streașinii, câte unul pentru fiecare colț al conturului, la cota −`drop`: laturile
/// deplasate spre afară până la cota aceea (frontoanele rămân pe loc). `Err` = nu se poate închide.
fn eave_tips(roof: &GeneratedRoof, drop: f64) -> Result<Vec<P3>, String> {
    let o = &roof.outline;
    let n = o.len();
    // latura e: direcția, normala spre afară, cât iese
    let edges: Vec<([f64; 2], [f64; 2], f64)> = (0..n)
        .map(|e| {
            let (a, b) = (o[e], o[(e + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let t = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let slope = roof.slopes.get(e).copied().unwrap_or(roof.slope_deg);
            let out = if (slope - GABLE).abs() < 1e-9 {
                0.0
            } else {
                drop / slope.to_radians().tan()
            };
            (t, [t[1], -t[0]], out)
        })
        .collect();
    let mut tips = Vec::with_capacity(n);
    for i in 0..n {
        let (t1, n1, o1) = edges[(i + n - 1) % n];
        let (t2, n2, o2) = edges[i];
        let det = t1[0] * t2[1] - t1[1] * t2[0];
        let d = if det.abs() > 1e-6 {
            // punctul la distanțele o1 și o2 de cele două laturi
            [
                (o1 * n2[1] - o2 * n1[1]) / (n1[0] * n2[1] - n1[1] * n2[0]),
                (n1[0] * o2 - n2[0] * o1) / (n1[0] * n2[1] - n1[1] * n2[0]),
            ]
        } else if (o1 - o2).abs() < 1e-6 {
            [n1[0] * o1, n1[1] * o1]
        } else {
            return Err(format!(
                "laturile din colțul {} sunt în prelungire și au pante diferite",
                i + 1
            ));
        };
        tips.push([o[i][0] + d[0], o[i][1] + d[1], -drop]);
    }
    for (e, (t, _, _)) in edges.iter().enumerate() {
        let (a, b) = (tips[e], tips[(e + 1) % n]);
        if (b[0] - a[0]) * t[0] + (b[1] - a[1]) * t[1] < 0.1 {
            return Err(format!("e prea lungă pentru latura {}", e + 1));
        }
    }
    Ok(tips)
}

/// Structura spațială a unui acoperiș generat pe ape (patru ape / contur / aripă cu dolie).
/// `open_purlins` = pana ca linii deschise (altfel inelele închise ale acoperișului generat).
pub fn from_generated(
    roof: &GeneratedRoof,
    inp: &PurlinRoofInput,
    hip: &MemberDesign,
    actions: &TemplateActions,
    open_purlins: Option<&[Vec<[f64; 2]>]>,
) -> Result<TemplateModel, String> {
    let g: &RoofGeometry = &inp.geometry;
    let m = &inp.members;
    let rr = Some(DeflectionCategory::RaftersAndPurlins);
    let sections = vec![
        roof_section("Căpriori", &m.rafter, rr),
        roof_section("Căpriori de colț și dolii", hip, rr),
        roof_section("Coame și pane", &m.purlin, rr),
        roof_section("Popi", &m.post, None),
    ];
    let (s_raf, s_hip, s_pur, s_post) = (0, 1, 2, 3);
    let outline = &roof.outline;
    let nw = outline.len();
    let gable = |w: usize| (roof.slopes.get(w).copied().unwrap_or(0.0) - GABLE).abs() < 1e-9;
    let mut warnings = Vec::new();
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
    // colțul conturului de sub punctul p (la cota 0)
    let corner = |p: P3| {
        (p[2].abs() < 1e-6 && !tips.is_empty())
            .then(|| {
                outline
                    .iter()
                    .position(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 1e-3)
            })
            .flatten()
    };
    let to_tip = |p: P3| corner(p).map_or(p, |i| tips[i]);
    // un punct din plan pe un perete de streașină
    let on_eave_wall = |p: P3| {
        (0..nw).any(|w| {
            let (a, b) = (outline[w], outline[(w + 1) % nw]);
            !gable(w) && wc_common::geom::seg_dist([p[0], p[1]], a, b).0 < 1e-3
        })
    };
    let polygons: Vec<Vec<P3>> = roof
        .faces
        .iter()
        .map(|f| f.polygon.iter().map(|&p| to_tip(p)).collect())
        .collect();
    let mut segs: Vec<Seg> = Vec::new();
    let mut supports_at: Vec<P3> = Vec::new();

    // muchiile: coame, căpriori de colț, dolii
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
            s_pur
        } else {
            s_hip
        };
        segs.push(Seg {
            a: to_tip(l.a),
            b: to_tip(l.b),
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

    // căpriorii pe fiecare apă, perpendiculari pe perete, pe toată întinderea apei: de la perete
    // (sau de la dolie, ciungii) până la muchia de sus; cu streașină, încep de la marginea ei.
    // La un fronton, un căprior stă chiar pe marginea apei.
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
        let poly: Vec<[f64; 2]> = polygons[fi].iter().map(|p| [p[0], p[1]]).collect();
        let eave = -drop / tan;
        let along = |q: [f64; 2]| (q[0] - a[0]) * t[0] + (q[1] - a[1]) * t[1];
        let inward = |q: [f64; 2]| (q[0] - a[0]) * n[0] + (q[1] - a[1]) * n[1];
        let (smin, smax) = poly.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| {
            (lo.min(along(*q)), hi.max(along(*q)))
        });
        let lb_b = g.batten_spacing.filter(|x| *x > 0.0);
        let sp = g.rafter_spacing.max(0.1);
        // marginile ⟂ pe perete: frontoanele
        let verge = |s: f64| {
            (0..poly.len()).any(|i| {
                let (q0, q1) = (poly[i], poly[(i + 1) % poly.len()]);
                (along(q0) - s).abs() < 1e-6
                    && (along(q1) - s).abs() < 1e-6
                    && (inward(q1) - inward(q0)).abs() > 0.1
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
        for mut s0 in stations {
            // nu exact printr-un colț al apei
            if poly.iter().any(|q| (along(*q) - s0).abs() < 1e-4) {
                s0 += 2e-4;
            }
            // intersecțiile dreptei cu laturile apei, pe distanța de la perete
            let mut ds: Vec<f64> = Vec::new();
            for i in 0..poly.len() {
                let (q0, q1) = (poly[i], poly[(i + 1) % poly.len()]);
                let (u0, u1) = (along(q0) - s0, along(q1) - s0);
                if (u0 > 0.0) == (u1 > 0.0) {
                    continue;
                }
                let r = u0 / (u0 - u1);
                ds.push(inward(q0) + (inward(q1) - inward(q0)) * r);
            }
            ds.sort_by(f64::total_cmp);
            for pair in ds.chunks(2) {
                let &[mut d0, d1] = pair else { continue };
                if d1 - d0 < 0.05 {
                    continue;
                }
                let p = |d: f64| {
                    [
                        a[0] + t[0] * s0 + n[0] * d,
                        a[1] + t[1] * s0 + n[1] * d,
                        d * tan,
                    ]
                };
                if d0 < -1e-6 {
                    // în afara pereților (colțul streașinii) sau abia intrat peste perete: nu are
                    // al doilea reazem, streașina de acolo stă pe căpriorul de colț
                    if d1 < 0.3 || !on_eave_wall(p(0.0)) {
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
                    a: p(d0),
                    b: p(d1),
                    section: s_raf,
                    name: format!("{} {nraf}", if on_wall { "Căprior" } else { "Ciung" }),
                    hinge_a: on_valley,
                    hinge_b: true,
                    face: Some(fi),
                    restraint_z: Some(lb_b.unwrap_or(0.0)),
                });
                if on_wall {
                    supports_at.push(p(0.0));
                }
            }
        }
    }

    // pana intermediară (inelul) cu popii ei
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
                    section: s_pur,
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
    // popi sub coame (pana de coamă): la capete și la interaxul cadrelor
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
            section: s_post,
            name: format!("Pop {np}"),
            hinge_a: true,
            hinge_b: true,
            face: None,
            restraint_z: None,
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
        for &p in &supports_at {
            let t = dot3(sub3(p, s.a), d) / dot3(d, d);
            if t > 1e-6 && t < 1.0 - 1e-6 && dist3(lerp3(s.a, s.b, t), p) < 1e-3 {
                c.push(t);
            }
        }
    }
    let node_at = |b: &mut Builder, p: P3| -> usize {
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
    };
    let mut face_bars: Vec<Vec<usize>> = vec![Vec::new(); roof.faces.len()];
    for (i, s) in segs.iter().enumerate() {
        let mut ts = cuts[i].clone();
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() * dist3(s.a, s.b) < 1e-3);
        let ids: Vec<usize> = ts
            .iter()
            .map(|&t| node_at(&mut b, lerp3(s.a, s.b, t)))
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
        let nodes: Vec<usize> = polygons[fi].iter().map(|&p| node_at(&mut b, p)).collect();
        surfaces.push(Surface {
            name: format!("Apa {}", fi + 1),
            nodes,
            carriers: (!face_bars[fi].is_empty()).then(|| face_bars[fi].clone()),
            loads: loads.clone(),
            openings: Vec::new(),
            bracing: None,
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
                ..Default::default()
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
        warnings,
    })
}
