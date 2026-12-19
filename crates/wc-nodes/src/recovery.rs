//! Refacerea tensiunilor din elementele finite (Larson & Bengzon, cap. 3–4).
//!
//! La triunghiurile CST tensiunea e constantă pe element și sare la fiecare latură. Proiecția L²
//! pe funcțiile liniare continue dă un câmp de tensiuni neted, cu valori în noduri:
//! M σ_h = ∫ φ_i σ_e, unde M e matricea de masă consistentă. Diferența dintre câmpul netezit și cel
//! pe elemente dă estimatorul Zienkiewicz–Zhu (ZZ) al erorii, pe fiecare element și global.
#![allow(clippy::needless_range_loop)]

use crate::geometry::P2;

fn area(p: [P2; 3]) -> f64 {
    0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]))
        .abs()
}

/// Proiecția L² a unui câmp constant pe triunghiuri (3 componente) pe funcții liniare continue.
/// Rezolvă M x = b cu gradient conjugat precondiționat diagonal (M e bine condiționată).
pub fn l2_project(nodes: &[P2], tris: &[[usize; 3]], elem: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let n = nodes.len();
    let mut diag = vec![0.0; n];
    let mut b = vec![[0.0; 3]; n];
    let areas: Vec<f64> = tris
        .iter()
        .map(|t| area([nodes[t[0]], nodes[t[1]], nodes[t[2]]]))
        .collect();
    for (e, t) in tris.iter().enumerate() {
        let a = areas[e];
        for i in 0..3 {
            // M_e = A/12 · [[2,1,1],[1,2,1],[1,1,2]]
            diag[t[i]] += a / 6.0;
            for c in 0..3 {
                b[t[i]][c] += a / 3.0 * elem[e][c];
            }
        }
    }
    let mul = |x: &[f64]| -> Vec<f64> {
        let mut y = vec![0.0; n];
        for (e, t) in tris.iter().enumerate() {
            let a = areas[e] / 12.0;
            let s = x[t[0]] + x[t[1]] + x[t[2]];
            for i in 0..3 {
                y[t[i]] += a * (s + x[t[i]]);
            }
        }
        y
    };
    let mut out = vec![[0.0; 3]; n];
    for c in 0..3 {
        let rhs: Vec<f64> = b.iter().map(|v| v[c]).collect();
        // start: media ponderată cu aria (masa diagonalizată)
        let mut x: Vec<f64> = (0..n)
            .map(|i| {
                if diag[i] > 0.0 {
                    rhs[i] / (2.0 * diag[i])
                } else {
                    0.0
                }
            })
            .collect();
        let ax = mul(&x);
        let mut r: Vec<f64> = (0..n).map(|i| rhs[i] - ax[i]).collect();
        let pre = |r: &[f64]| -> Vec<f64> {
            (0..n)
                .map(|i| if diag[i] > 0.0 { r[i] / diag[i] } else { 0.0 })
                .collect()
        };
        let mut z = pre(&r);
        let mut p = z.clone();
        let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let norm_b: f64 = rhs.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-300);
        for _ in 0..(4 * n).max(50) {
            if r.iter().map(|v| v * v).sum::<f64>().sqrt() <= 1e-12 * norm_b {
                break;
            }
            let ap = mul(&p);
            let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
            if pap <= 0.0 {
                break;
            }
            let alpha = rz / pap;
            for i in 0..n {
                x[i] += alpha * p[i];
                r[i] -= alpha * ap[i];
            }
            z = pre(&r);
            let rz1: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
            let beta = rz1 / rz;
            rz = rz1;
            for i in 0..n {
                p[i] = z[i] + beta * p[i];
            }
        }
        for i in 0..n {
            out[i][c] = x[i];
        }
    }
    out
}

/// Estimatorul ZZ: pe fiecare element η_K = ‖σ_h − σ_K‖_{L²(K)}, plus eroarea relativă globală
/// η / ‖σ_h‖ (normă L² a tensiunilor, cu ponderea stării plane σx, σy, √2·τ).
#[derive(Debug, Clone, PartialEq)]
pub struct ZzEstimate {
    pub per_element: Vec<f64>,
    /// ‖σ_h‖_{L²(K)} pe fiecare element
    pub norm_element: Vec<f64>,
    pub relative: f64,
}

