//! Papuc metalic sudat (aparat de reazem): placă de bază, două plăci laterale (U), rigidizări,
//! prins în piesa de lemn cu tije prin plăcile laterale și ancorat în beton.
//!
//! Modelul pieselor e din plăci ([`Plate3`]), ca editorul liber de plăci să poată folosi mai
//! târziu aceleași verificări; șablonul de aici generează plăcile din câteva dimensiuni.
//!
//! Sistemul de axe: z normal pe placa de bază (spre piesă), x în lungul plăcii de bază, în planul
//! plăcilor laterale, y transversal. Originea e punctul în care axa piesei atinge placa de bază.
//! Piesa e înclinată cu `angle_deg` față de normala pe placă (0 = perpendiculară), spre +x.
//!
//! Drumul forțelor:
//! - compresiunea normală pe placa de bază trece prin contactul capătului piesei (tăiat paralel
//!   cu placa); restul (forța tangențială, întinderea, momentul) trece prin tije în plăcile
//!   laterale — calculat cu solverul de noduri (piesa legată de placa fixă prin tije-arc);
//! - plăcile laterale → sudurile de colț pe placa de bază → placa de bază → ancore / beton.

use wc_common::utilization;
use wc_common::{v, CheckResult, ServiceClass};
use wc_materials::coefficients::{gamma_m, k_mod};
use wc_materials::StrengthClass;

use crate::anchors::{check_group, ConcreteBlock, GroupLoad};
use crate::node::{check_node, FastenerGroup, Link, NodeCase, PlatePosition};
use crate::steel::{
    anchor_interaction, bearing_c, f_jd, fillet_rd, l_eff_row, t_stub, AnchorDesign, AnchorKind,
};

mod geometry;
mod types;
pub(crate) use geometry::*;
pub use types::*;
#[cfg(test)]
mod tests;

