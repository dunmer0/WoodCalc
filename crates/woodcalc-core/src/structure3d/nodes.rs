//! Noduri din structurile 3D trimise la modulul de noduri: barele din nod, proiectate pe un plan
//! (modulul de noduri e plan), cu secțiunile, unghiurile și eforturile pe acțiuni.

use serde::{Deserialize, Serialize};
use wc_actions::{Action, ActionKind};
use wc_common::geom::{add3, cross3, dot3, norm3, scale3, sub3, unit3, V3};
use wc_connections::{Fastener, FastenerKind};
use wc_ec5::MemberDesign;
use wc_frame3d::CaseResult;
use wc_nodes::{Link, MemberForces, NodeMember, NodePlate, NodeSpec, PlatePosition, PostRest};

use crate::joints::nodes::{bolt_group, clear_ends, member, NodeAnalysisInput, NodeFromModel};
use crate::joints::seat::{on_purlin, OnPurlin};
use crate::structure3d::{
    analyze_structure3d, surface_carriers, SectionGroup, Structure3dAnalysis, Structure3dInput,
};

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

impl NodePlane {
    /// Același plan, văzut din spate
    fn flipped(&self) -> Self {
        NodePlane {
            normal: scale3(self.normal, -1.0),
            ..self.clone()
        }
    }
}

/// O bară care se întâlnește în nod.
#[derive(Debug, Clone)]
pub(crate) struct Incident {
    pub bar: usize,
    /// Nodul e capătul i al barei
    pub at_i: bool,
    /// Direcția de la nod spre celălalt capăt
    pub d: V3,
    pub hinged: bool,
}

