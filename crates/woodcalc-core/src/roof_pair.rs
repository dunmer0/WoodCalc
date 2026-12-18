//! Perechea de căpriori articulați între ei la coamă (fără pană de coamă), cu clești opționali.
//!
//! Cele două ape se rezolvă împreună ca un cadru plan: căpriorul din stânga, căpriorul din
//! dreapta (oglindit), articulația de la coamă și, dacă există, cleștele dintre nodurile de la
//! pana intermediară. Din cadru se iau, pe fiecare acțiune, forțele de legătură (forța din
//! articulația de la coamă și forța din clește), care se pun apoi ca forțe concentrate pe fiecare
//! căprior calculat separat. Fiind un calcul liniar, eforturile și deplasările fiecărui căprior
//! sunt exact cele din cadru, iar combinațiile CR 0 și verificările EC5 rămân cele de la grinzi.

use wc_actions::Action;
use wc_common::units::{in_kn, kn, m, Length};
use wc_ec5::MemberDesign;
use wc_statics::{
    solve, BeamLoad, BeamModel, Frame, LoadCase, LoadDirection, Member, MemberLoad, Node, Stiffness,
};

use crate::beam_analysis::{
    analyze_prepared, prepare_beam, AnalysisError, BeamAnalysis, BeamAnalysisInput, ElementLoad,
    LoadSpec,
};

/// Rezultatul perechii de căpriori.
pub struct PairOutput {
    pub left: BeamAnalysis,
    pub right: BeamAnalysis,
    /// Forța din fiecare rând de clești, pe acțiuni (din `left.actions`) [kN, pozitiv = întindere]
    pub collar_n: Vec<Vec<f64>>,
    /// Lungimea fiecărui rând de clești [m]
    pub collar_length: Vec<f64>,
    /// Reacțiunea orizontală la cosoroaba din stânga și din dreapta, pe acțiuni [kN]
    /// (pozitiv = spre exteriorul clădirii, adică împingere)
    pub plate_h: Vec<[f64; 2]>,
    /// Forța primită de căpriorul din stânga în articulația de la coamă, pe acțiuni, în axe
    /// globale [kN]: (orizontal, + spre dreapta; vertical, + în sus)
    pub ridge: Vec<[f64; 2]>,
}

fn stiffness(d: &MemberDesign) -> Stiffness {
    let p = d.material.props();
    Stiffness {
        e: p.e0_mean,
        g: p.g_mean,
        area: d.section.area(),
        inertia: d.section.i_y(),
    }
}

/// Acțiunile încărcate pe o parte trebuie să apară și pe cealaltă (cu încărcare nulă),
/// ca listele de acțiuni ale celor doi căpriori să fie identice.
fn pad_actions(a: &mut BeamAnalysisInput, b: &BeamAnalysisInput) {
    for l in &b.element.loads {
        if !a.element.loads.iter().any(|x| x.action == l.action) {
            a.element.loads.push(ElementLoad {
                action: l.action,
                load: LoadSpec::Line {
                    value: 0.0,
                    direction: LoadDirection::GravityLength,
                },
            });
        }
    }
}

pub(crate) fn mirror_load(l: MemberLoad) -> MemberLoad {
    // în oglindă, încărcările perpendiculare pe bară și cele orizontale își schimbă semnul
    // față de axele locale ale barei oglindite; cele gravitaționale rămân la fel
    let flip =
        |d: LoadDirection| matches!(d, LoadDirection::Perpendicular | LoadDirection::Horizontal);
    match l {
        MemberLoad::Distributed {
            q_start,
            q_end,
            a,
            b,
            direction,
        } if flip(direction) => MemberLoad::Distributed {
            q_start: -q_start,
            q_end: -q_end,
            a,
            b,
            direction,
        },
        MemberLoad::Point {
            force,
            at,
            direction,
        } if flip(direction) => MemberLoad::Point {
            force: -force,
            at,
            direction,
        },
        other => other,
    }
}

