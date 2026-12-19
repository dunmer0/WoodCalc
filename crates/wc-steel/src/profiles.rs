//! Profile laminate dublu T (IPE, HEA, HEB): dimensiunile nominale din cataloage, caracteristicile
//! secțiunii calculate cu formulele uzuale ale producătorilor (cu racordările r).

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Dimensiunile nominale [mm].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IDims {
    pub h: f64,
    pub b: f64,
    pub tw: f64,
    pub tf: f64,
    pub r: f64,
}

/// Caracteristicile secțiunii [mm, mm², mm⁴, mm³, mm⁶].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ISection {
    pub name: String,
    pub dims: IDims,
    pub a: f64,
    pub iy: f64,
    pub iz: f64,
    pub wel_y: f64,
    pub wpl_y: f64,
    pub it: f64,
    pub iw: f64,
    /// Aria de forfecare Av,z (fără η) [mm²]
    pub av_z: f64,
    /// Masa [kg/m]
    pub mass: f64,
}

const PROFILES: &[(&str, f64, f64, f64, f64, f64)] = &[
    ("IPE 80", 80.0, 46.0, 3.8, 5.2, 5.0),
    ("IPE 100", 100.0, 55.0, 4.1, 5.7, 7.0),
    ("IPE 120", 120.0, 64.0, 4.4, 6.3, 7.0),
    ("IPE 140", 140.0, 73.0, 4.7, 6.9, 7.0),
    ("IPE 160", 160.0, 82.0, 5.0, 7.4, 9.0),
    ("IPE 180", 180.0, 91.0, 5.3, 8.0, 9.0),
    ("IPE 200", 200.0, 100.0, 5.6, 8.5, 12.0),
    ("IPE 220", 220.0, 110.0, 5.9, 9.2, 12.0),
    ("IPE 240", 240.0, 120.0, 6.2, 9.8, 15.0),
    ("IPE 270", 270.0, 135.0, 6.6, 10.2, 15.0),
    ("IPE 300", 300.0, 150.0, 7.1, 10.7, 15.0),
    ("IPE 330", 330.0, 160.0, 7.5, 11.5, 18.0),
    ("IPE 360", 360.0, 170.0, 8.0, 12.7, 18.0),
    ("IPE 400", 400.0, 180.0, 8.6, 13.5, 21.0),
    ("IPE 450", 450.0, 190.0, 9.4, 14.6, 21.0),
    ("IPE 500", 500.0, 200.0, 10.2, 16.0, 21.0),
    ("IPE 550", 550.0, 210.0, 11.1, 17.2, 24.0),
    ("IPE 600", 600.0, 220.0, 12.0, 19.0, 24.0),
    ("HEA 100", 96.0, 100.0, 5.0, 8.0, 12.0),
    ("HEA 120", 114.0, 120.0, 5.0, 8.0, 12.0),
    ("HEA 140", 133.0, 140.0, 5.5, 8.5, 12.0),
    ("HEA 160", 152.0, 160.0, 6.0, 9.0, 15.0),
    ("HEA 180", 171.0, 180.0, 6.0, 9.5, 15.0),
    ("HEA 200", 190.0, 200.0, 6.5, 10.0, 18.0),
    ("HEA 220", 210.0, 220.0, 7.0, 11.0, 18.0),
    ("HEA 240", 230.0, 240.0, 7.5, 12.0, 21.0),
    ("HEA 260", 250.0, 260.0, 7.5, 12.5, 24.0),
    ("HEA 280", 270.0, 280.0, 8.0, 13.0, 24.0),
    ("HEA 300", 290.0, 300.0, 8.5, 14.0, 27.0),
    ("HEA 320", 310.0, 300.0, 9.0, 15.5, 27.0),
    ("HEA 340", 330.0, 300.0, 9.5, 16.5, 27.0),
    ("HEA 360", 350.0, 300.0, 10.0, 17.5, 27.0),
    ("HEA 400", 390.0, 300.0, 11.0, 19.0, 27.0),
    ("HEA 450", 440.0, 300.0, 11.5, 21.0, 27.0),
    ("HEA 500", 490.0, 300.0, 12.0, 23.0, 27.0),
    ("HEB 100", 100.0, 100.0, 6.0, 10.0, 12.0),
    ("HEB 120", 120.0, 120.0, 6.5, 11.0, 12.0),
    ("HEB 140", 140.0, 140.0, 7.0, 12.0, 12.0),
    ("HEB 160", 160.0, 160.0, 8.0, 13.0, 15.0),
    ("HEB 180", 180.0, 180.0, 8.5, 14.0, 15.0),
    ("HEB 200", 200.0, 200.0, 9.0, 15.0, 18.0),
    ("HEB 220", 220.0, 220.0, 9.5, 16.0, 18.0),
    ("HEB 240", 240.0, 240.0, 10.0, 17.0, 21.0),
    ("HEB 260", 260.0, 260.0, 10.0, 17.5, 24.0),
    ("HEB 280", 280.0, 280.0, 10.5, 18.0, 24.0),
    ("HEB 300", 300.0, 300.0, 11.0, 19.0, 27.0),
    ("HEB 320", 320.0, 300.0, 11.5, 20.5, 27.0),
    ("HEB 340", 340.0, 300.0, 12.0, 21.5, 27.0),
    ("HEB 360", 360.0, 300.0, 12.5, 22.5, 27.0),
    ("HEB 400", 400.0, 300.0, 13.5, 24.0, 27.0),
    ("HEB 450", 450.0, 300.0, 14.0, 26.0, 27.0),
    ("HEB 500", 500.0, 300.0, 14.5, 28.0, 27.0),
];

