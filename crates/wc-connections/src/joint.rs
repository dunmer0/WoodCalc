//! Verificarea unei îmbinări cu tije: un grup de `rows × per_row` tije, centrat pe piesa 1,
//! încărcat cu N (în lungul fibrelor piesei 1), V (perpendicular, în plan), M (în plan, în
//! centrul grupului) și o forță axială în tije.
//!
//! Convenții:
//! - piesa 1 = piesa ale cărei fibre dau axa x a grupului (de regulă bara care se prinde);
//! - piesa 2 are fibrele la unghiul `angle_deg` față de piesa 1 (lemn-lemn); la oțel-lemn nu există;
//! - tijele sunt pe `rows` rânduri paralele cu fibrele piesei 1, la distanța a2, câte `per_row` pe
//!   rând la distanța a1; grupul e centrat pe înălțimea piesei 1 (a4 rezultă);
//! - `both_faces`: îmbinarea se repetă simetric pe cealaltă față (eclise / plăci pe ambele fețe,
//!   cuie bătute din ambele părți); numărul de tije se dublează.

use wc_common::{v, CheckResult};
use wc_materials::coefficients::{k_mod, GAMMA_M_CONNECTIONS};

use crate::axial::{axial_capacity, AxialCapacity};
use crate::capacity::{f_h_k, johansen, Mode, ShearCapacity, ShearConfig};
use crate::fastener::FastenerKind;
use crate::slip::k_ser;
use crate::spacing::{k_ef, min_spacing, opposite_faces, MinSpacing};

mod case;
mod types;
use case::Group;
pub use types::*;
#[cfg(test)]
mod tests;

/// NP 005-2022 4.5.1: factorul de suprarezistență și factorul de degradare.
pub const GAMMA_RD: f64 = 1.2;
pub const BETA_SD: f64 = 0.8;

/// Grosimile efective (t1, t2) pentru formulele Johansen și pătrunderea în piesa din vârf.
struct Thick {
    cfg_t1: f64,
    cfg_t2: f64,
    t_pen: f64,
    t_head: f64,
}

fn thicknesses(s: &JointSpec) -> Thick {
    let f = &s.fastener;
    // `.min(..).max(0.0)` în loc de `clamp`: o grosime negativă din date nu oprește programul
    let long = matches!(f.kind, FastenerKind::Bolt | FastenerKind::Dowel) || f.length <= 0.0;
    let m1 = s.member1.t;
    let m2 = s.member2.map(|m| m.t).unwrap_or(0.0);
    match s.joint {
        JointType::TimberSingle => {
            let t2 = if long {
                m2
            } else {
                (f.length - m1).min(m2).max(0.0)
            };
            Thick {
                cfg_t1: m1,
                cfg_t2: t2,
                t_pen: t2,
                t_head: m1,
            }
        }
        JointType::TimberDouble => {
            let t1 = if long {
                m1
            } else {
                (f.length - m1 - m2).min(m1).max(0.0)
            };
            Thick {
                cfg_t1: t1,
                cfg_t2: m2,
                t_pen: t1,
                t_head: m1,
            }
        }
        JointType::SteelSingle { plate_t } => {
            let t1 = if long {
                m1
            } else {
                (f.length - plate_t).min(m1).max(0.0)
            };
            Thick {
                cfg_t1: t1,
                cfg_t2: 0.0,
                t_pen: t1,
                t_head: 0.0,
            }
        }
        JointType::SteelOuter { .. } => Thick {
            cfg_t1: 0.0,
            cfg_t2: m1,
            t_pen: m1,
            t_head: 0.0,
        },
        JointType::SteelCenter { plate_t } => {
            let t1 = ((m1 - plate_t) / 2.0).max(0.0);
            Thick {
                cfg_t1: t1,
                cfg_t2: 0.0,
                t_pen: t1,
                t_head: t1,
            }
        }
    }
}

struct Ctx<'a> {
    s: &'a JointSpec,
    th: Thick,
    rho1: f64,
    rho2: f64,
    axial: AxialCapacity,
}

impl<'a> Ctx<'a> {
    /// Densitățile, grosimile de calcul și capacitatea axială a tijei pentru alcătuirea `s`.
    fn new(s: &'a JointSpec) -> Self {
        let p1 = s.member1.material.props();
        let rho1 = wc_common::units::in_kg_m3(p1.rho_k);
        let rho2 = if s.joint.is_steel() { None } else { s.member2 }
            .map(|m| wc_common::units::in_kg_m3(m.material.props().rho_k))
            .unwrap_or(rho1);
        let th = thicknesses(s);
        let (rho_point, rho_head) = match s.joint {
            JointType::TimberSingle => (rho2, rho1),
            JointType::TimberDouble => (rho1, rho1),
            _ => (rho1, 1e6),
        };
        let fc90 = wc_common::units::in_n_mm2(p1.f_c90_k);
        let axial = axial_capacity(
            &s.fastener,
            rho_point,
            rho_head,
            th.t_pen,
            th.t_head,
            90.0,
            fc90,
        );
        Ctx {
            s,
            th,
            rho1,
            rho2,
            axial,
        }
    }

