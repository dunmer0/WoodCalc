//! Calculul static al structurii: liniar pe acțiuni (cu suprapunere de efecte), cu bare și
//! reazeme care lucrează într-un singur sens (fiecare combinație separat) și, la cerere, de
//! ordinul 2 cu înclinarea inițială a structurii.

use wc_actions::Combination;
use wc_frame3d::{BarLoad, BarPoint, CaseResult, LoadCase, Model, NodeLoad, Station};

use super::*;

pub(super) fn ferr(e: wc_frame3d::FrameError) -> Structure3dError {
    Structure3dError::Frame(e.to_string())
}

/// Rezultatele statice ale structurii, în toate felurile în care au fost calculate.
pub(super) struct Solution {
    /// Modelul cu rigiditățile de la SLU (îmbinări semi-rigide cu Ku = 2/3·Kser).
    pub model_u: Model,
    /// Rezultatul fiecărei acțiuni, cu rigiditățile de la SLU.
    pub results: Vec<CaseResult>,
    /// Rezultatul fiecărei acțiuni cu rigiditățile de la SLS, dacă diferă de cele de la SLU.
    pub results_sls: Option<Vec<CaseResult>>,
    /// Barele scoase din lucru, pe acțiuni.
    pub case_slack: Vec<Vec<usize>>,
    /// Combinațiile calculate direct, când există bare sau reazeme care lucrează într-un singur
    /// sens (fără suprapunere de efecte).
    pub combo_results: Option<Vec<CaseResult>>,
    /// Barele scoase din lucru, pe combinații.
    pub combo_slack: Vec<Vec<usize>>,
    /// Reazemele desprinse, pe combinații.
    pub combo_lifted: Vec<Vec<usize>>,
    /// Ordinul 2: fiecare combinație, cu înclinarea structurii în patru sensuri.
    pub so: Option<Runs>,
    pub stability: Option<StabilityInfo>,
}

impl Solution {
    /// Rezultatele pe acțiuni cu rigiditățile de la SLS.
    pub fn sls(&self) -> &[CaseResult] {
        self.results_sls.as_deref().unwrap_or(&self.results)
    }

    /// În câte feluri s-a calculat fiecare combinație: la ordinul 2, câte unul pe fiecare sens
    /// al înclinării.
    pub fn variants(&self) -> usize {
        if self.so.is_some() {
            SWAYS.len()
        } else {
            1
        }
    }

    /// Eforturile de calcul din stațiile barei `b`, în combinația `ci` și sensul `v` al
    /// înclinării (la ordinul 2).
    pub fn stations(&self, combos: &[Combination], b: usize, ci: usize, v: usize) -> Vec<Station> {
        if let Some(so) = &self.so {
            return so.runs[ci][v].forces[b]
                .iter()
                .zip(&self.results[0].bars[b].stations)
                .map(|(f, s)| Station {
                    x: s.x,
                    n: f[0] as f64,
                    vy: f[1] as f64,
                    vz: f[2] as f64,
                    t: f[3] as f64,
                    my: f[4] as f64,
                    mz: f[5] as f64,
                    ..Default::default()
                })
                .collect();
        }
        match &self.combo_results {
            Some(cr) => cr[ci].bars[b].stations.clone(),
            None => (0..self.results.first().map_or(0, |r| r.bars[b].stations.len()))
                .map(|s| combine(&self.results, &combos[ci].factors, b, s))
                .collect(),
        }
    }

    /// Fluxul de forfecare din placa `k` în combinația `ci` [kN/m].
    pub fn panel_flow(&self, combos: &[Combination], k: usize, ci: usize) -> f64 {
        match (&self.so, &self.combo_results) {
            // la ordinul 2, sensul înclinării cu fluxul cel mai mare
            (Some(so), _) => so.runs[ci].iter().map(|r| r.panels[k]).fold(0.0, |a, v| {
                if v.abs() > a.abs() {
                    v
                } else {
                    a
                }
            }),
            (None, Some(cr)) => cr[ci].panels[k],
            (None, None) => self
                .results
                .iter()
                .zip(&combos[ci].factors)
                .map(|(r, f)| r.panels[k] * f)
                .sum(),
        }
    }

