//! Modelul de cadru plan și rezolvarea lui.
//!
//! Convenții:
//! - axa globală x spre dreapta, z în sus; rotații pozitive în sens trigonometric
//! - axa locală a barei: x de la nodul `i` la nodul `j`, z rotit cu +90° față de x
//! - eforturi în secțiune: N pozitiv = întindere, M pozitiv = fibra de jos (locală) întinsă,
//!   V pozitiv când pe fața din stânga acționează în sensul z local

use wc_common::units::{kn, knm, m, Force, Moment};

use crate::linalg::solve_dense;

mod types;
pub use types::*;
#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// Implementare (SI: N, m, Pa)

fn newtons(v: f64) -> Force {
    kn(v / 1000.0)
}
fn newton_meters(v: f64) -> Moment {
    knm(v / 1000.0)
}

struct Geo {
    xi: f64,
    zi: f64,
    len: f64,
    c: f64,
    s: f64,
}

/// Încărcare locală distribuită pe un segment: (px1, pz1, px2, pz2) [N/m], z local în sus.
type SegLoad = [f64; 4];

struct Segment {
    member: usize,
    x0: f64,
    x1: f64,
    n0: usize,
    n1: usize,
    hinge0: bool,
    hinge1: bool,
    load: SegLoad,
}

fn local_components(dir: LoadDirection, q: f64, c: f64, s: f64) -> (f64, f64) {
    // q > 0 = în jos (gravitație) sau spre −z local (perpendicular)
    match dir {
        LoadDirection::GravityLength => (-q * s, -q * c),
        LoadDirection::GravityProjected => {
            let ql = q * c.abs();
            (-ql * s, -ql * c)
        }
        LoadDirection::Perpendicular => (0.0, -q),
        LoadDirection::Horizontal => (q * c, -q * s),
    }
}

/// Matricea de rigiditate locală (6×6) a unei bare Timoshenko și vectorul
/// forțelor de încastrare perfectă.
#[allow(clippy::too_many_arguments)]
fn element(
    e: f64,
    g: f64,
    a: f64,
    iy: f64,
    kappa: f64,
    l: f64,
    load: &SegLoad,
) -> ([[f64; 6]; 6], [f64; 6]) {
    let phi = if kappa > 0.0 && g.is_finite() && g > 0.0 {
        12.0 * e * iy / (kappa * g * a * l * l)
    } else {
        0.0
    };
    let ea = e * a / l;
    let b = e * iy / (l * l * l * (1.0 + phi));
    let mut k = [[0.0; 6]; 6];
    k[0][0] = ea;
    k[0][3] = -ea;
    k[3][0] = -ea;
    k[3][3] = ea;
    let kb = [
        [12.0, 6.0 * l, -12.0, 6.0 * l],
        [6.0 * l, (4.0 + phi) * l * l, -6.0 * l, (2.0 - phi) * l * l],
        [-12.0, -6.0 * l, 12.0, -6.0 * l],
        [6.0 * l, (2.0 - phi) * l * l, -6.0 * l, (4.0 + phi) * l * l],
    ];
    let idx = [1, 2, 4, 5];
    for (r, &ri) in idx.iter().enumerate() {
        for (c, &ci) in idx.iter().enumerate() {
            k[ri][ci] = b * kb[r][c];
        }
    }
    // Forțe de încastrare perfectă (reacțiunile barei încastrate la încărcare)
    let [px1, pz1, px2, pz2] = *load;
    let mut f = [0.0; 6];
    f[0] = -l * (2.0 * px1 + px2) / 6.0;
    f[3] = -l * (px1 + 2.0 * px2) / 6.0;
    let (qu, qt) = (pz1, pz2 - pz1); // uniformă + triunghiulară crescătoare spre j
    f[1] = -qu * l / 2.0 - 3.0 * qt * l / 20.0;
    f[4] = -qu * l / 2.0 - 7.0 * qt * l / 20.0;
    f[2] = -qu * l * l / 12.0 - qt * l * l / 30.0;
    f[5] = qu * l * l / 12.0 + qt * l * l / 20.0;

    (k, f)
}

