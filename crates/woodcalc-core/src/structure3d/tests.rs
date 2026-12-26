use super::*;
use crate::structure3d::panels::PanelBracing;
use crate::structure3d::spaced::PieceSpacing;
use crate::structure3d::templates::{
    garage, gazebo, GarageParams, GarageRoof, GazeboParams, TemplateActions, TemplateModel,
};
use wc_actions::Action;
use wc_actions::ActionKind;
use wc_common::CheckResult;
use wc_ec5::sls::DeflectionCategory;
use wc_frame3d::{Dir, EndSprings, Node, Support};
use wc_loads::snow::SnowSite;
use wc_loads::snow::{ExposureCondition, ImportanceClass};
use wc_loads::wind::TerrainCategory;
use wc_loads::wind::WindSite;

fn actions() -> Vec<Action> {
    vec![
        Action::new("G", ActionKind::Permanent),
        Action::new("S", ActionKind::Snow),
        Action::new("W+", ActionKind::Wind).in_group("vânt"),
        Action::new("W−", ActionKind::Wind).in_group("vânt"),
    ]
}

fn tpl_actions() -> TemplateActions {
    TemplateActions {
        dead: Some(0),
        snow: Some(1),
        imposed: None,
        wind: vec![(2, 0.3), (3, -0.6)],
    }
}

fn input(t: TemplateModel) -> Structure3dInput {
    Structure3dInput {
        name: "test".into(),
        nodes: t.nodes,
        bars: t.bars,
        sections: t.sections,
        supports: t.supports,
        surfaces: t.surfaces,
        bar_loads: vec![],
        point_loads: vec![],
        node_loads: vec![],
        self_weight: true,
        actions: actions(),
        snow: Some(SnowSite {
            s_k: 2.0,
            importance: ImportanceClass::III,
            exposure: ExposureCondition::Normal,
            c_t: 1.0,
            snow_guards: false,
        }),
        wind: Some(WindSite {
            q_b: 0.5,
            terrain: TerrainCategory::III,
            z_e: 4.0,
            importance: ImportanceClass::III,
            internal_pressure: false,
            building: None,
        }),
        segments: None,
        wind_zones: None,
        snow_drift: None,
        seismic: None,
        second_order: false,
        walls: vec![],
    }
}

fn sum_fz(r: &Structure3dAnalysis, action: usize) -> f64 {
    r.reactions.iter().map(|x| x.per_action[action][2]).sum()
}

/// Garajul cu stâlpi zvelți, sub cei din șablon: pe aceștia contează efectele de ordinul 2
fn slender_garage() -> Structure3dInput {
    let mut inp = input(
        garage(&GarageParams {
            length: 6.0,
            width: 3.5,
            height: 2.5,
            roof: GarageRoof::Duopitch,
            slope_deg: 25.0,
            post_spacing: 3.0,
            rafter_spacing: 0.75,
            brace: 0.6,
            roof_dead: 0.5,
            actions: tpl_actions(),
        })
        .unwrap(),
    );
    assert_eq!(inp.sections[0].name, "Stâlpi");
    inp.sections[0].member.section = wc_materials::RectSection::mm(150.0, 150.0);
    inp
}

fn garage_with_brace(brace: f64) -> TemplateModel {
    garage(&GarageParams {
        length: 6.0,
        width: 3.5,
        height: 2.5,
        roof: GarageRoof::Duopitch,
        slope_deg: 25.0,
        post_spacing: 3.0,
        rafter_spacing: 0.75,
        brace,
        roof_dead: 0.5,
        actions: tpl_actions(),
    })
    .unwrap()
}

/// O contrafișă de sub 5 cm nu se mai pune: înainte, nodurile ei se confundau cu ale stâlpului
/// și șablonul se oprea cu o panică.
#[test]
fn a_tiny_brace_is_left_out_of_the_garage() {
    let none = garage_with_brace(0.0);
    let tiny = garage_with_brace(1e-6);
    assert_eq!(tiny.nodes.len(), none.nodes.len());
    assert_eq!(tiny.bars.len(), none.bars.len());
    assert!(garage_with_brace(0.6).bars.len() > none.bars.len());
}

/// O bară legată de un nod care nu există dă o eroare, nu o panică.
#[test]
fn a_bar_on_a_missing_node_is_an_error() {
    let mut inp = slender_garage();
    inp.bars[3].i = inp.nodes.len() + 5;
    let err = analyze_structure3d(&inp).unwrap_err();
    assert_eq!(err.to_string(), "bara 4 leagă un nod inexistent");
}

/// Fără nicio acțiune în proiect nu e nimic de calculat: eroare cu explicație, nu panică.
#[test]
fn a_structure_without_actions_is_an_error() {
    let mut inp = slender_garage();
    inp.actions.clear();
    inp.surfaces.clear();
    inp.bar_loads.clear();
    inp.point_loads.clear();
    inp.node_loads.clear();
    let err = analyze_structure3d(&inp).unwrap_err();
    assert!(err.to_string().contains("nicio acțiune"), "{err}");
}

#[test]
fn garage_duopitch_equilibrium() {
    let inp = slender_garage();
    let t0 = std::time::Instant::now();
    let r = analyze_structure3d(&inp).unwrap();

    let dt = t0.elapsed();
    let area: f64 = r.surfaces.iter().map(|s| s.area).sum();
    let proj = 6.0 * 3.5;
    assert!(
        (area - proj / 25f64.to_radians().cos()).abs() < 1e-6,
        "{area}"
    );
    let g = sum_fz(&r, 0);
    assert!(
        (g - (r.self_weight + 0.5 * area)).abs() < 1e-3 * g,
        "G {g} vs {}",
        r.self_weight + 0.5 * area
    );
    let s = sum_fz(&r, 1);
    let s_exp = 0.8 * 2.0 * proj;
    assert!((s - s_exp).abs() < 1e-3 * s_exp, "S {s} vs {s_exp}");
    // purtătoarele sunt căpriorii
    for sf in &r.surfaces {
        assert!(
            sf.carriers
                .iter()
                .all(|&b| inp.bars[b].name.starts_with("Căprior")),
            "{:?}",
            sf.carriers
        );
    }
    // doar stâlpii ținuți numai de contrafișe
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(r.warnings[0].starts_with("Pe direcția Y"));
    eprintln!(
        "garaj: {} noduri, {} bare, {} combinații, {:?}, u max {:.2} la {}",
        inp.nodes.len(),
        inp.bars.len(),
        r.combos.len(),
        dt,
        r.max_utilization,
        inp.bars[r.governing_bar.unwrap()].name
    );
    for (k, b) in r.bars.iter().enumerate().filter(|(k, _)| k % 7 == 0) {
        eprintln!(
            "  {:28} SLU {:.2} SLS {:.2}",
            inp.bars[k].name, b.max_utilization, b.sls_utilization
        );
    }
}

#[test]
fn garage_monopitch_runs() {
    let p = GarageParams {
        length: 5.0,
        width: 3.0,
        height: 2.4,
        roof: GarageRoof::Monopitch,
        slope_deg: 8.0,
        post_spacing: 2.5,
        rafter_spacing: 0.6,
        brace: 0.5,
        roof_dead: 0.3,
        actions: tpl_actions(),
    };
    let inp = input(garage(&p).unwrap());
    let r = analyze_structure3d(&inp).unwrap();

    let s = sum_fz(&r, 1);
    assert!((s - 0.8 * 2.0 * 15.0).abs() < 0.05, "{s}");
}

#[test]
fn gazebo_hexagon_equilibrium() {
    let p = GazeboParams {
        sides: 6,
        radius: 2.0,
        height: 2.4,
        slope_deg: 30.0,
        brace: 0.5,
        roof_dead: 0.6,
        actions: tpl_actions(),
    };
    let inp = input(gazebo(&p).unwrap());
    let r = analyze_structure3d(&inp).unwrap();

    let proj = 1.5 * 3f64.sqrt() * 4.0; // aria hexagonului cu raza 2
    let s = sum_fz(&r, 1);
    assert!((s - 0.8 * 2.0 * proj).abs() < 1e-3 * s, "{s}");
    // fiecare față își dă încărcarea pe cei doi căpriori de colț și pe cosoroabă
    assert!(r.surfaces.iter().all(|sf| sf.carriers.len() >= 3));
    // inelul (cosoroaba) e întins de împingerea căpriorilor
    let ring_n = r.cases[1]
        .bars
        .iter()
        .enumerate()
        .filter(|(k, _)| inp.bars[*k].name.starts_with("Cosoroabă"))
        .map(|(_, b)| b.stations[0].n)
        .fold(f64::MAX, f64::min);
    assert!(ring_n > 0.0, "cosoroaba ar trebui întinsă: {ring_n}");
    eprintln!(
        "foișor: u max {:.2} la {}",
        r.max_utilization,
        inp.bars[r.governing_bar.unwrap()].name
    );
}

fn roof_fixture(name: &str) -> crate::roof::PurlinRoofInput {
    let s = match name {
        "braces" => include_str!("../../tests/fixtures/roof_braces.json"),
        _ => include_str!("../../tests/fixtures/roof_collar.json"),
    };
    serde_json::from_str(s).unwrap()
}

/// Streșinile găsite automat pe un acoperiș trecut în 3D: (lățimea, la fronton)
fn found_overhangs(t: crate::structure3d::templates::TemplateModel) -> Vec<(f64, bool)> {
    let mut inp = input(t);
    inp.wind_zones = Some(crate::structure3d::climate::WindZones {
        kind: crate::structure3d::climate::WindKind::Enclosed { dominant: None },
        z_e: None,
        area: None,
        overhang: Default::default(),
    });
    let r = analyze_structure3d(&inp).unwrap();
    assert!(!r.warnings.iter().any(|w| w.contains("streașină")));
    r.overhangs.iter().map(|o| (o.width, o.gable)).collect()
}

fn roof_equilibrium(roof: &crate::roof::PurlinRoofInput, label: &str) {
    let t = crate::structure3d::roof::from_purlin_roof(roof, &tpl_actions()).unwrap();
    let inp = input(t);
    let r = analyze_structure3d(&inp).unwrap();

    let area: f64 = r.surfaces.iter().map(|s| s.area).sum();
    let g = sum_fz(&r, 0);
    let exp = r.self_weight + roof.dead_load * area;
    assert!((g - exp).abs() < 1e-3 * exp, "{label}: G {g} vs {exp}");
    assert!(r.surfaces.iter().all(|s| !s.lost), "{label}");
    assert!(r.max_utilization.is_finite(), "{label}");
    eprintln!(
        "{label}: {} noduri, {} bare, u max {:.2} la {}, avertizări {:?}",
        inp.nodes.len(),
        inp.bars.len(),
        r.max_utilization,
        inp.bars[r.governing_bar.unwrap()].name,
        r.warnings
    );
}

#[test]
fn roof_with_ridge_purlin_and_braces_converts() {
    let roof = roof_fixture("braces");
    roof_equilibrium(&roof, "pană de coamă + contrafișe");
    // ca în calculul 2D: sub încărcări verticale căpriorii nu împing în peretele apei A
    let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
    let walls: Vec<usize> = t
        .supports
        .iter()
        .map(|s| s.node)
        .filter(|&n| t.nodes[n].z.abs() < 1e-9 && t.nodes[n].y.abs() < 1e-9)
        .collect();
    let r = analyze_structure3d(&input(t)).unwrap();
    // (în total: reacțiunile pe orizontală se echilibrează între căpriori prin pana de coamă)
    for a in [0, 1] {
        let fy: f64 = r
            .reactions
            .iter()
            .filter(|x| walls.contains(&x.node))
            .map(|x| x.per_action[a][1])
            .sum();
        assert!(fy.abs() < 1e-3, "acțiunea {a}: împingere {fy} kN");
    }
}

