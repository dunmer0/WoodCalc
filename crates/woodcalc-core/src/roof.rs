//! Șarpanta pe scaune (acoperiș în două ape, simetric), cu transmiterea încărcărilor în lanț:
//!
//! căprior → pane (intermediare și/sau de coamă) → popi și contrafișe.
//!
//! Model simplificat, fără FEM:
//! - căpriorul este o grindă continuă înclinată pe cosoroabă, pana intermediară și pana de coamă,
//!   cu consolă la streașină; fără pană de coamă, capătul de sus se consideră liber (consolă),
//!   ceea ce este acoperitor pentru moment (sprijinirea reciprocă la coamă este neglijată);
//! - pana primește, pentru fiecare acțiune, reacțiunea verticală caracteristică a căpriorului
//!   împărțită la interax (încărcare liniară); componenta orizontală (vânt) se neglijează;
//! - pana este o grindă continuă pe popi, cu reazeme suplimentare în vârful contrafișelor;
//! - popul preia reacțiunea penei din dreptul lui plus componenta verticală a contrafișelor
//!   (compresiune centrică, flambaj pe înălțimea popului); contrafișa preia R / sin β.
//!
//! Combinațiile CR 0 se fac separat pentru fiecare element, cu aceleași acțiuni.

pub mod answer;
pub mod collar_wall;
pub mod generated;
pub mod hip;
pub mod pair;
pub mod purlin_lateral;
pub mod valley;
pub mod wall_plate;

mod model;
mod plates;
mod post_line;
mod purlins;
mod rafters;
mod ridge_collar;
#[cfg(test)]
pub(crate) mod tests;
mod types;
mod wind;

pub use model::*;
pub use post_line::*;
pub use ridge_collar::*;
pub use types::*;
pub use wind::*;

use wc_ec5::MemberDesign;
use wc_statics::LoadDirection;

use crate::beam_analysis::{ElementLoad, LoadSpec};
use crate::panel::PanelGirder;

/// Forța din zăpada atârnată la capătul streașinii [kN pe căprior], pentru factorul de formă dat.
fn eave_snow_load(inp: &PurlinRoofInput, factor: f64) -> Option<f64> {
    let g = &inp.geometry;
    if !g.eave_snow || g.overhang <= 0.0 || !inp.auto_snow {
        return None;
    }
    let site = inp.snow?;
    let s = site.roof_load(wc_loads::snow::mu1(g.slope_deg, site.snow_guards) * factor);
    Some(wc_loads::snow::eave_overhang(s) * g.rafter_spacing)
}

fn eave_point(action: usize, value: f64) -> ElementLoad {
    ElementLoad {
        action,
        load: LoadSpec::Point {
            value,
            x: 0.0,
            direction: LoadDirection::GravityLength,
        },
    }
}

/// Intrarea echivalentă pentru o față a panoului.
fn panel_face_input(inp: &PurlinRoofInput, p: &RoofPanel) -> PurlinRoofInput {
    let mut f = inp.clone();
    f.panel = None;
    f.geometry.rafter_spacing = inp.geometry.rafter_spacing / 2.0;
    let r = &inp.members.rafter;
    f.members.rafter.section = r.section.widened(p.per_face.max(1) as f64);
    f
}
/// La panoul Vierendeel căpriorul este format din toate piesele feței de sus, iar cleștii stau
/// pe ambele fețe: întoarce grinda panoului (dacă există) și piesa cleștilor.
fn panel_members(inp: &PurlinRoofInput) -> (Option<PanelGirder>, MemberDesign) {
    match &inp.panel {
        Some(RoofPanel {
            per_face,
            girder: Some(gd),
        }) => {
            let mut gd = gd.clone();
            gd.lines = (*per_face).max(1);
            let mut c = inp.members.collar.clone();
            c.section = c.section.widened(2.0);
            (Some(gd), c)
        }
        _ => (None, inp.members.collar.clone()),
    }
}

