//! Șarpanta generată pe un contur oarecare de pereți: fiecare perete cu panta lui (implicit panta
//! șarpantei, 90° = fronton); la pante egale muchiile sunt la 45° la colțurile drepte.
//!
//! Geometria vine din `wc-roofgen` (scheletul drept al conturului). Calculul refolosește
//! elementele existente:
//! - căpriorul curent și penele: șarpanta pe scaune cu deschiderea 2 × cea mai adâncă apă (căpriorul
//!   cel mai lung), cu datele șarpantei (pane, popi, încărcări, secțiuni);
//! - fiecare căprior de colț care pornește dintr-un colț al conturului: ca la acoperișul în 4 ape, cu
//!   ciungii de pe cele două ape până la capătul lui de sus;
//! - fiecare dolie care pornește dintr-un colț intrând: ca la dolia unei aripi, cu ciungii urcând
//!   până la muchia de sus a fiecărei ape.
//!
//! - muchiile înclinate care pornesc din interiorul acoperișului: aceeași schemă, prelungite în
//!   calcul până la un colț virtual; se încarcă doar porțiunea reală, cu ciungi lungi până la
//!   pereți (acoperitor), iar sub capătul de jos se verifică un pop.

use serde::{Deserialize, Serialize};
use wc_ec5::MemberDesign;
use wc_roofgen::{generate_slopes, GeneratedRoof, LineKind, GABLE};

use crate::beam_analysis::BeamAnalysis;
use crate::roof::hip::{hip_line, HipSupport, JackInfo, Plan};
use crate::roof::valley::{valley_line_g, ValleyGeom};
use crate::roof::{
    analyze_purlin_roof, geo_err, AxialMember, PurlinRoofInput, RoofAnalysis, RoofError,
};

/// Conturul pereților (sub cosoroabe), în plan [m], în orice sens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofOutline {
    pub points: Vec<[f64; 2]>,
    /// Panta fiecărui perete (de la punctul i la i+1) [°]: `None` = panta șarpantei, 90 = fronton
    #[serde(default)]
    pub slopes: Vec<Option<f64>>,
    /// Căpriorii de colț și de dolie
    pub hip: MemberDesign,
}

/// Verificarea unei muchii (căprior de colț sau de dolie) cu ciungii ei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineCheck {
    /// Indexul muchiei în `GeneratedRoof::lines`
    pub line: usize,
    pub kind: LineKind,
    pub name: String,
    pub analysis: BeamAnalysis,
    pub supports: Vec<HipSupport>,
    pub purlin_corner_post: Option<AxialMember>,
    pub top_post: AxialMember,
    /// Muchie din interior: popul de sub capătul de jos
    #[serde(default)]
    pub bottom_post: Option<AxialMember>,
    pub jack: Option<BeamAnalysis>,
    pub jack_label: String,
    pub jacks: Vec<JackInfo>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneratedResult {
    pub roof: GeneratedRoof,
    pub checks: Vec<LineCheck>,
    /// Muchiile înclinate prea scurte ca să fie calculate separat
    pub unchecked: Vec<usize>,
    pub max_utilization: f64,
    /// Apa pe care s-au calculat căpriorul curent, penele și popii: panta și proiecția ei [°, m]
    #[serde(default)]
    pub rafter_slope_deg: f64,
    #[serde(default)]
    pub rafter_depth: f64,
}

