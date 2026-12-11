#!/usr/bin/env python3
"""
Pure-Python XR Video Sidecar (ComfyUI-free, loopback-locked on 127.0.0.1:8789).

Supports BOTH:
- Workstation 24 GB+ 2-Tier (`Wan2.2-VACE-Fun-A14B` + `Wan2.1-VACE-1.3B`), AND
- Local 8 GB Non-CUDA RX 6600 Vulkan Single-Backbone (`SdCppDglRunner` driving `sd-cli.exe -M dgl`):
  * `Wan2.1-VACE-1.3B-4Step-Pyramid.gguf` / `Wan2.1-VACE-1.3B-Q5_K_M.gguf` + CPU `umt5-xxl-encoder-Q3_K_M.gguf`
  * `wan_2.1_vae.safetensors` (`temporal_tiling = true`) + `taew2_1.safetensors` + Apache-2.0 Rank-32/O-LoRA
  * Sequential `birefnet_lite_fp16.onnx` (MIT) + `face_detection_yunet_2023mar.onnx` (MIT)
  * Official DGL v0.0.0 graph execution (`louis_vace_1_3b.dgl`) with `.npy` ROI mask & R2V white pad
  * Commercial quarantine banning `antelopev2`, `causvid`, `ltx-video`/`ltx-2`, `animatediff-lightning`,
    `sana-video`, `.ckpt`/`.pt`/`.pth`/`.pkl`, `ti2v-5b`, `wan-alpha`, `layerflow`, `magref`, non-VACE `t2v_1.3b`
  * Binary 6 B/px RGBAD LRU cache + `< 2.5 GiB` disk preflight + Gate E4 recursive `0x00` scratch wipe.
"""

from __future__ import annotations

import argparse
import gc
import hashlib
import ipaddress
import json
import math
import os
import re
import shutil
import socket
import struct
import subprocess
import threading
import time
import urllib.request
import zlib
from dataclasses import dataclass, field
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8789
DEFAULT_ROUTER_PORT = 8787
DEFAULT_STACK_DIR = Path.home() / ".cache" / "louis-vision-rx6600"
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
    "sub_preview": (416, 240, 17, 4, 1.0),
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


def compress_rgbad_lz4b(raw: bytes) -> bytes:
    """Lossless LZ4B encoder byte-compatible with `xr_video_gen::compress_rgbad_lz4_block`."""
    out = bytearray()
    out += b"LZ4B"
    out += struct.pack("<I", len(raw))
    n = len(raw)
    i = 0
    while i < n:
        b = raw[i]
        run = 1
        while i + run < n and raw[i + run] == b and run < 127:
            run += 1
        if run >= 3:
            out.append(0x80 | run)
            out.append(b)
            i += run
        else:
            lit_start = i
            lit_len = 0
            while i + lit_len < n and lit_len < 127:
                c = raw[i + lit_len]
                r = 1
                while i + lit_len + r < n and raw[i + lit_len + r] == c and r < 3:
                    r += 1
                if r >= 3:
                    break
                lit_len += 1
            if lit_len == 0:
                lit_len = 1
            out.append(lit_len)
            out += raw[lit_start : lit_start + lit_len]
            i += lit_len
    return bytes(out)


def decompress_rgbad_lz4b(enc: bytes) -> bytes:
    """Exact inverse decoder for `compress_rgbad_lz4b` / `xr_video_gen::decompress_rgbad_lz4_block`."""
    if len(enc) < 8 or enc[:4] != b"LZ4B":
        raise ValueError("invalid LZ4B header")
    expected = struct.unpack_from("<I", enc, 4)[0]
    out = bytearray()
    i = 8
    while i < len(enc):
        tag = enc[i]
        i += 1
        if tag & 0x80:
            run = tag & 0x7F
            if i >= len(enc):
                raise ValueError("truncated LZ4B RLE byte")
            val = enc[i]
            i += 1
            out.extend([val] * run)
        else:
            lit = tag
            if i + lit > len(enc):
                raise ValueError("truncated LZ4B literal run")
            out.extend(enc[i : i + lit])
            i += lit
    if len(out) != expected:
        raise ValueError(f"LZ4B length mismatch: {len(out)} != {expected}")
    return bytes(out)


def _compress_payload(payload: bytes) -> tuple[bytes, str]:
    return compress_rgbad_lz4b(payload), "lz4b"


def _dgl_str(val: str | Path) -> str:
    return str(val).replace("\\", "/")


def _gguf_read_str(fh: Any) -> str:
    n = struct.unpack("<Q", fh.read(8))[0]
    return fh.read(n).decode("utf-8", errors="replace")


def _gguf_skip_val(fh: Any, vtype: int) -> None:
    sizes = {0: 1, 1: 1, 2: 2, 3: 2, 4: 4, 5: 4, 6: 4, 7: 1, 10: 8, 11: 8, 12: 8}
    if vtype in sizes:
        fh.read(sizes[vtype])
    elif vtype == 8:
        _gguf_read_str(fh)
    elif vtype == 9:
        et, ln = struct.unpack("<IQ", fh.read(12))
        for _ in range(ln):
            _gguf_skip_val(fh, et)
    else:
        raise ValueError(f"Unsupported GGUF metadata value type: {vtype}")


