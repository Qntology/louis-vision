//! Perforated encoder passes (`Checker`, `Fovea`, `All`) with deterministic minesweeper opening
//! around label peaks via `lv_core::siglip2::VisionTower::extend_sparse` and
//! device-adaptive 16x16 Gemma-2 `VisionTower::extend_dense_sparse` + `ExpansionBudgetGuard`.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use lv_core::gemma_vision::{Preprocessed as GemmaPreprocessed, VisionTower as GemmaVisionTower};
use lv_core::siglip2::{PatchGrid, VisionTower};
use premium_discount_distill::heads::GemmaDensePatchHead;

use crate::frame::{Mask, Rgb};
use crate::locate::{label_heats, label_heats_bank_neutral, LabelTexts, LocateCfg, LocateScoring};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfPattern {
    Checker,
    Fovea,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpandCfg {
    pub seed_min: f32,
    pub grow_min: f32,
    pub radius: u32,
    pub seeds_per_label: usize,
    pub rounds: u32,
}

impl Default for ExpandCfg {
    fn default() -> Self {
        Self {
            seed_min: 0.15,
            grow_min: 0.30,
            radius: 2,
            seeds_per_label: 2,
            rounds: 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerforatedCfg {
    pub pattern: PerfPattern,
    #[serde(default)]
    pub expand: Option<ExpandCfg>,
}

impl Default for PerforatedCfg {
    fn default() -> Self {
        Self {
            pattern: PerfPattern::Fovea,
            expand: Some(ExpandCfg::default()),
        }
    }
}

impl PerforatedCfg {
    pub fn parse(s: &str) -> Option<Self> {
        if s == "perf" {
            return Some(Self::default());
        }
        let (p, x) = match s.strip_suffix("-x") {
            Some(p) => (p, true),
            None => (s, false),
        };
        let pattern = match p {
            "checker" | "perf-checker" => PerfPattern::Checker,
            "fovea" | "perf-fovea" => PerfPattern::Fovea,
            "all" | "perf-all" => PerfPattern::All,
            _ => return None,
        };
        Some(Self {
            pattern,
            expand: x.then(ExpandCfg::default),
        })
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        if tag == "perf" {
            return Some(Self::default());
        }
        let rest = tag.strip_prefix("perf-")?;
        Self::parse(rest)
    }

    pub fn tag(&self) -> String {
        if *self == Self::default() {
            return "perf".to_string();
        }
        let p = match self.pattern {
            PerfPattern::Checker => "checker",
            PerfPattern::Fovea => "fovea",
            PerfPattern::All => "all",
        };
        if self.expand.is_some() {
            format!("perf-{p}-x")
        } else {
            format!("perf-{p}")
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerforatedReport {
    pub cells: u32,
    pub first: u32,
    pub opened: u32,
    pub tokens_run: u32,
    pub rounds_run: u32,
}

pub fn first_cells(cols: u32, rows: u32, pattern: PerfPattern) -> Vec<u32> {
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let checker = (c + r) % 2 == 0;
            let keep = match pattern {
                PerfPattern::Checker => checker,
                PerfPattern::All => true,
                PerfPattern::Fovea => {
                    let x = (c as f32 + 0.5) / cols.max(1) as f32;
                    let y = (r as f32 + 0.5) / rows.max(1) as f32;
                    if !(1.0 / 12.0..=11.0 / 12.0).contains(&y) {
                        c % 2 == 0 && r % 2 == 0
                    } else if (1.0 / 6.0..5.0 / 6.0).contains(&x)
                        && (1.0 / 6.0..5.0 / 6.0).contains(&y)
                    {
                        true
                    } else {
                        checker
                    }
                }
            };
            if keep {
                out.push(r * cols + c);
            }
        }
    }
    out
}

fn neighbours(c: u32, r: u32, cols: u32, rows: u32) -> impl Iterator<Item = (u32, u32)> {
    (-1..=1)
        .flat_map(move |dr| (-1..=1).map(move |dc| (dc, dr)))
        .filter_map(move |(dc, dr)| {
            let (cc, rr) = (c as i32 + dc, r as i32 + dr);
            ((dc, dr) != (0, 0) && cc >= 0 && rr >= 0 && cc < cols as i32 && rr < rows as i32)
                .then_some((cc as u32, rr as u32))
        })
}

pub fn seeds(heats: &[Vec<f32>], cols: u32, rows: u32, cfg: &ExpandCfg) -> Vec<u32> {
    let mut out = Vec::new();
    for h in heats {
        let mut local: Vec<(u32, f32)> = (0..rows)
            .flat_map(|r| (0..cols).map(move |c| (c, r)))
            .filter_map(|(c, r)| {
                let v = h[(r * cols + c) as usize];
                let peak = v.is_finite()
                    && v >= cfg.seed_min
                    && neighbours(c, r, cols, rows).all(|(cc, rr)| {
                        h[(rr * cols + cc) as usize].partial_cmp(&v)
                            != Some(std::cmp::Ordering::Greater)
                    });
                peak.then_some((r * cols + c, v))
            })
            .collect();
        local.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        out.extend(local.into_iter().take(cfg.seeds_per_label).map(|(i, _)| i));
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub fn cells_to_open(
    heats: &[Vec<f32>],
    open: &[bool],
    seed_cells: &[u32],
    cols: u32,
    rows: u32,
    round: u32,
    cfg: &ExpandCfg,
) -> Vec<u32> {
    let mut want = vec![false; open.len()];
    let near_seed = |c: u32, r: u32| {
        seed_cells.iter().any(|&s| {
            (c as i32 - (s % cols) as i32)
                .abs()
                .max((r as i32 - (s / cols) as i32).abs())
                <= cfg.radius as i32
        })
    };
    if round == 0 {
        for &s in seed_cells {
            for (cc, rr) in neighbours(s % cols, s / cols, cols, rows) {
                want[(rr * cols + cc) as usize] = true;
            }
        }
    } else {
        for r in 0..rows {
            for c in 0..cols {
                let i = (r * cols + c) as usize;
                if !open[i] || !near_seed(c, r) || !heats.iter().any(|h| h[i] >= cfg.grow_min) {
                    continue;
                }
                for (cc, rr) in neighbours(c, r, cols, rows) {
                    if near_seed(cc, rr) {
                        want[(rr * cols + cc) as usize] = true;
                    }
                }
            }
        }
    }
    (0..open.len())
        .filter(|&i| want[i] && !open[i])
        .map(|i| i as u32)
        .collect()
}

pub fn fill_holes(values: &mut [f32], open: &[bool], cols: u32, rows: u32) {
    let floor = values
        .iter()
        .zip(open)
        .filter(|(_, o)| **o)
        .map(|(v, _)| *v)
        .fold(f32::INFINITY, f32::min);
    let floor = if floor.is_finite() { floor } else { 0.0 };
    let snap = values.to_vec();
    for r in 0..rows {
        for c in 0..cols {
            let i = (r * cols + c) as usize;
            if open[i] {
                continue;
            }
            let min_nbr = neighbours(c, r, cols, rows)
                .filter(|&(cc, rr)| open[(rr * cols + cc) as usize])
                .map(|(cc, rr)| snap[(rr * cols + cc) as usize])
                .fold(f32::INFINITY, f32::min);
            values[i] = if min_nbr.is_finite() { min_nbr } else { floor };
        }
    }
}

pub type LabelHeatsOut = (Vec<(String, crate::locate::Heat, f32)>, PerforatedReport);

pub fn perforated_heats(
    tower: &VisionTower,
    grid: &PatchGrid,
    texts: &LabelTexts,
    locate: &LocateCfg,
    cfg: &PerforatedCfg,
    seed_mask: Option<&Mask>,
    logit_scale: f32,
    logit_bias: f32,
) -> Result<LabelHeatsOut> {
    let _ = seed_mask;
    let cols = grid.grid_w as u32;
    let rows = grid.grid_h as u32;
    let total = (cols * rows) as usize;
    let first = first_cells(cols, rows, cfg.pattern);
    let mut pass = tower.forward_sparse(grid, &first)?;
    let mut open = vec![false; total];
    for &c in &first {
        open[c as usize] = true;
    }
    let mut tokens_run = first.len() as u32;
    let mut opened = 0u32;
    let mut rounds_run = 0u32;

    let mut dense = vec![vec![0.0f32; tower.cfg.hidden]; total];
    for (&cell, feat) in pass.cells.iter().zip(tower.dense(&pass)?) {
        dense[cell as usize] = feat;
    }

    let mut heats_res = label_heats(&dense, cols, rows, texts, locate, logit_scale, logit_bias);
    if let Some(exp) = cfg.expand {
        let mut heat_vecs: Vec<Vec<f32>> = heats_res.iter().map(|(_, h, _)| h.values.clone()).collect();
        for (hv, _) in heat_vecs.iter_mut().zip(0..) {
            for (i, &o) in open.iter().enumerate() {
                if !o {
                    hv[i] = f32::NAN;
                }
            }
        }
        let seed_cells = seeds(&heat_vecs, cols, rows, &exp);
        for round in 0..exp.rounds {
            let todo = cells_to_open(&heat_vecs, &open, &seed_cells, cols, rows, round, &exp);
            if todo.is_empty() {
                break;
            }
            let ext = tower.extend_sparse(grid, &pass, &todo)?;
            tokens_run += todo.len() as u32;
            opened += todo.len() as u32;
            rounds_run += 1;
            for (&c, f) in ext.cells.iter().zip(tower.dense(&ext)?) {
                open[c as usize] = true;
                dense[c as usize] = f;
            }
            pass = tower.merge_sparse(&pass, &ext)?;
            heats_res = label_heats(&dense, cols, rows, texts, locate, logit_scale, logit_bias);
            heat_vecs = heats_res
                .iter()
                .map(|(_, h, _)| {
                    h.values
                        .iter()
                        .zip(&open)
                        .map(|(&v, &o)| if o { v } else { f32::NAN })
                        .collect()
                })
                .collect();
        }
    }

    for (_, h, _) in &mut heats_res {
        fill_holes(&mut h.values, &open, cols, rows);
    }

    Ok((
        heats_res,
        PerforatedReport {
            cells: total as u32,
            first: first.len() as u32,
            opened,
            tokens_run,
            rounds_run,
        },
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PerforationPolicy {
    Off,
    #[default]
    Auto,
    Force(PerforatedCfg),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpansionBudgetGuard {
    pub max_open_frac: f32,
    pub max_rounds: u32,
    pub glare_luma_min: u8,
    pub glare_min_contrast: f32,
}

impl Default for ExpansionBudgetGuard {
    fn default() -> Self {
        Self {
            max_open_frac: 0.65,
            max_rounds: 2,
            glare_luma_min: 250,
            glare_min_contrast: 2.0,
        }
    }
}

/// Resolves whether a vision grid uses sparse perforation (`PerforationPolicy::Auto` runs dense on GPU/<=216 patches).
pub fn resolve_perforation(
    policy: PerforationPolicy,
    is_cpu: bool,
    n_patches: usize,
) -> Option<PerforatedCfg> {
    match policy {
        PerforationPolicy::Off => None,
        PerforationPolicy::Force(cfg) => Some(cfg),
        PerforationPolicy::Auto => {
            if !is_cpu && n_patches <= 216 {
                None
            } else if is_cpu && n_patches > 96 {
                Some(PerforatedCfg::default())
            } else {
                None
            }
        }
    }
}

/// Detects specular glare-saturated patches (high luma + near-zero local contrast) to exclude from sparse expansion.
pub fn is_glare_saturated_patch(
    rgb: &Rgb,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    guard: &ExpansionBudgetGuard,
) -> bool {
    if w == 0 || h == 0 || rgb.width == 0 || rgb.height == 0 {
        return false;
    }
    let x1 = (x0 + w).min(rgb.width);
    let y1 = (y0 + h).min(rgb.height);
    let mut min_y = 255.0f32;
    let mut max_y = 0.0f32;
    let mut sum_y = 0.0f64;
    let mut cnt = 0usize;
    let sx = ((x1 - x0) / 4).max(1);
    let sy = ((y1 - y0) / 4).max(1);
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let p = rgb.px(x, y);
            let luma = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            min_y = min_y.min(luma);
            max_y = max_y.max(luma);
            sum_y += luma as f64;
            cnt += 1;
            x += sx;
        }
        y += sy;
    }
    if cnt == 0 {
        return false;
    }
    let mean_y = (sum_y / cnt as f64) as f32;
    mean_y >= guard.glare_luma_min as f32 && (max_y - min_y) < guard.glare_min_contrast
}

fn score_dense_cells(
    dense: &[Vec<f32>],
    cols: u32,
    rows: u32,
    texts: &LabelTexts,
    locate: &LocateCfg,
    logit_scale: f32,
    logit_bias: f32,
    bank_sizes: &[usize],
    bank_cohesions: &[f32],
    prejudice_weight: f32,
) -> Vec<(String, crate::locate::Heat, f32)> {
    if locate.scoring == LocateScoring::BankNeutral {
        label_heats_bank_neutral(
            dense,
            cols,
            rows,
            texts,
            bank_sizes,
            bank_cohesions,
            prejudice_weight,
        )
    } else {
        label_heats(dense, cols, rows, texts, locate, logit_scale, logit_bias)
    }
}

/// Device-adaptive minesweeper perforation with caller-supplied `BankNeutral` sizes, cohesions, and prejudice weight.
#[allow(clippy::too_many_arguments)]
pub fn perforated_gemma_heats_with_bank(
    tower: &GemmaVisionTower,
    head: &GemmaDensePatchHead,
    rgb: &Rgb,
    prep: &GemmaPreprocessed,
    texts: &LabelTexts,
    locate: &LocateCfg,
    cfg: &PerforatedCfg,
    guard: &ExpansionBudgetGuard,
    logit_scale: f32,
    logit_bias: f32,
    bank_sizes: &[usize],
    bank_cohesions: &[f32],
    prejudice_weight: f32,
) -> Result<LabelHeatsOut> {
    let (ph, pw) = prep.grid;
    let rows = ph as u32;
    let cols = pw as u32;
    let total = ph * pw;
    let cell_w = (rgb.width / cols.max(1)).max(1);
    let cell_h = (rgb.height / rows.max(1)).max(1);

    let glare_mask: Vec<bool> = (0..total)
        .map(|idx| {
            let r = (idx / pw) as u32;
            let c = (idx % pw) as u32;
            is_glare_saturated_patch(rgb, c * cell_w, r * cell_h, cell_w, cell_h, guard)
        })
        .collect();

    let raw_first = first_cells(cols, rows, cfg.pattern);
    let mut first: Vec<u32> = raw_first
        .iter()
        .copied()
        .filter(|&c| !glare_mask[c as usize])
        .collect();
    if first.is_empty() {
        first = raw_first;
    }

    let first_usize: Vec<usize> = first.iter().map(|&c| c as usize).collect();
    let mut pass = tower.forward_dense_sparse(prep, &first_usize, None)?;
    let mut open = vec![false; total];
    for &c in &first_usize {
        open[c] = true;
    }
    let mut tokens_run = first.len() as u32;
    let mut opened = 0u32;
    let mut rounds_run = 0u32;

    let unpack_grid = |grid: &lv_core::gemma_vision::GemmaDenseGrid| -> Vec<Vec<f32>> {
        let dim = grid.pooled_768.len();
        let mut dense = vec![vec![0.0f32; dim]; total];
        for (i, &cell) in grid.open_cells.iter().enumerate() {
            if cell < total {
                dense[cell] = grid.patch_embeds[i * dim..(i + 1) * dim].to_vec();
            }
        }
        dense
    };

    let mut dgrid = tower.encode_dense_grid_sparse(&pass, head)?;
    let mut dense = unpack_grid(&dgrid);
    let mut heats_res = score_dense_cells(
        &dense,
        cols,
        rows,
        texts,
        locate,
        logit_scale,
        logit_bias,
        bank_sizes,
        bank_cohesions,
        prejudice_weight,
    );

    let max_open = ((total as f32) * guard.max_open_frac.clamp(0.1, 1.0)).ceil() as usize;
    if let Some(exp) = cfg.expand {
        let rounds_cap = exp.rounds.min(guard.max_rounds);
        for round in 0..rounds_cap {
            let heat_vecs: Vec<Vec<f32>> = heats_res
                .iter()
                .map(|(_, h, _)| {
                    h.values
                        .iter()
                        .zip(&open)
                        .map(|(&v, &o)| if o { v } else { f32::NAN })
                        .collect()
                })
                .collect();
            let seed_cells = seeds(&heat_vecs, cols, rows, &exp);
            let mut todo: Vec<u32> = cells_to_open(&heat_vecs, &open, &seed_cells, cols, rows, round, &exp)
                .into_iter()
                .filter(|&c| !glare_mask[c as usize])
                .collect();
            if todo.is_empty() {
                break;
            }
            let current_open = pass.cells.len();
            if current_open + todo.len() > max_open {
                let avail = max_open.saturating_sub(current_open);
                if avail == 0 {
                    // Fallback to full dense pass once budget is exceeded.
                    let tap = tower.forward_dense_tap(prep, false, None)?;
                    let full_out = head.forward_masked(&tap.h_tap, prep.grid, &[])?;
                    let full_dim = full_out.pooled_768.len();
                    let full_dense: Vec<Vec<f32>> = (0..total)
                        .map(|c| full_out.patch_embeds[c * full_dim..(c + 1) * full_dim].to_vec())
                        .collect();
                    let full_heats = score_dense_cells(
                        &full_dense,
                        cols,
                        rows,
                        texts,
                        locate,
                        logit_scale,
                        logit_bias,
                        bank_sizes,
                        bank_cohesions,
                        prejudice_weight,
                    );
                    return Ok((
                        full_heats,
                        PerforatedReport {
                            cells: total as u32,
                            first: first.len() as u32,
                            opened: (total - first.len()) as u32,
                            tokens_run: total as u32,
                            rounds_run: rounds_run + 1,
                        },
                    ));
                }
                todo.truncate(avail);
            }
            let todo_usize: Vec<usize> = todo.iter().map(|&c| c as usize).collect();
            let ext = tower.extend_dense_sparse(prep, &pass, &todo_usize, None)?;
            pass = tower.merge_dense_sparse(&pass, &ext)?;
            tokens_run += todo.len() as u32;
            opened += todo.len() as u32;
            rounds_run += 1;
            for c in todo_usize {
                open[c] = true;
            }
            dgrid = tower.encode_dense_grid_sparse(&pass, head)?;
            dense = unpack_grid(&dgrid);
            heats_res = score_dense_cells(
                &dense,
                cols,
                rows,
                texts,
                locate,
                logit_scale,
                logit_bias,
                bank_sizes,
                bank_cohesions,
                prejudice_weight,
            );
        }
    }

    for (_, h, _) in &mut heats_res {
        fill_holes(&mut h.values, &open, cols, rows);
    }
    Ok((
        heats_res,
        PerforatedReport {
            cells: total as u32,
            first: first.len() as u32,
            opened,
            tokens_run,
            rounds_run,
        },
    ))
}

/// Device-adaptive 16x16 minesweeper perforation over Gemma-2 `VisionTower` + `Masked Partial DWConv3x3` head.
#[allow(clippy::too_many_arguments)]
pub fn perforated_gemma_heats(
    tower: &GemmaVisionTower,
    head: &GemmaDensePatchHead,
    rgb: &Rgb,
    prep: &GemmaPreprocessed,
    texts: &LabelTexts,
    locate: &LocateCfg,
    cfg: &PerforatedCfg,
    guard: &ExpansionBudgetGuard,
    logit_scale: f32,
    logit_bias: f32,
) -> Result<LabelHeatsOut> {
    let n = texts.labels.len();
    let sizes = vec![1usize; n];
    let cohesions = vec![0.0f32; n];
    perforated_gemma_heats_with_bank(
        tower,
        head,
        rgb,
        prep,
        texts,
        locate,
        cfg,
        guard,
        logit_scale,
        logit_bias,
        &sizes,
        &cohesions,
        0.5,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use candle_core::Device;
    use lv_core::gemma_vision::{preprocess_dense, RgbImage as GemmaRgb};
    use premium_discount_distill::heads::DensePatchHeadConfig;

    #[test]
    fn glare_guard_and_perforation_policy_behave_as_designed() {
        let guard = ExpansionBudgetGuard::default();
        let glare = Rgb::new(16, 16, vec![254u8; 16 * 16 * 3]);
        assert!(is_glare_saturated_patch(&glare, 0, 0, 16, 16, &guard));

        let textured_px: Vec<u8> = (0..(16 * 16 * 3))
            .map(|i| if (i / 3) % 2 == 0 { 20 } else { 200 })
            .collect();
        let textured = Rgb::new(16, 16, textured_px);
        assert!(!is_glare_saturated_patch(&textured, 0, 0, 16, 16, &guard));

        assert!(resolve_perforation(PerforationPolicy::Auto, false, 216).is_none());
        assert!(resolve_perforation(PerforationPolicy::Auto, true, 216).is_some());
        assert!(resolve_perforation(PerforationPolicy::Off, true, 216).is_none());
    }

    #[test]
    fn perforated_gemma_heats_uses_masked_dwconv_and_budget_guard() {
        let tower = GemmaVisionTower::synthetic_for_tests(1, &Device::Cpu).unwrap();
        let head = GemmaDensePatchHead::synthetic_for_tests(
            DensePatchHeadConfig::default(),
            88,
            &Device::Cpu,
        )
        .unwrap();
        let px: Vec<u8> = (0..(64 * 48 * 3)).map(|i| ((i * 29) % 251) as u8).collect();
        let rgb = Rgb::new(64, 48, px.clone());
        let prep = preprocess_dense(&GemmaRgb::new(64, 48, px).unwrap(), 12).unwrap();
        let mut v0 = vec![0.0f32; 768];
        v0[0] = 1.0;
        let texts = LabelTexts {
            labels: vec![("item".into(), v0, None)],
            background: Vec::new(),
        };
        let cfg = PerforatedCfg {
            pattern: PerfPattern::Checker,
            expand: Some(ExpandCfg { seed_min: -1e6, grow_min: -1e6, radius: 1, seeds_per_label: 1, rounds: 1 }),
        };
        let (heats, rep) = perforated_gemma_heats(
            &tower,
            &head,
            &rgb,
            &prep,
            &texts,
            &LocateCfg { scoring: LocateScoring::Cosine, ..LocateCfg::default() },
            &cfg,
            &ExpansionBudgetGuard::default(),
            10.0,
            -1.0,
        )
        .unwrap();
        assert_eq!(heats.len(), 1);
        assert_eq!(rep.cells, 12);
        assert!(rep.tokens_run <= 12);
    }

    #[test]
    fn perforated_gemma_heats_with_bank_applies_gumbel_cohesion_penalty() {
        let tower = GemmaVisionTower::synthetic_for_tests(1, &Device::Cpu).unwrap();
        let head = GemmaDensePatchHead::synthetic_for_tests(
            DensePatchHeadConfig::default(),
            88,
            &Device::Cpu,
        )
        .unwrap();
        let px: Vec<u8> = (0..(64 * 48 * 3)).map(|i| ((i * 29) % 251) as u8).collect();
        let rgb = Rgb::new(64, 48, px.clone());
        let prep = preprocess_dense(&GemmaRgb::new(64, 48, px).unwrap(), 12).unwrap();
        let mut v0 = vec![0.0f32; 768];
        v0[0] = 1.0;
        let texts = LabelTexts {
            labels: vec![("item".into(), v0, None)],
            background: Vec::new(),
        };
        let cfg = PerforatedCfg {
            pattern: PerfPattern::Checker,
            expand: None,
        };
        let locate_bn = LocateCfg {
            scoring: LocateScoring::BankNeutral,
            ..LocateCfg::default()
        };
        let (heats_k1, _) = perforated_gemma_heats_with_bank(
            &tower,
            &head,
            &rgb,
            &prep,
            &texts,
            &locate_bn,
            &cfg,
            &ExpansionBudgetGuard::default(),
            10.0,
            -1.0,
            &[1],
            &[0.0],
            0.5,
        )
        .unwrap();
        let (heats_k19, _) = perforated_gemma_heats_with_bank(
            &tower,
            &head,
            &rgb,
            &prep,
            &texts,
            &locate_bn,
            &cfg,
            &ExpansionBudgetGuard::default(),
            10.0,
            -1.0,
            &[19],
            &[0.35],
            0.5,
        )
        .unwrap();
        assert!(
            heats_k1[0].2 > heats_k19[0].2 + 0.5,
            "expected non-zero Gumbel cohesion penalty for k=19 vs k=1 (k1={}, k19={})",
            heats_k1[0].2,
            heats_k19[0].2
        );
    }
}