#[test]
fn roof_with_ridge_hinge_and_collar_converts() {
    roof_equilibrium(&roof_fixture("collar"), "articulație la coamă + clești");
}

#[test]
fn gable_roof_overhang_is_found() {
    let mut roof = roof_fixture("braces");
    roof.geometry.overhang = 0.7;
    let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
    let found = found_overhangs(t);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|&(x, g)| !g && (x - 0.7).abs() < 1e-6));
}

#[test]
fn roof_with_intermediate_purlins_converts() {
    let mut roof = roof_fixture("braces");
    roof.geometry.purlin_x = Some(2.0);
    roof.geometry.ridge_purlin = false;
    roof.geometry.ridge_hinge = true;
    roof.geometry.overhang = 0.5;
    roof.geometry.frame_bays = 3;
    roof.geometry.frame_spacing = 3.5;
    roof.geometry.post_height_ridge = None;
    roof.geometry.rafter_joint = crate::roof::RafterJoint::OverPurlin;
    roof_equilibrium(&roof, "pane intermediare + înnădire pe pană");
}

fn hip_member(roof: &crate::roof::PurlinRoofInput) -> wc_ec5::MemberDesign {
    let mut m = roof.members.rafter.clone();
    m.section = wc_materials::RectSection::mm(100.0, 220.0);
    m
}

#[test]
fn hip_roof_converts_with_purlin_ring() {
    let mut roof = roof_fixture("braces");
    roof.geometry.purlin_x = Some(2.0);
    roof.hip = Some(crate::roof::hip::HipRoof {
        length: 12.0,
        end_slope_deg: None,
        hip: hip_member(&roof),
    });
    roof_equilibrium(&roof, "patru ape + pană intermediară");
    let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
    assert_eq!(t.surfaces.len(), 4);
    assert_eq!(
        t.bars
            .iter()
            .filter(|b| b.name.starts_with("Căprior de colț"))
            .map(|b| b.name.split(" · ").next().unwrap().to_string())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        4
    );
    // căpriorii de colț pornesc din colțurile pereților, ținuți acolo
    for c in [[0.0, 0.0], [12.0, 0.0]] {
        let n = t
            .nodes
            .iter()
            .position(|n| {
                (n.x - c[0]).abs() < 1e-6 && (n.y - c[1]).abs() < 1e-6 && n.z.abs() < 1e-6
            })
            .unwrap();
        assert!(t.supports.iter().any(|s| s.node == n));
    }
}

/// Aria în plan a suprafețelor modelului
fn plan_area(r: &Structure3dAnalysis) -> f64 {
    r.surfaces
        .iter()
        .map(|s| s.area * s.slope_deg.to_radians().cos())
        .sum()
}

#[test]
fn hip_roof_has_overhang_all_around() {
    let mut roof = roof_fixture("braces");
    roof.geometry.purlin_x = Some(2.0);
    roof.geometry.overhang = 0.6;
    let w = roof.geometry.span;
    let tan = roof.geometry.slope_deg.to_radians().tan();
    for end in [None, Some(60.0)] {
        roof.hip = Some(crate::roof::hip::HipRoof {
            length: 12.0,
            end_slope_deg: end,
            hip: hip_member(&roof),
        });
        roof_equilibrium(&roof, "patru ape cu streașină");
        let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
        assert!(t.warnings.is_empty());
        // streașina e la aceeași cotă; pe apele de capăt mai abrupte iese mai puțin
        let oe = end.map_or(0.6, |a: f64| 0.6 * tan / a.to_radians().tan());
        let low = t.nodes.iter().map(|n| n.z).fold(f64::MAX, f64::min);
        assert!((low + 0.6 * tan).abs() < 1e-6);
        let r = analyze_structure3d(&input(t.clone())).unwrap();
        let exp = (12.0 + 2.0 * oe) * (w + 1.2);
        assert!((plan_area(&r) - exp).abs() < 1e-3 * exp);
        let found = found_overhangs(t.clone());
        assert_eq!(found.len(), 4, "{found:?}");
        assert!(found
            .iter()
            .all(|&(x, g)| !g && ((x - 0.6).abs() < 1e-6 || (x - oe).abs() < 1e-6)));
        // reazemele rămân pe pereți, iar capetele streașinii sunt în aer
        for s in &t.supports {
            assert!(t.nodes[s.node].z > -1e-6);
        }
        let tails = |name: &str| {
            t.bars
                .iter()
                .filter(|b| b.name.starts_with(name) && t.nodes[b.i].z.min(t.nodes[b.j].z) < -1e-6)
                .count()
        };
        assert_eq!(tails("Căprior de colț"), 4);
        assert!(tails("Căprior") > 20);
        // consola căpriorului curent: nu e articulată la perete
        assert!(t
            .bars
            .iter()
            .filter(|b| t.nodes[b.i].z < -1e-6)
            .all(|b| !b.hinge_i && !b.hinge_j));
    }
}

#[test]
fn gable_and_valley_roofs_have_overhang() {
    let mut roof = roof_fixture("braces");
    roof.geometry.purlin_x = Some(1.8);
    roof.geometry.overhang = 0.5;
    roof.outline = Some(crate::roof::generated::RoofOutline {
        slopes: vec![None, None, None, None, Some(90.0), None],
        points: vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 6.0],
            [5.0, 6.0],
            [5.0, 11.0],
            [0.0, 11.0],
        ],
        hip: hip_member(&roof),
    });
    roof_equilibrium(&roof, "L cu fronton și streașină");
    let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
    // conturul deplasat cu 0,5 m, fără latura frontonului
    let exp = 11.0 * 7.0 + 6.0 * 4.5;
    let r = analyze_structure3d(&input(t.clone())).unwrap();
    assert!((plan_area(&r) - exp).abs() < 1e-3 * exp);
    let found = found_overhangs(t.clone());
    assert!(found.len() >= 4, "{found:?}");
    assert!(
        found.iter().all(|&(x, g)| !g && (x - 0.5).abs() < 1e-6),
        "{found:?}"
    );
    // la fronton nu iese nimic și stă un căprior chiar pe margine
    assert!(t.nodes.iter().all(|n| n.y < 11.0 + 1e-6));
    assert!(t.bars.iter().any(|b| b.name.starts_with("Căprior")
        && t.nodes[b.i].y > 10.99
        && t.nodes[b.j].y > 10.99));

    roof.outline = None;
    roof.geometry.frame_bays = 3;
    roof.geometry.frame_spacing = 4.0;
    for valleys in [1usize, 2] {
        roof.valley = Some(crate::roof::valley::ValleyRoof {
            wing_span: roof.geometry.span * 0.8,
            valleys,
            valley: hip_member(&roof),
        });
        roof_equilibrium(&roof, "aripă cu streașină");
        let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
        assert!(t.warnings.is_empty());
        assert!(t.nodes.iter().any(|n| n.z < -1e-3));
        let found = found_overhangs(t);
        assert!(found.iter().filter(|o| !o.1).count() >= 3, "{found:?}");
        assert!(
            found.iter().all(|&(x, g)| !g && (x - 0.5).abs() < 0.05),
            "{found:?}"
        );
    }
}

#[test]
fn overhang_that_does_not_fit_is_reported() {
    let mut roof = roof_fixture("braces");
    roof.geometry.purlin_x = None;
    roof.geometry.overhang = 2.0;
    // o retragere de 1 m: streașina de 2 m nu încape între laturi
    roof.outline = Some(crate::roof::generated::RoofOutline {
        slopes: vec![None; 8],
        points: vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 2.0],
            [7.0, 2.0],
            [7.0, 0.0],
            [11.0, 0.0],
            [11.0, 8.0],
            [0.0, 8.0],
        ],
        hip: hip_member(&roof),
    });
    let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
    assert_eq!(t.warnings.len(), 1, "{:?}", t.warnings);
    assert!(t.nodes.iter().all(|n| n.z > -1e-6));
}

#[test]
fn pyramid_roof_converts() {
    let mut roof = roof_fixture("braces");
    roof.geometry.purlin_x = None;
    roof.hip = Some(crate::roof::hip::HipRoof {
        length: roof.geometry.span,
        end_slope_deg: None,
        hip: hip_member(&roof),
    });
    roof_equilibrium(&roof, "piramidă");
}

#[test]
fn outline_roof_with_gable_converts() {
    let mut roof = roof_fixture("braces");
    roof.geometry.purlin_x = Some(1.8);
    let pts = vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 6.0],
        [5.0, 6.0],
        [5.0, 11.0],
        [0.0, 11.0],
    ];
    roof.outline = Some(crate::roof::generated::RoofOutline {
        slopes: vec![None, None, None, None, Some(90.0), None],
        points: pts,
        hip: hip_member(&roof),
    });
    roof_equilibrium(&roof, "contur în L cu fronton");
    let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
    assert!(t.bars.iter().any(|b| b.name.starts_with("Dolie")));
}

#[test]
fn valley_roof_converts_as_l_and_t() {
    for valleys in [1usize, 2] {
        let mut roof = roof_fixture("braces");
        roof.geometry.purlin_x = Some(2.0);
        roof.geometry.frame_bays = 3;
        roof.geometry.frame_spacing = 4.0;
        roof.valley = Some(crate::roof::valley::ValleyRoof {
            wing_span: roof.geometry.span * 0.8,
            valleys,
            valley: hip_member(&roof),
        });
        roof_equilibrium(
            &roof,
            if valleys == 1 {
                "aripă în L"
            } else {
                "aripi în T"
            },
        );
        let t = crate::structure3d::roof::from_purlin_roof(&roof, &tpl_actions()).unwrap();
        let n = t
            .bars
            .iter()
            .filter(|b| b.name.starts_with("Dolie"))
            .map(|b| b.name.split(" · ").next().unwrap().to_string())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        assert_eq!(n, 2 * valleys);
    }
}

