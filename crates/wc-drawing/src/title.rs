//! Chenarul planșei și cartușul: rânduri de celule cu titlu și conținut, la alegerea utilizatorului.
//!
//! Conținutul unei celule e text liber în care câmpurile dintre acolade ([`FIELDS`]) se înlocuiesc
//! cu datele proiectului. Bucățile dintre „ · ” ale căror câmpuri sunt toate goale dispar.

use serde::{Deserialize, Serialize};
use wc_common::geom::P2;
use wc_takeoff::Info;

use crate::sheet::Sheet;
use crate::{text_width, Entity, Layer};

/// Câmpurile din conținut și numele lor în interfață
pub const FIELDS: [(&str, &str); 16] = [
    ("obiectiv", "Obiectiv"),
    ("numar", "Nr. proiect"),
    ("beneficiar", "Beneficiar"),
    ("amplasament", "Amplasament"),
    ("faza", "Faza"),
    ("data", "Data"),
    ("plansa", "Titlul planșei"),
    ("nr", "Nr. planșei"),
    ("total", "Total planșe"),
    ("scara", "Scara"),
    ("firma", "Firma"),
    ("adresa", "Adresa firmei"),
    ("cui", "CUI / Reg. Com."),
    ("contact", "Telefon / e-mail"),
    ("proiectat", "Proiectant"),
    ("verificat", "Verificator"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Titlul mic de deasupra (poate lipsi)
    #[serde(default)]
    pub label: String,
    /// Text liber cu câmpuri, ex. „{nr} / {total}”
    #[serde(default)]
    pub value: String,
    /// Partea din lățimea rândului, față de celelalte celule
    #[serde(default = "one")]
    pub width: f64,
    /// Înălțimea textului [mm]
    #[serde(default = "text")]
    pub size: f64,
}

fn one() -> f64 {
    1.0
}
fn text() -> f64 {
    3.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// Înălțimea [mm]
    pub height: f64,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleBlock {
    /// De la stânga cartușului până la marginea din dreapta a foii [mm]. La 190, planșa pliată la
    /// A4 (210) arată tot cartușul și lasă 20 pentru perforare.
    pub reach: f64,
    /// Lățimea coloanei cu logo din stânga [mm]; 0 = fără logo
    #[serde(default)]
    pub logo: f64,
    /// De sus în jos
    pub rows: Vec<Row>,
    /// Marginea de îndosariere (stânga) și celelalte margini [mm]
    pub left: f64,
    pub edge: f64,
}

fn row(height: f64, cells: &[(&str, &str, f64)]) -> Row {
    Row {
        height,
        cells: cells
            .iter()
            .map(|(label, value, width)| Cell {
                label: label.to_string(),
                value: value.to_string(),
                width: *width,
                size: text(),
            })
            .collect(),
    }
}

impl Default for TitleBlock {
    fn default() -> Self {
        Self {
            reach: 190.0,
            logo: 0.0,
            left: 20.0,
            edge: 7.0,
            rows: vec![
                row(8.0, &[("Firma", "{firma}", 1.0)]),
                row(
                    8.0,
                    &[
                        ("Obiectiv", "{obiectiv} · nr. {numar}", 110.0),
                        ("Proiectat", "{proiectat}", 70.0),
                    ],
                ),
                row(
                    8.0,
                    &[
                        (
                            "Beneficiar / amplasament",
                            "{beneficiar} · {amplasament}",
                            110.0,
                        ),
                        ("Verificat", "{verificat}", 35.0),
                        ("Data", "{data}", 35.0),
                    ],
                ),
                row(
                    8.0,
                    &[
                        ("Planșa", "{plansa}", 110.0),
                        ("Faza / scara", "{faza} · {scara}", 35.0),
                        ("Planșa nr.", "{nr} / {total}", 35.0),
                    ],
                ),
            ],
        }
    }
}

/// Modelele de la care se pornește.
pub fn presets() -> Vec<(String, TitleBlock)> {
    let full = TitleBlock {
        logo: 35.0,
        rows: vec![
            row(
                10.0,
                &[
                    ("Firma", "{firma} · {cui}", 85.0),
                    ("Adresa / contact", "{adresa} · {contact}", 60.0),
                ],
            ),
            row(
                8.0,
                &[
                    ("Obiectiv", "{obiectiv}", 110.0),
                    ("Proiect nr.", "{numar}", 35.0),
                ],
            ),
            row(
                8.0,
                &[
                    ("Beneficiar", "{beneficiar}", 70.0),
                    ("Amplasament", "{amplasament}", 75.0),
                ],
            ),
            row(
                8.0,
                &[
                    ("Proiectat", "{proiectat}", 50.0),
                    ("Semnătura", "", 25.0),
                    ("Faza", "{faza}", 35.0),
                    ("Data", "{data}", 35.0),
                ],
            ),
            row(
                8.0,
                &[
                    ("Desenat", "{proiectat}", 50.0),
                    ("Semnătura", "", 25.0),
                    ("Scara", "{scara}", 35.0),
                    ("Planșa nr.", "{nr} / {total}", 35.0),
                ],
            ),
            row(
                8.0,
                &[
                    ("Verificat", "{verificat}", 50.0),
                    ("Semnătura", "", 25.0),
                    ("Planșa", "{plansa}", 70.0),
                ],
            ),
        ],
        ..Default::default()
    };
    vec![
        ("Simplu".into(), TitleBlock::default()),
        ("Cu siglă și semnături".into(), full),
    ]
}

/// O celulă așezată: rândul, celula, colțul din stânga jos și mărimea [mm]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub row: usize,
    pub cell: usize,
    pub p: P2,
    pub w: f64,
    pub h: f64,
}

impl TitleBlock {
    /// Cartușul când utilizatorul nu și-a făcut unul: cel simplu, cu loc pentru siglă dacă există.
    pub fn usual(logo: bool) -> Self {
        Self {
            logo: if logo { 32.0 } else { 0.0 },
            ..Default::default()
        }
    }

    pub fn left(&self) -> f64 {
        self.left.clamp(0.0, 50.0)
    }
    pub fn edge(&self) -> f64 {
        self.edge.clamp(0.0, 50.0)
    }

    /// Mărimea pe o hârtie `paper`: cel mult lățimea chenarului și 40 % din înălțimea hârtiei.
    pub fn size(&self, paper: P2) -> P2 {
        let h: f64 = self.rows.iter().map(row_height).sum();
        let inner = paper[0] - self.left() - self.edge();
        [
            (self.reach - self.edge()).max(40.0).min(inner),
            h.min(0.4 * paper[1]).max(0.0),
        ]
    }

    /// Celulele pe un cartuș de mărimea `size` cu colțul din stânga jos în `o`.
    pub fn cells(&self, o: P2, size: P2) -> Vec<Placed> {
        let total: f64 = self.rows.iter().map(row_height).sum();
        let k = size[1] / total.max(1e-9);
        let lg = self.logo_width(size[0]);
        let mut top = o[1] + size[1];
        let mut out = Vec::new();
        for (i, r) in self.rows.iter().enumerate() {
            let h = row_height(r) * k;
            top -= h;
            let sum: f64 = r.cells.iter().map(|c| c.width.max(0.01)).sum();
            let mut x = o[0] + lg;
            for (j, c) in r.cells.iter().enumerate() {
                let w = (size[0] - lg) * c.width.max(0.01) / sum;
                out.push(Placed {
                    row: i,
                    cell: j,
                    p: [x, top],
                    w,
                    h,
                });
                x += w;
            }
        }
        out
    }

    fn logo_width(&self, w: f64) -> f64 {
        self.logo.clamp(0.0, 0.6 * w)
    }

    /// Cartușul (fără chenarul planșei)
    pub fn draw(&self, info: &Info, s: &Sheet, total: usize, o: P2, size: P2) -> Vec<Entity> {
        if self.rows.is_empty() {
            return Vec::new();
        }
        let mut e = Vec::new();
        rect(&mut e, o, size);
        let lg = self.logo_width(size[0]);
        if lg > 0.0 {
            e.push(line([o[0] + lg, o[1]], [o[0] + lg, o[1] + size[1]]));
            let m = 1.5f64.min(lg / 4.0).min(size[1] / 4.0);
            e.push(Entity::Logo {
                p: [o[0] + m, o[1] + m],
                w: lg - 2.0 * m,
                h: size[1] - 2.0 * m,
                l: Layer::Cartus,
            });
        }
        for c in self.cells(o, size) {
            let cell = &self.rows[c.row].cells[c.cell];
            let [x, y] = c.p;
            // linia de jos și cea din stânga; marginile sunt deja trasate
            if c.row + 1 < self.rows.len() {
                e.push(line([x, y], [x + c.w, y]));
            }
            if c.cell > 0 {
                e.push(line([x, y], [x, y + c.h]));
            }
            cell_text(&mut e, cell, &fill(&cell.value, info, s, total), &c);
        }
        e
    }
}

fn row_height(r: &Row) -> f64 {
    r.height.clamp(4.0, 80.0)
}

fn line(a: P2, b: P2) -> Entity {
    Entity::Line {
        a,
        b,
        l: Layer::Cartus,
    }
}

fn rect(e: &mut Vec<Entity>, o: P2, s: P2) {
    let (x1, y1) = (o[0] + s[0], o[1] + s[1]);
    e.push(line(o, [x1, o[1]]));
    e.push(line([x1, o[1]], [x1, y1]));
    e.push(line([x1, y1], [o[0], y1]));
    e.push(line([o[0], y1], o));
}

/// Titlul mic sus, conținutul dedesubt: pe mai multe rânduri dacă are loc, altfel micșorat.
fn cell_text(e: &mut Vec<Entity>, cell: &Cell, val: &str, c: &Placed) {
    let mut txt = |y: f64, h: f64, s: String| {
        e.push(Entity::Text {
            p: [c.p[0] + 1.2, y],
            h,
            s,
            anchor: 0.0,
            angle: 0.0,
            l: Layer::Cartus,
        });
    };
    let head = if cell.label.is_empty() { 0.8 } else { 2.8 };
    if !cell.label.is_empty() {
        let fit = (c.w - 2.4) / text_width(&cell.label, 1.0);
        txt(c.p[1] + c.h - 2.4, 1.6f64.min(fit), cell.label.clone());
    }
    if val.is_empty() {
        return;
    }
    let room = [c.w - 2.4, c.h - head - 1.2];
    let mut h = cell.size.clamp(1.0, 20.0).min(room[1].max(1.0));
    let lines = loop {
        let l = wrap(val, room[0], h);
        let ok = l.iter().all(|s| text_width(s, h) <= room[0] + 1e-6)
            && (l.len() as f64 - 1.0) * h * 1.4 + h <= room[1] + 1e-6;
        if ok || h < 0.8 {
            break l;
        }
        h *= 0.95;
    };
    let n = lines.len() as f64;
    // textul stă la mijlocul spațiului de sub titlu
    let used = (n - 1.0) * h * 1.4 + h;
    let y0 = c.p[1] + 1.2 + (room[1] - used).max(0.0) / 2.0;
    for (i, s) in lines.into_iter().enumerate() {
        txt(y0 + (n - 1.0 - i as f64) * h * 1.4, h, s);
    }
}

fn wrap(s: &str, w: f64, h: f64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        match out.last_mut() {
            Some(l) if text_width(&format!("{l} {word}"), h) <= w => {
                l.push(' ');
                l.push_str(word);
            }
            _ => out.push(word.to_string()),
        }
    }
    out
}

