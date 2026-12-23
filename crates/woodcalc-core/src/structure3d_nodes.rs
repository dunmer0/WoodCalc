//! Noduri din structurile 3D trimise la modulul de noduri: barele din nod, proiectate pe un plan
//! (modulul de noduri e plan), cu secțiunile, unghiurile și eforturile pe acțiuni.

use serde::{Deserialize, Serialize};
use wc_actions::{Action, ActionKind};
use wc_common::geom::{add3, cross3, dot3, norm3, scale3, sub3, unit3, V3};
use wc_connections::{Fastener, FastenerKind};
use wc_nodes::{Link, MemberForces, NodeMember, NodePlate, NodeSpec, PlatePosition};

use crate::nodes::{bolt_group, clear_ends, member, NodeAnalysisInput, NodeFromModel};
use crate::structure3d::{analyze_structure3d, Structure3dInput};

/// Alcătuirea propusă pentru nod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Node3dKind {
    /// Plăcuțe metalice pe ambele fețe, bătute în cuie cu profil
    Plates,
    /// Lemn pe lemn, cuie
    Nails,
    /// Lemn pe lemn, șuruburi pentru lemn
    Screws,
    /// Lemn pe lemn, buloane
    Bolts,
}

/// Un plan prin nod în care stau cel puțin două bare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodePlane {
    /// Normala planului (orientată așa încât axa „sus” a planului urcă)
    pub normal: V3,
    pub label: String,
    /// Barele din plan
    pub bars: Vec<usize>,
}

/// O bară care se întâlnește în nod.
struct Incident {
    bar: usize,
    /// Nodul e capătul i al barei
    at_i: bool,
    /// Direcția de la nod spre celălalt capăt
    d: V3,
    hinged: bool,
}

fn incident(inp: &Structure3dInput, n: usize) -> Vec<Incident> {
    let p = |k: usize| inp.nodes[k].v();
    inp.bars
        .iter()
        .enumerate()
        .filter(|(_, b)| (b.i == n || b.j == n) && b.i != b.j)
        .map(|(k, b)| {
            let at_i = b.i == n;
            let o = if at_i { b.j } else { b.i };
            Incident {
                bar: k,
                at_i,
                d: unit3(sub3(p(o), p(n)), [1.0, 0.0, 0.0]),
                hinged: if at_i { b.hinge_i } else { b.hinge_j },
            }
        })
        .collect()
}

fn bar_name(inp: &Structure3dInput, k: usize) -> String {
    let n = &inp.bars[k].name;
    if n.is_empty() {
        format!("Bara {}", k + 1)
    } else {
        n.clone()
    }
}

/// Normala orientată: planele verticale cu „sus” în sus, cel orizontal cu normala pe +Z.
fn orient(nrm: V3) -> V3 {
    let (_, w) = basis(nrm);
    if nrm[2].abs() > 0.999 {
        return [0.0, 0.0, 1.0];
    }
    if w[2] < 0.0 {
        scale3(nrm, -1.0)
    } else {
        nrm
    }
}

/// Axele planului: u (orizontală dacă se poate) și w = n × u.
fn basis(nrm: V3) -> (V3, V3) {
    let u = if nrm[2].abs() > 0.999 {
        [1.0, 0.0, 0.0]
    } else {
        unit3(cross3([0.0, 0.0, 1.0], nrm), [1.0, 0.0, 0.0])
    };
    (u, cross3(nrm, u))
}

const IN_PLANE: f64 = 0.035; // ≈ 2°

/// Planele prin nod în care stau cel puțin două bare (necoliniare), cele cu mai multe bare întâi.
pub fn structure_node_planes(inp: &Structure3dInput, n: usize) -> Vec<NodePlane> {
    let inc = incident(inp, n);
    let mut out: Vec<NodePlane> = Vec::new();
    for a in 0..inc.len() {
        for b in a + 1..inc.len() {
            let c = cross3(inc[a].d, inc[b].d);
            if norm3(c) < 0.05 {
                continue;
            }
            let nrm = orient(unit3(c, [0.0, 0.0, 1.0]));
            if out.iter().any(|p| norm3(cross3(p.normal, nrm)) < IN_PLANE) {
                continue;
            }
            let bars: Vec<usize> = inc
                .iter()
                .filter(|x| dot3(x.d, nrm).abs() < IN_PLANE)
                .map(|x| x.bar)
                .collect();
            let what = if nrm[2].abs() > 0.999 {
                "orizontal (X–Y)".to_string()
            } else if nrm[1].abs() > 0.999 {
                "vertical X–Z".to_string()
            } else if nrm[0].abs() > 0.999 {
                "vertical Y–Z".to_string()
            } else if nrm[2].abs() < 1e-3 {
                "vertical".to_string()
            } else {
                "înclinat".to_string()
            };
            let names: Vec<String> = bars.iter().map(|&k| bar_name(inp, k)).collect();
            out.push(NodePlane {
                normal: nrm,
                label: format!("Plan {what}: {}", names.join(", ")),
                bars,
            });
        }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.bars.len()));
    out
}

