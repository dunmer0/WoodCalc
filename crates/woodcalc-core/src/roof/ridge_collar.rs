//! Scaunul cu pop de coamă pe clește: cadrul plan format din căpriorii scaunului, clește și
//! popi, forțele din el și verificarea cleștelui.

use crate::beam_analysis::{self_weight_of, AnalysisError, BeamAnalysis};
use crate::joints::sill::check_post_on_sill;
use crate::workflows::{check_element_with_actions, ElementWithActions};
use wc_actions::lookup::position_named;
use wc_common::units::{in_kn, in_kn_per_m, in_knm, in_mm, kn, m};
use wc_ec5::{DesignForces, MemberDesign, Stability};

use super::*;

/// Cadrul transversal al unui scaun cu popul de coamă pe clește: căpriorii perechii de la scaun
/// (continui peste pana intermediară, articulați la coamă), cleștele prins articulat de căpriori la
/// nivelul penelor intermediare, popul de coamă articulat pe mijlocul cleștelui, popii penelor
/// intermediare. Reazeme: cosoroaba stângă fixă, cea dreaptă simplă (împingerea o ia cleștele),
/// popii articulați jos. Se încarcă cu 1 kN vertical la coamă: forța penei de coamă se împarte
/// între pop (care încovoaie cleștele) și căpriori (triunghi cu cleștele ca tirant).
struct CollarFrameUnit {
    n_collar: f64,
    m_collar: f64,
    v_collar: f64,
    post_share: f64,
    rafter_n: f64,
    /// Momentul maxim în căpriorul scaunului și forța axială în aceeași secțiune
    rafter_m: f64,
    rafter_n_at_m: f64,
    /// Reacțiunea verticală în jos la baza fiecărui pop intermediar [kN]
    purlin_post: f64,
    /// Forța pe cosoroabă (căpriorii articulați pe ambele cosoroabe): spre exterior, în jos [kN]
    wall_h: f64,
    wall_v: f64,
}

/// Cota axei cleștelui de sub popul de coamă deasupra axei penei intermediare [m].
pub fn ridge_collar_offset(inp: &PurlinRoofInput) -> f64 {
    inp.geometry.ridge_collar_offset.unwrap_or_else(|| {
        (in_mm(inp.members.purlin.section.h) + in_mm(inp.members.collar.section.h)) / 2000.0
    })
}

fn collar_frame_unit(
    inp: &PurlinRoofInput,
    px: f64,
    post_h: f64,
) -> Result<CollarFrameUnit, RoofError> {
    use wc_statics::{solve, Frame, LoadCase, Member, NodalLoad, Node, Support};
    let g = &inp.geometry;
    let (half, l) = (g.half(), g.span);
    let hp = g.rise_at(px);
    let hr = g.rise_at(half);
    // cleștele prins de căpriori puțin deasupra penei
    let hc = hp + ridge_collar_offset(inp).max(0.02);
    let xc = hc / g.tan();
    if xc >= half - 0.05 {
        return Err(geo_err(
            "cleștele de sub popul de coamă iese peste coamă; micșorează cota lui",
        ));
    }
    let nodes = vec![
        Node::new(m(0.0), m(0.0)),
        Node::new(m(px), m(hp)),
        Node::new(m(half), m(hr)),
        Node::new(m(l - px), m(hp)),
        Node::new(m(l), m(0.0)),
        Node::new(m(half), m(hc)),
        Node::new(m(px), m(hp - post_h)),
        Node::new(m(l - px), m(hp - post_h)),
        Node::new(m(xc), m(hc)),
        Node::new(m(l - xc), m(hc)),
    ];
    let bar = |i, j, d: &MemberDesign, hi: bool, hj: bool| {
        let p = d.material.props();
        Member {
            i,
            j,
            e: p.e0_mean,
            g: p.g_mean,
            area: d.section.area(),
            inertia: d.section.i_y(),
            shear_factor: 5.0 / 6.0,
            hinge_i: hi,
            hinge_j: hj,
            hinges: vec![],
        }
    };
    let (r, c, p) = (&inp.members.rafter, &inp.members.collar, &inp.members.post);
    let members = vec![
        bar(0, 1, r, false, false),
        bar(1, 8, r, false, false),
        bar(8, 2, r, false, true),
        bar(2, 9, r, false, false),
        bar(9, 3, r, false, false),
        bar(3, 4, r, false, false),
        bar(8, 5, c, true, false),
        bar(5, 9, c, false, true),
        bar(5, 2, p, true, true),
        bar(6, 1, p, true, true),
        bar(7, 3, p, true, true),
    ];
    let frame = Frame {
        nodes,
        members,
        supports: vec![
            Support::pinned(0),
            Support::roller(4),
            Support::pinned(6),
            Support::pinned(7),
        ],
        segments: 10,
    };
    let lc = LoadCase {
        member_loads: vec![],
        nodal_loads: vec![NodalLoad {
            node: 2,
            fx: kn(0.0),
            fz: kn(-1.0),
            my: wc_common::units::knm(0.0),
        }],
    };
    let res = solve(&frame, &lc).map_err(|e| RoofError::Analysis(AnalysisError::Statics(e)))?;
    // pentru cosoroabe: aceleași căpriori, articulați pe ambele cosoroabe (preiau și împingerea)
    let mut frame2 = frame.clone();
    frame2.supports[1] = Support::pinned(4);
    let res2 = solve(&frame2, &lc).map_err(|e| RoofError::Analysis(AnalysisError::Statics(e)))?;
    let (wall_h, wall_v) = res2
        .reactions
        .iter()
        .find(|r| r.node == 0)
        .map(|r| (in_kn(r.fx), in_kn(r.fz)))
        .unwrap_or((0.0, 0.0));
    let st = |k: usize| res.members[k].stations.iter();
    let (mut n_c, mut m_c, mut v_c) = (0.0f64, 0.0f64, 0.0f64);
    for k in [6, 7] {
        for s in st(k) {
            n_c = in_kn(s.n);
            if in_knm(s.m).abs() > m_c.abs() {
                m_c = in_knm(s.m);
            }
            v_c = v_c.max(in_kn(s.v).abs());
        }
    }
    let post_n = st(8).map(|s| in_kn(s.n)).next().unwrap_or(0.0);
    let rafter_n = st(2).map(|s| in_kn(s.n)).fold(0.0f64, |a, b| a.min(b));
    let (mut rafter_m, mut rafter_n_at_m) = (0.0f64, 0.0f64);
    for k in [0, 1, 2] {
        for s in st(k) {
            if in_knm(s.m).abs() > rafter_m.abs() {
                rafter_m = in_knm(s.m);
                rafter_n_at_m = in_kn(s.n);
            }
        }
    }
    let purlin_post = res
        .reactions
        .iter()
        .find(|r| r.node == 6)
        .map(|r| in_kn(r.fz))
        .unwrap_or(0.0);
    Ok(CollarFrameUnit {
        n_collar: n_c,
        m_collar: m_c,
        v_collar: v_c,
        post_share: -post_n,
        rafter_n,
        rafter_m,
        rafter_n_at_m,
        purlin_post,
        wall_h,
        wall_v,
    })
}

