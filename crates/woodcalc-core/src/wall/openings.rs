//! Golurile: buiandrugul (grindă plină sau Vierendeel), montanții scurți de sub el și montanții
//! întregi de lângă gol.

use wc_common::units::{in_m, in_mm, kn, kn_per_m, knm, m, mm};
use wc_common::{v, CheckResult, GRAVITY};
use wc_ec5::sls::{check_deflection, udl_deflection, BeamScheme, DeflectionInput};
use wc_ec5::{check_member, Bearing, DesignForces, Stability};

use super::context::{WallCtx, WallParts};
use super::studs::{envelope, stud_stations, with_stability, StudLoads};
use super::vierendeel::{analyze_vierendeel, VierendeelSpec};
use super::{LintelResult, WallError, WallMemberResult, WallOpening, WallVierendeel};

/// Forța concentrată de la abscisa `x` cade deasupra golului (cu 5 cm de fiecare parte).
pub(super) fn over(o: &WallOpening, x: f64) -> bool {
    x > o.x - 0.05 && x < o.x + o.width + 0.05
}

/// Încărcarea uniformă care dă pe grinda simplu rezemată cel puțin momentul maxim și reacțiunea
/// cea mai mare din forțele concentrate (x, P).
pub(super) fn equivalent_udl(points: &[(f64, f64)], span: f64) -> f64 {
    let total: f64 = points.iter().map(|p| p.1).sum();
    let right: f64 = points.iter().map(|(x, p)| p * x / span).sum();
    let left = total - right;
    let moment = points
        .iter()
        .map(|(x, _)| {
            let m = points
                .iter()
                .filter(|q| q.0 < *x)
                .map(|(y, p)| p * (x - y))
                .sum::<f64>();
            (left * x - m).abs()
        })
        .fold(0.0, f64::max);
    let q = (8.0 * moment / (span * span)).max(2.0 * left.abs().max(right.abs()) / span);
    q * if total < 0.0 { -1.0 } else { 1.0 }
}

/// Fiecare gol: buiandrugul, montanții scurți care îl țin și montanții întregi de lângă gol.
pub(super) fn openings(cx: &WallCtx, out: &mut WallParts) -> Result<(), WallError> {
    for (k, o) in cx.inp.openings.iter().enumerate() {
        let nm = format!("Gol {} ({:.2}×{:.2} m)", k + 1, o.width, o.height);
        let (span, q) = lintel_load(cx, o);
        side_studs(cx, o, &nm, span, &q, out);
        match &o.vierendeel {
            Some(vs) => vierendeel_lintel(cx, o, vs, &nm, span, &q, out)?,
            None => solid_lintel(cx, o, &nm, span, q, out),
        }
    }
    // îmbinările diagonalelor din buiandrugii Vierendeel
    let WallParts {
        joints,
        vierendeels,
        ..
    } = out;
    joints.extend(vierendeels.iter().filter_map(|vr| {
        vr.result.diagonal_joint.clone().map(|mut j| {
            j.name = format!(
                "{} · {}",
                j.name,
                vr.name.replace("Buiandrug Vierendeel · ", "")
            );
            j
        })
    }));
    Ok(())
}

/// Deschiderea de calcul a buiandrugului (între axele montanților scurți) [m] și încărcarea lui
/// pe acțiuni [kN/m]: ce vine de sus, forțele concentrate de deasupra golului (ca încărcare
/// uniformă echivalentă), planșeul prins la față, peretele de deasupra și greutatea proprie.
fn lintel_load(cx: &WallCtx, o: &WallOpening) -> (f64, Vec<f64>) {
    let WallCtx {
        inp,
        h,
        actions,
        loads,
        g_idx,
        share,
        faces_n,
        st,
        point_values,
        ..
    } = *cx;
    let na = actions.len();
    let lt = &inp.members.lintel;
    let lt_w = in_m(lt.section.b)
        * in_m(lt.section.h)
        * wc_common::units::in_kg_m3(lt.material.props().rho_mean)
        * GRAVITY
        / 1000.0;
    let bearing_len = in_m(st.section.b) * o.jack_studs.max(1) as f64;
    let span = o.width + bearing_len;
    let above = (h - o.height - in_m(lt.section.h)).max(0.0);
    let points: Vec<(f64, &Vec<f64>)> = inp
        .point_loads
        .iter()
        .zip(point_values)
        .filter(|(p, _)| over(o, p.x))
        .map(|(p, v)| ((p.x - o.x + bearing_len / 2.0).clamp(0.0, span), v))
        .collect();
    let q: Vec<f64> = (0..na)
        .map(|a| {
            let p: Vec<(f64, f64)> = points.iter().map(|(x, v)| (*x, v[a] * share)).collect();
            loads[a].q_top * share
                + equivalent_udl(&p, span)
                + loads[a].q_face
                + if a == g_idx {
                    inp.dead_load * above / faces_n + lt_w
                } else {
                    0.0
                }
        })
        .collect();
    (span, q)
}