/// Acțiunile proiectului și cazurile generate care dau maximul sau minimul unui efort (pe fel de
/// acțiune). Acțiunile de vânt înlocuite de vântul pe zone nu au eforturi, deci ies.
fn extreme_cases(na: usize, actions: &[Action], forces: &[Vec<MemberForces>]) -> Vec<usize> {
    if actions.len() == na {
        return (0..na).collect();
    }
    let zero = |k: usize| forces[k].iter().all(|f| *f == MemberForces::default());
    let mut keep: Vec<usize> = (0..na)
        .filter(|&k| actions[k].kind != ActionKind::Wind || !zero(k))
        .collect();
    for kind in [ActionKind::Wind, ActionKind::Snow, ActionKind::Seismic] {
        let list = || (na..actions.len()).filter(|&k| actions[k].kind == kind);
        let members = forces.first().map_or(0, |f| f.len());
        let gets = [
            |f: &MemberForces| f.n,
            |f: &MemberForces| f.v,
            |f: &MemberForces| f.m,
        ];
        for (m, get) in (0..members).flat_map(|m| gets.iter().map(move |g| (m, g))) {
            let v = |k: &usize| get(&forces[*k][m]);
            keep.extend(list().max_by(|a, b| v(a).total_cmp(&v(b))));
            keep.extend(list().min_by(|a, b| v(a).total_cmp(&v(b))));
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// Nodul `n` al structurii, în planul cu normala `normal` (implicit planul cu cele mai multe
/// bare), cu alcătuirea `kind`. Eforturile sunt cele de la capetele barelor, pe acțiuni.
pub fn node_from_structure(
    inp: &Structure3dInput,
    n: usize,
    normal: Option<V3>,
    kind: Node3dKind,
) -> Result<NodeFromModel, String> {
    if n >= inp.nodes.len() {
        return Err(format!("nodul {} nu există", n + 1));
    }
    let planes = structure_node_planes(inp, n);
    let plane = match normal {
        Some(v) => {
            let v = orient(unit3(v, [0.0, 0.0, 1.0]));
            planes
                .iter()
                .find(|p| norm3(cross3(p.normal, v)) < IN_PLANE)
                .cloned()
                .ok_or("în planul ales nu stau cel puțin două bare ale nodului")?
        }
        None => planes
            .first()
            .cloned()
            .ok_or("nodul are mai puțin de două bare necoliniare")?,
    };
    // aici trebuie doar eforturile pe acțiuni, care sunt de ordinul 1
    let first_order = Structure3dInput {
        second_order: false,
        ..inp.clone()
    };
    let an = analyze_structure3d(&first_order).map_err(|e| e.to_string())?;
    let (u, w) = basis(plane.normal);
    let inc: Vec<Incident> = incident(inp, n)
        .into_iter()
        .filter(|x| plane.bars.contains(&x.bar))
        .collect();
    let mut notes = Vec::new();
    let out_of_plane: Vec<String> = incident(inp, n)
        .iter()
        .filter(|x| !plane.bars.contains(&x.bar))
        .map(|x| bar_name(inp, x.bar))
        .collect();

    // piesele: două bare coliniare opuse, ne-articulate, din aceeași secțiune = o piesă continuă
    let mut used = vec![false; inc.len()];
    let mut members: Vec<NodeMember> = Vec::new();
    let mut parts: Vec<Vec<usize>> = Vec::new(); // indici în `inc`
    let ang = |d: V3| dot3(d, w).atan2(dot3(d, u)).to_degrees();
    for a in 0..inc.len() {
        if used[a] {
            continue;
        }
        used[a] = true;
        let ba = &inp.bars[inc[a].bar];
        let partner = (a + 1..inc.len()).find(|&c| {
            !used[c]
                && !inc[a].hinged
                && !inc[c].hinged
                && inp.bars[inc[c].bar].section == ba.section
                && dot3(inc[a].d, inc[c].d) < -0.999
        });
        let g = inp
            .sections
            .get(ba.section)
            .ok_or("secțiune lipsă")?
            .design();
        match partner {
            Some(c) => {
                used[c] = true;
                let mut m = member(
                    &format!(
                        "{} / {}",
                        bar_name(inp, inc[a].bar),
                        bar_name(inp, inc[c].bar)
                    ),
                    &g,
                    ang(inc[a].d),
                    None,
                );
                m.continuous = true;
                members.push(m);
                parts.push(vec![a, c]);
            }
            None => {
                members.push(member(&bar_name(inp, inc[a].bar), &g, ang(inc[a].d), None));
                parts.push(vec![a]);
            }
        }
    }
    if members.len() < 2 {
        return Err("în planul ales nodul are o singură piesă".into());
    }
    // piesa-reazem: cea continuă cu secțiunea cea mai mare, apoi stâlpul de sub nod, apoi cea mai mare
    let area = |m: &NodeMember| m.b * m.h;
    let bearing = (0..members.len())
        .filter(|&i| members[i].continuous)
        .max_by(|&a, &b| area(&members[a]).total_cmp(&area(&members[b])))
        .or_else(|| (0..members.len()).find(|&i| inc[parts[i][0]].d[2] < -0.99))
        .unwrap_or_else(|| {
            (0..members.len())
                .max_by(|&a, &b| area(&members[a]).total_cmp(&area(&members[b])))
                .unwrap_or(0)
        });

    // tijele
    let (fastener, plate) = match kind {
        Node3dKind::Plates => (
            Fastener::new(FastenerKind::NailRing, 4.0, 50.0, 600.0),
            Some(NodePlate {
                position: PlatePosition::BothFacesSingle,
                t: 2.0,
                f_y: 235.0,
                f_u: 360.0,
                outline: vec![],
                margin: 0.0,
                fe: true,
                mesh: 0.0,
            }),
        ),
        Node3dKind::Nails => (
            Fastener::new(FastenerKind::NailSmooth, 4.2, 120.0, 600.0),
            None,
        ),
        Node3dKind::Screws => (Fastener::new(FastenerKind::Screw, 8.0, 200.0, 800.0), None),
        Node3dKind::Bolts => (Fastener::bolt(12.0, 400.0), None),
    };
    let nail = matches!(kind, Node3dKind::Plates | Node3dKind::Nails);
    let f = fastener;
    for (mi, m) in members.iter_mut().enumerate() {
        if plate.is_none() && mi == bearing {
            continue;
        }
        let (rows, per, a1, a2, a3) = if nail {
            (
                ((m.h - 40.0) / (5.0 * f.d)).floor().max(1.0) as usize,
                4,
                10.0 * f.d,
                5.0 * f.d,
                15.0 * f.d,
            )
        } else if kind == Node3dKind::Screws {
            (
                if m.h >= 140.0 { 2 } else { 1 },
                2,
                7.0 * f.d,
                5.0 * f.d,
                10.0 * f.d,
            )
        } else {
            (
                if m.h >= 140.0 { 2 } else { 1 },
                2,
                7.0 * f.d,
                4.0 * f.d,
                7.0 * f.d.max(80.0 / 7.0),
            )
        };
        let link = if plate.is_some() {
            Link::Plate
        } else {
            Link::Timber {
                target: bearing,
                double: false,
                center: false,
            }
        };
        let a3 = if m.continuous { 0.0 } else { a3 };
        m.group = Some(bolt_group(f, rows, per, a1, a2, a3, link));
    }
    clear_ends(&mut members, bearing);

    // eforturile: forța și momentul cu care fiecare bară acționează asupra nodului, în planul lui
    let nrm = plane.normal;
    let mut oop_max: f64 = 0.0;
    let forces: Vec<Vec<MemberForces>> = an
        .cases
        .iter()
        .map(|case| {
            members
                .iter()
                .enumerate()
                .map(|(mi, m)| {
                    if mi == bearing {
                        return MemberForces::default();
                    }
                    let mut fsum = [0.0; 3];
                    let mut msum = [0.0; 3];
                    for &ix in &parts[mi] {
                        let x = &inc[ix];
                        let b = &inp.bars[x.bar];
                        let r =
                            wc_frame3d::axes(inp.nodes[b.i].v(), inp.nodes[b.j].v(), b.roll_deg);
                        let st = &case.bars[x.bar].stations;
                        let s = if x.at_i { st.first() } else { st.last() };
                        let Some(s) = s else { continue };
                        // forța pe nod: la capătul i (N, Vy, Vz), la j cu semn schimbat
                        let (fl, ml) = if x.at_i {
                            ([s.n, s.vy, s.vz], [s.t, -s.my, s.mz])
                        } else {
                            ([-s.n, -s.vy, -s.vz], [-s.t, s.my, -s.mz])
                        };
                        let g = |v: [f64; 3]| {
                            add3(
                                add3(scale3(r[0], v[0]), scale3(r[1], v[1])),
                                scale3(r[2], v[2]),
                            )
                        };
                        fsum = add3(fsum, g(fl));
                        msum = add3(msum, g(ml));
                    }
                    let (s, c) = m.angle_deg.to_radians().sin_cos();
                    let e = add3(scale3(u, c), scale3(w, s));
                    let pe = add3(scale3(u, -s), scale3(w, c));
                    oop_max = oop_max.max(dot3(fsum, nrm).abs());
                    MemberForces {
                        n: dot3(fsum, e),
                        v: dot3(fsum, pe),
                        m: dot3(msum, nrm),
                    }
                })
                .collect()
        })
        .collect();

    // din cazurile generate rămân doar cele extreme pentru un efort al unei piese
    let keep = extreme_cases(inp.actions.len(), &an.actions, &forces);
    if inp.second_order {
        notes.push("Eforturile din nod sunt de ordinul 1; la structuri cu α_cr mic pot fi ceva mai mari (ordinul 2 e luat în verificarea barelor).".into());
    }

    notes.push(format!(
        "Nodul {} al structurii, proiectat pe {}. Eforturile sunt cele de la capetele barelor, pe acțiuni (N, V și M în planul nodului); piesa-reazem ({}) preia restul, inclusiv reazemul și forțele din nod.",
        n + 1,
        plane.label.to_lowercase(),
        members[bearing].name
    ));
    if !out_of_plane.is_empty() {
        notes.push(format!(
            "Barele din afara planului nu intră în acest nod: {}. Detaliază-le într-un nod separat, în planul lor.",
            out_of_plane.join(", ")
        ));
    }
    if oop_max > 0.05 {
        notes.push(format!(
            "Forțe perpendiculare pe planul nodului de până la {oop_max:.2} kN (pe o acțiune) nu sunt preluate de acest calcul plan."
        ));
    }
    if !an.case_slack.iter().all(|v| v.is_empty()) {
        notes.push(
            "Structura are bare doar întinse: eforturile pe acțiuni sunt din fiecare acțiune singură, iar combinarea lor e aproximativă."
                .into(),
        );
    }
    notes.push(format!(
        "Tijele sunt propuse ({}), nu dimensionate; ajustează numărul și distanțele. Capetele pieselor sunt estimate.",
        match kind {
            Node3dKind::Plates => "plăcuțe de 2 mm pe ambele fețe, cuie cu profil 4×50",
            Node3dKind::Nails => "cuie 4,2×120",
            Node3dKind::Screws => "șuruburi 8×200",
            Node3dKind::Bolts => "buloane M12",
        }
    ));
    let sc = inp
        .sections
        .get(inp.bars[inc[parts[bearing][0]].bar].section)
        .map(|g| g.member.service_class)
        .unwrap_or(wc_common::ServiceClass::SC1);
    Ok(NodeFromModel {
        name: format!("{} · nodul {}", inp.name, n + 1),
        input: NodeAnalysisInput {
            spec: NodeSpec {
                members,
                plate,
                bearing,
                service_class: sc,
                plastic: true,
                slip_limit: 10.0,
            },
            actions: keep.iter().map(|&k| an.actions[k].clone()).collect(),
            forces: keep.iter().map(|&k| forces[k].clone()).collect(),
            direct: vec![],
        },
        notes,
    })
}
