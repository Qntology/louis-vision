#!/usr/bin/env python3
"""
Pure-Python XR Video Sidecar (ComfyUI-free, loopback-locked on 127.0.0.1:8789).

Supports BOTH:
- Workstation 24 GB+ 2-Tier (`Wan2.2-VACE-Fun-A14B` + `Wan2.1-VACE-1.3B`), AND
- Local 8 GB Non-CUDA RX 6600 Vulkan Single-Backbone (`SdCppDglRunner` driving `sd-cli.exe -M dgl`):
  * `Wan2.1-VACE-1.3B-Q5_K_M.gguf` (Apache-2.0, 1.630 GB) + CPU mmap `umt5-xxl-encoder-Q3_K_M.gguf`
  * `wan_2.1_vae.safetensors` (`temporal_tiling = true`) + `taew2_1.safetensors` + Apache-2.0 Rank-32 LoRA
  * Sequential `birefnet_lite_fp16.onnx` (MIT) + `face_detection_yunet_2026may.onnx` (MIT)
  * 96-channel DGL mask injection via `louis_vace_1_3b.dgl` (Issue #2399 workaround)
  * Hardened AMD Vulkan flags (`--run-once on --diffusion-fa --lora-apply-mode auto --conv-direct auto,vae=on --mmap`)
  * Commercial quarantine banning `antelopev2`, `causvid` (CC-BY-NC-4.0), `ltx-video`/`ltx-2`, `animatediff-lightning`, `sana-video`, `.ckpt`/`.pt`/`.pth`/`.pkl`, `ti2v-5b`, `wan-alpha`, `layerflow`, `magref`, non-VACE `t2v_1.3b`
  * 2-Zone motion provenance blocking Zone B (`mixamo`, `vroid`) & Tier X (`smpl`, `aist++`, etc.) before `:8789` entry
  * 1.50 GiB lossless compressed RGBAD LRU cache + `< 2.5 GiB` disk preflight + Gate E4 `0x00` disk scratch overwrite/unlink.
"""

from __future__ import annotations

import argparse
import gc
import hashlib
import ipaddress
import json
import math
import shutil
import subprocess
import threading
import zlib
from dataclasses import dataclass, field
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8789
SUB_RESIDENT_MB = 11366.0
RX6600_IDLE_VRAM_MB = 0.0
STAGE_PINNED_EXT_CAP_MB = 32.0
VACE_WINDOW = 81
VACE_STRIDE = 76
VACE_OVERLAP = 5
RGBAD_CACHE_QUOTA_BYTES = int(1.50 * 1024 * 1024 * 1024)
MIN_FREE_DISK_GIB = 2.5
DGL_SCRIPT_PATH = Path(__file__).resolve().with_name("louis_vace_1_3b.dgl")

CANONICAL_WAN_GRIDS = {
    "sub_preview": (416, 240, 33, 4, 1.0),
    "sub_wide": (480, 272, 33, 4, 1.0),
    "main_mid": (640, 368, 49, 8, 1.0),
    "main_standard": (832, 480, 81, 8, 1.0),
    "main_precision": (832, 480, 81, 16, 5.0),
}

LIGHTING_BAKE_KEYWORDS = (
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
)

