//! Text and tables of a PDF, put together from where every letter stands on the page.
//!
//! A PDF knows neither words nor tables. `pdf-extract` finds the letters, but what belongs together is decided here:
//! * It takes the width of many letters for zero (0.12 misreads the form `first last width`, and browsers write all
//!   digits that way). Gaps measured from there tear every number apart: `USD 1 ,2 6 4`.
//! * A label and its value stand in the same line. Only the gap or the ruled line between them says where one ends.

use pdf_extract::{output_doc, ColorSpace, Document, MediaBox, OutputDev, OutputError, Path, PathOp, Transform};

use super::ir::{CellIr, DocBlock, TableIr};
use super::sheet_pdf::repair_hangul_false_kerning;

// All distances between letters are measured in the size of the letters, so that the size of the print does not matter.
/// A gap this wide separates cells and not words.
const CELL_GAP: f64 = 1.5;
/// A gap this wide separates words. After a letter of unknown width it has to be wider.
const WORD_GAP: f64 = 0.1;
const WORD_GAP_UNSURE: f64 = 0.45;
/// Letters whose base lines differ by less stand in the same line.
const SAME_LINE: f64 = 0.4;
/// The left edge of a column may move this much from line to line.
const EDGE_SLACK: f64 = 1.0;
/// Longer texts in the first column are running text in columns, not the names of a table.
const NAME_MAX_CHARS: usize = 40;
/// A drawn box that is not wider (or not higher) than this many points is a line.
const RULE_MAX_POINTS: f64 = 2.5;
/// Lines that should meet miss each other by less than this many points.
const RULE_SLACK: f64 = 2.0;

type Color<'a> = &'a [f64];

/// One letter, or a row of letters that belong together. `along` is the direction of writing.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    page: u32,
    /// Direction of writing in quarter turns; 0 is from left to right.
    turn: i32,
    base: f64,
    left: f64,
    right: f64,
    letter: f64,
    /// The width of the last letter is known.
    sure: bool,
    text: String,
}

/// A ruled line: across at `at` from `from` to `to`, or upright.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rule {
    page: u32,
    upright: bool,
    at: f64,
    from: f64,
    to: f64,
}

impl Rule {
    fn passes(&self, page: u32, upright: bool, at: f64) -> bool {
        self.page == page && self.upright == upright && self.from - RULE_SLACK <= at && at <= self.to + RULE_SLACK
    }
}

#[derive(Default)]
struct Sheet {
    page: u32,
    letters: Vec<Piece>,
    rules: Vec<Rule>,
}

impl Sheet {
    fn rule(&mut self, a: (f64, f64), b: (f64, f64)) {
        let (width, height) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
        if width.min(height) > RULE_MAX_POINTS || width.max(height) <= RULE_MAX_POINTS {
            return;
        }
        let upright = height > width;
        let (at, from, to) = if upright { ((a.0 + b.0) / 2.0, a.1.min(b.1), a.1.max(b.1)) } else { ((a.1 + b.1) / 2.0, a.0.min(b.0), a.0.max(b.0)) };
        self.rules.push(Rule { page: self.page, upright, at, from, to });
    }

    fn drawn(&mut self, ctm: &Transform, path: &Path, outline: bool) {
        let on_page = |x: f64, y: f64| (ctm.m11 * x + ctm.m21 * y + ctm.m31, ctm.m12 * x + ctm.m22 * y + ctm.m32);
        let mut last = (0.0, 0.0);
        for op in &path.ops {
            match *op {
                PathOp::Rect(x, y, w, h) => {
                    let corners = [on_page(x, y), on_page(x + w, y), on_page(x + w, y + h), on_page(x, y + h)];
                    if outline {
                        (0..4).for_each(|n| self.rule(corners[n], corners[(n + 1) % 4]));
                    } else {
                        self.rule(corners[0], corners[2]);
                    }
                }
                PathOp::MoveTo(x, y) => last = on_page(x, y),
                PathOp::LineTo(x, y) => {
                    let next = on_page(x, y);
                    if outline {
                        self.rule(last, next);
                    }
                    last = next;
                }
                PathOp::CurveTo(_, _, _, _, x, y) => last = on_page(x, y),
                PathOp::Close => {}
            }
        }
    }
}

