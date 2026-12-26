//! Datele buiandrugului Vierendeel (tălpi, montanți, diagonale, prinderi) și rezultatele lui.

use crate::joints::RoofJointResult;
use crate::wall::WallMemberResult;
use serde::{Deserialize, Serialize};
use wc_common::units::in_mm;
use wc_common::CheckResult;
use wc_connections::Fastener;
use wc_ec5::MemberDesign;

/// Nodurile dintre montanți și tălpi.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VierendeelJoint {
    Rigid,
    Pinned,
    /// Arc de rotație la fiecare capăt de montant [kNm/rad]
    Spring {
        k_r: f64,
    },
    /// Arc de rotație calculat din șuruburile axiale ale nodului:
    /// k_r = 2·n·K_ser,ax·(z/2)², cu K_ser,ax = 25·d·ℓef [N/mm] (valoare uzuală din ETA)
    Screwed,
}

/// Prinderea montant–talpă cu șuruburi axiale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VierendeelScrews {
    pub fastener: Fastener,
    /// Șuruburi pe fiecare din cele două rânduri (de o parte și de alta a axei montantului)
    pub per_row: usize,
    /// Distanța dintre rânduri, în planul peretelui [mm]
    pub lever: f64,
}

/// Sensul diagonalelor din câmpuri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagonalPattern {
    /// Coboară spre mijloc (întinse sub încărcări gravitaționale)
    #[default]
    Pratt,
    /// Urcă spre mijloc (comprimate)
    Howe,
}

/// Diagonalele din câmpurile buiandrugului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelDiagonals {
    pub member: MemberDesign,
    #[serde(default)]
    pub pattern: DiagonalPattern,
    /// Șuruburi la fiecare capăt al diagonalei, în montant
    pub fastener: Fastener,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelSpec {
    /// Distanța dintre axele tălpilor [m]
    pub depth: f64,
    /// Câmpuri între montanți (montanți = câmpuri + 1, inclusiv cei de la reazeme)
    pub panels: usize,
    /// Un strat al tălpii (b = lățimea pe grosimea peretelui, h = înălțimea în elevație)
    pub chord: MemberDesign,
    /// Straturi neîncleiate pe fiecare talpă
    #[serde(default = "wc_common::defaults::one_usize")]
    pub chord_layers: usize,
    /// Montantul (grupul de pe o față): b în planul peretelui, h pe grosimea lui
    pub post: MemberDesign,
    pub joint: VierendeelJoint,
    #[serde(default)]
    pub screws: Option<VierendeelScrews>,
    /// Diagonale în câmpuri (`None` = Vierendeel pur, doar cadru)
    #[serde(default)]
    pub diagonals: Option<VierendeelDiagonals>,
    /// Talpa de jos, dacă diferă de cea de sus (`None` = aceeași secțiune)
    #[serde(default)]
    pub bottom_chord: Option<MemberDesign>,
    /// Tălpile continuă peste modulele vecine și reazemă și pe montanții lor de la capăt
    /// (`None` = buiandrug simplu rezemat între montanții golului)
    #[serde(default)]
    pub over_modules: Option<OverModules>,
    /// Rânduri de module suprapuse peste primul, de jos în sus (gol = un singur rând). Între
    /// două rânduri talpa e comună (talpa de sus a rândului de jos + talpa de jos a celui de
    /// deasupra, prinse între ele); montanții fiecărui rând pot fi pe alte verticale.
    #[serde(default)]
    pub upper_rows: Vec<VierendeelRow>,
    /// Straturi pe talpa de jos (`None` = ca talpa de sus, `chord_layers`)
    #[serde(default)]
    pub bottom_chord_layers: Option<usize>,
    /// Straturi pe fiecare talpă dintre rânduri (`None` = straturile tălpii de sus + ale celei
    /// de jos: talpa de sus a modulului de dedesubt și talpa de jos a celui de deasupra)
    #[serde(default)]
    pub mid_chord_layers: Option<usize>,
}

/// Un rând de module suprapus peste primul.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VierendeelRow {
    /// Distanța dintre axele tălpilor rândului [m]
    pub depth: f64,
    /// Câmpuri între montanții rândului (`None` = ca primul rând)
    #[serde(default)]
    pub panels: Option<usize>,
}

