//! Încărcările generate ale structurilor 3D: vântul pe zone, zăpada aglomerată, seismul.
//!
//! Fiecare caz generat devine o acțiune în plus față de acțiunile proiectului (din același grup
//! exclusiv cu acțiunea de bază), deci intră singur în combinațiile CR 0.
//!
//! **Vântul (CR 1-1-4/2012).** Suprafețele cu încărcare de vânt formează clădirea: din pantele și
//! orientarea lor rezultă tipul acoperișului (plat, o pantă, două pante, dolie la mijloc, patru
//! pante), iar pentru fiecare din cele patru direcții ale vântului fiecare punct primește zona lui
//! (Fig. 4.5–4.9), cu e = min(b, 2h) din dimensiunile în plan ale suprafețelor. cpe se ia după
//! aria aferentă a barei purtătoare. Valorile pozitive și negative nu se amestecă pe aceeași apă.
//! Copertinele (4.3) folosesc cp,net pe zonele A–D (Tab. 4.6 / 4.7), o apă încărcată și cealaltă
//! nu, cf pe jumătatea din vânt la o pantă, plus frecarea și vântul pe bare. La construcțiile
//! închise, pe fața de jos a streșinilor e presiunea zonei de perete de lângă ele
//! ([`crate::structure3d::overhang`]), în locul presiunii interioare.
//!
//! **Zăpada (CR 1-1-3/2012).** Pe lângă cazul neaglomerat: 0,5·μ1 pe o apă (Fig. 5.3), μ2 în dolii
//! (Fig. 5.4: scade liniar de la dolie la coamă) și aglomerarea lângă construcții mai înalte sau
//! parapete (5.5, 6.1).
//!
//! **Seismul (P100-1/2013 4.5.3.2).** Fb = c·W, W = Σ G + Σ ψ2·Q (doar încărcările verticale în jos),
//! împărțită pe masă proporțional cu înălțimea, pe X și pe Y cu regula 1,0 + 0,3 și cu
//! excentricitatea accidentală de 5% din lungime.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action, ActionKind, Combination};
use wc_common::geom::{add3, dot, dot3, norm3, scale3, sub3, V3};
use wc_frame3d::{BarLoad, LoadCase};
use wc_loads::snow::SnowObstacle;
use wc_loads::wind::WindSite;

use crate::structure3d::overhang::Overhang;
use crate::structure3d::{DrawnLoad, Structure3dInput, SurfaceLoad, Tributary};

mod seismic;
mod snow;
mod wind;
pub use seismic::*;
pub(crate) use snow::*;
pub(crate) use wind::*;

/// O latură a structurii, după axele globale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    XMin,
    XMax,
    YMin,
    YMax,
}

