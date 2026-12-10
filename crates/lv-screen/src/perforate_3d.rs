//! 3D spatiotemporal checkerboard + Minesweeper Halo BFS perforation (`K10`).
//!
//! Designed for Wan2.1-VACE-1.3B 480p latent patch grids (`21 x 30 x 52 = 32,760` tokens),
//! where a 1-bit occupancy bitmap takes exactly `4,095 bytes <= 12 KiB` LDS on RDNA2, enabling
//! lockstep compaction across `blocks[3..29]` + `vace_blocks[2..14]`, Step-4 dense restoration
//! with cached Step-3 VACE hint slab reuse (`503.9 MiB`), closed-cluster `kv_log_mass` attention
//! summaries, and 6-neighbor ODE velocity hole interpolation.

use anyhow::{bail, Result};
use std::collections::VecDeque;

/// Maximum 1-bit grid budget that fits comfortably in RDNA2 12 KiB LDS (`4,095 B` for 480p).
pub const K10_LDS_BITMAP_BUDGET_BYTES: usize = 12 * 1024;
/// Cached Step-3 VACE hint slab footprint reused during Step 4 (`MiB`).
pub const STEP3_VACE_SLAB_REUSE_MIB: f32 = 503.9;

/// 3D spatiotemporal token grid `(frames, rows, cols)` for Wan2.1-VACE latent patches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Perforate3dGrid {
    pub frames: usize,
    pub rows: usize,
    pub cols: usize,
}

impl Perforate3dGrid {
    /// Canonical Wan2.1 480p latent grid: `21 x 30 x 52 = 32,760` tokens (`4,095 B` bitmap).
    pub const fn wan480p() -> Self {
        Self {
            frames: 21,
            rows: 30,
            cols: 52,
        }
    }

    pub const fn total_tokens(&self) -> usize {
        self.frames * self.rows * self.cols
    }

    /// Packed 1-bit occupancy bitmap byte length (`(N + 7) / 8`).
    pub const fn bitmap_bytes(&self) -> usize {
        self.total_tokens().div_ceil(8)
    }

    pub const fn fits_lds_12kib(&self) -> bool {
        self.bitmap_bytes() <= K10_LDS_BITMAP_BUDGET_BYTES
    }

    #[inline]
    pub const fn idx(&self, t: usize, r: usize, c: usize) -> usize {
        (t * self.rows + r) * self.cols + c
    }

    #[inline]
    pub const fn coords(&self, idx: usize) -> (usize, usize, usize) {
        let rc = self.rows * self.cols;
        let t = idx / rc;
        let rem = idx % rc;
        let r = rem / self.cols;
        let c = rem % self.cols;
        (t, r, c)
    }

    /// Returns up to 6 immediate spatiotemporal neighbors (`±t, ±r, ±c`).
    pub fn neighbors6(&self, idx: usize) -> [Option<usize>; 6] {
        let (t, r, c) = self.coords(idx);
        [
            if t > 0 { Some(self.idx(t - 1, r, c)) } else { None },
            if t + 1 < self.frames { Some(self.idx(t + 1, r, c)) } else { None },
            if r > 0 { Some(self.idx(t, r - 1, c)) } else { None },
            if r + 1 < self.rows { Some(self.idx(t, r + 1, c)) } else { None },
            if c > 0 { Some(self.idx(t, r, c - 1)) } else { None },
            if c + 1 < self.cols { Some(self.idx(t, r, c + 1)) } else { None },
        ]
    }
}

/// Configuration for `K10` 3D minesweeper BFS and `NetGainGate` profitability bypass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Perforate3dCfg {
    /// Cosine dissimilarity threshold (`1 - cos(u, v) >= thresh`) triggering frontier expansion.
    pub cosine_boundary_threshold: f32,
    /// Number of 6-neighbor BFS halo hops around detected frontier tokens (`1..=2`).
    pub halo_hops: u8,
    /// `NetGainGate`: if `open_ratio >= net_gain_max_open_ratio`, bypass sparse compaction to dense.
    pub net_gain_max_open_ratio: f32,
    /// `NetGainGate`: if `open_tokens <= net_gain_min_open_tokens`, bypass tiny-open sparse launch.
    pub net_gain_min_open_tokens: usize,
}

