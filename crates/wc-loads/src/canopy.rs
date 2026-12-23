//! Vântul pe copertine (acoperișuri fără închideri verticale permanente), CR 1-1-4/2012 4.3.
//!
//! - cf: coeficientul global de forță, pentru rezultantă (stâlpi, fundații), cu centrul de
//!   presiune la d/4 (o pantă, Fig. 4.16) sau în centrul fiecărei ape (două pante, Fig. 4.17);
//! - cp,net: presiunea rezultantă locală, pe zonele A, B, C (o pantă, Tabel 4.6) sau A, B, C, D
//!   (două pante, Tabel 4.7), pentru elementele acoperișului și prinderile lui;
//! - valorile maxime (apăsare) nu depind de coeficientul de obstrucție φ, cele minime (ridicare)
//!   se interpolează liniar între φ = 0 (gol dedesubt) și φ = 1 (spațiu blocat);
//! - cp,net și cf cuprind presiunea de pe ambele fețe: nu se adună presiune interioară.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanopyRoof {
    Monopitch,
    /// Unghi pozitiv: coamă la mijloc; negativ: dolie la mijloc
    Duopitch,
}

/// Zona: A mijlocul, B fâșia b/10 de la capete (fronton), C fâșia d/10 de la margini (streașină),
/// D fâșia d/5 de la coamă / dolie (doar la două pante).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CanopyZone {
    A,
    B,
    C,
    D,
}

/// [cf, A, B, C, D]
type Row = [f64; 5];

/// (unghi, maxim, minim φ = 0, minim φ = 1), Tabel 4.6
const MONO: [(f64, Row, Row, Row); 7] = [
    (
        0.0,
        [0.2, 0.5, 1.8, 1.1, 0.0],
        [-0.5, -0.6, -1.3, -1.4, 0.0],
        [-1.3, -1.5, -1.8, -2.2, 0.0],
    ),
    (
        5.0,
        [0.4, 0.8, 2.1, 1.3, 0.0],
        [-0.7, -1.1, -1.7, -1.8, 0.0],
        [-1.4, -1.6, -2.2, -2.5, 0.0],
    ),
    (
        10.0,
        [0.5, 1.2, 2.4, 1.6, 0.0],
        [-0.9, -1.5, -2.0, -2.1, 0.0],
        [-1.4, -1.6, -2.6, -2.7, 0.0],
    ),
    (
        15.0,
        [0.7, 1.4, 2.7, 1.8, 0.0],
        [-1.1, -1.8, -2.4, -2.5, 0.0],
        [-1.4, -1.6, -2.9, -3.0, 0.0],
    ),
    (
        20.0,
        [0.8, 1.7, 2.9, 2.1, 0.0],
        [-1.3, -2.2, -2.8, -2.9, 0.0],
        [-1.4, -1.6, -2.9, -3.0, 0.0],
    ),
    (
        25.0,
        [1.0, 2.0, 3.1, 2.3, 0.0],
        [-1.6, -2.6, -3.2, -3.2, 0.0],
        [-1.4, -1.5, -2.5, -2.8, 0.0],
    ),
    (
        30.0,
        [1.2, 2.2, 3.2, 2.4, 0.0],
        [-1.8, -3.0, -3.8, -3.6, 0.0],
        [-1.4, -1.5, -2.2, -2.7, 0.0],
    ),
];

/// Tabel 4.7
const DUO: [(f64, Row, Row, Row); 10] = [
    (
        -20.0,
        [0.7, 0.8, 1.6, 0.6, 1.7],
        [-0.7, -0.9, -1.3, -1.6, -0.6],
        [-1.3, -1.5, -2.4, -2.4, -0.6],
    ),
    (
        -15.0,
        [0.5, 0.6, 1.5, 0.7, 1.4],
        [-0.6, -0.8, -1.3, -1.6, -0.6],
        [-1.4, -1.6, -2.7, -2.6, -0.6],
    ),
    (
        -10.0,
        [0.4, 0.6, 1.4, 0.8, 1.1],
        [-0.6, -0.8, -1.3, -1.5, -0.6],
        [-1.4, -1.6, -2.7, -2.6, -0.6],
    ),
    (
        -5.0,
        [0.3, 0.5, 1.5, 0.8, 0.8],
        [-0.5, -0.7, -1.3, -1.6, -0.6],
        [-1.3, -1.5, -2.4, -2.4, -0.6],
    ),
    (
        5.0,
        [0.3, 0.6, 1.8, 1.3, 0.4],
        [-0.6, -0.6, -1.4, -1.4, -1.1],
        [-1.3, -1.3, -2.0, -1.8, -1.5],
    ),
    (
        10.0,
        [0.4, 0.7, 1.8, 1.4, 0.4],
        [-0.7, -0.7, -1.5, -1.4, -1.4],
        [-1.3, -1.3, -2.0, -1.8, -1.8],
    ),
    (
        15.0,
        [0.4, 0.9, 1.9, 1.4, 0.4],
        [-0.8, -0.9, -1.7, -1.4, -1.8],
        [-1.3, -1.3, -2.2, -1.6, -2.1],
    ),
    (
        20.0,
        [0.6, 1.1, 1.9, 1.5, 0.4],
        [-0.9, -1.2, -1.8, -1.4, -2.0],
        [-1.3, -1.4, -2.2, -1.6, -2.1],
    ),
    (
        25.0,
        [0.7, 1.2, 1.9, 1.6, 0.5],
        [-1.0, -1.4, -1.9, -1.4, -2.0],
        [-1.3, -1.4, -2.0, -1.5, -2.0],
    ),
    (
        30.0,
        [0.9, 1.3, 1.9, 1.6, 0.7],
        [-1.0, -1.4, -1.9, -1.4, -2.0],
        [-1.3, -1.4, -1.8, -1.4, -2.0],
    ),
];

