//! Stratul Tauri: doar comenzi subțiri peste `woodcalc-core`, fără logică de calcul.

use woodcalc_core::beam_analysis::{self, BeamAnalysis, BeamAnalysisInput};
use woodcalc_core::catalog::{self, DeflectionCategoryEntry, MaterialEntry};
use woodcalc_core::common::LoadDuration;
use woodcalc_core::connections::{ConnectorReport, JointReport};
use woodcalc_core::ec5::{check_member, DesignForces, MemberDesign, MemberReport};
use woodcalc_core::floor::{self, FloorAnalysis, FloorInput};
use woodcalc_core::joints::{self, ConnectorAnalysisInput, JointAnalysisInput};
use woodcalc_core::loads::{self, RoofShape, SnowCaseLoad, SnowSite, WindRoof, WindSite, ZoneWind};
use woodcalc_core::roof::{self, PurlinRoofInput, RoofAnalysis};
use woodcalc_core::truss::{self, TrussAnalysis, TrussInput};
use woodcalc_core::wall::{self, WallAnalysis, WallInput};
use woodcalc_core::workflows::{self, ElementReport, ElementWithActions};

// `async`: rulează calculul de zeci de ori, pe alt fir decât fereastra
#[tauri::command(async)]
fn size_design(
    model: woodcalc_core::sizing::DesignModel,
    options: woodcalc_core::sizing::SizingOptions,
) -> Result<woodcalc_core::sizing::SizingResult, String> {
    woodcalc_core::sizing::size_design(&model, &options)
}

#[tauri::command(async)]
fn design_summary(
    model: woodcalc_core::sizing::DesignModel,
) -> Result<woodcalc_core::sizing::DesignSummary, String> {
    woodcalc_core::sizing::summarize(&model)
}

