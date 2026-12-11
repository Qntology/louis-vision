//! Single-Anchor (`louis.desktop.anchor.v1`) loopback router (`127.0.0.1:8787`),
//! 4-direction intent & file routing (`Speculative 45s` vs `ActiveUse`),
//! 3-tier GPU Lease Handoff (`LouisExclusive`, `CoexistSim`, `StagePinnedLock`),
//! global `privacy_epoch` broadcast, and Win32 `LayerFlags` transition table.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use premium_discount_window::{ex_style, LayerFlags, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT};
use serde::{Deserialize, Serialize};

pub const DESKTOP_ANCHOR_LOCK: &str = "louis.desktop.anchor.v1";
pub const ROUTER_LOOPBACK_PORT: u16 = 8787;
pub const VISION_MCP_PORT: u16 = 8788;
pub const SPECULATIVE_TTL_SECS: u64 = 45;
pub const STAGE_LEASE_RELEASE_TIMEOUT_MS: u64 = 1500;
pub const STAGE_VRAM_CAP_MB: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum N2sfWireGrade {
    Open,
    Sensitive,
    Classified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceRoleWire {
    PersonalPhone,
    CounterKiosk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveSurfaceOwner {
    LouisDesktopOverlay,
    LouisDocsStudio,
    LouisField3dLens,
    VisionSimSandbox,
    VisionXrStageLive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuLeaseTier {
    LouisExclusive,
    CoexistSim,
    StagePinnedLock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarmLeaseKind {
    LocalOnly,
    Speculative { ttl_secs: u64 },
    ActiveUse,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LoopbackWireMsg {
    Handshake {
        pid: u32,
        role: lv_router::vault::DeviceRole,
        n2sf: N2sfWireGrade,
        owner: ActiveSurfaceOwner,
    },
    RequestGpuLease {
        target: GpuLeaseTier,
        requester_pid: u32,
    },
    AckGpuLease {
        granted: GpuLeaseTier,
        louis_resident_mb: f32,
    },
    HandoffStarWidget {
        to: ActiveSurfaceOwner,
        last_chat_seq: u64,
        active_tasks: usize,
    },
    OpenDeepLink {
        uri: String,
    },
    BroadcastPrivacyEpoch {
        epoch: u64,
        locked: bool,
        reason: String,
    },
    Heartbeat {
        surface: ActiveSurfaceOwner,
        lease: GpuLeaseTier,
    },
    RequestVideoBakeYield {
        stage: lv_router::VideoBakeYield,
        requester_pid: u32,
    },
    AckVideoBakeYield {
        stage: lv_router::VideoBakeYield,
        available_vram_mib: u32,
        louis_resident_mb: f32,
        vision_tower_loaded: bool,
    },
}

/// Rejects any non-loopback address for inter-app control plane (`127.0.0.1:8787` / `:8788`).
pub fn ensure_loopback_bind(addr: SocketAddr) -> Result<()> {
    if addr.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) && !addr.ip().is_loopback() {
        bail!("dual-app router refuses non-loopback bind address: {addr}");
    }
    Ok(())
}

fn parse_yield_tier_str(s: &str) -> lv_router::VideoBakeYield {
    match s.trim().to_ascii_lowercase().as_str() {
        "preview_sub" => lv_router::VideoBakeYield::PreviewSub,
        "master_main" => lv_router::VideoBakeYield::MasterMain,
        _ => lv_router::VideoBakeYield::None,
    }
}

/// Spawns the Single-Anchor loopback TCP control listener (`127.0.0.1:{port}`, default `8787`)
/// handling both line-delimited JSON `LoopbackWireMsg` frames and HTTP `POST /video_bake_yield`
/// against `HostRouterState` (X-06).
pub fn spawn_loopback_router_listener(
    port: u16,
    router: std::sync::Arc<std::sync::Mutex<HostRouterState>>,
) -> Result<SocketAddr> {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    let bind_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    ensure_loopback_bind(bind_addr)?;
    let listener = TcpListener::bind(bind_addr)?;
    let local_addr = listener.local_addr()?;
    ensure_loopback_bind(local_addr)?;

    std::thread::Builder::new()
        .name(format!("louis-router-loopback-{}", local_addr.port()))
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if !stream
                    .peer_addr()
                    .map(|p| p.ip().is_loopback())
                    .unwrap_or(false)
                {
                    continue;
                }
                let router_ref = std::sync::Arc::clone(&router);
                let _ = std::thread::Builder::new()
                    .name("louis-router-peer".into())
                    .spawn(move || {
                        let Ok(mut writer) = stream.try_clone() else {
                            return;
                        };
                        let mut reader = BufReader::new(stream);
                        let mut first_line = String::new();
                        if reader.read_line(&mut first_line).unwrap_or(0) == 0 {
                            return;
                        }
                        let trimmed_first = first_line.trim();
                        if trimmed_first.starts_with("POST /video_bake_yield") {
                            let mut content_len = 0usize;
                            loop {
                                let mut hline = String::new();
                                if reader.read_line(&mut hline).unwrap_or(0) == 0 {
                                    break;
                                }
                                let ht = hline.trim();
                                if ht.is_empty() {
                                    break;
                                }
                                if let Some((k, v)) = ht.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_len = v.trim().parse::<usize>().unwrap_or(0).min(65_536);
                                    }
                                }
                            }
                            let mut body_buf = vec![0u8; content_len];
                            if content_len > 0 {
                                let _ = reader.read_exact(&mut body_buf);
                            }
                            let body_val: serde_json::Value =
                                serde_json::from_slice(&body_buf).unwrap_or_default();
                            let stage_str = body_val
                                .get("tier")
                                .or_else(|| body_val.get("stage"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("preview_sub");
                            let pid = body_val
                                .get("requester_pid")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0) as u32;
                            let reply = {
                                let mut guard = router_ref
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner());
                                guard.apply_wire(LoopbackWireMsg::RequestVideoBakeYield {
                                    stage: parse_yield_tier_str(stage_str),
                                    requester_pid: pid,
                                })
                            };
                            let json_body = serde_json::to_string(&reply).unwrap_or_else(|_| "{}".into());
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                json_body.len(),
                                json_body
                            );
                            let _ = writer.write_all(resp.as_bytes());
                            let _ = writer.flush();
                            return;
                        }

                        // Line-delimited JSON LoopbackWireMsg stream
                        let mut handle_line = |trimmed: &str| -> bool {
                            if trimmed.is_empty() {
                                return true;
                            }
                            if let Ok(msg) = serde_json::from_str::<LoopbackWireMsg>(trimmed) {
                                let reply = {
                                    let mut guard = router_ref
                                        .lock()
                                        .unwrap_or_else(|p| p.into_inner());
                                    guard.apply_wire(msg)
                                };
                                if let Ok(payload) = serde_json::to_string(&reply) {
                                    if writer.write_all(payload.as_bytes()).is_err()
                                        || writer.write_all(b"\n").is_err()
                                        || writer.flush().is_err()
                                    {
                                        return false;
                                    }
                                }
                            }
                            true
                        };
                        if !handle_line(trimmed_first) {
                            return;
                        }
                        for line in reader.lines().map_while(std::result::Result::ok) {
                            if !handle_line(line.trim()) {
                                break;
                            }
                        }
                    });
            }
        })?;
    Ok(local_addr)
}

