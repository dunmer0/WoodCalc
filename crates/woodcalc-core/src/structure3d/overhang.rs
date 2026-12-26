//! Streșinile acoperișului unei construcții închise: pe fața lor de jos nu e presiunea interioară,
//! ci presiunea zonei de perete de lângă ele (CR 1-1-4/2012 4.2.1(4) și Fig. 4.3, ca în
//! SR EN 1991-1-4 7.2.1(3)). La copertine nu e nevoie: cp,net cuprinde ambele fețe.
//! La ipotezele de ridicare, sucțiunea de sub streașină (favorabilă) nu se ia în calcul.
//!
//! Lățimea streșinii se măsoară pe fiecare margine liberă a acoperișului (margine care nu e comună
//! cu altă apă), în plan, până la cea mai apropiată linie de perete:
//! - pereții desenați în structură (până la fața lor exterioară), suprafețele verticale și
//!   reazemele de la cota acoperișului (căpriori care stau pe pereți nedesenați);
//! - fără niciunul dintre ele, stâlpii (reazeme aflate mult sub acoperiș).
//!
//! O margine are o singură lățime (un perete retras doar pe o parte a ei nu se urmărește).

use serde::{Deserialize, Serialize};
use wc_common::geom::{dot, inside, sub, P2, V3};

use crate::structure3d::climate::Face;
use crate::structure3d::{Structure3dInput, Tributary};

/// O streașină mai lată nu se mai deduce singură (poate lipsi un perete din model) [m]
pub const MAX_AUTO: f64 = 2.5;
/// Un reazem aflat mai jos de atât sub acoperiș e baza unui stâlp, nu un perete [m]
const AT_ROOF: f64 = 1.0;

/// De unde se iau lățimile streșinilor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Overhang {
    /// Din pereții, reazemele și stâlpii structurii
    #[default]
    Auto,
    /// Date [m, în plan]: la marginile orizontale (streșini) și la cele înclinate (frontoane)
    Given { eave: f64, gable: f64 },
    /// Fără vânt pe fața de jos
    Off,
}

/// O margine a unei ape care iese în afara peretelui (pentru afișare).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverhangInfo {
    pub surface: usize,
    /// Margine înclinată (la fronton)
    pub gable: bool,
    /// Lățimea în plan [m]
    pub width: f64,
}

/// O margine cu streașină.
pub(crate) struct Edge {
    a: P2,
    len: f64,
    /// Direcția marginii și normala ei spre exterior, în plan
    dir: P2,
    pub out: P2,
    gable: bool,
    width: f64,
}

/// Liniile de perete, ca segmente în plan (un reazem = segment de lungime zero).
pub(crate) struct WallLines {
    walls: Vec<(P2, P2, f64)>,
    supports: Vec<V3>,
}

impl WallLines {
    /// `all` = toate suprafețele, inclusiv cele verticale fără vânt
    pub fn new(inp: &Structure3dInput, all: &[Face]) -> Self {
        let mut walls: Vec<(P2, P2, f64)> = inp
            .walls
            .iter()
            .map(|w| (w.a, w.b, w.thickness / 2.0))
            .collect();
        walls.extend(all.iter().filter(|f| f.wall).map(|f| {
            let t = [-f.down[1], f.down[0]];
            let by = |a: &&P2, b: &&P2| dot(**a, t).total_cmp(&dot(**b, t));
            let ends = (f.plan.iter().min_by(by), f.plan.iter().max_by(by));
            (
                *ends.0.unwrap_or(&f.centroid),
                *ends.1.unwrap_or(&f.centroid),
                0.0,
            )
        }));
        // un nod fără bare (ținut doar ca să nu fie liber) nu e reazem pe perete
        let supports = inp
            .supports
            .iter()
            .filter(|s| inp.bars.iter().any(|b| b.i == s.node || b.j == s.node))
            .map(|s| inp.nodes[s.node].v())
            .collect();
        Self { walls, supports }
    }

    /// Distanța de la margine spre interior până la prima linie de perete.
    fn width(&self, e: &Edge, tr: &Tributary) -> Option<f64> {
        let inward = |p: P2| -dot(sub(p, e.a), e.out);
        let along = |p: P2| dot(sub(p, e.a), e.dir);
        let walls = self.walls.iter().filter_map(|(a, b, half)| {
            let (s, t) = (along(*a), along(*b));
            let common = s.max(t).min(e.len) - s.min(t).max(0.0);
            let (da, db) = (inward(*a), inward(*b));
            let parallel = (da - db).abs() < 0.1 * (s - t).abs();
            (parallel && common > 0.3 && da.min(db) > -0.1).then(|| (da.min(db) - half).max(0.0))
        });
        let near = |at_roof: bool| {
            self.supports.iter().filter_map(move |p| {
                let q = [p[0], p[1]];
                let d = inward(q);
                let on = along(q) > -0.05 && along(q) < e.len + 0.05 && d > -0.05;
                let high = plane_z(tr, q).is_some_and(|z| z - p[2] < AT_ROOF);
                (on && high == at_roof).then(|| d.max(0.0))
            })
        };
        walls
            .chain(near(true))
            .min_by(f64::total_cmp)
            .or_else(|| near(false).min_by(f64::total_cmp))
    }
}

