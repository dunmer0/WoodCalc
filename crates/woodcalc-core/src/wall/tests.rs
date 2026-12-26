use super::openings::equivalent_udl;
use super::studs::{stud_stations, StudLoads};
use super::*;
use crate::panel::tests::md_sc1 as md;
use crate::roof::analyze_purlin_roof;
use crate::truss::{analyze_truss, TrussInput};
use wc_actions::{Action, ActionKind};
use wc_common::units::{in_kn, in_knm};
use wc_common::units::{kn, m};
use wc_common::GRAVITY;
use wc_connections::panel::PanelKind;
use wc_connections::panel::Sheathing;
use wc_connections::Fastener;
use wc_connections::FastenerKind;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{check_member, DesignForces};
use wc_loads::wind::{Building, TerrainCategory};
use wc_loads::ImportanceClass;
use wc_loads::WindSite;

fn wall() -> WallInput {
    WallInput {
        name: "P1".into(),
        height: 2.7,
        length: 5.0,
        stud_spacing: 0.625,
        members: WallMembers {
            stud: md(45.0, 145.0),
            top_plate: md(145.0, 45.0),
            bottom_plate: md(145.0, 45.0),
            lintel: md(90.0, 200.0),
        },
        studs: None,
        end_studs: 2,
        sheathing: WallSheathing {
            sides: 1,
            panel: Sheathing {
                kind: PanelKind::Osb3,
                t: 12.0,
                rho_k: 600.0,
                fastener: Fastener::new(FastenerKind::NailRing, 2.8, 60.0, 600.0),
            },
            spacing: 150.0,
            panel_width: 1.25,
            second: None,
            similar_slip: true,
        },
        nogging_spacing: None,
        face_links: None,
        frame: WallFrame::Single,
        dead_load: 0.0,
        top_loads: vec![WallActionValue {
            action: 0,
            value: 5.0,
        }],
        eccentricity: 0.0,
        load_spacing: None,
        source: None,
        floor: None,
        floors: vec![],
        point_loads: vec![],
        auto_wind: false,
        wind_zone: None,
        openings: vec![],
        racking: WallRacking {
            enabled: true,
            method: RackingMethod::A,
            facade_area: 0.0,
            forces: vec![],
            seismic_force: 0.0,
            wind_force: 0.0,
            anchor: Fastener::bolt(12.0, 400.0),
            anchor_spacing: 1.0,
            hold_down: Fastener::new(FastenerKind::NailRing, 4.0, 60.0, 600.0),
            hold_down_count: 10,
            hold_down_plate_t: 3.0,
            bracing: None,
        },
        lintel_sls: DeflectionCategory::FloorPlasterFinish,
        top_plate_layers: 1,
        loads_over_studs: false,
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
        ],
        snow: None,
        wind: None,
    }
}

fn stud_w() -> f64 {
    0.045 * 0.145 * 420.0 * GRAVITY / 1000.0
}

#[test]
fn stud_compression_hand_calc() {
    let w = wall();
    let r = analyze_wall(&w).unwrap();
    // S nu încarcă peretele: rămâne doar G
    assert_eq!(r.actions.len(), 1);
    let stud = &r.members[0];
    let n = 1.35 * (5.0 * 0.625 + stud_w() * 2.7);
    assert!((in_kn(stud.forces.n) + n).abs() < 1e-9, "{:?}", stud.forces);
    assert_eq!(stud.x, 0.0);
    // aceeași verificare direct cu EC5: flambaj după axa tare pe 2,7 m
    let mut m2 = w.members.stud.clone();
    m2.stability.l_ef_y = Some(m(2.7));
    let rep = check_member(
        &m2,
        &DesignForces {
            n: kn(-n),
            ..Default::default()
        },
        wc_common::LoadDuration::Permanent,
    );
    assert!((rep.max_utilization - stud.max_utilization).abs() < 1e-9);
    // talpa superioară: q·s²/8
    let tp = &r.members[1];
    assert!((in_knm(tp.forces.m_y) - 1.35 * 5.0 * 0.625 * 0.625 / 8.0).abs() < 1e-9);
    // strivirea tălpii inferioare
    assert!((r.bearings[1].result.force_d - n).abs() < 1e-9);
}

#[test]
fn unsheathed_stud_buckles_about_weak_axis() {
    let mut w = wall();
    w.sheathing.sides = 0;
    w.nogging_spacing = Some(1.35);
    let a = analyze_wall(&w).unwrap();
    let b = analyze_wall(&wall()).unwrap();
    assert!(a.members[0].max_utilization > b.members[0].max_utilization);
}

#[test]
fn stud_stations_wind_and_eccentricity() {
    let st = stud_stations(
        3.0,
        &StudLoads {
            n_top: &[10.0],
            q_wind: &[0.8],
            self_weight: None,
            e: 0.02,
            face: None,
        },
    );
    let (x, f) = &st[5];
    assert!((x - 1.5).abs() < 1e-12);
    let m_exp = 0.8 * 9.0 / 8.0 + 10.0 * 0.02 * 0.5;
    assert!((in_knm(f[0].m_y) - m_exp).abs() < 1e-12);
    assert!((in_kn(st[0].1[0].v_z) - (0.8 * 1.5 + 10.0 * 0.02 / 3.0)).abs() < 1e-12);
}

#[test]
fn wind_on_studs_all_zones() {
    let mut w = wall();
    w.auto_wind = true;
    w.wind = Some(WindSite {
        q_b: 0.5,
        terrain: TerrainCategory::III,
        z_e: 6.0,
        importance: ImportanceClass::III,
        internal_pressure: true,
        building: Some(Building {
            length: 12.0,
            width: 8.0,
        }),
    });
    let r = analyze_wall(&w).unwrap();
    assert_eq!(r.wind.len(), 5);
    // zona A are suctiunea cea mai mare: montantul determinant are vânt de la A
    let wa = r.wind[0].wind.w;
    assert!(wa < 0.0);
    let stud = &r.members[0];
    assert!(
        stud.combination.contains("W perete"),
        "{}",
        stud.combination
    );
    // cu vânt, M la mijloc = 1,5·w·s·h²/8 (vântul conducător)
    let m_mid = 1.5 * wa.abs() * 0.625 * 2.7 * 2.7 / 8.0;
    assert!(in_knm(stud.forces.m_y).abs() <= m_mid + 1e-9);
    assert!(r.max_utilization > 0.0);
}

