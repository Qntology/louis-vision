//! WS-6: 2026 N2SF Sensitive → Open Reverse-CDR 감사 영수증(BN-213·214)과
//! 채용절차법 제4조의3·중복 경력 합집합·주민등록번호 무노출 가드(BN-163).
//!
//! 법령·고시 자체가 요구하는 문구와 내부 통제 구현을 구분한다. N2SF 의 C/S/O 등급 및
//! 반출 승인 요건은 기존 [`crate::verify_n2sf_export_transition`] 을 재사용하고, 여기서는
//! Reverse-CDR 산출물의 무결성 증적(SHA-256·표/수치 보존·은닉 바이트 0)을 더한다.

use crate::{verify_n2sf_export_transition, N2sfExportDecision, N2sfGrade};
use premium_discount_relay::strict_amount;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReverseCdrAuditReceipt {
    pub approval_ref: String,
    pub source_grade: N2sfGrade,
    pub target_grade: N2sfGrade,
    pub export_decision: N2sfExportDecision,
    pub pre_cdr_sha256: String,
    pub post_cdr_sha256: String,
    pub stripped_hidden_runs: usize,
    pub remaining_covert_bytes: usize,
    pub text_preserved: bool,
    pub table_cells_preserved: bool,
    pub numeric_amounts_preserved: bool,
    pub approved: bool,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// 내부 결재 번호 형식: `<기관접두사>-YYYY-NNNN` (예: N2SF-2026-0042, DEC-2026-0091).
pub fn valid_n2sf_approval_ref(s: &str) -> bool {
    let parts: Vec<&str> = s.trim().split('-').collect();
    parts.len() == 3
        && !parts[0].is_empty()
        && parts[0]
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && parts[1].len() == 4
        && parts[1].chars().all(|c| c.is_ascii_digit())
        && parts[2].len() == 4
        && parts[2].chars().all(|c| c.is_ascii_digit())
}

fn numeric_amounts(table: &[Vec<String>]) -> Vec<Option<i64>> {
    table.iter().flatten().map(|c| strict_amount(c)).collect()
}

/// BN-213·214: S → O 반출 시 기존 N2SF 등급 전이 판정에 더해, 원본/재조립 바이트 해시,
/// 은닉 채널 0 B, 가시 텍스트·표·금액 100% 보존을 한 영수증으로 묶는다.
#[allow(clippy::too_many_arguments)]
pub fn verify_n2sf_reverse_cdr_export(
    source_grade: N2sfGrade,
    target_grade: N2sfGrade,
    approval_ref: Option<&str>,
    raw_bytes: &[u8],
    rebuilt_bytes: &[u8],
    expected_visible_text: &str,
    rebuilt_visible_text: &str,
    original_table: &[Vec<String>],
    rebuilt_table: &[Vec<String>],
    stripped_hidden_runs: usize,
    remaining_covert_bytes: usize,
) -> ReverseCdrAuditReceipt {
    let ref_str = approval_ref.unwrap_or("").trim().to_string();
    let needs_signoff = source_grade > target_grade;
    let signoff_ok = !needs_signoff || valid_n2sf_approval_ref(&ref_str);
    let decision = verify_n2sf_export_transition(
        source_grade,
        target_grade,
        if signoff_ok { approval_ref } else { None },
        remaining_covert_bytes > 0,
    );
    let text_preserved = expected_visible_text == rebuilt_visible_text;
    let table_cells_preserved = original_table == rebuilt_table;
    let numeric_amounts_preserved =
        numeric_amounts(original_table) == numeric_amounts(rebuilt_table);
    let approved = decision.is_allowed()
        && signoff_ok
        && remaining_covert_bytes == 0
        && text_preserved
        && table_cells_preserved
        && numeric_amounts_preserved;

    ReverseCdrAuditReceipt {
        approval_ref: ref_str,
        source_grade,
        target_grade,
        export_decision: decision,
        pre_cdr_sha256: sha256_hex(raw_bytes),
        post_cdr_sha256: sha256_hex(rebuilt_bytes),
        stripped_hidden_runs,
        remaining_covert_bytes,
        text_preserved,
        table_cells_preserved,
        numeric_amounts_preserved,
        approved,
    }
}

/// BN-163: 채용절차법 제4조의3 직무 무관 수집 금지 항목.
pub const HIRING_ART4_3_PROHIBITED_TERMS: &[&str] = &[
    "신장",
    "키",
    "체중",
    "몸무게",
    "용모",
    "외모",
    "출신지역",
    "본적",
    "혼인여부",
    "결혼여부",
    "재산",
    "주거형태",
    "부직업",
    "모직업",
    "부모직업",
    "부모재산",
    "부모학력",
    "형제자매학력",
    "형제자매직업",
    "형제자매재산",
    "직계존비속",
];

fn compact_label(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_whitespace() && !matches!(c, ':' | '：' | '(' | ')' | '[' | ']' | '·' | 'ㆍ')
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// '재산'은 금지 항목이지만 직무 역량·권리 관계의 '지식재산권' 등은 금지 문항이 아니다.
const INTELLECTUAL_PROPERTY_EXCEPTIONS: &[&str] = &["지식재산", "산업재산", "지적재산", "재산세"];

/// 라벨 목록에서 금지 항목을 찾는다. 한 글자 '키'는 '키오스크' 오탐을 막기 위해
/// 정확히 일치하거나 `키(cm)`·`키(mm)` 단위 병기일 때만 잡는다.
pub fn scan_fair_hiring_prohibited_fields(labels: &[&str]) -> Vec<String> {
    let mut detected = Vec::new();
    for &label in labels {
        let compact = compact_label(label);
        let hit = HIRING_ART4_3_PROHIBITED_TERMS.iter().any(|kw| {
            let kw = compact_label(kw);
            if kw == "키" {
                return compact == "키"
                    || compact.starts_with("키cm")
                    || compact.starts_with("키mm");
            }
            if kw == "재산"
                && INTELLECTUAL_PROPERTY_EXCEPTIONS
                    .iter()
                    .any(|ex| compact.contains(ex))
            {
                return false;
            }
            compact.contains(&kw)
        });
        if hit {
            detected.push(label.to_string());
        }
    }
    detected
}

/// 주민등록번호(6-7자리, 하이픈 또는 공백 1개)를 자리표로 치환하고 치환 수를 돌려준다.
pub fn redact_kr_rrn(input: &str) -> (String, usize) {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut redacted = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let digit = |b: u8| b.is_ascii_digit();
        if i + 14 <= bytes.len()
            && bytes[i..i + 6].iter().all(|&b| digit(b))
            && matches!(bytes[i + 6], b'-' | b' ')
            && matches!(bytes[i + 7], b'1'..=b'8')
            && bytes[i + 8..i + 14].iter().all(|&b| digit(b))
            && (i == 0 || !digit(bytes[i - 1]))
            && (i + 14 == bytes.len() || !digit(bytes[i + 14]))
        {
            out.push_str("[RRN_REDACTED]");
            redacted += 1;
            i += 14;
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, redacted)
}

/// 겸직으로 겹친 재직 기간(닫힌 일자 구간)의 단순 합계와 합집합 실경력 일수를 함께 반환한다.
pub fn compute_overlapping_career_days(spans: &[(i64, i64)]) -> (i64, i64) {
    let mut valid: Vec<(i64, i64)> = spans.iter().copied().filter(|(s, e)| e >= s).collect();
    if valid.is_empty() {
        return (0, 0);
    }
    let naive_total: i64 = valid.iter().map(|(s, e)| e - s + 1).sum();
    valid.sort_unstable();
    let mut union_total = 0i64;
    let (mut cur_s, mut cur_e) = valid[0];
    for &(s, e) in &valid[1..] {
        if s <= cur_e.saturating_add(1) {
            cur_e = cur_e.max(e);
        } else {
            union_total = union_total.saturating_add(cur_e - cur_s + 1);
            cur_s = s;
            cur_e = e;
        }
    }
    union_total = union_total.saturating_add(cur_e - cur_s + 1);
    (naive_total, union_total)
}

pub fn union_career_days(spans: &[(i64, i64)]) -> i64 {
    compute_overlapping_career_days(spans).1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|r| r.iter().map(|c| (*c).to_string()).collect())
            .collect()
    }

    #[test]
    fn sha256_and_approval_ref_are_strict() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(valid_n2sf_approval_ref("N2SF-2026-0042"));
        assert!(valid_n2sf_approval_ref("DEC-2026-0091"));
        assert!(!valid_n2sf_approval_ref("N2SF-2026-42"));
        assert!(!valid_n2sf_approval_ref("ciso-2026-0042"));
    }

    #[test]
    fn reverse_cdr_receipt_binds_policy_hash_and_preservation() {
        let original = table(&[&["품목", "금액"], &["A", "1,200,000원"]]);
        let rebuilt = original.clone();
        let ok = verify_n2sf_reverse_cdr_export(
            N2sfGrade::Sensitive,
            N2sfGrade::Open,
            Some("N2SF-2026-0042"),
            b"raw-with-hidden-run",
            b"clean-ast",
            "본문 표",
            "본문 표",
            &original,
            &rebuilt,
            3,
            0,
        );
        assert!(ok.approved, "{ok:?}");
        assert_ne!(ok.pre_cdr_sha256, ok.post_cdr_sha256);
        assert_eq!(
            ok.export_decision,
            N2sfExportDecision::AllowWithDeclassificationSignoff
        );

        let blocked = verify_n2sf_reverse_cdr_export(
            N2sfGrade::Sensitive,
            N2sfGrade::Open,
            Some("N2SF-2026-0042"),
            b"raw",
            b"clean",
            "본문 표",
            "본문 표",
            &original,
            &rebuilt,
            3,
            1,
        );
        assert!(!blocked.approved);
        assert_eq!(
            blocked.export_decision,
            N2sfExportDecision::BlockCovertChannelRisk
        );

        let bad_ref = verify_n2sf_reverse_cdr_export(
            N2sfGrade::Sensitive,
            N2sfGrade::Open,
            Some("N2SF-26-42"),
            b"raw",
            b"clean",
            "본문 표",
            "본문 표",
            &original,
            &rebuilt,
            3,
            0,
        );
        assert!(!bad_ref.approved);
        assert_eq!(
            bad_ref.export_decision,
            N2sfExportDecision::BlockMissingDeclassificationSignoff
        );
    }

    #[test]
    fn hiring_guard_detects_prohibited_fields_and_redacts_rrn() {
        let found = scan_fair_hiring_prohibited_fields(&[
            "이름",
            "부모 직업",
            "키",
            "키(cm)",
            "신장(cm)",
            "키오스크 사용 경험",
            "혼인 여부",
            "지식재산권 보유",
            "산업재산권",
            "부모 재산",
        ]);
        assert_eq!(
            found,
            vec!["부모 직업", "키", "키(cm)", "신장(cm)", "혼인 여부", "부모 재산"]
        );
        let (clean, n) = redact_kr_rrn("홍길동 900101-1234567 / 900101 2234567");
        assert_eq!(n, 2);
        assert!(!clean.contains("900101-1234567"));
        assert_eq!(clean.matches("[RRN_REDACTED]").count(), 2);
    }

    #[test]
    fn overlapping_career_days_uses_union_not_sum() {
        let spans = [(1, 10), (5, 15), (20, 22)];
        assert_eq!(
            compute_overlapping_career_days(&spans),
            (10 + 11 + 3, 15 + 3)
        );
        assert_eq!(union_career_days(&spans), 18);
    }
}
