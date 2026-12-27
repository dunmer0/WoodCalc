//! Planșe din piesele proiectului ([`wc_takeoff::ExportModel`]).
//!
//! 1. [`solid`]: piesele ca poliedre convexe, tăiate la capete și de planul de secțiune;
//! 2. [`view`]: proiecția ortogonală, cu liniile ascunse eliminate exact, cotele și mărcile;
//! 3. [`sheet`]: alegerea scării, așezarea vederilor pe formate, tabelul de piese;
//! 4. [`title`]: chenarul și cartușul;
//! 5. [`piece`]: desenul de execuție al fiecărei piese, cu găuri și crestături;
//! 6. [`dxf`]: aceleași planșe în DXF, cu geometria la mărimea reală în mm.

pub mod dxf;
pub mod piece;
pub mod sheet;
pub mod solid;
pub mod title;
pub mod view;

use serde::{Deserialize, Serialize};
use wc_common::geom::P2;

/// Straturile desenului (numele din DXF)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Lemn,
    Metal,
    Cote,
    Marci,
    Texte,
    Cartus,
    /// Axe: linie-punct, subțire
    Axe,
    /// Muchii acoperite (placa din fantă, piesa din spate): linie întreruptă
    Ascuns,
    /// Hașura lemnului secționat
    Hasura,
    /// Bulinele de poziție din detalii și liniile lor
    Pozitii,
}

impl Layer {
    pub const ALL: [Layer; 10] = [
        Self::Lemn,
        Self::Metal,
        Self::Cote,
        Self::Marci,
        Self::Texte,
        Self::Cartus,
        Self::Axe,
        Self::Ascuns,
        Self::Hasura,
        Self::Pozitii,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Lemn => "WC_LEMN",
            Self::Metal => "WC_METAL",
            Self::Cote => "WC_COTE",
            Self::Marci => "WC_MARCI",
            Self::Texte => "WC_TEXTE",
            Self::Cartus => "WC_CARTUS",
            Self::Axe => "WC_AXE",
            Self::Ascuns => "WC_ASCUNS",
            Self::Hasura => "WC_HASURA",
            Self::Pozitii => "WC_POZITII",
        }
    }

    /// Culoarea AutoCAD și tipul de linie din DXF
    pub fn dxf_style(self) -> (u8, &'static str) {
        match self {
            Self::Lemn | Self::Texte => (7, "CONTINUOUS"),
            Self::Metal => (5, "CONTINUOUS"),
            Self::Cote | Self::Hasura => (8, "CONTINUOUS"),
            Self::Marci | Self::Pozitii => (1, "CONTINUOUS"),
            Self::Cartus => (9, "CONTINUOUS"),
            Self::Axe => (8, "DASHDOT"),
            Self::Ascuns => (8, "DASHED"),
        }
    }
}

/// Primitive de desen, în mm pe hârtie, y în sus.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Entity {
    Line {
        a: P2,
        b: P2,
        l: Layer,
    },
    Circle {
        c: P2,
        r: f64,
        l: Layer,
    },
    /// `anchor`: 0 = de la stânga, 0,5 = centrat, 1 = până la dreapta; `angle` în grade
    Text {
        p: P2,
        h: f64,
        s: String,
        anchor: f64,
        #[serde(default)]
        angle: f64,
        l: Layer,
    },
    /// Locul siglei: interfața pune imaginea din Setări, DXF-ul blocul ei
    Logo {
        p: P2,
        w: f64,
        h: f64,
        l: Layer,
    },
}

impl Entity {
    /// Scalare față de origine, apoi mutare
    pub fn placed(&self, k: f64, d: P2) -> Self {
        let m = |p: P2| [p[0] * k + d[0], p[1] * k + d[1]];
        let mut e = self.clone();
        match &mut e {
            Self::Line { a, b, .. } => {
                *a = m(*a);
                *b = m(*b);
            }
            Self::Circle { c, r, .. } => {
                *c = m(*c);
                *r *= k;
            }
            Self::Text { p, h, .. } => {
                *p = m(*p);
                *h *= k;
            }
            Self::Logo { p, w, h, .. } => {
                *p = m(*p);
                *w *= k;
                *h *= k;
            }
        }
        e
    }
}

/// Lățimea aproximativă a unui text cu înălțimea `h`
pub fn text_width(s: &str, h: f64) -> f64 {
    s.chars().count() as f64 * h * 0.62
}
