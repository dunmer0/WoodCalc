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
use wc_common::geom::{add3, dot, dot3, norm3, scale3, seg_dist, sub3, V3};
use wc_frame3d::{BarLoad, Dir, LoadCase};
use wc_loads::canopy::{canopy_cf, canopy_cp, CanopyRoof, CanopyZone, CANOPY_MAX_SLOPE};
use wc_loads::snow::{mu1, mu2, snow_drift, SnowDrift, SnowObstacle, SnowSite};
use wc_loads::wall_wind::{soffit_used, wall_cpe, WallZone};
use wc_loads::wind::{table_cpe, CpeTable, RoofZone, TableZone, WindSite};

use crate::structure3d::overhang::{self as overhang, Overhang, OverhangInfo};
use crate::structure3d::{
    bars_in_surface, Cell, DrawnLoad, Structure3dInput, SurfaceLoad, Tributary, BINS,
};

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
            combos: combinations::uls(&actions),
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
    let combos = combinations::uls(&sub)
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

/// Semnul valorilor cpe pe o față: F, G, H (apa din vânt) și I, J (apa de sub vânt) pot avea și
/// valori pozitive, care se iau separat (Tabel 4.4a, nota 1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Front,
    Rear,
    Fixed,
}

/// Zona unui punct pentru o direcție a vântului: tabelul, zona, partea; la pereți zona A–E.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Roof(CpeTable, TableZone, Part),
    Wall(WallZone),
}

struct Around {
    /// distanța de la marginea din vânt a feței (în lungul vântului)
    s: f64,
    /// distanța de la marginea din vânt a construcției
    sb: f64,
    /// distanța minimă până la capetele feței, perpendicular pe vânt
    t: f64,
    /// … și până la capetele construcției
    tb: f64,
    /// distanțele până la marginea de jos / de sus a feței, pe pantă (doar la vânt în lungul streșinii)
    low: f64,
    high: f64,
}

/// Zona peretelui cu cosinusul `c` între normala exterioară și vânt, la distanța `sb` de marginea
/// din vânt a construcției (Fig. 4.5).
fn wall_zone(c: f64, sb: f64, e: f64) -> WallZone {
    if c < -0.7 {
        WallZone::D
    } else if c > 0.7 {
        WallZone::E
    } else if sb < e / 5.0 {
        WallZone::A
    } else if sb < e {
        WallZone::B
    } else {
        WallZone::C
    }
}

fn spot(f: &Face, kind: RoofType, w: P, e: f64, upstream: bool, a: &Around) -> Spot {
    use CpeTable as T;
    use RoofZone::*;
    let r = |t, z, p| Spot::Roof(t, TableZone::of(z), p);
    let c = dot(f.down, w);
    if f.wall {
        return Spot::Wall(wall_zone(c, a.sb, e));
    }
    let fgh = |t: CpeTable, p: Part| {
        let z = if a.s < e / 10.0 {
            if a.t < e / 4.0 {
                F
            } else {
                G
            }
        } else {
            H
        };
        r(t, z, p)
    };
    if f.slope < 5.0 {
        return if a.sb < e / 10.0 {
            r(T::Flat, if a.tb < e / 4.0 { F } else { G }, Part::Fixed)
        } else if a.sb < e / 2.0 {
            r(T::Flat, H, Part::Fixed)
        } else {
            r(T::Flat, I, Part::Rear)
        };
    }
    let (windward, leeward) = (c < -0.7, c > 0.7);
    // vânt în lungul streșinii: F la streașină, G, H până la e/2, I
    let along = |t: CpeTable, eave: f64| {
        if a.s < e / 10.0 {
            r(t, if eave < e / 4.0 { F } else { G }, Part::Fixed)
        } else {
            r(t, if a.s < e / 2.0 { H } else { I }, Part::Fixed)
        }
    };
    match kind {
        RoofType::Flat => r(T::Flat, H, Part::Fixed),
        RoofType::Mono if windward => fgh(T::Mono0, Part::Front),
        RoofType::Mono if leeward => fgh(T::Mono180, Part::Fixed),
        RoofType::Mono => {
            if a.s < e / 10.0 && a.high < e / 4.0 && a.high <= a.low {
                Spot::Roof(T::Mono90, TableZone::FUp, Part::Fixed)
            } else {
                along(T::Mono90, a.low)
            }
        }
        RoofType::Duo if windward => fgh(T::Duo0, Part::Front),
        RoofType::Duo if leeward => r(T::Duo0, if a.s < e / 10.0 { J } else { I }, Part::Rear),
        RoofType::Duo => along(T::Duo90, a.low),
        RoofType::Trough if windward || leeward => {
            if upstream {
                fgh(T::Trough0, Part::Front)
            } else {
                r(T::Trough0, if a.s < e / 10.0 { J } else { I }, Part::Rear)
            }
        }
        RoofType::Trough => along(T::Trough90, a.high),
        RoofType::Hipped if windward => fgh(T::Hipped, Part::Front),
        RoofType::Hipped if leeward => {
            let z = if a.t < e / 10.0 || (!f.ridge && a.s < e / 10.0) {
                J
            } else if a.s < e / 10.0 {
                K
            } else {
                I
            };
            r(T::Hipped, z, Part::Fixed)
        }
        RoofType::Hipped => {
            let z = if a.s < e / 10.0 {
                L
            } else if f.ridge && a.sb > e / 2.0 {
                N
            } else {
                M
            };
            r(T::Hipped, z, Part::Fixed)
        }
    }
}

