//! Matrice simetrică stocată pe profil (skyline) și factorizarea ei L·D·Lᵀ.
//!
//! Se stochează, pe fiecare rând `i`, coeficienții din triunghiul inferior de la prima coloană
//! nenulă `first[i]` până la diagonală. Cu o numerotare a nodurilor cu lățime de bandă mică
//! (Cuthill–McKee invers) costul e O(n·b²), nu O(n³).

/// Rezultatul unui pivot nul la factorizare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PivotAction {
    /// Gradul de libertate se blochează automat (rotațiile unui nod articulat pe toate barele)
    Restrain,
    /// Mecanism: structura nu e stabilă pe acest grad de libertate
    Fail,
}

pub struct Skyline {
    n: usize,
    first: Vec<usize>,
    /// începutul rândului `i` în `data` (coeficientul de pe coloana `first[i]`)
    start: Vec<usize>,
    data: Vec<f64>,
    /// gradele de libertate blocate automat (pivot nul acceptat)
    pub restrained: Vec<bool>,
    factored: bool,
}

impl Skyline {
    /// `first[i]` ≤ i: prima coloană nenulă de pe rândul i.
    pub fn new(first: Vec<usize>) -> Self {
        let n = first.len();
        let mut start = Vec::with_capacity(n + 1);
        let mut s = 0;
        for (i, &f) in first.iter().enumerate() {
            debug_assert!(f <= i);
            start.push(s);
            s += i - f + 1;
        }
        start.push(s);
        Self {
            n,
            first,
            start,
            data: vec![0.0; s],
            restrained: vec![false; n],
            factored: false,
        }
    }

    pub fn size(&self) -> usize {
        self.n
    }

    #[inline]
    fn idx(&self, i: usize, j: usize) -> usize {
        self.start[i] + (j - self.first[i])
    }

