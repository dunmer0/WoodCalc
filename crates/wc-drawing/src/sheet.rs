//! Așezarea vederilor pe formate, cartușul și tabelul de piese.

use serde::{Deserialize, Serialize};
use wc_common::geom::P2;
use wc_takeoff::{takeoff::Marks, ExportModel, Info};

use crate::dxf::Detail;
use crate::view::{build, View, ViewSpec};
use crate::{text_width, Entity, Layer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Paper {
    A4,
    #[default]
    A3,
    A2,
    A1,
}

impl Paper {
    /// Lățimea și înălțimea, pe lat [mm]
    pub fn size(self) -> P2 {
        match self {
            Self::A4 => [297.0, 210.0],
            Self::A3 => [420.0, 297.0],
            Self::A2 => [594.0, 420.0],
            Self::A1 => [841.0, 594.0],
        }
    }
}

/// O planșă logică: vederile unui element și tabelul pieselor lui.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetGroup {
    pub title: String,
    pub views: Vec<ViewSpec>,
    /// Tabelul cu piesele surselor din vederi
    #[serde(default)]
    pub table: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetsRequest {
    pub model: ExportModel,
    pub groups: Vec<SheetGroup>,
    #[serde(default)]
    pub paper: Paper,
    /// Scara impusă (1:x); `None` = cea mai mare la care încap vederile
    #[serde(default)]
    pub scale: Option<f64>,
    /// Detaliile de îmbinare, așezate pe foile de la sfârșit
    #[serde(default)]
    pub details: Vec<Detail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sheet {
    pub title: String,
    pub number: usize,
    /// Dimensiunea hârtiei [mm]
    pub w: f64,
    pub h: f64,
    /// Scara 1:x (1 la tabele)
    pub scale: f64,
    /// Foaie cu detalii, fiecare la scara lui
    #[serde(default)]
    pub details: bool,
    pub entities: Vec<Entity>,
}

pub const SCALES: [f64; 10] = [
    5.0, 10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 200.0, 500.0, 1000.0,
];
const LEFT: f64 = 20.0;
const EDGE: f64 = 7.0;
const TB_H: f64 = 32.0;
const TB_W: f64 = 180.0;

/// Așază dreptunghiurile pe rânduri; întoarce pentru fiecare (foaia, colțul din stânga jos).
fn pack(sizes: &[P2], area: P2) -> Option<Vec<(usize, P2)>> {
    let gap = 6.0;
    let mut out = Vec::new();
    let (mut page, mut x, mut top, mut row) = (0, 0.0, area[1], 0.0f64);
    for s in sizes {
        if s[0] > area[0] + 1e-6 || s[1] > area[1] + 1e-6 {
            return None;
        }
        if x > 0.0 && x + s[0] > area[0] {
            x = 0.0;
            top -= row + gap;
            row = 0.0;
        }
        if top - s[1] < -1e-6 {
            page += 1;
            x = 0.0;
            top = area[1];
            row = 0.0;
        }
        out.push((page, [x, top - s[1]]));
        x += s[0] + gap;
        row = row.max(s[1]);
    }
    Some(out)
}

pub fn sheets(req: &SheetsRequest) -> Vec<Sheet> {
    let marks = Marks::new(&req.model);
    let [w, h] = req.paper.size();
    let area = [w - LEFT - EDGE - 6.0, h - 2.0 * EDGE - TB_H - 6.0];
    let org = [LEFT + 3.0, EDGE + TB_H + 3.0];
    let mut out: Vec<Sheet> = Vec::new();
    for g in &req.groups {
        let views: Vec<View> = g
            .views
            .iter()
            .map(|v| build(&req.model, &marks, v))
            .filter(|v| !v.lines.is_empty())
            .collect();
        if views.is_empty() {
            continue;
        }
        let layout = |s: f64| {
            let sizes: Vec<P2> = views.iter().map(|v| v.paper_size(s)).collect();
            pack(&sizes, area).map(|p| (s, p))
        };
        let pages = |p: &[(usize, P2)]| p.last().map_or(0, |x| x.0);
        let fits: Vec<_> = SCALES.iter().filter_map(|s| layout(*s)).collect();
        // scara cea mai mare la care încap; dacă la cel mult de două ori mai mic intră pe mai
        // puține foi, aceea
        let auto = fits.first().map(|f| {
            fits.iter()
                .filter(|q| q.0 <= 2.0 * f.0 + 1e-9)
                .min_by_key(|q| pages(&q.1))
                .unwrap_or(f)
        });
        let chosen = req
            .scale
            .filter(|s| *s >= 1.0)
            .and_then(layout)
            .or_else(|| auto.cloned());
        let Some((s, pos)) = chosen else { continue };
        for page in 0..=pages(&pos) {
            let mut e = Vec::new();
            for (v, (pg, at)) in views.iter().zip(&pos) {
                if *pg == page {
                    e.extend(v.entities(s, [org[0] + at[0], org[1] + at[1]]));
                }
            }
            out.push(Sheet {
                title: g.title.clone(),
                number: 0,
                w,
                h,
                scale: s,
                details: false,
                entities: e,
            });
        }
        if g.table {
            // pe ultima foaie a vederilor dacă încape, altfel pe foi separate
            let rows = table_rows(req, &marks, g);
            let size = [table_width(), TITLE_H + (rows.len() + 1) as f64 * ROW_H];
            let last = pages(&pos);
            let used: Vec<(P2, P2)> = views
                .iter()
                .zip(&pos)
                .filter(|(_, (pg, _))| *pg == last)
                .map(|(v, (_, at))| (*at, v.paper_size(s)))
                .collect();
            match free_corner(&used, size, area) {
                Some(c) => {
                    let at = [org[0] + c[0], org[1] + c[1]];
                    let e = &mut out.last_mut().expect("foaia vederilor").entities;
                    e.push(table_title(g, at));
                    e.extend(table_block(&rows, [at[0], at[1] - TITLE_H]));
                }
                None => out.extend(table_sheets(req, g, &rows, area, org)),
            }
        }
    }
    out.extend(detail_sheets(req, area, org));
    let n = out.len();
    for (i, s) in out.iter_mut().enumerate() {
        s.number = i + 1;
        let mut e = title_block(&req.model.info, s, n);
        e.append(&mut s.entities);
        s.entities = e;
    }
    out
}

/// Foile cu detalii: fiecare detaliu cu titlul și scara lui deasupra.
fn detail_sheets(req: &SheetsRequest, area: P2, org: P2) -> Vec<Sheet> {
    let (gap, head) = (8.0, 9.0);
    let fit = |d: &Detail| {
        1f64.min((area[0] - gap) / d.w)
            .min((area[1] - gap - head) / d.h)
    };
    let sizes: Vec<P2> = req
        .details
        .iter()
        .map(|d| {
            let title = text_width(&d.title, 3.5) + 14.0; // și scara
            [
                (d.w * fit(d)).max(title.min(area[0] - gap)) + gap,
                d.h * fit(d) + gap + head,
            ]
        })
        .collect();
    let Some(pos) = pack(&sizes, area).filter(|p| !p.is_empty()) else {
        return Vec::new();
    };
    let [w, h] = req.paper.size();
    let mut out: Vec<Sheet> = (0..=pos[pos.len() - 1].0)
        .map(|_| Sheet {
            title: "Detalii de îmbinare".into(),
            number: 0,
            w,
            h,
            scale: 1.0,
            details: true,
            entities: Vec::new(),
        })
        .collect();
    for (d, (pg, at)) in req.details.iter().zip(&pos) {
        let k = fit(d);
        let o = [org[0] + at[0], org[1] + at[1]];
        let e = &mut out[*pg].entities;
        e.extend(d.entities.iter().map(|x| x.placed(k, o)));
        // o scară care nu e rotundă nu se scrie
        let scale = if k > 0.999 {
            format!(" · 1:{:.0}", d.real)
        } else {
            String::new()
        };
        e.push(Entity::Text {
            p: [o[0], o[1] + d.h * k + 3.0],
            h: 3.5,
            s: format!("{}{scale}", d.title),
            anchor: 0.0,
            angle: 0.0,
            l: Layer::Texte,
        });
    }
    out
}

type Row = [String; 6];
/// Lățimile coloanelor din tabel și înălțimea unui rând [mm]
const COLS: [f64; 6] = [12.0, 34.0, 32.0, 16.0, 12.0, 74.0];
const ROW_H: f64 = 5.0;
/// Titlul tabelului
const TITLE_H: f64 = 8.0;

fn table_width() -> f64 {
    COLS.iter().sum()
}

/// Rândurile tabelului: marca, elementul, secțiunea, lungimea, bucățile, tăieturile.
fn table_rows(req: &SheetsRequest, marks: &Marks, g: &SheetGroup) -> Vec<Row> {
    let mut sub = req.model.clone();
    sub.sources
        .retain(|s| g.views.iter().any(|v| v.sources.contains(&s.id)));
    // mărcile rămân cele ale proiectului
    let mut seen: Vec<(String, [String; 6], u32)> = Vec::new();
    for s in &sub.sources {
        for p in &s.parts {
            let mk = marks.of(p);
            match seen.iter_mut().find(|r| r.0 == mk) {
                Some(r) => r.2 += s.count.max(1),
                None => seen.push((
                    mk.clone(),
                    [
                        mk,
                        p.group.clone(),
                        format!("{:.0}×{:.0} {}", p.b, p.h, p.material),
                        format!("{:.0}", p.cut_length() * 1000.0),
                        String::new(),
                        p.angles.clone(),
                    ],
                    s.count.max(1),
                )),
            }
        }
    }
    seen.sort_by_key(|r| r.0[1..].parse::<u32>().unwrap_or(0));
    seen.into_iter()
        .map(|(_, mut r, n)| {
            r[4] = n.to_string();
            r
        })
        .collect()
}

/// O coloană de tabel cu cap, cu colțul din stânga sus în `at`.
fn table_block(rows: &[Row], at: P2) -> Vec<Entity> {
    let head = ["Marca", "Element", "Secțiune", "L [mm]", "Buc.", "Tăieturi"].map(str::to_string);
    let line = |a: P2, b: P2| Entity::Line {
        a,
        b,
        l: Layer::Cartus,
    };
    let [x0, y0] = at;
    let (x1, y1) = (x0 + table_width(), y0 - (rows.len() + 1) as f64 * ROW_H);
    let mut e: Vec<Entity> = (0..=rows.len() + 1)
        .map(|i| y0 - i as f64 * ROW_H)
        .map(|y| line([x0, y], [x1, y]))
        .collect();
    let mut x = x0;
    e.push(line([x, y0], [x, y1]));
    for (k, cw) in COLS.iter().enumerate() {
        for (i, r) in std::iter::once(&head).chain(rows).enumerate() {
            // textul prea lung se micșorează ca să intre în celulă
            let h = 2.4f64.min(2.4 * (cw - 2.0) / text_width(&r[k], 2.4).max(1e-6));
            e.push(Entity::Text {
                p: [x + 1.0, y0 - (i as f64 + 1.0) * ROW_H + 1.4],
                h,
                s: r[k].clone(),
                anchor: 0.0,
                angle: 0.0,
                l: Layer::Texte,
            });
        }
        x += cw;
        e.push(line([x, y0], [x, y1]));
    }
    e
}

fn table_title(g: &SheetGroup, at: P2) -> Entity {
    Entity::Text {
        p: [at[0], at[1] - 5.0],
        h: 3.5,
        s: format!("Listă de piese · {}", g.title),
        anchor: 0.0,
        angle: 0.0,
        l: Layer::Texte,
    }
}

/// Tabelul pe foile lui, pe coloane alăturate.
fn table_sheets(
    req: &SheetsRequest,
    g: &SheetGroup,
    rows: &[Row],
    area: P2,
    org: P2,
) -> Vec<Sheet> {
    let per_col = ((area[1] - TITLE_H - 4.0) / ROW_H).floor().max(2.0) as usize - 1;
    let step = table_width() + 6.0;
    let n_cols = ((area[0] + 6.0) / step).floor().max(1.0) as usize;
    let top = org[1] + area[1];
    let [w, h] = req.paper.size();
    rows.chunks(per_col * n_cols)
        .map(|chunk| {
            let mut entities = vec![table_title(g, [org[0], top])];
            for (c, col) in chunk.chunks(per_col).enumerate() {
                entities.extend(table_block(col, [org[0] + c as f64 * step, top - TITLE_H]));
            }
            Sheet {
                title: format!("{} – listă de piese", g.title),
                number: 0,
                w,
                h,
                scale: 1.0,
                details: false,
                entities,
            }
        })
        .collect()
}

/// Primul loc liber de pe o foaie pentru un tabel `size`, de sus în jos și de la stânga la
/// dreapta: colțul lui de sus-stânga, lângă sau sub vederile deja așezate.
fn free_corner(used: &[(P2, P2)], size: P2, area: P2) -> Option<P2> {
    let gap = 8.0;
    let mut xs = vec![0.0];
    let mut ys = vec![area[1]];
    for (at, s) in used {
        xs.push(at[0] + s[0] + gap);
        ys.push(at[1] - gap);
    }
    xs.sort_by(f64::total_cmp);
    ys.sort_by(|a, b| b.total_cmp(a));
    let free = |x: f64, y: f64| {
        x + size[0] <= area[0]
            && y - size[1] >= 0.0
            && used.iter().all(|(at, s)| {
                x >= at[0] + s[0]
                    || x + size[0] <= at[0]
                    || y <= at[1]
                    || y - size[1] >= at[1] + s[1]
            })
    };
    ys.iter()
        .flat_map(|&y| xs.iter().map(move |&x| [x, y]))
        .find(|&[x, y]| free(x, y))
}

/// Chenarul și cartușul
pub fn title_block(info: &Info, s: &Sheet, total: usize) -> Vec<Entity> {
    let mut e = Vec::new();
    let mut line = |a: P2, b: P2| {
        e.push(Entity::Line {
            a,
            b,
            l: Layer::Cartus,
        })
    };
    let (x0, y0, x1, y1) = (LEFT, EDGE, s.w - EDGE, s.h - EDGE);
    line([x0, y0], [x1, y0]);
    line([x1, y0], [x1, y1]);
    line([x1, y1], [x0, y1]);
    line([x0, y1], [x0, y0]);
    let bx = x1 - TB_W;
    let r = |i: f64| y0 + TB_H * i / 4.0;
    line([bx, y0], [bx, r(4.0)]);
    line([bx, r(4.0)], [x1, r(4.0)]);
    for i in 1..4 {
        line([bx, r(i as f64)], [x1, r(i as f64)]);
    }
    let c1 = bx + 110.0;
    let c2 = c1 + 35.0;
    line([c1, y0], [c1, r(3.0)]);
    line([c2, y0], [c2, r(2.0)]);
    let scale = if s.details {
        "indicată".into()
    } else if s.scale > 1.0 {
        format!("1:{:.0}", s.scale)
    } else {
        "–".into()
    };
    let project = if info.number.is_empty() {
        info.project.clone()
    } else {
        format!("{} · nr. {}", info.project, info.number)
    };
    let cells: [(f64, f64, f64, &str, String); 9] = [
        (bx, 3.0, TB_W, "Firma", info.company.clone()),
        (bx, 2.0, 110.0, "Obiectiv", project),
        (
            bx,
            1.0,
            110.0,
            "Beneficiar / amplasament",
            join(&[&info.beneficiary, &info.location]),
        ),
        (bx, 0.0, 110.0, "Planșa", s.title.clone()),
        (c1, 2.0, 70.0, "Proiectat", info.engineer.clone()),
        (c1, 1.0, 35.0, "Verificat", info.checker.clone()),
        (c2, 1.0, 35.0, "Data", info.date.clone()),
        (c1, 0.0, 35.0, "Faza / scara", join(&[&info.phase, &scale])),
        (
            c2,
            0.0,
            35.0,
            "Planșa nr.",
            format!("{} / {total}", s.number),
        ),
    ];
    for (x, row, w, label, val) in &cells {
        let y = r(*row);
        let txt = |p: P2, h: f64, s: String| Entity::Text {
            p,
            h,
            s,
            anchor: 0.0,
            angle: 0.0,
            l: Layer::Cartus,
        };
        e.push(txt([x + 1.2, y + 5.6], 1.6, label.to_string()));
        let h = 3.0f64.min(3.0 * (w - 2.4) / text_width(val, 3.0).max(1e-6));
        if !val.is_empty() {
            e.push(txt([x + 1.2, y + 1.5], h, val.clone()));
        }
    }
    e
}

fn join(v: &[&String]) -> String {
    v.iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::tests::bar;
    use wc_takeoff::Source;

    pub fn request() -> SheetsRequest {
        // cadru: doi stâlpi și o grindă
        let up = |x: f64| bar([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 2.5);
        let mut beam = bar([-0.1, 0.0, 2.6], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 4.2);
        beam.group = "Rigle".into();
        SheetsRequest {
            model: ExportModel {
                sources: vec![Source {
                    id: "s".into(),
                    name: "Cadru".into(),
                    kind: "structure".into(),
                    count: 1,
                    storey: String::new(),
                    elevation: 0.0,
                    parts: vec![up(0.0), up(4.0), beam],
                    panels: vec![],
                    hardware: vec![],
                    notes: vec![],
                }],
                ..Default::default()
            },
            groups: vec![SheetGroup {
                title: "Cadru".into(),
                views: vec![
                    ViewSpec {
                        title: "Vedere din față".into(),
                        sources: vec!["s".into()],
                        u: [1.0, 0.0, 0.0],
                        v: [0.0, 0.0, 1.0],
                        cut: None,
                        dims: true,
                    },
                    ViewSpec {
                        title: "Plan".into(),
                        sources: vec!["s".into()],
                        u: [1.0, 0.0, 0.0],
                        v: [0.0, 1.0, 0.0],
                        cut: None,
                        dims: true,
                    },
                ],
                table: true,
            }],
            paper: Paper::A3,
            scale: None,
            details: Vec::new(),
        }
    }

    #[test]
    fn frame_sheet_has_views_dims_and_table() {
        let s = sheets(&request());
        // tabelul încape pe foaia vederilor
        assert_eq!(s.len(), 1);
        let texts = |k: usize| -> Vec<&str> {
            s[k].entities
                .iter()
                .filter_map(|e| match e {
                    Entity::Text { s, .. } => Some(s.as_str()),
                    _ => None,
                })
                .collect()
        };
        // între axele stâlpilor 4000, gabaritul 4200 × 2700
        for t in ["4000", "4200", "2700"] {
            assert!(texts(0).contains(&t), "{t}: {:?}", texts(0));
        }
        assert!(texts(0).contains(&"100×200 C24"));
        for e in s.iter().flat_map(|s| &s.entities) {
            if let Entity::Line { a, b, .. } = e {
                for p in [a, b] {
                    assert!(p[0] >= 0.0 && p[0] <= 420.0 && p[1] >= 0.0 && p[1] <= 297.0);
                }
            }
        }
    }

    #[test]
    fn table_goes_under_or_beside_the_views() {
        let used = [([0.0, 100.0], [200.0, 140.0])];
        let area = [380.0, 240.0];
        assert_eq!(
            free_corner(&used, [150.0, 90.0], area),
            Some([208.0, 240.0])
        );
        assert_eq!(free_corner(&used, [180.0, 90.0], area), Some([0.0, 92.0]));
        assert_eq!(free_corner(&used, [180.0, 95.0], area), None);
        // lângă vederea de jos, sub cea lată de sus
        let used = [
            ([0.0, 150.0], [380.0, 90.0]),
            ([0.0, 20.0], [100.0, 120.0]),
        ];
        assert_eq!(
            free_corner(&used, [200.0, 80.0], area),
            Some([108.0, 142.0])
        );
    }
}
