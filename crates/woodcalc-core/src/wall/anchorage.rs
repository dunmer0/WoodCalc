//! Capetele panoului care preia forțe orizontale: montantul de capăt, talpa de sub el, ancorele
//! tălpii inferioare și ancorajul la răsturnare.

use wc_common::units::in_mm;
use wc_connections::{check_joint, JointMember, JointSpec, JointType};
use wc_materials::RectSection;

use super::context::{WallCtx, WallParts};
use super::studs::{envelope, stud_stations, with_stability, StudLoads};
use super::WallBearing;
use crate::joints::sill::check_post_on_sill;
use crate::joints::{cases_from_actions, JointActionForces, RoofJointResult};

/// Montantul de capăt (compresiunea din răsturnare), talpa sub el, ancorele tălpii inferioare
/// și ancorajul la răsturnare. `n_end` / `t_end`: compresiunea / întinderea netă la capăt pe
/// acțiuni [kN]; `per_anchor_h`: fracțiunea din forța orizontală pe o ancoră.
pub(super) fn anchorage(
    cx: &WallCtx,
    n_end: &[f64],
    t_end: &[f64],
    per_anchor_h: f64,
    out: &mut WallParts,
) {
    let WallCtx {
        inp,
        st,
        bp,
        h,
        s,
        e,
        g_idx,
        wall_g,
        faces_n,
        loads,
        actions,
        combos,
        ..
    } = *cx;
    let WallParts {
        members,
        bearings,
        joints,
        ..
    } = out;
    let end_trib = s / 2.0;
    // montantul de capăt: compresiunea din răsturnare + vânt pe s/2
    let end = st.widened(inp.end_studs);
    members.push(envelope(
        "Montant de capăt de panou".into(),
        format!(
            "{} bucăți; compresiune din răsturnare Fc = Fv·h/b (9.23) + încărcarea pe s/2, vânt pe s/2",
            inp.end_studs.max(1)
        ),
        &with_stability(&end, h, None),
        combos,
        &stud_stations(
            h,
            &StudLoads {
                n_top: n_end,
                q_wind: &loads.iter().map(|l| l.w * end_trib / faces_n).collect::<Vec<_>>(),
                self_weight: Some((g_idx, wall_g / 2.0)),
                e,
                face: None,
            },
        ),
    ));
    bearings.push(WallBearing {
        name: "Talpă inferioară sub montantul de capăt".into(),
        result: check_post_on_sill(
            bp,
            RectSection::new(st.section.h, st.section.b * inp.end_studs.max(1) as f64),
            actions,
            &n_end
                .iter()
                .enumerate()
                .map(|(a, n)| -(n + if a == g_idx { wall_g / 2.0 * h } else { 0.0 }))
                .collect::<Vec<_>>(),
            true,
        ),
    });

    // ancorele tălpii inferioare: lunecare (în lungul fibrelor) și vântul ⊥ perete
    let forces: Vec<JointActionForces> = loads
        .iter()
        .map(|l| JointActionForces {
            n: l.h.abs() * per_anchor_h,
            v: l.w.abs() * h / 2.0 * inp.racking.anchor_spacing,
            m: 0.0,
            f_ax: 0.0,
        })
        .collect();
    let spec = JointSpec {
        joint: JointType::SteelSingle {
            plate_t: inp.racking.anchor.d,
        },
        fastener: inp.racking.anchor,
        member1: JointMember {
            material: bp.material,
            t: in_mm(bp.section.h),
            h: in_mm(bp.section.b),
        },
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows: 1,
        per_row: 1,
        a1: 0.0,
        a2: 0.0,
        a3: 1000.0,
        service_class: bp.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let mut report = check_joint(&spec, &cases_from_actions(actions, &forces));
    report.notes.push(
        "Ancorarea tijei în fundație (SR EN 1992-4) nu se verifică aici; betonul e tratat ca placă groasă."
            .into(),
    );
    joints.push(RoofJointResult {
        name: "Ancoră talpă inferioară".into(),
        description: format!(
            "lunecarea panoului (în lungul tălpii) și reacțiunea vântului ⊥ perete, câte o ancoră la {:.2} m",
            inp.racking.anchor_spacing
        ),
        spec,
        report,
    });

    // ancorajul la răsturnare: placă de oțel prinsă cu tije de montantul de capăt
    let hd_forces: Vec<JointActionForces> = t_end
        .iter()
        .map(|t| JointActionForces {
            n: *t,
            ..Default::default()
        })
        .collect();
    let n_hd = inp.racking.hold_down_count.max(1);
    let hd = inp.racking.hold_down;
    // două rânduri pe lățimea montantului, tijele în lungul fibrelor
    let rows = n_hd.min(2);
    let per_row = n_hd.div_ceil(rows);
    let min = wc_connections::spacing::min_spacing(
        &hd,
        wc_common::units::in_kg_m3(st.material.props().rho_k),
        0.0,
        true,
    );
    let spec = JointSpec {
        joint: JointType::SteelSingle {
            plate_t: inp.racking.hold_down_plate_t,
        },
        fastener: hd,
        member1: JointMember {
            material: st.material,
            t: in_mm(st.section.b) * inp.end_studs.max(1) as f64,
            h: in_mm(st.section.h),
        },
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows,
        per_row,
        a1: min.a1,
        a2: min.a2.max(in_mm(st.section.h) / 3.0),
        a3: min.a3_t,
        service_class: st.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let mut cases = cases_from_actions(actions, &hd_forces);
    cases.retain(|c| c.n > 0.0);
    let report = check_joint(&spec, &cases);
    joints.push(RoofJointResult {
        name: "Ancoraj la răsturnare".into(),
        description: format!(
            "placă de oțel {:.0} mm cu {n_hd} tije în montantul de capăt, întindere netă Ft − G (γG = 1,0 în combinațiile cu G favorabil)",
            inp.racking.hold_down_plate_t
        ),
        spec,
        report,
    });
}
