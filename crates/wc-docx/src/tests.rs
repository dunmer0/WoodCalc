use std::io::Read;

use super::*;

fn doc(json: serde_json::Value) -> Document {
    serde_json::from_value(json).unwrap()
}

/// Conținutul unui fișier din arhiva scrisă.
fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    zip.by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// PNG de 1×1 pixel.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

#[test]
fn text_runs_keep_their_look_and_special_characters() {
    let d = doc(serde_json::json!({
        "title": "Breviar <1> & co",
        "blocks": [
            {"type": "paragraph", "heading": 2, "border_bottom": true, "runs": [{"text": "1. Date generale", "bold": true, "size": 14}]},
            {"type": "paragraph", "tab_right": 178, "runs": [
                {"text": "σ"}, {"text": "m,y,d", "sub": true}, {"text": " ≤ f & <x>\t87%", "color": "B3261E"},
                {"text": "rând\nnou", "font": "Consolas", "italic": true}, {"text": "culoare rea", "color": "roșu"}
            ]},
        ]
    }));
    let bytes = write(&d).unwrap();
    let xml = part(&bytes, "word/document.xml");
    assert!(xml.contains(r#"<w:pStyle w:val="Heading2"/>"#));
    assert!(xml.contains(r#"<w:sz w:val="28"/>"#));
    assert!(xml.contains(r#"<w:vertAlign w:val="subscript"/>"#));
    assert!(xml.contains(" ≤ f &amp; &lt;x&gt;</w:t><w:tab/><w:t xml:space=\"preserve\">87%"));
    assert!(xml.contains(r#"<w:color w:val="B3261E"/>"#));
    assert!(xml.contains("rând</w:t><w:br/>"));
    assert!(xml.contains(r#"w:ascii="Consolas""#));
    assert!(
        !xml.contains("roșu"),
        "o culoare care nu e hexa se lasă deoparte"
    );
    assert!(part(&bytes, "docProps/core.xml").contains("Breviar &lt;1&gt; &amp; co"));
    // pagină A4 cu marginile breviarului, fără pagină de titlu
    assert!(xml.contains(r#"<w:pgSz w:w="11906" w:h="16838"/>"#));
    assert!(!xml.contains("titlePg"));
}

#[test]
fn tables_images_and_cover() {
    let cell = |text: &str| serde_json::json!({"blocks": [{"type": "paragraph", "runs": [{"text": text}]}]});
    let d = doc(serde_json::json!({
        "header_left": "Firma SRL · Proiect nr. 12", "header_right": "Casă", "footer_left": "Breviar de calcul", "cover": true,
        "blocks": [
            {"type": "table", "borders": true, "columns": [100, 39, 39], "rows": [
                {"header": true, "cells": [cell("Verificare"), cell("Valoare"), cell("Utilizare")]},
                {"cells": [{"span": 2, "shade": "FFF4DC", "blocks": []}, cell("87%")]},
            ]},
            {"type": "table", "columns": [89, 89], "rows": [{"cells": [
                {"blocks": [{"type": "image", "data": PIXEL, "format": "png", "width": 80, "height": 40}]},
                {"blocks": [{"type": "table", "columns": [40], "rows": [{"cells": [cell("în celulă")]}]}]},
            ]}]},
            {"type": "page_break"},
            {"type": "image", "data": PIXEL, "format": "jpeg", "width": 400, "height": 200, "align": "center"},
        ]
    }));
    let bytes = write(&d).unwrap();
    let xml = part(&bytes, "word/document.xml");
    assert_eq!(xml.matches("<w:tblHeader/>").count(), 1);
    assert!(xml.contains(r#"<w:gridSpan w:val="2"/>"#));
    assert!(xml.contains(r#"w:fill="FFF4DC""#));
    // celula goală are un paragraf; două tabele lipite au unul între ele; celula care se
    // termină cu tabel are unul după
    assert!(xml.contains("</w:tcPr><w:p/></w:tc>"));
    assert!(xml.contains("</w:tbl><w:p><w:pPr><w:spacing"));
    assert!(xml.contains("</w:tbl><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/></w:pPr></w:p></w:tc>"));
    assert!(xml.contains(r#"<w:br w:type="page"/>"#));
    // imaginea de 400 mm e adusă la lățimea textului (178 mm), cu aceeași proporție
    assert!(xml.contains(r#"<wp:extent cx="6408000" cy="3204000"/>"#));
    assert!(xml.contains("<w:titlePg/>"));
    let rels = part(&bytes, "word/_rels/document.xml.rels");
    assert!(rels.contains(r#"Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png""#));
    assert!(rels.contains(r#"Target="media/image2.jpeg""#));
    assert!(part(&bytes, "word/header1.xml").contains("Firma SRL · Proiect nr. 12"));
    let footer = part(&bytes, "word/footer1.xml");
    assert!(footer.contains(" PAGE ") && footer.contains(" NUMPAGES "));
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    assert_eq!(zip.by_name("word/media/image1.png").unwrap().size(), 70);
}

#[test]
fn a_broken_image_is_an_error() {
    let d = doc(
        serde_json::json!({"blocks": [{"type": "image", "data": "nu e base64!", "format": "png", "width": 10, "height": 10}]}),
    );
    assert!(matches!(write(&d), Err(DocxError::Image(1))));
}
