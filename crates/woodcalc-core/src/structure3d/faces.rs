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

mod frame;
use frame::Shape;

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
    let mut warnings = Vec::new();
    let shape = Shape::new(roof, g, &mut warnings);

    let mut segs: Vec<Seg> = Vec::new();
    let mut supports_at: Vec<P3> = Vec::new();
    shape.edges(&mut segs, &mut supports_at);
    shape.rafters(&mut segs, &mut supports_at);
    let mut posts = shape.purlins(open_purlins, &mut segs);
    shape.ridge_posts(&mut posts);
    frame::posts(posts, &mut segs, &mut supports_at);

    let mut b = Builder {
        nodes: Vec::new(),
        bars: Vec::new(),
    };
    let cuts = frame::cuts(&segs, &supports_at);
    let face_bars = shape.bars(&segs, &cuts, &mut b);
    let mut supports = frame::supports(supports_at, &mut b);
    let surfaces = shape.surfaces(&face_bars, roof_loads(actions, inp.dead_load), &mut b);
    frame::hold_unused(&b, &mut supports);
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
