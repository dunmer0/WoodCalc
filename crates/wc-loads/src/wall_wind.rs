//! Vântul pe pereții verticali ai clădirilor cu plan dreptunghiular, CR 1-1-4/2012 4.2.2
//! (Tabel 4.1, Fig. 4.5; identic cu SR EN 1991-1-4 Tabel 7.1, Fig. 7.5).
//!
//! - zonele: A, B, C pe pereții paraleli cu vântul, D peretele expus (presiune), E peretele
//!   din spate (suctiune);
//! - e = min(b, 2h), b = dimensiunea perpendiculară pe vânt, d = dimensiunea în direcția vântului;
//!   A pe e/5 de la muchia expusă, B până la e, C restul (C există doar dacă d > e);
//! - cpe depinde de h/d: la A, B, C valorile sunt aceleași, la D și E se interpolează liniar
//!   între h/d = 0,25, 1 și 5 (h/d > 5 → 5, h/d < 0,25 → 0,25);
//! - cpe,1 / cpe,10 după aria încărcată (ca la acoperiș);
//! - presiunea netă: w = γIw · qp(ze) · (cpe − cpi), cu cpi = −0,3 la D (presiune) și +0,2 la
//!   zonele cu suctiune (4.2.9, când nu se poate stabili altfel).
//!
//! Factorul de lipsă de corelare dintre D și E (0,85 la h/d ≤ 1, EN 1991-1-4 7.2.2(3)) nu se
//! aplică: aici se calculează elemente (montanți), nu forța globală pe clădire.

use serde::{Deserialize, Serialize};

use crate::wind::{ExternalPressure, RoofZone, WindProfile, WindSite};

/// Zona de pe pereții verticali (Fig. 4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallZone {
    A,
    B,
    C,
    D,
    E,
}

impl WallZone {
    pub const ALL: [WallZone; 5] = [
        WallZone::A,
        WallZone::B,
        WallZone::C,
        WallZone::D,
        WallZone::E,
    ];
    /// Zona e cu presiune (D) sau cu suctiune (celelalte)
    pub fn is_pressure(self) -> bool {
        self == WallZone::D
    }
}

/// (cpe,10, cpe,1) pentru h/d = 5, 1, ≤ 0,25
const HD: [f64; 3] = [5.0, 1.0, 0.25];
const TABLE: [[(f64, f64); 5]; 3] = [
    [
        (-1.2, -1.4),
        (-0.8, -1.1),
        (-0.5, -0.5),
        (0.8, 1.0),
        (-0.7, -0.7),
    ],
    [
        (-1.2, -1.4),
        (-0.8, -1.1),
        (-0.5, -0.5),
        (0.8, 1.0),
        (-0.5, -0.5),
    ],
    [
        (-1.2, -1.4),
        (-0.8, -1.1),
        (-0.5, -0.5),
        (0.7, 1.0),
        (-0.3, -0.3),
    ],
];

fn zone_index(z: WallZone) -> usize {
    match z {
        WallZone::A => 0,
        WallZone::B => 1,
        WallZone::C => 2,
        WallZone::D => 3,
        WallZone::E => 4,
    }
}

/// (cpe,10, cpe,1) la raportul h/d, interpolat liniar în Tabel 4.1.
pub fn wall_cpe_10_1(zone: WallZone, h_over_d: f64) -> (f64, f64) {
    let zi = zone_index(zone);
    let r = h_over_d.clamp(HD[2], HD[0]);
    let (k, t) = if r >= HD[1] {
        (0, (HD[0] - r) / (HD[0] - HD[1]))
    } else {
        (1, (HD[1] - r) / (HD[1] - HD[2]))
    };
    let (a, b) = (TABLE[k][zi], TABLE[k + 1][zi]);
    (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
}

/// cpe pentru aria încărcată A [m²] (1 m² < A < 10 m²: interpolare logaritmică).
pub fn wall_cpe(zone: WallZone, h_over_d: f64, area: f64) -> f64 {
    let (c10, c1) = wall_cpe_10_1(zone, h_over_d);
    if area <= 1.0 {
        c1
    } else if area >= 10.0 {
        c10
    } else {
        c1 - (c1 - c10) * area.log10()
    }
}

/// Vântul pe o zonă de perete.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallZoneWind {
    pub zone: WallZone,
    /// Raportul h/d folosit
    pub h_over_d: f64,
    pub gamma_iw: f64,
    pub profile: WindProfile,
    pub cpe: f64,
    pub cpi: f64,
    /// w net [kN/m²]: pozitiv = presiune spre interior, negativ = suctiune spre exterior
    pub w: f64,
}

