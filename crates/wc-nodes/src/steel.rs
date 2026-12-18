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

/// Tipul ancorei post-instalate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnchorKind {
    /// Ancoră mecanică cu expansiune (tip „conexpand”)
    #[default]
    Expansion,
    /// Tijă filetată în rășină (ancoră chimică)
    Bonded,
}

/// Datele unei ancore din care se calculează NRd / VRd după SR EN 1992-4, o ancoră singură,
/// fără efect de margine sau de grup (acelea se verifică separat: distanțele critice).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorDesign {
    pub kind: AnchorKind,
    /// Adâncimea efectivă de ancorare h_ef [mm]
    pub h_ef: f64,
    /// Oțelul: fuk, fyk [N/mm²] (5.8: 500/400, 8.8: 800/640, A4-70: 700/450)
    pub f_uk: f64,
    pub f_yk: f64,
    /// Beton fisurat (k1 = 7,7) sau nefisurat (k1 = 11,0)
    #[serde(default = "yes")]
    pub cracked: bool,
    /// γinst din ETA (siguranța montajului), 1,0–1,4
    #[serde(default = "gi")]
    pub gamma_inst: f64,
    /// NRk,p la smulgere din ETA [kN] (ancore mecanice); 0 = nu e dat
    #[serde(default)]
    pub n_rk_p: f64,
    /// τRk din ETA pentru ancorele chimice [N/mm²]; 0 = nu e dat
    #[serde(default)]
    pub tau_rk: f64,
    /// k8 pentru pryout (din ETA; de regulă 2,0)
    #[serde(default = "k8")]
    pub k8: f64,
    /// c_cr,sp din ETA pentru despicare [mm] (0 = nu e dat, despicarea nu se verifică)
    #[serde(default)]
    pub c_cr_sp: f64,
    /// Grosimea minimă a betonului h_min din ETA [mm] (0 = nu e dată)
    #[serde(default)]
    pub h_min: f64,
    /// NRk,p în beton nefisurat [kN] (0 = același ca `n_rk_p`)
    #[serde(default)]
    pub n_rk_p_ucr: f64,
    /// τRk în beton nefisurat [N/mm²] (0 = același ca `tau_rk`)
    #[serde(default)]
    pub tau_rk_ucr: f64,
    /// Exponentul lui ψc = (fck/20)^e pentru NRk,p / τRk (ETA: 0,5 la mecanice, 0,1 la chimice;
    /// 0 = fără creștere cu clasa betonului)
    #[serde(default)]
    pub psi_c_exp: f64,
    /// NRk,s, γMs,N din ETA (0 = As·fuk și γMs din SR EN 1992-4 tab. 4.1)
    #[serde(default)]
    pub n_rk_s: f64,
    #[serde(default)]
    pub gamma_ms_n: f64,
    /// V0Rk,s, γMs,V din ETA (0 = k6·As·fuk, k6 = 0,6 / 0,5 după fuk, SR EN 1992-4 (7.35))
    #[serde(default)]
    pub v_rk_s: f64,
    #[serde(default)]
    pub gamma_ms_v: f64,
    /// kcr,N / kucr,N din ETA (0 = 7,7 / 11,0)
    #[serde(default)]
    pub k_cr_n: f64,
    #[serde(default)]
    pub k_ucr_n: f64,
    /// c_cr,sp după grosimea betonului, regula ancorelor chimice din ETA (EAD 330499):
    /// 1,0·hef pentru h/hef ≥ 2; 4,6·hef − 1,8·h între; 2,26·hef pentru h/hef ≤ 1,3.
    /// Când e activă și h e dat, înlocuiește `c_cr_sp`.
    #[serde(default)]
    pub c_cr_sp_by_h: bool,
    /// Sursa valorilor (ex. „ETA-98/0001 din 04.05.2021, tab. C2–C4”)
    #[serde(default)]
    pub source: String,
    /// Ancore chimice: ψ⁰sus din ETA pentru încărcarea de lungă durată (0 = nu e dat, ψsus = 1)
    #[serde(default)]
    pub psi0_sus: f64,
    /// αsus = N_Ed,sus / N_Ed: partea de lungă durată a întinderii (permanente + cvasipermanente).
    /// Implicit 1 (acoperitor: toată întinderea e de lungă durată).
    #[serde(default = "one")]
    pub alpha_sus: f64,
}

