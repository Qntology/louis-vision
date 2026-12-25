pub mod router_host;
pub mod sql_guard;
pub mod ui_nn_defs;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use louis_docs::labels::LocalModel;
use louis_docs::vault_lan::ensure_local_lan_addr;
use louis_docs::watcher::StagedLouisPipeline;
use lv_agent::gates::{check_manual_amount, select_form_for_verdict, AgentVerdict, OutputForm};
use lv_core::device::rocm_exit_now_if_used;
use lv_doc::writer::guard::{N2sfGrade, ReverseCdrContext, WriterGuard};
use lv_domain::formats::contains_raw_gov_id_digits;
use lv_router::vault::{DeviceRole, VaultError};
use router_host::{ActiveSurfaceOwner, HostRouterState, RouteDecision};
use serde::Serialize;
use sql_guard::{
    default_demo_arrow_views, execute_guarded_sql, validate_and_wrap_sql, SqlExecutionResult,
    SqlGuardError, SqlGuardGate, SqlRowMap, ValidatedSqlPlan, SQL_TIMEOUT_MS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StudioFormChoice {
    pub form: OutputForm,
    pub overridden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrivacyEpochAck {
    pub epoch: u64,
    pub locked: bool,
    #[serde(rename = "miniFeedBlurred")]
    pub mini_feed_blurred: bool,
    #[serde(rename = "stage3dScreenNonzeroBytes")]
    pub stage_3d_screen_nonzero_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LanPairCheckResult {
    pub allowed: bool,
    pub error: Option<String>,
}

/// A document as the app opened it: what kind of form it is, its fields, and the open documents that share a number with it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedDocument {
    pub name: String,
    pub pack_code: String,
    pub form: String,
    pub confidence: f32,
    pub fields: BTreeMap<String, String>,
    pub related: Vec<String>,
    /// The text holds something that looks like a government id. The number itself does not leave this function.
    pub personal_id_found: bool,
}

/// Larger files would block the bridge between screen and app, which copies them as a list of numbers.
pub const MAX_DOCUMENT_BYTES: usize = 20 * 1024 * 1024;

/// Reads a file the user picked: format, hidden text taken out, kind of form, labels to fields, links to the others.
pub fn open_document(name: &str, bytes: &[u8], state: &LouisAppState) -> Result<OpenedDocument, String> {
    check_field3d_role(state.role)?;
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(format!("{name}: {}MB를 넘는 파일은 열지 않습니다", MAX_DOCUMENT_BYTES / 1024 / 1024));
    }
    let ext = name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or_default();
    let read = state.documents.ingest_document(name, ext, bytes).map_err(|e| format!("{name}: {e}"))?;
    let kind = read.classification.ok_or_else(|| format!("{name}: 서식을 알 수 없습니다"))?;
    let facts = state.documents.facts_of(name).unwrap_or_default();
    let mut related: Vec<String> = read.relay_keys_found.iter().flat_map(|key| state.documents.related_docs_by_relay_key(key)).filter(|other| other != name).collect();
    related.sort();
    related.dedup();
    let shown = |(field, value): (String, String)| {
        let secret = field.ends_with("gov_id") || contains_raw_gov_id_digits(&value);
        (field, if secret { "●●●●●●-●●●●●●●".to_string() } else { value })
    };
    Ok(OpenedDocument {
        name: name.to_string(),
        pack_code: kind.pack_code,
        form: kind.depth2_form,
        confidence: kind.confidence,
        fields: facts.key_values.into_iter().map(shown).collect(),
        related,
        personal_id_found: facts.raw_gov_id_detected,
    })
}

/// An opened document that answers a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundDocument {
    pub name: String,
    pub pack_code: String,
    pub form: String,
    /// 0: the question names it. 1 or 2: it shares a number with one that is named, or with such a one.
    pub steps: Option<u8>,
}

/// So many documents are shown for a question.
pub const FOUND_AT_MOST: usize = 10;

