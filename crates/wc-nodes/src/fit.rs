//! Capătul unei piese așezat pe altă piesă a nodului: tăiat la fața ei sau chertat în ea (prag),
//! fără spațiu între piese. Ce apasă pe față trece prin contact, nu prin tije:
//! - tăiat la față: componenta perpendiculară pe față (compresiune oblică în capătul piesei,
//!   EC5 (6.16), și ⊥ pe fibrele piesei care primește, EC5 6.1.5); componenta în lungul feței
//!   rămâne în tije (fără frecare);
//! - chertat: toată compresiunea din axa piesei trece prin prag
//!   ([`wc_connections::step_joint`]); forța tăietoare, momentul și întinderea rămân în tije.

use serde::{Deserialize, Serialize};
use wc_common::units::in_n_mm2;
use wc_common::{v, CheckResult, LoadDuration, ServiceClass};
use wc_connections::step_joint::{
    check_step_joint, f_c_alpha, t_v_max, StepCase, StepJointSpec, StepKind,
};
use wc_materials::coefficients::{gamma_m, k_mod};
use wc_materials::StrengthClass;

use crate::assembly::AsmForces;
use crate::geometry::{add, cross, dir, dot, perp, scale, sub, P2};
use crate::node::{MemberForces, NodeMember, NodeSpec};

/// Sub unghiul acesta față de piesa pe care stă, capătul nu se mai taie la fața ei [sin].
const MIN_SIN: f64 = 0.17;
/// Cât se întinde în lungul fibrelor, de fiecare parte, aria care lucrează (EC5 6.1.5(1)) [mm]
const SPREAD: f64 = 30.0;

/// Cum se termină piesa pe altă piesă a nodului.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EndFit {
    /// Piesa la fața căreia se taie capătul
    pub on: usize,
    /// Adâncimea pragului [mm]; 0 = doar tăiată la față
    #[serde(default)]
    pub t_v: f64,
    /// Forma pragului
    #[serde(default = "front")]
    pub step: StepKind,
    /// Lemnul din fața pragului [mm]; 0 = din geometrie (până la capătul piesei care primește
    /// sau, dacă ea trece mai departe, cât se poate lua în calcul: 8·t_v)
    #[serde(default)]
    pub l_v: f64,
    /// Apăsarea pe față trece prin contact; altfel tijele duc tot
    #[serde(default = "wc_common::defaults::yes")]
    pub contact: bool,
}

fn front() -> StepKind {
    StepKind::Front
}

impl EndFit {
    /// Tăiat la fața piesei `on`, cu apăsarea prin contact.
    pub fn flush(on: usize) -> Self {
        EndFit {
            on,
            t_v: 0.0,
            step: StepKind::Front,
            l_v: 0.0,
            contact: true,
        }
    }
}

/// Geometria capătului așezat, în axele nodului.
#[derive(Debug, Clone, Copy)]
struct Seat {
    /// Axa piesei (dinspre nod) și perpendiculara ei
    e: P2,
    /// În lungul feței, în sensul în care urcă piesa, și normala feței spre piesă
    t: P2,
    n: P2,
    /// sin și cos ale unghiului dintre piesă și față
    sin: f64,
    cos: f64,
    /// Unde taie axa piesei fața
    f0: P2,
    /// Capetele feței de contact: în față (spre unde împinge piesa) și la călcâi
    toe: P2,
    heel: P2,
}

fn seat(s: &NodeSpec, i: usize) -> Option<(Seat, EndFit)> {
    let m = s.members.get(i)?;
    let f = m.fit?;
    let o = s.members.get(f.on)?;
    if m.continuous || f.on == i || m.split() || o.split() {
        return None;
    }
    let e = dir(m.angle_deg);
    let eo = dir(o.angle_deg);
    let side = dot(e, perp(eo));
    if side.abs() < MIN_SIN {
        return None;
    }
    let n = scale(perp(eo), side.signum());
    let t = if dot(e, eo) >= 0.0 {
        eo
    } else {
        scale(eo, -1.0)
    };
    let (sin, cos) = (dot(e, n), dot(e, t));
    let f0 = scale(e, o.h / 2.0 / sin);
    let half = m.h / 2.0 / sin;
    Some((
        Seat {
            e,
            t,
            n,
            sin,
            cos,
            f0,
            toe: sub(f0, scale(t, half)),
            heel: add(f0, scale(t, half)),
        },
        f,
    ))
}

