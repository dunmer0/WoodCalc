//! Stâlpi din piese distanțate, legate prin fururi: SR EN 1995-1-1 Anexa C.3 (cu A1:2008).
//!
//! Secțiunea are n piese identice (ramuri) de grosime `t` și lățime `h`, la distanța liberă `gap`
//! (în Anexa C: h, b și a), cu fururi de lungime `l2` la interaxul `l1`:
//! - perpendicular pe distanță (în planul lui `h`) capacitatea e suma pieselor;
//! - pe direcția distanței, k_c se ia cu λ_ef = √(λ² + η·n/2·λ₁²) (C.10), λ = ℓ·√(A_tot/I_tot)
//!   (C.11), λ₁ = √12·ℓ₁/t ≥ 30 (C.12), η din Tabelul C.1; λ_ef nu trece de zveltețea pieselor
//!   nelegate, √12·ℓ/t;
//! - fururile preiau V_d (C.5), din care T_d = V_d·ℓ₁/a₁ (C.13), împărțit pe planuri după
//!   Figura C.2: T_d la 2 piese, 0,5·T_d la 3, cel mult 0,4·T_d la 4.
//!
//! Completări peste Anexa C, care e scrisă pentru forță centrică (C.3.1(2)), când din calculul
//! structurii vin și M_z sau V_y pe direcția distanței:
//! - V_y se adună la V_d;
//! - ramurile preiau M_z ca o secțiune cu I_tot, plus încovoierea locală de grindă Vierendeel
//!   V_y·ℓ₁/(2·n), iar ramura cea mai solicitată se verifică separat.
//!
//! Rigiditatea pentru calculul static: (C.10) e aceeași cu flambajul unei bare cu rigiditatea la
//! forfecare S (1/N_cr = ℓ²/(π²·E·I_tot) + 1/S), de unde S = π²·E·A_tot/(η·n/2·λ₁²).
//!
//! Unități: N, mm, N/mm².

use crate::uls::{buckling_at, DesignForces, DesignStrengths, MemberDesign};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use wc_common::units::{in_kn, in_knm, in_mm, in_n_mm2};
use wc_common::{v, CheckResult, LoadDuration, Value};
use wc_materials::coefficients as coef;

/// Prinderea fururilor de piese (Tabelul C.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackJoint {
    Glued,
    /// Cuie sau șuruburi pentru lemn
    Nailed,
    /// Buloane cu conectori
    Bolted,
}

impl PackJoint {
    /// η din Tabelul C.1, coloanele fururilor
    pub fn eta(self, duration: LoadDuration) -> f64 {
        let long = matches!(duration, LoadDuration::Permanent | LoadDuration::LongTerm);
        match (self, long) {
            (PackJoint::Glued, _) => 1.0,
            (PackJoint::Nailed, true) => 4.0,
            (PackJoint::Nailed, false) => 3.0,
            (PackJoint::Bolted, true) => 3.5,
            (PackJoint::Bolted, false) => 2.5,
        }
    }
}

/// Alcătuirea stâlpului. Dimensiuni în mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpacedColumn {
    /// Numărul de piese
    pub n: usize,
    /// Grosimea unei piese, pe direcția distanței
    pub t: f64,
    /// Lățimea piesei, perpendicular pe distanță
    pub h: f64,
    /// Distanța liberă dintre piese (a în Anexa C)
    pub gap: f64,
    /// Lungimea fururii în lungul stâlpului
    pub l2: f64,
    /// Interaxul fururilor
    pub l1: f64,
    pub joint: PackJoint,
}

/// Forțele din fururi pentru o combinație [N].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PackForce {
    /// V_d din flambaj (C.5)
    pub v_d: f64,
    /// Forța tăietoare din calculul static, pe direcția distanței
    pub v_y: f64,
    /// T_d = (V_d + V_y)·ℓ₁/a₁
    pub t_d: f64,
    /// Forța pe planul cel mai solicitat (Figura C.2)
    pub t_pack: f64,
}

