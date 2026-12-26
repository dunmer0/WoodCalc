//! Planșeul prins la fața peretelui: rigla de bordaj, prinderea ei de montanți și prinderea
//! panourilor de planșeu de riglă.

use wc_common::units::{in_mm, kn, knm};
use wc_connections::{check_joint, JointMember, JointSpec, JointType};
use wc_ec5::{DesignForces, Stability};

use super::actions::WallActions;
use super::context::{WallCtx, WallParts};
use super::studs::envelope;
use crate::joints::{cases_from_actions, JointActionForces, RoofJointResult};

/// Rigla de bordaj (încovoiere între montanți) și șuruburile ei; notele despre planșee.
pub(super) fn floor_ledger(cx: &WallCtx, acts: &WallActions, out: &mut WallParts) {
    let WallCtx {
        inp,
        s,
        actions,
        loads,
        combos,
        st,
        e_face,
        ..
    } = *cx;
    let st_g = &cx.st_g;
    let (floor_label, extra_labels) = (&acts.floor_label, &acts.extra_labels);
    let WallParts {
        members,
        joints,
        notes,
        ..
    } = out;
    // planșeul prins la fața peretelui: rigla de bordaj (încovoiere între montanți) și șuruburile ei
    if let Some(fl) = inp.floor.as_ref().filter(|f| f.at_face()) {
        let label = floor_label.clone().unwrap_or_default();
        match &fl.ledger {
            Some(lg) => {
                let q_l: Vec<DesignForces> = loads
                    .iter()
                    .map(|l| DesignForces {
                        m_y: knm(l.q_face * s * s / 8.0),
                        v_z: kn(l.q_face * s / 2.0),
                        ..Default::default()
                    })
                    .collect();
                let mut lm = lg.member.clone();
                lm.stability = Stability::default();
                lm.bearing = None;
                members.push(envelope(
                    "Rigla de bordaj a planșeului".into(),
                    format!(
                        "{}×{} mm prinsă la fața montanților, simplu rezemată pe {s:.2} m; preia planșeul „{label}”",
                        in_mm(lg.member.section.b),
                        in_mm(lg.member.section.h)
                    ),
                    &lm,
                    combos,
                    &[(s / 2.0, q_l)],
                ));
                let min = wc_connections::spacing::min_spacing(&lg.fastener, wc_common::units::in_kg_m3(lg.member.material.props().rho_k), 90.0, false);
                let lh = in_mm(lg.member.section.h);
                let rows = if lg.count >= 2 && lh >= min.a2 + 2.0 * min.a4_c.max(min.a4_t) {
                    2
                } else {
                    1
                };
                let spec = JointSpec {
                    joint: JointType::TimberSingle,
                    fastener: lg.fastener,
                    member1: JointMember {
                        material: lg.member.material,
                        t: in_mm(lg.member.section.b),
                        h: lh,
                    },
                    member2: Some(JointMember {
                        material: st.material,
                        t: in_mm(st.section.h),
                        h: in_mm(st_g.section.b),
                    }),
                    angle_deg: 90.0,
                    both_faces: false,
                    rows,
                    per_row: lg.count.max(1).div_ceil(rows),
                    a1: min.a1,
                    a2: min.a2.max(lh / 3.0),
                    a3: 200.0,
                    service_class: lg.member.service_class,
                    seismic: false,
                    member2_end: false,
                    skip_spacing: false,
                    strap: None,
                    end_tearing: false,
                };
                let forces: Vec<JointActionForces> = loads
                    .iter()
                    .map(|l| JointActionForces {
                        v: l.q_face * s,
                        ..Default::default()
                    })
                    .collect();
                let mut cases = cases_from_actions(actions, &forces);
                cases.retain(|c| c.v.abs() > 1e-9);
                let report = check_joint(&spec, &cases);
                joints.push(RoofJointResult {
                    name: "Prinderea riglei de bordaj".into(),
                    description: format!(
                        "{} tije în fiecare montant, forța verticală din planșeu pe {s:.2} m",
                        lg.count
                    ),
                    spec,
                    report,
                });
                if let Some(pf) = lg.panel_fix {
                    // reacțiunea unui modul de planșeu (lățimea modulului = interaxul planșeului)
                    let bw = fl.floor.spacing.max(0.05);
                    let min = wc_connections::spacing::min_spacing(
                        &pf.fastener,
                        wc_common::units::in_kg_m3(lg.member.material.props().rho_k),
                        90.0,
                        false,
                    );
                    let fspec = JointSpec {
                        joint: JointType::TimberSingle,
                        fastener: pf.fastener,
                        member1: JointMember {
                            material: lg.member.material,
                            t: pf.end_t,
                            h: lh.max(in_mm(lg.member.section.h)),
                        },
                        member2: Some(JointMember {
                            material: lg.member.material,
                            t: in_mm(lg.member.section.b),
                            h: lh,
                        }),
                        angle_deg: 0.0,
                        both_faces: false,
                        rows: 2,
                        per_row: pf.per_row.max(1),
                        a1: (bw * 1000.0 / pf.per_row.max(1) as f64).max(min.a1),
                        a2: (lh - 2.0 * min.a4_c.max(min.a4_t)).max(min.a2),
                        a3: 200.0,
                        service_class: lg.member.service_class,
                        seismic: false,
                        member2_end: false,
                        skip_spacing: false,
                        strap: None,
                        end_tearing: false,
                    };
                    let pforces: Vec<JointActionForces> = loads
                        .iter()
                        .map(|l| JointActionForces {
                            v: l.q_face * bw,
                            ..Default::default()
                        })
                        .collect();
                    let mut pcases = cases_from_actions(actions, &pforces);
                    pcases.retain(|c| c.v.abs() > 1e-9);
                    let report = check_joint(&fspec, &pcases);
                    joints.push(RoofJointResult {
                        name: "Prinderea panoului de planșeu de riglă".into(),
                        description: format!(
                            "{} + {} tije în capul fiecărui panou (sus și jos), reacțiunea pe un modul de {bw:.2} m",
                            pf.per_row, pf.per_row
                        ),
                        spec: fspec,
                        report,
                    });
                }
            }
            None => notes.push(
                "Planșeul e prins la fața peretelui, dar nu e dată rigla de bordaj: prinderea nu se verifică."
                    .into(),
            ),
        }
    }
    if !extra_labels.is_empty() {
        notes.push(format!(
            "Pe talpa superioară reazemă și planșeele: {}.",
            extra_labels.join(", ")
        ));
    }
    if let (Some(fl), Some(label)) = (&inp.floor, &floor_label) {
        notes.push(if fl.at_face() {
            format!(
                "Planșeul „{label}” e prins la fața interioară: reacțiunea lui intră doar pe fața \
                 aceea (fără împărțire între fețe), cu excentricitatea e = {:.0} mm față de axa \
                 montantului; nu încarcă talpa superioară.",
                e_face * 1000.0
            )
        } else {
            format!(
                "Planșeul „{label}” reazemă pe talpa superioară (cu restul încărcărilor de sus)."
            )
        });
    }
}