/// Aria pe (purtătoare, interval, zonă), pentru o față și o direcție.
struct Bucket<Z> {
    k: usize,
    bin: usize,
    zone: Z,
    a: f64,
}

fn bucketize<Z: Copy + PartialEq>(
    tr: &Tributary,
    mut zone: impl FnMut(&Cell) -> Z,
) -> Vec<Bucket<Z>> {
    bucketize_part(tr, |c| Some((zone(c), 1.0)))
}

/// La fel, dar numai cu partea dată din fiecare celulă.
fn bucketize_part<Z: Copy + PartialEq>(
    tr: &Tributary,
    mut zone: impl FnMut(&Cell) -> Option<(Z, f64)>,
) -> Vec<Bucket<Z>> {
    let mut slots: Vec<Vec<(Z, f64)>> = vec![Vec::new(); tr.carriers.len() * BINS];
    for c in &tr.cells {
        let Some((z, part)) = zone(c) else { continue };
        let s = &mut slots[c.k * BINS + c.bin];
        // vântul nu apasă pe golurile fără fereastră
        let a = c.a * part * (1.0 - c.open[1]);
        match s.iter_mut().find(|x| x.0 == z) {
            Some(x) => x.1 += a,
            None => s.push((z, a)),
        }
    }
    slots
        .into_iter()
        .enumerate()
        .flat_map(|(q, v)| {
            v.into_iter().map(move |(zone, a)| Bucket {
                k: q / BINS,
                bin: q % BINS,
                zone,
                a,
            })
        })
        .collect()
}

/// Un caz de vânt în lucru: forțele pe (față, purtătoare, interval) se adună, apoi devin încărcări.
struct Builder<'a> {
    faces: &'a [Face<'a>],
    f: Vec<Vec<V3>>,
}

impl<'a> Builder<'a> {
    fn new(faces: &'a [Face<'a>]) -> Self {
        Self {
            f: faces
                .iter()
                .map(|f| vec![[0.0; 3]; f.tr.carriers.len() * BINS])
                .collect(),
            faces,
        }
    }
    fn add(&mut self, face: usize, k: usize, bin: usize, force: V3) {
        let s = &mut self.f[face][k * BINS + bin];
        *s = add3(*s, force);
    }
    fn is_zero(&self) -> bool {
        self.f
            .iter()
            .flatten()
            .all(|v| v.iter().all(|x| x.abs() < 1e-12))
    }
    fn finish(self) -> (LoadCase, Vec<DrawnLoad>) {
        let mut case = LoadCase::default();
        let mut drawn = Vec::new();
        for (f, v) in self.faces.iter().zip(&self.f) {
            for (q, t) in v.iter().enumerate() {
                if norm3(*t) > 1e-12 {
                    f.tr.push(q / BINS, q % BINS, *t, &mut case, &mut drawn);
                }
            }
        }
        (case, drawn)
    }
}

/// Normala feței spre interior (sensul unei presiuni pozitive pe exterior).
fn inward(f: &Face) -> V3 {
    if f.wall {
        // componenta orizontală după normala exterioară aleasă
        let n = f.tr.pl.n;
        if n[0] * f.down[0] + n[1] * f.down[1] > 0.0 {
            scale3(n, -1.0)
        } else {
            n
        }
    } else {
        scale3(f.tr.pl.n, -1.0)
    }
}

/// Fețele cu vânt și liniile de perete ale structurii.
fn wind_faces<'a>(
    inp: &Structure3dInput,
    trs: &'a [(usize, Tributary)],
) -> (Vec<Face<'a>>, overhang::WallLines) {
    let mut fs = faces(inp, trs);
    let lines = overhang::WallLines::new(inp, &fs);
    fs.retain(|f| {
        inp.surfaces[f.si]
            .loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Wind { .. }))
    });
    (fs, lines)
}

/// Streșinile pe care s-a pus vânt pe dedesubt (pentru afișare).
pub(crate) fn overhang_info(
    inp: &Structure3dInput,
    trs: &[(usize, Tributary)],
) -> Vec<OverhangInfo> {
    match (inp.wind_zones, inp.wind) {
        (Some(z), Some(_)) if matches!(z.kind, WindKind::Enclosed { .. }) => {
            let (fs, lines) = wind_faces(inp, trs);
            let edges = overhang::edges(inp, &fs, &lines, z.overhang, &mut Vec::new());
            overhang::info(&fs, &edges)
        }
        _ => Vec::new(),
    }
}

