//! Pereții (timberframe, PAECO) desenați în structura spațială, lângă stâlpi și grinzi.
//!
//! Peretele nu intră ca element finit: nodurile barelor de pe talpa lui superioară devin reazeme,
//! iar reacțiunile lor se dau înapoi pe perete, ca să se calculeze cu [`crate::wall`]:
//!
//! - vertical: nodul stă pe perete; reacțiunea devine forță concentrată pe talpa superioară (la
//!   colțuri se împarte egal între pereții care se întâlnesc);
//! - în planul peretelui: ținut, dacă peretele preia forțe orizontale; suma reacțiunilor devine
//!   forța orizontală de la partea de sus (rigiditatea peretelui se ia mult mai mare decât a
//!   cadrelor din bare); un perete fără contravântuire rămâne practic liber pe direcția lui;
//! - perpendicular pe perete: ținut (`hold_out`), ca la calculul peretelui, unde capătul de sus se
//!   consideră fixat de șaiba planșeului / acoperișului sau de pereții transversali. Forța se
//!   raportează, fiindcă trebuie dusă de aceste elemente, nu de perete.

use crate::floor::{analyze_floor, FloorInput};
use crate::roof::PurlinRoofInput;
use crate::structure3d::{ReactionEnvelope, Structure3dInput};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use wc_actions::lookup::position_like;
use wc_actions::{Action, ActionKind};
use wc_common::geom::{add3, dot3, norm3, scale3, sub3, V3};
use wc_frame3d::{CaseResult, Support};

/// Toleranța pe înălțime dintre axa barei și talpa superioară [m]
const TOL_Z: f64 = 0.02;

/// Rigiditatea unui nod pe un perete care nu preia forțe orizontale [kN/mm]: cât să nu alunece liber
/// structura pe el; o forță care nu are alt drum se vede ca avertizare.
const K_SOFT: f64 = 0.01;

/// Un perete din structură: axa în plan, cota bazei și înălțimea totală (cu tălpile).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructWall {
    #[serde(default)]
    pub name: String,
    /// Capetele axei în plan [m]
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Cota bazei [m]
    #[serde(default)]
    pub z: f64,
    /// Înălțimea totală [m]
    pub height: f64,
    /// Grosimea [m]
    pub thickness: f64,
    /// Peretele preia forțe orizontale în planul lui
    #[serde(default)]
    pub racking: bool,
    /// Capătul de sus e ținut perpendicular pe perete (planșeu, acoperiș, pereți transversali)
    #[serde(default = "wc_common::defaults::yes")]
    pub hold_out: bool,
    /// Rigiditatea peretelui în planul lui, la talpa de sus [kN/mm] (plăcile cu lunecarea
    /// tijelor); `None` = rigid. Se ia în seamă doar dacă peretele preia forțe orizontale.
    #[serde(default)]
    pub k_plane: Option<f64>,
}

/// Forța dintr-un nod al structurii care stă pe perete.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallNode {
    pub node: usize,
    /// Poziția de la capătul `a` [m]
    pub x: f64,
    /// Forța verticală pe acțiunile proiectului [kN, pozitiv în jos]
    pub values: Vec<f64>,
}

/// Ce primește un perete de la structură.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallReaction {
    pub nodes: Vec<WallNode>,
    /// Forța orizontală în planul peretelui, pe acțiunile proiectului [kN, valoare absolută; la
    /// acțiunile cu cazuri generate (vânt pe zone, zăpadă), cel mai mare caz]
    pub h: Vec<f64>,
    /// … și din cazurile seismice generate
    pub h_seismic: f64,
    /// Cea mai mare forță perpendiculară pe perete dintr-un nod, la SLU [kN]
    pub out: f64,
}

