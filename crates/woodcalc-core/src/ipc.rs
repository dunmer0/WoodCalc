//! Comenzile interfeței: un singur loc care primește numele comenzii și argumentele JSON și
//! întoarce rezultatul JSON. Îl folosesc și aplicația Tauri, și exemplul `invoke` (testarea
//! interfeței în browser, fără fereastra Tauri).

use crate::beam_analysis::{analyze_beam, BeamAnalysisInput};
use crate::catalog;
use crate::common::LoadDuration;
use crate::ec5::{check_member, DesignForces, MemberDesign};
use crate::joints::{analyze_connector, analyze_joint, ConnectorAnalysisInput, JointAnalysisInput};
use crate::loads::{roof_snow, roof_wind_zones, RoofShape, SnowSite, WindRoof, WindSite};
use crate::roof::{analyze_purlin_roof, PurlinRoofInput};
use crate::structure3d::Structure3dInput;
use crate::truss::{analyze_truss, TrussInput};
use crate::workflows::{check_element_with_actions, ElementWithActions};
use serde_json::Value;

fn arg<T: serde::de::DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args[name].clone()).map_err(|e| format!("{name}: {e}"))
}

/// Datele unui nod, verificate înainte de calcul.
fn node_input(args: &Value) -> Result<crate::joints::nodes::NodeAnalysisInput, String> {
    let i: crate::joints::nodes::NodeAnalysisInput = arg(args, "input")?;
    i.validate().map_err(|e| format!("input: {e}"))?;
    Ok(i)
}

/// Datele unui papuc, verificate înainte de calcul.
fn shoe_input(args: &Value) -> Result<crate::joints::nodes::ShoeAnalysisInput, String> {
    let i: crate::joints::nodes::ShoeAnalysisInput = arg(args, "input")?;
    i.validate().map_err(|e| format!("input: {e}"))?;
    Ok(i)
}

/// Execută comanda `cmd` cu argumentele `args` (un obiect JSON cu numele din interfață,
/// ca `alphaDeg`, `otherMoment`) și întoarce rezultatul ca JSON.
///
/// O greșeală de programare dintr-un calcul (panică) se întoarce tot ca eroare, cu mesajul ei:
/// altfel interfața ar rămâne să aștepte un răspuns care nu mai vine.
pub fn run(cmd: &str, args: &Value) -> Result<Value, String> {
    run_numbered(None, cmd, args)
}

/// Ca [`run`], pentru un calcul care poate fi oprit: `ticket` e numărul lui de ordine, dat de
/// interfață (crescător în timp). După [`stop_before`] cu un număr mai mare, calculul se
/// întrerupe la următorul pas și întoarce eroarea [`STOPPED`].
pub fn run_numbered(ticket: Option<u64>, cmd: &str, args: &Value) -> Result<Value, String> {
    guarded(cmd, || {
        wc_common::cancel::scope(ticket, || dispatch(cmd, args))
    })
}

/// Oprește calculele cu numărul de ordine sub `ticket`: pe cele în lucru și pe cele care își
/// așteaptă rândul. Se cheamă de pe alt fir decât cele de calcul.
pub fn stop_before(ticket: u64) {
    wc_common::cancel::stop_before(ticket);
}

/// Oprește calculele cu numerele de ordine date: cele al căror rezultat nu mai interesează.
pub fn stop(tickets: &[u64]) {
    wc_common::cancel::stop(tickets);
}

/// Răspunsul unui calcul oprit de utilizator.
pub const STOPPED: &str = "Calculul a fost oprit.";

fn guarded(
    cmd: &str,
    f: impl FnOnce() -> Result<Value, String> + std::panic::UnwindSafe,
) -> Result<Value, String> {
    std::panic::catch_unwind(f).unwrap_or_else(|panic| {
        if panic.is::<wc_common::cancel::Cancelled>() {
            return Err(STOPPED.into());
        }
        let why = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("cauză necunoscută");
        Err(format!(
            "Eroare internă în calculul „{cmd}” ({why}). Verifică datele introduse; dacă sunt \
             corecte, este o greșeală a programului."
        ))
    })
}