impl VierendeelRow {
    pub fn new(depth: f64) -> Self {
        Self {
            depth,
            panels: None,
        }
    }
}

impl VierendeelSpec {
    /// Distanțele dintre axele tălpilor, pe rânduri, de jos în sus [m].
    pub fn row_depths(&self) -> Vec<f64> {
        std::iter::once(self.depth)
            .chain(self.upper_rows.iter().map(|r| r.depth))
            .collect()
    }
    /// Câmpurile dintre montanți, pe rânduri, de jos în sus.
    pub fn row_panels(&self) -> Vec<usize> {
        let n = self.panels.max(1);
        std::iter::once(n)
            .chain(self.upper_rows.iter().map(|r| r.panels.unwrap_or(n).max(1)))
            .collect()
    }
    /// Distanța dintre axele tălpii de jos și a celei de sus [m].
    pub fn total_depth(&self) -> f64 {
        self.row_depths().iter().sum()
    }
    pub fn top_layers(&self) -> usize {
        self.chord_layers.max(1)
    }
    pub fn bottom_layers(&self) -> usize {
        self.bottom_chord_layers.unwrap_or(self.chord_layers).max(1)
    }
    pub fn mid_layers(&self) -> usize {
        self.mid_chord_layers
            .unwrap_or(self.top_layers() + self.bottom_layers())
            .max(1)
    }
    /// Grosimea tălpii străbătute de șuruburile capului de montant [mm]: toate straturile la
    /// talpa de sus / de jos; la o talpă dintre rânduri, doar jumătatea dinspre montant (talpa
    /// propriului modul).
    pub(super) fn screw_head_thickness(&self, chord: ChordLevel) -> f64 {
        let h = |md: &MemberDesign| in_mm(md.section.h);
        match chord {
            ChordLevel::Top => h(&self.chord) * self.top_layers() as f64,
            ChordLevel::Bottom => {
                h(self.bottom_chord.as_ref().unwrap_or(&self.chord)) * self.bottom_layers() as f64
            }
            ChordLevel::Mid => h(&self.chord) * self.mid_layers().div_ceil(2) as f64,
        }
    }
}

/// Talpa în care intră capătul unui montant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChordLevel {
    Bottom,
    Mid,
    Top,
}

/// Prelungirea tălpilor peste modulele de lângă gol: lungimea peste modulul din stânga /
/// dreapta [m], între axa montantului de lângă gol și axa montantului de la capătul modulului.
/// Buiandrugul devine o grindă continuă pe patru reazeme (montanții modulelor), cu montanți și
/// la capete; încărcarea de pe talpa de sus e pe toată lungimea.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverModules {
    pub left: f64,
    pub right: f64,
}

/// Eforturile maxime într-un nod montant–talpă.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelJointResult {
    pub combination: String,
    /// Momentul [kNm], forța axială din montant (+ întindere) [kN], forța tăietoare [kN]
    pub m: f64,
    pub n: f64,
    pub v: f64,
    pub checks: Vec<CheckResult>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VierendeelResult {
    pub span: f64,
    /// Rigiditatea la rotație a nodurilor folosită [kNm/rad] (None = rigide / articulate)
    pub k_r: Option<f64>,
    /// Distanța dintre axele tălpii de jos și a celei de sus [m]
    pub depth: f64,
    /// Rânduri de module suprapuse
    #[serde(default = "wc_common::defaults::one_usize")]
    pub rows: usize,
    pub panels: usize,
    /// Săgeata la mijloc pe acțiuni [mm] (caracteristic, instantaneu)
    pub deflection: Vec<f64>,
    pub top_chord: WallMemberResult,
    pub bottom_chord: WallMemberResult,
    /// Tălpile dintre rânduri (cea mai solicitată), la rânduri suprapuse
    #[serde(default)]
    pub mid_chords: Option<WallMemberResult>,
    pub posts: WallMemberResult,
    pub joint: VierendeelJointResult,
    /// Diagonalele (cea mai solicitată) și prinderea lor
    #[serde(default)]
    pub diagonals: Option<WallMemberResult>,
    #[serde(default)]
    pub diagonal_joint: Option<RoofJointResult>,
    pub max_utilization: f64,
}