/// Verifică papucul pentru ipotezele date.
pub fn check_shoe(sp: &ShoeSpec, cases: &[ShoeCase]) -> ShoeReport {
    let mut notes = Vec::new();
    let mut geometry = Vec::new();
    let ns = node_spec(sp);
    let node_cases: Vec<NodeCase> = cases
        .iter()
        .map(|c| NodeCase {
            name: c.name.clone(),
            duration: c.duration,
            forces: vec![split(sp, &c.forces).1],
        })
        .collect();
    let node = check_node(&ns, &node_cases);
    let (plates, holes, member_box, items) = geometry3(sp, &node);
    geometry.extend(node.geometry.iter().cloned());

    // geometrie: piesa încape între plăcile laterale, plăcile laterale pe placa de bază
    let so = side_outline(sp);
    let bp = &sp.base;
    let (bx0, bx1) = (bp.offset_x - bp.length / 2.0, bp.offset_x + bp.length / 2.0);
    let foot_x: Vec<f64> = so
        .iter()
        .filter(|p| p[1].abs() < 1e-6)
        .map(|p| p[0])
        .collect();
    let fx0 = foot_x.iter().cloned().fold(f64::INFINITY, f64::min);
    let fx1 = foot_x.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if fx0 < bx0 - 1e-6 || fx1 > bx1 + 1e-6 {
        geometry.push(CheckResult::new_or_zero(
            "papuc",
            "Plăcile laterale stau pe placa de bază",
            f64::INFINITY,
            vec![v("x laterală", fx0, "mm"), v("x laterală", fx1, "mm")],
        ));
    }
    let y_out = sp.member.b / 2.0 + sp.side.t;
    if y_out > bp.width / 2.0 + 1e-6 {
        geometry.push(CheckResult::new_or_zero(
            "papuc",
            "Plăcile laterale încap pe lățimea plăcii de bază",
            f64::INFINITY,
            vec![v("b + 2t", 2.0 * y_out, "mm"), v("lățime", bp.width, "mm")],
        ));
    }
    if let Some(a) = &sp.anchors {
        let e = a.concrete.edges;
        let over = [
            (e[0], -bx0),
            (e[1], bx1),
            (e[2], bp.width / 2.0),
            (e[3], bp.width / 2.0),
        ]
        .iter()
        .filter(|(edge, ext)| *edge > 0.0 && *ext > *edge + 1e-6)
        .map(|(edge, ext)| ext - edge)
        .fold(0.0, f64::max);
        if over > 0.0 {
            notes.push(format!(
                "Placa de bază iese cu {over:.0} mm peste marginea betonului: strivirea betonului se calculează pe toată amprenta, verifică rezemarea."
            ));
        }
    }
    let outside = node
        .bolts
        .iter()
        .filter(|b| !crate::geometry::inside(&so, b.p))
        .count();
    if outside > 0 {
        geometry.push(CheckResult::new_or_zero(
            "papuc",
            "Tijele sunt pe plăcile laterale",
            f64::INFINITY,
            vec![v("în afară", outside as f64, "tije")],
        ));
    }
    if sp.side.height + 1e-6 < sp.member.h * 0.5 {
        notes.push("Plăcile laterale acoperă mai puțin de jumătate din înălțimea piesei.".into());
    }
    let l_weld = fx1 - fx0;
    let props = sp.member.material.props();
    let fc0k = wc_common::units::in_n_mm2(props.f_c0_k);
    let fc90k = wc_common::units::in_n_mm2(props.f_c90_k);
    let gm_t = gamma_m(sp.member.material.kind());
    let theta = sp.member.angle_deg.to_radians();

    let mut out = Vec::with_capacity(cases.len());
    for (ci, c) in cases.iter().enumerate() {
        wc_common::cancel::point();
        let kmod = k_mod(sp.member.material.kind(), sp.service_class, c.duration);
        let (contact, _) = split(sp, &c.forces);
        let (fv, m_in) = member_force(sp, &c.forces);
        let nr = &node.cases[ci];
        let mut groups: Vec<(String, Vec<CheckResult>)> = Vec::new();

        // ---- lemnul și tijele (din nodul plan) ----
        let mut timber: Vec<CheckResult> =
            nr.members.iter().flat_map(|m| m.checks.clone()).collect();
        if contact < 0.0 {
            // compresiunea pe capătul tăiat, la unghiul θ față de fibre (EC5 6.2.2 (6.16))
            let a = sp.member.b * sp.member.h / theta.cos().max(0.1);
            let sigma = -contact * 1000.0 / a;
            let fc0d = kmod * fc0k / gm_t;
            let fc90d = kmod * fc90k / gm_t;
            let fca = fc0d / (fc0d / fc90d * theta.sin().powi(2) + theta.cos().powi(2));
            timber.push(CheckResult::new_or_zero(
                "EC5 6.2.2 (6.16)",
                "Compresiunea pe capătul piesei (contact pe placa de bază)",
                utilization(sigma, fca),
                vec![
                    v("F_c", -contact, "kN"),
                    v("A", a, "mm²"),
                    v("σc,α,d", sigma, "N/mm²"),
                    v("α", sp.member.angle_deg, "°"),
                    v("fc,α,d", fca, "N/mm²"),
                ],
            ));
        }
        groups.push(("Lemnul și tijele".into(), timber));

        // ---- plăcile laterale și sudurile ----
        let mut steel = nr.plate.clone();
        // forța din tije pe plăci = cea transmisă prin tije (fără contact), câte jumătate pe placă
        let fr = [fv[0], fv[1] - contact];
        let half = [fr[0] / 2.0 * 1000.0, fr[1] / 2.0 * 1000.0];
        // momentul în centrul sudurii (x = mijlocul tălpii plăcii laterale, z = 0)
        let xc = (fx0 + fx1) / 2.0;
        let m_w = (m_in * 1e6 - (0.0 - xc) * fr[1] * 1000.0) / 2.0;
        let fwr = fillet_rd(sp.weld_a, sp.f_u);
        // grupul de suduri al unei plăci laterale: 2 cordoane pe talpă + 2 cordoane la baza
        // fiecărei rigidizări (pe direcția y), distribuție elastică
        let (gw, gt) = sp
            .gussets
            .as_ref()
            .map(|g| (g.width.min(bp.width / 2.0 - y_out).max(0.0), g.t))
            .unwrap_or((0.0, 0.0));
        let gx = gusset_xs(sp);
        let l_tot = 2.0 * l_weld + 2.0 * gw * gx.len() as f64;
        let i_w = 2.0 * l_weld.powi(3) / 12.0
            + gx.iter().map(|x| 2.0 * gw * (x - xc).powi(2)).sum::<f64>();
        let fw = if l_tot > 0.0 && i_w > 0.0 {
            (half[0] / l_tot).hypot(half[1].abs() / l_tot + m_w.abs() * (l_weld / 2.0) / i_w)
        } else {
            f64::INFINITY
        };
        steel.push(CheckResult::new_or_zero(
            "SR EN 1993-1-8 4.5.3.3",
            if gx.is_empty() {
                "Sudura plăcii laterale pe placa de bază (2 cordoane)"
            } else {
                "Sudura plăcii laterale și a rigidizărilor pe placa de bază"
            },
            utilization(fw, fwr),
            vec![
                v("a", sp.weld_a, "mm"),
                v("L", l_weld, "mm"),
                v("ΣL", l_tot, "mm"),
                v("F_w,Ed", fw, "N/mm"),
                v("F_w,Rd", fwr, "N/mm"),
            ],
        ));
        if c.forces.v_lat.abs() > 0.0 {
            // forța transversală: împinge piesa într-o placă laterală, care lucrează în consolă din
            // sudură (cu rigidizările ca nervuri), cu brațul până la centrul plăcii laterale
            let z_arm = so.iter().map(|p| p[1]).fold(0.0, f64::max) / 2.0;
            let mm = c.forces.v_lat.abs() * 1000.0 * z_arm;
            // secțiunea orizontală la bază: placa (y ∈ [yo − t, yo]) + rigidizările (y ∈ [yo, yo + w])
            let t = sp.side.t;
            let mut parts = vec![(l_weld * t, y_out - t / 2.0, l_weld * t.powi(3) / 12.0)];
            for _ in &gx {
                parts.push((gt * gw, y_out + gw / 2.0, gt * gw.powi(3) / 12.0));
            }
            let a_s: f64 = parts.iter().map(|p| p.0).sum();
            let yc = parts.iter().map(|p| p.0 * p.1).sum::<f64>() / a_s.max(1e-9);
            let i_s: f64 = parts.iter().map(|p| p.2 + p.0 * (p.1 - yc).powi(2)).sum();
            let y_far = (yc - (y_out - t)).max(y_out + if gx.is_empty() { 0.0 } else { gw } - yc);
            let sigma = mm * y_far / i_s.max(1e-9);
            steel.push(CheckResult::new_or_zero(
                "SR EN 1993-1-1 6.2.5",
                if gx.is_empty() {
                    "Încovoierea plăcii laterale din forța transversală"
                } else {
                    "Încovoierea plăcii laterale cu rigidizări din forța transversală"
                },
                utilization(sigma, sp.f_y),
                vec![
                    v("V_lat", c.forces.v_lat, "kN"),
                    v("z", z_arm, "mm"),
                    v("I", i_s, "mm⁴"),
                    v("σ", sigma, "N/mm²"),
                    v("fy", sp.f_y, "N/mm²"),
                ],
            ));
            // sudura: grupul de cordoane încovoiat în jurul unei axe pe x + forfecare
            let a = sp.weld_a;
            let mut lines = vec![
                (l_weld, y_out - t - a / 2.0, 0.0),
                (l_weld, y_out + a / 2.0, 0.0),
            ];
            for _ in &gx {
                lines.push((2.0 * gw, y_out + gw / 2.0, 2.0 * gw.powi(3) / 12.0));
            }
            let lw: f64 = lines.iter().map(|l| l.0).sum();
            let ycw = lines.iter().map(|l| l.0 * l.1).sum::<f64>() / lw;
            let iw: f64 = lines.iter().map(|l| l.2 + l.0 * (l.1 - ycw).powi(2)).sum();
            let yfw = lines
                .iter()
                .map(|l| (l.1 - ycw).abs() + if l.2 > 0.0 { gw / 2.0 } else { 0.0 })
                .fold(0.0, f64::max);
            let fw2 = (c.forces.v_lat.abs() * 1000.0 / lw).hypot(mm * yfw / iw.max(1e-9));
            steel.push(CheckResult::new_or_zero(
                "SR EN 1993-1-8 4.5.3.3",
                "Sudura plăcii laterale din forța transversală",
                utilization(fw2, fwr),
                vec![v("F_w,Ed", fw2, "N/mm"), v("F_w,Rd", fwr, "N/mm")],
            ));
        }
        groups.push(("Plăcile laterale și sudurile".into(), steel));

        // ---- placa de bază, betonul și ancorele ----
        let mut base = Vec::new();
        let fz = fv[1] * 1000.0; // > 0: smulge placa
        let fx = fv[0] * 1000.0;
        let fy = c.forces.v_lat * 1000.0;
        let my = m_in * 1e6; // în planul x–z
        let z_lat = so.iter().map(|p| p[1]).fold(0.0, f64::max) / 2.0;
        let mx = fy * z_lat;
        if let Some(a) = &sp.anchors {
            let na = a.positions.len().max(1) as f64;
            let fjd = f_jd(a.f_ck);
            let (n_rd, v_rd, rd) = a.rd();
            if fz < 0.0 {
                let cc = bearing_c(bp.t, sp.f_y, fjd);
                // amprenta: capătul piesei + plăcile laterale, lărgită cu c, în placa de bază
                let fx0b = (fx0 - cc).max(bx0);
                let fx1b = (fx1 + cc).min(bx1);
                let wy = (2.0 * y_out + 2.0 * cc).min(bp.width);
                // rigidizările lărgesc amprenta (fiecare cu ±c), dincolo de banda plăcilor laterale
                let g_ext =
                    (y_out + gw + cc).min(bp.width / 2.0) - (y_out + cc).min(bp.width / 2.0);
                let a_g = 2.0 * gx.len() as f64 * (gt + 2.0 * cc) * g_ext.max(0.0);
                let a_eff = (fx1b - fx0b).max(0.0) * wy + a_g;
                let sigma = -fz / a_eff.max(1e-9);
                base.push(CheckResult::new_or_zero(
                    "SR EN 1993-1-8 6.2.5",
                    "Strivirea betonului sub placa de bază",
                    utilization(sigma, fjd),
                    vec![
                        v("F_c", -fz / 1000.0, "kN"),
                        v("c", cc, "mm"),
                        v("A_eff", a_eff, "mm²"),
                        v("σ", sigma, "N/mm²"),
                        v("fjd", fjd, "N/mm²"),
                    ],
                ));
            }
            // întinderea în ancore: placă rigidă, ancore elastice; compresiunea micșorează
            // întinderea doar prin termenul axial
            let cx = a.positions.iter().map(|p| p[0]).sum::<f64>() / na;
            let cy = a.positions.iter().map(|p| p[1]).sum::<f64>() / na;
            let ix: f64 = a.positions.iter().map(|p| (p[0] - cx).powi(2)).sum();
            let iy: f64 = a.positions.iter().map(|p| (p[1] - cy).powi(2)).sum();
            // momentele în centrul grupului de ancore
            let my_g = my - fz * (0.0 - cx);
            let mx_g = mx;
            let v_each = fx.hypot(fy) / na / 1000.0;
            let tensions: Vec<f64> = a
                .positions
                .iter()
                .map(|p| {
                    let mut t = fz / na;
                    if ix > 0.0 {
                        t += -my_g * (p[0] - cx) / ix;
                    }
                    if iy > 0.0 {
                        t += mx_g * (p[1] - cy) / iy;
                    }
                    t.max(0.0) / 1000.0
                })
                .collect();
            let label = if a.label.is_empty() {
                String::new()
            } else {
                format!(" ({})", a.label)
            };
            // ancora cea mai întinsă (pentru T-stub)
            let mut worst: Option<(f64, usize)> = None;
            for (ai, &t) in tensions.iter().enumerate() {
                if worst.is_none_or(|w| t > w.0) {
                    worst = Some((t, ai));
                }
            }
            match (&a.design, &rd) {
                (Some(des), Some(_)) => {
                    let g = check_group(
                        &a.positions,
                        a.d,
                        des,
                        a.f_ck,
                        &a.concrete,
                        &GroupLoad {
                            tensions: tensions.clone(),
                            shear: [fx / 1000.0, fy / 1000.0],
                        },
                    );
                    for mut c in g.checks {
                        if !label.is_empty() && c.title.starts_with("Ancora") {
                            c.title = format!("{c}{label}", c = c.title);
                        }
                        base.push(c);
                    }
                    notes.extend(g.notes);
                }
                _ => {
                    let (u, ai) = tensions
                        .iter()
                        .enumerate()
                        .map(|(i, &t)| (anchor_interaction(t, n_rd, v_each, v_rd), i))
                        .fold((0.0, 0), |m, x| if x.0 > m.0 { x } else { m });
                    base.push(CheckResult::new_or_zero(
                        "SR EN 1992-4 7.2.3 (7.55)",
                        format!("Ancora cea mai solicitată{label} (N–V)"),
                        u,
                        vec![
                            v("N_Ed", tensions[ai], "kN"),
                            v("V_Ed", v_each, "kN"),
                            v("N_Rd", n_rd, "kN"),
                            v("V_Rd", v_rd, "kN"),
                        ],
                    ));
                }
            }
            if let Some((t, ai)) = worst {
                // T-stub: placa de bază între ancoră și placa laterală
                if t > 0.0 {
                    let p = a.positions[ai];
                    let dy = p[1].abs() - y_out;
                    let dx = if p[0] < fx0 {
                        fx0 - p[0]
                    } else if p[0] > fx1 {
                        p[0] - fx1
                    } else {
                        f64::INFINITY
                    };
                    let (m_raw, e_edge, trib) = if dy > 0.0 && dy <= dx {
                        let same = a
                            .positions
                            .iter()
                            .filter(|q| {
                                (q[1].signum() == p[1].signum()) && (q[1].abs() - y_out) > 0.0
                            })
                            .count()
                            .max(1);
                        (
                            dy,
                            bp.width / 2.0 - p[1].abs(),
                            (fx1 - fx0 + 2.0 * dy) / same as f64,
                        )
                    } else {
                        let e = if p[0] < fx0 { p[0] - bx0 } else { bx1 - p[0] };
                        (dx, e, 2.0 * y_out + 2.0 * dx.min(bp.width))
                    };
                    let m = (m_raw - 0.8 * sp.weld_a * 2f64.sqrt()).max(1.0);
                    // ancoră lângă o rigidizare (pe aceeași parte, rigidizarea ajunge până la
                    // rândul ancorei): rând lângă rigidizare, l_eff,nc = α·m (Tabel 6.6), cu α
                    // luat acoperitor 4,45 (minimul din Fig. 6.11)
                    let near_gusset = dy > 0.0
                        && dy <= dx
                        && gw >= dy
                        && gx
                            .iter()
                            .any(|x| (p[0] - x).abs() - gt / 2.0 < m_raw + e_edge.max(0.0));
                    let leff = if near_gusset {
                        (2.0 * std::f64::consts::PI * m)
                            .min(4.45 * m)
                            .max(l_eff_row(m, e_edge.max(0.0), trib))
                    } else {
                        l_eff_row(m, e_edge.max(0.0), trib)
                    };
                    let ts = t_stub(leff, bp.t, sp.f_y, m, e_edge.max(0.0), 1, n_rd * 1000.0);
                    base.push(CheckResult::new_or_zero(
                        "SR EN 1993-1-8 6.2.4 (T-stub)",
                        "Placa de bază întinsă în dreptul ancorei",
                        utilization(t * 1000.0, ts.f_t_rd),
                        vec![
                            v("F_T,Ed", t, "kN"),
                            v("m", ts.m, "mm"),
                            v("n", ts.n, "mm"),
                            v("l_eff", ts.l_eff, "mm"),
                            v("mod 1", ts.mode1 / 1000.0, "kN"),
                            v("mod 2", ts.mode2 / 1000.0, "kN"),
                            v("mod 3", ts.mode3 / 1000.0, "kN"),
                        ],
                    ));
                }
            }
        } else {
            notes.push("Papucul nu are ancore: placa de bază și reazemul nu se verifică.".into());
        }
        groups.push(("Placa de bază și ancorele".into(), base));
        let utilization = if nr.mechanism {
            f64::INFINITY
        } else {
            groups
                .iter()
                .flat_map(|g| g.1.iter())
                .map(|c| c.utilization)
                .fold(0.0, f64::max)
        };
        out.push(ShoeCaseResult {
            name: c.name.clone(),
            duration: c.duration,
            contact: -contact,
            groups,
            utilization,
        });
    }
    notes.dedup();
    let mut gov: Option<(usize, f64)> = None;
    for (i, r) in out.iter().enumerate() {
        if gov.is_none_or(|g| r.utilization > g.1) {
            gov = Some((i, r.utilization));
        }
    }
    let geo = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    notes.push(
        "Compresiunea normală pe placa de bază trece prin contactul capătului piesei; forța tangențială, întinderea și momentul trec prin tije în plăcile laterale."
            .into(),
    );
    if sp.gussets.as_ref().is_some_and(|g| g.count > 0) {
        notes.push(
            "Rigidizările: sudurile lor pe placa de bază intră în grupul de suduri, lucrează ca nervuri ale plăcii laterale la forța transversală, lărgesc amprenta pe beton, iar la o ancoră de lângă rigidizare l_eff = α·m cu α = 4,45 (acoperitor, minimul din Fig. 6.11). Sudura rigidizării pe placa laterală și flambajul rigidizării nu se verifică încă."
                .into(),
        );
    }
    match sp.anchors.as_ref().and_then(|a| a.design.as_ref().map(|d| (a, d))) {
        Some((_, d)) => {
            notes.push(
                "Ancorele, după SR EN 1992-4 pe grup: oțel (7.54) pe ancora cea mai solicitată; smulgere / aderență din ETA; conul de beton cu A_c,N tăiat de margini, ψs,N și ψec,N (ψre,N = 1); despicare dacă ETA dă c_cr,sp; pryout k8·NRk,c; cedarea marginii la forfecare spre fiecare margine dată (toată forfecarea pe rândul din față); interacțiunea în beton (7.55). γMc = 1,5·γinst (1,5 la forfecare). Distribuția întinderilor: placă rigidă, ancore elastice."
                    .into(),
            );
            let missing = match d.kind {
                crate::steel::AnchorKind::Expansion => d.n_rk_p <= 0.0,
                crate::steel::AnchorKind::Bonded => d.tau_rk <= 0.0,
            };
            if missing {
                notes.push(
                    "Lipsește rezistența la smulgere / aderență din ETA (NRk,p sau τRk): de obicei ea e determinantă, completeaz-o."
                        .into(),
                );
            }
        }
        None => notes.push(
            "Ancorele: NRd și VRd de calcul din ETA, cu efectele de margine și distanțe incluse acolo; interacțiunea (7.55) din SR EN 1992-4."
                .into(),
        ),
    }
    notes.extend(node.notes.iter().cloned());
    ShoeReport {
        plates,
        holes,
        member: member_box,
        items,
        node,
        geometry,
        max_utilization: geo.max(gov.map(|g| g.1).unwrap_or(0.0)),
        governing: gov.map(|g| g.0),
        cases: out,
        notes,
    }
}

