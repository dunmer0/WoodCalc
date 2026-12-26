//! Dosarul de validare: exemple rezolvate de mână, rulate la fiecare versiune.
//!
//! Fiecare fișier din `tests/validation/cases` este un exemplu: datele, cererea `{cmd, args}`
//! trimisă programului și mărimile de comparat, fiecare cu valoarea calculată de mână și cu
//! calculul ei scris. Testul rulează cererea prin `ipc::run`, caută fiecare mărime în răspuns și
//! o compară cu valoarea de mână, în toleranța exemplului. Spre deosebire de testele golden
//! (care păzesc rezultatele de schimbări), aici valorile de referință nu vin din program.
//!
//! Din aceleași fișiere se scrie `docs/validare.md`, dosarul de arătat unui verificator. Al
//! doilea test îl ține la zi; după ce adaugi sau schimbi un exemplu:
//!
//! ```text
//! UPDATE_VALIDATION=1 cargo test -p woodcalc-core --test validation
//! ```

use serde::Deserialize;
use serde_json::Value;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Toleranța relativă, dacă exemplul nu dă alta: valorile de mână sunt scrise cu 4 cifre.
const TOLERANCE: f64 = 0.001;

#[derive(Deserialize)]
struct Example {
    title: String,
    /// De unde vine calculul de referință (norma și articolele, cartea)
    source: String,
    /// Datele problemei, pe rânduri
    data: Vec<String>,
    request: Request,
    checks: Vec<Check>,
    /// Observații (ipoteze, de ce diferă o valoare)
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Deserialize)]
struct Request {
    cmd: String,
    args: Value,
}

#[derive(Deserialize)]
struct Check {
    /// Mărimea, cum apare în dosar („M_Ed”, „kc,y”)
    what: String,
    #[serde(default)]
    unit: String,
    /// Drumul până la valoare în răspuns: nume de câmp, indice sau `{câmp: valoare}`, care
    /// alege din listă elementul cu acele câmpuri
    /// (`{"combination.name": …}` se uită în obiectul `combination`)
    path: Vec<Value>,
    /// Valoarea calculată de mână
    hand: f64,
    /// Calculul de mână, scris
    calc: String,
    #[serde(default)]
    tol: Option<f64>,
    /// Se compară modulele (semnul ține de convenția programului)
    #[serde(default)]
    abs: bool,
}

fn examples() -> Vec<(String, Example)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/validation/cases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("lipsește tests/validation/cases")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|f| {
            let name = f.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&f).unwrap();
            let e = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{name}: exemplu scris greșit: {e}"));
            (name, e)
        })
        .collect()
}

/// Valoarea de la capătul drumului.
fn lookup<'a>(answer: &'a Value, path: &[Value]) -> Result<&'a Value, String> {
    let mut at = answer;
    for (k, step) in path.iter().enumerate() {
        let here = || {
            let done: Vec<String> = path[..k].iter().map(|s| s.to_string()).collect();
            format!("după [{}]", done.join(", "))
        };
        at = match step {
            Value::String(key) => at
                .get(key)
                .ok_or_else(|| format!("nu există câmpul „{key}” {}", here()))?,
            Value::Number(i) => at
                .get(i.as_u64().unwrap_or(u64::MAX) as usize)
                .ok_or_else(|| format!("nu există elementul {i} {}", here()))?,
            Value::Object(want) => at
                .as_array()
                .and_then(|list| {
                    list.iter()
                        .find(|x| want.iter().all(|(key, v)| field(x, key) == Some(v)))
                })
                .ok_or_else(|| format!("niciun element cu {step} {}", here()))?,
            other => return Err(format!("pas de drum necunoscut: {other}")),
        };
    }
    Ok(at)
}

/// Câmpul unui element; „a.b” coboară în obiectul `a`.
fn field<'a>(x: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(x, |at, part| at.get(part))
}

struct Row<'a> {
    check: &'a Check,
    got: Result<f64, String>,
}

impl Row<'_> {
    /// Abaterea relativă față de valoarea de mână (față de 1 când aceea e zero).
    fn deviation(&self) -> Option<f64> {
        let got = *self.got.as_ref().ok()?;
        let (a, b) = if self.check.abs {
            (got.abs(), self.check.hand.abs())
        } else {
            (got, self.check.hand)
        };
        Some((a - b) / if b == 0.0 { 1.0 } else { b.abs() })
    }
    fn passes(&self) -> bool {
        self.deviation()
            .is_some_and(|d| d.abs() <= self.check.tol.unwrap_or(TOLERANCE))
    }
}

fn run(e: &Example) -> Vec<Row<'_>> {
    let answer = woodcalc_core::ipc::run(&e.request.cmd, &e.request.args);
    e.checks
        .iter()
        .map(|check| {
            let got = answer.as_ref().map_err(Clone::clone).and_then(|a| {
                lookup(a, &check.path)?
                    .as_f64()
                    .ok_or_else(|| "valoarea din răspuns nu e număr".to_string())
            });
            Row { check, got }
        })
        .collect()
}

