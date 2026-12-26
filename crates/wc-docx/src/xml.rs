/// Text sigur pentru XML (conținut sau valoare de atribut). Caracterele de control, pe care XML
/// nu le admite, se lasă deoparte.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Doar cifre hexa, 6: o culoare valabilă; altfel `None`.
pub fn color(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .filter(|c| c.len() == 6 && c.chars().all(|ch| ch.is_ascii_hexdigit()))
}

/// Milimetri în douăzecimi de punct (unitatea Word pentru lungimi).
pub fn twips(mm: f64) -> i64 {
    (mm * 1440.0 / 25.4).round() as i64
}

/// Puncte în douăzecimi de punct.
pub fn pt_twips(pt: f64) -> i64 {
    (pt * 20.0).round() as i64
}

/// Milimetri în EMU (unitatea desenelor).
pub fn emu(mm: f64) -> i64 {
    (mm * 36000.0).round() as i64
}
