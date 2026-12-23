//! Dimensionarea automată a secțiunilor și rezumatul pentru compararea variantelor.
//!
//! Orice model al aplicației (grindă, șarpantă, fermă, perete, planșeu, structură 3D) se vede aici
//! ca o listă de piese (`Slot`): secțiunea, utilizarea maximă a verificărilor care depind de ea și
//! volumul de lemn. `size_design` alege pentru fiecare piesă cea mai mică secțiune din listele de
//! dimensiuni care rămâne sub prag, rulând calculul complet la fiecare pas (`wc-sizing`).
//!
//! Îmbinările nu se dimensionează: utilizarea lor se raportează separat.

use serde::{Deserialize, Serialize};
use wc_common::units::{in_m, in_mm, in_mm2, mm};
use wc_ec5::MemberDesign;
use wc_materials::MaterialKind;
use wc_sizing::{rectangles, Group, Limits, Rect};

use crate::beam_analysis::{analyze_beam, BeamAnalysisInput};
use crate::floor::{analyze_floor, FloorInput, FloorKind};
use crate::roof::{analyze_purlin_roof, AxialMember, PurlinRoofInput};
use crate::structure3d::{analyze_structure3d, Structure3dInput};
use crate::structure3d_templates::TemplateActions;
use crate::truss::{analyze_truss, TrussInput};
use crate::truss_geometry::Role;
use crate::wall::{analyze_wall, WallFrame, WallInput};

/// Modelul de dimensionat, cu datele complete de calcul (ca la comanda lui de analiză).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", content = "input", rename_all = "snake_case")]
pub enum DesignModel {
    Element(Box<BeamAnalysisInput>),
    Roof(Box<PurlinRoofInput>),
    Truss(Box<TrussInput>),
    Wall(Box<WallInput>),
    Floor(Box<FloorInput>),
    Structure(Box<Structure3dInput>),
}

/// Ce se poate schimba la o piesă.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeMode {
    Free,
    KeepB,
    KeepH,
    Square,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slot {
    pub key: String,
    pub label: String,
    pub material: wc_materials::StrengthClass,
    /// Secțiunea unei piese [mm]
    pub b: f64,
    pub h: f64,
    /// Piese alăturate
    pub pieces: usize,
    /// Utilizarea maximă a verificărilor care depind de secțiunea piesei
    pub utilization: f64,
    /// Volumul de lemn [m³]; `None` = nu se poate estima
    pub volume: Option<f64>,
    /// Modul implicit la dimensionare
    pub mode: SizeMode,
}

/// La ce se referă volumul.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeScope {
    /// Toată structura
    Total,
    /// O bucată (un element, o fermă)
    Piece,
    /// O fâșie de planșeu cu lățimea de 1 m
    Strip,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DesignSummary {
    pub slots: Vec<Slot>,
    /// Utilizarea maximă a modelului, cu tot cu îmbinări
    pub max_utilization: f64,
    /// Utilizarea maximă a pieselor
    pub members_utilization: f64,
    /// Utilizarea maximă a verificărilor care nu țin de o piesă (îmbinări, diafragmă, reguli)
    pub other_utilization: Option<f64>,
    pub volume: Option<f64>,
    pub scope: VolumeScope,
    /// Aria aferentă volumului, în plan [m²] (la pereți, aria fațadei)
    pub area: Option<f64>,
}

