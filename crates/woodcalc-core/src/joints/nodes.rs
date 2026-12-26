//! Noduri cu mai multe piese (vezi crate-ul `wc-nodes`): eforturi caracteristice pe acțiuni,
//! combinate după CR 0, sau ipoteze de calcul date direct.

use crate::joints::critical::{critical_cases, keep_worst};
use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
pub use wc_nodes::NodeCase;
use wc_nodes::{check_node, MemberForces, NodeReport, NodeSpec};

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
    /// Eforturile altor noduri cu aceeași alcătuire, pe aceleași acțiuni: se combină separat
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ForceSet<MemberForces>>,
}

impl NodeAnalysisInput {
    /// Refuză datele care nu pot fi un nod real (grupuri cu mii de tije).
    pub fn validate(&self) -> Result<(), String> {
        let groups = self.spec.members.iter().filter_map(|m| m.group.as_ref());
        wc_nodes::node::check_group_sizes(groups)
    }
}

/// Eforturile unui nod identic: `forces[acțiune][piesă]`, cu numele lui în fața ipotezelor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForceSet<F> {
    pub name: String,
    pub forces: Vec<Vec<F>>,
}

/// Ipotezele nodurilor identice: combinațiile fiecăruia, cu numele nodului în față.
fn other_cases<F, C>(
    others: &[ForceSet<F>],
    combine: impl Fn(&[Vec<F>]) -> Vec<C>,
    name: impl Fn(&mut C) -> &mut String,
) -> Vec<C> {
    others
        .iter()
        .flat_map(|o| {
            combine(&o.forces).into_iter().map(|mut c| {
                let n = name(&mut c);
                *n = format!("{} · {n}", o.name);
                c
            })
        })
        .collect()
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
                    o.p += f * e.p;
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
    let mut r = check_node(&inp.spec, &all_cases(inp));
    keep_worst(&mut r.cases, &mut r.governing, &mut r.notes, |c| {
        if c.mechanism {
            f64::INFINITY
        } else {
            c.utilization
        }
    });
    r
}

/// Doar ipotezele care pot hotărî dimensionarea nodului, ca ipoteze directe.
pub fn critical_node_cases(inp: &NodeAnalysisInput) -> Vec<NodeCase> {
    let cases = all_cases(inp);
    let efforts: Vec<_> = cases
        .iter()
        .map(|c| {
            let row = c.forces.iter().flat_map(|f| [f.n, f.v, f.m, f.p]);
            (c.duration, row.collect())
        })
        .collect();
    let keep = critical_cases(&efforts);
    keep.into_iter().map(|k| cases[k].clone()).collect()
}