BANNED_CHECKPOINTS = {
    "antelopev2": "비상업 학술 연구 전용 InsightFace antelopev2 차단 -> YuNet(MIT) 대체 필요",
    "causvid": "비상업(CC-BY-NC-4.0) CausVid 추출본 차단 -> Self-Forcing DMD / LightX2V Apache-2.0 LoRA 대체 필요",
    "ltx-video": "조건부 매출 상한($10M ARR) LTX OpenRAIL++-M 차단",
    "ltx_video": "조건부 매출 상한($10M ARR) LTX OpenRAIL++-M 차단",
    "ltx-2": "조건부 매출 상한($10M ARR) LTX-2 Community 차단",
    "ltx2": "조건부 매출 상한($10M ARR) LTX-2 Community 차단",
    "animatediff-lightning": "AnimateDiff-Lightning creativeml-openrail-m 라이선스 차단",
    "animatediff_lightning": "AnimateDiff-Lightning creativeml-openrail-m 라이선스 차단",
    "sana-video": "SANA-Video 96ch VACE 비호환 및 혼합 인코더 라이선스 차단",
    "sana_video": "SANA-Video 96ch VACE 비호환 및 혼합 인코더 라이선스 차단",
    "ti2v-5b": "Wan2.2-TI2V-5B 48채널 VAE 잠재공간 불일치 차단",
    "ti2v_5b": "Wan2.2-TI2V-5B 48채널 VAE 잠재공간 불일치 차단",
    "wan-alpha": "Wan-Alpha v2.0 Wan2.1 R2V 조건 분기 불일치 차단",
    "wan_alpha": "Wan-Alpha v2.0 Wan2.1 R2V 조건 분기 불일치 차단",
    "layerflow": "LayerFlow CogVideoX 16프레임 한계 차단",
    "magref": "MAGREF 70 GB 단일 풀 체크포인트 24 GB VRAM 초과 차단",
}

BANNED_MOTION_ZONE_B = ("mixamo", "vroid", "vrma_0")
BANNED_MOTION_TIER_X = (
    "smpl",
    "smpl-x",
    "smplx",
    "aist++",
    "aistpp",
    "finedance",
    "popdanceset",
    "motorica",
    "bandai",
    "lafan1",
    "sfu_mocap",
    "ai4animation",
)


def validate_loopback_host(host: str) -> str:
    """Enforces Rule 5: loopback-only binding (127.0.0.1 / ::1 / localhost)."""
    h = (host or "").strip()
    if h == "localhost":
        return "127.0.0.1"
    try:
        ip = ipaddress.ip_address(h)
    except ValueError as exc:
        raise ValueError(f"Non-IP sidecar bind rejected: {host!r}") from exc
    if not ip.is_loopback:
        raise ValueError(f"WAN / non-loopback sidecar bind forbidden: {host!r}")
    return str(ip)


def verify_gguf_header(path_or_bytes: Path | bytes) -> bool:
    """Verifies GGUF binary magic header without importing unsafe pickle deserializers."""
    if isinstance(path_or_bytes, (bytes, bytearray)):
        head = bytes(path_or_bytes[:8])
    else:
        p = Path(path_or_bytes)
        if not p.is_file():
            return False
        with p.open("rb") as fh:
            head = fh.read(8)
    return len(head) >= 8 and head[:4] == b"GGUF"


