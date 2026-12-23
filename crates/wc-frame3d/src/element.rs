//! Elementul de bară spațială cu 12 grade de libertate (Timoshenko), în axe locale.
//!
//! Ordinea gradelor de libertate pe nod: ux, uy, uz, rx, ry, rz; nodul i apoi nodul j.

pub type M12 = [[f64; 12]; 12];
pub type V12 = [f64; 12];

/// Proprietățile de rigiditate ale unei bare, în kN și m.
#[derive(Debug, Clone, Copy)]
pub struct Props {
    /// E [kN/m²]
    pub e: f64,
    /// G [kN/m²]
    pub g: f64,
    /// A [m²]
    pub a: f64,
    /// Iy [m⁴] – încovoiere în planul xz local (axa tare, de-a lungul lui h)
    pub iy: f64,
    /// Iz [m⁴] – încovoiere în planul xy local
    pub iz: f64,
    /// It [m⁴] – torsiune
    pub it: f64,
    /// Factorul de forfecare (5/6 la dreptunghi; 0 = fără deformație din forfecare)
    pub kappa: f64,
    /// Rigiditatea la forfecare S în planul xy [kN], în serie cu G·κ·A (0 = infinită)
    pub shear_y: f64,
}

/// Φ = 12·E·I·(1/(G·κ·A) + 1/S)/l², în planul xy și în planul xz.
pub fn shear_ratios(p: &Props, l: f64) -> (f64, f64) {
    let own = if p.kappa > 0.0 && p.g > 0.0 {
        1.0 / (p.g * p.kappa * p.a)
    } else {
        0.0
    };
    let packs = if p.shear_y > 0.0 {
        1.0 / p.shear_y
    } else {
        0.0
    };
    let phi = |i: f64, flex: f64| 12.0 * p.e * i * flex / (l * l);
    (phi(p.iz, own + packs), phi(p.iy, own))
}

/// Matricea de rigiditate locală a unui segment de lungime `l`.
pub fn local_stiffness(p: &Props, l: f64) -> M12 {
    let mut k = [[0.0; 12]; 12];
    let mut set = |i: usize, j: usize, v: f64| {
        k[i][j] = v;
        k[j][i] = v;
    };
    let ea = p.e * p.a / l;
    set(0, 0, ea);
    set(6, 6, ea);
    set(0, 6, -ea);
    let gj = p.g * p.it / l;
    set(3, 3, gj);
    set(9, 9, gj);
    set(3, 9, -gj);
    let (phi_y, phi_z) = shear_ratios(p, l);
    // planul xy: uy, rz (Iz)
    let phi = phi_y;
    let c = p.e * p.iz / ((1.0 + phi) * l * l * l);
    set(1, 1, 12.0 * c);
    set(1, 5, 6.0 * l * c);
    set(1, 7, -12.0 * c);
    set(1, 11, 6.0 * l * c);
    set(5, 5, (4.0 + phi) * l * l * c);
    set(5, 7, -6.0 * l * c);
    set(5, 11, (2.0 - phi) * l * l * c);
    set(7, 7, 12.0 * c);
    set(7, 11, -6.0 * l * c);
    set(11, 11, (4.0 + phi) * l * l * c);
    // planul xz: uz, ry (Iy)
    let phi = phi_z;
    let c = p.e * p.iy / ((1.0 + phi) * l * l * l);
    set(2, 2, 12.0 * c);
    set(2, 4, -6.0 * l * c);
    set(2, 8, -12.0 * c);
    set(2, 10, -6.0 * l * c);
    set(4, 4, (4.0 + phi) * l * l * c);
    set(4, 8, 6.0 * l * c);
    set(4, 10, (2.0 - phi) * l * l * c);
    set(8, 8, 12.0 * c);
    set(8, 10, 6.0 * l * c);
    set(10, 10, (4.0 + phi) * l * l * c);
    k
}

