//! Pure 2-Phase GPU wave planner for the RX 6600 document/video pipeline.
//!
//! The planner is transport- and model-agnostic: callers provide measured peak
//! MiB per item, and the scheduler enforces phase ordering and the VRAM budget.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaveKind {
    OcrSop,
    TextEncode,
    VideoSynth,
}

impl WaveKind {
    pub const ORDER: [WaveKind; 3] = [Self::OcrSop, Self::TextEncode, Self::VideoSynth];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveItem {
    pub id: String,
    pub kind: WaveKind,
    /// Resident model/weights shared by all items in the same phase wave.
    pub model_mib: u32,
    /// Per-item activation/KV contribution that adds within a wave.
    pub activation_mib: u32,
    pub clips: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wave {
    pub kind: WaveKind,
    pub item_ids: Vec<String>,
    pub clip_ids: Vec<String>,
    pub peak_mib: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavePlanError {
    EmptyItem,
    ItemExceedsBudget,
}

pub fn plan_waves(
    items: &[WaveItem],
    budget_mib: u32,
) -> Result<Vec<Wave>, WavePlanError> {
    if budget_mib == 0 {
        return Err(WavePlanError::ItemExceedsBudget);
    }
    let mut waves = Vec::new();
    for kind in WaveKind::ORDER {
        let mut current = Wave {
            kind,
            item_ids: Vec::new(),
            clip_ids: Vec::new(),
            peak_mib: 0,
        };
        let mut resident_model_mib = 0u32;
        let mut activation_mib = 0u32;
        for item in items.iter().filter(|item| item.kind == kind) {
            if item.id.is_empty() {
                return Err(WavePlanError::EmptyItem);
            }
            let next_model = resident_model_mib.max(item.model_mib);
            let next_activation = activation_mib.saturating_add(item.activation_mib);
            if next_model.saturating_add(next_activation) > budget_mib {
                if current.item_ids.is_empty() {
                    return Err(WavePlanError::ItemExceedsBudget);
                }
                waves.push(current);
                current = Wave {
                    kind,
                    item_ids: Vec::new(),
                    clip_ids: Vec::new(),
                    peak_mib: 0,
                };
                resident_model_mib = 0;
                activation_mib = 0;
            }
            resident_model_mib = resident_model_mib.max(item.model_mib);
            activation_mib = activation_mib.saturating_add(item.activation_mib);
            current.peak_mib = resident_model_mib.saturating_add(activation_mib);
            current.item_ids.push(item.id.clone());
            current.clip_ids.extend(item.clips.iter().cloned());
        }
        if !current.item_ids.is_empty() {
            waves.push(current);
        }
    }
    Ok(waves)
}

/// Builds a local video-only retry wave for failed clips. OCR and text encoding
/// are not rerun.
pub fn saga_retry_wave(
    failed_clips: &[String],
    estimated_peak_mib: u32,
    budget_mib: u32,
) -> Result<Option<Wave>, WavePlanError> {
    if failed_clips.is_empty() {
        return Ok(None);
    }
    if estimated_peak_mib > budget_mib {
        return Err(WavePlanError::ItemExceedsBudget);
    }
    Ok(Some(Wave {
        kind: WaveKind::VideoSynth,
        item_ids: failed_clips
            .iter()
            .map(|clip| format!("retry:{clip}"))
            .collect(),
        clip_ids: failed_clips.to_vec(),
        peak_mib: estimated_peak_mib,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: WaveKind, model_mib: u32, activation_mib: u32, clips: &[&str]) -> WaveItem {
        WaveItem {
            id: id.into(),
            kind,
            model_mib,
            activation_mib,
            clips: clips.iter().map(|c| (*c).into()).collect(),
        }
    }

    #[test]
    fn waves_follow_phase_order_and_never_exceed_budget() {
        let items = vec![
            item("video-1", WaveKind::VideoSynth, 1_850, 2_200, &["c1", "c2"]),
            item("ocr-1", WaveKind::OcrSop, 3_000, 300, &[]),
            item("text-1", WaveKind::TextEncode, 3_000, 400, &[]),
            item("ocr-2", WaveKind::OcrSop, 3_000, 200, &[]),
        ];
        let waves = plan_waves(&items, 4_096).unwrap();
        assert_eq!(
            waves.iter().map(|w| w.kind).collect::<Vec<_>>(),
            vec![WaveKind::OcrSop, WaveKind::TextEncode, WaveKind::VideoSynth]
        );
        assert!(waves.iter().all(|w| w.peak_mib <= 4_096));
        assert_eq!(waves[0].item_ids, vec!["ocr-1", "ocr-2"]);
        assert_eq!(waves[0].peak_mib, 3_500);
        assert_eq!(waves[2].clip_ids, vec!["c1", "c2"]);
    }

    #[test]
    fn oversized_item_is_rejected_and_saga_is_video_only() {
        let items = vec![item("ocr", WaveKind::OcrSop, 5_000, 0, &[])];
        assert_eq!(
            plan_waves(&items, 4_096),
            Err(WavePlanError::ItemExceedsBudget)
        );
        let retry = saga_retry_wave(&["clip-9".into()], 3_800, 4_096)
            .unwrap()
            .unwrap();
        assert_eq!(retry.kind, WaveKind::VideoSynth);
        assert_eq!(retry.clip_ids, vec!["clip-9"]);
        assert!(retry.item_ids[0].starts_with("retry:"));
        assert!(saga_retry_wave(&[], 3_800, 4_096).unwrap().is_none());
    }
}