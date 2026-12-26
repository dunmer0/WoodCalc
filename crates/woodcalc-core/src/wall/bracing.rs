//! Contravântuirea cu diagonale (de lemn sau bandă metalică) a unui perete fără plăci
//! colaborante: diagonala, prinderea ei, montanții panoului și îmbinările dintre module.

use wc_common::units::{in_mm, kn};
use wc_connections::{check_joint, JointMember, JointSpec, JointType};
use wc_ec5::{DesignForces, MemberDesign};

use super::anchorage::anchorage;
use super::context::{geo, WallCtx, WallParts};
use super::studs::{envelope, with_stability};
use super::{BracingMember, BracingResult, ModuleJoint, WallBracing, WallError, WallMemberResult};
use crate::joints::{cases_from_actions, JointActionForces, RoofJointResult};
/// Geometria unei diagonale: lungimea [m], unghiul față de orizontală [°] și câte sunt pe
/// înălțimea peretelui.
struct Diagonal {
    len_d: f64,
    alpha: f64,
    sin_a: f64,
    cos_a: f64,
    bays: usize,
}

fn rho_k(m: &MemberDesign) -> f64 {
    wc_common::units::in_kg_m3(m.material.props().rho_k)
}

/// Montantul, ca piesă în care se prinde diagonala.
fn stud_joint(cx: &WallCtx) -> JointMember {
    JointMember {
        material: cx.st.material,
        t: in_mm(cx.st.section.h),
        h: in_mm(cx.st_g.section.b),
    }
}

pub(super) fn diagonal_bracing(
    cx: &WallCtx,
    br: &WallBracing,
    out: &mut WallParts,
) -> Result<(), WallError> {
    let WallCtx {
        inp,
        h,
        s,
        actions,
        loads,
        combos,
        g_idx,
        double,
        share,
        wall_g,
        facade,
        facade_action,
        ..
    } = *cx;

    let na = actions.len();
    let b = br.panel_width;
    if b <= 0.0 || br.panels == 0 || br.fastener_count == 0 {
        return geo(
            "contravântuirea are nevoie de cel puțin un panou, lățimea lui și tijele de la capete",
        );
    }
    let n_faces = br.faces.clamp(1, 2);
    let bays = br.bays.max(1);
    let len_d = b.hypot(h / bays as f64);
    let (sin_a, cos_a) = (h / bays as f64 / len_d, b / len_d);
    let alpha = (h / bays as f64 / b).atan().to_degrees();
    // diagonalele active pe o direcție a forței: lemnul lucrează în ambele sensuri, banda
    // doar întinsă (câte una pe direcție, în X)
    let active = br.panels * n_faces;
    let k_d = 1.0 / (active as f64 * cos_a);
    // fețele cadrului (la modulele cu cadru dublu, montanții de capăt sunt pe ambele fețe)
    let frame_faces = if double { 2.0 } else { 1.0 };
    let whole = br.whole_wall && inp.length > b;
    let k_t = if whole {
        h / (inp.length * frame_faces)
    } else {
        h / (b * active as f64)
    };
    let mut best = (0.0_f64, String::new());
    for c in combos {
        let fh: f64 = c
            .factors
            .iter()
            .zip(loads)
            .map(|(f, l)| f * l.h.abs())
            .sum();
        if fh > best.0 {
            best = (fh, c.name.clone());
        }
    }
    let (fh, combo) = best;

    let d_forces: Vec<f64> = loads.iter().map(|l| l.h.abs() * k_d).collect();
    let g = Diagonal {
        len_d,
        alpha,
        sin_a,
        cos_a,
        bays,
    };
    let (diagonal, spec, forces, kind_desc) = match &br.member {
        BracingMember::Timber { member } => {
            let (diag, spec, forces) = timber_diagonal(cx, br, member, &g, &d_forces);
            (
                Some(diag),
                spec,
                forces,
                "diagonală de lemn prinsă cu șuruburi de montant",
            )
        }
        BracingMember::Strap { strap } => {
            let (spec, forces) = strap_joint(cx, br, strap, &g, &d_forces);
            (
                None,
                spec,
                forces,
                "bandă metalică întinsă (în X), cuie în montant; include ruperea benzii",
            )
        }
    };
    let mut cases = cases_from_actions(actions, &forces);
    cases.retain(|c| c.n.abs() + c.v.abs() > 1e-9);
    let report = check_joint(&spec, &cases);
    let joint_u = report.max_utilization;
    out.joints.push(RoofJointResult {
        name: "Prinderea diagonalei".into(),
        description: format!(
            "{kind_desc}; {} tije la fiecare capăt, forța din diagonală Fh / (n·cos α)",
            br.fastener_count
        ),
        spec,
        report,
    });
    if !(25.0..=65.0).contains(&alpha) {
        out.notes.push(format!(
            "Diagonala e la {alpha:.0}° față de orizontală: în afara intervalului 25°–65° forțele din diagonală și din montanți cresc mult."
        ));
    }
    // montanții panoului contravântuit: ±Fh·h/b pe fiecare față contravântuită
    let relief = if double { (1.0 - share).max(0.0) } else { 1.0 };
    let end_trib = s / 2.0;
    let n_end: Vec<f64> = (0..na)
        .map(|a| {
            k_t * (loads[a].h.abs() + loads[a].h_ot.abs())
                + (loads[a].q_top * share + loads[a].q_face) * end_trib
        })
        .collect();
    let t_end: Vec<f64> = (0..na)
        .map(|a| {
            k_t * (loads[a].h.abs() + loads[a].h_ot.abs())
                - loads[a].q_top_uplift * end_trib * relief
                - if a == g_idx { wall_g / 2.0 * h } else { 0.0 }
        })
        .collect();
    // ancorele de sub panourile contravântuite: cel puțin una pe panou
    let per_anchor_h =
        1.0 / (br.panels as f64 * (b / inp.racking.anchor_spacing.max(0.05)).max(1.0));
    anchorage(cx, &n_end, &t_end, per_anchor_h, out);
    let module_u = match br.module_joint {
        Some(mj) if whole => module_joint(cx, &mj, frame_faces, out),
        _ => 0.0,
    };
    let max_u = diagonal
        .iter()
        .map(|d| d.max_utilization)
        .chain(std::iter::once(joint_u))
        .chain(std::iter::once(module_u))
        .fold(0.0, f64::max);
    out.bracing = Some(BracingResult {
        facade_pressure: facade.0,
        facade_force: facade.1,
        wind_action: facade_action,
        length: len_d,
        angle_deg: alpha,
        active,
        combination: combo,
        f_h_ed: fh,
        f_d_ed: fh * k_d,
        f_vert_ed: fh * k_t,
        diagonal,
        max_utilization: max_u,
    });
    Ok(())
}

