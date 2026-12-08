//! CSV for the Data tool: tables read from pages, which are untrusted text.

/// One row as a CSV line (RFC 4180 quoting). A cell a spreadsheet would read as a formula gets a leading
/// apostrophe, so a page cannot plant a formula that runs when the user opens the file.
pub fn line(cells: &[String]) -> String {
    cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",") + "\r\n"
}

fn cell(text: &str) -> String {
    let text = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{text}") } else { text.to_string() };
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_and_disarms_formulas() {
        let row = |cells: &[&str]| line(&cells.iter().map(|c| c.to_string()).collect::<Vec<_>>());
        assert_eq!(row(&["Toko A", "1", "Rp 10.000"]), "Toko A,1,Rp 10.000\r\n");
        assert_eq!(row(&["a,b", "kata \"x\"", "baris\nbaru"]), "\"a,b\",\"kata \"\"x\"\"\",\"baris\nbaru\"\r\n");
        assert_eq!(row(&["=HYPERLINK(\"x\")", "+1", "-2", "@a"]), "\"'=HYPERLINK(\"\"x\"\")\",'+1,'-2,'@a\r\n");
    }
}
