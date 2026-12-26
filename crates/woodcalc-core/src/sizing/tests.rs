use super::*;
use serde_json::{json, Value};

fn options(target: f64) -> Value {
    json!({
        "target": target,
        "solid": {"widths": [50,80,100,120,150,200], "heights": [100,120,150,160,180,200,220,240,250,300]},
        "glulam": {"widths": [100,120,140,160,180,200], "heights": [120,160,200,240,280,320,360,400,480,560]}
    })
}
fn opt(v: Value) -> SizingOptions {
    serde_json::from_value(v).unwrap()
}
fn actions() -> Value {
    json!([
        {"name": "G", "kind": "permanent"}, {"name": "S", "kind": "snow"},
        {"name": "W+", "kind": "wind", "exclusive_group": "vânt"},
        {"name": "W−", "kind": "wind", "exclusive_group": "vânt"}
    ])
}
fn snow() -> Value {
    json!({"s_k": 2.0, "importance": "III", "exposure": "normal", "c_t": 1.0, "snow_guards": false})
}
fn wind() -> Value {
    json!({"q_b": 0.5, "terrain": "III", "z_e": 8.0, "importance": "III", "internal_pressure": true})
}
fn member(b: f64, h: f64) -> Value {
    json!({"material": "C24", "section": {"b": b, "h": h}, "service_class": "SC2", "k_sys": 1.0,
           "stability": {"l_ef_y": null, "l_ef_z": null, "l_ef_ltb": null}, "bearing": null})
}
fn model(kind: &str, input: Value) -> DesignModel {
    serde_json::from_value(json!({"kind": kind, "input": input})).unwrap()
}
fn truss() -> DesignModel {
    model(
        "truss",
        json!({
            "name": "F", "spacing": 1.0, "roof_dead_load": 0.6, "ceiling_dead_load": 0.3,
            "truss": {"kind": "roof", "web": "fink", "span": 9.0, "slope_deg": 30.0, "overhang": 0.5, "panels": 6},
            "members": {"top_chord": member(80.,180.), "bottom_chord": member(80.,160.), "diagonal": member(80.,120.), "vertical": member(80.,120.), "collar": member(80.,160.)},
            "auto_snow": true, "auto_wind": true, "sls_category": "truss_other_joints",
            "actions": actions(), "snow": snow(), "wind": wind()
        }),
    )
}
fn roof(b: f64, h: f64) -> DesignModel {
    model(
        "roof",
        json!({
            "name": "Ș", "dead_load": 0.6, "auto_snow": true, "wind_zone": "H", "wind_all_zones": true,
            "geometry": {"span": 9.0, "slope_deg": 35.0, "overhang": 0.6, "rafter_spacing": 0.9, "purlin_x": 2.4,
                "ridge_purlin": true, "frame_spacing": 4.0, "frame_bays": 3, "brace_offset": 1.0, "brace_angle_deg": 45.0, "batten_spacing": 0.35},
            "members": {"rafter": member(b, h), "purlin": member(150.,200.), "post": member(150.,150.), "brace": member(100.,120.),
                "collar": member(80.,160.), "wall_plate": member(150.,150.), "sill": member(150.,150.)},
            "actions": actions(), "snow": snow(), "wind": wind()
        }),
    )
}

fn after_ok(r: &SizingResult, target: f64) {
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    for s in r.after.slots.iter().filter(|s| s.mode != SizeMode::Fixed) {
        assert!(
            s.utilization <= target + 1e-6,
            "{} {}",
            s.label,
            s.utilization
        );
    }
}

