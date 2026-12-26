//! Cosoroabele șarpantei, îmbinările ei și cleștele prins în montanții pereților.

use wc_actions::Action;
use wc_common::units::{in_kn, in_mm};

use crate::beam_analysis::BeamAnalysis;
use crate::joints::{roof_joints, RoofJointResult, RoofJointSources};
use crate::panel::PanelGirder;
use crate::roof::collar_wall::{analyze_collar_wall, CollarWallResult};
use crate::roof::rafters::Rafters;
use crate::roof::wall_plate::{check_wall_plate, WallPlateResult};

use super::*;

/// Cosoroabele: una singură la căpriorul pe pane, stânga și dreapta la perechea de căpriori.
pub(super) fn wall_plates(
    inp: &PurlinRoofInput,
    raf: &Rafters,
    layout: &RoofLayout,
    ridge_collar: Option<&RidgeCollar>,
    purlins: &[PurlinResult],
) -> Vec<WallPlateResult> {
    let g = &inp.geometry;
    // căpriorul scaunului cu pop de coamă pe clește aduce în plus forța din cadrul scaunului
    let scaun_extra = |acts: &[Action]| -> Option<(Vec<f64>, Vec<f64>)> {
        let rc = ridge_collar?;
        let ra = &purlins.last()?.analysis.actions;
        let map = |v: &[f64]| -> Vec<f64> {
            acts.iter()
                .map(|a| {
                    ra.iter()
                        .position(|b| b.name == a.name)
                        .map_or(0.0, |k| v[k])
                })
                .collect()
        };
        Some((map(&rc.wall_h_per_action), map(&rc.wall_v_per_action)))
    };
    let plate = |name: &str, src: &BeamAnalysis| {
        let (h, v): (Vec<f64>, Vec<f64>) = src
            .action_reactions
            .iter()
            .map(|r| (in_kn(r[0].fx), in_kn(r[0].fz)))
            .unzip();
        check_wall_plate(
            name.into(),
            &inp.members.wall_plate,
            in_mm(inp.members.rafter.section.b),
            g.rafter_spacing,
            layout.purlin_length,
            &layout.rafters,
            g.anchor_spacing,
            &src.actions,
            h,
            v,
            scaun_extra(&src.actions),
        )
    };
    match &raf.right {
        Some(rr) => vec![
            plate("Cosoroabă stânga", &raf.rafter),
            plate("Cosoroabă dreapta", rr),
        ],
        None => vec![plate("Cosoroabă", &raf.rafter)],
    }
    .into_iter()
    .flatten()
    .collect()
}

/// Îmbinările șarpantei: ancorele cosoroabelor, prinderea cleștilor, coama.
/// `collar_faces` = pe câte fețe sunt clești (2 la panou); prinderea se verifică pe unul.
pub(super) fn joints(
    inp: &PurlinRoofInput,
    raf: &Rafters,
    panel_girder: Option<&PanelGirder>,
    wall_plates: &[WallPlateResult],
    ridge_collar: Option<&RidgeCollar>,
    purlins: &[PurlinResult],
    collar_faces: f64,
) -> Vec<RoofJointResult> {
    let g = &inp.geometry;
    let Rafters {
        rafter,
        collar,
        collar2,
        ridge_force,
        ..
    } = raf;
    // ancora cea mai încărcată: la scaun, forța lui în plus vine toată pe o ancoră
    // (h·r + Δh = (h + Δh/r)·r)
    let plate_hv: Vec<(Vec<f64>, Vec<f64>)> = wall_plates
        .iter()
        .map(|w| match &w.scaun {
            Some(sc) if w.anchor_ratio > 1e-9 => (
                w.h_per_action
                    .iter()
                    .zip(&sc.h_per_action)
                    .map(|(h, d)| h + d / w.anchor_ratio)
                    .collect(),
                w.v_per_action
                    .iter()
                    .zip(&sc.v_per_action)
                    .map(|(v, d)| v + d / w.anchor_ratio)
                    .collect(),
            ),
            _ => (w.h_per_action.clone(), w.v_per_action.clone()),
        })
        .collect();
    let plate_src: Vec<(String, &[f64], &[f64], f64)> = wall_plates
        .iter()
        .zip(&plate_hv)
        .map(|(w, (h, v))| (w.name.clone(), h.as_slice(), v.as_slice(), w.anchor_ratio))
        .collect();
    let one = |c: &AxialMember| -> (String, Vec<f64>) {
        (
            c.name.clone(),
            c.n_per_action.iter().map(|n| n / collar_faces).collect(),
        )
    };
    let mut collar_n_one: Vec<(String, Vec<f64>)> =
        collar.iter().chain(collar2.iter()).map(one).collect();
    // cleștele de sub popul de coamă: prins de căpriorii scaunului, ține tot cadrul (tirant)
    if let Some(rc) = ridge_collar {
        let ra = &purlins[purlins.len() - 1].analysis.actions;
        let n: Vec<f64> = rafter
            .actions
            .iter()
            .map(|a| {
                ra.iter()
                    .position(|b| b.name == a.name)
                    .map_or(0.0, |k| rc.member.n_per_action[k])
            })
            .collect();
        collar_n_one.push(("Clește sub popul de coamă (scaun)".into(), n));
    }
    roof_joints(
        &inp.joints,
        &RoofJointSources {
            geometry: g,
            rafter_design: &inp.members.rafter,
            collar_design: &inp.members.collar,
            wall_plate_design: &inp.members.wall_plate,
            purlin_design: &inp.members.purlin,
            rafter,
            collars: collar_n_one
                .iter()
                .map(|(n, v)| (n.as_str(), v.as_slice()))
                .collect(),
            ridge: ridge_force
                .as_deref()
                .map(|f| (f, panel_girder.map_or(1.0, |gd| 2.0 * gd.lines as f64))),
            plates: plate_src,
        },
    )
}

/// Cleștele prins în montanții pereților, sub talpa de sus: împingerea pe un modul este forța
/// din clește adusă la nivelul cosoroabei.
pub(super) fn collar_wall(
    inp: &PurlinRoofInput,
    raf: &Rafters,
    wall_plates: &[WallPlateResult],
    collar_faces: f64,
) -> Result<Option<CollarWallResult>, RoofError> {
    let Rafters { rafter, collar, .. } = raf;
    Ok(match (&inp.collar_wall, collar) {
        (Some(cw), Some(c)) => {
            let f = cw.stud_height / (cw.stud_height - cw.depth).max(1e-9);
            let h: Vec<f64> = c.n_per_action.iter().map(|n| n / f).collect();
            // reazemul vertical al căpriorului (modulului) pe talpă
            let v = wall_plates
                .first()
                .map(|w| w.v_per_action.clone())
                .unwrap_or_default();
            Some(
                analyze_collar_wall(
                    cw,
                    &inp.members.collar,
                    &h,
                    &v,
                    &rafter.actions,
                    collar_faces,
                )
                .map_err(|e| geo_err(&e))?,
            )
        }
        _ => None,
    })
}
