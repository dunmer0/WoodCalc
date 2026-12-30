use super::*;

fn pad() -> Footing {
    Footing {
        kind: FootingKind::Pad,
        b: 1.0,
        l: 1.0,
        h: 0.5,
        offset_x: 0.0,
        offset_y: 0.0,
        p_conv: 200.0,
        mu: 0.4,
        gamma_mu: 1.0,
        gamma_c: 25.0,
        extra_weight: 0.0,
        limits: Limits::default(),
    }
}
fn case(n: f64, hx: f64, mx: f64, my: f64) -> FootingCase {
    FootingCase {
        name: "c".into(),
        n,
        hx,
        mx,
        my,
        ..Default::default()
    }
}
fn check<'a>(r: &'a FootingCaseResult, title: &str) -> &'a CheckResult {
    r.checks
        .iter()
        .find(|c| c.title.starts_with(title))
        .unwrap_or_else(|| panic!("{title}: {:?}", r.checks))
}

#[test]
fn contact_closed_forms() {
    // în sâmbure: p = N/A·(1 + 6e/B)
    let c = contact(2.0, 1.0, 100.0, 0.2, 0.0);
    assert!((c.p_max - 50.0 * 1.6).abs() < 1e-12 && c.active == 1.0);
    // în afara lui, pe o direcție: zona activă 3·(B/2 − e) = 1,5 m, p = 2N/(1,5·L)
    let c = contact(2.0, 1.0, 100.0, 0.5, 0.0);
    assert!((c.p_max - 200.0 / 1.5).abs() < 1e-12 && (c.active - 0.75).abs() < 1e-12);
    // rezultanta pe margine sau în afară
    assert!(contact(2.0, 1.0, 100.0, 1.0, 0.0).p_max.is_infinite());
    assert_eq!(contact(2.0, 1.0, -5.0, 0.0, 0.0).p_max, 0.0);
}

#[test]
fn biaxial_contact_is_in_equilibrium_and_continuous() {
    // la limita sâmburelui cele două formule dau același lucru
    let inside = contact(2.0, 1.5, 300.0, 0.1666, 0.125);
    let outside = contact(2.0, 1.5, 300.0, 0.1668, 0.1251);
    assert!(
        (inside.p_max - outside.p_max).abs() < 0.01 * inside.p_max,
        "{inside:?} {outside:?}"
    );
    assert!(outside.active > 0.97);
    // caz cunoscut: e_x/B = e_y/L = 1/4, rezultanta pe diagonală. Zona activă e un triunghi cu
    // catetele a, iar presiunea o piramidă cu vârful în colț: centrul ei e la a/4 de colț,
    // deci a = 4·(B/2 − e) = 2,0 m și p_max = 6·N/a² = 150 kPa, jumătate din talpă activă
    let (b, l, n) = (2.0, 2.0, 100.0);
    let c = contact(b, l, n, 0.5, 0.5);
    assert!((c.p_max - 150.0).abs() < 0.02 * 150.0, "{c:?}");
    assert!((c.active - 0.5).abs() < 0.03, "{c:?}");
}

#[test]
fn centric_pad_by_hand() {
    // G_f = 25·0,5 = 12,5 kN; p = (150 + 1,35·12,5)/1 = 166,9 kPa → 83,4%
    let r = check_case(&pad(), &case(150.0, 0.0, 0.0, 0.0));
    assert_eq!(r.checks.len(), 1);
    assert!((r.p_mean - 166.875).abs() < 1e-9);
    assert!((r.utilization - 166.875 / 200.0).abs() < 1e-12);
}

#[test]
fn horizontal_force_adds_moment_and_sliding() {
    // H = 10 kN la 0,5 m deasupra tălpii: M = 5 kNm; cu G_f = 12,5: N = 100 + 12,5
    let r = check_case(&pad(), &case(100.0, 10.0, 0.0, 0.0));
    let s = check(&r, "Lunecarea");
    assert!((s.utilization - 10.0 / (0.4 * 112.5)).abs() < 1e-12);
    let e = check(&r, "Rezultanta");
    let ex: f64 = 5.0 / 112.5;
    assert!((e.utilization - ex * ex * 9.0).abs() < 1e-12);
    // presiunea maximă: mai mare cu 1,35·G_f (N = 116,875, e = 5/116,875)
    let p = check(&r, "Presiunea maximă");
    let n = 116.875;
    assert!((p.utilization - n * (1.0 + 6.0 * 5.0 / n) / (1.2 * 200.0)).abs() < 1e-9);
}