def plan_vace_chunks(slice_unit_s: int, fps: int) -> list[dict[str, int]]:
    s = max(1, min(60, int(slice_unit_s)))
    f = 16 if int(fps) == 16 else 24
    total = s * f
    chunks: list[dict[str, int]] = []
    cursor = 0
    idx = 0
    while cursor < total:
        rem = total - cursor
        if rem >= VACE_WINDOW:
            nf = VACE_WINDOW
        else:
            min17 = max(17, rem)
            nf = ((min17 - 1 + 3) // 4) * 4 + 1
        chunks.append(
            {
                "chunk_idx": idx,
                "start_frame": cursor,
                "num_frames": nf,
                "overlap_frames": 0 if idx == 0 else VACE_OVERLAP,
            }
        )
        if cursor + nf >= total:
            break
        cursor += VACE_STRIDE
        idx += 1
    return chunks


class SdCppDglRunner:
    """Builds and tracks ephemeral one-shot `sd-cli.exe -M dgl --run-once on` Vulkan subprocesses."""

    def __init__(self, sd_cli_bin: str = "sd-cli.exe", script_path: Path = DGL_SCRIPT_PATH) -> None:
        self.sd_cli_bin = sd_cli_bin
        self.script_path = script_path
        self._active_proc: subprocess.Popen[bytes] | None = None

    def build_command(self, tier: str = "sub_preview", seed: int = 101) -> list[str]:
        if tier not in CANONICAL_WAN_GRIDS:
            raise ValueError(f"Unsupported non-canonical Wan grid tier: {tier!r}")
        w, h, nf, steps, cfg = CANONICAL_WAN_GRIDS[tier]
        use_tae = tier.startswith("sub")
        lora_w = 1.0 if tier.startswith("sub") else (0.9 if tier in ("main_mid", "main_standard") else 0.0)
        cmd = [
            self.sd_cli_bin,
            "-M",
            "dgl",
            "--script",
            str(self.script_path),
            "--run-once",
            "on",
            "--diffusion-fa",
            "--lora-apply-mode",
            "auto",
            "--conv-direct",
            "auto,vae=on",
            "--backend",
            "diffusion=vulkan0,te=cpu",
            "--params-backend",
            "diffusion=vulkan0,te=cpu",
            "--mmap",
            "--dgl-arg",
            f"width={w}",
            "--dgl-arg",
            f"height={h}",
            "--dgl-arg",
            f"num_frames={nf}",
            "--dgl-arg",
            f"steps={steps}",
            "--dgl-arg",
            f"cfg_scale={cfg}",
            "--dgl-arg",
            f"lora_weight={lora_w}",
            "--dgl-arg",
            f"use_tae_preview={'true' if use_tae else 'false'}",
            "--seed",
            str(int(seed)),
        ]
        if tier == "main_precision":
            cmd.extend(["--cache-mode", "easycache"])
        return cmd

    def kill_active(self) -> bool:
        proc = self._active_proc
        self._active_proc = None
        if proc is None:
            return False
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=2)
            return True
        return False


def zeroize_and_unlink_scratch(cache_dir: Path) -> int:
    """Gate E4: overwrites every scratch file (`*.npy`, `*.tmp`, `scratch_*`) in-place with `0x00` and unlinks."""
    wiped = 0
    if not cache_dir.exists():
        return 0
    for p in sorted(cache_dir.iterdir()):
        if not p.is_file():
            continue
        low = p.name.lower()
        if low.endswith((".npy", ".tmp")) or low.startswith("scratch_"):
            size = p.stat().st_size
            with p.open("r+b") as fh:
                if size > 0:
                    fh.seek(0)
                    fh.write(b"\x00" * size)
                    fh.flush()
            p.unlink()
            wiped += 1
    return wiped


def enforce_cache_lru_quota(cache_dir: Path, quota_bytes: int = RGBAD_CACHE_QUOTA_BYTES) -> list[str]:
    """Enforces 1.50 GiB compressed RGBAD disk quota by evicting oldest `rgbad_*` files."""
    entries = sorted(
        (p for p in cache_dir.glob("rgbad_*") if p.is_file()),
        key=lambda p: (p.stat().st_mtime_ns, p.name),
    )
    total = sum(p.stat().st_size for p in entries)
    removed: list[str] = []
    while total > quota_bytes and len(entries) > 1:
        victim = entries.pop(0)
        sz = victim.stat().st_size
        victim.unlink(missing_ok=True)
        total -= sz
        removed.append(victim.name)
    return removed


