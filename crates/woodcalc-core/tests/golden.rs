//! Teste de regresie pe rezultate.
//!
//! Fiecare fișier din `tests/golden/cases` este o cerere `{cmd, args}`, exact cum o trimite
//! interfața. Testul o rulează prin `ipc::run` și compară rezumatul răspunsului cu cel păstrat
//! în `tests/golden/expected`. Orice schimbare de cod care mută o cifră pică testul și spune
//! unde: calea din răspuns, valoarea veche și cea nouă.
//!
//! Rezumatul: valorile din răspuns sunt grupate după calea lor (`bars[].report.max_utilization`).
//! Grupurile mici se păstrează întregi; la cele mari se păstrează numărul de valori, suma,
//! suma modulelor, minimul și maximul. Textele lungi se păstrează ca număr și amprentă.
//!
//! Când schimbarea de rezultate este dorită:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test -p woodcalc-core --test golden
//! ```
//!
//! rescrie fișierele din `expected`, iar `git diff` arată exact ce s-a schimbat.
//! Valorile sunt înregistrate pe Linux x86-64 (ca în verificările automate) și comparate cu
//! toleranța relativă `TOL`.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Peste atâtea numere sub aceeași cale se păstrează doar statisticile grupului.
const MAX_NUMBERS: usize = 32;
/// Peste atâtea texte sub aceeași cale (sau la texte lungi) se păstrează doar amprenta.
const MAX_TEXTS: usize = 8;
const MAX_TEXT_LEN: usize = 80;
/// Toleranța relativă la cea mai mare valoare a grupului.
const TOL: f64 = 1e-9;
/// Sub acest prag o valoare este zero numeric (reacțiuni de 1e-11 kN și altele asemenea).
const ZERO: f64 = 1e-9;

#[derive(Default)]
struct Group {
    numbers: Vec<f64>,
    texts: Vec<String>,
}

/// Adună frunzele răspunsului pe căi; indicii tablourilor devin `[]`.
fn collect(v: &Value, path: &mut String, out: &mut BTreeMap<String, Group>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let len = path.len();
                if !path.is_empty() {
                    path.push('.');
                }
                path.push_str(k);
                collect(x, path, out);
                path.truncate(len);
            }
        }
        Value::Array(a) => {
            let len = path.len();
            path.push_str("[]");
            for x in a {
                collect(x, path, out);
            }
            path.truncate(len);
        }
        Value::Number(n) => out
            .entry(path.clone())
            .or_default()
            .numbers
            .push(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => out.entry(path.clone()).or_default().texts.push(s.clone()),
        Value::Bool(b) => out
            .entry(path.clone())
            .or_default()
            .texts
            .push(b.to_string()),
        Value::Null => out
            .entry(path.clone())
            .or_default()
            .texts
            .push("null".into()),
    }
}

/// 12 cifre semnificative: destul pentru toleranță, fără zgomotul ultimilor biți în fișiere.
fn round12(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return 0.0;
    }
    format!("{x:.11e}").parse().unwrap_or(x)
}

