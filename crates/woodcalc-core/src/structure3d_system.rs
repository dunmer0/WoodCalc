//! Verificarea elementelor întregi din structurile 3D.
//!
//! În model, o grindă sau un stâlp se împarte în bare la fiecare nod (căpriori, contrafișe), iar
//! `analyze_structure3d` verifică fiecare bară pe lungimea ei. Aici barele coliniare, legate rigid
//! și cu aceeași secțiune, se adună într-un element și se verifică pe lungimea lui:
//! - săgeata, față de coarda dintre oricare două noduri ale elementului (deschiderea întreagă
//!   dă valoarea determinantă, fără să trebuiască știut care noduri sunt reazeme);
//! - flambajul și deversarea, pe distanța dintre nodurile ținute lateral.
//!
//! Un nod e ținut pe o direcție dacă are reazem sau dacă acolo se prinde o bară cu o componentă pe
//! direcția aceea. La grinzi (elemente neverticale), pe direcția lui h țin doar piesele fără limită
//! de săgeată (stâlpi, contrafișe): căpriorii stau pe grindă, nu o țin.

use wc_common::geom::{add3, dot3, norm3, scale3, sub3, unit3, V3};
use wc_common::units::{in_mm2, in_mm3, kn, knm, m};
use wc_ec5::sls::{check_deflection_general, BeamScheme, DeflectionInput};
use wc_ec5::{check_member, DesignForces, Stability};
use wc_materials::coefficients as coef;

use crate::structure3d::{Structure3dAnalysis, Structure3dInput};

/// Un element: barele în ordine, cu sensul lor, și nodurile parcurse.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// (bara, parcursă de la i la j)
    pub bars: Vec<(usize, bool)>,
    pub nodes: Vec<usize>,
}

fn point(inp: &Structure3dInput, n: usize) -> V3 {
    let p = &inp.nodes[n];
    [p.x, p.y, p.z]
}

/// Bara care continuă bara `b` peste nodul `n` (coliniară, aceeași secțiune, legături rigide).
fn next_bar(inp: &Structure3dInput, b: usize, n: usize) -> Option<usize> {
    let bar = &inp.bars[b];
    let rigid = |k: usize| {
        let x = &inp.bars[k];
        let (hinge, e) = if x.i == n {
            (x.hinge_i, &x.end_i)
        } else {
            (x.hinge_j, &x.end_j)
        };
        !hinge && e.ry.is_none() && e.rz.is_none()
    };
    let out = |k: usize| {
        let x = &inp.bars[k];
        let far = if x.i == n { x.j } else { x.i };
        unit3(sub3(point(inp, far), point(inp, n)), [0.0; 3])
    };
    if !rigid(b) {
        return None;
    }
    let d = out(b);
    (0..inp.bars.len()).find(|&k| {
        let x = &inp.bars[k];
        k != b
            && (x.i == n || x.j == n)
            && x.section == bar.section
            && (x.roll_deg - bar.roll_deg).abs() < 1e-6
            && rigid(k)
            && dot3(out(k), d) < -0.9998
    })
}

/// Elementele cu cel puțin două bare.
pub fn elements(inp: &Structure3dInput) -> Vec<Element> {
    let mut used = vec![false; inp.bars.len()];
    let mut out = Vec::new();
    for b in 0..inp.bars.len() {
        if used[b] {
            continue;
        }
        used[b] = true;
        let mut e = Element {
            bars: vec![(b, true)],
            nodes: vec![inp.bars[b].i, inp.bars[b].j],
        };
        for forward in [true, false] {
            let (mut cur, mut n) = if forward {
                (b, inp.bars[b].j)
            } else {
                (b, inp.bars[b].i)
            };
            while let Some(k) = next_bar(inp, cur, n).filter(|k| !used[*k]) {
                used[k] = true;
                let x = &inp.bars[k];
                let from_i = x.i == n;
                n = if from_i { x.j } else { x.i };
                if forward {
                    e.bars.push((k, from_i));
                    e.nodes.push(n);
                } else {
                    e.bars.insert(0, (k, !from_i));
                    e.nodes.insert(0, n);
                }
                cur = k;
            }
        }
        if e.bars.len() > 1 {
            out.push(e);
        }
    }
    out
}

