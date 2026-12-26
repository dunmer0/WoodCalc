//! Datele de intrare și rezultatele calculului unei șarpante pe scaune.

use crate::beam_analysis::{AnalysisError, BeamAnalysis, ElementLoad};
use crate::joints::sill::SillResult;
use crate::roof::purlin_lateral::PurlinLateral;
use crate::roof::wall_plate::WallPlateResult;
use crate::workflows::ElementReport;
use serde::{Deserialize, Serialize};
use wc_actions::Action;
use wc_ec5::{DesignForces, MemberDesign, Stability};
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::SnowSite;
use wc_loads::wind::{RoofZone, WindSite};

use super::*;

fn default_brace_angle() -> f64 {
    45.0
}

/// Geometria șarpantei (toate distanțele orizontale, în m).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofGeometry {
    /// Deschiderea între cosoroabe (axele pereților)
    pub span: f64,
    /// Panta acoperișului [°]
    pub slope_deg: f64,
    /// Streașina, măsurată pe orizontală de la cosoroabă
    pub overhang: f64,
    /// Interaxul căpriorilor
    pub rafter_spacing: f64,
    /// Distanța orizontală de la cosoroabă la pana intermediară; `None` = fără pane intermediare
    #[serde(default)]
    pub purlin_x: Option<f64>,
    /// Există pană de coamă (sprijinită pe popi)
    #[serde(default = "wc_common::defaults::yes")]
    pub ridge_purlin: bool,
    /// Distanța dintre scaune (popi) în lungul penei
    pub frame_spacing: f64,
    /// Numărul de deschideri ale penei (pana continuă peste n deschideri)
    pub frame_bays: usize,
    /// Distanța orizontală de la pop la vârful contrafișei, în lungul penei; `None` = fără contrafișe
    #[serde(default)]
    pub brace_offset: Option<f64>,
    /// Unghiul contrafișei față de orizontală [°]
    #[serde(default = "default_brace_angle")]
    pub brace_angle_deg: f64,
    /// Înălțimea popilor pentru pana intermediară și pentru pana de coamă (de la talpă la pană) [m];
    /// dacă lipsește, se calculează din pantă (cota penei față de cosoroabă)
    #[serde(default)]
    pub post_height_purlin: Option<f64>,
    #[serde(default)]
    pub post_height_ridge: Option<f64>,
    /// Cum se înnădește căpriorul la pana intermediară
    #[serde(default)]
    pub rafter_joint: RafterJoint,
    /// Popii în lungul penei, în poziții alese (x de la capătul penei); `None` = popi la distanțe
    /// egale (`frame_spacing` × `frame_bays`), cu contrafișe spre interior
    #[serde(default)]
    pub posts: Option<Vec<PostSpec>>,
    /// Lungimea penei [m]; implicit până la ultimul pop. Ce depășește primul / ultimul pop e consolă.
    #[serde(default)]
    pub purlin_length: Option<f64>,
    /// Poziția primului căprior în lungul penei [m]
    #[serde(default)]
    pub rafter_offset: f64,
    /// Fără pană de coamă: căpriorii sunt articulați între ei la coamă (cadru cu cele două ape,
    /// cu împingere la bază); altfel capătul de sus e liber (consolă, acoperitor)
    #[serde(default)]
    pub ridge_hinge: bool,
    /// Clești între cei doi căpriori (doar cu `ridge_hinge`)
    #[serde(default)]
    pub collar: bool,
    /// Cota cleștilor față de cosoroabă (pe verticală, la axa căpriorului) [m];
    /// `None` = la nivelul penei intermediare
    #[serde(default)]
    pub collar_height: Option<f64>,
    /// Al doilea rând de clești (de ex. la mijlocul căpriorului, peste tirantul de la cosoroabe):
    /// cota față de cosoroabă [m]; `None` = fără
    #[serde(default)]
    pub collar2_height: Option<f64>,
    /// Distanța maximă dintre ancorele cosoroabei [m]
    #[serde(default = "default_anchor_spacing")]
    pub anchor_spacing: f64,
    /// Zăpada atârnată la streașină (CR 1-1-3 6.3, recomandată peste 800 m altitudine):
    /// forță concentrată la capătul căpriorului, pe acțiunea zăpezii
    #[serde(default)]
    pub eave_snow: bool,
    /// Distanța dintre șipci, care țin căpriorul lateral [m]; `None` = astereală continuă
    /// (căpriorul e blocat din planul șarpantei)
    #[serde(default = "default_batten_spacing")]
    pub batten_spacing: Option<f64>,
    /// Popii reazemă pe tălpi de lemn (se verifică strivirea tălpii sub pop)
    #[serde(default = "wc_common::defaults::yes")]
    pub post_sills: bool,
    /// Căpriorii sunt fixați pe pana intermediară (chertați, bătuți în cuie): pana preia și
    /// componenta orizontală, iar capetele popilor se țin transversal (clești / contrafișe)
    #[serde(default)]
    pub rafters_fixed_on_purlins: bool,
    /// Popii penei de coamă stau pe clești orizontali la nivelul penelor intermediare (scaun
    /// dublu cu pop central): popul e scurt, cleștele se încovoaie sub el și descarcă în popii
    /// penelor intermediare
    #[serde(default)]
    pub ridge_post_on_collar: bool,
    /// Cât e axa cleștelui (de sub popul de coamă) deasupra axei penei intermediare, pe verticală [m];
    /// `None` = jumătate din înălțimea penei + jumătate din cea a cleștelui
    #[serde(default)]
    pub ridge_collar_offset: Option<f64>,
}

