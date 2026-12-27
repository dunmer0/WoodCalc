use super::*;
use wc_common::{LoadDuration, ServiceClass};
use wc_connections::Fastener;
use wc_materials::StrengthClass;

fn c24(name: &str, angle: f64, continuous: bool, group: Option<FastenerGroup>) -> NodeMember {
    NodeMember {
        name: name.into(),
        material: StrengthClass::C24,
        b: 100.0,
        h: 160.0,
        angle_deg: angle,
        continuous,
        end: if continuous { 0.0 } else { 60.0 },
        group,
        extra_groups: vec![],
        end_cut_deg: 0.0,
        fit: None,
        pieces: 1,
        gap: 0.0,
    }
}

fn bolts(rows: usize, per: usize, link: Link) -> FastenerGroup {
    FastenerGroup {
        fastener: Fastener::bolt(12.0, 400.0),
        link,
        rows,
        per_row: per,
        a1: 84.0,
        a2: 60.0,
        a3: 100.0,
        offset: 0.0,
        plate_position: None,
        points: vec![],
    }
}

fn plate() -> NodePlate {
    NodePlate {
        position: PlatePosition::Slot,
        t: 8.0,
        f_y: 235.0,
        f_u: 360.0,
        outline: vec![],
        margin: 0.0,
        fe: false,
        mesh: 0.0,
        perforated: None,
    }
}

/// Talpă continuă (reazem) + diagonală la 45°, ambele prinse de placă.
pub(crate) fn truss_node() -> NodeSpec {
    let mut chord_group = bolts(2, 2, Link::Plate);
    chord_group.a3 = 0.0;
    NodeSpec {
        members: vec![
            c24("talpă", 0.0, true, Some(chord_group)),
            c24("diagonală", 45.0, false, Some(bolts(2, 2, Link::Plate))),
        ],
        plate: Some(plate()),
        bearing: 0,
        service_class: ServiceClass::SC1,
        plastic: false,
        slip_limit: 10.0,
        rest: None,
    }
}

pub(crate) fn case(n: f64) -> NodeCase {
    NodeCase {
        name: "c".into(),
        duration: LoadDuration::ShortTerm,
        forces: vec![
            MemberForces::default(),
            MemberForces {
                n,
                ..Default::default()
            },
        ],
    }
}

#[test]
fn a_group_with_thousands_of_fasteners_is_refused() {
    let usual = bolts(2, 3, Link::Plate);
    assert_eq!(usual.count(), 6);
    assert!(check_group_sizes([&usual]).is_ok());
    let wrong = FastenerGroup {
        per_row: 1_000_000,
        ..usual.clone()
    };
    let err = check_group_sizes([&usual, &wrong]).unwrap_err();
    assert!(err.contains("2000000 tije"), "{err}");
}

#[test]
#[ignore]
fn print_report() {
    let mut s = truss_node();
    s.plastic = true;
    let mut c = case(60.0);
    c.forces[1].m = 1.0;
    let r = check_node(&s, &[c]);
    println!("{}", serde_json::to_string_pretty(&r).unwrap());
}

#[test]
fn equilibrium_and_reaction() {
    let s = truss_node();
    let r = check_node(&s, &[case(20.0)]);
    let c = &r.cases[0];
    assert!(!c.mechanism, "{c:?}");
    assert!(
        r.geometry.iter().all(|g| g.utilization.is_finite()),
        "{:?}",
        r.geometry
    );
    // reacțiunea pe talpă: forța diagonalei (20 kN la 45°) proiectată pe axa tălpii, cu semn
    // schimbat: N = −20·cos45, V = −20·sin45
    let k = 20.0 / 2f64.sqrt();
    assert!((c.reaction.n + k).abs() < 1e-6, "{:?}", c.reaction);
    assert!((c.reaction.v + k).abs() < 1e-6);
    // cele 4 tije ale diagonalei, simetrice față de axa ei, iau câte 5 kN în lungul fibrelor
    for b in &c.bolts[4..8] {
        assert!((b.f_abs - 5.0).abs() < 0.2, "{b:?}");
        assert!(b.alpha1 < 3.0);
    }
    // forța pe tijele tălpii e la ~45° față de fibrele ei
    assert!(c.bolts[..4].iter().all(|b| (b.alpha1 - 45.0).abs() < 15.0));
    assert!(c.utilization.is_finite() && c.utilization > 0.0);
    assert!(!r.outline.is_empty());
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains("Despicarea"));
}

