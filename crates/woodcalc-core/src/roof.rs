//! Șarpanta pe scaune (acoperiș în două ape, simetric), cu transmiterea încărcărilor în lanț:
//!
//! căprior → pane (intermediare și/sau de coamă) → popi și contrafișe.
//!
//! Model simplificat, fără FEM:
//! - căpriorul este o grindă continuă înclinată pe cosoroabă, pana intermediară și pana de coamă,
//!   cu consolă la streașină; fără pană de coamă, capătul de sus se consideră liber (consolă),
//!   ceea ce este acoperitor pentru moment (sprijinirea reciprocă la coamă este neglijată);
//! - pana primește, pentru fiecare acțiune, reacțiunea verticală caracteristică a căpriorului
//!   împărțită la interax (încărcare liniară); componenta orizontală (vânt) se neglijează;
//! - pana este o grindă continuă pe popi, cu reazeme suplimentare în vârful contrafișelor;
//! - popul preia reacțiunea penei din dreptul lui plus componenta verticală a contrafișelor
//!   (compresiune centrică, flambaj pe înălțimea popului); contrafișa preia R / sin β.
//!
//! Combinațiile CR 0 se fac separat pentru fiecare element, cu aceleași acțiuni.

pub mod collar_wall;
pub mod generated;
pub mod hip;
pub mod pair;
pub mod purlin_lateral;
pub mod valley;
pub mod wall_plate;

use serde::{Deserialize, Serialize};
use wc_actions::{Action, ActionKind};
use wc_common::units::{in_kn, in_kn_per_m, in_knm, in_m, in_mm, kn, m};
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{DesignForces, MemberDesign, Stability};
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::SnowSite;
use wc_loads::wall_wind::{soffit_cpe, soffit_used, WallZone};
use wc_loads::wind::{
    duopitch_wind_90, hipped_wind, roof_wind, RoofWind, RoofZone, WindRoof, WindSite,
};
use wc_statics::{BeamModel, LoadDirection, SupportKind};

use crate::beam_analysis::{
    analyze_beam, self_weight_of, AnalysisError, BeamAnalysis, BeamAnalysisInput, BeamElement,
    ElementLoad, ElementWind, LoadSpec, SlsOptions,
};
use crate::joints::sill::{check_post_on_sill, SillResult};
use crate::roof::purlin_lateral::{apply_lateral, PurlinLateral};
use crate::roof::wall_plate::{check_wall_plate, WallPlateResult};
use crate::workflows::{check_element_with_actions, ElementReport, ElementWithActions};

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

/// Lungimile de flambaj ale căpriorului, completate automat unde utilizatorul nu a dat valori:
/// - în plan (y-y): cea mai lungă porțiune dintre reazeme, măsurată pe pantă (consola de la
///   coamă, dacă există, cu β = 2);
/// - din plan (z-z): distanța dintre șipci (sau blocat, la astereală continuă);
/// - deversare: cea mai lungă porțiune dintre reazeme (acoperitor: la suctiune și peste pană
///   talpa comprimată e cea de jos, neținută de șipci).
pub fn rafter_stability(g: &RoofGeometry, beam: &BeamModel, user: Stability) -> Stability {
    let cos = g.slope_deg.to_radians().cos();
    let longest = beam
        .spans
        .iter()
        .map(|s| in_m(*s))
        .chain(beam.cantilever_right.map(|c| 2.0 * in_m(c)))
        .fold(0.0, f64::max)
        / cos;
    Stability {
        l_ef_y: user.l_ef_y.or(Some(m(longest))),
        l_ef_z: user.l_ef_z.or(g.batten_spacing.filter(|b| *b > 0.0).map(m)),
        l_ef_ltb: user.l_ef_ltb.or(Some(m(longest))),
        ..user
    }
}

/// Forța din zăpada atârnată la capătul streașinii [kN pe căprior], pentru factorul de formă dat.
fn eave_snow_load(inp: &PurlinRoofInput, factor: f64) -> Option<f64> {
    let g = &inp.geometry;
    if !g.eave_snow || g.overhang <= 0.0 || !inp.auto_snow {
        return None;
    }
    let site = inp.snow?;
    let s = site.roof_load(wc_loads::snow::mu1(g.slope_deg, site.snow_guards) * factor);
    Some(wc_loads::snow::eave_overhang(s) * g.rafter_spacing)
}

fn eave_point(action: usize, value: f64) -> ElementLoad {
    ElementLoad {
        action,
        load: LoadSpec::Point {
            value,
            x: 0.0,
            direction: LoadDirection::GravityLength,
        },
    }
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

/// Intrarea echivalentă pentru o față a panoului.
fn panel_face_input(inp: &PurlinRoofInput, p: &RoofPanel) -> PurlinRoofInput {
    let mut f = inp.clone();
    f.panel = None;
    f.geometry.rafter_spacing = inp.geometry.rafter_spacing / 2.0;
    let r = &inp.members.rafter;
    f.members.rafter.section = r.section.widened(p.per_face.max(1) as f64);
    f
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

/// Popii penei `line` a șarpantei: forța pe acțiuni și distanța dintre ei.
pub fn post_line_loads(
    roof: &PurlinRoofInput,
    line: PostLine,
    single: f64,
) -> Result<PostLineLoads, String> {
    let r = analyze_purlin_roof(roof).map_err(|e| e.to_string())?;
    let want = match line {
        PostLine::Ridge => "Pană de coamă",
        PostLine::Intermediate => "Pană intermediară",
        PostLine::IntermediateRight => "Pană intermediară dreapta",
    };
    // la ape diferite „intermediară” = cea din stânga
    let pr = r
        .purlins
        .iter()
        .find(|p| p.name == want)
        .or_else(|| {
            (line == PostLine::Intermediate)
                .then(|| {
                    r.purlins
                        .iter()
                        .find(|p| p.name == "Pană intermediară stânga")
                })
                .flatten()
        })
        .ok_or_else(|| format!("șarpanta „{}” nu are {}", roof.name, want.to_lowercase()))?;
    if pr.posts.is_empty() {
        return Err(format!("{} nu are popi", pr.name));
    }
    // lățimea aferentă a fiecărui pop: jumătate din distanțele până la vecini
    let mut idx: Vec<usize> = (0..pr.posts.len()).collect();
    idx.sort_by(|&a, &b| pr.posts[a].x.total_cmp(&pr.posts[b].x));
    let mut trib = vec![single.max(0.1); pr.posts.len()];
    if idx.len() > 1 {
        for (k, &i) in idx.iter().enumerate() {
            let left = if k > 0 {
                pr.posts[i].x - pr.posts[idx[k - 1]].x
            } else {
                0.0
            };
            let right = idx
                .get(k + 1)
                .map_or(0.0, |&j| pr.posts[j].x - pr.posts[i].x);
            trib[i] = ((left + right) / 2.0).max(0.05);
        }
    }
    let actions = pr.analysis.actions.clone();
    // pe fiecare acțiune: forța pe metru a popului cel mai comprimat (sau, dacă toți sunt
    // întinși, a celui mai întins)
    let per_m = |k: usize| -> (f64, usize) {
        let q: Vec<f64> = pr
            .posts
            .iter()
            .zip(&trib)
            .map(|(p, t)| -p.n_per_action.get(k).copied().unwrap_or(0.0) / t)
            .collect();
        let (imax, qmax) =
            q.iter().enumerate().fold(
                (0, f64::NEG_INFINITY),
                |b, (i, &v)| if v > b.1 { (i, v) } else { b },
            );
        if qmax > 0.0 {
            (qmax, imax)
        } else {
            let (imin, qmin) =
                q.iter().enumerate().fold(
                    (0, f64::INFINITY),
                    |b, (i, &v)| if v < b.1 { (i, v) } else { b },
                );
            (qmin, imin)
        }
    };
    // distanța dintre forțele concentrate: lățimea aferentă a popului cel mai încărcat din G
    let spacing = trib[per_m(0).1];
    let p = (0..actions.len()).map(|k| per_m(k).0 * spacing).collect();
    Ok(PostLineLoads {
        label: format!("{} · popii penei „{}”", roof.name, pr.name.to_lowercase()),
        actions,
        p,
        spacing,
    })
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

/// O porțiune a căpriorului într-o zonă de vânt (x pe orizontală, de la capătul streașinii).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindStrip {
    pub zone: RoofZone,
    pub x1: f64,
    pub x2: f64,
    pub wind: RoofWind,
    /// [kN/m] presiune (≥ 0) și suctiune (≤ 0), perpendicular pe căprior
    pub q_pressure: f64,
    pub q_suction: f64,
}

/// Vântul pe fața de jos a streașinii, într-o ipoteză de vânt: presiunea zonei de perete alăturate
/// în locul celei interioare (CR 1-1-4 4.2.1(4)). La ridicare, sucțiunea de sub streașină (favorabilă)
/// nu se ia în calcul.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EaveWind {
    pub zone: WallZone,
    pub cpe: f64,
    /// Lățimea streașinii, pe orizontală [m]
    pub width: f64,
    /// Ce se adaugă pe streașină la presiune și la suctiune, peste zonele de pe acoperiș [kN/m]
    /// (negativ = ridică)
    pub q_pressure: f64,
    pub q_suction: f64,
}

impl EaveWind {
    /// `roof` = zona acoperișului de la streașină; `w` = distanța dintre elemente [m]
    pub(crate) fn new(
        site: &WindSite,
        theta: u16,
        roof: RoofZone,
        area: f64,
        width: f64,
        w: f64,
    ) -> Option<Self> {
        if width.is_nan() || width <= 1e-6 {
            return None;
        }
        let (zone, cpe) = soffit_cpe(site, theta, roof, area);
        let (cpi_p, cpi_s) = site.cpi();
        let q = |cpi: f64, uplift| site.design_qp() * (cpi - soffit_used(cpe, uplift)) * w;
        Some(Self {
            zone,
            cpe,
            width,
            // la θ = 90° nu există ipoteza de presiune
            q_pressure: if theta == 90 { 0.0 } else { q(cpi_p, false) },
            q_suction: q(cpi_s, true),
        })
    }
    /// Ce se adaugă în ipoteza mixtă, pentru o presiune interioară dată [kN/m]
    pub(crate) fn q(&self, site: &WindSite, cpi: f64, w: f64) -> f64 {
        site.design_qp() * (cpi - soffit_used(self.cpe, cpi >= 0.0)) * w
    }
    fn load(&self, action: usize, q: f64) -> ElementLoad {
        ElementLoad {
            action,
            load: LoadSpec::LineRange {
                value: q,
                value_end: None,
                x1: 0.0,
                x2: self.width,
                direction: LoadDirection::Perpendicular,
            },
        }
    }
}

/// O ipoteză de vânt pe căprior: o poziție pe acoperiș, cu zonele ei pe porțiuni.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RafterWindCase {
    /// Cod scurt, folosit în numele acțiunilor (ex. „0°/F”)
    pub code: String,
    /// Unde e căpriorul pe acoperiș
    pub label: String,
    /// Direcția vântului față de normala la coamă: 0 sau 90 [°]
    pub theta: u16,
    pub strips: Vec<WindStrip>,
    /// Indexurile acțiunilor în `rafter.actions` (`None` dacă ipoteza nu are încărcare)
    pub action_pressure: Option<usize>,
    pub action_suction: Option<usize>,
    /// La perechea de căpriori: zonele pe apa din dreapta (în coordonatele ei, de la streașină)
    #[serde(default)]
    pub strips_right: Vec<WindStrip>,
    /// La perechea de căpriori: ipotezele mixte (presiune pe apa expusă, suctiune pe cealaltă),
    /// câte una pentru fiecare cpi
    #[serde(default)]
    pub actions_mixed: Vec<usize>,
    /// Vântul pe fața de jos a streașinii (la pereche, și pe apa din dreapta)
    #[serde(default)]
    pub eave: Option<EaveWind>,
    #[serde(default)]
    pub eave_right: Option<EaveWind>,
}

/// Lățimea fâșiilor folosite (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindStripWidths {
    /// e pentru θ = 0° și θ = 90° [m]
    pub e0: f64,
    pub e90: f64,
}

type Layout = (&'static str, &'static str, u16, Vec<(RoofZone, f64, f64)>);

