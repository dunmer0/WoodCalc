//! Dimensionarea îmbinărilor odată cu secțiunile: după ce secțiunile sunt alese, grupurile de
//! tije date de utilizator primesc cel mai mic număr de tije pe rând la care capacitatea trece.
//!
//! Se schimbă doar numărul de tije pe rând: tija, rândurile și distanțele rămân cele date (dacă
//! distanțele minime nu sunt respectate, asta rămâne semnalat și nu se repară aici). La ferme
//! nodurile se dimensionează deja la fiecare calcul; îmbinările din „Îmbinări” (noduri, papuci,
//! căprior pe pană) sunt elemente separate și nu se ating.

use super::*;
use crate::joints::capacity_utilization;
use crate::joints::RoofJointResult;

/// Cel mult atâtea tije pe un rând.
const MAX_PER_ROW: usize = 10;
/// Câte calcule complete se fac cel mult pentru îmbinări.
const MAX_RUNS: usize = 30;

/// Un grup de tije al modelului care se poate dimensiona.
pub(super) struct JointMut<'a> {
    pub key: &'static str,
    pub label: &'static str,
    pub rows: usize,
    pub per_row: &'a mut usize,
    /// Cel puțin atâtea tije pe rând
    pub min: usize,
}

/// Rezultatele care țin de grupul cu cheia dată.
fn belongs(key: &str, name: &str) -> bool {
    match key {
        "collar" => name.ends_with(" – căprior") && !name.starts_with("Coamă"),
        "ridge" => name.starts_with("Coamă – căprior pe căprior"),
        "splice" => name.ends_with("(eclise)"),
        "overlap" => name.starts_with("Petrecerea căpriorilor"),
        "bracing" => name.starts_with("Prinderea diagonalei"),
        _ => false,
    }
}

fn bolt_group<'a>(
    key: &'static str,
    label: &'static str,
    g: &'a mut crate::joints::BoltGroup,
) -> JointMut<'a> {
    let rows = g.rows.max(1);
    JointMut {
        key,
        label,
        rows,
        // un clește sau o eclisă prinsă într-un singur bulon se rotește liber
        min: if rows == 1 { 2 } else { 1 },
        per_row: &mut g.per_row,
    }
}

impl DesignModel {
    pub(super) fn joint_groups(&mut self) -> Vec<JointMut<'_>> {
        match self {
            DesignModel::Roof(i) => {
                let j = &mut i.joints;
                let mut v = vec![
                    bolt_group("collar", "Clești pe căpriori", &mut j.collar),
                    bolt_group("splice", "Eclisele înnădirii căpriorului", &mut j.splice),
                    bolt_group("overlap", "Petrecerea căpriorilor", &mut j.overlap),
                ];
                if let Some(r) = j.ridge.as_mut() {
                    v.push(bolt_group("ridge", "Căpriorii la coamă", r));
                }
                v
            }
            DesignModel::Wall(i) => i
                .racking
                .bracing
                .as_mut()
                .map(|b| JointMut {
                    key: "bracing",
                    label: "Capetele diagonalelor",
                    rows: 1,
                    per_row: &mut b.fastener_count,
                    min: 1,
                })
                .into_iter()
                .collect(),
            _ => vec![],
        }
    }

    /// Îmbinările calculate ale modelului.
    fn joint_results(&self) -> Result<Vec<RoofJointResult>, String> {
        wc_common::cancel::point();
        match self {
            DesignModel::Roof(i) => Ok(analyze_purlin_roof(i).map_err(|e| e.to_string())?.joints),
            DesignModel::Wall(i) => Ok(analyze_wall(i).map_err(|e| e.to_string())?.joints),
            _ => Ok(vec![]),
        }
    }
}

/// Utilizarea de capacitate (fără distanțele minime) a fiecărui grup; `None` = grupul nu apare
/// în model (de exemplu eclise fără înnădire).
fn utilizations(m: &mut DesignModel) -> Result<Vec<Option<f64>>, String> {
    let keys: Vec<&str> = m.joint_groups().iter().map(|g| g.key).collect();
    let res = m.joint_results()?;
    Ok(keys
        .iter()
        .map(|k| {
            res.iter()
                .filter(|j| belongs(k, &j.name))
                .map(|j| capacity_utilization(&j.report))
                .reduce(f64::max)
        })
        .collect())
}

fn counts(m: &mut DesignModel) -> Vec<usize> {
    m.joint_groups().iter().map(|g| *g.per_row).collect()
}

fn set_counts(m: &mut DesignModel, c: &[usize]) {
    for (g, c) in m.joint_groups().into_iter().zip(c) {
        *g.per_row = *c;
    }
}

/// Alege numărul de tije pe rând al fiecărui grup din `m` (modelul cu secțiunile deja alese).
pub(super) fn size_joints(m: &mut DesignModel) -> Result<Vec<JointChange>, String> {
    const OK: f64 = 1.0 + 1e-9;
    let info: Vec<(&str, &str, usize, usize)> = m
        .joint_groups()
        .iter()
        .map(|g| (g.key, g.label, g.rows, g.min))
        .collect();
    if info.is_empty() {
        return Ok(vec![]);
    }
    let before = counts(m);
    let u_before = utilizations(m)?;
    let mut cur = before.clone();
    let mut u = u_before.clone();
    let mut runs = 1;
    // în sus: grupurile care nu trec primesc câte o tijă pe rând
    loop {
        let grow: Vec<usize> = (0..cur.len())
            .filter(|&k| u[k].is_some_and(|x| x > OK) && cur[k] < MAX_PER_ROW)
            .collect();
        if grow.is_empty() || runs >= MAX_RUNS {
            break;
        }
        for &k in &grow {
            cur[k] += 1;
        }
        set_counts(m, &cur);
        u = utilizations(m)?;
        runs += 1;
    }
    // în jos: cele care trec pierd câte o tijă cât timp tot trec
    let mut frozen: Vec<bool> = (0..cur.len())
        .map(|k| u[k].is_none_or(|x| x > OK))
        .collect();
    while runs < MAX_RUNS {
        let shrink: Vec<usize> = (0..cur.len())
            .filter(|&k| !frozen[k] && cur[k] > info[k].3)
            .collect();
        if shrink.is_empty() {
            break;
        }
        let mut trial = cur.clone();
        for &k in &shrink {
            trial[k] -= 1;
        }
        set_counts(m, &trial);
        let ut = utilizations(m)?;
        runs += 1;
        for &k in &shrink {
            if ut[k].is_some_and(|x| x <= OK) {
                cur[k] = trial[k];
                u[k] = ut[k];
            } else {
                frozen[k] = true;
            }
        }
    }
    set_counts(m, &cur);
    Ok((0..cur.len())
        .filter_map(|k| {
            let (key, label, rows, _) = info[k];
            Some(JointChange {
                key: key.into(),
                label: label.into(),
                rows,
                before: before[k],
                after: cur[k],
                utilization_before: u_before[k]?,
                utilization_after: u[k]?,
                failed: u[k]? > OK,
            })
        })
        .collect())
}
