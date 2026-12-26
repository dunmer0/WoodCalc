//! Acțiuni și combinații conform CR 0-2012.
//!
//! - SLU, gruparea fundamentală (Tabel 7.2): 1,35·Gk,sup / 1,0·Gk,inf + 1,5·Qk,1 + Σ 1,5·ψ0,i·Qk,i
//! - SLU, gruparea seismică (6.4.3.4): Σ Gk,j + AEd + Σ ψ2,i·Qk,i (AEd conține deja γI,e)
//! - situația de incendiu, grupare accidentală (6.4.3.3): Σ Gk,j + (ψ1,1 sau ψ2,1)·Qk,1 + Σ ψ2,i·Qk,i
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
    /// Acțiunea seismică de calcul AEd (P100-1), intră doar în gruparea seismică
    Seismic,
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

    pub fn is_seismic(self) -> bool {
        matches!(self, ActionKind::Seismic)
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
            ActionKind::Seismic => (0.0, 0.0, 0.0),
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
            ActionKind::Wind | ActionKind::Seismic => LoadDuration::Instantaneous,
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
    UlsSeismic,
    /// Situația de incendiu (grupare accidentală)
    Fire,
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

/// Toate submulțimile de acțiuni variabile compatibile cu grupurile exclusive
/// (fără acțiunea seismică, care intră doar în gruparea seismică).
fn variable_subsets(actions: &[Action]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new()];
    for (i, a) in actions.iter().enumerate() {
        if a.kind.is_permanent() || a.kind.is_seismic() {
            continue;
        }
        // fiecare acțiune se adaugă la submulțimile care nu au deja una din grupul ei
        let with: Vec<Vec<usize>> = out
            .iter()
            .filter(|set| {
                a.exclusive_group.is_none()
                    || !set
                        .iter()
                        .any(|&j| actions[j].exclusive_group == a.exclusive_group)
            })
            .map(|set| set.iter().copied().chain([i]).collect())
            .collect();
        out.extend(with);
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

/// Acțiunile care pot fi pe rând predominante într-un set de variabile; fără variabile rămâne
/// o singură situație, fără acțiune predominantă.
fn leaders(set: &[usize]) -> Vec<Option<usize>> {
    if set.is_empty() {
        vec![None]
    } else {
        set.iter().map(|&i| Some(i)).collect()
    }
}

/// SLU, gruparea fundamentală (CR 0-2012, 6.4.3.2 și Tabel 7.2).
/// Acțiunile permanente se iau toate cu γG,sup sau toate cu γG,inf.
pub fn uls_fundamental(actions: &[Action]) -> Vec<Combination> {
    let mut out = Vec::new();
    for set in variable_subsets(actions) {
        for leading in leaders(&set) {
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

/// SLU, gruparea seismică (CR 0-2012 6.4.3.4): Σ Gk,j + AEd + Σ ψ2,i·Qk,i.
/// Fiecare acțiune seismică (ex. AE+ / AE−) se ia pe rând; AEd conține deja γI,e.
pub fn uls_seismic(actions: &[Action]) -> Vec<Combination> {
    let mut out = Vec::new();
    let seismic: Vec<usize> = (0..actions.len())
        .filter(|&i| actions[i].kind.is_seismic())
        .collect();
    for &e in &seismic {
        for set in variable_subsets(actions) {
            let factors: Vec<f64> = actions
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    if a.kind.is_permanent() || i == e {
                        1.0
                    } else if set.contains(&i) {
                        a.kind.psi().psi2
                    } else {
                        0.0
                    }
                })
                .collect();
            push_unique(
                &mut out,
                Combination {
                    name: format!("Seism: {}", label(actions, &factors)),
                    kind: CombinationKind::UlsSeismic,
                    duration: duration_of(actions, &factors),
                    leading: Some(e),
                    factors,
                },
            );
        }
    }
    out
}

/// Situația de incendiu, grupare accidentală (CR 0-2012 6.4.3.3, SR EN 1991-1-2 4.3.1):
/// Σ Gk,j + ψ·Qk,1 + Σ ψ2,i·Qk,i, fără acțiunea seismică. Variabila predominantă se ia cu
/// valoarea frecventă ψ1,1 (`frequent_leading`, acoperitor) sau cu cea cvasipermanentă ψ2,1
/// (valoarea recomandată în SR EN 1991-1-2).
pub fn fire(actions: &[Action], frequent_leading: bool) -> Vec<Combination> {
    let mut out = Vec::new();
    for set in variable_subsets(actions) {
        for leading in leaders(&set) {
            let factors: Vec<f64> = actions
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let psi = a.kind.psi();
                    if a.kind.is_permanent() {
                        1.0
                    } else if !set.contains(&i) {
                        0.0
                    } else if Some(i) == leading && frequent_leading {
                        psi.psi1
                    } else {
                        psi.psi2
                    }
                })
                .collect();
            push_unique(
                &mut out,
                Combination {
                    name: format!("Foc: {}", label(actions, &factors)),
                    kind: CombinationKind::Fire,
                    duration: duration_of(actions, &factors),
                    leading,
                    factors,
                },
            );
        }
    }
    out
}

/// Toate combinațiile SLU: gruparea fundamentală și, dacă există acțiuni seismice, cea seismică.
pub fn uls(actions: &[Action]) -> Vec<Combination> {
    let mut out = uls_fundamental(actions);
    out.extend(uls_seismic(actions));
    out
}

/// Combinații SLS de tipul dat (CR 0-2012 cap. 7.3).
pub fn sls(actions: &[Action], kind: CombinationKind) -> Vec<Combination> {
    let mut out = Vec::new();
    for set in variable_subsets(actions) {
        for leading in leaders(&set) {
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
                            CombinationKind::UlsFundamental
                            | CombinationKind::UlsSeismic
                            | CombinationKind::Fire => {
                                unreachable!()
                            }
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
    fn fire_combinations() {
        let a = roof_actions();
        let has = |c: &[Combination], f: &[f64]| c.iter().any(|x| x.factors == f);
        // ψ1 la predominantă: zăpadă 0,5 (vânt ψ2 = 0), vânt 0,2 + zăpadă 0,4
        let c = fire(&a, true);
        assert!(has(&c, &[1.0, 0.0, 0.0, 0.0]));
        assert!(has(&c, &[1.0, 0.5, 0.0, 0.0]));
        assert!(has(&c, &[1.0, 0.4, 0.2, 0.0]));
        assert!(has(&c, &[1.0, 0.4, 0.0, 0.2]));
        assert!(c.iter().all(|x| x.kind == CombinationKind::Fire));
        assert!(c.iter().all(|x| x.name.starts_with("Foc: ")));
        // ψ2 peste tot: rămân doar G și G + 0,4·S
        let c = fire(&a, false);
        assert_eq!(c.len(), 2);
        assert!(has(&c, &[1.0, 0.4, 0.0, 0.0]));
    }

    #[test]
    fn sls_quasi_permanent() {
        let a = roof_actions();
        let c = sls(&a, CombinationKind::SlsQuasiPermanent);
        assert!(c.iter().any(|x| x.factors == vec![1.0, 0.4, 0.0, 0.0]));
    }

    #[test]
    fn seismic_combination() {
        let mut a = roof_actions();
        a.push(Action::new("AE+", ActionKind::Seismic).in_group("seism"));
        a.push(Action::new("AE−", ActionKind::Seismic).in_group("seism"));
        // seismul nu intră în gruparea fundamentală și nici în SLS
        assert!(uls_fundamental(&a)
            .iter()
            .all(|c| c.factors[4] == 0.0 && c.factors[5] == 0.0));
        assert!(sls(&a, CombinationKind::SlsCharacteristic)
            .iter()
            .all(|c| c.factors[4] == 0.0));
        let s = uls_seismic(&a);
        // G + AE+ + 0,4·S (vântul are ψ2 = 0)
        assert!(s
            .iter()
            .any(|c| c.factors == vec![1.0, 0.4, 0.0, 0.0, 1.0, 0.0]));
        assert!(s
            .iter()
            .any(|c| c.factors == vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0]));
        assert!(s.iter().all(|c| c.kind == CombinationKind::UlsSeismic
            && c.duration == LoadDuration::Instantaneous
            && c.factors[4] + c.factors[5] == 1.0));
        assert_eq!(uls(&a).len(), uls_fundamental(&a).len() + s.len());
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
