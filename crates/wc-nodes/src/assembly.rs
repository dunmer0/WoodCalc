//! Piesă metalică liberă (editorul de plăci 3D): plăci plane oarecare în spațiu, sudate între ele,
//! piese de lemn prinse cu tije prin plăci, ancore în beton sub o placă.
//!
//! Modelul:
//! - piesa metalică (toate plăcile sudate) e un corp rigid fix; fiecare piesă de lemn e un corp
//!   rigid cu 6 grade de libertate, încărcat cu eforturile ei în punctul de referință;
//! - fiecare tijă e un arc între piesă și placă: Ku = 2/3·Kser pe plan în planul plăcii
//!   (elasto-plastic, plafonat la Fv,Rd pentru modurile ductile) și o rigiditate axială în lungul
//!   tijei; capătul unei piese care apasă pe o placă e un contact doar la compresiune;
//! - forțele din tije și contacte încarcă plăcile; fiecare placă își duce forțele (cu ale plăcilor
//!   sudate pe ea) prin sudura de pe placa-părinte, până la placa-rădăcină;
//! - placa-rădăcină cu ancore stă pe beton: corp rigid pe resorturi de beton (doar compresiune,
//!   pe aria efectivă EN 1993-1-8 6.2.5) și ancore (doar întindere).
//!
//! Unități în interior: N, mm, Nmm. La granița JSON: kN, kNm, mm.

use wc_common::{v, CheckResult};
use wc_connections::fastener::FastenerKind;
use wc_connections::joint::{JointMember, JointSpec, JointType};
use wc_connections::slip::k_ser;
use wc_materials::coefficients::gamma_m;

use crate::anchors::{check_group, GroupLoad};
use crate::geometry::{area, inside, P2};
use crate::node::opposite_check;
use crate::shoe::{Anchors, Hole3, Plate3, PlateItem};
use crate::steel::{f_jd, fillet_rd, GAMMA_M0};
use crate::v3::*;

mod shellfe;
mod timberfe;

mod base_plate;
mod case;
mod convert;
mod types;
mod welds;
use base_plate::*;
use case::*;
pub use convert::*;
pub use types::*;
use welds::*;
#[cfg(test)]
mod cmp_node;
#[cfg(test)]
mod cmp_shoe;
#[cfg(test)]
mod tests;

/// Câte ipoteze își păstrează câmpurile FE în raport.
const FIELD_CASES: usize = 12;

/// Datele unei tije pregătite pentru calcul.
#[derive(Debug, Clone)]
struct Fx {
    group: usize,
    member: usize,
    /// Punctele de pe plăci (1 sau 2) și plăcile
    points: Vec<(usize, V3)>,
    nrm: V3,
    /// Rigiditatea laterală și axială a unui arc (pe punct) [N/mm]
    k_lat: f64,
    k_ax: f64,
    js: JointSpec,
    /// Coordonatele pe piesă: s în lungul fibrelor, y transversal pe față
    s: f64,
    y: f64,
    face: f64,
    t_pen: f64,
}

/// Eroarea estimată a tensiunilor peste care rafinarea adaptivă micșorează ochiul
const ZZ_TARGET: f64 = 0.15;
/// Limita de noduri FE pe toate plăcile, ca rafinarea să nu facă un calcul prea lung
const ADAPT_MAX_NODES: usize = 40_000;

struct Prepared {
    frames: Vec<Frame>,
    mframes: Vec<(V3, V3, V3)>,
    fx: Vec<Fx>,
    /// Sudurile fiecărei plăci pe placa-părinte și pe celelalte plăci de deasupra ei
    welds: Vec<Vec<(usize, Weld)>>,
    order: Vec<usize>,
    kef: Vec<(usize, f64)>,
    shell: Option<shellfe::ShellModel>,
    /// Lemnul în FE: modelele, gradele de libertate δ (în plan) ale fiecărei tije
    /// (indice după cele 6·nm ale pieselor, axele e, w) și numărul lor
    timber: Vec<timberfe::TimberFe>,
    fx_delta: Vec<Option<(usize, V3, V3)>>,
    nd: usize,
    /// Factorul ochiului pe fiecare placă (rafinarea adaptivă); lipsă = 1
    mesh_scale: Vec<f64>,
}

