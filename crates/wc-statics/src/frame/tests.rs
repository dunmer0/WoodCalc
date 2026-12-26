use super::*;
use wc_common::units::{in_kn, in_knm, in_mm, kn_per_m, mm2, mm4, n_mm2};
use wc_common::units::{kn, m};

fn beam_member(i: usize, j: usize, shear: bool) -> Member {
    Member {
        i,
        j,
        e: n_mm2(11000.0),
        g: n_mm2(690.0),
        area: mm2(100.0 * 200.0),
        inertia: mm4(100.0 * 200f64.powi(3) / 12.0),
        shear_factor: if shear { 5.0 / 6.0 } else { 0.0 },
        hinge_i: false,
        hinge_j: false,
        hinges: vec![],
    }
}

fn ss_beam(l: f64, shear: bool) -> Frame {
    Frame {
        nodes: vec![Node::new(m(0.0), m(0.0)), Node::new(m(l), m(0.0))],
        members: vec![beam_member(0, 1, shear)],
        supports: vec![Support::pinned(0), Support::roller(1)],
        segments: 20,
    }
}

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{a} != {b}");
}

fn max_by<F: Fn(&Station) -> f64>(r: &MemberResult, f: F) -> f64 {
    r.stations.iter().map(f).fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn simply_supported_udl() {
    // q = 2 kN/m, L = 4 m: M = qL²/8 = 4 kNm, R = 4 kN, w = 5qL⁴/384EI = 9.0909 mm
    let f = ss_beam(4.0, false);
    let lc = LoadCase {
        member_loads: vec![(
            0,
            MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength),
        )],
        ..Default::default()
    };
    let r = solve(&f, &lc).unwrap();
    let mr = &r.members[0];
    close(max_by(mr, |s| in_knm(s.m)), 4.0, 1e-9);
    close(in_kn(mr.stations[0].v), 4.0, 1e-9);
    close(in_kn(mr.stations.last().unwrap().v), -4.0, 1e-9);
    close(-max_by(mr, |s| -in_mm(s.w)), -9.0909, 1e-4);
    close(in_kn(r.reactions[0].fz), 4.0, 1e-9);
    close(in_kn(r.reactions[1].fz), 4.0, 1e-9);
}

#[test]
fn shear_deformation_added() {
    // w_v = q L² / (8 κ G A) = 2·4000² /(8·(5/6)·690·20000) = 0.3478 mm
    let f = ss_beam(4.0, true);
    let lc = LoadCase {
        member_loads: vec![(
            0,
            MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength),
        )],
        ..Default::default()
    };
    let r = solve(&f, &lc).unwrap();
    let wmax = -max_by(&r.members[0], |s| -in_mm(s.w));
    close(wmax, -(9.0909 + 0.34783), 1e-4);
}

#[test]
fn point_load_midspan() {
    // P = 10 kN la L/2, L = 4: M = PL/4 = 10, salt de V
    let f = ss_beam(4.0, false);
    let lc = LoadCase {
        member_loads: vec![(
            0,
            MemberLoad::Point {
                force: kn(10.0),
                at: m(2.0),
                direction: LoadDirection::GravityLength,
            },
        )],
        ..Default::default()
    };
    let r = solve(&f, &lc).unwrap();
    let mr = &r.members[0];
    close(max_by(mr, |s| in_knm(s.m)), 10.0, 1e-9);
    let at_mid: Vec<f64> = mr
        .stations
        .iter()
        .filter(|s| (in_mm(s.x) - 2000.0).abs() < 1e-6)
        .map(|s| in_kn(s.v))
        .collect();
    assert!(at_mid.contains(&5.0) || at_mid.iter().any(|v| (v - 5.0).abs() < 1e-9));
    assert!(at_mid.iter().any(|v| (v + 5.0).abs() < 1e-9));
}

#[test]
fn two_span_continuous() {
    // Grindă continuă pe 2 deschideri egale L=4, q=2: M reazem intermediar = −qL²/8 = −4, R_mijloc = 1.25 qL = 10
    let f = Frame {
        nodes: vec![
            Node::new(m(0.0), m(0.0)),
            Node::new(m(4.0), m(0.0)),
            Node::new(m(8.0), m(0.0)),
        ],
        members: vec![beam_member(0, 1, false), beam_member(1, 2, false)],
        supports: vec![Support::pinned(0), Support::roller(1), Support::roller(2)],
        segments: 10,
    };
    let q = MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength);
    let lc = LoadCase {
        member_loads: vec![(0, q), (1, q)],
        ..Default::default()
    };
    let r = solve(&f, &lc).unwrap();
    close(in_knm(r.members[0].stations.last().unwrap().m), -4.0, 1e-9);
    close(in_kn(r.reactions[1].fz), 10.0, 1e-9);
    close(in_kn(r.reactions[0].fz), 3.0, 1e-9);
}

