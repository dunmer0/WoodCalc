//! Panou cu cadru dublu (PAECO) lucrând ca grindă Vierendeel pe grosimea lui: cele două fețe
//! sunt tălpile, traversele 50×50 de la ~50 cm sunt montanții, prinse lateral cu șuruburi în
//! tălpi (nod semi-rigid). Miezul (paie) și tencuiala nu se iau în calcul la rezistență; paiele
//! intră doar ca greutate, repartizată pe tot panoul.
//!
//! Elementul (căprior de panou, grindă de planșeu) se calculează ca o bară echivalentă:
//! - rigiditatea EI_ef se calibrează din cadrul Vierendeel exact (`vierendeel::unit_frame`),
//!   simplu rezemat, sub q = 1 kN/m, pe lungimea celei mai lungi părți a elementului:
//!   EI_ef = 5·L⁴ / (384·w) (include deformația din forfecarea cadrului);
//! - din diagramele barei echivalente (M, V, N) se trece la eforturile din piese:
//!   η = partea momentului preluată de cuplul tălpilor (din cadrul exact, la mijloc),
//!   N_talpă = N·EA_i/ΣEA ∓ η·M/d, M_local = EI_i/ΣEI · k·[(1−η)·|M| + η·|V|·a/2]
//!   (k ≥ 1 calibrat ca formula să acopere cadrul exact), V_talpă = EI_i/ΣEI·V;
//! - montanții și nodurile: eforturile maxime din cadrul exact, scalate cu |V|max real / V unitar.
//!
//! Rigiditatea nodului: tijele din nod (în lungul traversei, la distanța a1) lucrează ca un grup
//! la rotație, k_r = Σ Ku·r², Ku = 2/3·Kser (EC5 7.1, ρm al celor două piese).

use serde::{Deserialize, Serialize};
use wc_actions::Combination;
use wc_common::units::{in_kg_m3, in_mm, kn, knm, m};
use wc_connections::joint::JointCase;
use wc_connections::{check_joint, Fastener, JointMember, JointSpec, JointType};
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport, Stability};
use wc_materials::RectSection;

use crate::joints::RoofJointResult;
use crate::wall::vierendeel::{unit_frame, VierendeelJoint, VierendeelSpec};
use crate::wall::WallMemberResult;

use wc_common::GRAVITY;

/// Datele panoului. Talpa de sus = `BeamElement.member` (toate piesele de la îmbinare).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelGirder {
    /// Grosimea totală a panoului (de la fața tălpii de sus la fața tălpii de jos) [mm]
    pub thickness: f64,
    /// Piese pe fiecare talpă la îmbinarea modulelor (fiecare cu traversele ei)
    #[serde(default = "wc_common::defaults::two_usize")]
    pub lines: usize,
    /// O piesă a tălpii de jos, dacă diferă de cea de sus (planșeu: dulap mai înalt)
    #[serde(default)]
    pub bottom: Option<MemberDesign>,
    /// Traversa (montantul grinzii): b = dimensiunea în lungul grinzii
    pub post: MemberDesign,
    /// Distanța dintre traverse [m]
    pub post_spacing: f64,
    /// Cum e prinsă traversa de talpă
    #[serde(default)]
    pub joint_kind: PanelJointKind,
    /// Tijele din fiecare capăt de traversă
    pub fastener: Fastener,
    #[serde(default = "wc_common::defaults::two_usize")]
    pub count: usize,
    /// Lateral: distanța dintre tije, în lungul traversei; axial: distanța dintre cele două
    /// rânduri de șuruburi, în lungul tălpii (brațul cuplului) [mm]
    pub a1: f64,
    /// Distanța de la ultima tijă la capătul traversei [mm]
    pub a3: f64,
    /// Distanțele dintre tije sunt cele din agrementul șurubului (ETA): nu se compară cu
    /// minimele EC5 Tabel 8.2
    #[serde(default)]
    pub skip_spacing: bool,
    /// Rigiditatea nodului dată direct [kNm/rad] (`None` = din tije)
    #[serde(default)]
    pub k_r: Option<f64>,
    /// Densitatea paielor presate [kg/m³] (0 = fără); greutatea intră la acțiunea permanentă
    #[serde(default)]
    pub straw_density: f64,
}

