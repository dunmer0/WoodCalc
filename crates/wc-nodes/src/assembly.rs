//! Piesă metalică liberă (editorul de plăci 3D): plăci plane oarecare în spațiu, sudate între ele,
//! piese de lemn prinse cu tije prin plăci, ancore în beton sub o placă.
//!
//! Modelul:
//! - piesa metalică (toate plăcile sudate) e un corp rigid fix; fiecare piesă de lemn e un corp
//!   rigid cu 6 grade de libertate, încărcat cu eforturile ei în punctul de referință;
//! - fiecare tijă e un arc între piesă și placă: Ku = 2/3·Kser pe plan în planul plăcii
//!   (elasto-plastic, plafonat la Fv,Rd pentru modurile ductile) și o rigiditate axială în lungul
//!   tijei; capătul unei piese care apasă pe o placă e un contact doar la compresiune;
//! - forțele din tije și contacte încarcă plăcile; fiecare placă își duce forțele (cu ale plăcilor
//!   sudate pe ea) prin sudura de pe placa-părinte, până la placa-rădăcină;
//! - placa-rădăcină cu ancore stă pe beton: corp rigid pe resorturi de beton (doar compresiune,
//!   pe aria efectivă EN 1993-1-8 6.2.5) și ancore (doar întindere).
//!
//! Unități în interior: N, mm, Nmm. La granița JSON: kN, kNm, mm.

use wc_common::math::rank_key;
use wc_common::{v, CheckResult};
use wc_connections::joint::JointSpec;
use wc_materials::coefficients::gamma_m;

use crate::anchors::{check_group, GroupLoad};
use crate::geometry::{area, P2};
use crate::shoe::Anchors;
use crate::steel::{f_jd, fillet_rd, GAMMA_M0};
use crate::v3::*;

mod shellfe;
mod timberfe;

mod base_plate;
mod case;
mod convert;
mod drawing;
mod prepare;
mod run;
mod types;
mod welds;
use base_plate::*;
use case::*;
pub use convert::*;
pub use types::*;
use welds::*;
#[cfg(test)]
mod cmp_node;
#[cfg(test)]
mod cmp_shoe;
#[cfg(test)]
mod tests;

/// Câte ipoteze își păstrează câmpurile FE în raport.
const FIELD_CASES: usize = 12;

/// Datele unei tije pregătite pentru calcul.
#[derive(Debug, Clone)]
struct Fx {
    group: usize,
    member: usize,
    /// Punctele de pe plăci (1 sau 2) și plăcile
    points: Vec<(usize, V3)>,
    nrm: V3,
    /// Rigiditatea laterală și axială a unui arc (pe punct) [N/mm]
    k_lat: f64,
    k_ax: f64,
    js: JointSpec,
    /// Coordonatele pe piesă: s în lungul fibrelor, y transversal pe față
    s: f64,
    y: f64,
    /// În lungul fibrelor de la originea piesei (la capătul oblic `s` e față de tăietură)
    along: f64,
    face: f64,
    t_pen: f64,
}

/// Eroarea estimată a tensiunilor peste care rafinarea adaptivă micșorează ochiul
const ZZ_TARGET: f64 = 0.15;
/// Limita de noduri FE pe toate plăcile, ca rafinarea să nu facă un calcul prea lung
const ADAPT_MAX_NODES: usize = 40_000;

struct Prepared {
    frames: Vec<Frame>,
    mframes: Vec<(V3, V3, V3)>,
    fx: Vec<Fx>,
    /// Sudurile fiecărei plăci pe placa-părinte și pe celelalte plăci de deasupra ei
    welds: Vec<Vec<(usize, Weld)>>,
    order: Vec<usize>,
    kef: Vec<(usize, f64)>,
    shell: Option<shellfe::ShellModel>,
    /// Lemnul în FE: modelele, gradele de libertate δ (în plan) ale fiecărei tije
    /// (indice după cele 6·nm ale pieselor, axele e, w) și numărul lor
    timber: Vec<timberfe::TimberFe>,
    fx_delta: Vec<Option<(usize, V3, V3)>>,
    nd: usize,
    /// Factorul ochiului pe fiecare placă (rafinarea adaptivă); lipsă = 1
    mesh_scale: Vec<f64>,
}

