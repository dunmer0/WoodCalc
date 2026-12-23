//! Grinda care stă pe stâlp (sau stâlpul care stă pe grindă): ce apasă trece prin contact, nu prin
//! tije. Tijele rămân cu forța orizontală, momentul și ridicarea; contactul se verifică la
//! compresiune ⊥ pe fibrele grinzii (EC5 6.1.5).

use serde::{Deserialize, Serialize};
use wc_common::units::in_n_mm2;
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_materials::coefficients::{gamma_m, k_mod};
use wc_materials::StrengthClass;

use crate::assembly::AsmForces;
use crate::geometry::{dir, dot, perp};
use crate::node::{MemberForces, NodeSpec};

/// Cât se întinde în lungul fibrelor, de fiecare parte, aria care lucrează (EC5 6.1.5(1)) [mm]
const SPREAD: f64 = 30.0;

/// Care piesă a nodului e stâlpul. Apăsarea prin contact vine în `MemberForces::p` al lui.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PostRest {
    pub post: usize,
    #[serde(default = "wc_common::defaults::one")]
    pub k_c90: f64,
}

/// Componenta efortului unei piese care apasă pe suprafața de contact.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ContactPart {
    pub member: usize,
    /// N al piesei (stâlpul), altfel V (grinda)
    pub axial: bool,
    /// Semnul cu care apasă
    pub sign: f64,
    /// Capătul piesei față de nod [mm]: V scos din capăt aduce momentul înapoi în nod
    pub arm: f64,
}

/// Contactul, gata de calcul.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub post: usize,
    pub parts: Vec<ContactPart>,
    pub material: StrengthClass,
    /// Aria efectivă [mm²]
    pub a_ef: f64,
    pub k_c90: f64,
}

/// `None` dacă nodul nu are contact sau piesele nu sunt un stâlp și grinzi ⟂ pe el.
pub(crate) fn contact(s: &NodeSpec) -> Option<Contact> {
    let r = s.rest?;
    let post = s.members.get(r.post)?;
    let axis = dir(post.angle_deg);
    let mut parts = Vec::new();
    let (mut width, mut sides) = (0.0f64, 0.0);
    let mut material = None;
    for (i, m) in s.members.iter().enumerate() {
        let e = dir(m.angle_deg);
        if i == r.post {
            // comprimat = împinge nodul
            parts.push(ContactPart {
                member: i,
                axial: true,
                sign: -1.0,
                arm: 0.0,
            });
        } else if dot(e, axis).abs() < 0.02 {
            parts.push(ContactPart {
                member: i,
                axial: false,
                sign: dot(perp(e), axis).signum(),
                arm: if m.continuous { 0.0 } else { m.end },
            });
            width = width.max(crate::plies::overlap(m, post));
            sides += if m.continuous { 2.0 } else { 1.0 };
            material.get_or_insert(m.material);
        }
    }
    // grinda trecută printre piesele stâlpului nu stă pe el
    if width <= 0.0 {
        return None;
    }
    Some(Contact {
        post: r.post,
        parts,
        material: material?,
        a_ef: width * (post.h + SPREAD * f64::min(sides, 2.0)),
        k_c90: r.k_c90,
    })
}

impl Contact {
    /// Forțele rămase în tije când piesele se apasă cu `p` > 0.
    pub(crate) fn relieve(&self, f: &mut [MemberForces]) {
        if f.get(self.post).is_none_or(|x| x.p <= 0.0) {
            return;
        }
        for c in &self.parts {
            let Some(x) = f.get_mut(c.member) else {
                continue;
            };
            let part = if c.axial { &mut x.n } else { &mut x.v };
            if *part * c.sign > 0.0 {
                *part = 0.0;
            }
        }
    }

    /// La fel, cu eforturile date în capătul fiecărei piese.
    pub(crate) fn relieve_ends(&self, f: &mut [AsmForces]) {
        if f.get(self.post).is_none_or(|x| x.p <= 0.0) {
            return;
        }
        for c in &self.parts {
            let Some(x) = f.get_mut(c.member) else {
                continue;
            };
            if c.axial && x.n * c.sign > 0.0 {
                x.n = 0.0;
            } else if !c.axial && x.v * c.sign > 0.0 {
                x.m += c.arm * x.v / 1000.0;
                x.v = 0.0;
            }
        }
    }

