//! Datele de intrare și rezultatele calculului unei structuri 3D.

use crate::structure3d::elements::Element;
use crate::structure3d::panels::{PanelBracing, PanelResult};
use crate::structure3d::spaced::{PieceJoining, PieceSpacing};
use crate::structure3d::sway::SwayPost;
use crate::structure3d::walls::{StructWall, WallReaction};
use serde::{Deserialize, Serialize};
use wc_actions::{Action, Combination};
use wc_common::geom::V3;
use wc_common::CheckResult;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{DesignForces, MemberDesign, MemberReport};
use wc_frame3d::{CaseResult, Dir, EndSprings, Node, Station, Support};
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::SnowSite;
use wc_loads::wind::WindSite;

use super::*;

/// O grupă de secțiuni (stâlpi, grinzi, contrafișe…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionGroup {
    pub name: String,
    /// Materialul și secțiunea unei piese (b = lățimea unei piese)
    pub member: MemberDesign,
    /// Categoria pentru limita săgeții (NB Tabel 7.3); `None` = fără verificarea săgeții
    #[serde(default)]
    pub sls: Option<DeflectionCategory>,
    /// Piese pe direcția lui b: distanțate (`spacing`), alăturate și prinse cu tije (`joined`) sau,
    /// fără niciuna din ele, lipite pe fețe (secțiunea de calcul e n·b × h). Rigiditatea la torsiune
    /// e suma pieselor
    #[serde(default = "one_piece")]
    pub pieces: usize,
    /// Piesele stau la distanță, cu fururi între ele (EC5 Anexa C.3); `None` = alăturate
    #[serde(default)]
    pub spacing: Option<PieceSpacing>,
    /// Piesele alăturate sunt prinse cu cuie, șuruburi sau buloane (EC5 Anexa C.2); `None` = lipite
    #[serde(default)]
    pub joined: Option<PieceJoining>,
    /// Verificarea la foc a barelor din grupă (SR EN 1995-1-2, secțiunea redusă); doar la
    /// secțiunile dintr-o singură piesă sau din piese lipite
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<wc_ec5::FireDesign>,
    /// Profil de oțel în locul lemnului (SR EN 1993-1-1); `member.section` e atunci dreptunghiul
    /// care cuprinde profilul (pentru desen), iar materialul lemnului nu se folosește
    #[serde(default)]
    pub steel: Option<SteelSection>,
}

/// Profilul de oțel al unei grupe de bare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SteelSection {
    /// Numele din catalog: IPE, HEA, HEB, UPN, UPE, țevi RHS / SHS / CHS
    pub profile: String,
    pub grade: wc_steel::SteelGrade,
}

fn one_piece() -> usize {
    1
}

