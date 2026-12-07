//! 16-bit Coarse/Fine DMX512 slot packer for lighting Universes `1..=63`.
//!
//! Strictly enforces `PYRO_ISOLATED_UNIVERSE` (Universe 64) exclusion so optical
//! dimmer frames never carry or overlap non-dimmable pyro safety slots.

use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};

use super::{DmxChannelState, DmxFixturePatch, PYRO_ISOLATED_UNIVERSE};

pub const MIN_LIGHTING_UNIVERSE: u16 = 1;
pub const MAX_LIGHTING_UNIVERSE: u16 = 63;
pub const DMX_FRAME_SLOTS: usize = 512;
pub const FIXTURE_SLOT_FOOTPRINT: usize = 9; // Dim H/L, Pan H/L, Tilt H/L, R, G, B

#[inline]
pub fn split_u16_msb_lsb(v: u16) -> (u8, u8) {
    ((v >> 8) as u8, (v & 0xFF) as u8)
}

#[inline]
pub fn join_msb_lsb_u16(coarse: u8, fine: u8) -> u16 {
    ((coarse as u16) << 8) | (fine as u16)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackedUniverse {
    pub universe: u16,
    #[serde(with = "serde_slots")]
    pub slots: [u8; DMX_FRAME_SLOTS],
}

mod serde_slots {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(slots: &[u8; 512], s: S) -> Result<S::Ok, S::Error> {
        slots.as_slice().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 512], D::Error> {
        let v = Vec::<u8>::deserialize(d)?;
        v.try_into()
            .map_err(|_| serde::de::Error::custom("expected 512 DMX slots"))
    }
}

/// Packs 16-bit Coarse/Fine lighting fixtures onto a single 512-byte DMX universe frame.
/// Rejects Universe 0, Universe 64 (`PYRO_ISOLATED_UNIVERSE`), Universe > 63, or pyro fixtures.
pub fn pack_universe_16bit(
    universe: u16,
    entries: &[(DmxFixturePatch, DmxChannelState)],
) -> Result<PackedUniverse> {
    if universe == PYRO_ISOLATED_UNIVERSE {
        bail!("universe {PYRO_ISOLATED_UNIVERSE} is isolated for non-dimmable pyro only");
    }
    ensure!(
        (MIN_LIGHTING_UNIVERSE..=MAX_LIGHTING_UNIVERSE).contains(&universe),
        "DMX lighting universe must be in {MIN_LIGHTING_UNIVERSE}..={MAX_LIGHTING_UNIVERSE}, got {universe}"
    );

    let mut slots = [0u8; DMX_FRAME_SLOTS];
    for (patch, ch) in entries {
        patch.validate()?;
        ensure!(
            !patch.is_pyro,
            "pyro fixture '{}' cannot be packed into dimmer universe {universe}",
            patch.fixture_id
        );
        ensure!(
            patch.universe == universe,
            "fixture '{}' belongs to universe {}, not {universe}",
            patch.fixture_id,
            patch.universe
        );
        let base = (patch.dmx_addr - 1) as usize;
        ensure!(
            base + FIXTURE_SLOT_FOOTPRINT <= DMX_FRAME_SLOTS,
            "fixture '{}' at dmx_addr {} overflows 512-slot DMX frame",
            patch.fixture_id,
            patch.dmx_addr
        );
        let dim = if patch.non_dimmable { 0 } else { ch.dimmer_16bit };
        let (dim_hi, dim_lo) = split_u16_msb_lsb(dim);
        let (pan_hi, pan_lo) = split_u16_msb_lsb(ch.pan_16bit);
        let (tilt_hi, tilt_lo) = split_u16_msb_lsb(ch.tilt_16bit);
        slots[base] = dim_hi;
        slots[base + 1] = dim_lo;
        slots[base + 2] = pan_hi;
        slots[base + 3] = pan_lo;
        slots[base + 4] = tilt_hi;
        slots[base + 5] = tilt_lo;
        slots[base + 6] = ch.color_rgb[0];
        slots[base + 7] = ch.color_rgb[1];
        slots[base + 8] = ch.color_rgb[2];
    }

    Ok(PackedUniverse { universe, slots })
}

/// Supported fixture GDTF/DMX personality profiles inside [`PinnedFixtureProfileLut`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureProfileKind {
    Generic9Ch,
    /// Martin MAC Viper XIP 54-ch mode: Ch1 Shutter (open 20..=49), CMY+CTO subtractive color, Ch47 Control Guard (blocks 10..=18 reset).
    MacViperXip54Ch,
    /// GLP JDC1 68-ch SPix mode: multi-cell LED plate + strobe shutter.
    GlpJdc1_68Ch,
}