    pub(crate) fn check(&self, p: f64, sc: ServiceClass, dur: LoadDuration) -> Option<CheckResult> {
        if p <= 0.0 {
            return None;
        }
        let kind = self.material.kind();
        let fd = k_mod(kind, sc, dur) * in_n_mm2(self.material.props().f_c90_k) / gamma_m(kind);
        let s = p * 1000.0 / self.a_ef;
        Some(CheckResult::new_or_zero(
            "EC5 6.1.5 (6.3)",
            "Grinda pe stâlp: compresiune ⊥ fibre în contact",
            s / (self.k_c90 * fd),
            vec![
                v("Fc", p, "kN"),
                v("A_ef", self.a_ef, "mm²"),
                v("σc,90,d", s, "N/mm²"),
                v("kc,90", self.k_c90, ""),
                v("fc,90,d", fd, "N/mm²"),
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::node_forces;
    use crate::node::{check_node, tests::truss_node, NodeCase};

    /// Grinda 100×160 capăt de reazem pe stâlpul de sub ea, prinși cu placă.
    fn beam_on_post(rest: bool) -> NodeSpec {
        let mut s = truss_node();
        s.members[0].continuous = false;
        s.members[0].end = 90.0;
        s.members[0].group.as_mut().unwrap().a3 = 84.0;
        s.members[1].angle_deg = -90.0;
        s.members[1].end = 90.0;
        s.rest = rest.then_some(PostRest {
            post: 1,
            k_c90: 1.0,
        });
        s
    }
    /// Stâlpul împinge nodul în sus cu `up`, grinda apasă la fel; `fu` = împingere orizontală.
    fn case(up: f64, fu: f64) -> NodeCase {
        NodeCase {
            name: "c".into(),
            duration: LoadDuration::ShortTerm,
            forces: vec![
                MemberForces {
                    n: fu,
                    v: -up,
                    ..Default::default()
                },
                MemberForces {
                    n: -up,
                    v: -fu,
                    p: up.max(0.0),
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn pressing_beam_is_carried_by_contact() {
        let c = [case(20.0, 0.0)];
        let r = check_node(&beam_on_post(true), &c);
        let k = &r.cases[0];
        let screws = k.bolts.iter().map(|b| b.f_abs).fold(0.0, f64::max);
        assert!(screws < 1e-6, "{screws}");
        // 20 kN pe 100 × (160 + 30) mm; fc,90,d = 0,9 · 2,5 / 1,3
        let want = 20e3 / (100.0 * 190.0) / (0.9 * 2.5 / 1.3);
        let u = k
            .members
            .iter()
            .flat_map(|m| &m.checks)
            .find(|c| c.title.contains("Grinda pe stâlp"))
            .unwrap()
            .utilization;
        assert!((u - want).abs() < 1e-9, "{u} / {want}");
        // fără contact, tijele duc tot
        let all = check_node(&beam_on_post(false), &c);
        assert!(all.cases[0].bolts.iter().any(|b| b.f_abs > 4.0));
    }

    #[test]
    fn uplift_and_thrust_stay_in_the_fasteners() {
        for (up, fu) in [(-8.0, 0.0), (-8.0, 3.0), (0.0, 3.0)] {
            let c = [case(up, fu)];
            let (a, b) = (
                check_node(&beam_on_post(true), &c),
                check_node(&beam_on_post(false), &c),
            );
            assert!(b.max_utilization > 0.0 && b.max_utilization.is_finite());
            assert!((a.max_utilization - b.max_utilization).abs() < 1e-12);
        }
        // împingerea rămâne în tije și când grinda apasă
        let c = [case(20.0, 3.0)];
        let r = check_node(&beam_on_post(true), &c);
        let only = check_node(&beam_on_post(false), &[case(0.0, 3.0)]);
        for (x, y) in r.cases[0].bolts.iter().zip(&only.cases[0].bolts) {
            assert!((x.f_abs - y.f_abs).abs() < 1e-9);
        }
    }

    #[test]
    fn end_forces_are_relieved_like_node_forces() {
        let s = beam_on_post(true);
        let k = contact(&s).unwrap();
        let f = case(20.0, 3.0).forces;
        let mut ends = node_forces(&s, &f);
        k.relieve_ends(&mut ends);
        let mut node = f;
        k.relieve(&mut node);
        for (a, b) in ends.iter().zip(node_forces(&s, &node)) {
            assert!((a.n - b.n).abs() < 1e-12);
            assert!((a.v - b.v).abs() < 1e-12);
            assert!((a.m - b.m).abs() < 1e-12);
        }
    }
}
