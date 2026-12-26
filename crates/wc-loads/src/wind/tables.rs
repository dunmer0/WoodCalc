//! Tabelele de coeficienți de presiune exterioară c_pe pentru acoperișuri (CR 1-1-4 / EN 1991-1-4
//! Tabelele 7.2–7.5) și interpolarea în ele.

use serde::{Deserialize, Serialize};

use super::*;

/// (cpe,10 negativ, cpe,10 pozitiv, cpe,1 negativ, cpe,1 pozitiv); 0 = cazul nu există
pub(super) type Cpe = [f64; 4];

pub(super) const ANGLES: [f64; 6] = [5.0, 15.0, 30.0, 45.0, 60.0, 75.0];

pub(super) const fn c(n10: f64, p10: f64, n1: f64, p1: f64) -> Cpe {
    [n10, p10, n1, p1]
}

/// Tabel 4.4a, θ = 0°: [unghi][F, G, H, I, J]. Zonele F, G, H coincid cu Tabel 4.3a, θ = 0°.
pub(super) const DUO_0: [[Cpe; 5]; 6] = [
    [
        c(-1.7, 0.0, -2.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.6, 0.0, -1.2, 0.0),
        // CR 1-1-4 Tabel 4.4a: la 5° zona I are doar −0,6 (J are și +0,2)
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.6, 0.2, -0.6, 0.2),
    ],
    [
        c(-0.9, 0.2, -2.0, 0.2),
        c(-0.8, 0.2, -1.5, 0.2),
        c(-0.3, 0.2, -0.3, 0.2),
        c(-0.4, 0.0, -0.4, 0.0),
        c(-1.0, 0.0, -1.5, 0.0),
    ],
    [
        c(-0.5, 0.7, -1.5, 0.7),
        c(-0.5, 0.7, -1.5, 0.7),
        c(-0.2, 0.4, -0.2, 0.4),
        c(-0.4, 0.0, -0.4, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
    [
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.6, 0.0, 0.6),
        c(-0.2, 0.0, -0.2, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
    ],
    [
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.7, 0.0, 0.7),
        c(-0.2, 0.0, -0.2, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
    ],
    [
        c(0.0, 0.8, 0.0, 0.8),
        c(0.0, 0.8, 0.0, 0.8),
        c(0.0, 0.8, 0.0, 0.8),
        c(-0.2, 0.0, -0.2, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
    ],
];

/// Tabel 4.4b, θ = 90°: [unghi][F, G, H, I], doar valori negative
/// (la I tabelul are o singură valoare: cpe,1 = cpe,10)
pub(super) const DUO_90: [[Cpe; 4]; 6] = [
    [
        c(-1.6, 0.0, -2.2, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-0.7, 0.0, -1.2, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
    ],
    [
        c(-1.3, 0.0, -2.0, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-0.6, 0.0, -1.2, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
    [
        c(-1.1, 0.0, -1.5, 0.0),
        c(-1.4, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
    [
        c(-1.1, 0.0, -1.5, 0.0),
        c(-1.4, 0.0, -2.0, 0.0),
        c(-0.9, 0.0, -1.2, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
    [
        c(-1.1, 0.0, -1.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.0, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
    [
        c(-1.1, 0.0, -1.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.0, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
];

/// Tabel 4.3a, θ = 180°: [unghi][F, G, H]
pub(super) const MONO_180: [[Cpe; 3]; 6] = [
    [
        c(-2.3, 0.0, -2.5, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
    ],
    [
        c(-2.5, 0.0, -2.8, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-0.9, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.1, 0.0, -2.3, 0.0),
        c(-0.8, 0.0, -1.5, 0.0),
        c(-0.8, 0.0, -0.8, 0.0),
    ],
    [
        c(-0.6, 0.0, -1.3, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
        c(-0.7, 0.0, -0.7, 0.0),
    ],
    [
        c(-0.5, 0.0, -1.0, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
    [
        c(-0.5, 0.0, -1.0, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
];

/// Tabel 4.3b, o pantă, θ = 90°: [unghi][F sus, F jos, G, H, I], doar suctiune
pub(super) const MONO_90: [[Cpe; 5]; 6] = [
    [
        c(-2.1, 0.0, -2.6, 0.0),
        c(-2.1, 0.0, -2.4, 0.0),
        c(-1.8, 0.0, -2.0, 0.0),
        c(-0.6, 0.0, -1.2, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
    [
        c(-2.4, 0.0, -2.9, 0.0),
        c(-1.6, 0.0, -2.4, 0.0),
        c(-1.9, 0.0, -2.5, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
        c(-0.7, 0.0, -1.2, 0.0),
    ],
    [
        c(-2.1, 0.0, -2.9, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-1.5, 0.0, -2.0, 0.0),
        c(-1.0, 0.0, -1.3, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.5, 0.0, -2.4, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-1.4, 0.0, -2.0, 0.0),
        c(-1.0, 0.0, -1.3, 0.0),
        c(-0.9, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.0, 0.0, -1.3, 0.0),
        c(-0.7, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.0, 0.0, -1.3, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
    ],
];

/// Unghiurile negative (dolie la mijloc) din Tabel 4.4: −5°, −15°, −30°, −45°
pub(super) const NEG_ANGLES: [f64; 4] = [5.0, 15.0, 30.0, 45.0];

/// Tabel 4.4a, unghiuri negative, θ = 0°: [unghi][F, G, H, I, J]
pub(super) const TROUGH_0: [[Cpe; 5]; 4] = [
    [
        c(-2.3, 0.0, -2.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
        c(-0.6, 0.2, -0.6, 0.2),
        c(-0.6, 0.2, -0.6, 0.2),
    ],
    [
        c(-2.5, 0.0, -2.8, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-0.9, 0.0, -1.2, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
        c(-0.7, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.1, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.5, 0.0),
        c(-0.8, 0.0, -0.8, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.8, 0.0, -1.4, 0.0),
    ],
    [
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.8, 0.0, -0.8, 0.0),
        c(-0.7, 0.0, -0.7, 0.0),
        c(-1.0, 0.0, -1.5, 0.0),
    ],
];

/// Tabel 4.4b, unghiuri negative, θ = 90°: [unghi][F, G, H, I]
pub(super) const TROUGH_90: [[Cpe; 4]; 4] = [
    [
        c(-1.8, 0.0, -2.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.7, 0.0, -1.2, 0.0),
        c(-0.6, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.9, 0.0, -2.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.5, 0.0, -2.1, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.0, 0.0, -1.3, 0.0),
        c(-0.9, 0.0, -1.2, 0.0),
    ],
    [
        c(-1.4, 0.0, -2.0, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.0, 0.0, -1.3, 0.0),
        c(-0.9, 0.0, -1.2, 0.0),
    ],
];

/// Tabelul (și direcția vântului) din care se ia cpe, pentru calculul pe o direcție de vânt dată.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CpeTable {
    /// Tabel 4.2 (α < 5°)
    Flat,
    /// Tabel 4.3a: vântul spre streașina de jos / de sus
    Mono0,
    Mono180,
    /// Tabel 4.3b: vânt în lungul streșinii
    Mono90,
    /// Tabel 4.4a / 4.4b, coamă la mijloc
    Duo0,
    Duo90,
    /// Tabel 4.4a / 4.4b, unghi negativ (dolie la mijloc)
    Trough0,
    Trough90,
    /// Tabel 4.5
    Hipped,
}

/// Zona, cu F de la streașina de sus deosebit de F de la streașina de jos (doar în Tabel 4.3b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TableZone {
    Zone(ZoneId),
    FUp,
}

/// Indicele zonei F … N (ca `RoofZone`)
pub type ZoneId = u8;

impl TableZone {
    pub fn of(z: RoofZone) -> Self {
        TableZone::Zone(zone_index(z) as ZoneId)
    }
}

/// cpe din tabelul dat, pentru o singură direcție de vânt. Zona care nu există în tabel ia
/// zona curentă (H sau I).
pub fn table_cpe(table: CpeTable, zone: TableZone, alpha_deg: f64, area: f64) -> ExternalPressure {
    let zi = match zone {
        TableZone::Zone(z) => z as usize,
        TableZone::FUp => 0,
    };
    let a = alpha_deg.abs();
    let neg = |at: &dyn Fn(usize) -> Cpe| {
        let a = a.clamp(NEG_ANGLES[0], NEG_ANGLES[3]);
        let k = NEG_ANGLES.windows(2).position(|w| a <= w[1]).unwrap_or(2);
        let t = (a - NEG_ANGLES[k]) / (NEG_ANGLES[k + 1] - NEG_ANGLES[k]);
        let (lo, hi) = (at(k), at(k + 1));
        std::array::from_fn(|i| lo[i] + t * (hi[i] - lo[i]))
    };
    let v: Cpe = match table {
        CpeTable::Flat => FLAT[zi.min(3)],
        CpeTable::Mono0 => interp(a, |k| DUO_0[k][zi.min(2)]),
        CpeTable::Mono180 => interp(a, |k| MONO_180[k][zi.min(2)]),
        CpeTable::Mono90 => {
            let col = if zone == TableZone::FUp {
                0
            } else {
                zi.min(3) + 1
            };
            interp(a, |k| MONO_90[k][col])
        }
        CpeTable::Duo0 => interp(a, |k| DUO_0[k][zi.min(4)]),
        CpeTable::Duo90 => interp(a, |k| DUO_90[k][zi.min(3)]),
        CpeTable::Trough0 => neg(&|k| TROUGH_0[k][zi.min(4)]),
        CpeTable::Trough90 => neg(&|k| TROUGH_90[k][zi.min(3)]),
        CpeTable::Hipped => interp(a, |k| HIP[k][zi.min(8)]),
    };
    ExternalPressure {
        cpe_neg: for_area(v[0], v[2], area),
        cpe_pos: for_area(v[1], v[3], area),
    }
}

/// Acoperiș terasă (α < 5°), muchii ascuțite, Tabel 4.2: F, G, H, I (J → I)
pub(super) const FLAT: [Cpe; 4] = [
    c(-1.8, 0.0, -2.5, 0.0),
    c(-1.2, 0.0, -2.0, 0.0),
    c(-0.7, 0.0, -1.2, 0.0),
    c(-0.2, 0.2, -0.2, 0.2),
];

pub(super) fn zone_index(z: RoofZone) -> usize {
    match z {
        RoofZone::F => 0,
        RoofZone::G => 1,
        RoofZone::H => 2,
        RoofZone::I => 3,
        RoofZone::J => 4,
        RoofZone::K => 5,
        RoofZone::L => 6,
        RoofZone::M => 7,
        RoofZone::N => 8,
    }
}

/// Interpolare liniară după unghi (α limitat la 5° … 75°)
pub(super) fn interp(alpha: f64, at: impl Fn(usize) -> Cpe) -> Cpe {
    let a = alpha.clamp(ANGLES[0], ANGLES[5]);
    let k = ANGLES
        .windows(2)
        .position(|w| a <= w[1])
        .unwrap_or(ANGLES.len() - 2);
    let t = (a - ANGLES[k]) / (ANGLES[k + 1] - ANGLES[k]);
    let (lo, hi) = (at(k), at(k + 1));
    std::array::from_fn(|i| lo[i] + t * (hi[i] - lo[i]))
}

/// cpe pentru aria încărcată A [m²]
pub(super) fn for_area(c10: f64, c1: f64, area: f64) -> f64 {
    if area <= 1.0 {
        c1
    } else if area >= 10.0 {
        c10
    } else {
        c1 - (c1 - c10) * area.log10()
    }
}

/// Acoperiș în patru ape, CR 1-1-4/2012 Tabel 4.5 (Fig. 4.9; = EN 1991-1-4 Tabel 7.5):
/// [unghi][F … N], unghiul fiind panta apei din vânt (α0 la θ = 0°, α90 la θ = 90°). Valorile au
/// fost verificate pe textul CR. Zonele I … N nu au valori pozitive.
pub(super) const HIP: [[Cpe; 9]; 6] = [
    [
        c(-1.7, 0.0, -2.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.6, 0.0, -1.2, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.6, 0.0, -1.2, 0.0),
        c(-0.4, 0.0, -0.4, 0.0),
    ],
    [
        c(-0.9, 0.2, -2.0, 0.2),
        c(-0.8, 0.2, -1.5, 0.2),
        c(-0.3, 0.2, -0.3, 0.2),
        c(-0.5, 0.0, -0.5, 0.0),
        c(-1.0, 0.0, -1.5, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-1.4, 0.0, -2.0, 0.0),
        c(-0.6, 0.0, -1.2, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
    ],
    [
        c(-0.5, 0.5, -1.5, 0.5),
        c(-0.5, 0.7, -1.5, 0.7),
        c(-0.2, 0.4, -0.2, 0.4),
        c(-0.4, 0.0, -0.4, 0.0),
        c(-0.7, 0.0, -1.2, 0.0),
        c(-0.5, 0.0, -0.5, 0.0),
        c(-1.4, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
        c(-0.2, 0.0, -0.2, 0.0),
    ],
    [
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.6, 0.0, 0.6),
        c(-0.3, 0.0, -0.3, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
        c(-1.3, 0.0, -2.0, 0.0),
        c(-0.8, 0.0, -1.2, 0.0),
        c(-0.2, 0.0, -0.2, 0.0),
    ],
    [
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.7, 0.0, 0.7),
        c(0.0, 0.7, 0.0, 0.7),
        c(-0.3, 0.0, -0.3, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.4, 0.0, -0.4, 0.0),
        c(-0.2, 0.0, -0.2, 0.0),
    ],
    [
        c(0.0, 0.8, 0.0, 0.8),
        c(0.0, 0.8, 0.0, 0.8),
        c(0.0, 0.8, 0.0, 0.8),
        c(-0.3, 0.0, -0.3, 0.0),
        c(-0.6, 0.0, -0.6, 0.0),
        c(-0.3, 0.0, -0.3, 0.0),
        c(-1.2, 0.0, -2.0, 0.0),
        c(-0.4, 0.0, -0.4, 0.0),
        c(-0.2, 0.0, -0.2, 0.0),
    ],
];