/// Diagonala de lemn (întindere / compresiune după sensul forței) și prinderea ei de montant.
fn timber_diagonal(
    cx: &WallCtx,
    br: &WallBracing,
    member: &MemberDesign,
    g: &Diagonal,
    d_forces: &[f64],
) -> (WallMemberResult, JointSpec, Vec<JointActionForces>) {
    let Diagonal {
        len_d, alpha, bays, ..
    } = *g;
    let combos = cx.combos;
    let stud_joint = stud_joint(cx);
    let dm = with_stability(member, len_d, Some(len_d));
    let plus: Vec<DesignForces> = d_forces
        .iter()
        .map(|d| DesignForces {
            n: kn(*d),
            ..Default::default()
        })
        .collect();
    let minus: Vec<DesignForces> = plus.iter().map(|f| f.scaled(-1.0)).collect();
    let diag = envelope(
        "Diagonală de contravântuire".into(),
        format!(
            "{}×{} mm, {bays} pe înălțime, L = {len_d:.2} m la {alpha:.0}° față de orizontală; întindere / compresiune după sensul forței, flambaj pe toată lungimea",
            in_mm(member.section.b),
            in_mm(member.section.h)
        ),
        &dm,
        combos,
        &[(0.0, plus), (len_d, minus)],
    );
    let min = wc_connections::spacing::min_spacing(&br.fastener, rho_k(member), 0.0, false);
    // două rânduri doar dacă încap pe lățimea diagonalei (a2 + 2·a4)
    let a2 = min.a2.max(in_mm(member.section.h) / 3.0);
    let rows = if br.fastener_count >= 2 && in_mm(member.section.h) >= a2 + 2.0 * min.a4_t {
        2
    } else {
        1
    };
    let spec = JointSpec {
        joint: JointType::TimberSingle,
        fastener: br.fastener,
        member1: JointMember {
            material: member.material,
            t: in_mm(member.section.b),
            h: in_mm(member.section.h),
        },
        member2: Some(stud_joint),
        angle_deg: 90.0 - alpha,
        both_faces: false,
        rows,
        per_row: br.fastener_count.div_ceil(rows),
        a1: min.a1,
        a2,
        a3: min.a3_t,
        service_class: member.service_class,
        seismic: false,
        member2_end: true,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let forces: Vec<JointActionForces> = d_forces
        .iter()
        .map(|d| JointActionForces {
            n: *d,
            ..Default::default()
        })
        .collect();
    (diag, spec, forces)
}

/// Prinderea benzii metalice de montant (banda lucrează doar întinsă); include ruperea benzii.
fn strap_joint(
    cx: &WallCtx,
    br: &WallBracing,
    strap: &wc_connections::joint::Strap,
    g: &Diagonal,
    d_forces: &[f64],
) -> (JointSpec, Vec<JointActionForces>) {
    let Diagonal { sin_a, cos_a, .. } = *g;
    let st = cx.st;
    let stud_joint = stud_joint(cx);
    let rows = if strap.width >= 6.0 * strap.hole_d {
        2
    } else {
        1
    };
    let spec = JointSpec {
        joint: JointType::SteelSingle { plate_t: strap.t },
        fastener: br.fastener,
        member1: stud_joint,
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows,
        per_row: br.fastener_count.div_ceil(rows).max(1),
        a1: 15.0,
        a2: (strap.width / 2.0).max(1.0),
        a3: 20.0,
        service_class: st.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: true,
        strap: Some(*strap),
        end_tearing: false,
    };
    // forța din bandă descompusă după fibrele montantului
    let forces: Vec<JointActionForces> = d_forces
        .iter()
        .map(|d| JointActionForces {
            n: d * sin_a,
            v: d * cos_a,
            ..Default::default()
        })
        .collect();
    (spec, forces)
}

/// Îmbinările dintre module: lunecarea verticală F·h/L pe toată înălțimea, pe fețe. Întoarce
/// gradul de utilizare.
fn module_joint(cx: &WallCtx, mj: &ModuleJoint, frame_faces: f64, out: &mut WallParts) -> f64 {
    let WallCtx {
        inp,
        h,
        actions,
        loads,
        st,
        ..
    } = *cx;
    let n = ((h / mj.spacing.max(0.05)).floor() as usize).max(1);
    let min = wc_connections::spacing::min_spacing(&mj.fastener, rho_k(st), 0.0, false);
    let t1 = in_mm(st.section.b);
    let spec = JointSpec {
        joint: JointType::TimberSingle,
        fastener: mj.fastener,
        member1: JointMember {
            material: st.material,
            t: t1,
            h: in_mm(st.section.h),
        },
        member2: Some(JointMember {
            material: st.material,
            t: (mj.fastener.length - t1).max(0.0),
            h: in_mm(st.section.h),
        }),
        angle_deg: 0.0,
        both_faces: false,
        rows: 1,
        per_row: n,
        a1: mj.spacing * 1000.0,
        a2: min.a2,
        // prima tijă la jumătatea pasului de la capătul montantului
        a3: (mj.spacing * 500.0).max(min.a3_t),
        service_class: st.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    };
    let forces: Vec<JointActionForces> = loads
        .iter()
        .map(|l| JointActionForces {
            n: (l.h.abs() + l.h_ot.abs()) * h / inp.length / frame_faces,
            ..Default::default()
        })
        .collect();
    let mut cases = cases_from_actions(actions, &forces);
    cases.retain(|c| c.n.abs() > 1e-9);
    let report = check_joint(&spec, &cases);
    let module_u = report.max_utilization;
    out.joints.push(RoofJointResult {
        name: "Îmbinarea dintre module".into(),
        description: format!(
            "{n} tije pe înălțime la {:.2} m, pe fiecare față; lunecarea verticală F·h/L = F·{:.2}/{:.2} pe toată îmbinarea, împărțită pe {} fețe",
            mj.spacing, h, inp.length, frame_faces
        ),
        spec,
        report,
    });
    module_u
}
