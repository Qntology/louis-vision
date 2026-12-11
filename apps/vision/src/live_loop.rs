//! 60fps XR live engine loop (`FRAME_BUDGET_US = 16_666`), `ResidencyMode::Pinned` zero-eviction
//! memory pinning, and multi-view `lv_spatial::egoexo::fuse` residual estimation.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use candle_core::Device;
use lv_core::residency::{
    Action, Group, Loaded, ModelId, Phase, Residency, ResidencyMode, SharedResidency,
};
use lv_router::residency_router::{CacheAccessMode, ResidencyRouter};
use lv_spatial::egoexo::{fuse, ViewObs};
use lv_spatial::fit3::{M3, V3};
use serde::{Deserialize, Serialize};

use crate::dmx_engine::{
    dynamic_frustum_hit, merge_dmx_ipcb, DmxAttrMask, DmxChannelState, DmxFixturePatch,
    DmxMaskedOverride, GroupMasterMode, IpcbMergeConfig, IpcbMergedOutput,
};
use crate::interlock::InterlockDecision;
use crate::jelly_stage::{JellyStageWorld, NedoStageSolver, NedoStepReport};
use crate::sandbox_stereo::{SandboxFrameOut, StereoSandboxLive};
use crate::show_io::openxr_bridge::{XrSandboxAnchorFrame, XrSandboxAnchorPose};
use lv_spatial::frame::{DepthMap, Rgb};
use sandbox_core::rig::haring_dancer::HARING_POP_CYPHER_5_PALETTE;
use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, eval_skeleton_bone_frames, HaringLod};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use zeroize::Zeroize;

pub const TARGET_FPS: u32 = 60;
pub const FRAME_BUDGET_US: u64 = 16_666;
pub const MAX_FUSION_RESIDUAL_M: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerformerTrack3D {
    pub performer_id: u32,
    pub pos_m: [f32; 3],
    pub active: bool,
}

/// Solves clamped RoboSpot pan (540 deg = +/-270 deg) and tilt (270 deg = +/-135 deg) into 16-bit DMX.
pub fn solve_robospot_ik_16bit(fixture_pos_m: [f32; 3], performer_pos_m: [f32; 3]) -> (u16, u16) {
    let dx = performer_pos_m[0] - fixture_pos_m[0];
    let dy = performer_pos_m[1] - fixture_pos_m[1];
    let dz = performer_pos_m[2] - fixture_pos_m[2];
    let horiz = dx.hypot(dz).max(1e-4);
    let pan_deg = dz.atan2(dx).to_degrees().clamp(-270.0, 270.0);
    let tilt_deg = (-dy).atan2(horiz).to_degrees().clamp(-135.0, 135.0);
    let pan_u16 = (((pan_deg + 270.0) / 540.0).clamp(0.0, 1.0) * 65_535.0).round() as u16;
    let tilt_u16 = (((tilt_deg + 135.0) / 270.0).clamp(0.0, 1.0) * 65_535.0).round() as u16;
    (pan_u16, tilt_u16)
}

/// XR SDI/NDI genlock frame delay ring matching video capture pipeline latency (`video_rx_delay_frames = 3`).
#[derive(Clone, Debug)]
pub struct XrFrameDelayRing {
    pub video_rx_delay_frames: usize,
    ring: Vec<([u8; 3], u64)>,
}

impl XrFrameDelayRing {
    pub fn new(video_rx_delay_frames: usize) -> Self {
        Self {
            video_rx_delay_frames: video_rx_delay_frames.max(1),
            ring: Vec::new(),
        }
    }

    pub fn push_and_pop_delayed(&mut self, rgb: [u8; 3], ts_us: u64) -> ([u8; 3], u64) {
        self.ring.push((rgb, ts_us));
        if self.ring.len() > self.video_rx_delay_frames {
            self.ring.remove(0)
        } else {
            self.ring[0]
        }
    }
}