/// Finds opened documents with a question in words. If the question names documents, only what hangs together with them is shown.
pub fn find_documents(question: &str, state: &LouisAppState) -> Result<Vec<FoundDocument>, String> {
    check_field3d_role(state.role)?;
    let question = question.trim();
    if question.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = state.documents.find_documents(question, FOUND_AT_MOST).map_err(|e| format!("{e:#}"))?;
    if found.iter().any(|document| document.steps.is_some()) {
        found.retain(|document| document.steps.is_some());
    }
    let shown = |document: louis_docs::search::Found| {
        let kind = state.documents.kind_of(&document.doc_id).unwrap_or_default();
        FoundDocument { name: document.doc_id, pack_code: kind.0, form: kind.1, steps: document.steps }
    };
    Ok(found.into_iter().map(shown).collect())
}

pub fn check_field3d_role(role: DeviceRole) -> Result<(), String> {
    if role == DeviceRole::CounterKiosk {
        Err(VaultError::KioskForbidden.to_string())
    } else {
        Ok(())
    }
}

pub fn run_reverse_cdr_guard(
    text: &str,
    source_grade: N2sfGrade,
    target_grade: N2sfGrade,
    declassification_ref: Option<String>,
    stripped_covert_artifacts: usize,
    block_on_covert_artifacts: bool,
) -> Result<(), String> {
    let mut guard = WriterGuard::citizen_guard(Vec::new(), Vec::new());
    guard.reverse_cdr = Some(ReverseCdrContext {
        source_grade: Some(source_grade),
        target_grade: Some(target_grade),
        declassification_ref,
        stripped_covert_artifacts,
        block_on_covert_artifacts,
    });
    guard.verify_text(text).map_err(|e| e.to_string())
}

pub struct LouisAppState {
    pub router: Arc<Mutex<HostRouterState>>,
    pub views: Arc<Mutex<BTreeMap<String, Vec<SqlRowMap>>>>,
    pub vault_id: String,
    pub role: DeviceRole,
    pub max_n2sf_grade: u8,
    /// The documents opened in this session. Nothing leaves the machine.
    pub documents: StagedLouisPipeline,
}

impl LouisAppState {
    /// The state of the app when it starts: labels no lexicon has and questions in words are read by the embedding model,
    /// if this machine has it.
    pub fn on_this_machine() -> Self {
        let documents = StagedLouisPipeline::new(4096).with_model(LocalModel::on_this_machine());
        Self { documents, ..Self::default() }
    }
}

impl Default for LouisAppState {
    fn default() -> Self {
        let vault_id = "vault-default".to_string();
        let views = default_demo_arrow_views(&vault_id);
        Self {
            router: Arc::new(Mutex::new(HostRouterState::default())),
            views: Arc::new(Mutex::new(views)),
            vault_id,
            role: DeviceRole::PersonalPhone,
            max_n2sf_grade: 1,
            documents: StagedLouisPipeline::new(4096),
        }
    }
}

/// Executes a guarded SQL query against `LouisAppState`'s local Arrow views (X-06 / D-01).
pub fn run_sql_execute(sql: &str, state: &LouisAppState) -> SqlExecutionResult {
    let views = state.views.lock().unwrap_or_else(|p| p.into_inner());
    match execute_guarded_sql(sql, state.role, &state.vault_id, state.max_n2sf_grade, &views) {
        Ok(res) => res,
        Err(err) => {
            let (gate, msg) = match err {
                SqlGuardError::KioskForbidden => (
                    SqlGuardGate::G3VaultAndN2sfScope,
                    SqlGuardError::KioskForbidden.to_string(),
                ),
                SqlGuardError::Blocked { gate, reason } => (gate, reason),
            };
            SqlExecutionResult {
                ok: false,
                wrapped_sql: String::new(),
                table: String::new(),
                columns: Vec::new(),
                rows: Vec::new(),
                row_count: 0,
                timeout_ms: SQL_TIMEOUT_MS,
                gate: Some(gate),
                error: Some(msg),
            }
        }
    }
}

pub fn check_lan_pair_addr(addr: &str) -> LanPairCheckResult {
    match addr.parse::<SocketAddr>() {
        Ok(sa) => match ensure_local_lan_addr(sa) {
            Ok(_) => LanPairCheckResult {
                allowed: true,
                error: None,
            },
            Err(e) => LanPairCheckResult {
                allowed: false,
                error: Some(e.to_string()),
            },
        },
        Err(_) => LanPairCheckResult {
            allowed: false,
            error: Some("InvalidSocketAddr".into()),
        },
    }
}

