//! Materiale: lemn masiv de rășinoase (SR EN 338:2016, clase C) și
//! lemn lamelat încleiat (SR EN 14080:2013, clase GL..h / GL..c).
//!
//! Mărimile sunt tipizate (`uom`); în JSON apar în N/mm² și kg/m³.

use serde::{Deserialize, Serialize};
use wc_common::units::{kg_m3, n_mm2, serde_kg_m3, serde_n_mm2, MassDensity, Pressure};

/// Tipul de material, determină γM, kh, βc, kdef etc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialKind {
    /// Lemn masiv (EN 338)
    Solid,
    /// Lemn lamelat încleiat (EN 14080)
    Glulam,
}

/// Valori caracteristice ale unei clase de rezistență.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MaterialProps {
    #[serde(with = "serde_n_mm2")]
    pub f_m_k: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_t0_k: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_t90_k: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_c0_k: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_c90_k: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub f_v_k: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub e0_mean: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub e0_05: Pressure,
    #[serde(with = "serde_n_mm2")]
    pub g_mean: Pressure,
    /// Modulul de forfecare 5% (pentru deversare)
    #[serde(with = "serde_n_mm2")]
    pub g_05: Pressure,
    #[serde(with = "serde_kg_m3")]
    pub rho_k: MassDensity,
    #[serde(with = "serde_kg_m3")]
    pub rho_mean: MassDensity,
}

macro_rules! classes {
    ($( $id:ident => $name:literal, $kind:ident,
        [$fm:expr, $ft0:expr, $ft90:expr, $fc0:expr, $fc90:expr, $fv:expr,
         $e0:expr, $e05:expr, $g:expr, $g05:expr, $rk:expr, $rm:expr] ;)*) => {
        /// Clasa de rezistență a lemnului.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum StrengthClass { $($id,)* }

        impl StrengthClass {
            pub const ALL: &'static [StrengthClass] = &[$(StrengthClass::$id,)*];

            pub fn name(self) -> &'static str {
                match self { $(StrengthClass::$id => $name,)* }
            }

            pub fn kind(self) -> MaterialKind {
                match self { $(StrengthClass::$id => MaterialKind::$kind,)* }
            }

            pub fn props(self) -> MaterialProps {
                match self {
                    $(StrengthClass::$id => MaterialProps {
                        f_m_k: n_mm2($fm as f64), f_t0_k: n_mm2($ft0 as f64),
                        f_t90_k: n_mm2($ft90 as f64), f_c0_k: n_mm2($fc0 as f64),
                        f_c90_k: n_mm2($fc90 as f64), f_v_k: n_mm2($fv as f64),
                        e0_mean: n_mm2($e0 as f64), e0_05: n_mm2($e05 as f64),
                        g_mean: n_mm2($g as f64), g_05: n_mm2($g05 as f64),
                        rho_k: kg_m3($rk as f64), rho_mean: kg_m3($rm as f64),
                    },)*
                }
            }
        }
    };
}

// EN 338:2016 Tabel 1 (rășinoase). G05 nu e dat în EN 338; se ia G05 = Gmean·E0,05/E0,mean.
// EN 14080:2013 Tabel 5 (omogen) și Tabel 4 (combinat), G_g,05 = 540 N/mm².
classes! {
    C14 => "C14", Solid, [14, 7.2, 0.4, 16, 2.0, 3.0, 7000, 4700, 440, 440.0 * 4700.0 / 7000.0, 290, 350];
    C16 => "C16", Solid, [16, 8.5, 0.4, 17, 2.2, 3.2, 8000, 5400, 500, 500.0 * 5400.0 / 8000.0, 310, 370];
    C18 => "C18", Solid, [18, 10.0, 0.4, 18, 2.2, 3.4, 9000, 6000, 560, 560.0 * 6000.0 / 9000.0, 320, 380];
    C20 => "C20", Solid, [20, 11.5, 0.4, 19, 2.3, 3.6, 9500, 6400, 590, 590.0 * 6400.0 / 9500.0, 330, 400];
    C22 => "C22", Solid, [22, 13.0, 0.4, 20, 2.4, 3.8, 10000, 6700, 630, 630.0 * 6700.0 / 10000.0, 340, 410];
    C24 => "C24", Solid, [24, 14.5, 0.4, 21, 2.5, 4.0, 11000, 7400, 690, 690.0 * 7400.0 / 11000.0, 350, 420];
    C27 => "C27", Solid, [27, 16.5, 0.4, 22, 2.5, 4.0, 11500, 7700, 720, 720.0 * 7700.0 / 11500.0, 360, 430];
    C30 => "C30", Solid, [30, 19.0, 0.4, 24, 2.7, 4.0, 12000, 8000, 750, 750.0 * 8000.0 / 12000.0, 380, 460];
    C35 => "C35", Solid, [35, 22.5, 0.4, 25, 2.7, 4.0, 13000, 8700, 810, 810.0 * 8700.0 / 13000.0, 390, 470];
    C40 => "C40", Solid, [40, 26.0, 0.4, 27, 2.8, 4.0, 14000, 9400, 880, 880.0 * 9400.0 / 14000.0, 400, 480];
    GL20h => "GL20h", Glulam, [20, 16.0, 0.5, 20, 2.5, 3.5, 8400, 7000, 650, 540, 340, 370];
    GL22h => "GL22h", Glulam, [22, 17.6, 0.5, 22, 2.5, 3.5, 10500, 8800, 650, 540, 370, 410];
    GL24h => "GL24h", Glulam, [24, 19.2, 0.5, 24, 2.5, 3.5, 11500, 9600, 650, 540, 385, 420];
    GL26h => "GL26h", Glulam, [26, 20.8, 0.5, 26, 2.5, 3.5, 12100, 10100, 650, 540, 405, 445];
    GL28h => "GL28h", Glulam, [28, 22.3, 0.5, 28, 2.5, 3.5, 12600, 10500, 650, 540, 425, 460];
    GL30h => "GL30h", Glulam, [30, 24.0, 0.5, 30, 2.5, 3.5, 13600, 11300, 650, 540, 430, 480];
    GL32h => "GL32h", Glulam, [32, 25.6, 0.5, 32, 2.5, 3.5, 14200, 11800, 650, 540, 440, 490];
    GL24c => "GL24c", Glulam, [24, 17.0, 0.5, 21.5, 2.5, 3.5, 11000, 9100, 650, 540, 365, 400];
    GL28c => "GL28c", Glulam, [28, 19.5, 0.5, 24, 2.5, 3.5, 12500, 10400, 650, 540, 390, 420];
    GL32c => "GL32c", Glulam, [32, 19.5, 0.5, 24.5, 2.5, 3.5, 13500, 11200, 650, 540, 400, 440];
}

impl std::fmt::Display for StrengthClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c24_values() {
        let p = StrengthClass::C24.props();
        assert_eq!(p.f_m_k, n_mm2(24.0));
        assert_eq!(p.e0_05, n_mm2(7400.0));
        assert_eq!(StrengthClass::C24.kind(), MaterialKind::Solid);
        assert_eq!(StrengthClass::GL24h.kind(), MaterialKind::Glulam);
    }

    #[test]
    fn serde_roundtrip() {
        let s = serde_json::to_string(&StrengthClass::GL28h).unwrap();
        assert_eq!(s, "\"GL28h\"");
    }
}