/// Pozițiile căpriorului pe acoperiș (Fig. 4.8). Cu dimensiunile clădirii: zonele pe fâșii
/// (θ = 0° și 90°); fără ele: fiecare zonă θ = 0° pe tot căpriorul (acoperitor).
fn rafter_layouts(e: Option<(f64, f64)>, l: f64) -> Vec<Layout> {
    use RoofZone::*;
    match e {
        Some((e0, e90)) => {
            let s0 = (e0 / 10.0).min(l);
            let f90 = (e90 / 4.0).min(l);
            vec![
                (
                    "0°/F",
                    "θ = 0°, apa expusă, lângă fronton (F pe e/10 la streașină, apoi H)",
                    0,
                    vec![(F, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/G",
                    "θ = 0°, apa expusă, curent (G pe e/10 la streașină, apoi H)",
                    0,
                    vec![(G, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/IJ",
                    "θ = 0°, apa neexpusă (I, apoi J pe e/10 la coamă)",
                    0,
                    vec![(I, 0.0, l - s0), (J, l - s0, l)],
                ),
                (
                    "90°/FG",
                    "θ = 90°, lângă fronton, pe e/10 (F pe e/4 de la streașină, apoi G)",
                    90,
                    vec![(F, 0.0, f90), (G, f90, l)],
                ),
                (
                    "90°/H",
                    "θ = 90°, între e/10 și e/2 de la fronton (H)",
                    90,
                    vec![(H, 0.0, l)],
                ),
                (
                    "90°/I",
                    "θ = 90°, mai departe de e/2 (I)",
                    90,
                    vec![(I, 0.0, l)],
                ),
            ]
        }
        None => [(F, "F"), (G, "G"), (H, "H"), (I, "I"), (J, "J")]
            .into_iter()
            .map(|(z, c)| -> Layout {
                (
                    c,
                    "θ = 0°, zona pe tot căpriorul (fără dimensiunile clădirii)",
                    0,
                    vec![(z, 0.0, l)],
                )
            })
            .collect(),
    }
}

/// Pozițiile pe o apă a acoperișului în patru ape (Fig. 4.9): θ = 0° = vântul bate pe apa
/// aceasta sau pe cea opusă (panta proprie), θ = 90° = vântul bate pe apele perpendiculare, apa
/// aceasta e laterală (zonele K, L, M, N, cu panta acelor ape). Pe apa sub vânt, fâșia J se ia
/// pe rând la coamă și la streașină (acoperitor). Zonele laterale se iau pe tot elementul.
fn hipped_layouts(e: Option<(f64, f64)>, l: f64, near_hip: bool) -> Vec<Layout> {
    use RoofZone::*;
    let mut v: Vec<Layout> = match e {
        Some((e0, _)) => {
            let s0 = (e0 / 10.0).min(l);
            vec![
                (
                    "0°/F",
                    "4 ape, apa din vânt lângă colț (F pe e/10 la streașină, apoi H)",
                    0,
                    vec![(F, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/G",
                    "4 ape, apa din vânt, curent (G pe e/10 la streașină, apoi H)",
                    0,
                    vec![(G, 0.0, s0), (H, s0, l)],
                ),
                (
                    "0°/IK",
                    "4 ape, apa sub vânt (I, apoi K pe e/10 lângă coamă)",
                    0,
                    vec![(I, 0.0, l - s0), (K, l - s0, l)],
                ),
            ]
        }
        None => [
            (F, "0°/F"),
            (G, "0°/G"),
            (H, "0°/H"),
            (I, "0°/I"),
            (K, "0°/K"),
        ]
        .into_iter()
        .map(|(z, c)| -> Layout {
            (
                c,
                "4 ape, zona pe tot elementul (fără dimensiunile clădirii)",
                0,
                vec![(z, 0.0, l)],
            )
        })
        .collect(),
    };
    let side: &[(RoofZone, &'static str, &'static str)] = &[
        (M, "90°/M", "4 ape, apă laterală, spre capătul din vânt (M)"),
        (N, "90°/N", "4 ape, apă laterală, curent (N)"),
    ];
    for &(z, c, lbl) in side {
        v.push((c, lbl, 90, vec![(z, 0.0, l)]));
    }
    // lângă căpriorii de colț: fâșiile de e/10 de lângă muchie (L din vânt, J sub vânt), cu panta
    // apei proprii (apa sub vânt) sau a apei perpendiculare (apă laterală)
    if near_hip {
        v.push((
            "90°/L",
            "4 ape, apă laterală, fâșia de lângă căpriorul de colț din vânt (L)",
            90,
            vec![(L, 0.0, l)],
        ));
        v.push((
            "0°/J",
            "4 ape, apa sub vânt, fâșia de lângă căpriorul de colț (J)",
            0,
            vec![(J, 0.0, l)],
        ));
        v.push((
            "90°/J",
            "4 ape, apă laterală, fâșia de lângă căpriorul de colț de sub vânt (J)",
            90,
            vec![(J, 0.0, l)],
        ));
    }
    v
}

/// Vântul pe o zonă: în patru ape cu Tabel 4.5 (panta apei din vânt), altfel în două ape.
fn zone_wind(
    site: &WindSite,
    hipped: Option<HippedFace>,
    theta: u16,
    zone: RoofZone,
    alpha: f64,
    area: f64,
) -> Result<RoofWind, RoofError> {
    Ok(match hipped {
        Some(h) => hipped_wind(
            site,
            zone,
            if theta == 90 {
                h.other_slope_deg
            } else {
                alpha
            },
            area,
        ),
        None if theta == 90 => {
            duopitch_wind_90(site, zone, alpha, area).map_err(AnalysisError::Wind)?
        }
        None => {
            roof_wind(site, WindRoof::Duopitch, zone, alpha, area).map_err(AnalysisError::Wind)?
        }
    })
}

/// Adaugă pe căprior toate ipotezele de vânt (acoperiș în două ape) ca acțiuni din același grup
/// exclusiv. Acțiunile de vânt din proiect se refolosesc (redenumite), restul se adaugă.
pub(crate) fn rafter_wind_cases(
    inp: &PurlinRoofInput,
    beam: &BeamModel,
    actions: &mut Vec<Action>,
    loads: &mut Vec<ElementLoad>,
) -> Result<(Vec<RafterWindCase>, Option<WindStripWidths>), RoofError> {
    let site = inp
        .wind
        .ok_or(RoofError::Analysis(AnalysisError::MissingWindSite))?;
    let w = inp.geometry.rafter_spacing;
    let parts = beam.parts();
    let length: f64 = parts.iter().map(|p| in_m(p.length)).sum();
    let total_x: f64 = parts.iter().map(|p| in_m(p.projected)).sum();
    let area = length * w;
    let alpha = beam.slope_deg;
    let e = site.e_lengths();
    let group = actions
        .iter()
        .find(|a| a.kind == ActionKind::Wind)
        .and_then(|a| a.exclusive_group.clone())
        .unwrap_or_else(|| "vânt".into());
    let mut free: std::collections::VecDeque<usize> = actions
        .iter()
        .enumerate()
        .filter(|(_, a)| a.kind == ActionKind::Wind)
        .map(|(i, _)| i)
        .collect();
    let mut take = |name: String, actions: &mut Vec<Action>| -> usize {
        match free.pop_front() {
            Some(i) => {
                actions[i].name = name;
                actions[i].exclusive_group = Some(group.clone());
                i
            }
            None => {
                actions.push(Action::new(&name, ActionKind::Wind).in_group(&group));
                actions.len() - 1
            }
        }
    };
    let mut out = Vec::new();
    let layouts = match inp.hipped_wind {
        Some(h) => hipped_layouts(e, total_x, h.near_hip),
        None => rafter_layouts(e, total_x),
    };
    for (code, label, theta, zones) in layouts {
        let mut strips = Vec::new();
        for (zone, x1, x2) in zones {
            if x2 - x1 <= 1e-6 {
                continue;
            }
            let rw = zone_wind(&site, inp.hipped_wind, theta, zone, alpha, area)?;
            strips.push(WindStrip {
                zone,
                x1,
                x2,
                wind: rw,
                // la θ = 90° tabelul are doar suctiune
                q_pressure: if theta == 90 { 0.0 } else { rw.w_pressure * w },
                q_suction: rw.w_suction * w,
            });
        }
        let eave = strips
            .first()
            .and_then(|s| EaveWind::new(&site, theta, s.zone, area, inp.geometry.overhang, w));
        // `lone` = ce e pe streașină când pe acoperiș nu e nimic (cpe = 0 la suctiune)
        let mut action_for = |sign: &str,
                              q: fn(&WindStrip) -> f64,
                              under: f64,
                              lone: bool,
                              actions: &mut Vec<Action>| {
            if strips.iter().all(|s| q(s) == 0.0) && !(lone && under != 0.0) {
                return None;
            }
            let a = take(format!("W{sign} {code}"), actions);
            for s in &strips {
                if q(s) != 0.0 {
                    loads.push(ElementLoad {
                        action: a,
                        load: LoadSpec::LineRange {
                            value: q(s),
                            value_end: None,
                            x1: s.x1,
                            x2: s.x2,
                            direction: LoadDirection::Perpendicular,
                        },
                    });
                }
            }
            if let (Some(e), true) = (&eave, under != 0.0) {
                loads.push(e.load(a, under));
            }
            Some(a)
        };
        let (up, us) = eave.map_or((0.0, 0.0), |e| (e.q_pressure, e.q_suction));
        let ap = action_for("+", |s| s.q_pressure, up, false, actions);
        let asu = action_for("−", |s| s.q_suction, us, true, actions);
        out.push(RafterWindCase {
            code: code.into(),
            label: label.into(),
            theta,
            strips,
            // indexuri în lista de intrare; se trec pe lista căpriorului după analiză
            action_pressure: ap,
            action_suction: asu,
            strips_right: vec![],
            actions_mixed: vec![],
            eave,
            eave_right: None,
        });
    }
    Ok((out, e.map(|(e0, e90)| WindStripWidths { e0, e90 })))
}

/// Zăpada pe un acoperiș în două ape calculat împreună (pereche de căpriori, fermă):
/// (i) μ1 pe ambele ape; (ii) 0,5·μ1 pe apa din stânga și μ1 pe cea din dreapta, ca acțiuni
/// exclusive. Întoarce indexurile acțiunilor (i) și (ii).
pub(crate) fn pair_snow(
    actions: &mut Vec<Action>,
    loads_l: &mut Vec<ElementLoad>,
    loads_r: &mut Vec<ElementLoad>,
) -> (usize, usize) {
    let si = match actions.iter().position(|a| a.kind == ActionKind::Snow) {
        Some(i) => i,
        None => {
            actions.push(Action::new("S", ActionKind::Snow));
            actions.len() - 1
        }
    };
    let group = actions[si]
        .exclusive_group
        .clone()
        .unwrap_or_else(|| "zăpadă".into());
    actions[si].exclusive_group = Some(group.clone());
    let s2 = actions[si].clone();
    actions.push(Action {
        name: format!("{} (ii)", s2.name),
        ..s2
    });
    let sii = actions.len() - 1;
    let snow = |action, factor| ElementLoad {
        action,
        load: LoadSpec::Snow {
            alpha_deg: None,
            factor,
        },
    };
    loads_l.push(snow(si, 1.0));
    loads_l.push(snow(sii, 0.5));
    loads_r.push(snow(si, 1.0));
    loads_r.push(snow(sii, 1.0));
    (si, sii)
}

/// Ipotezele de vânt pe perechea de căpriori (vântul bate din stânga). Pe fiecare ipoteză:
/// apa din stânga (expusă) și apa din dreapta, fiecare cu zonele ei, ca acțiuni din același grup
/// exclusiv: presiune, suctiune și, la θ = 0°, presiune pe apa expusă + suctiune pe cealaltă.
/// `w` = distanța dintre elementele încărcate (căpriori, ferme) [m], `overhang` = streașina [m].
#[allow(clippy::too_many_arguments)]
pub(crate) fn pair_wind_cases(
    site: Option<WindSite>,
    hipped: Option<HippedFace>,
    w: f64,
    overhang: f64,
    beam: &BeamModel,
    actions: &mut Vec<Action>,
    loads_l: &mut Vec<ElementLoad>,
    loads_r: &mut Vec<ElementLoad>,
) -> Result<(Vec<RafterWindCase>, Option<WindStripWidths>), RoofError> {
    use RoofZone::*;
    let site = site.ok_or(RoofError::Analysis(AnalysisError::MissingWindSite))?;
    let parts = beam.parts();
    let length: f64 = parts.iter().map(|p| in_m(p.length)).sum();
    let l: f64 = parts.iter().map(|p| in_m(p.projected)).sum();
    let area = length * w;
    let alpha = beam.slope_deg;
    let e = site.e_lengths();
    type Z = Vec<(RoofZone, f64, f64)>;
    let cases: Vec<(String, String, u16, Z, Z)> = match e {
        Some((e0, e90)) => {
            let s0 = (e0 / 10.0).min(l);
            let f90 = (e90 / 4.0).min(l);
            let lee: Z = vec![(I, 0.0, l - s0), (J, l - s0, l)];
            vec![
                ("0°/F".into(), "θ = 0°, lângă fronton: stânga F + H, dreapta I + J".into(), 0, vec![(F, 0.0, s0), (H, s0, l)], lee.clone()),
                ("0°/G".into(), "θ = 0°, curent: stânga G + H, dreapta I + J".into(), 0, vec![(G, 0.0, s0), (H, s0, l)], lee),
                ("90°/FG".into(), "θ = 90°, lângă fronton: F + G pe ambele ape".into(), 90, vec![(F, 0.0, f90), (G, f90, l)], vec![(F, 0.0, f90), (G, f90, l)]),
                ("90°/H".into(), "θ = 90°, între e/10 și e/2: H pe ambele ape".into(), 90, vec![(H, 0.0, l)], vec![(H, 0.0, l)]),
                ("90°/I".into(), "θ = 90°, mai departe de e/2: I pe ambele ape".into(), 90, vec![(I, 0.0, l)], vec![(I, 0.0, l)]),
            ]
        }
        None => [F, G, H]
            .into_iter()
            .map(|z| {
                (
                    format!("{z:?}"),
                    format!("θ = 0°, stânga {z:?}, dreapta J, pe tot căpriorul (fără dimensiunile clădirii)"),
                    0,
                    vec![(z, 0.0, l)],
                    vec![(J, 0.0, l)],
                )
            })
            .collect(),
    };
    // în patru ape (Tabel 4.5, Fig. 4.9): pe apa sub vânt, I și fâșia K lângă coamă; la θ = 90°
    // ambele ape sunt laterale (M, N pe tot căpriorul)
    let cases: Vec<(String, String, u16, Z, Z)> = if hipped.is_some() {
        let mut c: Vec<(String, String, u16, Z, Z)> = cases
            .into_iter()
            .filter(|c| c.2 == 0)
            .map(|mut c| {
                c.1 = format!("4 ape, {}", c.1.replace("I + J", "I + K"));
                for z in c.4.iter_mut() {
                    if z.0 == J {
                        z.0 = K;
                    }
                }
                c
            })
            .collect();
        for z in [M, N] {
            c.push((
                format!("90°/{z:?}"),
                format!("4 ape, ambele ape laterale ({z:?})"),
                90,
                vec![(z, 0.0, l)],
                vec![(z, 0.0, l)],
            ));
        }
        c
    } else {
        cases
    };
    let group = actions
        .iter()
        .find(|a| a.kind == ActionKind::Wind)
        .and_then(|a| a.exclusive_group.clone())
        .unwrap_or_else(|| "vânt".into());
    let mut free: std::collections::VecDeque<usize> = actions
        .iter()
        .enumerate()
        .filter(|(_, a)| a.kind == ActionKind::Wind)
        .map(|(i, _)| i)
        .collect();
    let mut take = |name: String, actions: &mut Vec<Action>| -> usize {
        match free.pop_front() {
            Some(i) => {
                actions[i].name = name;
                actions[i].exclusive_group = Some(group.clone());
                i
            }
            None => {
                actions.push(Action::new(&name, ActionKind::Wind).in_group(&group));
                actions.len() - 1
            }
        }
    };
    let strips = |theta: u16, zones: &Z| -> Result<Vec<WindStrip>, RoofError> {
        let mut out = Vec::new();
        for &(zone, x1, x2) in zones {
            if x2 - x1 <= 1e-6 {
                continue;
            }
            let rw = zone_wind(&site, hipped, theta, zone, alpha, area)?;
            out.push(WindStrip {
                zone,
                x1,
                x2,
                wind: rw,
                q_pressure: if theta == 90 { 0.0 } else { rw.w_pressure * w },
                q_suction: rw.w_suction * w,
            });
        }
        Ok(out)
    };
    let push = |loads: &mut Vec<ElementLoad>, a: usize, s: &WindStrip, q: f64| {
        if q != 0.0 {
            loads.push(ElementLoad {
                action: a,
                load: LoadSpec::LineRange {
                    value: q,
                    value_end: None,
                    x1: s.x1,
                    x2: s.x2,
                    direction: LoadDirection::Perpendicular,
                },
            });
        }
    };
    let (cpi_p, cpi_s) = site.cpi();
    let mut out = Vec::new();
    for (code, label, theta, zl, zr) in cases {
        let sl = strips(theta, &zl)?;
        let sr = strips(theta, &zr)?;
        let under = |s: &[WindStrip]| {
            s.first()
                .and_then(|s| EaveWind::new(&site, theta, s.zone, area, overhang, w))
        };
        let (el, er) = (under(&sl), under(&sr));
        let push_eaves = |loads_l: &mut Vec<ElementLoad>,
                          loads_r: &mut Vec<ElementLoad>,
                          a: usize,
                          q: &dyn Fn(&EaveWind) -> f64| {
            for (loads, e) in [(loads_l, &el), (loads_r, &er)] {
                if let Some(e) = e.as_ref().filter(|e| q(e) != 0.0) {
                    loads.push(e.load(a, q(e)));
                }
            }
        };
        let any = |f: fn(&WindStrip) -> f64| sl.iter().chain(&sr).any(|s| f(s) != 0.0);
        let mut ap = None;
        if any(|s| s.q_pressure) {
            let a = take(format!("W+ {code}"), actions);
            sl.iter().for_each(|s| push(loads_l, a, s, s.q_pressure));
            sr.iter().for_each(|s| push(loads_r, a, s, s.q_pressure));
            push_eaves(loads_l, loads_r, a, &|e| e.q_pressure);
            ap = Some(a);
        }
        let mut asu = None;
        if any(|s| s.q_suction) || el.iter().chain(&er).any(|e| e.q_suction != 0.0) {
            let a = take(format!("W− {code}"), actions);
            sl.iter().for_each(|s| push(loads_l, a, s, s.q_suction));
            sr.iter().for_each(|s| push(loads_r, a, s, s.q_suction));
            push_eaves(loads_l, loads_r, a, &|e| e.q_suction);
            asu = Some(a);
        }
        // presiune pe apa expusă, suctiune pe cea neexpusă, cu același cpi pe toată clădirea
        let mut mixed = Vec::new();
        if theta == 0 {
            let mut cpis = vec![cpi_p, cpi_s];
            cpis.dedup();
            for cpi in cpis {
                let a = take(format!("W± {code} (cpi {cpi:+.1})"), actions);
                for s in &sl {
                    let q = s.wind.gamma_iw * s.wind.profile.qp * (s.wind.cpe.cpe_pos - cpi) * w;
                    push(loads_l, a, s, q);
                }
                for s in &sr {
                    let q = s.wind.gamma_iw * s.wind.profile.qp * (s.wind.cpe.cpe_neg - cpi) * w;
                    push(loads_r, a, s, q);
                }
                push_eaves(loads_l, loads_r, a, &|e| e.q(&site, cpi, w));
                mixed.push(a);
            }
        }
        out.push(RafterWindCase {
            code,
            label,
            theta,
            strips: sl,
            action_pressure: ap,
            action_suction: asu,
            strips_right: sr,
            actions_mixed: mixed,
            eave: el,
            eave_right: er,
        });
    }
    Ok((out, e.map(|(e0, e90)| WindStripWidths { e0, e90 })))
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

/// Modelul static al căpriorului: x = 0 la capătul streșinii.
/// Întoarce modelul și indexul reazemului pentru fiecare pană (intermediară, de coamă).
pub fn rafter_model(
    g: &RoofGeometry,
) -> Result<(BeamModel, Option<usize>, Option<usize>), RoofError> {
    let half = g.half();
    if g.span <= 0.0 || g.rafter_spacing <= 0.0 || g.frame_spacing <= 0.0 || g.frame_bays == 0 {
        return Err(geo_err(
            "deschiderea, interaxul și distanța dintre scaune trebuie să fie pozitive",
        ));
    }
    if !(0.0..80.0).contains(&g.slope_deg) {
        return Err(geo_err("panta trebuie să fie între 0° și 80°"));
    }
    let mut xs = vec![0.0];
    let mut purlin_idx = None;
    if let Some(px) = g.purlin_x {
        if px <= 0.0 || px >= half {
            return Err(geo_err(
                "pana intermediară trebuie să fie între cosoroabă și coamă",
            ));
        }
        purlin_idx = Some(xs.len());
        xs.push(px);
    }
    let mut ridge_idx = None;
    if g.ridge_purlin {
        ridge_idx = Some(xs.len());
        xs.push(half);
    } else if g.ridge_hinge && xs.len() < 2 {
        // căpriori articulați la coamă, fără pană intermediară: la calculul fiecărei ape, coama e
        // un reazem pe verticală care nu preia nimic (forța din articulație se pune ca încărcare)
        xs.push(half);
    }
    if g.collar && (g.ridge_purlin || !g.ridge_hinge) {
        return Err(geo_err(
            "cleștii se pun la căpriori articulați între ei la coamă (fără pană de coamă)",
        ));
    }
    if g.collar && g.collar_height.is_none() && g.purlin_x.is_none() {
        return Err(geo_err("fără pană intermediară, dă cota cleștilor"));
    }
    if let Some(xc) = g.collar_x() {
        if !((xc == 0.0 || xc > 0.05) && xc < half - 0.05) {
            return Err(geo_err(
                "cleștii trebuie să fie între cosoroabă și coamă (cota între 0 și înălțimea coamei)",
            ));
        }
    }
    if let Some(x2) = g.collar2_x() {
        let x1 = g.collar_x().unwrap_or(0.0);
        if !(x2 > x1 + 0.05 && x2 < half - 0.05) {
            return Err(geo_err(
                "al doilea rând de clești trebuie să fie între primul rând și coamă",
            ));
        }
        if x1 > 0.0
            && g.purlin_x
                .is_some_and(|p| (p - x1).abs() > 1e-6 && (p - x2).abs() > 1e-6)
        {
            return Err(geo_err(
                "cu pană intermediară, un rând de clești trebuie să fie la pană",
            ));
        }
    }
    if xs.len() < 2 {
        return Err(geo_err(
            "căpriorul are nevoie de cel puțin un reazem în afară de cosoroabă (pană intermediară sau de coamă)",
        ));
    }
    let spans: Vec<_> = xs.windows(2).map(|w| m(w[1] - w[0])).collect();
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, xs.len() - 1));
    if let (Some(i), true) = (purlin_idx, g.rafters_fixed_on_purlins) {
        supports[i] = SupportKind::Pinned;
    }
    let top_free = half - xs.last().copied().unwrap_or(half);
    let hinges = rafter_hinges(g, &xs, purlin_idx)?;
    Ok((
        BeamModel {
            spans,
            supports,
            cantilever_left: (g.overhang > 0.0).then(|| m(g.overhang)),
            cantilever_right: (top_free > 1e-9).then(|| m(top_free)),
            slope_deg: g.slope_deg,
            hinges,
        },
        purlin_idx,
        ridge_idx,
    ))
}

/// Articulațiile căpriorului (x pe orizontală de la capătul streașinii) după tipul înnădirii.
fn rafter_hinges(
    g: &RoofGeometry,
    xs: &[f64],
    purlin_idx: Option<usize>,
) -> Result<Vec<wc_common::units::Length>, RoofError> {
    let x_of = |x: f64| m(g.overhang.max(0.0) + x);
    let needs_purlin = || -> Result<(usize, f64), RoofError> {
        let i =
            purlin_idx.ok_or_else(|| geo_err("înnădirea căpriorului cere o pană intermediară"))?;
        if !g.ridge_purlin {
            return Err(geo_err(
                "înnădirea căpriorului cere și pană de coamă (altfel căpriorul devine mecanism)",
            ));
        }
        Ok((i, xs[i]))
    };
    match g.rafter_joint {
        RafterJoint::Continuous | RafterJoint::Overlap => Ok(vec![]),
        RafterJoint::OverPurlin => {
            let (_, px) = needs_purlin()?;
            Ok(vec![x_of(px)])
        }
        RafterJoint::Gerber { offset } => {
            let (i, px) = needs_purlin()?;
            let x = px + offset;
            let (lo, hi) = (xs[i - 1], xs[i + 1]);
            if offset.abs() < 1e-6 || x <= lo + 1e-6 || x >= hi - 1e-6 {
                return Err(geo_err(
                    "articulația Gerber trebuie să fie în deschidere, între pană și reazemul vecin",
                ));
            }
            Ok(vec![x_of(x)])
        }
    }
}

/// Dispunerea în lung (popi, contrafișe, căpriori), cu verificarea geometriei.
pub fn roof_layout(g: &RoofGeometry) -> Result<RoofLayout, RoofError> {
    let posts: Vec<PostSpec> = match &g.posts {
        Some(p) => {
            let mut p = p.clone();
            p.sort_by(|a, b| a.x.total_cmp(&b.x));
            p
        }
        None => {
            let n = g.frame_bays;
            (0..=n)
                .map(|i| PostSpec {
                    x: i as f64 * g.frame_spacing,
                    brace_left: i > 0,
                    brace_right: i < n,
                })
                .collect()
        }
    };
    if posts.len() < 2 {
        return Err(geo_err("pana are nevoie de cel puțin doi popi"));
    }
    if posts.windows(2).any(|w| w[1].x - w[0].x < 0.1) {
        return Err(geo_err(
            "popii trebuie să fie la cel puțin 10 cm unul de altul",
        ));
    }
    let last = posts.last().map(|p| p.x).unwrap_or(0.0);
    let length = g.purlin_length.unwrap_or(last);
    if posts[0].x < -1e-9 || last > length + 1e-9 {
        return Err(geo_err("popii trebuie să fie pe lungimea penei"));
    }
    if g.rafter_spacing <= 0.0 {
        return Err(geo_err("interaxul căpriorilor trebuie să fie pozitiv"));
    }
    let mut rafters = Vec::new();
    let mut x = g.rafter_offset.max(0.0);
    while x <= length + 1e-9 {
        rafters.push(x.min(length));
        x += g.rafter_spacing;
    }
    Ok(RoofLayout {
        purlin_length: length,
        rafters,
        posts,
        brace_offset: g.brace_offset.unwrap_or(0.0),
        brace_angle_deg: g.brace_angle_deg,
    })
}

/// Un reazem al penei: pop sau vârf de contrafișă (cu popul de care ține).
#[derive(Debug, Clone, Copy, PartialEq)]
enum PurlinSupport {
    Post(usize),
    Brace { post: usize },
}

/// Reazemele penei sortate după x.
fn purlin_supports(layout: &RoofLayout) -> Result<Vec<(f64, PurlinSupport)>, RoofError> {
    let mut pts: Vec<(f64, PurlinSupport)> = layout
        .posts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.x, PurlinSupport::Post(i)))
        .collect();
    let b = layout.brace_offset;
    if b > 0.0 {
        for (i, p) in layout.posts.iter().enumerate() {
            for (on, x) in [(p.brace_left, p.x - b), (p.brace_right, p.x + b)] {
                if !on {
                    continue;
                }
                if x < -1e-9 || x > layout.purlin_length + 1e-9 {
                    return Err(geo_err("vârful unei contrafișe iese din lungimea penei"));
                }
                pts.push((x, PurlinSupport::Brace { post: i }));
            }
        }
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    if pts.windows(2).any(|w| w[1].0 - w[0].0 < 0.05) {
        return Err(geo_err(
            "două reazeme ale penei (pop / vârf de contrafișă) se suprapun; micșorează distanța contrafișei sau mută popii",
        ));
    }
    Ok(pts)
}

pub(crate) fn first_permanent(actions: &[Action]) -> Option<usize> {
    actions.iter().position(|a| a.kind == ActionKind::Permanent)
}

/// Verifică un element comprimat centric (pop, contrafișă) cu forțele pe acțiuni.
pub(crate) fn axial_member(
    name: String,
    member: &MemberDesign,
    length: f64,
    actions: &[Action],
    n_per_action: Vec<f64>,
) -> AxialMember {
    let mut mem = member.clone();
    mem.stability = Stability {
        l_ef_y: Some(m(length)),
        l_ef_z: Some(m(length)),
        l_ef_ltb: None,
        ..Default::default()
    };
    let forces = n_per_action
        .iter()
        .map(|&n| DesignForces {
            n: kn(n),
            ..Default::default()
        })
        .collect();
    let report = check_element_with_actions(&ElementWithActions {
        member: mem,
        actions: actions.to_vec(),
        forces,
    })
    .expect("aceleași dimensiuni");
    let max_utilization = report
        .governing
        .map(|g| report.results[g].report.max_utilization)
        .unwrap_or(0.0);
    AxialMember {
        name,
        length,
        n_per_action,
        report,
        max_utilization,
        x: 0.0,
        post: None,
        sill: None,
    }
}

pub fn analyze_purlin_roof(inp: &PurlinRoofInput) -> Result<RoofAnalysis, RoofError> {
    if let Some(o) = &inp.outline {
        return crate::roof::generated::analyze_generated(inp, o);
    }
    // apele lungi ale acoperișului în patru ape: vântul pe zonele F … N
    if let (Some(h), None) = (&inp.hip, inp.hipped_wind) {
        let mut i2 = inp.clone();
        i2.hipped_wind = Some(HippedFace {
            other_slope_deg: h.end_slope_deg.unwrap_or(inp.geometry.slope_deg),
            near_hip: false,
        });
        return analyze_purlin_roof(&i2);
    }
    if let Some(p) = inp.panel.as_ref().filter(|p| p.girder.is_none()) {
        return analyze_purlin_roof(&panel_face_input(inp, p));
    }
    // panou Vierendeel: căpriorul = toate piesele feței de sus, cleștii pe ambele fețe
    let (panel_girder, collar_member) = match &inp.panel {
        Some(RoofPanel {
            per_face,
            girder: Some(gd),
        }) => {
            let mut gd = gd.clone();
            gd.lines = (*per_face).max(1);
            let mut c = inp.members.collar.clone();
            c.section = c.section.widened(2.0);
            (Some(gd), c)
        }
        _ => (None, inp.members.collar.clone()),
    };
    let g = &inp.geometry;
    let (rafter_beam, purlin_idx, ridge_idx) = rafter_model(g)?;

    // ---------------- Căpriorul ----------------
    let mut actions = inp.actions.clone();
    let g_idx = match first_permanent(&actions) {
        Some(i) => i,
        None => {
            actions.push(Action::new("G", ActionKind::Permanent));
            actions.len() - 1
        }
    };
    let mut loads = inp.rafter_loads.clone();
    if inp.dead_load != 0.0 {
        loads.push(ElementLoad {
            action: g_idx,
            load: LoadSpec::Area {
                value: inp.dead_load,
                direction: LoadDirection::GravityLength,
            },
        });
    }
    let has_manual_wind = loads
        .iter()
        .any(|l| actions.get(l.action).map(|a| a.kind) == Some(ActionKind::Wind));
    let pair = !g.ridge_purlin && g.ridge_hinge;
    let envelope = (inp.wind_all_zones || pair && inp.wind_zone.is_some()) && !has_manual_wind;
    let sls = SlsOptions {
        category: DeflectionCategory::RaftersAndPurlins,
        provisional: false,
        precamber: m(0.0),
    };
    let mut rafter_member = inp.members.rafter.clone();
    if let Some(gd) = &panel_girder {
        rafter_member.section = rafter_member.section.widened(gd.lines as f64);
    }
    rafter_member.stability = rafter_stability(g, &rafter_beam, rafter_member.stability);
    let rafter_el = |name: &str, loads: Vec<ElementLoad>, auto: bool| BeamElement {
        name: format!("{} · {name}", inp.name),
        member: rafter_member.clone(),
        beam: rafter_beam.clone(),
        tributary_width: Some(m(g.rafter_spacing)),
        self_weight: true,
        auto_snow: auto && inp.auto_snow,
        auto_wind: inp
            .wind_zone
            .filter(|_| auto && !envelope)
            .map(|zone| ElementWind {
                roof: WindRoof::Duopitch,
                zone,
                area: None,
            }),
        auto_seismic: inp.seismic.is_some(),
        loads,
        sls: sls.clone(),
        panel: panel_girder.clone(),
        deck: None,
    };
    let mut rafter_right = None;
    let mut collar = None;
    let mut collar2: Option<AxialMember> = None;
    let mut ridge_force: Option<Vec<[f64; 2]>> = None;
    let mut thrust = None;
    let (rafter, mut rafter_wind, wind_e) = if pair {
        let mut loads_r = loads.clone();
        let (cases, e) = if envelope {
            pair_wind_cases(
                inp.wind,
                inp.hipped_wind,
                g.rafter_spacing,
                g.overhang,
                &rafter_beam,
                &mut actions,
                &mut loads,
                &mut loads_r,
            )?
        } else {
            (vec![], None)
        };
        // zăpada: (i) μ1 pe ambele ape; (ii) 0,5·μ1 pe apa din stânga și μ1 pe cea din dreapta
        if inp.auto_snow
            && !loads
                .iter()
                .any(|l| matches!(l.load, LoadSpec::Snow { .. }))
        {
            let (si, sii) = pair_snow(&mut actions, &mut loads, &mut loads_r);
            // zăpada atârnată, din s-ul fiecărei ape (0,5·μ1 pe stânga la cazul (ii))
            if let (Some(full), Some(half)) = (eave_snow_load(inp, 1.0), eave_snow_load(inp, 0.5)) {
                loads.push(eave_point(si, full));
                loads.push(eave_point(sii, half));
                loads_r.push(eave_point(si, full));
                loads_r.push(eave_point(sii, full));
            }
        }
        let input = |el| BeamAnalysisInput {
            element: el,
            actions: actions.clone(),
            snow: inp.snow,
            wind: inp.wind,
            seismic: inp.seismic,
        };
        let out = crate::roof::pair::analyze_pair(
            input(rafter_el("căprior stânga", loads.clone(), false)),
            input(rafter_el("căprior dreapta", loads_r, false)),
            &g.collar_x()
                .iter()
                .chain(g.collar2_x().iter())
                .map(|xc| (&collar_member, g.overhang.max(0.0) + xc))
                .collect::<Vec<_>>(),
        )?;
        let ra = out.left.actions.clone();
        ridge_force = Some(out.ridge.clone());
        if let (Some(n), Some(xc2)) = (out.collar_n.get(1), g.collar2_x()) {
            let mut am = axial_member(
                "Clește (rândul 2)".into(),
                &collar_member,
                out.collar_length[1],
                &ra,
                n.clone(),
            );
            am.x = xc2;
            collar2 = Some(am);
        }
        if let Some(n) = out.collar_n.first().cloned() {
            // cleștele prins în montanții pereților, sub talpa de sus: forța din el crește cu
            // L/(L−e) (montantul e o pârghie cu reazemul la clește)
            let n = match &inp.collar_wall {
                Some(cw) if cw.stud_height > cw.depth && cw.depth > 0.0 => {
                    let f = cw.stud_height / (cw.stud_height - cw.depth);
                    n.iter().map(|x| x * f).collect()
                }
                _ => n,
            };
            let mut am = axial_member(
                "Clește".into(),
                &collar_member,
                out.collar_length[0],
                &ra,
                n,
            );
            am.x = g.collar_x().unwrap_or(0.0);
            collar = Some(am);
        }
        // împingerea: valoarea de calcul maximă din combinațiile SLU
        let mut best = (0.0f64, String::new());
        for c in wc_actions::combinations::uls(&ra) {
            for side in 0..2 {
                let h: f64 = c
                    .factors
                    .iter()
                    .zip(&out.plate_h)
                    .map(|(f, h)| f * h[side])
                    .sum();
                if h.abs() > best.0.abs() {
                    best = (h, c.name.clone());
                }
            }
        }
        thrust = Some(Thrust {
            per_action: out.plate_h,
            design_max: best.0,
            design_per_m: best.0 / g.rafter_spacing,
            combination: best.1,
        });
        rafter_right = Some(out.right);
        (out.left, cases, e)
    } else {
        let (cases, e) = if envelope {
            rafter_wind_cases(inp, &rafter_beam, &mut actions, &mut loads)?
        } else {
            (vec![], None)
        };
        let manual_snow = loads
            .iter()
            .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
        if let Some(p) = eave_snow_load(inp, 1.0).filter(|_| !manual_snow) {
            let si = match actions.iter().position(|a| a.kind == ActionKind::Snow) {
                Some(i) => i,
                None => {
                    actions.push(Action::new("S", ActionKind::Snow));
                    actions.len() - 1
                }
            };
            loads.push(eave_point(si, p));
        }
        let r = analyze_beam(&BeamAnalysisInput {
            element: rafter_el("căprior", loads, true),
            actions: actions.clone(),
            snow: inp.snow,
            wind: inp.wind,
            seismic: inp.seismic,
        })?;
        (r, cases, e)
    };
    // analyze_beam păstrează doar acțiunile care încarcă efectiv căpriorul: indexurile se refac după nume
    for c in &mut rafter_wind {
        let remap = |i: usize| {
            rafter
                .actions
                .iter()
                .position(|a| a.name == actions[i].name)
        };
        c.action_pressure = c.action_pressure.and_then(remap);
        c.action_suction = c.action_suction.and_then(remap);
        c.actions_mixed = c.actions_mixed.iter().filter_map(|&i| remap(i)).collect();
    }
    let ra = &rafter.actions;
    // reazemele căpriorului: 0 = cosoroabă, apoi pane (ordinea din rafter_model)
    let support_of = |src: &BeamAnalysis, idx: usize| -> Vec<f64> {
        src.action_reactions
            .iter()
            .map(|r| in_kn(r[idx].fz))
            .collect()
    };

    // ---------------- Penele ----------------
    if g.brace_offset.is_some_and(|b| b <= 0.0) {
        return Err(geo_err(
            "vârful contrafișei trebuie să fie la o distanță pozitivă de pop",
        ));
    }
    let layout = roof_layout(g)?;
    let sup = purlin_supports(&layout)?;
    let sx: Vec<f64> = sup.iter().map(|s| s.0).collect();
    let spans: Vec<_> = sx.windows(2).map(|w| m(w[1] - w[0])).collect();
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, sx.len() - 1));
    let x0 = sx[0];
    let x_end = sx[sx.len() - 1];
    let purlin_model = BeamModel {
        spans,
        supports,
        cantilever_left: (x0 > 1e-9).then(|| m(x0)),
        cantilever_right: (layout.purlin_length - x_end > 1e-9)
            .then(|| m(layout.purlin_length - x_end)),
        slope_deg: 0.0,
        hinges: vec![],
    };

    // (nume, căpriorul de la care vin reacțiunile, reazemul, nr. ape, poziția, înălțimea popului)
    type PurlinDef<'a> = (String, &'a BeamAnalysis, usize, f64, f64, Option<f64>);
    let mut purlin_defs: Vec<PurlinDef> = Vec::new();
    if let (Some(i), Some(px)) = (purlin_idx, g.purlin_x) {
        match &rafter_right {
            Some(rr) => {
                purlin_defs.push((
                    "Pană intermediară stânga".into(),
                    &rafter,
                    i,
                    1.0,
                    px,
                    g.post_height_purlin,
                ));
                purlin_defs.push((
                    "Pană intermediară dreapta".into(),
                    rr,
                    i,
                    1.0,
                    px,
                    g.post_height_purlin,
                ));
            }
            None => purlin_defs.push((
                "Pană intermediară".into(),
                &rafter,
                i,
                1.0,
                px,
                g.post_height_purlin,
            )),
        }
    }
    if let Some(i) = ridge_idx {
        purlin_defs.push((
            "Pană de coamă".into(),
            &rafter,
            i,
            2.0,
            g.half(),
            g.post_height_ridge,
        ));
    }

    let ridge_on_collar = g.ridge_post_on_collar;
    if ridge_on_collar && (g.purlin_x.is_none() || !g.ridge_purlin) {
        return Err(geo_err(
            "popul de coamă pe clești cere pană intermediară și pană de coamă",
        ));
    }
    let mut purlins = Vec::new();
    for (name, src, idx, count, x, post_h) in purlin_defs {
        // fiecare căprior descarcă în pană, pe fiecare acțiune: R_căprior · nr. căpriori (1 sau 2 ape)
        let r = support_of(src, idx);
        let loads: Vec<ElementLoad> = r
            .iter()
            .enumerate()
            .filter(|(_, v)| v.abs() > 1e-12)
            .flat_map(|(a, v)| {
                layout.rafters.iter().map(move |&xr| ElementLoad {
                    action: a,
                    load: LoadSpec::Point {
                        value: v * count,
                        x: xr,
                        direction: LoadDirection::GravityLength,
                    },
                })
            })
            .collect();
        let el = BeamElement {
            name: format!("{} · {}", inp.name, name.to_lowercase()),
            member: inp.members.purlin.clone(),
            beam: purlin_model.clone(),
            tributary_width: None,
            self_weight: true,
            auto_snow: false,
            auto_wind: None,
            auto_seismic: false,
            loads,
            sls: SlsOptions {
                category: DeflectionCategory::RaftersAndPurlins,
                provisional: false,
                precamber: m(0.0),
            },
            panel: None,
            deck: None,
        };
        let analysis = analyze_beam(&BeamAnalysisInput {
            element: el,
            actions: ra.clone(),
            snow: None,
            wind: None,
            seismic: None,
        })?;
        let mut analysis = analysis;
        let lateral = if g.rafters_fixed_on_purlins && Some(idx) == purlin_idx {
            let h: Vec<f64> = analysis
                .actions
                .iter()
                .map(|a| {
                    src.actions
                        .iter()
                        .position(|b| b.name == a.name)
                        .map(|k| in_kn(src.action_reactions[k][idx].fx) * count)
                        .unwrap_or(0.0)
                })
                .collect();
            let posts_x: Vec<f64> = layout.posts.iter().map(|p| p.x).collect();
            apply_lateral(
                &mut analysis,
                &inp.members.purlin,
                layout.purlin_length,
                &posts_x,
                &layout.rafters,
                h,
            )
        } else {
            None
        };
        let pa = &analysis.actions;

        // Popi și contrafișe
        let on_collar = ridge_on_collar && Some(idx) == ridge_idx;
        let height = if on_collar {
            // de la clește (la cota penei intermediare) până sub pana de coamă
            g.rise_at(x) - g.rise_at(g.purlin_x.unwrap_or(0.0)) - ridge_collar_offset(inp).max(0.02)
        } else {
            post_h.unwrap_or_else(|| g.rise_at(x))
        }
        .max(0.1);
        let beta = g.brace_angle_deg.to_radians();
        let brace_len = g.brace_offset.map(|b| b / beta.cos());
        let mut posts = Vec::new();
        let mut braces = Vec::new();
        let post_sw = in_kn_per_m(self_weight_of(&inp.members.post)) * height;
        let perm = first_permanent(pa);
        let react = |k: usize| -> Vec<f64> {
            analysis
                .action_reactions
                .iter()
                .map(|rr| in_kn(rr[k].fz))
                .collect()
        };
        for (pi, post) in layout.posts.iter().enumerate() {
            // reacțiunea penei pe pop + componentele verticale ale contrafișelor lui
            let mut n = vec![0.0; pa.len()];
            for (k, s) in sup.iter().enumerate() {
                let mine = match s.1 {
                    PurlinSupport::Post(i) => i == pi,
                    PurlinSupport::Brace { post } => post == pi,
                };
                if mine {
                    for (a, r) in react(k).into_iter().enumerate() {
                        n[a] -= r;
                    }
                }
            }
            if let Some(p) = perm {
                n[p] -= post_sw;
            }
            let mut am = axial_member(
                format!("Pop {} ({})", pi + 1, name.to_lowercase()),
                &inp.members.post,
                height,
                pa,
                n,
            );
            am.x = post.x;
            if g.post_sills && !on_collar {
                let at_end = post.x <= 1e-6 || post.x >= layout.purlin_length - 1e-6;
                am.sill = Some(check_post_on_sill(
                    &inp.members.sill,
                    inp.members.post.section,
                    pa,
                    &am.n_per_action,
                    at_end,
                ));
            }
            posts.push(am);
        }
        if let Some(bl) = brace_len {
            for (k, s) in sup.iter().enumerate() {
                if let PurlinSupport::Brace { post } = s.1 {
                    let n: Vec<f64> = react(k).into_iter().map(|r| -r / beta.sin()).collect();
                    let side = if s.0 < layout.posts[post].x {
                        "stânga"
                    } else {
                        "dreapta"
                    };
                    let mut am = axial_member(
                        format!(
                            "Contrafișă pop {} {} ({})",
                            post + 1,
                            side,
                            name.to_lowercase()
                        ),
                        &inp.members.brace,
                        bl,
                        pa,
                        n,
                    );
                    am.x = s.0;
                    am.post = Some(post);
                    braces.push(am);
                }
            }
        }
        purlins.push(PurlinResult {
            name,
            analysis,
            x,
            rafters: count,
            posts,
            braces,
            lateral,
        });
    }

    // ---------------- Cleștii de sub popii de coamă ----------------
    let ridge_collar = if ridge_on_collar && purlins.len() >= 2 {
        Some(ridge_collars(
            inp,
            &mut purlins,
            &layout,
            &rafter,
            &rafter_member,
        )?)
    } else {
        None
    };

    // ---------------- Cosoroabele ----------------
    // căpriorul scaunului cu pop de coamă pe clește aduce în plus forța din cadrul scaunului
    let scaun_extra = |acts: &[Action]| -> Option<(Vec<f64>, Vec<f64>)> {
        let rc = ridge_collar.as_ref()?;
        let ra = &purlins.last()?.analysis.actions;
        let map = |v: &[f64]| -> Vec<f64> {
            acts.iter()
                .map(|a| {
                    ra.iter()
                        .position(|b| b.name == a.name)
                        .map_or(0.0, |k| v[k])
                })
                .collect()
        };
        Some((map(&rc.wall_h_per_action), map(&rc.wall_v_per_action)))
    };
    let plate = |name: &str, src: &BeamAnalysis| {
        let (h, v): (Vec<f64>, Vec<f64>) = src
            .action_reactions
            .iter()
            .map(|r| (in_kn(r[0].fx), in_kn(r[0].fz)))
            .unzip();
        check_wall_plate(
            name.into(),
            &inp.members.wall_plate,
            in_mm(inp.members.rafter.section.b),
            g.rafter_spacing,
            layout.purlin_length,
            &layout.rafters,
            g.anchor_spacing,
            &src.actions,
            h,
            v,
            scaun_extra(&src.actions),
        )
    };
    let wall_plates: Vec<WallPlateResult> = match &rafter_right {
        Some(rr) => vec![
            plate("Cosoroabă stânga", &rafter),
            plate("Cosoroabă dreapta", rr),
        ],
        None => vec![plate("Cosoroabă", &rafter)],
    }
    .into_iter()
    .flatten()
    .collect();

    // ancora cea mai încărcată: la scaun, forța lui în plus vine toată pe o ancoră
    // (h·r + Δh = (h + Δh/r)·r)
    let plate_hv: Vec<(Vec<f64>, Vec<f64>)> = wall_plates
        .iter()
        .map(|w| match &w.scaun {
            Some(sc) if w.anchor_ratio > 1e-9 => (
                w.h_per_action
                    .iter()
                    .zip(&sc.h_per_action)
                    .map(|(h, d)| h + d / w.anchor_ratio)
                    .collect(),
                w.v_per_action
                    .iter()
                    .zip(&sc.v_per_action)
                    .map(|(v, d)| v + d / w.anchor_ratio)
                    .collect(),
            ),
            _ => (w.h_per_action.clone(), w.v_per_action.clone()),
        })
        .collect();
    let plate_src: Vec<(String, &[f64], &[f64], f64)> = wall_plates
        .iter()
        .zip(&plate_hv)
        .map(|(w, (h, v))| (w.name.clone(), h.as_slice(), v.as_slice(), w.anchor_ratio))
        .collect();
    // la panou sunt doi clești (câte unul pe fiecare față): prinderea se verifică pe unul
    let collar_faces = if panel_girder.is_some() { 2.0 } else { 1.0 };
    let one = |c: &AxialMember| -> (String, Vec<f64>) {
        (
            c.name.clone(),
            c.n_per_action.iter().map(|n| n / collar_faces).collect(),
        )
    };
    let mut collar_n_one: Vec<(String, Vec<f64>)> =
        collar.iter().chain(collar2.iter()).map(one).collect();
    // cleștele de sub popul de coamă: prins de căpriorii scaunului, ține tot cadrul (tirant)
    if let Some(rc) = &ridge_collar {
        let ra = &purlins[purlins.len() - 1].analysis.actions;
        let n: Vec<f64> = rafter
            .actions
            .iter()
            .map(|a| {
                ra.iter()
                    .position(|b| b.name == a.name)
                    .map_or(0.0, |k| rc.member.n_per_action[k])
            })
            .collect();
        collar_n_one.push(("Clește sub popul de coamă (scaun)".into(), n));
    }
    let joints = crate::joints::roof_joints(
        &inp.joints,
        &crate::joints::RoofJointSources {
            geometry: g,
            rafter_design: &inp.members.rafter,
            collar_design: &inp.members.collar,
            wall_plate_design: &inp.members.wall_plate,
            purlin_design: &inp.members.purlin,
            rafter: &rafter,
            collars: collar_n_one
                .iter()
                .map(|(n, v)| (n.as_str(), v.as_slice()))
                .collect(),
            ridge: ridge_force.as_deref().map(|f| {
                (
                    f,
                    panel_girder
                        .as_ref()
                        .map_or(1.0, |gd| 2.0 * gd.lines as f64),
                )
            }),
            plates: plate_src,
        },
    );

    // împingerea pe un modul = forța din clește la nivelul cosoroabei
    let collar_wall = match (&inp.collar_wall, &collar) {
        (Some(cw), Some(c)) => {
            let f = cw.stud_height / (cw.stud_height - cw.depth).max(1e-9);
            let h: Vec<f64> = c.n_per_action.iter().map(|n| n / f).collect();
            // reazemul vertical al căpriorului (modulului) pe talpă
            let v = wall_plates
                .first()
                .map(|w| w.v_per_action.clone())
                .unwrap_or_default();
            Some(
                crate::roof::collar_wall::analyze_collar_wall(
                    cw,
                    &inp.members.collar,
                    &h,
                    &v,
                    &rafter.actions,
                    collar_faces,
                )
                .map_err(|e| geo_err(&e))?,
            )
        }
        _ => None,
    };
    let mut joints = joints;
    if let Some(cw) = &collar_wall {
        joints.extend(cw.joints.iter().cloned());
    }
    let max_utilization = purlins
        .iter()
        .flat_map(|p| {
            std::iter::once(p.analysis.max_utilization)
                .chain(p.posts.iter().map(|a| a.max_utilization))
                .chain(
                    p.posts
                        .iter()
                        .filter_map(|a| a.sill.as_ref().map(|s| s.max_utilization)),
                )
                .chain(p.braces.iter().map(|a| a.max_utilization))
        })
        .chain(rafter_right.iter().map(|r| r.max_utilization))
        .chain(collar.iter().map(|c| c.max_utilization))
        .chain(collar2.iter().map(|c| c.max_utilization))
        .chain(wall_plates.iter().map(|c| c.max_utilization))
        .chain(joints.iter().map(|j| j.report.max_utilization))
        .chain(collar_wall.iter().map(|c| c.max_utilization))
        .chain(
            ridge_collar
                .iter()
                .map(|c| c.member.max_utilization.max(c.rafter.max_utilization)),
        )
        .fold(rafter.max_utilization, f64::max);
    let hip = match &inp.hip {
        Some(h) => Some(crate::roof::hip::analyze_hip(inp, h)?),
        None => None,
    };
    let valley = match &inp.valley {
        Some(v) => Some(crate::roof::valley::analyze_valley(inp, v)?),
        None => None,
    };
    let max_utilization = hip
        .iter()
        .map(|h| h.max_utilization)
        .chain(valley.iter().map(|v| v.max_utilization))
        .fold(max_utilization, f64::max);
    Ok(RoofAnalysis {
        rafter,
        purlins,
        max_utilization,
        ok: max_utilization <= 1.0 + 1e-9,
        rafter_wind,
        wind_e,
        layout,
        rafter_right,
        collar,
        collar2,
        thrust,
        wall_plates,
        joints,
        collar_wall,
        hip,
        ridge_collar,
        valley,
        generated: None,
    })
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

/// Cadrul transversal al unui scaun cu popul de coamă pe clește: căpriorii perechii de la scaun
/// (continui peste pana intermediară, articulați la coamă), cleștele prins articulat de căpriori la
/// nivelul penelor intermediare, popul de coamă articulat pe mijlocul cleștelui, popii penelor
/// intermediare. Reazeme: cosoroaba stângă fixă, cea dreaptă simplă (împingerea o ia cleștele),
/// popii articulați jos. Se încarcă cu 1 kN vertical la coamă: forța penei de coamă se împarte
/// între pop (care încovoaie cleștele) și căpriori (triunghi cu cleștele ca tirant).
struct CollarFrameUnit {
    n_collar: f64,
    m_collar: f64,
    v_collar: f64,
    post_share: f64,
    rafter_n: f64,
    /// Momentul maxim în căpriorul scaunului și forța axială în aceeași secțiune
    rafter_m: f64,
    rafter_n_at_m: f64,
    /// Reacțiunea verticală în jos la baza fiecărui pop intermediar [kN]
    purlin_post: f64,
    /// Forța pe cosoroabă (căpriorii articulați pe ambele cosoroabe): spre exterior, în jos [kN]
    wall_h: f64,
    wall_v: f64,
}

/// Cota axei cleștelui de sub popul de coamă deasupra axei penei intermediare [m].
pub fn ridge_collar_offset(inp: &PurlinRoofInput) -> f64 {
    inp.geometry.ridge_collar_offset.unwrap_or_else(|| {
        (in_mm(inp.members.purlin.section.h) + in_mm(inp.members.collar.section.h)) / 2000.0
    })
}

fn collar_frame_unit(
    inp: &PurlinRoofInput,
    px: f64,
    post_h: f64,
) -> Result<CollarFrameUnit, RoofError> {
    use wc_statics::{solve, Frame, LoadCase, Member, NodalLoad, Node, Support};
    let g = &inp.geometry;
    let (half, l) = (g.half(), g.span);
    let hp = g.rise_at(px);
    let hr = g.rise_at(half);
    // cleștele prins de căpriori puțin deasupra penei
    let hc = hp + ridge_collar_offset(inp).max(0.02);
    let xc = hc / g.tan();
    if xc >= half - 0.05 {
        return Err(geo_err(
            "cleștele de sub popul de coamă iese peste coamă; micșorează cota lui",
        ));
    }
    let nodes = vec![
        Node::new(m(0.0), m(0.0)),
        Node::new(m(px), m(hp)),
        Node::new(m(half), m(hr)),
        Node::new(m(l - px), m(hp)),
        Node::new(m(l), m(0.0)),
        Node::new(m(half), m(hc)),
        Node::new(m(px), m(hp - post_h)),
        Node::new(m(l - px), m(hp - post_h)),
        Node::new(m(xc), m(hc)),
        Node::new(m(l - xc), m(hc)),
    ];
    let bar = |i, j, d: &MemberDesign, hi: bool, hj: bool| {
        let p = d.material.props();
        Member {
            i,
            j,
            e: p.e0_mean,
            g: p.g_mean,
            area: d.section.area(),
            inertia: d.section.i_y(),
            shear_factor: 5.0 / 6.0,
            hinge_i: hi,
            hinge_j: hj,
            hinges: vec![],
        }
    };
    let (r, c, p) = (&inp.members.rafter, &inp.members.collar, &inp.members.post);
    let members = vec![
        bar(0, 1, r, false, false),
        bar(1, 8, r, false, false),
        bar(8, 2, r, false, true),
        bar(2, 9, r, false, false),
        bar(9, 3, r, false, false),
        bar(3, 4, r, false, false),
        bar(8, 5, c, true, false),
        bar(5, 9, c, false, true),
        bar(5, 2, p, true, true),
        bar(6, 1, p, true, true),
        bar(7, 3, p, true, true),
    ];
    let frame = Frame {
        nodes,
        members,
        supports: vec![
            Support::pinned(0),
            Support::roller(4),
            Support::pinned(6),
            Support::pinned(7),
        ],
        segments: 10,
    };
    let lc = LoadCase {
        member_loads: vec![],
        nodal_loads: vec![NodalLoad {
            node: 2,
            fx: kn(0.0),
            fz: kn(-1.0),
            my: wc_common::units::knm(0.0),
        }],
    };
    let res = solve(&frame, &lc).map_err(|e| RoofError::Analysis(AnalysisError::Statics(e)))?;
    // pentru cosoroabe: aceleași căpriori, articulați pe ambele cosoroabe (preiau și împingerea)
    let mut frame2 = frame.clone();
    frame2.supports[1] = Support::pinned(4);
    let res2 = solve(&frame2, &lc).map_err(|e| RoofError::Analysis(AnalysisError::Statics(e)))?;
    let (wall_h, wall_v) = res2
        .reactions
        .iter()
        .find(|r| r.node == 0)
        .map(|r| (in_kn(r.fx), in_kn(r.fz)))
        .unwrap_or((0.0, 0.0));
    let st = |k: usize| res.members[k].stations.iter();
    let (mut n_c, mut m_c, mut v_c) = (0.0f64, 0.0f64, 0.0f64);
    for k in [6, 7] {
        for s in st(k) {
            n_c = in_kn(s.n);
            if in_knm(s.m).abs() > m_c.abs() {
                m_c = in_knm(s.m);
            }
            v_c = v_c.max(in_kn(s.v).abs());
        }
    }
    let post_n = st(8).map(|s| in_kn(s.n)).next().unwrap_or(0.0);
    let rafter_n = st(2).map(|s| in_kn(s.n)).fold(0.0f64, |a, b| a.min(b));
    let (mut rafter_m, mut rafter_n_at_m) = (0.0f64, 0.0f64);
    for k in [0, 1, 2] {
        for s in st(k) {
            if in_knm(s.m).abs() > rafter_m.abs() {
                rafter_m = in_knm(s.m);
                rafter_n_at_m = in_kn(s.n);
            }
        }
    }
    let purlin_post = res
        .reactions
        .iter()
        .find(|r| r.node == 6)
        .map(|r| in_kn(r.fz))
        .unwrap_or(0.0);
    Ok(CollarFrameUnit {
        n_collar: n_c,
        m_collar: m_c,
        v_collar: v_c,
        post_share: -post_n,
        rafter_n,
        rafter_m,
        rafter_n_at_m,
        purlin_post,
        wall_h,
        wall_v,
    })
}

/// Fiecare pop de coamă reazemă la mijlocul unui clește prins de căpriorii scaunului; forța lui se
/// împarte după cadrul scaunului (`collar_frame_unit`). Popii penelor intermediare primesc
/// reacțiunile cadrului (pe acțiuni) și se reverifică (cu talpa de sub ei).
fn ridge_collars(
    inp: &PurlinRoofInput,
    purlins: &mut [PurlinResult],
    layout: &RoofLayout,
    rafter: &BeamAnalysis,
    rafter_member: &MemberDesign,
) -> Result<RidgeCollar, RoofError> {
    let g = &inp.geometry;
    let px = g.purlin_x.unwrap_or(0.0);
    let span = g.span - 2.0 * (px + ridge_collar_offset(inp).max(0.02) / g.tan());
    if span < 0.3 {
        return Err(geo_err(
            "penele intermediare sunt prea apropiate pentru clește",
        ));
    }
    let ridge = purlins.len() - 1;
    let post_h = purlins
        .first()
        .and_then(|p| p.posts.first())
        .map_or(g.rise_at(px), |a| a.length);
    let u = collar_frame_unit(inp, px, post_h)?;
    let ridge_actions = purlins[ridge].analysis.actions.clone();
    let mut member = inp.members.collar.clone();
    let user = member.stability;
    // cleștele dublu prinde popul la mijloc: din plan și la deversare e ținut acolo
    member.stability = Stability {
        l_ef_y: user.l_ef_y.or(Some(m(span))),
        l_ef_z: user.l_ef_z.or(Some(m(span / 2.0))),
        l_ef_ltb: user.l_ef_ltb.or(Some(m(span / 2.0))),
        ..user
    };
    let sw = in_kn_per_m(self_weight_of(&inp.members.collar));
    let perm = first_permanent(&ridge_actions);
    let mut best: Option<RidgeCollar> = None;
    // pentru cosoroabe: forța cea mai mare de la un pop de coamă, pe fiecare acțiune
    let mut p_env = vec![0.0f64; ridge_actions.len()];
    for post in &purlins[ridge].posts {
        for (k, n) in post.n_per_action.iter().enumerate() {
            if n.abs() > p_env[k].abs() {
                p_env[k] = -n;
            }
        }
    }
    for pi in 0..purlins[ridge].posts.len() {
        // forța de la pana de coamă (fără greutatea popului scurt, mică)
        let p_a: Vec<f64> = purlins[ridge].posts[pi]
            .n_per_action
            .iter()
            .map(|n| -n)
            .collect();
        let forces: Vec<DesignForces> = p_a
            .iter()
            .enumerate()
            .map(|(a, p)| {
                let m_sw = if Some(a) == perm {
                    sw * span * span / 8.0
                } else {
                    0.0
                };
                DesignForces {
                    n: kn(p * u.n_collar),
                    m_y: wc_common::units::knm(p * u.m_collar.abs() + m_sw),
                    v_z: kn(p * u.v_collar),
                    ..Default::default()
                }
            })
            .collect();
        let report = check_element_with_actions(&ElementWithActions {
            member: member.clone(),
            actions: ridge_actions.clone(),
            forces,
        })
        .expect("aceleași dimensiuni");
        let max_utilization = report
            .governing
            .map(|k| report.results[k].report.max_utilization)
            .unwrap_or(0.0);
        let am = AxialMember {
            name: format!("Clește sub popul de coamă {}", pi + 1),
            length: span,
            n_per_action: p_a.iter().map(|p| p * u.n_collar).collect(),
            report,
            max_utilization,
            x: purlins[ridge].posts[pi].x,
            post: Some(pi),
            sill: None,
        };
        // popii intermediari: reacțiunea cadrului (în loc de nimic, cum era fără clește)
        for pr in purlins[..ridge].iter_mut() {
            let pa = pr.analysis.actions.clone();
            let Some(post) = pr.posts.get_mut(pi) else {
                continue;
            };
            let mut nn = post.n_per_action.clone();
            for (k, a) in ridge_actions.iter().enumerate() {
                if let Some(j) = pa.iter().position(|b| b.name == a.name) {
                    nn[j] -= p_a[k] * u.purlin_post;
                    if Some(k) == perm {
                        nn[j] -= sw * span / 2.0;
                    }
                }
            }
            let mut a2 = axial_member(post.name.clone(), &inp.members.post, post.length, &pa, nn);
            a2.x = post.x;
            if post.sill.is_some() {
                let at_end = post.x <= 1e-6 || post.x >= layout.purlin_length - 1e-6;
                a2.sill = Some(check_post_on_sill(
                    &inp.members.sill,
                    inp.members.post.section,
                    &pa,
                    &a2.n_per_action,
                    at_end,
                ));
            }
            *post = a2;
        }
        // popul de coamă duce doar partea lui din forță
        let rp = &mut purlins[ridge].posts[pi];
        let n_post: Vec<f64> = rp.n_per_action.iter().map(|n| n * u.post_share).collect();
        let mut a3 = axial_member(
            rp.name.clone(),
            &inp.members.post,
            rp.length,
            &ridge_actions,
            n_post,
        );
        a3.x = rp.x;
        *rp = a3;
        // căpriorul scaunului: eforturile lui + cele din forța de calcul maximă de la coamă
        let (mut p_d, mut pc) = (0.0f64, String::new());
        for c in wc_actions::combinations::uls(&ridge_actions) {
            let v: f64 = c.factors.iter().zip(&p_a).map(|(f, p)| f * p).sum();
            if v > p_d {
                p_d = v;
                pc = c.name.clone();
            }
        }
        let gov = rafter.governing.map(|k| &rafter.combos[k]);
        let own_n = gov.map_or(0.0, |c| in_kn(c.governing_n));
        let own_m = gov.map_or(0.0, |c| in_knm(c.governing_m).abs());
        let own_v = gov.map_or(0.0, |c| in_kn(c.governing_v).abs());
        let duration = gov.map_or(wc_common::LoadDuration::ShortTerm, |c| {
            c.combination.duration
        });
        let rf = DesignForces {
            n: kn(own_n + p_d * u.rafter_n_at_m.min(u.rafter_n)),
            m_y: wc_common::units::knm(own_m + p_d * u.rafter_m.abs()),
            v_z: kn(own_v),
            ..Default::default()
        };
        let rr = wc_ec5::check_member(rafter_member, &rf, duration);
        let scaun = ScaunRafter {
            forces: rf,
            p_d,
            combination: pc,
            max_utilization: rr.max_utilization,
            report: rr,
        };
        if best.as_ref().is_none_or(|b| {
            am.max_utilization.max(scaun.max_utilization)
                > b.member.max_utilization.max(b.rafter.max_utilization)
        }) {
            best = Some(RidgeCollar {
                rafter: scaun,
                member: am,
                n_unit: u.n_collar,
                m_unit: u.m_collar.abs(),
                post_share: u.post_share,
                rafter_n_unit: u.rafter_n,
                span,
                post: pi,
                wall_h_unit: u.wall_h,
                wall_v_unit: u.wall_v,
                wall_h_per_action: p_env.iter().map(|p| p * u.wall_h).collect(),
                wall_v_per_action: p_env.iter().map(|p| p * u.wall_v).collect(),
            });
        }
    }
    best.ok_or_else(|| geo_err("pana de coamă nu are popi"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::panel::tests::md as member;
    use wc_materials::StrengthClass;

    pub(crate) fn input(g: RoofGeometry) -> PurlinRoofInput {
        PurlinRoofInput {
            name: "Ș1".into(),
            geometry: g,
            members: RoofMembers {
                rafter: member(100.0, 160.0),
                purlin: member(150.0, 200.0),
                post: member(150.0, 150.0),
                brace: member(100.0, 100.0),
                collar: member(80.0, 160.0),
                wall_plate: member(150.0, 150.0),
                sill: member(150.0, 150.0),
            },
            dead_load: 0.5,
            rafter_loads: vec![],
            auto_snow: false,
            wind_zone: None,
            wind_all_zones: false,
            actions: vec![Action::new("G", ActionKind::Permanent)],
            snow: None,
            wind: None,
            seismic: None,
            joints: Default::default(),
            panel: None,
            collar_wall: None,
            hip: None,
            valley: None,
            outline: None,
            hipped_wind: None,
        }
    }

    pub(crate) fn geom() -> RoofGeometry {
        RoofGeometry {
            span: 8.0,
            slope_deg: 0.0,
            overhang: 0.0,
            rafter_spacing: 1.0,
            purlin_x: None,
            ridge_purlin: true,
            frame_spacing: 4.0,
            frame_bays: 1,
            brace_offset: None,
            brace_angle_deg: 45.0,
            post_height_purlin: None,
            post_height_ridge: Some(3.0),
            rafter_joint: RafterJoint::Continuous,
            posts: None,
            purlin_length: None,
            rafter_offset: 0.0,
            ridge_hinge: false,
            collar: false,
            collar_height: None,
            collar2_height: None,
            anchor_spacing: 1.0,
            eave_snow: false,
            batten_spacing: None,
            post_sills: true,
            rafters_fixed_on_purlins: false,
            ridge_post_on_collar: false,
            ridge_collar_offset: None,
        }
    }

    #[test]
    fn chain_simple_ridge_purlin() {
        // Căprior orizontal (0°) 4 m pe cosoroabă și pana de coamă, g = 0,5 kN/m² · 1 m.
        let mut inp = input(geom());
        inp.members.rafter.material = StrengthClass::C24;
        let r = analyze_purlin_roof(&inp).unwrap();
        let sw_r = in_kn_per_m(self_weight_of(&inp.members.rafter));
        // reacțiunea la coamă pe acțiunea G: (0,5 + g_căprior) · 4 / 2
        let r_ridge = (0.5 + sw_r) * 4.0 / 2.0;
        assert!((in_kn(r.rafter.action_reactions[0][1].fz) - r_ridge).abs() < 1e-9);
        let p = &r.purlins[0];
        assert_eq!(p.name, "Pană de coamă");
        // pe pană: căpriori la x = 0, 1, 2, 3, 4 m, fiecare P = 2·R (două ape);
        // pana simplu rezemată pe 4 m → R_pop = P·(1 + 0,75 + 0,5 + 0,25) + gp·2
        let sw_p = in_kn_per_m(self_weight_of(&inp.members.purlin));
        let pr = 2.0 * r_ridge;
        assert_eq!(r.layout.rafters, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        let r_pop = pr * 2.5 + sw_p * 4.0 / 2.0;
        assert!((in_kn(p.analysis.action_reactions[0][0].fz) - r_pop).abs() < 1e-9);
        // popul: compresiune = R_pop + greutatea proprie a popului (3 m)
        let sw_post = in_kn_per_m(self_weight_of(&inp.members.post)) * 3.0;
        assert_eq!(p.posts.len(), 2);
        assert!((p.posts[0].n_per_action[0] + r_pop + sw_post).abs() < 1e-9);
        // talpa de sub pop: forța de calcul = 1,35 · N_G (singura acțiune)
        let sill = p.posts[0].sill.as_ref().unwrap();
        assert!((sill.force_d - 1.35 * (r_pop + sw_post)).abs() < 1e-9);
        assert!(sill.max_utilization > 0.0);
        assert!(r.ok);
    }

    #[test]
    fn custom_posts_with_braces_and_cantilever() {
        // pană de 10 m, popi la 1, 5 și 9 m; contrafișe doar la popul din mijloc, pe ambele părți
        let mut g = geom();
        g.brace_offset = Some(1.0);
        g.purlin_length = Some(10.0);
        g.rafter_spacing = 0.8;
        g.rafter_offset = 0.2;
        g.posts = Some(vec![
            PostSpec {
                x: 9.0,
                brace_left: false,
                brace_right: false,
            },
            PostSpec {
                x: 1.0,
                brace_left: false,
                brace_right: false,
            },
            PostSpec {
                x: 5.0,
                brace_left: true,
                brace_right: true,
            },
        ]);
        let r = analyze_purlin_roof(&input(g.clone())).unwrap();
        let p = &r.purlins[0];
        assert_eq!(
            r.layout.posts.iter().map(|p| p.x).collect::<Vec<_>>(),
            vec![1.0, 5.0, 9.0]
        );
        assert_eq!(r.layout.rafters.len(), 13); // 0,2 … 9,8
        assert_eq!(p.posts.len(), 3);
        assert_eq!(p.braces.len(), 2);
        assert_eq!((p.braces[0].x, p.braces[1].x), (4.0, 6.0));
        // console de 1 m la ambele capete
        assert_eq!(p.analysis.parts.len(), 6);
        // echilibru: Σ popi = Σ încărcări pe pană + greutatea popilor
        let total: f64 = p.analysis.action_reactions[0]
            .iter()
            .map(|x| in_kn(x.fz))
            .sum();
        let sw_post = in_kn_per_m(self_weight_of(&input(geom()).members.post)) * 3.0;
        let posts: f64 = p.posts.iter().map(|a| -a.n_per_action[0]).sum();
        assert!((posts - total - 3.0 * sw_post).abs() < 1e-9);
        // contrafișa intră în popul din mijloc: el e cel mai încărcat
        assert!(p.posts[1].n_per_action[0] < p.posts[0].n_per_action[0]);

        // vârf de contrafișă în afara penei → eroare
        g.posts.as_mut().unwrap()[1].brace_left = true; // popul de la x = 1 m
        g.brace_offset = Some(1.5);
        assert!(analyze_purlin_roof(&input(g)).is_err());
    }

    #[test]
    fn braces_take_load_and_feed_posts() {
        let mut g = geom();
        g.brace_offset = Some(1.0);
        g.frame_bays = 2;
        let r = analyze_purlin_roof(&input(g)).unwrap();
        let p = &r.purlins[0];
        // 3 popi, 4 contrafișe
        assert_eq!(p.posts.len(), 3);
        assert_eq!(p.braces.len(), 4);
        // echilibru vertical pe acțiunea G: Σ forțe în popi = încărcarea totală + greutăți proprii popi
        let total_load: f64 = p.analysis.action_reactions[0]
            .iter()
            .map(|rr| in_kn(rr.fz))
            .sum();
        let sw_post = in_kn_per_m(self_weight_of(&input(geom()).members.post)) * 3.0;
        let posts: f64 = p.posts.iter().map(|a| -a.n_per_action[0]).sum();
        assert!((posts - total_load - 3.0 * sw_post).abs() < 1e-9);
        // contrafișa: N = R / sin 45°
        assert!(p.braces.iter().all(|b| b.n_per_action[0] < 0.0));
        assert!((p.braces[0].length - 1.0 / 45f64.to_radians().cos()).abs() < 1e-12);
    }

    #[test]
    fn intermediate_purlin_without_ridge() {
        let mut g = geom();
        g.slope_deg = 40.0;
        g.overhang = 0.6;
        g.purlin_x = Some(2.5);
        g.ridge_purlin = false;
        g.post_height_purlin = Some(2.2);
        let r = analyze_purlin_roof(&input(g)).unwrap();
        assert_eq!(r.purlins.len(), 1);
        assert_eq!(r.purlins[0].name, "Pană intermediară");
        // căprior: consolă la streașină, deschidere 2,5 m, consolă liberă 1,5 m spre coamă
        assert_eq!(r.rafter.parts.len(), 3);
    }

    #[test]
    fn needs_a_rafter_support() {
        let mut g = geom();
        g.ridge_purlin = false;
        assert!(matches!(
            analyze_purlin_roof(&input(g)),
            Err(RoofError::Geometry(_))
        ));
    }

    fn spliced(joint: RafterJoint) -> RoofAnalysis {
        // Căprior orizontal 8 m: cosoroabă, pană intermediară la 4 m, pană de coamă la 8 m (deschidere 16 m)
        let mut g = geom();
        g.span = 16.0;
        g.purlin_x = Some(4.0);
        g.post_height_purlin = Some(3.0);
        g.rafter_joint = joint;
        analyze_purlin_roof(&input(g)).unwrap()
    }

    fn rafter_reactions(r: &RoofAnalysis) -> Vec<f64> {
        r.rafter.action_reactions[0]
            .iter()
            .map(|x| in_kn(x.fz))
            .collect()
    }

    #[test]
    fn rafter_splice_over_purlin() {
        let r = spliced(RafterJoint::OverPurlin);
        let q = 0.5 + in_kn_per_m(self_weight_of(&input(geom()).members.rafter));
        // două grinzi simplu rezemate de 4 m: R = qL/2, qL, qL/2
        for (a, b) in rafter_reactions(&r).iter().zip([2.0 * q, 4.0 * q, 2.0 * q]) {
            assert!((a - b).abs() < 1e-9, "{a} vs {b}");
        }
        // continuu ar da ~1,25·qL pe pană (puțin mai puțin din deformația din forfecare)
        let cont = rafter_reactions(&spliced(RafterJoint::Continuous));
        assert!((cont[1] / (1.25 * 4.0 * q) - 1.0).abs() < 0.02, "{cont:?}");
    }

    #[test]
    fn rafter_gerber_and_overlap() {
        let q = 0.5 + in_kn_per_m(self_weight_of(&input(geom()).members.rafter));
        // articulație la 1 m spre coamă: grinda suspendată de 3 m → R coamă = 1,5 q
        let g = rafter_reactions(&spliced(RafterJoint::Gerber { offset: 1.0 }));
        assert!((g[2] - 1.5 * q).abs() < 1e-9, "{g:?}");
        // spre cosoroabă: oglindit
        let g = rafter_reactions(&spliced(RafterJoint::Gerber { offset: -1.0 }));
        assert!((g[0] - 1.5 * q).abs() < 1e-9, "{g:?}");
        // petrecerea e static continuă
        assert_eq!(
            rafter_reactions(&spliced(RafterJoint::Overlap)),
            rafter_reactions(&spliced(RafterJoint::Continuous))
        );
    }

    #[test]
    fn rafter_splice_needs_both_purlins() {
        let mut g = geom();
        g.rafter_joint = RafterJoint::OverPurlin;
        assert!(analyze_purlin_roof(&input(g.clone())).is_err());
        g.span = 16.0;
        g.purlin_x = Some(4.0);
        g.post_height_purlin = Some(3.0);
        g.rafter_joint = RafterJoint::Gerber { offset: 4.0 };
        assert!(analyze_purlin_roof(&input(g.clone())).is_err());
        g.ridge_purlin = false;
        g.rafter_joint = RafterJoint::OverPurlin;
        assert!(analyze_purlin_roof(&input(g)).is_err());
    }

    /// Vântul pe fața de jos a streașinii: suma reacțiunilor = zonele + streașina, pe proiecție
    #[test]
    fn eave_soffit_wind_on_rafters() {
        let site = |internal_pressure| WindSite {
            q_b: 0.5,
            terrain: wc_loads::TerrainCategory::III,
            z_e: 6.0,
            importance: wc_loads::ImportanceClass::III,
            internal_pressure,
            building: Some(wc_loads::wind::Building {
                length: 14.0,
                width: 8.0,
            }),
        };
        let fz = |a: &BeamAnalysis, i: usize| -> f64 {
            a.action_reactions[i].iter().map(|x| in_kn(x.fz)).sum()
        };
        let sum = |s: &[WindStrip]| -> f64 { s.iter().map(|s| s.q_suction * (s.x2 - s.x1)).sum() };
        let mut g = geom();
        g.overhang = 0.8;
        let mut inp = input(g);
        inp.wind_all_zones = true;
        inp.wind = Some(site(true));
        let r = analyze_purlin_roof(&inp).unwrap();
        let q = site(true).design_qp() * inp.geometry.rafter_spacing;
        let zone = |code: &str| {
            let c = r.rafter_wind.iter().find(|c| c.code == code).unwrap();
            let e = c.eave.unwrap();
            assert!((e.q_suction - q * (0.2 - e.cpe.max(0.0))).abs() < 1e-9);
            let got = fz(&r.rafter, c.action_suction.unwrap());
            assert!(
                (got - sum(&c.strips) - 0.8 * e.q_suction).abs() < 1e-6,
                "{code}"
            );
            // sucțiunea de sub streașină rămâne doar la apăsare
            if c.theta == 0 {
                assert!((e.q_pressure - q * (-0.3 - e.cpe)).abs() < 1e-9);
            }
            e.zone
        };
        assert_eq!(zone("0°/F"), WallZone::D);
        assert_eq!(zone("0°/IJ"), WallZone::E);
        assert_eq!(zone("90°/FG"), WallZone::A);
        assert_eq!(zone("90°/H"), WallZone::B);
        // d = 14 m > e = 8 m
        assert_eq!(zone("90°/I"), WallZone::C);

        // fără streașină nu se schimbă nimic
        inp.geometry.overhang = 0.0;
        let r = analyze_purlin_roof(&inp).unwrap();
        assert!(r.rafter_wind.iter().all(|c| c.eave.is_none()));

        // la 60°, F și H nu au suctiune: fără presiune interioară rămâne doar streașina ridicată
        inp.geometry.overhang = 0.8;
        inp.geometry.slope_deg = 60.0;
        inp.wind = Some(site(false));
        let r = analyze_purlin_roof(&inp).unwrap();
        let c = r.rafter_wind.iter().find(|c| c.code == "0°/F").unwrap();
        let e = c.eave.unwrap();
        assert!((fz(&r.rafter, c.action_suction.unwrap()) - 0.8 * e.q_suction).abs() < 1e-6);
        assert!(e.q_suction < 0.0);

        // perechea de căpriori
        let mut inp = arch(false, false);
        inp.geometry.overhang = 0.8;
        inp.wind_all_zones = true;
        inp.wind = Some(site(true));
        let r = analyze_purlin_roof(&inp).unwrap();
        let right = r.rafter_right.as_ref().unwrap();
        let c = &r.rafter_wind[0];
        let (el, er) = (c.eave.unwrap(), c.eave_right.unwrap());
        assert_eq!((el.zone, er.zone), (WallZone::D, WallZone::E));
        let a = c.action_suction.unwrap();
        // forța din coamă e în echilibru între ape: se compară suma
        let got: f64 = wall_vertical(&r, a);
        let hand = sum(&c.strips) + sum(&c.strips_right) + 0.8 * (el.q_suction + er.q_suction);
        assert!((got - hand).abs() < 1e-6, "{got} {hand} {}", fz(right, a));
    }

    /// Suma verticală pe cele două cosoroabe la perechea de căpriori
    fn wall_vertical(r: &RoofAnalysis, a: usize) -> f64 {
        r.wall_plates.iter().map(|p| p.v_per_action[a]).sum()
    }

    #[test]
    fn rafter_wind_envelope_covers_every_zone() {
        use wc_loads::{ImportanceClass, TerrainCategory};
        let mut g = geom();
        g.slope_deg = 35.0;
        g.post_height_ridge = None;
        let mut inp = input(g);
        inp.wind = Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 8.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: None,
        });
        inp.actions = vec![
            Action::new("G", ActionKind::Permanent),
            // acțiune fără încărcare pe căprior: dispare din lista căpriorului, indexurile se refac
            Action::new("Q", ActionKind::ImposedResidential),
            Action::new("W+", ActionKind::Wind).in_group("vânt"),
            Action::new("W−", ActionKind::Wind).in_group("vânt"),
        ];
        let single: Vec<f64> = [
            RoofZone::F,
            RoofZone::G,
            RoofZone::H,
            RoofZone::I,
            RoofZone::J,
        ]
        .iter()
        .map(|&z| {
            let mut i = inp.clone();
            i.wind_zone = Some(z);
            analyze_purlin_roof(&i).unwrap().rafter.max_utilization
        })
        .collect();
        inp.wind_all_zones = true;
        let r = analyze_purlin_roof(&inp).unwrap();
        assert_eq!(r.rafter_wind.len(), 5);
        // 1 permanentă + 10 de vânt (W+/W− din proiect refolosite pentru zona F)
        assert_eq!(r.rafter.actions.len(), 11);
        assert_eq!(r.rafter.actions[1].name, "W+ F");
        for c in &r.rafter_wind {
            let name = |i: Option<usize>| i.map(|i| r.rafter.actions[i].name.clone());
            assert_eq!(name(c.action_pressure), Some(format!("W+ {}", c.code)));
            assert_eq!(name(c.action_suction), Some(format!("W− {}", c.code)));
        }
        assert!(r.rafter.actions[1..]
            .iter()
            .all(|a| a.exclusive_group.as_deref() == Some("vânt")));
        // nicio combinație nu are două ipoteze de vânt simultan
        assert!(r.rafter.combos.iter().all(|c| {
            c.combination.factors[1..]
                .iter()
                .filter(|&&f| f != 0.0)
                .count()
                <= 1
        }));
        // înfășurătoarea = cea mai defavorabilă zonă
        let worst = single.iter().copied().fold(0.0, f64::max);
        assert!(
            (r.rafter.max_utilization - worst).abs() < 1e-9,
            "{single:?} vs {}",
            r.rafter.max_utilization
        );
        // pana primește toate ipotezele (reacțiuni pe fiecare acțiune)
        assert_eq!(r.purlins[0].analysis.actions.len(), 11);

        // cu dimensiunile clădirii: zone pe fâșii, θ = 0° și 90°
        let mut site = inp.wind.unwrap();
        site.building = Some(wc_loads::wind::Building {
            length: 12.0,
            width: 8.0,
        });
        inp.wind = Some(site);
        let s = analyze_purlin_roof(&inp).unwrap();
        let e = s.wind_e.unwrap();
        // h = 8 m: e0 = min(12, 16) = 12, e90 = min(8, 16) = 8
        assert_eq!((e.e0, e.e90), (12.0, 8.0));
        assert_eq!(s.rafter_wind.len(), 6);
        let f = &s.rafter_wind[0];
        assert_eq!(f.code, "0°/F");
        assert_eq!(f.strips.len(), 2);
        assert!((f.strips[0].x2 - 1.2).abs() < 1e-12);
        assert!((f.strips[1].x2 - 4.0).abs() < 1e-12);
        // θ = 90°: doar suctiune
        assert!(s.rafter_wind[3..]
            .iter()
            .all(|c| c.action_pressure.is_none() && c.action_suction.is_some()));
        // fâșiile sunt mai puțin acoperitoare decât zona F/G pe tot căpriorul
        assert!(s.rafter.max_utilization <= r.rafter.max_utilization + 1e-9);
        assert!(s.rafter.combos.iter().all(|c| {
            s.rafter_wind
                .iter()
                .flat_map(|w| [w.action_pressure, w.action_suction])
                .flatten()
                .filter(|&a| c.combination.factors[a] != 0.0)
                .count()
                <= 1
        }));
    }

    fn arch(purlin: bool, collar: bool) -> PurlinRoofInput {
        // căpriori articulați la coamă, 35°, deschidere 8 m, fără streașină
        let mut g = geom();
        g.slope_deg = 35.0;
        g.ridge_purlin = false;
        g.ridge_hinge = true;
        g.collar = collar;
        g.post_height_ridge = None;
        if purlin {
            g.purlin_x = Some(2.0);
            g.post_height_purlin = Some(2.0);
        }
        input(g)
    }

    #[test]
    fn paeco_panel_roof_is_one_face() {
        // panou cu 2 piese pe față la modul de 1 m = o față cu 2 piese la 0,5 m
        let mut inp = arch(false, true);
        inp.geometry.slope_deg = 45.0;
        inp.geometry.collar_height = Some(0.8);
        inp.geometry.rafter_spacing = 1.0;
        inp.members.rafter.section = wc_materials::RectSection::mm(50.0, 100.0);
        inp.panel = Some(RoofPanel {
            per_face: 2,
            girder: None,
        });
        let p = analyze_purlin_roof(&inp).unwrap();
        let mut eq = inp.clone();
        eq.panel = None;
        eq.geometry.rafter_spacing = 0.5;
        eq.members.rafter.section = wc_materials::RectSection::mm(100.0, 100.0);
        let e = analyze_purlin_roof(&eq).unwrap();
        assert!((p.max_utilization - e.max_utilization).abs() < 1e-12);
        assert!(p.collar.is_some());
    }

    #[test]
    fn ridge_joint_is_checked() {
        let mut inp = arch(false, true);
        inp.geometry.collar_height = Some(0.0);
        assert!(!analyze_purlin_roof(&inp)
            .unwrap()
            .joints
            .iter()
            .any(|j| j.name.starts_with("Coamă")));
        inp.joints.ridge = Some(crate::joints::BoltGroup {
            fastener: wc_connections::Fastener::new(
                wc_connections::FastenerKind::Screw,
                6.0,
                160.0,
                800.0,
            ),
            rows: 1,
            per_row: 2,
            a1: 60.0,
            a2: 30.0,
            a3: 80.0,
        });
        let r = analyze_purlin_roof(&inp).unwrap();
        let j = r
            .joints
            .iter()
            .find(|j| j.name.starts_with("Coamă"))
            .expect("coama");
        // simetric, sub greutatea proprie coama are doar compresiune (prin contact): tăietoarea vine
        // din încărcările nesimetrice (zăpadă (ii), vânt)
        assert!(j.report.max_utilization > 0.0 && j.report.max_utilization.is_finite());
        assert!(r.max_utilization >= j.report.max_utilization);
    }

    #[test]
    fn second_collar_row_props_the_rafters() {
        let mut inp = arch(false, true);
        inp.geometry.collar_height = Some(0.0);
        let base = analyze_purlin_roof(&inp).unwrap();
        inp.geometry.collar2_height = Some(2.0);
        let r = analyze_purlin_roof(&inp).unwrap();
        let c2 = r.collar2.as_ref().expect("rândul 2");
        // sub greutatea proprie cleștele de sus e comprimat și reduce momentul din căprior
        assert!(c2.n_per_action[0] < 0.0);
        let m = |a: &RoofAnalysis| a.rafter.max_utilization;
        assert!(m(&r) < m(&base));
        assert!(r.max_utilization >= c2.max_utilization);
        // prinderea rândului 2 de căprior se verifică și ea
        let j: Vec<&str> = r.joints.iter().map(|j| j.name.as_str()).collect();
        assert!(j.contains(&"Clește (rândul 2) – căprior"), "{j:?}");
        assert!(j.contains(&"Clește – căprior"));
    }

    #[test]
    fn collar_in_the_wall_studs() {
        let mut inp = arch(false, true);
        inp.geometry.collar_height = Some(0.0);
        let base = analyze_purlin_roof(&inp).unwrap();
        let h = base.collar.as_ref().unwrap().n_per_action[0];
        let stud = member(100.0, 100.0);
        let sc = |d: f64, l: f64| {
            wc_connections::Fastener::new(wc_connections::FastenerKind::Screw, d, l, 800.0)
        };
        inp.collar_wall = Some(crate::roof::collar_wall::CollarWall {
            stud: stud.clone(),
            stud_height: 1.2,
            depth: 0.4,
            top_plate: member(100.0, 50.0),
            top_fastener: sc(6.0, 100.0),
            top_count: 4,
            collar_fastener: sc(8.0, 140.0),
            collar_count: 4,
            friction: 0.0,
            second_plate: None,
        });
        let r = analyze_purlin_roof(&inp).unwrap();
        let cw = r.collar_wall.as_ref().unwrap();
        // frecarea sub reazemul căpriorului descarcă tijele din capul montantului
        let mut fr = inp.clone();
        fr.collar_wall.as_mut().unwrap().friction = 0.25;
        let rf = analyze_purlin_roof(&fr).unwrap();
        let top = |r: &RoofAnalysis| {
            r.collar_wall.as_ref().unwrap().joints[0]
                .report
                .max_utilization
        };
        assert!(top(&rf) < top(&r));
        // talpa a doua cu tije lungi în montant: cale în paralel, H se împarte după Kser
        let mut sp = inp.clone();
        sp.collar_wall.as_mut().unwrap().second_plate =
            Some(crate::roof::collar_wall::SecondPlate {
                thickness: 50.0,
                fastener: sc(6.0, 160.0),
                count: 4,
            });
        let rs = analyze_purlin_roof(&sp).unwrap();
        let j = &rs.collar_wall.as_ref().unwrap().joints;
        assert_eq!(j.len(), 3);
        assert!(j[0].report.max_utilization < top(&r));
        assert!(j[0].description.contains("50%") && j[1].description.contains("50%"));
        let d = &cw.displacement;
        assert!(d.w_inst > 0.0 && d.w_fin > d.w_inst);
        // încovoierea: H·e²·L/(3EI), montant 100×100 C24 (E 11000)
        let ei = 11000.0 * 100.0f64.powi(4) / 12.0;
        assert!((d.bending_per_kn - 400.0f64.powi(2) * 1200.0 / (3.0 * ei) * 1e3).abs() < 1e-9);
        // R_c = H·L/(L−e) = 1,5·H; M = H·e
        assert!((cw.collar_factor - 1.5).abs() < 1e-12);
        assert!((r.collar.as_ref().unwrap().n_per_action[0] - 1.5 * h).abs() < 1e-9);
        let m = wc_common::units::in_knm(cw.stud.forces.m_y).abs();
        assert!(m > 0.0);
        assert_eq!(cw.joints.len(), 2);
        assert!(r.max_utilization >= cw.max_utilization);
    }

    #[test]
    fn vierendeel_panel_roof_is_stiffer() {
        let mut inp = arch(false, true);
        inp.geometry.slope_deg = 45.0;
        inp.geometry.collar_height = Some(0.0);
        inp.geometry.rafter_spacing = 1.0;
        inp.members.rafter.section = wc_materials::RectSection::mm(50.0, 100.0);
        inp.panel = Some(RoofPanel {
            per_face: 2,
            girder: None,
        });
        let sep = analyze_purlin_roof(&inp).unwrap();
        inp.panel.as_mut().unwrap().girder = Some(crate::panel::tests::girder(400.0));
        let vr = analyze_purlin_roof(&inp).unwrap();
        let p = vr.rafter.panel.as_ref().unwrap();
        assert!(p.model.ei_eff > p.model.ei_separate);
        let worst = |r: &RoofAnalysis| {
            let uls = r
                .rafter
                .combos
                .iter()
                .map(|c| c.report.max_utilization)
                .fold(0.0, f64::max);
            let sls = r
                .rafter
                .sls
                .iter()
                .flat_map(|s| s.checks.iter())
                .map(|c| c.utilization)
                .fold(0.0, f64::max);
            (uls, sls)
        };
        let (a, b) = (worst(&sep), worst(&vr));
        assert!(b.0 < a.0 && b.1 < a.1, "{a:?} {b:?}");
        // cleștele la nivelul cosoroabelor preia împingerea
        let c = vr.collar.as_ref().unwrap();
        assert!(c.n_per_action[0] > 0.0);
    }

    #[test]
    fn three_hinged_rafters_thrust() {
        let inp = arch(false, false);
        let r = analyze_purlin_roof(&inp).unwrap();
        let rr = r.rafter_right.as_ref().unwrap();
        let c = 35f64.to_radians().cos();
        let a = 4.0;
        // încărcare pe orizontală: (g + greutate proprie) / cos α
        let w = (0.5 + in_kn_per_m(self_weight_of(&inp.members.rafter))) / c;
        // reacțiunea verticală w·a, împingerea H = w·a² / (2 f), f = a·tg α
        let h = w * a * a / (2.0 * a * 35f64.to_radians().tan());
        let t = r.thrust.as_ref().unwrap();
        assert!(
            (t.per_action[0][0] - h).abs() < 1e-6,
            "{:?} vs {h}",
            t.per_action[0]
        );
        assert!((t.per_action[0][1] - h).abs() < 1e-6);
        assert!((in_kn(r.rafter.action_reactions[0][0].fz) - w * a).abs() < 1e-6);
        assert!((in_kn(r.rafter.action_reactions[0][0].fx) - h).abs() < 1e-6);
        // simetric: aceeași utilizare pe ambele ape, M = 0 la coamă
        assert!((r.rafter.max_utilization - rr.max_utilization).abs() < 1e-9);
        let gc = &r.rafter.combos[r.rafter.governing.unwrap()];
        let top = gc.diagrams.last().unwrap().last().unwrap();
        assert!(
            wc_common::units::in_knm(top.m).abs() < 1e-6,
            "{}",
            wc_common::units::in_knm(top.m)
        );
        // căpriorul e comprimat (efort axial din împingere)
        assert!(in_kn(gc.governing_n) < 0.0);
        assert!(r.purlins.is_empty());
        // cosoroabele primesc împingerea și apăsarea de la fiecare căprior
        assert_eq!(r.wall_plates.len(), 2);
        for p in &r.wall_plates {
            assert!((p.h_per_action[0] - h).abs() < 1e-6);
            assert!((p.v_per_action[0] - w * a).abs() < 1e-6);
            assert!((p.horizontal_d - 1.35 * h).abs() < 1e-6);
            assert!((p.press_d - 1.35 * w * a).abs() < 1e-6);
            assert!(p.uplift_d == 0.0 && p.anchor_tension_d == 0.0);
            assert!(p.anchor_shear_d > 0.0 && p.max_utilization > 0.0);
        }
    }

    #[test]
    fn collar_takes_the_thrust() {
        let r = analyze_purlin_roof(&arch(true, true)).unwrap();
        let col = r.collar.as_ref().unwrap();
        assert!((col.length - 4.0).abs() < 1e-9);
        // sub încărcări gravitaționale cleștele e întins, iar cosoroabele nu mai primesc împingere
        assert!(col.n_per_action[0] > 0.0, "{:?}", col.n_per_action);
        let t = r.thrust.as_ref().unwrap();
        assert!(
            t.per_action[0][0].abs() < 1e-6 && t.per_action[0][1].abs() < 1e-6,
            "{:?}",
            t.per_action[0]
        );
        // două pane intermediare (stânga / dreapta), simetrice sub G
        assert_eq!(r.purlins.len(), 2);
        let (a, b) = (&r.purlins[0].analysis, &r.purlins[1].analysis);
        assert!(
            (in_kn(a.action_reactions[0][0].fz) - in_kn(b.action_reactions[0][0].fz)).abs() < 1e-6
        );

        // fără clește, la aceeași geometrie, apare împingerea
        let r2 = analyze_purlin_roof(&arch(true, false)).unwrap();
        assert!(r2.thrust.as_ref().unwrap().per_action[0][0] > 0.0);
        assert!(r2.collar.is_none());
    }

    #[test]
    fn rafter_pair_wind_and_snow_cases() {
        use wc_loads::snow::ExposureCondition;
        use wc_loads::{ImportanceClass, TerrainCategory};
        let mut inp = arch(true, true);
        inp.wind = Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 8.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: Some(wc_loads::wind::Building {
                length: 12.0,
                width: 8.0,
            }),
        });
        inp.snow = Some(SnowSite {
            s_k: 2.0,
            importance: ImportanceClass::III,
            exposure: ExposureCondition::Normal,
            c_t: 1.0,
            snow_guards: false,
        });
        inp.auto_snow = true;
        inp.wind_all_zones = true;
        let r = analyze_purlin_roof(&inp).unwrap();
        let rr = r.rafter_right.as_ref().unwrap();
        assert_eq!(r.rafter.actions.len(), rr.actions.len());
        assert!(r.rafter.actions.iter().any(|a| a.name == "S (ii)"));
        assert_eq!(r.rafter_wind.len(), 5);
        assert!(r.rafter_wind[0]
            .strips_right
            .iter()
            .any(|s| s.zone == RoofZone::J));
        assert_eq!(r.rafter_wind[0].actions_mixed.len(), 2);
        // vânt și zăpadă (ii) nesimetrice: apele diferă
        assert!((r.rafter.max_utilization - rr.max_utilization).abs() > 1e-6);
        // cel mult o ipoteză de vânt și o ipoteză de zăpadă pe combinație
        let wind: Vec<usize> = (0..r.rafter.actions.len())
            .filter(|&i| r.rafter.actions[i].kind == ActionKind::Wind)
            .collect();
        let snow: Vec<usize> = (0..r.rafter.actions.len())
            .filter(|&i| r.rafter.actions[i].kind == ActionKind::Snow)
            .collect();
        assert_eq!(snow.len(), 2);
        for c in &r.rafter.combos {
            assert!(
                wind.iter()
                    .filter(|&&a| c.combination.factors[a] != 0.0)
                    .count()
                    <= 1
            );
            assert!(
                snow.iter()
                    .filter(|&&a| c.combination.factors[a] != 0.0)
                    .count()
                    <= 1
            );
        }
        // ipotezele simetrice (θ = 90°) dau aceeași împingere pe ambele ape
        let t = r.thrust.as_ref().unwrap();
        for (i, a) in r.rafter.actions.iter().enumerate() {
            if a.name.contains("90°") || a.name == "G" || a.name == "S" {
                let h = t.per_action[i];
                assert!((h[0] - h[1]).abs() < 1e-6, "{}: {h:?}", a.name);
            }
        }
        // sub suctiune, căpriorul din dreapta e tras în sus la fel ca cel din stânga
        let wi = r
            .rafter
            .actions
            .iter()
            .position(|a| a.name == "W− 90°/H")
            .unwrap();
        let (rl, rr2) = (&r.rafter.action_reactions[wi], &rr.action_reactions[wi]);
        for k in 0..rl.len() {
            assert!(
                (in_kn(rl[k].fz) - in_kn(rr2[k].fz)).abs() < 1e-6,
                "{k}: {} vs {}",
                in_kn(rl[k].fz),
                in_kn(rr2[k].fz)
            );
        }
        assert!(r.collar.unwrap().report.results.len() > 10);

        // clește la altă cotă (bara căpriorului se taie): ipotezele simetrice rămân simetrice,
        // iar pe calculul fiecărei ape cosoroaba din dreapta nu primește forță orizontală
        inp.geometry.collar_height = Some(2.0);
        let r = analyze_purlin_roof(&inp).unwrap();
        let rr = r.rafter_right.as_ref().unwrap();
        for (i, a) in r.rafter.actions.iter().enumerate() {
            let h = r.thrust.as_ref().unwrap().per_action[i];
            if a.name.contains("90°") || a.name == "G" || a.name == "S" {
                assert!((h[0] - h[1]).abs() < 1e-6, "{}: {h:?}", a.name);
            }
            assert!(h[1].abs() < 1e-6, "{}: {h:?}", a.name);
            assert!(
                in_kn(rr.action_reactions[i][0].fx).abs() < 1e-6,
                "{}",
                a.name
            );
        }
    }

    #[test]
    fn collar_at_chosen_height() {
        // aceeași cotă ca pana (2·tg35°): același rezultat ca cleștii „la pană”
        let at_purlin = analyze_purlin_roof(&arch(true, true)).unwrap();
        let mut inp = arch(true, true);
        inp.geometry.collar_height = Some(2.0 * 35f64.to_radians().tan());
        let same = analyze_purlin_roof(&inp).unwrap();
        let (a, b) = (at_purlin.collar.unwrap(), same.collar.unwrap());
        assert!((a.n_per_action[0] - b.n_per_action[0]).abs() < 1e-6);

        // mai sus decât pana: clește mai scurt, nod nou pe căprior
        inp.geometry.collar_height = Some(2.0);
        let hi = analyze_purlin_roof(&inp).unwrap();
        let c = hi.collar.as_ref().unwrap();
        let xc = 2.0 / 35f64.to_radians().tan();
        assert!((c.length - 2.0 * (4.0 - xc)).abs() < 1e-9);
        assert!((c.x - xc).abs() < 1e-9);
        // echilibru vertical pe ambele ape sub G: Σ reacțiuni = încărcarea totală
        let total =
            |r: &BeamAnalysis| -> f64 { r.action_reactions[0].iter().map(|x| in_kn(x.fz)).sum() };
        let rr = hi.rafter_right.as_ref().unwrap();
        assert!((total(&hi.rafter) - total(rr)).abs() < 1e-6);
        // forțele de legătură corecte ⇒ pe calculul fiecărei ape cosoroaba nu primește forță
        // orizontală (sub G, simetric, împingerea e toată în clește)
        assert!(in_kn(hi.rafter.action_reactions[0][0].fx).abs() < 1e-6);

        // fără pană intermediară: căpriori + clești (cleștele întins sub G, cosoroabele fără împingere)
        let mut inp = arch(false, true);
        inp.geometry.collar_height = Some(1.5);
        let r = analyze_purlin_roof(&inp).unwrap();
        assert!(r.collar.as_ref().unwrap().n_per_action[0] > 0.0);
        let t = &r.thrust.as_ref().unwrap().per_action[0];
        assert!(t[0].abs() < 1e-6 && t[1].abs() < 1e-6, "{t:?}");
        // momentul în căprior e zero la coamă și nenul la clește
        assert!(r.rafter.max_utilization > 0.0);

        // cota peste coamă → eroare
        inp.geometry.collar_height = Some(3.0);
        assert!(analyze_purlin_roof(&inp).is_err());
    }

    #[test]
    fn collar_needs_purlin_and_ridge_hinge() {
        assert!(analyze_purlin_roof(&arch(false, true)).is_err());
        let mut inp = arch(true, true);
        inp.geometry.ridge_purlin = true;
        assert!(analyze_purlin_roof(&inp).is_err());
    }

    fn total_snow_reaction(inp: &PurlinRoofInput, ra: &BeamAnalysis, name: &str) -> f64 {
        let _ = inp;
        let a = ra.actions.iter().position(|a| a.name == name).unwrap();
        ra.action_reactions[a].iter().map(|r| in_kn(r.fz)).sum()
    }

    #[test]
    fn eave_snow_adds_point_load() {
        use wc_loads::snow::ExposureCondition;
        use wc_loads::ImportanceClass;
        for pair in [false, true] {
            let mut inp = if pair {
                arch(false, false)
            } else {
                input(geom())
            };
            inp.geometry.overhang = 0.6;
            inp.snow = Some(SnowSite {
                s_k: 2.0,
                importance: ImportanceClass::III,
                exposure: ExposureCondition::Normal,
                c_t: 1.0,
                snow_guards: false,
            });
            inp.auto_snow = true;
            let off = analyze_purlin_roof(&inp).unwrap();
            inp.geometry.eave_snow = true;
            let on = analyze_purlin_roof(&inp).unwrap();
            let p = eave_snow_load(&inp, 1.0).unwrap();
            let d = total_snow_reaction(&inp, &on.rafter, "S")
                - total_snow_reaction(&inp, &off.rafter, "S");
            assert!((d - p).abs() < 1e-9, "pair {pair}: {d} vs {p}");
            if pair {
                // cazul (ii): se(0,5·s) pe apa din stânga și se pe cea din dreapta; articulația de la
                // coamă mută o parte între ape, deci se verifică suma reacțiunilor de pe ambele ape
                let rr = on.rafter_right.as_ref().unwrap();
                let rro = off.rafter_right.as_ref().unwrap();
                let d2 = total_snow_reaction(&inp, &on.rafter, "S (ii)")
                    - total_snow_reaction(&inp, &off.rafter, "S (ii)")
                    + total_snow_reaction(&inp, rr, "S (ii)")
                    - total_snow_reaction(&inp, rro, "S (ii)");
                let half = eave_snow_load(&inp, 0.5).unwrap();
                assert!((d2 - p - half).abs() < 1e-9, "{d2} p={p}");
            }
        }
    }

    #[test]
    fn rafter_buckling_lengths() {
        let mut g = geom();
        g.slope_deg = 35.0;
        g.purlin_x = Some(2.4);
        g.batten_spacing = Some(0.35);
        let (b, _, _) = rafter_model(&g).unwrap();
        let st = rafter_stability(&g, &b, Stability::default());
        let l = 2.4 / 35f64.to_radians().cos();
        assert!((in_m(st.l_ef_y.unwrap()) - l).abs() < 1e-9);
        assert!((in_m(st.l_ef_ltb.unwrap()) - l).abs() < 1e-9);
        assert!((in_m(st.l_ef_z.unwrap()) - 0.35).abs() < 1e-9);
        // valorile date de utilizator au prioritate; fără șipci (astereală) z-z e blocat
        g.batten_spacing = None;
        let st = rafter_stability(
            &g,
            &b,
            Stability {
                l_ef_y: Some(m(1.0)),
                ..Default::default()
            },
        );
        assert!((in_m(st.l_ef_y.unwrap()) - 1.0).abs() < 1e-9);
        assert!(st.l_ef_z.is_none());
    }

    #[test]
    fn rafters_fixed_on_purlin_take_horizontal() {
        let mut g = geom();
        g.slope_deg = 35.0;
        g.purlin_x = Some(2.0);
        g.post_height_purlin = Some(2.0);
        let free = analyze_purlin_roof(&input(g.clone())).unwrap();
        g.rafters_fixed_on_purlins = true;
        let fixed = analyze_purlin_roof(&input(g)).unwrap();
        assert!(free.purlins[0].lateral.is_none());
        let p = &fixed.purlins[0];
        let lat = p.lateral.as_ref().unwrap();
        // forța orizontală de pe pană = reacțiunea orizontală a căpriorului la pană
        let rx = |i: usize| in_kn(fixed.rafter.action_reactions[0][i].fx);
        assert!((lat.h_per_action[0] - rx(1)).abs() < 1e-9);
        // echilibru pe orizontală sub G (fără încărcări orizontale): cosoroabă + pană = 0
        assert!((rx(0) + rx(1)).abs() < 1e-9, "{} {}", rx(0), rx(1));
        assert!(rx(1).abs() > 1e-6);
        assert!((lat.h_d - 1.35 * rx(1).abs()).abs() < 1e-9);
        // capul popilor primește forța orizontală; pana se verifică la încovoiere oblică
        assert!(lat.post_top_d.iter().any(|f| *f > 0.0));
        let gc = &p.analysis.combos[p.analysis.governing.unwrap()];
        assert!(gc.report.checks.iter().any(|c| c
            .values
            .iter()
            .any(|v| v.symbol == "σm,z,d" && v.value > 0.0)));
    }

    #[test]
    fn seismic_on_rafters() {
        let mut g = geom();
        g.slope_deg = 30.0;
        let mut inp = input(g);
        inp.seismic = Some(SeismicSite {
            a_g: 0.30,
            importance: wc_loads::ImportanceClass::III,
            q: 1.5,
            ductility: Default::default(),
            beta0: 2.5,
            lambda: 1.0,
            coefficient: None,
        });
        let r = analyze_purlin_roof(&inp).unwrap();
        let s = r.rafter.seismic.expect("seism pe căprior");
        // c = 1,0 · 0,30 · 2,5 / 1,5 = 0,5; G = 0,5 kN/m² · 1 m + greutatea proprie
        let sw = in_kn_per_m(self_weight_of(&inp.members.rafter));
        assert!((s.coefficient - 0.5).abs() < 1e-12);
        assert!((s.weight - (0.5 + sw)).abs() < 1e-9);
        assert!((s.q - 0.5 * s.weight).abs() < 1e-12);
        let seismic = |a: &[Action]| a.iter().filter(|x| x.kind == ActionKind::Seismic).count();
        assert_eq!(seismic(&r.rafter.actions), 2);
        assert!(r.rafter.combos.iter().any(|c| c.combination.kind
            == wc_actions::CombinationKind::UlsSeismic
            && c.combination.duration == wc_common::LoadDuration::Instantaneous));
        // pana preia componenta verticală a reacțiunii seismice
        assert_eq!(seismic(&r.purlins[0].analysis.actions), 2);
    }

    #[test]
    fn rafter_ties_take_wind_uplift() {
        // Suctiune de 1 kN/m² pe căprior: ancorele LK2 de la cosoroabă și coamă preiau ridicarea.
        let mut g = geom();
        g.slope_deg = 30.0;
        let mut inp = input(g);
        inp.actions.push(Action::new("W", ActionKind::Wind));
        inp.rafter_loads.push(ElementLoad {
            action: 1,
            load: LoadSpec::Area {
                value: -1.0,
                direction: LoadDirection::Perpendicular,
            },
        });
        let r = analyze_purlin_roof(&inp).unwrap();
        let ties: Vec<_> = r
            .joints
            .iter()
            .filter(|j| j.name.starts_with("Ancoră căprior"))
            .collect();
        // cosoroabă + coamă, câte două laturi (pe căprior / pe reazem)
        assert_eq!(
            ties.len(),
            4,
            "{:?}",
            ties.iter().map(|t| &t.name).collect::<Vec<_>>()
        );
        for t in &ties {
            let rep = &t.report;
            assert!(rep.governing.is_some());
            let strap = rep
                .cases
                .iter()
                .flat_map(|c| c.checks.iter())
                .filter(|c| c.reference.contains("1993"))
                .map(|c| c.utilization)
                .fold(0.0, f64::max);
            assert!(strap > 0.0, "{}", t.name);
            assert!(rep.max_utilization > 0.0 && rep.max_utilization.is_finite());
        }
    }

    #[test]
    fn ridge_post_on_collar() {
        let mut g = geom();
        g.slope_deg = 35.0;
        g.purlin_x = Some(2.0);
        g.post_height_ridge = None;
        g.ridge_post_on_collar = true;
        g.ridge_collar_offset = Some(0.2);
        let a = analyze_purlin_roof(&input(g.clone())).unwrap();
        let c = a
            .ridge_collar
            .as_ref()
            .expect("cleștele de sub popul de coamă");
        let off = 0.2 / g.tan();
        assert!((c.span - (4.0 - 2.0 * off)).abs() < 1e-9);
        // popul de coamă: de la clește la pana de coamă
        let ridge = a.purlins.last().unwrap();
        let h = (g.half() - 2.0) * g.tan() - 0.2;
        assert!((ridge.posts[0].length - h).abs() < 1e-9);
        assert!(ridge.posts[0].sill.is_none());
        // cadrul scaunului: căpriorii preiau o parte, cleștele e întins
        assert!(c.n_unit > 0.1, "N clește pe 1 kN = {}", c.n_unit);
        assert!(
            c.post_share > 0.0 && c.post_share < 1.0,
            "pop {}",
            c.post_share
        );
        assert!(c.rafter_n_unit < 0.0);
        assert!(c.member.max_utilization > 0.0);
        // căpriorul scaunului primește compresiunea de la coamă
        assert!(c.rafter.p_d > 0.0);
        assert!(c.rafter.max_utilization > a.rafter.max_utilization);
        // nodul clește–căprior al scaunului e verificat cu forța din clește
        let j = a
            .joints
            .iter()
            .find(|j| j.name.starts_with("Clește sub popul de coamă"))
            .expect("nodul clește–căprior");
        assert!(j.report.max_utilization > 0.0);
        println!(
            "nod clește–căprior: {:.0}%",
            j.report.max_utilization * 100.0
        );
        // cosoroaba primește forța în plus de la căpriorul scaunului
        println!(
            "cosoroabă: H {:.3}, V {:.3} pe 1 kN la coamă",
            c.wall_h_unit, c.wall_v_unit
        );
        assert!(c.wall_v_unit > 0.0);
        let wp = &a.wall_plates[0];
        let sc = wp.scaun.as_ref().expect("scaunul pe cosoroabă");
        assert!(sc.press_d > wp.press_d);
        println!(
            "cosoroabă: {:.0}%, apăsare scaun {:.1} kN vs {:.1} kN",
            wp.max_utilization * 100.0,
            sc.press_d,
            wp.press_d
        );
    }
}