#[test]
fn tension_only_x_bracing_per_combination() {
    // cadru 4 × 3 m cu stâlpi, grindă și două diagonale doar întinse; vânt ± pe X la vârf
    let t = TemplateModel {
        nodes: vec![
            Node {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            Node {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            },
            Node {
                x: 0.0,
                y: 0.0,
                z: 3.0,
            },
            Node {
                x: 4.0,
                y: 0.0,
                z: 3.0,
            },
        ],
        bars: [(0, 2, 0), (1, 3, 0), (2, 3, 1), (0, 3, 2), (1, 2, 2)]
            .iter()
            .map(|&(i, j, s)| StructBar {
                name: String::new(),
                i,
                j,
                section: s,
                hinge_i: true,
                hinge_j: true,
                roll_deg: 0.0,
                beta_y: 1.0,
                beta_z: 1.0,
                restraint_z: None,
                ltb_braced: false,
                end_i: Default::default(),
                end_j: Default::default(),
                tension_only: s == 2,
                compression_only: false,
                ecc: None,
                opn: None,
            })
            .collect(),
        sections: garage(&GarageParams {
            length: 6.0,
            width: 3.5,
            height: 2.5,
            roof: GarageRoof::Monopitch,
            slope_deg: 10.0,
            post_spacing: 3.0,
            rafter_spacing: 0.75,
            brace: 0.0,
            roof_dead: 0.5,
            actions: tpl_actions(),
        })
        .unwrap()
        .sections[..3]
            .to_vec(),
        supports: vec![
            Support::pinned(0),
            Support::pinned(1),
            Support {
                node: 2,
                uy: true,
                rx: true,
                rz: true,
                ..Default::default()
            },
            Support {
                node: 3,
                uy: true,
                rx: true,
                rz: true,
                ..Default::default()
            },
        ],
        surfaces: vec![],
        warnings: Vec::new(),
    };
    let mut inp = input(t);
    inp.node_loads = vec![
        StructNodeLoad {
            action: 2,
            node: 2,
            f: [5.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        },
        StructNodeLoad {
            action: 3,
            node: 3,
            f: [-5.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        },
    ];
    let r = analyze_structure3d(&inp).unwrap();

    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(r.combo_slack.len(), r.combos.len());
    // fiecare acțiune de vânt singură: o diagonală întinsă, cealaltă ieșită din lucru
    assert_eq!(r.case_slack[2], vec![4]);
    assert_eq!(r.case_slack[3], vec![3]);
    // nicio diagonală nu e verificată la compresiune
    for b in [3, 4] {
        assert!(r.bars[b].forces.n.value >= -1e-6, "{:?}", r.bars[b].forces);
    }
}

#[test]
fn semi_rigid_joints_use_ku_at_uls_and_kser_at_sls() {
    // grindă de 4 m dublu încastrată prin arcuri k ry la ambele capete, q pe G
    let sections = garage(&GarageParams {
        length: 6.0,
        width: 3.5,
        height: 2.5,
        roof: GarageRoof::Monopitch,
        slope_deg: 10.0,
        post_spacing: 3.0,
        rafter_spacing: 0.75,
        brace: 0.0,
        roof_dead: 0.5,
        actions: tpl_actions(),
    })
    .unwrap()
    .sections;
    let l = 4.0;
    let k = 300.0; // kNm/rad
    let springs = EndSprings {
        ry: Some(k),
        ..Default::default()
    };
    let bar = StructBar {
        name: String::new(),
        i: 0,
        j: 1,
        section: 1,
        hinge_i: false,
        hinge_j: false,
        roll_deg: 0.0,
        beta_y: 1.0,
        beta_z: 1.0,
        restraint_z: None,
        ltb_braced: true,
        end_i: springs,
        end_j: springs,
        tension_only: false,
        compression_only: false,
        ecc: None,
        opn: None,
    };
    let t = TemplateModel {
        nodes: vec![
            Node {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            Node {
                x: l,
                y: 0.0,
                z: 0.0,
            },
        ],
        bars: vec![bar],
        sections,
        supports: vec![Support::fixed(0), Support::fixed(1)],
        surfaces: vec![],
        warnings: Vec::new(),
    };
    let mut inp = input(t);
    inp.self_weight = false;
    let q = 2.0;
    inp.bar_loads = vec![StructBarLoad {
        action: 0,
        bar: 0,
        q1: -q,
        q2: None,
        a: 0.0,
        b: None,
        dir: Dir::Z,
        projected: false,
    }];
    let r = analyze_structure3d(&inp).unwrap();

    let md = &inp.sections[1].member;
    let ei = wc_common::units::in_n_mm2(md.material.props().e0_mean)
        * 1e3
        * wc_common::units::in_mm4(md.section.i_y())
        * 1e-12;
    let m_end = |kk: f64| q * l * l / 12.0 / (1.0 + 2.0 * ei / (kk * l));
    // momentele (diagrame, SLU) cu Ku = 2/3·Kser
    let m0 = r.cases[0].bars[0].stations[0].my.abs();
    assert!(
        (m0 - m_end(k * 2.0 / 3.0)).abs() < 1e-6,
        "{m0} vs {}",
        m_end(k * 2.0 / 3.0)
    );
    // săgeata (SLS) cu Kser: mai mică decât cu Ku
    let sls_ser = r.bars[0]
        .sls
        .iter()
        .map(|c| c.values[0].value)
        .fold(0.0, f64::max);
    let mut inp_u = inp.clone();
    let ku = EndSprings {
        ry: Some(k * 2.0 / 3.0),
        ..Default::default()
    }; // Kser mai mic: săgeata crește
    inp_u.bars[0].end_i = ku;
    inp_u.bars[0].end_j = ku;
    let r_u = analyze_structure3d(&inp_u).unwrap();
    let sls_u = r_u.bars[0]
        .sls
        .iter()
        .map(|c| c.values[0].value)
        .fold(0.0, f64::max);
    assert!(sls_ser < sls_u, "{sls_ser} vs {sls_u}");
}

#[test]
fn side_by_side_pieces_act_as_one_section() {
    let p = GarageParams {
        length: 6.0,
        width: 3.5,
        height: 2.5,
        roof: GarageRoof::Duopitch,
        slope_deg: 25.0,
        post_spacing: 3.0,
        rafter_spacing: 0.75,
        brace: 0.6,
        roof_dead: 0.5,
        actions: tpl_actions(),
    };
    let one = input(garage(&p).unwrap());
    let mut two = one.clone();
    for g in two.sections.iter_mut() {
        g.member.section.b /= 2.0;
        g.pieces = 2;
    }
    let (m1, m2) = (frame_model(&one).unwrap(), frame_model(&two).unwrap());
    for (a, b) in m1.bars.iter().zip(&m2.bars) {
        assert!(
            (a.area - b.area).abs() < 1e-6
                && (a.iy - b.iy).abs() < 1e-3
                && (a.iz - b.iz).abs() < 1e-3
        );
        assert!(b.it < a.it, "torsiunea pe piese");
    }
    let (r1, r2) = (
        analyze_structure3d(&one).unwrap(),
        analyze_structure3d(&two).unwrap(),
    );
    assert!((r1.self_weight - r2.self_weight).abs() < 1e-9);
    // fără torsiune semnificativă, utilizările sunt practic aceleași
    assert!(
        (r1.max_utilization - r2.max_utilization).abs() < 0.05,
        "{} vs {}",
        r1.max_utilization,
        r2.max_utilization
    );
}

/// Un stâlp de `l` m din două piese 60×160 la 60 mm, articulat la capete, cu `n` kN sus.
fn spaced_post(l: f64, n: f64, parts: usize) -> Structure3dInput {
    use wc_connections::fastener::{Fastener, FastenerKind};
    let mut inp = input(
        garage(&GarageParams {
            length: 6.0,
            width: 3.5,
            height: 2.5,
            roof: GarageRoof::Duopitch,
            slope_deg: 25.0,
            post_spacing: 3.0,
            rafter_spacing: 0.75,
            brace: 0.6,
            roof_dead: 0.5,
            actions: tpl_actions(),
        })
        .unwrap(),
    );
    inp.surfaces.clear();
    inp.nodes = (0..=parts)
        .map(|k| Node {
            x: 0.0,
            y: 0.0,
            z: l * k as f64 / parts as f64,
        })
        .collect();
    let bar = StructBar {
        i: 0,
        j: 1,
        section: 0,
        hinge_i: false,
        hinge_j: false,
        roll_deg: 0.0,
        beta_y: 1.0,
        beta_z: 1.0,
        ..inp.bars[0].clone()
    };
    inp.bars = (0..parts)
        .map(|k| StructBar {
            i: k,
            j: k + 1,
            ..bar.clone()
        })
        .collect();
    let mut g = crate::structure3d::templates::group("Stâlp", 60.0, 160.0, None);
    g.pieces = 2;
    g.spacing = Some(PieceSpacing {
        gap: 60.0,
        pack: 300.0,
        step: 0.9,
        joint: wc_ec5::spaced::PackJoint::Nailed,
        fasteners: Some(crate::structure3d::spaced::PackFasteners {
            fastener: Fastener::new(FastenerKind::NailRing, 4.0, 90.0, 600.0),
            rows: 3,
            per_row: 4,
        }),
    });
    inp.sections = vec![g];
    inp.supports = vec![
        Support {
            node: 0,
            ux: true,
            uy: true,
            uz: true,
            rz: true,
            ..Default::default()
        },
        Support {
            node: parts,
            ux: true,
            uy: true,
            ..Default::default()
        },
    ];
    inp.actions = vec![Action::new("G", ActionKind::Permanent)];
    inp.node_loads = vec![StructNodeLoad {
        action: 0,
        node: parts,
        f: [0.0, 0.0, -n, 0.0, 0.0, 0.0],
    }];
    inp.self_weight = false;
    inp
}

#[test]
fn spaced_post_follows_annex_c() {
    let inp = spaced_post(3.0, 20.0, 1);
    let r = analyze_structure3d(&inp).unwrap();
    let c = &r.bars[0].report.checks;
    let z = c.iter().find(|k| k.reference.contains("C.10")).unwrap();
    let val = |s: &str| z.values.iter().find(|v| v.symbol == s).unwrap().value;
    // (3000 − 300)/3 câmpuri = 900 mm; permanentă: η = 4; λ_ef = √(48,04² + 4·51,96²) = 114,5
    assert!((val("ℓ1") - 900.0).abs() < 1e-9 && val("η") == 4.0);
    assert!((val("λef") - 114.5).abs() < 0.1, "{}", val("λef"));
    // N = 27 kN: V_d = N/(60·k_c), T = V_d·900/120
    let t = c.iter().find(|k| k.title.starts_with("Prinderea")).unwrap();
    let q = |s: &str| t.values.iter().find(|v| v.symbol == s).unwrap().value;
    assert!((q("T") - 27.0 / 60.0 / val("kc,z") * 7.5).abs() < 1e-6);
    assert!((q("F_v,Ed") * 12.0 - q("T")).abs() < 1e-9);
    // alcătuirea e corectă: nicio condiție nerespectată
    assert!(!c.iter().any(|k| k.reference.contains("C.3.1")), "{c:?}");
    // același stâlp împărțit în bare de noduri intermediare dă același rezultat
    let split = analyze_structure3d(&spaced_post(3.0, 20.0, 3)).unwrap();
    assert!((split.max_utilization - r.max_utilization).abs() < 1e-6);
    // piesele alăturate sunt cu totul altceva pe direcția slabă
    let mut glued = inp.clone();
    glued.sections[0].spacing = None;
    let g = analyze_structure3d(&glued).unwrap();
    assert!((g.max_utilization - r.max_utilization).abs() > 0.01);
}

#[test]
fn spaced_post_critical_load_matches_lambda_ef() {
    // α_cr din calculul de ordinul 2 = π²·E·A/λ_ef²/N, cu η de scurtă durată
    let mut inp = spaced_post(3.0, 40.0, 1);
    inp.second_order = true;
    inp.segments = Some(12);
    let r = analyze_structure3d(&inp).unwrap();
    let c = crate::structure3d::spaced::spaced_column(&inp.sections[0], 3000.0).unwrap();
    let e = 11000.0;
    let annex = std::f64::consts::PI.powi(2) * e * c.area()
        / c.lambda_ef(3000.0, wc_common::LoadDuration::MediumTerm)
            .powi(2);
    // în model intră și forfecarea lemnului, G·A·5/6; la ordinul 2 rigiditățile de calcul (γM = 1,3)
    let ncr = 1.0 / (1.0 / annex + 1.2 / (690.0 * c.area())) / 1.3;
    let a = r.stability.unwrap().alpha_cr.unwrap();
    assert!(
        (a * 54_000.0 / ncr - 1.0).abs() < 0.005,
        "{a} · 54 kN vs {ncr}"
    );
}

#[test]
fn spaced_post_layout_and_weight() {
    let mut inp = spaced_post(3.0, 20.0, 1);
    inp.self_weight = true;
    let r = analyze_structure3d(&inp).unwrap();
    // 2·60·160·3000 + 4 fururi 60·160·300 (C24, 420 kg/m³)
    let vol = 2.0 * 0.06 * 0.16 * 3.0 + 4.0 * 0.06 * 0.16 * 0.3;
    assert!((r.self_weight - vol * 4.2 * wc_common::GRAVITY / 10.0).abs() < 1e-6);
    // furură prea scurtă și prea puține cuie pe rând
    let s = inp.sections[0].spacing.as_mut().unwrap();
    s.pack = 80.0;
    s.fasteners.as_mut().unwrap().per_row = 2;
    let r = analyze_structure3d(&inp).unwrap();
    let n = r.bars[0]
        .report
        .checks
        .iter()
        .filter(|k| k.reference == "EC5 C.3.1(2)")
        .count();
    assert_eq!(n, 2);
    assert!(r.max_utilization > 1.0);
    // fișierele vechi, fără distanțare
    let mut j = serde_json::to_value(&inp.sections[0]).unwrap();
    j.as_object_mut().unwrap().remove("spacing");
    assert!(serde_json::from_value::<SectionGroup>(j)
        .unwrap()
        .spaced()
        .is_none());
}

/// Același stâlp, cu piesele alăturate și prinse cu buloane M12 pe două rânduri, la 300 mm.
fn joined_post(l: f64, n: f64, parts: usize) -> Structure3dInput {
    let mut inp = spaced_post(l, n, parts);
    let g = &mut inp.sections[0];
    g.spacing = None;
    g.joined = Some(crate::structure3d::spaced::PieceJoining {
        fastener: wc_connections::fastener::Fastener::bolt(12.0, 400.0),
        rows: 2,
        step: 300.0,
    });
    inp
}

#[test]
fn joined_post_is_between_loose_and_glued() {
    let inp = joined_post(3.0, 12.0, 1);
    let r = analyze_structure3d(&inp).unwrap();
    let c = &r.bars[0].report.checks;
    let z = c.iter().find(|k| k.reference.contains("C.2.1")).unwrap();
    let val = |k: &CheckResult, s: &str| k.values.iter().find(|v| v.symbol == s).unwrap().value;
    // K_ser = 420^1,5·12/23 pe tijă; pasul efectiv 300/2
    assert!((val(z, "Kser") - 420f64.powf(1.5) * 12.0 / 23.0).abs() < 0.1);
    assert_eq!(val(z, "s"), 150.0);
    // tija: V_d = N/(60·k_c) pe planul dintre piese
    let t = c.iter().find(|k| k.title.starts_with("Prinderea")).unwrap();
    assert!((val(t, "Vd") - 1.35 * 12.0 / 60.0 / val(z, "kc,z")).abs() < 1e-6);
    // lipite: mai puțin solicitate; cu tije mai slabe: mai mult
    let with = |f: &dyn Fn(&mut SectionGroup)| {
        let mut i = inp.clone();
        f(&mut i.sections[0]);
        analyze_structure3d(&i).unwrap().max_utilization
    };
    let glued = with(&|g| g.joined = None);
    let weak = with(&|g| g.joined.as_mut().unwrap().step = 900.0);
    assert!(glued < r.max_utilization && r.max_utilization < weak);
    // împărțirea în bare nu schimbă nimic
    let split = analyze_structure3d(&joined_post(3.0, 12.0, 3)).unwrap();
    assert!((split.max_utilization - r.max_utilization).abs() < 1e-6);
    // pas sub distanța minimă a1 = 5d: apare condiția
    let mut dense = inp.clone();
    dense.sections[0].joined.as_mut().unwrap().step = 40.0;
    let d = analyze_structure3d(&dense).unwrap();
    assert!(d.bars[0]
        .report
        .checks
        .iter()
        .any(|k| k.title.contains("Distanțele") && k.utilization > 1.0));
}

#[test]
fn joined_post_critical_load_uses_ku() {
    let mut inp = joined_post(3.0, 12.0, 1);
    inp.second_order = true;
    inp.segments = Some(12);
    let r = analyze_structure3d(&inp).unwrap();
    let Some(wc_ec5::BuiltUp::Joined(c)) =
        crate::structure3d::spaced::column(&inp.sections[0], 3000.0)
    else {
        panic!()
    };
    let pi2 = std::f64::consts::PI.powi(2);
    let annex = pi2 * 11000.0 * c.i_ef(3000.0, wc_common::LoadDuration::ShortTerm) / 9e6;
    let ncr = 1.0 / (1.0 / annex + 1.2 / (690.0 * c.area())) / 1.3;
    let a = r.stability.unwrap().alpha_cr.unwrap();
    assert!((a * 16_200.0 / ncr - 1.0).abs() < 0.005, "{a} vs {ncr}");
}

#[test]
fn node_from_structure_gives_bar_end_forces_in_node_plane() {
    use crate::structure3d::nodes::{node_from_structure, structure_node_planes, Node3dKind};
    // consolă în L: stâlp încastrat la bază, grindă rigidă spre +X, forță de 10 kN în jos la capăt
    let mut inp = input(
        garage(&GarageParams {
            length: 6.0,
            width: 3.5,
            height: 2.5,
            roof: GarageRoof::Duopitch,
            slope_deg: 25.0,
            post_spacing: 3.0,
            rafter_spacing: 0.75,
            brace: 0.6,
            roof_dead: 0.5,
            actions: tpl_actions(),
        })
        .unwrap(),
    );
    let bar = |i, j| StructBar {
        name: String::new(),
        i,
        j,
        section: 0,
        hinge_i: false,
        hinge_j: false,
        roll_deg: 0.0,
        beta_y: 1.0,
        beta_z: 1.0,
        restraint_z: None,
        ltb_braced: false,
        end_i: Default::default(),
        end_j: Default::default(),
        tension_only: false,
        compression_only: false,
        ecc: None,
        opn: None,
    };
    inp.nodes = vec![
        Node {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        Node {
            x: 0.0,
            y: 0.0,
            z: 3.0,
        },
        Node {
            x: 2.0,
            y: 0.0,
            z: 3.0,
        },
    ];
    inp.bars = vec![bar(0, 1), bar(1, 2)];
    inp.supports = vec![Support {
        node: 0,
        ux: true,
        uy: true,
        uz: true,
        rx: true,
        ry: true,
        rz: true,
        ..Default::default()
    }];
    inp.surfaces = vec![];
    inp.self_weight = false;
    inp.node_loads = vec![StructNodeLoad {
        action: 0,
        node: 2,
        f: [0.0, 0.0, -10.0, 0.0, 0.0, 0.0],
    }];
    let planes = structure_node_planes(&inp, 1);
    assert_eq!(planes.len(), 1);
    let r = node_from_structure(&inp, 1, None, Node3dKind::Bolts).unwrap();
    let spec = &r.input.spec;
    assert_eq!(spec.members.len(), 2);
    // reazemul = stâlpul de sub nod; grinda trage nodul în jos cu 10 kN și M = 20 kNm
    let beam = 1 - spec.bearing;
    assert!((spec.members[spec.bearing].angle_deg.abs() - 90.0).abs() < 1e-6);
    let f = r.input.forces[0][beam];
    let m = &spec.members[beam];
    let (s, c) = m.angle_deg.to_radians().sin_cos();
    // forța în axele planului (u, w): n·e + v·perp(e)
    let fw = f.n * s + f.v * c;
    let fu = f.n * c - f.v * s;
    assert!(fu.abs() < 1e-6, "{f:?}");
    assert!((fw + 10.0).abs() < 1e-6, "{f:?}");
    // momentul pe nod din grindă: brațul (pe u) × forța în jos
    let arm_u = 2.0 * c;
    assert!(
        (f.m - arm_u * (-10.0)).abs() < 1e-6,
        "{f:?} unghi {}",
        m.angle_deg
    );
    // modulul de noduri îl poate calcula
    let rep = crate::joints::nodes::analyze_node(&r.input);
    assert!(!rep.cases.is_empty());
}

/// Stâlp continuu 2×60×160 cu gol de 60, cu o grindă 60×160 articulată pe el, la 3 m.
fn post_with_beam_in_the_gap() -> Structure3dInput {
    let mut inp = spaced_post(4.0, 5.0, 1);
    let at = |x, z| Node { x, y: 0.0, z };
    inp.nodes = vec![at(0.0, 0.0), at(0.0, 3.0), at(0.0, 4.0), at(2.0, 3.0)];
    let post = inp.bars[0].clone();
    let bar = |i, j, section, hinge_i| StructBar {
        i,
        j,
        section,
        hinge_i,
        ..post.clone()
    };
    inp.bars = vec![bar(0, 1, 0, false), bar(1, 2, 0, false), bar(1, 3, 1, true)];
    let beam = crate::structure3d::templates::group("Grindă", 60.0, 160.0, None);
    inp.sections.push(beam);
    inp.supports[1].node = 2;
    inp.supports.push(Support {
        node: 3,
        uy: true,
        uz: true,
        ..Default::default()
    });
    inp.node_loads[0].node = 2;
    inp.bar_loads = vec![StructBarLoad {
        bar: 2,
        action: 0,
        q1: -4.0,
        q2: None,
        a: 0.0,
        b: None,
        dir: Dir::Z,
        projected: false,
    }];
    inp
}

#[test]
fn beam_passes_between_the_pieces_of_a_spaced_post() {
    use crate::structure3d::nodes::{node_from_structure, structure_joints, Node3dKind};
    use wc_nodes::Link;
    let inp = post_with_beam_in_the_gap();
    // oricare ar fi alcătuirea cerută, grinda trece prin gol și se prinde cu buloane prin tot
    for kind in [Node3dKind::Plates, Node3dKind::Nails, Node3dKind::Bolts] {
        let r = node_from_structure(&inp, 1, None, kind).unwrap();
        let s = &r.input.spec;
        let post = &s.members[s.bearing];
        assert_eq!((post.b, post.pieces, post.gap), (60.0, 2, 60.0));
        assert!(s.plate.is_none() && s.rest.is_none());
        let beam = &s.members[1 - s.bearing];
        let g = beam.group.as_ref().unwrap();
        assert!(matches!(
            g.link,
            Link::Timber {
                double: true,
                center: true,
                ..
            }
        ));
        // grupul e centrat pe axa stâlpului
        assert!((beam.end + g.a3 + g.a1 * (g.per_row as f64 - 1.0) / 2.0).abs() < 1e-9);
        let rep = crate::joints::nodes::analyze_node(&r.input);
        assert_eq!(rep.groups[0].shear_planes, 2);
        assert!(rep.max_utilization <= 1.0 + 1e-9, "{}", rep.max_utilization);
        assert!(r.notes.iter().any(|n| n.contains("trece printre")));
    }
    let g = structure_joints(&inp, Node3dKind::Plates).unwrap();
    assert!(g.iter().any(|g| g.key.contains("2/60")));
    // o grindă mai lată decât golul nu intră: rămâne pe plăci, care nu se așază pe amândouă
    let mut wide = inp.clone();
    wide.sections[1].member.section.b = wc_common::units::mm(100.0);
    let r = node_from_structure(&wide, 1, None, Node3dKind::Plates).unwrap();
    assert!(r.input.spec.plate.is_some());
    assert!(crate::joints::nodes::analyze_node(&r.input).max_utilization > 1.0);
    // stâlpul rotit cu 90°: golul e în planul nodului
    let mut turned = inp.clone();
    turned.bars[0].roll_deg = 90.0;
    turned.bars[1].roll_deg = 90.0;
    let r = node_from_structure(&turned, 1, None, Node3dKind::Bolts).unwrap();
    assert!(r.input.spec.members.iter().all(|m| !m.split()));
    let post = &r.input.spec.members[r.input.spec.bearing];
    assert_eq!((post.b.round(), post.h.round()), (160.0, 120.0));
    assert!(r.notes.iter().any(|n| n.contains("pe înălțimea nodului")));
}

#[test]
fn rafters_sit_on_the_purlins() {
    use crate::joints::seat::{analyze_seat, structure_seats, SeatForceSet};
    use crate::structure3d::nodes::{structure_joints, Node3dKind};
    use wc_connections::seat::SeatPosition;
    let mut inp = input(
        garage(&GarageParams {
            length: 6.0,
            width: 3.5,
            height: 2.5,
            roof: GarageRoof::Duopitch,
            slope_deg: 25.0,
            post_spacing: 3.0,
            rafter_spacing: 1.5,
            brace: 0.6,
            roof_dead: 0.5,
            actions: tpl_actions(),
        })
        .unwrap(),
    );
    inp.self_weight = false;
    let seats = structure_seats(&inp).unwrap();
    // 5 perechi de căpriori; și cele 3 din dreptul stâlpilor stau tot pe pane
    let count = |p: SeatPosition| -> usize {
        seats
            .iter()
            .filter(|g| g.input.spec.position == p)
            .flat_map(|g| &g.loads)
            .map(|l| l.places.len())
            .sum()
    };
    assert_eq!(count(SeatPosition::Eave), 10);
    assert_eq!(count(SeatPosition::Ridge), 10);
    // doar jos, în planul cadrelor cu popă, căpriorul trebuie să poată luneca
    let frames = |p: SeatPosition| {
        seats
            .iter()
            .filter(|g| g.input.spec.position == p)
            .flat_map(|g| g.loads.iter().flat_map(|l| &l.places))
            .filter(|x| x.frame)
            .count()
    };
    assert_eq!(frames(SeatPosition::Eave), 6);
    assert_eq!(frames(SeatPosition::Ridge), 0);
    // tot acoperișul ajunge pe pane prin reazeme: 6 m × 0,5 kN/m²
    let sum: f64 = seats
        .iter()
        .flat_map(|g| &g.loads)
        .map(|l| l.forces[0].fv * l.places.len() as f64)
        .sum();
    let area = 6.0 * 3.5 / 25f64.to_radians().cos();
    assert!(
        (sum - 0.5 * area).abs() < 0.02 * area,
        "{sum} / {}",
        0.5 * area
    );
    // u = z × n merge spre streașină: în afara coamei
    for (g, p) in seats.iter().flat_map(|g| {
        g.loads
            .iter()
            .flat_map(move |l| l.places.iter().map(move |p| (g, p)))
    }) {
        let out = [-p.normal[1], p.normal[0]];
        let b = &inp.bars[p.bars[0]];
        let o = if b.i == p.node { b.j } else { b.i };
        let (a, c) = (inp.nodes[p.node].v(), inp.nodes[o].v());
        let toward = out[0] * (c[0] - a[0]) + out[1] * (c[1] - a[1]);
        assert_eq!(toward > 0.0, g.input.spec.position == SeatPosition::Ridge);
    }
    // căpriorii pot luneca jos ca un șurub Ø8: popa duce coama, apăsată pe ea
    let mut slip = inp.clone();
    for p in seats
        .iter()
        .filter(|g| g.input.spec.position == SeatPosition::Eave)
        .flat_map(|g| g.loads.iter().flat_map(|l| &l.places))
    {
        let b = &mut slip.bars[p.bars[0]];
        if b.i == p.node {
            b.end_i.ux = Some(3.0);
        } else {
            b.end_j.ux = Some(3.0);
        }
    }
    // niciun căprior nu mai e prins cu plăcuțe, iar panele stau pe stâlpi și pe popi prin contact
    let groups = structure_joints(&slip, Node3dKind::Plates).unwrap();
    let mut rests = 0;
    for g in &groups {
        assert!(g.vertical, "{}", g.key);
        let s = &g.joint.input.spec;
        assert!(s.members.iter().all(|m| !m.name.starts_with("Căprior")));
        let Some(r) = s.rest else { continue };
        assert!((s.members[r.post].angle_deg.abs() - 90.0).abs() < 1e-6);
        for l in &g.loads {
            let f = &l.forces[0];
            // popa apasă pe grinda transversală; sus, contrafișele pot ridica puțin pana de pe ea
            let tie = s.members.iter().any(|m| m.name.contains("transversală"));
            assert!(
                f[r.post].p > if tie { 0.0 } else { -1.0 },
                "{} {f:?}",
                g.key
            );
            assert!(f.iter().enumerate().all(|(i, x)| i == r.post || x.p == 0.0));
            rests += l.places.len();
        }
    }
    // 6 stâlpi, 3 popi pe grinda transversală și 3 sub coamă
    assert_eq!(rests, 12);
    // toate reazemele grupului intră în calcul
    let g = &seats[0];
    let mut i = g.input.clone();
    i.others = g.loads[1..]
        .iter()
        .map(|l| SeatForceSet {
            name: "alt".into(),
            forces: l.forces.clone(),
        })
        .collect();
    let one = analyze_seat(&g.input).cases.len();
    assert_eq!(analyze_seat(&i).cases.len(), one * g.loads.len());
}

#[test]
fn hip_rafters_sit_on_the_corner_of_the_ring() {
    use crate::joints::seat::structure_seats;
    use crate::structure3d::nodes::{structure_joints, Node3dKind};
    use wc_connections::seat::SeatPosition;
    for sides in [4, 6, 8] {
        let mut inp = input(
            gazebo(&GazeboParams {
                sides,
                radius: 2.0,
                height: 2.3,
                slope_deg: 30.0,
                brace: 0.5,
                roof_dead: 0.4,
                actions: tpl_actions(),
            })
            .unwrap(),
        );
        inp.self_weight = false;
        let seats = structure_seats(&inp).unwrap();
        let places: Vec<_> = seats
            .iter()
            .flat_map(|g| g.loads.iter().flat_map(|l| &l.places))
            .collect();
        assert_eq!(places.len(), sides);
        assert!(seats
            .iter()
            .all(|g| g.input.spec.position == SeatPosition::Eave && g.key.contains("la colț")));
        // tot acoperișul coboară prin crestături: aria în plan / cos(panta feței)
        let sum: f64 = seats
            .iter()
            .flat_map(|g| &g.loads)
            .map(|l| l.forces[0].fv * l.places.len() as f64)
            .sum();
        let n = sides as f64;
        let area = n / 2.0 * 4.0 * (std::f64::consts::TAU / n).sin() / 30f64.to_radians().cos();
        // o parte din fâșiile de la streașină intră direct în cosoroabă
        assert!(sum > 0.0 && sum < 0.4 * area * 1.001, "{sum} / {area}");
        // stâlpul nu mai prinde căpriorul, iar cosoroabele stau pe el
        let groups = structure_joints(&inp, Node3dKind::Plates).unwrap();
        let tops: Vec<usize> = places.iter().map(|p| p.node).collect();
        let mut rests = 0;
        for g in &groups {
            let at_top = g
                .loads
                .iter()
                .flat_map(|l| &l.places)
                .filter(|p| tops.contains(&p.node))
                .count();
            if at_top > 0 {
                let s = &g.joint.input.spec;
                assert!(s.members.iter().all(|m| !m.name.starts_with("Căprior")));
                assert!(s.rest.is_some(), "{}", g.key);
                rests += at_top;
            }
        }
        assert_eq!(rests, 2 * sides);
    }
}

#[test]
fn tied_rafter_and_collar_put_only_their_sum_on_the_purlin() {
    use crate::joints::seat::structure_seats;
    use crate::structure3d::library::{mansard, MansardParams};
    use crate::structure3d::nodes::{structure_joints, Node3dKind};
    let inp = input(
        mansard(&MansardParams {
            length: 6.0,
            span: 8.0,
            break_height: 2.6,
            lower_slope_deg: 70.0,
            upper_slope_deg: 30.0,
            rafter_spacing: 1.0,
            frame_spacing: 3.0,
            brace: 0.7,
            roof_dead: 0.6,
            ceiling_dead: 0.3,
            actions: tpl_actions(),
        })
        .unwrap(),
    );
    let seats = structure_seats(&inp).unwrap();
    assert!(!seats.is_empty());
    for g in &seats {
        for l in &g.loads {
            // cleștele, căpriorul de sus și cel de jos
            assert!(l.places.iter().all(|p| p.bars.len() == 3), "{}", g.key);
            // împingerea căpriorului de sus se închide prin clește; pe pană rămâne doar ce aduce
            // căpriorul de jos din încărcarea lui
            for f in &l.forces {
                assert!(f.fh.abs() < 1.0, "{} {f:?}", g.key);
            }
        }
    }
    // nicio îmbinare a penei cu căpriorii în plan înclinat
    let groups = structure_joints(&inp, Node3dKind::Plates).unwrap();
    for p in groups.iter().flat_map(|g| &g.loads).flat_map(|l| &l.places) {
        assert!(p.normal[2].abs() < 1e-3, "{p:?}");
    }
}

#[test]
fn identical_nodes_are_grouped_and_keep_their_own_utilization() {
    use crate::joints::nodes::{analyze_node, ForceSet};
    use crate::structure3d::nodes::{node_from_structure, structure_joints, Node3dKind};
    let inp = input(
        garage(&GarageParams {
            length: 6.0,
            width: 3.5,
            height: 2.5,
            roof: GarageRoof::Duopitch,
            slope_deg: 25.0,
            post_spacing: 3.0,
            rafter_spacing: 1.5,
            brace: 0.6,
            roof_dead: 0.5,
            actions: tpl_actions(),
        })
        .unwrap(),
    );
    let groups = structure_joints(&inp, Node3dKind::Plates).unwrap();
    let places: usize = groups
        .iter()
        .flat_map(|g| &g.loads)
        .map(|l| l.places.len())
        .sum();
    assert!(groups.len() * 3 < places, "{} / {places}", groups.len());
    // fiecare bară e prinsă la fiecare capăt unde se întâlnește cu altele, în nod sau pe pană
    let seats = crate::joints::seat::structure_seats(&inp).unwrap();
    for n in 0..inp.nodes.len() {
        let bars = inp.bars.iter().filter(|b| b.i == n || b.j == n).count();
        let has = groups
            .iter()
            .flat_map(|g| g.loads.iter().flat_map(|l| &l.places))
            .any(|p| p.node == n)
            || seats
                .iter()
                .any(|g| g.loads.iter().any(|l| l.places.iter().any(|p| p.node == n)));
        assert!(has || bars < 3, "nodul {} cu {bars} bare", n + 1);
    }
    for g in &groups {
        let mut all = g.joint.input.clone();
        // placa rigidă: aici contează doar tijele, iar rețeaua FE e lentă în modul de test
        all.spec.plate.as_mut().unwrap().fe = false;
        let rest = g.loads[1..].iter().map(|l| ForceSet {
            name: format!("N{}", l.places[0].node + 1),
            forces: l.forces.clone(),
        });
        all.others = rest.collect();
        let r = analyze_node(&all);
        let per = r.cases.len() / g.loads.len();
        for (k, l) in g.loads.iter().enumerate() {
            let u = r.cases[k * per..(k + 1) * per]
                .iter()
                .map(|c| c.utilization)
                .fold(0.0, f64::max);
            // aceeași utilizare ca nodul calculat singur, în planul lui
            for p in l.places.iter().take(2) {
                let mut own =
                    node_from_structure(&inp, p.node, Some(p.normal), Node3dKind::Plates).unwrap();
                own.input.spec.plate.as_mut().unwrap().fe = false;
                let v = analyze_node(&own.input)
                    .cases
                    .iter()
                    .map(|c| c.utilization)
                    .fold(0.0, f64::max);
                assert!(
                    (u.is_infinite() && v.is_infinite()) || (u - v).abs() < 0.02 * v.max(0.1),
                    "{} nodul {}: {u} / {v}",
                    g.key,
                    p.node + 1
                );
            }
        }
    }
}

#[test]
fn rotated_bars_give_the_same_joints_as_swapped_sections() {
    use crate::joints::seat::structure_seats;
    use crate::structure3d::nodes::{structure_joints, Node3dKind};
    // fiecare bară rotită cu 90° și cu b, h schimbate între ele e aceeași structură
    let mut inp = input(
        garage(&GarageParams {
            length: 6.0,
            width: 3.5,
            height: 2.5,
            roof: GarageRoof::Duopitch,
            slope_deg: 25.0,
            post_spacing: 3.0,
            rafter_spacing: 1.5,
            brace: 0.6,
            roof_dead: 0.5,
            actions: tpl_actions(),
        })
        .unwrap(),
    );
    inp.sections[0].member.section.b = wc_common::units::mm(120.0);
    let mut turned = inp.clone();
    for g in &mut turned.sections {
        let s = &mut g.member.section;
        std::mem::swap(&mut s.b, &mut s.h);
    }
    for b in &mut turned.bars {
        b.roll_deg += 90.0;
    }
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let (a, b) = (
        structure_joints(&inp, Node3dKind::Plates).unwrap(),
        structure_joints(&turned, Node3dKind::Plates).unwrap(),
    );
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.key, y.key);
        assert_eq!(x.loads.len(), y.loads.len());
        for (l, m) in x.loads.iter().zip(&y.loads) {
            for (f, g) in l.forces.iter().flatten().zip(m.forces.iter().flatten()) {
                assert!(
                    near(f.n, g.n) && near(f.v, g.v) && near(f.m, g.m) && near(f.p, g.p),
                    "{} {f:?} {g:?}",
                    x.key
                );
            }
        }
    }
    let (a, b) = (
        structure_seats(&inp).unwrap(),
        structure_seats(&turned).unwrap(),
    );
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.key, y.key);
        for (l, m) in x.loads.iter().zip(&y.loads) {
            for (f, g) in l.forces.iter().zip(&m.forces) {
                let same = f.row().iter().zip(g.row()).all(|(p, q)| near(*p, q));
                assert!(same, "{} {f:?} {g:?}", x.key);
            }
        }
    }
}

#[test]
fn joint_takes_the_section_as_it_lies() {
    use crate::structure3d::nodes::{node_from_structure, Node3dKind};
    let corner = |x: f64, y: f64| {
        let nodes = vec![[0.0, 0.0, 0.0], [0.0, 0.0, 3.0], [x, y, 3.0]];
        let mut inp = plain(100.0, 200.0, nodes, &[(0, 1), (1, 2)]);
        inp.supports = vec![Support {
            node: 0,
            ux: true,
            uy: true,
            uz: true,
            rx: true,
            ry: true,
            rz: true,
            ..Default::default()
        }];
        inp
    };
    // (stâlp, grindă): (b pe grosimea nodului, h în planul lui), și notele despre rotire
    let sizes = |inp: &Structure3dInput| {
        let r = node_from_structure(inp, 1, None, Node3dKind::Bolts).unwrap();
        let s = &r.input.spec;
        let m = |i: usize| (s.members[i].b.round(), s.members[i].h.round());
        let skew = r.notes.iter().filter(|n| n.contains("e rotită cu")).count();
        (m(s.bearing), m(1 - s.bearing), skew)
    };
    let (edge, flat) = ((100.0, 200.0), (200.0, 100.0));
    let mut x = corner(2.0, 0.0);
    assert_eq!(sizes(&x), (edge, edge, 0));
    x.bars[1].roll_deg = 90.0;
    assert_eq!(sizes(&x), (edge, flat, 0));
    x.bars[1].roll_deg = 30.0;
    assert_eq!(sizes(&x), (edge, edge, 1));
    // stâlpul nerotit are h pe X: în planul Y–Z se vede pe lat
    let mut y = corner(0.0, 2.0);
    assert_eq!(sizes(&y), (flat, edge, 0));
    y.bars[0].roll_deg = 90.0;
    assert_eq!(sizes(&y), (edge, edge, 0));
    // două bare în prelungire, una pe cant și una pe lat, nu sunt o singură piesă
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 3.0],
        [2.0, 0.0, 3.0],
        [-2.0, 0.0, 3.0],
    ];
    let mut t = plain(100.0, 200.0, nodes, &[(0, 1), (1, 2), (3, 1)]);
    t.supports = x.supports.clone();
    let count = |t: &Structure3dInput| {
        let r = node_from_structure(t, 1, None, Node3dKind::Bolts).unwrap();
        r.input.spec.members.len()
    };
    assert_eq!(count(&t), 2);
    t.bars[2].roll_deg = 90.0;
    assert_eq!(count(&t), 3);
}

