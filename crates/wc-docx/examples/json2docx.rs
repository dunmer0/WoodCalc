//! `cargo run -p wc-docx --example json2docx -- document.json document.docx`
//! Scrie fișierul Word pentru un document dat ca JSON (cum îl trimite interfața).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(input), Some(output)) = (args.next(), args.next()) else {
        return Err("folosire: json2docx <document.json> <document.docx>".into());
    };
    let doc: wc_docx::Document = serde_json::from_slice(&std::fs::read(input)?)?;
    std::fs::write(output, wc_docx::write(&doc)?)?;
    Ok(())
}