fn member_axes(m: &AsmMember) -> (V3, V3, V3) {
    let e = unit3(m.axis, [1.0, 0.0, 0.0]);
    let up = sub3(m.up, scale3(e, dot3(m.up, e)));
    let nh = unit3(
        up,
        if e[2].abs() < 0.9 {
            unit3(cross3(cross3(e, [0.0, 0.0, 1.0]), e), [0.0, 0.0, 1.0])
        } else {
            [1.0, 0.0, 0.0]
        },
    );
    let bd = cross3(e, nh);
    (e, nh, bd)
}

fn plate_area(p: &AsmPlate) -> f64 {
    area(&p.outline).abs()
}

/// Verifică piesa metalică pentru ipotezele date.
pub fn check_assembly(sp: &AssemblySpec, given: &[AsmCase]) -> AssemblyReport {
    // ce trece prin contactul dintre grindă și stâlp nu mai trece prin tije; la fel ce apasă pe
    // fața piesei pe care stă un capăt tăiat la față sau chertat
    let mut seated: Vec<Vec<CheckResult>> = vec![Vec::new(); given.len()];
    let relieved: Vec<AsmCase>;
    let cases = if sp.rest.is_some() || !sp.fits.is_empty() {
        relieved = given
            .iter()
            .zip(&mut seated)
            .map(|(c, k)| {
                let mut c = c.clone();
                let (sc, f) = (sp.service_class, &mut c.forces);
                let done = crate::fit::relieve_ends(&sp.fits, &sp.fit_ends, f, sc, c.duration);
                k.extend(done.into_iter().map(|(_, k)| k));
                if let Some(q) = &sp.rest {
                    q.relieve_ends(&mut c.forces);
                }
                c
            })
            .collect();
        &relieved[..]
    } else {
        given
    };
    let mut notes: Vec<String> = Vec::new();
    let mut geometry: Vec<CheckResult> = Vec::new();
    let mut prep = prepare::prepare(sp, &mut geometry, &mut notes);
    let drawn = drawing::drawing(sp, &prep);

    // ---- ipotezele ----
    // ce adaugă oricum verificările de contact la utilizarea fiecărei ipoteze
    let pressed: Vec<Option<CheckResult>> = given
        .iter()
        .map(|c| {
            let q = sp.rest.as_ref()?;
            let p = c.forces.get(q.post).map_or(0.0, |f| f.p);
            q.check(p, sp.service_class, c.duration)
        })
        .collect();
    let floor: Vec<Option<f64>> = pressed
        .iter()
        .zip(&seated)
        .map(|(p, k)| p.iter().chain(k).map(|k| k.utilization).reduce(f64::max))
        .collect();
    let floor = if floor.iter().all(Option::is_none) {
        Vec::new()
    } else {
        floor
    };
    geometry.extend(crate::fit::geometry(&sp.fits));
    // aceleași ipoteze fără contactul capetelor așezate, pentru cele care nu trec cu el
    let plain: Vec<AsmCase> = if sp.fits.is_empty() {
        Vec::new()
    } else {
        let mut plain = given.to_vec();
        if let Some(q) = &sp.rest {
            plain.iter_mut().for_each(|c| q.relieve_ends(&mut c.forces));
        }
        plain
    };
    let rest_floor: Vec<Option<f64>> = pressed
        .iter()
        .map(|p| p.as_ref().map(|k| k.utilization))
        .collect();
    let seated_at: Vec<bool> = seated.iter().map(|k| !k.is_empty()).collect();
    let chosen: Vec<std::sync::atomic::AtomicBool> =
        given.iter().map(|_| Default::default()).collect();
    let alt = run::Unseated {
        cases: &plain,
        floor: &rest_floor,
        seated: &seated_at,
        chosen: &chosen,
    };
    let alt = (!sp.fits.is_empty()).then_some(&alt);
    let run_all = |prep: &Prepared, notes: &mut Vec<String>| {
        run::run_cases(sp, prep, given, cases, &floor, alt, notes)
    };
    let mut case_notes = Vec::new();
    let mut out = run_all(&prep, &mut case_notes);
    if sp.fe_adaptive {
        refine(
            sp,
            &mut prep,
            &mut out,
            &mut notes,
            &mut case_notes,
            &run_all,
        );
    }
    notes.extend(case_notes);
    if sp.plate_buckling {
        if let Some(el) = prep.shell.as_ref() {
            shellfe::buckling_cases(sp, &prep, el, &mut out, &mut notes);
        }
    }
    let unseated: Vec<bool> = chosen.into_iter().map(|c| c.into_inner()).collect();
    for (i, (r, p)) in out.iter_mut().zip(pressed).enumerate() {
        let mut k: Vec<CheckResult> = p.into_iter().collect();
        if !unseated[i] {
            k.append(&mut seated[i]);
        }
        if !k.is_empty() {
            let us = k.iter().map(|k| k.utilization);
            r.utilization = us.fold(r.utilization, f64::max);
            r.groups.push(("Contact".into(), k));
        }
    }
    let mut governing = None;
    let mut max_u = geometry.iter().map(|c| c.utilization).fold(0.0, f64::max);
    for (i, r) in out.iter().enumerate() {
        // prima dintre ipotezele cu utilizarea maximă (egale până la zgomotul de calcul)
        let more =
            governing.is_none_or(|g: usize| rank_key(r.utilization) > rank_key(out[g].utilization));
        if more {
            governing = Some(i);
        }
        max_u = max_u.max(r.utilization);
    }
    trim_fields(&mut out);
    if out.len() > FIELD_CASES && (prep.shell.is_some() || !prep.timber.is_empty()) {
        notes.push(format!("Tensiunile pe elemente finite se afișează pentru cele mai solicitate {FIELD_CASES} ipoteze; verificările se fac în toate."));
    }
    method_notes(sp, &prep, &mut notes);
    crate::node::fit_notes(&sp.fits, &mut notes);
    AssemblyReport {
        plates: drawn.plates,
        holes: drawn.holes,
        members: drawn.members,
        welds: drawn.welds,
        items: drawn.items,
        mass: drawn.mass,
        geometry,
        cases: out,
        governing,
        max_utilization: max_u,
        notes,
        meshes: prep
            .shell
            .as_ref()
            .map(|m| m.report_meshes())
            .unwrap_or_default(),
        timber: prep.timber.iter().map(|t| t.mesh3(sp)).collect(),
    }
}

