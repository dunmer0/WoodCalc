//! Vântul pe acoperiș, CR 1-1-4/2012.
//!
//! we = γIw · cpe · qp(ze)   (3.1),   wi = γIw · cpi · qp(zi)
//!
//! - qb: presiunea de referință a vântului [kN/m²], dată de utilizator (fără zonare)
//! - qp(z) = ce(z) · qb, ce(z) = cpq(z) · cr²(z)   (2.13 – 2.15)
//! - cr²(z) = kr²(z0) · ln²(z/z0) pentru zmin ≤ z ≤ 200 m, altfel cr(zmin)   (2.6)
//! - Iv(z) = kI / (2,5 · ln(z/z0))   (2.11), cpq(z) = 1 + 2·g·Iv(z), g = 3,5
//! - cpe: Tabel 4.3a (acoperiș cu o pantă, θ = 0° și 180°) și Tabel 4.4a (două pante, θ = 0°);
//! - cpe la două pante, θ = 90°: Tabel 4.4b (zonele F, G, H, I; doar suctiune)
//! - zonele (Fig. 4.8): e = min(b, 2h), b = dimensiunea perpendiculară pe vânt
//!   - θ = 0°: F/G pe fâșia e/10 de la streașina expusă (F la colțuri, e/4 de la fronton), H restul
//!     apei expuse; J pe fâșia e/10 lângă coamă pe apa neexpusă, I restul
//!   - θ = 90°: F/G pe fâșia e/10 de la fronton (F pe e/4 de la streașină, G restul), H între e/10 și
//!     e/2, I mai departe
//! - pentru 1 m² < A < 10 m²: cpe = cpe,1 − (cpe,1 − cpe,10) · log10(A)

use serde::{Deserialize, Serialize};

use crate::snow::ImportanceClass;

impl ImportanceClass {
    /// γIw, CR 1-1-4/2012 3.1
    pub fn gamma_iw(self) -> f64 {
        match self {
            ImportanceClass::I | ImportanceClass::II => 1.15,
            ImportanceClass::III | ImportanceClass::IV => 1.0,
        }
    }
}

/// Categoria de teren, CR 1-1-4/2012 Tabel 2.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerrainCategory {
    /// Mare, lacuri, zone deschise spre vânt
    #[serde(rename = "0")]
    Zero,
    /// Lacuri, zone plate fără obstacole
    I,
    /// Vegetație joasă, obstacole izolate
    II,
    /// Sate, zone suburbane, păduri
    III,
    /// Zone urbane dens construite
    IV,
}

impl TerrainCategory {
    /// z0 – lungimea de rugozitate [m]
    pub fn z0(self) -> f64 {
        match self {
            TerrainCategory::Zero => 0.003,
            TerrainCategory::I => 0.01,
            TerrainCategory::II => 0.05,
            TerrainCategory::III => 0.3,
            TerrainCategory::IV => 1.0,
        }
    }
    /// zmin [m]
    pub fn z_min(self) -> f64 {
        match self {
            TerrainCategory::Zero | TerrainCategory::I => 1.0,
            TerrainCategory::II => 2.0,
            TerrainCategory::III => 5.0,
            TerrainCategory::IV => 10.0,
        }
    }
    /// kr(z0) = 0,189 · (z0/0,05)^0,07   (Tabel 2.2)
    pub fn k_r(self) -> f64 {
        0.189 * (self.z0() / 0.05).powf(0.07)
    }
    /// kI = √β, β = 4,5 − 0,856·ln z0 ≤ 7,5   (2.12, Tabel 2.3)
    pub fn k_i(self) -> f64 {
        (4.5 - 0.856 * self.z0().ln()).min(7.5).sqrt()
    }
}

/// Factorul de vârf g, CR 1-1-4/2012 2.5
pub const PEAK_FACTOR: f64 = 3.5;

/// Profilul presiunii vântului la o înălțime z.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindProfile {
    pub z: f64,
    pub cr2: f64,
    pub iv: f64,
    pub cpq: f64,
    pub ce: f64,
    /// qp(z) [kN/m²]
    pub qp: f64,
}

