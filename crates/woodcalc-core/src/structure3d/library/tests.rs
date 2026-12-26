use super::*;
use crate::structure3d::{analyze_structure3d, Structure3dAnalysis, Structure3dInput};
use wc_actions::{Action, ActionKind};

fn actions() -> TemplateActions {
    TemplateActions {
        dead: Some(0),
        snow: Some(1),
        imposed: Some(4),
        wind: vec![(2, 0.7), (3, -0.7)],
    }
}

fn analyze(t: TemplateModel) -> Structure3dAnalysis {
    let actions = vec![
        Action::new("G", ActionKind::Permanent),
        Action::new("S", ActionKind::Snow),
        Action::new("W+", ActionKind::Wind).in_group("vânt"),
        Action::new("W−", ActionKind::Wind).in_group("vânt"),
        Action::new("Q", ActionKind::ImposedResidential),
    ];
    let input: Structure3dInput = serde_json::from_value(serde_json::json!({
        "name": "test",
        "nodes": t.nodes, "bars": t.bars, "sections": t.sections,
        "supports": t.supports, "surfaces": t.surfaces,
        "bar_loads": [], "point_loads": [], "node_loads": [],
        "self_weight": true,
        "actions": actions,
        "snow": { "s_k": 2.0, "importance": "III", "exposure": "normal", "c_t": 1.0, "snow_guards": false },
        "wind": { "q_b": 0.5, "terrain": "III", "z_e": 4.0, "importance": "III", "internal_pressure": false },
        "segments": null
    }))
    .expect("datele structurii");
    analyze_structure3d(&input).expect("structura se calculează")
}

/// Suma reacțiunilor verticale dintr-o acțiune [kN].
fn vertical(r: &Structure3dAnalysis, action: usize) -> f64 {
    r.reactions.iter().map(|x| x.per_action[action][2]).sum()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-3 * b.abs().max(1.0), "{a} ≠ {b}");
}

/// Nicio deplasare absurdă: structura e ținută pe toate direcțiile.
fn stiff(r: &Structure3dAnalysis) {
    for (k, b) in r.bars.iter().enumerate() {
        assert!(
            b.max_utilization.is_finite() && b.max_utilization < 3.0,
            "bara {} are utilizarea {}",
            k + 1,
            b.max_utilization
        );
    }
}

fn terrace_params() -> TerraceParams {
    TerraceParams {
        length: 6.0,
        width: 4.0,
        height: 1.0,
        post_spacing: 2.0,
        beam_spacing: 2.5,
        joist_spacing: 0.5,
        brace: 0.4,
        dead: 0.4,
        live: 3.0,
        on_wall: false,
        actions: actions(),
    }
}

#[test]
fn terrace_carries_live_load() {
    for on_wall in [false, true] {
        let r = analyze(
            terrace(&TerraceParams {
                on_wall,
                ..terrace_params()
            })
            .unwrap(),
        );
        close(vertical(&r, 4), 3.0 * 24.0);
        // zăpada pe suprafață orizontală: μ1 = 0,8
        close(vertical(&r, 1), 0.8 * 2.0 * 24.0);
        stiff(&r);
    }
    // latura de la casă nu are stâlpi
    let posts = |on_wall| {
        let t = terrace(&TerraceParams {
            on_wall,
            ..terrace_params()
        })
        .unwrap();
        t.nodes.iter().filter(|n| n.z == 0.0).count()
    };
    assert_eq!(posts(false), 12);
    assert_eq!(posts(true), 8);
    // fără contrafișe ar fi un mecanism
    assert!(terrace(&TerraceParams {
        brace: 0.0,
        ..terrace_params()
    })
    .is_err());
}

#[test]
fn carport_with_overhangs_and_on_wall() {
    let p = CarportParams {
        length: 5.5,
        width: 3.0,
        height: 2.2,
        slope_deg: 8.0,
        overhang_low: 0.5,
        overhang_high: 0.7,
        post_spacing: 2.75,
        rafter_spacing: 0.7,
        brace: 0.6,
        roof_dead: 0.2,
        on_wall: false,
        actions: actions(),
    };
    let r = analyze(carport(&p).unwrap());
    close(vertical(&r, 1), 0.8 * 2.0 * 5.5 * 4.2);
    stiff(&r);
    let r = analyze(carport(&CarportParams { on_wall: true, ..p }).unwrap());
    close(vertical(&r, 1), 0.8 * 2.0 * 5.5 * 3.5);
    stiff(&r);
}

#[test]
fn mansard_geometry_and_loads() {
    let p = MansardParams {
        length: 8.0,
        span: 8.0,
        break_height: 2.6,
        lower_slope_deg: 70.0,
        upper_slope_deg: 30.0,
        rafter_spacing: 0.8,
        frame_spacing: 4.0,
        brace: 0.7,
        roof_dead: 0.6,
        ceiling_dead: 0.3,
        actions: actions(),
    };
    let t = mansard(&p).unwrap();
    let yb = 2.6 / 70f64.to_radians().tan();
    let top = t.nodes.iter().map(|n| n.z).fold(0.0, f64::max);
    close(top, 2.6 + (4.0 - yb) * 30f64.to_radians().tan());
    let r = analyze(t);
    // zăpada doar pe apele de sus (μ1 = 0 peste 60°)
    close(vertical(&r, 1), 0.8 * 2.0 * 8.0 * (8.0 - 2.0 * yb));
    stiff(&r);
    // frângerea nu poate trece de coamă
    assert!(mansard(&MansardParams {
        lower_slope_deg: 35.0,
        ..p
    })
    .is_err());
}