impl SpacedColumn {
    pub fn area(&self) -> f64 {
        self.n as f64 * self.t * self.h
    }
    /// Lățimea totală, cu distanțe cu tot
    pub fn width(&self) -> f64 {
        self.n as f64 * self.t + (self.n as f64 - 1.0) * self.gap
    }
    /// Distanța dintre axele pieselor a₁
    pub fn a1(&self) -> f64 {
        self.t + self.gap
    }
    /// Distanța de la axa stâlpului la axa piesei de margine
    pub fn z_outer(&self) -> f64 {
        (self.n as f64 - 1.0) / 2.0 * self.a1()
    }
    /// I_tot, (C.7) la două piese, (C.9) la trei
    pub fn i_tot(&self) -> f64 {
        let own = self.h * self.t.powi(3) / 12.0;
        (0..self.n)
            .map(|k| {
                let z = k as f64 * self.a1() - self.z_outer();
                own + self.t * self.h * z * z
            })
            .sum()
    }
    /// λ₁ (C.12), cel puțin 30
    pub fn lambda_1(&self) -> f64 {
        (12f64.sqrt() * self.l1 / self.t).max(30.0)
    }
    /// η·n/2·λ₁²
    fn slip(&self, duration: LoadDuration) -> f64 {
        self.joint.eta(duration) * self.n as f64 / 2.0 * self.lambda_1().powi(2)
    }
    fn lambda(&self, l: f64) -> f64 {
        l * (self.area() / self.i_tot()).sqrt()
    }
    /// λ_ef (C.10) pentru lungimea de flambaj `l`
    pub fn lambda_ef(&self, l: f64, duration: LoadDuration) -> f64 {
        let free = 12f64.sqrt() * l / self.t;
        self.lambda(l).hypot(self.slip(duration).sqrt()).min(free)
    }
    /// Mărimile din care iese λ_ef, pentru raport
    pub fn lambda_values(&self, l: f64, duration: LoadDuration) -> Vec<Value> {
        vec![
            v("Itot", self.i_tot() / 1e4, "cm⁴"),
            v("λ", self.lambda(l), "-"),
            v("ℓ1", self.l1, "mm"),
            v("λ1", self.lambda_1(), "-"),
            v("η", self.joint.eta(duration), "-"),
        ]
    }
    /// Rigiditatea la forfecare echivalentă S [N], pentru calculul static cu E_mean
    pub fn shear_stiffness(&self, e: f64, duration: LoadDuration) -> f64 {
        PI * PI * e * self.area() / self.slip(duration)
    }
    /// Încovoierea locală a unei piese din V_y, între fururi [N/mm²]
    fn local_stress(&self, v_y: f64) -> f64 {
        let w = self.h * self.t * self.t / 6.0;
        v_y.abs() * self.l1 / (2.0 * self.n as f64) / w
    }
    /// Tensiunea maximă din M_z [N·mm] și V_y [N], la marginea secțiunii
    pub fn bending_stress(&self, m_z: f64, v_y: f64) -> f64 {
        m_z.abs() * self.width() / 2.0 / self.i_tot() + self.local_stress(v_y)
    }
    /// Tensiunea medie din M_z [N·mm] în piesa de margine
    pub fn outer_stress(&self, m_z: f64) -> f64 {
        m_z.abs() * self.z_outer() / self.i_tot()
    }

    /// Forțele din fururi. `m` ca la [`crate::check_spaced`].
    pub fn pack_force(
        &self,
        m: &MemberDesign,
        f: &DesignForces,
        duration: LoadDuration,
    ) -> PackForce {
        let fc = (-in_kn(f.n)).max(0.0) * 1e3;
        let p = m.material.props();
        let l = m.stability.effective(m.section.h).l_ef_z.map_or(0.0, in_mm);
        let lam = self.lambda_ef(l, duration);
        let kc = buckling_at(m.material.kind(), p.f_c0_k, p.e0_05, lam).k_c;
        let v_d = fc / kc
            * if lam < 30.0 {
                1.0 / 120.0
            } else if lam < 60.0 {
                lam / 3600.0
            } else {
                1.0 / 60.0
            };
        let v_y = in_kn(f.v_y).abs() * 1e3;
        let t_d = (v_d + v_y) * self.l1 / self.a1();
        PackForce {
            v_d,
            v_y,
            t_d,
            t_pack: t_d * self.pack_share(),
        }
    }
    /// Partea din T_d de pe planul cel mai solicitat (Figura C.2); peste 4 piese, din echilibrul
    /// ramurilor cu forțe proporționale cu distanța până la axă
    fn pack_share(&self) -> f64 {
        let z: Vec<f64> = (0..self.n)
            .map(|k| (self.n as f64 - 1.0) / 2.0 - k as f64)
            .collect();
        let sum: f64 = z.iter().map(|x| x * x).sum();
        let mut acc = 0.0;
        let mut top = 0.0f64;
        for x in z {
            acc += x / sum;
            top = top.max(acc);
        }
        top
    }