impl Side {
    /// Normala exterioară, în plan
    fn outward(self) -> P {
        match self {
            Side::XMin => [-1.0, 0.0],
            Side::XMax => [1.0, 0.0],
            Side::YMin => [0.0, -1.0],
            Side::YMax => [0.0, 1.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WindKind {
    /// Construcție închisă: cpe pe zone și presiunea interioară din datele proiectului
    Enclosed {
        /// Latura cu goluri dominante (de ex. un garaj cu o latură deschisă): cpi = 0,9·cpe de pe
        /// acea latură (4.2.9(5))
        #[serde(default)]
        dominant: Option<Side>,
    },
    /// Copertină, fără închideri verticale permanente (4.3)
    Canopy {
        /// Coeficientul de obstrucție φ (0 gol dedesubt … 1 blocat); `None` = cel mai defavorabil
        #[serde(default)]
        obstruction: Option<f64>,
    },
}

/// Vântul pe zone pentru toate suprafețele cu încărcare de vânt.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindZones {
    pub kind: WindKind,
    /// Înălțimea structurii ze = h [m]; `None` = cea din datele de vânt ale proiectului
    #[serde(default)]
    pub z_e: Option<f64>,
    /// Aria încărcată pentru cpe [m²]; `None` = aria aferentă fiecărei bare purtătoare
    #[serde(default)]
    pub area: Option<f64>,
    /// Streșinile unei construcții închise, pentru vântul pe fața lor de jos
    #[serde(default)]
    pub overhang: Overhang,
}

/// Un obstacol lângă care se aglomerează zăpada, pe toată latura dată.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SideObstacle {
    pub side: Side,
    /// Cu cât e mai înalt decât acoperișul [m]
    pub h: f64,
    pub obstacle: SnowObstacle,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SnowDrifts {
    #[serde(default)]
    pub obstacles: Vec<SideObstacle>,
}

/// Coeficientul de forță pe barele fără învelitoare (secțiune dreptunghiulară cu muchii ascuțite,
/// CR 1-1-4 4.6: cf,0 ≈ 2,0–2,4 redus cu ψλ < 1; valoare acoperitoare)
pub const BAR_CF: f64 = 2.0;
/// Coeficientul de frecare pe copertine (învelitoare cu nervuri, Tabel 4.10)
pub const CANOPY_FRICTION: f64 = 0.04;

/// O acțiune generată.
pub(crate) struct Generated {
    pub action: Action,
    /// Acțiunile proiectului pe care le înlocuiește / completează
    pub base: Vec<usize>,
    pub case: LoadCase,
    pub drawn: Vec<DrawnLoad>,
}

type P = [f64; 2];
fn neg(a: P) -> P {
    [-a[0], -a[1]]
}

/// Datele de vânt ale structurii: cele din proiect, cu înălțimea dată la structură.
pub(crate) fn wind_site(inp: &Structure3dInput) -> Option<WindSite> {
    let mut w = inp.wind?;
    if let Some(z) = inp.wind_zones.and_then(|z| z.z_e).filter(|z| *z > 0.0) {
        w.z_e = z;
    }
    Some(w)
}

// ---------- geometria fețelor ----------

/// O față de acoperiș sau de perete, în plan orizontal.
pub(crate) struct Face<'a> {
    pub si: usize,
    pub tr: &'a Tributary,
    /// Conturul în plan (x, y)
    pub plan: Vec<P>,
    slope: f64,
    /// Direcția în jos pe pantă, în plan (la pereți: normala exterioară)
    pub down: P,
    pub wall: bool,
    pub centroid: P,
    /// Fața are sus o muchie orizontală (coamă), nu doar un vârf
    ridge: bool,
    /// Fețele coplanare cu ea (inclusiv ea însăși)
    group: usize,
}

fn faces<'a>(inp: &Structure3dInput, trs: &'a [(usize, Tributary)]) -> Vec<Face<'a>> {
    let mut out: Vec<Face> = Vec::new();
    let mut planes: Vec<(V3, f64)> = Vec::new();
    for (si, tr) in trs {
        let pts: Vec<V3> = inp.surfaces[*si]
            .nodes
            .iter()
            .map(|&n| inp.nodes[n].v())
            .collect();
        let n = tr.pl.n;
        let hl = n[0].hypot(n[1]);
        let down = if hl > 1e-6 {
            [n[0] / hl, n[1] / hl]
        } else {
            [1.0, 0.0]
        };
        let top = pts.iter().map(|p| p[2]).fold(f64::MIN, f64::max);
        let tops: Vec<&V3> = pts.iter().filter(|p| p[2] > top - 0.01).collect();
        let ridge = tops
            .iter()
            .any(|a| tops.iter().any(|b| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.1));
        let c = scale3(
            pts.iter().fold([0.0; 3], |a, p| add3(a, *p)),
            1.0 / pts.len() as f64,
        );
        let d = dot3(n, tr.pl.o);
        let group = planes
            .iter()
            .position(|(m, e)| norm3(sub3(*m, n)) < 1e-3 && (e - d).abs() < 0.03)
            .unwrap_or_else(|| {
                planes.push((n, d));
                planes.len() - 1
            });
        out.push(Face {
            si: *si,
            tr,
            plan: pts.iter().map(|p| [p[0], p[1]]).collect(),
            slope: tr.slope_deg,
            down,
            wall: tr.slope_deg > 75.0,
            centroid: [c[0], c[1]],
            ridge,
            group,
        });
    }
    // pereții: normala spre exterior, față de centrul construcției
    let n = out.len().max(1) as f64;
    let mid = out.iter().fold([0.0, 0.0], |a, f| {
        [a[0] + f.centroid[0] / n, a[1] + f.centroid[1] / n]
    });
    for f in out.iter_mut().filter(|f| f.wall) {
        if dot(f.down, [f.centroid[0] - mid[0], f.centroid[1] - mid[1]]) < 0.0 {
            f.down = neg(f.down);
        }
    }
    out
}

