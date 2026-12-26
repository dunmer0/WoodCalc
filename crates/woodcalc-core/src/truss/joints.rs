//! Îmbinările din nodurile fermei, dimensionate pe eforturile din bare.

use crate::joints::{
    envelope_cases, size_punched_group, size_truss_group, TrussNodeGroup, TrussNodeKind,
};
use wc_actions::Combination;
use wc_common::units::in_kn;
use wc_connections::JointCase;
use wc_statics::{solve, Frame, FrameResult, LoadCase};
use wc_truss::{Role, TrussLayout};

use super::*;

/// Grupurile de tije din noduri și complianța de lunecare a fiecărei bare [mm/N].
///
/// - fiecare bară care se termină în nod (zăbrelele, tălpile articulate, capetele tălpilor) are
///   grupul ei, încărcat cu forța axială de la capăt (în lungul fibrelor);
/// - o talpă continuă prin nod are un singur grup, care preia rezultanta forțelor barelor care se
///   termină acolo (înclinată față de fibre);
/// - la lunecare, o bară primește 1/Kser al grupurilor de la capete, plus al grupului tălpii
///   continue din nod (placa lunecă și față de talpă).
pub(super) fn truss_joints(
    t: &TrussLayout,
    frame: &Frame,
    results: &[FrameResult],
    combos: &[Combination],
    inp: &TrussInput,
) -> (Vec<TrussNodeGroup>, Vec<f64>) {
    let tj = &inp.joints;
    let nb = t.bars.len();
    let mut compliance = vec![0.0; nb];
    let mut out = Vec::new();
    // forța axială la capătul barei `bi` din nodul `k`, pe acțiuni
    let end_n = |bi: usize, k: usize| -> Vec<f64> {
        results
            .iter()
            .map(|r| {
                let st = &r.members[bi].stations;
                let s = if t.bars[bi].i == k {
                    &st[0]
                } else {
                    &st[st.len() - 1]
                };
                in_kn(s.n)
            })
            .collect()
    };
    let unit = |bi: usize, k: usize| -> [f64; 2] {
        let b = &t.bars[bi];
        let other = if b.i == k { b.j } else { b.i };
        let (p, q) = (t.nodes[k], t.nodes[other]);
        let l = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        [(q[0] - p[0]) / l, (q[1] - p[1]) / l]
    };
    let to_cases = |per_action: &[[f64; 2]]| -> Vec<JointCase> {
        combos
            .iter()
            .map(|c| {
                let mut f = [0.0; 2];
                for (a, x) in c.factors.iter().zip(per_action) {
                    f[0] += a * x[0];
                    f[1] += a * x[1];
                }
                JointCase {
                    name: c.name.clone(),
                    duration: c.duration,
                    seismic: c.kind == wc_actions::CombinationKind::UlsSeismic,
                    n: f[0],
                    v: f[1],
                    m: 0.0,
                    f_ax: 0.0,
                }
            })
            .collect()
    };
    let hinged_at = |bi: usize, k: usize| {
        let m = &frame.members[bi];
        if t.bars[bi].i == k {
            m.hinge_i
        } else {
            m.hinge_j
        }
    };
    // grupul unei bare: tije pe plăci de oțel sau placă multi-cui. `theta` = unghiul barei față
    // de direcția principală a plăcii multi-cui.
    let group = |node: usize,
                 bar: Option<usize>,
                 label: String,
                 design: &wc_ec5::MemberDesign,
                 cases: &[JointCase],
                 force: f64,
                 angle: f64,
                 theta: f64|
     -> TrussNodeGroup {
        let ends = bar.is_some();
        if let TrussNodeKind::PunchedPlates { plate, max_length } = &tj.node {
            let (pg, report, ok) =
                size_punched_group(plate, *max_length, design, cases, theta, ends);
            return TrussNodeGroup {
                node,
                bar,
                label,
                force,
                angle,
                rows: 0,
                per_row: 0,
                fasteners: 0,
                a1: 0.0,
                a2: 0.0,
                a3: 0.0,
                k_ser: report.k_ser_joint,
                utilization: report.max_utilization,
                ok,
                spec: None,
                plate: Some(pg),
                report,
            };
        }
        let (spec, report, ok) = size_truss_group(tj, design, cases, angle, ends);
        TrussNodeGroup {
            node,
            bar,
            label,
            force,
            angle,
            rows: spec.rows,
            per_row: spec.per_row,
            fasteners: report.fasteners,
            a1: spec.a1,
            a2: spec.a2,
            a3: spec.a3,
            k_ser: report.k_ser_joint,
            utilization: crate::joints::capacity_utilization(&report),
            ok,
            spec: Some(spec),
            plate: None,
            report,
        }
    };
    for (k, _) in t.nodes.iter().enumerate() {
        let at: Vec<usize> = (0..nb)
            .filter(|&b| t.bars[b].i == k || t.bars[b].j == k)
            .collect();
        if at.len() < 2 {
            // capăt liber (vârful streașinii): nu e îmbinare
            continue;
        }
        let chords: Vec<usize> = at
            .iter()
            .copied()
            .filter(|&b| {
                matches!(t.bars[b].role, Role::TopChord | Role::BottomChord) && !hinged_at(b, k)
            })
            .collect();
        let through = (chords.len() == 2 && t.bars[chords[0]].role == t.bars[chords[1]].role)
            .then(|| chords[0]);
        let ending: Vec<usize> = at
            .iter()
            .copied()
            .filter(|b| through.is_none() || !chords.contains(b))
            .collect();
        // direcția principală a plăcii multi-cui: talpa continuă; fără ea, talpa inferioară care
        // se termină în nod, altfel prima bară
        let axis = unit(
            through
                .or_else(|| {
                    ending
                        .iter()
                        .copied()
                        .find(|&b| t.bars[b].role == Role::BottomChord)
                })
                .or_else(|| ending.first().copied())
                .unwrap_or(at[0]),
            k,
        );
        let mut through_k = None;
        if let Some(tb) = through {
            if !ending.is_empty() {
                let n_act = results.len();
                let mut per_action = vec![[0.0; 2]; n_act];
                for &b in &ending {
                    let u = unit(b, k);
                    for (a, n) in end_n(b, k).into_iter().enumerate() {
                        let f = [n * u[0], n * u[1]];
                        per_action[a][0] += f[0] * axis[0] + f[1] * axis[1];
                        per_action[a][1] += -f[0] * axis[1] + f[1] * axis[0];
                    }
                }
                let cases = to_cases(&per_action);
                let worst = cases
                    .iter()
                    .max_by(|a, b| a.n.hypot(a.v).total_cmp(&b.n.hypot(b.v)));
                let angle = worst
                    .map(|c| c.v.abs().atan2(c.n.abs()).to_degrees())
                    .unwrap_or(0.0);
                let force = worst.map(|c| c.n.hypot(c.v)).unwrap_or(0.0);
                let cases = envelope_cases(cases, 3);
                let design = inp.members.of(t.bars[tb].role);
                let g = group(
                    k,
                    None,
                    format!("nod {} · {} continuă", k + 1, t.bars[tb].role.label()),
                    design,
                    &cases,
                    force,
                    angle,
                    0.0,
                );
                through_k = (g.k_ser > 0.0).then_some(g.k_ser);
                out.push(g);
            }
        }
        for &b in &ending {
            let per_action: Vec<[f64; 2]> = end_n(b, k).into_iter().map(|n| [n, 0.0]).collect();
            let cases = to_cases(&per_action);
            let force = cases.iter().map(|c| c.n.abs()).fold(0.0, f64::max);
            let cases = envelope_cases(cases, 1);
            let design = inp.members.of(t.bars[b].role);
            let u = unit(b, k);
            let theta = (u[0] * axis[0] + u[1] * axis[1])
                .abs()
                .min(1.0)
                .acos()
                .to_degrees();
            let g = group(
                k,
                Some(b),
                format!("nod {} · {}", k + 1, t.bars[b].name),
                design,
                &cases,
                force,
                0.0,
                theta,
            );
            let ks = g.k_ser;
            if ks > 0.0 {
                compliance[b] += 1.0 / (ks * 1000.0);
                if let Some(kt) = through_k {
                    compliance[b] += 1.0 / (kt * 1000.0);
                }
            }
            out.push(g);
        }
    }
    (out, compliance)
}

/// Lunecarea îmbinărilor: aceleași bare cu rigiditatea axială redusă (L/EA + Σ 1/Kser la capete),
/// calculate din nou pe fiecare acțiune. `None` dacă lunecarea nu se ia în calcul.
pub(super) fn slip_results(
    inp: &TrussInput,
    t: &TrussLayout,
    frame: &Frame,
    lcs: &[LoadCase],
    compliance: &[f64],
) -> Result<Option<Vec<FrameResult>>, TrussAnalysisError> {
    if !(inp.joints.enabled && inp.joints.slip && compliance.iter().any(|c| *c > 0.0)) {
        return Ok(None);
    }
    let mut fs = frame.clone();
    for (bi, mb) in fs.members.iter_mut().enumerate() {
        let l = t.bar_length(bi) * 1000.0;
        let ea = wc_common::units::in_n_mm2(mb.e) * wc_common::units::in_mm2(mb.area);
        let base = l / ea;
        mb.area *= base / (base + compliance[bi]);
    }
    let results = lcs
        .iter()
        .map(|lc| solve(&fs, lc))
        .collect::<Result<_, _>>()?;
    Ok(Some(results))
}