/// Elementul cu articulații la capete, prin condensare statică a rotațiilor eliberate.
#[allow(clippy::too_many_arguments)]
fn element_condensed(
    e: f64,
    g: f64,
    a: f64,
    iy: f64,
    kappa: f64,
    l: f64,
    load: &SegLoad,
    h0: bool,
    h1: bool,
) -> ([[f64; 6]; 6], [f64; 6]) {
    let (mut k, mut f) = element(e, g, a, iy, kappa, l, load);
    for (released, r) in [(h0, 2usize), (h1, 5usize)] {
        if !released || k[r][r].abs() == 0.0 {
            continue;
        }
        let krr = k[r][r];
        let col: Vec<f64> = (0..6).map(|x| k[x][r]).collect();
        let row: Vec<f64> = (0..6).map(|x| k[r][x]).collect();
        let fr = f[r];
        for a_ in 0..6 {
            for b_ in 0..6 {
                k[a_][b_] -= col[a_] * row[b_] / krr;
            }
            f[a_] -= col[a_] * fr / krr;
        }
        for x in 0..6 {
            k[r][x] = 0.0;
            k[x][r] = 0.0;
        }
        f[r] = 0.0;
    }
    (k, f)
}

fn transform(c: f64, s: f64) -> [[f64; 6]; 6] {
    let mut t = [[0.0; 6]; 6];
    for o in [0usize, 3] {
        t[o][o] = c;
        t[o][o + 1] = s;
        t[o + 1][o] = -s;
        t[o + 1][o + 1] = c;
        t[o + 2][o + 2] = 1.0;
    }
    t
}

fn mat_vec(a: &[[f64; 6]; 6], v: &[f64; 6]) -> [f64; 6] {
    let mut r = [0.0; 6];
    for i in 0..6 {
        r[i] = (0..6).map(|j| a[i][j] * v[j]).sum();
    }
    r
}

fn mat_t_vec(a: &[[f64; 6]; 6], v: &[f64; 6]) -> [f64; 6] {
    let mut r = [0.0; 6];
    for i in 0..6 {
        r[i] = (0..6).map(|j| a[j][i] * v[j]).sum();
    }
    r
}