fn dispatch(cmd: &str, args: &Value) -> Result<Value, String> {
    let to = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
    match cmd {
        "list_materials" => to(serde_json::to_value(catalog::materials())),
        "list_deflection_categories" => to(serde_json::to_value(catalog::deflection_categories())),
        "check_member_forces" => {
            let m: MemberDesign = arg(args, "member")?;
            let f: DesignForces = arg(args, "forces")?;
            let d: LoadDuration = arg(args, "duration")?;
            to(serde_json::to_value(check_member(&m, &f, d)))
        }
        "check_member_fire" => {
            let m: MemberDesign = arg(args, "member")?;
            let fire: crate::ec5::FireDesign = arg(args, "fire")?;
            let f: DesignForces = arg(args, "forces")?;
            to(serde_json::to_value(crate::ec5::check_member_fire(
                &m, &fire, &f,
            )))
        }
        "nm_diagram" => {
            let m: MemberDesign = arg(args, "member")?;
            let d: LoadDuration = arg(args, "duration")?;
            let axis: crate::ec5::interaction::NmAxis = arg(args, "axis")?;
            let o: f64 = arg(args, "otherMoment")?;
            to(serde_json::to_value(crate::ec5::interaction::nm_diagram(
                &m, d, axis, o, 60,
            )))
        }
        "check_element_with_actions" => {
            let i: ElementWithActions = arg(args, "input")?;
            to(serde_json::to_value(
                check_element_with_actions(&i).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_beam" => {
            let i: BeamAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(
                analyze_beam(&i).map_err(|e| e.to_string())?,
            ))
        }
        "structure3d_node_planes" => {
            let i: Structure3dInput = arg(args, "input")?;
            let n: usize = arg(args, "node")?;
            to(serde_json::to_value(
                crate::structure3d::nodes::structure_node_planes(&i, n),
            ))
        }
        "structure3d_joints" => {
            let i: Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::structure3d::nodes::structure_joints(&i, arg(args, "kind")?)?,
            ))
        }
        "structure3d_seats" => {
            let i: Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(crate::joints::seat::structure_seats(
                &i,
            )?))
        }
        "analyze_seat" => to(serde_json::to_value(crate::joints::seat::analyze_seat(
            &arg(args, "input")?,
        ))),
        "size_seat" => {
            let f: Vec<crate::connections::Fastener> = arg(args, "fasteners")?;
            to(serde_json::to_value(crate::joints::seat::size_seat(
                &arg(args, "input")?,
                &f,
            )))
        }
        "critical_node_cases" => to(serde_json::to_value(
            crate::joints::nodes::critical_node_cases(&node_input(args)?),
        )),
        "structure3d_node" => {
            let i: Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::structure3d::nodes::node_from_structure(
                    &i,
                    arg(args, "node")?,
                    arg(args, "normal")?,
                    arg(args, "kind")?,
                )?,
            ))
        }
        "roof_snow" => {
            let site: SnowSite = arg(args, "site")?;
            let roof: RoofShape = arg(args, "roof")?;
            to(serde_json::to_value(roof_snow(&site, roof)))
        }
        "roof_wind_zones" => {
            let site: WindSite = arg(args, "site")?;
            let roof: WindRoof = arg(args, "roof")?;
            let alpha: f64 = arg(args, "alphaDeg")?;
            let area: f64 = arg(args, "area")?;
            to(serde_json::to_value(roof_wind_zones(
                &site, roof, alpha, area,
            )))
        }
        "analyze_joint" => {
            let i: JointAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(analyze_joint(&i)))
        }
        "analyze_foundation" => {
            let i: crate::foundation::FoundationInput = arg(args, "input")?;
            to(serde_json::to_value(crate::foundation::analyze_foundation(
                &i,
            )))
        }
        "size_foundation" => {
            let i: crate::foundation::FoundationInput = arg(args, "input")?;
            let b_max: f64 = arg(args, "bMax")?;
            to(serde_json::to_value(crate::foundation::size_foundation(
                &i, b_max,
            )))
        }
        "analyze_connector" => {
            let i: ConnectorAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(analyze_connector(&i)))
        }
        "analyze_node" => {
            let i = node_input(args)?;
            to(serde_json::to_value(crate::joints::nodes::analyze_node(&i)))
        }
        "analyze_shoe" => {
            let i = shoe_input(args)?;
            to(serde_json::to_value(crate::joints::nodes::analyze_shoe(&i)))
        }
        "analyze_assembly" => {
            let i: crate::joints::nodes::AssemblyAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::joints::nodes::analyze_assembly(&i),
            ))
        }
        "shoe_to_assembly" => {
            let i = shoe_input(args)?;
            to(serde_json::to_value(
                crate::joints::nodes::shoe_to_assembly(&i),
            ))
        }
        "node_to_assembly" => {
            let i = node_input(args)?;
            to(serde_json::to_value(
                crate::joints::nodes::node_to_assembly(&i)?,
            ))
        }
        "model_node_candidates" => {
            let src: crate::joints::nodes::ModelSource = arg(args, "source")?;
            to(serde_json::to_value(
                crate::joints::nodes::model_node_candidates(&src)?,
            ))
        }
        "node_from_model" => {
            let src: crate::joints::nodes::ModelSource = arg(args, "source")?;
            let id: String = arg(args, "id")?;
            to(serde_json::to_value(crate::joints::nodes::node_from_model(
                &src, &id,
            )?))
        }
        "shoe_from_model" => {
            let src: crate::joints::nodes::ModelSource = arg(args, "source")?;
            let id: String = arg(args, "id")?;
            to(serde_json::to_value(crate::joints::nodes::shoe_from_model(
                &src, &id,
            )?))
        }
        "analyze_roof" => {
            let i: PurlinRoofInput = arg(args, "input")?;
            let mut answer = to(serde_json::to_value(
                analyze_purlin_roof(&i).map_err(|e| e.to_string())?,
            ))?;
            crate::roof::answer::slim_answer(&mut answer);
            Ok(answer)
        }
        "analyze_truss" => {
            let i: TrussInput = arg(args, "input")?;
            to(serde_json::to_value(
                analyze_truss(&i).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_wall" => {
            let i: crate::wall::WallInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::wall::analyze_wall(&i).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_building_seismic" => {
            let i: crate::building::seismic::BuildingSeismicInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::building::seismic::analyze_building_seismic(&i),
            ))
        }
        "analyze_floor" => {
            let i: crate::floor::FloorInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::floor::analyze_floor(&i).map_err(|e| e.to_string())?,
            ))
        }
        "design_summary" => {
            let m: crate::sizing::DesignModel = arg(args, "model")?;
            to(serde_json::to_value(crate::sizing::summarize(&m)?))
        }
        "size_design" => {
            let m: crate::sizing::DesignModel = arg(args, "model")?;
            let o: crate::sizing::SizingOptions = arg(args, "options")?;
            to(serde_json::to_value(crate::sizing::size_design(&m, &o)?))
        }
        "truss_layout" => {
            let t: crate::truss_geometry::TrussType = arg(args, "truss")?;
            to(serde_json::to_value(crate::truss::truss_layout(&t)?))
        }
        "analyze_structure3d" => {
            let i: crate::structure3d::Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::structure3d::analyze_structure3d(&i).map_err(|e| e.to_string())?,
            ))
        }
        "structure3d_floor_lines" => to(serde_json::to_value(
            crate::structure3d::walls::floor_lines(&arg(args, "input")?)?,
        )),
        "structure3d_roof_lines" => to(serde_json::to_value(
            crate::structure3d::walls::roof_lines(&arg(args, "input")?)?,
        )),
        "structure3d_wall_lines" => to(serde_json::to_value(
            crate::structure3d::walls::wall_lines(&arg(args, "input")?)?,
        )),
        "structure3d_garage" => to(serde_json::to_value(crate::structure3d::templates::garage(
            &arg(args, "params")?,
        )?)),
        "structure3d_gazebo" => to(serde_json::to_value(crate::structure3d::templates::gazebo(
            &arg(args, "params")?,
        )?)),
        "structure3d_terrace" => to(serde_json::to_value(crate::structure3d::library::terrace(
            &arg(args, "params")?,
        )?)),
        "structure3d_carport" => to(serde_json::to_value(crate::structure3d::library::carport(
            &arg(args, "params")?,
        )?)),
        "structure3d_mansard" => to(serde_json::to_value(crate::structure3d::library::mansard(
            &arg(args, "params")?,
        )?)),
        "structure3d_from_roof" => {
            let r: PurlinRoofInput = arg(args, "roof")?;
            let a: crate::structure3d::templates::TemplateActions = arg(args, "actions")?;
            to(serde_json::to_value(
                crate::structure3d::roof::from_purlin_roof(&r, &a).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_notch" => {
            let i: crate::joints::notch::NotchAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(crate::joints::notch::analyze_notch(
                &i,
            )))
        }
        "analyze_building_plan" => {
            let i: crate::building::PlanInput = arg(args, "input")?;
            to(serde_json::to_value(crate::building::analyze(&i)))
        }
        "building_floor_layouts" => {
            let i: crate::building::FloorsInput = arg(args, "input")?;
            to(serde_json::to_value(crate::building::floor_layouts(&i)))
        }
        "building_stacking" => {
            let i: crate::building::PlanInput = arg(args, "input")?;
            to(serde_json::to_value(crate::building::stacking(&i)))
        }
        "building_load_paths" => {
            let i: crate::building::BuildingInput = arg(args, "input")?;
            to(serde_json::to_value(crate::building::load_paths(&i)))
        }
        "export_takeoff" => {
            let i: crate::takeoff::ExportModel = arg(args, "model")?;
            to(serde_json::to_value(crate::takeoff::takeoff(&i)))
        }
        "export_xlsx" => {
            let i: crate::takeoff::ExportModel = arg(args, "model")?;
            to(serde_json::to_value(
                crate::takeoff::xlsx::workbook(&i.info, &crate::takeoff::takeoff(&i), i.waste)
                    .map_err(|e| e.to_string())?,
            ))
        }
        "export_ifc" => {
            let i: crate::takeoff::ExportModel = arg(args, "model")?;
            let s: crate::ifc::Schema = arg(args, "schema")?;
            let t: String = arg(args, "stamp")?;
            let e: i64 = arg(args, "epoch")?;
            to(serde_json::to_value(crate::ifc::ifc(&i, s, &t, e)))
        }
        "export_saf" => {
            let i: Structure3dInput = arg(args, "input")?;
            let info: crate::structure3d::saf::SafInfo = arg(args, "info")?;
            to(serde_json::to_value(crate::structure3d::saf::export_saf(
                &i, &info,
            )?))
        }
        "export_sheets" => {
            let i: crate::drawing::sheet::SheetsRequest = arg(args, "request")?;
            to(serde_json::to_value(crate::drawing::sheet::sheets(&i)))
        }
        "title_block_preview" => {
            let b: Option<crate::drawing::title::TitleBlock> = arg(args, "block")?;
            let i: crate::takeoff::Info = arg(args, "info")?;
            let p: crate::drawing::sheet::Paper = arg(args, "paper")?;
            to(serde_json::to_value(crate::drawing::title::preview(
                b.as_ref(),
                &i,
                p.size(),
                arg(args, "logo")?,
            )))
        }
        "export_dxf" => {
            let i: crate::drawing::sheet::SheetsRequest = arg(args, "request")?;
            // detaliile de îmbinare, apoi desenele pieselor
            let mut details = i.details.clone();
            details.extend(crate::drawing::sheet::piece_details(&i));
            to(serde_json::to_value(crate::drawing::dxf::dxf(
                &crate::drawing::sheet::sheets(&i),
                &details,
                i.logo.as_ref(),
            )))
        }
        "analyze_plan_beam" => {
            let i: crate::building::plan_beam::PlanBeamInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::building::plan_beam::analyze_plan_beam(&i).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_plan_steel_beam" => {
            let i: crate::building::plan_beam::PlanSteelBeamInput = arg(args, "input")?;
            to(serde_json::to_value(
                crate::building::plan_beam::analyze_plan_steel_beam(&i)
                    .map_err(|e| e.to_string())?,
            ))
        }
        // (numele, h, b [mm], masa [kg/m])
        "steel_profiles" => to(serde_json::to_value(
            crate::steel::catalog()
                .into_iter()
                .map(|p| (p.name, p.dims.h, p.dims.b, p.mass))
                .collect::<Vec<(String, f64, f64, f64)>>(),
        )),
        "building_room_at" => {
            let p: crate::building::Pt = arg(args, "p")?;
            let walls: Vec<crate::building::PlanWall> = arg(args, "walls")?;
            let refs: Vec<&crate::building::PlanWall> = walls.iter().collect();
            to(serde_json::to_value(crate::building::room_at(p, &refs)))
        }
        _ => Err(format!("comandă necunoscută: {cmd}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_comes_back_as_an_error() {
        let r = guarded("calcul", || panic!("împărțire la zero"));
        let msg = r.unwrap_err();
        assert!(
            msg.contains("calcul") && msg.contains("împărțire la zero"),
            "{msg}"
        );
    }

    #[test]
    fn a_stopped_calculation_says_so() {
        let args = serde_json::json!({});
        // cererea vine de pe alt fir, în timpul calculului
        let r = guarded("calcul", || {
            wc_common::cancel::scope(Some(3), || {
                std::thread::spawn(|| stop_before(4)).join().unwrap();
                wc_common::cancel::point();
                Ok(Value::Null)
            })
        });
        assert_eq!(r.unwrap_err(), STOPPED);
        // calculele cerute după oprire și cele fără număr merg mai departe
        assert!(run_numbered(Some(4), "list_materials", &args).is_ok());
        assert!(run("list_materials", &args).is_ok());
        // un calcul oprit după numărul lui, înainte să îi vină rândul
        stop(&[6]);
        let r = guarded("calcul", || {
            wc_common::cancel::scope(Some(6), || {
                wc_common::cancel::point();
                Ok(Value::Null)
            })
        });
        assert_eq!(r.unwrap_err(), STOPPED);
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert!(run("nu_exista", &Value::Null).is_err());
    }
}
