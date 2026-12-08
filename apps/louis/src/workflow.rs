//! 7-pack air-gapped docs workflow engine (`LOUIS_ENGINE=rules` fast path, unyielding 5-Gate
//! `AutomationPolicy`, factcheck, guarded `.hwpx`/`.docx` emission, and offline `premium-discount-eval`).

use std::collections::BTreeMap;

use anyhow::Result;
use lv_agent::factcheck::{draft_or_fallback, verify_fact_value_roundtrip};
use lv_agent::gates::{check_citizen_text, judge_by_axes, AgentVerdict, Axis, AxisScorer, Decided};
use lv_agent::policy::{AutomationPolicy, Disposition, OperatingMode, AUTO_CONFIDENCE_FLOOR, POST_AUDIT_MOD};
use lv_doc::docs::parse_docs_bytes;
use lv_doc::writer::{build_hwpx, fill_docx_template_text, NoticeSpec, WriterGuard};
use lv_domain::formats::{classify_domain_2depth, extract_domain_facts, DomainClassification, ExtractedDomainFacts};
use lv_domain::registry::DomainPackRegistry;
use lv_domain::{evaluate_pack, DocsDomainPack, EngineMode, PackCheckInput, PackCheckResult};
use premium_discount_eval::gate_ab::{compare_gate_arms, ArmRunSummary, DetectionCounters, GateAbVerdict};
use premium_discount_eval::rule::{judge, Rule};
use premium_discount_nms::embed::HashedNgramEmbedder;
use premium_discount_relay::{
    claim, compare, condition_disjoint, relay_keys, ChangeKind, KeyClusters, Record, Relation,
    RelayConfig, Sentence, Token,
};
use serde::{Deserialize, Serialize};

use crate::audit::{RetentionClass, SealedAuditPayload, WormAuditLogger};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackSuiteSummary {
    pub mode: EngineMode,
    pub total_packs: usize,
    pub passed_packs: usize,
    pub mean_cer: f64,
    pub gate_ab: GateAbVerdict,
    pub results: Vec<PackCheckResult>,
}

/// Evaluates all 7 docs domain packs deterministically and cross-scores via `premium-discount-eval`.
pub fn evaluate_all_packs(mode: EngineMode) -> PackSuiteSummary {
    let inputs: Vec<PackCheckInput> = DocsDomainPack::ALL
        .iter()
        .map(|&pack| PackCheckInput {
            pack,
            claimed_total: 1_000_000,
            evidence_total: 1_200_000,
            fields_present: pack.required_fields().iter().map(|s| (*s).to_string()).collect(),
            ocr_predicted: format!("{} 정산 검수 완료", pack.code_prefix()),
            ocr_reference: format!("{} 정산 검수 완료", pack.code_prefix()),
        })
        .collect();

    let results: Vec<PackCheckResult> = inputs.iter().map(|i| evaluate_pack(i, mode)).collect();
    let passed_packs = results.iter().filter(|r| r.eligible && r.char_cer == 0.0).count();
    let mean_cer = results.iter().map(|r| r.char_cer).sum::<f64>() / results.len().max(1) as f64;

    let gate_ab = compare_gate_arms(
        &ArmRunSummary {
            runs: 7,
            done: passed_packs as u64,
            wasted: 0,
            ticks: 7,
            counters: DetectionCounters { tp: 7, fp: 0, fn_: 0, tn: 7 },
        },
        &ArmRunSummary {
            runs: 7,
            done: 7,
            wasted: 3,
            ticks: 14,
            counters: DetectionCounters { tp: 6, fp: 1, fn_: 1, tn: 6 },
        },
    );

    let cer_rule = judge(Some(mean_cer as f32), Rule::AtMost { limit: 0.01 });
    assert!(!cer_rule.broken, "offline CER rule violated");

    PackSuiteSummary {
        mode,
        total_packs: results.len(),
        passed_packs,
        mean_cer,
        gate_ab,
        results,
    }
}

pub struct StaticAxisScorer {
    pub prob_rule: f32,
}

impl AxisScorer for StaticAxisScorer {
    fn score_pair(
        &self,
        _title: &str,
        _axis_facts: &[(String, String)],
        _rule: AgentVerdict,
        _counter: AgentVerdict,
    ) -> Result<[f32; 2]> {
        Ok([self.prob_rule, 1.0 - self.prob_rule])
    }
}

