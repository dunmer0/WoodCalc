//! Noduri cu mai multe piese (vezi crate-ul `wc-nodes`): eforturi caracteristice pe acțiuni,
//! combinate după CR 0, sau ipoteze de calcul date direct.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
use wc_nodes::{check_node, MemberForces, NodeCase, NodeReport, NodeSpec};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeAnalysisInput {
    pub spec: NodeSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// `forces[acțiune][piesă]`, valori caracteristice (kN, kNm)
    #[serde(default)]
    pub forces: Vec<Vec<MemberForces>>,
    /// Ipoteze de calcul date direct (se adaugă la cele din combinații)
    #[serde(default)]
    pub direct: Vec<NodeCase>,
}

/// Ipotezele de calcul din combinațiile SLU CR 0.
pub fn node_cases_from_actions(
    actions: &[Action],
    forces: &[Vec<MemberForces>],
    members: usize,
) -> Vec<NodeCase> {
    combinations::uls(actions)
        .into_iter()
        .map(|c| {
            let mut out = vec![MemberForces::default(); members];
            for (f, per) in c.factors.iter().zip(forces) {
                for (o, e) in out.iter_mut().zip(per) {
                    o.n += f * e.n;
                    o.v += f * e.v;
                    o.m += f * e.m;
                }
            }
            NodeCase {
                name: c.name,
                duration: c.duration,
                forces: out,
            }
        })
        .collect()
}

pub fn analyze_node(inp: &NodeAnalysisInput) -> NodeReport {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases = if n > 0 {
        node_cases_from_actions(&inp.actions[..n], &inp.forces[..n], inp.spec.members.len())
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    check_node(&inp.spec, &cases)
}
