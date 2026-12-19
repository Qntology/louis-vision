//! Strict organization-distillation export policy.
//!
//! General document declassification remains in `sec_eng_mro_hr`; OrgXSD has a
//! narrower policy and must not accidentally reuse the more permissive helper.

pub use premium_discount_schema::{
    evaluate_org_export, OrgExportContext, OrgExportDecision, N2sfGrade,
};

pub fn evaluate_org_distillation_export(ctx: &OrgExportContext) -> OrgExportDecision {
    evaluate_org_export(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(source: N2sfGrade, target: N2sfGrade) -> OrgExportContext {
        OrgExportContext {
            source,
            target,
            declassification_approved: true,
            cdr_sanitized: true,
            deterministic_guard_passed: true,
            cohort_size: 20,
            dp_applied: true,
            covert_channel_found: false,
        }
    }

    #[test]
    fn classified_never_leaves_even_with_general_declassification_approval() {
        assert_eq!(
            evaluate_org_distillation_export(&context(N2sfGrade::Classified, N2sfGrade::Open)),
            OrgExportDecision::BlockClassifiedExport
        );
        assert_eq!(
            evaluate_org_distillation_export(&context(
                N2sfGrade::Classified,
                N2sfGrade::Sensitive
            )),
            OrgExportDecision::BlockClassifiedExport
        );
        assert_eq!(
            evaluate_org_distillation_export(&context(
                N2sfGrade::Classified,
                N2sfGrade::Classified
            )),
            OrgExportDecision::Allow
        );
    }

    #[test]
    fn sensitive_to_open_requires_every_control() {
        let mut ctx = context(N2sfGrade::Sensitive, N2sfGrade::Open);
        assert_eq!(evaluate_org_distillation_export(&ctx), OrgExportDecision::Allow);
        ctx.cdr_sanitized = false;
        assert_eq!(
            evaluate_org_distillation_export(&ctx),
            OrgExportDecision::BlockMissingCdr
        );
        ctx.cdr_sanitized = true;
        ctx.deterministic_guard_passed = false;
        assert_eq!(
            evaluate_org_distillation_export(&ctx),
            OrgExportDecision::BlockDeterministicGuard
        );
        ctx.deterministic_guard_passed = true;
        ctx.dp_applied = false;
        assert_eq!(
            evaluate_org_distillation_export(&ctx),
            OrgExportDecision::BlockMissingDp
        );
    }
}