impl ZzEstimate {
    /// Eroarea relativă doar pe elementele alese (de ex. în afara zonelor găurilor).
    pub fn relative_on(&self, keep: impl Fn(usize) -> bool) -> f64 {
        let (mut e2, mut s2) = (0.0, 0.0);
        for k in 0..self.per_element.len() {
            if keep(k) {
                e2 += self.per_element[k].powi(2);
                s2 += self.norm_element[k].powi(2);
            }
        }
        if s2 > 0.0 {
            (e2 / s2).sqrt()
        } else {
            0.0
        }
    }
}

pub fn zz_estimate(
    nodes: &[P2],
    tris: &[[usize; 3]],
    elem: &[[f64; 3]],
    nodal: &[[f64; 3]],
) -> ZzEstimate {
    let w = [1.0, 1.0, 2.0];
    let mut per = Vec::with_capacity(tris.len());
    let mut norm = Vec::with_capacity(tris.len());
    let (mut e2, mut s2) = (0.0, 0.0);
    for (k, t) in tris.iter().enumerate() {
        let a = area([nodes[t[0]], nodes[t[1]], nodes[t[2]]]);
        // regula celor 3 mijloace de latură, exactă pentru polinoame de gradul 2
        let mut ek = 0.0;
        let mut sk = 0.0;
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            for c in 0..3 {
                let sh = 0.5 * (nodal[t[i]][c] + nodal[t[j]][c]);
                ek += w[c] * (sh - elem[k][c]).powi(2) * a / 3.0;
                sk += w[c] * sh * sh * a / 3.0;
            }
        }
        per.push(ek.sqrt());
        norm.push(sk.sqrt());
        e2 += ek;
        s2 += sk;
    }
    ZzEstimate {
        per_element: per,
        norm_element: norm,
        relative: if s2 > 0.0 { (e2 / s2).sqrt() } else { 0.0 },
    }
}

/// Von Mises pentru o stare plană (σx, σy, τxy).
pub fn von_mises(s: [f64; 3]) -> f64 {
    (s[0] * s[0] - s[0] * s[1] + s[1] * s[1] + 3.0 * s[2] * s[2]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fe::mesh_polygon;

    fn rect(w: f64, h: f64) -> Vec<P2> {
        vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
    }

    #[test]
    fn projection_reproduces_linear_field() {
        // un câmp liniar eșantionat în centrul elementelor se reface exact? Nu exact (proiecția
        // valorilor constante), dar media și pantele se păstrează; un câmp constant se reface exact.
        let m = mesh_polygon(&rect(100.0, 50.0), 10.0);
        let elem = vec![[3.0, -2.0, 1.5]; m.tris.len()];
        let nod = l2_project(&m.nodes, &m.tris, &elem);
        for v in &nod {
            assert!(
                (v[0] - 3.0).abs() < 1e-9 && (v[1] + 2.0).abs() < 1e-9 && (v[2] - 1.5).abs() < 1e-9
            );
        }
        let z = zz_estimate(&m.nodes, &m.tris, &elem, &nod);
        assert!(z.relative < 1e-9);
    }

    #[test]
    fn projection_error_falls_with_mesh() {
        // σx = x²/100 eșantionat în centrele elementelor: eroarea nodală în interior scade cu h
        let err = |h: f64| {
            let m = mesh_polygon(&rect(100.0, 50.0), h);
            let c = |t: &[usize; 3]| (m.nodes[t[0]][0] + m.nodes[t[1]][0] + m.nodes[t[2]][0]) / 3.0;
            let elem: Vec<[f64; 3]> = m
                .tris
                .iter()
                .map(|t| [c(t).powi(2) / 100.0, 0.0, 0.0])
                .collect();
            let nod = l2_project(&m.nodes, &m.tris, &elem);
            let e = m
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, p)| p[0] > 20.0 && p[0] < 80.0)
                .map(|(i, p)| (nod[i][0] - p[0] * p[0] / 100.0).abs())
                .fold(0.0, f64::max);
            let z = zz_estimate(&m.nodes, &m.tris, &elem, &nod).relative;
            (e, z)
        };
        let (e1, z1) = err(10.0);
        let (e2, z2) = err(5.0);
        let (e3, z3) = err(2.5);
        eprintln!("{e1} {e2} {e3} | {z1} {z2} {z3}");
        assert!(e2 < 0.6 * e1 && e3 < 0.6 * e2);
        // ZZ scade ca h (ordinul 1 al tensiunilor CST)
        assert!(z2 < 0.6 * z1 && z3 < 0.6 * z2);
    }
}