/// Amprenta FNV-1a a textelor, în ordinea din răspuns.
fn fingerprint(texts: &[String]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for t in texts {
        for b in t.bytes().chain([0xff]) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn summary(answer: &Value) -> BTreeMap<String, Value> {
    let mut groups = BTreeMap::new();
    collect(answer, &mut String::new(), &mut groups);
    let mut out = BTreeMap::new();
    for (path, g) in groups {
        if !g.texts.is_empty() {
            let short = g.texts.len() <= MAX_TEXTS
                && g.texts.iter().all(|t| t.chars().count() <= MAX_TEXT_LEN);
            let v = if short {
                json!(g.texts)
            } else {
                json!({ "texts": g.texts.len(), "hash": fingerprint(&g.texts) })
            };
            let key = if g.numbers.is_empty() {
                path.clone()
            } else {
                format!("{path} (text)")
            };
            out.insert(key, v);
        }
        if g.numbers.is_empty() {
            continue;
        }
        let v = if g.numbers.len() <= MAX_NUMBERS {
            json!(g.numbers.iter().map(|&x| round12(x)).collect::<Vec<_>>())
        } else {
            let sum: f64 = g.numbers.iter().sum();
            let abs: f64 = g.numbers.iter().map(|x| x.abs()).sum();
            let min = g.numbers.iter().copied().fold(f64::INFINITY, f64::min);
            let max = g.numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            json!({
                "n": g.numbers.len(),
                "sum": round12(sum),
                "abs": round12(abs),
                "min": round12(min),
                "max": round12(max),
            })
        };
        out.insert(path, v);
    }
    out
}

fn num(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or(f64::NAN)
}

fn same(a: f64, b: f64, scale: f64) -> bool {
    (a - b).abs() <= TOL * scale + ZERO
}

/// Diferențele dintre două intrări ale rezumatului, ca text; gol = la fel.
fn entry_diff(old: &Value, new: &Value) -> Vec<String> {
    let mut d = Vec::new();
    match (old, new) {
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return vec![format!("{} valori → {}", a.len(), b.len())];
            }
            let scale = a
                .iter()
                .chain(b)
                .filter_map(Value::as_f64)
                .fold(0.0, |m: f64, x| m.max(x.abs()));
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                let equal = match (x.as_f64(), y.as_f64()) {
                    (Some(x), Some(y)) => same(x, y, scale),
                    _ => x == y,
                };
                if !equal {
                    d.push(format!("[{i}] {x} → {y}"));
                }
            }
        }
        (Value::Object(a), Value::Object(b)) if a.contains_key("n") && b.contains_key("n") => {
            if a["n"] != b["n"] {
                return vec![format!("{} valori → {}", a["n"], b["n"])];
            }
            let total = num(old, "abs").max(num(new, "abs"));
            let scale = ["min", "max"]
                .iter()
                .flat_map(|k| [num(old, k), num(new, k)])
                .fold(0.0, |m: f64, x| m.max(x.abs()));
            for (k, s) in [
                ("sum", total),
                ("abs", total),
                ("min", scale),
                ("max", scale),
            ] {
                if !same(num(old, k), num(new, k), s) {
                    d.push(format!("{k} {} → {}", old[k], new[k]));
                }
            }
        }
        _ => {
            if old != new {
                d.push(format!("{old} → {new}"));
            }
        }
    }
    d
}

fn summary_diff(old: &Map<String, Value>, new: &BTreeMap<String, Value>) -> Vec<String> {
    let mut d = Vec::new();
    for (path, v) in old {
        match new.get(path) {
            None => d.push(format!("{path}: nu mai există")),
            Some(n) => d.extend(entry_diff(v, n).into_iter().map(|e| format!("{path}: {e}"))),
        }
    }
    for path in new.keys().filter(|p| !old.contains_key(*p)) {
        d.push(format!("{path}: nou"));
    }
    d
}

/// O intrare pe rând, ca `git diff` să arate exact calea schimbată.
fn to_text(s: &BTreeMap<String, Value>) -> String {
    let lines: Vec<String> = s
        .iter()
        .map(|(k, v)| format!("{}: {v}", Value::String(k.clone())))
        .collect();
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

fn run_case(case: &Path) -> BTreeMap<String, Value> {
    let text = std::fs::read_to_string(case).expect("cererea nu poate fi citită");
    let request: Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{}: cerere JSON greșită: {e}", case.display()));
    let cmd = request["cmd"].as_str().expect("cererea nu are `cmd`");
    let answer = match woodcalc_core::ipc::run(cmd, &request["args"]) {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e }),
    };
    summary(&answer)
}

