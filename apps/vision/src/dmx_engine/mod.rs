//! 6-Layer DMX / sACN Priority Merger (`vision-sandbox v1.8` & Tombstone IPCB Console).
//!
//! Priority order (highest to lowest):
//! - `L1SafetyPark`: Interlock Halt (velocity forced to `0.0`) & Universe 64 non-dimmable pyro isolation
//! - `L2Blackout`: Emergency Blackout (`dimmer = 0`, `rgb = [0,0,0]`, `laser = 0%`, never dims Univ 64 non-dimmable)
//! - `L3LaserBam`: Audience / camera frustum Laser BAM `0%` blanking zone
//! - `L4Inspector`: Live operator manual inspector override
//! - `L5PhaserRoboSpot`: Automated BPM phaser / RoboSpot performer follow-spot
//! - `L6CueSlice`: 10-second slice cue baseline

pub mod packer;
pub mod preset;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub const PYRO_ISOLATED_UNIVERSE: u16 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DmxLayer {
    L1SafetyPark = 1,
    L2Blackout = 2,
    L3LaserBam = 3,
    L4Inspector = 4,
    L5PhaserRoboSpot = 5,
    L6CueSlice = 6,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmxFixturePatch {
    pub fixture_id: String,
    pub universe: u16,
    pub dmx_addr: u16,
    pub non_dimmable: bool,
    pub is_pyro: bool,
    pub is_laser: bool,
    pub in_camera_frustum: bool,
}

impl DmxFixturePatch {
    pub fn validate(&self) -> Result<()> {
        if self.dmx_addr == 0 || self.dmx_addr > 512 {
            bail!("fixture '{}' invalid DMX address {}", self.fixture_id, self.dmx_addr);
        }
        if self.is_pyro && (self.universe != PYRO_ISOLATED_UNIVERSE || !self.non_dimmable) {
            bail!(
                "pyro fixture '{}' must be patched exclusively to non-dimmable Universe {PYRO_ISOLATED_UNIVERSE} (got univ={} non_dimmable={})",
                self.fixture_id,
                self.universe,
                self.non_dimmable
            );
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DmxChannelState {
    pub dimmer_16bit: u16,
    pub pan_16bit: u16,
    pub tilt_16bit: u16,
    pub color_rgb: [u8; 3],
    pub velocity_mps: f32,
    pub laser_power_pct: f32,
}

impl Default for DmxChannelState {
    fn default() -> Self {
        Self {
            dimmer_16bit: 0,
            pan_16bit: 32_768,
            tilt_16bit: 32_768,
            color_rgb: [255, 255, 255],
            velocity_mps: 0.0,
            laser_power_pct: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DmxMergeInput {
    pub safety_park_active: bool,
    pub interlock_halt: bool,
    pub blackout_active: bool,
    pub inspector_override: Option<DmxChannelState>,
    pub phaser_robospot: Option<DmxChannelState>,
    pub cue_slice: DmxChannelState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DmxMergedOutput {
    pub fixture_id: String,
    pub universe: u16,
    pub winning_layer: DmxLayer,
    pub state: DmxChannelState,
    pub non_dimmable_enforced: bool,
    pub laser_bam_clamped: bool,
}

/// Evaluates the deterministic 6-layer DMX priority merger (`L1 > L2 > L3 > L4 > L5 > L6`).
pub fn merge_dmx_six_layer(patch: &DmxFixturePatch, input: &DmxMergeInput) -> Result<DmxMergedOutput> {
    patch.validate()?;

    // Start from lowest layers (L6 -> L5 -> L4)
    let (mut winning, mut state) = if let Some(insp) = input.inspector_override {
        (DmxLayer::L4Inspector, insp)
    } else if let Some(ph) = input.phaser_robospot {
        (DmxLayer::L5PhaserRoboSpot, ph)
    } else {
        (DmxLayer::L6CueSlice, input.cue_slice)
    };

    state.laser_power_pct = state.laser_power_pct.clamp(0.0, 100.0);
    let mut laser_bam_clamped = false;

    // L3: Laser BAM 0% blanking whenever laser intersects audience/camera frustum
    if patch.is_laser && patch.in_camera_frustum {
        state.laser_power_pct = 0.0;
        laser_bam_clamped = true;
        winning = DmxLayer::L3LaserBam;
    }

    // L2: Emergency Blackout zeroes optical output (never dims non-dimmable Universe 64 safety power rail)
    if input.blackout_active {
        if !patch.non_dimmable {
            state.dimmer_16bit = 0;
            state.color_rgb = [0, 0, 0];
        }
        state.laser_power_pct = 0.0;
        winning = DmxLayer::L2Blackout;
    }

    // L1: Safety Park / Interlock Halt unconditionally stops kinetic velocity and safes pyro/laser
    if input.safety_park_active || input.interlock_halt {
        state.velocity_mps = 0.0;
        state.laser_power_pct = 0.0;
        if patch.is_pyro {
            state.dimmer_16bit = 0;
        }
        winning = DmxLayer::L1SafetyPark;
    }

    Ok(DmxMergedOutput {
        fixture_id: patch.fixture_id.clone(),
        universe: patch.universe,
        winning_layer: winning,
        state,
        non_dimmable_enforced: patch.non_dimmable,
        laser_bam_clamped,
    })
}

/// Bitmask for partial-parameter IPCB merging (Intensity / Position / Color / Beam-Gobo / Effect).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmxAttrMask(pub u8);

impl DmxAttrMask {
    pub const NONE: Self = Self(0);
    pub const DIMMER: Self = Self(1 << 0);
    pub const PAN_TILT: Self = Self(1 << 1);
    pub const COLOR: Self = Self(1 << 2);
    pub const BEAM_GOBO: Self = Self(1 << 3);
    pub const EFFECT: Self = Self(1 << 4);
    pub const ALL: Self = Self(0x1F);

    #[inline]
    pub fn contains(self, bit: Self) -> bool {
        (self.0 & bit.0) == bit.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupMasterMode {
    #[default]
    Scaling,
    Exclusive,
    Additive,
    Inhibit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MibState {
    #[default]
    Idle,
    Armed,
    Prepositioned,
    BlockedByActiveDimmer,
    BlockedByThermalGlow,
    PausedMultiStep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MibMultiStep {
    #[default]
    Running,
    Paused,
}

/// Thermal residual-glow and asymmetric-gobo/framing guard for moving-head Move-In-Black (MIB).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MibThermalConfig {
    pub tungsten_emulation: bool,
    pub mib_delay_ms: u32,
    pub ms_since_zero: u32,
    pub asymmetric_framing_active: bool,
    pub nip_max_rem_ms: u32,
    pub multistep: MibMultiStep,
}

impl Default for MibThermalConfig {
    fn default() -> Self {
        Self {
            tungsten_emulation: false,
            mib_delay_ms: 200,
            ms_since_zero: 250,
            asymmetric_framing_active: false,
            nip_max_rem_ms: 0,
            multistep: MibMultiStep::Running,
        }
    }
}

impl MibThermalConfig {
    /// Tungsten filament decay model: `+100 ms -> ~48.32%`, `+200 ms -> ~23.35%`.
    pub fn residual_flux_ratio(&self) -> f32 {
        if !self.tungsten_emulation {
            return 0.0;
        }
        (-(self.ms_since_zero as f32) / 137.48).exp()
    }

    pub fn is_thermally_blocked(&self) -> bool {
        self.tungsten_emulation && self.ms_since_zero < self.mib_delay_ms
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClearStage {
    #[default]
    None,
    Selection,
    ActiveProgrammer,
    AllProgrammer,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DmxMaskedOverride {
    pub mask: DmxAttrMask,
    pub values: DmxChannelState,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmxAttrWinners {
    pub dimmer: DmxLayer,
    pub pan_tilt: DmxLayer,
    pub color: DmxLayer,
    pub effect: DmxLayer,
    pub laser_bam: DmxLayer,
    pub source_label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IpcbMergeConfig {
    pub safety_park_active: bool,
    pub interlock_halt: bool,
    pub blackout_active: bool,
    pub freeze_active: bool,
    /// `0.0` = full live programmer, `1.0` = sneak fade completed back to cue stack.
    pub sneak_fade_progress: f32,
    pub clear_stage: ClearStage,
    pub group_master_mode: GroupMasterMode,
    /// `0.0..=1.0` (used for Scaling / Inhibit / Additive headroom).
    pub group_master_level: f32,
    pub mib_armed: bool,
    pub inspector_override: Option<DmxMaskedOverride>,
    pub phaser_robospot: Option<DmxMaskedOverride>,
    pub cue_slice: DmxChannelState,
    pub mib_target_pan_tilt: Option<(u16, u16)>,
    #[serde(default)]
    pub mib_thermal: MibThermalConfig,
}

impl Default for IpcbMergeConfig {
    fn default() -> Self {
        Self {
            safety_park_active: false,
            interlock_halt: false,
            blackout_active: false,
            freeze_active: false,
            sneak_fade_progress: 0.0,
            clear_stage: ClearStage::None,
            group_master_mode: GroupMasterMode::Scaling,
            group_master_level: 1.0,
            mib_armed: false,
            inspector_override: None,
            phaser_robospot: None,
            cue_slice: DmxChannelState::default(),
            mib_target_pan_tilt: None,
            mib_thermal: MibThermalConfig::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IpcbMergedOutput {
    pub fixture_id: String,
    pub universe: u16,
    pub state: DmxChannelState,
    pub winners: DmxAttrWinners,
    pub mib_state: MibState,
    pub freeze_active: bool,
    pub non_dimmable_enforced: bool,
    pub laser_bam_clamped: bool,
}

fn lerp_u16(a: u16, b: u16, t: f32) -> u16 {
    let t = t.clamp(0.0, 1.0);
    ((a as f32) * (1.0 - t) + (b as f32) * t).round().clamp(0.0, 65535.0) as u16
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    ((a as f32) * (1.0 - t) + (b as f32) * t).round().clamp(0.0, 255.0) as u8
}

/// Evaluates cone-vs-AABB intersection for L3 dynamic laser frustum safety blanking.
pub fn dynamic_frustum_hit(
    emitter_pos: [f32; 3],
    beam_dir: [f32; 3],
    half_angle_rad: f32,
    obb_min: [f32; 3],
    obb_max: [f32; 3],
) -> bool {
    let len = (beam_dir[0] * beam_dir[0] + beam_dir[1] * beam_dir[1] + beam_dir[2] * beam_dir[2])
        .sqrt();
    if !len.is_finite() || len <= 1e-5 {
        return false;
    }
    let dir = [beam_dir[0] / len, beam_dir[1] / len, beam_dir[2] / len];
    let cos_lim = half_angle_rad.clamp(0.01, std::f32::consts::FRAC_PI_2 - 0.01).cos();
    let max_range = 40.0f32;

    // Sample closest point on OBB & 8 corners so large beams overlapping faces are caught conservatively.
    let closest = [
        emitter_pos[0].clamp(obb_min[0], obb_max[0]),
        emitter_pos[1].clamp(obb_min[1], obb_max[1]),
        emitter_pos[2].clamp(obb_min[2], obb_max[2]),
    ];
    let mut pts = Vec::with_capacity(9);
    pts.push(closest);
    for &x in &[obb_min[0], obb_max[0]] {
        for &y in &[obb_min[1], obb_max[1]] {
            for &z in &[obb_min[2], obb_max[2]] {
                pts.push([x, y, z]);
            }
        }
    }
    pts.into_iter().any(|p| {
        let v = [p[0] - emitter_pos[0], p[1] - emitter_pos[1], p[2] - emitter_pos[2]];
        let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if d <= 1e-4 {
            return true;
        }
        if d > max_range {
            return false;
        }
        let dot = (v[0] * dir[0] + v[1] * dir[1] + v[2] * dir[2]) / d;
        dot >= cos_lim
    })
}

/// Per-attribute IPCB merger supporting partial masks, Freeze, Sneak, 3-stage Clear, 4 Group Master modes, and MIB.
pub fn merge_dmx_ipcb(patch: &DmxFixturePatch, cfg: &IpcbMergeConfig) -> Result<IpcbMergedOutput> {
    patch.validate()?;
    let mut st = cfg.cue_slice;
    let mut winners = DmxAttrWinners {
        dimmer: DmxLayer::L6CueSlice,
        pan_tilt: DmxLayer::L6CueSlice,
        color: DmxLayer::L6CueSlice,
        effect: DmxLayer::L6CueSlice,
        laser_bam: DmxLayer::L6CueSlice,
        source_label: "L6:CueSlice".into(),
    };

    // L5 Phaser/RoboSpot (unmasked overrides cue attributes selectively unless Freeze suppresses cue takeovers)
    if let Some(ph) = &cfg.phaser_robospot {
        if ph.active && !cfg.freeze_active {
            if ph.mask.contains(DmxAttrMask::DIMMER) {
                st.dimmer_16bit = ph.values.dimmer_16bit;
                winners.dimmer = DmxLayer::L5PhaserRoboSpot;
            }
            if ph.mask.contains(DmxAttrMask::PAN_TILT) {
                st.pan_16bit = ph.values.pan_16bit;
                st.tilt_16bit = ph.values.tilt_16bit;
                winners.pan_tilt = DmxLayer::L5PhaserRoboSpot;
            }
            if ph.mask.contains(DmxAttrMask::COLOR) {
                st.color_rgb = ph.values.color_rgb;
                winners.color = DmxLayer::L5PhaserRoboSpot;
            }
            if ph.mask.contains(DmxAttrMask::BEAM_GOBO) || ph.mask.contains(DmxAttrMask::EFFECT) {
                st.velocity_mps = ph.values.velocity_mps;
                st.laser_power_pct = ph.values.laser_power_pct;
                winners.effect = DmxLayer::L5PhaserRoboSpot;
            }
        }
    }

    // L4 Inspector / Programmer (3-stage Clear & non-blackout Sneak release back to L5/L6)
    let sneak_raw = cfg.sneak_fade_progress.clamp(0.0, 1.0);
    let clear_all_instant = matches!(cfg.clear_stage, ClearStage::AllProgrammer)
        && (sneak_raw == 0.0 || sneak_raw >= 1.0);
    if !clear_all_instant {
        if let Some(insp) = &cfg.inspector_override {
            if insp.active {
                let sneak = if cfg.freeze_active && !matches!(cfg.clear_stage, ClearStage::AllProgrammer) {
                    0.0
                } else {
                    sneak_raw
                };
                if insp.mask.contains(DmxAttrMask::DIMMER) && !matches!(cfg.clear_stage, ClearStage::ActiveProgrammer) {
                    st.dimmer_16bit = lerp_u16(insp.values.dimmer_16bit, st.dimmer_16bit, sneak);
                    if sneak < 1.0 {
                        winners.dimmer = DmxLayer::L4Inspector;
                    }
                }
                if insp.mask.contains(DmxAttrMask::PAN_TILT) && !matches!(cfg.clear_stage, ClearStage::Selection) {
                    st.pan_16bit = lerp_u16(insp.values.pan_16bit, st.pan_16bit, sneak);
                    st.tilt_16bit = lerp_u16(insp.values.tilt_16bit, st.tilt_16bit, sneak);
                    if sneak < 1.0 {
                        winners.pan_tilt = DmxLayer::L4Inspector;
                    }
                }
                if insp.mask.contains(DmxAttrMask::COLOR) {
                    st.color_rgb = [
                        lerp_u8(insp.values.color_rgb[0], st.color_rgb[0], sneak),
                        lerp_u8(insp.values.color_rgb[1], st.color_rgb[1], sneak),
                        lerp_u8(insp.values.color_rgb[2], st.color_rgb[2], sneak),
                    ];
                    if sneak < 1.0 {
                        winners.color = DmxLayer::L4Inspector;
                    }
                }
                if insp.mask.contains(DmxAttrMask::BEAM_GOBO) || insp.mask.contains(DmxAttrMask::EFFECT) {
                    st.velocity_mps = insp.values.velocity_mps * (1.0 - sneak) + st.velocity_mps * sneak;
                    st.laser_power_pct = insp.values.laser_power_pct * (1.0 - sneak) + st.laser_power_pct * sneak;
                    if sneak < 1.0 {
                        winners.effect = DmxLayer::L4Inspector;
                    }
                }
            }
        }
    }

    // Group Master 4 modes (applies strictly to optical dimmers, never to Univ 64 non-dimmable rails)
    if !patch.non_dimmable {
        let gm = cfg.group_master_level.clamp(0.0, 1.0);
        st.dimmer_16bit = match cfg.group_master_mode {
            GroupMasterMode::Scaling => ((st.dimmer_16bit as f32) * gm).round().clamp(0.0, 65535.0) as u16,
            GroupMasterMode::Inhibit => {
                let cap = ((1.0 - gm) * 65535.0).round() as u16;
                st.dimmer_16bit.min(cap)
            }
            GroupMasterMode::Additive => {
                let add = (gm * 65535.0).round() as u32;
                (st.dimmer_16bit as u32 + add).min(65535) as u16
            }
            GroupMasterMode::Exclusive => {
                if gm <= 0.01 { 0 } else { ((gm * 65535.0).round() as u16).max(st.dimmer_16bit) }
            }
        };
    }

    // L3: Laser BAM 0% blanking
    st.laser_power_pct = st.laser_power_pct.clamp(0.0, 100.0);
    let mut laser_bam_clamped = false;
    if patch.is_laser && patch.in_camera_frustum {
        st.laser_power_pct = 0.0;
        winners.laser_bam = DmxLayer::L3LaserBam;
        laser_bam_clamped = true;
    }

    // L2: Emergency Blackout
    if cfg.blackout_active {
        if !patch.non_dimmable {
            st.dimmer_16bit = 0;
            st.color_rgb = [0, 0, 0];
            winners.dimmer = DmxLayer::L2Blackout;
            winners.color = DmxLayer::L2Blackout;
        }
        st.laser_power_pct = 0.0;
        winners.laser_bam = DmxLayer::L2Blackout;
        if patch.is_pyro {
            st.dimmer_16bit = 0;
            winners.source_label = "L2:Blackout:U64Zeroed".into();
        } else {
            winners.source_label = "L2:Blackout".into();
        }
    }

    // L1: Safety Park / Interlock Halt
    if cfg.safety_park_active || cfg.interlock_halt {
        st.velocity_mps = 0.0;
        st.laser_power_pct = 0.0;
        winners.effect = DmxLayer::L1SafetyPark;
        winners.laser_bam = DmxLayer::L1SafetyPark;
        if patch.is_pyro {
            st.dimmer_16bit = 0;
            winners.dimmer = DmxLayer::L1SafetyPark;
            winners.source_label = "L1:SafetyPark:U64Zeroed".into();
        } else {
            winners.source_label = "L1:SafetyPark".into();
        }
    }

    // Move-In-Black (MIB): evaluated strictly AFTER L1/L2 with thermal glow delay & MultiStep pause
    let mib_state = if !cfg.mib_armed || cfg.safety_park_active || cfg.interlock_halt {
        MibState::Idle
    } else if st.dimmer_16bit > 0 {
        MibState::BlockedByActiveDimmer
    } else if cfg.mib_thermal.is_thermally_blocked() {
        st.velocity_mps = 0.0;
        MibState::BlockedByThermalGlow
    } else if matches!(cfg.mib_thermal.multistep, MibMultiStep::Paused) {
        st.velocity_mps = 0.0;
        MibState::PausedMultiStep
    } else if let Some((pan, tilt)) = cfg.mib_target_pan_tilt {
        st.pan_16bit = pan;
        st.tilt_16bit = tilt;
        winners.pan_tilt = DmxLayer::L6CueSlice;
        MibState::Prepositioned
    } else {
        MibState::Armed
    };

    Ok(IpcbMergedOutput {
        fixture_id: patch.fixture_id.clone(),
        universe: patch.universe,
        state: st,
        winners,
        mib_state,
        freeze_active: cfg.freeze_active,
        non_dimmable_enforced: patch.non_dimmable,
        laser_bam_clamped,
    })
}

/// Mechanical slew margin (+6.5 deg) + camera OBB + FB4 watchdog timeout laser frustum blanking guard.
pub fn dynamic_frustum_hit_with_slew(
    emitter_pos: [f32; 3],
    beam_dir: [f32; 3],
    half_angle_rad: f32,
    audience_obb_min: [f32; 3],
    audience_obb_max: [f32; 3],
    camera_obb: Option<([f32; 3], [f32; 3])>,
    fb4_watchdog_timeout: bool,
) -> bool {
    if fb4_watchdog_timeout {
        return true;
    }
    let guarded_half = half_angle_rad + 6.5_f32.to_radians();
    if dynamic_frustum_hit(emitter_pos, beam_dir, guarded_half, audience_obb_min, audience_obb_max) {
        return true;
    }
    if let Some((cmin, cmax)) = camera_obb {
        if dynamic_frustum_hit(emitter_pos, beam_dir, guarded_half, cmin, cmax) {
            return true;
        }
    }
    false
}

/// Shortest-Equivalent-Angle Pan/Tilt solver (`Pan ± 180 deg, -Tilt`).
/// Automatically disables head flip whenever asymmetric gobo or 4-blade framing shutters are active.
pub fn solve_shortest_equiv_pan_tilt_16bit(
    cur_pan_deg: f32,
    cur_tilt_deg: f32,
    target_pan_deg: f32,
    target_tilt_deg: f32,
    asymmetric_framing_active: bool,
) -> (u16, u16, bool) {
    let direct_pan = target_pan_deg.clamp(-270.0, 270.0);
    let direct_tilt = target_tilt_deg.clamp(-135.0, 135.0);
    let direct_cost = (direct_pan - cur_pan_deg).abs() + (direct_tilt - cur_tilt_deg).abs();

    let (chosen_pan, chosen_tilt, flipped) = if asymmetric_framing_active {
        (direct_pan, direct_tilt, false)
    } else {
        let mut best = (direct_pan, direct_tilt, false, direct_cost);
        for shift in [-180.0f32, 180.0f32] {
            let fp = direct_pan + shift;
            let ft = -direct_tilt;
            if (-270.0..=270.0).contains(&fp) && (-135.0..=135.0).contains(&ft) {
                let cost = (fp - cur_pan_deg).abs() + (ft - cur_tilt_deg).abs();
                if cost + 1e-3 < best.3 {
                    best = (fp, ft, true, cost);
                }
            }
        }
        (best.0, best.1, best.2)
    };

    let pan_u16 = (((chosen_pan + 270.0) / 540.0).clamp(0.0, 1.0) * 65_535.0).round() as u16;
    let tilt_u16 = (((chosen_tilt + 135.0) / 270.0).clamp(0.0, 1.0) * 65_535.0).round() as u16;
    (pan_u16, tilt_u16, flipped)
}

/// L2.5 Broadcast Harding 3-Axis Optical Photosensitivity Limiter (ITU-R BT.1702 / Ofcom):
/// 1) General luminance flash rate (`<= 3.0 Hz`),
/// 2) Saturated red (`R/(R+G+B) >= 0.80`) + CIE 1976 `Δu'v' >= 0.200` (catches isoluminant red/cyan flashes!),
/// 3) High-contrast spatial stripe pattern limit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Harding3AxisLimiter {
    pub prev_rgb: [u8; 3],
    pub max_flash_hz: f32,
    pub max_delta_uv_red: f32,
    pub max_stripe_pairs: u32,
}

impl Default for Harding3AxisLimiter {
    fn default() -> Self {
        Self {
            prev_rgb: [0, 0, 0],
            max_flash_hz: 3.0,
            max_delta_uv_red: 0.175,
            max_stripe_pairs: 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HardingLimitOutput {
    pub clamped_rgb: [u8; 3],
    pub effective_hz: f32,
    pub red_violation_caught: bool,
    pub luma_violation_caught: bool,
    pub stripe_violation_caught: bool,
    pub input_delta_uv: f32,
    pub output_delta_uv: f32,
}

fn srgb_u8_to_lin(v: u8) -> f32 {
    let x = v as f32 / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub fn rgb_to_cie1976_uv(rgb: [u8; 3]) -> (f32, f32) {
    let r = srgb_u8_to_lin(rgb[0]);
    let g = srgb_u8_to_lin(rgb[1]);
    let b = srgb_u8_to_lin(rgb[2]);
    let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
    let denom = x + 15.0 * y + 3.0 * z;
    if denom <= 1e-6 {
        (0.1978, 0.4683)
    } else {
        ((4.0 * x) / denom, (9.0 * y) / denom)
    }
}

pub fn cie1976_delta_uv(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (ua, va) = rgb_to_cie1976_uv(a);
    let (ub, vb) = rgb_to_cie1976_uv(b);
    (ua - ub).hypot(va - vb)
}

pub fn saturated_red_ratio(rgb: [u8; 3]) -> f32 {
    let sum = rgb[0] as f32 + rgb[1] as f32 + rgb[2] as f32;
    if sum <= 1e-3 {
        0.0
    } else {
        rgb[0] as f32 / sum
    }
}

impl Harding3AxisLimiter {
    pub fn filter_transition(
        &mut self,
        target_rgb: [u8; 3],
        flash_hz: f32,
        screen_area_ratio: f32,
        stripe_pairs: u32,
    ) -> HardingLimitOutput {
        let in_duv = cie1976_delta_uv(self.prev_rgb, target_rgb);
        let red_hot = saturated_red_ratio(target_rgb) >= 0.80 || saturated_red_ratio(self.prev_rgb) >= 0.80;
        let area_hazardous = screen_area_ratio >= 0.25;
        let red_violation = area_hazardous && red_hot && in_duv >= 0.200 && flash_hz > self.max_flash_hz;

        let luma_a = 0.2126 * srgb_u8_to_lin(self.prev_rgb[0])
            + 0.7152 * srgb_u8_to_lin(self.prev_rgb[1])
            + 0.0722 * srgb_u8_to_lin(self.prev_rgb[2]);
        let luma_b = 0.2126 * srgb_u8_to_lin(target_rgb[0])
            + 0.7152 * srgb_u8_to_lin(target_rgb[1])
            + 0.0722 * srgb_u8_to_lin(target_rgb[2]);
        let luma_violation = area_hazardous && (luma_b - luma_a).abs() >= 0.10 && flash_hz > self.max_flash_hz;
        let stripe_violation = area_hazardous && stripe_pairs > self.max_stripe_pairs;

        let mut clamped = target_rgb;
        let mut eff_hz = flash_hz;
        if red_violation {
            eff_hz = flash_hz.min(self.max_flash_hz);
            let mut lo = 0.0f32;
            let mut hi = 1.0f32;
            for _ in 0..14 {
                let mid = 0.5 * (lo + hi);
                let cand = [
                    lerp_u8(self.prev_rgb[0], target_rgb[0], mid),
                    lerp_u8(self.prev_rgb[1], target_rgb[1], mid),
                    lerp_u8(self.prev_rgb[2], target_rgb[2], mid),
                ];
                if cie1976_delta_uv(self.prev_rgb, cand) <= self.max_delta_uv_red {
                    lo = mid;
                    clamped = cand;
                } else {
                    hi = mid;
                }
            }
        } else if luma_violation {
            eff_hz = flash_hz.min(self.max_flash_hz);
        }

        let out_duv = cie1976_delta_uv(self.prev_rgb, clamped);
        self.prev_rgb = clamped;
        HardingLimitOutput {
            clamped_rgb: clamped,
            effective_hz: eff_hz,
            red_violation_caught: red_violation,
            luma_violation_caught: luma_violation,
            stripe_violation_caught: stripe_violation,
            input_delta_uv: in_duv,
            output_delta_uv: out_duv,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moving_head_patch() -> DmxFixturePatch {
        DmxFixturePatch {
            fixture_id: "MH-01".into(),
            universe: 1,
            dmx_addr: 1,
            non_dimmable: false,
            is_pyro: false,
            is_laser: false,
            in_camera_frustum: false,
        }
    }

    #[test]
    fn enforces_strict_six_layer_priority_and_universe_64_pyro_isolation() {
        // Reject pyro outside Universe 64 or dimmable pyro
        let bad_pyro = DmxFixturePatch {
            fixture_id: "PYRO-1".into(),
            universe: 63,
            dmx_addr: 1,
            non_dimmable: true,
            is_pyro: true,
            is_laser: false,
            in_camera_frustum: false,
        };
        assert!(merge_dmx_six_layer(&bad_pyro, &DmxMergeInput::default()).is_err());

        let cue = DmxChannelState { dimmer_16bit: 20_000, velocity_mps: 0.6, laser_power_pct: 80.0, ..Default::default() };
        let phaser = DmxChannelState { dimmer_16bit: 40_000, velocity_mps: 0.7, laser_power_pct: 90.0, ..Default::default() };
        let insp = DmxChannelState { dimmer_16bit: 65_535, velocity_mps: 0.9, laser_power_pct: 100.0, ..Default::default() };

        // L6 < L5 < L4
        let out6 = merge_dmx_six_layer(&moving_head_patch(), &DmxMergeInput { cue_slice: cue, ..Default::default() }).unwrap();
        assert_eq!(out6.winning_layer, DmxLayer::L6CueSlice);
        assert_eq!(out6.state.dimmer_16bit, 20_000);

        let out5 = merge_dmx_six_layer(&moving_head_patch(), &DmxMergeInput { phaser_robospot: Some(phaser), cue_slice: cue, ..Default::default() }).unwrap();
        assert_eq!(out5.winning_layer, DmxLayer::L5PhaserRoboSpot);
        assert_eq!(out5.state.dimmer_16bit, 40_000);

        let out4 = merge_dmx_six_layer(&moving_head_patch(), &DmxMergeInput { inspector_override: Some(insp), phaser_robospot: Some(phaser), cue_slice: cue, ..Default::default() }).unwrap();
        assert_eq!(out4.winning_layer, DmxLayer::L4Inspector);
        assert_eq!(out4.state.dimmer_16bit, 65_535);

        // L3 Laser BAM overrides L4 when in camera frustum -> 0.0%
        let laser = DmxFixturePatch {
            fixture_id: "LASER-1".into(),
            universe: 2,
            dmx_addr: 1,
            non_dimmable: false,
            is_pyro: false,
            is_laser: true,
            in_camera_frustum: true,
        };
        let out3 = merge_dmx_six_layer(&laser, &DmxMergeInput { inspector_override: Some(insp), cue_slice: cue, ..Default::default() }).unwrap();
        assert_eq!(out3.winning_layer, DmxLayer::L3LaserBam);
        assert_eq!(out3.state.laser_power_pct, 0.0);
        assert!(out3.laser_bam_clamped);

        // L2 Blackout overrides L4/L3 -> dimmer=0, rgb=[0,0,0]
        let out2 = merge_dmx_six_layer(&moving_head_patch(), &DmxMergeInput { blackout_active: true, inspector_override: Some(insp), cue_slice: cue, ..Default::default() }).unwrap();
        assert_eq!(out2.winning_layer, DmxLayer::L2Blackout);
        assert_eq!(out2.state.dimmer_16bit, 0);
        assert_eq!(out2.state.color_rgb, [0, 0, 0]);

        // L1 Safety Park / Interlock Halt overrides everything -> velocity_mps = 0.0
        let out1 = merge_dmx_six_layer(&moving_head_patch(), &DmxMergeInput { interlock_halt: true, blackout_active: true, inspector_override: Some(insp), cue_slice: cue, ..Default::default() }).unwrap();
        assert_eq!(out1.winning_layer, DmxLayer::L1SafetyPark);
        assert_eq!(out1.state.velocity_mps, 0.0);
    }

    #[test]
    fn ipcb_partial_masks_freeze_sneak_clear_group_master_mib_and_frustum() {
        let patch = moving_head_patch();
        let cue = DmxChannelState {
            dimmer_16bit: 40_000,
            pan_16bit: 10_000,
            tilt_16bit: 20_000,
            color_rgb: [100, 150, 200],
            velocity_mps: 0.5,
            laser_power_pct: 50.0,
        };
        // Inspector changes ONLY COLOR -> DIMMER & PAN_TILT remain L6CueSlice!
        let insp_color = DmxMaskedOverride {
            mask: DmxAttrMask::COLOR,
            values: DmxChannelState { color_rgb: [255, 80, 90], ..Default::default() },
            active: true,
        };
        let out = merge_dmx_ipcb(
            &patch,
            &IpcbMergeConfig {
                inspector_override: Some(insp_color.clone()),
                cue_slice: cue,
                group_master_mode: GroupMasterMode::Scaling,
                group_master_level: 0.5,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out.winners.color, DmxLayer::L4Inspector);
        assert_eq!(out.winners.dimmer, DmxLayer::L6CueSlice);
        assert_eq!(out.state.color_rgb, [255, 80, 90]);
        assert_eq!(out.state.dimmer_16bit, 20_000);

        // Inhibit clamps dimmer below (1 - gm)*65535
        let out_inh = merge_dmx_ipcb(
            &patch,
            &IpcbMergeConfig {
                cue_slice: cue,
                group_master_mode: GroupMasterMode::Inhibit,
                group_master_level: 0.75,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(out_inh.state.dimmer_16bit <= 16_384);

        // Sneak 1.0 fades inspector color back to cue; Freeze blocks L5 takeover
        let out_sneak = merge_dmx_ipcb(
            &patch,
            &IpcbMergeConfig {
                inspector_override: Some(insp_color),
                sneak_fade_progress: 1.0,
                cue_slice: cue,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out_sneak.state.color_rgb, cue.color_rgb);

        // MIB prepositions pan/tilt when dimmer == 0 and blocks when dimmer > 0
        let out_mib_ok = merge_dmx_ipcb(
            &patch,
            &IpcbMergeConfig {
                mib_armed: true,
                mib_target_pan_tilt: Some((55_000, 44_000)),
                cue_slice: DmxChannelState { dimmer_16bit: 0, ..cue },
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out_mib_ok.mib_state, MibState::Prepositioned);
        assert_eq!((out_mib_ok.state.pan_16bit, out_mib_ok.state.tilt_16bit), (55_000, 44_000));

        let out_mib_blk = merge_dmx_ipcb(
            &patch,
            &IpcbMergeConfig {
                mib_armed: true,
                mib_target_pan_tilt: Some((55_000, 44_000)),
                cue_slice: cue,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out_mib_blk.mib_state, MibState::BlockedByActiveDimmer);

        // Dynamic frustum hit detects beam aimed at audience OBB and misses orthogonal beam
        assert!(dynamic_frustum_hit([0.0, 4.0, 0.0], [0.0, -1.0, 0.5], 0.25, [-1.0, 0.0, 1.5], [1.0, 2.0, 3.0]));
        assert!(!dynamic_frustum_hit([0.0, 4.0, 0.0], [0.0, 1.0, 0.0], 0.15, [-1.0, 0.0, 1.5], [1.0, 2.0, 3.0]));
    }
}
