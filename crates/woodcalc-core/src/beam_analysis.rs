//! Analiza completă a unui element de tip grindă (grindă simplă, continuă, consolă, căprior):
//! încărcări pe acțiuni → calcul static → combinații CR 0 → verificări EC5 în fiecare
//! stație, săgeți SLS și verificarea reazemelor.

use crate::panel::{PanelGirder, PanelModel, PanelResult};
use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action, ActionKind, Combination};
use wc_common::units::{
    clean, in_kn, in_m, in_mm, kn, kn_per_m, m, mm, serde_kn, serde_knm, serde_m, serde_mm,
    serde_opt_m, Force, Length, LineLoad, Moment,
};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection, BeamScheme, DeflectionCategory, DeflectionInput};
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport};
use wc_loads::seismic::{SeismicSite, SNOW_PSI2_SEISMIC};
use wc_loads::snow::{mu1, SnowSite};
use wc_loads::wind::{roof_wind, RoofWind, RoofZone, WindError, WindRoof, WindSite};
use wc_statics::{
    solve, BeamError, BeamLoad, BeamModel, BeamPart, FrameResult, LoadDirection, PartKind,
    StaticsError, Stiffness,
};

/// Accelerația gravitațională folosită pentru greutatea proprie.
use wc_common::GRAVITY;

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
}

/// Unde se află elementul pe acoperiș, pentru coeficienții de presiune.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ElementWind {
    pub roof: WindRoof,
    pub zone: RoofZone,
    /// Aria încărcată [m²]; implicit lungimea barei × lățimea aferentă
    #[serde(default)]
    pub area: Option<f64>,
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
    #[serde(default)]
    pub seismic: Option<SeismicDetail>,
    /// Verificările panoului Vierendeel (tălpi, traverse, noduri)
    #[serde(default)]
    pub panel: Option<PanelResult>,
    /// Modelul secțiunii T dulap + OSB (EC5 Anexa B), dacă elementul are placă compusă
    #[serde(default)]
    pub deck: Option<crate::floor::deck::DeckModel>,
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

/// Greutatea proprie a barei pe unitatea de lungime (din ρmean).
/// Modelul panoului Vierendeel al elementului (calibrat pe cea mai lungă parte).
pub fn panel_model_of(el: &BeamElement) -> Result<Option<PanelModel>, AnalysisError> {
    let Some(pg) = &el.panel else {
        return Ok(None);
    };
    let span = el
        .beam
        .parts()
        .iter()
        .map(|p| in_m(p.length))
        .fold(0.0, f64::max);
    let trib = el.tributary_width.map_or(0.0, in_m);
    crate::panel::panel_model(pg, &el.member, trib, span)
        .map(Some)
        .map_err(AnalysisError::Panel)
}

/// Modelul grinzii compuse cu placa OSB (dacă elementul are placă și nu e panou).
pub fn deck_model_of(
    el: &BeamElement,
) -> Result<Option<crate::floor::deck::DeckModel>, AnalysisError> {
    let Some(d) = &el.deck else {
        return Ok(None);
    };
    if el.panel.is_some() {
        return Ok(None);
    }
    let spans: Vec<f64> = el.beam.parts().iter().map(|p| in_mm(p.length)).collect();
    let trib = el.tributary_width.map_or(0.0, in_mm);
    crate::floor::deck::DeckModel::new(d, &el.member, trib, &spans)
        .map(Some)
        .map_err(AnalysisError::Deck)
}

/// Rigiditatea barei pentru calculul static (la panou: secțiunea echivalentă).
pub fn element_stiffness(el: &BeamElement) -> Result<Stiffness, AnalysisError> {
    if let (Some(pg), Some(model)) = (&el.panel, panel_model_of(el)?) {
        return Ok(crate::panel::equivalent_stiffness(pg, &el.member, &model));
    }
    let p = el.member.material.props();
    Ok(Stiffness {
        e: p.e0_mean,
        g: p.g_mean,
        area: el.member.section.area(),
        inertia: el.member.section.i_y(),
    })
}

pub fn self_weight_of(member: &MemberDesign) -> LineLoad {
    let p = member.material.props();
    // ρ [kg/m³] · g [m/s²] · A [m²] = N/m
    let n_per_m = wc_common::units::in_kg_m3(p.rho_mean)
        * GRAVITY
        * (member.section.area() / (m(1.0) * m(1.0))).value;
    kn_per_m(n_per_m / 1000.0)
}

/// Încărcările elementului transformate pe acțiuni, înainte de calculul static.
#[derive(Debug, Clone)]
pub struct PreparedBeam {
    /// Acțiunile care încarcă efectiv elementul (plus cele adăugate automat)
    pub actions: Vec<Action>,
    /// Încărcările pe grindă pentru fiecare acțiune
    pub per_action: Vec<Vec<BeamLoad>>,
    pub self_weight: LineLoad,
    pub snow: Vec<SnowDetail>,
    pub wind: Option<WindDetail>,
    pub seismic: Option<SeismicDetail>,
}

pub fn analyze_beam(inp: &BeamAnalysisInput) -> Result<BeamAnalysis, AnalysisError> {
    analyze_prepared(&inp.element, prepare_beam(inp)?)
}