/// Nodul cu capetele pieselor așezate aduse la fața piesei pe care stau (`end`, `end_cut_deg`).
pub(crate) fn fitted(s: &NodeSpec) -> NodeSpec {
    let mut out = s.clone();
    for (i, m) in out.members.iter_mut().enumerate() {
        if let Some((g, _)) = seat(s, i) {
            m.end = dot(g.f0, g.e);
            // capătul e la end + y·tan: fața trece prin f0 și e paralelă cu t
            m.end_cut_deg = (-dot(perp(g.e), g.n) / g.sin).atan().to_degrees();
        }
    }
    out
}

/// Profilul pragului, de la vârful din față la călcâi (între ele, punctul din fundul pragului).
fn step_profile(g: &Seat, f: &EndFit) -> Vec<P2> {
    if f.t_v <= 0.0 {
        return vec![g.toe, g.heel];
    }
    match f.step {
        // fața pragului împarte în două unghiul exterior; de la fund, drept până la călcâi
        StepKind::Front => {
            let d = sub(g.t, g.e); // bisectoarea, spre interiorul piesei care primește
            let depth = -dot(d, g.n);
            vec![g.toe, add(g.toe, scale(d, f.t_v / depth)), g.heel]
        }
        // fața pragului ⟂ pe piesă, la călcâi: muchia din spate a piesei intră cu t_v
        StepKind::Heel => {
            let low = sub(g.heel, scale(g.e, f.t_v / g.sin));
            let up = scale(perp(g.e), dot(perp(g.e), g.n).signum());
            let top = add(low, scale(up, f.t_v / g.cos.max(0.2)));
            // pragul nu poate trece de vârful din față
            if dot(sub(top, g.toe), g.t) <= 0.0 {
                return vec![g.toe, low, g.heel];
            }
            vec![g.toe, top, low, g.heel]
        }
    }
}

/// Taie poligonul convex cu semiplanul (p − q)·n ≥ 0.
fn clip(poly: &[P2], q: P2, n: P2) -> Vec<P2> {
    let d = |p: P2| dot(sub(p, q), n);
    let mut out = Vec::with_capacity(poly.len() + 2);
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let (da, db) = (d(a), d(b));
        if da >= -1e-9 {
            out.push(a);
        }
        if (da > 1e-9 && db < -1e-9) || (da < -1e-9 && db > 1e-9) {
            out.push(add(a, scale(sub(b, a), da / (da - db))));
        }
    }
    out
}

/// Lungimea desenată a piesei, de la nod [mm].
fn drawn_length(m: &NodeMember) -> f64 {
    let reach = m
        .groups()
        .map(|g| {
            let per = g.per_row.max(1) as f64 - 1.0;
            if m.continuous {
                g.a3.abs() + per * g.a1 / 2.0
            } else {
                g.a3 + per * g.a1
            }
        })
        .fold(0.0, f64::max);
    (reach + 1.6 * m.h).max(3.0 * m.h).max(300.0)
}

/// Conturul fiecărei piese în planul nodului [mm] și locașurile pragurilor (piesa în care se
/// taie, conturul). Piesele așezate sunt tăiate la fața piesei pe care stau, la fețele celorlalte
/// piese care trec prin nod și, între ele, pe bisectoare.
pub fn outlines(given: &NodeSpec) -> (Vec<Vec<P2>>, Vec<Pocket>) {
    let s = &fitted(given);
    let mut pockets = Vec::new();
    let shapes = (0..s.members.len())
        .map(|i| {
            let m = &s.members[i];
            let (e, n) = (dir(m.angle_deg), perp(dir(m.angle_deg)));
            let len = drawn_length(m);
            let at = |x: f64, y: f64| add(scale(e, x), scale(n, y));
            let hw = m.h / 2.0;
            let Some((g, f)) = seat(s, i) else {
                let (x0, x1) = if m.continuous {
                    (-len, len)
                } else {
                    (m.end, m.end + len)
                };
                let tan = m.end_cut_deg.to_radians().tan();
                return vec![
                    at(x0 - hw * tan, -hw),
                    at(x1, -hw),
                    at(x1, hw),
                    at(x0 + hw * tan, hw),
                ];
            };
            let x1 = m.end + len;
            let mut poly = clip(
                &[at(-x1, -hw), at(x1, -hw), at(x1, hw), at(-x1, hw)],
                g.f0,
                g.n,
            );
            for (j, o) in s.members.iter().enumerate() {
                if j == i || j == f.on {
                    continue;
                }
                let eo = dir(o.angle_deg);
                if o.continuous || j == s.bearing {
                    // altă piesă care trece prin nod: la fața ei
                    let side = dot(e, perp(eo));
                    if side.abs() >= MIN_SIN && !o.split() {
                        let no = scale(perp(eo), side.signum());
                        poly = clip(&poly, scale(no, o.h / 2.0), no);
                    }
                } else if seat(s, j).is_some() && dot(e, eo) > -0.98 {
                    // altă piesă așezată: pe bisectoare
                    poly = clip(&poly, [0.0, 0.0], sub(e, eo));
                }
            }
            // pragul, dacă fața de contact a rămas întreagă
            let prof = step_profile(&g, &f);
            if prof.len() > 2 {
                let near = |p: P2, q: P2| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
                let k = poly.iter().position(|&p| near(p, g.toe));
                let whole = poly.iter().any(|&p| near(p, g.heel));
                if let (Some(k), true) = (k, whole) {
                    let after = near(poly[(k + 1) % poly.len()], g.heel);
                    let mut inner = prof[1..prof.len() - 1].to_vec();
                    if !after {
                        inner.reverse();
                    }
                    let at = if after { k + 1 } else { k };
                    poly.splice(at..at, inner);
                    pockets.push(Pocket {
                        member: f.on,
                        outline: prof,
                    });
                }
            }
            poly
        })
        .collect();
    (shapes, pockets)
}

