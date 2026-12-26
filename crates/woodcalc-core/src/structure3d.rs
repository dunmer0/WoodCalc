//! Structuri spațiale libere din bare de lemn (garaje pe stâlpi, foișoare, copertine…).
//!
//! Flux de calcul:
//! 1. modelul: noduri, bare (cu secțiuni pe grupe, articulații la capete, rotirea secțiunii),
//!    reazeme pe grade de libertate;
//! 2. încărcări pe acțiunile proiectului: greutatea proprie a barelor (la prima acțiune permanentă),
//!    suprafețe care își împart încărcarea pe barele din planul lor (permanentă, zăpadă CR 1-1-3
//!    cu μ1 după panta suprafeței, vânt CR 1-1-4 cu c_p dat, presiune normală), încărcări pe bare
//!    și în noduri;
//! 3. calcul static spațial cu element finit de bară (`wc-frame3d`), câte o dată pe acțiune;
//! 4. combinațiile SLU CR 0 prin suprapunere și verificările EC5 (cap. 6) pe fiecare bară, în
//!    stațiile cele mai solicitate; SLS: săgeata față de coarda dintre reazemele elementului (sau a consolei).
//!
//! Împărțirea încărcării unei suprafețe: fiecare punct al suprafeței merge la cea mai apropiată
//! bară purtătoare din planul ei. Implicit purtătoarele sunt barele paralele cele mai numeroase
//! pe drepte distincte (căpriorii, dacă sunt cel puțin 3), altfel toate barele din plan (de ex. la un foișor, fața
//! triunghiulară se împarte pe cei doi căpriori de colț și pe cosoroabă, ca la metoda plicului).

pub mod climate;
pub mod elements;
pub mod faces;
pub mod library;
pub mod nodes;
pub mod overhang;
pub mod panels;
pub mod roof;
pub mod spaced;
pub mod sway;
pub mod templates;
pub mod walls;

use crate::structure3d::elements::{elements, spans, Demand, Element};
use crate::structure3d::panels::{PanelBracing, PanelResult};
use crate::structure3d::spaced::{PieceJoining, PieceSpacing};
use crate::structure3d::sway::{sway_posts, vertical, SwayPost};
use crate::structure3d::walls::{StructWall, WallReaction};
use serde::{Deserialize, Serialize};
use wc_actions::{Action, Combination};
use wc_common::geom::{add3, cross3, dot3, inside, norm3, scale3, seg_dist, sub3, unit3, V3};
use wc_common::units::{kn, knm, m};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection_general, BeamScheme, DeflectionCategory, DeflectionInput};
use wc_ec5::{check_built_up, check_member, DesignForces, MemberDesign, MemberReport, Stability};
use wc_frame3d::second_order::{Cache, SecondOrder};
use wc_frame3d::{
    BarLoad, BarPoint, CaseResult, Dir, EndSprings, LoadCase, Model, Node, NodeLoad, Station,
    Support,
};
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::{mu1, SnowSite};
use wc_loads::wind::WindSite;
use wc_materials::coefficients as coef;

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
}

fn one_piece() -> usize {
    1
}

