//! Valori implicite pentru câmpurile opționale din JSON (`#[serde(default = "...")]`),
//! folosite de toate crate-urile în locul funcțiilor mici repetate în fiecare modul.

use crate::units::{mm, Length};

pub fn yes() -> bool {
    true
}
pub fn one() -> f64 {
    1.0
}
pub fn one_usize() -> usize {
    1
}
pub fn two_usize() -> usize {
    2
}
/// Coeficientul de forfecare al secțiunii dreptunghiulare (Timoshenko), κ = 5/6.
pub fn kappa_rect() -> f64 {
    5.0 / 6.0
}
pub fn zero_length() -> Length {
    mm(0.0)
}
