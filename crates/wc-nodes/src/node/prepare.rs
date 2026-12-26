//! Pregătirea nodului pentru calcul: tijele și grupurile lor, legătura pieselor cu reazemul,
//! conturul plăcii, verificările de alcătuire și placa în elemente finite.

use wc_common::{v, CheckResult};
use wc_connections::slip::k_ser;
use wc_connections::spacing::min_spacing;

use crate::fe::{mesh_polygon, FePlate};
use crate::geometry::{area, hull_with_margin, inside, P2};
use crate::plies::{flush, on_plate, on_timber, Shear};

use super::*;

/// Tijele nodului și grupurile lor, pregătite pentru calcul.
pub(super) struct Layout {
    pub bolts: Vec<BoltInfo>,
    /// Poziția fiecărei tije în axele piesei ei și coloana din grup.
    pub bolt_local: Vec<(f64, f64, usize)>,
    pub prepared: Vec<Prepared>,
    pub groups_info: Vec<GroupInfo>,
    /// Din câte bucăți e fiecare piesă (2 la piesele duble).
    pub pieces: Vec<usize>,
}

/// Grupurile cu legătură greșită ies la alcătuire și nu intră în calcul.
pub(super) fn layout(
    spec: &NodeSpec,
    members: &[Member],
    geometry: &mut Vec<CheckResult>,
    notes: &mut Vec<String>,
) -> Layout {
    let nm = spec.members.len();
    let has_plate = spec.plate.is_some();
    let mut lay = Layout {
        bolts: Vec::new(),
        bolt_local: Vec::new(),
        prepared: Vec::new(),
        groups_info: Vec::new(),
        pieces: vec![1usize; nm],
    };
    let all_groups: Vec<(usize, &NodeMember, &FastenerGroup)> = spec
        .members
        .iter()
        .enumerate()
        .flat_map(|(mi, mm)| mm.groups().map(move |g| (mi, mm, g)))
        .collect();
    for (mi, mm, g) in all_groups {
        if let Link::Timber { target, .. } = g.link {
            if target >= nm || target == mi {
                geometry.push(CheckResult::new_or_zero(
                    "nod",
                    format!("{}: piesa-țintă a tijelor nu există", mm.name),
                    f64::INFINITY,
                    vec![],
                ));
                continue;
            }
        } else if !has_plate {
            geometry.push(CheckResult::new_or_zero(
                "nod",
                format!(
                    "{}: tijele se prind de placă, dar nodul nu are placă",
                    mm.name
                ),
                f64::INFINITY,
                vec![],
            ));
            continue;
        }
        lay.add(spec, members, mi, mm, g, geometry, notes);
    }
    lay
}

impl Layout {
    /// Un grup: îmbinarea echivalentă pentru capacitate, rigiditatea și tijele lui.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        spec: &NodeSpec,
        members: &[Member],
        mi: usize,
        mm: &NodeMember,
        g: &FastenerGroup,
        geometry: &mut Vec<CheckResult>,
        notes: &mut Vec<String>,
    ) {
        let Layout {
            bolts,
            bolt_local,
            prepared,
            groups_info,
            pieces,
        } = self;
        let plate_body = spec.members.len();
        let (js, target, swapped) = joint_spec(spec, mi, g);
        if let Link::Timber {
            target,
            double: true,
            center,
        } = g.link
        {
            if center {
                pieces[target] = 2;
            } else {
                pieces[mi] = 2;
            }
        }
        let steel = js.joint.is_steel();
        let position = if steel {
            g.plate_position.or(spec.plate.as_ref().map(|p| p.position))
        } else {
            None
        };
        // tije separate din fiecare față
        let rods = if position == Some(PlatePosition::BothFacesSingle) {
            2.0
        } else {
            1.0
        };
        let label = js.joint.label();
        let apart = match (g.link, position, &spec.plate) {
            (
                Link::Timber {
                    target,
                    double,
                    center,
                },
                ..,
            ) => on_timber(
                mm,
                &spec.members[target],
                double,
                center,
                &js,
                geometry,
                notes,
            ),
            (Link::Plate, Some(pos), Some(p)) => on_plate(mm, pos, p.t, &js, geometry, notes),
            _ => None,
        };
        let (shear, held) = match apart {
            Some((s, h)) => (s, Some(h)),
            None => (Shear::new(js, swapped, rods), None),
        };
        let label = if steel { label.into() } else { shear.label() };
        let rho_m = |m: &NodeMember| wc_common::units::in_kg_m3(m.material.props().rho_mean);
        let planes = shear.planes;
        let ks = k_ser(
            &g.fastener,
            rho_m(mm),
            target.map(|t| rho_m(&spec.members[t])),
        ) * planes as f64
            * shear.faces;
        let start = bolts.len();
        for (x, y, col) in group_local(mm, g) {
            bolts.push(BoltInfo {
                member: mi,
                p: members[mi].to_global(x, y),
                d: g.fastener.d,
            });
            bolt_local.push((x, y, col));
        }
        let other = match target {
            Some(t) => t,
            None => plate_body,
        };
        groups_info.push(GroupInfo {
            member: mi,
            title: format!(
                "{}: {} Ø{} · {} · {} × {}",
                mm.name,
                g.fastener.kind.label(),
                g.fastener.d,
                label,
                g.rows.max(1),
                g.per_row.max(1)
            ),
            fasteners: ((bolts.len() - start) as f64 * rods) as usize,
            shear_planes: planes,
            k_ser: ks,
            k_u: ks * 2.0 / 3.0,
            values: vec![
                v("Kser", ks, "N/mm"),
                v("Ku", ks * 2.0 / 3.0, "N/mm"),
                v("n", (bolts.len() - start) as f64, ""),
            ],
        });
        prepared.push(Prepared {
            member: mi,
            group: g.clone(),
            position,
            other,
            target,
            shear,
            held,
            k_u: ks * 2.0 / 3.0,
            steel,
            bolts: (start..bolts.len()).collect(),
        });
    }
}

