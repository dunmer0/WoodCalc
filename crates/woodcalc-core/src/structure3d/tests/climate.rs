//! Vântul pe zone, zăpada aglomerată, seismul și ordinul 2 în structura 3D.
use super::*;
use crate::structure3d::climate::*;
use wc_loads::canopy::{canopy_cp, CanopyRoof, CanopyZone};
use wc_loads::seismic::{DuctilityClass, SeismicSite};
use wc_loads::snow::{mu2, SnowObstacle};
use wc_loads::wall_wind::{wall_cpe, WallZone};
use wc_loads::wind::{table_cpe, CpeTable, RoofZone, TableZone};

/// Fețe date prin contur, cu 5 căpriori paraleli pe fiecare (de la prima la a doua muchie opusă)
fn roof(faces: &[[[f64; 3]; 4]]) -> Structure3dInput {
    let mut nodes: Vec<[f64; 3]> = Vec::new();
    let mut bars = Vec::new();
    let mut outlines = Vec::new();
    for f in faces {
        let n0 = nodes.len();
        nodes.extend(f);
        outlines.push((n0..n0 + 4).collect::<Vec<_>>());
        // căprior de pe muchia 0-1 pe muchia 3-2
        for k in 0..=4 {
            let t = k as f64 / 4.0;
            let on = |a: [f64; 3], b: [f64; 3]| std::array::from_fn(|q| a[q] + (b[q] - a[q]) * t);
            nodes.push(on(f[0], f[1]));
            nodes.push(on(f[3], f[2]));
            bars.push((nodes.len() - 2, nodes.len() - 1));
        }
    }
    let ends: Vec<usize> = bars.iter().flat_map(|&(a, b)| [a, b]).collect();
    let mut inp = plain(80.0, 200.0, nodes, &bars);
    inp.supports = ends.into_iter().map(Support::fixed).collect();
    inp.surfaces = outlines
        .into_iter()
        .enumerate()
        .map(|(k, nodes)| Surface {
            name: format!("F{k}"),
            nodes,
            carriers: Some((5 * k..5 * k + 5).collect()),
            openings: vec![],
            bracing: None,
            loads: [
                SurfaceLoad::Snow {
                    action: 1,
                    factor: 1.0,
                },
                SurfaceLoad::Wind { action: 2, cp: 0.3 },
                SurfaceLoad::Wind {
                    action: 3,
                    cp: -0.6,
                },
            ]
            .map(ZonedLoad::from)
            .to_vec(),
        })
        .collect();
    inp
}

/// Rezultanta unui caz desenat [kN]
fn total(r: &Structure3dAnalysis, name: &str) -> [f64; 3] {
    let k = r
        .actions
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| {
            panic!(
                "{name}: {:?}",
                r.actions.iter().map(|a| &a.name).collect::<Vec<_>>()
            )
        });
    let f = r.loads[k].iter().fold([0.0; 3], |a, l| {
        std::array::from_fn(|q| a[q] + l.q[q] * (l.b - l.a))
    });
    // reacțiunile echilibrează încărcarea
    for (q, f) in f.iter().enumerate() {
        let s: f64 = r.cases[k].reactions.iter().map(|x| x.f[q]).sum();
        assert!((s + f).abs() < 2e-3 * (1.0 + f.abs()), "{name} {q}");
    }
    f
}

/// Două ape, 10 m pe direcția pantei × 12 m în lungul coamei
fn duo(alpha: f64) -> Structure3dInput {
    let h = 5.0 * f64::to_radians(alpha).tan();
    roof(&[
        [
            [-5.0, 0.0, 4.0],
            [-5.0, 12.0, 4.0],
            [0.0, 12.0, 4.0 + h],
            [0.0, 0.0, 4.0 + h],
        ],
        [
            [5.0, 0.0, 4.0],
            [5.0, 12.0, 4.0],
            [0.0, 12.0, 4.0 + h],
            [0.0, 0.0, 4.0 + h],
        ],
    ])
}

fn zones(kind: WindKind) -> Option<WindZones> {
    Some(WindZones {
        kind,
        z_e: Some(4.0),
        area: Some(10.0),
        overhang: Default::default(),
    })
}

fn qp(inp: &Structure3dInput) -> f64 {
    let mut w = inp.wind.unwrap();
    w.z_e = 4.0;
    w.importance.gamma_iw() * w.profile().qp
}