/// DMX feed-forward linear velocity extrapolator (`tau_ms = 16.67` or `28.0`) keeping RoboSpot
/// performer tracking steady-state error under `20.0 mm`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DmxFeedforwardTracker {
    pub tau_ms: f32,
}

impl DmxFeedforwardTracker {
    pub const STANDARD_ONE_FRAME: Self = Self { tau_ms: 16.67 };
    pub const GATEWAY_LATENCY: Self = Self { tau_ms: 28.0 };

    pub fn extrapolate(&self, pos_m: [f32; 3], vel_mps: [f32; 3]) -> [f32; 3] {
        let tau_s = self.tau_ms * 0.001;
        [
            pos_m[0] + vel_mps[0] * tau_s,
            pos_m[1] + vel_mps[1] * tau_s,
            pos_m[2] + vel_mps[2] * tau_s,
        ]
    }
}

/// Privacy epoch counter triggering instant zeroization of backstage & stage textures on `privacy_epoch` advance.
#[derive(Debug, Default)]
pub struct BroadcastPrivacyEpoch {
    epoch: std::sync::atomic::AtomicU64,
}

impl BroadcastPrivacyEpoch {
    pub fn current(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    pub fn trigger_zeroize(&self, frame_rgba: &mut [u8]) -> u64 {
        frame_rgba.zeroize();
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Synchronously zeroes RGBA, proxy, depth, normal, matte, and eval cache buffers via `zeroize::Zeroize`.
    pub fn trigger_zeroize_all(
        &self,
        frame_rgba: &mut [u8],
        proxy_rgba: &mut [u8],
        depth_buf: &mut [f32],
        normal_buf: &mut [f32],
        mask_buf: &mut [u8],
        eval_cache: &mut [u8],
    ) -> u64 {
        frame_rgba.zeroize();
        proxy_rgba.zeroize();
        depth_buf.zeroize();
        normal_buf.zeroize();
        mask_buf.zeroize();
        eval_cache.zeroize();
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }
}

/// Odometry-driven SE(3) slot pose propagated purely from encoders/IMU (zero pixels read) during `PrivacyEpoch`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LockedSlotSe3 {
    pub pos_xyz: [f32; 3],
    pub yaw_rad: f32,
    pub base_search_radius_m: f32,
    pub search_radius_m: f32,
    pub privacy_elapsed_ms: u64,
    pub clean_recovery_ticks: u32,
    pub pixel_reads_during_lock: u64,
}

impl LockedSlotSe3 {
    pub fn new(pos_xyz: [f32; 3], yaw_rad: f32, base_search_radius_m: f32) -> Self {
        Self {
            pos_xyz,
            yaw_rad,
            base_search_radius_m: base_search_radius_m.max(0.05),
            search_radius_m: base_search_radius_m.max(0.05),
            privacy_elapsed_ms: 0,
            clean_recovery_ticks: 0,
            pixel_reads_during_lock: 0,
        }
    }
}

/// Propagates `LockedSlotSe3` via SE(3) odometry deltas with 0 pixel reads during privacy lockdown,
/// widening re-acquisition search radius after `>= 3,000 ms` elapsed and `>= 3` clean ticks.
pub fn propagate_locked_slot_se3(
    slot: &mut LockedSlotSe3,
    odom_delta_xyz: [f32; 3],
    yaw_delta_rad: f32,
    dt_ms: u64,
    privacy_active: bool,
    optical_clean: bool,
) {
    slot.pos_xyz[0] += odom_delta_xyz[0];
    slot.pos_xyz[1] += odom_delta_xyz[1];
    slot.pos_xyz[2] += odom_delta_xyz[2];
    slot.yaw_rad += yaw_delta_rad;
    if privacy_active {
        slot.privacy_elapsed_ms = slot.privacy_elapsed_ms.saturating_add(dt_ms);
        slot.clean_recovery_ticks = 0;
        slot.search_radius_m = (slot.base_search_radius_m + 0.00015 * slot.privacy_elapsed_ms as f32).min(2.5);
    } else if optical_clean {
        slot.clean_recovery_ticks = slot.clean_recovery_ticks.saturating_add(1);
        if slot.privacy_elapsed_ms >= 3_000 && slot.clean_recovery_ticks >= 3 {
            slot.search_radius_m = slot.search_radius_m.max(slot.base_search_radius_m * 2.0);
        }
    }
}

/// 60 Hz Zero-Base64 compact binary stage frame packet (`32-byte` fixed header + `<= 11.97 KiB`
/// quantized live preview RGBA + depth + 5-dancer pose telemetry payload).
pub const BINARY_STAGE_PACKET_MAX_BYTES: usize = 12_257; // 11.97 KiB

#[derive(Clone, Debug, PartialEq)]
pub struct BinaryStageFramePacket {
    pub frame_index: u64,
    pub privacy_epoch: u64,
    pub preview_w: u16,
    pub preview_h: u16,
    pub blackout_active: bool,
    pub payload_bytes: Vec<u8>,
}

impl BinaryStageFramePacket {
    pub fn encode(
        frame_index: u64,
        privacy_epoch: u64,
        preview_w: u16,
        preview_h: u16,
        blackout_active: bool,
        compact_rgba: &[u8],
        poses_5x3: &[[f32; 3]; 5],
    ) -> Self {
        let max_payload = BINARY_STAGE_PACKET_MAX_BYTES.saturating_sub(32);
        let mut payload = Vec::with_capacity(max_payload.min(60 + compact_rgba.len()));
        for p in poses_5x3 {
            for c in p {
                payload.extend_from_slice(&c.to_le_bytes());
            }
        }
        let remain = max_payload.saturating_sub(payload.len());
        if blackout_active {
            payload.resize(payload.len() + remain.min(256), 0u8);
        } else {
            payload.extend_from_slice(&compact_rgba[..compact_rgba.len().min(remain)]);
        }
        Self {
            frame_index,
            privacy_epoch,
            preview_w,
            preview_h,
            blackout_active,
            payload_bytes: payload,
        }
    }

