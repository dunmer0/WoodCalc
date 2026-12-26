//! Dolia: o aripă (acoperiș în L sau T) care intră perpendicular în acoperișul principal, cu
//! aceeași pantă, deci dolia e la 45° în plan (regula de desen a acoperișurilor cu pante egale).
//!
//! Model simplificat, fără FEM, ca la căpriorii de colț:
//! - ciungii de dolie de pe apa aripii și de pe apa principală reazemă jos pe căpriorul de dolie,
//!   pe pana intermediară dacă trec peste ea și sus pe pana de coamă (a aripii, respectiv a
//!   acoperișului principal); fiecare se calculează cu lungimea lui și cu aceleași încărcări ca
//!   un căprior;
//! - căpriorul de dolie e o grindă înclinată rezemată în colțul interior al pereților, în colțul
//!   penelor intermediare (dacă pana aripii ajunge acolo) și sus, la capătul coamei aripii; e
//!   încărcat cu reacțiunile de jos ale ciungilor de pe ambele ape, pe fiecare acțiune (ciungul
//!   articulat pe pană, acoperitor pentru dolie), plus greutatea proprie.

use serde::{Deserialize, Serialize};
use wc_actions::lookup::named_or_add;
use wc_common::units::{in_kn, in_kn_per_m, m};
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{MemberDesign, Stability};
use wc_statics::{BeamModel, LoadDirection, SupportKind};

use crate::beam_analysis::{
    analyze_beam, self_weight_of, BeamAnalysis, BeamAnalysisInput, BeamElement, DriftCause,
    ElementLoad, ElementSnowDrift, LoadSpec, SlsOptions,
};
use crate::roof::hip::{base_actions, jack_analysis, HipSupport, JackInfo};
use crate::roof::{
    axial_member, first_permanent, geo_err, AxialMember, PurlinRoofInput, RoofError,
};

/// Aripa care formează dolia.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValleyRoof {
    /// Deschiderea aripii, între axele pereților ei [m]; cel mult deschiderea acoperișului principal
    pub wing_span: f64,
    /// Numărul de dolii (1 = acoperiș în L, 2 = în T); toate sunt la fel
    #[serde(default = "wc_common::defaults::one_usize")]
    pub valleys: usize,
    /// Căpriorul de dolie
    pub valley: MemberDesign,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValleyResult {
    /// Înălțimea coamei aripii peste cosoroabe [m]
    pub wing_height: f64,
    /// Lungimea în plan a căpriorului de dolie [m]
    pub plan_length: f64,
    /// Lungimea reală [m]
    pub true_length: f64,
    pub slope_deg: f64,
    pub valleys: usize,
    pub valley: BeamAnalysis,
    pub supports: Vec<HipSupport>,
    /// Popul din colțul penelor intermediare (doar reacțiunea căpriorului de dolie)
    pub purlin_corner_post: Option<AxialMember>,
    /// Popul de la capătul de sus al doliei
    pub top_post: AxialMember,
    /// La o dolie din interiorul acoperișului: popul de sub capătul de jos
    #[serde(default)]
    pub bottom_post: Option<AxialMember>,
    /// Cel mai solicitat ciung de dolie
    pub jack: Option<BeamAnalysis>,
    pub jack_label: String,
    /// `end_face` = pe apa aripii; `pos` = de la colțul interior; `run` = de la dolie la coamă
    pub jacks: Vec<JackInfo>,
    pub max_utilization: f64,
}

pub fn analyze_valley(inp: &PurlinRoofInput, v: &ValleyRoof) -> Result<ValleyResult, RoofError> {
    if inp.panel.is_some() {
        return Err(geo_err("dolia nu se poate face la panouri PAECO"));
    }
    let g = &inp.geometry;
    let half = g.half();
    let bw = v.wing_span;
    if bw <= 0.5 || bw > g.span + 1e-6 {
        return Err(geo_err(
            "deschiderea aripii trebuie să fie pozitivă și cel mult cât deschiderea acoperișului",
        ));
    }
    if !(5.0..80.0).contains(&g.slope_deg) {
        return Err(geo_err("la dolie panta trebuie să fie între 5° și 80°"));
    }
    let hw = bw / 2.0;
    valley_line(inp, &v.valley, hw, hw, half, v.valleys)
}

