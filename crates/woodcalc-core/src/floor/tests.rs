use super::*;
use crate::panel::tests::md_sc1 as md;
use wc_actions::Action;
use wc_actions::ActionKind;
use wc_common::units::in_kn;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::MemberDesign;

#[test]
fn roof_posts_on_the_floor() {
    use crate::roof::tests::{geom, input};
    let mut g = geom();
    g.frame_bays = 2;
    let roof = input(g);
    let pl = crate::roof::post_line_loads(&roof, crate::roof::PostLine::Ridge, 1.0).unwrap();
    let q = pl.p[0] / pl.spacing;
    let mut f = floor(FloorKind::Joists, md(50.0, 200.0));
    f.spans = vec![5.0];
    f.vibration = None;
    let base = analyze_floor(&f).unwrap();
    f.posts = Some(FloorPosts {
        roof: Box::new(roof),
        purlin: crate::roof::PostLine::Ridge,
        x: 3.5,
    });
    let r = analyze_floor(&f).unwrap();
    let g0 = |a: &FloorAnalysis| {
        a.reactions
            .iter()
            .find(|x| x.action.name == "G")
            .unwrap()
            .clone()
    };
    // talpa popilor la 3,5 m din 5 m: 70% pe reazemul din dreapta
    assert!((g0(&r).right - g0(&base).right - 0.7 * q).abs() < 1e-6);
    assert!((g0(&r).left - g0(&base).left - 0.3 * q).abs() < 1e-6);
    assert!(r.notes.iter().any(|n| n.contains("popii")));
    // popii în afara deschiderii
    if let Some(p) = &mut f.posts {
        p.x = 6.0;
    }
    assert!(analyze_floor(&f).is_err());
}

fn floor(kind: FloorKind, joist: MemberDesign) -> FloorInput {
    FloorInput {
        name: "PL1".into(),
        kind,
        joist,
        spans: vec![4.0],
        spacing: 0.6,
        loads: vec![
            FloorLoad {
                action: 0,
                value: 1.0,
            },
            FloorLoad {
                action: 1,
                value: 1.5,
            },
        ],
        line_loads: vec![],
        posts: None,
        diaphragm: None,
        sls: DeflectionCategory::FloorTimberFinish,
        vibration: Some(FloorVibration {
            width: 5.0,
            deck_ei: 4300.0,
            a: 1.5,
            damping: 0.01,
        }),
        deck: None,
        walls: vec![],
        actions: vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("Q", ActionKind::ImposedResidential),
        ],
    }
}

#[test]
fn joists_reactions_and_vibration() {
    let r = analyze_floor(&floor(FloorKind::Joists, md(50.0, 250.0))).unwrap();
    assert_eq!(r.groups.len(), 1);
    let q = r.reactions.iter().find(|x| x.action.name == "Q").unwrap();
    assert!((q.left - 1.5 * 4.0 / 2.0).abs() < 1e-6, "{}", q.left);
    let vb = r.vibration.unwrap();
    // f1 = π/(2ℓ²)·√(EI_l/m)
    let ei = 11000e6 * 0.05 * 0.25f64.powi(3) / 12.0 / 0.6;
    let sw = 0.05 * 0.25 * 350.0 * 9.81 / 1000.0 / 0.6;
    let mass = (1.0 + sw) * 1000.0 / 9.81;
    let f1 = std::f64::consts::PI / 32.0 * (ei / mass).sqrt();
    assert!((vb.f1 - f1).abs() / f1 < 0.02, "{} {f1}", vb.f1);
    assert!(vb.checks.len() == 3);
}