impl StructWall {
    fn len(&self) -> f64 {
        (self.b[0] - self.a[0]).hypot(self.b[1] - self.a[1])
    }
    /// Direcția axei
    fn dir(&self) -> V3 {
        let l = self.len().max(1e-9);
        [
            (self.b[0] - self.a[0]) / l,
            (self.b[1] - self.a[1]) / l,
            0.0,
        ]
    }
    pub fn top(&self) -> f64 {
        self.z + self.height
    }
    fn reach(&self) -> f64 {
        (self.thickness / 2.0).max(0.05)
    }
    /// (abscisa pe axă, distanța în plan față de axă)
    fn project(&self, p: V3) -> (f64, f64) {
        let (d, v) = (self.dir(), [p[0] - self.a[0], p[1] - self.a[1], 0.0]);
        (dot3(v, d), (v[0] * d[1] - v[1] * d[0]).abs())
    }
    /// Abscisa punctului pe talpa superioară, dacă stă pe perete
    pub fn on_top(&self, p: V3) -> Option<f64> {
        if (p[2] - self.top()).abs() > TOL_Z {
            return None;
        }
        let (x, d) = self.project(p);
        let (l, r) = (self.len(), self.reach());
        (d <= r && x >= -r && x <= l + r).then(|| x.clamp(0.0, l))
    }
}

/// Nodurile cu bare care stau pe fiecare perete, cu abscisa lor.
pub fn wall_nodes(inp: &Structure3dInput) -> Vec<Vec<(usize, f64)>> {
    let mut used = vec![false; inp.nodes.len()];
    for b in &inp.bars {
        for n in [b.i, b.j] {
            if let Some(u) = used.get_mut(n) {
                *u = true;
            }
        }
    }
    inp.walls
        .iter()
        .map(|w| {
            let mut v: Vec<(usize, f64)> = inp
                .nodes
                .iter()
                .enumerate()
                .filter(|(k, _)| used[*k])
                .filter_map(|(k, n)| w.on_top(n.v()).map(|x| (k, x)))
                .collect();
            v.sort_by(|a, b| a.1.total_cmp(&b.1));
            v
        })
        .collect()
}

/// Structura cu reazemele date de pereți (un reazem pe nod; cele puse de utilizator își păstrează
/// indicii). Fără pereți = structura neschimbată.
pub(crate) fn with_supports(inp: &Structure3dInput) -> Cow<'_, Structure3dInput> {
    if inp.walls.is_empty() {
        return Cow::Borrowed(inp);
    }
    let mut out = inp.clone();
    for (w, nodes) in inp.walls.iter().zip(wall_nodes(inp)) {
        let d = w.dir();
        // reazemele sunt pe axele globale: un perete oblic ținut pe o direcție e ținut pe ambele
        let along = |q: usize| w.racking && d[q].abs() > 1e-3;
        let across = |q: usize| w.hold_out && d[1 - q].abs() > 1e-3;
        for (n, _) in nodes {
            let k = match out.supports.iter().position(|s| s.node == n) {
                Some(k) => k,
                None => {
                    out.supports.push(Support {
                        node: n,
                        ux: false,
                        uy: false,
                        uz: false,
                        rx: false,
                        ry: false,
                        rz: false,
                        k: [None; 6],
                        compression_only: false,
                    });
                    out.supports.len() - 1
                }
            };
            let s = &mut out.supports[k];
            s.uz = true;
            s.k[2] = None;
            for (q, u) in [&mut s.ux, &mut s.uy].into_iter().enumerate() {
                let soft = !*u || s.k[q].is_some_and(|k| k <= K_SOFT);
                if along(q) || across(q) {
                    *u = true;
                    s.k[q] = None;
                } else if soft && d[q].abs() > 1e-3 {
                    *u = true;
                    s.k[q] = Some(K_SOFT);
                }
            }
        }
    }
    flexible_walls(inp, &mut out);
    Cow::Owned(out)
}

