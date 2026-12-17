//! Tipuri comune folosite de toate crate-urile WoodCalc.

pub mod units;

use serde::{Deserialize, Serialize};

/// Clasa de exploatare (EC5 2.3.1.3, NB: SC1 φ ≤ 65%, SC2 65..80%, SC3 > 80%).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceClass {
    SC1,
    SC2,
    SC3,
}

/// Clasa de durată a încărcării (EC5 Tabel 2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadDuration {
    /// > 10 ani (greutate proprie)
    Permanent,
    /// 6 luni – 10 ani (depozitare)
    LongTerm,
    /// 1 săptămână – 6 luni (încărcări utile planșee)
    MediumTerm,
    /// < 1 săptămână (zăpadă, întreținere acoperiș)
    ShortTerm,
    /// vânt, accidentale
    Instantaneous,
}

impl LoadDuration {
    pub fn label(self) -> &'static str {
        match self {
            LoadDuration::Permanent => "permanentă",
            LoadDuration::LongTerm => "lungă durată",
            LoadDuration::MediumTerm => "durată medie",
            LoadDuration::ShortTerm => "scurtă durată",
            LoadDuration::Instantaneous => "instantanee",
        }
    }
}

/// O valoare intermediară afișată în raport.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Value {
    pub symbol: String,
    pub value: f64,
    pub unit: String,
}

pub fn v(symbol: &str, value: f64, unit: &str) -> Value {
    Value {
        symbol: symbol.into(),
        value,
        unit: unit.into(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
    /// Referința din normă, ex. "EC5 6.1.6 (6.11)"
    pub reference: String,
    pub title: String,
    /// Rata de utilizare; ≤ 1.0 = verificat
    pub utilization: f64,
    pub values: Vec<Value>,
}

impl CheckResult {
    pub fn ok(&self) -> bool {
        self.utilization <= 1.0 + 1e-9
    }
}
