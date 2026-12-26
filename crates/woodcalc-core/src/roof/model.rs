//! Schemele statice ale șarpantei: căpriorul pe reazemele lui, șirul de popi și contrafișe al
//! penelor, barele solicitate axial.

use crate::workflows::{check_element_with_actions, ElementWithActions};
use wc_actions::{Action, ActionKind};
use wc_common::units::{in_m, kn, m};
use wc_ec5::{DesignForces, MemberDesign, Stability};
use wc_statics::{BeamModel, SupportKind};

use super::*;

/// Lungimile de flambaj ale căpriorului, completate automat unde utilizatorul nu a dat valori:
/// - în plan (y-y): cea mai lungă porțiune dintre reazeme, măsurată pe pantă (consola de la
///   coamă, dacă există, cu β = 2);
/// - din plan (z-z): distanța dintre șipci (sau blocat, la astereală continuă);
/// - deversare: cea mai lungă porțiune dintre reazeme (acoperitor: la suctiune și peste pană
///   talpa comprimată e cea de jos, neținută de șipci).
pub fn rafter_stability(g: &RoofGeometry, beam: &BeamModel, user: Stability) -> Stability {
    let cos = g.slope_deg.to_radians().cos();
    let longest = beam
        .spans
        .iter()
        .map(|s| in_m(*s))
        .chain(beam.cantilever_right.map(|c| 2.0 * in_m(c)))
        .fold(0.0, f64::max)
        / cos;
    Stability {
        l_ef_y: user.l_ef_y.or(Some(m(longest))),
        l_ef_z: user.l_ef_z.or(g.batten_spacing.filter(|b| *b > 0.0).map(m)),
        l_ef_ltb: user.l_ef_ltb.or(Some(m(longest))),
        ..user
    }
}

/// Modelul static al căpriorului: x = 0 la capătul streșinii.
/// Întoarce modelul și indexul reazemului pentru fiecare pană (intermediară, de coamă).
pub fn rafter_model(
    g: &RoofGeometry,
) -> Result<(BeamModel, Option<usize>, Option<usize>), RoofError> {
    let half = g.half();
    if g.span <= 0.0 || g.rafter_spacing <= 0.0 || g.frame_spacing <= 0.0 || g.frame_bays == 0 {
        return Err(geo_err(
            "deschiderea, interaxul și distanța dintre scaune trebuie să fie pozitive",
        ));
    }
    if !(0.0..80.0).contains(&g.slope_deg) {
        return Err(geo_err("panta trebuie să fie între 0° și 80°"));
    }
    let mut xs = vec![0.0];
    let mut purlin_idx = None;
    if let Some(px) = g.purlin_x {
        if px <= 0.0 || px >= half {
            return Err(geo_err(
                "pana intermediară trebuie să fie între cosoroabă și coamă",
            ));
        }
        purlin_idx = Some(xs.len());
        xs.push(px);
    }
    let mut ridge_idx = None;
    if g.ridge_purlin {
        ridge_idx = Some(xs.len());
        xs.push(half);
    } else if g.ridge_hinge && xs.len() < 2 {
        // căpriori articulați la coamă, fără pană intermediară: la calculul fiecărei ape, coama e
        // un reazem pe verticală care nu preia nimic (forța din articulație se pune ca încărcare)
        xs.push(half);
    }
    if g.collar && (g.ridge_purlin || !g.ridge_hinge) {
        return Err(geo_err(
            "cleștii se pun la căpriori articulați între ei la coamă (fără pană de coamă)",
        ));
    }
    if g.collar && g.collar_height.is_none() && g.purlin_x.is_none() {
        return Err(geo_err("fără pană intermediară, dă cota cleștilor"));
    }
    if let Some(xc) = g.collar_x() {
        if !((xc == 0.0 || xc > 0.05) && xc < half - 0.05) {
            return Err(geo_err(
                "cleștii trebuie să fie între cosoroabă și coamă (cota între 0 și înălțimea coamei)",
            ));
        }
    }
    if let Some(x2) = g.collar2_x() {
        let x1 = g.collar_x().unwrap_or(0.0);
        if !(x2 > x1 + 0.05 && x2 < half - 0.05) {
            return Err(geo_err(
                "al doilea rând de clești trebuie să fie între primul rând și coamă",
            ));
        }
        if x1 > 0.0
            && g.purlin_x
                .is_some_and(|p| (p - x1).abs() > 1e-6 && (p - x2).abs() > 1e-6)
        {
            return Err(geo_err(
                "cu pană intermediară, un rând de clești trebuie să fie la pană",
            ));
        }
    }
    if xs.len() < 2 {
        return Err(geo_err(
            "căpriorul are nevoie de cel puțin un reazem în afară de cosoroabă (pană intermediară sau de coamă)",
        ));
    }
    let spans: Vec<_> = xs.windows(2).map(|w| m(w[1] - w[0])).collect();
    let mut supports = vec![SupportKind::Pinned];
    supports.extend(std::iter::repeat_n(SupportKind::Roller, xs.len() - 1));
    if let (Some(i), true) = (purlin_idx, g.rafters_fixed_on_purlins) {
        supports[i] = SupportKind::Pinned;
    }
    let top_free = half - xs.last().copied().unwrap_or(half);
    let hinges = rafter_hinges(g, &xs, purlin_idx)?;
    Ok((
        BeamModel {
            spans,
            supports,
            cantilever_left: (g.overhang > 0.0).then(|| m(g.overhang)),
            cantilever_right: (top_free > 1e-9).then(|| m(top_free)),
            slope_deg: g.slope_deg,
            hinges,
        },
        purlin_idx,
        ridge_idx,
    ))
}

