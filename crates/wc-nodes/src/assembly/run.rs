//! Rularea ipotezelor unei piese metalice.
//!
//! O îmbinare luată dintr-o structură 3D poate avea mii de ipoteze (combinațiile × nodurile
//! asemenea). Trei lucruri țin calculul în frâu, fără să schimbe vreun rezultat:
//! - ipotezele cu exact aceleași eforturi și aceeași durată se calculează o singură dată;
//! - ipotezele diferite se calculează în paralel;
//! - câmpurile mari (tensiuni și deplasări pe noduri) se păstrează doar la ipotezele care mai
//!   pot ajunge afișate sau verificate la flambaj. Altfel câteva mii de ipoteze ocupă
//!   gigabyți de memorie.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use super::shellfe::{self, BUCKLE_CASES};
use super::*;
use wc_common::math::rank_key;
use wc_common::LoadDuration;

/// Rezultatul unei ipoteze și notele ei.
type Done = (AsmCaseResult, Vec<String>);

/// Aceleași ipoteze fără contactul capetelor așezate pe altă piesă ([`crate::fit`]). Contactul e
/// o cale în plus, deci starea cu toate forțele în tije rămâne în echilibru: o ipoteză care nu
/// trece cu el se calculează și așa, iar dacă iese mai bine rămâne aceea și e notată în `chosen`.
pub(super) struct Unseated<'a> {
    pub cases: &'a [AsmCase],
    /// Utilizarea contactelor rămase (grinda pe stâlp)
    pub floor: &'a [Option<f64>],
    /// Ipotezele în care contactul capetelor a luat ceva
    pub seated: &'a [bool],
    pub chosen: &'a [AtomicBool],
}

/// Utilizarea după care se compară două stări ale aceleiași ipoteze.
fn rank(r: &AsmCaseResult, floor: Option<f64>) -> f64 {
    if r.mechanism {
        f64::INFINITY
    } else {
        r.utilization.max(floor.unwrap_or(0.0))
    }
}

/// Calculează toate ipotezele. `given` sunt ipotezele așa cum au fost date, `cases` aceleași
/// după ce contactul și-a luat partea (ele se calculează). `floor[i]` este utilizarea pe care
/// ipoteza `i` o primește oricum după calcul (verificarea contactului), dacă există: contează
/// la alegerea ipotezelor care își păstrează câmpurile.
pub(super) fn run_cases(
    sp: &AssemblySpec,
    prep: &Prepared,
    given: &[AsmCase],
    cases: &[AsmCase],
    floor: &[Option<f64>],
    alt: Option<&Unseated>,
    notes: &mut Vec<String>,
) -> Vec<AsmCaseResult> {
    let (unique, group_of) = distinct(given);
    let plain = |i: usize| alt.is_some_and(|a| a.chosen[i].load(Ordering::Relaxed));
    let floor_of = |i: usize| match alt {
        Some(a) if plain(i) => a.floor.get(i).copied().flatten(),
        _ => floor.get(i).copied().flatten(),
    };
    let final_u = |u: f64, i: usize| match floor_of(i) {
        Some(k) => u.max(k),
        None => u,
    };
    if let Some(a) = alt {
        a.chosen
            .iter()
            .for_each(|c| c.store(false, Ordering::Relaxed));
    }
    let mut done = run_distinct(sp, prep, cases, &unique, alt, floor, &final_u);
    // dublurile au aceeași stare ca ipoteza identică
    if let Some(a) = alt {
        for (i, &g) in group_of.iter().enumerate() {
            a.chosen[i].store(plain(unique[g]), Ordering::Relaxed);
        }
    }

    // ipotezele care își păstrează câmpurile, de data aceasta dintre toate (și dublurile)
    let mut keep = Keep::new(sp.plate_buckling && prep.shell.is_some());
    for (i, &g) in group_of.iter().enumerate() {
        keep.offer(i, &done[g].0, final_u(done[g].0.utilization, i));
    }
    // dublurile își iau rezultatul de la ipoteza identică, sub numele lor
    let mut out: Vec<Option<Done>> = vec![None; given.len()];
    for (i, &g) in group_of.iter().enumerate() {
        let first = unique[g];
        if i == first {
            continue;
        }
        let (r, n) = &done[g];
        let mut copy = if keep.has(i) {
            r.clone()
        } else {
            light_copy(r)
        };
        copy.name = given[i].name.clone();
        out[i] = Some((copy, renamed(n, &given[first].name, &given[i].name)));
    }
    for (g, (mut r, n)) in done.drain(..).enumerate() {
        let i = unique[g];
        if !keep.has(i) {
            drop_fields(&mut r);
        }
        out[i] = Some((r, n));
    }
    out.into_iter()
        .flatten()
        .map(|(r, n)| {
            notes.extend(n);
            r
        })
        .collect()
}

