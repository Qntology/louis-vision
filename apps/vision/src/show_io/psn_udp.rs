//! PosiStageNet (PSN v2.02) UDP tracker bridge (`236.10.10.10:56565` / loopback / RFC1918 LAN).
//!
//! Strictly enforces Rule 5 network isolation: accepts loopback (`127.0.0.1`/`::1`), RFC1918 private LAN,
//! and the scoped PSN multicast group `236.10.10.10`, rejecting all public WAN destinations.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};

pub const PSN_MULTICAST_IPV4: Ipv4Addr = Ipv4Addr::new(236, 10, 10, 10);
pub const PSN_PORT: u16 = 56565;

const PSN_DATA_PACKET_ID: u16 = 0x6755;
const PSN_DATA_HEADER_ID: u16 = 0x0000;
const PSN_DATA_TRACKER_LIST_ID: u16 = 0x0001;
const PSN_DATA_TRACKER_POS_ID: u16 = 0x0000;
const PSN_DATA_TRACKER_SPEED_ID: u16 = 0x0001;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PsnTrackerSample {
    pub tracker_id: u16,
    pub pos_m: [f32; 3],
    pub vel_mps: [f32; 3],
}

fn write_chunk_header(buf: &mut Vec<u8>, id: u16, data_len: u16, has_subchunks: bool) {
    let flags_len = (data_len & 0x7FFF) | if has_subchunks { 0x8000 } else { 0 };
    buf.extend_from_slice(&id.to_le_bytes());
    buf.extend_from_slice(&flags_len.to_le_bytes());
}

/// Encode a PSN v2.02 `PSN_DATA_PACKET` containing 3D tracker positions and velocities.
pub fn encode_psn_data_packet(timestamp_us: u64, frame_id: u8, trackers: &[PsnTrackerSample]) -> Vec<u8> {
    let mut header_payload = Vec::with_capacity(12);
    header_payload.extend_from_slice(&timestamp_us.to_le_bytes());
    header_payload.push(2);
    header_payload.push(2);
    header_payload.push(frame_id);
    header_payload.push(1);

    let mut list_payload = Vec::with_capacity(trackers.len() * 36);
    for t in trackers {
        let mut tracker_body = Vec::with_capacity(32);
        write_chunk_header(&mut tracker_body, PSN_DATA_TRACKER_POS_ID, 12, false);
        for v in t.pos_m {
            tracker_body.extend_from_slice(&v.to_le_bytes());
        }
        write_chunk_header(&mut tracker_body, PSN_DATA_TRACKER_SPEED_ID, 12, false);
        for v in t.vel_mps {
            tracker_body.extend_from_slice(&v.to_le_bytes());
        }
        write_chunk_header(&mut list_payload, t.tracker_id, tracker_body.len() as u16, true);
        list_payload.extend_from_slice(&tracker_body);
    }

    let mut root_body = Vec::with_capacity(4 + header_payload.len() + 4 + list_payload.len());
    write_chunk_header(&mut root_body, PSN_DATA_HEADER_ID, header_payload.len() as u16, false);
    root_body.extend_from_slice(&header_payload);
    write_chunk_header(&mut root_body, PSN_DATA_TRACKER_LIST_ID, list_payload.len() as u16, true);
    root_body.extend_from_slice(&list_payload);

    let mut pkt = Vec::with_capacity(4 + root_body.len());
    write_chunk_header(&mut pkt, PSN_DATA_PACKET_ID, root_body.len() as u16, true);
    pkt.extend_from_slice(&root_body);
    pkt
}

