use super::*;
use wc_actions::{Action, ActionKind};
use wc_common::units::in_knm;
use wc_common::units::{in_kn, in_m, kn, m, mm};
use wc_common::{LoadDuration, ServiceClass};
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::MemberDesign;
use wc_ec5::Stability;
use wc_loads::snow::SnowSite;
use wc_loads::wind::{RoofZone, WindRoof, WindSite};
use wc_materials::{RectSection, StrengthClass};
use wc_statics::SupportKind;
use wc_statics::{BeamModel, LoadDirection};

fn element(beam: BeamModel, loads: Vec<ElementLoad>) -> BeamElement {
    BeamElement {
        wall_wind: None,
        snow_drift: None,
        fire: None,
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
        theta90: false,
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
        theta90: false,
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

#[test]
fn fire_check_uses_the_accidental_combination_and_the_charred_section() {
    // grindă simplu rezemată 4 m, C24 140×240, G = 1,0 și zăpadă 2,0 kN/m, R30 pe trei fețe
    let mk = |fire: Option<wc_ec5::FireDesign>| {
        let mut el = element(BeamModel::simple(m(4.0)), vec![line(0, 1.0), line(1, 2.0)]);
        el.member.section = RectSection::mm(140.0, 240.0);
        el.fire = fire;
        analyze_beam(&BeamAnalysisInput {
            element: el,
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            snow: None,
            wind: None,
            seismic: None,
        })
        .unwrap()
    };
    let cold = mk(None);
    assert!(cold.fire.is_none());
    assert!(!serde_json::to_string(&cold).unwrap().contains("\"fire\""));
    let fd = |minutes, frequent_leading| wc_ec5::FireDesign {
        minutes,
        exposure: wc_ec5::FireExposure::THREE,
        frequent_leading,
    };
    let r = mk(Some(fd(30.0, true)));
    let f = r.fire.as_ref().unwrap();
    // G + 0,5·S = 2,0 kN/m → M = 4,0 kNm la mijloc
    assert_eq!(f.combination.name, "Foc: 1·G + 0,5·S");
    assert!((in_knm(f.governing_m) - 4.0).abs() < 1e-9);
    assert!((in_m(f.governing_x) - 2.0).abs() < 1e-9);
    // secțiunea rămasă 140 − 2·31 = 78, 240 − 31 = 209; f_m,d,fi = 1,25·24 (kh = 1 la 240)
    assert_eq!((f.report.b_fi, f.report.h_fi), (78.0, 209.0));
    let util = 4e6 / (78.0 * 209.0 * 209.0 / 6.0) / (1.25 * 24.0);
    assert!(
        (f.max_utilization - util).abs() < 1e-9,
        "{}",
        f.max_utilization
    );
    assert_eq!(f.combos.len(), 2);
    // cu ψ2 la predominantă: G + 0,4·S
    let q = mk(Some(fd(30.0, false)));
    let fq = q.fire.as_ref().unwrap();
    assert!((fq.max_utilization / f.max_utilization - 1.8 / 2.0).abs() < 1e-9);
    // la rece rezultatele nu se schimbă; R60 cere mai mult și intră în utilizarea elementului
    assert_eq!(r.combos, cold.combos);
    let r60 = mk(Some(fd(60.0, true)));
    let f60 = r60.fire.as_ref().unwrap();
    assert_eq!((f60.report.b_fi, f60.report.h_fi), (30.0, 185.0));
    assert!(f60.max_utilization > 3.0 * f.max_utilization);
    assert!(r60.max_utilization >= f60.max_utilization);
}

fn snow_site(s_k: f64) -> SnowSite {
    SnowSite {
        s_k,
        importance: wc_loads::ImportanceClass::III,
        exposure: wc_loads::ExposureCondition::Normal,
        c_t: 1.0,
        snow_guards: false,
    }
}

fn drifted(el: BeamElement, s_k: f64) -> BeamAnalysis {
    analyze_beam(&BeamAnalysisInput {
        element: el,
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
        ],
        snow: Some(snow_site(s_k)),
        wind: None,
        seismic: None,
    })
    .unwrap()
}

#[test]
fn snow_drift_in_a_valley_between_two_roofs() {
    // căprior la 30°, 4 m pe proiecție, interax 0,9 m, sk = 2: dolia la capătul din stânga
    let mut b = BeamModel::simple(m(4.0));
    b.slope_deg = 30.0;
    let mut el = element(b, vec![line(0, 0.5)]);
    el.auto_snow = true;
    el.snow_drift = Some(ElementSnowDrift {
        cause: DriftCause::Valley {
            other_slope_deg: None,
        },
        at_end: false,
    });
    let r = drifted(el, 2.0);
    let d = r.snow_drift.unwrap();
    // μ2(30°) = 1,6 la dolie, μ1 = 0,8 la coamă
    assert!((d.mu_near - 1.6).abs() < 1e-12 && (d.mu_far - 0.8).abs() < 1e-12);
    assert!((d.q_near - 1.6 * 2.0 * 0.9).abs() < 1e-12);
    assert_eq!(r.actions[d.action].name, "S (aglomerată)");
    // rezultanta: trapez 2,88 → 1,44 kN/m pe 4 m = 8,64 kN, mai aproape de dolie
    let (r0, r1) = (
        in_kn(r.action_reactions[d.action][0].fz),
        in_kn(r.action_reactions[d.action][1].fz),
    );
    assert!((r0 + r1 - 8.64).abs() < 1e-6, "{r0} {r1}");
    assert!((r0 - (1.44 * 2.0 + 0.5 * 1.44 * 4.0 * 2.0 / 3.0)).abs() < 1e-6);
    // cele două zăpezi nu apar împreună
    let s = r
        .actions
        .iter()
        .position(|a| a.name == "S")
        .expect("zăpada neaglomerată");
    assert!(r
        .combos
        .iter()
        .all(|c| c.combination.factors[s] == 0.0 || c.combination.factors[d.action] == 0.0));
    assert!(r
        .combos
        .iter()
        .any(|c| c.combination.factors[d.action] == 1.5));
    // cu apa vecină la 10°: media 20° → μ2 = 0,8 + 0,8·20/30
    let mut b = BeamModel::simple(m(4.0));
    b.slope_deg = 30.0;
    let mut el = element(b, vec![line(0, 0.5)]);
    el.auto_snow = true;
    el.snow_drift = Some(ElementSnowDrift {
        cause: DriftCause::Valley {
            other_slope_deg: Some(10.0),
        },
        at_end: true,
    });
    let r = drifted(el, 2.0);
    let d = r.snow_drift.unwrap();
    assert!((d.mu_near - (0.8 + 0.8 * 20.0 / 30.0)).abs() < 1e-12);
    // dolia la dreapta: reazemul din dreapta ia mai mult
    assert!(r.action_reactions[d.action][1].fz > r.action_reactions[d.action][0].fz);
}

#[test]
fn snow_drift_next_to_a_taller_building() {
    use wc_loads::snow::SnowObstacle;
    // grindă orizontală 8 m, interax 1 m, lângă o clădire mai înaltă cu 3 m (b1 = 10 m, terasă)
    // sk = 0,85: μw = (10 + 8)/(2·3) = 3 ≤ γh/sk = 7,06 → 3,0; l_s = 6 m
    let mut el = element(BeamModel::simple(m(8.0)), vec![line(0, 0.5)]);
    el.tributary_width = Some(m(1.0));
    el.auto_snow = true;
    el.snow_drift = Some(ElementSnowDrift {
        cause: DriftCause::Obstacle {
            h: 3.0,
            b2: None,
            obstacle: SnowObstacle::Building {
                b1: 10.0,
                slope_deg: 0.0,
            },
        },
        at_end: false,
    });
    let r = drifted(el, 0.85);
    let d = r.snow_drift.unwrap();
    assert!((d.mu_near - 3.0).abs() < 1e-12 && (d.mu_far - 0.8).abs() < 1e-12);
    assert!((d.length - 6.0).abs() < 1e-12);
    assert_eq!((d.mu_s, d.mu_w), (Some(0.0), Some(3.0)));
    // rezultanta: 0,85·[0,8·8 + (3 − 0,8)·6/2] = 0,85·13 kN
    let total: f64 = r.action_reactions[d.action]
        .iter()
        .map(|x| in_kn(x.fz))
        .sum();
    assert!((total - 0.85 * 13.0).abs() < 1e-6, "{total}");
    // momentul față de reazemul din stânga: uniform 0,68·8·4 + triunghi 0,85·6,6·2
    let r1 = in_kn(r.action_reactions[d.action][1].fz);
    assert!((r1 * 8.0 - (0.68 * 8.0 * 4.0 + 0.85 * 6.6 * 2.0)).abs() < 1e-6);
    // parapet de 1 m la capătul din dreapta, sk = 2: μ2 = γh/sk = 1,0, l_s = 5 m
    let mut el = element(BeamModel::simple(m(8.0)), vec![line(0, 0.5)]);
    el.auto_snow = true;
    el.snow_drift = Some(ElementSnowDrift {
        cause: DriftCause::Obstacle {
            h: 1.0,
            b2: None,
            obstacle: SnowObstacle::Parapet,
        },
        at_end: true,
    });
    let d = drifted(el, 2.0).snow_drift.unwrap();
    assert!((d.mu_near - 1.0).abs() < 1e-12 && (d.length - 5.0).abs() < 1e-12);
}

#[test]
fn snow_drift_needs_the_snow_site() {
    let mut el = element(BeamModel::simple(m(4.0)), vec![line(0, 0.5)]);
    el.snow_drift = Some(ElementSnowDrift {
        cause: DriftCause::Valley {
            other_slope_deg: None,
        },
        at_end: false,
    });
    let r = analyze_beam(&BeamAnalysisInput {
        element: el,
        actions: vec![Action::new("G", ActionKind::Permanent)],
        snow: None,
        wind: None,
        seismic: None,
    });
    assert_eq!(r.unwrap_err(), AnalysisError::MissingSnowSite);
}

fn wind_site() -> WindSite {
    use wc_loads::{ImportanceClass, TerrainCategory};
    WindSite {
        q_b: 0.5,
        terrain: TerrainCategory::III,
        z_e: 6.0,
        importance: ImportanceClass::III,
        internal_pressure: true,
        building: Some(wc_loads::wind::Building {
            length: 12.0,
            width: 8.0,
        }),
    }
}

#[test]
fn wall_wind_on_a_stud_or_rail() {
    use wc_loads::WallZone;
    // riglă de 3 m, interax 0,6 m, în zona A: aria 1,8 m², între cpe,1 și cpe,10
    let mut el = element(BeamModel::simple(m(3.0)), vec![line(0, 0.1)]);
    el.tributary_width = Some(m(0.6));
    el.wall_wind = Some(ElementWallWind {
        zone: WallZone::A,
        area: None,
    });
    let site = wind_site();
    let r = analyze_beam(&BeamAnalysisInput {
        element: el.clone(),
        actions: vec![Action::new("G", ActionKind::Permanent)],
        snow: None,
        wind: Some(site),
        seismic: None,
    })
    .unwrap();
    let w = r.wall_wind.unwrap();
    assert!(r.wind.is_none());
    let qp = site.profile().qp;
    let log = 1.8f64.log10();
    // A: cpe = −1,4 + 0,2·log A, cpi = +0,2
    let ca = -1.4 + 0.2 * log;
    assert!((w.suction.cpe - ca).abs() < 1e-12);
    assert!((w.q_suction - qp * (ca - 0.2) * 0.6).abs() < 1e-9);
    // D: h/d cel mai defavorabil (6/8 = 0,75): cpe,10 = 0,7 + 0,1·(0,5/0,75), cpe,1 = 1,0; cpi = −0,3
    let d10 = 0.7 + 0.1 * (0.5 / 0.75);
    let cd = 1.0 - (1.0 - d10) * log;
    assert!((w.pressure.cpe - cd).abs() < 1e-12);
    assert!((w.q_pressure - qp * (cd + 0.3) * 0.6).abs() < 1e-9);
    assert_eq!(r.actions[w.action_pressure].name, "W+");
    assert_eq!(r.actions[w.action_suction].name, "W−");
    // momentul din presiune la mijloc: q·L²/8, cu 1,5 în combinația cu vântul predominant
    let m_max = r
        .combos
        .iter()
        .filter(|c| c.combination.factors[w.action_pressure] == 1.5)
        .map(|c| in_knm(c.governing_m).abs())
        .fold(0.0, f64::max);
    assert!(m_max >= 1.5 * w.q_pressure * 9.0 / 8.0);
    // la zona D aleasă, suctiunea se ia din E
    el.wall_wind = Some(ElementWallWind {
        zone: WallZone::D,
        area: Some(10.0),
    });
    let r = analyze_beam(&BeamAnalysisInput {
        element: el,
        actions: vec![Action::new("G", ActionKind::Permanent)],
        snow: None,
        wind: Some(site),
        seismic: None,
    })
    .unwrap();
    assert_eq!(r.wall_wind.unwrap().suction.zone, WallZone::E);
}

#[test]
fn roof_wind_along_the_ridge() {
    // căprior la 30°, zona F, vânt în lungul coamei: două pante −1,1 (cpe,10), o pantă −2,1 la
    // streașina de sus (mai defavorabilă decât −1,3 de jos)
    let run = |roof, theta90| {
        let mut b = BeamModel::simple(m(4.0));
        b.slope_deg = 30.0;
        let mut e = element(b, vec![line(0, 1.0)]);
        e.auto_wind = Some(ElementWind {
            theta90,
            roof,
            zone: RoofZone::F,
            area: Some(10.0),
        });
        analyze_beam(&BeamAnalysisInput {
            element: e,
            actions: vec![Action::new("G", ActionKind::Permanent)],
            snow: None,
            wind: Some(wind_site()),
            seismic: None,
        })
        .unwrap()
        .wind
        .unwrap()
    };
    let duo = run(WindRoof::Duopitch, true);
    assert!((duo.wind.cpe.cpe_neg + 1.1).abs() < 1e-12);
    assert_eq!(duo.q_pressure, 0.0);
    let mono = run(WindRoof::Monopitch, true);
    assert!(
        (mono.wind.cpe.cpe_neg + 2.1).abs() < 1e-12,
        "{:?}",
        mono.wind.cpe
    );
    assert!(mono.q_suction < duo.q_suction);
    // la θ = 0° rămâne presiunea
    assert!(run(WindRoof::Duopitch, false).q_pressure > 0.0);
}
