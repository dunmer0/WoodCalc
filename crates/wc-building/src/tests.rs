use super::*;

fn w(id: &str, a: (f64, f64), b: (f64, f64)) -> PlanWall {
    PlanWall {
        id: id.into(),
        level: "P".into(),
        a: Pt::new(a.0, a.1),
        b: Pt::new(b.0, b.1),
        thickness: 400.0,
    }
}

fn kind_at(js: &[Joint], x: f64, y: f64) -> JointKind {
    js.iter()
        .find(|j| j.at.dist(Pt::new(x, y)) < TOL)
        .map(|j| j.kind)
        .unwrap()
}

#[test]
fn length_angle_direction() {
    let a = w("a", (0.0, 0.0), (3.0, 4.0));
    assert!((a.length() - 5.0).abs() < 1e-12);
    assert_eq!(direction(&w("x", (5.0, 1.0), (0.0, 1.0))), WallDirection::X);
    assert_eq!(direction(&w("y", (0.0, 0.0), (0.1, 4.0))), WallDirection::Y);
    assert_eq!(direction(&a), WallDirection::Oblique);
    assert!((w("x", (5.0, 0.0), (0.0, 0.0)).angle_deg()).abs() < 1e-9);
}

#[test]
fn rectangle_with_partition() {
    // dreptunghi 10×6 cu un perete interior din peretele de jos până în cel de sus
    let ws = [
        w("s", (0.0, 0.0), (10.0, 0.0)),
        w("e", (10.0, 0.0), (10.0, 6.0)),
        w("n", (10.0, 6.0), (0.0, 6.0)),
        w("v", (0.0, 6.0), (0.0, 0.0)),
        w("i", (4.0, 0.0), (4.0, 6.0)),
        w("c", (2.0, 3.0), (6.0, 3.0)),
    ];
    let refs: Vec<&PlanWall> = ws.iter().collect();
    let js = joints(&refs);
    assert_eq!(kind_at(&js, 0.0, 0.0), JointKind::Corner);
    assert_eq!(kind_at(&js, 10.0, 6.0), JointKind::Corner);
    assert_eq!(kind_at(&js, 4.0, 0.0), JointKind::Tee);
    assert_eq!(kind_at(&js, 4.0, 6.0), JointKind::Tee);
    assert_eq!(kind_at(&js, 4.0, 3.0), JointKind::Cross);
    assert_eq!(kind_at(&js, 2.0, 3.0), JointKind::Free);
}

#[test]
fn inline_walls() {
    let ws = [
        w("a", (0.0, 0.0), (4.0, 0.0)),
        w("b", (4.0, 0.0), (9.0, 0.0)),
    ];
    let refs: Vec<&PlanWall> = ws.iter().collect();
    assert_eq!(kind_at(&joints(&refs), 4.0, 0.0), JointKind::Inline);
}

#[test]
fn overlap_upper_on_lower() {
    let low = w("l", (0.0, 0.0), (10.0, 0.0));
    let up = w("u", (6.0, 0.1), (12.0, 0.1));
    let (a, b) = overlap(&up, &low).unwrap();
    assert!(a.abs() < 1e-9 && (b - 4.0).abs() < 1e-9);
    assert!(overlap(&w("u", (0.0, 1.0), (5.0, 1.0)), &low).is_none());
    assert!(overlap(&w("u", (0.0, 0.0), (0.0, 5.0)), &low).is_none());
}

#[test]
fn analyze_warnings() {
    let input = PlanInput {
        levels: vec![Level {
            id: "P".into(),
            name: "Parter".into(),
            elevation: 0.0,
            height: 2.5,
        }],
        walls: vec![
            w("a", (0.0, 0.0), (0.0, 0.0)),
            PlanWall {
                level: "X".into(),
                ..w("b", (0.0, 0.0), (1.0, 0.0))
            },
        ],
    };
    let r = analyze(&input);
    assert_eq!(r.warnings.len(), 2);
    assert_eq!(r.levels[0].joints.len(), 0);
    let js = serde_json::to_string(&r).unwrap();
    assert!(js.contains("\"direction\":\"X\""));
}

fn house() -> Vec<PlanWall> {
    vec![
        w("s", (0.0, 0.0), (10.0, 0.0)),
        w("e", (10.0, 0.0), (10.0, 6.0)),
        w("n", (10.0, 6.0), (0.0, 6.0)),
        w("v", (0.0, 6.0), (0.0, 0.0)),
        w("i", (4.0, 0.0), (4.0, 6.0)),
    ]
}

#[test]
fn floor_spans_over_interior_wall() {
    let ws = house();
    let refs: Vec<&PlanWall> = ws.iter().collect();
    let f = PlanFloor {
        id: "f".into(),
        level: "P".into(),
        a: Pt::new(0.0, 0.0),
        b: Pt::new(10.0, 6.0),
        span_x: true,
    };
    let l = floor_layout(&f, &refs);
    assert_eq!(l.spans.len(), 2);
    assert!((l.spans[0] - 4.0).abs() < 1e-9 && (l.spans[1] - 6.0).abs() < 1e-9);
    let idx: Vec<(String, usize)> = l
        .supports
        .iter()
        .map(|s| (s.wall.clone(), s.index))
        .collect();
    assert_eq!(idx, vec![("v".into(), 0), ("i".into(), 1), ("e".into(), 2)]);
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    assert!((l.width - 6.0).abs() < 1e-9 && (l.area - 60.0).abs() < 1e-9);
    // pe Y: reazemă pe pereții lungi, o deschidere de 6 m
    let f = PlanFloor { span_x: false, ..f };
    let l = floor_layout(&f, &refs);
    assert_eq!(l.spans, vec![6.0]);
    assert_eq!(l.supports.len(), 2);
}