/// Panta maximă din tabele [°]; peste ea se folosesc valorile de la 30°
pub const CANOPY_MAX_SLOPE: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CanopyCoef {
    /// Maxim (apăsare, ≥ 0)
    pub max: f64,
    /// Minim (ridicare, ≤ 0)
    pub min: f64,
}

fn coef(roof: CanopyRoof, col: usize, alpha_deg: f64, obstruction: Option<f64>) -> CanopyCoef {
    let t: &[(f64, Row, Row, Row)] = match roof {
        CanopyRoof::Monopitch => &MONO,
        CanopyRoof::Duopitch => &DUO,
    };
    let a = match roof {
        CanopyRoof::Monopitch => alpha_deg.abs(),
        CanopyRoof::Duopitch => alpha_deg,
    }
    .clamp(t[0].0, t[t.len() - 1].0);
    let k = t
        .windows(2)
        .position(|w| a <= w[1].0)
        .unwrap_or(t.len() - 2);
    let (lo, hi) = (&t[k], &t[k + 1]);
    let s = (a - lo.0) / (hi.0 - lo.0);
    let ip = |x: &Row, y: &Row| x[col] + s * (y[col] - x[col]);
    let (m0, m1) = (ip(&lo.2, &hi.2), ip(&lo.3, &hi.3));
    CanopyCoef {
        max: ip(&lo.1, &hi.1),
        min: match obstruction {
            Some(f) => m0 + f.clamp(0.0, 1.0) * (m1 - m0),
            None => m0.min(m1),
        },
    }
}

/// cp,net pe zonă. `obstruction` = φ (0…1); `None` = cel mai defavorabil dintre φ = 0 și φ = 1.
pub fn canopy_cp(
    roof: CanopyRoof,
    zone: CanopyZone,
    alpha_deg: f64,
    obstruction: Option<f64>,
) -> CanopyCoef {
    let zone = match (roof, zone) {
        (CanopyRoof::Monopitch, CanopyZone::D) => CanopyZone::A,
        (_, z) => z,
    };
    coef(roof, zone as usize + 1, alpha_deg, obstruction)
}

/// cf global.
pub fn canopy_cf(roof: CanopyRoof, alpha_deg: f64, obstruction: Option<f64>) -> CanopyCoef {
    coef(roof, 0, alpha_deg, obstruction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_values_and_interpolation() {
        let c = canopy_cp(CanopyRoof::Duopitch, CanopyZone::D, 25.0, Some(0.0));
        assert_eq!((c.max, c.min), (0.5, -2.0));
        let c = canopy_cp(CanopyRoof::Monopitch, CanopyZone::B, 7.5, Some(0.5));
        // max: (2,1 + 2,4)/2; min: media dintre φ = 0 (−1,85) și φ = 1 (−2,4)
        assert!((c.max - 2.25).abs() < 1e-12 && (c.min + 2.125).abs() < 1e-12);
        // φ necunoscut: cel mai defavorabil; la 25°, o pantă, φ = 0 ridică mai mult
        assert_eq!(
            canopy_cp(CanopyRoof::Monopitch, CanopyZone::A, 25.0, None).min,
            -2.6
        );
        assert_eq!(
            canopy_cf(CanopyRoof::Duopitch, -10.0, None),
            CanopyCoef {
                max: 0.4,
                min: -1.4
            }
        );
        // peste 30° rămân valorile de la 30°
        assert_eq!(
            canopy_cf(CanopyRoof::Monopitch, 45.0, Some(0.0)),
            CanopyCoef {
                max: 1.2,
                min: -1.8
            }
        );
    }
}
