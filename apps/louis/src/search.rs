//! Finds a document with a question in words, in any of twelve languages.
//!
//! The index ranks by words and by meaning, then the relation step of [`crate::nl_query`] puts first what the question
//! names and what shares a number with it. The app and the evaluation program (`nn_docs_eval search`) go the same way,
//! so what is measured there is what a user gets here.

use std::collections::HashMap;

use anyhow::Result;
use lv_doc::writer::guard::N2sfGrade;
use lv_domain::fields::LINK_FIELDS;
use lv_domain::formats::{DomainClassification, ExtractedDomainFacts};
use lv_router::vault::DeviceRole;

use crate::eval_nn::nl_search_engine::{tokenize_for_search, DenseTextEmbedder, IndexedDoc, InMemoryHybridIndex, SearchHit, SearchIndexBackend, SearchRequest};
use crate::nl_query::{read_query, relation_rank, DocFacts, QueryPlan};

const VAULT: &str = "opened-on-this-machine";
/// Who the document is about, in the order in which the question may name them.
const COUNTERPARTIES: [&str; 5] = ["supplier", "contractor", "debtor_name", "insured", "worker"];

/// What the index has to know about a document.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub domain_id: String,
    pub pack_id: String,
    pub form_code: String,
    pub doc_lang: String,
    pub title: String,
    pub text: String,
    pub primary_id: String,
    pub link_keys: Vec<String>,
    pub counterparty: String,
    pub amount: i64,
    pub doc_date: String,
    /// Its name, its kind and its fields, for the relation step
    pub facts: DocFacts,
}

impl Entry {
    /// From what the app has read out of a document.
    pub fn read(doc_id: &str, title: &str, text: &str, class: &DomainClassification, facts: &ExtractedDomainFacts) -> Self {
        let get = |field: &str| facts.key_values.get(field).cloned().unwrap_or_default();
        let primary_id = facts.primary_id.clone().unwrap_or_default();
        let mut link_keys: Vec<String> = facts.verified_checksums.values().cloned().collect();
        for field in LINK_FIELDS {
            link_keys.extend(get(field).split(',').map(str::trim).filter(|key| !key.is_empty()).map(str::to_string));
        }
        if !primary_id.is_empty() {
            link_keys.push(primary_id.clone());
        }
        let kind = get("doc_kind");
        Self {
            domain_id: class.pack_code.clone(),
            pack_id: class.pack_id.clone(),
            form_code: if kind.is_empty() { class.depth2_form.clone() } else { kind.clone() },
            doc_lang: String::new(),
            title: title.to_string(),
            text: text.to_string(),
            primary_id,
            link_keys,
            counterparty: COUNTERPARTIES.iter().map(|field| get(field)).find(|name| !name.is_empty()).unwrap_or_default(),
            amount: facts.amount_krw.unwrap_or(0),
            doc_date: get("doc_date"),
            facts: DocFacts { doc_id: doc_id.to_string(), kind, fields: facts.key_values.iter().filter(|(_, value)| !value.is_empty()).map(|(field, value)| (field.clone(), value.clone())).collect() },
        }
    }

