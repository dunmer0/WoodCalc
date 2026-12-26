//! Pereți timberframe (structură ușoară din montanți, tălpi și plăci colaborante).
//!
//! Model simplificat, element cu element (NP 005-2022 5.3.1, SR EN 1995-1-1):
//! - **montanții** sunt articulați la ambele capete (pe tălpi): compresiune din încărcările de pe
//!   talpa superioară (șarpantă, ferme, planșee) și din greutatea peretelui, încovoiere din vântul
//!   perpendicular pe perete (CR 1-1-4 zonele A–E) și din excentricitatea încărcării; flambajul
//!   după axa tare pe toată înălțimea, după axa slabă blocat de placare (NP 005 5.3.1.4(76))
//!   sau, fără placare, între rigidizări (EC5 6.3.2);
//! - **talpa superioară**: grindă culcată între montanți, încărcată de căpriori / ferme (forță
//!   concentrată la mijloc dacă sunt rari, altfel uniform), plus strivirea sub / peste montant;
//! - **talpa inferioară**: compresiune perpendiculară pe fibre sub montanți (EC5 6.1.5,
//!   NP 005 5.3.1.4(77));
//! - **golurile**: buiandrug simplu rezemat pe montanții scurți (jack), cu strivirea pe reazem și
//!   săgeata; montanții scurți comprimați; montanții de lângă gol (king) preiau vântul de pe
//!   jumătate din gol;
//! - **diafragma** (șaiba peretelui) după EC5 9.2.4.2 metoda A: panourile pline dintre goluri,
//!   plăcile de lățime ≥ h/4, Fi,v,Rd = Ff,Rd · bi · ci / s, Ff,Rd majorat cu 1,2 pe marginile
//!   plăcii (9.2.4.2(5)), suma pe fețe (9.2.4.2(7)); forța de ancorare la capete Ft = Fv · h / b
//!   (9.23), compresiunea în montantul de capăt și ancorele tălpii inferioare (lunecare).
//!
//! Încărcările de pe talpa superioară se pot lua direct din calculul unei șarpante pe scaune
//! (reacțiunea căpriorilor pe cosoroabă) sau al unei ferme (reacțiunea pe reazem), pe acțiuni.
//! Vântul de pe acoperiș nu are aceleași direcții ca vântul pe pereți, așa că pentru montanți se
//! adaugă fiecărei ipoteze de vânt pe perete apăsarea maximă din vântul pe acoperiș (acoperitor),
//! iar pentru ancorarea la răsturnare ridicarea maximă.

pub mod base;
pub mod links;
pub mod vierendeel;

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action, ActionKind, Combination};
use wc_common::units::{in_m, in_mm, kn, kn_per_m, knm, m, mm};
use wc_common::{v, CheckResult};
use wc_connections::panel::{
    max_edge_spacing, panel_fastener_capacity, panel_fastener_design, panel_fastener_rules,
    sheet_ci, sheet_counts, PanelFastenerCapacity, Sheathing, EDGE_FASTENER_FACTOR,
    MAX_PANEL_SLENDERNESS,
};
use wc_connections::{check_joint, Fastener, JointMember, JointSpec, JointType};
use wc_ec5::sls::{
    check_deflection, udl_deflection, BeamScheme, DeflectionCategory, DeflectionInput,
};
use wc_ec5::{check_member, Bearing, DesignForces, MemberDesign, MemberReport, Stability};
use wc_loads::wall_wind::{facade_pressure, wall_wind, wall_wind_zones, WallZone, WallZoneWind};
use wc_loads::{SnowSite, WindSite};

/// Per-segment capacities, (kd, ki,q) pairs and Fv,Rd of the wall.
type SegCapacity = (Vec<f64>, Vec<(f64, f64)>, f64);
/// Governing racking combination: (util, name, Fv,Ed, Fv,Rd, Ff,Rd, segment caps, k factors).
type RackingBest = (f64, String, f64, f64, f64, Vec<f64>, Vec<(f64, f64)>);
use wc_materials::RectSection;

use crate::floor::{floor_reaction, floor_support_reaction, FloorInput};
use crate::joints::sill::{check_post_on_sill, SillResult};
use crate::joints::{cases_from_actions, JointActionForces, RoofJointResult};
pub use crate::roof::PostLine;
use crate::roof::{analyze_purlin_roof, post_line_loads, PurlinRoofInput};
use crate::truss::{analyze_truss, TrussInput};
use crate::wall::base::{base_reactions, BaseCtx, BaseRacking, WallBaseReactions};
use crate::wall::vierendeel::{analyze_vierendeel, VierendeelResult, VierendeelSpec};

use wc_common::GRAVITY;

/// Secțiunile elementelor peretelui. La montanți `b` e în planul peretelui, `h` pe grosimea
/// lui (încovoierea din vânt e după axa tare). La tălpi `b` e lățimea (grosimea peretelui),
/// `h` grosimea tălpii.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallMembers {
    pub stud: MemberDesign,
    pub top_plate: MemberDesign,
    pub bottom_plate: MemberDesign,
    pub lintel: MemberDesign,
}

/// Încărcare liniară pe talpa superioară [kN/m, pozitiv în jos] sau forță orizontală în
/// planul peretelui [kN], pe o acțiune.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallActionValue {
    pub action: usize,
    pub value: f64,
}

/// Un gol de ușă / fereastră.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallOpening {
    /// Poziția marginii din stânga, de la capătul peretelui [m]
    pub x: f64,
    /// Lățimea golului (lumina) [m]
    pub width: f64,
    /// Înălțimea golului, de la talpa inferioară la buiandrug [m]
    pub height: f64,
    /// Înălțimea parapetului (fereastră), de la talpa inferioară la marginea de jos a golului
    /// [m]; 0 = ușă. Montanții scurți merg tot de la talpă la buiandrug, deci calculul nu se
    /// schimbă: parapetul e doar geometrie (desen, 3D, breviar).
    #[serde(default)]
    pub sill: f64,
    /// Montanți întregi de fiecare parte (king)
    #[serde(default = "wc_common::defaults::one_usize")]
    pub king_studs: usize,
    /// Montanți scurți sub buiandrug, de fiecare parte (jack)
    #[serde(default = "wc_common::defaults::one_usize")]
    pub jack_studs: usize,
    /// Buiandrug din module (tălpi continue + montanți) calculat ca grindă Vierendeel în locul
    /// grinzii simple
    #[serde(default)]
    pub vierendeel: Option<VierendeelSpec>,
}

/// Buiandrugul Vierendeel al unui gol.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallVierendeel {
    pub name: String,
    pub result: VierendeelResult,
}

/// De unde vin încărcările de pe talpa superioară.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WallSide {
    #[default]
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WallSource {
    /// Șarpantă pe scaune: reacțiunea căpriorilor pe cosoroabă / talpa superioară
    Roof {
        roof: Box<PurlinRoofInput>,
        #[serde(default)]
        side: WallSide,
    },
    /// Fermă: reacțiunea pe reazem
    Truss {
        truss: Box<TrussInput>,
        #[serde(default)]
        side: WallSide,
    },
    /// Peretele de la etaj care reazemă pe acest perete (prin planșeu): reacțiunea de la baza
    /// lui (încărcările de pe el + greutatea proprie) și forța orizontală din planul lui
    Wall { wall: Box<WallInput> },
    /// Popii unei pene a șarpantei pe scaune care stau pe acest perete (peretele e sub pană):
    /// forța din popul cel mai încărcat, pe fiecare acțiune, ca încărcări concentrate pe talpa
    /// superioară la distanța dintre popi
    RoofPosts {
        roof: Box<PurlinRoofInput>,
        #[serde(default)]
        purlin: PostLine,
    },
}

/// O forță concentrată pe talpa superioară (ex. reazemul unei grinzi din planul clădirii),
/// preluată de un grup de montanți.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallPointLoad {
    pub name: String,
    /// Poziția de la capătul din stânga al peretelui [m]
    pub x: f64,
    /// Montanții de sub reazem (pe o față)
    #[serde(default = "wc_common::defaults::two_usize")]
    pub studs: usize,
    /// Forța pe acțiuni [kN], caracteristică
    pub values: Vec<WallActionValue>,
    /// Peretele de jos primește forța în punctul ei (în `point_loads` al lui): nu se mai pune și în
    /// încărcarea uniformă de la baza acestui perete
    #[serde(default)]
    pub carried: bool,
}

/// Rigla de bordaj prinsă cu șuruburi de montanți, pe care reazemă grinzile planșeului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorLedger {
    pub member: MemberDesign,
    pub fastener: Fastener,
    /// Tije în fiecare montant (grup de montanți)
    pub count: usize,
    /// Prinderea fiecărui panou de planșeu de riglă (tije în forfecare, în capul panoului)
    #[serde(default)]
    pub panel_fix: Option<LedgerPanelFix>,
}

/// Tijele dintre un panou de planșeu și rigla de bordaj: `per_row` sus și `per_row` jos.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LedgerPanelFix {
    pub fastener: Fastener,
    pub per_row: usize,
    /// Grosimea piesei de capăt a panoului, străpunsă de tijă [mm]
    #[serde(default = "fifty")]
    pub end_t: f64,
}

fn fifty() -> f64 {
    50.0
}

/// Legătura cu un planșeu din proiect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallFloor {
    pub floor: Box<FloorInput>,
    /// Reazemul planșeului care cade pe acest perete
    #[serde(default)]
    pub side: WallSide,
    /// Reazem intermediar al planșeului continuu (1 = primul reazem dintre deschideri, …):
    /// peretele interior pe care trece planșeul; are prioritate față de `side`
    #[serde(default)]
    pub support: Option<usize>,
    /// Prins la fața (interioară a) peretelui; altfel rezemat pe talpa superioară
    #[serde(default)]
    pub on_face: bool,
    #[serde(default)]
    pub ledger: Option<FloorLedger>,
}

impl WallFloor {
    /// Planșeul prins la fața peretelui (la un reazem intermediar planșeul trece peste perete)
    pub fn at_face(&self) -> bool {
        self.on_face && self.support.is_none()
    }
}

/// Placarea colaborantă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallSheathing {
    /// Fețe placate cu plăci structurale: 0, 1 sau 2 (aceeași placă pe ambele fețe)
    pub sides: usize,
    pub panel: Sheathing,
    /// Distanța dintre tije pe marginile plăcii [mm]
    pub spacing: f64,
    /// Lățimea unei plăci [m] (1,25 la OSB / placaj uzual)
    pub panel_width: f64,
    /// Placa de pe a doua față, dacă diferă de prima (`None` = aceeași placă)
    #[serde(default)]
    pub second: Option<SecondFace>,
    /// Tijele celor două fețe au module de lunecare apropiate: la plăci diferite se adaugă
    /// 75% din capacitatea fețe mai slabe, altfel 50% (EC5 9.2.4.2(7), metoda A)
    #[serde(default = "wc_common::defaults::yes")]
    pub similar_slip: bool,
}

/// A doua față a peretelui, cu altă placă / alte tije.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SecondFace {
    pub panel: Sheathing,
    /// Distanța dintre tije pe marginile plăcii [mm]
    pub spacing: f64,
}

/// Metoda simplificată pentru diafragma peretelui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RackingMethod {
    /// EC5 9.2.4.2: Fi,v,Rd = Ff,Rd·bi·ci/s, cu ×1,2 pe marginile plăcii
    #[default]
    A,
    /// EC5 9.2.4.3 (cu A1): Fi,v,Rd = Ff,Rd·bi/s0·kd·ki,q·ks·kn
    B,
}

/// Sistemul constructiv al peretelui.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WallFrame {
    /// Timberframe clasic: un rând de montanți, plăci colaborante pe fețe
    #[default]
    Single,
    /// Module prefabricate cu cadru dublu (față + spate, legate prin traverse), puse unul lângă
    /// altul (ex. panourile PAECO cu paie presate). La fiecare îmbinare dintre module sunt
    /// `studs_per_face` montanți pe fiecare față; interaxul montanților = lățimea modulului.
    /// Miezul și tencuiala nu se iau în calcul.
    Double {
        /// Grosimea panoului (de la fața exterioară a unui cadru la cealaltă) [mm]
        thickness: f64,
        /// Montanți pe o față la îmbinarea dintre două module (2 = dublați)
        #[serde(default = "wc_common::defaults::two_usize")]
        studs_per_face: usize,
    },
}

/// Diagonala de contravântuire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BracingMember {
    /// Diagonală de lemn: lucrează la întindere și la compresiune (o diagonală pe față)
    Timber { member: MemberDesign },
    /// Bandă metalică perforată, numai la întindere: câte o bandă pe fiecare direcție (în X)
    Strap { strap: wc_connections::joint::Strap },
}

/// Contravântuirea peretelui cu diagonale în panourile de capăt (în loc de plăci colaborante).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallBracing {
    pub member: BracingMember,
    /// Numărul de panouri contravântuite din perete
    pub panels: usize,
    /// Lățimea panoului contravântuit, între axele montanților [m]
    pub panel_width: f64,
    /// Fețe contravântuite pe fiecare panou (1 sau 2)
    #[serde(default = "wc_common::defaults::one_usize")]
    pub faces: usize,
    /// Diagonale pe înălțimea panoului, în zig-zag între rigle (1 = o diagonală pe toată
    /// înălțimea). Panoul lucrează ca o grindă cu zăbrele în consolă: montanții sunt tălpile.
    #[serde(default = "wc_common::defaults::one_usize")]
    pub bays: usize,
    /// Tijele de la fiecare capăt al diagonalei (șuruburi pentru lemn / cuie pentru bandă)
    pub fastener: Fastener,
    pub fastener_count: usize,
    /// Modulele sunt legate între ele (tije la fiecare îmbinare, pe ambele fețe): peretele
    /// lucrează ca o singură consolă, răsturnarea se preia de montanții de la capetele
    /// peretelui (brațul = lungimea peretelui), iar îmbinările dintre module duc lunecarea
    /// verticală F·h/L. Altfel fiecare panou contravântuit se răstoarnă singur (brațul = b).
    #[serde(default)]
    pub whole_wall: bool,
    /// Tijele de la îmbinarea dintre două module, pe fiecare față
    #[serde(default)]
    pub module_joint: Option<ModuleJoint>,
}

/// Prinderea a două module vecine: tije prin montantul unuia în montantul celuilalt, pe fiecare față.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ModuleJoint {
    pub fastener: Fastener,
    /// Distanța dintre tije pe înălțime [m]
    pub spacing: f64,
}

/// Rezultatul contravântuirii cu diagonale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BracingResult {
    /// Presiunea pe fațadă [kN/m²] și forța caracteristică din vânt [kN]
    pub facade_pressure: f64,
    pub facade_force: f64,
    pub wind_action: Option<usize>,
    /// Lungimea diagonalei [m] și unghiul față de orizontală [°]
    pub length: f64,
    pub angle_deg: f64,
    /// Diagonale active pe o direcție a forței
    pub active: usize,
    pub combination: String,
    /// Forța orizontală totală Fh,Ed și forța de calcul maximă într-o diagonală [kN]
    pub f_h_ed: f64,
    pub f_d_ed: f64,
    /// Forța verticală la montanții panoului contravântuit, pe o față: Fh·h/b [kN]
    pub f_vert_ed: f64,
    pub diagonal: Option<WallMemberResult>,
    pub max_utilization: f64,
}

/// Diafragma peretelui (șaiba) și ancorajele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallRacking {
    #[serde(default = "wc_common::defaults::yes")]
    pub enabled: bool,
    #[serde(default)]
    pub method: RackingMethod,
    /// Aria fațadei al cărei vânt îl preia peretele (vânt paralel cu peretele) [m²]; forța se
    /// calculează automat cu (cpe,D − cpe,E) din datele de vânt ale proiectului
    #[serde(default)]
    pub facade_area: f64,
    /// Forțe orizontale suplimentare la partea superioară, pe acțiuni [kN] (ex. seism, planșeu)
    #[serde(default)]
    pub forces: Vec<WallActionValue>,
    /// Forța seismică de calcul la partea de sus (din seismul global al clădirii) [kN]; intră ca
    /// acțiunile AE+ / AE− (combinația seismică CR 0)
    #[serde(default)]
    pub seismic_force: f64,
    /// Forța din vânt primită la partea de sus de la structura 3D [kN]; lucrează odată cu vântul pe
    /// fațadă (`forces` pe o acțiune de vânt ar fi un caz separat, exclusiv)
    #[serde(default)]
    pub wind_force: f64,
    /// Ancorele tălpii inferioare (bulon / tijă filetată în fundație) și distanța dintre ele [m]
    pub anchor: Fastener,
    pub anchor_spacing: f64,
    /// Ancorajul la răsturnare de la capetele panourilor (colțar / placă prinsă cu tije de
    /// montantul de capăt): tija, numărul de tije și grosimea plăcii [mm]
    pub hold_down: Fastener,
    pub hold_down_count: usize,
    pub hold_down_plate_t: f64,
    /// Contravântuire cu diagonale (în loc de plăci colaborante); `None` = diafragmă din plăci
    #[serde(default)]
    pub bracing: Option<WallBracing>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallInput {
    pub name: String,
    /// Înălțimea montanților (între tălpi) [m]
    pub height: f64,
    /// Lungimea peretelui [m]
    pub length: f64,
    /// Distanța dintre montanți (interax) [m]
    pub stud_spacing: f64,
    pub members: WallMembers,
    /// Pozițiile montanților curenți desenate în editor (marginea din stânga, de la capătul
    /// peretelui) [m]; `None` = la `stud_spacing` de la capătul din stânga. Montanții din dreptul
    /// golurilor se ignoră; distanța de calcul e cea mai mare distanță dintre doi montanți vecini.
    #[serde(default)]
    pub studs: Option<Vec<f64>>,
    /// Montanți la capetele panourilor (preiau compresiunea din răsturnare)
    #[serde(default = "wc_common::defaults::two_usize")]
    pub end_studs: usize,
    pub sheathing: WallSheathing,
    /// Sistemul constructiv (timberframe / module cu cadru dublu)
    #[serde(default)]
    pub frame: WallFrame,
    /// Distanța dintre rigidizările orizontale [m], pentru flambajul după axa slabă când peretele
    /// nu e placat; `None` = toată înălțimea
    #[serde(default)]
    pub nogging_spacing: Option<f64>,
    /// Module cu cadru dublu: șipcile care leagă fețele (montanții de la îmbinare lucrează
    /// împreună, ca grindă Vierendeel pe grosime); `None` = fețe independente
    #[serde(default)]
    pub face_links: Option<crate::wall::links::FaceLinks>,
    /// Greutatea peretelui (plăci, izolație, finisaje, fără montanți) [kN/m² de perete]
    #[serde(default)]
    pub dead_load: f64,
    /// Încărcări pe talpa superioară [kN/m], pe acțiuni
    #[serde(default)]
    pub top_loads: Vec<WallActionValue>,
    /// Excentricitatea încărcării de pe talpa superioară față de axa montantului [mm]
    /// (pozitiv = spre interior, în același sens cu presiunea vântului)
    #[serde(default)]
    pub eccentricity: f64,
    /// Distanța dintre căpriorii / fermele / grinzile care reazemă pe talpa superioară [m];
    /// `None` = încărcare continuă (sau preluată din sursă)
    #[serde(default)]
    pub load_spacing: Option<f64>,
    #[serde(default)]
    pub source: Option<WallSource>,
    /// Planșeul care reazemă pe perete sau e prins la fața lui
    #[serde(default)]
    pub floor: Option<WallFloor>,
    /// Alte planșee care reazemă pe talpa superioară (ex. peretele interior dintre două camere,
    /// din planul clădirii); se iau mereu pe talpa superioară, fără riglă de bordaj
    #[serde(default)]
    pub floors: Vec<WallFloor>,
    /// Forțe concentrate pe talpa superioară (reazemele grinzilor)
    #[serde(default)]
    pub point_loads: Vec<WallPointLoad>,
    /// Vântul pe perete din datele proiectului (CR 1-1-4, zonele A–E)
    #[serde(default = "wc_common::defaults::yes")]
    pub auto_wind: bool,
    /// Zona de vânt; `None` = toate zonele, ca ipoteze exclusive (montantul acoperă orice poziție)
    #[serde(default)]
    pub wind_zone: Option<WallZone>,
    #[serde(default)]
    pub openings: Vec<WallOpening>,
    pub racking: WallRacking,
    #[serde(default = "lintel_sls")]
    pub lintel_sls: DeflectionCategory,
    /// Talpa superioară din câte straturi (1 sau 2), neîncleiate: fiecare preia 1/n din eforturi
    #[serde(default = "wc_common::defaults::one_usize")]
    pub top_plate_layers: usize,
    /// Căpriorii / fermele / grinzile reazemă direct deasupra montanților: talpa superioară nu se
    /// încovoaie
    #[serde(default)]
    pub loads_over_studs: bool,
    pub actions: Vec<Action>,
    #[serde(default)]
    pub snow: Option<SnowSite>,
    #[serde(default)]
    pub wind: Option<WindSite>,
}

