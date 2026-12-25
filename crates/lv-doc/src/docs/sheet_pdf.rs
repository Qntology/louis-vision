//! Native XLSX (`calamine`), CSV (`csv`), and Hangul digital PDF (`pdf-extract`) readers
//! with multi-header normalization and Hangul false-kerning repair (`"한 국 정 부" -> "한국정부"`).

use std::io::{Cursor, Read};

use anyhow::{Context, Result};
use calamine::{open_workbook_from_rs, Data, Reader as CalamineReader, Xlsx};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use zip::ZipArchive;

use super::ir::{CellIr, DocBlock, DocIr, TableIr, VisionFallbackNeed};

/// Inspects `xl/workbook.xml` inside `.xlsx`/`.xlsm` bytes and returns sheet names marked `state="veryHidden"`.
pub fn detect_xlsx_very_hidden_sheets(bytes: &[u8]) -> Result<Vec<String>> {
    let mut arc = ZipArchive::new(Cursor::new(bytes)).context("cannot open XLSX zip container")?;
    let mut xml = String::new();
    if let Ok(mut f) = arc.by_name("xl/workbook.xml") {
        f.read_to_string(&mut xml)?;
    } else {
        return Ok(Vec::new());
    }
    let mut reader = XmlReader::from_str(&xml);
    let mut buf = Vec::new();
    let mut hidden = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.local_name().as_ref() == b"sheet" => {
                let mut name: Option<String> = None;
                let mut state: Option<String> = None;
                for attr in e.attributes().flatten() {
                    match attr.key.local_name().as_ref() {
                        b"name" => name = std::str::from_utf8(&attr.value).ok().map(str::to_string),
                        b"state" => state = std::str::from_utf8(&attr.value).ok().map(str::to_string),
                        _ => {}
                    }
                }
                if state
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("veryHidden"))
                {
                    if let Some(n) = name {
                        hidden.push(n);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(hidden)
}

/// Repairs spurious single-space false kerning between isolated Hangul syllables (`"한 국 정 부" -> "한국정부"`),
/// preserving normal spacing between multi-syllable words and ASCII tokens.
pub fn repair_hangul_false_kerning(input: &str) -> String {
    let is_hangul_syllable = |c: char| ('\u{AC00}'..='\u{D7A3}').contains(&c);
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == ' '
            && i > 0
            && i + 1 < chars.len()
            && is_hangul_syllable(chars[i - 1])
            && is_hangul_syllable(chars[i + 1])
        {
            let prev_is_space_or_start = i == 1 || chars[i - 2] == ' ' || chars[i - 2] == '\n';
            let next_is_space_or_end = i + 2 == chars.len() || chars[i + 2] == ' ' || chars[i + 2] == '\n';
            if prev_is_space_or_start && next_is_space_or_end {
                i += 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn parse_xlsx(bytes: &[u8]) -> Result<DocIr> {
    let hidden_sheets = detect_xlsx_hidden_sheets(bytes).unwrap_or_default();
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).context("cannot open XLSX workbook")?;
    let mut blocks = Vec::new();
    let mut plain_lines = Vec::new();

    for name in wb.sheet_names().to_vec() {
        // D-05: Exclude hidden / veryHidden sheets from active visible body; retain names in metadata.
        if hidden_sheets.iter().any(|h| h == &name) {
            continue;
        }
        let Ok(range) = wb.worksheet_range(&name) else { continue };
        let (rows, cols) = range.get_size();
        let mut cells = Vec::new();
        for (r, row) in range.rows().enumerate() {
            for (c, val) in row.iter().enumerate() {
                let txt = match val {
                    Data::Empty => String::new(),
                    Data::String(s) => s.trim().to_string(),
                    Data::Int(v) => v.to_string(),
                    Data::Float(v) => format!("{v}"),
                    Data::Bool(b) => b.to_string(),
                    other => other.to_string(),
                };
                if !txt.is_empty() {
                    cells.push(CellIr { row: r, col: c, row_span: 1, col_span: 1, text: txt });
                }
            }
        }
        blocks.push(DocBlock::Heading { level: 1, breadcrumb: name.clone(), text: name });
        let tbl = TableIr {
            rows,
            cols,
            col_widths: vec![1; cols],
            cells,
            unit_multiplier: 1,
            carried_scale_from_prev: false,
            headers: Vec::new(),
            cell_changes: Vec::new(),
        };
        plain_lines.extend(tbl.to_plain_rows().into_iter().filter(|l| !l.trim().is_empty()));
        blocks.push(DocBlock::Table(tbl));
    }

    let mut ir = DocIr::new(
        "xlsx",
        if plain_lines.is_empty() {
            VisionFallbackNeed::FullPage
        } else {
            VisionFallbackNeed::None
        },
    );
    ir.blocks = blocks;
    ir.plain_text = plain_lines.join("\n");
    ir.hidden_sheets = hidden_sheets;
    Ok(ir.finalize())
}

/// Inspects `xl/workbook.xml` and returns sheet names marked `state="hidden"` or `state="veryHidden"`.
pub fn detect_xlsx_hidden_sheets(bytes: &[u8]) -> Result<Vec<String>> {
    let mut arc = ZipArchive::new(Cursor::new(bytes)).context("cannot open XLSX zip container")?;
    let mut xml = String::new();
    if let Ok(mut f) = arc.by_name("xl/workbook.xml") {
        f.read_to_string(&mut xml)?;
    } else {
        return Ok(Vec::new());
    }
    let mut reader = XmlReader::from_str(&xml);
    let mut buf = Vec::new();
    let mut hidden = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.local_name().as_ref() == b"sheet" => {
                let mut name: Option<String> = None;
                let mut state: Option<String> = None;
                for attr in e.attributes().flatten() {
                    match attr.key.local_name().as_ref() {
                        b"name" => name = std::str::from_utf8(&attr.value).ok().map(str::to_string),
                        b"state" => state = std::str::from_utf8(&attr.value).ok().map(str::to_string),
                        _ => {}
                    }
                }
                if state
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("veryHidden") || s.eq_ignore_ascii_case("hidden"))
                {
                    if let Some(n) = name {
                        hidden.push(n);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(hidden)
}

pub fn parse_csv(bytes: &[u8]) -> Result<DocIr> {
    let mut rdr = csv::ReaderBuilder::new().has_headers(false).flexible(true).from_reader(bytes);
    let mut cells = Vec::new();
    let (mut rows, mut cols) = (0usize, 0usize);
    for (r, rec) in rdr.records().enumerate() {
        let rec = rec?;
        rows = r + 1;
        cols = cols.max(rec.len());
        for (c, field) in rec.iter().enumerate() {
            if !field.trim().is_empty() {
                cells.push(CellIr { row: r, col: c, row_span: 1, col_span: 1, text: field.trim().to_string() });
            }
        }
    }
    let tbl = TableIr {
        rows,
        cols,
        col_widths: vec![1; cols],
        cells,
        unit_multiplier: 1,
        carried_scale_from_prev: false,
        headers: Vec::new(),
        cell_changes: Vec::new(),
    };
    let plain_text = tbl.to_plain_rows().join("\n");
    let mut ir = DocIr::new(
        "csv",
        if plain_text.trim().is_empty() {
            VisionFallbackNeed::FullPage
        } else {
            VisionFallbackNeed::None
        },
    );
    ir.blocks = vec![DocBlock::Table(tbl)];
    ir.plain_text = plain_text;
    Ok(ir.finalize())
}

fn non_ws_chars(s: &str) -> usize {
    s.chars().filter(|c| !c.is_whitespace()).count()
}

fn contains_bytes_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn count_bytes_subslice(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    haystack.windows(needle.len()).filter(|w| *w == needle).count()
}

/// Inspects raw PDF stream bytes for embedded image XObjects, heavy vector draw ops,
/// and 0pt/hidden (`0 Tf`, `3 Tr`) text runs (4-factor composite OCR gate).
fn scan_pdf_stream_signals(bytes: &[u8]) -> (bool, usize, usize) {
    let has_image_xobj = contains_bytes_ci(bytes, b"/Subtype /Image")
        || contains_bytes_ci(bytes, b"/Subtype/Image");
    let vector_ops = count_bytes_subslice(bytes, b" re\n")
        + count_bytes_subslice(bytes, b" re\r")
        + count_bytes_subslice(bytes, b" re ")
        + count_bytes_subslice(bytes, b" l\n")
        + count_bytes_subslice(bytes, b" l ");
    let hidden_runs = count_bytes_subslice(bytes, b" 0 Tf")
        + count_bytes_subslice(bytes, b" 0.0 Tf")
        + count_bytes_subslice(bytes, b" 3 Tr");
    (has_image_xobj, vector_ops, hidden_runs)
}

pub fn parse_pdf(bytes: &[u8]) -> Result<DocIr> {
    let read = super::pdf_text::read_pdf(bytes);
    let extracted = read.lines.join("\n");
    let (has_image_xobj, vector_ops, hidden_runs) = scan_pdf_stream_signals(bytes);

    // D-09: Classify PDF OCR fallback per page using Unicode non-whitespace char count (4-factor composite gate).
    let raw_pages: Vec<&str> = extracted.split('\x0c').collect();
    let mut page_fallbacks = Vec::with_capacity(raw_pages.len().max(1));
    let mut repaired = Vec::new();
    let mut repaired_changed_lines = 0usize;
    let mut total_non_empty_lines = 0usize;

    for page in &raw_pages {
        let mut page_non_ws = 0usize;
        for raw_line in page.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let fixed = repair_hangul_false_kerning(trimmed);
            total_non_empty_lines += 1;
            if fixed != trimmed {
                repaired_changed_lines += 1;
            }
            page_non_ws += non_ws_chars(&fixed);
            repaired.push(fixed);
        }
        let page_fb = if page_non_ws < 16 {
            VisionFallbackNeed::FullPage
        } else if (has_image_xobj || vector_ops >= 12) && page_non_ws < 64 {
            VisionFallbackNeed::EmbeddedOnly
        } else {
            VisionFallbackNeed::None
        };
        page_fallbacks.push(page_fb);
    }

    let total_non_ws: usize = repaired.iter().map(|s| non_ws_chars(s)).sum();
    let kerning_repair_heavy = total_non_empty_lines > 0
        && repaired_changed_lines * 100 >= total_non_empty_lines * 40
        && total_non_ws < 64;
    let all_full = !page_fallbacks.is_empty()
        && page_fallbacks.iter().all(|&f| f == VisionFallbackNeed::FullPage);
    let any_fallback = page_fallbacks
        .iter()
        .any(|&f| f != VisionFallbackNeed::None);

    let fallback = if total_non_ws < 16 || all_full {
        VisionFallbackNeed::FullPage
    } else if any_fallback || has_image_xobj || vector_ops >= 12 || kerning_repair_heavy {
        VisionFallbackNeed::EmbeddedOnly
    } else {
        VisionFallbackNeed::None
    };

    let blocks = read.blocks.unwrap_or_else(|| {
        repaired.iter().map(|text| DocBlock::Paragraph { text: text.clone(), track_changes: Vec::new() }).collect()
    });
    let mut ir = DocIr::new("pdf", fallback);
    ir.blocks = blocks;
    ir.plain_text = repaired.join("\n");
    ir.page_fallbacks = page_fallbacks;
    ir.hidden_run_count = hidden_runs;
    Ok(ir.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn detects_very_hidden_sheets_in_workbook_xml() {
        let mut cur = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cur);
            zw.start_file("xl/workbook.xml", SimpleFileOptions::default()).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheets><sheet name="PublicSummary" sheetId="1" r:id="rId1"/><sheet name="SecretRecipe" sheetId="2" state="veryHidden" r:id="rId2"/></sheets></workbook>"#,
            )
            .unwrap();
            zw.finish().unwrap();
        }
        let found = detect_xlsx_very_hidden_sheets(&cur.into_inner()).unwrap();
        assert_eq!(found, vec!["SecretRecipe".to_string()]);
    }

    #[test]
    fn pdf_uses_non_ws_char_count_for_hangul_and_counts_hidden_ops() {
        // 6 Hangul chars == 18 UTF-8 bytes (< 16 chars => must trigger FullPage, not None).
        let hangul_page = "대한민국계약";
        assert!(hangul_page.len() >= 18);
        assert_eq!(non_ws_chars(hangul_page), 6);

        let ir = parse_pdf(hangul_page.as_bytes()).unwrap();
        assert_eq!(ir.fallback, VisionFallbackNeed::FullPage);

        let fake_pdf = b"%PDF-1.4\nBT /F1 0 Tf (hidden) Tj 3 Tr /F2 0.0 Tf ET /Subtype /Image";
        let (has_img, _vec_ops, hidden) = scan_pdf_stream_signals(fake_pdf);
        assert!(has_img);
        assert_eq!(hidden, 3);
        let ir2 = parse_pdf(fake_pdf).unwrap();
        assert_eq!(ir2.hidden_run_count, 3);
    }
}
