//! Căpriorul așezat pe pană (cosoroabă, pană intermediară, pană de coamă): crestătură orizontală
//! în căprior și șuruburi bătute de sus, prin căprior, în pană.
//!
//! Geometria, în planul vertical al căpriorului: originea în axa penei, la fața ei de sus; u
//! orizontal spre streașină (în josul pantei), z în sus. Crestătura e un triunghi cu latura
//! orizontală s = t/sin α pe pană, terminată la muchia penei dinspre streașină (u = b_p/2).
//!
//! Forțele căpriorului pe pană: F_v (apasă, +), F_h (spre streașină, +), F_l (în lungul penei).
//! Echilibrul se scrie fără frecare: contactul duce doar forța verticală de apăsare, șuruburile
//! duc împingerea și ridicarea. La un șurub înclinat cu β față de verticală (capul spre streașină):
//! - apăsare (F_v ≥ F_h·tan β): lateral F_h/cos β, contact F_v − F_h·tan β;
//! - ridicare: lateral F_h·cos β + F_v·sin β, axial F_h·sin β − F_v·cos β, contact 0.
//!
//! La coamă, doi căpriori față în față se sprijină unul în altul (tăieturi verticale): partea comună
//! a împingerilor spre interior trece prin contactul lor, nu prin șuruburi.
//!
//! Unități: mm, N/mm²; forțele la intrare în kN, momentele în kNm.

use wc_common::units::{in_kg_m3, in_n_mm2};
use wc_common::{v, CheckResult};
use wc_ec5::uls::{notch_k_v, Notch};
use wc_materials::coefficients::{gamma_m, k_cr, k_mod, GAMMA_M_CONNECTIONS};

use crate::axial::AxialCapacity;
use crate::fastener::{Fastener, FastenerKind};
use crate::joint::{fastener_shear, JointMember, JointSpec, JointType};
use crate::slip::k_ser;
use crate::spacing::{k_ef, screw_spacing};
use crate::step_joint::f_c_alpha;

const SPACING: &str = "Distanțe minime la șuruburi";

// γ_M al tablei plăcuței-ancoră (SR EN 1993-1-1/NA, γ_M2: ruperea în secțiunea cu găuri)
use wc_materials::steel::GAMMA_M2 as GAMMA_M_ANCHOR;

mod case;
mod types;
use case::Seat;
pub use types::*;
#[cfg(test)]
mod tests;

/// Crestătura cu adâncimea cerută, limitată la lățimea disponibilă a penei: (s, t).
fn seat_of(s: &SeatSpec) -> (f64, f64) {
    let max = if s.position == SeatPosition::Ridge {
        s.purlin.b / 2.0
    } else {
        s.purlin.b
    };
    let sin = s.slope_deg.to_radians().sin();
    if sin * max <= s.depth.max(0.0) {
        (max, max * sin)
    } else {
        (s.depth.max(0.0) / sin, s.depth.max(0.0))
    }
}

pub fn seat_geometry(s: &SeatSpec) -> SeatGeometry {
    let a = s.slope_deg.to_radians();
    let b = s.tilt_deg.to_radians();
    let half = s.purlin.b / 2.0;
    let (seat, depth) = seat_of(s);
    // adâncimea crestăturii în dreptul șurubului
    let at = ((s.screw_u - (half - seat)).max(0.0) * a.sin()).min(depth);
    let l_rafter = (s.rafter.h - at) / (a - b).cos();
    let l_purlin = (s.fastener.length - l_rafter).max(0.0);
    let mid_u = s.screw_u + l_rafter / 2.0 * b.sin();
    let a3 = match s.position {
        SeatPosition::Eave => (s.tail - mid_u) / a.cos(),
        SeatPosition::Top | SeatPosition::Ridge => (s.tail + mid_u) / a.cos(),
        SeatPosition::Over => f64::INFINITY,
    };
    SeatGeometry {
        seat,
        depth,
        h_ef: s.rafter.h - depth,
        l_rafter,
        l_purlin,
        a3: a3.min(1e4),
        edge_out: half - s.screw_u + l_purlin / 2.0 * b.sin(),
        edge_in: half + s.screw_u - l_purlin / 2.0 * b.sin(),
        tip_u: s.screw_u - l_purlin * b.sin(),
        tip_z: l_purlin * b.cos(),
        rise: s.purlin.h / 2.0 * a.cos() + (half - seat) * a.sin() + s.rafter.h / 2.0,
    }
}

