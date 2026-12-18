//! Scheletul drept ponderat: fiecare perete are panta lui, deci apa lui „urcă” cu viteza
//! orizontală cot α (la fronton α = 90°, viteza 0: peretele nu se mișcă).
//!
//! Timpul propagării = cota (z), așa că un punct al acoperișului are cota = momentul în care îl
//! atinge frontul de undă.
//!
//! Algoritmul e cel clasic (evenimente de latură și de despicare, Felkel–Obdržálek), făcut prin
//! căutare completă la fiecare pas (conturul unei case are câteva zeci de colțuri). Cazurile
//! degenerate (evenimente simultane, laturi paralele care se întâlnesc pe toată lungimea, cum e
//! coama) se evită deplasând foarte puțin colțurile și direcțiile; la sfârșit nodurile apropiate se
//! contopesc, așa că rezultatul e cel al conturului nedeplasat.

type V2 = [f64; 2];

#[derive(Clone, Copy, Debug)]
struct Line {
    /// direcția peretelui (unitară) și normala spre interior
    d: V2,
    n: V2,
    /// dreapta la momentul t: n·p = c + w·t
    c: f64,
    w: f64,
}

#[derive(Clone, Debug)]
struct Vert {
    p: V2,
    t0: f64,
    vel: V2,
    la: usize,
    lb: usize,
    node: usize,
}

impl Vert {
    fn pos(&self, t: f64) -> V2 {
        [
            self.p[0] + self.vel[0] * (t - self.t0),
            self.p[1] + self.vel[1] * (t - self.t0),
        ]
    }
}

/// Rezultatul: nodurile (x, y, z), arcele (nod, nod, apa din stânga, apa din dreapta) și, pentru
/// fiecare perete, conturul apei lui (indexuri de noduri, începând cu colțurile peretelui).
pub struct WeightedSkeleton {
    pub nodes: Vec<[f64; 3]>,
    pub arcs: Vec<(usize, usize, usize, usize)>,
    pub faces: Vec<Vec<usize>>,
}

fn dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: V2, b: V2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// Viteza vârfului dintre dreptele `a` și `b`: n_a·v = w_a, n_b·v = w_b.
fn velocity(a: &Line, b: &Line) -> Option<V2> {
    let det = a.n[0] * b.n[1] - a.n[1] * b.n[0];
    if det.abs() < 1e-14 {
        return None;
    }
    Some([
        (a.w * b.n[1] - a.n[1] * b.w) / det,
        (a.n[0] * b.w - a.w * b.n[0]) / det,
    ])
}

enum Event {
    /// latura dintre vârfurile ciclului `c`, pozițiile `i` și `i+1`
    Edge { c: usize, i: usize },
    /// vârful reflex `i` lovește latura `j`–`j+1` a aceluiași ciclu
    Split { c: usize, i: usize, j: usize },
}

