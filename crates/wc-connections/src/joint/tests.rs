use super::*;
use crate::capacity::{f_h_k, johansen, ShearConfig};
use crate::fastener::{Fastener, FastenerKind};
use crate::spacing::k_ef;
use wc_common::{LoadDuration, ServiceClass};
use wc_materials::StrengthClass;

fn c24(t: f64, h: f64) -> JointMember {
    JointMember {
        material: StrengthClass::C24,
        t,
        h,
    }
}

fn spec() -> JointSpec {
    JointSpec {
        joint: JointType::TimberDouble,
        fastener: Fastener::bolt(12.0, 400.0),
        member1: c24(40.0, 160.0),
        member2: Some(c24(100.0, 180.0)),
        angle_deg: 0.0,
        both_faces: false,
        rows: 1,
        per_row: 2,
        a1: 84.0,
        a2: 48.0,
        a3: 100.0,
        service_class: ServiceClass::SC2,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    }
}

fn case(n: f64) -> JointCase {
    JointCase {
        name: "test".into(),
        duration: LoadDuration::ShortTerm,
        n,
        v: 0.0,
        m: 0.0,
        f_ax: 0.0,
        seismic: false,
    }
}

/// O grosime negativă scăpată în date nu oprește programul (înainte: panică în `clamp`).
#[test]
fn a_negative_thickness_does_not_panic() {
    let mut s = spec();
    s.fastener = Fastener::new(FastenerKind::NailSmooth, 4.0, 100.0, 600.0);
    s.member1.t = -40.0;
    s.member2 = Some(c24(-100.0, 180.0));
    for joint in [JointType::TimberSingle, JointType::TimberDouble] {
        s.joint = joint;
        let _ = check_joint(&s, &[case(10.0)]);
    }
}

#[test]
fn double_shear_bolts_capacity() {
    let s = spec();
    let r = check_joint(&s, &[case(10.0)]);
    // capacitatea de calcul pe îmbinare = kmod·2·Fv,Rk·nef/γM
    let f = &s.fastener;
    let fh = f_h_k(f, 350.0, 0.0);
    let cap = johansen(
        f,
        ShearConfig::TimberDouble {
            t1: 40.0,
            t2: 100.0,
            fh1: fh,
            fh2: fh,
        },
        r.values
            .iter()
            .find(|x| x.symbol == "Fax,Rk")
            .unwrap()
            .value
            * 1000.0,
    );
    let nef = k_ef(f, 2, 84.0, 0.0);
    let rd = 0.9 * 2.0 * cap.f_v_rk * nef / 1.3;
    let lat = &r.cases[0].checks[0];
    assert!(
        (lat.utilization - 5000.0 / rd).abs() < 1e-9,
        "{} vs {}",
        lat.utilization,
        5000.0 / rd
    );
    assert_eq!(r.fasteners, 2);
    assert_eq!(r.shear_planes, 2);
    assert!((r.a4 - 80.0).abs() < 1e-9);
}

#[test]
fn perpendicular_force_uses_k90_and_splitting() {
    let mut s = spec();
    s.angle_deg = 90.0;
    let r = check_joint(&s, &[case(8.0)]);
    let c = &r.cases[0];
    assert!((c.alpha1 - 0.0).abs() < 1e-9);
    assert!((c.alpha2 - 90.0).abs() < 1e-9);
    assert!(c
        .checks
        .iter()
        .any(|k| k.reference.starts_with("EC5 8.1.4")));
}

#[test]
fn moment_group() {
    // 2 × 2 buloane, M = 1 kNm: forța pe tijă = M·r/Σr²
    let mut s = spec();
    s.joint = JointType::TimberSingle;
    s.member1 = c24(100.0, 200.0);
    s.rows = 2;
    s.per_row = 2;
    s.a1 = 200.0;
    s.a2 = 100.0;
    let mut c = case(0.0);
    c.m = 1.0;
    let r = check_joint(&s, &[c]);
    let rr = (100.0f64 * 100.0 + 50.0 * 50.0).sqrt();
    let exp = 1e6 * rr / (4.0 * rr * rr) / 1000.0;
    assert!(
        (r.cases[0].f_max - exp).abs() < 1e-9,
        "{} vs {exp}",
        r.cases[0].f_max
    );
}

#[test]
fn required_count_grows_with_force() {
    let s = spec();
    let (n1, _) = required_per_row(&s, &[case(5.0)], 20).unwrap();
    let (n2, _) = required_per_row(&s, &[case(20.0)], 20).unwrap();
    assert!(n2 > n1, "{n1} {n2}");
}

#[test]
fn spacing_violation_detected() {
    let mut s = spec();
    s.a1 = 30.0;
    let r = check_joint(&s, &[case(1.0)]);
    let sp = r.cases[0]
        .checks
        .iter()
        .find(|c| c.title.starts_with("Distanțe"))
        .unwrap();
    assert!(sp.utilization > 1.0);
}

#[test]
fn seismic_hierarchy() {
    let mut s = spec();
    s.seismic = true;
    let r = check_joint(&s, &[case(1.0)]);
    assert!(r.geometry.iter().any(|c| c.reference.starts_with("NP 005")));
    // în gruparea seismică capacitatea zonei disipative scade cu βsd
    let mut c = case(1.0);
    c.duration = LoadDuration::Instantaneous;
    let lateral = |r: &JointReport| {
        r.cases[0]
            .checks
            .iter()
            .find(|k| k.title.starts_with("Capacitatea laterală"))
            .expect("verificarea tijei")
            .utilization
    };
    let base = lateral(&check_joint(&s, std::slice::from_ref(&c)));
    c.seismic = true;
    let seis = lateral(&check_joint(&s, &[c]));
    assert!((seis * BETA_SD - base).abs() < 1e-9, "{base} {seis}");
}

#[test]
fn nailed_steel_plate_both_faces() {
    let mut f = Fastener::new(FastenerKind::NailRing, 4.0, 50.0, 600.0);
    f.predrilled = false;
    let s = JointSpec {
        joint: JointType::SteelSingle { plate_t: 2.0 },
        fastener: f,
        member1: c24(80.0, 120.0),
        member2: None,
        angle_deg: 0.0,
        both_faces: true,
        rows: 3,
        per_row: 4,
        a1: 40.0,
        a2: 28.0,
        a3: 60.0,
        service_class: ServiceClass::SC2,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let r = check_joint(&s, &[case(20.0)]);
    assert_eq!(r.fasteners, 24);
    assert!(
        r.cases[0].f_max > 0.8 && r.cases[0].f_max < 0.85,
        "{}",
        r.cases[0].f_max
    );
    assert!(r.k_ser_joint > 0.0);
}

#[test]
fn bolt_uplift() {
    let s = JointSpec {
        joint: JointType::SteelSingle { plate_t: 12.0 },
        fastener: Fastener::bolt(12.0, 400.0),
        member1: c24(150.0, 150.0),
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows: 1,
        per_row: 1,
        a1: 0.0,
        a2: 0.0,
        a3: 500.0,
        service_class: ServiceClass::SC2,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let mut c = case(0.0);
    c.v = 3.0;
    c.f_ax = 4.0;
    let r = check_joint(&s, &[c]);
    let checks = &r.cases[0].checks;
    assert!(checks.iter().any(|c| c.title.contains("șaibă")));
    assert!(checks.iter().any(|c| c.title.contains("Ruperea tijei")));
}
