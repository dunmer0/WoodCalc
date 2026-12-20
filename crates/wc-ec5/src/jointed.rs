//! Grinzi îmbinate mecanic: SR EN 1995-1-1 Anexa B (metoda γ) și lățimea activă a tălpilor
//! subțiri (9.1.2, Tabel 9.1).
//!
//! Secțiunea are o inimă (partea 2) și una sau două tălpi (partea 1 sus, partea 3 jos), fiecare
//! prinsă de inimă cu tije la pasul `s` cu modulul de lunecare `K` (Figura B.1). Fiecare parte
//! poate avea orice formă ([`wc_section::Section`]); intră în calcul aria, momentul de inerție
//! propriu și înălțimea ei. Formulele:
//!
//! - γ₂ = 1, γᵢ = [1 + π²·Eᵢ·Aᵢ·sᵢ/(Kᵢ·ℓ²)]⁻¹ (B.5);
//! - a₂ = [γ₁E₁A₁(h₁+h₂) − γ₃E₃A₃(h₂+h₃)] / (2·Σγᵢ·Eᵢ·Aᵢ) (B.6), a₁ = (h₁+h₂)/2 − a₂,
//!   a₃ = (h₂+h₃)/2 + a₂;
//! - (EI)_ef = Σ(Eᵢ·Iᵢ + γᵢ·Eᵢ·Aᵢ·aᵢ²) (B.1);
//! - σᵢ = γᵢ·Eᵢ·aᵢ·M/(EI)_ef (B.7), σ_m,i = 0,5·Eᵢ·hᵢ·M/(EI)_ef (B.8);
//! - τ₂,max = (γ₃E₃A₃a₃ + 0,5·E₂·b₂·h²)·V / (b₂·(EI)_ef), h = h₂/2 + a₂ (B.9);
//! - Fᵢ = γᵢ·Eᵢ·Aᵢ·aᵢ·sᵢ·V/(EI)_ef (B.10).
//!
//! Starea finală (EC5 2.3.2.2): Eᵢ/(1 + ψ₂·k_def,i) pe fiecare material și K/(1 + ψ₂·k_def,c)
//! la tije, cu k_def,c = 2·√(k_def,1·k_def,2) între materiale diferite (2.3.2.2(3)).
//!
//! Unități: N, mm, N/mm² (ca modulele de calcul din `wc-nodes`); momentele în N·mm.

use serde::{Deserialize, Serialize};
use wc_section::Section;

/// O parte a secțiunii (talpă sau inimă).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// E_mean [N/mm²]
    pub e: f64,
    /// Aria [mm²]
    pub area: f64,
    /// Momentul de inerție față de propria axă orizontală [mm⁴]
    pub i: f64,
    /// Înălțimea [mm]
    pub h: f64,
    /// Lățimea la nivelul axei neutre (pentru τ în inimă) [mm]
    pub b: f64,
    /// k_def al materialului
    pub kdef: f64,
}

impl Layer {
    /// Dreptunghi `b × h`.
    pub fn rect(b: f64, h: f64, e: f64, kdef: f64) -> Self {
        Self {
            e,
            area: b * h,
            i: b * h * h * h / 12.0,
            h,
            b,
            kdef,
        }
    }
    /// Orice secțiune (piese dublate, OSB din două foi etc.). `b` = lățimea folosită la τ.
    pub fn from_section(s: &Section, e: f64, kdef: f64, b: f64) -> Option<Self> {
        let p = s.props()?;
        Some(Self {
            e,
            area: p.area,
            i: p.i_y,
            h: p.z_top + p.z_bottom,
            b,
            kdef,
        })
    }
}

/// Prinderea unei tălpi de inimă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// Pasul efectiv al tijelor sᵢ [mm] (cu mai multe rânduri: pasul / numărul de rânduri, B.1.3)
    pub s: f64,
    /// K_ser pe tijă [N/mm]
    pub k_ser: f64,
    /// k_def al îmbinării
    pub kdef: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JointedBeam {
    pub top: Option<(Layer, Link)>,
    pub web: Layer,
    pub bottom: Option<(Layer, Link)>,
    /// Deschiderea de calcul ℓ [mm] (B.1.2: la grinzi continue 0,8 din deschidere, la console
    /// de două ori lungimea consolei)
    pub span: f64,
}