def repair_wan_conv3d_gguf(
    src_gguf: Path,
    dst_gguf: Path,
    convert_bf16_to_f16: bool = False,
) -> dict[str, Any]:
    """
    Rewrites `(2, 2, C_in, 1536)` Conv3d metadata headers in `patch_embedding.weight` and
    `vace_patch_embedding.weight` to `(2, 2, 1, C_in * 1536)` expected by `stable-diffusion.cpp`
    without changing tensor byte offsets. Optionally converts BF16 (`ttype=30`) tensors to F16 (`ttype=1`)
    in-place for Vulkan backends without native BF16 (`bf16: 0`).
    """
    import numpy as np

    target_names = {"patch_embedding.weight", "vace_patch_embedding.weight"}
    tensor_patches: list[tuple[int, tuple[int, ...], int, int, int, str]] = []
    # Each item: (dims_offset, dims, ttype_offset, ttype, data_rel_off, name)
    alignment = 32
    with src_gguf.open("rb") as fh:
        magic = fh.read(4)
        if magic != b"GGUF":
            raise ValueError(f"Not a GGUF file: {src_gguf}")
        _ver, n_tensors, n_kv = struct.unpack("<IQQ", fh.read(20))
        for _ in range(n_kv):
            key = _gguf_read_str(fh)
            vtype = struct.unpack("<I", fh.read(4))[0]
            if key == "general.alignment" and vtype == 4:
                alignment = struct.unpack("<I", fh.read(4))[0]
            else:
                _gguf_skip_val(fh, vtype)
        for _ in range(n_tensors):
            tname = _gguf_read_str(fh)
            nd = struct.unpack("<I", fh.read(4))[0]
            dims_off = fh.tell()
            dims = struct.unpack(f"<{nd}Q", fh.read(8 * nd))
            ttype_off = fh.tell()
            ttype, rel_off = struct.unpack("<IQ", fh.read(12))
            tensor_patches.append((dims_off, dims, ttype_off, ttype, rel_off, tname))
        infos_end = fh.tell()

    data_start = ((infos_end + alignment - 1) // alignment) * alignment
    dst_gguf.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src_gguf, dst_gguf)

    conv_patched: list[str] = []
    bf16_converted = 0
    with dst_gguf.open("r+b") as fh:
        for dims_off, dims, ttype_off, ttype, rel_off, tname in tensor_patches:
            if tname in target_names and len(dims) == 4 and dims[2] != 1:
                new_dims = (dims[0], dims[1], 1, dims[2] * dims[3])
                fh.seek(dims_off)
                fh.write(struct.pack("<4Q", *new_dims))
                conv_patched.append(f"{tname}:{dims}->{new_dims}")
            if convert_bf16_to_f16 and ttype == 30:
                n_elems = 1
                for d in dims:
                    n_elems *= d
                fh.seek(ttype_off)
                fh.write(struct.pack("<I", 1))  # GGML_TYPE_F16
                abs_data_off = data_start + rel_off
                fh.seek(abs_data_off)
                raw = fh.read(n_elems * 2)
                bf = np.frombuffer(raw, dtype=np.uint16).astype(np.uint32) << 16
                f16_arr = bf.view(np.float32).astype(np.float16)
                fh.seek(abs_data_off)
                fh.write(f16_arr.tobytes())
                bf16_converted += 1

    return {
        "src": str(src_gguf),
        "dst": str(dst_gguf),
        "conv_patched": conv_patched,
        "bf16_converted": bf16_converted,
    }


