//! Vibrațiile planșeului după EC5 7.3.3 (clădiri de locuit).

use wc_common::{v, CheckResult, GRAVITY};

use super::*;

/// f_mn = π/2·√(((EI)_l·(m/ℓ)⁴ + (EI)_b·(n/B)⁴)/μ), fără termenul de torsiune 2H (acoperitor).
/// ℓ, B [m], EI [Nm²/m], μ [kg/m²].
pub fn plate_modes(l: f64, b: f64, ei_l: f64, ei_b: f64, mu: f64, f_lim: f64) -> PlateModes {
    let f = |m: f64, n: f64| {
        std::f64::consts::FRAC_PI_2
            * ((ei_l * (m / l).powi(4) + ei_b * (n / b).powi(4)) / mu).sqrt()
    };
    let mut n40 = 0;
    for m in 1..=50 {
        if f(m as f64, 1.0) >= f_lim {
            break;
        }
        for n in 1..=500 {
            if f(m as f64, n as f64) >= f_lim {
                break;
            }
            n40 += 1;
        }
    }
    PlateModes {
        f11: f(1.0, 1.0),
        n40,
    }
}
/// b din a (EC5 Figura 7.2, dreapta recomandată prin punctele (0,5;150) (1;120) (2;80) (4;50)).
pub fn b_from_a(a: f64) -> f64 {
    wc_common::math::interp_table(&[(0.5, 150.0), (1.0, 120.0), (2.0, 80.0), (4.0, 50.0)], a)
}

/// Verificările la vibrații: frecvența fundamentală, săgeata sub 1 kN și viteza de răspuns la
/// impuls unitar. `ei_sum` [Nm²] și `sw_total` [kN/m] sunt ale unui interax `s` [m].
pub(super) fn check_vibration(
    inp: &FloorInput,
    vb: FloorVibration,
    s: f64,
    ei_sum: f64,
    sw_total: f64,
) -> VibrationResult {
    let l = inp.spans.iter().copied().fold(0.0, f64::max);
    let g_area: f64 = inp
        .loads
        .iter()
        .filter(|x| {
            inp.actions
                .get(x.action)
                .is_some_and(|a| a.kind.is_permanent())
        })
        .map(|x| x.value)
        .sum();
    let self_w = sw_total / s;
    let mass = (g_area + self_w) * 1000.0 / GRAVITY;
    let ei_l = ei_sum / s;
    let f1 = std::f64::consts::PI / (2.0 * l * l) * (ei_l / mass.max(1.0)).sqrt();
    // modelul de placă ortotropă rezemată pe contur (fără rigiditatea la torsiune H,
    // acoperitor): f_mn = π/2·√((EI)_l·(m/ℓ)⁴ + (EI)_b·(n/B)⁴)/√m
    let plate = (vb.width > 0.0 && vb.deck_ei > 0.0)
        .then(|| plate_modes(l, vb.width, ei_l, vb.deck_ei, mass.max(1.0), 40.0));
    let mut values = vec![
        v("m", mass, "kg/m²"),
        v("(EI)_l", ei_l / 1000.0, "kNm²/m"),
        v("ℓ", l, "m"),
        v("f₁", f1, "Hz"),
    ];
    if let Some(pm) = &plate {
        values.push(v("f₁ placă", pm.f11, "Hz"));
        values.push(v("moduri < 40 Hz (placă)", pm.n40 as f64, ""));
    }
    let mut checks = vec![CheckResult {
        reference: "EC5 7.3.3(1) · (7.5)".into(),
        title: "Frecvența fundamentală f₁ > 8 Hz (altfel investigații speciale)".into(),
        utilization: 8.0 / f1.max(1e-6),
        values,
    }];
    // săgeata sub 1 kN: grinda (grupul) cu repartiția transversală a plăcii
    // k_dist = max(0,38 − 0,08·ln(14·(EI)_b / s⁴); 0,30)
    let k_dist = (0.38 - 0.08 * (14.0 * vb.deck_ei / s.powi(4)).ln()).clamp(0.30, 1.0);
    let ei_joist = ei_sum; // un interax (grupul de la o îmbinare)
    let w = k_dist * 1000.0 * l.powi(3) / (48.0 * ei_joist) * 1000.0;
    checks.push(CheckResult {
        reference: "EC5 7.3.3(2) · (7.3), NB: a = 1,0…1,6 mm/kN".into(),
        title: "Săgeata sub forța concentrată F = 1 kN: w/F ≤ a".into(),
        utilization: w / vb.a,
        values: vec![
            v("k_dist", k_dist, ""),
            v("(EI)_b", vb.deck_ei, "Nm²/m"),
            v("w/F", w, "mm/kN"),
            v("a", vb.a, "mm/kN"),
        ],
    });
    let (mut vv, mut v_lim) = (None, None);
    if f1 > 8.0 && vb.width > 0.0 && vb.deck_ei > 0.0 {
        let b = vb.width;
        let n40 =
            (((40.0 / f1).powi(2) - 1.0).max(0.0) * (b / l).powi(4) * ei_l / vb.deck_ei).powf(0.25);
        let vel = 4.0 * (0.4 + 0.6 * n40) / (mass * b * l + 200.0);
        let bb = b_from_a(vb.a);
        let lim = bb.powf(f1 * vb.damping - 1.0);
        checks.push(CheckResult {
            reference: "EC5 7.3.3(2) · (7.4), (7.6), (7.7), Figura 7.2".into(),
            title: "Viteza de răspuns la impuls unitar: v ≤ b^(f₁ζ−1)".into(),
            utilization: vel / lim,
            values: vec![
                v("n₄₀", n40, ""),
                v("b (din a)", bb, ""),
                v("ζ", vb.damping, ""),
                v("v", vel * 1000.0, "mm/(Ns²)"),
                v("v_lim", lim * 1000.0, "mm/(Ns²)"),
            ],
        });
        vv = Some(vel);
        v_lim = Some(lim);
    }
    VibrationResult {
        mass,
        ei_l,
        f1,
        f1_plate: plate.as_ref().map(|p| p.f11),
        n40_plate: plate.as_ref().map(|p| p.n40),
        w,
        k_dist,
        v: vv,
        v_lim,
        checks,
    }
}
