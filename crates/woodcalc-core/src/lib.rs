//! WoodCalc – fațada de calcul folosită de aplicație.
//!
//! Re-exportă crate-urile de bază și adaugă fluxurile de lucru compuse:
//! verificarea unui element pornind de la eforturile caracteristice pe acțiuni.

pub use wc_actions as actions;
pub use wc_common as common;
pub use wc_connections as connections;
pub use wc_drawing as drawing;
pub use wc_ec5 as ec5;
pub use wc_foundation as footing;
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
pub mod building;
pub mod catalog;
pub mod floor;
pub mod foundation;
pub mod ipc;
pub mod joints;
pub mod panel;
pub mod roof;
pub mod sizing;
pub mod structure3d;
pub mod truss;
pub mod wall;
pub mod workflows;