/// Model cu o singură grupă de secțiuni b×h și bare între nodurile date (reazemele și încărcările
/// se pun de test).
fn plain(b: f64, h: f64, nodes: Vec<[f64; 3]>, bars: &[(usize, usize)]) -> Structure3dInput {
    let p = GarageParams {
        length: 6.0,
        width: 3.5,
        height: 2.5,
        roof: GarageRoof::Duopitch,
        slope_deg: 25.0,
        post_spacing: 3.0,
        rafter_spacing: 0.75,
        brace: 0.6,
        roof_dead: 0.5,
        actions: tpl_actions(),
    };
    let mut inp = input(garage(&p).unwrap());
    let proto = StructBar {
        hinge_i: false,
        hinge_j: false,
        section: 0,
        ..inp.bars[0].clone()
    };
    inp.surfaces.clear();
    inp.supports.clear();
    inp.sections.truncate(1);
    inp.sections[0].sls = Some(DeflectionCategory::RaftersAndPurlins);
    inp.sections[0].member.section.b = wc_common::units::mm(b);
    inp.sections[0].member.section.h = wc_common::units::mm(h);
    inp.nodes = nodes
        .into_iter()
        .map(|[x, y, z]| Node { x, y, z })
        .collect();
    inp.bars = bars
        .iter()
        .map(|&(i, j)| StructBar {
            i,
            j,
            ..proto.clone()
        })
        .collect();
    inp
}