#[test]
fn wind_on_duopitch_by_zones() {
    let mut inp = duo(30.0);
    inp.wind_zones = zones(WindKind::Enclosed { dominant: None });
    let r = analyze_structure3d(&inp).unwrap();
    let q = qp(&inp);
    let c = |t, z| table_cpe(t, TableZone::of(z), 30.0, 10.0);
    // vânt pe +X (θ = 0): e = min(12; 8) = 8 m; arii în plan
    let (f, g, j) = (2.0 * 2.0 * 0.8, (12.0 - 4.0) * 0.8, 12.0 * 0.8);
    let (h, i) = (60.0 - f - g, 60.0 - j);
    let t = CpeTable::Duo0;
    let front = f * c(t, RoofZone::F).cpe_neg
        + g * c(t, RoofZone::G).cpe_neg
        + h * c(t, RoofZone::H).cpe_neg;
    let front_p = f * c(t, RoofZone::F).cpe_pos
        + g * c(t, RoofZone::G).cpe_pos
        + h * c(t, RoofZone::H).cpe_pos;
    let rear = j * c(t, RoofZone::J).cpe_neg + i * c(t, RoofZone::I).cpe_neg;
    let tan = f64::to_radians(30.0).tan();
    for (name, sx) in [("W+X", 1.0), ("W−X", -1.0)] {
        for (s, a) in [("(−/−)", front), ("(+/−)", front_p)] {
            let v = total(&r, &format!("{name} {s}"));
            assert!((v[2] + q * (a + rear)).abs() < 0.02 * q * 60.0, "{v:?}");
            assert!((v[0] - sx * q * (a - rear) * tan).abs() < 0.02 * q * 60.0);
        }
    }
    // vânt pe +Y (θ = 90): F, G pe e/10, H până la e/2, I
    let t = CpeTable::Duo90;
    let s = 4.0 * 0.8 * c(t, RoofZone::F).cpe_neg
        + 6.0 * 0.8 * c(t, RoofZone::G).cpe_neg
        + 10.0 * 3.2 * c(t, RoofZone::H).cpe_neg
        + 10.0 * 8.0 * c(t, RoofZone::I).cpe_neg;
    for name in ["W+Y", "W−Y"] {
        let v = total(&r, name);
        assert!((v[2] + q * s).abs() < 0.02 * q * 60.0, "{v:?} {}", -q * s);
        assert!(v[0].abs() < 1e-3);
    }
    // acțiunile de vânt ale proiectului nu mai au caz propriu
    assert!(r.loads[2].is_empty() && r.loads[3].is_empty());
    // o singură direcție de vânt în fiecare combinație
    for c in &r.combos {
        let w = (0..r.actions.len())
            .filter(|&k| r.actions[k].kind == ActionKind::Wind && c.factors[k] > 0.0)
            .count();
        assert!(w <= 1, "{}", c.name);
    }
}

#[test]
fn internal_pressure_and_open_side() {
    let mut inp = duo(30.0);
    inp.wind.as_mut().unwrap().internal_pressure = true;
    inp.wind_zones = zones(WindKind::Enclosed { dominant: None });
    let r = analyze_structure3d(&inp).unwrap();
    let q = qp(&inp);
    let (a, b) = (total(&r, "W+Y cpi +0,2"), total(&r, "W+Y cpi −0,3"));
    assert!((a[2] - b[2] - q * 0.5 * 120.0).abs() < 1e-6);
    // latura din vânt deschisă: presiune interioară pozitivă, ridică acoperișul
    inp.wind_zones = zones(WindKind::Enclosed {
        dominant: Some(Side::YMin),
    });
    let r = analyze_structure3d(&inp).unwrap();
    let k = r
        .actions
        .iter()
        .position(|a| a.name.starts_with("W+Y cpi +0,6"))
        .expect("cpi = 0,9·0,7…0,8");
    let up: f64 = r.cases[k].reactions.iter().map(|x| -x.f[2]).sum();
    assert!(up > a[2]);
}