/// Pereții cu rigiditatea dată în planul lor (`k_plane`): nodurile de pe talpa de sus primesc, în
/// lungul peretelui, câte un arc cu rigiditatea peretelui împărțită la numărul lor (talpa de sus
/// le leagă între ele). Arcul înlocuiește și ținerea dată de un perete perpendicular din același
/// nod (colțul se sprijină pe peretele din planul forței). Reazemele puse de utilizator rămân.
/// Doar la pereții paraleli cu X sau cu Y; cei oblici rămân rigizi.
fn flexible_walls(inp: &Structure3dInput, out: &mut Structure3dInput) {
    let on = wall_nodes(inp);
    for (w, nodes) in inp.walls.iter().zip(&on) {
        let Some(k) = w.k_plane.filter(|k| w.racking && *k > 0.0) else {
            continue;
        };
        let d = w.dir();
        let Some(q) = (0..2).find(|&q| d[q].abs() > 0.999) else {
            continue;
        };
        if nodes.is_empty() {
            continue;
        }
        // alți pereți flexibili paraleli prin același nod își adună rigiditățile
        let share = k / nodes.len() as f64;
        for &(n, _) in nodes {
            let given = inp
                .supports
                .iter()
                .any(|s| s.node == n && s.dofs()[q] && s.k[q].is_none_or(|k| k > K_SOFT));
            // un perete rigid paralel, în același nod, îl ține oricum
            let rigid = inp.walls.iter().zip(&on).any(|(o, v)| {
                o.racking
                    && o.k_plane.is_none_or(|k| k <= 0.0)
                    && o.dir()[q].abs() > 1e-3
                    && v.iter().any(|x| x.0 == n)
            });
            if given || rigid {
                continue;
            }
            let Some(s) = out.supports.iter_mut().find(|s| s.node == n) else {
                continue;
            };
            let first = inp
                .walls
                .iter()
                .zip(&on)
                .take_while(|(o, _)| !std::ptr::eq(*o, w))
                .any(|(o, v)| {
                    o.racking
                        && o.k_plane.is_some_and(|k| k > 0.0)
                        && o.dir()[q].abs() > 0.999
                        && v.iter().any(|x| x.0 == n)
                });
            let dofs = [&mut s.ux, &mut s.uy];
            *dofs.into_iter().nth(q).unwrap() = true;
            s.k[q] = Some(if first {
                s.k[q].unwrap_or(0.0) + share
            } else {
                share
            });
        }
    }
}

/// Barele care trec peste un perete fără să aibă nod pe el.
pub(crate) fn warnings(inp: &Structure3dInput) -> Vec<String> {
    let mut out = Vec::new();
    for w in &inp.walls {
        for (k, b) in inp.bars.iter().enumerate() {
            let (Some(i), Some(j)) = (inp.nodes.get(b.i), inp.nodes.get(b.j)) else {
                continue;
            };
            let (pi, v) = (i.v(), sub3(j.v(), i.v()));
            let l = norm3(v);
            // punctul în care bara taie planul vertical al peretelui
            let nrm = [-w.dir()[1], w.dir()[0], 0.0];
            let den = dot3(v, nrm);
            if l < 1e-6 || den.abs() < 1e-3 * l {
                continue;
            }
            let t = ((w.a[0] - pi[0]) * nrm[0] + (w.a[1] - pi[1]) * nrm[1]) / den;
            // aproape de capete, nodul barei e cel care stă pe perete
            let edge = (w.reach() / (den.abs() / l) / l).max(1e-3);
            if t <= edge || t >= 1.0 - edge {
                continue;
            }
            if w.on_top(add3(pi, scale3(v, t))).is_some() {
                out.push(format!(
                    "{} trece peste peretele „{}” fără nod: nu reazemă pe el (împarte bara la perete).",
                    crate::structure3d::nodes::bar_name(inp, k),
                    w.name
                ));
            }
        }
    }
    out
}

/// Pereții fără contravântuire la care structura trimite totuși forțe orizontale.
pub(crate) fn loose(inp: &Structure3dInput, r: &[WallReaction]) -> Vec<String> {
    inp.walls
        .iter()
        .zip(r)
        .filter(|(w, _)| !w.racking)
        .filter_map(|(w, r)| {
            let h = r.h.iter().copied().fold(r.h_seismic, f64::max);
            (h > 0.1).then(|| {
                format!(
                    "Peretele „{}” nu preia forțe orizontale, dar bara de pe el îi trimite {h:.1} kN \
                     în lungul lui: contravântuiește structura sau activează diafragma peretelui.",
                    w.name
                )
            })
        })
        .collect()
}

