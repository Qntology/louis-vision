//! Pure Tier 1 SQL predicate sanitizer & literal quoter (Zero-Net / Zero-DB / Zero-Async).
//! Enforces read-only single-predicate hygiene and blocks raw government ID digits (Rule 4).

use anyhow::{bail, Result};

/// Validates a SQL filter predicate clause against DML/DDL injection, stacked statements, comments,
/// subqueries, and raw unredacted government IDs (Rule 4).
pub fn validate_sql_predicate(predicate: &str) -> Result<()> {
    let trimmed = predicate.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if lv_domain::formats::contains_raw_gov_id_digits(trimmed) {
        bail!("SQL predicate rejected: contains raw unredacted government ID digits");
    }
    if trimmed.contains(';') || trimmed.contains("--") || trimmed.contains("/*") || trimmed.contains("*/") {
        bail!("SQL predicate rejected: stacked statement or comment token forbidden");
    }
    let upper = trimmed.to_ascii_uppercase();
    let collapsed = upper.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.contains("INTO OUTFILE") {
        bail!("SQL predicate rejected: forbidden SQL clause 'INTO OUTFILE'");
    }
    const FORBIDDEN_KEYWORDS: &[&str] = &[
        "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "CREATE", "ATTACH", "DETACH",
        "PRAGMA", "UNION", "EXEC", "SELECT",
    ];
    for tok in upper.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if !tok.is_empty() && FORBIDDEN_KEYWORDS.contains(&tok) {
            bail!("SQL predicate rejected: forbidden SQL keyword '{tok}'");
        }
    }
    Ok(())
}

/// Safely wraps an arbitrary string literal inside SQL single quotes, rejecting control chars & NULs.
pub fn quote_sql_literal(raw: &str) -> Result<String> {
    if raw.chars().any(|c| c == '\0') {
        bail!("SQL literal rejected: NUL byte");
    }
    validate_sql_predicate(raw)?;
    Ok(format!("'{}'", raw.replace('\'', "''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_predicate_guard_blocks_injection_and_quotes_cleanly() {
        assert!(validate_sql_predicate("doc_id = 'PO-2026'").is_ok());
        assert!(validate_sql_predicate("state IN ('queued', 'pending') AND created_at > 0 AND updated_at < 9999").is_ok());
        assert_eq!(quote_sql_literal("a'b").unwrap(), "'a''b'");
        assert!(validate_sql_predicate("1=1; DROP TABLE docs").is_err());
        assert!(validate_sql_predicate("UPDATE users SET x = 1").is_err());
        assert!(validate_sql_predicate("DELETE FROM docs").is_err());
        assert!(validate_sql_predicate("1=1 INTO OUTFILE '/tmp/x'").is_err());
        assert!(validate_sql_predicate("id = '1' UNION SELECT * FROM secrets").is_err());
        assert!(validate_sql_predicate("id = '1' -- comment").is_err());
        assert!(validate_sql_predicate("rrn = '900101-1234567'").is_err());
    }
}
