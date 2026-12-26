//! Zăpada pe structură: aglomerările din dolii și de lângă obstacole (CR 1-1-3).

use crate::structure3d::{Cell, Structure3dInput, SurfaceLoad, Tributary};
use wc_actions::{Action, ActionKind};
use wc_common::geom::{dot, dot3, norm3, scale3, seg_dist, sub3, V3};
use wc_loads::snow::{mu1, mu2, snow_drift, SnowDrift, SnowObstacle, SnowSite};

use super::*;

/// O dolie: muchia comună a două fețe care coboară amândouă spre ea.
pub(super) struct Valley {
    a: P,
    b: P,
    groups: [usize; 2],
    /// μ2 pentru media pantelor
    mu2: f64,
}

fn valleys(fs: &[Face], inp: &Structure3dInput) -> Vec<Valley> {
    let mut out = Vec::new();
    // muchiile în plan, cu cotele capetelor și normala exterioară
    let edges = |f: &Face| -> Vec<(V3, V3, P)> {
        let pts: Vec<V3> = inp.surfaces[f.si]
            .nodes
            .iter()
            .map(|&n| inp.nodes[n].v())
            .collect();
        (0..pts.len())
            .filter_map(|e| {
                let (a, b) = (pts[e], pts[(e + 1) % pts.len()]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let l = d[0].hypot(d[1]);
                if l < 0.05 {
                    return None;
                }
                let mut m = [d[1] / l, -d[0] / l];
                if dot(m, [f.centroid[0] - a[0], f.centroid[1] - a[1]]) > 0.0 {
                    m = neg(m);
                }
                Some((a, b, m))
            })
            .collect()
    };
    let es: Vec<_> = fs.iter().map(edges).collect();
    for i in 0..fs.len() {
        for j in i + 1..fs.len() {
            if fs[i].wall || fs[j].wall || fs[i].group == fs[j].group {
                continue;
            }
            for (a, b, mi) in &es[i] {
                if dot(fs[i].down, *mi) < 0.05 {
                    continue;
                }
                for (c, d, mj) in &es[j] {
                    if dot(fs[j].down, *mj) < 0.05 {
                        continue;
                    }
                    // coliniare în spațiu și suprapuse
                    let ab = sub3(*b, *a);
                    let l = norm3(ab);
                    let t = scale3(ab, 1.0 / l);
                    let on = |p: &V3| {
                        let w = sub3(*p, *a);
                        let s = dot3(w, t);
                        (norm3(sub3(w, scale3(t, s))), s)
                    };
                    let ((e1, s1), (e2, s2)) = (on(c), on(d));
                    let (lo, hi) = (s1.min(s2).max(0.0), s1.max(s2).min(l));
                    if e1 > 0.03 || e2 > 0.03 || hi - lo < 0.05 {
                        continue;
                    }
                    let at = |s: f64| [a[0] + t[0] * s, a[1] + t[1] * s];
                    out.push(Valley {
                        a: at(lo),
                        b: at(hi),
                        groups: [fs[i].group, fs[j].group],
                        mu2: mu2(0.5 * (fs[i].slope + fs[j].slope)),
                    });
                }
            }
        }
    }
    out
}

pub(crate) fn snow_cases(
    inp: &Structure3dInput,
    trs: &[(usize, Tributary)],
    warnings: &mut Vec<String>,
) -> Vec<Generated> {
    let (Some(opt), Some(site)) = (&inp.snow_drift, inp.snow) else {
        return Vec::new();
    };
    let base = snow_base(inp);
    let Some(&b0) = base.first() else {
        return Vec::new();
    };
    // factorul zăpezii într-o celulă, cu golurile și zonele încărcărilor
    let factor = |f: &Face, c: &Cell| -> f64 {
        inp.surfaces[f.si]
            .loads
            .iter()
            .map(|l| match l.load {
                SurfaceLoad::Snow { factor, .. } => factor * f.tr.weight(c, l),
                _ => 0.0,
            })
            .sum()
    };
    let fs: Vec<Face> = faces(inp, trs)
        .into_iter()
        .filter(|f| {
            !f.wall
                && inp.surfaces[f.si]
                    .loads
                    .iter()
                    .any(|l| matches!(l.load, SurfaceLoad::Snow { .. }))
        })
        .collect();
    if fs.iter().all(|f| f.tr.cells.is_empty()) {
        return Vec::new();
    }
    let mu_own = |f: &Face| mu1(f.slope, site.snow_guards);
    let mut out: Vec<Generated> = Vec::new();
    let group = inp.actions[b0]
        .exclusive_group
        .clone()
        .unwrap_or_else(|| "zăpadă".into());
    let mut emit = |name: &str, mu: &mut dyn FnMut(&Face, P) -> f64| {
        let mut bl = Builder::new(&fs);
        for (fi, f) in fs.iter().enumerate() {
            let cos = f.tr.pl.n[2].abs();
            for c in &f.tr.cells {
                let p = f.tr.pl.to3(c.p);
                let s = site.roof_load(mu(f, [p[0], p[1]])) * factor(f, c) * cos;
                bl.add(fi, c.k, c.bin, [0.0, 0.0, -s * c.a]);
            }
        }
        if bl.is_zero() {
            return;
        }
        let (case, drawn) = bl.finish();
        out.push(Generated {
            action: Action {
                name: name.into(),
                kind: ActionKind::Snow,
                duration: inp.actions[b0].duration,
                exclusive_group: Some(group.clone()),
            },
            base: base.clone(),
            case,
            drawn,
        });
    };
    // (ii), (iii): jumătate pe o parte (la patru ape, pe fiecare pereche de ape opuse)
    let (u, v) = axes(&fs);
    let dirs = [u, v, neg(u), neg(v)];
    let has: [bool; 4] = std::array::from_fn(|k| {
        fs.iter()
            .any(|f| f.slope >= 1.0 && quadrant(f.down, &dirs) == k)
    });
    for k in 0..4 {
        if has[k] && has[(k + 2) % 4] {
            emit(
                &format!("S ½ pe apa {}", dir_label(dirs[k])),
                &mut |f, _| {
                    let half = f.slope >= 1.0 && quadrant(f.down, &dirs) == k;
                    mu_own(f) * if half { 0.5 } else { 1.0 }
                },
            );
        }
    }
    // dolii: μ2 la dolie, μ1 la coamă, liniar între ele
    let vs = valleys(&fs, inp);
    if !vs.is_empty() {
        let mut buf = Vec::new();
        emit("S în dolii", &mut |f, p| {
            let own = mu_own(f);
            let (up, low) = run(&fs, f.group, p, f.down, &mut buf);
            let q = [p[0] + f.down[0] * low, p[1] + f.down[1] * low];
            vs.iter()
                .filter(|v| v.groups.contains(&f.group) && seg_dist(q, v.a, v.b).0 < 0.05)
                .map(|v| own + (v.mu2.max(own) - own) * up / (up + low).max(1e-9))
                .fold(own, f64::max)
        });
        if fs
            .iter()
            .any(|f| f.slope > 60.0 && vs.iter().any(|v| v.groups.contains(&f.group)))
        {
            warnings.push("Zăpada: o apă de lângă dolie are panta peste 60°; CR 1-1-3 5.3(4) recomandă studii speciale pentru μ2.".into());
        }
    }
    // lângă construcții mai înalte sau parapete
    if !opt.obstacles.is_empty() {
        let list: Vec<(SideObstacle, SnowDrift, f64)> = opt
            .obstacles
            .iter()
            .filter(|o| o.h > 0.0)
            .map(|o| {
                let (a, b) = extent(&fs, o.side.outward());
                (*o, drift_of(&site, o, b - a), b)
            })
            .collect();
        if !list.is_empty() {
            let all = |t: fn(&SnowObstacle) -> bool| list.iter().all(|x| t(&x.0.obstacle));
            let name = if all(|o| matches!(o, SnowObstacle::Parapet)) {
                "S lângă parapet"
            } else {
                "S lângă clădirea înaltă"
            };
            emit(name, &mut |f, p| {
                let own = mu_own(f);
                list.iter()
                    .map(|(o, d, edge)| {
                        let x = edge - dot(p, o.side.outward());
                        if x < d.l_s {
                            d.mu_at(x)
                        } else {
                            own
                        }
                    })
                    .fold(own, f64::max)
            });
        }
    }
    out
}

fn drift_of(site: &SnowSite, o: &SideObstacle, b2: f64) -> SnowDrift {
    snow_drift(site, o.h, b2, o.obstacle)
}

/// Coeficienții aglomerării pentru fiecare obstacol dat (pentru afișare).
pub(crate) fn drift_info(inp: &Structure3dInput) -> Vec<SnowDrift> {
    let (Some(opt), Some(site)) = (&inp.snow_drift, inp.snow) else {
        return Vec::new();
    };
    let pts: Vec<P> = inp
        .surfaces
        .iter()
        .filter(|s| {
            s.loads
                .iter()
                .any(|l| matches!(l.load, SurfaceLoad::Snow { .. }))
        })
        .flat_map(|s| s.nodes.iter())
        .filter_map(|&n| inp.nodes.get(n))
        .map(|n| [n.x, n.y])
        .collect();
    opt.obstacles
        .iter()
        .map(|o| {
            let (a, b) = pts
                .iter()
                .map(|p| dot(*p, o.side.outward()))
                .fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
            drift_of(&site, o, (b - a).max(0.0))
        })
        .collect()
}
