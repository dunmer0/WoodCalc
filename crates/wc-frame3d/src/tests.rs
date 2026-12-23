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
        shear_y: 0.0,
        hinge_i: false,
        hinge_j: false,
        roll_deg: 0.0,
        end_i: EndSprings::default(),
        end_j: EndSprings::default(),
        tension_only: false,
        compression_only: false,
        ecc_i: None,
        ecc_j: None,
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
        panels: vec![],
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
        panels: vec![],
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
        panels: vec![],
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
        panels: vec![],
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
        panels: vec![],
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
        panels: vec![],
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
        panels: vec![],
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

#[test]
fn rotational_end_springs_reduce_fixed_end_moment() {
    // grindă dublu încastrată prin arcuri de rotire k = 2EI/L la ambele capete, q uniform:
    // M_capăt = qL²/12 · 1/(1 + 2EI/(kL)) = qL²/24
    let l = 4.0;
    let mut b = bar(0, 1);
    let ei = b.e * 1e3 * b.iy * 1e-12; // kNm²
    let k = 2.0 * ei / l;
    b.end_i.ry = Some(k);
    b.end_j.ry = Some(k);
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(l, 0.0, 0.0)],
        bars: vec![b],
        supports: vec![Support::fixed(0), Support::fixed(1)],
        segments: 8,
        panels: vec![],
    };
    let q = 3.0;
    let case = LoadCase {
        bar_loads: vec![BarLoad {
            bar: 0,
            q1: -q,
            q2: -q,
            a: 0.0,
            b: None,
            dir: Dir::Z,
            projected: false,
        }],
        ..Default::default()
    };
    let r = solve(&m, &[case]).unwrap();
    let st = &r[0].bars[0].stations;
    let m_end = st[0].my;
    let m_mid = st.iter().find(|s| (s.x - l / 2.0).abs() < 1e-9).unwrap().my;
    let exp = q * l * l / 24.0;
    assert!((m_end.abs() - exp).abs() < 1e-6 * exp, "{m_end} vs {exp}");
    assert!((m_mid - (q * l * l / 8.0 - exp)).abs() < 1e-6, "{m_mid}");
}

#[test]
fn axial_slip_spring_adds_flexibility() {
    // consolă axială: u = P·L/EA + P/k
    let l = 3.0;
    let mut b = bar(0, 1);
    b.end_i.ux = Some(5.0); // kN/mm
    let ea = b.e * 1e3 * b.area * 1e-6;
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(l, 0.0, 0.0)],
        bars: vec![b],
        supports: vec![Support::fixed(0)],
        segments: 4,
        panels: vec![],
    };
    let p = 10.0;
    let case = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [p, 0.0, 0.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let r = solve(&m, &[case]).unwrap();
    let u = r[0].displacements[1][0]; // mm
    let exp = (p * l / ea) * 1e3 + p / 5.0;
    assert!((u - exp).abs() < 1e-9 * exp.max(1.0), "{u} vs {exp}");
}