#[test]
fn joists_with_osb_deck_work_composite() {
    use wc_connections::fastener::{Fastener, FastenerKind};
    let plain = analyze_floor(&floor(FloorKind::Joists, md(50.0, 200.0))).unwrap();
    let mut inp = floor(FloorKind::Joists, md(50.0, 200.0));
    inp.deck = Some(crate::floor::deck::DeckComposite {
        t: 18.0,
        fastener: Fastener::new(FastenerKind::NailRing, 2.8, 60.0, 600.0),
        spacing: 150.0,
        spacing_max: None,
        rows: 1,
        edge: false,
    });
    let r = analyze_floor(&inp).unwrap();
    let dm = r.deck.as_ref().expect("model compus");
    // b_ef = 50 + min(0,15·4000; 25·18; 600 − 50) = 500 mm
    assert!((dm.b_ef - 500.0).abs() < 1e-9);
    assert!(dm.sls_inst.gamma[0] > 0.05 && dm.sls_inst.gamma[0] < 1.0);
    let ratio = dm.ei_joist / dm.sls_inst.ei_ef;
    assert!(ratio < 0.9, "{ratio}");
    // săgeata instantanee scade exact cu raportul rigidităților
    let w = |a: &FloorAnalysis| {
        a.groups[0].analysis.sls[0].checks[0]
            .values
            .iter()
            .find(|v| v.symbol == "w_inst")
            .unwrap()
            .value
    };
    assert!(
        (w(&r) / w(&plain) - ratio).abs() < 1e-6,
        "{} {}",
        w(&r) / w(&plain),
        ratio
    );
    // SLU: verificările din Anexa B, fără încovoierea dulapului singur
    let rep = &r.groups[0].analysis.combos[r.groups[0].analysis.governing.unwrap()].report;
    assert!(rep.checks.iter().any(|c| c.reference.contains("(B.10)")));
    assert!(!rep
        .checks
        .iter()
        .any(|c| c.reference.starts_with("EC5 6.1.6")));
    assert!(rep.max_utilization.is_finite());
    // vibrații: frecvența crește cu √(EI_ef/EI)
    let f_ratio = r.vibration.as_ref().unwrap().f1 / plain.vibration.as_ref().unwrap().f1;
    assert!((f_ratio - (1.0 / ratio).sqrt()).abs() < 1e-6);

    // pas variabil 50 / 200: γ cu s_ef = 87,5 mm, tija de la reazem cu pasul de 50 mm
    {
        let d = inp.deck.as_mut().unwrap();
        d.spacing = 50.0;
        d.spacing_max = Some(200.0);
    }
    assert!((inp.deck.unwrap().s_ef() - 87.5).abs() < 1e-12);
    let var = analyze_floor(&inp).unwrap();
    {
        let d = inp.deck.as_mut().unwrap();
        d.spacing = 87.5;
        d.spacing_max = None;
    }
    let uni = analyze_floor(&inp).unwrap();
    let ei = |a: &FloorAnalysis| a.deck.as_ref().unwrap().sls_inst.ei_ef;
    assert!((ei(&var) / ei(&uni) - 1.0).abs() < 1e-12);
    let tie = |a: &FloorAnalysis| {
        let ga = &a.groups[0].analysis;
        let dm = a.deck.as_ref().unwrap();
        ga.combos
            .iter()
            .map(|c| {
                let vm = c
                    .diagrams
                    .iter()
                    .flatten()
                    .map(|p| in_kn(p.v).abs())
                    .fold(0.0, f64::max);
                let (_, ch) =
                    dm.check_section(&inp_joist(), 0.0, vm, vm, &c.combination, &ga.actions);
                ch.iter()
                    .find(|x| x.reference.contains("(B.10)"))
                    .unwrap()
                    .utilization
            })
            .fold(0.0, f64::max)
    };
    // la reazem: forța scade în raportul pașilor 50 / 87,5
    assert!((tie(&var) / tie(&uni) - 50.0 / 87.5).abs() < 1e-9);
}

fn inp_joist() -> MemberDesign {
    md(50.0, 200.0)
}

#[test]
fn panel_splits_by_stiffness() {
    let r = analyze_floor(&floor(
        FloorKind::Panel {
            top: md(50.0, 100.0),
            per_face: 2,
            girder: None,
        },
        md(50.0, 200.0),
    ))
    .unwrap();
    assert_eq!(r.groups.len(), 2);
    // EI ∝ h³: 200³ / (200³ + 100³) = 8/9
    assert!((r.groups[0].share - 8.0 / 9.0).abs() < 1e-9);
    let q = r.reactions.iter().find(|x| x.action.name == "Q").unwrap();
    assert!((q.left - 3.0).abs() < 1e-6);
}

#[test]
fn vierendeel_panel_floor() {
    let gd = crate::panel::tests::girder(400.0);
    let mut f = floor(
        FloorKind::Panel {
            top: md(50.0, 100.0),
            per_face: 2,
            girder: Some(Box::new(gd)),
        },
        md(50.0, 200.0),
    );
    let r = analyze_floor(&f).unwrap();
    assert_eq!(r.groups.len(), 1);
    let p = r.groups[0].analysis.panel.as_ref().unwrap();
    assert!(p.model.ei_eff > 0.95 * p.model.ei_separate);
    assert!(p.model.ei_eff < p.model.ei_full);
    // reacțiunea Q nu se schimbă; paiele măresc G
    let q = r.reactions.iter().find(|x| x.action.name == "Q").unwrap();
    assert!((q.left - 3.0).abs() < 1e-6);
    let g0 = r
        .reactions
        .iter()
        .find(|x| x.action.name == "G")
        .unwrap()
        .left;
    if let FloorKind::Panel {
        girder: Some(g), ..
    } = &mut f.kind
    {
        g.straw_density = 110.0;
    }
    let r2 = analyze_floor(&f).unwrap();
    let g1 = r2
        .reactions
        .iter()
        .find(|x| x.action.name == "G")
        .unwrap()
        .left;
    // miez 400 − 100 − 200 = 100 mm → 110·9,81·0,1 = 0,108 kN/m² · 4 m / 2
    assert!((g1 - g0 - 0.10791 * 2.0).abs() < 1e-3, "{g0} {g1}");
}

