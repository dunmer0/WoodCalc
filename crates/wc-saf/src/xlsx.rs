//! Scrierea modelului ca fișier Excel SAF.

use rust_xlsxwriter::{DocProperties, ExcelDateTime, Format, Workbook, Worksheet, XlsxError};

use crate::model::*;
use crate::sheets as sh;

/// O celulă: text, număr sau goală.
enum Cell {
    Text(String),
    Number(f64),
    Empty,
}
use Cell::{Empty, Number, Text};

fn t(s: &str) -> Cell {
    Text(s.to_string())
}

/// Identificatorul obiectului, în forma unui UUID: același pentru același nume, ca două
/// exporturi ale aceluiași model să dea același fișier (și programele să recunoască obiectele
/// la o actualizare).
fn id(sheet: &str, name: &str) -> Cell {
    let fnv = |seed: u64| {
        let mut h = seed;
        for b in sheet.bytes().chain([0]).chain(name.bytes()) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    };
    let (a, b) = (fnv(0xcbf2_9ce4_8422_2325), fnv(0x8422_2325_cbf2_9ce4));
    Text(format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        b >> 52,
        b & 0xffff_ffff_ffff
    ))
}

struct Book {
    wb: Workbook,
    head: Format,
}

impl Book {
    /// Foaie cu un rând de titluri și câte un rând pe obiect; fără obiecte, foaia nu se scrie.
    fn table<S: AsRef<str>>(
        &mut self,
        name: &str,
        cols: &[S],
        rows: Vec<Vec<Cell>>,
    ) -> Result<(), XlsxError> {
        if rows.is_empty() {
            return Ok(());
        }
        let ws = self.wb.add_worksheet();
        ws.set_name(name)?;
        for (c, h) in cols.iter().enumerate() {
            ws.write_with_format(0, c as u16, h.as_ref(), &self.head)?;
            ws.set_column_width(c as u16, (h.as_ref().len() as f64 + 2.0).clamp(10.0, 28.0))?;
        }
        ws.set_freeze_panes(1, 1)?;
        for (r, row) in rows.into_iter().enumerate() {
            debug_assert_eq!(
                row.len(),
                cols.len(),
                "{name}: rând cu alt număr de coloane"
            );
            for (c, cell) in row.into_iter().enumerate() {
                write(ws, r as u32 + 1, c as u16, cell)?;
            }
        }
        Ok(())
    }

    /// Foaie cu perechi nume – valoare, pe rânduri („Project”, „Model”).
    fn pairs(&mut self, name: &str, rows: Vec<(&str, Cell)>) -> Result<(), XlsxError> {
        let stamp = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
        let ws = self.wb.add_worksheet();
        ws.set_name(name)?;
        ws.set_column_width(0, 26)?;
        ws.set_column_width(1, 44)?;
        for (r, (key, cell)) in rows.into_iter().enumerate() {
            ws.write_with_format(r as u32, 0, key, &self.head)?;
            match cell {
                Text(s) if matches!(key, "Created" | "Last update") => {
                    match ExcelDateTime::parse_from_str(&s) {
                        Ok(d) => ws.write_with_format(r as u32, 1, &d, &stamp)?,
                        Err(_) => ws.write(r as u32, 1, s)?,
                    };
                }
                cell => write(ws, r as u32, 1, cell)?,
            }
        }
        Ok(())
    }
}

fn write(ws: &mut Worksheet, r: u32, c: u16, cell: Cell) -> Result<(), XlsxError> {
    match cell {
        Text(s) => ws.write(r, c, s).map(|_| ()),
        Number(x) => ws.write(r, c, tidy(x)).map(|_| ()),
        Empty => Ok(()),
    }
}

/// 12 cifre semnificative: fără zgomotul de calcul (1.6999999999999995 m).
fn tidy(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return 0.0;
    }
    format!("{x:.11e}").parse().unwrap_or(x)
}

/// Starea unui grad de libertate și rigiditatea arcului.
fn dof(d: Dof, rotation: bool) -> (Cell, Cell) {
    match d {
        Dof::Rigid => (t("Rigid"), Empty),
        Dof::Free => (t("Free"), Empty),
        Dof::Flexible(k) => (t("Flexible"), Number(k)),
        // rotirile nu au variantă „doar la apăsare” în SAF
        Dof::CompressionOnly if rotation => (t("Rigid"), Empty),
        Dof::CompressionOnly => (t("Compression only"), Empty),
    }
}