impl SectionGroup {
    /// Profilul de oțel din catalog, dacă grupa e din oțel și profilul există
    pub fn steel_profile(&self) -> Option<(wc_steel::ISection, wc_steel::SteelGrade)> {
        let st = self.steel.as_ref()?;
        Some((wc_steel::profile(&st.profile)?, st.grade))
    }
    /// Greutatea pe metru [kN/m]
    pub fn weight_per_m(&self) -> f64 {
        match self.steel_profile() {
            Some((p, _)) => p.mass * wc_common::GRAVITY / 1000.0,
            None => self.design().weight_per_m(),
        }
    }
    /// Distanțarea pieselor, dacă sunt cel puțin două și nu stau alăturate
    pub fn spaced(&self) -> Option<&PieceSpacing> {
        self.spacing
            .as_ref()
            .filter(|s| self.steel.is_none() && self.pieces > 1 && s.gap > 0.0)
    }
    /// Tijele dintre piesele alăturate, dacă sunt cel puțin două, nedistanțate
    pub fn joined(&self) -> Option<&PieceJoining> {
        self.joined
            .as_ref()
            .filter(|_| self.steel.is_none() && self.pieces > 1 && self.spaced().is_none())
    }
    /// Lățimea totală pe direcția lui b [mm], cu distanțele dintre piese
    pub fn overall_b(&self) -> f64 {
        let n = self.pieces.max(1) as f64;
        n * wc_common::units::in_mm(self.member.section.b)
            + self.spaced().map_or(0.0, |s| (n - 1.0) * s.gap)
    }
    /// Piesa de calcul: n piese alăturate = o secțiune n·b × h (la piesele distanțate sau prinse
    /// mecanic, doar pentru arie, greutate și direcția lui h)
    pub fn design(&self) -> MemberDesign {
        let mut md = self.member.clone();
        match self.steel_profile() {
            // dreptunghiul care cuprinde profilul
            Some((p, _)) => md.section = wc_materials::RectSection::mm(p.dims.b, p.dims.h),
            None => md.section.b *= self.pieces.max(1) as f64,
        }
        md
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructBar {
    /// Eticheta barei (ex. „Stâlp 3”); goală = „Bara n”
    #[serde(default)]
    pub name: String,
    pub i: usize,
    pub j: usize,
    /// Indicele grupei de secțiuni
    pub section: usize,
    #[serde(default)]
    pub hinge_i: bool,
    #[serde(default)]
    pub hinge_j: bool,
    /// Rotirea secțiunii în jurul axei barei [°] (0: h pe verticală, la stâlpi h pe X)
    #[serde(default)]
    pub roll_deg: f64,
    /// Coeficienții lungimii de flambaj față de lungimea dintre reazemele laterale ale elementului
    /// din care face parte bara, pe y-y (în planul lui h) și z-z
    #[serde(default = "wc_common::defaults::one")]
    pub beta_y: f64,
    #[serde(default = "wc_common::defaults::one")]
    pub beta_z: f64,
    /// Legături laterale dese (șipci, astereală) la acest interax [m]; 0 = continuu. Limitează
    /// lungimea de flambaj în planul lui b; `None` = doar reazemele laterale din model
    #[serde(default)]
    pub restraint_z: Option<f64>,
    /// Bara e legată lateral continuu (fără deversare)
    #[serde(default)]
    pub ltb_braced: bool,
    /// Îmbinări semi-rigide: arcurile capetelor, în axele locale (None = rigid, 0 = eliberat);
    /// translații [kN/mm], rotiri [kNm/rad], cu valorile de serviciu Kser (la SLU se iau
    /// 2/3, EC5 2.2.2). Articulația (`hinge_*`) are prioritate pe My, Mz.
    #[serde(default)]
    pub end_i: EndSprings,
    #[serde(default)]
    pub end_j: EndSprings,
    /// Bară doar întinsă: iese din lucru în combinațiile în care ar fi comprimată
    #[serde(default)]
    pub tension_only: bool,
    /// Bară doar comprimată (șpraiț, contact fără prindere la întindere)
    #[serde(default)]
    pub compression_only: bool,
    /// Excentricitatea axei barei față de noduri (aceeași la ambele capete)
    #[serde(default)]
    pub ecc: Option<BarEcc>,
    /// Bordajul unui gol (jug, bară scurtă): golul din care face parte. Barele stau între căpriori,
    /// în planul lor, deci căpriorii tăiați se prind de ele, nu se așază pe ele
    #[serde(default)]
    pub opn: Option<String>,
}

/// Bara deplasată paralel cu axa nodurilor, în axele locale [mm] (de ex. căpriorul așezat pe pană:
/// z = (h_pană + h_căprior)/2). `calc` = intră în calcul ca brațe rigide la capete; altfel e
/// doar în desen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct BarEcc {
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub z: f64,
    #[serde(default)]
    pub calc: bool,
}

/// Încărcare pe o suprafață [kN/m²].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SurfaceLoad {
    /// Verticală în jos, pe aria suprafeței (sau pe proiecția orizontală, cu `projected`)
    Area {
        action: usize,
        value: f64,
        #[serde(default)]
        projected: bool,
    },
    /// Zăpada din datele proiectului: s = μ1(α)·γIs·Ce·Ct·sk·`factor`, pe proiecție
    Snow {
        action: usize,
        #[serde(default = "wc_common::defaults::one")]
        factor: f64,
    },
    /// Vântul din datele proiectului: w = γIw·qp(ze)·c_p, perpendicular pe suprafață
    /// (c_p > 0 apasă suprafața, < 0 o suge). Cu `wind_zones`, c_p-ul dat nu contează:
    /// suprafața intră în calculul pe zone.
    Wind { action: usize, cp: f64 },
    /// Presiune perpendiculară pe suprafață (> 0 apasă) [kN/m²]
    Normal { action: usize, value: f64 },
    /// Forță verticală concentrată (> 0 în jos) [kN], în punctul (x, y) al suprafeței
    Point {
        action: usize,
        value: f64,
        x: f64,
        y: f64,
    },
}