fn all_cases(inp: &NodeAnalysisInput) -> Vec<NodeCase> {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases = if n > 0 {
        node_cases_from_actions(&inp.actions[..n], &inp.forces[..n], inp.spec.members.len())
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    cases.extend(other_cases(
        &inp.others,
        |f| node_cases_from_actions(&inp.actions, f, inp.spec.members.len()),
        |c| &mut c.name,
    ));
    cases
}

// ---------------------------------------------------------------------------------------------
// Noduri preluate din modele (ferme, șarpante)
// ---------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------
// Papuci metalici sudați
// ---------------------------------------------------------------------------------------------

use wc_nodes::shoe::{check_shoe, ShoeCase, ShoeForces, ShoeReport, ShoeSpec};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeAnalysisInput {
    pub spec: ShoeSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Pe acțiuni, valori caracteristice
    #[serde(default)]
    pub forces: Vec<ShoeForces>,
    #[serde(default)]
    pub direct: Vec<ShoeCase>,
}

impl ShoeAnalysisInput {
    /// Refuză datele care nu pot fi un papuc real (grupuri cu mii de tije).
    pub fn validate(&self) -> Result<(), String> {
        wc_nodes::node::check_group_sizes(&self.spec.groups)
    }
}

pub fn analyze_shoe(inp: &ShoeAnalysisInput) -> ShoeReport {
    let n = inp.actions.len().min(inp.forces.len());
    let mut cases: Vec<ShoeCase> = if n > 0 {
        combinations::uls(&inp.actions[..n])
            .into_iter()
            .map(|c| {
                let mut f = ShoeForces::default();
                for (k, e) in c.factors.iter().zip(&inp.forces[..n]) {
                    f.n += k * e.n;
                    f.v += k * e.v;
                    f.m += k * e.m;
                    f.v_lat += k * e.v_lat;
                }
                ShoeCase {
                    name: c.name,
                    duration: c.duration,
                    forces: f,
                }
            })
            .collect()
    } else {
        vec![]
    };
    cases.extend(inp.direct.iter().cloned());
    check_shoe(&inp.spec, &cases)
}

// ---- piesa metalică liberă (editorul de plăci 3D) ----

use wc_nodes::assembly::{check_assembly, AsmCase, AsmForces, AssemblyReport, AssemblySpec};

mod from_model;
pub use from_model::*;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyAnalysisInput {
    pub spec: AssemblySpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Pe acțiuni × piese, valori caracteristice
    #[serde(default)]
    pub forces: Vec<Vec<AsmForces>>,
    #[serde(default)]
    pub direct: Vec<AsmCase>,
    /// Nodurile identice (vezi [`NodeAnalysisInput::others`])
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ForceSet<AsmForces>>,
}

/// Ipotezele piesei libere din combinațiile SLU CR 0.
fn assembly_cases(actions: &[Action], forces: &[Vec<AsmForces>], members: usize) -> Vec<AsmCase> {
    let n = actions.len().min(forces.len());
    if n == 0 {
        return vec![];
    }
    combinations::uls(&actions[..n])
        .into_iter()
        .map(|c| {
            let mut f = vec![AsmForces::default(); members];
            for (k, row) in c.factors.iter().zip(forces) {
                for (fm, e) in f.iter_mut().zip(row) {
                    fm.n += k * e.n;
                    fm.v += k * e.v;
                    fm.vb += k * e.vb;
                    fm.m += k * e.m;
                    fm.mb += k * e.mb;
                    fm.p += k * e.p;
                }
            }
            AsmCase {
                name: c.name,
                duration: c.duration,
                forces: f,
            }
        })
        .collect()
}

pub fn analyze_assembly(inp: &AssemblyAnalysisInput) -> AssemblyReport {
    let nm = inp.spec.members.len();
    let mut cases = assembly_cases(&inp.actions, &inp.forces, nm);
    cases.extend(inp.direct.iter().cloned());
    cases.extend(other_cases(
        &inp.others,
        |f| assembly_cases(&inp.actions, f, nm),
        |c| &mut c.name,
    ));
    let mut r = check_assembly(&inp.spec, &cases);
    keep_worst(&mut r.cases, &mut r.governing, &mut r.notes, |c| {
        if c.mechanism {
            f64::INFINITY
        } else {
            c.utilization
        }
    });
    r
}

/// Papucul (șablon sau papuc existent) ca piesă liberă, cu eforturile lui pe acțiuni.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShoeAsAssembly {
    pub spec: AssemblySpec,
    pub forces: Vec<Vec<AsmForces>>,
    pub direct: Vec<AsmCase>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ForceSet<AsmForces>>,
}

pub fn shoe_to_assembly(inp: &ShoeAnalysisInput) -> ShoeAsAssembly {
    use wc_nodes::assembly::{shoe_forces, shoe_to_assembly as conv};
    ShoeAsAssembly {
        spec: conv(&inp.spec),
        forces: inp.forces.iter().map(|f| vec![shoe_forces(f)]).collect(),
        direct: inp
            .direct
            .iter()
            .map(|c| AsmCase {
                name: c.name.clone(),
                duration: c.duration,
                forces: vec![shoe_forces(&c.forces)],
            })
            .collect(),
        others: vec![],
    }
}

/// Nodul plan (fermă / șarpantă) ca piesă liberă, cu eforturile lui pe acțiuni.
pub fn node_to_assembly(inp: &NodeAnalysisInput) -> Result<ShoeAsAssembly, String> {
    use wc_nodes::assembly::{node_forces, node_to_assembly as conv};
    let all = |rows: &[Vec<MemberForces>]| -> Vec<Vec<AsmForces>> {
        rows.iter().map(|f| node_forces(&inp.spec, f)).collect()
    };
    Ok(ShoeAsAssembly {
        spec: conv(&inp.spec)?,
        forces: all(&inp.forces),
        others: inp
            .others
            .iter()
            .map(|o| ForceSet {
                name: o.name.clone(),
                forces: all(&o.forces),
            })
            .collect(),
        direct: inp
            .direct
            .iter()
            .map(|c| AsmCase {
                name: c.name.clone(),
                duration: c.duration,
                forces: node_forces(&inp.spec, &c.forces),
            })
            .collect(),
    })
}
