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
use wc_loads::snow::SnowSite;
use wc_loads::wind::WindSite;
use wc_statics::{
    solve, BeamModel, Frame, FrameResult, LoadCase, LoadDirection, Member, MemberLoad, Node,
    Support, SupportKind,
};
use wc_truss::{layout, Role, TrussLayout, TrussType};

use crate::beam_analysis::{
    prepare_beam, self_weight_of, AnalysisError, BeamAnalysisInput, BeamElement, ElementLoad,
    LoadSpec, SlsOptions, SnowDetail,
};
use crate::joints::{envelope_cases, size_truss_group, TrussJoints, TrussNodeGroup};
use crate::roof::{pair_snow, pair_wind_cases, RafterWindCase, RoofError};
use crate::roof_pair::mirror_load;
use wc_connections::JointCase;

fn yes() -> bool {
    true
}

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
}

impl TrussMembers {
    pub fn of(&self, r: Role) -> &MemberDesign {
        match r {
            Role::TopChord => &self.top_chord,
            Role::BottomChord => &self.bottom_chord,
            Role::Diagonal => &self.diagonal,
            Role::Vertical => &self.vertical,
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
    #[serde(default = "yes")]
    pub auto_snow: bool,
    /// Vântul din datele proiectului, pe toate zonele (doar fermele de acoperiș)
    #[serde(default = "yes")]
    pub auto_wind: bool,
    /// Tălpi continue în noduri; altfel toate nodurile sunt articulate
    #[serde(default = "yes")]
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
    /// Reacțiunile [fx, fz] [kN] la reazemul din stânga și din dreapta (fz pozitiv în sus)
    pub reactions: [[f64; 2]; 2],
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
    pub supports: [SupportSummary; 2],
    /// Reacțiunile pe acțiuni: [stânga, dreapta] × [fx, fz] [kN]
    pub action_reactions: Vec<[[f64; 2]; 2]>,
    pub snow: Vec<SnowDetail>,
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

/// Modelul static al fermei.
fn truss_frame(t: &TrussLayout, members: &TrussMembers, continuous: bool) -> Frame {
    let nodes = t
        .nodes
        .iter()
        .map(|p| Node::new(m(p[0]), m(p[1])))
        .collect();
    let overhang = |b: usize| {
        t.overhang > 0.0 && (t.top_left.first() == Some(&b) || t.top_right.first() == Some(&b))
    };
    let mut out: Vec<Member> = t
        .bars
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let d = members.of(b.role);
            let p = d.material.props();
            let web = matches!(b.role, Role::Diagonal | Role::Vertical);
            let pinned = (web || !continuous) && !overhang(bi);
            Member {
                i: b.i,
                j: b.j,
                e: p.e0_mean,
                g: p.g_mean,
                area: d.section.area(),
                inertia: d.section.i_y(),
                shear_factor: 5.0 / 6.0,
                hinge_i: pinned,
                hinge_j: pinned,
                hinges: vec![],
            }
        })
        .collect();
    // talpa superioară trece continuu peste reazem în streașină
    if t.overhang > 0.0 {
        for chord in [&t.top_left, &t.top_right] {
            if let Some(&b) = chord.get(1) {
                out[b].hinge_i = false;
            }
        }
    }
    if continuous && t.is_roof() {
        // coama și nodurile de la reazeme (talpa inferioară prinsă articulat de talpa superioară)
        for chord in [&t.top_left, &t.top_right] {
            if let Some(&b) = chord.last() {
                out[b].hinge_j = true;
            }
        }
        if let (Some(&f), Some(&l)) = (t.bottom.first(), t.bottom.last()) {
            out[f].hinge_i = true;
            out[l].hinge_j = true;
        }
    }
    Frame {
        nodes,
        members: out,
        supports: vec![
            Support::pinned(t.supports[0]),
            Support::roller(t.supports[1]),
        ],
        segments: 6,
    }
}

/// Talpa ca grindă pe reazeme în noduri (doar pentru transformarea încărcărilor pe bare).
fn chord_beam(t: &TrussLayout, chord: &[usize], slope_deg: f64) -> BeamModel {
    let proj = t.projections(chord);
    let has_overhang = t.overhang > 0.0 && t.is_roof() && chord.first() != t.bottom.first();
    let (cant, spans) = if has_overhang {
        (Some(m(proj[0])), proj[1..].to_vec())
    } else {
        (None, proj)
    };
    BeamModel {
        supports: vec![SupportKind::Pinned; spans.len() + 1],
        spans: spans.into_iter().map(m).collect(),
        cantilever_left: cant,
        cantilever_right: None,
        slope_deg,
        hinges: vec![],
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

pub fn analyze_truss(inp: &TrussInput) -> Result<TrussAnalysis, TrussAnalysisError> {
    let t = layout(&inp.truss).map_err(|e| TrussAnalysisError::Geometry(e.to_string()))?;
    if inp.spacing.is_nan() || inp.spacing <= 0.0 {
        return Err(TrussAnalysisError::Geometry(
            "Distanța dintre ferme trebuie să fie pozitivă".into(),
        ));
    }
    let roof = t.is_roof();

    // ---------------- acțiunile și încărcările pe tălpi ----------------
    let mut actions = inp.actions.clone();
    let g_idx = find_or_add(&mut actions, ActionKind::Permanent, "G");
    let mut top_l = inp.top_loads.clone();
    if inp.roof_dead_load != 0.0 {
        top_l.push(ElementLoad {
            action: g_idx,
            load: LoadSpec::Area {
                value: inp.roof_dead_load,
                direction: LoadDirection::GravityLength,
            },
        });
    }
    let mut bottom = inp.bottom_loads.clone();
    if inp.ceiling_dead_load != 0.0 {
        bottom.push(ElementLoad {
            action: g_idx,
            load: LoadSpec::Area {
                value: inp.ceiling_dead_load,
                direction: LoadDirection::GravityLength,
            },
        });
    }
    for (i, l) in top_l.iter().chain(&bottom).enumerate() {
        if l.action >= actions.len() {
            return Err(AnalysisError::BadAction { load: i }.into());
        }
    }
    let manual_snow = top_l
        .iter()
        .any(|l| matches!(l.load, LoadSpec::Snow { .. }));
    let manual_wind = top_l
        .iter()
        .any(|l| actions[l.action].kind == ActionKind::Wind);
    let top_beam = chord_beam(&t, &t.top_left, t.slope_deg);
    let mut top_r = top_l.clone();
    let mut wind_cases = Vec::new();
    if roof {
        if inp.auto_wind && !manual_wind {
            let (cases, _) = pair_wind_cases(
                inp.wind,
                inp.spacing,
                &top_beam,
                &mut actions,
                &mut top_l,
                &mut top_r,
            )?;
            wind_cases = cases;
        }
        if inp.auto_snow && !manual_snow {
            pair_snow(&mut actions, &mut top_l, &mut top_r);
        }
    } else if inp.auto_snow && !manual_snow {
        let si = find_or_add(&mut actions, ActionKind::Snow, "S");
        top_l.push(ElementLoad {
            action: si,
            load: LoadSpec::Snow {
                alpha_deg: None,
                factor: 1.0,
            },
        });
    }

    let element = |name: &str, member: &MemberDesign, beam: BeamModel, loads: Vec<ElementLoad>| {
        BeamAnalysisInput {
            element: BeamElement {
                name: format!("{} · {name}", inp.name),
                member: member.clone(),
                beam,
                tributary_width: Some(m(inp.spacing)),
                self_weight: false,
                auto_snow: false,
                auto_wind: None,
                loads,
                sls: SlsOptions {
                    category: inp.sls_category,
                    provisional: false,
                    precamber: m(0.0),
                },
            },
            actions: actions.clone(),
            snow: inp.snow,
            wind: inp.wind,
        }
    };
    // (talpa, barele ei, oglindită)
    let mut chords: Vec<(BeamModel, &[usize], bool, Vec<ElementLoad>)> =
        vec![(top_beam.clone(), &t.top_left, false, top_l)];
    if roof {
        chords.push((top_beam.clone(), &t.top_right, true, top_r));
    }
    chords.push((chord_beam(&t, &t.bottom, 0.0), &t.bottom, false, bottom));

    let n_act = actions.len();
    let mut lcs: Vec<LoadCase> = vec![LoadCase::default(); n_act];
    let mut snow = Vec::new();
    for (ci, (beam, bars, mirrored, loads)) in chords.into_iter().enumerate() {
        let role = if ci + 1 == if roof { 3 } else { 2 } {
            Role::BottomChord
        } else {
            Role::TopChord
        };
        let prep = prepare_beam(&element(
            role.label(),
            inp.members.of(role),
            beam.clone(),
            loads,
        ))?;
        if ci == 0 {
            snow = prep.snow.clone();
        }
        for (la, a) in prep.actions.iter().enumerate() {
            let ga = actions
                .iter()
                .position(|x| x.name == a.name)
                .expect("acțiunile elementului vin din lista fermei");
            let lc = beam.load_case(&prep.per_action[la])?;
            for (mi, ld) in lc.member_loads {
                let ld = if mirrored { mirror_load(ld) } else { ld };
                lcs[ga].member_loads.push((bars[mi], ld));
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
    let action_reactions: Vec<[[f64; 2]; 2]> = results
        .iter()
        .map(|r| [0, 1].map(|s| [in_kn(r.reactions[s].fx), in_kn(r.reactions[s].fz)]))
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
            };
            d.bearing = None;
            d
        })
        .collect();
    let combos = combinations::uls_fundamental(&actions);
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
        let mut reactions = [[0.0; 2]; 2];
        for (a, f) in c.factors.iter().enumerate() {
            for s in 0..2 {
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
    let supports = [summary(0), summary(1)];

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
        span: m(t.span),
        category: inp.sls_category,
        provisional: false,
        precamber: mm(0.0),
        inst_limit: None,
    };
    let mut sls_worst: Option<(Vec<CheckResult>, f64, f64)> = None;
    let mut curve = Vec::new();
    for &bi in &t.bottom {
        let x0 = t.nodes[t.bars[bi].i][0];
        for (k, s) in results[0].members[bi].stations.iter().enumerate() {
            let w_inst: Vec<_> = results
                .iter()
                .map(|r| mm((-in_mm(r.members[bi].stations[k].w)).max(0.0)))
                .collect();
            let w_slip: Vec<_> = match &slip_results {
                Some(sr) => sr
                    .iter()
                    .zip(&w_inst)
                    .map(|(r, w0)| {
                        mm(((-in_mm(r.members[bi].stations[k].w)).max(0.0) - in_mm(*w0)).max(0.0))
                    })
                    .collect(),
                None => vec![],
            };
            // plăci de oțel: kdef al lemnului (fără dublare, EC5 2.3.2.2(3) e pentru lemn-lemn)
            let checks = check_deflection_with_slip(&dinp, &actions, &w_inst, &w_slip, 1.0);
            let util = checks.iter().map(|c| c.utilization).fold(0.0, f64::max);
            let x = x0 + in_m(s.x);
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
                report,
            });
        }
    }
    (out, compliance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_common::ServiceClass;
    use wc_loads::snow::{ExposureCondition, ImportanceClass};
    use wc_materials::{RectSection, StrengthClass};
    use wc_truss::{ParallelWeb, RoofWeb};

    fn member(b: f64, h: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(b, h),
            service_class: ServiceClass::SC2,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        }
    }

    fn input(truss: TrussType) -> TrussInput {
        TrussInput {
            name: "F1".into(),
            truss,
            members: TrussMembers {
                top_chord: member(80.0, 180.0),
                bottom_chord: member(80.0, 180.0),
                diagonal: member(80.0, 120.0),
                vertical: member(80.0, 120.0),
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
}
