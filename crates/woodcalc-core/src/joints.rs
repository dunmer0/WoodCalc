//! Îmbinări: verificarea unei îmbinări independente și legarea îmbinărilor de șarpantă
//! (ancorele cosoroabei, cleștii, înnădirea căpriorului).

pub mod critical;
pub mod nodes;
pub mod notch;
pub mod seat;
pub mod sill;

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
use wc_connections::{
    check_connector, check_joint, ConnectorCase, ConnectorReport, ConnectorSpec, JointCase,
    JointReport, JointSpec,
};

mod roof;
mod truss;
pub use roof::*;
pub use truss::*;
#[cfg(test)]
mod tests;

/// Eforturile caracteristice produse de o acțiune în îmbinare (kN, kNm).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct JointActionForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v: f64,
    #[serde(default)]
    pub m: f64,
    #[serde(default)]
    pub f_ax: f64,
}

/// Îmbinare independentă: eforturi caracteristice pe acțiuni (combinate după CR 0) sau ipoteze
/// de calcul date direct.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointAnalysisInput {
    pub spec: JointSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Pe acțiuni (aceeași ordine ca `actions`)
    #[serde(default)]
    pub forces: Vec<JointActionForces>,
    /// Ipoteze de calcul date direct (se adaugă la cele din combinații)
    #[serde(default)]
    pub direct: Vec<JointCase>,
}

/// Ipotezele de calcul din combinațiile SLU CR 0 ale eforturilor pe acțiuni.
pub fn cases_from_actions(actions: &[Action], forces: &[JointActionForces]) -> Vec<JointCase> {
    combinations::uls(actions)
        .into_iter()
        .map(|c| {
            let mut s = JointActionForces::default();
            for (f, e) in c.factors.iter().zip(forces) {
                s.n += f * e.n;
                s.v += f * e.v;
                s.m += f * e.m;
                s.f_ax += f * e.f_ax;
            }
            JointCase {
                name: c.name,
                duration: c.duration,
                seismic: c.kind == wc_actions::CombinationKind::UlsSeismic,
                n: s.n,
                v: s.v,
                m: s.m,
                f_ax: s.f_ax.max(0.0),
            }
        })
        .collect()
}

pub fn analyze_joint(inp: &JointAnalysisInput) -> JointReport {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases = if n > 0 {
        cases_from_actions(&inp.actions[..n], &inp.forces[..n])
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    check_joint(&inp.spec, &cases)
}

/// Conector metalic gata făcut (colțar, papuc): forțe caracteristice pe acțiuni, pe fiecare
/// direcție din ETA (`forces[acțiune][direcție]`, kN), sau ipoteze date direct.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorAnalysisInput {
    pub spec: ConnectorSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub forces: Vec<Vec<f64>>,
    #[serde(default)]
    pub direct: Vec<ConnectorCase>,
}

pub fn analyze_connector(inp: &ConnectorAnalysisInput) -> ConnectorReport {
    let n = inp.actions.len().min(inp.forces.len());
    let dirs = inp.spec.capacities.len();
    let mut cases: Vec<ConnectorCase> = if n > 0 {
        combinations::uls(&inp.actions[..n])
            .into_iter()
            .map(|c| ConnectorCase {
                forces: (0..dirs)
                    .map(|d| {
                        c.factors
                            .iter()
                            .zip(&inp.forces[..n])
                            .map(|(f, fa)| f * fa.get(d).copied().unwrap_or(0.0))
                            .sum()
                    })
                    .collect(),
                name: c.name,
                duration: c.duration,
            })
            .collect()
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    check_connector(&inp.spec, &cases)
}

// ---------------------------------------------------------------------------------------------
// Șarpanta
// ---------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------
// Fermele
// ---------------------------------------------------------------------------------------------
