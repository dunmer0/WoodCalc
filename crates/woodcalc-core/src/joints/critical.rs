//! Ipotezele care pot hotărî o dimensionare, dintre miile date de vântul pe zone × nodurile
//! identice. La căutare se încearcă doar ele; alcătuirea găsită se verifică apoi la toate.

use wc_common::LoadDuration;

/// Direcțiile în care se caută extremele, pe lângă fiecare efort în parte.
const DIRECTIONS: usize = 48;

/// Indicii ipotezelor extreme: pentru fiecare durată, cele mai mari și mai mici valori ale fiecărui
/// efort și ale unor combinații liniare de eforturi (marginea norului de puncte). Rezistențele sunt
/// aproape convexe în eforturi, deci celelalte ipoteze, din interior, sunt mai puțin solicitate.
pub fn critical_cases(cases: &[(LoadDuration, Vec<f64>)]) -> Vec<usize> {
    let dim = cases.first().map_or(0, |c| c.1.len());
    let scale: Vec<f64> = (0..dim)
        .map(|m| cases.iter().map(|c| c.1[m].abs()).fold(0.0, f64::max))
        .map(|x| if x > 1e-9 { 1.0 / x } else { 0.0 })
        .collect();
    // pseudoaleator, dar mereu la fel
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let mut directions: Vec<Vec<f64>> = (0..dim)
        .filter(|&m| scale[m] > 0.0)
        .map(|m| {
            (0..dim)
                .map(|k| if k == m { scale[k] } else { 0.0 })
                .collect()
        })
        .collect();
    directions.extend((0..DIRECTIONS).map(|_| scale.iter().map(|s| s * random()).collect()));

    let mut durations: Vec<LoadDuration> = Vec::new();
    for c in cases {
        if !durations.contains(&c.0) {
            durations.push(c.0);
        }
    }
    let mut keep = Vec::new();
    for t in durations {
        for d in &directions {
            let along = |k: &usize| -> f64 { d.iter().zip(&cases[*k].1).map(|(a, b)| a * b).sum() };
            let list = || (0..cases.len()).filter(|&k| cases[k].0 == t);
            keep.extend(list().max_by(|a, b| along(a).total_cmp(&along(b))));
            keep.extend(list().min_by(|a, b| along(a).total_cmp(&along(b))));
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// Peste atâtea ipoteze, raportul le trimite interfeței doar pe cele mai solicitate.
const MANY: usize = 200;
const SHOWN: usize = 60;

/// Scurtează lista de rezultate a unui calcul cu foarte multe ipoteze. Toate au fost verificate;
/// rămân cele mai solicitate, în ordinea lor, și nota cu numărul total.
pub(crate) fn keep_worst<C>(
    cases: &mut Vec<C>,
    governing: &mut Option<usize>,
    notes: &mut Vec<String>,
    utilization: impl Fn(&C) -> f64,
) {
    let n = cases.len();
    if n <= MANY {
        return;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let first = |k: usize| *governing == Some(k);
        first(b)
            .cmp(&first(a))
            .then(utilization(&cases[b]).total_cmp(&utilization(&cases[a])))
    });
    order.truncate(SHOWN);
    order.sort_unstable();
    *governing = governing.and_then(|g| order.iter().position(|&k| k == g));
    let mut k = 0;
    cases.retain(|_| {
        k += 1;
        order.binary_search(&(k - 1)).is_ok()
    });
    notes.push(format!(
        "S-au verificat {n} ipoteze; în listă sunt cele mai solicitate {SHOWN}."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_edge_of_the_cloud_for_each_duration() {
        let mut cases = Vec::new();
        for t in [LoadDuration::Permanent, LoadDuration::ShortTerm] {
            for i in -10..=10 {
                for j in -10..=10 {
                    cases.push((t, vec![f64::from(i), 0.1 * f64::from(j)]));
                }
            }
        }
        let keep = critical_cases(&cases);
        assert!(keep.len() < 60, "{}", keep.len());
        for t in [LoadDuration::Permanent, LoadDuration::ShortTerm] {
            for corner in [[10.0, 1.0], [10.0, -1.0], [-10.0, 1.0], [-10.0, -1.0]] {
                assert!(keep.iter().any(|&k| cases[k].0 == t
                    && (cases[k].1[0] - corner[0]).abs() < 1e-9
                    && (cases[k].1[1] - corner[1]).abs() < 1e-9));
            }
        }
        assert!(critical_cases(&[]).is_empty());
    }

    #[test]
    fn long_reports_keep_the_worst_cases_and_the_governing_one() {
        let mut cases: Vec<f64> = (0..1000).map(|k| f64::from(k % 500)).collect();
        let (mut governing, mut notes) = (Some(499), vec![]);
        keep_worst(&mut cases, &mut governing, &mut notes, |c| *c);
        assert_eq!(cases.len(), SHOWN);
        assert_eq!(cases[governing.unwrap()], 499.0);
        assert!(cases.iter().all(|c| *c >= 470.0));
        assert!(notes[0].contains("1000"));
        let mut few = vec![1.0; MANY];
        keep_worst(&mut few, &mut governing, &mut notes, |c| *c);
        assert_eq!((few.len(), notes.len()), (MANY, 1));
    }
}