impl Default for Perforate3dCfg {
    fn default() -> Self {
        Self {
            cosine_boundary_threshold: 0.12,
            halo_hops: 2,
            net_gain_max_open_ratio: 0.92,
            net_gain_min_open_tokens: 32,
        }
    }
}

impl Perforate3dCfg {
    /// Multi-tier ROI configuration bypassing sparse compaction to dense K4/K6 when
    /// `open_ratio >= 0.72` (e.g., native 480x480 close-up facial ROI).
    pub fn multi_tier_roi() -> Self {
        Self {
            cosine_boundary_threshold: 0.12,
            halo_hops: 2,
            net_gain_max_open_ratio: 0.72,
            net_gain_min_open_tokens: 32,
        }
    }
}

/// Output state of 3D checkerboard seeding + minesweeper halo expansion.
#[derive(Debug, Clone, PartialEq)]
pub struct Perforate3dState {
    pub grid: Perforate3dGrid,
    pub open_mask: Vec<bool>,
    pub bitmap_1bit: Vec<u8>,
    pub frontier_indices: Vec<usize>,
    pub open_indices: Vec<usize>,
    pub closed_indices: Vec<usize>,
    pub open_ratio: f32,
    pub bypass_to_dense: bool,
}

/// Packs boolean token occupancy into LSB-first 1-bit LDS bitmap bytes.
pub fn pack_1bit_bitmap(open_mask: &[bool]) -> Vec<u8> {
    let mut out = vec![0u8; open_mask.len().div_ceil(8)];
    for (i, &open) in open_mask.iter().enumerate() {
        if open {
            out[i >> 3] |= 1u8 << (i & 7);
        }
    }
    out
}

/// Initializes shallow probe mask with optional ROI pre-pinning: opens 3D checkerboard
/// `((t ^ r ^ c) & 1) == 0`, active VACE reactive `M == 1`, and pinned small ROI anchors
/// (`pin_roi_mask`: face landmarks, visible hand patches, and `∂M` edit seam ring) so no
/// small ROI detail is ever dropped during checkerboard probing.
pub fn checkerboard_3d_init_with_roi_pins(
    grid: &Perforate3dGrid,
    vace_reactive_mask: Option<&[u8]>,
    pin_roi_mask: Option<&[u8]>,
) -> Result<Vec<bool>> {
    let total = grid.total_tokens();
    if total == 0 {
        bail!("Perforate3dGrid must have non-zero dimensions");
    }
    if let Some(m) = vace_reactive_mask {
        if m.len() != total {
            bail!("vace_reactive_mask length {} != grid tokens {total}", m.len());
        }
    }
    if let Some(p) = pin_roi_mask {
        if p.len() != total {
            bail!("pin_roi_mask length {} != grid tokens {total}", p.len());
        }
    }
    let mut open = vec![false; total];
    for t in 0..grid.frames {
        for r in 0..grid.rows {
            for c in 0..grid.cols {
                let idx = grid.idx(t, r, c);
                let checker = ((t ^ r ^ c) & 1) == 0;
                let reactive = vace_reactive_mask.is_some_and(|m| m[idx] != 0);
                let pinned = pin_roi_mask.is_some_and(|p| p[idx] != 0);
                open[idx] = checker || reactive || pinned;
            }
        }
    }
    Ok(open)
}

/// Initializes shallow probe mask: opens 3D checkerboard `((t ^ r ^ c) & 1) == 0` plus any
/// active VACE reactive mask `M == 1` seeds.
pub fn checkerboard_3d_init(grid: &Perforate3dGrid, vace_reactive_mask: Option<&[u8]>) -> Result<Vec<bool>> {
    checkerboard_3d_init_with_roi_pins(grid, vace_reactive_mask, None)
}

