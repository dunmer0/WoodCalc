//! Fișierele exportate care nu pot sta printre testele golden, prin `ipc::run`.
//!
//! - Extrasul de materiale în Excel poartă ora la care a fost scris. Aici se deschide și se
//!   caută în el ce a numărat `export_takeoff` pentru același model (cazul `export_takeoff-01`).
//! - Planșele în DXF sunt un text cu coordonate rotunjite la 4 zecimale; o coordonată aflată la
//!   limita rotunjirii iese altfel pe alt procesor, deci amprenta textului nu e stabilă. Aici se
//!   citește desenul și se compară cu foile din `export_sheets` (cazul `export_sheets-01`).

use calamine::{Reader, Xlsx};
use serde_json::Value;
use std::io::Cursor;

#[test]
fn the_workbook_holds_what_the_takeoff_counted() {
    let case = include_str!("golden/cases/export_takeoff-01.json");
    let request: Value = serde_json::from_str(case).unwrap();
    let args = &request["args"];
    let takeoff = woodcalc_core::ipc::run("export_takeoff", args).unwrap();
    let file = woodcalc_core::ipc::run("export_xlsx", args).unwrap();
    let bytes: Vec<u8> = serde_json::from_value(file).unwrap();

    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).unwrap();
    assert_eq!(
        book.sheet_names(),
        ["Sumar", "Debitare", "Plăci", "Feronerie", "Note"]
    );
    let mut cells = |sheet: &str| -> Vec<String> {
        let range = book.worksheet_range(sheet).unwrap();
        range
            .rows()
            .flatten()
            .map(|c| c.to_string())
            .filter(|c| !c.is_empty())
            .collect()
    };
    let names = |list: &str| -> Vec<String> {
        takeoff[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["name"].as_str().unwrap().to_string())
            .collect()
    };

    let hardware = cells("Feronerie");
    for name in names("hardware") {
        assert!(hardware.contains(&name), "lipsește din Feronerie: {name}");
    }
    let panels = cells("Plăci");
    for name in names("panels") {
        assert!(panels.contains(&name), "lipsește din Plăci: {name}");
    }
    let wood = takeoff["wood"].as_array().unwrap().len();
    let rows = book.worksheet_range("Debitare").unwrap().height();
    assert!(rows > wood, "Debitare: {rows} rânduri pentru {wood} piese");
}

#[test]
fn the_dxf_draws_every_sheet() {
    let case = include_str!("golden/cases/export_sheets-01.json");
    let request: Value = serde_json::from_str(case).unwrap();
    let args = &request["args"];
    let sheets = woodcalc_core::ipc::run("export_sheets", args).unwrap();
    let dxf = woodcalc_core::ipc::run("export_dxf", args).unwrap();
    let dxf = dxf.as_str().unwrap();

    // perechi (cod, valoare), cum le citește un program CAD
    let lines: Vec<&str> = dxf.split("\r\n").collect();
    let pairs: Vec<(&str, &str)> = lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| (p[0].trim(), p[1]))
        .collect();
    assert_eq!(pairs.first(), Some(&("0", "SECTION")));
    assert_eq!(pairs.last(), Some(&("0", "EOF")));
    for (code, value) in &pairs {
        let code: u32 = code
            .parse()
            .unwrap_or_else(|_| panic!("cod greșit: {code}"));
        if (10..60).contains(&code) {
            let x: f64 = value
                .parse()
                .unwrap_or_else(|_| panic!("număr greșit: {value}"));
            assert!(x.is_finite());
        }
    }
    let entities = |kind: &str| pairs.iter().filter(|p| *p == &("0", kind)).count();
    let sheets = sheets.as_array().unwrap();
    assert!(!sheets.is_empty());
    assert!(entities("LINE") > 100 * sheets.len(), "prea puține linii");
    assert!(entities("TEXT") > sheets.len(), "lipsesc textele");
}