#[test]
fn tension_only_braces_take_one_direction() {
    // cadru 4 × 3 m, stâlpi și grindă articulate, două diagonale doar întinse; H la vârf
    let (w, h) = (4.0, 3.0);
    let nodes = vec![
        n(0.0, 0.0, 0.0),
        n(w, 0.0, 0.0),
        n(0.0, 0.0, h),
        n(w, 0.0, h),
    ];
    let mut bars = vec![bar(0, 2), bar(1, 3), bar(2, 3), bar(0, 3), bar(1, 2)];
    for b in bars.iter_mut() {
        b.hinge_i = true;
        b.hinge_j = true;
    }
    bars[3].tension_only = true;
    bars[4].tension_only = true;
    let mut supports: Vec<Support> = vec![Support::pinned(0), Support::pinned(1)];
    // ieșirea din planul cadrului
    for k in [2, 3] {
        supports.push(Support {
            node: k,
            uy: true,
            rx: true,
            rz: true,
            ..Default::default()
        });
    }
    let m = Model {
        nodes,
        bars,
        supports,
        segments: 2,
        panels: vec![],
    };
    let hx = 10.0;
    let case = LoadCase {
        node_loads: vec![NodeLoad {
            node: 2,
            f: [hx, 0.0, 0.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let lin = solve(&m, std::slice::from_ref(&case)).unwrap();
    let nl = solve_unilateral(
        &m,
        std::slice::from_ref(&case),
        std::slice::from_ref(&case),
        false,
    )
    .unwrap();
    let nmean = |r: &CaseResult, b: usize| {
        r.bars[b].stations.iter().map(|s| s.n).sum::<f64>() / r.bars[b].stations.len() as f64
    };
    // liniar: ambele diagonale lucrează (una întinsă, una comprimată)
    assert!(nmean(&lin[0], 3) > 1.0 && nmean(&lin[0], 4) < -1.0);
    // neliniar: doar diagonala întinsă (0 → 3), cu toată forța: N = H / cos
    let d = (w * w + h * h).sqrt();
    let r = &nl[0];
    assert!(r.converged && r.slack == vec![4], "{:?}", r.slack);
    assert!(
        (nmean(&r.result, 3) - hx * d / w).abs() < 1e-4,
        "{}",
        nmean(&r.result, 3)
    );
    assert!(nmean(&r.result, 4).abs() < 1e-3);
}

/// Bara excentrică (brațe rigide la capete) = același model desenat cu bare de legătură de la
/// noduri la axa barei, la limita legăturilor infinit rigide (extrapolare din două rigidități).
#[test]
fn eccentric_bar_matches_explicit_rigid_links() {
    let e = [0.0, 0.05, 0.1];
    let l = 1.5;
    let fixed = Support {
        node: 0,
        ux: true,
        uy: true,
        uz: true,
        rx: true,
        ry: true,
        rz: true,
        ..Default::default()
    };
    let load = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [10.0, 1.0, -2.0, 0.0, 0.0, 0.0],
        }],
        bar_loads: vec![BarLoad {
            bar: 0,
            q1: -1.0,
            q2: -1.0,
            a: 0.0,
            b: None,
            dir: Dir::Z,
            projected: false,
        }],
        ..Default::default()
    };
    let mut b = bar(0, 1);
    b.ecc_i = Some(e);
    b.ecc_j = Some(e);
    let m1 = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(l, 0.0, 0.0)],
        bars: vec![b],
        supports: vec![fixed],
        segments: 8,
        panels: vec![],
    };
    let r1 = &solve(&m1, std::slice::from_ref(&load)).unwrap()[0];
    let linked = |k: f64| {
        let stiff = |i, j| Bar {
            e: 11000.0 * k,
            g: 690.0 * k,
            ..bar(i, j)
        };
        let m2 = Model {
            nodes: vec![
                n(0.0, 0.0, 0.0),
                n(l, 0.0, 0.0),
                n(e[0], e[1], e[2]),
                n(l + e[0], e[1], e[2]),
            ],
            bars: vec![bar(2, 3), stiff(0, 2), stiff(3, 1)],
            supports: vec![fixed],
            segments: 8,
            panels: vec![],
        };
        solve(&m2, std::slice::from_ref(&load)).unwrap().remove(0)
    };
    // r(k) ≈ r∞ + c/k
    let (ra, rb) = (linked(100.0), linked(200.0));
    let ext = |a: f64, b: f64| 2.0 * b - a;
    for k in 0..6 {
        let c = ext(ra.displacements[1][k], rb.displacements[1][k]);
        let a = r1.displacements[1][k];
        assert!(
            (a - c).abs() < 2e-3 * c.abs().max(1e-2),
            "dof {k}: {a} vs {c}"
        );
        let c = ext(ra.reactions[0].f[k], rb.reactions[0].f[k]);
        let a = r1.reactions[0].f[k];
        assert!(
            (a - c).abs() < 1e-3 * c.abs().max(1.0),
            "reacțiunea {k}: {a} vs {c}"
        );
    }
    let s1 = &r1.bars[0].stations;
    for (q, a) in s1.iter().enumerate() {
        let (sa, sb) = (&ra.bars[0].stations[q], &rb.bars[0].stations[q]);
        let my = ext(sa.my, sb.my);
        let mz = ext(sa.mz, sb.mz);
        assert!(
            (a.my - my).abs() < 2e-3 * my.abs().max(1.0),
            "My {} vs {my}",
            a.my
        );
        assert!(
            (a.mz - mz).abs() < 2e-3 * mz.abs().max(1.0),
            "Mz {} vs {mz}",
            a.mz
        );
        assert!(
            (a.n - sb.n).abs() < 1e-3 * sb.n.abs().max(1.0),
            "N {} vs {}",
            a.n,
            sb.n
        );
    }
    // momentul din excentricitate: forța axială de 10 kN la 0,1 m
    assert!(s1.iter().any(|s| s.my.abs() > 0.5));
}