/// Dreptunghi pe o suprafață [m]: `x` pe orizontală, `y` în sus pe pantă, măsurate din colțul de
/// jos al suprafeței (`SurfaceInfo::origin`, `u`, `v`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    /// Partea acoperită din celula de dimensiuni `c` cu centrul în `p`
    pub(super) fn cover(&self, p: [f64; 2], c: [f64; 2]) -> f64 {
        let part = |x: f64, d: f64, a: f64, l: f64| {
            ((x + d / 2.0).min(a + l) - (x - d / 2.0).max(a)).max(0.0) / d
        };
        part(p[0], c[0], self.x, self.w) * part(p[1], c[1], self.y, self.h)
    }
}

/// Gol într-o suprafață: coș, luminator, fereastră de mansardă.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    #[serde(default)]
    pub name: String,
    #[serde(flatten)]
    pub rect: Rect,
    /// Închis cu fereastră: zăpada, vântul și presiunile rămân, lipsește doar încărcarea pe
    /// suprafață (învelitoarea)
    #[serde(default)]
    pub glazed: bool,
}

/// O încărcare a suprafeței, eventual doar pe o zonă a ei.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZonedLoad {
    #[serde(flatten)]
    pub load: SurfaceLoad,
    /// `None` = toată suprafața, fără goluri; o zonă dată nu se scade cu golurile
    #[serde(default)]
    pub zone: Option<Rect>,
}

impl From<SurfaceLoad> for ZonedLoad {
    fn from(load: SurfaceLoad) -> Self {
        Self { load, zone: None }
    }
}

