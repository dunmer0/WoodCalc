//! Șarpanta pe scaune (două ape) transformată în structură spațială liberă: căpriori, pane,
//! popi, contrafișe și clești pe axele lor, cu încărcările pe cele două ape. Modelul rezultat
//! se editează apoi ca orice structură desenată.
//!
//! Alegerile de modelare (se pot schimba pe fiecare bară după conversie):
//! - axele barelor se intersectează (fără excentricitățile dintre căprior, pană și pop);
//!   cota 0 = axa căpriorului în dreptul axei peretelui (cosoroaba nu e modelată);
//! - căpriorii reazemă articulat pe pereți și sunt continui peste pane, afară de înnădirea pe
//!   pană / Gerber; la pana de coamă sunt articulați. Cu pană de coamă, peretele apei B nu ține
//!   căpriorul pe orizontală (fără împingere în pereți, ca în calculul 2D); altfel ambii
//!   pereți îl țin (X, Y, Z);
//! - fără pană de coamă și cu articulație la coamă, nodul de coamă e ținut pe X (astereala /
//!   șipcile țin cadrele în lung);
//! - popii sunt articulați la bază și sub pană, contrafișele și cleștii articulați la capete;
//! - pana e continuă pe toată lungimea;
//! - căpriorii sunt ținuți din plan de șipci / astereală (β_z), ca în calculul șarpantei.

use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{MemberDesign, Stability};
use wc_frame3d::Support;

use crate::roof::{roof_layout, PurlinRoofInput, RafterJoint};
use crate::structure3d::{SectionGroup, Surface};
use crate::structure3d_templates::{
    roof_loads, sorted_unique, Builder, TemplateActions, TemplateModel,
};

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

