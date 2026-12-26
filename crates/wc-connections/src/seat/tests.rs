use super::*;
use crate::fastener::{Fastener, FastenerKind};
use wc_common::{CheckResult, LoadDuration, ServiceClass};
use wc_materials::StrengthClass;

fn screw(l: f64) -> Fastener {
    let mut f = Fastener::new(FastenerKind::Screw, 8.0, l, 1000.0);
    f.d_core = Some(5.4);
    f.thread_length = Some(100.0);
    f.head_d = Some(14.5);
    f.f_ax_k = Some(11.7);
    f.f_head_k = Some(10.5);
    f.rho_a = Some(350.0);
    f.m_y_k_nm = Some(20.1);
    f.f_tens_k_kn = Some(20.1);
    f.predrilled = true;
    f
}
fn spec(position: SeatPosition) -> SeatSpec {
    let m = |b, h| SeatMember {
        material: StrengthClass::C24,
        b,
        h,
    };
    SeatSpec {
        position,
        rafter: m(80.0, 160.0),
        purlin: m(120.0, 200.0),
        slope_deg: 30.0,
        depth: 30.0,
        fastener: screw(280.0),
        count: 1,
        a2: 0.0,
        tilt_deg: 0.0,
        screw_u: 30.0,
        tail: 200.0,
        k_c90: 1.0,
        service_class: ServiceClass::SC2,
        anchor: None,
    }
}
fn case(fv: f64, fh: f64) -> SeatCase {
    SeatCase {
        name: "x".into(),
        duration: LoadDuration::ShortTerm,
        forces: SeatForces {
            fv,
            fh,
            ..Default::default()
        },
    }
}
fn find<'a>(r: &'a SeatCaseResult, t: &str) -> &'a CheckResult {
    r.checks.iter().find(|c| c.title.starts_with(t)).unwrap()
}

#[test]
fn geometry_and_bearing_by_hand() {
    // t = 30, α = 30°: s = 30/sin 30° = 60 mm; rămân 130 mm
    let s = spec(SeatPosition::Eave);
    let g = seat_geometry(&s);
    assert!((g.seat - 60.0).abs() < 1e-9 && (g.h_ef - 130.0).abs() < 1e-9);
    // la u = 30 crestătura are 15 mm: (160 − 15)/cos 30° = 167,4 mm în căprior
    assert!((g.l_rafter - 145.0 / 30f64.to_radians().cos()).abs() < 1e-9);
    // Fv = 6 kN: pană 6000/((80 + 60)·60) = 0,714 N/mm²; fc,90,d = 0,9·2,5/1,3 = 1,731
    let r = check_seat(&s, &[case(6.0, 0.0)]);
    let c = find(&r.cases[0], "Compresiunea penei");
    assert!((c.utilization - (6000.0 / 8400.0) / (0.9 * 2.5 / 1.3)).abs() < 1e-9);
    // căprior: 6000/(80·60) = 1,25; fc,60,k = 21/(8,4·0,75 + 0,25) = 3,206
    let c = find(&r.cases[0], "Compresiunea căpriorului");
    assert!((c.utilization - 1.25 / (0.9 * 21.0 / (8.4 * 0.75 + 0.25) / 1.3)).abs() < 1e-9);
    assert_eq!(r.cases[0].lateral, 0.0);
}

#[test]
fn forces_balance_for_any_screw_tilt() {
    for (fv, fh) in [
        (5.0, 2.0),
        (-3.0, 1.0),
        (-2.0, -1.5),
        (1.0, 4.0),
        (4.0, -2.0),
    ] {
        for tilt in [0.0, 15.0, 30.0] {
            let mut s = spec(SeatPosition::Eave);
            s.tilt_deg = tilt;
            let r = &check_seat(&s, &[case(fv, fh)]).cases[0];
            let (sb, cb) = f64::to_radians(tilt).sin_cos();
            assert!(r.contact >= 0.0 && r.axial >= -1e-12);
            // semnul forței laterale: spre streașină și în jos
            let ok = [1.0, -1.0].iter().any(|k| {
                let l = k * r.lateral;
                (l * cb + r.axial * sb - fh).abs() < 1e-9
                    && (r.contact + l * sb - r.axial * cb - fv).abs() < 1e-9
            });
            assert!(ok, "{fv} {fh} {tilt}: {r:?}");
        }
    }
}