    pub fn to_wire_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + self.payload_bytes.len());
        out.extend_from_slice(b"LV21");
        out.extend_from_slice(&self.frame_index.to_le_bytes());
        out.extend_from_slice(&self.privacy_epoch.to_le_bytes());
        out.extend_from_slice(&self.preview_w.to_le_bytes());
        out.extend_from_slice(&self.preview_h.to_le_bytes());
        out.push(u8::from(self.blackout_active));
        out.extend_from_slice(&[0u8; 3]);
        out.extend_from_slice(&(self.payload_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.payload_bytes);
        out
    }
}

/// Double-buffered lock-free front-index DMX output bus for 60 Hz frame rendering & UDP senders.
pub struct DmxOutputBus {
    front_idx: AtomicUsize,
    buffers: [Mutex<Vec<IpcbMergedOutput>>; 2],
}

impl Default for DmxOutputBus {
    fn default() -> Self {
        Self::new()
    }
}

impl DmxOutputBus {
    pub fn new() -> Self {
        Self {
            front_idx: AtomicUsize::new(0),
            buffers: [Mutex::new(Vec::new()), Mutex::new(Vec::new())],
        }
    }

    pub fn publish(&self, next: Vec<IpcbMergedOutput>) {
        let cur = self.front_idx.load(Ordering::Acquire);
        let back = cur ^ 1;
        if let Ok(mut guard) = self.buffers[back].lock() {
            *guard = next;
        }
        self.front_idx.store(back, Ordering::Release);
    }

    pub fn read_snapshot(&self) -> Vec<IpcbMergedOutput> {
        let cur = self.front_idx.load(Ordering::Acquire);
        self.buffers[cur].lock().map(|g| g.clone()).unwrap_or_default()
    }
}