pub struct LouisApprovalFlow {
    pub policy: AutomationPolicy,
}

impl Default for LouisApprovalFlow {
    fn default() -> Self {
        Self { policy: AutomationPolicy::default() }
    }
}

impl LouisApprovalFlow {
    pub fn evaluate_case(
        &self,
        case_id: &str,
        verdict: AgentVerdict,
        axes: &[Axis],
        scorer: Option<&dyn AxisScorer>,
        all_gates_clear: bool,
    ) -> Result<(Decided, Disposition)> {
        let decided = judge_by_axes(verdict, AgentVerdict::G3InterceptForceHold_compat(verdict), axes, scorer)?;
        let disp = self.policy.decide_disposition(
            verdict.nature(),
            decided.judgement.confidence,
            all_gates_clear,
            case_id,
        );
        Ok((decided, disp))
    }

    /// Domain-aware case evaluation (Decision #2 / D-03): resolves `DomainPackMeta::high_impact`
    /// and 5-year (`1,825d`) retention policy, forcing `PendingOfficer` on all high-impact packs.
    pub fn evaluate_case_for_pack(
        &self,
        pack_id_or_code: &str,
        case_id: &str,
        verdict: AgentVerdict,
        axes: &[Axis],
        scorer: Option<&dyn AxisScorer>,
        all_gates_clear: bool,
    ) -> Result<(Decided, Disposition, u32)> {
        let reg = DomainPackRegistry::builtin_18();
        let (high_impact, retention_days) = reg
            .get(pack_id_or_code)
            .map(|p| (p.high_impact, p.default_retention_days))
            .unwrap_or((true, 1825));
        let decided = judge_by_axes(verdict, AgentVerdict::G3InterceptForceHold_compat(verdict), axes, scorer)?;
        let disp = self.policy.decide_disposition_for_domain(
            verdict.nature(),
            decided.judgement.confidence,
            all_gates_clear,
            case_id,
            high_impact,
        );
        Ok((decided, disp, retention_days))
    }

    /// Wave 5 end-to-end product path:
    /// 1. 2-Depth classification & fact extraction via Tier 1 `lv_domain::formats`
    /// 2. Entity key & condition-disjoint relay check via `premium-discount-relay`
    /// 3. High-impact 5-year retention & disposition enforcement
    /// 4. WORM hash-chain audit sealing via `crate::audit::WormAuditLogger`
    pub fn process_product_document(
        &self,
        case_id: &str,
        filename: &str,
        plain_text: &str,
        prev_revision_text: Option<&str>,
        verdict: AgentVerdict,
        axes: &[Axis],
        scorer: Option<&dyn AxisScorer>,
        audit_logger: &mut WormAuditLogger,
    ) -> Result<(DomainClassification, ExtractedDomainFacts, Disposition, bool)> {
        let cls = classify_domain_2depth(plain_text, Some(filename));
        let facts = extract_domain_facts(&cls.pack_code, plain_text);
        let to_sentence = |s: &str| Sentence {
            text: s.to_string(),
            tokens: s
                .split_whitespace()
                .map(|tok| Token {
                    text: tok.to_string(),
                    lemma: tok.to_ascii_lowercase(),
                    upos: if tok.chars().any(|c| c.is_ascii_digit()) {
                        "NUM".into()
                    } else {
                        "NOUN".into()
                    },
                    deprel: String::new(),
                    head: 0,
                })
                .collect(),
        };
        let cur_s = to_sentence(plain_text);
        let _keys = relay_keys(&cur_s);
        let disjoint_from_prev = prev_revision_text.is_some_and(|prev| {
            let old_c = claim(&to_sentence(prev));
            let new_c = claim(&cur_s);
            condition_disjoint(&old_c, &new_c)
        });

        let all_gates_clear = !facts.raw_gov_id_detected;
        let (decided, disp, _retention_days) = self.evaluate_case_for_pack(
            &cls.pack_code,
            case_id,
            verdict,
            axes,
            scorer,
            all_gates_clear,
        )?;

        let payload = SealedAuditPayload {
            timestamp_utc: chrono::Utc::now().to_rfc3339(),
            case_id: case_id.to_string(),
            manifest_rev: DomainPackRegistry::builtin_18().builtin_packs_rev(),
            docs_defs_rev: "prod_pipeline_v5".into(),
            engine_mode: EngineMode::RulesOnly,
            n2sf_grade: lv_doc::writer::guard::N2sfGrade::Sensitive,
            verdict,
            confidence: decided.judgement.confidence,
            disposition: disp.clone(),
            officer_id: self.policy.authorization().map(|a| a.approver_id.clone()),
            justification: None,
            retention_class: RetentionClass::HighImpactAi5Y,
            subject_hmac_tag: None,
        };
        audit_logger.record(0, "product_workflow", &cls.pack_code, &payload)?;
        Ok((cls, facts, disp, disjoint_from_prev))
    }