/// Rafinarea adaptivă după estimatorul ZZ (Larson & Bengzon, cap. 4): ochiul se înjumătățește
/// pe plăcile cu eroarea mare, apoi ipotezele se recalculează cu `run_all`. Cel mult două runde.
fn refine(
    sp: &AssemblySpec,
    prep: &mut Prepared,
    out: &mut Vec<AsmCaseResult>,
    notes: &mut Vec<String>,
    case_notes: &mut Vec<String>,
    run_all: &dyn Fn(&Prepared, &mut Vec<String>) -> Vec<AsmCaseResult>,
) {
    for _ in 0..2 {
        let Some(sh) = prep.shell.as_ref() else { break };
        let np = sp.plates.len();
        let mut worst = vec![0.0f64; np];
        for r in out.iter().filter(|r| r.fe.ran) {
            for (pl, &(z, _)) in r.fe.zz.iter().enumerate() {
                worst[pl] = worst[pl].max(z);
            }
        }
        let nodes: usize = sh.report_meshes().iter().map(|m| m.nodes.len()).sum();
        if prep.mesh_scale.len() != np {
            prep.mesh_scale = vec![1.0; np];
        }
        let mut changed = Vec::new();
        let meshes = sh.report_meshes();
        for (pl, &w) in worst.iter().enumerate() {
            let h = meshes.get(pl).map_or(0.0, |m| m.h);
            if w > ZZ_TARGET && h >= 4.0 && nodes * 4 <= ADAPT_MAX_NODES {
                prep.mesh_scale[pl] *= 0.5;
                changed.push(format!(
                    "{} ({:.0}% → ochi {:.1} mm)",
                    sp.plates[pl].name,
                    100.0 * worst[pl],
                    h / 2.0
                ));
            }
        }
        if changed.is_empty() {
            break;
        }
        let cps = contact_points(sp, prep);
        match shellfe::ShellModel::build(sp, prep, &cps) {
            Ok(m) => prep.shell = Some(m),
            Err(_) => break,
        }
        notes.push(format!(
            "Rafinare adaptivă după eroarea estimată (ZZ > {:.0}%): {}.",
            100.0 * ZZ_TARGET,
            changed.join(", ")
        ));
        case_notes.clear();
        *out = run_all(prep, case_notes);
    }
}