/// Prinderea traversă–talpă.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelJointKind {
    /// Traversa e între tălpi, în planul lor: șuruburi prin talpă, în capul traversei (axial,
    /// în lungul fibrelor traversei); momentul din nod = cuplu de forțe axiale pe două rânduri
    #[default]
    Axial,
    /// Traversa e alăturată tălpii (suprapusă lateral): tije în forfecare prin traversă
    Lateral,
}

/// O piesă (din `lines`) a unei tălpi date ca grup.
fn one_piece(md: &MemberDesign, lines: usize) -> MemberDesign {
    let mut p = md.clone();
    p.section = RectSection::new(md.section.b / lines.max(1) as f64, md.section.h);
    p
}

fn ei_nmm2(md: &MemberDesign) -> f64 {
    let p = md.material.props();
    let (b, h) = (in_mm(md.section.b), in_mm(md.section.h));
    wc_common::units::in_n_mm2(p.e0_mean) * b * h * h * h / 12.0
}

fn ea(md: &MemberDesign) -> f64 {
    let p = md.material.props();
    wc_common::units::in_n_mm2(p.e0_mean) * in_mm(md.section.b) * in_mm(md.section.h)
}

/// Mărimile calibrate ale panoului (pe tot grupul de `lines`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelModel {
    /// Distanța dintre axele tălpilor [mm]
    pub depth: f64,
    /// Lungimea de calibrare [m] și numărul de câmpuri
    pub span: f64,
    pub panels: usize,
    /// Rigiditatea nodului [kNm/rad] (None = articulat)
    pub k_r: Option<f64>,
    /// EI echivalent al grupului [kNm²] și EI-ul tălpilor fără conlucrare
    pub ei_eff: f64,
    pub ei_separate: f64,
    /// EI-ul cu conlucrare completă (Steiner) [kNm²]
    pub ei_full: f64,
    pub eta: f64,
    /// Factorii de calibrare ai momentului local (talpa de sus, de jos)
    pub k_local: (f64, f64),
    /// Greutatea proprie pe metru [kN/m]: lemn și paie
    pub timber_weight: f64,
    pub straw_weight: f64,
    #[serde(skip)]
    post_unit: (f64, f64, f64),
    #[serde(skip)]
    v_unit: f64,
    #[serde(skip)]
    a: f64,
}

/// Rezultatul verificărilor panoului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelResult {
    pub model: PanelModel,
    pub top_chord: WallMemberResult,
    pub bottom_chord: WallMemberResult,
    pub post: WallMemberResult,
    /// Prinderea laterală (tije în forfecare)
    #[serde(default)]
    pub joint: Option<RoofJointResult>,
    /// Prinderea axială (șuruburi în capul traversei)
    #[serde(default)]
    pub screws: Option<crate::wall::vierendeel::VierendeelJointResult>,
    pub notes: Vec<String>,
    pub max_utilization: f64,
}

fn top_bottom(pg: &PanelGirder, top: &MemberDesign) -> (MemberDesign, MemberDesign) {
    let t = one_piece(top, pg.lines);
    let b = pg.bottom.clone().unwrap_or_else(|| t.clone());
    (t, b)
}

/// Rigiditatea nodului din tije [kNm/rad], pe un nod.
pub fn joint_k_r(pg: &PanelGirder, chord: &MemberDesign) -> f64 {
    if pg.joint_kind == PanelJointKind::Axial {
        if pg.count < 2 {
            return 0.0;
        }
        let per_row = (pg.count / 2) as f64;
        let t_pen = (pg.fastener.length - in_mm(chord.section.h)).max(0.0);
        let k = crate::wall::vierendeel::screw_axial_k_ser(&pg.fastener, t_pen) * 2.0 / 3.0;
        let r = pg.a1 / 2.0;
        return 2.0 * per_row * k * r * r / 1e6;
    }
    let rho1 = in_kg_m3(pg.post.material.props().rho_mean);
    let rho2 = in_kg_m3(chord.material.props().rho_mean);
    let ku = wc_connections::slip::k_ser(&pg.fastener, rho1, Some(rho2)) * 2.0 / 3.0;
    let n = pg.count.max(1);
    let c = (n as f64 - 1.0) / 2.0;
    let sum_r2: f64 = (0..n).map(|i| ((i as f64 - c) * pg.a1).powi(2)).sum();
    ku * sum_r2 / 1e6
}