/// Plăcuțele-ancoră la ridicarea `up` [kN]: cuiele, tabla și despicarea celor două piese
/// (ETA-08/0186, 2.2 și anexa B, relația B.1).
fn anchor_checks(s: &SeatSpec, a: &SeatAnchor, up: f64, k_conn: f64) -> Vec<CheckResult> {
    let rho = in_kg_m3(
        s.rafter
            .material
            .props()
            .rho_k
            .min(s.purlin.material.props().rho_k),
    );
    let dens = (rho / 350.0).min(1.0).sqrt();
    let nail = k_conn * dens * a.f_nail_k;
    let steel = a.f_steel_k / GAMMA_M_ANCHOR;
    let mut out = vec![CheckResult::new_or_zero(
        a.eta.as_str(),
        "Plăcuțele-ancoră la ridicarea din vânt",
        up / nail.min(steel),
        vec![
            v("F1,Ed", up, "kN"),
            v("FRk,H", a.f_nail_k, "kN"),
            v("FRk,S", a.f_steel_k, "kN"),
            v("k_dens", dens, ""),
            v("F1,Rd", nail.min(steel), "kN"),
        ],
    )];
    let ca = s.slope_deg.to_radians().cos();
    for (name, m, f) in [
        ("penei", &s.purlin, up),
        ("căpriorului", &s.rafter, up * ca),
    ] {
        let he = (a.length / 2.0 - ANCHOR_END).min(m.h * 0.999).max(1.0);
        let rd = k_conn * 14.0 * m.b * (he / (1.0 - he / m.h)).sqrt() / 1000.0;
        out.push(CheckResult::new_or_zero(
            "EC5 8.1.4 (8.4)",
            format!("Despicarea {name} la plăcuțele-ancoră"),
            f / rd,
            vec![
                v("F90,Ed", f, "kN"),
                v("he", he, "mm"),
                v("h", m.h, "mm"),
                v("b", m.b, "mm"),
                v("F90,Rd", rd, "kN"),
            ],
        ));
    }
    out
}

pub fn check_seat(s: &SeatSpec, cases: &[SeatCase]) -> SeatReport {
    let g = seat_geometry(s);
    let layout = layout_checks(s, &g);
    let seat = Seat::new(s, &g);
    let results: Vec<SeatCaseResult> = cases.iter().map(|c| seat.case(c)).collect();

    let governing = (0..results.len()).max_by(|&i, &j| {
        results[i]
            .max_utilization
            .total_cmp(&results[j].max_utilization)
    });
    let max_utilization = layout
        .iter()
        .map(|x| x.utilization)
        .chain(
            results
                .iter()
                .flat_map(|c| c.checks.iter().map(|x| x.utilization)),
        )
        .fold(0.0, f64::max);
    let notes = method_notes(s, seat.shift, &seat.axial);
    let k_ser = s.count as f64
        * k_ser(
            &s.fastener,
            in_kg_m3(seat.pr.rho_mean),
            Some(in_kg_m3(seat.pp.rho_mean)),
        )
        / 1000.0;
    SeatReport {
        geometry: g,
        layout,
        cases: results,
        governing,
        max_utilization,
        k_ser,
        notes,
    }
}

/// Alcătuirea: adâncimea crestăturii, filetul în pană și vârful șurubului.
fn layout_checks(s: &SeatSpec, g: &SeatGeometry) -> Vec<CheckResult> {
    let f = &s.fastener;
    let mut layout = vec![CheckResult::new(
        "regulă constructivă",
        "Adâncimea crestăturii, cel mult o treime din căprior",
        g.depth / (s.rafter.h / 3.0),
        vec![
            v("t", g.depth, "mm"),
            v("h/3", s.rafter.h / 3.0, "mm"),
            v("s", g.seat, "mm"),
        ],
    )];
    let pen_min = 6.0 * f.d;
    layout.push(CheckResult::new(
        "EC5 8.7.2(3)",
        "Filetul în pană, cel puțin 6·d",
        pen_min / g.l_purlin.min(f.thread_length()).max(1e-9),
        vec![
            v("l_pană", g.l_purlin, "mm"),
            v("l_filet", f.thread_length(), "mm"),
            v("6·d", pen_min, "mm"),
        ],
    ));
    let cover = s.purlin.h - g.tip_z;
    layout.push(CheckResult::new(
        "regulă constructivă",
        "Vârful șurubului rămâne în pană",
        if cover > 0.0 {
            10.0 / cover
        } else {
            f64::INFINITY
        },
        vec![
            v("sub vârf", cover, "mm"),
            v("minim", 10.0, "mm"),
            v("h_pană", s.purlin.h, "mm"),
        ],
    ));
    layout
}

