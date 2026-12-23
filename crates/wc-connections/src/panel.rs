//! Plăci pe bază de lemn prinse cu cuie / șuruburi de un cadru de lemn (placarea pereților
//! timberframe): portanța locală a plăcii, kmod și capacitatea unei tije placă-lemn.
//!
//! - fh,k placaj (8.20): 0,11 · ρk · d^−0,3;
//! - fh,k OSB și PAL (8.22): 65 · d^−0,7 · t^0,1 (t = grosimea plăcii);
//! - kmod: SR EN 1995-1-1/A1 Tabel 3.1 (placaj ca lemnul masiv; OSB/3 doar în clasele 1 și 2);
//! - pentru o îmbinare între două materiale cu kmod diferit: kmod = √(kmod,1 · kmod,2) (2.3.2.1(4));
//! - tija lucrează într-o tăietură placă-lemn (8.6): t1 = grosimea plăcii, t2 = pătrunderea în lemn.
//!   Efectul de frânghie nu se ia în calcul (acoperitor).

use serde::{Deserialize, Serialize};
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_materials::coefficients::{k_mod, GAMMA_M_CONNECTIONS};
use wc_materials::{MaterialKind, StrengthClass};

use crate::capacity::{f_h_k, johansen, ShearCapacity, ShearConfig};
use crate::fastener::{Fastener, FastenerKind};

/// Materialul plăcii.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelKind {
    /// OSB/3 (EN 300)
    Osb3,
    /// Placaj (EN 636-1 / -2 / -3)
    Plywood,
}

impl PanelKind {
    pub fn label(self) -> &'static str {
        match self {
            PanelKind::Osb3 => "OSB/3",
            PanelKind::Plywood => "placaj",
        }
    }

    /// kmod, Tabel 3.1 (A1). OSB/3 nu e permis în clasa 3: `None`.
    pub fn k_mod(self, sc: ServiceClass, d: LoadDuration) -> Option<f64> {
        match self {
            PanelKind::Plywood => Some(k_mod(MaterialKind::Solid, sc, d)),
            PanelKind::Osb3 => wc_materials::panels::k_mod_osb3(sc, d),
        }
    }

    /// G mediu în planul plăcii [N/mm²].
    pub fn g_mean(self) -> f64 {
        match self {
            PanelKind::Osb3 => wc_materials::panels::OSB3_G_MEAN,
            PanelKind::Plywood => wc_materials::panels::PLYWOOD_G_MEAN,
        }
    }

    /// fh,k [N/mm²] pentru tija de diametru d [mm] în placa de grosime t [mm] și densitate ρk.
    pub fn f_h_k(self, d: f64, t: f64, rho_k: f64) -> f64 {
        match self {
            PanelKind::Plywood => 0.11 * rho_k * d.powf(-0.3),
            PanelKind::Osb3 => 65.0 * d.powf(-0.7) * t.powf(0.1),
        }
    }
}

/// Placa și tijele cu care e prinsă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sheathing {
    pub kind: PanelKind,
    /// Grosimea plăcii [mm]
    pub t: f64,
    /// ρk [kg/m³] (folosit la placaj; OSB nu depinde de densitate)
    #[serde(default = "default_rho")]
    pub rho_k: f64,
    pub fastener: Fastener,
}

impl Sheathing {
    /// fv,k pe grosime [N/mm²].
    pub fn f_v_k(&self) -> f64 {
        match self.kind {
            PanelKind::Osb3 => wc_materials::panels::osb3(self.t).f_v_k,
            PanelKind::Plywood => wc_materials::panels::PLYWOOD_F_V_K,
        }
    }
}

/// Capacitatea tijelor de pe marginile foilor se mărește cu 1,2 (EC5 9.2.4.2(5)).
pub const EDGE_FASTENER_FACTOR: f64 = 1.2;
/// Voalarea plăcii din forfecare: b_net / t ≤ 100 (EC5 9.2.4.2(11)).
pub const MAX_PANEL_SLENDERNESS: f64 = 100.0;

/// O foaie mai îngustă decât h/4 nu contravântuiește (EC5 9.2.4.2(2)).
pub fn sheet_counts(b: f64, h: f64) -> bool {
    b >= h / 4.0 - 1e-9
}

/// ci = b / b0 cu b0 = h/2, cel mult 1 (EC5 9.2.4.2(3)).
pub fn sheet_ci(b: f64, h: f64) -> f64 {
    let b0 = h / 2.0;
    if b >= b0 {
        1.0
    } else {
        b / b0
    }
}

/// Distanța maximă dintre tije pe marginile plăcii [mm] (EC5 10.8.2(1)).
pub fn max_edge_spacing(kind: FastenerKind) -> f64 {
    if kind == FastenerKind::Screw {
        200.0
    } else {
        150.0
    }
}

fn default_rho() -> f64 {
    400.0
}

/// Capacitatea unei tije placă-lemn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelFastenerCapacity {
    /// fh,k în placă și în lemn [N/mm²]
    pub f_h1: f64,
    pub f_h2: f64,
    /// Pătrunderea în lemn [mm]
    pub t2: f64,
    pub shear: ShearCapacity,
    /// Fv,Rk [N]
    pub f_v_rk: f64,
}

pub fn panel_fastener_capacity(s: &Sheathing, timber: StrengthClass) -> PanelFastenerCapacity {
    panel_fastener_capacity_rope(s, timber, false)
}

