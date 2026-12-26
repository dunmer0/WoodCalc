//! Căpriorul așezat pe pană (vezi `wc_connections::seat`): forțele pe acțiuni, combinate CR 0, și
//! îmbinările de felul ăsta dintr-o structură 3D, grupate pe reazeme identice.

use serde::{Deserialize, Serialize};
use wc_actions::{combinations, Action};
use wc_common::geom::{dot3 as dot, V3};
use wc_common::units::in_mm;
use wc_connections::seat::{
    check_seat, design_seat, SeatCase, SeatForces, SeatMember, SeatPosition, SeatReport, SeatSpec,
};
use wc_connections::{Fastener, FastenerKind};

use crate::joints::critical::{critical_cases, keep_worst};
use crate::structure3d::nodes::{
    bar_name, end_force, extreme_cases, first_order, incident, lay, pick, same_lay, Incident, Lay,
};
use crate::structure3d::{
    analyze_structure3d, surface_carriers, Structure3dAnalysis, Structure3dInput,
};

/// Forțele altui reazem cu aceeași îmbinare, pe aceleași acțiuni.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatForceSet {
    pub name: String,
    pub forces: Vec<SeatForces>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatAnalysisInput {
    pub spec: SeatSpec,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Valori caracteristice, pe acțiuni
    #[serde(default)]
    pub forces: Vec<SeatForces>,
    #[serde(default)]
    pub others: Vec<SeatForceSet>,
    /// Ipoteze de calcul date direct
    #[serde(default)]
    pub direct: Vec<SeatCase>,
}

fn cases_of(inp: &SeatAnalysisInput) -> Vec<SeatCase> {
    let mut out = Vec::new();
    let sets = std::iter::once(("", &inp.forces))
        .chain(inp.others.iter().map(|o| (o.name.as_str(), &o.forces)));
    for (set, forces) in sets {
        let n = inp.actions.len().min(forces.len());
        if n == 0 {
            continue;
        }
        for c in combinations::uls(&inp.actions[..n]) {
            let mut f = SeatForces::default();
            for (k, x) in c.factors.iter().zip(forces) {
                f = f.plus(x, *k);
            }
            out.push(SeatCase {
                name: if set.is_empty() {
                    c.name
                } else {
                    format!("{set} · {}", c.name)
                },
                duration: c.duration,
                forces: f,
            });
        }
    }
    out.extend(inp.direct.iter().cloned());
    out
}

pub fn analyze_seat(inp: &SeatAnalysisInput) -> SeatReport {
    let mut r = check_seat(&inp.spec, &cases_of(inp));
    keep_worst(&mut r.cases, &mut r.governing, &mut r.notes, |c| {
        c.max_utilization
    });
    r
}

/// Dimensionează îmbinarea cu tijele din listă (de la cea mai mică la cea mai mare).
pub fn size_seat(inp: &SeatAnalysisInput, fasteners: &[Fastener]) -> SeatSpec {
    let cases = cases_of(inp);
    let efforts: Vec<_> = cases
        .iter()
        .map(|c| (c.duration, c.forces.row().to_vec()))
        .collect();
    let mut few: Vec<SeatCase> = critical_cases(&efforts)
        .into_iter()
        .map(|k| cases[k].clone())
        .collect();
    let mut best = design_seat(&inp.spec, &few, fasteners);
    // dacă o ipoteză lăsată deoparte hotărăște, intră și ea în căutare
    for _ in 0..4 {
        let ok = check_seat(&best, &few).max_utilization <= 1.0;
        let all = check_seat(&best, &cases);
        let Some(worst) = all.governing.filter(|_| ok && all.max_utilization > 1.0) else {
            break;
        };
        few.push(cases[worst].clone());
        best = design_seat(&inp.spec, &few, fasteners);
    }
    best
}

