//! Cedările fragile ale lemnului din jurul grupului de tije: despicarea la forță perpendiculară pe
//! fibre (EC5 8.1.4). Ruperea în bloc / în fișă și forfecarea în rând de la capătul piesei (EC5
//! Anexa A) sunt în `wc_connections::block`, aceleași pentru îmbinarea simplă și pentru noduri.

use wc_common::{utilization, v, CheckResult};
use wc_materials::coefficients::GAMMA_M_CONNECTIONS;

pub(crate) use wc_connections::block::{block_shear, row_shear};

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