/// Ipotezele diferite: indicii primelor apariții și, pentru fiecare ipoteză, grupul ei.
/// Două ipoteze sunt aceeași doar dacă au aceeași durată și exact aceleași eforturi (bit cu
/// bit), deci rezultatul uneia este și al celeilalte.
fn distinct(given: &[AsmCase]) -> (Vec<usize>, Vec<usize>) {
    let mut seen: HashMap<(LoadDuration, Vec<u64>), usize> = HashMap::new();
    let mut unique = Vec::new();
    let mut group_of = Vec::with_capacity(given.len());
    for (i, c) in given.iter().enumerate() {
        let bits = c
            .forces
            .iter()
            .flat_map(|f| [f.n, f.v, f.vb, f.m, f.mb, f.p])
            .map(f64::to_bits)
            .collect();
        let g = *seen.entry((c.duration, bits)).or_insert_with(|| {
            unique.push(i);
            unique.len() - 1
        });
        group_of.push(g);
    }
    (unique, group_of)
}

/// Calculează în paralel ipotezele `unique` și le întoarce în aceeași ordine.
fn run_distinct(
    sp: &AssemblySpec,
    prep: &Prepared,
    cases: &[AsmCase],
    unique: &[usize],
    alt: Option<&Unseated>,
    floor: &[Option<f64>],
    final_u: &(impl Fn(f64, usize) -> f64 + Sync),
) -> Vec<Done> {
    let one = |c: &AsmCase, notes: &mut Vec<String>| {
        let r = run_case(sp, prep, c, notes);
        if sp.plate_plastic && prep.shell.is_some() {
            shellfe::plastic_case(sp, prep, c, r, notes)
        } else {
            r
        }
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, 16)
        .min(unique.len().max(1));
    let next = AtomicUsize::new(0);
    let stop = wc_common::cancel::token();
    let shared = Mutex::new((
        vec![None::<Done>; unique.len()],
        Keep::new(sp.plate_buckling && prep.shell.is_some()),
    ));
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| loop {
                    if stop.cancelled() {
                        break;
                    }
                    let g = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&i) = unique.get(g) else { break };
                    let mut n = Vec::new();
                    let mut r = one(&cases[i], &mut n);
                    if let Some(a) = alt.filter(|a| a.seated[i]) {
                        let with = rank(&r, floor.get(i).copied().flatten());
                        if with > 1.0 {
                            let mut n2 = Vec::new();
                            let r2 = one(&a.cases[i], &mut n2);
                            if rank(&r2, a.floor.get(i).copied().flatten()) < with {
                                (r, n) = (r2, n2);
                                a.chosen[i].store(true, Ordering::Relaxed);
                            }
                        }
                    }
                    // pe măsură ce vin rezultatele, cele care nu mai pot fi printre cele
                    // păstrate își lasă câmpurile mari
                    let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
                    let (slots, keep) = &mut *guard;
                    let out = keep.offer(i, &r, final_u(r.utilization, i));
                    slots[g] = Some((r, n));
                    for o in out {
                        let at = unique.partition_point(|&x| x < o);
                        if let Some((r, _)) = slots[at].as_mut() {
                            drop_fields(r);
                        }
                    }
                })
            })
            .collect();
        for w in workers {
            if let Err(panic) = w.join() {
                std::panic::resume_unwind(panic);
            }
        }
    });
    stop.point();
    let (slots, _) = shared.into_inner().unwrap_or_else(|e| e.into_inner());
    slots.into_iter().flatten().collect()
}

