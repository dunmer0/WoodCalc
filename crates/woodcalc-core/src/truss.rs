//! Ferme de lemn: ferme de acoperiș și grinzi cu zăbrele cu tălpi paralele.
//!
//! Flux de calcul:
//! 1. geometria din `wc-truss` (noduri, bare, roluri);
//! 2. încărcările pe tălpi se pregătesc exact ca la căpriori / grinzi (`prepare_beam`): învelitoare,
//!    zăpadă CR 1-1-3 (cazurile (i) și (ii) pe cele două ape), vânt CR 1-1-4 pe zone și fâșii,
//!    încărcări ale utilizatorului; plus greutatea proprie a tuturor barelor;
//! 3. modelul static: bare 2D cu tălpi continue în noduri (sau toate nodurile articulate),
//!    zăbrele articulate la capete, reazem fix la stânga și simplu la dreapta;
//! 4. pe fiecare acțiune: calcul static; apoi combinațiile SLU CR 0 și verificările EC5 în
//!    fiecare stație a fiecărei bare (întindere / compresiune cu încovoiere, flambaj, deversare,
//!    forfecare); SLS: săgeata tălpii inferioare (fără lunecarea în îmbinări, vezi etapa 5).

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action, ActionKind, Combination};
use wc_common::units::{in_kn, in_knm, in_m, in_mm, kn, m, mm};
use wc_common::CheckResult;
use wc_ec5::sls::{check_deflection_with_slip, BeamScheme, DeflectionCategory, DeflectionInput};
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport, Stability};
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::SnowSite;
use wc_loads::wind::{duopitch_wind_90, roof_wind, RoofWind, RoofZone, WindRoof, WindSite};
use wc_statics::{
    solve, BeamModel, Frame, FrameResult, LoadCase, LoadDirection, Member, MemberLoad, Node,
    Support, SupportKind,
};
use wc_truss::{layout, Role, SupportType, TrussLayout, TrussType};

/// Doar geometria fermei (noduri + bare), fără calcul: pentru desenul 3D al clădirii.
pub fn truss_layout(t: &TrussType) -> Result<TrussLayout, String> {
    layout(t).map_err(|e| e.to_string())
}

use crate::beam_analysis::{
    prepare_beam, self_weight_of, AnalysisError, BeamAnalysisInput, BeamElement, ElementLoad,
    LoadSpec, SlsOptions, SnowDetail,
};
use crate::joints::{envelope_cases, size_truss_group, TrussJoints, TrussNodeGroup};
use crate::roof::pair::mirror_load;
use crate::roof::{EaveWind, RafterWindCase, RoofError};
use wc_connections::JointCase;

fn truss_sls() -> DeflectionCategory {
    DeflectionCategory::TrussOtherJoints
}

/// Secțiunile barelor, pe roluri.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussMembers {
    pub top_chord: MemberDesign,
    pub bottom_chord: MemberDesign,
    pub diagonal: MemberDesign,
    pub vertical: MemberDesign,
    /// Clește / grindă de tavan (ferma de mansardă)
    #[serde(default = "crate::roof::default_collar")]
    pub collar: MemberDesign,
}

