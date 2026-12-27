//! Pregătirea piesei metalice pentru calcul: reperele plăcilor și ale pieselor, ordinea
//! plăcilor, sudurile găsite din geometrie, tijele cu rigiditățile lor și modelele FE.

use wc_common::{v, CheckResult};
use wc_connections::fastener::FastenerKind;
use wc_connections::joint::{JointMember, JointSpec, JointType};
use wc_connections::slip::k_ser;

use crate::geometry::inside;
use crate::node::opposite_check;

use super::*;

/// Verificările de alcătuire merg în `geometry`, observațiile în `notes`.
pub(super) fn prepare(
    sp: &AssemblySpec,
    geometry: &mut Vec<CheckResult>,
    notes: &mut Vec<String>,
) -> Prepared {
    let np = sp.plates.len();
    let nm = sp.members.len();
    let frames: Vec<Frame> = sp
        .plates
        .iter()
        .map(|p| Frame::new(p.origin, p.u, p.v))
        .collect();
    let mframes: Vec<(V3, V3, V3)> = sp.members.iter().map(member_axes).collect();

    let order = plate_order(sp, geometry);
    let welds = plate_welds(sp, &frames, &order, geometry);
    let fx = fasteners(sp, &frames, &mframes, geometry);
    opposite_faces(sp, &fx, geometry);
    let kef = rows(sp, &fx);
    // ---- contactele ----
    for c in &sp.contacts {
        if c.member >= nm || c.plate >= np {
            geometry.push(CheckResult::new_or_zero(
                "contact",
                "Contactul are o piesă sau o placă inexistentă",
                f64::INFINITY,
                vec![],
            ));
        }
    }

    let mut prep = Prepared {
        frames,
        mframes,
        fx,
        welds,
        order,
        kef,
        shell: None,
        timber: Vec::new(),
        fx_delta: Vec::new(),
        nd: 0,
        mesh_scale: Vec::new(),
    };
    prep.fx_delta = vec![None; prep.fx.len()];
    build_fe(sp, &mut prep, geometry, notes);
    prep
}

/// Ordinea plăcilor, rădăcinile întâi. Plăcile fără contur, părinții lipsă și cercurile de
/// suduri ies la alcătuire.
fn plate_order(sp: &AssemblySpec, geometry: &mut Vec<CheckResult>) -> Vec<usize> {
    let np = sp.plates.len();
    for p in &sp.plates {
        if p.outline.len() < 3 || plate_area(p) < 1.0 || p.t <= 0.0 {
            geometry.push(CheckResult::new_or_zero(
                "placă",
                format!("{}: conturul are cel puțin 3 colțuri și grosime", p.name),
                f64::INFINITY,
                vec![],
            ));
        }
    }
    // ordinea plăcilor (rădăcini întâi); ciclurile și părinții lipsă
    let mut depth = vec![usize::MAX; np];
    #[allow(clippy::needless_range_loop)]
    for i in 0..np {
        let mut j = i;
        let mut d = 0;
        let mut ok = true;
        while let Some(p) = sp.plates[j].parent {
            if p >= np || p == j || d > np {
                ok = false;
                break;
            }
            j = p;
            d += 1;
        }
        if ok {
            depth[i] = d;
        } else {
            geometry.push(CheckResult::new_or_zero(
                "placă",
                format!(
                    "{}: placa-părinte nu există sau sudurile fac un cerc",
                    sp.plates[i].name
                ),
                f64::INFINITY,
                vec![],
            ));
        }
    }
    let mut order: Vec<usize> = (0..np).filter(|&i| depth[i] != usize::MAX).collect();
    order.sort_by_key(|&i| depth[i]);
    order
}

/// Sudurile fiecărei plăci pe plăcile de deasupra ei (părinte, bunic…), găsite din geometrie.
fn plate_welds(
    sp: &AssemblySpec,
    frames: &[Frame],
    order: &[usize],
    geometry: &mut Vec<CheckResult>,
) -> Vec<Vec<(usize, Weld)>> {
    let np = sp.plates.len();
    let mut welds: Vec<Vec<(usize, Weld)>> = vec![Vec::new(); np];
    for &i in order {
        let mut anc = sp.plates[i].parent;
        while let Some(p) = anc {
            let w = find_weld(&sp.plates[i], &frames[i], &sp.plates[p], &frames[p]);
            if Some(p) == sp.plates[i].parent && w.cordons.is_empty() {
                geometry.push(CheckResult::new_or_zero(
                    "sudură",
                    format!(
                        "{}: nicio muchie nu stă pe fața plăcii {} (sudura lipsește)",
                        sp.plates[i].name, sp.plates[p].name
                    ),
                    f64::INFINITY,
                    vec![],
                ));
            }
            if !w.cordons.is_empty() {
                welds[i].push((p, w));
            }
            anc = sp.plates[p].parent;
        }
    }
    welds
}

