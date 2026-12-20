//! Profile laminate: dublu T (IPE, HEA, HEB) și U (UPN, UPE). Dimensiunile nominale sunt din
//! cataloage, caracteristicile secțiunii se calculează din ele (cu racordările r). La UPN, care are
//! tălpile înclinate (8 %), se lucrează cu grosimea medie a tălpii și tălpi paralele.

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

/// Forma secțiunii.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// Dublu T laminat
    I,
    /// U laminat (simetric doar față de axa tare)
    Channel,
    /// Țeavă rectangulară sau pătrată
    Rhs,
    /// Țeavă rotundă
    Chs,
}

/// Caracteristicile secțiunii [mm, mm², mm⁴, mm³, mm⁶].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ISection {
    pub name: String,
    pub shape: Shape,
    /// La U: distanța centrului de greutate și a centrului de tăiere de la fața exterioară a inimii
    /// [mm] (0 la dublu T)
    pub centroid: f64,
    pub shear_centre: f64,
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
        shape: Shape::I,
        centroid: 0.0,
        shear_centre: 0.0,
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

/// U: h, b, tw, tf (la UPN grosimea medie), r (racordarea inimă–talpă).
const CHANNELS: &[(&str, f64, f64, f64, f64, f64)] = &[
    ("UPN 80", 80.0, 45.0, 6.0, 8.0, 8.0),
    ("UPN 100", 100.0, 50.0, 6.0, 8.5, 8.5),
    ("UPN 120", 120.0, 55.0, 7.0, 9.0, 9.0),
    ("UPN 140", 140.0, 60.0, 7.0, 10.0, 10.0),
    ("UPN 160", 160.0, 65.0, 7.5, 10.5, 10.5),
    ("UPN 180", 180.0, 70.0, 8.0, 11.0, 11.0),
    ("UPN 200", 200.0, 75.0, 8.5, 11.5, 11.5),
    ("UPN 220", 220.0, 80.0, 9.0, 12.5, 12.5),
    ("UPN 240", 240.0, 85.0, 9.5, 13.0, 13.0),
    ("UPN 260", 260.0, 90.0, 10.0, 14.0, 14.0),
    ("UPN 280", 280.0, 95.0, 10.0, 15.0, 15.0),
    ("UPN 300", 300.0, 100.0, 10.0, 16.0, 16.0),
    ("UPN 320", 320.0, 100.0, 14.0, 17.5, 17.5),
    ("UPN 350", 350.0, 100.0, 14.0, 16.0, 16.0),
    ("UPN 380", 380.0, 102.0, 13.5, 16.0, 16.0),
    ("UPN 400", 400.0, 110.0, 14.0, 18.0, 18.0),
    ("UPE 80", 80.0, 50.0, 4.0, 7.0, 10.0),
    ("UPE 100", 100.0, 55.0, 4.5, 7.5, 10.0),
    ("UPE 120", 120.0, 60.0, 5.0, 8.0, 12.0),
    ("UPE 140", 140.0, 65.0, 5.0, 9.0, 12.0),
    ("UPE 160", 160.0, 70.0, 5.5, 9.5, 12.0),
    ("UPE 180", 180.0, 75.0, 5.5, 10.5, 12.0),
    ("UPE 200", 200.0, 80.0, 6.0, 11.0, 13.0),
    ("UPE 220", 220.0, 85.0, 6.5, 12.0, 13.0),
    ("UPE 240", 240.0, 90.0, 7.0, 12.5, 15.0),
    ("UPE 270", 270.0, 95.0, 7.5, 13.5, 15.0),
    ("UPE 300", 300.0, 100.0, 9.5, 15.0, 15.0),
    ("UPE 330", 330.0, 105.0, 11.0, 16.0, 18.0),
    ("UPE 360", 360.0, 110.0, 12.0, 17.0, 18.0),
    ("UPE 400", 400.0, 115.0, 13.5, 18.0, 18.0),
];

