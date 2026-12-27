//! Plăcuțe perforate gata făcute (zincate, cu găuri Ø5 în rețea decalată de 20 mm): conturul vine
//! din produs, iar cuiele / șuruburile se pun în găurile plăcii care cad pe fiecare piesă, la
//! distanțele minime față de capăt și margine.
//!
//! Rețeaua găurilor (fișa Rothoblaas LBV): rânduri transversale la 20 mm (primul la 10 mm de
//! capăt), pe fiecare rând o gaură la 20 mm, rândurile alternate decalate cu 10 mm; o placă B × H
//! are (B/20)·(H/20) găuri. Marginea laterală (5 mm) rezultă din simetrie.

use serde::{Deserialize, Serialize};
use wc_connections::axial::GAMMA_M2;
use wc_connections::spacing::{min_spacing, pair_distance};
use wc_connections::Fastener;

use crate::geometry::{add, dir, dot, perp, scale, sub, P2};
use crate::node::{FastenerGroup, Link, NodeMember, NodeSpec};

/// Pasul rețelei de găuri [mm].
pub const PITCH: f64 = 20.0;

/// Placa perforată din catalog și poziția ei în nod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerforatedPlate {
    /// Produsul (pentru afișare)
    #[serde(default)]
    pub model: String,
    /// Lățimea B și lungimea H [mm], multipli de 20
    pub width: f64,
    pub length: f64,
    #[serde(default = "crate::defaults::perforated_hole")]
    pub hole_d: f64,
    /// Poziția aleasă de program: cât mai multe găuri pe piesa cea mai slab prinsă
    #[serde(default = "wc_common::defaults::yes")]
    pub auto_place: bool,
    /// Centrul plăcii față de nod [mm] și direcția lungimii [°] (când poziția e dată)
    #[serde(default)]
    pub cx: f64,
    #[serde(default)]
    pub cy: f64,
    #[serde(default)]
    pub angle_deg: f64,
    /// Distanța minimă a tijelor față de capătul / marginea piesei [mm] (0 = automat, EC5)
    #[serde(default)]
    pub a3_min: f64,
    #[serde(default)]
    pub a4_min: f64,
    /// Toate găurile de pe piesă, chiar dacă distanțele dintre tije sunt sub minimele EC5
    #[serde(default)]
    pub all_holes: bool,
}

/// Poziția folosită și găurile, pentru desen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerforatedInfo {
    pub cx: f64,
    pub cy: f64,
    pub angle_deg: f64,
    /// Toate găurile plăcii, în coordonatele nodului
    pub holes: Vec<P2>,
    /// Limita de curgere echivalentă a tablei găurite [N/mm²]
    pub f_y_eq: f64,
}

impl PerforatedPlate {
    /// Găurile în axele plăcii (x pe lungime, y pe lățime), față de centru.
    fn holes_local(&self) -> Vec<P2> {
        let rows = (self.length / PITCH + 1e-6).floor().max(1.0) as usize;
        let per = (self.width / PITCH + 1e-6).floor().max(1.0) as usize;
        let mut out = Vec::with_capacity(rows * per);
        for i in 0..rows {
            let x = (i as f64 - (rows as f64 - 1.0) / 2.0) * PITCH;
            let shift = if i % 2 == 0 { -5.0 } else { 5.0 };
            for j in 0..per {
                out.push([x, (j as f64 - (per as f64 - 1.0) / 2.0) * PITCH + shift]);
            }
        }
        out
    }

    fn outline(&self, c: P2, angle: f64) -> Vec<P2> {
        let (l, w) = (self.length / 2.0, self.width / 2.0);
        [[-l, -w], [l, -w], [l, w], [-l, w]]
            .into_iter()
            .map(|q| place(q, c, angle))
            .collect()
    }
}

/// Limita de curgere echivalentă: tabla e modelată plină, deci secțiunea netă (o gaură la 20 mm,
/// EN 1993-1-1 6.2.3) se trece în rezistență: min(fy; 0,9·(1 − d0/20)·fu/γM2).
pub fn f_y_equivalent(f_y: f64, f_u: f64, hole_d: f64) -> f64 {
    f_y.min(0.9 * (1.0 - hole_d / PITCH) * f_u / GAMMA_M2)
}

fn place(q: P2, c: P2, angle: f64) -> P2 {
    let e = dir(angle);
    add(c, add(scale(e, q[0]), scale(perp(e), q[1])))
}

