//! Modulul de lunecare al tijelor (EC5 7.1, Tabel 7.1).

use crate::fastener::Fastener;

/// Kser pe tijă și pe plan de forfecare [N/mm].
///
/// - buloane, dorni, șuruburi, cuie în găuri pregătite: ρm^1,5·d / 23;
/// - cuie fără găuri: ρm^1,5·d^0,8 / 30;
/// - ρm = √(ρm1·ρm2) la lemn-lemn (7.1(2)); la oțel-lemn se ia ρm al lemnului și Kser × 2 (7.1(3)).
pub fn k_ser(f: &Fastener, rho_m1: f64, rho_m2: Option<f64>) -> f64 {
    let (rho, steel) = match rho_m2 {
        Some(r2) => ((rho_m1 * r2).sqrt(), false),
        None => (rho_m1, true),
    };
    let d = f.d_ef();
    let k = if f.kind.is_nail() && !f.predrilled {
        rho.powf(1.5) * d.powf(0.8) / 30.0
    } else {
        rho.powf(1.5) * d / 23.0
    };
    if steel {
        2.0 * k
    } else {
        k
    }
}

/// Kser pentru starea limită ultimă: Ku = 2/3·Kser (EC5 2.2.2(2)).
pub fn k_u(k_ser: f64) -> f64 {
    2.0 / 3.0 * k_ser
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FastenerKind;

    #[test]
    fn kser_bolt_c24() {
        // M12, C24 ρm 420: 420^1,5·12/23 = 4491 N/mm
        let b = Fastener::bolt(12.0, 400.0);
        let k = k_ser(&b, 420.0, Some(420.0));
        assert!((k - 420f64.powf(1.5) * 12.0 / 23.0).abs() < 1e-9);
        assert!((k_ser(&b, 420.0, None) - 2.0 * k).abs() < 1e-9);
    }

    #[test]
    fn kser_nail() {
        let n = Fastener::new(FastenerKind::NailRing, 4.0, 60.0, 600.0);
        let k = k_ser(&n, 420.0, Some(420.0));
        assert!((k - 420f64.powf(1.5) * 4f64.powf(0.8) / 30.0).abs() < 1e-9);
    }
}
