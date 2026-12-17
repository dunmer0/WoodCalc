//! Acțiuni și combinații conform CR 0-2012.
//!
//! - SLU, gruparea fundamentală (Tabel 7.2): 1,35·Gk,sup / 1,0·Gk,inf + 1,5·Qk,1 + Σ 1,5·ψ0,i·Qk,i
//! - SLS: caracteristică, frecventă, cvasipermanentă (cap. 7.3)
//! - ψ0, ψ1, ψ2 din Tabelul 7.1
//!
//! Pentru lemn, fiecare combinație primește și clasa de durată a celei mai
//! scurte acțiuni din ea (EC5 3.1.3(2)), din care rezultă kmod.

use serde::{Deserialize, Serialize};

use wc_common::LoadDuration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Permanent,
    /// Încărcări utile: rezidențial
    ImposedResidential,
    /// Încărcări utile: birouri
    ImposedOffice,
    /// Încărcări utile: întruniri/adunare
    ImposedAssembly,
    /// Încărcări utile: spații comerciale
    ImposedShopping,
    /// Încărcări utile: depozitare
    ImposedStorage,
    /// Încărcări utile pe acoperișuri (întreținere)
    Roof,
    Snow,
    Wind,
    Temperature,
}

/// Factorii de grupare ψ0, ψ1, ψ2.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Psi {
    pub psi0: f64,
    pub psi1: f64,
    pub psi2: f64,
}

impl ActionKind {
    pub fn is_permanent(self) -> bool {
        matches!(self, ActionKind::Permanent)
    }

    /// CR 0-2012 Tabel 7.1
    pub fn psi(self) -> Psi {
        let (psi0, psi1, psi2) = match self {
            ActionKind::Permanent => (1.0, 1.0, 1.0),
            ActionKind::ImposedResidential => (0.7, 0.5, 0.3),
            ActionKind::ImposedOffice => (0.7, 0.5, 0.3),
            ActionKind::ImposedAssembly => (0.7, 0.7, 0.6),
            ActionKind::ImposedShopping => (0.7, 0.7, 0.6),
            ActionKind::ImposedStorage => (1.0, 0.9, 0.8),
            ActionKind::Roof => (0.7, 0.0, 0.0),
            ActionKind::Snow => (0.7, 0.5, 0.4),
            ActionKind::Wind => (0.7, 0.2, 0.0),
            ActionKind::Temperature => (0.6, 0.5, 0.0),
        };
        Psi { psi0, psi1, psi2 }
    }

    /// Clasa de durată implicită (EC5 Tabel 2.2; NB: clasele recomandate).
    pub fn default_duration(self) -> LoadDuration {
        match self {
            ActionKind::Permanent => LoadDuration::Permanent,
            ActionKind::ImposedStorage => LoadDuration::LongTerm,
            ActionKind::ImposedResidential
            | ActionKind::ImposedOffice
            | ActionKind::ImposedAssembly
            | ActionKind::ImposedShopping => LoadDuration::MediumTerm,
            ActionKind::Roof | ActionKind::Snow | ActionKind::Temperature => {
                LoadDuration::ShortTerm
            }
            ActionKind::Wind => LoadDuration::Instantaneous,
        }
    }
}

/// O acțiune (caz de încărcare) definită de utilizator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub name: String,
    pub kind: ActionKind,
    /// Suprascrie clasa de durată implicită.
    #[serde(default)]
    pub duration: Option<LoadDuration>,
    /// Acțiunile din același grup se exclud reciproc (ex. direcții de vânt,
    /// sau încărcarea utilă pe acoperiș față de zăpadă).
    #[serde(default)]
    pub exclusive_group: Option<String>,
}