#[test]
fn canopy_zones_and_one_sided_load() {
    let mut inp = duo(15.0);
    inp.wind_zones = zones(WindKind::Canopy {
        obstruction: Some(0.0),
    });
    let r = analyze_structure3d(&inp).unwrap();
    let q = qp(&inp);
    let c = |z| canopy_cp(CanopyRoof::Duopitch, z, 15.0, Some(0.0)).max;
    let (a, b, cc, d) = (
        c(CanopyZone::A),
        c(CanopyZone::B),
        c(CanopyZone::C),
        c(CanopyZone::D),
    );
    // d = 10, b = 12: C pe 1 m la streașini, D pe 1 m de fiecare parte a coamei, B pe 1,2 m la capete
    let (inner, ends) = (12.0 - 2.4, 2.4);
    let half = inner * (cc.max(0.0) + d + 3.0 * a) + ends * (b.max(cc) + b.max(d) + 3.0 * b);
    let v = total(&r, "W+X apăsare");
    assert!(
        (v[2] + 2.0 * q * half).abs() < 0.02 * q * 120.0,
        "{v:?} {}",
        2.0 * q * half
    );
    // frecarea, 0,04 pe ambele fețe, în direcția vântului
    let area = 120.0 / f64::to_radians(15.0).cos();
    assert!((v[0] - 2.0 * 0.04 * q * area).abs() < 1e-3, "{v:?}");
    let one = total(&r, "W+X apăsare, o parte");
    assert!((one[2] - 0.5 * v[2]).abs() < 1e-3);
    assert!(total(&r, "W+X ridicare")[2] > 0.0);
}

#[test]
fn hipped_roof_gets_hip_zones() {
    // piramidă 8 × 8 cu 4 fețe triunghiulare aproximate prin trapeze cu vârful îngust
    let (a, b, z0, z1) = (4.0, 0.2, 3.0, 5.5);
    let c = |r: f64, z: f64| [[-r, -r, z], [r, -r, z], [r, r, z], [-r, r, z]];
    let (lo, hi) = (c(a, z0), c(b, z1));
    let faces: Vec<_> = (0..4)
        .map(|k| [lo[k], lo[(k + 1) % 4], hi[(k + 1) % 4], hi[k]])
        .collect();
    let mut inp = roof(&faces);
    inp.wind_zones = zones(WindKind::Enclosed { dominant: None });
    inp.snow_drift = Some(SnowDrifts::default());
    let r = analyze_structure3d(&inp).unwrap();
    // simetrie: vântul pe +X și pe +Y dau aceleași rezultante, rotite
    let x = total(&r, "W+X (−/−)");
    let y = total(&r, "W+Y (−/−)");
    assert!((x[2] - y[2]).abs() < 0.03 * x[2].abs(), "{x:?} {y:?}");
    assert!((x[0] - y[1]).abs() < 0.03 * x[2].abs(), "{x:?} {y:?}");
    assert!(x[1].abs() < 0.02 * x[2].abs());
    // zăpada: jumătate pe fiecare din cele patru ape, fără dolii
    let n = r
        .actions
        .iter()
        .filter(|a| a.name.starts_with("S ½"))
        .count();
    assert_eq!(n, 4);
    assert!(!r.actions.iter().any(|a| a.name == "S în dolii"));
}

#[test]
fn snow_half_on_one_slope_and_drift_at_wall() {
    let mut inp = duo(20.0);
    inp.wind = None;
    for s in inp.surfaces.iter_mut() {
        s.loads.truncate(1);
    }
    inp.snow_drift = Some(SnowDrifts {
        obstacles: vec![SideObstacle {
            side: Side::XMax,
            h: 3.0,
            obstacle: SnowObstacle::Building {
                b1: 8.0,
                slope_deg: 0.0,
            },
        }],
    });
    let r = analyze_structure3d(&inp).unwrap();
    let full = total(&r, "S")[2];
    let s = 0.8 * 2.0;
    assert!((full + s * 120.0).abs() < 1e-3, "{full}");
    assert!((total(&r, "S ½ pe apa +X")[2] - 0.75 * full).abs() < 1e-3);
    // μw = (8 + 10)/(2·3) = 3 (sub γ·h/sk = 3), ls = 6 m: în plus (3 − 0,8)·6/2 pe 12 m
    let d = r.snow_drifts[0];
    assert!((d.mu_w - 3.0).abs() < 1e-9 && (d.l_s - 6.0).abs() < 1e-9);
    let v = total(&r, "S lângă clădirea înaltă")[2];
    let hand = full - 2.0 * (3.0 - 0.8) * 3.0 * 12.0;
    assert!((v - hand).abs() < 0.01 * hand.abs(), "{v} {hand}");
    // nicio combinație cu două cazuri de zăpadă
    assert!(r.combos.iter().all(|c| (0..r.actions.len())
        .filter(|&k| r.actions[k].kind == ActionKind::Snow && c.factors[k] > 0.0)
        .count()
        <= 1));
}