#[test]
fn plastic_never_increases_peak() {
    let mut s = truss_node();
    // moment mare pe diagonală → tijele de colț se plasticizează
    let mut c = case(10.0);
    c.forces[1].m = 1.5;
    let el = check_node(&s, std::slice::from_ref(&c));
    s.plastic = true;
    let pl = check_node(&s, &[c]);
    let peak = |r: &NodeReport| {
        r.cases[0]
            .bolts
            .iter()
            .map(|b| b.utilization)
            .fold(0.0, f64::max)
    };
    assert!(peak(&pl) <= peak(&el) + 1e-6);
    assert!(pl.cases[0].converged);
}

#[test]
fn plastic_collapse_flagged() {
    let mut s = truss_node();
    s.plastic = true;
    // 4 buloane M12 nu pot duce 80 kN
    let r = check_node(&s, &[case(80.0)]);
    assert!(r.cases[0].utilization.is_infinite());
    assert!(!r.cases[0].converged);
}

#[test]
fn timber_to_timber() {
    // diagonală dublă pe lateralele tălpii, două tăieri, fără placă
    let mut chord = c24("talpă", 0.0, true, None);
    chord.b = 80.0;
    let mut d = c24(
        "diagonală",
        135.0,
        false,
        Some(bolts(
            1,
            2,
            Link::Timber {
                target: 0,
                double: true,
                center: false,
            },
        )),
    );
    d.b = 50.0;
    let s = NodeSpec {
        members: vec![chord, d],
        plate: None,
        bearing: 0,
        service_class: ServiceClass::SC2,
        plastic: true,
        slip_limit: 10.0,
        rest: None,
    };
    let r = check_node(&s, &[case(-8.0)]);
    let c = &r.cases[0];
    assert!(!c.mechanism);
    assert_eq!(r.bolts.len(), 2);
    assert!(c.members[0]
        .checks
        .iter()
        .any(|k| k.title.contains("Despicarea talpă")));
    assert!((c.bolts[0].f_abs - 4.0).abs() < 0.2);
}

#[test]
fn unconnected_member_flagged() {
    let mut s = truss_node();
    s.members[1].group = None;
    let r = check_node(&s, &[case(5.0)]);
    assert!(r.geometry.iter().any(|g| g.utilization.is_infinite()));
    assert!(r.cases[0].mechanism);
}

#[test]
fn fe_plate_matches_rigid_plate_forces_and_gives_stresses() {
    let rigid = truss_node();
    let mut fe = truss_node();
    fe.plate.as_mut().unwrap().fe = true;
    let cases = [case(-20.0)];
    let rr = check_node(&rigid, &cases);
    let rf = check_node(&fe, &cases);
    assert!(rf.plate_mesh.is_some());
    let c = &rf.cases[0];
    assert!(!c.mechanism && c.converged, "{c:?}");
    assert_eq!(c.plate_vm.len(), rf.plate_mesh.as_ref().unwrap().tris.len());
    assert_eq!(
        c.plate_vm_nodes.len(),
        rf.plate_mesh.as_ref().unwrap().nodes.len()
    );
    assert!(c.plate_zz > 0.0 && c.plate_zz < 0.5, "{}", c.plate_zz);
    // forța totală pe tijele diagonalei rămâne 20 kN
    let sum = |r: &NodeReport| -> f64 {
        r.cases[0]
            .bolts
            .iter()
            .zip(&r.bolts)
            .filter(|(_, i)| i.member == 1)
            .map(|(b, _)| b.f[0] * (45f64.to_radians().cos()) + b.f[1] * (45f64.to_radians().sin()))
            .sum::<f64>()
    };
    assert!((sum(&rf).abs() - 20.0).abs() < 0.05, "{}", sum(&rf));
    assert!((sum(&rr).abs() - 20.0).abs() < 0.05);
    let vm = c
        .plate
        .iter()
        .find(|k| k.title.contains("von Mises"))
        .expect("FE check");
    assert!(vm.utilization > 0.0 && vm.utilization.is_finite());
}
