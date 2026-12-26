//! Native `.docx` AST parser: `<w:tblGrid>`/`gridSpan`/`vMerge` 2D grid restoration,
//! `outlineLvl` heading breadcrumbs, `<w:ins>`/`<w:del>` track changes, and `word/media/*` detection.

use std::io::{Cursor, Read};

use anyhow::{bail, Context, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use super::{cell_lines, said_by_reference, soft_lines, SOFT};
use super::ir::{
    CellIr, CellTrackChange, DocBlock, DocIr, EmbeddedMedia, TableIr, TrackChange,
    VisionFallbackNeed,
};

pub fn parse_docx(bytes: &[u8]) -> Result<DocIr> {
    let mut arc = ZipArchive::new(Cursor::new(bytes)).context("not a valid DOCX ZIP archive")?;
    let mut media = Vec::new();
    for i in 0..arc.len() {
        let f = arc.by_index(i)?;
        if f.name().starts_with("word/media/") {
            media.push(EmbeddedMedia { path: f.name().to_string(), bytes_len: f.size() as usize });
        }
    }
    let mut xml = String::new();
    arc.by_name("word/document.xml").context("missing word/document.xml")?.read_to_string(&mut xml)?;

    let (blocks, hidden_run_count) = parse_docx_xml(&xml)?;
    let mut plain_lines = Vec::new();
    for b in &blocks {
        match b {
            DocBlock::Heading { text, .. } | DocBlock::Paragraph { text, .. } => {
                if !text.trim().is_empty() {
                    plain_lines.push(text.clone());
                }
            }
            DocBlock::Table(t) => plain_lines.extend(t.to_plain_rows().into_iter().filter(|s| !s.trim().is_empty())),
        }
    }
    let fallback = match (plain_lines.is_empty(), media.is_empty()) {
        (true, _) => VisionFallbackNeed::FullPage,
        (false, false) => VisionFallbackNeed::EmbeddedOnly,
        (false, true) => VisionFallbackNeed::None,
    };
    let mut ir = DocIr::new("docx", fallback);
    ir.blocks = blocks;
    ir.media = media;
    ir.plain_text = plain_lines.join("\n");
    ir.hidden_run_count = hidden_run_count;
    Ok(ir.finalize())
}

fn parse_docx_xml(xml: &str) -> Result<(Vec<DocBlock>, usize)> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut blocks = Vec::new();
    let mut heading_stack: Vec<(u8, String)> = Vec::new();
    let mut hidden_run_count = 0usize;

    let mut in_tbl = false;
    let mut col_widths: Vec<u32> = Vec::new();
    let mut raw_rows: Vec<Vec<(usize, Option<&'static str>, String)>> = Vec::new();
    let mut in_tr = false;
    let mut cur_row_cells: Vec<(usize, Option<&'static str>, String)> = Vec::new();
    let mut in_tc = false;
    let mut cur_cspan = 1usize;
    let mut cur_vmerge: Option<&'static str> = None;
    let mut tc_text = String::new();
    let mut cur_tc_col_offset = 0usize;

    let mut in_p = false;
    let mut outline_lvl: Option<u8> = None;
    let mut in_ins = false;
    let mut in_del = false;
    let mut in_strike = false;
    let mut in_vanish = false;
    let mut run_vert: u8 = 0; // 0 = normal, 1 = superscript, 2 = subscript
    let mut in_text_el = false;
    let mut in_run = false;
    let mut said = String::new();
    let mut ins_buf = String::new();
    let mut del_buf = String::new();
    let mut struck_buf = String::new();
    let mut p_text = String::new();
    let mut p_changes: Vec<TrackChange> = Vec::new();
    let mut tc_cell_changes: Vec<CellTrackChange> = Vec::new();

    let w_val = |e: &quick_xml::events::BytesStart<'_>| -> Option<String> {
        for a in e.attributes().flatten() {
            if a.key.local_name().as_ref() == b"val" {
                return std::str::from_utf8(&a.value).ok().map(str::to_string);
            }
        }
        None
    };

    // What a run says goes where the run stands: struck or deleted text, a cell, a paragraph
    macro_rules! put {
        ($text:expr) => {{
            let text: &str = $text;
            if in_strike {
                struck_buf.push_str(text);
            } else if in_del {
                // D-06: Preserve <w:del> inside BOTH paragraphs and table cells!
                del_buf.push_str(text);
            } else if in_tc {
                if in_ins {
                    ins_buf.push_str(text);
                }
                tc_text.push_str(text);
            } else if in_ins {
                ins_buf.push_str(text);
                p_text.push_str(text);
            } else if in_p {
                p_text.push_str(text);
            }
        }};
    }

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                match e.local_name().as_ref() {
                    b"tbl" => {
                        in_tbl = true;
                        col_widths.clear();
                        raw_rows.clear();
                        tc_cell_changes.clear();
                    }
                    b"gridCol" if in_tbl => {
                        for a in e.attributes().flatten() {
                            if a.key.local_name().as_ref() == b"w" {
                                if let Ok(v) = std::str::from_utf8(&a.value).unwrap_or("0").parse::<u32>() {
                                    col_widths.push(v);
                                }
                            }
                        }
                    }
                    b"tr" if in_tbl => {
                        in_tr = true;
                        cur_row_cells.clear();
                        cur_tc_col_offset = 0;
                    }
                    b"tc" if in_tr => {
                        in_tc = true;
                        cur_cspan = 1;
                        cur_vmerge = None;
                        tc_text.clear();
                    }
                    b"gridSpan" if in_tc => {
                        if let Some(v) = w_val(&e).and_then(|s| s.parse::<usize>().ok()) {
                            cur_cspan = v.max(1);
                        }
                    }
                    b"vMerge" if in_tc => {
                        cur_vmerge = Some(match w_val(&e).as_deref() {
                            Some("restart") => "restart",
                            _ => "continue",
                        });
                    }
                    b"p" if !in_tc => {
                        in_p = true;
                        outline_lvl = None;
                        p_text.clear();
                        p_changes.clear();
                    }
                    b"outlineLvl" if in_p => {
                        if let Some(lvl) = w_val(&e).and_then(|s| s.parse::<u8>().ok()) {
                            outline_lvl = Some(lvl + 1);
                        }
                    }
                    b"r" => {
                        in_run = true;
                        in_strike = false;
                        in_vanish = false;
                        run_vert = 0;
                    }
                    // Outside a run `tab` is a stop of the ruler
                    b"tab" if in_run && !in_vanish => put!("\t"),
                    b"br" | b"cr" if in_run && !in_vanish => put!(if in_tc { SOFT } else { "\n" }),
                    b"vanish" => {
                        let off = w_val(&e).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            in_vanish = true;
                        }
                    }
                    b"sz" => {
                        if w_val(&e)
                            .and_then(|s| s.parse::<u32>().ok())
                            .is_some_and(|v| v <= 2)
                        {
                            in_vanish = true;
                        }
                    }
                    b"strike" | b"dstrike" => {
                        let off = w_val(&e).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            in_strike = true;
                        }
                    }
                    b"vertAlign" => {
                        match w_val(&e).as_deref() {
                            Some("superscript") => run_vert = 1,
                            Some("subscript") => run_vert = 2,
                            _ => run_vert = 0,
                        }
                    }
                    b"ins" => {
                        in_ins = true;
                        ins_buf.clear();
                    }
                    b"del" => {
                        in_del = true;
                        del_buf.clear();
                    }
                    b"t" | b"delText" => {
                        in_text_el = true;
                        said.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if in_text_el => said.push_str(&String::from_utf8_lossy(e.as_ref())),
            Ok(Event::GeneralRef(e)) if in_text_el => said.push_str(&said_by_reference(&e)),
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" | b"delText" => {
                    in_text_el = false;
                    let s = std::mem::take(&mut said);
                    let mark = [None, Some('^'), Some('_')][usize::from(run_vert)].filter(|_| !s.trim().is_empty());
                    match mark {
                        _ if in_vanish => hidden_run_count += usize::from(!s.trim().is_empty()),
                        Some(mark) => put!(&format!("{mark}{}", s.trim())),
                        None => put!(&s),
                    }
                }
                b"r" => {
                    in_run = false;
                    if in_strike && !struck_buf.trim().is_empty() {
                        let st = TrackChange::Struck(struck_buf.trim().to_string());
                        if in_tc {
                            tc_cell_changes.push(CellTrackChange {
                                row: raw_rows.len(),
                                col: cur_tc_col_offset,
                                change: st,
                            });
                        } else {
                            p_changes.push(st);
                        }
                    }
                    struck_buf.clear();
                    in_strike = false;
                    in_vanish = false;
                    run_vert = 0;
                }
                b"ins" => {
                    in_ins = false;
                    if !ins_buf.trim().is_empty() {
                        let ch = TrackChange::Inserted(ins_buf.trim().to_string());
                        if in_tc {
                            tc_cell_changes.push(CellTrackChange {
                                row: raw_rows.len(),
                                col: cur_tc_col_offset,
                                change: ch,
                            });
                        } else {
                            p_changes.push(ch);
                        }
                    }
                }
                b"del" => {
                    in_del = false;
                    if !del_buf.trim().is_empty() {
                        let ch = TrackChange::Deleted(del_buf.trim().to_string());
                        if in_tc {
                            tc_cell_changes.push(CellTrackChange {
                                row: raw_rows.len(),
                                col: cur_tc_col_offset,
                                change: ch,
                            });
                        } else {
                            p_changes.push(ch);
                        }
                    }
                }
                b"p" => {
                    if in_tc {
                        if !tc_text.is_empty() && !tc_text.ends_with('\n') {
                            tc_text.push('\n');
                        }
                    } else if in_p {
                        in_p = false;
                        let txt = soft_lines(&p_text);
                        if !txt.is_empty() {
                            if let Some(lvl) = outline_lvl {
                                while heading_stack.last().is_some_and(|(l, _)| *l >= lvl) {
                                    heading_stack.pop();
                                }
                                heading_stack.push((lvl, txt.clone()));
                                let breadcrumb = heading_stack.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" > ");
                                blocks.push(DocBlock::Heading { level: lvl, breadcrumb, text: txt });
                            } else {
                                blocks.push(DocBlock::Paragraph {
                                    text: txt,
                                    track_changes: std::mem::take(&mut p_changes),
                                });
                            }
                        }
                    }
                }
                b"tc" if in_tc => {
                    cur_row_cells.push((cur_cspan, cur_vmerge, tc_text.trim().to_string()));
                    cur_tc_col_offset += cur_cspan;
                    in_tc = false;
                }
                b"tr" if in_tr => {
                    raw_rows.push(std::mem::take(&mut cur_row_cells));
                    in_tr = false;
                }
                b"tbl" if in_tbl => {
                    in_tbl = false;
                    let mut tbl = normalize_docx_table(&col_widths, &raw_rows);
                    tbl.cell_changes = std::mem::take(&mut tc_cell_changes);
                    blocks.push(DocBlock::Table(tbl));
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(err) => bail!("DOCX XML parse error: {err}"),
            _ => {}
        }
        buf.clear();
    }
    Ok((blocks, hidden_run_count))
}