/// Adună rigiditatea geometrică (efectul P-Δ) a unui segment cu efortul axial `n` [kN, + întindere].
/// `phi` = [`shear_ratios`]: cu deformația din forfecare, rotirea nodului nu mai e panta barei
/// (forma de la Euler–Bernoulli ar micșora forța critică la stâlpii din piese distanțate).
pub fn add_geometric(k: &mut M12, l: f64, n: f64, phi: (f64, f64)) {
    // (translația, rotirea, semnul rotirii, Φ) în planurile xy și xz
    for (t, r, s, f) in [(1, 5, 1.0, phi.0), (2, 4, -1.0, phi.1)] {
        let c = n / (1.0 + f).powi(2);
        let (a, b, d, e) = (
            (1.2 + 2.0 * f + f * f) * c / l,
            0.1 * c,
            (2.0 / 15.0 + f / 6.0 + f * f / 12.0) * l * c,
            -(1.0 / 30.0 + f / 6.0 + f * f / 12.0) * l * c,
        );
        let mut add = |i: usize, j: usize, v: f64| {
            k[i][j] += v;
            if i != j {
                k[j][i] += v;
            }
        };
        add(t, t, a);
        add(t + 6, t + 6, a);
        add(t, t + 6, -a);
        add(t, r, s * b);
        add(t, r + 6, s * b);
        add(t + 6, r, -s * b);
        add(t + 6, r + 6, -s * b);
        add(r, r, d);
        add(r + 6, r + 6, d);
        add(r, r + 6, e);
    }
}

/// Funcțiile de formă Hermite (Euler–Bernoulli) la ξ = x/l.
fn hermite(xi: f64, l: f64) -> [f64; 4] {
    let x2 = xi * xi;
    let x3 = x2 * xi;
    [
        1.0 - 3.0 * x2 + 2.0 * x3,
        l * (xi - 2.0 * x2 + x3),
        3.0 * x2 - 2.0 * x3,
        l * (-x2 + x3),
    ]
}

/// Adună la `p` forțele nodale echivalente ale unei forțe locale `f = [fx, fy, fz]` aplicate la
/// distanța `x` de capătul i al segmentului de lungime `l`.
pub fn add_point(p: &mut V12, l: f64, x: f64, f: [f64; 3]) {
    let xi = (x / l).clamp(0.0, 1.0);
    let n = hermite(xi, l);
    p[0] += (1.0 - xi) * f[0];
    p[6] += xi * f[0];
    p[1] += n[0] * f[1];
    p[5] += n[1] * f[1];
    p[7] += n[2] * f[1];
    p[11] += n[3] * f[1];
    p[2] += n[0] * f[2];
    p[4] -= n[1] * f[2];
    p[8] += n[2] * f[2];
    p[10] -= n[3] * f[2];
}

/// Adună forțele nodale echivalente ale unei încărcări locale liniar variabile între
/// `a` și `b` (în coordonatele segmentului): q(a) = `q1`, q(b) = `q2` [kN/m, axe locale].
/// Integrare Gauss cu 3 puncte (exactă pentru polinoame de gradul 5).
pub fn add_linear(p: &mut V12, l: f64, a: f64, b: f64, q1: [f64; 3], q2: [f64; 3]) {
    if b <= a {
        return;
    }
    const G: [(f64, f64); 3] = [
        (-0.774_596_669_241_483_4, 5.0 / 9.0),
        (0.0, 8.0 / 9.0),
        (0.774_596_669_241_483_4, 5.0 / 9.0),
    ];
    let h = 0.5 * (b - a);
    for (g, w) in G {
        let t = 0.5 * (1.0 + g);
        let x = a + t * (b - a);
        let q = [
            q1[0] + t * (q2[0] - q1[0]),
            q1[1] + t * (q2[1] - q1[1]),
            q1[2] + t * (q2[2] - q1[2]),
        ];
        add_point(p, l, x, [q[0] * w * h, q[1] * w * h, q[2] * w * h]);
    }
}

/// Condensarea statică a gradelor de libertate eliberate (articulații): rândurile / coloanele
/// lor devin nule, iar rigiditatea și încărcările se redistribuie pe celelalte.
pub fn condense(k: &mut M12, p: &mut V12, released: &[usize]) {
    for &r in released {
        let krr = k[r][r];
        if krr.abs() < 1e-300 {
            continue;
        }
        let col: [f64; 12] = std::array::from_fn(|a| k[a][r]);
        let pr = p[r];
        for a in 0..12 {
            if a == r {
                continue;
            }
            let f = col[a] / krr;
            if f == 0.0 {
                continue;
            }
            for b in 0..12 {
                k[a][b] -= f * k[r][b];
            }
            p[a] -= f * pr;
        }
        for a in 0..12 {
            k[a][r] = 0.0;
            k[r][a] = 0.0;
        }
        p[r] = 0.0;
    }
}

