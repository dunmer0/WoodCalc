//! Secțiuni transversale. Convenție: `b` lățimea (pe axa z-z), `h` înălțimea
//! (pe direcția încărcării gravitaționale). Axa tare este y-y.
//! Unități: mm.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectSection {
    pub b: f64,
    pub h: f64,
}

impl RectSection {
    pub fn new(b: f64, h: f64) -> Self {
        Self { b, h }
    }
    pub fn area(&self) -> f64 {
        self.b * self.h
    }
    /// Modul de rezistență față de axa tare y-y [mm³]
    pub fn w_y(&self) -> f64 {
        self.b * self.h * self.h / 6.0
    }
    /// Modul de rezistență față de axa slabă z-z [mm³]
    pub fn w_z(&self) -> f64 {
        self.h * self.b * self.b / 6.0
    }
    pub fn i_y(&self) -> f64 {
        self.b * self.h.powi(3) / 12.0
    }
    pub fn i_z(&self) -> f64 {
        self.h * self.b.powi(3) / 12.0
    }
    /// Raza de girație față de y-y [mm]
    pub fn r_y(&self) -> f64 {
        self.h / 12f64.sqrt()
    }
    pub fn r_z(&self) -> f64 {
        self.b / 12f64.sqrt()
    }
    /// Momentul de inerție la torsiune [mm⁴] (secțiune dreptunghiulară, formula aproximativă).
    pub fn i_tor(&self) -> f64 {
        let (t, d) = if self.b <= self.h {
            (self.b, self.h)
        } else {
            (self.h, self.b)
        };
        let r = t / d;
        d * t.powi(3) * (1.0 / 3.0 - 0.21 * r * (1.0 - r.powi(4) / 12.0))
    }
}