/// Caracteristicile unui profil U cu tălpi paralele (racordările la inimă incluse).
pub fn channel_section(name: &str, d: IDims) -> ISection {
    let IDims { h, b, tw, tf, r } = d;
    let hi = h - 2.0 * tf;
    // racordare: aria (1 − π/4) r², centrul la 0,2234 r de colț
    let af = (1.0 - PI / 4.0) * r * r;
    let cf = 0.2234 * r;
    let a = 2.0 * b * tf + hi * tw + 2.0 * af;
    let yf = h / 2.0 - tf - cf;
    let iy = (b * h.powi(3) - (b - tw) * hi.powi(3)) / 12.0 + 2.0 * af * yf * yf;
    // axa slabă: poziția centrului de greutate de la fața exterioară a inimii
    let parts = [
        (hi * tw, tw / 2.0, hi * tw.powi(3) / 12.0),
        (2.0 * b * tf, b / 2.0, 2.0 * tf * b.powi(3) / 12.0),
        (2.0 * af, tw + cf, 0.0),
    ];
    let zc = parts.iter().map(|p| p.0 * p.1).sum::<f64>() / a;
    let iz: f64 = parts.iter().map(|p| p.2 + p.0 * (p.1 - zc).powi(2)).sum();
    let wpl_y = tw * h * h / 4.0 + (b - tw) * (h - tf) * tf + 2.0 * af * yf;
    // linia mediană: tălpi b' = b − tw/2, inimă h' = h − tf
    let bm = b - tw / 2.0;
    let hm = h - tf;
    let it = (2.0 * bm * tf.powi(3) + hm * tw.powi(3)) / 3.0;
    let e = 3.0 * bm * bm * tf / (6.0 * bm * tf + hm * tw);
    let iw = tf * bm.powi(3) * hm * hm / 12.0 * (3.0 * bm * tf + 2.0 * hm * tw)
        / (6.0 * bm * tf + hm * tw);
    // 6.2.6(3)(c): U laminat, forța paralelă cu inima
    let av_z = a - 2.0 * b * tf + (tw + r) * tf;
    ISection {
        name: name.into(),
        shape: Shape::Channel,
        centroid: zc,
        // centrul de tăiere e de partea cealaltă a inimii față de tălpi
        shear_centre: -(e - tw / 2.0),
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

/// UPN: tălpile sunt înclinate, așa că se iau valorile din catalog (A cm², Iy cm⁴, Wpl,y cm³,
/// Iz cm⁴, It cm⁴, Iw cm⁶), în ordinea din `CHANNELS`.
const UPN_TABLE: &[(f64, f64, f64, f64, f64, f64)] = &[
    (11.0, 106.0, 31.8, 19.4, 2.16, 168.0),
    (13.5, 206.0, 49.0, 29.3, 2.81, 414.0),
    (17.0, 364.0, 72.6, 43.2, 4.15, 900.0),
    (20.4, 605.0, 103.0, 62.7, 5.68, 1800.0),
    (24.0, 925.0, 138.0, 85.3, 7.39, 3260.0),
    (28.0, 1350.0, 179.0, 114.0, 9.55, 5570.0),
    (32.2, 1910.0, 228.0, 148.0, 11.9, 9070.0),
    (37.4, 2690.0, 292.0, 197.0, 16.0, 14600.0),
    (42.3, 3600.0, 358.0, 248.0, 19.7, 22100.0),
    (48.3, 4820.0, 442.0, 317.0, 25.5, 33300.0),
    (53.3, 6280.0, 532.0, 399.0, 31.0, 48500.0),
    (58.8, 8030.0, 632.0, 495.0, 37.4, 69100.0),
    (75.8, 10870.0, 826.0, 597.0, 66.7, 96100.0),
    (77.3, 12840.0, 918.0, 570.0, 61.2, 114000.0),
    (80.4, 15760.0, 1014.0, 615.0, 59.1, 146000.0),
    (91.5, 20350.0, 1240.0, 846.0, 81.6, 221000.0),
];

/// Profilul U: UPE din dimensiuni, UPN cu valorile de catalog peste geometria cu tălpi paralele.
fn channel(k: usize) -> ISection {
    let (n, h, b, tw, tf, r) = CHANNELS[k];
    let mut s = channel_section(n, IDims { h, b, tw, tf, r });
    if let Some(&(a, iy, wpl, iz, it, iw)) = UPN_TABLE.get(k).filter(|_| n.starts_with("UPN")) {
        s.a = a * 100.0;
        s.iy = iy * 1e4;
        s.wel_y = 2.0 * s.iy / h;
        s.wpl_y = wpl * 1e3;
        s.iz = iz * 1e4;
        s.it = it * 1e4;
        s.iw = iw * 1e6;
        s.mass = s.a * 1e-6 * 7850.0;
    }
    s
}

/// Toate profilele din catalog.
pub fn catalog() -> Vec<ISection> {
    PROFILES
        .iter()
        .map(|&(n, h, b, tw, tf, r)| i_section(n, IDims { h, b, tw, tf, r }))
        .chain((0..CHANNELS.len()).map(channel))
        .chain(crate::tubes::tubes())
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
    fn channels_close_to_catalogue() {
        // (A cm², Iy cm⁴, Wpl,y cm³, Iz cm⁴) din cataloage
        for (n, a, iy, wpl, iz) in [
            ("UPN 200", 32.2, 1910.0, 228.0, 148.0),
            ("UPN 300", 58.8, 8030.0, 632.0, 495.0),
            ("UPE 200", 29.0, 1910.0, 220.0, 187.0),
            ("UPE 300", 56.6, 7820.0, 618.0, 538.0),
        ] {
            let p = profile(n).unwrap();
            close(p.a / 100.0, a, 0.03);
            close(p.iy / 1e4, iy, 0.03);
            close(p.wpl_y / 1e3, wpl, 0.04);
            close(p.iz / 1e4, iz, 0.08);
            assert!(p.shear_centre < 0.0);
        }
    }

    #[test]
    fn upn_table_matches_geometry() {
        // tabelul de catalog nu are greșeli de tastare: e aproape de geometria cu tălpi paralele
        for (k, row) in UPN_TABLE.iter().enumerate() {
            let (n, h, b, tw, tf, r) = CHANNELS[k];
            assert!(n.starts_with("UPN"));
            let g = channel_section(n, IDims { h, b, tw, tf, r });
            close(g.a / 100.0, row.0, 0.04);
            close(g.iy / 1e4, row.1, 0.04);
            close(g.wpl_y / 1e3, row.2, 0.05);
            close(g.iz / 1e4, row.3, 0.2);
            close(g.it / 1e4, row.4, 0.2);
            close(g.iw / 1e6, row.5, 0.25);
        }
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