/// Calculul șarpantei pe contur: întoarce analiza șarpantei pe scaune echivalente (căpriorul cel
/// mai lung, pane, popi) cu rezultatul generat atașat.
pub fn analyze_generated(
    inp: &PurlinRoofInput,
    o: &RoofOutline,
) -> Result<RoofAnalysis, RoofError> {
    if inp.panel.is_some() {
        return Err(geo_err(
            "conturul generat nu se poate folosi la panouri PAECO",
        ));
    }
    let g = &inp.geometry;
    let n_walls = {
        let p = &o.points;
        let closed = p.len() > 1 && {
            let (f, l) = (p[0], p[p.len() - 1]);
            (f[0] - l[0]).hypot(f[1] - l[1]) < 1e-9
        };
        p.len() - usize::from(closed)
    };
    let slopes: Vec<f64> = (0..n_walls)
        .map(|i| o.slopes.get(i).copied().flatten().unwrap_or(g.slope_deg))
        .collect();
    // pana intermediară: aceeași cotă pe toate apele (cea de pe panta acoperișului)
    let pz = g.purlin_x.map(|px| px * g.tan());
    let roof = generate_slopes(&o.points, &slopes, pz).map_err(|e| geo_err(&e))?;
    let gable = |w: usize| (roof.slopes[w] - GABLE).abs() < 1e-9;
    let any_gable = (0..roof.slopes.len()).any(gable);
    let min_slope = roof.slope_deg;

    // căpriorul curent: pe fiecare pantă, apa cea mai adâncă; se păstrează cea mai solicitată
    let mut deepest: Vec<(f64, f64)> = Vec::new();
    for f in &roof.faces {
        if gable(f.wall) || f.depth < 0.3 {
            continue;
        }
        match deepest
            .iter_mut()
            .find(|(a, _)| (a - f.slope_deg).abs() < 1e-9)
        {
            Some(d) => d.1 = d.1.max(f.depth),
            None => deepest.push((f.slope_deg, f.depth)),
        }
    }
    let base_for = |slope: f64, depth: f64| {
        let mut base = inp.clone();
        base.outline = None;
        base.hip = None;
        base.valley = None;
        // fără frontoane conturul e închis ca la acoperișul în patru ape
        base.hipped_wind = (!any_gable).then_some(crate::roof::HippedFace {
            other_slope_deg: min_slope,
            near_hip: false,
        });
        base.geometry.slope_deg = slope;
        base.geometry.span = 2.0 * depth;
        let tan = slope.to_radians().tan();
        base.geometry.purlin_x = pz.map(|z| z / tan).filter(|px| *px < depth - 0.1);
        base
    };
    let mut best: Option<(RoofAnalysis, PurlinRoofInput)> = None;
    for &(slope, depth) in &deepest {
        let base = base_for(slope, depth);
        let a = analyze_purlin_roof(&base)?;
        if best
            .as_ref()
            .is_none_or(|b| a.max_utilization > b.0.max_utilization)
        {
            best = Some((a, base));
        }
    }
    let (mut a, base) = best.ok_or_else(|| geo_err("acoperișul nu are nicio apă"))?;

    let mut checks = Vec::new();
    let mut unchecked = Vec::new();
    for (i, l) in roof.lines.iter().enumerate() {
        if l.kind == LineKind::Ridge {
            continue;
        }
        let (w0, w1) = (l.faces[0], l.faces[1]);
        let (a0, a1) = (roof.slopes[w0], roof.slopes[w1]);
        let (t0, t1) = (a0.to_radians().tan(), a1.to_radians().tan());
        // capătul de sus și, la muchiile din interior, fracțiunea de unde începe muchia reală
        let z = l.b[2];
        let from = if l.from_corner.is_some() {
            0.0
        } else {
            l.a[2] / z
        };
        if z / t0.min(t1) < 0.3 || from > 0.9 {
            unchecked.push(i);
            continue;
        }
        // lungimea în plan a muchiei prelungite până la cosoroabe
        let plan_full = l.plan_length / (1.0 - from);
        let mut line_inp = base.clone();
        line_inp.geometry.slope_deg = a0;
        line_inp.geometry.purlin_x = pz.map(|zp| zp / t0).filter(|px| *px < z / t0 - 0.1);
        let place = match l.from_corner {
            Some(c) => format!("colțul {}", c + 1),
            None => "din interior".to_string(),
        };
        match l.kind {
            LineKind::Hip => {
                let name = format!("Căprior de colț {} ({place})", checks.len() + 1);
                let plan = Plan {
                    half: z / t0,
                    tan: t0,
                    height: z,
                    end_run: z / t1,
                    ridge_length: 1.0,
                    hip_plan: plan_full,
                    hip_slope: z.atan2(plan_full).to_degrees(),
                };
                let h = hip_line(
                    &line_inp,
                    &o.hip,
                    &plan,
                    a1,
                    "Pop la capătul de sus al căpriorului de colț",
                    1.0,
                    from,
                )?;
                let max_utilization = [h.hip.max_utilization, h.ridge_end_post.max_utilization]
                    .into_iter()
                    .chain(h.purlin_corner_post.iter().map(|a| a.max_utilization))
                    .chain(h.bottom_post.iter().map(|a| a.max_utilization))
                    .chain(h.jack.iter().map(|a| a.max_utilization))
                    .fold(0.0, f64::max);
                checks.push(LineCheck {
                    line: i,
                    kind: l.kind,
                    name,
                    analysis: h.hip,
                    supports: h.hip_supports,
                    purlin_corner_post: h.purlin_corner_post,
                    top_post: h.ridge_end_post,
                    bottom_post: h.bottom_post,
                    jack: h.jack,
                    jack_label: h.jack_label,
                    jacks: h.jacks,
                    max_utilization,
                });
            }
            LineKind::Valley => {
                let name = format!("Dolie {} ({place})", checks.len() + 1);
                let d = |w: usize, e: f64| {
                    roof.faces
                        .iter()
                        .find(|f| f.wall == w)
                        .map_or(e, |f| f.depth.max(e))
                };
                let (e0, e1) = (z / t0, z / t1);
                let vg = ValleyGeom {
                    e: [e0, e1],
                    depth: [d(w0, e0), d(w1, e1)],
                    slope: [a0, a1],
                    plan: plan_full,
                    height: z,
                    from,
                };
                let v = valley_line_g(&line_inp, &o.hip, &vg, 1)?;
                checks.push(LineCheck {
                    line: i,
                    kind: l.kind,
                    name,
                    analysis: v.valley,
                    supports: v.supports,
                    purlin_corner_post: v.purlin_corner_post,
                    top_post: v.top_post,
                    bottom_post: v.bottom_post,
                    jack: v.jack,
                    jack_label: v.jack_label,
                    jacks: v.jacks,
                    max_utilization: v.max_utilization,
                });
            }
            LineKind::Ridge => {}
        }
    }
    let max_utilization = checks.iter().map(|c| c.max_utilization).fold(0.0, f64::max);
    a.max_utilization = a.max_utilization.max(max_utilization);
    a.ok = a.max_utilization <= 1.0 + 1e-9;
    a.generated = Some(GeneratedResult {
        roof,
        checks,
        unchecked,
        max_utilization,
        rafter_slope_deg: base.geometry.slope_deg,
        rafter_depth: base.geometry.span / 2.0,
    });
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roof::tests::{geom, input};
    use wc_common::ServiceClass;
    use wc_ec5::Stability;
    use wc_materials::{RectSection, StrengthClass};

    #[test]
    fn l_shaped_house() {
        let mut g = geom();
        g.slope_deg = 35.0;
        g.overhang = 0.5;
        g.rafter_spacing = 0.9;
        g.purlin_x = Some(2.0);
        g.post_height_ridge = None;
        let mut inp = input(g);
        inp.outline = Some(RoofOutline {
            points: vec![
                [0.0, 0.0],
                [6.0, 0.0],
                [6.0, 6.0],
                [12.0, 6.0],
                [12.0, 14.0],
                [0.0, 14.0],
            ],
            slopes: vec![],
            hip: MemberDesign {
                material: StrengthClass::C24,
                section: RectSection::mm(120.0, 220.0),
                service_class: ServiceClass::SC2,
                k_sys: 1.0,
                stability: Stability::default(),
                bearing: None,
            },
        });
        let a = analyze_purlin_roof(&inp).unwrap();
        let gr = a.generated.expect("acoperișul generat");
        // căpriorul cel mai lung: apa de 4 m → deschiderea echivalentă 8 m
        assert!((gr.roof.max_depth - 4.0).abs() < 1e-9);
        let hips = gr.checks.iter().filter(|c| c.kind == LineKind::Hip).count();
        let valleys = gr
            .checks
            .iter()
            .filter(|c| c.kind == LineKind::Valley)
            .count();
        // 5 din colțuri + muchia din interior, cu popul de sub capătul ei de jos
        assert_eq!(hips, 6);
        assert_eq!(valleys, 1);
        assert!(gr.unchecked.is_empty());
        let inner = gr
            .checks
            .iter()
            .find(|c| c.bottom_post.is_some())
            .expect("muchia din interior");
        assert!(inner.name.contains("din interior"));
        assert!(inner.analysis.max_utilization > 0.0);
        assert!(gr.checks.iter().all(|c| c.analysis.max_utilization > 0.0));
        assert!(a.max_utilization >= gr.max_utilization);
    }

    #[test]
    fn gables_and_steeper_wing() {
        let mut g = geom();
        g.slope_deg = 35.0;
        g.overhang = 0.5;
        g.rafter_spacing = 0.9;
        g.purlin_x = Some(2.0);
        g.post_height_ridge = None;
        let mut inp = input(g);
        inp.outline = Some(RoofOutline {
            points: vec![
                [0.0, 0.0],
                [6.0, 0.0],
                [6.0, 6.0],
                [12.0, 6.0],
                [12.0, 14.0],
                [0.0, 14.0],
            ],
            // aripa în fronton, peretele din dreapta al corpului principal la 45°
            slopes: vec![Some(90.0), None, None, Some(45.0), None, None],
            hip: MemberDesign {
                material: StrengthClass::C24,
                section: RectSection::mm(120.0, 220.0),
                service_class: ServiceClass::SC2,
                k_sys: 1.0,
                stability: Stability::default(),
                bearing: None,
            },
        });
        let a = analyze_purlin_roof(&inp).unwrap();
        let gr = a.generated.expect("acoperișul generat");
        assert_eq!(gr.roof.slopes[0], 90.0);
        // la fronton nu e căprior de colț
        assert!(gr.checks.iter().all(|c| {
            let l = &gr.roof.lines[c.line];
            l.faces[0] != 0 && l.faces[1] != 0
        }));
        assert_eq!(
            gr.checks
                .iter()
                .filter(|c| c.kind == LineKind::Valley)
                .count(),
            1
        );
        assert!(gr.checks.iter().all(|c| c.analysis.max_utilization > 0.0));
    }
}