/// Utilizarea fiecărei bare din verificările pe elementul întreg (0 la elementele dintr-o bară).
pub fn element_utilizations(inp: &Structure3dInput, r: &Structure3dAnalysis) -> Vec<f64> {
    let mut out = vec![0.0; inp.bars.len()];
    for e in elements(inp) {
        let us = uls(inp, r, &e);
        let s = deflection(inp, r, &e);
        for ((b, _), u) in e.bars.iter().zip(us) {
            out[*b] = f64::max(u, s);
        }
    }
    out
}

/// Pozițiile nodurilor pe element [m].
fn positions(inp: &Structure3dInput, e: &Element) -> Vec<f64> {
    let p0 = point(inp, e.nodes[0]);
    e.nodes
        .iter()
        .map(|&n| norm3(sub3(point(inp, n), p0)))
        .collect()
}

fn uls(inp: &Structure3dInput, r: &Structure3dAnalysis, e: &Element) -> Vec<f64> {
    let xs = positions(inp, e);
    let first = &inp.bars[e.bars[0].0];
    let ax = wc_frame3d::axes(point(inp, first.i), point(inp, first.j), first.roll_deg);
    let vertical = ax[0][2].abs() > 0.9;
    let own: Vec<usize> = e.bars.iter().map(|b| b.0).collect();
    let last = e.nodes.len() - 1;
    // pe y local (b) și pe z local (h)
    let held = |k: usize, axis: usize| {
        let n = e.nodes[k];
        let d = ax[axis];
        k == 0
            || k == last
            || inp.supports.iter().any(|s| {
                s.node == n
                    && [s.ux, s.uy, s.uz]
                        .iter()
                        .zip(d)
                        .any(|(on, c)| *on && c.abs() > 0.5)
            })
            || inp.bars.iter().enumerate().any(|(q, b)| {
                (b.i == n || b.j == n) && !own.contains(&q) && {
                    let c = dot3(unit3(sub3(point(inp, b.j), point(inp, b.i)), [0.0; 3]), d).abs();
                    if axis == 1 || vertical {
                        c > 0.3
                    } else {
                        c > 0.5 && inp.sections[b.section].sls.is_none()
                    }
                }
            })
    };
    // lungimea dintre nodurile ținute, pentru bara k a elementului
    let length = |k: usize, axis: usize| {
        let a = (0..=k).rev().find(|&q| held(q, axis)).unwrap_or(0);
        let b = (k + 1..=last).find(|&q| held(q, axis)).unwrap_or(last);
        xs[b] - xs[a]
    };
    let mut out = Vec::with_capacity(e.bars.len());
    for (k, (b, _)) in e.bars.iter().enumerate() {
        let bar = &inp.bars[*b];
        let l = r.bars[*b].length;
        let (ly, lz) = (length(k, 2), length(k, 1));
        if ly <= l + 1e-6 && lz <= l + 1e-6 {
            out.push(0.0); // aceleași lungimi ca la verificarea barei
            continue;
        }
        // β < 1 = legături date de utilizator (șipci, astereală): rămân pe lungimea barei
        let lef = |beta: f64, sys: f64| {
            if beta < 1.0 {
                beta.max(0.01) * l
            } else {
                beta * sys
            }
        };
        let mut md = inp.sections[bar.section].design();
        md.stability = Stability {
            l_ef_y: Some(m(lef(bar.beta_y, ly))),
            l_ef_z: Some(m(lef(bar.beta_z, lz))),
            l_ef_ltb: (!bar.ltb_braced).then(|| m(lz)),
            ..Default::default()
        };
        md.bearing = None;
        let (a, wy, wz) = (
            in_mm2(md.section.area()),
            in_mm3(md.section.w_y()),
            in_mm3(md.section.w_z()),
        );
        let ns = r.cases.first().map_or(0, |c| c.bars[*b].stations.len());
        let mut u = 0.0f64;
        for c in &r.combos {
            // N, My, Mz în stațiile cu tensiunea maximă și cu compresiunea maximă
            let (mut worst, mut compressed) = ((-1.0, [0.0; 3]), (0.0, [0.0; 3]));
            for s in 0..ns {
                let mut f = [0.0; 3];
                for (case, k) in r.cases.iter().zip(&c.factors) {
                    let st = &case.bars[*b].stations[s];
                    f[0] += k * st.n;
                    f[1] += k * st.my;
                    f[2] += k * st.mz;
                }
                let sigma = f[0].abs() * 1e3 / a + (f[1].abs() / wy + f[2].abs() / wz) * 1e6;
                if sigma > worst.0 {
                    worst = (sigma, f);
                }
                if -f[0] > compressed.0 {
                    compressed = (-f[0], f);
                }
            }
            for f in [worst.1, compressed.1] {
                let forces = DesignForces {
                    n: kn(f[0]),
                    m_y: knm(f[1]),
                    m_z: knm(f[2]),
                    ..Default::default()
                };
                u = u.max(check_member(&md, &forces, c.duration).max_utilization);
            }
        }
        out.push(u);
    }
    out
}

