//! Șarpanta în patru ape (cu două fronturi înclinate) peste șarpanta pe scaune.
//!
//! Model simplificat, fără FEM, cu transmiterea încărcărilor în lanț:
//!
//! - partea din mijloc (căpriori întregi, pane, popi, cosoroabe) = șarpanta pe scaune obișnuită;
//! - apa frontului (panta `end_slope_deg`, implicit aceeași) se calculează ca o șarpantă pe scaune
//!   cu deschiderea 2·d (d = proiecția apei frontului): căpriorul din mijlocul frontului, care
//!   ajunge la capătul coamei, și pana frontului (pana intermediară întoarsă pe front, între
//!   căpriorii de colț);
//! - ciungii (căpriorii scurți) de pe apa lungă și de pe front reazemă jos pe cosoroabă, pe pana
//!   intermediară dacă trec peste ea și sus pe căpriorul de colț; fiecare se calculează ca un
//!   căprior cu lungimea lui, cu aceleași încărcări (învelitoare, zăpadă pe panta apei, vânt pe
//!   zona aleasă, seism);
//! - căpriorul de colț e o grindă înclinată (panta lui, pe diagonala din plan) rezemată în colțul
//!   pereților, în colțul penelor intermediare (pop) și la capătul coamei, încărcată cu reacțiunile
//!   verticale ale ciungilor de pe ambele ape, pe fiecare acțiune, plus greutatea proprie. Pentru
//!   aceste reacțiuni ciungul se ia articulat pe pana intermediară (acoperitor pentru căpriorul de
//!   colț: continuu, cu porțiunea de sus scurtă, capătul lui s-ar ridica).
//!   Componentele orizontale ale reacțiunilor ciungilor se neglijează (la încărcările gravitaționale
//!   cele două ape se echilibrează).

use serde::{Deserialize, Serialize};
use wc_actions::lookup::named_or_add;
use wc_actions::{Action, ActionKind};
use wc_common::units::{in_kn, in_kn_per_m, m};
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{MemberDesign, Stability};
use wc_loads::wind::{RoofZone, WindRoof};
use wc_statics::{BeamModel, LoadDirection, SupportKind};

use crate::beam_analysis::{
    analyze_beam, self_weight_of, BeamAnalysis, BeamAnalysisInput, BeamElement, ElementLoad,
    ElementWind, LoadSpec, SlsOptions,
};
use crate::roof::{
    analyze_purlin_roof, axial_member, first_permanent, geo_err, rafter_model, rafter_stability,
    AxialMember, PostSpec, PurlinResult, PurlinRoofInput, RafterJoint, RoofError,
};

/// Datele suplimentare pentru acoperișul în patru ape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HipRoof {
    /// Lungimea clădirii în lungul coamei, între axele pereților de fronton [m]
    pub length: f64,
    /// Panta apelor de la fronturi [°]; `None` = aceeași cu apele lungi
    #[serde(default)]
    pub end_slope_deg: Option<f64>,
    /// Căpriorul de colț (coama înclinată)
    pub hip: MemberDesign,
}

/// Un ciung (căprior scurt) calculat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JackInfo {
    /// `true` = pe apa frontului, `false` = pe apa lungă
    pub end_face: bool,
    /// Poziția în lungul peretelui, de la colț [m]
    pub pos: f64,
    /// Proiecția ciungului de la cosoroabă la căpriorul de colț [m]
    pub run: f64,
    /// Reazemă și pe pana intermediară
    pub on_purlin: bool,
    pub max_utilization: f64,
}

