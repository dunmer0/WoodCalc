//! Secțiuni transversale. Convenție: `b` lățimea (pe axa z-z), `h` înălțimea
//! (pe direcția încărcării gravitaționale). Axa tare este y-y.
//! În JSON dimensiunile sunt în mm.

use serde::{Deserialize, Serialize};
use wc_common::units::{mm, ratio, serde_mm, Area, Length, SecondMoment, SectionModulus};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectSection {
    #[serde(with = "serde_mm")]
    pub b: Length,
    #[serde(with = "serde_mm")]
    pub h: Length,
}

impl RectSection {
    pub fn new(b: Length, h: Length) -> Self {
        Self { b, h }
    }
    /// Constructor comod cu dimensiuni în mm.
    pub fn mm(b: f64, h: f64) -> Self {
        Self { b: mm(b), h: mm(h) }
    }
    pub fn area(&self) -> Area {
        self.b * self.h
    }
    /// Modul de rezistență față de axa tare y-y
    pub fn w_y(&self) -> SectionModulus {
        self.b * self.h * self.h / 6.0
    }
    /// Modul de rezistență față de axa slabă z-z
    pub fn w_z(&self) -> SectionModulus {
        self.h * self.b * self.b / 6.0
    }
    pub fn i_y(&self) -> SecondMoment {
        self.b * self.h * self.h * self.h / 12.0
    }
    pub fn i_z(&self) -> SecondMoment {
        self.h * self.b * self.b * self.b / 12.0
    }
    /// Raza de girație față de y-y
    pub fn r_y(&self) -> Length {
        self.h / 12f64.sqrt()
    }
    pub fn r_z(&self) -> Length {
        self.b / 12f64.sqrt()
    }
    /// Momentul de inerție la torsiune (secțiune dreptunghiulară, formula aproximativă).
    pub fn i_tor(&self) -> SecondMoment {
        let (t, d) = if self.b <= self.h {
            (self.b, self.h)
        } else {
            (self.h, self.b)
        };
        let r = ratio(t / d);
        d * t * t * t * (1.0 / 3.0 - 0.21 * r * (1.0 - r.powi(4) / 12.0))
    }
    /// Secțiunea de `n` ori mai lată (piese alăturate lucrând împreună).
    pub fn widened(&self, n: f64) -> Self {
        Self::new(self.b * n, self.h)
    }
    /// Dimensiunea maximă a secțiunii
    pub fn max_dim(&self) -> Length {
        if self.b >= self.h {
            self.b
        } else {
            self.h
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_common::units::{in_mm3, in_mm4};

    #[test]
    fn properties() {
        let s = RectSection::mm(100.0, 200.0);
        assert!((in_mm3(s.w_y()) - 666_666.666_666_7).abs() < 1e-3);
        assert!((in_mm4(s.i_y()) - 66_666_666.666_67).abs() < 1e-1);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(json, r#"{"b":100.0,"h":200.0}"#);
    }
}
