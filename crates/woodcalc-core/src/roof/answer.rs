//! Răspunsul șarpantei pentru interfață, fără detaliile pe care nu le arată nimeni.
//!
//! O șarpantă cu vânt pe toate zonele are zeci de combinații, iar fiecare grindă (căprior, pană,
//! căprior de colț) vine cu diagramele și cu lista de verificări ale fiecăreia; la fel fiecare pop
//! și contrafișă. Interfața, breviarul și exporturile arată doar combinația determinantă a
//! fiecărei piese; de la celelalte folosesc numele, utilizarea maximă și eforturile. Cu toate
//! detaliile, răspunsul unei șarpante mari trece de 19 MB și cea mai mare parte a așteptării e
//! transportul lui, nu calculul.

use serde_json::Value;

/// Golește, la combinațiile care nu sunt determinante, diagramele și lista de verificări.
/// Rămân la locul lor: combinația, reacțiunile, eforturile, utilizarea maximă și `ok`, iar
/// indicii (`governing`, numărul de combinații) nu se schimbă.
///
/// Lucrează pe JSON, nu pe tipuri, ca să prindă orice grindă sau piesă din răspuns, oriunde
/// ar fi pusă (șarpantă pe contur, colț, dolie, piese adăugate de acum încolo):
/// - o analiză de grindă = obiect cu `governing` și `combos` (fiecare cu `diagrams`);
/// - un raport de piesă = obiect cu `governing` și `results` (fiecare cu `report`).
pub fn slim_answer(v: &mut Value) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(slim_answer),
        Value::Object(o) => {
            if o.contains_key("governing") {
                let governing = o["governing"].as_u64();
                for list in ["combos", "results"] {
                    if let Some(Value::Array(items)) = o.get_mut(list) {
                        for (i, item) in items.iter_mut().enumerate() {
                            if Some(i as u64) != governing {
                                slim_combination(item);
                            }
                        }
                    }
                }
            }
            o.values_mut().for_each(slim_answer);
        }
        _ => {}
    }
}

/// O combinație (de grindă sau de piesă) fără diagrame și fără lista verificărilor.
fn slim_combination(item: &mut Value) {
    let Some(checks) = item.pointer_mut("/report/checks") else {
        return;
    };
    if let Value::Array(checks) = checks {
        checks.clear();
    }
    if let Some(Value::Array(diagrams)) = item.get_mut("diagrams") {
        diagrams.clear();
    }
}