/// Un reazem al căpriorului de colț, cu forțele verticale caracteristice pe acțiuni.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HipSupport {
    pub name: String,
    /// Abscisa pe proiecția căpriorului de colț, de la colțul pereților [m]
    pub x: f64,
    pub v_per_action: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HipResult {
    /// Înălțimea coamei peste cosoroabe [m]
    pub height: f64,
    /// Proiecția apei frontului (de la peretele de fronton la capătul coamei) [m]
    pub end_run: f64,
    pub end_slope_deg: f64,
    /// Lungimea coamei [m] (0 = acoperiș piramidal)
    pub ridge_length: f64,
    /// Lungimea în plan a căpriorului de colț, de la colțul pereților la capătul coamei [m]
    pub hip_plan_length: f64,
    /// Lungimea reală a căpriorului de colț, cu streașina [m]
    pub hip_true_length: f64,
    pub hip_slope_deg: f64,
    /// Unghiul căpriorului de colț în plan față de peretele lung [°]
    pub hip_plan_angle_deg: f64,
    /// Lungimea penei intermediare pe apa lungă, între căpriorii de colț [m]
    pub purlin_length_long: Option<f64>,
    /// Lungimea penei intermediare pe front, între căpriorii de colț [m]
    pub purlin_length_end: Option<f64>,
    pub hip: BeamAnalysis,
    pub hip_supports: Vec<HipSupport>,
    /// Popul din colțul penelor intermediare (doar reacțiunea căpriorului de colț)
    pub purlin_corner_post: Option<AxialMember>,
    /// Popul de la capătul coamei (căpriorii de colț care se întâlnesc acolo)
    pub ridge_end_post: AxialMember,
    /// Cel mai solicitat ciung
    pub jack: Option<BeamAnalysis>,
    pub jack_label: String,
    pub jacks: Vec<JackInfo>,
    /// Căpriorul din mijlocul frontului (până la capătul coamei)
    pub end_rafter: BeamAnalysis,
    /// Pana intermediară de pe front
    pub end_purlin: Option<PurlinResult>,
    pub max_utilization: f64,
}

/// Geometria în plan a acoperișului în patru ape.
pub(crate) struct Plan {
    pub half: f64,
    pub tan: f64,
    pub height: f64,
    pub end_run: f64,
    pub ridge_length: f64,
    pub hip_plan: f64,
    pub hip_slope: f64,
}

fn plan(inp: &PurlinRoofInput, h: &HipRoof) -> Result<Plan, RoofError> {
    let g = &inp.geometry;
    let half = g.half();
    let alpha_e = h.end_slope_deg.unwrap_or(g.slope_deg);
    if !(5.0..80.0).contains(&g.slope_deg) || !(5.0..80.0).contains(&alpha_e) {
        return Err(geo_err(
            "la acoperișul în patru ape pantele trebuie să fie între 5° și 80°",
        ));
    }
    let tan = g.tan();
    let tan_e = alpha_e.to_radians().tan();
    let height = half * tan;
    let end_run = height / tan_e;
    let ridge_length = h.length - 2.0 * end_run;
    if ridge_length < -1e-6 {
        return Err(geo_err(&format!(
            "clădirea e prea scurtă pentru pantele date: fronturile au nevoie de 2 × {:.2} m, lungimea e {:.2} m (mărește panta fronturilor sau lungimea)",
            end_run, h.length
        )));
    }
    let hip_plan = half.hypot(end_run);
    Ok(Plan {
        half,
        tan,
        height,
        end_run,
        ridge_length: ridge_length.max(0.0),
        hip_plan,
        hip_slope: (height / hip_plan).atan().to_degrees(),
    })
}