    /// Reacțiunile pe reazeme: maxime și minime din combinații și valorile pe acțiuni.
    pub fn reactions(
        &self,
        inp: &Structure3dInput,
        combos: &[Combination],
        base: &[Vec<usize>],
    ) -> Vec<ReactionEnvelope> {
        let (so, combo_results) = (&self.so, &self.combo_results);
        inp.supports
            .iter()
            .enumerate()
            .map(|(si, s)| {
                let per_case: Vec<[f64; 6]> =
                    self.results.iter().map(|r| r.reactions[si].f).collect();
                let mut mx = [f64::MIN; 6];
                let mut mn = [f64::MAX; 6];
                for (ci, c) in combos.iter().enumerate() {
                    for q in 0..6 {
                        let mut add = |v: f64| {
                            mx[q] = mx[q].max(v);
                            mn[q] = mn[q].min(v);
                        };
                        match (so, combo_results) {
                            (Some(so), _) => {
                                so.runs[ci].iter().for_each(|r| add(r.reactions[si][q]))
                            }
                            (_, Some(cr)) => add(cr[ci].reactions[si].f[q]),
                            _ => add(per_case.iter().zip(&c.factors).map(|(r, f)| r[q] * f).sum()),
                        }
                    }
                }
                if combos.is_empty() {
                    mx = [0.0; 6];
                    mn = [0.0; 6];
                }
                ReactionEnvelope {
                    node: s.node,
                    max: mx,
                    min: mn,
                    per_action: climate::collapse_reactions(inp, base, &per_case),
                }
            })
            .collect()
    }
}

/// Eforturile dintr-o stație într-o combinație, prin suprapunerea acțiunilor.
fn combine(cases: &[CaseResult], factors: &[f64], b: usize, s: usize) -> Station {
    let mut o = Station::default();
    for (a, c) in cases.iter().enumerate() {
        let f = factors.get(a).copied().unwrap_or(0.0);
        if f == 0.0 {
            continue;
        }
        let x = &c.bars[b].stations[s];
        o.x = x.x;
        o.n += f * x.n;
        o.vy += f * x.vy;
        o.vz += f * x.vz;
        o.t += f * x.t;
        o.my += f * x.my;
        o.mz += f * x.mz;
        for k in 0..3 {
            o.u[k] += f * x.u[k];
        }
        o.w[0] += f * x.w[0];
        o.w[1] += f * x.w[1];
    }
    o.x = cases[0].bars[b].stations[s].x;
    o
}

/// Cazul de încărcare Σ fᵢ·cazᵢ (pentru calculul neliniar al unei combinații).
fn scaled_sum(cases: &[LoadCase], factors: &[f64]) -> LoadCase {
    let mut o = LoadCase::default();
    for (c, &f) in cases.iter().zip(factors) {
        if f == 0.0 {
            continue;
        }
        o.bar_loads.extend(c.bar_loads.iter().map(|l| BarLoad {
            q1: l.q1 * f,
            q2: l.q2 * f,
            ..*l
        }));
        o.bar_points
            .extend(c.bar_points.iter().map(|p| BarPoint { f: p.f * f, ..*p }));
        o.node_loads.extend(c.node_loads.iter().map(|n| NodeLoad {
            f: n.f.map(|x| x * f),
            ..*n
        }));
    }
    o
}