#[test]
fn cantilever_point() {
    // Consolă L=2, P=3 la capăt: M încastrare = −6, w = PL³/3EI
    let f = Frame {
        nodes: vec![Node::new(m(0.0), m(0.0)), Node::new(m(2.0), m(0.0))],
        members: vec![beam_member(0, 1, false)],
        supports: vec![Support::fixed(0)],
        segments: 4,
    };
    let lc = LoadCase {
        member_loads: vec![(
            0,
            MemberLoad::Point {
                force: kn(3.0),
                at: m(2.0),
                direction: LoadDirection::GravityLength,
            },
        )],
        ..Default::default()
    };
    let r = solve(&f, &lc).unwrap();
    close(in_knm(r.members[0].stations[0].m), -6.0, 1e-9);
    let ei = 11000.0 * 100.0 * 200f64.powi(3) / 12.0;
    close(
        in_mm(r.members[0].stations.last().unwrap().w),
        -3000.0 * 2000f64.powi(3) / (3.0 * ei),
        1e-9,
    );
    close(in_knm(r.reactions[0].my), 6.0, 1e-9);
}

#[test]
fn inclined_rafter_projected_load() {
    // Căprior înclinat la 30°, proiecție L=4, zăpadă 2 kN/m pe proiecție: M max = qL²/8 = 4 kNm,
    // reacțiuni verticale 4 kN; N variază liniar
    let ang = 30f64.to_radians();
    let f = Frame {
        nodes: vec![
            Node::new(m(0.0), m(0.0)),
            Node::new(m(4.0), m(4.0 * ang.tan())),
        ],
        members: vec![beam_member(0, 1, false)],
        supports: vec![Support::pinned(0), Support::roller(1)],
        segments: 20,
    };
    let lc = LoadCase {
        member_loads: vec![(
            0,
            MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityProjected),
        )],
        ..Default::default()
    };
    let r = solve(&f, &lc).unwrap();
    close(max_by(&r.members[0], |s| in_knm(s.m)), 4.0, 1e-9);
    close(
        in_kn(r.reactions[0].fz) + in_kn(r.reactions[1].fz),
        8.0,
        1e-9,
    );
    close(
        in_kn(r.reactions[1].fz),
        4.0 / ang.cos().powi(2) * ang.cos().powi(2),
        1e-9,
    );
}

/// O forță concentrată verticală pe un căprior înclinat ajunge întreagă pe reazeme, oricum ar
/// fi dată direcția ei („pe lungime” sau „pe proiecție”). Înainte, „pe proiecție” o înmulțea
/// cu cos α.
#[test]
fn point_load_on_inclined_rafter_is_not_reduced() {
    let ang = 30f64.to_radians();
    let f = Frame {
        nodes: vec![
            Node::new(m(0.0), m(0.0)),
            Node::new(m(4.0), m(4.0 * ang.tan())),
        ],
        members: vec![beam_member(0, 1, false)],
        supports: vec![Support::pinned(0), Support::roller(1)],
        segments: 20,
    };
    for direction in [
        LoadDirection::GravityLength,
        LoadDirection::GravityProjected,
    ] {
        let lc = LoadCase {
            member_loads: vec![(
                0,
                MemberLoad::Point {
                    force: kn(10.0),
                    at: m(2.0 / ang.cos()),
                    direction,
                },
            )],
            ..Default::default()
        };
        let r = solve(&f, &lc).unwrap();
        close(
            in_kn(r.reactions[0].fz) + in_kn(r.reactions[1].fz),
            10.0,
            1e-9,
        );
        // M = P·L/4 pe proiecție
        close(max_by(&r.members[0], |s| in_knm(s.m)), 10.0, 1e-9);
    }
}

#[test]
fn hinge_makes_gerber_beam() {
    // Consolă încastrată + bară articulată rezemată simplu: articulația are M = 0
    let f = Frame {
        nodes: vec![
            Node::new(m(0.0), m(0.0)),
            Node::new(m(2.0), m(0.0)),
            Node::new(m(5.0), m(0.0)),
        ],
        members: vec![
            beam_member(0, 1, false),
            Member {
                hinge_i: true,
                ..beam_member(1, 2, false)
            },
        ],
        supports: vec![Support::fixed(0), Support::roller(2)],
        segments: 6,
    };
    let q = MemberLoad::uniform(kn_per_m(2.0), LoadDirection::GravityLength);
    let lc = LoadCase {
        member_loads: vec![(0, q), (1, q)],
        ..Default::default()
    };
    let r = solve(&f, &lc).unwrap();
    close(in_knm(r.members[1].stations[0].m), 0.0, 1e-9);
    close(in_kn(r.reactions[1].fz), 3.0, 1e-9); // qL/2 pe bara de 3 m
}

#[test]
fn mechanism_detected() {
    let f = Frame {
        nodes: vec![Node::new(m(0.0), m(0.0)), Node::new(m(4.0), m(0.0))],
        members: vec![beam_member(0, 1, false)],
        supports: vec![Support::roller(0), Support::roller(1)],
        segments: 2,
    };
    assert_eq!(solve(&f, &LoadCase::default()), Err(StaticsError::Unstable));
}