/// Intrarea echivalentă pentru apa frontului: o șarpantă pe scaune cu deschiderea 2·d, cu pană de
/// coamă (capătul coamei / căpriorii de colț), pana intermediară la aceeași cotă, între căpriorii
/// de colț, pe popi la cel mult distanța dintre scaune.
fn end_input(inp: &PurlinRoofInput, h: &HipRoof, p: &Plan) -> PurlinRoofInput {
    let g = &inp.geometry;
    let mut e = inp.clone();
    e.hip = None;
    e.valley = None;
    e.outline = None;
    e.panel = None;
    e.collar_wall = None;
    e.hipped_wind = Some(crate::roof::HippedFace {
        other_slope_deg: g.slope_deg,
        near_hip: false,
    });
    let eg = &mut e.geometry;
    eg.span = 2.0 * p.end_run;
    eg.slope_deg = h.end_slope_deg.unwrap_or(g.slope_deg);
    eg.purlin_x = g.purlin_x.map(|px| px * p.end_run / p.half);
    eg.ridge_purlin = true;
    eg.ridge_hinge = false;
    eg.collar = false;
    eg.collar_height = None;
    eg.collar2_height = None;
    let same = (p.end_run - p.half).abs() < 1e-6;
    if !(same && g.ridge_purlin) {
        eg.rafter_joint = RafterJoint::Continuous;
    }
    eg.brace_offset = None;
    eg.ridge_post_on_collar = false;
    eg.eave_snow = g.eave_snow;
    let len = g.purlin_x.map_or(1.0, |px| (2.0 * (p.half - px)).max(0.2));
    let bays = (len / g.frame_spacing.max(0.5)).ceil().max(1.0) as usize;
    eg.posts = Some(
        (0..=bays)
            .map(|i| PostSpec {
                x: len * i as f64 / bays as f64,
                brace_left: false,
                brace_right: false,
            })
            .collect(),
    );
    eg.purlin_length = Some(len);
    eg.rafter_offset = (len / 2.0) % g.rafter_spacing;
    e
}

/// Acțiunile proiectului, cu o acțiune permanentă (pentru învelitoare) dacă lipsește.
pub(crate) fn base_actions(inp: &PurlinRoofInput) -> (Vec<Action>, usize) {
    let mut actions = inp.actions.clone();
    let g_idx = match first_permanent(&actions) {
        Some(i) => i,
        None => {
            actions.push(Action::new("G", ActionKind::Permanent));
            actions.len() - 1
        }
    };
    (actions, g_idx)
}

/// Calculul unui ciung cu proiecția `run` pe o apă cu panta `slope`.
/// `overhang` = streașina de la capătul de jos (`None` = cea a șarpantei); ciungii de dolie încep
/// pe căpriorul de dolie, fără streașină. `drift` = zăpada aglomerată de la capătul de jos (la
/// ciungii de dolie). Întoarce și indexul reazemului de sus.
#[allow(clippy::too_many_arguments)]
pub(crate) fn jack_analysis(
    inp: &PurlinRoofInput,
    slope: f64,
    purlin_x: Option<f64>,
    run: f64,
    label: &str,
    hinge_at_purlin: bool,
    overhang: Option<f64>,
    drift: Option<crate::beam_analysis::ElementSnowDrift>,
) -> Result<(BeamAnalysis, usize, bool), RoofError> {
    let mut g = inp.geometry.clone();
    g.span = 2.0 * run;
    if let Some(o) = overhang {
        g.overhang = o;
    }
    g.slope_deg = slope;
    let on_purlin = purlin_x.is_some_and(|px| px < run - 0.1);
    g.purlin_x = purlin_x.filter(|_| on_purlin);
    g.ridge_purlin = true;
    g.ridge_hinge = false;
    g.collar = false;
    g.collar_height = None;
    g.collar2_height = None;
    g.rafter_joint = if hinge_at_purlin && on_purlin {
        RafterJoint::OverPurlin
    } else {
        RafterJoint::Continuous
    };
    let (beam, _, ridge_idx) = rafter_model(&g)?;
    let top = ridge_idx.expect("ciungul reazemă pe căpriorul de colț");
    let (actions, g_idx) = base_actions(inp);
    let mut loads: Vec<ElementLoad> = inp
        .rafter_loads
        .iter()
        .filter(|l| {
            matches!(
                l.load,
                LoadSpec::Area { .. } | LoadSpec::Line { .. } | LoadSpec::Snow { .. }
            )
        })
        .copied()
        .collect();
    if inp.dead_load != 0.0 {
        loads.push(ElementLoad {
            action: g_idx,
            load: LoadSpec::Area {
                value: inp.dead_load,
                direction: LoadDirection::GravityLength,
            },
        });
    }
    let wind_on = inp.wind.is_some() && (inp.wind_zone.is_some() || inp.wind_all_zones);
    let mut actions = actions;
    // înfășurătoarea pe zone: pozițiile ciungului (în patru ape și fâșia L de lângă muchie)
    let envelope = wind_on && inp.wind_all_zones;
    if envelope {
        let mut ji = inp.clone();
        ji.geometry = g.clone();
        if let Some(h) = &mut ji.hipped_wind {
            h.near_hip = true;
        }
        crate::roof::rafter_wind_cases(&ji, &beam, &mut actions, &mut loads)?;
    }
    let mut member = inp.members.rafter.clone();
    member.stability = rafter_stability(&g, &beam, member.stability);
    let el = BeamElement {
        wall_wind: None,
        snow_drift: drift.filter(|_| inp.auto_snow && inp.snow.is_some()),
        fire: inp.fire,
        name: format!("{} · {label}", inp.name),
        member,
        beam,
        tributary_width: Some(m(g.rafter_spacing)),
        self_weight: true,
        auto_snow: inp.auto_snow,
        auto_wind: (wind_on && !envelope).then(|| ElementWind {
            theta90: false,
            roof: WindRoof::Duopitch,
            zone: inp.wind_zone.unwrap_or(RoofZone::H),
            area: None,
        }),
        auto_seismic: inp.seismic.is_some(),
        loads,
        sls: SlsOptions {
            category: DeflectionCategory::RaftersAndPurlins,
            provisional: false,
            precamber: m(0.0),
        },
        panel: None,
        deck: None,
    };
    let a = analyze_beam(&BeamAnalysisInput {
        element: el,
        actions,
        snow: inp.snow,
        wind: inp.wind,
        seismic: inp.seismic,
    })?;
    Ok((a, top, on_purlin))
}