/// Montanții scurți (reacțiunea buiandrugului) și montanții întregi de lângă gol (vântul de pe
/// jumătate din gol).
fn side_studs(cx: &WallCtx, o: &WallOpening, nm: &str, span: f64, q: &[f64], out: &mut WallParts) {
    let WallCtx {
        h,
        s,
        loads,
        combos,
        g_idx,
        share,
        faces_n,
        e,
        wall_g,
        e_face,
        l_z,
        st,
        ..
    } = *cx;
    let members = &mut out.members;
    let r: Vec<f64> = q.iter().map(|q| q * span / 2.0).collect();
    // montanții scurți: reacțiunea buiandrugului
    let nj = o.jack_studs.max(1);
    let jack = st.widened(nj);
    let jack_n: Vec<DesignForces> = r
        .iter()
        .map(|x| DesignForces {
            n: kn(-x),
            ..Default::default()
        })
        .collect();
    members.push(envelope(
        format!("Montanți scurți · {nm}"),
        format!(
            "{nj} bucăți, l = {:.2} m, compresiune din buiandrug; în planul peretelui legați de montantul întreg",
            o.height
        ),
        &with_stability(&jack, o.height, None),
        combos,
        &[(o.height, jack_n)],
    ));
    // montanții întregi de lângă gol: vântul de pe jumătate din gol
    let nk = o.king_studs.max(1);
    let trib = s / 2.0 + o.width / 2.0;
    let king = st.widened(nk);
    let n_k: Vec<f64> = loads.iter().map(|l| l.q_top * s / 2.0 * share).collect();
    let n_face_k: Vec<f64> = loads.iter().map(|l| l.q_face * s / 2.0).collect();
    let q_k: Vec<f64> = loads.iter().map(|l| l.w * trib / faces_n).collect();
    members.push(envelope(
        format!("Montanți întregi · {nm}"),
        format!("{nk} bucăți, vânt pe {trib:.2} m (jumătate din gol + s/2)"),
        &with_stability(&king, h, l_z),
        combos,
        &stud_stations(
            h,
            &StudLoads {
                n_top: &n_k,
                q_wind: &q_k,
                self_weight: Some((g_idx, wall_g / 2.0)),
                e,
                face: Some((&n_face_k, e_face)),
            },
        ),
    ));
}

/// Buiandrugul Vierendeel: barele lui, săgeata și notele despre geometrie.
fn vierendeel_lintel(
    cx: &WallCtx,
    o: &WallOpening,
    vs: &VierendeelSpec,
    nm: &str,
    span: f64,
    q: &[f64],
    out: &mut WallParts,
) -> Result<(), WallError> {
    let WallCtx {
        h, actions, combos, ..
    } = *cx;
    let WallParts {
        members,
        rules,
        vierendeels,
        notes,
        ..
    } = out;
    let ch = (in_m(vs.chord.section.h) * vs.top_layers() as f64
        + in_m(vs.bottom_chord.as_ref().unwrap_or(&vs.chord).section.h)
            * vs.bottom_layers() as f64)
        / 2.0;
    if o.height + vs.total_depth() + ch > h + 1e-6 {
        notes.push(format!(
            "{nm}: buiandrugul Vierendeel (gol {:.2} m + {:.2} m între axe + talpă) iese peste înălțimea montanților ({h:.2} m); verifică geometria.",
            o.height, vs.total_depth()
        ));
    }
    let vr = analyze_vierendeel(vs, span, q, combos)
        .map_err(|e| WallError::Geometry(format!("{nm}: {e}")))?;
    for mut mr in [
        Some(vr.top_chord.clone()),
        Some(vr.bottom_chord.clone()),
        vr.mid_chords.clone(),
        Some(vr.posts.clone()),
        vr.diagonals.clone(),
    ]
    .into_iter()
    .flatten()
    {
        mr.name = format!("{} · {nm}", mr.name);
        members.push(mr);
    }
    // săgeata instantanee din toate acțiunile (acoperitor) ≤ L/300; dintr-un grup de
    // acțiuni exclusive (zonele de vânt) doar cea mai defavorabilă
    let mut groups: Vec<(&str, f64)> = Vec::new();
    let mut w = 0.0_f64;
    for (k, d) in vr.deflection.iter().enumerate() {
        let d = d.max(0.0);
        match actions.get(k).and_then(|a| a.exclusive_group.as_deref()) {
            Some(gname) => match groups.iter_mut().find(|x| x.0 == gname) {
                Some(x) => x.1 = x.1.max(d),
                None => groups.push((gname, d)),
            },
            None => w += d,
        }
    }
    w += groups.iter().map(|x| x.1).sum::<f64>();
    rules.push(CheckResult::new(
        "EC5 7.2 / NB Tabel 7.3",
        format!("Săgeata buiandrugului Vierendeel · {nm} (Σ acțiuni, instantanee) ≤ L/300"),
        w / (span * 1000.0 / 300.0),
        vec![
            v("w_inst", w, "mm"),
            v("L/300", span * 1000.0 / 300.0, "mm"),
        ],
    ));
    vierendeels.push(WallVierendeel {
        name: format!("Buiandrug Vierendeel · {nm}"),
        result: vr,
    });
    Ok(())
}

