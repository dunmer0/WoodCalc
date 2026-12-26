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

mod tables;
pub use tables::*;
#[cfg(test)]
mod tests;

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

/// Vântul în lungul coamei / al streșinii (θ = 90°): două pante după Tabel 4.4b (F, G, H, I), o
/// pantă după Tabel 4.3b (F = cea mai defavorabilă dintre F de sus și F de jos, G, H, I). Doar
/// suctiune.
pub fn roof_wind_90(
    site: &WindSite,
    roof: WindRoof,
    zone: RoofZone,
    alpha_deg: f64,
    area: f64,
) -> Result<RoofWind, WindError> {
    match roof {
        WindRoof::Duopitch => duopitch_wind_90(site, zone, alpha_deg, area),
        WindRoof::Monopitch => {
            if zone_index(zone) > 3 {
                return Err(WindError::ZoneNotOnRoof);
            }
            if alpha_deg < 5.0 {
                return duopitch_wind_90(site, zone, alpha_deg, area);
            }
            let at = |z| table_cpe(CpeTable::Mono90, z, alpha_deg, area);
            let mut cpe = at(TableZone::of(zone));
            if zone == RoofZone::F {
                cpe.cpe_neg = cpe.cpe_neg.min(at(TableZone::FUp).cpe_neg);
            }
            Ok(net_wind(site, cpe))
        }
    }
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