/// Indexul reazemului de sus (pe căpriorul de colț) al unui ciung = ultimul reazem.
fn jack_top(a: &BeamAnalysis) -> usize {
    a.support_x.len() - 1
}

/// Un căprior de colț cu ciungii lui de pe cele două ape (apa lungă: proiecția `p.half`, latura
/// până la colțul coamei `p.end_run`; frontul invers), rezemat în colț, în colțul penelor și sus.
pub(crate) struct HipLine {
    pub hip: BeamAnalysis,
    pub hip_supports: Vec<HipSupport>,
    pub purlin_corner_post: Option<AxialMember>,
    pub ridge_end_post: AxialMember,
    /// La o muchie din interiorul acoperișului: popul de sub capătul de jos
    pub bottom_post: Option<AxialMember>,
    pub jack: Option<BeamAnalysis>,
    pub jack_label: String,
    pub jacks: Vec<JackInfo>,
    pub hip_over: f64,
    pub cos_b: f64,
}

pub(crate) fn hip_line(
    inp: &PurlinRoofInput,
    hip_member: &MemberDesign,
    p: &Plan,
    alpha_e: f64,
    top_name: &str,
    top_count: f64,
    from: f64,
) -> Result<HipLine, RoofError> {
    // `from` > 0: muchia începe din interiorul acoperișului, la fracțiunea `from` din căpriorul de
    // colț prelungit până la colțul (virtual) al pereților; ciungii se iau doar pe porțiunea reală,
    // lungi până la pereți (acoperitor: în realitate unii pornesc dintr-o dolie)
    let from = from.clamp(0.0, 0.95);
    let g = &inp.geometry;
    let s = g.rafter_spacing;
    let px = g.purlin_x;
    let px_e = px.map(|x| x * p.end_run / p.half);
    // ---------------- Ciungii ----------------
    // poziția pe căpriorul de colț (proiecție, de la colț) = t · L_colț
    let mut jacks = Vec::new();
    let mut best: Option<(f64, BeamAnalysis, String)> = None;
    let mut hip_actions: Vec<Action> = Vec::new();
    let mut hip_loads: Vec<ElementLoad> = Vec::new();
    let over = if from > 0.0 {
        0.0
    } else {
        g.overhang.max(0.0) / p.half
    };
    let hip_over = over * p.hip_plan;
    let x0 = from * p.hip_plan;
    let faces: [(bool, f64, f64, Option<f64>, f64); 2] = [
        // (front, lungimea laturii până la colțul coamei, panta, pana, proiecția apei)
        (false, p.end_run, g.slope_deg, px, p.half),
        (true, p.half, alpha_e, px_e, p.end_run),
    ];
    for (end_face, side, slope, purlin, depth) in faces {
        let mut k = 1;
        loop {
            let pos = k as f64 * s;
            k += 1;
            if pos >= side - 1e-6 {
                break;
            }
            let t = pos / side;
            let run = t * depth;
            if run < 0.15 || t <= from + 1e-9 {
                continue;
            }
            let label = format!(
                "ciung {} la {:.2} m de colț",
                if end_face { "front" } else { "apa lungă" },
                pos
            );
            let (a, _, on_purlin) =
                jack_analysis(inp, slope, purlin, run, &label, false, None, None)?;
            // încărcarea pe căpriorul de colț: ciungul articulat pe pană (porțiunea de sus simplu
            // rezemată). Continuu, cu porțiunea de sus scurtă, capătul lui s-ar ridica și ar
            // descărca, nesigur, căpriorul de colț.
            let (ah, top, _) = if on_purlin {
                jack_analysis(inp, slope, purlin, run, &label, true, None, None)?
            } else {
                (a.clone(), jack_top(&a), on_purlin)
            };
            for (ai, act) in ah.actions.iter().enumerate() {
                let v = in_kn(ah.action_reactions[ai][top].fz);
                if v.abs() < 1e-12 {
                    continue;
                }
                let idx = named_or_add(&mut hip_actions, act);
                hip_loads.push(ElementLoad {
                    action: idx,
                    load: LoadSpec::Point {
                        value: v,
                        x: hip_over + t * p.hip_plan - x0,
                        direction: LoadDirection::GravityLength,
                    },
                });
            }
            jacks.push(JackInfo {
                end_face,
                pos,
                run,
                on_purlin,
                max_utilization: a.max_utilization,
            });
            if best.as_ref().is_none_or(|b| a.max_utilization > b.0) {
                best = Some((a.max_utilization, a, label));
            }
        }
    }

    // ---------------- Căpriorul de colț ----------------
    let mut xs = vec![0.0];
    let purlin_t = px.map(|x| x / p.half).filter(|t| *t > from + 0.02);
    if let Some(t) = purlin_t {
        xs.push(t * p.hip_plan - x0);
    }
    xs.push(p.hip_plan - x0);
    let spans: Vec<_> = xs.windows(2).map(|w| m(w[1] - w[0])).collect();
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, xs.len() - 1));
    let beam = BeamModel {
        spans,
        supports,
        cantilever_left: (hip_over > 1e-9).then(|| m(hip_over)),
        cantilever_right: None,
        slope_deg: p.hip_slope,
        hinges: vec![],
    };
    let cos_b = p.hip_slope.to_radians().cos();
    let longest = xs.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max) / cos_b;
    // ciungii se prind din ambele părți: din plan, căpriorul de colț e ținut la pasul lor
    let pitch = (s * p.hip_plan / p.end_run.max(p.half)) / cos_b;
    let mut member = hip_member.clone();
    let user = member.stability;
    member.stability = Stability {
        l_ef_y: user.l_ef_y.or(Some(m(longest))),
        l_ef_z: user.l_ef_z.or(Some(m(pitch))),
        l_ef_ltb: user.l_ef_ltb.or(Some(m(longest))),
        ..user
    };
    if first_permanent(&hip_actions).is_none() {
        let (a, _) = base_actions(inp);
        if let Some(gp) = first_permanent(&a) {
            hip_actions.push(a[gp].clone());
        }
    }
    let hip = analyze_beam(&BeamAnalysisInput {
        element: BeamElement {
            wall_wind: None,
            snow_drift: None,
            fire: inp.fire,
            name: format!("{} · căprior de colț", inp.name),
            member,
            beam,
            tributary_width: None,
            self_weight: true,
            auto_snow: false,
            auto_wind: None,
            auto_seismic: false,
            loads: hip_loads,
            sls: SlsOptions {
                category: DeflectionCategory::RaftersAndPurlins,
                provisional: false,
                precamber: m(0.0),
            },
            panel: None,
            deck: None,
        },
        actions: hip_actions,
        snow: None,
        wind: None,
        seismic: None,
    })?;
    let react = |k: usize| -> Vec<f64> {
        hip.action_reactions
            .iter()
            .map(|r| in_kn(r[k].fz))
            .collect()
    };
    let mut hip_supports = vec![HipSupport {
        name: if from > 0.0 {
            "Capătul de jos (nod în interiorul acoperișului)".into()
        } else {
            "Colțul pereților (cosoroabe)".into()
        },
        x: 0.0,
        v_per_action: react(0),
    }];
    if purlin_t.is_some() {
        hip_supports.push(HipSupport {
            name: "Colțul penelor intermediare".into(),
            x: xs[1],
            v_per_action: react(1),
        });
    }
    let last = xs.len() - 1;
    hip_supports.push(HipSupport {
        name: "Capătul coamei".into(),
        x: p.hip_plan - x0,
        v_per_action: react(last),
    });

    // popi: compresiune centrică din reacțiunea căpriorului de colț (+ greutatea popului)
    let post_sw = in_kn_per_m(self_weight_of(&inp.members.post));
    let perm = first_permanent(&hip.actions);
    let post = |name: &str, k: usize, count: f64, height: f64| {
        let mut n: Vec<f64> = react(k).iter().map(|v| -v * count).collect();
        if let Some(pi) = perm {
            n[pi] -= post_sw * height;
        }
        let mut am = axial_member(
            name.into(),
            &inp.members.post,
            height,
            &hip.actions,
            n,
            crate::roof::fire_all_around(inp),
        );
        am.x = xs[k];
        am
    };
    let bottom_post = (from > 0.0).then(|| {
        post(
            "Pop la capătul de jos al muchiei (până la planșeu)",
            0,
            1.0,
            (from * p.height).max(0.1),
        )
    });
    let purlin_corner_post = purlin_t.and(px).map(|x| {
        let height = g.post_height_purlin.unwrap_or(x * p.tan).max(0.1);
        post(
            "Pop în colțul penelor intermediare (din căpriorul de colț)",
            1,
            1.0,
            height,
        )
    });
    let ridge_end_post = post(
        top_name,
        last,
        top_count,
        g.post_height_ridge.unwrap_or(p.height).max(0.1),
    );

    let (jack, jack_label) = match best {
        Some((_, a, l)) => (Some(a), l),
        None => (None, String::new()),
    };
    Ok(HipLine {
        hip,
        hip_supports,
        purlin_corner_post,
        ridge_end_post,
        bottom_post,
        jack,
        jack_label,
        jacks,
        hip_over,
        cos_b,
    })
}

