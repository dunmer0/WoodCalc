use super::*;
use crate::panel::tests::md_sc1 as md;
use crate::wall::WallMemberResult;
use wc_actions::{combinations, ActionKind};
use wc_common::units::{in_kn, in_knm};
use wc_connections::Fastener;
use wc_connections::FastenerKind;

fn spec(joint: VierendeelJoint) -> VierendeelSpec {
    VierendeelSpec {
        depth: 0.9,
        panels: 4,
        chord: md(100.0, 50.0),
        chord_layers: 2,
        post: md(100.0, 100.0),
        joint,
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
    }
}

fn run(joint: VierendeelJoint) -> VierendeelResult {
    let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
    let combos = combinations::uls_fundamental(&actions);
    analyze_vierendeel(&spec(joint), 2.4, &[5.0], &combos).unwrap()
}

#[test]
fn pinned_joints_split_load_between_chords() {
    // articulat: cele două tălpi (aceeași rigiditate) se încovoaie la fel, câte q·L²/16
    let r = run(VierendeelJoint::Pinned);
    let m_tot = 1.35 * 5.0 * 2.4 * 2.4 / 8.0;
    let m_top = in_knm(r.top_chord.forces.m_y).abs() * 2.0;
    let m_bot = in_knm(r.bottom_chord.forces.m_y).abs() * 2.0;
    assert!(
        (m_top + m_bot - m_tot).abs() / m_tot < 0.05,
        "{m_top} {m_bot} {m_tot}"
    );
    assert!(r.joint.checks.is_empty());
}

#[test]
fn rigid_joints_carry_load_by_frame_action() {
    let p = run(VierendeelJoint::Pinned);
    let r = run(VierendeelJoint::Rigid);
    let s = run(VierendeelJoint::Spring { k_r: 50.0 });
    // nodurile rigide reduc săgeata și momentele din tălpi; arcul e între cele două
    assert!(r.deflection[0] < s.deflection[0] && s.deflection[0] < p.deflection[0]);
    assert!(r.deflection[0] > 0.0);
    assert!(in_knm(r.top_chord.forces.m_y).abs() < in_knm(p.top_chord.forces.m_y).abs());
    // tălpile iau forțe axiale (cuplul), montanții moment
    assert!(in_kn(r.top_chord.forces.n) < 0.0 || in_kn(r.bottom_chord.forces.n) > 0.0);
    assert!(r.joint.m.abs() > 0.0 && !r.joint.checks.is_empty());
}

#[test]
fn very_stiff_spring_matches_rigid() {
    let r = run(VierendeelJoint::Rigid);
    let s = run(VierendeelJoint::Spring { k_r: 1e4 });
    assert!((r.deflection[0] - s.deflection[0]).abs() / r.deflection[0] < 0.02);
}
#[test]
fn screwed_joint_stiffness() {
    let sp = spec(VierendeelJoint::Screwed);
    // Ø8×200, talpa 2×50: pătrundere 100, ℓef = min(120, 100) − 8 = 92 mm
    let k = 25.0 * 8.0 * 92.0 * 2.0 / 3.0;
    let exp = 2.0 * 2.0 * k * 30.0 * 30.0 / 1e6;
    assert!((screwed_joint_k_r(&sp).unwrap() - exp).abs() < 1e-9);
    let r = run(VierendeelJoint::Screwed);
    assert!((r.k_r.unwrap() - exp).abs() < 1e-9);
}