/// Vântul net pe o zonă: la D cu cpi = −0,3, la zonele cu suctiune cu cpi = +0,2.
pub fn wall_wind(site: &WindSite, zone: WallZone, h_over_d: f64, area: f64) -> WallZoneWind {
    let profile = site.profile();
    let g = site.importance.gamma_iw();
    let (cpi_p, cpi_s) = site.cpi();
    let cpe = wall_cpe(zone, h_over_d, area);
    let cpi = if zone.is_pressure() { cpi_p } else { cpi_s };
    WallZoneWind {
        zone,
        h_over_d,
        gamma_iw: g,
        profile,
        cpe,
        cpi,
        w: g * profile.qp * (cpe - cpi),
    }
}

/// Toate zonele A–E. Fără dimensiunile clădirii se ia h/d = 5 (cel mai defavorabil la E),
/// altfel raportul cel mai defavorabil dintre cele două direcții ale vântului.
pub fn wall_wind_zones(site: &WindSite, area: f64) -> Vec<WallZoneWind> {
    let ratios = wall_h_over_d(site);
    WallZone::ALL
        .iter()
        .map(|&z| {
            ratios
                .iter()
                .map(|&r| wall_wind(site, z, r, area))
                .max_by(|a, b| a.w.abs().total_cmp(&b.w.abs()))
                .expect("cel puțin un raport h/d")
        })
        .collect()
}

/// Rapoartele h/d posibile: vânt perpendicular pe lungime (d = lățimea) și pe lățime
/// (d = lungimea); fără clădire, h/d = 5.
pub fn wall_h_over_d(site: &WindSite) -> Vec<f64> {
    match site.building {
        Some(b) if b.length > 0.0 && b.width > 0.0 => {
            vec![site.z_e / b.width, site.z_e / b.length]
        }
        _ => vec![5.0],
    }
}

/// Vântul pe fața de jos a unei streșini, lângă zona `roof` a acoperișului (4.2.1(4), Fig. 4.3):
/// zona peretelui alăturat și cpe al ei. θ = 0° = vântul perpendicular pe streașină, 90° = în
/// lungul ei. Unde poziția sau raportul h/d nu se știu, se ia valoarea care ridică mai mult.
pub fn soffit_cpe(site: &WindSite, theta: u16, roof: RoofZone, area: f64) -> (WallZone, f64) {
    use RoofZone::*;
    let b = site.building.filter(|b| b.length > 0.0 && b.width > 0.0);
    if theta != 90 {
        let zone = match roof {
            I | J | K => WallZone::E,
            _ => WallZone::D,
        };
        let hd = b.map_or(if zone == WallZone::D { HD[0] } else { HD[2] }, |b| {
            site.z_e / b.width
        });
        return (zone, wall_cpe(zone, hd, area));
    }
    let zone = match roof {
        // fâșia de e/10 de la marginea din vânt e în A (e/5)
        F | G | L => WallZone::A,
        // până la e/2: A și B
        H | M => WallZone::B,
        // C există doar dacă d > e
        _ => match b {
            Some(b) if b.length <= b.width.min(2.0 * site.z_e) => WallZone::B,
            _ => WallZone::C,
        },
    };
    (zone, wall_cpe(zone, HD[0], area))
}

/// Presiunea luată sub streașină: sucțiunea, care o trage în jos, se ia doar în ipotezele de apăsare;
/// în cele de ridicare ar fi un efect favorabil și se ignoră (acoperitor față de normă).
pub fn soffit_used(cpe: f64, uplift: bool) -> f64 {
    if uplift {
        cpe.max(0.0)
    } else {
        cpe
    }
}