/// Legătura fiecărei piese cu reazemul, prin placă sau prin alte piese.
pub(super) fn tie_check(
    spec: &NodeSpec,
    prepared: &[Prepared],
    plate_fixed: bool,
    bearing: usize,
    geometry: &mut Vec<CheckResult>,
) {
    let nm = spec.members.len();
    let mut connected = vec![false; nm];
    if !plate_fixed {
        connected[bearing] = true;
    }
    let mut plate_linked = plate_fixed;
    loop {
        let mut changed = false;
        for pg in prepared {
            let o_conn = if pg.target.is_some() {
                connected[pg.other]
            } else {
                plate_linked
            };
            if connected[pg.member] && !o_conn {
                if pg.target.is_some() {
                    connected[pg.other] = true;
                } else {
                    plate_linked = true;
                }
                changed = true;
            } else if o_conn && !connected[pg.member] {
                connected[pg.member] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (mi, c) in connected.iter().enumerate() {
        if !c {
            geometry.push(CheckResult::new_or_zero(
                "nod",
                format!(
                    "{}: piesa nu e legată de reazem (fără tije sau lanț întrerupt)",
                    spec.members[mi].name
                ),
                f64::INFINITY,
                vec![],
            ));
        }
    }
}

/// Conturul plăcii: cel dat sau, în lipsă, cel generat în jurul găurilor. Găurile care cad în
/// afara lui ies la alcătuire.
pub(super) fn plate_outline(
    spec: &NodeSpec,
    prepared: &[Prepared],
    bolts: &[BoltInfo],
    geometry: &mut Vec<CheckResult>,
    notes: &mut Vec<String>,
) -> Vec<P2> {
    let has_plate = spec.plate.is_some();
    let outline: Vec<P2> = match &spec.plate {
        Some(p) if p.outline.len() >= 3 => p.outline.clone(),
        Some(p) => {
            let plate_bolts: Vec<P2> = prepared
                .iter()
                .filter(|g| g.steel)
                .flat_map(|g| g.bolts.iter().map(|&b| bolts[b].p))
                .collect();
            let d0 = prepared
                .iter()
                .filter(|g| g.steel)
                .map(|g| hole_steel(&g.group.fastener))
                .fold(0.0, f64::max);
            let margin = if p.margin > 0.0 { p.margin } else { 2.0 * d0 };
            if !plate_bolts.is_empty() {
                notes.push(format!(
                    "Conturul plăcii a fost generat automat, la {margin:.0} mm de găuri."
                ));
            }
            hull_with_margin(&plate_bolts, margin)
        }
        None => vec![],
    };
    if has_plate && outline.len() >= 3 {
        let outside: Vec<usize> = prepared
            .iter()
            .filter(|g| g.steel)
            .flat_map(|g| g.bolts.iter().copied())
            .filter(|&b| !inside(&outline, bolts[b].p))
            .collect();
        if !outside.is_empty() {
            geometry.push(CheckResult::new_or_zero(
                "nod",
                "Găurile cad în interiorul plăcii",
                f64::INFINITY,
                vec![v("tije în afară", outside.len() as f64, "")],
            ));
        }
    }
    outline
}

/// Verificările de alcătuire ale grupurilor: rândurile încap pe piesă, prima tijă e în piesă,
/// tijele cad și în piesa-țintă, cuiele din fețe opuse nu se întâlnesc, fanta încape.
pub(super) fn group_geometry(
    spec: &NodeSpec,
    members: &[Member],
    prepared: &[Prepared],
    bolts: &[BoltInfo],
    geometry: &mut Vec<CheckResult>,
) {
    geometry.extend(flush(spec));
    for pg in prepared {
        let m = &spec.members[pg.member];
        let g = &pg.group;
        let ext = (g.rows.max(1) as f64 - 1.0) * g.a2 / 2.0 + g.offset.abs();
        if ext >= m.h / 2.0 {
            geometry.push(CheckResult::new_or_zero(
                "EC5 8.5.1",
                format!("{}: rândurile încap pe înălțimea piesei", m.name),
                f64::INFINITY,
                vec![v("h", m.h, "mm"), v("extindere", 2.0 * ext, "mm")],
            ));
        }
        if !m.continuous && g.a3 <= 0.0 {
            geometry.push(CheckResult::new_or_zero(
                "EC5 8.5.1",
                format!("{}: prima tijă e după capătul piesei", m.name),
                f64::INFINITY,
                vec![v("a3", g.a3, "mm")],
            ));
        }
        // buloanele prin piese intercalate trebuie să cadă și în țintă
        if let (Some(t), Some(_)) = (pg.target, pg.held) {
            let half = spec.members[t].h / 2.0;
            let far = pg
                .bolts
                .iter()
                .map(|&b| members[t].local(bolts[b].p).1.abs())
                .fold(0.0, f64::max);
            let rho = wc_common::units::in_kg_m3(spec.members[t].material.props().rho_k);
            let need = min_spacing(&g.fastener, rho, 0.0, false).a4_c;
            geometry.push(CheckResult::new_or_zero(
                "EC5 8.5.1",
                format!(
                    "{}: distanța tijelor la marginea piesei {}",
                    m.name, spec.members[t].name
                ),
                if far < half {
                    need / (half - far)
                } else {
                    f64::INFINITY
                },
                vec![v("a4", half - far, "mm"), v("a4,min", need, "mm")],
            ));
        }
        if let (Some(PlatePosition::BothFacesSingle), Some(p), false) =
            (pg.position, &spec.plate, m.split())
        {
            let t_pen = (g.fastener.length - p.t).clamp(0.0, m.b);
            geometry.push(opposite_check(&g.fastener, m.b, t_pen, &m.name));
        }
        if let (true, Some(p)) = (pg.steel, &spec.plate) {
            if pg.position == Some(PlatePosition::Slot) && !m.split() && p.t + 2.0 >= m.b {
                geometry.push(CheckResult::new_or_zero(
                    "nod",
                    format!("{}: fanta pentru placă încape în grosimea piesei", m.name),
                    f64::INFINITY,
                    vec![v("b", m.b, "mm"), v("t + 2", p.t + 2.0, "mm")],
                ));
            }
        }
    }
}

/// Placa în elemente finite: doar dacă nu e ea reazemul (altfel n-are de ce se ține).
pub(super) fn fe_plate(
    spec: &NodeSpec,
    prepared: &[Prepared],
    bolts: &[BoltInfo],
    outline: &[P2],
    plate_fixed: bool,
    notes: &mut Vec<String>,
) -> Option<FePlate> {
    match &spec.plate {
        Some(p) if p.fe && !plate_fixed && outline.len() >= 3 => {
            let mut pts: Vec<P2> = Vec::new();
            let mut radii: Vec<f64> = Vec::new();
            for pg in prepared.iter().filter(|q| q.steel) {
                let r = hole_steel(&pg.group.fastener) / 2.0;
                for &b in &pg.bolts {
                    let bp = bolts[b].p;
                    if !pts
                        .iter()
                        .any(|q| (q[0] - bp[0]).hypot(q[1] - bp[1]) < 1e-6)
                    {
                        pts.push(bp);
                        radii.push(r);
                    }
                }
            }
            let n_plates = match p.position {
                PlatePosition::OuterBoth | PlatePosition::BothFacesSingle => 2.0,
                _ => 1.0,
            };
            let area = area(outline).abs();
            let d_min = radii.iter().cloned().fold(f64::INFINITY, f64::min) * 2.0;
            let h = if p.mesh > 0.0 {
                p.mesh
            } else {
                (area / 2500.0)
                    .sqrt()
                    .clamp(3.0, 15.0)
                    .min(d_min.max(6.0) / 1.5)
            };
            let fe = FePlate::new(mesh_polygon(outline, h), p.t * n_plates, &pts, &radii);
            if fe.is_none() {
                notes.push(
                    "Placa în elemente finite nu s-a putut construi (contur sau găuri nepotrivite): s-a folosit placa rigidă."
                        .into(),
                );
            }
            fe
        }
        _ => None,
    }
}