/// Starea pentru care se calculează rigiditatea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlipState {
    /// K = K_ser (SLS)
    Service,
    /// K = K_u = 2/3·K_ser (SLU, EC5 2.2.2(2))
    Ultimate,
}

/// Rezultatul metodei γ pentru o stare.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GammaProps {
    /// γ₁, γ₂, γ₃ (0 pentru o talpă lipsă)
    pub gamma: [f64; 3],
    /// a₁, a₂, a₃ [mm] (distanțele de la axa neutră la centrul fiecărei părți)
    pub a: [f64; 3],
    /// (EI)_ef [N·mm²]
    pub ei_ef: f64,
    /// Modulii folosiți (după fluaj) [N/mm²]
    pub e: [f64; 3],
    pub area: [f64; 3],
    pub h: [f64; 3],
    pub s: [f64; 3],
    /// Lățimea inimii la τ [mm]
    pub b_web: f64,
}

/// Tensiunile și forțele pe tije pentru M [N·mm] și V [N].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JointedStresses {
    /// σᵢ în centrul fiecărei părți (întindere pozitivă) [N/mm²]
    pub sigma: [f64; 3],
    /// σ_m,i, partea din încovoierea proprie (valoare pozitivă) [N/mm²]
    pub sigma_m: [f64; 3],
    /// τ₂,max [N/mm²] (pe lățimea b₂, fără k_cr)
    pub tau_web: f64,
    /// Forța pe o tijă a tălpii de sus / de jos [N]
    pub f_top: f64,
    pub f_bottom: f64,
}

