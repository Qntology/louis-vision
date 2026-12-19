//! Shift-safe Red-line/ECN quarantine for drawing-derived SOP caches.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantineEntry {
    pub equipment_id: String,
    pub revision: u64,
    pub detected_at_ms: u64,
    pub changed_blocks: usize,
    pub delta_digest: String,
}

#[derive(Debug, Clone, Default)]
pub struct RedlineQuarantine {
    entries: BTreeMap<String, QuarantineEntry>,
}

impl RedlineQuarantine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a ZZD1/ECN change. Older revisions can never overwrite or clear
    /// a newer quarantine entry.
    pub fn observe(
        &mut self,
        equipment_id: &str,
        revision: u64,
        changed_blocks: usize,
        delta_digest: impl Into<String>,
        detected_at_ms: u64,
    ) -> bool {
        if equipment_id.is_empty() || changed_blocks == 0 {
            return false;
        }
        if self
            .entries
            .get(equipment_id)
            .is_some_and(|existing| existing.revision > revision)
        {
            return false;
        }
        self.entries.insert(
            equipment_id.into(),
            QuarantineEntry {
                equipment_id: equipment_id.into(),
                revision,
                detected_at_ms,
                changed_blocks,
                delta_digest: delta_digest.into(),
            },
        );
        true
    }

    pub fn is_quarantined(&self, equipment_id: &str) -> bool {
        self.entries.contains_key(equipment_id)
    }

    pub fn entry(&self, equipment_id: &str) -> Option<&QuarantineEntry> {
        self.entries.get(equipment_id)
    }

    pub fn clear_if_current(&mut self, equipment_id: &str, revision: u64) -> bool {
        if self
            .entries
            .get(equipment_id)
            .is_some_and(|entry| entry.revision == revision)
        {
            self.entries.remove(equipment_id);
            return true;
        }
        false
    }

    pub fn active_entries(&self) -> impl Iterator<Item = &QuarantineEntry> {
        self.entries.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redline_quarantines_old_sop_until_same_revision_ack() {
        let mut ledger = RedlineQuarantine::new();
        assert!(ledger.observe("KKS-A-101", 7, 3, "delta-a", 100));
        assert!(ledger.is_quarantined("KKS-A-101"));
        assert_eq!(ledger.entry("KKS-A-101").unwrap().changed_blocks, 3);
        assert!(!ledger.clear_if_current("KKS-A-101", 6));
        assert!(ledger.is_quarantined("KKS-A-101"));
        assert!(ledger.clear_if_current("KKS-A-101", 7));
        assert!(!ledger.is_quarantined("KKS-A-101"));
    }

    #[test]
    fn older_shift_cannot_overwrite_newer_revision() {
        let mut ledger = RedlineQuarantine::new();
        assert!(ledger.observe("DCIM-42", 10, 2, "new", 100));
        assert!(!ledger.observe("DCIM-42", 9, 5, "old", 200));
        assert_eq!(ledger.entry("DCIM-42").unwrap().delta_digest, "new");
        assert_eq!(ledger.active_entries().count(), 1);
    }
}