pub fn analyze_hip(inp: &PurlinRoofInput, h: &HipRoof) -> Result<HipResult, RoofError> {
    if inp.panel.is_some() {
        return Err(geo_err(
            "acoperișul în patru ape nu se poate face din panouri PAECO",
        ));
    }
    let g = &inp.geometry;
    let p = plan(inp, h)?;
    // pana intermediară: proiecția de la cosoroabă pe apa lungă și pe front (aceeași cotă)
    let px = g.purlin_x;
    let px_e = px.map(|x| x * p.end_run / p.half);
    let alpha_e = h.end_slope_deg.unwrap_or(g.slope_deg);

    // ---------------- Apa frontului ----------------
    let end = analyze_purlin_roof(&end_input(inp, h, &p))?;
    let end_purlin = end
        .purlins
        .into_iter()
        .find(|pr| pr.name.starts_with("Pană intermediară"))
        .map(|mut pr| {
            pr.name = "Pană intermediară front".into();
            for a in pr.posts.iter_mut().chain(pr.braces.iter_mut()) {
                a.name = a
                    .name
                    .replace("pană intermediară", "pană intermediară front");
            }
            pr
        });

    let pyramid = p.ridge_length < 1e-3;
    let HipLine {
        hip,
        hip_supports,
        purlin_corner_post,
        ridge_end_post,
        jack,
        jack_label,
        jacks,
        hip_over,
        cos_b,
        ..
    } = hip_line(
        inp,
        &h.hip,
        &p,
        alpha_e,
        if pyramid {
            "Pop la vârf (din cei 4 căpriori de colț)"
        } else {
            "Pop la capătul coamei (din cei 2 căpriori de colț)"
        },
        if pyramid { 4.0 } else { 2.0 },
        0.0,
    )?;
    let max_utilization = [
        hip.max_utilization,
        ridge_end_post.max_utilization,
        end.rafter.max_utilization,
    ]
    .into_iter()
    .chain(purlin_corner_post.iter().map(|a| a.max_utilization))
    .chain(jack.iter().map(|a| a.max_utilization))
    .chain(end_purlin.iter().flat_map(|pr| {
        std::iter::once(pr.analysis.max_utilization)
            .chain(pr.posts.iter().map(|a| a.max_utilization))
            .chain(
                pr.posts
                    .iter()
                    .filter_map(|a| a.sill.as_ref().map(|s| s.max_utilization)),
            )
    }))
    .fold(0.0, f64::max);
    Ok(HipResult {
        height: p.height,
        end_run: p.end_run,
        end_slope_deg: alpha_e,
        ridge_length: p.ridge_length,
        hip_plan_length: p.hip_plan,
        hip_true_length: (p.hip_plan + hip_over) / cos_b,
        hip_slope_deg: p.hip_slope,
        hip_plan_angle_deg: p.half.atan2(p.end_run).to_degrees(),
        purlin_length_long: px_e.map(|x| (h.length - 2.0 * x).max(0.0)),
        purlin_length_end: px.map(|x| (2.0 * (p.half - x)).max(0.0)),
        hip,
        hip_supports,
        purlin_corner_post,
        ridge_end_post,
        jack,
        jack_label,
        jacks,
        end_rafter: end.rafter,
        end_purlin,
        max_utilization,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roof::tests::{geom, input};
    use wc_common::ServiceClass;
    use wc_materials::{RectSection, StrengthClass};

    fn hip_member() -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(120.0, 220.0),
            service_class: ServiceClass::SC2,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        }
    }

    fn hip_input(length: f64, end_slope: Option<f64>, purlin: bool) -> PurlinRoofInput {
        let mut g = geom();
        g.slope_deg = 35.0;
        g.overhang = 0.5;
        g.rafter_spacing = 0.9;
        g.purlin_x = purlin.then_some(2.0);
        g.post_height_ridge = None;
        let mut inp = input(g);
        inp.hip = Some(HipRoof {
            length,
            end_slope_deg: end_slope,
            hip: hip_member(),
        });
        inp
    }

    #[test]
    fn plan_geometry_equal_slopes() {
        let inp = hip_input(12.0, None, true);
        let a = crate::roof::analyze_purlin_roof(&inp).unwrap();
        let h = a.hip.expect("rezultatul 4 ape");
        let half = 4.0;
        let height = half * 35f64.to_radians().tan();
        assert!((h.height - height).abs() < 1e-9);
        assert!((h.end_run - half).abs() < 1e-9);
        assert!((h.ridge_length - 4.0).abs() < 1e-9);
        assert!((h.hip_plan_length - half * 2f64.sqrt()).abs() < 1e-9);
        assert!((h.hip_plan_angle_deg - 45.0).abs() < 1e-9);
        let beta = (height / (half * 2f64.sqrt())).atan().to_degrees();
        assert!((h.hip_slope_deg - beta).abs() < 1e-9);
        // pana intermediară: pe apa lungă 12 − 2·2 = 8 m, pe front 8 − 2·2 = 4 m
        assert!((h.purlin_length_long.unwrap() - 8.0).abs() < 1e-9);
        assert!((h.purlin_length_end.unwrap() - 4.0).abs() < 1e-9);
        // ciungi la 0,9 m pe fiecare latură, până la 4 m: 4 pe apa lungă + 4 pe front
        assert_eq!(h.jacks.len(), 8);
        assert!(h.end_purlin.is_some());
        assert_eq!(h.hip_supports.len(), 3);
        assert!(h.purlin_corner_post.is_some());
    }

    #[test]
    fn hip_carries_the_jacks() {
        // fără pană intermediară: ciungii reazemă doar pe cosoroabă și pe căpriorul de colț
        let inp = hip_input(12.0, None, false);
        let a = crate::roof::analyze_purlin_roof(&inp).unwrap();
        let h = a.hip.unwrap();
        let gi = h
            .hip
            .actions
            .iter()
            .position(|x| x.kind == ActionKind::Permanent)
            .unwrap();
        let total: f64 = h.hip_supports.iter().map(|s| s.v_per_action[gi]).sum();
        // aproximativ: jumătate din aria triunghiulară de pe ambele ape (fără streașină),
        // 0,5 kN/m² pe pantă, plus greutatea proprie a căpriorului de colț și a ciungilor
        let cos = 35f64.to_radians().cos();
        let area = 2.0 * 0.5 * 4.0 * 4.0 / cos; // două triunghiuri, pe pantă
        let half_dead = 0.5 * 0.5 * area;
        assert!(total > half_dead, "total = {total}, minim {half_dead}");
        assert!(total < 3.0 * half_dead, "total = {total}");
        // momentul în căpriorul de colț e mai mare decât într-un ciung
        assert!(h.hip.max_utilization > 0.0);
        assert!(h.ridge_end_post.max_utilization > 0.0);
    }

    #[test]
    fn steeper_ends_and_pyramid() {
        // fronturi mai abrupte: proiecția frontului = h / tan(αf)
        let inp = hip_input(10.0, Some(50.0), true);
        let h = crate::roof::analyze_purlin_roof(&inp).unwrap().hip.unwrap();
        let height = 4.0 * 35f64.to_radians().tan();
        let d = height / 50f64.to_radians().tan();
        assert!((h.end_run - d).abs() < 1e-9);
        assert!((h.ridge_length - (10.0 - 2.0 * d)).abs() < 1e-9);
        assert!(h.hip_plan_angle_deg > 45.0);
        // acoperiș piramidal (lungimea = lățimea)
        let p = crate::roof::analyze_purlin_roof(&hip_input(8.0, None, false))
            .unwrap()
            .hip
            .unwrap();
        assert!(p.ridge_length < 1e-9);
        assert!(p.ridge_end_post.name.contains("4"));
        // prea scurt
        assert!(crate::roof::analyze_purlin_roof(&hip_input(6.0, None, false)).is_err());
    }

    #[test]
    fn hipped_wind_zones() {
        use wc_actions::{Action, ActionKind};
        use wc_loads::wind::{Building, WindSite};
        use wc_loads::{ImportanceClass, TerrainCategory};
        let mut inp = hip_input(12.0, Some(45.0), true);
        inp.wind = Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 6.0,
            importance: ImportanceClass::II,
            internal_pressure: true,
            building: Some(Building {
                length: 12.0,
                width: 9.0,
            }),
        });
        inp.actions = vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("W+", ActionKind::Wind).in_group("vânt"),
            Action::new("W−", ActionKind::Wind).in_group("vânt"),
        ];
        inp.wind_all_zones = true;
        let a = crate::roof::analyze_purlin_roof(&inp).unwrap();
        // apa lungă: F/G (+H) din vânt, I + K sub vânt, M, N laterale (cu panta frontului)
        let codes: Vec<&str> = a.rafter_wind.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes, ["0°/F", "0°/G", "0°/IK", "90°/M", "90°/N"]);
        let k = &a.rafter_wind[4].strips[0];
        // N la 45° (panta frontului): −0,2, nu valoarea de la 35° (−0,27)
        assert!(
            (k.wind.cpe.cpe_neg - -0.2).abs() < 1e-9,
            "{}",
            k.wind.cpe.cpe_neg
        );
        // ciungii au și zona L, pe lângă cele de mai sus
        let h = a.hip.unwrap();
        let jack = h.jack.expect("ciung");
        assert!(jack.actions.iter().any(|x| x.name.contains("90°/L")));
        assert!(jack.actions.iter().any(|x| x.name.contains("0°/J")));
        assert!(h.hip.actions.iter().any(|x| x.name.contains("90°/L")));
    }
}
