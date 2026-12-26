use super::*;
use crate::beam_analysis::{self_weight_of, BeamAnalysis, ElementLoad, LoadSpec};
use crate::panel::tests::md as member;
use wc_actions::{Action, ActionKind};
use wc_common::units::{in_kn, in_kn_per_m, in_m, m};
use wc_ec5::Stability;
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::SnowSite;
use wc_loads::wall_wind::WallZone;
use wc_loads::wind::{RoofZone, WindSite};
use wc_materials::StrengthClass;
use wc_statics::LoadDirection;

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
        fire: None,
        snow_drift: None,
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
    sp.collar_wall.as_mut().unwrap().second_plate = Some(crate::roof::collar_wall::SecondPlate {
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
    assert!((in_kn(a.action_reactions[0][0].fz) - in_kn(b.action_reactions[0][0].fz)).abs() < 1e-6);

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

#[test]
fn drifted_snow_and_fire_reach_the_purlins() {
    use crate::beam_analysis::{DriftCause, ElementSnowDrift};
    use wc_loads::snow::{ExposureCondition, ImportanceClass, SnowSite};
    let mut g = geom();
    g.slope_deg = 20.0;
    let mut inp = input(g);
    inp.members.rafter.section = wc_materials::RectSection::mm(100.0, 200.0);
    inp.actions.push(Action::new("S", ActionKind::Snow));
    inp.auto_snow = true;
    inp.snow = Some(SnowSite {
        s_k: 2.0,
        importance: ImportanceClass::III,
        exposure: ExposureCondition::Normal,
        c_t: 1.0,
        snow_guards: false,
    });
    let plain = analyze_purlin_roof(&inp).unwrap();
    assert!(plain.rafter.snow_drift.is_none() && plain.rafter.fire.is_none());
    // dolie cu acoperișul vecin la streașină (acoperiș cu mai multe deschideri)
    inp.snow_drift = Some(ElementSnowDrift {
        cause: DriftCause::Valley {
            other_slope_deg: None,
        },
        at_end: false,
    });
    inp.fire = Some(wc_ec5::FireDesign {
        minutes: 30.0,
        exposure: wc_ec5::FireExposure::THREE,
        frequent_leading: true,
    });
    let r = analyze_purlin_roof(&inp).unwrap();
    let d = r.rafter.snow_drift.unwrap();
    // μ2(20°) = 0,8 + 0,8·20/30
    assert!((d.mu_near - (0.8 + 0.8 * 20.0 / 30.0)).abs() < 1e-12);
    assert!((d.mu_far - 0.8).abs() < 1e-12);
    // pana de coamă primește și ipoteza aglomerată, prin reacțiunile căpriorului
    let p = &r.purlins[0].analysis;
    let sd = p
        .actions
        .iter()
        .position(|a| a.name == "S (aglomerată)")
        .expect("ipoteza aglomerată pe pană");
    assert!(in_kn(p.action_reactions[sd][0].fz) > 0.0);
    assert!(r.rafter.max_utilization >= plain.rafter.max_utilization);
    // focul: căpriorul pe trei fețe, pana pe patru
    let rf = r.rafter.fire.as_ref().unwrap();
    assert_eq!((rf.report.b_fi, rf.report.h_fi), (38.0, 169.0));
    let pf = p.fire.as_ref().unwrap();
    assert_eq!((pf.report.b_fi, pf.report.h_fi), (88.0, 138.0));
    assert!(pf.combination.name.starts_with("Foc: "));
    assert!(r.max_utilization >= rf.max_utilization.max(pf.max_utilization));
    // popii pe patru fețe: 150×150 → 88×88, cu gruparea de incendiu
    let post = &r.purlins[0].posts[0];
    let fp = post.report.fire.as_ref().expect("popul la foc");
    assert_eq!((fp.report.b_fi, fp.report.h_fi), (88.0, 88.0));
    assert!(fp.combination.name.starts_with("Foc: "));
    assert!(post.max_utilization >= fp.max_utilization && fp.max_utilization > 0.0);
    assert!(plain.purlins[0].posts[0].report.fire.is_none());
}

#[test]
fn drifted_snow_on_hinged_rafter_pairs() {
    use crate::beam_analysis::{DriftCause, ElementSnowDrift};
    use wc_loads::snow::{ExposureCondition, ImportanceClass, SnowSite};
    let mut inp = arch(true, true);
    inp.actions.push(Action::new("S", ActionKind::Snow));
    inp.auto_snow = true;
    inp.snow = Some(SnowSite {
        s_k: 1.5,
        importance: ImportanceClass::III,
        exposure: ExposureCondition::Normal,
        c_t: 1.0,
        snow_guards: false,
    });
    inp.snow_drift = Some(ElementSnowDrift {
        cause: DriftCause::Valley {
            other_slope_deg: None,
        },
        at_end: false,
    });
    let r = analyze_purlin_roof(&inp).unwrap();
    let right = r.rafter_right.as_ref().expect("perechea de căpriori");
    // ambele ape au dolie la streașină; ipotezele (i), (ii) și cea aglomerată se exclud
    let names: Vec<&str> = r.rafter.actions.iter().map(|a| a.name.as_str()).collect();
    assert!(
        names.contains(&"S (ii)") && names.contains(&"S (aglomerată)"),
        "{names:?}"
    );
    assert_eq!(r.rafter.actions, right.actions);
    let d = r.rafter.snow_drift.unwrap();
    assert!(r.rafter.combos.iter().all(|c| c
        .combination
        .factors
        .iter()
        .zip(&r.rafter.actions)
        .filter(|(f, a)| **f > 0.0 && a.kind == ActionKind::Snow)
        .count()
        <= 1));
    assert!(d.mu_near > d.mu_far);
}

/// Răspunsul pentru interfață: combinația determinantă rămâne întreagă, celelalte își păstrează
/// numele, eforturile și utilizarea, dar nu mai cară diagrame și verificări.
#[test]
fn slim_answer_keeps_the_governing_combination() {
    let mut inp = input(geom());
    inp.actions.push(Action::new("W", ActionKind::Wind));
    inp.rafter_loads.push(ElementLoad {
        action: 1,
        load: LoadSpec::Area {
            value: -1.0,
            direction: LoadDirection::Perpendicular,
        },
    });
    let full = serde_json::to_value(analyze_purlin_roof(&inp).unwrap()).unwrap();
    let mut slim = full.clone();
    answer::slim_answer(&mut slim);

    let rafter = &full["rafter"];
    let g = rafter["governing"].as_u64().unwrap() as usize;
    let combos = slim["rafter"]["combos"].as_array().unwrap();
    assert_eq!(combos.len(), rafter["combos"].as_array().unwrap().len());
    assert!(combos.len() > 1);
    for (i, c) in combos.iter().enumerate() {
        let before = &rafter["combos"][i];
        if i == g {
            assert_eq!(c, before);
            continue;
        }
        assert!(c["diagrams"].as_array().unwrap().is_empty());
        assert!(c["report"]["checks"].as_array().unwrap().is_empty());
        for kept in ["combination", "reactions", "governing_x", "governing_m"] {
            assert_eq!(c[kept], before[kept], "{kept}");
        }
        assert_eq!(
            c["report"]["max_utilization"],
            before["report"]["max_utilization"]
        );
    }

    let post = &slim["purlins"][0]["posts"][0]["report"];
    let before = &full["purlins"][0]["posts"][0]["report"];
    let g = post["governing"].as_u64().unwrap() as usize;
    assert_eq!(post["results"][g], before["results"][g]);
    let other = (g + 1) % post["results"].as_array().unwrap().len();
    assert!(post["results"][other]["report"]["checks"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        post["results"][other]["forces"],
        before["results"][other]["forces"]
    );

    for key in ["max_utilization", "ok", "layout"] {
        assert_eq!(slim[key], full[key], "{key}");
    }
    let size = |v: &serde_json::Value| serde_json::to_string(v).unwrap().len();
    assert!(size(&slim) < size(&full));
}