#[test]
fn snow_in_valley() {
    let mut inp = duo(-30.0); // dolie la mijloc
    inp.snow_drift = Some(SnowDrifts::default());
    let r = analyze_structure3d(&inp).unwrap();
    // μ1 = 0,8 la margini, μ2(30°) = 1,6 în dolie, liniar
    let v = total(&r, "S în dolii")[2];
    let hand = -2.0 * 0.5 * (0.8 + mu2(30.0)) * 120.0;
    assert!((v - hand).abs() < 0.01 * hand.abs(), "{v} {hand}");
}

pub(super) fn seismic() -> SeismicSite {
    serde_json::from_value(serde_json::json!({
        "a_g": 0.2, "q": 1.5, "ductility": DuctilityClass::Dcl, "importance": "III",
    }))
    .unwrap()
}

#[test]
fn seismic_from_model_weight() {
    let mut inp = duo(30.0);
    inp.seismic = Some(seismic());
    let r = analyze_structure3d(&inp).unwrap();
    let s = r.seismic.unwrap();
    // W = G + 0,4·S
    let g = -total(&r, "G")[2];
    let z = -total(&r, "S")[2];
    assert!((s.weight - (g + 0.4 * z)).abs() < 1e-3 * s.weight);
    assert!((s.base_shear - s.coefficient * s.weight).abs() < 1e-9);
    let v = total(&r, "E+X+0,3Y");
    assert!((v[0] - s.base_shear).abs() < 1e-3 * s.base_shear, "{v:?}");
    assert!((v[1] - 0.3 * s.base_shear).abs() < 1e-3 * s.base_shear);
    // câte o combinație seismică pentru fiecare sens
    let n = r
        .combos
        .iter()
        .filter(|c| c.kind == wc_actions::CombinationKind::UlsSeismic)
        .count();
    assert!(n >= 8, "{n}");
    // seismul nu apare la SLS
    assert!(r
        .bars
        .iter()
        .flat_map(|b| &b.sls)
        .all(|c| !c.title.contains("E+")));
}

/// Stâlp încastrat jos și liber sus: momentul de ordinul 2 = P·φ·tan(kL)/k, α_cr = Ncr/P
#[test]
fn second_order_in_checks() {
    let mut inp = plain(
        100.0,
        100.0,
        vec![[0.0, 0.0, 0.0], [0.0, 0.0, 3.0]],
        &[(0, 1)],
    );
    inp.self_weight = false;
    inp.supports = vec![Support::fixed(0)];
    inp.node_loads = vec![StructNodeLoad {
        action: 0,
        node: 1,
        f: [0.0, 0.0, -2.0, 0.0, 0.0, 0.0],
    }];
    let first = analyze_structure3d(&inp).unwrap();
    inp.second_order = true;
    let r = analyze_structure3d(&inp).unwrap();
    let b = &r.bars[0];
    let p = 1.35 * 2.0;
    // rigiditatea de calcul, E_mean / γM (EC5 2.2.2(3))
    let e = uls_model(&frame_model(&inp).unwrap(), &[]).bars[0].e / 1.3;
    let ei = e * 1e8 / 12.0 * 1e-9;
    let k = (p / ei).sqrt();
    let hand = p * 0.005 * (k * 3.0).tan() / k;
    let m = |b: &BarCheck| {
        wc_common::units::in_knm(b.forces.m_y).hypot(wc_common::units::in_knm(b.forces.m_z))
    };
    assert!((m(b) / hand - 1.0).abs() < 5e-3, "{} {hand}", m(b));
    assert!(m(&first.bars[0]) < 1e-9 && b.max_utilization > first.bars[0].max_utilization);
    let ncr = std::f64::consts::PI.powi(2) * ei / 36.0;
    let st = r.stability.unwrap();
    assert!((st.alpha_cr.unwrap() / (ncr / p) - 1.0).abs() < 1e-2);
    assert!(st.unstable.is_empty() && b.sway.is_some());
    // de trei ori peste sarcina critică
    inp.node_loads[0].f[2] = -3.0 * ncr;
    let r = analyze_structure3d(&inp).unwrap();
    assert!(!r.stability.unwrap().unstable.is_empty());
    assert!(r.max_utilization > 1.0);
}

