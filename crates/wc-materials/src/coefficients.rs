//! Coeficienți SR EN 1995-1-1:2004 + A1:2008 + NB:2008.

pub use wc_common::{LoadDuration, ServiceClass};

use crate::material::MaterialKind;

/// kmod, EC5 Tabel 3.1 (lemn masiv, lamelat, LVL).
pub fn k_mod(_kind: MaterialKind, sc: ServiceClass, d: LoadDuration) -> f64 {
    use LoadDuration::*;
    match sc {
        ServiceClass::SC1 | ServiceClass::SC2 => match d {
            Permanent => 0.60,
            LongTerm => 0.70,
            MediumTerm => 0.80,
            ShortTerm => 0.90,
            Instantaneous => 1.10,
        },
        ServiceClass::SC3 => match d {
            Permanent => 0.50,
            LongTerm => 0.55,
            MediumTerm => 0.65,
            ShortTerm => 0.70,
            Instantaneous => 0.90,
        },
    }
}

/// kdef, EC5 Tabel 3.2 (lemn masiv și lamelat).
pub fn k_def(_kind: MaterialKind, sc: ServiceClass) -> f64 {
    match sc {
        ServiceClass::SC1 => 0.6,
        ServiceClass::SC2 => 0.8,
        ServiceClass::SC3 => 2.0,
    }
}

/// γM, EC5 Tabel 2.3 (NB: se folosesc valorile recomandate).
pub fn gamma_m(kind: MaterialKind) -> f64 {
    match kind {
        MaterialKind::Solid => 1.30,
        MaterialKind::Glulam => 1.25,
    }
}

/// γM pentru îmbinări (EC5 Tabel 2.3).
pub const GAMMA_M_CONNECTIONS: f64 = 1.30;

/// kh – efectul de scară, EC5 3.2(3) și 3.3(3).
/// `dim_mm`: înălțimea la încovoiere sau dimensiunea maximă a secțiunii la întindere.
pub fn k_h(kind: MaterialKind, dim_mm: f64, rho_k: f64) -> f64 {
    match kind {
        MaterialKind::Solid => {
            if dim_mm < 150.0 && rho_k <= 700.0 {
                (150.0 / dim_mm).powf(0.2).min(1.3)
            } else {
                1.0
            }
        }
        MaterialKind::Glulam => {
            if dim_mm < 600.0 {
                (600.0 / dim_mm).powf(0.1).min(1.1)
            } else {
                1.0
            }
        }
    }
}

/// kcr pentru forfecare, EC5 6.1.7(2) modificat prin A1:2008.
pub fn k_cr(_kind: MaterialKind) -> f64 {
    0.67
}

/// km pentru secțiuni dreptunghiulare (EC5 6.1.6(2)).
pub const K_M_RECT: f64 = 0.7;

/// βc – imperfecțiunea de rectitudine, EC5 6.3.2(3).
pub fn beta_c(kind: MaterialKind) -> f64 {
    match kind {
        MaterialKind::Solid => 0.2,
        MaterialKind::Glulam => 0.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kh_solid() {
        assert_eq!(k_h(MaterialKind::Solid, 200.0, 350.0), 1.0);
        let k = k_h(MaterialKind::Solid, 100.0, 350.0);
        assert!((k - 1.5f64.powf(0.2)).abs() < 1e-12);
        assert_eq!(k_h(MaterialKind::Solid, 40.0, 350.0), 1.3);
    }

    #[test]
    fn kh_glulam() {
        assert!((k_h(MaterialKind::Glulam, 300.0, 385.0) - 2f64.powf(0.1)).abs() < 1e-12);
        assert_eq!(k_h(MaterialKind::Glulam, 100.0, 385.0), 1.1);
    }

    #[test]
    fn kmod_ordering() {
        let a = k_mod(
            MaterialKind::Solid,
            ServiceClass::SC1,
            LoadDuration::Permanent,
        );
        let b = k_mod(
            MaterialKind::Solid,
            ServiceClass::SC1,
            LoadDuration::Instantaneous,
        );
        assert!(a < b);
        assert_eq!(
            k_mod(
                MaterialKind::Solid,
                ServiceClass::SC3,
                LoadDuration::ShortTerm
            ),
            0.70
        );
    }
}