#[tauri::command]
fn router_state(state: tauri::State<'_, LouisAppState>) -> HostRouterState {
    state.router.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

#[tauri::command]
fn router_route_input(
    text: String,
    files: Option<Vec<String>>,
    state: tauri::State<'_, LouisAppState>,
) -> RouteDecision {
    let owned = files.unwrap_or_default();
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    router_host::route_intent(&text, &refs, state.role)
}

#[tauri::command]
fn sql_validate(sql: String, state: tauri::State<'_, LouisAppState>) -> Result<ValidatedSqlPlan, String> {
    validate_and_wrap_sql(&sql, state.role, &state.vault_id, state.max_n2sf_grade)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn sql_execute(sql: String, state: tauri::State<'_, LouisAppState>) -> SqlExecutionResult {
    run_sql_execute(&sql, &state)
}

#[tauri::command]
fn broadcast_privacy_epoch(
    locked: bool,
    reason: Option<String>,
    state: tauri::State<'_, LouisAppState>,
) -> PrivacyEpochAck {
    let mut g = state.router.lock().unwrap_or_else(|p| p.into_inner());
    let next_epoch = g.privacy_epoch + 1;
    let _ = g.apply_wire(router_host::LoopbackWireMsg::BroadcastPrivacyEpoch {
        epoch: next_epoch,
        locked,
        reason: reason.unwrap_or_else(|| "manual".into()),
    });
    PrivacyEpochAck {
        epoch: g.privacy_epoch,
        locked: g.privacy_locked,
        mini_feed_blurred: g.privacy_locked,
        stage_3d_screen_nonzero_bytes: 0,
    }
}

#[tauri::command]
fn lan_pair_check(addr: String) -> LanPairCheckResult {
    check_lan_pair_addr(&addr)
}

#[tauri::command]
fn set_surface_owner(owner: ActiveSurfaceOwner, state: tauri::State<'_, LouisAppState>) -> HostRouterState {
    let mut g = state.router.lock().unwrap_or_else(|p| p.into_inner());
    let seq = g.last_chat_seq;
    let _ = g.apply_wire(router_host::LoopbackWireMsg::HandoffStarWidget {
        to: owner,
        last_chat_seq: seq,
        active_tasks: 0,
    });
    g.clone()
}

#[tauri::command]
fn studio_select_form(
    requested: OutputForm,
    verdict: AgentVerdict,
    supplement_count: u32,
    simple_doc_missing: bool,
) -> StudioFormChoice {
    let c = select_form_for_verdict(requested, verdict, supplement_count, simple_doc_missing);
    StudioFormChoice {
        form: c.form,
        overridden: c.overridden,
    }
}

#[tauri::command]
fn studio_check_manual_amount(verified_sum: i64, requested: i64, evidence_sum: i64) -> Result<(), String> {
    check_manual_amount(verified_sum, requested, evidence_sum).map_err(|v| format!("{v:?}"))
}

#[tauri::command]
fn studio_reverse_cdr_check(
    text: String,
    source_grade: N2sfGrade,
    target_grade: N2sfGrade,
    declassification_ref: Option<String>,
    stripped_covert_artifacts: usize,
    block_on_covert_artifacts: bool,
) -> Result<(), String> {
    run_reverse_cdr_guard(
        &text,
        source_grade,
        target_grade,
        declassification_ref,
        stripped_covert_artifacts,
        block_on_covert_artifacts,
    )
}

/// Off the main thread: a large spreadsheet takes a moment and the window must stay alive.
#[tauri::command(async)]
fn docs_open(name: String, bytes: Vec<u8>, state: tauri::State<'_, LouisAppState>) -> Result<OpenedDocument, String> {
    open_document(&name, &bytes, &state)
}

/// Off the main thread: the first question opens the model and reads all opened documents.
#[tauri::command(async)]
fn docs_search(question: String, state: tauri::State<'_, LouisAppState>) -> Result<Vec<FoundDocument>, String> {
    find_documents(&question, &state)
}

#[tauri::command]
fn field3d_check_kiosk_role(role: Option<DeviceRole>, state: tauri::State<'_, LouisAppState>) -> Result<(), String> {
    check_field3d_role(role.unwrap_or(state.role))
}

pub fn run() {
    let state = LouisAppState::on_this_machine();
    // X-06: Spawn Single-Anchor loopback router (`127.0.0.1:8787`) on desktop startup.
    let _ = router_host::spawn_loopback_router_listener(
        router_host::ROUTER_LOOPBACK_PORT,
        Arc::clone(&state.router),
    );
    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            router_state,
            router_route_input,
            sql_validate,
            sql_execute,
            broadcast_privacy_epoch,
            lan_pair_check,
            set_surface_owner,
            studio_select_form,
            studio_check_manual_amount,
            studio_reverse_cdr_check,
            field3d_check_kiosk_role,
            docs_open,
            docs_search,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Louis Desktop application")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                rocm_exit_now_if_used(0);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic(path: &str) -> Vec<u8> {
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../SyntheticData/diag/docs").join(path)).unwrap()
    }

    #[test]
    fn a_question_in_words_finds_the_opened_documents() {
        let state = LouisAppState::default();
        for name in ["HB-PROGRESS_CLAIM-01.xlsx", "HB-PAYMENT_CERT-01.hwpx", "HB-CONTRACT-01.hwpx"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../SyntheticData/diag/docs/hanbit").join(name);
            if path.is_file() {
                open_document(name, &synthetic(&format!("hanbit/{name}")), &state).unwrap();
            }
        }
        let names = |question: &str| find_documents(question, &state).unwrap().into_iter().map(|found| (found.name, found.steps)).collect::<Vec<_>>();
        // The claim and its certificate carry the same number; the question names the kind that is wanted.
        let certificate = names("기성 청구 PC-HB-26-7451의 지급확인서");
        assert_eq!(certificate.first().map(|found| found.0.as_str()), Some("HB-PAYMENT_CERT-01.hwpx"), "{certificate:?}");
        let english = names("payment certificate for claim PC-HB-26-7451");
        assert_eq!(english.first(), certificate.first());
        assert_eq!(names("  "), []);
        assert!(find_documents("x", &LouisAppState { role: DeviceRole::CounterKiosk, ..LouisAppState::default() }).is_err());
    }

    /// A run of the harness: the app opens every document of `LOUIS_NN_ROOT`, then answers the questions of `LOUIS_NN_PLAN`,
    /// both as the screen does. One line for each question goes to `LOUIS_NN_OUT`.
    #[test]
    #[ignore = "a run of the harness"]
    fn answers_a_plan() {
        use std::io::Write;
        let at = |name: &str| std::path::PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set")));
        let lines = |file: &std::path::Path| -> Vec<serde_json::Value> {
            std::fs::read_to_string(file).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
        };
        let (root, state) = (at("LOUIS_NN_ROOT"), LouisAppState::on_this_machine());
        let mut ids = std::collections::HashMap::new();
        for document in lines(&root.join("manifest.jsonl")) {
            let (id, path) = (document["doc_id"].as_str().unwrap(), document["path"].as_str().unwrap());
            let name = path.rsplit('/').next().unwrap();
            open_document(name, &std::fs::read(root.join(path)).unwrap(), &state).unwrap_or_else(|e| panic!("{name}: {e}"));
            ids.insert(name.to_string(), id.to_string());
        }
        println!("[APP DOCS] {} documents opened", ids.len());
        let mut out = std::fs::File::create(at("LOUIS_NN_OUT")).unwrap();
        for question in lines(&at("LOUIS_NN_PLAN")) {
            let started = std::time::Instant::now();
            let found = find_documents(question["query"].as_str().unwrap(), &state).unwrap();
            let hits: Vec<_> = found.iter().map(|document| serde_json::json!({"doc_id": ids[&document.name], "rel_hop": document.steps})).collect();
            let row = serde_json::json!({"id": question["id"], "kind": "search", "arm": "app", "ok": true, "secs": started.elapsed().as_secs_f64(), "hits": hits});
            writeln!(out, "{row}").unwrap();
        }
        println!("[APP DOCS] questions answered");
    }

    #[test]
    fn a_document_opened_in_the_app_comes_back_with_its_fields() {
        let state = LouisAppState::default();
        let claim = open_document("claim.xlsx", &synthetic("hanbit/HB-PROGRESS_CLAIM-01.xlsx"), &state).unwrap();
        assert_eq!((claim.pack_code.as_str(), claim.related.len()), ("DOM-01", 0));
        let field = |doc: &OpenedDocument, name: &str| doc.fields.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
        assert_eq!(field(&claim, "contract_no").as_deref(), Some("CT-HB-2026-659"), "{:?}", claim.fields);
        assert_eq!(field(&claim, "claim_no").as_deref(), Some("PC-HB-26-7451"));
        // The certificate of the same claim is found by the claim's number.
        let certificate = open_document("certificate.hwpx", &synthetic("hanbit/HB-PAYMENT_CERT-01.hwpx"), &state).unwrap();
        assert_eq!(certificate.related, ["claim.xlsx"]);
        assert!(serde_json::to_string(&certificate).unwrap().contains("\"packCode\":\"DOM-01\""));

        assert!(open_document("photo.bmp", &[0, 1, 2], &state).unwrap_err().contains("photo.bmp"));
        assert!(open_document("huge.csv", &vec![b' '; MAX_DOCUMENT_BYTES + 1], &state).unwrap_err().contains("20MB"));
        let kiosk = LouisAppState { role: DeviceRole::CounterKiosk, ..LouisAppState::default() };
        assert!(open_document("claim.xlsx", &synthetic("hanbit/HB-PROGRESS_CLAIM-01.xlsx"), &kiosk).is_err());
    }

    #[test]
    fn a_government_id_does_not_reach_the_screen() {
        let table = "청구번호,MC-HB-26-1578\n피보험자,윤채원\n주민등록번호,900101-1234567\n진료기관,인하대학교병원\n청구금액,4800000\n실손 보험금 진료비 심사\n";
        let opened = open_document("claim.csv", table.as_bytes(), &LouisAppState::default()).unwrap();
        assert!(opened.personal_id_found, "{opened:?}");
        assert!(!format!("{opened:?}").contains("1234567"), "{opened:?}");
    }

    #[test]
    fn studio_and_field3d_tauri_commands_enforce_invariants() {
        let snapped = studio_select_form(
            OutputForm::ApprovalNotice,
            AgentVerdict::G2RejectContradictionLock,
            0,
            false,
        );
        assert_eq!(snapped.form, OutputForm::RejectNotice);
        assert!(snapped.overridden);

        let err = studio_check_manual_amount(80_000_000, 85_000_001, 5_000_000).unwrap_err();
        assert!(err.contains("G2BlockUnprovenEdit"));

        assert!(run_reverse_cdr_guard(
            "정상 문서",
            N2sfGrade::Classified,
            N2sfGrade::Open,
            Some("DECL-1".into()),
            0,
            true,
        )
        .is_err());
        assert!(run_reverse_cdr_guard(
            "순수 XML 재조립 완료",
            N2sfGrade::Sensitive,
            N2sfGrade::Open,
            Some("N2SF-2026-0812".into()),
            0,
            true,
        )
        .is_ok());

        assert!(check_field3d_role(DeviceRole::CounterKiosk)
            .unwrap_err()
            .to_ascii_lowercase()
            .contains("kiosk"));
        assert!(check_field3d_role(DeviceRole::PersonalPhone).is_ok());

        // X-06: sql_execute & lan_pair_check parity
        let st = LouisAppState::default();
        let ok = run_sql_execute("SELECT doc_id, amt_krw FROM docs_entities", &st);
        assert!(ok.ok);
        assert_eq!(ok.row_count, 2);
        assert!(ok.wrapped_sql.contains("vault_id = 'vault-default'"));

        let blocked = run_sql_execute("SELECT read_file('/etc/passwd'); DROP TABLE docs_entities", &st);
        assert!(!blocked.ok);
        assert_eq!(blocked.gate, Some(SqlGuardGate::G1SingleSelectOnly));

        assert!(check_lan_pair_addr("192.168.45.12:9999").allowed);
        assert!(!check_lan_pair_addr("8.8.8.8:9999").allowed);
    }
}