fn lintel_sls() -> DeflectionCategory {
    DeflectionCategory::FloorPlasterFinish
}

/// Încărcările peretelui pe o acțiune.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct WallActionLoad {
    /// Pe talpa superioară, pentru montanți [kN/m, pozitiv în jos]
    pub q_top: f64,
    /// Ca `q_top`, dar cu ridicarea din vântul pe acoperiș, pentru ancorarea la răsturnare
    pub q_top_uplift: f64,
    /// Vântul net pe perete [kN/m², pozitiv = presiune]
    pub w: f64,
    /// Forța orizontală în planul peretelui [kN]
    pub h: f64,
    /// Încărcarea planșeului prins la fața interioară a peretelui (nu pe talpa superioară)
    /// [kN/m, pozitiv în jos]: merge doar pe fața interioară, cu excentricitate
    #[serde(default)]
    pub q_face: f64,
    /// Forță orizontală suplimentară, doar pentru răsturnare: forța din peretele de sus are
    /// brațul mai mare (h_sus / h din ea) [kN]
    #[serde(default)]
    pub h_ot: f64,
}

/// Rezumatul încărcărilor venite din șarpantă / fermă.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallSourceSummary {
    pub label: String,
    /// Distanța dintre căpriori / ferme [m]
    pub spacing: f64,
    /// (acțiunea din perete, q [kN/m]) pentru acțiunile fără vânt
    pub loads: Vec<(usize, f64)>,
    /// Apăsarea maximă și ridicarea maximă din vântul pe acoperiș [kN/m]
    pub wind_down: f64,
    pub wind_up: f64,
    /// Împingerea maximă caracteristică pe perete (căpriori articulați la coamă) [kN/m];
    /// se preia de planșeu / centură, nu de montanți
    pub thrust: f64,
    /// Forța maximă din vânt în planul peretelui de sus, adăugată la „W ∥ perete” [kN]
    #[serde(default)]
    pub wind_h: f64,
}

/// Vântul pe o zonă și acțiunea creată pentru ea.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallWindCase {
    pub wind: WallZoneWind,
    pub action: usize,
}

/// Rezultatul unei bare a peretelui (înfășurătoarea combinațiilor SLU).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallMemberResult {
    pub name: String,
    pub description: String,
    pub combination: String,
    /// Înălțimea / abscisa stației determinante [m]
    pub x: f64,
    pub forces: DesignForces,
    pub report: MemberReport,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallBearing {
    pub name: String,
    pub result: SillResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LintelResult {
    pub name: String,
    /// Deschiderea de calcul (între axele reazemelor) [m]
    pub span: f64,
    /// Încărcarea pe buiandrug pe acțiuni [kN/m]
    pub q_per_action: Vec<f64>,
    pub uls: WallMemberResult,
    pub bearing: WallMemberResult,
    pub sls: Vec<CheckResult>,
    pub max_utilization: f64,
}

/// O placă din diafragmă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RackingPanel {
    /// Lățimea plăcii bi [m]
    pub b: f64,
    /// ci (9.22)
    pub c: f64,
    /// Placa contribuie (bi ≥ h/4, 9.2.4.2(2))
    pub counts: bool,
}

/// Un panou plin între goluri (sau între capete și goluri).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackingSegment {
    pub x1: f64,
    pub x2: f64,
    pub panels: Vec<RackingPanel>,
    /// Σ bi·ci pe o față [m]
    pub sum_bc: f64,
    /// Fracțiunea din forța totală preluată de panou
    pub share: f64,
    /// Forțele de calcul maxime: lunecare [kN], ancorare la capăt (întindere netă, după
    /// greutatea favorabilă) [kN]
    pub f_v_ed: f64,
    pub f_t_ed: f64,
    /// Capacitatea panoului în combinația determinantă [kN] (toate fețele)
    #[serde(default)]
    pub f_v_rd: f64,
    /// Metoda B: kd și ki,q în combinația determinantă
    #[serde(default)]
    pub k_d: Option<f64>,
    #[serde(default)]
    pub k_iq: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RackingResult {
    /// Presiunea pe fațadă γIw·qp·(cpe,D − cpe,E) [kN/m²] și forța caracteristică [kN]
    pub facade_pressure: f64,
    pub facade_force: f64,
    /// Acțiunea de vânt creată pentru diafragmă (dacă există)
    pub wind_action: Option<usize>,
    pub method: RackingMethod,
    pub fastener: PanelFastenerCapacity,
    /// Tija de pe a doua față, dacă placa diferă
    #[serde(default)]
    pub fastener2: Option<PanelFastenerCapacity>,
    /// Metoda B: s0 = 9,7·d/ρk [m] și ks (pe prima față)
    #[serde(default)]
    pub s0: Option<f64>,
    #[serde(default)]
    pub k_s: Option<f64>,
    pub segments: Vec<RackingSegment>,
    pub combination: String,
    /// Ff,Rd pe prima față [kN] (la metoda A cu majorarea 1,2), Fv,Ed și Fv,Rd [kN]
    pub f_f_rd: f64,
    pub f_v_ed: f64,
    pub f_v_rd: f64,
    pub checks: Vec<CheckResult>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallAnalysis {
    pub actions: Vec<Action>,
    pub combinations: Vec<Combination>,
    pub loads: Vec<WallActionLoad>,
    pub source: Option<WallSourceSummary>,
    pub wind: Vec<WallWindCase>,
    /// Distanța efectivă dintre încărcările concentrate pe talpa superioară [m]
    pub load_spacing: Option<f64>,
    pub members: Vec<WallMemberResult>,
    /// Montanții legați între fețe (cadru dublu cu șipci)
    #[serde(default)]
    pub linked_studs: Option<crate::wall::links::LinkedStuds>,
    pub bearings: Vec<WallBearing>,
    pub lintels: Vec<LintelResult>,
    #[serde(default)]
    pub vierendeels: Vec<WallVierendeel>,
    pub racking: Option<RackingResult>,
    #[serde(default)]
    pub bracing: Option<BracingResult>,
    pub joints: Vec<RoofJointResult>,
    /// Reguli de alcătuire (NP 005, EC5 9.2.4.2 / 10.8.2)
    pub rules: Vec<CheckResult>,
    /// Reacțiunile la baza peretelui, pentru fundație
    #[serde(default)]
    pub base: WallBaseReactions,
    pub notes: Vec<String>,
    pub max_utilization: f64,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum WallError {
    Geometry(String),
    Source(String),
}

impl std::fmt::Display for WallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WallError::Geometry(s) => write!(f, "{s}"),
            WallError::Source(s) => write!(f, "încărcările din acoperiș: {s}"),
        }
    }
}

impl std::error::Error for WallError {}

// ---------------------------------------------------------------------------------------------
// Încărcările de la acoperiș
// ---------------------------------------------------------------------------------------------

/// Reacțiunile acoperișului pe perete: acțiunile sursei și q [kN/m] pe fiecare, plus distanța
/// dintre căpriori / ferme și împingerea pe acțiuni.
struct SourceLoads {
    label: String,
    actions: Vec<Action>,
    q: Vec<f64>,
    h: Vec<f64>,
    spacing: f64,
    /// Forța orizontală în planul peretelui de sus, pe acțiuni [kN] (doar la `WallSource::Wall`)
    racking: Vec<f64>,
    /// Înălțimea peretelui de sus [m]: brațul suplimentar al forței `racking`
    lever: f64,
}

fn source_loads(src: &WallSource, wall_length: f64) -> Result<SourceLoads, WallError> {
    match src {
        WallSource::RoofPosts { roof, purlin } => {
            let pl = post_line_loads(roof, *purlin, wall_length).map_err(WallError::Source)?;
            let (actions, p, a) = (pl.actions, pl.p, pl.spacing);
            Ok(SourceLoads {
                label: pl.label,
                actions,
                q: p.iter().map(|v| v / a).collect(),
                h: Vec::new(),
                spacing: a,
                racking: Vec::new(),
                lever: 0.0,
            })
        }
        WallSource::Roof { roof, side } => {
            let r = analyze_purlin_roof(roof).map_err(|e| WallError::Source(e.to_string()))?;
            let right = *side == WallSide::Right && r.wall_plates.len() > 1;
            let plate = r
                .wall_plates
                .get(if right { 1 } else { 0 })
                .ok_or_else(|| WallError::Source("șarpanta nu are cosoroabe calculate".into()))?;
            let actions = if right {
                r.rafter_right
                    .as_ref()
                    .map(|a| a.actions.clone())
                    .unwrap_or_else(|| r.rafter.actions.clone())
            } else {
                r.rafter.actions.clone()
            };
            // la panouri PAECO reacțiunile sunt pe căpriorul unei fețe (fâșie de jumătate de modul)
            let s = roof.geometry.rafter_spacing
                / if roof.panel.as_ref().is_some_and(|p| p.girder.is_none()) {
                    2.0
                } else {
                    1.0
                };
            Ok(SourceLoads {
                label: format!("{} · {}", roof.name, plate.name.to_lowercase()),
                actions,
                q: plate.v_per_action.iter().map(|v| v / s).collect(),
                h: plate.h_per_action.iter().map(|h| h / s).collect(),
                spacing: s,
                racking: Vec::new(),
                lever: 0.0,
            })
        }
        WallSource::Truss { truss, side } => {
            let r = analyze_truss(truss).map_err(|e| WallError::Source(e.to_string()))?;
            // reazemul de la capăt: primul (stânga) sau ultimul (dreapta)
            let k = if *side == WallSide::Right {
                r.layout.supports.len() - 1
            } else {
                0
            };
            let s = truss.spacing;
            Ok(SourceLoads {
                label: format!(
                    "{} · reazemul din {}",
                    truss.name,
                    if k == 0 { "stânga" } else { "dreapta" }
                ),
                actions: r.actions.clone(),
                q: r.action_reactions.iter().map(|x| x[k][1] / s).collect(),
                h: r.action_reactions
                    .iter()
                    .map(|x| x[k][0].abs() / s)
                    .collect(),
                spacing: s,
                racking: Vec::new(),
                lever: 0.0,
            })
        }
        WallSource::Wall { wall } => {
            let (r, q) = base_loads(wall)?;
            Ok(SourceLoads {
                label: format!("peretele de sus „{}”", wall.name),
                actions: r.actions.clone(),
                q,
                h: Vec::new(),
                // modulele etajului cad peste cele de jos: încărcare continuă pe talpă (distanța
                // dintre încărcări se poate da manual dacă montanții nu se suprapun)
                spacing: 0.0,
                racking: r.loads.iter().map(|l| l.h).collect(),
                lever: wall.height,
            })
        }
    }
}

/// Reacțiunile șarpantei pe un metru de streașină, stânga și dreapta: (acțiunea, q [kN/m]).
pub(crate) fn roof_eaves(roof: &PurlinRoofInput) -> Result<[Vec<(Action, f64)>; 2], WallError> {
    let side = |side: WallSide| {
        let sl = source_loads(
            &WallSource::Roof {
                roof: Box::new(roof.clone()),
                side,
            },
            1.0,
        )?;
        Ok(sl.actions.into_iter().zip(sl.q).collect())
    };
    Ok([side(WallSide::Left)?, side(WallSide::Right)?])
}

/// Greutatea proprie a peretelui uniformizată pe lungime [kN/m]: umplutura, montanții tuturor
/// fețelor, tălpile.
pub fn self_weight_line(wall: &WallInput) -> f64 {
    let (per_pos, faces) = match wall.frame {
        WallFrame::Single => (1.0, 1.0),
        WallFrame::Double { studs_per_face, .. } => (2.0 * studs_per_face.max(1) as f64, 2.0),
    };
    let layers = wall.top_plate_layers.clamp(1, 3) as f64;
    wall.dead_load * wall.height
        + wall.members.stud.weight_per_m() * wall.height * per_pos / wall.stud_spacing
        + faces
            * (wall.members.top_plate.weight_per_m() * layers
                + wall.members.bottom_plate.weight_per_m())
}

/// Încărcarea liniară verticală de la baza unui perete, pe acțiuni [kN/m]: tot ce e pe talpa lui
/// superioară plus greutatea proprie (umplutura, montanții tuturor fețelor, tălpile), uniformizată
/// pe lungime (și forțele concentrate, dacă nu coboară punctual, `carried`). Întoarce și analiza
/// peretelui (acțiunile și forța orizontală din planul lui).
pub fn base_loads(wall: &WallInput) -> Result<(WallAnalysis, Vec<f64>), WallError> {
    let r = analyze_wall(wall).map_err(|e| WallError::Source(e.to_string()))?;
    let g_self = self_weight_line(wall);
    let g = r.actions.iter().position(|a| a.kind.is_permanent());
    let q = r
        .loads
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let points: f64 = wall
                .point_loads
                .iter()
                .zip(&r.base.points)
                .filter(|(p, _)| !p.carried)
                .filter_map(|(_, b)| b.values.get(k))
                .sum();
            l.q_top + points / wall.length + if Some(k) == g { g_self } else { 0.0 }
        })
        .collect();
    Ok((r, q))
}

// ---------------------------------------------------------------------------------------------
// Bare
// ---------------------------------------------------------------------------------------------

/// Înfășurătoarea SLU a unei bare cu eforturile caracteristice pe acțiuni în mai multe stații.
pub(crate) fn envelope(
    name: String,
    description: String,
    member: &MemberDesign,
    combos: &[Combination],
    stations: &[(f64, Vec<DesignForces>)],
) -> WallMemberResult {
    let mut best: Option<WallMemberResult> = None;
    for c in combos {
        for (x, per_action) in stations {
            let f = per_action
                .iter()
                .zip(&c.factors)
                .fold(DesignForces::default(), |acc, (e, k)| {
                    acc.add(&e.scaled(*k))
                });
            let report = check_member(member, &f, c.duration);
            if best
                .as_ref()
                .is_none_or(|b| report.max_utilization > b.max_utilization)
            {
                best = Some(WallMemberResult {
                    name: name.clone(),
                    description: description.clone(),
                    combination: c.name.clone(),
                    x: *x,
                    forces: f,
                    max_utilization: report.max_utilization,
                    report,
                });
            }
        }
    }
    best.unwrap_or_else(|| {
        let report = check_member(
            member,
            &DesignForces::default(),
            wc_common::LoadDuration::Permanent,
        );
        WallMemberResult {
            name,
            description,
            combination: String::new(),
            x: 0.0,
            forces: DesignForces::default(),
            max_utilization: report.max_utilization,
            report,
        }
    })
}

/// Date pentru un montant: compresiunea la capătul de sus și vântul, pe acțiuni.
struct StudLoads<'a> {
    /// Compresiunea la partea superioară [kN, pozitiv = compresiune]
    n_top: &'a [f64],
    /// Încărcarea din vânt pe montant [kN/m, cu semn]
    q_wind: &'a [f64],
    /// Greutatea peretelui pe montant [kN/m de înălțime] pe acțiunea permanentă
    self_weight: Option<(usize, f64)>,
    /// Excentricitatea încărcării de sus [m]
    e: f64,
    /// Încărcarea prinsă la fața montantului (planșeu pe riglă de bordaj): N pe acțiuni [kN] și
    /// excentricitatea ei [m]
    face: Option<(&'a [f64], f64)>,
}

/// Eforturile caracteristice ale unui montant articulat la capete, de înălțime `h`, în 11 stații
/// (x de jos în sus): N(x) = −(Ntop + g·(h − x)), M(x) = q·x·(h − x)/2 + Ntop·e·x/h.
fn stud_stations(h: f64, l: &StudLoads) -> Vec<(f64, Vec<DesignForces>)> {
    let na = l.n_top.len();
    (0..=10)
        .map(|k| {
            let x = h * k as f64 / 10.0;
            let per: Vec<DesignForces> = (0..na)
                .map(|a| {
                    let (nf, ef) = l.face.map_or((0.0, 0.0), |(f, e)| (f[a], e));
                    let mut n = l.n_top[a] + nf;
                    if let Some((g, w)) = l.self_weight {
                        if g == a {
                            n += w * (h - x);
                        }
                    }
                    let q = l.q_wind[a];
                    let m_w = q * x * (h - x) / 2.0;
                    let v_w = q * (h / 2.0 - x);
                    let m_e = (l.n_top[a] * l.e + nf * ef) * x / h;
                    let v_e = (l.n_top[a] * l.e + nf * ef) / h;
                    DesignForces {
                        n: kn(-n),
                        m_y: knm(m_w + m_e),
                        v_z: kn(v_w + v_e),
                        ..Default::default()
                    }
                })
                .collect();
            (x, per)
        })
        .collect()
}

fn with_stability(member: &MemberDesign, l_y: f64, l_z: Option<f64>) -> MemberDesign {
    let mut m2 = member.clone();
    m2.stability = Stability {
        l_ef_y: Some(m(l_y)),
        l_ef_z: l_z.map(m),
        l_ef_ltb: None,
        ..Default::default()
    };
    m2.bearing = None;
    m2
}

/// Datele comune pentru ancorajele peretelui (diafragmă din plăci sau diagonale).
struct AnchorCtx<'a> {
    inp: &'a WallInput,
    st: &'a MemberDesign,
    bp: &'a MemberDesign,
    h: f64,
    e: f64,
    g_idx: usize,
    wall_g: f64,
    end_trib: f64,
    faces_n: f64,
    loads: &'a [WallActionLoad],
    actions: &'a [Action],
    combos: &'a [Combination],
}