#[test]
fn diagonals_turn_it_into_a_truss() {
    let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
    let combos = combinations::uls_fundamental(&actions);
    let mut sp = spec(VierendeelJoint::Screwed);
    let plain = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    sp.diagonals = Some(VierendeelDiagonals {
        member: md(50.0, 100.0),
        pattern: DiagonalPattern::Pratt,
        fastener: Fastener::new(FastenerKind::Screw, 6.0, 120.0, 800.0),
        count: 4,
    });
    let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert!(r.deflection[0] < plain.deflection[0] / 2.0);
    assert!(r.joint.m.abs() < plain.joint.m.abs() / 2.0);
    // Pratt: diagonalele marginale întinse; forța ≈ V/sin α cu V = q·L/2 − reacțiunea câmpului
    let d = r.diagonals.as_ref().unwrap();
    assert!(in_kn(d.forces.n) > 0.0, "{}", in_kn(d.forces.n));
    let a = 0.6_f64;
    let sin_a = 0.9 / a.hypot(0.9);
    let v = 1.35 * 5.0 * (2.4 / 2.0 - a / 2.0);
    assert!(in_kn(d.forces.n) < v / sin_a * 1.1);
    assert!(r.diagonal_joint.is_some());
    // Howe: comprimate
    if let Some(dg) = &mut sp.diagonals {
        dg.pattern = DiagonalPattern::Howe;
    }
    let h = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert!(in_kn(h.diagonals.unwrap().forces.n) < 0.0);
    // număr impar de câmpuri: cel din mijloc fără diagonală
    assert_eq!(
        diagonal_ends(3, DiagonalPattern::Pratt),
        vec![(1, 0), (2, 3)]
    );
}

#[test]
fn chords_over_the_modules() {
    let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
    let combos = combinations::uls_fundamental(&actions);
    let mut sp = spec(VierendeelJoint::Rigid);
    let plain = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    sp.over_modules = Some(OverModules {
        left: 0.8,
        right: 0.6,
    });
    let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    // continuitatea peste reazemele de lângă gol scade săgeata din mijloc
    assert!(
        r.deflection[0] < plain.deflection[0],
        "{} {}",
        r.deflection[0],
        plain.deflection[0]
    );
    assert!(r.deflection[0] > 0.0);
    // montanți și la capetele modulelor
    assert!(
        r.posts.description.starts_with("7 montanți"),
        "{}",
        r.posts.description
    );
    assert!(r.top_chord.description.contains("peste module"));
}

#[test]
fn diagonal_screws_must_fit_in_the_post_width() {
    let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
    let combos = combinations::uls_fundamental(&actions);
    let mut sp = spec(VierendeelJoint::Screwed);
    sp.diagonals = Some(VierendeelDiagonals {
        member: md(50.0, 150.0),
        pattern: DiagonalPattern::Howe,
        fastener: Fastener::new(FastenerKind::Screw, 8.0, 160.0, 800.0),
        count: 4,
    });
    sp.post = md(50.0, 150.0);
    let thin = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    let edge = |r: &VierendeelResult| {
        r.diagonal_joint
            .as_ref()
            .unwrap()
            .report
            .geometry
            .iter()
            .find(|c| c.title.contains("lățimea montantului"))
            .unwrap()
            .utilization
    };
    assert!(edge(&thin) > 1.0, "{}", edge(&thin));
    sp.post = md(100.0, 150.0);
    if let Some(dg) = &mut sp.diagonals {
        dg.fastener.predrilled = true;
    }
    let wide = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert!(edge(&wide) <= 1.0, "{}", edge(&wide));
}

