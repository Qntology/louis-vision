//! FlashMask-3 column-wise 4-vector sparse attention mask representation,
//! 3-way tile classifier (`Skip` / `Unmasked` / `Partial`), Share-Question and
//! Global + Sliding-Window builders, and Theorem 1 zero-communication
//! `clip_shift_max_localize` context-parallelism splitter.
//!
//! Pure Tier 1 integer/math primitives (zero net / zero DB / zero async / zero holdout refs).

pub const MASK_INF: i32 = 1 << 29;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileClass {
    Skip,
    Unmasked,
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlashMask4Vec {
    pub seq_q: usize,
    pub seq_k: usize,
    pub lts: Vec<i32>,
    pub lte: Vec<i32>,
    pub uts: Vec<i32>,
    pub ute: Vec<i32>,
}

impl FlashMask4Vec {
    /// Creates an empty (fully unmasked) 4-vector mask of shape `[seq_q, seq_k]`.
    pub fn new_unmasked(seq_q: usize, seq_k: usize) -> Self {
        let end = seq_q as i32;
        Self {
            seq_q,
            seq_k,
            lts: vec![end; seq_k],
            lte: vec![end; seq_k],
            uts: vec![0; seq_k],
            ute: vec![0; seq_k],
        }
    }

    /// Bytes consumed by the four `i32` column boundary vectors (`4 * seq_k * 4`).
    pub fn memory_bytes(&self) -> usize {
        4 * self.seq_k * core::mem::size_of::<i32>()
    }

    /// Equivalent dense FP16 2D attention mask footprint (`seq_q * seq_k * 2`).
    pub fn dense_fp16_bytes(&self) -> usize {
        self.seq_q * self.seq_k * 2
    }

    /// Returns `true` when attention entry `(q, k)` is masked out.
    #[inline]
    pub fn is_masked(&self, q: usize, k: usize) -> bool {
        if q >= self.seq_q || k >= self.seq_k {
            return true;
        }
        let qi = q as i32;
        (self.lts[k] <= qi && qi < self.lte[k]) || (self.uts[k] <= qi && qi < self.ute[k])
    }

    /// Total unmasked `(q, k)` pairs across `[0, seq_q) x [0, seq_k)`.
    pub fn active_pair_count(&self) -> u64 {
        let n_q = self.seq_q as i32;
        let mut active = 0u64;
        for k in 0..self.seq_k {
            let mut masked = 0i32;
            let ls = self.lts[k].clamp(0, n_q);
            let le = self.lte[k].clamp(0, n_q);
            let l_len = (le - ls).max(0);
            let us = self.uts[k].clamp(0, n_q);
            let ue = self.ute[k].clamp(0, n_q);
            let u_len = (ue - us).max(0);
            masked += l_len + u_len;
            if l_len > 0 && u_len > 0 {
                let ov = (le.min(ue) - ls.max(us)).max(0);
                masked -= ov;
            }
            active += (n_q - masked).max(0) as u64;
        }
        active
    }

    /// Classifies query-key tile `[q_start, q_end) x [k_start, k_end)` via
    /// column min/max bounds with exact boundary fallback so zero false `Skip`
    /// or false `Unmasked` tiles can ever occur.
    pub fn classify_tile(
        &self,
        q_start: usize,
        q_end: usize,
        k_start: usize,
        k_end: usize,
    ) -> TileClass {
        let qs = q_start.min(self.seq_q) as i32;
        let qe = q_end.min(self.seq_q) as i32;
        let ks = k_start.min(self.seq_k);
        let ke = k_end.min(self.seq_k);
        if qs >= qe || ks >= ke {
            return TileClass::Skip;
        }

        let mut l_cover_all = true;
        let mut u_cover_all = true;
        let mut all_unmasked = true;
        let mut all_masked = true;

        for k in ks..ke {
            let ls = self.lts[k];
            let le = self.lte[k];
            let us = self.uts[k];
            let ue = self.ute[k];
            let l_active = ls < le;
            let u_active = us < ue;

            let lk_covers = l_active && ls <= qs && qe <= le;
            let uk_covers = u_active && us <= qs && qe <= ue;
            l_cover_all &= lk_covers;
            u_cover_all &= uk_covers;

            if !(lk_covers || uk_covers) {
                // Contiguous union [us, ue) U [ls, le) covering [qs, qe)
                let both_union = l_active
                    && u_active
                    && us <= qs
                    && qe <= le
                    && ls <= ue;
                let rev_union = l_active
                    && u_active
                    && ls <= qs
                    && qe <= ue
                    && us <= le;
                if !both_union && !rev_union {
                    all_masked = false;
                }
            }

            let l_disjoint = !l_active || le <= qs || ls >= qe;
            let u_disjoint = !u_active || ue <= qs || us >= qe;
            if !(l_disjoint && u_disjoint) {
                all_unmasked = false;
            }
        }

        if l_cover_all || u_cover_all || all_masked {
            TileClass::Skip
        } else if all_unmasked {
            TileClass::Unmasked
        } else {
            TileClass::Partial
        }
    }

    /// Counts `(skip_tiles, unmasked_tiles, partial_tiles)` on a `(block_q, block_k)` grid.
    pub fn tile_skip_stats(&self, block_q: usize, block_k: usize) -> (usize, usize, usize) {
        let bq = block_q.max(1);
        let bk = block_k.max(1);
        let mut skip = 0usize;
        let mut unmasked = 0usize;
        let mut partial = 0usize;
        let mut q = 0usize;
        while q < self.seq_q {
            let q_end = (q + bq).min(self.seq_q);
            let mut k = 0usize;
            while k < self.seq_k {
                let k_end = (k + bk).min(self.seq_k);
                match self.classify_tile(q, q_end, k, k_end) {
                    TileClass::Skip => skip += 1,
                    TileClass::Unmasked => unmasked += 1,
                    TileClass::Partial => partial += 1,
                }
                k += bk;
            }
            q += bq;
        }
        (skip, unmasked, partial)
    }

    /// Builds a FlashMask-3 Share-Question 4-vector mask:
    /// - Prefix `[0, prefix_len)` uses standard causal attention;
    /// - Each branch `b` of length `branch_lens[b]` sees the full shared prefix plus causal
    ///   self-tokens while mutually masking all sibling branches in `O(N)` column bounds.
    pub fn build_share_question(prefix_len: usize, branch_lens: &[usize]) -> Self {
        let total: usize = prefix_len + branch_lens.iter().sum::<usize>();
        let n_i32 = total as i32;
        let mut lts = vec![n_i32; total];
        let mut lte = vec![n_i32; total];
        let mut uts = vec![0i32; total];
        let mut ute = vec![0i32; total];

        for k in 0..prefix_len {
            uts[k] = 0;
            ute[k] = k as i32;
        }

        let mut offset = prefix_len;
        for &blen in branch_lens {
            let end = offset + blen;
            for k in offset..end {
                uts[k] = 0;
                ute[k] = k as i32;
                lts[k] = end as i32;
                lte[k] = n_i32;
            }
            offset = end;
        }

        Self {
            seq_q: total,
            seq_k: total,
            lts,
            lte,
            uts,
            ute,
        }
    }

    /// Builds a Global-Anchor + Temporal Sliding-Window 4-vector mask:
    /// - Global anchor `[0, global_prefix_len)` attends and is attended by all tokens;
    /// - Video frame `f_q` attends to `[0, global_prefix_len)` and frame `f_k` iff
    ///   `|f_q - f_k| <= half_window_frames`.
    pub fn build_global_sliding_window(
        global_prefix_len: usize,
        num_frames: usize,
        tokens_per_frame: usize,
        half_window_frames: usize,
    ) -> Self {
        let total = global_prefix_len + num_frames * tokens_per_frame;
        let g = global_prefix_len as i32;
        let n_i32 = total as i32;
        let mut lts = vec![n_i32; total];
        let mut lte = vec![n_i32; total];
        let mut uts = vec![g; total];
        let mut ute = vec![g; total];

        for f in 0..num_frames {
            let k_start = global_prefix_len + f * tokens_per_frame;
            let k_end = k_start + tokens_per_frame;
            let win_lo = global_prefix_len + f.saturating_sub(half_window_frames) * tokens_per_frame;
            let win_hi = global_prefix_len
                + ((f + half_window_frames + 1).min(num_frames)) * tokens_per_frame;
            for k in k_start..k_end {
                uts[k] = g;
                ute[k] = win_lo as i32;
                lts[k] = win_hi as i32;
                lte[k] = n_i32;
            }
        }

        Self {
            seq_q: total,
            seq_k: total,
            lts,
            lte,
            uts,
            ute,
        }
    }

    /// Applies Theorem 1 zero-communication `clip_shift_max_localize` across all four
    /// boundary vectors for a rank holding strictly increasing query chunks
    /// `[chunk_offsets[i], chunk_offsets[i] + chunk_size)`.
    pub fn localize_for_rank(&self, chunk_offsets: &[usize], chunk_size: usize) -> Self {
        let local_q = chunk_offsets.len() * chunk_size;
        Self {
            seq_q: local_q,
            seq_k: self.seq_k,
            lts: clip_shift_max_localize(&self.lts, chunk_offsets, chunk_size),
            lte: clip_shift_max_localize(&self.lte, chunk_offsets, chunk_size),
            uts: clip_shift_max_localize(&self.uts, chunk_offsets, chunk_size),
            ute: clip_shift_max_localize(&self.ute, chunk_offsets, chunk_size),
        }
    }

    /// Precomputes column-tile 8-integer `[min, max]` metadata for `fa_tile_flashmask_impl` (`K4`).
    pub fn build_tile_bounds(&self, block_k: usize) -> Vec<FlashMaskTileBounds> {
        let bk = block_k.max(1);
        let mut out = Vec::with_capacity(self.seq_k.div_ceil(bk));
        for k0 in (0..self.seq_k).step_by(bk) {
            let k1 = (k0 + bk).min(self.seq_k);
            let mut tb = FlashMaskTileBounds::empty();
            for k in k0..k1 {
                tb.lts_min = tb.lts_min.min(self.lts[k]);
                tb.lts_max = tb.lts_max.max(self.lts[k]);
                tb.lte_min = tb.lte_min.min(self.lte[k]);
                tb.lte_max = tb.lte_max.max(self.lte[k]);
                tb.uts_min = tb.uts_min.min(self.uts[k]);
                tb.uts_max = tb.uts_max.max(self.uts[k]);
                tb.ute_min = tb.ute_min.min(self.ute[k]);
                tb.ute_max = tb.ute_max.max(self.ute[k]);
            }
            out.push(tb);
        }
        out
    }

    /// Builds a Multi-Character Island 4-vector mask:
    /// - Global prompt/background tokens `[0, global_prefix_len)` attend to everything and are visible to all islands.
    /// - Each character island `i` of length `island_lens[i]` attends bi-directionally within its own
    ///   island and to `[0, global_prefix_len)`, while mutally masking cross-character attention.
    pub fn build_character_islands(global_prefix_len: usize, island_lens: &[usize]) -> Self {
        let total = global_prefix_len + island_lens.iter().sum::<usize>();
        let g = global_prefix_len as i32;
        let n_i32 = total as i32;
        let mut lts = vec![n_i32; total];
        let mut lte = vec![n_i32; total];
        let mut uts = vec![g; total];
        let mut ute = vec![g; total];

        let mut off = global_prefix_len;
        for &ilen in island_lens {
            let end = off + ilen;
            for k in off..end {
                uts[k] = g;
                ute[k] = off as i32;
                lts[k] = end as i32;
                lte[k] = n_i32;
            }
            off = end;
        }
        Self {
            seq_q: total,
            seq_k: total,
            lts,
            lte,
            uts,
            ute,
        }
    }
}

/// 8-integer per-KV-tile min/max metadata matching `fa_tile_flashmask_impl` (`K4`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashMaskTileBounds {
    pub lts_min: i32,
    pub lts_max: i32,
    pub lte_min: i32,
    pub lte_max: i32,
    pub uts_min: i32,
    pub uts_max: i32,
    pub ute_min: i32,
    pub ute_max: i32,
}

