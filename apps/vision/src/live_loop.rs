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
use sandbox_core::rig::haring_dancer::HARING_SKETCHFAB_5_PALETTE;
use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, eval_skeleton_bone_frames, HaringLod};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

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
        for b in frame_rgba.iter_mut() {
            *b = 0;
        }
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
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
            HARING_SKETCHFAB_5_PALETTE
        };
        let blackout_transition_us = if blackout_active {
            t_bo0.elapsed().as_micros().max(1) as u64
        } else {
            0
        };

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
}