/// O dolie la 45° care urcă până la distanța `hw` de pereți; ciungii de pe o apă urcă până la
/// `ridge_wing`, cei de pe cealaltă până la `ridge_main` (proiecțiile, de la cosoroabă).
pub(crate) fn valley_line(
    inp: &PurlinRoofInput,
    valley_member: &MemberDesign,
    hw: f64,
    ridge_wing: f64,
    ridge_main: f64,
    valleys: usize,
) -> Result<ValleyResult, RoofError> {
    let a = inp.geometry.slope_deg;
    let vg = ValleyGeom {
        e: [hw, hw],
        depth: [ridge_wing, ridge_main],
        slope: [a, a],
        plan: hw * 2f64.sqrt(),
        height: hw * inp.geometry.tan(),
        from: 0.0,
    };
    valley_line_g(inp, valley_member, &vg, valleys)
}

/// Geometria unei dolii la un colț intrând drept: apa 0 = aripa, apa 1 = apa principală.
pub(crate) struct ValleyGeom {
    /// Distanța capătului de sus al doliei de peretele fiecărei ape [m]
    pub e: [f64; 2],
    /// Proiecția fiecărei ape până la coama ei, de la cosoroabă [m]
    pub depth: [f64; 2],
    pub slope: [f64; 2],
    /// Lungimea doliei în plan și cota capătului de sus [m]
    pub plan: f64,
    pub height: f64,
    /// Fracțiunea de la care începe dolia reală (0 = din colțul pereților; > 0 = muchie din
    /// interiorul acoperișului, prelungită în calcul până la un colț virtual)
    pub from: f64,
}

