//! Materiale, secțiuni și coeficienți de material pentru lemn.

pub mod coefficients;
pub mod material;
pub mod section;

pub use material::{MaterialKind, MaterialProps, StrengthClass};
pub use section::RectSection;