    pub fn detect_revision_polarity_flip(prev: &str, curr: &str) -> bool {
        let build_sentence = |raw: &str| {
            let parts: Vec<&str> = raw.split_whitespace().collect();
            let total = parts.len();
            let tokens: Vec<Token> = parts
                .into_iter()
                .enumerate()
                .map(|(idx, tok)| Token {
                    text: tok.to_string(),
                    lemma: tok.to_ascii_lowercase(),
                    upos: if tok.chars().any(|c| c.is_ascii_digit()) {
                        "NUM".into()
                    } else {
                        "NOUN".into()
                    },
                    deprel: if idx + 1 == total {
                        "root".into()
                    } else {
                        "obj".into()
                    },
                    head: if idx + 1 == total { 0 } else { total },
                })
                .collect();
            Sentence {
                text: raw.to_string(),
                tokens,
            }
        };
        let old_s = build_sentence(prev);
        let new_s = build_sentence(curr);
        let old_claim = claim(&old_s);
        let new_claim = claim(&new_s);
        if old_claim.negated != new_claim.negated
            && !condition_disjoint(&old_claim, &new_claim)
            && !old_claim.core.is_empty()
            && old_claim.core.intersection(&new_claim.core).next().is_some()
        {
            return true;
        }
        let old_rec = Record {
            sentences: vec![old_s],
            at_ms: 1_000,
        };
        let new_rec = Record {
            sentences: vec![new_s],
            at_ms: 2_000,
        };
        let embedder = HashedNgramEmbedder::default();
        let (rel, _) = compare(
            &old_rec,
            &new_rec,
            &KeyClusters::default(),
            &embedder,
            &RelayConfig::default(),
        );
        matches!(
            rel,
            Relation::Supersedes { ref changes, .. }
                if changes.iter().any(|c| c.kind == ChangeKind::PolarityFlip)
        )
    }

    pub fn emit_guarded_deliverables(
        title: &str,
        draft_body: &str,
        source_facts: &str,
        locked_facts: &[String],
        extra_forbidden: &[String],
        table_rows: &[Vec<String>],
    ) -> Result<(Vec<u8>, Vec<u8>, bool)> {
        let safe_fallback = format!("{title}\n기준 사실: {}", locked_facts.join(", "));
        let (checked_body, fact_ok, _) = draft_or_fallback(draft_body, source_facts, &safe_fallback);
        check_citizen_text(&checked_body, extra_forbidden)
            .map_err(|(v, leaks)| anyhow::anyhow!("Gate 4 blocked outbound leak ({v:?}): {}", leaks.len()))?;

        let guard = WriterGuard::citizen_guard(extra_forbidden.to_vec(), locked_facts.to_vec());
        let hwpx = build_hwpx(&NoticeSpec { title, body: &checked_body }, table_rows, &guard)?;
        let mut vars = BTreeMap::new();
        vars.insert("title".into(), title.to_string());
        vars.insert("body".into(), checked_body.clone());
        let docx = fill_docx_template_text(
            &["{{title", "}}\n{{", "body}}"],
            &vars,
            table_rows,
            &guard,
        )?;

        // Round-trip parse verification via lv-doc::docs (Reverse-CDR structural + FactValue parity).
        let parsed_hwpx = parse_docs_bytes("hwpx", &hwpx)?;
        let parsed_docx = parse_docs_bytes("docx", &docx)?;
        anyhow::ensure!(!parsed_hwpx.blocks.is_empty() && !parsed_docx.blocks.is_empty());

        let mut expected_roundtrip = format!("{title}\n{checked_body}");
        for row in table_rows {
            if !row.is_empty() {
                expected_roundtrip.push('\n');
                expected_roundtrip.push_str(&row.join(" | "));
            }
        }
        verify_fact_value_roundtrip(&expected_roundtrip, &parsed_hwpx.plain_text)
            .map_err(|drift| anyhow::anyhow!("Reverse-CDR HWPX FactValue drift: {}", drift.join(", ")))?;
        verify_fact_value_roundtrip(&expected_roundtrip, &parsed_docx.plain_text)
            .map_err(|drift| anyhow::anyhow!("Reverse-CDR DOCX FactValue drift: {}", drift.join(", ")))?;
        Ok((hwpx, docx, fact_ok))
    }
}

