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
        "structure3d_terrace" => to(serde_json::to_value(
            woodcalc_core::structure3d_library::terrace(&arg(args, "params")?)?,
        )),
        "structure3d_carport" => to(serde_json::to_value(
            woodcalc_core::structure3d_library::carport(&arg(args, "params")?)?,
        )),
        "structure3d_mansard" => to(serde_json::to_value(
            woodcalc_core::structure3d_library::mansard(&arg(args, "params")?)?,
        )),
        "structure3d_gazebo" => to(serde_json::to_value(
            woodcalc_core::structure3d_templates::gazebo(&arg(args, "params")?)?,
        )),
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