/// Dimensiunile disponibile [mm].
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SizeList {
    pub widths: Vec<f64>,
    pub heights: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SlotRule {
    pub key: String,
    pub mode: SizeMode,
    #[serde(default)]
    pub b_min: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SizingOptions {
    /// Pragul de utilizare (0,85 = 85%)
    pub target: f64,
    pub solid: SizeList,
    pub glulam: SizeList,
    /// Regulile pieselor; o piesă fără regulă folosește modul implicit
    #[serde(default)]
    pub rules: Vec<SlotRule>,
    /// Aceeași lățime b la toate piesele care se schimbă (ferme cu plăci pe fețe)
    #[serde(default)]
    pub same_width: bool,
    #[serde(default = "default_ratio")]
    pub ratio_max: f64,
    #[serde(default = "default_runs")]
    pub max_runs: usize,
}

fn default_ratio() -> f64 {
    5.0
}
fn default_runs() -> usize {
    80
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SizingResult {
    pub before: DesignSummary,
    pub after: DesignSummary,
    /// Piesele la care nicio dimensiune din listă nu trece
    pub failed: Vec<String>,
    pub runs: usize,
    /// S-a oprit la limita de rulări: secțiunile pot să nu fie cele mai mici
    pub truncated: bool,
}

struct SlotMut<'a> {
    key: String,
    label: String,
    member: &'a mut MemberDesign,
    pieces: usize,
    mode: SizeMode,
}

/// Modul implicit: pătrat la secțiuni pătrate, neschimbat la piesele culcate (tălpi), altfel liber.
fn auto_mode(m: &MemberDesign) -> SizeMode {
    let (b, h) = (in_mm(m.section.b), in_mm(m.section.h));
    if (b - h).abs() < 1e-6 {
        SizeMode::Square
    } else if b > h {
        SizeMode::Fixed
    } else {
        SizeMode::Free
    }
}

fn slot<'a>(
    key: &str,
    label: &str,
    member: &'a mut MemberDesign,
    mode: Option<SizeMode>,
) -> SlotMut<'a> {
    let mode = mode.unwrap_or_else(|| auto_mode(member));
    SlotMut {
        key: key.into(),
        label: label.into(),
        member,
        pieces: 1,
        mode,
    }
}

/// Utilizările și volumele, în ordinea pieselor.
struct Evaluation {
    util: Vec<f64>,
    volume: Vec<Option<f64>>,
    max: f64,
    other: Option<f64>,
    scope: VolumeScope,
    area: Option<f64>,
}

fn max_of(it: impl IntoIterator<Item = f64>) -> f64 {
    it.into_iter().fold(0.0, f64::max)
}

fn area_m2(m: &MemberDesign) -> f64 {
    in_mm2(m.section.area()) / 1e6
}

/// Popul, cu strivirea tălpii de sub el (depinde de secțiunea popului).
fn post_util(a: &AxialMember) -> f64 {
    a.max_utilization
        .max(a.sill.as_ref().map_or(0.0, |s| s.max_utilization))
}

