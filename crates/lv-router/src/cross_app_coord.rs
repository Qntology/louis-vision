//! Tier 1 Pure-Sync Cross-App Coordinator (`CX-01..CX-08`):
//! - Single `( ✦ )` desktop anchor arbitration (`DESKTOP_ANCHOR_LOCK`) & 45 s Speculative reclamation,
//! - Deep-link builders (`vision://stage/...`, `louis://doc/...`),
//! - `StagePinnedLock` GPU <= 32.0 MB lease handoff & `DiskQueueOnly` queuing,
//! - Global `privacy_epoch` dual-buffer `zeroize` (plus caller-owned frame rings) & 3,000 ms + 3 clean ticks reprime gate,
//! - 4 mobile WebRTC skins isolation (`CounterKiosk` jail, RFC1918 LAN check rejecting WAN),
//! - IME-safe ESC stack & `F12` Blackout kill-switch preemption.

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::vault::{DeviceRole, VaultError};

pub const DESKTOP_ANCHOR_LOCK: &str = "louis.desktop.anchor.v1";
pub const SPECULATIVE_TTL_MS: u64 = 45_000;
pub const STAGE_PINNED_LOUIS_CAP_MB: f32 = 32.0;
pub const REPRIME_CLEAN_HOLD_MS: u64 = 3_000;
pub const REPRIME_REQUIRED_TICKS: u32 = 3;
pub const RX6600_VRAM_MIB: u32 = 8_192;
pub const VISION_TOWER_IDLE_MB: f32 = 1_438.0;
pub const LOUIS_BASE2B_MB: f32 = 1_150.0;
pub const RX6600_PREVIEW_YIELD_FREE_MIB: u32 = 5_826;
pub const RX6600_MASTER_YIELD_FREE_MIB: u32 = 6_976;