/// Articulațiile căpriorului (x pe orizontală de la capătul streașinii) după tipul înnădirii.
fn rafter_hinges(
    g: &RoofGeometry,
    xs: &[f64],
    purlin_idx: Option<usize>,
) -> Result<Vec<wc_common::units::Length>, RoofError> {
    let x_of = |x: f64| m(g.overhang.max(0.0) + x);
    let needs_purlin = || -> Result<(usize, f64), RoofError> {
        let i =
            purlin_idx.ok_or_else(|| geo_err("înnădirea căpriorului cere o pană intermediară"))?;
        if !g.ridge_purlin {
            return Err(geo_err(
                "înnădirea căpriorului cere și pană de coamă (altfel căpriorul devine mecanism)",
            ));
        }
        Ok((i, xs[i]))
    };
    match g.rafter_joint {
        RafterJoint::Continuous | RafterJoint::Overlap => Ok(vec![]),
        RafterJoint::OverPurlin => {
            let (_, px) = needs_purlin()?;
            Ok(vec![x_of(px)])
        }
        RafterJoint::Gerber { offset } => {
            let (i, px) = needs_purlin()?;
            let x = px + offset;
            let (lo, hi) = (xs[i - 1], xs[i + 1]);
            if offset.abs() < 1e-6 || x <= lo + 1e-6 || x >= hi - 1e-6 {
                return Err(geo_err(
                    "articulația Gerber trebuie să fie în deschidere, între pană și reazemul vecin",
                ));
            }
            Ok(vec![x_of(x)])
        }
    }
}

