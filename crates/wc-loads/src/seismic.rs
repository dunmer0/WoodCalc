//! Acțiunea seismică simplificată după P100-1/2013 (metoda forțelor laterale echivalente).
//!
//! Coeficientul seismic (fracțiune din greutate), pe palierul spectrului (T1 ≤ TC, acoperitor):
//! c = γI,e · (ag / g) · β0 · λ / q, deci forța orizontală Fb = c · (G + Σ ψ2,i·Qk,i).
//! - γI,e: P100-1 Tabel 4.2 (I 1,4 · II 1,2 · III 1,0 · IV 0,8)
//! - β0 = 2,5 (P100-1 3.1); Sd(T) = ag·β(T)/q (3.1.1)
//! - λ = 0,85 pentru clădiri cu mai mult de două niveluri și T1 ≤ TC, altfel 1,0 (4.5.3.2.2)
//! - q: factorul de comportare (P100-1 cap. 9 lemn / NP 005); DCL ≈ 1,5

use serde::{Deserialize, Serialize};

use crate::snow::ImportanceClass;

/// Clasa de ductilitate (NP 005-2022 3.3, P100-1 cap. 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuctilityClass {
    #[default]
    Dcl,
    Dcm,
    Dch,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeismicSite {
    /// Accelerația de vârf a terenului ag, în fracțiuni din g (ex. 0,30)
    pub a_g: f64,
    pub importance: ImportanceClass,
    /// Factorul de comportare q
    pub q: f64,
    #[serde(default)]
    pub ductility: DuctilityClass,
    /// Factorul de amplificare dinamică maximă β0
    #[serde(default = "beta0")]
    pub beta0: f64,
    /// Factorul de corecție λ (masa modală efectivă)
    #[serde(default = "one")]
    pub lambda: f64,
    /// Coeficientul seismic dat direct (suprascrie calculul)
    #[serde(default)]
    pub coefficient: Option<f64>,
}

fn beta0() -> f64 {
    2.5
}
fn one() -> f64 {
    1.0
}

impl ImportanceClass {
    /// γI,e, P100-1/2013 Tabel 4.2
    pub fn gamma_ie(self) -> f64 {
        match self {
            ImportanceClass::I => 1.4,
            ImportanceClass::II => 1.2,
            ImportanceClass::III => 1.0,
            ImportanceClass::IV => 0.8,
        }
    }
}

/// Factorul ψ2 pentru zăpadă în masa seismică (CR 0-2012 Tabel 7.1, ψ2 = 0,4).
pub const SNOW_PSI2_SEISMIC: f64 = 0.4;

impl SeismicSite {
    /// Coeficientul seismic c (forța orizontală / greutate)
    pub fn coefficient(&self) -> f64 {
        self.coefficient.unwrap_or_else(|| {
            self.importance.gamma_ie() * self.a_g * self.beta0 * self.lambda / self.q.max(1.0)
        })
    }

    /// Zonele disipative (îmbinările) se verifică cu βsd și ierarhizarea γRd (NP 005 4.5.1)
    pub fn dissipative(&self) -> bool {
        !matches!(self.ductility, DuctilityClass::Dcl)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coefficient_plateau() {
        let s = SeismicSite {
            a_g: 0.30,
            importance: ImportanceClass::III,
            q: 1.5,
            ductility: DuctilityClass::Dcl,
            beta0: 2.5,
            lambda: 1.0,
            coefficient: None,
        };
        assert!((s.coefficient() - 0.5).abs() < 1e-12);
        let s2 = SeismicSite {
            importance: ImportanceClass::II,
            ..s
        };
        assert!((s2.coefficient() - 0.6).abs() < 1e-12);
        let s3 = SeismicSite {
            coefficient: Some(0.2),
            ..s
        };
        assert_eq!(s3.coefficient(), 0.2);
    }
}