/// Computes deterministic Win32 `GWL_EXSTYLE` mask for each desktop overlay phase:
/// - ghost idle: `0x0808_00A8`
/// - hover/drag: `0x0808_0088`
/// - typing/IME: `0x0008_0088`
pub fn overlay_ex_style_for(click_through: bool, topmost: bool, typing: bool) -> u32 {
    let flags = LayerFlags {
        click_through,
        topmost,
        typing,
    };
    let mask = ex_style(flags);
    let _expected_ghost =
        WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    mask
}

/// Locates companion `louis-vision-app` binary across CLI arg, env, exe-sibling sidecar (`externalBin`), and install paths.
pub fn find_vision_peer(cli_arg: Option<&Path>, current_exe: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = cli_arg.filter(|p| p.is_file()) {
        return Some(p.to_path_buf());
    }
    if let Ok(env_p) = std::env::var("LV_VISION_APP") {
        let p = PathBuf::from(env_p);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(exe) = current_exe.and_then(Path::parent) {
        for cand in ["louis-vision-app.exe", "louis-vision-app"] {
            let p = exe.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteDecision {
    pub owner: ActiveSurfaceOwner,
    pub warm_lease: WarmLeaseKind,
    pub gpu_lease: GpuLeaseTier,
    pub show_vision_chip: bool,
    pub blocked_kiosk: bool,
}

/// Deterministic 0 ms router selecting surface owner, process lifecycle, and GPU lease tier.
pub fn route_intent(
    input: &str,
    files: &[&str],
    role: lv_router::vault::DeviceRole,
) -> RouteDecision {
    let lower = input.to_ascii_lowercase();
    let has_ext = |exts: &[&str]| {
        files.iter().any(|f| {
            let fl = f.to_ascii_lowercase();
            exts.iter().any(|e| fl.ends_with(e))
        })
    };

    let is_border_media = has_ext(&[".png", ".jpg", ".jpeg", ".mp4", ".mkv"]);
    let is_doc_ext = has_ext(&[".hwpx", ".hwp", ".docx", ".xlsx", ".xls", ".csv", ".pdf", ".xml", ".mhtml"]);
    let is_doc_noun = ["기성내역서", "청구서", "계약서", "명세서", "송장", "세금계산서", "보고서", "증빙", "내역서"]
        .iter()
        .any(|k| lower.contains(k));

    if lower.starts_with("/stage") || lower.contains("본공연") || lower.contains("stage live") {
        return RouteDecision {
            owner: ActiveSurfaceOwner::VisionXrStageLive,
            warm_lease: WarmLeaseKind::ActiveUse,
            gpu_lease: GpuLeaseTier::StagePinnedLock,
            show_vision_chip: false,
            blocked_kiosk: false,
        };
    }

    // D-11: Explicit document signals (extension, /docs, or doc-form nouns when not explicitly /sim)
    // take precedence over generic Sim keywords ("로봇 용접 설비 기성내역서 찾아줘" -> LouisDocsStudio).
    if lower.starts_with("/docs") || is_doc_ext || (is_doc_noun && !lower.starts_with("/sim")) {
        return RouteDecision {
            owner: ActiveSurfaceOwner::LouisDocsStudio,
            warm_lease: WarmLeaseKind::LocalOnly,
            gpu_lease: GpuLeaseTier::LouisExclusive,
            show_vision_chip: is_border_media,
            blocked_kiosk: false,
        };
    }

    if lower.starts_with("/sim")
        || has_ext(&[".glb"])
        || ["로봇", "지게차", "그리퍼", "큐시트", "영점"]
            .iter()
            .any(|k| lower.contains(k))
    {
        return RouteDecision {
            owner: ActiveSurfaceOwner::VisionSimSandbox,
            warm_lease: WarmLeaseKind::ActiveUse,
            gpu_lease: GpuLeaseTier::CoexistSim,
            show_vision_chip: false,
            blocked_kiosk: false,
        };
    }

    if has_ext(&[".urdf"]) || lower.contains("리허설") || lower.contains("최대 오차") {
        return RouteDecision {
            owner: ActiveSurfaceOwner::LouisDesktopOverlay,
            warm_lease: WarmLeaseKind::Speculative {
                ttl_secs: SPECULATIVE_TTL_SECS,
            },
            gpu_lease: GpuLeaseTier::CoexistSim,
            show_vision_chip: false,
            blocked_kiosk: false,
        };
    }

    if lower.starts_with("/lens") || lower.contains("명판 촬영") || lower.contains("현장 검측") {
        if role == lv_router::vault::DeviceRole::CounterKiosk {
            return RouteDecision {
                owner: ActiveSurfaceOwner::LouisDesktopOverlay,
                warm_lease: WarmLeaseKind::LocalOnly,
                gpu_lease: GpuLeaseTier::LouisExclusive,
                show_vision_chip: false,
                blocked_kiosk: true,
            };
        }
        return RouteDecision {
            owner: ActiveSurfaceOwner::LouisField3dLens,
            warm_lease: WarmLeaseKind::ActiveUse,
            gpu_lease: GpuLeaseTier::LouisExclusive,
            show_vision_chip: false,
            blocked_kiosk: false,
        };
    }

    let is_border_media = has_ext(&[".png", ".jpg", ".jpeg", ".mp4", ".mkv"]);
    let is_doc_or_cmd = lower.starts_with("/docs")
        || has_ext(&[".hwpx", ".hwp", ".docx", ".xlsx", ".xls", ".csv", ".pdf", ".xml", ".mhtml"]);

    RouteDecision {
        owner: if is_doc_or_cmd {
            ActiveSurfaceOwner::LouisDocsStudio
        } else {
            ActiveSurfaceOwner::LouisDesktopOverlay
        },
        warm_lease: WarmLeaseKind::LocalOnly,
        gpu_lease: GpuLeaseTier::LouisExclusive,
        show_vision_chip: is_border_media,
        blocked_kiosk: false,
    }
}

type YieldCallback = std::sync::Arc<dyn Fn(lv_router::VideoBakeYield) + Send + Sync>;

#[derive(Clone)]
pub struct YieldHook(pub YieldCallback);

impl std::fmt::Debug for YieldHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("YieldHook(<fn>)")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostRouterState {
    pub active_surface: ActiveSurfaceOwner,
    pub gpu_lease: GpuLeaseTier,
    pub louis_resident_mb: f32,
    pub louis_overlay_visible: bool,
    pub vision_star_visible: bool,
    pub last_chat_seq: u64,
    pub privacy_epoch: u64,
    pub privacy_locked: bool,
    pub ingest_disk_queue_only: bool,
    #[serde(default)]
    pub video_bake_yield: lv_router::VideoBakeYield,
    #[serde(default = "default_true_flag")]
    pub vision_tower_loaded: bool,
    #[serde(skip)]
    pub yield_history: Vec<lv_router::VideoBakeYield>,
    #[serde(skip)]
    yield_hooks: Vec<YieldHook>,
}

fn default_true_flag() -> bool {
    true
}

impl Default for HostRouterState {
    fn default() -> Self {
        Self {
            active_surface: ActiveSurfaceOwner::LouisDesktopOverlay,
            gpu_lease: GpuLeaseTier::LouisExclusive,
            louis_resident_mb: 1850.0,
            louis_overlay_visible: true,
            vision_star_visible: false,
            last_chat_seq: 0,
            privacy_epoch: 0,
            privacy_locked: false,
            ingest_disk_queue_only: false,
            video_bake_yield: lv_router::VideoBakeYield::None,
            vision_tower_loaded: true,
            yield_history: Vec::new(),
            yield_hooks: Vec::new(),
        }
    }
}

impl HostRouterState {
    /// Registers a real unload/reload callback invoked whenever `RequestVideoBakeYield` executes.
    pub fn register_video_bake_yield_hook<F>(&mut self, hook: F)
    where
        F: Fn(lv_router::VideoBakeYield) + Send + Sync + 'static,
    {
        self.yield_hooks.push(YieldHook(std::sync::Arc::new(hook)));
    }

    /// Enforces strictly `active_star_widgets == 1` across `louis` and `vision` and honors GPU lease transitions.
    pub fn apply_wire(&mut self, msg: LoopbackWireMsg) -> LoopbackWireMsg {
        match msg {
            LoopbackWireMsg::Handshake { owner, .. } => {
                self.handoff_to(owner);
                LoopbackWireMsg::Heartbeat {
                    surface: self.active_surface,
                    lease: self.gpu_lease,
                }
            }
            LoopbackWireMsg::RequestGpuLease { target, .. } => {
                self.gpu_lease = target;
                match target {
                    GpuLeaseTier::LouisExclusive => {
                        self.louis_resident_mb = 1850.0;
                        self.ingest_disk_queue_only = false;
                    }
                    GpuLeaseTier::CoexistSim => {
                        self.louis_resident_mb = 1150.0;
                        self.ingest_disk_queue_only = false;
                    }
                    GpuLeaseTier::StagePinnedLock => {
                        self.louis_resident_mb = 0.0;
                        self.ingest_disk_queue_only = true;
                        self.handoff_to(ActiveSurfaceOwner::VisionXrStageLive);
                    }
                }
                LoopbackWireMsg::AckGpuLease {
                    granted: self.gpu_lease,
                    louis_resident_mb: self.louis_resident_mb,
                }
            }
            LoopbackWireMsg::HandoffStarWidget { to, last_chat_seq, .. } => {
                self.last_chat_seq = last_chat_seq.max(self.last_chat_seq);
                self.handoff_to(to);
                LoopbackWireMsg::Heartbeat {
                    surface: self.active_surface,
                    lease: self.gpu_lease,
                }
            }
            LoopbackWireMsg::BroadcastPrivacyEpoch { epoch, locked, reason } => {
                self.privacy_epoch = epoch.max(self.privacy_epoch + 1);
                self.privacy_locked = locked;
                LoopbackWireMsg::BroadcastPrivacyEpoch {
                    epoch: self.privacy_epoch,
                    locked: self.privacy_locked,
                    reason,
                }
            }
            LoopbackWireMsg::RequestVideoBakeYield { stage, .. } => {
                if self.gpu_lease == GpuLeaseTier::StagePinnedLock {
                    self.video_bake_yield = lv_router::VideoBakeYield::None;
                    self.yield_history.push(self.video_bake_yield);
                    for hook in &self.yield_hooks {
                        (hook.0)(self.video_bake_yield);
                    }
                    return LoopbackWireMsg::AckVideoBakeYield {
                        stage: self.video_bake_yield,
                        available_vram_mib: 0,
                        louis_resident_mb: self.louis_resident_mb,
                        vision_tower_loaded: false,
                    };
                }
                if self.gpu_lease == GpuLeaseTier::LouisExclusive
                    && stage != lv_router::VideoBakeYield::None
                {
                    self.gpu_lease = GpuLeaseTier::CoexistSim;
                }
                self.video_bake_yield = stage;
                self.yield_history.push(stage);
                let avail = match stage {
                    lv_router::VideoBakeYield::None => {
                        self.vision_tower_loaded = true;
                        self.louis_resident_mb = lv_router::LOUIS_BASE2B_MB;
                        self.ingest_disk_queue_only = false;
                        lv_router::RX6600_PREVIEW_YIELD_FREE_MIB
                            .saturating_sub(lv_router::VISION_TOWER_IDLE_MB as u32)
                    }
                    lv_router::VideoBakeYield::PreviewSub => {
                        self.vision_tower_loaded = false;
                        self.louis_resident_mb = lv_router::LOUIS_BASE2B_MB;
                        self.ingest_disk_queue_only = false;
                        lv_router::RX6600_PREVIEW_YIELD_FREE_MIB
                    }
                    lv_router::VideoBakeYield::MasterMain => {
                        self.vision_tower_loaded = false;
                        self.louis_resident_mb = 0.0;
                        self.ingest_disk_queue_only = true;
                        lv_router::RX6600_MASTER_YIELD_FREE_MIB
                    }
                };
                for hook in &self.yield_hooks {
                    (hook.0)(self.video_bake_yield);
                }
                LoopbackWireMsg::AckVideoBakeYield {
                    stage: self.video_bake_yield,
                    available_vram_mib: avail,
                    louis_resident_mb: self.louis_resident_mb,
                    vision_tower_loaded: self.vision_tower_loaded,
                }
            }
            other => other,
        }
    }

    pub fn active_star_count(&self) -> usize {
        usize::from(self.louis_overlay_visible) + usize::from(self.vision_star_visible)
    }

    fn handoff_to(&mut self, to: ActiveSurfaceOwner) {
        self.active_surface = to;
        match to {
            ActiveSurfaceOwner::VisionSimSandbox | ActiveSurfaceOwner::VisionXrStageLive => {
                self.louis_overlay_visible = false;
                self.vision_star_visible = true;
            }
            ActiveSurfaceOwner::LouisDesktopOverlay
            | ActiveSurfaceOwner::LouisDocsStudio
            | ActiveSurfaceOwner::LouisField3dLens => {
                self.louis_overlay_visible = true;
                self.vision_star_visible = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lv_router::vault::DeviceRole;

    #[test]
    fn layer_flags_loopback_routing_and_single_anchor_invariants() {
        // Ex-style masks matching Win32 Part 7 table
        assert_eq!(overlay_ex_style_for(true, true, false), 0x0808_00A8);
        assert_eq!(overlay_ex_style_for(false, true, false), 0x0808_0088);
        assert_eq!(overlay_ex_style_for(false, true, true), 0x0008_0088);

        assert!(ensure_loopback_bind("127.0.0.1:8787".parse().unwrap()).is_ok());
        assert!(ensure_loopback_bind("8.8.8.8:8787".parse().unwrap()).is_err());

        let r_spec = route_intent("방금 리허설 최대 오차 알려줘", &[], DeviceRole::PersonalPhone);
        assert_eq!(r_spec.warm_lease, WarmLeaseKind::Speculative { ttl_secs: 45 });

        let r_media = route_intent("송장 스캔", &["inv.png"], DeviceRole::PersonalPhone);
        assert!(r_media.show_vision_chip);

        let r_kiosk_lens = route_intent("/lens", &[], DeviceRole::CounterKiosk);
        assert!(r_kiosk_lens.blocked_kiosk);

        let mut st = HostRouterState::default();
        assert_eq!(st.active_star_count(), 1);
        let ack = st.apply_wire(LoopbackWireMsg::RequestGpuLease {
            target: GpuLeaseTier::StagePinnedLock,
            requester_pid: 42,
        });
        assert_eq!(st.active_star_count(), 1);
        assert!(st.ingest_disk_queue_only);
        assert!(matches!(ack, LoopbackWireMsg::AckGpuLease { louis_resident_mb, .. } if louis_resident_mb <= STAGE_VRAM_CAP_MB));
    }

    #[test]
    fn loopback_router_listener_roundtrips_wire_messages_on_ephemeral_port() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpStream;
        use std::sync::{Arc, Mutex};

        let router = Arc::new(Mutex::new(HostRouterState::default()));
        let addr = spawn_loopback_router_listener(0, Arc::clone(&router)).unwrap();
        assert!(addr.ip().is_loopback());

        let mut stream = TcpStream::connect(addr).unwrap();
        let req = serde_json::to_string(&LoopbackWireMsg::RequestGpuLease {
            target: GpuLeaseTier::StagePinnedLock,
            requester_pid: 777,
        })
        .unwrap();
        writeln!(stream, "{req}").unwrap();
        stream.flush().unwrap();

        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut resp_line = String::new();
        reader.read_line(&mut resp_line).unwrap();
        let reply: LoopbackWireMsg = serde_json::from_str(resp_line.trim()).unwrap();
        assert!(matches!(
            reply,
            LoopbackWireMsg::AckGpuLease {
                granted: GpuLeaseTier::StagePinnedLock,
                louis_resident_mb,
            } if louis_resident_mb <= STAGE_VRAM_CAP_MB
        ));

        let g = router.lock().unwrap();
        assert_eq!(g.active_star_count(), 1);
        assert!(g.ingest_disk_queue_only);
    }

    #[test]
    fn rx6600_router_bake_yield_wire_roundtrip() {
        let mut st = HostRouterState::default();
        st.apply_wire(LoopbackWireMsg::RequestGpuLease {
            target: GpuLeaseTier::CoexistSim,
            requester_pid: 101,
        });
        let sub_ack = st.apply_wire(LoopbackWireMsg::RequestVideoBakeYield {
            stage: lv_router::VideoBakeYield::PreviewSub,
            requester_pid: 102,
        });
        assert!(matches!(
            sub_ack,
            LoopbackWireMsg::AckVideoBakeYield {
                stage: lv_router::VideoBakeYield::PreviewSub,
                available_vram_mib: 5826,
                vision_tower_loaded: false,
                ..
            }
        ));
        let main_ack = st.apply_wire(LoopbackWireMsg::RequestVideoBakeYield {
            stage: lv_router::VideoBakeYield::MasterMain,
            requester_pid: 102,
        });
        assert!(matches!(
            main_ack,
            LoopbackWireMsg::AckVideoBakeYield {
                stage: lv_router::VideoBakeYield::MasterMain,
                available_vram_mib: 6976,
                louis_resident_mb,
                vision_tower_loaded: false,
            } if louis_resident_mb == 0.0
        ));
    }

    #[test]
    fn http_video_bake_yield_and_hook_callback_roundtrip() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::sync::{Arc, Mutex};

        let mut init = HostRouterState::default();
        init.apply_wire(LoopbackWireMsg::RequestGpuLease {
            target: GpuLeaseTier::CoexistSim,
            requester_pid: 10,
        });
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_c = Arc::clone(&seen);
        init.register_video_bake_yield_hook(move |st| {
            seen_c.lock().unwrap().push(st);
        });
        let router = Arc::new(Mutex::new(init));
        let addr = spawn_loopback_router_listener(0, Arc::clone(&router)).unwrap();

        let mut stream = TcpStream::connect(addr).unwrap();
        let body = r#"{"tier":"master_main","requester_pid":8789}"#;
        let req = format!(
            "POST /video_bake_yield HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            addr.port(),
            body.len(),
            body
        );
        stream.write_all(req.as_bytes()).unwrap();
        stream.flush().unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "unexpected HTTP resp: {resp}");
        assert!(resp.contains("\"master_main\""), "missing stage in HTTP resp: {resp}");

        let observed = seen.lock().unwrap().clone();
        assert_eq!(observed, vec![lv_router::VideoBakeYield::MasterMain]);
        let g = router.lock().unwrap();
        assert_eq!(g.yield_history, vec![lv_router::VideoBakeYield::MasterMain]);
        assert!(g.ingest_disk_queue_only);
    }
}