fn one() -> f64 {
    1.0
}

impl Default for AnchorDesign {
    fn default() -> Self {
        Self {
            kind: AnchorKind::Expansion,
            h_ef: 100.0,
            f_uk: 800.0,
            f_yk: 640.0,
            cracked: true,
            gamma_inst: 1.2,
            n_rk_p: 0.0,
            tau_rk: 0.0,
            k8: 2.0,
            c_cr_sp: 0.0,
            h_min: 0.0,
            n_rk_p_ucr: 0.0,
            tau_rk_ucr: 0.0,
            psi_c_exp: 0.0,
            n_rk_s: 0.0,
            gamma_ms_n: 0.0,
            v_rk_s: 0.0,
            gamma_ms_v: 0.0,
            k_cr_n: 0.0,
            k_ucr_n: 0.0,
            c_cr_sp_by_h: false,
            source: String::new(),
            psi0_sus: 0.0,
            alpha_sus: 1.0,
        }
    }
}

impl AnchorDesign {
    /// k1 pentru conul de beton (kcr,N / kucr,N).
    pub fn k1(&self) -> f64 {
        match (self.cracked, self.k_cr_n > 0.0, self.k_ucr_n > 0.0) {
            (true, true, _) => self.k_cr_n,
            (true, false, _) => 7.7,
            (false, _, true) => self.k_ucr_n,
            (false, _, false) => 11.0,
        }
    }

    /// ψsus după SR EN 1992-4 (7.14)–(7.15): 1 dacă αsus ≤ ψ⁰sus, altfel ψ⁰sus + 1 − αsus.
    /// Doar la ancorele chimice cu ψ⁰sus dat în ETA.
    pub fn psi_sus(&self) -> f64 {
        if self.kind != AnchorKind::Bonded || self.psi0_sus <= 0.0 {
            return 1.0;
        }
        let a = self.alpha_sus.clamp(0.0, 1.0);
        if a <= self.psi0_sus {
            1.0
        } else {
            self.psi0_sus + 1.0 - a
        }
    }

    /// ψc = (fck/20)^e, cu care cresc NRk,p / τRk peste C20/25 (nu scade sub 1).
    pub fn psi_c(&self, f_ck: f64) -> f64 {
        if self.psi_c_exp > 0.0 {
            (f_ck / 20.0).max(1.0).powf(self.psi_c_exp)
        } else {
            1.0
        }
    }

    /// c_cr,sp pentru grosimea h a betonului (0 = masiv).
    pub fn c_cr_sp_for(&self, h: f64) -> f64 {
        if self.c_cr_sp_by_h && h > 0.0 && self.h_ef > 0.0 {
            let r = h / self.h_ef;
            if r >= 2.0 {
                self.h_ef
            } else if r > 1.3 {
                4.6 * self.h_ef - 1.8 * h
            } else {
                2.26 * self.h_ef
            }
        } else if self.c_cr_sp_by_h && self.c_cr_sp <= 0.0 {
            2.26 * self.h_ef
        } else {
            self.c_cr_sp
        }
    }
}
fn yes() -> bool {
    true
}
fn gi() -> f64 {
    1.2
}
fn k8() -> f64 {
    2.0
}

/// Aria rezistentă la întindere As a filetului metric [mm²] (ISO 898-1).
pub fn stress_area(d: f64) -> f64 {
    match d.round() as i64 {
        8 => 36.6,
        10 => 58.0,
        12 => 84.3,
        14 => 115.0,
        16 => 157.0,
        18 => 192.0,
        20 => 245.0,
        22 => 303.0,
        24 => 353.0,
        27 => 459.0,
        30 => 561.0,
        _ => 0.78 * std::f64::consts::PI * d * d / 4.0,
    }
}

