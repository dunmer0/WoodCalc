//! Piese alăturate prinse mecanic (cuie, șuruburi, buloane): SR EN 1995-1-1 Anexa C.2, cu
//! rigiditatea efectivă din Anexa B.
//!
//! Secțiunea are n piese identice de grosime `t` și lățime `h`, față în față, prinse la pasul `s`.
//! În planul lui `h` piesele lucrează independent (capacitatea e suma lor). Pe direcția
//! grosimii, prinderea lunecă și secțiunea e între „n piese nelegate” și „una lipită”:
//! - λ_ef = ℓ·√(A_tot/I_ef) (C.3), I_ef = (EI)_ef/E_mean (C.4);
//! - V_d din (C.5), la care se adună V_y din calculul static;
//! - forța pe tijă din fluxul de lunecare de pe planul cel mai solicitat (B.10).
//!
//! (EI)_ef: Anexa B rezolvă două sau trei părți pentru o încărcare sinusoidală pe lungimea ℓ. Aici
//! aceleași ecuații se rezolvă pentru orice n: cu Q_k = forța adunată în primele k piese (pe
//! unitatea de curbură), la fiecare plan k
//!   (π/ℓ)²·Q_k·s/K + (2·Q_k − Q_{k−1} − Q_{k+1})/(E·A) = t,   (EI)_ef = n·E·I + t·Σ Q_k;
//! la 2 și 3 piese rezultatul e cel din (B.1)–(B.6).
//!
//! K = K_u = 2/3·K_ser la SLU (2.2.2(2)). Fluajul (2.3.2.2): E/(1+ψ₂·k_def) și
//! K/(1+ψ₂·2·k_def), cu ψ₂ = 1 la durată permanentă și lungă, 0,4 la medie, 0 la scurtă și
//! instantanee (ca la Tabelul C.1, durata combinației ține loc de ψ₂ al acțiunii predominante).
//!
//! Unități: N, mm, N/mm².

use crate::builtup::outer_piece_check;
use crate::uls::{buckling_at, DesignForces, DesignStrengths, MemberDesign};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use wc_common::units::{in_kn, in_knm, in_mm};
use wc_common::{v, CheckResult, LoadDuration, Value};

/// Alcătuirea secțiunii. Dimensiuni în mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JoinedPieces {
    pub n: usize,
    /// Grosimea unei piese, pe direcția în care sunt alăturate
    pub t: f64,
    pub h: f64,
    /// Pasul tijelor în lungul piesei
    pub step: f64,
    /// Rânduri de tije pe fiecare plan
    pub rows: usize,
    /// K_ser al unei tije pe un plan [N/mm]
    pub k_ser: f64,
    /// E_mean [N/mm²]
    pub e: f64,
    /// k_def al lemnului
    pub kdef: f64,
}

/// Rigiditatea efectivă pe o lungime.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stiffness {
    /// I_ef [mm⁴]
    i_ef: f64,
    /// Q/E pe planul cel mai solicitat și pe primul plan (= partea piesei de margine) [mm³]
    q_max: f64,
    q_outer: f64,
}

/// Forța din prindere pentru o combinație [N].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlipForce {
    pub v_d: f64,
    pub v_y: f64,
    /// Forța pe o tijă, pe planul cel mai solicitat
    pub f: f64,
}

/// ψ₂ pentru starea finală, după durata combinației
fn creep(duration: LoadDuration) -> f64 {
    match duration {
        LoadDuration::Permanent | LoadDuration::LongTerm => 1.0,
        LoadDuration::MediumTerm => 0.4,
        LoadDuration::ShortTerm | LoadDuration::Instantaneous => 0.0,
    }
}