fn node_load(node: usize, f: [f64; 6]) -> LoadCase {
    LoadCase {
        node_loads: vec![NodeLoad { node, f }],
        ..Default::default()
    }
}

/// Consolă verticală comprimată și înclinată: M la bază = P·φ·tan(kL)/k (soluția exactă)
#[test]
fn second_order_leaning_cantilever() {
    use crate::second_order::{Cache, SecondOrder};
    let l = 4.0;
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(0.0, 0.0, l)],
        bars: vec![bar(0, 1)],
        supports: vec![Support::fixed(0)],
        segments: 8,
        panels: vec![],
    };
    let so = SecondOrder::new(&m, &[]).unwrap();
    let (p, phi) = (20.0, 0.005);
    let c = node_load(1, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let (_, iy, iz, _) = rect(100.0, 200.0);
    // la bara verticală z local (h) = X global
    for (sway, i) in [([phi, 0.0], iy), ([0.0, phi], iz)] {
        let ei = 11000.0 * i * 1e-9;
        let k = (p / ei).sqrt();
        let s = so.combination(&c, sway, &mut Cache::default());
        assert!(s.stable && s.converged);
        let st = &s.result.bars[0].stations;
        let mb = st[0].my.hypot(st[0].mz);
        let exact = p * phi * (k * l).tan() / k;
        assert!((mb / exact - 1.0).abs() < 1e-3, "{mb} vs {exact}");
        // înclinarea nu adaugă forțe orizontale din exterior
        assert!(s.result.reactions[0].f[0].abs() < 1e-9);
        assert!((s.result.reactions[0].f[2] - p).abs() < 1e-6);
        // α_cr = π²EI/(4L²)/P, pe axa slabă
        let ncr = std::f64::consts::PI.powi(2) * 11000.0 * iz * 1e-9 / (4.0 * l * l);
        let a = so.critical_factor(&s, 100.0).unwrap();
        assert!((a / (ncr / p) - 1.0).abs() < 2e-3, "{a} vs {}", ncr / p);
    }
    let s = so.combination(
        &node_load(1, [0.0, 0.0, -60.0, 0.0, 0.0, 0.0]),
        [phi, 0.0],
        &mut Cache::default(),
    );
    assert!(!s.stable);
}

/// Cu eforturi mici, calculul condensat dă rezultatele de ordinul 1 ale lui `solve`
#[test]
fn second_order_tends_to_first_order() {
    use crate::second_order::{Cache, SecondOrder};
    let mut b = [bar(0, 1), bar(1, 2), bar(3, 2), bar(0, 2)];
    b[1].end_i.ry = Some(50.0);
    b[1].hinge_j = true;
    b[1].ecc_i = Some([0.0, 0.05, 0.15]);
    b[1].ecc_j = Some([0.0, 0.05, 0.15]);
    b[3].hinge_i = true;
    b[3].hinge_j = true;
    b[2].kappa = 5.0 / 6.0;
    let m = Model {
        nodes: vec![
            n(0.0, 0.0, 0.0),
            n(0.0, 0.0, 3.0),
            n(4.0, 0.5, 3.0),
            n(4.0, 0.5, 0.0),
        ],
        bars: b.to_vec(),
        supports: vec![Support::fixed(0), Support::fixed(3)],
        segments: 4,
        panels: vec![],
    };
    let c = LoadCase {
        bar_loads: vec![BarLoad {
            bar: 1,
            q1: -1e-4,
            q2: -3e-4,
            a: 0.5,
            b: None,
            dir: Dir::Z,
            projected: false,
        }],
        bar_points: vec![BarPoint {
            bar: 0,
            f: 2e-4,
            at: 1.1,
            dir: Dir::Y,
        }],
        node_loads: vec![NodeLoad {
            node: 1,
            f: [1e-4, 2e-4, 0.0, 0.0, 1e-4, 0.0],
        }],
    };
    let a = solve(&m, std::slice::from_ref(&c)).unwrap().remove(0);
    let so = SecondOrder::new(&m, std::slice::from_ref(&c)).unwrap();
    let r = so.combination(&c, [0.0, 0.0], &mut Cache::default()).result;
    for (x, y) in a.bars.iter().zip(&r.bars) {
        assert_eq!(x.stations.len(), y.stations.len());
        for (s, t) in x.stations.iter().zip(&y.stations) {
            for (p, q) in [
                (s.x, t.x),
                (s.n, t.n),
                (s.vy, t.vy),
                (s.vz, t.vz),
                (s.t, t.t),
                (s.my, t.my),
                (s.mz, t.mz),
                (s.u[0], t.u[0]),
                (s.u[1], t.u[1]),
                (s.u[2], t.u[2]),
                (s.w[0], t.w[0]),
                (s.w[1], t.w[1]),
            ] {
                assert!((p - q).abs() < 1e-7, "{s:?}\n{t:?}");
            }
        }
    }
    for (x, y) in a.reactions.iter().zip(&r.reactions) {
        for q in 0..6 {
            assert!((x.f[q] - y.f[q]).abs() < 1e-7);
        }
    }
}