// poate dura câteva secunde (ordinul 2): nu pe firul ferestrei
#[tauri::command(async)]
fn analyze_structure3d(
    input: woodcalc_core::structure3d::Structure3dInput,
) -> Result<woodcalc_core::structure3d::Structure3dAnalysis, String> {
    woodcalc_core::structure3d::analyze_structure3d(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn structure3d_garage(
    params: woodcalc_core::structure3d_templates::GarageParams,
) -> Result<woodcalc_core::structure3d_templates::TemplateModel, String> {
    woodcalc_core::structure3d_templates::garage(&params)
}

#[tauri::command]
fn structure3d_terrace(
    params: woodcalc_core::structure3d_library::TerraceParams,
) -> Result<woodcalc_core::structure3d_templates::TemplateModel, String> {
    woodcalc_core::structure3d_library::terrace(&params)
}

#[tauri::command]
fn structure3d_carport(
    params: woodcalc_core::structure3d_library::CarportParams,
) -> Result<woodcalc_core::structure3d_templates::TemplateModel, String> {
    woodcalc_core::structure3d_library::carport(&params)
}

#[tauri::command]
fn structure3d_mansard(
    params: woodcalc_core::structure3d_library::MansardParams,
) -> Result<woodcalc_core::structure3d_templates::TemplateModel, String> {
    woodcalc_core::structure3d_library::mansard(&params)
}

#[tauri::command]
fn structure3d_from_roof(
    roof: PurlinRoofInput,
    actions: woodcalc_core::structure3d_templates::TemplateActions,
) -> Result<woodcalc_core::structure3d_templates::TemplateModel, String> {
    woodcalc_core::structure3d_roof::from_purlin_roof(&roof, &actions)
}

#[tauri::command]
fn structure3d_node_planes(
    input: woodcalc_core::structure3d::Structure3dInput,
    node: usize,
) -> Vec<woodcalc_core::structure3d_nodes::NodePlane> {
    woodcalc_core::structure3d_nodes::structure_node_planes(&input, node)
}

#[tauri::command]
fn structure3d_node(
    input: woodcalc_core::structure3d::Structure3dInput,
    node: usize,
    normal: Option<[f64; 3]>,
    kind: woodcalc_core::structure3d_nodes::Node3dKind,
) -> Result<woodcalc_core::nodes::NodeFromModel, String> {
    woodcalc_core::structure3d_nodes::node_from_structure(&input, node, normal, kind)
}

// (async) = pe alt fir decât fereastra: calculele lungi nu blochează aplicația
#[tauri::command(async)]
fn structure3d_joints(
    input: woodcalc_core::structure3d::Structure3dInput,
    kind: woodcalc_core::structure3d_nodes::Node3dKind,
) -> Result<Vec<woodcalc_core::structure3d_nodes::JointGroup>, String> {
    woodcalc_core::structure3d_nodes::structure_joints(&input, kind)
}

/// Ipotezele care pot hotărî dimensionarea nodului.
#[tauri::command(async)]
fn critical_node_cases(
    input: woodcalc_core::nodes::NodeAnalysisInput,
) -> Vec<woodcalc_core::nodes::NodeCase> {
    woodcalc_core::nodes::critical_node_cases(&input)
}

/// Reazemele căpriorilor pe pane, grupate.
#[tauri::command(async)]
fn structure3d_seats(
    input: woodcalc_core::structure3d::Structure3dInput,
) -> Result<Vec<woodcalc_core::seat::SeatGroup>, String> {
    woodcalc_core::seat::structure_seats(&input)
}

#[tauri::command(async)]
fn analyze_seat(
    input: woodcalc_core::seat::SeatAnalysisInput,
) -> woodcalc_core::connections::seat::SeatReport {
    woodcalc_core::seat::analyze_seat(&input)
}

#[tauri::command(async)]
fn size_seat(
    input: woodcalc_core::seat::SeatAnalysisInput,
    fasteners: Vec<woodcalc_core::connections::Fastener>,
) -> woodcalc_core::connections::seat::SeatSpec {
    woodcalc_core::seat::size_seat(&input, &fasteners)
}

#[tauri::command]
fn analyze_notch(
    input: woodcalc_core::notch::NotchAnalysisInput,
) -> woodcalc_core::connections::step_joint::StepReport {
    woodcalc_core::notch::analyze_notch(&input)
}

#[tauri::command]
fn structure3d_gazebo(
    params: woodcalc_core::structure3d_templates::GazeboParams,
) -> Result<woodcalc_core::structure3d_templates::TemplateModel, String> {
    woodcalc_core::structure3d_templates::gazebo(&params)
}

#[tauri::command]
fn list_materials() -> Vec<MaterialEntry> {
    catalog::materials()
}

#[tauri::command]
fn list_deflection_categories() -> Vec<DeflectionCategoryEntry> {
    catalog::deflection_categories()
}

#[tauri::command]
fn check_member_forces(
    member: MemberDesign,
    forces: DesignForces,
    duration: LoadDuration,
) -> MemberReport {
    check_member(&member, &forces, duration)
}

#[tauri::command]
fn nm_diagram(
    member: MemberDesign,
    duration: LoadDuration,
    axis: woodcalc_core::ec5::interaction::NmAxis,
    other_moment: f64,
) -> woodcalc_core::ec5::interaction::NmDiagram {
    woodcalc_core::ec5::interaction::nm_diagram(&member, duration, axis, other_moment, 60)
}

#[tauri::command]
fn check_element_with_actions(input: ElementWithActions) -> Result<ElementReport, String> {
    workflows::check_element_with_actions(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn analyze_beam(input: BeamAnalysisInput) -> Result<BeamAnalysis, String> {
    beam_analysis::analyze_beam(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn roof_snow(site: SnowSite, roof: RoofShape) -> Vec<SnowCaseLoad> {
    loads::roof_snow(&site, roof)
}

#[tauri::command]
fn roof_wind_zones(site: WindSite, roof: WindRoof, alpha_deg: f64, area: f64) -> Vec<ZoneWind> {
    loads::roof_wind_zones(&site, roof, alpha_deg, area)
}

#[tauri::command]
fn analyze_roof(input: PurlinRoofInput) -> Result<RoofAnalysis, String> {
    roof::analyze_purlin_roof(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn analyze_joint(input: JointAnalysisInput) -> JointReport {
    joints::analyze_joint(&input)
}

#[tauri::command]
fn analyze_connector(input: ConnectorAnalysisInput) -> ConnectorReport {
    joints::analyze_connector(&input)
}

#[tauri::command(async)]
fn analyze_node(
    input: woodcalc_core::nodes::NodeAnalysisInput,
) -> woodcalc_core::nodes_model::NodeReport {
    woodcalc_core::nodes::analyze_node(&input)
}

#[tauri::command]
fn analyze_shoe(
    input: woodcalc_core::nodes::ShoeAnalysisInput,
) -> woodcalc_core::nodes_model::shoe::ShoeReport {
    woodcalc_core::nodes::analyze_shoe(&input)
}

#[tauri::command(async)]
fn analyze_assembly(
    input: woodcalc_core::nodes::AssemblyAnalysisInput,
) -> woodcalc_core::nodes_model::assembly::AssemblyReport {
    woodcalc_core::nodes::analyze_assembly(&input)
}

#[tauri::command]
fn shoe_to_assembly(
    input: woodcalc_core::nodes::ShoeAnalysisInput,
) -> woodcalc_core::nodes::ShoeAsAssembly {
    woodcalc_core::nodes::shoe_to_assembly(&input)
}

#[tauri::command(async)]
fn node_to_assembly(
    input: woodcalc_core::nodes::NodeAnalysisInput,
) -> Result<woodcalc_core::nodes::ShoeAsAssembly, String> {
    woodcalc_core::nodes::node_to_assembly(&input)
}

#[tauri::command]
fn model_node_candidates(
    source: woodcalc_core::nodes::ModelSource,
) -> Result<Vec<woodcalc_core::nodes::NodeCandidate>, String> {
    woodcalc_core::nodes::model_node_candidates(&source)
}

#[tauri::command]
fn node_from_model(
    source: woodcalc_core::nodes::ModelSource,
    id: String,
) -> Result<woodcalc_core::nodes::NodeFromModel, String> {
    woodcalc_core::nodes::node_from_model(&source, &id)
}

#[tauri::command]
fn shoe_from_model(
    source: woodcalc_core::nodes::ModelSource,
    id: String,
) -> Result<woodcalc_core::nodes::ShoeFromModel, String> {
    woodcalc_core::nodes::shoe_from_model(&source, &id)
}

#[tauri::command]
fn analyze_truss(input: TrussInput) -> Result<TrussAnalysis, String> {
    truss::analyze_truss(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn truss_layout(
    truss: woodcalc_core::truss_geometry::TrussType,
) -> Result<woodcalc_core::truss_geometry::TrussLayout, String> {
    truss::truss_layout(&truss)
}

#[tauri::command]
fn analyze_wall(input: WallInput) -> Result<WallAnalysis, String> {
    wall::analyze_wall(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn analyze_floor(input: FloorInput) -> Result<FloorAnalysis, String> {
    floor::analyze_floor(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn analyze_building_seismic(
    input: woodcalc_core::building_seismic::BuildingSeismicInput,
) -> woodcalc_core::building_seismic::BuildingSeismic {
    woodcalc_core::building_seismic::analyze_building_seismic(&input)
}

#[tauri::command]
fn analyze_building_plan(
    input: woodcalc_core::building::PlanInput,
) -> woodcalc_core::building::PlanAnalysis {
    woodcalc_core::building::analyze(&input)
}

#[tauri::command]
fn building_floor_layouts(
    input: woodcalc_core::building::FloorsInput,
) -> Vec<woodcalc_core::building::FloorLayout> {
    woodcalc_core::building::floor_layouts(&input)
}

#[tauri::command]
fn building_room_at(
    p: woodcalc_core::building::Pt,
    walls: Vec<woodcalc_core::building::PlanWall>,
) -> Option<(woodcalc_core::building::Pt, woodcalc_core::building::Pt)> {
    let refs: Vec<&woodcalc_core::building::PlanWall> = walls.iter().collect();
    woodcalc_core::building::room_at(p, &refs)
}

#[tauri::command]
fn building_stacking(
    input: woodcalc_core::building::PlanInput,
) -> woodcalc_core::building::StackAnalysis {
    woodcalc_core::building::stacking(&input)
}

#[tauri::command]
fn building_load_paths(
    input: woodcalc_core::building::BuildingInput,
) -> woodcalc_core::building::LoadPaths {
    woodcalc_core::building::load_paths(&input)
}

#[tauri::command]
fn analyze_plan_beam(
    input: woodcalc_core::plan_beam::PlanBeamInput,
) -> Result<woodcalc_core::plan_beam::PlanBeamResult, String> {
    woodcalc_core::plan_beam::analyze_plan_beam(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn analyze_plan_steel_beam(
    input: woodcalc_core::plan_beam::PlanSteelBeamInput,
) -> Result<woodcalc_core::plan_beam::PlanSteelBeamResult, String> {
    woodcalc_core::plan_beam::analyze_plan_steel_beam(&input).map_err(|e| e.to_string())
}

#[tauri::command]
fn steel_profiles() -> Vec<String> {
    woodcalc_core::steel::catalog()
        .into_iter()
        .map(|p| p.name)
        .collect()
}

#[tauri::command]
fn export_takeoff(model: woodcalc_core::takeoff::ExportModel) -> woodcalc_core::takeoff::Takeoff {
    woodcalc_core::takeoff::takeoff(&model)
}

#[tauri::command]
fn export_xlsx(model: woodcalc_core::takeoff::ExportModel) -> Result<Vec<u8>, String> {
    let t = woodcalc_core::takeoff::takeoff(&model);
    woodcalc_core::takeoff::xlsx::workbook(&model.info, &t, model.waste)
}

#[tauri::command]
fn export_ifc(
    model: woodcalc_core::takeoff::ExportModel,
    schema: woodcalc_core::ifc::Schema,
    stamp: String,
    epoch: i64,
) -> String {
    woodcalc_core::ifc::ifc(&model, schema, &stamp, epoch)
}

#[tauri::command]
fn export_sheets(
    request: woodcalc_core::drawing::sheet::SheetsRequest,
) -> Vec<woodcalc_core::drawing::sheet::Sheet> {
    woodcalc_core::drawing::sheet::sheets(&request)
}

/// Cartușul planșelor, desenat pentru editor
#[tauri::command]
fn title_block_preview(
    block: Option<woodcalc_core::drawing::title::TitleBlock>,
    info: woodcalc_core::takeoff::Info,
    paper: woodcalc_core::drawing::sheet::Paper,
    logo: bool,
) -> woodcalc_core::drawing::title::Preview {
    woodcalc_core::drawing::title::preview(block.as_ref(), &info, paper.size(), logo)
}

#[tauri::command]
fn export_dxf(request: woodcalc_core::drawing::sheet::SheetsRequest) -> String {
    let sheets = woodcalc_core::drawing::sheet::sheets(&request);
    woodcalc_core::drawing::dxf::dxf(&sheets, &request.details, request.logo.as_ref())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            // Actualizări automate din GitHub Releases (doar desktop)
            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_materials,
            list_deflection_categories,
            check_member_forces,
            nm_diagram,
            check_element_with_actions,
            analyze_beam,
            roof_snow,
            roof_wind_zones,
            analyze_roof,
            analyze_truss,
            truss_layout,
            analyze_joint,
            analyze_connector,
            analyze_node,
            model_node_candidates,
            analyze_shoe,
            analyze_assembly,
            shoe_to_assembly,
            node_to_assembly,
            node_from_model,
            shoe_from_model,
            analyze_wall,
            analyze_floor,
            analyze_building_seismic,
            analyze_building_plan,
            building_floor_layouts,
            building_room_at,
            building_stacking,
            building_load_paths,
            analyze_plan_beam,
            analyze_plan_steel_beam,
            steel_profiles,
            analyze_structure3d,
            structure3d_garage,
            size_design,
            design_summary,
            structure3d_gazebo,
            structure3d_terrace,
            structure3d_carport,
            structure3d_mansard,
            structure3d_from_roof,
            structure3d_node_planes,
            structure3d_node,
            structure3d_joints,
            structure3d_seats,
            critical_node_cases,
            analyze_seat,
            size_seat,
            analyze_notch,
            export_takeoff,
            export_xlsx,
            export_ifc,
            export_sheets,
            title_block_preview,
            export_dxf
        ])
        .run(tauri::generate_context!())
        .expect("eroare la pornirea aplicației");
}