pub(crate) fn incident(inp: &Structure3dInput, n: usize) -> Vec<Incident> {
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

pub(crate) fn bar_name(inp: &Structure3dInput, k: usize) -> String {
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

/// Forța și momentul cu care bara acționează asupra nodului, în axele globale.
pub(crate) fn end_force(inp: &Structure3dInput, case: &CaseResult, x: &Incident) -> (V3, V3) {
    let r = section_axes(inp, x.bar);
    let st = &case.bars[x.bar].stations;
    let Some(s) = (if x.at_i { st.first() } else { st.last() }) else {
        return ([0.0; 3], [0.0; 3]);
    };
    // la capătul i (N, Vy, Vz), la j cu semn schimbat
    let (f, m) = if x.at_i {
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
    (g(f), g(m))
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

/// Structura cu eforturi de ordinul 1: la îmbinări trebuie doar eforturile pe acțiuni.
pub(crate) fn first_order(inp: &Structure3dInput) -> Structure3dInput {
    Structure3dInput {
        second_order: false,
        ..inp.clone()
    }
}

/// Acțiunile proiectului și cazurile generate care dau maximul sau minimul unui efort (pe fel de
/// acțiune), în oricare din seturile din `loads` (`loads[set][acțiune]` = eforturile). Acțiunile de
/// vânt înlocuite de vântul pe zone nu au eforturi, deci ies. `na` = acțiunile proiectului.
pub(crate) fn extreme_cases(na: usize, actions: &[Action], loads: &[Vec<Vec<f64>>]) -> Vec<usize> {
    if actions.len() == na {
        return (0..na).collect();
    }
    let zero = |k: usize| loads.iter().all(|f| f[k].iter().all(|x| *x == 0.0));
    let mut keep: Vec<usize> = (0..na)
        .filter(|&k| actions[k].kind != ActionKind::Wind || !zero(k))
        .collect();
    for kind in [ActionKind::Wind, ActionKind::Snow, ActionKind::Seismic] {
        let list = || (na..actions.len()).filter(|&k| actions[k].kind == kind);
        for f in loads {
            let columns = f.first().map_or(0, |x| x.len());
            for v in (0..columns).map(|m| move |k: &usize| f[*k][m]) {
                keep.extend(list().max_by(|a, b| v(a).total_cmp(&v(b))));
                keep.extend(list().min_by(|a, b| v(a).total_cmp(&v(b))));
            }
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// Lasă în `v` doar cazurile alese.
pub(crate) fn pick<T: Clone>(v: &mut Vec<T>, keep: &[usize]) {
    *v = keep.iter().map(|&k| v[k].clone()).collect();
}

/// Eforturile pieselor, desfăcute pentru `extreme_cases`.
fn efforts(forces: &[Vec<MemberForces>]) -> Vec<Vec<f64>> {
    forces
        .iter()
        .map(|r| r.iter().flat_map(|f| [f.n, f.v, f.m, f.p]).collect())
        .collect()
}

/// Din cazurile generate rămân doar cele extreme pentru un efort al unei piese.
fn keep_extremes(inp: &Structure3dInput, mut j: NodeFromModel) -> NodeFromModel {
    let i = &mut j.input;
    let keep = extreme_cases(inp.actions.len(), &i.actions, &[efforts(&i.forces)]);
    pick(&mut i.actions, &keep);
    pick(&mut i.forces, &keep);
    j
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
            // semnul cerut se păstrează: nodul văzut din spate e oglinditul lui
            let v = unit3(v, [0.0, 0.0, 1.0]);
            planes
                .iter()
                .find(|p| norm3(cross3(p.normal, v)) < IN_PLANE)
                .map(|p| {
                    if dot3(p.normal, v) < 0.0 {
                        p.flipped()
                    } else {
                        p.clone()
                    }
                })
                .ok_or("în planul ales nu stau cel puțin două bare ale nodului")?
        }
        None => planes
            .first()
            .cloned()
            .ok_or("nodul are mai puțin de două bare necoliniare")?,
    };
    let an = analyze_structure3d(&first_order(inp)).map_err(|e| e.to_string())?;
    let seats = on_purlin(inp, &surface_carriers(inp), n);
    // căpriorii așezați pe pană au îmbinarea lor, ca la „Creează toate îmbinările"
    let joint = detail_planes(inp, n, &seats)
        .into_iter()
        .find(|p| norm3(cross3(p.normal, plane.normal)) < IN_PLANE);
    let Some(mut joint) = joint.filter(|p| p.bars.len() < plane.bars.len()) else {
        return Ok(keep_extremes(
            inp,
            node_in_plane(inp, &an, n, &plane, kind, &seats)?,
        ));
    };
    if dot3(joint.normal, plane.normal) < 0.0 {
        joint = joint.flipped();
    }
    let mut out = node_in_plane(inp, &an, n, &joint, kind, &seats)?;
    let off = plane.bars.iter().filter(|b| !joint.bars.contains(b));
    let names: Vec<String> = off.map(|&b| bar_name(inp, b)).collect();
    out.notes.push(format!(
        "Fără {}: căpriorul stă pe pană, iar pana pe stâlp, fiecare cu îmbinarea lui.",
        names.join(", ")
    ));
    Ok(keep_extremes(inp, out))
}

/// Stâlpul pe care stă grinda din plan (sau care stă pe ea) și barele care apasă pe suprafața lor
/// de contact, cu tot cu căpriorii așezați pe grindă. Dacă în nod mai e o grindă, în alt plan, pe
/// stâlp stă doar cea care poartă căpriorii; cealaltă rămâne prinsă lateral.
fn post_rest(
    all: &[Incident],
    plane: &NodePlane,
    parts: &[Vec<usize>],
    inc: &[Incident],
    seats: &OnPurlin,
) -> Option<(usize, Vec<Incident>)> {
    if plane.normal[2].abs() > 1e-3 || all.iter().filter(|x| x.d[2].abs() > 0.99).count() != 1 {
        return None;
    }
    let flat = |x: &Incident| x.d[2].abs() < 0.02;
    let post = (0..parts.len()).find(|&i| inc[parts[i][0]].d[2].abs() > 0.99)?;
    let beams: Vec<&Incident> = inc.iter().filter(|x| flat(x)).collect();
    let on = |x: &Incident| seats.all().any(|(_, bars)| bars.contains(&x.bar));
    let carries = |x: &&Incident| seats.all().any(|(purlin, _)| *purlin == x.bar);
    let other = all
        .iter()
        .any(|x| flat(x) && !plane.bars.contains(&x.bar) && !on(x));
    if beams.is_empty() || (other && !beams.iter().any(carries)) {
        return None;
    }
    let post_bar = &inc[parts[post][0]];
    if post_bar.d[2] > 0.0 {
        return Some((post, vec![post_bar.clone()]));
    }
    // la colțul unui inel ambele cosoroabe stau pe stâlp, deși fiecare are planul ei
    let corner = |x: &Incident| flat(x) && carries(&x);
    let loads = all
        .iter()
        .filter(|x| beams.iter().any(|b| b.bar == x.bar) || on(x) || corner(x))
        .cloned()
        .collect();
    Some((post, loads))
}

/// Cum stă secțiunea unei bare într-un plan care îi conține axa, cu tot cu rotirea ei.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lay {
    /// Pe lat: h e pe grosimea planului (o străpung tijele), iar b în plan
    pub flat: bool,
    /// Cât e rotită față de poziția paralelă cu planul cea mai apropiată [°], cel mult 45
    pub skew: f64,
}

impl Lay {
    /// Piesa cu b pe grosimea planului și h în plan
    pub fn turn(self, mut md: MemberDesign) -> MemberDesign {
        if self.flat {
            std::mem::swap(&mut md.section.b, &mut md.section.h);
        }
        md
    }

    /// Avertismentul pentru secțiunea care nu e paralelă cu planul
    pub fn note(self, name: &str, plane: &str) -> Option<String> {
        (self.skew > 2.0).then(|| {
            format!(
                "{name}: secțiunea e rotită cu {:.0}° față de {plane}; îmbinarea o ia ca și cum ar fi paralelă cu el, în poziția cea mai apropiată.",
                self.skew
            )
        })
    }
}

fn section_axes(inp: &Structure3dInput, bar: usize) -> [V3; 3] {
    let b = &inp.bars[bar];
    wc_frame3d::axes(inp.nodes[b.i].v(), inp.nodes[b.j].v(), b.roll_deg)
}

/// Secțiunea barei văzută din planul cu normala `nrm`.
pub(crate) fn lay(inp: &Structure3dInput, bar: usize, nrm: V3) -> Lay {
    let ax = section_axes(inp, bar);
    let a = dot3(ax[2], nrm)
        .abs()
        .atan2(dot3(ax[1], nrm).abs())
        .to_degrees();
    Lay {
        flat: a > 45.01,
        skew: a.min(90.0 - a),
    }
}

/// Două bare coliniare din aceeași grupă au secțiunile suprapuse (pot fi o singură piesă)?
pub(crate) fn same_lay(inp: &Structure3dInput, a: usize, b: usize) -> bool {
    let c = dot3(section_axes(inp, a)[1], section_axes(inp, b)[1]).abs();
    let square = inp.sections.get(inp.bars[a].section).is_some_and(|g| {
        let s = &g.member.section;
        g.pieces < 2 && s.b == s.h
    });
    c > 0.996 || (square && c < 0.09)
}

/// Piesa din nod, cu bucățile și golul ei dacă bara e din piese distanțate (golul se vede pe
/// grosimea nodului); altfel cu secțiunea așa cum stă în planul lui
fn member_of(name: &str, g: &SectionGroup, lay: Lay, angle: f64) -> NodeMember {
    match g.spaced().filter(|_| !lay.flat) {
        Some(s) => NodeMember {
            pieces: g.pieces,
            gap: s.gap,
            ..member(name, &g.member, angle, None)
        },
        None => member(name, &lay.turn(g.design()), angle, None),
    }
}

/// Cum se intercalează piesa `m` cu reazemul `t`, când măcar una e distanțată: `Some(center)`, cu
/// `center` = piesa intră în golul reazemului; `None` = nu se potrivesc.
fn interleave(m: &NodeMember, t: &NodeMember) -> Option<bool> {
    let into = |inner: &NodeMember, outer: &NodeMember| inner.b <= outer.gap + 0.5;
    if (m.angle_deg - t.angle_deg).to_radians().sin().abs() < 0.2 {
        return None;
    }
    match (m.split(), t.split()) {
        (false, true) if t.pieces == 2 && into(m, t) => Some(true),
        (true, false) if m.pieces == 2 && into(t, m) => Some(false),
        (true, true) if m.pieces.abs_diff(t.pieces) < 2 && into(m, t) && into(t, m) => Some(false),
        _ => None,
    }
}

/// Piesele care trec printre bucățile reazemului (sau îl cuprind) se prind cu buloane M12 prin tot,
/// centrate pe el. Întoarce indicii lor.
fn slide_between(
    members: &mut [NodeMember],
    bearing: usize,
    notes: &mut Vec<String>,
) -> Vec<usize> {
    let t = members[bearing].clone();
    let slid: Vec<(usize, bool)> = (0..members.len())
        .filter(|&i| i != bearing)
        .filter_map(|i| Some((i, interleave(&members[i], &t)?)))
        .collect();
    let f = Fastener::bolt(12.0, 400.0);
    let d = f.d;
    for &(i, center) in &slid {
        // altă piesă care vine din partea opusă în același loc: capetele se întâlnesc în nod
        let butt = slid.iter().any(|&(k, _)| {
            let da = (members[k].angle_deg - members[i].angle_deg).to_radians();
            k != i && da.cos() < -0.2
        });
        let m = &mut members[i];
        let (s, c) = (m.angle_deg - t.angle_deg).to_radians().sin_cos();
        let rows = if m.h >= 140.0 { 2 } else { 1 };
        let a2 = 4.0 * d;
        // cât încap două coloane, cu 4d până la marginea reazemului
        let across = (rows as f64 - 1.0) * a2 * c.abs();
        let room = ((t.h - 8.0 * d - across) / s.abs() / 5.0 + 1e-9).floor() * 5.0;
        let (per, a1) = if room >= 5.0 * d {
            (2, room.min(7.0 * d))
        } else {
            (1, 7.0 * d)
        };
        let a3 = (7.0 * d).max(80.0);
        let link = Link::Timber {
            target: bearing,
            double: true,
            center,
        };
        let end = if m.continuous { 0.0 } else { a3 };
        m.group = Some(bolt_group(f, rows, per, a1, a2, end, link));
        if !m.continuous {
            m.end = if butt {
                5.0
            } else {
                -(a3 + (per as f64 - 1.0) * a1 / 2.0)
            };
        }
        let how = match (m.split(), t.split()) {
            (true, true) => format!(
                "piesele lui {} se intercalează cu ale lui {}",
                m.name, t.name
            ),
            (true, false) => format!("{} cuprinde {} între piesele sale", m.name, t.name),
            _ => format!("{} trece printre piesele lui {}", m.name, t.name),
        };
        notes.push(format!(
            "Golul real dintre piese: {how}, cu buloane prin tot."
        ));
        if butt {
            notes.push(format!(
                "{} se întâlnește cap la cap în gol cu piesa din partea opusă și nu rămâne loc de buloane. Fă-le o singură piesă continuă (fără articulație în nod) sau prinde-le altfel.",
                m.name
            ));
        }
    }
    slid.into_iter().map(|(i, _)| i).collect()
}

/// Nodul `n` în planul dat, cu structura deja calculată și cu toate cazurile ei.
fn node_in_plane(
    inp: &Structure3dInput,
    an: &Structure3dAnalysis,
    n: usize,
    plane: &NodePlane,
    kind: Node3dKind,
    seats: &OnPurlin,
) -> Result<NodeFromModel, String> {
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
                && same_lay(inp, inc[a].bar, inc[c].bar)
        });
        let g = inp.sections.get(ba.section).ok_or("secțiune lipsă")?;
        let lay = lay(inp, inc[a].bar, plane.normal);
        notes.extend(lay.note(&bar_name(inp, inc[a].bar), "planul nodului"));
        if g.spaced().is_some() && lay.flat {
            notes.push(format!(
                "{}: în planul acesta golul dintre piese e pe înălțimea nodului, nu pe grosime, iar piesele intră ca și cum ar fi alăturate.",
                bar_name(inp, inc[a].bar)
            ));
        }
        match partner {
            Some(c) => {
                used[c] = true;
                let mut m = member_of(
                    &format!(
                        "{} / {}",
                        bar_name(inp, inc[a].bar),
                        bar_name(inp, inc[c].bar)
                    ),
                    g,
                    lay,
                    ang(inc[a].d),
                );
                m.continuous = true;
                members.push(m);
                parts.push(vec![a, c]);
            }
            None => {
                members.push(member_of(&bar_name(inp, inc[a].bar), g, lay, ang(inc[a].d)));
                parts.push(vec![a]);
            }
        }
    }
    if members.len() < 2 {
        return Err("în planul ales nodul are o singură piesă".into());
    }
    // piesa-reazem: cea continuă cu secțiunea cea mai mare, apoi stâlpul de sub nod, apoi cea mai mare
    let area = |m: &NodeMember| m.b * m.h * if m.split() { m.pieces as f64 } else { 1.0 };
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
    let (fastener, mut plate) = match kind {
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
                perforated: None,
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
    let slid = slide_between(&mut members, bearing, &mut notes);
    // placa rămâne doar dacă mai prinde ceva în afară de reazem
    if !slid.is_empty() && slid.len() + 1 == members.len() {
        plate = None;
        members[bearing].group = None;
    }

    // grinda trecută printre piesele stâlpului (sau invers) nu stă pe el
    let rest = post_rest(&incident(inp, n), plane, &parts, &inc, seats)
        .filter(|(post, _)| !(slid.contains(post) || (*post == bearing && !slid.is_empty())));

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
                    let p = match &rest {
                        Some((post, down)) if *post == mi => {
                            down.iter().map(|x| -end_force(inp, case, x).0[2]).sum()
                        }
                        _ => 0.0,
                    };
                    if mi == bearing {
                        return MemberForces {
                            p,
                            ..Default::default()
                        };
                    }
                    let mut fsum = [0.0; 3];
                    let mut msum = [0.0; 3];
                    for &ix in &parts[mi] {
                        let x = &inc[ix];
                        let (f, m) = end_force(inp, case, x);
                        fsum = add3(fsum, f);
                        msum = add3(msum, m);
                    }
                    let (s, c) = m.angle_deg.to_radians().sin_cos();
                    let e = add3(scale3(u, c), scale3(w, s));
                    let pe = add3(scale3(u, -s), scale3(w, c));
                    oop_max = oop_max.max(dot3(fsum, nrm).abs());
                    MemberForces {
                        n: dot3(fsum, e),
                        v: dot3(fsum, pe),
                        m: dot3(msum, nrm),
                        p,
                    }
                })
                .collect()
        })
        .collect();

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
    let rods = match (slid.is_empty(), slid.len() + 1 == members.len()) {
        (true, _) => String::new(),
        (false, true) => "buloane M12 prin toate piesele".into(),
        (false, false) => "buloane M12 prin piesele intercalate, la rest ".into(),
    };
    notes.push(format!(
        "Tijele sunt propuse ({rods}{}), nu dimensionate; ajustează numărul și distanțele. Capetele pieselor sunt estimate.",
        match kind {
            _ if slid.len() + 1 == members.len() => "",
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
                rest: rest.map(|(post, _)| PostRest { post, k_c90: 1.0 }),
            },
            actions: an.actions.clone(),
            forces,
            direct: vec![],
            others: vec![],
        },
        notes,
    })
}