impl TrussMembers {
    pub fn of(&self, r: Role) -> &MemberDesign {
        match r {
            Role::TopChord => &self.top_chord,
            Role::BottomChord => &self.bottom_chord,
            Role::Diagonal => &self.diagonal,
            Role::Vertical => &self.vertical,
            Role::Collar => &self.collar,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussInput {
    pub name: String,
    pub truss: TrussType,
    pub members: TrussMembers,
    /// Distanța dintre ferme [m] (lățimea aferentă)
    pub spacing: f64,
    /// Învelitoare, astereală / șipci, pe suprafața acoperișului [kN/m²] (permanentă)
    #[serde(default)]
    pub roof_dead_load: f64,
    /// Tavan, termoizolație atârnate de talpa inferioară [kN/m²] (permanentă)
    #[serde(default)]
    pub ceiling_dead_load: f64,
    /// Încărcări suplimentare pe talpa superioară; abscisele pe orizontală, de la capătul
    /// streașinii (la fermele de acoperiș se pun pe ambele ape)
    #[serde(default)]
    pub top_loads: Vec<ElementLoad>,
    /// Încărcări suplimentare pe talpa inferioară; abscisele de la reazemul din stânga
    #[serde(default)]
    pub bottom_loads: Vec<ElementLoad>,
    /// Zăpada din datele proiectului (la fermele de acoperiș: cazurile (i) și (ii))
    #[serde(default = "wc_common::defaults::yes")]
    pub auto_snow: bool,
    /// Vântul din datele proiectului, pe toate zonele (doar fermele de acoperiș)
    #[serde(default = "wc_common::defaults::yes")]
    pub auto_wind: bool,
    /// Tălpi continue în noduri; altfel toate nodurile sunt articulate
    #[serde(default = "wc_common::defaults::yes")]
    pub continuous_chords: bool,
    /// Distanța dintre legăturile laterale ale tălpii superioare (pane, șipci cu contravântuiri)
    /// [m]; implicit lungimea barei
    #[serde(default)]
    pub top_lateral: Option<f64>,
    /// Distanța dintre legăturile laterale ale tălpii inferioare [m]; implicit lungimea barei
    #[serde(default)]
    pub bottom_lateral: Option<f64>,
    #[serde(default = "truss_sls")]
    pub sls_category: DeflectionCategory,
    pub actions: Vec<Action>,
    #[serde(default)]
    pub snow: Option<SnowSite>,
    #[serde(default)]
    pub wind: Option<WindSite>,
    /// Acțiunea seismică simplificată (P100-1): forța orizontală c·(G + 0,4·S) pe căpriori / bare
    #[serde(default)]
    pub seismic: Option<SeismicSite>,
    /// Nodurile (plăci și tije) și lunecarea lor în săgeată
    #[serde(default)]
    pub joints: TrussJoints,
}

/// Rezultatul unei bare (înfășurătoarea combinațiilor SLU).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussBarResult {
    pub name: String,
    pub role: Role,
    /// Lungimea barei [m]
    pub length: f64,
    /// Lungimile de flambaj / deversare folosite
    pub stability: Stability,
    /// Efortul axial de calcul maxim (întindere) și minim (compresiune) din combinațiile SLU [kN]
    pub n_max: f64,
    pub n_min: f64,
    /// Momentul încovoietor maxim în valoare absolută [kNm]
    pub m_max: f64,
    /// Combinația determinantă (index în `combos`)
    pub combo: usize,
    /// Stația determinantă: distanța de la nodul i [m] și eforturile acolo [kN, kNm]
    pub x: f64,
    pub n: f64,
    pub m: f64,
    pub v: f64,
    pub report: MemberReport,
    pub max_utilization: f64,
    /// Efortul axial la mijlocul barei, pe acțiuni [kN] (pentru îmbinări)
    pub n_per_action: Vec<f64>,
}

/// Eforturile unei bare într-o combinație (pentru desen).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarForces {
    /// Efortul axial la mijlocul barei [kN], pozitiv = întindere
    pub n: f64,
    /// Momentul în stații: [poziția relativă 0…1 de la nodul i, M kNm]
    pub m: Vec<[f64; 2]>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussCombo {
    pub combination: Combination,
    pub bars: Vec<BarForces>,
    /// Reacțiunile [fx, fz] [kN] pe fiecare reazem, de la stânga la dreapta (fz pozitiv în sus)
    pub reactions: Vec<[f64; 2]>,
    pub max_utilization: f64,
}

/// Reacțiunile de calcul extreme pe un reazem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SupportSummary {
    /// Apăsarea maximă [kN] și combinația
    pub down: f64,
    pub down_combo: String,
    /// Reacțiunea minimă [kN]; negativă = ridicare (ancorare necesară)
    pub up: f64,
    pub up_combo: String,
    /// Forța orizontală maximă în valoare absolută [kN]
    pub horizontal: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussSls {
    pub checks: Vec<CheckResult>,
    /// Abscisa săgeții maxime [m]
    pub x: f64,
    /// Săgeata finală netă în stațiile tălpii inferioare: [x m, w mm]
    pub curve: Vec<[f64; 2]>,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrussAnalysis {
    pub layout: TrussLayout,
    pub actions: Vec<Action>,
    pub bars: Vec<TrussBarResult>,
    pub combos: Vec<TrussCombo>,
    pub governing: Option<usize>,
    pub sls: TrussSls,
    /// Reacțiunile extreme pe fiecare reazem (ordinea din `layout.supports`)
    pub supports: Vec<SupportSummary>,
    /// Reacțiunile pe acțiuni: reazem × [fx, fz] [kN]
    pub action_reactions: Vec<Vec<[f64; 2]>>,
    pub snow: Vec<SnowDetail>,
    /// Forța seismică pe prima bară a tălpii superioare (pentru afișare)
    #[serde(default)]
    pub seismic: Option<crate::beam_analysis::SeismicDetail>,
    pub wind_cases: Vec<RafterWindCase>,
    /// Greutatea proprie a fermei [kN]
    pub self_weight: f64,
    /// Grupurile de tije din noduri (gol dacă îmbinările nu se calculează)
    #[serde(default)]
    pub joints: Vec<TrussNodeGroup>,
    pub max_utilization: f64,
    pub ok: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum TrussAnalysisError {
    Geometry(String),
    Analysis(AnalysisError),
}

impl std::fmt::Display for TrussAnalysisError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrussAnalysisError::Geometry(s) => write!(f, "{s}"),
            TrussAnalysisError::Analysis(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for TrussAnalysisError {}

impl From<AnalysisError> for TrussAnalysisError {
    fn from(e: AnalysisError) -> Self {
        TrussAnalysisError::Analysis(e)
    }
}

impl From<RoofError> for TrussAnalysisError {
    fn from(e: RoofError) -> Self {
        match e {
            RoofError::Geometry(s) => TrussAnalysisError::Geometry(s),
            RoofError::Analysis(a) => TrussAnalysisError::Analysis(a),
        }
    }
}

impl From<wc_statics::StaticsError> for TrussAnalysisError {
    fn from(e: wc_statics::StaticsError) -> Self {
        TrussAnalysisError::Analysis(e.into())
    }
}

impl From<wc_statics::BeamError> for TrussAnalysisError {
    fn from(e: wc_statics::BeamError) -> Self {
        TrussAnalysisError::Analysis(e.into())
    }
}

/// Prinderile la capetele barelor: [i, j], `true` = articulat.
///
/// Zăbrelele sunt articulate. O bară de talpă (sau clește) e prinsă rigid într-un nod dacă acolo
/// continuă în linie dreaptă (sub ~5°) o bară din aceeași talpă: tălpile trec continuu peste
/// noduri, iar la reazemul fermei de acoperiș și la coamă rezultă articulații. Fără tălpi
/// continue, rămân rigide doar tălpile care susțin o consolă (streașina). Alegerea utilizatorului
/// are prioritate.
pub fn end_hinges(t: &TrussLayout, continuous: bool) -> Vec<[bool; 2]> {
    let dir = |b: usize, from: usize| {
        let bar = &t.bars[b];
        let other = if bar.i == from { bar.j } else { bar.i };
        let (a, c) = (t.nodes[from], t.nodes[other]);
        let l = ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt();
        [(c[0] - a[0]) / l, (c[1] - a[1]) / l]
    };
    let degree = |n: usize| t.bars.iter().filter(|b| b.i == n || b.j == n).count();
    let far = |b: usize, n: usize| {
        if t.bars[b].i == n {
            t.bars[b].j
        } else {
            t.bars[b].i
        }
    };
    let chord = |r: Role| matches!(r, Role::TopChord | Role::BottomChord | Role::Collar);
    t.bars
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let auto = |node: usize| -> bool {
                if !chord(b.role) {
                    return true;
                }
                let d = dir(bi, node);
                let partner = t.bars.iter().enumerate().find(|(oi, o)| {
                    *oi != bi && o.role == b.role && (o.i == node || o.j == node) && {
                        let e = dir(*oi, node);
                        d[0] * e[0] + d[1] * e[1] < -0.996
                    }
                });
                match partner {
                    None => true,
                    Some(_) if continuous => false,
                    // noduri articulate: rămâne continuă doar talpa care ține o consolă
                    Some((oi, _)) => !(degree(far(bi, node)) == 1 || degree(far(oi, node)) == 1),
                }
            };
            [
                b.hinge_i.unwrap_or_else(|| auto(b.i)),
                b.hinge_j.unwrap_or_else(|| auto(b.j)),
            ]
        })
        .collect()
}

/// Modelul static al fermei.
fn truss_frame(t: &TrussLayout, members: &TrussMembers, continuous: bool) -> Frame {
    let nodes = t
        .nodes
        .iter()
        .map(|p| Node::new(m(p[0]), m(p[1])))
        .collect();
    let hinges = end_hinges(t, continuous);
    let out: Vec<Member> = t
        .bars
        .iter()
        .zip(&hinges)
        .map(|(b, h)| {
            let d = members.of(b.role);
            let p = d.material.props();
            Member {
                i: b.i,
                j: b.j,
                e: p.e0_mean,
                g: p.g_mean,
                area: d.section.area(),
                inertia: d.section.i_y(),
                shear_factor: 5.0 / 6.0,
                hinge_i: h[0],
                hinge_j: h[1],
                hinges: vec![],
            }
        })
        .collect();
    Frame {
        nodes,
        members: out,
        supports: t
            .supports
            .iter()
            .map(|s| match s.kind {
                SupportType::Pinned => Support::pinned(s.node),
                SupportType::Roller => Support::roller(s.node),
            })
            .collect(),
        segments: 6,
    }
}

fn find_or_add(actions: &mut Vec<Action>, kind: ActionKind, name: &str) -> usize {
    match actions.iter().position(|a| a.kind == kind) {
        Some(i) => i,
        None => {
            actions.push(Action::new(name, kind));
            actions.len() - 1
        }
    }
}

fn is_nonzero(l: &MemberLoad) -> bool {
    match *l {
        MemberLoad::Distributed { q_start, q_end, .. } => {
            q_start.value != 0.0 || q_end.value != 0.0
        }
        MemberLoad::Point { force, .. } => force.value != 0.0,
    }
}

/// Abscisele capetelor barei (x_i, x_j).
fn bar_x(t: &TrussLayout, b: usize) -> (f64, f64) {
    (t.nodes[t.bars[b].i][0], t.nodes[t.bars[b].j][0])
}

/// O încărcare dată pe talpă (x de la reazemul din stânga) transformată pe bară
/// (x pe orizontală de la nodul i al barei). `None` dacă nu cade pe bară.
fn on_bar(l: &ElementLoad, (xi, xj): (f64, f64), x_ref: f64) -> Option<ElementLoad> {
    let (lo, hi) = (xi.min(xj), xi.max(xj));
    let local = |x: f64| (x - xi).abs();
    let load = match l.load {
        LoadSpec::LineRange {
            value,
            value_end,
            x1,
            x2,
            direction,
        } => {
            let (g1, g2) = (x_ref + x1, x_ref + x2);
            let v2 = value_end.unwrap_or(value);
            let q = |x: f64| {
                if (g2 - g1).abs() < 1e-12 {
                    value
                } else {
                    value + (v2 - value) * (x - g1) / (g2 - g1)
                }
            };
            let (a, b) = (g1.min(g2).max(lo), g1.max(g2).min(hi));
            if b - a < 1e-9 {
                return None;
            }
            LoadSpec::LineRange {
                value: q(a),
                value_end: Some(q(b)),
                x1: local(a),
                x2: local(b),
                direction,
            }
        }
        LoadSpec::Point {
            value,
            x,
            direction,
        } => {
            let g = x_ref + x;
            if g < lo - 1e-9 || g > hi + 1e-9 {
                return None;
            }
            LoadSpec::Point {
                value,
                x: local(g),
                direction,
            }
        }
        other => other,
    };
    Some(ElementLoad {
        action: l.action,
        load,
    })
}

/// Pune încărcările date pe o talpă pe barele ei (o forță concentrată doar pe prima bară).
fn distribute(
    loads: &[ElementLoad],
    t: &TrussLayout,
    bars: &[usize],
    x_ref: f64,
    per_bar: &mut [Vec<ElementLoad>],
) {
    for l in loads {
        for &b in bars {
            if let Some(x) = on_bar(l, bar_x(t, b), x_ref) {
                per_bar[b].push(x);
                if matches!(l.load, LoadSpec::Point { .. }) {
                    break;
                }
            }
        }
    }
}

/// Vântul pe un acoperiș în două ape, pe barele tălpii superioare: aceleași ipoteze ca la perechea
/// de căpriori (vântul din stânga, θ = 0° și 90°, zonele pe fâșii de la streașină / coamă),
/// cu panta fiecărei bare. Acțiunile de vânt din proiect se refolosesc (redenumite).
fn truss_wind(
    site: Option<WindSite>,
    w: f64,
    t: &TrussLayout,
    top: &[(usize, bool)],
    actions: &mut Vec<Action>,
    per_bar: &mut [Vec<ElementLoad>],
) -> Result<Vec<RafterWindCase>, TrussAnalysisError> {
    use RoofZone::*;
    let site = site.ok_or(AnalysisError::MissingWindSite)?;
    let xs: Vec<f64> = top
        .iter()
        .flat_map(|&(b, _)| [bar_x(t, b).0, bar_x(t, b).1])
        .collect();
    let x_min = xs.iter().copied().fold(f64::MAX, f64::min);
    let x_max = xs.iter().copied().fold(f64::MIN, f64::max);
    let ridge = ridge_x(t);
    let side_len = [ridge - x_min, x_max - ridge];
    let area = |left: bool| {
        top.iter()
            .filter(|x| x.1 == left)
            .map(|x| t.bar_length(x.0))
            .sum::<f64>()
            * w
    };
    let areas = [area(true), area(false)];
    type Z = Vec<(RoofZone, f64, f64)>;
    let e = site.e_lengths();
    let zones = |l: f64, lee: bool| -> Vec<(String, String, u16, Z)> {
        // (cod, descriere, θ, zonele pe apa respectivă, în distanța de la streașină)
        match e {
            Some((e0, e90)) => {
                let s0 = (e0 / 10.0).min(l);
                let f90 = (e90 / 4.0).min(l);
                let lee_z: Z = vec![(I, 0.0, l - s0), (J, l - s0, l)];
                vec![
                    ("0°/F".into(), "θ = 0°, lângă fronton: stânga F + H, dreapta I + J".into(), 0, if lee { lee_z.clone() } else { vec![(F, 0.0, s0), (H, s0, l)] }),
                    ("0°/G".into(), "θ = 0°, curent: stânga G + H, dreapta I + J".into(), 0, if lee { lee_z } else { vec![(G, 0.0, s0), (H, s0, l)] }),
                    ("90°/FG".into(), "θ = 90°, lângă fronton: F + G pe ambele ape".into(), 90, vec![(F, 0.0, f90), (G, f90, l)]),
                    ("90°/H".into(), "θ = 90°, între e/10 și e/2: H pe ambele ape".into(), 90, vec![(H, 0.0, l)]),
                    ("90°/I".into(), "θ = 90°, mai departe de e/2: I pe ambele ape".into(), 90, vec![(I, 0.0, l)]),
                ]
            }
            None => [F, G, H]
                .into_iter()
                .map(|z| {
                    (
                        format!("{z:?}"),
                        format!("θ = 0°, stânga {z:?}, dreapta J, pe toată apa (fără dimensiunile clădirii)"),
                        0,
                        vec![(if lee { J } else { z }, 0.0, l)],
                    )
                })
                .collect(),
        }
    };
    let left_cases = zones(side_len[0], false);
    let right_cases = zones(side_len[1], true);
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
    let (cpi_p, cpi_s) = site.cpi();
    // pe fiecare bară și zonă: (bară, x1, x2 pe bară, presiunea pe zonă)
    type Piece = (usize, f64, f64, RoofWind);
    let pieces = |theta: u16, left: bool, z: &Z| -> Result<Vec<Piece>, TrussAnalysisError> {
        let mut out = Vec::new();
        for &(b, _) in top.iter().filter(|x| x.1 == left) {
            let (xi, xj) = bar_x(t, b);
            let alpha = t.bar_slope_deg(b);
            for &(zone, d1, d2) in z {
                // distanța de la streașină → x global
                let (g1, g2) = if left {
                    (x_min + d1, x_min + d2)
                } else {
                    (x_max - d2, x_max - d1)
                };
                let (a, c) = (g1.max(xi.min(xj)), g2.min(xi.max(xj)));
                if c - a < 1e-9 {
                    continue;
                }
                let area = areas[usize::from(!left)];
                let rw = if theta == 90 {
                    duopitch_wind_90(&site, zone, alpha, area)
                } else {
                    roof_wind(&site, WindRoof::Duopitch, zone, alpha, area)
                }
                .map_err(AnalysisError::Wind)?;
                out.push((b, (a - xi).abs(), (c - xi).abs(), rw));
            }
        }
        Ok(out)
    };
    let push = |per_bar: &mut [Vec<ElementLoad>], a: usize, p: &Piece, q: f64| {
        if q != 0.0 {
            per_bar[p.0].push(ElementLoad {
                action: a,
                load: LoadSpec::LineRange {
                    value: q,
                    value_end: None,
                    x1: p.1,
                    x2: p.2,
                    direction: LoadDirection::Perpendicular,
                },
            });
        }
    };
    // streașina: de la capătul tălpii până la reazemul de lângă el
    let sup = || t.supports.iter().map(|s| t.nodes[s.node][0]);
    let over = [
        sup().fold(f64::MAX, f64::min) - x_min,
        x_max - sup().fold(f64::MIN, f64::max),
    ];
    let push_eave =
        |per_bar: &mut [Vec<ElementLoad>], a: usize, e: &EaveWind, left: bool, q: f64| {
            if q == 0.0 {
                return;
            }
            let (g1, g2) = if left {
                (x_min, x_min + e.width)
            } else {
                (x_max - e.width, x_max)
            };
            for &(b, _) in top.iter().filter(|x| x.1 == left) {
                let (xi, xj) = bar_x(t, b);
                let (p, c) = (g1.max(xi.min(xj)), g2.min(xi.max(xj)));
                if c - p > 1e-9 {
                    per_bar[b].push(ElementLoad {
                        action: a,
                        load: LoadSpec::LineRange {
                            value: q,
                            value_end: None,
                            x1: (p - xi).abs().min((c - xi).abs()),
                            x2: (p - xi).abs().max((c - xi).abs()),
                            direction: LoadDirection::Perpendicular,
                        },
                    });
                }
            }
        };
    let mut out = Vec::new();
    for ((code, label, theta, zl), (_, _, _, zr)) in left_cases.into_iter().zip(right_cases) {
        let pl = pieces(theta, true, &zl)?;
        let pr = pieces(theta, false, &zr)?;
        let all = || pl.iter().chain(&pr);
        let qp = |r: &RoofWind| if theta == 90 { 0.0 } else { r.w_pressure * w };
        let qs = |r: &RoofWind| r.w_suction * w;
        let under = |z: &Z, k: usize| {
            z.first()
                .and_then(|z| EaveWind::new(&site, theta, z.0, areas[k], over[k], w))
        };
        let (el, er) = (under(&zl, 0), under(&zr, 1));
        let push_eaves =
            |per_bar: &mut [Vec<ElementLoad>], a: usize, q: &dyn Fn(&EaveWind) -> f64| {
                for (e, left) in [(&el, true), (&er, false)] {
                    if let Some(e) = e {
                        push_eave(per_bar, a, e, left, q(e));
                    }
                }
            };
        let mut ap = None;
        if all().any(|p| qp(&p.3) != 0.0) {
            let a = take(format!("W+ {code}"), actions);
            all().for_each(|p| push(per_bar, a, p, qp(&p.3)));
            push_eaves(per_bar, a, &|e| e.q_pressure);
            ap = Some(a);
        }
        let mut asu = None;
        if all().any(|p| qs(&p.3) != 0.0) || el.iter().chain(&er).any(|e| e.q_suction != 0.0) {
            let a = take(format!("W− {code}"), actions);
            all().for_each(|p| push(per_bar, a, p, qs(&p.3)));
            push_eaves(per_bar, a, &|e| e.q_suction);
            asu = Some(a);
        }
        let mut mixed = Vec::new();
        if theta == 0 {
            let mut cpis = vec![cpi_p, cpi_s];
            cpis.dedup();
            for cpi in cpis {
                let a = take(format!("W± {code} (cpi {cpi:+.1})"), actions);
                for p in &pl {
                    let r = &p.3;
                    push(
                        per_bar,
                        a,
                        p,
                        r.gamma_iw * r.profile.qp * (r.cpe.cpe_pos - cpi) * w,
                    );
                }
                for p in &pr {
                    let r = &p.3;
                    push(
                        per_bar,
                        a,
                        p,
                        r.gamma_iw * r.profile.qp * (r.cpe.cpe_neg - cpi) * w,
                    );
                }
                push_eaves(per_bar, a, &|e| e.q(&site, cpi, w));
                mixed.push(a);
            }
        }
        out.push(RafterWindCase {
            code,
            label,
            theta,
            strips: vec![],
            action_pressure: ap,
            action_suction: asu,
            strips_right: vec![],
            actions_mixed: mixed,
            eave: el,
            eave_right: er,
        });
    }
    Ok(out)
}

/// Abscisa coamei: cel mai înalt nod al tălpii superioare.
fn ridge_x(t: &TrussLayout) -> f64 {
    t.bars
        .iter()
        .filter(|b| b.role == Role::TopChord)
        .flat_map(|b| [b.i, b.j])
        .max_by(|&p, &q| t.nodes[p][1].total_cmp(&t.nodes[q][1]))
        .map(|n| t.nodes[n][0])
        .unwrap_or_else(|| {
            let xs = t.supports.iter().map(|s| t.nodes[s.node][0]);
            (xs.clone().fold(f64::MAX, f64::min) + xs.fold(f64::MIN, f64::max)) / 2.0
        })
}

pub fn analyze_truss(inp: &TrussInput) -> Result<TrussAnalysis, TrussAnalysisError> {
    let t = layout(&inp.truss).map_err(|e| TrussAnalysisError::Geometry(e.to_string()))?;
    if inp.spacing.is_nan() || inp.spacing <= 0.0 {
        return Err(TrussAnalysisError::Geometry(
            "Distanța dintre ferme trebuie să fie pozitivă".into(),
        ));
    }
    let roof = t.is_roof();
    let nb = t.bars.len();
    let x_ref = t.nodes[t.supports[0].node][0];
    let ridge = ridge_x(&t);
    let has_span = |b: &usize| (bar_x(&t, *b).1 - bar_x(&t, *b).0).abs() > 1e-6;
    let of_role = |r: Role| -> Vec<usize> {
        (0..nb)
            .filter(|&b| t.bars[b].role == r)
            .filter(has_span)
            .collect()
    };
    let top = of_role(Role::TopChord);
    let bottom: Vec<usize> = t.bottom.iter().copied().filter(has_span).collect();
    let collar = of_role(Role::Collar);
    // (bara, pe apa din stânga)
    let top_sides: Vec<(usize, bool)> = top
        .iter()
        .map(|&b| {
            let (a, c) = bar_x(&t, b);
            (b, (a + c) / 2.0 < ridge)
        })
        .collect();

    // ---------------- acțiunile și încărcările pe bare ----------------
    let mut actions = inp.actions.clone();
    let g_idx = find_or_add(&mut actions, ActionKind::Permanent, "G");
    for (i, l) in inp.top_loads.iter().chain(&inp.bottom_loads).enumerate() {
        if l.action >= actions.len() {
            return Err(AnalysisError::BadAction { load: i }.into());
        }
    }
    let mut per_bar: Vec<Vec<ElementLoad>> = vec![Vec::new(); nb];
    let area = |value: f64| ElementLoad {
        action: g_idx,
        load: LoadSpec::Area {
            value,
            direction: LoadDirection::GravityLength,
        },
    };
    if inp.roof_dead_load != 0.0 {
        for &b in &top {
            per_bar[b].push(area(inp.roof_dead_load));
        }
    }
    // tavanul: pe clește (mansardă) sau pe talpa inferioară
    if inp.ceiling_dead_load != 0.0 {
        for &b in if collar.is_empty() { &bottom } else { &collar } {
            per_bar[b].push(area(inp.ceiling_dead_load));
        }
    }
    distribute(&inp.top_loads, &t, &top, x_ref, &mut per_bar);
    distribute(&inp.bottom_loads, &t, &bottom, x_ref, &mut per_bar);
    let manual_snow = inp
        .top_loads
        .iter()
        .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
    let manual_wind = inp
        .top_loads
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Wind);
    let mut wind_cases = Vec::new();
    if roof && inp.auto_wind && !manual_wind {
        wind_cases = truss_wind(
            inp.wind,
            inp.spacing,
            &t,
            &top_sides,
            &mut actions,
            &mut per_bar,
        )?;
    }
    if inp.auto_snow && !manual_snow {
        // (i) μ1 pe toată talpa; la acoperișul în pantă și (ii): 0,5·μ1 pe apa din stânga
        let si = find_or_add(&mut actions, ActionKind::Snow, "S");
        let sii = roof.then(|| {
            let group = actions[si]
                .exclusive_group
                .clone()
                .unwrap_or_else(|| "zăpadă".into());
            actions[si].exclusive_group = Some(group);
            let s2 = actions[si].clone();
            actions.push(Action {
                name: format!("{} (ii)", s2.name),
                ..s2
            });
            actions.len() - 1
        });
        for &(b, left) in &top_sides {
            let snow = |action, factor| ElementLoad {
                action,
                load: LoadSpec::Snow {
                    alpha_deg: Some(t.bar_slope_deg(b)),
                    factor,
                },
            };
            per_bar[b].push(snow(si, 1.0));
            if let Some(sii) = sii {
                per_bar[b].push(snow(sii, if left { 0.5 } else { 1.0 }));
            }
        }
    }
    // zăpada manuală fără unghi: panta barei
    for (b, list) in per_bar.iter_mut().enumerate() {
        for l in list.iter_mut() {
            if let LoadSpec::Snow {
                alpha_deg: ref mut a @ None,
                ..
            } = l.load
            {
                *a = Some(t.bar_slope_deg(b));
            }
        }
    }

    // seismul: două acțiuni AE+ / AE− în lista fermei (barele le preiau prin nume)
    if inp.seismic.is_some() {
        for name in ["AE+", "AE−"] {
            if actions
                .iter()
                .filter(|a| a.kind == ActionKind::Seismic)
                .count()
                < 2
            {
                actions.push(Action::new(name, ActionKind::Seismic).in_group("seism"));
            }
        }
    }

    // fiecare bară încărcată: grindă pe două reazeme, orientată spre +x (oglindită dacă bara
    // e desenată de la dreapta la stânga), apoi încărcările pe bara din fermă
    let n_act = actions.len();
    let mut lcs: Vec<LoadCase> = vec![LoadCase::default(); n_act];
    let mut snow = Vec::new();
    let mut seismic = None;
    for (b, loads) in per_bar.into_iter().enumerate() {
        if loads.is_empty() {
            continue;
        }
        let bar = &t.bars[b];
        let (pi, pj) = (t.nodes[bar.i], t.nodes[bar.j]);
        let mirrored = pj[0] < pi[0];
        let dz = if mirrored {
            pi[1] - pj[1]
        } else {
            pj[1] - pi[1]
        };
        let proj = (pj[0] - pi[0]).abs();
        let beam = BeamModel {
            supports: vec![SupportKind::Pinned; 2],
            spans: vec![m(proj)],
            cantilever_left: None,
            cantilever_right: None,
            slope_deg: dz.atan2(proj).to_degrees(),
            hinges: vec![],
        };
        let prep = prepare_beam(&BeamAnalysisInput {
            element: BeamElement {
                name: format!("{} · {}", inp.name, bar.name),
                member: inp.members.of(bar.role).clone(),
                beam: beam.clone(),
                tributary_width: Some(m(inp.spacing)),
                self_weight: false,
                auto_snow: false,
                auto_wind: None,
                auto_seismic: inp.seismic.is_some(),
                loads,
                sls: SlsOptions {
                    category: inp.sls_category,
                    provisional: false,
                    precamber: m(0.0),
                },
                panel: None,
                deck: None,
            },
            actions: actions.clone(),
            snow: inp.snow,
            wind: inp.wind,
            seismic: inp.seismic,
        })?;
        if snow.is_empty() && bar.role == Role::TopChord {
            snow = prep.snow.clone();
        }
        if seismic.is_none() && bar.role == Role::TopChord {
            seismic = prep.seismic;
        }
        for (la, a) in prep.actions.iter().enumerate() {
            let ga = actions
                .iter()
                .position(|x| x.name == a.name)
                .expect("acțiunile barei vin din lista fermei");
            let lc = beam.load_case(&prep.per_action[la])?;
            for (_, ld) in lc.member_loads {
                let ld = if mirrored { mirror_load(ld) } else { ld };
                lcs[ga].member_loads.push((b, ld));
            }
        }
    }
    // greutatea proprie a barelor
    let mut self_weight = 0.0;
    for (bi, b) in t.bars.iter().enumerate() {
        let q = self_weight_of(inp.members.of(b.role));
        self_weight += wc_common::units::in_kn_per_m(q) * t.bar_length(bi);
        lcs[g_idx]
            .member_loads
            .push((bi, MemberLoad::uniform(q, LoadDirection::GravityLength)));
    }

    // doar acțiunile care încarcă efectiv ferma
    let used: Vec<usize> = (0..n_act)
        .filter(|&a| lcs[a].member_loads.iter().any(|(_, l)| is_nonzero(l)))
        .collect();
    let remap = |i: Option<usize>| i.and_then(|i| used.iter().position(|&u| u == i));
    for c in &mut wind_cases {
        c.action_pressure = remap(c.action_pressure);
        c.action_suction = remap(c.action_suction);
        c.actions_mixed = c
            .actions_mixed
            .iter()
            .filter_map(|&a| remap(Some(a)))
            .collect();
    }
    let actions: Vec<Action> = used.iter().map(|&a| actions[a].clone()).collect();
    let mut lcs: Vec<LoadCase> = used.iter().map(|&a| lcs[a].clone()).collect();

    // aceleași puncte de divizare în toate cazurile (stațiile se pot suprapune)
    let mut cuts: Vec<(usize, f64)> = Vec::new();
    for lc in &lcs {
        for (bi, l) in &lc.member_loads {
            match *l {
                MemberLoad::Point { at, .. } => cuts.push((*bi, at.value)),
                MemberLoad::Distributed { a, b, .. } => {
                    cuts.push((*bi, a.value));
                    if let Some(b) = b {
                        cuts.push((*bi, b.value));
                    }
                }
            }
        }
    }
    cuts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    cuts.dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9);
    for lc in &mut lcs {
        for &(bi, x) in &cuts {
            lc.member_loads.push((
                bi,
                MemberLoad::Point {
                    force: kn(0.0),
                    at: m(x),
                    direction: LoadDirection::GravityLength,
                },
            ));
        }
    }

    // ---------------- calcul static pe acțiuni ----------------
    let frame = truss_frame(&t, &inp.members, inp.continuous_chords);
    let results: Vec<FrameResult> = lcs
        .iter()
        .map(|lc| solve(&frame, lc))
        .collect::<Result<_, _>>()?;
    let ns = t.supports.len();
    let action_reactions: Vec<Vec<[f64; 2]>> = results
        .iter()
        .map(|r| {
            (0..ns)
                .map(|s| [in_kn(r.reactions[s].fx), in_kn(r.reactions[s].fz)])
                .collect()
        })
        .collect();

    // ---------------- SLU ----------------
    let designs: Vec<MemberDesign> = t
        .bars
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let len = t.bar_length(bi);
            let lateral = match b.role {
                Role::TopChord => inp.top_lateral,
                Role::BottomChord => inp.bottom_lateral,
                _ => None,
            };
            let mut d = inp.members.of(b.role).clone();
            let chord = matches!(b.role, Role::TopChord | Role::BottomChord);
            let lz = m(lateral.filter(|l| *l > 0.0).unwrap_or(len));
            d.stability = Stability {
                l_ef_y: Some(m(len)),
                l_ef_z: Some(lz),
                l_ef_ltb: chord.then_some(lz),
                ..Default::default()
            };
            d.bearing = None;
            d
        })
        .collect();
    let combos = combinations::uls(&actions);
    let mut out_combos = Vec::with_capacity(combos.len());
    // cel mai defavorabil rezultat pe bară: (utilizare, combinație, stație, n, m, v, raport)
    type Worst = (f64, usize, f64, f64, f64, f64, MemberReport);
    let mut worst: Vec<Option<Worst>> = vec![None; t.bars.len()];
    let mut n_env = vec![(0.0f64, 0.0f64, 0.0f64); t.bars.len()];
    for (ci, c) in combos.iter().enumerate() {
        let mut bars = Vec::with_capacity(t.bars.len());
        let mut cmax = 0.0f64;
        for bi in 0..t.bars.len() {
            let st0 = &results[0].members[bi].stations;
            let len = in_m(results[0].members[bi].length);
            let mut mpts = Vec::with_capacity(st0.len());
            let mut util = 0.0f64;
            let mut n_mid = 0.0;
            for k in 0..st0.len() {
                let (mut n, mut v, mut mo) = (0.0, 0.0, 0.0);
                for (a, f) in c.factors.iter().enumerate() {
                    if *f != 0.0 {
                        let s = &results[a].members[bi].stations[k];
                        n += f * in_kn(s.n);
                        v += f * in_kn(s.v);
                        mo += f * in_knm(s.m);
                    }
                }
                let x = in_m(st0[k].x);
                mpts.push([x / len, mo]);
                if k == st0.len() / 2 {
                    n_mid = n;
                }
                let e = &mut n_env[bi];
                e.0 = e.0.max(n);
                e.1 = e.1.min(n);
                e.2 = e.2.max(mo.abs());
                let rep = check_member(
                    &designs[bi],
                    &DesignForces {
                        n: kn(n),
                        m_y: wc_common::units::knm(mo),
                        v_z: kn(v),
                        ..Default::default()
                    },
                    c.duration,
                );
                util = util.max(rep.max_utilization);
                if worst[bi].as_ref().is_none_or(|w| rep.max_utilization > w.0) {
                    worst[bi] = Some((rep.max_utilization, ci, x, n, mo, v, rep));
                }
            }
            cmax = cmax.max(util);
            bars.push(BarForces {
                n: n_mid,
                m: mpts,
                utilization: util,
            });
        }
        let mut reactions = vec![[0.0; 2]; ns];
        for (a, f) in c.factors.iter().enumerate() {
            for s in 0..ns {
                for k in 0..2 {
                    reactions[s][k] += f * action_reactions[a][s][k];
                }
            }
        }
        out_combos.push(TrussCombo {
            combination: c.clone(),
            bars,
            reactions,
            max_utilization: cmax,
        });
    }
    let governing = out_combos
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.max_utilization.total_cmp(&b.1.max_utilization))
        .map(|(i, _)| i);

    let bars: Vec<TrussBarResult> = t
        .bars
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let (u, combo, x, n, mo, v, report) =
                worst[bi].clone().expect("cel puțin o combinație");
            let st = &results.first().expect("acțiuni").members[bi].stations;
            let mid = st.len() / 2;
            TrussBarResult {
                name: b.name.clone(),
                role: b.role,
                length: t.bar_length(bi),
                stability: designs[bi].stability,
                n_max: n_env[bi].0,
                n_min: n_env[bi].1,
                m_max: n_env[bi].2,
                combo,
                x,
                n,
                m: mo,
                v,
                report,
                max_utilization: u,
                n_per_action: results
                    .iter()
                    .map(|r| in_kn(r.members[bi].stations[mid].n))
                    .collect(),
            }
        })
        .collect();

    let summary = |s: usize| {
        let mut r = SupportSummary {
            down: f64::MIN,
            down_combo: String::new(),
            up: f64::MAX,
            up_combo: String::new(),
            horizontal: 0.0,
        };
        for c in &out_combos {
            let [fx, fz] = c.reactions[s];
            if fz > r.down {
                r.down = fz;
                r.down_combo = c.combination.name.clone();
            }
            if fz < r.up {
                r.up = fz;
                r.up_combo = c.combination.name.clone();
            }
            r.horizontal = r.horizontal.max(fx.abs());
        }
        r
    };
    let supports: Vec<SupportSummary> = (0..ns).map(summary).collect();

    // ---------------- Îmbinările din noduri ----------------
    let (joints, compliance) = if inp.joints.enabled {
        truss_joints(&t, &frame, &results, &combos, inp)
    } else {
        (vec![], vec![0.0; t.bars.len()])
    };
    // lunecarea: aceleași bare cu rigiditatea axială redusă (L/EA + Σ 1/Kser la capete)
    let slip_results: Option<Vec<FrameResult>> =
        if inp.joints.enabled && inp.joints.slip && compliance.iter().any(|c| *c > 0.0) {
            let mut fs = frame.clone();
            for (bi, mb) in fs.members.iter_mut().enumerate() {
                let l = t.bar_length(bi) * 1000.0;
                let ea = wc_common::units::in_n_mm2(mb.e) * wc_common::units::in_mm2(mb.area);
                let base = l / ea;
                mb.area *= base / (base + compliance[bi]);
            }
            Some(
                lcs.iter()
                    .map(|lc| solve(&fs, lc))
                    .collect::<Result<_, _>>()?,
            )
        } else {
            None
        };

    // ---------------- SLS: săgeata tălpii inferioare ----------------
    let bd = &inp.members.bottom_chord;
    let dinp = DeflectionInput {
        material: bd.material,
        service_class: bd.service_class,
        section: bd.section,
        scheme: BeamScheme::SimplySupported,
        // cea mai mare deschidere dintre reazeme
        span: m(t
            .supports
            .windows(2)
            .map(|w| t.nodes[w[1].node][0] - t.nodes[w[0].node][0])
            .fold(0.0, f64::max)),
        category: inp.sls_category,
        provisional: false,
        precamber: mm(0.0),
        inst_limit: None,
    };
    let mut sls_worst: Option<(Vec<CheckResult>, f64, f64)> = None;
    let mut curve = Vec::new();
    let mut bottom_bars = t.bottom.clone();
    bottom_bars.sort_by(|&a, &b| {
        let ma = bar_x(&t, a).0 + bar_x(&t, a).1;
        let mb = bar_x(&t, b).0 + bar_x(&t, b).1;
        ma.total_cmp(&mb)
    });
    for &bi in &bottom_bars {
        let (pi, pj) = (t.nodes[t.bars[bi].i], t.nodes[t.bars[bi].j]);
        let len = t.bar_length(bi);
        let (c, s) = ((pj[0] - pi[0]) / len, (pj[1] - pi[1]) / len);
        for (k, st) in results[0].members[bi].stations.iter().enumerate() {
            // deplasarea pe verticală (pozitiv în jos), din deplasările locale u, w
            let w_inst: Vec<_> = results
                .iter()
                .map(|r| {
                    let q = &r.members[bi].stations[k];
                    mm((-(in_mm(q.u) * s + in_mm(q.w) * c)).max(0.0))
                })
                .collect();
            let w_slip: Vec<_> = match &slip_results {
                Some(sr) => sr
                    .iter()
                    .zip(&w_inst)
                    .map(|(r, w0)| {
                        let q = &r.members[bi].stations[k];
                        let v = -(in_mm(q.u) * s + in_mm(q.w) * c);
                        mm((v.max(0.0) - in_mm(*w0)).max(0.0))
                    })
                    .collect(),
                None => vec![],
            };
            // plăci de oțel: kdef al lemnului (fără dublare, EC5 2.3.2.2(3) e pentru lemn-lemn)
            let checks = check_deflection_with_slip(&dinp, &actions, &w_inst, &w_slip, 1.0);
            let util = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
            let x = pi[0] + in_m(st.x) * c;
            let w_fin = checks
                .get(1)
                .and_then(|c| c.values.iter().find(|v| v.symbol == "w_net,fin"))
                .map(|v| v.value)
                .unwrap_or(0.0);
            curve.push([x, w_fin]);
            if sls_worst.as_ref().is_none_or(|(_, u, _)| util > *u) {
                sls_worst = Some((checks, util, x));
            }
        }
    }
    let (checks, sls_util, sls_x) = sls_worst.unwrap_or((vec![], 0.0, 0.0));
    let sls = TrussSls {
        checks,
        x: sls_x,
        curve,
        max_utilization: sls_util,
    };

    let uls_max = bars
        .iter()
        .map(|b| b.max_utilization)
        .chain(joints.iter().map(|j| j.utilization))
        .fold(0.0, f64::max);
    let max_utilization = uls_max.max(sls.max_utilization);
    Ok(TrussAnalysis {
        layout: t,
        actions,
        bars,
        combos: out_combos,
        governing,
        sls,
        supports,
        action_reactions,
        snow,
        seismic,
        wind_cases,
        self_weight,
        joints,
        max_utilization,
        ok: max_utilization <= 1.0 + 1e-9,
    })
}