fn deflection(inp: &Structure3dInput, r: &Structure3dAnalysis, e: &Element) -> f64 {
    let g = &inp.sections[inp.bars[e.bars[0].0].section];
    let Some(category) = g.sls else {
        return 0.0;
    };
    let md = g.design();
    let kdef = coef::k_def(md.material.kind(), md.service_class);
    let xs = positions(inp, e);
    let first = &inp.bars[e.bars[0].0];
    let ax = wc_frame3d::axes(point(inp, first.i), point(inp, first.j), first.roll_deg);
    // stațiile elementului: poziția și deplasarea pe acțiuni
    let mut st: Vec<(f64, Vec<V3>)> = Vec::new();
    let mut node_at = vec![0usize];
    for (k, (b, fwd)) in e.bars.iter().enumerate() {
        let ns = r.cases.first().map_or(0, |c| c.bars[*b].stations.len());
        for q in 0..ns {
            let s = if *fwd { q } else { ns - 1 - q };
            let x = r.cases[0].bars[*b].stations[s].x;
            let x = xs[k] + if *fwd { x } else { r.bars[*b].length - x };
            st.push((
                x,
                r.cases.iter().map(|c| c.bars[*b].stations[s].u).collect(),
            ));
        }
        node_at.push(st.len().saturating_sub(1));
    }
    if st.is_empty() {
        return 0.0;
    }
    let na = inp.actions.len();
    let mut worst = 0.0f64;
    for p in 0..node_at.len() {
        // perechile vecine sunt chiar barele, verificate deja
        for q in p + 2..node_at.len() {
            let (ia, ib) = (node_at[p], node_at[q]);
            let span = xs[q] - xs[p];
            let input = DeflectionInput {
                material: md.material,
                service_class: md.service_class,
                section: md.section,
                scheme: BeamScheme::SimplySupported,
                span: m(span),
                category,
                provisional: false,
                precamber: m(0.0),
                inst_limit: None,
            };
            for axis in [1, 2] {
                let w = |s: usize, a: usize| {
                    let t = (st[s].0 - xs[p]) / span;
                    let chord = add3(scale3(st[ia].1[a], 1.0 - t), scale3(st[ib].1[a], t));
                    dot3(sub3(st[s].1[a], chord), ax[axis])
                };
                // stațiile cu săgeata maximă din fiecare acțiune și din suma lor
                let mut picks: Vec<usize> = Vec::new();
                for a in 0..=na {
                    let value = |s: usize| {
                        if a < na {
                            w(s, a).abs()
                        } else {
                            (0..na).map(|k| w(s, k).abs()).sum()
                        }
                    };
                    let best = (ia..=ib).max_by(|x, y| value(*x).total_cmp(&value(*y)));
                    picks.extend(best);
                }
                picks.sort_unstable();
                picks.dedup();
                for s in picks {
                    for sign in [-1.0, 1.0] {
                        let ws: Vec<f64> = (0..na).map(|a| sign * w(s, a)).collect();
                        let creep = |i: usize, psi: f64| psi * kdef * ws[i];
                        for c in check_deflection_general(&input, &inp.actions, &ws, kdef, &creep) {
                            worst = worst.max(c.utilization);
                        }
                    }
                }
            }
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure3d::analyze_structure3d;
    use serde_json::json;

    /// Grindă de lungime `l` împărțită în `n` bare egale, cu încărcare uniformă de zăpadă.
    fn beam(l: f64, n: usize, b: f64, h: f64) -> Structure3dInput {
        let nodes: Vec<_> = (0..=n)
            .map(|k| json!({"x": l * k as f64 / n as f64, "y": 0.0, "z": 3.0}))
            .collect();
        let bars: Vec<_> = (0..n)
            .map(|k| json!({"i": k, "j": k + 1, "section": 0}))
            .collect();
        let loads: Vec<_> = (0..n)
            .map(|k| json!({"action": 1, "bar": k, "q1": -2.0, "dir": "z"}))
            .collect();
        let sup = |node: usize, ux: bool| json!({"node": node, "ux": ux, "uy": true, "uz": true, "rx": true, "ry": false, "rz": false});
        serde_json::from_value(json!({
            "name": "grindă", "nodes": nodes, "bars": bars, "bar_loads": loads,
            "sections": [{"name": "Grinzi", "sls": "rafters_and_purlins", "member": {
                "material": "C24", "section": {"b": b, "h": h}, "service_class": "SC2", "k_sys": 1.0,
                "stability": {"l_ef_y": null, "l_ef_z": null, "l_ef_ltb": null}, "bearing": null}}],
            "supports": [sup(0, true), sup(n, false)],
            "actions": [{"name": "G", "kind": "permanent"}, {"name": "S", "kind": "snow"}]
        }))
        .unwrap()
    }
    fn full(inp: &Structure3dInput) -> f64 {
        let r = analyze_structure3d(inp).unwrap();
        element_utilizations(inp, &r)
            .into_iter()
            .fold(r.max_utilization, f64::max)
    }

    #[test]
    fn splitting_a_beam_does_not_change_its_utilization() {
        let one = beam(5.0, 1, 80.0, 200.0);
        let many = beam(5.0, 6, 80.0, 200.0);
        let u1 = full(&one);
        // barele singure ies mult prea optimist
        let r = analyze_structure3d(&many).unwrap();
        assert!(r.max_utilization < 0.7 * u1);
        let u = full(&many);
        assert!((u / u1 - 1.0).abs() < 0.02, "{u} față de {u1}");
        assert_eq!(elements(&many)[0].nodes, vec![0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn splitting_a_post_keeps_its_buckling_length() {
        let post = |n: usize| {
            let mut i = beam(4.0, n, 100.0, 100.0);
            for p in i.nodes.iter_mut() {
                *p = wc_frame3d::Node {
                    x: 0.0,
                    y: 0.0,
                    z: p.x,
                };
            }
            i.sections[0].sls = None;
            i.bar_loads.clear();
            // sus ținut lateral, jos articulat
            i.supports = serde_json::from_value(json!([
                {"node": 0, "ux": true, "uy": true, "uz": true, "rx": false, "ry": false, "rz": true},
                {"node": n, "ux": true, "uy": true, "uz": false, "rx": false, "ry": false, "rz": false}
            ]))
            .unwrap();
            i.node_loads = serde_json::from_value(
                json!([{"action": 1, "node": n, "f": [0.0, 0.0, -20.0, 0.0, 0.0, 0.0]}]),
            )
            .unwrap();
            i
        };
        let u1 = full(&post(1));
        assert!(analyze_structure3d(&post(4)).unwrap().max_utilization < 0.5 * u1);
        assert!((full(&post(4)) / u1 - 1.0).abs() < 0.02);
    }

    #[test]
    fn hinged_or_different_bars_are_separate_elements() {
        let mut i = beam(5.0, 4, 80.0, 200.0);
        i.bars[2].hinge_i = true;
        let e = elements(&i);
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].bars.len(), e[1].bars.len()), (2, 2));
        // bară desenată invers: același element
        let mut i = beam(5.0, 3, 80.0, 200.0);
        let (a, b) = (i.bars[1].i, i.bars[1].j);
        i.bars[1].i = b;
        i.bars[1].j = a;
        assert_eq!(elements(&i)[0].bars.len(), 3);
        let straight = full(&beam(5.0, 3, 80.0, 200.0));
        assert!((full(&i) / straight - 1.0).abs() < 1e-3);
    }
}
