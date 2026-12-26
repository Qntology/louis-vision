//! Labels the lexicon does not know, read by their meaning.
//!
//! [`crate::fields`] finds a field only when somebody wrote its label down. Here the labels that are left over are
//! compared with the words of all fields of this kind of document, and the document is assigned as a whole
//! (`premium_discount_sds::place`): `Qty delivered` becomes the received quantity because `Qty billed` has a better
//! place. What the lexicon found stays, and a value has to look like the field it goes to. A value that can only be one
//! field, and is the only one that can, needs no meaning at all: the one month of an expenditure statement.
//!
//! The model stays outside. The caller turns [`OpenLabels::texts`] into vectors and hands them to [`OpenLabels::settle`],
//! so this crate needs neither weights nor a device. Without vectors the look of the values alone decides.

use std::collections::BTreeMap;

use premium_discount_sds::place::{open_rivals, place_by_scores, place_scores};

use crate::fields::{self, BOOLS, DATES, MONEY, NUMBER, RANGES};

/// A label longer than this is a sentence (characters).
const LABEL_MAX: usize = 60;
/// A text longer than this is no number, code or date (characters).
const SHORT: usize = 40;

/// The labels of one document that no lexicon word matches, and the fields of its kind that are still empty.
pub struct OpenLabels {
    pub kind: &'static str,
    fields: Vec<(&'static str, Vec<&'static str>)>,
    /// Label, its first value, and the field the lexicon gave it.
    labels: Vec<(String, String, Option<&'static str>)>,
    multiplier: f64,
}

/// `None` when the kind is not known, when no label is left over or when no field is empty.
pub fn open_labels(text: &str) -> Option<OpenLabels> {
    let (kind, _) = fields::document_kind(text)?;
    let fields = fields::words_of(kind);
    let mut labels: Vec<(String, String, Option<&'static str>)> = Vec::new();
    for (label, value) in fields::labeled_pairs(kind, text) {
        let known = fields::field_for(kind, &label);
        let new = |other: &(String, String, Option<&'static str>)| fields::norm_label(&other.0) != fields::norm_label(&label) && (known.is_none() || other.2 != known);
        if !value.is_empty() && !fields::norm_label(&label).is_empty() && label.chars().count() <= LABEL_MAX && labels.iter().all(new) {
            labels.push((label, value, known));
        }
    }
    let open = labels.iter().any(|(_, _, known)| known.is_none()) && fields.iter().any(|(field, _)| !labels.iter().any(|l| l.2 == Some(*field)));
    open.then(|| OpenLabels { kind, fields, labels, multiplier: fields::unit_multiplier(text) })
}

impl OpenLabels {
    /// Everything that needs a vector: the labels first, then the words of the fields.
    pub fn texts(&self) -> Vec<String> {
        let labels = self.labels.iter().map(|(label, _, _)| readable(label));
        labels.chain(self.fields.iter().flat_map(|(_, words)| words.iter().map(|word| word.to_string()))).collect()
    }

    /// The fields the left over labels name, with normalised values. `vectors` are unit vectors in the order of
    /// [`Self::texts`], or empty when there is no model.
    pub fn settle(&self, vectors: &[Vec<f32>]) -> BTreeMap<String, String> {
        let mut taken: Vec<Option<usize>> = self.fields.iter().map(|(field, _)| self.labels.iter().position(|l| l.2 == Some(*field))).collect();
        let known = taken.clone();
        for (place, found) in taken.iter_mut().zip(self.by_meaning(vectors)) {
            *place = place.or(found);
        }
        self.by_look(&mut taken);
        let new = taken.iter().zip(&known).enumerate().filter(|(_, (_, known))| known.is_none());
        new.filter_map(|(f, (label, _))| label.map(|l| (self.fields[f].0.to_string(), fields::normalize_value(self.fields[f].0, &self.labels[l].1, self.multiplier)))).collect()
    }

    /// One empty field and one free label that can only be each other.
    fn by_look(&self, taken: &mut [Option<usize>]) {
        let free = |taken: &[Option<usize>], label: usize| self.labels[label].2.is_none() && !taken.contains(&Some(label));
        let open: Vec<usize> = (0..self.fields.len()).filter(|&f| taken[f].is_none()).collect();
        for &f in &open {
            let mine: Vec<usize> = (0..self.labels.len()).filter(|&l| free(taken, l) && fits(self.fields[f].0, &self.labels[l].1)).collect();
            if let [label] = mine[..] {
                if open.iter().filter(|&&other| fits(self.fields[other].0, &self.labels[label].1)).count() == 1 {
                    taken[f] = Some(label);
                }
            }
        }
    }

    /// For every field the left over label that names it, assigned for the whole document at once.
    fn by_meaning(&self, vectors: &[Vec<f32>]) -> Vec<Option<usize>> {
        let words = vectors.get(self.labels.len()..).unwrap_or(&[]);
        if words.len() != self.fields.iter().map(|(_, words)| words.len()).sum::<usize>() {
            return vec![None; self.fields.len()];
        }
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        let mut at = 0;
        let mut own = Vec::new();
        let mut allowed = Vec::new();
        for (field, terms) in &self.fields {
            let mine = &words[at..at + terms.len()];
            at += terms.len();
            let filled = self.labels.iter().any(|l| l.2 == Some(*field));
            own.push(vectors[..self.labels.len()].iter().map(|label| mine.iter().map(|word| near(label, word)).fold(0.0, f32::max)).collect::<Vec<f32>>());
            allowed.push(self.labels.iter().map(|(_, value, known)| known.is_none() && !filled && fits(field, value)).collect::<Vec<bool>>());
        }
        let scores = place_scores(&own, &vec![vec![0.0; self.labels.len()]; own.len()], &allowed);
        let placed = place_by_scores(&scores);
        let rivals = open_rivals(&scores, &placed);
        placed.iter().zip(&rivals).map(|(taken, rival)| taken.filter(|_| rival.is_none()).map(|(label, _, _)| label)).collect()
    }
}

/// `NetMassTonnes` -> `Net Mass Tonnes`: a tag says the same as a label, without spaces.
fn readable(label: &str) -> String {
    if label.contains(char::is_whitespace) || !label.is_ascii() {
        return label.to_string();
    }
    let mut out = String::new();
    for c in label.chars() {
        if c.is_ascii_uppercase() && out.ends_with(|p: char| p.is_ascii_lowercase()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Numbers and references are digits, capitals and signs (`567 IN 26`, `RS-2026-00378067`) or counted (`令和8年(再)第333号`).
/// `accounts team (ext. 2041)` is a remark.
fn mostly_code(value: &str) -> bool {
    if value.ends_with(['号', '號', '호']) {
        return true;
    }
    let (code, all) = value.chars().filter(|c| !c.is_whitespace()).fold((0, 0), |(code, all), c| (code + usize::from(c.is_ascii_digit() || c.is_ascii_uppercase() || "-/*.,".contains(c)), all + 1));
    code * 3 >= all * 2
}

/// Whether a value can be the value of this field at all.
fn fits(field: &str, value: &str) -> bool {
    let v = value.trim();
    let short = v.chars().count() <= SHORT;
    let letters = v.chars().filter(|c| c.is_alphabetic()).count();
    let digits = v.chars().filter(char::is_ascii_digit).count();
    let range = v.contains(['~', '–']) && fields::parse_date(v).is_some();
    let month = short && !range && fields::is_month(v);
    let date = short && !range && !month && fields::parse_date(v).is_some();
    // Letters and digits in one word or groups joined by dashes: `CT-HB-2026-659`, `567 IN 26`, `126-54-95758`.
    let code = short && digits > 0 && !date && !month && !range && (v.contains(|c: char| "-/*".contains(c)) && !v.starts_with('-') || v.split_whitespace().any(|w| w.chars().any(char::is_alphabetic) && w.chars().any(|c| c.is_ascii_digit())) && letters >= 2);
    let number = short && digits > 0 && !date && !month && !range && !code && letters <= 8 && fields::parse_number(v).is_some();
    let money = v.chars().any(|c| "$€£¥₩￦￥元円".contains(c)) || v.ends_with('원') || v.contains("EUR") || v.contains("USD");
    if DATES.contains(&field) {
        date
    } else if RANGES.contains(&field) {
        range
    } else if field == "period_month" {
        month
    } else if BOOLS.iter().any(|_| field == "permit_signed" || field == "coa_passed") {
        digits == 0 && BOOLS.iter().any(|(word, _)| v.to_lowercase() == *word)
    } else if field == "progress_pct" {
        number && !money
    } else if MONEY.contains(&field) {
        number && !v.contains('%')
    } else if NUMBER.contains(&field) {
        (number || field == "work_hours_week" && fields::hours(v).is_some()) && !money && !v.contains('%')
    } else if field == "gov_id" {
        v.contains("REDACTED") // the number itself was taken out before; anything else is something else
    } else if field.ends_with("_no") || field.ends_with("_id") || field.ends_with("_refs") {
        digits > 0 && !date && !month && !range && !money && !v.contains('%') && mostly_code(v)
    } else {
        letters >= 2 && !date && !month && !range && !number
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model that only knows which words mean the same.
    fn vectors(texts: &[String]) -> Vec<Vec<f32>> {
        const MEANINGS: [&[&str]; 6] = [
            &["delivered", "received", "입고", "受入"], &["billed", "invoiced", "invoice quantity"], &["order", "po", "발주", "bestell"],
            &["percent", "progress", "공정률", "진척"], &["due", "claimed", "청구액"], &["agreement", "contract", "계약"],
        ];
        texts
            .iter()
            .map(|text| {
                let text = text.to_lowercase();
                let mut v: Vec<f32> = MEANINGS.iter().map(|words| f32::from(u8::from(words.iter().any(|w| text.contains(w))))).collect();
                v.push(0.6); // every text is a little like every other
                let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
                v.iter().map(|x| x / length).collect()
            })
            .collect()
    }

    #[test]
    fn a_label_nobody_wrote_down_finds_its_field() {
        let open = open_labels("Goods Received Note\nGRN no | GR-1\nOrder reference | PO-NG-26-9226\nDate | April 9, 2026\nQty delivered | 40\nSupplier | Kestrel Steel").expect("something is open");
        assert_eq!(open.kind, "goods_receipt");
        let found = open.settle(&vectors(&open.texts()));
        assert_eq!(found.get("po_no").map(String::as_str), Some("PO-NG-26-9226"));
        assert_eq!(found.get("gr_qty").map(String::as_str), Some("40"));
        assert!(!found.contains_key("doc_date"), "what the lexicon knows is not asked again");
    }

    #[test]
    fn a_value_goes_only_where_it_can() {
        for (field, value) in [
            ("doc_date", "2026. 4. 9."), ("doc_date", "2026年8月28日"), ("period_month", "2026년 8월"), ("period_month", "August 2026"), ("period", "2026-02-02 ~ 2026-11-29"), ("contract_sum", "5,700,000,000원"), ("amount", "$10,962.80"), ("progress_pct", "42,3 %"),
            ("qty", "40"), ("po_no", "PO-NG-26-9226"), ("debtor_id", "567 IN 26"), ("debtor_id", "2026회합10042"), ("invoice_refs", "INV-HB-26-23617, INV-HB-26-23618"), ("debtor_id", "令和8年(再)第333号"), ("gov_id", "[RRN_REDACTED]"), ("biz_no", "126-54-95758"), ("supplier", "Kestrel Steel Supply Ltd."),
            ("contractor", "대성종합건설(주)"), ("site_name", "인천 송도 물류센터 신축공사"), ("work_hours_week", "46"), ("principal_krw", "20.550,00 €"), ("claimed_amount", "1,293,900"),
        ] {
            assert!(fits(field, value), "{field} {value}");
        }
        for (field, value) in [
            ("doc_date", "40"), ("grant_id", "2026년 8월"), ("period_month", "RS-2026-1"), ("doc_date", "2026-02-02 ~ 2026-11-29"), ("qty", "PO-NG-26-9226"), ("qty", "$274.07"), ("contract_sum", "2026-01-21"), ("contract_sum", "42.3%"),
            ("po_no", "Kestrel Steel"), ("po_no", "April 9, 2026"), ("invoice_refs", "관리팀 (내선 2041)"), ("biz_no", "旧文書 PO-MN-26-4275 は廃止されました。"), ("gov_id", "MC-NG-26-7694"), ("biz_no", "Das frühere Dokument CL-RW-26-6025 wurde zurückgezogen."), ("supplier", "1,293,900"), ("site_name", "2026. 8. 14."), ("permit_signed", "ST-NG-1688"),
        ] {
            assert!(!fits(field, value), "{field} {value}");
        }
        assert_eq!(readable("InvoicedQuantity"), "Invoiced Quantity");
    }

    #[test]
    fn nothing_is_open_when_the_lexicon_knows_all_and_wrong_vectors_do_nothing() {
        assert!(open_labels("Construction Contract\nContract No. | CT-1\nDate | 2026-01-21").is_none(), "no label is left over");
        assert!(open_labels("a letter\nDear | Sir").is_none());
        let open = open_labels("Goods Received Note\nOrder reference | PO-1\nReceipt | GR-7\nDate | April 9, 2026").unwrap();
        assert!(open.settle(&[]).is_empty(), "two numbers for two fields: the look does not tell them apart");
        assert!(open.settle(&vec![vec![1.0]; 3]).is_empty());
    }

    #[test]
    fn what_can_only_be_one_field_needs_no_meaning() {
        let text = "연구비 집행명세서\n명세서 번호 | EX-1\n작성일 | 2026-08-28\n과제번호 | RS-2026-1\n쓴 달 | 2026년 8월\n영수증 더한 값 | 7,000,000원\n카드로 쓴 돈 | 1,600,000원\n문의: 관리팀 (내선 2041)";
        let found = open_labels(text).unwrap().settle(&[]);
        assert_eq!(found.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), [("period_month", "2026-08")], "two amounts stay open, and a remark is nothing");
    }
}