/// Dispunerea în lung (popi, contrafișe, căpriori), cu verificarea geometriei.
pub fn roof_layout(g: &RoofGeometry) -> Result<RoofLayout, RoofError> {
    let posts: Vec<PostSpec> = match &g.posts {
        Some(p) => {
            let mut p = p.clone();
            p.sort_by(|a, b| a.x.total_cmp(&b.x));
            p
        }
        None => {
            let n = g.frame_bays;
            (0..=n)
                .map(|i| PostSpec {
                    x: i as f64 * g.frame_spacing,
                    brace_left: i > 0,
                    brace_right: i < n,
                })
                .collect()
        }
    };
    if posts.len() < 2 {
        return Err(geo_err("pana are nevoie de cel puțin doi popi"));
    }
    if posts.windows(2).any(|w| w[1].x - w[0].x < 0.1) {
        return Err(geo_err(
            "popii trebuie să fie la cel puțin 10 cm unul de altul",
        ));
    }
    let last = posts.last().map(|p| p.x).unwrap_or(0.0);
    let length = g.purlin_length.unwrap_or(last);
    if posts[0].x < -1e-9 || last > length + 1e-9 {
        return Err(geo_err("popii trebuie să fie pe lungimea penei"));
    }
    if g.rafter_spacing <= 0.0 {
        return Err(geo_err("interaxul căpriorilor trebuie să fie pozitiv"));
    }
    let mut rafters = Vec::new();
    let mut x = g.rafter_offset.max(0.0);
    while x <= length + 1e-9 {
        rafters.push(x.min(length));
        x += g.rafter_spacing;
    }
    Ok(RoofLayout {
        purlin_length: length,
        rafters,
        posts,
        brace_offset: g.brace_offset.unwrap_or(0.0),
        brace_angle_deg: g.brace_angle_deg,
    })
}

/// Un reazem al penei: pop sau vârf de contrafișă (cu popul de care ține).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum PurlinSupport {
    Post(usize),
    Brace { post: usize },
}

/// Reazemele penei sortate după x.
pub(super) fn purlin_supports(layout: &RoofLayout) -> Result<Vec<(f64, PurlinSupport)>, RoofError> {
    let mut pts: Vec<(f64, PurlinSupport)> = layout
        .posts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.x, PurlinSupport::Post(i)))
        .collect();
    let b = layout.brace_offset;
    if b > 0.0 {
        for (i, p) in layout.posts.iter().enumerate() {
            for (on, x) in [(p.brace_left, p.x - b), (p.brace_right, p.x + b)] {
                if !on {
                    continue;
                }
                if x < -1e-9 || x > layout.purlin_length + 1e-9 {
                    return Err(geo_err("vârful unei contrafișe iese din lungimea penei"));
                }
                pts.push((x, PurlinSupport::Brace { post: i }));
            }
        }
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    if pts.windows(2).any(|w| w[1].0 - w[0].0 < 0.05) {
        return Err(geo_err(
            "două reazeme ale penei (pop / vârf de contrafișă) se suprapun; micșorează distanța contrafișei sau mută popii",
        ));
    }
    Ok(pts)
}

pub(crate) fn first_permanent(actions: &[Action]) -> Option<usize> {
    actions.iter().position(|a| a.kind == ActionKind::Permanent)
}

/// Focul pe piesele libere pe toate fețele (pane, popi, contrafișe, clești).
pub(crate) fn fire_all_around(inp: &PurlinRoofInput) -> Option<wc_ec5::FireDesign> {
    inp.fire.map(|f| wc_ec5::FireDesign {
        exposure: wc_ec5::FireExposure::FOUR,
        ..f
    })
}

/// Verifică un element comprimat centric (pop, contrafișă) cu forțele pe acțiuni; cu `fire`, și
/// la foc, pe secțiunea rămasă.
pub(crate) fn axial_member(
    name: String,
    member: &MemberDesign,
    length: f64,
    actions: &[Action],
    n_per_action: Vec<f64>,
    fire: Option<wc_ec5::FireDesign>,
) -> AxialMember {
    let mut mem = member.clone();
    mem.stability = Stability {
        l_ef_y: Some(m(length)),
        l_ef_z: Some(m(length)),
        l_ef_ltb: None,
        ..Default::default()
    };
    let forces = n_per_action
        .iter()
        .map(|&n| DesignForces {
            n: kn(n),
            ..Default::default()
        })
        .collect();
    let report = check_element_with_actions(&ElementWithActions {
        member: mem,
        actions: actions.to_vec(),
        forces,
        fire,
    })
    .expect("aceleași dimensiuni");
    let max_utilization = report
        .governing
        .map(|g| report.results[g].report.max_utilization)
        .unwrap_or(0.0)
        .max(report.fire.as_ref().map_or(0.0, |f| f.max_utilization));
    AxialMember {
        name,
        length,
        n_per_action,
        report,
        max_utilization,
        x: 0.0,
        post: None,
        sill: None,
    }
}
