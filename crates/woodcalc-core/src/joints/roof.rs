//! Îmbinările șarpantei: ancorele cosoroabei, cleștii, înnădirea căpriorului, legăturile
//! căpriorilor de cosoroabă.

use crate::beam_analysis::BeamAnalysis;
use crate::roof::{RafterJoint, RoofGeometry};
use serde::{Deserialize, Serialize};
use wc_common::units::{in_kn, in_knm, in_m, in_mm};
use wc_connections::{
    check_joint, Fastener, FastenerKind, JointCase, JointMember, JointReport, JointSpec, JointType,
};
use wc_ec5::MemberDesign;

use super::*;

/// Prinderea cu tije a unei piese (clești, eclise, petrecere).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoltGroup {
    pub fastener: Fastener,
    pub rows: usize,
    pub per_row: usize,
    /// a1, a2, a3 [mm]
    pub a1: f64,
    pub a2: f64,
    pub a3: f64,
}

/// Ancora cosoroabei: tijă (bulon / tijă filetată) prin cosoroabă, prinsă în centura de beton.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorSpec {
    pub fastener: Fastener,
}

/// Îmbinările șarpantei (cu valori implicite, ca proiectele vechi să le aibă calculate).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofJoints {
    #[serde(default = "default_anchor")]
    pub anchor: AnchorSpec,
    /// Cleștii prinși de căpriori la fiecare capăt
    #[serde(default = "default_collar")]
    pub collar: BoltGroup,
    /// Clești dubli (câte o scândură pe fiecare față a căpriorului, fiecare de b/2)
    #[serde(default = "wc_common::defaults::yes")]
    pub collar_double: bool,
    /// Eclisele înnădirii (pe pană sau Gerber): două scânduri laterale de grosime `splice_side_t`;
    /// la petrecere: grupul de buloane care leagă cele două bucăți
    #[serde(default = "default_splice")]
    pub splice: BoltGroup,
    #[serde(default = "default_side_t")]
    pub splice_side_t: f64,
    #[serde(default = "default_overlap")]
    pub overlap: BoltGroup,
    /// Verificările NP 005 pentru îmbinări disipative
    #[serde(default)]
    pub seismic: bool,
    /// Ancorele metalice de căprior (tip LK, bandă perforată în Z) la cosoroabă și la pană
    #[serde(default = "default_tie")]
    pub rafter_tie: RafterTie,
    /// Prinderea de la coamă a căpriorilor (panourilor) articulați cap în cap, fără pană de
    /// coamă: tije pe fiecare legătură piesă–piesă (la panou: fiecare talpă)
    #[serde(default)]
    pub ridge: Option<BoltGroup>,
}

/// Ancoră metalică de căprior: bandă perforată prinsă cu cuie pe fața căpriorului și pe fața
/// cosoroabei / penei; preia ridicarea din vânt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RafterTie {
    pub enabled: bool,
    /// Modelul (pentru raport), ex. „LK2 32×170×2”
    #[serde(default)]
    pub model: String,
    pub fastener: Fastener,
    /// Cuie pe latura de pe căprior, respectiv pe cosoroabă / pană
    pub nails_rafter: usize,
    pub nails_support: usize,
    /// Tabla: grosime, lățime, diametrul găurilor [mm], fu [N/mm²]
    pub plate_t: f64,
    pub width: f64,
    pub hole_d: f64,
    pub f_u: f64,
    /// Ancore pe căprior la fiecare reazem (1 sau 2, câte una pe fiecare față)
    pub per_rafter: usize,
    /// Și la pana intermediară / de coamă
    #[serde(default = "wc_common::defaults::yes")]
    pub at_purlins: bool,
}

fn default_tie() -> RafterTie {
    let mut f = Fastener::new(FastenerKind::NailRing, 4.0, 40.0, 600.0);
    f.head_d = Some(8.0);
    RafterTie {
        enabled: true,
        model: "LK2 32×170×2".into(),
        fastener: f,
        nails_rafter: 8,
        nails_support: 6,
        plate_t: 2.0,
        width: 32.0,
        hole_d: 5.0,
        f_u: 270.0,
        per_rafter: 1,
        at_purlins: true,
    }
}

fn default_side_t() -> f64 {
    40.0
}

fn default_anchor() -> AnchorSpec {
    let mut f = Fastener::bolt(12.0, 400.0);
    f.washer_d = Some(50.0);
    AnchorSpec { fastener: f }
}

