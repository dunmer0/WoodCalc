//! Plăci OSB/3 folosite ca talpă a unei grinzi compuse (placa lucrează în planul ei).
//!
//! - valori caracteristice: SR EN 12369-1:2001 Tabel 3 (OSB/3, pe direcția principală), pe
//!   intervale de grosime;
//! - kmod: SR EN 1995-1-1/A1 Tabel 3.1 (OSB/3 doar în clasele de exploatare 1 și 2);
//! - kdef: SR EN 1995-1-1 Tabel 3.2 (OSB/3: 1,5 în clasa 1, 2,25 în clasa 2);
//! - γM = 1,2 (SR EN 1995-1-1 Tabel 2.3, valoare recomandată, păstrată în NB).
//!
//! Unități: N/mm², kg/m³.

use serde::{Deserialize, Serialize};
use wc_common::{LoadDuration, ServiceClass};

/// Valori caracteristice OSB/3 la solicitări în planul plăcii [N/mm²].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OsbProps {
    /// Grosimea [mm]
    pub t: f64,
    /// Întindere în planul plăcii f_t,0,k
    pub f_t_k: f64,
    /// Compresiune în planul plăcii f_c,0,k
    pub f_c_k: f64,
    /// Încovoiere (perpendicular pe placă) f_m,0,k
    pub f_m_k: f64,
    /// Forfecare pe grosime (panou) f_v,k
    pub f_v_k: f64,
    /// Modulul de elasticitate în planul plăcii E_t/c,0,mean
    pub e_mean: f64,
    /// Densitatea caracteristică ρk
    pub rho_k: f64,
}

/// OSB/3 cu grosimea `t` [mm]: intervalele 6–10, >10–<18, 18–25 mm (EN 12369-1 Tabel 3, ca în fișa
/// tehnică EGGER OSB 3). Grosimile peste 25 mm se iau ca intervalul 18–25 mm.
pub fn osb3(t: f64) -> OsbProps {
    let (f_m_k, f_t_k, f_c_k) = if t <= 10.0 {
        (18.0, 9.9, 15.9)
    } else if t < 18.0 {
        (16.4, 9.4, 15.4)
    } else {
        (14.8, 9.0, 14.8)
    };
    OsbProps {
        t,
        f_t_k,
        f_c_k,
        f_m_k,
        f_v_k: 6.8,
        e_mean: 3800.0,
        rho_k: 550.0,
    }
}

/// γM pentru OSB (EC5 Tabel 2.3).
pub const GAMMA_M_OSB: f64 = 1.2;

/// G mediu al OSB/3 în planul plăcii [N/mm²] (SR EN 12369-1).
pub const OSB3_G_MEAN: f64 = 1080.0;
/// G mediu al placajului de rășinoase [N/mm²]: valoare mică orientativă, nu din normă.
pub const PLYWOOD_G_MEAN: f64 = 350.0;
/// fv,k pe grosime al placajului de rășinoase [N/mm²]: valoare mică orientativă, nu din normă.
pub const PLYWOOD_F_V_K: f64 = 3.5;

/// kmod OSB/3, Tabel 3.1 (A1). În clasa de exploatare 3 OSB/3 nu e permis: `None`.
pub fn k_mod_osb3(sc: ServiceClass, d: LoadDuration) -> Option<f64> {
    use LoadDuration::*;
    match sc {
        ServiceClass::SC1 => Some(match d {
            Permanent => 0.40,
            LongTerm => 0.50,
            MediumTerm => 0.70,
            ShortTerm => 0.90,
            Instantaneous => 1.10,
        }),
        ServiceClass::SC2 => Some(match d {
            Permanent => 0.30,
            LongTerm => 0.40,
            MediumTerm => 0.55,
            ShortTerm => 0.70,
            Instantaneous => 0.90,
        }),
        ServiceClass::SC3 => None,
    }
}

/// kdef OSB/3, Tabel 3.2. În clasa 3: `None`.
pub fn k_def_osb3(sc: ServiceClass) -> Option<f64> {
    match sc {
        ServiceClass::SC1 => Some(1.5),
        ServiceClass::SC2 => Some(2.25),
        ServiceClass::SC3 => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thickness_ranges() {
        assert_eq!(osb3(8.0).f_c_k, 15.9);
        assert_eq!(osb3(15.0).f_c_k, 15.4);
        assert_eq!(osb3(22.0).f_t_k, 9.0);
        assert_eq!(osb3(18.0).f_c_k, 14.8);
        assert_eq!(k_def_osb3(ServiceClass::SC2), Some(2.25));
        assert_eq!(k_mod_osb3(ServiceClass::SC3, LoadDuration::ShortTerm), None);
    }
}