/// Montantul de capăt (compresiunea din răsturnare), talpa sub el, ancorele tălpii inferioare
/// și ancorajul la răsturnare. `n_end` / `t_end`: compresiunea / întinderea netă la capăt pe
/// acțiuni [kN]; `per_anchor_h`: fracțiunea din forța orizontală pe o ancoră.
#[allow(clippy::too_many_arguments)]
fn anchorage(
    c: &AnchorCtx,
    n_end: &[f64],
    t_end: &[f64],
    per_anchor_h: f64,
    members: &mut Vec<WallMemberResult>,
    bearings: &mut Vec<WallBearing>,
    joints: &mut Vec<RoofJointResult>,
) {
    let AnchorCtx {
        inp,
        st,
        bp,
        h,
        e,
        g_idx,
        wall_g,
        end_trib,
        faces_n,
        loads,
        actions,
        combos,
    } = *c;
    // montantul de capăt: compresiunea din răsturnare + vânt pe s/2
    let end = st.widened(inp.end_studs);
    members.push(envelope(
        "Montant de capăt de panou".into(),
        format!(
            "{} bucăți; compresiune din răsturnare Fc = Fv·h/b (9.23) + încărcarea pe s/2, vânt pe s/2",
            inp.end_studs.max(1)
        ),
        &with_stability(&end, h, None),
        combos,
        &stud_stations(
            h,
            &StudLoads {
                n_top: n_end,
                q_wind: &loads.iter().map(|l| l.w * end_trib / faces_n).collect::<Vec<_>>(),
                self_weight: Some((g_idx, wall_g / 2.0)),
                e,
                face: None,
            },
        ),
    ));
    bearings.push(WallBearing {
        name: "Talpă inferioară sub montantul de capăt".into(),
        result: check_post_on_sill(
            bp,
            RectSection::new(st.section.h, st.section.b * inp.end_studs.max(1) as f64),
            actions,
            &n_end
                .iter()
                .enumerate()
                .map(|(a, n)| -(n + if a == g_idx { wall_g / 2.0 * h } else { 0.0 }))
                .collect::<Vec<_>>(),
            true,
        ),
    });

    // ancorele tălpii inferioare: lunecare (în lungul fibrelor) și vântul ⊥ perete
    let forces: Vec<JointActionForces> = loads
        .iter()
        .map(|l| JointActionForces {
            n: l.h.abs() * per_anchor_h,
            v: l.w.abs() * h / 2.0 * inp.racking.anchor_spacing,
            m: 0.0,
            f_ax: 0.0,
        })
        .collect();
    let spec = JointSpec {
        joint: JointType::SteelSingle {
            plate_t: inp.racking.anchor.d,
        },
        fastener: inp.racking.anchor,
        member1: JointMember {
            material: bp.material,
            t: in_mm(bp.section.h),
            h: in_mm(bp.section.b),
        },
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows: 1,
        per_row: 1,
        a1: 0.0,
        a2: 0.0,
        a3: 1000.0,
        service_class: bp.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
    };
    let mut report = check_joint(&spec, &cases_from_actions(actions, &forces));
    report.notes.push(
        "Ancorarea tijei în fundație (SR EN 1992-4) nu se verifică aici; betonul e tratat ca placă groasă."
            .into(),
    );
    joints.push(RoofJointResult {
        name: "Ancoră talpă inferioară".into(),
        description: format!(
            "lunecarea panoului (în lungul tălpii) și reacțiunea vântului ⊥ perete, câte o ancoră la {:.2} m",
            inp.racking.anchor_spacing
        ),
        spec,
        report,
    });

    // ancorajul la răsturnare: placă de oțel prinsă cu tije de montantul de capăt
    let hd_forces: Vec<JointActionForces> = t_end
        .iter()
        .map(|t| JointActionForces {
            n: *t,
            ..Default::default()
        })
        .collect();
    let n_hd = inp.racking.hold_down_count.max(1);
    let hd = inp.racking.hold_down;
    // două rânduri pe lățimea montantului, tijele în lungul fibrelor
    let rows = n_hd.min(2);
    let per_row = n_hd.div_ceil(rows);
    let min = wc_connections::spacing::min_spacing(
        &hd,
        wc_common::units::in_kg_m3(st.material.props().rho_k),
        0.0,
        true,
    );
    let spec = JointSpec {
        joint: JointType::SteelSingle {
            plate_t: inp.racking.hold_down_plate_t,
        },
        fastener: hd,
        member1: JointMember {
            material: st.material,
            t: in_mm(st.section.b) * inp.end_studs.max(1) as f64,
            h: in_mm(st.section.h),
        },
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows,
        per_row,
        a1: min.a1,
        a2: min.a2.max(in_mm(st.section.h) / 3.0),
        a3: min.a3_t,
        service_class: st.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
    };
    let mut cases = cases_from_actions(actions, &hd_forces);
    cases.retain(|c| c.n > 0.0);
    let report = check_joint(&spec, &cases);
    joints.push(RoofJointResult {
        name: "Ancoraj la răsturnare".into(),
        description: format!(
            "placă de oțel {:.0} mm cu {n_hd} tije în montantul de capăt, întindere netă Ft − G (γG = 1,0 în combinațiile cu G favorabil)",
            inp.racking.hold_down_plate_t
        ),
        spec,
        report,
    });
}

// ---------------------------------------------------------------------------------------------
// Calculul peretelui
// ---------------------------------------------------------------------------------------------

/// Distanța de calcul dintre montanți: interaxul dat sau, cu montanți desenați, cea mai mare
/// distanță dintre doi montanți vecini (golurile întrerup șirul: montanții de lângă gol se
/// calculează separat).
pub fn effective_spacing(inp: &WallInput) -> f64 {
    let Some(st) = &inp.studs else {
        return inp.stud_spacing;
    };
    let mut xs: Vec<f64> = st
        .iter()
        .copied()
        .filter(|x| x.is_finite() && *x >= -1e-9 && *x <= inp.length + 1e-9)
        .collect();
    xs.sort_by(|a, b| a.total_cmp(b));
    let blocked = |a: f64, b: f64| inp.openings.iter().any(|o| a < o.x + o.width && b > o.x);
    let gap = xs
        .windows(2)
        .filter(|w| !blocked(w[0], w[1]))
        .map(|w| w[1] - w[0])
        .fold(0.0, f64::max);
    if gap > 0.0 {
        gap
    } else {
        inp.stud_spacing
    }
}

/// Încărcarea uniformă care dă pe grinda simplu rezemată cel puțin momentul maxim și reacțiunea
/// cea mai mare din forțele concentrate (x, P).
fn equivalent_udl(points: &[(f64, f64)], span: f64) -> f64 {
    let total: f64 = points.iter().map(|p| p.1).sum();
    let right: f64 = points.iter().map(|(x, p)| p * x / span).sum();
    let left = total - right;
    let moment = points
        .iter()
        .map(|(x, _)| {
            let m = points
                .iter()
                .filter(|q| q.0 < *x)
                .map(|(y, p)| p * (x - y))
                .sum::<f64>();
            (left * x - m).abs()
        })
        .fold(0.0, f64::max);
    let q = (8.0 * moment / (span * span)).max(2.0 * left.abs().max(right.abs()) / span);
    q * if total < 0.0 { -1.0 } else { 1.0 }
}