fn beam5(n: usize, reversed: bool) -> Structure3dAnalysis {
    let nodes = (0..=n)
        .map(|k| [5.0 * k as f64 / n as f64, 0.0, 3.0])
        .collect();
    let bars: Vec<_> = (0..n)
        .map(|k| {
            if reversed && k % 2 == 1 {
                (k + 1, k)
            } else {
                (k, k + 1)
            }
        })
        .collect();
    let mut inp = plain(80.0, 200.0, nodes, &bars);
    let mut s0 = Support::pinned(0);
    s0.rx = true;
    let mut s1 = Support::pinned(n);
    s1.ux = false;
    inp.supports = vec![s0, s1];
    inp.bar_loads = (0..n)
        .map(|bar| StructBarLoad {
            action: 1,
            bar,
            q1: -1.5,
            q2: None,
            a: 0.0,
            b: None,
            dir: Dir::Z,
            projected: false,
        })
        .collect();
    analyze_structure3d(&inp).unwrap()
}

fn max_sls(r: &Structure3dAnalysis) -> f64 {
    r.bars.iter().map(|b| b.sls_utilization).fold(0.0, f64::max)
}

/// O grindă împărțită în noduri dă aceleași verificări ca grinda dintr-o bucată.
#[test]
fn split_beam_equals_single_beam() {
    let one = beam5(1, false);
    for r in [beam5(4, false), beam5(4, true)] {
        assert_eq!(r.elements.len(), 1);
        for b in &r.bars {
            assert!((b.l_ltb.unwrap() - 5.0).abs() < 1e-9);
            assert!((b.sls_span - 5.0).abs() < 1e-9);
        }
        assert!((r.max_utilization - one.max_utilization).abs() < 1e-3);
        assert!((max_sls(&r) - max_sls(&one)).abs() < 1e-3 * max_sls(&one));
    }
}