/// Locașul unui prag în piesa care primește.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pocket {
    pub member: usize,
    pub outline: Vec<P2>,
}

/// Contactul unui capăt așezat, gata de calcul.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitContact {
    pub member: usize,
    pub on: usize,
    pub name: String,
    /// Axa piesei și normala feței (spre piesă)
    pub e: P2,
    pub n: P2,
    /// Tăiat la față: punctul de pe față prin care trece apăsarea [mm]. E cât mai aproape de
    /// perpendiculara din nod pe față (atunci forța rămasă în tije trece prin nod, fără moment),
    /// dar nu mai aproape de capătul feței decât un sfert din lungimea ei
    pub through: P2,
    /// Axa piesei care primește; `None` = e reazemul nodului, care preia oricum restul
    pub on_axis: Option<P2>,
    /// Unghiul dintre piese [°]
    pub alpha_deg: f64,
    pub strut: StrengthClass,
    pub chord: StrengthClass,
    /// Tăiat la față: aria de contact (blocul centrat pe `through`) și aria efectivă ⊥ fibre în
    /// piesa care primește [mm²]
    pub a_face: f64,
    pub a_ef: f64,
    /// Chertat: pragul
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<StepJointSpec>,
}

/// Contactele capetelor așezate (doar cele cu `contact`).
pub(crate) fn contacts(given: &NodeSpec) -> Vec<FitContact> {
    let s = &fitted(given);
    (0..s.members.len())
        .filter_map(|i| {
            let (g, f) = seat(s, i)?;
            if !f.contact {
                return None;
            }
            let (m, o) = (&s.members[i], &s.members[f.on]);
            let b = m.b.min(o.b);
            let alpha = g.sin.atan2(g.cos.abs()).to_degrees();
            let step = (f.t_v > 0.0).then(|| {
                // lemnul din fața pragului: până la capătul piesei care primește, dacă se
                // termină în partea spre care împinge piesa
                let eo = dir(o.angle_deg);
                let ends_ahead = !o.continuous && dot(g.t, eo) > 0.0;
                let tip = step_profile(&g, &f)[1];
                let room = if ends_ahead {
                    (dot(tip, eo) - o.end).max(0.0)
                } else {
                    f64::INFINITY
                };
                StepJointSpec {
                    kind: f.step,
                    strut: m.material,
                    chord: o.material,
                    b,
                    chord_h: o.h,
                    alpha_deg: alpha,
                    t_v: f.t_v,
                    l_v: if f.l_v > 0.0 {
                        f.l_v
                    } else {
                        room.min(8.0 * f.t_v)
                    },
                    service_class: s.service_class,
                }
            });
            // apăsarea: pe față, cât mai aproape de perpendiculara din nod, în jumătatea din mijloc
            let half = m.h / 2.0 / g.sin;
            let s0 = dot(g.f0, g.t);
            let at = 0.0f64.clamp(s0 - half / 2.0, s0 + half / 2.0);
            let l = 2.0 * (half - (at - s0).abs());
            Some(FitContact {
                member: i,
                on: f.on,
                name: format!("{} pe {}", m.name, o.name),
                e: g.e,
                n: g.n,
                through: add(g.f0, scale(g.t, at - s0)),
                on_axis: (f.on != s.bearing).then(|| dir(o.angle_deg)),
                alpha_deg: alpha,
                strut: m.material,
                chord: o.material,
                a_face: b * l,
                a_ef: b * (l + 2.0 * SPREAD),
                step,
            })
        })
        .collect()
}