/// Calibrarea pe lungimea `span` [m] (de regulă cea mai lungă parte a elementului).
pub fn panel_model(
    pg: &PanelGirder,
    top: &MemberDesign,
    tributary: f64,
    span: f64,
) -> Result<PanelModel, String> {
    let lines = pg.lines.max(1) as f64;
    let (t, b) = top_bottom(pg, top);
    let (ht, hb) = (in_mm(t.section.h), in_mm(b.section.h));
    let depth = pg.thickness - ht / 2.0 - hb / 2.0;
    if depth <= 0.0 {
        return Err("grosimea panoului e mai mică decât tălpile".into());
    }
    if pg.post_spacing <= 0.0 || span <= 0.0 {
        return Err("distanța dintre traverse și deschiderea trebuie să fie pozitive".into());
    }
    let panels = ((span / pg.post_spacing).round() as usize).max(1);
    let k_r = match pg.k_r {
        Some(k) => Some(k),
        None => {
            let k = joint_k_r(pg, &t).min(joint_k_r(pg, &b));
            (k > 1e-6).then_some(k)
        }
    };
    let mut post = pg.post.clone();
    post.stability = Stability::default();
    let spec = VierendeelSpec {
        depth: depth / 1000.0,
        panels,
        chord: t.clone(),
        chord_layers: 1,
        post,
        joint: match k_r {
            Some(k) => VierendeelJoint::Spring { k_r: k },
            None => VierendeelJoint::Pinned,
        },
        screws: None,
        diagonals: None,
        bottom_chord: Some(b.clone()),
        over_modules: None,
        upper_rows: vec![],
        bottom_chord_layers: None,
        mid_chord_layers: None,
    };
    let u = unit_frame(&spec, span)?;
    let l_mm = span * 1000.0;
    // EI pe o linie [N·mm²]: w = 5 q L⁴ / (384 EI), q = 1 N/mm
    let ei_line = 5.0 * l_mm.powi(4) / (384.0 * u.deflection.max(1e-9));
    let (eit, eib) = (ei_nmm2(&t), ei_nmm2(&b));
    let (eat, eab) = (ea(&t), ea(&b));
    let z_t = depth * eab / (eat + eab);
    let z_b = depth - z_t;
    let ei_full_line = eit + eib + eat * z_t * z_t + eab * z_b * z_b;
    let d_m = depth / 1000.0;
    let m_mid = span * span / 8.0;
    // forța axială la mijloc (media celor două tălpi)
    let n_at = |bars: &[Vec<(f64, f64, f64, f64)>]| -> f64 {
        let mut best = (f64::MAX, 0.0);
        let mut x0 = 0.0;
        for bar in bars {
            for &(x, n, _, _) in bar {
                let dx = (x0 + x - span / 2.0).abs();
                if dx < best.0 {
                    best = (dx, n);
                }
            }
            x0 += bar.last().map_or(0.0, |s| s.0);
        }
        best.1.abs()
    };
    let eta = ((n_at(&u.top) + n_at(&u.bottom)) / 2.0 * d_m / m_mid).clamp(0.0, 1.0);
    let a = span / panels as f64;
    // calibrarea momentului local, pe fiecare talpă: formula trebuie să acopere maximul din
    // cadrul exact și valorile din stațiile unde momentul nu e neglijabil
    let calib = |bars: &[Vec<(f64, f64, f64, f64)>], share: f64| -> f64 {
        let mut pts = Vec::new();
        let mut x0 = 0.0;
        for bar in bars {
            for &(x, _, _, mm) in bar {
                let xx = x0 + x;
                let mg = xx * (span - xx) / 2.0;
                let vg = (span / 2.0 - xx).abs();
                pts.push((mm.abs(), share * ((1.0 - eta) * mg + eta * vg * a / 2.0)));
            }
            x0 += bar.last().map_or(0.0, |s| s.0);
        }
        let max_a = pts.iter().map(|p| p.0).fold(0.0, f64::max);
        let max_p = pts.iter().map(|p| p.1).fold(0.0, f64::max);
        let mut k = if max_p > 1e-12 { max_a / max_p } else { 1.0 };
        for &(ac, pr) in &pts {
            if pr > 0.25 * max_p {
                k = k.max(ac / pr);
            }
        }
        k.max(1.0)
    };
    let k_local = (
        calib(&u.top, eit / (eit + eib)),
        calib(&u.bottom, eib / (eit + eib)),
    );
    let post_unit = u
        .post_ends
        .iter()
        .fold((0.0_f64, 0.0_f64, 0.0_f64), |acc, e| {
            (
                acc.0.max(e.0.abs()),
                acc.1.max(e.1.abs()),
                acc.2.max(e.2.abs()),
            )
        });
    // greutatea: tălpi + traverse (lemn), paie pe miez
    let rho = |md: &MemberDesign| in_kg_m3(md.material.props().rho_mean);
    let area = |md: &MemberDesign| in_mm(md.section.b) * in_mm(md.section.h) / 1e6;
    let post_len = pg.thickness / 1000.0;
    let timber = (rho(&t) * area(&t) + rho(&b) * area(&b)) * lines
        + rho(&pg.post) * area(&pg.post) * post_len * lines / pg.post_spacing;
    let core = ((pg.thickness - ht - hb) / 1000.0).max(0.0);
    let straw = pg.straw_density * core * tributary;
    Ok(PanelModel {
        depth,
        span,
        panels,
        k_r,
        ei_eff: ei_line * lines / 1e9,
        ei_separate: (eit + eib) * lines / 1e9,
        ei_full: ei_full_line * lines / 1e9,
        eta,
        k_local,
        timber_weight: timber * GRAVITY / 1000.0,
        straw_weight: straw * GRAVITY / 1000.0,
        post_unit,
        v_unit: span / 2.0,
        a,
    })
}