/// Rezistențele de calcul ale unei ancore singure (SR EN 1992-4, fără margini): oțel (7.2.1.3,
/// 7.2.2.3), con de beton (7.2.1.4, N0Rk,c = k1·√fck·hef^1,5), smulgere / aderență din ETA,
/// pryout (7.2.2.4, k8·NRk,c). γMs după Tabel 4.1, γMc = γMp = 1,5·γinst, γMs,V idem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorRd {
    pub n_rd_s: f64,
    pub n_rd_c: f64,
    /// Smulgere (mecanice) sau aderență (chimice); None = nu e dată în ETA
    pub n_rd_p: Option<f64>,
    pub n_rd: f64,
    pub v_rd_s: f64,
    pub v_rd_cp: f64,
    pub v_rd: f64,
    /// Distanțele critice: s_cr,N = 3·hef, c_cr,N = 1,5·hef [mm]
    pub s_cr: f64,
    pub c_cr: f64,
}

/// `d` [mm], `f_ck` [N/mm²]; rezultatele în kN.
pub fn anchor_rd(d: f64, a: &AnchorDesign, f_ck: f64) -> AnchorRd {
    let as_ = stress_area(d);
    let ratio = (a.f_yk / a.f_uk).clamp(0.1, 1.0);
    let g_ms_n = if a.gamma_ms_n > 0.0 {
        a.gamma_ms_n
    } else {
        (1.2 / ratio).max(1.4)
    };
    let g_ms_v = if a.gamma_ms_v > 0.0 {
        a.gamma_ms_v
    } else if a.f_uk <= 800.0 && ratio <= 0.8 {
        (1.0 / ratio).max(1.25)
    } else {
        1.5
    };
    let g_mc = 1.5 * a.gamma_inst.max(1.0);
    let n_rk_s = if a.n_rk_s > 0.0 {
        a.n_rk_s
    } else {
        as_ * a.f_uk / 1000.0
    };
    // k7 = 1, fără brațul de pârghie (placa strânsă pe beton); k6 după (7.35)
    let v_rk_s = if a.v_rk_s > 0.0 {
        a.v_rk_s
    } else {
        let k6 = if a.f_uk <= 500.0 { 0.6 } else { 0.5 };
        k6 * as_ * a.f_uk / 1000.0
    };
    let n_rk_c = a.k1() * f_ck.sqrt() * a.h_ef.max(0.0).powf(1.5) / 1000.0;
    let psi_c = a.psi_c(f_ck);
    let n_rk_p = match a.kind {
        AnchorKind::Expansion => {
            let p = if !a.cracked && a.n_rk_p_ucr > 0.0 {
                a.n_rk_p_ucr
            } else {
                a.n_rk_p
            };
            (p > 0.0).then_some(p * psi_c)
        }
        AnchorKind::Bonded => {
            let t = if !a.cracked && a.tau_rk_ucr > 0.0 {
                a.tau_rk_ucr
            } else {
                a.tau_rk
            };
            let psi_sus = a.psi_sus();
            (t > 0.0).then(|| psi_sus * t * psi_c * std::f64::consts::PI * d * a.h_ef / 1000.0)
        }
    };
    let n_rd_s = n_rk_s / g_ms_n;
    let n_rd_c = n_rk_c / g_mc;
    let n_rd_p = n_rk_p.map(|x| x / g_mc);
    let n_rd = n_rd_s.min(n_rd_c).min(n_rd_p.unwrap_or(f64::INFINITY));
    let v_rd_s = v_rk_s / g_ms_v;
    let v_rd_cp = a.k8 * n_rk_c.min(n_rk_p.unwrap_or(f64::INFINITY)) / g_mc;
    AnchorRd {
        n_rd_s,
        n_rd_c,
        n_rd_p,
        n_rd,
        v_rd_s,
        v_rd_cp,
        v_rd: v_rd_s.min(v_rd_cp),
        s_cr: 3.0 * a.h_ef,
        c_cr: 1.5 * a.h_ef,
    }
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

    #[test]
    fn anchor_m16_bonded_uncracked() {
        let a = AnchorDesign {
            kind: AnchorKind::Bonded,
            h_ef: 125.0,
            f_uk: 500.0,
            f_yk: 400.0,
            cracked: false,
            gamma_inst: 1.0,
            n_rk_p: 0.0,
            tau_rk: 0.0,
            k8: 2.0,
            c_cr_sp: 0.0,
            h_min: 0.0,
            ..AnchorDesign::default()
        };
        let r = anchor_rd(16.0, &a, 20.0);
        // oțel 157·500/1,5 = 52,3 kN; con 11·√20·125^1,5 / 1,5 = 45,8 kN
        assert!((r.n_rd_s - 157.0 * 0.5 / 1.5).abs() < 1e-9);
        assert!((r.n_rd_c - 11.0 * 20f64.sqrt() * 125f64.powf(1.5) / 1500.0).abs() < 1e-9);
        assert!((r.n_rd - r.n_rd_c).abs() < 1e-12);
        // forfecare oțel k6·As·fuk / γMs,V, k6 = 0,6 la fuk = 500 (SR EN 1992-4 (7.35))
        assert!((r.v_rd_s - 0.6 * 78.5 / 1.25).abs() < 1e-9);
    }

    #[test]
    fn anchor_sustained_load() {
        // HIT-HY 200-A V3: ψ⁰sus = 0,80 (ETA-19/0601, temperatura I)
        let mut a = AnchorDesign {
            kind: AnchorKind::Bonded,
            h_ef: 128.0,
            tau_rk: 9.5,
            gamma_inst: 1.0,
            psi0_sus: 0.8,
            ..AnchorDesign::default()
        };
        assert_eq!(a.psi_sus(), 0.8); // αsus = 1 implicit
        a.alpha_sus = 0.5;
        assert_eq!(a.psi_sus(), 1.0);
        a.alpha_sus = 0.9;
        assert!((a.psi_sus() - 0.9).abs() < 1e-12);
        let p = anchor_rd(16.0, &a, 20.0).n_rd_p.unwrap();
        let exp = 0.9 * 9.5 * std::f64::consts::PI * 16.0 * 128.0 / 1000.0 / 1.5;
        assert!((p - exp).abs() < 1e-9);
        // mecanicele nu sunt afectate
        a.kind = AnchorKind::Expansion;
        assert_eq!(a.psi_sus(), 1.0);
    }

    #[test]
    fn anchor_eta_values() {
        // Hilti HST3 M16, ETA-98/0001: NRk,s 76,0 (γ 1,40), NRk,p 27,0 / 38,6, ψc = (fck/20)^0,5
        let a = AnchorDesign {
            h_ef: 85.0,
            gamma_inst: 1.0,
            n_rk_p: 27.0,
            n_rk_p_ucr: 38.6,
            psi_c_exp: 0.5,
            n_rk_s: 76.0,
            gamma_ms_n: 1.4,
            v_rk_s: 55.3,
            gamma_ms_v: 1.25,
            ..AnchorDesign::default()
        };
        let r = anchor_rd(16.0, &a, 30.0);
        assert!((r.n_rd_s - 76.0 / 1.4).abs() < 1e-9);
        assert!((r.v_rd_s - 55.3 / 1.25).abs() < 1e-9);
        assert!((r.n_rd_p.unwrap() - 27.0 * 1.5f64.sqrt() / 1.5).abs() < 1e-9);
        let u = AnchorDesign {
            cracked: false,
            ..a.clone()
        };
        assert!((anchor_rd(16.0, &u, 20.0).n_rd_p.unwrap() - 38.6 / 1.5).abs() < 1e-9);
        // regula c_cr,sp a ancorelor chimice
        let b = AnchorDesign {
            h_ef: 100.0,
            c_cr_sp_by_h: true,
            ..AnchorDesign::default()
        };
        assert_eq!(b.c_cr_sp_for(250.0), 100.0);
        assert!((b.c_cr_sp_for(160.0) - (460.0 - 288.0)).abs() < 1e-9);
        assert!((b.c_cr_sp_for(120.0) - 226.0).abs() < 1e-9);
        assert!((b.c_cr_sp_for(0.0) - 226.0).abs() < 1e-9);
    }
}
