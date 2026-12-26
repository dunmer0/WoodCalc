//! Noduri cu mai multe piese (vezi crate-ul `wc-nodes`): eforturi caracteristice pe acțiuni,
//! combinate după CR 0, sau ipoteze de calcul date direct.

use crate::joints::critical::{critical_cases, keep_worst};
use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
pub use wc_nodes::NodeCase;
use wc_nodes::{check_node, MemberForces, NodeReport, NodeSpec};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeAnalysisInput {
    pub spec: NodeSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// `forces[acțiune][piesă]`, valori caracteristice (kN, kNm)
    #[serde(default)]
    pub forces: Vec<Vec<MemberForces>>,
    /// Ipoteze de calcul date direct (se adaugă la cele din combinații)
    #[serde(default)]
    pub direct: Vec<NodeCase>,
    /// Eforturile altor noduri cu aceeași alcătuire, pe aceleași acțiuni: se combină separat
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ForceSet<MemberForces>>,
}

/// Eforturile unui nod identic: `forces[acțiune][piesă]`, cu numele lui în fața ipotezelor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForceSet<F> {
    pub name: String,
    pub forces: Vec<Vec<F>>,
}

/// Ipotezele nodurilor identice: combinațiile fiecăruia, cu numele nodului în față.
fn other_cases<F, C>(
    others: &[ForceSet<F>],
    combine: impl Fn(&[Vec<F>]) -> Vec<C>,
    name: impl Fn(&mut C) -> &mut String,
) -> Vec<C> {
    others
        .iter()
        .flat_map(|o| {
            combine(&o.forces).into_iter().map(|mut c| {
                let n = name(&mut c);
                *n = format!("{} · {n}", o.name);
                c
            })
        })
        .collect()
}

/// Ipotezele de calcul din combinațiile SLU CR 0.
pub fn node_cases_from_actions(
    actions: &[Action],
    forces: &[Vec<MemberForces>],
    members: usize,
) -> Vec<NodeCase> {
    combinations::uls(actions)
        .into_iter()
        .map(|c| {
            let mut out = vec![MemberForces::default(); members];
            for (f, per) in c.factors.iter().zip(forces) {
                for (o, e) in out.iter_mut().zip(per) {
                    o.n += f * e.n;
                    o.v += f * e.v;
                    o.m += f * e.m;
                    o.p += f * e.p;
                }
            }
            NodeCase {
                name: c.name,
                duration: c.duration,
                forces: out,
            }
        })
        .collect()
}

pub fn analyze_node(inp: &NodeAnalysisInput) -> NodeReport {
    let mut r = check_node(&inp.spec, &all_cases(inp));
    keep_worst(&mut r.cases, &mut r.governing, &mut r.notes, |c| {
        if c.mechanism {
            f64::INFINITY
        } else {
            c.utilization
        }
    });
    r
}

/// Doar ipotezele care pot hotărî dimensionarea nodului, ca ipoteze directe.
pub fn critical_node_cases(inp: &NodeAnalysisInput) -> Vec<NodeCase> {
    let cases = all_cases(inp);
    let efforts: Vec<_> = cases
        .iter()
        .map(|c| {
            let row = c.forces.iter().flat_map(|f| [f.n, f.v, f.m, f.p]);
            (c.duration, row.collect())
        })
        .collect();
    let keep = critical_cases(&efforts);
    keep.into_iter().map(|k| cases[k].clone()).collect()
}

fn all_cases(inp: &NodeAnalysisInput) -> Vec<NodeCase> {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases = if n > 0 {
        node_cases_from_actions(&inp.actions[..n], &inp.forces[..n], inp.spec.members.len())
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    cases.extend(other_cases(
        &inp.others,
        |f| node_cases_from_actions(&inp.actions, f, inp.spec.members.len()),
        |c| &mut c.name,
    ));
    cases
}

// ---------------------------------------------------------------------------------------------
// Noduri preluate din modele (ferme, șarpante)
// ---------------------------------------------------------------------------------------------

use wc_common::units::in_mm;
use wc_connections::{Fastener, FastenerKind};
use wc_ec5::MemberDesign;
use wc_nodes::{FastenerGroup, Link, NodeMember, NodePlate, PlatePosition};
use wc_truss::Role;

use crate::joints::TrussNodeKind;
use crate::roof::{analyze_purlin_roof, PurlinRoofInput};
use crate::truss::{analyze_truss, TrussInput};

/// Un nod din model care poate fi detaliat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeCandidate {
    pub id: String,
    pub label: String,
    /// Papuc metalic (vezi [`shoe_from_model`]), nu nod cu mai multe piese
    #[serde(default)]
    pub shoe: bool,
}