impl SurfaceLoad {
    pub(super) fn action(&self) -> usize {
        match *self {
            SurfaceLoad::Area { action, .. }
            | SurfaceLoad::Snow { action, .. }
            | SurfaceLoad::Wind { action, .. }
            | SurfaceLoad::Normal { action, .. }
            | SurfaceLoad::Point { action, .. } => action,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub name: String,
    /// Conturul (noduri, în ordine); trebuie să fie plan
    pub nodes: Vec<usize>,
    /// Barele care preiau încărcarea; `None` = alese automat
    #[serde(default)]
    pub carriers: Option<Vec<usize>>,
    #[serde(default)]
    pub loads: Vec<ZonedLoad>,
    #[serde(default)]
    pub openings: Vec<Opening>,
    /// Placă OSB / placaj care contravântuiește structura în planul suprafeței
    #[serde(default)]
    pub bracing: Option<PanelBracing>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructBarLoad {
    pub action: usize,
    pub bar: usize,
    /// [kN/m] la `a`
    pub q1: f64,
    /// [kN/m] la `b` (implicit = q1)
    #[serde(default)]
    pub q2: Option<f64>,
    #[serde(default)]
    pub a: f64,
    #[serde(default)]
    pub b: Option<f64>,
    pub dir: Dir,
    #[serde(default)]
    pub projected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructPointLoad {
    pub action: usize,
    pub bar: usize,
    pub f: f64,
    pub at: f64,
    pub dir: Dir,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructNodeLoad {
    pub action: usize,
    pub node: usize,
    pub f: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Structure3dInput {
    pub name: String,
    pub nodes: Vec<Node>,
    pub bars: Vec<StructBar>,
    pub sections: Vec<SectionGroup>,
    pub supports: Vec<Support>,
    #[serde(default)]
    pub surfaces: Vec<Surface>,
    #[serde(default)]
    pub bar_loads: Vec<StructBarLoad>,
    #[serde(default)]
    pub point_loads: Vec<StructPointLoad>,
    #[serde(default)]
    pub node_loads: Vec<StructNodeLoad>,
    #[serde(default = "wc_common::defaults::yes")]
    pub self_weight: bool,
    pub actions: Vec<Action>,
    #[serde(default)]
    pub snow: Option<SnowSite>,
    #[serde(default)]
    pub wind: Option<WindSite>,
    /// Elemente finite pe bară (implicit 8)
    #[serde(default)]
    pub segments: Option<usize>,
    /// Vântul pe zonele CR 1-1-4 (margini, colțuri, coamă), pe patru direcții, pentru toate
    /// suprafețele cu încărcare de vânt; `None` = c_p-ul dat pe fiecare suprafață
    #[serde(default)]
    pub wind_zones: Option<climate::WindZones>,
    /// Zăpada aglomerată (jumătate pe o apă, dolii, lângă construcții mai înalte), pe lângă cea
    /// neaglomerată; `None` = doar μ1
    #[serde(default)]
    pub snow_drift: Option<climate::SnowDrifts>,
    /// Seismul din masa modelului (forțe laterale echivalente, P100-1)
    #[serde(default)]
    pub seismic: Option<SeismicSite>,
    /// Calcul de ordinul 2 cu imperfecțiunea de înclinare (EC5 5.4.4) la SLU
    #[serde(default)]
    pub second_order: bool,
    /// Pereții pe care reazemă barele
    #[serde(default)]
    pub walls: Vec<StructWall>,
}

/// Cum s-a împărțit o suprafață.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceInfo {
    /// Aria [m²]
    pub area: f64,
    /// Panta față de orizontală [°]
    pub slope_deg: f64,
    /// Normala (orientată în sus)
    pub normal: V3,
    pub carriers: Vec<usize>,
    /// Zăpada pe proiecție, la factorul 1 [kN/m²]
    pub snow: Option<f64>,
    /// qp(ze) [kN/m²]
    pub qp: Option<f64>,
    /// Aria golurilor [m²]
    #[serde(default)]
    pub openings: f64,
    /// Sistemul de coordonate al golurilor și zonelor: colțul de jos, orizontala, panta în sus,
    /// și dimensiunile dreptunghiului care cuprinde suprafața [m]
    #[serde(default)]
    pub origin: V3,
    #[serde(default)]
    pub u: V3,
    #[serde(default)]
    pub v: V3,
    #[serde(default)]
    pub size: [f64; 2],
    /// Partea din arie care nu a ajuns pe nicio bară (nu există purtătoare)
    pub lost: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarCheck {
    pub length: f64,
    /// Elementul continuu din care face parte (indice în `Structure3dAnalysis::elements`)
    #[serde(default)]
    pub element: usize,
    /// Lungimile de calcul [m]: flambaj y-y și z-z (cu β), deversare (`None` = legată)
    #[serde(default)]
    pub l_y: f64,
    #[serde(default)]
    pub l_z: f64,
    #[serde(default)]
    pub l_ltb: Option<f64>,
    /// Deschiderea la care s-a verificat săgeata determinantă [m]
    #[serde(default)]
    pub sls_span: f64,
    pub max_utilization: f64,
    /// Combinația SLU determinantă (indice în `combos`)
    pub combo: usize,
    /// Sensul înclinării inițiale din starea determinantă (la ordinul 2)
    pub sway: Option<String>,
    /// Eforturile în combinația determinantă, când nu ies prin suprapunere (ordinul 2, bare doar
    /// întinse); fără deplasări la ordinul 2
    pub stations: Option<Vec<Station>>,
    /// Stația determinantă [m de la nodul i]
    pub x: f64,
    pub forces: DesignForces,
    pub report: MemberReport,
    pub sls: Vec<CheckResult>,
    pub sls_utilization: f64,
    /// Stația cu săgeata determinantă
    pub sls_x: f64,
    /// Bară în consolă (un capăt liber): săgeata absolută față de capătul rezemat, limita la 2·l
    pub cantilever: bool,
    /// Verificarea la foc, dacă grupa de secțiuni o cere; intră în `max_utilization`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<BarFire>,
}

/// Verificarea la foc a unei bare, în starea de eforturi determinantă din grupările de incendiu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarFire {
    /// Combinația de incendiu determinantă (indice în `combos`)
    pub combo: usize,
    /// Stația determinantă [m de la nodul i]
    pub x: f64,
    pub forces: DesignForces,
    pub report: wc_ec5::FireReport,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReactionEnvelope {
    pub node: usize,
    /// max / min pe combinațiile SLU, pe componente (Fx, Fy, Fz, Mx, My, Mz)
    pub max: [f64; 6],
    pub min: [f64; 6],
    /// Valorile caracteristice pe acțiuni
    pub per_action: Vec<[f64; 6]>,
}

/// Stabilitatea structurii (ordinul 2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StabilityInfo {
    /// Înclinarea inițială φ
    pub phi: f64,
    /// Factorul critic minim; `None` = peste 50
    pub alpha_cr: Option<f64>,
    pub combo: Option<usize>,
    /// Combinațiile în care structura e instabilă
    pub unstable: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Structure3dAnalysis {
    /// Acțiunile proiectului, urmate de cele generate (vânt pe zone, zăpadă aglomerată, seism);
    /// `cases`, `loads` și factorii combinațiilor merg după lista aceasta
    pub actions: Vec<Action>,
    pub seismic: Option<climate::SeismicInfo>,
    /// Calculul de ordinul 2
    pub stability: Option<StabilityInfo>,
    /// Aglomerarea zăpezii pe obstacole, în ordinea din date
    pub snow_drifts: Vec<wc_loads::snow::SnowDrift>,
    /// Streșinile cu vânt pe fața de jos (vânt pe zone, construcție închisă)
    #[serde(default)]
    pub overhangs: Vec<crate::structure3d::overhang::OverhangInfo>,
    pub combos: Vec<Combination>,
    /// Rezultatele pe acțiuni (aceeași ordine ca acțiunile), pentru diagrame și deformată; cu
    /// îmbinări semi-rigide, cu rigiditățile de SLU (Ku)
    pub cases: Vec<CaseResult>,
    /// Rezultatele pe acțiuni cu rigiditățile de la SLS (Kser), când diferă de cele de la SLU:
    /// pentru rezultatele pe ipoteze și pe combinațiile SLS
    #[serde(default)]
    pub cases_sls: Option<Vec<CaseResult>>,
    /// Combinațiile SLS (caracteristice, apoi cvasipermanente), pentru afișare; factorii merg
    /// după `actions`
    #[serde(default)]
    pub sls_combos: Vec<Combination>,
    pub bars: Vec<BarCheck>,
    /// Elementele continue (bare coliniare legate rigid), verificate ca o singură piesă
    #[serde(default)]
    pub elements: Vec<Element>,
    pub max_utilization: f64,
    pub governing_bar: Option<usize>,
    pub reactions: Vec<ReactionEnvelope>,
    pub surfaces: Vec<SurfaceInfo>,
    /// Greutatea proprie a barelor [kN]
    pub self_weight: f64,
    /// Încărcările generate, pe acțiuni (pentru desen): bara, a, b, q pe componente globale [kN/m]
    pub loads: Vec<Vec<DrawnLoad>>,
    pub warnings: Vec<String>,
    /// Cu bare doar întinse: barele ieșite din lucru, pe combinații SLU (gol = calcul liniar)
    #[serde(default)]
    pub combo_slack: Vec<Vec<usize>>,
    /// … și pe acțiuni (fiecare acțiune singură)
    #[serde(default)]
    pub case_slack: Vec<Vec<usize>>,
    /// Reazemele (indici în `supports`) care se ridică, pe combinații SLU
    #[serde(default)]
    pub combo_lifted: Vec<Vec<usize>>,
    /// Stâlpii cu un capăt care se poate deplasa lateral și β-ul de care au nevoie
    #[serde(default)]
    pub sway_posts: Vec<SwayPost>,
    /// Plăcile care contravântuiesc structura
    #[serde(default)]
    pub panels: Vec<PanelResult>,
    /// Forțele date pereților, în ordinea din date
    #[serde(default)]
    pub walls: Vec<WallReaction>,
    /// Ipotezele de calcul ale modelului, pentru afișare și breviar
    #[serde(default)]
    pub assumptions: Vec<assumptions::Assumption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DrawnLoad {
    pub bar: usize,
    pub a: f64,
    pub b: f64,
    /// Încărcarea pe metru de bară, vector global [kN/m] (medie pe interval)
    pub q: V3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Structure3dError {
    /// Profilul de oțel al unei grupe nu e în catalog
    UnknownProfile {
        section: String,
        profile: String,
    },
    Empty,
    NoActions,
    BadSection {
        bar: usize,
    },
    BadAction {
        what: String,
    },
    BadSurface {
        surface: usize,
        why: String,
    },
    Frame(String),
}

impl std::fmt::Display for Structure3dError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Structure3dError::Empty => write!(f, "structura nu are bare"),
            Structure3dError::UnknownProfile { section, profile } => write!(
                f,
                "secțiunea „{section}”: profilul de oțel „{profile}” nu e în catalog"
            ),
            Structure3dError::NoActions => write!(
                f,
                "proiectul nu are nicio acțiune; adaugă cel puțin încărcarea permanentă"
            ),
            Structure3dError::BadSection { bar } => {
                write!(f, "bara {} are o grupă de secțiune inexistentă", bar + 1)
            }
            Structure3dError::BadAction { what } => {
                write!(f, "{what} folosește o acțiune care nu există în proiect")
            }
            Structure3dError::BadSurface { surface, why } => {
                write!(f, "suprafața {}: {why}", surface + 1)
            }
            Structure3dError::Frame(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for Structure3dError {}