pub fn wind_profile(q_b: f64, terrain: TerrainCategory, z: f64) -> WindProfile {
    let zz = z.clamp(terrain.z_min(), 200.0);
    let ln = (zz / terrain.z0()).ln();
    let cr2 = (terrain.k_r() * ln).powi(2);
    let iv = terrain.k_i() / (2.5 * ln);
    let cpq = 1.0 + 2.0 * PEAK_FACTOR * iv;
    let ce = cpq * cr2;
    WindProfile {
        z,
        cr2,
        iv,
        cpq,
        ce,
        qp: ce * q_b,
    }
}

/// Datele de amplasament pentru vânt (la nivel de proiect).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindSite {
    /// qb – presiunea de referință [kN/m²]
    pub q_b: f64,
    pub terrain: TerrainCategory,
    /// ze – înălțimea de referință (pentru acoperiș: înălțimea construcției) [m]
    pub z_e: f64,
    pub importance: ImportanceClass,
    /// Se ține cont de presiunea interioară cpi = +0,2 / −0,3 (4.2.9, când nu se poate stabili altfel)
    #[serde(default = "wc_common::defaults::yes")]
    pub internal_pressure: bool,
    /// Dimensiunile clădirii în plan, pentru lățimea fâșiilor F/G/J; `None` = fiecare zonă se pune
    /// pe toată bara (acoperitor)
    #[serde(default)]
    pub building: Option<Building>,
}

/// Dimensiunile în plan ale clădirii [m]; înălțimea h este `z_e`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Building {
    /// Lungimea, în lungul coamei
    pub length: f64,
    /// Lățimea, perpendicular pe coamă (în sensul căpriorilor)
    pub width: f64,
}

impl WindSite {
    /// e = min(b, 2h) pentru vânt perpendicular pe coamă (θ = 0°, b = lungimea) și paralel
    /// cu coama (θ = 90°, b = lățimea)
    pub fn e_lengths(&self) -> Option<(f64, f64)> {
        self.building.map(|b| {
            let h2 = 2.0 * self.z_e;
            (b.length.min(h2), b.width.min(h2))
        })
    }
}

impl WindSite {
    pub fn profile(&self) -> WindProfile {
        wind_profile(self.q_b, self.terrain, self.z_e)
    }
    /// Presiunea de vârf de calcul γIw · qp(z_e) [kN/m²], care se înmulțește cu cp.
    pub fn design_qp(&self) -> f64 {
        self.importance.gamma_iw() * self.profile().qp
    }
    /// (cpi cel mai defavorabil la presiune, cpi cel mai defavorabil la suctiune)
    pub fn cpi(&self) -> (f64, f64) {
        if self.internal_pressure {
            (-0.3, 0.2)
        } else {
            (0.0, 0.0)
        }
    }
}

/// Tipul acoperișului pentru coeficienții de presiune.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindRoof {
    /// O pantă: înfășurătoarea direcțiilor θ = 0° și θ = 180°
    Monopitch,
    /// Două pante, θ = 0° (zonele I, J pe apa sub vânt)
    Duopitch,
}

/// Zona de pe acoperiș (Fig. 4.7 / 4.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoofZone {
    F,
    G,
    H,
    I,
    J,
    /// K, L, M, N: doar la acoperișul în patru ape (Fig. 4.9 / EN Fig. 7.9)
    K,
    L,
    M,
    N,
}

/// (cpe,10 negativ, cpe,10 pozitiv, cpe,1 negativ, cpe,1 pozitiv); 0 = cazul nu există
type Cpe = [f64; 4];

const ANGLES: [f64; 6] = [5.0, 15.0, 30.0, 45.0, 60.0, 75.0];

const fn c(n10: f64, p10: f64, n1: f64, p1: f64) -> Cpe {
    [n10, p10, n1, p1]
}

