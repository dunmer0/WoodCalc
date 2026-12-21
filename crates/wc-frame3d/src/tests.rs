use super::*;

fn rect(b: f64, h: f64) -> (f64, f64, f64, f64) {
    let (s, l) = if b < h { (b, h) } else { (h, b) };
    let it = s.powi(3) * l * (1.0 / 3.0 - 0.21 * s / l * (1.0 - s.powi(4) / (12.0 * l.powi(4))));
    (b * h, b * h.powi(3) / 12.0, h * b.powi(3) / 12.0, it)
}

fn bar(i: usize, j: usize) -> Bar {
    let (a, iy, iz, it) = rect(100.0, 200.0);
    Bar {
        i,
        j,
        e: 11000.0,
        g: 690.0,
        area: a,
        iy,
        iz,
        it,
        kappa: 0.0,
        hinge_i: false,
        hinge_j: false,
        roll_deg: 0.0,
    }
}

fn n(x: f64, y: f64, z: f64) -> Node {
    Node { x, y, z }
}

fn max_by(st: &[Station], f: impl Fn(&Station) -> f64) -> f64 {
    st.iter().map(f).fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn simply_supported_beam_udl() {
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(4.0, 0.0, 0.0)],
        bars: vec![bar(0, 1)],
        supports: vec![
            Support {
                node: 0,
                ux: true,
                uy: true,
                uz: true,
                rx: true,
                ..Default::default()
            },
            Support {
                node: 1,
                uy: true,
                uz: true,
                ..Default::default()
            },
        ],
        segments: 8,
    };
    let lc = LoadCase {
        bar_loads: vec![BarLoad {
            bar: 0,
            q1: -2.0,
            q2: -2.0,
            a: 0.0,
            b: None,
            dir: Dir::Z,
            projected: false,
        }],
        ..Default::default()
    };
    let r = solve(&m, &[lc]).unwrap();
    let st = &r[0].bars[0].stations;
    let mmax = max_by(st, |s| s.my);
    assert!((mmax - 4.0).abs() < 1e-6, "M = {mmax}");
    assert!((r[0].reactions[0].f[2] - 4.0).abs() < 1e-6);
    assert!((r[0].reactions[1].f[2] - 4.0).abs() < 1e-6);
    // săgeata 5qL⁴/384EI
    let ei = 11000.0e3 * 100.0 * 200.0f64.powi(3) / 12.0 * 1e-12;
    let w = 5.0 * 2.0 * 4.0f64.powi(4) / (384.0 * ei) * 1000.0;
    let wmin = st.iter().map(|s| s.u[2]).fold(0.0, f64::min);
    assert!((wmin + w).abs() < 1e-3 * w, "w = {wmin}, expected {w}");
    let wrel = st.iter().map(|s| s.w[1]).fold(0.0, f64::min);
    assert!((wrel + w).abs() < 1e-3 * w);
    // forța tăietoare la capete ±4
    assert!((st[0].vz.abs() - 4.0).abs() < 1e-6);
}

#[test]
fn projected_load_on_inclined_bar() {
    // căprior înclinat 45°, 2 kN/m pe orizontală → R vertical total = 2·Lh
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(3.0, 0.0, 3.0)],
        bars: vec![bar(0, 1)],
        supports: vec![
            Support::pinned(0),
            Support {
                node: 1,
                ux: false,
                uy: true,
                uz: true,
                rx: true,
                ..Default::default()
            },
        ],
        segments: 4,
    };
    let lc = LoadCase {
        bar_loads: vec![BarLoad {
            bar: 0,
            q1: -2.0,
            q2: -2.0,
            a: 0.0,
            b: None,
            dir: Dir::Z,
            projected: true,
        }],
        ..Default::default()
    };
    let r = solve(&m, &[lc]).unwrap();
    let rz: f64 = r[0].reactions.iter().map(|x| x.f[2]).sum();
    assert!((rz - 6.0).abs() < 1e-6, "{rz}");
    // M max = q·Lh²/8 = 2·9/8
    let mmax = max_by(&r[0].bars[0].stations, |s| s.my);
    assert!((mmax - 2.25).abs() < 1e-6, "{mmax}");
}

#[test]
fn cantilever_in_plan_and_torsion() {
    // consolă pe Y, forță pe X la capăt: Mz la încastrare = P·L; torsiune: rotirea T·L/GJ
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(0.0, 2.0, 0.0)],
        bars: vec![bar(0, 1)],
        supports: vec![Support::fixed(0)],
        segments: 4,
    };
    let lc1 = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [3.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let lc2 = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        }],
        ..Default::default()
    };
    let r = solve(&m, &[lc1, lc2]).unwrap();
    let s0 = r[0].bars[0].stations[0];
    assert!(
        (s0.mz.abs() - 6.0).abs() < 1e-6 && s0.my.abs() < 1e-9,
        "{s0:?}"
    );
    assert!((r[0].reactions[0].f[0] + 3.0).abs() < 1e-9);
    let (_, _, _, it) = rect(100.0, 200.0);
    let gj = 690.0e3 * it * 1e-12;
    let rot = r[1].displacements[1][4];
    assert!((rot - 2.0 / gj).abs() < 1e-6 * rot.abs(), "{rot}");
    assert!((r[1].bars[0].stations[0].t.abs() - 1.0).abs() < 1e-9);
}