fn normalize_docx_table(col_widths: &[u32], raw_rows: &[Vec<(usize, Option<&'static str>, String)>]) -> TableIr {
    let rows = raw_rows.len();
    let cols = col_widths.len().max(
        raw_rows
            .iter()
            .map(|r| r.iter().map(|(cs, _, _)| *cs).sum::<usize>())
            .max()
            .unwrap_or(0),
    );
    let mut cells: Vec<CellIr> = Vec::new();
    let raw_rows: Vec<Vec<_>> = raw_rows.iter().map(|row| row.iter().map(|(span, merge, text)| (*span, *merge, cell_lines(text, cols))).collect()).collect();
    for (r, raw) in raw_rows.iter().enumerate() {
        let mut c = 0usize;
        for (cspan, vmerge, text) in raw {
            if *vmerge == Some("continue") {
                if let Some(prev) = cells.iter_mut().rev().find(|prev| prev.col == c && prev.row + prev.row_span == r) {
                    prev.row_span += 1;
                    if !text.is_empty() && !prev.text.is_empty() {
                        prev.text.push('\n');
                    }
                    prev.text.push_str(text);
                }
            } else {
                cells.push(CellIr { row: r, col: c, row_span: 1, col_span: *cspan, text: text.clone() });
            }
            c += *cspan;
        }
    }
    TableIr {
        rows,
        cols,
        col_widths: if col_widths.len() == cols { col_widths.to_vec() } else { vec![1; cols] },
        cells,
        unit_multiplier: 1,
        carried_scale_from_prev: false,
        headers: Vec::new(),
        cell_changes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn docx_skips_vanish_and_zero_pt_runs() {
        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>Visible Contract Header</w:t></w:r></w:p>
    <w:p><w:r><w:rPr><w:vanish/><w:sz w:val="0"/><w:color w:val="FFFFFF"/></w:rPr><w:t>COVERT_VANISH_TOKEN</w:t></w:r></w:p>
    <w:p><w:r><w:rPr><w:sz w:val="2"/></w:rPr><w:t>COVERT_1PT_TOKEN</w:t></w:r></w:p>
    <w:p><w:r><w:rPr><w:vanish w:val="0"/><w:sz w:val="22"/></w:rPr><w:ins w:id="1" w:author="ok"><w:t>Visible Inserted Clause</w:t></w:ins></w:r></w:p>
  </w:body>
</w:document>"#;
        let mut cur = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cur);
            zw.start_file("word/document.xml", SimpleFileOptions::default()).unwrap();
            zw.write_all(doc_xml.as_bytes()).unwrap();
            zw.finish().unwrap();
        }
        let ir = parse_docx(&cur.into_inner()).unwrap();
        assert!(ir.plain_text.contains("Visible Contract Header"));
        assert!(ir.plain_text.contains("Visible Inserted Clause"));
        assert!(!ir.plain_text.contains("COVERT_VANISH_TOKEN"));
        assert!(!ir.plain_text.contains("COVERT_1PT_TOKEN"));
    }

    /// "Johnson & Johnson, R&D" arrived as "Johnson  Johnson, RD", and the name of a company stood without a space before its street.
    #[test]
    fn signs_line_breaks_and_tabs_of_a_word_file_are_read() {
        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:pPr><w:tabs><w:tab w:val="left" w:pos="720"/></w:tabs></w:pPr><w:r><w:t>Johnson &amp; Johnson, R&amp;D &lt; 4 bar &#8364; 5</w:t></w:r></w:p>
<w:p><w:r><w:t>Oak Ltd.</w:t><w:br/><w:t>1 Dock Rd</w:t></w:r><w:r><w:t>Invoice no.</w:t><w:tab/><w:t>CI-1</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>a&amp;b</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>x &amp; y</w:t><w:br/></w:r></w:p>
<w:p><w:r><w:t>Name: Oak Ltd.</w:t><w:br/><w:t>City: Hull</w:t></w:r></w:p><w:p><w:r><w:t>Invoice No.:</w:t><w:br/><w:t>CI-1</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Buyer</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Smith &amp; Sons</w:t><w:br/><w:t>Hull</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
</w:body></w:document>"#;
        let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
        zw.start_file("word/document.xml", SimpleFileOptions::default()).unwrap();
        zw.write_all(doc_xml.as_bytes()).unwrap();
        let ir = parse_docx(&zw.finish().unwrap().into_inner()).unwrap();
        assert_eq!(ir.plain_text, "Johnson & Johnson, R&D < 4 bar € 5\nOak Ltd.\n\t1 Dock RdInvoice no.\tCI-1\n^a&b\nName: Oak Ltd.\n\tCity: Hull\nInvoice No.: CI-1\nBuyer | Smith & Sons Hull");
        assert_eq!(ir.hidden_run_count, 1);
    }
}