/// Calculul static al structurii, în felul cerut de model: liniar, cu elemente care lucrează
/// într-un singur sens, cu îmbinări semi-rigide și, la cerere, de ordinul 2.
pub(super) fn solve_structure(
    inp: &Structure3dInput,
    model: &Model,
    cases: &[LoadCase],
    combos: &[Combination],
    plates: &[panels::Prepared],
    warnings: &mut Vec<String>,
) -> Result<Solution, Structure3dError> {
    // bare doar întinse: fiecare acțiune și fiecare combinație SLU se calculează separat, cu
    // barele comprimate scoase din lucru (fără suprapunere de efecte)
    let lifts = inp.supports.iter().any(|s| s.compression_only && s.uz);
    let nonlinear = lifts
        || inp
            .bars
            .iter()
            .any(|b| b.tension_only || b.compression_only);
    // îmbinări semi-rigide și piese prinse cu tije: la SLU lunecarea Ku = 2/3·Kser (EC5 2.2.2), la SLS Kser
    let semi = inp
        .bars
        .iter()
        .any(|b| has_springs(&b.end_i) || has_springs(&b.end_j))
        || inp.sections.iter().any(|g| g.joined().is_some());
    let semi = semi || plates.iter().any(|p| p.idle.is_none());
    let model_u = if semi {
        let mut u = uls_model(model, plates);
        set_built_up(inp, &mut u, true);
        u
    } else {
        model.clone()
    };
    let mut sol = if nonlinear {
        solve_one_way(inp, model, model_u, cases, combos, semi, warnings)?
    } else {
        Solution {
            results: wc_frame3d::solve(&model_u, cases).map_err(ferr)?,
            results_sls: if semi {
                Some(wc_frame3d::solve(model, cases).map_err(ferr)?)
            } else {
                None
            },
            model_u,
            case_slack: Vec::new(),
            combo_results: None,
            combo_slack: Vec::new(),
            combo_lifted: Vec::new(),
            so: None,
            stability: None,
        }
    };
    if inp.second_order {
        second_order(inp, cases, combos, lifts, nonlinear, &mut sol, warnings)?;
    }
    Ok(sol)
}

/// Bare doar întinse sau doar comprimate și reazeme care se pot desprinde: fiecare acțiune și
/// fiecare combinație SLU se calculează separat, cu elementele respective scoase din lucru.
fn solve_one_way(
    inp: &Structure3dInput,
    model: &Model,
    model_u: Model,
    cases: &[LoadCase],
    combos: &[Combination],
    semi: bool,
    warnings: &mut Vec<String>,
) -> Result<Solution, Structure3dError> {
    let per = wc_frame3d::solve_unilateral(&model_u, cases, cases, false).map_err(ferr)?;
    let per_s = if semi {
        Some(wc_frame3d::solve_unilateral(model, cases, cases, false).map_err(ferr)?)
    } else {
        None
    };
    let combo_cases: Vec<LoadCase> = if inp.second_order {
        Vec::new() // combinațiile se calculează mai jos, la ordinul 2
    } else {
        combos
            .iter()
            .map(|c| scaled_sum(cases, &c.factors))
            .collect()
    };
    let per_c = wc_frame3d::solve_unilateral(&model_u, &combo_cases, cases, true).map_err(ferr)?;
    if per
        .iter()
        .chain(&per_c)
        .chain(per_s.iter().flatten())
        .any(|r| !r.converged)
    {
        warnings.push("Barele sau reazemele care lucrează într-un singur sens nu s-au stabilizat într-o combinație: rezultatele ei sunt aproximative.".into());
    }
    let case_slack: Vec<Vec<usize>> = per.iter().map(|r| r.slack.clone()).collect();
    let lifted: Vec<Vec<usize>> = per_c.iter().map(|r| r.lifted.clone()).collect();
    let ups: Vec<(usize, usize, f64)> = lifted
        .iter()
        .enumerate()
        .flat_map(|(ci, l)| l.iter().map(move |&si| (ci, si)))
        .map(|(ci, si)| {
            let n = inp.supports[si].node;
            (ci, si, per_c[ci].result.displacements[n][2])
        })
        .collect();
    lift_warnings(inp, combos, &ups, warnings);
    let combo_slack: Vec<Vec<usize>> = per_c.iter().map(|r| r.slack.clone()).collect();
    Ok(Solution {
        results: per.into_iter().map(|r| r.result).collect(),
        results_sls: per_s.map(|v| v.into_iter().map(|r| r.result).collect()),
        case_slack,
        combo_results: Some(per_c.into_iter().map(|r| r.result).collect()),
        combo_slack,
        combo_lifted: lifted,
        model_u,
        so: None,
        stability: None,
    })
}