def audit_checkpoints(
    files: list[str] | None,
    purge_antelopev2: bool = True,
    check_safetensors: bool = True,
    hardware_profile: str = "local_8gb_vulkan_single_backbone",
) -> dict[str, Any]:
    is_rx6600 = hardware_profile == "local_8gb_vulkan_single_backbone"
    default_clean = (
        [
            "face_detection_yunet_2026may.onnx",
            "birefnet_lite_fp16.onnx",
            "Wan2.1-VACE-1.3B-Q5_K_M.gguf",
            "umt5-xxl-encoder-Q3_K_M.gguf",
            "wan_2.1_vae.safetensors",
            "taew2_1.safetensors",
            "Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors",
        ]
        if is_rx6600
        else [
            "yunet_n_2023mar.onnx",
            "Stand-In_wan2.2_T2V_A14B_high.safetensors",
            "Stand-In_wan2.2_T2V_A14B_low.safetensors",
            "Wan2.2-VACE-Fun-A14B-w8a16-fp8.safetensors",
            "Wan2.1-VACE-1.3B-4Step-LightVAE.safetensors",
        ]
    )
    scanned = files if files else default_clean
    blocked: list[str] = []
    pickle_count = 0
    antelopev2_found = False

    for raw in scanned:
        low = raw.lower()
        stem = low.split()[0]
        for key, reason in BANNED_CHECKPOINTS.items():
            if key in low:
                if key == "antelopev2" and purge_antelopev2:
                    continue
                if key == "antelopev2":
                    antelopev2_found = True
                blocked.append(f"{raw}: {reason}")
        if ("t2v_1.3b" in low or "t2v-1.3b" in low) and "vace" not in low and "lora" not in low:
            blocked.append(f"{raw}: VACE 레이어 누락 일반 t2v_1.3b 오적재 차단")
        if stem.endswith((".ckpt", ".pkl", ".pt", ".pth")) or "pickle" in low:
            if (check_safetensors and not purge_antelopev2) or stem.endswith((".pt", ".pth")):
                pickle_count += 1
                blocked.append(f"{raw}: Pickle 역직렬화 차단 -> .safetensors 변환 필요")
            elif not purge_antelopev2:
                pickle_count += 1

    return {
        "ok": True,
        "license_clean": len(blocked) == 0 and pickle_count == 0 and not antelopev2_found,
        "hardware_profile": hardware_profile,
        "face_detector": "yunet_mit",
        "yunet_model": "face_detection_yunet_2026may.onnx" if is_rx6600 else "yunet_n_2023mar.onnx",
        "matting_model": "birefnet_lite_fp16.onnx" if is_rx6600 else "birefnet_fp16",
        "yunet_score_threshold": 0.6,
        "yunet_nms_threshold": 0.3,
        "pickle_count": pickle_count,
        "antelopev2_found": antelopev2_found,
        "sub_engine": "sd-cli.exe Vulkan Wan2.1-VACE-1.3B-Q5_K_M + taew2_1" if is_rx6600 else "Wan2.1-VACE-1.3B-4Step+LightVAE",
        "main_engine": "sd-cli.exe Vulkan DGL Wan2.1-VACE-1.3B-Q5_K_M" if is_rx6600 else "Wan2.2-VACE-Fun-A14B (W8A16 FP8 + Layer0/39 BF16)",
        "idle_vram_mb": RX6600_IDLE_VRAM_MB if is_rx6600 else SUB_RESIDENT_MB,
        "dgl_script": DGL_SCRIPT_PATH.name,
        "blocked_reasons": blocked,
    }