/// Ipotezele de calcul și observațiile care merg în raport.
fn method_notes(s: &SeatSpec, shift: f64, axial: &AxialCapacity) -> Vec<String> {
    let f = &s.fastener;
    let mut notes = vec![
        "Frecarea dintre căprior și pană nu se ia în calcul: împingerea merge toată în șuruburi."
            .to_string(),
        "Dacă șurubul e mai aproape de un capăt sau de o margine solicitată decât cere Tabelul 8.2, capacitatea lui la forfecare se reduce în raportul distanțelor (ca factorul de geometrie din NDS); EC5 nu dă o regulă pentru forțe mici."
            .to_string(),
    ];
    if s.position == SeatPosition::Eave {
        notes.push(format!(
            "Capătul de jos al căpriorului trebuie să treacă cu {:.0} mm de axa penei (streașina).",
            s.tail
        ));
    }
    if shift > 0.0 {
        notes.push(format!("La coamă șuruburile celor doi căpriori se încrucișează în pană: se bat decalat, la {shift:.0} mm de mijlocul căpriorului, unul într-o parte și unul în cealaltă."));
    }
    if f.kind == FastenerKind::Screw && !axial.note.is_empty() {
        notes.push(axial.note.clone());
    }
    notes
}

/// Alege șurubul: prima tijă din listă (de la cea mai mică) cu care trec toate ipotezele, cu
/// adâncimea crestăturii, înclinarea și poziția potrivite; dacă niciuna nu trece, cea mai apropiată.
pub fn design_seat(base: &SeatSpec, cases: &[SeatCase], fasteners: &[Fastener]) -> SeatSpec {
    let half = base.purlin.b / 2.0;
    let mut best: Option<(f64, SeatSpec)> = None;
    for f in fasteners {
        for count in [1usize, 2] {
            let mut here: Option<(f64, SeatSpec)> = None;
            for depth in [
                base.rafter.h / 6.0,
                base.rafter.h / 5.0,
                base.rafter.h / 4.0,
                base.rafter.h / 3.0,
            ] {
                let mut s = SeatSpec {
                    fastener: *f,
                    count,
                    depth: depth.floor(),
                    ..base.clone()
                };
                let seat = seat_of(&s).0;
                let rho = in_kg_m3(s.rafter.material.props().rho_k);
                let m = screw_spacing(f, rho, 0.0);
                // pe lățimea căpriorului = ⊥ fibrele lui, dar în lungul fibrelor penei
                s.a2 = m.a2.max(m.a1).ceil();
                // la coamă șurubul ⟂ pe căprior intră mai departe de capăt; în rest cel vertical
                let tilts = match s.position {
                    SeatPosition::Ridge | SeatPosition::Top => [1.0, 0.5, 0.0],
                    // înclinat iese prin capătul căpriorului dacă streașina e scurtă
                    _ if base.slope_deg <= 40.0 => [0.0; 3],
                    _ => [0.0, 0.5, 1.0],
                };
                for k in tilts {
                    // în axa penei, cât mai departe de o margine sau de cealaltă (spre care împinge
                    // căpriorul contează mai mult), la mijlocul rezemării, la mijlocul jumătății
                    let far = (half - m.a4_c.ceil()).max(0.0);
                    for u in [0.0, -far, far, half - seat / 2.0, half / 2.0] {
                        let good = here.as_ref().is_some_and(|h: &(f64, SeatSpec)| h.0 <= 1.0);
                        if good || u < half - seat - 1e-9 {
                            continue;
                        }
                        s.tilt_deg = k * base.slope_deg;
                        s.screw_u = u;
                        // alcătuirea singură nu trece: nu are rost calculul pe ipoteze
                        let mut r = check_seat(&s, &[]).max_utilization;
                        if r <= 1.0 {
                            r = r.max(check_seat(&s, cases).max_utilization);
                        } else {
                            r += 10.0;
                        }
                        if here.as_ref().is_none_or(|h| r < h.0 - 1e-9) {
                            here = Some((r, s.clone()));
                        }
                    }
                }
            }
            let Some(h) = here else { continue };
            let ok = h.0 <= 1.0;
            if best.as_ref().is_none_or(|b| h.0 < b.0) {
                best = Some(h);
            }
            if ok {
                return best.unwrap().1;
            }
        }
    }
    best.map_or_else(|| base.clone(), |b| b.1)
}
