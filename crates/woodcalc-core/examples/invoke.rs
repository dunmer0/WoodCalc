//! Execută o comandă ca stratul Tauri, din JSON pe stdin: `{"cmd": "...", "args": {...}}`.
//! Folosit pentru testarea interfeței în browser, fără fereastra Tauri.
use std::io::Read;

use serde_json::{json, Value};
use woodcalc_core::beam_analysis::{analyze_beam, BeamAnalysisInput};
use woodcalc_core::catalog;
use woodcalc_core::common::LoadDuration;
use woodcalc_core::ec5::{check_member, DesignForces, MemberDesign};
use woodcalc_core::joints::{
    analyze_connector, analyze_joint, ConnectorAnalysisInput, JointAnalysisInput,
};
use woodcalc_core::loads::{roof_snow, roof_wind_zones, RoofShape, SnowSite, WindRoof, WindSite};
use woodcalc_core::roof::{analyze_purlin_roof, PurlinRoofInput};
use woodcalc_core::structure3d::Structure3dInput;
use woodcalc_core::structure3d_nodes;
use woodcalc_core::truss::{analyze_truss, TrussInput};
use woodcalc_core::workflows::{check_element_with_actions, ElementWithActions};

fn arg<T: serde::de::DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args[name].clone()).map_err(|e| format!("{name}: {e}"))
}