impl FlashMaskTileBounds {
    pub const fn empty() -> Self {
        Self {
            lts_min: i32::MAX,
            lts_max: i32::MIN,
            lte_min: i32::MAX,
            lte_max: i32::MIN,
            uts_min: i32::MAX,
            uts_max: i32::MIN,
            ute_min: i32::MAX,
            ute_max: i32::MIN,
        }
    }

    pub const fn as_i32_array(self) -> [i32; 8] {
        [
            self.lts_min,
            self.lts_max,
            self.lte_min,
            self.lte_max,
            self.uts_min,
            self.uts_max,
            self.ute_min,
            self.ute_max,
        ]
    }

    /// Sound 3-state tile classification for query range `[q_start, q_end)`.
    #[inline]
    pub fn classify_q_tile(&self, q_start: usize, q_end: usize) -> TileClass {
        let qs = q_start as i32;
        let qe = q_end as i32;
        if qs >= qe {
            return TileClass::Skip;
        }
        let l_cover = self.lts_max <= qs && qe <= self.lte_min;
        let u_cover = self.uts_max <= qs && qe <= self.ute_min;
        if l_cover || u_cover {
            return TileClass::Skip;
        }
        let l_disj = self.lte_max <= qs || self.lts_min >= qe;
        let u_disj = self.ute_max <= qs || self.uts_min >= qe;
        if l_disj && u_disj {
            TileClass::Unmasked
        } else {
            TileClass::Partial
        }
    }
}