/// Exact single-span FlashMask-3 `(LTS, LTE, UTS, UTE)` description after front-contiguous
/// `open_idx` compaction of disjoint small ROI islands (`face`, `hands`, `∂M` seam).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashMask3SingleSpan {
    pub s_open: usize,
    pub s_sum: usize,
    pub s_pad: usize,
    pub lts: u32,
    pub lte: u32,
    pub uts: u32,
    pub ute: u32,
}

impl FlashMask3SingleSpan {
    #[inline]
    pub const fn is_masked(&self, q: usize, k: usize) -> bool {
        if q >= self.s_pad || k >= self.s_pad {
            return true;
        }
        if k >= self.s_open + self.s_sum {
            return true;
        }
        (self.lts as usize <= q && q < self.lte as usize)
            || (self.uts as usize <= q && q < self.ute as usize)
    }
}

/// Front-contiguous compaction permutation (`[0..s_open)` active, `[s_open..s_open+s_sum)`
/// closed cluster summaries, `[s_open+s_sum..s_pad)` pad) eliminating multi-island (>2 span)
/// FlashMask-3 breaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContiguousCompactionLayout {
    pub open_idx: Vec<usize>,
    pub inv_idx: Vec<Option<usize>>,
    pub flashmask: FlashMask3SingleSpan,
}

/// Permutes active tokens (including multiple disjoint pinned ROI islands) into contiguous front
/// range `[0..s_open)` followed by `summary_tokens` closed-hole `kv_log_mass` summary slots and
/// padded to `pad_multiple`, producing single lower-triangular FlashMask-3 bounds
/// `(LTS = s_open, LTE = s_pad, UTS = 0, UTE = 0)`.
pub fn build_contiguous_open_compaction(
    state: &Perforate3dState,
    summary_tokens: usize,
    pad_multiple: usize,
) -> Result<ContiguousCompactionLayout> {
    let total = state.open_mask.len();
    if total == 0 {
        bail!("build_contiguous_open_compaction requires non-empty state");
    }
    let s_open = state.open_indices.len();
    let s_sum = if state.closed_indices.is_empty() { 0 } else { summary_tokens };
    let used = s_open + s_sum;
    let align = pad_multiple.max(1);
    let s_pad = used.next_multiple_of(align);

    let mut inv_idx = vec![None; total];
    for (compact_pos, &orig_idx) in state.open_indices.iter().enumerate() {
        inv_idx[orig_idx] = Some(compact_pos);
    }

    Ok(ContiguousCompactionLayout {
        open_idx: state.open_indices.clone(),
        inv_idx,
        flashmask: FlashMask3SingleSpan {
            s_open,
            s_sum,
            s_pad,
            lts: s_open as u32,
            lte: s_pad as u32,
            uts: 0,
            ute: 0,
        },
    })
}

#[inline]
fn unit_cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = (na * nb).sqrt();
    if denom <= 1e-12 {
        1.0
    } else {
        (dot / denom).clamp(-1.0, 1.0)
    }
}

