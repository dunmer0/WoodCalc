//! Oțel după SR EN 1993-1-1:2006 + NA:2008: catalog de profile dublu T laminate, clasa secțiunii,
//! rezistențe (M, V, M+V), flambaj prin încovoiere-răsucire și grinda simplu rezemată din plan.

pub mod beam;
pub mod ec3;
pub mod member;
pub mod profiles;
pub mod tubes;

pub use beam::{analyze_steel_beam, SteelBeam, SteelBeamInput, SteelBeamResult, SteelError};
pub use ec3::{LoadPosition, SteelGrade};
pub use profiles::{catalog, profile, ISection};