/// Nodul generat: numele propus, datele și acțiunile (cele ale modelului, cu zăpada și vântul
/// generate automat), în ordinea din `input.forces`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeFromModel {
    pub name: String,
    pub input: NodeAnalysisInput,
    pub notes: Vec<String>,
}

/// Modelul din care se iau nodurile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "input", rename_all = "snake_case")]
pub enum ModelSource {
    Truss(Box<TrussInput>),
    Roof(Box<PurlinRoofInput>),
}

pub(crate) fn member(
    name: &str,
    d: &MemberDesign,
    angle: f64,
    b_override: Option<f64>,
) -> NodeMember {
    NodeMember {
        name: name.into(),
        material: d.material,
        b: b_override.unwrap_or_else(|| in_mm(d.section.b)),
        h: in_mm(d.section.h),
        angle_deg: angle,
        continuous: false,
        end: 0.0,
        group: None,
        extra_groups: vec![],
        end_cut_deg: 0.0,
        pieces: 1,
        gap: 0.0,
    }
}

pub(crate) fn bolt_group(
    f: Fastener,
    rows: usize,
    per: usize,
    a1: f64,
    a2: f64,
    a3: f64,
    link: Link,
) -> FastenerGroup {
    FastenerGroup {
        fastener: f,
        link,
        rows,
        per_row: per,
        a1,
        a2,
        a3,
        offset: 0.0,
        plate_position: None,
        points: vec![],
    }
}