/// Ordinul 2: fiecare combinație cu înclinarea structurii în patru sensuri; rezultă și
/// stabilitatea de ansamblu (α_cr).
fn second_order(
    inp: &Structure3dInput,
    cases: &[LoadCase],
    combos: &[Combination],
    lifts: bool,
    nonlinear: bool,
    sol: &mut Solution,
    warnings: &mut Vec<String>,
) -> Result<(), Structure3dError> {
    let phi = structure_phi(inp);
    let combo_cases: Vec<LoadCase> = combos
        .iter()
        .map(|c| scaled_sum(cases, &c.factors))
        .collect();
    // la ordinul 2, rigiditățile de calcul (EC5 2.2.2(3))
    let model_d = design_model(inp, &sol.model_u);
    let so = second_order_runs(&model_d, cases, &combo_cases, phi, nonlinear).map_err(ferr)?;
    if lifts {
        let ups: Vec<(usize, usize, f64)> = so
            .runs
            .iter()
            .enumerate()
            .flat_map(|(ci, v)| {
                v.iter()
                    .flat_map(move |r| r.lifted.iter().map(move |l| (ci, l.0, l.1)))
            })
            .collect();
        lift_warnings(inp, combos, &ups, warnings);
        sol.combo_lifted = so
            .runs
            .iter()
            .map(|v| {
                let mut l: Vec<usize> = v
                    .iter()
                    .flat_map(|r| r.lifted.iter().map(|x| x.0))
                    .collect();
                l.sort_unstable();
                l.dedup();
                l
            })
            .collect();
    }
    if nonlinear {
        sol.combo_slack = so
            .runs
            .iter()
            .map(|v| v.first().map_or(Vec::new(), |r| r.slack.clone()))
            .collect();
    }
    sol.stability = Some(stability_info(&so, combos, phi, warnings));
    sol.so = Some(so);
    Ok(())
}

/// Stabilitatea de ansamblu din calculul de ordinul 2, cu avertizările ei.
fn stability_info(
    so: &Runs,
    combos: &[Combination],
    phi: f64,
    warnings: &mut Vec<String>,
) -> StabilityInfo {
    let unstable: Vec<usize> = (0..combos.len())
        .filter(|&c| so.runs[c].iter().any(|r| !r.stable))
        .collect();
    if so.runs.iter().flatten().any(|r| !r.converged) {
        warnings.push("Ordinul 2: calculul nu s-a stabilizat într-o combinație, rezultatele ei sunt aproximative.".into());
    }
    if let Some(&c) = unstable.first() {
        warnings.push(format!(
            "Structura își pierde stabilitatea în {} din {} combinații SLU (de ex. {}). Mai pune contravântuiri sau noduri rigide, ori mărește secțiunile. Pentru combinațiile acestea eforturile afișate sunt cele de ordinul 1.",
            unstable.len(),
            combos.len(),
            combos[c].name
        ));
    }
    StabilityInfo {
        phi,
        alpha_cr: so.alpha.map(|a| a.0),
        combo: so.alpha.map(|a| a.1),
        unstable,
    }
}

/// Avertizările pentru reazemele care se ridică: (combinația, reazemul, deplasarea în sus [mm]).
fn lift_warnings(
    inp: &Structure3dInput,
    combos: &[Combination],
    ups: &[(usize, usize, f64)],
    warnings: &mut Vec<String>,
) {
    for (si, s) in inp.supports.iter().enumerate() {
        // combinația în care nodul se ridică cel mai mult
        let worst = ups
            .iter()
            .filter(|x| x.1 == si)
            .max_by(|a, b| a.2.total_cmp(&b.2));
        if let Some(&(ci, _, u)) = worst {
            warnings.push(format!(
                "Reazemul din nodul {} se ridică {} în {}: are nevoie de ancoraj la smulgere.",
                s.node + 1,
                if u > 100.0 {
                    "(nimic nu îl mai ține)".to_string()
                } else {
                    format!("cu {u:.1} mm")
                },
                combos[ci].name
            ));
        }
    }
}