fn default_collar() -> BoltGroup {
    BoltGroup {
        fastener: Fastener::bolt(12.0, 400.0),
        rows: 1,
        per_row: 2,
        a1: 84.0,
        a2: 48.0,
        a3: 100.0,
    }
}

fn default_splice() -> BoltGroup {
    BoltGroup {
        fastener: Fastener::bolt(12.0, 400.0),
        rows: 2,
        per_row: 2,
        a1: 84.0,
        a2: 60.0,
        a3: 100.0,
    }
}

fn default_overlap() -> BoltGroup {
    BoltGroup {
        fastener: Fastener::bolt(16.0, 400.0),
        rows: 1,
        per_row: 3,
        a1: 250.0,
        a2: 64.0,
        a3: 120.0,
    }
}

impl Default for RoofJoints {
    fn default() -> Self {
        Self {
            anchor: default_anchor(),
            collar: default_collar(),
            collar_double: true,
            splice: default_splice(),
            splice_side_t: default_side_t(),
            overlap: default_overlap(),
            seismic: false,
            rafter_tie: default_tie(),
            ridge: None,
        }
    }
}

/// O îmbinare a șarpantei, verificată.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofJointResult {
    pub name: String,
    /// Ce transmite și cum e modelată
    pub description: String,
    pub spec: JointSpec,
    pub report: JointReport,
}

fn member_of(d: &MemberDesign, t: f64) -> JointMember {
    JointMember {
        material: d.material,
        t,
        h: in_mm(d.section.h),
    }
}

fn spec_of(
    g: &BoltGroup,
    joint: JointType,
    m1: JointMember,
    m2: Option<JointMember>,
    angle: f64,
    sc: wc_common::ServiceClass,
    seismic: bool,
) -> JointSpec {
    JointSpec {
        joint,
        fastener: g.fastener,
        member1: m1,
        member2: m2,
        angle_deg: angle,
        both_faces: false,
        rows: g.rows,
        per_row: g.per_row,
        a1: g.a1,
        a2: g.a2,
        a3: g.a3,
        service_class: sc,
        seismic,
        member2_end: false,
        skip_spacing: false,
        strap: None,
        end_tearing: false,
    }
}

/// Eforturile din diagrame la abscisa `x` (pe proiecție), pentru fiecare combinație:
/// (N, V la stânga, V la dreapta, M) – valorile celor două stații care cad în x.
fn forces_at(a: &BeamAnalysis, x: f64) -> Vec<(usize, f64, f64, f64, f64)> {
    a.combos
        .iter()
        .enumerate()
        .map(|(ci, c)| {
            let pts: Vec<_> = c
                .diagrams
                .iter()
                .flatten()
                .filter(|p| (in_m(p.x) - x).abs() < 1e-6)
                .collect();
            if pts.is_empty() {
                // cea mai apropiată stație
                let p = c
                    .diagrams
                    .iter()
                    .flatten()
                    .min_by(|a, b| (in_m(a.x) - x).abs().total_cmp(&(in_m(b.x) - x).abs()));
                return p
                    .map(|p| (ci, in_kn(p.n), in_kn(p.v), in_kn(p.v), in_knm(p.m)))
                    .unwrap_or((ci, 0.0, 0.0, 0.0, 0.0));
            }
            let first = pts[0];
            let last = pts[pts.len() - 1];
            let n = if in_kn(first.n).abs() < in_kn(last.n).abs() {
                in_kn(first.n)
            } else {
                in_kn(last.n)
            };
            let m =
                pts.iter()
                    .map(|p| in_knm(p.m))
                    .fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a });
            (ci, n, in_kn(first.v), in_kn(last.v), m)
        })
        .collect()
}

/// Îmbinările șarpantei pe scaune.
pub struct RoofJointSources<'a> {
    pub geometry: &'a RoofGeometry,
    pub rafter_design: &'a MemberDesign,
    pub collar_design: &'a MemberDesign,
    pub wall_plate_design: &'a MemberDesign,
    pub purlin_design: &'a MemberDesign,
    pub rafter: &'a BeamAnalysis,
    /// Pentru fiecare rând de clești: numele și N pe acțiuni (acțiunile căpriorului)
    pub collars: Vec<(&'a str, &'a [f64])>,
    /// Articulația de la coamă: forța pe căprior (global: orizontal, vertical) pe acțiuni și
    /// numărul de legături piesă–piesă între care se împarte
    pub ridge: Option<(&'a [[f64; 2]], f64)>,
    /// Pentru fiecare cosoroabă: nume, forța orizontală și verticală pe căprior pe acțiuni,
    /// raportul reacțiune ancoră / forță pe căprior
    pub plates: Vec<(String, &'a [f64], &'a [f64], f64)>,
}

