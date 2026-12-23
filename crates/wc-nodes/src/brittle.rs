//! Cedările fragile ale lemnului din jurul grupului de tije: despicarea la forță perpendiculară pe
//! fibre (EC5 8.1.4) și ruperea în bloc / în fișă la capătul piesei (EC5 Anexa A, cu A1:2008).
//! Aceleași formule pentru calculul plan și pentru cel 3D.

use wc_common::{utilization, v, CheckResult};
use wc_connections::{fastener_shear, JointSpec, JointType};
use wc_materials::coefficients::GAMMA_M_CONNECTIONS;

use crate::geometry::P2;

/// Despicarea la forța perpendiculară pe fibre (EC5 8.1.4): `ys` = pozițiile tijelor pe y local,
/// `fy` = suma forțelor tijelor pe piesă pe y local [N], `share` = partea care trece printr-o
/// singură parte a îmbinării (0,5 la piesa continuă, 1 la capăt).
pub(crate) fn splitting(
    b: f64,
    h: f64,
    ys: impl Iterator<Item = f64>,
    fy: f64,
    share: f64,
    kmod: f64,
    name: &str,
) -> Option<CheckResult> {
    if fy.abs() <= 1e-6 || h <= 0.0 {
        return None;
    }
    // marginea solicitată: spre care împing tijele; he = de la ea la tija cea mai depărtată
    let s = fy.signum();
    let he = ys
        .map(|y| h / 2.0 - s * y)
        .fold(0.0, f64::max)
        .min(h * 0.999);
    let rk = 14.0 * b * (he / (1.0 - he / h)).sqrt();
    let rd = kmod * rk / GAMMA_M_CONNECTIONS;
    let fe = fy.abs() * share;
    Some(CheckResult::new_or_zero(
        "EC5 8.1.4 (8.4)",
        format!("Despicarea {name} (forță ⊥ fibre)"),
        utilization(fe, rd),
        vec![
            v("F_v,Ed", fe / 1000.0, "kN"),
            v("he", he, "mm"),
            v("h", h, "mm"),
            v("b", b, "mm"),
            v("F90,Rd", rd / 1000.0, "kN"),
        ],
    ))
}

/// Lungimile nete ale blocului: (L_net,v, L_net,t). Punctele sunt (distanța de la capăt, y).
fn net_lengths(pts: &[P2], d: f64) -> (f64, f64) {
    // rândurile paralele cu fibrele
    let mut ys: Vec<f64> = pts.iter().map(|p| p[1]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    let (Some(&y0), Some(&y1)) = (ys.first(), ys.last()) else {
        return (0.0, 0.0);
    };
    // planul de forfecare al unui rând de margine: de la capăt la ultima tijă, minus găurile
    let edge = |y: f64| {
        let row = pts.iter().filter(|p| (p[1] - y).abs() < 1.0);
        let (n, far) = row.fold((0.0, 0.0f64), |(n, far), p| (n + 1.0, far.max(p[0])));
        (far - (n - 0.5) * d).max(0.0)
    };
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

/// Ruperea în bloc sau în fișă la capătul piesei (EC5 Anexa A), la îmbinări oțel-lemn. `pts` =
/// tijele unei fețe, ca (distanța de la capăt, y); `n` = forța cu care tijele trag lemnul spre
/// capăt [N]; `faces` = câte fețe egale duc forța. `f_t0_k`, `f_v_k` în N/mm².
#[allow(clippy::too_many_arguments)]
pub(crate) fn block_shear(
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
    let (l_v, l_t) = net_lengths(pts, f.d);
    // (A.3), (A.6), (A.7): fișa are adâncimea t_ef, dată de modul de cedare al tijei
    let t_ef = match mode {
        'a' => Some(0.4 * t1),
        'b' => Some(1.4 * root.sqrt()),
        'e' | 'h' => Some(2.0 * root.sqrt()),
        'd' | 'g' => Some(t1 * ((2.0 + root / (t1 * t1).max(1e-9)).sqrt() - 1.0)),
        // c, f, j/l, k, m: blocul se rupe pe toată grosimea
        _ => None,
    };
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

#[cfg(test)]
mod tests {
    use super::*;
    use wc_common::ServiceClass;
    use wc_connections::{Fastener, FastenerKind, JointMember};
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
}
