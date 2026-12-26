//! Extrasul de materiale în Excel, prin `ipc::run`. Fișierul poartă ora la care a fost scris,
//! deci nu poate sta printre testele golden; aici se deschide și se caută în el ce a numărat
//! `export_takeoff` pentru același model (cazul golden `export_takeoff-01`).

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
