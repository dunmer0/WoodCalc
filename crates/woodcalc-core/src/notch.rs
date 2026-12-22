//! Chertarea (vezi `wc_connections::step_joint`): forța de compresiune pe acțiuni, combinată CR 0.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
use wc_connections::step_joint::{check_step_joint, StepCase, StepJointSpec, StepReport};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotchAnalysisInput {
    pub spec: StepJointSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Compresiunea caracteristică din piesa comprimată, pe acțiuni [kN] (pozitivă = compresiune)
    #[serde(default)]
    pub forces: Vec<f64>,
    /// Ipoteze de calcul date direct
    #[serde(default)]
    pub direct: Vec<StepCase>,
}

pub fn analyze_notch(inp: &NotchAnalysisInput) -> StepReport {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases: Vec<StepCase> = if n > 0 {
        combinations::uls(&inp.actions[..n])
            .into_iter()
            .map(|c| StepCase {
                n: c.factors.iter().zip(&inp.forces).map(|(f, x)| f * x).sum(),
                name: c.name,
                duration: c.duration,
            })
            .collect()
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    check_step_joint(&inp.spec, &cases)
}