/// Grupurile de tije din noduri și complianța de lunecare a fiecărei bare [mm/N].
///
/// - fiecare bară care se termină în nod (zăbrelele, tălpile articulate, capetele tălpilor) are
///   grupul ei, încărcat cu forța axială de la capăt (în lungul fibrelor);
/// - o talpă continuă prin nod are un singur grup, care preia rezultanta forțelor barelor care se
///   termină acolo (înclinată față de fibre);
/// - la lunecare, o bară primește 1/Kser al grupurilor de la capete, plus al grupului tălpii
///   continue din nod (placa lunecă și față de talpă).
fn truss_joints(
    t: &TrussLayout,
    frame: &Frame,
    results: &[FrameResult],
    combos: &[Combination],
    inp: &TrussInput,
) -> (Vec<TrussNodeGroup>, Vec<f64>) {
    let tj = &inp.joints;
    let nb = t.bars.len();
    let mut compliance = vec![0.0; nb];
    let mut out = Vec::new();
    // forța axială la capătul barei `bi` din nodul `k`, pe acțiuni
    let end_n = |bi: usize, k: usize| -> Vec<f64> {
        results
            .iter()
            .map(|r| {
                let st = &r.members[bi].stations;
                let s = if t.bars[bi].i == k {
                    &st[0]
                } else {
                    &st[st.len() - 1]
                };
                in_kn(s.n)
            })
            .collect()
    };
    let unit = |bi: usize, k: usize| -> [f64; 2] {
        let b = &t.bars[bi];
        let other = if b.i == k { b.j } else { b.i };
        let (p, q) = (t.nodes[k], t.nodes[other]);
        let l = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        [(q[0] - p[0]) / l, (q[1] - p[1]) / l]
    };
    let to_cases = |per_action: &[[f64; 2]]| -> Vec<JointCase> {
        combos
            .iter()
            .map(|c| {
                let mut f = [0.0; 2];
                for (a, x) in c.factors.iter().zip(per_action) {
                    f[0] += a * x[0];
                    f[1] += a * x[1];
                }
                JointCase {
                    name: c.name.clone(),
                    duration: c.duration,
                    seismic: c.kind == wc_actions::CombinationKind::UlsSeismic,
                    n: f[0],
                    v: f[1],
                    m: 0.0,
                    f_ax: 0.0,
                }
            })
            .collect()
    };
    let hinged_at = |bi: usize, k: usize| {
        let m = &frame.members[bi];
        if t.bars[bi].i == k {
            m.hinge_i
        } else {
            m.hinge_j
        }
    };
    for (k, _) in t.nodes.iter().enumerate() {
        let at: Vec<usize> = (0..nb)
            .filter(|&b| t.bars[b].i == k || t.bars[b].j == k)
            .collect();
        if at.len() < 2 {
            // capăt liber (vârful streașinii): nu e îmbinare
            continue;
        }
        let chords: Vec<usize> = at
            .iter()
            .copied()
            .filter(|&b| {
                matches!(t.bars[b].role, Role::TopChord | Role::BottomChord) && !hinged_at(b, k)
            })
            .collect();
        let through = (chords.len() == 2 && t.bars[chords[0]].role == t.bars[chords[1]].role)
            .then(|| chords[0]);
        let ending: Vec<usize> = at
            .iter()
            .copied()
            .filter(|b| through.is_none() || !chords.contains(b))
            .collect();
        let mut through_k = None;
        if let Some(tb) = through {
            if !ending.is_empty() {
                let axis = unit(tb, k);
                let n_act = results.len();
                let mut per_action = vec![[0.0; 2]; n_act];
                for &b in &ending {
                    let u = unit(b, k);
                    for (a, n) in end_n(b, k).into_iter().enumerate() {
                        let f = [n * u[0], n * u[1]];
                        per_action[a][0] += f[0] * axis[0] + f[1] * axis[1];
                        per_action[a][1] += -f[0] * axis[1] + f[1] * axis[0];
                    }
                }
                let cases = to_cases(&per_action);
                let worst = cases
                    .iter()
                    .max_by(|a, b| a.n.hypot(a.v).total_cmp(&b.n.hypot(b.v)));
                let angle = worst
                    .map(|c| c.v.abs().atan2(c.n.abs()).to_degrees())
                    .unwrap_or(0.0);
                let force = worst.map(|c| c.n.hypot(c.v)).unwrap_or(0.0);
                let cases = envelope_cases(cases, 3);
                let design = inp.members.of(t.bars[tb].role);
                let (spec, report, ok) = size_truss_group(tj, design, &cases, angle);
                let ks = report.k_ser_joint;
                through_k = (ks > 0.0).then_some(ks);
                out.push(TrussNodeGroup {
                    node: k,
                    bar: None,
                    label: format!("nod {} · {} continuă", k + 1, t.bars[tb].role.label()),
                    force,
                    angle,
                    rows: spec.rows,
                    per_row: spec.per_row,
                    fasteners: report.fasteners,
                    a1: spec.a1,
                    a2: spec.a2,
                    a3: spec.a3,
                    k_ser: ks,
                    utilization: crate::joints::capacity_utilization(&report),
                    ok,
                    spec,
                    report,
                });
            }
        }
        for &b in &ending {
            let per_action: Vec<[f64; 2]> = end_n(b, k).into_iter().map(|n| [n, 0.0]).collect();
            let cases = to_cases(&per_action);
            let force = cases.iter().map(|c| c.n.abs()).fold(0.0, f64::max);
            let cases = envelope_cases(cases, 1);
            let design = inp.members.of(t.bars[b].role);
            let (spec, report, ok) = size_truss_group(tj, design, &cases, 0.0);
            let ks = report.k_ser_joint;
            if ks > 0.0 {
                compliance[b] += 1.0 / (ks * 1000.0);
                if let Some(kt) = through_k {
                    compliance[b] += 1.0 / (kt * 1000.0);
                }
            }
            out.push(TrussNodeGroup {
                node: k,
                bar: Some(b),
                label: format!("nod {} · {}", k + 1, t.bars[b].name),
                force,
                angle: 0.0,
                rows: spec.rows,
                per_row: spec.per_row,
                fasteners: report.fasteners,
                a1: spec.a1,
                a2: spec.a2,
                a3: spec.a3,
                k_ser: ks,
                utilization: crate::joints::capacity_utilization(&report),
                ok,
                spec,
                report,
            });
        }
    }
    (out, compliance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::tests::md as member;
    use wc_loads::snow::{ExposureCondition, ImportanceClass};
    use wc_truss::{ParallelWeb, RoofWeb};

    fn input(truss: TrussType) -> TrussInput {
        TrussInput {
            name: "F1".into(),
            truss,
            members: TrussMembers {
                top_chord: member(80.0, 180.0),
                bottom_chord: member(80.0, 180.0),
                diagonal: member(80.0, 120.0),
                vertical: member(80.0, 120.0),
                collar: member(80.0, 160.0),
            },
            spacing: 1.0,
            roof_dead_load: 0.0,
            ceiling_dead_load: 0.0,
            top_loads: vec![],
            bottom_loads: vec![],
            auto_snow: false,
            auto_wind: false,
            continuous_chords: true,
            top_lateral: None,
            bottom_lateral: None,
            sls_category: DeflectionCategory::TrussOtherJoints,
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("Q", ActionKind::ImposedResidential),
            ],
            snow: Some(SnowSite {
                s_k: 2.0,
                importance: ImportanceClass::III,
                exposure: ExposureCondition::Normal,
                c_t: 1.0,
                snow_guards: false,
            }),
            wind: None,
            seismic: None,
            joints: Default::default(),
        }
    }

    fn bar<'a>(r: &'a TrussAnalysis, name: &str) -> &'a TrussBarResult {
        r.bars.iter().find(|b| b.name == name).expect(name)
    }

    fn action(r: &TrussAnalysis, name: &str) -> usize {
        r.actions.iter().position(|a| a.name == name).expect(name)
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} ≠ {b}");
    }

    fn q_line(q: f64) -> ElementLoad {
        ElementLoad {
            action: 1,
            load: LoadSpec::Line {
                value: q,
                direction: LoadDirection::GravityLength,
            },
        }
    }

    fn site(c: f64) -> SeismicSite {
        SeismicSite {
            a_g: 0.0,
            importance: ImportanceClass::III,
            q: 1.5,
            ductility: Default::default(),
            beta0: 2.5,
            lambda: 1.0,
            coefficient: Some(c),
        }
    }

    #[test]
    fn seismic_horizontal_force_on_truss() {
        // G = 10 kN/m pe talpa superioară (8 m), c = 0,5: forța orizontală totală 40 kN
        let mut inp = input(TrussType::Parallel {
            web: ParallelWeb::Pratt,
            span: 8.0,
            height: 1.0,
            panels: 4,
        });
        inp.top_loads = vec![ElementLoad {
            action: 0,
            ..q_line(10.0)
        }];
        inp.seismic = Some(site(0.5));
        let r = analyze_truss(&inp).unwrap();
        let ae = action(&r, "AE+");
        let h: f64 = r.action_reactions[ae].iter().map(|x| x[0]).sum();
        close(h.abs(), 40.0, 1e-6);
        close(r.seismic.unwrap().q, 5.0, 1e-9);
        assert!(r
            .combos
            .iter()
            .any(|c| c.combination.kind == wc_actions::CombinationKind::UlsSeismic));
    }

    #[test]
    fn pinned_pratt_matches_method_of_sections() {
        // L = 8 m, h = 1 m, 4 panouri, q = 10 kN/m pe talpa superioară, noduri articulate:
        // forțe în noduri 10 / 20 / 20 / 20 / 10 kN, R = 40 kN
        let mut inp = input(TrussType::Parallel {
            web: ParallelWeb::Pratt,
            span: 8.0,
            height: 1.0,
            panels: 4,
        });
        inp.continuous_chords = false;
        inp.top_loads = vec![q_line(10.0)];
        let r = analyze_truss(&inp).unwrap();
        let q = action(&r, "Q");
        close(bar(&r, "TI1").n_per_action[q], 0.0, 1e-6);
        close(bar(&r, "TI2").n_per_action[q], 60.0, 1e-6);
        close(bar(&r, "TS2").n_per_action[q], -80.0, 1e-6);
        close(bar(&r, "D1").n_per_action[q], 30.0 * 5f64.sqrt(), 1e-6);
        close(r.action_reactions[q][0][1], 40.0, 1e-6);
        close(r.action_reactions[q][1][1], 40.0, 1e-6);
        // tălpile încovoiate local pe panou: M = q·d²/8 = 5 kNm (×1,5 în combinație)
        assert!(bar(&r, "TS2").m_max >= 1.5 * 5.0 - 1e-6);
    }

    #[test]
    fn continuous_chords_keep_axial_forces() {
        let mut inp = input(TrussType::Parallel {
            web: ParallelWeb::Howe,
            span: 8.0,
            height: 1.0,
            panels: 4,
        });
        inp.top_loads = vec![q_line(10.0)];
        let pinned = {
            let mut i = inp.clone();
            i.continuous_chords = false;
            analyze_truss(&i).unwrap()
        };
        let cont = analyze_truss(&inp).unwrap();
        let q = action(&cont, "Q");
        for b in &pinned.bars {
            let nc = bar(&cont, &b.name).n_per_action[q];
            close(nc, b.n_per_action[q], 0.1 * b.n_per_action[q].abs() + 2.0);
        }
        // cu tălpi continue momentul pe reazemele intermediare reduce momentul din câmp
        assert!(bar(&cont, "TS2").m_max < bar(&pinned, "TS2").m_max);
    }

    #[test]
    fn roof_howe_and_pratt_web_forces() {
        for (web, vert_tension) in [(RoofWeb::Howe, true), (RoofWeb::Pratt, false)] {
            let mut inp = input(TrussType::Roof {
                web,
                span: 10.0,
                slope_deg: 30.0,
                overhang: 0.0,
                panels: 6,
                room_width: None,
                room_height: None,
                bottom_slope_deg: None,
            });
            inp.continuous_chords = false;
            inp.roof_dead_load = 1.0;
            let r = analyze_truss(&inp).unwrap();
            let g = action(&r, "G");
            // montanții de lângă reazem (M1) și diagonalele
            let m1 = bar(&r, "M1").n_per_action[g];
            let d1 = bar(&r, "D1").n_per_action[g];
            assert_eq!(m1 > 0.0, vert_tension, "{web:?}: M1 = {m1}");
            assert_eq!(d1 < 0.0, vert_tension, "{web:?}: D1 = {d1}");
            // talpa superioară comprimată, cea inferioară întinsă
            assert!(bar(&r, "TS1").n_per_action[g] < 0.0);
            assert!(bar(&r, "TI1").n_per_action[g] > 0.0);
        }
    }

    #[test]
    fn roof_snow_cases_and_wind() {
        let mut inp = input(TrussType::Roof {
            web: RoofWeb::Fink,
            span: 9.0,
            slope_deg: 30.0,
            overhang: 0.6,
            panels: 4,
            room_width: None,
            room_height: None,
            bottom_slope_deg: None,
        });
        inp.auto_snow = true;
        inp.auto_wind = true;
        inp.roof_dead_load = 0.5;
        inp.ceiling_dead_load = 0.3;
        inp.wind = Some(WindSite {
            q_b: 0.5,
            terrain: wc_loads::TerrainCategory::III,
            z_e: 6.0,
            importance: ImportanceClass::III,
            internal_pressure: true,
            building: None,
        });
        let r = analyze_truss(&inp).unwrap();
        // zăpada (i): s = γIs·μ1·Ce·Ct·sk = 1,0·0,8·1,0·1,0·2,0 = 1,6 kN/m² pe proiecție
        let s = action(&r, "S");
        let total: f64 = r.action_reactions[s].iter().map(|x| x[1]).sum();
        close(total, 1.6 * 1.0 * (9.0 + 2.0 * 0.6), 1e-6);
        // cazul (ii): jumătate pe apa din stânga
        let s2 = action(&r, "S (ii)");
        let total2: f64 = r.action_reactions[s2].iter().map(|x| x[1]).sum();
        close(total2, 0.75 * total, 1e-6);
        assert!(r.action_reactions[s2][1][1] > r.action_reactions[s2][0][1]);
        assert!(!r.wind_cases.is_empty());
        // vântul pe fața de jos a streșinilor: D la stânga, E la dreapta; suma reacțiunilor
        // verticale = rezultanta zonelor + a streșinilor, pe proiecție
        let c = &r.wind_cases[0];
        let (l, rt) = (c.eave.unwrap(), c.eave_right.unwrap());
        close(l.width, 0.6, 1e-9);
        close(rt.width, 0.6, 1e-9);
        assert!(l.cpe > 0.79 && rt.cpe < 0.0);
        let q = inp.wind.unwrap().design_qp();
        close(l.q_suction, q * (0.2 - l.cpe), 1e-9);
        let area = 5.1 / 30f64.to_radians().cos();
        let cpe = |z| {
            wc_loads::wind::roof_cpe(WindRoof::Duopitch, z, 30.0, area)
                .unwrap()
                .cpe_neg
        };
        let hand = 5.1 * q * (cpe(RoofZone::F) + cpe(RoofZone::J) - 0.4)
            + 0.6 * (l.q_suction + rt.q_suction);
        let up: f64 = r.action_reactions[c.action_suction.unwrap()]
            .iter()
            .map(|x| x[1])
            .sum();
        close(up, hand, 1e-6);
        assert!(r
            .wind_cases
            .iter()
            .all(|c| c.action_pressure.is_none_or(|a| a < r.actions.len())));
        // fiecare bară are o verificare, iar talpa superioară e verificată la încovoiere + compresiune
        assert!(r.bars.iter().all(|b| !b.report.checks.is_empty()));
        assert!(bar(&r, "TS2").n_min < 0.0 && bar(&r, "TS2").m_max > 0.0);
        assert!(!r.sls.checks.is_empty());
        assert!(r.self_weight > 0.0);
    }

    #[test]
    fn parallel_truss_snow_and_deflection() {
        let mut inp = input(TrussType::Parallel {
            web: ParallelWeb::Warren,
            span: 12.0,
            height: 1.2,
            panels: 6,
        });
        inp.auto_snow = true;
        inp.roof_dead_load = 0.5;
        inp.spacing = 2.0;
        let r = analyze_truss(&inp).unwrap();
        let s = action(&r, "S");
        let total: f64 = r.action_reactions[s].iter().map(|x| x[1]).sum();
        close(total, 1.6 * 2.0 * 12.0, 1e-6);
        // săgeata maximă la mijloc
        close(r.sls.x, 6.0, 1.0);
        assert!(r.sls.curve.iter().any(|p| p[1] > 0.0));
    }

    #[test]
    fn custom_truss_from_template_gives_same_forces() {
        let mut inp = input(TrussType::Roof {
            web: RoofWeb::Howe,
            span: 10.0,
            slope_deg: 30.0,
            overhang: 0.5,
            panels: 6,
            room_width: None,
            room_height: None,
            bottom_slope_deg: None,
        });
        inp.auto_snow = true;
        inp.roof_dead_load = 0.6;
        let a = analyze_truss(&inp).unwrap();
        inp.truss = TrussType::Custom(a.layout.to_custom());
        let b = analyze_truss(&inp).unwrap();
        assert_eq!(a.actions, b.actions);
        for (x, y) in a.bars.iter().zip(&b.bars) {
            for (p, q) in x.n_per_action.iter().zip(&y.n_per_action) {
                close(*p, *q, 1e-9);
            }
        }
    }

    #[test]
    fn attic_truss_floor_and_room() {
        let mut inp = input(TrussType::Roof {
            web: RoofWeb::Attic,
            span: 10.0,
            slope_deg: 45.0,
            overhang: 0.5,
            panels: 4,
            room_width: Some(6.0),
            room_height: Some(2.6),
            bottom_slope_deg: None,
        });
        inp.members.bottom_chord = member(100.0, 240.0);
        inp.auto_snow = true;
        inp.roof_dead_load = 0.6;
        inp.ceiling_dead_load = 0.3;
        // planșeul mansardei: 1,5 kN/m² util pe talpa inferioară, între montanți
        inp.bottom_loads = vec![ElementLoad {
            action: 1,
            load: LoadSpec::LineRange {
                value: 1.5,
                value_end: None,
                x1: 2.0,
                x2: 8.0,
                direction: LoadDirection::GravityLength,
            },
        }];
        let r = analyze_truss(&inp).unwrap();
        let q = action(&r, "Q");
        let total: f64 = r.action_reactions[q].iter().map(|x| x[1]).sum();
        close(total, 1.5 * 6.0, 1e-6);
        // talpa inferioară dintre montanți e încovoiată de planșeu
        let ti2 = bar(&r, "TI2");
        assert!(
            ti2.m_max > 1.5 * 1.5 * 36.0 / 8.0 * 0.3,
            "M = {}",
            ti2.m_max
        );
        // greutatea tavanului pe clește: echilibru pe G
        let g = action(&r, "G");
        let gsum: f64 = r.action_reactions[g].iter().map(|x| x[1]).sum();
        let collar_len = 2.0 * (5.0 - 2.6);
        let top_len: f64 = r
            .bars
            .iter()
            .filter(|b| b.role == Role::TopChord)
            .map(|b| b.length)
            .sum();
        close(gsum, r.self_weight + 0.6 * top_len + 0.3 * collar_len, 1e-6);
        assert!(r.bars.iter().any(|b| b.role == Role::Collar));
    }

    #[test]
    fn scissor_truss_forces_and_ceiling() {
        let (l, ta, tb) = (8.0, 40f64.to_radians().tan(), 20f64.to_radians().tan());
        let mut inp = input(TrussType::Roof {
            web: RoofWeb::Scissor,
            span: l,
            slope_deg: 40.0,
            overhang: 0.0,
            panels: 4,
            room_width: None,
            room_height: None,
            bottom_slope_deg: Some(20.0),
        });
        inp.continuous_chords = false;
        inp.ceiling_dead_load = 0.3;
        inp.auto_snow = true;
        let r = analyze_truss(&inp).unwrap();
        // tavanul stă numai pe jumătățile de jos ale tălpilor inferioare
        let g = action(&r, "G");
        let gsum: f64 = r.action_reactions[g].iter().map(|x| x[1]).sum();
        close(
            gsum,
            r.self_weight + 0.3 * l / 20f64.to_radians().cos(),
            1e-6,
        );
        // zăpadă q pe toată deschiderea: V = qL/2, iar echilibrul nodului de reazem dă tălpile
        let s = action(&r, "S");
        let rv: f64 = r.action_reactions[s][0][1];
        let q = 2.0 * rv / l;
        // panoul de jos al tălpii superioare e grindă simplă: x_p = L − L·tanα/(tanα+tanβ)
        let xp = l - l * ta / (ta + tb);
        let v = rv - q * xp / 2.0;
        // N_sus·cosα + N_jos·cosβ = 0; N_sus·sinα + N_jos·sinβ + V = 0
        let cb = 20f64.to_radians().cos();
        let n_bottom = v / (cb * (ta - tb));
        let ti = r
            .layout
            .bottom
            .iter()
            .map(|&b| r.bars[b].n_per_action[s])
            .fold(f64::MIN, f64::max);
        close(ti, n_bottom, 1e-6);
        assert!(r.sls.max_utilization > 0.0);
    }

    #[test]
    fn rigid_web_ends_take_moment() {
        let mut inp = input(TrussType::Parallel {
            web: ParallelWeb::Pratt,
            span: 8.0,
            height: 1.0,
            panels: 4,
        });
        inp.top_loads = vec![q_line(10.0)];
        let t = wc_truss::layout(&inp.truss).unwrap();
        let mut c = t.to_custom();
        for b in c.bars.iter_mut().filter(|b| b.role == Role::Vertical) {
            b.hinge_i = Some(false);
            b.hinge_j = Some(false);
        }
        inp.truss = TrussType::Custom(c);
        let r = analyze_truss(&inp).unwrap();
        assert!(r
            .bars
            .iter()
            .filter(|b| b.role == Role::Vertical)
            .any(|b| b.m_max > 0.05));
    }

    #[test]
    fn three_supports_share_the_load() {
        // două reazeme apropiate în stânga (x = 0 și 1 m), unul în dreapta
        let mut inp = input(TrussType::Parallel {
            web: ParallelWeb::Pratt,
            span: 8.0,
            height: 1.0,
            panels: 8,
        });
        inp.top_loads = vec![q_line(10.0)];
        let t = wc_truss::layout(&inp.truss).unwrap();
        let mut c = t.to_custom();
        let b1 = (0..c.nodes.len())
            .find(|&n| c.nodes[n] == [1.0, 0.0])
            .unwrap();
        c.supports.push(wc_truss::TrussSupport::roller(b1));
        inp.truss = TrussType::Custom(c);
        let r = analyze_truss(&inp).unwrap();
        let q = action(&r, "Q");
        assert_eq!(r.action_reactions[q].len(), 3);
        let total: f64 = r.action_reactions[q].iter().map(|x| x[1]).sum();
        close(total, 80.0, 1e-6);
        // ca la o grindă continuă cu o deschidere scurtă la capăt: reazemul interior ia cel
        // mai mult, iar cel de la capăt e tras în sus (trebuie ancorat)
        let fz: Vec<f64> = r.action_reactions[q].iter().map(|x| x[1]).collect();
        assert!(fz[1] > fz[2] && fz[0] < 0.0, "{fz:?}");
        assert!(r.supports[0].up < 0.0);
        assert_eq!(r.supports.len(), 3);
        assert_eq!(r.combos[0].reactions.len(), 3);
    }
}