pub fn roof_joints(j: &RoofJoints, s: &RoofJointSources) -> Vec<RoofJointResult> {
    let g = s.geometry;
    let actions = &s.rafter.actions;
    let sc = s.rafter_design.service_class;
    let mut out = Vec::new();

    // ancorele: tijă prin cosoroabă în beton (beton ≈ placă groasă, o tăietură, EC5 8.10)
    for (name, h, v, ratio) in &s.plates {
        let wp = s.wall_plate_design;
        let forces: Vec<JointActionForces> = h
            .iter()
            .zip(v.iter())
            .map(|(h, v)| JointActionForces {
                n: 0.0,
                v: h * ratio,
                m: 0.0,
                f_ax: -v * ratio,
            })
            .collect();
        let spec = JointSpec {
            joint: JointType::SteelSingle {
                plate_t: j.anchor.fastener.d,
            },
            fastener: j.anchor.fastener,
            // tija străbate cosoroaba pe înălțime; forța orizontală e ⊥ fibre, pe lățimea b
            member1: JointMember {
                material: wp.material,
                t: in_mm(wp.section.h),
                h: in_mm(wp.section.b),
            },
            member2: None,
            angle_deg: 0.0,
            both_faces: false,
            rows: 1,
            per_row: 1,
            a1: 0.0,
            a2: 0.0,
            a3: 1000.0,
            service_class: wp.service_class,
            seismic: j.seismic,
            member2_end: false,
            skip_spacing: false,
            strap: None,
            end_tearing: false,
        };
        let mut cases = cases_from_actions(actions, &forces);
        for c in &mut cases {
            c.v = c.v.abs();
        }
        let mut report = check_joint(&spec, &cases);
        report.notes.push(
            "Ancorarea tijei în beton (SR EN 1992-4) nu se verifică aici; betonul e tratat ca placă groasă."
                .into(),
        );
        out.push(RoofJointResult {
            name: format!("Ancoră · {name}"),
            description: format!(
                "forfecare din împingere / vânt ⊥ fibre și smulgere la ridicare, câte o ancoră la {:.2} m",
                g.anchor_spacing
            ),
            spec,
            report,
        });
    }

    // cleștii: la fiecare capăt, prinși de căprior
    for (cname, n) in &s.collars {
        let cd = s.collar_design;
        let (joint, t) = if j.collar_double {
            (JointType::TimberDouble, in_mm(cd.section.b) / 2.0)
        } else {
            (JointType::TimberSingle, in_mm(cd.section.b))
        };
        let spec = spec_of(
            &j.collar,
            joint,
            member_of(cd, t),
            Some(member_of(s.rafter_design, in_mm(s.rafter_design.section.b))),
            g.slope_deg,
            sc,
            j.seismic,
        );
        let forces: Vec<JointActionForces> = n
            .iter()
            .map(|n| JointActionForces {
                n: *n,
                ..Default::default()
            })
            .collect();
        let report = check_joint(&spec, &cases_from_actions(actions, &forces));
        out.push(RoofJointResult {
            name: format!("{cname} – căprior"),
            description: format!(
                "forța din clește, la fiecare capăt; {}",
                if j.collar_double {
                    "clești dubli (două tăieri)"
                } else {
                    "clește simplu (o tăietură)"
                }
            ),
            spec,
            report,
        });
    }

    // coama: căpriorii (panourile) cap în cap, prinși cu tije; compresiunea în lungul căpriorului
    // trece prin contact, tijele preiau tăietoarea și eventuala întindere
    if let (Some(rg), Some((f, links))) = (&j.ridge, s.ridge) {
        let rd = s.rafter_design;
        let a = g.slope_deg.to_radians();
        let links = links.max(1.0);
        let forces: Vec<JointActionForces> = f
            .iter()
            .map(|[fx, fz]| JointActionForces {
                n: (fx * a.cos() + fz * a.sin()) / links,
                v: (-fx * a.sin() + fz * a.cos()) / links,
                ..Default::default()
            })
            .collect();
        let mut cases = cases_from_actions(actions, &forces);
        for c in cases.iter_mut() {
            c.n = c.n.max(0.0);
        }
        cases.retain(|c| c.n.abs() + c.v.abs() > 1e-9);
        let spec = spec_of(
            rg,
            JointType::TimberSingle,
            member_of(rd, in_mm(rd.section.b)),
            Some(member_of(
                rd,
                (rg.fastener.length - in_mm(rd.section.b)).max(0.0),
            )),
            (180.0 - 2.0 * g.slope_deg).clamp(0.0, 90.0),
            sc,
            j.seismic,
        );
        let report = check_joint(&spec, &cases);
        out.push(RoofJointResult {
            name: "Coamă – căprior pe căprior".into(),
            description: format!(
                "căpriorii cap în cap la coamă; forța din articulație împărțită pe {links:.0} legături; compresiunea trece prin contact, tijele preiau tăietoarea și întinderea"
            ),
            spec,
            report,
        });
    }

    // înnădirea căpriorului
    let rd = s.rafter_design;
    let rafter_m = member_of(rd, in_mm(rd.section.b));
    let x0 = g.overhang.max(0.0);
    let joint = match (g.rafter_joint, g.purlin_x) {
        (RafterJoint::Gerber { offset }, Some(px)) => Some((x0 + px + offset, false, false)),
        (RafterJoint::OverPurlin, Some(px)) => Some((x0 + px, true, false)),
        (RafterJoint::Overlap, Some(px)) => Some((x0 + px, false, true)),
        _ => None,
    };
    if let Some((x, over_purlin, overlap)) = joint {
        let at = forces_at(s.rafter, x);
        let cases: Vec<JointCase>;
        let spec;
        let (name, description);
        if overlap {
            spec = spec_of(
                &j.overlap,
                JointType::TimberSingle,
                rafter_m,
                Some(rafter_m),
                0.0,
                sc,
                j.seismic,
            );
            cases = at
                .iter()
                .map(|&(ci, n, vl, vr, m)| JointCase {
                    name: s.rafter.combos[ci].combination.name.clone(),
                    duration: s.rafter.combos[ci].combination.duration,
                    seismic: s.rafter.combos[ci].combination.kind
                        == wc_actions::CombinationKind::UlsSeismic,
                    n,
                    v: if vl.abs() > vr.abs() { vl } else { vr },
                    m,
                    f_ax: 0.0,
                })
                .collect();
            name = "Petrecerea căpriorilor peste pană";
            let len = (j.overlap.per_row.max(1) as f64 - 1.0) * j.overlap.a1 + 2.0 * j.overlap.a3;
            description = format!(
                "grup de buloane centrat pe pană, preia momentul de pe reazem, V și N; suprapunere ≈ {:.0} mm",
                len
            );
        } else {
            let side = JointMember {
                material: rd.material,
                t: j.splice_side_t,
                h: in_mm(rd.section.h),
            };
            spec = spec_of(
                &j.splice,
                JointType::TimberDouble,
                side,
                Some(rafter_m),
                0.0,
                sc,
                j.seismic,
            );
            let e =
                (j.splice.a3 + (j.splice.per_row.max(1) as f64 - 1.0) * j.splice.a1 / 2.0) / 1000.0;
            cases = at
                .iter()
                .map(|&(ci, n, vl, vr, _)| {
                    // pe pană: reacțiunile intră direct în pană, eclisele preiau doar N
                    let v = if over_purlin { 0.0 } else { (vl + vr) / 2.0 };
                    JointCase {
                        name: s.rafter.combos[ci].combination.name.clone(),
                        duration: s.rafter.combos[ci].combination.duration,
                        seismic: s.rafter.combos[ci].combination.kind
                            == wc_actions::CombinationKind::UlsSeismic,
                        n,
                        v,
                        m: v * e,
                        f_ax: 0.0,
                    }
                })
                .collect();
            if over_purlin {
                name = "Înnădirea căpriorului pe pană (eclise)";
                description =
                    "eclise laterale pe fiecare bucată; reacțiunile intră direct în pană, eclisele transmit forța axială"
                        .into();
            } else {
                name = "Articulația Gerber (eclise)";
                description = format!(
                    "eclise laterale de {:.0} mm; grupul de pe fiecare bucată preia V, N și M = V·e, e = {:.0} mm",
                    j.splice_side_t,
                    e * 1000.0
                );
            }
        }
        let report = check_joint(&spec, &cases);
        out.push(RoofJointResult {
            name: name.into(),
            description,
            spec,
            report,
        });
    }
    if j.rafter_tie.enabled {
        out.extend(rafter_ties(j, s));
    }
    out
}