/// Detects 6-neighbor cosine dissimilarity boundaries and runs bounded BFS halo opening,
/// enforcing `NetGainGate` (`>= 92%` open or `<= 32` open -> dense bypass).
pub fn minesweeper_3d_expand(
    grid: &Perforate3dGrid,
    initial_open: &[bool],
    features: &[f32],
    feat_dim: usize,
    cfg: &Perforate3dCfg,
) -> Result<Perforate3dState> {
    let total = grid.total_tokens();
    if total == 0 || feat_dim == 0 {
        bail!("grid total_tokens and feat_dim must be non-zero");
    }
    if initial_open.len() != total {
        bail!("initial_open len {} != total_tokens {total}", initial_open.len());
    }
    if features.len() != total * feat_dim {
        bail!("features len {} != total_tokens * feat_dim ({})", features.len(), total * feat_dim);
    }

    let mut frontier_flag = vec![false; total];
    let mut frontier_indices = Vec::new();
    let mut queue = VecDeque::new();

    for i in 0..total {
        let fi = &features[i * feat_dim..(i + 1) * feat_dim];
        for nb in grid.neighbors6(i).into_iter().flatten() {
            if nb <= i {
                continue;
            }
            // Only inspect edges touching at least one initially open probe token.
            if !initial_open[i] && !initial_open[nb] {
                continue;
            }
            let fnb = &features[nb * feat_dim..(nb + 1) * feat_dim];
            let dist = 1.0 - unit_cosine_similarity(fi, fnb);
            if dist >= cfg.cosine_boundary_threshold {
                if !frontier_flag[i] {
                    frontier_flag[i] = true;
                    frontier_indices.push(i);
                    queue.push_back((i, 0u8));
                }
                if !frontier_flag[nb] {
                    frontier_flag[nb] = true;
                    frontier_indices.push(nb);
                    queue.push_back((nb, 0u8));
                }
            }
        }
    }

    let mut open_mask = initial_open.to_vec();
    for &idx in &frontier_indices {
        open_mask[idx] = true;
    }

    let max_hops = cfg.halo_hops;
    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_hops {
            continue;
        }
        for nb in grid.neighbors6(cur).into_iter().flatten() {
            if !open_mask[nb] {
                open_mask[nb] = true;
                queue.push_back((nb, depth + 1));
            } else if depth + 1 < max_hops && !frontier_flag[nb] {
                frontier_flag[nb] = true;
                queue.push_back((nb, depth + 1));
            }
        }
    }

    let mut open_indices = Vec::new();
    let mut closed_indices = Vec::new();
    for (idx, &is_open) in open_mask.iter().enumerate() {
        if is_open {
            open_indices.push(idx);
        } else {
            closed_indices.push(idx);
        }
    }

    let open_ratio = (open_indices.len() as f32) / (total as f32);
    let bypass_to_dense =
        open_ratio >= cfg.net_gain_max_open_ratio || open_indices.len() <= cfg.net_gain_min_open_tokens;
    frontier_indices.sort_unstable();
    let bitmap_1bit = pack_1bit_bitmap(&open_mask);

    Ok(Perforate3dState {
        grid: *grid,
        open_mask,
        bitmap_1bit,
        frontier_indices,
        open_indices,
        closed_indices,
        open_ratio,
        bypass_to_dense,
    })
}

/// Lockstep compaction plan synchronizing `blocks[3..=29]` and `vace_blocks[2..=14]`, plus
/// Step-4 dense restoration (`100%` open) with reuse of Step-3 cached VACE hint slabs.
#[derive(Debug, Clone, PartialEq)]
pub struct DualBranchLockstepPlan {
    pub step_idx: usize,
    pub main_sparse_start: usize,
    pub main_sparse_end_inclusive: usize,
    pub vace_sparse_start: usize,
    pub vace_sparse_end_inclusive: usize,
    pub step4_full_dense: bool,
    pub reuse_step3_vace_slabs: bool,
    pub vace_blocks_skipped_step4: usize,
    pub vace_slab_reuse_mib: f32,
    pub open_indices: Vec<usize>,
    pub main_keep_ratio: f32,
}

