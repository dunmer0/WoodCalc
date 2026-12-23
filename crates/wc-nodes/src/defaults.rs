//! Valorile implicite comune nodurilor, papucilor și ansamblurilor (câmpuri JSON lipsă).

/// Limita de curgere a plăcilor de oțel [N/mm²] (S235).
pub fn fy() -> f64 {
    235.0
}
/// Rezistența la rupere a plăcilor de oțel [N/mm²] (S235).
pub fn fu() -> f64 {
    360.0
}
/// Limita de lunecare a tijelor [mm].
pub fn slip() -> f64 {
    10.0
}
/// Găurile plăcuțelor perforate [mm].
pub fn perforated_hole() -> f64 {
    5.0
}

pub(crate) fn one_piece() -> usize {
    1
}
