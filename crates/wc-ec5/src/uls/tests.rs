use super::*;
use wc_common::units::m as meters;
use wc_common::units::{in_m, in_n_mm2, kn, knm, mm};
use wc_common::{CheckResult, LoadDuration, ServiceClass};
use wc_materials::{MaterialKind, RectSection, StrengthClass};

fn beam(b: f64, h: f64) -> MemberDesign {
    MemberDesign {
        material: StrengthClass::C24,
        section: RectSection::mm(b, h),
        service_class: ServiceClass::SC1,
        k_sys: 1.0,
        stability: Stability::default(),
        bearing: None,
    }
}

fn find<'a>(r: &'a MemberReport, reference: &str) -> &'a CheckResult {
    r.checks
        .iter()
        .find(|c| c.reference.contains(reference))
        .expect(reference)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-3, "{a} != {b}");
}

#[test]
fn notch_k_v_hand_calculation() {
    // h = 200, h_ef = 150 (α = 0,75), x = 50, crestătură dreaptă, lemn masiv
    let n = Notch {
        h_ef: 150.0,
        x: 50.0,
        i: 0.0,
        opposite: false,
    };
    let kv = notch_k_v(&n, 200.0, MaterialKind::Solid);
    let den = 200f64.sqrt()
        * ((0.75f64 * 0.25).sqrt() + 0.8 * 50.0 / 200.0 * (1.0 / 0.75 - 0.5625f64).sqrt());
    assert!(
        (kv - 5.0 / den).abs() < 1e-12 && (kv - 0.5809).abs() < 1e-3,
        "{kv}"
    );
    // teșitura mărește k_v; crestătura sus (opusă reazemului) → 1
    assert!(notch_k_v(&Notch { i: 4.0, ..n }, 200.0, MaterialKind::Solid) > kv);
    assert_eq!(
        notch_k_v(
            &Notch {
                opposite: true,
                ..n
            },
            200.0,
            MaterialKind::Solid
        ),
        1.0
    );

    let mut m = beam(100.0, 200.0);
    m.bearing = Some(Bearing {
        force: kn(10.0),
        length: mm(100.0),
        extension: mm(0.0),
        k_c90: 1.0,
        notch: Some(n),
    });
    let f = DesignForces {
        v_z: kn(10.0),
        ..Default::default()
    };
    let r = check_member(&m, &f, LoadDuration::MediumTerm);
    let c = r
        .checks
        .iter()
        .find(|c| c.reference.starts_with("EC5 6.5.2"))
        .unwrap();
    let fv = in_n_mm2(r.strengths.f_v_d);
    let tau = 1.5 * 10e3 / (0.67 * 100.0 * 150.0);
    assert!((c.utilization - tau / (kv * fv)).abs() < 1e-9);
}

#[test]
fn torsion_rectangle() {
    let s = RectSection::mm(100.0, 200.0);
    assert!((torsion_stress_rect(&s, 1e6) - 1e6 * 3.9 / (200.0 * 1e4)).abs() < 1e-12);
    // A2:2014: 1 + 0,05·h/b, cel mult 1,3
    assert!((k_shape_rect(&s) - 1.1).abs() < 1e-12);
    assert!((k_shape_rect(&RectSection::mm(50.0, 300.0)) - 1.3).abs() < 1e-12);
    assert!((k_shape_rect(&RectSection::mm(300.0, 50.0)) - 1.3).abs() < 1e-12);
    let f = DesignForces {
        m_x: knm(1.0),
        v_z: kn(10.0),
        ..Default::default()
    };
    let r = check_member(&beam(100.0, 200.0), &f, LoadDuration::MediumTerm);
    let t = r.checks.iter().find(|c| c.title == "Torsiune").unwrap();
    let fv = in_n_mm2(r.strengths.f_v_d);
    assert!((t.utilization - 1.95 / (1.1 * fv)).abs() < 1e-9);
    let i = r
        .checks
        .iter()
        .find(|c| c.title == "Torsiune + forfecare")
        .unwrap();
    let tz = 1.5 * 10e3 / (0.67 * 2e4) / fv;
    assert!((i.utilization - (t.utilization + tz * tz)).abs() < 1e-9);
}

#[test]
fn bending_c24() {
    // fm,d = 0.8·24/1.3 = 14.769; σ = 8e6/(100·200²/6) = 12.0
    let r = check_member(
        &beam(100.0, 200.0),
        &DesignForces {
            m_y: knm(8.0),
            ..Default::default()
        },
        LoadDuration::MediumTerm,
    );
    close(in_n_mm2(r.strengths.f_m_y_d), 14.7692);
    close(find(&r, "6.1.6").utilization, 12.0 / 14.7692);
}