impl SectionGroup {
    /// Distanțarea pieselor, dacă sunt cel puțin două și nu stau alăturate
    pub fn spaced(&self) -> Option<&PieceSpacing> {
        self.spacing
            .as_ref()
            .filter(|s| self.pieces > 1 && s.gap > 0.0)
    }
    /// Tijele dintre piesele alăturate, dacă sunt cel puțin două, nedistanțate
    pub fn joined(&self) -> Option<&PieceJoining> {
        self.joined
            .as_ref()
            .filter(|_| self.pieces > 1 && self.spaced().is_none())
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
        md.section.b *= self.pieces.max(1) as f64;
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
    fn cover(&self, p: [f64; 2], c: [f64; 2]) -> f64 {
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
    fn action(&self) -> usize {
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
    Empty,
    BadSection { bar: usize },
    BadAction { what: String },
    BadSurface { surface: usize, why: String },
    Frame(String),
}

impl std::fmt::Display for Structure3dError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Structure3dError::Empty => write!(f, "structura nu are bare"),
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

/// `ly`, `lz`, `lt`: distanța dintre reazemele laterale ale elementului pe fiecare direcție [m].
fn member_of(
    inp: &Structure3dInput,
    b: usize,
    ly: f64,
    lz: f64,
    lt: f64,
    held: bool,
) -> MemberDesign {
    let bar = &inp.bars[b];
    let mut md = inp.sections[bar.section].design();
    md.stability = Stability {
        l_ef_y: Some(m(bar.beta_y.max(0.01) * ly)),
        l_ef_z: Some(m(bar
            .restraint_z
            .or(held.then_some(0.0))
            .map_or(f64::INFINITY, |x| x.max(0.01))
            .min(bar.beta_z.max(0.01) * lz))),
        l_ef_ltb: if bar.ltb_braced { None } else { Some(m(lt)) },
        beta_y: None,
        beta_z: None,
        ltb_case: None,
    };
    md.bearing = None;
    md
}

fn has_springs(e: &EndSprings) -> bool {
    [e.ux, e.uy, e.uz, e.rx, e.ry, e.rz]
        .iter()
        .any(|k| k.is_some_and(|k| k > 0.0))
}

/// Modelul pentru SLU: arcurile îmbinărilor cu Ku = 2/3·Kser (EC5 2.2.2); rigid și eliberat
/// rămân la fel.
fn uls_model(m: &Model, plates: &[panels::Prepared]) -> Model {
    let ku = |e: EndSprings| {
        let f = |k: Option<f64>| k.map(|k| k * 2.0 / 3.0);
        EndSprings {
            ux: f(e.ux),
            uy: f(e.uy),
            uz: f(e.uz),
            rx: f(e.rx),
            ry: f(e.ry),
            rz: f(e.rz),
        }
    };
    let mut o = m.clone();
    o.panels = panels::shear_panels(plates, true);
    for b in o.bars.iter_mut() {
        b.end_i = ku(b.end_i);
        b.end_j = ku(b.end_j);
    }
    o
}

/// Modelul FE (fără încărcări) pentru structura dată, cu rigiditățile de serviciu (Kser).
pub fn frame_model(inp: &Structure3dInput) -> Result<Model, Structure3dError> {
    let mut bars = Vec::with_capacity(inp.bars.len());
    for (k, b) in inp.bars.iter().enumerate() {
        let g = inp
            .sections
            .get(b.section)
            .ok_or(Structure3dError::BadSection { bar: k })?;
        let s = g.design().section;
        let piece = g.member.section;
        let p = g.member.material.props();
        bars.push(wc_frame3d::Bar {
            i: b.i,
            j: b.j,
            e: wc_common::units::in_n_mm2(p.e0_mean),
            g: wc_common::units::in_n_mm2(p.g_mean),
            area: wc_common::units::in_mm2(s.area()),
            iy: wc_common::units::in_mm4(s.i_y()),
            iz: wc_common::units::in_mm4(s.i_z()),
            // piesele alăturate se răsucesc fiecare în parte
            it: wc_common::units::in_mm4(piece.i_tor()) * g.pieces.max(1) as f64,
            kappa: 5.0 / 6.0,
            shear_y: 0.0,
            hinge_i: b.hinge_i,
            hinge_j: b.hinge_j,
            roll_deg: b.roll_deg,
            end_i: b.end_i,
            end_j: b.end_j,
            tension_only: b.tension_only,
            compression_only: b.compression_only,
            ecc_i: None,
            ecc_j: None,
        });
        if let Some(e) = b.ecc.filter(|e| e.calc && (e.y != 0.0 || e.z != 0.0)) {
            let (Some(ni), Some(nj)) = (inp.nodes.get(b.i), inp.nodes.get(b.j)) else {
                continue;
            };
            let r = wc_frame3d::axes(ni.v(), nj.v(), b.roll_deg);
            let off: [f64; 3] = std::array::from_fn(|q| (e.y * r[1][q] + e.z * r[2][q]) / 1000.0);
            let last = bars.last_mut().unwrap();
            last.ecc_i = Some(off);
            last.ecc_j = Some(off);
        }
    }
    let mut model = Model {
        nodes: inp.nodes.clone(),
        bars,
        supports: inp.supports.clone(),
        segments: inp.segments.unwrap_or(8).clamp(2, 40),
        panels: panels::shear_panels(&panels::prepare(inp), false),
    };
    set_built_up(inp, &mut model, false);
    Ok(model)
}

/// Pune rigiditatea barelor din mai multe piese pe direcția în care se înșiră ele.
fn set_built_up(inp: &Structure3dInput, model: &mut Model, ultimate: bool) {
    let n = inp.nodes.len();
    if inp
        .sections
        .iter()
        .all(|g| spaced::column(g, 1e3).is_none())
        || inp.bars.iter().any(|b| b.i >= n || b.j >= n)
    {
        return;
    }
    for (b, c) in spaced::columns(inp, &elements_of(inp, model))
        .into_iter()
        .enumerate()
    {
        if let Some((c, l)) = c {
            spaced::set_stiffness(&mut model.bars[b], &c, l, ultimate);
        }
    }
}

fn elements_of(inp: &Structure3dInput, model: &Model) -> Vec<Element> {
    let sections: Vec<usize> = inp.bars.iter().map(|b| b.section).collect();
    elements(model, &sections)
}

// ---------- suprafețe ----------

#[derive(Debug, Clone)]
pub(crate) struct Plane {
    pub o: V3,
    pub n: V3,
    pub u: V3,
    pub v: V3,
}

impl Plane {
    pub(crate) fn to3(&self, p: [f64; 2]) -> V3 {
        add3(self.o, add3(scale3(self.u, p[0]), scale3(self.v, p[1])))
    }
    pub(crate) fn to2(&self, p: V3) -> [f64; 2] {
        let d = sub3(p, self.o);
        [dot3(d, self.u), dot3(d, self.v)]
    }
    fn dist(&self, p: V3) -> f64 {
        dot3(sub3(p, self.o), self.n)
    }
}

pub(crate) fn plane_of(pts: &[V3]) -> Option<(Plane, f64)> {
    // normala Newell
    let mut n = [0.0; 3];
    for k in 0..pts.len() {
        let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let area = 0.5 * norm3(n);
    if area < 1e-6 {
        return None;
    }
    let mut n = scale3(n, 0.5 / area);
    if n[2] < -1e-9 {
        n = scale3(n, -1.0);
    }
    let z = [0.0, 0.0, 1.0];
    let u = if n[2].abs() > 0.9999 {
        [1.0, 0.0, 0.0]
    } else {
        unit3(cross3(z, n), [1.0, 0.0, 0.0])
    };
    let v = cross3(n, u);
    let c = scale3(
        pts.iter()
            .fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]),
        1.0 / pts.len() as f64,
    );
    Some((Plane { o: c, n, u, v }, area))
}

/// Barele din planul suprafeței care intră în contur (capetele la cel mult 2 cm de plan).
pub(crate) fn bars_in_surface(inp: &Structure3dInput, pl: &Plane, poly: &[[f64; 2]]) -> Vec<usize> {
    let mut out = Vec::new();
    for (k, b) in inp.bars.iter().enumerate() {
        let (pi, pj) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
        if pl.dist(pi).abs() > 0.02 || pl.dist(pj).abs() > 0.02 {
            continue;
        }
        let (a, c) = (pl.to2(pi), pl.to2(pj));
        // în contur sau pe marginea lui: un punct de pe bară la cel mult 2 cm de contur
        let on = (0..=10).any(|s| {
            let t = s as f64 / 10.0;
            let p = [a[0] + t * (c[0] - a[0]), a[1] + t * (c[1] - a[1])];
            inside(poly, p)
                || (0..poly.len())
                    .any(|e| seg_dist(p, poly[e], poly[(e + 1) % poly.len()]).0 < 0.02)
        });
        // o bară doar atinsă într-un colț nu contează: cere ca mijlocul să fie în contur sau pe margine
        let mid = [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0];
        let mid_ok = inside(poly, mid)
            || (0..poly.len()).any(|e| seg_dist(mid, poly[e], poly[(e + 1) % poly.len()]).0 < 0.02);
        if on && mid_ok {
            out.push(k);
        }
    }
    out
}

/// Purtătoarele implicite: grupul de bare paralele pe cele mai multe drepte distincte (cel puțin 3,
/// ca un rând de căpriori), altfel toate barele din plan.
fn auto_carriers(inp: &Structure3dInput, cands: &[usize]) -> Vec<usize> {
    let dir = |k: usize| {
        let b = &inp.bars[k];
        unit3(
            sub3(inp.nodes[b.j].v(), inp.nodes[b.i].v()),
            [1.0, 0.0, 0.0],
        )
    };
    // numărul de drepte distincte dintr-un grup de bare paralele (o grindă împărțită în mai
    // multe bare e o singură dreaptă)
    let lines = |g: &[usize]| {
        let mut reps: Vec<usize> = Vec::new();
        for &k in g {
            let p = inp.nodes[inp.bars[k].i].v();
            let same = reps.iter().any(|&r| {
                let a = inp.nodes[inp.bars[r].i].v();
                let d = dir(r);
                let w = sub3(p, a);
                norm3(sub3(w, scale3(d, dot3(w, d)))) < 0.01
            });
            if !same {
                reps.push(k);
            }
        }
        reps.len()
    };
    let mut best: Vec<usize> = Vec::new();
    let mut best_lines = 0;
    for &k in cands {
        let d = dir(k);
        let g: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|&q| dot3(dir(q), d).abs() > 0.996)
            .collect();
        let nl = lines(&g);
        if nl > best_lines {
            best_lines = nl;
            best = g;
        }
    }
    if best_lines >= 3 {
        best
    } else {
        cands.to_vec()
    }
}

/// Barele care poartă suprafețele încărcate (căpriori, grinzișoare), fără repetare.
pub fn surface_carriers(inp: &Structure3dInput) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for s in &inp.surfaces {
        if s.nodes.len() < 3 || s.nodes.iter().any(|&n| n >= inp.nodes.len()) {
            continue;
        }
        let pts: Vec<V3> = s.nodes.iter().map(|&n| inp.nodes[n].v()).collect();
        let Some((pl, _)) = plane_of(&pts) else {
            continue;
        };
        let poly: Vec<[f64; 2]> = pts.iter().map(|&p| pl.to2(p)).collect();
        let bars = match &s.carriers {
            Some(c) => c.iter().copied().filter(|&k| k < inp.bars.len()).collect(),
            None => auto_carriers(inp, &bars_in_surface(inp, &pl, &poly)),
        };
        for k in bars {
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// Barele care preiau o forță concentrată din punctul `p`: cea mai apropiată și, dacă există, cea
/// mai apropiată de partea cealaltă, cu regula pârghiei. Întoarce (bara, poziția 0…1, partea).
fn point_carriers(segs: &[([f64; 2], [f64; 2], f64)], p: [f64; 2]) -> Vec<(usize, f64, f64)> {
    let feet: Vec<(f64, f64, [f64; 2])> = segs
        .iter()
        .map(|(a, c, _)| {
            let (d, t) = seg_dist(p, *a, *c);
            let q = [
                a[0] + t * (c[0] - a[0]) - p[0],
                a[1] + t * (c[1] - a[1]) - p[1],
            ];
            (d, t, q)
        })
        .collect();
    let min = |f: &dyn Fn(usize) -> bool| {
        (0..feet.len())
            .filter(|&k| f(k))
            .min_by(|&a, &b| feet[a].0.total_cmp(&feet[b].0))
    };
    let Some(k1) = min(&|_| true) else {
        return Vec::new();
    };
    let (d1, t1, q1) = feet[k1];
    // pe o bară (sub 1 mm): toată forța pe ea
    let other = (d1 > 1e-3)
        .then(|| {
            min(&|k| {
                let (d, _, q) = feet[k];
                // opus: unghiul dintre picioarele perpendicularelor aproape de 180°
                q[0] * q1[0] + q[1] * q1[1] < -0.9 * d * d1
            })
        })
        .flatten();
    match other {
        Some(k2) => {
            let (d2, t2, _) = feet[k2];
            vec![(k1, t1, d2 / (d1 + d2)), (k2, t2, d1 / (d1 + d2))]
        }
        None => vec![(k1, t1, 1.0)],
    }
}

pub(crate) const BINS: usize = 16;

/// O celulă de arie a unei suprafețe și bara purtătoare la care merge.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cell {
    /// indicele în `carriers`
    pub k: usize,
    /// intervalul (din `BINS`) în lungul barei
    pub bin: usize,
    /// centrul celulei, în planul suprafeței
    pub p: [f64; 2],
    /// aria [m²]
    pub a: f64,
    /// partea acoperită de goluri: toate; doar cele fără fereastră
    pub open: [f64; 2],
}

/// O suprafață împărțită pe barele purtătoare.
pub(crate) struct Tributary {
    pub pl: Plane,
    pub poly: Vec<[f64; 2]>,
    pub area: f64,
    pub slope_deg: f64,
    pub carriers: Vec<usize>,
    /// lungimile purtătoarelor [m]
    pub lengths: Vec<f64>,
    pub cells: Vec<Cell>,
    /// colțul din care se măsoară golurile și zonele, dimensiunile dreptunghiului circumscris
    pub corner: [f64; 2],
    pub size: [f64; 2],
    /// dimensiunile unei celule
    pub cell: [f64; 2],
    segs: Vec<([f64; 2], [f64; 2], f64)>,
}

impl Tributary {
    /// Ce parte din celulă ia o încărcare: fără goluri, doar în zona ei. O zonă dată explicit nu se
    /// mai scade cu golurile (de ex. greutatea ferestrei); golurile cu fereastră scot doar
    /// învelitoarea.
    pub fn weight(&self, c: &Cell, ld: &ZonedLoad) -> f64 {
        match ld.zone {
            Some(z) => {
                let q = [c.p[0] - self.corner[0], c.p[1] - self.corner[1]];
                z.cover(q, self.cell)
            }
            None => 1.0 - c.open[!matches!(ld.load, SurfaceLoad::Area { .. }) as usize],
        }
    }

    /// Forța pe unitatea de lungime dată de `f` [kN/m²] pe aria `da` a intervalului `bin` al purtătoarei `k`
    pub fn push(
        &self,
        k: usize,
        bin: usize,
        total: V3,
        case: &mut LoadCase,
        drawn: &mut Vec<DrawnLoad>,
    ) {
        let dl = self.lengths[k] / BINS as f64;
        let bar = self.carriers[k];
        let (a, b) = (bin as f64 * dl, (bin + 1) as f64 * dl);
        let q = scale3(total, 1.0 / dl);
        for (c, dir) in [(0usize, Dir::X), (1, Dir::Y), (2, Dir::Z)] {
            if q[c].abs() > 1e-12 {
                case.bar_loads.push(BarLoad {
                    bar,
                    q1: q[c],
                    q2: q[c],
                    a,
                    b: Some(b),
                    dir,
                    projected: false,
                });
            }
        }
        drawn.push(DrawnLoad { bar, a, b, q });
    }
}

/// Împarte suprafața pe purtătoare: fiecare celulă merge la cea mai apropiată bară. Fără
/// purtătoare, `cells` e gol.
pub(crate) fn tributary(
    inp: &Structure3dInput,
    si: usize,
    with_cells: bool,
) -> Result<Tributary, Structure3dError> {
    let s = &inp.surfaces[si];
    let bad = |why: &str| Structure3dError::BadSurface {
        surface: si,
        why: why.into(),
    };
    if s.nodes.len() < 3 {
        return Err(bad("conturul are mai puțin de 3 noduri"));
    }
    if s.nodes.iter().any(|&n| n >= inp.nodes.len()) {
        return Err(bad("un nod al conturului nu există"));
    }
    let pts: Vec<V3> = s.nodes.iter().map(|&n| inp.nodes[n].v()).collect();
    let (pl, area) = plane_of(&pts).ok_or_else(|| bad("conturul are arie nulă"))?;
    if pts.iter().any(|&p| pl.dist(p).abs() > 0.02) {
        return Err(bad("nodurile conturului nu sunt în același plan"));
    }
    let poly: Vec<[f64; 2]> = pts.iter().map(|&p| pl.to2(p)).collect();
    let carriers: Vec<usize> = match &s.carriers {
        Some(c) => c.iter().copied().filter(|&k| k < inp.bars.len()).collect(),
        None => auto_carriers(inp, &bars_in_surface(inp, &pl, &poly)),
    };
    let slope_deg = pl.n[2].abs().clamp(0.0, 1.0).acos().to_degrees();
    let segs: Vec<([f64; 2], [f64; 2], f64)> = carriers
        .iter()
        .map(|&k| {
            let b = &inp.bars[k];
            let (a, c) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
            (pl.to2(a), pl.to2(c), norm3(sub3(c, a)))
        })
        .collect();
    let mut cells = Vec::new();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &poly {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let h = (area / 20000.0).sqrt().max(0.01);
    let nx = ((x1 - x0) / h).ceil().max(1.0) as usize;
    let ny = ((y1 - y0) / h).ceil().max(1.0) as usize;
    let (hx, hy) = ((x1 - x0) / nx as f64, (y1 - y0) / ny as f64);
    if with_cells {
        let mut total = 0.0;
        for ix in 0..nx {
            for iy in 0..ny {
                let p = [x0 + (ix as f64 + 0.5) * hx, y0 + (iy as f64 + 0.5) * hy];
                if !inside(&poly, p) {
                    continue;
                }
                let mut best = (f64::MAX, 0usize, 0.0);
                for (k, (a, c, _)) in segs.iter().enumerate() {
                    let (d, t) = seg_dist(p, *a, *c);
                    if d < best.0 - 1e-9 {
                        best = (d, k, t);
                    }
                }
                let q = [p[0] - x0, p[1] - y0];
                let cov = |all: bool| {
                    s.openings
                        .iter()
                        .filter(|o| all || !o.glazed)
                        .map(|o| o.rect.cover(q, [hx, hy]))
                        .sum::<f64>()
                        .min(1.0)
                };
                cells.push(Cell {
                    k: best.1,
                    bin: ((best.2 * BINS as f64) as usize).min(BINS - 1),
                    p,
                    a: hx * hy,
                    open: [cov(true), cov(false)],
                });
                total += hx * hy;
            }
        }
        // corecția ariei (grila aproximează conturul)
        if total > 0.0 {
            for c in cells.iter_mut() {
                c.a *= area / total;
            }
        }
    }
    Ok(Tributary {
        pl,
        poly,
        area,
        slope_deg,
        lengths: segs.iter().map(|s| s.2).collect(),
        carriers,
        cells,
        corner: [x0, y0],
        size: [x1 - x0, y1 - y0],
        cell: [hx, hy],
        segs,
    })
}

/// Încărcările unei suprafețe, pe acțiuni. Întoarce informația despre suprafață. Cu vântul pe
/// zone (`wind_zones`), încărcările de vânt ale suprafețelor se pun separat (`structure3d_climate`).
fn surface_loads(
    inp: &Structure3dInput,
    si: usize,
    cases: &mut [LoadCase],
    drawn: &mut [Vec<DrawnLoad>],
) -> Result<(SurfaceInfo, Tributary), Structure3dError> {
    let s = &inp.surfaces[si];
    let tr = tributary(inp, si, !s.loads.is_empty() || !s.openings.is_empty())?;
    let cos_a = tr.pl.n[2].abs();
    let slope = tr.slope_deg;
    let snow = inp
        .snow
        .map(|site| site.roof_load(mu1(slope, site.snow_guards)));
    // γIw·qp(ze), CR 1-1-4 (3.1)
    let site_w = climate::wind_site(inp);
    let qp = site_w.map(|w| w.profile().qp);
    let info = SurfaceInfo {
        area: tr.area,
        openings: tr.cells.iter().map(|c| c.open[0] * c.a).sum(),
        origin: tr.pl.to3(tr.corner),
        u: tr.pl.u,
        v: tr.pl.v,
        size: tr.size,
        slope_deg: slope,
        normal: tr.pl.n,
        carriers: tr.carriers.clone(),
        snow,
        qp,
        lost: tr.carriers.is_empty() && !s.loads.is_empty(),
    };
    if tr.carriers.is_empty() || s.loads.is_empty() {
        return Ok((info, tr));
    }
    for ld in &s.loads {
        let a = ld.load.action();
        if a >= cases.len() {
            return Err(Structure3dError::BadAction {
                what: format!("suprafața {}", si + 1),
            });
        }
        // vectorul forței pe unitatea de arie a suprafeței [kN/m²], global
        let f: V3 = match ld.load {
            SurfaceLoad::Area {
                value, projected, ..
            } => [0.0, 0.0, -value * if projected { cos_a } else { 1.0 }],
            SurfaceLoad::Snow { factor, .. } => match snow {
                Some(sv) => [0.0, 0.0, -sv * factor * cos_a],
                None => continue,
            },
            SurfaceLoad::Wind { .. } if inp.wind_zones.is_some() => continue,
            SurfaceLoad::Wind { cp, .. } => match site_w {
                Some(w) => scale3(tr.pl.n, -w.design_qp() * cp),
                None => continue,
            },
            SurfaceLoad::Normal { value, .. } => scale3(tr.pl.n, -value),
            SurfaceLoad::Point { value, x, y, .. } => {
                let p = [tr.corner[0] + x, tr.corner[1] + y];
                for (k, t, part) in point_carriers(&tr.segs, p) {
                    cases[a].bar_points.push(BarPoint {
                        bar: tr.carriers[k],
                        f: -value * part,
                        at: t * tr.lengths[k],
                        dir: Dir::Z,
                    });
                }
                continue;
            }
        };
        // aria aferentă barelor, pe intervale
        let mut bins = vec![[0.0_f64; BINS]; tr.carriers.len()];
        for c in &tr.cells {
            bins[c.k][c.bin] += c.a * tr.weight(c, ld);
        }
        for (k, bk) in bins.iter().enumerate() {
            for (q, &da) in bk.iter().enumerate() {
                if da > 0.0 {
                    tr.push(k, q, scale3(f, da), &mut cases[a], &mut drawn[a]);
                }
            }
        }
    }
    Ok((info, tr))
}

// ---------- combinații și verificări ----------

fn combine(cases: &[CaseResult], factors: &[f64], b: usize, s: usize) -> Station {
    let mut o = Station::default();
    for (a, c) in cases.iter().enumerate() {
        let f = factors.get(a).copied().unwrap_or(0.0);
        if f == 0.0 {
            continue;
        }
        let x = &c.bars[b].stations[s];
        o.x = x.x;
        o.n += f * x.n;
        o.vy += f * x.vy;
        o.vz += f * x.vz;
        o.t += f * x.t;
        o.my += f * x.my;
        o.mz += f * x.mz;
        for k in 0..3 {
            o.u[k] += f * x.u[k];
        }
        o.w[0] += f * x.w[0];
        o.w[1] += f * x.w[1];
    }
    o.x = cases[0].bars[b].stations[s].x;
    o
}

/// Cazul de încărcare Σ fᵢ·cazᵢ (pentru calculul neliniar al unei combinații).
fn scaled_sum(cases: &[LoadCase], factors: &[f64]) -> LoadCase {
    let mut o = LoadCase::default();
    for (c, &f) in cases.iter().zip(factors) {
        if f == 0.0 {
            continue;
        }
        o.bar_loads.extend(c.bar_loads.iter().map(|l| BarLoad {
            q1: l.q1 * f,
            q2: l.q2 * f,
            ..*l
        }));
        o.bar_points
            .extend(c.bar_points.iter().map(|p| BarPoint { f: p.f * f, ..*p }));
        o.node_loads.extend(c.node_loads.iter().map(|n| NodeLoad {
            f: n.f.map(|x| x * f),
            ..*n
        }));
    }
    o
}

fn forces_of(s: &Station) -> DesignForces {
    DesignForces {
        n: kn(s.n),
        m_y: knm(s.my),
        m_z: knm(s.mz),
        v_z: kn(s.vz),
        v_y: kn(s.vy),
        m_x: knm(s.t),
    }
}

pub fn analyze_structure3d(
    inp: &Structure3dInput,
) -> Result<Structure3dAnalysis, Structure3dError> {
    if inp.bars.is_empty() {
        return Err(Structure3dError::Empty);
    }
    let own_supports = inp.supports.len();
    let coupled = walls::with_supports(inp);
    let inp = coupled.as_ref();
    let model = frame_model(inp)?;
    let na = inp.actions.len();
    let mut cases: Vec<LoadCase> = vec![LoadCase::default(); na];
    let mut drawn: Vec<Vec<DrawnLoad>> = vec![Vec::new(); na];
    let mut warnings = walls::warnings(inp);
    let lengths: Vec<f64> = (0..inp.bars.len())
        .map(|b| {
            let bar = &inp.bars[b];
            if bar.i >= inp.nodes.len() || bar.j >= inp.nodes.len() {
                0.0
            } else {
                norm3(sub3(inp.nodes[bar.j].v(), inp.nodes[bar.i].v()))
            }
        })
        .collect();

    // greutatea proprie (la piesele distanțate, cu fururile)
    let mut self_weight = 0.0;
    if inp.self_weight {
        let mut packs = vec![0.0; inp.bars.len()];
        for e in elements_of(inp, &model) {
            let l = e.length() * 1e3;
            if let Some(c) = spaced::spaced_column(&inp.sections[inp.bars[e.bars[0]].section], l) {
                for &b in &e.bars {
                    packs[b] = spaced::pack_weight(&c, l);
                }
            }
        }
        match inp.actions.iter().position(|a| a.kind.is_permanent()) {
            Some(g) => {
                for (b, bar) in inp.bars.iter().enumerate() {
                    let w = inp.sections[bar.section].design().weight_per_m() * (1.0 + packs[b]);
                    self_weight += w * lengths[b];
                    cases[g].bar_loads.push(BarLoad {
                        bar: b,
                        q1: -w,
                        q2: -w,
                        a: 0.0,
                        b: None,
                        dir: Dir::Z,
                        projected: false,
                    });
                    drawn[g].push(DrawnLoad {
                        bar: b,
                        a: 0.0,
                        b: lengths[b],
                        q: [0.0, 0.0, -w],
                    });
                }
            }
            None => warnings.push(
                "Nu există nicio acțiune permanentă: greutatea proprie nu s-a adăugat.".into(),
            ),
        }
    }
    // suprafețe
    let mut surfaces = Vec::new();
    let mut trs = Vec::new();
    for si in 0..inp.surfaces.len() {
        let (info, tr) = surface_loads(inp, si, &mut cases, &mut drawn)?;
        if info.lost {
            warnings.push(format!(
                "Suprafața „{}” nu are bare purtătoare în planul ei: încărcarea ei nu s-a aplicat.",
                inp.surfaces[si].name
            ));
        }
        surfaces.push(info);
        trs.push((si, tr));
    }
    if inp.surfaces.iter().any(|s| {
        s.loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Snow { .. }))
    }) && inp.snow.is_none()
    {
        warnings.push(
            "Lipsesc datele de zăpadă ale proiectului: zăpada de pe suprafețe nu s-a aplicat."
                .into(),
        );
    }
    if inp.surfaces.iter().any(|s| {
        s.loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Wind { .. }))
    }) && inp.wind.is_none()
    {
        warnings.push(
            "Lipsesc datele de vânt ale proiectului: vântul de pe suprafețe nu s-a aplicat.".into(),
        );
    }
    // încărcări directe
    for l in &inp.bar_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o încărcare pe bara {}", l.bar + 1),
            });
        }
        cases[l.action].bar_loads.push(BarLoad {
            bar: l.bar,
            q1: l.q1,
            q2: l.q2.unwrap_or(l.q1),
            a: l.a,
            b: l.b,
            dir: l.dir,
            projected: l.projected,
        });
    }
    for l in &inp.point_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o forță pe bara {}", l.bar + 1),
            });
        }
        cases[l.action].bar_points.push(BarPoint {
            bar: l.bar,
            f: l.f,
            at: l.at,
            dir: l.dir,
        });
    }
    for l in &inp.node_loads {
        if l.action >= na {
            return Err(Structure3dError::BadAction {
                what: format!("o forță în nodul {}", l.node + 1),
            });
        }
        cases[l.action].node_loads.push(NodeLoad {
            node: l.node,
            f: l.f,
        });
    }

    // cazurile generate: vânt pe zone, zăpadă aglomerată, seism
    let gen = climate::generate(inp, &trs, &cases, &mut warnings);
    let climate::Extended {
        actions,
        base,
        seismic,
        combos,
    } = climate::extend(inp, gen, &mut cases, &mut drawn);

    let ferr = |e: wc_frame3d::FrameError| Structure3dError::Frame(e.to_string());
    // bare doar întinse: fiecare acțiune și fiecare combinație SLU se calculează separat, cu
    // barele comprimate scoase din lucru (fără suprapunere de efecte)
    let lifts = inp.supports.iter().any(|s| s.compression_only && s.uz);
    let nonlinear = lifts
        || inp
            .bars
            .iter()
            .any(|b| b.tension_only || b.compression_only);
    // îmbinări semi-rigide și piese prinse cu tije: la SLU lunecarea Ku = 2/3·Kser (EC5 2.2.2), la SLS Kser
    let semi = inp
        .bars
        .iter()
        .any(|b| has_springs(&b.end_i) || has_springs(&b.end_j))
        || inp.sections.iter().any(|g| g.joined().is_some());
    let plates = panels::prepare(inp);
    for p in &plates {
        if let Some(why) = &p.idle {
            warnings.push(format!(
                "Placa de pe suprafața „{}” nu contravântuiește: {why}.",
                inp.surfaces[p.surface].name
            ));
        }
    }
    let held = panels::held_bars(inp, &plates);
    let semi = semi || plates.iter().any(|p| p.idle.is_none());
    let model_u = if semi {
        let mut u = uls_model(&model, &plates);
        set_built_up(inp, &mut u, true);
        u
    } else {
        model.clone()
    };
    let mut combo_lifted: Vec<Vec<usize>> = Vec::new();
    let (results, results_sls, case_slack, combo_results, combo_slack) = if nonlinear {
        let per = wc_frame3d::solve_unilateral(&model_u, &cases, &cases, false).map_err(ferr)?;
        let per_s = if semi {
            Some(wc_frame3d::solve_unilateral(&model, &cases, &cases, false).map_err(ferr)?)
        } else {
            None
        };
        let combo_cases: Vec<LoadCase> = if inp.second_order {
            Vec::new() // combinațiile se calculează mai jos, la ordinul 2
        } else {
            combos
                .iter()
                .map(|c| scaled_sum(&cases, &c.factors))
                .collect()
        };
        let per_c =
            wc_frame3d::solve_unilateral(&model_u, &combo_cases, &cases, true).map_err(ferr)?;
        if per
            .iter()
            .chain(&per_c)
            .chain(per_s.iter().flatten())
            .any(|r| !r.converged)
        {
            warnings.push("Barele sau reazemele care lucrează într-un singur sens nu s-au stabilizat într-o combinație: rezultatele ei sunt aproximative.".into());
        }
        let case_slack: Vec<Vec<usize>> = per.iter().map(|r| r.slack.clone()).collect();
        let lifted: Vec<Vec<usize>> = per_c.iter().map(|r| r.lifted.clone()).collect();
        let ups: Vec<(usize, usize, f64)> = lifted
            .iter()
            .enumerate()
            .flat_map(|(ci, l)| l.iter().map(move |&si| (ci, si)))
            .map(|(ci, si)| {
                let n = inp.supports[si].node;
                (ci, si, per_c[ci].result.displacements[n][2])
            })
            .collect();
        lift_warnings(inp, &combos, &ups, &mut warnings);
        combo_lifted = lifted;
        let combo_slack: Vec<Vec<usize>> = per_c.iter().map(|r| r.slack.clone()).collect();
        (
            per.into_iter().map(|r| r.result).collect::<Vec<_>>(),
            per_s.map(|v| v.into_iter().map(|r| r.result).collect::<Vec<_>>()),
            case_slack,
            Some(per_c.into_iter().map(|r| r.result).collect::<Vec<_>>()),
            combo_slack,
        )
    } else {
        (
            wc_frame3d::solve(&model_u, &cases).map_err(ferr)?,
            if semi {
                Some(wc_frame3d::solve(&model, &cases).map_err(ferr)?)
            } else {
                None
            },
            Vec::new(),
            None,
            Vec::new(),
        )
    };
    let results_sls = results_sls.as_ref().unwrap_or(&results);
    // ordinul 2: fiecare combinație cu înclinarea structurii în patru sensuri
    let phi = structure_phi(inp);
    let so = if inp.second_order {
        let combo_cases: Vec<LoadCase> = combos
            .iter()
            .map(|c| scaled_sum(&cases, &c.factors))
            .collect();
        Some(second_order_runs(&model_u, &cases, &combo_cases, phi, nonlinear).map_err(ferr)?)
    } else {
        None
    };
    if let Some(so) = so.as_ref().filter(|_| lifts) {
        let ups: Vec<(usize, usize, f64)> = so
            .runs
            .iter()
            .enumerate()
            .flat_map(|(ci, v)| {
                v.iter()
                    .flat_map(move |r| r.lifted.iter().map(move |l| (ci, l.0, l.1)))
            })
            .collect();
        lift_warnings(inp, &combos, &ups, &mut warnings);
        combo_lifted = so
            .runs
            .iter()
            .map(|v| {
                let mut l: Vec<usize> = v
                    .iter()
                    .flat_map(|r| r.lifted.iter().map(|x| x.0))
                    .collect();
                l.sort_unstable();
                l.dedup();
                l
            })
            .collect();
    }
    let combo_slack = match &so {
        Some(so) if nonlinear => so
            .runs
            .iter()
            .map(|v| v.first().map_or(Vec::new(), |r| r.slack.clone()))
            .collect(),
        _ => combo_slack,
    };
    let stability = so.as_ref().map(|so| {
        let unstable: Vec<usize> = (0..combos.len())
            .filter(|&c| so.runs[c].iter().any(|r| !r.stable))
            .collect();
        if so.runs.iter().flatten().any(|r| !r.converged) {
            warnings.push("Ordinul 2: calculul nu s-a stabilizat într-o combinație, rezultatele ei sunt aproximative.".into());
        }
        if let Some(&c) = unstable.first() {
            warnings.push(format!(
                "Structura își pierde stabilitatea în {} din {} combinații SLU (de ex. {}). Mai pune contravântuiri sau noduri rigide, ori mărește secțiunile. Pentru combinațiile acestea eforturile afișate sunt cele de ordinul 1.",
                unstable.len(),
                combos.len(),
                combos[c].name
            ));
        }
        StabilityInfo {
            phi,
            alpha_cr: so.alpha.map(|a| a.0),
            combo: so.alpha.map(|a| a.1),
            unstable,
        }
    });

    // SLU
    let mut bars_out = Vec::with_capacity(inp.bars.len());
    // capete libere: nod cu o singură bară și fără reazem
    let mut degree = vec![0usize; inp.nodes.len()];
    for b in &inp.bars {
        degree[b.i] += 1;
        degree[b.j] += 1;
    }
    let supported: Vec<bool> = (0..inp.nodes.len())
        .map(|n| inp.supports.iter().any(|s| s.node == n))
        .collect();
    let free = |n: usize| degree[n] == 1 && !supported[n];
    // eforturile combinate, pe bare, combinații și sensuri ale înclinării (la ordinul 2)
    let variants = if so.is_some() { SWAYS.len() } else { 1 };
    let stations = |b: usize, ci: usize, v: usize| -> Vec<Station> {
        if let Some(so) = &so {
            return so.runs[ci][v].forces[b]
                .iter()
                .zip(&results[0].bars[b].stations)
                .map(|(f, s)| Station {
                    x: s.x,
                    n: f[0] as f64,
                    vy: f[1] as f64,
                    vz: f[2] as f64,
                    t: f[3] as f64,
                    my: f[4] as f64,
                    mz: f[5] as f64,
                    ..Default::default()
                })
                .collect();
        }
        match &combo_results {
            Some(cr) => cr[ci].bars[b].stations.clone(),
            None => (0..results.first().map_or(0, |r| r.bars[b].stations.len()))
                .map(|s| combine(&results, &combos[ci].factors, b, s))
                .collect(),
        }
    };
    // elementele continue și deschiderile lor
    let els = elements_of(inp, &model_u);
    let columns = spaced::columns(inp, &els);
    let demand: Vec<Demand> = els
        .iter()
        .map(|e| {
            let mut d = Demand::default();
            if e.bars.len() < 2 && !vertical(&model_u, e) {
                return d;
            }
            let h = wc_common::units::in_mm(
                inp.sections[inp.bars[e.bars[0]].section].design().section.h,
            ) * 1e-3;
            for &b in &e.bars {
                for (ci, v) in states(combos.len(), variants) {
                    for s in stations(b, ci, v) {
                        d.n = d.n.max(-s.n);
                        d.flange = d.flange.max((-s.n).max(0.0) + s.my.abs() / h);
                    }
                }
            }
            d
        })
        .collect();
    let el_spans = spans(&model_u, &els, &demand).map_err(ferr)?;
    // la ordinul 2, deplasarea laterală e deja în eforturi
    let sway: Vec<SwayPost> = if so.is_some() {
        Vec::new()
    } else {
        sway_posts(&model_u, &els, &demand, &el_spans)
    }
    .into_iter()
    .filter(|s| {
        let bar = &inp.bars[els[s.element].bars[0]];
        // β dat de utilizator acoperă deja deplasarea
        s.beta > 1.05 * if s.strong { bar.beta_y } else { bar.beta_z }
    })
    .collect();
    for (dir, axis) in ["X", "Y"].iter().enumerate() {
        let names: Vec<String> = sway
            .iter()
            .filter(|s| s.dir == dir)
            .map(|s| {
                let b = els[s.element].bars[0];
                let name = match inp.bars[b].name.trim() {
                    "" => format!("Bara {}", b + 1),
                    n => n.to_string(),
                };
                format!(
                    "{name} (β{} ≥ {})",
                    if s.strong { "y" } else { "z" },
                    format!("{:.2}", s.beta).replace('.', ",")
                )
            })
            .collect();
        if !names.is_empty() {
            warnings.push(format!(
                "Pe direcția {axis} structura nu e contravântuită și capetele acestor stâlpi se pot deplasa lateral: {}. Flambajul lor e calculat cu un β prea mic: mărește β sau adaugă contravântuiri.",
                names.join(", ")
            ));
        }
    }
    // bara → (elementul, poziția în element)
    let mut place = vec![(0, 0); inp.bars.len()];
    for (k, e) in els.iter().enumerate() {
        for (q, &b) in e.bars.iter().enumerate() {
            place[b] = (k, q);
        }
    }
    #[allow(clippy::needless_range_loop)]
    for b in 0..inp.bars.len() {
        let (ke, q) = place[b];
        let (el, sp) = (&els[ke], &el_spans[ke]);
        let len = |s: (usize, usize)| el.at[s.1] - el.at[s.0];
        let md = member_of(inp, b, len(sp.y[q]), len(sp.z[q]), len(sp.ltb[q]), held[b]);
        let sec = md.section;
        let (a_, wy, wz) = (
            wc_common::units::in_mm2(sec.area()),
            wc_common::units::in_mm3(sec.w_y()),
            wc_common::units::in_mm3(sec.w_z()),
        );
        let group = &inp.sections[inp.bars[b].section];
        let col = columns[b].as_ref().map(|c| &c.0);
        // barele din mai multe piese se verifică pornind de la o piesă
        let one = MemberDesign {
            section: group.member.section,
            ..md.clone()
        };
        let check = |f: &DesignForces, dur: wc_common::LoadDuration| {
            let Some(c) = col else {
                return check_member(&md, f, dur);
            };
            let mut r = check_built_up(&one, c, f, dur);
            r.checks
                .extend(spaced::connection_checks(group, c, &one, f, dur));
            r.max_utilization = r.checks.iter().map(|k| k.utilization).fold(0.0, f64::max);
            r.ok = r.max_utilization <= 1.0 + 1e-9;
            r
        };
        let lz = md.stability.l_ef_z.map_or(0.0, wc_common::units::in_mm);
        // doar pentru alegerea stațiilor, deci o singură durată
        const ANY: wc_common::LoadDuration = wc_common::LoadDuration::ShortTerm;
        let ns = results.first().map_or(0, |r| r.bars[b].stations.len());
        // stațiile candidate: tensiunea normală maximă, forța tăietoare maximă, N maxim, T maxim
        let sigma = |s: &Station| {
            let z = match col {
                Some(c) => c.bending_stress(s.mz * 1e6, s.vy * 1e3, lz, ANY),
                None => s.mz.abs() / wz * 1e6,
            };
            s.n.abs() * 1e3 / a_ + s.my.abs() / wy * 1e6 + z
        };
        // întinderea medie din piesa de margine a unei bare din mai multe piese: crește când N scade
        let pull = |s: &Station| {
            col.map_or(0.0, |c| {
                (s.n * 1e3 / a_ + c.outer_stress(s.mz * 1e6, lz, ANY)).max(0.0)
            })
        };
        let mut cands: Vec<(f64, usize, usize, Station)> = Vec::new();
        for (ci, v) in states(combos.len(), variants) {
            let st = stations(b, ci, v);
            let mut cand: Vec<usize> = Vec::new();
            let mut push_max = |f: &dyn Fn(&Station) -> f64| {
                if let Some((k, _)) = st
                    .iter()
                    .enumerate()
                    .max_by(|x, y| f(x.1).total_cmp(&f(y.1)))
                {
                    if !cand.contains(&k) {
                        cand.push(k);
                    }
                }
            };
            push_max(&sigma);
            push_max(&|s: &Station| s.vz.hypot(s.vy));
            push_max(&|s: &Station| -s.n);
            push_max(&|s: &Station| s.t.abs());
            if col.is_some() {
                push_max(&pull);
            }
            cands.extend(cand.into_iter().map(|k| (sigma(&st[k]), ci, v, st[k])));
        }
        // de la cea mai solicitată; o stare cu toate eforturile mai mici decât ale alteia deja
        // verificate (același sens al lui N, aceeași durată) nu poate fi determinantă
        cands.sort_by(|x, y| y.0.total_cmp(&x.0));
        let covers = |a: &Station, b: &Station| {
            let ge = |x: f64, y: f64| x.abs() >= y.abs();
            (a.n >= 0.0) == (b.n >= 0.0)
                && ge(a.n, b.n)
                && ge(a.my, b.my)
                && ge(a.mz, b.mz)
                && ge(a.vy, b.vy)
                && ge(a.vz, b.vz)
                && ge(a.t, b.t)
                && pull(a) >= pull(b)
        };
        let mut done: Vec<(wc_common::LoadDuration, Station)> = Vec::new();
        let mut best: Option<(f64, usize, usize, Station, MemberReport)> = None;
        for (_, ci, v, st) in cands {
            let dur = combos[ci].duration;
            if done.iter().any(|(d, s)| *d == dur && covers(s, &st)) {
                continue;
            }
            let rep = check(&forces_of(&st), dur);
            let better = best.as_ref().is_none_or(|x| {
                rep.max_utilization > x.0 + 1e-12
                    || ((rep.max_utilization - x.0).abs() <= 1e-12 && (ci, v) < (x.1, x.2))
            });
            if better {
                best = Some((rep.max_utilization, ci, v, st, rep));
            }
            done.push((dur, st));
        }
        // SLS
        let (mut sls, mut sls_u, mut sls_x) = (Vec::new(), 0.0, 0.0);
        let (mut cantilever, mut sls_span) = (false, lengths[b]);
        if let Some(cat) = inp.sections[inp.bars[b].section].sls {
            let kdef = coef::k_def(md.material.kind(), md.service_class);
            let r = model_axes(&model, b);
            // bara e parcursă în sensul elementului?
            let forward = el.nodes[q] == inp.bars[b].i;
            for comp in 0..2 {
                let (k0, k1) = sp.defl[comp][q];
                let (n0, n1) = (el.nodes[k0], el.nodes[k1]);
                let span = el.at[k1] - el.at[k0];
                let console = free(n0) || free(n1);
                let dinp = DeflectionInput {
                    material: md.material,
                    service_class: md.service_class,
                    section: md.section,
                    scheme: if console {
                        BeamScheme::Cantilever
                    } else {
                        BeamScheme::SimplySupported
                    },
                    span: m(span),
                    category: cat,
                    provisional: false,
                    precamber: m(0.0),
                    inst_limit: None,
                };
                for s in 0..ns {
                    for sign in [-1.0, 1.0] {
                        let w: Vec<f64> = results_sls
                            .iter()
                            .map(|c| {
                                let st = &c.bars[b].stations[s];
                                // deplasarea axei elementului (cu excentricitatea ei) în nodul k
                                let d = |k: usize| {
                                    let e = k.min(el.bars.len() - 1);
                                    let bar = el.bars[e];
                                    let st = &c.bars[bar].stations;
                                    // capătul i al barei e în nodul k?
                                    if inp.bars[bar].i == el.nodes[k] {
                                        st[0].u
                                    } else {
                                        st[st.len() - 1].u
                                    }
                                };
                                let base = if console {
                                    // consolă: față de capătul ținut
                                    d(if free(n0) { k1 } else { k0 })
                                } else {
                                    let x = if forward {
                                        el.at[q] + st.x
                                    } else {
                                        el.at[q + 1] - st.x
                                    };
                                    let t = (x - el.at[k0]) / span;
                                    let (a, b) = (d(k0), d(k1));
                                    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
                                };
                                sign * dot3(sub3(st.u, base), r[comp + 1])
                            })
                            .collect();
                        let (w, worst) = climate::collapse_sls(inp, &base, &w);
                        let creep = |i: usize, psi: f64| psi * kdef * w[i];
                        let chk = check_deflection_general(&dinp, &inp.actions, &w, kdef, &creep);
                        let u = chk.iter().map(|c| c.utilization).fold(0.0, f64::max);
                        if u > sls_u || sls.is_empty() {
                            sls_u = u;
                            cantilever = console;
                            sls_span = span;
                            sls_x = results_sls[0].bars[b].stations[s].x;
                            sls = chk
                                .into_iter()
                                .map(|mut c| {
                                    // numele cazului generat determinant în locul acțiunii de bază
                                    for &(i, g) in &worst {
                                        c.title = c.title.replace(
                                            &format!("(predominantă: {})", inp.actions[i].name),
                                            &format!("(predominantă: {})", actions[g].name),
                                        );
                                    }
                                    c.title = format!(
                                        "{} · pe {}",
                                        c.title,
                                        if comp == 1 {
                                            "direcția h"
                                        } else {
                                            "direcția b"
                                        }
                                    );
                                    c
                                })
                                .collect();
                        }
                    }
                }
            }
        }
        let (u, ci, v, st, rep) = match best {
            Some(x) => x,
            None => {
                let rep = check(&DesignForces::default(), wc_common::LoadDuration::Permanent);
                (rep.max_utilization, 0, 0, Station::default(), rep)
            }
        };
        bars_out.push(BarCheck {
            length: lengths[b],
            element: ke,
            l_y: md.stability.l_ef_y.map_or(0.0, wc_common::units::in_m),
            l_z: md.stability.l_ef_z.map_or(0.0, wc_common::units::in_m),
            l_ltb: md.stability.l_ef_ltb.map(wc_common::units::in_m),
            sls_span,
            max_utilization: u,
            combo: ci,
            sway: so.as_ref().map(|_| SWAYS[v].2.to_string()),
            stations: (so.is_some() || combo_results.is_some()).then(|| stations(b, ci, v)),
            x: st.x,
            forces: forces_of(&st),
            report: rep,
            sls,
            sls_utilization: sls_u,
            sls_x,
            cantilever,
        });
    }
    let plate_results = panels::check(
        inp,
        &plates,
        &combos,
        |k, ci| match (&so, &combo_results) {
            // la ordinul 2, sensul înclinării cu fluxul cel mai mare
            (Some(so), _) => so.runs[ci].iter().map(|r| r.panels[k]).fold(0.0, |a, v| {
                if v.abs() > a.abs() {
                    v
                } else {
                    a
                }
            }),
            (None, Some(cr)) => cr[ci].panels[k],
            (None, None) => results
                .iter()
                .zip(&combos[ci].factors)
                .map(|(r, f)| r.panels[k] * f)
                .sum(),
        },
        |k| results.iter().map(|r| r.panels[k]).collect(),
    );
    let (mut max_utilization, governing_bar) = bars_out
        .iter()
        .enumerate()
        .map(|(k, b)| (b.max_utilization.max(b.sls_utilization), k))
        .fold((0.0, None), |acc, (u, k)| {
            if u > acc.0 || acc.1.is_none() {
                (u, Some(k))
            } else {
                acc
            }
        });

    // α_cr sub 1 = structură instabilă: și ea depășește 100%
    if let Some(a) = stability.as_ref().and_then(|s| s.alpha_cr) {
        max_utilization = f64::max(max_utilization, 1.0 / a);
    }
    max_utilization = plate_results
        .iter()
        .map(|p| p.utilization)
        .fold(max_utilization, f64::max);

    // reacțiuni
    let mut reactions: Vec<ReactionEnvelope> = inp
        .supports
        .iter()
        .enumerate()
        .map(|(si, s)| {
            let per_case: Vec<[f64; 6]> = results.iter().map(|r| r.reactions[si].f).collect();
            let mut mx = [f64::MIN; 6];
            let mut mn = [f64::MAX; 6];
            for (ci, c) in combos.iter().enumerate() {
                for q in 0..6 {
                    let mut add = |v: f64| {
                        mx[q] = mx[q].max(v);
                        mn[q] = mn[q].min(v);
                    };
                    match (&so, &combo_results) {
                        (Some(so), _) => so.runs[ci].iter().for_each(|r| add(r.reactions[si][q])),
                        (_, Some(cr)) => add(cr[ci].reactions[si].f[q]),
                        _ => add(per_case.iter().zip(&c.factors).map(|(r, f)| r[q] * f).sum()),
                    }
                }
            }
            if combos.is_empty() {
                mx = [0.0; 6];
                mn = [0.0; 6];
            }
            ReactionEnvelope {
                node: s.node,
                max: mx,
                min: mn,
                per_action: climate::collapse_reactions(inp, &base, &per_case),
            }
        })
        .collect();
    let wall_reactions = walls::reactions(inp, &actions, &base, &results, &reactions);
    warnings.extend(walls::loose(inp, &wall_reactions));
    // reazemele adăugate de pereți se văd la pereți, nu în lista celor desenate
    reactions.truncate(own_supports);

    let snow_drifts = climate::drift_info(inp);
    let results = if actions.len() > na {
        results.into_iter().map(rounded).collect()
    } else {
        results
    };
    Ok(Structure3dAnalysis {
        actions,
        seismic,
        stability,
        snow_drifts,
        overhangs: climate::overhang_info(inp, &trs),
        combos,
        cases: results,
        bars: bars_out,
        elements: els,
        max_utilization,
        governing_bar,
        reactions,
        surfaces,
        self_weight,
        loads: drawn,
        warnings,
        combo_slack,
        case_slack,
        combo_lifted,
        sway_posts: sway,
        panels: plate_results,
        walls: wall_reactions,
    })
}

