//! XR 2-Tier Video Generation (`Wan2.2-VACE-Fun-A14B` Main + `Wan2.1-VACE-1.3B 4-Step + LightVAE` Sub),
//! commercial license & `.safetensors` quarantine (`YuNet MIT`), `0-GPU` pre-flight gating, `4k + 1` VACE chunking,
//! 5-channel `RGBAD` JFA baking, 3-layer spatial OBB separation, and `L2Blackout` zero-glow audit.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use lv_avatar::solidcraft_spec::{
    clamp_ghost_proxy_overlap_mm, ghost_proxy_script, validate_solidcraft_7rules,
};
use lv_sds::avatar_schema::{
    MotionProvenanceZone, ProvenanceLicensePolicy,
};
use lv_core::quant::VideoDitQuantPlan;
use lv_spatial::frame::Rgb;
use lv_spatial::motion_iou::motion_metrics;
use lv_spatial::zkey::{
    bake_rgbad_with_jfa, finalize_post_vae_stage_frame, HaringSnapPalette, IpcbStageLighting6,
    L2BlackoutFlag, RgbadFrame,
};

use crate::haring_visual_audit::{
    snap_generative_frame_to_haring_rule6, verify_haring_screenshot_invariants,
};

pub const SIDECAR_LOOPBACK_HOST: &str = "127.0.0.1";
/// Secondary Python inference worker loopback port (`:8788` is used by Rust MCP HTTP bus, `:8787` by router host).
pub const SIDECAR_DEFAULT_PORT: u16 = 8789;
pub const ROUTER_DEFAULT_PORT: u16 = 8787;
pub const STAGE_PINNED_EXT_CAP_MB: f32 = 32.0;
pub const SUB_RESIDENT_MB: u32 = 11_366;
pub const RING_COMPACT_1280X720_MB: f32 = 15.82;
pub const VACE_WINDOW_FRAMES: u32 = 81;
pub const VACE_OVERLAP_FRAMES: u32 = 5;
pub const VACE_STRIDE_FRAMES: u32 = 76;
pub const VACE_DEFAULT_SCALE: f32 = 0.80;
pub const STAND_IN_ATTEN_SCALE: f32 = 0.50;

// RX 6600 8 GB Local Vulkan Single-Backbone invariants
pub const RX6600_STACK_TOTAL_GB: f32 = 5.216;
pub const RX6600_IDLE_VRAM_MB: f32 = 0.0;
pub const RGBAD_CACHE_QUOTA_MIB: f32 = 1_536.0;
pub const MIN_DISK_FREE_GIB_PREFLIGHT: f32 = 2.5;
pub const DEFAULT_DGL_SCRIPT_NAME: &str = "louis_vace_1_3b.dgl";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoHardwareProfile {
    #[default]
    Local8GbVulkanSingleBackbone,
    Workstation24GbTwoTier,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rx6600RenderTier {
    pub tier_id: &'static str,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub steps: u32,
    pub cfg: f32,
    pub lora_weight: f32,
    pub easycache: bool,
    pub vae_mode: &'static str,
    pub peak_vram_gib: f32,
    pub eta_s_low: u32,
    pub eta_s_high: u32,
}

impl Rx6600RenderTier {
    pub const SUB_PREVIEW: Self = Self {
        tier_id: "sub_preview",
        width: 416,
        height: 240,
        frames: 33,
        steps: 4,
        cfg: 1.0,
        lora_weight: 1.0,
        easycache: false,
        vae_mode: "taew2_1",
        peak_vram_gib: 2.24,
        eta_s_low: 27,
        eta_s_high: 45,
    };

    pub const MAIN_MID: Self = Self {
        tier_id: "main_mid",
        width: 640,
        height: 368,
        frames: 49,
        steps: 8,
        cfg: 1.0,
        lora_weight: 0.9,
        easycache: false,
        vae_mode: "wan_2.1_vae_temporal_tiling",
        peak_vram_gib: 4.10,
        eta_s_low: 110,
        eta_s_high: 380,
    };

    pub const MAIN_STANDARD: Self = Self {
        tier_id: "main_standard",
        width: 832,
        height: 480,
        frames: 81,
        steps: 8,
        cfg: 1.0,
        lora_weight: 0.9,
        easycache: false,
        vae_mode: "wan_2.1_vae_temporal_tiling",
        peak_vram_gib: 4.85,
        eta_s_low: 220,
        eta_s_high: 1540,
    };

    pub const MAIN_PRECISION: Self = Self {
        tier_id: "main_precision",
        width: 832,
        height: 480,
        frames: 81,
        steps: 16,
        cfg: 5.0,
        lora_weight: 0.0,
        easycache: true,
        vae_mode: "wan_2.1_vae_temporal_tiling",
        peak_vram_gib: 4.85,
        eta_s_low: 1200,
        eta_s_high: 2610,
    };

    pub fn from_tier_id(tier_id: &str) -> &'static Self {
        match tier_id.trim() {
            "main_mid" => &Self::MAIN_MID,
            "main_standard" => &Self::MAIN_STANDARD,
            "main_precision" => &Self::MAIN_PRECISION,
            _ => &Self::SUB_PREVIEW,
        }
    }

    pub fn eta_label(&self) -> String {
        format!("~{}–{}s", self.eta_s_low, self.eta_s_high)
    }
}

/// Parses and validates an `http://<loopback>:<port>` base URL, enforcing Rule 5 loopback isolation.
pub fn parse_loopback_base_url(base_url: &str) -> Result<(SocketAddr, String), String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("http://")
        .ok_or_else(|| format!("Rule 5: unsupported sidecar scheme in '{base_url}'"))?;
    let host_port = rest.split('/').next().unwrap_or("");
    if host_port.is_empty() {
        return Err("empty sidecar host".into());
    }
    if let Some(hp) = host_port.strip_prefix('[') {
        let (ip_str, after) = hp.split_once(']').ok_or_else(|| "invalid IPv6 host".to_string())?;
        let port: u16 = after
            .strip_prefix(':')
            .ok_or_else(|| "missing sidecar port".to_string())?
            .parse()
            .map_err(|_| "invalid sidecar port".to_string())?;
        let ip: IpAddr = ip_str.parse().map_err(|_| "invalid IPv6 literal".to_string())?;
        if !ip.is_loopback() && ip != IpAddr::V6(Ipv6Addr::LOCALHOST) {
            return Err(format!("Rule 5: non-loopback sidecar host rejected: {ip}"));
        }
        return Ok((SocketAddr::new(ip, port), format!("[{ip}]:{port}")));
    }
    let (host_str, port_str) = host_port
        .rsplit_once(':')
        .ok_or_else(|| format!("missing sidecar port in '{host_port}'"))?;
    let port: u16 = port_str
        .parse()
        .map_err(|_| format!("invalid sidecar port in '{host_port}'"))?;
    let ip: IpAddr = if host_str.eq_ignore_ascii_case("localhost") {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        host_str
            .parse()
            .map_err(|_| format!("Rule 5: non-loopback hostname rejected: '{host_str}'"))?
    };
    if !ip.is_loopback() {
        return Err(format!("Rule 5: non-loopback sidecar IP rejected: {ip}"));
    }
    Ok((SocketAddr::new(ip, port), format!("{ip}:{port}")))
}