impl JoinedPieces {
    pub fn area(&self) -> f64 {
        self.n as f64 * self.t * self.h
    }
    /// Suma pieselor nelegate
    fn i_own(&self) -> f64 {
        self.n as f64 * self.h * self.t.powi(3) / 12.0
    }
    /// Secțiunea lipită
    fn i_glued(&self) -> f64 {
        self.h * (self.n as f64 * self.t).powi(3) / 12.0
    }
    /// Lungimea dintre două tije, împărțită pe rânduri (B.1.3)
    fn s_ef(&self) -> f64 {
        self.step / self.rows.max(1) as f64
    }
    /// Raportul K/E al unei tije [mm]
    fn slip_ratio(&self, duration: LoadDuration, ultimate: bool) -> f64 {
        let psi = creep(duration);
        let k = if ultimate { 2.0 / 3.0 } else { 1.0 } * self.k_ser / (1.0 + psi * 2.0 * self.kdef);
        k / (self.e / (1.0 + psi * self.kdef))
    }
    fn stiffness(&self, l: f64, k_e: f64) -> Stiffness {
        let own = self.i_own();
        let planes = self.n.saturating_sub(1);
        if planes == 0 || l <= 0.0 || k_e <= 0.0 {
            return Stiffness {
                i_ef: own,
                q_max: 0.0,
                q_outer: 0.0,
            };
        }
        // sistemul tridiagonal, cu Q/E ca necunoscute
        let a = self.t * self.h;
        let off = -1.0 / a;
        let diag = (PI / l).powi(2) * self.s_ef() / k_e + 2.0 / a;
        let (mut c, mut d) = (vec![0.0; planes], vec![0.0; planes]);
        for k in 0..planes {
            let (pc, pd) = if k == 0 {
                (0.0, 0.0)
            } else {
                (c[k - 1], d[k - 1])
            };
            let den = diag - off * pc;
            c[k] = off / den;
            d[k] = (self.t - off * pd) / den;
        }
        for k in (0..planes - 1).rev() {
            d[k] -= c[k] * d[k + 1];
        }
        Stiffness {
            i_ef: own + self.t * d.iter().sum::<f64>(),
            q_max: d.iter().cloned().fold(0.0, f64::max),
            q_outer: d[0],
        }
    }
    fn uls(&self, l: f64, duration: LoadDuration) -> Stiffness {
        self.stiffness(l, self.slip_ratio(duration, true))
    }
    /// I_ef la SLU pe lungimea `l` [mm⁴]
    pub fn i_ef(&self, l: f64, duration: LoadDuration) -> f64 {
        self.uls(l, duration).i_ef
    }
    /// λ_ef (C.3)
    pub fn lambda_ef(&self, l: f64, duration: LoadDuration) -> f64 {
        l * (self.area() / self.i_ef(l, duration)).sqrt()
    }
    pub fn lambda_values(&self, l: f64, duration: LoadDuration) -> Vec<Value> {
        let i = self.i_ef(l, duration);
        vec![
            v("s", self.s_ef(), "mm"),
            v("Kser", self.k_ser, "N/mm"),
            v("Ief", i / 1e4, "cm⁴"),
            v("Ief/Ilipit", i / self.i_glued(), "-"),
        ]
    }
    /// De câte ori crește momentul critic de deversare față de piesele nelegate: M_cr ~ √(I_z·I_tor),
    /// cu I_tor suma pieselor
    pub fn ltb_factor(&self, l: f64, duration: LoadDuration) -> f64 {
        (self.i_ef(l, duration) / self.i_own()).sqrt()
    }
    /// Tensiunile din M_z [N·mm] în piesa de margine: (axială medie, din încovoierea proprie)
    fn stresses(&self, m_z: f64, l: f64, duration: LoadDuration) -> (f64, f64) {
        let k = self.uls(l, duration);
        let c = m_z.abs() / k.i_ef;
        (c * k.q_outer / (self.t * self.h), c * self.t / 2.0)
    }
    /// Tensiunea maximă din M_z, la marginea secțiunii [N/mm²]
    pub fn bending_stress(&self, m_z: f64, l: f64, duration: LoadDuration) -> f64 {
        let (a, b) = self.stresses(m_z, l, duration);
        a + b
    }
    /// Tensiunea medie din M_z în piesa de margine [N/mm²]
    pub fn outer_stress(&self, m_z: f64, l: f64, duration: LoadDuration) -> f64 {
        self.stresses(m_z, l, duration).0
    }
    /// Pentru calculul static: (I lipit, rigiditatea la forfecare S [N]) cu care o bară simplu
    /// rezemată de lungime `l` are exact I_ef. Pe lungimi mai scurte rigiditatea iese mai mică
    /// decât cea reală, deci acoperitor.
    pub fn frame_stiffness(&self, l: f64, ultimate: bool) -> (f64, f64) {
        let (full, ef) = (
            self.i_glued(),
            self.stiffness(l, self.slip_ratio(LoadDuration::ShortTerm, ultimate))
                .i_ef,
        );
        let flex = l * l / (PI * PI * self.e) * (1.0 / ef - 1.0 / full).max(1e-18);
        (full, 1.0 / flex)
    }

