//! Tipurile de ferme, barele și rolurile lor, geometria rezultată.

use serde::{Deserialize, Serialize};

/// Zăbrelele fermelor de acoperiș (triunghiulare).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoofWeb {
    /// Pop central (2 panouri pe talpa inferioară)
    KingPost,
    /// Fink / W: talpa inferioară în 3 panouri, câte un nod la mijlocul fiecărei tălpi superioare
    Fink,
    /// Montanți întinși, diagonale comprimate (spre coamă diagonalele coboară spre centru)
    Howe,
    /// Montanți comprimați, diagonale întinse
    Pratt,
    /// Fermă de mansardă: cameră între doi montanți, grindă de tavan (clește) sus,
    /// talpa inferioară încovoiată (planșeul mansardei)
    Attic,
    /// Fermă foarfecă: tălpile inferioare urcă de la reazeme, se încrucișează la mijloc și se
    /// prind de talpa superioară de pe partea opusă; pop central de la încrucișare la coamă
    Scissor,
}

/// Zăbrelele grinzilor cu zăbrele cu tălpi paralele.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParallelWeb {
    /// Montanți comprimați, diagonale întinse
    Pratt,
    /// Montanți întinși, diagonale comprimate
    Howe,
    /// Diagonale alternante (noduri pe talpa inferioară la mijlocul panourilor), montanți la capete
    Warren,
    /// Warren cu montanți în toate nodurile tălpii superioare
    WarrenVerticals,
}

pub(super) fn default_panels() -> usize {
    4
}

/// Tipul și dimensiunile fermei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrussType {
    /// Fermă de acoperiș în două ape, simetrică
    Roof {
        web: RoofWeb,
        /// Deschiderea între reazeme [m]
        span: f64,
        /// Panta apelor [°]
        slope_deg: f64,
        /// Streașina: prelungirea tălpii superioare dincolo de reazem [m, pe orizontală]
        #[serde(default)]
        overhang: f64,
        /// Numărul de panouri pe talpa inferioară (Howe / Pratt; număr par, minim 4)
        #[serde(default = "default_panels")]
        panels: usize,
        /// Mansardă: lățimea camerei între montanți [m] (implicit 0,45·L)
        #[serde(default)]
        room_width: Option<f64>,
        /// Mansardă: cota grinzii de tavan [m] (implicit 2,4 m, sub coamă)
        #[serde(default)]
        room_height: Option<f64>,
        /// Foarfecă: panta tălpilor inferioare [°] (implicit jumătate din înălțimea coamei)
        #[serde(default)]
        bottom_slope_deg: Option<f64>,
    },
    /// Grindă cu zăbrele cu tălpi paralele, rezemată la capetele tălpii inferioare
    Parallel {
        web: ParallelWeb,
        span: f64,
        /// Înălțimea între axele tălpilor [m]
        height: f64,
        /// Numărul de panouri pe talpa superioară (Pratt / Howe: număr par; minim 2)
        #[serde(default = "default_panels")]
        panels: usize,
    },
    /// Fermă desenată de utilizator: noduri și bare oarecare
    Custom(CustomTruss),
}

/// O bară a fermei desenate de utilizator.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CustomBar {
    pub i: usize,
    pub j: usize,
    pub role: Role,
    /// Prinderea la capătul i / j: `None` = automat (zăbrelele articulate, tălpile continue
    /// peste nodurile unde continuă în linie dreaptă), `Some(true)` = articulat, `Some(false)` = rigid
    #[serde(default)]
    pub hinge_i: Option<bool>,
    #[serde(default)]
    pub hinge_j: Option<bool>,
}

/// Tipul unui reazem al fermei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportType {
    /// Articulație: blochează deplasarea pe verticală și pe orizontală
    Pinned,
    /// Reazem simplu: blochează doar deplasarea pe verticală
    Roller,
}

/// Un reazem: nodul și tipul lui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrussSupport {
    pub node: usize,
    pub kind: SupportType,
}

impl TrussSupport {
    pub fn pinned(node: usize) -> Self {
        Self {
            node,
            kind: SupportType::Pinned,
        }
    }
    pub fn roller(node: usize) -> Self {
        Self {
            node,
            kind: SupportType::Roller,
        }
    }
}

/// Reazemele în JSON: lista nouă sau perechea veche [articulație, reazem simplu].
pub(super) fn de_supports<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<TrussSupport>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Pair([usize; 2]),
        List(Vec<TrussSupport>),
    }
    Ok(match Either::deserialize(d)? {
        Either::Pair([a, b]) => vec![TrussSupport::pinned(a), TrussSupport::roller(b)],
        Either::List(l) => l,
    })
}

