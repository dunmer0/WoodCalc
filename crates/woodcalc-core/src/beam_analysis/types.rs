//! Datele de intrare și rezultatele calculului unei grinzi.

use crate::panel::{PanelGirder, PanelResult};
use serde::{Deserialize, Serialize};
use wc_actions::{Action, Combination};
use wc_common::units::{
    serde_kn, serde_knm, serde_m, serde_mm, serde_opt_m, Force, Length, LineLoad, Moment,
};
use wc_common::CheckResult;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{FireDesign, FireReport, MemberDesign, MemberReport};
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::{SnowObstacle, SnowSite};
use wc_loads::wind::{RoofWind, RoofZone, WindError, WindRoof, WindSite};
use wc_loads::{WallZone, WallZoneWind};
use wc_statics::{BeamError, BeamModel, BeamPart, LoadDirection, StaticsError};

/// Valoarea unei încărcări, așa cum o introduce utilizatorul.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LoadSpec {
    /// Încărcare pe suprafață [kN/m²] × lățimea aferentă a elementului
    Area {
        value: f64,
        direction: LoadDirection,
    },
    /// Încărcare liniară [kN/m]
    Line {
        value: f64,
        direction: LoadDirection,
    },
    /// Încărcare liniară [kN/m] doar între abscisele x1 și x2 [m, pe proiecție, de la capătul din stânga];
    /// cu `value_end`, variază liniar de la `value` (la x1) la `value_end` (la x2): trapez / triunghi
    LineRange {
        value: f64,
        #[serde(default)]
        value_end: Option<f64>,
        x1: f64,
        x2: f64,
        direction: LoadDirection,
    },
    /// Forță concentrată [kN] la abscisa x [m, pe proiecție, de la capătul din stânga]
    Point {
        value: f64,
        x: f64,
        direction: LoadDirection,
    },
    /// Zăpadă după CR 1-1-3/2012 din datele de amplasament ale proiectului:
    /// s = γIs·μ1·Ce·Ct·sk, pe proiecție, × lățimea aferentă. `alpha_deg` = panta apei
    /// (implicit panta elementului); `factor` reduce coeficientul de formă (0,5 la cazurile aglomerate)
    Snow {
        #[serde(default)]
        alpha_deg: Option<f64>,
        #[serde(default = "wc_common::defaults::one")]
        factor: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ElementLoad {
    /// Indexul acțiunii (caz de încărcare) în lista de acțiuni
    pub action: usize,
    pub load: LoadSpec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlsOptions {
    pub category: DeflectionCategory,
    #[serde(default)]
    pub provisional: bool,
    #[serde(with = "serde_mm", default = "wc_common::defaults::zero_length")]
    pub precamber: Length,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamElement {
    pub name: String,
    pub member: MemberDesign,
    pub beam: BeamModel,
    /// Lățimea aferentă (interax) pentru încărcările pe suprafață [m]
    #[serde(with = "serde_opt_m", default)]
    pub tributary_width: Option<Length>,
    /// Adaugă greutatea proprie a barei la prima acțiune permanentă
    #[serde(default)]
    pub self_weight: bool,
    /// Adaugă zăpada din datele proiectului (CR 1-1-3, α = panta elementului) la prima acțiune
    /// de tip zăpadă. Se ignoră dacă elementul are deja o încărcare `Snow` dată manual.
    #[serde(default)]
    pub auto_snow: bool,
    /// Vântul din datele proiectului (CR 1-1-4), pe zona aleasă. Se ignoră dacă elementul are
    /// deja încărcări date manual pe o acțiune de tip vânt.
    #[serde(default)]
    pub auto_wind: Option<ElementWind>,
    /// Vântul din datele proiectului pe un element de perete (CR 1-1-4 Tabel 4.1); are prioritate
    /// față de `auto_wind`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_wind: Option<ElementWallWind>,
    /// Zăpada aglomerată (dolie la acoperișuri cu mai multe deschideri, construcție mai înaltă,
    /// parapet), ca ipoteză de zăpadă în plus; are nevoie de datele de zăpadă ale proiectului
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snow_drift: Option<ElementSnowDrift>,
    /// Forța seismică orizontală din datele proiectului (P100-1 simplificat): c · (G + 0,4·S),
    /// pe două acțiuni AE+ / AE−. Se ignoră dacă elementul are deja încărcări seismice date manual.
    #[serde(default)]
    pub auto_seismic: bool,
    #[serde(default)]
    pub loads: Vec<ElementLoad>,
    pub sls: SlsOptions,
    /// Panou cu cadru dublu lucrând ca grindă Vierendeel pe grosime (PAECO): `member` e talpa
    /// de sus (toate piesele de la îmbinare)
    #[serde(default)]
    pub panel: Option<PanelGirder>,
    /// Placă OSB prinsă cu tije deasupra, lucrând compus (EC5 Anexa B); nu se combină cu `panel`
    #[serde(default)]
    pub deck: Option<crate::floor::deck::DeckComposite>,
    /// Verificarea la foc (SR EN 1995-1-2, secțiunea redusă); nu se face la panourile Vierendeel
    /// și la grinzile compuse cu placă
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<FireDesign>,
}

/// Verificarea la foc a elementului: combinația de incendiu și stația determinante.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FireAnalysis {
    pub design: FireDesign,
    /// Combinația de incendiu determinantă
    pub combination: Combination,
    #[serde(with = "serde_m")]
    pub governing_x: Length,
    #[serde(with = "serde_kn")]
    pub governing_n: Force,
    #[serde(with = "serde_knm")]
    pub governing_m: Moment,
    #[serde(with = "serde_kn")]
    pub governing_v: Force,
    pub report: FireReport,
    /// Utilizarea maximă pe fiecare combinație de incendiu (numele, valoarea)
    pub combos: Vec<(String, f64)>,
    pub max_utilization: f64,
}

/// Unde se află elementul pe acoperiș, pentru coeficienții de presiune.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ElementWind {
    pub roof: WindRoof,
    pub zone: RoofZone,
    /// Aria încărcată [m²]; implicit lungimea barei × lățimea aferentă
    #[serde(default)]
    pub area: Option<f64>,
    /// Vântul bate în lungul coamei (θ = 90°, Tabel 4.3b / 4.4b: zonele F, G, H, I, doar suctiune)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub theta90: bool,
}

/// Vântul pe un element de perete (montant, riglă de fațadă, stâlp de fronton), CR 1-1-4
/// Tabel 4.1: presiunea zonei D și suctiunea zonei alese, perpendicular pe bară, ca W+ / W−.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ElementWallWind {
    /// Zona cu suctiune în care stă elementul (A, B, C sau E); la D se ia suctiunea din E
    pub zone: WallZone,
    /// Aria încărcată [m²]; implicit lungimea barei × lățimea aferentă
    #[serde(default)]
    pub area: Option<f64>,
}