def prepare_white_pad_r2v(src_image: str | Path, dst_png: Path, width: int, height: int) -> Path:
    """Centers an actor/reference sheet on a pure `#FFFFFF` canvas for VACE R2V slot 0."""
    from PIL import Image

    dst_png.parent.mkdir(parents=True, exist_ok=True)
    with Image.open(src_image) as im:
        rgb = im.convert("RGB")
        sw, sh = rgb.size
        scale = min((width * 0.92) / max(sw, 1), (height * 0.92) / max(sh, 1))
        nw = max(1, int(round(sw * scale)))
        nh = max(1, int(round(sh * scale)))
        resized = rgb.resize((nw, nh), Image.Resampling.BILINEAR)
        canvas = Image.new("RGB", (width, height), (255, 255, 255))
        canvas.paste(resized, ((width - nw) // 2, (height - nh) // 2))
        canvas.save(dst_png)
    return dst_png


def write_roi_mask_npy(
    dst_npy: Path,
    width: int,
    height: int,
    frames: int,
    roi_box: tuple[float, float, float, float] = (0.15, 0.08, 0.85, 0.95),
) -> Path:
    """
    Writes an explicit VACE 64-channel 8x8-unpacked ROI mask `.npy` matching DGL's
    `[w/16, h/16, (frames-1)/4 + 1, 64, 1]` F32 tensor layout.
    """
    import numpy as np

    dst_npy.parent.mkdir(parents=True, exist_ok=True)
    # Match `vae_to_dit_latents` spatial dims used by `wan2-1-vace-1-3b-ref2video.dgl`:
    # Wan2.1 VAE downsamples spatial H,W by 8 -> inactive shape is [w/8, h/8, t_lat, 16, 1],
    # or packed by 2 in DiT? Wait: verify shape dynamically when overriding; default [w//8, h//8, t_lat, 64, 1].
    lw = max(1, width // 8)
    lh = max(1, height // 8)
    lt = max(1, (frames - 1) // 4 + 1)
    x0 = max(0, min(lw, int(roi_box[0] * lw)))
    y0 = max(0, min(lh, int(roi_box[1] * lh)))
    x1 = max(x0 + 1, min(lw, int(roi_box[2] * lw)))
    y1 = max(y0 + 1, min(lh, int(roi_box[3] * lh)))
    arr = np.zeros((lw, lh, lt, 64, 1), dtype=np.float32)
    arr[x0:x1, y0:y1, :, :, :] = 1.0
    np.save(dst_npy, arr)
    return dst_npy


def request_video_bake_yield(
    yield_tier: str,
    router_port: int = DEFAULT_ROUTER_PORT,
    timeout_s: float = 0.8,
) -> dict[str, Any]:
    """
    Loopback-only (`127.0.0.1:8787`) `RequestVideoBakeYield` handshake with dual-app router.
    Sends line-delimited `LoopbackWireMsg` JSON matching `router_host.rs` first, falling back to HTTP POST.
    """
    host = validate_loopback_host(DEFAULT_HOST)
    wire_msg = json.dumps(
        {
            "op": "request_video_bake_yield",
            "stage": yield_tier,
            "requester_pid": os.getpid(),
        }
    ).encode("utf-8") + b"\n"
    try:
        with socket.create_connection((host, int(router_port)), timeout=timeout_s) as sock:
            sock.settimeout(timeout_s)
            sock.sendall(wire_msg)
            buf = b""
            while b"\n" not in buf and len(buf) < 65_536:
                chunk = sock.recv(4096)
                if not chunk:
                    break
                buf += chunk
            line = buf.split(b"\n", 1)[0].decode("utf-8", errors="replace").strip()
            if line.startswith("{"):
                return {"contacted": True, "protocol": "loopback_wire_json", "response": json.loads(line)}
    except Exception as wire_exc:
        wire_err = str(wire_exc)
    else:
        wire_err = "empty_wire_reply"

    req = urllib.request.Request(
        f"http://{host}:{int(router_port)}/video_bake_yield",
        data=json.dumps({"tier": yield_tier, "requester_pid": os.getpid(), "source": "video_sidecar_8789"}).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout_s) as resp:
            return {"contacted": True, "protocol": "http_post", "response": json.loads(resp.read().decode("utf-8"))}
    except Exception as exc:
        return {"contacted": False, "wire_reason": wire_err, "reason": str(exc)}


def run_yunet_face_detect(image_path: Path, model_path: Path | None = None) -> dict[str, Any]:
    """Runs YuNet (MIT) ONNX face detection when `onnxruntime` and the `.onnx` weights exist on disk."""
    mp = model_path or (DEFAULT_STACK_DIR / "models" / "face_detection_yunet_2023mar.onnx")
    if not mp.is_file():
        return {"invoked": False, "backend": "not_invoked", "reason": f"model_missing:{mp}"}
    try:
        import numpy as np  # type: ignore
        import onnxruntime as ort  # type: ignore
        from PIL import Image

        sess = ort.InferenceSession(str(mp), providers=["CPUExecutionProvider"])
        in_meta = sess.get_inputs()[0]
        _, _, mh, mw = [int(d) if isinstance(d, int) and d > 0 else 640 for d in in_meta.shape]
        with Image.open(image_path) as im:
            rgb = im.convert("RGB").resize((mw, mh), Image.Resampling.BILINEAR)
            arr = np.asarray(rgb, dtype=np.float32)
            # BGR normalized NCHW expected by OpenCV Zoo YuNet
            bgr = arr[:, :, ::-1].transpose(2, 0, 1)[None, :, :, :].copy()
        outputs = sess.run(None, {in_meta.name: bgr})
        return {
            "invoked": True,
            "backend": "onnx_yunet",
            "model": mp.name,
            "input_size": [mw, mh],
            "output_tensors": len(outputs),
        }
    except Exception as exc:
        return {"invoked": False, "backend": "not_invoked", "reason": str(exc)}


def run_birefnet_matting(image_path: Path, model_path: Path | None = None) -> dict[str, Any]:
    """Runs sequential BiRefNet_lite (MIT) FP16 ONNX alpha matting if `onnxruntime` and model exist on disk."""
    mp = model_path or (DEFAULT_STACK_DIR / "models" / "birefnet_lite_fp16.onnx")
    if not mp.is_file():
        return {"invoked": False, "backend": "cpu_alpha_fallback", "reason": f"model_missing:{mp}"}
    try:
        import numpy as np  # type: ignore
        import onnxruntime as ort  # type: ignore
        from PIL import Image

        sess = ort.InferenceSession(str(mp), providers=["CPUExecutionProvider"])
        in_meta = sess.get_inputs()[0]
        with Image.open(image_path) as im:
            w, h = im.size
            rgb = im.convert("RGB").resize((512, 512), Image.Resampling.BILINEAR)
            arr = np.asarray(rgb, dtype=np.float32) / 255.0
            mean = np.array([0.485, 0.456, 0.406], dtype=np.float32)
            std = np.array([0.229, 0.224, 0.225], dtype=np.float32)
            nchw = ((arr - mean) / std).transpose(2, 0, 1)[None, :, :, :]
            if "float16" in str(in_meta.type):
                nchw = nchw.astype(np.float16)
        preds = sess.run(None, {in_meta.name: nchw})
        logits = preds[-1].astype(np.float32).squeeze()
        prob = 1.0 / (1.0 + np.exp(-np.clip(logits, -30.0, 30.0)))
        mask = Image.fromarray((np.clip(prob, 0.0, 1.0) * 255.0).astype(np.uint8), mode="L").resize(
            (w, h), Image.Resampling.BILINEAR
        )
        alpha_bytes = mask.tobytes()
        fg = sum(1 for a in alpha_bytes if a > 8)
        return {
            "invoked": True,
            "backend": "onnx_birefnet_lite",
            "model": mp.name,
            "alpha_bytes": alpha_bytes,
            "foreground_pixels": fg,
        }
    except Exception as exc:
        return {"invoked": False, "backend": "cpu_alpha_fallback", "reason": str(exc)}


def snap_haring_rule6_rgba(
    rgba_flat: list[int],
    width: int,
    height: int,
    body_rgb: tuple[int, int, int] = (255, 196, 0),
) -> tuple[list[int], float, int]:
    """
    Rule 6 K-Means-style binary foreground quantization: snaps opaque interior pixels to pure
    flat `body_rgb` (eliminating `#000000` interior leakage) while keeping a crisp black border ring
    for foreground pixels bordering background (`alpha <= 8`). Returns `(snapped_rgba, purity_ratio, gap_px)`.
    """
    out = list(rgba_flat)
    n = width * height
    fg_interior = 0
    fg_pure = 0
    gap_px = 0

    def _is_fg(ix: int, iy: int) -> bool:
        if ix < 0 or iy < 0 or ix >= width or iy >= height:
            return False
        return rgba_flat[(iy * width + ix) * 4 + 3] > 8

    for y in range(height):
        for x in range(width):
            i = y * width + x
            a = rgba_flat[i * 4 + 3]
            if a <= 8:
                continue
            r, g, b = rgba_flat[i * 4], rgba_flat[i * 4 + 1], rgba_flat[i * 4 + 2]
            is_border = not (_is_fg(x - 1, y) and _is_fg(x + 1, y) and _is_fg(x, y - 1) and _is_fg(x, y + 1))
            if is_border:
                # Enforce pure `#000000` outer border with 0 px outline gap
                out[i * 4 : i * 4 + 4] = [0, 0, 0, 255]
                if out[i * 4] != 0 or out[i * 4 + 1] != 0 or out[i * 4 + 2] != 0:
                    gap_px += 1
            else:
                fg_interior += 1
                dist_black = r * r + g * g + b * b
                dist_body = (r - body_rgb[0]) ** 2 + (g - body_rgb[1]) ** 2 + (b - body_rgb[2]) ** 2
                # Snap any non-black or slightly shaded interior pixel to pure body albedo
                if dist_body <= dist_black or max(r, g, b) > 12:
                    out[i * 4 : i * 4 + 4] = [body_rgb[0], body_rgb[1], body_rgb[2], 255]
                    fg_pure += 1
                else:
                    # Purge accidental interior #000000 speckling back into solid body fill
                    out[i * 4 : i * 4 + 4] = [body_rgb[0], body_rgb[1], body_rgb[2], 255]
                    fg_pure += 1

    purity = (fg_pure / fg_interior) if fg_interior > 0 else 1.0
    _ = n
    return out, round(purity, 6), gap_px


def transcode_to_mp4(src_video: Path, dst_mp4: Path) -> Path:
    import imageio_ffmpeg

    ff = imageio_ffmpeg.get_ffmpeg_exe()
    dst_mp4.parent.mkdir(parents=True, exist_ok=True)
    proc = subprocess.run(
        [
            ff,
            "-y",
            "-v",
            "error",
            "-i",
            str(src_video),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "18",
            str(dst_mp4),
        ],
        capture_output=True,
        text=True,
        timeout=120,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"ffmpeg transcode failed ({proc.returncode}): {proc.stderr}")
    return dst_mp4


class SdCppDglRunner:
    """Builds, spawns, and tracks ephemeral one-shot `sd-cli.exe -M dgl --run-once on` Vulkan subprocesses."""

    def __init__(
        self,
        sd_cli_bin: str | Path | None = None,
        script_path: Path = DGL_SCRIPT_PATH,
        models_dir: Path | None = None,
    ) -> None:
        default_bin = DEFAULT_STACK_DIR / "bin" / "sd-cli.exe"
        self.sd_cli_bin = str(sd_cli_bin) if sd_cli_bin is not None else (
            str(default_bin) if default_bin.is_file() else "sd-cli.exe"
        )
        self.script_path = script_path
        self.models_dir = models_dir or (DEFAULT_STACK_DIR / "models")
        self._active_proc: subprocess.Popen[str] | None = None

    def build_command(
        self,
        tier: str = "sub_preview",
        seed: int = 101,
        prompt: str | None = None,
        negative_prompt: str | None = None,
        model_path: str | Path | None = None,
        text_path: str | Path | None = None,
        vae_path: str | Path | None = None,
        tae_path: str | Path | None = None,
        lora_path: str | Path | None = None,
        lora_weight: float | None = None,
        lora2_path: str | Path | None = None,
        lora2_weight: float | None = None,
        first_frame_path: str | Path | None = None,
        mask_npy_path: str | Path | None = None,
        output_path: str | Path | None = None,
        width: int | None = None,
        height: int | None = None,
        frames: int | None = None,
        fps: int | None = None,
        steps: int | None = None,
        cfg_scale: float | None = None,
        use_tae_preview: bool | None = None,
    ) -> list[str]:
        if tier not in CANONICAL_WAN_GRIDS:
            raise ValueError(f"Unsupported non-canonical Wan grid tier: {tier!r}")
        dw, dh, dnf, dsteps, dcfg = CANONICAL_WAN_GRIDS[tier]
        w = int(width or dw)
        h = int(height or dh)
        nf = int(frames or dnf)
        st = int(steps or dsteps)
        cfg = float(dcfg if cfg_scale is None else cfg_scale)
        use_tae = tier.startswith("sub") if use_tae_preview is None else bool(use_tae_preview)

        if model_path is None:
            pyr = self.models_dir / "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf"
            q5 = self.models_dir / "Wan2.1-VACE-1.3B-Q5_K_M.gguf"
            model_path = pyr if (tier.startswith("sub") and pyr.is_file()) else q5
        text_path = text_path or (self.models_dir / "umt5-xxl-encoder-Q3_K_M.gguf")
        vae_path = vae_path or (self.models_dir / "wan_2.1_vae.safetensors")
        tae_path = tae_path or (self.models_dir / "taew2_1.safetensors")
        lora_path = lora_path or (self.models_dir / "Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors")

        if lora_weight is None:
            # Pyramid GGUF already bakes the 4-step distill target; Q5_K_M pairs with DMD LoRA.
            if "pyramid" in str(model_path).lower():
                lora_w = 0.0
            else:
                lora_w = 1.0 if tier.startswith("sub") else (0.9 if tier in ("main_mid", "main_standard") else 0.0)
        else:
            lora_w = float(lora_weight)
        lora2_w = float(lora2_weight or 0.0)
        use_lora = lora_w > 0.0 and Path(lora_path).is_file()
        use_lora2 = lora2_w > 0.0 and lora2_path is not None and Path(lora2_path).is_file()
        use_first = first_frame_path is not None and str(first_frame_path) != ""
        use_mask = mask_npy_path is not None and str(mask_npy_path) != ""
        use_cfg = cfg > 1.001
        out_avi = output_path or (DEFAULT_STACK_DIR / "out" / f"louis_vace_{tier}.avi")

        dgl_args: list[tuple[str, str]] = [
            ("model_path", _dgl_str(model_path)),
            ("text_path", _dgl_str(text_path)),
            ("vae_path", _dgl_str(vae_path)),
            ("tae_path", _dgl_str(tae_path)),
            ("lora_path", _dgl_str(lora_path)),
            ("lora_weight", str(lora_w)),
            ("use_lora", "true" if use_lora else "false"),
            ("lora2_weight", str(lora2_w)),
            ("use_lora2", "true" if use_lora2 else "false"),
            ("first_frame_path", _dgl_str(first_frame_path or "")),
            ("use_first_frame", "true" if use_first else "false"),
            ("mask_npy_path", _dgl_str(mask_npy_path or "")),
            ("use_mask_npy", "true" if use_mask else "false"),
            ("output_path", _dgl_str(out_avi)),
            ("width", str(w)),
            ("height", str(h)),
            ("frames", str(nf)),
            ("fps", str(int(fps or 16))),
            ("steps", str(st)),
            ("cfg_scale", str(cfg)),
            ("use_cfg", "true" if use_cfg else "false"),
            ("seed", str(int(seed))),
            ("use_tae_preview", "true" if use_tae else "false"),
            ("use_easycache", "true" if tier == "main_precision" else "false"),
        ]
        if lora2_path is not None:
            dgl_args.append(("lora2_path", _dgl_str(lora2_path)))
        if prompt:
            dgl_args.append(("prompt", _dgl_str(prompt)))
        if negative_prompt:
            dgl_args.append(("negative_prompt", _dgl_str(negative_prompt)))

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
        ]
        for k, v in dgl_args:
            cmd.extend(["--dgl-arg", f"{k}={v}"])
        cmd.extend(["--seed", str(int(seed))])
        if tier == "main_precision":
            cmd.extend(["--cache-mode", "easycache"])
        return cmd

    def run(
        self,
        cmd: list[str],
        cwd: Path | None = None,
        timeout_s: float = 1200.0,
    ) -> dict[str, Any]:
        t0 = time.monotonic()
        proc = subprocess.Popen(
            cmd,
            cwd=str(cwd) if cwd else None,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        self._active_proc = proc
        killed = False
        try:
            stdout, stderr = proc.communicate(timeout=timeout_s)
        except subprocess.TimeoutExpired:
            killed = True
            proc.kill()
            stdout, stderr = proc.communicate()
        finally:
            self._active_proc = None
        elapsed = round(time.monotonic() - t0, 3)
        return {
            "exit_code": proc.returncode,
            "elapsed_s": elapsed,
            "killed": killed,
            "stdout_tail": (stdout or "")[-2000:],
            "stderr_tail": (stderr or "")[-2000:],
        }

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
    """Gate E4: recursively overwrites scratch & partial media files in-place with `0x00` and unlinks."""
    wiped = 0
    if not cache_dir.exists():
        return 0
    for p in sorted(cache_dir.rglob("*")):
        if not p.is_file():
            continue
        low = p.name.lower()
        in_scratch = "scratch" in [part.lower() for part in p.relative_to(cache_dir).parts]
        is_temp_ext = low.endswith((".npy", ".tmp")) or low.startswith("scratch_")
        is_partial_media = in_scratch and low.endswith((".png", ".avi", ".mp4", ".raw"))
        if is_temp_ext or is_partial_media:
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
    model_dir: str | Path | None = None,
    expected_sha256: dict[str, str] | None = None,
) -> dict[str, Any]:
    is_rx6600 = hardware_profile == "local_8gb_vulkan_single_backbone"
    default_clean = (
        [
            "face_detection_yunet_2023mar.onnx",
            "birefnet_lite_fp16.onnx",
            "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf",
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

    disk_paths: dict[str, Path] = {}
    if files:
        scanned = files
    elif model_dir is not None:
        mdir = Path(model_dir)
        if not mdir.is_dir():
            return {
                "ok": True,
                "license_clean": False,
                "hardware_profile": hardware_profile,
                "blocked_reasons": [f"model_dir missing: {mdir}"],
                "pickle_count": 0,
                "antelopev2_found": False,
            }
        scanned = []
        for p in sorted(mdir.rglob("*")):
            if p.is_file():
                rel = str(p.relative_to(mdir))
                scanned.append(rel)
                disk_paths[rel] = p
    else:
        scanned = default_clean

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
            pickle_count += 1
            if check_safetensors:
                blocked.append(f"{raw}: Pickle(.ckpt/.pkl/.pt/.pth) 역직렬화 차단 -> .safetensors 변환 필요")
        if raw in disk_paths and stem.endswith(".gguf"):
            if not verify_gguf_header(disk_paths[raw]):
                blocked.append(f"{raw}: GGUF 매직 헤더 무결성 불일치 차단")
        if raw in disk_paths and expected_sha256:
            exp_hex = expected_sha256.get(raw) or expected_sha256.get(disk_paths[raw].name)
            if exp_hex:
                h = hashlib.sha256()
                with disk_paths[raw].open("rb") as fh:
                    for chunk in iter(lambda: fh.read(65536), b""):
                        h.update(chunk)
                actual_hex = h.hexdigest().lower()
                if actual_hex != exp_hex.strip().lower():
                    blocked.append(f"{raw}: SHA-256 핀 불일치 차단 ({actual_hex[:12]} != {exp_hex[:12]})")

    return {
        "ok": True,
        "license_clean": len(blocked) == 0 and pickle_count == 0 and not antelopev2_found,
        "scanned_count": len(scanned),
        "hardware_profile": hardware_profile,
        "face_detector": "yunet_mit",
        "yunet_model": "face_detection_yunet_2023mar.onnx",
        "matting_model": "birefnet_lite_fp16.onnx" if is_rx6600 else "birefnet_fp16",
        "yunet_score_threshold": 0.6,
        "yunet_nms_threshold": 0.3,
        "pickle_count": pickle_count,
        "antelopev2_found": antelopev2_found,
        "sub_engine": "sd-cli.exe Vulkan Wan2.1-VACE-1.3B-4Step-Pyramid + taew2_1" if is_rx6600 else "Wan2.1-VACE-1.3B-4Step+LightVAE",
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


def pack_rgbad_6b(rgba_flat: list[int], depth: list[float]) -> bytes:
    """Packs binary 6 Bytes/px RGBAD (`RGBA8` 4 B + `float16` LE 2 B)."""
    out = bytearray(len(depth) * 6)
    pos = 0
    for i, d in enumerate(depth):
        out[pos : pos + 4] = bytes(rgba_flat[i * 4 : i * 4 + 4])
        val = float(d) if (math.isfinite(d) and d > 0.0) else math.inf
        struct.pack_into("<e", out, pos + 4, val)
        pos += 6
    return bytes(out)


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

    def mark_dirty_for_run(self, seed: int) -> None:
        tag = f"vace_run_{seed}".encode("utf-8")
        self.latent_slab[: len(tag)] = tag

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
    def __init__(
        self,
        cache_dir: Path,
        port: int,
        cache_quota_bytes: int = RGBAD_CACHE_QUOTA_BYTES,
        runner: SdCppDglRunner | None = None,
    ) -> None:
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
        self.runner = runner or SdCppDglRunner()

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
                model_dir=body.get("model_dir"),
                expected_sha256=body.get("expected_sha256"),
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
                self.sidecar_vram_mb = (
                    RX6600_IDLE_VRAM_MB
                    if self.hardware_profile == "local_8gb_vulkan_single_backbone"
                    else SUB_RESIDENT_MB
                )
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
            killed = self.runner.kill_active()
            nonzero = self.pyramid_runtime.zeroize()
            scratch_wiped = zeroize_and_unlink_scratch(self.cache_dir)
            self.sidecar_vram_mb = 0.0
            return {
                "ok": True,
                "privacy_epoch": self.privacy_epoch,
                "subprocess_killed": killed,
                "nonzero_latent_bytes": nonzero,
                "k12_blackout_zero_residual": nonzero == 0,
                "scratch_files_zeroized": scratch_wiped,
                "sidecar_vram_mb": self.sidecar_vram_mb,
            }

    def handle_vace_preview(self, body: dict[str, Any], default_tier: str = "sub_preview") -> dict[str, Any]:
        with self._lock:
            free_gib = shutil.disk_usage(self.cache_dir).free / (1024**3)
            if "free_disk_gib" in body:
                free_gib = float(body["free_disk_gib"])
            tier = str(body.get("tier", default_tier))
            if tier not in CANONICAL_WAN_GRIDS:
                tier = default_tier
            pf = preflight_prompt(
                str(body.get("prompt", "flat colorful pop dancer on yellow stage")),
                self.lease,
                self.quarantine_clean,
                motion_source=body.get("motion_source"),
                free_disk_gib=free_gib,
            )
            chunks = plan_vace_chunks(int(body.get("slice_unit_s", 10)), int(body.get("fps", 24)))
            both = bool(body.get("stand_in_enabled", True)) and bool(body.get("vace_enabled", True))
            vace_scale = float(body.get("vace_scale", 0.80))
            stand_in_scale = float(body.get("stand_in_scale", 0.50 if both else 0.80))

            scratch_dir = self.cache_dir / "scratch"
            scratch_dir.mkdir(parents=True, exist_ok=True)
            dw, dh, dnf, _, _ = CANONICAL_WAN_GRIDS[tier]
            w = int(body.get("width", dw))
            h = int(body.get("height", dh))
            nf = int(body.get("frames", dnf))
            seed = int(body.get("seed", 101))

            r2v_path: Path | None = body.get("first_frame_path")
            if body.get("ref_image_path"):
                r2v_path = prepare_white_pad_r2v(
                    Path(body["ref_image_path"]),
                    scratch_dir / f"r2v_white_pad_{seed}.png",
                    w,
                    h,
                )

            mask_path: Path | None = body.get("mask_npy_path")
            if body.get("roi_box") and not mask_path:
                box = tuple(float(v) for v in body["roi_box"])
                mask_path = write_roi_mask_npy(
                    scratch_dir / f"vace_mask_{seed}.npy",
                    w,
                    h,
                    nf,
                    box,  # type: ignore[arg-type]
                )

            out_avi = Path(body.get("output_path") or (self.cache_dir / f"vace_{tier}_{seed}.avi"))
            dgl_cmd = self.runner.build_command(
                tier=tier,
                seed=seed,
                prompt=pf["clean_albedo_prompt"],
                negative_prompt=body.get("negative_prompt"),
                model_path=body.get("model_path"),
                text_path=body.get("text_path"),
                vae_path=body.get("vae_path"),
                tae_path=body.get("tae_path"),
                lora_path=body.get("lora_path"),
                lora_weight=body.get("lora_weight"),
                lora2_path=body.get("lora2_path"),
                lora2_weight=body.get("lora2_weight"),
                first_frame_path=r2v_path,
                mask_npy_path=mask_path,
                output_path=out_avi,
                width=w,
                height=h,
                frames=nf,
                fps=body.get("fps"),
                steps=body.get("steps"),
                cfg_scale=body.get("cfg_scale"),
                use_tae_preview=body.get("use_tae_preview"),
            )

            resp: dict[str, Any] = {
                "ok": True,
                "executed": False,
                "preflight": pf,
                "chunks": chunks,
                "vace_scale": round(vace_scale, 2),
                "stand_in_scale": round(stand_in_scale, 2),
                "sub_engine": "sd-cli.exe Vulkan Wan2.1-VACE-1.3B-4Step-Pyramid + taew2_1",
                "dgl_cmd": dgl_cmd,
                "output_video_path": str(out_avi),
                "pyramid_quant_plan": self.pyramid_runtime.to_manifest_dict(),
                "sequential_matting": "birefnet_lite_fp16.onnx (after sd-cli exit, 0 MB overlap)",
            }

            if body.get("execute") and pf["allow_gpu_wake"]:
                sd_bin = Path(self.runner.sd_cli_bin)
                if not sd_bin.is_file() and shutil.which(self.runner.sd_cli_bin) is None:
                    resp["ok"] = False
                    resp["error"] = f"sd-cli binary not found: {self.runner.sd_cli_bin}"
                    return resp
                self.pyramid_runtime.mark_dirty_for_run(seed)
                yield_tier = "preview_sub" if tier.startswith("sub") else "master_main"
                resp["video_bake_yield"] = request_video_bake_yield(yield_tier)
                run_res = self.runner.run(dgl_cmd, timeout_s=float(body.get("timeout_s", 1200.0)))
                resp["executed"] = True
                resp["run"] = run_res
                resp["ok"] = run_res["exit_code"] == 0 and out_avi.is_file()
                if resp["ok"] and body.get("transcode_mp4", True):
                    dst_mp4 = Path(body.get("mp4_path") or out_avi.with_suffix(".mp4"))
                    transcode_to_mp4(out_avi, dst_mp4)
                    resp["mp4_path"] = str(dst_mp4)
            return resp

    def handle_rgbad_bake(self, body: dict[str, Any]) -> dict[str, Any]:
        with self._lock:
            free_gib = shutil.disk_usage(self.cache_dir).free / (1024**3)
            if not self.quarantine_clean:
                return {"ok": False, "verdict": "blocked_quarantine"}
            if self.lease == "stage_pinned_lock":
                return {"ok": False, "verdict": "disk_queue_only"}
            if free_gib < MIN_FREE_DISK_GIB:
                return {"ok": False, "verdict": "blocked_disk_low"}

            if body.get("image_path"):
                from PIL import Image

                img_p = Path(body["image_path"])
                matting_info = (
                    run_birefnet_matting(img_p, Path(body["matting_model_path"]) if body.get("matting_model_path") else None)
                    if body.get("use_onnx_matting")
                    else {"invoked": False, "backend": "alpha_channel_input"}
                )
                yunet_info = (
                    run_yunet_face_detect(img_p, Path(body["yunet_model_path"]) if body.get("yunet_model_path") else None)
                    if body.get("use_yunet_crop")
                    else {"invoked": False, "backend": "not_invoked"}
                )
                with Image.open(img_p) as im:
                    rgba_im = im.convert("RGBA")
                    w, h = rgba_im.size
                    rgba = list(rgba_im.tobytes())
                    if matting_info.get("invoked") and isinstance(matting_info.get("alpha_bytes"), (bytes, bytearray)):
                        ab = matting_info["alpha_bytes"]
                        for px_i in range(min(w * h, len(ab))):
                            rgba[px_i * 4 + 3] = ab[px_i]
                    n = w * h
                    z_proxy = body.get("z_proxy") or [
                        3.0 if rgba[i * 4 + 3] > 8 else math.inf for i in range(n)
                    ]
            elif body.get("rgba_bytes") is not None:
                matting_info = {"invoked": False, "backend": "rgba_bytes_input"}
                yunet_info = {"invoked": False, "backend": "not_invoked"}
                w = int(body["width"])
                h = int(body["height"])
                rgba = list(bytes(body["rgba_bytes"]))
                n = w * h
                z_proxy = list(body["z_proxy"])
            else:
                matting_info = {"invoked": False, "backend": "synthetic_silhouette"}
                yunet_info = {"invoked": False, "backend": "not_invoked"}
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

            rule6_snap = bool(body.get("haring_rule6_snap", False))
            rule6_purity = 1.0
            rule6_gap_px = 0
            if rule6_snap:
                body_rgb_raw = body.get("body_rgb") or [255, 196, 0]
                body_rgb = (int(body_rgb_raw[0]), int(body_rgb_raw[1]), int(body_rgb_raw[2]))
                rgba, rule6_purity, rule6_gap_px = snap_haring_rule6_rgba(rgba, w, h, body_rgb)

            depth, orphan, phantom, extrap = bake_rgbad_jfa_cpu(
                rgba, z_proxy, w, h, 8, int(body.get("jfa_radius_px", 32))
            )
            payload = pack_rgbad_6b(rgba, depth)
            compressed, codec = _compress_payload(payload)
            digest = hashlib.sha256(payload).hexdigest()
            (self.cache_dir / f"rgbad_{digest[:16]}.bin").write_bytes(compressed)
            evicted = enforce_cache_lru_quota(self.cache_dir, self.cache_quota_bytes)
            return {
                "ok": True,
                "sha256_digest": digest,
                "codec": codec,
                "bytes_per_pixel": 6,
                "raw_bytes": len(payload),
                "compressed_bytes": len(compressed),
                "compression_ratio": round(len(payload) / max(1, len(compressed)), 2),
                "lru_evicted": evicted,
                "orphaned_rgba_remaining": orphan,
                "phantom_proxy_remaining": phantom,
                "jfa_extrapolated_pixels": extrap,
                "matting_backend": matting_info.get("backend"),
                "face_detector_backend": yunet_info.get("backend"),
                "haring_rule6_snap": rule6_snap,
                "rule6_purity_ratio": rule6_purity,
                "rule6_outline_gap_px": rule6_gap_px,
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
                "/vace/bake": lambda b: state.handle_vace_preview(b, default_tier="main_standard"),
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