fn member_axes(m: &AsmMember) -> (V3, V3, V3) {
    let e = unit3(m.axis, [1.0, 0.0, 0.0]);
    let up = sub3(m.up, scale3(e, dot3(m.up, e)));
    let nh = unit3(
        up,
        if e[2].abs() < 0.9 {
            unit3(cross3(cross3(e, [0.0, 0.0, 1.0]), e), [0.0, 0.0, 1.0])
        } else {
            [1.0, 0.0, 0.0]
        },
    );
    let bd = cross3(e, nh);
    (e, nh, bd)
}

fn plate_area(p: &AsmPlate) -> f64 {
    area(&p.outline).abs()
}

/// Verifică piesa metalică pentru ipotezele date.
pub fn check_assembly(sp: &AssemblySpec, given: &[AsmCase]) -> AssemblyReport {
    // ce trece prin contactul dintre grindă și stâlp nu mai trece prin tije
    let relieved: Vec<AsmCase>;
    let cases = match &sp.rest {
        Some(q) => {
            relieved = given
                .iter()
                .map(|c| {
                    let mut c = c.clone();
                    q.relieve_ends(&mut c.forces);
                    c
                })
                .collect();
            &relieved[..]
        }
        None => given,
    };
    let mut notes: Vec<String> = Vec::new();
    let mut geometry: Vec<CheckResult> = Vec::new();
    let np = sp.plates.len();
    let nm = sp.members.len();
    let frames: Vec<Frame> = sp
        .plates
        .iter()
        .map(|p| Frame::new(p.origin, p.u, p.v))
        .collect();
    let mframes: Vec<(V3, V3, V3)> = sp.members.iter().map(member_axes).collect();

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

    let mut welds: Vec<Vec<(usize, Weld)>> = vec![Vec::new(); np];
    for &i in &order {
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

    // capătul piesei: în origine, perpendicular pe axă, sau tăiat pe fața plăcii pe care apasă
    let end_s = |mi: usize, y: f64, z: f64| -> f64 {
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
        0.0
    };
    // ---- tijele ----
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
                    continue;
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
                s: dot3(rel, e) - end_s(g.member, dot3(rel, nh), dot3(rel, bd)),
                y: dot3(rel, wdir),
                face,
                t_pen,
            });
        }
    }
    // cuie / șuruburi din plăci pe fețe opuse, în aceleași poziții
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
    // nef: tijele pe un rând paralel cu fibrele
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
    if sp.fe_timber && geometry.iter().all(|c| c.utilization.is_finite()) {
        for mi in 0..nm {
            match timberfe::TimberFe::build(sp, &prep, mi) {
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
        let cps = contact_points(sp, &prep);
        match shellfe::ShellModel::build(sp, &prep, &cps) {
            Ok(m) => prep.shell = Some(m),
            Err(e) => notes.push(format!(
                "Elementele finite nu s-au putut folosi ({e}); piesa metalică e luată rigidă."
            )),
        }
    }

    // ---- desen și extras ----
    let mut plates3 = Vec::new();
    let mut items = Vec::new();
    let mut mass = 0.0;
    for (i, p) in sp.plates.iter().enumerate() {
        let f = &prep.frames[i];
        let (mut u0, mut u1, mut v0, mut v1) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for q in &p.outline {
            u0 = u0.min(q[0]);
            u1 = u1.max(q[0]);
            v0 = v0.min(q[1]);
            v1 = v1.max(q[1]);
        }
        let kg = plate_area(p) * p.t * 7.85e-6;
        mass += kg;
        plates3.push(Plate3 {
            name: p.name.clone(),
            kind: if p.parent.is_none() {
                "base".into()
            } else {
                "plate".into()
            },
            outline: p.outline.iter().map(|q| f.to_global(*q)).collect(),
            normal: f.n,
            t: p.t,
            width: (v1 - v0).max(0.0),
            length: (u1 - u0).max(0.0),
        });
        items.push(PlateItem {
            label: format!(
                "{}: PL {:.0} × {:.0} × {:.0} mm{} · {:.2} kg",
                p.name,
                p.t,
                (u1 - u0).max(0.0),
                (v1 - v0).max(0.0),
                if p.outline.len() > 4 { " (contur)" } else { "" },
                kg
            ),
            count: 1,
        });
    }
    let mut holes = Vec::new();
    for f in &prep.fx {
        let g = &sp.groups[f.group];
        let len = match g.layout {
            AsmLayout::Through { .. } => {
                let (a, b) = (f.points[0].1, f.points[1].1);
                norm3(sub3(b, a)) + 2.0 * sp.plates[g.plate].t
            }
            AsmLayout::Slot => f.t_pen.max(g.fastener.d),
            AsmLayout::Single => g.fastener.length,
        };
        // tija intră în piesă: dinspre placă spre centrul piesei
        let m = &sp.members[f.member];
        let p0 = f.points[0].1;
        let to_m = dot3(sub3(m.origin, p0), f.nrm);
        let dir = if to_m >= 0.0 {
            f.nrm
        } else {
            scale3(f.nrm, -1.0)
        };
        let start = match g.layout {
            AsmLayout::Slot => sub3(p0, scale3(dir, len / 2.0)),
            _ => sub3(p0, scale3(dir, sp.plates[g.plate].t)),
        };
        holes.push(Hole3 {
            p: start,
            dir,
            length: len,
            d: g.fastener.d,
            kind: format!("{:?}", g.fastener.kind).to_lowercase(),
        });
    }
    let members3: Vec<Vec<V3>> = sp
        .members
        .iter()
        .zip(&prep.mframes)
        .map(|(m, &(e, nh, bd))| {
            let s0 = if m.continuous { -m.length } else { 0.0 };
            let mut c = Vec::with_capacity(8);
            for s in [s0, m.length] {
                for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    c.push(add3(
                        m.origin,
                        add3(
                            scale3(e, s),
                            add3(scale3(nh, a * m.h / 2.0), scale3(bd, b * m.b / 2.0)),
                        ),
                    ));
                }
            }
            c
        })
        .collect();
    let mut welds3 = Vec::new();
    for (i, ws) in prep.welds.iter().enumerate() {
        for (p, w) in ws {
            let f = &prep.frames[*p];
            // pe fața plăcii-țintă dinspre placa sudată
            let side = if f.local(prep.frames[i].o)[2] >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let lift = side * sp.plates[*p].t / 2.0;
            for l in &w.cordons {
                let a = add3(f.to_global(l.a), scale3(f.n, lift));
                let b = add3(f.to_global(l.b), scale3(f.n, lift));
                welds3.push([a, b]);
            }
        }
    }

    // ---- ipotezele ----
    // ipotezele sunt independente: se calculează în paralel
    let run_all = |prep: &Prepared, notes: &mut Vec<String>| -> Vec<AsmCaseResult> {
        let nth = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 16)
            .min(cases.len().max(1));
        let one = |c: &AsmCase, notes: &mut Vec<String>| {
            let r = run_case(sp, prep, c, notes);
            if sp.plate_plastic && prep.shell.is_some() {
                shellfe::plastic_case(sp, prep, c, r, notes)
            } else {
                r
            }
        };
        let mut slots: Vec<Option<(AsmCaseResult, Vec<String>)>> = vec![None; cases.len()];
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..nth)
                .map(|_| {
                    scope.spawn(|| {
                        let mut got = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if i >= cases.len() {
                                break;
                            }
                            let mut n = Vec::new();
                            let r = one(&cases[i], &mut n);
                            got.push((i, r, n));
                        }
                        got
                    })
                })
                .collect();
            for h in handles {
                for (i, r, n) in h.join().expect("fir de calcul") {
                    slots[i] = Some((r, n));
                }
            }
        });
        let mut out = Vec::with_capacity(cases.len());
        for s in slots.into_iter().flatten() {
            notes.extend(s.1);
            out.push(s.0);
        }
        out
    };
    let mut case_notes = Vec::new();
    let mut out = run_all(&prep, &mut case_notes);
    // rafinarea adaptivă după estimatorul ZZ (Larson & Bengzon, cap. 4): ochiul se
    // înjumătățește pe plăcile cu eroarea mare, apoi ipotezele se recalculează
    if sp.fe_adaptive {
        for _ in 0..2 {
            let Some(sh) = prep.shell.as_ref() else { break };
            let np = sp.plates.len();
            let mut worst = vec![0.0f64; np];
            for r in &out {
                if r.fe_u.is_empty() {
                    continue;
                }
                for (pl, (z, _)) in sh.zz_plates(sp, &prep, &r.fe_u).into_iter().enumerate() {
                    worst[pl] = worst[pl].max(z);
                }
            }
            let nodes: usize = sh.report_meshes().iter().map(|m| m.nodes.len()).sum();
            if prep.mesh_scale.len() != np {
                prep.mesh_scale = vec![1.0; np];
            }
            let mut changed = Vec::new();
            let meshes = sh.report_meshes();
            for (pl, &w) in worst.iter().enumerate() {
                let h = meshes.get(pl).map_or(0.0, |m| m.h);
                if w > ZZ_TARGET && h >= 4.0 && nodes * 4 <= ADAPT_MAX_NODES {
                    prep.mesh_scale[pl] *= 0.5;
                    changed.push(format!(
                        "{} ({:.0}% → ochi {:.1} mm)",
                        sp.plates[pl].name,
                        100.0 * worst[pl],
                        h / 2.0
                    ));
                }
            }
            if changed.is_empty() {
                break;
            }
            let cps = contact_points(sp, &prep);
            match shellfe::ShellModel::build(sp, &prep, &cps) {
                Ok(m) => prep.shell = Some(m),
                Err(_) => break,
            }
            notes.push(format!(
                "Rafinare adaptivă după eroarea estimată (ZZ > {:.0}%): {}.",
                100.0 * ZZ_TARGET,
                changed.join(", ")
            ));
            case_notes.clear();
            out = run_all(&prep, &mut case_notes);
        }
    }
    notes.extend(case_notes);
    if sp.plate_buckling {
        if let Some(el) = prep.shell.as_ref() {
            shellfe::buckling_cases(sp, &prep, el, &mut out, &mut notes);
        }
    }
    if let Some(q) = &sp.rest {
        for (r, c) in out.iter_mut().zip(given) {
            let p = c.forces.get(q.post).map_or(0.0, |f| f.p);
            if let Some(k) = q.check(p, sp.service_class, c.duration) {
                r.utilization = r.utilization.max(k.utilization);
                r.groups.push(("Contact".into(), vec![k]));
            }
        }
    }
    let mut governing = None;
    let mut max_u = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    for (i, r) in out.iter().enumerate() {
        if governing.is_none() || r.utilization > out[governing.unwrap_or(0)].utilization {
            governing = Some(i);
        }
        max_u = max_u.max(r.utilization);
    }
    // câmpurile (tensiuni, deplasări pe noduri) sunt mari: se păstrează doar pentru cele mai
    // solicitate ipoteze, rotunjite la 4 cifre semnificative
    let mut rank: Vec<usize> = (0..out.len()).collect();
    rank.sort_by(|&a, &b| out[b].utilization.total_cmp(&out[a].utilization));
    for (k, &i) in rank.iter().enumerate() {
        let r = &mut out[i];
        if k < FIELD_CASES {
            for v in r.plate_vm.iter_mut().chain(r.timber_util.iter_mut()) {
                v.iter_mut().for_each(|x| *x = round4(*x));
            }
            for v in r.plate_u.iter_mut() {
                v.iter_mut()
                    .for_each(|p| p.iter_mut().for_each(|x| *x = round4(*x)));
            }
        } else {
            r.plate_vm.iter_mut().for_each(Vec::clear);
            r.timber_util.iter_mut().for_each(Vec::clear);
            r.plate_u.iter_mut().for_each(Vec::clear);
        }
    }
    if out.len() > FIELD_CASES && (prep.shell.is_some() || !prep.timber.is_empty()) {
        notes.push(format!("Tensiunile pe elemente finite se afișează pentru cele mai solicitate {FIELD_CASES} ipoteze; verificările se fac în toate."));
    }
    notes.sort();
    notes.dedup();
    match sp.spacing {
        SpacingCheck::All => {}
        SpacingCheck::Loaded => notes.push("Distanțele minime ale tijelor se verifică doar în ipotezele în care grupul e încărcat semnificativ (tija cea mai solicitată ≥ 10% din Fv,Rd).".into()),
        SpacingCheck::Off => notes.push("Distanțele minime ale tijelor NU sunt verificate (alegerea utilizatorului): trebuie verificate separat (EC5 Tabel 8.2–8.6).".into()),
    }
    if !prep.timber.is_empty() {
        notes.push("Lemnul din zona tijelor e în element finit: stare plană de tensiune ortotropă (E90 = E0/30, G), în planul feței străpunse, legat rigid de piesă la 2·lățimea feței după ultima tijă. σ0 și τ verificate elastic în afara zonei 1,5·d din jurul tijelor; întinderea ⟂ fibre e doar informativă (EC5 o acoperă prin distanțele minime și 8.1.4). Contactul pe capăt rămâne pe piesa rigidă.".into());
    }
    if prep.shell.is_some() {
        notes.push(if sp.plate_plastic {
            "Plăcile sunt elemente finite shell (membrană CST + încovoiere DKT), sudate rigid pe muchii; tijele și ancorele se prind prin inele rigide care se pot roti. Oțelul e elastic-perfect plastic (metoda secantei pe fiecare triunghi, criteriul Ilyushin n² + |m| ≤ 1); unde placa curge se verifică deformația plastică ≤ 5% (EN 1993-1-5 C.8), în afara zonei găurilor. Sudurile din forțele de pe muchie.".into()
        } else {
            "Plăcile sunt elemente finite shell (membrană CST + încovoiere DKT, elastic), sudate rigid pe muchii; tijele și ancorele se prind prin inele rigide care se pot roti. Tensiunea von Mises e verificată elastic (acoperitor față de calculul plastic), în afara zonei găurilor; sudurile din forțele de pe muchie.".into()
        });
    }
    notes.push(format!(
        "{}; piesele de lemn sunt corpuri rigide legate de plăci prin tije-arc (Ku = 2/3·Kser{}).",
        if prep.shell.is_some() {
            "Piesa metalică e în element finit"
        } else {
            "Piesa metalică e un corp rigid"
        },
        if sp.plastic {
            ", plasticizare la Fv,Rd pentru modurile ductile"
        } else {
            ""
        }
    ));
    if sp.anchors.is_some() && prep.shell.is_some() {
        notes.push("Betonul sub placa de bază: un resort doar la compresiune sub fiecare nod (k = 100 N/mm³), presiunea maximă elastică comparată cu fjd (acoperitor); ancorele doar la întindere în lungul lor și la forfecare. Frecarea nu se ia în calcul.".into());
    } else if sp.anchors.is_some() {
        notes.push("Betonul sub placa de bază: resorturi doar la compresiune pe aria efectivă (c din EN 1993-1-8 6.2.5), k = 100 N/mm³; presiunea maximă elastică comparată cu fjd (acoperitor). Forfecarea merge pe ancore, frecarea nu se ia în calcul.".into());
    }
    AssemblyReport {
        plates: plates3,
        holes,
        members: members3,
        welds: welds3,
        items,
        mass,
        geometry,
        cases: out,
        governing,
        max_utilization: max_u,
        notes,
        meshes: prep
            .shell
            .as_ref()
            .map(|m| m.report_meshes())
            .unwrap_or_default(),
        timber: prep.timber.iter().map(|t| t.mesh3(sp)).collect(),
    }
}