/// Verificările de geometrie ale pragurilor (adâncimea).
pub(crate) fn geometry(contacts: &[FitContact]) -> Vec<CheckResult> {
    contacts
        .iter()
        .filter_map(|c| {
            let s = c.step.as_ref()?;
            let tmax = t_v_max(s.chord_h, s.alpha_deg);
            Some(CheckResult::new(
                "DIN EN 1995-1-1/NA NCI NA.12.1",
                format!("{}: adâncimea pragului", c.name),
                s.t_v / tmax,
                vec![
                    v("t_v", s.t_v, "mm"),
                    v("t_v,max", tmax, "mm"),
                    v("h", s.chord_h, "mm"),
                    v("α", s.alpha_deg, "°"),
                ],
            ))
        })
        .collect()
}

impl FitContact {
    /// Scoate din eforturi (date în originea nodului) ce trece prin contact și întoarce forța
    /// de contact [kN]. Ce primește o piesă care nu e reazemul nodului i se adaugă ei.
    pub(crate) fn relieve(&self, f: &mut [MemberForces]) -> f64 {
        let Some(x) = f.get(self.member).copied() else {
            return 0.0;
        };
        let pe = perp(self.e);
        // forța scoasă din tijele piesei (ca încărcare pe ea) și punctul prin care trece
        let (gone, through, force) = if self.step.is_some() {
            if x.n >= 0.0 {
                return 0.0;
            }
            (scale(self.e, x.n), [0.0, 0.0], -x.n)
        } else {
            let load = add(scale(self.e, x.n), scale(pe, x.v));
            let press = -dot(load, self.n);
            if press <= 0.0 {
                return 0.0;
            }
            (scale(self.n, -press), self.through, press)
        };
        let arm = cross(through, gone) / 1000.0;
        let m = &mut f[self.member];
        m.n -= dot(gone, self.e);
        m.v -= dot(gone, pe);
        m.m -= arm;
        if let (Some(eo), Some(t)) = (self.on_axis, f.get_mut(self.on)) {
            t.n += dot(gone, eo);
            t.v += dot(gone, perp(eo));
            t.m += arm;
        }
        force
    }

    pub(crate) fn check(
        &self,
        force: f64,
        sc: ServiceClass,
        dur: LoadDuration,
    ) -> Vec<CheckResult> {
        if force <= 0.0 {
            return vec![];
        }
        if let Some(s) = &self.step {
            let case = StepCase {
                name: String::new(),
                duration: dur,
                n: force,
            };
            let r = check_step_joint(s, &[case]);
            return r
                .cases
                .into_iter()
                .flat_map(|c| c.checks)
                .map(|mut c| {
                    c.title = format!("{}: {}", self.name, lower_first(&c.title));
                    c
                })
                .collect();
        }
        let fd = |cl: StrengthClass, ang: f64| {
            k_mod(cl.kind(), sc, dur) * f_c_alpha(cl, ang) / gamma_m(cl.kind())
        };
        let s_face = force * 1000.0 / self.a_face;
        let f_face = fd(self.strut, 90.0 - self.alpha_deg);
        let s_90 = force * 1000.0 / self.a_ef;
        let f_90 = k_mod(self.chord.kind(), sc, dur) * in_n_mm2(self.chord.props().f_c90_k)
            / gamma_m(self.chord.kind());
        vec![
            CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                format!("{}: compresiune oblică în capătul tăiat la față", self.name),
                s_face / f_face,
                vec![
                    v("Fc", force, "kN"),
                    v("A", self.a_face, "mm²"),
                    v("σc,α,d", s_face, "N/mm²"),
                    v("α", 90.0 - self.alpha_deg, "°"),
                    v("fc,α,d", f_face, "N/mm²"),
                ],
            ),
            CheckResult::new_or_zero(
                "EC5 6.1.5 (6.3)",
                format!("{}: compresiune ⊥ fibre în piesa care primește", self.name),
                s_90 / f_90,
                vec![
                    v("Fc", force, "kN"),
                    v("A_ef", self.a_ef, "mm²"),
                    v("σc,90,d", s_90, "N/mm²"),
                    v("kc,90", 1.0, ""),
                    v("fc,90,d", f_90, "N/mm²"),
                ],
            ),
        ]
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default()
}

