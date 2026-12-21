// louis-vision/crates/lv-screen/src/vision_course_nn.rs
//! Vision N:N checkpoint preprocessing, canonical course/baton reduction,
//! Axiom A1 physical veto, zero-cycle dustbin Sinkhorn PFGW checkpoint bridge,
//! spastic-exempt position-debiased credit, and the 36-byte Q8M1 wire bridge
//! (LV-VNN-01..07, LV-VNN-10).
//!
//! Reuses Tier 0 primitives without duplicating wire codecs:
//! - L0 dimension gate & switch carry: `lv_sds::dimension`
//! - Screen geometry: `lv_sds::geometry::BBox`
//! - MRL/Q8M1 wire codec & 64-aligned overlay vocab plan: `premium_discount_quant::mrl_q8m1`

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{bail, Result};
use lv_sds::chain::ContextCarryMask;
use lv_sds::dimension::{
    switch_dimension, DimensionSignals, L0Entry, SurfaceDimension, SWITCH_CARRY,
};
use lv_sds::geometry::BBox;
use premium_discount_quant::mrl_q8m1::{
    decode_q8m1_f32, encode_mrl_q8m1_unit64, OverlayAwareVocabPlan,
};

pub use premium_discount_quant::mrl_q8m1::{Q8M1_BLOCK_BYTES, Q8M1_BLOCK_DIM};

/// Spastic tremor / bounce exemption window (80 ms, BN-146 / LV-VNN-07).
pub const SPASTIC_BOUNCE_MS: i64 = 80;
/// Maximum tactile sweep force (Newtons) that rehabilitates a visually hallucinated wall (LV-VNN-03).
pub const MAX_FAKE_WALL_SWEEP_FORCE_N: f64 = 5.0;
/// Rigid contact force threshold (Newtons) triggering unconditional Axiom A1 physical halt (LV-VNN-03).
pub const RIGID_CONTACT_VETO_FORCE_N: f64 = 15.0;
/// Standard CBAM mass threshold in kilograms (50 tonnes) for non-zero-threshold goods (LV-VNN-06).
pub const CBAM_STANDARD_MASS_THRESHOLD_KG: f64 = 50_000.0;
/// Zero-kg CBAM categories: any positive mass requires a verified report (LV-VNN-06, CNN-36).
pub const CBAM_ZERO_THRESHOLD_CATEGORIES: [&str; 2] = ["electricity", "hydrogen"];
/// Maximum accepted microbial count exponent (10^3 CFU/g passes; 10^4 CFU/g blocks).
pub const COA_MAX_CFU_EXP10: u8 = 3;

// ── LV-VNN-01 & LV-VNN-05: Scene-Cached L0 Dimension Settler ────────────────

/// Per-scene L0 dimension settlement verdict (LV-VNN-01, LV-VNN-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisionSwitchVerdict {
    pub settled_dim: SurfaceDimension,
    pub carried: ContextCarryMask,
    pub dropped: ContextCarryMask,
    pub exempt_prior_exploration: bool,
    pub probe_calls_used: u32,
}

/// Caches the 1-probe-per-scene L0 budget across frames.
/// Re-entering the same `scene_id` uses 0 probes; switching scenes delegates
/// context carry and exploration-friction exemption to Tier 0 `switch_dimension`.
#[derive(Debug, Default)]
pub struct VisionL0Settler {
    settled_scene: Option<(u64, SurfaceDimension)>,
}

impl VisionL0Settler {
    pub fn settle_or_reuse(
        &mut self,
        scene_id: u64,
        signals: &DimensionSignals,
        probe_result: SurfaceDimension,
        held: ContextCarryMask,
    ) -> VisionSwitchVerdict {
        if let Some((prev_id, prev_dim)) = self.settled_scene {
            if prev_id == scene_id {
                return VisionSwitchVerdict {
                    settled_dim: prev_dim,
                    carried: held,
                    dropped: ContextCarryMask::default(),
                    exempt_prior_exploration: false,
                    probe_calls_used: 0,
                };
            }
        }

        let mut entry = L0Entry::enter(signals);
        let mut probe_calls_used = 0u32;
        if entry.awaiting_probe() {
            let _ = entry.accept_probe(probe_result);
            probe_calls_used = 1;
        }
        let dim = entry.dim;

        let (carried, dropped, exempt) = match self.settled_scene {
            Some((_, prev_dim)) => {
                let v = switch_dimension(prev_dim, dim, held);
                (v.carried, v.dropped, v.exempt_prior_exploration)
            }
            None => (
                ContextCarryMask(held.0 & SWITCH_CARRY),
                ContextCarryMask(held.0 & !SWITCH_CARRY),
                probe_calls_used > 0,
            ),
        };
        self.settled_scene = Some((scene_id, dim));
        VisionSwitchVerdict {
            settled_dim: dim,
            carried,
            dropped,
            exempt_prior_exploration: exempt,
            probe_calls_used,
        }
    }
}

// ── LV-VNN-01 & LV-VNN-03: Transitive 2D Artboard Sticky Numberer ───────────

