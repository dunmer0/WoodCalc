//! Legăturile dintre fețele modulelor cu cadru dublu (PAECO): șipcile 50×50 de pe grosimea
//! panoului, prinse lateral cu șuruburi de montanții celor două fețe. Montanții de la o îmbinare
//! (ambele fețe) lucrează împreună ca o grindă Vierendeel pe grosimea peretelui, ca panourile de
//! acoperiș și de planșeu ([`crate::panel`]):
//!
//! - EI_ef al grupului (ambele fețe) se calibrează pe cadrul exact pe înălțimea montantului
//!   (articulat la capete), cu nodurile semi-rigide din tije;
//! - flambajul ⊥ perete al grupului: zveltețea efectivă λ_ef = h·√(A_tot/I_ef), I_ef = EI_ef/E
//!   (ca la stâlpii compuși, EC5 Anexa C.2.1), dar cel puțin zveltețea feței între șipci; fața
//!   se verifică cu 6.3.2 la lungimea echivalentă λ_ef·i_față. Opțional (`braced`), fețele se
//!   consideră ținute lateral la fiecare șipcă: lungimea = distanța dintre șipci;
//! - vântul (pe ambele fețe) se ia pe grup: momentul se împarte în cuplul fețelor (η·M/d) și
//!   momentele locale (ca la panou); fața cea mai încărcată primește încărcarea ei directă +
//!   cuplul, ca compresiune;
//! - șipcile și nodurile lor: eforturile din cadrul exact, scalate cu |V| = V din vânt + forța
//!   tăietoare din compresiune EC5 (C.5).

use serde::{Deserialize, Serialize};
use wc_actions::Combination;
use wc_common::units::{in_mm, kn, knm, m};
use wc_connections::Fastener;
use wc_ec5::{check_member, DesignForces, MemberDesign, Stability};

use crate::joints::RoofJointResult;
use crate::panel::{
    check_posts, chord_forces, panel_model, PanelGirder, PanelJointKind, PanelModel,
};
use crate::wall::WallMemberResult;

/// Șipcile care leagă cele două fețe ale modulului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceLinks {
    /// Șipca: b = dimensiunea în lungul montantului, h = grosimea prin care trec tijele
    pub member: MemberDesign,
    /// Distanța dintre șipci pe înălțime [m]; `None` = aceeași cu riglele de pe fețe
    #[serde(default)]
    pub spacing: Option<f64>,
    /// Tijele din fiecare capăt de șipcă (în forfecare, prin șipcă în montant)
    pub fastener: Fastener,
    pub count: usize,
    /// Distanța dintre tije, în lungul șipcii, și de la ultima tijă la capătul șipcii [mm]
    pub a1: f64,
    pub a3: f64,
    #[serde(default)]
    pub skip_spacing: bool,
    /// Rigiditatea nodului dată direct [kNm/rad] (`None` = din tije)
    #[serde(default)]
    pub k_r: Option<f64>,
    /// Fețele se consideră ținute lateral la fiecare șipcă (flambaj ⊥ perete între șipci),
    /// indiferent de rigiditatea nodurilor
    #[serde(default)]
    pub braced: bool,
}

/// Rezultatul montanților legați.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkedStuds {
    pub model: PanelModel,
    /// Distanța dintre șipci [m]
    pub spacing: f64,
    /// Zveltețea feței singure pe toată înălțimea, a grupului (λ_ef) și a feței între șipci
    pub lambda_face: f64,
    pub lambda_ef: f64,
    pub lambda_local: f64,
    /// Lungimea de flambaj ⊥ perete folosită la verificarea feței [m]
    pub l_ef: f64,
    pub braced: bool,
}

/// Datele montanților de la o îmbinare, pe acțiuni.
pub struct LinkLoads<'a> {
    /// Stațiile feței celei mai încărcate, fără vânt (încărcarea directă a feței)
    pub face_stations: &'a [(f64, Vec<DesignForces>)],
    /// Compresiunea totală pe ambele fețe la mijlocul înălțimii [kN]
    pub n_total: &'a [f64],
    /// Vântul pe ambele fețe [kN/m]
    pub q_total: &'a [f64],
}

pub type LinkedResult = (
    LinkedStuds,
    WallMemberResult,
    WallMemberResult,
    Option<RoofJointResult>,
);