/// Cum s-a obținut vântul pe elementul de perete (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallWindDetail {
    pub area: f64,
    pub pressure: WallZoneWind,
    pub suction: WallZoneWind,
    /// Încărcarea pe element [kN/m, perpendicular pe bară]
    pub q_pressure: f64,
    pub q_suction: f64,
    pub action_pressure: usize,
    pub action_suction: usize,
}

/// Zăpada aglomerată pe element, ca ipoteză separată de zăpadă (se exclude cu cea neaglomerată).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ElementSnowDrift {
    pub cause: DriftCause,
    /// Dolia sau obstacolul e la capătul din dreapta al elementului (implicit: la cel din stânga,
    /// x = 0; la căpriori, streașina)
    #[serde(default)]
    pub at_end: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DriftCause {
    /// Dolia dintre două ape, la acoperișurile cu mai multe deschideri (CR 1-1-3 5.3): μ2 la
    /// dolie, pentru media pantelor, scăzând liniar până la μ1 la celălalt capăt (coama).
    /// `other_slope_deg` = panta apei vecine (implicit panta elementului)
    Valley {
        #[serde(default)]
        other_slope_deg: Option<f64>,
    },
    /// Construcție mai înaltă sau parapet lângă element (CR 1-1-3 5.5, 6.1): `h` = diferența de
    /// nivel [m], `b2` = lățimea acoperișului de jos, perpendicular pe obstacol (implicit
    /// lungimea elementului) [m]
    Obstacle {
        h: f64,
        #[serde(default)]
        b2: Option<f64>,
        obstacle: SnowObstacle,
    },
}