#[test]
fn racking_method_a_hand_calc() {
    let mut w = wall();
    w.length = 2.5;
    w.height = 2.5;
    w.actions.push(Action::new("W", ActionKind::Wind));
    w.racking.forces = vec![WallActionValue {
        action: 2,
        value: 5.0,
    }];
    let r = analyze_wall(&w).unwrap();
    let rk = r.racking.as_ref().unwrap();
    assert_eq!(rk.segments.len(), 1);
    assert_eq!(rk.segments[0].panels.len(), 2);
    assert!(rk.segments[0].panels.iter().all(|p| p.c == 1.0));
    // Ff,Rd = 1,2 · √(1,1·1,1) · Fv,Rk / 1,3; Fv,Rd = Ff,Rd · 2,5 / 0,15
    let ff = 1.2 * 1.1 * rk.fastener.f_v_rk / 1.3 / 1000.0;
    assert!((rk.f_f_rd - ff).abs() < 1e-9);
    assert!((rk.f_v_rd - ff * 2.5 / 0.15).abs() < 1e-9);
    assert!((rk.f_v_ed - 7.5).abs() < 1e-9);
    // ancorarea: Ft = 7,5 · 2,5 / 2,5 − 1,0·G pe s/2
    let g_end = 5.0 * 0.625 / 2.0 + stud_w() / 2.0 * 2.5;
    assert!(
        (rk.segments[0].f_t_ed - (7.5 - g_end)).abs() < 1e-9,
        "{}",
        rk.segments[0].f_t_ed
    );
    assert_eq!(r.joints.len(), 2);
    // montantul de capăt
    assert!(r.members.iter().any(|m| m.name.contains("capăt")));
}

#[test]
fn global_seismic_force_on_the_wall() {
    let mut w = wall();
    w.length = 2.5;
    w.height = 2.5;
    w.racking.seismic_force = 4.0;
    let r = analyze_wall(&w).unwrap();
    // AE± în combinația seismică: F_v,Ed = 1,0 · 4 kN (fără γ)
    let rk = r.racking.as_ref().unwrap();
    assert!((rk.f_v_ed - 4.0).abs() < 1e-9, "{}", rk.f_v_ed);
    assert!(r.actions.iter().any(|a| a.name == "AE+"));
}

fn racked(len: f64, h: f64) -> WallInput {
    let mut w = wall();
    w.length = len;
    w.height = h;
    w.actions.push(Action::new("W", ActionKind::Wind));
    w.racking.forces = vec![WallActionValue {
        action: 2,
        value: 5.0,
    }];
    w
}

#[test]
fn top_plate_layers_and_loads_over_studs() {
    let mut w = wall();
    w.load_spacing = Some(1.0);
    let one = analyze_wall(&w).unwrap();
    w.top_plate_layers = 2;
    let two = analyze_wall(&w).unwrap();
    let m1 = in_knm(one.members[1].forces.m_y);
    assert!((m1 - 1.35 * 5.0 * 1.0 * 0.625 / 4.0).abs() < 1e-9);
    assert!((in_knm(two.members[1].forces.m_y) - m1 / 2.0).abs() < 1e-9);
    w.loads_over_studs = true;
    let over = analyze_wall(&w).unwrap();
    assert_eq!(in_knm(over.members[1].forces.m_y), 0.0);
    // montantul de sub căprior ia tot q·a
    assert!((in_kn(over.members[0].forces.n) + 1.35 * (5.0 + stud_w() * 2.7)).abs() < 1e-9);
}

#[test]
fn different_faces_method_a() {
    let one = analyze_wall(&racked(2.5, 2.5)).unwrap();
    let r1 = one.racking.unwrap().f_v_rd;
    let mut w = racked(2.5, 2.5);
    w.sheathing.sides = 2;
    let same = analyze_wall(&w).unwrap().racking.unwrap().f_v_rd;
    assert!((same - 2.0 * r1).abs() < 1e-9);
    // fața 2: aceleași plăci, dar tije la 300 mm → capacitate 1/2; se adaugă 75% din ea
    w.sheathing.second = Some(SecondFace {
        panel: w.sheathing.panel,
        spacing: 300.0,
    });
    let diff = analyze_wall(&w).unwrap().racking.unwrap();
    assert!((diff.f_v_rd - (r1 + 0.75 * r1 / 2.0)).abs() < 1e-9);
    assert!(diff.fastener2.is_some());
    w.sheathing.similar_slip = false;
    let d50 = analyze_wall(&w).unwrap().racking.unwrap().f_v_rd;
    assert!((d50 - (r1 + 0.5 * r1 / 2.0)).abs() < 1e-9);
}

#[test]
fn method_b_hand_calc() {
    let mut w = racked(2.5, 2.5);
    w.racking.method = RackingMethod::B;
    let r = analyze_wall(&w).unwrap();
    let rk = r.racking.as_ref().unwrap();
    // s0 = 9,7·2,8/350 m; ks = 1/(0,86·0,15/s0 + 0,57); kd = b/h = 1
    let s0 = 9.7 * 2.8 / 350.0;
    let ks = 1.0 / (0.86 * 0.15 / s0 + 0.57);
    assert!((rk.s0.unwrap() - s0).abs() < 1e-12);
    assert!((rk.k_s.unwrap() - ks).abs() < 1e-12);
    // q_i = G pe talpă + greutatea peretelui (γ = 1,0)
    let q = 5.0 + stud_w() / 0.625 * 2.5;
    let kiq = 1.0 + (0.083 * q - 0.0008 * q * q) * (2.4f64 / 2.5).powf(0.4);
    let seg = &rk.segments[0];
    assert!((seg.k_d.unwrap() - 1.0).abs() < 1e-12);
    assert!(
        (seg.k_iq.unwrap() - kiq).abs() < 1e-9,
        "{:?} {kiq}",
        seg.k_iq
    );
    let ff = 1.1 * rk.fastener.f_v_rk / 1.3 / 1000.0;
    assert!((rk.f_f_rd - ff).abs() < 1e-12);
    assert!((rk.f_v_rd - ff * 2.5 / s0 * kiq * ks).abs() < 1e-9);
    // două fețe la metoda B: kn = 1,5
    w.sheathing.sides = 2;
    let two = analyze_wall(&w).unwrap().racking.unwrap();
    assert!((two.f_v_rd - 1.5 * rk.f_v_rd).abs() < 1e-9);
}

#[test]
fn drawn_studs_use_largest_gap() {
    let mut w = wall();
    w.openings = vec![WallOpening {
        x: 2.0,
        width: 1.0,
        height: 1.5,
        king_studs: 1,
        jack_studs: 1,
        sill: 0.0,
        vierendeel: None,
    }];
    // gap de 0,8 m între 0,6 și 1,4; peste gol (1,9 → 3,0) nu contează
    w.studs = Some(vec![0.0, 0.6, 1.4, 1.9, 3.0, 3.6, 4.2, 4.955]);
    assert!((effective_spacing(&w) - 0.8).abs() < 1e-12);
    let r = analyze_wall(&w).unwrap();
    let n = 1.35 * (5.0 * 0.8 + stud_w() * 2.7);
    assert!((in_kn(r.members[0].forces.n) + n).abs() < 1e-9);
}