/// Decode a PSN v2.02 `PSN_DATA_PACKET` back into `(timestamp_us, frame_id, trackers)`.
pub fn decode_psn_data_packet(bytes: &[u8]) -> Result<(u64, u8, Vec<PsnTrackerSample>)> {
    ensure!(bytes.len() >= 4, "PSN packet too short");
    let root_id = u16::from_le_bytes([bytes[0], bytes[1]]);
    ensure!(root_id == PSN_DATA_PACKET_ID, "unexpected PSN packet id 0x{root_id:04X}");
    let root_len = (u16::from_le_bytes([bytes[2], bytes[3]]) & 0x7FFF) as usize;
    ensure!(bytes.len() >= 4 + root_len, "truncated PSN root chunk");

    let mut off = 4usize;
    let end = 4 + root_len;
    let mut timestamp_us = 0u64;
    let mut frame_id = 0u8;
    let mut trackers = Vec::new();

    while off + 4 <= end {
        let cid = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
        let clen = (u16::from_le_bytes([bytes[off + 2], bytes[off + 3]]) & 0x7FFF) as usize;
        off += 4;
        ensure!(off + clen <= end, "truncated PSN chunk 0x{cid:04X}");
        let chunk = &bytes[off..off + clen];
        off += clen;

        if cid == PSN_DATA_HEADER_ID && chunk.len() >= 12 {
            timestamp_us = u64::from_le_bytes(chunk[0..8].try_into().unwrap());
            frame_id = chunk[10];
        } else if cid == PSN_DATA_TRACKER_LIST_ID {
            let mut toff = 0usize;
            while toff + 4 <= chunk.len() {
                let tid = u16::from_le_bytes([chunk[toff], chunk[toff + 1]]);
                let tlen = (u16::from_le_bytes([chunk[toff + 2], chunk[toff + 3]]) & 0x7FFF) as usize;
                toff += 4;
                ensure!(toff + tlen <= chunk.len(), "truncated PSN tracker {tid}");
                let tbody = &chunk[toff..toff + tlen];
                toff += tlen;

                let mut pos_m = [0.0f32; 3];
                let mut vel_mps = [0.0f32; 3];
                let mut soff = 0usize;
                while soff + 4 <= tbody.len() {
                    let sid = u16::from_le_bytes([tbody[soff], tbody[soff + 1]]);
                    let slen = (u16::from_le_bytes([tbody[soff + 2], tbody[soff + 3]]) & 0x7FFF) as usize;
                    soff += 4;
                    if soff + slen <= tbody.len() && slen >= 12 {
                        let v = [
                            f32::from_le_bytes(tbody[soff..soff + 4].try_into().unwrap()),
                            f32::from_le_bytes(tbody[soff + 4..soff + 8].try_into().unwrap()),
                            f32::from_le_bytes(tbody[soff + 8..soff + 12].try_into().unwrap()),
                        ];
                        if sid == PSN_DATA_TRACKER_POS_ID {
                            pos_m = v;
                        } else if sid == PSN_DATA_TRACKER_SPEED_ID {
                            vel_mps = v;
                        }
                    }
                    soff += slen;
                }
                trackers.push(PsnTrackerSample {
                    tracker_id: tid,
                    pos_m,
                    vel_mps,
                });
            }
        }
    }
    Ok((timestamp_us, frame_id, trackers))
}

fn validate_psn_target(addr: SocketAddr) -> Result<SocketAddr> {
    if addr.ip() == IpAddr::V4(PSN_MULTICAST_IPV4) {
        return Ok(addr);
    }
    crate::validate_local_socket(addr, "PSN UDP target").map_err(|_| {
        anyhow::anyhow!("PSN UDP target rejects non-local/non-PSN WAN address {addr}")
    })
}

pub struct PsnUdpSender {
    socket: UdpSocket,
    target: SocketAddr,
    frame_id: u8,
}

impl PsnUdpSender {
    pub fn bind(target: SocketAddr) -> Result<Self> {
        let valid = validate_psn_target(target)?;
        let bind_addr = match valid.ip() {
            IpAddr::V4(ip) if ip.is_loopback() => SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            IpAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
            IpAddr::V6(ip) if ip.is_loopback() => SocketAddr::from((Ipv6Addr::LOCALHOST, 0)),
            IpAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        };
        let socket = UdpSocket::bind(bind_addr)?;
        if valid.ip() == IpAddr::V4(PSN_MULTICAST_IPV4) {
            let _ = socket.set_multicast_ttl_v4(1);
        }
        Ok(Self {
            socket,
            target: valid,
            frame_id: 0,
        })
    }

    pub fn send_trackers(&mut self, timestamp_us: u64, trackers: &[PsnTrackerSample]) -> Result<usize> {
        if trackers.is_empty() {
            bail!("PSN tracker list must not be empty");
        }
        let pkt = encode_psn_data_packet(timestamp_us, self.frame_id, trackers);
        self.frame_id = self.frame_id.wrapping_add(1);
        Ok(self.socket.send_to(&pkt, self.target)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psn_loopback_roundtrip_and_wan_rejection() {
        assert!(PsnUdpSender::bind("8.8.8.8:56565".parse().unwrap()).is_err());

        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let rx_addr = rx.local_addr().unwrap();
        let mut tx = PsnUdpSender::bind(rx_addr).unwrap();
        let sample = PsnTrackerSample {
            tracker_id: 7,
            pos_m: [1.25, 0.9, -2.4],
            vel_mps: [0.3, 0.0, -0.5],
        };
        let n_sent = tx.send_trackers(123_456, &[sample]).unwrap();
        let mut buf = [0u8; 512];
        let (n_recv, _) = rx.recv_from(&mut buf).unwrap();
        assert_eq!(n_sent, n_recv);

        let (ts, _fid, decoded) = decode_psn_data_packet(&buf[..n_recv]).unwrap();
        assert_eq!(ts, 123_456);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].tracker_id, 7);
        assert!((decoded[0].pos_m[0] - 1.25).abs() < 1e-5);
        assert!((decoded[0].vel_mps[2] + 0.5).abs() < 1e-5);
    }
}