/// Zăpada aglomerată pusă pe element (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnowDriftDetail {
    /// Acțiunea pe care stă (indice în `actions` din rezultat)
    pub action: usize,
    /// μ la dolie / obstacol și la celălalt capăt al elementului
    pub mu_near: f64,
    pub mu_far: f64,
    /// Lungimea aglomerării [m, pe proiecție]
    pub length: f64,
    /// μs și μw, la aglomerarea de lângă un obstacol
    pub mu_s: Option<f64>,
    pub mu_w: Option<f64>,
    /// Încărcarea pe element la cele două capete ale aglomerării [kN/m, pe proiecție]
    pub q_near: f64,
    pub q_far: f64,
}

/// Cum s-a obținut vântul pe element (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindDetail {
    pub roof: WindRoof,
    pub zone: RoofZone,
    pub alpha_deg: f64,
    pub area: f64,
    pub wind: RoofWind,
    /// Încărcarea pe element [kN/m, perpendicular pe bară]: presiune (≥ 0) și suctiune (≤ 0)
    pub q_pressure: f64,
    pub q_suction: f64,
    /// Indexurile acțiunilor (în `actions` din rezultat) pentru presiune și suctiune
    pub action_pressure: usize,
    pub action_suction: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamAnalysisInput {
    pub element: BeamElement,
    pub actions: Vec<Action>,
    /// Datele de amplasament pentru zăpadă (necesare pentru încărcările `Snow`)
    #[serde(default)]
    pub snow: Option<SnowSite>,
    /// Datele de amplasament pentru vânt (necesare pentru `auto_wind`)
    #[serde(default)]
    pub wind: Option<WindSite>,
    /// Datele pentru acțiunea seismică (necesare pentru `auto_seismic`)
    #[serde(default)]
    pub seismic: Option<SeismicSite>,
}

/// Cum s-a obținut forța seismică pe element (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeismicDetail {
    /// Coeficientul seismic c
    pub coefficient: f64,
    /// Greutatea seismică G + ψ2·S [kN/m pe lungimea barei]
    pub weight: f64,
    /// Forța orizontală q = c · greutate [kN/m pe lungimea barei]
    pub q: f64,
    pub action_plus: usize,
    pub action_minus: usize,
}

/// Cum s-a obținut o încărcare din zăpadă (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnowDetail {
    /// Indexul încărcării în lista elementului (pentru zăpada automată: după încărcările date)
    pub load: usize,
    /// Zăpadă adăugată automat din datele proiectului
    pub auto: bool,
    pub alpha_deg: f64,
    pub gamma_is: f64,
    pub c_e: f64,
    pub c_t: f64,
    pub s_k: f64,
    /// μ1 · factor
    pub mu: f64,
    /// s pe acoperiș [kN/m², proiecție]
    pub s: f64,
    /// Încărcarea pe element [kN/m, proiecție]
    pub q: f64,
}

