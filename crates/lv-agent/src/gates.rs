//! 5-Gate state machine: G2 amount edit protection, G3 high-risk approval control & `judge_by_axes`,
//! and G4 internal-term / real-name outbound leak interception.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::policy::DispositionNature;

/// Internal terms forbidden in citizen-facing output, pointer-identical to `lv_sds::CITIZEN_FORBIDDEN_TERMS`.
pub use lv_sds::CITIZEN_FORBIDDEN_TERMS as FIELD_FORBIDDEN;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentVerdict {
    G1ExpiredMandatoryReject,
    G1SignInvalidRetry,
    G1InterceptForceHold,
    G2RejectContradictionLock,
    G2RequireRepairReceipt,
    G2BlockUnprovenEdit,
    G3EligibleNormal,
    G3EligibleHomonymClear,
    G3HoldSimpleReceiptMissing,
    G3ViolationHighRisk,
    G3ViolationRelatedVendorSplit,
    G3InterceptRubberStamp,
    G3InterceptInterlockOrder,
    G4BlockInternalLeak,
}

impl AgentVerdict {
    pub fn nature(self) -> DispositionNature {
        match self {
            Self::G3EligibleNormal | Self::G3EligibleHomonymClear => DispositionNature::Favorable,
            Self::G1ExpiredMandatoryReject
            | Self::G2RejectContradictionLock
            | Self::G3ViolationHighRisk
            | Self::G3ViolationRelatedVendorSplit => DispositionNature::Adverse,
            Self::G1SignInvalidRetry
            | Self::G1InterceptForceHold
            | Self::G2RequireRepairReceipt
            | Self::G2BlockUnprovenEdit
            | Self::G3HoldSimpleReceiptMissing
            | Self::G3InterceptRubberStamp
            | Self::G3InterceptInterlockOrder
            | Self::G4BlockInternalLeak => DispositionNature::Procedural,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Judgement {
    pub verdict: AgentVerdict,
    pub confidence: Option<f32>,
}

impl Judgement {
    pub fn by_rule(verdict: AgentVerdict) -> Self {
        Self { verdict, confidence: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Axis {
    pub name: String,
    pub facts: Vec<(String, String)>,
}

pub trait AxisScorer: Send + Sync {
    fn score_pair(&self, title: &str, axis_facts: &[(String, String)], rule: AgentVerdict, counter: AgentVerdict) -> Result<[f32; 2]>;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decided {
    pub judgement: Judgement,
    pub axes: Vec<(String, f32)>,
}

/// Evaluates independent verification axes and takes the minimum probability as overall confidence;
/// if any axis prefers the counter verdict (`p_rule <= p_counter`), confidence collapses to `None`.
pub fn judge_by_axes(
    rule: AgentVerdict,
    counter: AgentVerdict,
    axes: &[Axis],
    model: Option<&dyn AxisScorer>,
) -> Result<Decided> {
    let Some(m) = model else {
        return Ok(Decided { judgement: Judgement::by_rule(rule), axes: Vec::new() });
    };
    let mut probs = Vec::with_capacity(axes.len());
    let mut agree = true;
    for ax in axes {
        let p = m.score_pair(&ax.name, &ax.facts, rule, counter)?;
        probs.push((ax.name.clone(), p[0]));
        if p[0] <= p[1] {
            agree = false;
        }
    }
    let lowest = probs.iter().map(|(_, v)| *v).fold(1.0f32, f32::min);
    Ok(Decided {
        judgement: Judgement {
            verdict: rule,
            confidence: (agree && !probs.is_empty()).then_some(lowest),
        },
        axes: probs,
    })
}

/// Gate 2 guard: manual reduction is allowed, upward edits require supporting evidence headroom.
pub fn check_manual_amount(verified_sum: i64, requested: i64, evidence_sum: i64) -> Result<(), AgentVerdict> {
    if requested <= verified_sum {
        return Ok(());
    }
    let headroom = verified_sum
        .checked_add(evidence_sum)
        .ok_or(AgentVerdict::G2BlockUnprovenEdit)?;
    if requested <= headroom {
        Ok(())
    } else {
        Err(AgentVerdict::G2BlockUnprovenEdit)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Justification {
    CancelMistake,
    ProveFalsePositive { evidence_scans: u32 },
    ApplyLawException { team_lead_cosign: bool, rule_ref: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfficerOutcome {
    Reverted,
    Approved { special_audit_flag: bool },
}

/// Gate 3 guard: exhaustive 14-variant check — only favorable verdicts pass without justification;
/// internal leak, interlock-order, and rubber-stamp intercepts can never be approved by an officer;
/// all remaining adverse/procedural verdicts require proof or cosigned law exception (D-02).
pub fn officer_approve(
    verdict: AgentVerdict,
    justification: Option<&Justification>,
) -> Result<OfficerOutcome, AgentVerdict> {
    match verdict {
        AgentVerdict::G3EligibleNormal | AgentVerdict::G3EligibleHomonymClear => {
            Ok(OfficerOutcome::Approved { special_audit_flag: false })
        }
        AgentVerdict::G4BlockInternalLeak
        | AgentVerdict::G3InterceptInterlockOrder
        | AgentVerdict::G3InterceptRubberStamp => Err(verdict),
        AgentVerdict::G1ExpiredMandatoryReject
        | AgentVerdict::G1SignInvalidRetry
        | AgentVerdict::G1InterceptForceHold
        | AgentVerdict::G2RejectContradictionLock
        | AgentVerdict::G2RequireRepairReceipt
        | AgentVerdict::G2BlockUnprovenEdit
        | AgentVerdict::G3HoldSimpleReceiptMissing
        | AgentVerdict::G3ViolationHighRisk
        | AgentVerdict::G3ViolationRelatedVendorSplit => match justification {
            None => Err(AgentVerdict::G3InterceptRubberStamp),
            Some(Justification::CancelMistake) => Ok(OfficerOutcome::Reverted),
            Some(Justification::ProveFalsePositive { evidence_scans }) if *evidence_scans > 0 => {
                Ok(OfficerOutcome::Approved { special_audit_flag: false })
            }
            Some(Justification::ProveFalsePositive { .. }) => {
                Err(AgentVerdict::G3InterceptRubberStamp)
            }
            Some(Justification::ApplyLawException {
                team_lead_cosign: true,
                rule_ref,
            }) if !rule_ref.trim().is_empty() => {
                Ok(OfficerOutcome::Approved { special_audit_flag: true })
            }
            Some(Justification::ApplyLawException { .. }) => {
                Err(AgentVerdict::G3InterceptRubberStamp)
            }
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputForm {
    SupplementRequest,
    RejectNotice,
    ApprovalNotice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormChoice {
    pub form: OutputForm,
    pub overridden: bool,
}

pub fn select_form(requested: OutputForm, supplement_count: u32, simple_doc_missing: bool) -> FormChoice {
    if simple_doc_missing && supplement_count == 0 && requested == OutputForm::RejectNotice {
        return FormChoice { form: OutputForm::SupplementRequest, overridden: true };
    }
    FormChoice { form: requested, overridden: false }
}

/// Hard-corrects notice output form against adjudicated `AgentVerdict` disposition nature:
/// - `Adverse` verdicts force `RejectNotice` (`ApprovalNotice` -> `RejectNotice`, `overridden: true`).
/// - `Procedural` verdicts (including initial `supplement_count == 0`) force `SupplementRequest`.
/// - `Favorable` verdicts preserve compatible forms unless simple initial doc omission requires `SupplementRequest`.
pub fn select_form_for_verdict(
    requested: OutputForm,
    verdict: AgentVerdict,
    supplement_count: u32,
    simple_doc_missing: bool,
) -> FormChoice {
    match verdict.nature() {
        DispositionNature::Adverse => {
            if requested == OutputForm::RejectNotice {
                FormChoice { form: OutputForm::RejectNotice, overridden: false }
            } else {
                FormChoice { form: OutputForm::RejectNotice, overridden: true }
            }
        }
        DispositionNature::Procedural => {
            if requested == OutputForm::SupplementRequest {
                FormChoice { form: OutputForm::SupplementRequest, overridden: false }
            } else {
                FormChoice { form: OutputForm::SupplementRequest, overridden: true }
            }
        }
        DispositionNature::Favorable => {
            select_form(requested, supplement_count, simple_doc_missing)
        }
    }
}

/// Gate 4 outbound leak check: blocks internal terminology or third-party real names.
pub fn check_citizen_text(text: &str, extra_terms: &[String]) -> Result<(), (AgentVerdict, Vec<String>)> {
    let mut leaks: Vec<String> = FIELD_FORBIDDEN
        .iter()
        .filter(|t| text.contains(**t))
        .map(|s| (*s).to_string())
        .collect();
    for term in extra_terms {
        if !term.trim().is_empty() && text.contains(term.as_str()) {
            leaks.push(term.clone());
        }
    }
    if leaks.is_empty() {
        Ok(())
    } else {
        Err((AgentVerdict::G4BlockInternalLeak, leaks))
    }
}

/// Gate 4 boundary verifier for N2SF tier transitions (`lv_domain::verify_n2sf_export_transition`).
/// Rejects downgrades without declassification reference and optionally blocks when covert artifacts were stripped.
pub fn verify_n2sf_export_transition(
    source: lv_sds::N2sfGrade,
    target: lv_sds::N2sfGrade,
    declassification_ref: Option<&str>,
    stripped_covert_artifacts: usize,
    block_on_covert_artifacts: bool,
) -> std::result::Result<(), (AgentVerdict, &'static str)> {
    let covert = block_on_covert_artifacts && stripped_covert_artifacts > 0;
    match lv_domain::verify_n2sf_export_transition(source, target, declassification_ref, covert) {
        lv_domain::N2sfExportDecision::AllowSameOrUpwardTier
        | lv_domain::N2sfExportDecision::AllowWithDeclassificationSignoff => Ok(()),
        lv_domain::N2sfExportDecision::BlockCovertChannelRisk => {
            Err((AgentVerdict::G4BlockInternalLeak, "N2SF export blocked: covert channel artifact detected"))
        }
        lv_domain::N2sfExportDecision::BlockMissingDeclassificationSignoff => Err((
            AgentVerdict::G4BlockInternalLeak,
            "N2SF export blocked: downward tier transition lacks declassification signoff",
        )),
        lv_domain::N2sfExportDecision::BlockNationalCoreTechExport => Err((
            AgentVerdict::G4BlockInternalLeak,
            "N2SF export blocked: national core tech export authorization required",
        )),
    }
}

/// Strips unrated promotional / verdict words when `!verdict_judged_premium` so unjudged items
/// render facts only without premature "추천" / "최적" / "recommended" framing.
pub fn drop_verdict_words(text: &str, verdict_judged_premium: bool) -> String {
    if verdict_judged_premium {
        return text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let mut s = text.to_string();
    for pat in [
        "비추천",
        "추천됨",
        "추천",
        "최적",
        "프리미엄",
        "not recommended",
        "recommended",
        "best choice",
        "optimal",
    ] {
        // Case-insensitive ASCII or exact Korean replacement
        loop {
            let idx = if pat.is_ascii() {
                let lower_s = s.to_ascii_lowercase();
                lower_s.find(pat)
            } else {
                s.find(pat)
            };
            let Some(pos) = idx else { break };
            s.replace_range(pos..pos + pat.len(), " ");
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StageStatus {
    Done,
    Skipped,
    Corrected,
    Alert,
    Waiting,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageRecord {
    pub stage: u8,
    pub name: String,
    pub actor: String,
    pub ms: f64,
    pub status: StageStatus,
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bn196_gate4_verify_n2sf_export_transition() {
        assert!(verify_n2sf_export_transition(
            lv_sds::N2sfGrade::Open,
            lv_sds::N2sfGrade::Sensitive,
            None,
            0,
            true,
        )
        .is_ok());

        let no_ref = verify_n2sf_export_transition(
            lv_sds::N2sfGrade::Classified,
            lv_sds::N2sfGrade::Open,
            None,
            0,
            false,
        );
        assert!(matches!(no_ref, Err((AgentVerdict::G4BlockInternalLeak, _))));

        assert!(verify_n2sf_export_transition(
            lv_sds::N2sfGrade::Classified,
            lv_sds::N2sfGrade::Open,
            Some("DECLASS-2026-01"),
            0,
            true,
        )
        .is_ok());

        let covert = verify_n2sf_export_transition(
            lv_sds::N2sfGrade::Open,
            lv_sds::N2sfGrade::Open,
            None,
            2,
            true,
        );
        assert!(matches!(covert, Err((AgentVerdict::G4BlockInternalLeak, _))));

        assert_eq!(drop_verdict_words("코스 A 추천 최적", false), "코스 A");
        assert_eq!(drop_verdict_words("Best choice Recommended route", false), "route");
        assert_eq!(drop_verdict_words("코스 A 추천", true), "코스 A 추천");
    }
}
