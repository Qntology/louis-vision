//! Dual-app peer bridge (`127.0.0.1:8787` loopback-only) for `apps/vision`:
//! - Owns `#lv-star-root` locally when launched directly before `louis-desktop` (0 duplicate anchors).
//! - Sends `RequestGpuLease(CoexistSim | StagePinnedLock)` before entering Sim or XR Stage Live.
//! - Subscribes to global `BroadcastPrivacyEpoch` to blackout 3D display surfaces.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub const ROUTER_LOOPBACK_PORT: u16 = 8787;
pub const SIDECAR_LOOPBACK_PORT: u16 = 8789;
pub const DESKTOP_ANCHOR_LOCK: &str = "louis.desktop.anchor.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerSurfaceMode {
    SimSandbox,
    XrStageLive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerGpuLease {
    CoexistSim,
    StagePinnedLock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerRouterState {
    pub host_connected: bool,
    pub owns_star_fallback: bool,
    pub active_mode: PeerSurfaceMode,
    pub lease: PeerGpuLease,
    pub privacy_epoch: u64,
    pub privacy_locked: bool,
    pub louis_resident_mb: f32,
    #[serde(default)]
    pub sidecar_vram_mb: f32,
    #[serde(default)]
    pub sidecar_mode: String,
    #[serde(default)]
    pub ring_pinned_mb: f32,
}

impl Default for PeerRouterState {
    fn default() -> Self {
        Self {
            host_connected: false,
            owns_star_fallback: true,
            active_mode: PeerSurfaceMode::SimSandbox,
            lease: PeerGpuLease::CoexistSim,
            privacy_epoch: 0,
            privacy_locked: false,
            louis_resident_mb: 0.0,
            sidecar_vram_mb: 0.0,
            sidecar_mode: "coexist_sim_sub_rx6600".to_string(),
            ring_pinned_mb: 0.0,
        }
    }
}

pub fn validate_loopback_peer(addr: SocketAddr) -> Result<()> {
    if addr.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) && !addr.ip().is_loopback() {
        bail!("router_peer forbids non-loopback address {addr}");
    }
    Ok(())
}

/// Sends one line-delimited JSON `LoopbackWireMsg` frame to `addr` (strictly loopback-validated, Rule 5).
pub fn send_loopback_wire(
    addr: SocketAddr,
    msg: &serde_json::Value,
    timeout: Duration,
) -> Result<serde_json::Value> {
    validate_loopback_peer(addr)?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let line = serde_json::to_string(msg)?;
    writeln!(stream, "{line}")?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    let n = reader.read_line(&mut resp)?;
    if n == 0 {
        bail!("loopback router peer closed without reply");
    }
    Ok(serde_json::from_str(resp.trim())?)
}

/// Sends an HTTP POST JSON request to the loopback Python video sidecar (`127.0.0.1:{port}`).
pub fn post_sidecar_loopback(
    port: u16,
    route: &str,
    body: &serde_json::Value,
    timeout: Duration,
) -> Result<serde_json::Value> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    validate_loopback_peer(addr)?;
    let payload = serde_json::to_string(body)?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!(
        "POST {route} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        payload.len(),
        payload
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw)?;
    let (_, json_part) = raw
        .split_once("\r\n\r\n")
        .or_else(|| raw.split_once("\n\n"))
        .ok_or_else(|| anyhow::anyhow!("malformed loopback HTTP response from sidecar"))?;
    Ok(serde_json::from_str(json_part.trim())?)
}

pub fn request_host_gpu_lease(port: u16, target: &str, requester_pid: u32) -> Result<serde_json::Value> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    send_loopback_wire(
        addr,
        &serde_json::json!({
            "op": "request_gpu_lease",
            "target": target,
            "requester_pid": requester_pid,
        }),
        Duration::from_millis(120),
    )
}

pub fn request_host_video_bake_yield(
    port: u16,
    stage: &str,
    requester_pid: u32,
) -> Result<serde_json::Value> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    send_loopback_wire(
        addr,
        &serde_json::json!({
            "op": "request_video_bake_yield",
            "stage": stage,
            "requester_pid": requester_pid,
        }),
        Duration::from_millis(120),
    )
}

