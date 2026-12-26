//! Hybrid digital AST document dispatcher (`parse_docs_bytes` / `parse_docs_file`).

pub mod docx_native;
#[cfg(feature = "html-pug")]
pub mod html_native;
pub mod hwp_native;
pub mod ir;
mod pdf_text;
pub mod sanitize;
pub mod sheet_pdf;

use std::path::Path;

use anyhow::{bail, Result};
use quick_xml::events::BytesRef;

pub use ir::{CellIr, DocBlock, DocIr, EmbeddedMedia, TableIr, TrackChange, VisionFallbackNeed};
pub use sanitize::{sanitize_doc_ir, CovertArtifactKind, SanitizedDocIr, UntrustedDocSpan};

pub fn parse_docs_bytes(ext: &str, bytes: &[u8]) -> Result<DocIr> {
    let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match clean_ext.as_str() {
        "hwp" => hwp_native::parse_hwp5(bytes),
        "hwpx" => hwp_native::parse_hwpx(bytes),
        "docx" => docx_native::parse_docx(bytes),
        "xlsx" | "xlsm" => sheet_pdf::parse_xlsx(bytes),
        #[cfg(feature = "html-pug")]
        "html" | "htm" => html_native::parse_html_or_mhtml(bytes, "html"),
        #[cfg(feature = "html-pug")]
        "mhtml" | "mht" => html_native::parse_html_or_mhtml(bytes, "mhtml"),
        #[cfg(feature = "html-pug")]
        "xls" if html_native::is_disguised_html_or_mhtml(bytes) => {
            html_native::parse_html_or_mhtml(bytes, "html-xls")
        }
        "xls" => sheet_pdf::parse_xlsx(bytes),
        "csv" => sheet_pdf::parse_csv(bytes),
        "pdf" => sheet_pdf::parse_pdf(bytes),
        "xml" => {
            let s = String::from_utf8_lossy(bytes).into_owned();
            let mut ir = DocIr::new("xml", VisionFallbackNeed::None);
            ir.plain_text = s.clone();
            ir.blocks.push(DocBlock::Paragraph {
                text: s,
                track_changes: Vec::new(),
            });
            Ok(ir.finalize())
        }
        other => bail!("unsupported docs format: {other}"),
    }
}

/// What a reference in an XML text stands for: `&amp;`, `&#13;`. The XML library hands it over apart from the text around it. Nobody took it, and
/// "Johnson & Johnson, R&D" arrived as "Johnson  Johnson, RD".
pub(crate) fn said_by_reference(reference: &BytesRef) -> String {
    if let Ok(Some(c)) = reference.resolve_char_ref() {
        return c.to_string();
    }
    let name = reference.decode().unwrap_or_default();
    quick_xml::escape::resolve_xml_entity(&name).map_or_else(|| format!("&{name};"), str::to_string)
}

/// The soft line breaks of a paragraph. A line that says "label: value" stays a line, and so does what stands behind an empty one. It begins with a tab, as it is
/// still the same paragraph, and whoever looks for the title of a paper counts those. Any other break is a blank: in an address, in a letterhead, between a
/// label and its value, and before the rest of a value.
pub(crate) fn soft_lines(text: &str) -> String {
    let says_both = |line: &str| line.split_once([':', '：', '\t']).is_some_and(|(label, value)| !label.trim().is_empty() && !value.trim().is_empty());
    let (mut out, mut gap) = (String::new(), false);
    for line in text.split('\n').map(str::trim) {
        if line.is_empty() {
            gap = true;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if gap || says_both(line) { "\n\t" } else { " " });
        }
        out.push_str(line);
        gap = false;
    }
    out
}

/// How a soft line break is kept inside a cell until the table is known
pub(crate) const SOFT: &str = "\u{b}";

/// The text of a cell. Its paragraphs are lines. A soft break inside one is a line only in a frame and in a form of two columns: a row of goods is one line of
/// the text, whatever its cells hold.
pub(crate) fn cell_lines(text: &str, cols: usize) -> String {
    let said = |paragraph: &str| if cols > 2 { paragraph.replace(SOFT, " ") } else { soft_lines(&paragraph.replace(SOFT, "\n")) };
    text.trim().split('\n').map(said).collect::<Vec<_>>().join("\n")
}

pub fn parse_docs_file(path: &Path) -> Result<DocIr> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let bytes = std::fs::read(path)?;
    parse_docs_bytes(ext, &bytes)
}

#[cfg(test)]
mod soft_break_tests {
    use super::{cell_lines, soft_lines, SOFT};

    #[test]
    fn a_soft_break_is_a_line_only_before_a_label() {
        for (text, lines) in [
            ("GreenTech GmbH\nHauptstr. 5\n10115 Berlin", "GreenTech GmbH Hauptstr. 5 10115 Berlin"),
            ("Invoice No.:\nCI-26-001", "Invoice No.: CI-26-001"),
            ("Shipper\tOak Ltd.\n1 Dock Rd", "Shipper\tOak Ltd. 1 Dock Rd"),
            ("Invoice No.: CI-1\nDate: 26 April 2026", "Invoice No.: CI-1\n\tDate: 26 April 2026"),
            ("Bill to:\nOak Ltd.\nHull HU1 2AB\n\nInvoice No.: CI-1\nTotal: 500\n\nThank you", "Bill to: Oak Ltd. Hull HU1 2AB\n\tInvoice No.: CI-1\n\tTotal: 500\n\tThank you"),
        ] {
            assert_eq!(soft_lines(text), lines);
        }
        // A frame and a form of two columns hold such lines too; a row of goods is one line
        let cell = ["Colour: white", "Size: L"].join(SOFT);
        assert_eq!((cell_lines(&cell, 1), cell_lines(&cell, 4)), ("Colour: white\n\tSize: L".to_string(), "Colour: white Size: L".to_string()));
        assert_eq!(cell_lines(&format!("Mug{SOFT}Art. 4711\nSecond paragraph"), 4), "Mug Art. 4711\nSecond paragraph");
    }
}