/// Unde se taie o bară pentru un nod nou: (bara, distanța de la nodul i, nodul nou).
#[derive(Clone, Copy)]
struct Split {
    member: usize,
    at: f64,
    new_member: usize,
}

/// Împarte încărcările barei tăiate între cele două bucăți.
fn split_loads(lc: LoadCase, sp: Option<Split>) -> LoadCase {
    let Some(sp) = sp else { return lc };
    let mut out = LoadCase {
        member_loads: Vec::new(),
        nodal_loads: lc.nodal_loads,
    };
    for (mi, ld) in lc.member_loads {
        if mi != sp.member {
            out.member_loads.push((mi, ld));
            continue;
        }
        match ld {
            MemberLoad::Point {
                force,
                at,
                direction,
            } => {
                if at.value <= sp.at + 1e-9 {
                    out.member_loads.push((mi, ld));
                } else {
                    out.member_loads.push((
                        sp.new_member,
                        MemberLoad::Point {
                            force,
                            at: m(at.value - sp.at),
                            direction,
                        },
                    ));
                }
            }
            MemberLoad::Distributed {
                q_start,
                q_end,
                a,
                b,
                direction,
            } => {
                let (a, b) = (a.value, b.map(|b| b.value));
                // capătul `None` = până la capătul barei: rămâne așa pe bucata a doua
                let b_val = b.unwrap_or(f64::INFINITY);
                let q_at = |x: f64| {
                    if b.is_none() || (b_val - a).abs() < 1e-12 {
                        q_start
                    } else {
                        q_start + (q_end - q_start) * ((x - a) / (b_val - a))
                    }
                };
                if a < sp.at - 1e-9 {
                    let e = b_val.min(sp.at);
                    out.member_loads.push((
                        mi,
                        MemberLoad::Distributed {
                            q_start,
                            q_end: if b.is_none() { q_start } else { q_at(e) },
                            a: m(a),
                            b: Some(m(e)),
                            direction,
                        },
                    ));
                }
                if b_val > sp.at + 1e-9 {
                    let s0 = a.max(sp.at);
                    out.member_loads.push((
                        sp.new_member,
                        MemberLoad::Distributed {
                            q_start: if b.is_none() { q_start } else { q_at(s0) },
                            q_end,
                            a: m(s0 - sp.at),
                            b: b.map(|b| m(b - sp.at)),
                            direction,
                        },
                    ));
                }
            }
        }
    }
    out
}

