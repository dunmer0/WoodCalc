use super::*;
use crate::ec3::{LoadPosition, SteelGrade, E};
use wc_actions::{Action, ActionKind};

fn beam(profile: &str, span: f64, loads: Vec<SteelLoad>) -> SteelBeamInput {
    SteelBeamInput {
        beam: SteelBeam {
            name: "G1".into(),
            profile: profile.into(),
            grade: SteelGrade::S235,
            span,
            restraint: LateralRestraint::Ends,
            load_position: LoadPosition::Top,
            self_weight: false,
            limit_total: 250.0,
            limit_variable: 300.0,
            loads,
            bearing: 100.0,
            torsion_restrained: false,
        },
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("Q", ActionKind::ImposedResidential),
        ],
    }
}

#[test]
fn uniform_load_moment_reaction_deflection() {
    let inp = beam(
        "IPE 240",
        5.0,
        vec![
            SteelLoad {
                action: 0,
                load: SteelLoadKind::Line {
                    q: 5.0,
                    x1: 0.0,
                    x2: 5.0,
                },
            },
            SteelLoad {
                action: 1,
                load: SteelLoadKind::Line {
                    q: 4.0,
                    x1: 0.0,
                    x2: 5.0,
                },
            },
        ],
    );
    let r = analyze_steel_beam(&inp).unwrap();
    // q_d = 1,35·5 + 1,5·4 = 12,75 → M = 39,8 kNm, V = 31,9 kN
    let m = r
        .checks
        .iter()
        .find(|c| c.reference.ends_with("6.2.5"))
        .unwrap();
    assert!((m.demand - 12.75 * 25.0 / 8.0).abs() < 0.05, "{}", m.demand);
    let v = r.checks.iter().find(|c| c.reference == "6.2.6").unwrap();
    assert!((v.demand - 12.75 * 2.5).abs() < 0.05);
    assert!((r.reactions[0].0 - 12.5).abs() < 1e-9 && (r.reactions[1].1 - 10.0).abs() < 1e-9);
    // w = 5 q L⁴ / 384 EI cu q = 9 kN/m
    let w = r
        .checks
        .iter()
        .find(|c| c.name.starts_with("Săgeată totală"))
        .unwrap();
    let exact = 5.0 * 9.0 * 5000f64.powi(4) / (384.0 * E * r.profile.iy);
    assert!(
        (w.demand - exact).abs() / exact < 0.005,
        "{} {}",
        w.demand,
        exact
    );
    // IPE 240 pe 5 m doar la capete, sarcina sus: LTB guvernează
    let lt = r
        .checks
        .iter()
        .find(|c| c.reference.starts_with("6.3.2"))
        .unwrap();
    assert!(lt.capacity < m.capacity);
    assert!(r.ltb[0].c1 > 1.1 && r.ltb[0].c1 < 1.16);
}

#[test]
fn point_load_and_restraints() {
    let mut inp = beam(
        "HEB 200",
        4.0,
        vec![SteelLoad {
            action: 0,
            load: SteelLoadKind::Point { p: 50.0, x: 1.0 },
        }],
    );
    let r = analyze_steel_beam(&inp).unwrap();
    let m = r
        .checks
        .iter()
        .find(|c| c.reference.ends_with("6.2.5"))
        .unwrap();
    assert!((m.demand - 1.35 * 50.0 * 0.75).abs() < 0.05);
    assert!((m.x - 1.0).abs() < 1e-3);
    assert!((r.reactions[0].0 - 37.5).abs() < 1e-9);
    inp.beam.restraint = LateralRestraint::Continuous;
    let r2 = analyze_steel_beam(&inp).unwrap();
    assert!(!r2.checks.iter().any(|c| c.reference.starts_with("6.3.2")));
}

#[test]
fn channel_torsion_and_web_checks() {
    let mut inp = beam(
        "UPE 200",
        3.0,
        vec![SteelLoad {
            action: 0,
            load: SteelLoadKind::Line {
                q: 4.0,
                x1: 0.0,
                x2: 3.0,
            },
        }],
    );
    let r = analyze_steel_beam(&inp).unwrap();
    let t = r
        .checks
        .iter()
        .find(|c| c.name.contains("torsiune (U)"))
        .unwrap();
    let m = r
        .checks
        .iter()
        .find(|c| c.reference.ends_with("6.2.5"))
        .unwrap();
    assert!(t.utilization > m.utilization);
    assert!(r.torsion.unwrap().e > 40.0);
    assert!(r
        .checks
        .iter()
        .any(|c| c.name.starts_with("Inima la reazem")));
    inp.beam.torsion_restrained = true;
    let r2 = analyze_steel_beam(&inp).unwrap();
    assert!(!r2.checks.iter().any(|c| c.name.contains("torsiune")));
    // țeava: fără LTB la CHS, fără verificarea inimii
    inp.beam.profile = "CHS 114.3x5".into();
    let r3 = analyze_steel_beam(&inp).unwrap();
    assert!(!r3
        .checks
        .iter()
        .any(|c| c.reference.starts_with("6.3.2") || c.name.starts_with("Inima")));
    inp.beam.profile = "RHS 200x100x5".into();
    let r4 = analyze_steel_beam(&inp).unwrap();
    assert!(r4.max_utilization > 0.0 && r4.section.class <= 3);
}

#[test]
fn point_load_web_check() {
    let inp = beam(
        "IPE 200",
        4.0,
        vec![SteelLoad {
            action: 0,
            load: SteelLoadKind::Point { p: 50.0, x: 2.0 },
        }],
    );
    let r = analyze_steel_beam(&inp).unwrap();
    let w = r
        .checks
        .iter()
        .find(|c| c.name == "Inima sub forța concentrată")
        .unwrap();
    assert!((w.demand - 67.5).abs() < 0.01, "{}", w.demand);
    assert_eq!(r.web.len(), 2);
    let i = r
        .checks
        .iter()
        .find(|c| c.name == "Forță concentrată + încovoiere")
        .unwrap();
    let m = 67.5 * 4.0 / 4.0;
    assert!((i.demand - (67.5 / r.web[1].f_rd + 0.8 * m / r.section.mc_rd)).abs() < 1e-3);
}

#[test]
fn self_weight_added_to_permanent() {
    let mut inp = beam("IPE 200", 4.0, vec![]);
    inp.beam.self_weight = true;
    let r = analyze_steel_beam(&inp).unwrap();
    assert!((r.self_weight - 0.2236).abs() < 0.003);
    assert!((r.reactions[0].0 - r.self_weight * 2.0).abs() < 1e-9);
    assert_eq!(r.actions.len(), 2);
}

#[test]
fn no_actions_and_no_self_weight_is_an_unloaded_beam() {
    let mut inp = beam("IPE 240", 5.0, vec![]);
    inp.actions.clear();
    let r = analyze_steel_beam(&inp).unwrap();
    assert_eq!(r.checks.len(), 1);
    assert_eq!(r.checks[0].name, "Fără încărcări");
    assert_eq!(r.max_utilization, 0.0);
    assert!(r.ok && r.reactions.is_empty() && r.deflection.is_empty());
}