impl JointedBeam {
    /// Metoda γ pentru starea `state`, cu fluajul ψ (0 = instantaneu; ψ₂ sau 1 = final).
    pub fn props(&self, state: SlipState, psi: f64) -> GammaProps {
        let kf = match state {
            SlipState::Service => 1.0,
            SlipState::Ultimate => 2.0 / 3.0,
        };
        let l2 = self.span * self.span;
        let pi2 = std::f64::consts::PI.powi(2);
        let fin = |e: f64, kdef: f64| e / (1.0 + psi * kdef);
        let flange = |x: &Option<(Layer, Link)>| -> (f64, f64, f64, f64, f64, f64) {
            match x {
                Some((ly, lk)) => {
                    let e = fin(ly.e, ly.kdef);
                    let k = kf * lk.k_ser / (1.0 + psi * lk.kdef);
                    let g = 1.0 / (1.0 + pi2 * e * ly.area * lk.s / (k * l2));
                    (g, e, ly.area, ly.i, ly.h, lk.s)
                }
                None => (0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            }
        };
        let (g1, e1, a1_, i1, h1, s1) = flange(&self.top);
        let (g3, e3, a3_, i3, h3, s3) = flange(&self.bottom);
        let w = &self.web;
        let e2 = fin(w.e, w.kdef);
        let (a2_, i2, h2) = (w.area, w.i, w.h);
        let sum = g1 * e1 * a1_ + e2 * a2_ + g3 * e3 * a3_;
        let a2 = (g1 * e1 * a1_ * (h1 + h2) - g3 * e3 * a3_ * (h2 + h3)) / (2.0 * sum);
        let a1 = if self.top.is_some() {
            (h1 + h2) / 2.0 - a2
        } else {
            0.0
        };
        let a3 = if self.bottom.is_some() {
            (h2 + h3) / 2.0 + a2
        } else {
            0.0
        };
        let ei = e1 * i1
            + g1 * e1 * a1_ * a1 * a1
            + e2 * i2
            + e2 * a2_ * a2 * a2
            + e3 * i3
            + g3 * e3 * a3_ * a3 * a3;
        GammaProps {
            gamma: [g1, 1.0, g3],
            a: [a1, a2, a3],
            ei_ef: ei,
            e: [e1, e2, e3],
            area: [a1_, a2_, a3_],
            h: [h1, h2, h3],
            s: [s1, 0.0, s3],
            b_web: w.b,
        }
    }

    /// k_def al îmbinării dintre două materiale (EC5 2.3.2.2(3)).
    pub fn link_kdef(kdef_1: f64, kdef_2: f64) -> f64 {
        if (kdef_1 - kdef_2).abs() < 1e-12 {
            kdef_1
        } else {
            2.0 * (kdef_1 * kdef_2).sqrt()
        }
    }
}

impl GammaProps {
    /// Tensiunile pentru momentul `m` [N·mm] (pozitiv = fibra de jos întinsă) și forța
    /// tăietoare `v` [N].
    pub fn stresses(&self, m: f64, v: f64) -> JointedStresses {
        let ei = self.ei_ef;
        let sig = |i: usize, sign: f64| sign * self.gamma[i] * self.e[i] * self.a[i] * m / ei;
        let sm = |i: usize| (0.5 * self.e[i] * self.h[i] * m / ei).abs();
        // talpa de sus e deasupra axei neutre (compresiune la M > 0), inima și talpa de jos sub
        // ea (a₂ > 0 = centrul inimii sub axa neutră)
        let hh = self.h[1] / 2.0 + self.a[1];
        let tau = (self.gamma[2] * self.e[2] * self.area[2] * self.a[2]
            + 0.5 * self.e[1] * self.b_web * hh * hh)
            * v.abs()
            / (self.b_web * ei);
        let f = |i: usize| {
            (self.gamma[i] * self.e[i] * self.area[i] * self.a[i] * self.s[i] * v / ei).abs()
        };
        JointedStresses {
            sigma: [sig(0, -1.0), sig(1, 1.0), sig(2, 1.0)],
            sigma_m: [sm(0), sm(1), sm(2)],
            tau_web: tau,
            f_top: f(0),
            f_bottom: f(2),
        }
    }
}

/// Lățimea activă a unei tălpi din OSB peste o grindă (EC5 9.1.2, Tabel 9.1, ecuațiile 9.12 /
/// 9.13), [mm]:
/// - `b_w` lățimea inimii, `spacing` interaxul grinzilor, `span` deschiderea, `h_f` grosimea;
/// - partea care iese din inimă: ≤ 0,15·ℓ (forfecare) și, la talpa comprimată, ≤ 25·h_f
///   (flambajul plăcii); nu depășește interaxul;
/// - `edge` = grindă de margine (talpă pe o singură parte, 9.13).
pub fn osb_effective_width(
    b_w: f64,
    spacing: f64,
    span: f64,
    h_f: f64,
    compression: bool,
    edge: bool,
) -> f64 {
    let mut b_c = 0.15 * span;
    if compression {
        b_c = b_c.min(25.0 * h_f);
    }
    let clear = (spacing - b_w).max(0.0);
    let b_c = b_c.min(clear);
    if edge {
        0.5 * b_c + b_w
    } else {
        b_c + b_w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol * b.abs().max(1e-9), "{a} vs {b}");
    }

    fn t_beam(k: f64) -> JointedBeam {
        JointedBeam {
            top: Some((
                Layer::rect(600.0, 18.0, 3800.0, 1.5),
                Link {
                    s: 150.0,
                    k_ser: k,
                    kdef: JointedBeam::link_kdef(0.6, 1.5),
                },
            )),
            web: Layer::rect(50.0, 200.0, 11_000.0, 0.6),
            bottom: None,
            span: 4000.0,
        }
    }