impl Action {
    pub fn new(name: &str, kind: ActionKind) -> Self {
        Self {
            name: name.into(),
            kind,
            duration: None,
            exclusive_group: None,
        }
    }
    pub fn in_group(mut self, g: &str) -> Self {
        self.exclusive_group = Some(g.into());
        self
    }
    pub fn duration(&self) -> LoadDuration {
        self.duration
            .unwrap_or_else(|| self.kind.default_duration())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombinationKind {
    UlsFundamental,
    SlsCharacteristic,
    SlsFrequent,
    SlsQuasiPermanent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Combination {
    pub name: String,
    pub kind: CombinationKind,
    /// Factorul fiecărei acțiuni, în ordinea listei de acțiuni
    pub factors: Vec<f64>,
    /// Acțiunea variabilă predominantă
    pub leading: Option<usize>,
    /// Clasa de durată a celei mai scurte acțiuni prezente
    pub duration: LoadDuration,
}

pub const GAMMA_G_SUP: f64 = 1.35;
pub const GAMMA_G_INF: f64 = 1.0;
pub const GAMMA_Q: f64 = 1.5;

/// Toate submulțimile de acțiuni variabile compatibile cu grupurile exclusive.
fn variable_subsets(actions: &[Action]) -> Vec<Vec<usize>> {
    let vars: Vec<usize> = (0..actions.len())
        .filter(|&i| !actions[i].kind.is_permanent())
        .collect();
    let mut out = Vec::new();
    for mask in 0u64..(1u64 << vars.len()) {
        let set: Vec<usize> = vars
            .iter()
            .enumerate()
            .filter(|(k, _)| mask & (1 << k) != 0)
            .map(|(_, &i)| i)
            .collect();
        let mut groups: Vec<&str> = set
            .iter()
            .filter_map(|&i| actions[i].exclusive_group.as_deref())
            .collect();
        let n = groups.len();
        groups.sort_unstable();
        groups.dedup();
        if groups.len() == n {
            out.push(set);
        }
    }
    out
}

fn duration_of(actions: &[Action], factors: &[f64]) -> LoadDuration {
    actions
        .iter()
        .zip(factors)
        .filter(|(_, &f)| f > 0.0)
        .map(|(a, _)| a.duration())
        .max()
        .unwrap_or(LoadDuration::Permanent)
}

fn label(actions: &[Action], factors: &[f64]) -> String {
    let parts: Vec<String> = actions
        .iter()
        .zip(factors)
        .filter(|(_, &f)| f > 0.0)
        .map(|(a, f)| format!("{}·{}", fmt_factor(*f), a.name))
        .collect();
    if parts.is_empty() {
        "—".into()
    } else {
        parts.join(" + ")
    }
}

fn fmt_factor(f: f64) -> String {
    let s = format!("{f:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.replace('.', ",")
}

fn push_unique(out: &mut Vec<Combination>, c: Combination) {
    if !out.iter().any(|o| {
        o.kind == c.kind
            && o.factors
                .iter()
                .zip(&c.factors)
                .all(|(a, b)| (a - b).abs() < 1e-12)
    }) {
        out.push(c);
    }
}

/// SLU, gruparea fundamentală (CR 0-2012, 6.4.3.2 și Tabel 7.2).
/// Acțiunile permanente se iau toate cu γG,sup sau toate cu γG,inf.
pub fn uls_fundamental(actions: &[Action]) -> Vec<Combination> {
    let mut out = Vec::new();
    for set in variable_subsets(actions) {
        let leaders: Vec<Option<usize>> = if set.is_empty() {
            vec![None]
        } else {
            set.iter().map(|&i| Some(i)).collect()
        };
        for leading in leaders {
            for g in [GAMMA_G_SUP, GAMMA_G_INF] {
                if set.is_empty() && g == GAMMA_G_INF {
                    continue;
                }
                let factors: Vec<f64> = actions
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        if a.kind.is_permanent() {
                            g
                        } else if Some(i) == leading {
                            GAMMA_Q
                        } else if set.contains(&i) {
                            GAMMA_Q * a.kind.psi().psi0
                        } else {
                            0.0
                        }
                    })
                    .collect();
                push_unique(
                    &mut out,
                    Combination {
                        name: label(actions, &factors),
                        kind: CombinationKind::UlsFundamental,
                        duration: duration_of(actions, &factors),
                        leading,
                        factors,
                    },
                );
            }
        }
    }
    out
}

/// Combinații SLS de tipul dat (CR 0-2012 cap. 7.3).
pub fn sls(actions: &[Action], kind: CombinationKind) -> Vec<Combination> {
    let mut out = Vec::new();
    for set in variable_subsets(actions) {
        let leaders: Vec<Option<usize>> = if set.is_empty() {
            vec![None]
        } else {
            set.iter().map(|&i| Some(i)).collect()
        };
        for leading in leaders {
            let factors: Vec<f64> = actions
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let psi = a.kind.psi();
                    if a.kind.is_permanent() {
                        1.0
                    } else if !set.contains(&i) {
                        0.0
                    } else {
                        let lead = Some(i) == leading;
                        match kind {
                            CombinationKind::SlsCharacteristic => {
                                if lead {
                                    1.0
                                } else {
                                    psi.psi0
                                }
                            }
                            CombinationKind::SlsFrequent => {
                                if lead {
                                    psi.psi1
                                } else {
                                    psi.psi2
                                }
                            }
                            CombinationKind::SlsQuasiPermanent => psi.psi2,
                            CombinationKind::UlsFundamental => unreachable!(),
                        }
                    }
                })
                .collect();
            push_unique(
                &mut out,
                Combination {
                    name: label(actions, &factors),
                    kind,
                    duration: duration_of(actions, &factors),
                    leading,
                    factors,
                },
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roof_actions() -> Vec<Action> {
        vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("S", ActionKind::Snow),
            Action::new("W+", ActionKind::Wind).in_group("vant"),
            Action::new("W-", ActionKind::Wind).in_group("vant"),
        ]
    }

    #[test]
    fn uls_contains_basic_combos() {
        let a = roof_actions();
        let c = uls_fundamental(&a);
        let has = |f: &[f64]| {
            c.iter()
                .any(|x| x.factors.iter().zip(f).all(|(a, b)| (a - b).abs() < 1e-9))
        };
        assert!(has(&[1.35, 0.0, 0.0, 0.0]));
        assert!(has(&[1.35, 1.5, 0.0, 0.0]));
        assert!(has(&[1.35, 1.5, 1.05, 0.0]));
        assert!(has(&[1.35, 1.05, 1.5, 0.0]));
        assert!(has(&[1.0, 0.0, 0.0, 1.5]));
        // vânt + și vânt - nu apar împreună
        assert!(!c.iter().any(|x| x.factors[2] > 0.0 && x.factors[3] > 0.0));
    }

    #[test]
    fn duration_is_shortest() {
        let a = roof_actions();
        let c = uls_fundamental(&a);
        let g_only = c
            .iter()
            .find(|x| x.factors[1..].iter().all(|&f| f == 0.0))
            .unwrap();
        assert_eq!(g_only.duration, LoadDuration::Permanent);
        let gs = c
            .iter()
            .find(|x| x.factors == vec![1.35, 1.5, 0.0, 0.0])
            .unwrap();
        assert_eq!(gs.duration, LoadDuration::ShortTerm);
        let gw = c.iter().find(|x| x.factors[2] > 0.0).unwrap();
        assert_eq!(gw.duration, LoadDuration::Instantaneous);
    }

    #[test]
    fn sls_quasi_permanent() {
        let a = roof_actions();
        let c = sls(&a, CombinationKind::SlsQuasiPermanent);
        assert!(c.iter().any(|x| x.factors == vec![1.0, 0.4, 0.0, 0.0]));
    }

    #[test]
    fn label_format() {
        let a = roof_actions();
        assert_eq!(
            label(&a, &[1.35, 1.5, 1.05, 0.0]),
            "1,35·G + 1,5·S + 1,05·W+"
        );
    }
}