/// Dolia cu ciungii ei, pe apele cu pante (eventual) diferite.
pub(crate) fn valley_line_g(
    inp: &PurlinRoofInput,
    valley_member: &MemberDesign,
    vg: &ValleyGeom,
    valleys: usize,
) -> Result<ValleyResult, RoofError> {
    let g = &inp.geometry;
    let from = vg.from.clamp(0.0, 0.95);
    let plan = vg.plan;
    let height = vg.height;
    let slope = (height / plan).atan().to_degrees();
    let s = g.rafter_spacing;
    // cota penei intermediare (aceeași pe toate apele)
    let pz = g.purlin_x.map(|px| px * g.tan());
    let x0 = from * plan;

    // ---------------- Ciungii de dolie ----------------
    let mut jacks = Vec::new();
    let mut best: Option<(f64, BeamAnalysis, String)> = None;
    let mut actions = Vec::new();
    let mut loads = Vec::new();
    for f in 0..2 {
        let wing = f == 0;
        let other = vg.e[1 - f];
        let tan_f = vg.slope[f].to_radians().tan();
        let mut k = 1;
        loop {
            let u = k as f64 * s;
            k += 1;
            if u >= other - 1e-6 {
                break;
            }
            let t = u / other;
            if t <= from + 1e-9 {
                continue;
            }
            let at = t * vg.e[f];
            let run = vg.depth[f] - at;
            if run < 0.15 {
                continue;
            }
            // pana, la aceeași cotă, dacă încape sub coama apei
            let purlin = pz
                .map(|z| z / tan_f)
                .filter(|px| *px < vg.depth[f] - 0.1)
                .map(|px| px - at)
                .filter(|x| *x > 0.0);
            let label = format!(
                "ciung de dolie {} la {:.2} m de colț",
                if wing { "aripă" } else { "apa principală" },
                u
            );
            // zăpada aglomerată în dolie (CR 1-1-3 5.3): μ2 la dolie, pentru media pantelor
            // celor două ape, scăzând până la μ1 la coamă; ipoteză de zăpadă separată
            let drift = Some(ElementSnowDrift {
                cause: DriftCause::Valley {
                    other_slope_deg: Some(vg.slope[1 - f]),
                },
                at_end: false,
            });
            let (a, _, on_purlin) = jack_analysis(
                inp,
                vg.slope[f],
                purlin,
                run,
                &label,
                false,
                Some(0.0),
                drift,
            )?;
            let ah = if on_purlin {
                jack_analysis(
                    inp,
                    vg.slope[f],
                    purlin,
                    run,
                    &label,
                    true,
                    Some(0.0),
                    drift,
                )?
                .0
            } else {
                a.clone()
            };
            for (ai, act) in ah.actions.iter().enumerate() {
                let r = in_kn(ah.action_reactions[ai][0].fz);
                if r.abs() < 1e-12 {
                    continue;
                }
                let idx = named_or_add(&mut actions, act);
                loads.push(ElementLoad {
                    action: idx,
                    load: LoadSpec::Point {
                        value: r,
                        x: t * plan - x0,
                        direction: LoadDirection::GravityLength,
                    },
                });
            }
            jacks.push(JackInfo {
                end_face: wing,
                pos: u,
                run,
                on_purlin,
                max_utilization: a.max_utilization,
            });
            if best.as_ref().is_none_or(|b| a.max_utilization > b.0) {
                best = Some((a.max_utilization, a, label));
            }
        }
    }

    // ---------------- Căpriorul de dolie ----------------
    let mut xs = vec![0.0];
    let purlin_t = pz
        .map(|z| z / height)
        .filter(|t| *t > from + 0.02 && *t < 1.0 - 0.02);
    if let Some(t) = purlin_t {
        xs.push(t * plan - x0);
    }
    xs.push(plan - x0);
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, xs.len() - 1));
    let beam = BeamModel {
        spans: xs.windows(2).map(|w| m(w[1] - w[0])).collect(),
        supports,
        cantilever_left: None,
        cantilever_right: None,
        slope_deg: slope,
        hinges: vec![],
    };
    let cos_b = slope.to_radians().cos();
    let longest = xs.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max) / cos_b;
    let mut member = valley_member.clone();
    let user = member.stability;
    member.stability = Stability {
        l_ef_y: user.l_ef_y.or(Some(m(longest))),
        l_ef_z: user
            .l_ef_z
            .or(Some(m(s * plan / vg.e[0].min(vg.e[1]).max(0.1) / cos_b))),
        l_ef_ltb: user.l_ef_ltb.or(Some(m(longest))),
        ..user
    };
    if first_permanent(&actions).is_none() {
        let (a, _) = base_actions(inp);
        if let Some(gp) = first_permanent(&a) {
            actions.push(a[gp].clone());
        }
    }
    let valley = analyze_beam(&BeamAnalysisInput {
        element: BeamElement {
            wall_wind: None,
            snow_drift: None,
            fire: inp.fire,
            name: format!("{} · căprior de dolie", inp.name),
            member,
            beam,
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
        },
        actions,
        snow: None,
        wind: None,
        seismic: None,
    })?;
    let react = |k: usize| -> Vec<f64> {
        valley
            .action_reactions
            .iter()
            .map(|r| in_kn(r[k].fz))
            .collect()
    };
    let last = xs.len() - 1;
    let mut sup = vec![HipSupport {
        name: if from > 0.0 {
            "Capătul de jos (nod în interiorul acoperișului)".into()
        } else {
            "Colțul interior al pereților".into()
        },
        x: 0.0,
        v_per_action: react(0),
    }];
    if purlin_t.is_some() {
        sup.push(HipSupport {
            name: "Colțul penelor intermediare".into(),
            x: xs[1],
            v_per_action: react(1),
        });
    }
    sup.push(HipSupport {
        name: "Capătul coamei aripii".into(),
        x: plan - x0,
        v_per_action: react(last),
    });
    let post_sw = in_kn_per_m(self_weight_of(&inp.members.post));
    let perm = first_permanent(&valley.actions);
    let post = |name: &str, k: usize, height: f64| {
        let mut n: Vec<f64> = react(k).iter().map(|r| -r).collect();
        if let Some(pi) = perm {
            n[pi] -= post_sw * height;
        }
        let mut am = axial_member(
            name.into(),
            &inp.members.post,
            height,
            &valley.actions,
            n,
            crate::roof::fire_all_around(inp),
        );
        am.x = xs[k];
        am
    };
    let purlin_corner_post = pz.filter(|_| purlin_t.is_some()).map(|z| {
        post(
            "Pop în colțul penelor de la dolie (din căpriorul de dolie)",
            1,
            g.post_height_purlin.unwrap_or(z).max(0.1),
        )
    });
    let top_post = post(
        "Pop la capătul de sus al doliei (din căpriorul de dolie)",
        last,
        height.max(0.1),
    );
    let bottom_post = (from > 0.0).then(|| {
        post(
            "Pop la capătul de jos al doliei (până la planșeu)",
            0,
            (from * height).max(0.1),
        )
    });
    let (jack, jack_label) = match best {
        Some((_, a, l)) => (Some(a), l),
        None => (None, String::new()),
    };
    let max_utilization = [valley.max_utilization, top_post.max_utilization]
        .into_iter()
        .chain(bottom_post.iter().map(|a| a.max_utilization))
        .chain(purlin_corner_post.iter().map(|a| a.max_utilization))
        .chain(jack.iter().map(|a| a.max_utilization))
        .fold(0.0, f64::max);
    Ok(ValleyResult {
        wing_height: height,
        plan_length: plan - x0,
        true_length: (plan - x0) / cos_b,
        slope_deg: slope,
        valleys: valleys.max(1),
        valley,
        supports: sup,
        purlin_corner_post,
        top_post,
        bottom_post,
        jack,
        jack_label,
        jacks,
        max_utilization,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roof::tests::{geom, input};
    use wc_actions::ActionKind;
    use wc_common::ServiceClass;
    use wc_materials::{RectSection, StrengthClass};

    fn valley_input(wing: f64, purlin: bool) -> PurlinRoofInput {
        let mut g = geom();
        g.slope_deg = 35.0;
        g.overhang = 0.5;
        g.rafter_spacing = 0.9;
        g.purlin_x = purlin.then_some(2.0);
        g.post_height_ridge = None;
        let mut inp = input(g);
        inp.valley = Some(ValleyRoof {
            wing_span: wing,
            valleys: 1,
            valley: MemberDesign {
                material: StrengthClass::C24,
                section: RectSection::mm(120.0, 220.0),
                service_class: ServiceClass::SC2,
                k_sys: 1.0,
                stability: Stability::default(),
                bearing: None,
            },
        });
        inp
    }

    #[test]
    fn valley_geometry_and_load() {
        let a = crate::roof::analyze_purlin_roof(&valley_input(6.0, true)).unwrap();
        let v = a.valley.expect("rezultatul doliei");
        let plan = 3.0 * 2f64.sqrt();
        assert!((v.plan_length - plan).abs() < 1e-9);
        let h = 3.0 * 35f64.to_radians().tan();
        assert!((v.wing_height - h).abs() < 1e-9);
        assert!((v.slope_deg - (h / plan).atan().to_degrees()).abs() < 1e-9);
        // ciungi la 0,9 m până la 3 m: câte 3 pe fiecare apă
        assert_eq!(v.jacks.len(), 6);
        assert_eq!(v.supports.len(), 3);
        // dolia primește încărcare: suma reacțiunilor din G e pozitivă și cel puțin cât
        // jumătate din învelitoarea de pe porțiunile ciungilor dintre dolie și pană
        let gi = v
            .valley
            .actions
            .iter()
            .position(|x| x.kind == ActionKind::Permanent)
            .unwrap();
        let total: f64 = v.supports.iter().map(|s| s.v_per_action[gi]).sum();
        assert!(total > 0.5, "total = {total}");
        assert!(v.valley.max_utilization > 0.0);
    }

    #[test]
    fn valley_without_purlin_and_limits() {
        let a = crate::roof::analyze_purlin_roof(&valley_input(8.0, false)).unwrap();
        let v = a.valley.unwrap();
        assert_eq!(v.supports.len(), 2);
        assert!(v.purlin_corner_post.is_none());
        // aripa mai lată decât acoperișul principal
        assert!(crate::roof::analyze_purlin_roof(&valley_input(9.0, false)).is_err());
    }

    #[test]
    fn valley_gets_drifted_snow_from_both_faces() {
        use wc_loads::snow::{ExposureCondition, ImportanceClass, SnowSite};
        let mut inp = valley_input(6.0, true);
        inp.actions
            .push(wc_actions::Action::new("S", ActionKind::Snow));
        inp.auto_snow = true;
        inp.snow = Some(SnowSite {
            s_k: 2.0,
            importance: ImportanceClass::III,
            exposure: ExposureCondition::Normal,
            c_t: 1.0,
            snow_guards: false,
        });
        let v = crate::roof::analyze_purlin_roof(&inp)
            .unwrap()
            .valley
            .unwrap();
        let pos = |n: &str| v.valley.actions.iter().position(|a| a.name == n).unwrap();
        let (s, sd) = (pos("S"), pos("S (aglomerată)"));
        // cele două zăpezi se exclud
        assert_eq!(
            v.valley.actions[s].exclusive_group,
            v.valley.actions[sd].exclusive_group
        );
        assert!(v.valley.actions[s].exclusive_group.is_some());
        // la 35° pe ambele ape: μ1 = 0,8·25/30, μ2 = 1,6 la dolie; ciungii duc pe dolie mai
        // mult din zăpada aglomerată decât din cea uniformă, dar sub raportul μ2/μ1
        let total = |a: usize| v.supports.iter().map(|x| x.v_per_action[a]).sum::<f64>();
        let ratio = total(sd) / total(s);
        let mu1 = 0.8 * 25.0 / 30.0;
        assert!(ratio > 1.3 && ratio < 1.6 / mu1, "{ratio}");
        // fără zăpadă din proiect nu apare ipoteza
        let mut dry = valley_input(6.0, true);
        dry.actions
            .push(wc_actions::Action::new("S", ActionKind::Snow));
        let v = crate::roof::analyze_purlin_roof(&dry)
            .unwrap()
            .valley
            .unwrap();
        assert!(v
            .valley
            .actions
            .iter()
            .all(|a| !a.name.contains("aglomerată")));
    }
}