fn plane_z(tr: &Tributary, p: P2) -> Option<f64> {
    let (o, n) = (tr.pl.o, tr.pl.n);
    (n[2].abs() > 1e-6).then(|| o[2] - (n[0] * (p[0] - o[0]) + n[1] * (p[1] - o[1])) / n[2])
}

/// Marginea e liberă în dreptul punctului `q` de pe ea: în afara ei nu continuă altă apă.
fn is_free(faces: &[Face], fi: usize, q: P2, out: P2) -> bool {
    let p = [q[0] + 0.02 * out[0], q[1] + 0.02 * out[1]];
    let z = plane_z(faces[fi].tr, q);
    !faces.iter().enumerate().any(|(k, f)| {
        k != fi
            && !f.wall
            && inside(&f.plan, p)
            && match (z, plane_z(f.tr, p)) {
                (Some(a), Some(b)) => (a - b).abs() < 0.15,
                _ => true,
            }
    })
}

/// Marginile cu streașină ale fiecărei fețe.
pub(crate) fn edges(
    inp: &Structure3dInput,
    faces: &[Face],
    lines: &WallLines,
    mode: Overhang,
    warnings: &mut Vec<String>,
) -> Vec<Vec<Edge>> {
    let mut wide: Vec<String> = Vec::new();
    let out = faces
        .iter()
        .enumerate()
        .map(|(fi, f)| {
            if f.wall || mode == Overhang::Off {
                return Vec::new();
            }
            let k = f.plan.len();
            let turn: f64 = (0..k)
                .map(|e| {
                    let (a, b) = (f.plan[e], f.plan[(e + 1) % k]);
                    a[0] * b[1] - a[1] * b[0]
                })
                .sum();
            (0..k)
                .filter_map(|e| {
                    let (a, b) = (f.plan[e], f.plan[(e + 1) % k]);
                    let d = sub(b, a);
                    let len = d[0].hypot(d[1]);
                    if len < 0.05 {
                        return None;
                    }
                    let dir = [d[0] / len, d[1] / len];
                    let s = turn.signum();
                    let out = [s * dir[1], -s * dir[0]];
                    let at = |t: f64| [a[0] + t * d[0], a[1] + t * d[1]];
                    if ![0.1, 0.3, 0.5, 0.7, 0.9]
                        .iter()
                        .any(|t| is_free(faces, fi, at(*t), out))
                    {
                        return None;
                    }
                    let nodes = &inp.surfaces[f.si].nodes;
                    let dz = inp.nodes[nodes[(e + 1) % k]].z - inp.nodes[nodes[e]].z;
                    let mut edge = Edge {
                        a,
                        len,
                        dir,
                        out,
                        gable: dz.abs() > 0.02 * len,
                        width: 0.0,
                    };
                    edge.width = match mode {
                        Overhang::Given { eave, gable } => {
                            if edge.gable {
                                gable
                            } else {
                                eave
                            }
                        }
                        _ => {
                            let w = lines.width(&edge, f.tr).unwrap_or(0.0);
                            if w > MAX_AUTO {
                                let name = &inp.surfaces[f.si].name;
                                if !wide.contains(name) {
                                    wide.push(name.clone());
                                }
                                0.0
                            } else {
                                w
                            }
                        }
                    };
                    (edge.width > 0.01).then_some(edge)
                })
                .collect()
        })
        .collect();
    if !wide.is_empty() {
        warnings.push(format!(
            "Vântul pe sub streașină: la {} primul perete sau reazem e la peste {} m de margine, așa că nu l-am luat drept perete exterior și acolo nu e vânt pe fața de jos. Dacă streașina e chiar atât de lată, dă lățimea ei la „Date”.",
            wide.join(", "),
            MAX_AUTO.to_string().replace('.', ",")
        ));
    }
    out
}

/// Partea din celula cu centrul `p` (jumătățile laturilor `half`, în plan) aflată în streașină,
/// și normala exterioară a peretelui de lângă ea, pentru fiecare margine.
pub(crate) fn cover<'a>(
    faces: &'a [Face],
    fi: usize,
    edges: &'a [Edge],
    p: P2,
    half: [P2; 2],
) -> impl Iterator<Item = (P2, f64)> + 'a {
    edges.iter().filter_map(move |e| {
        let v = sub(p, e.a);
        let (s, d) = (dot(v, e.dir), -dot(v, e.out));
        let h = dot(half[0], e.out).abs() + dot(half[1], e.out).abs();
        let part = ((e.width - d) / (2.0 * h).max(1e-9) + 0.5).clamp(0.0, 1.0);
        if part <= 0.0 || d < -h || s < 0.0 || s > e.len {
            return None;
        }
        let q = [e.a[0] + s * e.dir[0], e.a[1] + s * e.dir[1]];
        is_free(faces, fi, q, e.out).then_some((e.out, part))
    })
}

/// Cea mai mare lățime pe fiecare apă, la streașină și la fronton.
pub(crate) fn info(faces: &[Face], edges: &[Vec<Edge>]) -> Vec<OverhangInfo> {
    let mut out: Vec<OverhangInfo> = Vec::new();
    for (f, es) in faces.iter().zip(edges) {
        for e in es {
            match out
                .iter_mut()
                .find(|o| o.surface == f.si && o.gable == e.gable)
            {
                Some(o) => o.width = o.width.max(e.width),
                None => out.push(OverhangInfo {
                    surface: f.si,
                    gable: e.gable,
                    width: e.width,
                }),
            }
        }
    }
    out
}
