//! WoodCalc – fațada de calcul folosită de aplicație.
//!
//! Re-exportă crate-urile de bază și adaugă fluxurile de lucru compuse:
//! verificarea unui element pornind de la eforturile caracteristice pe acțiuni.

pub use wc_actions as actions;
pub use wc_building as building;
pub use wc_common as common;
pub use wc_connections as connections;
pub use wc_drawing as drawing;
pub use wc_ec5 as ec5;
pub use wc_frame3d as frame3d;
pub use wc_ifc as ifc;
pub use wc_loads as loads;
pub use wc_materials as materials;
pub use wc_nodes as nodes_model;
pub use wc_statics as statics;
pub use wc_steel as steel;
pub use wc_takeoff as takeoff;
pub use wc_truss as truss_geometry;

pub mod beam_analysis;
pub mod building_seismic;
pub mod catalog;
pub mod collar_wall;
pub mod critical;
pub mod deck;
pub mod floor;
pub mod generated_roof;
pub mod hip_roof;
pub mod ipc;
pub mod joints;
pub mod nodes;
pub mod notch;
pub mod panel;
pub mod plan_beam;
pub mod purlin_lateral;
pub mod roof;
pub mod roof_pair;
pub mod seat;
pub mod sill;
pub mod sizing;
pub mod structure3d;
pub mod structure3d_climate;
pub mod structure3d_elements;
pub mod structure3d_faces;
pub mod structure3d_library;
pub mod structure3d_nodes;
pub mod structure3d_overhang;
pub mod structure3d_panels;
pub mod structure3d_roof;
pub mod structure3d_spaced;
pub mod structure3d_sway;
pub mod structure3d_templates;
pub mod structure3d_walls;
pub mod truss;
pub mod valley_roof;
pub mod vierendeel;
pub mod wall;
pub mod wall_base;
pub mod wall_links;
pub mod wall_plate;
pub mod workflows;