/// Cele 6 stări urmate de cele 6 rigidități, în ordinea coloanelor SAF.
fn dofs(d: &[Dof; 6]) -> Vec<Cell> {
    let (states, stiffness): (Vec<Cell>, Vec<Cell>) =
        d.iter().enumerate().map(|(q, &x)| dof(x, q >= 3)).unzip();
    states.into_iter().chain(stiffness).collect()
}

fn support_type(d: &[Dof; 6]) -> &'static str {
    let rigid = |q: usize| d[q] == Dof::Rigid;
    let free = |q: usize| d[q] == Dof::Free;
    if (0..6).all(rigid) {
        "Fixed"
    } else if (0..3).all(rigid) && (3..6).all(free) {
        "Hinged"
    } else if rigid(2) && (free(0) || free(1)) && (3..6).all(free) {
        "Sliding"
    } else {
        "Custom"
    }
}

fn duration(d: Duration) -> &'static str {
    match d {
        Duration::Long => "Long",
        Duration::Medium => "Medium",
        Duration::Short => "Short",
        Duration::Instantaneous => "Instantaneous",
    }
}

/// Fișierul SAF (.xlsx) al modelului. Modelul trebuie să treacă de [`check`].
pub fn workbook(m: &Model) -> Result<Vec<u8>, XlsxError> {
    let mut book = Book {
        wb: Workbook::new(),
        head: Format::new().set_bold(),
    };
    let info = &m.info;
    // data fișierului e cea dată, nu ceasul: același model dă același fișier, octet cu octet
    let created = ExcelDateTime::parse_from_str(&info.stamp)
        .or_else(|_| ExcelDateTime::from_ymd(2000, 1, 1))?;
    book.wb.set_properties(
        &DocProperties::new()
            .set_title(&info.model)
            .set_author(&info.application)
            .set_creation_datetime(&created),
    );
    book.pairs(
        sh::PROJECT,
        vec![
            ("Name", t(&info.project)),
            ("Description", t("Structură de lemn")),
            ("Project nr", t(&info.number)),
            ("Created", t(&info.stamp)),
            ("Last update", t(&info.stamp)),
            ("Id", id(sh::PROJECT, &info.project)),
        ],
    )?;
    book.pairs(
        sh::MODEL,
        vec![
            ("Name", t(&info.model)),
            ("Description", t("Model de bare pentru calcul static")),
            ("Discipline", t("Load-bearing structure")),
            ("Level of detail", t("Detailed")),
            ("Status", t("In progress")),
            ("Created", t(&info.stamp)),
            ("Last update", t(&info.stamp)),
            ("Source type", t("Software")),
            ("Source application", t(&info.application)),
            ("Global coordinate system", t("Z vertical")),
            ("LCS of cross-section", t("ZYX")),
            ("System of units", t("Metric")),
            ("SAF Version", t(crate::VERSION)),
            ("National code", t("EC-SR-EN (Romanian NA)")),
            ("Id", id(sh::MODEL, &info.model)),
        ],
    )?;

    book.table(
        sh::MATERIAL,
        &sh::MATERIAL_COLS,
        m.materials
            .iter()
            .map(|x| {
                vec![
                    t(&x.name),
                    t("Timber"),
                    Empty,
                    t(&x.name),
                    Number(x.density),
                    Number(x.e),
                    Number(x.g),
                    Empty,
                    Number(5e-6),
                    Empty,
                    id(sh::MATERIAL, &x.name),
                ]
            })
            .collect(),
    )?;
    book.table(
        sh::SECTION,
        &sh::SECTION_COLS,
        m.sections
            .iter()
            .map(|x| {
                vec![
                    t(&x.name),
                    t(&x.material),
                    t("Parametric"),
                    t("Rectangle"),
                    Text(format!("{};{}", tidy(x.h), tidy(x.b))),
                    Empty,
                    Empty,
                    Empty,
                    Number(x.area),
                    Number(x.iy),
                    Number(x.iz),
                    Number(x.it),
                    Empty,
                    Empty,
                    Empty,
                    id(sh::SECTION, &x.name),
                ]
            })
            .collect(),
    )?;
    book.table(
        sh::NODE,
        &sh::NODE_COLS,
        m.nodes
            .iter()
            .map(|x| {
                vec![
                    t(&x.name),
                    Number(x.p[0]),
                    Number(x.p[1]),
                    Number(x.p[2]),
                    id(sh::NODE, &x.name),
                ]
            })
            .collect(),
    )?;
    book.table(
        sh::MEMBER,
        &sh::MEMBER_COLS,
        m.members.iter().map(member).collect(),
    )?;
    book.table(
        sh::SUPPORT,
        &sh::SUPPORT_COLS,
        m.supports
            .iter()
            .map(|x| {
                let mut row = vec![t(&x.name), t(support_type(&x.dofs)), t(&x.node)];
                row.extend(dofs(&x.dofs));
                row.push(id(sh::SUPPORT, &x.name));
                row
            })
            .collect(),
    )?;
    book.table(
        sh::HINGE,
        &sh::HINGE_COLS,
        m.hinges
            .iter()
            .map(|x| {
                let position = match x.position {
                    Position::Begin => "Begin",
                    Position::End => "End",
                    Position::Both => "Both",
                };
                let mut row = vec![t(&x.name), t(&x.member), t(position)];
                row.extend(dofs(&x.dofs));
                row.extend([Empty, id(sh::HINGE, &x.name)]);
                row
            })
            .collect(),
    )?;
    book.table(
        sh::GROUP,
        &sh::GROUP_COLS,
        m.groups
            .iter()
            .map(|x| {
                let kind = match x.kind {
                    GroupKind::Permanent => "Permanent",
                    GroupKind::Variable => "Variable",
                    GroupKind::Seismic => "Seismic",
                };
                // „Relation” este obligatorie la orice grupă (FEM-Design refuză rândul fără ea).
                // „Standard” nu schimbă nimic la import: combinațiile sunt scrise una câte una.
                let relation = if x.exclusive && x.kind != GroupKind::Permanent {
                    "Exclusive"
                } else {
                    "Standard"
                };
                vec![
                    t(&x.name),
                    t(kind),
                    t(relation),
                    if x.kind == GroupKind::Variable {
                        t(&x.load_type)
                    } else {
                        Empty
                    },
                    id(sh::GROUP, &x.name),
                ]
            })
            .collect(),
    )?;
    book.table(
        sh::CASE,
        &sh::CASE_COLS,
        m.cases
            .iter()
            .map(|x| {
                vec![
                    t(&x.name),
                    t(&x.description),
                    t(if x.variable.is_some() {
                        "Variable"
                    } else {
                        "Permanent"
                    }),
                    t(&x.group),
                    t(&x.load_type),
                    x.variable.map_or(Empty, |d| t(duration(d))),
                    id(sh::CASE, &x.name),
                ]
            })
            .collect(),
    )?;
    combinations(&mut book, m)?;
    point_loads(&mut book, m)?;
    book.table(
        sh::CURVE_ACTION,
        &sh::CURVE_ACTION_COLS,
        m.curve_loads
            .iter()
            .map(|x| {
                let uniform = x.q[0] == x.q[1];
                vec![
                    t(&x.name),
                    t(&x.source),
                    t("On beam"),
                    t(if uniform { "Uniform" } else { "Trapez" }),
                    t(x.axis.name()),
                    Number(x.q[0]),
                    if uniform { Empty } else { Number(x.q[1]) },
                    Empty,
                    Empty,
                    t(&x.member),
                    Empty,
                    Empty,
                    Empty,
                    Empty,
                    t(&x.case),
                    t(if x.local { "Local" } else { "Global" }),
                    t("Length"),
                    t("Absolute"),
                    t("From start"),
                    t("Full"),
                    Number(x.from),
                    Number(x.to),
                    Number(0.0),
                    Number(0.0),
                    Empty,
                    id(sh::CURVE_ACTION, &x.name),
                ]
            })
            .collect(),
    )?;
    book.wb.save_to_buffer()
}