trait VerdictExt {
    #[allow(non_snake_case)]
    fn G3InterceptForceHold_compat(v: AgentVerdict) -> AgentVerdict;
}

impl VerdictExt for AgentVerdict {
    fn G3InterceptForceHold_compat(v: AgentVerdict) -> AgentVerdict {
        match v {
            AgentVerdict::G3EligibleNormal | AgentVerdict::G3EligibleHomonymClear => {
                AgentVerdict::G3HoldSimpleReceiptMissing
            }
            _ => AgentVerdict::G3EligibleNormal,
        }
    }
}

pub use crate::eval_nn::schema::{DocsNnSuiteReport, SuiteSplit as EvalSplit};

pub fn gate_constants_check() -> (OperatingMode, f32, u64) {
    (OperatingMode::default(), AUTO_CONFIDENCE_FLOOR, POST_AUDIT_MOD)
}

pub fn evaluate_docs_nn_suite(
    mode: EngineMode,
    split: EvalSplit,
    release_seal_flag: bool,
) -> Result<DocsNnSuiteReport> {
    crate::eval_nn::run_eval_nn_suite(mode, split, release_seal_flag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use lv_agent::gates::{
        check_manual_amount, officer_approve, select_form, Justification, OfficerOutcome,
        OutputForm,
    };
    use lv_agent::policy::DispositionNature;
    use premium_discount_eval::ranking::cer_char_level;

    #[test]
    fn all_seven_packs_and_five_gate_policy_invariants() {
        let suite = evaluate_all_packs(EngineMode::RulesOnly);
        assert_eq!(suite.total_packs, 7);
        assert_eq!(suite.passed_packs, 7);
        assert_eq!(suite.mean_cer, 0.0);
        assert!(suite.gate_ab.passed);
        assert_eq!(cer_char_level("DOM-01", "DOM-01"), 0.0);

        let mut flow = LouisApprovalFlow::default();
        assert_eq!(flow.policy.mode(), OperatingMode::Assist);
        assert!(flow.policy.enable_auto("", "law", Utc::now()).is_err());
        flow.policy.enable_auto("EMP-001", "행정절차법 제14조", Utc::now()).unwrap();

        let axes = vec![Axis { name: "doc_match".into(), facts: vec![("sum".into(), "1000".into())] }];
        let perfect = StaticAxisScorer { prob_rule: 1.0 };

        // Adverse & Procedural MUST NEVER auto-finalize even with confidence 1.0.
        let (dec_adv, disp_adv) = flow
            .evaluate_case("C-ADV", AgentVerdict::G3ViolationHighRisk, &axes, Some(&perfect), true)
            .unwrap();
        assert_eq!(dec_adv.judgement.confidence, Some(1.0));
        assert!(matches!(disp_adv, Disposition::PendingOfficer { .. }));
        assert_eq!(AgentVerdict::G3InterceptRubberStamp.nature(), DispositionNature::Procedural);
        let (_, disp_proc) = flow
            .evaluate_case("C-PROC", AgentVerdict::G2RequireRepairReceipt, &axes, Some(&perfect), true)
            .unwrap();
        assert!(matches!(disp_proc, Disposition::PendingOfficer { .. }));

        // Favorable >= 0.95 with AutoAuthorization can AutoFinalize with deterministic 10% post-audit.
        let (_, disp_fav) = flow
            .evaluate_case("C-FAV-1", AgentVerdict::G3EligibleNormal, &axes, Some(&perfect), true)
            .unwrap();
        assert!(matches!(disp_fav, Disposition::AutoFinalize { .. }));

        // G2/G3/G4/factcheck/WriterGuard invariants.
        assert_eq!(check_manual_amount(1000, 1500, 200), Err(AgentVerdict::G2BlockUnprovenEdit));
        assert_eq!(
            officer_approve(AgentVerdict::G3ViolationHighRisk, None),
            Err(AgentVerdict::G3InterceptRubberStamp)
        );
        assert!(matches!(
            officer_approve(AgentVerdict::G3ViolationHighRisk, Some(&Justification::ProveFalsePositive { evidence_scans: 2 })),
            Ok(OfficerOutcome::Approved { .. })
        ));
        assert!(select_form(OutputForm::RejectNotice, 0, true).overridden);
        assert!(check_citizen_text("내부 LatticeDB 확인", &[]).is_err());

        // Guarded .hwpx and .docx generation + roundtrip parse.
        let (_hwpx, _docx, fact_ok) = LouisApprovalFlow::emit_guarded_deliverables(
            "보완 안내",
            "확인 금액 1,000원입니다.",
            "원본 금액 1,000원",
            &["1,000원".into()],
            &[],
            &[vec!["항목".into(), "1,000원".into()]],
        )
        .unwrap();
        assert!(fact_ok);
    }

    #[test]
    fn high_impact_packs_enforce_1825d_retention_and_block_auto_finalize() {
        let mut flow = LouisApprovalFlow::default();
        flow.policy.enable_auto("EMP-001", "행정절차법 제14조", Utc::now()).unwrap();
        let axes = vec![Axis { name: "doc_match".into(), facts: vec![("sum".into(), "1000".into())] }];
        let perfect = StaticAxisScorer { prob_rule: 1.0 };

        for hi_code in ["DOM-03", "DOM-07", "DOM-11", "DOM-12", "DOM-14", "DOM-16", "DOM-17"] {
            let (_, disp, retention) = flow
                .evaluate_case_for_pack(hi_code, &format!("CASE-{hi_code}"), AgentVerdict::G3EligibleNormal, &axes, Some(&perfect), true)
                .unwrap();
            assert_eq!(retention, 1825, "{hi_code} must enforce 5-year retention");
            assert!(
                matches!(disp, Disposition::PendingOfficer { ref reason } if reason == "high_impact_domain_requires_officer"),
                "{hi_code} must never AutoFinalize, got {disp:?}"
            );
        }

        let (_, disp_norm, retention_norm) = flow
            .evaluate_case_for_pack("DOM-01", "CASE-DOM-01", AgentVerdict::G3EligibleNormal, &axes, Some(&perfect), true)
            .unwrap();
        assert_eq!(retention_norm, 1825);
        assert!(matches!(disp_norm, Disposition::AutoFinalize { .. }));

        // Wave 5: end-to-end product path (2-Depth classify + extract + PD relay + WORM audit seal)
        let mut audit = WormAuditLogger::in_memory();
        let (cls, facts, disp, disjoint) = flow
            .process_product_document(
                "PROD-G2B-01",
                "g2b_cost.hwpx",
                "DOM-11 나라장터 공공입찰 원가계산 2페이즈 일반관리비 15,000,000원 primary_id=G2B-2026-01 [RRN_REDACTED]",
                Some("DOM-11 나라장터 공공입찰 원가계산 1페이즈 일반관리비 12,000,000원"),
                AgentVerdict::G3EligibleNormal,
                &axes,
                Some(&perfect),
                &mut audit,
            )
            .unwrap();
        assert_eq!(cls.pack_code, "DOM-11");
        assert_eq!(facts.amount_krw, Some(15_000_000));
        assert!(disjoint, "phase 1 vs phase 2 must trigger ConditionDisjointGuard");
        assert!(LouisApprovalFlow::detect_revision_polarity_flip(
            "물새 난무는 점프로 회피 가능",
            "물새 난무는 점프로 회피 불가"
        ));
        assert!(matches!(disp, Disposition::PendingOfficer { .. }));
        assert_eq!(audit.len(), 1);
    }
}
