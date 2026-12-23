//! Secțiuni din mai multe piese identice: distanțate cu fururi ([`crate::spaced`], EC5 C.3) sau
//! alăturate și prinse mecanic ([`crate::joined`], EC5 C.2). Partea comună pentru verificări.

use crate::joined::JoinedPieces;
use crate::spaced::SpacedColumn;
use crate::uls::{buckling_at, DesignForces, DesignStrengths, MemberDesign};
use wc_common::units::{in_kn, in_knm, in_mm, in_n_mm2};
use wc_common::{v, CheckResult, LoadDuration, Value};
use wc_materials::coefficients as coef;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuiltUp {
    Spaced(SpacedColumn),
    Joined(JoinedPieces),
}

impl From<SpacedColumn> for BuiltUp {
    fn from(c: SpacedColumn) -> Self {
        BuiltUp::Spaced(c)
    }
}

impl From<JoinedPieces> for BuiltUp {
    fn from(c: JoinedPieces) -> Self {
        BuiltUp::Joined(c)
    }
}

impl BuiltUp {
    pub fn n(&self) -> usize {
        match self {
            BuiltUp::Spaced(c) => c.n,
            BuiltUp::Joined(c) => c.n,
        }
    }
    pub fn lambda_ef(&self, l: f64, duration: LoadDuration) -> f64 {
        match self {
            BuiltUp::Spaced(c) => c.lambda_ef(l, duration),
            BuiltUp::Joined(c) => c.lambda_ef(l, duration),
        }
    }
    pub(crate) fn lambda_values(&self, l: f64, duration: LoadDuration) -> Vec<Value> {
        match self {
            BuiltUp::Spaced(c) => c.lambda_values(l, duration),
            BuiltUp::Joined(c) => c.lambda_values(l, duration),
        }
    }
    /// Tensiunea maximă din M_z [N·mm] și V_y [N]; `l` = lungimea de flambaj pe direcția z [mm]
    pub fn bending_stress(&self, m_z: f64, v_y: f64, l: f64, duration: LoadDuration) -> f64 {
        match self {
            BuiltUp::Spaced(c) => c.bending_stress(m_z, v_y),
            BuiltUp::Joined(c) => c.bending_stress(m_z, l, duration),
        }
    }
    /// Tensiunea medie din M_z [N·mm] în piesa de margine
    pub fn outer_stress(&self, m_z: f64, l: f64, duration: LoadDuration) -> f64 {
        match self {
            BuiltUp::Spaced(c) => c.outer_stress(m_z),
            BuiltUp::Joined(c) => c.outer_stress(m_z, l, duration),
        }
    }
    /// Factorul momentului critic de deversare față de o piesă singură
    pub(crate) fn ltb_factor(&self, l: f64, duration: LoadDuration) -> f64 {
        match self {
            BuiltUp::Spaced(_) => 1.0,
            BuiltUp::Joined(c) => c.ltb_factor(l, duration),
        }
    }
    /// Referința și titlul verificării la flambaj pe direcția pieselor
    pub(crate) fn buckling_label(&self) -> (&'static str, &'static str) {
        match self {
            BuiltUp::Spaced(_) => (
                "EC5 C.3.2 (C.10), 6.3.2 (6.24)",
                "Flambaj pe direcția distanței dintre piese (cu încovoiere)",
            ),
            BuiltUp::Joined(_) => (
                "EC5 C.2.1 (C.3), Anexa B, 6.3.2 (6.24)",
                "Flambaj pe direcția în care sunt alăturate piesele (cu încovoiere)",
            ),
        }
    }
    pub(crate) fn checks(
        &self,
        m: &MemberDesign,
        f: &DesignForces,
        d: &DesignStrengths,
        duration: LoadDuration,
    ) -> Vec<CheckResult> {
        match self {
            BuiltUp::Spaced(c) => c.checks(m, f, d, duration),
            BuiltUp::Joined(c) => c.checks(m, f, d, duration),
        }
    }
}

/// Piesa de margine luată singură: `axial` = tensiunea medie din M_z, `own` = cea din încovoierea ei
/// proprie [N/mm²], `l1` = lungimea dintre prinderi [mm].
#[allow(clippy::too_many_arguments)]
pub(crate) fn outer_piece_check(
    m: &MemberDesign,
    f: &DesignForces,
    d: &DesignStrengths,
    n: usize,
    axial: f64,
    own: f64,
    l1: f64,
    title: &str,
) -> CheckResult {
    let (t, h) = (in_mm(m.section.b), in_mm(m.section.h));
    let sn = in_kn(f.n) * 1e3 / (n as f64 * t * h);
    let (fc, ft) = (in_n_mm2(d.f_c0_d), in_n_mm2(d.f_t0_d));
    let wy = n as f64 * t * h * h / 6.0;
    let ry = in_knm(f.m_y).abs() * 1e6 / wy / in_n_mm2(d.f_m_y_d);
    let rz = own / in_n_mm2(d.f_m_z_d);
    let km = coef::K_M_RECT;
    // piesa comprimată: flambaj în planul lui h pe toată lungimea, între prinderi pe ℓ₁
    let p = m.material.props();
    let kc = |l: f64, dim: f64| {
        let lam = 12f64.sqrt() * l / dim;
        buckling_at(m.material.kind(), p.f_c0_k, p.e0_05, lam).k_c
    };
    let len = |x: Option<wc_common::units::Length>| x.map_or(0.0, in_mm);
    let kc_y = kc(len(m.stability.l_ef_y), h);
    let kc_1 = kc(l1.min(len(m.stability.l_ef_z)), t);
    let comp = (axial - sn).max(0.0);
    let tens = (axial + sn).max(0.0);
    let uc = (comp / (kc_y * fc) + ry + km * rz).max(comp / (kc_1 * fc) + km * ry + rz);
    let ut = tens / ft + (ry + km * rz).max(km * ry + rz);
    let mut vals = vec![
        v("σN,d", sn, "N/mm²"),
        v("σMz,d", axial, "N/mm²"),
        v("σm,z,d", own, "N/mm²"),
    ];
    if uc >= ut {
        vals.extend([
            v("kc,y", kc_y, "-"),
            v("kc,1", kc_1, "-"),
            v("fc,0,d", fc, "N/mm²"),
        ]);
    } else {
        vals.push(v("ft,0,d", ft, "N/mm²"));
    }
    CheckResult::new(
        if uc >= ut {
            "EC5 6.3.2 (6.23)/(6.24) pe o piesă"
        } else {
            "EC5 6.2.3 (6.17)/(6.18) pe o piesă"
        },
        title,
        uc.max(ut),
        vals,
    )
}