fn member(x: &Member) -> Vec<Cell> {
    let behaviour = match x.behaviour {
        Behaviour::Standard => "Standard",
        Behaviour::TensionOnly => "Tension only",
        Behaviour::CompressionOnly => "Compression only",
    };
    let [ey, ez] = x.ecc;
    // structurală (doar piesa desenată) sau de calcul, aceeași la ambele capete
    let (sy, sz, ay, az) = if x.ecc_in_analysis {
        (0.0, 0.0, ey, ez)
    } else {
        (ey, ez, 0.0, 0.0)
    };
    vec![
        t(&x.name),
        t(&x.section),
        Empty,
        t(&x.kind),
        Text(format!("{};{}", x.nodes[0], x.nodes[1])),
        t("Line"),
        t(&x.nodes[0]),
        t(&x.nodes[1]),
        Empty,
        Number(x.length),
        t("Line"),
        t("z by vector"),
        Number(0.0),
        Number(x.z[0]),
        Number(x.z[1]),
        Number(x.z[2]),
        t("Centre"),
        Number(sy),
        Number(sy),
        Number(sz),
        Number(sz),
        Number(ay),
        Number(ay),
        Number(az),
        Number(az),
        t(&x.layer),
        t(behaviour),
        Empty,
        Empty,
        id(sh::MEMBER, &x.name),
    ]
}