/// Ca [`panel_fastener_capacity`], opțional cu efectul de frânghie (EC5 8.2.2(2)): F_ax,Rk/4,
/// limitat la 15% (cuie netede) … 100% (șuruburi) din partea Johansen. F_ax,Rk = smulgerea din
/// lemn sau trecerea capului prin placă, luată cu ρk al lemnului (acoperitor față de OSB).
/// La șuruburile fără ETA trecerea capului se ia ca la cuiele cu profil (fhead,k = 9·(ρk/350)²).
pub fn panel_fastener_capacity_rope(
    s: &Sheathing,
    timber: StrengthClass,
    rope: bool,
) -> PanelFastenerCapacity {
    let f = &s.fastener;
    let d = f.d_ef();
    let f_h1 = s.kind.f_h_k(d, s.t, s.rho_k);
    let f_h2 = f_h_k(f, wc_common::units::in_kg_m3(timber.props().rho_k), 0.0);
    let t2 = (f.length - s.t).max(0.0);
    let fax = if rope {
        let rho = wc_common::units::in_kg_m3(timber.props().rho_k);
        let ax = crate::axial::axial_capacity(f, rho, rho, t2, s.t, 90.0, 2.5).f_ax_rk;
        // șuruburile fără ETA: formula EC5 (8.38) nu are trecerea capului prin placă; se ia ca
        // la cuiele cu profil, fhead,k = 9·(ρk/350)² N/mm² (8.3.2)
        if f.kind == crate::fastener::FastenerKind::Screw && !f.is_eta_screw() {
            ax.min(9.0 * (rho / 350.0).powi(2) * f.head_d().powi(2))
        } else {
            ax
        }
    } else {
        0.0
    };
    let shear = johansen(
        f,
        ShearConfig::TimberSingle {
            t1: s.t,
            t2,
            fh1: f_h1,
            fh2: f_h2,
        },
        fax,
    );
    PanelFastenerCapacity {
        f_h1,
        f_h2,
        t2,
        f_v_rk: shear.f_v_rk,
        shear,
    }
}

/// kmod al îmbinării placă-lemn: √(kmod,placă · kmod,lemn).
pub fn panel_joint_k_mod(kind: PanelKind, sc: ServiceClass, d: LoadDuration) -> Option<f64> {
    let kp = kind.k_mod(sc, d)?;
    let kt = k_mod(MaterialKind::Solid, sc, d);
    Some((kp * kt).sqrt())
}

/// Fv,Rd al unei tije [N].
pub fn panel_fastener_design(
    cap: &PanelFastenerCapacity,
    kind: PanelKind,
    sc: ServiceClass,
    d: LoadDuration,
) -> Option<f64> {
    Some(panel_joint_k_mod(kind, sc, d)? * cap.f_v_rk / GAMMA_M_CONNECTIONS)
}

/// Pătrunderea minimă a tijei în lemn (8.3.1.2(1): 8d la cuie cu profil, altfel 12d; 6d la
/// șuruburi).
pub fn panel_fastener_rules(s: &Sheathing, cap: &PanelFastenerCapacity) -> Vec<CheckResult> {
    use crate::fastener::FastenerKind;
    let d = s.fastener.d;
    let need = match s.fastener.kind {
        FastenerKind::NailRing => 8.0 * d,
        FastenerKind::Screw => 6.0 * d,
        _ => 12.0 * d,
    };
    vec![CheckResult {
        reference: "EC5 8.3.1.2(1)".into(),
        title: "Pătrunderea tijei în montant".into(),
        utilization: if cap.t2 > 0.0 {
            need / cap.t2
        } else {
            f64::INFINITY
        },
        values: vec![v("t2", cap.t2, "mm"), v("t2,min", need, "mm")],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fastener::FastenerKind;

    #[test]
    fn embedment_formulas() {
        // OSB 12 mm, cuie d = 2,8: 65 · 2,8^−0,7 · 12^0,1
        let osb = PanelKind::Osb3.f_h_k(2.8, 12.0, 0.0);
        assert!((osb - 65.0 * 2.8f64.powf(-0.7) * 12f64.powf(0.1)).abs() < 1e-12);
        let ply = PanelKind::Plywood.f_h_k(2.8, 12.0, 450.0);
        assert!((ply - 0.11 * 450.0 * 2.8f64.powf(-0.3)).abs() < 1e-12);
    }

    #[test]
    fn k_mod_osb_and_joint() {
        assert_eq!(
            PanelKind::Osb3.k_mod(ServiceClass::SC2, LoadDuration::Instantaneous),
            Some(0.9)
        );
        assert_eq!(
            PanelKind::Osb3.k_mod(ServiceClass::SC3, LoadDuration::ShortTerm),
            None
        );
        let k = panel_joint_k_mod(
            PanelKind::Osb3,
            ServiceClass::SC1,
            LoadDuration::Instantaneous,
        )
        .unwrap();
        assert!((k - 1.1).abs() < 1e-12);
        let k =
            panel_joint_k_mod(PanelKind::Osb3, ServiceClass::SC2, LoadDuration::ShortTerm).unwrap();
        assert!((k - (0.7f64 * 0.9).sqrt()).abs() < 1e-12);
    }

    #[test]
    fn nail_in_osb_order_of_magnitude() {
        // cui inelar 2,8×60 prin OSB 12 mm în C24: Fv,Rk ≈ 0,6 … 0,9 kN (valori uzuale)
        let s = Sheathing {
            kind: PanelKind::Osb3,
            t: 12.0,
            rho_k: 600.0,
            fastener: Fastener::new(FastenerKind::NailRing, 2.8, 60.0, 600.0),
        };
        let c = panel_fastener_capacity(&s, StrengthClass::C24);
        assert!(c.f_v_rk > 500.0 && c.f_v_rk < 1000.0, "{}", c.f_v_rk);
        assert!((c.t2 - 48.0).abs() < 1e-12);
    }
}
