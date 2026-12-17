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
    /// Forța din clește pe fiecare acțiune (din `left.actions`) [kN, pozitiv = întindere]
    pub collar_n: Option<Vec<f64>>,
    /// Lungimea cleștelui [m]
    pub collar_length: f64,
    /// Reacțiunea orizontală la cosoroaba din stânga și din dreapta, pe acțiuni [kN]
    /// (pozitiv = spre exteriorul clădirii, adică împingere)
    pub plate_h: Vec<[f64; 2]>,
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

fn mirror_load(l: MemberLoad) -> MemberLoad {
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

/// `left` și `right` sunt căpriorii în coordonatele proprii (x de la streașină spre coamă);
/// modelele lor trebuie să aibă aceeași geometrie. `collar` = cleștele la primul reazem
/// intermediar (pana intermediară).
pub fn analyze_pair(
    mut left: BeamAnalysisInput,
    mut right: BeamAnalysisInput,
    collar: Option<&MemberDesign>,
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
    let fl = beam.to_frame(stiffness(&left.element.member))?;
    let nl = fl.nodes.len();
    let ridge = nl - 1;
    let xr = fl.nodes[ridge].x;
    let support_nodes = beam.support_nodes();
    let plate = support_nodes[0];
    let collar_node = collar.and_then(|_| support_nodes.get(1).copied());
    if collar.is_some() && collar_node.is_none_or(|n| n == ridge) {
        return Err(AnalysisError::PairMismatch);
    }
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
    let collar_member = collar_node.map(|cn| {
        let st = stiffness(collar.expect("clește"));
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
    });
    let mut supports = Vec::new();
    for s in fl.supports.iter().filter(|s| s.node != ridge) {
        supports.push(*s);
    }
    let n_left_sup = supports.len();
    for s in fl.supports.iter().filter(|s| s.node != ridge) {
        let mut r = *s;
        r.node = map_r(s.node);
        // cu clește, cosoroaba din dreapta nu preia forțe orizontale (împingerea o ia cleștele)
        if s.node == plate && collar.is_some() {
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
    let x_collar: Option<Length> = collar_node.map(|cn| {
        beam.parts()
            .iter()
            .take(cn)
            .map(|p| p.projected)
            .fold(m(0.0), |a, b| a + b)
    });
    let collar_length = collar_node
        .map(|cn| 2.0 * (xr - frame.nodes[cn].x).value)
        .unwrap_or(0.0);

    let mut collar_n = Vec::with_capacity(actions.len());
    let mut plate_h = Vec::with_capacity(actions.len());
    for a in 0..actions.len() {
        let ll = beam.load_case(&prep_l.per_action[a])?;
        let lr = beam.load_case(&prep_r.per_action[a])?;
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
        let c = collar_member.map(|cm| in_kn(res.members[cm].stations[0].n));
        collar_n.push(c.unwrap_or(0.0));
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
            if let (Some(c), Some(xc)) = (c, x_collar) {
                prep.per_action[a].push(BeamLoad::Point {
                    p: kn(c),
                    x: xc,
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
        collar_n: collar.map(|_| collar_n),
        collar_length,
        plate_h,
    })
}