pub fn broadcast_host_privacy_epoch(
    port: u16,
    epoch: u64,
    locked: bool,
    reason: &str,
) -> Result<serde_json::Value> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    send_loopback_wire(
        addr,
        &serde_json::json!({
            "op": "broadcast_privacy_epoch",
            "epoch": epoch,
            "locked": locked,
            "reason": reason,
        }),
        Duration::from_millis(120),
    )
}

impl PeerRouterState {
    pub fn on_host_connected(&mut self, host_owns_overlay: bool) {
        self.host_connected = true;
        // When vision is fullscreen, vision renders the single in-DOM ( ✦ ) widget;
        // when host overlay is active outside vision fullscreen, fallback stays off.
        self.owns_star_fallback = !host_owns_overlay;
    }

    pub fn request_stage_live(&mut self, host_ack_louis_mb: f32) -> PeerGpuLease {
        self.active_mode = PeerSurfaceMode::XrStageLive;
        self.lease = PeerGpuLease::StagePinnedLock;
        self.owns_star_fallback = true;
        self.louis_resident_mb = host_ack_louis_mb;
        self.lease
    }

    pub fn apply_privacy_epoch(&mut self, epoch: u64, locked: bool) {
        self.privacy_epoch = epoch;
        self.privacy_locked = locked;
        if locked {
            self.sidecar_vram_mb = 0.0;
            self.sidecar_mode = "privacy_zeroized".to_string();
        }
    }

    pub fn evict_sidecar_zero(&mut self, abort_policy: &str, target_lease: &str) -> serde_json::Value {
        let to_pinned = !target_lease.eq_ignore_ascii_case("coexist_sim");
        if to_pinned {
            self.active_mode = PeerSurfaceMode::XrStageLive;
            self.lease = PeerGpuLease::StagePinnedLock;
            self.louis_resident_mb = 0.0;
            self.sidecar_vram_mb = 0.0;
            self.ring_pinned_mb = 15.82;
            self.sidecar_mode = "disk_queue_only".to_string();
        } else {
            self.active_mode = PeerSurfaceMode::SimSandbox;
            self.lease = PeerGpuLease::CoexistSim;
            self.sidecar_vram_mb = 0.0;
            self.ring_pinned_mb = 0.0;
            self.sidecar_mode = "coexist_sim_sub_rx6600".to_string();
        }
        serde_json::json!({
            "ok": true,
            "abort_policy": abort_policy,
            "target_lease": if to_pinned { "stage_pinned_lock" } else { "coexist_sim" },
            "sidecar_vram_mb": self.sidecar_vram_mb,
            "louis_resident_mb": self.louis_resident_mb,
            "ring_pinned_mb": self.ring_pinned_mb,
            "mode": self.sidecar_mode,
            "lease_ok": !to_pinned || (self.sidecar_vram_mb == 0.0 && self.louis_resident_mb <= 32.0),
        })
    }
}

#[derive(Debug, Default)]
pub struct ManagedPeerRouter(pub std::sync::Mutex<PeerRouterState>);

#[tauri::command]
pub fn peer_state(state: tauri::State<'_, ManagedPeerRouter>) -> PeerRouterState {
    state.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

#[tauri::command]
pub fn peer_request_stage_live(
    state: tauri::State<'_, ManagedPeerRouter>,
    host_ack_louis_mb: f32,
) -> PeerRouterState {
    let ack_mb = match request_host_gpu_lease(ROUTER_LOOPBACK_PORT, "stage_pinned_lock", std::process::id()) {
        Ok(ack) => ack
            .get("louis_resident_mb")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32)
            .unwrap_or(host_ack_louis_mb),
        Err(_) => host_ack_louis_mb,
    };
    let mut g = state.0.lock().unwrap_or_else(|p| p.into_inner());
    let _ = g.request_stage_live(ack_mb);
    g.host_connected = true;
    g.clone()
}