    fn indexed(self, embedder: &dyn DenseTextEmbedder) -> Result<(IndexedDoc, DocFacts)> {
        let dense_vec = embedder.embed_document(Some(&self.title), &self.text)?;
        let tokens = tokenize_for_search(&format!("{} {}", self.title, self.text));
        let doc = IndexedDoc {
            doc_id: self.facts.doc_id.clone(),
            domain_id: self.domain_id,
            pack_id: self.pack_id,
            form_code: self.form_code,
            doc_lang: self.doc_lang,
            vault_id: VAULT.to_string(),
            n2sf_grade: N2sfGrade::Open,
            revision: 1,
            entity_group_key: String::new(),
            supersedes: None,
            superseded_by: None,
            title: self.title,
            text: self.text,
            primary_id: self.primary_id,
            checksum_code: String::new(),
            link_keys: self.link_keys,
            counterparty: self.counterparty,
            subject_item: String::new(),
            governing_statute: String::new(),
            clause_excerpts: Vec::new(),
            revision_note: String::new(),
            line_item_count: 0,
            line_item_sum_krw: 0,
            media_count: 0,
            amount_krw: self.amount,
            doc_date: self.doc_date,
            status: String::new(),
            is_covert_role: false,
            audio_spans_ms: Vec::new(),
            dense_vec,
            sanitized_covert_count: 0,
            tokens,
            term_freqs: HashMap::new(),
            sparse_vec: Vec::new(),
            mrl_256_vec: Vec::new(),
            dense_is_unit: false,
            primary_id_low: String::new(),
            checksum_low: String::new(),
            norm_checksum_low: String::new(),
            link_keys_low: Vec::new(),
        };
        Ok((doc, self.facts))
    }
}

/// A document that answers a question.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub doc_id: String,
    /// How well words and meaning fit, if the index had it among its first
    pub score: Option<f64>,
    /// 0: the question names it; 1 or 2: it shares a number with one that is named, or with such a one
    pub steps: Option<u8>,
}

/// What a question was taken for, what words and meaning alone would show, and the answer.
#[derive(Debug, Clone)]
pub struct Answer {
    pub plan: QueryPlan,
    pub by_index: Vec<SearchHit>,
    pub found: Vec<Found>,
}

pub struct DocumentIndex {
    index: InMemoryHybridIndex,
    facts: Vec<DocFacts>,
}

impl Default for DocumentIndex {
    fn default() -> Self {
        Self { index: InMemoryHybridIndex::new_empty(), facts: Vec::new() }
    }
}

impl DocumentIndex {
    /// Takes documents in; one with the same name replaces the old one.
    pub fn insert(&mut self, entries: Vec<Entry>, embedder: &dyn DenseTextEmbedder) -> Result<()> {
        let (docs, facts): (Vec<_>, Vec<_>) = entries.into_iter().map(|entry| entry.indexed(embedder)).collect::<Result<Vec<_>>>()?.into_iter().unzip();
        self.facts.retain(|old| facts.iter().all(|new| new.doc_id != old.doc_id));
        self.facts.extend(facts);
        self.index.upsert_batch(docs)
    }

    pub fn len(&self) -> usize {
        self.facts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }

    /// The first `top` documents for `question`. `relation`: also follow the numbers that link documents.
    pub fn answer(&self, question: &str, embedder: &dyn DenseTextEmbedder, top: usize, relation: bool) -> Result<Answer> {
        let request = SearchRequest {
            query_text: question.to_string(),
            caller_role: DeviceRole::PersonalPhone,
            caller_vault_id: VAULT.to_string(),
            caller_max_grade: N2sfGrade::Classified,
            scope_forms: Vec::new(),
            min_amount_krw: None,
            status_filter: None,
            require_relay_hops: if relation { 2 } else { 0 },
            include_superseded: true,
            sql_probe: None,
            top_k: top,
        };
        let by_index = self.index.search(&request, embedder)?.hits;
        let base: Vec<String> = by_index.iter().map(|hit| hit.doc_id.clone()).collect();
        let plan = read_query(question);
        let ranked = if relation { relation_rank(&plan, question, &self.facts, &base) } else { base.into_iter().map(|id| (id, u8::MAX)).collect() };
        let score: HashMap<&str, f64> = by_index.iter().map(|hit| (hit.doc_id.as_str(), hit.score)).collect();
        let found = ranked
            .into_iter()
            .take(top)
            .map(|(doc_id, hop)| Found { score: score.get(doc_id.as_str()).copied(), steps: (hop != u8::MAX).then_some(hop), doc_id })
            .collect();
        Ok(Answer { plan, by_index, found })
    }
}