/// Fiecare pop de coamă reazemă la mijlocul unui clește prins de căpriorii scaunului; forța lui se
/// împarte după cadrul scaunului (`collar_frame_unit`). Popii penelor intermediare primesc
/// reacțiunile cadrului (pe acțiuni) și se reverifică (cu talpa de sub ei).
pub(super) fn ridge_collars(
    inp: &PurlinRoofInput,
    purlins: &mut [PurlinResult],
    layout: &RoofLayout,
    rafter: &BeamAnalysis,
    rafter_member: &MemberDesign,
) -> Result<RidgeCollar, RoofError> {
    let g = &inp.geometry;
    let px = g.purlin_x.unwrap_or(0.0);
    let span = g.span - 2.0 * (px + ridge_collar_offset(inp).max(0.02) / g.tan());
    if span < 0.3 {
        return Err(geo_err(
            "penele intermediare sunt prea apropiate pentru clește",
        ));
    }
    let ridge = purlins.len() - 1;
    let post_h = purlins
        .first()
        .and_then(|p| p.posts.first())
        .map_or(g.rise_at(px), |a| a.length);
    let u = collar_frame_unit(inp, px, post_h)?;
    let ridge_actions = purlins[ridge].analysis.actions.clone();
    let mut member = inp.members.collar.clone();
    let user = member.stability;
    // cleștele dublu prinde popul la mijloc: din plan și la deversare e ținut acolo
    member.stability = Stability {
        l_ef_y: user.l_ef_y.or(Some(m(span))),
        l_ef_z: user.l_ef_z.or(Some(m(span / 2.0))),
        l_ef_ltb: user.l_ef_ltb.or(Some(m(span / 2.0))),
        ..user
    };
    let sw = in_kn_per_m(self_weight_of(&inp.members.collar));
    let perm = first_permanent(&ridge_actions);
    let mut best: Option<RidgeCollar> = None;
    // pentru cosoroabe: forța cea mai mare de la un pop de coamă, pe fiecare acțiune
    let mut p_env = vec![0.0f64; ridge_actions.len()];
    for post in &purlins[ridge].posts {
        for (k, n) in post.n_per_action.iter().enumerate() {
            if n.abs() > p_env[k].abs() {
                p_env[k] = -n;
            }
        }
    }
    for pi in 0..purlins[ridge].posts.len() {
        // forța de la pana de coamă (fără greutatea popului scurt, mică)
        let p_a: Vec<f64> = purlins[ridge].posts[pi]
            .n_per_action
            .iter()
            .map(|n| -n)
            .collect();
        let forces: Vec<DesignForces> = p_a
            .iter()
            .enumerate()
            .map(|(a, p)| {
                let m_sw = if Some(a) == perm {
                    sw * span * span / 8.0
                } else {
                    0.0
                };
                DesignForces {
                    n: kn(p * u.n_collar),
                    m_y: wc_common::units::knm(p * u.m_collar.abs() + m_sw),
                    v_z: kn(p * u.v_collar),
                    ..Default::default()
                }
            })
            .collect();
        let report = check_element_with_actions(&ElementWithActions {
            member: member.clone(),
            actions: ridge_actions.clone(),
            forces,
            fire: None,
        })
        .expect("aceleași dimensiuni");
        let max_utilization = report
            .governing
            .map(|k| report.results[k].report.max_utilization)
            .unwrap_or(0.0);
        let am = AxialMember {
            name: format!("Clește sub popul de coamă {}", pi + 1),
            length: span,
            n_per_action: p_a.iter().map(|p| p * u.n_collar).collect(),
            report,
            max_utilization,
            x: purlins[ridge].posts[pi].x,
            post: Some(pi),
            sill: None,
        };
        // popii intermediari: reacțiunea cadrului (în loc de nimic, cum era fără clește)
        for pr in purlins[..ridge].iter_mut() {
            let pa = pr.analysis.actions.clone();
            let Some(post) = pr.posts.get_mut(pi) else {
                continue;
            };
            let mut nn = post.n_per_action.clone();
            for (k, a) in ridge_actions.iter().enumerate() {
                if let Some(j) = position_named(&pa, &a.name) {
                    nn[j] -= p_a[k] * u.purlin_post;
                    if Some(k) == perm {
                        nn[j] -= sw * span / 2.0;
                    }
                }
            }
            let mut a2 = axial_member(
                post.name.clone(),
                &inp.members.post,
                post.length,
                &pa,
                nn,
                crate::roof::fire_all_around(inp),
            );
            a2.x = post.x;
            if post.sill.is_some() {
                let at_end = post.x <= 1e-6 || post.x >= layout.purlin_length - 1e-6;
                a2.sill = Some(check_post_on_sill(
                    &inp.members.sill,
                    inp.members.post.section,
                    &pa,
                    &a2.n_per_action,
                    at_end,
                ));
            }
            *post = a2;
        }
        // popul de coamă duce doar partea lui din forță
        let rp = &mut purlins[ridge].posts[pi];
        let n_post: Vec<f64> = rp.n_per_action.iter().map(|n| n * u.post_share).collect();
        let mut a3 = axial_member(
            rp.name.clone(),
            &inp.members.post,
            rp.length,
            &ridge_actions,
            n_post,
            crate::roof::fire_all_around(inp),
        );
        a3.x = rp.x;
        *rp = a3;
        // căpriorul scaunului: eforturile lui + cele din forța de calcul maximă de la coamă
        let (mut p_d, mut pc) = (0.0f64, String::new());
        for c in wc_actions::combinations::uls(&ridge_actions) {
            let v: f64 = c.factors.iter().zip(&p_a).map(|(f, p)| f * p).sum();
            if v > p_d {
                p_d = v;
                pc = c.name.clone();
            }
        }
        let gov = rafter.governing.map(|k| &rafter.combos[k]);
        let own_n = gov.map_or(0.0, |c| in_kn(c.governing_n));
        let own_m = gov.map_or(0.0, |c| in_knm(c.governing_m).abs());
        let own_v = gov.map_or(0.0, |c| in_kn(c.governing_v).abs());
        let duration = gov.map_or(wc_common::LoadDuration::ShortTerm, |c| {
            c.combination.duration
        });
        let rf = DesignForces {
            n: kn(own_n + p_d * u.rafter_n_at_m.min(u.rafter_n)),
            m_y: wc_common::units::knm(own_m + p_d * u.rafter_m.abs()),
            v_z: kn(own_v),
            ..Default::default()
        };
        let rr = wc_ec5::check_member(rafter_member, &rf, duration);
        let scaun = ScaunRafter {
            forces: rf,
            p_d,
            combination: pc,
            max_utilization: rr.max_utilization,
            report: rr,
        };
        if best.as_ref().is_none_or(|b| {
            am.max_utilization.max(scaun.max_utilization)
                > b.member.max_utilization.max(b.rafter.max_utilization)
        }) {
            best = Some(RidgeCollar {
                rafter: scaun,
                member: am,
                n_unit: u.n_collar,
                m_unit: u.m_collar.abs(),
                post_share: u.post_share,
                rafter_n_unit: u.rafter_n,
                span,
                post: pi,
                wall_h_unit: u.wall_h,
                wall_v_unit: u.wall_v,
                wall_h_per_action: p_env.iter().map(|p| p * u.wall_h).collect(),
                wall_v_per_action: p_env.iter().map(|p| p * u.wall_v).collect(),
            });
        }
    }
    best.ok_or_else(|| geo_err("pana de coamă nu are popi"))
}