fn ang_diff(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Distanța de la nod la capătul fiecărei piese care se termină în nod, ca să nu intre în piesele
/// continue și în reazem [mm, rotunjit la 10]. Între ele, piesele care se termină în nod se
/// consideră tăiate după cum se întâlnesc (nu se depărtează), ca grupurile să rămână lângă nod.
pub(crate) fn clear_ends(members: &mut [NodeMember], bearing: usize) {
    let snapshot: Vec<NodeMember> = members.to_vec();
    for (i, m) in members.iter_mut().enumerate() {
        if m.continuous || i == bearing {
            continue;
        }
        let mut end: f64 = 0.0;
        for (j, o) in snapshot.iter().enumerate() {
            if j == i || !(o.continuous || j == bearing) {
                continue;
            }
            let th = ang_diff(m.angle_deg, o.angle_deg).to_radians();
            let s = th.sin().abs().max(0.15);
            end = end.max((o.h / 2.0 + m.h / 2.0 * th.cos().abs()) / s);
        }
        m.end = ((end.min(3000.0) + 5.0) / 10.0).ceil() * 10.0;
    }
}

/// Nodurile fermei care leagă cel puțin două bare.
pub fn truss_node_candidates(inp: &TrussInput) -> Result<Vec<NodeCandidate>, String> {
    let an = analyze_truss(inp).map_err(|e| format!("{e:?}"))?;
    let l = &an.layout;
    Ok((0..l.nodes.len())
        .filter_map(|n| {
            let bars: Vec<&str> = l
                .bars
                .iter()
                .filter(|b| b.i == n || b.j == n)
                .map(|b| b.name.as_str())
                .collect();
            (bars.len() >= 2).then(|| NodeCandidate {
                id: format!("truss:{n}"),
                shoe: false,
                label: format!(
                    "Nodul {} ({:.2}; {:.2} m): {}",
                    n + 1,
                    l.nodes[n][0],
                    l.nodes[n][1],
                    bars.join(", ")
                ),
            })
        })
        .collect())
}

/// Nodul `n` al fermei: barele care se întâlnesc, cu secțiunile, unghiurile, grupurile de tije
/// dimensionate de fermă și eforturile axiale pe acțiuni.
pub fn node_from_truss(inp: &TrussInput, n: usize) -> Result<NodeFromModel, String> {
    let an = analyze_truss(inp).map_err(|e| format!("{e:?}"))?;
    let l = &an.layout;
    if n >= l.nodes.len() {
        return Err(format!("nodul {} nu există", n + 1));
    }
    let p0 = l.nodes[n];
    let tj = &inp.joints;
    let sc = inp.members.top_chord.service_class;
    let mut notes = Vec::new();

    // barele din nod: (bară, unghi spre celălalt capăt)
    let bars: Vec<(usize, f64)> = l
        .bars
        .iter()
        .enumerate()
        .filter(|(_, b)| b.i == n || b.j == n)
        .map(|(bi, b)| {
            let o = l.nodes[if b.i == n { b.j } else { b.i }];
            (bi, (o[1] - p0[1]).atan2(o[0] - p0[0]).to_degrees())
        })
        .collect();
    if bars.len() < 2 {
        return Err("nodul are o singură bară".into());
    }

    // tălpile care trec drept prin nod devin o piesă continuă
    let mut used = vec![false; bars.len()];
    let mut members: Vec<NodeMember> = Vec::new();
    let mut member_bars: Vec<Vec<usize>> = Vec::new();
    for a in 0..bars.len() {
        if used[a] {
            continue;
        }
        let (ba, ang_a) = bars[a];
        let role = l.bars[ba].role;
        let chord = matches!(role, Role::TopChord | Role::BottomChord);
        let partner = (a + 1..bars.len()).find(|&c| {
            !used[c]
                && chord
                && inp.continuous_chords
                && l.bars[bars[c].0].role == role
                && (ang_diff(ang_a, bars[c].1) - 180.0).abs() < 1.0
        });
        let d = inp.members.of(role);
        used[a] = true;
        match partner {
            Some(c) => {
                used[c] = true;
                let name = if role == Role::BottomChord {
                    "Talpa inferioară"
                } else {
                    "Talpa superioară"
                };
                let mut m = member(name, d, ang_a, None);
                m.continuous = true;
                members.push(m);
                member_bars.push(vec![ba, bars[c].0]);
            }
            None => {
                members.push(member(&l.bars[ba].name, d, ang_a, None));
                member_bars.push(vec![ba]);
            }
        }
    }
    // reazemul: pe un nod de reazem, talpa inferioară (reacțiunea intră prin ea); altfel piesa
    // continuă (de preferat talpa inferioară), apoi talpa inferioară, apoi efortul cel mai mare
    let role_of = |mi: usize| l.bars[member_bars[mi][0]].role;
    let on_support = l.supports.iter().any(|s| s.node == n);
    let bottom = (0..members.len()).find(|&i| role_of(i) == Role::BottomChord);
    let bearing = if on_support { bottom } else { None }
        .or_else(|| {
            (0..members.len())
                .filter(|&i| members[i].continuous)
                .max_by_key(|&i| (role_of(i) == Role::BottomChord) as u8)
        })
        .or(bottom)
        .unwrap_or_else(|| {
            (0..members.len())
                .max_by(|&a, &b| {
                    let f = |i: usize| {
                        let r = &an.bars[member_bars[i][0]];
                        r.n_max.abs().max(r.n_min.abs())
                    };
                    f(a).total_cmp(&f(b))
                })
                .unwrap_or(0)
        });
    if on_support {
        notes.push(
            "Nodul e pe reazem: reacțiunea reazemului intră în piesa-reazem (talpa inferioară)."
                .into(),
        );
    }

    // placa și tijele
    let (position, plate_t) = match tj.node {
        TrussNodeKind::NailedPlates { plate_t } => (PlatePosition::BothFacesSingle, plate_t),
        TrussNodeKind::BoltedPlates { plate_t } => (PlatePosition::OuterBoth, plate_t),
    };
    let f = tj.fastener;
    let nail = f.kind.is_nail() || f.kind == FastenerKind::Screw;
    for (mi, m) in members.iter_mut().enumerate() {
        let g = if m.continuous {
            an.joints.iter().find(|g| g.node == n && g.bar.is_none())
        } else {
            an.joints
                .iter()
                .find(|g| g.node == n && g.bar == Some(member_bars[mi][0]))
        };
        let (rows, per, a1, a2, a3) = match g {
            Some(g) => (g.rows, g.per_row, g.a1, g.a2, g.a3),
            None if nail => (
                ((m.h - 40.0) / (5.0 * f.d)).floor().max(1.0) as usize,
                4,
                10.0 * f.d,
                5.0 * f.d,
                15.0 * f.d,
            ),
            None => (
                if m.h >= 140.0 { 2 } else { 1 },
                2,
                7.0 * f.d,
                4.0 * f.d,
                7.0 * f.d.max(80.0 / 7.0),
            ),
        };
        let a3 = if m.continuous { 0.0 } else { a3 };
        m.group = Some(bolt_group(f, rows, per, a1, a2, a3, Link::Plate));
    }
    if an.joints.is_empty() {
        notes.push(
            "Ferma nu are îmbinările calculate: grupurile de tije sunt propuse, verifică-le."
                .into(),
        );
    }
    clear_ends(&mut members, bearing);

    // eforturile pe acțiuni: N la mijlocul barei (pozitiv = întindere)
    let na = an.actions.len();
    let forces: Vec<Vec<MemberForces>> = (0..na)
        .map(|a| {
            members
                .iter()
                .enumerate()
                .map(|(mi, _)| {
                    let n_of = |b: usize| an.bars[b].n_per_action.get(a).copied().unwrap_or(0.0);
                    let bs = &member_bars[mi];
                    let n = match (mi == bearing, bs.as_slice()) {
                        (true, _) => 0.0,
                        // talpă continuă: cele două bare trag fiecare pe direcția ei (opuse)
                        (false, [b0, b1]) => n_of(*b0) - n_of(*b1),
                        (false, [b0, ..]) => n_of(*b0),
                        _ => 0.0,
                    };
                    MemberForces {
                        n,
                        ..Default::default()
                    }
                })
                .collect()
        })
        .collect();
    notes.push(
        "Eforturile sunt cele axiale de la mijlocul barelor, pe acțiuni; momentele din tălpile continue rămân în talpă. Capetele barelor sunt estimate (să nu intre în reazem); corectează-le după detaliul real, pentru că depărtarea grupurilor de nod dă excentricități."
            .into(),
    );

    Ok(NodeFromModel {
        name: format!("{} · nodul {}", inp.name, n + 1),
        input: NodeAnalysisInput {
            spec: NodeSpec {
                members,
                plate: Some(NodePlate {
                    position,
                    t: plate_t,
                    f_y: 235.0,
                    f_u: 360.0,
                    outline: vec![],
                    margin: 0.0,
                    fe: true,
                    mesh: 0.0,
                    perforated: None,
                }),
                bearing,
                service_class: sc,
                plastic: true,
                slip_limit: 10.0,
                rest: None,
            },
            actions: an.actions.clone(),
            forces,
            direct: vec![],
            others: vec![],
        },
        notes,
    })
}

/// Nodurile de șarpantă care pot fi detaliate: căprior–clește, vârful și baza contrafișelor.
pub fn roof_node_candidates(inp: &PurlinRoofInput) -> Result<Vec<NodeCandidate>, String> {
    let an = analyze_purlin_roof(inp).map_err(|e| format!("{e:?}"))?;
    let mut out = Vec::new();
    if an.collar.is_some() {
        out.push(NodeCandidate {
            id: "roof:collar".into(),
            label: "Căprior – clești".into(),
            shoe: false,
        });
    }
    for (p, pr) in an.purlins.iter().enumerate() {
        for (k, b) in pr.braces.iter().enumerate() {
            out.push(NodeCandidate {
                id: format!("roof:brace_top:{p}:{k}"),
                label: format!("{}: vârful, pe pană", b.name),
                shoe: false,
            });
            out.push(NodeCandidate {
                id: format!("roof:brace_base:{p}:{k}"),
                label: format!("{}: baza, pe pop", b.name),
                shoe: false,
            });
        }
        for (i, post) in pr.posts.iter().enumerate() {
            out.push(NodeCandidate {
                id: format!("roof:post_base:{p}:{i}"),
                label: format!("{}: papuc metalic la bază", post.name),
                shoe: true,
            });
        }
    }
    Ok(out)
}

fn default_timber_bolts(link: Link) -> FastenerGroup {
    bolt_group(Fastener::bolt(12.0, 400.0), 1, 2, 84.0, 48.0, 84.0, link)
}

/// Nodul de șarpantă cu identificatorul dat (vezi [`roof_node_candidates`]).
pub fn node_from_roof(inp: &PurlinRoofInput, id: &str) -> Result<NodeFromModel, String> {
    let an = analyze_purlin_roof(inp).map_err(|e| format!("{e:?}"))?;
    let actions = an.rafter.actions.clone();
    let na = actions.len();
    let mm = &inp.members;
    let sc = mm.rafter.service_class;
    let parts: Vec<&str> = id.split(':').collect();
    let mut notes = Vec::new();
    let (name, members, bearing, axial): (String, Vec<NodeMember>, usize, Vec<f64>) =
        match parts.as_slice() {
            ["roof", "collar"] => {
                let c = an.collar.as_ref().ok_or("șarpanta nu are clești")?;
                let j = &inp.joints;
                let mut rafter = member("Căprior", &mm.rafter, inp.geometry.slope_deg, None);
                rafter.continuous = true;
                let half = j.collar_double.then(|| in_mm(mm.collar.section.b) / 2.0);
                let mut collar = member("Clești", &mm.collar, 0.0, half);
                let g = &j.collar;
                // grupul centrat pe axa căpriorului; cleștii trec dincolo de căprior cu a3
                let ext = (g.per_row.max(1) as f64 - 1.0) * g.a1 / 2.0;
                collar.end = -(ext + g.a3);
                collar.group = Some(bolt_group(
                    g.fastener,
                    g.rows,
                    g.per_row,
                    g.a1,
                    g.a2,
                    g.a3,
                    Link::Timber {
                        target: 0,
                        double: j.collar_double,
                        center: false,
                    },
                ));
                notes.push(
                    "Nodul din stânga (căpriorul urcă spre dreapta); cel din dreapta e simetric."
                        .into(),
                );
                (
                    format!("{} · căprior – clești", inp.name),
                    vec![rafter, collar],
                    0,
                    c.n_per_action.clone(),
                )
            }
            ["roof", which @ ("brace_top" | "brace_base"), p, k] => {
                let p: usize = p.parse().map_err(|_| "pană greșită")?;
                let k: usize = k.parse().map_err(|_| "contrafișă greșită")?;
                let pr = an.purlins.get(p).ok_or("pana nu există")?;
                let br = pr.braces.get(k).ok_or("contrafișa nu există")?;
                let post_x = br
                    .post
                    .and_then(|i| pr.posts.get(i))
                    .map(|a| a.x)
                    .unwrap_or(br.x);
                let right = br.x > post_x;
                let beta = an.layout.brace_angle_deg;
                if *which == "brace_top" {
                    let mut purlin = member(&pr.name, &mm.purlin, 0.0, None);
                    purlin.continuous = true;
                    let ang = if right { 180.0 + beta } else { -beta };
                    let mut brace = member(&br.name, &mm.brace, ang, None);
                    brace.group = Some(default_timber_bolts(Link::Timber {
                        target: 0,
                        double: false,
                        center: false,
                    }));
                    (
                        format!("{} · {} sus", inp.name, br.name),
                        vec![purlin, brace],
                        0,
                        br.n_per_action.clone(),
                    )
                } else {
                    let post_name = br
                        .post
                        .and_then(|i| pr.posts.get(i))
                        .map(|a| a.name.as_str())
                        .unwrap_or("Pop");
                    let mut post = member(post_name, &mm.post, 90.0, None);
                    post.continuous = true;
                    let ang = if right { beta } else { 180.0 - beta };
                    let mut brace = member(&br.name, &mm.brace, ang, None);
                    brace.group = Some(default_timber_bolts(Link::Timber {
                        target: 0,
                        double: false,
                        center: false,
                    }));
                    (
                        format!("{} · {} jos", inp.name, br.name),
                        vec![post, brace],
                        0,
                        br.n_per_action.clone(),
                    )
                }
            }
            _ => return Err(format!("nod necunoscut: {id}")),
        };
    let mut members = members;
    if !parts.contains(&"collar") {
        clear_ends(&mut members, bearing);
        notes.push(
            "Contrafișa e prinsă cu 2 buloane M12 propuse (șarpanta nu le dimensionează); ajustează-le."
                .into(),
        );
    }
    let forces = (0..na)
        .map(|a| {
            members
                .iter()
                .enumerate()
                .map(|(i, _)| MemberForces {
                    n: if i == bearing {
                        0.0
                    } else {
                        axial.get(a).copied().unwrap_or(0.0)
                    },
                    ..Default::default()
                })
                .collect()
        })
        .collect();
    Ok(NodeFromModel {
        name,
        input: NodeAnalysisInput {
            spec: NodeSpec {
                members,
                plate: None,
                bearing,
                service_class: sc,
                plastic: true,
                slip_limit: 10.0,
                rest: None,
            },
            actions,
            forces,
            direct: vec![],
            others: vec![],
        },
        notes,
    })
}

pub fn model_node_candidates(src: &ModelSource) -> Result<Vec<NodeCandidate>, String> {
    match src {
        ModelSource::Truss(t) => truss_node_candidates(t),
        ModelSource::Roof(r) => roof_node_candidates(r),
    }
}

pub fn node_from_model(src: &ModelSource, id: &str) -> Result<NodeFromModel, String> {
    match src {
        ModelSource::Truss(t) => {
            let n: usize = id
                .strip_prefix("truss:")
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| format!("nod necunoscut: {id}"))?;
            node_from_truss(t, n)
        }
        ModelSource::Roof(r) => node_from_roof(r, id),
    }
}