/// Un reazem de căprior din structură.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatPlace {
    pub node: usize,
    /// Normala planului vertical al căpriorului; u = z × n e orizontală, spre streașină
    pub normal: V3,
    /// Ca la celelalte îmbinări (piesele nu se rotesc în plan)
    pub turn: f64,
    /// Barele căpriorului (două dacă trece peste pană)
    pub bars: Vec<usize>,
    /// Căprior din planul unui cadru cu popă: capătul lui trebuie să poată luneca pe pană
    #[serde(default)]
    pub frame: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatLoads {
    pub places: Vec<SeatPlace>,
    /// Pe acțiuni
    pub forces: Vec<SeatForces>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatGroup {
    pub key: String,
    /// Căpriorul și pana de la primul reazem
    pub names: [String; 2],
    pub input: SeatAnalysisInput,
    pub loads: Vec<SeatLoads>,
    pub notes: Vec<String>,
}

/// Căpriorul (o bară sau două în prelungire) așezat pe o bară orizontală, în nodul dat.
struct Seated {
    parts: Vec<Incident>,
    /// Piesele legate de căprior în planul lui vertical (clește, celălalt căprior): se prind între
    /// ele cu îmbinarea lor, iar pe pană trece doar rezultanta
    tied: Vec<Incident>,
    /// În planul unui cadru cu popă: prinderea trebuie să poată luneca, altfel căpriorul duce coama
    frame: bool,
    purlin: usize,
    /// Căprior de colț: a doua cosoroabă a colțului pe care stă
    corner: Option<usize>,
    /// Orizontal, spre streașină
    out: V3,
    slope: f64,
    position: SeatPosition,
}

/// Căpriorul (cu prelungirile lui) urcă la un capăt sprijinit de o popă sau de un stâlp.
fn propped(inp: &Structure3dInput, x: &Incident) -> bool {
    let (mut at, mut bar, d) = (x.at_i, x.bar, x.d);
    for _ in 0..inp.bars.len() {
        let b = &inp.bars[bar];
        let end = incident(inp, if at { b.j } else { b.i });
        if end.iter().any(|q| q.d[2] < -0.99) {
            return true;
        }
        let Some(next) = end.iter().find(|q| q.bar != bar && dot(q.d, d) > 0.999) else {
            return false;
        };
        (at, bar) = (next.at_i, next.bar);
    }
    false
}

/// Secțiunea barei în planul ei vertical: b pe orizontală, h în plan
fn upright(inp: &Structure3dInput, bar: usize) -> Lay {
    let b = &inp.bars[bar];
    let (a, c) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
    let d = horizontal([c[0] - a[0], c[1] - a[1], 0.0]);
    lay(inp, bar, [-d[1], d[0], 0.0])
}

const PERP: f64 = 0.09; // ≈ 5°

fn horizontal(d: V3) -> V3 {
    let l = d[0].hypot(d[1]).max(1e-12);
    [d[0] / l, d[1] / l, 0.0]
}

/// Căpriorii care stau pe pane în nodul `n`. Un căprior e o bară care poartă o suprafață încărcată,
/// ⟂ în plan pe o bară orizontală care nu poartă ea suprafața; până la 60°. La fel stau și cei
/// din dreptul stâlpilor și al popilor: pana stă pe stâlp, căpriorul pe pană.
fn seated(inp: &Structure3dInput, carriers: &[usize], n: usize) -> Vec<Seated> {
    let inc = incident(inp, n);
    let is_rafter = |x: &Incident| carriers.contains(&x.bar) && x.d[2].abs() < 0.867;
    let mut out: Vec<Seated> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    for x in &inc {
        if !is_rafter(x) || used.contains(&x.bar) {
            continue;
        }
        let h = horizontal(x.d);
        // pana: cea mai lată bară orizontală ⟂ pe căprior
        let purlin = inc
            .iter()
            .filter(|p| {
                !carriers.contains(&p.bar)
                    && inp.bars[p.bar].opn.is_none()
                    && p.d[2].abs() < 0.02
                    && dot(horizontal(p.d), h).abs() < PERP
            })
            .max_by(|a, b| {
                let w = |p: &Incident| {
                    inp.sections.get(inp.bars[p.bar].section).map_or(0.0, |g| {
                        in_mm(upright(inp, p.bar).turn(g.design()).section.b)
                    })
                };
                w(a).total_cmp(&w(b))
            })
            .map(|p| p.bar);
        // la colț: două cosoroabe care pleacă la fel de-o parte și de alta a căpriorului (la foișor
        // poartă și ele o fâșie din acoperiș)
        let ring: Vec<usize> = inc
            .iter()
            .filter(|p| {
                let d = horizontal(p.d);
                let t = dot(d, h);
                p.d[2].abs() < 0.02
                    && t > PERP
                    && t < 0.8
                    && inc.iter().any(|q| {
                        let e = horizontal(q.d);
                        q.bar != p.bar
                            && q.d[2].abs() < 0.02
                            && inp.bars[q.bar].section == inp.bars[p.bar].section
                            && (dot(e, h) - t).abs() < 0.035
                            && (d[0] * h[1] - d[1] * h[0]) * (e[0] * h[1] - e[1] * h[0]) < 0.0
                    })
            })
            .map(|p| p.bar)
            .collect();
        let (purlin, corner) = match (purlin, ring.as_slice()) {
            (Some(p), _) => (p, None),
            (None, [a, b]) if x.d[2] > 0.02 => (*a, Some(*b)),
            _ => continue,
        };
        let across = [-h[1], h[0], 0.0];
        let twin = |a: &Incident, y: &Incident| {
            y.bar != a.bar
                && is_rafter(y)
                && !y.hinged
                && !a.hinged
                && inp.bars[y.bar].section == inp.bars[a.bar].section
                && dot(y.d, a.d) < -0.999
                && same_lay(inp, y.bar, a.bar)
        };
        // ce mai e în planul vertical al căpriorului, în afara stâlpilor și a prelungirii lui
        let plane: Vec<&Incident> = inc
            .iter()
            .filter(|q| q.bar != purlin && q.bar != x.bar && dot(q.d, across).abs() < 0.035)
            .collect();
        // perechea de la coamă nu leagă: fiecare căprior stă pe jumătatea lui de pană
        let linked = plane.iter().any(|q| {
            let mate = is_rafter(q) && x.d[2] < -0.02 && q.d[2] < -0.02;
            q.d[2].abs() <= 0.99 && !mate && !twin(x, q)
        });
        // cadru cu popă: coama stă pe popă, iar grinda transversală rămâne prinsă de stâlp;
        // căpriorul nu trebuie să ducă el coama, deci se așază ca toți ceilalți
        let frame = linked
            && plane.iter().any(|q| q.d[2] < -0.99)
            && plane
                .iter()
                .all(|q| !carriers.contains(&q.bar) || twin(x, q))
            && propped(inp, x);
        let linked = linked && !frame;
        // cine se așază: căpriorul continuu, apoi cel care urcă, apoi piesa orizontală
        let mut group = vec![x];
        if linked {
            group.extend(plane.iter().filter(|q| q.d[2].abs() <= 0.99));
        }
        let rank = |a: &Incident| {
            let kind = if group.iter().any(|y| twin(a, y)) {
                0
            } else if is_rafter(a) && a.d[2] > 1e-3 {
                1
            } else if a.d[2].abs() < 1e-3 {
                2
            } else {
                3
            };
            (kind, (a.d[2].abs() * 1e3) as i64)
        };
        let x = *group.iter().min_by_key(|a| rank(a)).unwrap_or(&x);
        let h = horizontal(x.d);
        let mut parts = vec![x.clone()];
        if let Some(y) = inc.iter().find(|y| twin(x, y)) {
            parts.push(y.clone());
        }
        let tied: Vec<Incident> = group
            .iter()
            .filter(|q| parts.iter().all(|p| p.bar != q.bar))
            .map(|q| (*q).clone())
            .collect();
        used.extend(parts.iter().chain(&tied).map(|p| p.bar));
        // spre streașină: în josul pantei; la căpriorul orizontal, spre afara câmpului
        let down = if x.d[2].abs() < 1e-3 {
            -1.0
        } else {
            -x.d[2].signum()
        };
        let out_dir = [h[0] * down, h[1] * down, 0.0];
        let position = if parts.len() == 2 {
            SeatPosition::Over
        } else if down < 0.0 {
            SeatPosition::Eave
        } else {
            SeatPosition::Top
        };
        out.push(Seated {
            slope: x.d[2].abs().asin().to_degrees(),
            parts,
            tied,
            frame,
            purlin,
            corner,
            out: out_dir,
            position,
        });
    }
    // perechile de la coamă: fiecare pe jumătate din pană
    for i in 0..out.len() {
        let pair = out[i].position == SeatPosition::Top
            && (0..out.len()).any(|j| {
                j != i
                    && matches!(out[j].position, SeatPosition::Top | SeatPosition::Ridge)
                    && dot(out[i].out, out[j].out) < -0.99
            });
        if pair {
            out[i].position = SeatPosition::Ridge;
        }
    }
    out
}

/// Ce rămâne de scos din îmbinările cu plăcuțe ale nodului `n`: barele așezate pe o pană (din toate
/// planele) și cele legate între ele deasupra penei (doar din planele care conțin pana ei).
#[derive(Default)]
pub(crate) struct OnPurlin {
    /// (pana, căpriorii)
    pub alone: Vec<(usize, Vec<usize>)>,
    pub tied: Vec<(usize, Vec<usize>)>,
}

impl OnPurlin {
    pub fn all(&self) -> impl Iterator<Item = &(usize, Vec<usize>)> {
        self.alone.iter().chain(&self.tied)
    }
}

pub(crate) fn on_purlin(inp: &Structure3dInput, carriers: &[usize], n: usize) -> OnPurlin {
    let mut out = OnPurlin::default();
    for s in seated(inp, carriers, n) {
        let bars: Vec<usize> = s.parts.iter().chain(&s.tied).map(|p| p.bar).collect();
        let list = if s.tied.is_empty() {
            &mut out.alone
        } else {
            &mut out.tied
        };
        list.extend(s.corner.map(|c| (c, bars.clone())));
        list.push((s.purlin, bars));
    }
    out
}

fn forces_of(
    inp: &Structure3dInput,
    an: &Structure3dAnalysis,
    s: &Seated,
    mate: Option<&Seated>,
) -> Vec<SeatForces> {
    let purlin = {
        let b = &inp.bars[s.purlin];
        let (a, c) = (inp.nodes[b.i].v(), inp.nodes[b.j].v());
        horizontal([c[0] - a[0], c[1] - a[1], 0.0])
    };
    an.cases
        .iter()
        .map(|case| {
            let on_node = |s: &Seated| {
                s.parts.iter().chain(&s.tied).fold([0.0; 3], |a, x| {
                    let f = end_force(inp, case, x).0;
                    [a[0] + f[0], a[1] + f[1], a[2] + f[2]]
                })
            };
            let f = on_node(s);
            let mut r = SeatForces {
                fv: -f[2],
                fh: dot(f, s.out),
                fl: dot(f, purlin),
                fh_mate: mate.map_or(0.0, |m| dot(on_node(m), m.out)),
                ..Default::default()
            };
            if s.position == SeatPosition::Over {
                let st = |x: &Incident| {
                    let v = &case.bars[x.bar].stations;
                    if x.at_i {
                        v.first()
                    } else {
                        v.last()
                    }
                };
                if let (Some(a), Some(b)) = (st(&s.parts[0]), st(&s.parts[1])) {
                    r.n = if a.n.abs() > b.n.abs() { a.n } else { b.n };
                    // V și M în planul vertical, oricum ar fi rotită secțiunea
                    let roll = |x: &Incident| inp.bars[x.bar].roll_deg.to_radians().sin_cos();
                    let ((sa, ca), (sb, cb)) = (roll(&s.parts[0]), roll(&s.parts[1]));
                    r.v1 = ca * a.vz + sa * a.vy;
                    r.v2 = cb * b.vz + sb * b.vy;
                    r.m = ca * a.my + sa * a.mz;
                }
            }
            r
        })
        .collect()
}

/// Toate reazemele de căpriori ale structurii, grupate: aceleași secțiuni, pantă și poziție.
pub fn structure_seats(inp: &Structure3dInput) -> Result<Vec<SeatGroup>, String> {
    /// Forțe mai apropiate de atât [kN] sunt aceleași
    const SAME: f64 = 0.005;
    let an = analyze_structure3d(&first_order(inp)).map_err(|e| e.to_string())?;
    let carriers = surface_carriers(inp);
    let mut out: Vec<SeatGroup> = Vec::new();
    for n in 0..inp.nodes.len() {
        let here = seated(inp, &carriers, n);
        for (i, s) in here.iter().enumerate() {
            let mate = here
                .iter()
                .enumerate()
                .find(|(j, m)| {
                    *j != i && s.position == SeatPosition::Ridge && dot(m.out, s.out) < -0.99
                })
                .map(|x| x.1);
            let forces = forces_of(inp, &an, s, mate);
            let (rb, pb) = (&inp.bars[s.parts[0].bar], &inp.bars[s.purlin]);
            let (Some(rg), Some(pg)) = (inp.sections.get(rb.section), inp.sections.get(pb.section))
            else {
                return Err("secțiune lipsă".into());
            };
            let (rl, pl) = (upright(inp, s.parts[0].bar), upright(inp, s.purlin));
            let (rd, pd) = (rl.turn(rg.design()), pl.turn(pg.design()));
            let m = |d: &wc_ec5::MemberDesign| SeatMember {
                material: d.material,
                b: in_mm(d.section.b),
                h: in_mm(d.section.h),
            };
            let (rafter, purlin) = (m(&rd), m(&pd));
            let slope = (s.slope * 10.0).round() / 10.0;
            let key = format!(
                "așezat {:?} {:?} {:.0}x{:.0} pe {:?} {:.0}x{:.0} {slope} {:?}{}",
                s.position,
                rafter.material,
                rafter.b,
                rafter.h,
                purlin.material,
                purlin.b,
                purlin.h,
                pd.service_class,
                match (&s.corner, s.tied.is_empty()) {
                    (Some(_), _) => " la colț",
                    (None, true) => "",
                    (None, false) => " legat",
                },
            );
            let place = SeatPlace {
                node: n,
                // u = z × n = out
                normal: [s.out[1], -s.out[0], 0.0],
                turn: 0.0,
                bars: s.parts.iter().chain(&s.tied).map(|p| p.bar).collect(),
                frame: s.frame,
            };
            let Some(g) = out.iter_mut().find(|g| g.key == key) else {
                let half = purlin.b / 2.0;
                let tail = match s.position {
                    SeatPosition::Eave => half + 100.0,
                    SeatPosition::Top => half,
                    SeatPosition::Ridge | SeatPosition::Over => 0.0,
                };
                out.push(SeatGroup {
                    key,
                    names: [bar_name(inp, s.parts[0].bar), bar_name(inp, s.purlin)],
                    input: SeatAnalysisInput {
                        spec: SeatSpec {
                            position: s.position,
                            rafter,
                            purlin,
                            slope_deg: slope,
                            depth: (rafter.h / 5.0).floor(),
                            fastener: Fastener::new(FastenerKind::Screw, 8.0, 280.0, 800.0),
                            count: 1,
                            a2: 0.0,
                            tilt_deg: 0.0,
                            screw_u: if s.position == SeatPosition::Ridge {
                                half / 2.0
                            } else {
                                0.0
                            },
                            tail,
                            k_c90: 1.0,
                            service_class: pd.service_class,
                            anchor: None,
                        },
                        actions: an.actions.clone(),
                        forces: forces.clone(),
                        others: vec![],
                        direct: vec![],
                    },
                    loads: vec![SeatLoads {
                        places: vec![place],
                        forces,
                    }],
                    notes: s
                        .tied
                        .first()
                        .map(|q| format!("{} și {} se prind între ele cu îmbinarea din planul lor vertical; pe pană trece doar rezultanta.", bar_name(inp, s.parts[0].bar), bar_name(inp, q.bar)))
                        .into_iter()
                        .chain(rl.note(&bar_name(inp, s.parts[0].bar), "planul lui vertical"))
                        .chain(pl.note(&bar_name(inp, s.purlin), "planul ei vertical"))
                        .chain(s.corner.map(|_| "Căprior de colț: crestătura stă pe colțul celor două cosoroabe, cu ambele muchii tăiate după ele. În calcul colțul e o pană ⟂ pe căprior, cât lățimea unei cosoroabe, deci rezemarea reală e puțin mai lungă.".to_string()))
                        .chain([
                        "Forțele sunt cele cu care capătul căpriorului apasă, împinge sau trage de pană, pe acțiuni.".into(),
                        "Răsucirea penei de la reazemul excentric nu se verifică aici.".into(),
                    ]).collect(),
                });
                continue;
            };
            let same = |l: &SeatLoads| {
                l.forces.iter().zip(&forces).all(|(a, b)| {
                    let d = a.plus(b, -1.0);
                    [
                        d.fv,
                        d.fh,
                        a.fl.abs() - b.fl.abs(),
                        d.fh_mate,
                        d.n,
                        d.v1,
                        d.v2,
                        d.m,
                    ]
                    .iter()
                    .all(|x| x.abs() < SAME)
                })
            };
            match g.loads.iter_mut().find(|l| same(l)) {
                Some(l) => l.places.push(place),
                None => g.loads.push(SeatLoads {
                    places: vec![place],
                    forces,
                }),
            }
        }
    }
    // o singură listă de acțiuni pe grup: din cazurile generate, extremele reazemelor lui
    for g in &mut out {
        let all: Vec<_> = g
            .loads
            .iter()
            .map(|l| l.forces.iter().map(|f| f.row().to_vec()).collect())
            .collect();
        let keep = extreme_cases(inp.actions.len(), &g.input.actions, &all);
        pick(&mut g.input.actions, &keep);
        pick(&mut g.input.forces, &keep);
        for l in &mut g.loads {
            pick(&mut l.forces, &keep);
        }
    }
    Ok(out)
}
