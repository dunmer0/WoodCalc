//! Exportul SAF al unei structuri 3D: fișierul citit înapoi are aceleași încărcări ca în
//! calculul WoodCalc. Pentru fiecare caz de încărcare, rezultanta și momentul rezultant al
//! încărcărilor din fișier trebuie să echilibreze reacțiunile calculate de WoodCalc.

use calamine::{Data, Reader, Xlsx};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Cursor;

type V3 = [f64; 3];
type Rows = Vec<BTreeMap<String, Data>>;

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sheets(bytes: Vec<u8>) -> BTreeMap<String, Rows> {
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).unwrap();
    let names = book.sheet_names().to_vec();
    names
        .into_iter()
        .map(|n| {
            let range = book.worksheet_range(&n).unwrap();
            let mut rows = range.rows();
            let head: Vec<String> = rows.next().unwrap().iter().map(|c| c.to_string()).collect();
            let rows = rows
                .map(|r| head.iter().cloned().zip(r.iter().cloned()).collect())
                .collect();
            (n, rows)
        })
        .collect()
}

fn text(r: &BTreeMap<String, Data>, k: &str) -> String {
    r.get(k).map(|c| c.to_string()).unwrap_or_default()
}
fn num(r: &BTreeMap<String, Data>, k: &str) -> f64 {
    match r.get(k) {
        Some(Data::Float(x)) => *x,
        Some(Data::Int(x)) => *x as f64,
        other => panic!("{k}: nu e număr ({other:?})"),
    }
}

/// Structura carportului înregistrat în testele golden: vânt pe zone, zăpadă aglomerată.
fn carport() -> Value {
    let case = include_str!("golden/cases/analyze_structure3d-01.json");
    let request: Value = serde_json::from_str(case).unwrap();
    request["args"]["input"].clone()
}

/// (rezultanta, momentul față de origine) ale încărcărilor fiecărui caz din fișier.
fn load_resultants(book: &BTreeMap<String, Rows>) -> BTreeMap<String, (V3, V3)> {
    let nodes: BTreeMap<String, V3> = book["StructuralPointConnection"]
        .iter()
        .map(|r| {
            let p = ["X", "Y", "Z"].map(|a| num(r, &format!("Coordinate {a} [m]")));
            (text(r, "Name"), p)
        })
        .collect();
    // bara → (originea, axele locale)
    let members: BTreeMap<String, (V3, [V3; 3])> = book["StructuralCurveMember"]
        .iter()
        .map(|r| {
            let (a, b) = (nodes[&text(r, "Begin node")], nodes[&text(r, "End node")]);
            let l = num(r, "Length [m]");
            let ex: V3 = std::array::from_fn(|q| (b[q] - a[q]) / l);
            assert_eq!(text(r, "LCS"), "z by vector");
            let ez = ["X", "Y", "Z"].map(|a| num(r, &format!("Coordinate {a} [m]")));
            (text(r, "Name"), (a, [ex, cross(ez, ex), ez]))
        })
        .collect();
    let axis = |r: &BTreeMap<String, Data>, axes: &[V3; 3]| -> V3 {
        let k = ["X", "Y", "Z"]
            .iter()
            .position(|a| *a == text(r, "Direction"))
            .unwrap();
        if text(r, "Coordinate system") == "Local" {
            axes[k]
        } else {
            std::array::from_fn(|q| if q == k { 1.0 } else { 0.0 })
        }
    };
    let mut out: BTreeMap<String, (V3, V3)> = BTreeMap::new();
    let mut add = |case: String, at: V3, f: V3| {
        let (sum, moment) = out.entry(case).or_default();
        let m = cross(at, f);
        for q in 0..3 {
            sum[q] += f[q];
            moment[q] += m[q];
        }
    };
    for r in &book["StructuralCurveAction"] {
        let (origin, axes) = &members[&text(r, "Member")];
        let (x0, x1) = (num(r, "Start point [m]"), num(r, "End point [m]"));
        let q0 = num(r, "Value 1 [kN/m]");
        let q1 = if text(r, "Distribution") == "Trapez" {
            num(r, "Value 2 [kN/m]")
        } else {
            q0
        };
        assert_eq!(text(r, "Location"), "Length");
        assert_eq!(text(r, "Coordinate definition"), "Absolute");
        // trapezul = două triunghiuri, fiecare cu rezultanta la o treime
        let l = x1 - x0;
        let dir = axis(r, axes);
        for (f, x) in [
            (q0 * l / 2.0, x0 + l / 3.0),
            (q1 * l / 2.0, x0 + 2.0 * l / 3.0),
        ] {
            let at = std::array::from_fn(|q| origin[q] + axes[0][q] * x);
            add(text(r, "Load case"), at, dir.map(|d| d * f));
        }
    }
    for r in book.get("StructuralPointAction").into_iter().flatten() {
        let f = num(r, "Value [kN]");
        let (at, dir) = if text(r, "Force action") == "On beam" {
            let (origin, axes) = &members[&text(r, "Reference member")];
            let x = num(r, "Position x [m]");
            (
                std::array::from_fn(|q| origin[q] + axes[0][q] * x),
                axis(r, axes),
            )
        } else {
            let global = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            (nodes[&text(r, "Reference node")], axis(r, &global))
        };
        add(text(r, "Load case"), at, dir.map(|d| d * f));
    }
    out
}