impl DesignModel {
    /// Piesele modelului, într-o ordine stabilă.
    fn slots(&mut self) -> Vec<SlotMut<'_>> {
        use SizeMode::{Fixed, KeepB};
        match self {
            DesignModel::Element(i) => {
                let mode = i.element.panel.is_some().then_some(Fixed);
                vec![slot("member", "Secțiunea", &mut i.element.member, mode)]
            }
            DesignModel::Roof(i) => {
                let g = i.geometry.clone();
                let panel = i.panel.is_some().then_some(Fixed);
                let purlins = g.purlin_x.is_some() || g.ridge_purlin;
                let on_collar = g.ridge_post_on_collar && g.purlin_x.is_some() && g.ridge_purlin;
                let collars = g.collar && !g.ridge_purlin && g.ridge_hinge;
                let m = &mut i.members;
                let mut v = vec![slot("rafter", "Căpriori", &mut m.rafter, panel)];
                if let Some(o) = i.outline.as_mut() {
                    v.push(slot(
                        "hip",
                        "Căpriori de colț și de dolie",
                        &mut o.hip,
                        None,
                    ));
                } else {
                    if let Some(h) = i.hip.as_mut() {
                        v.push(slot("hip", "Căpriori de colț", &mut h.hip, None));
                    }
                    if let Some(w) = i.valley.as_mut() {
                        v.push(slot("valley", "Căpriori de dolie", &mut w.valley, None));
                    }
                }
                if purlins {
                    v.push(slot("purlin", "Pane", &mut m.purlin, None));
                    v.push(slot("post", "Popi", &mut m.post, None));
                    if g.brace_offset.is_some() {
                        v.push(slot("brace", "Contrafișe", &mut m.brace, None));
                    }
                }
                if collars || on_collar {
                    // b = lățimea totală a scândurilor cleștelui
                    let mode = if panel.is_some() { Fixed } else { KeepB };
                    v.push(slot("collar", "Clești", &mut m.collar, Some(mode)));
                }
                v.push(slot(
                    "wall_plate",
                    "Cosoroabă",
                    &mut m.wall_plate,
                    Some(Fixed),
                ));
                v
            }
            DesignModel::Truss(i) => {
                let used: Vec<Role> = crate::truss_geometry::layout(&i.truss)
                    .map(|l| l.bars.iter().map(|b| b.role).collect())
                    .unwrap_or_default();
                let m = &mut i.members;
                [
                    (
                        Role::TopChord,
                        "top_chord",
                        "Talpa superioară",
                        &mut m.top_chord,
                    ),
                    (
                        Role::BottomChord,
                        "bottom_chord",
                        "Talpa inferioară",
                        &mut m.bottom_chord,
                    ),
                    (Role::Diagonal, "diagonal", "Diagonale", &mut m.diagonal),
                    (Role::Vertical, "vertical", "Montanți", &mut m.vertical),
                    (Role::Collar, "collar", "Clește / tavan", &mut m.collar),
                ]
                .into_iter()
                .filter(|(r, ..)| used.contains(r))
                .map(|(_, k, l, d)| slot(k, l, d, Some(SizeMode::Free)))
                .collect()
            }
            DesignModel::Wall(i) => {
                let double = matches!(i.frame, WallFrame::Double { .. });
                let has_lintel = i.openings.iter().any(|o| o.vierendeel.is_none());
                let mode = Some(if double { Fixed } else { KeepB });
                let m = &mut i.members;
                let mut v = vec![
                    slot("stud", "Montanți", &mut m.stud, mode),
                    slot(
                        "top_plate",
                        "Talpa superioară",
                        &mut m.top_plate,
                        Some(Fixed),
                    ),
                    slot(
                        "bottom_plate",
                        "Talpa inferioară",
                        &mut m.bottom_plate,
                        Some(Fixed),
                    ),
                ];
                if has_lintel {
                    v.push(slot("lintel", "Buiandrugi", &mut m.lintel, mode));
                }
                v
            }
            DesignModel::Floor(i) => {
                let panel = matches!(i.kind, FloorKind::Panel { .. });
                let mode = panel.then_some(Fixed);
                let label = if panel { "Fața de jos" } else { "Dulapi" };
                let mut v = vec![slot("joist", label, &mut i.joist, mode)];
                if let FloorKind::Panel { top, .. } = &mut i.kind {
                    v.push(slot("top", "Fața de sus", top, mode));
                }
                v
            }
            DesignModel::Structure(i) => {
                let used: Vec<bool> = (0..i.sections.len())
                    .map(|k| i.bars.iter().any(|b| b.section == k))
                    .collect();
                i.sections
                    .iter_mut()
                    .enumerate()
                    .filter(|(k, _)| used[*k])
                    .map(|(k, g)| {
                        let pieces = g.pieces.max(1);
                        // la piesele alăturate b e grosimea unei scânduri
                        let mode = (pieces > 1).then_some(KeepB);
                        let mut s = slot(&k.to_string(), &g.name, &mut g.member, mode);
                        s.pieces = pieces;
                        s
                    })
                    .collect()
            }
        }
    }

    fn sections(&mut self) -> Vec<Rect> {
        self.slots()
            .iter()
            .map(|s| Rect::new(in_mm(s.member.section.b), in_mm(s.member.section.h)))
            .collect()
    }

    fn set_sections(&mut self, r: &[Rect]) {
        // tălpile peretelui urmează grosimea montanților (b tălpii = h montantului)
        let follow = match self {
            DesignModel::Wall(i) => {
                let h = i.members.stud.section.h;
                [
                    i.members.top_plate.section.b == h,
                    i.members.bottom_plate.section.b == h,
                ]
            }
            _ => [false; 2],
        };
        for (s, r) in self.slots().into_iter().zip(r) {
            s.member.section.b = mm(r.b);
            s.member.section.h = mm(r.h);
        }
        if let DesignModel::Wall(i) = self {
            let h = i.members.stud.section.h;
            if follow[0] {
                i.members.top_plate.section.b = h;
            }
            if follow[1] {
                i.members.bottom_plate.section.b = h;
            }
        }
    }

    fn evaluate(&mut self) -> Result<Evaluation, String> {
        let keys: Vec<String> = self.slots().into_iter().map(|s| s.key).collect();
        match self {
            DesignModel::Element(i) => {
                let r = analyze_beam(i).map_err(|e| e.to_string())?;
                let len: f64 = r.parts.iter().map(|p| in_m(p.length)).sum();
                let proj: f64 = r.parts.iter().map(|p| in_m(p.projected)).sum();
                Ok(Evaluation {
                    util: vec![r.max_utilization],
                    volume: vec![i
                        .element
                        .panel
                        .is_none()
                        .then(|| len * area_m2(&i.element.member))],
                    max: r.max_utilization,
                    other: None,
                    scope: VolumeScope::Piece,
                    area: i.element.tributary_width.map(|w| in_m(w) * proj),
                })
            }
            DesignModel::Roof(i) => evaluate_roof(i, &keys),
            DesignModel::Truss(i) => {
                let r = analyze_truss(i).map_err(|e| e.to_string())?;
                let role = |k: &str| match k {
                    "top_chord" => Role::TopChord,
                    "bottom_chord" => Role::BottomChord,
                    "diagonal" => Role::Diagonal,
                    "vertical" => Role::Vertical,
                    _ => Role::Collar,
                };
                let util = keys
                    .iter()
                    .map(|k| {
                        let bars = max_of(
                            r.bars
                                .iter()
                                .filter(|b| b.role == role(k))
                                .map(|b| b.max_utilization),
                        );
                        // săgeata fermei ține mai ales de tălpi
                        if k.ends_with("_chord") {
                            bars.max(r.sls.max_utilization)
                        } else {
                            bars
                        }
                    })
                    .collect();
                let volume = keys
                    .iter()
                    .map(|k| {
                        let l: f64 = r
                            .bars
                            .iter()
                            .filter(|b| b.role == role(k))
                            .map(|b| b.length)
                            .sum();
                        Some(l * area_m2(i.members.of(role(k))))
                    })
                    .collect();
                Ok(Evaluation {
                    util,
                    volume,
                    max: r.max_utilization,
                    other: (!r.joints.is_empty())
                        .then(|| max_of(r.joints.iter().map(|j| j.utilization))),
                    scope: VolumeScope::Piece,
                    area: Some(i.spacing * (r.layout.span + 2.0 * r.layout.overhang)),
                })
            }
            DesignModel::Wall(i) => evaluate_wall(i, &keys),
            DesignModel::Floor(i) => {
                let r = analyze_floor(i).map_err(|e| e.to_string())?;
                let vib = max_of(
                    r.vibration
                        .iter()
                        .flat_map(|v| v.checks.iter().map(|c| c.utilization)),
                );
                let span: f64 = i.spans.iter().sum();
                let mut util = vec![0.0; keys.len()];
                for (k, g) in r.groups.iter().enumerate() {
                    // grupele: fața de jos, fața de sus (panou), grinda de sub perete
                    let s = if k == 1 && keys.len() > 1 { 1 } else { 0 };
                    util[s] = f64::max(util[s], g.analysis.max_utilization);
                }
                util[0] = util[0].max(vib);
                let per_m = |m: &MemberDesign, n: usize| {
                    Some(area_m2(m) * n as f64 * span / i.spacing.max(0.05))
                };
                let volume = match &i.kind {
                    FloorKind::Joists => vec![per_m(&i.joist, 1)],
                    FloorKind::Panel { top, per_face, .. } => {
                        vec![per_m(&i.joist, *per_face), per_m(top, *per_face)]
                    }
                };
                Ok(Evaluation {
                    util,
                    volume,
                    max: r.max_utilization,
                    other: None,
                    scope: VolumeScope::Strip,
                    area: Some(span),
                })
            }
            DesignModel::Structure(i) => {
                let i: &Structure3dInput = i;
                let r = analyze_structure3d(i).map_err(|e| e.to_string())?;
                // barele se verifică între noduri; aici se adaugă verificarea pe elementul întreg
                let whole = crate::structure3d_system::element_utilizations(i, &r);
                let ids: Vec<usize> = keys.iter().filter_map(|k| k.parse().ok()).collect();
                let of = |k: usize| (0..i.bars.len()).filter(move |&b| i.bars[b].section == k);
                let util_of = |b: usize| {
                    let c = &r.bars[b];
                    c.max_utilization.max(c.sls_utilization).max(whole[b])
                };
                let area: f64 = r
                    .surfaces
                    .iter()
                    .map(|s| s.area * s.slope_deg.to_radians().cos())
                    .sum();
                Ok(Evaluation {
                    util: ids.iter().map(|&k| max_of(of(k).map(util_of))).collect(),
                    volume: ids
                        .iter()
                        .map(|&k| {
                            let l: f64 = of(k).map(|b| r.bars[b].length).sum();
                            Some(l * in_mm2(i.sections[k].design().section.area()) / 1e6)
                        })
                        .collect(),
                    max: max_of((0..i.bars.len()).map(util_of)),
                    other: None,
                    scope: VolumeScope::Total,
                    area: (area > 0.0).then_some(area),
                })
            }
        }
    }
}