// ---- toate îmbinările structurii, pe grupuri de noduri identice ----

/// Un nod al structurii, în planul în care se face îmbinarea.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JointPlace {
    pub node: usize,
    pub normal: V3,
    /// Cu cât se rotesc piesele din `joint` în planul acestui nod [°]
    pub turn: f64,
}

/// Noduri cu aceleași eforturi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLoads {
    pub places: Vec<JointPlace>,
    /// `forces[acțiune][piesă]`, în ordinea pieselor din `joint`
    pub forces: Vec<Vec<MemberForces>>,
}

/// O îmbinare care se repetă în structură: aceleași secțiuni, la aceleași unghiuri (rotite sau
/// oglindite), cu eforturile fiecărui nod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointGroup {
    /// Amprenta geometriei: aceeași = îmbinarea se poate păstra
    pub key: String,
    /// Planul nodului e vertical (stâlp, grindă, contrafișă), nu înclinat sau orizontal
    pub vertical: bool,
    /// Primul nod al grupului, cu eforturile lui
    pub joint: NodeFromModel,
    pub loads: Vec<JointLoads>,
}

/// Planele în care se detaliază nodul: întâi cele verticale, apoi cele cu mai multe bare, până
/// când fiecare bară e prinsă într-unul. Barele `seated` (căpriori așezați pe pane) au îmbinarea
/// lor (`crate::joints::seat`) și nu intră aici.
fn detail_planes(inp: &Structure3dInput, n: usize, seated: &OnPurlin) -> Vec<NodePlane> {
    let mut planes = structure_node_planes(inp, n);
    if seated.all().next().is_some() {
        let dirs: Vec<(usize, V3)> = incident(inp, n).iter().map(|x| (x.bar, x.d)).collect();
        let dir = |b: usize| dirs.iter().find(|x| x.0 == b).map(|x| x.1);
        let upright = |b: usize| dir(b).is_some_and(|d| d[2].abs() > 0.99);
        planes.retain_mut(|p| {
            let mut off: Vec<usize> = seated.alone.iter().flat_map(|s| s.1.clone()).collect();
            for (purlin, bars) in &seated.tied {
                if p.bars.contains(purlin) {
                    off.extend(bars);
                } else if p.bars.iter().any(|b| bars.contains(b)) {
                    // stau pe pană, iar pana pe stâlp
                    off.extend(p.bars.iter().filter(|&&b| upright(b)));
                }
            }
            p.bars.retain(|b| !off.contains(b));
            let names: Vec<String> = p.bars.iter().map(|&k| bar_name(inp, k)).collect();
            let what = p.label.split(':').next().unwrap_or_default();
            p.label = format!("{what}: {}", names.join(", "));
            // rămân cel puțin două bare care nu sunt în prelungire
            let Some(first) = p.bars.first().and_then(|&b| dir(b)) else {
                return false;
            };
            p.bars
                .iter()
                .filter_map(|&b| dir(b))
                .any(|d| norm3(cross3(first, d)) > 0.05)
        });
    }
    let vertical = |p: &NodePlane| p.normal[2].abs() < 1e-3;
    planes.sort_by_key(|p| (!vertical(p), std::cmp::Reverse(p.bars.len())));
    let mut held: Vec<usize> = Vec::new();
    planes.retain(|p| {
        let new = p.bars.iter().any(|b| !held.contains(b));
        if new {
            held.extend(&p.bars);
        }
        new
    });
    planes
}

