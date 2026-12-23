//! Planșele ca DXF R12 (ASCII, ANSI 1250), citit de orice program CAD.
//!
//! Fiecare planșă e desenată în spațiul model la mărimea reală (mm): geometria e 1:1, iar chenarul
//! și textele sunt mărite cu scara planșei.

use std::fmt::Write;

use serde::{Deserialize, Serialize};
use wc_common::geom::P2;

use crate::sheet::Sheet;
use crate::{Entity, Layer};

/// Un detaliu de îmbinare, în mm pe hârtie la scara 1:`real`. În DXF se desenează o singură dată,
/// la mărimea reală (foile cu detalii, fiecare la altă scară, nu intră).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detail {
    pub title: String,
    pub w: f64,
    pub h: f64,
    /// Scara (mm reali pe un mm de desen)
    pub real: f64,
    pub entities: Vec<Entity>,
}

/// Textul în ANSI 1250, un caracter = un octet; ce nu există se înlocuiește cu ceva citibil.
fn ansi(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            'ă' => o.push('\u{e3}'),
            'Ă' => o.push('\u{c3}'),
            'â' | 'Â' | 'î' | 'Î' | '×' | '·' | '±' | 'ö' | 'ü' | 'é' => o.push(c),
            'ș' | 'ş' => o.push('\u{ba}'),
            'Ș' | 'Ş' => o.push('\u{aa}'),
            'ț' | 'ţ' => o.push('\u{fe}'),
            'Ț' | 'Ţ' => o.push('\u{de}'),
            'Ø' | '⌀' | 'ø' => o.push_str("%%c"),
            '°' => o.push_str("%%d"),
            '–' | '—' | '−' => o.push('-'),
            '„' | '”' | '“' => o.push('"'),
            'α' => o.push_str("alfa"),
            '₀'..='₉' => o.push(char::from(b'0' + (c as u32 - 0x2080) as u8)),
            'ₛ' => o.push('s'),
            '²' => o.push('2'),
            '³' => o.push('3'),
            '≈' => o.push('~'),
            '\n' | '\r' => o.push(' '),
            c if c.is_ascii() => o.push(c),
            _ => o.push('?'),
        }
    }
    o
}

struct Writer(String);

impl Writer {
    fn g(&mut self, code: i32, v: impl std::fmt::Display) {
        let _ = write!(self.0, "{code}\r\n{v}\r\n");
    }
    fn pt(&mut self, code: i32, p: P2) {
        self.g(code, format!("{:.4}", p[0]));
        self.g(code + 10, format!("{:.4}", p[1]));
        self.g(code + 20, "0.0");
    }
    fn entity(&mut self, e: &Entity) {
        match e {
            Entity::Line { a, b, l } => {
                self.g(0, "LINE");
                self.g(8, l.name());
                self.pt(10, *a);
                self.pt(11, *b);
            }
            Entity::Circle { c, r, l } => {
                self.g(0, "CIRCLE");
                self.g(8, l.name());
                self.pt(10, *c);
                self.g(40, format!("{r:.4}"));
            }
            Entity::Text {
                p,
                h,
                s,
                anchor,
                angle,
                l,
            } => {
                if s.trim().is_empty() {
                    return;
                }
                self.g(0, "TEXT");
                self.g(8, l.name());
                self.pt(10, *p);
                self.g(40, format!("{h:.4}"));
                self.g(1, ansi(s));
                self.g(50, format!("{angle:.4}"));
                self.g(7, "WC");
                let j = if *anchor < 0.25 {
                    0
                } else if *anchor < 0.75 {
                    1
                } else {
                    2
                };
                if j > 0 {
                    self.g(72, j);
                    self.pt(11, *p);
                }
            }
        }
    }
}

/// DXF-ul complet. Fiecare caracter din rezultat este un octet (0–255) al fișierului.
pub fn dxf(sheets: &[Sheet], details: &[Detail]) -> String {
    let mut w = Writer(String::new());
    w.g(0, "SECTION");
    w.g(2, "HEADER");
    w.g(9, "$ACADVER");
    w.g(1, "AC1009");
    w.g(9, "$DWGCODEPAGE");
    w.g(3, "ANSI_1250");
    w.g(0, "ENDSEC");
    w.g(0, "SECTION");
    w.g(2, "TABLES");
    w.g(0, "TABLE");
    w.g(2, "LTYPE");
    w.g(70, 1);
    w.g(0, "LTYPE");
    w.g(2, "CONTINUOUS");
    w.g(70, 0);
    w.g(3, "Solid line");
    w.g(72, 65);
    w.g(73, 0);
    w.g(40, "0.0");
    w.g(0, "ENDTAB");
    w.g(0, "TABLE");
    w.g(2, "LAYER");
    w.g(70, Layer::ALL.len());
    for l in Layer::ALL {
        w.g(0, "LAYER");
        w.g(2, l.name());
        w.g(70, 0);
        w.g(
            62,
            match l {
                Layer::Lemn => 7,
                Layer::Metal => 5,
                Layer::Cote => 8,
                Layer::Marci => 1,
                Layer::Texte => 7,
                Layer::Cartus => 9,
            },
        );
        w.g(6, "CONTINUOUS");
    }
    w.g(0, "ENDTAB");
    w.g(0, "TABLE");
    w.g(2, "STYLE");
    w.g(70, 1);
    w.g(0, "STYLE");
    w.g(2, "WC");
    w.g(70, 0);
    w.g(40, "0.0");
    w.g(41, "0.9");
    w.g(50, "0.0");
    w.g(71, 0);
    w.g(42, "2.5");
    w.g(3, "arial.ttf");
    w.g(4, "");
    w.g(0, "ENDTAB");
    w.g(0, "ENDSEC");
    w.g(0, "SECTION");
    w.g(2, "ENTITIES");
    let mut x = 0.0;
    let mut row = 0.0f64;
    for s in sheets.iter().filter(|s| !s.details) {
        for e in &s.entities {
            w.entity(&e.placed(s.scale, [x, 0.0]));
        }
        x += s.w * s.scale * 1.05;
        row = row.max(s.h * s.scale);
    }
    // detaliile, pe rândul de sub planșe
    x = 0.0;
    for d in details {
        let k = d.real;
        let y = -(d.h * k) * 1.3 - 0.05 * row;
        for e in &d.entities {
            w.entity(&e.placed(k, [x, y]));
        }
        w.entity(&Entity::Text {
            p: [x, y + d.h * k * 1.04],
            h: 3.5 * k,
            s: d.title.clone(),
            anchor: 0.0,
            angle: 0.0,
            l: Layer::Texte,
        });
        x += d.w * k * 1.15;
    }
    w.g(0, "ENDSEC");
    w.g(0, "EOF");
    w.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_single_byte() {
        let t = Entity::Text {
            p: [1.0, 2.0],
            h: 2.5,
            s: "Șarpantă Ø12 – țiglă ₂ λ".into(),
            anchor: 0.5,
            angle: 0.0,
            l: Layer::Texte,
        };
        let s = Sheet {
            title: "t".into(),
            number: 1,
            w: 420.0,
            h: 297.0,
            scale: 50.0,
            details: false,
            entities: vec![t],
        };
        let d = dxf(&[s], &[]);
        assert!(d.chars().all(|c| (c as u32) < 256));
        assert!(d.contains("\u{aa}arpant\u{e3} %%c12 - \u{fe}igl\u{e3} 2 ?"));
        assert!(d.contains("50.0000\r\n20\r\n100.0000"));
    }
}