/// Împarte reacțiunile pe pereți. `inp` = structura cu reazemele pereților, `base` = acțiunile
/// proiectului pe care le înlocuiește fiecare caz generat.
pub(crate) fn reactions(
    inp: &Structure3dInput,
    actions: &[Action],
    base: &[Vec<usize>],
    cases: &[CaseResult],
    env: &[ReactionEnvelope],
) -> Vec<WallReaction> {
    let na = inp.actions.len();
    let on = wall_nodes(inp);
    // câți pereți se întâlnesc în nod
    let walls_at = |n: usize| on.iter().flatten().filter(|x| x.0 == n).count().max(1) as f64;
    let support = |n: usize| inp.supports.iter().position(|s| s.node == n);
    inp.walls
        .iter()
        .zip(&on)
        .map(|(w, nodes)| {
            let d = w.dir();
            let parallel = |n: usize| {
                inp.walls
                    .iter()
                    .zip(&on)
                    .filter(|(o, v)| {
                        o.racking == w.racking
                            && dot3(o.dir(), d).abs() > 0.99
                            && v.iter().any(|x| x.0 == n)
                    })
                    .count()
                    .max(1) as f64
            };
            let h_case = |c: &CaseResult| -> f64 {
                nodes
                    .iter()
                    .filter_map(|&(n, _)| {
                        let f = c.reactions[support(n)?].f;
                        Some((f[0] * d[0] + f[1] * d[1]) / parallel(n))
                    })
                    .sum::<f64>()
                    .abs()
            };
            let h = (0..na)
                .map(|a| {
                    let gen = base
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.contains(&a))
                        .map(|(k, _)| h_case(&cases[na + k]));
                    gen.fold(h_case(&cases[a]), f64::max)
                })
                .collect();
            let h_seismic = actions
                .iter()
                .zip(cases)
                .skip(na)
                .filter(|(a, _)| a.kind == ActionKind::Seismic)
                .map(|(_, c)| h_case(c))
                .fold(0.0, f64::max);
            let mut out = 0.0_f64;
            let nodes = nodes
                .iter()
                .filter_map(|&(n, x)| {
                    let r = &env[support(n)?];
                    let big = |q: usize| r.max[q].abs().max(r.min[q].abs());
                    if w.hold_out {
                        out = out.max(big(0) * d[1].abs() + big(1) * d[0].abs());
                    }
                    Some(WallNode {
                        node: n,
                        x,
                        values: r.per_action.iter().map(|f| f[2] / walls_at(n)).collect(),
                    })
                })
                .collect();
            WallReaction {
                nodes,
                h,
                h_seismic,
                out,
            }
        })
        .collect()
}

// ---------- panourile de planșeu și de acoperiș ----------

/// Reacțiunile unui planșeu sau ale unui acoperiș din panouri, ca încărcări liniare pe reazeme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelLines {
    /// Pe fiecare reazem, pe acțiunile proiectului [kN/m, pozitiv în jos]
    pub lines: Vec<Vec<f64>>,
    /// Greutatea la seism, G + Σψ2·Q, pe un metru de lățime [kN/m]
    pub mass: f64,
}