    /// Condițiile de alcătuire din C.3.1(2) care nu sunt respectate
    fn layout(&self) -> Vec<CheckResult> {
        let mut out = Vec::new();
        let mut need = |title: &str, u: f64, vals: Vec<Value>| {
            if u > 1.0 + 1e-9 {
                out.push(CheckResult::new("EC5 C.3.1(2)", title, u, vals));
            }
        };
        need(
            "Cel mult patru piese",
            self.n as f64 / 4.0,
            vec![v("n", self.n as f64, "")],
        );
        need(
            "Distanța dintre piese, cel mult de trei ori grosimea lor",
            self.gap / (3.0 * self.t),
            vec![v("a", self.gap, "mm"), v("3·t", 3.0 * self.t, "mm")],
        );
        need(
            "Lungimea fururii, cel puțin 1,5 din distanța dintre piese",
            1.5 * self.gap / self.l2.max(1e-9),
            vec![v("ℓ2", self.l2, "mm"), v("1,5·a", 1.5 * self.gap, "mm")],
        );
        out
    }

    /// Verificările care se adaugă la cele ale secțiunii: ramura cea mai solicitată, fururile,
    /// alcătuirea.
    pub(crate) fn checks(
        &self,
        m: &MemberDesign,
        f: &DesignForces,
        d: &DesignStrengths,
        duration: LoadDuration,
    ) -> Vec<CheckResult> {
        let mut out = Vec::new();
        let (mz, vy) = (in_knm(f.m_z).abs() * 1e6, in_kn(f.v_y).abs() * 1e3);
        let sn = in_kn(f.n) * 1e3 / self.area();
        let (fc, ft) = (in_n_mm2(d.f_c0_d), in_n_mm2(d.f_t0_d));
        if mz > 1.0 || vy > 1e-3 {
            let sm = self.outer_stress(mz);
            let own = mz * self.t / 2.0 / self.i_tot() + self.local_stress(vy);
            let wy = self.n as f64 * self.t * self.h * self.h / 6.0;
            let ry = in_knm(f.m_y).abs() * 1e6 / wy / in_n_mm2(d.f_m_y_d);
            let rz = own / in_n_mm2(d.f_m_z_d);
            let km = coef::K_M_RECT;
            // ramura comprimată: flambaj în planul lui h pe toată lungimea, între fururi pe ℓ₁
            let p = m.material.props();
            let kc = |l: f64, dim: f64| {
                let lam = 12f64.sqrt() * l / dim;
                buckling_at(m.material.kind(), p.f_c0_k, p.e0_05, lam).k_c
            };
            let len = |x: Option<wc_common::units::Length>| x.map_or(0.0, in_mm);
            let kc_y = kc(len(m.stability.l_ef_y), self.h);
            let kc_1 = kc(self.l1.min(len(m.stability.l_ef_z)), self.t);
            let comp = (sm - sn).max(0.0);
            let tens = (sm + sn).max(0.0);
            let uc = (comp / (kc_y * fc) + ry + km * rz).max(comp / (kc_1 * fc) + km * ry + rz);
            let ut = tens / ft + (ry + km * rz).max(km * ry + rz);
            let mut vals = vec![
                v("σN,d", sn, "N/mm²"),
                v("σMz,d", sm, "N/mm²"),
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
            out.push(CheckResult::new(
                if uc >= ut {
                    "EC5 6.3.2 (6.23)/(6.24) pe o piesă"
                } else {
                    "EC5 6.2.3 (6.17)/(6.18) pe o piesă"
                },
                "Piesa cea mai solicitată din Mz și Vy",
                uc.max(ut),
                vals,
            ));
        }
        let q = self.pack_force(m, f, duration);
        if q.t_pack > 1e-3 {
            let kcr = coef::k_cr(m.material.kind());
            let tau = 1.5 * q.t_pack / (kcr * self.h * self.l2);
            let fv = in_n_mm2(d.f_v_d);
            out.push(CheckResult::new(
                "EC5 C.2.2 (C.5), C.3.3 (C.13), 6.1.7",
                "Forfecarea fururilor",
                tau / fv,
                vec![
                    v("T", q.t_pack / 1e3, "kN/plan"),
                    v("τd", tau, "N/mm²"),
                    v("fv,d", fv, "N/mm²"),
                    v("Vd", q.v_d / 1e3, "kN"),
                    v("Vy", q.v_y / 1e3, "kN"),
                    v("a1", self.a1(), "mm"),
                    v("Td", q.t_d / 1e3, "kN"),
                    v("ℓ2", self.l2, "mm"),
                ],
            ));
        }
        out.extend(self.layout());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{check_member, check_spaced, Stability};
    use wc_common::units::{kn, knm, m};
    use wc_common::ServiceClass;
    use wc_materials::{RectSection, StrengthClass};

    const SHORT: LoadDuration = LoadDuration::MediumTerm;

    fn col(n: usize) -> SpacedColumn {
        SpacedColumn {
            n,
            t: 60.0,
            h: 160.0,
            gap: 60.0,
            l2: 240.0,
            l1: 900.0,
            joint: PackJoint::Nailed,
        }
    }
    fn piece(l: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(60.0, 160.0),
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
    fn n(x: f64) -> DesignForces {
        DesignForces {
            n: kn(x),
            ..Default::default()
        }
    }
    fn val(c: &CheckResult, s: &str) -> f64 {
        c.values.iter().find(|x| x.symbol == s).unwrap().value
    }

    #[test]
    fn i_tot_matches_c7_and_c9() {
        let (h, a, b) = (60.0f64, 60.0f64, 160.0f64);
        let c7 = b * ((2.0 * h + a).powi(3) - a.powi(3)) / 12.0;
        assert!((col(2).i_tot() / c7 - 1.0).abs() < 1e-12);
        let c9 = b * ((3.0 * h + 2.0 * a).powi(3) - (h + 2.0 * a).powi(3) + h.powi(3)) / 12.0;
        assert!((col(3).i_tot() / c9 - 1.0).abs() < 1e-12);
    }

    #[test]
    fn hand_calculation_two_pieces() {
        // 2×60×160 C24 la 60 mm, ℓ = 3 m, fururi 240 mm cu cuie la 900 mm, N = 60 kN, durată medie:
        // A = 19200, I_tot = 160·(180³ − 60³)/12 = 74,88e6, λ = 3000·√(19200/74,88e6) = 48,04
        // λ₁ = 51,96; η = 3; λ_ef = √(48,04² + 3·51,96²) = 102,0
        let c = col(2);
        let lam = c.lambda_ef(3000.0, SHORT);
        assert!((c.lambda(3000.0) - 48.04).abs() < 0.01);
        assert!((c.lambda_1() - 51.96).abs() < 0.01);
        assert!((lam - 102.02).abs() < 0.02, "{lam}");
        // λ_rel = 102,02/π·√(21/7400) = 1,730; k = 0,5(1 + 0,2·1,430 + 2,993) = 2,140;
        // k_c = 1/(2,140 + √(2,140² − 2,993)) = 0,294
        let md = piece(3.0);
        let r = check_spaced(&md, &c, &n(-60.0), SHORT);
        let z = r
            .checks
            .iter()
            .find(|x| x.reference.contains("C.10"))
            .unwrap();
        let kc = val(z, "kc,z");
        assert!((kc - 0.294).abs() < 1e-3, "{kc}");
        // σ = 60000/19200 = 3,125; f_c,0,d = 0,8·21/1,3 = 12,92; u = 3,125/(0,294·12,92) = 0,823
        assert!((z.utilization - 0.823).abs() < 3e-3, "{}", z.utilization);
        // V_d = 60/(60·0,294) = 3,40 kN; T_d = 3,40·900/120 = 25,5 kN
        let q = c.pack_force(&md, &n(-60.0), SHORT);
        assert!((q.v_d - 3401.0).abs() < 12.0, "{}", q.v_d);
        assert!((q.t_d - 25_510.0).abs() < 90.0, "{}", q.t_d);
        assert_eq!(q.t_d, q.t_pack);
        // forfecarea fururii: 1,5·25,5/(0,67·160·240) = 1,487; f_v,d = 2,46 → 0,60
        let s = r
            .checks
            .iter()
            .find(|x| x.title.contains("fururilor"))
            .unwrap();
        assert!((s.utilization - 0.604).abs() < 4e-3, "{}", s.utilization);
        // pe direcția h, la fel ca o piesă cu jumătate din forță
        let one = check_member(&md, &n(-30.0), SHORT);
        let y = |r: &crate::MemberReport| {
            r.checks
                .iter()
                .find(|x| x.reference.contains("(6.23)"))
                .unwrap()
                .utilization
        };
        assert!((y(&r) - y(&one)).abs() < 1e-12);
    }

    #[test]
    fn between_free_and_glued_pieces() {
        // capacitatea e între a pieselor nelegate și a secțiunii cu I_tot, și scade la încărcări
        // de lungă durată și la prinderi mai slabe
        for k in [2, 3, 4] {
            let c = col(k);
            let l = c.lambda_ef(3000.0, SHORT);
            assert!(l > c.lambda(3000.0) && l < 12f64.sqrt() * 3000.0 / c.t);
            assert!(c.lambda_ef(3000.0, LoadDuration::Permanent) > l);
            let glued = SpacedColumn {
                joint: PackJoint::Glued,
                ..c
            };
            assert!(glued.lambda_ef(3000.0, SHORT) < l);
        }
        assert_eq!(col(2).lambda_ef(0.0, SHORT), 0.0);
    }

    #[test]
    fn pack_shares_match_figure_c2() {
        for (k, share) in [(2, 1.0), (3, 0.5), (4, 0.4)] {
            assert!((col(k).pack_share() - share).abs() < 1e-12);
        }
    }

    #[test]
    fn shear_stiffness_gives_the_same_critical_force() {
        let c = col(3);
        let (e, l) = (11000.0, 3200.0);
        let pe = PI * PI * e * c.i_tot() / (l * l);
        let ncr = 1.0 / (1.0 / pe + 1.0 / c.shear_stiffness(e, SHORT));
        let annex = PI * PI * e * c.area() / c.lambda_ef(l, SHORT).powi(2);
        assert!((ncr / annex - 1.0).abs() < 1e-12);
    }

    #[test]
    fn transverse_forces_load_the_outer_piece_and_the_packs() {
        let c = col(2);
        let md = piece(3.0);
        let f = DesignForces {
            n: kn(-30.0),
            m_z: knm(1.2),
            v_y: kn(2.0),
            ..Default::default()
        };
        let r = check_spaced(&md, &c, &f, SHORT);
        let o = r.checks.iter().find(|x| x.title.contains("Piesa")).unwrap();
        // σ_Mz = 1,2e6·60/74,88e6 = 0,962; propriu: 1,2e6·30/74,88e6 + 2000·900/4/(160·60²/6) = 5,168
        assert!((val(o, "σMz,d") - 0.9615).abs() < 1e-3);
        assert!((val(o, "σm,z,d") - 5.1683).abs() < 1e-3);
        let q = c.pack_force(&md, &f, SHORT);
        assert!((q.t_d - (q.v_d + 2000.0) * 900.0 / 120.0).abs() < 1e-9);
        // fără forțe transversale nu apare verificarea piesei, iar la întindere nici T
        let r = check_spaced(&md, &c, &n(20.0), SHORT);
        assert!(!r
            .checks
            .iter()
            .any(|x| x.title.contains("Piesa") || x.title.contains("fururilor")));
    }

    #[test]
    fn layout_rules_fail_only_when_broken() {
        let md = piece(3.0);
        let bad = SpacedColumn {
            gap: 200.0,
            ..col(2)
        };
        let count = |c: &SpacedColumn| {
            check_spaced(&md, c, &n(-1.0), SHORT)
                .checks
                .iter()
                .filter(|x| x.reference == "EC5 C.3.1(2)")
                .count()
        };
        assert_eq!(count(&col(2)), 0);
        assert_eq!(count(&bad), 2);
        assert_eq!(count(&SpacedColumn { n: 5, ..col(2) }), 1);
    }
}