fn post4(n: usize, extra: &[(usize, [f64; 3])]) -> Structure3dAnalysis {
    let mut nodes: Vec<[f64; 3]> = (0..=n)
        .map(|k| [0.0, 0.0, 4.0 * k as f64 / n as f64])
        .collect();
    let mut bars: Vec<_> = (0..n).map(|k| (k, k + 1)).collect();
    for (k, p) in extra {
        bars.push((*k, nodes.len()));
        nodes.push(*p);
    }
    let nn = nodes.len();
    let mut inp = plain(100.0, 100.0, nodes, &bars);
    for b in inp.bars[n..].iter_mut() {
        b.hinge_i = true;
        b.hinge_j = true;
    }
    let mut s0 = Support::pinned(0);
    s0.rz = true;
    let mut s1 = Support::pinned(n);
    s1.uz = false;
    inp.supports = vec![s0, s1];
    inp.supports.extend((n + 1..nn).map(Support::pinned));
    inp.node_loads = vec![StructNodeLoad {
        action: 1,
        node: n,
        f: [0.0, 0.0, -20.0, 0.0, 0.0, 0.0],
    }];
    analyze_structure3d(&inp).unwrap()
}

/// Stâlp comprimat împărțit în noduri: flambajul pe toată lungimea; un șpraiț la mijloc, fixat,
/// îl ține doar pe direcția lui.
#[test]
fn split_post_buckling_lengths() {
    let one = post4(1, &[]);
    let four = post4(4, &[]);
    assert!((one.max_utilization - four.max_utilization).abs() < 1e-3);
    // z local al stâlpului = X; șpraițul pe X împiedică flambajul y-y
    let strut = post4(4, &[(2, [1.5, 0.0, 2.0])]);
    for b in &strut.bars[..4] {
        assert!((b.l_y - 2.0).abs() < 1e-9, "l_y {}", b.l_y);
        assert!((b.l_z - 4.0).abs() < 1e-9, "l_z {}", b.l_z);
    }
    // o piesă în consolă, neprinsă la capătul celălalt, nu ține nimic
    let nodes: Vec<[f64; 3]> = vec![
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 2.0],
        [0.0, 0.0, 4.0],
        [0.5, 0.0, 2.0],
    ];
    let mut inp = plain(100.0, 100.0, nodes, &[(0, 1), (1, 2), (1, 3)]);
    let mut s0 = Support::pinned(0);
    s0.rz = true;
    let mut s1 = Support::pinned(2);
    s1.uz = false;
    inp.supports = vec![s0, s1];
    inp.node_loads = vec![StructNodeLoad {
        action: 1,
        node: 2,
        f: [0.0, 0.0, -20.0, 0.0, 0.0, 0.0],
    }];
    let r = analyze_structure3d(&inp).unwrap();

    assert!((r.bars[0].l_y - 4.0).abs() < 1e-9);
    assert!((r.bars[0].l_z - 4.0).abs() < 1e-9);
}

/// Doi stâlpi legați între ei la mijloc flambează împreună: legătura nu e reazem lateral.
#[test]
fn linked_posts_do_not_brace_each_other() {
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 2.0],
        [0.0, 0.0, 4.0],
        [2.0, 0.0, 0.0],
        [2.0, 0.0, 2.0],
        [2.0, 0.0, 4.0],
    ];
    let mut inp = plain(
        100.0,
        100.0,
        nodes,
        &[(0, 1), (1, 2), (3, 4), (4, 5), (1, 4)],
    );
    inp.bars[4].hinge_i = true;
    inp.bars[4].hinge_j = true;
    for n in [0, 3] {
        let mut s = Support::pinned(n);
        s.rz = true;
        inp.supports.push(s);
    }
    for n in [2, 5] {
        let mut s = Support::pinned(n);
        s.uz = false;
        inp.supports.push(s);
        inp.node_loads.push(StructNodeLoad {
            action: 1,
            node: n,
            f: [0.0, 0.0, -20.0, 0.0, 0.0, 0.0],
        });
    }
    let r = analyze_structure3d(&inp).unwrap();

    for b in &r.bars[..4] {
        assert!((b.l_y - 4.0).abs() < 1e-9, "{}", b.l_y);
    }
}