/// Tabel 4.4a, θ = 0°: [unghi][F, G, H, I, J]. Zonele F, G, H coincid cu Tabel 4.3a, θ = 0°.
const DUO_0: [[Cpe; 5]; 6] = [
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
const DUO_90: [[Cpe; 4]; 6] = [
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
const MONO_180: [[Cpe; 3]; 6] = [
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
const MONO_90: [[Cpe; 5]; 6] = [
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
const NEG_ANGLES: [f64; 4] = [5.0, 15.0, 30.0, 45.0];

/// Tabel 4.4a, unghiuri negative, θ = 0°: [unghi][F, G, H, I, J]
const TROUGH_0: [[Cpe; 5]; 4] = [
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
const TROUGH_90: [[Cpe; 4]; 4] = [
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
const FLAT: [Cpe; 4] = [
    c(-1.8, 0.0, -2.5, 0.0),
    c(-1.2, 0.0, -2.0, 0.0),
    c(-0.7, 0.0, -1.2, 0.0),
    c(-0.2, 0.2, -0.2, 0.2),
];

fn zone_index(z: RoofZone) -> usize {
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
fn interp(alpha: f64, at: impl Fn(usize) -> Cpe) -> Cpe {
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
fn for_area(c10: f64, c1: f64, area: f64) -> f64 {
    if area <= 1.0 {
        c1
    } else if area >= 10.0 {
        c10
    } else {
        c1 - (c1 - c10) * area.log10()
    }
}

/// Coeficienții de presiune exterioară pentru o zonă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExternalPressure {
    /// cpe pentru cazul cu suctiune (≤ 0)
    pub cpe_neg: f64,
    /// cpe pentru cazul cu presiune (≥ 0)
    pub cpe_pos: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum WindError {
    /// Zona nu există pentru tipul de acoperiș (I, J doar la două pante)
    ZoneNotOnRoof,
}

impl std::fmt::Display for WindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "zonele I și J există doar la acoperișurile în două ape (CR 1-1-4 Tabel 4.4a)"
        )
    }
}

/// cpe pentru acoperiș, unghiul α [°] și aria încărcată A [m²].
pub fn roof_cpe(
    roof: WindRoof,
    zone: RoofZone,
    alpha_deg: f64,
    area: f64,
) -> Result<ExternalPressure, WindError> {
    let zi = zone_index(zone);
    if zi > 4 || roof == WindRoof::Monopitch && zi > 2 {
        return Err(WindError::ZoneNotOnRoof);
    }
    let v: Cpe = if alpha_deg < 5.0 {
        FLAT[zi.min(3)]
    } else {
        let theta0 = interp(alpha_deg, |k| DUO_0[k][zi]);
        match roof {
            WindRoof::Duopitch => theta0,
            WindRoof::Monopitch => {
                let theta180 = interp(alpha_deg, |k| MONO_180[k][zi]);
                [
                    theta0[0].min(theta180[0]),
                    theta0[1].max(theta180[1]),
                    theta0[2].min(theta180[2]),
                    theta0[3].max(theta180[3]),
                ]
            }
        }
    };
    Ok(ExternalPressure {
        cpe_neg: for_area(v[0], v[2], area),
        cpe_pos: for_area(v[1], v[3], area),
    })
}

/// cpe pentru acoperiș în două ape, vânt paralel cu coama (θ = 90°), zonele F, G, H, I.
pub fn duopitch_cpe_90(
    zone: RoofZone,
    alpha_deg: f64,
    area: f64,
) -> Result<ExternalPressure, WindError> {
    let zi = zone_index(zone);
    if zi > 3 {
        return Err(WindError::ZoneNotOnRoof);
    }
    let v: Cpe = if alpha_deg < 5.0 {
        FLAT[zi]
    } else {
        interp(alpha_deg, |k| DUO_90[k][zi])
    };
    Ok(ExternalPressure {
        cpe_neg: for_area(v[0], v[2], area),
        cpe_pos: for_area(v[1], v[3], area),
    })
}

/// Acoperiș în patru ape, CR 1-1-4/2012 Tabel 4.5 (Fig. 4.9; = EN 1991-1-4 Tabel 7.5):
/// [unghi][F … N], unghiul fiind panta apei din vânt (α0 la θ = 0°, α90 la θ = 90°). Valorile au
/// fost verificate pe textul CR. Zonele I … N nu au valori pozitive.
const HIP: [[Cpe; 9]; 6] = [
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

/// cpe pentru acoperiș în patru ape (zonele F … N). `alpha_windward_deg` = panta apei din vânt
/// (nota 3 a tabelului: ea dă coeficienții pentru tot acoperișul).
pub fn hipped_cpe(zone: RoofZone, alpha_windward_deg: f64, area: f64) -> ExternalPressure {
    let zi = zone_index(zone);
    let v: Cpe = if alpha_windward_deg < 5.0 {
        FLAT[zi.min(3)]
    } else {
        interp(alpha_windward_deg, |k| HIP[k][zi])
    };
    ExternalPressure {
        cpe_neg: for_area(v[0], v[2], area),
        cpe_pos: for_area(v[1], v[3], area),
    }
}

/// Ca `roof_wind`, pentru acoperiș în patru ape.
pub fn hipped_wind(
    site: &WindSite,
    zone: RoofZone,
    alpha_windward_deg: f64,
    area: f64,
) -> RoofWind {
    net_wind(site, hipped_cpe(zone, alpha_windward_deg, area))
}

/// Presiunile nete pe acoperiș (exterior − interior), pozitiv = spre suprafață.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RoofWind {
    pub gamma_iw: f64,
    pub profile: WindProfile,
    pub cpe: ExternalPressure,
    pub cpi_pressure: f64,
    pub cpi_suction: f64,
    /// w la presiune [kN/m²] = γIw · qp · (cpe,pos − cpi)
    pub w_pressure: f64,
    /// w la suctiune [kN/m²] = γIw · qp · (cpe,neg − cpi), negativ
    pub w_suction: f64,
}

pub fn roof_wind(
    site: &WindSite,
    roof: WindRoof,
    zone: RoofZone,
    alpha_deg: f64,
    area: f64,
) -> Result<RoofWind, WindError> {
    Ok(net_wind(site, roof_cpe(roof, zone, alpha_deg, area)?))
}

/// Ca `roof_wind`, pentru acoperiș în două ape cu vânt paralel cu coama (θ = 90°).
pub fn duopitch_wind_90(
    site: &WindSite,
    zone: RoofZone,
    alpha_deg: f64,
    area: f64,
) -> Result<RoofWind, WindError> {
    Ok(net_wind(site, duopitch_cpe_90(zone, alpha_deg, area)?))
}

fn net_wind(site: &WindSite, cpe: ExternalPressure) -> RoofWind {
    let profile = site.profile();
    let g = site.importance.gamma_iw();
    let (cpi_p, cpi_s) = site.cpi();
    RoofWind {
        gamma_iw: g,
        profile,
        cpe,
        cpi_pressure: cpi_p,
        cpi_suction: cpi_s,
        w_pressure: g * profile.qp * (cpe.cpe_pos - cpi_p),
        w_suction: g * profile.qp * (cpe.cpe_neg - cpi_s),
    }
}

/// Vântul pe o zonă, pentru tabelul de ansamblu din interfață.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZoneWind {
    pub zone: RoofZone,
    pub wind: RoofWind,
}

/// Toate zonele unui acoperiș (F, G, H; plus I, J la două pante).
pub fn roof_wind_zones(
    site: &WindSite,
    roof: WindRoof,
    alpha_deg: f64,
    area: f64,
) -> Vec<ZoneWind> {
    let zones: &[RoofZone] = match roof {
        WindRoof::Monopitch => &[RoofZone::F, RoofZone::G, RoofZone::H],
        WindRoof::Duopitch => &[
            RoofZone::F,
            RoofZone::G,
            RoofZone::H,
            RoofZone::I,
            RoofZone::J,
        ],
    };
    zones
        .iter()
        .filter_map(|&zone| {
            roof_wind(site, roof, zone, alpha_deg, area)
                .ok()
                .map(|wind| ZoneWind { zone, wind })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_direction_tables() {
        use RoofZone::*;
        let c = |t, z, a| table_cpe(t, TableZone::of(z), a, 10.0);
        // Tabel 4.3a: o pantă la 15°, θ = 0° și 180° separat
        assert_eq!(c(CpeTable::Mono0, H, 15.0).cpe_pos, 0.2);
        assert_eq!(c(CpeTable::Mono180, F, 15.0).cpe_neg, -2.5);
        // Tabel 4.3b: F sus / F jos
        assert_eq!(
            table_cpe(CpeTable::Mono90, TableZone::FUp, 15.0, 10.0).cpe_neg,
            -2.4
        );
        assert_eq!(c(CpeTable::Mono90, F, 15.0).cpe_neg, -1.6);
        assert_eq!(c(CpeTable::Mono90, I, 30.0).cpe_neg, -0.8);
        // Tabel 4.4, unghi negativ
        assert!((c(CpeTable::Trough0, J, 22.5).cpe_neg + 0.75).abs() < 1e-12);
        assert_eq!(c(CpeTable::Trough90, F, 15.0).cpe_neg, -1.9);
        // aceleași valori ca funcțiile pe înfășurătoare
        assert_eq!(
            c(CpeTable::Duo0, J, 20.0),
            roof_cpe(WindRoof::Duopitch, J, 20.0, 10.0).unwrap()
        );
        assert_eq!(c(CpeTable::Hipped, L, 30.0), hipped_cpe(L, 30.0, 10.0));
    }

    #[test]
    fn duopitch_90_table() {
        // Tabel 4.4b: α = 30°, A ≥ 10 m²: F −1,1, G −1,4, H −0,8, I −0,5; la A ≤ 1 m²: F −1,5
        let c = |z, a| duopitch_cpe_90(z, 30.0, a).unwrap().cpe_neg;
        assert_eq!(c(RoofZone::F, 10.0), -1.1);
        assert_eq!(c(RoofZone::G, 10.0), -1.4);
        assert_eq!(c(RoofZone::H, 10.0), -0.8);
        assert_eq!(c(RoofZone::I, 1.0), -0.5);
        assert_eq!(c(RoofZone::F, 1.0), -1.5);
        assert!(duopitch_cpe_90(RoofZone::J, 30.0, 10.0).is_err());
        assert_eq!(
            duopitch_cpe_90(RoofZone::H, 30.0, 10.0).unwrap().cpe_pos,
            0.0
        );
    }

    #[test]
    fn duopitch_5deg_i_has_no_pressure() {
        // CR 1-1-4 Tabel 4.4a, α = 5°: I −0,6 (fără valoare pozitivă), J +0,2 / −0,6
        let i = roof_cpe(WindRoof::Duopitch, RoofZone::I, 5.0, 10.0).unwrap();
        assert_eq!((i.cpe_neg, i.cpe_pos), (-0.6, 0.0));
        let j = roof_cpe(WindRoof::Duopitch, RoofZone::J, 5.0, 10.0).unwrap();
        assert_eq!((j.cpe_neg, j.cpe_pos), (-0.6, 0.2));
    }

    #[test]
    fn hipped_matches_worked_example() {
        // exemplu publicat (EN 1991-1-4, α0 = α90 = 20°): F −0,77, G −0,70, H −0,27, I −0,47,
        // J −0,90, K −0,97, L −1,40, M −0,67, N −0,27
        use RoofZone::*;
        let want = [
            (F, -0.77),
            (G, -0.70),
            (H, -0.27),
            (I, -0.47),
            (J, -0.90),
            (K, -0.97),
            (L, -1.40),
            (M, -0.67),
            (N, -0.27),
        ];
        for (z, v) in want {
            let c = hipped_cpe(z, 20.0, 10.0).cpe_neg;
            assert!((c - v).abs() < 0.005, "{z:?}: {c}");
        }
        assert_eq!(hipped_cpe(L, 30.0, 1.0).cpe_neg, -2.0);
        assert_eq!(hipped_cpe(M, 30.0, 10.0).cpe_pos, 0.0);
        assert!(roof_cpe(WindRoof::Duopitch, K, 30.0, 10.0).is_err());
    }

    #[test]
    fn terrain_factors_match_tables() {
        // Tabel 2.2: kr = 0,155 / 0,169 / 0,189 / 0,214 / 0,233
        let kr: Vec<f64> = [
            TerrainCategory::Zero,
            TerrainCategory::I,
            TerrainCategory::II,
            TerrainCategory::III,
            TerrainCategory::IV,
        ]
        .iter()
        .map(|t| (t.k_r() * 1000.0).round() / 1000.0)
        .collect();
        assert_eq!(kr, vec![0.155, 0.169, 0.189, 0.214, 0.233]);
        // Tabel 2.3: kI = 2,74 / 2,74 / 2,66 / 2,35 / 2,12
        let ki: Vec<f64> = [
            TerrainCategory::Zero,
            TerrainCategory::I,
            TerrainCategory::II,
            TerrainCategory::III,
            TerrainCategory::IV,
        ]
        .iter()
        .map(|t| (t.k_i() * 100.0).round() / 100.0)
        .collect();
        assert_eq!(ki, vec![2.74, 2.74, 2.66, 2.35, 2.12]);
    }

    #[test]
    fn profile_category_ii_10m() {
        let p = wind_profile(0.5, TerrainCategory::II, 10.0);
        let ln = (10.0_f64 / 0.05).ln();
        let kr = 0.189;
        assert!((p.cr2 - (kr * ln).powi(2)).abs() < 1e-9);
        let iv = (4.5 - 0.856 * 0.05_f64.ln()).sqrt() / (2.5 * ln);
        assert!((p.iv - iv).abs() < 1e-12);
        assert!((p.ce - (1.0 + 7.0 * iv) * p.cr2).abs() < 1e-12);
        assert!((p.qp - 0.5 * p.ce).abs() < 1e-12);
        // sub zmin se folosește zmin
        let low = wind_profile(0.5, TerrainCategory::IV, 4.0);
        let at_min = wind_profile(0.5, TerrainCategory::IV, 10.0);
        assert_eq!(low.qp, at_min.qp);
    }

    #[test]
    fn duopitch_interpolation() {
        // 35° zona H: între 30° (−0,2 / +0,4) și 45° (0,0 / +0,6)
        let c = roof_cpe(WindRoof::Duopitch, RoofZone::H, 35.0, 20.0).unwrap();
        assert!((c.cpe_neg - (-0.2 + (0.2) * 5.0 / 15.0)).abs() < 1e-12);
        assert!((c.cpe_pos - (0.4 + 0.2 * 5.0 / 15.0)).abs() < 1e-12);
        // 15° zona F, A = 1 m²: cpe,1
        let f = roof_cpe(WindRoof::Duopitch, RoofZone::F, 15.0, 1.0).unwrap();
        assert_eq!(f.cpe_neg, -2.0);
        // A = 3,16 m² ≈ jumătate în log: −2,0 − (−2,0 + 0,9)·0,5
        let a = roof_cpe(WindRoof::Duopitch, RoofZone::F, 15.0, 10f64.sqrt()).unwrap();
        assert!((a.cpe_neg - (-1.45)).abs() < 1e-12);
    }

    #[test]
    fn monopitch_envelope_and_zones() {
        // 15° zona H: θ=0 −0,3/+0,2, θ=180 −0,9 → înfășurătoare −0,9 / +0,2
        let c = roof_cpe(WindRoof::Monopitch, RoofZone::H, 15.0, 10.0).unwrap();
        assert_eq!((c.cpe_neg, c.cpe_pos), (-0.9, 0.2));
        assert_eq!(
            roof_cpe(WindRoof::Monopitch, RoofZone::I, 15.0, 10.0),
            Err(WindError::ZoneNotOnRoof)
        );
    }

    #[test]
    fn net_pressures_with_internal() {
        let site = WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 8.0,
            importance: ImportanceClass::II,
            internal_pressure: true,
            building: None,
        };
        let w = roof_wind(&site, WindRoof::Duopitch, RoofZone::H, 30.0, 10.0).unwrap();
        let qp = site.profile().qp;
        assert!((w.w_pressure - 1.15 * qp * (0.4 + 0.3)).abs() < 1e-12);
        assert!((w.w_suction - 1.15 * qp * (-0.2 - 0.2)).abs() < 1e-12);
    }
}