#[test]
fn shear_c24() {
    // τ = 1.5·10000/(0.67·100·200) = 1.1194; fv,d = 0.8·4/1.3 = 2.4615
    let r = check_member(
        &beam(100.0, 200.0),
        &DesignForces {
            v_z: kn(10.0),
            ..Default::default()
        },
        LoadDuration::MediumTerm,
    );
    close(find(&r, "6.1.7").utilization, 1.11940 / 2.46154);
}

#[test]
fn shear_on_both_axes_is_combined() {
    // τz/fv = 1.1194/2.4615 = 0.45476 (ca mai sus); Vy = 8 kN: τy/fv = 0.36381
    let f = DesignForces {
        v_z: kn(10.0),
        v_y: kn(8.0),
        ..Default::default()
    };
    let r = check_member(&beam(100.0, 200.0), &f, LoadDuration::MediumTerm);
    let both = r
        .checks
        .iter()
        .find(|c| c.title.starts_with("Forfecare pe două direcții"))
        .unwrap();
    let (tz, ty) = (1.11940 / 2.46154, 0.8 * 1.11940 / 2.46154);
    close(both.utilization, tz * tz + ty * ty);

    // o singură forță tăietoare: verificarea combinată nu apare
    let one = DesignForces {
        v_z: kn(10.0),
        ..Default::default()
    };
    let r = check_member(&beam(100.0, 200.0), &one, LoadDuration::MediumTerm);
    assert!(!r.checks.iter().any(|c| c.title.contains("două direcții")));

    // cu torsiune, forfecările intră în interacțiunea cu torsiunea, nu de două ori
    let twisted = DesignForces { m_x: knm(0.2), ..f };
    let r = check_member(&beam(100.0, 200.0), &twisted, LoadDuration::MediumTerm);
    assert!(!r.checks.iter().any(|c| c.title.contains("două direcții")));
    assert!(r.checks.iter().any(|c| c.title == "Torsiune + forfecare"));
}

#[test]
fn column_buckling_c24() {
    // 100x100, l = 3 m, N = -30 kN: λrel = 1.7621, kc = 0.2846, util ≈ 0.8157
    let mut m = beam(100.0, 100.0);
    m.stability.l_ef_y = Some(meters(3.0));
    m.stability.l_ef_z = Some(meters(3.0));
    let r = check_member(
        &m,
        &DesignForces {
            n: kn(-30.0),
            ..Default::default()
        },
        LoadDuration::MediumTerm,
    );
    let c = find(&r, "6.23");
    let kc = c.values.iter().find(|v| v.symbol == "kc,y").unwrap().value;
    assert!((kc - 0.2846).abs() < 5e-4, "kc = {kc}");
    assert!(
        (c.utilization - 0.8157).abs() < 2e-3,
        "u = {}",
        c.utilization
    );
}

#[test]
fn kh_increases_small_sections() {
    let r = check_member(
        &beam(50.0, 100.0),
        &DesignForces {
            m_y: knm(1.0),
            ..Default::default()
        },
        LoadDuration::MediumTerm,
    );
    assert!(in_n_mm2(r.strengths.f_m_y_d) > 14.7692);
}

#[test]
fn ltb_solid() {
    // 60x240, lef = 4 m: σcrit = 0.78·60²·7400/(240·4000) = 21.645; λrel,m = 1.0530; kcrit = 0.7703
    let mut m = beam(60.0, 240.0);
    m.stability.l_ef_ltb = Some(meters(4.0));
    let r = check_member(
        &m,
        &DesignForces {
            m_y: knm(5.0),
            ..Default::default()
        },
        LoadDuration::MediumTerm,
    );
    let c = find(&r, "6.33");
    let kcrit = c.values.iter().find(|v| v.symbol == "kcrit").unwrap().value;
    close(kcrit, 1.56 - 0.75 * (24.0f64 / 21.645).sqrt());
}

#[test]
fn tension_bending() {
    let r = check_member(
        &beam(100.0, 200.0),
        &DesignForces {
            n: kn(50.0),
            m_y: knm(4.0),
            ..Default::default()
        },
        LoadDuration::ShortTerm,
    );
    // ft0,d = 0.9·14.5/1.3 = 10.0385, kh(200)=1; σt = 2.5; fm,d = 16.615; σm = 6.0
    close(find(&r, "6.17").utilization, 2.5 / 10.0385 + 6.0 / 16.6154);
}

#[test]
fn json_in_engineering_units() {
    let json = r#"{"material":"C24","section":{"b":100,"h":200},"service_class":"SC1",
                       "stability":{"l_ef_y":3.0,"l_ef_z":null}}"#;
    let m: MemberDesign = serde_json::from_str(json).unwrap();
    assert_eq!(m.stability.l_ef_y, Some(meters(3.0)));
    let f: DesignForces = serde_json::from_str(r#"{"n":-30,"m_y":2.5}"#).unwrap();
    close(wc_common::units::in_knm(f.m_y), 2.5);
    let out = serde_json::to_value(check_member(&m, &f, LoadDuration::MediumTerm)).unwrap();
    close(out["strengths"]["f_m_y_d"].as_f64().unwrap(), 14.7692);
}

