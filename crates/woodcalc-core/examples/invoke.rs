//! Execută o comandă ca stratul Tauri, din JSON pe stdin: `{"cmd": "...", "args": {...}}`.
//! Folosit pentru testarea interfeței în browser, fără fereastra Tauri.
use std::io::Read;

use serde_json::{json, Value};

fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).expect("stdin");
    let v: Value = serde_json::from_str(&s).unwrap_or(Value::Null);
    let out = match woodcalc_core::ipc::run(v["cmd"].as_str().unwrap_or(""), &v["args"]) {
        Ok(r) => r,
        Err(e) => json!({ "error": e }),
    };
    println!("{out}");
}
