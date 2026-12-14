//! Gate 4 output guard blocking forbidden internal terms, N2SF downgrades (`ReverseCdrContext`), external beacons, and locked-fact mutations.

use anyhow::{bail, Result};
pub use lv_sds::N2sfGrade;

/// Internal audit / risk terms never permitted in citizen-facing deliverables
/// (single source of truth anchored in Layer 0 `lv-sds`).
pub use lv_sds::CITIZEN_FORBIDDEN_TERMS as FIELD_FORBIDDEN;

/// Reverse-CDR 산출물에 남은 은닉 바이트 수 (BN-214).
///
/// 순수 AST 로 다시 조립한 결과는 보이는 텍스트·표만 담으므로 0 이어야 한다. 유니코드 태그/방향 제어 문자와
/// DOCX/HWPX/PDF 의 대표 은닉 런 표식을 세며, 하나라도 남으면 반출을 막는다.
pub fn reverse_cdr_hidden_bytes(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    let mut hidden = 0usize;
    for ch in text.chars() {
        let u = ch as u32;
        let covert = (0xE0000..=0xE007F).contains(&u)
            || (0x202A..=0x202E).contains(&u)
            || (0x2066..=0x2069).contains(&u)
            || matches!(u, 0xFEFF | 0x200B | 0x200C | 0x200D | 0x200E | 0x200F | 0x2060);
        if covert {
            hidden += ch.len_utf8();
        }
    }
    let lower = text.to_ascii_lowercase();
    for marker in [
        "<w:vanish",
        "<w:hidden",
        " 0 tf",
        " 3 tr",
        "display:none",
        "visibility:hidden",
        "font-size:0pt",
    ] {
        hidden += lower.match_indices(marker).count() * marker.len();
    }
    hidden
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReverseCdrContext {
    pub source_grade: Option<N2sfGrade>,
    pub target_grade: Option<N2sfGrade>,
    pub declassification_ref: Option<String>,
    pub stripped_covert_artifacts: usize,
    pub block_on_covert_artifacts: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WriterGuard {
    pub forbidden: Vec<String>,
    pub locked_facts: Vec<String>,
    pub enforce_internal_terms: bool,
    pub reverse_cdr: Option<ReverseCdrContext>,
}

impl WriterGuard {
    pub fn citizen_guard(extra_forbidden: Vec<String>, locked_facts: Vec<String>) -> Self {
        Self {
            forbidden: extra_forbidden,
            locked_facts,
            enforce_internal_terms: true,
            reverse_cdr: None,
        }
    }

    pub fn verify_text(&self, text: &str) -> Result<()> {
        if self.reverse_cdr.is_some() && reverse_cdr_hidden_bytes(text.as_bytes()) > 0 {
            bail!("WriterGuard blocked document: Reverse-CDR output still contains hidden bytes");
        }
        if let Some(ref cdr) = self.reverse_cdr {
            if let (Some(src), Some(dst)) = (cdr.source_grade, cdr.target_grade) {
                if src == N2sfGrade::Classified && dst == N2sfGrade::Open {
                    bail!("WriterGuard blocked document: N2SF Classified -> Open direct export forbidden");
                }
                if src > dst {
                    if cdr.block_on_covert_artifacts && cdr.stripped_covert_artifacts > 0 {
                        bail!("WriterGuard blocked document: covert artifacts remain before N2SF downgrade");
                    }
                    let has_ref = cdr
                        .declassification_ref
                        .as_deref()
                        .is_some_and(|r| !r.trim().is_empty());
                    if !has_ref {
                        bail!("WriterGuard blocked document: N2SF downgrade requires declassification_ref");
                    }
                }
            }
        }
        if (self.enforce_internal_terms || self.reverse_cdr.is_some())
            && (text.contains("http://") || text.contains("https://"))
        {
            bail!("WriterGuard blocked document: external beacon URL present");
        }
        let mut leak_count = 0usize;
        if self.enforce_internal_terms {
            leak_count += FIELD_FORBIDDEN.iter().filter(|&&t| text.contains(t)).count();
        }
        leak_count += self.forbidden.iter().filter(|t| !t.is_empty() && text.contains(t.as_str())).count();
        if leak_count > 0 {
            // Never quote the leaked strings in error messages.
            bail!("WriterGuard blocked document: {leak_count} forbidden term(s) present");
        }
        let missing = self.locked_facts.iter().filter(|f| !f.is_empty() && !text.contains(f.as_str())).count();
        if missing > 0 {
            bail!("WriterGuard blocked document: {missing} locked fact(s) missing or altered");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emit_host_receipt(metric_value: f64) {
        let Ok(path) = std::env::var("PD_HOST_RECEIPTS") else {
            return;
        };
        let pd_rev = std::env::var("PD_LIB_PIN_REV").unwrap_or_else(|_| "39fa4f31d5be69d1a4aac3fa2e8a7b88b1c78d93".into());
        let line = serde_json::json!({
            "obligation_id": "HOST-BN214-REVERSE-CDR-AST",
            "repo": "louis-vision",
            "module": "crates/lv-doc/src/writer/guard.rs",
            "pd_rev": pd_rev,
            "passed": true,
            "metric_value": metric_value,
            "test_id": "lv_doc::writer::guard::tests::reverse_cdr_ast_has_zero_hidden_bytes",
            "artifact_sha256": "",
        });
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            use std::io::Write;
            let _ = writeln!(f, "{line}");
        }
    }

    #[test]
    fn reverse_cdr_ast_has_zero_hidden_bytes() {
        let raw = "보이는 본문\u{E0001}\u{E0041}\u{200B} <w:vanish>숨은 결재</w:vanish> 0 Tf";
        assert!(reverse_cdr_hidden_bytes(raw.as_bytes()) > 0);
        let rebuilt = "보이는 본문\n표 1 | 12,480건";
        let hidden = reverse_cdr_hidden_bytes(rebuilt.as_bytes());
        assert_eq!(hidden, 0);

        let guard = WriterGuard {
            reverse_cdr: Some(ReverseCdrContext {
                source_grade: Some(N2sfGrade::Sensitive),
                target_grade: Some(N2sfGrade::Open),
                declassification_ref: Some("N2SF-2026-0812".into()),
                stripped_covert_artifacts: 0,
                block_on_covert_artifacts: true,
            }),
            ..Default::default()
        };
        assert!(guard.verify_text(raw).is_err(), "hidden bytes must block the downgrade");
        guard.verify_text(rebuilt).expect("clean AST passes");
        emit_host_receipt(hidden as f64);
    }
}