#[test]
fn narrow_panels_do_not_count() {
    let mut w = wall();
    w.length = 3.0; // 1,25 + 1,25 + 0,5: 0,5 < h/4 = 0,675
    w.actions.push(Action::new("W", ActionKind::Wind));
    w.racking.forces = vec![WallActionValue {
        action: 2,
        value: 2.0,
    }];
    let r = analyze_wall(&w).unwrap();
    let seg = &r.racking.as_ref().unwrap().segments[0];
    assert_eq!(seg.panels.len(), 3);
    assert!(!seg.panels[2].counts);
    // b = 1,25 < b0 = 1,35 → c = 1,25/1,35
    assert!((seg.sum_bc - 2.0 * 1.25 * 1.25 / 1.35).abs() < 1e-9);
}

#[test]
fn opening_lintel_and_segments() {
    let mut w = wall();
    w.openings = vec![WallOpening {
        x: 2.0,
        width: 1.0,
        height: 1.5,
        king_studs: 1,
        jack_studs: 1,
        sill: 0.0,
        vierendeel: None,
    }];
    w.actions.push(Action::new("W", ActionKind::Wind));
    w.racking.forces = vec![WallActionValue {
        action: 2,
        value: 2.0,
    }];
    let r = analyze_wall(&w).unwrap();
    let l = &r.lintels[0];
    assert!((l.span - 1.045).abs() < 1e-12);
    let lt_w = 0.09 * 0.2 * 420.0 * GRAVITY / 1000.0;
    assert!((l.q_per_action[0] - (5.0 + lt_w)).abs() < 1e-9);
    // stația determinantă: la mijloc M = 1,35·q·L²/8, la reazem V = 1,35·q·L/2
    let q = 1.35 * (5.0 + lt_w);
    let f = &l.uls.forces;
    assert!(
        (in_knm(f.m_y) - q * 1.045 * 1.045 / 8.0).abs() < 1e-9
            || (in_kn(f.v_z) - q * 1.045 / 2.0).abs() < 1e-9
    );
    assert!(!l.sls.is_empty());
    let segs = &r.racking.as_ref().unwrap().segments;
    assert_eq!(segs.len(), 2);
    assert!((segs[0].x2 - 2.0).abs() < 1e-12 && (segs[1].x1 - 3.0).abs() < 1e-12);
    assert!(r
        .members
        .iter()
        .any(|m| m.name.starts_with("Montanți scurți")));
}

#[test]
fn loads_from_truss() {
    let truss: TrussInput = serde_json::from_value(serde_json::json!({
            "name": "F1",
            "truss": { "kind": "roof", "web": "fink", "span": 9, "slope_deg": 30, "overhang": 0.5, "panels": 6 },
            "members": {
                "top_chord": { "material": "C24", "section": { "b": 80, "h": 180 }, "service_class": "SC2" },
                "bottom_chord": { "material": "C24", "section": { "b": 80, "h": 160 }, "service_class": "SC2" },
                "diagonal": { "material": "C24", "section": { "b": 80, "h": 120 }, "service_class": "SC2" },
                "vertical": { "material": "C24", "section": { "b": 80, "h": 120 }, "service_class": "SC2" },
                "collar": { "material": "C24", "section": { "b": 80, "h": 160 }, "service_class": "SC2" }
            },
            "spacing": 1.0,
            "roof_dead_load": 0.6,
            "ceiling_dead_load": 0.3,
            "auto_snow": false,
            "auto_wind": false,
            "actions": [
                { "name": "G", "kind": "permanent" },
                { "name": "S", "kind": "snow" }
            ]
        }))
        .unwrap();
    let tr = analyze_truss(&truss).unwrap();
    let g_truss = tr.action_reactions[0][0][1];
    let mut w = wall();
    w.top_loads.clear();
    w.source = Some(WallSource::Truss {
        truss: Box::new(truss),
        side: WallSide::Left,
    });
    let r = analyze_wall(&w).unwrap();
    let src = r.source.as_ref().unwrap();
    assert_eq!(src.spacing, 1.0);
    assert!((r.loads[0].q_top - g_truss).abs() < 1e-9);
    // fermele la 1,0 m > s = 0,625: montantul ia q·a
    assert_eq!(r.load_spacing, Some(1.0));
    let n = 1.35 * (g_truss * 1.0 + stud_w() * 2.7);
    assert!((in_kn(r.members[0].forces.n) + n).abs() < 1e-9);
}

#[test]
fn posts_of_a_purlin_on_an_interior_wall() {
    use crate::roof::tests::{geom, input};
    let mut g = geom();
    g.frame_bays = 2; // 3 popi la 4 m
    let roof = input(g);
    let rr = analyze_purlin_roof(&roof).unwrap();
    let pmax = rr.purlins[0]
        .posts
        .iter()
        .map(|p| -p.n_per_action[0])
        .fold(0.0, f64::max);
    let mut w = paeco();
    w.top_loads.clear();
    w.length = 8.0;
    w.source = Some(WallSource::RoofPosts {
        roof: Box::new(roof),
        purlin: PostLine::Ridge,
    });
    let r = analyze_wall(&w).unwrap();
    // popul cel mai încărcat, ca forță concentrată la 4 m
    assert_eq!(r.load_spacing, Some(4.0));
    assert!((r.loads[0].q_top - pmax / 4.0).abs() < 1e-9);
    assert!(r.source.unwrap().label.contains("popii"));
    // fără pană intermediară
    if let Some(WallSource::RoofPosts { purlin, .. }) = &mut w.source {
        *purlin = PostLine::Intermediate;
    }
    assert!(analyze_wall(&w).is_err());
}

fn paeco() -> WallInput {
    let mut w = wall();
    w.height = 2.5;
    w.length = 4.0;
    w.stud_spacing = 1.0;
    w.members.stud = md(45.0, 100.0);
    w.members.top_plate = md(100.0, 45.0);
    w.members.bottom_plate = md(100.0, 45.0);
    w.sheathing.sides = 0;
    w.nogging_spacing = Some(0.71);
    w.frame = WallFrame::Double {
        thickness: 400.0,
        studs_per_face: 2,
    };
    w.top_loads = vec![WallActionValue {
        action: 0,
        value: 20.0,
    }];
    w
}