/// Conținutul unei celule cu câmpurile înlocuite.
fn fill(value: &str, info: &Info, s: &Sheet, total: usize) -> String {
    let scale = if s.details {
        "indicată".into()
    } else if s.scale > 1.0 {
        format!("1:{:.0}", s.scale)
    } else {
        "–".into()
    };
    let field = |k: &str| -> String {
        match k {
            "obiectiv" => info.project.clone(),
            "numar" => info.number.clone(),
            "beneficiar" => info.beneficiary.clone(),
            "amplasament" => info.location.clone(),
            "faza" => info.phase.clone(),
            "data" => info.date.clone(),
            "plansa" => s.title.clone(),
            "nr" => s.number.to_string(),
            "total" => total.to_string(),
            "scara" => scale.clone(),
            "firma" => info.company.clone(),
            "adresa" => info.address.clone(),
            "cui" => info.registration.clone(),
            "contact" => info.contact.clone(),
            "proiectat" => info.engineer.clone(),
            "verificat" => info.checker.clone(),
            _ => String::new(),
        }
    };
    value
        .split(" · ")
        .filter_map(|part| {
            let (mut seen, mut any) = (false, false);
            let mut out = String::new();
            let mut rest = part;
            while let Some((a, b)) = rest.split_once('{') {
                out.push_str(a);
                let known = b
                    .split_once('}')
                    .filter(|(k, _)| FIELDS.iter().any(|f| f.0 == *k));
                match known {
                    Some((k, tail)) => {
                        let v = field(k);
                        seen = true;
                        any |= !v.trim().is_empty();
                        out.push_str(&v);
                        rest = tail;
                    }
                    // o acoladă care nu e câmp rămâne text
                    None => {
                        out.push('{');
                        rest = b;
                    }
                }
            }
            out.push_str(rest);
            (!seen || any).then(|| out.trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Chenarul planșei și cartușul din colțul din dreapta jos.
pub fn frame(tb: &TitleBlock, info: &Info, s: &Sheet, total: usize) -> Vec<Entity> {
    let (l, d) = (tb.left(), tb.edge());
    let mut e = Vec::new();
    rect(&mut e, [l, d], [s.w - l - d, s.h - 2.0 * d]);
    let size = tb.size([s.w, s.h]);
    e.extend(tb.draw(info, s, total, [s.w - d - size[0], d], size));
    e
}

/// Cartușul singur, pentru editor: desenul, celulele și modelele de pornire.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preview {
    /// Cartușul desenat
    pub block: TitleBlock,
    pub sheet: Sheet,
    pub cells: Vec<Placed>,
    pub presets: Vec<(String, TitleBlock)>,
    /// Câmpurile: cheia și numele
    pub fields: Vec<(String, String)>,
}

pub fn preview(tb: Option<&TitleBlock>, info: &Info, paper: P2, logo: bool) -> Preview {
    let default = TitleBlock::usual(logo);
    let tb = tb.unwrap_or(&default);
    let size = tb.size(paper);
    let m = 1.0;
    let mut sheet = Sheet {
        title: "Elevații pereți · Parter".into(),
        number: 2,
        w: size[0] + 2.0 * m,
        h: size[1] + 2.0 * m,
        scale: 50.0,
        details: false,
        entities: Vec::new(),
    };
    sheet.entities = tb.draw(info, &sheet, 12, [m, m], size);
    Preview {
        block: tb.clone(),
        cells: tb.cells([m, m], size),
        sheet,
        presets: presets(),
        fields: FIELDS
            .iter()
            .map(|(k, n)| (k.to_string(), n.to_string()))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Sheet {
        Sheet {
            title: "Plan pereți".into(),
            number: 3,
            w: 420.0,
            h: 297.0,
            scale: 50.0,
            details: false,
            entities: vec![],
        }
    }

    #[test]
    fn fields_are_filled_and_empty_parts_vanish() {
        let info = Info {
            project: "Casă".into(),
            location: "Oraș".into(),
            ..Default::default()
        };
        let f = |v: &str| fill(v, &info, &sheet(), 9);
        assert_eq!(f("{obiectiv} · nr. {numar}"), "Casă");
        assert_eq!(f("{beneficiar} · {amplasament}"), "Oraș");
        assert_eq!(f("R-{nr} / {total}"), "R-3 / 9");
        assert_eq!(f("Rezistență · {scara}"), "Rezistență · 1:50");
        assert_eq!(f("{altceva} {"), "{altceva} {");
        assert_eq!(f("{verificat}"), "");
    }

    #[test]
    fn every_preset_stays_inside_its_cells() {
        let info = Info {
            project: "Locuință unifamilială cu structură din lemn și anexă gospodărească".into(),
            company: "Firmă de proiectare cu nume lung S.R.L.".into(),
            ..Default::default()
        };
        for (name, tb) in presets() {
            for paper in [[297.0, 210.0], [420.0, 297.0]] {
                let size = tb.size(paper);
                let cells = tb.cells([0.0, 0.0], size);
                let low = cells.iter().map(|c| c.p[1]).fold(f64::MAX, f64::min);
                assert!(low.abs() < 1e-9, "{name}: {low}");
                for e in tb.draw(&info, &sheet(), 9, [0.0, 0.0], size) {
                    if let Entity::Text { p, h, s, .. } = e {
                        assert!(
                            cells.iter().any(|c| p[0] >= c.p[0]
                                && p[0] + text_width(&s, h) <= c.p[0] + c.w + 1e-6
                                && p[1] >= c.p[1]
                                && p[1] + h <= c.p[1] + c.h + 1e-6),
                            "{name}: {s}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn folded_sheet_shows_the_whole_block() {
        for edge in [5.0, 7.0, 10.0] {
            let tb = TitleBlock {
                edge,
                ..Default::default()
            };
            assert!((tb.size([420.0, 297.0])[0] + edge - 190.0).abs() < 1e-9);
        }
    }

    #[test]
    fn a_huge_block_leaves_room_for_the_drawing() {
        let mut tb = TitleBlock {
            reach: 5000.0,
            ..Default::default()
        };
        tb.rows.iter_mut().for_each(|r| r.height = 80.0);
        let s = tb.size([420.0, 297.0]);
        assert!((s[0] - 393.0).abs() < 1e-9 && s[1] <= 119.0);
    }
}