/// 2-stage temporary VRAM yield inside `CoexistSim` for 8 GB RX 6600 discrete GPUs:
/// - `PreviewSub`: unloads idle Vision tower (`1,438 MB`) while keeping Louis `Base2B` (`1,150 MB`) -> `5,826 MiB` free for Sub 4-Step preview
/// - `MasterMain`: also temporarily yields Louis `Base2B` -> `6,976 MiB` free for 81f VAE temporal tiling
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoBakeYield {
    #[default]
    None,
    PreviewSub,
    MasterMain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileSkinKind {
    CounterKiosk,
    WirelessCameraRig,
    StageCueRemote,
    PersonalPhone,
}

impl MobileSkinKind {
    pub const ALL: [Self; 4] = [
        Self::CounterKiosk,
        Self::WirelessCameraRig,
        Self::StageCueRemote,
        Self::PersonalPhone,
    ];

    pub fn from_role(role: DeviceRole) -> Self {
        match role {
            DeviceRole::CounterKiosk => Self::CounterKiosk,
            DeviceRole::PersonalPhone => Self::PersonalPhone,
        }
    }

    pub fn from_pairing_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "counter_kiosk" | "kiosk" => Some(Self::CounterKiosk),
            "wireless_camera_rig" | "camera_rig" | "cam_rig" => Some(Self::WirelessCameraRig),
            "stage_cue_remote" | "cue_remote" => Some(Self::StageCueRemote),
            "personal_phone" | "phone" => Some(Self::PersonalPhone),
            _ => None,
        }
    }

    /// Strict RBAC matrix for XR Stage remote actions per mobile device kind.
    /// `CounterKiosk` is denied all stage actions; `ArmPyro` is NEVER permitted remotely.
    pub fn allows_stage_action(self, action: StageRemoteAction) -> bool {
        match (self, action) {
            (Self::CounterKiosk, _) => false,
            (_, StageRemoteAction::ArmPyro) => false,
            (Self::PersonalPhone, StageRemoteAction::ReadStatus) => true,
            (Self::PersonalPhone, _) => false,
            (Self::WirelessCameraRig, StageRemoteAction::ReadStatus) => true,
            (Self::WirelessCameraRig, _) => false,
            (
                Self::StageCueRemote,
                StageRemoteAction::ReadStatus
                | StageRemoteAction::TriggerCueGo
                | StageRemoteAction::TriggerBlackout
                | StageRemoteAction::EditDmxProgrammer,
            ) => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageRemoteAction {
    ReadStatus,
    TriggerCueGo,
    TriggerBlackout,
    EditDmxProgrammer,
    ArmPyro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuLeaseState {
    LouisExclusive,
    CoexistSim,
    StagePinnedLock { louis_cap_mb_x10: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NmsExecutionTarget {
    GpuResident,
    HostMmapSimd,
}

/// Resolves whether NLP-NMS runs GPU-resident or drops to host mmap SIMD under `StagePinnedLock`.
pub fn nms_target_for_lease(lease: GpuLeaseState) -> NmsExecutionTarget {
    match lease {
        GpuLeaseState::StagePinnedLock { .. } => NmsExecutionTarget::HostMmapSimd,
        GpuLeaseState::LouisExclusive | GpuLeaseState::CoexistSim => NmsExecutionTarget::GpuResident,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppSurfaceFocus {
    LouisDesktop,
    LouisDocsStudio,
    VisionSimSandbox,
    VisionXrStageLive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossAppPrivacySync {
    pub privacy_epoch: u64,
    pub locked: bool,
    pub last_hit_ms: u64,
    pub clean_since_ms: Option<u64>,
    pub consecutive_clean_ticks: u32,
}

impl Default for CrossAppPrivacySync {
    fn default() -> Self {
        Self {
            privacy_epoch: 0,
            locked: false,
            last_hit_ms: 0,
            clean_since_ms: None,
            consecutive_clean_ticks: 0,
        }
    }
}

impl CrossAppPrivacySync {
    /// Immediately increments `privacy_epoch`, enters lockdown, and zeroes both Louis 2D RGB
    /// and Vision 3D tactical display quad buffers.
    pub fn trigger_lockdown_and_zeroize(
        &mut self,
        now_ms: u64,
        louis_2d_rgb: &mut [u8],
        vision_3d_quad_rgb: &mut [u8],
    ) -> u64 {
        self.privacy_epoch = self.privacy_epoch.saturating_add(1);
        self.locked = true;
        self.last_hit_ms = now_ms;
        self.clean_since_ms = None;
        self.consecutive_clean_ticks = 0;
        louis_2d_rgb.zeroize();
        vision_3d_quad_rgb.zeroize();
        self.privacy_epoch
    }

    /// Same lockdown, plus every caller-owned frame ring (e.g. the last-5 s vision/depth snapshot rings) is zeroized in the same synchronous call. No lock, no thread, no physical-plane argument.
    pub fn trigger_lockdown_and_zeroize_rings(
        &mut self,
        now_ms: u64,
        louis_2d_rgb: &mut [u8],
        vision_3d_quad_rgb: &mut [u8],
        rings: &mut [&mut dyn Zeroize],
    ) -> u64 {
        let epoch = self.trigger_lockdown_and_zeroize(now_ms, louis_2d_rgb, vision_3d_quad_rgb);
        for r in rings.iter_mut() {
            r.zeroize();
        }
        epoch
    }

    /// Requires BOTH `>= 3,000 ms` elapsed clean AND `>= 3` consecutive clean ticks to re-arm capture.
    pub fn observe_clean_tick(&mut self, now_ms: u64) -> bool {
        if !self.locked {
            return true;
        }
        let start = *self.clean_since_ms.get_or_insert(now_ms);
        self.consecutive_clean_ticks = self.consecutive_clean_ticks.saturating_add(1);
        if now_ms.saturating_sub(start) >= REPRIME_CLEAN_HOLD_MS
            && self.consecutive_clean_ticks >= REPRIME_REQUIRED_TICKS
        {
            self.locked = false;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscLayerKind {
    PopupMenu,
    ImeComposing,
    ChatDrawer,
    StageBlackoutF12,
}

/// Four-state GPU residency lease machine spanning CoexistSim authoring, synchronous VRAM drain,
/// zero-residual `StagePinnedLock` playback, and privacy kill-switch zeroization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidecarLeasePhase {
    CoexistSimReady,
    EvictingToStage,
    StagePinnedLock,
    PrivacyZeroized,
}

/// Accounting snapshot of the external Python 2-Tier video sidecar & RGBAD streaming ring.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SidecarVramReport {
    pub phase: SidecarLeasePhase,
    pub sidecar_vram_mb: f32,
    pub louis_resident_mb: f32,
    pub ring_pinned_mb: f32,
    pub disk_queue_only: bool,
    pub commercial_license_clean: bool,
    pub pickle_count: u32,
    pub privacy_epoch: u64,
}

impl Default for SidecarVramReport {
    fn default() -> Self {
        Self {
            phase: SidecarLeasePhase::CoexistSimReady,
            sidecar_vram_mb: 0.0,
            louis_resident_mb: 0.0,
            ring_pinned_mb: 0.0,
            disk_queue_only: false,
            commercial_license_clean: true,
            pickle_count: 0,
            privacy_epoch: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossAppCoordinator {
    pub anchor_lock_id: String,
    pub active_star_owner: AppSurfaceFocus,
    pub star_widget_count: usize,
    pub chat_seq: u64,
    pub speculative_idle_ms: u64,
    pub louis_resident_vram_mb: f32,
    pub louis_disk_queue_only: bool,
    pub gpu_lease: GpuLeaseState,
    pub privacy: CrossAppPrivacySync,
    pub ime_composing: bool,
    pub blackout_active: bool,
    #[serde(default)]
    pub sidecar: SidecarVramReport,
    #[serde(default)]
    pub video_bake_yield: VideoBakeYield,
    #[serde(default = "default_rx6600_vram_mib")]
    pub gpu_total_vram_mib: u32,
    #[serde(default = "default_true")]
    pub vision_tower_loaded: bool,
}

fn default_rx6600_vram_mib() -> u32 {
    RX6600_VRAM_MIB
}

fn default_true() -> bool {
    true
}

impl Default for CrossAppCoordinator {
    fn default() -> Self {
        Self {
            anchor_lock_id: DESKTOP_ANCHOR_LOCK.into(),
            active_star_owner: AppSurfaceFocus::LouisDesktop,
            star_widget_count: 1,
            chat_seq: 0,
            speculative_idle_ms: 0,
            louis_resident_vram_mb: 1_200.0,
            louis_disk_queue_only: false,
            gpu_lease: GpuLeaseState::LouisExclusive,
            privacy: CrossAppPrivacySync::default(),
            ime_composing: false,
            blackout_active: false,
            sidecar: SidecarVramReport::default(),
            video_bake_yield: VideoBakeYield::None,
            gpu_total_vram_mib: RX6600_VRAM_MIB,
            vision_tower_loaded: true,
        }
    }
}

impl CrossAppCoordinator {
    /// Hands `( ✦ )` ownership cleanly across apps while preserving `star_widget_count == 1` and `chat_seq`.
    pub fn handoff_star_widget(&mut self, next_owner: AppSurfaceFocus) -> usize {
        self.active_star_owner = next_owner;
        self.star_widget_count = 1;
        self.speculative_idle_ms = 0;
        self.star_widget_count
    }

    /// Reclaims speculative headless process after `>= 45_000 ms` idle, pinning Louis VRAM `<= 32.0 MB`.
    pub fn tick_speculative_reclaim(&mut self, idle_ms: u64) -> bool {
        self.speculative_idle_ms = idle_ms;
        if idle_ms >= SPECULATIVE_TTL_MS {
            self.louis_resident_vram_mb = self.louis_resident_vram_mb.min(STAGE_PINNED_LOUIS_CAP_MB);
            true
        } else {
            false
        }
    }

    /// Transitions to `CoexistSim` when coexisting with a 3D simulation or desktop game.
    pub fn enter_coexist_sim(&mut self) {
        self.gpu_lease = GpuLeaseState::CoexistSim;
        self.louis_disk_queue_only = false;
    }

    /// Transitions to `StagePinnedLock`: drops Louis VRAM `<= 32.0 MB` and enables `DiskQueueOnly`.
    pub fn acquire_stage_pinned_lock(&mut self) {
        self.gpu_lease = GpuLeaseState::StagePinnedLock {
            louis_cap_mb_x10: 320,
        };
        self.louis_resident_vram_mb = STAGE_PINNED_LOUIS_CAP_MB;
        self.louis_disk_queue_only = true;
        self.active_star_owner = AppSurfaceFocus::VisionXrStageLive;
        self.star_widget_count = 1;
    }

    /// Releases `StagePinnedLock` back to Louis after XR Stage finishes with zero lost queued tasks.
    pub fn release_stage_pinned_lock(&mut self) {
        self.gpu_lease = GpuLeaseState::LouisExclusive;
        self.louis_disk_queue_only = false;
        self.video_bake_yield = VideoBakeYield::None;
    }

    /// 2-stage sub-lease inside `CoexistSim` for 8 GB discrete GPUs (e.g., RX 6600).
    /// Returns estimated free VRAM in MiB for the video worker (`0` if `StagePinnedLock` rejects yield).
    pub fn set_video_bake_yield(&mut self, yield_stage: VideoBakeYield) -> u32 {
        if matches!(self.gpu_lease, GpuLeaseState::StagePinnedLock { .. }) {
            self.video_bake_yield = VideoBakeYield::None;
            return 0;
        }
        if self.gpu_lease == GpuLeaseState::LouisExclusive && yield_stage != VideoBakeYield::None {
            self.enter_coexist_sim();
        }
        self.video_bake_yield = yield_stage;
        let is_8gb = self.gpu_total_vram_mib <= RX6600_VRAM_MIB;
        match yield_stage {
            VideoBakeYield::None => {
                self.vision_tower_loaded = true;
                self.louis_resident_vram_mb = LOUIS_BASE2B_MB;
                self.louis_disk_queue_only = false;
                if is_8gb {
                    RX6600_PREVIEW_YIELD_FREE_MIB.saturating_sub(VISION_TOWER_IDLE_MB as u32)
                } else {
                    16_384
                }
            }
            VideoBakeYield::PreviewSub => {
                self.vision_tower_loaded = false;
                self.louis_resident_vram_mb = LOUIS_BASE2B_MB;
                self.louis_disk_queue_only = false;
                if is_8gb {
                    RX6600_PREVIEW_YIELD_FREE_MIB
                } else {
                    18_432
                }
            }
            VideoBakeYield::MasterMain => {
                self.vision_tower_loaded = false;
                self.louis_resident_vram_mb = 0.0;
                self.louis_disk_queue_only = true;
                if is_8gb {
                    RX6600_MASTER_YIELD_FREE_MIB
                } else {
                    20_480
                }
            }
        }
    }

    /// Suppresses 45s speculative warmup during `StagePinnedLock` or active `VideoBakeYield`.
    pub fn allow_speculative_warmup(&self) -> bool {
        !matches!(self.gpu_lease, GpuLeaseState::StagePinnedLock { .. })
            && self.video_bake_yield == VideoBakeYield::None
    }

    pub fn nms_target(&self) -> NmsExecutionTarget {
        nms_target_for_lease(self.gpu_lease)
    }

    /// Handles `ESC` (canceled while `ime_composing == true`) vs `F12` Blackout kill-switch (always preempts).
    pub fn handle_key_event(&mut self, is_f12: bool) -> bool {
        if is_f12 {
            self.blackout_active = true;
            return true;
        }
        if self.ime_composing {
            return false; // Do not close drawer or clear Korean/CJK/Japanese IME composition
        }
        true
    }

    /// Enters `EvictingToStage` before entering 60 fps `StagePinnedLock` while sidecar drains CUDA weights.
    pub fn begin_sidecar_eviction(&mut self, current_sidecar_vram_mb: f32) -> &SidecarVramReport {
        self.sidecar.phase = SidecarLeasePhase::EvictingToStage;
        self.sidecar.sidecar_vram_mb = current_sidecar_vram_mb.max(0.0);
        &self.sidecar
    }

    /// Completes `StagePinnedLock` only when external GPU sum (`sidecar_vram_mb + louis_resident_mb <= 32.0 MB`)
    /// and sidecar allocated VRAM has drained to `0.0 MB`. Enforces `DiskQueueOnly`.
    pub fn complete_stage_pinned_lock_with_sidecar(
        &mut self,
        sidecar_vram_mb: f32,
        louis_resident_mb: f32,
        ring_pinned_mb: f32,
    ) -> Result<&SidecarVramReport, VaultError> {
        let total_ext = sidecar_vram_mb.max(0.0) + louis_resident_mb.max(0.0);
        if sidecar_vram_mb > 0.0 || total_ext > STAGE_PINNED_LOUIS_CAP_MB {
            self.sidecar.phase = SidecarLeasePhase::EvictingToStage;
            self.sidecar.sidecar_vram_mb = sidecar_vram_mb.max(0.0);
            self.sidecar.louis_resident_mb = louis_resident_mb.max(0.0);
            return Err(VaultError::CryptoFailed);
        }
        self.acquire_stage_pinned_lock();
        self.louis_resident_vram_mb = louis_resident_mb.max(0.0);
        self.sidecar.phase = SidecarLeasePhase::StagePinnedLock;
        self.sidecar.sidecar_vram_mb = 0.0;
        self.sidecar.louis_resident_mb = louis_resident_mb.max(0.0);
        self.sidecar.ring_pinned_mb = ring_pinned_mb.max(0.0);
        self.sidecar.disk_queue_only = true;
        Ok(&self.sidecar)
    }

    /// Broadcasts `privacy_epoch` across router + video sidecar and zeros latent buffers.
    pub fn broadcast_privacy_epoch_to_sidecar<Z: Zeroize>(
        &mut self,
        now_ms: u64,
        buf2d: &mut Vec<u8>,
        buf3d: &mut Vec<u8>,
        sidecar_latent_buf: &mut Z,
    ) -> u64 {
        let ep = self.privacy.trigger_lockdown_and_zeroize_rings(
            now_ms,
            buf2d,
            buf3d,
            &mut [sidecar_latent_buf],
        );
        self.blackout_active = true;
        self.sidecar.phase = SidecarLeasePhase::PrivacyZeroized;
        self.sidecar.privacy_epoch = ep;
        self.sidecar.sidecar_vram_mb = 0.0;
        ep
    }
}

pub fn build_vision_stage_deeplink(stage_id: &str, twin_seed: u64, cue_idx: u32, obb: &str) -> String {
    format!("vision://stage/{stage_id}?seed={twin_seed}&cue={cue_idx}&obb={obb}")
}

pub fn build_louis_doc_deeplink(bundle_id: &str, doc_id: &str, bbox: [u32; 4]) -> String {
    format!(
        "louis://doc/{bundle_id}/{doc_id}?bbox={},{},{},{}",
        bbox[0], bbox[1], bbox[2], bbox[3]
    )
}

pub fn validate_mobile_skin_webrtc_ip(skin: MobileSkinKind, raw_ip: &str) -> Result<(), VaultError> {
    if matches!(skin, MobileSkinKind::CounterKiosk) {
        return Err(VaultError::KioskForbidden);
    }
    let s = raw_ip.trim();
    if s.is_empty() {
        return Err(VaultError::CryptoFailed);
    }
    if s.contains(':') {
        let ok = if s == "::1" {
            true
        } else {
            let first = s.split(':').next().unwrap_or("");
            u16::from_str_radix(first, 16)
                .is_ok_and(|seg| (seg & 0xfe00) == 0xfc00 || (seg & 0xffc0) == 0xfe80)
        };
        return if ok { Ok(()) } else { Err(VaultError::CryptoFailed) };
    }
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return Err(VaultError::CryptoFailed);
    }
    let mut octets = [0u8; 4];
    for (i, p) in parts.iter().enumerate() {
        let Ok(v) = p.parse::<u8>() else {
            return Err(VaultError::CryptoFailed);
        };
        octets[i] = v;
    }
    let [a, b, _, _] = octets;
    let ok = a == 127
        || a == 10
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 169 && b == 254);
    if ok {
        Ok(())
    } else {
        Err(VaultError::CryptoFailed)
    }
}

/// Validates both device RBAC eligibility (`CounterKiosk` rejected) and port-separated RFC1918/loopback host.
pub fn validate_mobile_skin_endpoint(
    skin: MobileSkinKind,
    raw_host: &str,
    port: u16,
) -> Result<(), VaultError> {
    if port == 0 {
        return Err(VaultError::CryptoFailed);
    }
    validate_mobile_skin_webrtc_ip(skin, raw_host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cx01_to_cx08_cross_app_invariants_hold() {
        let mut coord = CrossAppCoordinator::default();
        assert_eq!(coord.anchor_lock_id, "louis.desktop.anchor.v1");
        assert_eq!(coord.handoff_star_widget(AppSurfaceFocus::VisionXrStageLive), 1);

        // CX-01: 45s speculative reclaim caps VRAM <= 32 MB
        assert!(!coord.tick_speculative_reclaim(44_999));
        assert!(coord.tick_speculative_reclaim(45_000));
        assert!(coord.louis_resident_vram_mb <= 32.0);

        // CX-02 / CX-03 deep links
        assert_eq!(
            build_vision_stage_deeplink("ARENA-01", 20260501, 4, "OBB-Lift-C"),
            "vision://stage/ARENA-01?seed=20260501&cue=4&obb=OBB-Lift-C"
        );
        assert_eq!(
            build_louis_doc_deeplink("DIAG-DOM09", "DOC-1", [10, 20, 300, 400]),
            "louis://doc/DIAG-DOM09/DOC-1?bbox=10,20,300,400"
        );

        // CX-04: StagePinnedLock drops Louis VRAM <= 32 MB and queues to disk
        coord.acquire_stage_pinned_lock();
        assert!(coord.louis_disk_queue_only && coord.louis_resident_vram_mb <= 32.0);
        coord.release_stage_pinned_lock();
        assert!(!coord.louis_disk_queue_only);

        // CX-05: Dual 2D+3D buffer zeroize & 3000ms + 3 ticks reprime gate
        let mut buf2d = vec![200u8; 64];
        let mut buf3d = vec![180u8; 64];
        let ep = coord.privacy.trigger_lockdown_and_zeroize(1_000, &mut buf2d, &mut buf3d);
        assert_eq!(ep, 1);
        assert!(buf2d.iter().all(|&b| b == 0) && buf3d.iter().all(|&b| b == 0));
        assert!(!coord.privacy.observe_clean_tick(1_500));
        assert!(!coord.privacy.observe_clean_tick(4_500));
        assert!(coord.privacy.observe_clean_tick(5_000)); // 3rd tick & >= 3000ms clean

        // CX-06: Mobile 4 skins + WAN block + Kiosk jail
        assert_eq!(MobileSkinKind::ALL.len(), 4);
        assert_eq!(
            validate_mobile_skin_webrtc_ip(MobileSkinKind::CounterKiosk, "192.168.1.20"),
            Err(VaultError::KioskForbidden)
        );
        assert!(validate_mobile_skin_webrtc_ip(MobileSkinKind::WirelessCameraRig, "192.168.1.20").is_ok());
        assert!(validate_mobile_skin_webrtc_ip(MobileSkinKind::StageCueRemote, "8.8.8.8").is_err());

        // CX-08: IME protects ESC; F12 blackout overrides everything
        coord.ime_composing = true;
        assert!(!coord.handle_key_event(false));
        assert!(coord.handle_key_event(true));
        assert!(coord.blackout_active);
    }

    /// Test-only frame ring: zeroizes every frame but keeps the lengths so the bytes stay visible.
    struct Slots(Vec<Vec<u8>>);

    impl Zeroize for Slots {
        fn zeroize(&mut self) {
            for f in &mut self.0 {
                f.as_mut_slice().zeroize();
            }
        }
    }

    #[test]
    fn lockdown_wipes_every_caller_frame_ring_and_keeps_the_reprime_gate() {
        let mut vision = Slots(vec![vec![0xC8; 16]; 3]);
        let mut depth = Slots(vec![vec![0x5A; 8]; 2]);
        let mut buf2d = vec![200u8; 64];
        let mut buf3d = vec![180u8; 64];
        let mut p = CrossAppPrivacySync::default();

        let ep = p.trigger_lockdown_and_zeroize_rings(1_000, &mut buf2d, &mut buf3d, &mut [&mut vision, &mut depth]);
        assert_eq!(ep, 1);
        assert_eq!(p.privacy_epoch, 1);
        assert!(p.locked);
        assert!(buf2d.iter().all(|&b| b == 0) && buf3d.iter().all(|&b| b == 0));
        assert_eq!(vision.0.len(), 3);
        assert_eq!(depth.0.len(), 2);
        assert!(vision.0.iter().all(|f| f.len() == 16 && f.iter().all(|&b| b == 0)));
        assert!(depth.0.iter().all(|f| f.len() == 8 && f.iter().all(|&b| b == 0)));

        assert!(!p.observe_clean_tick(1_500));
        assert!(!p.observe_clean_tick(4_500));
        assert!(p.observe_clean_tick(5_000));

        let v = serde_json::to_value(CrossAppPrivacySync::default()).expect("serialize");
        let mut keys: Vec<&str> = v.as_object().expect("object").keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["clean_since_ms", "consecutive_clean_ticks", "last_hit_ms", "locked", "privacy_epoch"]
        );
    }

    #[test]
    fn mobile_skin_rbac_and_endpoint_validation_enforced() {
        assert_eq!(MobileSkinKind::from_pairing_key("cue_remote"), Some(MobileSkinKind::StageCueRemote));
        assert_eq!(MobileSkinKind::from_pairing_key("kiosk"), Some(MobileSkinKind::CounterKiosk));

        assert!(!MobileSkinKind::CounterKiosk.allows_stage_action(StageRemoteAction::ReadStatus));
        assert!(!MobileSkinKind::PersonalPhone.allows_stage_action(StageRemoteAction::TriggerCueGo));
        assert!(MobileSkinKind::PersonalPhone.allows_stage_action(StageRemoteAction::ReadStatus));
        assert!(MobileSkinKind::StageCueRemote.allows_stage_action(StageRemoteAction::TriggerBlackout));
        assert!(MobileSkinKind::StageCueRemote.allows_stage_action(StageRemoteAction::EditDmxProgrammer));
        assert!(!MobileSkinKind::StageCueRemote.allows_stage_action(StageRemoteAction::ArmPyro));

        assert!(validate_mobile_skin_endpoint(MobileSkinKind::StageCueRemote, "192.168.10.5", 8443).is_ok());
        assert!(validate_mobile_skin_endpoint(MobileSkinKind::StageCueRemote, "192.168.10.5", 0).is_err());
        assert!(validate_mobile_skin_endpoint(MobileSkinKind::StageCueRemote, "8.8.8.8", 8443).is_err());
        assert_eq!(
            validate_mobile_skin_endpoint(MobileSkinKind::CounterKiosk, "127.0.0.1", 8443),
            Err(VaultError::KioskForbidden)
        );

        assert_eq!(nms_target_for_lease(GpuLeaseState::LouisExclusive), NmsExecutionTarget::GpuResident);
        assert_eq!(nms_target_for_lease(GpuLeaseState::CoexistSim), NmsExecutionTarget::GpuResident);
        assert_eq!(
            nms_target_for_lease(GpuLeaseState::StagePinnedLock { louis_cap_mb_x10: 6144 }),
            NmsExecutionTarget::HostMmapSimd
        );
    }

    #[test]
    fn sidecar_lease_handoff_and_privacy_zeroize_enforced() {
        let mut coord = CrossAppCoordinator::default();
        coord.enter_coexist_sim();
        let ev = coord.begin_sidecar_eviction(11_366.0);
        assert_eq!(ev.phase, SidecarLeasePhase::EvictingToStage);

        // Residual sidecar VRAM (> 0 MB) OR total ext GPU > 32 MB must fail StagePinnedLock
        assert!(coord.complete_stage_pinned_lock_with_sidecar(100.0, 0.0, 15.82).is_err());
        assert!(coord.complete_stage_pinned_lock_with_sidecar(0.0, 33.0, 15.82).is_err());

        let rep = coord
            .complete_stage_pinned_lock_with_sidecar(0.0, 0.0, 15.82)
            .expect("zero-residual sidecar handoff succeeds");
        assert_eq!(rep.phase, SidecarLeasePhase::StagePinnedLock);
        assert!(rep.disk_queue_only);

        let mut buf2d = vec![0xAAu8; 32];
        let mut buf3d = vec![0xBBu8; 32];
        let mut latent = Slots(vec![vec![0xCCu8; 24]; 2]);
        let ep = coord.broadcast_privacy_epoch_to_sidecar(2_000, &mut buf2d, &mut buf3d, &mut latent);
        assert_eq!(ep, 1);
        assert_eq!(coord.sidecar.phase, SidecarLeasePhase::PrivacyZeroized);
        assert!(buf2d.iter().all(|&b| b == 0) && buf3d.iter().all(|&b| b == 0));
        assert!(latent.0.iter().all(|f| f.iter().all(|&b| b == 0)));
    }

    #[test]
    fn rx6600_video_bake_yield_two_stage_and_speculative_suppression() {
        let mut coord = CrossAppCoordinator::default();
        coord.enter_coexist_sim();
        assert!(coord.allow_speculative_warmup());

        let free_sub = coord.set_video_bake_yield(VideoBakeYield::PreviewSub);
        assert_eq!(free_sub, RX6600_PREVIEW_YIELD_FREE_MIB);
        assert!(!coord.vision_tower_loaded);
        assert!((coord.louis_resident_vram_mb - LOUIS_BASE2B_MB).abs() < 1e-4);
        assert!(!coord.allow_speculative_warmup());

        let free_main = coord.set_video_bake_yield(VideoBakeYield::MasterMain);
        assert_eq!(free_main, RX6600_MASTER_YIELD_FREE_MIB);
        assert_eq!(coord.louis_resident_vram_mb, 0.0);
        assert!(coord.louis_disk_queue_only);

        coord.set_video_bake_yield(VideoBakeYield::None);
        assert!(coord.vision_tower_loaded);
        assert!(!coord.louis_disk_queue_only);
        assert!(coord.allow_speculative_warmup());

        coord.acquire_stage_pinned_lock();
        assert_eq!(coord.set_video_bake_yield(VideoBakeYield::MasterMain), 0);
        assert!(!coord.allow_speculative_warmup());
    }
}