/// Garajul din șablon, cu tot ce se poate activa
#[test]
fn garage_with_everything() {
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
    inp.wind_zones = Some(WindZones {
        kind: WindKind::Canopy { obstruction: None },
        z_e: None,
        area: None,
        overhang: Default::default(),
    });
    inp.snow_drift = Some(SnowDrifts::default());
    inp.seismic = Some(seismic());
    inp.second_order = true;
    let r = analyze_structure3d(&inp).unwrap();
    let st = r.stability.unwrap();
    assert!(st.unstable.is_empty() && st.alpha_cr.unwrap() > 1.0);
    assert!(r.bars.iter().all(|b| b.max_utilization.is_finite()));
}

/// Golul fără fereastră nu ia vânt pe zone, cel cu fereastră da
#[test]
fn wind_zones_skip_openings() {
    let run = |glazed: Option<bool>| {
        let mut inp = duo(30.0);
        inp.wind_zones = zones(WindKind::Enclosed { dominant: None });
        if let Some(glazed) = glazed {
            // în zona H a primei ape
            inp.surfaces[0].openings = vec![Opening {
                name: String::new(),
                rect: Rect {
                    x: 5.0,
                    y: 2.0,
                    w: 2.0,
                    h: 2.0,
                },
                glazed,
            }];
        }
        let r = analyze_structure3d(&inp).unwrap();
        r.actions
            .iter()
            .enumerate()
            .filter(|(k, _)| *k > 3)
            .map(|(_, a)| total(&r, &a.name))
            .collect::<Vec<_>>()
    };
    let (full, glass, hole) = (run(None), run(Some(true)), run(Some(false)));
    assert_eq!(full, glass);
    assert!(!full.is_empty());
    let moved = |a: &[f64; 3], b: &[f64; 3]| (0..3).any(|q| (a[q] - b[q]).abs() > 0.1);
    assert!(full.iter().zip(&hole).any(|(a, b)| moved(a, b)));
}

/// Vântul pe fața de jos a streșinilor: presiunea zonei de perete de lângă ele (4.2.1(4))
#[test]
fn wall_pressure_under_overhangs() {
    use crate::structure3d::overhang::Overhang;
    let mut inp = duo(30.0);
    inp.wind_zones = zones(WindKind::Enclosed { dominant: None });
    let run = |inp: &mut Structure3dInput, o: Overhang| {
        inp.wind_zones.as_mut().unwrap().overhang = o;
        analyze_structure3d(inp).unwrap()
    };
    let off = run(&mut inp, Overhang::Off);
    let on = run(
        &mut inp,
        Overhang::Given {
            eave: 0.5,
            gable: 0.3,
        },
    );
    assert!(off.overhangs.is_empty());
    assert_eq!(on.overhangs.len(), 4, "{:?}", on.overhangs);
    let q = qp(&inp);
    // vânt pe +X: b = 12, d = 10, h = 4, e = 8; proiecțiile în plan
    let w = |z, d: f64| wall_cpe(z, 4.0 / d, 10.0);
    let (a, b, c) = (
        w(WallZone::A, 10.0),
        w(WallZone::B, 10.0),
        w(WallZone::C, 10.0),
    );
    let up = 0.5 * 12.0 * (w(WallZone::D, 10.0) + w(WallZone::E, 10.0))
        + 2.0 * 0.3 * (1.1 * a + 6.4 * b + 1.5 * c);
    // la apăsare, cu sucțiunea de sub streașini; la ridicare, doar presiunea de la D
    let diff = total(&on, "W+X (+/−)")[2] - total(&off, "W+X (+/−)")[2];
    assert!((diff - q * up).abs() < 0.02 * q * 12.0, "{diff} {}", q * up);
    let up = 0.5 * 12.0 * w(WallZone::D, 10.0);
    let diff = total(&on, "W+X (−/−)")[2] - total(&off, "W+X (−/−)")[2];
    assert!((diff - q * up).abs() < 0.02 * q * 12.0, "{diff} {}", q * up);
    // vânt pe +Y: b = 10, d = 12, e = 8; D și E sub frontoane, A, B, C sub streșini
    let w = |z| w(z, 12.0);
    let up = 0.3 * 10.0 * w(WallZone::D);
    let suction = 0.3 * 10.0 * w(WallZone::E)
        + 2.0 * 0.5 * (1.3 * w(WallZone::A) + 6.4 * w(WallZone::B) + (4.0 - 0.3) * w(WallZone::C));
    let diff = total(&on, "W+Y")[2] - total(&off, "W+Y")[2];
    assert!((diff - q * up).abs() < 0.02 * q * 12.0, "{diff} {}", q * up);

    // presiunea interioară nu ajunge pe streșini
    inp.wind.as_mut().unwrap().internal_pressure = true;
    let r = run(
        &mut inp,
        Overhang::Given {
            eave: 0.5,
            gable: 0.3,
        },
    );
    let (x, y) = (total(&r, "W+Y cpi +0,2"), total(&r, "W+Y cpi −0,3"));
    let inner = (10.0 - 1.0) * (12.0 - 0.6);
    // (cu cpi = −0,3 rămâne și sucțiunea de sub streașini, în jos)
    let hand = q * (0.5 * inner - suction);
    assert!((x[2] - y[2] - hand).abs() < 0.02 * q * 12.0);

    // reazeme chiar pe margine: automat nu e streașină
    assert!(run(&mut inp, Overhang::Auto).overhangs.is_empty());
    // copertina are deja ambele fețe în cp,net
    inp.wind_zones.as_mut().unwrap().kind = WindKind::Canopy { obstruction: None };
    let r = run(
        &mut inp,
        Overhang::Given {
            eave: 0.5,
            gable: 0.3,
        },
    );
    assert!(r.overhangs.is_empty());
}