/// Caracteristicile unui profil dublu T laminat din dimensiuni.
pub fn i_section(name: &str, d: IDims) -> ISection {
    let IDims { h, b, tw, tf, r } = d;
    let hi = h - 2.0 * tf;
    let a = 2.0 * b * tf + hi * tw + (4.0 - PI) * r * r;
    let iy = (b * h.powi(3) - (b - tw) * hi.powi(3)) / 12.0
        + 0.03 * r.powi(4)
        + 0.2146 * r * r * (hi - 0.4468 * r).powi(2);
    let iz = (2.0 * tf * b.powi(3) + hi * tw.powi(3)) / 12.0
        + 0.03 * r.powi(4)
        + 0.2146 * r * r * (tw + 0.4468 * r).powi(2);
    let wpl_y = tw * h * h / 4.0
        + (b - tw) * (h - tf) * tf
        + (4.0 - PI) / 2.0 * r * r * (h - 2.0 * tf)
        + (3.0 * PI - 10.0) / 3.0 * r.powi(3);
    let alpha = -0.042 + 0.2204 * tw / tf + 0.1355 * r / tf
        - 0.0865 * r * tw / (tf * tf)
        - 0.0725 * tw * tw / (tf * tf);
    let d1 = ((tf + r).powi(2) + (r + 0.25 * tw) * tw) / (2.0 * r + tf);
    let it = 2.0 / 3.0 * b * tf.powi(3) + hi * tw.powi(3) / 3.0 + 2.0 * alpha * d1.powi(4)
        - 0.420 * tf.powi(4);
    let iw = tf * b.powi(3) * (h - tf).powi(2) / 24.0;
    let av_z = a - 2.0 * b * tf + (tw + 2.0 * r) * tf;
    ISection {
        name: name.into(),
        dims: d,
        a,
        iy,
        iz,
        wel_y: 2.0 * iy / h,
        wpl_y,
        it,
        iw,
        av_z,
        mass: a * 1e-6 * 7850.0,
    }
}

/// Toate profilele din catalog.
pub fn catalog() -> Vec<ISection> {
    PROFILES
        .iter()
        .map(|&(n, h, b, tw, tf, r)| i_section(n, IDims { h, b, tw, tf, r }))
        .collect()
}

/// Profilul după nume („IPE 200”, „HEA200”, „heb 160”).
pub fn profile(name: &str) -> Option<ISection> {
    let norm = |s: &str| s.to_uppercase().replace([' ', '-'], "");
    let n = norm(name);
    catalog().into_iter().find(|p| norm(&p.name) == n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() / b < tol, "{a} vs {b}");
    }

    #[test]
    fn ipe200_matches_catalogue() {
        let p = profile("IPE 200").unwrap();
        close(p.a, 2848.0, 0.005);
        close(p.iy, 1943e4, 0.005);
        close(p.iz, 142.4e4, 0.005);
        close(p.wpl_y, 220.6e3, 0.005);
        close(p.it, 6.98e4, 0.03);
        close(p.iw, 12.99e9, 0.01);
        close(p.av_z, 1400.0, 0.01);
        close(p.mass, 22.4, 0.01);
    }

    #[test]
    fn heb300_matches_catalogue() {
        let p = profile("heb300").unwrap();
        close(p.a, 14910.0, 0.005);
        close(p.iy, 25170e4, 0.005);
        close(p.wpl_y, 1869e3, 0.005);
        close(p.it, 185.0e4, 0.03);
        close(p.iw, 1688e9, 0.01);
    }
}