/// Unghiul adus în [0, p), cu zero și p considerate egale.
fn fold(a: f64, p: f64) -> f64 {
    let r = a.rem_euclid(p);
    if p - r < 0.02 {
        0.0
    } else {
        r
    }
}

/// Pune piesele în ordinea canonică (reazemul, apoi trigonometric de la el) și întoarce amprenta
/// geometriei, cu unghiul de la care se măsoară. Nodurile identice, și rotite, ajung cu aceeași
/// amprentă și aceeași ordine.
fn canonical(j: &mut NodeFromModel) -> (String, f64) {
    let NodeAnalysisInput { spec, forces, .. } = &mut j.input;
    let bearing = spec.bearing;
    let base0 = spec.members[bearing].angle_deg;
    // reazemul continuu n-are capăt: ambele sensuri sunt la fel de bune
    let bases = if spec.members[bearing].continuous {
        vec![base0, base0 + 180.0]
    } else {
        vec![base0]
    };
    let view = |base: f64| {
        let mut order: Vec<(bool, i64, usize, f64)> = spec
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let period = if m.continuous { 180.0 } else { 360.0 };
                let rel = fold(m.angle_deg - base, period);
                (i != bearing, (rel * 10.0 + 0.137).round() as i64, i, rel)
            })
            .collect();
        order.sort_by_key(|o| (o.0, o.1));
        let key: Vec<String> = order
            .iter()
            .map(|&(_, a, i, _)| {
                let m = &spec.members[i];
                format!(
                    "{:?} {:.0}x{:.0}{} {a} {}{:.0}",
                    m.material,
                    m.b,
                    m.h,
                    if m.split() {
                        format!(" {}/{:.0}", m.pieces, m.gap)
                    } else {
                        String::new()
                    },
                    if m.continuous { "c" } else { "" },
                    m.end
                )
            })
            .collect();
        (key.join("; "), base, order)
    };
    let mut best = view(bases[0]);
    for &b in &bases[1..] {
        let v = view(b);
        if v.0 < best.0 {
            best = v;
        }
    }
    let (key, base, order) = best;
    // piesele continue își iau sensul din ordinea canonică; N și V se întorc cu ele
    let turned: Vec<bool> = order
        .iter()
        .map(|&(_, _, i, rel)| (spec.members[i].angle_deg - base - rel).to_radians().cos() < 0.0)
        .collect();
    spec.members = order
        .iter()
        .zip(&turned)
        .map(|(&(_, _, i, _), &t)| {
            let mut m = spec.members[i].clone();
            if t {
                m.angle_deg += if m.angle_deg > 0.0 { -180.0 } else { 180.0 };
            }
            m
        })
        .collect();
    for row in forces.iter_mut() {
        *row = order
            .iter()
            .zip(&turned)
            .map(|(&(_, _, i, _), &t)| {
                let f = row[i];
                let s = if t { -1.0 } else { 1.0 };
                MemberForces {
                    n: s * f.n,
                    v: s * f.v,
                    m: f.m,
                    p: f.p,
                }
            })
            .collect();
    }
    if let Some(r) = &mut spec.rest {
        r.post = order.iter().position(|o| o.2 == r.post).unwrap_or(0);
    }
    let on = if spec.rest.is_some() {
        " pe stâlp"
    } else {
        ""
    };
    // reazemul e acum primul
    spec.bearing = 0;
    for m in &mut spec.members {
        if let Some(g) = &mut m.group {
            if let Link::Timber { target, .. } = &mut g.link {
                *target = 0;
            }
        }
    }
    (format!("{:?} {key}{on}", spec.service_class), base)
}