    fn shear(&self, a1: f64, a2: f64) -> (ShearCapacity, f64, f64) {
        let f = &self.s.fastener;
        let fh1 = f_h_k(f, self.rho1, a1);
        let fh2 = f_h_k(f, self.rho2, a2);
        let (t1, t2) = (self.th.cfg_t1, self.th.cfg_t2);
        let cfg = match self.s.joint {
            JointType::TimberSingle => ShearConfig::TimberSingle { t1, t2, fh1, fh2 },
            JointType::TimberDouble => ShearConfig::TimberDouble { t1, t2, fh1, fh2 },
            JointType::SteelSingle { plate_t } => ShearConfig::SteelSingle {
                t_steel: plate_t,
                t1,
                fh: fh1,
            },
            JointType::SteelOuter { plate_t } => ShearConfig::SteelOuter {
                t_steel: plate_t,
                t2,
                fh: fh1,
            },
            JointType::SteelCenter { .. } => ShearConfig::SteelCenter { t1, fh: fh1 },
        };
        (johansen(f, cfg, self.axial.f_ax_rk), fh1, fh2)
    }
}

/// Capacitatea unei tije la unghiurile date față de fibre, pentru alcătuirea din `s` (folosită
/// și de nodurile cu mai multe piese, unde fiecare tijă are unghiul ei).
#[derive(Debug, Clone, PartialEq)]
pub struct FastenerShear {
    /// Modurile Johansen pe un plan de forfecare [N]
    pub cap: ShearCapacity,
    pub fh1: f64,
    pub fh2: f64,
    /// Fax,Rk pentru efectul de frânghie [N]
    pub f_ax_rk: f64,
    pub planes: usize,
    /// Grosimile folosite în formulele Johansen [mm]
    pub t1: f64,
    pub t2: f64,
}

/// Capacitatea Johansen a unei tije din îmbinarea `s`, la unghiurile α1 (piesa 1) și α2 (piesa 2).
pub fn fastener_shear(s: &JointSpec, alpha1: f64, alpha2: f64) -> FastenerShear {
    let ctx = Ctx::new(s);
    let (t1, t2) = (ctx.th.cfg_t1, ctx.th.cfg_t2);
    let (cap, fh1, fh2) = ctx.shear(alpha1, alpha2);
    FastenerShear {
        cap,
        fh1,
        fh2,
        f_ax_rk: ctx.axial.f_ax_rk,
        planes: s.joint.shear_planes(),
        t1,
        t2,
    }
}

/// Unghiul (0…90°) dintre o direcție și fibrele unei piese.
fn grain_angle(dir_rad: f64, grain_rad: f64) -> f64 {
    wc_common::geom::fold_to_grain((dir_rad - grain_rad).to_degrees())
}

/// Pozițiile tijelor dintr-o față, față de centrul grupului [mm].
pub fn positions(rows: usize, per_row: usize, a1: f64, a2: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(rows * per_row);
    for j in 0..rows {
        for i in 0..per_row {
            out.push((
                (i as f64 - (per_row as f64 - 1.0) / 2.0) * a1,
                (j as f64 - (rows as f64 - 1.0) / 2.0) * a2,
            ));
        }
    }
    out
}

/// Verifică îmbinarea pentru ipotezele date.
pub fn check_joint(s: &JointSpec, cases: &[JointCase]) -> JointReport {
    let group = Group::new(s);
    let mut notes = Vec::new();
    let mut geometry = group.geometry(&mut notes);
    group.hierarchy(&mut geometry, &mut notes);

    let mut out_cases = Vec::with_capacity(cases.len());
    let mut gov: Option<(usize, f64)> = None;
    let mut gov_angles = (0.0, s.angle_deg);
    let mut case_max = 0.0f64;
    for (ci, c) in cases.iter().enumerate() {
        let r = group.case(c);
        // ipoteza determinantă după capacitate (distanțele minime sunt aceleași în toate)
        let cap_u = r
            .checks
            .iter()
            .filter(|c| !c.title.starts_with("Distanțe"))
            .map(|c| c.utilization)
            .fold(0.0, f64::max);
        if gov.is_none_or(|(_, u)| cap_u > u) {
            gov = Some((ci, cap_u));
            gov_angles = (r.alpha1, r.alpha2);
        }
        case_max = case_max.max(r.utilization);
        out_cases.push(r);
    }

    let Group {
        ref ctx,
        a4,
        rows,
        per_row,
        faces,
        nt,
        planes,
        ..
    } = group;
    let f = &s.fastener;
    let (cap, fh1, fh2) = ctx.shear(gov_angles.0, gov_angles.1);
    let ks = group.k_ser();
    let values = group.values(fh1, fh2, ks);
    if !ctx.axial.note.is_empty() {
        notes.push(ctx.axial.note.clone());
    }
    let geo_max = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    JointReport {
        title: format!(
            "{} Ø{} · {} · {} × {}{}",
            f.kind.label(),
            f.d,
            s.joint.label(),
            rows,
            per_row,
            if faces == 2 { " pe fiecare față" } else { "" }
        ),
        fasteners: nt,
        shear_planes: planes,
        a4,
        values,
        modes: cap
            .modes
            .iter()
            .map(|m| Mode {
                name: m.name.clone(),
                value: m.value / 1000.0,
                ductile: m.ductile,
            })
            .collect(),
        f_v_rk: cap.f_v_rk * planes as f64 / 1000.0,
        k_ser: ks,
        k_ser_joint: ks * planes as f64 * nt as f64 / 1000.0,
        geometry,
        cases: out_cases,
        governing: gov.map(|g| g.0),
        max_utilization: geo_max.max(case_max),
        notes,
    }
}

/// Cel mai mic număr de tije pe rând (≤ `max`) pentru care îmbinarea trece; `None` dacă nu se poate.
pub fn required_per_row(
    s: &JointSpec,
    cases: &[JointCase],
    max: usize,
) -> Option<(usize, JointReport)> {
    let mut spec = s.clone();
    for n in 1..=max {
        spec.per_row = n;
        let r = check_joint(&spec, cases);
        if r.max_utilization <= 1.0 + 1e-9 {
            return Some((n, r));
        }
    }
    None
}