#[test]
fn uplift_is_held_by_weight_and_seismic_limits_are_higher() {
    let r = check_case(&pad(), &case(-9.0, 0.0, 0.0, 0.0));
    assert!((check(&r, "Ridicarea").utilization - 9.0 / (0.9 * 12.5)).abs() < 1e-12);
    let mut c = case(250.0, 0.0, 0.0, 0.0);
    let u = check_case(&pad(), &c).utilization;
    c.seismic = true;
    let us = check_case(&pad(), &c).utilization;
    assert!((u / us - 1.2).abs() < 1e-12);
}

#[test]
fn strip_ignores_y_and_sizing_finds_the_smallest_width() {
    let mut f = pad();
    f.kind = FootingKind::Strip;
    f.l = 7.0;
    let mut c = case(80.0, 0.0, 0.0, 50.0);
    c.hy = 100.0;
    let r = check_footing(&f, &[c.clone()]);
    assert_eq!(r.cases[0].checks.len(), 1);
    assert!((r.weight - 12.5).abs() < 1e-12);
    // N = 80 kN/m, p_conv = 200: B·200 ≥ 80 + 1,35·25·0,5·B → B ≥ 0,437 → 0,45 m
    let s = size_footing(&f, &[c], 3.0).unwrap();
    assert!((s.b - 0.45).abs() < 1e-9, "{}", s.b);
    assert!(size_footing(&f, &[case(5000.0, 0.0, 0.0, 0.0)], 3.0).is_none());
}

/// Tabelul E.1 din NP 112: ω = p_ef,max·A/V, în sâmbure și în afara lui.
#[test]
fn contact_matches_np112_table_e1() {
    for (el, eb, omega) in [
        (0.0, 0.10, 1.60),
        (0.06, 0.08, 1.84),
        (0.0, 0.20, 2.22),
        (0.0, 0.32, 3.70),
        (0.10, 0.10, 2.20),
        (0.10, 0.20, 2.99),
        (0.18, 0.18, 3.61),
        (0.20, 0.20, 4.14),
        (0.24, 0.22, 5.15),
        (0.16, 0.30, 5.43),
    ] {
        let (b, l) = (1.2, 2.0);
        let c = contact(b, l, b * l, eb * b, el * l);
        assert!(
            (c.p_max - omega).abs() < 0.01 * omega,
            "e_L/L = {el}, e_B/B = {eb}: {} față de {omega}",
            c.p_max
        );
    }
}

/// NP 112 I.6.1.1 (3): talpa întreagă în gruparea fundamentală; 75% și 50% în cea seismică.
#[test]
fn compressed_area_limits() {
    // N = 87,5 + 12,5 = 100 kN, deci e_x = M/100
    let mut c = case(87.5, 0.0, 0.0, 0.0);
    let run = |c: &FootingCase, title: &str| check(&check_case(&pad(), c), title).utilization;
    c.mx = 100.0 / 6.0;
    assert!((run(&c, "Toată talpa") - 1.0).abs() < 1e-9);
    // e = B/4: aria comprimată 1,5·(1 − 0,5) = 75%, aria efectivă 50%, ambele chiar la limită
    c.mx = 25.0;
    assert!((run(&c, "Toată talpa") - 1.5).abs() < 1e-9);
    c.seismic = true;
    assert!((run(&c, "Aria comprimată") - 1.0).abs() < 1e-9);
    assert!((run(&c, "Aria efectivă") - 1.0).abs() < 1e-9);
    // pe două direcții, e/B = e/L = 0,15: A' = 0,7² = 49%
    c.mx = 15.0;
    c.my = 15.0;
    assert!((run(&c, "Aria efectivă") - 0.51 / 0.5).abs() < 1e-9);
}

/// SR EN 1997-1/NB: γ_G;stb = 0,9 și pe permanentele structurii; M2 pe frecare.
#[test]
fn uplift_with_reduced_permanent_and_factored_friction() {
    // combinația 1,0·G + 1,5·W = 10 − 15 = −5; la ridicare G intră cu 0,9: 9 − 15 = −6
    let mut c = case(-5.0, 0.0, 0.0, 0.0);
    c.uplift_n = Some(-6.0);
    let r = check_case(&pad(), &c);
    assert!((check(&r, "Ridicarea").utilization - 6.0 / (0.9 * 12.5)).abs() < 1e-12);
    // apăsare în combinație, dar ridicare cu 0,9·G
    let mut c = case(0.5, 0.0, 0.0, 0.0);
    c.uplift_n = Some(-0.5);
    assert!(check_case(&pad(), &c)
        .checks
        .iter()
        .any(|k| k.title.starts_with("Ridicarea")));
    let mut f = pad();
    f.gamma_mu = 1.25;
    let r = check_case(&f, &case(100.0, 10.0, 0.0, 0.0));
    assert!((check(&r, "Lunecarea").utilization - 10.0 * 1.25 / (0.4 * 112.5)).abs() < 1e-12);
}