/// Avertizările pentru reazemele care se ridică: (combinația, reazemul, deplasarea în sus [mm]).
fn lift_warnings(
    inp: &Structure3dInput,
    combos: &[Combination],
    ups: &[(usize, usize, f64)],
    warnings: &mut Vec<String>,
) {
    for (si, s) in inp.supports.iter().enumerate() {
        // combinația în care nodul se ridică cel mai mult
        let worst = ups
            .iter()
            .filter(|x| x.1 == si)
            .max_by(|a, b| a.2.total_cmp(&b.2));
        if let Some(&(ci, _, u)) = worst {
            warnings.push(format!(
                "Reazemul din nodul {} se ridică {} în {}: are nevoie de ancoraj la smulgere.",
                s.node + 1,
                if u > 100.0 {
                    "(nimic nu îl mai ține)".to_string()
                } else {
                    format!("cu {u:.1} mm")
                },
                combos[ci].name
            ));
        }
    }
}

/// Toate perechile (combinație, sens al înclinării)
fn states(combos: usize, variants: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..combos).flat_map(move |c| (0..variants).map(move |v| (c, v)))
}

/// Sensurile înclinării inițiale: (x, y, numele)
const SWAYS: [(f64, f64, &str); 4] = [
    (1.0, 0.0, "+X"),
    (-1.0, 0.0, "−X"),
    (0.0, 1.0, "+Y"),
    (0.0, -1.0, "−Y"),
];