/// Cadru cu două diagonale doar întinse: încărcarea verticală le-ar scoate pe amândouă din lucru,
/// dar la înclinare una se întinde și ține cadrul
#[test]
fn second_order_tension_only_braces_hold_sway() {
    use crate::second_order::{Cache, SecondOrder};
    let mut b = [bar(0, 1), bar(1, 2), bar(3, 2), bar(0, 2), bar(3, 1)];
    b[1].hinge_i = true;
    b[1].hinge_j = true;
    for k in [3, 4] {
        b[k].hinge_i = true;
        b[k].hinge_j = true;
        b[k].tension_only = true;
        b[k].area = 200.0;
    }
    let pin = |node| Support {
        node,
        ux: true,
        uy: true,
        uz: true,
        rx: true,
        rz: true,
        ..Default::default()
    };
    let m = Model {
        nodes: vec![
            n(0.0, 0.0, 0.0),
            n(0.0, 0.0, 3.0),
            n(4.0, 0.0, 3.0),
            n(4.0, 0.0, 0.0),
        ],
        bars: b.to_vec(),
        supports: vec![pin(0), pin(3)],
        segments: 4,
        panels: vec![],
    };
    let mut c = node_load(1, [0.0, 0.0, -30.0, 0.0, 0.0, 0.0]);
    c.node_loads.push(NodeLoad {
        node: 2,
        f: [0.0, 0.0, -30.0, 0.0, 0.0, 0.0],
    });
    let so = SecondOrder::new(&m, &[]).unwrap();
    for (sx, slack) in [(0.005, 4), (-0.005, 3)] {
        let s = so.combination(&c, [sx, 0.0], &mut Cache::default());
        assert!(s.stable && s.converged, "{s:?}");
        assert_eq!(s.slack, vec![slack]);
        // diagonala întinsă duce ΣP·φ = 0,3 kN pe orizontală, mărit de efectul P-Δ
        let on = 7 - slack;
        let nb = s.result.bars[on].stations[0].n * 0.8;
        assert!(nb > 0.3 && nb < 0.36, "{nb}");
    }
}

