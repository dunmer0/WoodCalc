//! Calcul static liniar al structurilor plane din bare.
//!
//! - metoda deplasărilor, 3 grade de libertate pe nod (ux, uz, φy), axa z în sus
//! - bare Timoshenko (include deformația din forfecare), articulații la capete
//! - fiecare bară este divizată intern în segmente; încărcările concentrate
//!   cad în noduri interne, deci eforturile și săgețile sunt exacte în stații
//!
//! API-ul public folosește mărimi `uom`; în interior calculul se face în SI (N, m).

// Cod numeric cu matrice: indexarea explicită e mai lizibilă decât iteratorii.
#![allow(clippy::needless_range_loop)]

pub mod beam;
pub mod frame;
mod linalg;

pub use beam::{BeamError, BeamLoad, BeamModel, BeamPart, PartKind, Stiffness, SupportKind};
pub use frame::{
    solve, Frame, FrameResult, LoadCase, LoadDirection, Member, MemberLoad, MemberResult,
    NodalLoad, Node, Reaction, StaticsError, Station, Support,
};