/// Zona dintr-o piesă în care pot sta tijele.
struct Zone {
    member: usize,
    e: P2,
    n: P2,
    /// Capătul (la y = 0), panta tăieturii și distanța minimă; `None` = piesă continuă
    end: Option<(f64, f64, f64)>,
    half: f64,
    /// Piesa-reazem sau continuă: se alege prima la găurile comune
    main: bool,
}

impl Zone {
    fn new(spec: &NodeSpec, mi: usize, f: &Fastener, p: &PerforatedPlate) -> Self {
        let m = &spec.members[mi];
        let main = m.continuous || mi == spec.bearing;
        let rho = wc_common::units::in_kg_m3(m.material.props().rho_k);
        // marginea ca la forța perpendiculară pe fibre (a4,t la 90°); piesele înguste, unde n-ar mai
        // încăpea două rânduri, la a4,c
        let a3 = if p.a3_min > 0.0 {
            p.a3_min
        } else {
            min_spacing(f, rho, 0.0, true).a3_t
        };
        let across = min_spacing(f, rho, 90.0, true);
        let a4 = if p.a4_min > 0.0 {
            p.a4_min
        } else if m.h - 2.0 * across.a4_t >= PITCH {
            across.a4_t
        } else {
            across.a4_c
        };
        let e = dir(m.angle_deg);
        Zone {
            member: mi,
            e,
            n: perp(e),
            end: (!m.continuous).then(|| (m.end, m.end_cut_deg.to_radians().tan(), a3)),
            half: m.h / 2.0 - a4,
            main,
        }
    }
    fn local(&self, p: P2) -> P2 {
        [dot(p, self.e), dot(p, self.n)]
    }
    fn holds(&self, p: P2) -> Option<P2> {
        let q = self.local(p);
        let ok = q[1].abs() <= self.half + 1e-6
            && self
                .end
                .is_none_or(|(end, tan, a3)| q[0] - end - q[1] * tan >= a3 - 1e-6);
        ok.then_some(q)
    }
}

/// Poziția automată: caută centrul și direcția (axele pieselor și perpendicularele lor) care dau
/// cele mai multe găuri pe piesa cea mai slab prinsă, cu grupurile cât mai centrate.
fn best_place(spec: &NodeSpec, zones: &[Zone], p: &PerforatedPlate) -> (P2, f64) {
    let holes = p.holes_local();
    let mut angles: Vec<f64> = Vec::new();
    for z in zones {
        for add in [0.0, 90.0] {
            let a = (spec.members[z.member].angle_deg + add).rem_euclid(180.0);
            if !angles.iter().any(|b| {
                let d = (a - b).abs();
                d.min(180.0 - d) < 0.5
            }) {
                angles.push(a);
            }
        }
    }
    let end = zones
        .iter()
        .filter_map(|z| z.end)
        .map(|e| e.0.abs())
        .fold(0.0, f64::max);
    let reach = end + p.length / 2.0;
    // căutare grosieră (cel mult ~2·10⁶ găuri încercate), apoi rafinată la 5 mm
    let budget = 2.0e6 / (holes.len() * zones.len().max(1) * angles.len().max(1)) as f64;
    let step = (2.0 * reach / budget.max(9.0).sqrt()).max(10.0);
    let score = |c: P2, a: f64| -> f64 {
        let e = dir(a);
        let n = perp(e);
        let mut count = vec![0.0f64; zones.len()];
        let mut sum = vec![[0.0f64; 2]; zones.len()];
        for h in &holes {
            let g = add(c, add(scale(e, h[0]), scale(n, h[1])));
            if let Some((k, q)) = zones
                .iter()
                .enumerate()
                .find_map(|(k, z)| z.holds(g).map(|q| (k, q)))
            {
                count[k] += 1.0;
                sum[k] = add(sum[k], q);
            }
        }
        let least = count.iter().cloned().fold(f64::INFINITY, f64::min);
        let ecc: f64 = zones
            .iter()
            .zip(count.iter().zip(&sum))
            .filter(|(_, (n, _))| **n > 0.0)
            .map(|(z, (n, s))| if z.end.is_none() { s[0] } else { s[1] }.abs() / n)
            .sum();
        least + 0.1 * count.iter().sum::<f64>() / zones.len().max(1) as f64
            - 0.1 * ecc
            - 1e-4 * (c[0].abs() + c[1].abs())
    };
    let mut best = ([0.0, 0.0], angles.first().copied().unwrap_or(0.0));
    let mut top = f64::NEG_INFINITY;
    let mut attempt = |c: P2, a: f64, best: &mut (P2, f64)| {
        let s = score(c, a);
        if s > top + 1e-9 {
            top = s;
            *best = (c, a);
        }
    };
    let k = (reach / step).ceil() as i64;
    for &a in &angles {
        for i in -k..=k {
            for j in -k..=k {
                attempt([i as f64 * step, j as f64 * step], a, &mut best);
            }
        }
    }
    let mut s = step / 2.0;
    while s >= 2.5 {
        let (c, a) = best;
        for i in -2..=2 {
            for j in -2..=2 {
                attempt([c[0] + i as f64 * s, c[1] + j as f64 * s], a, &mut best);
            }
        }
        s /= 2.0;
    }
    let (c, a) = best;
    ([c[0].round(), c[1].round()], a)
}