impl DualBranchLockstepPlan {
    /// Builds lockstep execution plan for diffusion step `1..=4` (1-based).
    pub fn for_step(step_idx: usize, state: &Perforate3dState) -> Result<Self> {
        if !(1..=4).contains(&step_idx) {
            bail!("Wan 4-step schedule expects step_idx in 1..=4, got {step_idx}");
        }
        let total = state.open_mask.len();
        let (step4_full_dense, reuse_step3_vace_slabs, vace_blocks_skipped_step4, open_indices) =
            if step_idx == 4 {
                (true, true, 15, (0..total).collect::<Vec<usize>>())
            } else if state.bypass_to_dense || step_idx <= 2 {
                (false, false, 0, (0..total).collect::<Vec<usize>>())
            } else {
                (false, false, 0, state.open_indices.clone())
            };
        let main_keep_ratio = (open_indices.len() as f32) / (total.max(1) as f32);
        Ok(Self {
            step_idx,
            main_sparse_start: 3,
            main_sparse_end_inclusive: 29,
            vace_sparse_start: 2,
            vace_sparse_end_inclusive: 14,
            step4_full_dense,
            reuse_step3_vace_slabs,
            vace_blocks_skipped_step4,
            vace_slab_reuse_mib: if reuse_step3_vace_slabs {
                STEP3_VACE_SLAB_REUSE_MIB
            } else {
                0.0
            },
            open_indices,
            main_keep_ratio,
        })
    }
}

/// Summary representation of closed background cluster for Log-Mass Attention.
#[derive(Debug, Clone, PartialEq)]
pub struct ClusteredHoleSummary {
    pub closed_count: usize,
    pub kv_log_mass: f32,
    pub mean_feature: Vec<f32>,
}

impl ClusteredHoleSummary {
    /// Aggregates closed background tokens into one representative vector + `ln(closed_count)` mass.
    pub fn from_closed(closed_indices: &[usize], features: &[f32], feat_dim: usize) -> Result<Self> {
        if feat_dim == 0 {
            bail!("feat_dim must be non-zero");
        }
        if closed_indices.is_empty() {
            return Ok(Self {
                closed_count: 0,
                kv_log_mass: 0.0,
                mean_feature: vec![0.0; feat_dim],
            });
        }
        let mut mean = vec![0.0f32; feat_dim];
        for &idx in closed_indices {
            let start = idx * feat_dim;
            let end = start + feat_dim;
            if end > features.len() {
                bail!("closed index {idx} out of bounds for features len {}", features.len());
            }
            for (dst, &v) in mean.iter_mut().zip(&features[start..end]) {
                *dst += v;
            }
        }
        let inv = 1.0f32 / (closed_indices.len() as f32);
        for dst in &mut mean {
            *dst *= inv;
        }
        Ok(Self {
            closed_count: closed_indices.len(),
            kv_log_mass: (closed_indices.len() as f32).ln(),
            mean_feature: mean,
        })
    }
}