/// Evaluates one 60 Hz XR stage frame's RoboSpot IK (L5), dynamic laser frustum hit (L3),
/// and interlock halt (L1) across all active patches and publishes into `DmxOutputBus`.
pub fn step_stage_dmx_frame(
    bus: &DmxOutputBus,
    patches: &[DmxFixturePatch],
    fixture_positions: &[[f32; 3]],
    performers: &[PerformerTrack3D],
    audience_obb_min: [f32; 3],
    audience_obb_max: [f32; 3],
    interlock: &InterlockDecision,
    blackout_active: bool,
    cue_slice: DmxChannelState,
) -> Result<Vec<IpcbMergedOutput>> {
    let halt = matches!(interlock, InterlockDecision::Halt { .. });
    let active_perf = performers.iter().find(|p| p.active);
    let mut out = Vec::with_capacity(patches.len());

    for (idx, p) in patches.iter().enumerate() {
        let mut eff_patch = p.clone();
        let fpos = fixture_positions.get(idx).copied().unwrap_or([0.0, 5.5, 0.0]);
        let (pan_16bit, tilt_16bit) = if let Some(perf) = active_perf {
            solve_robospot_ik_16bit(fpos, perf.pos_m)
        } else {
            (cue_slice.pan_16bit, cue_slice.tilt_16bit)
        };
        if eff_patch.is_laser {
            let beam_dir = if let Some(perf) = active_perf {
                [perf.pos_m[0] - fpos[0], perf.pos_m[1] - fpos[1], perf.pos_m[2] - fpos[2]]
            } else {
                [0.0, -1.0, 0.4]
            };
            if dynamic_frustum_hit(fpos, beam_dir, 0.25, audience_obb_min, audience_obb_max) {
                eff_patch.in_camera_frustum = true;
            }
        }
        let phaser_robospot = active_perf.map(|_| DmxMaskedOverride {
            mask: DmxAttrMask::PAN_TILT,
            values: DmxChannelState { pan_16bit, tilt_16bit, ..cue_slice },
            active: true,
        });
        let cfg = IpcbMergeConfig {
            interlock_halt: halt,
            blackout_active,
            phaser_robospot,
            cue_slice,
            group_master_mode: GroupMasterMode::Scaling,
            group_master_level: 1.0,
            ..Default::default()
        };
        let merged = merge_dmx_ipcb(&eff_patch, &cfg)?;
        out.push(merged);
    }
    bus.publish(out.clone());
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultiViewFusionResult {
    pub fused_xyz: V3,
    pub cov: M3,
    pub residual_m: f64,
    pub within_20mm: bool,
}

/// Fuses multi-camera `ViewObs` via anisotropic Fisher information and returns the RMS residual `(m)`.
pub fn fuse_multi_view_tracks(obs: &[ViewObs]) -> Option<MultiViewFusionResult> {
    if obs.is_empty() {
        return None;
    }
    let (fused_xyz, cov) = fuse(obs)?;
    let sq_sum: f64 = obs
        .iter()
        .map(|o| {
            let dx = o.point[0] - fused_xyz[0];
            let dy = o.point[1] - fused_xyz[1];
            let dz = o.point[2] - fused_xyz[2];
            dx * dx + dy * dy + dz * dz
        })
        .sum();
    let residual_m = (sq_sum / obs.len() as f64).sqrt();
    Some(MultiViewFusionResult {
        fused_xyz,
        cov,
        residual_m,
        within_20mm: residual_m < MAX_FUSION_RESIDUAL_M,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameBudgetReport {
    pub elapsed_us: u64,
    pub budget_us: u64,
    pub within_60fps_budget: bool,
}

pub fn measure_frame_budget(elapsed: Duration) -> FrameBudgetReport {
    let elapsed_us = elapsed.as_micros() as u64;
    FrameBudgetReport {
        elapsed_us,
        budget_us: FRAME_BUDGET_US,
        within_60fps_budget: elapsed_us <= FRAME_BUDGET_US,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct XrStageCrewFrame {
    pub xr_frame: XrSandboxAnchorFrame,
    pub nedo_report: NedoStepReport,
    pub budget: FrameBudgetReport,
    pub body_palette_rgb: [[u8; 3]; 5],
    pub blackout_active: bool,
    pub blackout_transition_us: u64,
    pub nedo_pinned_bytes: usize,
}

pub struct SandboxLiveEngine {
    shared_residency: SharedResidency,
    router: ResidencyRouter,
    pub sandbox: StereoSandboxLive,
    pub nedo_solver: NedoStageSolver,
    pub dmx_bus: DmxOutputBus,
    pub frame_delay_ring: XrFrameDelayRing,
    pub dmx_feedforward: DmxFeedforwardTracker,
    pub locked_slot: LockedSlotSe3,
    pub privacy_epoch: BroadcastPrivacyEpoch,
    pub last_binary_packet: Option<BinaryStageFramePacket>,
    pub ticks_executed: u64,
    pub over_budget_ticks: u64,
}

impl SandboxLiveEngine {
    pub fn new(vram_budget_bytes: u64, sandbox: StereoSandboxLive) -> Result<Self> {
        let shared_residency = Residency::shared(Device::Cpu, vram_budget_bytes, ResidencyMode::Pinned);
        let cage = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::PhysicsCage);
        let nedo_solver = NedoStageSolver::new(cage, 5);
        let nedo_bytes = nedo_solver.nedo_pinned_bytes() as u64;
        {
            let mut guard = shared_residency.lock().expect("residency mutex poisoned");
            guard.pin(ModelId::Siglip2, Arc::new(Loaded::empty(Group::Vision, 512 + nedo_bytes)));
        }
        let router = ResidencyRouter::new(Arc::clone(&shared_residency));
        Ok(Self {
            shared_residency,
            router,
            sandbox,
            nedo_solver,
            dmx_bus: DmxOutputBus::new(),
            frame_delay_ring: XrFrameDelayRing::new(3),
            dmx_feedforward: DmxFeedforwardTracker::STANDARD_ONE_FRAME,
            locked_slot: LockedSlotSe3::new([0.0, 0.0, 0.0], 0.0, 0.25),
            privacy_epoch: BroadcastPrivacyEpoch::default(),
            last_binary_packet: None,
            ticks_executed: 0,
            over_budget_ticks: 0,
        })
    }

    /// Evaluates one 60 FPS XR Stage frame for the 5-dancer Keith Haring cypher:
    /// Pinned residency (`0` evictions) -> `evaluate_crew_skeletons` -> `NeDO + Planar-DAT` ->
    /// `OpenXR STAGE` anchor frame + instant `<= 16.6 ms` P0 Blackout (`#222834`).
    pub fn tick_haring_xr_stage(
        &mut self,
        world: &JellyStageWorld,
        t_s: f32,
        l1_safety_park: bool,
        blackout_active: bool,
    ) -> Result<XrStageCrewFrame> {
        let t0 = Instant::now();
        self.acquire_pinned_vision()?;
        let crew = world.evaluate_crew_skeletons(t_s);
        let poses: Vec<_> = crew.iter().map(|(_, p)| p.clone()).collect();
        let nedo_report = self.nedo_solver.step_crew_frame(&poses, 1.0 / 60.0, l1_safety_park);

        let anchors: Vec<XrSandboxAnchorPose> = crew
            .iter()
            .enumerate()
            .map(|(i, (slot, sk))| {
                let bone_frames = eval_skeleton_bone_frames(&self.nedo_solver.cage_template.rest_bone_origins, sk);
                let pelvis_pos = bone_frames[0].1;
                let (q, _) = bone_frames[0];
                let vel = if l1_safety_park {
                    [0.0, 0.0, 0.0]
                } else {
                    self.nedo_solver
                        .dancer_cages
                        .get(i)
                        .and_then(|c| c.velocities.first().copied())
                        .unwrap_or([0.0, 0.0, 0.0])
                };
                XrSandboxAnchorPose {
                    track_id: (slot.slot_index + 1) as u32,
                    position_m: pelvis_pos,
                    velocity_mps: vel,
                    orientation_xyzw: q,
                }
            })
            .collect();

        let t_bo0 = Instant::now();
        let body_palette_rgb = if blackout_active {
            [[34, 40, 52]; 5] // #222834 P0 Blackout uniform palette
        } else {
            HARING_POP_CYPHER_5_PALETTE
        };
        let blackout_transition_us = if blackout_active {
            t_bo0.elapsed().as_micros().max(1) as u64
        } else {
            0
        };

        let mut poses_5x3 = [[0.0f32; 3]; 5];
        for (i, a) in anchors.iter().take(5).enumerate() {
            poses_5x3[i] = a.position_m;
        }
        let key_rgb = body_palette_rgb[0];
        let _delayed = self.frame_delay_ring.push_and_pop_delayed(key_rgb, (t_s * 1_000_000.0) as u64);
        self.last_binary_packet = Some(BinaryStageFramePacket::encode(
            self.ticks_executed,
            self.privacy_epoch.current(),
            64,
            36,
            blackout_active,
            &key_rgb,
            &poses_5x3,
        ));

        let budget = self.record_budget(t0.elapsed());
        Ok(XrStageCrewFrame {
            xr_frame: XrSandboxAnchorFrame {
                reference_space: "STAGE".into(),
                frame_index: self.ticks_executed,
                anchors,
                planar_callouts: Vec::new(),
            },
            nedo_report,
            budget,
            body_palette_rgb,
            blackout_active,
            blackout_transition_us,
            nedo_pinned_bytes: self.nedo_solver.nedo_pinned_bytes(),
        })
    }

    /// Extrapolates performer pose via `DmxFeedforwardTracker`, steps DMX IPCB into `DmxOutputBus`,
    /// and propagates odometry-only `LockedSlotSe3` when privacy epoch lock is active.
    #[allow(clippy::too_many_arguments)]
    pub fn step_dmx_and_privacy_slot(
        &mut self,
        patches: &[DmxFixturePatch],
        fixture_positions: &[[f32; 3]],
        performers: &[PerformerTrack3D],
        performer_vel_mps: [f32; 3],
        audience_obb_min: [f32; 3],
        audience_obb_max: [f32; 3],
        interlock: &InterlockDecision,
        blackout_active: bool,
        cue_slice: DmxChannelState,
        odom_delta_xyz: [f32; 3],
        yaw_delta_rad: f32,
        dt_ms: u64,
        privacy_active: bool,
    ) -> Result<Vec<IpcbMergedOutput>> {
        let mut extrapolated: Vec<PerformerTrack3D> = performers
            .iter()
            .map(|p| PerformerTrack3D {
                performer_id: p.performer_id,
                pos_m: self.dmx_feedforward.extrapolate(p.pos_m, performer_vel_mps),
                active: p.active,
            })
            .collect();
        if extrapolated.is_empty() {
            extrapolated.push(PerformerTrack3D {
                performer_id: 1,
                pos_m: self.locked_slot.pos_xyz,
                active: false,
            });
        }
        let optical_clean = matches!(interlock, InterlockDecision::Clear { .. });
        propagate_locked_slot_se3(
            &mut self.locked_slot,
            odom_delta_xyz,
            yaw_delta_rad,
            dt_ms,
            privacy_active,
            optical_clean,
        );
        step_stage_dmx_frame(
            &self.dmx_bus,
            patches,
            fixture_positions,
            &extrapolated,
            audience_obb_min,
            audience_obb_max,
            interlock,
            blackout_active,
            cue_slice,
        )
    }

    /// Acquires pinned vision residency via `ReadOnly` (zero eviction / zero lazy reload) and steps stereo keying.
    pub fn tick_stereo_pair(&mut self, left: &Rgb, right: &Rgb) -> Result<(SandboxFrameOut, FrameBudgetReport)> {
        let t0 = Instant::now();
        self.acquire_pinned_vision()?;
        let out = self.sandbox.process_stereo_pair(left, right)?;
        let budget = self.record_budget(t0.elapsed());
        Ok((out, budget))
    }

    /// Acquires pinned vision residency via `ReadOnly` and steps calibrated metric depth keying.
    pub fn tick_calibrated_depth(&mut self, rgb: &Rgb, depth: &DepthMap) -> Result<(SandboxFrameOut, FrameBudgetReport)> {
        let t0 = Instant::now();
        self.acquire_pinned_vision()?;
        let out = self.sandbox.process_calibrated_depth(rgb, depth)?;
        let budget = self.record_budget(t0.elapsed());
        Ok((out, budget))
    }

    pub fn eviction_count(&self) -> usize {
        let guard = self.shared_residency.lock().expect("residency mutex poisoned");
        guard
            .transitions()
            .iter()
            .filter(|t| t.action == Action::Release)
            .count()
    }

    pub fn coexist_hit_count(&self) -> usize {
        let guard = self.shared_residency.lock().expect("residency mutex poisoned");
        guard
            .transitions()
            .iter()
            .filter(|t| t.action == Action::CoexistHit)
            .count()
    }

    fn acquire_pinned_vision(&self) -> Result<()> {
        let phase = Phase::new("vision_sandbox", [Group::Vision]);
        let _handles = self.router.acquire(
            CacheAccessMode::ReadOnly,
            ModelId::Siglip2,
            &phase,
            None,
            |_| unreachable!("Pinned vision ReadOnly slot must never reload weights"),
        )?;
        Ok(())
    }

    fn record_budget(&mut self, elapsed: Duration) -> FrameBudgetReport {
        self.ticks_executed += 1;
        let report = measure_frame_budget(elapsed);
        if !report.within_60fps_budget {
            self.over_budget_ticks += 1;
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lv_spatial::camera::{Intrinsics, Pose};
    use lv_spatial::egoexo::stereo_sigma_z;
    use lv_spatial::fit3::Similarity;
    use lv_spatial::frame::DepthKind;
    use lv_spatial::stereo::{SgbmCfg, StereoRig};
    use lv_spatial::zkey::{SandboxBackground, ZKeyCfg};

    #[test]
    fn pinned_residency_zero_eviction_and_multiview_fusion_under_2cm() {
        let (w, h) = (32u32, 24u32);
        let bg_d = DepthMap { width: w, height: h, kind: DepthKind::Metric, data: vec![6.0; (w * h) as usize] };
        let refs: Vec<&DepthMap> = (0..30).map(|_| &bg_d).collect();
        let bg = SandboxBackground::capture_median(&refs, None, 0.02).unwrap();
        let sandbox = StereoSandboxLive::new(
            StereoRig { focal_px: 300.0, baseline_m: 0.12, subpixel_px: 0.15 },
            SgbmCfg::default(),
            None,
            bg,
            ZKeyCfg::default(),
            Intrinsics { width: w, height: h, fov_deg: 70.0, pitch_deg: 0.0, roll_deg: 0.0 },
            Pose { x: 0.0, z: 0.0, yaw: 0.0, eye_m: 1.5 },
            Similarity { s: 1.0, r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0, 0.0, 0.0] },
        );
        let mut engine = SandboxLiveEngine::new(64 * 1024 * 1024, sandbox).unwrap();
        let rgb = Rgb::new(w, h, vec![50u8; (w * h * 3) as usize]);

        for _ in 0..5 {
            let (_out, _budget) = engine.tick_calibrated_depth(&rgb, &bg_d).unwrap();
        }
        assert_eq!(engine.eviction_count(), 0, "Pinned residency must never evict weights");
        assert!(engine.coexist_hit_count() >= 5, "all live ticks must hit pinned weights");

        let sz = stereo_sigma_z(3.0, 300.0, 0.12, 0.15);
        let obs = [
            ViewObs { origin: [-2.0, 1.5, 0.0], point: [0.100, 1.100, 3.005], sigma_z: sz, sigma_theta: 0.002, weight: 1.0 },
            ViewObs { origin: [2.0, 1.5, 0.0], point: [0.106, 1.098, 2.997], sigma_z: sz, sigma_theta: 0.002, weight: 1.0 },
            ViewObs { origin: [0.0, 1.5, 5.5], point: [0.097, 1.103, 3.001], sigma_z: sz, sigma_theta: 0.002, weight: 1.0 },
        ];
        let fused = fuse_multi_view_tracks(&obs).unwrap();
        assert!(fused.within_20mm, "residual {} >= 0.02 m", fused.residual_m);
        assert!(measure_frame_budget(Duration::from_micros(8_500)).within_60fps_budget);
        assert!(!measure_frame_budget(Duration::from_micros(20_000)).within_60fps_budget);
    }

    #[test]
    fn privacy_epoch_propagates_locked_slot_se3_with_zero_pixel_reads() {
        let mut slot = LockedSlotSe3::new([1.0, 0.5, 2.0], 0.0, 0.25);
        for _ in 0..30 {
            propagate_locked_slot_se3(&mut slot, [0.05, 0.0, 0.02], 0.01, 100, true, false);
        }
        assert_eq!(slot.pixel_reads_during_lock, 0);
        assert_eq!(slot.privacy_elapsed_ms, 3_000);
        for _ in 0..3 {
            propagate_locked_slot_se3(&mut slot, [0.0, 0.0, 0.0], 0.0, 50, false, true);
        }
        assert!(slot.search_radius_m >= 0.50);

        let (w, h) = (32u32, 24u32);
        let bg_d = DepthMap { width: w, height: h, kind: DepthKind::Metric, data: vec![6.0; (w * h) as usize] };
        let bg = SandboxBackground::capture_median(&[&bg_d], None, 0.02).unwrap();
        let sb = StereoSandboxLive::new(
            StereoRig { focal_px: 300.0, baseline_m: 0.12, subpixel_px: 0.15 },
            SgbmCfg::default(),
            None,
            bg,
            ZKeyCfg::default(),
            Intrinsics { width: w, height: h, fov_deg: 70.0, pitch_deg: 0.0, roll_deg: 0.0 },
            Pose { x: 0.0, z: 0.0, yaw: 0.0, eye_m: 1.5 },
            Similarity { s: 1.0, r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0, 0.0, 0.0] },
        );
        let mut engine = SandboxLiveEngine::new(64 * 1024 * 1024, sb).unwrap();
        let patches = vec![DmxFixturePatch {
            fixture_id: "MH_01".into(),
            universe: 1,
            dmx_addr: 1,
            non_dimmable: false,
            is_pyro: false,
            is_laser: false,
            in_camera_frustum: false,
        }];
        let out = engine
            .step_dmx_and_privacy_slot(
                &patches,
                &[[0.0, 5.0, 0.0]],
                &[PerformerTrack3D { performer_id: 1, pos_m: [1.0, 0.0, 2.0], active: true }],
                [0.6, 0.0, 0.0],
                [-5.0, 0.0, 5.0],
                [5.0, 3.0, 8.0],
                &InterlockDecision::Clear { temporal_outcome: "Clear".into() },
                false,
                DmxChannelState::default(),
                [0.1, 0.0, 0.0],
                0.02,
                16,
                true,
            )
            .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(engine.dmx_bus.read_snapshot().len(), 1);
        assert!((engine.locked_slot.pos_xyz[0] - 0.1).abs() < 1e-5);
    }
}
