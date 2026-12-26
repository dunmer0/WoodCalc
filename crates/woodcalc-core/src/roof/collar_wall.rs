//! Clești „din perete în perete” (PAECO): cleștele nu leagă picioarele căpriorilor, ci montanții
//! peretelui, la adâncimea `depth` sub talpa de sus. Împingerea H de la reazemul căpriorului
//! coboară prin montant până la clește.
//!
//! Montantul (grupul care preia un modul de acoperiș) e articulat jos, pe talpa de jos, are H la
//! capătul de sus (talpa de sus nu e reazem orizontal) și reazemul orizontal la clește:
//! - reacțiunea în clește R_c = H·L / (L − e), la talpa de jos R_b = H·e / (L − e) (spre exterior);
//! - momentul maxim în montant, la clește: M = H·e; forța tăietoare H deasupra cleștelui.
//!
//! Se verifică montantul (încovoiere perpendicular pe perete), prinderea lui de talpa de sus
//! (tijele din capul montantului preiau H lateral; în lemnul de capăt capacitatea laterală a
//! tijelor cu reguli de cuie e 1/3, EC5 8.3.1.1(3) / 8.7.1) și prinderea cleștelui de montant.
//! Compresiunea din montant (reazemul căpriorului) se verifică la perete, nu aici.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
use wc_common::units::{in_kg_m3, in_mm, in_n_mm2, kn, knm};
use wc_connections::{check_joint, Fastener, JointMember, JointSpec, JointType};
use wc_ec5::{DesignForces, MemberDesign, Stability};