/// Verifică fața cea mai încărcată și șipcile. `face` = grupul de montanți al unei fețe (toate
/// piesele de la îmbinare), `thickness` = grosimea panoului [mm], `h` = înălțimea [m],
/// `l_z` = flambajul în planul peretelui.
#[allow(clippy::too_many_arguments)]
pub fn check_linked_studs(
    links: &FaceLinks,
    face: &MemberDesign,
    per_face: usize,
    thickness: f64,
    h: f64,
    l_z: Option<f64>,
    combos: &[Combination],
    loads: &LinkLoads,
) -> Result<LinkedResult, String> {
    let spacing = links.spacing.or(l_z).unwrap_or(h / 3.0).clamp(0.05, h);
    let pg = PanelGirder {
        thickness,
        lines: per_face.max(1),
        bottom: None,
        post: links.member.clone(),
        post_spacing: spacing,
        joint_kind: PanelJointKind::Lateral,
        fastener: links.fastener,
        count: links.count.max(1),
        a1: links.a1,
        a3: links.a3,
        skip_spacing: links.skip_spacing,
        k_r: links.k_r,
        straw_density: 0.0,
    };
    let model = panel_model(&pg, face, 0.0, h)?;
    let a_link = h / model.panels as f64;
    // zveltețea: fața (grupul unei fețe) are i = h/√12; grupul întreg A_tot = 2·A_față
    let e = wc_common::units::in_n_mm2(face.material.props().e0_mean);
    let h_st = in_mm(face.section.h);
    let a_face = in_mm(face.section.b) * h_st;
    let i_face = h_st / 12f64.sqrt();
    let i_ef = model.ei_eff * 1e9 / e;
    let lambda_face = h * 1000.0 / i_face;
    let lambda_ef = h * 1000.0 * (2.0 * a_face / i_ef).sqrt();
    let lambda_local = a_link * 1000.0 / i_face;
    let l_ef = if links.braced {
        a_link
    } else {
        lambda_ef.max(lambda_local) * i_face / 1000.0
    };
    let mut fm = face.clone();
    fm.stability = Stability {
        l_ef_y: Some(m(l_ef)),
        l_ef_z: l_z.map(m),
        l_ef_ltb: None,
        ..Default::default()
    };
    fm.bearing = None;
    // forța tăietoare din compresiune (EC5 C.5), cu k_c al grupului
    let p = face.material.props();
    let kc = wc_ec5::uls::buckling(
        face.material.kind(),
        p.f_c0_k,
        p.e0_05,
        m(l_ef.max(1e-3)),
        wc_common::units::mm(i_face),
    )
    .k_c;
    let lam = lambda_ef.max(lambda_local);
    let v_comp = |n: f64| {
        if lam < 30.0 {
            n / (120.0 * kc)
        } else if lam < 60.0 {
            n * lam / (3600.0 * kc)
        } else {
            n / (60.0 * kc)
        }
    };
    let mut best: Option<WallMemberResult> = None;
    let mut v_max = Vec::new();
    for c in combos {
        let comb = |v: &[f64]| v.iter().zip(&c.factors).map(|(a, k)| a * k).sum::<f64>();
        let n = comb(loads.n_total).max(0.0);
        let q = comb(loads.q_total);
        let mut vm: f64 = 0.0;
        for (x, per) in loads.face_stations {
            let x = *x;
            let mg = q * x * (h - x) / 2.0;
            let vg = q * (h / 2.0 - x);
            vm = vm.max(vg.abs() + v_comp(n));
            let (ft, _) = chord_forces(&pg, face, &model, 0.0, vg, mg);
            let fd = per
                .iter()
                .zip(&c.factors)
                .fold(DesignForces::default(), |acc, (e, k)| {
                    acc.add(&e.scaled(*k))
                });
            let add = |a: f64, b: f64| if a < 0.0 { a - b.abs() } else { a + b.abs() };
            let f = DesignForces {
                n: kn(wc_common::units::in_kn(fd.n) - wc_common::units::in_kn(ft.n).abs()),
                m_y: knm(add(
                    wc_common::units::in_knm(fd.m_y),
                    wc_common::units::in_knm(ft.m_y),
                )),
                v_z: kn(add(
                    wc_common::units::in_kn(fd.v_z),
                    wc_common::units::in_kn(ft.v_z),
                )),
                ..Default::default()
            };
            let report = check_member(&fm, &f, c.duration);
            if best
                .as_ref()
                .is_none_or(|b| report.max_utilization > b.max_utilization)
            {
                best = Some(WallMemberResult {
                    name: String::new(),
                    description: String::new(),
                    combination: c.name.clone(),
                    x,
                    forces: f,
                    max_utilization: report.max_utilization,
                    report,
                });
            }
        }
        v_max.push((c.clone(), vm));
    }
    let mut stud = best.ok_or("nicio combinație")?;
    stud.name =
        format!("Montanți la îmbinarea modulelor ({per_face} pe o față), legați între fețe");
    stud.description = format!(
        "înălțime {h:.2} m; fețele legate cu șipci {}×{} la {:.2} m (grindă Vierendeel pe grosime, \
         EI_ef = {:.0} kNm², fețe separate {:.0}); flambaj ⊥ perete pe {:.2} m ({}); fața cea mai \
         încărcată: încărcarea ei + cuplul fețelor din vânt; în planul peretelui {}",
        in_mm(links.member.section.b),
        in_mm(links.member.section.h),
        a_link,
        model.ei_eff,
        model.ei_separate,
        l_ef,
        if links.braced {
            "fețele considerate ținute la fiecare șipcă".to_string()
        } else {
            format!(
                "λ_ef = {lambda_ef:.0} al grupului, EC5 C.2.1; fața singură {lambda_face:.0}, între șipci {lambda_local:.0}"
            )
        },
        match l_z {
            None => "blocat".to_string(),
            Some(l) => format!("pe {l:.2} m (între rigle)"),
        }
    );
    let (mut post, joint, _) = check_posts(&pg, face, &model, &v_max);
    post.name = "Șipcile dintre fețe".into();
    post.description = format!(
        "{}×{} mm la {:.2} m pe înălțime, o șipcă din {} la îmbinare; eforturi din cadrul \
         Vierendeel: V din vânt + V din compresiune (EC5 C.5)",
        in_mm(links.member.section.b),
        in_mm(links.member.section.h),
        a_link,
        per_face.max(1)
    );
    let joint = joint.map(|mut j| {
        j.name = "Prinderea șipcii de montant".into();
        j.description = j.description.replace("traversei", "șipcii");
        j
    });
    Ok((
        LinkedStuds {
            model,
            spacing: a_link,
            lambda_face,
            lambda_ef,
            lambda_local,
            l_ef,
            braced: links.braced,
        },
        stud,
        post,
        joint,
    ))
}
