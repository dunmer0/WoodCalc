//! Calcule numerice comune: sisteme liniare dense, interpolare liniară în tabele.

/// Rezolvă `a · x = b` prin eliminare Gauss cu pivotare parțială, modificând `a` și `b`.
/// Întoarce `None` dacă un pivot e sub `tol` (matrice singulară: structură instabilă,
/// mecanism). Fiecare apelant își alege toleranța după scara matricei lui.
#[allow(clippy::needless_range_loop)]
pub fn solve_dense(a: &mut [Vec<f64>], b: &mut [f64], tol: f64) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < tol {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            if f != 0.0 {
                for k in col..n {
                    a[row][k] -= f * a[col][k];
                }
                b[row] -= f * b[col];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| a[i][k] * x[k]).sum();
        x[i] = (b[i] - s) / a[i][i];
    }
    Some(x)
}

/// Poziția elementului cu cheia cea mai mare (ultimul dintre cele egale); `None` pe listă goală.
/// Așa se alege combinația sau ipoteza determinantă.
pub fn argmax_by<T>(items: &[T], key: impl Fn(&T) -> f64) -> Option<usize> {
    items
        .iter()
        .enumerate()
        .max_by(|a, b| key(a.1).total_cmp(&key(b.1)))
        .map(|(i, _)| i)
}

/// Cea mai mare valoare absolută din matrice.
pub fn max_abs(a: &[Vec<f64>]) -> f64 {
    a.iter()
        .flat_map(|r| r.iter())
        .fold(0.0f64, |m, v| m.max(v.abs()))
}

/// Interpolare liniară într-un tabel de `n` puncte `at(i) = (x, y)` cu x crescător; în afara
/// tabelului se păstrează valorile de capăt.
pub fn interp_by(n: usize, at: impl Fn(usize) -> (f64, f64), x: f64) -> f64 {
    let (x0, y0) = at(0);
    if x <= x0 {
        return y0;
    }
    for k in 1..n {
        let (a, b) = (at(k - 1), at(k));
        if x <= b.0 {
            let t = (x - a.0) / (b.0 - a.0);
            return a.1 + t * (b.1 - a.1);
        }
    }
    at(n - 1).1
}

/// Interpolare liniară în tabelul de perechi `(x, y)`.
pub fn interp_table(pts: &[(f64, f64)], x: f64) -> f64 {
    interp_by(pts.len(), |i| pts[i], x)
}

/// Interpolare liniară în tabelul dat pe coloane `xs`, `ys`.
pub fn interp_xy(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    interp_by(xs.len().min(ys.len()), |i| (xs[i], ys[i]), x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argmax_takes_the_last_of_equal_keys() {
        assert_eq!(argmax_by(&[1.0, 3.0, 2.0, 3.0], |x| *x), Some(3));
        assert_eq!(argmax_by(&[] as &[f64], |x| *x), None);
    }

    #[test]
    fn small_system() {
        let mut a = vec![vec![2.0, 1.0], vec![1.0, 3.0]];
        let mut b = vec![3.0, 5.0];
        let x = solve_dense(&mut a, &mut b, 1e-12).unwrap();
        assert!((x[0] - 0.8).abs() < 1e-12 && (x[1] - 1.4).abs() < 1e-12);
    }

    #[test]
    fn singular() {
        let mut a = vec![vec![1.0, 2.0], vec![2.0, 4.0]];
        let mut b = vec![1.0, 2.0];
        assert!(solve_dense(&mut a, &mut b, 1e-12).is_none());
    }

    #[test]
    fn table() {
        let t = [(0.0, 10.0), (1.0, 20.0), (3.0, 0.0)];
        assert_eq!(interp_table(&t, -1.0), 10.0);
        assert_eq!(interp_table(&t, 0.5), 15.0);
        assert_eq!(interp_table(&t, 2.0), 10.0);
        assert_eq!(interp_table(&t, 9.0), 0.0);
        assert_eq!(interp_xy(&[0.0, 1.0, 3.0], &[10.0, 20.0, 0.0], 2.0), 10.0);
    }
}
