//! ANSI E1.31 sACN (`:5568`) `[u8; 638]` UDP packet builder & sender targeting loopback/RFC1918 LAN only.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use anyhow::{bail, ensure, Result};

use crate::dmx_engine::packer::{
    PackedUniverse, DMX_FRAME_SLOTS, MAX_LIGHTING_UNIVERSE, MIN_LIGHTING_UNIVERSE,
};
use crate::dmx_engine::PYRO_ISOLATED_UNIVERSE;

pub const SACN_PORT: u16 = 5568;
pub const SACN_PACKET_LEN: usize = 638;

/// Encodes a 638-byte ANSI E1.31 sACN Data Packet for lighting Universe `1..=63`.
pub fn encode_sacn_packet(packed: &PackedUniverse, seq: u8) -> Result<[u8; SACN_PACKET_LEN]> {
    if packed.universe == PYRO_ISOLATED_UNIVERSE {
        bail!("universe {PYRO_ISOLATED_UNIVERSE} is pyro-isolated and forbidden in sACN output");
    }
    ensure!(
        (MIN_LIGHTING_UNIVERSE..=MAX_LIGHTING_UNIVERSE).contains(&packed.universe),
        "sACN universe must be in {MIN_LIGHTING_UNIVERSE}..={MAX_LIGHTING_UNIVERSE}, got {}",
        packed.universe
    );

    let mut pkt = [0u8; SACN_PACKET_LEN];
    // Root Layer
    pkt[0..2].copy_from_slice(&0x0010u16.to_be_bytes());
    pkt[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    let root_fl: u16 = 0x7000 | ((SACN_PACKET_LEN - 16) as u16 & 0x0FFF);
    pkt[16..18].copy_from_slice(&root_fl.to_be_bytes());
    pkt[18..22].copy_from_slice(&0x0000_0004u32.to_be_bytes());
    pkt[22..38].copy_from_slice(b"LV-XR-STAGE-V018");

    // Framing Layer
    let frame_fl: u16 = 0x7000 | ((SACN_PACKET_LEN - 38) as u16 & 0x0FFF);
    pkt[38..40].copy_from_slice(&frame_fl.to_be_bytes());
    pkt[40..44].copy_from_slice(&0x0000_0002u32.to_be_bytes());
    let src_name = b"louis-vision-dmx-engine";
    pkt[44..44 + src_name.len()].copy_from_slice(src_name);
    pkt[108] = 100; // priority
    pkt[111] = seq;
    pkt[113..115].copy_from_slice(&packed.universe.to_be_bytes());

    // DMP Layer
    let dmp_fl: u16 = 0x7000 | ((SACN_PACKET_LEN - 115) as u16 & 0x0FFF);
    pkt[115..117].copy_from_slice(&dmp_fl.to_be_bytes());
    pkt[117] = 0x02;
    pkt[118] = 0xA1;
    pkt[121..123].copy_from_slice(&0x0001u16.to_be_bytes());
    pkt[123..125].copy_from_slice(&((DMX_FRAME_SLOTS + 1) as u16).to_be_bytes());
    pkt[125] = 0x00; // DMX Start Code
    pkt[126..638].copy_from_slice(&packed.slots);

    Ok(pkt)
}

/// Opt-in ANSI E1.31 Per-Address Priority (`0xDD` start code) packet.
/// MUST stay disabled by default for receivers supporting universe-priority only (prevents 0xDD flicker).
pub fn encode_sacn_pap_packet(
    universe: u16,
    priorities: &[u8; DMX_FRAME_SLOTS],
    seq: u8,
) -> Result<[u8; SACN_PACKET_LEN]> {
    let mut pkt = encode_sacn_packet(
        &PackedUniverse {
            universe,
            slots: *priorities,
        },
        seq,
    )?;
    pkt[125] = 0xDD;
    Ok(pkt)
}

/// ANSI E1.31 Universe Synchronization packet (`49` bytes, `VECTOR_ROOT_E131_EXTENDED = 0x00000008`).
pub fn encode_sacn_sync_packet(sync_universe: u16, seq: u8) -> [u8; 49] {
    let mut pkt = [0u8; 49];
    pkt[0..2].copy_from_slice(&0x0010u16.to_be_bytes());
    pkt[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    let root_fl: u16 = 0x7000 | ((49 - 16) as u16 & 0x0FFF);
    pkt[16..18].copy_from_slice(&root_fl.to_be_bytes());
    pkt[18..22].copy_from_slice(&0x0000_0008u32.to_be_bytes());
    pkt[22..38].copy_from_slice(b"LV-XR-STAGE-V021");
    let frame_fl: u16 = 0x7000 | ((49 - 38) as u16 & 0x0FFF);
    pkt[38..40].copy_from_slice(&frame_fl.to_be_bytes());
    pkt[40..44].copy_from_slice(&0x0000_0001u32.to_be_bytes());
    pkt[44] = seq;
    pkt[45..47].copy_from_slice(&sync_universe.to_be_bytes());
    pkt
}

/// Stretches single-frame 60 Hz strobe/bump triggers to `>= 25 ms` (minimum hold window)
/// so 44.10 Hz physical DMX512-A gateways capture 100% of one-shot flashes without aliasing loss.
#[derive(Clone, Debug)]
pub struct DmxPulseStretcher {
    pub min_hold_ms: u32,
    pub rdm_locked: bool,
    remaining_ms: [u32; DMX_FRAME_SLOTS],
    latched_val: [u8; DMX_FRAME_SLOTS],
}

impl Default for DmxPulseStretcher {
    fn default() -> Self {
        Self::new(25)
    }
}

impl DmxPulseStretcher {
    pub fn new(min_hold_ms: u32) -> Self {
        Self {
            min_hold_ms: min_hold_ms.max(25),
            rdm_locked: true,
            remaining_ms: [0; DMX_FRAME_SLOTS],
            latched_val: [0; DMX_FRAME_SLOTS],
        }
    }

    pub fn trigger_pulse(&mut self, ch_1idx: u16, value: u8) {
        if (1..=512).contains(&ch_1idx) && value > 0 {
            let idx = (ch_1idx - 1) as usize;
            self.latched_val[idx] = value;
            self.remaining_ms[idx] = self.min_hold_ms;
        }
    }

    pub fn apply_step(&mut self, slots: &mut [u8; DMX_FRAME_SLOTS], dt_ms: u32) {
        for i in 0..DMX_FRAME_SLOTS {
            if self.remaining_ms[i] > 0 {
                slots[i] = slots[i].max(self.latched_val[i]);
                self.remaining_ms[i] = self.remaining_ms[i].saturating_sub(dt_ms);
                if self.remaining_ms[i] == 0 {
                    self.latched_val[i] = 0;
                }
            }
        }
    }
}

pub struct SacnUdpSender {
    socket: UdpSocket,
    target: SocketAddr,
    seq_by_universe: HashMap<u16, u8>,
    sync_seq: u8,
    pub enable_pap_0xdd: bool,
}

impl SacnUdpSender {
    pub fn bind(target: SocketAddr) -> Result<Self> {
        let valid_target = crate::validate_local_socket(target, "sACN UDP target")?;
        let bind_addr = match valid_target.ip() {
            IpAddr::V4(ip) if ip.is_loopback() => SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            IpAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
            IpAddr::V6(ip) if ip.is_loopback() => SocketAddr::from((Ipv6Addr::LOCALHOST, 0)),
            IpAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        };
        let socket = UdpSocket::bind(bind_addr)?;
        Ok(Self {
            socket,
            target: valid_target,
            seq_by_universe: HashMap::new(),
            sync_seq: 0,
            enable_pap_0xdd: false,
        })
    }

    pub fn send_universe(&mut self, packed: &PackedUniverse) -> Result<usize> {
        let entry = self.seq_by_universe.entry(packed.universe).or_insert(0);
        let pkt = encode_sacn_packet(packed, *entry)?;
        *entry = entry.wrapping_add(1);
        Ok(self.socket.send_to(&pkt, self.target)?)
    }

    pub fn send_pap_if_enabled(
        &mut self,
        universe: u16,
        priorities: &[u8; DMX_FRAME_SLOTS],
    ) -> Result<usize> {
        if !self.enable_pap_0xdd {
            return Ok(0);
        }
        let entry = self.seq_by_universe.entry(universe).or_insert(0);
        let pkt = encode_sacn_pap_packet(universe, priorities, *entry)?;
        *entry = entry.wrapping_add(1);
        Ok(self.socket.send_to(&pkt, self.target)?)
    }

    pub fn send_sync(&mut self, sync_universe: u16) -> Result<usize> {
        let pkt = encode_sacn_sync_packet(sync_universe, self.sync_seq);
        self.sync_seq = self.sync_seq.wrapping_add(1);
        Ok(self.socket.send_to(&pkt, self.target)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sacn_loopback_638_roundtrip_and_guards() {
        assert!(SacnUdpSender::bind("8.8.8.8:5568".parse().unwrap()).is_err());

        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let rx_addr = rx.local_addr().unwrap();
        let mut sender = SacnUdpSender::bind(rx_addr).unwrap();

        let bad_u64 = PackedUniverse { universe: 64, slots: [0; 512] };
        assert!(sender.send_universe(&bad_u64).is_err());

        let mut slots = [0u8; 512];
        slots[0] = 0xFE;
        slots[1] = 0x12;
        let ok_u1 = PackedUniverse { universe: 1, slots };
        let sent = sender.send_universe(&ok_u1).unwrap();
        assert_eq!(sent, SACN_PACKET_LEN);

        let mut buf = [0u8; 700];
        let (n, _) = rx.recv_from(&mut buf).unwrap();
        assert_eq!(n, SACN_PACKET_LEN);
        assert_eq!(&buf[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(u16::from_be_bytes([buf[113], buf[114]]), 1);
        assert_eq!(buf[126], 0xFE);
        assert_eq!(buf[127], 0x12);
    }
}
