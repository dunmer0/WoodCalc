use serde::Deserialize;

/// Un document: antetul și subsolul paginilor și conținutul, în ordine.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Document {
    #[serde(default)]
    pub title: String,
    /// Antet: stânga și dreapta
    #[serde(default)]
    pub header_left: String,
    #[serde(default)]
    pub header_right: String,
    /// Subsol stânga; în dreapta vine „Pagina x din y”
    #[serde(default)]
    pub footer_left: String,
    /// Prima pagină e copertă: fără antet și subsol
    #[serde(default)]
    pub cover: bool,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
    Image(Image),
    PageBreak,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Paragraph {
    /// 0 = text obișnuit; 1–5 = titlu de nivelul respectiv (apare în cuprinsul Word)
    pub heading: u8,
    pub runs: Vec<Run>,
    pub align: Align,
    /// Spațiul de deasupra [pt]
    pub space_before: f64,
    /// Retragerea din stânga [mm]
    pub indent: f64,
    /// Rămâne pe aceeași pagină cu paragraful următor
    pub keep_next: bool,
    pub page_break_before: bool,
    /// Poziția unui tabulator aliniat la dreapta [mm de la marginea textului]; în text, `\t`
    /// sare la el (titlu în stânga, utilizare în dreapta)
    pub tab_right: Option<f64>,
    /// Linie deasupra / dedesubtul paragrafului
    pub border_top: bool,
    pub border_bottom: bool,
}

/// O bucată de text cu același aspect. `\n` în text = rând nou, `\t` = tabulator.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub sub: bool,
    pub sup: bool,
    /// Culoarea, 6 cifre hexa (`B3261E`)
    pub color: Option<String>,
    /// Mărimea [pt]; fără ea, 10 pt
    pub size: Option<f64>,
    /// Alt font decât al documentului (`Consolas`, `Cambria Math`)
    pub font: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Table {
    /// Lățimile coloanelor [mm]
    pub columns: Vec<f64>,
    pub rows: Vec<Row>,
    /// Linii subțiri sub rânduri (tabel de date); fără = tabel de așezare în pagină
    pub borders: bool,
    /// Spațiul de deasupra [pt]
    pub space_before: f64,
    /// Retragerea din stânga [mm]
    pub indent: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Row {
    pub cells: Vec<Cell>,
    /// Rând de cap: se repetă pe fiecare pagină
    pub header: bool,
    /// Înălțimea minimă [mm] (loc de semnătură)
    pub height: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Cell {
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// Câte coloane ocupă
    #[serde(default = "one")]
    pub span: u32,
    /// Culoarea fondului, 6 cifre hexa
    #[serde(default)]
    pub shade: Option<String>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Image {
    /// Conținutul fișierului, base64
    pub data: String,
    pub format: ImageFormat,
    /// Mărimea pe pagină [mm]
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub space_before: f64,
}