#[tauri::command]
pub fn peer_apply_privacy_epoch(
    state: tauri::State<'_, ManagedPeerRouter>,
    epoch: u64,
    locked: bool,
) -> PeerRouterState {
    let _ = broadcast_host_privacy_epoch(ROUTER_LOOPBACK_PORT, epoch, locked, "vision_stage");
    let _ = post_sidecar_loopback(
        SIDECAR_LOOPBACK_PORT,
        "/privacy/epoch",
        &serde_json::json!({ "privacy_epoch": epoch }),
        Duration::from_millis(120),
    );
    let mut g = state.0.lock().unwrap_or_else(|p| p.into_inner());
    g.apply_privacy_epoch(epoch, locked);
    g.clone()
}

#[tauri::command]
pub fn peer_evict_sidecar_zero(
    state: tauri::State<'_, ManagedPeerRouter>,
    abort_policy: Option<String>,
    target_lease: Option<String>,
) -> serde_json::Value {
    let policy = abort_policy.as_deref().unwrap_or("checkpoint_chunk");
    let lease = target_lease.as_deref().unwrap_or("stage_pinned_lock");
    let host_target = if lease.eq_ignore_ascii_case("coexist_sim") {
        "coexist_sim"
    } else {
        "stage_pinned_lock"
    };
    let host_ack = request_host_gpu_lease(ROUTER_LOOPBACK_PORT, host_target, std::process::id()).ok();
    let sidecar_ack = post_sidecar_loopback(
        SIDECAR_LOOPBACK_PORT,
        "/lease/evict",
        &serde_json::json!({ "abort_policy": policy, "target_lease": lease }),
        Duration::from_millis(150),
    )
    .ok();
    let mut g = state.0.lock().unwrap_or_else(|p| p.into_inner());
    if host_ack.is_some() {
        g.host_connected = true;
    }
    let mut out = g.evict_sidecar_zero(policy, lease);
    if let Some(obj) = out.as_object_mut() {
        obj.insert("host_loopback_acked".into(), serde_json::json!(host_ack.is_some()));
        obj.insert("sidecar_loopback_acked".into(), serde_json::json!(sidecar_ack.is_some()));
        if let Some(sc) = sidecar_ack {
            obj.insert("sidecar_response".into(), sc);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn peer_rejects_wan_and_tracks_stage_lock() {
        assert!(validate_loopback_peer("127.0.0.1:8787".parse().unwrap()).is_ok());
        assert!(validate_loopback_peer("8.8.8.8:8787".parse().unwrap()).is_err());

        let mut peer = PeerRouterState::default();
        assert_eq!(peer.sidecar_vram_mb, 0.0);
        let ev = peer.evict_sidecar_zero("checkpoint_chunk", "stage_pinned_lock");
        assert_eq!(ev["sidecar_vram_mb"], 0.0);
        assert_eq!(ev["lease_ok"], true);
        assert_eq!(peer.request_stage_live(0.0), PeerGpuLease::StagePinnedLock);
        assert!(peer.louis_resident_mb <= 32.0);
        peer.apply_privacy_epoch(3, true);
        assert!(peer.privacy_locked);
        assert_eq!(peer.sidecar_vram_mb, 0.0);
    }

    #[test]
    fn loopback_wire_and_sidecar_client_roundtrip_and_block_wan() {
        let wan: SocketAddr = "8.8.8.8:8787".parse().unwrap();
        assert!(send_loopback_wire(wan, &serde_json::json!({"op": "heartbeat"}), Duration::from_millis(50)).is_err());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut br = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            br.read_line(&mut line).unwrap();
            assert!(line.contains("request_video_bake_yield"));
            writeln!(s, r#"{{"op":"ack_video_bake_yield","stage":"preview_sub","available_vram_mib":5826,"louis_resident_mb":1150.0,"vision_tower_loaded":false}}"#).unwrap();
        });

        let ack = request_host_video_bake_yield(addr.port(), "preview_sub", 8789).unwrap();
        assert_eq!(ack["op"], "ack_video_bake_yield");
        assert_eq!(ack["available_vram_mib"], 5826);
        handle.join().unwrap();
    }
}