fn default_batten_spacing() -> Option<f64> {
    Some(0.35)
}

fn default_anchor_spacing() -> f64 {
    1.0
}

impl RoofGeometry {
    /// Abscisa cleștilor pe orizontală, de la cosoroabă [m]
    pub fn collar_x(&self) -> Option<f64> {
        if !self.collar {
            return None;
        }
        match self.collar_height {
            // sub 5 cm: tirant la nivelul cosoroabelor (cleștii prinși în pereți)
            Some(h) if h < 0.05 => Some(0.0),
            Some(h) => Some(if self.tan() > 1e-9 {
                h / self.tan()
            } else {
                f64::NAN
            }),
            None => self.purlin_x,
        }
    }

    /// Abscisa (în plan, de la cosoroabă) celui de-al doilea rând de clești
    pub fn collar2_x(&self) -> Option<f64> {
        if !self.collar || self.tan() <= 1e-9 {
            return None;
        }
        self.collar2_height
            .filter(|h| *h > 0.05)
            .map(|h| h / self.tan())
    }
}

/// Un pop sub pană, cu contrafișele lui.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PostSpec {
    /// Poziția în lungul penei [m]
    pub x: f64,
    #[serde(default)]
    pub brace_left: bool,
    #[serde(default)]
    pub brace_right: bool,
}

/// Dispunerea în lung: pana, căpriorii, popii și vârfurile contrafișelor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofLayout {
    pub purlin_length: f64,
    /// Pozițiile căpriorilor în lungul penei
    pub rafters: Vec<f64>,
    pub posts: Vec<PostSpec>,
    /// Distanța pe orizontală de la pop la vârful contrafișei (0 dacă nu sunt contrafișe)
    pub brace_offset: f64,
    pub brace_angle_deg: f64,
}

/// Înnădirea căpriorului la pana intermediară.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RafterJoint {
    /// Căprior dintr-o bucată (continuu peste pană)
    #[default]
    Continuous,
    /// Înnădire pe pană: articulație deasupra reazemului, două grinzi simplu rezemate
    OverPurlin,
    /// Articulație Gerber în deschidere, la `offset` metri (pe orizontală) de pană;
    /// pozitiv spre coamă, negativ spre cosoroabă
    Gerber { offset: f64 },
    /// Petrecere (eclisă / suprapunere) peste pană: static continuu; îmbinarea se verifică în etapa 5
    Overlap,
}

impl RoofGeometry {
    pub fn tan(&self) -> f64 {
        self.slope_deg.to_radians().tan()
    }
    /// Cota (față de cosoroabă) a unui punct aflat la distanța orizontală x de cosoroabă
    pub fn rise_at(&self, x: f64) -> f64 {
        x * self.tan()
    }
    pub fn half(&self) -> f64 {
        self.span / 2.0
    }
}

/// Secțiunile și materialele elementelor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofMembers {
    pub rafter: MemberDesign,
    pub purlin: MemberDesign,
    pub post: MemberDesign,
    pub brace: MemberDesign,
    #[serde(default = "default_collar")]
    pub collar: MemberDesign,
    #[serde(default = "default_wall_plate")]
    pub wall_plate: MemberDesign,
    /// Talpa de sub popi
    #[serde(default = "default_wall_plate")]
    pub sill: MemberDesign,
}

