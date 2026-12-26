use super::*;
use crate::beam_analysis::{ElementLoad, LoadSpec};
use crate::panel::tests::md as member;
use wc_actions::{Action, ActionKind};
use wc_ec5::sls::DeflectionCategory;
use wc_loads::seismic::SeismicSite;
use wc_loads::snow::SnowSite;
use wc_loads::snow::{ExposureCondition, ImportanceClass};
use wc_loads::wind::{RoofZone, WindRoof, WindSite};
use wc_statics::LoadDirection;
use wc_truss::{ParallelWeb, RoofWeb};
use wc_truss::{Role, TrussType};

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
    let hand =
        5.1 * q * (cpe(RoofZone::F) + cpe(RoofZone::J) - 0.4) + 0.6 * (l.q_suction + rt.q_suction);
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

#[test]
fn punched_plates_are_sized_on_every_bar_end() {
    use crate::joints::TrussNodeKind;
    use wc_connections::punched::PunchedPlate;
    let mut i = input(TrussType::Parallel {
        web: ParallelWeb::Pratt,
        span: 8.0,
        height: 1.0,
        panels: 4,
    });
    i.top_loads = vec![q_line(0.8)];
    let plate = PunchedPlate {
        name: "test".into(),
        t: 1.0,
        f_a00: 2.0,
        f_a9090: 1.2,
        k1: -0.005,
        k2: -0.01,
        alpha0: 45.0,
        f_t0: 150.0,
        f_c0: 150.0,
        f_v0: 60.0,
        f_t90: 80.0,
        f_c90: 120.0,
        f_v90: 40.0,
        gamma0: 10.0,
        k_v: 0.3,
        k_ser: 4.0,
    };
    i.joints.node = TrussNodeKind::PunchedPlates {
        plate: plate.clone(),
        max_length: 600.0,
    };
    let r = analyze_truss(&i).unwrap();
    assert!(!r.joints.is_empty());
    for g in &r.joints {
        let p = g.plate.expect("fiecare grup are placă");
        assert!(g.spec.is_none() && g.fasteners == 0);
        assert!(
            g.ok && g.utilization <= 1.0,
            "{} {}",
            g.label,
            g.utilization
        );
        assert!(p.length >= 40.0 && p.a_ef > 0.0);
        // cu 10 mm mai scurtă nu ar mai trece, sau e deja la lungimea minimă
        assert!(p.length == 40.0 || g.utilization > 0.3, "{} {p:?}", g.label);
        // lunecarea: k_ser pe aria efectivă a celor două fețe
        close(g.k_ser, plate.k_ser * p.a_ef * 2.0 / 1000.0, 1e-9);
    }
    // o placă slabă nu ajunge nici la lungimea maximă
    let mut weak = plate;
    weak.f_a00 = 0.02;
    weak.f_a9090 = 0.01;
    i.joints.node = TrussNodeKind::PunchedPlates {
        plate: weak,
        max_length: 200.0,
    };
    let r = analyze_truss(&i).unwrap();
    assert!(r.joints.iter().any(|g| !g.ok));
    assert!(!r.ok);
}