impl FixtureProfileKind {
    pub const fn footprint(self) -> usize {
        match self {
            Self::Generic9Ch => 9,
            Self::MacViperXip54Ch => 54,
            Self::GlpJdc1_68Ch => 68,
        }
    }
}

/// Static arena LUT keeping pinned live DMX profile curve tables within 160 KiB (`0` runtime heap allocs).
#[derive(Clone, Debug)]
pub struct PinnedFixtureProfileLut {
    /// 256-entry cubic DMX response curves for 8-bit attributes across 4 curve banks (1 KiB).
    pub cubic_lut_u8: [[u8; 256]; 4],
    /// Pre-computed 4096-entry 16-bit dimmer linearization table (8 KiB).
    pub dimmer_16_lut: [u16; 4096],
    /// Protected control slot reset block ranges `(channel_1idx, reset_lo, reset_hi)`.
    pub control_reset_guard: (u16, u8, u8),
}

impl Default for PinnedFixtureProfileLut {
    fn default() -> Self {
        Self::new_static()
    }
}

impl PinnedFixtureProfileLut {
    pub const MAX_STATIC_BYTES: usize = 160 * 1024;

    pub fn new_static() -> Self {
        let mut cubic_lut_u8 = [[0u8; 256]; 4];
        for i in 0..256 {
            let t = i as f32 / 255.0;
            cubic_lut_u8[0][i] = i as u8;
            cubic_lut_u8[1][i] = ((t * t * (3.0 - 2.0 * t)) * 255.0).round() as u8;
            cubic_lut_u8[2][i] = ((t * t * t) * 255.0).round() as u8;
            cubic_lut_u8[3][i] = ((1.0 - (1.0 - t).powi(3)) * 255.0).round() as u8;
        }
        let mut dimmer_16_lut = [0u16; 4096];
        for (idx, slot) in dimmer_16_lut.iter_mut().enumerate() {
            let t = idx as f32 / 4095.0;
            *slot = ((t * t) * 65535.0).round() as u16;
        }
        Self {
            cubic_lut_u8,
            dimmer_16_lut,
            control_reset_guard: (47, 10, 18), // Ch 47 MAC Viper Control Reset range 010..=018
        }
    }