/// Condensarea capetelor elastice: gradul de libertate `r` al elementului e legat de nod printr-un
/// arc de rigiditate `ks` (0 = eliberat, ca la articulație). Fiecare arc adaugă un grad de
/// libertate intern (capătul elementului), care se elimină static; rezultă rigiditatea și
/// încărcările echivalente pe gradele de libertate ale nodurilor (pentru `ks` = 0, rândul `r`
/// devine nul, la fel ca la `condense`).
pub fn condense_springs(k: &M12, p: &V12, springs: &[(usize, f64)]) -> (M12, V12) {
    if springs.is_empty() {
        return (*k, *p);
    }
    let n = 12 + springs.len();
    let map: [usize; 12] =
        std::array::from_fn(|a| springs.iter().position(|s| s.0 == a).map_or(a, |t| 12 + t));
    let mut am = vec![vec![0.0; n]; n];
    let mut pv = vec![0.0; n];
    for a in 0..12 {
        pv[map[a]] += p[a];
        for b in 0..12 {
            am[map[a]][map[b]] += k[a][b];
        }
    }
    for (t, &(r, ks)) in springs.iter().enumerate() {
        let i = 12 + t;
        am[r][r] += ks;
        am[i][i] += ks;
        am[r][i] -= ks;
        am[i][r] -= ks;
    }
    for i in (12..n).rev() {
        let piv = am[i][i];
        if piv.abs() < 1e-300 {
            continue;
        }
        for a in 0..i {
            let f = am[a][i] / piv;
            if f == 0.0 {
                continue;
            }
            for b in 0..i {
                am[a][b] -= f * am[i][b];
            }
            pv[a] -= f * pv[i];
        }
    }
    let mut ko = [[0.0; 12]; 12];
    for a in 0..12 {
        ko[a].copy_from_slice(&am[a][..12]);
    }
    (ko, std::array::from_fn(|a| pv[a]))
}

pub fn mul(k: &M12, u: &V12) -> V12 {
    std::array::from_fn(|i| (0..12).map(|j| k[i][j] * u[j]).sum())
}

/// Matricea de rotație (rândurile = axele locale x, y, z în coordonate globale) aplicată pe
/// blocurile de câte 3: global → local.
pub fn to_local(r: &[[f64; 3]; 3], g: &V12) -> V12 {
    let mut out = [0.0; 12];
    for blk in 0..4 {
        for i in 0..3 {
            out[blk * 3 + i] = (0..3).map(|j| r[i][j] * g[blk * 3 + j]).sum();
        }
    }
    out
}

pub fn to_global(r: &[[f64; 3]; 3], l: &V12) -> V12 {
    let mut out = [0.0; 12];
    for blk in 0..4 {
        for j in 0..3 {
            out[blk * 3 + j] = (0..3).map(|i| r[i][j] * l[blk * 3 + i]).sum();
        }
    }
    out
}

/// Kg = Tᵀ·Kl·T
pub fn stiffness_global(r: &[[f64; 3]; 3], kl: &M12) -> M12 {
    // T e bloc-diagonală cu R; (Tᵀ K T)_ab = Σ R_ia K_ij R_jb pe blocuri
    let mut tmp = [[0.0; 12]; 12]; // K·T
    for i in 0..12 {
        for bj in 0..4 {
            for c in 0..3 {
                tmp[i][bj * 3 + c] = (0..3).map(|k| kl[i][bj * 3 + k] * r[k][c]).sum();
            }
        }
    }
    let mut out = [[0.0; 12]; 12];
    for bi in 0..4 {
        for c in 0..3 {
            for j in 0..12 {
                out[bi * 3 + c][j] = (0..3).map(|k| r[k][c] * tmp[bi * 3 + k][j]).sum();
            }
        }
    }
    out
}