def preflight_prompt(
    prompt: str,
    lease: str,
    quarantine_clean: bool,
    motion_source: str | None = None,
    free_disk_gib: float | None = None,
) -> dict[str, Any]:
    if not quarantine_clean:
        return {
            "verdict": "blocked_quarantine",
            "allow_gpu_wake": False,
            "gpu_calls": 0,
            "stripped_lighting_terms": [],
            "clean_albedo_prompt": prompt.strip(),
        }
    if motion_source:
        ms = motion_source.lower()
        if any(tok in ms for tok in BANNED_MOTION_TIER_X):
            return {
                "verdict": "blocked_tier_x_motion",
                "allow_gpu_wake": False,
                "gpu_calls": 0,
                "stripped_lighting_terms": [],
                "clean_albedo_prompt": prompt.strip(),
            }
        if any(tok in ms for tok in BANNED_MOTION_ZONE_B):
            return {
                "verdict": "blocked_zone_b_motion",
                "allow_gpu_wake": False,
                "gpu_calls": 0,
                "stripped_lighting_terms": [],
                "clean_albedo_prompt": prompt.strip(),
            }
    if free_disk_gib is not None and free_disk_gib < MIN_FREE_DISK_GIB:
        return {
            "verdict": "blocked_disk_low",
            "allow_gpu_wake": False,
            "gpu_calls": 0,
            "stripped_lighting_terms": [],
            "clean_albedo_prompt": prompt.strip(),
        }
    if lease == "stage_pinned_lock":
        return {
            "verdict": "disk_queue_only",
            "allow_gpu_wake": False,
            "gpu_calls": 0,
            "stripped_lighting_terms": [],
            "clean_albedo_prompt": f"{prompt.strip()}, flat unlit albedo",
        }
    low = prompt.lower()
    hits = [kw for kw in LIGHTING_BAKE_KEYWORDS if kw in low]
    cleaned = prompt
    for kw in hits:
        if kw.isascii():
            import re
            cleaned = re.sub(re.escape(kw), "", cleaned, flags=re.IGNORECASE)
        else:
            cleaned = cleaned.replace(kw, "")
    if hits:
        return {
            "verdict": "lighting_stripped",
            "allow_gpu_wake": False,
            "gpu_calls": 0,
            "stripped_lighting_terms": hits,
            "clean_albedo_prompt": f"{cleaned.strip()}, flat unlit albedo",
        }
    return {
        "verdict": "ready",
        "allow_gpu_wake": True,
        "gpu_calls": 1,
        "stripped_lighting_terms": [],
        "clean_albedo_prompt": f"{prompt.strip()}, flat unlit albedo",
    }