/// `left` și `right` sunt căpriorii în coordonatele proprii (x de la streașină spre coamă);
/// modelele lor trebuie să aibă aceeași geometrie. `collar` = cleștele și abscisa lui
/// (pe orizontală, de la capătul din stânga al modelului căpriorului).
pub fn analyze_pair(
    mut left: BeamAnalysisInput,
    mut right: BeamAnalysisInput,
    collars: &[(&MemberDesign, f64)],
) -> Result<PairOutput, AnalysisError> {
    let l0 = left.clone();
    pad_actions(&mut left, &right);
    pad_actions(&mut right, &l0);
    let mut prep_l = prepare_beam(&left)?;
    let mut prep_r = prepare_beam(&right)?;
    if prep_l.actions.len() != prep_r.actions.len()
        || prep_l
            .actions
            .iter()
            .zip(&prep_r.actions)
            .any(|(a, b)| a.name != b.name)
    {
        return Err(AnalysisError::PairMismatch);
    }
    let actions: Vec<Action> = prep_l.actions.clone();
    let beam: &BeamModel = &left.element.beam;

    // ---------- cadrul cu cele două ape ----------
    let mut fl = beam.to_frame(crate::beam_analysis::element_stiffness(&left.element)?)?;
    let ridge = fl.nodes.len() - 1;
    let xr = fl.nodes[ridge].x;
    let support_nodes = beam.support_nodes();
    let plate = support_nodes[0];
    // nodul cleștelui: un nod existent sau unul nou, prin tăierea barei
    let parts = beam.parts();
    let cos = beam.slope_deg.to_radians().cos();
    let mut split: Option<Split> = None;
    let mut collar_nodes = Vec::new();
    for &(_, xc) in collars {
        let node = {
            {
                let node_x: Vec<f64> = std::iter::once(0.0)
                    .chain(parts.iter().map(|p| (p.x_start + p.projected).value))
                    .collect();
                if let Some(n) = node_x.iter().position(|&x| (x - xc).abs() < 1e-6) {
                    Some(n)
                } else {
                    if split.is_some() {
                        // un singur rând de clești poate tăia o bară (celălalt e într-un nod existent)
                        return Err(AnalysisError::PairMismatch);
                    }
                    let pi = parts
                        .iter()
                        .position(|p| xc > p.x_start.value && xc < (p.x_start + p.projected).value)
                        .ok_or(AnalysisError::PairMismatch)?;
                    let mi = parts[pi].member;
                    let at = (xc - parts[pi].x_start.value) / cos;
                    let (ni, nj) = (fl.members[mi].i, fl.members[mi].j);
                    let (a, b) = (fl.nodes[ni], fl.nodes[nj]);
                    let len = ((b.x - a.x).value.powi(2) + (b.z - a.z).value.powi(2)).sqrt();
                    let t = at / len;
                    fl.nodes
                        .push(Node::new(a.x + (b.x - a.x) * t, a.z + (b.z - a.z) * t));
                    let nn = fl.nodes.len() - 1;
                    let mut second = fl.members[mi].clone();
                    second.i = nn;
                    second.hinge_i = false;
                    second.hinges = fl.members[mi]
                        .hinges
                        .iter()
                        .filter(|&&h| h > at + 1e-9)
                        .map(|h| h - at)
                        .collect();
                    let first = &mut fl.members[mi];
                    first.j = nn;
                    first.hinge_j = false;
                    first.hinges.retain(|&h| h < at - 1e-9);
                    fl.members.push(second);
                    split = Some(Split {
                        member: mi,
                        at,
                        new_member: fl.members.len() - 1,
                    });
                    Some(nn)
                }
            }
        };
        collar_nodes.push(node.expect("nodul cleștelui"));
    }
    if collar_nodes.contains(&ridge) {
        return Err(AnalysisError::PairMismatch);
    }
    let nl = fl.nodes.len();
    // nodurile din dreapta: oglindite față de coamă; coama e comună
    let map_r = |n: usize| if n == ridge { ridge } else { nl + n };
    let mut nodes = fl.nodes.clone();
    for nd in &fl.nodes {
        nodes.push(Node::new(xr * 2.0 - nd.x, nd.z));
    }
    let mut members: Vec<Member> = fl.members.clone();
    // articulația de la coamă: pe bara din stânga care ajunge la coamă
    let top_left = members
        .iter()
        .position(|mb| mb.j == ridge)
        .expect("bara de la coamă");
    members[top_left].hinge_j = true;
    let off = members.len();
    for mb in &fl.members {
        let mut r = mb.clone();
        r.i = map_r(mb.i);
        r.j = map_r(mb.j);
        members.push(r);
    }
    let collar_members: Vec<usize> = collar_nodes
        .iter()
        .zip(collars)
        .map(|(&cn, (cd, _))| {
            let st = stiffness(cd);
            members.push(Member {
                i: cn,
                j: map_r(cn),
                e: st.e,
                g: st.g,
                area: st.area,
                inertia: st.inertia,
                shear_factor: 5.0 / 6.0,
                hinge_i: true,
                hinge_j: true,
                hinges: vec![],
            });
            members.len() - 1
        })
        .collect();
    let mut supports = Vec::new();
    for s in fl.supports.iter().filter(|s| s.node != ridge) {
        supports.push(*s);
    }
    let n_left_sup = supports.len();
    for s in fl.supports.iter().filter(|s| s.node != ridge) {
        let mut r = *s;
        r.node = map_r(s.node);
        // cu clește, cosoroaba din dreapta nu preia forțe orizontale (împingerea o ia cleștele)
        if s.node == plate && !collars.is_empty() {
            r.ux = false;
        }
        supports.push(r);
    }
    // copia oglindită a nodului de la coamă nu e folosită (coama e comună): se blochează
    supports.push(wc_statics::Support::fixed(nl + ridge));
    let plate_l = supports
        .iter()
        .position(|s| s.node == plate)
        .expect("cosoroaba din stânga");
    let plate_r = n_left_sup
        + supports[n_left_sup..]
            .iter()
            .position(|s| s.node == map_r(plate))
            .expect("cosoroaba din dreapta");
    let frame = Frame {
        nodes,
        members,
        supports,
        segments: fl.segments,
    };
    let (ex, ez) = {
        let a = frame.nodes[frame.members[top_left].i];
        let b = frame.nodes[ridge];
        let (dx, dz) = ((b.x - a.x).value, (b.z - a.z).value);
        let len = (dx * dx + dz * dz).sqrt();
        ((dx / len, dz / len), (-dz / len, dx / len))
    };

    let x_top: Length = beam
        .parts()
        .iter()
        .map(|p| p.projected)
        .fold(m(0.0), |a, b| a + b);
    let collar_length: Vec<f64> = collar_nodes
        .iter()
        .map(|&cn| 2.0 * (xr - frame.nodes[cn].x).value)
        .collect();

    let mut collar_n: Vec<Vec<f64>> = vec![Vec::with_capacity(actions.len()); collars.len()];
    let mut plate_h = Vec::with_capacity(actions.len());
    let mut ridge_f = Vec::with_capacity(actions.len());
    for a in 0..actions.len() {
        let ll = split_loads(beam.load_case(&prep_l.per_action[a])?, split);
        let lr = split_loads(beam.load_case(&prep_r.per_action[a])?, split);
        let mut lc = LoadCase {
            member_loads: ll.member_loads.clone(),
            nodal_loads: vec![],
        };
        for (mi, ld) in lr.member_loads {
            lc.member_loads.push((mi + off, mirror_load(ld)));
        }
        let res = solve(&frame, &lc)?;
        // forța pe care o primește căpriorul din stânga în articulația de la coamă
        let st = res.members[top_left].stations.last().expect("stații");
        let (n, v) = (in_kn(st.n), in_kn(st.v));
        let fx = n * ex.0 - v * ez.0;
        let fz = n * ex.1 - v * ez.1;
        ridge_f.push([fx, fz]);
        let c: Vec<f64> = collar_members
            .iter()
            .map(|&cm| in_kn(res.members[cm].stations[0].n))
            .collect();
        for (k, ck) in c.iter().enumerate() {
            collar_n[k].push(*ck);
        }
        // împingerea = forța cu care căpriorul apasă cosoroaba spre exterior
        plate_h.push([
            in_kn(res.reactions[plate_l].fx),
            -in_kn(res.reactions[plate_r].fx),
        ]);
        // forțele de legătură pe fiecare căprior, în coordonatele lui
        // stânga: (fx, fz) la coamă; dreapta: −(fx, fz) oglindit = (fx, −fz)
        for (prep, gx, gz) in [(&mut prep_l, fx, fz), (&mut prep_r, fx, -fz)] {
            prep.per_action[a].push(BeamLoad::Point {
                p: kn(gx),
                x: x_top,
                direction: LoadDirection::Horizontal,
            });
            prep.per_action[a].push(BeamLoad::Point {
                p: kn(-gz),
                x: x_top,
                direction: LoadDirection::GravityLength,
            });
            for (ck, (_, xc)) in c.iter().zip(collars) {
                prep.per_action[a].push(BeamLoad::Point {
                    p: kn(*ck),
                    x: m(*xc),
                    direction: LoadDirection::Horizontal,
                });
            }
        }
    }
    let left_res = analyze_prepared(&left.element, prep_l)?;
    let right_res = analyze_prepared(&right.element, prep_r)?;
    Ok(PairOutput {
        left: left_res,
        right: right_res,
        collar_n,
        collar_length,
        plate_h,
        ridge: ridge_f,
    })
}