/// Un perete desenat lasă streașina până la fața lui; un perete interior sau un stâlp nu o schimbă
#[test]
fn overhang_reaches_the_nearest_wall() {
    let c = |x: f64, y: f64, z: f64| [x, y, z];
    // o pantă, 6 m lățime, stâlpi la 0,8 m de marginea de jos și 0,4 m de cea de sus
    let z = |x: f64| 3.0 + 0.2 * x;
    let mut nodes = Vec::new();
    let mut bars = Vec::new();
    for y in [0.0, 2.0, 4.0] {
        let n = nodes.len();
        for x in [0.0, 0.8, 5.6, 6.0] {
            nodes.push(c(x, y, z(x)));
        }
        nodes.push(c(0.8, y, 0.0));
        nodes.push(c(5.6, y, 0.0));
        bars.extend([(n, n + 1), (n + 1, n + 2), (n + 2, n + 3)]);
        bars.extend([(n + 4, n + 1), (n + 5, n + 2)]);
    }
    let mut inp = plain(100.0, 160.0, nodes, &bars);
    inp.supports = [4, 5, 10, 11, 16, 17].map(Support::fixed).to_vec();
    inp.surfaces = vec![Surface {
        name: "Apa".into(),
        nodes: vec![0, 12, 15, 3],
        carriers: Some(vec![0, 1, 2, 5, 6, 7, 10, 11, 12]),
        openings: vec![],
        bracing: None,
        loads: vec![SurfaceLoad::Wind { action: 2, cp: 0.3 }.into()],
    }];
    inp.wind_zones = zones(WindKind::Enclosed { dominant: None });
    let max = |inp: &Structure3dInput| {
        let o = analyze_structure3d(inp).unwrap().overhangs;
        assert!(o.iter().all(|x| !x.gable), "{o:?}");
        o.first().map_or(0.0, |x| x.width)
    };
    assert!((max(&inp) - 0.8).abs() < 1e-6);
    // pereți de 0,2 m grosime, mai înăuntru decât stâlpii: streașina e până la ei
    let wall = |x: f64| crate::structure3d::walls::StructWall {
        name: String::new(),
        a: [x, 0.0],
        b: [x, 4.0],
        z: 0.0,
        height: 2.5,
        thickness: 0.2,
        racking: false,
        hold_out: true,
        k_plane: None,
    };
    inp.walls = vec![wall(1.5), wall(3.0), wall(5.0)];
    assert!((max(&inp) - 1.4).abs() < 1e-6);
    // primul perete la 3 m de margine: nu se deduce, se avertizează
    inp.walls = vec![wall(3.3)];
    let r = analyze_structure3d(&inp).unwrap();
    assert!(r.overhangs.is_empty());
    assert!(r.warnings.iter().any(|w| w.contains("streașină")));
}
