//! `nn_docs_eval` — 업무 문서 N:N 시험 하네스 (구간별 `*_plan.jsonl` → `*_results.jsonl` · `*_sds_trace.jsonl`).
//!
//! logis-center `synthetic_eval` 과 같은 규약입니다. 계획 줄마다 결과 한 줄과 SDS 추적 한 줄을 쓰고, 같은 관측을 공용 SDS
//! 원장(`premium_discount_sds::Ledger`: `<sds>/<원장>.json` + `<sds>/runs/<원장>/<실행>.json`)에도 쌓습니다. 결과 파일에
//! 이미 있는 id 는 건너뜁니다(끊긴 실행 잇기 — 새로 잴 때는 출력 파일을 새로 씁니다).
//!
//! ```text
//! nn_docs_eval extract --root <split> --plan <extract_plan.jsonl> --out <extract_results.jsonl> --trace <extract_sds_trace.jsonl> --sds <dir>
//! nn_docs_eval search  --root <split> --plan <search_*_plan.jsonl> (--index-store <store_plan.jsonl> | --index-extract <extract_results.jsonl>)
//!                      --out <..._results.jsonl> --trace <..._sds_trace.jsonl> --sds <dir>
//! ```
//!
//! 정답은 계획에 없습니다. extract 는 경로 · 확장자만 받아 앱과 같은 경로(`parse_docs_bytes` → `sanitize_doc_ir` →
//! `classify_domain_2depth` → `extract_domain_facts`)를 돌리고, 분류기에 파일 이름(서식 이름이 든 합성 id)은 주지 않습니다.
//! search 는 질의 글만 받습니다 — 서식 · 금액 · 상태 필터와 연결 홉을 정답에서 넣지 않습니다. 색인의 store 팔은 정답 필드로
//! 검색만 따로 재고, extract 팔은 추출 결과로 E2E 를 잽니다.

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use louis_docs::eval_nn::nl_search_engine::{
    tokenize_for_search, DenseTextEmbedder, IndexedDoc, InMemoryHybridIndex, OfflineHybridEmbedder, SearchIndexBackend,
    SearchRequest,
};
use louis_docs::nl_query::{read_query, relation_rank, DocFacts};
use lv_doc::docs::{parse_docs_bytes, sanitize_doc_ir};
use lv_doc::writer::guard::N2sfGrade;
use lv_domain::formats::{classify_domain_2depth, extract_domain_facts};
use lv_domain::logic::{doc_type_to_code, ALL_59_TRADE_DOC_CODES};
use lv_router::vault::DeviceRole;
use premium_discount_sds::{Ledger, Scope};
use serde_json::{json, Value};

const VAULT: &str = "vault-nn-eval";
const TOP_K: usize = 50;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn read_jsonl(path: &Path) -> Result<Vec<Value>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).with_context(|| format!("jsonl line in {}", path.display())))
        .collect()
}

fn done_ids(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
        .collect()
}

fn appender(path: &Path) -> Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(std::fs::OpenOptions::new().create(true).append(true).open(path)?)
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

struct Args(Vec<String>);

impl Args {
    fn get(&self, key: &str) -> Option<PathBuf> {
        self.0.windows(2).find(|w| w[0] == key).map(|w| PathBuf::from(&w[1]))
    }
    fn need(&self, key: &str) -> Result<PathBuf> {
        self.get(key).with_context(|| format!("missing {key}"))
    }
}

fn main() -> Result<()> {
    let args = Args(std::env::args().collect());
    match args.0.get(1).map(String::as_str) {
        Some("extract") => run_extract(&args),
        Some("search") => run_search(&args),
        _ => bail!("usage: nn_docs_eval extract|search --root <split> --plan <plan.jsonl> --out <results.jsonl> --trace <sds_trace.jsonl> --sds <dir>"),
    }
}

/// 축 값을 원장과 추적 줄에 함께 남깁니다.
fn record(ledger: &mut Ledger, scope: &Scope, axes: &mut serde_json::Map<String, Value>, axis: &str, value: f64) {
    ledger.record_baseline(scope, axis, value as f32);
    axes.insert(axis.to_string(), json!(value));
}

