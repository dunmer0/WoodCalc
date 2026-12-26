//! Materiale, secțiuni și coeficienți de material pentru lemn.

pub mod coefficients;
pub mod material;
pub mod panels;
pub mod section;
pub mod steel;

pub use material::{LvlProps, MaterialKind, MaterialProps, StrengthClass};
pub use section::RectSection;