fn export(input: &Value, exact: bool) -> Value {
    let info = json!({ "project": "Probă", "stamp": "2026-12-26T21:30:00", "exact_loads": exact });
    woodcalc_core::ipc::run("export_saf", &json!({ "input": input, "info": info })).unwrap()
}

fn file(export: &Value) -> Vec<u8> {
    serde_json::from_value(export["file"].clone()).unwrap()
}

#[test]
fn exported_loads_balance_the_reactions_of_every_case() {
    let input = carport();
    let analysis =
        woodcalc_core::ipc::run("analyze_structure3d", &json!({ "input": input })).unwrap();
    let nodes = input["nodes"].as_array().unwrap();
    for exact in [true, false] {
        let out = export(&input, exact);
        let book = sheets(file(&out));
        let loads = load_resultants(&book);
        let cases = &book["StructuralLoadCase"];
        assert_eq!(cases.len(), out["cases"].as_u64().unwrap() as usize);
        assert!(cases.len() >= 10, "vântul pe zone dă multe cazuri");
        for case in cases {
            // cazul poartă numele acțiunii din calcul
            let name = text(case, "Description");
            let k = analysis["actions"]
                .as_array()
                .unwrap()
                .iter()
                .position(|a| a["name"] == name.as_str())
                .unwrap_or_else(|| panic!("acțiunea „{name}” lipsește din calcul"));
            let (mut sum, mut moment) = ([0.0; 3], [0.0; 3]);
            for r in analysis["cases"][k]["reactions"].as_array().unwrap() {
                let f: [f64; 6] = serde_json::from_value(r["f"].clone()).unwrap();
                let n = &nodes[r["node"].as_u64().unwrap() as usize];
                let at = ["x", "y", "z"].map(|a| n[a].as_f64().unwrap());
                let m = cross(at, [f[0], f[1], f[2]]);
                for q in 0..3 {
                    sum[q] += f[q];
                    moment[q] += m[q] + f[q + 3];
                }
            }
            let (load, load_moment) = loads[&text(case, "Name")];
            for q in 0..3 {
                assert!(
                    (load[q] + sum[q]).abs() < 1e-6,
                    "{name} (exact: {exact}): forța pe axa {q}: încărcări {} kN, reacțiuni {} kN",
                    load[q],
                    sum[q]
                );
                assert!(
                    (load_moment[q] + moment[q]).abs() < 1e-5,
                    "{name} (exact: {exact}): momentul pe axa {q}: încărcări {} kNm, reacțiuni {} kNm",
                    load_moment[q],
                    moment[q]
                );
            }
        }
    }
}

#[test]
fn simplified_loads_are_far_fewer_and_the_model_is_whole() {
    let input = carport();
    let (exact, short) = (export(&input, true), export(&input, false));
    let (n_exact, n_short) = (
        exact["loads"].as_u64().unwrap(),
        short["loads"].as_u64().unwrap(),
    );
    assert!(n_short * 4 < n_exact, "{n_short} față de {n_exact}");
    assert!(short["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n.as_str().unwrap().contains("trapeze")));

    let book = sheets(file(&short));
    assert_eq!(
        book["StructuralCurveMember"].len(),
        input["bars"].as_array().unwrap().len()
    );
    assert_eq!(
        book["StructuralPointSupport"].len(),
        input["supports"].as_array().unwrap().len()
    );
    // secțiunile: înălțimea întâi (pe z local), din grupele structurii
    let g = &input["sections"][1]["member"]["section"];
    let want = format!("{};{}", g["h"], g["b"]);
    assert!(
        book["StructuralCrossSection"]
            .iter()
            .any(|r| text(r, "Parameters [mm]") == want),
        "lipsește secțiunea {want}"
    );
    // combinațiile folosesc doar cazuri care există
    let cases: Vec<String> = book["StructuralLoadCase"]
        .iter()
        .map(|r| text(r, "Name"))
        .collect();
    for c in &book["StructuralLoadCombination"] {
        for (k, v) in c {
            if k.starts_with("Load Case name") && !matches!(v, Data::Empty) {
                assert!(cases.contains(&v.to_string()), "{v}");
            }
        }
    }
    // același model, același fișier
    assert!(
        file(&short) == file(&export(&input, false)),
        "fișiere diferite"
    );
}

#[test]
fn model_only_leaves_out_cases_combinations_and_loads() {
    let input = carport();
    let info = json!({ "project": "Probă", "stamp": "2026-12-26T21:30:00", "model_only": true });
    let bare =
        woodcalc_core::ipc::run("export_saf", &json!({ "input": input, "info": info })).unwrap();
    let full = export(&input, false);
    for count in ["cases", "combinations", "loads"] {
        assert_eq!(bare[count], 0, "{count}");
    }
    for count in ["nodes", "members", "supports", "hinges"] {
        assert_eq!(bare[count], full[count], "{count}");
    }
    let book = sheets(file(&bare));
    for sheet in book.keys() {
        assert!(
            !sheet.contains("Load") && !sheet.contains("Action"),
            "foaie de încărcări în fișierul doar cu modelul: {sheet}"
        );
    }
    assert_eq!(
        book["StructuralCurveMember"],
        sheets(file(&full))["StructuralCurveMember"]
    );
}