#[test]
fn b_curve() {
    assert!((b_from_a(1.5) - 100.0).abs() < 1e-9);
    assert!((b_from_a(1.0) - 120.0).abs() < 1e-9);
}

#[test]
fn plate_modes_match_beam_and_n40() {
    // (EI)_b → 0: f₁₁ = formula de grindă (7.5); numărul modurilor ~ (7.7)
    let (l, b, ei, mu) = (4.0, 6.0, 1.2e6, 40.0);
    let p0 = plate_modes(l, b, ei, 1e-9, mu, 40.0);
    let f_beam = std::f64::consts::PI / (2.0 * l * l) * (ei / mu).sqrt();
    assert!((p0.f11 - f_beam).abs() < 1e-9);
    let eib = 2.0e4;
    let p = plate_modes(l, b, ei, eib, mu, 40.0);
    assert!(p.f11 > f_beam);
    // (7.7): n₄₀ = {((40/f₁)² − 1)·(B/ℓ)⁴·(EI)_l/(EI)_b}^0,25, cu modurile m = 1
    let n40 = (((40.0 / f_beam).powi(2) - 1.0) * (b / l).powi(4) * ei / eib).powf(0.25);
    let m1 = (1..500)
        .take_while(|n| {
            std::f64::consts::FRAC_PI_2
                * ((ei / l.powi(4) + eib * (*n as f64 / b).powi(4)) / mu).sqrt()
                < 40.0
        })
        .count() as f64;
    assert!((m1 - n40).abs() <= 1.0, "{m1} vs {n40}");
    assert!(p.n40 as f64 >= m1);
}

#[test]
fn diaphragm_forces_follow_the_simple_beam() {
    use crate::floor::diaphragm::FloorDiaphragm;
    use wc_connections::fastener::{Fastener, FastenerKind};
    use wc_connections::panel::{PanelKind, Sheathing};
    let mut f = floor(FloorKind::Joists, md(50.0, 250.0));
    f.actions.push(Action::new("W", ActionKind::Wind));
    f.diaphragm = Some(FloorDiaphragm {
        length: 8.0,
        width: 4.0,
        loads: vec![FloorLoad {
            action: 2,
            value: 2.0,
        }],
        panel: Sheathing {
            kind: PanelKind::Osb3,
            t: 18.0,
            rho_k: 600.0,
            fastener: Fastener::new(FastenerKind::NailRing, 2.8, 60.0, 600.0),
        },
        spacing: 100.0,
        staggered: true,
        chord: None,
    });
    let r = analyze_floor(&f).unwrap();
    let d = r.diaphragm.unwrap();
    // q_d = 1,5·2 = 3 kN/m; v = q·ℓ/(2b) = 3 kN/m; N = q·ℓ²/(8b) = 6 kN; reacțiunea 12 kN
    assert!((d.q_ed - 3.0).abs() < 1e-9, "{}", d.q_ed);
    assert!((d.v_ed - 3.0).abs() < 1e-9);
    assert!((d.chord_n - 6.0).abs() < 1e-9);
    assert!((d.reaction - 12.0).abs() < 1e-9);
    // tijele: 1,2·Ff,Rd/s
    let tije = d
        .checks
        .iter()
        .find(|c| c.title.starts_with("Tijele"))
        .unwrap();
    assert!((tije.utilization - d.v_ed / d.v_rd).abs() < 1e-9);
    assert!(d.v_rd > 3.0 && d.v_rd < 12.0, "{}", d.v_rd);
    // centura întinsă: σ = 6000 / (50·250) = 0,48 N/mm²
    let chord = d
        .checks
        .iter()
        .find(|c| c.title.ends_with("întindere"))
        .unwrap();
    assert!(
        chord.utilization > 0.02 && chord.utilization < 0.08,
        "{}",
        chord.utilization
    );
    // foile decalate: pasul interior 1,5·s
    assert_eq!(d.spacing_inner, Some(150.0));
    // de două ori mai lungă: forfecarea se dublează, centura de patru ori; peste 6·b nu se mai admite
    f.diaphragm.as_mut().unwrap().length = 16.0;
    let d2 = analyze_floor(&f).unwrap().diaphragm.unwrap();
    assert!((d2.v_ed - 6.0).abs() < 1e-9 && (d2.chord_n - 24.0).abs() < 1e-9);
    f.diaphragm.as_mut().unwrap().length = 30.0;
    let d3 = analyze_floor(&f).unwrap().diaphragm.unwrap();
    assert!(d3.checks[0].utilization > 1.0);
}