fn run_extract(args: &Args) -> Result<()> {
    let root = args.need("--root")?;
    let plan = read_jsonl(&args.need("--plan")?)?;
    let out_path = args.need("--out")?;
    let done = done_ids(&out_path);
    let mut out = appender(&out_path)?;
    let mut trace = appender(&args.need("--trace")?)?;
    let mut ledger = Ledger::open(&args.need("--sds")?, "extract")?;
    let total = plan.len();
    for (n, line) in plan.iter().enumerate() {
        let id = s(line, "id");
        if done.contains(&id) {
            continue;
        }
        let (t0, started) = (now_ms(), Instant::now());
        let ext = s(line, "ext");
        let path = root.join(s(line, "path"));
        let scope_fmt = Scope::new("extract", &ext, "-");
        let mut axes = serde_json::Map::new();
        let mut row = json!({"id": id, "kind": "doc", "t0": t0});
        let mut seen: Vec<String> = Vec::new();
        let result = (|| -> Result<Value> {
            let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
            let tp = Instant::now();
            let ir = parse_docs_bytes(&ext, &bytes)?;
            let parse_ms = tp.elapsed().as_secs_f64() * 1000.0;
            let san = sanitize_doc_ir(ir, Vec::new());
            let doc = &san.doc;
            let text = doc.plain_text.clone();
            let cls = classify_domain_2depth(&text, None);
            let facts = extract_domain_facts(&cls.pack_code, &text);
            let scope = Scope::new("extract", &ext, &cls.pack_code);
            // classify_domain_2depth 의 신뢰도는 0.55 + 0.09 · min(적중 수, 5) (적중 0 이면 0.25) — 적중 수로 되돌려 둡니다.
            let hits = if cls.confidence <= 0.26 { 0.0 } else { ((cls.confidence as f64 - 0.55) / 0.09).round().max(0.0) };
            record(&mut ledger, &scope, &mut axes, "parse.ms", parse_ms);
            record(&mut ledger, &scope, &mut axes, "parse.chars", text.chars().count() as f64);
            record(&mut ledger, &scope, &mut axes, "parse.tables", doc.tables.len() as f64);
            record(&mut ledger, &scope, &mut axes, "parse.blocks", doc.blocks.len() as f64);
            record(&mut ledger, &scope, &mut axes, "classify.confidence", cls.confidence as f64);
            record(&mut ledger, &scope, &mut axes, "classify.keyword_hits", hits);
            record(&mut ledger, &scope, &mut axes, "extract.kv_pairs", facts.key_values.len() as f64);
            record(&mut ledger, &scope, &mut axes, "extract.primary_id", f64::from(u8::from(facts.primary_id.is_some())));
            record(&mut ledger, &scope, &mut axes, "extract.amount", f64::from(u8::from(facts.amount_krw.is_some())));
            record(&mut ledger, &scope, &mut axes, "extract.checksums", facts.verified_checksums.len() as f64);
            for key in facts.key_values.keys() {
                let item = format!("kv:{key}");
                ledger.record_seen(&scope, &item);
                seen.push(item);
            }
            if facts.raw_gov_id_detected {
                ledger.record_reject(&scope, "gov_id", "raw_digits");
            }
            let title = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
            Ok(json!({
                "parse": {"format": doc.format, "fallback": format!("{:?}", doc.fallback), "blocks": doc.blocks.len(),
                          "tables": doc.tables.len(), "chars": text.chars().count(), "hidden_runs": doc.hidden_run_count,
                          "stripped_covert": san.stripped_covert_artifacts},
                "classification": {"pack_code": cls.pack_code, "pack_id": cls.pack_id, "depth1_sector": cls.depth1_sector,
                                   "depth2_form": cls.depth2_form, "confidence": cls.confidence, "high_impact": cls.high_impact},
                "facts": {"primary_id": facts.primary_id, "amount_krw": facts.amount_krw,
                          "verified_checksums": facts.verified_checksums, "raw_gov_id_detected": facts.raw_gov_id_detected,
                          "key_values": facts.key_values},
                "title": title,
                "text": text,
            }))
        })();
        match result {
            Ok(v) => {
                row["ok"] = json!(true);
                if let (Some(o), Some(extra)) = (row.as_object_mut(), v.as_object()) {
                    o.extend(extra.clone());
                }
            }
            Err(e) => {
                row["ok"] = json!(false);
                row["error"] = json!(format!("{e:#}"));
                ledger.record_reject(&scope_fmt, "parse", "error");
            }
        }
        row["t1"] = json!(now_ms());
        row["secs"] = json!(started.elapsed().as_secs_f64());
        writeln!(out, "{row}")?;
        writeln!(trace, "{}", json!({"id": id, "ledger": "extract", "axes": axes, "seen": seen, "run": ledger.run_id()}))?;
        ledger.flush()?;
        println!("@@EVAL END {id} ({}/{total}) ok={}", n + 1, row["ok"]);
    }
    ledger.close()?;
    Ok(())
}