fn combinations(book: &mut Book, m: &Model) -> Result<(), XlsxError> {
    let terms = m
        .combinations
        .iter()
        .map(|c| c.terms.len())
        .max()
        .unwrap_or(0);
    let mut cols: Vec<String> = sh::COMBINATION_COLS.iter().map(|s| s.to_string()).collect();
    for n in 1..=terms {
        cols.extend(sh::combination_term(n));
    }
    cols.push("Id".into());
    let rows = m
        .combinations
        .iter()
        .map(|c| {
            let mut row = vec![
                t(&c.name),
                t(&c.description),
                t(if c.uls {
                    "ULS (Ultimate Limit State)"
                } else {
                    "SLS (Serviceability Limit State)"
                }),
                Empty,
            ];
            for n in 0..terms {
                match c.terms.get(n) {
                    Some((f, case)) => row.extend([Number(*f), Number(1.0), t(case)]),
                    None => row.extend([Empty, Empty, Empty]),
                }
            }
            row.push(id(sh::COMBINATION, &c.name));
            row
        })
        .collect();
    book.table(sh::COMBINATION, &cols, rows)
}

fn point_loads(book: &mut Book, m: &Model) -> Result<(), XlsxError> {
    let row = |x: &PointLoad, sheet: &str| {
        let direction = if x.moment {
            format!("M{}", x.axis.name().to_lowercase())
        } else {
            x.axis.name().to_string()
        };
        let mut row = vec![t(&x.name), t("Standard"), Text(direction)];
        let on_beam = match &x.target {
            Target::Node(n) => {
                row.extend([t("In node"), t(n), Empty]);
                None
            }
            Target::Member(b, at) => {
                row.extend([t("On beam"), Empty, t(b)]);
                Some(*at)
            }
        };
        row.push(Number(x.value));
        if !x.moment {
            row.push(Empty);
        }
        row.extend([t(&x.case), t(if x.local { "Local" } else { "Global" })]);
        match on_beam {
            Some(at) => row.extend([
                t("From start"),
                t("Absolute"),
                Number(at),
                Number(1.0),
                Empty,
            ]),
            None => row.extend([Empty, Empty, Empty, Empty, Empty]),
        }
        row.push(id(sheet, &x.name));
        row
    };
    let of = |moment: bool, sheet: &str| -> Vec<Vec<Cell>> {
        m.point_loads
            .iter()
            .filter(|x| x.moment == moment)
            .map(|x| row(x, sheet))
            .collect()
    };
    book.table(
        sh::POINT_ACTION,
        &sh::POINT_ACTION_COLS,
        of(false, sh::POINT_ACTION),
    )?;
    book.table(
        sh::POINT_MOMENT,
        &sh::POINT_MOMENT_COLS,
        of(true, sh::POINT_MOMENT),
    )
}