#[test]
fn beta_scales_buckling_length() {
    let mut a = beam(100.0, 100.0);
    a.stability.l_ef_y = Some(meters(1.5));
    a.stability.l_ef_z = Some(meters(1.5));
    a.stability.beta_y = Some(EndConditions::FixedFree.beta());
    a.stability.beta_z = Some(2.0);
    let mut b = beam(100.0, 100.0);
    b.stability.l_ef_y = Some(meters(3.0));
    b.stability.l_ef_z = Some(meters(3.0));
    let f = DesignForces {
        n: kn(-20.0),
        ..Default::default()
    };
    let ra = check_member(&a, &f, LoadDuration::MediumTerm);
    let rb = check_member(&b, &f, LoadDuration::MediumTerm);
    let u = |r: &MemberReport| find(r, "6.23").utilization;
    assert!((u(&ra) - u(&rb)).abs() < 1e-12);
    let c = find(&ra, "6.23");
    assert!(c
        .values
        .iter()
        .any(|v| v.symbol == "βy" && (v.value - 2.0).abs() < 1e-12));
}

#[test]
fn ltb_table_6_1() {
    let h = mm(200.0);
    let l = meters(4.0);
    let c = |support, level| LtbCase { support, level }.effective(l, h);
    assert!((in_m(c(LtbSupport::SimpleUniform, LoadLevel::Centroid)) - 3.6).abs() < 1e-12);
    assert!((in_m(c(LtbSupport::SimpleUniform, LoadLevel::Compressed)) - 4.0).abs() < 1e-12);
    assert!((in_m(c(LtbSupport::SimpleMidPoint, LoadLevel::Tensioned)) - 3.1).abs() < 1e-12);
    assert!((in_m(c(LtbSupport::CantileverUniform, LoadLevel::Centroid)) - 2.0).abs() < 1e-12);
    // în verificare: ℓef din tabel = verificare cu ℓef dat direct
    let mut a = beam(60.0, 240.0);
    a.stability.l_ef_ltb = Some(l);
    a.stability.ltb_case = Some(LtbCase {
        support: LtbSupport::SimpleUniform,
        level: LoadLevel::Compressed,
    });
    let mut b = beam(60.0, 240.0);
    b.stability.l_ef_ltb = Some(meters(4.0 * 0.9 + 0.48));
    let f = DesignForces {
        m_y: knm(4.0),
        ..Default::default()
    };
    let u =
        |m: &MemberDesign| find(&check_member(m, &f, LoadDuration::MediumTerm), "6.33").utilization;
    assert!((u(&a) - u(&b)).abs() < 1e-12);
}

#[test]
fn lvl_beam_on_edge() {
    // LVL 48 P, 45×300 pe cant, clasa 1, durată medie: kmod 0,8, γM 1,2, kh = 1 la h = 300
    let mut m = beam(45.0, 300.0);
    m.material = wc_materials::StrengthClass::Lvl48P;
    let f = DesignForces {
        m_y: knm(10.0),
        m_z: knm(0.2),
        v_z: kn(12.0),
        v_y: kn(1.0),
        ..Default::default()
    };
    let r = check_member(&m, &f, LoadDuration::MediumTerm);
    let k = 0.8 / 1.2;
    assert!((in_n_mm2(r.strengths.f_m_y_d) - 44.0 * k).abs() < 1e-9);
    // pe axa slabă: încovoierea și forfecarea „flat”
    assert!((in_n_mm2(r.strengths.f_m_z_d) - 48.0 * k).abs() < 1e-9);
    assert!((in_n_mm2(r.strengths.f_v_y_d.unwrap()) - 2.3 * k).abs() < 1e-9);
    // kcr = 1,0 la LVL
    let vz = r
        .checks
        .iter()
        .find(|c| c.title == "Forfecare (Vz)")
        .unwrap();
    assert!((vz.utilization - 1.5 * 12e3 / (45.0 * 300.0) / (4.2 * k)).abs() < 1e-9);
    let vy = r
        .checks
        .iter()
        .find(|c| c.title == "Forfecare (Vy)")
        .unwrap();
    assert!((vy.utilization - 1.5 * 1e3 / (45.0 * 300.0) / (2.3 * k)).abs() < 1e-9);
    // kh crește rezistența sub 300 mm și o scade peste
    let mut low = beam(45.0, 200.0);
    low.material = m.material;
    let d = design_strengths(&low, LoadDuration::MediumTerm);
    assert!((in_n_mm2(d.f_m_y_d) - 44.0 * k * 1.5f64.powf(0.15)).abs() < 1e-9);
    // lemnul masiv nu are rezistență separată pe y
    assert!(
        check_member(&beam(100.0, 200.0), &f, LoadDuration::MediumTerm)
            .strengths
            .f_v_y_d
            .is_none()
    );
}