/// Toate îmbinările structurii, cu alcătuirea `kind`, grupate pe noduri identice. Nodurile unde
/// se întâlnesc mai multe plane au câte o îmbinare în fiecare plan necesar.
pub fn structure_joints(
    inp: &Structure3dInput,
    kind: Node3dKind,
) -> Result<Vec<JointGroup>, String> {
    /// Eforturi mai apropiate de atât [kN, kNm] sunt aceleași
    const SAME: f64 = 0.005;
    let an = analyze_structure3d(&first_order(inp)).map_err(|e| e.to_string())?;
    let mut out: Vec<JointGroup> = Vec::new();
    // unghiul de bază al primului nod din fiecare grup
    let mut bases: Vec<f64> = Vec::new();
    let carriers = surface_carriers(inp);
    for n in 0..inp.nodes.len() {
        let seats = on_purlin(inp, &carriers, n);
        for plane in detail_planes(inp, n, &seats) {
            let vertical = plane.normal[2].abs() < 1e-3;
            // și din spate: nodurile simetrice sunt aceeași îmbinare
            let mut best: Option<(String, f64, NodePlane, NodeFromModel)> = None;
            for side in [plane.clone(), plane.flipped()] {
                let Ok(mut j) = node_in_plane(inp, &an, n, &side, kind, &seats) else {
                    continue;
                };
                let (key, base) = canonical(&mut j);
                if best.as_ref().is_none_or(|b| key < b.0) {
                    best = Some((key, base, side, j));
                }
            }
            let Some((key, base, side, joint)) = best else {
                continue;
            };
            let place = |first: f64| JointPlace {
                node: n,
                normal: side.normal,
                turn: (base - first + 180.0).rem_euclid(360.0) - 180.0,
            };
            let forces = joint.input.forces.clone();
            let Some(k) = out
                .iter()
                .position(|g| g.key == key && g.vertical == vertical)
            else {
                bases.push(base);
                out.push(JointGroup {
                    key,
                    vertical,
                    joint,
                    loads: vec![JointLoads {
                        places: vec![place(base)],
                        forces,
                    }],
                });
                continue;
            };
            let (g, place) = (&mut out[k], place(bases[k]));
            let same = |l: &JointLoads| {
                l.forces
                    .iter()
                    .flatten()
                    .zip(forces.iter().flatten())
                    .all(|(a, b)| {
                        (a.n - b.n).abs() < SAME
                            && (a.v - b.v).abs() < SAME
                            && (a.m - b.m).abs() < SAME
                            && (a.p - b.p).abs() < SAME
                    })
            };
            match g.loads.iter_mut().find(|l| same(l)) {
                Some(l) => l.places.push(place),
                None => g.loads.push(JointLoads {
                    places: vec![place],
                    forces,
                }),
            }
        }
    }
    // grupul are o singură listă de acțiuni: extremele oricăruia dintre nodurile lui
    for g in &mut out {
        let all: Vec<_> = g.loads.iter().map(|l| efforts(&l.forces)).collect();
        let keep = extreme_cases(inp.actions.len(), &g.joint.input.actions, &all);
        pick(&mut g.joint.input.actions, &keep);
        pick(&mut g.joint.input.forces, &keep);
        for l in &mut g.loads {
            pick(&mut l.forces, &keep);
        }
    }
    Ok(out)
}