/// HCC-IPO (`Heuristic Compute-Balanced Context Parallelism`) host partitioner:
/// Greedy Longest Processing Time (LPT) + P2 pairwise 1-for-1 swap + P3 2-for-1 merge refinement
/// over block compute costs, returning `(rank_to_block_indices, rank_loads)`.
pub fn hcc_ipo_lpt_partition(
    tile_costs: &[f64],
    num_ranks: usize,
) -> (Vec<Vec<usize>>, Vec<f64>) {
    let nr = num_ranks.max(1);
    let mut assign = vec![Vec::new(); nr];
    let mut loads = vec![0.0f64; nr];
    if tile_costs.is_empty() {
        return (assign, loads);
    }

    let mut order: Vec<(usize, f64)> = tile_costs.iter().copied().enumerate().collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));

    // 1. Greedy LPT
    for (blk, cost) in order {
        let mut best_r = 0usize;
        for r in 1..nr {
            if loads[r] < loads[best_r] {
                best_r = r;
            }
        }
        assign[best_r].push(blk);
        loads[best_r] += cost.max(0.0);
    }

    if nr > 1 {
        // 2. P2 Pairwise swap + P3 2-for-1 refinement between heaviest and lightest ranks
        for _ in 0..32 {
            let (r_max, _) = loads
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            let (r_min, _) = loads
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            if r_max == r_min || (loads[r_max] - loads[r_min]) <= 1e-9 {
                break;
            }
            let diff = loads[r_max] - loads[r_min];
            let mut improved = false;

            // P2: 1-for-1 swap
            let mut best_gain = 0.0f64;
            let mut best_pair = (0usize, 0usize);
            for (ii, &bi) in assign[r_max].iter().enumerate() {
                for (jj, &bj) in assign[r_min].iter().enumerate() {
                    let delta = tile_costs[bi] - tile_costs[bj];
                    if delta > 0.0 && delta < diff {
                        let new_diff = (diff - 2.0 * delta).abs();
                        let gain = diff - new_diff;
                        if gain > best_gain {
                            best_gain = gain;
                            best_pair = (ii, jj);
                        }
                    }
                }
            }
            if best_gain > 1e-9 {
                let bi = assign[r_max][best_pair.0];
                let bj = assign[r_min][best_pair.1];
                assign[r_max][best_pair.0] = bj;
                assign[r_min][best_pair.1] = bi;
                let delta = tile_costs[bi] - tile_costs[bj];
                loads[r_max] -= delta;
                loads[r_min] += delta;
                improved = true;
            }

            // P3: Move single heavy block or 2-for-1 exchange if still unbalanced
            if !improved && assign[r_max].len() >= 2 && !assign[r_min].is_empty() {
                let cur_diff = loads[r_max] - loads[r_min];
                let mut best_p3: Option<(usize, usize, usize, f64)> = None;
                for i1 in 0..assign[r_max].len() {
                    for i2 in (i1 + 1)..assign[r_max].len() {
                        let c12 = tile_costs[assign[r_max][i1]] + tile_costs[assign[r_max][i2]];
                        for (jj, &bj) in assign[r_min].iter().enumerate() {
                            let delta = c12 - tile_costs[bj];
                            let nd = (cur_diff - 2.0 * delta).abs();
                            if nd + 1e-9 < cur_diff {
                                let gain = cur_diff - nd;
                                if best_p3.map_or(true, |b| gain > b.3) {
                                    best_p3 = Some((i1, i2, jj, gain));
                                }
                            }
                        }
                    }
                }
                if let Some((i1, i2, jj, _)) = best_p3 {
                    let b2 = assign[r_max].remove(i2);
                    let b1 = assign[r_max].remove(i1);
                    let bj = assign[r_min].swap_remove(jj);
                    assign[r_max].push(bj);
                    assign[r_min].push(b1);
                    assign[r_min].push(b2);
                    let delta = tile_costs[b1] + tile_costs[b2] - tile_costs[bj];
                    loads[r_max] -= delta;
                    loads[r_min] += delta;
                    improved = true;
                }
            }

            if !improved {
                break;
            }
        }
    }

    (assign, loads)
}