/// Secțiunea echivalentă pentru calculul static: aria tălpilor, I = EI_ef / E (E al tălpii de
/// sus), G mare (forfecarea cadrului e deja în EI_ef).
pub fn equivalent_stiffness(
    pg: &PanelGirder,
    top: &MemberDesign,
    model: &PanelModel,
) -> wc_statics::Stiffness {
    let (_, b) = top_bottom(pg, top);
    let p = top.material.props();
    let e = wc_common::units::in_n_mm2(p.e0_mean);
    let area = in_mm(top.section.b) * in_mm(top.section.h)
        + in_mm(b.section.b) * in_mm(b.section.h) * pg.lines.max(1) as f64;
    wc_statics::Stiffness {
        e: p.e0_mean,
        g: p.g_mean * 1e4,
        area: wc_common::units::mm2(area),
        inertia: wc_common::units::mm4(model.ei_eff * 1e9 / e),
    }
}

/// Talpa de sus și de jos (grupurile) cu stabilitatea în planul grinzii între traverse.
fn chord_designs(pg: &PanelGirder, top: &MemberDesign) -> (MemberDesign, MemberDesign) {
    let (_, b) = top_bottom(pg, top);
    let mut t = top.clone();
    let mut bb = b.widened(pg.lines);
    for c in [&mut t, &mut bb] {
        c.stability.l_ef_y = Some(m(pg.post_spacing));
        c.stability.l_ef_ltb = Some(m(pg.post_spacing));
        c.bearing = None;
    }
    // reazemul: pe talpa de jos
    bb.bearing = top.bearing;
    (t, bb)
}

/// Eforturile din tălpi într-o stație a barei echivalente (N, V, M ale grupului).
pub fn chord_forces(
    pg: &PanelGirder,
    top: &MemberDesign,
    model: &PanelModel,
    n: f64,
    v: f64,
    mo: f64,
) -> (DesignForces, DesignForces) {
    let (t, b) = chord_designs(pg, top);
    let (eat, eab) = (ea(&t), ea(&b));
    let (eit, eib) = (ei_nmm2(&t), ei_nmm2(&b));
    let d = model.depth / 1000.0;
    let couple = model.eta * mo / d;
    let loc = (1.0 - model.eta) * mo.abs() + model.eta * v.abs() * model.a / 2.0;
    let sgn = if mo < 0.0 { -1.0 } else { 1.0 };
    let f = |share_a: f64, share_i: f64, n_c: f64, k: f64| DesignForces {
        n: kn(n * share_a + n_c),
        m_y: knm(sgn * loc * share_i * k),
        v_z: kn(v * share_i),
        ..Default::default()
    };
    (
        f(
            eat / (eat + eab),
            eit / (eit + eib),
            -couple,
            model.k_local.0,
        ),
        f(
            eab / (eat + eab),
            eib / (eit + eib),
            couple,
            model.k_local.1,
        ),
    )
}