/// Înclinarea inițială φ (EC5 5.4.4 (5.1)): 0,005 până la 5 m înălțime, apoi 0,005·√(5/h)
fn structure_phi(inp: &Structure3dInput) -> f64 {
    let (lo, hi) = inp
        .bars
        .iter()
        .flat_map(|b| [b.i, b.j])
        .map(|n| inp.nodes[n].z)
        .fold((f64::MAX, f64::MIN), |a, z| (a.0.min(z), a.1.max(z)));
    let h = hi - lo;
    if h > 5.0 {
        0.005 * (5.0 / h).sqrt()
    } else {
        0.005
    }
}

/// O combinație calculată la ordinul 2, cu un sens al înclinării.
struct Run {
    /// N, Vy, Vz, T, My, Mz pe bare și stații
    forces: Vec<Vec<[f32; 6]>>,
    reactions: Vec<[f64; 6]>,
    /// Fluxurile de forfecare din plăci [kN/m]
    panels: Vec<f64>,
    slack: Vec<usize>,
    /// Reazemele desprinse și cât se ridică nodul lor [mm]
    lifted: Vec<(usize, f64)>,
    converged: bool,
    stable: bool,
}

struct Runs {
    /// [combinația][sensul]
    runs: Vec<Vec<Run>>,
    /// (α_cr minim, combinația)
    alpha: Option<(f64, usize)>,
}

