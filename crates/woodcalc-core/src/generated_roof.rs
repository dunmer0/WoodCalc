//! Șarpanta generată pe un contur oarecare de pereți (pante egale, regula de desen la 45°).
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
//! Muchiile înclinate care pornesc din interior (rare, la contururi complicate) nu se calculează
//! separat; sunt listate.

use serde::{Deserialize, Serialize};
use wc_ec5::MemberDesign;
use wc_roofgen::{generate, GeneratedRoof, LineKind};

use crate::beam_analysis::BeamAnalysis;
use crate::hip_roof::{hip_line, HipSupport, JackInfo, Plan};
use crate::roof::{
    analyze_purlin_roof, geo_err, AxialMember, PurlinRoofInput, RoofAnalysis, RoofError,
};
use crate::valley_roof::valley_line;

/// Conturul pereților (sub cosoroabe), în plan [m], în orice sens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofOutline {
    pub points: Vec<[f64; 2]>,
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
    pub jack: Option<BeamAnalysis>,
    pub jack_label: String,
    pub jacks: Vec<JackInfo>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneratedResult {
    pub roof: GeneratedRoof,
    pub checks: Vec<LineCheck>,
    /// Muchiile înclinate din interior, necalculate separat
    pub unchecked: Vec<usize>,
    pub max_utilization: f64,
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
    let roof = generate(&o.points, g.slope_deg, g.purlin_x).map_err(|e| geo_err(&e))?;
    let mut base = inp.clone();
    base.outline = None;
    base.hip = None;
    base.valley = None;
    // conturul închis nu are frontoane: vântul ca la acoperișul în patru ape (pante egale)
    base.hipped_wind = Some(crate::roof::HippedFace {
        other_slope_deg: g.slope_deg,
        near_hip: false,
    });
    base.geometry.span = 2.0 * roof.max_depth;
    if g.purlin_x.is_some_and(|px| px >= roof.max_depth - 0.1) {
        base.geometry.purlin_x = None;
    }
    let mut a = analyze_purlin_roof(&base)?;
    let tan = g.slope_deg.to_radians().tan();
    let mut checks = Vec::new();
    let mut unchecked = Vec::new();
    for (i, l) in roof.lines.iter().enumerate() {
        let corner = match (l.kind, l.from_corner) {
            (LineKind::Ridge, _) => continue,
            (_, Some(c)) => c,
            (_, None) => {
                unchecked.push(i);
                continue;
            }
        };
        let t = l.b[2] / tan;
        if t < 0.3 {
            continue;
        }
        let mut line_inp = base.clone();
        line_inp.geometry.purlin_x = g.purlin_x.filter(|px| *px < t - 0.1);
        match l.kind {
            LineKind::Hip => {
                let name = format!(
                    "Căprior de colț {} (colțul {})",
                    checks.len() + 1,
                    corner + 1
                );
                let h = hip_line(
                    &line_inp,
                    &o.hip,
                    &Plan::corner(t, g.slope_deg),
                    g.slope_deg,
                    "Pop la capătul de sus al căpriorului de colț",
                    1.0,
                )?;
                let max_utilization = [h.hip.max_utilization, h.ridge_end_post.max_utilization]
                    .into_iter()
                    .chain(h.purlin_corner_post.iter().map(|a| a.max_utilization))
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
                    jack: h.jack,
                    jack_label: h.jack_label,
                    jacks: h.jacks,
                    max_utilization,
                });
            }
            LineKind::Valley => {
                let name = format!("Dolie {} (colțul {})", checks.len() + 1, corner + 1);
                let d = |k: usize| {
                    roof.faces
                        .iter()
                        .find(|f| f.wall == l.faces[k])
                        .map_or(t, |f| f.depth.max(t))
                };
                let v = valley_line(&line_inp, &o.hip, t, d(0), d(1), 1)?;
                checks.push(LineCheck {
                    line: i,
                    kind: l.kind,
                    name,
                    analysis: v.valley,
                    supports: v.supports,
                    purlin_corner_post: v.purlin_corner_post,
                    top_post: v.top_post,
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
        assert_eq!(hips, 5);
        assert_eq!(valleys, 1);
        assert_eq!(gr.unchecked.len(), 1);
        assert!(gr.checks.iter().all(|c| c.analysis.max_utilization > 0.0));
        assert!(a.max_utilization >= gr.max_utilization);
    }
}