fn paeco_w() -> f64 {
    2.0 * 0.045 * 0.100 * 420.0 * GRAVITY / 1000.0
}

#[test]
fn double_frame_splits_load_on_faces() {
    let w = paeco();
    let r = analyze_wall(&w).unwrap();
    let st = &r.members[0];
    // o față: 2 montanți 45×100, jumătate din q·s
    assert!(st.name.contains("2 pe o față"));
    let n = 1.35 * (20.0 * 1.0 * 0.5 + paeco_w() * 2.5);
    assert!(
        (in_kn(st.forces.n) + n).abs() < 1e-9,
        "{}",
        in_kn(st.forces.n)
    );
    // fără placare: nicio regulă de 65 cm
    assert!(r.rules.iter().all(|c| !c.reference.contains("5.3.1.2(3)")));
    // excentricitate 75 mm, d = 300 mm → 75% pe fața încărcată
    let mut w2 = w.clone();
    w2.eccentricity = 75.0;
    let r2 = analyze_wall(&w2).unwrap();
    let n2 = 1.35 * (20.0 * 0.75 + paeco_w() * 2.5);
    assert!((in_kn(r2.members[0].forces.n) + n2).abs() < 1e-9);
    // talpa superioară: q pe fața încărcată, simplu rezemată pe lățimea modulului
    assert!((in_knm(r2.members[1].forces.m_y) - 1.35 * 20.0 * 0.75 / 8.0).abs() < 1e-9);
}

pub(crate) fn paeco_links() -> crate::wall::links::FaceLinks {
    crate::wall::links::FaceLinks {
        member: md(50.0, 50.0),
        spacing: None,
        fastener: Fastener::new(FastenerKind::Screw, 6.0, 100.0, 800.0),
        count: 2,
        a1: 50.0,
        a3: 25.0,
        skip_spacing: false,
        k_r: None,
        braced: false,
    }
}

#[test]
fn face_links_make_studs_work_together() {
    let mut w = paeco();
    w.auto_wind = true;
    w.wind = Some(WindSite {
        q_b: 0.5,
        terrain: TerrainCategory::III,
        z_e: 6.0,
        importance: ImportanceClass::III,
        internal_pressure: true,
        building: Some(Building {
            length: 12.0,
            width: 8.0,
        }),
    });
    let free = analyze_wall(&w).unwrap();
    assert!(free.linked_studs.is_none());
    w.face_links = Some(paeco_links());
    let r = analyze_wall(&w).unwrap();
    let ls = r.linked_studs.as_ref().unwrap();
    // 0,71 m pe 2,5 m → 4 câmpuri; rigiditatea între fețe separate și conlucrare completă
    assert_eq!(ls.model.panels, 4);
    assert!((ls.spacing - 0.625).abs() < 1e-9);
    assert!(ls.model.ei_separate < ls.model.ei_eff && ls.model.ei_eff < ls.model.ei_full);
    assert!(ls.lambda_ef <= ls.lambda_face + 1e-9 && ls.l_ef >= ls.spacing);
    let st = &r.members[0];
    assert!(st.name.contains("legați"), "{}", st.name);
    // flambaj ⊥ perete între șipci: montantul lucrează mai bine decât fața singură
    assert!(
        st.max_utilization < free.members[0].max_utilization,
        "{} vs {}",
        st.max_utilization,
        free.members[0].max_utilization
    );
    // șipcile și prinderea lor apar în rezultate
    assert!(r.members.iter().any(|m| m.name == "Șipcile dintre fețe"));
    let j = r
        .joints
        .iter()
        .find(|j| j.name == "Prinderea șipcii de montant")
        .unwrap();
    assert!(j.report.max_utilization > 0.0);
    let mut wb = w.clone();
    wb.face_links.as_mut().unwrap().braced = true;
    let rb = analyze_wall(&wb).unwrap();
    // fețe ținute la fiecare șipcă: flambaj ⊥ perete între șipci
    assert!(rb.members[0].max_utilization < st.max_utilization);
    assert!((rb.linked_studs.as_ref().unwrap().l_ef - 0.625).abs() < 1e-9);
    // talpa superioară rămâne a doua în listă
    assert_eq!(r.members[1].name, free.members[1].name);
}

#[test]
fn face_links_ignored_on_single_frame() {
    let mut w = wall();
    w.face_links = Some(paeco_links());
    let r = analyze_wall(&w).unwrap();
    assert!(r.linked_studs.is_none());
}

fn braced(member: BracingMember, fastener: Fastener, count: usize) -> WallInput {
    let mut w = paeco();
    w.actions.push(Action::new("W", ActionKind::Wind));
    w.racking.forces = vec![WallActionValue {
        action: 2,
        value: 6.0,
    }];
    w.racking.bracing = Some(WallBracing {
        member,
        panels: 2,
        panel_width: 1.0,
        faces: 1,
        bays: 1,
        fastener,
        fastener_count: count,
        whole_wall: false,
        module_joint: None,
    });
    w
}

#[test]
fn timber_diagonal_bracing() {
    let w = braced(
        BracingMember::Timber {
            member: md(45.0, 100.0),
        },
        Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
        4,
    );
    let r = analyze_wall(&w).unwrap();
    assert!(r.racking.is_none());
    let b = r.bracing.unwrap();
    let l = 1.0_f64.hypot(2.5);
    assert!((b.length - l).abs() < 1e-9);
    // 2 diagonale active, Fh = 1,5·6 = 9 kN
    assert!((b.f_h_ed - 9.0).abs() < 1e-9);
    assert!((b.f_d_ed - 9.0 / (2.0 / l)).abs() < 1e-9);
    assert!((b.f_vert_ed - 9.0 * 2.5 / 2.0).abs() < 1e-9);
    let d = b.diagonal.unwrap();
    assert!((in_kn(d.forces.n).abs() - b.f_d_ed).abs() < 1e-9);
    assert!(r.joints.iter().any(|j| j.name == "Prinderea diagonalei"));
    assert!(r.joints.iter().any(|j| j.name == "Ancoraj la răsturnare"));
}

#[test]
fn whole_wall_bracing_checks_module_joints() {
    let mut w = braced(
        BracingMember::Timber {
            member: md(45.0, 100.0),
        },
        Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
        4,
    );
    w.length = 4.0;
    let per_panel = analyze_wall(&w).unwrap().bracing.unwrap().f_vert_ed;
    if let Some(b) = &mut w.racking.bracing {
        b.whole_wall = true;
        b.module_joint = Some(ModuleJoint {
            fastener: Fastener::new(FastenerKind::Screw, 8.0, 100.0, 800.0),
            spacing: 0.4,
        });
    }
    let r = analyze_wall(&w).unwrap();
    let b = r.bracing.unwrap();
    // consola întreagă: Fh·h/(L·2 fețe)
    assert!((b.f_vert_ed - 9.0 * 2.5 / (4.0 * 2.0)).abs() < 1e-9);
    assert!(b.f_vert_ed < per_panel);
    let j = r
        .joints
        .iter()
        .find(|j| j.name == "Îmbinarea dintre module")
        .unwrap();
    assert_eq!(j.spec.per_row, 6);
    assert!(j.report.max_utilization > 0.0);
    assert!(b.max_utilization >= j.report.max_utilization);
}