/// Capătul piesei `mi` pe fibra (y, z): în origine, perpendicular pe axă, sau tăiat pe fața
/// plăcii pe care apasă.
fn end_s(
    sp: &AssemblySpec,
    frames: &[Frame],
    mframes: &[(V3, V3, V3)],
    mi: usize,
    y: f64,
    z: f64,
) -> f64 {
    let np = sp.plates.len();
    let m = &sp.members[mi];
    let (e, nh, bd) = mframes[mi];
    for c in sp
        .contacts
        .iter()
        .filter(|c| c.member == mi && c.plate < np)
    {
        let pf = &frames[c.plate];
        let den = dot3(e, pf.n);
        if den.abs() < 0.1 {
            continue;
        }
        let p0 = add3(m.origin, add3(scale3(nh, y), scale3(bd, z)));
        let side = if pf.local(m.origin)[2] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let gap = pf.local(p0)[2] - side * sp.plates[c.plate].t / 2.0;
        return -gap / den;
    }
    y * m.end_tan
}

/// Tijele tuturor grupurilor, pregătite pentru calcul.
fn fasteners(
    sp: &AssemblySpec,
    frames: &[Frame],
    mframes: &[(V3, V3, V3)],
    geometry: &mut Vec<CheckResult>,
) -> Vec<Fx> {
    let np = sp.plates.len();
    let nm = sp.members.len();
    let mut fx: Vec<Fx> = Vec::new();
    for (gi, g) in sp.groups.iter().enumerate() {
        if g.plate >= np || g.member >= nm {
            geometry.push(CheckResult::new_or_zero(
                "tije",
                format!("Grupul {}: placa sau piesa nu există", gi + 1),
                f64::INFINITY,
                vec![],
            ));
            continue;
        }
        group_fasteners(sp, frames, mframes, gi, geometry, &mut fx);
    }
    fx
}

/// Tijele unui grup: îmbinarea echivalentă pentru capacitate (EC5 8.2), rigiditățile arcurilor
/// și punctele de pe plăci.
fn group_fasteners(
    sp: &AssemblySpec,
    frames: &[Frame],
    mframes: &[(V3, V3, V3)],
    gi: usize,
    geometry: &mut Vec<CheckResult>,
    fx: &mut Vec<Fx>,
) {
    let np = sp.plates.len();
    let g = &sp.groups[gi];
    let pl = &sp.plates[g.plate];
    let fr = &frames[g.plate];
    let m = &sp.members[g.member];
    let (e, nh, bd) = mframes[g.member];
    let nrm = fr.n;
    // fața străpunsă: grosimea în lungul tijei și lățimea feței
    let (tm, face, wdir) = if dot3(nrm, bd).abs() >= dot3(nrm, nh).abs() {
        (m.b, m.h, nh)
    } else {
        (m.h, m.b, bd)
    };
    let rho_m = wc_common::units::in_kg_m3(m.material.props().rho_mean);
    let (joint, planes, plate2) = match g.layout {
        AsmLayout::Single => (JointType::SteelSingle { plate_t: pl.t }, 1.0, None),
        AsmLayout::Through { plate2 } => {
            if plate2 >= np || plate2 == g.plate {
                geometry.push(CheckResult::new_or_zero(
                    "tije",
                    format!("Grupul {}: a doua placă nu există", gi + 1),
                    f64::INFINITY,
                    vec![],
                ));
                return;
            }
            (JointType::SteelOuter { plate_t: pl.t }, 2.0, Some(plate2))
        }
        AsmLayout::Slot => (JointType::SteelCenter { plate_t: pl.t }, 2.0, None),
    };
    let js = JointSpec {
        joint,
        fastener: g.fastener,
        member1: JointMember {
            material: m.material,
            t: tm,
            h: face,
        },
        member2: None,
        angle_deg: 0.0,
        both_faces: false,
        rows: 1,
        per_row: g.points.len().max(1),
        a1: 0.0,
        a2: 0.0,
        a3: 0.0,
        service_class: sp.service_class,
        seismic: false,
        member2_end: false,
        skip_spacing: true,
        strap: None,
        end_tearing: false,
    };
    let ks = k_ser(&g.fastener, rho_m, None) * planes;
    let ku = ks * 2.0 / 3.0;
    let t_pen = match g.layout {
        AsmLayout::Single => (g.fastener.length - pl.t).clamp(0.0, tm),
        _ => tm,
    };
    let springs = if plate2.is_some() { 2.0 } else { 1.0 };
    let k_lat = ku / springs;
    let k_ax = match (g.layout, g.fastener.kind) {
        (AsmLayout::Single, FastenerKind::Screw) => {
            // Kser,ax ≈ 25·d·ℓef (orientativ)
            25.0 * g.fastener.d * t_pen.max(g.fastener.d)
        }
        (AsmLayout::Single, FastenerKind::Dowel) => 0.01 * k_lat,
        (AsmLayout::Single, k) if k.is_nail() => 0.2 * k_lat,
        _ => k_lat,
    };
    for &pt in &g.points {
        let p = fr.to_global(pt);
        if !inside(&pl.outline, pt) {
            geometry.push(CheckResult::new_or_zero(
                "tije",
                format!("{}: o tijă e în afara plăcii", pl.name),
                f64::INFINITY,
                vec![v("u", pt[0], "mm"), v("v", pt[1], "mm")],
            ));
        }
        let mut points = vec![(g.plate, p)];
        if let Some(p2) = plate2 {
            let f2 = &frames[p2];
            let den = dot3(nrm, f2.n);
            if den.abs() < 1e-6 {
                geometry.push(CheckResult::new_or_zero(
                    "tije",
                    format!("Grupul {}: plăcile nu sunt paralele", gi + 1),
                    f64::INFINITY,
                    vec![],
                ));
                continue;
            }
            let tt = dot3(sub3(f2.o, p), f2.n) / den;
            points.push((p2, add3(p, scale3(nrm, tt))));
        }
        let rel = sub3(p, m.origin);
        fx.push(Fx {
            group: gi,
            member: g.member,
            points,
            nrm,
            k_lat,
            k_ax,
            js: js.clone(),
            s: dot3(rel, e) - end_s(sp, frames, mframes, g.member, dot3(rel, nh), dot3(rel, bd)),
            y: dot3(rel, wdir),
            along: dot3(rel, e),
            face,
            t_pen,
        });
    }
}