/// O stație de pe diagramă, cu abscisa pe proiecție orizontală de la capătul din stânga.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DiagramPoint {
    #[serde(with = "serde_m")]
    pub x: Length,
    #[serde(with = "serde_kn")]
    pub n: Force,
    #[serde(with = "serde_kn")]
    pub v: Force,
    #[serde(with = "serde_knm")]
    pub m: Moment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SupportReaction {
    #[serde(with = "serde_m")]
    pub x: Length,
    /// Reacțiunea verticală (pozitiv în sus)
    #[serde(with = "serde_kn")]
    pub fz: Force,
    #[serde(with = "serde_kn")]
    pub fx: Force,
    #[serde(with = "serde_knm")]
    pub my: Moment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComboAnalysis {
    pub combination: Combination,
    /// Diagramele, pe porțiuni (în ordinea `parts`)
    pub diagrams: Vec<Vec<DiagramPoint>>,
    pub reactions: Vec<SupportReaction>,
    /// Verificările în stația cea mai solicitată
    pub report: MemberReport,
    /// Abscisa stației cea mai solicitate [m, proiecție]
    #[serde(with = "serde_m")]
    pub governing_x: Length,
    #[serde(with = "serde_kn")]
    pub governing_n: Force,
    #[serde(with = "serde_knm")]
    pub governing_m: Moment,
    #[serde(with = "serde_kn")]
    pub governing_v: Force,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeflectionPoint {
    #[serde(with = "serde_m")]
    pub x: Length,
    /// Săgeata finală netă (pozitiv în jos), pentru acțiunea predominantă cea mai defavorabilă
    #[serde(with = "serde_mm")]
    pub w_fin: Length,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartSls {
    pub part: usize,
    pub checks: Vec<CheckResult>,
    #[serde(with = "serde_m")]
    pub governing_x: Length,
    pub curve: Vec<DeflectionPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamAnalysis {
    pub parts: Vec<BeamPart>,
    /// Abscisele reazemelor [m, proiecție]
    pub support_x: Vec<f64>,
    /// Acțiunile care încarcă elementul (inclusiv greutatea proprie adăugată automat);
    /// combinațiile se referă la această listă
    pub actions: Vec<Action>,
    /// Greutatea proprie a barei [kN/m pe lungime]
    #[serde(with = "wc_common::units::serde_kn_per_m")]
    pub self_weight: LineLoad,
    pub combos: Vec<ComboAnalysis>,
    pub governing: Option<usize>,
    /// Reacțiunile caracteristice pentru fiecare acțiune din `actions` (pentru transmiterea
    /// încărcărilor la elementele de rezemare)
    pub action_reactions: Vec<Vec<SupportReaction>>,
    pub sls: Vec<PartSls>,
    pub snow: Vec<SnowDetail>,
    pub wind: Option<WindDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_wind: Option<WallWindDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snow_drift: Option<SnowDriftDetail>,
    #[serde(default)]
    pub seismic: Option<SeismicDetail>,
    /// Verificările panoului Vierendeel (tălpi, traverse, noduri)
    #[serde(default)]
    pub panel: Option<PanelResult>,
    /// Modelul secțiunii T dulap + OSB (EC5 Anexa B), dacă elementul are placă compusă
    #[serde(default)]
    pub deck: Option<crate::floor::deck::DeckModel>,
    /// Verificarea la foc, dacă a fost cerută
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<FireAnalysis>,
    pub max_utilization: f64,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum AnalysisError {
    Beam(BeamError),
    Statics(StaticsError),
    BadAction {
        load: usize,
    },
    MissingTributaryWidth,
    MissingSnowSite,
    MissingWindSite,
    /// Căpriorii perechii nu au aceleași acțiuni sau geometrie
    PairMismatch,
    Wind(WindError),
    /// Datele panoului Vierendeel nu sunt valide
    Panel(String),
    /// Altă eroare de date (mesajul e gata de afișat)
    Invalid(String),
    /// Datele plăcii compuse nu sunt valide
    Deck(String),
    /// Un perete care stă pe element nu se poate calcula
    Source(String),
}

impl std::fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AnalysisError::Beam(e) => write!(f, "{e}"),
            AnalysisError::Panel(e) => write!(f, "panou: {e}"),
            AnalysisError::Invalid(e) => write!(f, "{e}"),
            AnalysisError::Deck(e) => write!(f, "placă compusă: {e}"),
            AnalysisError::Source(e) => write!(f, "{e}"),
            AnalysisError::Statics(e) => write!(f, "{e}"),
            AnalysisError::BadAction { load } => {
                write!(f, "încărcarea {} nu are o acțiune validă", load + 1)
            }
            AnalysisError::MissingTributaryWidth => {
                write!(
                    f,
                    "pentru încărcări pe suprafață trebuie dată lățimea aferentă (interax)"
                )
            }
            AnalysisError::MissingSnowSite => write!(
                f,
                "pentru zăpada după CR 1-1-3 trebuie completate datele de amplasament (sk, clasă, expunere)"
            ),
            AnalysisError::PairMismatch => write!(
                f,
                "perechea de căpriori: geometria sau acțiunile celor două ape nu se potrivesc"
            ),
            AnalysisError::MissingWindSite => write!(
                f,
                "pentru vântul după CR 1-1-4 trebuie completate datele de amplasament (qb, teren, ze)"
            ),
            AnalysisError::Wind(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AnalysisError {}

impl From<BeamError> for AnalysisError {
    fn from(e: BeamError) -> Self {
        AnalysisError::Beam(e)
    }
}

impl From<StaticsError> for AnalysisError {
    fn from(e: StaticsError) -> Self {
        AnalysisError::Statics(e)
    }
}