/// Intervalul (înapoi, înainte) de la `p` pe direcția `d` până la marginea fețelor coplanare.
fn run(faces: &[Face], group: usize, p: P, d: P, buf: &mut Vec<(f64, f64)>) -> (f64, f64) {
    buf.clear();
    let m = [-d[1], d[0]];
    let mut ts: [f64; 32] = [0.0; 32];
    for f in faces.iter().filter(|f| f.group == group) {
        let mut n = 0;
        let k = f.plan.len();
        for e in 0..k {
            let (a, b) = (f.plan[e], f.plan[(e + 1) % k]);
            let (sa, sb) = (
                dot([a[0] - p[0], a[1] - p[1]], m),
                dot([b[0] - p[0], b[1] - p[1]], m),
            );
            if (sa > 0.0) != (sb > 0.0) && n < 32 {
                let t = sa / (sa - sb);
                let (ta, tb) = (
                    dot([a[0] - p[0], a[1] - p[1]], d),
                    dot([b[0] - p[0], b[1] - p[1]], d),
                );
                ts[n] = ta + t * (tb - ta);
                n += 1;
            }
        }
        ts[..n].sort_by(f64::total_cmp);
        buf.extend((1..n).step_by(2).map(|i| (ts[i - 1], ts[i])));
    }
    buf.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut cur: Option<(f64, f64)> = None;
    for &(a, b) in buf.iter() {
        cur = match cur {
            Some((c, e)) if a <= e + 0.02 => Some((c, e.max(b))),
            Some((c, e)) if e >= -1e-9 && c <= 1e-9 => {
                return (-c, e);
            }
            _ => Some((a, b)),
        };
    }
    match cur {
        Some((c, e)) if c <= 1e-6 && e >= -1e-6 => ((-c).max(0.0), e.max(0.0)),
        _ => (0.0, 0.0),
    }
}

/// Axele construcției: u = direcția pantei feței celei mai mari (sau latura cea mai lungă, la
/// acoperiș plat), v perpendiculară, aduse aproape de +X / +Y.
fn axes(faces: &[Face]) -> (P, P) {
    let big = |it: &mut dyn Iterator<Item = &Face>| {
        it.max_by(|a, b| a.tr.area.total_cmp(&b.tr.area))
            .map(|f| f.down)
    };
    let d = big(&mut faces.iter().filter(|f| !f.wall && f.slope >= 1.0))
        .or_else(|| {
            faces
                .iter()
                .filter(|f| !f.wall)
                .flat_map(|f| {
                    let k = f.plan.len();
                    (0..k).map(move |e| {
                        let (a, b) = (f.plan[e], f.plan[(e + 1) % k]);
                        [b[0] - a[0], b[1] - a[1]]
                    })
                })
                .max_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])))
                .map(|e| {
                    let l = e[0].hypot(e[1]).max(1e-9);
                    [e[0] / l, e[1] / l]
                })
        })
        .or_else(|| big(&mut faces.iter()))
        .unwrap_or([1.0, 0.0]);
    let mut u = d;
    if u[0].abs() < u[1].abs() {
        u = [u[1], -u[0]];
    }
    if u[0] < 0.0 {
        u = neg(u);
    }
    (u, [-u[1], u[0]])
}