    #[inline]
    pub fn memory_bytes() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Convert linear additive `[R, G, B]` (`0..=255`) into subtractive `[Cyan, Magenta, Yellow, CTO]` without color inversion.
#[inline]
pub fn linear_rgb_to_cmy_cto(rgb: [u8; 3]) -> [u8; 4] {
    let c = 255 - rgb[0];
    let m = 255 - rgb[1];
    let y = 255 - rgb[2];
    let warmth = rgb[0].saturating_sub(rgb[2]) / 2;
    [c, m, y, warmth]
}

/// Verify no two patched fixtures overlap within the 512-slot DMX frame.
pub fn ensure_no_slot_overlap(entries: &[(DmxFixturePatch, FixtureProfileKind)]) -> Result<()> {
    let mut owner: [Option<usize>; DMX_FRAME_SLOTS] = [None; DMX_FRAME_SLOTS];
    for (idx, (patch, kind)) in entries.iter().enumerate() {
        patch.validate()?;
        let base = (patch.dmx_addr - 1) as usize;
        let len = kind.footprint();
        ensure!(
            base + len <= DMX_FRAME_SLOTS,
            "fixture '{}' ({len}ch) at {} overflows 512 slots",
            patch.fixture_id,
            patch.dmx_addr
        );
        for slot in base..base + len {
            if let Some(prev) = owner[slot] {
                bail!(
                    "DMX slot {} overlap between '{}' and '{}'",
                    slot + 1,
                    entries[prev].0.fixture_id,
                    patch.fixture_id
                );
            }
            owner[slot] = Some(idx);
        }
    }
    Ok(())
}

/// Pack a variable-profile DMX universe (`Generic9Ch`, `MacViperXip54Ch`, `GlpJdc1_68Ch`)
/// enforcing subtractive CMY, open shutter range `020..=049` when lit, and Ch 47 Control reset guard (`010..=018`).
pub fn pack_profile_universe(
    universe: u16,
    lut: &PinnedFixtureProfileLut,
    entries: &[(DmxFixturePatch, FixtureProfileKind, DmxChannelState, u8)],
) -> Result<PackedUniverse> {
    if universe == PYRO_ISOLATED_UNIVERSE {
        bail!("universe {PYRO_ISOLATED_UNIVERSE} is isolated for non-dimmable pyro only");
    }
    ensure!(
        (MIN_LIGHTING_UNIVERSE..=MAX_LIGHTING_UNIVERSE).contains(&universe),
        "DMX lighting universe must be in {MIN_LIGHTING_UNIVERSE}..={MAX_LIGHTING_UNIVERSE}, got {universe}"
    );
    let overlap_check: Vec<(DmxFixturePatch, FixtureProfileKind)> =
        entries.iter().map(|(p, k, _, _)| (p.clone(), *k)).collect();
    ensure_no_slot_overlap(&overlap_check)?;

    let mut slots = [0u8; DMX_FRAME_SLOTS];
    for (patch, kind, ch, req_ctrl) in entries {
        ensure!(!patch.is_pyro, "pyro fixture '{}' forbidden in lighting universe", patch.fixture_id);
        ensure!(patch.universe == universe, "fixture '{}' universe mismatch", patch.fixture_id);
        let base = (patch.dmx_addr - 1) as usize;
        let dim = if patch.non_dimmable { 0 } else { ch.dimmer_16bit };
        let (dim_hi, dim_lo) = split_u16_msb_lsb(dim);
        let (pan_hi, pan_lo) = split_u16_msb_lsb(ch.pan_16bit);
        let (tilt_hi, tilt_lo) = split_u16_msb_lsb(ch.tilt_16bit);

        match kind {
            FixtureProfileKind::Generic9Ch => {
                slots[base..base + 9].copy_from_slice(&[
                    dim_hi, dim_lo, pan_hi, pan_lo, tilt_hi, tilt_lo,
                    ch.color_rgb[0], ch.color_rgb[1], ch.color_rgb[2],
                ]);
            }
            FixtureProfileKind::MacViperXip54Ch => {
                // Ch 1 (offset 0): Shutter -> Open in 20..=49 when dimmer > 0, closed (0) on blackout
                slots[base] = if dim > 0 { 32 } else { 0 };
                // Ch 2..3: Dimmer 16-bit
                slots[base + 1] = dim_hi;
                slots[base + 2] = dim_lo;
                // Ch 4..7: Subtractive CMY + CTO
                let cmy = linear_rgb_to_cmy_cto(ch.color_rgb);
                slots[base + 3] = lut.cubic_lut_u8[0][cmy[0] as usize];
                slots[base + 4] = lut.cubic_lut_u8[0][cmy[1] as usize];
                slots[base + 5] = lut.cubic_lut_u8[0][cmy[2] as usize];
                slots[base + 6] = cmy[3];
                // Ch 39..42 (offsets 38..41): Pan/Tilt 16-bit
                slots[base + 38] = pan_hi;
                slots[base + 39] = pan_lo;
                slots[base + 40] = tilt_hi;
                slots[base + 41] = tilt_lo;
                // Ch 47 (offset 46): Control slot guarded against reset values 10..=18
                let (ctrl_ch, reset_lo, reset_hi) = lut.control_reset_guard;
                let ctrl_off = (ctrl_ch as usize).saturating_sub(1);
                let safe_ctrl = if (reset_lo..=reset_hi).contains(req_ctrl) { 0 } else { *req_ctrl };
                slots[base + ctrl_off] = safe_ctrl;
            }
            FixtureProfileKind::GlpJdc1_68Ch => {
                slots[base] = pan_hi;
                slots[base + 1] = tilt_hi;
                slots[base + 2] = dim_hi;
                slots[base + 3] = dim_lo;
                slots[base + 4] = if dim > 0 { 32 } else { 0 };
                // Multi-pixel RGB plate cells starting at offset 8
                for cell in 0..12 {
                    let off = base + 8 + cell * 3;
                    if off + 2 < base + 68 {
                        slots[off] = ch.color_rgb[0];
                        slots[off + 1] = ch.color_rgb[1];
                        slots[off + 2] = ch.color_rgb[2];
                    }
                }
            }
        }
    }
    Ok(PackedUniverse { universe, slots })
}

/// Build an emergency-guarded Universe 64 pyro frame where slots `179..=229` (arming window)
/// are forced to `0x00` whenever `safety_park_or_blackout` is true.
pub fn pack_pyro_u64_safe_frame(armed_slots: &[(u16, u8)], safety_park_or_blackout: bool) -> PackedUniverse {
    let mut slots = [0u8; DMX_FRAME_SLOTS];
    if !safety_park_or_blackout {
        for &(ch, val) in armed_slots {
            if (1..=512).contains(&ch) {
                slots[(ch - 1) as usize] = val;
            }
        }
    } else {
        for ch in 179u16..=229 {
            slots[(ch - 1) as usize] = 0x00;
        }
    }
    PackedUniverse {
        universe: PYRO_ISOLATED_UNIVERSE,
        slots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wash_patch(addr: u16) -> DmxFixturePatch {
        DmxFixturePatch {
            fixture_id: "wash_01".into(),
            universe: 1,
            dmx_addr: addr,
            non_dimmable: false,
            is_pyro: false,
            is_laser: false,
            in_camera_frustum: false,
        }
    }

    #[test]
    fn packs_16bit_msb_lsb_cleanly_and_blocks_universe_64() {
        let ch = DmxChannelState {
            dimmer_16bit: 0xABCD,
            pan_16bit: 0x1234,
            tilt_16bit: 0x5678,
            color_rgb: [12, 34, 56],
            velocity_mps: 0.4,
            laser_power_pct: 0.0,
        };
        let frame = pack_universe_16bit(1, &[(wash_patch(1), ch)]).unwrap();
        assert_eq!(join_msb_lsb_u16(frame.slots[0], frame.slots[1]), 0xABCD);
        assert_eq!(join_msb_lsb_u16(frame.slots[2], frame.slots[3]), 0x1234);
        assert_eq!(join_msb_lsb_u16(frame.slots[4], frame.slots[5]), 0x5678);
        assert_eq!(&frame.slots[6..9], &[12, 34, 56]);

        assert!(pack_universe_16bit(64, &[]).is_err(), "Universe 64 must be rejected by dimmer packer");
        assert!(pack_universe_16bit(0, &[]).is_err(), "Universe 0 invalid");
        assert!(pack_universe_16bit(65, &[]).is_err(), "Universe > 64 rejected");
    }
}
