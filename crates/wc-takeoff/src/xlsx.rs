//! Extrasul ca fișier Excel: totalurile sunt formule, deci se actualizează dacă se schimbă bucățile.

use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError};

use crate::model::Info;
use crate::takeoff::{density, Takeoff};

struct Styles {
    title: Format,
    sub: Format,
    head: Format,
    text: Format,
    wrap: Format,
    int: Format,
    d2: Format,
    d3: Format,
    d0: Format,
    sum: Format,
    sum2: Format,
    sum3: Format,
    sum0: Format,
}

impl Styles {
    fn new() -> Self {
        let cell = || {
            Format::new()
                .set_border(FormatBorder::Thin)
                .set_border_color(0xC9CDD2)
        };
        let sum = || cell().set_bold().set_background_color(0xF1EDE7);
        Self {
            title: Format::new().set_bold().set_font_size(14),
            sub: Format::new().set_font_color(0x666666),
            head: cell()
                .set_bold()
                .set_background_color(0x8A5A2B)
                .set_font_color(0xFFFFFF)
                .set_align(FormatAlign::VerticalCenter)
                .set_text_wrap(),
            text: cell().set_align(FormatAlign::Top),
            wrap: cell().set_text_wrap().set_align(FormatAlign::Top),
            int: cell().set_num_format("0").set_align(FormatAlign::Top),
            d2: cell()
                .set_num_format("#,##0.00")
                .set_align(FormatAlign::Top),
            d3: cell()
                .set_num_format("#,##0.000")
                .set_align(FormatAlign::Top),
            d0: cell().set_num_format("#,##0").set_align(FormatAlign::Top),
            sum: sum(),
            sum2: sum().set_num_format("#,##0.00"),
            sum3: sum().set_num_format("#,##0.000"),
            sum0: sum().set_num_format("#,##0"),
        }
    }
}

fn header(
    ws: &mut Worksheet,
    st: &Styles,
    title: &str,
    info: &Info,
    cols: &[(&str, f64)],
) -> Result<u32, XlsxError> {
    ws.write_with_format(0, 0, title, &st.title)?;
    let who = [&info.project, &info.number, &info.beneficiary, &info.date]
        .into_iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    ws.write_with_format(1, 0, who, &st.sub)?;
    for (c, (name, w)) in cols.iter().enumerate() {
        ws.write_with_format(3, c as u16, *name, &st.head)?;
        ws.set_column_width(c as u16, *w)?;
    }
    ws.set_row_height(3, 30)?;
    ws.set_freeze_panes(4, 0)?;
    ws.set_landscape();
    ws.set_paper_size(9);
    ws.set_print_fit_to_pages(1, 0);
    ws.set_repeat_rows(3, 3)?;
    Ok(4)
}

fn f(expr: String, value: f64) -> Formula {
    Formula::new(expr).set_result(value.to_string())
}

/// Fișierul .xlsx, cu foile Sumar, Debitare, Plăci, Feronerie și Note.
pub fn workbook(info: &Info, t: &Takeoff, waste: f64) -> Result<Vec<u8>, String> {
    build(info, t, waste).map_err(|e| e.to_string())
}