#[test]
fn floor_partial_support_warns() {
    let mut ws = house();
    ws[4] = w("i", (4.0, 0.0), (4.0, 4.0)); // peretele interior acoperă 4 din 6 m
    let refs: Vec<&PlanWall> = ws.iter().collect();
    let f = PlanFloor {
        id: "f".into(),
        level: "P".into(),
        a: Pt::new(0.0, 0.0),
        b: Pt::new(10.0, 6.0),
        span_x: true,
    };
    let l = floor_layout(&f, &refs);
    assert_eq!(l.spans.len(), 2);
    assert_eq!(l.warnings.len(), 1);
}

#[test]
fn room_detection() {
    let ws = house();
    let refs: Vec<&PlanWall> = ws.iter().collect();
    let (a, b) = room_at(Pt::new(6.0, 2.0), &refs).unwrap();
    assert_eq!((a.x, a.y, b.x, b.y), (4.0, 0.0, 10.0, 6.0));
    let (a, b) = room_at(Pt::new(1.0, 5.0), &refs).unwrap();
    assert_eq!((a.x, b.x), (0.0, 4.0));
    assert!(room_at(Pt::new(12.0, 2.0), &refs).is_none());
}

#[test]
fn upper_walls_on_lower() {
    let lv = |id: &str, z: f64| Level {
        id: id.into(),
        name: id.into(),
        elevation: z,
        height: 2.5,
    };
    let mut walls = house();
    let mut up = w("u1", (0.0, 0.0), (10.0, 0.0));
    up.level = "E".into();
    let mut up2 = w("u2", (6.0, 2.0), (6.0, 6.0)); // pe planșeu, fără perete dedesubt
    up2.level = "E".into();
    walls.push(up);
    walls.push(up2);
    let input = PlanInput {
        levels: vec![lv("E", 2.8), lv("P", 0.0)],
        walls,
    };
    assert_eq!(level_below(&input.levels, "E").unwrap().id, "P");
    assert!(level_below(&input.levels, "P").is_none());
    let r = stacking(&input);
    assert_eq!(r.links.len(), 1);
    assert_eq!(
        (r.links[0].upper.as_str(), r.links[0].lower.as_str()),
        ("u1", "s")
    );
    assert_eq!(r.unsupported.len(), 1);
    assert!((r.unsupported[0].1 - 4.0).abs() < 1e-9);
}

#[test]
fn load_paths_beam_and_floor() {
    let lv = |id: &str, z: f64| Level {
        id: id.into(),
        name: id.into(),
        elevation: z,
        height: 2.5,
    };
    let mut walls = house();
    walls.pop(); // fără peretele interior
    let mut on_beam = w("u1", (4.0, 1.0), (4.0, 5.0));
    on_beam.level = "E".into();
    let mut on_floor = w("u2", (7.0, 1.0), (7.0, 5.0));
    on_floor.level = "E".into();
    walls.push(on_beam);
    walls.push(on_floor);
    let input = BuildingInput {
        levels: vec![lv("P", 0.0), lv("E", 2.8)],
        walls,
        floors: vec![PlanFloor {
            id: "f".into(),
            level: "P".into(),
            a: Pt::new(0.0, 0.0),
            b: Pt::new(10.0, 6.0),
            span_x: true,
        }],
        beams: vec![PlanBeam {
            id: "g".into(),
            level: "P".into(),
            a: Pt::new(4.0, 0.0),
            b: Pt::new(4.0, 6.0),
            width: 160.0,
        }],
    };
    let r = load_paths(&input);
    // grinda: reazem intermediar al planșeului
    assert_eq!(r.floors[0].spans.len(), 2);
    let sup = r.floors[0].supports.iter().find(|s| s.wall == "g").unwrap();
    assert_eq!(sup.index, 1);
    assert!((sup.from - 0.0).abs() < 1e-9 && (sup.to - 6.0).abs() < 1e-9);
    // capetele grinzii pe pereții s și n
    let ends: Vec<&str> = r.beam_supports.iter().map(|b| b.wall.as_str()).collect();
    assert_eq!(ends, vec!["s", "n"]);
    assert!(r.warnings.is_empty());
    // u1 pe grindă între 1 și 5 m
    assert_eq!(r.on_beams.len(), 1);
    assert!((r.on_beams[0].x1 - 1.0).abs() < 1e-9 && (r.on_beams[0].x2 - 5.0).abs() < 1e-9);
    // u2 pe planșeu, perpendicular pe grinzi (grinzile pe X, peretele pe Y), la 7 m de reazemul 0
    assert_eq!(r.on_floors.len(), 1);
    let f = &r.on_floors[0];
    assert!(!f.along && (f.x - 7.0).abs() < 1e-9);
}
