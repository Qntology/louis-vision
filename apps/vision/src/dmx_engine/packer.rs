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
