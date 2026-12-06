//! Semantic heat-map localization powered by `lv_core::siglip2`, `lv_core::gemma_vision`,
//! `premium_discount_distill::heads::GemmaDensePatchHead`, and
//! `premium_discount_sds::matrix::bank_neutral_key_matrix_with_prejudice`.

use std::sync::Arc;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use lv_core::device::{trim_gpu_pool_scoped, PurgeScope};
use lv_core::gemma_vision::{
    preprocess_dense, preprocess_dense_sim, RgbImage as GemmaRgbImage, VisionTower,
    SIM_DENSE_PATCHES,
};
use lv_core::siglip2::{
    cosine, preprocess_for, PatchGrid, SiglipCompatProfile, SiglipTokenizer, TextTower,
    VisionTower as SiglipVisionTower,
};
use premium_discount_distill::heads::GemmaDensePatchHead;
use premium_discount_sds::matrix::{bank_neutral_key_matrix_with_prejudice, double_center};
use premium_discount_sds::{bank_internal_cohesion, gumbel_expected_max_keff};

use crate::frame::Rgb;
use crate::perforate::{
    perforated_gemma_heats_with_bank, resolve_perforation, ExpansionBudgetGuard, PerforatedReport,
    PerforationPolicy,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabelPrompt {
    pub label: String,
    pub phrases: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heat {
    pub cols: u32,
    pub rows: u32,
    pub values: Vec<f32>,
}

impl Heat {
    pub fn max(&self) -> f32 {
        self.values.iter().copied().filter(|v| v.is_finite()).fold(f32::NEG_INFINITY, f32::max)
    }

    pub fn argmax(&self) -> Option<(u32, u32, f32)> {
        let (idx, &val) = self
            .values
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_finite())
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        Some((idx as u32 % self.cols.max(1), idx as u32 / self.cols.max(1), val))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SemanticPoint {
    pub label: String,
    pub px: f32,
    pub py: f32,
    pub score: f32,
    pub presence: f32,
    pub heat: Heat,
}

pub trait SemanticLocator: Send {
    fn locate(&mut self, rgb: &Rgb, prompts: &[LabelPrompt]) -> Result<Vec<SemanticPoint>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocateScoring {
    Cosine,
    #[default]
    Contrast,
    BankNeutral,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocateCfg {
    pub scoring: LocateScoring,
    pub max_patches: usize,
    pub double_center: bool,
    pub template: String,
    pub logit_scale: f32,
    pub logit_bias: f32,
}

impl Default for LocateCfg {
    fn default() -> Self {
        Self {
            scoring: LocateScoring::Contrast,
            max_patches: 256,
            double_center: true,
            template: "a photo of {}".into(),
            logit_scale: 10.0,
            logit_bias: -1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LabelTexts {
    pub labels: Vec<(String, Vec<f32>, Option<Vec<f32>>)>,
    pub background: Vec<Vec<f32>>,
}

pub fn apply_template(template: &str, phrase: &str) -> String {
    if template.contains("{}") {
        template.replace("{}", phrase)
    } else {
        format!("{template} {phrase}")
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Bank cohesion (`0.0..=0.95`) delegated to `premium_discount_sds`.
pub fn bank_cohesion(vectors: &[&[f32]]) -> f32 {
    bank_internal_cohesion(vectors)
}

/// Effective-count Gumbel expected-maximum gate threshold delegated to `premium_discount_sds`.
pub fn gumbel_keff_gate(k: usize, bank_cohesion: f32) -> f32 {
    gumbel_expected_max_keff(k, bank_cohesion)
}

/// Computes `(label, Heat, presence)` using Bank-Neutral double centering (`Q0..Q25` trimmed
/// background baseline, optional relative prejudice, global `net_sd` standardization, and `Keff` Gumbel gate).
pub fn label_heats_bank_neutral(
    dense: &[Vec<f32>],
    cols: u32,
    rows: u32,
    texts: &LabelTexts,
    bank_sizes: &[usize],
    bank_cohesions: &[f32],
    prejudice_weight: f32,
) -> Vec<(String, Heat, f32)> {
    let n_cells = dense.len();
    let n_labels = texts.labels.len();
    if n_cells == 0 || n_labels == 0 {
        return Vec::new();
    }

    let mut raw_scores = vec![vec![0.0f32; n_cells]; n_labels];
    let has_bg = !texts.background.is_empty();
    let mut prejudice_scores = if has_bg {
        vec![vec![0.0f32; n_cells]; n_labels]
    } else {
        Vec::new()
    };

    for (li, (_, anchor, alt)) in texts.labels.iter().enumerate() {
        for (ci, feat) in dense.iter().enumerate() {
            let mut best_cos = cosine(feat, anchor);
            if let Some(a2) = alt {
                best_cos = best_cos.max(cosine(feat, a2));
            }
            raw_scores[li][ci] = best_cos;
            if has_bg {
                let bg_max = texts
                    .background
                    .iter()
                    .map(|b| cosine(feat, b))
                    .fold(f32::NEG_INFINITY, f32::max);
                prejudice_scores[li][ci] = if bg_max.is_finite() { bg_max } else { 0.0 };
            }
        }
    }

    let sizes: Vec<usize> = (0..n_labels)
        .map(|i| bank_sizes.get(i).copied().unwrap_or(1).max(1))
        .collect();
    let cohesions: Vec<f32> = (0..n_labels)
        .map(|i| bank_cohesions.get(i).copied().unwrap_or(0.0))
        .collect();
    let calibrated = bank_neutral_key_matrix_with_prejudice(
        &raw_scores,
        has_bg.then_some(prejudice_scores.as_slice()),
        &sizes,
        &cohesions,
        prejudice_weight,
    );

    texts
        .labels
        .iter()
        .zip(calibrated)
        .map(|((label, _, _), values)| {
            let presence = values
                .iter()
                .copied()
                .filter(|v| v.is_finite() && *v > -1e8)
                .fold(f32::NEG_INFINITY, f32::max);
            (
                label.clone(),
                Heat { cols, rows, values },
                if presence.is_finite() { presence } else { -1e9 },
            )
        })
        .collect()
}

/// Computes `(label, Heat, presence)` over dense patch features `[cols * rows][d]`,
/// optionally doubly centering the `[label x cell]` score matrix via `premium_discount_sds::matrix`.
pub fn label_heats(
    dense: &[Vec<f32>],
    cols: u32,
    rows: u32,
    texts: &LabelTexts,
    cfg: &LocateCfg,
    logit_scale: f32,
    logit_bias: f32,
) -> Vec<(String, Heat, f32)> {
    let n_cells = dense.len();
    let n_labels = texts.labels.len();
    if n_cells == 0 || n_labels == 0 {
        return Vec::new();
    }
    if cfg.scoring == LocateScoring::BankNeutral {
        let sizes: Vec<usize> = texts
            .labels
            .iter()
            .map(|(_, _, alt)| 1 + usize::from(alt.is_some()))
            .collect();
        let cohesions: Vec<f32> = texts
            .labels
            .iter()
            .map(|(_, a, alt)| match alt {
                Some(b) => bank_cohesion(&[a.as_slice(), b.as_slice()]),
                None => 0.0,
            })
            .collect();
        return label_heats_bank_neutral(dense, cols, rows, texts, &sizes, &cohesions, 0.5);
    }

    let mut raw_scores = vec![vec![0.0f32; n_cells]; n_labels];
    for (li, (_, anchor, alt)) in texts.labels.iter().enumerate() {
        for (ci, feat) in dense.iter().enumerate() {
            let mut best_cos = cosine(feat, anchor);
            if let Some(a2) = alt {
                best_cos = best_cos.max(cosine(feat, a2));
            }
            raw_scores[li][ci] = match cfg.scoring {
                LocateScoring::Cosine => best_cos,
                LocateScoring::Contrast | LocateScoring::BankNeutral => {
                    let bg_max = texts
                        .background
                        .iter()
                        .map(|b| cosine(feat, b))
                        .fold(f32::NEG_INFINITY, f32::max);
                    if bg_max.is_finite() {
                        sigmoid(logit_scale * (best_cos - bg_max) + logit_bias)
                    } else {
                        sigmoid(logit_scale * best_cos + logit_bias)
                    }
                }
            };
        }
    }

    if cfg.double_center && n_labels > 1 && n_cells > 1 {
        raw_scores = double_center(&raw_scores);
    }

    texts
        .labels
        .iter()
        .zip(raw_scores)
        .map(|((label, _, _), values)| {
            let presence = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            (label.clone(), Heat { cols, rows, values }, presence)
        })
        .collect()
}

pub fn points_from_heat(width: u32, height: u32, heats: Vec<(String, Heat)>) -> Vec<SemanticPoint> {
    let with_p = heats
        .into_iter()
        .map(|(l, h)| {
            let p = h.max();
            (l, h, p)
        })
        .collect();
    points_with_presence(width, height, with_p)
}

pub fn points_with_presence(
    width: u32,
    height: u32,
    heats: Vec<(String, Heat, f32)>,
) -> Vec<SemanticPoint> {
    heats
        .into_iter()
        .filter_map(|(label, heat, presence)| {
            let (cx, cy, score) = heat.argmax()?;
            let px = (cx as f32 + 0.5) / heat.cols.max(1) as f32 * width as f32;
            let py = (cy as f32 + 0.5) / heat.rows.max(1) as f32 * height as f32;
            Some(SemanticPoint { label, px, py, score, presence, heat })
        })
        .collect()
}

pub struct SiglipLocator {
    pub vision: SiglipVisionTower,
    pub text: Option<TextTower>,
    pub tokenizer: Option<SiglipTokenizer>,
    pub profile: SiglipCompatProfile,
    pub cfg: LocateCfg,
    pub background: Vec<Vec<f32>>,
}

impl SiglipLocator {
    pub fn new(
        vision: SiglipVisionTower,
        text: Option<TextTower>,
        tokenizer: Option<SiglipTokenizer>,
        cfg: LocateCfg,
    ) -> Self {
        let profile = match vision.layout {
            lv_core::siglip2::Layout::RaonVe => SiglipCompatProfile::RaonVe,
            lv_core::siglip2::Layout::Siglip2Hf => SiglipCompatProfile::NotoPyramidL1,
        };
        Self {
            vision,
            text,
            tokenizer,
            profile,
            cfg,
            background: Vec::new(),
        }
    }

    pub fn grid_for(&self, rgb: &Rgb) -> Result<PatchGrid> {
        preprocess_for(self.profile, &rgb.data, rgb.width, rgb.height, self.cfg.max_patches)
    }

    pub fn encode_texts(&self, prompts: &[LabelPrompt]) -> Result<LabelTexts> {
        let Some(text) = &self.text else {
            anyhow::bail!("SiglipLocator text tower is not attached");
        };
        let Some(tok) = &self.tokenizer else {
            anyhow::bail!("SiglipLocator tokenizer is not attached");
        };
        let mut labels = Vec::with_capacity(prompts.len());
        for p in prompts {
            let phrases: Vec<String> = if p.phrases.is_empty() {
                vec![apply_template(&self.cfg.template, &p.label)]
            } else {
                p.phrases.iter().map(|s| apply_template(&self.cfg.template, s)).collect()
            };
            let embs = text.embed(tok, &phrases, phrases.len().max(1))?;
            let emb = lv_core::siglip2::mean_unit(&embs)
                .ok_or_else(|| anyhow::anyhow!("empty text embeddings for '{}'", p.label))?;
            labels.push((p.label.clone(), emb, None));
        }
        Ok(LabelTexts { labels, background: self.background.clone() })
    }
}

impl SemanticLocator for SiglipLocator {
    fn locate(&mut self, rgb: &Rgb, prompts: &[LabelPrompt]) -> Result<Vec<SemanticPoint>> {
        let grid = self.grid_for(rgb)?;
        let pass = self.vision.forward_full(&grid)?;
        let dense = self.vision.dense(&pass)?;
        let texts = self.encode_texts(prompts)?;
        let heats = label_heats(
            &dense,
            grid.grid_w as u32,
            grid.grid_h as u32,
            &texts,
            &self.cfg,
            self.cfg.logit_scale,
            self.cfg.logit_bias,
        );
        trim_gpu_pool_scoped(self.vision.device(), PurgeScope::Phase);
        Ok(points_with_presence(rgb.width, rgb.height, heats))
    }
}

/// Thin Build-up-1 spatial locator powered directly by EmbeddingGemma-2 `VisionTower` (`Slot V`)
/// + VHA-merged `GemmaDensePatchHead`, consuming uncompressed `Rgb` frames with cached `Role::Query` anchors.
pub struct GemmaSpatialLocator {
    pub vision: Arc<VisionTower>,
    pub head: Arc<GemmaDensePatchHead>,
    pub texts: LabelTexts,
    pub bank_sizes: Vec<usize>,
    pub bank_cohesions: Vec<f32>,
    pub cfg: LocateCfg,
    pub perforation: PerforationPolicy,
    pub budget: ExpansionBudgetGuard,
    pub prejudice_weight: f32,
}

impl GemmaSpatialLocator {
    pub fn new(
        vision: Arc<VisionTower>,
        head: Arc<GemmaDensePatchHead>,
        texts: LabelTexts,
        bank_sizes: Vec<usize>,
        bank_cohesions: Vec<f32>,
    ) -> Self {
        Self {
            vision,
            head,
            texts,
            bank_sizes,
            bank_cohesions,
            cfg: LocateCfg {
                scoring: LocateScoring::BankNeutral,
                max_patches: SIM_DENSE_PATCHES,
                double_center: true,
                ..LocateCfg::default()
            },
            perforation: PerforationPolicy::Auto,
            budget: ExpansionBudgetGuard::default(),
            prejudice_weight: 0.5,
        }
    }

    fn select_texts_for(&self, prompts: &[LabelPrompt]) -> (LabelTexts, Vec<usize>, Vec<f32>) {
        if prompts.is_empty() {
            return (self.texts.clone(), self.bank_sizes.clone(), self.bank_cohesions.clone());
        }
        let mut labels = Vec::new();
        let mut sizes = Vec::new();
        let mut cohesions = Vec::new();
        for p in prompts {
            if let Some((idx, entry)) = self
                .texts
                .labels
                .iter()
                .enumerate()
                .find(|(_, (l, _, _))| l == &p.label)
            {
                labels.push(entry.clone());
                sizes.push(self.bank_sizes.get(idx).copied().unwrap_or(1));
                cohesions.push(self.bank_cohesions.get(idx).copied().unwrap_or(0.0));
            }
        }
        if labels.is_empty() {
            return (self.texts.clone(), self.bank_sizes.clone(), self.bank_cohesions.clone());
        }
        (
            LabelTexts { labels, background: self.texts.background.clone() },
            sizes,
            cohesions,
        )
    }

    /// Locates labels directly on uncompressed `Rgb` via Slot-V dense or minesweeper-perforated pass.
    pub fn locate_with_report(
        &self,
        rgb: &Rgb,
        prompts: &[LabelPrompt],
    ) -> Result<(Vec<SemanticPoint>, Option<PerforatedReport>)> {
        let gemma_rgb = GemmaRgbImage::new(rgb.width as usize, rgb.height as usize, rgb.data.clone())?;
        let prep = if self.cfg.max_patches == SIM_DENSE_PATCHES {
            preprocess_dense_sim(&gemma_rgb)?
        } else {
            preprocess_dense(&gemma_rgb, self.cfg.max_patches)?
        };
        let (ph, pw) = prep.grid;
        let (texts, sizes, cohesions) = self.select_texts_for(prompts);
        let perf_cfg = resolve_perforation(self.perforation, self.vision.device().is_cpu(), ph * pw);

        let (heats, report) = if let Some(pcfg) = perf_cfg {
            let (h, rep) = perforated_gemma_heats_with_bank(
                &self.vision,
                &self.head,
                rgb,
                &prep,
                &texts,
                &self.cfg,
                &pcfg,
                &self.budget,
                self.cfg.logit_scale,
                self.cfg.logit_bias,
                &sizes,
                &cohesions,
                self.prejudice_weight,
            )?;
            (h, Some(rep))
        } else {
            let tap = self.vision.forward_dense_tap(&prep, false, None)?;
            let out = self.head.forward_masked(&tap.h_tap, prep.grid, &[])?;
            let dim = out.pooled_768.len();
            let mut dense = Vec::with_capacity(ph * pw);
            for c in 0..(ph * pw) {
                dense.push(out.patch_embeds[c * dim..(c + 1) * dim].to_vec());
            }
            let h = if self.cfg.scoring == LocateScoring::BankNeutral {
                label_heats_bank_neutral(
                    &dense,
                    pw as u32,
                    ph as u32,
                    &texts,
                    &sizes,
                    &cohesions,
                    self.prejudice_weight,
                )
            } else {
                label_heats(
                    &dense,
                    pw as u32,
                    ph as u32,
                    &texts,
                    &self.cfg,
                    self.cfg.logit_scale,
                    self.cfg.logit_bias,
                )
            };
            (h, None)
        };

        trim_gpu_pool_scoped(self.vision.device(), PurgeScope::Phase);
        Ok((points_with_presence(rgb.width, rgb.height, heats), report))
    }
}

impl SemanticLocator for GemmaSpatialLocator {
    fn locate(&mut self, rgb: &Rgb, prompts: &[LabelPrompt]) -> Result<Vec<SemanticPoint>> {
        self.locate_with_report(rgb, prompts).map(|(pts, _)| pts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candle_core::Device;
    use premium_discount_distill::heads::DensePatchHeadConfig;

    #[test]
    fn bank_neutral_does_not_collapse_single_query_and_bounds_synonym_banks() {
        let mut dense = vec![vec![0.0f32; 4]; 16];
        dense[0] = vec![1.0, 0.0, 0.0, 0.0];
        for row in dense.iter_mut().skip(1) {
            *row = vec![0.0, 1.0, 0.0, 0.0];
        }
        let texts = LabelTexts {
            labels: vec![("target".into(), vec![1.0, 0.0, 0.0, 0.0], None)],
            background: Vec::new(),
        };
        let heats = label_heats_bank_neutral(&dense, 4, 4, &texts, &[1], &[0.0], 0.5);
        assert_eq!(heats.len(), 1);
        assert!(heats[0].1.values[0] > heats[0].1.values[1] + 0.5);

        let g_unique = gumbel_keff_gate(1, 0.0);
        let g_syn_8 = gumbel_keff_gate(8, 0.90);
        let g_indep_8 = gumbel_keff_gate(8, 0.0);
        assert_eq!(g_unique, 0.0);
        assert!(g_syn_8 < g_indep_8, "cohesion=0.90 penalty {g_syn_8} must stay below indep {g_indep_8}");
    }

    #[test]
    fn gemma_spatial_locator_runs_on_uncompressed_rgb_without_slot_t() {
        let tower = Arc::new(VisionTower::synthetic_for_tests(1, &Device::Cpu).unwrap());
        let head = Arc::new(
            GemmaDensePatchHead::synthetic_for_tests(DensePatchHeadConfig::default(), 77, &Device::Cpu).unwrap(),
        );
        let mut unit_a = vec![0.0f32; 768];
        unit_a[0] = 1.0;
        let mut unit_b = vec![0.0f32; 768];
        unit_b[1] = 1.0;
        let texts = LabelTexts {
            labels: vec![
                ("parcel".into(), unit_a, None),
                ("crate".into(), unit_b, None),
            ],
            background: Vec::new(),
        };
        let mut loc = GemmaSpatialLocator::new(tower, head, texts, vec![1, 1], vec![0.0, 0.0]);
        loc.cfg.max_patches = 12;
        loc.perforation = PerforationPolicy::Off;
        let rgb = Rgb::new(64, 48, vec![120u8; 64 * 48 * 3]);
        let pts = loc.locate(&rgb, &[]).unwrap();
        assert_eq!(pts.len(), 2);
        assert!(pts.iter().all(|p| p.score.is_finite()));
    }
}