/// Pana de streașină a garajului (împărțită la căpriori și contrafișe): săgeata se verifică între
/// stâlpi / contrafișe, nu între căpriori.
#[test]
fn garage_purlin_spans_between_posts() {
    let p = GarageParams {
        length: 6.0,
        width: 3.5,
        height: 2.5,
        roof: GarageRoof::Duopitch,
        slope_deg: 25.0,
        post_spacing: 3.0,
        rafter_spacing: 0.75,
        brace: 0.6,
        roof_dead: 0.5,
        actions: tpl_actions(),
    };
    let inp = input(garage(&p).unwrap());
    let r = analyze_structure3d(&inp).unwrap();
    let mid = inp
        .bars
        .iter()
        .zip(&r.bars)
        .filter(|(b, _)| b.name.starts_with("Pană streașină"))
        .map(|(_, c)| c.sls_span)
        .fold(0.0, f64::max);
    assert!(mid >= 1.8 - 1e-9, "{mid}");
}

/// Suprafață suptă de vânt pe reazeme care doar apasă: apare avertizarea de smulgere și reacțiunea
/// în jos dispare; la reazemele obișnuite rămâne tracțiunea.
#[test]
fn wind_uplift_needs_anchor() {
    let run = |only: bool| {
        let mut inp = plain(
            100.0,
            200.0,
            vec![[0.0, 0.0, 3.0], [5.0, 0.0, 3.0]],
            &[(0, 1)],
        );
        let mut s0 = Support::pinned(0);
        s0.rx = true;
        let mut s1 = Support::pinned(1);
        s0.compression_only = only;
        s1.compression_only = only;
        inp.supports = vec![s0, s1];
        inp.bar_loads = vec![StructBarLoad {
            action: 3,
            bar: 0,
            q1: 2.0,
            q2: None,
            a: 0.0,
            b: None,
            dir: Dir::Z,
            projected: false,
        }];
        analyze_structure3d(&inp).unwrap()
    };
    let (held, free) = (run(false), run(true));
    assert!(held.reactions[0].min[2] < -3.0);
    assert!(held.combo_lifted.is_empty() && held.warnings.is_empty());
    assert!(free.reactions[0].min[2] >= 0.0);
    assert!(free.combo_lifted.iter().any(|l| l.contains(&0)));
    assert!(
        free.warnings.iter().any(|w| w.contains("ancoraj")),
        "{:?}",
        free.warnings
    );
}

/// Acoperiș plan 4×4 m pe 5 grinzi la 1 m (pe X), cu încărcările și golurile date.
fn deck(loads: Vec<ZonedLoad>, openings: Vec<Opening>) -> Structure3dAnalysis {
    let mut nodes = Vec::new();
    let mut bars = Vec::new();
    for k in 0..5 {
        nodes.push([0.0, k as f64, 3.0]);
        nodes.push([4.0, k as f64, 3.0]);
        bars.push((2 * k, 2 * k + 1));
    }
    let mut inp = plain(80.0, 200.0, nodes, &bars);
    for k in 0..5 {
        let mut s = Support::pinned(2 * k);
        s.rx = true;
        inp.supports.push(s);
        inp.supports.push(Support::pinned(2 * k + 1));
    }
    inp.self_weight = false;
    inp.surfaces = vec![Surface {
        bracing: None,
        name: "A".into(),
        nodes: vec![0, 1, 9, 8],
        carriers: None,
        loads,
        openings,
    }];
    analyze_structure3d(&inp).unwrap()
}

fn area(value: f64) -> SurfaceLoad {
    SurfaceLoad::Area {
        action: 0,
        value,
        projected: false,
    }
}

#[test]
fn surface_openings_zones_and_points() {
    let hole = |glazed| Opening {
        name: "coș".into(),
        rect: Rect {
            x: 1.03,
            y: 1.51,
            w: 0.77,
            h: 1.13,
        },
        glazed,
    };
    let ah = 0.77 * 1.13;
    let normal = SurfaceLoad::Normal {
        action: 1,
        value: 2.0,
    };
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-3 * b.abs().max(1.0), "{a} vs {b}");
    // gol: nimic nu mai apasă pe el; fereastră: doar învelitoarea lipsește
    let r = deck(vec![area(1.0).into(), normal.into()], vec![hole(false)]);
    close(r.surfaces[0].openings, ah);
    close(sum_fz(&r, 0), 16.0 - ah);
    close(sum_fz(&r, 1), 2.0 * (16.0 - ah));
    let r = deck(vec![area(1.0).into(), normal.into()], vec![hole(true)]);
    close(sum_fz(&r, 0), 16.0 - ah);
    close(sum_fz(&r, 1), 32.0);
    // zonă: 1,6 × 1,0 m pe jumătatea de la x = 0; momentul față de capete e cel al zonei
    let zone = Rect {
        x: 0.4,
        y: 1.5,
        w: 1.6,
        h: 1.0,
    };
    let r = deck(
        vec![ZonedLoad {
            load: area(3.0),
            zone: Some(zone),
        }],
        vec![hole(true)],
    );
    close(sum_fz(&r, 0), 3.0 * 1.6);
    // toată zona e mai aproape de grinda din mijloc (y = 2)
    let f = |n: usize| r.reactions.iter().find(|x| x.node == n).unwrap().per_action[0][2];
    close(f(4) + f(5), 4.8);
    // centrul zonei la x = 1,2 m din 4
    assert!((f(5) - 4.8 * 1.2 / 4.0).abs() < 0.05, "{}", f(5));
    // forță concentrată la y = 1,25: 75% pe grinda de la y = 1, 25% pe cea de la y = 2
    let r = deck(
        vec![SurfaceLoad::Point {
            action: 0,
            value: 2.0,
            x: 1.0,
            y: 1.25,
        }
        .into()],
        vec![],
    );
    let f = |n: usize| r.reactions.iter().find(|x| x.node == n).unwrap().per_action[0][2];
    close(f(2), 2.0 * 0.75 * 0.75);
    close(f(3), 2.0 * 0.75 * 0.25);
    close(f(4) + f(5), 0.5);
}

/// Doi stâlpi de 3 m, 120×120, cu 20 kN fiecare, legați sus de o grindă pe X.
fn portal(fixed: bool, bars: &[(usize, usize)], extra: Vec<[f64; 3]>) -> Structure3dInput {
    let mut nodes = vec![
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 3.0],
        [3.0, 0.0, 0.0],
        [3.0, 0.0, 3.0],
    ];
    nodes.extend(extra);
    let mut all = vec![(0, 1), (2, 3), (1, 3)];
    all.extend(bars);
    let mut inp = plain(120.0, 120.0, nodes, &all);
    inp.self_weight = false;
    for b in inp.bars[2..].iter_mut() {
        b.hinge_i = true;
        b.hinge_j = true;
    }
    let base = |n: usize| {
        if fixed {
            Support::fixed(n)
        } else {
            let mut s = Support::pinned(n);
            s.rz = true;
            s
        }
    };
    inp.supports = vec![base(0), base(2)];
    // pe Y vârfurile sunt ținute
    for n in [1, 3] {
        let mut s = Support::pinned(n);
        (s.ux, s.uz) = (false, false);
        inp.supports.push(s);
    }
    inp.node_loads = [1, 3]
        .map(|node| StructNodeLoad {
            action: 1,
            node,
            f: [0.0, 0.0, -20.0, 0.0, 0.0, 0.0],
        })
        .to_vec();
    inp
}

/// Stâlpi încastrați jos, liberi pe X: consolă, β = 2. Cu o diagonală capetele sunt ținute.
#[test]
fn sway_posts_need_larger_beta() {
    let r = analyze_structure3d(&portal(true, &[], vec![])).unwrap();
    assert_eq!(r.sway_posts.len(), 2, "{:?}", r.sway_posts);
    for s in &r.sway_posts {
        assert!(s.dir == 0 && s.strong);
        assert!((s.beta - 2.0).abs() < 0.03, "β {}", s.beta);
    }
    let mut inp = portal(true, &[], vec![]);
    for b in inp.bars[..2].iter_mut() {
        b.beta_y = 2.0;
    }
    assert!(analyze_structure3d(&inp).unwrap().sway_posts.is_empty());
    let r = analyze_structure3d(&portal(false, &[(0, 3)], vec![])).unwrap();
    assert!(r.sway_posts.is_empty(), "{:?}", r.sway_posts);
}

/// Garajul cu stâlpi zvelți e ținut lateral doar de contrafișe: stâlpii din mijloc sunt deplasabili.
#[test]
fn garage_on_knee_braces_sways() {
    let r = analyze_structure3d(&slender_garage()).unwrap();
    // pe Y cadrul din mijloc duce de două ori mai mult; în rest efectele de ordinul 2 sunt sub 10%
    let posts: Vec<usize> = r.sway_posts.iter().map(|s| s.element).collect();
    assert_eq!(posts, [1, 4]);
    for s in &r.sway_posts {
        assert!(s.dir == 1 && !s.strong && s.beta > 1.6 && s.beta < 2.1);
    }
}

fn osb(sides: usize) -> PanelBracing {
    PanelBracing {
        panel: wc_connections::panel::Sheathing {
            kind: wc_connections::panel::PanelKind::Osb3,
            t: 12.0,
            rho_k: 600.0,
            fastener: wc_connections::fastener::Fastener::new(
                wc_connections::fastener::FastenerKind::NailRing,
                2.8,
                60.0,
                600.0,
            ),
        },
        sides,
        spacing: 150.0,
        sheet_b: 1.25,
        sheet_h: 2.5,
        rib_spacing: 0.625,
    }
}

/// Un cadru articulat cu 5 kN pe orizontală stă doar datorită plăcii; fluxul e F/b, capacitatea
/// ca la metoda A din modulul de pereți, iar deplasarea ca din formula de energie.
#[test]
fn osb_wall_braces_frame() {
    let make = |br: Option<PanelBracing>| {
        let mut inp = portal(false, &[], vec![]);
        inp.surfaces = vec![Surface {
            name: "Perete".into(),
            nodes: vec![0, 2, 3, 1],
            carriers: None,
            loads: vec![],
            openings: vec![],
            bracing: br,
        }];
        inp.node_loads[0].f[0] = 5.0;
        inp
    };
    let f = wc_actions::combinations::uls(&make(None).actions)
        .iter()
        .map(|c| c.factors[1].abs())
        .fold(0.0, f64::max);
    let r = analyze_structure3d(&make(Some(osb(1)))).unwrap();
    let p = &r.panels[0];
    assert!((p.v_ed - f * 5.0 / 3.0).abs() < 1e-3, "{p:?}");
    // la ordinul 2 fluxul crește puțin și structura rămâne stabilă
    let mut so = make(Some(osb(1)));
    so.second_order = true;
    let so = analyze_structure3d(&so).unwrap();
    assert!(so.stability.unwrap().unstable.is_empty());
    assert!(so.panels[0].v_ed >= p.v_ed && so.panels[0].v_ed < 1.1 * p.v_ed);
    let two = analyze_structure3d(&make(Some(osb(2)))).unwrap();
    assert!((two.panels[0].v_rd / p.v_rd - 2.0).abs() < 1e-9);
    assert!((two.panels[0].gt / p.gt - 2.0).abs() < 1e-9);
    // (Gt)ef de mână: foi 1,25 × 2,5 m, OSB 12 mm, cuie Ø2,8 la 150 mm, C24 (ρm = 420)
    let kser = 420f64.powf(1.5) * 2.8f64.powf(0.8) / 30.0;
    let gt = 1.0 / (1.0 / (1080.0 * 12.0) + 2.0 * 3750.0 * 150.0 / (kser * 1250.0 * 2500.0));
    assert!((p.gt - gt).abs() < 1e-6 * gt, "{} {gt}", p.gt);
    // ci = 1,25/1,5 la peretele de 3 m
    let ci = p.checks[0]
        .values
        .iter()
        .find(|x| x.symbol == "ci")
        .unwrap();
    assert!((ci.value - 1.25 / 1.5).abs() < 1e-9);
    assert!(r.sway_posts.is_empty(), "{:?}", r.sway_posts);
    // cu un gol în perete placa nu mai lucrează: structura e mecanism
    let mut inp = make(Some(osb(1)));
    inp.surfaces[0].openings.push(Opening {
        name: "ușă".into(),
        rect: Rect {
            x: 1.0,
            y: 0.0,
            w: 0.9,
            h: 2.1,
        },
        glazed: false,
    });
    assert!(analyze_structure3d(&inp).is_err());
    assert!(analyze_structure3d(&make(None)).is_err());
}

