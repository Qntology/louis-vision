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

/// What a cell says. A sheet keeps a date as the number of days since 1900 and a length of time as a part of a day, and those numbers say nothing
/// to anybody: "Date | 46270", "Hours | 1.5208333333333333".
fn cell_text(cell: &Data) -> String {
    let clock = |hour: u64, minute: u64, second: u64| if second > 0 { format!("{hour:02}:{minute:02}:{second:02}") } else { format!("{hour:02}:{minute:02}") };
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(v) => v.to_string(),
        Data::Float(v) => format!("{v}"),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(at) if at.is_duration() && at.as_f64() >= 0.0 => {
            let seconds = (at.as_f64() * 86_400.0).round() as u64;
            clock(seconds / 3600, seconds / 60 % 60, seconds % 60)
        }
        Data::DateTime(at) if at.as_f64() >= 0.0 => {
            let (year, month, day, hour, minute, second, _) = at.to_ymd_hms_milli();
            let clock = clock(hour.into(), minute.into(), second.into());
            match (at.as_f64() < 1.0, clock == "00:00") {
                (true, _) => clock,
                (false, true) => format!("{year:04}-{month:02}-{day:02}"),
                (false, false) => format!("{year:04}-{month:02}-{day:02} {clock}"),
            }
        }
        other => other.to_string(),
    }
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
                let txt = cell_text(val);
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
    let (has_image_xobj, vector_ops, hidden_runs) = scan_pdf_stream_signals(bytes);

    // D-09: Classify PDF OCR fallback per page using Unicode non-whitespace char count (4-factor composite gate).
    let pages = read.pages.max(1);
    let mut page_fallbacks = Vec::with_capacity(pages as usize);
    let mut repaired: Vec<(u32, String)> = Vec::new();
    let mut repaired_changed_lines = 0usize;
    let mut total_non_empty_lines = 0usize;

    for page in 1..=pages {
        let mut page_non_ws = 0usize;
        for raw_line in read.lines.iter().filter(|(own, _)| *own == page).flat_map(|(_, line)| line.lines()) {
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
            repaired.push((page, fixed));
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

    let total_non_ws: usize = repaired.iter().map(|(_, s)| non_ws_chars(s)).sum();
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
        repaired.iter().map(|(page, text)| (*page, DocBlock::Paragraph { text: text.clone(), track_changes: Vec::new() })).collect()
    });
    let mut ir = DocIr::new("pdf", fallback);
    ir.page_starts = (1..=pages).map(|page| blocks.partition_point(|(own, _)| *own < page)).collect();
    ir.blocks = blocks.into_iter().map(|(_, block)| block).collect();
    ir.plain_text = repaired.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("\n");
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

    /// A workbook with one sheet, whose rows are given as the XML of their cells. Style 1 is a date, style 2 a clock, style 3 a date with one, style 4 a length of time.
    fn workbook(rows: &[&str]) -> Vec<u8> {
        let main = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
        let sheet: String = rows.iter().enumerate().map(|(r, cells)| format!(r#"<row r="{}">{cells}</row>"#, r + 1)).collect();
        let files = [
            ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#.to_string()),
            ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string()),
            ("xl/workbook.xml", format!(r#"<workbook {main} xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Invoice" sheetId="1" r:id="r1"/></sheets></workbook>"#)),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="r2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.to_string()),
            ("xl/styles.xml", format!(r#"<styleSheet {main}><cellXfs count="5"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="20"/><xf numFmtId="22"/><xf numFmtId="46"/></cellXfs></styleSheet>"#)),
            ("xl/worksheets/sheet1.xml", format!("<worksheet {main}><sheetData>{sheet}</sheetData></worksheet>")),
        ];
        let mut out = Cursor::new(Vec::new());
        let mut zip = ZipWriter::new(&mut out);
        for (name, text) in files {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        out.into_inner()
    }

    /// The invoice of a customer had "Date | 46270". No field for a date took it, and nobody could tell the day.
    #[test]
    fn a_date_in_a_sheet_is_read_as_a_date() {
        let label = |at: &str, text: &str| format!(r#"<c r="{at}" t="inlineStr"><is><t>{text}</t></is></c>"#);
        let rows = [
            label("A1", "Date") + r#"<c r="B1" s="1"><v>46270</v></c>"#,
            label("A2", "Pickup") + r#"<c r="B2" s="3"><v>46270.604166666664</v></c>"#,
            label("A3", "Opens") + r#"<c r="B3" s="2"><v>0.3541666666666667</v></c>"#,
            label("A4", "Quantity") + r#"<c r="B4"><v>46270</v></c>"#,
            label("A5", "Price") + r#"<c r="B5"><v>12.5</v></c>"#,
            label("A6", "Hours this week") + r#"<c r="B6" s="4"><v>1.5208333333333333</v></c>"#,
            label("A7", "Late by") + r#"<c r="B7" s="1"><v>-3</v></c>"#,
        ];
        let ir = parse_xlsx(&workbook(&rows.iter().map(String::as_str).collect::<Vec<_>>())).unwrap();
        let DocBlock::Table(table) = &ir.blocks[1] else { panic!("{:?}", ir.blocks) };
        let said: Vec<&str> = table.cells.iter().filter(|cell| cell.col == 1).map(|cell| cell.text.as_str()).collect();
        assert_eq!(said, ["2026-09-05", "2026-09-05 14:30", "08:30", "46270", "12.5", "36:30", "-3"]);
    }

    /// A PDF with these lines on each of its pages.
    fn pdf(pages: &[&[&str]]) -> Vec<u8> {
        let kids: Vec<String> = (0..pages.len()).map(|n| format!("{} 0 R", 4 + 2 * n)).collect();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        ];
        for (n, lines) in pages.iter().enumerate() {
            let text: String = lines.iter().enumerate().map(|(i, line)| format!("BT /F1 12 Tf 56 {} Td ({line}) Tj ET\n", 760 - 20 * i)).collect();
            objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 5 + 2 * n));
            objects.push(format!("<< /Length {} >>\nstream\n{text}endstream", text.len()));
        }
        let (mut out, mut places) = (b"%PDF-1.4\n".to_vec(), Vec::new());
        for (n, object) in objects.iter().enumerate() {
            places.push(out.len());
            out.extend(format!("{} 0 obj\n{object}\nendobj\n", n + 1).bytes());
        }
        let table = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
        places.iter().for_each(|at| out.extend(format!("{at:010} 00000 n \n").bytes()));
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF", objects.len() + 1).bytes());
        out
    }

    /// An invoice and a packing list are often sent as one file. Who reads them has to know where one ends, and an empty page
    /// between them needs an eye, not the whole file.
    #[test]
    fn a_file_is_read_page_by_page() {
        let ir = parse_pdf(&pdf(&[&["Commercial Invoice CI-26-001", "Total 48,000 USD"], &[], &["Packing List PL-26-001", "Forty cartons"]])).unwrap();
        let said = |blocks: &[DocBlock]| -> Vec<String> {
            blocks.iter().map(|block| if let DocBlock::Paragraph { text, .. } = block { text.clone() } else { panic!("{block:?}") }).collect()
        };
        assert_eq!(ir.pages().into_iter().map(said).collect::<Vec<_>>(), [vec!["Commercial Invoice CI-26-001", "Total 48,000 USD"], vec![], vec!["Packing List PL-26-001", "Forty cartons"]]);
        assert_eq!(ir.page_fallbacks, [VisionFallbackNeed::None, VisionFallbackNeed::FullPage, VisionFallbackNeed::None]);
        assert_eq!(ir.plain_text.lines().count(), 4);
        let one = DocIr { blocks: ir.blocks.clone(), ..DocIr::new("docx", VisionFallbackNeed::None) };
        assert_eq!(one.pages().len(), 1, "a format without pages is one page");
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
