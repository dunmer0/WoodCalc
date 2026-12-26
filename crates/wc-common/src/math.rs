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

/// Valoarea după care se ordonează ipotezele (o utilizare, de obicei), rotunjită la 9 cifre
/// semnificative.
///
/// Ipotezele pot ajunge la aceeași valoare pe drumuri diferite: de exemplu când o verificare
/// de distanțe, aceeași în toate, dă utilizarea fiecăreia. Atunci diferă doar prin ultimele
/// cifre, care țin de procesor și de biblioteca de matematică. Rotunjite sunt egale, iar
/// apelantul alege între cele egale după poziție: ipoteza determinantă este aceeași pe orice
/// calculator.
pub fn rank_key(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let m = 10f64.powi(8 - x.abs().log10().floor() as i32);
    let y = (x * m).round() / m;
    if y.is_finite() {
        y
    } else {
        x
    }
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
    fn rank_key_ignores_rounding_noise_only() {
        // aceeași utilizare, cu ultimele cifre diferite de la un calculator la altul
        let noisy = [0.988261347731731, 0.9882613477317315, 0.9882613477317312];
        assert!(noisy.iter().all(|&u| rank_key(u) == rank_key(noisy[0])));
        assert_eq!(rank_key(1.0000000000399785), rank_key(0.9999999999483606));
        // o diferență adevărată rămâne diferență, la orice mărime
        assert!(rank_key(0.9882614) > rank_key(0.9882613));
        assert!(rank_key(1234.5678) > rank_key(1234.5677));
        assert!(rank_key(2.0e-7) > rank_key(1.9999e-7));
        assert!(rank_key(-0.5) < rank_key(-0.4999));
        // valorile fără cifre rămân cum sunt
        assert_eq!(rank_key(0.0), 0.0);
        assert_eq!(rank_key(f64::INFINITY), f64::INFINITY);
        assert!(rank_key(f64::NAN).is_nan());
        assert_eq!(rank_key(f64::MIN_POSITIVE), f64::MIN_POSITIVE);
    }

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