/// Grindă pe trei reazeme cu cel din mijloc elastic: R = k·u; la k mare = reazem rigid.
#[test]
fn elastic_support() {
    let nodes = vec![n(0.0, 0.0, 0.0), n(2.0, 0.0, 0.0), n(4.0, 0.0, 0.0)];
    let mk = |k: Option<f64>| {
        let mut mid = Support {
            node: 1,
            uz: true,
            ..Default::default()
        };
        mid.k[2] = k;
        let mut s0 = Support::pinned(0);
        s0.rx = true;
        Model {
            nodes: nodes.clone(),
            bars: vec![bar(0, 1), bar(1, 2)],
            supports: vec![s0, mid, Support::pinned(2)],
            segments: 4,
            panels: vec![],
        }
    };
    let case = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [0.0, 0.0, -10.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let one = std::slice::from_ref(&case);
    let soft = solve(&mk(Some(2.0)), one).unwrap().remove(0);
    let u = soft.displacements[1][2];
    assert!(u < 0.0);
    assert!((soft.reactions[1].f[2] + 2.0 * u).abs() < 1e-9);
    let sum: f64 = soft.reactions.iter().map(|r| r.f[2]).sum();
    assert!((sum - 10.0).abs() < 1e-6, "{sum}");
    let hard = solve(&mk(Some(1e6)), one).unwrap().remove(0);
    let rigid = solve(&mk(None), one).unwrap().remove(0);
    assert!((hard.reactions[1].f[2] - rigid.reactions[1].f[2]).abs() < 1e-3);
}

/// Grindă cu consolă, forță la capătul consolei: reazemul din spate, care doar apasă, se
/// desprinde; cu lest destul rămâne în lucru.
#[test]
fn support_lifts_off() {
    let back = Support {
        node: 0,
        uz: true,
        compression_only: true,
        ..Default::default()
    };
    let mut mid = Support::fixed(1);
    mid.ry = true;
    mid.k[4] = Some(500.0);
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(2.0, 0.0, 0.0), n(4.0, 0.0, 0.0)],
        bars: vec![bar(0, 1), bar(1, 2)],
        supports: vec![back, mid],
        segments: 4,
        panels: vec![],
    };
    let case = |p0: f64| LoadCase {
        node_loads: vec![
            NodeLoad {
                node: 2,
                f: [0.0, 0.0, -5.0, 0.0, 0.0, 0.0],
            },
            NodeLoad {
                node: 0,
                f: [0.0, 0.0, -p0, 0.0, 0.0, 0.0],
            },
        ],
        ..Default::default()
    };
    let cs = [case(0.0), case(20.0)];
    let r = solve_unilateral(&m, &cs, &cs, true).unwrap();
    assert_eq!(r[0].lifted, vec![0]);
    assert_eq!(r[0].result.reactions[0].f[2], 0.0);
    assert!(r[0].result.displacements[0][2] > 0.0);
    // tot momentul 5·2 kNm trece în arcul de rotire
    assert!((r[0].result.reactions[1].f[4].abs() - 10.0).abs() < 1e-2);
    assert!(r[1].lifted.is_empty() && r[1].result.reactions[0].f[2] > 10.0);
    // fără `lift`, reazemul ține în ambele sensuri
    let l = solve_unilateral(&m, &cs[..1], &cs[..1], false).unwrap();
    assert!(l[0].lifted.is_empty() && l[0].result.reactions[0].f[2] < -1.0);
}

/// Reazemul elastic și cel care doar apasă în calculul de ordinul 2
#[test]
fn second_order_elastic_and_lifting_supports() {
    use crate::second_order::{Cache, SecondOrder};
    // forțe mici: rezultatele de ordinul 1
    let mut back = Support {
        node: 0,
        uz: true,
        compression_only: true,
        ..Default::default()
    };
    back.k[2] = Some(3.0);
    let mut mid = Support::fixed(1);
    mid.k[4] = Some(500.0);
    mid.k[2] = Some(2.0);
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(2.0, 0.0, 0.0), n(4.0, 0.0, 0.0)],
        bars: vec![bar(0, 1), bar(1, 2)],
        supports: vec![back, mid],
        segments: 4,
        panels: vec![],
    };
    let so = SecondOrder::new(&m, &[]).unwrap();
    for (p0, up) in [(0.0, true), (0.02, false)] {
        let mut c = node_load(2, [0.0, 0.0, -5e-3, 0.0, 0.0, 0.0]);
        c.node_loads.push(NodeLoad {
            node: 0,
            f: [0.0, 0.0, -p0, 0.0, 0.0, 0.0],
        });
        let cs = std::slice::from_ref(&c);
        let a = solve_unilateral(&m, cs, cs, true).unwrap().remove(0);
        let s = so.combination(&c, [0.0, 0.0], &mut Cache::default());
        assert!(s.stable && s.converged);
        assert_eq!(s.lifted, a.lifted);
        assert_eq!(!s.lifted.is_empty(), up);
        for (x, y) in a.result.reactions.iter().zip(&s.result.reactions) {
            for q in 0..6 {
                assert!((x.f[q] - y.f[q]).abs() < 1e-6, "{x:?} {y:?}");
            }
        }
    }
    // stâlp rigid pe un arc de rotire: P_cr = k/L
    let mut foot = Support::fixed(0);
    foot.k[4] = Some(20.0);
    let mut b = bar(0, 1);
    b.e *= 1e4;
    b.g *= 1e4;
    let m = Model {
        nodes: vec![n(0.0, 0.0, 0.0), n(0.0, 0.0, 4.0)],
        bars: vec![b],
        supports: vec![foot],
        segments: 4,
        panels: vec![],
    };
    let so = SecondOrder::new(&m, &[]).unwrap();
    let c = node_load(1, [0.0, 0.0, -1.0, 0.0, 0.0, 0.0]);
    let s = so.combination(&c, [0.005, 0.0], &mut Cache::default());
    let a = so.critical_factor(&s, 100.0).unwrap();
    assert!((a / 5.0 - 1.0).abs() < 2e-3, "{a}");
}