/// Întinderea în plan pe direcția d: (min, max)
fn extent(faces: &[Face], d: P) -> (f64, f64) {
    faces
        .iter()
        .flat_map(|f| f.plan.iter())
        .map(|p| dot(*p, d))
        .fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)))
}

fn dir_label(w: P) -> String {
    if w[0] > 0.999 {
        "+X".into()
    } else if w[0] < -0.999 {
        "−X".into()
    } else if w[1] > 0.999 {
        "+Y".into()
    } else if w[1] < -0.999 {
        "−Y".into()
    } else {
        let mut a = w[1].atan2(w[0]).to_degrees().round();
        if a < 0.0 {
            a += 360.0;
        }
        format!("{a}°")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RoofType {
    Flat,
    Mono,
    Duo,
    Trough,
    Hipped,
}

/// Tipul acoperișului din orientarea fețelor cu panta de cel puțin 5°.
fn roof_type(faces: &[Face], dirs: &[P; 4]) -> RoofType {
    let sloped: Vec<&Face> = faces.iter().filter(|f| !f.wall && f.slope >= 5.0).collect();
    let total: f64 = sloped.iter().map(|f| f.tr.area).sum();
    if sloped.is_empty() {
        return RoofType::Flat;
    }
    let mut a = [0.0; 4];
    for f in &sloped {
        a[quadrant(f.down, dirs)] += f.tr.area;
    }
    let on: Vec<usize> = (0..4).filter(|&k| a[k] > 0.02 * total).collect();
    match on.as_slice() {
        [_] => RoofType::Mono,
        [p, q] if q - p == 2 => {
            // fața care coboară spre +d e în partea +d a acoperișului (coamă) sau nu (dolie)
            let pos = |k: usize| {
                let (s, w) = sloped.iter().filter(|f| quadrant(f.down, dirs) == k).fold(
                    (0.0, 0.0),
                    |acc, f| {
                        (
                            acc.0 + f.tr.area * dot(f.centroid, dirs[*p]),
                            acc.1 + f.tr.area,
                        )
                    },
                );
                s / w
            };
            if pos(*p) >= pos(*q) {
                RoofType::Duo
            } else {
                RoofType::Trough
            }
        }
        _ => RoofType::Hipped,
    }
}

fn quadrant(d: P, dirs: &[P; 4]) -> usize {
    (0..4)
        .max_by(|&a, &b| dot(d, dirs[a]).total_cmp(&dot(d, dirs[b])))
        .unwrap_or(0)
}

/// Aria aferentă fiecărei purtătoare: suma pe barele de pe aceeași dreaptă (un căprior împărțit
/// în mai multe bare e un singur element).
fn loaded_areas(inp: &Structure3dInput, tr: &Tributary) -> Vec<f64> {
    let mut own = vec![0.0; tr.carriers.len()];
    for c in &tr.cells {
        own[c.k] += c.a;
    }
    let line = |k: usize| {
        let b = &inp.bars[tr.carriers[k]];
        let (p, q) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
        let d = sub3(q, p);
        (p, scale3(d, 1.0 / norm3(d).max(1e-9)))
    };
    let lines: Vec<(V3, V3)> = (0..own.len()).map(line).collect();
    (0..own.len())
        .map(|a| {
            (0..own.len())
                .filter(|&b| {
                    let w = sub3(lines[b].0, lines[a].0);
                    let d = lines[a].1;
                    dot3(lines[b].1, d).abs() > 0.9999
                        && norm3(sub3(w, scale3(d, dot3(w, d)))) < 0.01
                })
                .map(|b| own[b])
                .sum()
        })
        .collect()
}

/// Acțiunile, cazurile și combinațiile, cu cele generate adăugate la sfârșit.
pub(crate) struct Extended {
    pub actions: Vec<Action>,
    /// Pentru fiecare acțiune generată (de la `inp.actions.len()` în sus), acțiunile ei de bază
    pub base: Vec<Vec<usize>>,
    pub seismic: Option<SeismicInfo>,
    pub combos: Vec<Combination>,
}

pub(crate) fn generate(
    inp: &Structure3dInput,
    trs: &[(usize, Tributary)],
    cases: &[LoadCase],
    warnings: &mut Vec<String>,
) -> (Vec<Generated>, Option<SeismicInfo>) {
    let mut out = wind_cases(inp, trs, warnings);
    let direct = |a: usize| {
        inp.bar_loads.iter().any(|l| l.action == a)
            || inp.point_loads.iter().any(|l| l.action == a)
            || inp.node_loads.iter().any(|l| l.action == a)
    };
    if !out.is_empty() && wind_base(inp).into_iter().any(direct) {
        warnings.push("Vântul: încărcările puse direct pe bare sau în noduri la acțiunile de vânt se iau ca un caz separat, nu împreună cu vântul pe zone.".into());
    }
    out.extend(snow_cases(inp, trs, warnings));
    let (seis, info) = seismic_cases(inp, cases, warnings);
    out.extend(seis);
    (out, info)
}

/// Combinațiile SLU și, dacă o grupă de secțiuni cere verificarea la foc, cele de incendiu
/// (la sfârșit; predominanta cu ψ1 dacă o cere măcar o grupă).
fn design_combos(inp: &Structure3dInput, actions: &[Action]) -> Vec<Combination> {
    let mut out = combinations::uls(actions);
    let mut fire = inp.sections.iter().filter_map(|s| s.fire).peekable();
    if fire.peek().is_some() {
        out.extend(combinations::fire(
            actions,
            fire.any(|f| f.frequent_leading),
        ));
    }
    out
}

pub(crate) fn extend(
    inp: &Structure3dInput,
    (gen, seismic): (Vec<Generated>, Option<SeismicInfo>),
    cases: &mut Vec<LoadCase>,
    drawn: &mut Vec<Vec<DrawnLoad>>,
) -> Extended {
    let na = inp.actions.len();
    let mut actions = inp.actions.clone();
    let mut base = Vec::with_capacity(gen.len());
    if gen.is_empty() {
        return Extended {
            combos: design_combos(inp, &actions),
            actions,
            base,
            seismic,
        };
    }
    for mut g in gen {
        // acțiunile de bază se exclud cu cele generate din ele
        for &b in &g.base {
            actions[b].exclusive_group = g.action.exclusive_group.clone();
        }
        // zăpada pusă direct pe bare rămâne și în cazurile aglomerate
        if g.action.kind == ActionKind::Snow {
            let b = g.base[0];
            g.case
                .bar_loads
                .extend(
                    inp.bar_loads
                        .iter()
                        .filter(|l| l.action == b)
                        .map(|l| BarLoad {
                            bar: l.bar,
                            q1: l.q1,
                            q2: l.q2.unwrap_or(l.q1),
                            a: l.a,
                            b: l.b,
                            dir: l.dir,
                            projected: l.projected,
                        }),
                );
            g.case
                .bar_points
                .extend(cases[b].bar_points.iter().copied());
            g.case
                .node_loads
                .extend(cases[b].node_loads.iter().copied());
        }
        actions.push(g.action);
        base.push(g.base);
        cases.push(g.case);
        drawn.push(g.drawn);
    }
    // combinațiile, doar cu acțiunile care au încărcări (altfel numărul lor crește degeaba)
    let on: Vec<usize> = (0..actions.len())
        .filter(|&a| {
            let c = &cases[a];
            actions[a].kind.is_permanent()
                || !(c.bar_loads.is_empty() && c.bar_points.is_empty() && c.node_loads.is_empty())
        })
        .collect();
    debug_assert!(on.len() <= actions.len() && na <= actions.len());
    let sub: Vec<Action> = on.iter().map(|&a| actions[a].clone()).collect();
    let combos = design_combos(inp, &sub)
        .into_iter()
        .map(|mut c| {
            let mut f = vec![0.0; actions.len()];
            for (&a, &v) in on.iter().zip(&c.factors) {
                f[a] = v;
            }
            c.factors = f;
            c.leading = c.leading.map(|l| on[l]);
            c
        })
        .collect();
    Extended {
        actions,
        base,
        seismic,
        combos,
    }
}

/// Săgețile pe acțiunile proiectului: acțiunea de bază primește cel mai defavorabil caz generat
/// (acțiunile unui grup se exclud, deci doar el contează); seismul nu intră la SLS.
/// Întoarce și perechile (acțiunea de bază, cazul determinant).
pub(crate) fn collapse_sls(
    inp: &Structure3dInput,
    base: &[Vec<usize>],
    w: &[f64],
) -> (Vec<f64>, Vec<(usize, usize)>) {
    let na = inp.actions.len();
    let mut out = w[..na].to_vec();
    let mut worst: Vec<(usize, usize)> = Vec::new();
    for (k, b) in base.iter().enumerate() {
        let Some(&b0) = b.first() else { continue };
        if w[na + k] > out[b0] {
            out[b0] = w[na + k];
            worst.retain(|x| x.0 != b0);
            worst.push((b0, na + k));
        }
    }
    (out, worst)
}

/// Reacțiunile unui reazem pe acțiunile proiectului (pentru pereți și export): zăpada ia cazul cu
/// reacțiunea verticală cea mai mare; la vânt, acțiunea de presiune ia cazul cu cea mai mare
/// reacțiune în sus, cea de sucțiune cazul cu cea mai mare smulgere.
pub(crate) fn collapse_reactions(
    inp: &Structure3dInput,
    base: &[Vec<usize>],
    per_case: &[[f64; 6]],
) -> Vec<[f64; 6]> {
    let na = inp.actions.len();
    let mut out = per_case[..na].to_vec();
    let cp = |a: usize| -> f64 {
        inp.surfaces
            .iter()
            .flat_map(|s| &s.loads)
            .map(|l| match &l.load {
                SurfaceLoad::Wind { action, cp } if *action == a => *cp,
                _ => 0.0,
            })
            .sum()
    };
    let mut done: Vec<usize> = Vec::new();
    for b in base.iter().flatten().copied() {
        if done.contains(&b) {
            continue;
        }
        done.push(b);
        let list = || {
            base.iter()
                .enumerate()
                .filter(|(_, x)| x.contains(&b))
                .map(|(k, _)| per_case[na + k])
        };
        let snow = inp.actions[b].kind == ActionKind::Snow;
        let single = !snow
            && base
                .iter()
                .find(|x| x.contains(&b))
                .is_some_and(|x| x.len() == 1);
        let key = |r: &[f64; 6]| {
            if single {
                r[2].abs()
            } else if snow || cp(b) >= 0.0 {
                r[2]
            } else {
                -r[2]
            }
        };
        // acțiunile de vânt nu mai au caz propriu; zăpada își păstrează cazul neaglomerat
        let own = snow.then_some(per_case[b]);
        if let Some(r) = own
            .into_iter()
            .chain(list())
            .max_by(|x, y| key(x).total_cmp(&key(y)))
        {
            out[b] = r;
        }
    }
    out
}

// ---------- vântul ----------

/// Grupul exclusiv și acțiunile de bază pentru cazurile generate de un fel.
fn base_actions(
    inp: &Structure3dInput,
    pick: &dyn Fn(&SurfaceLoad) -> Option<usize>,
) -> Vec<usize> {
    let mut v: Vec<usize> = inp
        .surfaces
        .iter()
        .flat_map(|s| s.loads.iter().filter_map(|l| pick(&l.load)))
        .filter(|&a| a < inp.actions.len())
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

pub(crate) fn wind_base(inp: &Structure3dInput) -> Vec<usize> {
    base_actions(inp, &|l| match l {
        SurfaceLoad::Wind { action, .. } => Some(*action),
        _ => None,
    })
}

pub(crate) fn snow_base(inp: &Structure3dInput) -> Vec<usize> {
    base_actions(inp, &|l| match l {
        SurfaceLoad::Snow { action, .. } => Some(*action),
        _ => None,
    })
}

// ---------- zăpada ----------

// ---------- seismul ----------