/// Șablonul „pop înclinat pe centura de beton” (ca aparatul de reazem 4 din plan), pentru
/// valori implicite și teste.
pub fn template_inclined_post() -> ShoeSpec {
    use wc_connections::{Fastener, FastenerKind};
    let screw = Fastener::new(FastenerKind::Screw, 8.0, 80.0, 400.0);
    let rod = Fastener::bolt(16.0, 400.0);
    ShoeSpec {
        member: ShoeMember {
            material: StrengthClass::C24,
            b: 150.0,
            h: 200.0,
            angle_deg: 30.0,
        },
        service_class: ServiceClass::SC2,
        side: SidePlates {
            t: 8.0,
            height: 250.0,
            length: 230.0,
        },
        base: BasePlate {
            t: 10.0,
            length: 410.0,
            width: 400.0,
            offset_x: 0.0,
        },
        gussets: None,
        f_y: 235.0,
        f_u: 360.0,
        weld_a: 5.0,
        groups: vec![
            FastenerGroup {
                fastener: rod,
                link: Link::Plate,
                rows: 1,
                per_row: 1,
                a1: 112.0,
                a2: 64.0,
                a3: 120.0,
                offset: 0.0,
                plate_position: Some(PlatePosition::OuterBoth),
                points: vec![],
            },
            FastenerGroup {
                fastener: screw,
                link: Link::Plate,
                rows: 2,
                per_row: 2,
                a1: 60.0,
                a2: 120.0,
                a3: 80.0,
                offset: 0.0,
                plate_position: Some(PlatePosition::BothFacesSingle),
                points: vec![],
            },
        ],
        anchors: Some(Anchors {
            label: "fischer FAZ II M20".into(),
            d: 20.0,
            positions: vec![
                [-140.0, 140.0],
                [140.0, 140.0],
                [-140.0, -140.0],
                [140.0, -140.0],
            ],
            n_rd: 15.0,
            v_rd: 20.0,
            f_ck: 20.0,
            design: Some(AnchorDesign {
                kind: AnchorKind::Expansion,
                h_ef: 100.0,
                f_uk: 800.0,
                f_yk: 640.0,
                cracked: true,
                gamma_inst: 1.0,
                n_rk_p: 34.4,
                n_rk_p_ucr: 49.2,
                psi_c_exp: 0.5,
                n_rk_s: 123.3,
                gamma_ms_n: 1.5,
                v_rk_s: 81.4,
                gamma_ms_v: 1.25,
                k8: 2.6,
                c_cr_sp: 240.0,
                h_min: 160.0,
                source: "fischer FAZ II, ETA-05/0069 din 24.04.2020, tab. C1.1, C2.1, B3.1".into(),
                ..AnchorDesign::default()
            }),
            concrete: ConcreteBlock::default(),
        }),
        plastic: true,
        slip_limit: 10.0,
    }
}