/// Grupul cu tijele în pozițiile date (locale), cu rândurile și distanțele echivalente folosite la
/// nef, secțiunea netă și ruperea în bloc.
fn group_at(g: &FastenerGroup, m: &NodeMember, points: Vec<P2>) -> FastenerGroup {
    let mut lines: Vec<(f64, Vec<f64>)> = Vec::new();
    for q in &points {
        match lines.iter_mut().find(|l| (l.0 - q[1]).abs() < 1.0) {
            Some(l) => l.1.push(q[0]),
            None => lines.push((q[1], vec![q[0]])),
        }
    }
    let mut a1 = f64::INFINITY;
    for l in &mut lines {
        l.1.sort_by(f64::total_cmp);
        for w in l.1.windows(2) {
            a1 = a1.min(w[1] - w[0]);
        }
    }
    let lo = lines.iter().map(|l| l.0).fold(f64::INFINITY, f64::min);
    let hi = lines.iter().map(|l| l.0).fold(f64::NEG_INFINITY, f64::max);
    let rows = lines.len();
    let tan = m.end_cut_deg.to_radians().tan();
    let a3 = if m.continuous {
        points.iter().map(|q| q[0]).sum::<f64>() / points.len() as f64
    } else {
        points
            .iter()
            .map(|q| q[0] - m.end - q[1] * tan)
            .fold(f64::INFINITY, f64::min)
    };
    FastenerGroup {
        rows,
        per_row: lines.iter().map(|l| l.1.len()).max().unwrap_or(1),
        a1: if a1.is_finite() { a1 } else { 0.0 },
        a2: if rows > 1 {
            (hi - lo) / (rows as f64 - 1.0)
        } else {
            0.0
        },
        a3,
        offset: (hi + lo) / 2.0,
        points,
        ..g.clone()
    }
}