/// Grinda: rezultatul e chiar minimul listei (căutare exhaustivă).
#[test]
fn beam_gets_the_smallest_section_in_the_list() {
    let m = |b: f64, h: f64| {
        model(
            "element",
            json!({
                "actions": actions(), "snow": snow(), "wind": null,
                "element": {
                    "name": "G", "member": member(b, h), "tributary_width": 0.8, "self_weight": true,
                    "beam": {"spans": [4.0], "supports": ["pinned", "roller"], "cantilever_left": null, "cantilever_right": null, "slope_deg": 0.0},
                    "loads": [{"action": 0, "load": {"type": "area", "value": 1.0, "direction": "gravity_length"}}],
                    "auto_snow": true, "auto_wind": null,
                    "sls": {"category": "floor_timber_finish", "provisional": false, "precamber": 0.0}
                }
            }),
        )
    };
    let o = opt(options(0.85));
    let r = size_design(&m(100., 300.), &o).unwrap();
    after_ok(&r, 0.85);
    let got = &r.after.slots[0];
    let best = rectangles(
        &o.solid.widths,
        &o.solid.heights,
        Limits {
            b_min: 0.0,
            ratio_max: 5.0,
        },
    )
    .into_iter()
    .filter(|c| summarize(&m(c.b, c.h)).unwrap().slots[0].utilization <= 0.85)
    .map(|c| c.area())
    .fold(f64::INFINITY, f64::min);
    assert_eq!(got.b * got.h, best);
    // 4 m × aria
    assert!((r.after.volume.unwrap() - 4.0 * best / 1e6).abs() < 1e-9);
    assert!((r.after.area.unwrap() - 3.2).abs() < 1e-9);
}

#[test]
fn truss_keeps_one_width_for_all_members() {
    let mut o = opt(options(0.85));
    o.same_width = true;
    let r = size_design(&truss(), &o).unwrap();
    after_ok(&r, 0.85);
    let b = r.after.slots[0].b;
    assert!(r.after.slots.iter().all(|s| s.b == b));
    // fără montanți și clește la Fink
    assert_eq!(r.after.slots.len(), 3);
    assert!(r.after.volume.unwrap() < 0.6);
    assert!((r.after.area.unwrap() - 10.0).abs() < 1e-9);
}

#[test]
fn roof_sizes_every_member_and_counts_timber() {
    let r = size_design(&roof(100., 180.), &opt(options(0.85))).unwrap();
    after_ok(&r, 0.85);
    let get = |k: &str| r.after.slots.iter().find(|s| s.key == k).unwrap();
    // popii rămân pătrați, cosoroaba neschimbată
    assert_eq!(get("post").b, get("post").h);
    assert_eq!((get("wall_plate").b, get("wall_plate").h), (150.0, 150.0));
    // căpriorii: 2 pe rând, (4,5 + 0,6)/cos 35° m fiecare
    let rafter = r.before.slots.iter().find(|s| s.key == "rafter").unwrap();
    let one = 2.0 * 5.1 / 35f64.to_radians().cos() * 0.018;
    let n = rafter.volume.unwrap() / one;
    assert!((n - n.round()).abs() < 1e-6 && n > 10.0, "{n}");
    // o piesă ținută fixă nu se schimbă
    let mut o = options(0.85);
    o["rules"] = json!([{"key": "rafter", "mode": "fixed"}]);
    let f = size_design(&roof(120., 200.), &opt(o)).unwrap();
    let s = f.after.slots.iter().find(|s| s.key == "rafter").unwrap();
    assert_eq!((s.b, s.h), (120.0, 200.0));
}

#[test]
fn starting_point_does_not_matter_much() {
    let v: Vec<f64> = [(50., 100.), (100., 180.), (200., 300.)]
        .iter()
        .map(|&(b, h)| {
            let r = size_design(&roof(b, h), &opt(options(0.85))).unwrap();
            after_ok(&r, 0.85);
            r.after.volume.unwrap()
        })
        .collect();
    let (lo, hi) = (
        v.iter().copied().fold(f64::INFINITY, f64::min),
        v.iter().copied().fold(0.0, f64::max),
    );
    assert!(hi / lo < 1.03, "{v:?}");
}