/// Buiandrugul din grindă plină: încovoiere și forfecare, strivirea pe montanții scurți, săgeata.
fn solid_lintel(
    cx: &WallCtx,
    o: &WallOpening,
    nm: &str,
    span: f64,
    q: Vec<f64>,
    out: &mut WallParts,
) {
    let WallCtx {
        inp,
        actions,
        combos,
        st,
        ..
    } = *cx;
    let lt = &inp.members.lintel;
    let mut lm = lt.clone();
    lm.stability = Stability::default();
    lm.bearing = None;
    let mid: Vec<DesignForces> = q
        .iter()
        .map(|q| DesignForces {
            m_y: knm(q * span * span / 8.0),
            ..Default::default()
        })
        .collect();
    let sup: Vec<DesignForces> = q
        .iter()
        .map(|q| DesignForces {
            v_z: kn(q * span / 2.0),
            ..Default::default()
        })
        .collect();
    let uls = envelope(
        format!("Buiandrug · {nm}"),
        format!("simplu rezemat, L = {span:.2} m între axele montanților scurți; deversarea împiedicată de talpa superioară / placare"),
        &lm,
        combos,
        &[(span / 2.0, mid), (0.0, sup)],
    );
    // strivirea pe montanții scurți
    let r: Vec<f64> = q.iter().map(|q| q * span / 2.0).collect();
    let mut best: Option<WallMemberResult> = None;
    for c in combos {
        let rd: f64 = c.factors.iter().zip(&r).map(|(f, x)| f * x).sum();
        let mut bm = lm.clone();
        bm.bearing = Some(Bearing {
            force: kn(rd.max(0.0)),
            length: mm(in_mm(st.section.b) * o.jack_studs.max(1) as f64),
            extension: mm(30.0),
            k_c90: 1.0,
            notch: None,
        });
        let rep = check_member(&bm, &DesignForces::default(), c.duration);
        if best
            .as_ref()
            .is_none_or(|b| rep.max_utilization > b.max_utilization)
        {
            best = Some(WallMemberResult {
                name: format!("Reazemul buiandrugului · {nm}"),
                description: format!(
                    "strivire ⊥ fibre pe {} montant(i) scurt(i), R = {rd:.2} kN",
                    o.jack_studs.max(1)
                ),
                combination: c.name.clone(),
                x: 0.0,
                forces: DesignForces::default(),
                max_utilization: rep.max_utilization,
                report: rep,
            });
        }
    }
    let bearing = best.unwrap_or_else(|| uls.clone());
    let p = lt.material.props();
    let w_inst: Vec<_> = q
        .iter()
        .map(|q| {
            udl_deflection(
                BeamScheme::SimplySupported,
                kn_per_m(*q),
                m(span),
                p.e0_mean,
                p.g_mean,
                &lt.section,
            )
        })
        .collect();
    let sls = check_deflection(
        &DeflectionInput {
            material: lt.material,
            service_class: lt.service_class,
            section: lt.section,
            scheme: BeamScheme::SimplySupported,
            span: m(span),
            category: inp.lintel_sls,
            provisional: false,
            precamber: mm(0.0),
            inst_limit: None,
        },
        actions,
        &w_inst,
    );
    let max_u = sls
        .iter()
        .map(|c| c.utilization)
        .fold(uls.max_utilization.max(bearing.max_utilization), f64::max);

    out.lintels.push(LintelResult {
        name: format!("Buiandrug · {nm}"),
        span,
        q_per_action: q,
        uls,
        bearing,
        sls,
        max_utilization: max_u,
    });
}