/// How wide a letter is when the file does not say it.
fn usual_width(text: &str) -> f64 {
    let wide = |c: char| matches!(u32::from(c), 0x1100..=0x11ff | 0x2e80..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xff60);
    if text.chars().any(wide) { 1.0 } else { 0.55 }
}

impl OutputDev for Sheet {
    fn begin_page(&mut self, page: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        self.page = page;
        Ok(())
    }

    fn output_character(&mut self, at: &Transform, width: f64, spacing: f64, font_size: f64, text: &str) -> Result<(), OutputError> {
        let letter = ((at.m11 + at.m21) * (at.m12 + at.m22)).abs().sqrt() * font_size.abs();
        if !(letter > 0.0 && at.m31.is_finite() && at.m32.is_finite()) || text.is_empty() {
            return Ok(());
        }
        let turn = (at.m12.atan2(at.m11) / std::f64::consts::FRAC_PI_2).round() as i32;
        let (left, base) = match turn {
            0 => (at.m31, at.m32),
            1 => (at.m32, -at.m31),
            -1 => (-at.m32, at.m31),
            _ => (-at.m31, -at.m32),
        };
        let sure = width > 0.0;
        let right = left + letter * (if sure { width } else { usual_width(text) } + (spacing / font_size).max(0.0));
        self.letters.push(Piece { page: self.page, turn, base, left, right, letter, sure, text: text.to_string() });
        Ok(())
    }

