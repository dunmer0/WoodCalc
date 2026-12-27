//! Lista de debitare și totalurile pe secțiuni, plăci și feronerie.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use wc_common::units::in_kg_m3;
use wc_materials::StrengthClass;

use crate::model::{ExportModel, HardwareKind, Part};

/// Un rând din lista de debitare: piese identice (secțiune, material, lungime la cm, tăieturi).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WoodRow {
    /// Marca piesei („P1”…), aceeași în listă, pe planșe și în IFC
    pub mark: String,
    pub group: String,
    pub material: String,
    pub b: f64,
    pub h: f64,
    pub count: u32,
    pub length: f64,
    pub angles: String,
    /// Volumul total [m³]
    pub volume: f64,
    pub places: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionTotal {
    pub material: String,
    pub b: f64,
    pub h: f64,
    pub count: u32,
    pub length: f64,
    pub volume: f64,
    /// Masa la densitatea medie [kg]
    pub mass: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelRow {
    pub name: String,
    pub area: f64,
    pub places: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareRow {
    pub kind: HardwareKind,
    pub name: String,
    pub count: u32,
    pub mass: Option<f64>,
    pub places: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Takeoff {
    pub wood: Vec<WoodRow>,
    pub sections: Vec<SectionTotal>,
    pub panels: Vec<PanelRow>,
    pub hardware: Vec<HardwareRow>,
    pub volume: f64,
    pub volume_order: f64,
    pub mass: f64,
    pub notes: Vec<String>,
}

type Key = (String, String, i64, i64, i64, String, String);

fn key(p: &Part) -> Key {
    let r = |x: f64| (x * 10.0).round() as i64;
    (
        p.group.clone(),
        p.material.clone(),
        r(p.b),
        r(p.h),
        -((p.cut_length() * 100.0).round() as i64), // întâi piesele lungi
        p.angles.clone(),
        p.work(),
    )
}

/// Mărcile pieselor (L1, L2… de la lemn; P1 e nume de perete): piesele identice din tot proiectul au aceeași marcă.
pub struct Marks(BTreeMap<Key, usize>);

impl Marks {
    pub fn new(m: &ExportModel) -> Self {
        let mut keys: BTreeMap<Key, usize> = BTreeMap::new();
        for p in m.sources.iter().flat_map(|s| &s.parts) {
            keys.entry(key(p)).or_insert(0);
        }
        for (i, v) in keys.values_mut().enumerate() {
            *v = i + 1;
        }
        Self(keys)
    }

    pub fn of(&self, p: &Part) -> String {
        self.0
            .get(&key(p))
            .map_or(String::new(), |i| format!("L{i}"))
    }
}

/// Densitatea medie a clasei [kg/m³]; `None` pentru un material necunoscut.
pub fn density(material: &str) -> Option<f64> {
    StrengthClass::ALL
        .iter()
        .find(|c| c.name().eq_ignore_ascii_case(material))
        .map(|c| in_kg_m3(c.props().rho_mean))
}

fn note_place(v: &mut Vec<String>, s: String) {
    if !s.is_empty() && !v.contains(&s) {
        v.push(s);
    }
}

pub fn takeoff(m: &ExportModel) -> Takeoff {
    let marks = Marks::new(m);
    let mut wood: BTreeMap<Key, WoodRow> = BTreeMap::new();
    let mut panels: BTreeMap<String, PanelRow> = BTreeMap::new();
    // bucăți, masa unei bucăți, locurile
    type Hw = (f64, Option<f64>, Vec<String>);
    let mut hw: BTreeMap<(HardwareKind, String), Hw> = BTreeMap::new();
    let mut notes = Vec::new();
    for s in m.sources.iter().filter(|s| s.count > 0) {
        for p in &s.parts {
            let r = wood.entry(key(p)).or_insert_with(|| WoodRow {
                mark: marks.of(p),
                group: p.group.clone(),
                material: p.material.clone(),
                b: p.b,
                h: p.h,
                count: 0,
                length: p.cut_length(),
                angles: p.angles.clone(),
                volume: 0.0,
                places: Vec::new(),
            });
            r.count += s.count;
            r.volume = r.count as f64 * r.b * r.h * 1e-6 * r.length;
            note_place(&mut r.places, s.name.clone());
        }
        for a in &s.panels {
            let r = panels.entry(a.name.clone()).or_insert_with(|| PanelRow {
                name: a.name.clone(),
                area: 0.0,
                places: Vec::new(),
            });
            r.area += a.area * s.count as f64;
            note_place(&mut r.places, s.name.clone());
        }
        for x in &s.hardware {
            let r = hw.entry((x.kind, x.name.clone())).or_default();
            r.0 += x.count * s.count as f64;
            r.1 = r.1.or(x.mass);
            let place = if x.place.is_empty() {
                s.name.clone()
            } else {
                format!("{}: {}", s.name, x.place)
            };
            note_place(&mut r.2, place);
        }
        for n in &s.notes {
            notes.push(format!("{}: {n}", s.name));
        }
    }
    let wood: Vec<WoodRow> = wood.into_values().collect();
    let mut sections: BTreeMap<(String, i64, i64), SectionTotal> = BTreeMap::new();
    for r in &wood {
        // aceeași cherestea, oricum ar fi pusă: 50×100 = 100×50
        let (b, h) = (r.b.min(r.h), r.b.max(r.h));
        let k = (r.material.clone(), b.round() as i64, h.round() as i64);
        let t = sections.entry(k).or_insert_with(|| SectionTotal {
            material: r.material.clone(),
            b,
            h,
            count: 0,
            length: 0.0,
            volume: 0.0,
            mass: 0.0,
        });
        t.count += r.count;
        t.length += r.count as f64 * r.length;
        t.volume += r.volume;
        t.mass += r.volume * density(&r.material).unwrap_or(0.0);
    }
    let sections: Vec<SectionTotal> = sections.into_values().collect();
    let volume: f64 = sections.iter().map(|s| s.volume).sum();
    Takeoff {
        volume,
        volume_order: volume * (1.0 + m.waste.max(0.0) / 100.0),
        mass: sections.iter().map(|s| s.mass).sum(),
        wood,
        sections,
        panels: panels.into_values().collect(),
        hardware: hw
            .into_iter()
            .map(|((kind, name), (n, mass, places))| HardwareRow {
                kind,
                name,
                count: (n - 1e-6).ceil().max(0.0) as u32,
                mass,
                places,
            })
            .collect(),
        notes,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{Hardware, PanelArea, Source};

    pub fn part(group: &str, length: f64) -> Part {
        Part {
            name: "x".into(),
            group: group.into(),
            material: "C24".into(),
            b: 100.0,
            h: 200.0,
            length,
            angles: String::new(),
            o: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            z: [0.0, 0.0, 1.0],
            cuts: vec![],
            holes: vec![],
            notches: vec![],
        }
    }

    pub fn sample() -> ExportModel {
        let src = |name: &str, count, parts| Source {
            id: name.into(),
            name: name.into(),
            kind: "structure".into(),
            count,
            storey: String::new(),
            elevation: 0.0,
            parts,
            panels: vec![PanelArea {
                name: "OSB/3 12 mm".into(),
                area: 2.5,
            }],
            hardware: vec![Hardware {
                kind: HardwareKind::Fastener,
                name: "Bulon M12×220".into(),
                count: 4.0,
                mass: None,
                place: String::new(),
            }],
            notes: vec![],
        };
        ExportModel {
            waste: 10.0,
            sources: vec![
                src("A", 2, vec![part("Grinzi", 3.996), part("Grinzi", 4.0)]),
                src("B", 1, vec![part("Grinzi", 4.0), part("Stâlpi", 2.5)]),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn identical_pieces_are_counted_across_sources() {
        let t = takeoff(&sample());
        // 3,996 m se debitează ca 4,00 m: 2·2 + 1 = 5 grinzi
        assert_eq!(t.wood.len(), 2);
        assert_eq!((t.wood[0].count, t.wood[0].mark.as_str()), (5, "L1"));
        assert_eq!(t.wood[0].places, vec!["A", "B"]);
        assert_eq!(t.sections.len(), 1);
        let v = 0.02 * (5.0 * 4.0 + 2.5);
        assert!((t.volume - v).abs() < 1e-12);
        assert!((t.volume_order - 1.1 * v).abs() < 1e-12);
        assert!((t.mass - 420.0 * v).abs() < 1e-9);
        assert_eq!(t.hardware[0].count, 12);
        assert!((t.panels[0].area - 7.5).abs() < 1e-12);
    }

    #[test]
    fn excluded_sources_do_not_count() {
        let mut m = sample();
        m.sources[0].count = 0;
        let t = takeoff(&m);
        assert_eq!(t.wood.iter().map(|r| r.count).sum::<u32>(), 2);
    }
}