/// Peste această valoare α_cr nu se mai caută
const ALPHA_CAP: f64 = 50.0;

/// Toate combinațiile la ordinul 2, împărțite pe firele de execuție disponibile.
fn second_order_runs(
    model: &Model,
    cases: &[LoadCase],
    combos: &[LoadCase],
    phi: f64,
    nonlinear: bool,
) -> Result<Runs, wc_frame3d::FrameError> {
    let so = SecondOrder::new(model, cases)?;
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    let work = |from: usize, list: &[LoadCase]| {
        let mut cache = Cache::default();
        let mut alpha: Option<(f64, usize)> = None;
        let mut out = Vec::with_capacity(list.len());
        for (k, c) in list.iter().enumerate() {
            let mut v = Vec::with_capacity(SWAYS.len());
            let sways = SWAYS.map(|s| [phi * s.0, phi * s.1]);
            for (q, st) in so
                .combinations(c, &sways, &mut cache)
                .into_iter()
                .enumerate()
            {
                // fără bare doar întinse, toate sensurile au practic aceleași eforturi axiale
                if q == 0 || nonlinear {
                    let cap = alpha.map_or(ALPHA_CAP, |a| a.0);
                    if let Some(a) = so.critical_factor(&st, cap) {
                        alpha = Some((a, from + k));
                    }
                }
                v.push(Run {
                    forces: st
                        .result
                        .bars
                        .iter()
                        .map(|b| {
                            b.stations
                                .iter()
                                .map(|s| [s.n, s.vy, s.vz, s.t, s.my, s.mz].map(|x| x as f32))
                                .collect()
                        })
                        .collect(),
                    reactions: st.result.reactions.iter().map(|r| r.f).collect(),
                    panels: st.result.panels,
                    lifted: st
                        .lifted
                        .iter()
                        .map(|&k| (k, st.result.displacements[model.supports[k].node][2]))
                        .collect(),
                    slack: st.slack,
                    converged: st.converged,
                    stable: st.stable,
                });
            }
            out.push(v);
        }
        (out, alpha)
    };
    let size = combos.len().div_ceil(threads).max(1);
    let parts: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = combos
            .chunks(size)
            .enumerate()
            .map(|(k, c)| {
                let work = &work;
                sc.spawn(move || work(k * size, c))
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut out = Runs {
        runs: Vec::with_capacity(combos.len()),
        alpha: None,
    };
    for (r, a) in parts {
        out.runs.extend(r);
        if let Some(a) = a {
            if out.alpha.is_none_or(|x| a.0 < x.0) {
                out.alpha = Some(a);
            }
        }
    }
    Ok(out)
}

/// Rezultatul cu 7 cifre semnificative: cu multe cazuri generate, transferul spre interfață
/// rămâne mic.
fn rounded(mut r: CaseResult) -> CaseResult {
    let f = |x: &mut f64| *x = (*x as f32).to_string().parse().unwrap_or(*x);
    for s in r.bars.iter_mut().flat_map(|b| b.stations.iter_mut()) {
        for x in [
            &mut s.n, &mut s.vy, &mut s.vz, &mut s.t, &mut s.my, &mut s.mz,
        ] {
            f(x);
        }
        s.u.iter_mut().chain(s.w.iter_mut()).for_each(f);
    }
    r
}

fn model_axes(model: &Model, b: usize) -> [[f64; 3]; 3] {
    wc_frame3d::bar_axes(model, b).unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
}

#[cfg(test)]
mod tests;