    fn stroke(&mut self, ctm: &Transform, _: &ColorSpace, _: Color, path: &Path) -> Result<(), OutputError> {
        self.drawn(ctm, path, true);
        Ok(())
    }
    fn fill(&mut self, ctm: &Transform, _: &ColorSpace, _: Color, path: &Path) -> Result<(), OutputError> {
        self.drawn(ctm, path, false);
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

/// Letters to words and cells, in the order they were drawn. A ruled line between two letters separates them whatever the gap.
fn pieces(letters: Vec<Piece>, rules: &[Rule]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for next in letters {
        if let Some(last) = out.last_mut().filter(|last| (last.page, last.turn) == (next.page, next.turn) && (last.base - next.base).abs() < SAME_LINE * next.letter) {
            let gap = (next.left - last.right) / next.letter;
            let ruled = next.turn == 0 && rules.iter().any(|r| r.passes(next.page, true, next.base) && last.right - 0.3 * next.letter < r.at && r.at < next.left + 0.3 * next.letter && last.left < r.at);
            if (-1.5..CELL_GAP).contains(&gap) && !ruled {
                if gap > if last.sure { WORD_GAP } else { WORD_GAP_UNSURE } && !last.text.ends_with(' ') && !next.text.starts_with(' ') {
                    last.text.push(' ');
                }
                last.text.push_str(&next.text);
                (last.right, last.sure) = (last.right.max(next.right), next.sure);
                continue;
            }
        }
        out.push(next);
    }
    out.retain(|piece| !piece.text.trim().is_empty());
    out
}

fn clean(text: &str) -> String {
    repair_hangul_false_kerning(text.trim())
}

/// The next line of the same cell or paragraph. Only scripts that break a line anywhere, and hyphens, need no space.
fn join_line(text: &mut String, line: &str) {
    let wide = |c: Option<char>| c.is_some_and(|c| usual_width(c.encode_utf8(&mut [0; 4])) == 1.0);
    let torn = text.ends_with('-') || wide(text.chars().next_back()) || wide(line.chars().next()) && !text.ends_with(' ');
    text.truncate(text.trim_end().len());
    if !torn && !text.is_empty() {
        text.push(' ');
    }
    text.push_str(line);
}

/// The text as it was drawn, line by line, each with its page.
fn plain_lines(pieces: &[Piece]) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut last: Option<&Piece> = None;
    for piece in pieces {
        let same = last.is_some_and(|last| {
            let down = (last.base - piece.base).abs() / piece.letter;
            (last.page, last.turn) == (piece.page, piece.turn) && down <= 1.5 && !(piece.left < last.right && down > 0.5)
        });
        match out.last_mut().filter(|_| same) {
            Some((_, line)) => {
                line.push(' ');
                line.push_str(piece.text.trim());
            }
            None => out.push((piece.page, piece.text.trim().to_string())),
        }
        last = Some(piece);
    }
    out.into_iter().map(|(page, line)| (page, clean(&line))).collect()
}

/// The lines of the pages from top to bottom, each from left to right. It does not matter in which order they were drawn.
fn lines(mut pieces: Vec<Piece>) -> Vec<Vec<Piece>> {
    pieces.sort_by(|a, b| a.page.cmp(&b.page).then(a.turn.cmp(&b.turn)).then(b.base.total_cmp(&a.base)));
    let mut out: Vec<Vec<Piece>> = Vec::new();
    for piece in pieces {
        match out.last_mut().filter(|line| (line[0].page, line[0].turn) == (piece.page, piece.turn) && (line[0].base - piece.base).abs() < SAME_LINE * piece.letter) {
            Some(line) => line.push(piece),
            None => out.push(vec![piece]),
        }
    }
    out.iter_mut().for_each(|line| line.sort_by(|a, b| a.left.total_cmp(&b.left)));
    out
}

fn table(rows: usize, cols: usize, cells: Vec<CellIr>) -> DocBlock {
    DocBlock::Table(TableIr { rows, cols, col_widths: Vec::new(), cells, unit_multiplier: 1, carried_scale_from_prev: false, headers: Vec::new(), cell_changes: Vec::new() })
}

/// The box of ruled lines around a piece: left, bottom, right, top.
fn cell_around(piece: &Piece, rules: &[Rule]) -> Option<[f64; 4]> {
    if piece.turn != 0 {
        return None;
    }
    let (x, y) = (piece.left + 0.3 * piece.letter, piece.base + 0.3 * piece.letter);
    let nearest = |upright: bool, across: f64, at: f64, above: bool| {
        let reach = rules.iter().filter(|r| r.passes(piece.page, upright, across) && if above { r.at > at } else { r.at < at }).map(|r| r.at);
        if above { reach.min_by(f64::total_cmp) } else { reach.max_by(f64::total_cmp) }
    };
    Some([nearest(true, y, x, false)?, nearest(false, x, y, false)?, nearest(true, y, x, true)?, nearest(false, x, y, true)?])
}

/// Position of a border among the borders of the table; borders that differ by less than the slack are one.
fn borders(mut at: Vec<f64>) -> Vec<f64> {
    at.sort_by(f64::total_cmp);
    at.dedup_by(|b, a| *b - *a < 2.0 * RULE_SLACK);
    at
}

/// Takes the pieces that stand in ruled boxes out and returns the tables they make, with page and upper edge.
fn ruled_tables(pieces: &mut Vec<Piece>, rules: &[Rule]) -> Vec<(u32, f64, DocBlock)> {
    let close = |a: f64, b: f64| (a - b).abs() < 2.0 * RULE_SLACK;
    let mut cells: Vec<(u32, [f64; 4], Vec<Piece>)> = Vec::new();
    let mut outside = Vec::new();
    for piece in pieces.drain(..) {
        match cell_around(&piece, rules) {
            None => outside.push(piece),
            Some(bounds) => match cells.iter_mut().find(|(page, known, _)| *page == piece.page && known.iter().zip(&bounds).all(|(a, b)| close(*a, *b))) {
                Some((_, _, inside)) => inside.push(piece),
                None => cells.push((piece.page, bounds, vec![piece])),
            },
        }
    }
    // Boxes that share a border belong to the same table.
    let touch = |a: &[f64; 4], b: &[f64; 4]| {
        let overlap = |lo: usize| a[lo].max(b[lo]) + RULE_SLACK < a[lo + 2].min(b[lo + 2]);
        (close(a[2], b[0]) || close(b[2], a[0])) && overlap(1) || (close(a[1], b[3]) || close(b[1], a[3])) && overlap(0)
    };
    let mut out = Vec::new();
    while let Some(first) = cells.pop() {
        let mut group = vec![first];
        let mut at = 0;
        while at < group.len() {
            let mut n = 0;
            while n < cells.len() {
                if cells[n].0 == group[at].0 && touch(&cells[n].1, &group[at].1) {
                    group.push(cells.swap_remove(n));
                } else {
                    n += 1;
                }
            }
            at += 1;
        }
        if group.len() < 2 {
            outside.extend(group.into_iter().flat_map(|(_, _, inside)| inside));
            continue;
        }
        let page = group[0].0;
        let (lefts, tops) = (borders(group.iter().map(|c| c.1[0]).collect()), borders(group.iter().map(|c| -c.1[3]).collect()));
        let place = |edges: &[f64], from: f64, to: f64| {
            let first = edges.iter().position(|&e| close(e, from)).unwrap_or(0);
            (first, edges.iter().filter(|&&e| e > from + RULE_SLACK && e < to - RULE_SLACK).count() + 1)
        };
        let cells = group.into_iter().map(|(_, [left, bottom, right, top], inside)| {
            let ((row, row_span), (col, col_span)) = (place(&tops, -top, -bottom), place(&lefts, left, right));
            let mut text = String::new();
            for line in lines(inside) {
                join_line(&mut text, &line.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" "));
            }
            CellIr { row, col, row_span, col_span, text: clean(&text) }
        });
        let mut cells: Vec<CellIr> = cells.collect();
        cells.sort_by_key(|cell| (cell.row, cell.col));
        out.push((page, -tops[0], table(tops.len(), lefts.len(), cells)));
    }
    *pieces = outside;
    out
}