/// Trece reacțiunile de pe acțiunile calculului pe cele ale proiectului (după nume). Vântul din
/// calcul are zonele lui: cea mai mare apăsare intră pe acțiunea de vânt de presiune, cea mai mare
/// ridicare pe cea de sucțiune (semnul minus în nume, altfel a doua).
fn on_project_actions(project: &[Action], r: &[(Action, f64)]) -> Vec<f64> {
    let mut out = vec![0.0; project.len()];
    let same = |a: &Action| position_like(project, a);
    let (mut down, mut up) = (0.0_f64, 0.0_f64);
    for (a, q) in r {
        match same(a) {
            Some(k) => out[k] += q,
            None if a.kind == ActionKind::Wind => {
                down = down.max(*q);
                up = up.min(*q);
            }
            None => {
                if let Some(k) = project.iter().position(|x| x.kind == a.kind) {
                    out[k] += q;
                }
            }
        }
    }
    let winds: Vec<usize> = (0..project.len())
        .filter(|&k| project[k].kind == ActionKind::Wind)
        .collect();
    let suction = winds
        .iter()
        .position(|&k| project[k].name.contains(['-', '−']))
        .unwrap_or(1);
    match winds.len() {
        0 => {}
        1 => out[winds[0]] += if -up > down { up } else { down },
        _ => {
            out[winds[suction]] += up;
            out[winds[usize::from(suction == 0)]] += down;
        }
    }
    out
}

fn panel_lines(project: &[Action], supports: Vec<Vec<(Action, f64)>>) -> PanelLines {
    let mass = supports
        .iter()
        .flatten()
        .map(|(a, q)| {
            if a.kind.is_permanent() {
                *q
            } else {
                a.kind.psi().psi2 * q
            }
        })
        .sum();
    PanelLines {
        lines: supports
            .iter()
            .map(|r| on_project_actions(project, r))
            .collect(),
        mass,
    }
}

pub fn floor_lines(inp: &FloorInput) -> Result<PanelLines, String> {
    let r = analyze_floor(inp).map_err(|e| e.to_string())?;
    let supports = (0..=inp.spans.len())
        .map(|k| {
            r.reactions
                .iter()
                .map(|x| (x.action.clone(), x.supports.get(k).copied().unwrap_or(0.0)))
                .collect()
        })
        .collect();
    Ok(panel_lines(&inp.actions, supports))
}

pub fn roof_lines(inp: &PurlinRoofInput) -> Result<PanelLines, String> {
    let r = crate::wall::roof_eaves(inp).map_err(|e| e.to_string())?;
    Ok(panel_lines(&inp.actions, r.into()))
}

/// Un perete care stă pe o bară: tot ce coboară la talpa lui inferioară, uniform pe lungime.
pub fn wall_lines(inp: &crate::wall::WallInput) -> Result<PanelLines, String> {
    let (r, q) = crate::wall::base_loads(inp).map_err(|e| e.to_string())?;
    let mut loads: Vec<(Action, f64)> = r.actions.iter().cloned().zip(q).collect();
    // la vânt se ia și ridicarea, nu doar apăsarea
    for (l, a) in r.loads.iter().zip(&r.actions) {
        if a.kind == ActionKind::Wind && l.q_top_uplift < 0.0 {
            loads.push((Action::new("ridicare", ActionKind::Wind), l.q_top_uplift));
        }
    }
    Ok(panel_lines(&inp.actions, vec![loads]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reactions_go_to_the_project_actions() {
        let a = |n: &str, k| Action::new(n, k);
        let project = [
            a("G", ActionKind::Permanent),
            a("S", ActionKind::Snow),
            a("W+", ActionKind::Wind),
            a("W−", ActionKind::Wind),
        ];
        let r = vec![
            (a("G", ActionKind::Permanent), 2.0),
            (a("S", ActionKind::Snow), 3.0),
            (a("W F", ActionKind::Wind), -1.5),
            (a("W H", ActionKind::Wind), 0.4),
            (a("W G", ActionKind::Wind), -0.7),
        ];
        assert_eq!(on_project_actions(&project, &r), [2.0, 3.0, 0.4, -1.5]);
        // o singură acțiune de vânt: valoarea cea mai mare
        assert_eq!(on_project_actions(&project[..3], &r), [2.0, 3.0, -1.5]);
        let p = panel_lines(&project, vec![r.clone(), r]);
        assert!(
            (p.mass - 2.0 * (2.0 + 0.4 * 3.0)).abs() < 1e-9,
            "{}",
            p.mass
        );
    }
}