fn build(info: &Info, t: &Takeoff, waste: f64) -> Result<Vec<u8>, XlsxError> {
    let st = Styles::new();
    let mut wb = Workbook::new();

    // Lista de debitare stă pe a doua foaie, dar sumarul o citește: rândurile ei sunt 5 … n+4
    let last = t.wood.len() as u32 + 4;

    let ws = wb.add_worksheet().set_name("Sumar")?;
    let mut r = header(
        ws,
        &st,
        "Extras de materiale – sumar lemn",
        info,
        &[
            ("Material", 12.0),
            ("b [mm]", 9.0),
            ("h [mm]", 9.0),
            ("Bucăți", 9.0),
            ("Lungime totală [m]", 13.0),
            ("Volum net [m³]", 12.0),
            ("Volum de comandat [m³]", 14.0),
            ("Masă [kg]", 11.0),
        ],
    )?;
    ws.write_with_format(1, 5, "Pierderi la debitare [%]", &st.sub)?;
    ws.write_with_format(1, 7, waste.max(0.0), &st.d2)?;
    let first = r + 1;
    let k = 1.0 + waste.max(0.0) / 100.0;
    // piesele cu secțiunea b×h și cele puse pe lat (h×b), dacă nu e pătrată
    let sumif = |col: &str, row: u32| {
        let one = |b: &str, h: &str| {
            format!(
                "SUMIFS(Debitare!${col}$5:${col}${last},Debitare!$C$5:$C${last},A{row},Debitare!$D$5:$D${last},{b}{row},Debitare!$E$5:$E${last},{h}{row})"
            )
        };
        format!("={}+IF(B{row}=C{row},0,{})", one("B", "C"), one("C", "B"))
    };
    for s in &t.sections {
        let row = r + 1;
        ws.write_with_format(r, 0, &s.material, &st.text)?;
        ws.write_with_format(r, 1, s.b, &st.int)?;
        ws.write_with_format(r, 2, s.h, &st.int)?;
        ws.write_with_format(r, 3, f(sumif("F", row), s.count as f64), &st.int)?;
        ws.write_with_format(r, 4, f(sumif("H", row), s.length), &st.d2)?;
        ws.write_with_format(r, 5, f(sumif("I", row), s.volume), &st.d3)?;
        ws.write_with_format(
            r,
            6,
            f(format!("=F{row}*(1+$H$2/100)"), s.volume * k),
            &st.d3,
        )?;
        let rho = density(&s.material).unwrap_or(0.0);
        ws.write_with_format(r, 7, f(format!("=F{row}*{rho}"), s.mass), &st.d0)?;
        r += 1;
    }
    if !t.sections.is_empty() {
        let n: u32 = t.sections.iter().map(|s| s.count).sum();
        let len: f64 = t.sections.iter().map(|s| s.length).sum();
        ws.write_with_format(r, 0, "Total", &st.sum)?;
        ws.write_with_format(r, 1, "", &st.sum)?;
        ws.write_with_format(r, 2, "", &st.sum)?;
        let sum = |c: &str, v: f64| f(format!("=SUM({c}{first}:{c}{r})"), v);
        ws.write_with_format(r, 3, sum("D", n as f64), &st.sum0)?;
        ws.write_with_format(r, 4, sum("E", len), &st.sum2)?;
        ws.write_with_format(r, 5, sum("F", t.volume), &st.sum3)?;
        ws.write_with_format(r, 6, sum("G", t.volume_order), &st.sum3)?;
        ws.write_with_format(r, 7, sum("H", t.mass), &st.sum0)?;
    }

    let ws = wb.add_worksheet().set_name("Debitare")?;
    let mut r = header(
        ws,
        &st,
        "Listă de debitare",
        info,
        &[
            ("Marca", 8.0),
            ("Element", 24.0),
            ("Material", 10.0),
            ("b [mm]", 8.0),
            ("h [mm]", 8.0),
            ("Bucăți", 8.0),
            ("Lungime [m]", 10.0),
            ("Total [m]", 10.0),
            ("Volum [m³]", 10.0),
            ("Tăieturi la capete", 34.0),
            ("Unde", 40.0),
        ],
    )?;
    for w in &t.wood {
        let row = r + 1;
        ws.write_with_format(r, 0, &w.mark, &st.text)?;
        ws.write_with_format(r, 1, &w.group, &st.text)?;
        ws.write_with_format(r, 2, &w.material, &st.text)?;
        ws.write_with_format(r, 3, w.b, &st.int)?;
        ws.write_with_format(r, 4, w.h, &st.int)?;
        ws.write_with_format(r, 5, w.count, &st.int)?;
        ws.write_with_format(r, 6, w.length, &st.d2)?;
        ws.write_with_format(
            r,
            7,
            f(format!("=F{row}*G{row}"), w.count as f64 * w.length),
            &st.d2,
        )?;
        ws.write_with_format(
            r,
            8,
            f(format!("=D{row}*E{row}*H{row}/1000000"), w.volume),
            &st.d3,
        )?;
        ws.write_with_format(r, 9, &w.angles, &st.wrap)?;
        ws.write_with_format(r, 10, w.places.join(", "), &st.wrap)?;
        r += 1;
    }
    if !t.wood.is_empty() {
        ws.autofilter(3, 0, r - 1, 10)?;
    }

    if !t.panels.is_empty() {
        let ws = wb.add_worksheet().set_name("Plăci")?;
        let first = header(
            ws,
            &st,
            "Plăci (diafragme, podini)",
            info,
            &[
                ("Placă", 26.0),
                ("Suprafață netă [m²]", 14.0),
                ("Cu pierderi [m²]", 14.0),
                ("Unde", 50.0),
            ],
        )?;
        for (r, p) in (first..).zip(&t.panels) {
            let row = r + 1;
            ws.write_with_format(r, 0, &p.name, &st.text)?;
            ws.write_with_format(r, 1, p.area, &st.d2)?;
            ws.write_with_format(
                r,
                2,
                f(format!("=B{row}*(1+Sumar!$H$2/100)"), p.area * k),
                &st.d2,
            )?;
            ws.write_with_format(r, 3, p.places.join(", "), &st.wrap)?;
        }
    }

    if !t.hardware.is_empty() {
        let ws = wb.add_worksheet().set_name("Feronerie")?;
        let first = header(
            ws,
            &st,
            "Feronerie: conectori, plăci, tije, ancore",
            info,
            &[
                ("Tip", 28.0),
                ("Produs", 46.0),
                ("Bucăți", 10.0),
                ("Masă / buc [kg]", 12.0),
                ("Masă [kg]", 12.0),
                ("Unde", 54.0),
            ],
        )?;
        for (r, h) in (first..).zip(&t.hardware) {
            let row = r + 1;
            ws.write_with_format(r, 0, h.kind.label(), &st.text)?;
            ws.write_with_format(r, 1, &h.name, &st.wrap)?;
            ws.write_with_format(r, 2, h.count, &st.int)?;
            match h.mass {
                Some(m) => {
                    ws.write_with_format(r, 3, m, &st.d2)?;
                    ws.write_with_format(
                        r,
                        4,
                        f(format!("=C{row}*D{row}"), m * h.count as f64),
                        &st.d2,
                    )?;
                }
                None => {
                    ws.write_with_format(r, 3, "", &st.text)?;
                    ws.write_with_format(r, 4, "", &st.text)?;
                }
            }
            ws.write_with_format(r, 5, h.places.join(", "), &st.wrap)?;
        }
    }

    let ws = wb.add_worksheet().set_name("Note")?;
    ws.set_column_width(0, 120)?;
    ws.write_with_format(0, 0, "Ce conține extrasul", &st.title)?;
    let base = [
        "Lungimea de debitare este muchia cea mai lungă a piesei, rotunjită în sus la centimetru, fără adaos pentru chertări sau prelucrare.",
        "Volumul de comandat are pierderile din foaia Sumar (celula H2, se poate schimba). Masa este la densitatea medie a clasei, la umiditatea de referință.",
        "Marca unei piese este aceeași în listă, pe planșe și în fișierul IFC.",
    ];
    for (i, s) in base
        .iter()
        .map(|s| s.to_string())
        .chain(t.notes.iter().cloned())
        .enumerate()
    {
        ws.write_with_format(i as u32 + 2, 0, s, &Format::new().set_text_wrap())?;
    }
    wb.save_to_buffer()
}

#[cfg(test)]
mod tests {
    use crate::takeoff::{takeoff, tests::sample};

    #[test]
    fn workbook_is_a_zip() {
        let m = sample();
        let x = super::workbook(&m.info, &takeoff(&m), m.waste).unwrap();
        assert_eq!(&x[..2], b"PK");
        if let Ok(p) = std::env::var("WC_XLSX_OUT") {
            std::fs::write(p, &x).unwrap();
        }
    }
}
