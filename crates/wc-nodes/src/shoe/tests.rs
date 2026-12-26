use super::*;
use wc_common::LoadDuration;

fn case(n: f64, v: f64) -> ShoeCase {
    ShoeCase {
        name: "c".into(),
        duration: LoadDuration::ShortTerm,
        forces: ShoeForces {
            n,
            v,
            m: 0.0,
            v_lat: 0.0,
        },
    }
}

#[test]
fn compression_goes_to_contact_shear_to_fasteners() {
    let mut sp = template_inclined_post();
    sp.member.angle_deg = 0.0;
    let r = check_shoe(&sp, &[case(-30.0, 0.0)]);
    let c = &r.cases[0];
    assert!((c.contact - 30.0).abs() < 1e-9);
    // fără forță pe tije
    assert!(r.node.cases[0].bolts.iter().all(|b| b.f_abs < 1e-6));
    assert!(
        r.geometry.iter().all(|g| g.utilization.is_finite()),
        "{:?}",
        r.geometry
    );
    assert!(c.groups[0]
        .1
        .iter()
        .any(|k| k.title.contains("Compresiunea")));
    assert!(c.groups[2]
        .1
        .iter()
        .any(|k| k.title.contains("Strivirea betonului")));
}

#[test]
fn inclined_compression_sends_tangential_part_to_fasteners() {
    let sp = template_inclined_post();
    let r = check_shoe(&sp, &[case(-10.0, 0.0)]);
    let c = &r.cases[0];
    let t = 30f64.to_radians();
    assert!((c.contact - 10.0 * t.cos()).abs() < 1e-6);
    // suma forțelor pe tije = componenta tangențială 10·sin30 = 5 kN
    let nc = &r.node.cases[0];
    let sx: f64 = nc.bolts.iter().map(|b| b.f[0]).sum();
    assert!((sx.abs() - 5.0).abs() < 0.02, "{sx}");
    assert!(!nc.mechanism && nc.converged, "{nc:?}");
    assert_eq!(r.items.len(), 2);
}

#[test]
fn overload_is_plastic_collapse() {
    let sp = template_inclined_post();
    let r = check_shoe(&sp, &[case(-60.0, 0.0)]);
    assert!(r.cases[0].utilization > 1.0);
}

#[test]
fn tension_loads_anchors_and_tstub() {
    let sp = template_inclined_post();
    let r = check_shoe(&sp, &[case(20.0, 0.0)]);
    let c = &r.cases[0];
    assert_eq!(c.contact, 0.0);
    let base = &c.groups[2].1;
    assert!(
        base.iter()
            .any(|k| k.title.contains("T-stub") || k.title.contains("întinsă")),
        "{base:?}"
    );
    assert!(base.iter().any(|k| k.title.contains("Ancora")));
    assert!(c.utilization.is_finite() && c.utilization > 0.0);
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains("Placa de bază"));
}

#[test]
fn gussets_stiffen_side_plates_and_welds() {
    let mut sp = template_inclined_post();
    sp.member.angle_deg = 0.0;
    let mut c = case(-10.0, 0.0);
    c.forces.v_lat = 3.0;
    let find = |r: &ShoeReport, key: &str| -> f64 {
        r.cases[0].groups[1]
            .1
            .iter()
            .filter(|k| k.title.contains(key))
            .map(|k| k.utilization)
            .fold(0.0, f64::max)
    };
    let r0 = check_shoe(&sp, std::slice::from_ref(&c));
    sp.gussets = Some(Gussets {
        count: 2,
        t: 6.0,
        width: 65.0,
        height: 100.0,
    });
    let r1 = check_shoe(&sp, std::slice::from_ref(&c));
    let (b0, b1) = (find(&r0, "Încovoierea"), find(&r1, "Încovoierea"));
    let (w0, w1) = (
        find(&r0, "forța transversală"),
        find(&r1, "forța transversală"),
    );
    assert!(b1 < 0.5 * b0, "{b0} {b1}");
    assert!(w1 < w0, "{w0} {w1}");
    assert!(r1.items.iter().any(|i| i.label.starts_with("PL6×65")));
}
