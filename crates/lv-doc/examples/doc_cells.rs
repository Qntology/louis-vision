//! For every document: its text, and which texts stand next to each other in its structure (a cell and the one to its
//! right or below, a name and what follows its colon, a tag and its text), and the text of every page. Argument: a file with one path per line.
use lv_doc::docs::{parse_docs_file, sanitize_doc_ir, DocBlock};

fn main() -> anyhow::Result<()> {
    let list = std::env::args().nth(1).expect("a file with one path per line");
    for path in std::fs::read_to_string(list)?.lines() {
        let doc = match parse_docs_file(std::path::Path::new(path)) {
            Ok(ir) => sanitize_doc_ir(ir, Vec::new()).doc,
            Err(e) => {
                println!("{}", serde_json::json!({"path": path, "text": "", "error": e.to_string(), "pairs": []}));
                continue;
            }
        };
        let mut pairs: Vec<(String, String)> = Vec::new();
        for block in &doc.blocks {
            match block {
                DocBlock::Table(table) => {
                    for cell in &table.cells {
                        let next = [table.cell_at(cell.row, cell.col + cell.col_span), table.cell_at(cell.row + cell.row_span, cell.col)];
                        pairs.extend(next.into_iter().flatten().map(|other| (cell.text.clone(), other.text.clone())));
                    }
                }
                DocBlock::Paragraph { text, .. } | DocBlock::Heading { text, .. } => {
                    pairs.extend(text.lines().filter_map(|line| line.split_once([':', '：'])).map(|(name, rest)| (name.trim().into(), rest.trim().into())));
                    let mut parts = text.split('<').filter(|_| doc.format == "xml").filter_map(|part| part.split_once('>'));
                    pairs.extend(parts.by_ref().filter(|(_, inner)| !inner.trim().is_empty()).map(|(tag, inner)| (spaced(tag), inner.trim().into())));
                }
            }
        }
        let pairs: Vec<_> = pairs.into_iter().map(|(label, value)| serde_json::json!({"label": label, "value": value})).collect();
        let pages: Vec<String> = doc.pages().into_iter().map(text_of).collect();
        println!("{}", serde_json::json!({"path": path, "text": doc.plain_text, "pairs": pairs, "pages": pages}));
    }
    Ok(())
}

fn text_of(blocks: &[DocBlock]) -> String {
    let texts = blocks.iter().flat_map(|block| match block {
        DocBlock::Table(table) => table.to_plain_rows(),
        DocBlock::Paragraph { text, .. } | DocBlock::Heading { text, .. } => vec![text.clone()],
    });
    texts.collect::<Vec<_>>().join("\n")
}

/// `NetMassTonnes` -> `Net Mass Tonnes`
fn spaced(tag: &str) -> String {
    let mut out = String::new();
    for c in tag.split_whitespace().next().unwrap_or_default().chars() {
        if c.is_uppercase() && out.ends_with(|before: char| before.is_lowercase()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}