#[test]
fn garage_structure_is_sized_with_the_frame_model() {
    use crate::structure3d::templates::{garage, GarageParams};
    let p: GarageParams = serde_json::from_value(json!({
        "length": 6.0, "width": 3.5, "height": 2.5, "roof": "duopitch", "slope_deg": 25.0, "post_spacing": 3.0,
        "rafter_spacing": 0.75, "brace": 0.6, "roof_dead": 0.5,
        "actions": {"dead": 0, "snow": 1, "wind": [[2, 0.3], [3, -0.6]]}
    }))
    .unwrap();
    let mut t = serde_json::to_value(garage(&p).unwrap()).unwrap();
    t["name"] = json!("garaj");
    t["actions"] = actions();
    t["snow"] = snow();
    t["wind"] = wind();
    let t0 = std::time::Instant::now();
    let r = size_design(&model("structure", t.clone()), &opt(options(0.85))).unwrap();
    eprintln!("{} rulări, {:?}", r.runs, t0.elapsed());
    after_ok(&r, 0.85);
    assert!(r.after.volume.unwrap() < r.before.volume.unwrap());
    assert!((r.after.area.unwrap() - 21.0).abs() < 1e-6);
    // cu vântul pe zone și ordinul 2, ca la structurile noi:
    // evaluarea vede eforturile mai mari
    t["wind_zones"] = json!({"kind": {"type": "canopy", "obstruction": null}});
    t["second_order"] = json!(true);
    let one = summarize(&model("structure", t)).unwrap();
    assert!(one.max_utilization > r.before.max_utilization);
}

#[test]
fn bad_target_and_unusable_lists_are_reported() {
    assert!(size_design(&truss(), &opt(options(1.4))).is_err());
    let mut o = options(0.85);
    o["solid"] = json!({"widths": [], "heights": []});
    assert!(size_design(&truss(), &opt(o))
        .unwrap_err()
        .contains("Talpa superioară"));
}

#[test]
fn roof_joints_are_sized_with_the_sections() {
    // clești prinși cu un singur rând de buloane M8: cu doi nu ajung, cu prea mulți e risipă
    let mut m = model(
        "roof",
        json!({
            "name": "Ș", "dead_load": 0.9, "auto_snow": true, "wind_zone": "H", "wind_all_zones": true,
            "geometry": {"span": 8.0, "slope_deg": 40.0, "overhang": 0.5, "rafter_spacing": 0.9, "purlin_x": null,
                "ridge_purlin": false, "ridge_hinge": true, "collar": true, "collar_height": 1.6,
                "frame_spacing": 4.0, "frame_bays": 3, "batten_spacing": 0.35},
            "members": {"rafter": member(80.,200.), "purlin": member(150.,200.), "post": member(150.,150.), "brace": member(100.,120.),
                "collar": member(80.,160.), "wall_plate": member(150.,150.), "sill": member(150.,150.)},
            "joints": {"collar": {"fastener": {"kind": "bolt", "d": 8.0, "length": 0.0, "f_u": 400.0}, "rows": 1, "per_row": 9, "a1": 60.0, "a2": 40.0, "a3": 80.0}},
            "actions": actions(), "snow": snow(), "wind": wind()
        }),
    );
    let o = opt(options(0.9));
    let r = size_design(&m, &o).unwrap();
    let c = r
        .joints
        .iter()
        .find(|j| j.key == "collar")
        .expect("cleștii au îmbinare");
    assert!(!c.failed && c.utilization_after <= 1.0, "{c:?}");
    assert!(c.after < 9 && c.after >= 2, "{c:?}");
    // cu o tijă mai puțin nu mai trece (sau e deja la minim)
    if c.after > 2 {
        if let DesignModel::Roof(i) = &mut m {
            for (s, k) in r.after.slots.iter().map(|s| (s, s.key.as_str())) {
                let d = match k {
                    "rafter" => &mut i.members.rafter,
                    "collar" => &mut i.members.collar,
                    _ => continue,
                };
                d.section = wc_materials::RectSection::new(mm(s.b), mm(s.h));
            }
            i.joints.collar.per_row = c.after - 1;
            let j = analyze_purlin_roof(i).unwrap().joints;
            let u = j
                .iter()
                .filter(|j| j.name.ends_with(" – căprior"))
                .map(|j| crate::joints::capacity_utilization(&j.report))
                .fold(0.0, f64::max);
            assert!(u > 1.0, "{u}");
        }
    }
    // fără îmbinări: lista e goală și tijele rămân
    let mut o2 = o.clone();
    o2.joints = false;
    assert!(size_design(&m, &o2).unwrap().joints.is_empty());
}
