//! WoodCalc – fațada de calcul folosită de aplicație.
//!
//! Re-exportă crate-urile de bază și adaugă fluxurile de lucru compuse:
//! verificarea unui element pornind de la eforturile caracteristice pe acțiuni.

pub use wc_actions as actions;
pub use wc_common as common;
pub use wc_ec5 as ec5;
pub use wc_materials as materials;

pub mod catalog;
pub mod workflows;