#[test]
fn uplift_by_hand() {
    // ridicare 2 kN, șurub vertical: fax = 11,7·8·100 = 9360 N în pană, capul 10,5·14,5² = 2208 N
    let r = check_seat(&spec(SeatPosition::Eave), &[case(-2.0, 0.0)]);
    let c = find(&r.cases[0], "Smulgerea");
    let rd = 0.9 / 1.3 * 10.5 * 14.5 * 14.5;
    assert!((c.utilization - 2000.0 / rd).abs() < 1e-9, "{c:?}");
}

#[test]
fn rafters_push_each_other_at_the_ridge() {
    let mut s = spec(SeatPosition::Ridge);
    s.tail = 0.0;
    let mut c = case(3.0, -5.0);
    c.forces.fh_mate = -4.0;
    let r = &check_seat(&s, &[c.clone()]).cases[0];
    // 4 kN trec prin contact, doar 1 kN rămâne pe șurub
    assert!((r.lateral - 1.0).abs() < 1e-9);
    assert!(r.checks.iter().any(|x| x.title.contains("la coamă")));
    // dacă perechea trage, nu există contact
    c.forces.fh_mate = 1.0;
    assert!((check_seat(&s, &[c]).cases[0].lateral - 5.0).abs() < 1e-9);
}

#[test]
fn design_picks_the_first_that_holds() {
    let list: Vec<Fastener> = [200.0, 240.0, 280.0, 320.0].map(screw).to_vec();
    let cs = [case(4.0, 0.8), case(-0.8, 0.1)];
    let s = design_seat(&spec(SeatPosition::Eave), &cs, &list);
    let r = check_seat(&s, &cs);
    assert!(r.max_utilization <= 1.0, "{r:#?}");
    // unul mai scurt nu ține sau nu are filet destul în pană
    for l in list.iter().filter(|l| l.length < s.fastener.length) {
        let t = design_seat(&spec(SeatPosition::Eave), &cs, &[*l]);
        assert!(check_seat(&t, &cs).max_utilization > 1.0);
    }
}

#[test]
fn notch_is_at_most_a_third_of_the_rafter() {
    let limit = |depth: f64| {
        let r = check_seat(
            &SeatSpec {
                depth,
                ..spec(SeatPosition::Over)
            },
            &[],
        );
        let c = r.layout.iter().find(|c| c.title.contains("o treime"));
        c.unwrap().utilization
    };
    assert!((limit(40.0) - 40.0 / (160.0 / 3.0)).abs() < 1e-9);
    assert!(limit(53.0) < 1.0 && limit(54.0) > 1.0);
}

#[test]
fn anchor_plates_take_the_uplift_and_leave_the_thrust_to_the_screw() {
    let mut s = spec(SeatPosition::Over);
    let up = case(-5.0, 1.5);
    let screw_only = check_seat(&s, std::slice::from_ref(&up));
    assert!(screw_only.cases[0].axial > 4.9);
    s.anchor = Some(SeatAnchor {
        model: "universal 210".into(),
        length: 210.0,
        nails: 10,
        f_nail_k: 8.64,
        f_steel_k: 10.1,
        eta: "ETA-08/0186".into(),
    });
    let r = check_seat(&s, &[up, case(6.0, 1.5)]);
    let find = |k: usize, t: &str| r.cases[k].checks.iter().find(|c| c.title.contains(t));
    assert!(r.cases[0].axial.abs() < 1e-9);
    assert!((r.cases[0].lateral - 1.5).abs() < 1e-9);
    // cuiele hotărăsc: 0,9 · 8,64 / 1,3 = 5,98 kN < 10,1 / 1,25
    let u = find(0, "Plăcuțele-ancoră la ridicarea")
        .unwrap()
        .utilization;
    assert!((u - 5.0 / (0.9 * 8.64 / 1.3)).abs() < 1e-9, "{u}");
    // B.1: b = 120, h = 200, he = 105 − 20
    let rk = 14.0 * 120.0 * (85.0f64 / (1.0 - 85.0 / 200.0)).sqrt() / 1000.0;
    let split = find(0, "Despicarea penei la plăcuțe").unwrap().utilization;
    assert!((split - 5.0 / (0.9 * rk / 1.3)).abs() < 1e-9, "{split}");
    // când căpriorul apasă, plăcuțele nu lucrează
    assert!(find(1, "Plăcuțele-ancoră").is_none());
}