/// Toate contactele pe o ipoteză: eforturile rămase în tije și verificările, pe piesă.
pub(crate) fn relieve_all(
    contacts: &[FitContact],
    f: &mut [MemberForces],
    sc: ServiceClass,
    dur: LoadDuration,
) -> Vec<(usize, CheckResult)> {
    let mut out = Vec::new();
    for c in contacts {
        let force = c.relieve(f);
        out.extend(c.check(force, sc, dur).into_iter().map(|k| (c.member, k)));
    }
    out
}

/// La fel, cu eforturile date în capătul fiecărei piese (`ends[i]` = distanța de la nod la capăt).
pub(crate) fn relieve_ends(
    contacts: &[FitContact],
    ends: &[f64],
    f: &mut [AsmForces],
    sc: ServiceClass,
    dur: LoadDuration,
) -> Vec<(usize, CheckResult)> {
    let s0 = |i: usize| ends.get(i).copied().unwrap_or(0.0);
    let mut node: Vec<MemberForces> = f
        .iter()
        .enumerate()
        .map(|(i, x)| MemberForces {
            n: x.n,
            v: x.v,
            m: x.m + s0(i) * x.v / 1000.0,
            p: x.p,
        })
        .collect();
    let out = relieve_all(contacts, &mut node, sc, dur);
    for (i, (x, y)) in f.iter_mut().zip(&node).enumerate() {
        x.n = y.n;
        x.v = y.v;
        x.m = y.m - s0(i) * y.v / 1000.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::{check_node, tests::truss_node, NodeCase};

    /// Contrafișă la 45° pe o grindă continuă (reazemul), prinse cu placă.
    fn brace(fit: Option<EndFit>) -> NodeSpec {
        let mut s = truss_node();
        s.members.truncate(2);
        s.members[1].angle_deg = 45.0;
        s.members[1].fit = fit;
        s
    }
    fn case(n: f64, v: f64) -> NodeCase {
        NodeCase {
            name: "c".into(),
            duration: LoadDuration::MediumTerm,
            forces: vec![
                MemberForces::default(),
                MemberForces {
                    n,
                    v,
                    ..Default::default()
                },
            ],
        }
    }
    fn notch(t_v: f64) -> EndFit {
        EndFit {
            t_v,
            ..EndFit::flush(0)
        }
    }

    #[test]
    fn end_comes_to_the_face() {
        let s = brace(Some(EndFit::flush(0)));
        let r = fitted(&s);
        let (m, o) = (&r.members[1], &r.members[0]);
        assert!((m.end - o.h / 2.0 / 45f64.to_radians().sin()).abs() < 1e-9);
        // fiecare punct al capătului stă pe fața grinzii
        let (e, n) = (dir(45.0), perp(dir(45.0)));
        for y in [-m.h / 2.0, 0.0, m.h / 2.0] {
            let p = add(
                scale(e, m.end + y * m.end_cut_deg.to_radians().tan()),
                scale(n, y),
            );
            assert!((p[1] - o.h / 2.0).abs() < 1e-9, "{p:?}");
        }
        let (shapes, pockets) = outlines(&s);
        assert!(pockets.is_empty());
        assert!(shapes[1].iter().all(|p| p[1] >= o.h / 2.0 - 1e-9));
        assert_eq!(shapes[1].len(), 4);
    }

    #[test]
    fn front_step_goes_t_v_deep_and_bisects() {
        let s = brace(Some(notch(30.0)));
        let (shapes, pockets) = outlines(&s);
        let top = s.members[0].h / 2.0;
        let low = shapes[1].iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        assert!((low - (top - 30.0)).abs() < 1e-9, "{low}");
        assert_eq!(shapes[1].len(), 5);
        let p = &pockets[0].outline;
        // fața pragului face 90° + α/2 cu axa piesei
        let face = sub(p[1], p[0]);
        let ang = (dot(face, dir(45.0)) / face[0].hypot(face[1]))
            .acos()
            .to_degrees();
        assert!((ang - 112.5).abs() < 1e-9, "{ang}");
    }

    #[test]
    fn step_carries_the_compression() {
        let c = [case(-20.0, 0.0)];
        let r = check_node(&brace(Some(notch(30.0))), &c);
        let k = &r.cases[0];
        assert!(k.bolts.iter().map(|b| b.f_abs).fold(0.0, f64::max) < 1e-6);
        let u = |what: &str| {
            let all = k.members.iter().flat_map(|m| &m.checks);
            all.filter(|c| c.title.contains(what))
                .map(|c| c.values[0].value)
                .next()
        };
        // σ = 20000·cos²(22,5°)/(100·30) = 5,690 N/mm²
        let s = u("compresiune pe fața pragului, piesa comprimată").unwrap();
        assert!((s - 5.690).abs() < 1e-3, "{s}");
        // τ = 20000·cos45°/(0,67·100·240)
        let t = u("forfecarea").unwrap();
        assert!((t - 20e3 * 45f64.to_radians().cos() / (0.67 * 100.0 * 240.0)).abs() < 1e-6);
        assert!(r
            .geometry
            .iter()
            .any(|c| c.title.contains("adâncimea pragului")));
        // întinderea rămâne toată în tije
        let pull = [case(30.0, 0.0)];
        let (a, b) = (
            check_node(&brace(Some(notch(30.0))), &pull),
            check_node(
                &brace(Some(EndFit {
                    contact: false,
                    ..notch(30.0)
                })),
                &pull,
            ),
        );
        assert!((a.cases[0].utilization - b.cases[0].utilization).abs() < 1e-12);
    }

    #[test]
    fn a_case_that_fails_with_contact_keeps_the_forces_in_the_fasteners() {
        // 30 kN strivesc pragul de 30 mm (σ = 8,5 > 6,2 N/mm²): ipoteza rămâne cu tot în tije
        let c = [case(-30.0, 0.0)];
        let with = check_node(&brace(Some(notch(30.0))), &c);
        let off = EndFit {
            contact: false,
            ..notch(30.0)
        };
        let without = check_node(&brace(Some(off)), &c);
        assert!(without.cases[0].utilization < 1.0);
        assert!((with.cases[0].utilization - without.cases[0].utilization).abs() < 1e-12);
        let checks = with.cases[0].members.iter().flat_map(|m| &m.checks);
        assert!(!checks.into_iter().any(|c| c.title.contains("prag")));
    }

    #[test]
    fn flush_end_presses_only_across_the_face() {
        let s = brace(Some(EndFit::flush(0)));
        let k = &contacts(&s)[0];
        let mut f = case(-30.0, 0.0).forces;
        let press = k.relieve(&mut f);
        let c45 = 45f64.to_radians().cos();
        assert!((press - 30.0 * c45).abs() < 1e-9);
        // în tije rămâne forța din lungul feței și momentul apăsării față de nod
        let left = add(scale(k.e, f[1].n), scale(perp(k.e), f[1].v));
        assert!(
            left[1].abs() < 1e-9 && (left[0] + 30.0 * c45).abs() < 1e-9,
            "{left:?}"
        );
        assert!((f[1].m - k.through[0] * press / 1000.0).abs() < 1e-9);
        // fața are 160/sin45° = 226 mm, cu mijlocul la 80 mm de perpendiculara din nod: apăsarea
        // vine la un sfert de față de mijloc (23,4 mm de perpendiculară), pe un bloc de 113 mm
        assert!(
            (k.through[0] - (80.0 - 80.0 / c45 / 2.0)).abs() < 1e-9,
            "{:?}",
            k.through
        );
        let r = k.check(press, ServiceClass::SC1, LoadDuration::MediumTerm);
        assert!((r[0].values[2].value - press * 1e3 / (100.0 * 80.0 / c45)).abs() < 1e-9);
    }

    #[test]
    fn force_on_a_piece_that_is_not_the_bearing_moves_to_it() {
        let mut s = truss_node();
        let mut left = s.members[1].clone();
        left.angle_deg = 135.0;
        s.members.insert(1, left);
        // diagonala din dreapta stă pe cea din stânga, care nu e reazemul
        s.members[2].fit = Some(notch(20.0));
        s.members[2].fit.as_mut().unwrap().on = 1;
        let k = &contacts(&s)[0];
        let mut f = vec![MemberForces::default(); 3];
        f[2].n = -10.0;
        k.relieve(&mut f);
        let load = |i: usize| {
            let e = dir(s.members[i].angle_deg);
            add(scale(e, f[i].n), scale(perp(e), f[i].v))
        };
        let want = scale(dir(s.members[2].angle_deg), -10.0);
        assert!(f[2].n.abs() < 1e-12);
        assert!((load(1)[0] - want[0]).abs() < 1e-9 && (load(1)[1] - want[1]).abs() < 1e-9);
    }
}