/// Fermă din noduri și bare oarecare, cu oricâte reazeme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomTruss {
    /// Nodurile [x, z] în m
    pub nodes: Vec<[f64; 2]>,
    pub bars: Vec<CustomBar>,
    /// Reazemele (cel puțin două, cel puțin o articulație)
    #[serde(deserialize_with = "de_supports")]
    pub supports: Vec<TrussSupport>,
}

/// Rolul unei bare în fermă (fiecare rol are propria secțiune).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    TopChord,
    BottomChord,
    Diagonal,
    Vertical,
    /// Clește / grindă de tavan (ferma de mansardă)
    Collar,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::TopChord => "talpă superioară",
            Role::BottomChord => "talpă inferioară",
            Role::Diagonal => "diagonală",
            Role::Vertical => "montant",
            Role::Collar => "clește",
        }
    }
    pub(super) fn prefix(self) -> &'static str {
        match self {
            Role::TopChord => "TS",
            Role::BottomChord => "TI",
            Role::Diagonal => "D",
            Role::Vertical => "M",
            Role::Collar => "C",
        }
    }
}

/// O bară: de la nodul `i` la nodul `j`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub i: usize,
    pub j: usize,
    pub role: Role,
    pub name: String,
    /// Prinderea aleasă de utilizator la capete (`None` = automat)
    #[serde(default)]
    pub hinge_i: Option<bool>,
    #[serde(default)]
    pub hinge_j: Option<bool>,
}

/// Geometria fermei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussLayout {
    /// Nodurile [x, z] în m
    pub nodes: Vec<[f64; 2]>,
    pub bars: Vec<Bar>,
    /// Barele tălpii superioare din stânga, de la streașină spre coamă (orientate tot așa);
    /// la tălpile paralele: toată talpa superioară, de la stânga la dreapta
    pub top_left: Vec<usize>,
    /// Barele tălpii superioare din dreapta, de la streașină spre coamă (doar fermele de acoperiș)
    pub top_right: Vec<usize>,
    /// Barele tălpii inferioare, de la stânga la dreapta
    pub bottom: Vec<usize>,
    /// Reazemele, de la stânga la dreapta (la tipurile parametrice: articulație la stânga,
    /// reazem simplu la dreapta)
    pub supports: Vec<TrussSupport>,
    pub span: f64,
    /// Înălțimea maximă a fermei (la coamă sau între tălpi) [m]
    pub height: f64,
    /// Panta tălpii superioare [°] (0 la tălpi paralele)
    pub slope_deg: f64,
    /// Streașina [m, pe orizontală]
    pub overhang: f64,
}

impl TrussLayout {
    pub fn bar_length(&self, b: usize) -> f64 {
        let (a, c) = (self.nodes[self.bars[b].i], self.nodes[self.bars[b].j]);
        ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt()
    }

    /// Lungimile pe orizontală ale barelor dintr-o talpă (în ordinea dată).
    pub fn projections(&self, chord: &[usize]) -> Vec<f64> {
        chord
            .iter()
            .map(|&b| (self.nodes[self.bars[b].j][0] - self.nodes[self.bars[b].i][0]).abs())
            .collect()
    }

    /// Acoperiș în pantă (zăpada pe două ape și vântul pe zone): o talpă superioară înclinată.
    pub fn is_roof(&self) -> bool {
        self.bars
            .iter()
            .filter(|b| b.role == Role::TopChord)
            .any(|b| {
                let (a, c) = (self.nodes[b.i], self.nodes[b.j]);
                (c[1] - a[1]).abs() > 0.05 * (c[0] - a[0]).abs()
            })
    }

    /// Panta barei [°], față de orizontală (0…90).
    pub fn bar_slope_deg(&self, b: usize) -> f64 {
        let (a, c) = (self.nodes[self.bars[b].i], self.nodes[self.bars[b].j]);
        (c[1] - a[1]).abs().atan2((c[0] - a[0]).abs()).to_degrees()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum TrussError {
    Span,
    Slope,
    Height,
    Overhang,
    Panels(String),
    Custom(String),
}

impl std::fmt::Display for TrussError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrussError::Span => write!(f, "Deschiderea fermei trebuie să fie pozitivă"),
            TrussError::Slope => write!(f, "Panta fermei trebuie să fie între 5° și 75°"),
            TrussError::Height => write!(f, "Înălțimea fermei trebuie să fie pozitivă"),
            TrussError::Overhang => {
                write!(
                    f,
                    "Streașina trebuie să fie pozitivă și mai mică decât jumătate din deschidere"
                )
            }
            TrussError::Panels(s) | TrussError::Custom(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for TrussError {}