    pub fn slip_force(
        &self,
        m: &MemberDesign,
        f: &DesignForces,
        duration: LoadDuration,
    ) -> SlipForce {
        let l = m.stability.effective(m.section.h).l_ef_z.map_or(0.0, in_mm);
        let v_d = design_shear(m, f, self.lambda_ef(l, duration));
        let v_y = in_kn(f.v_y).abs() * 1e3;
        let k = self.uls(l, duration);
        SlipForce {
            v_d,
            v_y,
            f: k.q_max / k.i_ef * self.s_ef() * (v_d + v_y),
        }
    }

    pub(crate) fn checks(
        &self,
        m: &MemberDesign,
        f: &DesignForces,
        d: &DesignStrengths,
        duration: LoadDuration,
    ) -> Vec<CheckResult> {
        let mz = in_knm(f.m_z).abs() * 1e6;
        if mz <= 1.0 {
            return Vec::new();
        }
        let l = m.stability.l_ef_z.map_or(0.0, in_mm);
        let (axial, own) = self.stresses(mz, l, duration);
        vec![outer_piece_check(
            m,
            f,
            d,
            self.n,
            axial,
            own,
            self.step,
            "Piesa cea mai solicitată din Mz",
        )]
    }
}

/// V_d (C.5) [N], din forța de compresiune și λ_ef
pub(crate) fn design_shear(m: &MemberDesign, f: &DesignForces, lam: f64) -> f64 {
    let fc = (-in_kn(f.n)).max(0.0) * 1e3;
    let p = m.material.props();
    let kc = buckling_at(m.material.kind(), p.f_c0_k, p.e0_05, lam).k_c;
    fc / kc
        * if lam < 30.0 {
            1.0 / 120.0
        } else if lam < 60.0 {
            lam / 3600.0
        } else {
            1.0 / 60.0
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jointed::{JointedBeam, Layer, Link, SlipState};
    use crate::{check_built_up, check_member, BuiltUp, Stability};
    use wc_common::units::{kn, knm, m};
    use wc_common::ServiceClass;
    use wc_materials::{RectSection, StrengthClass};

    const SHORT: LoadDuration = LoadDuration::ShortTerm;
    const PERM: LoadDuration = LoadDuration::Permanent;

    fn pcs(n: usize) -> JoinedPieces {
        JoinedPieces {
            n,
            t: 50.0,
            h: 200.0,
            step: 150.0,
            rows: 2,
            k_ser: 1000.0,
            e: 11_000.0,
            kdef: 0.6,
        }
    }
    fn piece(l: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(50.0, 200.0),
            service_class: ServiceClass::SC1,
            k_sys: 1.0,
            stability: Stability {
                l_ef_y: Some(m(l)),
                l_ef_z: Some(m(l)),
                ..Default::default()
            },
            bearing: None,
        }
    }

    /// Aceeași secțiune prin (B.1)–(B.10)
    fn annex_b(p: &JoinedPieces, l: f64) -> JointedBeam {
        let ly = Layer::rect(p.h, p.t, p.e, p.kdef);
        let link = Link {
            s: p.step / p.rows as f64,
            k_ser: p.k_ser,
            kdef: JointedBeam::link_kdef(p.kdef, p.kdef),
        };
        JointedBeam {
            top: Some((ly, link)),
            web: ly,
            bottom: (p.n == 3).then_some((ly, link)),
            span: l,
        }
    }

    #[test]
    fn two_and_three_pieces_match_annex_b() {
        for n in [2, 3] {
            for (dur, psi) in [(SHORT, 0.0), (PERM, 1.0)] {
                let (p, l) = (pcs(n), 3000.0);
                let b = annex_b(&p, l).props(SlipState::Ultimate, psi);
                let k = p.uls(l, dur);
                assert!((k.i_ef * b.e[1] / b.ei_ef - 1.0).abs() < 1e-12, "{n}");
                // tensiunile (B.7), (B.8) și forța pe tijă (B.10)
                let st = b.stresses(2e6, 3000.0);
                let (ax, own) = p.stresses(2e6, l, dur);
                assert!((ax + st.sigma[0]).abs() < 1e-9);
                assert!((own - st.sigma_m[0]).abs() < 1e-9);
                let f = k.q_max / k.i_ef * p.s_ef() * 3000.0;
                assert!((f / st.f_top - 1.0).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn between_loose_and_glued() {
        for n in 2..=6 {
            let i = pcs(n).i_ef(3000.0, SHORT);
            assert!(i > pcs(n).i_own() && i < pcs(n).i_glued());
            assert!(pcs(n).i_ef(3000.0, PERM) < i);
            let with = |k_ser| JoinedPieces { k_ser, ..pcs(n) };
            let (rigid, loose) = (with(1e12), with(1e-6));
            assert!((rigid.i_ef(3000.0, SHORT) / rigid.i_glued() - 1.0).abs() < 1e-6);
            assert!((loose.i_ef(3000.0, SHORT) / loose.i_own() - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn hand_calculation_two_pieces() {
        // 2×50×200 C24, ℓ = 3 m, N = 40 kN, 2 rânduri la 150 mm, K_ser = 1000 N/mm, scurtă durată:
        // γ₁ = 1/(1 + π²·11000·10000·75/(666,7·9e6)) = 0,06863; a₂ = 0,06863·50/1,06863 = 3,211,
        // a₁ = 46,789; I_ef = 2·200·50³/12 + 10⁴·(0,06863·46,789² + 3,211²) = 5,7723e6;
        // λ_ef = 3000·√(20000/5,7723e6) = 176,6
        let p = pcs(2);
        assert!((p.i_ef(3000.0, SHORT) - 5.7723e6).abs() < 2e2);
        let lam = p.lambda_ef(3000.0, SHORT);
        assert!((lam - 176.59).abs() < 0.02, "{lam}");
        // λ_rel = 176,59/π·√(21/7400) = 2,994; k = 5,252; k_c = 1/(5,252 + √(27,58 − 8,966)) = 0,1045
        let md = piece(3.0);
        let f = DesignForces {
            n: kn(-40.0),
            ..Default::default()
        };
        let r = check_built_up(&md, &BuiltUp::Joined(p), &f, SHORT);
        let z = r
            .checks
            .iter()
            .find(|x| x.reference.contains("C.3)"))
            .unwrap();
        let kc = z.values.iter().find(|x| x.symbol == "kc,z").unwrap().value;
        assert!((kc - 0.1045).abs() < 2e-4, "{kc}");
        // σ = 2,0; f_c,0,d = 0,9·21/1,3 = 14,54; u = 2/(0,1045·14,54) = 1,316
        assert!((z.utilization - 1.316).abs() < 4e-3, "{}", z.utilization);
        // V_d = 40/(60·0,1045) = 6,38 kN; F = γ₁·A·a₁·s/I_ef·V = 32112·75/5,7723e6·6380 = 2662 N
        let q = p.slip_force(&md, &f, SHORT);
        assert!((q.v_d - 6380.0).abs() < 12.0, "{}", q.v_d);
        assert!((q.f - 2662.0).abs() < 8.0, "{}", q.f);
        // ca o secțiune lipită ar fi ieșit mult mai puțin
        let glued = check_member(
            &MemberDesign {
                section: RectSection::mm(100.0, 200.0),
                ..md
            },
            &f,
            SHORT,
        );
        assert!(glued.max_utilization < 0.45 * r.max_utilization);
    }

    #[test]
    fn frame_stiffness_reproduces_the_critical_load() {
        let (p, l) = (pcs(3), 3200.0);
        let (i, s) = p.frame_stiffness(l, true);
        let pe = PI * PI * p.e * i / (l * l);
        let ncr = 1.0 / (1.0 / pe + 1.0 / s);
        let ef = PI * PI * p.e * p.i_ef(l, SHORT) / (l * l);
        assert!((ncr / ef - 1.0).abs() < 1e-12);
        // pe jumătate de lungime e sub valoarea exactă
        let h = l / 2.0;
        let half = 1.0 / (h * h / (PI * PI * p.e * i) + 1.0 / s);
        assert!(half < PI * PI * p.e * p.i_ef(h, SHORT) / (h * h));
    }

    #[test]
    fn lateral_moment_loads_the_outer_piece() {
        let md = piece(3.0);
        let f = DesignForces {
            m_z: knm(1.0),
            v_y: kn(2.0),
            ..Default::default()
        };
        let r = check_built_up(&md, &BuiltUp::Joined(pcs(2)), &f, SHORT);
        assert!(r.checks.iter().any(|c| c.title.contains("Piesa")));
        let q = pcs(2).slip_force(&md, &f, SHORT);
        assert_eq!(q.v_d, 0.0);
        assert!(q.f > 0.0);
    }
}