/// Câmpurile (tensiuni, deplasări pe noduri) sunt mari: se păstrează doar pentru cele mai
/// solicitate ipoteze, rotunjite la 4 cifre semnificative.
fn trim_fields(out: &mut [AsmCaseResult]) {
    let mut rank: Vec<usize> = (0..out.len()).collect();
    rank.sort_by(|&a, &b| rank_key(out[b].utilization).total_cmp(&rank_key(out[a].utilization)));
    for (k, &i) in rank.iter().enumerate() {
        let r = &mut out[i];
        if k < FIELD_CASES {
            for v in r.plate_vm.iter_mut().chain(r.timber_util.iter_mut()) {
                v.iter_mut().for_each(|x| *x = round4(*x));
            }
            for v in r.plate_u.iter_mut() {
                v.iter_mut()
                    .for_each(|p| p.iter_mut().for_each(|x| *x = round4(*x)));
            }
        } else {
            r.plate_vm.iter_mut().for_each(Vec::clear);
            r.timber_util.iter_mut().for_each(Vec::clear);
            r.plate_u.iter_mut().for_each(Vec::clear);
        }
    }
}

/// Observațiile despre metoda de calcul folosită, la sfârșitul listei.
fn method_notes(sp: &AssemblySpec, prep: &Prepared, notes: &mut Vec<String>) {
    notes.sort();
    notes.dedup();
    match sp.spacing {
        SpacingCheck::All => {}
        SpacingCheck::Loaded => notes.push("Distanțele minime ale tijelor se verifică doar în ipotezele în care grupul e încărcat semnificativ (tija cea mai solicitată ≥ 10% din Fv,Rd).".into()),
        SpacingCheck::Off => notes.push("Distanțele minime ale tijelor NU sunt verificate (alegerea utilizatorului): trebuie verificate separat (EC5 Tabel 8.2–8.6).".into()),
    }
    if !prep.timber.is_empty() {
        notes.push("Lemnul din zona tijelor e în element finit: stare plană de tensiune ortotropă (E90 = E0/30, G), în planul feței străpunse, legat rigid de piesă la 2·lățimea feței după ultima tijă. σ0 și τ verificate elastic în afara zonei 1,5·d din jurul tijelor; întinderea ⟂ fibre e doar informativă (EC5 o acoperă prin distanțele minime și 8.1.4). Contactul pe capăt rămâne pe piesa rigidă.".into());
    }
    if prep.shell.is_some() {
        notes.push(if sp.plate_plastic {
            "Plăcile sunt elemente finite shell (membrană CST + încovoiere DKT), sudate rigid pe muchii; tijele și ancorele se prind prin inele rigide care se pot roti. Oțelul e elastic-perfect plastic (metoda secantei pe fiecare triunghi, criteriul Ilyushin n² + |m| ≤ 1); unde placa curge se verifică deformația plastică ≤ 5% (EN 1993-1-5 C.8), în afara zonei găurilor. Sudurile din forțele de pe muchie.".into()
        } else {
            "Plăcile sunt elemente finite shell (membrană CST + încovoiere DKT, elastic), sudate rigid pe muchii; tijele și ancorele se prind prin inele rigide care se pot roti. Tensiunea von Mises e verificată elastic (acoperitor față de calculul plastic), în afara zonei găurilor; sudurile din forțele de pe muchie.".into()
        });
    }
    notes.push(format!(
        "{}; piesele de lemn sunt corpuri rigide legate de plăci prin tije-arc (Ku = 2/3·Kser{}).",
        if prep.shell.is_some() {
            "Piesa metalică e în element finit"
        } else {
            "Piesa metalică e un corp rigid"
        },
        if sp.plastic {
            ", plasticizare la Fv,Rd pentru modurile ductile"
        } else {
            ""
        }
    ));
    if sp.anchors.is_some() && prep.shell.is_some() {
        notes.push("Betonul sub placa de bază: un resort doar la compresiune sub fiecare nod (k = 100 N/mm³), presiunea maximă elastică comparată cu fjd (acoperitor); ancorele doar la întindere în lungul lor și la forfecare. Frecarea nu se ia în calcul.".into());
    } else if sp.anchors.is_some() {
        notes.push("Betonul sub placa de bază: resorturi doar la compresiune pe aria efectivă (c din EN 1993-1-8 6.2.5), k = 100 N/mm³; presiunea maximă elastică comparată cu fjd (acoperitor). Forfecarea merge pe ancore, frecarea nu se ia în calcul.".into());
    }
}