/// Ancorele de căprior: la cosoroabă și (opțional) la pane, din reacțiunile căpriorului.
fn rafter_ties(j: &RoofJoints, s: &RoofJointSources) -> Vec<RoofJointResult> {
    let t = &j.rafter_tie;
    let g = s.geometry;
    let a = s.rafter;
    let x0 = g.overhang.max(0.0);
    let mut supports = vec![(x0, "cosoroabă", s.wall_plate_design)];
    if t.at_purlins {
        if let Some(px) = g.purlin_x {
            supports.push((x0 + px, "pană intermediară", s.purlin_design));
        }
        if g.ridge_purlin {
            supports.push((x0 + g.half(), "pană de coamă", s.purlin_design));
        }
    }
    let strap = wc_connections::joint::Strap {
        width: t.width,
        t: t.plate_t,
        hole_d: t.hole_d,
        holes_across: if t.width >= 6.0 * t.hole_d { 2 } else { 1 },
        f_u: t.f_u,
    };
    let leg = |m: JointMember, nails: usize| JointSpec {
        joint: JointType::SteelSingle { plate_t: t.plate_t },
        fastener: t.fastener,
        member1: m,
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows: if t.width >= 6.0 * t.hole_d { 2 } else { 1 },
        per_row: nails
            .div_ceil(if t.width >= 6.0 * t.hole_d { 2 } else { 1 })
            .max(1),
        a1: 15.0,
        a2: (t.width / 2.0).max(1.0),
        a3: 20.0,
        service_class: s.rafter_design.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: true,
        strap: Some(strap),
        end_tearing: false,
    };
    let sin = g.slope_deg.to_radians().sin();
    let cos = g.slope_deg.to_radians().cos();
    let per = t.per_rafter.max(1) as f64;
    let mut out = Vec::new();
    for (x, name, design) in supports {
        // ridicarea pe ancoră, pe acțiuni: −reacțiunea verticală a căpriorului
        let up: Vec<JointActionForces> = a
            .action_reactions
            .iter()
            .map(|rs| {
                let fz = rs
                    .iter()
                    .find(|r| (in_m(r.x) - x).abs() < 1e-6)
                    .map(|r| in_kn(r.fz))
                    .unwrap_or(0.0);
                JointActionForces {
                    v: -fz / per,
                    ..Default::default()
                }
            })
            .collect();
        let mut cases = cases_from_actions(&a.actions, &up);
        for c in &mut cases {
            c.v = c.v.max(0.0);
        }
        if cases.iter().all(|c| c.v <= 1e-9) {
            continue;
        }
        let support_m = JointMember {
            material: design.material,
            t: in_mm(design.section.b),
            h: in_mm(design.section.h),
        };
        let rafter_m = member_of(s.rafter_design, in_mm(s.rafter_design.section.b));
        let rafter_cases: Vec<JointCase> = cases
            .iter()
            .map(|c| JointCase {
                n: c.v * sin,
                v: c.v * cos,
                ..c.clone()
            })
            .collect();
        let note = "Ancora preia ridicarea; împingerea orizontală ⊥ cosoroabă iese din planul benzii și se preia prin chertare / reazem. Distanțele dintre găuri sunt ale piesei (ETA); capacitatea declarată de producător are prioritate.";
        for (leg_name, spec, cs) in [
            ("pe căprior", leg(rafter_m, t.nails_rafter), rafter_cases),
            (
                if name == "cosoroabă" {
                    "pe cosoroabă"
                } else {
                    "pe pană"
                },
                leg(support_m, t.nails_support),
                cases.clone(),
            ),
        ] {
            let mut report = check_joint(&spec, &cs);
            report.notes.push(note.into());
            out.push(RoofJointResult {
                name: format!("Ancoră căprior–{name} · {leg_name}"),
                description: format!(
                    "{} · {} cuie Ø{} × {} pe latură · {} pe căprior la fiecare reazem; forța = ridicarea din reacțiunea căpriorului",
                    if t.model.is_empty() { "bandă perforată" } else { t.model.as_str() },
                    spec.rows * spec.per_row,
                    t.fastener.d,
                    t.fastener.length,
                    t.per_rafter.max(1)
                ),
                spec,
                report,
            });
        }
    }
    out
}
