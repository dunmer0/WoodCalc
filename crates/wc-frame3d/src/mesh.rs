//! Împărțirea barelor în segmente și încărcările pe segmente.

use element::{M12, V12};
use wc_common::geom::{scale3, sub3, V3};

use super::*;

pub(super) struct Segment {
    pub(super) bar: usize,
    pub(super) na: usize,
    pub(super) nb: usize,
    pub(super) x0: f64,
    pub(super) x1: f64,
    /// Arcurile capetelor segmentului (grad de libertate 0…11, rigiditate; 0 = eliberat)
    pub(super) springs: Vec<(usize, f64)>,
    /// Brațele rigide ale capetelor (bară excentrică): deplasări noduri → capete
    pub(super) arm: Option<M12>,
}

/// Modelul verificat și împărțit în elemente finite.
pub(super) struct Mesh {
    pub(super) axes_v: Vec<[[f64; 3]; 3]>,
    pub(super) lengths: Vec<f64>,
    pub(super) segments: Vec<Segment>,
    pub(super) bar_segs: Vec<std::ops::Range<usize>>,
    pub(super) mesh_pos: Vec<V3>,
    /// pentru nodurile interne: (bara, x)
    pub(super) mesh_origin: Vec<(usize, f64)>,
}

pub(super) fn mesh(
    model: &Model,
    cases: &[LoadCase],
    mesh_cases: &[LoadCase],
    inactive: &[bool],
) -> Result<Mesh, FrameError> {
    let nn = model.nodes.len();
    for s in &model.supports {
        if s.node >= nn {
            return Err(FrameError::BadSupport { node: s.node });
        }
    }
    let mut axes_v = Vec::with_capacity(model.bars.len());
    let mut lengths = Vec::with_capacity(model.bars.len());
    for (b, bar) in model.bars.iter().enumerate() {
        if bar.i >= nn || bar.j >= nn || bar.i == bar.j {
            return Err(FrameError::BadNode { bar: b });
        }
        let l = bar_length(model, b);
        if l < 1e-6 {
            return Err(FrameError::ZeroLength { bar: b });
        }
        lengths.push(l);
        axes_v.push(bar_axes(model, b).unwrap());
    }
    for c in cases {
        for bl in &c.bar_loads {
            if bl.bar >= model.bars.len() {
                return Err(FrameError::BadLoad { bar: bl.bar });
            }
        }
        for bp in &c.bar_points {
            if bp.bar >= model.bars.len() || bp.at < -1e-9 || bp.at > lengths[bp.bar] + 1e-9 {
                return Err(FrameError::BadLoad { bar: bp.bar });
            }
        }
        for nl in &c.node_loads {
            if nl.node >= nn {
                return Err(FrameError::BadSupport { node: nl.node });
            }
        }
    }

    // ---- discretizarea ----
    let nseg = model.segments.max(1);
    let mut mesh_pos: Vec<V3> = model.nodes.iter().map(|n| n.v()).collect();
    let mut mesh_origin: Vec<(usize, f64)> = Vec::new(); // pentru nodurile interne: (bară, x)
    let mut segments: Vec<Segment> = Vec::new();
    let mut bar_segs: Vec<std::ops::Range<usize>> = Vec::new();
    for (b, bar) in model.bars.iter().enumerate() {
        let l = lengths[b];
        let mut xs: Vec<f64> = (0..=nseg).map(|k| l * k as f64 / nseg as f64).collect();
        for c in mesh_cases.iter().chain(cases) {
            for p in c.bar_points.iter().filter(|p| p.bar == b) {
                xs.push(p.at.clamp(0.0, l));
            }
        }
        xs.sort_by(|a, c| a.partial_cmp(c).unwrap());
        let tol = (l * 1e-4).max(1e-5);
        let mut clean: Vec<f64> = Vec::new();
        for x in xs {
            if clean.last().is_none_or(|&p| x - p > tol) {
                clean.push(x);
            }
        }
        *clean.last_mut().unwrap() = l;
        if clean.len() < 2 {
            clean = vec![0.0, l];
        }
        let (pi, pj) = bar_ends(model, b);
        let dirv = scale3(sub3(pj, pi), 1.0 / l);
        let mut ids = vec![bar.i];
        for &x in &clean[1..clean.len() - 1] {
            ids.push(mesh_pos.len());
            mesh_pos.push([
                pi[0] + dirv[0] * x,
                pi[1] + dirv[1] * x,
                pi[2] + dirv[2] * x,
            ]);
            mesh_origin.push((b, x));
        }
        ids.push(bar.j);
        let first = segments.len();
        let ns = clean.len() - 1;
        for k in 0..ns {
            let mut springs = Vec::new();
            if k == 0 {
                springs.extend(end_springs(&bar.end_i, bar.hinge_i, 0));
            }
            if k == ns - 1 {
                springs.extend(end_springs(&bar.end_j, bar.hinge_j, 6));
                if inactive.get(b).copied().unwrap_or(false) {
                    // ieșită din lucru: un arc axial foarte moale (10⁻⁶·EA/L) în loc de
                    // eliberare, ca structura să nu devină mecanism când toate barele doar
                    // întinse ale unei contravântuiri sunt comprimate (de ex. sub G singură)
                    springs.retain(|s| s.0 != 6);
                    springs.push((6, soft_axial(bar, l)));
                }
            }
            segments.push(Segment {
                bar: b,
                na: ids[k],
                nb: ids[k + 1],
                x0: clean[k],
                x1: clean[k + 1],
                springs,
                arm: arm_matrix(
                    if k == 0 { bar.ecc_i } else { None },
                    if k == ns - 1 { bar.ecc_j } else { None },
                ),
            });
        }
        bar_segs.push(first..segments.len());
    }
    Ok(Mesh {
        axes_v,
        lengths,
        segments,
        bar_segs,
        mesh_pos,
        mesh_origin,
    })
}

