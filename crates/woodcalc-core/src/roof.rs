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

use wc_actions::{Action, ActionKind};
use wc_common::units::{in_kn, in_kn_per_m, in_mm, m};
use wc_ec5::sls::DeflectionCategory;
use wc_loads::wind::WindRoof;
use wc_statics::{BeamModel, LoadDirection, SupportKind};

use crate::beam_analysis::{
    analyze_beam, self_weight_of, BeamAnalysis, BeamAnalysisInput, BeamElement, ElementLoad,
    ElementWind, LoadSpec, SlsOptions,
};
use crate::joints::sill::check_post_on_sill;
use crate::roof::purlin_lateral::apply_lateral;
use crate::roof::wall_plate::{check_wall_plate, WallPlateResult};

mod model;
mod post_line;
mod ridge_collar;
mod types;
mod wind;
pub use model::*;
pub use post_line::*;
pub use ridge_collar::*;
pub use types::*;
pub use wind::*;
#[cfg(test)]
pub(crate) mod tests;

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

/// Intrarea echivalentă pentru o față a panoului.
fn panel_face_input(inp: &PurlinRoofInput, p: &RoofPanel) -> PurlinRoofInput {
    let mut f = inp.clone();
    f.panel = None;
    f.geometry.rafter_spacing = inp.geometry.rafter_spacing / 2.0;
    let r = &inp.members.rafter;
    f.members.rafter.section = r.section.widened(p.per_face.max(1) as f64);
    f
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