    #[test]
    fn rigid_link_equals_composite_section() {
        // K foarte mare → γ₁ → 1: (EI)_ef = secțiunea transformată (wc-section)
        let p = t_beam(1e12).props(SlipState::Service, 0.0);
        close(p.gamma[0], 1.0, 1e-6);
        let n = 3800.0 / 11_000.0;
        let s = Section::new(vec![
            wc_section::Part::rect("dulap", 50.0, 200.0, -25.0, 0.0, 1.0),
            wc_section::Part::rect("OSB", 600.0, 18.0, -300.0, 200.0, n),
        ]);
        let ref_ei = 11_000.0 * s.props().unwrap().i_y;
        close(p.ei_ef, ref_ei, 1e-6);
    }

    #[test]
    fn no_link_equals_sum_of_parts() {
        // K → 0: γ₁ → 0, (EI)_ef = E₁I₁ + E₂I₂
        let p = t_beam(1e-9).props(SlipState::Service, 0.0);
        let exp = 3800.0 * 600.0 * 18f64.powi(3) / 12.0 + 11_000.0 * 50.0 * 200f64.powi(3) / 12.0;
        close(p.ei_ef, exp, 1e-6);
        assert!(p.a[1].abs() < 1e-6);
    }

    #[test]
    fn hand_calculation_t_beam() {
        // calcul de mână: K = 600 N/mm, s = 150, ℓ = 4000
        let p = t_beam(600.0).props(SlipState::Service, 0.0);
        let (e1, a1) = (3800.0, 600.0 * 18.0);
        let g1 = 1.0 / (1.0 + std::f64::consts::PI.powi(2) * e1 * a1 * 150.0 / (600.0 * 16e6));
        close(p.gamma[0], g1, 1e-12);
        let a2 = g1 * e1 * a1 * (18.0 + 200.0) / (2.0 * (g1 * e1 * a1 + 11_000.0 * 10_000.0));
        close(p.a[1], a2, 1e-12);
        close(p.a[0], 109.0 - a2, 1e-12);
        // echilibrul: forța de compresiune din talpă = întinderea din inimă (încovoiere pură)
        let st = p.stresses(10e6, 0.0);
        close(-st.sigma[0] * a1, st.sigma[1] * 10_000.0, 1e-9);
        // ULS are γ mai mic
        let u = t_beam(600.0).props(SlipState::Ultimate, 0.0);
        assert!(u.gamma[0] < p.gamma[0] && u.ei_ef < p.ei_ef);
        // fluajul scade rigiditatea
        assert!(t_beam(600.0).props(SlipState::Service, 1.0).ei_ef < p.ei_ef);
    }

    #[test]
    fn symmetric_i_beam_has_neutral_axis_at_web_centre() {
        let fl = (
            Layer::rect(100.0, 40.0, 11_000.0, 0.6),
            Link {
                s: 100.0,
                k_ser: 1000.0,
                kdef: 0.6,
            },
        );
        let b = JointedBeam {
            top: Some(fl),
            web: Layer::rect(40.0, 200.0, 11_000.0, 0.6),
            bottom: Some(fl),
            span: 5000.0,
        };
        let p = b.props(SlipState::Service, 0.0);
        close(p.a[1].abs() + 1.0, 1.0, 1e-9);
        let st = p.stresses(5e6, 10e3);
        close(-st.sigma[0], st.sigma[2], 1e-9);
        close(st.f_top, st.f_bottom, 1e-9);
    }

    #[test]
    fn effective_width_limits() {
        // 25·h_f limitează la OSB de 18 mm: 450 + 50
        close(
            osb_effective_width(50.0, 625.0, 4000.0, 18.0, true, false),
            500.0,
            1e-12,
        );
        // interaxul limitează
        close(
            osb_effective_width(50.0, 400.0, 4000.0, 18.0, true, false),
            400.0,
            1e-12,
        );
        // talpa întinsă: doar 0,15·ℓ
        close(
            osb_effective_width(50.0, 1000.0, 4000.0, 18.0, false, false),
            650.0,
            1e-12,
        );
        close(
            osb_effective_width(50.0, 625.0, 4000.0, 18.0, true, true),
            275.0,
            1e-12,
        );
    }
}
