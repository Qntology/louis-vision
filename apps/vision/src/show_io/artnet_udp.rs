//! Art-Net 4 (`:6454`) `[u8; 530]` ArtDmx UDP packet builder & sender targeting loopback/RFC1918 LAN only.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use anyhow::{bail, ensure, Result};

use crate::dmx_engine::packer::{
    PackedUniverse, DMX_FRAME_SLOTS, MAX_LIGHTING_UNIVERSE, MIN_LIGHTING_UNIVERSE,
};
use crate::dmx_engine::PYRO_ISOLATED_UNIVERSE;

pub const ARTNET_PORT: u16 = 6454;
pub const ARTNET_PACKET_LEN: usize = 530;

/// Encodes a 530-byte Art-Net 4 ArtDmx packet (`"Art-Net\0"`, OpCode `0x5000` LE, ProtVer `14`).
pub fn encode_artdmx_packet(packed: &PackedUniverse, seq: u8) -> Result<[u8; ARTNET_PACKET_LEN]> {
    if packed.universe == PYRO_ISOLATED_UNIVERSE {
        bail!("universe {PYRO_ISOLATED_UNIVERSE} is pyro-isolated and forbidden in Art-Net output");
    }
    ensure!(
        (MIN_LIGHTING_UNIVERSE..=MAX_LIGHTING_UNIVERSE).contains(&packed.universe),
        "Art-Net universe must be in {MIN_LIGHTING_UNIVERSE}..={MAX_LIGHTING_UNIVERSE}, got {}",
        packed.universe
    );

    let mut pkt = [0u8; ARTNET_PACKET_LEN];
    pkt[0..8].copy_from_slice(b"Art-Net\0");
    pkt[8..10].copy_from_slice(&0x5000u16.to_le_bytes()); // OpDmx LE
    pkt[10..12].copy_from_slice(&14u16.to_be_bytes()); // ProtVer 14 BE
    pkt[12] = seq.max(1);
    pkt[13] = 0; // Physical port 0
    // Art-Net 4 wire Port-Address is 0-indexed (Universe 1 -> 0x0000, Universe 2 -> 0x0001)
    let wire_port_addr = packed.universe.saturating_sub(1);
    pkt[14..16].copy_from_slice(&wire_port_addr.to_le_bytes()); // SubUni / Net
    pkt[16..18].copy_from_slice(&(DMX_FRAME_SLOTS as u16).to_be_bytes()); // Length 512 BE
    pkt[18..530].copy_from_slice(&packed.slots);

    Ok(pkt)
}

/// Encodes a 14-byte Art-Net 4 `ArtSync` packet (`OpSync = 0x5200` LE, `ProtVer = 14` BE)
/// so multi-universe gateways latch all DMX frames synchronously without visual tearing.
pub fn encode_artsync_packet() -> [u8; 14] {
    let mut pkt = [0u8; 14];
    pkt[0..8].copy_from_slice(b"Art-Net\0");
    pkt[8..10].copy_from_slice(&0x5200u16.to_le_bytes());
    pkt[10..12].copy_from_slice(&14u16.to_be_bytes());
    pkt
}

pub struct ArtnetUdpSender {
    socket: UdpSocket,
    target: SocketAddr,
    seq: u8,
}

impl ArtnetUdpSender {
    pub fn bind(target: SocketAddr) -> Result<Self> {
        let valid_target = crate::validate_local_socket(target, "Art-Net UDP target")?;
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
            seq: 1,
        })
    }

    pub fn send_universe(&mut self, packed: &PackedUniverse) -> Result<usize> {
        let pkt = encode_artdmx_packet(packed, self.seq)?;
        self.seq = if self.seq == u8::MAX { 1 } else { self.seq + 1 };
        Ok(self.socket.send_to(&pkt, self.target)?)
    }

    pub fn send_sync(&mut self) -> Result<usize> {
        let pkt = encode_artsync_packet();
        Ok(self.socket.send_to(&pkt, self.target)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artnet_loopback_530_roundtrip_and_guards() {
        assert!(ArtnetUdpSender::bind("1.1.1.1:6454".parse().unwrap()).is_err());

        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let rx_addr = rx.local_addr().unwrap();
        let mut sender = ArtnetUdpSender::bind(rx_addr).unwrap();

        let bad_u64 = PackedUniverse { universe: 64, slots: [0; 512] };
        assert!(sender.send_universe(&bad_u64).is_err());

        let mut slots = [0u8; 512];
        slots[0] = 0xAA;
        slots[6] = 255;
        let ok_u2 = PackedUniverse { universe: 2, slots };
        let sent = sender.send_universe(&ok_u2).unwrap();
        assert_eq!(sent, ARTNET_PACKET_LEN);

        let mut buf = [0u8; 600];
        let (n, _) = rx.recv_from(&mut buf).unwrap();
        assert_eq!(n, ARTNET_PACKET_LEN);
        assert_eq!(&buf[0..8], b"Art-Net\0");
        assert_eq!(u16::from_le_bytes([buf[8], buf[9]]), 0x5000);
        assert_eq!(u16::from_be_bytes([buf[10], buf[11]]), 14);
        assert_eq!(u16::from_le_bytes([buf[14], buf[15]]), 1);
        assert_eq!(buf[18], 0xAA);
        assert_eq!(buf[24], 255);
    }
}