/// Cuie sau șuruburi bătute din plăci de pe fețe opuse, în aceleași poziții.
fn opposite_faces(sp: &AssemblySpec, fx: &[Fx], geometry: &mut Vec<CheckResult>) {
    for (a, ga) in sp.groups.iter().enumerate() {
        for (b, gb) in sp.groups.iter().enumerate().skip(a + 1) {
            if ga.member != gb.member
                || ga.layout != AsmLayout::Single
                || gb.layout != AsmLayout::Single
                || matches!(ga.fastener.kind, FastenerKind::Bolt | FastenerKind::Dowel)
            {
                continue;
            }
            let of = |g: usize| fx.iter().filter(move |f| f.group == g);
            let meet = of(a).any(|x| {
                of(b).any(|y| {
                    let d = sub3(y.points[0].1, x.points[0].1);
                    let along = dot3(d, x.nrm);
                    let side = norm3(sub3(d, scale3(x.nrm, along)));
                    along.abs() > x.js.member1.t && side < ga.fastener.d + gb.fastener.d
                })
            });
            if let (true, Some(x), Some(y)) = (meet, of(a).next(), of(b).next()) {
                geometry.push(opposite_check(
                    &ga.fastener,
                    x.js.member1.t,
                    x.t_pen.max(y.t_pen),
                    &sp.members[ga.member].name,
                ));
            }
        }
    }
}

/// n_ef: pe fiecare grup, cel mai lung rând de tije paralel cu fibrele și pasul lui minim.
fn rows(sp: &AssemblySpec, fx: &[Fx]) -> Vec<(usize, f64)> {
    let mut kef: Vec<(usize, f64)> = Vec::new();
    for gi in 0..sp.groups.len() {
        let pts: Vec<&Fx> = fx.iter().filter(|f| f.group == gi).collect();
        let mut best = (1usize, 0.0f64);
        for a in &pts {
            let mut row: Vec<f64> = pts
                .iter()
                .filter(|b| (b.y - a.y).abs() < 1.0)
                .map(|b| b.s)
                .collect();
            row.sort_by(|x, y| x.total_cmp(y));
            if row.len() > best.0 {
                let a1 = row
                    .windows(2)
                    .map(|w| w[1] - w[0])
                    .fold(f64::INFINITY, f64::min);
                best = (row.len(), a1);
            }
        }
        kef.push(best);
    }
    kef
}

/// Modelele FE cerute (lemnul din zona tijelor, plăcile shell), dacă alcătuirea e în regulă.
fn build_fe(
    sp: &AssemblySpec,
    prep: &mut Prepared,
    geometry: &[CheckResult],
    notes: &mut Vec<String>,
) {
    let nm = sp.members.len();
    if sp.fe_timber && geometry.iter().all(|c| c.utilization.is_finite()) {
        for mi in 0..nm {
            match timberfe::TimberFe::build(sp, prep, mi) {
                Some(Ok(t)) => {
                    let base = prep.nd;
                    for &(fi, k) in &t.fx_point {
                        prep.fx_delta[fi] = Some((base + 2 * k, t.e, t.w));
                    }
                    prep.nd += 2 * t.npts();
                    prep.timber.push(t);
                }
                Some(Err(e)) => notes.push(e),
                None => {}
            }
        }
    }
    if sp.fe && geometry.iter().all(|c| c.utilization.is_finite()) {
        let cps = contact_points(sp, prep);
        match shellfe::ShellModel::build(sp, prep, &cps) {
            Ok(m) => prep.shell = Some(m),
            Err(e) => notes.push(format!(
                "Elementele finite nu s-au putut folosi ({e}); piesa metalică e luată rigidă."
            )),
        }
    }
}
