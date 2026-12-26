//! Ruperea lemnului de la capătul piesei, în dreptul unui grup de tije care trage spre capăt, la
//! îmbinările oțel-lemn (EC5 Anexa A, cu A1:2008): ruperea în bloc sau în fișă și forfecarea
//! fiecărui rând. Aceleași formule pentru îmbinarea simplă și pentru nodurile cu mai multe piese.

use wc_common::{utilization, v, CheckResult};
use wc_materials::coefficients::GAMMA_M_CONNECTIONS;

use crate::joint::{fastener_shear, JointSpec, JointType};

/// Un punct în planul îmbinării: (distanța de la capătul piesei, y) [mm].
pub type P2 = [f64; 2];

/// Rândurile paralele cu fibrele: y-ul fiecăruia.
fn rows(pts: &[P2]) -> Vec<f64> {
    let mut ys: Vec<f64> = pts.iter().map(|p| p[1]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    ys
}

/// Planul de forfecare al unui rând: de la capăt la ultima tijă, minus găurile.
fn row_length(pts: &[P2], y: f64, d: f64) -> f64 {
    let row = pts.iter().filter(|p| (p[1] - y).abs() < 1.0);
    let (n, far) = row.fold((0.0, 0.0f64), |(n, far), p| (n + 1.0, far.max(p[0])));
    (far - (n - 0.5) * d).max(0.0)
}

/// Lungimile nete ale blocului: (L_net,v, L_net,t). Punctele sunt (distanța de la capăt, y).
fn net_lengths(pts: &[P2], d: f64) -> (f64, f64) {
    let ys = rows(pts);
    let (Some(&y0), Some(&y1)) = (ys.first(), ys.last()) else {
        return (0.0, 0.0);
    };
    let edge = |y: f64| row_length(pts, y, d);
    // planul întins: cea mai plină coloană. La găurile decalate rândurile de margine pot lipsi
    // din coloană, deci golurile ei se scad întregi.
    let column = pts
        .iter()
        .map(|p| pts.iter().filter(|q| (q[0] - p[0]).abs() < d).count())
        .max()
        .unwrap_or(1);
    let holes = if column >= ys.len() {
        ys.len() - 1
    } else {
        column
    };
    (edge(y0) + edge(y1), (y1 - y0 - holes as f64 * d).max(0.0))
}

/// Grosimea pe care se rupe lemnul: t1 pe fiecare bloc, câte blocuri are o față și adâncimea
/// fișei t_ef (`None` = blocul se rupe pe toată grosimea).
struct Depth {
    t1: f64,
    blocks: f64,
    t_ef: Option<f64>,
}

/// `None` la îmbinările lemn pe lemn (Anexa A e pentru oțel-lemn).
fn depth(js: &JointSpec) -> Option<Depth> {
    let fs = fastener_shear(js, 0.0, 0.0);
    // t1: grosimea lemnului sau adâncimea de pătrundere, pe fiecare bloc
    let (t1, blocks) = match js.joint {
        JointType::SteelSingle { .. } => (fs.t1, 1.0),
        JointType::SteelCenter { .. } => (fs.t1, 2.0),
        JointType::SteelOuter { .. } => (fs.t2, 1.0),
        _ => return None,
    };
    let f = &js.fastener;
    let mode = fs
        .cap
        .modes
        .iter()
        .min_by(|a, b| a.value.total_cmp(&b.value))
        .and_then(|m| m.name.chars().rev().nth(1))
        .unwrap_or('b');
    let root = f.m_y_rk() / (fs.fh1.max(1e-9) * f.d_ef());
    // (A.3), (A.6), (A.7): fișa are adâncimea t_ef, dată de modul de cedare al tijei
    let t_ef = match mode {
        'a' => Some(0.4 * t1),
        'b' => Some(1.4 * root.sqrt()),
        'e' | 'h' => Some(2.0 * root.sqrt()),
        'd' | 'g' => Some(t1 * ((2.0 + root / (t1 * t1).max(1e-9)).sqrt() - 1.0)),
        // c, f, j/l, k, m: blocul se rupe pe toată grosimea
        _ => None,
    };
    Some(Depth { t1, blocks, t_ef })
}

/// Ruperea în bloc sau în fișă la capătul piesei (EC5 Anexa A), la îmbinări oțel-lemn. `pts` =
/// tijele unei fețe, ca (distanța de la capăt, y); `n` = forța cu care tijele trag lemnul spre
/// capăt [N]; `faces` = câte fețe egale duc forța. `f_t0_k`, `f_v_k` în N/mm².
#[allow(clippy::too_many_arguments)]
pub fn block_shear(
    js: &JointSpec,
    pts: &[P2],
    n: f64,
    faces: f64,
    f_t0_k: f64,
    f_v_k: f64,
    kmod: f64,
    title: impl Into<String>,
) -> Option<CheckResult> {
    if n <= 1e-6 || pts.is_empty() {
        return None;
    }
    let Depth { t1, blocks, t_ef } = depth(js)?;
    let (l_v, l_t) = net_lengths(pts, js.fastener.d);
    let k = blocks * faces;
    let a_t = l_t * t1 * k;
    let a_v = match t_ef {
        Some(t) => l_v / 2.0 * (l_t + 2.0 * t),
        None => l_v * t1,
    } * k;
    let rd = kmod * (1.5 * a_t * f_t0_k).max(0.7 * a_v * f_v_k) / GAMMA_M_CONNECTIONS;
    let mut vals = vec![
        v("N", n / 1000.0, "kN"),
        v("L_net,t", l_t, "mm"),
        v("L_net,v", l_v, "mm"),
        v("t1", t1, "mm"),
    ];
    if let Some(t) = t_ef {
        vals.push(v("t_ef", t, "mm"));
    }
    vals.extend([
        v("A_net,t", a_t, "mm²"),
        v("A_net,v", a_v, "mm²"),
        v("F_bs,Rd", rd / 1000.0, "kN"),
    ]);
    Some(CheckResult::new_or_zero(
        "EC5 Anexa A (A.1)",
        title,
        utilization(n, rd),
        vals,
    ))
}

/// Forfecarea în rând: fiecare rând de tije își smulge fâșia lui de lemn spre capăt, pe cele două
/// plane de lângă rând (adâncimea t_ef sau toată grosimea, ca la bloc). Anexa A scrie doar blocul
/// întreg, cu `max(întindere; forfecare)`; când planul întins e mare, rândurile pot ceda fiecare
/// înaintea blocului, așa că termenul de forfecare din (A.1) se aplică aici pe fiecare rând.
/// `None` la un singur rând (e chiar blocul) și la îmbinările lemn pe lemn.
pub fn row_shear(
    js: &JointSpec,
    pts: &[P2],
    n: f64,
    faces: f64,
    f_v_k: f64,
    kmod: f64,
    title: impl Into<String>,
) -> Option<CheckResult> {
    if n <= 1e-6 {
        return None;
    }
    let ys = rows(pts);
    if ys.len() < 2 {
        return None;
    }
    let Depth { t1, blocks, t_ef } = depth(js)?;
    let d = js.fastener.d;
    let l_v: f64 = ys.iter().map(|y| 2.0 * row_length(pts, *y, d)).sum();
    let t = t_ef.unwrap_or(t1);
    let a_v = l_v * t * blocks * faces;
    let rd = kmod * 0.7 * a_v * f_v_k / GAMMA_M_CONNECTIONS;
    Some(CheckResult::new_or_zero(
        "pe fiecare rând, după EC5 Anexa A (A.1)",
        title,
        utilization(n, rd),
        vec![
            v("N", n / 1000.0, "kN"),
            v("rânduri", ys.len() as f64, ""),
            v("ΣL_net,v", l_v, "mm"),
            v(if t_ef.is_some() { "t_ef" } else { "t1" }, t, "mm"),
            v("A_net,v", a_v, "mm²"),
            v("F_rs,Rd", rd / 1000.0, "kN"),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fastener, FastenerKind, JointMember};
    use wc_common::ServiceClass;
    use wc_materials::StrengthClass;

    fn spec(joint: JointType, fastener: Fastener, t: f64) -> JointSpec {
        JointSpec {
            joint,
            fastener,
            member1: JointMember {
                material: StrengthClass::C24,
                t,
                h: 160.0,
            },
            member2: None,
            angle_deg: 0.0,
            both_faces: false,
            rows: 1,
            per_row: 1,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            service_class: ServiceClass::SC2,
            seismic: false,
            member2_end: false,
            skip_spacing: true,
            strap: None,
            end_tearing: false,
        }
    }
    fn grid(s0: f64, a1: f64, n: usize, ys: &[f64]) -> Vec<P2> {
        ys.iter()
            .flat_map(|&y| (0..n).map(move |i| [s0 + i as f64 * a1, y]))
            .collect()
    }
    fn val(c: &CheckResult, name: &str) -> f64 {
        c.values.iter().find(|x| x.symbol == name).unwrap().value
    }

    #[test]
    fn lengths_of_a_regular_grid() {
        // a3 = 80, 3 tije la 60, d = 12: l_v = 80 + 120 − 2,5·12 = 170 pe rând; l_t = 50 − 12
        let (lv, lt) = net_lengths(&grid(80.0, 60.0, 3, &[-25.0, 25.0]), 12.0);
        assert!((lv - 340.0).abs() < 1e-9 && (lt - 38.0).abs() < 1e-9);
        // un singur rând: două plane de forfecare lângă el, fără plan întins
        let (lv, lt) = net_lengths(&grid(80.0, 60.0, 3, &[0.0]), 12.0);
        assert!((lv - 340.0).abs() < 1e-9 && lt == 0.0);
    }

    #[test]
    fn staggered_holes_count_the_fullest_column() {
        // plăcuță perforată: coloane la 20 mm, decalate cu 10 pe y, d = 4
        let mut pts = grid(60.0, 40.0, 2, &[0.0, 20.0, 40.0]);
        pts.extend(grid(80.0, 40.0, 2, &[10.0, 30.0, 50.0]));
        let (lv, lt) = net_lengths(&pts, 4.0);
        // y de la 0 la 50, trei găuri în coloană
        assert!((lt - 38.0).abs() < 1e-9, "{lt}");
        assert!((lv - (100.0 - 6.0 + 120.0 - 6.0)).abs() < 1e-9, "{lv}");
    }

    #[test]
    fn thin_plate_with_nails_uses_penetration_and_1_4() {
        // cui 4×50 prin placă de 1,5 mm: t1 = 48,5 mm, modul (b), t_ef = 1,4·√(My/(fh·d))
        let f = Fastener::new(FastenerKind::NailSmooth, 4.0, 50.0, 600.0);
        let js = spec(JointType::SteelSingle { plate_t: 1.5 }, f, 120.0);
        let c = block_shear(
            &js,
            &grid(60.0, 40.0, 4, &[-20.0, 0.0, 20.0]),
            5000.0,
            1.0,
            14.5,
            4.0,
            0.9,
            "",
        )
        .unwrap();
        // My = 0,3·600·4^2,6 = 6616 Nmm, fh = 0,082·350·4^−0,3 = 18,94 → t_ef = 1,4·9,346
        assert!((val(&c, "t_ef") - 13.08).abs() < 0.05, "{c:?}");
        assert!((val(&c, "t1") - 48.5).abs() < 0.01, "{c:?}");
        // l_t = 40 − 2·4 = 32; l_v = 2·(180 − 3,5·4) = 332
        let at = 32.0 * 48.5;
        let av: f64 = 332.0 / 2.0 * (32.0 + 2.0 * 13.08);
        let rd = 0.9 * (1.5 * at * 14.5f64).max(0.7 * av * 4.0) / 1.3 / 1000.0;
        assert!((val(&c, "F_bs,Rd") - rd).abs() < 0.01, "{rd} {c:?}");
    }

    #[test]
    fn dowels_and_slot_plate_have_two_blocks() {
        let f = Fastener::new(FastenerKind::Dowel, 12.0, 0.0, 510.0);
        let js = spec(JointType::SteelCenter { plate_t: 8.0 }, f, 160.0);
        let pts = grid(90.0, 60.0, 3, &[-24.0, 24.0]);
        let c = block_shear(&js, &pts, 5e4, 1.0, 14.5, 4.0, 0.8, "").unwrap();
        let t1 = val(&c, "t1");
        assert!((val(&c, "A_net,t") - 2.0 * t1 * 36.0).abs() < 0.1, "{c:?}");
        // buloane prin toată piesa: fără t_ef, forfecarea pe grosimea întreagă
        let js = spec(
            JointType::SteelOuter { plate_t: 12.0 },
            Fastener::bolt(12.0, 800.0),
            100.0,
        );
        let c = block_shear(&js, &pts, 5e4, 1.0, 14.5, 4.0, 0.8, "").unwrap();
        assert!(c.values.iter().all(|x| x.symbol != "t_ef"));
        assert!((val(&c, "A_net,v") - 100.0 * val(&c, "L_net,v")).abs() < 0.1);
    }

    #[test]
    fn rows_far_apart_fail_one_by_one() {
        // două rânduri la 120 mm: planul întins e mare, deci blocul ține; rândurile cedează întâi
        let js = spec(
            JointType::SteelOuter { plate_t: 8.0 },
            Fastener::bolt(12.0, 800.0),
            100.0,
        );
        let pts = grid(90.0, 60.0, 3, &[-60.0, 60.0]);
        let block = block_shear(&js, &pts, 5e4, 1.0, 14.5, 4.0, 0.8, "").unwrap();
        let row = row_shear(&js, &pts, 5e4, 1.0, 4.0, 0.8, "").unwrap();
        // pe rând: 90 + 120 − 2,5·12 = 180 mm, două plane, două rânduri
        assert!((val(&row, "ΣL_net,v") - 720.0).abs() < 1e-9, "{row:?}");
        let rd = 0.8 * 0.7 * 720.0 * 100.0 * 4.0 / 1.3 / 1000.0;
        assert!((val(&row, "F_rs,Rd") - rd).abs() < 1e-6);
        assert!(row.utilization > block.utilization);
        // un singur rând e chiar blocul
        assert!(row_shear(&js, &grid(90.0, 60.0, 3, &[0.0]), 5e4, 1.0, 4.0, 0.8, "").is_none());
    }
}