fn default_wall_plate() -> MemberDesign {
    MemberDesign {
        section: wc_materials::RectSection::mm(150.0, 150.0),
        ..default_collar()
    }
}

pub(crate) fn default_collar() -> MemberDesign {
    MemberDesign {
        material: wc_materials::StrengthClass::C24,
        section: wc_materials::RectSection::mm(2.0 * 40.0, 160.0),
        service_class: wc_common::ServiceClass::SC2,
        k_sys: 1.0,
        stability: Stability::default(),
        bearing: None,
    }
}

/// Împingerea orizontală la cosoroabe (căpriori articulați la coamă).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thrust {
    /// Pe fiecare acțiune: cosoroaba din stânga și din dreapta [kN pe căprior, pozitiv = spre exterior]
    pub per_action: Vec<[f64; 2]>,
    /// Valoarea de calcul maximă (SLU, CR 0) [kN pe căprior] și pe metru de cosoroabă [kN/m]
    pub design_max: f64,
    pub design_per_m: f64,
    pub combination: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PurlinRoofInput {
    pub name: String,
    pub geometry: RoofGeometry,
    pub members: RoofMembers,
    /// Încărcarea permanentă din învelitoare, astereală, șipci etc. [kN/m², pe suprafața înclinată];
    /// se pune pe prima acțiune permanentă
    pub dead_load: f64,
    /// Alte încărcări pe căprior (aceleași tipuri ca la grinzi)
    #[serde(default)]
    pub rafter_loads: Vec<ElementLoad>,
    #[serde(default = "wc_common::defaults::yes")]
    pub auto_snow: bool,
    /// Zona de vânt pentru căprior (implicit H); `None` = fără vânt automat
    #[serde(default)]
    pub wind_zone: Option<RoofZone>,
    /// Căpriorul se verifică pe toate zonele de vânt (F, G, H, I, J), fiecare cu presiune și
    /// suctiune, ca ipoteze exclusive; combinațiile CR 0 dau înfășurătoarea. Are prioritate față
    /// de `wind_zone`.
    #[serde(default)]
    pub wind_all_zones: bool,
    pub actions: Vec<Action>,
    /// Verificarea la foc a lemnului aparent (SR EN 1995-1-2): căpriorii, căpriorii de colț și de
    /// dolie cu fețele expuse date aici; panele, popii, contrafișele și cleștii pe toate cele patru
    /// fețe. Cosoroabele, tălpile și îmbinările nu se verifică la foc.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<wc_ec5::FireDesign>,
    /// Zăpada aglomerată pe căpriori (CR 1-1-3 5.3, 5.5, 6.1): dolie cu acoperișul vecin la
    /// streașină (acoperiș cu mai multe deschideri) sau construcție mai înaltă / parapet la
    /// streașină ori la coamă; ipoteză de zăpadă în plus, cu zăpada automată
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snow_drift: Option<crate::beam_analysis::ElementSnowDrift>,
    #[serde(default)]
    pub snow: Option<SnowSite>,
    #[serde(default)]
    pub wind: Option<WindSite>,
    /// Acțiunea seismică simplificată (P100-1): forța orizontală c·(G + 0,4·S) pe căpriori / bare
    #[serde(default)]
    pub seismic: Option<SeismicSite>,
    /// Îmbinările (ancore, clești, înnădirea căpriorului)
    #[serde(default)]
    pub joints: crate::joints::RoofJoints,
    /// Panouri de acoperiș cu cadru dublu (PAECO) în loc de căpriori
    #[serde(default)]
    pub panel: Option<RoofPanel>,
    /// Cleștele e prins de montanții pereților, sub talpa de sus (cota cleștilor = 0)
    #[serde(default)]
    pub collar_wall: Option<crate::roof::collar_wall::CollarWall>,
    /// Acoperiș în patru ape: fronturi înclinate, căpriori de colț și ciungi
    #[serde(default)]
    pub hip: Option<crate::roof::hip::HipRoof>,
    /// Dolie: o aripă cu aceeași pantă intră în acoperiș (L sau T)
    #[serde(default)]
    pub valley: Option<crate::roof::valley::ValleyRoof>,
    /// Șarpantă generată pe conturul pereților (pante egale, coame / căpriori de colț / dolii
    /// după regula de desen)
    #[serde(default)]
    pub outline: Option<crate::roof::generated::RoofOutline>,
    /// Apa face parte dintr-un acoperiș în patru ape: vântul pe zonele F … N (Tabel 4.5), nu
    /// pe cele ale acoperișului în două ape. Se completează în calcul, nu vine din interfață.
    #[serde(skip)]
    pub hipped_wind: Option<HippedFace>,
}

