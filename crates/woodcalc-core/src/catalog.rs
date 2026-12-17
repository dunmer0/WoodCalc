//! Liste pentru interfață (materiale, categorii de săgeți).

use serde::Serialize;
use wc_ec5::sls::DeflectionCategory;
use wc_materials::{MaterialKind, MaterialProps, StrengthClass};

#[derive(Debug, Clone, Serialize)]
pub struct MaterialEntry {
    pub id: StrengthClass,
    pub name: &'static str,
    pub kind: MaterialKind,
    pub props: MaterialProps,
}

pub fn materials() -> Vec<MaterialEntry> {
    StrengthClass::ALL
        .iter()
        .map(|&c| MaterialEntry {
            id: c,
            name: c.name(),
            kind: c.kind(),
            props: c.props(),
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct DeflectionCategoryEntry {
    pub id: DeflectionCategory,
    pub label: &'static str,
    pub limit_definitive: f64,
    pub limit_provisional: f64,
}

pub fn deflection_categories() -> Vec<DeflectionCategoryEntry> {
    DeflectionCategory::ALL
        .iter()
        .map(|&c| {
            let (d, p) = c.limits();
            DeflectionCategoryEntry {
                id: c,
                label: c.label(),
                limit_definitive: d,
                limit_provisional: p,
            }
        })
        .collect()
}