#[test]
fn strap_bracing_checks_strap() {
    let w = braced(
        BracingMember::Strap {
            strap: wc_connections::joint::Strap {
                width: 40.0,
                t: 2.0,
                hole_d: 5.0,
                holes_across: 2,
                f_u: 360.0,
            },
        },
        Fastener::new(FastenerKind::NailRing, 4.0, 50.0, 600.0),
        10,
    );
    let r = analyze_wall(&w).unwrap();
    let b = r.bracing.unwrap();
    assert!(b.diagonal.is_none());
    let j = r
        .joints
        .iter()
        .find(|j| j.name == "Prinderea diagonalei")
        .unwrap();
    assert!(j
        .report
        .cases
        .iter()
        .flat_map(|c| c.checks.iter())
        .any(|c| c.reference.contains("1993")));
}

#[test]
fn zigzag_bracing_uses_bay_geometry() {
    let mut w = braced(
        BracingMember::Timber {
            member: md(50.0, 100.0),
        },
        Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
        2,
    );
    if let Some(b) = &mut w.racking.bracing {
        b.bays = 4;
        b.panel_width = 0.4;
    }
    let r = analyze_wall(&w).unwrap();
    let b = r.bracing.unwrap();
    let l = 0.4_f64.hypot(2.5 / 4.0);
    assert!((b.length - l).abs() < 1e-9);
    assert!((b.f_d_ed - 9.0 / (2.0 * 0.4 / l)).abs() < 1e-9);
    // montanții: momentul de răsturnare pe toată înălțimea, Fh·h/b
    assert!((b.f_vert_ed - 9.0 * 2.5 / (0.4 * 2.0)).abs() < 1e-9);
}

#[test]
fn interior_wall_under_continuous_floor() {
    use crate::floor::{FloorInput, FloorKind, FloorLoad};
    let fl = FloorInput {
        name: "PL1".into(),
        kind: FloorKind::Joists,
        joist: md(50.0, 200.0),
        spans: vec![3.0, 3.0],
        spacing: 0.6,
        loads: vec![FloorLoad {
            action: 1,
            value: 1.5,
        }],
        line_loads: vec![],
        posts: None,
        diaphragm: None,
        sls: DeflectionCategory::FloorTimberFinish,
        vibration: None,
        deck: None,
        walls: vec![],
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("Q", ActionKind::ImposedResidential),
        ],
    };
    let mut w = paeco();
    w.top_loads.clear();
    w.floor = Some(WallFloor {
        floor: Box::new(fl),
        side: WallSide::Left,
        support: Some(1),
        on_face: true,
        ledger: None,
    });
    // grindă continuă pe 2 deschideri egale: reazemul din mijloc ≈ 1,25·q·l
    // (puțin mai puțin, din deformația din forfecare a grinzii)
    let r = analyze_wall(&w).unwrap();
    let qi = r.actions.iter().position(|a| a.name == "Q").unwrap();
    let q = r.loads[qi].q_top;
    assert!((q / (1.25 * 1.5 * 3.0) - 1.0).abs() < 0.01, "{q}");
    // reazem inexistent
    if let Some(f) = &mut w.floor {
        f.support = Some(2);
    }
    assert!(analyze_wall(&w).is_err());
}

#[test]
fn plan_beam_carries_upper_wall() {
    use crate::beam_analysis::{BeamElement, SlsOptions};
    use crate::building::plan_beam::{analyze_plan_beam, BeamWallLoad, PlanBeamInput};
    use wc_statics::{BeamModel, SupportKind};
    let mut up = paeco();
    up.top_loads.clear();
    up.auto_wind = false;
    up.length = 2.0;
    let (_, q) = base_loads(&up).unwrap();
    let el = BeamElement {
        wall_wind: None,
        snow_drift: None,
        fire: None,
        name: "G1".into(),
        member: md(160.0, 240.0),
        beam: BeamModel {
            spans: vec![wc_common::units::m(4.0)],
            supports: vec![SupportKind::Pinned, SupportKind::Roller],
            cantilever_left: None,
            cantilever_right: None,
            slope_deg: 0.0,
            hinges: vec![],
        },
        tributary_width: None,
        self_weight: false,
        auto_snow: false,
        auto_wind: None,
        auto_seismic: false,
        loads: vec![],
        sls: SlsOptions {
            category: DeflectionCategory::FloorTimberFinish,
            provisional: false,
            precamber: wc_common::units::mm(0.0),
        },
        panel: None,
        deck: None,
    };
    let r = analyze_plan_beam(&PlanBeamInput {
        element: el,
        walls: vec![BeamWallLoad {
            wall: Box::new(up),
            x1: 0.0,
            x2: 2.0,
        }],
        floors: vec![],
        actions: vec![Action::new("G", ActionKind::Permanent)],
    })
    .unwrap();
    // q pe 0–2 m dintr-o deschidere de 4 m: R_st = q·2·3/4, R_dr = q·2·1/4
    let (l, rr) = r.reactions[0];
    assert!((l - q[0] * 1.5).abs() < 1e-3 * q[0], "{l} {}", q[0]);
    assert!((rr - q[0] * 0.5).abs() < 1e-3 * q[0]);
    assert_eq!(r.loads.len(), 1);
}

#[test]
fn plan_steel_beam_carries_upper_wall() {
    use crate::building::plan_beam::{analyze_plan_steel_beam, BeamWallLoad, PlanSteelBeamInput};
    use wc_steel::beam::{LateralRestraint, SteelBeam};
    let mut up = paeco();
    up.top_loads.clear();
    up.auto_wind = false;
    up.length = 2.0;
    let (_, q) = base_loads(&up).unwrap();
    let r = analyze_plan_steel_beam(&PlanSteelBeamInput {
        beam: SteelBeam {
            name: "GM1".into(),
            profile: "IPE 200".into(),
            grade: wc_steel::SteelGrade::S235,
            span: 4.0,
            restraint: LateralRestraint::Ends,
            load_position: wc_steel::LoadPosition::Top,
            self_weight: true,
            limit_total: 250.0,
            limit_variable: 300.0,
            loads: vec![],
            bearing: 100.0,
            torsion_restrained: false,
        },
        walls: vec![BeamWallLoad {
            wall: Box::new(up),
            x1: 0.0,
            x2: 2.0,
        }],
        floors: vec![],
        actions: vec![Action::new("G", ActionKind::Permanent)],
    })
    .unwrap();
    let g = r.analysis.self_weight;
    let (l, rr) = r.reactions[0];
    assert!((l - q[0] * 1.5 - 2.0 * g).abs() < 1e-6, "{l}");
    assert!((rr - q[0] * 0.5 - 2.0 * g).abs() < 1e-6);
    assert!(r.analysis.max_utilization > 0.0);
}

