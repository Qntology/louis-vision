//! Native XLSX (`calamine`), CSV (`csv`), and Hangul digital PDF (`pdf-extract`) readers
//! with multi-header normalization and Hangul false-kerning repair (`"한 국 정 부" -> "한국정부"`).

use std::io::{Cursor, Read, Write};

use anyhow::{Context, Result};
use calamine::{open_workbook_from_rs, Data, ExcelDateTime, ExcelDateTimeType, Reader as CalamineReader, Xlsx};
use quick_xml::events::Event;
use quick_xml::{Reader as XmlReader, XmlVersion};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::ir::{CellIr, DocBlock, DocIr, TableIr, VisionFallbackNeed};

/// Inspects `xl/workbook.xml` inside `.xlsx`/`.xlsm` bytes and returns sheet names marked `state="veryHidden"`.
pub fn detect_xlsx_very_hidden_sheets(bytes: &[u8]) -> Result<Vec<String>> {
    sheets_in_state(bytes, &["veryHidden"])
}

/// Inspects `xl/workbook.xml` and returns sheet names marked `state="hidden"` or `state="veryHidden"`.
pub fn detect_xlsx_hidden_sheets(bytes: &[u8]) -> Result<Vec<String>> {
    sheets_in_state(bytes, &["veryHidden", "hidden"])
}

/// The names as they are shown: "P&L" stands in the file as `P&amp;L`, and under that name a hidden sheet was not found and read out.
fn sheets_in_state(bytes: &[u8], states: &[&str]) -> Result<Vec<String>> {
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
                let of = |key: &[u8]| {
                    let attr = e.attributes().flatten().find(|attr| attr.key.local_name().as_ref() == key)?;
                    Some(attr.normalized_value(XmlVersion::Implicit1_0).map_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned(), |value| value.into_owned()))
                };
                if of(b"state").is_some_and(|state| states.iter().any(|wanted| state.eq_ignore_ascii_case(wanted))) {
                    hidden.extend(of(b"name"));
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
fn cell_text(cell: &Data, since_1904: bool) -> String {
    // Behind the last day a sheet can show, 9999-12-31, stands a number that only got the look of a date: the order number 20260905
    let end = if since_1904 { 2_957_004.0 } else { 2_958_466.0 };
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(v) => v.to_string(),
        Data::Float(v) => format!("{v}"),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(at) if (0.0..end).contains(&at.as_f64()) => {
            let seconds = (at.as_f64() * 86_400.0).round() as u64; // a midnight that was added up is 46270.99999999994
            let clock = |seconds: u64| {
                let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
                if second > 0 { format!("{hour:02}:{minute:02}:{second:02}") } else { format!("{hour:02}:{minute:02}") }
            };
            let (day, rest) = (seconds / 86_400, seconds % 86_400);
            match (at.is_duration(), day) {
                (true, _) => clock(seconds),
                // Nobody writes a day of early 1900. It is a time of days and hours ("3 days 12:00"), or a clock that ran over midnight: 22:00 and eight hours
                (false, 1..60) if at.as_f64().fract() == 0.0 => at.to_string(),
                (false, 1..60) => format!("{day} d {}", clock(rest)),
                (false, 0) => clock(rest),
                _ => {
                    let (year, month, day, ..) = ExcelDateTime::new(day as f64, ExcelDateTimeType::DateTime, since_1904).to_ymd_hms_milli();
                    let date = format!("{year:04}-{month:02}-{day:02}");
                    if rest > 0 { format!("{date} {}", clock(rest)) } else { date }
                }
            }
        }
        other => other.to_string(),
    }
}

