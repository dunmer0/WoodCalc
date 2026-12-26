//! Presiunea pe teren sub o talpă dreptunghiulară rigidă, cu distribuție liniară și fără
//! întinderi (terenul nu ține talpa).

use serde::{Deserialize, Serialize};

/// Presiunea maximă [kPa] și partea de talpă care apasă (0…1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub p_max: f64,
    pub active: f64,
}

/// Talpa B × L (B pe x), forța N [kN] cu excentricitățile e_x, e_y [m].
pub fn contact(b: f64, l: f64, n: f64, e_x: f64, e_y: f64) -> Contact {
    if n <= 0.0 || b <= 0.0 || l <= 0.0 {
        return Contact {
            p_max: 0.0,
            active: 0.0,
        };
    }
    let (ex, ey) = (e_x.abs(), e_y.abs());
    let p0 = n / (b * l);
    // rezultanta în sâmburele central: toată talpa apasă
    if 6.0 * ex / b + 6.0 * ey / l <= 1.0 {
        return Contact {
            p_max: p0 * (1.0 + 6.0 * ex / b + 6.0 * ey / l),
            active: 1.0,
        };
    }
    // excentricitate pe o singură direcție: zona activă e un dreptunghi de 3·(latura/2 − e)
    let one_way = |side: f64, other: f64, e: f64| {
        let c = 3.0 * (side / 2.0 - e);
        if c <= 0.0 {
            Contact {
                p_max: f64::INFINITY,
                active: 0.0,
            }
        } else {
            Contact {
                p_max: 2.0 * n / (c * other),
                active: c / side,
            }
        }
    };
    if ey <= 1e-9 * l {
        return one_way(b, l, ex);
    }
    if ex <= 1e-9 * b {
        return one_way(l, b, ey);
    }
    if ex >= b / 2.0 || ey >= l / 2.0 {
        return Contact {
            p_max: f64::INFINITY,
            active: 0.0,
        };
    }
    biaxial(b, l, n, ex, ey)
}

/// Două excentricități, rezultanta în afara sâmburelui: planul p = a + b·x + c·y tăiat la zero,
/// găsit numeric (Newton pe o rețea de celule; în interiorul fiecărei celule planul e exact).
fn biaxial(b: f64, l: f64, n: f64, ex: f64, ey: f64) -> Contact {
    const G: usize = 60;
    let (dx, dy) = (b / G as f64, l / G as f64);
    let da = dx * dy;
    let p0 = n / (b * l);
    // pornire: planul fără tăiere
    let mut q = [p0, 12.0 * p0 * ex / (b * b), 12.0 * p0 * ey / (l * l)];
    let target = [n, n * ex, n * ey];
    let mut active = 1.0;
    for _ in 0..60 {
        let mut f = [0.0; 3];
        let mut j = [[0.0; 3]; 3];
        let mut on = 0usize;
        for i in 0..G {
            let x = -b / 2.0 + (i as f64 + 0.5) * dx;
            for k in 0..G {
                let y = -l / 2.0 + (k as f64 + 0.5) * dy;
                let p = q[0] + q[1] * x + q[2] * y;
                if p <= 0.0 {
                    continue;
                }
                on += 1;
                let w = [1.0, x, y];
                for r in 0..3 {
                    f[r] += p * w[r] * da;
                    for c in 0..3 {
                        j[r][c] += w[r] * w[c] * da;
                    }
                }
            }
        }
        active = on as f64 / (G * G) as f64;
        let res = [f[0] - target[0], f[1] - target[1], f[2] - target[2]];
        let Some(d) = solve3(j, res) else { break };
        for r in 0..3 {
            q[r] -= d[r];
        }
        if d[0].abs() <= 1e-10 * p0 && d[1].abs() * b <= 1e-10 * p0 && d[2].abs() * l <= 1e-10 * p0
        {
            break;
        }
    }
    Contact {
        p_max: q[0] + q[1] * b / 2.0 + q[2] * l / 2.0,
        active,
    }
}

/// Sistem 3 × 3 prin eliminare cu pivot; `None` dacă e singular.
fn solve3(mut a: [[f64; 3]; 3], mut r: [f64; 3]) -> Option<[f64; 3]> {
    for c in 0..3 {
        let p = (c..3).max_by(|&i, &k| a[i][c].abs().total_cmp(&a[k][c].abs()))?;
        if a[p][c].abs() < 1e-300 {
            return None;
        }
        a.swap(c, p);
        r.swap(c, p);
        for i in c + 1..3 {
            let m = a[i][c] / a[c][c];
            for k in c..3 {
                a[i][k] -= m * a[c][k];
            }
            r[i] -= m * r[c];
        }
    }
    let mut x = [0.0; 3];
    for i in (0..3).rev() {
        let s: f64 = (i + 1..3).map(|k| a[i][k] * x[k]).sum();
        x[i] = (r[i] - s) / a[i][i];
    }
    Some(x)
}