/// Lățimile zonelor pe pereții paraleli cu vântul: (A, B) [m]; C e restul până la d.
pub fn wall_zone_widths(e: f64, d: f64) -> (f64, f64) {
    let a = (e / 5.0).min(d);
    let b = (e - a).min(d - a).max(0.0);
    (a, b)
}

/// Forța orizontală de calcul pe fațadă, pentru diafragmele de perete: presiune la D plus
/// suctiune la E, pe aria dată [kN pe m² de fațadă]: γIw · qp · (cpe,10,D − cpe,10,E).
/// Presiunea interioară se anulează între cele două fețe. Se ia h/d cel mai defavorabil.
pub fn facade_pressure(site: &WindSite) -> f64 {
    let q = site.design_qp();
    wall_h_over_d(site)
        .iter()
        .map(|&r| {
            let (d, _) = wall_cpe_10_1(WallZone::D, r);
            let (e, _) = wall_cpe_10_1(WallZone::E, r);
            q * (d - e)
        })
        .fold(0.0, f64::max)
}

/// Coeficienții unei zone de perete, pentru afișare (ca la acoperiș).
pub fn wall_external(zone: WallZone, h_over_d: f64, area: f64) -> ExternalPressure {
    let c = wall_cpe(zone, h_over_d, area);
    ExternalPressure {
        cpe_neg: c.min(0.0),
        cpe_pos: c.max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snow::ImportanceClass;
    use crate::wind::{Building, TerrainCategory};

    #[test]
    fn table_4_1_values() {
        // h/d = 5: D +0,8 / +1,0, E −0,7; h/d = 1: E −0,5; h/d ≤ 0,25: D +0,7, E −0,3
        assert_eq!(wall_cpe_10_1(WallZone::D, 5.0), (0.8, 1.0));
        assert_eq!(wall_cpe_10_1(WallZone::E, 8.0), (-0.7, -0.7));
        assert_eq!(wall_cpe_10_1(WallZone::E, 1.0), (-0.5, -0.5));
        assert_eq!(wall_cpe_10_1(WallZone::D, 0.1), (0.7, 1.0));
        assert_eq!(wall_cpe_10_1(WallZone::A, 0.5), (-1.2, -1.4));
        // interpolare: h/d = 0,625 → D 0,75, E −0,4
        let (d, _) = wall_cpe_10_1(WallZone::D, 0.625);
        let (e, _) = wall_cpe_10_1(WallZone::E, 0.625);
        assert!((d - 0.75).abs() < 1e-12 && (e + 0.4).abs() < 1e-12);
        // h/d = 3 → E −0,6
        assert!((wall_cpe_10_1(WallZone::E, 3.0).0 + 0.6).abs() < 1e-12);
        // aria: A = 1 m² → cpe,1; A = √10 → la jumătate
        assert_eq!(wall_cpe(WallZone::A, 1.0, 1.0), -1.4);
        assert!((wall_cpe(WallZone::A, 1.0, 10f64.sqrt()) + 1.3).abs() < 1e-12);
    }

    #[test]
    fn zones_net_and_facade() {
        let site = WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 6.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: Some(Building {
                length: 12.0,
                width: 8.0,
            }),
        };
        let qp = site.profile().qp;
        let z = wall_wind_zones(&site, 10.0);
        assert_eq!(z.len(), 5);
        // D: +0,8 la h/d = 0,75 → 0,7 + 0,1·(0,75−0,25)/0,75; cpi −0,3
        let cd = 0.7 + 0.1 * (0.5 / 0.75);
        assert!((z[3].w - qp * (cd + 0.3)).abs() < 1e-9, "{:?}", z[3]);
        // A: −1,2 − 0,2
        assert!((z[0].w - qp * (-1.4)).abs() < 1e-9);
        // fațada: (D − E) la h/d = 0,75 (mai defavorabil decât 0,5)
        let ce = -0.3 - 0.2 * (0.5 / 0.75);
        assert!((facade_pressure(&site) - qp * (cd - ce)).abs() < 1e-9);
        assert_eq!(wall_zone_widths(12.0, 8.0), (2.4, 5.6));
        assert_eq!(wall_zone_widths(12.0, 20.0), (2.4, 9.6));
    }
}