use crate::joints::{cases_from_actions, JointActionForces, RoofJointResult};
use crate::wall::{envelope, WallMemberResult};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollarWall {
    /// Montantul (grupul) care preia cleștele unui modul: h = dimensiunea pe grosimea peretelui
    pub stud: MemberDesign,
    /// Înălțimea montantului, de la talpa de jos la talpa de sus [m]
    pub stud_height: f64,
    /// Adâncimea cleștelui sub talpa de sus (la axa lui) [m]
    pub depth: f64,
    /// Talpa de sus, străpunsă de tijele care intră în capul montantului
    pub top_plate: MemberDesign,
    pub top_fastener: Fastener,
    pub top_count: usize,
    /// Prinderea cleștelui de montant (tije în forfecare)
    pub collar_fastener: Fastener,
    pub collar_count: usize,
    /// Frecarea talpă–montant sub reazemul căpriorului (talpa dublată, șarpanta apasă peste
    /// prindere): μ·V_G,k (doar încărcarea permanentă, γ = 1,0) se scade din H la tijele din capul
    /// montantului. 0 = fără frecare.
    #[serde(default)]
    pub friction: f64,
    /// Talpa a doua (continuă, peste prima), cu tije lungi care trec prin ambele tălpi în montant
    #[serde(default)]
    pub second_plate: Option<SecondPlate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondPlate {
    /// Grosimea tălpii a doua [mm]
    pub thickness: f64,
    pub fastener: Fastener,
    /// Tije pe grupul de montanți (ca la `top_count`)
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollarWallResult {
    pub stud: WallMemberResult,
    /// Reacțiunea caracteristică în clește și la talpa de jos pe acțiuni, la H = 1 [-]
    pub collar_factor: f64,
    pub base_factor: f64,
    pub joints: Vec<RoofJointResult>,
    pub displacement: CollarWallDisplacement,
    pub max_utilization: f64,
}

/// Deplasarea orizontală a capului peretelui (la talpa de sus) din împingerea H, informativ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollarWallDisplacement {
    /// Pe H = 1 kN [mm/kN]: încovoierea montantului H·e²·L/(3·EI), lunecarea tijelor din capul
    /// montantului H/(n·Kser) și a celor din clește R_c/(n·Kser)·L/(L−e)
    pub bending_per_kn: f64,
    pub top_slip_per_kn: f64,
    pub collar_slip_per_kn: f64,
    /// Combinația caracteristică cea mai defavorabilă
    pub combination: String,
    /// w_inst [mm]
    pub w_inst: f64,
    /// w_fin = w_inst + kdef·w_qp (lemn) + 2·kdef·w_qp (îmbinări lemn-lemn) [mm]
    pub w_fin: f64,
}

fn rows_for(count: usize) -> usize {
    if count >= 4 {
        2
    } else {
        1
    }
}

/// `thrust`: împingerea pe acțiuni la reazemul căpriorului, pe un modul [kN, + spre exterior]
/// (= forța din clește, + întindere).
pub fn analyze_collar_wall(
    cw: &CollarWall,
    collar: &MemberDesign,
    thrust: &[f64],
    vertical: &[f64],
    actions: &[Action],
    collars: f64,
) -> Result<CollarWallResult, String> {
    let l = cw.stud_height;
    let e = cw.depth;
    if !(l > 0.0 && e > 0.0 && e < l - 0.05) {
        return Err("cleștele trebuie să fie între talpa de jos și cea de sus a peretelui".into());
    }
    let fc = l / (l - e);
    let fb = e / (l - e);
    let combos = combinations::uls(actions);
    // montantul: încovoiere în jurul axei din planul peretelui (h = pe grosimea peretelui)
    let mut stud = cw.stud.clone();
    stud.bearing = None;
    stud.stability = Stability {
        l_ef_y: Some(wc_common::units::m(l)),
        l_ef_z: Some(wc_common::units::m(
            l.min(cw.stud.stability.l_ef_z.map_or(l, wc_common::units::in_m)),
        )),
        l_ef_ltb: Some(wc_common::units::m(l)),
        ..Default::default()
    };
    let st = |m: f64, v: f64| -> Vec<DesignForces> {
        thrust
            .iter()
            .map(|h| DesignForces {
                m_y: knm(h * m),
                v_z: kn(h * v),
                ..Default::default()
            })
            .collect()
    };
    let stud_res = envelope(
        "Montantul peretelui în care e prins cleștele".into(),
        format!(
            "{}×{} mm, L = {l:.2} m, cleștele la {e:.2} m sub talpa de sus: M = H·e, R_clește = {fc:.2}·H",
            in_mm(cw.stud.section.b),
            in_mm(cw.stud.section.h)
        ),
        &stud,
        &combos,
        &[(l - e, st(e, 1.0)), (l - e - 1e-3, st(e, -fb)), (l, st(0.0, 1.0))],
    );

    let rho = |md: &MemberDesign| in_kg_m3(md.material.props().rho_k);
    let mut joints = Vec::new();
    // 1) tălpile de sus → capul montantului: H lateral pe tije în lemnul de capăt (×3 = capacitate 1/3).
    // Căile în paralel (tijele prin talpa de jos, tijele lungi prin ambele tălpi) își împart H după n·Kser.
    let tp = &cw.top_plate;
    let rho_m = |md: &MemberDesign| in_kg_m3(md.material.props().rho_mean);
    let t1 = in_mm(tp.section.h);
    let mut paths = vec![(
        "Prinderea montantului de talpa de sus",
        "prin talpă",
        cw.top_fastener,
        cw.top_count,
        t1,
    )];
    if let Some(x) = &cw.second_plate {
        paths.push((
            "Prinderea montantului prin ambele tălpi",
            "lungi, prin ambele tălpi,",
            x.fastener,
            x.count,
            t1 + x.thickness,
        ));
    }
    let k_path: Vec<f64> = paths
        .iter()
        .map(|p| {
            p.3.max(1) as f64 * wc_connections::slip::k_ser(&p.2, rho_m(tp), Some(rho_m(&stud)))
        })
        .collect();
    let k_head: f64 = k_path.iter().sum();
    // frecarea din încărcarea permanentă (favorabilă, γ = 1,0)
    let v_g: f64 = actions
        .iter()
        .zip(vertical)
        .filter(|(a, _)| a.kind == wc_actions::ActionKind::Permanent)
        .map(|(_, v)| v)
        .sum::<f64>()
        .max(0.0);
    let f_mu = cw.friction.max(0.0) * v_g;
    for ((name, via, fst, cnt, t_plate), k) in paths.into_iter().zip(&k_path) {
        let share = k / k_head;
        // 1) talpa de sus → capul montantului: H lateral pe tije în lemnul de capăt (×3 = capacitate 1/3)
        let min = wc_connections::spacing::min_spacing(&fst, rho(&stud), 90.0, false);
        let spec = JointSpec {
            joint: JointType::TimberSingle,
            fastener: fst,
            member1: JointMember {
                material: tp.material,
                t: t_plate,
                h: in_mm(tp.section.b),
            },
            member2: Some(JointMember {
                material: stud.material,
                t: (fst.length - t_plate).max(0.0),
                h: in_mm(stud.section.h),
            }),
            angle_deg: 90.0,
            both_faces: false,
            rows: rows_for(cnt),
            per_row: cnt.max(1).div_ceil(rows_for(cnt)),
            a1: min.a1,
            a2: min.a2,
            a3: 100.0,
            service_class: stud.service_class,
            seismic: false,
            member2_end: true,
            skip_spacing: true,
            strap: None,
        };
        let forces: Vec<JointActionForces> = thrust
            .iter()
            .map(|h| JointActionForces {
                v: h * share,
                ..Default::default()
            })
            .collect();
        let mut cases = cases_from_actions(actions, &forces);
        if f_mu > 0.0 {
            for c in cases.iter_mut() {
                c.v = c.v.signum() * (c.v.abs() - f_mu * share).max(0.0);
            }
        }
        cases.retain(|c| c.v.abs() > 1e-9);
        let mut report = check_joint(&spec, &cases);
        // tije în lemnul de capăt al montantului: capacitatea laterală se ia 1/3
        for c in report.cases.iter_mut() {
            for ch in c
                .checks
                .iter_mut()
                .filter(|ch| ch.title.starts_with("Capacitatea laterală"))
            {
                ch.utilization *= 3.0;
                ch.reference = format!("{} · în lemn de capăt: 1/3 din capacitate", ch.reference);
            }
            c.utilization = c.checks.iter().map(|x| x.utilization).fold(0.0, f64::max);
        }
        report.governing = report
            .cases
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.utilization.total_cmp(&b.1.utilization))
            .map(|(i, _)| i);
        report.max_utilization = report
            .cases
            .iter()
            .map(|c| c.utilization)
            .chain(report.geometry.iter().map(|g| g.utilization))
            .fold(0.0, f64::max);
        joints.push(RoofJointResult {
            name: name.into(),
            description: format!(
                "{} tije {via} în capul montantului; preiau {:.0}% din H (după K_ser), lateral, în lemn de capăt (capacitatea laterală 1/3){}",
                cnt,
                share * 100.0,
                if f_mu > 0.0 {
                    format!("; frecare μ·V_G,k = {:.2}·{v_g:.2} = {f_mu:.2} kN scăzută din H", cw.friction)
                } else {
                    String::new()
                }
            ),
            report,
            spec,
        });
    }
    // 2) cleștele → montantul: R_c = H·L/(L−e)
    let rows = rows_for(cw.collar_count);
    let min = wc_connections::spacing::min_spacing(&cw.collar_fastener, rho(collar), 0.0, false);
    let spec = JointSpec {
        joint: JointType::TimberSingle,
        fastener: cw.collar_fastener,
        member1: JointMember {
            material: collar.material,
            t: in_mm(collar.section.b),
            h: in_mm(collar.section.h),
        },
        member2: Some(JointMember {
            material: stud.material,
            t: in_mm(stud.section.b),
            h: in_mm(stud.section.h),
        }),
        angle_deg: 90.0,
        both_faces: false,
        rows,
        per_row: cw.collar_count.max(1).div_ceil(rows),
        a1: min.a1,
        a2: min.a2.max(in_mm(collar.section.h) / 3.0),
        a3: min.a3_t.max(100.0),
        service_class: collar.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: false,
        strap: None,
    };
    let forces: Vec<JointActionForces> = thrust
        .iter()
        .map(|h| JointActionForces {
            n: h * fc / collars.max(1.0),
            ..Default::default()
        })
        .collect();
    let mut cases = cases_from_actions(actions, &forces);
    cases.retain(|c| c.n.abs() > 1e-9);
    joints.push(RoofJointResult {
        name: "Prinderea cleștelui de montant".into(),
        description: format!(
            "{} tije la fiecare clește ({} pe modul), forța R = H·L/(L−e) = {fc:.2}·H în lungul cleștelui",
            cw.collar_count, collars
        ),
        report: check_joint(&spec, &cases),
        spec,
    });
    // deplasarea capului peretelui
    let props = |md: &MemberDesign| md.material.props();
    let ei = in_n_mm2(props(&stud).e0_mean) * in_mm(stud.section.b) * in_mm(stud.section.h).powi(3)
        / 12.0;
    let (lm, em) = (l * 1e3, e * 1e3);
    let c_b = em * em * lm / (3.0 * ei) * 1e3; // mm/kN
    let k_col = wc_connections::slip::k_ser(&cw.collar_fastener, rho_m(collar), Some(rho_m(&stud)));
    let c_t = 1e3 / k_head;
    let c_c = 1e3 * fc * fc / (collars.max(1.0) * cw.collar_count.max(1) as f64 * k_col);
    let kdef = wc_materials::coefficients::k_def(stud.material.kind(), stud.service_class);
    let w_of = |c: &wc_actions::Combination| -> f64 {
        c.factors
            .iter()
            .zip(thrust)
            .map(|(f, h)| f * h)
            .sum::<f64>()
    };
    let (mut w_inst, mut combination) = (0.0_f64, String::new());
    for c in combinations::sls(actions, wc_actions::CombinationKind::SlsCharacteristic) {
        let h = w_of(&c).abs();
        if h * (c_b + c_t + c_c) > w_inst {
            w_inst = h * (c_b + c_t + c_c);
            combination = c.name.clone();
        }
    }
    let h_qp = combinations::sls(actions, wc_actions::CombinationKind::SlsQuasiPermanent)
        .iter()
        .map(|c| w_of(c).abs())
        .fold(0.0, f64::max);
    let displacement = CollarWallDisplacement {
        bending_per_kn: c_b,
        top_slip_per_kn: c_t,
        collar_slip_per_kn: c_c,
        combination,
        w_inst,
        w_fin: w_inst + h_qp * (kdef * c_b + 2.0 * kdef * (c_t + c_c)),
    };
    let max_utilization = joints
        .iter()
        .map(|j| j.report.max_utilization)
        .fold(stud_res.max_utilization, f64::max);
    Ok(CollarWallResult {
        stud: stud_res,
        collar_factor: fc,
        base_factor: fb,
        joints,
        displacement,
        max_utilization,
    })
}
