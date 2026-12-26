//! Materiale: lemn masiv de rășinoase (SR EN 338:2016, clase C), lemn lamelat încleiat
//! (SR EN 14080:2013, clase GL..h / GL..c) și lemn stratificat din furnire, LVL (SR EN 14374,
//! clasele de rezistență europene LVL .. P / LVL .. C, din rășinoase).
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
    /// Lemn stratificat din furnire, LVL (EN 14374), așezat pe cant: furnirele sunt paralele cu
    /// înălțimea h a secțiunii
    Lvl,
}

/// Valorile unei clase LVL care nu au pereche la lemnul masiv: încovoierea și forfecarea pe lat
/// (în jurul axei slabe a secțiunii așezate pe cant) și exponentul efectului de scară.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LvlProps {
    /// Exponentul s al efectului de scară (EC5 3.4)
    pub s: f64,
    /// f_m,0,flat,k [N/mm²]
    pub f_m_flat_k: f64,
    /// f_v,0,flat,k [N/mm²]
    pub f_v_flat_k: f64,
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

// Clasele LVL: valorile de pe cant (edge) intră în `MaterialProps`; f_c,0,k este cel pentru
// clasa de exploatare 2 (în clasa 1 tabelul dă cu 20% mai mult, rezervă care nu se folosește).
// Sursa: clasele de rezistență europene pentru LVL (Studiengemeinschaft Holzleimbau, „Merkblatt
// Furnierschichtholz, neue europäische Festigkeitsklassen”, 2020; aceleași ca în „LVL Handbook
// Europe”). LVL 48 P corespunde produselor de tip Kerto-S, LVL 36 C celor de tip Kerto-Q.
impl StrengthClass {
    /// Valorile proprii LVL; `None` la lemn masiv și lamelat.
    pub fn lvl(self) -> Option<LvlProps> {
        let (f_m_flat_k, f_v_flat_k) = match self {
            StrengthClass::Lvl32P => (32.0, 2.0),
            StrengthClass::Lvl35P => (35.0, 2.3),
            StrengthClass::Lvl48P => (48.0, 2.3),
            StrengthClass::Lvl50P => (50.0, 3.2),
            StrengthClass::Lvl32C => (32.0, 1.3),
            StrengthClass::Lvl36C => (36.0, 1.3),
            _ => return None,
        };
        Some(LvlProps {
            s: 0.15,
            f_m_flat_k,
            f_v_flat_k,
        })
    }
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
    Lvl32P => "LVL 32 P", Lvl, [27, 22.0, 0.5, 21, 4.0, 3.2, 9600, 8000, 500, 300, 410, 440];
    Lvl35P => "LVL 35 P", Lvl, [30, 22.0, 0.5, 25, 6.0, 3.2, 12000, 10000, 500, 350, 480, 510];
    Lvl48P => "LVL 48 P", Lvl, [44, 35.0, 0.8, 29, 6.0, 4.2, 13800, 11600, 600, 400, 480, 510];
    Lvl50P => "LVL 50 P", Lvl, [46, 36.0, 0.9, 35, 8.5, 4.8, 15200, 12600, 650, 450, 550, 580];
    Lvl32C => "LVL 32 C", Lvl, [28, 18.0, 5.0, 15, 9.0, 4.5, 10000, 8300, 600, 400, 480, 510];
    Lvl36C => "LVL 36 C", Lvl, [32, 22.0, 5.0, 21, 9.0, 4.5, 10500, 8800, 600, 400, 480, 510];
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
    fn lvl_values() {
        let p = StrengthClass::Lvl48P.props();
        assert_eq!(StrengthClass::Lvl48P.kind(), MaterialKind::Lvl);
        assert_eq!(p.f_m_k, n_mm2(44.0));
        assert_eq!(p.e0_mean, n_mm2(13800.0));
        assert_eq!(p.rho_k, kg_m3(480.0));
        let l = StrengthClass::Lvl48P.lvl().unwrap();
        assert_eq!((l.s, l.f_m_flat_k, l.f_v_flat_k), (0.15, 48.0, 2.3));
        assert!(StrengthClass::C24.lvl().is_none());
        assert_eq!(StrengthClass::Lvl36C.name(), "LVL 36 C");
    }

    #[test]
    fn serde_roundtrip() {
        let s = serde_json::to_string(&StrengthClass::GL28h).unwrap();
        assert_eq!(s, "\"GL28h\"");
    }
}