fn flatten(v: &Value) -> String {
    match v {
        Value::Array(a) => a.iter().map(flatten).collect::<Vec<_>>().join(", "),
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn indexed(embedder: &dyn DenseTextEmbedder, d: IndexFields) -> Result<IndexedDoc> {
    let dense_vec = embedder.embed_document(Some(&d.title), &d.text)?;
    let tokens = tokenize_for_search(&format!("{} {}", d.title, d.text));
    Ok(IndexedDoc {
        doc_id: d.doc_id,
        domain_id: d.domain_id,
        pack_id: d.pack_id,
        form_code: d.form_code,
        doc_lang: d.doc_lang,
        vault_id: VAULT.to_string(),
        n2sf_grade: N2sfGrade::Open,
        revision: 1,
        entity_group_key: String::new(),
        supersedes: None,
        superseded_by: None,
        title: d.title,
        text: d.text,
        primary_id: d.primary_id,
        checksum_code: String::new(),
        link_keys: d.link_keys,
        counterparty: d.counterparty,
        subject_item: String::new(),
        governing_statute: String::new(),
        clause_excerpts: Vec::new(),
        revision_note: String::new(),
        line_item_count: 0,
        line_item_sum_krw: 0,
        media_count: 0,
        amount_krw: d.amount,
        doc_date: d.doc_date,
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
    })
}

struct IndexFields {
    doc_id: String,
    domain_id: String,
    pack_id: String,
    form_code: String,
    doc_lang: String,
    title: String,
    text: String,
    primary_id: String,
    link_keys: Vec<String>,
    counterparty: String,
    amount: i64,
    doc_date: String,
}

const KIND_OF_TYPE: &[(&str, &str)] = &[
    ("CONTRACT", "contract"), ("PROGRESS_CLAIM", "progress_claim"), ("PAYMENT_CERT", "payment_cert"), ("GRANT", "grant"),
    ("EXPENSE", "expense"), ("CREDITOR_CLAIM", "creditor_claim"), ("CREDITOR_LIST", "creditor_list"), ("PO", "purchase_order"),
    ("GR", "goods_receipt"), ("INVOICE", "invoice"), ("MED_CLAIM", "medical_claim"), ("ASSESSMENT", "claim_assessment"),
    ("COA", "analysis_certificate"), ("CBAM", "cbam_report"), ("PTW", "permit_to_work"), ("TIMESHEET", "timesheet"),
];

/// 59종 무역 서식의 단일 표기 (`lv_domain::logic` SSOT). 16종 업무 서식의 질의 종류는 그대로 둔다.
fn canonical_form_code(doc_type: &str) -> String {
    doc_type_to_code(doc_type)
}

/// 질의 관계 단계가 쓰는 문서 종류. 기존 16종은 의미 이름을 유지하고, 나머지 무역 서식은 59종 코드를 쓴다.
fn query_kind_of(doc_type: &str) -> String {
    let raw = doc_type.trim().to_ascii_uppercase();
    let code = canonical_form_code(doc_type);
    if let Some((_, kind)) = KIND_OF_TYPE.iter().find(|(t, _)| *t == raw.as_str() || *t == code.as_str()) {
        return (*kind).to_string();
    }
    if ALL_59_TRADE_DOC_CODES.contains(&code.as_str()) {
        return code;
    }
    String::new()
}

fn facts_of(doc_id: &str, kind: &str, fields: &serde_json::Map<String, Value>) -> DocFacts {
    DocFacts {
        doc_id: doc_id.to_string(),
        kind: kind.to_string(),
        fields: fields.iter().map(|(k, v)| (k.clone(), flatten(v))).filter(|(_, v)| !v.is_empty()).collect(),
    }
}

/// store 팔: 정답 필드를 '키 값' 글로 (logis seed2 처럼 추출 오류와 떼어 검색만 잼).
fn store_docs(path: &Path, embedder: &dyn DenseTextEmbedder) -> Result<(Vec<IndexedDoc>, Vec<DocFacts>)> {
    let mut out = Vec::new();
    let mut facts = Vec::new();
    for line in read_jsonl(path)? {
        let fields = line.get("fields").and_then(Value::as_object).cloned().unwrap_or_default();
        let mut keys: Vec<&String> = fields.keys().collect();
        keys.sort();
        let text = keys.iter().map(|k| format!("{k}: {}", flatten(&fields[*k]))).collect::<Vec<_>>().join("\n");
        let mut link_keys = vec![s(&line, "number")];
        if let Some(links) = line.get("links").and_then(Value::as_object) {
            for v in links.values() {
                match v {
                    Value::Array(a) => link_keys.extend(a.iter().filter_map(Value::as_str).map(str::to_string)),
                    Value::String(x) => link_keys.push(x.clone()),
                    _ => {}
                }
            }
        }
        let amount = ["amount", "contract_sum", "claimed_amount", "approved_amount", "budget", "invoice_total",
                      "principal_krw", "claimed", "assessed_amount"]
            .iter()
            .find_map(|k| fields.get(*k).and_then(Value::as_f64))
            .unwrap_or(0.0) as i64;
        let counterparty = ["supplier", "contractor", "debtor_name", "insured", "agency", "worker"]
            .iter()
            .find_map(|k| fields.get(*k).and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        let doc_type = s(&line, "doc_type");
        let kind = query_kind_of(&doc_type);
        facts.push(facts_of(&s(&line, "id"), &kind, &fields));
        out.push(indexed(embedder, IndexFields {
            doc_id: s(&line, "id"),
            domain_id: s(&line, "pack"),
            pack_id: s(&line, "pack"),
            form_code: canonical_form_code(&doc_type),
            doc_lang: s(&line, "data_lang"),
            title: format!("{} {}", s(&line, "doc_type"), s(&line, "number")),
            text,
            primary_id: s(&line, "number"),
            link_keys,
            counterparty,
            amount,
            doc_date: fields.get("doc_date").and_then(Value::as_str).unwrap_or("").to_string(),
        })?);
    }
    Ok((out, facts))
}

/// extract 팔: 추출 결과(본문 · 분류 · 사실)만으로. 연결 키는 추출된 연결 칸(계약 · 현장 · 발주 · 과제 · 사건 · 배치 …)의 값.
fn extract_docs(path: &Path, embedder: &dyn DenseTextEmbedder) -> Result<(Vec<IndexedDoc>, Vec<DocFacts>)> {
    let mut out = Vec::new();
    let mut all_facts = Vec::new();
    for row in read_jsonl(path)? {
        if !row.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let cls = &row["classification"];
        let facts = &row["facts"];
        let kv = facts["key_values"].as_object().cloned().unwrap_or_default();
        let get = |k: &str| kv.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let mut link_keys: Vec<String> = facts["verified_checksums"]
            .as_object()
            .map(|m| m.values().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        for f in lv_domain::fields::LINK_FIELDS {
            link_keys.extend(get(f).split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_string));
        }
        let primary_id = facts["primary_id"].as_str().unwrap_or("").to_string();
        if !primary_id.is_empty() {
            link_keys.push(primary_id.clone());
        }
        let kind = get("doc_kind");
        let counterparty = ["supplier", "contractor", "debtor_name", "insured", "worker"]
            .iter()
            .map(|k| get(k))
            .find(|v| !v.is_empty())
            .unwrap_or_default();
        all_facts.push(facts_of(&s(&row, "id"), &kind, &kv));
        out.push(indexed(embedder, IndexFields {
            doc_id: s(&row, "id"),
            domain_id: s(cls, "pack_code"),
            pack_id: s(cls, "pack_id"),
            form_code: if kind.is_empty() { s(cls, "depth2_form") } else { kind.clone() },
            doc_lang: String::new(),
            title: s(&row, "title"),
            text: s(&row, "text"),
            primary_id,
            link_keys,
            counterparty,
            amount: facts["amount_krw"].as_i64().unwrap_or(0),
            doc_date: get("doc_date"),
        })?);
    }
    Ok((out, all_facts))
}

fn run_search(args: &Args) -> Result<()> {
    let plan = read_jsonl(&args.need("--plan")?)?;
    let out_path = args.need("--out")?;
    let done = done_ids(&out_path);
    let embedder = OfflineHybridEmbedder::new();
    let (arm, (docs, doc_facts)) = match (args.get("--index-store"), args.get("--index-extract")) {
        (Some(p), None) => ("store", store_docs(&p, &embedder)?),
        (None, Some(p)) => ("extract", extract_docs(&p, &embedder)?),
        _ => bail!("give exactly one of --index-store / --index-extract"),
    };
    // `--no-relation`: the engine ranking alone (the r0 baseline had no query reading).
    let relation = !args.0.iter().any(|a| a == "--no-relation");
    let mut index = InMemoryHybridIndex::new_empty();
    let n_docs = docs.len();
    index.upsert_batch(docs)?;
    println!("[NN-SEARCH] arm={arm} indexed={n_docs} embedder={}", embedder.model_id());
    let mut out = appender(&out_path)?;
    let mut trace = appender(&args.need("--trace")?)?;
    let mut ledger = Ledger::open(&args.need("--sds")?, "search")?;
    let total = plan.len();
    for (n, line) in plan.iter().enumerate() {
        let id = s(line, "id");
        if done.contains(&id) {
            continue;
        }
        let (t0, started) = (now_ms(), Instant::now());
        let query = s(line, "query");
        let req = SearchRequest {
            query_text: query.clone(),
            caller_role: DeviceRole::PersonalPhone,
            caller_vault_id: VAULT.to_string(),
            caller_max_grade: N2sfGrade::Classified,
            scope_forms: Vec::new(),
            min_amount_krw: None,
            status_filter: None,
            require_relay_hops: if relation { 2 } else { 0 },
            include_superseded: true,
            sql_probe: None,
            top_k: TOP_K,
        };
        let mut row = json!({"id": id, "kind": "search", "arm": arm, "t0": t0});
        let mut axes = serde_json::Map::new();
        let scope = Scope::new("search", arm, "-");
        let q_tokens = tokenize_for_search(&query);
        let q_id_tokens = q_tokens.iter().filter(|t| t.contains('-') && t.chars().any(|c| c.is_ascii_digit())).count();
        match index.search(&req, &embedder) {
            Ok(resp) => {
                let score: HashMap<&str, f64> = resp.hits.iter().map(|h| (h.doc_id.as_str(), h.score)).collect();
                let base: Vec<String> = resp.hits.iter().map(|h| h.doc_id.clone()).collect();
                let plan = read_query(&query);
                let ranked = if relation {
                    relation_rank(&plan, &query, &doc_facts, &base)
                } else {
                    base.iter().map(|d| (d.clone(), u8::MAX)).collect()
                };
                let hits: Vec<Value> = ranked
                    .iter()
                    .take(TOP_K)
                    .map(|(d, hop)| json!({"doc_id": d, "score": score.get(d.as_str()), "rel_hop": (*hop != u8::MAX).then_some(*hop)}))
                    .collect();
                let linked = ranked.iter().take(10).filter(|(_, h)| *h != u8::MAX).count();
                record(&mut ledger, &scope, &mut axes, "query.kinds", plan.kinds.len() as f64);
                record(&mut ledger, &scope, &mut axes, "query.ids", plan.ids.len() as f64);
                record(&mut ledger, &scope, &mut axes, "query.month", f64::from(u8::from(plan.month.is_some())));
                record(&mut ledger, &scope, &mut axes, "relation.linked_top10", linked as f64);
                row["plan"] = json!({"kinds": plan.kinds, "ids": plan.ids, "month": plan.month});
                let top1 = resp.hits.first().map_or(0.0, |h| h.score);
                let top2 = resp.hits.get(1).map_or(0.0, |h| h.score);
                record(&mut ledger, &scope, &mut axes, "search.hits", resp.hits.len() as f64);
                record(&mut ledger, &scope, &mut axes, "search.top1", top1);
                record(&mut ledger, &scope, &mut axes, "search.margin12", top1 - top2);
                record(&mut ledger, &scope, &mut axes, "search.q_tokens", q_tokens.len() as f64);
                record(&mut ledger, &scope, &mut axes, "search.q_id_tokens", q_id_tokens as f64);
                row["ok"] = json!(true);
                row["hits"] = json!(hits);
            }
            Err(e) => {
                row["ok"] = json!(false);
                row["error"] = json!(format!("{e:#}"));
                ledger.record_reject(&scope, "search", "error");
            }
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        record(&mut ledger, &scope, &mut axes, "search.ms", ms);
        row["t1"] = json!(now_ms());
        row["secs"] = json!(ms / 1000.0);
        writeln!(out, "{row}")?;
        writeln!(trace, "{}", json!({"id": id, "ledger": "search", "axes": axes, "run": ledger.run_id()}))?;
        ledger.flush()?;
        println!("@@EVAL END {id} ({}/{total}) ok={}", n + 1, row["ok"]);
    }
    ledger.close()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_59_trade_forms_have_a_canonical_query_code() {
        assert_eq!(ALL_59_TRADE_DOC_CODES.len(), 59);
        for code in ALL_59_TRADE_DOC_CODES {
            assert_eq!(canonical_form_code(code), code, "{code}");
            assert!(!query_kind_of(code).is_empty(), "{code}");
        }
        assert_eq!(canonical_form_code("BILL OF LADING"), "BL");
        assert_eq!(canonical_form_code("SWIFT MT707"), "AMD");
        assert_eq!(query_kind_of("PO"), "purchase_order", "the existing query-kind map stays intact");
        assert_eq!(query_kind_of("MT707"), "AMD");
    }
}
