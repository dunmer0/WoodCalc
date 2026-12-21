//! Rezolvarea sistemelor liniare dense (eliminare Gauss cu pivotare parțială).
//! Structurile din aplicație au cel mult câteva sute de grade de libertate.

use wc_common::math::max_abs;

/// Rezolvă `a · x = b` în loc. Întoarce `None` dacă matricea este singulară
/// (structură instabilă / mecanism). Toleranța pivotului e relativă la cel mai mare
/// coeficient al matricei (cel puțin 1).
pub fn solve_dense(a: &mut [Vec<f64>], b: &mut [f64]) -> Option<Vec<f64>> {
    let tol = max_abs(a).max(1.0) * 1e-12;
    wc_common::math::solve_dense(a, b, tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_system() {
        let mut a = vec![vec![2.0, 1.0], vec![1.0, 3.0]];
        let mut b = vec![3.0, 5.0];
        let x = solve_dense(&mut a, &mut b).unwrap();
        assert!((x[0] - 0.8).abs() < 1e-12 && (x[1] - 1.4).abs() < 1e-12);
    }

    #[test]
    fn singular() {
        let mut a = vec![vec![1.0, 2.0], vec![2.0, 4.0]];
        let mut b = vec![1.0, 2.0];
        assert!(solve_dense(&mut a, &mut b).is_none());
    }
}