fn evaluate_roof(i: &PurlinRoofInput, keys: &[String]) -> Result<Evaluation, String> {
    let r = analyze_purlin_roof(i).map_err(|e| e.to_string())?;
    let mut rafter = r.rafter.max_utilization;
    let (mut hip, mut valley, mut purlin, mut post, mut brace, mut collar) =
        (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let up = |x: &mut f64, v: f64| *x = x.max(v);
    r.rafter_right
        .iter()
        .for_each(|a| up(&mut rafter, a.max_utilization));
    let end_purlin = r.hip.iter().filter_map(|h| h.end_purlin.as_ref());
    for p in r.purlins.iter().chain(end_purlin) {
        up(&mut purlin, p.analysis.max_utilization);
        p.posts.iter().for_each(|a| up(&mut post, post_util(a)));
        p.braces
            .iter()
            .for_each(|a| up(&mut brace, a.max_utilization));
    }
    for c in r.collar.iter().chain(&r.collar2) {
        up(&mut collar, c.max_utilization);
    }
    if let Some(c) = &r.ridge_collar {
        up(&mut collar, c.member.max_utilization);
        up(&mut rafter, c.rafter.max_utilization);
    }
    if let Some(h) = &r.hip {
        up(&mut hip, h.hip.max_utilization);
        up(&mut rafter, h.end_rafter.max_utilization);
        // ciungii au secțiunea căpriorilor
        h.jack
            .iter()
            .for_each(|j| up(&mut rafter, j.max_utilization));
        up(&mut post, post_util(&h.ridge_end_post));
        h.purlin_corner_post
            .iter()
            .for_each(|a| up(&mut post, post_util(a)));
    }
    if let Some(v) = &r.valley {
        up(&mut valley, v.valley.max_utilization);
        v.jack
            .iter()
            .for_each(|j| up(&mut rafter, j.max_utilization));
        up(&mut post, post_util(&v.top_post));
        for a in v.purlin_corner_post.iter().chain(&v.bottom_post) {
            up(&mut post, post_util(a));
        }
    }
    for c in r.generated.iter().flat_map(|g| &g.checks) {
        up(&mut hip, c.analysis.max_utilization);
        c.jack
            .iter()
            .for_each(|j| up(&mut rafter, j.max_utilization));
        up(&mut post, post_util(&c.top_post));
        for a in c.purlin_corner_post.iter().chain(&c.bottom_post) {
            up(&mut post, post_util(a));
        }
    }
    let plate = max_of(r.wall_plates.iter().map(|p| p.max_utilization));
    let other = max_of(
        r.joints
            .iter()
            .map(|j| j.report.max_utilization)
            .chain(r.collar_wall.iter().map(|c| c.max_utilization)),
    );
    let util = keys
        .iter()
        .map(|k| match k.as_str() {
            "rafter" => rafter,
            "hip" => hip,
            "valley" => valley,
            "purlin" => purlin,
            "post" => post,
            "brace" => brace,
            "collar" => collar,
            _ => plate,
        })
        .collect();

    // volumul din modelul spațial al șarpantei (piesele pe axe); nu există la panouri
    let model = crate::structure3d_roof::from_purlin_roof(i, &TemplateActions::default()).ok();
    let special = i.outline.is_some() || i.hip.is_some() || i.valley.is_some();
    let volume = keys
        .iter()
        .map(|k| {
            let m = model.as_ref()?;
            if k == "wall_plate" {
                // la acoperișurile cu colțuri lungimea cosoroabelor nu e în rezultat
                let l: f64 = r.wall_plates.iter().map(|p| p.length).sum();
                return (!special).then_some(
                    l * if r.wall_plates.len() == 1 { 2.0 } else { 1.0 }
                        * area_m2(&i.members.wall_plate),
                );
            }
            let group = match k.as_str() {
                "rafter" => "Căpriori",
                "hip" | "valley" => "Căpriori de colț și dolii",
                "purlin" if special => "Coame și pane",
                "purlin" => "Pane",
                "post" => "Popi",
                "brace" => "Contrafișe",
                _ => "Clești",
            };
            let (gi, g) = m
                .sections
                .iter()
                .enumerate()
                .find(|(_, s)| s.name == group)?;
            let l: f64 = m
                .bars
                .iter()
                .filter(|b| b.section == gi)
                .map(|b| {
                    let (p, q) = (&m.nodes[b.i], &m.nodes[b.j]);
                    ((q.x - p.x).powi(2) + (q.y - p.y).powi(2) + (q.z - p.z).powi(2)).sqrt()
                })
                .sum();
            Some(l * area_m2(&g.member))
        })
        .collect();
    let g = &i.geometry;
    let area = match (&i.outline, &r.generated) {
        (Some(_), Some(gen)) => Some(gen.roof.area_plan),
        _ if i.valley.is_some() => None,
        _ => Some(g.span * i.hip.as_ref().map_or(r.layout.purlin_length, |h| h.length)),
    };
    Ok(Evaluation {
        util,
        volume,
        max: r.max_utilization,
        other: Some(other),
        scope: VolumeScope::Total,
        area,
    })
}

fn evaluate_wall(i: &WallInput, keys: &[String]) -> Result<Evaluation, String> {
    let r = analyze_wall(i).map_err(|e| e.to_string())?;
    let (mut stud, mut top, mut bottom, mut other) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for m in &r.members {
        let u = m.max_utilization;
        if m.name.starts_with("Montan") {
            stud = stud.max(u);
        } else if m.name.starts_with("Talpă superioară") {
            top = top.max(u);
        } else if m.name.starts_with("Talpă inferioară") {
            bottom = bottom.max(u);
        } else {
            other = other.max(u);
        }
    }
    // strivirea tălpilor depinde de aria montantului
    stud = stud.max(max_of(r.bearings.iter().map(|b| b.result.max_utilization)));
    let lintel = max_of(r.lintels.iter().map(|l| l.max_utilization));
    other = other
        .max(max_of(r.joints.iter().map(|j| j.report.max_utilization)))
        .max(max_of(r.rules.iter().map(|c| c.utilization)))
        .max(max_of(r.racking.iter().map(|x| x.max_utilization)))
        .max(max_of(r.bracing.iter().map(|x| x.max_utilization)))
        .max(max_of(
            r.vierendeels.iter().map(|v| v.result.max_utilization),
        ));

    // cantitățile: montanții la interax fără cei din goluri, plus cei de lângă goluri
    let (per_pos, faces) = match i.frame {
        WallFrame::Single => (1.0, 1.0),
        WallFrame::Double { studs_per_face, .. } => (2.0 * studs_per_face.max(1) as f64, 2.0),
    };
    let xs: Vec<f64> = match &i.studs {
        Some(v) => v.clone(),
        None => {
            let n = (i.length / i.stud_spacing.max(0.05) - 1e-6).ceil().max(1.0) as usize;
            (0..=n)
                .map(|k| (k as f64 * i.stud_spacing).min(i.length))
                .collect()
        }
    };
    let full = xs
        .iter()
        .filter(|x| {
            !i.openings
                .iter()
                .any(|o| **x > o.x + 1e-6 && **x < o.x + o.width - 1e-6)
        })
        .count() as f64
        + 2.0 * (i.end_studs.max(1) - 1) as f64 / per_pos * faces;
    let mut stud_len = full * per_pos * i.height;
    let mut lintel_len = 0.0;
    for o in &i.openings {
        stud_len += 2.0
            * faces
            * (o.king_studs.max(1) as f64 * i.height + o.jack_studs.max(1) as f64 * o.height);
        if o.vierendeel.is_none() {
            lintel_len += faces
                * (o.width + 2.0 * o.jack_studs.max(1) as f64 * in_m(i.members.stud.section.b));
        }
    }
    let mut util = Vec::new();
    let mut volume = Vec::new();
    for k in keys {
        let (u, l, m) = match k.as_str() {
            "stud" => (stud, stud_len, &i.members.stud),
            "top_plate" => (
                top,
                i.length * faces * i.top_plate_layers.clamp(1, 3) as f64,
                &i.members.top_plate,
            ),
            "bottom_plate" => (bottom, i.length * faces, &i.members.bottom_plate),
            _ => (lintel, lintel_len, &i.members.lintel),
        };
        util.push(u);
        volume.push(Some(l * area_m2(m)));
    }
    Ok(Evaluation {
        util,
        volume,
        max: r.max_utilization,
        other: Some(other),
        scope: VolumeScope::Total,
        area: Some(i.length * i.height),
    })
}

/// Rezumatul modelului: piesele cu utilizarea și volumul lor.
pub fn summarize(model: &DesignModel) -> Result<DesignSummary, String> {
    let mut m = model.clone();
    let e = m.evaluate()?;
    let slots: Vec<Slot> = m
        .slots()
        .into_iter()
        .zip(e.util.iter().zip(&e.volume))
        .map(|(s, (u, v))| Slot {
            key: s.key,
            label: s.label,
            material: s.member.material,
            b: in_mm(s.member.section.b),
            h: in_mm(s.member.section.h),
            pieces: s.pieces,
            utilization: *u,
            volume: *v,
            mode: s.mode,
        })
        .collect();
    let known: Vec<f64> = e.volume.iter().filter_map(|v| *v).collect();
    Ok(DesignSummary {
        members_utilization: max_of(slots.iter().map(|s| s.utilization)),
        max_utilization: e.max,
        other_utilization: e.other,
        volume: (!known.is_empty()).then(|| known.iter().sum()),
        scope: e.scope,
        area: e.area,
        slots,
    })
}

fn candidates(s: &Slot, o: &SizingOptions, width: Option<f64>) -> Vec<Rect> {
    let list = match s.material.kind() {
        MaterialKind::Solid => &o.solid,
        MaterialKind::Glulam => &o.glulam,
    };
    let rule = o.rules.iter().find(|r| r.key == s.key);
    let mode = rule.map_or(s.mode, |r| r.mode);
    let b_min = rule.and_then(|r| r.b_min).unwrap_or(0.0);
    let lim = Limits {
        b_min,
        ratio_max: o.ratio_max.max(1.0),
    };
    let positive = |v: &[f64]| -> Vec<f64> { v.iter().copied().filter(|x| *x > 0.0).collect() };
    let heights = positive(&list.heights);
    let widths = positive(&list.widths);
    match (mode, width) {
        (SizeMode::Fixed, _) => vec![],
        // lățimea comună (toate piesele din planul fermei)
        (_, Some(b)) if b < b_min => vec![],
        (SizeMode::Square, Some(b)) => vec![Rect::new(b, b)],
        (_, Some(b)) => rectangles(&[b], &heights, lim),
        (SizeMode::Free, _) => rectangles(&widths, &heights, lim),
        // b dat de utilizator: și sub raportul maxim, dacă piesa e deja mai zveltă sau culcată
        (SizeMode::KeepB, _) => heights
            .iter()
            .filter(|h| (**h >= s.b || s.h < s.b) && **h <= (s.b * lim.ratio_max).max(s.h))
            .map(|h| Rect::new(s.b, *h))
            .collect(),
        (SizeMode::KeepH, _) => widths
            .iter()
            .filter(|b| **b >= b_min && (**b <= s.h || s.b > s.h))
            .filter(|b| s.h <= **b * lim.ratio_max || **b >= s.b)
            .map(|b| Rect::new(*b, s.h))
            .collect(),
        (SizeMode::Square, _) => {
            let mut v: Vec<f64> = widths.iter().chain(&heights).copied().collect();
            v.sort_by(f64::total_cmp);
            v.dedup();
            v.into_iter()
                .filter(|b| *b >= b_min)
                .map(|b| Rect::new(b, b))
                .collect()
        }
    }
}

/// Alege secțiunile. Întoarce modelul de dinainte și cel de după (secțiunile sunt în `after.slots`).
pub fn size_design(model: &DesignModel, o: &SizingOptions) -> Result<SizingResult, String> {
    if !(o.target > 0.05 && o.target <= 1.0) {
        return Err("pragul de utilizare trebuie să fie între 5% și 100%".into());
    }
    let before = summarize(model)?;
    let mut m = model.clone();
    let current = m.sections();
    let widths: Vec<Option<f64>> = if o.same_width {
        let kind = before
            .slots
            .first()
            .map_or(MaterialKind::Solid, |s| s.material.kind());
        let list = match kind {
            MaterialKind::Solid => &o.solid,
            MaterialKind::Glulam => &o.glulam,
        };
        list.widths.iter().copied().map(Some).collect()
    } else {
        vec![None]
    };
    let mut best: Option<SizingResult> = None;
    let mut runs = 0;
    for w in widths {
        let groups: Vec<Group> = before
            .slots
            .iter()
            .zip(&current)
            .map(|(s, c)| Group {
                current: *c,
                candidates: candidates(s, o, w),
            })
            .collect();
        // o piesă liberă fără nicio variantă la lățimea aceasta: lățimea nu se potrivește
        let blocked = |s: &Slot, g: &Group| {
            g.candidates.is_empty()
                && o.rules
                    .iter()
                    .find(|r| r.key == s.key)
                    .map_or(s.mode, |r| r.mode)
                    != SizeMode::Fixed
        };
        let missing: Vec<&Slot> = before
            .slots
            .iter()
            .zip(&groups)
            .filter(|(s, g)| blocked(s, g))
            .map(|(s, _)| s)
            .collect();
        if !missing.is_empty() {
            if w.is_some() {
                continue;
            }
            return Err(format!(
                "nicio dimensiune din listă nu se potrivește la: {}",
                missing
                    .iter()
                    .map(|s| s.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let mut work = model.clone();
        let out = wc_sizing::size(&groups, o.target, o.max_runs.max(2), |cfg| {
            work.set_sections(cfg);
            work.evaluate().map(|e| e.util)
        })?;
        runs += out.runs;
        work = model.clone();
        work.set_sections(&out.sections);
        let r = SizingResult {
            before: before.clone(),
            after: summarize(&work)?,
            failed: out
                .failed
                .iter()
                .map(|&k| before.slots[k].label.clone())
                .collect(),
            runs: 0,
            truncated: out.truncated,
        };
        let rank = |r: &SizingResult| (r.failed.len(), r.after.volume.unwrap_or(f64::MAX));
        if best.as_ref().is_none_or(|b| rank(&r) < rank(b)) {
            best = Some(r);
        }
    }
    let mut r = best.ok_or("nicio lățime din listă nu se potrivește la toate piesele")?;
    r.runs = runs;
    Ok(r)
}

#[cfg(test)]
mod tests;
