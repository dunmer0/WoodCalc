//! Fișierele din arhiva `.docx`.

use std::fmt::Write;

use crate::model::*;
use crate::xml::{color, emu, escape, pt_twips, twips};

/// Pagina A4 și marginile breviarului [mm]: sus, dreapta, jos, stânga.
const PAGE: (f64, f64) = (210.0, 297.0);
const MARGINS: [f64; 4] = [18.0, 14.0, 16.0, 18.0];
/// Lățimea textului [mm].
const TEXT_WIDTH: f64 = PAGE.0 - MARGINS[1] - MARGINS[3];

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing""#;
const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

/// `document.xml` și imaginile întâlnite, în ordinea în care au primit numere.
pub struct Body<'a> {
    pub document: String,
    pub images: Vec<&'a Image>,
}

impl<'a> Body<'a> {
    pub fn build(doc: &'a Document) -> Self {
        let mut body = Body {
            document: String::new(),
            images: Vec::new(),
        };
        let mut xml = format!("{XML}<w:document {NS}><w:body>");
        body.blocks(&mut xml, &doc.blocks, false);
        let [top, right, bottom, left] = MARGINS.map(twips);
        // rId1–rId4 sunt antetul și subsolul (vezi `document_rels`)
        xml.push_str(r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:footerReference w:type="default" r:id="rId2"/>"#);
        if doc.cover {
            xml.push_str(r#"<w:headerReference w:type="first" r:id="rId3"/><w:footerReference w:type="first" r:id="rId4"/>"#);
        }
        let _ = write!(
            xml,
            r#"<w:pgSz w:w="{}" w:h="{}"/><w:pgMar w:top="{top}" w:right="{right}" w:bottom="{bottom}" w:left="{left}" w:header="{h}" w:footer="{h}" w:gutter="0"/>"#,
            twips(PAGE.0),
            twips(PAGE.1),
            h = twips(8.0),
        );
        if doc.cover {
            xml.push_str("<w:titlePg/>");
        }
        xml.push_str("</w:sectPr></w:body></w:document>");
        body.document = xml;
        body
    }

    /// Scrie blocurile. Într-o celulă (`in_cell`) ultimul element trebuie să fie un paragraf,
    /// iar între două tabele lipite trebuie unul, altfel Word le unește.
    fn blocks(&mut self, xml: &mut String, blocks: &'a [Block], in_cell: bool) {
        let mut last_was_table = in_cell;
        let mut any = false;
        for block in blocks {
            let is_table = matches!(block, Block::Table(_));
            if is_table && last_was_table && any {
                xml.push_str(SPACER);
            }
            match block {
                Block::Paragraph(p) => paragraph(xml, p),
                Block::Table(t) => self.table(xml, t),
                Block::Image(i) => self.image(xml, i),
                Block::PageBreak => {
                    xml.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
                }
            }
            last_was_table = is_table;
            any = true;
        }
        if in_cell && (!any || last_was_table) {
            xml.push_str(if any { SPACER } else { "<w:p/>" });
        }
    }

    fn table(&mut self, xml: &mut String, t: &'a Table) {
        if t.space_before > 0.5 {
            let _ = write!(
                xml,
                r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/></w:pPr></w:p>"#,
                pt_twips(t.space_before.min(200.0)).max(20)
            );
        }
        let columns = t.columns.len().max(1);
        xml.push_str(r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/>"#);
        if t.indent > 0.5 {
            let _ = write!(
                xml,
                r#"<w:tblInd w:w="{}" w:type="dxa"/>"#,
                twips(t.indent.min(TEXT_WIDTH))
            );
        }
        xml.push_str(r#"<w:tblLayout w:type="fixed"/>"#);
        if t.borders {
            xml.push_str(r#"<w:tblBorders><w:bottom w:val="single" w:sz="4" w:space="0" w:color="C8C8C8"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="C8C8C8"/></w:tblBorders>"#);
        }
        let _ = write!(
            xml,
            r#"<w:tblCellMar><w:top w:w="{v}" w:type="dxa"/><w:left w:w="{h}" w:type="dxa"/><w:bottom w:w="{v}" w:type="dxa"/><w:right w:w="{h}" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#,
            v = twips(if t.borders { 0.6 } else { 0.0 }),
            h = twips(if t.borders { 1.4 } else { 1.0 }),
        );
        let width = |i: usize| {
            twips(
                t.columns
                    .get(i)
                    .copied()
                    .unwrap_or(TEXT_WIDTH / columns as f64)
                    .max(2.0),
            )
        };
        for i in 0..columns {
            let _ = write!(xml, r#"<w:gridCol w:w="{}"/>"#, width(i));
        }
        xml.push_str("</w:tblGrid>");
        for row in &t.rows {
            xml.push_str("<w:tr><w:trPr><w:cantSplit/>");
            if row.height > 1.0 {
                let _ = write!(
                    xml,
                    r#"<w:trHeight w:val="{}" w:hRule="atLeast"/>"#,
                    twips(row.height.min(PAGE.1))
                );
            }
            if row.header {
                xml.push_str("<w:tblHeader/>");
            }
            xml.push_str("</w:trPr>");
            let mut col = 0;
            for cell in &row.cells {
                let span = (cell.span.max(1) as usize).min(columns - col.min(columns - 1));
                let w: i64 = (col..col + span).map(width).sum();
                let _ = write!(xml, r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/>"#);
                if span > 1 {
                    let _ = write!(xml, r#"<w:gridSpan w:val="{span}"/>"#);
                }
                if let Some(fill) = color(&cell.shade) {
                    let _ = write!(
                        xml,
                        r#"<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>"#
                    );
                }
                xml.push_str("</w:tcPr>");
                self.blocks(xml, &cell.blocks, true);
                xml.push_str("</w:tc>");
                col += span;
            }
            xml.push_str("</w:tr>");
        }
        xml.push_str("</w:tbl>");
    }

    fn image(&mut self, xml: &mut String, i: &'a Image) {
        self.images.push(i);
        let n = self.images.len();
        // nicio imagine mai lată decât textul; proporția se păstrează
        let scale = (TEXT_WIDTH / i.width.max(0.1)).min(1.0);
        let (cx, cy) = (emu(i.width * scale).max(1), emu(i.height * scale).max(1));
        xml.push_str("<w:p><w:pPr><w:keepLines/>");
        spacing(xml, i.space_before);
        align(xml, i.align);
        let _ = write!(
            xml,
            r#"</w:pPr><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{n}" name="Figura {n}"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="{n}" name="{name}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
            name = media_name(n - 1, i),
            rid = n + FIXED_RELS,
        );
    }
}

/// Paragraf gol, cât mai mic: desparte două tabele și încheie o celulă care se termină cu tabel.
const SPACER: &str = r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/></w:pPr></w:p>"#;

fn spacing(xml: &mut String, before_pt: f64) {
    let _ = write!(
        xml,
        r#"<w:spacing w:before="{}" w:after="0"/>"#,
        pt_twips(before_pt.clamp(0.0, 400.0))
    );
}

fn align(xml: &mut String, a: Align) {
    match a {
        Align::Left => {}
        Align::Center => xml.push_str(r#"<w:jc w:val="center"/>"#),
        Align::Right => xml.push_str(r#"<w:jc w:val="right"/>"#),
    }
}

fn paragraph(xml: &mut String, p: &Paragraph) {
    xml.push_str("<w:p><w:pPr>");
    if (1..=5).contains(&p.heading) {
        let _ = write!(xml, r#"<w:pStyle w:val="Heading{}"/>"#, p.heading);
    }
    if p.keep_next || p.heading > 0 {
        xml.push_str("<w:keepNext/>");
    }
    if p.page_break_before {
        xml.push_str("<w:pageBreakBefore/>");
    }
    if p.border_top || p.border_bottom {
        xml.push_str("<w:pBdr>");
        if p.border_top {
            xml.push_str(r#"<w:top w:val="single" w:sz="4" w:space="3" w:color="BBBBBB"/>"#);
        }
        if p.border_bottom {
            xml.push_str(r#"<w:bottom w:val="single" w:sz="8" w:space="2" w:color="333333"/>"#);
        }
        xml.push_str("</w:pBdr>");
    }
    if let Some(pos) = p.tab_right {
        let _ = write!(
            xml,
            r#"<w:tabs><w:tab w:val="right" w:pos="{}"/></w:tabs>"#,
            twips(pos.clamp(5.0, TEXT_WIDTH))
        );
    }
    spacing(xml, p.space_before);
    if p.indent > 0.0 {
        let _ = write!(xml, r#"<w:ind w:left="{}"/>"#, twips(p.indent.min(100.0)));
    }
    align(xml, p.align);
    xml.push_str("</w:pPr>");
    for r in &p.runs {
        run(xml, r);
    }
    xml.push_str("</w:p>");
}

fn run(xml: &mut String, r: &Run) {
    if r.text.is_empty() {
        return;
    }
    xml.push_str("<w:r><w:rPr>");
    if let Some(font) = &r.font {
        let f = escape(font);
        let _ = write!(xml, r#"<w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:cs="{f}"/>"#);
    }
    if r.bold {
        xml.push_str("<w:b/>");
    }
    if r.italic {
        xml.push_str("<w:i/>");
    }
    if let Some(c) = color(&r.color) {
        let _ = write!(xml, r#"<w:color w:val="{c}"/>"#);
    }
    if let Some(size) = r.size {
        // Word ține mărimea în jumătăți de punct
        let half = (size.clamp(4.0, 72.0) * 2.0).round() as i64;
        let _ = write!(xml, r#"<w:sz w:val="{half}"/><w:szCs w:val="{half}"/>"#);
    }
    if r.sub || r.sup {
        let _ = write!(
            xml,
            r#"<w:vertAlign w:val="{}"/>"#,
            if r.sub { "subscript" } else { "superscript" }
        );
    }
    xml.push_str("</w:rPr>");
    // `\n` și `\t` sunt elemente proprii, nu caractere
    let mut text = String::new();
    let flush = |xml: &mut String, text: &mut String| {
        if !text.is_empty() {
            let _ = write!(xml, r#"<w:t xml:space="preserve">{}</w:t>"#, escape(text));
            text.clear();
        }
    };
    for c in r.text.chars() {
        match c {
            '\n' => {
                flush(xml, &mut text);
                xml.push_str("<w:br/>");
            }
            '\t' => {
                flush(xml, &mut text);
                xml.push_str("<w:tab/>");
            }
            c => text.push(c),
        }
    }
    flush(xml, &mut text);
    xml.push_str("</w:r>");
}

/// Relațiile fixe ale documentului (antete, subsoluri, stiluri, setări); imaginile vin după ele.
const FIXED_RELS: usize = 6;

pub fn media_name(index: usize, image: &Image) -> String {
    let ext = match image.format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
    };
    format!("media/image{}.{ext}", index + 1)
}

pub fn document_rels(images: &[&Image]) -> String {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut xml = format!(
        r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/header" Target="header1.xml"/><Relationship Id="rId2" Type="{R}/footer" Target="footer1.xml"/><Relationship Id="rId3" Type="{R}/header" Target="header2.xml"/><Relationship Id="rId4" Type="{R}/footer" Target="footer2.xml"/><Relationship Id="rId5" Type="{R}/styles" Target="styles.xml"/><Relationship Id="rId6" Type="{R}/settings" Target="settings.xml"/>"#
    );
    for (i, image) in images.iter().enumerate() {
        let _ = write!(
            xml,
            r#"<Relationship Id="rId{}" Type="{R}/image" Target="{}"/>"#,
            i + 1 + FIXED_RELS,
            media_name(i, image)
        );
    }
    xml.push_str("</Relationships>");
    xml
}

pub fn content_types() -> String {
    const W: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="{W}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{W}.styles+xml"/><Override PartName="/word/settings.xml" ContentType="{W}.settings+xml"/><Override PartName="/word/header1.xml" ContentType="{W}.header+xml"/><Override PartName="/word/header2.xml" ContentType="{W}.header+xml"/><Override PartName="/word/footer1.xml" ContentType="{W}.footer+xml"/><Override PartName="/word/footer2.xml" ContentType="{W}.footer+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
    )
}

pub const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

pub fn core_properties(title: &str) -> String {
    format!(
        r#"{XML}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>WoodCalc</dc:creator></cp:coreProperties>"#,
        escape(title)
    )
}

/// Setările: fără „mod de compatibilitate” la deschiderea în Word.
pub const SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:defaultTabStop w:val="708"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#;

/// Stilurile: textul obișnuit (Segoe UI, 10 pt) și titlurile 1–5. Mărimea și grosimea vin din fiecare bucată de
/// text; stilul de titlu dă doar nivelul din cuprins și „rămâne cu paragraful următor”.
pub const STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Segoe UI" w:eastAsia="Segoe UI"/><w:color w:val="111111"/><w:sz w:val="20"/><w:szCs w:val="20"/><w:lang w:val="ro-RO"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="0"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="1"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="2"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="3"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val="4"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Header"><w:name w:val="header"/><w:basedOn w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Footer"><w:name w:val="footer"/><w:basedOn w:val="Normal"/></w:style>"#,
    r#"</w:styles>"#,
);

/// Textul mărunt, gri, din antet și subsol.
fn small(text: &str) -> String {
    format!(
        r#"<w:r><w:rPr><w:color w:val="555555"/><w:sz w:val="16"/><w:szCs w:val="16"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
        escape(text)
    )
}

/// Câmp Word (`PAGE`, `NUMPAGES`), cu același aspect ca textul din jur (pe fiecare bucată a
/// câmpului, altfel numărul iese cu mărimea obișnuită).
fn field(code: &str) -> String {
    const LOOK: &str =
        r#"<w:rPr><w:color w:val="555555"/><w:sz w:val="16"/><w:szCs w:val="16"/></w:rPr>"#;
    format!(
        r#"<w:r>{LOOK}<w:fldChar w:fldCharType="begin"/></w:r><w:r>{LOOK}<w:instrText xml:space="preserve"> {code} </w:instrText></w:r><w:r>{LOOK}<w:fldChar w:fldCharType="separate"/></w:r>{}<w:r>{LOOK}<w:fldChar w:fldCharType="end"/></w:r>"#,
        small("1")
    )
}

fn two_sides(style: &str, left: &str, right: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="{style}"/><w:tabs><w:tab w:val="right" w:pos="{}"/></w:tabs></w:pPr>{left}<w:r><w:tab/></w:r>{right}</w:p>"#,
        twips(TEXT_WIDTH)
    )
}

pub fn header(doc: &Document) -> String {
    format!(
        "{XML}<w:hdr {NS}>{}</w:hdr>",
        two_sides(
            "Header",
            &small(&doc.header_left),
            &small(&doc.header_right)
        )
    )
}

pub fn footer(doc: &Document) -> String {
    let page = format!(
        "{}{}{}{}",
        small("Pagina "),
        field("PAGE"),
        small(" din "),
        field("NUMPAGES")
    );
    format!(
        "{XML}<w:ftr {NS}>{}</w:ftr>",
        two_sides("Footer", &small(&doc.footer_left), &page)
    )
}

/// Antet (`hdr`) sau subsol (`ftr`) gol, pentru copertă.
pub fn empty(tag: &str) -> String {
    format!("{XML}<w:{tag} {NS}><w:p/></w:{tag}>")
}