/// Ipotezele care își păstrează câmpurile mari: cele mai solicitate `FIELD_CASES` (afișate cu
/// tensiuni), iar când se verifică flambajul, cele `BUCKLE_CASES` cu φ maxim și cea
/// determinantă. Ordinea este cea din `check_assembly` și `buckling_cases`: după
/// [`rank_key`] (valorile egale până la zgomotul de calcul sunt egale), iar la egalitate
/// câștigă ipoteza cu indicele mai mic. Alegerea este astfel aceeași pe orice calculator.
struct Keep {
    /// (cheia utilizării finale, indicele), cele mai solicitate primele
    fields: Vec<(f64, usize)>,
    /// (cheia lui φ, indicele) dintre ipotezele calculate în FE și fără mecanism
    buckling: Vec<(f64, usize)>,
    /// (cheia utilizării din calcul, indicele) ipotezei determinante
    governing: Option<(f64, usize)>,
    with_buckling: bool,
}

impl Keep {
    fn new(with_buckling: bool) -> Self {
        Keep {
            fields: Vec::new(),
            buckling: Vec::new(),
            governing: None,
            with_buckling,
        }
    }

    fn has(&self, i: usize) -> bool {
        self.fields.iter().any(|x| x.1 == i)
            || self.buckling.iter().any(|x| x.1 == i)
            || self.governing.is_some_and(|x| x.1 == i)
    }

    /// Pune ipoteza `i` la locul ei și întoarce ipotezele care tocmai au ieșit dintre cele
    /// păstrate (poate chiar `i`).
    fn offer(&mut self, i: usize, r: &AsmCaseResult, final_u: f64) -> Vec<usize> {
        let mut left = Vec::new();
        left.extend(top_insert(
            &mut self.fields,
            (rank_key(final_u), i),
            FIELD_CASES,
        ));
        if self.with_buckling {
            if r.fe.ran && !r.mechanism {
                left.extend(top_insert(
                    &mut self.buckling,
                    (rank_key(r.fe.phi_free), i),
                    BUCKLE_CASES,
                ));
            }
            // prima ipoteză cu utilizarea maximă
            let u = rank_key(r.utilization);
            let better = self
                .governing
                .is_none_or(|(best, at)| u > best || (u == best && i < at));
            if better {
                left.extend(self.governing.replace((u, i)).map(|x| x.1));
            }
        }
        left.retain(|&o| !self.has(o));
        left.sort_unstable();
        left.dedup();
        left
    }
}

/// Ține în `top` cele mai mari `limit` valori (la egalitate, indicele mai mic primul) și
/// întoarce indicele rămas pe dinafară, dacă e unul.
fn top_insert(top: &mut Vec<(f64, usize)>, new: (f64, usize), limit: usize) -> Option<usize> {
    let at = top.partition_point(|x| x.0.total_cmp(&new.0).then(new.1.cmp(&x.1)).is_gt());
    top.insert(at, new);
    (top.len() > limit)
        .then(|| top.pop().map(|x| x.1))
        .flatten()
}

/// Golește câmpurile mari ale unei ipoteze, cum face și raportul pentru ipotezele neafișate.
fn drop_fields(r: &mut AsmCaseResult) {
    for v in r.plate_vm.iter_mut().chain(r.timber_util.iter_mut()) {
        *v = Vec::new();
    }
    for v in r.plate_u.iter_mut() {
        *v = Vec::new();
    }
    r.fe_u = Vec::new();
    r.fe_ef = Vec::new();
}