#[test]
fn beam_reaction_on_studs() {
    let mut w = paeco();
    w.point_loads = vec![WallPointLoad {
        name: "reazemul grinzii G1".into(),
        x: 2.0,
        studs: 2,
        carried: false,
        values: vec![WallActionValue {
            action: 0,
            value: 20.0,
        }],
    }];
    let r = analyze_wall(&w).unwrap();
    let m = r
        .members
        .iter()
        .find(|m| m.name.starts_with("Montanți sub reazemul grinzii G1"))
        .unwrap();
    // N_d ≥ 1,35·20/2 (jumătate pe o față la cadrul dublu)
    assert!(-in_kn(m.forces.n) > 1.35 * 10.0, "{:?}", m.forces.n);
    assert!(r.bearings.iter().any(|b| b.name.contains("G1")));
}

#[test]
fn upper_wall_standing_on_floor() {
    use crate::floor::{analyze_floor, FloorInput, FloorKind, FloorLoad, FloorWallLoad};
    let mut up = paeco();
    up.top_loads.clear();
    up.auto_wind = false;
    let (_, q) = base_loads(&up).unwrap();
    let qg = q[0];
    assert!(qg > 0.1);
    let mut fl = FloorInput {
        name: "PL".into(),
        kind: FloorKind::Joists,
        joist: md(50.0, 250.0),
        spans: vec![4.0],
        spacing: 0.6,
        loads: vec![FloorLoad {
            action: 1,
            value: 1.5,
        }],
        sls: DeflectionCategory::FloorTimberFinish,
        vibration: None,
        deck: None,
        walls: vec![],
        line_loads: vec![],
        posts: None,
        diaphragm: None,
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("Q", ActionKind::ImposedResidential),
        ],
    };
    let g_left = |f: &FloorInput| {
        let r = analyze_floor(f).unwrap();
        r.reactions
            .iter()
            .find(|x| x.action.name == "G")
            .unwrap()
            .left
    };
    let base = g_left(&fl);
    // perpendicular pe grinzi, la mijloc: q·s pe fiecare grindă → q/2 pe metru de reazem
    fl.walls = vec![FloorWallLoad {
        wall: Box::new(up.clone()),
        along: false,
        x: 2.0,
        x1: 0.0,
        x2: 0.0,
    }];
    assert!((g_left(&fl) - base - qg / 2.0).abs() < 1e-3);
    // paralel: o grindă verificată separat, reacțiunile pe metru neschimbate
    fl.walls[0].along = true;
    fl.walls[0].x2 = 4.0;
    let r = analyze_floor(&fl).unwrap();
    assert_eq!(r.groups.len(), 2);
    assert!((g_left(&fl) - base).abs() < 1e-9);
    assert!(r.groups[1].analysis.max_utilization > r.groups[0].analysis.max_utilization);
}

#[test]
fn two_floors_from_both_sides_add_on_top() {
    use crate::floor::{FloorInput, FloorKind, FloorLoad};
    let fl = |name: &str, span: f64| FloorInput {
        name: name.into(),
        kind: FloorKind::Joists,
        joist: md(50.0, 200.0),
        spans: vec![span],
        spacing: 0.6,
        loads: vec![FloorLoad {
            action: 1,
            value: 1.5,
        }],
        sls: DeflectionCategory::FloorTimberFinish,
        vibration: None,
        deck: None,
        walls: vec![],
        line_loads: vec![],
        posts: None,
        diaphragm: None,
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("Q", ActionKind::ImposedResidential),
        ],
    };
    let wf = |f: FloorInput, side: WallSide| WallFloor {
        floor: Box::new(f),
        side,
        support: None,
        on_face: false,
        ledger: None,
    };
    let mut w = paeco();
    w.top_loads.clear();
    w.floor = Some(wf(fl("PL1", 4.0), WallSide::Right));
    w.floors = vec![wf(fl("PL2", 3.0), WallSide::Left)];
    let r = analyze_wall(&w).unwrap();
    let qi = r.actions.iter().position(|a| a.name == "Q").unwrap();
    // simplu rezemate: q·l/2 din fiecare parte
    let q = r.loads[qi].q_top;
    assert!((q / (1.5 * (4.0 + 3.0) / 2.0) - 1.0).abs() < 0.01, "{q}");
    assert!(r.notes.iter().any(|n| n.contains("PL2")));
}

#[test]
fn floor_on_face_goes_to_inner_face() {
    use crate::floor::{FloorInput, FloorKind, FloorLoad};
    let fl = FloorInput {
        name: "PL1".into(),
        kind: FloorKind::Joists,
        joist: md(50.0, 200.0),
        spans: vec![4.0],
        spacing: 0.6,
        loads: vec![FloorLoad {
            action: 1,
            value: 1.5,
        }],
        line_loads: vec![],
        posts: None,
        diaphragm: None,
        sls: DeflectionCategory::FloorTimberFinish,
        vibration: None,
        deck: None,
        walls: vec![],
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("Q", ActionKind::ImposedResidential),
        ],
    };
    let mut w = paeco();
    w.top_loads.clear();
    w.floor = Some(WallFloor {
        floor: Box::new(fl.clone()),
        side: WallSide::Left,
        support: None,
        on_face: false,
        ledger: None,
    });
    // pe talpă: Q = 1,5·4/2 = 3 kN/m, jumătate pe o față
    let r = analyze_wall(&w).unwrap();
    let qi = r.actions.iter().position(|a| a.name == "Q").unwrap();
    assert!((r.loads[qi].q_top - 3.0).abs() < 1e-9);
    // la față: toată pe fața interioară, cu excentricitate, plus rigla de bordaj
    w.floor = Some(WallFloor {
        floor: Box::new(fl),
        side: WallSide::Left,
        support: None,
        on_face: true,
        ledger: Some(FloorLedger {
            member: md(50.0, 200.0),
            fastener: Fastener::new(FastenerKind::Screw, 8.0, 140.0, 800.0),
            count: 4,
            panel_fix: Some(LedgerPanelFix {
                fastener: Fastener::new(FastenerKind::Screw, 8.0, 100.0, 800.0),
                per_row: 3,
                end_t: 50.0,
            }),
        }),
    });
    let r2 = analyze_wall(&w).unwrap();
    let qi = r2.actions.iter().position(|a| a.name == "Q").unwrap();
    assert!((r2.loads[qi].q_face - 3.0).abs() < 1e-9);
    assert!(r2.loads[qi].q_top.abs() < 1e-12);
    let n_face = in_kn(r2.members[0].forces.n).abs();
    let n_top = in_kn(r.members[0].forces.n).abs();
    assert!(n_face > n_top * 1.5, "{n_face} {n_top}");
    assert!(r2
        .members
        .iter()
        .any(|m| m.name == "Rigla de bordaj a planșeului"));
    assert!(r2
        .joints
        .iter()
        .any(|j| j.name == "Prinderea riglei de bordaj"));
    let pj = r2
        .joints
        .iter()
        .find(|j| j.name == "Prinderea panoului de planșeu de riglă")
        .unwrap();
    assert!(pj.report.max_utilization > 0.0);
}