#[test]
fn hinged_pyramid_is_stable() {
    // patru bare articulate care se întâlnesc în vârf: rotirile vârfului se blochează automat
    let mut bars: Vec<Bar> = (0..4)
        .map(|k| Bar {
            hinge_i: true,
            hinge_j: true,
            ..bar(k, 4)
        })
        .collect();
    bars.iter_mut().for_each(|b| b.kappa = 5.0 / 6.0);
    let m = Model {
        nodes: vec![
            n(0.0, 0.0, 0.0),
            n(4.0, 0.0, 0.0),
            n(4.0, 4.0, 0.0),
            n(0.0, 4.0, 0.0),
            n(2.0, 2.0, 2.0),
        ],
        bars,
        supports: (0..4).map(Support::pinned).collect(),
        segments: 4,
    };
    let lc = LoadCase {
        node_loads: vec![NodeLoad {
            node: 4,
            f: [0.0, 0.0, -10.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let r = solve(&m, &[lc]).unwrap();
    let rz: f64 = r[0].reactions.iter().map(|x| x.f[2]).sum();
    assert!((rz - 10.0).abs() < 1e-6);
    // N = −10/4 / sin α, sin α = 2/√12
    let nexp = -2.5 / (2.0 / 12f64.sqrt());
    for b in &r[0].bars {
        assert!((b.stations[0].n - nexp).abs() < 1e-4, "{}", b.stations[0].n);
        assert!(b
            .stations
            .iter()
            .all(|s| s.my.abs() < 1e-6 && s.mz.abs() < 1e-6));
    }
}

#[test]
fn hinged_portal_is_mechanism() {
    // doi stâlpi articulați la bază, grindă articulată pe ei: mecanism pe X
    let m = Model {
        nodes: vec![
            n(0.0, 0.0, 0.0),
            n(0.0, 0.0, 3.0),
            n(4.0, 0.0, 3.0),
            n(4.0, 0.0, 0.0),
        ],
        bars: vec![
            bar(0, 1),
            Bar {
                hinge_i: true,
                hinge_j: true,
                ..bar(1, 2)
            },
            bar(3, 2),
        ],
        supports: vec![Support::pinned(0), Support::pinned(3)],
        segments: 2,
    };
    let lc = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let e = solve(&m, &[lc]).unwrap_err();
    assert!(matches!(e, FrameError::Mechanism { .. }), "{e:?}");
}

#[test]
fn knee_braced_portal_takes_sway() {
    // același cadru, cu contrafișe articulate: stabil, echilibrul pe orizontală
    let mut nodes = vec![
        n(0.0, 0.0, 0.0),
        n(0.0, 0.0, 3.0),
        n(4.0, 0.0, 3.0),
        n(4.0, 0.0, 0.0),
    ];
    nodes.extend([
        n(0.0, 0.0, 2.4),
        n(0.6, 0.0, 3.0),
        n(4.0, 0.0, 2.4),
        n(3.4, 0.0, 3.0),
    ]);
    let h = |b: Bar| Bar {
        hinge_i: true,
        hinge_j: true,
        ..b
    };
    let m = Model {
        nodes,
        bars: vec![
            bar(0, 4),
            bar(4, 1),
            bar(3, 6),
            bar(6, 2),
            bar(1, 5),
            bar(5, 7),
            bar(7, 2),
            h(bar(4, 5)),
            h(bar(6, 7)),
        ],
        supports: vec![
            Support {
                node: 0,
                ux: true,
                uy: true,
                uz: true,
                rx: true,
                rz: true,
                ..Default::default()
            },
            Support {
                node: 3,
                ux: true,
                uy: true,
                uz: true,
                rx: true,
                rz: true,
                ..Default::default()
            },
        ],
        segments: 4,
    };
    let lc = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [2.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let r = solve(&m, &[lc]).unwrap();
    let rx: f64 = r[0].reactions.iter().map(|x| x.f[0]).sum();
    assert!((rx + 2.0).abs() < 1e-6, "{rx}");
    // momentul total al reacțiilor față de baza stângă echilibrează 2 kN · 3 m
    let rz3 = r[0].reactions[1].f[2];
    assert!((rz3 * 4.0 - 6.0).abs() < 1e-6, "{rz3}");
}

#[test]
fn point_load_splits_bar() {
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(5.0, 0.0, 0.0)],
        bars: vec![bar(0, 1)],
        supports: vec![
            Support {
                node: 0,
                ux: true,
                uy: true,
                uz: true,
                rx: true,
                ..Default::default()
            },
            Support {
                node: 1,
                uy: true,
                uz: true,
                ..Default::default()
            },
        ],
        segments: 2,
    };
    let lc = LoadCase {
        bar_points: vec![BarPoint {
            bar: 0,
            f: -10.0,
            at: 1.3,
            dir: Dir::Z,
        }],
        ..Default::default()
    };
    let r = solve(&m, &[lc]).unwrap();
    let mmax = max_by(&r[0].bars[0].stations, |s| s.my);
    let exp = 10.0 * 1.3 * 3.7 / 5.0;
    assert!((mmax - exp).abs() < 1e-6, "{mmax} vs {exp}");
}