pub fn analyze_wall(inp: &WallInput) -> Result<WallAnalysis, WallError> {
    let h = inp.height;
    let s = effective_spacing(inp);
    let len = inp.length;
    let geo = |msg: &str| Err(WallError::Geometry(msg.into()));
    if [h, len, s].iter().any(|x| x.is_nan() || *x <= 0.0) {
        return geo("înălțimea, lungimea și distanța dintre montanți trebuie să fie pozitive");
    }
    for (k, o) in inp.openings.iter().enumerate() {
        if o.width <= 0.0 || o.height <= 0.0 || o.x < 0.0 || o.x + o.width > len + 1e-9 {
            return Err(WallError::Geometry(format!(
                "golul {} iese din perete sau are dimensiuni nule",
                k + 1
            )));
        }
        if o.height >= h {
            return Err(WallError::Geometry(format!(
                "golul {} e mai înalt decât montanții",
                k + 1
            )));
        }
        if o.sill.is_nan() || o.sill < 0.0 || o.sill >= o.height - 0.05 {
            return Err(WallError::Geometry(format!(
                "parapetul golului {} trebuie să fie între 0 și înălțimea golului",
                k + 1
            )));
        }
    }
    let mut notes = Vec::new();

    // ---------------- acțiunile ----------------
    let mut actions = inp.actions.clone();
    let mut loads = vec![WallActionLoad::default(); actions.len()];
    for l in &inp.top_loads {
        if let Some(x) = loads.get_mut(l.action) {
            x.q_top += l.value;
            x.q_top_uplift += l.value;
        }
    }
    let g_idx = match actions.iter().position(|a| a.kind.is_permanent()) {
        Some(i) => i,
        None => {
            actions.push(Action::new("G", ActionKind::Permanent));
            loads.push(WallActionLoad::default());
            actions.len() - 1
        }
    };
    let wind_group = actions
        .iter()
        .find(|a| a.kind == ActionKind::Wind)
        .and_then(|a| a.exclusive_group.clone())
        .unwrap_or_else(|| "vânt".into());

    // sursa: șarpantă / fermă
    let mut source = None;
    let mut src_wind_down = 0.0_f64;
    let mut src_wind_up = 0.0_f64;
    let mut src_spacing = None;
    let mut src_wind_h = 0.0_f64;
    let mut src_lever = 0.0_f64;
    if let Some(src) = &inp.source {
        let sl = source_loads(src, inp.length)?;
        src_lever = sl.lever / h;
        let mut mapped = Vec::new();
        let mut thrust = 0.0_f64;
        for (k, a) in sl.actions.iter().enumerate() {
            let q = sl.q.get(k).copied().unwrap_or(0.0);
            let hr = sl.racking.get(k).copied().unwrap_or(0.0);
            thrust = thrust.max(sl.h.get(k).copied().unwrap_or(0.0));
            if a.kind == ActionKind::Wind {
                src_wind_down = src_wind_down.max(q);
                src_wind_up = src_wind_up.min(q);
                src_wind_h = src_wind_h.max(hr.abs());
                continue;
            }
            if q.abs() < 1e-12 && hr.abs() < 1e-12 {
                continue;
            }
            let idx = match actions
                .iter()
                .position(|x| x.name == a.name && x.kind == a.kind)
            {
                Some(i) => i,
                None => {
                    actions.push(a.clone());
                    loads.push(WallActionLoad::default());
                    actions.len() - 1
                }
            };
            loads[idx].q_top += q;
            loads[idx].q_top_uplift += q;
            if inp.racking.enabled {
                loads[idx].h += hr;
                loads[idx].h_ot += hr * sl.lever / h;
            }
            mapped.push((idx, q));
        }
        src_spacing = (sl.spacing > 0.0).then_some(sl.spacing);
        source = Some(WallSourceSummary {
            label: sl.label,
            spacing: sl.spacing,
            loads: mapped,
            wind_down: src_wind_down,
            wind_up: src_wind_up,
            thrust,
            wind_h: if inp.racking.enabled { src_wind_h } else { 0.0 },
        });
        if matches!(src, WallSource::Wall { .. }) {
            notes.push(
                "Peretele de sus se descarcă uniform pe lungime (încărcările lui + greutatea \
                 proprie), ca încărcare continuă pe talpa superioară (montanții etajului cad \
                 peste cei de jos); altfel dați distanța dintre încărcări. Forța orizontală din planul lui se adaugă \
                 la partea superioară a acestui perete; la răsturnare ea lucrează cu brațul \
                 h_jos + h_sus (ancorajul peretelui de sus se verifică la peretele de sus). \
                 Planșeul intermediar se introduce ca încărcare pe talpa superioară."
                    .into(),
            );
            if !inp.racking.enabled && src_wind_h > 0.0 {
                notes.push(
                    "Peretele de sus are forță orizontală în plan, dar acest perete nu e marcat \
                     ca preluând forțe orizontale."
                        .into(),
                );
            }
        }
        if thrust > 1e-6 {
            notes.push(format!(
                "Împingerea acoperișului ({thrust:.2} kN/m caracteristic, pe acțiunea maximă) se \
                 preia de planșeu / centură la partea superioară a peretelui, nu de montanți."
            ));
        }
    }
    // planșeul: reacțiunea pe acțiuni, pe talpa superioară sau la fața peretelui
    let mut floor_label: Option<String> = None;
    let mut extra_labels: Vec<String> = Vec::new();
    for (k, fl) in inp.floor.iter().chain(inp.floors.iter()).enumerate() {
        let primary = k == 0 && inp.floor.is_some();
        let rs = match fl.support {
            Some(i) if i >= 1 && i < fl.floor.spans.len() => floor_support_reaction(&fl.floor, i),
            Some(i) => {
                return Err(WallError::Source(format!(
                    "planșeul are {} deschideri, nu are reazemul intermediar {i}",
                    fl.floor.spans.len()
                )))
            }
            None => floor_reaction(&fl.floor, fl.side == WallSide::Right),
        }
        .map_err(|e| WallError::Source(format!("planșeul: {e}")))?;
        for (a, q) in rs {
            if q.abs() < 1e-12 {
                continue;
            }
            let idx = match actions
                .iter()
                .position(|x| x.name == a.name && x.kind == a.kind)
            {
                Some(i) => i,
                None => {
                    actions.push(a.clone());
                    loads.push(WallActionLoad::default());
                    actions.len() - 1
                }
            };
            if primary && fl.at_face() {
                loads[idx].q_face += q;
            } else {
                loads[idx].q_top += q;
                loads[idx].q_top_uplift += q;
            }
        }
        if primary {
            floor_label = Some(fl.floor.name.clone());
        } else {
            extra_labels.push(fl.floor.name.clone());
        }
    }
    let load_spacing = inp.load_spacing.or(src_spacing);

    // vântul pe perete: o acțiune pe zonă, în grupul exclusiv al vântului
    let mut wind_cases = Vec::new();
    if inp.auto_wind {
        if let Some(site) = &inp.wind {
            let area = h * s;
            let zones: Vec<WallZoneWind> = match inp.wind_zone {
                Some(z) => {
                    let r = wc_loads::wall_wind::wall_h_over_d(site);
                    vec![r
                        .iter()
                        .map(|&r| wall_wind(site, z, r, area))
                        .max_by(|a, b| a.w.abs().total_cmp(&b.w.abs()))
                        .expect("h/d")]
                }
                None => wall_wind_zones(site, area),
            };
            for w in zones {
                actions.push(
                    Action::new(&format!("W perete {:?}", w.zone), ActionKind::Wind)
                        .in_group(&wind_group),
                );
                loads.push(WallActionLoad {
                    q_top: src_wind_down,
                    q_top_uplift: src_wind_up,
                    w: w.w,
                    h: 0.0,
                    h_ot: 0.0,
                    q_face: 0.0,
                });
                wind_cases.push(WallWindCase {
                    wind: w,
                    action: actions.len() - 1,
                });
            }
        } else {
            notes.push(
                "Vântul pe perete nu s-a calculat: lipsesc datele de vânt ale proiectului.".into(),
            );
        }
    }

    // forța orizontală pe diafragmă
    let mut facade = (0.0, 0.0, None);
    if inp.racking.enabled {
        for f in &inp.racking.forces {
            if let Some(x) = loads.get_mut(f.action) {
                x.h += f.value;
            }
        }
        if inp.racking.seismic_force.abs() > 1e-9 {
            for (name, sign) in [("AE+", 1.0), ("AE−", -1.0)] {
                actions.push(Action::new(name, ActionKind::Seismic).in_group("seism global"));
                loads.push(WallActionLoad {
                    q_top: 0.0,
                    q_top_uplift: 0.0,
                    w: 0.0,
                    h: sign * inp.racking.seismic_force.abs(),
                    h_ot: 0.0,
                    q_face: 0.0,
                });
            }
        }
        let p = inp.wind.as_ref().map(facade_pressure).unwrap_or(0.0);
        // vântul pe fațada acestui nivel + forța din planul peretelui de sus
        let force = p * inp.racking.facade_area + src_wind_h + inp.racking.wind_force.abs();
        if force > 0.0 {
            actions.push(Action::new("W ∥ perete", ActionKind::Wind).in_group(&wind_group));
            loads.push(WallActionLoad {
                q_top: src_wind_down,
                q_top_uplift: src_wind_up,
                w: 0.0,
                h: force,
                h_ot: src_wind_h * src_lever,
                q_face: 0.0,
            });
            facade = (p, force, Some(actions.len() - 1));
        }
    }

    // păstrăm doar acțiunile care încarcă peretele (plus G, pentru greutatea proprie)
    let used: Vec<usize> = (0..actions.len())
        .filter(|&i| {
            let l = &loads[i];
            i == g_idx
                || l.q_top.abs() > 1e-12
                || l.q_top_uplift.abs() > 1e-12
                || l.q_face.abs() > 1e-12
                || l.w.abs() > 1e-12
                || l.h.abs() > 1e-12
                || inp
                    .point_loads
                    .iter()
                    .flat_map(|p| p.values.iter())
                    .any(|v| v.action == i && v.value.abs() > 1e-12)
        })
        .collect();
    let remap = |i: usize| used.iter().position(|&u| u == i);
    let actions: Vec<Action> = used.iter().map(|&i| actions[i].clone()).collect();
    let loads: Vec<WallActionLoad> = used.iter().map(|&i| loads[i]).collect();
    let g_idx = remap(g_idx).expect("G se păstrează");
    for c in &mut wind_cases {
        c.action = remap(c.action).expect("acțiunea de vânt are încărcare");
    }
    let facade_action = facade.2.and_then(remap);
    if let Some(src) = &mut source {
        src.loads = src
            .loads
            .iter()
            .filter_map(|&(a, q)| remap(a).map(|b| (b, q)))
            .collect();
    }
    let na = actions.len();
    let combos = combinations::uls(&actions);
    // forțele concentrate pe acțiunile păstrate [kN]
    let point_values: Vec<Vec<f64>> = inp
        .point_loads
        .iter()
        .map(|pl| {
            let mut p = vec![0.0; na];
            for v in &pl.values {
                if let Some(b) = remap(v.action) {
                    p[b] += v.value;
                }
            }
            // vântul de pe structură lucrează odată cu cel de pe perete (cazurile adăugate mai sus)
            let down = pl
                .values
                .iter()
                .filter(|v| {
                    inp.actions
                        .get(v.action)
                        .is_some_and(|a| a.kind == ActionKind::Wind)
                })
                .map(|v| v.value)
                .fold(0.0, f64::max);
            for (b, &i) in used.iter().enumerate() {
                if i >= inp.actions.len() && actions[b].kind == ActionKind::Wind {
                    p[b] += down;
                }
            }
            p
        })
        .collect();

    // greutatea peretelui și a montantului
    let st = &inp.members.stud;
    let stud_w = in_m(st.section.b)
        * in_m(st.section.h)
        * wc_common::units::in_kg_m3(st.material.props().rho_mean)
        * GRAVITY
        / 1000.0;
    // module cu cadru dublu: fiecare față e un șir de montanți; încărcarea de sus se împarte pe
    // fețe după excentricitate (pârghie între axele fețelor), vântul în mod egal (aceeași
    // rigiditate, fără conlucrare între fețe)
    let e_in = inp.eccentricity / 1000.0;
    let (faces_n, share, per_face, e) = match inp.frame {
        WallFrame::Single => (1.0, 1.0, 1usize, e_in),
        WallFrame::Double {
            thickness,
            studs_per_face,
        } => {
            let d = (thickness - in_mm(st.section.h)) / 1000.0;
            if d <= 0.0 {
                return geo(
                    "grosimea panoului trebuie să fie mai mare decât adâncimea montanților",
                );
            }
            let share = 0.5 + e_in.abs() / d;
            notes.push(format!(
                "Module cu cadru dublu: {studs_per_face} montanți pe față la fiecare îmbinare, \
                 distanța dintre axele fețelor d = {:.0} mm; fața cea mai încărcată preia \
                 {:.0}% din încărcarea de sus (½ + e/d){}. Miezul (paie) și tencuiala nu se iau \
                 în calcul.",
                d * 1000.0,
                share * 100.0,
                if inp.face_links.is_some() {
                    ""
                } else {
                    ", vântul se împarte egal pe fețe, fără conlucrare între ele"
                }
            ));
            if share > 1.0 {
                notes.push(
                    "Excentricitatea depășește jumătate din distanța dintre fețe: fața opusă e \
                     întinsă (prinderile ei la tălpi trebuie verificate separat)."
                        .into(),
                );
            }
            (2.0, share, studs_per_face.max(1), 0.0)
        }
    };
    let double = faces_n > 1.0;
    // greutatea pe grupul de montanți al unei fețe [kN/m de înălțime]
    let wall_g = inp.dead_load * s / faces_n + stud_w * per_face as f64;
    let st_g = st.widened(per_face);

    // ---------------- montantul curent ----------------
    let a_top = load_spacing.map_or(s, |a| a.max(s));
    let n_top: Vec<f64> = loads.iter().map(|l| l.q_top * a_top * share).collect();
    // planșeul prins la fața interioară: toată reacțiunea pe fața aceea (la cadrul dublu nu se
    // împarte), cu excentricitatea h/2 + jumătate din grosimea riglei de bordaj
    let ledger = inp.floor.as_ref().and_then(|f| f.ledger.as_ref());
    let e_face = in_m(st.section.h) / 2.0 + ledger.map_or(0.0, |l| in_m(l.member.section.b) / 2.0);
    let n_face: Vec<f64> = loads.iter().map(|l| l.q_face * s).collect();
    let q_wind: Vec<f64> = loads.iter().map(|l| l.w * s / faces_n).collect();
    let sheathed = inp.sheathing.sides > 0 && !double;
    let l_z = if sheathed {
        None
    } else {
        Some(inp.nogging_spacing.unwrap_or(h).min(h))
    };
    let stud_member = with_stability(&st_g, h, l_z);
    let mut members = Vec::new();
    let mut linked_studs = None;
    let mut link_joint = None;
    let mut link_member = None;
    let thickness = match inp.frame {
        WallFrame::Double { thickness, .. } => thickness,
        WallFrame::Single => 0.0,
    };
    let links = inp.face_links.as_ref().filter(|_| double);
    if let Some(links) = links {
        let no_wind = vec![0.0; loads.len()];
        let face_st = stud_stations(
            h,
            &StudLoads {
                n_top: &n_top,
                q_wind: &no_wind,
                self_weight: Some((g_idx, wall_g)),
                e,
                face: Some((&n_face, e_face)),
            },
        );
        // ambele fețe: încărcarea de sus întreagă, planșeul de la față, greutatea la mijloc
        let n_total: Vec<f64> = loads
            .iter()
            .enumerate()
            .map(|(a, l)| {
                l.q_top * a_top
                    + l.q_face * s
                    + if a == g_idx {
                        faces_n * wall_g * h / 2.0
                    } else {
                        0.0
                    }
            })
            .collect();
        let q_total: Vec<f64> = loads.iter().map(|l| l.w * s).collect();
        let (ls, stud_r, link_r, joint) = crate::wall::links::check_linked_studs(
            links,
            &st_g,
            per_face,
            thickness,
            h,
            l_z,
            &combos,
            &crate::wall::links::LinkLoads {
                face_stations: &face_st,
                n_total: &n_total,
                q_total: &q_total,
            },
        )
        .map_err(WallError::Geometry)?;
        notes.push(format!(
            "Fețele modulelor sunt legate cu șipci la {:.2} m: montanții de la îmbinare (ambele \
             fețe) lucrează ca grindă Vierendeel pe grosimea peretelui, EI_ef = {:.0} kNm² (fețe \
             separate {:.0}, conlucrare completă {:.0}). Vântul se ia pe grup; flambajul ⊥ perete cu \
             zveltețea efectivă a grupului (EC5 C.2.1) sau între șipci, dacă fețele sunt \
             considerate ținute.",
            ls.spacing, ls.model.ei_eff, ls.model.ei_separate, ls.model.ei_full
        ));
        members.push(stud_r);
        link_member = Some(link_r);
        linked_studs = Some(ls);
        link_joint = joint;
    } else {
        members.push(envelope(
            if double {
                format!("Montanți la îmbinarea modulelor ({per_face} pe o față)")
            } else {
                "Montant curent".into()
            },
            format!(
                "la {s:.2} m, înălțime {h:.2} m; flambaj ⊥ perete pe {h:.2} m, în planul peretelui {}",
                match l_z {
                    None => "blocat de placare".to_string(),
                    Some(l) => format!("pe {l:.2} m (între rigle)"),
                }
            ),
            &stud_member,
            &combos,
            &stud_stations(
                h,
                &StudLoads {
                    n_top: &n_top,
                    q_wind: &q_wind,
                    self_weight: Some((g_idx, wall_g)),
                    e,
                    face: Some((&n_face, e_face)),
                },
            ),
        ));
    }

    // ---------------- tălpile ----------------
    let tp = &inp.members.top_plate;
    let bp = &inp.members.bottom_plate;
    let layers = inp.top_plate_layers.clamp(1, 3) as f64;
    let (m_coef, v_coef, mut desc) = match load_spacing {
        _ if inp.loads_over_studs => (
            0.0,
            0.0,
            "căpriori / ferme deasupra montanților: talpa nu se încovoaie".to_string(),
        ),
        Some(a) if a >= s => (
            a * s / 4.0,
            a / 2.0,
            format!(
                "căpriori / ferme la {a:.2} m: forță q·a la mijlocul deschiderii dintre montanți"
            ),
        ),
        _ => (
            s * s / 8.0,
            s / 2.0,
            "încărcare uniformă, simplu rezemată între montanți".to_string(),
        ),
    };
    if double {
        desc.push_str(&format!(
            "; pe fața cea mai încărcată ({:.0}% din q)",
            share * 100.0
        ));
    }
    if layers > 1.0 {
        desc.push_str(&format!(
            "; {layers:.0} straturi neîncleiate, câte 1/{layers:.0} din eforturi pe fiecare"
        ));
    }
    let tp_forces: Vec<DesignForces> = loads
        .iter()
        .map(|l| DesignForces {
            m_y: knm(l.q_top * share * m_coef / layers),
            v_z: kn(l.q_top * share * v_coef / layers),
            ..Default::default()
        })
        .collect();
    let mut tp_member = tp.clone();
    tp_member.stability = Stability::default();
    tp_member.bearing = None;
    members.push(envelope(
        "Talpă superioară".into(),
        desc,
        &tp_member,
        &combos,
        &[(s / 2.0, tp_forces)],
    ));

    let stud_on_plate = RectSection::new(st_g.section.h, st_g.section.b);
    let n_bottom: Vec<f64> = (0..na)
        .map(|a| -(n_top[a] + n_face[a] + if a == g_idx { wall_g * h } else { 0.0 }))
        .collect();
    let mut bearings = vec![
        WallBearing {
            name: "Talpă superioară peste montant".into(),
            result: check_post_on_sill(
                tp,
                stud_on_plate,
                &actions,
                &n_top.iter().map(|n| -n).collect::<Vec<_>>(),
                false,
            ),
        },
        WallBearing {
            name: "Talpă inferioară sub montant".into(),
            result: check_post_on_sill(bp, stud_on_plate, &actions, &n_bottom, false),
        },
    ];

    // ---------------- forțe concentrate (reazemele grinzilor) ----------------
    let over = |o: &WallOpening, x: f64| x > o.x - 0.05 && x < o.x + o.width + 0.05;
    for (pl, p) in inp.point_loads.iter().zip(&point_values) {
        if let Some(k) = inp.openings.iter().position(|o| over(o, pl.x)) {
            notes.push(format!(
                "{} (x = {:.2} m) cade deasupra golului {}: forța intră în calculul \
                 buiandrugului, nu pe montanți.",
                pl.name,
                pl.x,
                k + 1
            ));
            continue;
        }
        let n = pl.studs.max(1);
        // forța pe o față (la cadrul dublu se împarte pe fețe ca restul încărcării de sus)
        let n_pt: Vec<f64> = (0..na).map(|a| p[a] * share + n_top[a]).collect();
        let group = st.widened(n);
        members.push(envelope(
            format!("Montanți sub {} (x = {:.2} m)", pl.name, pl.x),
            format!(
                "{n} bucăți pe o față: forța concentrată + încărcarea curentă de pe un interax; \
                 flambaj ca la montantul curent"
            ),
            &with_stability(&group, h, l_z),
            &combos,
            &stud_stations(
                h,
                &StudLoads {
                    n_top: &n_pt,
                    q_wind: &q_wind,
                    self_weight: Some((g_idx, wall_g)),
                    e,
                    face: None,
                },
            ),
        ));
        let on_plate = RectSection::new(st.section.h, st.section.b * n as f64);
        bearings.push(WallBearing {
            name: format!("Talpă superioară sub {}", pl.name),
            result: check_post_on_sill(
                tp,
                on_plate,
                &actions,
                &n_pt.iter().map(|x| -x).collect::<Vec<_>>(),
                false,
            ),
        });
        let n_b: Vec<f64> = (0..na)
            .map(|a| -(n_pt[a] + if a == g_idx { wall_g * h } else { 0.0 }))
            .collect();
        bearings.push(WallBearing {
            name: format!("Talpă inferioară sub {}", pl.name),
            result: check_post_on_sill(bp, on_plate, &actions, &n_b, false),
        });
    }

    // ---------------- golurile ----------------
    let mut rules = Vec::new();
    let mut vierendeels = Vec::new();
    let mut lintels = Vec::new();
    let lt = &inp.members.lintel;
    let lt_w = in_m(lt.section.b)
        * in_m(lt.section.h)
        * wc_common::units::in_kg_m3(lt.material.props().rho_mean)
        * GRAVITY
        / 1000.0;
    for (k, o) in inp.openings.iter().enumerate() {
        let nm = format!("Gol {} ({:.2}×{:.2} m)", k + 1, o.width, o.height);
        let bearing_len = in_m(st.section.b) * o.jack_studs.max(1) as f64;
        let span = o.width + bearing_len;
        let above = (h - o.height - in_m(lt.section.h)).max(0.0);
        let points: Vec<(f64, &Vec<f64>)> = inp
            .point_loads
            .iter()
            .zip(&point_values)
            .filter(|(p, _)| over(o, p.x))
            .map(|(p, v)| ((p.x - o.x + bearing_len / 2.0).clamp(0.0, span), v))
            .collect();
        let q: Vec<f64> = (0..na)
            .map(|a| {
                let p: Vec<(f64, f64)> = points.iter().map(|(x, v)| (*x, v[a] * share)).collect();
                loads[a].q_top * share
                    + equivalent_udl(&p, span)
                    + loads[a].q_face
                    + if a == g_idx {
                        inp.dead_load * above / faces_n + lt_w
                    } else {
                        0.0
                    }
            })
            .collect();
        let r: Vec<f64> = q.iter().map(|q| q * span / 2.0).collect();
        // montanții scurți: reacțiunea buiandrugului
        let nj = o.jack_studs.max(1);
        let jack = st.widened(nj);
        let jack_n: Vec<DesignForces> = r
            .iter()
            .map(|x| DesignForces {
                n: kn(-x),
                ..Default::default()
            })
            .collect();
        members.push(envelope(
            format!("Montanți scurți · {nm}"),
            format!(
                "{nj} bucăți, l = {:.2} m, compresiune din buiandrug; în planul peretelui legați de montantul întreg",
                o.height
            ),
            &with_stability(&jack, o.height, None),
            &combos,
            &[(o.height, jack_n)],
        ));
        // montanții întregi de lângă gol: vântul de pe jumătate din gol
        let nk = o.king_studs.max(1);
        let trib = s / 2.0 + o.width / 2.0;
        let king = st.widened(nk);
        let n_k: Vec<f64> = loads.iter().map(|l| l.q_top * s / 2.0 * share).collect();
        let n_face_k: Vec<f64> = loads.iter().map(|l| l.q_face * s / 2.0).collect();
        let q_k: Vec<f64> = loads.iter().map(|l| l.w * trib / faces_n).collect();
        members.push(envelope(
            format!("Montanți întregi · {nm}"),
            format!("{nk} bucăți, vânt pe {trib:.2} m (jumătate din gol + s/2)"),
            &with_stability(&king, h, l_z),
            &combos,
            &stud_stations(
                h,
                &StudLoads {
                    n_top: &n_k,
                    q_wind: &q_k,
                    self_weight: Some((g_idx, wall_g / 2.0)),
                    e,
                    face: Some((&n_face_k, e_face)),
                },
            ),
        ));
        if let Some(vs) = &o.vierendeel {
            let ch = (in_m(vs.chord.section.h) * vs.top_layers() as f64
                + in_m(vs.bottom_chord.as_ref().unwrap_or(&vs.chord).section.h)
                    * vs.bottom_layers() as f64)
                / 2.0;
            if o.height + vs.total_depth() + ch > h + 1e-6 {
                notes.push(format!(
                    "{nm}: buiandrugul Vierendeel (gol {:.2} m + {:.2} m între axe + talpă) iese peste înălțimea montanților ({h:.2} m); verifică geometria.",
                    o.height, vs.total_depth()
                ));
            }
            let vr = analyze_vierendeel(vs, span, &q, &combos)
                .map_err(|e| WallError::Geometry(format!("{nm}: {e}")))?;
            for mut mr in [
                Some(vr.top_chord.clone()),
                Some(vr.bottom_chord.clone()),
                vr.mid_chords.clone(),
                Some(vr.posts.clone()),
                vr.diagonals.clone(),
            ]
            .into_iter()
            .flatten()
            {
                mr.name = format!("{} · {nm}", mr.name);
                members.push(mr);
            }
            // săgeata instantanee din toate acțiunile (acoperitor) ≤ L/300; dintr-un grup de
            // acțiuni exclusive (zonele de vânt) doar cea mai defavorabilă
            let mut groups: Vec<(&str, f64)> = Vec::new();
            let mut w = 0.0_f64;
            for (k, d) in vr.deflection.iter().enumerate() {
                let d = d.max(0.0);
                match actions.get(k).and_then(|a| a.exclusive_group.as_deref()) {
                    Some(gname) => match groups.iter_mut().find(|x| x.0 == gname) {
                        Some(x) => x.1 = x.1.max(d),
                        None => groups.push((gname, d)),
                    },
                    None => w += d,
                }
            }
            w += groups.iter().map(|x| x.1).sum::<f64>();
            rules.push(CheckResult::new(
                "EC5 7.2 / NB Tabel 7.3",
                format!("Săgeata buiandrugului Vierendeel · {nm} (Σ acțiuni, instantanee) ≤ L/300"),
                w / (span * 1000.0 / 300.0),
                vec![
                    v("w_inst", w, "mm"),
                    v("L/300", span * 1000.0 / 300.0, "mm"),
                ],
            ));
            vierendeels.push(WallVierendeel {
                name: format!("Buiandrug Vierendeel · {nm}"),
                result: vr,
            });
        } else {
            let mut lm = lt.clone();
            lm.stability = Stability::default();
            lm.bearing = None;
            let mid: Vec<DesignForces> = q
                .iter()
                .map(|q| DesignForces {
                    m_y: knm(q * span * span / 8.0),
                    ..Default::default()
                })
                .collect();
            let sup: Vec<DesignForces> = q
                .iter()
                .map(|q| DesignForces {
                    v_z: kn(q * span / 2.0),
                    ..Default::default()
                })
                .collect();
            let uls = envelope(
                format!("Buiandrug · {nm}"),
                format!("simplu rezemat, L = {span:.2} m între axele montanților scurți; deversarea împiedicată de talpa superioară / placare"),
                &lm,
                &combos,
                &[(span / 2.0, mid), (0.0, sup)],
            );
            // strivirea pe montanții scurți
            let r: Vec<f64> = q.iter().map(|q| q * span / 2.0).collect();
            let mut best: Option<WallMemberResult> = None;
            for c in &combos {
                let rd: f64 = c.factors.iter().zip(&r).map(|(f, x)| f * x).sum();
                let mut bm = lm.clone();
                bm.bearing = Some(Bearing {
                    force: kn(rd.max(0.0)),
                    length: mm(in_mm(st.section.b) * o.jack_studs.max(1) as f64),
                    extension: mm(30.0),
                    k_c90: 1.0,
                    notch: None,
                });
                let rep = check_member(&bm, &DesignForces::default(), c.duration);
                if best
                    .as_ref()
                    .is_none_or(|b| rep.max_utilization > b.max_utilization)
                {
                    best = Some(WallMemberResult {
                        name: format!("Reazemul buiandrugului · {nm}"),
                        description: format!(
                            "strivire ⊥ fibre pe {} montant(i) scurt(i), R = {rd:.2} kN",
                            o.jack_studs.max(1)
                        ),
                        combination: c.name.clone(),
                        x: 0.0,
                        forces: DesignForces::default(),
                        max_utilization: rep.max_utilization,
                        report: rep,
                    });
                }
            }
            let bearing = best.unwrap_or_else(|| uls.clone());
            let p = lt.material.props();
            let w_inst: Vec<_> = q
                .iter()
                .map(|q| {
                    udl_deflection(
                        BeamScheme::SimplySupported,
                        kn_per_m(*q),
                        m(span),
                        p.e0_mean,
                        p.g_mean,
                        &lt.section,
                    )
                })
                .collect();
            let sls = check_deflection(
                &DeflectionInput {
                    material: lt.material,
                    service_class: lt.service_class,
                    section: lt.section,
                    scheme: BeamScheme::SimplySupported,
                    span: m(span),
                    category: inp.lintel_sls,
                    provisional: false,
                    precamber: mm(0.0),
                    inst_limit: None,
                },
                &actions,
                &w_inst,
            );
            let max_u = sls
                .iter()
                .map(|c| c.utilization)
                .fold(uls.max_utilization.max(bearing.max_utilization), f64::max);

            lintels.push(LintelResult {
                name: format!("Buiandrug · {nm}"),
                span,
                q_per_action: q,
                uls,
                bearing,
                sls,
                max_utilization: max_u,
            });
        }
    }

    // ---------------- diafragma ----------------
    let mut racking = None;
    let mut bracing: Option<BracingResult> = None;
    let mut joints: Vec<RoofJointResult> = vierendeels
        .iter()
        .filter_map(|vr| {
            vr.result.diagonal_joint.clone().map(|mut j| {
                j.name = format!(
                    "{} · {}",
                    j.name,
                    vr.name.replace("Buiandrug Vierendeel · ", "")
                );
                j
            })
        })
        .collect();
    // planșeul prins la fața peretelui: rigla de bordaj (încovoiere între montanți) și șuruburile ei
    if let Some(fl) = inp.floor.as_ref().filter(|f| f.at_face()) {
        let label = floor_label.clone().unwrap_or_default();
        match &fl.ledger {
            Some(lg) => {
                let q_l: Vec<DesignForces> = loads
                    .iter()
                    .map(|l| DesignForces {
                        m_y: knm(l.q_face * s * s / 8.0),
                        v_z: kn(l.q_face * s / 2.0),
                        ..Default::default()
                    })
                    .collect();
                let mut lm = lg.member.clone();
                lm.stability = Stability::default();
                lm.bearing = None;
                members.push(envelope(
                    "Rigla de bordaj a planșeului".into(),
                    format!(
                        "{}×{} mm prinsă la fața montanților, simplu rezemată pe {s:.2} m; preia planșeul „{label}”",
                        in_mm(lg.member.section.b),
                        in_mm(lg.member.section.h)
                    ),
                    &lm,
                    &combos,
                    &[(s / 2.0, q_l)],
                ));
                let min = wc_connections::spacing::min_spacing(&lg.fastener, wc_common::units::in_kg_m3(lg.member.material.props().rho_k), 90.0, false);
                let lh = in_mm(lg.member.section.h);
                let rows = if lg.count >= 2 && lh >= min.a2 + 2.0 * min.a4_c.max(min.a4_t) {
                    2
                } else {
                    1
                };
                let spec = JointSpec {
                    joint: JointType::TimberSingle,
                    fastener: lg.fastener,
                    member1: JointMember {
                        material: lg.member.material,
                        t: in_mm(lg.member.section.b),
                        h: lh,
                    },
                    member2: Some(JointMember {
                        material: st.material,
                        t: in_mm(st.section.h),
                        h: in_mm(st_g.section.b),
                    }),
                    angle_deg: 90.0,
                    both_faces: false,
                    rows,
                    per_row: lg.count.max(1).div_ceil(rows),
                    a1: min.a1,
                    a2: min.a2.max(lh / 3.0),
                    a3: 200.0,
                    service_class: lg.member.service_class,
                    seismic: false,
                    member2_end: false,
                    skip_spacing: false,
                    strap: None,
                };
                let forces: Vec<JointActionForces> = loads
                    .iter()
                    .map(|l| JointActionForces {
                        v: l.q_face * s,
                        ..Default::default()
                    })
                    .collect();
                let mut cases = cases_from_actions(&actions, &forces);
                cases.retain(|c| c.v.abs() > 1e-9);
                let report = check_joint(&spec, &cases);
                joints.push(RoofJointResult {
                    name: "Prinderea riglei de bordaj".into(),
                    description: format!(
                        "{} tije în fiecare montant, forța verticală din planșeu pe {s:.2} m",
                        lg.count
                    ),
                    spec,
                    report,
                });
                if let Some(pf) = lg.panel_fix {
                    // reacțiunea unui modul de planșeu (lățimea modulului = interaxul planșeului)
                    let bw = fl.floor.spacing.max(0.05);
                    let min = wc_connections::spacing::min_spacing(
                        &pf.fastener,
                        wc_common::units::in_kg_m3(lg.member.material.props().rho_k),
                        90.0,
                        false,
                    );
                    let fspec = JointSpec {
                        joint: JointType::TimberSingle,
                        fastener: pf.fastener,
                        member1: JointMember {
                            material: lg.member.material,
                            t: pf.end_t,
                            h: lh.max(in_mm(lg.member.section.h)),
                        },
                        member2: Some(JointMember {
                            material: lg.member.material,
                            t: in_mm(lg.member.section.b),
                            h: lh,
                        }),
                        angle_deg: 0.0,
                        both_faces: false,
                        rows: 2,
                        per_row: pf.per_row.max(1),
                        a1: (bw * 1000.0 / pf.per_row.max(1) as f64).max(min.a1),
                        a2: (lh - 2.0 * min.a4_c.max(min.a4_t)).max(min.a2),
                        a3: 200.0,
                        service_class: lg.member.service_class,
                        seismic: false,
                        member2_end: false,
                        skip_spacing: false,
                        strap: None,
                    };
                    let pforces: Vec<JointActionForces> = loads
                        .iter()
                        .map(|l| JointActionForces {
                            v: l.q_face * bw,
                            ..Default::default()
                        })
                        .collect();
                    let mut pcases = cases_from_actions(&actions, &pforces);
                    pcases.retain(|c| c.v.abs() > 1e-9);
                    let report = check_joint(&fspec, &pcases);
                    joints.push(RoofJointResult {
                        name: "Prinderea panoului de planșeu de riglă".into(),
                        description: format!(
                            "{} + {} tije în capul fiecărui panou (sus și jos), reacțiunea pe un modul de {bw:.2} m",
                            pf.per_row, pf.per_row
                        ),
                        spec: fspec,
                        report,
                    });
                }
            }
            None => notes.push(
                "Planșeul e prins la fața peretelui, dar nu e dată rigla de bordaj: prinderea nu se verifică."
                    .into(),
            ),
        }
    }
    if !extra_labels.is_empty() {
        notes.push(format!(
            "Pe talpa superioară reazemă și planșeele: {}.",
            extra_labels.join(", ")
        ));
    }
    if let (Some(fl), Some(label)) = (&inp.floor, &floor_label) {
        notes.push(if fl.at_face() {
            format!(
                "Planșeul „{label}” e prins la fața interioară: reacțiunea lui intră doar pe fața \
                 aceea (fără împărțire între fețe), cu excentricitatea e = {:.0} mm față de axa \
                 montantului; nu încarcă talpa superioară.",
                e_face * 1000.0
            )
        } else {
            format!(
                "Planșeul „{label}” reazemă pe talpa superioară (cu restul încărcărilor de sus)."
            )
        });
    }
    let has_h = loads.iter().any(|l| l.h.abs() > 1e-12);
    let actx = AnchorCtx {
        inp,
        st,
        bp,
        h,
        e,
        g_idx,
        wall_g,
        end_trib: s / 2.0,
        faces_n,
        loads: &loads,
        actions: &actions,
        combos: &combos,
    };
    if let (true, Some(br)) = (inp.racking.enabled && has_h, &inp.racking.bracing) {
        let b = br.panel_width;
        if b <= 0.0 || br.panels == 0 || br.fastener_count == 0 {
            return geo("contravântuirea are nevoie de cel puțin un panou, lățimea lui și tijele de la capete");
        }
        let n_faces = br.faces.clamp(1, 2);
        let bays = br.bays.max(1);
        let len_d = b.hypot(h / bays as f64);
        let (sin_a, cos_a) = (h / bays as f64 / len_d, b / len_d);
        let alpha = (h / bays as f64 / b).atan().to_degrees();
        // diagonalele active pe o direcție a forței: lemnul lucrează în ambele sensuri, banda
        // doar întinsă (câte una pe direcție, în X)
        let active = br.panels * n_faces;
        let k_d = 1.0 / (active as f64 * cos_a);
        // fețele cadrului (la modulele cu cadru dublu, montanții de capăt sunt pe ambele fețe)
        let frame_faces = if double { 2.0 } else { 1.0 };
        let whole = br.whole_wall && inp.length > b;
        let k_t = if whole {
            h / (inp.length * frame_faces)
        } else {
            h / (b * active as f64)
        };
        let mut best = (0.0_f64, String::new());
        for c in &combos {
            let fh: f64 = c
                .factors
                .iter()
                .zip(&loads)
                .map(|(f, l)| f * l.h.abs())
                .sum();
            if fh > best.0 {
                best = (fh, c.name.clone());
            }
        }
        let (fh, combo) = best;
        let rho_k = |m: &MemberDesign| wc_common::units::in_kg_m3(m.material.props().rho_k);
        let stud_joint = JointMember {
            material: st.material,
            t: in_mm(st.section.h),
            h: in_mm(st_g.section.b),
        };
        let d_forces: Vec<f64> = loads.iter().map(|l| l.h.abs() * k_d).collect();
        let (diagonal, spec, forces, kind_desc) = match &br.member {
            BracingMember::Timber { member } => {
                let dm = with_stability(member, len_d, Some(len_d));
                let plus: Vec<DesignForces> = d_forces
                    .iter()
                    .map(|d| DesignForces {
                        n: kn(*d),
                        ..Default::default()
                    })
                    .collect();
                let minus: Vec<DesignForces> = plus.iter().map(|f| f.scaled(-1.0)).collect();
                let diag = envelope(
                    "Diagonală de contravântuire".into(),
                    format!(
                        "{}×{} mm, {bays} pe înălțime, L = {len_d:.2} m la {alpha:.0}° față de orizontală; întindere / compresiune după sensul forței, flambaj pe toată lungimea",
                        in_mm(member.section.b),
                        in_mm(member.section.h)
                    ),
                    &dm,
                    &combos,
                    &[(0.0, plus), (len_d, minus)],
                );
                let min =
                    wc_connections::spacing::min_spacing(&br.fastener, rho_k(member), 0.0, false);
                // două rânduri doar dacă încap pe lățimea diagonalei (a2 + 2·a4)
                let a2 = min.a2.max(in_mm(member.section.h) / 3.0);
                let rows =
                    if br.fastener_count >= 2 && in_mm(member.section.h) >= a2 + 2.0 * min.a4_t {
                        2
                    } else {
                        1
                    };
                let spec = JointSpec {
                    joint: JointType::TimberSingle,
                    fastener: br.fastener,
                    member1: JointMember {
                        material: member.material,
                        t: in_mm(member.section.b),
                        h: in_mm(member.section.h),
                    },
                    member2: Some(stud_joint),
                    angle_deg: 90.0 - alpha,
                    both_faces: false,
                    rows,
                    per_row: br.fastener_count.div_ceil(rows),
                    a1: min.a1,
                    a2,
                    a3: min.a3_t,
                    service_class: member.service_class,
                    seismic: false,
                    member2_end: true,
                    skip_spacing: false,
                    strap: None,
                };
                let forces: Vec<JointActionForces> = d_forces
                    .iter()
                    .map(|d| JointActionForces {
                        n: *d,
                        ..Default::default()
                    })
                    .collect();
                (
                    Some(diag),
                    spec,
                    forces,
                    "diagonală de lemn prinsă cu șuruburi de montant",
                )
            }
            BracingMember::Strap { strap } => {
                let rows = if strap.width >= 6.0 * strap.hole_d {
                    2
                } else {
                    1
                };
                let spec = JointSpec {
                    joint: JointType::SteelSingle { plate_t: strap.t },
                    fastener: br.fastener,
                    member1: stud_joint,
                    member2: None,
                    angle_deg: 0.0,
                    both_faces: false,
                    rows,
                    per_row: br.fastener_count.div_ceil(rows).max(1),
                    a1: 15.0,
                    a2: (strap.width / 2.0).max(1.0),
                    a3: 20.0,
                    service_class: st.service_class,
                    seismic: false,
                    member2_end: false,
                    skip_spacing: true,
                    strap: Some(*strap),
                };
                // forța din bandă descompusă după fibrele montantului
                let forces: Vec<JointActionForces> = d_forces
                    .iter()
                    .map(|d| JointActionForces {
                        n: d * sin_a,
                        v: d * cos_a,
                        ..Default::default()
                    })
                    .collect();
                (
                    None,
                    spec,
                    forces,
                    "bandă metalică întinsă (în X), cuie în montant; include ruperea benzii",
                )
            }
        };
        let mut cases = cases_from_actions(&actions, &forces);
        cases.retain(|c| c.n.abs() + c.v.abs() > 1e-9);
        let report = check_joint(&spec, &cases);
        let joint_u = report.max_utilization;
        joints.push(RoofJointResult {
            name: "Prinderea diagonalei".into(),
            description: format!(
                "{kind_desc}; {} tije la fiecare capăt, forța din diagonală Fh / (n·cos α)",
                br.fastener_count
            ),
            spec,
            report,
        });
        if !(25.0..=65.0).contains(&alpha) {
            notes.push(format!(
                "Diagonala e la {alpha:.0}° față de orizontală: în afara intervalului 25°–65° forțele din diagonală și din montanți cresc mult."
            ));
        }
        // montanții panoului contravântuit: ±Fh·h/b pe fiecare față contravântuită
        let relief = if double { (1.0 - share).max(0.0) } else { 1.0 };
        let end_trib = s / 2.0;
        let n_end: Vec<f64> = (0..na)
            .map(|a| {
                k_t * (loads[a].h.abs() + loads[a].h_ot.abs())
                    + (loads[a].q_top * share + loads[a].q_face) * end_trib
            })
            .collect();
        let t_end: Vec<f64> = (0..na)
            .map(|a| {
                k_t * (loads[a].h.abs() + loads[a].h_ot.abs())
                    - loads[a].q_top_uplift * end_trib * relief
                    - if a == g_idx { wall_g / 2.0 * h } else { 0.0 }
            })
            .collect();
        // ancorele de sub panourile contravântuite: cel puțin una pe panou
        let per_anchor_h =
            1.0 / (br.panels as f64 * (b / inp.racking.anchor_spacing.max(0.05)).max(1.0));
        anchorage(
            &actx,
            &n_end,
            &t_end,
            per_anchor_h,
            &mut members,
            &mut bearings,
            &mut joints,
        );
        // îmbinările dintre module: lunecarea verticală F·h/L pe toată înălțimea, pe fețe
        let mut module_u = 0.0_f64;
        if let (true, Some(mj)) = (whole, br.module_joint) {
            let n = ((h / mj.spacing.max(0.05)).floor() as usize).max(1);
            let min = wc_connections::spacing::min_spacing(&mj.fastener, rho_k(st), 0.0, false);
            let t1 = in_mm(st.section.b);
            let spec = JointSpec {
                joint: JointType::TimberSingle,
                fastener: mj.fastener,
                member1: JointMember {
                    material: st.material,
                    t: t1,
                    h: in_mm(st.section.h),
                },
                member2: Some(JointMember {
                    material: st.material,
                    t: (mj.fastener.length - t1).max(0.0),
                    h: in_mm(st.section.h),
                }),
                angle_deg: 0.0,
                both_faces: false,
                rows: 1,
                per_row: n,
                a1: mj.spacing * 1000.0,
                a2: min.a2,
                // prima tijă la jumătatea pasului de la capătul montantului
                a3: (mj.spacing * 500.0).max(min.a3_t),
                service_class: st.service_class,
                seismic: false,
                member2_end: false,
                skip_spacing: false,
                strap: None,
            };
            let forces: Vec<JointActionForces> = loads
                .iter()
                .map(|l| JointActionForces {
                    n: (l.h.abs() + l.h_ot.abs()) * h / inp.length / frame_faces,
                    ..Default::default()
                })
                .collect();
            let mut cases = cases_from_actions(&actions, &forces);
            cases.retain(|c| c.n.abs() > 1e-9);
            let report = check_joint(&spec, &cases);
            module_u = report.max_utilization;
            joints.push(RoofJointResult {
                name: "Îmbinarea dintre module".into(),
                description: format!(
                    "{n} tije pe înălțime la {:.2} m, pe fiecare față; lunecarea verticală F·h/L = F·{:.2}/{:.2} pe toată îmbinarea, împărțită pe {} fețe",
                    mj.spacing, h, inp.length, frame_faces
                ),
                spec,
                report,
            });
        }
        let max_u = diagonal
            .iter()
            .map(|d| d.max_utilization)
            .chain(std::iter::once(joint_u))
            .chain(std::iter::once(module_u))
            .fold(0.0, f64::max);
        bracing = Some(BracingResult {
            facade_pressure: facade.0,
            facade_force: facade.1,
            wind_action: facade_action,
            length: len_d,
            angle_deg: alpha,
            active,
            combination: combo,
            f_h_ed: fh,
            f_d_ed: fh * k_d,
            f_vert_ed: fh * k_t,
            diagonal,
            max_utilization: max_u,
        });
    } else if inp.racking.enabled && has_h {
        if !sheathed {
            return Err(WallError::Geometry(
                "peretele preia forțe orizontale în plan, dar nu are plăci colaborante".into(),
            ));
        }
        let sh = &inp.sheathing;
        let method = inp.racking.method;
        // fețele placate: (placa, distanța tijelor [m], capacitatea tijei)
        let mut faces: Vec<(Sheathing, f64, PanelFastenerCapacity)> = Vec::new();
        let cap = panel_fastener_capacity(&sh.panel, st.material);
        faces.push((sh.panel, sh.spacing / 1000.0, cap.clone()));
        let mut cap2 = None;
        if sh.sides >= 2 {
            match sh.second {
                Some(f2) if f2.panel != sh.panel || (f2.spacing - sh.spacing).abs() > 1e-9 => {
                    let c2 = panel_fastener_capacity(&f2.panel, st.material);
                    faces.push((f2.panel, f2.spacing / 1000.0, c2.clone()));
                    cap2 = Some(c2);
                }
                _ => faces.push(faces[0].clone()),
            }
        }
        let same_faces = cap2.is_none();
        for (panel, _, c) in faces.iter().take(if same_faces { 1 } else { 2 }) {
            rules.extend(panel_fastener_rules(panel, c));
        }
        // panourile pline dintre goluri
        let mut cuts: Vec<(f64, f64)> = inp.openings.iter().map(|o| (o.x, o.x + o.width)).collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut segs = Vec::new();
        let mut x = 0.0_f64;
        for (a, b) in cuts.iter().chain(std::iter::once(&(len, len))) {
            if *a > x + 1e-9 {
                segs.push((x, *a));
            }
            x = x.max(*b);
        }
        let pw = if sh.panel_width > 0.0 {
            sh.panel_width
        } else {
            1.25
        };
        let mut segments: Vec<RackingSegment> = segs
            .iter()
            .map(|&(x1, x2)| {
                let l = x2 - x1;
                let full = ((l / pw) + 1e-9).floor() as usize;
                let mut widths = vec![pw; full];
                let rest = l - full as f64 * pw;
                if rest > 1e-6 {
                    widths.push(rest);
                }
                let panels: Vec<RackingPanel> = widths
                    .iter()
                    .map(|&b| RackingPanel {
                        b,
                        c: sheet_ci(b, h),
                        counts: sheet_counts(b, h),
                    })
                    .collect();
                let sum_bc = panels.iter().filter(|p| p.counts).map(|p| p.b * p.c).sum();
                RackingSegment {
                    x1,
                    x2,
                    panels,
                    sum_bc,
                    share: 0.0,
                    f_v_ed: 0.0,
                    f_t_ed: 0.0,
                    f_v_rd: 0.0,
                    k_d: None,
                    k_iq: None,
                }
            })
            .collect();
        if segments.iter().all(|g| g.sum_bc <= 0.0) {
            return Err(WallError::Geometry(
                "niciun panou plin nu are lățimea ≥ h/4 (EC5 9.2.4.2(2)); diafragma nu are capacitate".into(),
            ));
        }
        let rho_frame = wc_common::units::in_kg_m3(st.material.props().rho_k);
        // greutatea permanentă pe metru de perete (q_i la metoda B, cu γG = 1,0)
        let wall_per_m = wall_g / s * h;
        // capacitatea fiecărui panou pentru o durată și o încărcare verticală q_i [kN]
        // → (pe panouri [kN] cu toate fețele, kd, ki,q, Ff,Rd pe prima față)
        let seg_capacity = |dur: wc_common::LoadDuration, q_i: f64| -> Option<SegCapacity> {
            let mut per_face: Vec<Vec<f64>> = Vec::new();
            let mut ks_ff = (Vec::new(), 0.0);
            for (k, (panel, sp, c)) in faces.iter().enumerate() {
                let ff = panel_fastener_design(c, panel.kind, st.service_class, dur)? / 1000.0;
                let mut row = Vec::new();
                let mut kk = Vec::new();
                for g in &segments {
                    let b: f64 = g.panels.iter().filter(|p| p.counts).map(|p| p.b).sum();
                    match method {
                        RackingMethod::A => {
                            row.push(EDGE_FASTENER_FACTOR * ff * g.sum_bc / sp);
                            kk.push((1.0, 1.0));
                        }
                        RackingMethod::B => {
                            if b <= 0.0 {
                                row.push(0.0);
                                kk.push((0.0, 1.0));
                                continue;
                            }
                            let s0 = 9.7 * panel.fastener.d / rho_frame;
                            let ks = 1.0 / (0.86 * sp / s0 + 0.57);
                            let kd = if b / h <= 1.0 {
                                b / h
                            } else if b <= 4.8 {
                                (b / h).powf(0.4)
                            } else {
                                (4.8 / h).powf(0.4)
                            };
                            let q = q_i.max(0.0);
                            let kiq = 1.0 + (0.083 * q - 0.0008 * q * q) * (2.4 / b).powf(0.4);
                            row.push(ff * b / s0 * kd * kiq * ks);
                            kk.push((kd, kiq));
                        }
                    }
                }
                if k == 0 {
                    ks_ff = (
                        kk,
                        if method == RackingMethod::A {
                            EDGE_FASTENER_FACTOR * ff
                        } else {
                            ff
                        },
                    );
                }
                per_face.push(row);
            }
            let total: Vec<f64> = (0..segments.len())
                .map(|i| {
                    if per_face.len() == 1 {
                        return per_face[0][i];
                    }
                    let (a, b) = (per_face[0][i], per_face[1][i]);
                    let (hi, lo) = (a.max(b), a.min(b));
                    match method {
                        // 9.2.4.2(7): aceeași placă → suma; plăci diferite → 75% / 50% din cea slabă
                        RackingMethod::A if same_faces => a + b,
                        RackingMethod::A => hi + if sh.similar_slip { 0.75 } else { 0.5 } * lo,
                        // 9.2.4.3.2 (9.30b): kn = (Fmax + 0,5·Fmin) / Fmax
                        RackingMethod::B => hi + 0.5 * lo,
                    }
                })
                .collect();
            Some((total, ks_ff.0, ks_ff.1))
        };
        // capacitatea / forța pentru fiecare combinație
        let mut best: Option<RackingBest> = None;
        let mut no_kmod = false;
        for c in &combos {
            let fv: f64 = c.factors.iter().zip(&loads).map(|(f, l)| f * l.h).sum();
            if fv.abs() < 1e-9 {
                continue;
            }
            // q_i: doar acțiunile permanente (γ = 1,0) și efectul net al vântului (9.2.4.3.2(5))
            let q_i: f64 = (0..na)
                .map(|a| {
                    if actions[a].kind.is_permanent() {
                        loads[a].q_top + if a == g_idx { wall_per_m } else { 0.0 }
                    } else if actions[a].kind == ActionKind::Wind {
                        c.factors[a] * loads[a].q_top_uplift.min(0.0)
                    } else {
                        0.0
                    }
                })
                .sum();
            let Some((per_seg, kk, ff_rd)) = seg_capacity(c.duration, q_i) else {
                no_kmod = true;
                continue;
            };
            let rd: f64 = per_seg.iter().sum();
            let u = fv.abs() / rd;
            if best.as_ref().is_none_or(|b| u > b.0) {
                best = Some((u, c.name.clone(), ff_rd, fv.abs(), rd, per_seg, kk));
            }
        }
        if no_kmod {
            return Err(WallError::Geometry(
                "OSB/3 nu se poate folosi în clasa de exploatare 3 (EC5 Tabel 3.1)".into(),
            ));
        }
        if let Some((_, _, _, _, rd, per_seg, kk)) = &best {
            for (k, g) in segments.iter_mut().enumerate() {
                g.share = if *rd > 0.0 { per_seg[k] / rd } else { 0.0 };
                g.f_v_rd = per_seg[k];
                if method == RackingMethod::B {
                    g.k_d = Some(kk[k].0);
                    g.k_iq = Some(kk[k].1);
                }
            }
        }
        let (u, combo, ff_rd, fv, rd) = best
            .as_ref()
            .map(|b| (b.0, b.1.clone(), b.2, b.3, b.4))
            .unwrap_or((0.0, String::new(), 0.0, 0.0, 0.0));
        let (s0, k_s) = if method == RackingMethod::B {
            let s0 = 9.7 * sh.panel.fastener.d / rho_frame;
            (
                Some(s0),
                Some(1.0 / (0.86 * sh.spacing / 1000.0 / s0 + 0.57)),
            )
        } else {
            (None, None)
        };
        // ancorarea la capete și compresiunea în montantul de capăt, pe acțiuni
        // (panoul cu raportul share·h/L cel mai mare)
        let k_t = |g: &RackingSegment| g.share * h / (g.x2 - g.x1);
        let worst = segments
            .iter()
            .enumerate()
            .max_by(|a, b| k_t(a.1).total_cmp(&k_t(b.1)))
            .map(|(i, _)| i)
            .unwrap_or(0);
        let kt = k_t(&segments[worst]);
        let end_trib = s / 2.0;
        let n_end: Vec<f64> = (0..na)
            .map(|a| {
                kt * (loads[a].h.abs() + loads[a].h_ot.abs())
                    + (loads[a].q_top + loads[a].q_face) * end_trib
            })
            .collect();
        let t_end: Vec<f64> = (0..na)
            .map(|a| {
                kt * (loads[a].h.abs() + loads[a].h_ot.abs())
                    - loads[a].q_top_uplift * end_trib
                    - if a == g_idx { wall_g / 2.0 * h } else { 0.0 }
            })
            .collect();
        for g in &mut segments {
            let kg = k_t(g);
            for c in &combos {
                let fv: f64 = c
                    .factors
                    .iter()
                    .zip(&loads)
                    .map(|(f, l)| f * l.h.abs())
                    .sum();
                g.f_v_ed = g.f_v_ed.max(fv * g.share);
                let ft: f64 = (0..na)
                    .map(|a| {
                        c.factors[a]
                            * (kg * loads[a].h.abs()
                                - loads[a].q_top_uplift * end_trib
                                - if a == g_idx { wall_g / 2.0 * h } else { 0.0 })
                    })
                    .sum();
                g.f_t_ed = g.f_t_ed.max(ft);
            }
        }
        let total_b: f64 = segments
            .iter()
            .flat_map(|g| g.panels.iter())
            .filter(|p| p.counts)
            .map(|p| p.b)
            .sum();
        let total_bc: f64 = segments.iter().map(|g| g.sum_bc).sum();
        let mut vals = vec![v("Fv,Ed", fv, "kN"), v("Fv,Rd", rd, "kN")];
        let checks = match method {
            RackingMethod::A => {
                vals.extend([
                    v("Ff,Rd (×1,2)", ff_rd, "kN"),
                    v("Σbi·ci", total_bc, "m"),
                    v("s", sh.spacing, "mm"),
                    v("fețe", faces.len() as f64, ""),
                ]);
                vec![CheckResult::new(
                    "EC5 9.2.4.2 (9.20)–(9.22)",
                    "Diafragma peretelui (metoda A): Fv,Ed ≤ Fv,Rd",
                    u,
                    vals,
                )]
            }
            RackingMethod::B => {
                vals.extend([
                    v("Ff,Rd", ff_rd, "kN"),
                    v("Σbi", total_b, "m"),
                    v("s0", s0.unwrap_or(0.0) * 1000.0, "mm"),
                    v("ks", k_s.unwrap_or(0.0), ""),
                    v("fețe", faces.len() as f64, ""),
                ]);
                vec![CheckResult::new(
                    "EC5 9.2.4.3 (9.24)–(9.30), A1",
                    "Diafragma peretelui (metoda B): Fv,Ed ≤ Fv,Rd",
                    u,
                    vals,
                )]
            }
        };
        let seg_w = &segments[worst];
        let per_anchor_h = seg_w.share / (seg_w.x2 - seg_w.x1) * inp.racking.anchor_spacing;
        anchorage(
            &actx,
            &n_end,
            &t_end,
            per_anchor_h,
            &mut members,
            &mut bearings,
            &mut joints,
        );

        let max_u = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
        racking = Some(RackingResult {
            facade_pressure: facade.0,
            facade_force: facade.1,
            wind_action: facade_action,
            method,
            fastener: cap,
            fastener2: cap2,
            s0,
            k_s,
            segments,
            combination: combo,
            f_f_rd: ff_rd,
            f_v_ed: fv,
            f_v_rd: rd,
            checks,
            max_utilization: max_u,
        });
    }

    // ---------------- reguli de alcătuire ----------------
    // NP 005 5.3.1.2(3) leagă distanța de dimensiunile plăcilor de pe fețe: doar la pereții placați
    if sheathed {
        rules.push(CheckResult::new(
            "NP 005 5.3.1.2(3)",
            "Distanța dintre montanți ≤ 65 cm",
            s / 0.65,
            vec![v("s", s * 100.0, "cm"), v("s,max", 65.0, "cm")],
        ));
    }
    let min_dim = [st, tp, bp]
        .iter()
        .map(|m| in_mm(m.section.b).min(in_mm(m.section.h)))
        .fold(f64::INFINITY, f64::min);
    rules.push(CheckResult::new(
        "NP 005 5.3.1.2(4)",
        "Dimensiunea minimă a montanților și tălpilor ≥ 45 mm",
        45.0 / min_dim,
        vec![v("min", min_dim, "mm")],
    ));
    if sheathed {
        let sh = &inp.sheathing;
        let b_net = s * 1000.0 - in_mm(st.section.b);
        let mut faces = vec![(sh.panel, sh.spacing)];
        if sh.sides >= 2 {
            if let Some(f2) = sh.second {
                faces.push((f2.panel, f2.spacing));
            }
        }
        let t_min = faces.iter().map(|f| f.0.t).fold(f64::INFINITY, f64::min);
        rules.push(CheckResult::new(
            "EC5 9.2.4.2(11)",
            "Voalarea plăcii din forfecare: b_net / t ≤ 100",
            b_net / t_min / MAX_PANEL_SLENDERNESS,
            vec![v("b_net", b_net, "mm"), v("t", t_min, "mm")],
        ));
        for (k, (panel, sp)) in faces.iter().enumerate() {
            let lim = max_edge_spacing(panel.fastener.kind);
            rules.push(CheckResult::new(
                "EC5 10.8.2(1)",
                format!(
                    "Distanța dintre tije pe marginile plăcii{}",
                    if faces.len() > 1 {
                        format!(" (fața {})", k + 1)
                    } else {
                        String::new()
                    }
                ),
                sp / lim,
                vec![v("s", *sp, "mm"), v("s,max", lim, "mm")],
            ));
        }
        notes.push(format!(
            "Pe montanții intermediari tijele plăcii la cel mult {:.0} mm (2·s, EC5 9.2.4.2 / 10.8.2).",
            (2.0 * sh.spacing).min(300.0)
        ));
    }

    members.extend(link_member);
    joints.extend(link_joint);
    let max_utilization = members
        .iter()
        .map(|m| m.max_utilization)
        .chain(bearings.iter().map(|b| b.result.max_utilization))
        .chain(lintels.iter().map(|l| l.max_utilization))
        .chain(vierendeels.iter().map(|l| l.result.joint.max_utilization))
        .chain(racking.iter().map(|r| r.max_utilization))
        .chain(bracing.iter().map(|r| r.max_utilization))
        .chain(joints.iter().map(|j| j.report.max_utilization))
        .chain(rules.iter().map(|r| r.utilization))
        .fold(0.0, f64::max);
    let ok = max_utilization <= 1.0 + 1e-9;
    let base_racking = match (&racking, &inp.racking.bracing) {
        (Some(r), _) => BaseRacking::Diaphragm(&r.segments),
        (None, Some(br)) if bracing.is_some() => BaseRacking::Bracing {
            panels: br.panels,
            width: br.panel_width,
            whole: br.whole_wall && inp.length > br.panel_width,
        },
        _ => BaseRacking::None,
    };
    let base = base_reactions(&BaseCtx {
        inp,
        actions: &actions,
        loads: &loads,
        g_idx,
        g_self: self_weight_line(inp),
        point_values: &point_values,
        racking: base_racking,
    });
    Ok(WallAnalysis {
        actions,
        combinations: combos,
        loads,
        source,
        wind: wind_cases,
        load_spacing,
        members,
        linked_studs,
        bearings,
        lintels,
        vierendeels,
        racking,
        bracing,
        joints,
        rules,
        base,
        notes,
        max_utilization,
        ok,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::tests::md_sc1 as md;
    use wc_common::units::{in_kn, in_knm};
    use wc_connections::panel::PanelKind;
    use wc_connections::FastenerKind;
    use wc_loads::wind::{Building, TerrainCategory};
    use wc_loads::ImportanceClass;

    fn wall() -> WallInput {
        WallInput {
            name: "P1".into(),
            height: 2.7,
            length: 5.0,
            stud_spacing: 0.625,
            members: WallMembers {
                stud: md(45.0, 145.0),
                top_plate: md(145.0, 45.0),
                bottom_plate: md(145.0, 45.0),
                lintel: md(90.0, 200.0),
            },
            studs: None,
            end_studs: 2,
            sheathing: WallSheathing {
                sides: 1,
                panel: Sheathing {
                    kind: PanelKind::Osb3,
                    t: 12.0,
                    rho_k: 600.0,
                    fastener: Fastener::new(FastenerKind::NailRing, 2.8, 60.0, 600.0),
                },
                spacing: 150.0,
                panel_width: 1.25,
                second: None,
                similar_slip: true,
            },
            nogging_spacing: None,
            face_links: None,
            frame: WallFrame::Single,
            dead_load: 0.0,
            top_loads: vec![WallActionValue {
                action: 0,
                value: 5.0,
            }],
            eccentricity: 0.0,
            load_spacing: None,
            source: None,
            floor: None,
            floors: vec![],
            point_loads: vec![],
            auto_wind: false,
            wind_zone: None,
            openings: vec![],
            racking: WallRacking {
                enabled: true,
                method: RackingMethod::A,
                facade_area: 0.0,
                forces: vec![],
                seismic_force: 0.0,
                wind_force: 0.0,
                anchor: Fastener::bolt(12.0, 400.0),
                anchor_spacing: 1.0,
                hold_down: Fastener::new(FastenerKind::NailRing, 4.0, 60.0, 600.0),
                hold_down_count: 10,
                hold_down_plate_t: 3.0,
                bracing: None,
            },
            lintel_sls: DeflectionCategory::FloorPlasterFinish,
            top_plate_layers: 1,
            loads_over_studs: false,
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            snow: None,
            wind: None,
        }
    }

    fn stud_w() -> f64 {
        0.045 * 0.145 * 420.0 * GRAVITY / 1000.0
    }

    #[test]
    fn stud_compression_hand_calc() {
        let w = wall();
        let r = analyze_wall(&w).unwrap();
        // S nu încarcă peretele: rămâne doar G
        assert_eq!(r.actions.len(), 1);
        let stud = &r.members[0];
        let n = 1.35 * (5.0 * 0.625 + stud_w() * 2.7);
        assert!((in_kn(stud.forces.n) + n).abs() < 1e-9, "{:?}", stud.forces);
        assert_eq!(stud.x, 0.0);
        // aceeași verificare direct cu EC5: flambaj după axa tare pe 2,7 m
        let mut m2 = w.members.stud.clone();
        m2.stability.l_ef_y = Some(m(2.7));
        let rep = check_member(
            &m2,
            &DesignForces {
                n: kn(-n),
                ..Default::default()
            },
            wc_common::LoadDuration::Permanent,
        );
        assert!((rep.max_utilization - stud.max_utilization).abs() < 1e-9);
        // talpa superioară: q·s²/8
        let tp = &r.members[1];
        assert!((in_knm(tp.forces.m_y) - 1.35 * 5.0 * 0.625 * 0.625 / 8.0).abs() < 1e-9);
        // strivirea tălpii inferioare
        assert!((r.bearings[1].result.force_d - n).abs() < 1e-9);
    }

    #[test]
    fn unsheathed_stud_buckles_about_weak_axis() {
        let mut w = wall();
        w.sheathing.sides = 0;
        w.nogging_spacing = Some(1.35);
        let a = analyze_wall(&w).unwrap();
        let b = analyze_wall(&wall()).unwrap();
        assert!(a.members[0].max_utilization > b.members[0].max_utilization);
    }

    #[test]
    fn stud_stations_wind_and_eccentricity() {
        let st = stud_stations(
            3.0,
            &StudLoads {
                n_top: &[10.0],
                q_wind: &[0.8],
                self_weight: None,
                e: 0.02,
                face: None,
            },
        );
        let (x, f) = &st[5];
        assert!((x - 1.5).abs() < 1e-12);
        let m_exp = 0.8 * 9.0 / 8.0 + 10.0 * 0.02 * 0.5;
        assert!((in_knm(f[0].m_y) - m_exp).abs() < 1e-12);
        assert!((in_kn(st[0].1[0].v_z) - (0.8 * 1.5 + 10.0 * 0.02 / 3.0)).abs() < 1e-12);
    }

    #[test]
    fn wind_on_studs_all_zones() {
        let mut w = wall();
        w.auto_wind = true;
        w.wind = Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 6.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: Some(Building {
                length: 12.0,
                width: 8.0,
            }),
        });
        let r = analyze_wall(&w).unwrap();
        assert_eq!(r.wind.len(), 5);
        // zona A are suctiunea cea mai mare: montantul determinant are vânt de la A
        let wa = r.wind[0].wind.w;
        assert!(wa < 0.0);
        let stud = &r.members[0];
        assert!(
            stud.combination.contains("W perete"),
            "{}",
            stud.combination
        );
        // cu vânt, M la mijloc = 1,5·w·s·h²/8 (vântul conducător)
        let m_mid = 1.5 * wa.abs() * 0.625 * 2.7 * 2.7 / 8.0;
        assert!(in_knm(stud.forces.m_y).abs() <= m_mid + 1e-9);
        assert!(r.max_utilization > 0.0);
    }

    #[test]
    fn racking_method_a_hand_calc() {
        let mut w = wall();
        w.length = 2.5;
        w.height = 2.5;
        w.actions.push(Action::new("W", ActionKind::Wind));
        w.racking.forces = vec![WallActionValue {
            action: 2,
            value: 5.0,
        }];
        let r = analyze_wall(&w).unwrap();
        let rk = r.racking.as_ref().unwrap();
        assert_eq!(rk.segments.len(), 1);
        assert_eq!(rk.segments[0].panels.len(), 2);
        assert!(rk.segments[0].panels.iter().all(|p| p.c == 1.0));
        // Ff,Rd = 1,2 · √(1,1·1,1) · Fv,Rk / 1,3; Fv,Rd = Ff,Rd · 2,5 / 0,15
        let ff = 1.2 * 1.1 * rk.fastener.f_v_rk / 1.3 / 1000.0;
        assert!((rk.f_f_rd - ff).abs() < 1e-9);
        assert!((rk.f_v_rd - ff * 2.5 / 0.15).abs() < 1e-9);
        assert!((rk.f_v_ed - 7.5).abs() < 1e-9);
        // ancorarea: Ft = 7,5 · 2,5 / 2,5 − 1,0·G pe s/2
        let g_end = 5.0 * 0.625 / 2.0 + stud_w() / 2.0 * 2.5;
        assert!(
            (rk.segments[0].f_t_ed - (7.5 - g_end)).abs() < 1e-9,
            "{}",
            rk.segments[0].f_t_ed
        );
        assert_eq!(r.joints.len(), 2);
        // montantul de capăt
        assert!(r.members.iter().any(|m| m.name.contains("capăt")));
    }

    #[test]
    fn global_seismic_force_on_the_wall() {
        let mut w = wall();
        w.length = 2.5;
        w.height = 2.5;
        w.racking.seismic_force = 4.0;
        let r = analyze_wall(&w).unwrap();
        // AE± în combinația seismică: F_v,Ed = 1,0 · 4 kN (fără γ)
        let rk = r.racking.as_ref().unwrap();
        assert!((rk.f_v_ed - 4.0).abs() < 1e-9, "{}", rk.f_v_ed);
        assert!(r.actions.iter().any(|a| a.name == "AE+"));
    }

    fn racked(len: f64, h: f64) -> WallInput {
        let mut w = wall();
        w.length = len;
        w.height = h;
        w.actions.push(Action::new("W", ActionKind::Wind));
        w.racking.forces = vec![WallActionValue {
            action: 2,
            value: 5.0,
        }];
        w
    }

    #[test]
    fn top_plate_layers_and_loads_over_studs() {
        let mut w = wall();
        w.load_spacing = Some(1.0);
        let one = analyze_wall(&w).unwrap();
        w.top_plate_layers = 2;
        let two = analyze_wall(&w).unwrap();
        let m1 = in_knm(one.members[1].forces.m_y);
        assert!((m1 - 1.35 * 5.0 * 1.0 * 0.625 / 4.0).abs() < 1e-9);
        assert!((in_knm(two.members[1].forces.m_y) - m1 / 2.0).abs() < 1e-9);
        w.loads_over_studs = true;
        let over = analyze_wall(&w).unwrap();
        assert_eq!(in_knm(over.members[1].forces.m_y), 0.0);
        // montantul de sub căprior ia tot q·a
        assert!((in_kn(over.members[0].forces.n) + 1.35 * (5.0 + stud_w() * 2.7)).abs() < 1e-9);
    }

    #[test]
    fn different_faces_method_a() {
        let one = analyze_wall(&racked(2.5, 2.5)).unwrap();
        let r1 = one.racking.unwrap().f_v_rd;
        let mut w = racked(2.5, 2.5);
        w.sheathing.sides = 2;
        let same = analyze_wall(&w).unwrap().racking.unwrap().f_v_rd;
        assert!((same - 2.0 * r1).abs() < 1e-9);
        // fața 2: aceleași plăci, dar tije la 300 mm → capacitate 1/2; se adaugă 75% din ea
        w.sheathing.second = Some(SecondFace {
            panel: w.sheathing.panel,
            spacing: 300.0,
        });
        let diff = analyze_wall(&w).unwrap().racking.unwrap();
        assert!((diff.f_v_rd - (r1 + 0.75 * r1 / 2.0)).abs() < 1e-9);
        assert!(diff.fastener2.is_some());
        w.sheathing.similar_slip = false;
        let d50 = analyze_wall(&w).unwrap().racking.unwrap().f_v_rd;
        assert!((d50 - (r1 + 0.5 * r1 / 2.0)).abs() < 1e-9);
    }

    #[test]
    fn method_b_hand_calc() {
        let mut w = racked(2.5, 2.5);
        w.racking.method = RackingMethod::B;
        let r = analyze_wall(&w).unwrap();
        let rk = r.racking.as_ref().unwrap();
        // s0 = 9,7·2,8/350 m; ks = 1/(0,86·0,15/s0 + 0,57); kd = b/h = 1
        let s0 = 9.7 * 2.8 / 350.0;
        let ks = 1.0 / (0.86 * 0.15 / s0 + 0.57);
        assert!((rk.s0.unwrap() - s0).abs() < 1e-12);
        assert!((rk.k_s.unwrap() - ks).abs() < 1e-12);
        // q_i = G pe talpă + greutatea peretelui (γ = 1,0)
        let q = 5.0 + stud_w() / 0.625 * 2.5;
        let kiq = 1.0 + (0.083 * q - 0.0008 * q * q) * (2.4f64 / 2.5).powf(0.4);
        let seg = &rk.segments[0];
        assert!((seg.k_d.unwrap() - 1.0).abs() < 1e-12);
        assert!(
            (seg.k_iq.unwrap() - kiq).abs() < 1e-9,
            "{:?} {kiq}",
            seg.k_iq
        );
        let ff = 1.1 * rk.fastener.f_v_rk / 1.3 / 1000.0;
        assert!((rk.f_f_rd - ff).abs() < 1e-12);
        assert!((rk.f_v_rd - ff * 2.5 / s0 * kiq * ks).abs() < 1e-9);
        // două fețe la metoda B: kn = 1,5
        w.sheathing.sides = 2;
        let two = analyze_wall(&w).unwrap().racking.unwrap();
        assert!((two.f_v_rd - 1.5 * rk.f_v_rd).abs() < 1e-9);
    }

    #[test]
    fn drawn_studs_use_largest_gap() {
        let mut w = wall();
        w.openings = vec![WallOpening {
            x: 2.0,
            width: 1.0,
            height: 1.5,
            king_studs: 1,
            jack_studs: 1,
            sill: 0.0,
            vierendeel: None,
        }];
        // gap de 0,8 m între 0,6 și 1,4; peste gol (1,9 → 3,0) nu contează
        w.studs = Some(vec![0.0, 0.6, 1.4, 1.9, 3.0, 3.6, 4.2, 4.955]);
        assert!((effective_spacing(&w) - 0.8).abs() < 1e-12);
        let r = analyze_wall(&w).unwrap();
        let n = 1.35 * (5.0 * 0.8 + stud_w() * 2.7);
        assert!((in_kn(r.members[0].forces.n) + n).abs() < 1e-9);
    }

    #[test]
    fn narrow_panels_do_not_count() {
        let mut w = wall();
        w.length = 3.0; // 1,25 + 1,25 + 0,5: 0,5 < h/4 = 0,675
        w.actions.push(Action::new("W", ActionKind::Wind));
        w.racking.forces = vec![WallActionValue {
            action: 2,
            value: 2.0,
        }];
        let r = analyze_wall(&w).unwrap();
        let seg = &r.racking.as_ref().unwrap().segments[0];
        assert_eq!(seg.panels.len(), 3);
        assert!(!seg.panels[2].counts);
        // b = 1,25 < b0 = 1,35 → c = 1,25/1,35
        assert!((seg.sum_bc - 2.0 * 1.25 * 1.25 / 1.35).abs() < 1e-9);
    }

    #[test]
    fn opening_lintel_and_segments() {
        let mut w = wall();
        w.openings = vec![WallOpening {
            x: 2.0,
            width: 1.0,
            height: 1.5,
            king_studs: 1,
            jack_studs: 1,
            sill: 0.0,
            vierendeel: None,
        }];
        w.actions.push(Action::new("W", ActionKind::Wind));
        w.racking.forces = vec![WallActionValue {
            action: 2,
            value: 2.0,
        }];
        let r = analyze_wall(&w).unwrap();
        let l = &r.lintels[0];
        assert!((l.span - 1.045).abs() < 1e-12);
        let lt_w = 0.09 * 0.2 * 420.0 * GRAVITY / 1000.0;
        assert!((l.q_per_action[0] - (5.0 + lt_w)).abs() < 1e-9);
        // stația determinantă: la mijloc M = 1,35·q·L²/8, la reazem V = 1,35·q·L/2
        let q = 1.35 * (5.0 + lt_w);
        let f = &l.uls.forces;
        assert!(
            (in_knm(f.m_y) - q * 1.045 * 1.045 / 8.0).abs() < 1e-9
                || (in_kn(f.v_z) - q * 1.045 / 2.0).abs() < 1e-9
        );
        assert!(!l.sls.is_empty());
        let segs = &r.racking.as_ref().unwrap().segments;
        assert_eq!(segs.len(), 2);
        assert!((segs[0].x2 - 2.0).abs() < 1e-12 && (segs[1].x1 - 3.0).abs() < 1e-12);
        assert!(r
            .members
            .iter()
            .any(|m| m.name.starts_with("Montanți scurți")));
    }

    #[test]
    fn loads_from_truss() {
        let truss: TrussInput = serde_json::from_value(serde_json::json!({
            "name": "F1",
            "truss": { "kind": "roof", "web": "fink", "span": 9, "slope_deg": 30, "overhang": 0.5, "panels": 6 },
            "members": {
                "top_chord": { "material": "C24", "section": { "b": 80, "h": 180 }, "service_class": "SC2" },
                "bottom_chord": { "material": "C24", "section": { "b": 80, "h": 160 }, "service_class": "SC2" },
                "diagonal": { "material": "C24", "section": { "b": 80, "h": 120 }, "service_class": "SC2" },
                "vertical": { "material": "C24", "section": { "b": 80, "h": 120 }, "service_class": "SC2" },
                "collar": { "material": "C24", "section": { "b": 80, "h": 160 }, "service_class": "SC2" }
            },
            "spacing": 1.0,
            "roof_dead_load": 0.6,
            "ceiling_dead_load": 0.3,
            "auto_snow": false,
            "auto_wind": false,
            "actions": [
                { "name": "G", "kind": "permanent" },
                { "name": "S", "kind": "snow" }
            ]
        }))
        .unwrap();
        let tr = analyze_truss(&truss).unwrap();
        let g_truss = tr.action_reactions[0][0][1];
        let mut w = wall();
        w.top_loads.clear();
        w.source = Some(WallSource::Truss {
            truss: Box::new(truss),
            side: WallSide::Left,
        });
        let r = analyze_wall(&w).unwrap();
        let src = r.source.as_ref().unwrap();
        assert_eq!(src.spacing, 1.0);
        assert!((r.loads[0].q_top - g_truss).abs() < 1e-9);
        // fermele la 1,0 m > s = 0,625: montantul ia q·a
        assert_eq!(r.load_spacing, Some(1.0));
        let n = 1.35 * (g_truss * 1.0 + stud_w() * 2.7);
        assert!((in_kn(r.members[0].forces.n) + n).abs() < 1e-9);
    }

    #[test]
    fn posts_of_a_purlin_on_an_interior_wall() {
        use crate::roof::tests::{geom, input};
        let mut g = geom();
        g.frame_bays = 2; // 3 popi la 4 m
        let roof = input(g);
        let rr = analyze_purlin_roof(&roof).unwrap();
        let pmax = rr.purlins[0]
            .posts
            .iter()
            .map(|p| -p.n_per_action[0])
            .fold(0.0, f64::max);
        let mut w = paeco();
        w.top_loads.clear();
        w.length = 8.0;
        w.source = Some(WallSource::RoofPosts {
            roof: Box::new(roof),
            purlin: PostLine::Ridge,
        });
        let r = analyze_wall(&w).unwrap();
        // popul cel mai încărcat, ca forță concentrată la 4 m
        assert_eq!(r.load_spacing, Some(4.0));
        assert!((r.loads[0].q_top - pmax / 4.0).abs() < 1e-9);
        assert!(r.source.unwrap().label.contains("popii"));
        // fără pană intermediară
        if let Some(WallSource::RoofPosts { purlin, .. }) = &mut w.source {
            *purlin = PostLine::Intermediate;
        }
        assert!(analyze_wall(&w).is_err());
    }

    fn paeco() -> WallInput {
        let mut w = wall();
        w.height = 2.5;
        w.length = 4.0;
        w.stud_spacing = 1.0;
        w.members.stud = md(45.0, 100.0);
        w.members.top_plate = md(100.0, 45.0);
        w.members.bottom_plate = md(100.0, 45.0);
        w.sheathing.sides = 0;
        w.nogging_spacing = Some(0.71);
        w.frame = WallFrame::Double {
            thickness: 400.0,
            studs_per_face: 2,
        };
        w.top_loads = vec![WallActionValue {
            action: 0,
            value: 20.0,
        }];
        w
    }

    fn paeco_w() -> f64 {
        2.0 * 0.045 * 0.100 * 420.0 * GRAVITY / 1000.0
    }

    #[test]
    fn double_frame_splits_load_on_faces() {
        let w = paeco();
        let r = analyze_wall(&w).unwrap();
        let st = &r.members[0];
        // o față: 2 montanți 45×100, jumătate din q·s
        assert!(st.name.contains("2 pe o față"));
        let n = 1.35 * (20.0 * 1.0 * 0.5 + paeco_w() * 2.5);
        assert!(
            (in_kn(st.forces.n) + n).abs() < 1e-9,
            "{}",
            in_kn(st.forces.n)
        );
        // fără placare: nicio regulă de 65 cm
        assert!(r.rules.iter().all(|c| !c.reference.contains("5.3.1.2(3)")));
        // excentricitate 75 mm, d = 300 mm → 75% pe fața încărcată
        let mut w2 = w.clone();
        w2.eccentricity = 75.0;
        let r2 = analyze_wall(&w2).unwrap();
        let n2 = 1.35 * (20.0 * 0.75 + paeco_w() * 2.5);
        assert!((in_kn(r2.members[0].forces.n) + n2).abs() < 1e-9);
        // talpa superioară: q pe fața încărcată, simplu rezemată pe lățimea modulului
        assert!((in_knm(r2.members[1].forces.m_y) - 1.35 * 20.0 * 0.75 / 8.0).abs() < 1e-9);
    }

    pub(crate) fn paeco_links() -> crate::wall::links::FaceLinks {
        crate::wall::links::FaceLinks {
            member: md(50.0, 50.0),
            spacing: None,
            fastener: Fastener::new(FastenerKind::Screw, 6.0, 100.0, 800.0),
            count: 2,
            a1: 50.0,
            a3: 25.0,
            skip_spacing: false,
            k_r: None,
            braced: false,
        }
    }

    #[test]
    fn face_links_make_studs_work_together() {
        let mut w = paeco();
        w.auto_wind = true;
        w.wind = Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 6.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: Some(Building {
                length: 12.0,
                width: 8.0,
            }),
        });
        let free = analyze_wall(&w).unwrap();
        assert!(free.linked_studs.is_none());
        w.face_links = Some(paeco_links());
        let r = analyze_wall(&w).unwrap();
        let ls = r.linked_studs.as_ref().unwrap();
        // 0,71 m pe 2,5 m → 4 câmpuri; rigiditatea între fețe separate și conlucrare completă
        assert_eq!(ls.model.panels, 4);
        assert!((ls.spacing - 0.625).abs() < 1e-9);
        assert!(ls.model.ei_separate < ls.model.ei_eff && ls.model.ei_eff < ls.model.ei_full);
        assert!(ls.lambda_ef <= ls.lambda_face + 1e-9 && ls.l_ef >= ls.spacing);
        let st = &r.members[0];
        assert!(st.name.contains("legați"), "{}", st.name);
        // flambaj ⊥ perete între șipci: montantul lucrează mai bine decât fața singură
        assert!(
            st.max_utilization < free.members[0].max_utilization,
            "{} vs {}",
            st.max_utilization,
            free.members[0].max_utilization
        );
        // șipcile și prinderea lor apar în rezultate
        assert!(r.members.iter().any(|m| m.name == "Șipcile dintre fețe"));
        let j = r
            .joints
            .iter()
            .find(|j| j.name == "Prinderea șipcii de montant")
            .unwrap();
        assert!(j.report.max_utilization > 0.0);
        let mut wb = w.clone();
        wb.face_links.as_mut().unwrap().braced = true;
        let rb = analyze_wall(&wb).unwrap();
        // fețe ținute la fiecare șipcă: flambaj ⊥ perete între șipci
        assert!(rb.members[0].max_utilization < st.max_utilization);
        assert!((rb.linked_studs.as_ref().unwrap().l_ef - 0.625).abs() < 1e-9);
        // talpa superioară rămâne a doua în listă
        assert_eq!(r.members[1].name, free.members[1].name);
    }

    #[test]
    fn face_links_ignored_on_single_frame() {
        let mut w = wall();
        w.face_links = Some(paeco_links());
        let r = analyze_wall(&w).unwrap();
        assert!(r.linked_studs.is_none());
    }

    fn braced(member: BracingMember, fastener: Fastener, count: usize) -> WallInput {
        let mut w = paeco();
        w.actions.push(Action::new("W", ActionKind::Wind));
        w.racking.forces = vec![WallActionValue {
            action: 2,
            value: 6.0,
        }];
        w.racking.bracing = Some(WallBracing {
            member,
            panels: 2,
            panel_width: 1.0,
            faces: 1,
            bays: 1,
            fastener,
            fastener_count: count,
            whole_wall: false,
            module_joint: None,
        });
        w
    }

    #[test]
    fn timber_diagonal_bracing() {
        let w = braced(
            BracingMember::Timber {
                member: md(45.0, 100.0),
            },
            Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
            4,
        );
        let r = analyze_wall(&w).unwrap();
        assert!(r.racking.is_none());
        let b = r.bracing.unwrap();
        let l = 1.0_f64.hypot(2.5);
        assert!((b.length - l).abs() < 1e-9);
        // 2 diagonale active, Fh = 1,5·6 = 9 kN
        assert!((b.f_h_ed - 9.0).abs() < 1e-9);
        assert!((b.f_d_ed - 9.0 / (2.0 / l)).abs() < 1e-9);
        assert!((b.f_vert_ed - 9.0 * 2.5 / 2.0).abs() < 1e-9);
        let d = b.diagonal.unwrap();
        assert!((in_kn(d.forces.n).abs() - b.f_d_ed).abs() < 1e-9);
        assert!(r.joints.iter().any(|j| j.name == "Prinderea diagonalei"));
        assert!(r.joints.iter().any(|j| j.name == "Ancoraj la răsturnare"));
    }

    #[test]
    fn whole_wall_bracing_checks_module_joints() {
        let mut w = braced(
            BracingMember::Timber {
                member: md(45.0, 100.0),
            },
            Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
            4,
        );
        w.length = 4.0;
        let per_panel = analyze_wall(&w).unwrap().bracing.unwrap().f_vert_ed;
        if let Some(b) = &mut w.racking.bracing {
            b.whole_wall = true;
            b.module_joint = Some(ModuleJoint {
                fastener: Fastener::new(FastenerKind::Screw, 8.0, 100.0, 800.0),
                spacing: 0.4,
            });
        }
        let r = analyze_wall(&w).unwrap();
        let b = r.bracing.unwrap();
        // consola întreagă: Fh·h/(L·2 fețe)
        assert!((b.f_vert_ed - 9.0 * 2.5 / (4.0 * 2.0)).abs() < 1e-9);
        assert!(b.f_vert_ed < per_panel);
        let j = r
            .joints
            .iter()
            .find(|j| j.name == "Îmbinarea dintre module")
            .unwrap();
        assert_eq!(j.spec.per_row, 6);
        assert!(j.report.max_utilization > 0.0);
        assert!(b.max_utilization >= j.report.max_utilization);
    }

    #[test]
    fn strap_bracing_checks_strap() {
        let w = braced(
            BracingMember::Strap {
                strap: wc_connections::joint::Strap {
                    width: 40.0,
                    t: 2.0,
                    hole_d: 5.0,
                    holes_across: 2,
                    f_u: 360.0,
                },
            },
            Fastener::new(FastenerKind::NailRing, 4.0, 50.0, 600.0),
            10,
        );
        let r = analyze_wall(&w).unwrap();
        let b = r.bracing.unwrap();
        assert!(b.diagonal.is_none());
        let j = r
            .joints
            .iter()
            .find(|j| j.name == "Prinderea diagonalei")
            .unwrap();
        assert!(j
            .report
            .cases
            .iter()
            .flat_map(|c| c.checks.iter())
            .any(|c| c.reference.contains("1993")));
    }

    #[test]
    fn zigzag_bracing_uses_bay_geometry() {
        let mut w = braced(
            BracingMember::Timber {
                member: md(50.0, 100.0),
            },
            Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
            2,
        );
        if let Some(b) = &mut w.racking.bracing {
            b.bays = 4;
            b.panel_width = 0.4;
        }
        let r = analyze_wall(&w).unwrap();
        let b = r.bracing.unwrap();
        let l = 0.4_f64.hypot(2.5 / 4.0);
        assert!((b.length - l).abs() < 1e-9);
        assert!((b.f_d_ed - 9.0 / (2.0 * 0.4 / l)).abs() < 1e-9);
        // montanții: momentul de răsturnare pe toată înălțimea, Fh·h/b
        assert!((b.f_vert_ed - 9.0 * 2.5 / (0.4 * 2.0)).abs() < 1e-9);
    }

    #[test]
    fn interior_wall_under_continuous_floor() {
        use crate::floor::{FloorInput, FloorKind, FloorLoad};
        let fl = FloorInput {
            name: "PL1".into(),
            kind: FloorKind::Joists,
            joist: md(50.0, 200.0),
            spans: vec![3.0, 3.0],
            spacing: 0.6,
            loads: vec![FloorLoad {
                action: 1,
                value: 1.5,
            }],
            line_loads: vec![],
            posts: None,
            sls: DeflectionCategory::FloorTimberFinish,
            vibration: None,
            deck: None,
            walls: vec![],
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("Q", ActionKind::ImposedResidential),
            ],
        };
        let mut w = paeco();
        w.top_loads.clear();
        w.floor = Some(WallFloor {
            floor: Box::new(fl),
            side: WallSide::Left,
            support: Some(1),
            on_face: true,
            ledger: None,
        });
        // grindă continuă pe 2 deschideri egale: reazemul din mijloc ≈ 1,25·q·l
        // (puțin mai puțin, din deformația din forfecare a grinzii)
        let r = analyze_wall(&w).unwrap();
        let qi = r.actions.iter().position(|a| a.name == "Q").unwrap();
        let q = r.loads[qi].q_top;
        assert!((q / (1.25 * 1.5 * 3.0) - 1.0).abs() < 0.01, "{q}");
        // reazem inexistent
        if let Some(f) = &mut w.floor {
            f.support = Some(2);
        }
        assert!(analyze_wall(&w).is_err());
    }

    #[test]
    fn plan_beam_carries_upper_wall() {
        use crate::beam_analysis::{BeamElement, SlsOptions};
        use crate::building::plan_beam::{analyze_plan_beam, BeamWallLoad, PlanBeamInput};
        use wc_statics::{BeamModel, SupportKind};
        let mut up = paeco();
        up.top_loads.clear();
        up.auto_wind = false;
        up.length = 2.0;
        let (_, q) = base_loads(&up).unwrap();
        let el = BeamElement {
            name: "G1".into(),
            member: md(160.0, 240.0),
            beam: BeamModel {
                spans: vec![wc_common::units::m(4.0)],
                supports: vec![SupportKind::Pinned, SupportKind::Roller],
                cantilever_left: None,
                cantilever_right: None,
                slope_deg: 0.0,
                hinges: vec![],
            },
            tributary_width: None,
            self_weight: false,
            auto_snow: false,
            auto_wind: None,
            auto_seismic: false,
            loads: vec![],
            sls: SlsOptions {
                category: DeflectionCategory::FloorTimberFinish,
                provisional: false,
                precamber: wc_common::units::mm(0.0),
            },
            panel: None,
            deck: None,
        };
        let r = analyze_plan_beam(&PlanBeamInput {
            element: el,
            walls: vec![BeamWallLoad {
                wall: Box::new(up),
                x1: 0.0,
                x2: 2.0,
            }],
            floors: vec![],
            actions: vec![Action::new("G", ActionKind::Permanent)],
        })
        .unwrap();
        // q pe 0–2 m dintr-o deschidere de 4 m: R_st = q·2·3/4, R_dr = q·2·1/4
        let (l, rr) = r.reactions[0];
        assert!((l - q[0] * 1.5).abs() < 1e-3 * q[0], "{l} {}", q[0]);
        assert!((rr - q[0] * 0.5).abs() < 1e-3 * q[0]);
        assert_eq!(r.loads.len(), 1);
    }

    #[test]
    fn plan_steel_beam_carries_upper_wall() {
        use crate::building::plan_beam::{
            analyze_plan_steel_beam, BeamWallLoad, PlanSteelBeamInput,
        };
        use wc_steel::beam::{LateralRestraint, SteelBeam};
        let mut up = paeco();
        up.top_loads.clear();
        up.auto_wind = false;
        up.length = 2.0;
        let (_, q) = base_loads(&up).unwrap();
        let r = analyze_plan_steel_beam(&PlanSteelBeamInput {
            beam: SteelBeam {
                name: "GM1".into(),
                profile: "IPE 200".into(),
                grade: wc_steel::SteelGrade::S235,
                span: 4.0,
                restraint: LateralRestraint::Ends,
                load_position: wc_steel::LoadPosition::Top,
                self_weight: true,
                limit_total: 250.0,
                limit_variable: 300.0,
                loads: vec![],
                bearing: 100.0,
                torsion_restrained: false,
            },
            walls: vec![BeamWallLoad {
                wall: Box::new(up),
                x1: 0.0,
                x2: 2.0,
            }],
            floors: vec![],
            actions: vec![Action::new("G", ActionKind::Permanent)],
        })
        .unwrap();
        let g = r.analysis.self_weight;
        let (l, rr) = r.reactions[0];
        assert!((l - q[0] * 1.5 - 2.0 * g).abs() < 1e-6, "{l}");
        assert!((rr - q[0] * 0.5 - 2.0 * g).abs() < 1e-6);
        assert!(r.analysis.max_utilization > 0.0);
    }

    #[test]
    fn beam_reaction_on_studs() {
        let mut w = paeco();
        w.point_loads = vec![WallPointLoad {
            name: "reazemul grinzii G1".into(),
            x: 2.0,
            studs: 2,
            carried: false,
            values: vec![WallActionValue {
                action: 0,
                value: 20.0,
            }],
        }];
        let r = analyze_wall(&w).unwrap();
        let m = r
            .members
            .iter()
            .find(|m| m.name.starts_with("Montanți sub reazemul grinzii G1"))
            .unwrap();
        // N_d ≥ 1,35·20/2 (jumătate pe o față la cadrul dublu)
        assert!(-in_kn(m.forces.n) > 1.35 * 10.0, "{:?}", m.forces.n);
        assert!(r.bearings.iter().any(|b| b.name.contains("G1")));
    }

    #[test]
    fn upper_wall_standing_on_floor() {
        use crate::floor::{analyze_floor, FloorInput, FloorKind, FloorLoad, FloorWallLoad};
        let mut up = paeco();
        up.top_loads.clear();
        up.auto_wind = false;
        let (_, q) = base_loads(&up).unwrap();
        let qg = q[0];
        assert!(qg > 0.1);
        let mut fl = FloorInput {
            name: "PL".into(),
            kind: FloorKind::Joists,
            joist: md(50.0, 250.0),
            spans: vec![4.0],
            spacing: 0.6,
            loads: vec![FloorLoad {
                action: 1,
                value: 1.5,
            }],
            sls: DeflectionCategory::FloorTimberFinish,
            vibration: None,
            deck: None,
            walls: vec![],
            line_loads: vec![],
            posts: None,
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("Q", ActionKind::ImposedResidential),
            ],
        };
        let g_left = |f: &FloorInput| {
            let r = analyze_floor(f).unwrap();
            r.reactions
                .iter()
                .find(|x| x.action.name == "G")
                .unwrap()
                .left
        };
        let base = g_left(&fl);
        // perpendicular pe grinzi, la mijloc: q·s pe fiecare grindă → q/2 pe metru de reazem
        fl.walls = vec![FloorWallLoad {
            wall: Box::new(up.clone()),
            along: false,
            x: 2.0,
            x1: 0.0,
            x2: 0.0,
        }];
        assert!((g_left(&fl) - base - qg / 2.0).abs() < 1e-3);
        // paralel: o grindă verificată separat, reacțiunile pe metru neschimbate
        fl.walls[0].along = true;
        fl.walls[0].x2 = 4.0;
        let r = analyze_floor(&fl).unwrap();
        assert_eq!(r.groups.len(), 2);
        assert!((g_left(&fl) - base).abs() < 1e-9);
        assert!(r.groups[1].analysis.max_utilization > r.groups[0].analysis.max_utilization);
    }

    #[test]
    fn two_floors_from_both_sides_add_on_top() {
        use crate::floor::{FloorInput, FloorKind, FloorLoad};
        let fl = |name: &str, span: f64| FloorInput {
            name: name.into(),
            kind: FloorKind::Joists,
            joist: md(50.0, 200.0),
            spans: vec![span],
            spacing: 0.6,
            loads: vec![FloorLoad {
                action: 1,
                value: 1.5,
            }],
            sls: DeflectionCategory::FloorTimberFinish,
            vibration: None,
            deck: None,
            walls: vec![],
            line_loads: vec![],
            posts: None,
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("Q", ActionKind::ImposedResidential),
            ],
        };
        let wf = |f: FloorInput, side: WallSide| WallFloor {
            floor: Box::new(f),
            side,
            support: None,
            on_face: false,
            ledger: None,
        };
        let mut w = paeco();
        w.top_loads.clear();
        w.floor = Some(wf(fl("PL1", 4.0), WallSide::Right));
        w.floors = vec![wf(fl("PL2", 3.0), WallSide::Left)];
        let r = analyze_wall(&w).unwrap();
        let qi = r.actions.iter().position(|a| a.name == "Q").unwrap();
        // simplu rezemate: q·l/2 din fiecare parte
        let q = r.loads[qi].q_top;
        assert!((q / (1.5 * (4.0 + 3.0) / 2.0) - 1.0).abs() < 0.01, "{q}");
        assert!(r.notes.iter().any(|n| n.contains("PL2")));
    }

    #[test]
    fn floor_on_face_goes_to_inner_face() {
        use crate::floor::{FloorInput, FloorKind, FloorLoad};
        let fl = FloorInput {
            name: "PL1".into(),
            kind: FloorKind::Joists,
            joist: md(50.0, 200.0),
            spans: vec![4.0],
            spacing: 0.6,
            loads: vec![FloorLoad {
                action: 1,
                value: 1.5,
            }],
            line_loads: vec![],
            posts: None,
            sls: DeflectionCategory::FloorTimberFinish,
            vibration: None,
            deck: None,
            walls: vec![],
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("Q", ActionKind::ImposedResidential),
            ],
        };
        let mut w = paeco();
        w.top_loads.clear();
        w.floor = Some(WallFloor {
            floor: Box::new(fl.clone()),
            side: WallSide::Left,
            support: None,
            on_face: false,
            ledger: None,
        });
        // pe talpă: Q = 1,5·4/2 = 3 kN/m, jumătate pe o față
        let r = analyze_wall(&w).unwrap();
        let qi = r.actions.iter().position(|a| a.name == "Q").unwrap();
        assert!((r.loads[qi].q_top - 3.0).abs() < 1e-9);
        // la față: toată pe fața interioară, cu excentricitate, plus rigla de bordaj
        w.floor = Some(WallFloor {
            floor: Box::new(fl),
            side: WallSide::Left,
            support: None,
            on_face: true,
            ledger: Some(FloorLedger {
                member: md(50.0, 200.0),
                fastener: Fastener::new(FastenerKind::Screw, 8.0, 140.0, 800.0),
                count: 4,
                panel_fix: Some(LedgerPanelFix {
                    fastener: Fastener::new(FastenerKind::Screw, 8.0, 100.0, 800.0),
                    per_row: 3,
                    end_t: 50.0,
                }),
            }),
        });
        let r2 = analyze_wall(&w).unwrap();
        let qi = r2.actions.iter().position(|a| a.name == "Q").unwrap();
        assert!((r2.loads[qi].q_face - 3.0).abs() < 1e-9);
        assert!(r2.loads[qi].q_top.abs() < 1e-12);
        let n_face = in_kn(r2.members[0].forces.n).abs();
        let n_top = in_kn(r.members[0].forces.n).abs();
        assert!(n_face > n_top * 1.5, "{n_face} {n_top}");
        assert!(r2
            .members
            .iter()
            .any(|m| m.name == "Rigla de bordaj a planșeului"));
        assert!(r2
            .joints
            .iter()
            .any(|j| j.name == "Prinderea riglei de bordaj"));
        let pj = r2
            .joints
            .iter()
            .find(|j| j.name == "Prinderea panoului de planșeu de riglă")
            .unwrap();
        assert!(pj.report.max_utilization > 0.0);
    }

    #[test]
    fn upper_wall_loads_lower_wall() {
        let mut up = braced(
            BracingMember::Timber {
                member: md(50.0, 100.0),
            },
            Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
            4,
        );
        up.name = "Etaj".into();
        up.top_loads.push(WallActionValue {
            action: 1,
            value: 4.0,
        });
        let mut low = braced(
            BracingMember::Timber {
                member: md(50.0, 100.0),
            },
            Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
            4,
        );
        low.top_loads = vec![WallActionValue {
            action: 0,
            value: 5.0,
        }];
        low.racking.forces.clear();
        low.source = Some(WallSource::Wall {
            wall: Box::new(up.clone()),
        });
        let r = analyze_wall(&low).unwrap();
        let g_self = up.members.stud.weight_per_m() * 2.5 * 4.0 / 1.0
            + 2.0 * (up.members.top_plate.weight_per_m() + up.members.bottom_plate.weight_per_m());
        let gi = r.actions.iter().position(|a| a.name == "G").unwrap();
        let si = r.actions.iter().position(|a| a.name == "S").unwrap();
        assert!((r.loads[gi].q_top - (5.0 + 20.0 + g_self)).abs() < 1e-9);
        assert!((r.loads[si].q_top - 4.0).abs() < 1e-9);
        // forța din planul peretelui de sus ajunge la partea superioară, cu brațul h_jos + h_sus
        let wi = r
            .actions
            .iter()
            .position(|a| a.name == "W ∥ perete")
            .unwrap();
        assert!((r.loads[wi].h - 6.0).abs() < 1e-9);
        assert!((r.loads[wi].h_ot - 6.0).abs() < 1e-9);
        assert!((r.source.as_ref().unwrap().wind_h - 6.0).abs() < 1e-9);
        let b = r.bracing.unwrap();
        assert!((b.f_h_ed - 1.5 * 6.0).abs() < 1e-9);
    }

    #[test]
    fn paeco_opening_with_vierendeel_lintel() {
        use crate::wall::vierendeel::{VierendeelJoint, VierendeelScrews, VierendeelSpec};
        let mut w = paeco();
        w.length = 5.0;
        w.height = 3.0;
        w.openings = vec![WallOpening {
            x: 1.5,
            width: 1.8,
            height: 2.1,
            king_studs: 1,
            jack_studs: 1,
            sill: 0.0,
            vierendeel: Some(VierendeelSpec {
                depth: 0.85,
                panels: 3,
                chord: md(100.0, 50.0),
                chord_layers: 2,
                post: md(100.0, 100.0),
                joint: VierendeelJoint::Screwed,
                screws: Some(VierendeelScrews {
                    fastener: Fastener::new(FastenerKind::Screw, 8.0, 200.0, 800.0),
                    per_row: 2,
                    lever: 60.0,
                }),
                diagonals: None,
                bottom_chord: None,
                over_modules: None,
                upper_rows: vec![],
                bottom_chord_layers: None,
                mid_chord_layers: None,
            }),
        }];
        let r = analyze_wall(&w).unwrap();
        assert!(r.lintels.is_empty());
        assert_eq!(r.vierendeels.len(), 1);
        let v = &r.vierendeels[0].result;
        assert!((v.span - (1.8 + 0.045)).abs() < 1e-9);
        assert!(r
            .members
            .iter()
            .any(|m| m.name.starts_with("Talpa de sus a buiandrugului")));
        assert!(r
            .members
            .iter()
            .any(|m| m.name.starts_with("Montanți scurți")));
        assert!(r.rules.iter().any(|c| c.title.contains("Vierendeel")));
        // două rânduri suprapuse: talpa dintre ele apare în lista pieselor
        let mut w2 = w.clone();
        if let Some(vs) = w2.openings[0].vierendeel.as_mut() {
            vs.depth = 0.4;
            vs.upper_rows = vec![crate::wall::vierendeel::VierendeelRow::new(0.35)];
        }
        let r2 = analyze_wall(&w2).unwrap();
        assert_eq!(r2.vierendeels[0].result.rows, 2);
        assert!(r2
            .members
            .iter()
            .any(|m| m.name.starts_with("Tălpile dintre rândurile")));
    }

    #[test]
    fn point_loads_reach_the_wall_below_once() {
        let mut up = wall();
        let g = |q: &[f64]| q[0];
        let q0 = g(&base_loads(&up).unwrap().1);
        up.point_loads = vec![WallPointLoad {
            name: "Grindă".into(),
            x: 1.0,
            studs: 2,
            carried: false,
            values: vec![WallActionValue {
                action: 0,
                value: 6.0,
            }],
        }];
        let q1 = g(&base_loads(&up).unwrap().1);
        assert!((q1 - q0 - 6.0 / up.length).abs() < 1e-9);
        up.point_loads[0].carried = true;
        assert!((g(&base_loads(&up).unwrap().1) - q0).abs() < 1e-9);
    }

    #[test]
    fn structure_wind_acts_together_with_the_facade() {
        let mut w = wall();
        w.racking.facade_area = 10.0;
        w.racking.enabled = true;
        w.wind = Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 6.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: None,
        });
        let h = |w: &WallInput| {
            let r = analyze_wall(w).unwrap();
            r.loads.iter().map(|l| l.h).fold(0.0, f64::max)
        };
        let h0 = h(&w);
        assert!(h0 > 0.0);
        w.racking.wind_force = 4.0;
        assert!((h(&w) - h0 - 4.0).abs() < 1e-9);
    }

    #[test]
    fn equivalent_udl_covers_moment_and_shear() {
        // o forță la mijloc: 2P/L; două la treimi: M = P·L/3 → 8/3·P/L
        assert!((equivalent_udl(&[(1.0, 3.0)], 2.0) - 3.0).abs() < 1e-9);
        assert!((equivalent_udl(&[(1.0, 3.0), (2.0, 3.0)], 3.0) - 8.0 / 3.0).abs() < 1e-9);
        // lângă reazem hotărăște tăierea
        assert!((equivalent_udl(&[(0.1, 4.0)], 2.0) - 2.0 * 3.8 / 2.0).abs() < 1e-9);
        assert_eq!(equivalent_udl(&[], 2.0), 0.0);
        assert!(equivalent_udl(&[(1.0, -3.0)], 2.0) < 0.0);
    }

    #[test]
    fn point_load_over_an_opening_goes_to_the_lintel() {
        let mut w = wall();
        w.openings = vec![WallOpening {
            x: 2.0,
            width: 1.0,
            height: 2.0,
            king_studs: 1,
            jack_studs: 1,
            sill: 0.0,
            vierendeel: None,
        }];
        let before = analyze_wall(&w).unwrap();
        let o = w.openings[0].clone();
        let at = |x: f64| WallPointLoad {
            name: "Căprior".into(),
            x,
            studs: 1,
            carried: false,
            values: vec![WallActionValue {
                action: 0,
                value: 5.0,
            }],
        };
        w.point_loads = vec![at(o.x + o.width / 2.0)];
        let r = analyze_wall(&w).unwrap();
        let (q0, q1) = (&before.lintels[0].q_per_action, &r.lintels[0].q_per_action);
        assert!((q1[0] - q0[0] - 2.0 * 5.0 / r.lintels[0].span).abs() < 1e-9);
        assert!(r.members.iter().all(|m| !m.name.contains("Căprior")));
        // alături de gol, buiandrugul rămâne neschimbat
        w.point_loads = vec![at(o.x + o.width + 0.6)];
        let r = analyze_wall(&w).unwrap();
        assert_eq!(&r.lintels[0].q_per_action, q0);
        assert!(r.members.iter().any(|m| m.name.contains("Căprior")));
    }

    #[test]
    fn base_reactions_hand_calc() {
        let mut w = wall();
        w.length = 2.5;
        w.height = 2.5;
        w.actions.push(Action::new("W", ActionKind::Wind));
        w.racking.forces = vec![WallActionValue {
            action: 2,
            value: 5.0,
        }];
        let r = analyze_wall(&w).unwrap();
        let b = &r.base;
        let g = r.actions.iter().position(|a| a.name == "G").unwrap();
        let wi = r.actions.iter().position(|a| a.name == "W").unwrap();
        let gs = self_weight_line(&w);
        assert!((b.actions[g].n - (5.0 + gs)).abs() < 1e-9);
        assert!(b.actions[g].v.abs() < 1e-12);
        assert!((b.actions[wi].v - 5.0).abs() < 1e-9);
        assert!((b.actions[wi].m - 12.5).abs() < 1e-9);
        // un singur panou plin pe toată lungimea: ±T = F·h / L
        assert_eq!(b.anchors.len(), 1);
        assert!(
            (b.anchors[0].t[wi] - 5.0).abs() < 1e-9,
            "{:?}",
            b.anchors[0]
        );
        let nmax = b
            .envelopes
            .iter()
            .find(|e| e.group == "SLU fundamentală" && e.extreme == "N max")
            .unwrap();
        assert!((nmax.n - 1.35 * (5.0 + gs)).abs() < 1e-9, "{nmax:?}");
        let vmax = b
            .envelopes
            .iter()
            .find(|e| e.group == "SLU fundamentală" && e.extreme == "V max")
            .unwrap();
        assert!((vmax.v - 7.5).abs() < 1e-9);
        let nmin = b
            .envelopes
            .iter()
            .find(|e| e.group == "SLU fundamentală" && e.extreme == "N min")
            .unwrap();
        assert!((nmin.n - (5.0 + gs)).abs() < 1e-9);
        let qp = b
            .envelopes
            .iter()
            .find(|e| e.group == "SLS cvasipermanentă" && e.extreme == "N max")
            .unwrap();
        assert!((qp.n - (5.0 + gs)).abs() < 1e-9);
        // fără vânt cu ridicare, N min SLU = 1·G (γG,inf, fără variabile)
        let mut w2 = wall();
        w2.racking.enabled = false;
        w2.top_loads.push(WallActionValue {
            action: 1,
            value: 2.0,
        });
        let r2 = analyze_wall(&w2).unwrap();
        let nmin2 = r2
            .base
            .envelopes
            .iter()
            .find(|e| e.group == "SLU fundamentală" && e.extreme == "N min")
            .unwrap();
        assert!(
            (nmin2.n - (5.0 + self_weight_line(&w2))).abs() < 1e-9,
            "{nmin2:?}"
        );
    }

    #[test]
    fn point_load_on_action_without_line_load() {
        // Q apare doar în forța concentrată: acțiunea nu trebuie pierdută
        let mut w = wall();
        w.actions
            .push(Action::new("Q", ActionKind::ImposedResidential));
        w.point_loads = vec![WallPointLoad {
            name: "reazemul grinzii".into(),
            x: 1.0,
            studs: 2,
            carried: false,
            values: vec![WallActionValue {
                action: 2,
                value: 20.0,
            }],
        }];
        let r = analyze_wall(&w).unwrap();
        let q = r.actions.iter().position(|a| a.name == "Q").unwrap();
        assert!((r.base.points[0].values[q] - 20.0).abs() < 1e-9);
        let m = r
            .members
            .iter()
            .find(|m| m.name.starts_with("Montanți sub reazemul grinzii"))
            .unwrap();
        // 1,5·20 din Q, plus G
        assert!(-in_kn(m.forces.n) > 30.0, "{:?}", m.forces.n);
    }

    #[test]
    fn base_wind_on_wall_half_to_base() {
        let mut w = wall();
        w.auto_wind = true;
        w.wind = Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 6.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: Some(Building {
                length: 12.0,
                width: 8.0,
            }),
        });
        let r = analyze_wall(&w).unwrap();
        let c = &r.wind[0];
        assert!((r.base.actions[c.action].w - c.wind.w * 2.7 / 2.0).abs() < 1e-9);
    }
}
