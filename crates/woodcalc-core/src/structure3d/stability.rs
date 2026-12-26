//! Efectele de ordinul II: imperfecțiunile globale (înclinarea φ) și rulările P-Δ pe stări.

use wc_frame3d::second_order::{Cache, SecondOrder};
use wc_frame3d::{LoadCase, Model};

use super::*;

/// Toate perechile (combinație, sens al înclinării)
pub(super) fn states(combos: usize, variants: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..combos).flat_map(move |c| (0..variants).map(move |v| (c, v)))
}

/// Sensurile înclinării inițiale: (x, y, numele)
pub(super) const SWAYS: [(f64, f64, &str); 4] = [
    (1.0, 0.0, "+X"),
    (-1.0, 0.0, "−X"),
    (0.0, 1.0, "+Y"),
    (0.0, -1.0, "−Y"),
];

/// Înclinarea inițială φ (EC5 5.4.4 (5.1)): 0,005 până la 5 m înălțime, apoi 0,005·√(5/h)
pub(super) fn structure_phi(inp: &Structure3dInput) -> f64 {
    let (lo, hi) = inp
        .bars
        .iter()
        .flat_map(|b| [b.i, b.j])
        .map(|n| inp.nodes[n].z)
        .fold((f64::MAX, f64::MIN), |a, z| (a.0.min(z), a.1.max(z)));
    let h = hi - lo;
    if h > 5.0 {
        0.005 * (5.0 / h).sqrt()
    } else {
        0.005
    }
}

/// O combinație calculată la ordinul 2, cu un sens al înclinării.
pub(super) struct Run {
    /// N, Vy, Vz, T, My, Mz pe bare și stații
    pub(super) forces: Vec<Vec<[f32; 6]>>,
    pub(super) reactions: Vec<[f64; 6]>,
    /// Fluxurile de forfecare din plăci [kN/m]
    pub(super) panels: Vec<f64>,
    pub(super) slack: Vec<usize>,
    /// Reazemele desprinse și cât se ridică nodul lor [mm]
    pub(super) lifted: Vec<(usize, f64)>,
    pub(super) converged: bool,
    pub(super) stable: bool,
}

pub(super) struct Runs {
    /// [combinația][sensul]
    pub(super) runs: Vec<Vec<Run>>,
    /// (α_cr minim, combinația)
    pub(super) alpha: Option<(f64, usize)>,
}

/// Peste această valoare α_cr nu se mai caută
const ALPHA_CAP: f64 = 50.0;

/// Toate combinațiile la ordinul 2, împărțite pe firele de execuție disponibile.
pub(super) fn second_order_runs(
    model: &Model,
    cases: &[LoadCase],
    combos: &[LoadCase],
    phi: f64,
    nonlinear: bool,
) -> Result<Runs, wc_frame3d::FrameError> {
    let so = SecondOrder::new(model, cases)?;
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    let stop = wc_common::cancel::token();
    let work = |from: usize, list: &[LoadCase]| {
        let mut cache = Cache::default();
        let mut alpha: Option<(f64, usize)> = None;
        let mut out = Vec::with_capacity(list.len());
        for (k, c) in list.iter().enumerate() {
            if stop.cancelled() {
                break;
            }
            let mut v = Vec::with_capacity(SWAYS.len());
            let sways = SWAYS.map(|s| [phi * s.0, phi * s.1]);
            for (q, st) in so
                .combinations(c, &sways, &mut cache)
                .into_iter()
                .enumerate()
            {
                // fără bare doar întinse, toate sensurile au practic aceleași eforturi axiale
                if q == 0 || nonlinear {
                    let cap = alpha.map_or(ALPHA_CAP, |a| a.0);
                    if let Some(a) = so.critical_factor(&st, cap) {
                        alpha = Some((a, from + k));
                    }
                }
                v.push(Run {
                    forces: st
                        .result
                        .bars
                        .iter()
                        .map(|b| {
                            b.stations
                                .iter()
                                .map(|s| [s.n, s.vy, s.vz, s.t, s.my, s.mz].map(|x| x as f32))
                                .collect()
                        })
                        .collect(),
                    reactions: st.result.reactions.iter().map(|r| r.f).collect(),
                    panels: st.result.panels,
                    lifted: st
                        .lifted
                        .iter()
                        .map(|&k| (k, st.result.displacements[model.supports[k].node][2]))
                        .collect(),
                    slack: st.slack,
                    converged: st.converged,
                    stable: st.stable,
                });
            }
            out.push(v);
        }
        (out, alpha)
    };
    let size = combos.len().div_ceil(threads).max(1);
    let parts: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = combos
            .chunks(size)
            .enumerate()
            .map(|(k, c)| {
                let work = &work;
                sc.spawn(move || work(k * size, c))
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    stop.point();
    let mut out = Runs {
        runs: Vec::with_capacity(combos.len()),
        alpha: None,
    };
    for (r, a) in parts {
        out.runs.extend(r);
        if let Some(a) = a {
            if out.alpha.is_none_or(|x| a.0 < x.0) {
                out.alpha = Some(a);
            }
        }
    }
    Ok(out)
}