/// FlashMask-3 Theorem 1 zero-communication sequence-axis localization:
/// `L_i(x)_k = clamp(x_k - O_i, 0, C)` and `x_k^(r) = max_i [L_i(x)_k + 1[L_i(x)_k > 0] * i * C]`.
/// Chunk offsets on a rank must be strictly non-overlapping and increasing (`O_{i+1} >= O_i + C`).
pub fn clip_shift_max_localize(bound: &[i32], chunk_offsets: &[usize], chunk_size: usize) -> Vec<i32> {
    if chunk_offsets.is_empty() || chunk_size == 0 {
        return vec![0; bound.len()];
    }
    let c = chunk_size as i32;
    let mut out = vec![0i32; bound.len()];
    for (k, &xk) in bound.iter().enumerate() {
        let mut best = 0i32;
        for (i, &oi) in chunk_offsets.iter().enumerate() {
            let li = (xk - oi as i32).clamp(0, c);
            if li > 0 {
                let shifted = li + (i as i32) * c;
                if shifted > best {
                    best = shifted;
                }
            }
        }
        out[k] = best;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_question_exact_mask_and_4x_compression_hold() {
        let mask = FlashMask4Vec::build_share_question(3072, &[384; 8]);
        assert_eq!(mask.seq_q, 6144);
        assert_eq!(mask.seq_k, 6144);
        // 8 * 384 branch queries + 3072 prefix -> packed 6,144 vs unpacked 27,648 (4.50x token reduction)
        assert_eq!(27_648 / mask.seq_q, 4);
        // 4-vector INT32 footprint = 96 KiB vs 72 MiB dense FP16 (768x compression)
        assert_eq!(mask.memory_bytes(), 98_304);
        assert_eq!(mask.dense_fp16_bytes(), 75_497_472);

        // Unpacked active pairs across 8 separate (3072+384)-token sequences:
        let mut unpacked_pairs = 0u64;
        for _ in 0..8 {
            let n = 3456u64;
            unpacked_pairs += n * (n + 1) / 2;
        }
        let packed_pairs = mask.active_pair_count();
        let ratio = unpacked_pairs as f64 / packed_pairs as f64;
        assert!(ratio > 3.20 && ratio < 3.30, "expected ~3.24x pair reduction, got {ratio:.4}");

        // Small exact equivalence check against explicit per-token visibility rules
        let small = FlashMask4Vec::build_share_question(4, &[3, 3, 2]);
        assert!(!small.is_masked(2, 1)); // prefix causal visible
        assert!(small.is_masked(1, 2)); // prefix future masked
        assert!(!small.is_masked(4, 3)); // branch 0 sees end of prefix
        assert!(!small.is_masked(6, 5)); // branch 0 causal within self
        assert!(small.is_masked(5, 6)); // branch 0 future masked
        assert!(small.is_masked(7, 4)); // branch 1 cannot see branch 0
        assert!(small.is_masked(4, 7)); // branch 0 cannot see branch 1
        assert!(!small.is_masked(10, 0)); // branch 2 sees prefix start
    }

    #[test]
    fn global_sliding_window_attains_4290x_memory_reduction_and_high_tile_skip() {
        let g = 1560usize;
        let frames = 21usize;
        let tpf = 1560usize;
        let mask = FlashMask4Vec::build_global_sliding_window(g, frames, tpf, 2);
        assert_eq!(mask.seq_q, 34_320);
        // 4-vector INT32 = 549,120 B (~536.25 KiB) vs 2,355,724,800 B (~2.19 GiB) -> > 4,290x reduction
        assert_eq!(mask.memory_bytes(), 549_120);
        assert_eq!(mask.dense_fp16_bytes() / mask.memory_bytes(), 4290);

        let (skip, unmasked, partial) = mask.tile_skip_stats(128, 128);
        let total_tiles = skip + unmasked + partial;
        let skip_pct = (skip as f64 / total_tiles as f64) * 100.0;
        assert!(skip_pct >= 65.0, "expected >=65% skipped tiles, got {skip_pct:.2}%");
        assert!(unmasked > 0);
    }

    #[test]
    fn clip_shift_max_localize_matches_global_mask_across_8_ranks() {
        // Test arbitrary interleaved/round-robin chunk partitioning even when num_heads=12 is not divisible by 8
        let seq = 64usize;
        let c = 8usize;
        let global = FlashMask4Vec::build_share_question(16, &[16, 16, 16]);
        assert_eq!(global.seq_q, seq);

        for rank in 0..8usize {
            let chunk_offsets = [rank * c];
            let local = global.localize_for_rank(&chunk_offsets, c);
            for lq in 0..c {
                let gq = rank * c + lq;
                for k in 0..seq {
                    assert_eq!(
                        local.is_masked(lq, k),
                        global.is_masked(gq, k),
                        "single-chunk mismatch rank={rank} lq={lq} k={k}"
                    );
                }
            }
        }

        // Multi-chunk non-contiguous rank subset (chunks 1 and 5 -> global rows [8..16) and [40..48))
        let multi_offsets = [8usize, 40usize];
        let local_multi = global.localize_for_rank(&multi_offsets, c);
        assert_eq!(local_multi.seq_q, 16);
        for (idx, &off) in multi_offsets.iter().enumerate() {
            for in_q in 0..c {
                let lq = idx * c + in_q;
                let gq = off + in_q;
                for k in 0..seq {
                    assert_eq!(
                        local_multi.is_masked(lq, k),
                        global.is_masked(gq, k),
                        "multi-chunk mismatch idx={idx} lq={lq} gq={gq} k={k}"
                    );
                }
            }
        }
    }

    #[test]
    fn tile_classification_never_misclassifies_skip_or_unmasked() {
        let m = FlashMask4Vec::build_global_sliding_window(8, 6, 8, 1);
        let bq = 4usize;
        let bk = 4usize;
        let mut q = 0usize;
        while q < m.seq_q {
            let qe = (q + bq).min(m.seq_q);
            let mut k = 0usize;
            while k < m.seq_k {
                let ke = (k + bk).min(m.seq_k);
                let cls = m.classify_tile(q, qe, k, ke);
                let mut any_m = false;
                let mut any_u = false;
                for qq in q..qe {
                    for kk in k..ke {
                        if m.is_masked(qq, kk) {
                            any_m = true;
                        } else {
                            any_u = true;
                        }
                    }
                }
                match cls {
                    TileClass::Skip => assert!(!any_u, "false Skip at ({q}..{qe}, {k}..{ke})"),
                    TileClass::Unmasked => assert!(!any_m, "false Unmasked at ({q}..{qe}, {k}..{ke})"),
                    TileClass::Partial => {}
                }
                k += bk;
            }
            q += bq;
        }
    }

    #[test]
    fn tile_bounds_and_character_islands_and_hcc_ipo_contracts_hold() {
        let g = 128usize;
        let isl = FlashMask4Vec::build_character_islands(g, &[64, 64, 64]);
        // Global sees all, island 0 [128..192) sees global and itself, NOT island 1 [192..256)
        assert!(!isl.is_masked(130, 10));
        assert!(!isl.is_masked(130, 180));
        assert!(isl.is_masked(130, 200));
        assert!(isl.is_masked(200, 130));
        assert!(!isl.is_masked(200, 240));

        let bk = 32usize;
        let bq = 16usize;
        let bounds = isl.build_tile_bounds(bk);
        for (kt_idx, tb) in bounds.iter().enumerate() {
            let ks = kt_idx * bk;
            let ke = (ks + bk).min(isl.seq_k);
            for qs in (0..isl.seq_q).step_by(bq) {
                let qe = (qs + bq).min(isl.seq_q);
                let cls = tb.classify_q_tile(qs, qe);
                let mut any_u = false;
                let mut any_m = false;
                for q in qs..qe {
                    for k in ks..ke {
                        if isl.is_masked(q, k) {
                            any_m = true;
                        } else {
                            any_u = true;
                        }
                    }
                }
                match cls {
                    TileClass::Skip => assert!(!any_u),
                    TileClass::Unmasked => assert!(!any_m),
                    TileClass::Partial => {}
                }
            }
        }

        // HCC-IPO LPT + P2/P3 over non-uniform block workloads across 4 ranks (16 discrete tiles, sum = 76.0)
        let costs = vec![
            10.0, 9.0, 8.5, 7.5, 6.5, 6.0, 5.5, 4.5, 4.0, 3.5, 3.0, 2.5, 2.0, 1.5, 1.0, 1.0,
        ];
        let (assign, loads) = hcc_ipo_lpt_partition(&costs, 4);
        assert_eq!(assign.iter().map(|v| v.len()).sum::<usize>(), costs.len());
        let avg = loads.iter().sum::<f64>() / 4.0;
        let max_load = loads.iter().copied().fold(0.0f64, f64::max);
        let imb = (max_load - avg) / avg;
        assert!(imb < 0.02, "expected <2% HCC-IPO imbalance, got {:.2}% ({loads:?})", imb * 100.0);
    }
}