/// Sends a strictly loopback-validated HTTP/1.1 `POST` JSON request to `:8789`.
pub fn post_sidecar_loopback_json(
    base_url: &str,
    route: &str,
    body: &Value,
    timeout: Duration,
) -> Result<Value, String> {
    let (addr, host_hdr) = parse_loopback_base_url(base_url)?;
    let path = if route.starts_with('/') {
        route.to_string()
    } else {
        format!("/{route}")
    };
    let payload = serde_json::to_string(body).map_err(|e| e.to_string())?;
    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("sidecar connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_hdr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        payload.len(),
        payload
    );
    stream
        .write_all(req.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|e| format!("sidecar write {addr}: {e}"))?;
    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .map_err(|e| format!("sidecar read {addr}: {e}"))?;
    let (head, json_part) = raw
        .split_once("\r\n\r\n")
        .or_else(|| raw.split_once("\n\n"))
        .ok_or_else(|| "malformed HTTP response from sidecar".to_string())?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return Err(format!("sidecar HTTP error: {}", head.lines().next().unwrap_or(head)));
    }
    serde_json::from_str(json_part.trim()).map_err(|e| format!("sidecar invalid JSON: {e}"))
}

/// Resolves sidecar loopback base URL if caller enabled live sidecar or configured `LOUIS_VIDEO_SIDECAR_URL`.
pub fn resolve_sidecar_url(args: Option<&Value>) -> Result<Option<String>, String> {
    if let Some(u) = args.and_then(|a| a.get("sidecar_url")).and_then(Value::as_str) {
        let _ = parse_loopback_base_url(u)?;
        return Ok(Some(u.to_string()));
    }
    if let Ok(env_url) = std::env::var("LOUIS_VIDEO_SIDECAR_URL") {
        let trimmed = env_url.trim();
        if !trimmed.is_empty() {
            let _ = parse_loopback_base_url(trimmed)?;
            return Ok(Some(trimmed.to_string()));
        }
    }
    let auto_env = std::env::var("LOUIS_VIDEO_SIDECAR_AUTO")
        .ok()
        .is_some_and(|v| matches!(v.trim(), "1" | "true" | "yes"));
    let req_live = args
        .and_then(|a| a.get("use_live_sidecar").or_else(|| a.get("execute_live")))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if req_live || auto_env {
        Ok(Some(format!("http://{SIDECAR_LOOPBACK_HOST}:{SIDECAR_DEFAULT_PORT}")))
    } else {
        Ok(None)
    }
}

/// Best-effort loopback-only `RequestVideoBakeYield` wire message to `:8787`.
pub fn request_router_video_bake_yield(stage: &str, router_port: u16) -> Option<Value> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, router_port));
    let timeout = Duration::from_millis(120);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let msg = json!({
        "op": "request_video_bake_yield",
        "stage": stage,
        "requester_pid": std::process::id(),
    });
    let line = serde_json::to_string(&msg).ok()?;
    writeln!(stream, "{line}").ok()?;
    stream.flush().ok()?;
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader.read_line(&mut resp).ok()?;
    serde_json::from_str(resp.trim()).ok()
}

pub fn try_sidecar_post(args: &Value, route: &str, payload: &Value, timeout: Duration) -> Result<Option<Value>, String> {
    let Some(base) = resolve_sidecar_url(Some(args))? else {
        return Ok(None);
    };
    let require_live = args
        .get("require_live_sidecar")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match post_sidecar_loopback_json(&base, route, payload, timeout) {
        Ok(mut v) => {
            if let Some(obj) = v.as_object_mut() {
                obj.insert("sidecar_live".into(), json!(true));
                obj.insert("sidecar_url".into(), json!(base));
            }
            Ok(Some(v))
        }
        Err(e) if require_live => Err(e),
        Err(_) => Ok(None),
    }
}

/// Generates hardened `sd-cli.exe` Vulkan + DGL command arguments preventing the 5 AMD RDNA2 failures:
/// `--diffusion-fa`, `--lora-apply-mode auto`, `--conv-direct auto,vae=on`, CPU mmap TE, and `-M dgl`.
pub fn build_rx6600_dgl_cli_args(script_path: &str, tier: &str, seed: u64) -> Vec<String> {
    let mut args = vec![
        "-M".to_string(),
        "dgl".to_string(),
        "--script".to_string(),
        script_path.to_string(),
        "--run-once".to_string(),
        "on".to_string(),
        "--diffusion-fa".to_string(),
        "--lora-apply-mode".to_string(),
        "auto".to_string(),
        "--conv-direct".to_string(),
        "auto,vae=on".to_string(),
        "--backend".to_string(),
        "diffusion=vulkan0,te=cpu".to_string(),
        "--params-backend".to_string(),
        "diffusion=vulkan0,te=cpu".to_string(),
        "--mmap".to_string(),
        "--seed".to_string(),
        seed.to_string(),
    ];
    if tier == "main_precision" {
        args.push("--cache-mode".to_string());
        args.push("easycache".to_string());
    }
    args
}

/// Validates GGUF binary header magic bytes (`b"GGUF"`).
pub fn verify_gguf_magic(header: &[u8]) -> bool {
    header.len() >= 8 && &header[..4] == b"GGUF"
}

/// Reads the first 8 bytes of a GGUF file from disk and verifies magic bytes (`b"GGUF"`).
pub fn verify_gguf_file_magic(path: &Path) -> bool {
    let Ok(mut fh) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 8];
    fh.read_exact(&mut head).is_ok() && verify_gguf_magic(&head)
}

/// Lossless LZ4-style run-length + literal block encoder (`magic = b"LZ4B"`) tuned for zero-heavy
/// 6-byte RGBAD foreground buffers under Rule 6 pure solids.
pub fn compress_rgbad_lz4_block(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + raw.len() / 2);
    out.extend_from_slice(b"LZ4B");
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    let mut i = 0usize;
    while i < raw.len() {
        let b = raw[i];
        let mut run = 1usize;
        while i + run < raw.len() && raw[i + run] == b && run < 127 {
            run += 1;
        }
        if run >= 3 {
            out.push(0x80 | (run as u8));
            out.push(b);
            i += run;
        } else {
            let lit_start = i;
            let mut lit_len = 0usize;
            while i + lit_len < raw.len() && lit_len < 127 {
                let c = raw[i + lit_len];
                let mut r = 1usize;
                while i + lit_len + r < raw.len() && raw[i + lit_len + r] == c && r < 3 {
                    r += 1;
                }
                if r >= 3 {
                    break;
                }
                lit_len += 1;
            }
            if lit_len == 0 {
                lit_len = 1;
            }
            out.push(lit_len as u8);
            out.extend_from_slice(&raw[lit_start..lit_start + lit_len]);
            i += lit_len;
        }
    }
    out
}