/// Papucul generat dintr-un model: piesa (secțiunea, înclinarea), acțiunile și eforturile
/// caracteristice pe acțiuni; plăcile, tijele și ancorele vin din șablonul ales în interfață.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeFromModel {
    pub name: String,
    pub member: wc_nodes::shoe::ShoeMember,
    pub service_class: wc_common::ServiceClass,
    pub actions: Vec<Action>,
    pub forces: Vec<ShoeForces>,
    pub notes: Vec<String>,
}

pub fn shoe_from_model(src: &ModelSource, id: &str) -> Result<ShoeFromModel, String> {
    let ModelSource::Roof(inp) = src else {
        return Err(format!("papuc necunoscut: {id}"));
    };
    let parts: Vec<&str> = id.split(':').collect();
    let ["roof", "post_base", p, i] = parts.as_slice() else {
        return Err(format!("papuc necunoscut: {id}"));
    };
    let p: usize = p.parse().map_err(|_| "pană greșită")?;
    let i: usize = i.parse().map_err(|_| "pop greșit")?;
    let an = analyze_purlin_roof(inp).map_err(|e| format!("{e:?}"))?;
    let pr = an.purlins.get(p).ok_or("pana nu există")?;
    let post = pr.posts.get(i).ok_or("popul nu există")?;
    let d = &inp.members.post;
    Ok(ShoeFromModel {
        name: format!("{} · papuc {}", inp.name, post.name),
        member: wc_nodes::shoe::ShoeMember {
            material: d.material,
            b: in_mm(d.section.b),
            h: in_mm(d.section.h),
            angle_deg: 0.0,
        },
        service_class: d.service_class,
        actions: an.rafter.actions.clone(),
        forces: post
            .n_per_action
            .iter()
            .map(|&n| ShoeForces {
                n,
                ..Default::default()
            })
            .collect(),
        notes: vec![
            "Popul e articulat la bază în modelul șarpantei: doar forța axială; forța orizontală din vânt sau seism pe pop se adaugă manual (V, V_lat).".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn truss() -> TrussInput {
        serde_json::from_str(include_str!("../../tests/fixtures/truss_fink.json")).unwrap()
    }
    fn roof_braces() -> PurlinRoofInput {
        serde_json::from_str(include_str!("../../tests/fixtures/roof_braces.json")).unwrap()
    }
    fn roof_collar() -> PurlinRoofInput {
        serde_json::from_str(include_str!("../../tests/fixtures/roof_collar.json")).unwrap()
    }

    #[test]
    fn every_truss_node_builds_and_checks() {
        let t = truss();
        let cands = truss_node_candidates(&t).unwrap();
        assert!(cands.len() >= 6, "{cands:?}");
        for c in &cands {
            let nm = node_from_model(&ModelSource::Truss(Box::new(t.clone())), &c.id).unwrap();
            let r = analyze_node(&nm.input);
            assert!(!r.cases.is_empty(), "{}", c.label);
            assert!(
                r.geometry.iter().all(|g| g.utilization.is_finite()),
                "{}: {:?}",
                c.label,
                r.geometry
            );
            assert!(
                r.cases.iter().all(|k| !k.mechanism),
                "{}: mecanism",
                c.label
            );
            // eforturile pe acțiuni au dimensiunile corecte
            assert_eq!(nm.input.forces.len(), nm.input.actions.len());
            assert!(nm
                .input
                .forces
                .iter()
                .all(|f| f.len() == nm.input.spec.members.len()));
        }
    }

    #[test]
    fn bottom_chord_node_is_continuous_bearing() {
        let t = truss();
        let an = analyze_truss(&t).unwrap();
        // un nod interior al tălpii inferioare
        let b = an.layout.bottom[1];
        let n = an.layout.bars[b].i;
        let nm = node_from_truss(&t, n).unwrap();
        let s = &nm.input.spec;
        let bm = &s.members[s.bearing];
        assert!(
            bm.continuous && bm.name == "Talpa inferioară",
            "{:?}",
            s.members
        );
        assert!(s.members.len() >= 2);
        // zăbrelele au capătul dincolo de talpă
        for (i, m) in s.members.iter().enumerate() {
            if i != s.bearing {
                assert!(m.end >= bm.h / 2.0, "{m:?}");
            }
        }
    }

    #[test]
    fn roof_post_shoe() {
        let src = ModelSource::Roof(Box::new(roof_braces()));
        let c = model_node_candidates(&src).unwrap();
        let ids: Vec<&str> = c.iter().filter(|c| c.shoe).map(|c| c.id.as_str()).collect();
        assert!(!ids.is_empty(), "{c:?}");
        let s = shoe_from_model(&src, ids[0]).unwrap();
        assert_eq!(s.forces.len(), s.actions.len());
        // popul e comprimat sub greutatea proprie
        assert!(s.forces[0].n < 0.0, "{:?}", s.forces);
        let spec = wc_nodes::shoe::template_inclined_post();
        let r = analyze_shoe(&ShoeAnalysisInput {
            spec: ShoeSpec {
                member: s.member.clone(),
                ..spec
            },
            actions: s.actions.clone(),
            forces: s.forces.clone(),
            direct: vec![],
        });
        assert!(!r.cases.is_empty());
    }

    #[test]
    fn roof_nodes() {
        let rb = roof_braces();
        let rc = roof_collar();
        let cb = roof_node_candidates(&rb).unwrap();
        let cc = roof_node_candidates(&rc).unwrap();
        assert!(cc.iter().any(|c| c.id == "roof:collar"), "{cc:?}");
        assert!(
            cb.iter().any(|c| c.id.starts_with("roof:brace_top")),
            "{cb:?}"
        );
        let all = cb
            .iter()
            .map(|c| (c, &rb))
            .chain(cc.iter().map(|c| (c, &rc)))
            .filter(|(c, _)| !c.shoe);
        for (c, r) in all {
            let nm = node_from_model(&ModelSource::Roof(Box::new(r.clone())), &c.id).unwrap();
            let rep = analyze_node(&nm.input);
            assert!(
                rep.cases.iter().all(|k| !k.mechanism),
                "{}: {:?}",
                c.label,
                rep.cases.first().map(|k| &k.members)
            );
            // contrafișa / cleștii au efort
            assert!(
                nm.input.forces.iter().any(|f| f[1].n.abs() > 1e-6),
                "{}",
                c.label
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Papuci metalici sudați
// ---------------------------------------------------------------------------------------------

use wc_nodes::shoe::{check_shoe, ShoeCase, ShoeForces, ShoeReport, ShoeSpec};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeAnalysisInput {
    pub spec: ShoeSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Pe acțiuni, valori caracteristice
    #[serde(default)]
    pub forces: Vec<ShoeForces>,
    #[serde(default)]
    pub direct: Vec<ShoeCase>,
}

pub fn analyze_shoe(inp: &ShoeAnalysisInput) -> ShoeReport {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases: Vec<ShoeCase> = if n > 0 {
        combinations::uls(&inp.actions[..n])
            .into_iter()
            .map(|c| {
                let mut f = ShoeForces::default();
                for (k, e) in c.factors.iter().zip(&inp.forces[..n]) {
                    f.n += k * e.n;
                    f.v += k * e.v;
                    f.m += k * e.m;
                    f.v_lat += k * e.v_lat;
                }
                ShoeCase {
                    name: c.name,
                    duration: c.duration,
                    forces: f,
                }
            })
            .collect()
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    check_shoe(&inp.spec, &cases)
}

// ---- piesa metalică liberă (editorul de plăci 3D) ----

use wc_nodes::assembly::{check_assembly, AsmCase, AsmForces, AssemblyReport, AssemblySpec};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyAnalysisInput {
    pub spec: AssemblySpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Pe acțiuni × piese, valori caracteristice
    #[serde(default)]
    pub forces: Vec<Vec<AsmForces>>,
    #[serde(default)]
    pub direct: Vec<AsmCase>,
    /// Nodurile identice (vezi [`NodeAnalysisInput::others`])
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ForceSet<AsmForces>>,
}

/// Ipotezele piesei libere din combinațiile SLU CR 0.
fn assembly_cases(actions: &[Action], forces: &[Vec<AsmForces>], members: usize) -> Vec<AsmCase> {
    let n = actions.len().min(forces.len());
    if n == 0 {
        return vec![];
    }
    combinations::uls(&actions[..n])
        .into_iter()
        .map(|c| {
            let mut f = vec![AsmForces::default(); members];
            for (k, row) in c.factors.iter().zip(forces) {
                for (fm, e) in f.iter_mut().zip(row) {
                    fm.n += k * e.n;
                    fm.v += k * e.v;
                    fm.vb += k * e.vb;
                    fm.m += k * e.m;
                    fm.mb += k * e.mb;
                    fm.p += k * e.p;
                }
            }
            AsmCase {
                name: c.name,
                duration: c.duration,
                forces: f,
            }
        })
        .collect()
}

pub fn analyze_assembly(inp: &AssemblyAnalysisInput) -> AssemblyReport {
    let nm = inp.spec.members.len();
    let mut cases = assembly_cases(&inp.actions, &inp.forces, nm);
    cases.extend(inp.direct.iter().cloned());
    cases.extend(other_cases(
        &inp.others,
        |f| assembly_cases(&inp.actions, f, nm),
        |c| &mut c.name,
    ));
    let mut r = check_assembly(&inp.spec, &cases);
    keep_worst(&mut r.cases, &mut r.governing, &mut r.notes, |c| {
        if c.mechanism {
            f64::INFINITY
        } else {
            c.utilization
        }
    });
    r
}

/// Papucul (șablon sau papuc existent) ca piesă liberă, cu eforturile lui pe acțiuni.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeAsAssembly {
    pub spec: AssemblySpec,
    pub forces: Vec<Vec<AsmForces>>,
    pub direct: Vec<AsmCase>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ForceSet<AsmForces>>,
}

pub fn shoe_to_assembly(inp: &ShoeAnalysisInput) -> ShoeAsAssembly {
    use wc_nodes::assembly::{shoe_forces, shoe_to_assembly as conv};
    ShoeAsAssembly {
        spec: conv(&inp.spec),
        forces: inp.forces.iter().map(|f| vec![shoe_forces(f)]).collect(),
        direct: inp
            .direct
            .iter()
            .map(|c| AsmCase {
                name: c.name.clone(),
                duration: c.duration,
                forces: vec![shoe_forces(&c.forces)],
            })
            .collect(),
        others: vec![],
    }
}

/// Nodul plan (fermă / șarpantă) ca piesă liberă, cu eforturile lui pe acțiuni.
pub fn node_to_assembly(inp: &NodeAnalysisInput) -> Result<ShoeAsAssembly, String> {
    use wc_nodes::assembly::{node_forces, node_to_assembly as conv};
    let all = |rows: &[Vec<MemberForces>]| -> Vec<Vec<AsmForces>> {
        rows.iter().map(|f| node_forces(&inp.spec, f)).collect()
    };
    Ok(ShoeAsAssembly {
        spec: conv(&inp.spec)?,
        forces: all(&inp.forces),
        others: inp
            .others
            .iter()
            .map(|o| ForceSet {
                name: o.name.clone(),
                forces: all(&o.forces),
            })
            .collect(),
        direct: inp
            .direct
            .iter()
            .map(|c| AsmCase {
                name: c.name.clone(),
                duration: c.duration,
                forces: node_forces(&inp.spec, &c.forces),
            })
            .collect(),
    })
}
