//! Noduri de lemn cu mai multe piese prinse cu tije (cuie, șuruburi, buloane, dorni), eventual
//! printr-o placă metalică de formă oarecare.
//!
//! Modelul (etapa 1):
//! - fiecare piesă și placa sunt **corpuri** ([`body::Body`]); acum corpuri rigide cu 3 grade de
//!   libertate (ux, uy, θ), mai târziu placa (și capetele pieselor) ca rețele de elemente finite,
//!   fără să se schimbe restul;
//! - fiecare tijă este un **arc** între două corpuri, cu rigiditatea Ku = 2/3·Kser × planuri
//!   (EC5 7.1, 2.2.2) și, opțional, comportare elasto-plastică: după ce forța atinge Fv,Rd la
//!   unghiul ei față de fibre, tija nu mai preia forță în plus (redistribuire, doar pentru tijele
//!   cu mod de cedare ductil);
//! - o piesă este **reazemul** (ca la IDEA StatiCa): preia forțele rămase neechilibrate.
//!
//! Unități în interior: N, mm, Nmm. La granița JSON: kN, kNm, mm.

pub mod anchors;
pub mod assembly;
pub mod body;
mod brittle;
mod convergence;
mod defaults;
pub mod fe;
pub mod fit;
pub mod geometry;
pub mod node;
pub mod perforated;
mod plies;
pub mod recovery;
pub mod rest;
pub mod shell;
pub mod shoe;
pub mod solver;
pub mod steel;
pub mod v3;

pub use fit::{EndFit, FitContact};
pub use node::{
    check_node, FastenerGroup, Link, MemberForces, NodeCase, NodeMember, NodePlate, NodeReport,
    NodeSpec, PlatePosition,
};
pub use perforated::PerforatedPlate;
pub use rest::{Contact, PostRest};
