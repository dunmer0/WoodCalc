//! Fluxuri de calcul compuse.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action, Combination};
use wc_common::math::argmax_by;
use wc_ec5::{check_member, DesignForces, MemberDesign, MemberReport};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementWithActions {
    pub member: MemberDesign,
    pub actions: Vec<Action>,
    /// Eforturile caracteristice produse de fiecare acțiune (aceeași ordine ca `actions`).
    pub forces: Vec<DesignForces>,
    /// Verificarea la foc (SR EN 1995-1-2), cu gruparea de incendiu a acelorași acțiuni
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<wc_ec5::FireDesign>,
}

/// Combinația de incendiu determinantă și verificarea pe secțiunea rămasă.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FireResult {
    pub combination: Combination,
    pub forces: DesignForces,
    pub report: wc_ec5::FireReport,
    pub max_utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombinationResult {
    pub combination: Combination,
    pub forces: DesignForces,
    pub report: MemberReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementReport {
    pub results: Vec<CombinationResult>,
    /// Indexul combinației determinante în `results`
    pub governing: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<FireResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum WorkflowError {
    ForcesCountMismatch { actions: usize, forces: usize },
}

impl std::fmt::Display for WorkflowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkflowError::ForcesCountMismatch { actions, forces } => {
                write!(f, "{actions} acțiuni dar {forces} seturi de eforturi")
            }
        }
    }
}

impl std::error::Error for WorkflowError {}

/// Eforturile de calcul pentru o combinație: Σ factor_i · E_k,i
pub fn combine_forces(c: &Combination, forces: &[DesignForces]) -> DesignForces {
    c.factors
        .iter()
        .zip(forces)
        .fold(DesignForces::default(), |acc, (f, e)| {
            acc.add(&e.scaled(*f))
        })
}

/// Generează combinațiile SLU (CR 0-2012) și verifică elementul în fiecare,
/// cu kmod corespunzător duratei fiecărei combinații.
pub fn check_element_with_actions(
    inp: &ElementWithActions,
) -> Result<ElementReport, WorkflowError> {
    if inp.actions.len() != inp.forces.len() {
        return Err(WorkflowError::ForcesCountMismatch {
            actions: inp.actions.len(),
            forces: inp.forces.len(),
        });
    }
    let results: Vec<CombinationResult> = combinations::uls(&inp.actions)
        .into_iter()
        .map(|c| {
            let forces = combine_forces(&c, &inp.forces);
            let report = check_member(&inp.member, &forces, c.duration);
            CombinationResult {
                combination: c,
                forces,
                report,
            }
        })
        .collect();
    let governing = argmax_by(&results, |r| r.report.max_utilization);
    let fire = inp.fire.and_then(|fd| {
        let all: Vec<FireResult> = combinations::fire(&inp.actions, fd.frequent_leading)
            .into_iter()
            .map(|c| {
                let forces = combine_forces(&c, &inp.forces);
                let report = wc_ec5::check_member_fire(&inp.member, &fd, &forces);
                FireResult {
                    max_utilization: report.report.max_utilization,
                    combination: c,
                    forces,
                    report,
                }
            })
            .collect();
        argmax_by(&all, |r| r.max_utilization).map(|k| all[k].clone())
    });
    Ok(ElementReport {
        results,
        governing,
        fire,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_actions::ActionKind;
    use wc_common::units::{in_knm, knm};
    use wc_common::{LoadDuration, ServiceClass};
    use wc_ec5::Stability;
    use wc_materials::{RectSection, StrengthClass};

    #[test]
    fn permanent_only_can_govern_due_to_kmod() {
        // G mare, S mic: 1,35·G cu kmod 0,6 guvernează față de 1,35·G + 1,5·S cu kmod 0,9
        let inp = ElementWithActions {
            fire: None,
            member: MemberDesign {
                material: StrengthClass::C24,
                section: RectSection::mm(100.0, 200.0),
                service_class: ServiceClass::SC1,
                k_sys: 1.0,
                stability: Stability::default(),
                bearing: None,
            },
            actions: vec![
                Action::new("G", ActionKind::Permanent),
                Action::new("S", ActionKind::Snow),
            ],
            forces: vec![
                DesignForces {
                    m_y: knm(4.0),
                    ..Default::default()
                },
                DesignForces {
                    m_y: knm(0.5),
                    ..Default::default()
                },
            ],
        };
        let r = check_element_with_actions(&inp).unwrap();
        let g = &r.results[r.governing.unwrap()];
        assert_eq!(g.combination.duration, LoadDuration::Permanent);
        assert!((in_knm(g.forces.m_y) - 5.4).abs() < 1e-9);
    }

    #[test]
    fn mismatch_errors() {
        let inp = ElementWithActions {
            fire: None,
            member: MemberDesign {
                material: StrengthClass::C24,
                section: RectSection::mm(100.0, 200.0),
                service_class: ServiceClass::SC1,
                k_sys: 1.0,
                stability: Stability::default(),
                bearing: None,
            },
            actions: vec![Action::new("G", ActionKind::Permanent)],
            forces: vec![],
        };
        assert!(check_element_with_actions(&inp).is_err());
    }
}