/// Copia unei ipoteze fără câmpurile mari.
fn light_copy(r: &AsmCaseResult) -> AsmCaseResult {
    AsmCaseResult {
        name: r.name.clone(),
        duration: r.duration,
        groups: r.groups.clone(),
        fasteners: r.fasteners.clone(),
        reaction: r.reaction,
        bearing: r.bearing.clone(),
        converged: r.converged,
        mechanism: r.mechanism,
        utilization: r.utilization,
        plate_vm: vec![Vec::new(); r.plate_vm.len()],
        timber_util: vec![Vec::new(); r.timber_util.len()],
        plate_u: vec![Vec::new(); r.plate_u.len()],
        member_q: r.member_q.clone(),
        fe_u: Vec::new(),
        fe_ef: Vec::new(),
        fe: r.fe.clone(),
        alpha_cr: r.alpha_cr,
        plate_buckle: r.plate_buckle.clone(),
    }
}

/// Notele unei ipoteze, cu numele ei în locul numelui ipotezei identice care a fost calculată.
fn renamed(notes: &[String], from: &str, to: &str) -> Vec<String> {
    let prefix = format!("{from}: ");
    notes
        .iter()
        .map(|n| match n.strip_prefix(&prefix) {
            Some(rest) => format!("{to}: {rest}"),
            None => n.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_keeps_the_largest_and_breaks_ties_by_index() {
        let mut top = Vec::new();
        assert_eq!(top_insert(&mut top, (0.5, 3), 2), None);
        assert_eq!(top_insert(&mut top, (0.9, 7), 2), None);
        // egal cu 0,5 dar cu indice mai mic: îl scoate pe 3
        assert_eq!(top_insert(&mut top, (0.5, 1), 2), Some(3));
        // egal cu 0,5 și cu indice mai mare: rămâne pe dinafară chiar el
        assert_eq!(top_insert(&mut top, (0.5, 4), 2), Some(4));
        assert_eq!(top, vec![(0.9, 7), (0.5, 1)]);
    }

    #[test]
    fn cases_equal_up_to_rounding_noise_rank_by_index() {
        // aceeași utilizare, cu ultimele cifre diferite de la un calculator la altul
        let noisy = [0.988261347731731, 0.9882613477317315, 0.9882613477317312];
        assert!(noisy.iter().all(|&u| rank_key(u) == rank_key(noisy[0])));
        let mut top = Vec::new();
        for (i, &u) in noisy.iter().enumerate().rev() {
            top_insert(&mut top, (rank_key(u), i), 2);
        }
        assert_eq!(top.iter().map(|x| x.1).collect::<Vec<_>>(), vec![0, 1]);
    }

    #[test]
    fn identical_cases_are_grouped() {
        let f = |n: f64| AsmForces {
            n,
            ..Default::default()
        };
        let case = |name: &str, d, n| AsmCase {
            name: name.into(),
            duration: d,
            forces: vec![f(n)],
        };
        use wc_common::LoadDuration::{MediumTerm, ShortTerm};
        let given = [
            case("a", ShortTerm, 1.0),
            case("b", ShortTerm, 2.0),
            case("c", ShortTerm, 1.0),
            case("d", MediumTerm, 1.0),
            case("e", ShortTerm, -0.0),
            case("f", ShortTerm, 0.0),
        ];
        let (unique, group_of) = distinct(&given);
        assert_eq!(unique, vec![0, 1, 3, 4, 5]);
        assert_eq!(group_of, vec![0, 1, 0, 2, 3, 4]);
    }

    #[test]
    fn notes_take_the_name_of_their_case() {
        let n = vec!["A: nu a convers".to_string(), "Notă generală".to_string()];
        assert_eq!(
            renamed(&n, "A", "B"),
            vec!["B: nu a convers".to_string(), "Notă generală".to_string()]
        );
    }
}