/// Prima parte a calculului: acțiunile și încărcările pe fiecare acțiune.
pub fn prepare_beam(inp: &BeamAnalysisInput) -> Result<PreparedBeam, AnalysisError> {
    let el = &inp.element;
    for (i, l) in el.loads.iter().enumerate() {
        if l.action >= inp.actions.len() {
            return Err(AnalysisError::BadAction { load: i });
        }
    }
    // Doar acțiunile care încarcă efectiv elementul intră în combinații
    let used: Vec<usize> = (0..inp.actions.len())
        .filter(|&a| el.loads.iter().any(|l| l.action == a))
        .collect();
    let mut actions: Vec<Action> = used.iter().map(|&a| inp.actions[a].clone()).collect();
    let mut loads: Vec<ElementLoad> = el
        .loads
        .iter()
        .map(|l| ElementLoad {
            action: used
                .iter()
                .position(|&a| a == l.action)
                .expect("acțiune folosită"),
            load: l.load,
        })
        .collect();

    let panel = panel_model_of(el)?;
    let sw = match (&panel, el.self_weight) {
        (Some(pm), true) => kn_per_m(pm.timber_weight + pm.straw_weight),
        // paiele se adaugă și când greutatea lemnului e dată separat
        (Some(pm), false) => kn_per_m(pm.straw_weight),
        (None, true) => self_weight_of(&el.member),
        (None, false) => kn_per_m(0.0),
    };
    if wc_common::units::in_kn_per_m(sw) > 0.0 {
        let idx = match actions.iter().position(|a| a.kind == ActionKind::Permanent) {
            Some(i) => i,
            None => {
                actions.push(Action::new("Greutate proprie", ActionKind::Permanent));
                actions.len() - 1
            }
        };
        loads.push(ElementLoad {
            action: idx,
            load: LoadSpec::Line {
                value: wc_common::units::in_kn_per_m(sw),
                direction: LoadDirection::GravityLength,
            },
        });
    }

    let has_manual_snow = loads
        .iter()
        .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
    let auto_snow_from = loads.len();
    if el.auto_snow && !has_manual_snow {
        let idx = match actions.iter().position(|a| a.kind == ActionKind::Snow) {
            Some(i) => i,
            None => {
                let a = inp
                    .actions
                    .iter()
                    .find(|a| a.kind == ActionKind::Snow)
                    .cloned()
                    .unwrap_or_else(|| Action::new("S", ActionKind::Snow));
                actions.push(a);
                actions.len() - 1
            }
        };
        loads.push(ElementLoad {
            action: idx,
            load: LoadSpec::Snow {
                alpha_deg: None,
                factor: 1.0,
            },
        });
    }

    let has_manual_wind = loads
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Wind);
    let mut wind = None;
    if let (Some(ew), false) = (el.auto_wind, has_manual_wind) {
        let site = inp.wind.ok_or(AnalysisError::MissingWindSite)?;
        let w = el
            .tributary_width
            .ok_or(AnalysisError::MissingTributaryWidth)?;
        let length: f64 = el.beam.parts().iter().map(|p| in_m(p.length)).sum();
        let area = ew.area.unwrap_or(length * in_m(w));
        let alpha = el.beam.slope_deg;
        let rw = roof_wind(&site, ew.roof, ew.zone, alpha, area).map_err(AnalysisError::Wind)?;
        // Primele două acțiuni de tip vânt din proiect: presiune, apoi suctiune
        let mut project_wind = inp.actions.iter().filter(|a| a.kind == ActionKind::Wind);
        let group = inp
            .actions
            .iter()
            .find(|a| a.kind == ActionKind::Wind)
            .and_then(|a| a.exclusive_group.clone())
            .unwrap_or_else(|| "vânt".into());
        let mut take = |fallback: &str| {
            let a = project_wind
                .next()
                .cloned()
                .unwrap_or_else(|| Action::new(fallback, ActionKind::Wind).in_group(&group));
            actions.push(a);
            actions.len() - 1
        };
        let ap = take("W+");
        let asu = take("W−");
        let q_p = rw.w_pressure * in_m(w);
        let q_s = rw.w_suction * in_m(w);
        for (a, q) in [(ap, q_p), (asu, q_s)] {
            loads.push(ElementLoad {
                action: a,
                load: LoadSpec::Line {
                    value: q,
                    direction: LoadDirection::Perpendicular,
                },
            });
        }
        wind = Some(WindDetail {
            roof: ew.roof,
            zone: ew.zone,
            alpha_deg: alpha,
            area,
            wind: rw,
            q_pressure: q_p,
            q_suction: q_s,
            action_pressure: ap,
            action_suction: asu,
        });
    }

    let has_manual_seismic = loads
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Seismic);
    let mut seismic = None;
    if let (true, false, Some(site)) = (el.auto_seismic, has_manual_seismic, inp.seismic) {
        let cos = el.beam.slope_deg.to_radians().cos();
        let w = el.tributary_width.map(in_m);
        // încărcarea uniformă pe lungimea barei a unei încărcări (fără forțe concentrate)
        let per_length = |l: &ElementLoad| -> Option<f64> {
            let proj = |d: LoadDirection| {
                if d == LoadDirection::GravityProjected {
                    cos
                } else {
                    1.0
                }
            };
            match l.load {
                LoadSpec::Area { value, direction }
                    if matches!(
                        direction,
                        LoadDirection::GravityLength | LoadDirection::GravityProjected
                    ) =>
                {
                    w.map(|w| value * w * proj(direction))
                }
                LoadSpec::Line { value, direction }
                    if matches!(
                        direction,
                        LoadDirection::GravityLength | LoadDirection::GravityProjected
                    ) =>
                {
                    Some(value * proj(direction))
                }
                LoadSpec::Snow { alpha_deg, factor } => {
                    let site = inp.snow?;
                    let alpha = alpha_deg.unwrap_or(el.beam.slope_deg);
                    w.map(|w| site.roof_load(mu1(alpha, site.snow_guards) * factor) * w * cos)
                }
                _ => None,
            }
        };
        let permanent: f64 = loads
            .iter()
            .filter(|l| actions[l.action].kind.is_permanent())
            .filter_map(per_length)
            .sum();
        // zăpada: varianta cea mai grea (acțiunile de zăpadă se exclud de obicei între ele)
        let snow_w = (0..actions.len())
            .filter(|&a| actions[a].kind == ActionKind::Snow)
            .map(|a| {
                loads
                    .iter()
                    .filter(|l| l.action == a)
                    .filter_map(per_length)
                    .sum::<f64>()
            })
            .fold(0.0, f64::max);
        let weight = permanent + SNOW_PSI2_SEISMIC * snow_w;
        let c = site.coefficient();
        let q = c * weight;
        let mut project = inp.actions.iter().filter(|a| a.kind == ActionKind::Seismic);
        let mut take = |fallback: &str| {
            let a = project
                .next()
                .cloned()
                .unwrap_or_else(|| Action::new(fallback, ActionKind::Seismic).in_group("seism"));
            actions.push(a);
            actions.len() - 1
        };
        let ap = take("AE+");
        let am = take("AE−");
        for (a, v) in [(ap, q), (am, -q)] {
            loads.push(ElementLoad {
                action: a,
                load: LoadSpec::Line {
                    value: v,
                    direction: LoadDirection::Horizontal,
                },
            });
        }
        seismic = Some(SeismicDetail {
            coefficient: c,
            weight,
            q,
            action_plus: ap,
            action_minus: am,
        });
    }

    // Încărcările pe grindă, grupate pe acțiuni
    let mut per_action: Vec<Vec<BeamLoad>> = vec![Vec::new(); actions.len()];
    // abscisele forțelor concentrate și capetele încărcărilor pe porțiuni
    let total_x: f64 = el.beam.parts().iter().map(|p| in_m(p.projected)).sum();
    let point_xs: Vec<f64> = loads
        .iter()
        .flat_map(|l| match l.load {
            LoadSpec::Point { x, .. } => vec![x],
            LoadSpec::LineRange { x1, x2, .. } => {
                vec![x1.clamp(0.0, total_x), x2.clamp(0.0, total_x)]
            }
            _ => vec![],
        })
        .collect();
    let mut snow = Vec::new();
    for (li, l) in loads.iter().enumerate() {
        let bl = match l.load {
            LoadSpec::Snow { alpha_deg, factor } => {
                let site = inp.snow.ok_or(AnalysisError::MissingSnowSite)?;
                let w = el
                    .tributary_width
                    .ok_or(AnalysisError::MissingTributaryWidth)?;
                let alpha = alpha_deg.unwrap_or(el.beam.slope_deg);
                let mu = mu1(alpha, site.snow_guards) * factor;
                let s = site.roof_load(mu);
                let q = s * in_m(w);
                snow.push(SnowDetail {
                    load: li,
                    auto: li >= auto_snow_from,
                    alpha_deg: alpha,
                    gamma_is: site.importance.gamma_is(),
                    c_e: site.exposure.c_e(),
                    c_t: site.c_t,
                    s_k: site.s_k,
                    mu,
                    s,
                    q,
                });
                BeamLoad::Uniform {
                    q: kn_per_m(q),
                    direction: LoadDirection::GravityProjected,
                }
            }
            LoadSpec::Area { value, direction } => {
                let w = el
                    .tributary_width
                    .ok_or(AnalysisError::MissingTributaryWidth)?;
                BeamLoad::Uniform {
                    q: kn_per_m(value * in_m(w)),
                    direction,
                }
            }
            LoadSpec::Line { value, direction } => BeamLoad::Uniform {
                q: kn_per_m(value),
                direction,
            },
            LoadSpec::LineRange {
                value,
                value_end,
                x1,
                x2,
                direction,
            } => BeamLoad::LinearRange {
                x1: m(x1),
                x2: m(x2),
                q1: kn_per_m(value),
                q2: kn_per_m(value_end.unwrap_or(value)),
                direction,
            },
            LoadSpec::Point {
                value,
                x,
                direction,
            } => BeamLoad::Point {
                p: kn(value),
                x: m(x),
                direction,
            },
        };
        per_action[l.action].push(bl);
    }
    // Aceleași puncte de divizare pentru toate acțiunile (forțe nule la toate abscisele forțelor concentrate)
    for list in per_action.iter_mut() {
        for &x in &point_xs {
            list.push(BeamLoad::Point {
                p: kn(0.0),
                x: m(x),
                direction: LoadDirection::GravityLength,
            });
        }
    }

    Ok(PreparedBeam {
        actions,
        per_action,
        self_weight: sw,
        snow,
        wind,
        seismic,
    })
}