    /// Adună `v` la coeficientul (i, j) (simetric: se folosește triunghiul inferior).
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        let (i, j) = if i >= j { (i, j) } else { (j, i) };
        assert!(j >= self.first[i], "coeficient în afara profilului");
        let k = self.idx(i, j);
        self.data[k] += v;
    }

    pub fn diag(&self, i: usize) -> f64 {
        self.data[self.idx(i, i)]
    }

    /// Factorizarea L·D·Lᵀ pe loc. La un pivot ≈ 0 pe rândul i, `on_zero(i, z)` primește modul
    /// liber z (K·z = 0 pe primele i+1 grade de libertate, z[i] = 1) și decide ce se face.
    /// Întoarce indicele gradului de libertate la care a apărut un mecanism.
    pub fn factor(&mut self, on_zero: &dyn Fn(usize, &[f64]) -> PivotAction) -> Result<(), usize> {
        let n = self.n;
        let orig_diag: Vec<f64> = (0..n).map(|i| self.diag(i)).collect();
        let scale = orig_diag
            .iter()
            .fold(0.0_f64, |a, &b| a.max(b.abs()))
            .max(1e-300);
        let mut t = vec![0.0; n];
        for i in 0..n {
            let fi = self.first[i];
            // coeficienții l_ij, j < i
            for j in fi..i {
                if self.restrained[j] {
                    let k = self.idx(i, j);
                    self.data[k] = 0.0;
                    t[j] = 0.0;
                    continue;
                }
                let fj = self.first[j];
                let k0 = fi.max(fj);
                let mut s = self.data[self.idx(i, j)];
                let rj = self.start[j] - fj;
                for k in k0..j {
                    s -= t[k] * self.data[rj + k];
                }
                // t[j] = l_ij·d_j (= valoarea redusă), l_ij = t[j]/d_j
                t[j] = s;
                let dj = self.data[self.idx(j, j)];
                let kij = self.idx(i, j);
                self.data[kij] = s / dj;
            }
            let mut d = self.data[self.idx(i, i)];
            for j in fi..i {
                d -= t[j] * self.data[self.start[i] + (j - fi)];
            }
            let tol = 1e-9 * orig_diag[i].abs().max(1e-12 * scale);
            if d.partial_cmp(&tol) != Some(std::cmp::Ordering::Greater) {
                // modul liber: Lᵀ·z = e_i
                let mut z = vec![0.0; i + 1];
                z[i] = 1.0;
                for r in (0..=i).rev() {
                    let zr = z[r];
                    if zr == 0.0 || self.restrained[r] {
                        continue;
                    }
                    let fr = self.first[r];
                    for j in fr..r {
                        let l = if r == i {
                            self.data[self.start[i] + (j - fi)]
                        } else {
                            self.data[self.start[r] + (j - fr)]
                        };
                        z[j] -= l * zr;
                    }
                }
                match on_zero(i, &z) {
                    PivotAction::Restrain if d.abs() <= tol => {
                        self.restrained[i] = true;
                        for j in fi..i {
                            let k = self.idx(i, j);
                            self.data[k] = 0.0;
                        }
                        d = 1.0;
                    }
                    _ => return Err(i),
                }
            }
            let kii = self.idx(i, i);
            self.data[kii] = d;
            for j in fi..i {
                t[j] = 0.0;
            }
        }
        self.factored = true;
        Ok(())
    }

    /// Factorizarea unei matrice care poate fi nedefinită (rigiditatea de ordinul 2), cu gradele de
    /// libertate `fixed` blocate. Întoarce numărul pivoților negativi: 0 = echilibru stabil.
    pub fn factor_indefinite(&mut self, fixed: &[bool]) -> usize {
        let n = self.n;
        let mut t = vec![0.0; n];
        let mut negative = 0;
        for i in 0..n {
            let fi = self.first[i];
            let si = self.start[i];
            if fixed[i] {
                self.restrained[i] = true;
                self.data[si..si + (i - fi)].fill(0.0);
                self.data[si + (i - fi)] = 1.0;
                continue;
            }
            let d0 = self.data[si + (i - fi)];
            for j in fi..i {
                if fixed[j] {
                    self.data[si + (j - fi)] = 0.0;
                    t[j] = 0.0;
                    continue;
                }
                let fj = self.first[j];
                let k0 = fi.max(fj);
                let sj = self.start[j];
                let s: f64 = t[k0..j]
                    .iter()
                    .zip(&self.data[sj + (k0 - fj)..sj + (j - fj)])
                    .map(|(a, b)| a * b)
                    .sum();
                t[j] = self.data[si + (j - fi)] - s;
            }
            let mut d = d0;
            for j in fi..i {
                let l = t[j] / self.data[self.start[j] + (j - self.first[j])];
                self.data[si + (j - fi)] = l;
                d -= t[j] * l;
            }
            if d <= 1e-12 * d0.abs() {
                negative += 1;
                d = d.min(-1e-12 * d0.abs().max(1e-12));
            }
            self.data[si + (i - fi)] = d;
        }
        self.factored = true;
        negative
    }

    /// Rezolvă K·x = b după `factor`.
    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        assert!(self.factored);
        let n = self.n;
        let mut x: Vec<f64> = b.to_vec();
        for i in 0..n {
            if self.restrained[i] {
                x[i] = 0.0;
            }
        }
        // L·y = b
        for i in 0..n {
            let fi = self.first[i];
            let mut s = x[i];
            for j in fi..i {
                s -= self.data[self.start[i] + (j - fi)] * x[j];
            }
            x[i] = if self.restrained[i] { 0.0 } else { s };
        }
        // D·z = y
        for i in 0..n {
            x[i] /= self.data[self.idx(i, i)];
        }
        // Lᵀ·x = z
        for i in (0..n).rev() {
            if self.restrained[i] {
                x[i] = 0.0;
                continue;
            }
            let fi = self.first[i];
            let xi = x[i];
            for j in fi..i {
                x[j] -= self.data[self.start[i] + (j - fi)] * xi;
            }
        }
        for i in 0..n {
            if self.restrained[i] {
                x[i] = 0.0;
            }
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_spd_system() {
        // [4 1 0; 1 3 1; 0 1 2] x = [1 2 3]
        let mut k = Skyline::new(vec![0, 0, 1]);
        k.add(0, 0, 4.0);
        k.add(1, 0, 1.0);
        k.add(1, 1, 3.0);
        k.add(2, 1, 1.0);
        k.add(2, 2, 2.0);
        k.factor(&|_, _| PivotAction::Fail).unwrap();
        let x = k.solve(&[1.0, 2.0, 3.0]);
        let r = [
            4.0 * x[0] + x[1] - 1.0,
            x[0] + 3.0 * x[1] + x[2] - 2.0,
            x[1] + 2.0 * x[2] - 3.0,
        ];
        assert!(r.iter().all(|v| v.abs() < 1e-12), "{r:?}");
    }

    #[test]
    fn restrains_zero_pivot() {
        let mut k = Skyline::new(vec![0, 1]);
        k.add(0, 0, 2.0);
        k.factor(&|_, _| PivotAction::Restrain).unwrap();
        let x = k.solve(&[4.0, 1.0]);
        assert!((x[0] - 2.0).abs() < 1e-12 && x[1] == 0.0);
    }
}