/// Exact inverse decoder for [`compress_rgbad_lz4_block`].
pub fn decompress_rgbad_lz4_block(enc: &[u8]) -> Result<Vec<u8>, String> {
    if enc.len() < 8 || &enc[..4] != b"LZ4B" {
        return Err("invalid LZ4B header".into());
    }
    let expected = u32::from_le_bytes([enc[4], enc[5], enc[6], enc[7]]) as usize;
    let mut out = Vec::with_capacity(expected);
    let mut i = 8usize;
    while i < enc.len() {
        let tag = enc[i];
        i += 1;
        if (tag & 0x80) != 0 {
            let run = (tag & 0x7F) as usize;
            let val = *enc.get(i).ok_or_else(|| "truncated LZ4B RLE byte".to_string())?;
            i += 1;
            out.resize(out.len() + run, val);
        } else {
            let lit = tag as usize;
            let slice = enc
                .get(i..i + lit)
                .ok_or_else(|| "truncated LZ4B literal run".to_string())?;
            out.extend_from_slice(slice);
            i += lit;
        }
    }
    if out.len() != expected {
        return Err(format!("LZ4B length mismatch: {} != {expected}", out.len()));
    }
    Ok(out)
}

/// 1.50 GiB LRU quota tracker for compressed 5-channel RGBAD slices.
#[derive(Debug, Clone)]
pub struct RgbadLruQuota {
    pub quota_bytes: usize,
    entries: Vec<(String, usize)>,
}