fn intersection_area(a: &BBox, b: &BBox) -> f32 {
    let ix = (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0);
    let iy = (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
    ix * iy
}

fn containment_in(child: &BBox, parent: &BBox) -> f32 {
    let a = child.area();
    if a <= 1e-9 {
        0.0
    } else {
        intersection_area(child, parent) / a
    }
}

fn vertical_overlap_ratio(a: &BBox, b: &BBox) -> f32 {
    let overlap = (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
    let min_h = (a.y1 - a.y0).abs().min((b.y1 - b.y0).abs());
    if min_h <= 1e-9 {
        0.0
    } else {
        overlap / min_h
    }
}

#[derive(Debug, Clone)]
pub struct RawVisionBox {
    pub anchor: String,
    pub rect: BBox,
    pub is_transient_event: bool,
    pub consecutive_scans: u8,
    pub is_stationary_spinner: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumberedBadge {
    pub number: u16,
    pub anchor: String,
    pub rect: BBox,
    pub changed: bool,
}

/// Transitive 2D artboard visual-row numberer (`row_band = 0.045`, `row_overlap = 0.45`)
/// with micro-drift badge inheritance, 1-tick particle suppression, and stationary
/// spinner suppression (LV-VNN-01, LV-VNN-03).
#[derive(Debug, Default)]
pub struct ArtboardStickyNumberer {
    tracks: Vec<NumberedBadge>,
    next_number: u16,
}

impl ArtboardStickyNumberer {
    pub fn reset_on_privacy_or_scroll(&mut self) {
        self.tracks.clear();
        self.next_number = 0;
    }

    pub fn update(&mut self, candidates: &[RawVisionBox]) -> Vec<NumberedBadge> {
        let mut y_sorted: Vec<&RawVisionBox> = candidates
            .iter()
            .filter(|c| {
                !c.is_stationary_spinner && (!c.is_transient_event || c.consecutive_scans >= 2)
            })
            .collect();

        // Step 1: Total-order vertical pre-sort by center Y, then center X, then anchor.
        y_sorted.sort_by(|a, b| {
            let (ax, ay) = a.rect.center();
            let (bx, by) = b.rect.center();
            ay.total_cmp(&by)
                .then_with(|| ax.total_cmp(&bx))
                .then_with(|| a.anchor.cmp(&b.anchor))
        });

        // Step 2: Partition into transitive visual rows (row_band <= 0.045 or vertical overlap >= 0.45),
        // then sort strictly left-to-right within each row.
        let mut ordered_primaries: Vec<&RawVisionBox> = Vec::with_capacity(y_sorted.len());
        let mut current_row: Vec<&RawVisionBox> = Vec::new();
        let mut row_anchor_rect: Option<BBox> = None;

        for cand in y_sorted {
            let joins_row = match row_anchor_rect {
                None => true,
                Some(ref anchor_rect) => {
                    let (_, ay) = anchor_rect.center();
                    let (_, cy) = cand.rect.center();
                    (cy - ay).abs() <= 0.045 || vertical_overlap_ratio(&cand.rect, anchor_rect) >= 0.45
                }
            };
            if joins_row {
                if row_anchor_rect.is_none() {
                    row_anchor_rect = Some(cand.rect);
                }
                current_row.push(cand);
            } else {
                current_row.sort_by(|a, b| {
                    a.rect
                        .center()
                        .0
                        .total_cmp(&b.rect.center().0)
                        .then_with(|| a.anchor.cmp(&b.anchor))
                });
                ordered_primaries.extend(current_row.drain(..));
                row_anchor_rect = Some(cand.rect);
                current_row.push(cand);
            }
        }
        if !current_row.is_empty() {
            current_row.sort_by(|a, b| {
                a.rect
                    .center()
                    .0
                    .total_cmp(&b.rect.center().0)
                    .then_with(|| a.anchor.cmp(&b.anchor))
            });
            ordered_primaries.extend(current_row);
        }

        let mut used_prev = vec![false; self.tracks.len()];
        let mut next_tracks = Vec::with_capacity(ordered_primaries.len());

        for cand in ordered_primaries {
            let (cx, cy) = cand.rect.center();
            let mut best_prev: Option<(usize, f32)> = None;
            for (idx, prev) in self.tracks.iter().enumerate() {
                if used_prev[idx] {
                    continue;
                }
                let (px, py) = prev.rect.center();
                let dist = ((cx - px).powi(2) + (cy - py).powi(2)).sqrt();
                let iou = cand.rect.iou(&prev.rect);
                if iou >= 0.45 || dist <= 0.06 {
                    let score = iou - dist;
                    if best_prev.map_or(true, |(_, best_s)| score > best_s) {
                        best_prev = Some((idx, score));
                    }
                }
            }
            let number = if let Some((idx, _)) = best_prev {
                used_prev[idx] = true;
                self.tracks[idx].number
            } else {
                self.next_number += 1;
                self.next_number
            };
            next_tracks.push(NumberedBadge {
                number,
                anchor: cand.anchor.clone(),
                rect: cand.rect,
                changed: false,
            });
        }

        // Absorb 1-tick micro-events inside a parent badge (containment >= 0.70) as changed=true.
        for ev in candidates
            .iter()
            .filter(|c| c.is_transient_event && c.consecutive_scans < 2 && !c.is_stationary_spinner)
        {
            if let Some(parent) = next_tracks
                .iter_mut()
                .find(|p| containment_in(&ev.rect, &p.rect) >= 0.70)
            {
                parent.changed = true;
            }
        }

        next_tracks.sort_by_key(|b| b.number);
        self.tracks = next_tracks.clone();
        next_tracks
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalDecision {
    Proceed,
    AbstainConflict,
    KioskForbidden,
}

/// Abstains when multi-source testimonies (e.g. P&ID drawing vs BOM count) disagree
/// and no further probe budget remains (LV-VNN-01).
pub fn resolve_cross_testimony(testimonies: &[(&str, &str)], can_probe_more: bool) -> TerminalDecision {
    let distinct: BTreeSet<&str> = testimonies.iter().map(|(_, val)| *val).collect();
    if distinct.len() > 1 && !can_probe_more {
        TerminalDecision::AbstainConflict
    } else {
        TerminalDecision::Proceed
    }
}

// ── LV-VNN-02: HiDPI Negative Coords, Window Title Scrub, & Kiosk SQL Guard ─

/// Signed virtual-desktop pixel rectangle supporting negative secondary monitor origins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopVirtualRect {
    pub x0_px: i32,
    pub y0_px: i32,
    pub x1_px: i32,
    pub y1_px: i32,
}

impl DesktopVirtualRect {
    pub const fn width_px(&self) -> i64 {
        let w = self.x1_px as i64 - self.x0_px as i64;
        if w > 0 { w } else { 0 }
    }

    pub const fn height_px(&self) -> i64 {
        let h = self.y1_px as i64 - self.y0_px as i64;
        if h > 0 { h } else { 0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HiDpiCaptureReport {
    pub normalized_bbox: BBox,
    pub logical_width_px: f64,
    pub logical_height_px: f64,
    pub negative_coord_clip_px: i64,
}

/// Translates a signed virtual-desktop window/ROI rectangle on a negative-origin HiDPI
/// monitor into `[0.0, 1.0]` monitor-local coordinates without `(0, 0)` origin clipping (LV-VNN-02).
pub fn normalize_hidpi_virtual_capture(
    target_px: DesktopVirtualRect,
    monitor_px: DesktopVirtualRect,
    dpi_scale: f64,
) -> Result<HiDpiCaptureReport> {
    let mon_w = monitor_px.width_px();
    let mon_h = monitor_px.height_px();
    if mon_w <= 0 || mon_h <= 0 || !dpi_scale.is_finite() || dpi_scale <= 0.0 {
        bail!("invalid monitor bounds or dpi_scale");
    }

    // Measure any clipping outside the owning monitor bounds (must be 0 px for in-monitor negative coords).
    let clip_left = (monitor_px.x0_px as i64 - target_px.x0_px as i64).max(0);
    let clip_top = (monitor_px.y0_px as i64 - target_px.y0_px as i64).max(0);
    let clip_right = (target_px.x1_px as i64 - monitor_px.x1_px as i64).max(0);
    let clip_bottom = (target_px.y1_px as i64 - monitor_px.y1_px as i64).max(0);
    let negative_coord_clip_px = clip_left + clip_top + clip_right + clip_bottom;

    let nx0 = ((target_px.x0_px as i64 - monitor_px.x0_px as i64) as f64 / mon_w as f64)
        .clamp(0.0, 1.0) as f32;
    let ny0 = ((target_px.y0_px as i64 - monitor_px.y0_px as i64) as f64 / mon_h as f64)
        .clamp(0.0, 1.0) as f32;
    let nx1 = ((target_px.x1_px as i64 - monitor_px.x0_px as i64) as f64 / mon_w as f64)
        .clamp(0.0, 1.0) as f32;
    let ny1 = ((target_px.y1_px as i64 - monitor_px.y0_px as i64) as f64 / mon_h as f64)
        .clamp(0.0, 1.0) as f32;

    Ok(HiDpiCaptureReport {
        normalized_bbox: BBox::new(nx0, ny0, nx1, ny1),
        logical_width_px: target_px.width_px() as f64 / dpi_scale,
        logical_height_px: target_px.height_px() as f64 / dpi_scale,
        negative_coord_clip_px,
    })
}

fn strip_tagged_brackets(input: &str) -> String {
    let mut s = input.to_string();
    for (open, close) in [('[', ']'), ('(', ')'), ('<', '>')] {
        loop {
            let Some(start) = s.find(open) else { break };
            let Some(rel_end) = s[start..].find(close) else { break };
            let end = start + rel_end;
            let inner = s[start + open.len_utf8()..end].trim().to_ascii_lowercase();
            if inner.starts_with("branch:")
                || inner.starts_with("git:")
                || inner.starts_with("user:")
                || inner.starts_with("workspace:")
                || looks_like_path_or_file(&inner)
            {
                s.replace_range(start..=end, " ");
            } else {
                break;
            }
        }
    }
    s
}

fn looks_like_path_or_file(seg: &str) -> bool {
    let t = seg.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let has_unc_or_posix = lower.starts_with(r"\\")
        || lower.starts_with("~/")
        || lower.starts_with("/users/")
        || lower.starts_with("/home/")
        || lower.starts_with("/var/")
        || lower.starts_with("/tmp/")
        || lower.starts_with("/mnt/")
        || lower.contains(r"\users\")
        || lower.contains("/users/")
        || lower.contains(r"\home\")
        || lower.contains("/home/");
    let has_path_sep = (t.contains('\\') || t.contains('/')) && t.len() >= 4;
    let file_exts = [
        ".xlsx", ".xls", ".xlsm", ".csv", ".docx", ".doc", ".pdf", ".dwg", ".dxf", ".hwp",
        ".hwpx", ".pptx", ".json", ".toml", ".yaml", ".yml", ".sql", ".db", ".sqlite", ".rs",
        ".py", ".ts", ".js", ".md", ".txt",
    ];
    let has_file_ext = file_exts.iter().any(|ext| lower.ends_with(ext));
    has_drive || has_unc_or_posix || has_path_sep || has_file_ext
}

/// Scrubs local OS paths (both path-trailing and path-leading window titles), usernames,
/// filenames, and Git branch tags so personal workspace strings never split canonical
/// checkpoint hashes (LV-VNN-02, CL-OVF-02).
pub fn canonicalize_desktop_window_title(raw: &str) -> String {
    let stripped = strip_tagged_brackets(raw);
    let normalized_seps = stripped
        .replace(" — ", " - ")
        .replace(" – ", " - ")
        .replace(" | ", " - ")
        .replace(" :: ", " - ");

    let clean_segments: Vec<String> = normalized_seps
        .split(" - ")
        .map(str::trim)
        .filter(|seg| !seg.is_empty() && !looks_like_path_or_file(seg))
        .map(|seg| {
            seg.split_whitespace()
                .filter(|tok| !looks_like_path_or_file(tok))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|seg| !seg.is_empty())
        .collect();

    if let Some(primary) = clean_segments.first() {
        primary.to_lowercase()
    } else {
        "sanitized_window".to_string()
    }
}

fn strip_sql_comments(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let bytes = sql.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
        } else if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(' ');
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

/// Orthogonal Omni-Bar SQL pre-reducer guard (LV-VNN-02):
/// blocks all raw SQL on CounterKiosk roles and blocks comment-wrapped or multi-statement
/// DML/DDL mutations on non-kiosk roles.
pub fn check_kiosk_sql_guard(is_counter_kiosk: bool, sql_query: &str) -> TerminalDecision {
    if is_counter_kiosk {
        return TerminalDecision::KioskForbidden;
    }
    let stripped = strip_sql_comments(sql_query);
    let trimmed = stripped.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() || trimmed.contains(';') {
        return TerminalDecision::KioskForbidden;
    }
    let tokens: Vec<String> = trimmed
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase())
        .collect();
    if tokens.first().map(String::as_str) != Some("SELECT") {
        return TerminalDecision::KioskForbidden;
    }
    let forbidden = [
        "INSERT",
        "UPDATE",
        "DELETE",
        "DROP",
        "ALTER",
        "ATTACH",
        "DETACH",
        "PRAGMA",
        "VACUUM",
        "CREATE",
        "REPLACE",
        "TRUNCATE",
        "LOAD_EXTENSION",
        "OUTFILE",
    ];
    if tokens.iter().any(|tok| forbidden.contains(&tok.as_str())) {
        TerminalDecision::KioskForbidden
    } else {
        TerminalDecision::Proceed
    }
}

// ── LV-VNN-03: Readability Pre-Gate, Axiom A1 Physical Veto, & Zero-Bleed ───

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramePrecheckVerdict {
    pub allow_vlm: bool,
    pub is_black_fade: bool,
    pub need_reposition: bool,
}

/// Blocks VLM calls (0 invocations) on black-fade (`mean_luma < 0.03`), specular glare
/// (`glare_hole_frac > 0.45`), or insufficient resolution (`px_per_mm < 3.5`) frames (LV-VNN-03).
pub fn precheck_vision_frame(
    mean_luma: f32,
    glare_hole_frac: f32,
    px_per_mm: f32,
) -> FramePrecheckVerdict {
    if mean_luma < 0.03 {
        return FramePrecheckVerdict {
            allow_vlm: false,
            is_black_fade: true,
            need_reposition: false,
        };
    }
    let unreadable = glare_hole_frac > 0.45 || px_per_mm < 3.5;
    FramePrecheckVerdict {
        allow_vlm: !unreadable,
        is_black_fade: false,
        need_reposition: unreadable,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalContactObservation {
    pub visual_obstacle_prob: f64,
    pub contact_force_n: f64,
    pub sweep_displacement_m: f64,
    pub safety_interlock_tripped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxiomA1Verdict {
    ProceedFreeSpace,
    RehabilitateIllusoryObstacle,
    PhysicalVetoHalt,
}

/// Axiom A1 physical contradiction veto & fake-wall rehabilitation (LV-VNN-03):
/// 1. Safety interlock or rigid contact (`>= 15 N` with `< 0.01 m` progress) monotonically
///    vetoes actuation regardless of how confident vision is that the path is clear.
/// 2. Conversely, when vision hallucinates a wall (`>= 0.50`) but a gentle tactile sweep
///    passes through with `< 5.0 N` force and `>= 0.05 m` displacement, the illusory obstacle
///    is rehabilitated without permanently poisoning the spatial map.
pub fn evaluate_axiom_a1_physical_veto(obs: PhysicalContactObservation) -> AxiomA1Verdict {
    if obs.safety_interlock_tripped
        || !obs.contact_force_n.is_finite()
        || (obs.contact_force_n >= RIGID_CONTACT_VETO_FORCE_N && obs.sweep_displacement_m < 0.01)
    {
        return AxiomA1Verdict::PhysicalVetoHalt;
    }
    if obs.visual_obstacle_prob >= 0.50 {
        if obs.contact_force_n < MAX_FAKE_WALL_SWEEP_FORCE_N && obs.sweep_displacement_m >= 0.05 {
            AxiomA1Verdict::RehabilitateIllusoryObstacle
        } else {
            AxiomA1Verdict::PhysicalVetoHalt
        }
    } else {
        AxiomA1Verdict::ProceedFreeSpace
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EpochScopeToken {
    pub env_tier: u16,
    pub ruleset: u16,
}

/// Forces cross-surface bridge equivalence probability to `0.0` whenever `env_tier` or
/// `ruleset` differs (e.g. game tier=1/rule=7 vs Field-3D tier=0/rule=3 at cosine 0.92) (LV-VNN-03).
pub fn evaluate_cross_surface_bridge(
    src: EpochScopeToken,
    dst: EpochScopeToken,
    cosine_64: f32,
    local_deictic_conflict: bool,
) -> f32 {
    if src.env_tier != dst.env_tier || src.ruleset != dst.ruleset || local_deictic_conflict {
        0.0
    } else {
        cosine_64.clamp(0.0, 1.0)
    }
}

// ── LV-VNN-04 & LV-VNN-05: Truth Fence, Time-Preserving Reducer, & Team DAG ─

/// Sight-Loop control-path ground-truth read fence (`A2.no_truth`, LV-VNN-04).
#[derive(Debug, Default)]
pub struct ControlPathTruthFence {
    truth_reads: u32,
}

impl ControlPathTruthFence {
    pub fn record_unauthorized_truth_read(&mut self) {
        self.truth_reads += 1;
    }

    pub fn truth_reads(&self) -> u32 {
        self.truth_reads
    }

    pub fn is_clean(&self) -> bool {
        self.truth_reads == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionStep {
    pub checkpoint_id: String,
    pub split_ms: u64,
    pub committed: bool,
    pub traits_mask: u16,
    pub duration_ms: u64,
    pub tier_premium: bool,
    pub cbam_tonnes: Option<u32>,
    pub coa_cfu_exponent: Option<u8>,
    pub has_verification_report: bool,
}

/// Collapses non-adjacent uncommitted exploratory sub-loops while conserving both terminal
/// `split_ms` AND cumulative `duration_ms` (preventing detour time-washing), capping length
/// at `max_steps` (10 solo / 16 team) while protecting start, finish, and `committed` steps
/// (LV-VNN-04, LV-VNN-05).
pub fn reduce_canonical_vision_course(raw: &[VisionStep], max_steps: usize) -> Vec<VisionStep> {
    if raw.is_empty() || max_steps < 2 {
        return raw.to_vec();
    }
    let mut collapsed: Vec<VisionStep> = Vec::new();
    for step in raw {
        if let Some(pos) = collapsed
            .iter()
            .position(|s| s.checkpoint_id == step.checkpoint_id)
        {
            let has_committed_inside = collapsed[pos + 1..].iter().any(|s| s.committed);
            if !has_committed_inside && !collapsed[pos].committed {
                let loop_duration: u64 = collapsed[pos + 1..]
                    .iter()
                    .map(|s| s.duration_ms)
                    .fold(0u64, u64::saturating_add)
                    .saturating_add(step.duration_ms);
                collapsed.truncate(pos + 1);
                collapsed[pos].duration_ms = collapsed[pos].duration_ms.saturating_add(loop_duration);
                collapsed[pos].split_ms = step.split_ms;
                collapsed[pos].committed |= step.committed;
                continue;
            }
        }
        if collapsed
            .last()
            .is_some_and(|last| last.checkpoint_id == step.checkpoint_id)
        {
            if let Some(last) = collapsed.last_mut() {
                last.duration_ms = last.duration_ms.saturating_add(step.duration_ms);
                last.split_ms = step.split_ms;
                last.committed |= step.committed;
            }
        } else {
            collapsed.push(step.clone());
        }
    }

    while collapsed.len() > max_steps {
        let drop_idx = (1..collapsed.len() - 1)
            .find(|&i| !collapsed[i].committed)
            .unwrap_or(1);
        let removed = collapsed.remove(drop_idx);
        if let Some(survivor) = collapsed.get_mut(drop_idx) {
            survivor.duration_ms = survivor.duration_ms.saturating_add(removed.duration_ms);
        }
    }
    collapsed
}

/// Order-invariant set-level Mazurkiewicz team baton hash (backward-compatible API, LV-VNN-05).
pub fn canonical_team_baton_hash(
    parallel_events: &[(&str, &str)],
    max_team_steps: usize,
) -> (u64, usize) {
    let events: Vec<TeamBatonEvent<'_>> = parallel_events
        .iter()
        .map(|&(role, cp)| TeamBatonEvent {
            role,
            checkpoint_id: cp,
            waits_for_checkpoint: None,
        })
        .collect();
    canonical_mazurkiewicz_baton_dag(&events, max_team_steps)
}

/// Causal-dependency-aware multi-role baton event (LV-VNN-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamBatonEvent<'a> {
    pub role: &'a str,
    pub checkpoint_id: &'a str,
    pub waits_for_checkpoint: Option<&'a str>,
}

/// Foata-layer Mazurkiewicz trace normalizer: preserves intra-role causal sequence and
/// explicit cross-role baton dependencies while commuting concurrent cross-role actions
/// into a unique canonical `team_dag_hash` with `<= max_team_steps` (LV-VNN-05).
pub fn canonical_mazurkiewicz_baton_dag(
    events: &[TeamBatonEvent<'_>],
    max_team_steps: usize,
) -> (u64, usize) {
    if events.is_empty() || max_team_steps == 0 {
        return (0xcbf29ce484222325, 0);
    }

    // Preserve intra-role order while deduplicating immediate per-role repeats.
    let mut per_role_queues: BTreeMap<&str, Vec<TeamBatonEvent<'_>>> = BTreeMap::new();
    for &ev in events {
        let q = per_role_queues.entry(ev.role).or_default();
        if q.last().map(|last| last.checkpoint_id) != Some(ev.checkpoint_id) {
            q.push(ev);
        }
    }

    let mut completed_cps: BTreeSet<&str> = BTreeSet::new();
    let mut foata_steps: Vec<(&str, &str, usize)> = Vec::new();
    let mut layer_idx = 0usize;

    loop {
        if per_role_queues.values().all(Vec::is_empty) {
            break;
        }
        let mut ready_layer: Vec<(&str, &str)> = Vec::new();
        for (&role, q) in &per_role_queues {
            if let Some(head) = q.first() {
                let dep_ok = head
                    .waits_for_checkpoint
                    .map_or(true, |dep| completed_cps.contains(dep));
                if dep_ok {
                    ready_layer.push((role, head.checkpoint_id));
                }
            }
        }
        if ready_layer.is_empty() {
            // Break cyclic wait deterministically by lexicographic role order.
            for (&role, q) in &per_role_queues {
                if let Some(head) = q.first() {
                    ready_layer.push((role, head.checkpoint_id));
                    break;
                }
            }
        }
        ready_layer.sort_unstable();
        for &(role, cp) in &ready_layer {
            if let Some(q) = per_role_queues.get_mut(role) {
                q.remove(0);
            }
            completed_cps.insert(cp);
            if foata_steps
                .last()
                .map(|&(lr, lcp, _)| (lr, lcp) == (role, cp))
                != Some(true)
            {
                foata_steps.push((role, cp, layer_idx));
            }
        }
        layer_idx += 1;
    }

    while foata_steps.len() > max_team_steps {
        let drop_pos = if foata_steps.len() > 2 { 1 } else { 0 };
        foata_steps.remove(drop_pos);
    }

    let mut h: u64 = 0xcbf29ce484222325;
    for (role, cp, layer) in &foata_steps {
        let layer_str = layer.to_string();
        for b in layer_str
            .as_bytes()
            .iter()
            .chain(b"@")
            .chain(role.as_bytes())
            .chain(b":")
            .chain(cp.as_bytes())
            .chain(b"|")
        {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    (h, foata_steps.len())
}

// ── LV-VNN-06: Single (✦) Anchor, OOV Floor, Zero-kg CBAM, & Censored PFGW ─

/// Enforces the single `(✦)` Omni-Bar anchor invariant across active surfaces:
/// keeps only the highest-salience focused surface anchor so competing floating stars
/// never hijack keyboard focus (LV-VNN-06).
pub fn enforce_single_star_omni_anchor<'a>(
    candidates: &[(&'a str, f32, bool)],
) -> Option<&'a str> {
    candidates
        .iter()
        .filter(|(_, salience, eligible)| *eligible && salience.is_finite())
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(surface_id, _, _)| *surface_id)
}

/// OOV raw dustbin floor guard (LV-VNN-06, CL-SD-01):
/// routes to OOV whenever `best_raw < tau_none` even if double-centered residual margin > 0,
/// while protecting high-confidence duplicate known terms (`best_raw >= high_raw_known_floor`).
pub fn route_lexicon_span(
    best_raw: f32,
    centered_margin: f32,
    tau_none: f32,
    high_raw_known_floor: f32,
) -> &'static str {
    if best_raw >= high_raw_known_floor {
        "known_high_confidence"
    } else if best_raw < tau_none {
        "oov_candidate"
    } else if centered_margin > 0.0 {
        "known_assigned"
    } else {
        "oov_candidate"
    }
}

/// DOM-06 CBAM / CoA compliance metadata aligned 1:1 with Tier 0 `ComplianceMeta` (CNN-36).
#[derive(Debug, Clone, PartialEq)]
pub struct VisionComplianceMeta {
    pub category: String,
    pub mass_kg: f64,
    pub has_verified_report: bool,
    pub cfu_exp10: u8,
}

impl VisionComplianceMeta {
    pub fn cbam_report_ok(&self) -> bool {
        if !self.mass_kg.is_finite() || self.mass_kg < 0.0 {
            return false;
        }
        let is_zero_threshold = CBAM_ZERO_THRESHOLD_CATEGORIES
            .iter()
            .any(|cat| self.category.trim().eq_ignore_ascii_case(cat));
        if is_zero_threshold {
            self.mass_kg <= 0.0 || self.has_verified_report
        } else {
            self.mass_kg < CBAM_STANDARD_MASS_THRESHOLD_KG || self.has_verified_report
        }
    }

    pub fn coa_ok(&self) -> bool {
        self.cfu_exp10 <= COA_MAX_CFU_EXP10
    }

    pub fn clean_approval(&self) -> bool {
        self.cbam_report_ok() && self.coa_ok()
    }
}

/// Conjunctive step-scoped predicate evaluator over `VisionStep` (LV-VNN-06, CNN-36).
pub fn course_matches_step_predicate(
    steps: &[VisionStep],
    required_traits: u16,
    max_duration_ms: u64,
    require_committed_premium: bool,
) -> bool {
    steps.iter().any(|s| {
        let base_ok = (s.traits_mask & required_traits) == required_traits
            && s.duration_ms <= max_duration_ms
            && (!require_committed_premium || (s.committed && s.tier_premium));
        let cbam_ok = match s.cbam_tonnes {
            Some(t) if f64::from(t) * 1_000.0 >= CBAM_STANDARD_MASS_THRESHOLD_KG => {
                s.has_verification_report
            }
            _ => true,
        };
        let coa_ok = s
            .coa_cfu_exponent
            .map_or(true, |exp| exp <= COA_MAX_CFU_EXP10);
        base_ok && cbam_ok && coa_ok
    })
}

/// Category-aware conjunctive step-scoped predicate enforcing the zero-kg CBAM threshold
/// on `"hydrogen"` and `"electricity"` alongside the 50,000 kg threshold on `"steel"` (LV-VNN-06).
pub fn course_matches_step_compliance_predicate(
    steps: &[(VisionStep, Option<VisionComplianceMeta>)],
    required_traits: u16,
    max_duration_ms: u64,
    require_committed_premium: bool,
    require_clean_compliance: bool,
) -> bool {
    steps.iter().any(|(s, meta)| {
        let base_ok = (s.traits_mask & required_traits) == required_traits
            && s.duration_ms <= max_duration_ms
            && (!require_committed_premium || (s.committed && s.tier_premium));
        let compliance_ok = if require_clean_compliance {
            meta.as_ref().is_some_and(VisionComplianceMeta::clean_approval)
        } else {
            meta.as_ref().map_or(true, VisionComplianceMeta::clean_approval)
        };
        base_ok && compliance_ok
    })
}

/// Exact F64 double-centering removing row/column hubness levels (`mean == 0` within `< 1e-12`).
pub fn double_center_f64(raw: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let m = raw.len();
    if m == 0 {
        return Vec::new();
    }
    let n = raw[0].len();
    if n == 0 {
        return vec![Vec::new(); m];
    }
    let mut row_means = vec![0.0f64; m];
    let mut col_means = vec![0.0f64; n];
    let mut total = 0.0f64;

    for (i, row) in raw.iter().enumerate() {
        assert_eq!(row.len(), n, "double_center_f64 requires rectangular matrix");
        let s: f64 = row.iter().copied().sum();
        row_means[i] = s / n as f64;
        total += s;
        for (j, &v) in row.iter().enumerate() {
            col_means[j] += v;
        }
    }
    for cm in &mut col_means {
        *cm /= m as f64;
    }
    let grand = total / (m * n) as f64;

    let mut out = vec![vec![0.0f64; n]; m];
    for i in 0..m {
        for j in 0..n {
            out[i][j] = raw[i][j] - row_means[i] - col_means[j] + grand;
        }
    }
    out
}

fn logsumexp_f64(xs: &[f64]) -> f64 {
    let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !max_x.is_finite() {
        return f64::NEG_INFINITY;
    }
    let sum_exp: f64 = xs.iter().map(|&x| (x - max_x).exp()).sum();
    max_x + sum_exp.ln()
}

/// Zero-cycle dustbin log-domain Sinkhorn PFGW bridge for refactored & censored checkpoints (LV-VNN-06).
///
/// - `censored_ghosts[i] == true` (redacted/deleted ghost ROI) or `scope_ok[i][j] == false`
///   blocks matching before transport so censored orphans never hijack high-salience hub buttons.
/// - Combines F64 double-centered visual similarity with a Partial Fused Gromov-Wasserstein
///   relative layout-order distortion penalty and an explicit `(M+1) x (N+1)` dustbin slack channel.
/// - Enforces strict cycle-free (monotone when `require_monotone_order == true`) 1:1 assignment.
pub fn dustbin_sinkhorn_pfgw_bridge(
    raw_sim: &[Vec<f64>],
    scope_ok: &[Vec<bool>],
    censored_ghosts: &[bool],
    ghost_order: &[usize],
    live_order: &[usize],
    require_monotone_order: bool,
) -> Vec<Option<(usize, f64)>> {
    let m = raw_sim.len();
    if m == 0 {
        return Vec::new();
    }
    let n = raw_sim[0].len();
    if n == 0 {
        return vec![None; m];
    }

    let centered = if m > 1 && n > 1 {
        double_center_f64(raw_sim)
    } else {
        raw_sim.to_vec()
    };

    let max_g_ord = (*ghost_order.iter().max().unwrap_or(&1)).max(1) as f64;
    let max_l_ord = (*live_order.iter().max().unwrap_or(&1)).max(1) as f64;
    let inv_temp = 12.0f64;
    // 0.24 made valid 1:1 matches fall below the dustbin mass in the LV-VNN-06
    // bridge vector (0.479 < 0.521); 0.12 preserves the orphan->dustbin veto
    // while letting clean 1:1 matches pass the 0.45 mass threshold.
    let dustbin_tau = 0.12f64;
    let gw_lambda = 0.22f64;
    let absent_logit = -1.0e6f64;

    // Augmented (m + 1) x (n + 1) log-affinity matrix with row m and col n as dustbins.
    let mut log_k = vec![vec![dustbin_tau * inv_temp; n + 1]; m + 1];
    for i in 0..m {
        for j in 0..n {
            if censored_ghosts.get(i).copied().unwrap_or(false)
                || !scope_ok
                    .get(i)
                    .and_then(|r| r.get(j))
                    .copied()
                    .unwrap_or(false)
                || raw_sim[i][j] < 0.40
            {
                log_k[i][j] = absent_logit;
            } else {
                let g_rel = ghost_order.get(i).copied().unwrap_or(i) as f64 / max_g_ord;
                let l_rel = live_order.get(j).copied().unwrap_or(j) as f64 / max_l_ord;
                let pfgw_score = centered[i][j] - gw_lambda * (g_rel - l_rel).abs();
                log_k[i][j] = pfgw_score * inv_temp;
            }
        }
    }
    log_k[m][n] = 0.0;

    // Target marginals: 1.0 for each real row/col, n for dustbin row m, m for dustbin col n.
    let mut log_r = vec![0.0f64; m + 1];
    log_r[m] = (n as f64).ln();
    let mut log_c = vec![0.0f64; n + 1];
    log_c[n] = (m as f64).ln();

    let mut u = vec![0.0f64; m + 1];
    let mut v = vec![0.0f64; n + 1];
    let mut scratch_row = vec![0.0f64; n + 1];
    let mut scratch_col = vec![0.0f64; m + 1];

    for _ in 0..40 {
        for i in 0..=m {
            for j in 0..=n {
                scratch_row[j] = log_k[i][j] + v[j];
            }
            u[i] = log_r[i] - logsumexp_f64(&scratch_row);
        }
        for j in 0..=n {
            for i in 0..=m {
                scratch_col[i] = log_k[i][j] + u[i];
            }
            v[j] = log_c[j] - logsumexp_f64(&scratch_col);
        }
    }

    // Collect candidate transport masses exceeding dustbin mass for each ghost row.
    let mut candidates: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..m {
        if censored_ghosts.get(i).copied().unwrap_or(false) {
            continue;
        }
        let dust_mass = (u[i] + log_k[i][n] + v[n]).exp();
        let mut best_j = None;
        let mut best_mass = 0.0f64;
        for j in 0..n {
            if log_k[i][j] <= absent_logit / 2.0 {
                continue;
            }
            let mass = (u[i] + log_k[i][j] + v[j]).exp();
            if mass > best_mass {
                best_mass = mass;
                best_j = Some(j);
            }
        }
        if let Some(j) = best_j {
            if best_mass > dust_mass && best_mass >= 0.45 {
                candidates.push((best_mass, i, j));
            }
        }
    }

    // Greedy 1:1 cycle-free selection sorted by descending transport mass.
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut assigned: Vec<Option<(usize, f64)>> = vec![None; m];
    let mut used_live = vec![false; n];

    for (mass, i, j) in candidates {
        if assigned[i].is_some() || used_live[j] {
            continue;
        }
        if require_monotone_order {
            let gi = ghost_order.get(i).copied().unwrap_or(i);
            let lj = live_order.get(j).copied().unwrap_or(j);
            let creates_cycle = assigned.iter().enumerate().any(|(oi, slot)| {
                let Some((oj, _)) = slot else { return false };
                let go = ghost_order.get(oi).copied().unwrap_or(oi);
                let lo = live_order.get(*oj).copied().unwrap_or(*oj);
                (gi < go && lj > lo) || (gi > go && lj < lo)
            });
            if creates_cycle {
                continue;
            }
        }
        assigned[i] = Some((j, mass.clamp(0.0, 1.0)));
        used_live[j] = true;
    }

    assigned
}

// ── LV-VNN-07: Spastic Bounce Guard, route_marks_v2, Debiased Credit, Vocab ─

/// Exempts involuntary tremor / progress bounces within `spastic_window_ms` (80 ms)
/// from false rage-click friction penalties (BN-146 / LV-VNN-07).
pub fn is_rage_press_adaptive(presses: &[(i64, f32, f32)], spastic_window_ms: i64) -> bool {
    if presses.is_empty() {
        return false;
    }
    let mut distinct_clusters = 1usize;
    let mut last_cluster_ts = presses[0].0;
    for &(ts, x, y) in &presses[1..] {
        let dist = ((x - presses[0].1).powi(2) + (y - presses[0].2).powi(2)).sqrt();
        if dist <= 12.0 && (ts - last_cluster_ts) > spastic_window_ms {
            distinct_clusters += 1;
            last_cluster_ts = ts;
        }
    }
    distinct_clusters >= 3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteMark {
    PremiumPlusOne,
    AbstainZero,
    DiscountMinusOne,
}

impl RouteMark {
    pub const fn signed_value(self) -> f64 {
        match self {
            Self::PremiumPlusOne => 1.0,
            Self::AbstainZero => 0.0,
            Self::DiscountMinusOne => -1.0,
        }
    }
}

/// Quality & speed-aware `route_marks_v2` for unvisited ghost steps (CN2-45 / LV-VNN-07):
/// slow or friction-ridden detour runs assign `AbstainZero` so unvisited standard steps
/// are never poisoned; only fast (`<= 0.85 * ghost_ms`), friction-free bypasses cast `-1`.
pub fn route_mark_for_unvisited_ghost_step(
    run_ms: u64,
    ghost_ms: u64,
    had_friction_trap: bool,
) -> RouteMark {
    if !had_friction_trap && (run_ms as f64) <= (ghost_ms as f64) * 0.85 {
        RouteMark::DiscountMinusOne
    } else {
        RouteMark::AbstainZero
    }
}

/// Inverse-propensity position-debiased causal credit tally for visual table / badge slots (LV-VNN-07).
/// Prevents top-row click propensity from falsely promoting neutral tokens (`neutral_false_promotion == 0`).
#[derive(Debug, Default, Clone)]
pub struct PositionDebiasedCreditTally {
    ipw_sum: f64,
    ipw_sq_sum: f64,
    positive_unassisted_runs: u32,
    total_obs: u32,
}

impl PositionDebiasedCreditTally {
    pub fn observe(
        &mut self,
        mark: RouteMark,
        visual_slot_rank_1based: usize,
        step_had_fault: bool,
        assisted_run: bool,
    ) {
        if assisted_run {
            return;
        }
        // Broken steps cannot whitewash themselves to +1 (CN2-45).
        let effective_mark = if step_had_fault && mark == RouteMark::PremiumPlusOne {
            RouteMark::DiscountMinusOne
        } else {
            mark
        };
        let rank = visual_slot_rank_1based.max(1) as f64;
        // Top-slot inspection propensity decays as 1 / sqrt(rank); top slots carry slight positive click bias.
        let propensity = (1.0 / rank.sqrt()).clamp(0.15, 1.0);
        let slot_click_bias = 0.12 / rank;
        let debiased = (effective_mark.signed_value() - slot_click_bias) / propensity;

        self.ipw_sum += debiased;
        self.ipw_sq_sum += debiased * debiased;
        self.total_obs += 1;
        if effective_mark == RouteMark::PremiumPlusOne {
            self.positive_unassisted_runs += 1;
        }
    }

    pub fn z_score(&self) -> f64 {
        if self.total_obs < 3 {
            return 0.0;
        }
        let n = f64::from(self.total_obs);
        let mean = self.ipw_sum / n;
        let var = ((self.ipw_sq_sum / n) - mean * mean).max(0.05);
        mean / (var / n).sqrt()
    }

    /// Requires PD-Verdict strong grade (`z >= 2.0`) and `>= 3` unassisted wins for overlay promotion.
    pub fn qualifies_for_vocab_promotion(&self) -> bool {
        self.positive_unassisted_runs >= 3 && self.z_score() >= 2.0
    }
}

/// 64-aligned VocabPlan dynamic promotion locker (LV-VNN-07, CL-SD-02).
/// Reuses Tier 0 `OverlayAwareVocabPlan` (`required -> promoted -> page -> fill`).
pub fn build_64aligned_vocab_plan(
    promoted_lexicon_ids: &[u32],
    required_core: &[u32],
    fill_pool: &[u32],
    plan_size: usize,
) -> Result<(Vec<u32>, [u8; 32])> {
    let plan = OverlayAwareVocabPlan::new(required_core.to_vec(), fill_pool.to_vec(), plan_size)?;
    plan.try_ids_for_with_overlay(promoted_lexicon_ids, &[])
}

// ── LV-VNN-10: F64 Block-Orthogonal Procrustes + 36B Q8M1 Wire Bridge ───────

fn apply_orthogonal_block(slice: &[f64], rot: &[Vec<f64>]) -> Result<Vec<f64>> {
    let d = slice.len();
    if rot.len() != d || rot.iter().any(|row| row.len() != d) {
        bail!("Procrustes block dimension mismatch: expected {d}x{d}");
    }
    let mut out = vec![0.0f64; d];
    for (r, row) in rot.iter().enumerate() {
        let mut acc = 0.0f64;
        for (c, &w) in row.iter().enumerate() {
            acc += w * slice[c];
        }
        out[r] = acc;
    }
    Ok(out)
}

/// Aligns a 768d TIPSv2/SigLino visual patch descriptor across nested MRL shells
/// (`[0..256]`, `[256..384]`, `[384..768]`) via block-diagonal F64 orthogonal Procrustes
/// rotations, guaranteeing zero cross-shell energy leakage (`< 1e-12`) and exact prefix
/// norm preservation (`< 1e-15`) prior to 36-byte Q8M1 serialization (LV-VNN-10, CL-SD-04).
pub fn align_mrl_shells_block_procrustes(
    raw_768: &[f64],
    rot_256: &[Vec<f64>],
    rot_256_to_384: &[Vec<f64>],
    rot_384_to_768: &[Vec<f64>],
) -> Result<Vec<f64>> {
    if raw_768.len() != 768 {
        bail!("align_mrl_shells_block_procrustes expects 768-d vector, got {}", raw_768.len());
    }
    let mut aligned = Vec::with_capacity(768);
    aligned.extend(apply_orthogonal_block(&raw_768[0..256], rot_256)?);
    aligned.extend(apply_orthogonal_block(&raw_768[256..384], rot_256_to_384)?);
    aligned.extend(apply_orthogonal_block(&raw_768[384..768], rot_384_to_768)?);
    Ok(aligned)
}

/// Serializes an MRL prefix (`256d -> 288 B`, `384d -> 432 B`, `768d -> 864 B`) into Tier 0
/// 36-byte Q8M1 blocks (`f16 scale + f16 unit_rms + 32 x i8`) with F64 unit normalization (LV-VNN-10).
pub fn encode_vision_mrl_q8m1(raw_768: &[f64], target_dim: usize) -> Result<Vec<u8>> {
    let raw_f32: Vec<f32> = raw_768.iter().map(|&x| x as f32).collect();
    encode_mrl_q8m1_unit64(&raw_f32, target_dim)
}

/// Decodes 36-byte Q8M1 wire blocks back to F64 for cosine-fidelity verification.
pub fn decode_vision_q8m1(bytes: &[u8]) -> Result<Vec<f64>> {
    Ok(decode_q8m1_f32(bytes)?.into_iter().map(f64::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lv_sds::dimension::DimensionSignals;

    fn divergent_gpu() -> DimensionSignals {
        DimensionSignals {
            declared: None,
            gpu_accelerated: true,
            tree_pixel_divergent: true,
        }
    }

    fn pairwise_swap_rotation(dim: usize, theta_rad: f64) -> Vec<Vec<f64>> {
        let mut mat = vec![vec![0.0f64; dim]; dim];
        let c = theta_rad.cos();
        let s = theta_rad.sin();
        let mut i = 0usize;
        while i + 1 < dim {
            mat[i][i] = c;
            mat[i][i + 1] = -s;
            mat[i + 1][i] = s;
            mat[i + 1][i + 1] = c;
            i += 2;
        }
        if i < dim {
            mat[i][i] = 1.0;
        }
        mat
    }

    #[test]
    fn lv_vnn_01_l0_canvas_2d_order_drift_and_abstain() {
        let mut settler = VisionL0Settler::default();
        let held = ContextCarryMask(SWITCH_CARRY | ContextCarryMask::AUDIO_GAIN_UNDUCKED);
        let v1 = settler.settle_or_reuse(42, &divergent_gpu(), SurfaceDimension::True3D, held);
        assert_eq!(v1.probe_calls_used, 1);
        assert!(v1.exempt_prior_exploration);
        assert_eq!(v1.carried.0, SWITCH_CARRY);
        let v2 = settler.settle_or_reuse(42, &divergent_gpu(), SurfaceDimension::True3D, held);
        assert_eq!(v2.probe_calls_used, 0);

        let mut numberer = ArtboardStickyNumberer::default();
        // Reverse Z-layer + staggered 3-column toolbar row (tests strict-weak-order transitivity)
        let frame1 = vec![
            RawVisionBox {
                anchor: "footer".into(),
                rect: BBox::new(0.10, 0.80, 0.40, 0.88),
                is_transient_event: false,
                consecutive_scans: 3,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "hdr_right".into(),
                rect: BBox::new(0.70, 0.13, 0.90, 0.21),
                is_transient_event: false,
                consecutive_scans: 3,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "hdr_mid".into(),
                rect: BBox::new(0.40, 0.115, 0.60, 0.195),
                is_transient_event: false,
                consecutive_scans: 3,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "hdr_left".into(),
                rect: BBox::new(0.10, 0.10, 0.30, 0.18),
                is_transient_event: false,
                consecutive_scans: 3,
                is_stationary_spinner: false,
            },
        ];
        let b1 = numberer.update(&frame1);
        let anchors1: Vec<&str> = b1.iter().map(|b| b.anchor.as_str()).collect();
        assert_eq!(anchors1, vec!["hdr_left", "hdr_mid", "hdr_right", "footer"]);
        assert_eq!(b1[0].number, 1);
        assert_eq!(b1[3].number, 4);

        // 0.02 micro-drift + 1-tick background particle + stationary spinner + child status dot
        let frame2 = vec![
            RawVisionBox {
                anchor: "footer".into(),
                rect: BBox::new(0.12, 0.80, 0.42, 0.88),
                is_transient_event: false,
                consecutive_scans: 4,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "hdr_right".into(),
                rect: BBox::new(0.72, 0.13, 0.92, 0.21),
                is_transient_event: false,
                consecutive_scans: 4,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "hdr_mid".into(),
                rect: BBox::new(0.42, 0.115, 0.62, 0.195),
                is_transient_event: false,
                consecutive_scans: 4,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "hdr_left".into(),
                rect: BBox::new(0.12, 0.10, 0.32, 0.18),
                is_transient_event: false,
                consecutive_scans: 4,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "bg_particle".into(),
                rect: BBox::new(0.70, 0.50, 0.74, 0.54),
                is_transient_event: true,
                consecutive_scans: 1,
                is_stationary_spinner: false,
            },
            RawVisionBox {
                anchor: "loading_spinner".into(),
                rect: BBox::new(0.50, 0.50, 0.55, 0.55),
                is_transient_event: false,
                consecutive_scans: 8,
                is_stationary_spinner: true,
            },
            RawVisionBox {
                anchor: "inner_dot".into(),
                rect: BBox::new(0.15, 0.12, 0.18, 0.15),
                is_transient_event: true,
                consecutive_scans: 1,
                is_stationary_spinner: false,
            },
        ];
        let b2 = numberer.update(&frame2);
        assert_eq!(b2.len(), 4);
        assert_eq!(b2[0].number, 1);
        assert_eq!(b2[3].number, 4);
        assert!(b2[0].changed);
        assert_eq!(
            resolve_cross_testimony(&[("drawing", "12"), ("bom", "10")], false),
            TerminalDecision::AbstainConflict
        );
    }

    #[test]
    fn lv_vnn_02_window_title_scrub_and_kiosk_guard() {
        // 1) HiDPI secondary monitor with negative virtual desktop coordinates (-2560, -1440) at 1.5x scale
        let left_monitor = DesktopVirtualRect {
            x0_px: -2560,
            y0_px: -1440,
            x1_px: 0,
            y1_px: 0,
        };
        let pill_window = DesktopVirtualRect {
            x0_px: -2304,
            y0_px: -1296,
            x1_px: -1280,
            y1_px: -576,
        };
        let cap = normalize_hidpi_virtual_capture(pill_window, left_monitor, 1.5).unwrap();
        assert_eq!(cap.negative_coord_clip_px, 0);
        assert!((cap.normalized_bbox.x0 - 0.10).abs() < 1e-6);
        assert!((cap.normalized_bbox.x1 - 0.50).abs() < 1e-6);

        // 2) Both path-trailing AND path-leading window titles collapse to the identical canonical label
        let t1 = canonicalize_desktop_window_title(
            r"채권자목록표 - C:\Users\alice_kim\Desktop\insolvency_case\claim_v2.xlsx [branch: feat/private-macro]",
        );
        let t2 = canonicalize_desktop_window_title(
            r"D:\work\bob_lee\claim_final.xlsx - 채권자목록표 [branch: main]",
        );
        let t3 = canonicalize_desktop_window_title(
            "/Users/charlie_park/cases/claim_v9.xlsx — 채권자목록표 (branch: hotfix/secret)",
        );
        assert_eq!(t1, "채권자목록표");
        assert_eq!(t1, t2);
        assert_eq!(t2, t3);
        assert!(!t1.contains("alice_kim") && !t1.contains("private-macro"));

        // 3) CounterKiosk & comment/multi-statement SQL bypass guard
        assert_eq!(
            check_kiosk_sql_guard(true, "SELECT id FROM stage_cues LIMIT 10"),
            TerminalDecision::KioskForbidden
        );
        assert_eq!(
            check_kiosk_sql_guard(false, "DROP TABLE items"),
            TerminalDecision::KioskForbidden
        );
        assert_eq!(
            check_kiosk_sql_guard(false, "/* comment */ SELECT 1; DROP TABLE stage_cues"),
            TerminalDecision::KioskForbidden
        );
        assert_eq!(
            check_kiosk_sql_guard(false, "SELECT id FROM stage_cues LIMIT 50"),
            TerminalDecision::Proceed
        );
    }

    #[test]
    fn lv_vnn_03_readability_gate_and_scope_zero_bleed() {
        // Glare & black-fade VLM 0-call pre-block; 1 call after camera re-aim
        let glare_frame = precheck_vision_frame(0.45, 0.52, 6.0);
        let black_frame = precheck_vision_frame(0.01, 0.10, 6.0);
        let reaimed_frame = precheck_vision_frame(0.45, 0.12, 6.0);
        assert!(!glare_frame.allow_vlm && glare_frame.need_reposition);
        assert!(!black_frame.allow_vlm && black_frame.is_black_fade);
        assert!(reaimed_frame.allow_vlm);

        // Axiom A1 physical contradiction veto & < 5 N fake-wall rehabilitation
        let fake_wall = evaluate_axiom_a1_physical_veto(PhysicalContactObservation {
            visual_obstacle_prob: 0.91,
            contact_force_n: 2.8,
            sweep_displacement_m: 0.18,
            safety_interlock_tripped: false,
        });
        let unseen_glass_stop = evaluate_axiom_a1_physical_veto(PhysicalContactObservation {
            visual_obstacle_prob: 0.05,
            contact_force_n: 19.5,
            sweep_displacement_m: 0.002,
            safety_interlock_tripped: false,
        });
        assert_eq!(fake_wall, AxiomA1Verdict::RehabilitateIllusoryObstacle);
        assert_eq!(unseen_glass_stop, AxiomA1Verdict::PhysicalVetoHalt);

        // Cross-surface EpochScopeToken zero-bleed (game vs Field-3D at cosine 0.92 -> 0.0)
        let game = EpochScopeToken {
            env_tier: 1,
            ruleset: 7,
        };
        let field3d = EpochScopeToken {
            env_tier: 0,
            ruleset: 3,
        };
        assert_eq!(evaluate_cross_surface_bridge(game, field3d, 0.92, false), 0.0);
        assert_eq!(evaluate_cross_surface_bridge(field3d, field3d, 0.92, true), 0.0);
    }

    #[test]
    fn lv_vnn_04_truth_fence_and_canonical_solo_reducer() {
        let fence = ControlPathTruthFence::default();
        assert!(fence.is_clean() && fence.truth_reads() == 0);

        let mk = |id: &str, split_ms: u64, dur_ms: u64, com: bool| VisionStep {
            checkpoint_id: id.into(),
            split_ms,
            committed: com,
            traits_mask: 0x0003,
            duration_ms: dur_ms,
            tier_premium: true,
            cbam_tonnes: None,
            coa_cfu_exponent: None,
            has_verification_report: false,
        };
        // S0(0) -> S1(5000, dur 5000) -> Modal(8000, dur 3000) -> S1(15000, dur 7000) -> S2(20000, dur 5000)
        let raw = vec![
            mk("S0", 0, 0, false),
            mk("S1", 5_000, 5_000, false),
            mk("Modal", 8_000, 3_000, false),
            mk("S1", 15_000, 7_000, false),
            mk("S2", 20_000, 5_000, false),
        ];
        let total_dur_before: u64 = raw.iter().map(|s| s.duration_ms).sum();
        let red = reduce_canonical_vision_course(&raw, 10);
        let ids: Vec<&str> = red.iter().map(|s| s.checkpoint_id.as_str()).collect();
        let total_dur_after: u64 = red.iter().map(|s| s.duration_ms).sum();
        assert_eq!(ids, vec!["S0", "S1", "S2"]);
        assert_eq!(red[2].split_ms, 20_000);
        assert_eq!(total_dur_before, total_dur_after);

        // Committed intermediate loop (Hub -> Shop(committed) -> Hub -> Goal) must retain Shop
        // and conserve duration even when > 10 uncommitted waypoints are pruned.
        let mut long_course = vec![
            mk("Hub", 0, 0, false),
            mk("Shop", 4_000, 4_000, true),
            mk("Hub", 7_000, 3_000, false),
        ];
        for i in 0..10 {
            let split = 8_000 + (i + 1) * 1_000;
            long_course.push(mk(&format!("W{i}"), split, 1_000, false));
        }
        long_course.push(mk("Goal", 22_000, 4_000, true));
        let long_dur_before: u64 = long_course.iter().map(|s| s.duration_ms).sum();
        let long_red = reduce_canonical_vision_course(&long_course, 10);
        let long_dur_after: u64 = long_red.iter().map(|s| s.duration_ms).sum();
        assert_eq!(long_red.len(), 10);
        assert_eq!(long_dur_before, long_dur_after);
        assert!(long_red.iter().any(|s| s.checkpoint_id == "Shop" && s.committed));
        assert_eq!(long_red.last().unwrap().checkpoint_id, "Goal");
    }

    #[test]
    fn lv_vnn_05_xr_switch_carry_and_16step_team_dag() {
        let mut settler = VisionL0Settler::default();
        let held = ContextCarryMask(SWITCH_CARRY | ContextCarryMask::AUDIO_GAIN_UNDUCKED);
        let sim = settler.settle_or_reuse(1, &divergent_gpu(), SurfaceDimension::True3D, held);
        assert_eq!(sim.settled_dim, SurfaceDimension::True3D);
        let xr_signals = DimensionSignals {
            declared: Some(SurfaceDimension::Planar2_5D),
            ..Default::default()
        };
        let xr = settler.settle_or_reuse(2, &xr_signals, SurfaceDimension::Planar2_5D, held);
        assert_eq!(xr.probe_calls_used, 0);
        assert!(xr.exempt_prior_exploration);
        assert_eq!(xr.carried.0, SWITCH_CARRY);
        assert_eq!(xr.dropped.0, ContextCarryMask::AUDIO_GAIN_UNDUCKED);

        // Independent parallel role actions commute to 1 canonical Foata-Mazurkiewicz hash,
        // while reversed intra-role causal order produces a distinct hash.
        let r1_a = TeamBatonEvent { role: "r1", checkpoint_id: "cp1", waits_for_checkpoint: None };
        let r1_b = TeamBatonEvent { role: "r1", checkpoint_id: "cp3", waits_for_checkpoint: Some("cp2") };
        let r2_a = TeamBatonEvent { role: "r2", checkpoint_id: "cp2", waits_for_checkpoint: None };
        let r2_b = TeamBatonEvent { role: "r2", checkpoint_id: "cp4", waits_for_checkpoint: Some("cp1") };

        let valid_interleavings = [
            vec![r1_a, r2_a, r1_b, r2_b],
            vec![r2_a, r1_a, r2_b, r1_b],
            vec![r1_a, r2_a, r2_b, r1_b],
            vec![r2_a, r1_a, r1_b, r2_b],
        ];
        let hashes: BTreeSet<u64> = valid_interleavings
            .iter()
            .map(|seq| {
                let (h, len) = canonical_mazurkiewicz_baton_dag(seq, 16);
                assert!(len <= 16);
                h
            })
            .collect();
        assert_eq!(hashes.len(), 1);

        let reversed_causal = vec![
            TeamBatonEvent { role: "r1", checkpoint_id: "cp3", waits_for_checkpoint: None },
            TeamBatonEvent { role: "r1", checkpoint_id: "cp1", waits_for_checkpoint: None },
            r2_a,
            r2_b,
        ];
        let (rev_hash, _) = canonical_mazurkiewicz_baton_dag(&reversed_causal, 16);
        assert!(!hashes.contains(&rev_hash));
    }

    #[test]
    fn lv_vnn_06_raw_dustbin_and_step_scoped_predicate() {
        // 1) Single (✦) Omni-Bar anchor invariant
        let active_anchor = enforce_single_star_omni_anchor(&[
            ("louis_docs_studio", 0.72, true),
            ("shared_router", 0.94, true),
            ("louis_pill_vault", 0.99, false),
        ]);
        assert_eq!(active_anchor, Some("shared_router"));

        // 2) OOV raw dustbin floor guard
        assert_eq!(route_lexicon_span(0.31, 0.18, 0.42, 0.78), "oov_candidate");
        assert_eq!(
            route_lexicon_span(0.89, -0.04, 0.42, 0.78),
            "known_high_confidence"
        );

        // 3) Step-scoped conjunctive predicate + Hydrogen 0-kg CBAM threshold vs Steel 50-t threshold
        let base_step = VisionStep {
            checkpoint_id: "c".into(),
            split_ms: 3_800,
            committed: true,
            traits_mask: 0x0001,
            duration_ms: 3_800,
            tier_premium: true,
            cbam_tonnes: Some(49),
            coa_cfu_exponent: Some(3),
            has_verification_report: false,
        };
        let leak_course = vec![
            (
                VisionStep {
                    checkpoint_id: "a".into(),
                    traits_mask: 0x0000,
                    duration_ms: 14_000,
                    committed: false,
                    ..base_step.clone()
                },
                Some(VisionComplianceMeta {
                    category: "steel".into(),
                    mass_kg: 49_500.0,
                    has_verified_report: false,
                    cfu_exp10: 3,
                }),
            ),
            (
                VisionStep {
                    checkpoint_id: "b".into(),
                    tier_premium: false,
                    duration_ms: 3_500,
                    ..base_step.clone()
                },
                Some(VisionComplianceMeta {
                    category: "steel".into(),
                    mass_kg: 49_500.0,
                    has_verified_report: false,
                    cfu_exp10: 3,
                }),
            ),
        ];
        let hydrogen_500kg_unverified = vec![(
            base_step.clone(),
            Some(VisionComplianceMeta {
                category: "hydrogen".into(),
                mass_kg: 500.0,
                has_verified_report: false,
                cfu_exp10: 3,
            }),
        )];
        let steel_49500kg_clean = vec![(
            base_step.clone(),
            Some(VisionComplianceMeta {
                category: "steel".into(),
                mass_kg: 49_500.0,
                has_verified_report: false,
                cfu_exp10: 3,
            }),
        )];
        let violating_coa_1e4 = vec![(
            base_step,
            Some(VisionComplianceMeta {
                category: "steel".into(),
                mass_kg: 49_500.0,
                has_verified_report: false,
                cfu_exp10: 4,
            }),
        )];

        assert!(!course_matches_step_compliance_predicate(
            &leak_course,
            0x0001,
            5_000,
            true,
            true
        ));
        assert!(!course_matches_step_compliance_predicate(
            &hydrogen_500kg_unverified,
            0x0001,
            5_000,
            true,
            true
        ));
        assert!(course_matches_step_compliance_predicate(
            &steel_49500kg_clean,
            0x0001,
            5_000,
            true,
            true
        ));
        assert!(!course_matches_step_compliance_predicate(
            &violating_coa_1e4,
            0x0001,
            5_000,
            true,
            true
        ));

        // 4) Zero-cycle dustbin Sinkhorn PFGW bridge: orphan G1 must go to dustbin (None),
        //    never hijacking hub button L3 (col 3), both with and without explicit censored flag.
        let sim_cen = vec![
            vec![0.93, 0.18, 0.15, 0.58],
            vec![0.22, 0.24, 0.19, 0.61],
            vec![0.16, 0.92, 0.21, 0.57],
            vec![0.14, 0.20, 0.94, 0.56],
        ];
        let dc = double_center_f64(&sim_cen);
        assert!(dc
            .iter()
            .all(|row| (row.iter().sum::<f64>() / 4.0).abs() < 1e-12));

        let scope = vec![vec![true; 4]; 4];
        for mask in [[false, true, false, false], [false, false, false, false]] {
            let out = dustbin_sinkhorn_pfgw_bridge(
                &sim_cen,
                &scope,
                &mask,
                &[0, 1, 2, 3],
                &[0, 1, 2, 3],
                true,
            );
            assert_eq!(out[0].map(|x| x.0), Some(0));
            assert_eq!(out[1], None, "orphan G1 hijacked hub button under mask={mask:?}");
            assert_eq!(out[2].map(|x| x.0), Some(1));
            assert_eq!(out[3].map(|x| x.0), Some(2));
        }
    }

    #[test]
    fn lv_vnn_07_debiased_credit_and_64aligned_vocab_plan() {
        // 1) 80 ms spastic bounce exemption (BN-146)
        let tremor_presses = [
            (0i64, 400.0, 300.0),
            (45, 402.0, 301.0),
            (85, 399.0, 302.0),
            (130, 401.0, 300.0),
        ];
        assert!(is_rage_press_adaptive(&tremor_presses, 0));
        assert!(!is_rage_press_adaptive(&tremor_presses, SPASTIC_BOUNCE_MS));

        // 2) route_marks_v2 unvisited ghost-step Abstain(0) on slow friction detour
        assert_eq!(
            route_mark_for_unvisited_ghost_step(45_000, 15_000, true),
            RouteMark::AbstainZero
        );
        assert_eq!(
            route_mark_for_unvisited_ghost_step(11_000, 15_000, false),
            RouteMark::DiscountMinusOne
        );

        // 3) Visual table position-debiased credit blocks neutral top-slot false promotion
        let mut neutral_top_slot = PositionDebiasedCreditTally::default();
        for _ in 0..6 {
            neutral_top_slot.observe(RouteMark::AbstainZero, 1, false, false);
        }
        assert!(!neutral_top_slot.qualifies_for_vocab_promotion());

        let mut causal_winner_slot4 = PositionDebiasedCreditTally::default();
        for _ in 0..4 {
            causal_winner_slot4.observe(RouteMark::PremiumPlusOne, 4, false, false);
        }
        assert!(causal_winner_slot4.qualifies_for_vocab_promotion());

        // 4) 64-aligned VocabPlan (16,384) locks promoted tokens with 100% retention
        let promoted = [90_001u32, 90_002];
        let required: Vec<u32> = (0..64).collect();
        let fill: Vec<u32> = (1000..18_000).collect();
        let (plan, audit) = build_64aligned_vocab_plan(&promoted, &required, &fill, 16_384).unwrap();
        assert_eq!(plan.len(), 16_384);
        assert_eq!(plan.len() % 64, 0);
        assert!(promoted.iter().all(|t| plan.contains(t)));
        assert_ne!(audit, [0u8; 32]);
    }

    #[test]
    fn lv_vnn_10_mrl_q8m1_36byte_block_wire_fidelity() {
        let mut raw_shell_only_256 = vec![0.0f64; 768];
        for (i, slot) in raw_shell_only_256[..256].iter_mut().enumerate() {
            *slot = ((i as f64 + 1.0) * 0.137).sin();
        }
        let r256 = pairwise_swap_rotation(256, 0.41);
        let r128 = pairwise_swap_rotation(128, -0.63);
        let r384 = pairwise_swap_rotation(384, 0.27);
        let aligned_shell =
            align_mrl_shells_block_procrustes(&raw_shell_only_256, &r256, &r128, &r384).unwrap();
        let cross_shell_leak: f64 = aligned_shell[256..].iter().map(|x| x.abs()).sum();
        assert!(cross_shell_leak < 1e-12, "cross-shell leak={cross_shell_leak}");

        let orig_256_norm: f64 = raw_shell_only_256[..256].iter().map(|x| x * x).sum::<f64>().sqrt();
        let rot_256_norm: f64 = aligned_shell[..256].iter().map(|x| x * x).sum::<f64>().sqrt();
        assert!((orig_256_norm - rot_256_norm).abs() < 1e-14);

        let raw: Vec<f64> = (0..768).map(|i| ((i as f64) * 0.137).sin()).collect();
        let aligned = align_mrl_shells_block_procrustes(&raw, &r256, &r128, &r384).unwrap();
        let wire_256 = encode_vision_mrl_q8m1(&aligned, 256).unwrap();
        let wire_384 = encode_vision_mrl_q8m1(&aligned, 384).unwrap();
        let wire_768 = encode_vision_mrl_q8m1(&aligned, 768).unwrap();
        assert_eq!(wire_256.len(), 288);
        assert_eq!(wire_384.len(), 432);
        assert_eq!(wire_768.len(), 864);
        assert_eq!(wire_256.len(), (256 / Q8M1_BLOCK_DIM) * Q8M1_BLOCK_BYTES);

        let dec = decode_vision_q8m1(&wire_256).unwrap();
        let pref_norm = aligned[..256].iter().map(|x| x * x).sum::<f64>().sqrt();
        let unit_orig: Vec<f64> = aligned[..256].iter().map(|x| x / pref_norm).collect();
        let unit_norm_err = (unit_orig.iter().map(|x| x * x).sum::<f64>().sqrt() - 1.0).abs();
        assert!(unit_norm_err < 1e-15);

        let dot: f64 = unit_orig.iter().zip(&dec).map(|(a, b)| a * b).sum();
        let dec_norm = dec.iter().map(|x| x * x).sum::<f64>().sqrt();
        let cos_distortion = 1.0 - (dot / dec_norm);
        assert!(cos_distortion < 0.002, "cosine distortion {cos_distortion}");
    }
}