/// Rezolvă cadrul pentru un caz de încărcare.
pub fn solve(frame: &Frame, lc: &LoadCase) -> Result<FrameResult, StaticsError> {
    let nn = frame.nodes.len();
    let mut geo = Vec::with_capacity(frame.members.len());
    for (mi, mb) in frame.members.iter().enumerate() {
        if mb.i >= nn || mb.j >= nn {
            return Err(StaticsError::BadNode { member: mi });
        }
        let (a, b) = (frame.nodes[mb.i], frame.nodes[mb.j]);
        let (dx, dz) = ((b.x - a.x).value, (b.z - a.z).value);
        let len = (dx * dx + dz * dz).sqrt();
        if len < 1e-9 {
            return Err(StaticsError::ZeroLength { member: mi });
        }
        geo.push(Geo {
            xi: a.x.value,
            zi: a.z.value,
            len,
            c: dx / len,
            s: dz / len,
        });
    }

    // Puncte de divizare pe fiecare bară
    let nseg = frame.segments.max(1);
    let mut cuts: Vec<Vec<f64>> = geo
        .iter()
        .map(|g| (0..=nseg).map(|k| g.len * k as f64 / nseg as f64).collect())
        .collect();
    for (mi, mb) in frame.members.iter().enumerate() {
        for &h in &mb.hinges {
            if h <= 1e-9 || h >= geo[mi].len - 1e-9 {
                return Err(StaticsError::HingeOutsideMember { member: mi });
            }
            cuts[mi].push(h);
        }
    }
    for (li, (mi, ld)) in lc.member_loads.iter().enumerate() {
        let g = geo.get(*mi).ok_or(StaticsError::BadMember { load: li })?;
        let mut add = |x: f64| -> Result<(), StaticsError> {
            if x < -1e-9 || x > g.len + 1e-9 {
                return Err(StaticsError::LoadOutsideMember { member: *mi });
            }
            cuts[*mi].push(x.clamp(0.0, g.len));
            Ok(())
        };
        match ld {
            MemberLoad::Distributed { a, b, .. } => {
                add(a.value)?;
                add(b.map(|b| b.value).unwrap_or(g.len))?;
            }
            MemberLoad::Point { at, .. } => add(at.value)?,
        }
    }
    for c in cuts.iter_mut() {
        c.sort_by(f64::total_cmp);
        c.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    }

    // Noduri: originale + interne
    let mut coords: Vec<(f64, f64)> = frame.nodes.iter().map(|n| (n.x.value, n.z.value)).collect();
    let mut segs: Vec<Segment> = Vec::new();
    for (mi, (mb, g)) in frame.members.iter().zip(&geo).enumerate() {
        let c = &cuts[mi];
        let mut prev = mb.i;
        for k in 1..c.len() {
            let next = if k == c.len() - 1 {
                mb.j
            } else {
                coords.push((g.xi + g.c * c[k], g.zi + g.s * c[k]));
                coords.len() - 1
            };
            segs.push(Segment {
                member: mi,
                x0: c[k - 1],
                x1: c[k],
                n0: prev,
                n1: next,
                hinge0: k == 1 && mb.hinge_i,
                hinge1: (k == c.len() - 1 && mb.hinge_j)
                    || mb.hinges.iter().any(|&h| (h - c[k]).abs() < 1e-9),
                load: [0.0; 4],
            });
            prev = next;
        }
    }

    // Încărcări distribuite pe segmente; forțe concentrate în noduri
    let ndof = coords.len() * 3;
    let mut fglob = vec![0.0; ndof];
    for (mi, ld) in &lc.member_loads {
        let g = &geo[*mi];
        match *ld {
            MemberLoad::Distributed {
                q_start,
                q_end,
                a,
                b,
                direction,
            } => {
                let (a, b) = (a.value, b.map(|b| b.value).unwrap_or(g.len));
                if b - a < 1e-12 {
                    continue;
                }
                let q_at =
                    |x: f64| q_start.value + (q_end.value - q_start.value) * (x - a) / (b - a);
                for sg in segs
                    .iter_mut()
                    .filter(|s| s.member == *mi && s.x0 >= a - 1e-9 && s.x1 <= b + 1e-9)
                {
                    let (px1, pz1) = local_components(direction, q_at(sg.x0), g.c, g.s);
                    let (px2, pz2) = local_components(direction, q_at(sg.x1), g.c, g.s);
                    sg.load[0] += px1;
                    sg.load[1] += pz1;
                    sg.load[2] += px2;
                    sg.load[3] += pz2;
                }
            }
            MemberLoad::Point {
                force,
                at,
                direction,
            } => {
                let x = at.value.clamp(0.0, g.len);
                let node = segs
                    .iter()
                    .filter(|s| s.member == *mi)
                    .find_map(|s| {
                        if (s.x0 - x).abs() < 1e-9 {
                            Some(s.n0)
                        } else if (s.x1 - x).abs() < 1e-9 {
                            Some(s.n1)
                        } else {
                            None
                        }
                    })
                    .expect("punctul de aplicare este nod de segment");
                // o forță concentrată nu se măsoară pe lungime: „pe proiecție” nu o micșorează
                let direction = match direction {
                    LoadDirection::GravityProjected => LoadDirection::GravityLength,
                    d => d,
                };
                let (pl, pz) = local_components(direction, force.value, g.c, g.s);
                // local → global
                fglob[node * 3] += pl * g.c - pz * g.s;
                fglob[node * 3 + 1] += pl * g.s + pz * g.c;
            }
        }
    }
    for nl in &lc.nodal_loads {
        if nl.node < nn {
            fglob[nl.node * 3] += nl.fx.value;
            fglob[nl.node * 3 + 1] += nl.fz.value;
            fglob[nl.node * 3 + 2] += nl.my.value;
        }
    }

    // Asamblare
    let mut kg = vec![vec![0.0; ndof]; ndof];
    let mut seg_data = Vec::with_capacity(segs.len());
    for sg in &segs {
        let mb = &frame.members[sg.member];
        let g = &geo[sg.member];
        let l = sg.x1 - sg.x0;
        let (kl, fl) = element_condensed(
            mb.e.value,
            mb.g.value,
            mb.area.value,
            mb.inertia.value,
            mb.shear_factor,
            l,
            &sg.load,
            sg.hinge0,
            sg.hinge1,
        );
        let t = transform(g.c, g.s);
        // K_g = Tᵀ K T
        let mut kt = [[0.0; 6]; 6];
        for i in 0..6 {
            for j in 0..6 {
                kt[i][j] = (0..6).map(|q| kl[i][q] * t[q][j]).sum();
            }
        }
        let mut kgl = [[0.0; 6]; 6];
        for i in 0..6 {
            for j in 0..6 {
                kgl[i][j] = (0..6).map(|q| t[q][i] * kt[q][j]).sum();
            }
        }
        let fgl = mat_t_vec(&t, &fl);
        let dofs = [
            sg.n0 * 3,
            sg.n0 * 3 + 1,
            sg.n0 * 3 + 2,
            sg.n1 * 3,
            sg.n1 * 3 + 1,
            sg.n1 * 3 + 2,
        ];
        for i in 0..6 {
            fglob[dofs[i]] -= fgl[i];
            for j in 0..6 {
                kg[dofs[i]][dofs[j]] += kgl[i][j];
            }
        }
        seg_data.push((kl, fl, t, dofs));
    }

    // Condiții de rezemare; rotațiile fără rigiditate (toate barele articulate) se blochează
    let mut fixed = vec![false; ndof];
    for sp in &frame.supports {
        if sp.node < nn {
            fixed[sp.node * 3] |= sp.ux;
            fixed[sp.node * 3 + 1] |= sp.uz;
            fixed[sp.node * 3 + 2] |= sp.ry;
        }
    }
    let diag_scale = (0..ndof)
        .map(|d| kg[d][d].abs())
        .fold(0.0, f64::max)
        .max(1.0);
    let mut free_rot_zero = vec![false; ndof];
    for n in 0..coords.len() {
        let d = n * 3 + 2;
        if !fixed[d] && kg[d][d].abs() < diag_scale * 1e-14 {
            free_rot_zero[d] = true;
        }
    }
    let free: Vec<usize> = (0..ndof)
        .filter(|&d| !fixed[d] && !free_rot_zero[d])
        .collect();
    let mut a: Vec<Vec<f64>> = free
        .iter()
        .map(|&r| free.iter().map(|&c| kg[r][c]).collect())
        .collect();
    let mut b: Vec<f64> = free.iter().map(|&r| fglob[r]).collect();
    let x = solve_dense(&mut a, &mut b).ok_or(StaticsError::Unstable)?;
    let mut u = vec![0.0; ndof];
    for (k, &d) in free.iter().enumerate() {
        u[d] = x[k];
    }

    // Reacțiuni: R = K u − F la gradele blocate
    let mut reactions = Vec::new();
    for sp in &frame.supports {
        if sp.node >= nn {
            continue;
        }
        let r = |d: usize| -> f64 { (0..ndof).map(|c| kg[d][c] * u[c]).sum::<f64>() - fglob[d] };
        let base = sp.node * 3;
        reactions.push(Reaction {
            node: sp.node,
            fx: newtons(if sp.ux { r(base) } else { 0.0 }),
            fz: newtons(if sp.uz { r(base + 1) } else { 0.0 }),
            my: newton_meters(if sp.ry { r(base + 2) } else { 0.0 }),
        });
    }

    // Eforturi în stații
    let mut members: Vec<MemberResult> = geo
        .iter()
        .map(|g| MemberResult {
            length: m(g.len),
            stations: Vec::new(),
        })
        .collect();
    for (sg, (kl, fl, t, dofs)) in segs.iter().zip(&seg_data) {
        let ug: [f64; 6] = std::array::from_fn(|k| u[dofs[k]]);
        let ul = mat_vec(t, &ug);
        let ku = mat_vec(kl, &ul);
        let fe: [f64; 6] = std::array::from_fn(|k| ku[k] + fl[k]);
        let mk = |x: f64, n: f64, v: f64, mo: f64, ux: f64, wz: f64| Station {
            x: m(x),
            n: newtons(n),
            v: newtons(v),
            m: newton_meters(mo),
            w: m(wz),
            u: m(ux),
        };
        let st = &mut members[sg.member].stations;
        st.push(mk(sg.x0, -fe[0], fe[1], -fe[2], ul[0], ul[1]));
        st.push(mk(sg.x1, fe[3], -fe[4], fe[5], ul[3], ul[4]));
    }
    Ok(FrameResult { members, reactions })
}