/// Nodul cu placa perforată așezată: conturul, tijele în găuri și rezistența echivalentă a tablei.
/// Fără placă perforată întoarce nodul neschimbat.
pub fn resolve(spec: &NodeSpec) -> (NodeSpec, Option<PerforatedInfo>) {
    let mut out = spec.clone();
    let Some((plate, p)) = spec
        .plate
        .as_ref()
        .and_then(|pl| pl.perforated.as_ref().map(|p| (pl, p)))
    else {
        return (out, None);
    };
    let mut zones: Vec<Zone> = spec
        .members
        .iter()
        .enumerate()
        .filter_map(|(mi, m)| {
            m.group
                .as_ref()
                .filter(|g| g.link == Link::Plate)
                .map(|g| Zone::new(spec, mi, &g.fastener, p))
        })
        .collect();
    zones.sort_by_key(|z| !z.main);
    let (c, angle) = if p.auto_place && !zones.is_empty() {
        best_place(spec, &zones, p)
    } else {
        ([p.cx, p.cy], p.angle_deg)
    };
    let holes: Vec<P2> = p
        .holes_local()
        .into_iter()
        .map(|q| place(q, c, angle))
        .collect();
    let mut on: Vec<Vec<P2>> = vec![Vec::new(); spec.members.len()];
    for h in &holes {
        if let Some((mi, q)) = zones
            .iter()
            .find_map(|z| z.holds(*h).map(|q| (z.member, q)))
        {
            on[mi].push(q);
        }
    }
    for z in &zones {
        let m = &mut out.members[z.member];
        m.extra_groups.retain(|g| g.link != Link::Plate);
        let Some(g) = m.group.clone() else { continue };
        let mut cand = std::mem::take(&mut on[z.member]);
        cand.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        if !p.all_holes {
            let rho = wc_common::units::in_kg_m3(m.material.props().rho_k);
            let ms = min_spacing(&g.fastener, rho, 0.0, true);
            let mut kept: Vec<P2> = Vec::with_capacity(cand.len());
            for q in cand {
                let free = kept.iter().all(|k| {
                    let d = sub(*k, q);
                    pair_distance(d[0], d[1], ms.a1, ms.a2) >= 1.0 - 1e-6
                });
                if free {
                    kept.push(q);
                }
            }
            cand = kept;
        }
        m.group = (!cand.is_empty()).then(|| group_at(&g, m, cand));
    }
    let f_y_eq = f_y_equivalent(plate.f_y, plate.f_u, p.hole_d);
    if let Some(pl) = out.plate.as_mut() {
        pl.outline = p.outline(c, angle);
        pl.f_y = f_y_eq;
        // deja așezată: o nouă rezolvare ar căuta din nou
        pl.perforated = Some(PerforatedPlate {
            auto_place: false,
            cx: c[0],
            cy: c[1],
            angle_deg: angle,
            ..p.clone()
        });
    }
    let info = PerforatedInfo {
        cx: c[0],
        cy: c[1],
        angle_deg: angle,
        holes,
        f_y_eq,
    };
    (out, Some(info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::{check_assembly, node_forces, node_to_assembly, AsmCase};
    use crate::node::{check_node, MemberForces, NodeCase, NodePlate, PlatePosition};
    use wc_common::{LoadDuration, ServiceClass};
    use wc_connections::FastenerKind;
    use wc_materials::StrengthClass;

    fn lbv(width: f64, length: f64) -> PerforatedPlate {
        PerforatedPlate {
            model: "LBV".into(),
            width,
            length,
            hole_d: 5.0,
            auto_place: true,
            cx: 0.0,
            cy: 0.0,
            angle_deg: 0.0,
            a3_min: 0.0,
            a4_min: 0.0,
            all_holes: false,
        }
    }

    /// Două grinzi cap la cap (întindere), plăcuțe perforate pe ambele fețe.
    fn splice(d: f64, len: f64) -> NodeSpec {
        let g = FastenerGroup {
            fastener: Fastener::new(FastenerKind::NailRing, d, len, 600.0),
            link: Link::Plate,
            rows: 1,
            per_row: 1,
            a1: 40.0,
            a2: 20.0,
            a3: 60.0,
            offset: 0.0,
            plate_position: None,
            points: vec![],
        };
        let m = |name: &str, a: f64| NodeMember {
            name: name.into(),
            material: StrengthClass::C24,
            b: 100.0,
            h: 160.0,
            angle_deg: a,
            continuous: false,
            end: 0.0,
            end_cut_deg: 0.0,
            fit: None,
            group: Some(g.clone()),
            extra_groups: vec![],
            pieces: 1,
            gap: 0.0,
        };
        NodeSpec {
            members: vec![m("stânga", 180.0), m("dreapta", 0.0)],
            plate: Some(NodePlate {
                position: PlatePosition::BothFacesSingle,
                t: 2.0,
                f_y: 250.0,
                f_u: 330.0,
                outline: vec![],
                margin: 0.0,
                fe: false,
                mesh: 0.0,
                perforated: Some(lbv(80.0, 300.0)),
            }),
            bearing: 0,
            service_class: ServiceClass::SC2,
            plastic: true,
            slip_limit: 10.0,
            rest: None,
        }
    }

    #[test]
    fn hole_pattern_matches_the_data_sheet() {
        // fișa LBV: 80×200 → 40 găuri, 100×300 → 75, 200×300 → 150, 60×140 → 21
        for (w, l, n) in [
            (80.0, 200.0, 40),
            (100.0, 300.0, 75),
            (200.0, 300.0, 150),
            (60.0, 140.0, 21),
        ] {
            let h = lbv(w, l).holes_local();
            assert_eq!(h.len(), n);
            assert!(h
                .iter()
                .all(|q| q[0].abs() <= l / 2.0 - 5.0 && q[1].abs() <= w / 2.0 - 5.0 + 1e-9));
        }
        // Rax,k = 35,6 kN la B = 80, t = 2 → Rax,d = Rax,k/γM2
        let f = f_y_equivalent(250.0, 330.0, 5.0);
        assert!((f * 80.0 * 2.0 - 35_640.0 / 1.25).abs() < 1.0);
    }

    #[test]
    fn nails_sit_in_holes_at_the_minimum_distances() {
        let s = splice(4.0, 40.0);
        let (r, info) = resolve(&s);
        let info = info.unwrap();
        // placă de 300 centrată pe rost: 15 rânduri; rămân cele la ≥ 60 mm de capăt
        assert!(
            info.angle_deg.abs() < 1e-9 && info.cy.abs() <= 1.0,
            "{info:?}"
        );
        for m in &r.members {
            let g = m.group.as_ref().unwrap();
            assert!(g.points.len() >= 16, "{}", g.points.len());
            assert!(g.a3 >= 60.0 - 1e-6);
            for q in &g.points {
                assert!(q[1].abs() <= 80.0 - 28.0 + 1e-6);
                let gl = place(*q, [0.0, 0.0], m.angle_deg);
                assert!(info
                    .holes
                    .iter()
                    .any(|h| (h[0] - gl[0]).hypot(h[1] - gl[1]) < 1e-6));
            }
        }
        // rezolvarea e idempotentă
        let (again, _) = resolve(&r);
        assert_eq!(again, r);
    }

    #[test]
    fn thicker_screws_skip_holes() {
        let n = |d: f64| {
            resolve(&splice(d, 40.0)).0.members[1]
                .group
                .as_ref()
                .unwrap()
                .points
                .len()
        };
        assert!(n(5.0) < n(4.0));
    }

    #[test]
    fn splice_capacity_and_3d_engine() {
        let s = splice(4.0, 40.0);
        let f = vec![
            MemberForces::default(),
            MemberForces {
                n: 20.0,
                v: 0.0,
                m: 0.0,
                p: 0.0,
            },
        ];
        let r = check_node(
            &s,
            &[NodeCase {
                name: "N".into(),
                duration: LoadDuration::ShortTerm,
                forces: f.clone(),
            }],
        );
        let c = &r.cases[0];
        assert!(
            r.geometry.iter().all(|g| g.utilization <= 1.0),
            "{:?}",
            r.geometry
        );
        assert!(!c.mechanism && c.utilization < 1.0, "{c:?}");
        // secțiunea plăcilor: 20 kN / (2 · 35,64/1,25)
        let pl = c
            .plate
            .iter()
            .find(|k| k.title.contains("secțiunea plăcii"))
            .unwrap();
        assert!(
            (pl.utilization - 20.0 / (2.0 * 35.64 / 1.25)).abs() < 0.01,
            "{pl:?}"
        );
        // motorul 3D: aceeași forță pe tijă, distanțele verificate pe găurile decalate
        let a = node_to_assembly(&s).unwrap();
        assert_eq!(a.plates.len(), 2);
        assert_eq!(a.groups.len(), 4);
        let rep = check_assembly(
            &a,
            &[AsmCase {
                name: "N".into(),
                duration: LoadDuration::ShortTerm,
                forces: node_forces(&s, &f),
            }],
        );
        let k = &rep.cases[0];
        assert!(!k.mechanism, "{:?}", rep.notes);
        assert!(k.utilization < 1.0, "{:?}", k.groups);
        let sum: f64 = k
            .fasteners
            .iter()
            .filter(|x| a.groups[x.group].member == 1)
            .map(|x| x.f_lat)
            .sum();
        assert!((sum - 20.0).abs() < 1.0, "{sum}");
    }

    #[test]
    fn long_nails_from_both_faces_are_flagged() {
        // 4×100 în 100 mm: b − t_pen = 2 mm < 4d
        let r = check_node(&splice(4.0, 100.0), &[]);
        assert!(r
            .geometry
            .iter()
            .any(|g| g.title.contains("cele două fețe") && g.utilization > 1.0));
    }

    #[test]
    fn plate_too_short_is_reported() {
        let mut s = splice(4.0, 40.0);
        s.plate.as_mut().unwrap().perforated = Some(lbv(80.0, 60.0));
        let r = check_node(&s, &[]);
        assert!(r.geometry.iter().any(|g| g.title.contains("nicio gaură")));
        assert!(node_to_assembly(&s).is_err());
    }
}