/// Calculul șarpantei pe scaune, în lanț: căprior, pane cu popi și contrafișe, clești,
/// cosoroabe, îmbinări; la sfârșit colțurile (coame înclinate) și doliile, dacă există.
pub fn analyze_purlin_roof(inp: &PurlinRoofInput) -> Result<RoofAnalysis, RoofError> {
    if let Some(o) = &inp.outline {
        return generated::analyze_generated(inp, o);
    }
    // apele lungi ale acoperișului în patru ape: vântul pe zonele F … N
    if let (Some(h), None) = (&inp.hip, inp.hipped_wind) {
        let mut i2 = inp.clone();
        i2.hipped_wind = Some(HippedFace {
            other_slope_deg: h.end_slope_deg.unwrap_or(inp.geometry.slope_deg),
            near_hip: false,
        });
        return analyze_purlin_roof(&i2);
    }
    if let Some(p) = inp.panel.as_ref().filter(|p| p.girder.is_none()) {
        return analyze_purlin_roof(&panel_face_input(inp, p));
    }
    let g = &inp.geometry;
    let (panel_girder, collar_member) = panel_members(inp);
    let (rafter_beam, purlin_idx, ridge_idx) = rafter_model(g)?;

    let raf = rafters::analyze_rafters(inp, &rafter_beam, panel_girder.as_ref(), &collar_member)?;
    let (layout, mut purlins) =
        purlins::analyze_purlins(inp, &raf.rafter, raf.right.as_ref(), purlin_idx, ridge_idx)?;
    // cleștii de sub popii de coamă
    let ridge_collar = if g.ridge_post_on_collar && purlins.len() >= 2 {
        Some(ridge_collars(
            inp,
            &mut purlins,
            &layout,
            &raf.rafter,
            &raf.member,
        )?)
    } else {
        None
    };
    let wall_plates = plates::wall_plates(inp, &raf, &layout, ridge_collar.as_ref(), &purlins);
    // la panou sunt doi clești (câte unul pe fiecare față): prinderea se verifică pe unul
    let collar_faces = if panel_girder.is_some() { 2.0 } else { 1.0 };
    let mut joints = plates::joints(
        inp,
        &raf,
        panel_girder.as_ref(),
        &wall_plates,
        ridge_collar.as_ref(),
        &purlins,
        collar_faces,
    );
    let collar_wall = plates::collar_wall(inp, &raf, &wall_plates, collar_faces)?;
    if let Some(cw) = &collar_wall {
        joints.extend(cw.joints.iter().cloned());
    }
    let hip = match &inp.hip {
        Some(h) => Some(hip::analyze_hip(inp, h)?),
        None => None,
    };
    let valley = match &inp.valley {
        Some(v) => Some(valley::analyze_valley(inp, v)?),
        None => None,
    };
    let mut out = RoofAnalysis {
        rafter: raf.rafter,
        purlins,
        max_utilization: 0.0,
        ok: false,
        rafter_wind: raf.wind,
        wind_e: raf.wind_e,
        layout,
        rafter_right: raf.right,
        collar: raf.collar,
        collar2: raf.collar2,
        thrust: raf.thrust,
        wall_plates,
        joints,
        collar_wall,
        hip,
        ridge_collar,
        valley,
        generated: None,
    };
    out.max_utilization = worst_utilization(&out);
    out.ok = out.max_utilization <= 1.0 + 1e-9;
    Ok(out)
}

/// Cel mai mare grad de utilizare din toată șarpanta.
fn worst_utilization(r: &RoofAnalysis) -> f64 {
    let RoofAnalysis {
        rafter,
        purlins,
        rafter_right,
        collar,
        collar2,
        wall_plates,
        joints,
        collar_wall,
        ridge_collar,
        hip,
        valley,
        ..
    } = r;
    purlins
        .iter()
        .flat_map(|p| {
            std::iter::once(p.analysis.max_utilization)
                .chain(p.posts.iter().map(|a| a.max_utilization))
                .chain(
                    p.posts
                        .iter()
                        .filter_map(|a| a.sill.as_ref().map(|s| s.max_utilization)),
                )
                .chain(p.braces.iter().map(|a| a.max_utilization))
        })
        .chain(rafter_right.iter().map(|r| r.max_utilization))
        .chain(collar.iter().map(|c| c.max_utilization))
        .chain(collar2.iter().map(|c| c.max_utilization))
        .chain(wall_plates.iter().map(|c| c.max_utilization))
        .chain(joints.iter().map(|j| j.report.max_utilization))
        .chain(collar_wall.iter().map(|c| c.max_utilization))
        .chain(
            ridge_collar
                .iter()
                .map(|c| c.member.max_utilization.max(c.rafter.max_utilization)),
        )
        .chain(hip.iter().map(|h| h.max_utilization))
        .chain(valley.iter().map(|v| v.max_utilization))
        .fold(rafter.max_utilization, f64::max)
}