/// Astereala OSB de pe un garaj ține căpriorii lateral și micșorează deplasarea pe lungime.
#[test]
fn osb_roof_on_garage() {
    let mut t = garage_default();
    for s in t.surfaces.iter_mut() {
        s.bracing = Some(osb(1));
    }
    let r = analyze_structure3d(&input(t)).unwrap();
    assert!(!r.panels.is_empty() && r.panels.iter().all(|p| p.idle.is_none()));
    assert!(r.panels.iter().all(|p| p.gt > 500.0 && p.utilization < 1.2));
    let rafter = r
        .bars
        .iter()
        .zip(&input(garage_default()).bars)
        .find(|(_, b)| b.name.starts_with("Căprior"))
        .unwrap()
        .0;
    assert!(rafter.l_z < 0.02, "{}", rafter.l_z);
}

fn garage_default() -> TemplateModel {
    garage(&GarageParams {
        length: 6.0,
        width: 3.5,
        height: 2.5,
        roof: GarageRoof::Duopitch,
        slope_deg: 25.0,
        post_spacing: 3.0,
        rafter_spacing: 0.75,
        brace: 0.6,
        roof_dead: 0.5,
        actions: tpl_actions(),
    })
    .unwrap()
}

mod climate;
mod walls;

#[test]
fn results_per_case_and_sls_combinations() {
    let inp = slender_garage();
    let r = analyze_structure3d(&inp).unwrap();
    // combinațiile SLS: caracteristice și cvasipermanente, cu factorii pe aceleași acțiuni
    assert!(r
        .sls_combos
        .iter()
        .any(|c| c.kind == wc_actions::CombinationKind::SlsCharacteristic));
    assert!(r
        .sls_combos
        .iter()
        .any(|c| c.kind == wc_actions::CombinationKind::SlsQuasiPermanent));
    assert!(r
        .sls_combos
        .iter()
        .all(|c| c.factors.len() == r.actions.len()));
    // fără îmbinări semi-rigide, rigiditățile de la SLS sunt cele de la SLU
    assert!(r.cases_sls.is_none());
    // pe ipoteza permanentă, reacțiunile verticale țin greutatea proprie și încărcările ei
    let fz: f64 = r.cases[0].reactions.iter().map(|x| x.f[2]).sum();
    assert!(fz > r.self_weight, "{fz} {}", r.self_weight);
    // cu o îmbinare semi-rigidă, ipotezele au și rezultatele cu Kser
    let mut semi = inp.clone();
    semi.bars[0].end_j.ry = Some(500.0);
    let s = analyze_structure3d(&semi).unwrap();
    assert_eq!(s.cases_sls.as_ref().map(|c| c.len()), Some(s.cases.len()));
}

/// Grindă de oțel IPE 240, S235, de 5 m, simplu rezemată, cu 6 kN/m din zăpadă.
fn steel_beam5() -> Structure3dInput {
    let mut inp = plain(
        80.0,
        200.0,
        vec![[0.0, 0.0, 3.0], [5.0, 0.0, 3.0]],
        &[(0, 1)],
    );
    inp.sections[0].steel = Some(SteelSection {
        profile: "IPE 240".into(),
        grade: wc_steel::SteelGrade::S235,
    });
    let mut s0 = Support::pinned(0);
    s0.rx = true;
    let mut s1 = Support::pinned(1);
    s1.ux = false;
    inp.supports = vec![s0, s1];
    inp.bar_loads = vec![StructBarLoad {
        action: 1,
        bar: 0,
        q1: -6.0,
        q2: None,
        a: 0.0,
        b: None,
        dir: Dir::Z,
        projected: false,
    }];
    inp
}

#[test]
fn steel_beam_in_structure_follows_ec3() {
    let inp = steel_beam5();
    let p = wc_steel::profile("IPE 240").unwrap();
    let r = analyze_structure3d(&inp).unwrap();
    // greutatea proprie din masa profilului: 30,7 kg/m
    let g = p.mass * 9.81 / 1000.0;
    assert!((r.self_weight - 5.0 * g).abs() < 0.02, "{}", r.self_weight);
    assert!((g - 0.301).abs() < 0.005);
    // verificările sunt cele de oțel, cu momentul 1,35·g + 1,5·q
    let b = &r.bars[0];
    assert!(b
        .report
        .checks
        .iter()
        .all(|c| c.reference.starts_with("EC3")));
    let m = (1.35 * g + 1.5 * 6.0) * 25.0 / 8.0;
    assert!((wc_common::units::in_knm(b.forces.m_y).abs() - m).abs() < 0.02 * m);
    // deversarea pe 5 m e determinantă
    let ltb = b
        .report
        .checks
        .iter()
        .find(|c| c.reference.contains("6.3.2.3"))
        .expect("deversare");
    assert!((b.max_utilization - ltb.utilization).abs() < 1e-9);
    assert!(ltb.utilization > m / (p.wpl_y * 235.0 * 1e-6));
    // săgeata elastică, fără fluaj: 5·q·L⁴/(384·E·I), din zăpadă
    let w = 5.0 * 6.0 * 5000f64.powi(4) / (384.0 * 210_000.0 * p.iy);
    let u = r.cases[1].bars[0]
        .stations
        .iter()
        .map(|s| s.u[2].abs())
        .fold(0.0, f64::max);
    // în model intră și deformația din forța tăietoare
    assert!(u >= w && u < 1.05 * w, "{u} {w}");
    // legată lateral, rămâne încovoierea simplă
    let mut held = inp.clone();
    held.bars[0].ltb_braced = true;
    let h = analyze_structure3d(&held).unwrap();
    let hb = &h.bars[0];
    assert!(
        (hb.max_utilization - m / (p.wpl_y * 235.0 * 1e-6)).abs() < 0.01,
        "{} {:?}",
        hb.max_utilization,
        hb.report.checks
    );
    // profil necunoscut
    let mut bad = inp.clone();
    bad.sections[0].steel.as_mut().unwrap().profile = "IPE 999".into();
    assert!(matches!(
        analyze_structure3d(&bad),
        Err(Structure3dError::UnknownProfile { .. })
    ));
}

#[test]
fn steel_post_under_timber_beam_buckles_as_ec3() {
    // stâlp HEB 100 de 3 m, articulat la capete, cu 100 kN din zăpadă
    let mut inp = plain(
        100.0,
        100.0,
        vec![[0.0, 0.0, 0.0], [0.0, 0.0, 3.0]],
        &[(0, 1)],
    );
    inp.self_weight = false;
    inp.sections[0].steel = Some(SteelSection {
        profile: "HEB 100".into(),
        grade: wc_steel::SteelGrade::S235,
    });
    let mut top = Support::pinned(1);
    top.uz = false;
    let mut base = Support::pinned(0);
    base.rz = true;
    inp.supports = vec![base, top];
    inp.node_loads = vec![StructNodeLoad {
        action: 1,
        node: 1,
        f: [0.0, 0.0, -100.0, 0.0, 0.0, 0.0],
    }];
    let r = analyze_structure3d(&inp).unwrap();
    let p = wc_steel::profile("HEB 100").unwrap();
    let m = wc_steel::member::SteelMember::new(
        p,
        wc_steel::SteelGrade::S235,
        wc_steel::member::SteelLengths {
            l_y: 3.0,
            l_z: 3.0,
            l_ltb: Some(3.0),
            c1: 1.0,
        },
    );
    assert!(
        (r.max_utilization - 150.0 / m.bz.nb_rd).abs() < 1e-6,
        "{}",
        r.max_utilization
    );
    // la ordinul 2 oțelul intră cu E nominal: α_cr = Ncr,z / N
    inp.second_order = true;
    inp.segments = Some(12);
    let so = analyze_structure3d(&inp).unwrap();
    let a = so.stability.unwrap().alpha_cr.unwrap();
    assert!(
        (a * 150.0 / m.bz.ncr - 1.0).abs() < 0.02,
        "{a} {}",
        m.bz.ncr
    );
}

#[test]
fn fire_check_on_a_section_group() {
    let cold = analyze_structure3d(&slender_garage()).unwrap();
    assert!(cold.bars.iter().all(|b| b.fire.is_none()));
    assert!(cold
        .combos
        .iter()
        .all(|c| c.kind != wc_actions::CombinationKind::Fire));
    // stâlpii 150×150, R30 pe patru fețe: rămân 88×88
    let mut inp = slender_garage();
    inp.sections[0].fire = Some(wc_ec5::FireDesign {
        minutes: 30.0,
        exposure: wc_ec5::FireExposure::FOUR,
        frequent_leading: true,
    });
    let r = analyze_structure3d(&inp).unwrap();
    let nf = r
        .combos
        .iter()
        .filter(|c| c.kind == wc_actions::CombinationKind::Fire)
        .count();
    assert!(nf > 0 && r.combos.len() == cold.combos.len() + nf);
    for (b, (hot, was)) in r.bars.iter().zip(&cold.bars).enumerate() {
        let post = inp.bars[b].section == 0;
        assert_eq!(hot.fire.is_some(), post, "bara {b}");
        // verificarea la rece rămâne cea dinainte
        assert_eq!(hot.report, was.report, "bara {b}");
        assert_eq!(hot.combo, was.combo);
        if let Some(f) = &hot.fire {
            assert_eq!((f.report.b_fi, f.report.h_fi), (88.0, 88.0));
            assert_eq!(r.combos[f.combo].kind, wc_actions::CombinationKind::Fire);
            assert!(f.max_utilization > 0.0);
            assert!(hot.max_utilization >= f.max_utilization);
            // refăcută de mână din eforturile raportate
            let md = inp.sections[0].design();
            let again = wc_ec5::check_member_fire(
                &wc_ec5::MemberDesign {
                    stability: wc_ec5::Stability {
                        l_ef_y: Some(wc_common::units::m(hot.l_y)),
                        l_ef_z: Some(wc_common::units::m(hot.l_z)),
                        l_ef_ltb: hot.l_ltb.map(wc_common::units::m),
                        ..Default::default()
                    },
                    ..md
                },
                &inp.sections[0].fire.unwrap(),
                &f.forces,
            );
            assert!(
                (again.report.max_utilization - f.max_utilization).abs() < 1e-6,
                "bara {b}: {} vs {}",
                again.report.max_utilization,
                f.max_utilization
            );
        }
    }
}