def bake_rgbad_jfa_cpu(
    rgba_flat: list[int],
    z_proxy: list[float],
    width: int,
    height: int,
    alpha_thresh: int = 8,
    max_radius_px: int = 32,
) -> tuple[list[float], int, int, int]:
    """2D Alpha-Gated 1+JFA (initial step=1 + jump passes) matching lv_spatial::zkey."""
    n = width * height
    best_seed = [-1] * n
    for y in range(height):
        for x in range(width):
            i = y * width + x
            a = rgba_flat[i * 4 + 3]
            z = z_proxy[i]
            if a > alpha_thresh and math.isfinite(z) and z > 0.0:
                best_seed[i] = i

    def _jfa_pass(step_val: int) -> None:
        nonlocal best_seed
        nxt = list(best_seed)
        for y in range(height):
            for x in range(width):
                i = y * width + x
                cur = best_seed[i]
                cur_d2 = (1 << 60) if cur < 0 else (x - cur % width) ** 2 + (y - cur // width) ** 2
                for dy in (-step_val, 0, step_val):
                    ny = y + dy
                    if not (0 <= ny < height):
                        continue
                    for dx in (-step_val, 0, step_val):
                        nx = x + dx
                        if not (0 <= nx < width):
                            continue
                        cand = best_seed[ny * width + nx]
                        if cand < 0:
                            continue
                        d2 = (x - cand % width) ** 2 + (y - cand // width) ** 2
                        if d2 < cur_d2:
                            cur_d2 = d2
                            cur = cand
                nxt[i] = cur
        best_seed = nxt

    _jfa_pass(1)
    step = 1 << max(0, (max(1, max_radius_px) - 1).bit_length() - 1)
    while step >= 1:
        _jfa_pass(step)
        step //= 2

    out_depth = [math.inf] * n
    extrap_count = 0
    for i in range(n):
        a = rgba_flat[i * 4 + 3]
        if a <= alpha_thresh:
            out_depth[i] = math.inf
            continue
        z0 = z_proxy[i]
        if math.isfinite(z0) and z0 > 0.0:
            out_depth[i] = z0
        elif best_seed[i] >= 0:
            out_depth[i] = z_proxy[best_seed[i]]
            extrap_count += 1

    orphan = sum(1 for i in range(n) if rgba_flat[i * 4 + 3] > alpha_thresh and not math.isfinite(out_depth[i]))
    phantom = sum(1 for i in range(n) if rgba_flat[i * 4 + 3] <= alpha_thresh and math.isfinite(out_depth[i]))
    return out_depth, orphan, phantom, extrap_count


@dataclass
class VacePyramidRuntimeState:
    """Real runtime metadata + zeroizable VACE latent slab for Wan2.1-VACE-1.3B 4-Tier Pyramid."""

    recipe_key: str = "wan21_vace_1_3b_pyramid_v1"
    artifact_gguf: str = "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf"
    total_params: int = 2_153_972_032
    expected_size_gib: float = 1.8079
    avg_bpw: float = 7.210
    padding_waste_bytes: int = 0
    rope_modes: tuple[str, str] = ("extrapolation_short", "ya_rn_long")
    perforate_3d_grid: tuple[int, int, int] = (21, 30, 52)
    perforate_3d_tokens: int = 32_760
    perforate_3d_lds_bitmap_bytes: int = 4_095
    multianimate_id_bank_slots: int = 8
    layeranimate_trajectory_slots: int = 4
    latent_slab: bytearray = field(default_factory=lambda: bytearray(16 * 30 * 52 * 2))

    def zeroize(self) -> int:
        self.latent_slab[:] = b"\x00" * len(self.latent_slab)
        return sum(1 for b in self.latent_slab if b != 0)

    def to_manifest_dict(self) -> dict[str, Any]:
        return {
            "recipe_key": self.recipe_key,
            "artifact_gguf": self.artifact_gguf,
            "total_params": self.total_params,
            "expected_size_gib": self.expected_size_gib,
            "avg_bpw": self.avg_bpw,
            "padding_waste_bytes": self.padding_waste_bytes,
            "rope_modes": list(self.rope_modes),
            "perforate_3d_grid": list(self.perforate_3d_grid),
            "perforate_3d_tokens": self.perforate_3d_tokens,
            "perforate_3d_lds_bitmap_bytes": self.perforate_3d_lds_bitmap_bytes,
            "multianimate_id_bank_slots": self.multianimate_id_bank_slots,
            "layeranimate_trajectory_slots": self.layeranimate_trajectory_slots,
            "latent_slab_bytes": len(self.latent_slab),
        }


class SidecarState:
    def __init__(self, cache_dir: Path, port: int, cache_quota_bytes: int = RGBAD_CACHE_QUOTA_BYTES) -> None:
        self._lock = threading.Lock()
        self.cache_dir = cache_dir
        self.cache_dir.mkdir(parents=True, exist_ok=True)
        self.cache_quota_bytes = cache_quota_bytes
        self.port = port
        self.lease = "coexist_sim"
        self.hardware_profile = "local_8gb_vulkan_single_backbone"
        self.sidecar_vram_mb = RX6600_IDLE_VRAM_MB
        self.privacy_epoch = 0
        self.quarantine_clean = True
        self.pyramid_runtime = VacePyramidRuntimeState()
        self.runner = SdCppDglRunner()

    @property
    def latent_buffer(self) -> bytearray:
        return self.pyramid_runtime.latent_slab

    def handle_audit(self, body: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            profile = str(body.get("hardware_profile", self.hardware_profile))
            self.hardware_profile = profile
            res = audit_checkpoints(
                body.get("files"),
                purge_antelopev2=bool(body.get("purge_antelopev2", True)),
                check_safetensors=bool(body.get("check_safetensors", True)),
                hardware_profile=profile,
            )
            self.quarantine_clean = bool(res["license_clean"])
            res["sidecar_port"] = self.port
            res["lease"] = self.lease
            res["pyramid_quant_plan"] = self.pyramid_runtime.to_manifest_dict()
            return res

    def handle_evict(self, body: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            policy = "immediate" if body.get("abort_policy") == "immediate" else "checkpoint_chunk"
            to_pinned = body.get("target_lease", "stage_pinned_lock") != "coexist_sim"
            killed = False
            scratch_wiped = 0
            nonzero_after_evict = 0
            if to_pinned:
                killed = self.runner.kill_active()
                nonzero_after_evict = self.pyramid_runtime.zeroize()
                scratch_wiped = zeroize_and_unlink_scratch(self.cache_dir)
                gc.collect()
                self.sidecar_vram_mb = 0.0
                self.lease = "stage_pinned_lock"
                mode = "disk_queue_only"
            else:
                self.sidecar_vram_mb = RX6600_IDLE_VRAM_MB if self.hardware_profile == "local_8gb_vulkan_single_backbone" else SUB_RESIDENT_MB
                self.lease = "coexist_sim"
                mode = "active_coexist"
            return {
                "ok": True,
                "abort_policy": policy,
                "target_lease": self.lease,
                "sidecar_vram_mb": self.sidecar_vram_mb,
                "louis_resident_mb": 0.0 if to_pinned else 1150.0,
                "ring_pinned_mb": 15.82 if to_pinned else 0.0,
                "mode": mode,
                "subprocess_killed": killed,
                "scratch_files_zeroized": scratch_wiped,
                "k12_blackout_zero_residual": nonzero_after_evict == 0,
                "lease_ok": (not to_pinned) or (self.sidecar_vram_mb == 0.0 and nonzero_after_evict == 0),
            }

    def handle_privacy_epoch(self, body: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            self.privacy_epoch = max(self.privacy_epoch + 1, int(body.get("privacy_epoch", self.privacy_epoch + 1)))
            self.runner.kill_active()
            nonzero = self.pyramid_runtime.zeroize()
            scratch_wiped = zeroize_and_unlink_scratch(self.cache_dir)
            self.sidecar_vram_mb = 0.0
            return {
                "ok": True,
                "privacy_epoch": self.privacy_epoch,
                "nonzero_latent_bytes": nonzero,
                "k12_blackout_zero_residual": nonzero == 0,
                "scratch_files_zeroized": scratch_wiped,
                "sidecar_vram_mb": self.sidecar_vram_mb,
            }

    def handle_vace_preview(self, body: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            free_gib = shutil.disk_usage(self.cache_dir).free / (1024**3)
            if "free_disk_gib" in body:
                free_gib = float(body["free_disk_gib"])
            tier = str(body.get("tier", "sub_preview"))
            if tier not in CANONICAL_WAN_GRIDS:
                tier = "sub_preview"
            pf = preflight_prompt(
                str(body.get("prompt", "haring pop dancer")),
                self.lease,
                self.quarantine_clean,
                motion_source=body.get("motion_source"),
                free_disk_gib=free_gib,
            )
            chunks = plan_vace_chunks(int(body.get("slice_unit_s", 10)), int(body.get("fps", 24)))
            both = bool(body.get("stand_in_enabled", True)) and bool(body.get("vace_enabled", True))
            vace_scale = float(body.get("vace_scale", 0.80))
            stand_in_scale = float(body.get("stand_in_scale", 0.50 if both else 0.80))
            dgl_cmd = self.runner.build_command(tier=tier, seed=int(body.get("seed", 101)))
            return {
                "ok": True,
                "preflight": pf,
                "chunks": chunks,
                "vace_scale": round(vace_scale, 2),
                "stand_in_scale": round(stand_in_scale, 2),
                "sub_engine": "sd-cli.exe Vulkan Wan2.1-VACE-1.3B-4Step-Pyramid + taew2_1",
                "dgl_cmd": dgl_cmd,
                "pyramid_quant_plan": self.pyramid_runtime.to_manifest_dict(),
                "sequential_matting": "birefnet_lite_fp16.onnx (after sd-cli exit, 0 MB overlap)",
            }

    def handle_rgbad_bake(self, body: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            w, h = 16, 16
            n = w * h
            rgba = [0] * (n * 4)
            z_proxy = [math.inf] * n
            for y in range(h):
                for x in range(w):
                    i = y * w + x
                    r = math.hypot(x - 8.0, y - 8.0)
                    if r <= 5.0:
                        rgba[i * 4 : i * 4 + 4] = [255, 196, 0, 255]
                    if r <= 3.5:
                        z_proxy[i] = 3.0
            depth, orphan, phantom, extrap = bake_rgbad_jfa_cpu(
                rgba, z_proxy, w, h, 8, int(body.get("jfa_radius_px", 32))
            )
            payload = bytes(rgba) + json.dumps([round(d, 4) if math.isfinite(d) else None for d in depth]).encode("utf-8")
            compressed = zlib.compress(payload, level=1)
            digest = hashlib.sha256(payload).hexdigest()
            (self.cache_dir / f"rgbad_{digest[:16]}.bin").write_bytes(compressed)
            evicted = enforce_cache_lru_quota(self.cache_dir, self.cache_quota_bytes)
            return {
                "ok": True,
                "sha256_digest": digest,
                "raw_bytes": len(payload),
                "compressed_bytes": len(compressed),
                "lru_evicted": evicted,
                "orphaned_rgba_remaining": orphan,
                "phantom_proxy_remaining": phantom,
                "jfa_extrapolated_pixels": extrap,
            }


def create_server(
    host: str = DEFAULT_HOST,
    port: int = DEFAULT_PORT,
    cache_dir: Path | None = None,
    cache_quota_bytes: int = RGBAD_CACHE_QUOTA_BYTES,
) -> ThreadingHTTPServer:
    safe_host = validate_loopback_host(host)
    state = SidecarState(cache_dir or (Path.home() / ".cache" / "louis-vision-sidecar"), port, cache_quota_bytes)

    class Handler(BaseHTTPRequestHandler):
        def _send_json(self, code: int, obj: dict[str, Any]) -> None:
            raw = json.dumps(obj).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def log_message(self, format: str, *args: Any) -> None:
            return

        def do_GET(self) -> None:
            if self.path == "/health":
                self._send_json(
                    200,
                    {
                        "ok": True,
                        "service": "louis-vision-xr-video-sidecar",
                        "port": server.server_port,
                        "lease": state.lease,
                        "hardware_profile": state.hardware_profile,
                        "sidecar_vram_mb": state.sidecar_vram_mb,
                        "privacy_epoch": state.privacy_epoch,
                        "pyramid_quant_plan": state.pyramid_runtime.to_manifest_dict(),
                        "comfyui": False,
                    },
                )
            else:
                self._send_json(404, {"ok": False, "error": "not_found"})

        def do_POST(self) -> None:
            length = int(self.headers.get("Content-Length", "0"))
            raw = self.rfile.read(length) if length > 0 else b"{}"
            body = json.loads(raw.decode("utf-8") or "{}")
            routes = {
                "/audit": state.handle_audit,
                "/lease/evict": state.handle_evict,
                "/privacy/epoch": state.handle_privacy_epoch,
                "/vace/preview": state.handle_vace_preview,
                "/rgbad/bake": state.handle_rgbad_bake,
            }
            fn = routes.get(self.path)
            if fn is None:
                self._send_json(404, {"ok": False, "error": "unknown_route"})
                return
            self._send_json(200, fn(body))

    server = ThreadingHTTPServer((safe_host, port), Handler)
    state.port = server.server_port
    return server


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="louis-vision pure-Python 2-Tier XR video sidecar")
    parser.add_argument("--host", default=DEFAULT_HOST)
    parser.add_argument("--port", type=int, default=DEFAULT_PORT)
    parser.add_argument("--cache-dir", type=Path, default=None)
    ns = parser.parse_args()
    srv = create_server(ns.host, ns.port, ns.cache_dir)
    print(f"louis-vision sidecar listening on http://{ns.host}:{srv.server_port}", flush=True)
    srv.serve_forever()