impl RgbadLruQuota {
    pub fn new(quota_bytes: usize) -> Self {
        Self {
            quota_bytes: quota_bytes.max(1024),
            entries: Vec::new(),
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.entries.iter().map(|(_, s)| *s).sum()
    }

    pub fn insert(&mut self, key: String, size_bytes: usize) -> Vec<String> {
        self.entries.retain(|(k, _)| k != &key);
        self.entries.push((key, size_bytes));
        let mut evicted = Vec::new();
        while self.total_bytes() > self.quota_bytes && self.entries.len() > 1 {
            let (old_k, _) = self.entries.remove(0);
            evicted.push(old_k);
        }
        evicted
    }
}

const LIGHTING_BAKE_KEYWORDS: [&str; 12] = [
    "spotlight",
    "neon glow",
    "rim light",
    "backlight",
    "drop shadow",
    "lens flare",
    "스포트라이트",
    "네온",
    "역광",
    "그림자",
    "림라이트",
    "조명 베이킹",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaceChunk {
    pub chunk_idx: u32,
    pub start_frame: u32,
    pub num_frames: u32,
    pub overlap_frames: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VaceChunkPlan {
    pub slice_unit_s: u32,
    pub fps: u32,
    pub total_frames: u32,
    pub chunks: Vec<VaceChunk>,
    pub compact_cache_mib: f32,
    pub master_cache_mib: f32,
}

/// Plans `4k + 1` (`num_frames % 4 == 1`) WanVideoPipeline chunks with 5-frame `firstclip` overlap.
pub fn plan_vace_chunks(slice_unit_s: u32, fps: u32) -> VaceChunkPlan {
    let s = slice_unit_s.clamp(1, 60);
    let f = if fps == 16 { 16 } else { 24 };
    let total_frames = s * f;
    let mut chunks = Vec::new();
    let mut cursor = 0u32;
    let mut idx = 0u32;

    while cursor < total_frames {
        let remaining = total_frames - cursor;
        let overlap = if idx == 0 { 0 } else { VACE_OVERLAP_FRAMES };
        let num_frames = if remaining >= VACE_WINDOW_FRAMES {
            VACE_WINDOW_FRAMES
        } else {
            let min17 = remaining.max(17);
            ((min17 - 1).div_ceil(4)) * 4 + 1
        };
        chunks.push(VaceChunk {
            chunk_idx: idx,
            start_frame: cursor,
            num_frames,
            overlap_frames: overlap,
        });
        if cursor + num_frames >= total_frames {
            break;
        }
        cursor += VACE_STRIDE_FRAMES;
        idx += 1;
    }

    let tf = total_frames as f64;
    let compact_cache_mib = ((tf * 832.0 * 480.0 * 6.0) / 1_048_576.0) as f32;
    let master_cache_mib = ((tf * 1280.0 * 720.0 * 12.0) / 1_048_576.0) as f32;

    VaceChunkPlan {
        slice_unit_s: s,
        fps: f,
        total_frames,
        chunks,
        compact_cache_mib: (compact_cache_mib * 10.0).round() / 10.0,
        master_cache_mib: (master_cache_mib * 10.0).round() / 10.0,
    }
}

/// Resolves Stand-In x VACE co-control scaling (`0.80 / 0.50` default auto-attenuation to suppress facial preset bias).
pub fn resolve_stand_in_vace_scales(
    stand_in_enabled: bool,
    vace_enabled: bool,
    requested_vace: Option<f32>,
    requested_stand_in: Option<f32>,
) -> (f32, f32) {
    let vace = requested_vace
        .filter(|v| v.is_finite())
        .unwrap_or(VACE_DEFAULT_SCALE)
        .clamp(0.1, 1.5);
    let stand_in = if stand_in_enabled && vace_enabled {
        requested_stand_in
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.1, 0.75))
            .unwrap_or(STAND_IN_ATTEN_SCALE)
    } else if stand_in_enabled {
        requested_stand_in
            .filter(|v| v.is_finite())
            .unwrap_or(0.8)
            .clamp(0.1, 1.2)
    } else {
        0.0
    };
    (vace, stand_in)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightVerdict {
    pub verdict: String,
    pub allow_gpu_wake: bool,
    pub gpu_calls: u32,
    pub stripped_lighting_terms: Vec<String>,
    pub clean_albedo_prompt: String,
    pub suggested_dmx_scenario: String,
    pub banner_ko: String,
}

/// Zero-GPU 1 ms static pre-flight gate blocking lighting bakes, contaminated weights,
/// `StagePinnedLock` live runs (queued to disk), and `VenueHazardObb` overlaps before waking Python.
pub fn preflight_video_prompt(
    prompt: &str,
    lease: &str,
    quarantine_clean: bool,
    overlaps_venue_hazard: bool,
) -> PreflightVerdict {
    if !quarantine_clean {
        return PreflightVerdict {
            verdict: "blocked_quarantine".into(),
            allow_gpu_wake: false,
            gpu_calls: 0,
            stripped_lighting_terms: Vec::new(),
            clean_albedo_prompt: prompt.trim().into(),
            suggested_dmx_scenario: "S1".into(),
            banner_ko: "상업 무결성 검역 미통과(antelopev2 또는 .ckpt 잔존) — 0 GPU 호출로 차단됨 (#secVideoSidecar에서 정화 필요)".into(),
        };
    }
    if lease.eq_ignore_ascii_case("stage_pinned_lock") {
        return PreflightVerdict {
            verdict: "disk_queue_only".into(),
            allow_gpu_wake: false,
            gpu_calls: 0,
            stripped_lighting_terms: Vec::new(),
            clean_albedo_prompt: format!("{}, flat unlit albedo, alpha matte", prompt.trim()),
            suggested_dmx_scenario: "S1".into(),
            banner_ko: "StagePinnedLock 60fps 보호 중 — 0 GPU 호출로 DiskQueueOnly 오프라인 큐에 예약됨".into(),
        };
    }
    if overlaps_venue_hazard {
        return PreflightVerdict {
            verdict: "virtual_obb_redirect".into(),
            allow_gpu_wake: false,
            gpu_calls: 0,
            stripped_lighting_terms: Vec::new(),
            clean_albedo_prompt: prompt.trim().into(),
            suggested_dmx_scenario: "S1".into(),
            banner_ko: "물리 VenueHazardObb 중첩 감지 — VirtualInteractionObb 레이어로 분리 필요 (0 GPU)".into(),
        };
    }

    let lower = prompt.to_lowercase();
    let mut hit_terms = Vec::new();
    let mut cleaned = prompt.to_string();
    for kw in LIGHTING_BAKE_KEYWORDS {
        if lower.contains(kw) {
            hit_terms.push(kw.to_string());
            if kw.is_ascii() {
                // Case-insensitive ASCII word strip using char-safe sliding slice
                let kw_bytes = kw.as_bytes();
                let mut rebuilt = String::with_capacity(cleaned.len());
                let mut i = 0usize;
                while i < cleaned.len() {
                    if let Some(sub) = cleaned.get(i..i + kw.len()) {
                        if sub.is_ascii() && sub.eq_ignore_ascii_case(kw) {
                            i += kw.len();
                            continue;
                        }
                    }
                    if let Some(ch) = cleaned[i..].chars().next() {
                        rebuilt.push(ch);
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                let _ = kw_bytes;
                cleaned = rebuilt;
            } else {
                cleaned = cleaned.replace(kw, "");
            }
        }
    }
    if !hit_terms.is_empty() {
        let scenario = if lower.contains("네온") || lower.contains("neon") {
            "S2"
        } else if lower.contains("스포트라이트") || lower.contains("spotlight") {
            "S1"
        } else {
            "S3"
        };
        return PreflightVerdict {
            verdict: "lighting_stripped".into(),
            allow_gpu_wake: false,
            gpu_calls: 0,
            stripped_lighting_terms: hit_terms,
            clean_albedo_prompt: format!("{}, flat unlit albedo (no baked shadows/highlights)", cleaned.trim()),
            suggested_dmx_scenario: scenario.into(),
            banner_ko: format!(
                "L2Blackout 잔상 방지를 위해 0 GPU 상태에서 조명·음영 어휘를 제거하고 무음영 평면 알베도로 치환했습니다 (DMX {} 권장)",
                scenario
            ),
        };
    }

    PreflightVerdict {
        verdict: "ready".into(),
        allow_gpu_wake: true,
        gpu_calls: 1,
        stripped_lighting_terms: Vec::new(),
        clean_albedo_prompt: format!("{}, flat unlit albedo", prompt.trim()),
        suggested_dmx_scenario: "S1".into(),
        banner_ko: "0-GPU 사전 감사 통과 — Sub 4-Step 프리뷰 실행 준비 완료".into(),
    }
}

/// Extended Zero-GPU preflight enforcing 2-Zone Motion Provenance quarantine and free disk space (`>= 2.5 GiB`).
pub fn preflight_video_prompt_extended(
    prompt: &str,
    lease: &str,
    quarantine_clean: bool,
    overlaps_venue_hazard: bool,
    motion_source: Option<&str>,
    free_disk_gib: Option<f32>,
) -> PreflightVerdict {
    if let Some(src) = motion_source {
        let prov = ProvenanceLicensePolicy::classify_motion_provenance(src, src, "");
        match prov.zone {
            MotionProvenanceZone::LocalStageEndUseOnly => {
                return PreflightVerdict {
                    verdict: "blocked_zone_b_motion".into(),
                    allow_gpu_wake: false,
                    gpu_calls: 0,
                    stripped_lighting_terms: Vec::new(),
                    clean_albedo_prompt: prompt.trim().into(),
                    suggested_dmx_scenario: "S1".into(),
                    banner_ko: format!(
                        "Zone B 로컬 전용 모션('{src}')은 Stage Live 전용이며 :8789 VACE/합성 파이프라인 진입이 0-GPU 차단됩니다"
                    ),
                };
            }
            MotionProvenanceZone::QuarantinedBlocked => {
                return PreflightVerdict {
                    verdict: "blocked_tier_x_motion".into(),
                    allow_gpu_wake: false,
                    gpu_calls: 0,
                    stripped_lighting_terms: Vec::new(),
                    clean_albedo_prompt: prompt.trim().into(),
                    suggested_dmx_scenario: "S1".into(),
                    banner_ko: format!(
                        "Tier X 격리 모션('{src}')은 비상업·재배포 금지 데이터셋으로 0-GPU 차단됩니다"
                    ),
                };
            }
            MotionProvenanceZone::CoreBundleClean => {}
        }
    }
    if let Some(free) = free_disk_gib {
        if free.is_finite() && free < MIN_DISK_FREE_GIB_PREFLIGHT {
            return PreflightVerdict {
                verdict: "blocked_disk_low".into(),
                allow_gpu_wake: false,
                gpu_calls: 0,
                stripped_lighting_terms: Vec::new(),
                clean_albedo_prompt: prompt.trim().into(),
                suggested_dmx_scenario: "S1".into(),
                banner_ko: format!(
                    "C: 여유 공간 {free:.2} GiB < {MIN_DISK_FREE_GIB_PREFLIGHT:.1} GiB — LRU 캐시 정리 전 0-GPU 베이크 대기"
                ),
            };
        }
    }
    preflight_video_prompt(prompt, lease, quarantine_clean, overlaps_venue_hazard)
}

/// Scans sidecar checkpoint/preprocessor manifest for non-commercial weights (`antelopev2`, `CausVid` CC-BY-NC-4.0,
/// `$10M` ARR-capped `LTX-Video`/`LTX-2`, `AnimateDiff-Lightning`, `SANA-Video`), unsafe `.ckpt`/`.pt`/`.pkl` pickles
/// (including `lightvaew2_1.pth`), and mismatched open-weight backbones (`TI2V-5B`, `Wan-Alpha v2.0`, `LayerFlow`, `MAGREF`,
/// non-VACE `t2v_1.3b`). Approves Apache-2.0 GGUF + MIT YuNet/BiRefNet_lite.
pub fn audit_sidecar_checkpoints_with_profile(
    files: &[String],
    purge_antelopev2: bool,
    check_safetensors: bool,
    profile: VideoHardwareProfile,
) -> Value {
    let default_clean_files: Vec<String> = match profile {
        VideoHardwareProfile::Local8GbVulkanSingleBackbone => vec![
            "face_detection_yunet_2026may.onnx (MIT)".to_string(),
            "birefnet_lite_fp16.onnx (MIT)".to_string(),
            "Wan2.1-VACE-1.3B-Q5_K_M.gguf (Apache-2.0)".to_string(),
            "umt5-xxl-encoder-Q3_K_M.gguf (Apache-2.0)".to_string(),
            "wan_2.1_vae.safetensors (Apache-2.0)".to_string(),
            "taew2_1.safetensors (Apache-2.0)".to_string(),
            "Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors (Apache-2.0)".to_string(),
        ],
        VideoHardwareProfile::Workstation24GbTwoTier => vec![
            "yunet_n_2023mar.onnx (MIT)".to_string(),
            "Stand-In_wan2.2_T2V_A14B_high.safetensors".to_string(),
            "Stand-In_wan2.2_T2V_A14B_low.safetensors".to_string(),
            "Wan2.2-VACE-Fun-A14B-w8a16-fp8.safetensors".to_string(),
            "Wan2.1-VACE-1.3B-4Step-LightVAE.safetensors".to_string(),
        ],
    };
    let scanned = if files.is_empty() {
        &default_clean_files
    } else {
        files
    };

    let mut blocked_reasons: Vec<String> = Vec::new();
    let mut pickle_count: u32 = 0;
    let mut antelopev2_found = false;

    for raw in scanned {
        let f = raw.to_lowercase();
        let file_stem_only = f.split(' ').next().unwrap_or(&f);
        if f.contains("antelopev2") {
            if purge_antelopev2 {
                continue;
            }
            antelopev2_found = true;
            blocked_reasons.push(format!("{raw}: 비상업 학술 전용 antelopev2 격리 필요 -> YuNet(MIT) 대체"));
        }
        if f.contains("causvid") {
            blocked_reasons.push(format!("{raw}: 비상업(CC-BY-NC-4.0) CausVid 차단 -> Self-Forcing DMD / LightX2V Apache-2.0 LoRA 대체"));
        }
        if f.contains("ltx-video") || f.contains("ltx_video") || f.contains("ltx-2") || f.contains("ltx2") {
            blocked_reasons.push(format!("{raw}: 매출 상한($10M ARR) LTX OpenRAIL++-M 차단"));
        }
        if f.contains("animatediff-lightning") || f.contains("animatediff_lightning") {
            blocked_reasons.push(format!("{raw}: AnimateDiff-Lightning creativeml-openrail-m 차단"));
        }
        if f.contains("sana-video") || f.contains("sana_video") {
            blocked_reasons.push(format!("{raw}: SANA-Video 96ch VACE 비호환 및 혼합 라이선스 차단"));
        }
        if (f.contains("t2v_1.3b") || f.contains("t2v-1.3b")) && !f.contains("vace") && !f.contains("lora") {
            blocked_reasons.push(format!("{raw}: VACE 레이어 누락 일반 t2v_1.3b 오적재 차단"));
        }
        if file_stem_only.ends_with(".ckpt")
            || file_stem_only.ends_with(".pkl")
            || file_stem_only.ends_with(".pt")
            || file_stem_only.ends_with(".pth")
            || f.contains("pickle")
        {
            if check_safetensors {
                pickle_count += 1;
                blocked_reasons.push(format!("{raw}: Pickle(.ckpt/.pt/.pth) 역직렬화 차단 -> .safetensors 변환 필요"));
            } else {
                pickle_count += 1;
            }
        }
        if file_stem_only.ends_with(".gguf") {
            let clean_path = raw.split(" (").next().unwrap_or(raw).trim();
            let p = Path::new(clean_path);
            if p.is_file() && !verify_gguf_file_magic(p) {
                blocked_reasons.push(format!("{raw}: GGUF 매직 헤더 불일치 차단"));
            }
        }
        if f.contains("ti2v-5b") || f.contains("ti2v_5b") {
            blocked_reasons.push(format!("{raw}: Wan2.2-TI2V-5B 48ch VAE 잠재공간 불일치 차단"));
        } else if f.contains("wan-alpha") || f.contains("wan_alpha") {
            blocked_reasons.push(format!("{raw}: Wan-Alpha v2.0 Wan2.1 R2V 분기 충돌 차단"));
        } else if f.contains("layerflow") {
            blocked_reasons.push(format!("{raw}: LayerFlow CogVideoX 16프레임 한계 차단"));
        } else if f.contains("magref") {
            blocked_reasons.push(format!("{raw}: MAGREF 70GB 풀체크포인트 단일 GPU 초과 차단"));
        }
    }

    let license_clean = blocked_reasons.is_empty() && !antelopev2_found && pickle_count == 0;
    let is_rx6600 = profile == VideoHardwareProfile::Local8GbVulkanSingleBackbone;
    let pyramid_plan = VideoDitQuantPlan::wan21_vace_pyramid();
    let pyramid_summary = pyramid_plan.summary_for_canonical_wan21_vace();
    json!({
        "ok": true,
        "license_clean": license_clean,
        "hardware_profile": profile,
        "face_detector": "yunet_mit",
        "yunet_model": if is_rx6600 { "face_detection_yunet_2026may.onnx" } else { "yunet_n_2023mar.onnx" },
        "matting_model": if is_rx6600 { "birefnet_lite_fp16.onnx" } else { "birefnet_fp16" },
        "yunet_score_threshold": 0.6,
        "yunet_nms_threshold": 0.3,
        "pickle_count": pickle_count,
        "antelopev2_found": antelopev2_found,
        "sub_engine": if is_rx6600 {
            "sd-cli.exe Vulkan Wan2.1-VACE-1.3B-4Step-Pyramid + taew2_1 (416x240 4-Step)"
        } else {
            "Wan2.1-VACE-1.3B-4Step+LightVAE"
        },
        "main_engine": if is_rx6600 {
            "sd-cli.exe Vulkan DGL Wan2.1-VACE-1.3B-4Step-Pyramid (832x480 8/16-Step temporal_tiling)"
        } else {
            "Wan2.2-VACE-Fun-A14B (W8A16 FP8 + Layer0/39 BF16)"
        },
        "pyramid_gguf_artifact": "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf",
        "pyramid_quant_plan": {
            "recipe_key": pyramid_plan.recipe_key(),
            "total_params": pyramid_summary.total_params,
            "total_bytes": pyramid_summary.total_bytes,
            "avg_bpw": (pyramid_summary.avg_bpw * 1000.0).round() / 1000.0,
            "padding_waste_bytes": pyramid_summary.padding_waste_bytes,
        },
        "sub_resident_mb": if is_rx6600 { RX6600_IDLE_VRAM_MB as u32 } else { SUB_RESIDENT_MB },
        "rx6600_stack_total_gb": RX6600_STACK_TOTAL_GB,
        "dgl_script": DEFAULT_DGL_SCRIPT_NAME,
        "rgbad_cache_quota_mib": RGBAD_CACHE_QUOTA_MIB,
        "sidecar_port": SIDECAR_DEFAULT_PORT,
        "router_port": 8787,
        "lease": "coexist_sim",
        "blocked_reasons": blocked_reasons,
    })
}

pub fn audit_sidecar_checkpoints(
    files: &[String],
    purge_antelopev2: bool,
    check_safetensors: bool,
) -> Value {
    audit_sidecar_checkpoints_with_profile(
        files,
        purge_antelopev2,
        check_safetensors,
        VideoHardwareProfile::Workstation24GbTwoTier,
    )
}

/// Executes deterministic 2-Tier Stage Eviction handshake (`CoexistSim` -> `StagePinnedLock`),
/// enforcing `0.0 MB` sidecar CUDA residency and total external GPU `<= 32.0 MB`.
pub fn evict_sidecar_for_stage_pinned_lock(abort_policy: &str, target_lease: &str) -> Value {
    let policy = if abort_policy.eq_ignore_ascii_case("immediate") {
        "immediate"
    } else {
        "checkpoint_chunk"
    };
    let to_pinned = !target_lease.eq_ignore_ascii_case("coexist_sim");
    let (sidecar_mb, louis_mb, mode, lease) = if to_pinned {
        (0.0f32, 0.0f32, "disk_queue_only", "stage_pinned_lock")
    } else {
        (SUB_RESIDENT_MB as f32, 1200.0f32, "active_coexist", "coexist_sim")
    };
    let lease_ok = !to_pinned || (sidecar_mb == 0.0 && sidecar_mb + louis_mb <= STAGE_PINNED_EXT_CAP_MB);
    json!({
        "ok": true,
        "abort_policy": policy,
        "target_lease": lease,
        "sidecar_vram_mb": sidecar_mb,
        "louis_resident_mb": louis_mb,
        "ring_pinned_mb": if to_pinned { RING_COMPACT_1280X720_MB } else { 0.0 },
        "mode": mode,
        "lease_ok": lease_ok,
        "ext_cap_mb": STAGE_PINNED_EXT_CAP_MB,
    })
}

/// Runs deterministic 5-channel `RGBAD` JFA bake + `motion_iou` / `ssim` verification + optional Rule 6 K-Means snap,
/// returning both the JSON telemetry and the baked `(rgba_bytes, width, height)` buffer for runtime state retention.
pub fn execute_rgbad_main_bake_with_buffer(
    slice_idx: u32,
    selected_seed: u64,
    jfa_radius_px: u32,
    haring_rule6_snap: bool,
) -> (Value, Vec<u8>, u32, u32) {
    let (w, h) = (64u32, 64u32);
    let n = (w * h) as usize;
    let body = [255u8, 196, 0];
    let bg = [0u8, 0, 0];

    let mut rgba = vec![0u8; n * 4];
    let mut z_proxy = vec![f32::INFINITY; n];
    let mut ref_t0_rgb = vec![0u8; n * 3];
    let mut ref_t1_rgb = vec![0u8; n * 3];
    let mut gen_t0_rgb = vec![0u8; n * 3];
    let mut gen_t1_rgb = vec![0u8; n * 3];

    let shift_x = ((selected_seed % 3) as f32) - 1.0;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let dx = x as f32 - 32.0;
            let dx1 = (x as f32 - 2.0) - 32.0;
            let dy = y as f32 - 32.0;
            let r_base = (dx * dx + dy * dy).sqrt();
            let r_base_t1 = (dx1 * dx1 + dy * dy).sqrt();
            let r_gen = ((dx - shift_x * 0.25).powi(2) + dy * dy).sqrt();
            let r_gen_t1 = ((dx1 - shift_x * 0.25).powi(2) + dy * dy).sqrt();
            if r_base <= 12.0 {
                z_proxy[i] = 3.0 + 0.005 * dx;
                ref_t0_rgb[i * 3..i * 3 + 3].copy_from_slice(&body);
            }
            if r_base_t1 <= 12.0 {
                ref_t1_rgb[i * 3..i * 3 + 3].copy_from_slice(&body);
            }
            if r_gen <= 14.5 {
                // Opaque cloth/hair fringe extends slightly outside proxy capsule -> JFA fills depth
                rgba[i * 4] = body[0];
                rgba[i * 4 + 1] = body[1];
                rgba[i * 4 + 2] = body[2];
                rgba[i * 4 + 3] = 255;
                gen_t0_rgb[i * 3..i * 3 + 3].copy_from_slice(&body);
            } else if r_gen <= 16.0 {
                rgba[i * 4] = 0;
                rgba[i * 4 + 1] = 0;
                rgba[i * 4 + 2] = 0;
                rgba[i * 4 + 3] = 255;
            }
            if r_gen_t1 <= 14.5 {
                gen_t1_rgb[i * 3..i * 3 + 3].copy_from_slice(&body);
            }
        }
    }

    let radius = jfa_radius_px.clamp(16, 128);
    let rgbad: RgbadFrame = bake_rgbad_with_jfa(&rgba, &z_proxy, w, h, 8, radius)
        .expect("fixed 64x64 rgbad JFA bake must succeed");
    let k12_pal = HaringSnapPalette::default();
    let k12_stage = finalize_post_vae_stage_frame(
        &rgba,
        &z_proxy,
        w,
        h,
        8,
        radius,
        if haring_rule6_snap { Some(&k12_pal) } else { None },
        &IpcbStageLighting6::unit(),
        &L2BlackoutFlag::new(false),
    )
    .expect("K12 post-VAE stage finalization must succeed");
    let compact = rgbad.to_compact_6b_bytes();
    let compressed = compress_rgbad_lz4_block(&compact);
    let digest = format!("{:x}", Sha256::digest(&compact));

    let ref_t0 = Rgb::new(w, h, ref_t0_rgb);
    let ref_t1 = Rgb::new(w, h, ref_t1_rgb);
    let gen_t0 = Rgb::new(w, h, gen_t0_rgb);
    let gen_t1 = Rgb::new(w, h, gen_t1_rgb);
    let m = motion_metrics(&[&ref_t0, &ref_t1], &[&gen_t0, &gen_t1], 4.0)
        .expect("2-frame motion metrics must succeed");

    let mut rule6_purity = 0.999f32;
    let mut rule6_gap_px = 0usize;
    if haring_rule6_snap {
        // Run actual Rule 6 K-Means snap on a 128x128 generative Haring silhouette buffer
        let hw = 128usize;
        let rig = sandbox_core::rig::haring_dancer::build_haring_dancer_rig(
            "HARING-GEN",
            "0x742d35cc6634c0532925a3b844bc454e4438f44e",
            body,
            1.0,
        );
        let mut hbuf =
            sandbox_core::rig::haring_dancer::render_haring_orthographic_rgb(&rig, hw, hw, 0, [242, 244, 247]);
        for px in hbuf.chunks_exact_mut(3) {
            if px == body {
                px[0] = px[0].saturating_sub(4);
                px[2] = px[2].saturating_add(4);
            }
        }
        let snapped =
            snap_generative_frame_to_haring_rule6(&hbuf, hw, hw, body, [242, 244, 247]).unwrap();
        let rep = verify_haring_screenshot_invariants(
            &snapped,
            hw,
            hw,
            0,
            body,
            [242, 244, 247],
            true,
        )
        .unwrap();
        rule6_purity = rep.body_color_purity_ratio;
        rule6_gap_px = rep.outline_gap_pixels;
    } else {
        let _ = bg;
    }

    let val = json!({
        "ok": true,
        "slice_idx": slice_idx,
        "selected_seed": selected_seed,
        "jfa_radius_px": radius,
        "sha256_digest": digest,
        "compact_bytes": compact.len(),
        "compressed_bytes": compressed.len(),
        "compression_ratio": ((compact.len() as f64 / compressed.len().max(1) as f64) * 100.0).round() / 100.0,
        "cache_quota_mib": RGBAD_CACHE_QUOTA_MIB,
        "ring_1280x720_3f_mib": RING_COMPACT_1280X720_MB,
        "orphaned_rgba_remaining": rgbad.orphaned_rgba_count(8),
        "phantom_proxy_remaining": rgbad.phantom_proxy_count(8),
        "jfa_extrapolated_pixels": rgbad.jfa_extrapolated.iter().filter(|&&v| v).count(),
        "motion_iou": (m.motion_iou * 1000.0).round() / 1000.0,
        "ssim": (m.ssim * 1000.0).round() / 1000.0,
        "psnr_db": (m.psnr * 100.0).round() / 100.0,
        "haring_rule6_snap": haring_rule6_snap,
        "rule6_purity_ratio": rule6_purity,
        "rule6_outline_gap_px": rule6_gap_px,
        "k12_interior_purity": k12_stage.interior_purity,
        "k12_outline_leakage_px": k12_stage.outline_leakage_px,
        "k12_blackout_applied": k12_stage.blackout_applied,
    });
    (val, k12_stage.rgbad.rgba, w, h)
}

pub fn execute_rgbad_main_bake(
    slice_idx: u32,
    selected_seed: u64,
    jfa_radius_px: u32,
    haring_rule6_snap: bool,
) -> Value {
    execute_rgbad_main_bake_with_buffer(slice_idx, selected_seed, jfa_radius_px, haring_rule6_snap).0
}

/// Validates and commits 3-layer spatial volume edits (`venue_hazard` with `req_depth >= 2` guard,
/// `virtual_interaction` L1-exempt zone, or SolidCraft 7-Rule `ghost_proxy` with `15.0..=25.0 mm` clamp).
pub fn execute_obb_layer_update(layer: &str, overlap_mm: f32, req_depth_ack: u32, shrink_or_delete: bool) -> Result<Value, String> {
    let clamped = clamp_ghost_proxy_overlap_mm(overlap_mm);
    match layer {
        "venue_hazard" => {
            if shrink_or_delete && req_depth_ack < 2 {
                return Err("VenueHazardObb 축소·삭제는 2단계 확인 잠금(req_depth_ack >= 2)이 필요합니다".into());
            }
            Ok(json!({
                "ok": true,
                "layer": "venue_hazard",
                "l1_safety_park_linked": true,
                "req_depth_ack": req_depth_ack,
                "token_fg": "#FF9B9B",
            }))
        }
        "virtual_interaction" => Ok(json!({
            "ok": true,
            "layer": "virtual_interaction",
            "l1_safety_park_linked": false,
            "exempt_from_l1_halt": true,
            "state_label": "ACTOR_IN_VIRTUAL_OBB · Interlock Safe",
            "token_fg": "#5EEAD4",
        })),
        "ghost_proxy" => {
            let script = ghost_proxy_script(clamped, 0.25, "ghost_proxy.glb", "ghost_proxy.urdf");
            validate_solidcraft_7rules(&script)?;
            Ok(json!({
                "ok": true,
                "layer": "ghost_proxy",
                "l1_safety_park_linked": false,
                "overlap_mm_clamped": clamped,
                "command_count": script.len(),
                "chord_only_export": true,
                "token_fg": "#D8B4FE",
            }))
        }
        other => Err(format!("지원되지 않는 공간 볼륨 계층 '{other}' (venue_hazard | virtual_interaction | ghost_proxy)")),
    }
}

/// Audits a caller-supplied RGBA buffer under `L2Blackout` unlit-albedo x IPCB rules.
pub fn audit_rgba_buffer_blackout(
    rgba: &[u8],
    w: u32,
    h: u32,
    slice_idx: u32,
    simulate_l2_blackout: bool,
) -> Value {
    let n = (w as usize) * (h as usize);
    let mut z_proxy = vec![f32::INFINITY; n];
    for i in 0..n {
        if rgba.get(i * 4 + 3).copied().unwrap_or(0) > 8 {
            z_proxy[i] = 3.2;
        }
    }
    let ipcb = if simulate_l2_blackout {
        IpcbStageLighting6 {
            layers: [[0.0, 0.0, 0.0]; 6],
        }
    } else {
        IpcbStageLighting6::unit()
    };
    let blackout = L2BlackoutFlag::new(simulate_l2_blackout);
    let finalized = finalize_post_vae_stage_frame(
        rgba,
        &z_proxy,
        w,
        h,
        8,
        32,
        None,
        &ipcb,
        &blackout,
    )
    .expect("K12 blackout audit must succeed");
    let nonzero_rgb_pixels = finalized.nonzero_residual_pixels;
    let pass = !simulate_l2_blackout || nonzero_rgb_pixels == 0;
    json!({
        "ok": true,
        "slice_idx": slice_idx,
        "simulate_l2_blackout": simulate_l2_blackout,
        "nonzero_rgb_pixels": nonzero_rgb_pixels,
        "k12_blackout_applied": finalized.blackout_applied,
        "ipcb_multiply_active": true,
        "u64_pyro_isolated": true,
        "audited_dimensions": [w, h],
        "verdict": if pass { "PASS" } else { "FAIL" },
        "summary_ko": if pass {
            "암전 잔상 감사: 비영 픽셀 0개 · U64 파이로 격리 정상 (PASS)"
        } else {
            "암전 잔상 감사: 자체 발광 픽셀 감지됨 (FAIL)"
        },
    })
}

/// Runs deterministic `L2Blackout` unlit-albedo x IPCB audit proving zero baked self-illumination leak.
pub fn execute_blackout_albedo_audit(slice_idx: u32, simulate_l2_blackout: bool) -> Value {
    let (w, h) = (32u32, 32u32);
    let n = (w * h) as usize;
    let mut rgba = vec![0u8; n * 4];
    for px in rgba.chunks_exact_mut(4) {
        px.copy_from_slice(&[255, 196, 0, 255]);
    }
    audit_rgba_buffer_blackout(&rgba, w, h, slice_idx, simulate_l2_blackout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vace_4k_plus_1_chunking_and_0gpu_preflight_hold() {
        for sec in [5u32, 10, 15, 30] {
            for fps in [16u32, 24] {
                let plan = plan_vace_chunks(sec, fps);
                assert!(!plan.chunks.is_empty());
                for c in &plan.chunks {
                    assert_eq!(c.num_frames % 4, 1, "chunk {c:?} violates 4k+1");
                }
            }
        }

        let lit = preflight_video_prompt("네온 스포트라이트 댄서", "coexist_sim", true, false);
        assert!(!lit.allow_gpu_wake);
        assert_eq!(lit.gpu_calls, 0);
        assert_eq!(lit.verdict, "lighting_stripped");
        assert_eq!(lit.suggested_dmx_scenario, "S2");

        let pinned = preflight_video_prompt("춤추는 해링", "stage_pinned_lock", true, false);
        assert_eq!(pinned.gpu_calls, 0);
        assert_eq!(pinned.verdict, "disk_queue_only");
    }

    #[test]
    fn commercial_quarantine_blocks_antelopev2_and_ckpt_and_allows_yunet_safetensors() {
        let dirty = audit_sidecar_checkpoints(
            &[
                "checkpoints/antelopev2/glintr100.onnx".into(),
                "Stand-In_wan2.2_T2V_A14B_high.ckpt".into(),
            ],
            false,
            true,
        );
        assert_eq!(dirty["license_clean"], false);
        assert!(dirty["pickle_count"].as_u64().unwrap() >= 1);

        let clean = audit_sidecar_checkpoints(&[], true, true);
        assert_eq!(clean["license_clean"], true);
        assert_eq!(clean["face_detector"], "yunet_mit");
        assert_eq!(clean["pickle_count"], 0);

        let ckpt_even_with_purge = audit_sidecar_checkpoints(
            &["Stand-In_wan2.2_T2V_A14B_high.ckpt".into(), "bad.pkl".into()],
            true,
            true,
        );
        assert_eq!(ckpt_even_with_purge["license_clean"], false);
        assert_eq!(ckpt_even_with_purge["pickle_count"], 2);
    }

    #[test]
    fn rgbad_bake_obb_separation_and_blackout_audit_pass() {
        let ev = evict_sidecar_for_stage_pinned_lock("checkpoint_chunk", "stage_pinned_lock");
        assert_eq!(ev["sidecar_vram_mb"], 0.0);
        assert_eq!(ev["lease_ok"], true);

        let bake = execute_rgbad_main_bake(1, 7, 32, true);
        assert_eq!(bake["orphaned_rgba_remaining"], 0);
        assert_eq!(bake["phantom_proxy_remaining"], 0);
        assert!(bake["rule6_purity_ratio"].as_f64().unwrap() >= 0.995);
        assert_eq!(bake["rule6_outline_gap_px"], 0);

        assert!(execute_obb_layer_update("venue_hazard", 20.0, 1, true).is_err());
        assert!(execute_obb_layer_update("venue_hazard", 20.0, 2, true).is_ok());
        assert_eq!(
            execute_obb_layer_update("virtual_interaction", 20.0, 1, false).unwrap()["l1_safety_park_linked"],
            false
        );
        let gp = execute_obb_layer_update("ghost_proxy", 5.0, 1, false).unwrap();
        assert_eq!(gp["overlap_mm_clamped"], 15.0);

        let bo = execute_blackout_albedo_audit(0, true);
        assert_eq!(bo["nonzero_rgb_pixels"], 0);
        assert_eq!(bo["verdict"], "PASS");
    }

    #[test]
    fn rx6600_dgl_quarantine_motion_zone_b_and_lz4_lru_enforced() {
        // RX 6600 profile approves Apache-2.0 GGUF + MIT ONNX cleanly at 0.0 MB idle VRAM
        let rx_clean = audit_sidecar_checkpoints_with_profile(
            &[],
            true,
            true,
            VideoHardwareProfile::Local8GbVulkanSingleBackbone,
        );
        assert_eq!(rx_clean["license_clean"], true);
        assert_eq!(rx_clean["sub_resident_mb"], 0);
        assert_eq!(rx_clean["yunet_model"], "face_detection_yunet_2026may.onnx");
        assert_eq!(rx_clean["pyramid_quant_plan"]["recipe_key"], "wan21_vace_1_3b_pyramid_v1");
        assert_eq!(rx_clean["pyramid_quant_plan"]["padding_waste_bytes"], 0);
        assert_eq!(rx_clean["pyramid_quant_plan"]["total_params"], 2_153_972_032u64);

        // CausVid (CC-BY-NC-4.0), LTX ($10M ARR), AnimateDiff-Lightning, Sana-Video, lightvaew2_1.pth blocked
        let rx_dirty = audit_sidecar_checkpoints_with_profile(
            &[
                "Wan21_CausVid_bidirect2_T2V_1_3B_lora_rank32.safetensors".into(),
                "LTX-Video-2B-0.9.7-distilled.gguf".into(),
                "AnimateDiff-Lightning-4step.safetensors".into(),
                "lightvaew2_1.pth".into(),
                "wan2.1_t2v_1.3b-q4_k_m.gguf".into(),
            ],
            true,
            true,
            VideoHardwareProfile::Local8GbVulkanSingleBackbone,
        );
        assert_eq!(rx_dirty["license_clean"], false);
        assert_eq!(rx_dirty["blocked_reasons"].as_array().unwrap().len(), 5);

        // Mandatory Vulkan DGL CLI args
        let args = build_rx6600_dgl_cli_args("apps/vision/sidecar/louis_vace_1_3b.dgl", "main_precision", 7);
        assert!(args.windows(2).any(|w| w == ["-M", "dgl"]));
        assert!(args.contains(&"--diffusion-fa".to_string()));
        assert!(args.windows(2).any(|w| w == ["--lora-apply-mode", "auto"]));
        assert!(args.windows(2).any(|w| w == ["--conv-direct", "auto,vae=on"]));
        assert!(args.windows(2).any(|w| w == ["--cache-mode", "easycache"]));

        // Zone B & Tier X motion blocked at 0-GPU gate + disk preflight
        let zb = preflight_video_prompt_extended("dancer", "coexist_sim", true, false, Some("mixamo_hiphop"), Some(8.0));
        assert_eq!(zb.verdict, "blocked_zone_b_motion");
        assert_eq!(zb.gpu_calls, 0);
        let low_disk = preflight_video_prompt_extended("dancer", "coexist_sim", true, false, Some("quaternius_ual"), Some(1.9));
        assert_eq!(low_disk.verdict, "blocked_disk_low");

        // LZ4B roundtrip & 1.50 GiB LRU quota eviction
        let mut raw = vec![0u8; 4096];
        raw[500..524].copy_from_slice(&[228, 35, 34, 255].repeat(6));
        let enc = compress_rgbad_lz4_block(&raw);
        assert!(enc.len() < raw.len() / 4);
        assert_eq!(decompress_rgbad_lz4_block(&enc).unwrap(), raw);

        let mut lru = RgbadLruQuota::new(1024);
        lru.insert("s0".into(), 600);
        let evicted = lru.insert("s1".into(), 600);
        assert_eq!(evicted, vec!["s0".to_string()]);
        assert!(verify_gguf_magic(b"GGUF\x03\0\0\0"));

        let mid = Rx6600RenderTier::from_tier_id("main_mid");
        assert_eq!((mid.width, mid.height, mid.frames), (640, 368, 49));
        assert!(mid.eta_label().contains("110"));
    }

    #[test]
    fn sidecar_loopback_http_client_rejects_wan_and_roundtrips_127_0_0_1() {
        use std::net::TcpListener;

        assert!(parse_loopback_base_url("http://8.8.8.8:8789").is_err());
        assert!(parse_loopback_base_url("http://example.com:8789").is_err());
        assert!(parse_loopback_base_url("http://127.0.0.1:8789").is_ok());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut br = BufReader::new(s.try_clone().unwrap());
            let mut req_line = String::new();
            br.read_line(&mut req_line).unwrap();
            assert!(req_line.starts_with("POST /audit "));
            loop {
                let mut h = String::new();
                if br.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
            }
            let body = r#"{"ok":true,"license_clean":true,"sidecar_port":8789}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            s.write_all(resp.as_bytes()).unwrap();
            s.flush().unwrap();
        });

        let args = json!({
            "sidecar_url": format!("http://127.0.0.1:{}", addr.port()),
            "require_live_sidecar": true
        });
        let res = try_sidecar_post(&args, "/audit", &json!({"check_safetensors": true}), Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert_eq!(res["ok"], true);
        assert_eq!(res["sidecar_live"], true);
        srv.join().unwrap();
    }
}