/// Restores velocity predictions for any un-opened `M == 1` holes via 6-neighbor averaging
/// (with global open-mean fallback if all 6 neighbors are closed) to keep ODE trajectories smooth.
pub fn interpolate_hole_velocities_m1(
    grid: &Perforate3dGrid,
    open_mask: &[bool],
    vace_reactive_mask: Option<&[u8]>,
    velocities: &mut [f32],
    feat_dim: usize,
) -> Result<usize> {
    let total = grid.total_tokens();
    if feat_dim == 0 || open_mask.len() != total || velocities.len() != total * feat_dim {
        bail!("invalid buffer lengths for interpolate_hole_velocities_m1");
    }
    if let Some(m) = vace_reactive_mask {
        if m.len() != total {
            bail!("vace_reactive_mask len {} != total {total}", m.len());
        }
    }

    let snapshot = velocities.to_vec();
    let mut global_open_mean = vec![0.0f32; feat_dim];
    let mut open_cnt = 0usize;
    for idx in 0..total {
        if open_mask[idx] {
            open_cnt += 1;
            let src = &snapshot[idx * feat_dim..(idx + 1) * feat_dim];
            for (dst, &v) in global_open_mean.iter_mut().zip(src.iter()) {
                *dst += v;
            }
        }
    }
    if open_cnt > 0 {
        let inv = 1.0f32 / (open_cnt as f32);
        for dst in &mut global_open_mean {
            *dst *= inv;
        }
    }

    let mut filled = 0usize;
    for idx in 0..total {
        let is_m1 = vace_reactive_mask.is_none_or(|m| m[idx] != 0);
        if open_mask[idx] || !is_m1 {
            continue;
        }
        let mut acc = vec![0.0f32; feat_dim];
        let mut nb_open = 0usize;
        for nb in grid.neighbors6(idx).into_iter().flatten() {
            if open_mask[nb] {
                nb_open += 1;
                let src = &snapshot[nb * feat_dim..(nb + 1) * feat_dim];
                for (dst, &v) in acc.iter_mut().zip(src.iter()) {
                    *dst += v;
                }
            }
        }
        let dst = &mut velocities[idx * feat_dim..(idx + 1) * feat_dim];
        if nb_open > 0 {
            let inv = 1.0f32 / (nb_open as f32);
            for (d, a) in dst.iter_mut().zip(acc.into_iter()) {
                *d = a * inv;
            }
        } else {
            dst.copy_from_slice(&global_open_mean);
        }
        filled += 1;
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wan480p_grid_fits_within_4095_byte_12kib_lds_budget() {
        let grid = Perforate3dGrid::wan480p();
        assert_eq!(grid.total_tokens(), 32_760);
        assert_eq!(grid.bitmap_bytes(), 4_095);
        assert!(grid.fits_lds_12kib());

        let init = checkerboard_3d_init(&grid, None).unwrap();
        assert_eq!(init.iter().filter(|&&b| b).count(), 16_380);
        let packed = pack_1bit_bitmap(&init);
        assert_eq!(packed.len(), 4_095);
        for (i, &b) in init.iter().enumerate() {
            let bit = (packed[i >> 3] >> (i & 7)) & 1;
            assert_eq!(bit == 1, b);
        }
    }

    #[test]
    fn minesweeper_expands_motion_boundary_halo_and_enforces_net_gain_and_step4() {
        let grid = Perforate3dGrid {
            frames: 4,
            rows: 8,
            cols: 8,
        };
        let n = grid.total_tokens();
        let d = 4usize;
        // Uniform background `[1, 0, 0, 0]`, moving character at `r in 3..=4, c in 3..=4` `[0, 1, 0, 0]`.
        let mut features = vec![0.0f32; n * d];
        for t in 0..grid.frames {
            for r in 0..grid.rows {
                for c in 0..grid.cols {
                    let i = grid.idx(t, r, c);
                    if (3..=4).contains(&r) && (3..=4).contains(&c) {
                        features[i * d + 1] = 1.0;
                    } else {
                        features[i * d] = 1.0;
                    }
                }
            }
        }

        let init = checkerboard_3d_init(&grid, None).unwrap();
        let cfg = Perforate3dCfg {
            cosine_boundary_threshold: 0.25,
            halo_hops: 1,
            net_gain_max_open_ratio: 0.92,
            net_gain_min_open_tokens: 32,
        };
        let state = minesweeper_3d_expand(&grid, &init, &features, d, &cfg).unwrap();
        assert!(!state.frontier_indices.is_empty());
        assert!(state.open_indices.len() > n / 2);
        assert!(!state.bypass_to_dense);
        // Every motion interior token `(t, 3..=4, 3..=4)` was within 1-hop of a boundary edge -> open.
        for t in 0..grid.frames {
            for r in 3..=4 {
                for c in 3..=4 {
                    assert!(state.open_mask[grid.idx(t, r, c)]);
                }
            }
        }

        let step3 = DualBranchLockstepPlan::for_step(3, &state).unwrap();
        assert!(!step3.step4_full_dense);
        assert!(!step3.reuse_step3_vace_slabs);
        assert_eq!(step3.open_indices, state.open_indices);
        assert_eq!((step3.main_sparse_start, step3.main_sparse_end_inclusive), (3, 29));
        assert_eq!((step3.vace_sparse_start, step3.vace_sparse_end_inclusive), (2, 14));

        let step4 = DualBranchLockstepPlan::for_step(4, &state).unwrap();
        assert!(step4.step4_full_dense);
        assert!(step4.reuse_step3_vace_slabs);
        assert_eq!(step4.vace_blocks_skipped_step4, 15);
        assert!((step4.vace_slab_reuse_mib - 503.9).abs() < 1e-4);
        assert_eq!(step4.open_indices.len(), n);

        // NetGainGate >= 92% open triggers bypass_to_dense.
        let mostly_open = vec![true; n];
        let dense_state = minesweeper_3d_expand(&grid, &mostly_open, &features, d, &cfg).unwrap();
        assert!(dense_state.bypass_to_dense);

        // NetGainGate <= 32 open triggers bypass_to_dense.
        let mut tiny_open = vec![false; n];
        for i in 0..16 {
            tiny_open[i] = true;
        }
        let tiny_state = minesweeper_3d_expand(&grid, &tiny_open, &features, d, &cfg).unwrap();
        assert!(tiny_state.bypass_to_dense);
    }

    #[test]
    fn clustered_hole_log_mass_and_m1_hole_velocity_interpolation_work() {
        let grid = Perforate3dGrid {
            frames: 2,
            rows: 4,
            cols: 4,
        };
        let n = grid.total_tokens();
        let d = 2usize;
        let feats = vec![2.0f32; n * d];
        let closed: Vec<usize> = (0..10).collect();
        let summary = ClusteredHoleSummary::from_closed(&closed, &feats, d).unwrap();
        assert_eq!(summary.closed_count, 10);
        assert!((summary.kv_log_mass - (10.0f32).ln()).abs() < 1e-6);
        assert_eq!(summary.mean_feature, vec![2.0, 2.0]);

        let mut open_mask = vec![false; n];
        let mut vace_mask = vec![0u8; n];
        let hole_idx = grid.idx(0, 1, 1);
        vace_mask[hole_idx] = 1;
        let mut velocities = vec![0.0f32; n * d];
        for nb in grid.neighbors6(hole_idx).into_iter().flatten() {
            open_mask[nb] = true;
            velocities[nb * d] = 4.0;
            velocities[nb * d + 1] = -2.0;
        }
        let filled = interpolate_hole_velocities_m1(&grid, &open_mask, Some(&vace_mask), &mut velocities, d).unwrap();
        assert_eq!(filled, 1);
        assert!((velocities[hole_idx * d] - 4.0).abs() < 1e-6);
        assert!((velocities[hole_idx * d + 1] + 2.0).abs() < 1e-6);
    }

    #[test]
    fn roi_pin_front_compaction_single_span_flashmask_and_log_mass_softmax_hold() {
        // 3 disjoint small ROI islands (face, left hand, right hand/∂M) on 2x10x10 grid = 200 tokens
        let grid = Perforate3dGrid {
            frames: 2,
            rows: 10,
            cols: 10,
        };
        let n = grid.total_tokens();
        let d = 8usize;
        let mut pin_roi = vec![0u8; n];
        let roi_coords = [(0usize, 1usize, 1usize), (0, 5, 7), (1, 8, 2), (1, 8, 3)];
        for &(t, r, c) in &roi_coords {
            pin_roi[grid.idx(t, r, c)] = 1;
        }

        // Uniform background + small ROI perturbation to keep most background closed
        let mut features = vec![0.0f32; n * d];
        for i in 0..n {
            features[i * d] = 1.0;
        }
        for &(t, r, c) in &roi_coords {
            let idx = grid.idx(t, r, c);
            features[idx * d] = 0.0;
            features[idx * d + 1] = 1.0;
        }

        // Only pin ROI + selected VACE seeds without full checkerboard to test disjoint island compaction
        let mut open_init = vec![false; n];
        for (i, &p) in pin_roi.iter().enumerate() {
            if p != 0 {
                open_init[i] = true;
            }
        }
        let cfg = Perforate3dCfg {
            cosine_boundary_threshold: 0.25,
            halo_hops: 1,
            ..Perforate3dCfg::multi_tier_roi()
        };
        let state = minesweeper_3d_expand(&grid, &open_init, &features, d, &cfg).unwrap();
        assert!(!state.bypass_to_dense);

        // Verify all checkerboard+pin helper also retains every pinned ROI token 100%
        let chk_pinned = checkerboard_3d_init_with_roi_pins(&grid, None, Some(&pin_roi)).unwrap();
        for &(t, r, c) in &roi_coords {
            assert!(chk_pinned[grid.idx(t, r, c)], "pinned ROI token must never drop");
            assert!(state.open_mask[grid.idx(t, r, c)]);
        }

        let layout = build_contiguous_open_compaction(&state, 1, 16).unwrap();
        let fm = layout.flashmask;
        assert_eq!(fm.lts as usize, fm.s_open);
        assert_eq!(fm.lte as usize, fm.s_pad);
        assert_eq!((fm.uts, fm.ute), (0, 0));
        assert!(fm.s_pad.is_multiple_of(16));
        for &(t, r, c) in &roi_coords {
            let pos = layout.inv_idx[grid.idx(t, r, c)].unwrap();
            assert!(pos < fm.s_open);
        }
        for q in 0..fm.s_open {
            for k in 0..(fm.s_open + fm.s_sum) {
                assert!(!fm.is_masked(q, k));
            }
            for k in (fm.s_open + fm.s_sum)..fm.s_pad {
                assert!(fm.is_masked(q, k));
            }
        }

        // p_open > 0.72 NetGainGate auto-bypass on close-up ROI
        let mut high_open = vec![false; n];
        for x in high_open.iter_mut().take((n * 3) / 4) {
            *x = true;
        }
        let dense_bypass = minesweeper_3d_expand(&grid, &high_open, &features, d, &cfg).unwrap();
        assert!(dense_bypass.bypass_to_dense);

        // Exact softmax equivalence via ClusteredHoleSummary kv_log_mass (drift <= 0.051%)
        let summary = ClusteredHoleSummary::from_closed(&state.closed_indices, &features, d).unwrap();
        let q = [0.7f32, -0.3, 0.2, 0.1, 0.0, 0.0, 0.0, 0.0];
        let inv_sqrt_d = 1.0f32 / (d as f32).sqrt();
        let mut logits_dense = Vec::with_capacity(n);
        for i in 0..n {
            let dot: f32 = (0..d).map(|c| q[c] * features[i * d + c]).sum();
            logits_dense.push(dot * inv_sqrt_d);
        }
        let max_d = logits_dense.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exp_d: Vec<f32> = logits_dense.iter().map(|&l| (l - max_d).exp()).collect();
        let sum_d: f32 = exp_d.iter().sum();

        let mut logits_comp = Vec::with_capacity(fm.s_open + 1);
        for &orig in &layout.open_idx {
            let dot: f32 = (0..d).map(|c| q[c] * features[orig * d + c]).sum();
            logits_comp.push(dot * inv_sqrt_d);
        }
        let dot_sum: f32 = (0..d).map(|c| q[c] * summary.mean_feature[c]).sum();
        logits_comp.push(dot_sum * inv_sqrt_d + summary.kv_log_mass);
        let max_c = logits_comp.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exp_c: Vec<f32> = logits_comp.iter().map(|&l| (l - max_c).exp()).collect();
        let sum_c: f32 = exp_c.iter().sum();

        let mut l1_drift = 0.0f32;
        for (pos, &orig) in layout.open_idx.iter().enumerate() {
            l1_drift += ((exp_c[pos] / sum_c) - (exp_d[orig] / sum_d)).abs();
        }
        let dense_closed_mass: f32 = state.closed_indices.iter().map(|&orig| exp_d[orig] / sum_d).sum();
        l1_drift += ((exp_c[fm.s_open] / sum_c) - dense_closed_mass).abs();
        assert!(l1_drift <= 0.00051, "softmax drift {l1_drift} exceeded 0.051%");
    }
}