/// Verificarea tălpilor într-o stație: (raportul determinant, talpa de sus, talpa de jos).
pub fn check_chords(
    pg: &PanelGirder,
    top: &MemberDesign,
    model: &PanelModel,
    f: (f64, f64, f64),
    duration: wc_common::LoadDuration,
    bearing_force: Option<wc_common::units::Force>,
) -> (MemberReport, MemberReport) {
    let (mut t, mut b) = chord_designs(pg, top);
    let (ft, fb) = chord_forces(pg, top, model, f.0, f.1, f.2);
    if let (Some(bf), Some(br)) = (bearing_force, b.bearing.as_mut()) {
        br.force = bf;
    }
    t.bearing = None;
    (
        check_member(&t, &ft, duration),
        check_member(&b, &fb, duration),
    )
}

/// Verificările traverselor și ale nodurilor, pe combinații: `v_max` = |V| maxim din fiecare
/// combinație (grupul întreg).
pub fn check_posts(
    pg: &PanelGirder,
    top: &MemberDesign,
    model: &PanelModel,
    combos: &[(Combination, f64)],
) -> (
    WallMemberResult,
    Option<RoofJointResult>,
    Option<crate::wall::vierendeel::VierendeelJointResult>,
) {
    let lines = pg.lines.max(1) as f64;
    let (t, _) = top_bottom(pg, top);
    let mut post = pg.post.clone();
    let len = m(model.depth / 1000.0);
    post.stability = Stability {
        l_ef_y: Some(len),
        l_ef_z: Some(len),
        l_ef_ltb: Some(len),
        ..Default::default()
    };
    post.bearing = None;
    let mut best: Option<WallMemberResult> = None;
    let mut cases = Vec::new();
    let mut axial_best: Option<crate::wall::vierendeel::VierendeelJointResult> = None;
    // nodul cu pătrunderea cea mai mică (talpa cea mai groasă sub capul șurubului)
    let (_, bch) = top_bottom(pg, top);
    let head_chord = if bch.section.h > t.section.h {
        bch
    } else {
        t.clone()
    };
    let vspec = VierendeelSpec {
        depth: model.depth / 1000.0,
        panels: model.panels,
        chord: head_chord,
        chord_layers: 1,
        post: pg.post.clone(),
        joint: VierendeelJoint::Screwed,
        screws: Some(crate::wall::vierendeel::VierendeelScrews {
            fastener: pg.fastener,
            per_row: (pg.count / 2).max(1),
            lever: pg.a1,
        }),
        diagonals: None,
        bottom_chord: None,
        over_modules: None,
        upper_rows: vec![],
        bottom_chord_layers: None,
        mid_chord_layers: None,
    };
    for (c, v_max) in combos {
        let s = v_max / lines / model.v_unit.max(1e-9);
        let (pn, pv, pm) = (
            model.post_unit.0 * s,
            model.post_unit.1 * s,
            model.post_unit.2 * s,
        );
        let f = DesignForces {
            n: kn(-pn),
            m_y: knm(pm),
            v_z: kn(pv),
            ..Default::default()
        };
        let rep = check_member(&post, &f, c.duration);
        // la prinderea axială, traversa e între tălpi: N > 0 = întindere (smulge șuruburile)
        if best
            .as_ref()
            .is_none_or(|b| rep.max_utilization > b.max_utilization)
        {
            best = Some(WallMemberResult {
                name: "Traversa (montantul grinzii Vierendeel)".into(),
                description: format!(
                    "{}×{} mm la {:.2} m, o linie din {}",
                    in_mm(pg.post.section.b),
                    in_mm(pg.post.section.h),
                    pg.post_spacing,
                    pg.lines.max(1)
                ),
                combination: c.name.clone(),
                x: 0.0,
                forces: f,
                max_utilization: rep.max_utilization,
                report: rep,
            });
        }
        if pg.joint_kind == PanelJointKind::Axial {
            // N din traversă: + întindere (cuplul + întinderea smulg șuruburile)
            let checks = crate::wall::vierendeel::joint_checks(
                &vspec,
                c,
                pn,
                pm,
                in_mm(vspec.chord.section.h),
            );
            let u = checks.iter().map(|x| x.utilization).fold(0.0, f64::max);
            if axial_best.as_ref().is_none_or(|b| u > b.max_utilization) {
                axial_best = Some(crate::wall::vierendeel::VierendeelJointResult {
                    combination: c.name.clone(),
                    m: pm,
                    n: pn,
                    v: pv,
                    checks,
                    max_utilization: u,
                });
            }
        }
        cases.push(JointCase {
            name: c.name.clone(),
            duration: c.duration,
            n: pn,
            v: pv,
            m: pm,
            f_ax: 0.0,
            seismic: c.kind == wc_actions::CombinationKind::UlsSeismic,
        });
    }
    let post_res = best.expect("cel puțin o combinație");
    if pg.joint_kind == PanelJointKind::Axial {
        return (post_res, None, axial_best);
    }
    cases.retain(|c| c.n.abs() + c.v.abs() + c.m.abs() > 1e-9);
    let spec = JointSpec {
        joint: JointType::TimberSingle,
        fastener: pg.fastener,
        member1: JointMember {
            material: pg.post.material,
            t: in_mm(pg.post.section.h),
            h: in_mm(pg.post.section.b),
        },
        member2: Some(JointMember {
            material: t.material,
            t: in_mm(t.section.b),
            h: in_mm(t.section.h),
        }),
        angle_deg: 90.0,
        both_faces: false,
        rows: 1,
        per_row: pg.count.max(1),
        a1: pg.a1,
        a2: 0.0,
        a3: pg.a3,
        service_class: pg.post.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: pg.skip_spacing,
        strap: None,
        end_tearing: false,
    };
    let report = check_joint(&spec, &cases);
    let joint = RoofJointResult {
        name: "Nodul traversă–talpă".into(),
        description: format!(
            "{} tije în capătul traversei, moment + forță tăietoare + forță axială din cadru{}",
            pg.count.max(1),
            match model.k_r {
                Some(k) => format!(", k_r = {k:.2} kNm/rad"),
                None => ", nod articulat".into(),
            }
        ),
        spec,
        report,
    };
    (post_res, Some(joint), None)
}

