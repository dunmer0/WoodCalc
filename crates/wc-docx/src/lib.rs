//! Document Word (.docx) dintr-o descriere simplă: paragrafe, tabele, imagini, salturi de pagină.
//!
//! Crate-ul nu știe nimic despre breviar: primește un [`Document`] (de la interfață, ca JSON) și
//! întoarce octeții fișierului. Formatul e scris direct (WordprocessingML într-o arhivă ZIP),
//! cu strictul necesar: pagină A4 cu marginile breviarului, antet și subsol cu „Pagina x din y”,
//! titluri care apar în cuprinsul Word, tabele cu rânduri de cap repetate, imagini în rând.

mod model;
mod parts;
#[cfg(test)]
mod tests;
mod xml;

pub use model::*;

use std::io::{Cursor, Write};

use base64::Engine;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// De ce nu s-a putut scrie documentul.
#[derive(Debug)]
pub enum DocxError {
    /// O imagine nu e base64 valid
    Image(usize),
    Zip(String),
}

impl std::fmt::Display for DocxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Image(n) => write!(f, "imaginea {n} nu se poate citi"),
            Self::Zip(e) => write!(f, "arhiva documentului: {e}"),
        }
    }
}

impl std::error::Error for DocxError {}

/// Octeții fișierului `.docx` pentru documentul dat.
pub fn write(doc: &Document) -> Result<Vec<u8>, DocxError> {
    let body = parts::Body::build(doc);

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let zip_err = |e: zip::result::ZipError| DocxError::Zip(e.to_string());
    let io_err = |e: std::io::Error| DocxError::Zip(e.to_string());
    let file = |zip: &mut ZipWriter<_>, name: &str, bytes: &[u8]| {
        zip.start_file(name, SimpleFileOptions::default())
            .map_err(zip_err)?;
        zip.write_all(bytes).map_err(io_err)
    };

    file(
        &mut zip,
        "[Content_Types].xml",
        parts::content_types().as_bytes(),
    )?;
    file(&mut zip, "_rels/.rels", parts::ROOT_RELS.as_bytes())?;
    file(
        &mut zip,
        "docProps/core.xml",
        parts::core_properties(&doc.title).as_bytes(),
    )?;
    file(&mut zip, "word/document.xml", body.document.as_bytes())?;
    file(
        &mut zip,
        "word/_rels/document.xml.rels",
        parts::document_rels(&body.images).as_bytes(),
    )?;
    file(&mut zip, "word/styles.xml", parts::STYLES.as_bytes())?;
    file(&mut zip, "word/settings.xml", parts::SETTINGS.as_bytes())?;
    file(&mut zip, "word/header1.xml", parts::header(doc).as_bytes())?;
    file(&mut zip, "word/footer1.xml", parts::footer(doc).as_bytes())?;
    file(&mut zip, "word/header2.xml", parts::empty("hdr").as_bytes())?;
    file(&mut zip, "word/footer2.xml", parts::empty("ftr").as_bytes())?;
    for (i, image) in body.images.iter().enumerate() {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(image.data.trim())
            .map_err(|_| DocxError::Image(i + 1))?;
        file(
            &mut zip,
            &format!("word/{}", parts::media_name(i, image)),
            &bytes,
        )?;
    }
    Ok(zip.finish().map_err(zip_err)?.into_inner())
}