/// A doua parte: calcul static pe acțiuni, combinații CR 0, verificări EC5.
/// Se pot adăuga încărcări în `per_action` între cele două etape (ex. forțe de legătură).
pub fn analyze_prepared(
    el: &BeamElement,
    prep: PreparedBeam,
) -> Result<BeamAnalysis, AnalysisError> {
    let PreparedBeam {
        actions,
        mut per_action,
        self_weight: sw,
        snow,
        wind,
        seismic,
    } = prep;
    // Aceleași puncte de divizare pentru toate acțiunile (și pentru forțele adăugate ulterior)
    let mut xs: Vec<f64> = per_action
        .iter()
        .flatten()
        .filter_map(|l| match *l {
            BeamLoad::Point { x, .. } => Some(x.value),
            _ => None,
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    for list in per_action.iter_mut() {
        let have: Vec<f64> = list
            .iter()
            .filter_map(|l| match *l {
                BeamLoad::Point { x, .. } => Some(x.value),
                _ => None,
            })
            .collect();
        for &x in xs
            .iter()
            .filter(|x| !have.iter().any(|h| (h - **x).abs() < 1e-9))
        {
            list.push(BeamLoad::Point {
                p: kn(0.0),
                x: m(x),
                direction: LoadDirection::GravityLength,
            });
        }
    }

    let panel_model = panel_model_of(el)?;
    let deck_model = deck_model_of(el)?;
    let stiffness = match (&el.panel, &panel_model) {
        (Some(pg), Some(pm)) => crate::panel::equivalent_stiffness(pg, &el.member, pm),
        _ => element_stiffness(el)?,
    };
    let frame = el.beam.to_frame(stiffness)?;
    let parts = el.beam.parts();
    let cos = el.beam.slope_deg.to_radians().cos();
    let support_nodes = el.beam.support_nodes();
    let node_x: Vec<f64> = std::iter::once(0.0)
        .chain(parts.iter().map(|p| in_m(p.x_start + p.projected)))
        .collect();
    let support_x: Vec<f64> = support_nodes.iter().map(|&n| clean(node_x[n])).collect();

    let results: Vec<FrameResult> = per_action
        .iter()
        .map(|loads| {
            el.beam
                .load_case(loads)
                .map_err(AnalysisError::from)
                .and_then(|lc| Ok(solve(&frame, &lc)?))
        })
        .collect::<Result<_, _>>()?;

    let action_reactions: Vec<Vec<SupportReaction>> = results
        .iter()
        .map(|res| {
            (0..support_nodes.len())
                .map(|si| SupportReaction {
                    x: m(support_x[si]),
                    fz: res.reactions[si].fz,
                    fx: res.reactions[si].fx,
                    my: res.reactions[si].my,
                })
                .collect()
        })
        .collect();

    // ---------------- SLU ----------------
    let combos = combinations::uls(&actions);
    let mut out = Vec::with_capacity(combos.len());
    let mut panel_top: Option<crate::wall::WallMemberResult> = None;
    let mut panel_bot: Option<crate::wall::WallMemberResult> = None;
    for c in combos {
        let mut diagrams = Vec::with_capacity(parts.len());
        for part in &parts {
            let st0 = &results[0].members[part.member].stations;
            let pts: Vec<DiagramPoint> = (0..st0.len())
                .map(|k| {
                    let mut n = kn(0.0);
                    let mut v = kn(0.0);
                    let mut mo = wc_common::units::knm(0.0);
                    for (a, f) in c.factors.iter().enumerate() {
                        if *f != 0.0 {
                            let s = &results[a].members[part.member].stations[k];
                            n += s.n * *f;
                            v += s.v * *f;
                            mo += s.m * *f;
                        }
                    }
                    DiagramPoint {
                        x: part.x_start + st0[k].x * cos,
                        n,
                        v,
                        m: mo,
                    }
                })
                .collect();
            diagrams.push(pts);
        }
        let reactions: Vec<SupportReaction> = (0..support_nodes.len())
            .map(|si| {
                let mut r = SupportReaction {
                    x: m(support_x[si]),
                    fz: kn(0.0),
                    fx: kn(0.0),
                    my: wc_common::units::knm(0.0),
                };
                for (a, f) in c.factors.iter().enumerate() {
                    let rr = &results[a].reactions[si];
                    r.fz += rr.fz * *f;
                    r.fx += rr.fx * *f;
                    r.my += rr.my * *f;
                }
                r
            })
            .collect();

        // Verificarea reazemului cu reacțiunea maximă din combinație
        let mut member = el.member.clone();
        if let Some(b) = member.bearing.as_mut() {
            b.force = reactions
                .iter()
                .map(|r| r.fz.abs())
                .fold(kn(0.0), |a, b| if b > a { b } else { a });
        }

        let mut best: Option<(MemberReport, DiagramPoint)> = None;
        let v_max = diagrams
            .iter()
            .flatten()
            .map(|p| in_kn(p.v).abs())
            .fold(0.0, f64::max);
        for pts in &diagrams {
            for pt in pts {
                let rep = if let (Some(pg), Some(pm)) = (&el.panel, &panel_model) {
                    let f = (in_kn(pt.n), in_kn(pt.v), wc_common::units::in_knm(pt.m));
                    let (rt, rb) = crate::panel::check_chords(
                        pg,
                        &el.member,
                        pm,
                        f,
                        c.duration,
                        member.bearing.map(|b| b.force),
                    );
                    let chord_res = |name: &str, r: &MemberReport, f: DesignForces| {
                        crate::wall::WallMemberResult {
                            name: name.into(),
                            description: String::new(),
                            combination: c.name.clone(),
                            x: in_m(pt.x),
                            forces: f,
                            report: r.clone(),
                            max_utilization: r.max_utilization,
                        }
                    };
                    let (ft, fb) = crate::panel::chord_forces(pg, &el.member, pm, f.0, f.1, f.2);
                    for (slot, r, ff, nm) in [
                        (&mut panel_top, &rt, ft, "Talpa de sus"),
                        (&mut panel_bot, &rb, fb, "Talpa de jos"),
                    ] {
                        if slot
                            .as_ref()
                            .is_none_or(|b: &crate::wall::WallMemberResult| {
                                r.max_utilization > b.max_utilization
                            })
                        {
                            *slot = Some(chord_res(nm, r, ff));
                        }
                    }
                    if rt.max_utilization >= rb.max_utilization {
                        rt
                    } else {
                        rb
                    }
                } else {
                    let f = DesignForces {
                        n: pt.n,
                        m_y: pt.m,
                        v_z: pt.v,
                        ..Default::default()
                    };
                    match &deck_model {
                        Some(dm) => crate::floor::deck::deck_member_report(
                            dm, &member, &f, v_max, &c, &actions,
                        ),
                        None => check_member(&member, &f, c.duration),
                    }
                };
                if best
                    .as_ref()
                    .is_none_or(|(b, _)| rep.max_utilization > b.max_utilization)
                {
                    best = Some((rep, *pt));
                }
            }
        }
        let (report, gp) = best.expect("cel puțin o stație");
        out.push(ComboAnalysis {
            combination: c,
            diagrams,
            reactions,
            report,
            governing_x: gp.x,
            governing_n: gp.n,
            governing_m: gp.m,
            governing_v: gp.v,
        });
    }
    let governing = out
        .iter()
        .enumerate()
        .max_by(|a, b| {
            a.1.report
                .max_utilization
                .total_cmp(&b.1.report.max_utilization)
        })
        .map(|(i, _)| i);

    // ---------------- SLS ----------------
    let mut sls = Vec::new();
    for part in &parts {
        let st0 = &results[0].members[part.member].stations;
        let n = st0.len();
        // săgeata relativă (pozitiv în jos) pe fiecare acțiune, în fiecare stație
        let rel = |a: usize, k: usize| -> f64 {
            let s = &results[a].members[part.member].stations;
            let w = in_mm(s[k].w);
            let (w0, w1) = (in_mm(s[0].w), in_mm(s[n - 1].w));
            let base = match part.kind {
                PartKind::Span => {
                    let t = (s[k].x / part.length).value;
                    w0 + (w1 - w0) * t
                }
                PartKind::CantileverLeft => w1,
                PartKind::CantileverRight => w0,
            };
            -(w - base)
        };
        let input = DeflectionInput {
            material: el.member.material,
            service_class: el.member.service_class,
            section: el.member.section,
            scheme: if part.kind == PartKind::Span {
                BeamScheme::SimplySupported
            } else {
                BeamScheme::Cantilever
            },
            span: part.length,
            category: el.sls.category,
            provisional: el.sls.provisional,
            precamber: if part.kind == PartKind::Span {
                el.sls.precamber
            } else {
                mm(0.0)
            },
            inst_limit: None,
        };
        let mut worst: Option<(Vec<CheckResult>, f64, f64)> = None;
        let mut curve = Vec::with_capacity(n);
        for (k, stk) in st0.iter().enumerate() {
            // acțiunile favorabile (săgeată în sus) nu se iau în calcul
            let w_inst: Vec<Length> = (0..actions.len()).map(|a| mm(rel(a, k).max(0.0))).collect();
            let checks = match &deck_model {
                // grinda compusă: săgeata dulapului × EI_dulap/(EI)_ef, fluaj pe materiale
                Some(dm) => {
                    let r0 = dm.deflection_ratio(0.0);
                    let wi: Vec<f64> = w_inst.iter().map(|w| in_mm(*w) * r0).collect();
                    let kdef = wc_materials::coefficients::k_def(
                        el.member.material.kind(),
                        el.member.service_class,
                    );
                    let creep =
                        |i: usize, psi: f64| in_mm(w_inst[i]) * dm.deflection_ratio(psi) - wi[i];
                    wc_ec5::sls::check_deflection_general(&input, &actions, &wi, kdef, &creep)
                }
                None => check_deflection(&input, &actions, &w_inst),
            };
            let util = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
            let x = part.x_start + stk.x * cos;
            let w_fin = checks[1]
                .values
                .iter()
                .find(|v| v.symbol == "w_net,fin")
                .map(|v| v.value)
                .unwrap_or(0.0);
            curve.push(DeflectionPoint {
                x,
                w_fin: mm(w_fin),
            });
            if worst.as_ref().is_none_or(|(_, u, _)| util > *u) {
                worst = Some((checks, util, in_m(x)));
            }
        }
        let (checks, _, gx) = worst.expect("stații");
        sls.push(PartSls {
            part: part.member,
            checks,
            governing_x: m(gx),
            curve,
        });
    }

    let uls_max = out
        .iter()
        .map(|c| c.report.max_utilization)
        .fold(0.0, f64::max);
    let sls_max = sls
        .iter()
        .flat_map(|s| s.checks.iter())
        .map(|c| c.utilization)
        .fold(0.0, f64::max);
    let panel = match (&el.panel, panel_model) {
        (Some(pg), Some(pm)) => {
            let vmax: Vec<(Combination, f64)> = out
                .iter()
                .map(|c| {
                    let v = c
                        .diagrams
                        .iter()
                        .flatten()
                        .map(|p| in_kn(p.v).abs())
                        .fold(0.0, f64::max);
                    (c.combination.clone(), v)
                })
                .collect();
            let (post, joint, screws) = crate::panel::check_posts(pg, &el.member, &pm, &vmax);
            let mut notes = crate::panel::notes(&pm);
            if pm.straw_weight > 0.0 {
                notes.push(format!(
                    "Greutatea paielor ({:.0} kg/m³): {:.3} kN/m, pe acțiunea permanentă.",
                    pg.straw_density, pm.straw_weight
                ));
            }
            let top_chord = panel_top.take().expect("stații");
            let bottom_chord = panel_bot.take().expect("stații");
            let mx = [
                top_chord.max_utilization,
                bottom_chord.max_utilization,
                post.max_utilization,
                joint.as_ref().map_or(0.0, |j| j.report.max_utilization),
                screws.as_ref().map_or(0.0, |j| j.max_utilization),
            ]
            .into_iter()
            .fold(0.0, f64::max);
            Some(PanelResult {
                model: pm,
                top_chord,
                bottom_chord,
                post,
                joint,
                screws,
                notes,
                max_utilization: mx,
            })
        }
        _ => None,
    };
    let max_utilization = uls_max
        .max(sls_max)
        .max(panel.as_ref().map_or(0.0, |p| p.max_utilization));
    Ok(BeamAnalysis {
        panel,
        deck: deck_model,
        parts,
        support_x,
        actions,
        self_weight: sw,
        combos: out,
        governing,
        action_reactions,
        sls,
        snow,
        wind,
        seismic,
        max_utilization,
        ok: max_utilization <= 1.0 + 1e-9,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_common::units::{in_kn, in_knm};
    use wc_common::{LoadDuration, ServiceClass};
    use wc_ec5::Stability;
    use wc_materials::{RectSection, StrengthClass};
    use wc_statics::SupportKind;

    fn element(beam: BeamModel, loads: Vec<ElementLoad>) -> BeamElement {
        BeamElement {
            name: "G1".into(),
            member: MemberDesign {
                material: StrengthClass::C24,
                section: RectSection::mm(100.0, 200.0),
                service_class: ServiceClass::SC1,
                k_sys: 1.0,
                stability: Stability::default(),
                bearing: None,
            },
            beam,
            tributary_width: Some(m(0.9)),
            self_weight: false,
            auto_snow: false,
            auto_wind: None,
            auto_seismic: false,
            loads,
            sls: SlsOptions {
                category: DeflectionCategory::RaftersAndPurlins,
                provisional: false,
                precamber: mm(0.0),
            },
            panel: None,
            deck: None,
        }
    }

    fn line(action: usize, value: f64) -> ElementLoad {
        ElementLoad {
            action,
            load: LoadSpec::Line {
                value,
                direction: LoadDirection::GravityLength,
            },
        }
    }

    #[test]
    fn single_beam_with_osb_deck_works_as_t_section() {
        use wc_connections::fastener::{Fastener, FastenerKind};
        let mk = |deck: Option<crate::floor::deck::DeckComposite>| {
            let mut el = element(BeamModel::simple(m(4.0)), vec![line(0, 0.6), line(1, 1.2)]);
            el.member.section = RectSection::mm(50.0, 200.0);
            el.tributary_width = Some(m(0.6));
            el.sls.category = DeflectionCategory::FloorTimberFinish;
            el.deck = deck;
            analyze_beam(&BeamAnalysisInput {
                element: el,
                actions: vec![
                    Action::new("G", ActionKind::Permanent),
                    Action::new("Q", ActionKind::ImposedResidential),
                ],
                snow: None,
                wind: None,
                seismic: None,
            })
            .unwrap()
        };
        let plain = mk(None);
        assert!(plain.deck.is_none());
        let r = mk(Some(crate::floor::deck::DeckComposite {
            t: 18.0,
            fastener: Fastener::new(FastenerKind::NailRing, 2.8, 60.0, 600.0),
            spacing: 150.0,
            spacing_max: None,
            rows: 1,
            edge: false,
        }));
        let dm = r.deck.as_ref().expect("modelul compus");
        // b_ef = 50 + min(0,15·4000; 25·18; 600 − 50) = 500 mm
        assert!((dm.b_ef - 500.0).abs() < 1e-9);
        assert!(dm.sls_inst.ei_ef > 1.1 * dm.ei_joist);
        // aceleași eforturi, dar verificările secțiunii T (placa, forța pe tijă) intră în raport
        let checks = &r.combos[r.governing.unwrap()].report.checks;
        assert!(checks.iter().any(|c| c.reference.contains("B.10")));
        let w = |a: &BeamAnalysis| {
            a.sls
                .iter()
                .flat_map(|s| s.checks.iter())
                .map(|c| c.utilization)
                .fold(0.0, f64::max)
        };
        assert!(
            w(&r) < w(&plain),
            "săgeata scade cu placa: {} vs {}",
            w(&r),
            w(&plain)
        );
    }

    #[test]
    fn simple_beam_matches_hand_calc() {
        // G = 1 kN/m, S = 2 kN/m, L = 4 m. Combinația 1,35G + 1,5S: q = 4,35, M = 8,7 kNm, V = 8,7 kN
        let inp = BeamAnalysisInput {
            element: element(BeamModel::simple(m(4.0)), vec![line(0, 1.0), line(1, 2.0)]),
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            snow: None,
            wind: None,
            seismic: None,
        };
        let r = analyze_beam(&inp).unwrap();
        let c = r
            .combos
            .iter()
            .find(|c| c.combination.factors == vec![1.35, 1.5])
            .unwrap();
        let mmax = c.diagrams[0]
            .iter()
            .map(|p| in_knm(p.m))
            .fold(f64::MIN, f64::max);
        assert!((mmax - 8.7).abs() < 1e-9);
        assert!((in_kn(c.reactions[0].fz) - 8.7).abs() < 1e-9);
        assert_eq!(c.report.duration, LoadDuration::ShortTerm);
        // Verificarea la încovoiere în stația de la mijloc: σ = 8,7e6/666667 = 13,05; fm,d = 0,9·24/1,3
        let bend = c
            .report
            .checks
            .iter()
            .find(|x| x.reference.contains("6.1.6"))
            .unwrap();
        assert!((bend.utilization - 13.05 / (0.9 * 24.0 / 1.3)).abs() < 1e-6);
        assert!((in_m(c.governing_x) - 2.0).abs() < 1e-9);
        // SLS: w_inst,G = 5·1·4000⁴/(384·11000·I) + forfecare; verificăm doar că există două verificări
        assert_eq!(r.sls[0].checks.len(), 2);
    }

    #[test]
    fn area_load_uses_tributary_width() {
        let inp = BeamAnalysisInput {
            element: element(
                BeamModel::simple(m(4.0)),
                vec![ElementLoad {
                    action: 0,
                    load: LoadSpec::Area {
                        value: 2.0,
                        direction: LoadDirection::GravityLength,
                    },
                }],
            ),
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            snow: None,
            wind: None,
            seismic: None,
        };
        let r = analyze_beam(&inp).unwrap();
        // S nu încarcă elementul, deci rămâne doar 1,35·G
        assert_eq!(r.combos.len(), 1);
        // q = 2·0,9 = 1,8 kN/m; 1,35·1,8·4/2 = 4,86 kN
        let c = &r.combos[0];
        assert!((in_kn(c.reactions[0].fz) - 4.86).abs() < 1e-9);
    }

    #[test]
    fn self_weight_added() {
        let mut e = element(BeamModel::simple(m(4.0)), vec![]);
        e.self_weight = true;
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![],
            snow: None,
            wind: None,
            seismic: None,
        })
        .unwrap();
        // 420 kg/m³ · 9,81 · 0,02 m² = 82,4 N/m
        assert!((wc_common::units::in_kn_per_m(r.self_weight) - 0.082404).abs() < 1e-6);
        assert_eq!(r.actions.len(), 1);
    }

    #[test]
    fn triangular_range_from_json() {
        // triunghi 0 → 3 kN/m pe x ∈ [1, 4] (G), L = 4 m: rezultanta 4,5 kN la x = 3 m
        // → R_A = 4,5·1/4 = 1,125 (caracteristic, din acțiunea G)
        let loads: Vec<ElementLoad> = serde_json::from_str(
            r#"[{"action":0,"load":{"type":"line_range","value":0,"value_end":3,"x1":1,"x2":4,"direction":"gravity_length"}},
                {"action":0,"load":{"type":"line_range","value":0,"x1":0,"x2":1,"direction":"gravity_length"}}]"#,
        )
        .unwrap();
        assert!(matches!(
            loads[1].load,
            LoadSpec::LineRange {
                value_end: None,
                ..
            }
        ));
        let r = analyze_beam(&BeamAnalysisInput {
            element: element(BeamModel::simple(m(4.0)), loads),
            actions: vec![Action::new("G", ActionKind::Permanent)],
            snow: None,
            wind: None,
            seismic: None,
        })
        .unwrap();
        assert!((in_kn(r.action_reactions[0][0].fz) - 1.125).abs() < 1e-9);
        assert!((in_kn(r.action_reactions[0][1].fz) - 3.375).abs() < 1e-9);
    }

    #[test]
    fn point_loads_from_different_actions_superpose() {
        // G: forță de 5 kN la 1 m; S: forță de 3 kN la 3 m; L = 4 m
        let inp = BeamAnalysisInput {
            element: element(
                BeamModel::simple(m(4.0)),
                vec![
                    ElementLoad {
                        action: 0,
                        load: LoadSpec::Point {
                            value: 5.0,
                            x: 1.0,
                            direction: LoadDirection::GravityLength,
                        },
                    },
                    ElementLoad {
                        action: 1,
                        load: LoadSpec::Point {
                            value: 3.0,
                            x: 3.0,
                            direction: LoadDirection::GravityLength,
                        },
                    },
                ],
            ),
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            snow: None,
            wind: None,
            seismic: None,
        };
        let r = analyze_beam(&inp).unwrap();
        let c = r
            .combos
            .iter()
            .find(|c| c.combination.factors == vec![1.0, 1.5])
            .unwrap();
        // R_A = 5·3/4 + 4,5·1/4 = 3,75 + 1,125
        assert!((in_kn(c.reactions[0].fz) - 4.875).abs() < 1e-9);
        // M(1 m) = R_A · 1
        let m1 = c.diagrams[0]
            .iter()
            .filter(|p| (in_m(p.x) - 1.0).abs() < 1e-9)
            .map(|p| in_knm(p.m))
            .next()
            .unwrap();
        assert!((m1 - 4.875).abs() < 1e-9);
    }

    #[test]
    fn continuous_with_cantilever_and_bearing() {
        let mut e = element(
            BeamModel {
                spans: vec![m(3.0), m(3.0)],
                supports: vec![
                    SupportKind::Pinned,
                    SupportKind::Roller,
                    SupportKind::Roller,
                ],
                cantilever_left: None,
                cantilever_right: Some(m(0.8)),
                slope_deg: 0.0,
                hinges: vec![],
            },
            vec![line(0, 1.5), line(1, 2.0)],
        );
        e.member.bearing = Some(wc_ec5::Bearing {
            force: kn(0.0),
            length: mm(100.0),
            extension: mm(30.0),
            k_c90: 1.0,
            notch: None,
        });
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            snow: None,
            wind: None,
            seismic: None,
        })
        .unwrap();
        assert_eq!(r.parts.len(), 3);
        assert_eq!(r.support_x, vec![0.0, 3.0, 6.0]);
        let g = &r.combos[r.governing.unwrap()];
        assert!(g
            .report
            .checks
            .iter()
            .any(|c| c.reference.contains("6.1.5")));
        assert_eq!(r.sls.len(), 3);
    }

    #[test]
    fn snow_from_cr113() {
        // sk = 2 kN/m², clasa III (γIs = 1), expunere normală (Ce = 1), α = 35° → μ1 = 0,8·25/30
        let mut e = element(
            BeamModel::simple(m(4.0)),
            vec![ElementLoad {
                action: 0,
                load: LoadSpec::Snow {
                    alpha_deg: Some(35.0),
                    factor: 1.0,
                },
            }],
        );
        e.sls.category = DeflectionCategory::RaftersAndPurlins;
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![Action::new("S", ActionKind::Snow)],
            wind: None,
            seismic: None,
            snow: Some(SnowSite {
                s_k: 2.0,
                importance: wc_loads::ImportanceClass::III,
                exposure: wc_loads::ExposureCondition::Normal,
                c_t: 1.0,
                snow_guards: false,
            }),
        })
        .unwrap();
        assert_eq!(r.snow.len(), 1);
        let d = &r.snow[0];
        assert!((d.mu - 0.8 * 25.0 / 30.0).abs() < 1e-9);
        // s = 0,6667·2 = 1,3333 kN/m²; q = s·0,9 = 1,2 kN/m (proiecție orizontală)
        assert!((d.q - 1.2).abs() < 1e-9);
        let c = r
            .combos
            .iter()
            .find(|c| c.combination.factors == vec![1.5])
            .unwrap();
        // 1,5·1,2·4/2 = 3,6 kN
        assert!((in_kn(c.reactions[0].fz) - 3.6).abs() < 1e-9);
    }

    #[test]
    fn snow_needs_site() {
        let e = element(
            BeamModel::simple(m(4.0)),
            vec![ElementLoad {
                action: 0,
                load: LoadSpec::Snow {
                    alpha_deg: None,
                    factor: 1.0,
                },
            }],
        );
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![Action::new("S", ActionKind::Snow)],
            snow: None,
            wind: None,
            seismic: None,
        });
        assert!(matches!(r, Err(AnalysisError::MissingSnowSite)));
    }

    fn site() -> SnowSite {
        SnowSite {
            s_k: 2.0,
            importance: wc_loads::ImportanceClass::III,
            exposure: wc_loads::ExposureCondition::Normal,
            c_t: 1.0,
            snow_guards: false,
        }
    }

    #[test]
    fn auto_snow_from_project() {
        // Zăpada din proiect, α = panta de 35°, acțiunea S din proiect (nefolosită manual)
        let mut b = BeamModel::simple(m(4.0));
        b.slope_deg = 35.0;
        let mut e = element(b, vec![line(0, 1.0)]);
        e.auto_snow = true;
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            snow: Some(site()),
            wind: None,
            seismic: None,
        })
        .unwrap();
        assert_eq!(r.actions.len(), 2);
        assert_eq!(r.actions[1].name, "S");
        assert_eq!(r.snow.len(), 1);
        assert!(r.snow[0].auto);
        assert!((r.snow[0].q - 1.2).abs() < 1e-9);
    }

    #[test]
    fn manual_snow_replaces_auto() {
        let mut e = element(
            BeamModel::simple(m(4.0)),
            vec![ElementLoad {
                action: 0,
                load: LoadSpec::Snow {
                    alpha_deg: Some(0.0),
                    factor: 0.5,
                },
            }],
        );
        e.auto_snow = true;
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![Action::new("S", ActionKind::Snow)],
            snow: Some(site()),
            wind: None,
            seismic: None,
        })
        .unwrap();
        assert_eq!(r.snow.len(), 1);
        assert!(!r.snow[0].auto);
        assert!((r.snow[0].mu - 0.4).abs() < 1e-9);
    }

    #[test]
    fn auto_wind_from_project() {
        use wc_loads::{ImportanceClass, TerrainCategory};
        // Căprior 35°, deschidere 4 m (pe proiecție), interax 0,9 m, zona H, două pante
        let mut b = BeamModel::simple(m(4.0));
        b.slope_deg = 35.0;
        let mut e = element(b, vec![line(0, 1.0)]);
        e.auto_wind = Some(ElementWind {
            roof: WindRoof::Duopitch,
            zone: RoofZone::H,
            area: None,
        });
        let site = WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 8.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: None,
        };
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![Action::new("G", ActionKind::Permanent)],
            snow: None,
            wind: Some(site),
            seismic: None,
        })
        .unwrap();
        let w = r.wind.unwrap();
        // aria = 4/cos35° · 0,9 = 4,39 m² (între cpe,1 și cpe,10; la zona H la 30°/45° sunt egale)
        assert!((w.area - 4.0 / 35f64.to_radians().cos() * 0.9).abs() < 1e-9);
        let qp = site.profile().qp;
        let cpe_pos = 0.4 + 0.2 * 5.0 / 15.0;
        assert!((w.q_pressure - qp * (cpe_pos + 0.3) * 0.9).abs() < 1e-9);
        assert!(w.q_suction < 0.0);
        assert_eq!(r.actions[w.action_pressure].name, "W+");
        assert_eq!(r.actions[w.action_suction].name, "W−");
        // W+ și W− sunt în același grup exclusiv: nicio combinație nu le are pe amândouă
        assert!(r.combos.iter().all(|c| {
            c.combination.factors[w.action_pressure] == 0.0
                || c.combination.factors[w.action_suction] == 0.0
        }));
    }

    #[test]
    fn wind_needs_site() {
        let mut e = element(BeamModel::simple(m(4.0)), vec![]);
        e.auto_wind = Some(ElementWind {
            roof: WindRoof::Duopitch,
            zone: RoofZone::H,
            area: None,
        });
        let r = analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![],
            snow: None,
            wind: None,
            seismic: None,
        });
        assert!(matches!(r, Err(AnalysisError::MissingWindSite)));
    }
}