/// Excel in Chinese, Japanese and Korean has date formats of its own, 27 to 36 and 50 to 58, and does not write into the file what they look like. The
/// library knows the western ones only. This is the workbook with a line for each of them, or `None` when it uses none.
fn with_eastern_dates(bytes: &[u8]) -> Option<Vec<u8>> {
    const STYLES: &str = "xl/styles.xml";
    let mut book = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut styles = String::new();
    book.by_name(STYLES).ok()?.read_to_string(&mut styles).ok()?;
    let (mut reader, mut root, mut used, mut told) = (XmlReader::from_str(&styles), None, Vec::new(), Vec::new());
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) => {
                let id = e.attributes().flatten().find(|attr| attr.key.local_name().as_ref() == b"numFmtId").and_then(|attr| std::str::from_utf8(&attr.value).ok()?.parse::<u32>().ok());
                match e.local_name().as_ref() {
                    b"styleSheet" => root = Some(reader.buffer_position() as usize),
                    b"xf" => used.extend(id.filter(|id| matches!(id, 27..=36 | 50..=58))),
                    b"numFmt" => told.extend(id),
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    used.sort_unstable();
    used.dedup();
    used.retain(|id| !told.contains(id));
    let root = root.filter(|_| !used.is_empty())?;
    let formats: String = used.iter().map(|id| format!(r#"<numFmt numFmtId="{id}" formatCode="yyyy-mm-dd"/>"#)).collect();
    styles.insert_str(root, &format!("<numFmts>{formats}</numFmts>"));
    let mut out = ZipWriter::new(Cursor::new(Vec::with_capacity(bytes.len() + formats.len())));
    for n in 0..book.len() {
        let file = book.by_index_raw(n).ok()?;
        if file.name() == STYLES {
            out.start_file(STYLES, SimpleFileOptions::default()).ok()?;
            out.write_all(styles.as_bytes()).ok()?;
        } else {
            out.raw_copy_file(file).ok()?;
        }
    }
    Some(out.finish().ok()?.into_inner())
}

/// In a table of items an empty cell keeps its place. Left out, everything behind it stood one column too far to the left, and the supplier became the
/// order number. A line with only a label and a value is no such row, as the gap between the two says nothing, nor is the line of the totals, which
/// fills only a few columns.
fn keep_places(cells: &mut Vec<CellIr>, rows: usize) {
    let mut filled: Vec<Vec<usize>> = vec![Vec::new(); rows];
    cells.iter().for_each(|cell| filled[cell.row].push(cell.col));
    let mut names: &[usize] = &[]; // the columns of the widest row so far; an empty line or a wider row begins another table
    let mut places = Vec::new();
    for (row, columns) in filled.iter().enumerate() {
        if columns.len() > 2 && columns.len() * 2 > names.len() && columns.iter().all(|col| names.contains(col)) {
            places.extend(names.iter().filter(|col| !columns.contains(col)).map(|&col| CellIr { row, col, row_span: 1, col_span: 1, text: String::new() }));
        } else if columns.is_empty() || columns.len() > 2 && columns.iter().any(|col| !names.contains(col)) {
            names = columns;
        }
    }
    cells.append(&mut places);
    cells.sort_by_key(|cell| (cell.row, cell.col));
}

pub fn parse_xlsx(bytes: &[u8]) -> Result<DocIr> {
    let hidden_sheets = detect_xlsx_hidden_sheets(bytes).unwrap_or_default();
    let eastern = with_eastern_dates(bytes);
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(eastern.as_deref().unwrap_or(bytes))).context("cannot open XLSX workbook")?;
    let since_1904 = wb.has_1904_epoch();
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
                let txt = cell_text(val, since_1904);
                if !txt.is_empty() {
                    cells.push(CellIr { row: r, col: c, row_span: 1, col_span: 1, text: txt });
                }
            }
        }
        keep_places(&mut cells, rows);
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

/// The sign between the cells of a CSV file. Excel writes a semicolon wherever a comma stands inside numbers: Germany, France, Italy, Spain, Portugal,
/// the Netherlands, Czechia. Read with commas, "Totale;1.234,56" fell apart in the middle of the number.
///
/// A list of sizes in one column ("S;M;L;XL") has more semicolons than the numbers beside it have commas. There the comma gives more lines the same number
/// of cells, as the names above such a list have no semicolon.
fn cell_sign(bytes: &[u8]) -> u8 {
    const SIGNS: [u8; 3] = [b',', b';', b'\t'];
    let digit = |at: Option<usize>| at.and_then(|at| bytes.get(at)).is_some_and(u8::is_ascii_digit);
    let (mut found, mut here, mut lines, mut quoted) = ([(0usize, 0usize); 3], [0usize; 3], 0usize, false);
    let mut widths: [Vec<usize>; 3] = Default::default(); // of every line, how often each sign stands in it
    let mut width = [0usize; 3];
    for (at, &b) in bytes.iter().chain(b"\n").enumerate() {
        if b == b'"' {
            quoted = !quoted;
        } else if b == b'\n' && !quoted {
            for (sum, count) in found.iter_mut().zip(std::mem::take(&mut here)) {
                *sum = (sum.0 + usize::from(count > 0), sum.1 + count);
            }
            widths.iter_mut().zip(std::mem::take(&mut width)).for_each(|(of, count)| of.push(count));
            lines += 1;
            if lines == 20 {
                break;
            }
        } else if let Some(sign) = SIGNS.iter().position(|sign| *sign == b).filter(|_| !quoted) {
            let of_a_number = b == b',' && digit(at.checked_sub(1)) && digit(Some(at + 1));
            here[sign] += usize::from(!of_a_number);
            width[sign] += 1;
        }
    }
    // How many lines a sign gives the same number of cells, and that number
    let alike = |sign: usize| widths[sign].iter().filter(|&&n| n > 0).map(|n| (widths[sign].iter().filter(|&m| m == n).count(), *n)).max().unwrap_or((0, 0));
    // On most lines, and more often than a comma that stands in no number
    let best = (1..SIGNS.len()).filter(|&sign| found[sign].0 * 2 >= lines && found[sign].1 > found[0].1).max_by_key(|&sign| found[sign].1);
    // One of the lines that the comma makes alike has to be without the other sign, as the names above such a list are, or the comma makes all lines alike. A
    // bank statement has neither: its lines differ in length, and every amount has a comma
    let names_have_commas_only = |sign: usize| widths[0].iter().zip(&widths[sign]).any(|(&commas, &others)| commas == alike(0).1 && others == 0);
    let commas_everywhere = (0..widths[0].len()).filter(|&line| widths.iter().any(|of| of[line] > 0)).all(|line| widths[0][line] == alike(0).1);
    SIGNS[best.filter(|&sign| found[0].1 == 0 || alike(0).0 <= alike(sign).0 || !names_have_commas_only(sign) && !commas_everywhere).unwrap_or(0)]
}

pub fn parse_csv(bytes: &[u8]) -> Result<DocIr> {
    let mut rdr = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(cell_sign(bytes)).from_reader(bytes);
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
    keep_places(&mut cells, rows);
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

    /// A workbook with one sheet, whose rows are given as the XML of their cells. Style 1 is a date, style 2 a clock, style 3 a date with one, style 4 a length of time; 5 to 7 are
    /// a date, a clock and another date of an eastern Excel, which writes only their numbers.
    fn workbook(rows: &[&str]) -> Vec<u8> {
        let main = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
        let sheet: String = rows.iter().enumerate().map(|(r, cells)| format!(r#"<row r="{}">{cells}</row>"#, r + 1)).collect();
        let files = [
            ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#.to_string()),
            ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string()),
            ("xl/workbook.xml", format!(r#"<workbook {main} xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Invoice" sheetId="1" r:id="r1"/></sheets></workbook>"#)),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="r2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.to_string()),
            ("xl/styles.xml", format!(r#"<styleSheet {main}><cellXfs count="8"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="20"/><xf numFmtId="22"/><xf numFmtId="46"/><xf numFmtId="31"/><xf numFmtId="32"/><xf numFmtId="57"/></cellXfs></styleSheet>"#)),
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
        let mut rows: Vec<String> = Vec::new();
        for (label, style, value) in [
            ("Date", 1, "46270"), ("Pickup", 3, "46270.604166666664"), ("Opens", 2, "0.3541666666666667"), ("Quantity", 0, "46270"), ("Price", 0, "12.5"), ("Hours this week", 4, "1.5208333333333333"),
            ("Late by", 1, "-3"), ("发票日期", 5, "46270"), ("開店", 6, "0.3541666666666667"), ("発行日", 7, "46270"), ("Midnight, added up", 3, "46270.99999999994"), ("Order", 1, "20260905"),
            ("End of the night shift", 2, "1.25"), ("Last day", 1, "2958465"), ("Closes", 2, "1"),
        ] {
            let at = rows.len() + 1;
            rows.push(format!(r#"<c r="A{at}" t="inlineStr"><is><t>{label}</t></is></c><c r="B{at}" s="{style}"><v>{value}</v></c>"#));
        }
        let ir = parse_xlsx(&workbook(&rows.iter().map(String::as_str).collect::<Vec<_>>())).unwrap();
        let DocBlock::Table(table) = &ir.blocks[1] else { panic!("{:?}", ir.blocks) };
        let said: Vec<&str> = table.cells.iter().filter(|cell| cell.col == 1).map(|cell| cell.text.as_str()).collect();
        assert_eq!(said, ["2026-09-05", "2026-09-05 14:30", "08:30", "46270", "12.5", "36:30", "-3", "2026-09-05", "08:30", "2026-09-05", "2026-09-06", "20260905", "1 d 06:00", "9999-12-31", "1"]);
    }

    /// Everything behind an empty cell stood one column too far to the left: the supplier became the order number.
    #[test]
    fn an_empty_cell_keeps_its_place_in_a_table_of_items() {
        let lines = "Invoice,CI-1\n\nNo.,PO no,Supplier,Date,Quantity,Total\nINV-1,,Rossi Srl,2026-09-05,40,500\nINV-2,PO-7,Oak Ltd.,2026-09-06,,\nTotal,,,,40,500\n\nShip to,,Hamburg\n";
        let ir = parse_csv(lines.as_bytes()).unwrap();
        assert_eq!(ir.plain_text.lines().filter(|line| !line.is_empty()).collect::<Vec<_>>(), [
            "Invoice | CI-1", "No. | PO no | Supplier | Date | Quantity | Total", "INV-1 |  | Rossi Srl | 2026-09-05 | 40 | 500", "INV-2 | PO-7 | Oak Ltd. | 2026-09-06 |  | ",
            "Total | 40 | 500", "Ship to | Hamburg",
        ]);
    }

    /// Where a comma stands inside the numbers, Excel writes a semicolon between the cells.
    #[test]
    fn a_csv_of_a_country_with_decimal_commas_falls_apart_at_the_semicolons() {
        let rows = |text: &str| parse_csv(text.as_bytes()).unwrap().plain_text.lines().map(str::to_string).collect::<Vec<_>>();
        assert_eq!(rows("Data:;15/09/2026;Totale:;1.234,56\n"), ["Data: | 15/09/2026 | Totale: | 1.234,56"]);
        assert_eq!(rows("Artikel;Menge;Preis, netto\nBecher;40;2,50\n\"Teller; tief\";12;3,10\n"), ["Artikel | Menge | Preis, netto", "Becher | 40 | 2,50", "Teller; tief | 12 | 3,10"]);
        assert_eq!(rows("Name\tQty\nMug\t4\n"), ["Name | Qty", "Mug | 4"]);
        assert_eq!(rows("Rechnung;RE-7\nSumme;100,00\nVersand;DHL;Express;5,90\nGesamt;105,90\n")[1..3], ["Summe | 100,00", "Versand | DHL | Express | 5,90"], "lines of different lengths");
        for with_commas in ["Name,Note\nMug,red; large\n", "1,2,3\n4,5,6\n", "Buyer,\"1,234.50\"\n", "One column; and a remark\nplain\nplain\nplain\n",
            "SKU,Price,Stock,Weight,Sizes\n1001,19.90,12,250,S;M;L;XL\n1002,24.90,7,310,S;M;L;XL\n1003,9.90,40,120,S;M;L;XL\n",
            "1,3.50,red;blue;green\n2,4.00,black;white\n3,1.20,S;M;L;XL\n"] {
            assert_eq!(cell_sign(with_commas.as_bytes()), b',', "{with_commas}");
        }
        // The head of a bank statement has lines of other lengths, and a name with a comma; every amount has one
        let statement = "Konto;Girokonto\nInhaber;Rossi, Anna\nSaldo;1.234,56 EUR\n\nDatum;Empfänger;Betrag\n14.09.2026;REWE;-45,90\n13.09.2026;Stadtwerke;-80,00\n12.09.2026;Oak Ltd.;250,00\n";
        assert_eq!(cell_sign(statement.as_bytes()), b';');
    }

    /// "P&L" is `P&amp;L` in the file. Under that name nobody found the hidden sheet, and its prices were read out.
    #[test]
    fn a_hidden_sheet_stays_hidden_whatever_its_name() {
        let mut book = ZipArchive::new(Cursor::new(workbook(&[r#"<c r="A1" t="inlineStr"><is><t>Our cost 70 EUR</t></is></c>"#]))).unwrap();
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        for n in 0..book.len() {
            let mut text = String::new();
            let mut file = book.by_index(n).unwrap();
            file.read_to_string(&mut text).unwrap();
            out.start_file(file.name(), SimpleFileOptions::default()).unwrap();
            out.write_all(text.replace(r#"name="Invoice""#, r#"name="P&amp;L" state="hidden""#).as_bytes()).unwrap();
        }
        let ir = parse_xlsx(&out.finish().unwrap().into_inner()).unwrap();
        assert_eq!((ir.hidden_sheets.as_slice(), ir.plain_text.as_str()), (["P&L".to_string()].as_slice(), ""));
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