/// Rezumatul pentru raport și note.
pub fn notes(model: &PanelModel) -> Vec<String> {
    vec![
        format!(
            "Panou Vierendeel: d = {:.0} mm între axele tălpilor, traverse la {:.2} m; EI_ef = {:.0} kNm² \
             (fără conlucrare {:.0}, conlucrare completă {:.0}); η = {:.2} din moment preluat de cuplul tălpilor.",
            model.depth,
            model.a,
            model.ei_eff,
            model.ei_separate,
            model.ei_full,
            model.eta
        ),
        format!(
            "Rigiditatea calibrată pe cadrul exact simplu rezemat de {:.2} m (cea mai lungă parte a elementului).",
            model.span
        ),
    ]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use wc_common::{LoadDuration, ServiceClass};
    use wc_connections::FastenerKind;
    use wc_materials::StrengthClass;

    pub(crate) fn md(b: f64, h: f64) -> MemberDesign {
        MemberDesign {
            material: StrengthClass::C24,
            section: RectSection::mm(b, h),
            service_class: ServiceClass::SC2,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        }
    }
    /// Ca `md`, în clasa de exploatare 1.
    pub(crate) fn md_sc1(b: f64, h: f64) -> MemberDesign {
        MemberDesign {
            service_class: ServiceClass::SC1,
            ..md(b, h)
        }
    }

    pub(crate) fn girder(thickness: f64) -> PanelGirder {
        PanelGirder {
            thickness,
            lines: 2,
            bottom: None,
            post: md(50.0, 50.0),
            post_spacing: 0.5,
            joint_kind: PanelJointKind::Lateral,
            fastener: Fastener::new(FastenerKind::Screw, 6.0, 100.0, 800.0),
            count: 2,
            a1: 50.0,
            a3: 25.0,
            skip_spacing: false,
            k_r: None,
            straw_density: 0.0,
        }
    }

    #[test]
    fn stiffness_between_limits() {
        let top = md(100.0, 100.0);
        let gd = girder(400.0);
        let semi = panel_model(&gd, &top, 1.0, 5.0).unwrap();
        assert!((semi.depth - 300.0).abs() < 1e-9);
        assert_eq!(semi.panels, 10);
        assert!(
            semi.k_r.unwrap() > 0.5 && semi.k_r.unwrap() < 5.0,
            "{:?}",
            semi.k_r
        );
        let mut rg = gd.clone();
        rg.k_r = Some(1e5);
        let rigid = panel_model(&rg, &top, 1.0, 5.0).unwrap();
        assert!(semi.ei_separate < semi.ei_eff);
        assert!(semi.ei_eff < rigid.ei_eff);
        assert!(rigid.ei_eff < rigid.ei_full);
        assert!(rigid.eta > semi.eta);
        // greutatea lemnului: 4 piese 50×100 + traverse 2·50×50·0,4 m la 0,5 m
        let w = (4.0 * 0.005 + 2.0 * 0.0025 * 0.4 / 0.5) * 420.0 * 9.81 / 1000.0;
        assert!(
            (semi.timber_weight - w).abs() < 1e-6,
            "{}",
            semi.timber_weight
        );
    }

    #[test]
    fn axial_screws_in_post_end() {
        // traversa 50×100 între tălpi, 2 șuruburi Ø6×160 prin talpa de 100 (pătrundere 60 mm),
        // la 25 mm: Kser,ax = 25·6·(min(96, 60) − 6) = 8100 N/mm, Ku = 5400,
        // k_r = 2·1·5400·12,5² = 1,6875 kNm/rad
        let top = md(100.0, 100.0);
        let mut gd = girder(400.0);
        gd.joint_kind = PanelJointKind::Axial;
        gd.post = md(50.0, 100.0);
        gd.fastener = Fastener::new(FastenerKind::Screw, 6.0, 160.0, 800.0);
        gd.a1 = 25.0;
        let k = joint_k_r(&gd, &one_piece(&top, 2));
        assert!((k - 1.6875).abs() < 1e-9, "{k}");
        let pm = panel_model(&gd, &top, 1.0, 4.0).unwrap();
        let (_, joint, screws) = check_posts(
            &gd,
            &top,
            &pm,
            &[(
                wc_actions::Combination {
                    name: "1,35G".into(),
                    kind: wc_actions::CombinationKind::UlsFundamental,
                    duration: LoadDuration::Permanent,
                    factors: vec![1.35],
                    leading: None,
                },
                5.0,
            )],
        );
        assert!(joint.is_none());
        let sc = screws.unwrap();
        assert!(sc.max_utilization > 0.0 && !sc.checks.is_empty());
    }

    #[test]
    fn chord_forces_cover_exact_frame() {
        // bara echivalentă simplu rezemată sub q: la mijloc forța din talpă = η·M/d
        let top = md(100.0, 100.0);
        let mut gd = girder(400.0);
        gd.k_r = Some(1e5);
        let pm = panel_model(&gd, &top, 1.0, 5.0).unwrap();
        let q = 2.0;
        let mo = q * 25.0 / 8.0;
        let (ft, fb) = chord_forces(&gd, &top, &pm, 0.0, 0.0, mo);
        let nt = wc_common::units::in_kn(ft.n);
        assert!(nt < 0.0);
        assert!((nt + wc_common::units::in_kn(fb.n)).abs() < 1e-9);
        assert!((nt.abs() - pm.eta * mo / 0.3).abs() < 1e-9);
        assert!(pm.k_local.0 >= 1.0 && pm.k_local.1 >= 1.0);
        let (post, joint, _) = check_posts(
            &gd,
            &top,
            &pm,
            &[(
                wc_actions::Combination {
                    name: "1,35G".into(),
                    duration: LoadDuration::Permanent,
                    kind: wc_actions::CombinationKind::UlsFundamental,
                    factors: vec![1.35],
                    leading: None,
                },
                q * 2.5,
            )],
        );
        assert!(post.max_utilization > 0.0);
        assert!(joint.unwrap().report.max_utilization > 0.0);
    }
}