#[test]
fn stacked_rows_share_a_middle_chord() {
    let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
    let combos = combinations::uls_fundamental(&actions);
    let one = analyze_vierendeel(&spec(VierendeelJoint::Rigid), 2.4, &[5.0], &combos).unwrap();
    assert_eq!(one.rows, 1);
    assert!(one.mid_chords.is_none());
    // aceeași înălțime totală, împărțită în două rânduri: montanți mai scurți + o talpă în
    // plus → mai rigid
    let mut sp = spec(VierendeelJoint::Rigid);
    sp.depth = 0.45;
    sp.upper_rows = vec![VierendeelRow::new(0.45)];
    let two = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert_eq!(two.rows, 2);
    assert!((two.depth - 0.9).abs() < 1e-9);
    assert!(two.deflection[0] < one.deflection[0] && two.deflection[0] > 0.0);
    let mid = two.mid_chords.as_ref().unwrap();
    assert!(
        mid.description.contains("4 straturi"),
        "{}",
        mid.description
    );
    assert!(two.posts.description.starts_with("10 montanți"));
    // două rânduri de câte 0.9 m: săgeata aproape la jumătate (la Vierendeel domină
    // încovoierea locală a tălpilor pe câmp, nu înălțimea totală)
    sp.depth = 0.9;
    sp.upper_rows = vec![VierendeelRow::new(0.9)];
    let tall = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert!(
        tall.deflection[0] < one.deflection[0] * 0.6,
        "{} {} {}",
        tall.deflection[0],
        two.deflection[0],
        one.deflection[0]
    );
    assert!(tall.top_chord.description.contains("2 rânduri"));
    // cu noduri articulate cadrul rămâne stabil (tălpile blocate orizontal la un capăt)
    sp.joint = VierendeelJoint::Pinned;
    let p = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    // trei tălpi egale ca rigiditate pe strat: momentul total q·L²/8 se împarte între ele
    let m_tot = 1.35 * 5.0 * 2.4 * 2.4 / 8.0;
    let per_layer = |r: &WallMemberResult| in_knm(r.forces.m_y).abs();
    let sum = per_layer(&p.top_chord) * 2.0
        + per_layer(&p.bottom_chord) * 2.0
        + per_layer(p.mid_chords.as_ref().unwrap()) * 4.0;
    assert!((sum - m_tot).abs() / m_tot < 0.05, "{sum} {m_tot}");
}

#[test]
fn chord_layers_set_separately() {
    let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
    let combos = combinations::uls_fundamental(&actions);
    let mut sp = spec(VierendeelJoint::Screwed);
    sp.chord_layers = 1;
    let single = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    sp.bottom_chord_layers = Some(2);
    let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert!(r.bottom_chord.description.contains("2 straturi"));
    assert!(!r.top_chord.description.contains("straturi"));
    assert!(r.deflection[0] < single.deflection[0]);
    assert!(r.bottom_chord.max_utilization < single.bottom_chord.max_utilization);
    // talpa dintre rânduri: șuruburile fiecărui rând trec doar prin talpa propriului modul
    sp.mid_chord_layers = Some(2);
    assert_eq!(sp.screw_head_thickness(ChordLevel::Mid), 50.0);
    assert_eq!(sp.screw_head_thickness(ChordLevel::Bottom), 100.0);
    assert_eq!(sp.screw_head_thickness(ChordLevel::Top), 50.0);
    assert_eq!(sp.mid_layers(), 2);
    sp.mid_chord_layers = None;
    assert_eq!(sp.mid_layers(), 3);
}

#[test]
fn rows_with_their_own_post_spacing() {
    let actions = vec![wc_actions::Action::new("G", ActionKind::Permanent)];
    let combos = combinations::uls_fundamental(&actions);
    let mut sp = spec(VierendeelJoint::Screwed);
    sp.depth = 0.45;
    sp.upper_rows = vec![VierendeelRow::new(0.4)];
    let same = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    // rândul de sus cu 5 câmpuri (montanți pe alte verticale decât cei 4 de jos)
    sp.upper_rows[0].panels = Some(5);
    let r = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert!(
        r.posts.description.starts_with("11 montanți"),
        "{}",
        r.posts.description
    );
    assert!(r.top_chord.description.contains("4 / 5"));
    assert!(r.deflection[0] > 0.0);
    // un montant în plus în rândul de sus: puțin mai rigid
    assert!(
        r.deflection[0] < same.deflection[0] * 1.05,
        "{} {}",
        r.deflection[0],
        same.deflection[0]
    );
    // număr impar de câmpuri jos: săgeata tot la mijlocul golului
    sp.panels = 3;
    sp.upper_rows[0].panels = None;
    let odd = analyze_vierendeel(&sp, 2.4, &[5.0], &combos).unwrap();
    assert!(odd.deflection[0] > 0.0);
}
