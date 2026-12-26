//! Datele de intrare și rezultatele calculului unui perete.

use serde::{Deserialize, Serialize};
use wc_actions::{Action, Combination};
use wc_common::CheckResult;
use wc_connections::panel::{PanelFastenerCapacity, Sheathing};
use wc_connections::Fastener;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{DesignForces, MemberDesign, MemberReport};
use wc_loads::wall_wind::{WallZone, WallZoneWind};
use wc_loads::{SnowSite, WindSite};

use crate::floor::FloorInput;
use crate::joints::sill::SillResult;
use crate::joints::RoofJointResult;
use crate::roof::{PostLine, PurlinRoofInput};
use crate::truss::TrussInput;
use crate::wall::base::WallBaseReactions;
use crate::wall::vierendeel::{VierendeelResult, VierendeelSpec};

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
    /// Rigiditatea peretelui în planul lui, la talpa de sus [kN/mm]: plăcile care contribuie,
    /// cu lunecarea tijelor de pe conturul lor (Kser); fără deformația ancorajelor
    #[serde(default)]
    pub stiffness: f64,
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