/// Structura spațială a unei șarpante pe scaune (două ape).
pub fn from_purlin_roof(
    inp: &PurlinRoofInput,
    actions: &TemplateActions,
) -> Result<TemplateModel, String> {
    if inp.panel.is_some() || inp.collar_wall.is_some() {
        return Err("deocamdată nu se transformă în structură 3D șarpanta din panouri sau cea cu clești pe pereți".into());
    }
    if let Some(v) = &inp.valley {
        let (roof, purlins) = crate::structure3d_faces::valley_roof(inp)?;
        return crate::structure3d_faces::from_generated(
            &roof,
            inp,
            &v.valley,
            actions,
            Some(&purlins),
        );
    }
    if let Some(roof) = crate::structure3d_faces::generated_for(inp)? {
        let hip = inp
            .outline
            .as_ref()
            .map(|o| &o.hip)
            .or(inp.hip.as_ref().map(|h| &h.hip))
            .unwrap_or(&inp.members.rafter);
        return crate::structure3d_faces::from_generated(&roof, inp, hip, actions, None);
    }
    let g = &inp.geometry;
    let lay = roof_layout(g).map_err(|e| e.to_string())?;
    let (span, half, tan) = (g.span, g.half(), g.tan());
    if !(span > 0.5 && tan > 1e-3) {
        return Err("deschiderea sau panta șarpantei e prea mică".into());
    }
    let len = lay.purlin_length;
    let ov = g.overhang.max(0.0);
    let m = &inp.members;
    let rr = Some(DeflectionCategory::RaftersAndPurlins);
    let sections = vec![
        sec("Căpriori", &m.rafter, rr),
        sec("Pane", &m.purlin, rr),
        sec("Popi", &m.post, None),
        sec("Contrafișe", &m.brace, None),
        sec("Clești", &m.collar, None),
    ];
    let (s_raf, s_pur, s_post, s_brace, s_col) = (0, 1, 2, 3, 4);
    let mut b = Builder {
        nodes: Vec::new(),
        bars: Vec::new(),
    };
    let mut supports: Vec<Support> = Vec::new();

    let purlin_x = g.purlin_x.filter(|x| *x > 0.05 && *x < half - 0.05);
    let ridge_purlin = g.ridge_purlin && !g.ridge_hinge;
    let collars: Vec<f64> = [g.collar_x(), g.collar2_x()]
        .into_iter()
        .flatten()
        .filter(|c| c.is_finite() && *c >= 0.0 && *c < half - 0.05)
        .collect();
    let gerber = match (g.rafter_joint, purlin_x) {
        (RafterJoint::Gerber { offset }, Some(px))
            if px + offset > 0.05 && px + offset < half - 0.05 =>
        {
            Some(px + offset)
        }
        _ => None,
    };
    // pozițiile pe orizontală, de la peretele apei, ale nodurilor căpriorului
    let mut vs = vec![0.0, half];
    if ov > 1e-6 {
        vs.push(-ov);
    }
    vs.extend(purlin_x);
    vs.extend(gerber);
    vs.extend(collars.iter().copied());
    let vs = sorted_unique(vs, -ov, half);
    let z = |v: f64| v * tan;
    // y în model pentru apa A (y = v) și B (y = span − v)
    let ys = |side: usize, v: f64| if side == 0 { v } else { span - v };

    let mut rafter_bars: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    let mut corners: [[usize; 4]; 2] = [[0; 4]; 2];
    let nr = lay.rafters.len();
    for (ri, &x) in lay.rafters.iter().enumerate() {
        let mut top_shared = None;
        for side in 0..2 {
            let mut ids: Vec<usize> = Vec::with_capacity(vs.len());
            for &v in &vs {
                let at_top = (v - half).abs() < 1e-9;
                let n = if at_top && !ridge_purlin && !g.ridge_hinge {
                    // capete libere la coamă: un nod pentru fiecare apă
                    b.nodes.push(wc_frame3d::Node {
                        x,
                        y: ys(side, v),
                        z: z(v),
                    });
                    b.nodes.len() - 1
                } else {
                    b.node(x, ys(side, v), z(v))
                };
                if at_top {
                    top_shared = Some(n);
                }
                ids.push(n);
            }
            let foot = ids[vs.iter().position(|v| v.abs() < 1e-9).unwrap()];
            // cu pană de coamă, ca în calculul șarpantei: căpriorii nu împing în pereți sub
            // încărcări verticale; peretele apei A ține căpriorul pe orizontală, cel al apei B
            // doar pe verticală și în lung (altfel nodul comun de la coamă ar face un arc)
            supports.push(if side == 1 && ridge_purlin {
                Support {
                    node: foot,
                    ux: true,
                    uz: true,
                    ..Default::default()
                }
            } else {
                Support::pinned(foot)
            });
            let label = format!("Căprior {}{}", if side == 0 { "A" } else { "B" }, ri + 1);
            for w in 0..ids.len() - 1 {
                let (va, vb) = (vs[w], vs[w + 1]);
                let mut hj = false;
                let mut hi = false;
                // articulația la coamă (pe pană sau între căpriori)
                if w == ids.len() - 2 && (ridge_purlin || g.ridge_hinge) {
                    hj = true;
                }
                if matches!(g.rafter_joint, RafterJoint::OverPurlin)
                    && purlin_x.is_some_and(|px| (vb - px).abs() < 1e-9)
                {
                    hj = true;
                }
                if gerber.is_some_and(|gv| (va - gv).abs() < 1e-9) {
                    hi = true;
                }
                let k = b.bar(
                    format!("{label} · {}", w + 1),
                    ids[w],
                    ids[w + 1],
                    s_raf,
                    hi,
                    hj,
                );
                // din plan: ținut de șipci (la distanța lor) sau de astereala continuă, ca în
                // calculul șarpantei; deversarea rămâne pe lungimea barei (talpa de jos e liberă)
                let lb = (vb - va) / g.slope_deg.to_radians().cos();
                b.bars[k].beta_z = g
                    .batten_spacing
                    .filter(|x| *x > 0.0)
                    .map_or(0.0, |x| (x / lb).min(1.0));
                rafter_bars[side].push(k);
            }
            if ri == 0 {
                corners[side][0] = ids[0];
                corners[side][3] = *ids.last().unwrap();
            }
            if ri == nr - 1 {
                corners[side][1] = ids[0];
                corners[side][2] = *ids.last().unwrap();
            }
        }
        // fără pană de coamă, cadrele sunt ținute în lung la coamă
        if g.ridge_hinge && !ridge_purlin {
            if let Some(n) = top_shared {
                supports.push(Support {
                    node: n,
                    ux: true,
                    ..Default::default()
                });
            }
        }
        // cleștii: între cei doi căpriori, la cota lor
        for &c in &collars {
            let (na, nb) = (b.node(x, c, z(c)), b.node(x, span - c, z(c)));
            b.bar(format!("Clește {}", ri + 1), na, nb, s_col, true, true);
        }
    }

    // pane, popi, contrafișe
    let bo = lay.brace_offset.max(0.0);
    let brace_drop = bo * lay.brace_angle_deg.to_radians().tan();
    let mut lines: Vec<(f64, f64, &str)> = Vec::new(); // (y, înălțimea popului, nume)
    if let Some(px) = purlin_x {
        let hp = g.post_height_purlin.unwrap_or(z(px));
        lines.push((px, hp, "A"));
        lines.push((span - px, hp, "B"));
    }
    if ridge_purlin {
        lines.push((half, g.post_height_ridge.unwrap_or(z(half)), "coamă"));
    }
    for (y, hp, tag) in lines {
        let zp = z(y.min(span - y));
        let mut xs: Vec<f64> = lay.rafters.clone();
        xs.push(0.0);
        xs.push(len);
        for p in &lay.posts {
            xs.push(p.x);
            if bo > 0.0 {
                if p.brace_left {
                    xs.push(p.x - bo);
                }
                if p.brace_right {
                    xs.push(p.x + bo);
                }
            }
        }
        let xs = sorted_unique(xs, 0.0, len);
        let ids: Vec<usize> = xs.iter().map(|&x| b.node(x, y, zp)).collect();
        let name = if tag == "coamă" {
            "Pană de coamă".to_string()
        } else {
            format!("Pană {tag}")
        };
        b.chain(&name, &ids, s_pur, false);
        let hp = hp.max(0.3);
        for (k, p) in lay.posts.iter().enumerate() {
            let top = b.node(p.x, y, zp);
            let base = b.node(p.x, y, zp - hp);
            supports.push(Support::pinned(base));
            let pname = format!("Pop {tag}{}", k + 1);
            let braces: Vec<(f64, &str)> = [(p.brace_left, -bo, "s"), (p.brace_right, bo, "d")]
                .into_iter()
                .filter(|(on, d, _)| *on && bo > 0.0 && p.x + d > -1e-9 && p.x + d < len + 1e-9)
                .map(|(_, d, t)| (p.x + d, t))
                .collect();
            if !braces.is_empty() && brace_drop > 0.05 && brace_drop < hp - 0.05 {
                let nb = b.node(p.x, y, zp - brace_drop);
                b.bar(format!("{pname} · 1"), base, nb, s_post, true, false);
                b.bar(format!("{pname} · 2"), nb, top, s_post, false, true);
                for (xb, t) in braces {
                    let nt = b.node(xb, y, zp);
                    b.bar(
                        format!("Contrafișă {tag}{}{t}", k + 1),
                        nb,
                        nt,
                        s_brace,
                        true,
                        true,
                    );
                }
            } else {
                b.bar(pname, base, top, s_post, true, true);
            }
        }
    }

    let loads = roof_loads(actions, inp.dead_load);
    let surfaces = (0..2)
        .map(|side| Surface {
            name: format!("Apa {}", if side == 0 { "A" } else { "B" }),
            nodes: corners[side].to_vec(),
            carriers: Some(rafter_bars[side].clone()),
            loads: loads.clone(),
        })
        .collect();
    Ok(TemplateModel {
        nodes: b.nodes,
        bars: b.bars,
        sections,
        supports,
        surfaces,
    })
}