fn run(cmd: &str, args: &Value) -> Result<Value, String> {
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
        "nm_diagram" => {
            let m: MemberDesign = arg(args, "member")?;
            let d: LoadDuration = arg(args, "duration")?;
            let axis: woodcalc_core::ec5::interaction::NmAxis = arg(args, "axis")?;
            let o: f64 = arg(args, "otherMoment")?;
            to(serde_json::to_value(
                woodcalc_core::ec5::interaction::nm_diagram(&m, d, axis, o, 60),
            ))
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
                structure3d_nodes::structure_node_planes(&i, n),
            ))
        }
        "structure3d_joints" => {
            let i: Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(structure3d_nodes::structure_joints(
                &i,
                arg(args, "kind")?,
            )?))
        }
        "structure3d_seats" => {
            let i: Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(woodcalc_core::seat::structure_seats(
                &i,
            )?))
        }
        "analyze_seat" => to(serde_json::to_value(woodcalc_core::seat::analyze_seat(
            &arg(args, "input")?,
        ))),
        "size_seat" => {
            let f: Vec<woodcalc_core::connections::Fastener> = arg(args, "fasteners")?;
            to(serde_json::to_value(woodcalc_core::seat::size_seat(
                &arg(args, "input")?,
                &f,
            )))
        }
        "critical_node_cases" => to(serde_json::to_value(
            woodcalc_core::nodes::critical_node_cases(&arg(args, "input")?),
        )),
        "structure3d_node" => {
            let i: Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(
                structure3d_nodes::node_from_structure(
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
        "analyze_connector" => {
            let i: ConnectorAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(analyze_connector(&i)))
        }
        "analyze_node" => {
            let i: woodcalc_core::nodes::NodeAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(woodcalc_core::nodes::analyze_node(&i)))
        }
        "analyze_shoe" => {
            let i: woodcalc_core::nodes::ShoeAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(woodcalc_core::nodes::analyze_shoe(&i)))
        }
        "analyze_assembly" => {
            let i: woodcalc_core::nodes::AssemblyAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::nodes::analyze_assembly(&i),
            ))
        }
        "shoe_to_assembly" => {
            let i: woodcalc_core::nodes::ShoeAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::nodes::shoe_to_assembly(&i),
            ))
        }
        "node_to_assembly" => {
            let i: woodcalc_core::nodes::NodeAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::nodes::node_to_assembly(&i)?,
            ))
        }
        "model_node_candidates" => {
            let src: woodcalc_core::nodes::ModelSource = arg(args, "source")?;
            to(serde_json::to_value(
                woodcalc_core::nodes::model_node_candidates(&src)?,
            ))
        }
        "node_from_model" => {
            let src: woodcalc_core::nodes::ModelSource = arg(args, "source")?;
            let id: String = arg(args, "id")?;
            to(serde_json::to_value(woodcalc_core::nodes::node_from_model(
                &src, &id,
            )?))
        }
        "shoe_from_model" => {
            let src: woodcalc_core::nodes::ModelSource = arg(args, "source")?;
            let id: String = arg(args, "id")?;
            to(serde_json::to_value(woodcalc_core::nodes::shoe_from_model(
                &src, &id,
            )?))
        }
        "analyze_roof" => {
            let i: PurlinRoofInput = arg(args, "input")?;
            to(serde_json::to_value(
                analyze_purlin_roof(&i).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_truss" => {
            let i: TrussInput = arg(args, "input")?;
            to(serde_json::to_value(
                analyze_truss(&i).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_wall" => {
            let i: woodcalc_core::wall::WallInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::wall::analyze_wall(&i).map_err(|e| e.to_string())?,
            ))
        }
        "analyze_building_seismic" => {
            let i: woodcalc_core::building_seismic::BuildingSeismicInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::building_seismic::analyze_building_seismic(&i),
            ))
        }
        "analyze_floor" => {
            let i: woodcalc_core::floor::FloorInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::floor::analyze_floor(&i).map_err(|e| e.to_string())?,
            ))
        }
        "design_summary" => {
            let m: woodcalc_core::sizing::DesignModel = arg(args, "model")?;
            to(serde_json::to_value(woodcalc_core::sizing::summarize(&m)?))
        }
        "size_design" => {
            let m: woodcalc_core::sizing::DesignModel = arg(args, "model")?;
            let o: woodcalc_core::sizing::SizingOptions = arg(args, "options")?;
            to(serde_json::to_value(woodcalc_core::sizing::size_design(
                &m, &o,
            )?))
        }
        "truss_layout" => {
            let t: woodcalc_core::truss_geometry::TrussType = arg(args, "truss")?;
            to(serde_json::to_value(woodcalc_core::truss::truss_layout(
                &t,
            )?))
        }
        "analyze_structure3d" => {
            let i: woodcalc_core::structure3d::Structure3dInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::structure3d::analyze_structure3d(&i).map_err(|e| e.to_string())?,
            ))
        }
        "structure3d_garage" => to(serde_json::to_value(
            woodcalc_core::structure3d_templates::garage(&arg(args, "params")?)?,
        )),
        "structure3d_gazebo" => to(serde_json::to_value(
            woodcalc_core::structure3d_templates::gazebo(&arg(args, "params")?)?,
        )),
        "structure3d_terrace" => to(serde_json::to_value(
            woodcalc_core::structure3d_library::terrace(&arg(args, "params")?)?,
        )),
        "structure3d_carport" => to(serde_json::to_value(
            woodcalc_core::structure3d_library::carport(&arg(args, "params")?)?,
        )),
        "structure3d_mansard" => to(serde_json::to_value(
            woodcalc_core::structure3d_library::mansard(&arg(args, "params")?)?,
        )),
        "structure3d_from_roof" => {
            let r: PurlinRoofInput = arg(args, "roof")?;
            let a: woodcalc_core::structure3d_templates::TemplateActions = arg(args, "actions")?;
            to(serde_json::to_value(
                woodcalc_core::structure3d_roof::from_purlin_roof(&r, &a)
                    .map_err(|e| e.to_string())?,
            ))
        }
        "analyze_notch" => {
            let i: woodcalc_core::notch::NotchAnalysisInput = arg(args, "input")?;
            to(serde_json::to_value(woodcalc_core::notch::analyze_notch(
                &i,
            )))
        }
        "analyze_building_plan" => {
            let i: woodcalc_core::building::PlanInput = arg(args, "input")?;
            to(serde_json::to_value(woodcalc_core::building::analyze(&i)))
        }
        "building_floor_layouts" => {
            let i: woodcalc_core::building::FloorsInput = arg(args, "input")?;
            to(serde_json::to_value(
                woodcalc_core::building::floor_layouts(&i),
            ))
        }
        "building_stacking" => {
            let i: woodcalc_core::building::PlanInput = arg(args, "input")?;
            to(serde_json::to_value(woodcalc_core::building::stacking(&i)))
        }
        "building_load_paths" => {
            let i: woodcalc_core::building::BuildingInput = arg(args, "input")?;
            to(serde_json::to_value(woodcalc_core::building::load_paths(
                &i,
            )))
        }
        "export_takeoff" => {
            let i: woodcalc_core::takeoff::ExportModel = arg(args, "model")?;
            to(serde_json::to_value(woodcalc_core::takeoff::takeoff(&i)))
        }
        "export_xlsx" => {
            let i: woodcalc_core::takeoff::ExportModel = arg(args, "model")?;
            to(serde_json::to_value(
                woodcalc_core::takeoff::xlsx::workbook(
                    &i.info,
                    &woodcalc_core::takeoff::takeoff(&i),
                    i.waste,
                )
                .map_err(|e| e.to_string())?,
            ))
        }
        "export_ifc" => {
            let i: woodcalc_core::takeoff::ExportModel = arg(args, "model")?;
            let s: woodcalc_core::ifc::Schema = arg(args, "schema")?;
            let t: String = arg(args, "stamp")?;
            let e: i64 = arg(args, "epoch")?;
            to(serde_json::to_value(woodcalc_core::ifc::ifc(&i, s, &t, e)))
        }
        "export_sheets" => {
            let i: woodcalc_core::drawing::sheet::SheetsRequest = arg(args, "request")?;
            to(serde_json::to_value(woodcalc_core::drawing::sheet::sheets(
                &i,
            )))
        }
        "title_block_preview" => {
            let b: Option<woodcalc_core::drawing::title::TitleBlock> = arg(args, "block")?;
            let i: woodcalc_core::takeoff::Info = arg(args, "info")?;
            let p: woodcalc_core::drawing::sheet::Paper = arg(args, "paper")?;
            to(serde_json::to_value(
                woodcalc_core::drawing::title::preview(
                    b.as_ref(),
                    &i,
                    p.size(),
                    arg(args, "logo")?,
                ),
            ))
        }
        "export_dxf" => {
            let i: woodcalc_core::drawing::sheet::SheetsRequest = arg(args, "request")?;
            to(serde_json::to_value(woodcalc_core::drawing::dxf::dxf(
                &woodcalc_core::drawing::sheet::sheets(&i),
                &i.details,
                i.logo.as_ref(),
            )))
        }
        _ => Err(format!("comandă necunoscută: {cmd}")),
    }
}

fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).expect("stdin");
    let v: Value = serde_json::from_str(&s).unwrap_or(Value::Null);
    let out = match run(v["cmd"].as_str().unwrap_or(""), &v["args"]) {
        Ok(r) => r,
        Err(e) => json!({ "error": e }),
    };
    println!("{out}");
}