/// O apă a acoperișului în patru ape, pentru vânt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HippedFace {
    /// Panta apelor perpendiculare (din vânt la θ = 90°) [°]
    pub other_slope_deg: f64,
    /// Elementul e lângă căpriorul de colț (ciung): intră și zona L (fâșia de lângă muchie)
    pub near_hip: bool,
}

/// Panou de acoperiș cu cadru dublu (față interioară + exterioară, legate prin traverse), puse
/// unul lângă altul: la îmbinarea modulelor sunt `per_face` căpriori pe fiecare față
/// (`members.rafter` = o piesă), interaxul = lățimea modulului. Miezul (paie) nu se ia în calcul
/// la rezistență.
/// - cu `girder`: fețele lucrează împreună ca grindă Vierendeel pe grosimea panoului (traversele
///   sunt montanții); cleștele dat e cel de pe o față și se pune pe ambele fețe;
/// - fără `girder`: fețele nu conlucrează, fiecare preia jumătate din fâșie (se calculează o față,
///   interax = modul / 2, cleștele dat = cel de pe o față).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofPanel {
    pub per_face: usize,
    #[serde(default)]
    pub girder: Option<crate::panel::PanelGirder>,
}

/// O linie de popi (pana pe care o susțin).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostLine {
    #[default]
    Ridge,
    Intermediate,
    /// Pana intermediară de pe apa din dreapta (la ape diferite)
    IntermediateRight,
}

/// Forțele unei linii de popi, pentru elementul pe care stau (perete, planșeu).
#[derive(Debug, Clone, PartialEq)]
pub struct PostLineLoads {
    pub label: String,
    pub actions: Vec<Action>,
    /// Forța pe acțiuni [kN, pozitiv în jos], echivalentă pe distanța `spacing`: p / spacing =
    /// forța popului cel mai încărcat / lățimea lui aferentă (jumătate din distanțele la vecini)
    pub p: Vec<f64>,
    /// Lățimea aferentă a popului cel mai încărcat [m] (la un singur pop: `single`)
    pub spacing: f64,
}