/// Rulează toate cazurile, pe mai multe fire; rezultatele rămân în ordinea cazurilor.
fn run_all(cases: &[PathBuf]) -> Vec<BTreeMap<String, Value>> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(vec![None; cases.len()]);
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            // stiva firului principal al aplicației, nu cea mică a firelor de test
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn_scoped(scope, || loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = cases.get(i) else { break };
                    let s = run_case(case);
                    done.lock().unwrap()[i] = Some(s);
                })
                .expect("firul de lucru nu a pornit");
        }
    });
    let done = done.into_inner().unwrap();
    done.into_iter().map(|s| s.expect("caz nerulat")).collect()
}

#[test]
fn recorded_results_stay_the_same() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    let mut cases: Vec<PathBuf> = std::fs::read_dir(dir.join("cases"))
        .expect("lipsește tests/golden/cases")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "niciun caz în tests/golden/cases");

    let results = run_all(&cases);
    let mut failed = Vec::new();
    for (case, got) in cases.iter().zip(&results) {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        let expected = dir.join("expected").join(&name);
        if update {
            std::fs::create_dir_all(dir.join("expected")).unwrap();
            std::fs::write(&expected, to_text(got)).unwrap();
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&expected) else {
            failed.push(format!("{name}: lipsește rezultatul păstrat"));
            continue;
        };
        let old: Map<String, Value> = serde_json::from_str(&text).unwrap();
        let diff = summary_diff(&old, got);
        if !diff.is_empty() {
            let shown: Vec<&str> = diff.iter().take(12).map(String::as_str).collect();
            let more = diff.len().saturating_sub(shown.len());
            failed.push(format!(
                "{name}: {} diferențe\n    {}{}",
                diff.len(),
                shown.join("\n    "),
                if more > 0 {
                    format!("\n    … și încă {more}")
                } else {
                    String::new()
                }
            ));
        }
    }
    if update {
        // rezultatele păstrate ale cazurilor șterse nu rămân în urmă
        for e in std::fs::read_dir(dir.join("expected")).unwrap() {
            let p = e.unwrap().path();
            let has_case = cases.iter().any(|c| c.file_name() == p.file_name());
            if !has_case {
                std::fs::remove_file(p).unwrap();
            }
        }
        return;
    }
    assert!(
        failed.is_empty(),
        "{} din {} cazuri dau alt rezultat decât cel păstrat:\n\n{}\n\n\
         Dacă schimbarea este dorită: UPDATE_GOLDEN=1 cargo test -p woodcalc-core --test golden",
        failed.len(),
        cases.len(),
        failed.join("\n\n")
    );
}

#[test]
fn a_changed_number_is_reported_and_noise_is_not() {
    let base = json!({ "bars": [{ "u": 0.5, "name": "a" }, { "u": 0.25, "name": "b" }] });
    let old: Map<String, Value> = serde_json::from_str(&to_text(&summary(&base))).unwrap();
    assert!(summary_diff(&old, &summary(&base)).is_empty());

    let noise = json!({ "bars": [{ "u": 0.5 + 1e-11, "name": "a" }, { "u": 0.25, "name": "b" }] });
    assert!(summary_diff(&old, &summary(&noise)).is_empty());

    let moved = json!({ "bars": [{ "u": 0.5001, "name": "a" }, { "u": 0.25, "name": "b" }] });
    let d = summary_diff(&old, &summary(&moved));
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].starts_with("bars[].u: [0]"), "{d:?}");

    let renamed = json!({ "bars": [{ "u": 0.5, "name": "a" }, { "u": 0.25, "name": "c" }] });
    assert_eq!(summary_diff(&old, &summary(&renamed)).len(), 1);

    // grupurile mari: o singură valoare schimbată se vede în sumă
    let many = |x: f64| json!({ "v": (0..100).map(|i| if i == 40 { x } else { 1.0 }).collect::<Vec<_>>() });
    let old: Map<String, Value> = serde_json::from_str(&to_text(&summary(&many(1.0)))).unwrap();
    assert!(summary_diff(&old, &summary(&many(1.0))).is_empty());
    assert!(!summary_diff(&old, &summary(&many(1.0001))).is_empty());
}