pub(crate) fn wind_cases(
    inp: &Structure3dInput,
    trs: &[(usize, Tributary)],
    warnings: &mut Vec<String>,
) -> Vec<Generated> {
    let (Some(zones), Some(site)) = (inp.wind_zones, wind_site(inp)) else {
        return Vec::new();
    };
    let base = wind_base(inp);
    let Some(&b0) = base.first() else {
        return Vec::new();
    };
    let (fs, lines) = wind_faces(inp, trs);
    if fs.iter().all(|f| f.tr.cells.is_empty()) {
        return Vec::new();
    }
    let (u, v) = axes(&fs);
    let dirs: [P; 4] = [u, v, neg(u), neg(v)];
    let kind = roof_type(&fs, &dirs);
    let q = site.design_qp();
    let group = inp.actions[b0]
        .exclusive_group
        .clone()
        .unwrap_or_else(|| "vânt".into());
    let action = |name: String| Action {
        name,
        kind: ActionKind::Wind,
        duration: inp.actions[b0].duration,
        exclusive_group: Some(group.clone()),
    };
    let ctx = WindCtx {
        inp,
        fs: &fs,
        dirs,
        kind,
        site,
        q,
        area: zones.area,
    };
    let list = match zones.kind {
        WindKind::Enclosed { dominant } => {
            let eaves = overhang::edges(inp, &fs, &lines, zones.overhang, warnings);
            ctx.enclosed(dominant, &eaves, warnings)
        }
        WindKind::Canopy { obstruction } => ctx.canopy(obstruction, warnings),
    };
    list.into_iter()
        .map(|(name, case, drawn)| Generated {
            action: action(name),
            base: base.clone(),
            case,
            drawn,
        })
        .collect()
}

struct WindCtx<'a> {
    inp: &'a Structure3dInput,
    fs: &'a [Face<'a>],
    dirs: [P; 4],
    kind: RoofType,
    site: WindSite,
    /// γIw·qp [kN/m²]
    q: f64,
    area: Option<f64>,
}

type NamedCase = (String, LoadCase, Vec<DrawnLoad>);

/// La copertine: zonele suprapuse într-un punct (biți A B C D) și, pe cele patru direcții, dacă
/// punctul e în jumătatea din vânt
type CanopySpot = (u8, [bool; 4]);
/// cp,net pe (fața, punct)
type CanopyCp<'a> = &'a dyn Fn(usize, &CanopySpot) -> f64;