#[test]
fn upper_wall_loads_lower_wall() {
    let mut up = braced(
        BracingMember::Timber {
            member: md(50.0, 100.0),
        },
        Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
        4,
    );
    up.name = "Etaj".into();
    up.top_loads.push(WallActionValue {
        action: 1,
        value: 4.0,
    });
    let mut low = braced(
        BracingMember::Timber {
            member: md(50.0, 100.0),
        },
        Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
        4,
    );
    low.top_loads = vec![WallActionValue {
        action: 0,
        value: 5.0,
    }];
    low.racking.forces.clear();
    low.source = Some(WallSource::Wall {
        wall: Box::new(up.clone()),
    });
    let r = analyze_wall(&low).unwrap();
    let g_self = up.members.stud.weight_per_m() * 2.5 * 4.0 / 1.0
        + 2.0 * (up.members.top_plate.weight_per_m() + up.members.bottom_plate.weight_per_m());
    let gi = r.actions.iter().position(|a| a.name == "G").unwrap();
    let si = r.actions.iter().position(|a| a.name == "S").unwrap();
    assert!((r.loads[gi].q_top - (5.0 + 20.0 + g_self)).abs() < 1e-9);
    assert!((r.loads[si].q_top - 4.0).abs() < 1e-9);
    // forța din planul peretelui de sus ajunge la partea superioară, cu brațul h_jos + h_sus
    let wi = r
        .actions
        .iter()
        .position(|a| a.name == "W ∥ perete")
        .unwrap();
    assert!((r.loads[wi].h - 6.0).abs() < 1e-9);
    assert!((r.loads[wi].h_ot - 6.0).abs() < 1e-9);
    assert!((r.source.as_ref().unwrap().wind_h - 6.0).abs() < 1e-9);
    let b = r.bracing.unwrap();
    assert!((b.f_h_ed - 1.5 * 6.0).abs() < 1e-9);
}

#[test]
fn paeco_opening_with_vierendeel_lintel() {
    use crate::wall::vierendeel::{VierendeelJoint, VierendeelScrews, VierendeelSpec};
    let mut w = paeco();
    w.length = 5.0;
    w.height = 3.0;
    w.openings = vec![WallOpening {
        x: 1.5,
        width: 1.8,
        height: 2.1,
        king_studs: 1,
        jack_studs: 1,
        sill: 0.0,
        vierendeel: Some(VierendeelSpec {
            depth: 0.85,
            panels: 3,
            chord: md(100.0, 50.0),
            chord_layers: 2,
            post: md(100.0, 100.0),
            joint: VierendeelJoint::Screwed,
            screws: Some(VierendeelScrews {
                fastener: Fastener::new(FastenerKind::Screw, 8.0, 200.0, 800.0),
                per_row: 2,
                lever: 60.0,
            }),
            diagonals: None,
            bottom_chord: None,
            over_modules: None,
            upper_rows: vec![],
            bottom_chord_layers: None,
            mid_chord_layers: None,
        }),
    }];
    let r = analyze_wall(&w).unwrap();
    assert!(r.lintels.is_empty());
    assert_eq!(r.vierendeels.len(), 1);
    let v = &r.vierendeels[0].result;
    assert!((v.span - (1.8 + 0.045)).abs() < 1e-9);
    assert!(r
        .members
        .iter()
        .any(|m| m.name.starts_with("Talpa de sus a buiandrugului")));
    assert!(r
        .members
        .iter()
        .any(|m| m.name.starts_with("Montanți scurți")));
    assert!(r.rules.iter().any(|c| c.title.contains("Vierendeel")));
    // două rânduri suprapuse: talpa dintre ele apare în lista pieselor
    let mut w2 = w.clone();
    if let Some(vs) = w2.openings[0].vierendeel.as_mut() {
        vs.depth = 0.4;
        vs.upper_rows = vec![crate::wall::vierendeel::VierendeelRow::new(0.35)];
    }
    let r2 = analyze_wall(&w2).unwrap();
    assert_eq!(r2.vierendeels[0].result.rows, 2);
    assert!(r2
        .members
        .iter()
        .any(|m| m.name.starts_with("Tălpile dintre rândurile")));
}

#[test]
fn point_loads_reach_the_wall_below_once() {
    let mut up = wall();
    let g = |q: &[f64]| q[0];
    let q0 = g(&base_loads(&up).unwrap().1);
    up.point_loads = vec![WallPointLoad {
        name: "Grindă".into(),
        x: 1.0,
        studs: 2,
        carried: false,
        values: vec![WallActionValue {
            action: 0,
            value: 6.0,
        }],
    }];
    let q1 = g(&base_loads(&up).unwrap().1);
    assert!((q1 - q0 - 6.0 / up.length).abs() < 1e-9);
    up.point_loads[0].carried = true;
    assert!((g(&base_loads(&up).unwrap().1) - q0).abs() < 1e-9);
}

#[test]
fn structure_wind_acts_together_with_the_facade() {
    let mut w = wall();
    w.racking.facade_area = 10.0;
    w.racking.enabled = true;
    w.wind = Some(WindSite {
        q_b: 0.5,
        terrain: TerrainCategory::III,
        z_e: 6.0,
        importance: ImportanceClass::III,
        internal_pressure: true,
        building: None,
    });
    let h = |w: &WallInput| {
        let r = analyze_wall(w).unwrap();
        r.loads.iter().map(|l| l.h).fold(0.0, f64::max)
    };
    let h0 = h(&w);
    assert!(h0 > 0.0);
    w.racking.wind_force = 4.0;
    assert!((h(&w) - h0 - 4.0).abs() < 1e-9);
}

