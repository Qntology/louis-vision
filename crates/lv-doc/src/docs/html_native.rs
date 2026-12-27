//! Offline HTML / disguised `.xls` / MHTML AST parser (`feature = "html-pug"`):
//! `HtmlStructuralLayout` (`List` vs `Detail`), `HtmlSelectState`, strike isolation (`TrackChange::Struck`),
//! superscript/subscript normalization (`10^3`, `CO_2`), and MHTML `cid:`/`data:` extraction.

use anyhow::Result;
use scraper::{Html, Node, Selector};
use serde::{Deserialize, Serialize};

use super::ir::{
    CellIr, CellTrackChange, DocBlock, DocIr, EmbeddedMedia, TableIr, TrackChange,
    VisionFallbackNeed,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HtmlStructuralLayout {
    List,
    Detail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HtmlSelectState {
    pub name: String,
    pub selected: Vec<String>,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HtmlListCensus {
    pub layout: HtmlStructuralLayout,
    pub table_count: usize,
    pub max_rows: usize,
    pub max_cols: usize,
    pub selects: Vec<HtmlSelectState>,
}

/// Sniffs whether raw bytes are actually HTML or MHTML disguised under another extension (e.g. legacy ERP `.xls`).
pub fn is_disguised_html_or_mhtml(bytes: &[u8]) -> bool {
    let head = std::str::from_utf8(&bytes[..bytes.len().min(2048)])
        .unwrap_or("")
        .trim_start()
        .to_ascii_lowercase();
    head.starts_with("<!doctype")
        || head.starts_with("<html")
        || head.starts_with("<table")
        || head.starts_with("<?xml")
        || (head.contains("mime-version:") && head.contains("multipart/related"))
        || head.contains("<html")
}

/// Counts structural list-vs-detail cues across parsed tables and extracts selected `<select>` states.
pub fn list_census(html: &str) -> HtmlListCensus {
    let doc = Html::parse_document(html);
    let sel_table = Selector::parse("table").expect("valid selector");
    let sel_tr = Selector::parse("tr").expect("valid selector");
    let sel_cell = Selector::parse("th, td").expect("valid selector");
    let sel_select = Selector::parse("select").expect("valid selector");
    let sel_opt = Selector::parse("option").expect("valid selector");

    let mut table_count = 0usize;
    let mut max_rows = 0usize;
    let mut max_cols = 0usize;
    for tbl in doc.select(&sel_table) {
        table_count += 1;
        let rows: Vec<_> = tbl.select(&sel_tr).collect();
        max_rows = max_rows.max(rows.len());
        for tr in rows {
            max_cols = max_cols.max(tr.select(&sel_cell).count());
        }
    }

    let mut selects = Vec::new();
    for sel in doc.select(&sel_select) {
        let name = sel.value().attr("name").or_else(|| sel.value().attr("id")).unwrap_or("select").to_string();
        let mut selected = Vec::new();
        let mut options = Vec::new();
        for opt in sel.select(&sel_opt) {
            let txt = opt.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
            let val = opt.value().attr("value").unwrap_or(&txt).to_string();
            let label = if txt.is_empty() { val.clone() } else { txt };
            options.push(label.clone());
            if opt.value().attrs().any(|(k, _)| k.eq_ignore_ascii_case("selected")) {
                selected.push(if val.is_empty() { label } else { val });
            }
        }
        if selected.is_empty() {
            if let Some(first) = options.first() {
                selected.push(first.clone());
            }
        }
        selects.push(HtmlSelectState { name, selected, options });
    }

    let layout = if max_rows >= 2 && max_cols >= 3 {
        HtmlStructuralLayout::List
    } else {
        HtmlStructuralLayout::Detail
    };

    HtmlListCensus {
        layout,
        table_count,
        max_rows,
        max_cols,
        selects,
    }
}

fn is_hidden_html_element(el: &scraper::node::Element) -> bool {
    if el.attr("hidden").is_some()
        || el
            .attr("aria-hidden")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
    {
        return true;
    }
    if let Some(style) = el.attr("style") {
        let compact: String = style
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if compact.contains("display:none")
            || compact.contains("visibility:hidden")
            || compact.contains("opacity:0;")
            || compact.ends_with("opacity:0")
            || compact.contains("font-size:0")
            || compact.contains("font-size:1px")
            || compact.contains("font-size:1pt")
        {
            return true;
        }
    }
    false
}

fn has_non_ws_text(node: ego_tree::NodeRef<'_, Node>) -> bool {
    match node.value() {
        Node::Text(t) => t.chars().any(|c| !c.is_whitespace()),
        _ => node.children().any(has_non_ws_text),
    }
}

fn collect_inline_text(
    node: ego_tree::NodeRef<'_, Node>,
    out: &mut String,
    struck: &mut Vec<TrackChange>,
    in_strike: bool,
    hidden_runs: &mut usize,
) {
    match node.value() {
        Node::Text(t) => {
            let clean = t.split_whitespace().collect::<Vec<_>>().join(" ");
            if clean.is_empty() {
                return;
            }
            if in_strike {
                struck.push(TrackChange::Struck(clean));
            } else {
                if !out.is_empty() && !out.ends_with([' ', '\n', '^', '_']) {
                    out.push(' ');
                }
                out.push_str(&clean);
            }
        }
        Node::Element(el) => {
            let tag = el.name().to_ascii_lowercase();
            if matches!(tag.as_str(), "script" | "style" | "noscript" | "svg") {
                return;
            }
            if is_hidden_html_element(el) {
                if has_non_ws_text(node) {
                    *hidden_runs += 1;
                }
                return;
            }
            if tag == "br" {
                out.push(' ');
                return;
            }
            if tag == "sup" {
                let mut inner = String::new();
                for ch in node.children() {
                    collect_inline_text(ch, &mut inner, struck, in_strike, hidden_runs);
                }
                let t = inner.trim();
                if !t.is_empty() {
                    out.push('^');
                    out.push_str(t);
                }
                return;
            }
            if tag == "sub" {
                let mut inner = String::new();
                for ch in node.children() {
                    collect_inline_text(ch, &mut inner, struck, in_strike, hidden_runs);
                }
                let t = inner.trim();
                if !t.is_empty() {
                    out.push('_');
                    out.push_str(t);
                }
                return;
            }
            let next_strike = in_strike || matches!(tag.as_str(), "s" | "del" | "strike");
            for ch in node.children() {
                collect_inline_text(ch, out, struck, next_strike, hidden_runs);
            }
        }
        _ => {
            for ch in node.children() {
                collect_inline_text(ch, out, struck, in_strike, hidden_runs);
            }
        }
    }
}

/// Extracts primary HTML document and embedded MIME binary parts (`cid:`, images) from MHTML bytes.
fn find(bytes: &[u8], what: &[u8], from: usize) -> Option<usize> {
    bytes.get(from..)?.windows(what.len()).position(|w| w == what).map(|at| at + from)
}

/// Undoes `Content-Transfer-Encoding: quoted-printable`: `=EC` is a byte, `=` at the end of a line is no line end.
fn from_quoted_printable(body: &[u8]) -> Vec<u8> {
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let (mut out, mut at) = (Vec::with_capacity(body.len()), 0);
    while at < body.len() {
        if body[at] == b'=' {
            if let [high, low, ..] = body[at + 1..] {
                if let (Some(high), Some(low)) = (digit(high), digit(low)) {
                    out.push(high << 4 | low);
                    at += 3;
                    continue;
                }
            }
            let end = body[at + 1..].iter().position(|b| !matches!(b, b' ' | b'\t' | b'\r')).map_or(body.len(), |n| at + 1 + n);
            if end == body.len() || body[end] == b'\n' {
                at = end + 1;
                continue;
            }
        }
        out.push(body[at]);
        at += 1;
    }
    out
}

/// The body of a part as it was before it was packed. Only what the header of the part says is undone: `?id=20` in a plain part stays.
fn unpacked(header: &str, body: &[u8]) -> Vec<u8> {
    use base64::Engine;
    let packed = header.lines().find_map(|line| line.strip_prefix("content-transfer-encoding:")).map(str::trim).unwrap_or_default();
    match packed {
        "quoted-printable" => from_quoted_printable(body),
        "base64" => {
            let letters: Vec<u8> = body.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
            base64::engine::general_purpose::STANDARD.decode(letters).unwrap_or_else(|_| body.to_vec())
        }
        _ => body.to_vec(),
    }
}

fn unwrap_mhtml(bytes: &[u8]) -> (String, Vec<EmbeddedMedia>) {
    let whole = || String::from_utf8_lossy(bytes).into_owned();
    let raw = String::from_utf8_lossy(bytes);
    let lower = raw.to_ascii_lowercase();
    if !lower.contains("mime-version:") && !lower.contains("multipart/related") {
        return (whole(), Vec::new());
    }
    let boundary = raw.lines().find_map(|line| {
        let rest = line[line.to_ascii_lowercase().find("boundary=")? + "boundary=".len()..].trim();
        let name = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next(),
            None => rest.split(';').next(),
        }?.trim();
        (!name.is_empty()).then(|| name.to_string())
    });
    let Some(boundary) = boundary else { return (whole(), Vec::new()) };
    let marker = format!("--{boundary}").into_bytes();
    let mut html_body: Option<Vec<u8>> = None;
    let mut media = Vec::new();
    // what stands before the first marker is the header of the file, not a part
    let mut start = find(bytes, &marker, 0);
    while let Some(here) = start {
        let from = here + marker.len();
        start = find(bytes, &marker, from);
        let part = &bytes[from..start.unwrap_or(bytes.len())];
        if part.starts_with(b"--") {
            break;
        }
        let part = &part[part.iter().position(|b| !matches!(b, b'\r' | b'\n')).unwrap_or(part.len())..];
        let end = [(&b"\r\n\r\n"[..], 4), (&b"\n\n"[..], 2)].iter().filter_map(|(gap, n)| find(part, gap, 0).map(|at| (at, *n))).min();
        let Some((end, gap)) = end else { continue };
        // a long header goes on in the next line, which begins with a blank
        let header = String::from_utf8_lossy(&part[..end]).replace("\r\n", "\n").replace("\n ", " ").replace("\n\t", " ");
        let (low, body) = (header.to_ascii_lowercase(), &part[end + gap..]);
        if low.contains("text/html") && html_body.is_none() {
            html_body = Some(unpacked(&low, body));
        } else if low.contains("image/") {
            let cid = header
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("content-id:"))
                .and_then(|l| l.split(':').nth(1))
                .map(|s| s.trim().trim_matches(['<', '>']).to_string())
                .unwrap_or_else(|| format!("part_{}", media.len()));
            media.push(EmbeddedMedia { path: format!("cid:{cid}"), bytes_len: body.len() });
        }
    }
    (html_body.map_or_else(whole, |body| String::from_utf8_lossy(&body).into_owned()), media)
}

/// Tags that stand in a line of text and do not begin a new one
const IN_A_LINE: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "big", "br", "button", "cite", "code", "data", "del", "dfn", "em", "font", "i", "img", "ins", "kbd", "label", "mark", "output", "q", "s", "samp",
    "small", "span", "strike", "strong", "sub", "sup", "time", "tt", "u", "var", "wbr",
];
/// No text of the page: said elsewhere (the choices of a `select` are blocks of their own) or not at all
const NO_TEXT: &[&str] = &["script", "style", "noscript", "template", "svg", "head", "select", "option", "datalist", "iframe", "object"];