/// Forțele echivalente pe segmente, în axe locale (necondensate).
pub(super) fn segment_loads(
    c: &LoadCase,
    axes_v: &[[[f64; 3]; 3]],
    lengths: &[f64],
    segments: &[Segment],
    bar_segs: &[std::ops::Range<usize>],
) -> Vec<V12> {
    let mut pseg: Vec<V12> = vec![[0.0; 12]; segments.len()];
    for bl in &c.bar_loads {
        let l = lengths[bl.bar];
        let a = bl.a.clamp(0.0, l);
        let b = bl.b.unwrap_or(l).clamp(0.0, l);
        if b <= a {
            continue;
        }
        let u = load_vector(&axes_v[bl.bar], bl.dir, bl.projected);
        let q_at = |x: f64| bl.q1 + (bl.q2 - bl.q1) * (x - a) / (b - a);
        for si in bar_segs[bl.bar].clone() {
            let s = &segments[si];
            let (o0, o1) = (a.max(s.x0), b.min(s.x1));
            if o1 <= o0 {
                continue;
            }
            let (qa, qb) = (q_at(o0), q_at(o1));
            element::add_linear(
                &mut pseg[si],
                s.x1 - s.x0,
                o0 - s.x0,
                o1 - s.x0,
                scale3(u, qa),
                scale3(u, qb),
            );
        }
    }
    for bp in &c.bar_points {
        let u = load_vector(&axes_v[bp.bar], bp.dir, false);
        let l = lengths[bp.bar];
        let at = bp.at.clamp(0.0, l);
        if let Some(si) = bar_segs[bp.bar]
            .clone()
            .find(|&si| at <= segments[si].x1 + 1e-9)
        {
            let s = &segments[si];
            element::add_point(&mut pseg[si], s.x1 - s.x0, at - s.x0, scale3(u, bp.f));
        }
    }
    pseg
}