#[test]
fn equivalent_udl_covers_moment_and_shear() {
    // o forță la mijloc: 2P/L; două la treimi: M = P·L/3 → 8/3·P/L
    assert!((equivalent_udl(&[(1.0, 3.0)], 2.0) - 3.0).abs() < 1e-9);
    assert!((equivalent_udl(&[(1.0, 3.0), (2.0, 3.0)], 3.0) - 8.0 / 3.0).abs() < 1e-9);
    // lângă reazem hotărăște tăierea
    assert!((equivalent_udl(&[(0.1, 4.0)], 2.0) - 2.0 * 3.8 / 2.0).abs() < 1e-9);
    assert_eq!(equivalent_udl(&[], 2.0), 0.0);
    assert!(equivalent_udl(&[(1.0, -3.0)], 2.0) < 0.0);
}

#[test]
fn point_load_over_an_opening_goes_to_the_lintel() {
    let mut w = wall();
    w.openings = vec![WallOpening {
        x: 2.0,
        width: 1.0,
        height: 2.0,
        king_studs: 1,
        jack_studs: 1,
        sill: 0.0,
        vierendeel: None,
    }];
    let before = analyze_wall(&w).unwrap();
    let o = w.openings[0].clone();
    let at = |x: f64| WallPointLoad {
        name: "Căprior".into(),
        x,
        studs: 1,
        carried: false,
        values: vec![WallActionValue {
            action: 0,
            value: 5.0,
        }],
    };
    w.point_loads = vec![at(o.x + o.width / 2.0)];
    let r = analyze_wall(&w).unwrap();
    let (q0, q1) = (&before.lintels[0].q_per_action, &r.lintels[0].q_per_action);
    assert!((q1[0] - q0[0] - 2.0 * 5.0 / r.lintels[0].span).abs() < 1e-9);
    assert!(r.members.iter().all(|m| !m.name.contains("Căprior")));
    // alături de gol, buiandrugul rămâne neschimbat
    w.point_loads = vec![at(o.x + o.width + 0.6)];
    let r = analyze_wall(&w).unwrap();
    assert_eq!(&r.lintels[0].q_per_action, q0);
    assert!(r.members.iter().any(|m| m.name.contains("Căprior")));
}

#[test]
fn base_reactions_hand_calc() {
    let mut w = wall();
    w.length = 2.5;
    w.height = 2.5;
    w.actions.push(Action::new("W", ActionKind::Wind));
    w.racking.forces = vec![WallActionValue {
        action: 2,
        value: 5.0,
    }];
    let r = analyze_wall(&w).unwrap();
    let b = &r.base;
    let g = r.actions.iter().position(|a| a.name == "G").unwrap();
    let wi = r.actions.iter().position(|a| a.name == "W").unwrap();
    let gs = self_weight_line(&w);
    assert!((b.actions[g].n - (5.0 + gs)).abs() < 1e-9);
    assert!(b.actions[g].v.abs() < 1e-12);
    assert!((b.actions[wi].v - 5.0).abs() < 1e-9);
    assert!((b.actions[wi].m - 12.5).abs() < 1e-9);
    // un singur panou plin pe toată lungimea: ±T = F·h / L
    assert_eq!(b.anchors.len(), 1);
    assert!(
        (b.anchors[0].t[wi] - 5.0).abs() < 1e-9,
        "{:?}",
        b.anchors[0]
    );
    let nmax = b
        .envelopes
        .iter()
        .find(|e| e.group == "SLU fundamentală" && e.extreme == "N max")
        .unwrap();
    assert!((nmax.n - 1.35 * (5.0 + gs)).abs() < 1e-9, "{nmax:?}");
    let vmax = b
        .envelopes
        .iter()
        .find(|e| e.group == "SLU fundamentală" && e.extreme == "V max")
        .unwrap();
    assert!((vmax.v - 7.5).abs() < 1e-9);
    let nmin = b
        .envelopes
        .iter()
        .find(|e| e.group == "SLU fundamentală" && e.extreme == "N min")
        .unwrap();
    assert!((nmin.n - (5.0 + gs)).abs() < 1e-9);
    let qp = b
        .envelopes
        .iter()
        .find(|e| e.group == "SLS cvasipermanentă" && e.extreme == "N max")
        .unwrap();
    assert!((qp.n - (5.0 + gs)).abs() < 1e-9);
    // fără vânt cu ridicare, N min SLU = 1·G (γG,inf, fără variabile)
    let mut w2 = wall();
    w2.racking.enabled = false;
    w2.top_loads.push(WallActionValue {
        action: 1,
        value: 2.0,
    });
    let r2 = analyze_wall(&w2).unwrap();
    let nmin2 = r2
        .base
        .envelopes
        .iter()
        .find(|e| e.group == "SLU fundamentală" && e.extreme == "N min")
        .unwrap();
    assert!(
        (nmin2.n - (5.0 + self_weight_line(&w2))).abs() < 1e-9,
        "{nmin2:?}"
    );
}

#[test]
fn point_load_on_action_without_line_load() {
    // Q apare doar în forța concentrată: acțiunea nu trebuie pierdută
    let mut w = wall();
    w.actions
        .push(Action::new("Q", ActionKind::ImposedResidential));
    w.point_loads = vec![WallPointLoad {
        name: "reazemul grinzii".into(),
        x: 1.0,
        studs: 2,
        carried: false,
        values: vec![WallActionValue {
            action: 2,
            value: 20.0,
        }],
    }];
    let r = analyze_wall(&w).unwrap();
    let q = r.actions.iter().position(|a| a.name == "Q").unwrap();
    assert!((r.base.points[0].values[q] - 20.0).abs() < 1e-9);
    let m = r
        .members
        .iter()
        .find(|m| m.name.starts_with("Montanți sub reazemul grinzii"))
        .unwrap();
    // 1,5·20 din Q, plus G
    assert!(-in_kn(m.forces.n) > 30.0, "{:?}", m.forces.n);
}

#[test]
fn base_wind_on_wall_half_to_base() {
    let mut w = wall();
    w.auto_wind = true;
    w.wind = Some(WindSite {
        q_b: 0.5,
        terrain: TerrainCategory::III,
        z_e: 6.0,
        importance: ImportanceClass::III,
        internal_pressure: true,
        building: Some(Building {
            length: 12.0,
            width: 8.0,
        }),
    });
    let r = analyze_wall(&w).unwrap();
    let c = &r.wind[0];
    assert!((r.base.actions[c.action].w - c.wind.w * 2.7 / 2.0).abs() < 1e-9);
}