fn aligned(a: &[Piece], b: &[Piece]) -> bool {
    a.len() == b.len() && a[0].page == b[0].page && a.iter().zip(b).all(|(x, y)| (x.left - y.left).abs() <= EDGE_SLACK * x.letter.max(y.letter))
}

fn names(line: &[Piece]) -> bool {
    line.len() >= 2 && line[0].turn == 0 && line[0].text.trim().chars().count() <= NAME_MAX_CHARS
}

/// The table without ruled lines that starts at this line, as the number of its lines: texts that stand apart, line
/// after line at the same places. A line that only has its first cell belongs to it when the table goes on after it.
fn table_height(lines: &[Vec<Piece>]) -> usize {
    let first = &lines[0];
    if !names(first) {
        return 0;
    }
    let (mut height, mut rows) = (1, 1);
    for (n, line) in lines.iter().enumerate().skip(1) {
        if names(line) && aligned(first, line) {
            (height, rows) = (n + 1, rows + 1);
        } else if n > height || line.len() != 1 || !aligned(&first[..1], line) {
            break;
        }
    }
    if rows >= 2 { height } else { 0 }
}

/// The blocks of the pages from top to bottom, each with its page, or `None` when no table shows.
fn blocks_of(mut pieces: Vec<Piece>, rules: &[Rule]) -> Option<Vec<(u32, DocBlock)>> {
    let mut out = ruled_tables(&mut pieces, rules);
    let ruled = out.len();
    let lines = lines(pieces);
    let (mut loose, mut at) = (0, 0);
    while at < lines.len() {
        let height = table_height(&lines[at..]);
        let place = (lines[at][0].page, if lines[at][0].turn == 0 { lines[at][0].base } else { f64::NEG_INFINITY });
        if height == 0 {
            loose += usize::from(lines[at].len() > 1);
            let text = lines[at].iter().map(|cell| clean(&cell.text)).collect::<Vec<_>>().join(" ");
            out.push((place.0, place.1, DocBlock::Paragraph { text, track_changes: Vec::new() }));
            at += 1;
            continue;
        }
        let rows = &lines[at..at + height];
        let cells = rows.iter().enumerate().flat_map(|(row, line)| line.iter().enumerate().map(move |(col, cell)| CellIr { row, col, row_span: 1, col_span: 1, text: clean(&cell.text) }));
        out.push((place.0, place.1, table(height, rows[0].len(), cells.collect())));
        at += height;
    }
    // Many other lines in pieces: this is running text in columns, and line by line would mix the columns.
    let tables = out.iter().filter(|(_, _, block)| matches!(block, DocBlock::Table(_))).count();
    if tables == 0 || ruled == 0 && loose * 5 > lines.len() {
        return None;
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    Some(out.into_iter().map(|(page, _, block)| (page, block)).collect())
}

#[derive(Debug, Default)]
pub struct PdfText {
    pub pages: u32,
    /// Every line with its page, counted from 1.
    pub lines: Vec<(u32, String)>,
    /// All blocks of the file with their pages when it shows a table; the plain lines say everything otherwise.
    pub blocks: Option<Vec<(u32, DocBlock)>>,
}

/// Reads a PDF. A file that cannot be read has no lines.
pub fn read_pdf(bytes: &[u8]) -> PdfText {
    let mut sheet = Sheet::default();
    let read = Document::load_mem(bytes).ok().and_then(|mut doc| {
        if doc.is_encrypted() {
            doc.decrypt("").ok()?;
        }
        output_doc(&doc, &mut sheet).ok()?;
        u32::try_from(doc.get_pages().len()).ok()
    });
    let Some(pages) = read else { return PdfText::default() };
    let pieces = pieces(sheet.letters, &sheet.rules);
    let mut lines = plain_lines(&pieces);
    let blocks = blocks_of(pieces, &sheet.rules);
    if let Some(blocks) = blocks.as_ref().filter(|_| !sheet.rules.is_empty()) {
        // A cell of several lines was drawn as such; row by row the text reads as it is meant.
        lines = blocks
            .iter()
            .flat_map(|(page, block)| match block {
                DocBlock::Table(table) => table.to_plain_rows().iter().map(|row| (*page, row.replace(" | ", " "))).collect(),
                DocBlock::Paragraph { text, .. } | DocBlock::Heading { text, .. } => vec![(*page, text.clone())],
            })
            .collect();
    }
    PdfText { pages, lines, blocks }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: f64, left: f64, text: &str) -> Piece {
        Piece { page: 1, turn: 0, base, left, right: left + 5.0 * text.chars().count() as f64, letter: 10.0, sure: true, text: text.into() }
    }

    /// Letters as a browser places them: every one at its own place, digits without a width.
    fn typed(base: f64, left: f64, text: &str) -> Vec<Piece> {
        let mut x = left;
        text.chars()
            .map(|c| {
                let (from, digit) = (x, c.is_ascii_digit());
                x += 5.5;
                Piece { right: from + 5.5, sure: !digit, ..at(base, from, &c.to_string()) }
            })
            .collect()
    }

    fn show(blocks: &[(u32, DocBlock)]) -> Vec<String> {
        blocks
            .iter()
            .flat_map(|(_, block)| match block {
                DocBlock::Table(table) => table.to_plain_rows(),
                DocBlock::Paragraph { text, .. } | DocBlock::Heading { text, .. } => vec![format!("# {text}")],
            })
            .collect()
    }

    /// The lines of a table with these borders, as thin boxes in pieces from corner to corner.
    fn grid(xs: &[f64], ys: &[f64]) -> Vec<Rule> {
        let mut sheet = Sheet { page: 1, ..Sheet::default() };
        for y in ys {
            xs.windows(2).for_each(|x| sheet.rule((x[0], *y), (x[1], *y + 0.75)));
        }
        for x in xs {
            ys.windows(2).for_each(|y| sheet.rule((*x, y[0]), (*x + 0.75, y[1])));
        }
        sheet.rules
    }

    #[test]
    fn digits_of_unknown_width_stay_together() {
        let line = pieces(typed(700.0, 56.0, "USD 1,264,925.93"), &[]);
        assert_eq!(line.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["USD 1,264,925.93"]);
        // A real gap after a digit still separates, and a wide one makes another cell.
        let line = pieces([typed(700.0, 0.0, "2"), typed(700.0, 13.0, "of"), typed(700.0, 60.0, "9")].concat(), &[]);
        assert_eq!(line.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["2 of", "9"]);
    }

    #[test]
    fn a_form_becomes_a_table_in_whatever_order_it_was_drawn() {
        let form = vec![at(700.0, 56.0, "Payment certificate"), at(660.0, 250.0, "CT-26-031"), at(640.0, 252.0, "2026-05-04"), at(600.0, 250.0, "48,000"),
                        at(660.2, 56.0, "Contract no."), at(640.0, 56.0, "Issued"), at(620.0, 56.0, "Remark"), at(600.0, 56.0, "Amount"), at(560.0, 56.0, "Page 1 of 1")];
        let blocks = blocks_of(form, &[]).expect("a table");
        assert_eq!(show(&blocks), ["# Payment certificate", "Contract no. | CT-26-031", "Issued | 2026-05-04", "Remark", "Amount | 48,000", "# Page 1 of 1"]);
    }

    #[test]
    fn a_table_with_other_columns_is_another_table() {
        let blocks = blocks_of(vec![at(90.0, 56.0, "No."), at(90.0, 250.0, "7"), at(80.0, 56.0, "Date"), at(80.0, 250.0, "May"),
                                    at(70.0, 56.0, "Creditor"), at(70.0, 276.0, "Claim"), at(60.0, 56.0, "Oak Ltd."), at(60.0, 276.0, "900")], &[]).unwrap();
        assert_eq!(blocks.iter().filter(|(_, b)| matches!(b, DocBlock::Table(t) if t.rows == 2 && t.cols == 2)).count(), 2);
    }

    #[test]
    fn running_text_in_two_columns_is_left_alone() {
        let long = "a line of running text that goes on over the whole column of the page";
        let prose: Vec<Piece> = (0..8).flat_map(|n| [at(700.0 - 12.0 * n as f64, 56.0, long), at(700.0 - 12.0 * n as f64, 420.0, long)]).collect();
        assert!(blocks_of(prose, &[]).is_none());
        assert!(blocks_of(vec![at(90.0, 56.0, "One line"), at(80.0, 56.0, "and another")], &[]).is_none());
        assert!(read_pdf(b"not a pdf").lines.is_empty());
    }

    #[test]
    fn ruled_lines_make_the_cells_and_a_cell_may_have_several_lines() {
        let rules = grid(&[50.0, 120.0, 200.0, 300.0], &[600.0, 640.0, 680.0]);
        let drawn = [typed(700.0, 50.0, "Order"), typed(660.0, 55.0, "Purchase"), typed(648.0, 55.0, "order no."), typed(660.0, 125.0, "PO-26-"), typed(648.0, 125.0, "9178"),
                     typed(660.0, 205.0, "과제책"), typed(648.0, 205.0, "임자"), typed(620.0, 55.0, "Total"), typed(620.0, 87.0, "due"), typed(620.0, 122.0, "48"), typed(580.0, 50.0, "End")].concat();
        let blocks = blocks_of(pieces(drawn, &rules), &rules).expect("a table");
        assert_eq!(show(&blocks), ["# Order", "Purchase order no. | PO-26-9178 | 과제책임자", "Total due | 48", "# End"]);
    }

    #[test]
    fn a_wide_cell_spans_its_columns() {
        let mut rules = grid(&[50.0, 120.0, 200.0], &[600.0, 620.0, 640.0]);
        rules.retain(|r| !(r.upright && (r.at - 120.4).abs() < 1.0 && r.from > 610.0));  // no border between the upper cells
        let blocks = blocks_of(pieces([typed(625.0, 55.0, "Certificate"), typed(605.0, 55.0, "No."), typed(605.0, 125.0, "7")].concat(), &rules), &rules).unwrap();
        let (_, DocBlock::Table(table)) = &blocks[0] else { panic!("{blocks:?}") };
        assert_eq!((table.rows, table.cols, table.cells[0].col_span, table.cells[1].col_span), (2, 2, 2, 1));
    }
}
