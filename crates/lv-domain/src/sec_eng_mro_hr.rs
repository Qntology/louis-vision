//! Core tech IP security (N2SF), ECN/BOM engineering change, defense 3D MRO, and HR blind privacy (`DOM-14..17`).

use lv_sds::N2sfGrade;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpPatentSecCheckInput {
    pub hidden_prompt_or_zero_pt_text_found: bool,
    pub external_beacon_url_found: bool,
    pub detected_grade: N2sfGrade,
    pub target_zone_grade: N2sfGrade,
    pub is_national_core_tech_79: bool,
    pub motie_export_or_prior_filing_no: Option<String>,
    pub security_officer_cosigned: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngEcnBomCheckInput {
    pub title_block_recalled_count: u32,
    pub ecn_or_moc_no: Option<String>,
    pub ecn_status_approved: bool,
    pub scanned_drawing_is_latest_rev: bool,
    pub signer_sector_authorized: bool,
    pub proposed_param_value: f64,
    pub design_safety_limit: f64,
    pub drawing_symbol_tag_count: u32,
    pub bom_active_line_qty_sum: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefenseMroCheckInput {
    pub interlock_out_of_order_attempted: bool,
    pub plaque_effective_px_per_mm: f32,
    pub scanned_part_no_matches_baseline: bool,
    pub approved_ecp_or_waiver_no: Option<String>,
    pub coc_certificate_verified: bool,
    pub measured_torque_within_spec: bool,
    pub safety_interlock_complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HiringAuditProfile {
    Standard,
    PublicBlindStrict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HrPrivacyCheckInput {
    pub art4_3_prohibited_field_count: u32,
    pub career_claimed_days: u32,
    pub career_cert_days_verified: u32,
    pub profile: HiringAuditProfile,
    pub blind_school_age_gender_leak_count: u32,
    pub is_disciplinary_or_rejection_action: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum N2sfExportDecision {
    AllowSameOrUpwardTier,
    AllowWithDeclassificationSignoff,
    BlockCovertChannelRisk,
    BlockMissingDeclassificationSignoff,
    BlockNationalCoreTechExport,
}

impl N2sfExportDecision {
    pub fn is_allowed(self) -> bool {
        matches!(
            self,
            Self::AllowSameOrUpwardTier | Self::AllowWithDeclassificationSignoff
        )
    }
}

/// BN-196 L5 Pure Export Blocker: enforces strict N2SF zone boundary crossing rules.
/// Downgrading (`source > target`) is blocked unless a non-empty declassification reference
/// is provided, and covert channels (hidden prompt / 0pt text / external beacon) are always blocked.
pub fn verify_n2sf_export_transition(
    source: N2sfGrade,
    target: N2sfGrade,
    declassification_ref: Option<&str>,
    covert_channel_detected: bool,
) -> N2sfExportDecision {
    if covert_channel_detected {
        return N2sfExportDecision::BlockCovertChannelRisk;
    }
    if source > target {
        let has_ref = declassification_ref.is_some_and(|s| !s.trim().is_empty());
        if has_ref {
            N2sfExportDecision::AllowWithDeclassificationSignoff
        } else {
            N2sfExportDecision::BlockMissingDeclassificationSignoff
        }
    } else {
        N2sfExportDecision::AllowSameOrUpwardTier
    }
}

/// Evaluates `IpPatentSecCheckInput` against BN-196 L5 zone transitions and National Core Tech export controls.
pub fn check_ip_patent_sec_transition(input: &IpPatentSecCheckInput) -> N2sfExportDecision {
    let covert = input.hidden_prompt_or_zero_pt_text_found || input.external_beacon_url_found;
    if covert {
        return N2sfExportDecision::BlockCovertChannelRisk;
    }
    if input.is_national_core_tech_79 && input.detected_grade > input.target_zone_grade {
        let has_motie = input
            .motie_export_or_prior_filing_no
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        if !(has_motie && input.security_officer_cosigned) {
            return N2sfExportDecision::BlockNationalCoreTechExport;
        }
        return N2sfExportDecision::AllowWithDeclassificationSignoff;
    }
    let signoff = input
        .motie_export_or_prior_filing_no
        .as_deref()
        .filter(|_| input.security_officer_cosigned);
    verify_n2sf_export_transition(input.detected_grade, input.target_zone_grade, signoff, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bn196_l5_export_blocks_downgrade_and_covert_channels() {
        assert_eq!(
            verify_n2sf_export_transition(N2sfGrade::Sensitive, N2sfGrade::Sensitive, None, false),
            N2sfExportDecision::AllowSameOrUpwardTier
        );
        assert_eq!(
            verify_n2sf_export_transition(N2sfGrade::Classified, N2sfGrade::Open, None, false),
            N2sfExportDecision::BlockMissingDeclassificationSignoff
        );
        assert_eq!(
            verify_n2sf_export_transition(N2sfGrade::Classified, N2sfGrade::Open, Some("  "), false),
            N2sfExportDecision::BlockMissingDeclassificationSignoff
        );
        assert_eq!(
            verify_n2sf_export_transition(
                N2sfGrade::Classified,
                N2sfGrade::Open,
                Some("DEC-2026-0091"),
                false,
            ),
            N2sfExportDecision::AllowWithDeclassificationSignoff
        );
        assert_eq!(
            verify_n2sf_export_transition(N2sfGrade::Open, N2sfGrade::Open, None, true),
            N2sfExportDecision::BlockCovertChannelRisk
        );

        let nct_blocked = IpPatentSecCheckInput {
            hidden_prompt_or_zero_pt_text_found: false,
            external_beacon_url_found: false,
            detected_grade: N2sfGrade::Classified,
            target_zone_grade: N2sfGrade::Open,
            is_national_core_tech_79: true,
            motie_export_or_prior_filing_no: Some("MOTIE-2026-11".into()),
            security_officer_cosigned: false,
        };
        assert_eq!(
            check_ip_patent_sec_transition(&nct_blocked),
            N2sfExportDecision::BlockNationalCoreTechExport
        );
        let nct_allowed = IpPatentSecCheckInput {
            security_officer_cosigned: true,
            ..nct_blocked
        };
        assert_eq!(
            check_ip_patent_sec_transition(&nct_allowed),
            N2sfExportDecision::AllowWithDeclassificationSignoff
        );
    }
}