/// The blocks of a page in the order in which they are read. Text belongs to somebody wherever it stands: in a `div`, a list, between two boxes.
/// Only headings, paragraphs and tables were read before, and a record laid out with `dl` or `div` was gone without a word.
#[derive(Default)]
struct Flow {
    blocks: Vec<DocBlock>,
    lines: Vec<String>,
    text: String,
    changes: Vec<TrackChange>,
    hidden_runs: usize,
}

impl Flow {
    /// What has been said since the last block becomes one.
    fn close(&mut self, heading: Option<u8>) {
        let (text, changes) = (std::mem::take(&mut self.text).trim().to_string(), std::mem::take(&mut self.changes));
        if text.is_empty() && changes.is_empty() {
            return;
        }
        if !text.is_empty() {
            self.lines.push(text.clone());
        }
        self.blocks.push(match heading {
            Some(level) => DocBlock::Heading { level, breadcrumb: text.clone(), text },
            None => DocBlock::Paragraph { text, track_changes: changes },
        });
    }

    fn table(&mut self, rows: Vec<Vec<(usize, usize, ego_tree::NodeRef<'_, Node>)>>) {
        let (mut cells, mut cols, mut cell_changes) = (Vec::new(), 0usize, Vec::new());
        let count = rows.len();
        for (row, of_row) in rows.into_iter().enumerate() {
            let mut col = 0usize;
            for (col_span, row_span, cell) in of_row {
                let (mut text, mut struck) = (String::new(), Vec::new());
                collect_inline_text(cell, &mut text, &mut struck, false, &mut self.hidden_runs);
                cell_changes.extend(struck.into_iter().map(|change| CellTrackChange { row, col, change }));
                cells.push(CellIr { row, col, row_span, col_span, text: text.trim().to_string() });
                col += col_span;
            }
            cols = cols.max(col);
        }
        if count > 0 && cols > 0 {
            let table = TableIr { rows: count, cols, col_widths: vec![1; cols], cells, unit_multiplier: 1, carried_scale_from_prev: false, headers: Vec::new(), cell_changes };
            self.lines.extend(table.to_plain_rows().into_iter().filter(|l| !l.trim().is_empty()));
            self.blocks.push(DocBlock::Table(table));
        }
    }

    fn read(&mut self, root: ego_tree::NodeRef<'_, Node>) {
        enum Step<'a> {
            Read(ego_tree::NodeRef<'a, Node>),
            Close(Option<u8>),
        }
        let in_a_line = |n: &ego_tree::NodeRef<'_, Node>| n.descendants().all(|d| d.value().as_element().is_none_or(|e| IN_A_LINE.contains(&e.name())));
        let mut open = vec![Step::Close(None), Step::Read(root)];
        while let Some(step) = open.pop() {
            let node = match step {
                Step::Close(heading) => { self.close(heading); continue }
                Step::Read(node) => node,
            };
            let Some(e) = node.value().as_element() else {
                collect_inline_text(node, &mut self.text, &mut self.changes, false, &mut self.hidden_runs);
                continue;
            };
            let name = e.name();
            if NO_TEXT.contains(&name) {
                continue;
            }
            if is_hidden_html_element(e) {
                self.hidden_runs += usize::from(has_non_ws_text(node));
                continue;
            }
            if IN_A_LINE.contains(&name) && in_a_line(&node) {
                collect_inline_text(node, &mut self.text, &mut self.changes, false, &mut self.hidden_runs);
                continue;
            }
            self.close(None);
            match name {
                "table" => {
                    let span = |cell: &scraper::ElementRef<'_>, what: &str| cell.value().attr(what).and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
                    let (Some(table), Ok(tr), Ok(td)) = (scraper::ElementRef::wrap(node), Selector::parse("tr"), Selector::parse("th, td")) else { continue };
                    self.table(table.select(&tr).map(|row| row.select(&td).map(|cell| (span(&cell, "colspan"), span(&cell, "rowspan"), *cell)).collect()).collect());
                    // a table inside a table is said once more for itself, as before
                    let inner: Vec<_> = node.descendants().skip(1).filter(|d| d.value().as_element().is_some_and(|e| e.name() == "table")).filter(|d| d.ancestors().find(|a| a.value().as_element().is_some_and(|e| e.name() == "table")).is_some_and(|a| a.id() == node.id())).collect();
                    open.extend(inner.into_iter().rev().map(Step::Read));
                }
                // labels and their values are a table of two columns; a label with several values has a row for each
                "dl" if !node.descendants().skip(1).any(|d| d.value().as_element().is_some_and(|e| matches!(e.name(), "dl" | "table" | "ul" | "ol"))) => {
                    let (mut rows, mut label) = (Vec::new(), None);
                    for item in node.descendants().skip(1) {
                        match item.value().as_element().map(|e| e.name()) {
                            Some("dt") => { rows.extend(label.replace(item).map(|alone| vec![(1, 1, alone)])); }
                            Some("dd") => match label.take() {
                                Some(label) => rows.push(vec![(1, 1, label), (1, 1, item)]),
                                None => rows.push(vec![(1, 1, item)]),
                            },
                            _ => {}
                        }
                    }
                    rows.extend(label.map(|alone| vec![(1, 1, alone)]));
                    self.table(rows);
                }
                _ => {
                    let heading = name.strip_prefix('h').and_then(|level| level.parse::<u8>().ok()).filter(|level| (1..=6).contains(level));
                    open.push(Step::Close(heading));
                    open.extend(node.children().rev().map(Step::Read));
                }
            }
        }
    }
}

pub fn parse_html_or_mhtml(bytes: &[u8], format_label: &str) -> Result<DocIr> {
    let (html_str, mut media) = unwrap_mhtml(bytes);
    let census = list_census(&html_str);
    let doc = Html::parse_document(&html_str);

    let sel_img = Selector::parse("img").expect("valid selector");
    for img in doc.select(&sel_img) {
        if let Some(src) = img.value().attr("src") {
            if src.starts_with("cid:") || src.starts_with("data:") {
                if !media.iter().any(|m| m.path == src) {
                    media.push(EmbeddedMedia {
                        path: src.chars().take(64).collect(),
                        bytes_len: src.len(),
                    });
                }
            }
        }
    }

    let mut blocks = Vec::new();
    let mut plain_lines = Vec::new();

    for sel_state in &census.selects {
        if !sel_state.selected.is_empty() {
            let line = format!("{}={}", sel_state.name, sel_state.selected.join(","));
            plain_lines.push(line.clone());
            blocks.push(DocBlock::Paragraph {
                text: line,
                track_changes: Vec::new(),
            });
        }
    }

    // D-06 & D-08: blocks strictly in document order (so unit headers precede their table), strikes kept for each cell `(row, col)`.
    let mut flow = Flow { blocks, lines: plain_lines, ..Default::default() };
    let sel_body = Selector::parse("body").expect("valid selector");
    if let Some(body) = doc.select(&sel_body).next() {
        flow.read(*body);
    }
    let Flow { blocks, lines: plain_lines, hidden_runs, .. } = flow;

    let visible_chars: usize = plain_lines
        .iter()
        .map(|l| l.chars().filter(|c| !c.is_whitespace()).count())
        .sum();
    let fallback = match (visible_chars < 16, media.is_empty()) {
        (true, _) => VisionFallbackNeed::FullPage,
        (false, false) => VisionFallbackNeed::EmbeddedOnly,
        (false, true) => VisionFallbackNeed::None,
    };
    let mut ir = DocIr::new(format_label, fallback);
    ir.blocks = blocks;
    ir.media = media;
    ir.plain_text = plain_lines.join("\n");
    ir.hidden_run_count = hidden_runs;
    Ok(ir.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_disguised_xls_and_extracts_selected_state_and_strike() {
        let html = br#"<!DOCTYPE html><html><body>
            <select name="state"><option value="hold" selected>hold</option><option value="ok">ok</option></select>
            <p><s>old 18,000</s> new 12,000 CO<sub>2</sub> 10<sup>3</sup></p>
            <table><tr><th>Item</th><th>Qty</th><th>Amt</th></tr><tr><td>A</td><td>10</td><td>120,000</td></tr><tr><td>B</td><td>20</td><td>240,000</td></tr></table>
        </body></html>"#;
        assert!(is_disguised_html_or_mhtml(html));
        let census = list_census(std::str::from_utf8(html).unwrap());
        assert_eq!(census.layout, HtmlStructuralLayout::List);
        assert_eq!(census.selects[0].selected, vec!["hold"]);
        let ir = parse_html_or_mhtml(html, "html-xls").unwrap();
        assert_eq!(ir.tables.len(), 1);
        assert!(ir.plain_text.contains("CO_2"));
        assert!(ir.plain_text.contains("10^3"));
        assert!(ir.track_changes.contains(&TrackChange::Struck("old 18,000".into())));
    }

    #[test]
    fn html_drops_display_none_and_zero_font_and_counts_hidden_runs() {
        let html = br#"<!DOCTYPE html><html><body>
            <p>Normal visible text 1234567890123456 <span style="display: none">HIDDEN_CSS_TOKEN</span> <span style="font-size: 0pt">ZERO_FONT_TOKEN</span></p>
        </body></html>"#;
        let ir = parse_html_or_mhtml(html, "html").unwrap();
        assert_eq!(ir.hidden_run_count, 2);
        assert!(!ir.plain_text.contains("HIDDEN_CSS_TOKEN"));
        assert!(!ir.plain_text.contains("ZERO_FONT_TOKEN"));
    }

    #[test]
    fn text_is_read_wherever_it_stands() {
        let html = "<html><head><title>no</title></head><body><h1>Order</h1>Loose words <b>in bold</b><dl><dt>Order number</dt><dd>20260617-300284</dd><dt>Total</dt><dd>$33.41</dd><dd>paid</dd></dl>\
            <div><div>Carrier <span>Pinewood Express</span></div><ul><li>Oak stool</li><li><a href='/x'><div>Ash bench</div></a></li></ul></div><h5>Memo</h5><script>x()</script><p>Leave at the door</p>\
            <table><tr><td>A<table><tr><td>inner</td></tr></table></td><td>B</td></tr></table></body></html>";
        let ir = parse_html_or_mhtml(html.as_bytes(), "html").unwrap();
        for text in ["Loose words in bold", "20260617-300284", "$33.41", "paid", "Carrier Pinewood Express", "Oak stool", "Ash bench", "Leave at the door", "inner"] {
            assert!(ir.plain_text.contains(text), "{text} is missing in {}", ir.plain_text);
        }
        assert!(!ir.plain_text.contains("x()") && !ir.plain_text.lines().any(|l| l == "no"));
        let DocBlock::Table(pairs) = &ir.blocks[2] else { panic!("{:?}", ir.blocks) };
        assert_eq!(pairs.cells.iter().map(|c| (c.row, c.col, c.text.as_str())).collect::<Vec<_>>(), [(0, 0, "Order number"), (0, 1, "20260617-300284"), (1, 0, "Total"), (1, 1, "$33.41"), (2, 0, "paid")]);
        assert!(ir.blocks.iter().any(|b| matches!(b, DocBlock::Heading { level: 5, text, .. } if text == "Memo")));
        let deep = format!("<body>{}words{}</body>", "<div>".repeat(3_000), "</div>".repeat(3_000));
        assert!(parse_html_or_mhtml(deep.as_bytes(), "html").unwrap().plain_text.contains("words"));
    }

    #[test]
    fn a_page_saved_by_a_browser_is_unpacked_as_its_header_says() {
        let file = |packed: &str, body: &str| format!("From: <Saved by Blink>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related;\r\n\ttype=\"text/html\";\r\n\tboundary=\"----Multi--x\"\r\n\r\n\r\n------Multi--x\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: {packed}\r\nContent-Location: https://a.test/\r\n\r\n{body}\r\n------Multi--x\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\nContent-ID: <a1>\r\n\r\nAAAA\r\n------Multi--x--\r\n");
        let quoted = "<html><body><table><tr><td colspan=3D\"2\">=EC=A3=BC=EB=AC=B8 a lo=\r\nng line</td></tr></table></body></html>";
        let ir = parse_html_or_mhtml(file("quoted-printable", quoted).as_bytes(), "mhtml").unwrap();
        assert_eq!((ir.plain_text.contains("주문 a long line"), ir.tables[0].cells[0].col_span, ir.media.len()), (true, 2, 1), "{}", ir.plain_text);
        use base64::Engine;
        let packed = base64::engine::general_purpose::STANDARD.encode("<body><p>주문 20260617</p></body>");
        assert!(parse_html_or_mhtml(file("base64", &packed).as_bytes(), "mhtml").unwrap().plain_text.contains("주문 20260617"));
        let plain = parse_html_or_mhtml(file("7bit", "<body><p>see ?id=20 and x=3D</p></body>").as_bytes(), "mhtml").unwrap();
        assert!(plain.plain_text.contains("?id=20 and x=3D"), "{}", plain.plain_text);
    }
}
