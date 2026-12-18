//! Verificări de oțel și beton pentru piesele metalice (SR EN 1993-1-8, SR EN 1992-4 simplificat):
//! suduri de colț, T-stub (placa de bază întinsă), strivirea betonului, ancore din ETA.
//! Unități: N, mm, N/mm².

use serde::{Deserialize, Serialize};
use wc_connections::axial::GAMMA_M2;

pub const GAMMA_M0: f64 = 1.0;
/// γc pentru beton (SR EN 1992-1-1)
pub const GAMMA_C: f64 = 1.5;

/// Factorul de corelare βw (EN 1993-1-8 Tabel 4.1), după fu.
pub fn beta_w(f_u: f64) -> f64 {
    if f_u <= 360.0 {
        0.8
    } else if f_u <= 430.0 {
        0.85
    } else if f_u <= 490.0 {
        0.9
    } else {
        1.0
    }
}

/// Rezistența de calcul a sudurii de colț pe unitatea de lungime, metoda simplificată
/// (EN 1993-1-8 4.5.3.3): Fw,Rd = a · fu / (√3 · βw · γM2) [N/mm].
pub fn fillet_rd(a: f64, f_u: f64) -> f64 {
    a * f_u / (3f64.sqrt() * beta_w(f_u) * GAMMA_M2)
}

/// Forța pe unitatea de lungime într-o sudură dreaptă de lungime `l` încărcată cu o forță în
/// lungul ei `f_par`, una perpendiculară `f_perp` (în planul plăcii) și momentul `m` în planul
/// plăcii (distribuție elastică pe lungime) [N/mm].
pub fn weld_line_force(l: f64, f_par: f64, f_perp: f64, m: f64) -> f64 {
    if l <= 0.0 {
        return f64::INFINITY;
    }
    let w = l * l / 6.0;
    let par = f_par / l;
    let perp = f_perp.abs() / l + m.abs() / w;
    par.hypot(perp)
}

/// T-stub (EN 1993-1-8 6.2.4, Tabel 6.2): placa de bază întinsă, prinsă cu un rând de ancore la
/// distanța `m` de fața plăcii laterale (minus 0,8·a·√2) și `e` de marginea plăcii.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TStub {
    /// Rezistențele modurilor 1, 2, 3 [N]
    pub mode1: f64,
    pub mode2: f64,
    pub mode3: f64,
    pub f_t_rd: f64,
    pub m: f64,
    pub n: f64,
    pub l_eff: f64,
}

/// `l_eff` = lungimea efectivă (min. dintre lungimea aferentă și 2πm / 4m + 1,25e), `t` și `fy`
/// ale plăcii, `n_bolts` ancore pe rând, `ft_rd` capacitatea la întindere a unei ancore.
pub fn t_stub(l_eff: f64, t: f64, f_y: f64, m: f64, e: f64, n_bolts: usize, ft_rd: f64) -> TStub {
    let m = m.max(1.0);
    let n = e.min(1.25 * m).max(0.0);
    let mpl = 0.25 * l_eff * t * t * f_y / GAMMA_M0;
    let sum_ft = n_bolts as f64 * ft_rd;
    let mode1 = 4.0 * mpl / m;
    let mode2 = if n > 0.0 {
        (2.0 * mpl + n * sum_ft) / (m + n)
    } else {
        mode1
    };
    TStub {
        mode1,
        mode2,
        mode3: sum_ft,
        f_t_rd: mode1.min(mode2).min(sum_ft),
        m,
        n,
        l_eff,
    }
}

/// Lungimea efectivă a unui rând de ancore la capătul plăcii (mecanisme circulare / necirculare
/// pentru o ancoră exterioară, EN 1993-1-8 Tabel 6.6 simplificat), limitată la lățimea aferentă.
pub fn l_eff_row(m: f64, e: f64, tributary: f64) -> f64 {
    let lc = 2.0 * std::f64::consts::PI * m;
    let ln = 4.0 * m + 1.25 * e;
    lc.min(ln).min(tributary).max(1.0)
}

/// Rezistența de calcul la strivire a betonului sub placă fjd = βj · fcd, cu βj = 2/3 și
/// α = 1 (fără mărirea din aria de distribuție) [N/mm²].
pub fn f_jd(f_ck: f64) -> f64 {
    2.0 / 3.0 * f_ck / GAMMA_C
}

/// Lățimea de distribuție c în jurul plăcii verticale (EN 1993-1-8 6.2.5(4)) [mm].
pub fn bearing_c(t: f64, f_y: f64, fjd: f64) -> f64 {
    t * (f_y / (3.0 * fjd.max(1e-9) * GAMMA_M0)).sqrt()
}

/// Interacțiunea întindere–forfecare pentru ancore (SR EN 1992-4 7.2.3, (7.55) beton:
/// (N/NRd)^1,5 + (V/VRd)^1,5 ≤ 1).
pub fn anchor_interaction(n: f64, n_rd: f64, v: f64, v_rd: f64) -> f64 {
    let a = if n_rd > 0.0 {
        n.max(0.0) / n_rd
    } else {
        f64::INFINITY
    };
    let b = if v_rd > 0.0 {
        v.abs() / v_rd
    } else {
        f64::INFINITY
    };
    a.powf(1.5) + b.powf(1.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fillet_s235() {
        // a = 4, S235: 4·360/(√3·0,8·1,25) = 831 N/mm
        assert!((fillet_rd(4.0, 360.0) - 4.0 * 360.0 / (3f64.sqrt() * 0.8 * 1.25)).abs() < 1e-9);
        assert!((weld_line_force(100.0, 0.0, 1000.0, 0.0) - 10.0).abs() < 1e-12);
    }

    #[test]
    fn tstub_modes() {
        let t = t_stub(100.0, 10.0, 235.0, 40.0, 30.0, 1, 50_000.0);
        // Mpl = 0,25·100·100·235 = 587 500; mod 1 = 4·Mpl/m = 58 750
        assert!((t.mode1 - 58_750.0).abs() < 1e-6);
        assert!(t.f_t_rd <= t.mode3);
        assert!(t.mode2 < t.mode1);
    }
}