/// Cadru articulat 2,5 × 3 m închis cu o placă: δ = F·h/(b·Gt), reacțiunile ±F·h/b, iar la baza
/// stâlpului ajunge toată forța F·h/b (la vârf zero), deși placa e legată doar în colțuri.
#[test]
fn shear_panel_braces_hinged_frame() {
    let (b, h, f, gt) = (2.5, 3.0, 5.0, 800.0);
    let mut bars = vec![bar(0, 1), bar(2, 3), bar(1, 3)];
    for x in &mut bars {
        x.hinge_i = true;
        x.hinge_j = true;
        x.area *= 1e4;
    }
    let base = |k: usize| {
        let mut s = Support::pinned(k);
        s.rz = true;
        s
    };
    let top = |k: usize| Support {
        node: k,
        uy: true,
        ..Default::default()
    };
    let mut m = Model {
        nodes: vec![
            n(0.0, 0.0, 0.0),
            n(0.0, 0.0, h),
            n(b, 0.0, 0.0),
            n(b, 0.0, h),
        ],
        bars,
        supports: vec![base(0), base(2), top(1), top(3)],
        segments: 4,
        panels: vec![ShearPanel {
            nodes: vec![0, 2, 3, 1],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 0.0, 1.0],
            area: b * h,
            gt,
        }],
    };
    let c = LoadCase {
        node_loads: vec![NodeLoad {
            node: 1,
            f: [f, 0.0, 0.0, 0.0, 0.0, 0.0],
        }],
        ..Default::default()
    };
    let r = solve(&m, std::slice::from_ref(&c)).unwrap().remove(0);
    let want = f * h / (b * gt) * 1000.0;
    assert!((r.displacements[1][0] - want).abs() < 0.01 * want);
    assert!((r.panels[0] - f / b).abs() < 1e-6);
    let up = f * h / b;
    assert!((r.reactions[0].f[2] + up).abs() < 1e-6 && (r.reactions[1].f[2] - up).abs() < 1e-6);
    let sum: f64 = r.reactions.iter().map(|q| q.f[0]).sum();
    assert!((sum + f).abs() < 1e-6);
    let st = &r.bars[0].stations;
    assert!((st[0].n - up).abs() < 1e-6 && st[st.len() - 1].n.abs() < 1e-6);
    let st = &r.bars[1].stations;
    assert!((st[0].n + up).abs() < 1e-6 && st[st.len() - 1].n.abs() < 1e-6);
    // ordinul 2: la forțe mici ca ordinul 1; cu P pe fiecare stâlp, P_cr total = Gt·b
    use crate::second_order::{Cache, SecondOrder};
    let so = SecondOrder::new(&m, &[]).unwrap();
    let mut small = c.clone();
    small.node_loads[0].f[0] = f * 1e-4;
    let s = so.combination(&small, [0.0, 0.0], &mut Cache::default());
    assert!(s.stable && (s.result.panels[0] * 1e4 - f / b).abs() < 1e-3);
    for (x, y) in r.reactions.iter().zip(&s.result.reactions) {
        for q in 0..6 {
            assert!((x.f[q] - y.f[q] * 1e4).abs() < 1e-2, "{x:?} {y:?}");
        }
    }
    // stâlpi rigizi la încovoiere, ca să cedeze placa, nu stâlpul
    let mut stiff = m.clone();
    for x in &mut stiff.bars {
        x.iy *= 100.0;
        x.iz *= 100.0;
    }
    let so = SecondOrder::new(&stiff, &[]).unwrap();
    let mut down = node_load(1, [0.0, 0.0, -20.0, 0.0, 0.0, 0.0]);
    down.node_loads.push(NodeLoad {
        node: 3,
        f: [0.0, 0.0, -20.0, 0.0, 0.0, 0.0],
    });
    let s = so.combination(&down, [0.0, 0.0], &mut Cache::default());
    let a = so.critical_factor(&s, 200.0).unwrap();
    assert!((a / (gt * b / 40.0) - 1.0).abs() < 1e-2, "{a}");
    // fără placă e mecanism
    m.panels.clear();
    assert!(solve(&m, &[c]).is_err());
}