impl WindCtx<'_> {
    fn plan(&self, f: &Face, c: &Cell) -> P {
        let p = f.tr.pl.to3(c.p);
        [p[0], p[1]]
    }

    fn enclosed(
        &self,
        dominant: Option<Side>,
        eaves: &[Vec<overhang::Edge>],
        warnings: &mut Vec<String>,
    ) -> Vec<NamedCase> {
        let h = self.site.z_e;
        let mut out = Vec::new();
        let areas: Vec<Vec<f64>> = self
            .fs
            .iter()
            .map(|f| loaded_areas(self.inp, f.tr))
            .collect();
        // distanțele până la marginile feței pe u și v (o dată pe celulă): [−u, +u, −v, +v]
        let mut buf = Vec::new();
        let runs: Vec<Vec<[f64; 4]>> = self
            .fs
            .iter()
            .map(|f| {
                f.tr.cells
                    .iter()
                    .map(|c| {
                        if f.wall {
                            return [0.0; 4];
                        }
                        let p = self.plan(f, c);
                        let a = run(self.fs, f.group, p, self.dirs[0], &mut buf);
                        let b = run(self.fs, f.group, p, self.dirs[1], &mut buf);
                        [a.0, a.1, b.0, b.1]
                    })
                    .collect()
            })
            .collect();
        for (wi, &w) in self.dirs.iter().enumerate() {
            let cross = self.dirs[(wi + 1) % 4];
            let (a0, a1) = extent(self.fs, w);
            let (c0, c1) = extent(self.fs, cross);
            let (d, b) = (a1 - a0, c1 - c0);
            let e = b.min(2.0 * h);
            // panta apei din vânt dă coeficienții la patru pante (Tabel 4.5, nota 3)
            let (sa, st) = self
                .fs
                .iter()
                .filter(|f| !f.wall && f.slope >= 5.0 && dot(f.down, w) < -0.7)
                .fold((0.0, 0.0), |x, f| {
                    (x.0 + f.tr.area * f.slope, x.1 + f.tr.area)
                });
            let alpha_w = (st > 0.0).then(|| sa / st);
            let alpha_of = |f: &Face| {
                if self.kind == RoofType::Hipped {
                    alpha_w.unwrap_or(f.slope)
                } else {
                    f.slope
                }
            };
            let mid = 0.5 * (a0 + a1);
            let buckets: Vec<Vec<Bucket<Spot>>> = self
                .fs
                .iter()
                .zip(&runs)
                .map(|(f, rn)| {
                    let upstream = dot(f.centroid, w) < mid;
                    let mut i = 0;
                    // marginea de jos a feței e spre +cross?
                    let low_plus = dot(f.down, cross) > 0.0;
                    bucketize(f.tr, |c| {
                        let r = rn[i];
                        i += 1;
                        let p = self.plan(f, c);
                        let (back, left, right) = match wi {
                            0 => (r[0], r[2], r[3]),
                            1 => (r[2], r[1], r[0]),
                            2 => (r[1], r[3], r[2]),
                            _ => (r[3], r[0], r[1]),
                        };
                        // `right` = spre +cross
                        let (low, high) = if low_plus {
                            (right, left)
                        } else {
                            (left, right)
                        };
                        let y = dot(p, cross);
                        let ar = Around {
                            s: back,
                            sb: dot(p, w) - a0,
                            t: left.min(right),
                            tb: (y - c0).min(c1 - y),
                            low,
                            high,
                        };
                        spot(f, self.kind, w, e, upstream, &ar)
                    })
                })
                .collect();
            // fața de jos a streșinilor: zona de perete de lângă ele (4.2.1(4)); la colț, unde se
            // întâlnesc doi pereți, cel cu presiunea mai mare (ridică mai mult)
            let under: Vec<Vec<Bucket<WallZone>>> = self
                .fs
                .iter()
                .enumerate()
                .map(|(fi, f)| {
                    if eaves[fi].is_empty() {
                        return Vec::new();
                    }
                    let (pl, c) = (&f.tr.pl, f.tr.cell);
                    let half = [
                        [0.5 * c[0] * pl.u[0], 0.5 * c[0] * pl.u[1]],
                        [0.5 * c[1] * pl.v[0], 0.5 * c[1] * pl.v[1]],
                    ];
                    bucketize_part(f.tr, |c| {
                        let p = self.plan(f, c);
                        overhang::cover(self.fs, fi, &eaves[fi], p, half)
                            .map(|(out, part)| (wall_zone(dot(out, w), dot(p, w) - a0, e), part))
                            .max_by(|x, y| {
                                let c = |z| wall_cpe(z, h / d.max(0.1), 10.0);
                                c(x.0).total_cmp(&c(y.0))
                            })
                    })
                })
                .collect();
            let cpe = |fi: usize, k: usize, s: Spot, front_pos: bool, rear_pos: bool| -> f64 {
                let f = &self.fs[fi];
                let area = self.area.unwrap_or(areas[fi][k]);
                match s {
                    Spot::Wall(z) => wall_cpe(z, h / d.max(0.1), area),
                    Spot::Roof(t, z, part) => {
                        let c = table_cpe(t, z, alpha_of(f), area);
                        let pos = match part {
                            Part::Front => front_pos,
                            Part::Rear => rear_pos,
                            Part::Fixed => false,
                        };
                        if pos {
                            c.cpe_pos
                        } else {
                            c.cpe_neg
                        }
                    }
                }
            };
            let differs = |part: Part| {
                buckets.iter().enumerate().any(|(fi, bs)| {
                    bs.iter().any(|b| {
                        matches!(b.zone, Spot::Roof(_, _, p) if p == part)
                            && (cpe(fi, b.k, b.zone, true, true)
                                - cpe(fi, b.k, b.zone, false, false))
                            .abs()
                                > 1e-9
                    })
                })
            };
            let (fp, rp) = (differs(Part::Front), differs(Part::Rear));
            // presiunea interioară
            let cpis: Vec<f64> = match dominant {
                Some(side) => {
                    let c = dot(side.outward(), w);
                    let z = if c < -0.7 {
                        WallZone::D
                    } else if c > 0.7 {
                        WallZone::E
                    } else {
                        WallZone::A
                    };
                    vec![0.9 * wall_cpe(z, h / d.max(0.1), 10.0)]
                }
                None if self.site.internal_pressure => vec![0.2, -0.3],
                None => vec![0.0],
            };
            let two = cpis.len() == 2;
            let mut signs = vec![(false, false)];
            if fp {
                signs.push((true, false));
            }
            if rp {
                signs.push((false, true));
            }
            if fp && rp {
                signs.push((true, true));
            }
            for (sf, sr) in signs {
                for &cpi in &cpis {
                    // cu ambele presiuni interioare, doar perechile care pot fi determinante
                    if two && (fp || rp) {
                        let skip = match (sf, sr) {
                            (false, false) => cpi < 0.0,
                            (true, false) => false,
                            _ => cpi > 0.0,
                        };
                        if skip {
                            continue;
                        }
                    }
                    // cu sucțiune interioară, sau cu presiune pe o apă, e o ipoteză de apăsare
                    let uplift = !(cpi < 0.0 || cpi == 0.0 && (sf || sr));
                    let mut bl = Builder::new(self.fs);
                    for (fi, bs) in buckets.iter().enumerate() {
                        let n = inward(&self.fs[fi]);
                        for b in bs {
                            let p = self.q * (cpe(fi, b.k, b.zone, sf, sr) - cpi);
                            bl.add(fi, b.k, b.bin, scale3(n, p * b.a));
                        }
                        for b in &under[fi] {
                            // presiunea de pe perete în locul celei interioare
                            let c = cpe(fi, b.k, Spot::Wall(b.zone), sf, sr);
                            let p = self.q * (cpi - soffit_used(c, uplift));
                            bl.add(fi, b.k, b.bin, scale3(n, p * b.a));
                        }
                    }
                    if bl.is_zero() {
                        continue;
                    }
                    let sign = |x: bool| if x { "+" } else { "−" };
                    let mut name = format!("W{}", dir_label(w));
                    if fp || rp {
                        name += &format!(" ({}/{})", sign(sf), sign(sr));
                    }
                    if two || dominant.is_some() {
                        name += &format!(" cpi {}", signed(cpi));
                    }
                    let (c, dr) = bl.finish();
                    out.push((name, c, dr));
                }
            }
        }
        if self
            .fs
            .iter()
            .any(|f| !f.wall && f.slope > 5.0 && f.slope < 75.0)
            && self.kind == RoofType::Hipped
            && self.fs.iter().filter(|f| !f.wall).count() > 4
        {
            warnings.push("Vântul: acoperișul are mai mult de patru ape sau dolii; CR 1-1-4 nu are zone pentru el, așa că fiecare apă a primit zonele de la acoperișul în patru ape (Tabel 4.5).".into());
        }
        out
    }

    fn canopy(&self, obstruction: Option<f64>, warnings: &mut Vec<String>) -> Vec<NamedCase> {
        let fs = self.fs;
        let (roof, sgn) = match self.kind {
            RoofType::Flat | RoofType::Mono => (CanopyRoof::Monopitch, 1.0),
            RoofType::Trough => (CanopyRoof::Duopitch, -1.0),
            RoofType::Duo | RoofType::Hipped => (CanopyRoof::Duopitch, 1.0),
        };
        if self.kind == RoofType::Hipped {
            warnings.push("Vântul: CR 1-1-4 4.3 nu are tabel pentru copertine cu mai mult de două ape; am folosit cp,net de la două ape (Tabel 4.7) pe fiecare apă, cu cazuri de încărcare doar pe jumătatea din vânt.".into());
        }
        if fs
            .iter()
            .any(|f| !f.wall && f.slope > CANOPY_MAX_SLOPE + 0.5)
        {
            warnings.push(format!("Vântul: tabelele pentru copertine se opresc la panta de {CANOPY_MAX_SLOPE}°; la panta mai mare am folosit valorile de la {CANOPY_MAX_SLOPE}°."));
        }
        if fs.iter().any(|f| f.wall) {
            warnings.push("Vântul: la copertine, suprafețele verticale nu primesc vânt pe zone. Dacă structura are pereți, alege „închisă”.".into());
        }
        let mut buf = Vec::new();
        // zonele fiecărei celule, ca mască de biți A B C D (la suprapuneri se ia cea mai defavorabilă)
        let masks: Vec<Vec<Bucket<CanopySpot>>> = fs
            .iter()
            .map(|f| {
                let qd = quadrant(f.down, &self.dirs);
                let (e0, e1) = extent(fs, self.dirs[qd]);
                let (g0, g1) = extent(fs, self.dirs[(qd + 1) % 4]);
                let (d, b) = (e1 - e0, g1 - g0);
                bucketize(f.tr, |c| {
                    let p = self.plan(f, c);
                    // jumătatea din vânt, pe cele patru direcții
                    let half: [bool; 4] = std::array::from_fn(|k| {
                        let (a0, a1) = extent_cached(k, (e0, e1), (g0, g1), qd);
                        dot(p, self.dirs[k]) < 0.5 * (a0 + a1)
                    });
                    if f.wall {
                        return (0, half);
                    }
                    let (up, low) = run(fs, f.group, p, f.down, &mut buf);
                    let across = [-f.down[1], f.down[0]];
                    let (l, r) = run(fs, f.group, p, across, &mut buf);
                    let edge = d / 10.0;
                    let mut m = 0u8;
                    match self.kind {
                        RoofType::Flat | RoofType::Mono => {
                            if low < edge || up < edge {
                                m |= 4;
                            }
                        }
                        RoofType::Trough => {
                            if up < edge {
                                m |= 4;
                            }
                            if low < edge {
                                m |= 8;
                            }
                        }
                        RoofType::Duo | RoofType::Hipped => {
                            if low < edge {
                                m |= 4;
                            }
                            if up < edge {
                                m |= 8;
                            }
                        }
                    }
                    if self.kind != RoofType::Hipped && l.min(r) < b / 10.0 {
                        m |= 2;
                    }
                    (if m == 0 { 1 } else { m }, half)
                })
            })
            .collect();
        let cp = |f: &Face, mask: u8, max: bool| {
            [CanopyZone::A, CanopyZone::B, CanopyZone::C, CanopyZone::D]
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, z)| {
                    let c = canopy_cp(roof, *z, sgn * f.slope, obstruction);
                    if max {
                        c.max
                    } else {
                        -c.min
                    }
                })
                .fold(0.0, f64::max)
                * if max { 1.0 } else { -1.0 }
        };
        let bare = self.bare_bars();
        let mut out = Vec::new();
        let mut emit = |name: String, k: usize, p: CanopyCp| {
            let w = self.dirs[k];
            let mut bl = Builder::new(fs);
            for (fi, bs) in masks.iter().enumerate() {
                if fs[fi].wall {
                    continue;
                }
                let n = inward(&fs[fi]);
                for b in bs {
                    // frecarea pe ambele fețe, în direcția vântului
                    let fr = 2.0 * CANOPY_FRICTION * self.q * b.a;
                    bl.add(
                        fi,
                        b.k,
                        b.bin,
                        add3(
                            scale3(n, self.q * p(fi, &b.zone) * b.a),
                            [w[0] * fr, w[1] * fr, 0.0],
                        ),
                    );
                }
            }
            let (mut case, mut drawn) = bl.finish();
            self.bar_wind(&bare, w, &mut case, &mut drawn);
            out.push((name, case, drawn));
        };
        let tag = |max: bool| if max { "apăsare" } else { "ridicare" };
        for k in 0..4 {
            let l = dir_label(self.dirs[k]);
            for max in [true, false] {
                emit(format!("W{l} {}", tag(max)), k, &|fi, z| {
                    cp(&fs[fi], z.0, max)
                });
            }
            for max in [true, false] {
                match self.kind {
                    RoofType::Mono | RoofType::Flat => {
                        // cf cu centrul de presiune la d/4: rezultanta pe jumătatea din vânt
                        let along = fs.iter().any(|f| {
                            self.kind == RoofType::Flat || dot(f.down, self.dirs[k]).abs() > 0.7
                        });
                        if along {
                            emit(format!("W{l} {}, la d/4", tag(max)), k, &|fi, z| {
                                let c = canopy_cf(roof, fs[fi].slope, obstruction);
                                if z.1[k] {
                                    2.0 * if max { c.max } else { c.min }
                                } else {
                                    0.0
                                }
                            });
                        }
                    }
                    _ => {
                        // doar apele din vânt încărcate, celelalte fără încărcare
                        let on = |f: &Face| {
                            let c = dot(f.down, self.dirs[k]) * sgn;
                            c < -0.3
                        };
                        if fs.iter().any(on) {
                            emit(format!("W{l} {}, o parte", tag(max)), k, &|fi, z| {
                                if on(&fs[fi]) {
                                    cp(&fs[fi], z.0, max)
                                } else {
                                    0.0
                                }
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Barele care nu stau în planul unei suprafețe cu vânt (stâlpi, grinzi, contrafișe…).
    fn bare_bars(&self) -> Vec<usize> {
        let mut covered = vec![false; self.inp.bars.len()];
        for f in self.fs {
            for k in bars_in_surface(self.inp, &f.tr.pl, &f.tr.poly) {
                covered[k] = true;
            }
            for &k in &f.tr.carriers {
                covered[k] = true;
            }
        }
        (0..covered.len()).filter(|&k| !covered[k]).collect()
    }

    /// Vântul pe barele descoperite: q = cf·γIw·qp·(lățimea văzută din vânt), cu componenta vântului
    /// perpendiculară pe bară; fără adăpostirea dintre bare.
    fn bar_wind(&self, bars: &[usize], w: P, case: &mut LoadCase, drawn: &mut Vec<DrawnLoad>) {
        let w3 = [w[0], w[1], 0.0];
        for &k in bars {
            let b = &self.inp.bars[k];
            let (pi, pj) = (self.inp.nodes[b.i].v(), self.inp.nodes[b.j].v());
            let l = norm3(sub3(pj, pi));
            let Some(g) = self.inp.sections.get(b.section) else {
                continue;
            };
            let r = wc_frame3d::axes(pi, pj, b.roll_deg);
            let perp = sub3(w3, scale3(r[0], dot3(w3, r[0])));
            let s = norm3(perp);
            if s < 1e-3 || l < 1e-6 {
                continue;
            }
            let n = scale3(perp, 1.0 / s);
            let sec = g.design().section;
            let (bw, bh) = (
                g.overall_b() / 1000.0,
                wc_common::units::in_mm(sec.h) / 1000.0,
            );
            let width = bw * dot3(n, r[2]).abs() + bh * dot3(n, r[1]).abs();
            let q = scale3(n, BAR_CF * self.q * s * s * width);
            for (c, dir) in [(0usize, Dir::X), (1, Dir::Y), (2, Dir::Z)] {
                if q[c].abs() > 1e-9 {
                    case.bar_loads.push(BarLoad {
                        bar: k,
                        q1: q[c],
                        q2: q[c],
                        a: 0.0,
                        b: None,
                        dir,
                        projected: false,
                    });
                }
            }
            drawn.push(DrawnLoad {
                bar: k,
                a: 0.0,
                b: l,
                q,
            });
        }
    }
}

/// Întinderea pe direcția `k` din cele calculate pe direcția `qd` a feței și pe perpendiculara ei.
fn extent_cached(k: usize, along: (f64, f64), across: (f64, f64), qd: usize) -> (f64, f64) {
    match (k + 4 - qd) % 4 {
        0 => along,
        1 => across,
        2 => (-along.1, -along.0),
        _ => (-across.1, -across.0),
    }
}

fn signed(x: f64) -> String {
    let s = format!("{:.2}", x.abs()).replace('.', ",");
    let s = s.trim_end_matches('0').trim_end_matches(',');
    format!("{}{s}", if x < 0.0 { "−" } else { "+" })
}

// ---------- zăpada ----------

/// O dolie: muchia comună a două fețe care coboară amândouă spre ea.
struct Valley {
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

// ---------- seismul ----------

/// Rezumatul seismului.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SeismicInfo {
    /// W = Σ G + Σ ψ2·Q [kN]
    pub weight: f64,
    pub coefficient: f64,
    /// Fb = c·W [kN]
    pub base_shear: f64,
}

/// Un element de masă: încărcare verticală liniar distribuită pe un interval de bară, sau o forță.
enum Mass {
    Line {
        bar: usize,
        a: f64,
        b: f64,
        q1: f64,
        q2: f64,
    },
    Node {
        node: usize,
        f: f64,
    },
    Point {
        bar: usize,
        at: f64,
        f: f64,
    },
}

/// Forțele seismice din masele cazurilor `cases` (câte unul pe acțiune a proiectului).
pub(crate) fn seismic_cases(
    inp: &Structure3dInput,
    cases: &[LoadCase],
    warnings: &mut Vec<String>,
) -> (Vec<Generated>, Option<SeismicInfo>) {
    let Some(site) = inp.seismic else {
        return (Vec::new(), None);
    };
    let mut masses: Vec<Mass> = Vec::new();
    for (a, c) in inp.actions.iter().zip(cases) {
        let psi = if a.kind.is_permanent() {
            1.0
        } else if a.kind.is_seismic() {
            0.0
        } else {
            a.kind.psi().psi2
        };
        if psi == 0.0 {
            continue;
        }
        for l in c.bar_loads.iter().filter(|l| l.dir == Dir::Z) {
            let b = &inp.bars[l.bar];
            let (pi, pj) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
            let len = norm3(sub3(pj, pi));
            let k = if l.projected {
                (pj[0] - pi[0]).hypot(pj[1] - pi[1]) / len.max(1e-9)
            } else {
                1.0
            };
            let (q1, q2) = ((-l.q1 * psi * k).max(0.0), (-l.q2 * psi * k).max(0.0));
            if q1 + q2 > 0.0 {
                masses.push(Mass::Line {
                    bar: l.bar,
                    a: l.a.clamp(0.0, len),
                    b: l.b.unwrap_or(len).clamp(0.0, len),
                    q1,
                    q2,
                });
            }
        }
        for p in c.bar_points.iter().filter(|p| p.dir == Dir::Z && p.f < 0.0) {
            masses.push(Mass::Point {
                bar: p.bar,
                at: p.at,
                f: -p.f * psi,
            });
        }
        for n in c.node_loads.iter().filter(|n| n.f[2] < 0.0) {
            masses.push(Mass::Node {
                node: n.node,
                f: -n.f[2] * psi,
            });
        }
    }
    let at = |bar: usize, x: f64| {
        let b = &inp.bars[bar];
        let (pi, pj) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
        let l = norm3(sub3(pj, pi)).max(1e-9);
        add3(pi, scale3(sub3(pj, pi), x / l))
    };
    // (greutatea, poziția) pe fiecare element
    let lumped: Vec<(f64, V3)> = masses
        .iter()
        .map(|m| match *m {
            Mass::Line { bar, a, b, q1, q2 } => {
                let f = 0.5 * (q1 + q2) * (b - a);
                let x = if q1 + q2 > 0.0 {
                    a + (b - a) * (q1 + 2.0 * q2) / (3.0 * (q1 + q2))
                } else {
                    a
                };
                (f, at(bar, x))
            }
            Mass::Point { bar, at: x, f } => (f, at(bar, x)),
            Mass::Node { node, f } => (f, inp.nodes[node].v()),
        })
        .collect();
    let w: f64 = lumped.iter().map(|m| m.0).sum();
    if w <= 1e-9 {
        return (Vec::new(), None);
    }
    let c = site.coefficient();
    let fb = c * w;
    let z0 = inp
        .supports
        .iter()
        .filter_map(|s| inp.nodes.get(s.node))
        .map(|n| n.z)
        .chain(inp.walls.iter().map(|w| w.z))
        .fold(f64::MAX, f64::min);
    let z_min = lumped.iter().map(|m| m.1[2]).fold(f64::MAX, f64::min);
    let z0 = if z0.is_finite() && z0 < f64::MAX {
        z0.min(z_min)
    } else {
        z_min
    };
    let szw: f64 = lumped.iter().map(|m| m.0 * (m.1[2] - z0)).sum();
    // toate masele la aceeași cotă: distribuție uniformă
    let eta = move |p: V3| {
        if szw > 1e-6 * w {
            (p[2] - z0) * w / szw
        } else {
            1.0
        }
    };
    // excentricitatea accidentală: factor liniar (1 + τ·(y − yc)) cu momentul F·0,05·L
    let tors = |ax: usize| {
        let sf: f64 = lumped.iter().map(|m| m.0 * eta(m.1)).sum();
        let yc = lumped.iter().map(|m| m.0 * eta(m.1) * m.1[ax]).sum::<f64>() / sf;
        let i2 = lumped
            .iter()
            .map(|m| m.0 * eta(m.1) * (m.1[ax] - yc).powi(2))
            .sum::<f64>()
            / sf;
        let (lo, hi) = lumped.iter().fold((f64::MAX, f64::MIN), |a, m| {
            (a.0.min(m.1[ax]), a.1.max(m.1[ax]))
        });
        let t = if i2 > 1e-6 {
            0.05 * (hi - lo) / i2
        } else {
            0.0
        };
        (yc, t)
    };
    // forța pe X se excentrează pe Y și invers
    let (tx, ty) = (tors(1), tors(0));
    let mut out = Vec::new();
    for main in 0..2 {
        for sm in [1.0, -1.0] {
            for so in [1.0, -1.0] {
                let (fx, fy) = if main == 0 {
                    (sm, 0.3 * so)
                } else {
                    (0.3 * so, sm)
                };
                // semnul excentricității alternează cu direcția secundară
                let g = |p: V3| -> [f64; 2] {
                    let e = c * eta(p);
                    [
                        fx * e * (1.0 + so * tx.1 * (p[1] - tx.0)),
                        fy * e * (1.0 + so * ty.1 * (p[0] - ty.0)),
                    ]
                };
                let mut case = LoadCase::default();
                let mut drawn = Vec::new();
                for m in &masses {
                    match *m {
                        Mass::Line { bar, a, b, q1, q2 } => {
                            let (g1, g2) = (g(at(bar, a)), g(at(bar, b)));
                            for (ax, dir) in [(0, Dir::X), (1, Dir::Y)] {
                                case.bar_loads.push(BarLoad {
                                    bar,
                                    q1: q1 * g1[ax],
                                    q2: q2 * g2[ax],
                                    a,
                                    b: Some(b),
                                    dir,
                                    projected: false,
                                });
                            }
                            drawn.push(DrawnLoad {
                                bar,
                                a,
                                b,
                                q: [
                                    0.5 * (q1 * g1[0] + q2 * g2[0]),
                                    0.5 * (q1 * g1[1] + q2 * g2[1]),
                                    0.0,
                                ],
                            });
                        }
                        Mass::Point { bar, at: x, f } => {
                            let e = g(at(bar, x));
                            for (ax, dir) in [(0, Dir::X), (1, Dir::Y)] {
                                case.bar_points.push(wc_frame3d::BarPoint {
                                    bar,
                                    f: f * e[ax],
                                    at: x,
                                    dir,
                                });
                            }
                        }
                        Mass::Node { node, f } => {
                            let e = g(inp.nodes[node].v());
                            case.node_loads.push(wc_frame3d::NodeLoad {
                                node,
                                f: [f * e[0], f * e[1], 0.0, 0.0, 0.0, 0.0],
                            });
                        }
                    }
                }
                let sg = |x: f64| if x > 0.0 { "+" } else { "−" };
                let name = if main == 0 {
                    format!("E{}X{}0,3Y", sg(sm), sg(so))
                } else {
                    format!("E{}Y{}0,3X", sg(sm), sg(so))
                };
                out.push(Generated {
                    action: Action {
                        name,
                        kind: ActionKind::Seismic,
                        duration: None,
                        exclusive_group: Some("seism".into()),
                    },
                    base: Vec::new(),
                    case,
                    drawn,
                });
            }
        }
    }
    if site.dissipative() {
        warnings.push("Seism: la DCM / DCH îmbinările se verifică separat, cu βsd și γRd (NP 005 4.5.1); structura 3D verifică doar barele.".into());
    }
    (
        out,
        Some(SeismicInfo {
            weight: w,
            coefficient: c,
            base_shear: fb,
        }),
    )
}
