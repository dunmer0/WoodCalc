use super::*;

fn count(t: &TrussLayout, r: Role) -> usize {
    t.bars.iter().filter(|b| b.role == r).count()
}

/// Ferma static determinată: b + r = 2n (cu noduri articulate, r = 3).
fn determinate(t: &TrussLayout) -> bool {
    t.bars.len() + 3 == 2 * t.nodes.len()
}

#[test]
fn roof_trusses_are_determinate() {
    for web in [
        RoofWeb::KingPost,
        RoofWeb::Fink,
        RoofWeb::Howe,
        RoofWeb::Pratt,
    ] {
        for panels in [4, 6, 8] {
            let t = layout(&TrussType::Roof {
                web,
                span: 10.0,
                slope_deg: 30.0,
                overhang: 0.0,
                panels,
                room_width: None,
                room_height: None,
                bottom_slope_deg: None,
            })
            .unwrap();
            assert!(determinate(&t), "{web:?} {panels}");
            assert_eq!(t.top_left.len(), t.top_right.len());
            let h = t.nodes.iter().map(|n| n[1]).fold(0.0, f64::max);
            assert!((h - 5.0 * 30f64.to_radians().tan()).abs() < 1e-9);
        }
    }
}

#[test]
fn fink_has_w_web() {
    let t = layout(&TrussType::Roof {
        web: RoofWeb::Fink,
        span: 9.0,
        slope_deg: 25.0,
        overhang: 0.5,
        panels: 4,
        room_width: None,
        room_height: None,
        bottom_slope_deg: None,
    })
    .unwrap();
    assert_eq!(count(&t, Role::Diagonal), 4);
    assert_eq!(count(&t, Role::BottomChord), 3);
    // 2 panouri pe fiecare apă + streașina
    assert_eq!(t.top_left.len(), 3);
    assert_eq!(t.bars[t.top_left[0]].name, "TS1");
    // streașina e orientată spre coamă, ca restul tălpii
    let ov = &t.bars[t.top_right[0]];
    assert!(t.nodes[ov.i][0] > t.nodes[ov.j][0]);
}

#[test]
fn parallel_trusses_are_determinate() {
    for web in [
        ParallelWeb::Pratt,
        ParallelWeb::Howe,
        ParallelWeb::Warren,
        ParallelWeb::WarrenVerticals,
    ] {
        let t = layout(&TrussType::Parallel {
            web,
            span: 12.0,
            height: 1.2,
            panels: 6,
        })
        .unwrap();
        assert!(determinate(&t), "{web:?}");
        assert_eq!(t.bars[t.bottom[0]].i, t.supports[0].node);
    }
}

#[test]
fn custom_from_template_keeps_geometry() {
    let t = layout(&TrussType::Roof {
        web: RoofWeb::Fink,
        span: 9.0,
        slope_deg: 25.0,
        overhang: 0.5,
        panels: 4,
        room_width: None,
        room_height: None,
        bottom_slope_deg: None,
    })
    .unwrap();
    let c = layout(&TrussType::Custom(t.to_custom())).unwrap();
    assert_eq!(c.bars, t.bars);
    assert_eq!(c.top_left.len() + c.top_right.len(), 6);
    assert!(c.is_roof());
    assert!((c.span - 9.0).abs() < 1e-9);
    let mut bad = t.to_custom();
    bad.bars.push(bad.bars[0]);
    assert!(layout(&TrussType::Custom(bad)).is_err());
    // trei reazeme, date în orice ordine: se sortează de la stânga la dreapta
    let mut three = t.to_custom();
    let mid = (0..three.nodes.len())
        .find(|&n| three.nodes[n] == [3.0, 0.0])
        .unwrap();
    three.supports.insert(0, TrussSupport::roller(mid));
    let l3 = layout(&TrussType::Custom(three.clone())).unwrap();
    assert_eq!(l3.supports.len(), 3);
    assert_eq!(l3.supports[1].node, mid);
    three.supports.retain(|s| s.kind == SupportType::Roller);
    assert!(layout(&TrussType::Custom(three)).is_err());
    // formatul vechi [stânga, dreapta]
    let old: CustomTruss =
        serde_json::from_str(r#"{"nodes":[[0,0],[4,0],[2,1]],"bars":[],"supports":[0,1]}"#)
            .unwrap();
    assert_eq!(
        old.supports,
        vec![TrussSupport::pinned(0), TrussSupport::roller(1)]
    );
}

#[test]
fn scissor_chords_cross_at_midspan() {
    let t = layout(&TrussType::Roof {
        web: RoofWeb::Scissor,
        span: 8.0,
        slope_deg: 40.0,
        overhang: 0.0,
        panels: 4,
        room_width: None,
        room_height: None,
        bottom_slope_deg: Some(20.0),
    })
    .unwrap();
    assert!(determinate(&t));
    assert_eq!(count(&t, Role::BottomChord), 4);
    // doar jumătățile de jos sunt tavan, și după trecerea în fermă desenată
    assert_eq!(t.bottom.len(), 2);
    let c = layout(&TrussType::Custom(t.to_custom())).unwrap();
    assert_eq!(c.bottom, t.bottom);
    // tălpile se opresc pe apele opuse
    let (ta, tb) = (40f64.to_radians().tan(), 20f64.to_radians().tan());
    let x = t.nodes[5][0];
    assert!((x * tb - (8.0 - x) * ta).abs() < 1e-9);
    assert!(layout(&TrussType::Roof {
        web: RoofWeb::Scissor,
        span: 8.0,
        slope_deg: 30.0,
        overhang: 0.0,
        panels: 4,
        room_width: None,
        room_height: None,
        bottom_slope_deg: Some(29.0),
    })
    .is_err());
}

#[test]
fn attic_truss_has_room() {
    let t = layout(&TrussType::Roof {
        web: RoofWeb::Attic,
        span: 10.0,
        slope_deg: 45.0,
        overhang: 0.0,
        panels: 4,
        room_width: Some(6.0),
        room_height: Some(2.5),
        bottom_slope_deg: None,
    })
    .unwrap();
    assert_eq!(count(&t, Role::Collar), 2);
    assert_eq!(count(&t, Role::BottomChord), 3);
    // montanții camerei la 2 m și 8 m, înalți de 2 m (pantă 45°)
    let verts: Vec<f64> = t
        .bars
        .iter()
        .filter(|b| b.role == Role::Vertical)
        .map(|b| t.nodes[b.i][0])
        .collect();
    assert!(verts.contains(&2.0) && verts.contains(&8.0));
    assert!(layout(&TrussType::Roof {
        web: RoofWeb::Attic,
        span: 10.0,
        slope_deg: 45.0,
        overhang: 0.0,
        panels: 4,
        room_width: Some(6.0),
        room_height: Some(2.0),
        bottom_slope_deg: None,
    })
    .is_err());
}

#[test]
fn rejects_odd_panels() {
    assert!(layout(&TrussType::Parallel {
        web: ParallelWeb::Pratt,
        span: 12.0,
        height: 1.0,
        panels: 5,
    })
    .is_err());
}