/// Un element comprimat (pop, contrafișă).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxialMember {
    pub name: String,
    /// Lungimea [m]
    pub length: f64,
    /// Forța axială caracteristică pentru fiecare acțiune [kN, negativ = compresiune]
    pub n_per_action: Vec<f64>,
    pub report: ElementReport,
    pub max_utilization: f64,
    /// Poziția în lungul penei: popul, respectiv vârful contrafișei [m]
    #[serde(default)]
    pub x: f64,
    /// La contrafișe: indexul popului de care ține
    #[serde(default)]
    pub post: Option<usize>,
    /// La popi: strivirea tălpii de sub pop
    #[serde(default)]
    pub sill: Option<SillResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PurlinResult {
    pub name: String,
    pub analysis: BeamAnalysis,
    /// Poziția penei: distanța orizontală de la cosoroabă [m]
    pub x: f64,
    /// Câte reazeme de căprior se adună pe pană (2 la pana de coamă, 1 la cea intermediară)
    pub rafters: f64,
    pub posts: Vec<AxialMember>,
    pub braces: Vec<AxialMember>,
    /// Componenta orizontală preluată de pană (căpriori fixați pe pana intermediară)
    #[serde(default)]
    pub lateral: Option<PurlinLateral>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofAnalysis {
    pub rafter: BeamAnalysis,
    pub purlins: Vec<PurlinResult>,
    /// Utilizarea maximă, pe tot sistemul
    pub max_utilization: f64,
    pub ok: bool,
    /// Ipotezele de vânt pe căprior, când se verifică toate zonele
    #[serde(default)]
    pub rafter_wind: Vec<RafterWindCase>,
    /// e = min(b, 2h) folosit la fâșii; `None` dacă lipsesc dimensiunile clădirii
    #[serde(default)]
    pub wind_e: Option<WindStripWidths>,
    pub layout: RoofLayout,
    /// Căpriorul de pe apa din dreapta (doar la căpriori articulați la coamă; vântul bate din stânga)
    #[serde(default)]
    pub rafter_right: Option<BeamAnalysis>,
    #[serde(default)]
    pub collar: Option<AxialMember>,
    /// Al doilea rând de clești (de obicei comprimat)
    #[serde(default)]
    pub collar2: Option<AxialMember>,
    #[serde(default)]
    pub thrust: Option<Thrust>,
    /// Cosoroabele (una dacă apele sunt identice, altfel stânga și dreapta)
    #[serde(default)]
    pub wall_plates: Vec<WallPlateResult>,
    /// Îmbinările verificate (EC5 cap. 8)
    #[serde(default)]
    pub joints: Vec<crate::joints::RoofJointResult>,
    /// Montantul peretelui în care e prins cleștele și prinderile lui
    #[serde(default)]
    pub collar_wall: Option<crate::roof::collar_wall::CollarWallResult>,
    /// Acoperișul în patru ape (căpriori de colț, ciungi, apa frontului)
    #[serde(default)]
    pub hip: Option<crate::roof::hip::HipResult>,
    /// Cleștele de sub popii de coamă (scaun dublu cu pop central pe clește)
    #[serde(default)]
    pub ridge_collar: Option<RidgeCollar>,
    /// Dolia (căpriorul de dolie și ciungii de dolie)
    #[serde(default)]
    pub valley: Option<crate::roof::valley::ValleyResult>,
    /// Șarpanta generată pe contur: geometria și verificările muchiilor
    #[serde(default)]
    pub generated: Option<crate::roof::generated::GeneratedResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum RoofError {
    Geometry(String),
    Analysis(AnalysisError),
}

impl std::fmt::Display for RoofError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RoofError::Geometry(s) => write!(f, "{s}"),
            RoofError::Analysis(e) => write!(f, "{e}"),
        }
    }
}

impl From<AnalysisError> for RoofError {
    fn from(e: AnalysisError) -> Self {
        RoofError::Analysis(e)
    }
}

pub(crate) fn geo_err(s: &str) -> RoofError {
    RoofError::Geometry(s.into())
}

/// Cleștele orizontal de sub un pop de coamă (scaun dublu cu pop central).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RidgeCollar {
    /// Cleștele cel mai solicitat (sub popul de coamă cu forța cea mai mare): N (întindere),
    /// M și V pe acțiuni, verificat la EC5 (întindere / compresiune cu încovoiere)
    pub member: AxialMember,
    /// Pe 1 kN pus la coamă (cadrul scaunului): forța axială în clește (+ întindere) [kN],
    /// momentul maxim [kNm] și cât din forță merge prin pop (restul prin căpriori) [-]
    pub n_unit: f64,
    pub m_unit: f64,
    pub post_share: f64,
    /// Compresiunea suplimentară în căpriorii scaunului, pe 1 kN la coamă [kN]
    pub rafter_n_unit: f64,
    /// Deschiderea cleștelui, între penele intermediare [m]
    pub span: f64,
    /// Popul de coamă de deasupra lui (indexul în lungul penei)
    pub post: usize,
    /// Pe 1 kN la coamă: forța pe fiecare cosoroabă de la căpriorul scaunului (cadrul rezemat
    /// articulat pe ambele cosoroabe), orizontal spre exterior și vertical în jos [kN]
    #[serde(default)]
    pub wall_h_unit: f64,
    #[serde(default)]
    pub wall_v_unit: f64,
    /// Aceleași forțe pe acțiunile penei de coamă, pentru popul cel mai încărcat [kN]
    #[serde(default)]
    pub wall_h_per_action: Vec<f64>,
    #[serde(default)]
    pub wall_v_per_action: Vec<f64>,
    /// Căpriorul de la scaun: eforturile lui (combinația determinantă) plus cele din forța de la
    /// coamă (cadrul scaunului), verificat la EC5
    pub rafter: ScaunRafter,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScaunRafter {
    pub forces: DesignForces,
    /// Forța de calcul la coamă (de la pana de coamă) și combinația ei
    pub p_d: f64,
    pub combination: String,
    pub report: wc_ec5::MemberReport,
    pub max_utilization: f64,
}