/// Construiește scheletul ponderat. `pts` în sens trigonometric, fără puncte coliniare consecutive;
/// `speed[i]` = cot α al peretelui de la `pts[i]` la `pts[i+1]` (0 = fronton).
pub fn build(pts: &[V2], speed: &[f64]) -> Result<WeightedSkeleton, String> {
    let n = pts.len();
    let scale = pts
        .iter()
        .flat_map(|p| p.iter())
        .fold(0.0f64, |m, x| m.max(x.abs()))
        .max(1.0);
    // deplasare mică, deterministă, ca evenimentele să nu fie simultane
    let jit = |i: usize, k: usize| {
        let h = ((i * 7919 + k * 104_729) % 1000) as f64 / 1000.0 - 0.5;
        h * 2e-7 * scale
    };
    let q: Vec<V2> = (0..n)
        .map(|i| [pts[i][0] + jit(i, 1), pts[i][1] + jit(i, 2)])
        .collect();
    let lines: Vec<Line> = (0..n)
        .map(|i| {
            let (a, b) = (q[i], q[(i + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let nn = [-d[1], d[0]];
            let w = speed[i] * (1.0 + 1e-7 * ((i * 31) % 17) as f64);
            Line {
                d,
                n: nn,
                c: dot(nn, a),
                w,
            }
        })
        .collect();
    let mut nodes: Vec<[f64; 3]> = pts.iter().map(|p| [p[0], p[1], 0.0]).collect();
    let mut arcs: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut verts: Vec<Vert> = Vec::new();
    for (i, &qi) in q.iter().enumerate() {
        let (la, lb) = ((i + n - 1) % n, i);
        let vel = velocity(&lines[la], &lines[lb])
            .ok_or_else(|| "conturul are laturi consecutive paralele".to_string())?;
        verts.push(Vert {
            p: qi,
            t0: 0.0,
            vel,
            la,
            lb,
            node: i,
        });
    }
    let mut cycles: Vec<Vec<usize>> = vec![(0..n).collect()];
    let mut now = 0.0f64;
    let eps = 1e-9 * scale;

    let add_node = |p: V2, t: f64, nodes: &mut Vec<[f64; 3]>| -> usize {
        nodes.push([p[0], p[1], t]);
        nodes.len() - 1
    };
    let mut guard = 0;
    while !cycles.is_empty() {
        guard += 1;
        if guard > 20_000 {
            return Err(
                "scheletul acoperișului nu s-a putut calcula (prea multe evenimente)".into(),
            );
        }
        // ciclurile degenerate (sub 3 vârfuri) se închid în nodul lor
        if let Some(ci) = cycles.iter().position(|c| c.len() < 3) {
            let c = cycles.swap_remove(ci);
            if c.len() == 2 {
                let (a, b) = (&verts[c[0]], &verts[c[1]]);
                if a.node != b.node {
                    arcs.push((a.node, b.node, a.lb, a.la));
                }
            }
            continue;
        }
        // cel mai apropiat eveniment
        let mut best: Option<(f64, Event)> = None;
        let consider = |t: f64, e: Event, best: &mut Option<(f64, Event)>| {
            if best.as_ref().is_none_or(|b| t < b.0 - 1e-12) {
                *best = Some((t, e));
            }
        };
        for (ci, c) in cycles.iter().enumerate() {
            let m = c.len();
            for i in 0..m {
                let (v, u) = (&verts[c[i]], &verts[c[(i + 1) % m]]);
                let d = lines[v.lb].d;
                let (pv, pu) = (v.pos(now), u.pos(now));
                let l0 = dot(d, [pu[0] - pv[0], pu[1] - pv[1]]);
                let rate = dot(d, [u.vel[0] - v.vel[0], u.vel[1] - v.vel[1]]);
                if l0 <= eps {
                    consider(now, Event::Edge { c: ci, i }, &mut best);
                } else if rate < -1e-14 {
                    consider(now + l0 / -rate, Event::Edge { c: ci, i }, &mut best);
                }
            }
            for i in 0..m {
                let v = &verts[c[i]];
                if cross(lines[v.la].d, lines[v.lb].d) >= 0.0 {
                    continue;
                }
                for j in 0..m {
                    let (a, b) = (c[j], c[(j + 1) % m]);
                    if a == c[i] || b == c[i] {
                        continue;
                    }
                    let e = verts[a].lb;
                    if e == v.la || e == v.lb {
                        continue;
                    }
                    let ln = &lines[e];
                    let pv = v.pos(now);
                    let dist0 = dot(ln.n, pv) - ln.c - ln.w * now;
                    let rate = dot(ln.n, v.vel) - ln.w;
                    if dist0 < -eps || rate >= -1e-14 {
                        continue;
                    }
                    let t = now + dist0.max(0.0) / -rate;
                    if let Some(bst) = &best {
                        if t >= bst.0 {
                            continue;
                        }
                    }
                    let p = v.pos(t);
                    let (pa, pb) = (verts[a].pos(t), verts[b].pos(t));
                    let s = dot(ln.d, [p[0] - pa[0], p[1] - pa[1]]);
                    let len = dot(ln.d, [pb[0] - pa[0], pb[1] - pa[1]]);
                    if s < -eps || s > len + eps {
                        continue;
                    }
                    consider(t, Event::Split { c: ci, i, j }, &mut best);
                }
            }
        }
        let Some((t, ev)) = best else {
            return Err("scheletul acoperișului a rămas neterminat".into());
        };
        now = t.max(now);
        match ev {
            Event::Edge { c: ci, i } => {
                let c = cycles[ci].clone();
                let m = c.len();
                let (vi, ui) = (c[i], c[(i + 1) % m]);
                let (v, u) = (verts[vi].clone(), verts[ui].clone());
                let (pv, pu) = (v.pos(now), u.pos(now));
                let p = [(pv[0] + pu[0]) / 2.0, (pv[1] + pu[1]) / 2.0];
                let k = add_node(p, now, &mut nodes);
                arcs.push((v.node, k, v.la, v.lb));
                arcs.push((u.node, k, u.la, u.lb));
                if m == 3 {
                    let w = &verts[c[(i + 2) % m]];
                    arcs.push((w.node, k, w.la, w.lb));
                    cycles.swap_remove(ci);
                    continue;
                }
                let (la, lb) = (v.la, u.lb);
                let vel = velocity(&lines[la], &lines[lb]).unwrap_or([0.0, 0.0]);
                verts.push(Vert {
                    p,
                    t0: now,
                    vel,
                    la,
                    lb,
                    node: k,
                });
                let nv = verts.len() - 1;
                let mut nc: Vec<usize> = Vec::with_capacity(m - 1);
                for (idx, &x) in c.iter().enumerate() {
                    if idx == i {
                        nc.push(nv);
                    } else if x != ui {
                        nc.push(x);
                    }
                }
                cycles[ci] = nc;
            }
            Event::Split { c: ci, i, j } => {
                let c = cycles[ci].clone();
                let m = c.len();
                let v = verts[c[i]].clone();
                let e = verts[c[j]].lb;
                let p = v.pos(now);
                let k = add_node(p, now, &mut nodes);
                arcs.push((v.node, k, v.la, v.lb));
                let mk = |la: usize, lb: usize, verts: &mut Vec<Vert>| -> usize {
                    let vel = velocity(&lines[la], &lines[lb]).unwrap_or([0.0, 0.0]);
                    verts.push(Vert {
                        p,
                        t0: now,
                        vel,
                        la,
                        lb,
                        node: k,
                    });
                    verts.len() - 1
                };
                let v1 = mk(v.la, e, &mut verts);
                let v2 = mk(e, v.lb, &mut verts);
                // ciclul 1: v1, apoi de la capătul de sus al laturii lovite până înainte de v
                let mut c1 = vec![v1];
                let mut x = (j + 1) % m;
                while x != i {
                    c1.push(c[x]);
                    x = (x + 1) % m;
                }
                // ciclul 2: v2, apoi de după v până la capătul de jos al laturii lovite
                let mut c2 = vec![v2];
                let mut x = (i + 1) % m;
                loop {
                    c2.push(c[x]);
                    if x == j {
                        break;
                    }
                    x = (x + 1) % m;
                }
                cycles.swap_remove(ci);
                cycles.push(c1);
                cycles.push(c2);
            }
        }
    }

    // contopirea nodurilor apropiate (deplasarea inițială și evenimentele simultane)
    let tol = 1e-5 * scale;
    let mut rep: Vec<usize> = (0..nodes.len()).collect();
    fn find(rep: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while rep[r] != r {
            r = rep[r];
        }
        let mut x = i;
        while rep[x] != r {
            let nx = rep[x];
            rep[x] = r;
            x = nx;
        }
        r
    }
    for a in 0..nodes.len() {
        for b in (a + 1)..nodes.len() {
            let (p, q) = (nodes[a], nodes[b]);
            if (p[0] - q[0]).abs() < tol && (p[1] - q[1]).abs() < tol && (p[2] - q[2]).abs() < tol {
                let (ra, rb) = (find(&mut rep, a), find(&mut rep, b));
                if ra != rb {
                    // colțurile conturului rămân reprezentanți
                    if ra < rb {
                        rep[rb] = ra;
                    } else {
                        rep[ra] = rb;
                    }
                }
            }
        }
    }
    let mut map = vec![usize::MAX; nodes.len()];
    let mut out_nodes: Vec<[f64; 3]> = Vec::new();
    for i in 0..nodes.len() {
        let r = find(&mut rep, i);
        if map[r] == usize::MAX {
            map[r] = out_nodes.len();
            out_nodes.push(nodes[r]);
        }
        map[i] = map[r];
    }
    let mut out_arcs: Vec<(usize, usize, usize, usize)> = Vec::new();
    for &(a, b, l, r) in &arcs {
        let (a, b) = (map[a], map[b]);
        if a == b || l == r {
            continue;
        }
        let same = |x: &(usize, usize, usize, usize)| {
            ((x.0 == a && x.1 == b) || (x.0 == b && x.1 == a))
                && ((x.2 == l && x.3 == r) || (x.2 == r && x.3 == l))
        };
        if !out_arcs.iter().any(same) {
            out_arcs.push((a, b, l, r));
        }
    }

    // apa fiecărui perete: drumul de la colțul de sfârșit al peretelui înapoi la cel de început,
    // pe arcele care o mărginesc
    let mut faces = Vec::new();
    for w in 0..n {
        let (s, e) = (w, (w + 1) % n);
        let adj: Vec<(usize, usize)> = out_arcs
            .iter()
            .filter(|x| x.2 == w || x.3 == w)
            .map(|x| (x.0, x.1))
            .collect();
        let mut path = vec![e];
        let mut used = vec![false; adj.len()];
        if !walk(e, s, &adj, &mut used, &mut path) {
            return Err(format!(
                "apa peretelui {} nu s-a putut închide (contur prea complicat)",
                w + 1
            ));
        }
        let mut poly = vec![s];
        poly.extend(path.iter().take(path.len() - 1));
        faces.push(poly);
    }
    Ok(WeightedSkeleton {
        nodes: out_nodes,
        arcs: out_arcs,
        faces,
    })
}

/// Caută un drum simplu de la `at` la `goal` pe arcele `adj`.
fn walk(
    at: usize,
    goal: usize,
    adj: &[(usize, usize)],
    used: &mut [bool],
    path: &mut Vec<usize>,
) -> bool {
    if at == goal && path.len() > 1 {
        return true;
    }
    for k in 0..adj.len() {
        if used[k] {
            continue;
        }
        let nxt = if adj[k].0 == at {
            adj[k].1
        } else if adj[k].1 == at {
            adj[k].0
        } else {
            continue;
        };
        if nxt != goal && path.contains(&nxt) {
            continue;
        }
        used[k] = true;
        path.push(nxt);
        if walk(nxt, goal, adj, used, path) {
            return true;
        }
        path.pop();
        used[k] = false;
    }
    false
}