/// 4 cifre semnificative, cu virgulă zecimală.
fn show(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let digits = (3 - x.abs().log10().floor() as i32).clamp(0, 8) as usize;
    let s = format!("{x:.digits$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    s.replace('.', ",")
}

fn dossier(all: &[(String, Example)]) -> String {
    let mut out = String::new();
    let total: usize = all.iter().map(|(_, e)| e.checks.len()).sum();
    writeln!(
        out,
        "# Dosar de validare WoodCalc\n\n\
         Exemple rezolvate de mână, după normele citate la fiecare, comparate cu rezultatele \
         programului. Fișierul este scris de testul `validation` din `woodcalc-core`: fiecare \
         exemplu se rulează la fiecare versiune, iar o abatere peste toleranță face testele să \
         pice. Valorile din coloana „WoodCalc” sunt cele ale versiunii curente.\n\n\
         {} exemple, {total} mărimi comparate. Toleranța este de {}% dacă exemplul nu spune \
         altfel (valorile de mână sunt scrise cu 4 cifre).\n",
        all.len(),
        show(TOLERANCE * 100.0)
    )
    .unwrap();
    writeln!(out, "## Cuprins\n").unwrap();
    for (k, (_, e)) in all.iter().enumerate() {
        writeln!(out, "{}. {}", k + 1, e.title).unwrap();
    }
    for (k, (name, e)) in all.iter().enumerate() {
        writeln!(out, "\n## {}. {}\n", k + 1, e.title).unwrap();
        writeln!(out, "Referință: {}  ", e.source).unwrap();
        writeln!(
            out,
            "Comanda: `{}` · fișierul exemplului: `{name}.json`\n",
            e.request.cmd
        )
        .unwrap();
        writeln!(out, "**Date**\n").unwrap();
        for d in &e.data {
            writeln!(out, "- {d}").unwrap();
        }
        writeln!(
            out,
            "\n**Calcul de mână și comparație**\n\n\
             | Mărime | Calcul de mână | De mână | WoodCalc | Abatere |\n\
             |---|---|---:|---:|---:|"
        )
        .unwrap();
        for row in run(e) {
            let c = row.check;
            let unit = if c.unit.is_empty() {
                String::new()
            } else {
                format!(" [{}]", c.unit)
            };
            let (got, dev) = match (&row.got, row.deviation()) {
                (Ok(g), Some(d)) => (
                    show(if c.abs { g.abs() } else { *g }),
                    format!("{}%", show((d * 1e4).round() / 100.0)),
                ),
                _ => ("lipsește".into(), "—".into()),
            };
            writeln!(
                out,
                "| {}{unit} | {} | {} | {got} | {dev} |",
                c.what,
                c.calc.replace('|', "\\|"),
                show(if c.abs { c.hand.abs() } else { c.hand }),
            )
            .unwrap();
        }
        for n in &e.notes {
            writeln!(out, "\n{n}").unwrap();
        }
    }
    out
}

#[test]
fn hand_calculations_match_the_program() {
    let all = examples();
    assert!(!all.is_empty(), "niciun exemplu în tests/validation/cases");
    let mut failed = Vec::new();
    for (name, e) in &all {
        for row in run(e) {
            if row.passes() {
                continue;
            }
            let c = row.check;
            failed.push(match (&row.got, row.deviation()) {
                (Ok(got), Some(d)) => format!(
                    "{name} · {}: de mână {} {}, programul {} ({:+.2}%, toleranța {}%)",
                    c.what,
                    show(c.hand),
                    c.unit,
                    show(*got),
                    d * 100.0,
                    show(c.tol.unwrap_or(TOLERANCE) * 100.0)
                ),
                (Err(why), _) => format!("{name} · {}: {why}", c.what),
                (Ok(_), None) => unreachable!(),
            });
        }
    }
    assert!(
        failed.is_empty(),
        "{} mărimi diferă de calculul de mână:\n\n{}\n",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn the_dossier_is_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/validare.md");
    let text = dossier(&examples());
    if std::env::var_os("UPDATE_VALIDATION").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let changed = old
        .lines()
        .zip(text.lines())
        .position(|(a, b)| a != b)
        .or((old.lines().count() != text.lines().count()).then_some(0));
    if let Some(line) = changed {
        panic!(
            "docs/validare.md nu mai corespunde exemplelor (de la rândul {}):\n  în fișier: {}\n  acum:      {}\n\n\
             Rescrie-l cu: UPDATE_VALIDATION=1 cargo test -p woodcalc-core --test validation",
            line + 1,
            old.lines().nth(line).unwrap_or(""),
            text.lines().nth(line).unwrap_or("")
        );
    }
}

#[test]
fn a_path_finds_its_value() {
    let answer: Value = serde_json::from_str(
        r#"{"checks": [{"reference": "6.1", "values": [{"symbol": "a", "value": 2.5}]},
                       {"reference": "6.2", "values": [{"symbol": "b", "value": 4.0}]}]}"#,
    )
    .unwrap();
    let path: Vec<Value> =
        serde_json::from_str(r#"["checks", {"reference": "6.2"}, "values", 0, "value"]"#).unwrap();
    assert_eq!(lookup(&answer, &path).unwrap(), 4.0);
    let missing: Vec<Value> = serde_json::from_str(r#"["checks", {"reference": "9"}]"#).unwrap();
    assert!(lookup(&answer, &missing)
        .unwrap_err()
        .contains("niciun element"));
    assert_eq!(show(12.3456), "12,35");
    assert_eq!(show(0.012345), "0,01235");
    assert_eq!(show(1500.4), "1500");
    assert_eq!(show(-3.0), "-3");
}
