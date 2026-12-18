//! Corpurile din nod. Solverul vede un corp doar prin:
//! - numărul de grade de libertate;
//! - cum se exprimă deplasarea unui punct al corpului prin gradele lui de libertate (aici se
//!   prinde o tijă);
//! - rigiditatea proprie a corpului (zero la corpul rigid; matricea elementelor finite la o placă
//!   discretizată).
//!
//! Astfel, trecerea de la placa rigidă la placa în elemente finite înseamnă doar un nou tip care
//! implementează [`Body`].

use crate::geometry::P2;

/// O combinație liniară de grade de libertate locale: u_x(p) = Σ c·q[i], la fel u_y.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointMap {
    pub x: Vec<(usize, f64)>,
    pub y: Vec<(usize, f64)>,
}

pub trait Body {
    fn dofs(&self) -> usize;
    /// Deplasarea punctului `p` (coordonate globale, mm) în funcție de gradele de libertate.
    fn point_map(&self, p: P2) -> PointMap;
    /// Rigiditatea proprie, ca triplete (i, j, k) în gradele de libertate locale.
    fn stiffness(&self) -> Vec<(usize, usize, f64)> {
        Vec::new()
    }
    /// Gradul de libertate pe care se aplică o forță și un moment în origine: (ux, uy, θ);
    /// `None` dacă corpul nu poate primi încărcări concentrate (ex. placa).
    fn load_dofs(&self) -> Option<[usize; 3]>;
}

/// Corp rigid în plan: q = (ux, uy, θ), rotația în jurul originii nodului.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RigidBody;

impl Body for RigidBody {
    fn dofs(&self) -> usize {
        3
    }
    fn point_map(&self, p: P2) -> PointMap {
        // u(p) = u0 + θ × p = (ux − θ·py, uy + θ·px)
        PointMap {
            x: vec![(0, 1.0), (2, -p[1])],
            y: vec![(1, 1.0), (2, p[0])],
        }
    }
    fn load_dofs(&self) -> Option<[usize; 3]> {
        Some([0, 1, 2])
    }
}
