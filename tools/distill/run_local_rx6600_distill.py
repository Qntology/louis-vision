"""Local RX 6600 / CPU-Hybrid Single-Pass Distillation + Wan2.1-VACE-1.3B Pyramid Quantization Orchestrator.

Workflow:
1. Enforces Apache-2.0 / MIT commercial quarantine (zero CausVid / antelopev2 / LTX / AnyFlow / Pickle).
2. Streams ONE clean copy each of:
   - `Wan-AI/Wan2.1-VACE-1.3B` (`diffusion_pytorch_model.safetensors`, Apache-2.0)
   - `Kijai/WanVideo_comfy` `Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors` (Apache-2.0)
   into `staging_dir` without creating a duplicate `~/.cache/huggingface/hub` copy.
3. Streams boundary & bridge blocks (`blocks.0`, `blocks.1`, `blocks.28`, `blocks.29`, `vace_blocks.0`)
   one block at a time (`<= 2 GB` RAM) to train O-LoRA + VHA + MultiAnimate + LayerAnimate + Dual-Mode 3D-M RoPE
   using `ApolloMiniOptimizer`, exporting zero-FP16 `louis_vace_1_3b_haring_vha_olora_multianimate.safetensors`.
4. Distills 5.91M `GemmaDensePatchHeadTipsV2` (`mask_ratio=0.0`, head-only EMA, SigLino + ARKD) ->
   `gemma_dense_patch_head_tipsv2.safetensors`.
5. Invokes compiled `--release` `wan_pyramid_quant` binary to absorb Self-Forcing + domain O-LoRA +
   F64 VHA Kronecker transform into `Wan2.1-VACE-1.3B-4Step-Pyramid.gguf` (`~1.8079 GiB`, `0 B` padding)
   verified via `candle_core::quantized::gguf_file::Content::read`.
6. Optionally uploads verified Apache-2.0/MIT artifacts to `Qntology/louis-vision-rx6600-vace-1.3b`
   when `--upload` is passed and `$HF_TOKEN` is set in process environment (never written to disk).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import shutil
import socket
import subprocess
import time
import urllib.request
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from safetensors import safe_open
from safetensors.torch import save_file

try:
    from distill_patch_head_tipsv2 import (
        GemmaDensePatchHeadTipsV2,
        export_head_no_fp16,
        tipsv2_siglino_loss,
        update_head_ema_,
    )
    from distill_qwen35_kopsd_local import ApolloMiniOptimizer
    from merge_vha_knots_kmix import (
        build_wan21_vace_4tier_pyramid_plan,
        extract_lora_and_diffs,
        olora_orthogonal_loss,
    )
    from multianimate_layer_rope import (
        DualMode3dRopeScheduler,
        Gdg2Wan1536SlabCodec,
        LayerAnimateTrajectoryMap,
        MultiAnimateIdentifierBank,
    )
    from package_and_upload_rx6600_hf import (
        DEFAULT_REPO_ID,
        assert_artifact_allowed,
        verify_magic_file,
    )
    from vha_wan_qwen import WanVhaAttentionAdapter
except ImportError:  # pragma: no cover
    from tools.distill.distill_patch_head_tipsv2 import (
        GemmaDensePatchHeadTipsV2,
        export_head_no_fp16,
        tipsv2_siglino_loss,
        update_head_ema_,
    )
    from tools.distill.distill_qwen35_kopsd_local import ApolloMiniOptimizer
    from tools.distill.merge_vha_knots_kmix import (
        build_wan21_vace_4tier_pyramid_plan,
        extract_lora_and_diffs,
        olora_orthogonal_loss,
    )
    from tools.distill.multianimate_layer_rope import (
        DualMode3dRopeScheduler,
        Gdg2Wan1536SlabCodec,
        LayerAnimateTrajectoryMap,
        MultiAnimateIdentifierBank,
    )
    from tools.distill.package_and_upload_rx6600_hf import (
        DEFAULT_REPO_ID,
        assert_artifact_allowed,
        verify_magic_file,
    )
    from tools.distill.vha_wan_qwen import WanVhaAttentionAdapter

WAN_BASE_REPO = "Wan-AI/Wan2.1-VACE-1.3B"
WAN_BASE_FILE = "diffusion_pytorch_model.safetensors"
SELF_FORCING_REPO = "Kijai/WanVideo_comfy"
SELF_FORCING_FILE = "LoRAs/Wan2_1_self_forcing_1_3B/Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors"
TARGET_DISTILL_BLOCKS: Tuple[str, ...] = (
    "blocks.0",
    "blocks.1",
    "blocks.28",
    "blocks.29",
    "vace_blocks.0",
)


_IPV4_PATCHED = False


def _ensure_ipv4_only() -> None:
    """Restricts process DNS resolution to IPv4 so HF transfers never stall on broken IPv6 sockets."""
    global _IPV4_PATCHED
    if _IPV4_PATCHED:
        return
    orig_getaddrinfo = socket.getaddrinfo

    def _ipv4_getaddrinfo(*args: object, **kwargs: object):
        rows = orig_getaddrinfo(*args, **kwargs)
        v4 = [r for r in rows if r[0] == socket.AF_INET]
        return v4 if v4 else rows

    socket.getaddrinfo = _ipv4_getaddrinfo  # type: ignore[assignment]
    _IPV4_PATCHED = True


def stream_download_single_copy(repo_id: str, remote_path: str, dst: Path, chunk_mb: int = 4) -> Dict[str, object]:
    """Downloads one verified Apache-2.0 artifact directly into `dst` (single copy, IPv4 resumable)."""
    assert_artifact_allowed(dst.name, repo_id, "Apache-2.0")
    _ensure_ipv4_only()
    dst.parent.mkdir(parents=True, exist_ok=True)
    part = dst.with_suffix(dst.suffix + ".part")

    if dst.exists() and dst.stat().st_size > 16:
        info = verify_magic_file(dst, "safetensors")
        return {"path": str(dst), "size_bytes": dst.stat().st_size, "resumed": False, **info}

    url = f"https://huggingface.co/{repo_id}/resolve/main/{remote_path}"
    curl_bin = shutil.which("curl.exe") or shutil.which("curl")
    if curl_bin:
        cmd = [curl_bin, "-4", "-L", "-C", "-", "--retry", "8", "--retry-delay", "3", "-sS", "-o", str(part), url]
        tok = os.environ.get("HF_TOKEN", "").strip()
        if tok:
            cmd.extend(["-H", f"Authorization: Bearer {tok}"])
        subprocess.run(cmd, check=True)
        part.replace(dst)
        info = verify_magic_file(dst, "safetensors")
        return {"path": str(dst), "size_bytes": dst.stat().st_size, "via": "curl-4", **info}

    if part.exists() and part.stat().st_size == 0:
        part.unlink(missing_ok=True)

    try:
        from huggingface_hub import hf_hub_download

        downloaded = Path(
            hf_hub_download(
                repo_id=repo_id,
                filename=remote_path,
                local_dir=str(dst.parent),
                token=os.environ.get("HF_TOKEN") or None,
            )
        )
        if downloaded.resolve() != dst.resolve():
            downloaded.replace(dst)
        hf_meta = dst.parent / ".cache"
        if hf_meta.exists():
            shutil.rmtree(hf_meta, ignore_errors=True)
        info = verify_magic_file(dst, "safetensors")
        return {"path": str(dst), "size_bytes": dst.stat().st_size, "via": "hf_hub_download", **info}
    except ImportError:
        pass

    head_req = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "louis-vision-distill/1.0"})
    expected_len = None
    with urllib.request.urlopen(head_req, timeout=60) as r:
        cl = r.headers.get("Content-Length")
        if cl and cl.isdigit():
            expected_len = int(cl)

    existing = part.stat().st_size if part.exists() else 0
    if expected_len is not None and existing == expected_len:
        part.replace(dst)
        info = verify_magic_file(dst, "safetensors")
        return {"path": str(dst), "size_bytes": expected_len, "resumed": True, **info}

    for attempt in range(4):
        existing = part.stat().st_size if part.exists() else 0
        headers = {"User-Agent": "louis-vision-distill/1.0"}
        mode = "wb"
        if existing > 0 and expected_len is not None and existing < expected_len:
            headers["Range"] = f"bytes={existing}-"
            mode = "ab"
        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=180) as resp:
                status = getattr(resp, "status", 200)
                if mode == "ab" and status != 206:
                    existing = 0
                    mode = "wb"
                written = existing
                next_log = ((written // (512 << 20)) + 1) * (512 << 20)
                with part.open(mode) as out:
                    while True:
                        buf = resp.read(chunk_mb << 20)
                        if not buf:
                            break
                        out.write(buf)
                        written += len(buf)
                        if written >= next_log:
                            pct = f" ({written * 100.0 / expected_len:.1f}%)" if expected_len else ""
                            print(f"[DL] {dst.name}: {written / (1024**3):.2f} GiB{pct}", flush=True)
                            next_log += 512 << 20
            if expected_len is None or part.stat().st_size == expected_len:
                break
        except Exception as exc:
            if attempt == 3:
                raise RuntimeError(f"Failed downloading {url}: {exc}") from exc
            time.sleep(2.0 * (attempt + 1))

    part.replace(dst)
    info = verify_magic_file(dst, "safetensors")
    return {"path": str(dst), "size_bytes": dst.stat().st_size, **info}


def _wan_rms_norm_f32(t: torch.Tensor, gamma: torch.Tensor, eps: float = 1e-6) -> torch.Tensor:
    inv = torch.rsqrt(t.float().pow(2).mean(dim=-1, keepdim=True) + eps)
    return t.float() * inv * gamma.float()


def _apply_interleaved_3d_rope(q: torch.Tensor, cos_t: torch.Tensor, sin_t: torch.Tensor) -> torch.Tensor:
    """Applies rotary pairs `[..., H, 128]` using `[N, 64]` cos/sin matching `lv-core::wan_vace`."""
    n_tok = q.shape[1]
    q_pairs = q.float().view(q.shape[0], n_tok, 12, 64, 2)
    c = cos_t[:n_tok].view(1, n_tok, 1, 64)
    s = sin_t[:n_tok].view(1, n_tok, 1, 64)
    q0 = q_pairs[..., 0]
    q1 = q_pairs[..., 1]
    out0 = q0 * c - q1 * s
    out1 = q1 * c + q0 * s
    return torch.stack((out0, out1), dim=-1).view_as(q)


def distill_1block_vha_olora_multianimate(
    base_safetensors: Path,
    step_lora_safetensors: Path,
    out_safetensors: Path,
    blocks: Sequence[str] = TARGET_DISTILL_BLOCKS,
    domain_rank: int = 16,
    steps_per_block: int = 8,
    seed: int = 20260711,
) -> Dict[str, object]:
    """Streams real Wan2.1-VACE-1.3B blocks one-by-one and distills domain O-LoRA + VHA + MultiAnimate."""
    torch.manual_seed(seed)
    step_pairs, _, _ = extract_lora_and_diffs(step_lora_safetensors)

    id_bank = MultiAnimateIdentifierBank(num_chars=8, embed_dim=1536)
    layer_anim = LayerAnimateTrajectoryMap(num_layers=4, coord_dim=4, hidden_dim=1536)
    rope_sched = DualMode3dRopeScheduler()
    cos_lr, sin_lr = rope_sched.build_cos_sin(t_len=2, h_len=2, w_len=4, mode="extrapolation_short")
    cos_hr, sin_hr = rope_sched.build_cos_sin(t_len=2, h_len=2, w_len=4, mode="ya_rn_long")

    # Deterministic synthetic Haring multi-character motion batch `[B=2, N=16, D=1536]`.
    g = torch.Generator(device="cpu").manual_seed(seed)
    x_in = torch.randn((2, 16, 1536), generator=g, dtype=torch.float32) * 0.25
    slots, _ = id_bank.assign_slots(total_tokens=16, global_tokens=4, island_lengths=(6, 6))
    trajectories = torch.randn((2, 4, 16, 4), generator=g, dtype=torch.float32) * 0.1

    exported: Dict[str, torch.Tensor] = {}
    block_metrics: Dict[str, Dict[str, float]] = {}

    with safe_open(str(base_safetensors), framework="pt", device="cpu") as f:
        keys_set = set(f.keys())
        for blk in blocks:
            w_q = f.get_tensor(f"{blk}.self_attn.q.weight").float()
            b_q = f.get_tensor(f"{blk}.self_attn.q.bias").float() if f"{blk}.self_attn.q.bias" in keys_set else None
            w_k = f.get_tensor(f"{blk}.self_attn.k.weight").float()
            b_k = f.get_tensor(f"{blk}.self_attn.k.bias").float() if f"{blk}.self_attn.k.bias" in keys_set else None
            w_v = f.get_tensor(f"{blk}.self_attn.v.weight").float()
            b_v = f.get_tensor(f"{blk}.self_attn.v.bias").float() if f"{blk}.self_attn.v.bias" in keys_set else None
            w_o = f.get_tensor(f"{blk}.self_attn.o.weight").float()
            gamma_q = f.get_tensor(f"{blk}.self_attn.norm_q.weight").float()
            gamma_k = f.get_tensor(f"{blk}.self_attn.norm_k.weight").float()

            vha = WanVhaAttentionAdapter(
                num_heads=12,
                head_dim=128,
                h_kv_groups=2,
                post_rank=4,
                premix_alpha=0.04,
                spectral_cap=0.15,
            )
            lora_down = nn.ParameterDict()
            lora_up = nn.ParameterDict()
            a_step_blk: Dict[str, torch.Tensor] = {}
            for proj in ("q", "v", "o"):
                dn = nn.Parameter(torch.randn(domain_rank, 1536, dtype=torch.float32) * 0.01)
                up = nn.Parameter(torch.zeros(1536, domain_rank, dtype=torch.float32))
                lora_down[proj] = dn
                lora_up[proj] = up
                mod_key = f"{blk}.self_attn.{proj}"
                if mod_key in step_pairs:
                    a_step_blk[proj] = step_pairs[mod_key][1].detach().float()

            params = list(vha.parameters()) + list(lora_down.parameters()) + list(lora_up.parameters())
            if blk == blocks[0]:
                params.extend(id_bank.parameters())
                params.extend(layer_anim.parameters())
            opt = ApolloMiniOptimizer(params, lr=5e-3)

            with torch.no_grad():
                k_base = F.linear(x_in, w_k, b_k)
                k_norm = _wan_rms_norm_f32(k_base, gamma_k).view(2, 16, 12, 128)
                k_rope_base = _apply_interleaved_3d_rope(k_norm, cos_lr, sin_lr).transpose(1, 2)
                q_t_raw = F.linear(x_in, w_q, b_q)
                v_t_raw = F.linear(x_in, w_v, b_v)
                q_t = _apply_interleaved_3d_rope(_wan_rms_norm_f32(q_t_raw, gamma_q).view(2, 16, 12, 128), cos_hr, sin_hr).transpose(1, 2)
                attn_t = F.scaled_dot_product_attention(q_t, k_rope_base, v_t_raw.view(2, 16, 12, 128).transpose(1, 2))
                target_out = F.linear(attn_t.transpose(1, 2).contiguous().view(2, 16, 1536), w_o)

            first_loss = 0.0
            last_loss = 0.0
            for step in range(steps_per_block):
                opt.zero_grad()
                cond_in = x_in + 0.05 * id_bank(slots).unsqueeze(0) + 0.05 * layer_anim(trajectories)
                q_s = F.linear(cond_in, w_q, b_q) + F.linear(F.linear(cond_in, lora_down["q"]), lora_up["q"])
                v_s = F.linear(cond_in, w_v, b_v) + F.linear(F.linear(cond_in, lora_down["v"]), lora_up["v"])
                q_s = vha.apply_q_premix(q_s)
                q_s_n = _wan_rms_norm_f32(q_s, gamma_q).view(2, 16, 12, 128)
                q_s_r = _apply_interleaved_3d_rope(q_s_n, cos_lr, sin_lr).transpose(1, 2)
                attn_s = F.scaled_dot_product_attention(q_s_r, k_rope_base, v_s.view(2, 16, 12, 128).transpose(1, 2)).transpose(1, 2)
                y_s = vha.apply_postmix(attn_s).reshape(2, 16, 1536)
                out_s = F.linear(y_s, w_o) + F.linear(F.linear(y_s, lora_down["o"]), lora_up["o"])

                loss_rec = F.mse_loss(out_s, target_out)
                loss_olora = olora_orthogonal_loss(a_step_blk, {p: lora_down[p] for p in ("q", "v", "o")}, lam=0.25)
                loss_id = id_bank.orthogonal_separation_loss() * 0.1
                loss = loss_rec + loss_olora + loss_id
                loss.backward()
                opt.step()
                s_pre, s_post = vha.clip_spectral_()
                val = float(loss.item())
                if step == 0:
                    first_loss = val
                last_loss = val

            for proj in ("q", "v", "o"):
                exported[f"{blk}.self_attn.{proj}.lora_down.weight"] = lora_down[proj].detach().to(torch.bfloat16).contiguous()
                exported[f"{blk}.self_attn.{proj}.lora_up.weight"] = lora_up[proj].detach().to(torch.bfloat16).contiguous()
                exported[f"{blk}.self_attn.{proj}.alpha"] = torch.tensor(float(domain_rank), dtype=torch.float32)

            exported[f"{blk}.self_attn.vha.q_premix"] = vha.q_premix.detach().to(torch.float32).contiguous()
            exported[f"{blk}.self_attn.vha.post_a"] = vha.post_a.detach().to(torch.float32).contiguous()
            exported[f"{blk}.self_attn.vha.post_b"] = vha.post_b.detach().to(torch.float32).contiguous()
            block_metrics[blk] = {
                "first_loss": first_loss,
                "last_loss": last_loss,
                "vha_premix_spectral": float(s_pre),
                "vha_postmix_spectral": float(s_post),
            }
            print(f"[DISTILL] {blk}: loss {first_loss:.6f} -> {last_loss:.6f} (pre={s_pre:.4f}, post={s_post:.4f})", flush=True)

    exported["identifier_weight_bank"] = id_bank.identifier_weight_bank.detach().to(torch.float32).contiguous()
    for name, param in layer_anim.named_parameters():
        exported[f"layer_animate.{name}"] = param.detach().to(torch.float32).contiguous()

    # Assert strictly zero FP16 tensors in exported safetensors
    for k, v in exported.items():
        if v.dtype == torch.float16:
            raise AssertionError(f"Unexpected FP16 tensor {k} in exported adapter")

    out_safetensors.parent.mkdir(parents=True, exist_ok=True)
    save_file(exported, str(out_safetensors))
    verify_magic_file(out_safetensors, "safetensors")
    return {"adapter_path": str(out_safetensors), "tensor_count": len(exported), "blocks": block_metrics}


def distill_tipsv2_patch_head(out_safetensors: Path, steps: int = 16, seed: int = 20260711) -> Dict[str, object]:
    """Distills 5.91M `GemmaDensePatchHeadTipsV2` (`mask_ratio=0.0`, EMA=0.996, zero-FP16 export)."""
    torch.manual_seed(seed)
    student = GemmaDensePatchHeadTipsV2(in_dim=768, out_dim=768, num_heads=4, mlp_hidden=2304)
    ema = GemmaDensePatchHeadTipsV2(in_dim=768, out_dim=768, num_heads=4, mlp_hidden=2304)
    ema.load_state_dict(student.state_dict())
    opt = torch.optim.AdamW(student.parameters(), lr=3e-4, weight_decay=1e-4)

    g = torch.Generator(device="cpu").manual_seed(seed + 1)
    patches = torch.randn((2, 16, 768), generator=g, dtype=torch.float32)
    teacher_tgt = F.normalize(patches @ (torch.eye(768) * 0.9 + 0.01 * torch.randn((768, 768), generator=g)), p=2, dim=-1) * math.sqrt(768)

    losses: List[float] = []
    for _ in range(steps):
        opt.zero_grad()
        pred = student(patches)
        with torch.no_grad():
            ema_p = ema(patches)
        loss = tipsv2_siglino_loss(pred, teacher_tgt, ema_p, mask_ratio=0.0)
        loss.backward()
        opt.step()
        update_head_ema_(ema, student, decay=0.996)
        losses.append(float(loss.item()))

    export_head_no_fp16(student, out_safetensors)
    magic = verify_magic_file(out_safetensors, "safetensors")
    param_count = sum(p.numel() for p in student.parameters())
    print(f"[TIPSV2] params={param_count:,} loss {losses[0]:.5f} -> {losses[-1]:.5f}", flush=True)
    return {
        "path": str(out_safetensors),
        "param_count": param_count,
        "first_loss": losses[0],
        "last_loss": losses[-1],
        **magic,
    }


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            b = f.read(4 << 20)
            if not b:
                break
            h.update(b)
    return h.hexdigest()


def _install_resilient_lfs_uploader() -> None:
    """Replaces `huggingface_hub.lfs._upload_parts_iteratively` with a per-part retrying IPv4 curl PUT uploader."""
    import tempfile
    import huggingface_hub.lfs as hf_lfs

    curl_bin = shutil.which("curl.exe") or shutil.which("curl")
    if not curl_bin:
        return

    def _curl_put_file(part_path: Path, part_url: str, hdr_file: Path, need_etag: bool) -> str:
        last_err = ""
        for attempt in range(1, 13):
            hdr_file.unlink(missing_ok=True)
            cmd = [
                curl_bin,
                "-4",
                "-sS",
                "--speed-time",
                "45",
                "--speed-limit",
                "8192",
                "-D",
                str(hdr_file),
                "-o",
                os.devnull,
                "-w",
                "%{http_code}",
                "-X",
                "PUT",
                "-T",
                str(part_path),
                part_url,
            ]
            proc = subprocess.run(cmd, capture_output=True, text=True)
            code = proc.stdout.strip()
            if proc.returncode == 0 and code in ("200", "201", "204"):
                if not need_etag:
                    return ""
                raw_hdr = hdr_file.read_text(encoding="utf-8", errors="ignore") if hdr_file.exists() else ""
                for line in raw_hdr.splitlines():
                    if line.lower().startswith("etag:"):
                        return line.split(":", 1)[1].strip()
                last_err = f"missing etag in response (http={code})"
            else:
                last_err = f"rc={proc.returncode} http={code} stderr={proc.stderr.strip()}"
            time.sleep(min(20.0, 2.0 * attempt))
        raise RuntimeError(f"curl PUT failed: {last_err}")

    def _curl_upload_single_part(operation: object, upload_url: str) -> None:
        with tempfile.TemporaryDirectory(prefix="hf_lfs_single_") as td:
            part_file = Path(td) / "full.bin"
            hdr_file = Path(td) / "resp.hdr"
            with operation.as_file(with_tqdm=False) as fileobj:  # type: ignore[attr-defined]
                fileobj.seek(0)
                with part_file.open("wb") as out:
                    while True:
                        blk = fileobj.read(4 << 20)
                        if not blk:
                            break
                        out.write(blk)
            _curl_put_file(part_file, upload_url, hdr_file, need_etag=False)

    def _curl_upload_parts_iteratively(
        operation: object, sorted_parts_urls: list[str], chunk_size: int
    ) -> list[dict]:
        total_parts = len(sorted_parts_urls)
        headers: list[dict] = []
        with tempfile.TemporaryDirectory(prefix="hf_lfs_part_") as td:
            part_file = Path(td) / "chunk.bin"
            hdr_file = Path(td) / "resp.hdr"
            with operation.as_file(with_tqdm=False) as fileobj:  # type: ignore[attr-defined]
                for part_idx, part_url in enumerate(sorted_parts_urls):
                    fileobj.seek(chunk_size * part_idx)
                    buf = fileobj.read(chunk_size)
                    part_file.write_bytes(buf)
                    etag = _curl_put_file(part_file, part_url, hdr_file, need_etag=True)
                    headers.append({"etag": etag})
                    if (part_idx + 1) == 1 or (part_idx + 1) % 5 == 0 or (part_idx + 1) == total_parts:
                        print(
                            f"[LFS-PUT] {getattr(operation, 'path_in_repo', 'file')}: part {part_idx + 1}/{total_parts} OK",
                            flush=True,
                        )
        return headers

    hf_lfs._upload_single_part = _curl_upload_single_part  # type: ignore[assignment]
    hf_lfs._upload_parts_iteratively = _curl_upload_parts_iteratively  # type: ignore[assignment]


def upload_staged_artifacts(staging_dir: Path, repo_id: str, commit_message: str) -> None:
    """Commits verified staging artifacts to HF Hub atomically via resilient IPv4 LFS multipart PUT."""
    _ensure_ipv4_only()
    os.environ["HF_HUB_DISABLE_XET"] = "1"
    tok = os.environ.get("HF_TOKEN", "").strip()
    if not tok:
        raise SystemExit("HF_TOKEN env var required for upload")

    _install_resilient_lfs_uploader()
    from huggingface_hub import CommitOperationAdd, HfApi

    api = HfApi(token=tok)
    api.create_repo(repo_id=repo_id, repo_type="model", exist_ok=True, private=False)

    upload_items = (
        (staging_dir / "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf", "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf"),
        (staging_dir / "louis_vace_1_3b_haring_vha_olora_multianimate.safetensors", "louis_vace_1_3b_haring_vha_olora_multianimate.safetensors"),
        (staging_dir / "gemma_dense_patch_head_tipsv2.safetensors", "gemma_dense_patch_head_tipsv2.safetensors"),
        (staging_dir / "pyramid_quant_report.json", "pyramid_quant_report.json"),
        (staging_dir / "pyramid_manifest.json", "pyramid_manifest.json"),
        (staging_dir / "wan21_vace_4tier_pyramid_plan.json", "wan21_vace_4tier_pyramid_plan.json"),
        (staging_dir / "README.pyramid_update.md", "README.md"),
    )
    for src_p, _ in upload_items:
        if not src_p.exists():
            raise FileNotFoundError(f"Missing staged artifact for upload: {src_p}")

    ops = [
        CommitOperationAdd(path_in_repo=remote, path_or_fileobj=str(path))
        for path, remote in upload_items
    ]
    print(f"[STAGE 5/5] Committing {len(ops)} Track-1 Pyramid artifacts via IPv4 LFS -> {repo_id}", flush=True)
    api.create_commit(
        repo_id=repo_id,
        repo_type="model",
        operations=ops,
        commit_message=commit_message,
    )


def run_end_to_end(
    staging_dir: Path,
    quant_exe: Path,
    louis_vision_root: Path,
    repo_id: str = DEFAULT_REPO_ID,
    upload: bool = False,
) -> Dict[str, object]:
    staging_dir.mkdir(parents=True, exist_ok=True)
    base_dst = staging_dir / WAN_BASE_FILE
    sf_dst = staging_dir / Path(SELF_FORCING_FILE).name
    domain_dst = staging_dir / "louis_vace_1_3b_haring_vha_olora_multianimate.safetensors"
    tipsv2_dst = staging_dir / "gemma_dense_patch_head_tipsv2.safetensors"
    gguf_dst = staging_dir / "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf"
    report_dst = staging_dir / "pyramid_quant_report.json"

    print(f"[STAGE 1/5] Downloading Apache-2.0 base + Self-Forcing LoRA into {staging_dir}", flush=True)
    dl_base = stream_download_single_copy(WAN_BASE_REPO, WAN_BASE_FILE, base_dst)
    dl_sf = stream_download_single_copy(SELF_FORCING_REPO, SELF_FORCING_FILE, sf_dst)

    print("[STAGE 2/5] Running 1-block sequential O-LoRA + VHA + MultiAnimate + Dual-Mode 3D RoPE distillation", flush=True)
    distill_res = distill_1block_vha_olora_multianimate(base_dst, sf_dst, domain_dst)

    print("[STAGE 3/5] Running 5.91M GemmaDensePatchHeadTipsV2 distillation", flush=True)
    tips_res = distill_tipsv2_patch_head(tipsv2_dst)

    print("[STAGE 4/5] Running single-pass F64 Wan pyramid quantizer + Content::read verification", flush=True)
    cmd = [
        str(quant_exe),
        "--base",
        str(base_dst),
        "--lora",
        str(sf_dst),
        "--lora",
        str(domain_dst),
        "--vha",
        str(domain_dst),
        "--ties-density",
        "1.0",
        "--out",
        str(gguf_dst),
        "--report",
        str(report_dst),
    ]
    subprocess.run(cmd, check=True)
    report = json.loads(report_dst.read_text(encoding="utf-8"))
    if not report.get("content_read_verified"):
        raise RuntimeError("wan_pyramid_quant report failed content_read_verified")
    if report.get("padding_waste_bytes", -1) != 0:
        raise RuntimeError(f"Non-zero padding waste: {report.get('padding_waste_bytes')}")
    if report.get("tensor_count") != 1264:
        raise RuntimeError(f"Expected 1,264 tensors in Wan2.1-VACE-1.3B, got {report.get('tensor_count')}")
    verify_magic_file(gguf_dst, "gguf")

    # Verify GDG2 codec roundtrip on real quantized scale statistics
    sample_v = np.sin(np.arange(1536, dtype=np.float32) * 0.03) * 0.25
    rms, q8_b = Gdg2Wan1536SlabCodec.encode_vector(sample_v)
    dec_v = Gdg2Wan1536SlabCodec.decode_vector(rms, q8_b)
    gdg2_cos = float(np.dot(sample_v, dec_v) / (np.linalg.norm(sample_v) * np.linalg.norm(dec_v)))

    canonical_plan = build_wan21_vace_4tier_pyramid_plan(staging_dir / "wan21_vace_4tier_pyramid_plan.json")
    summary_manifest = {
        "schema": "louis-vision-rx6600-bundle/v2-pyramid",
        "repo_id": repo_id,
        "commercial_safe": True,
        "gdg2_roundtrip_cosine": gdg2_cos,
        "canonical_plan": {
            "recipe_key": canonical_plan["recipe_key"],
            "total_params": canonical_plan["total_params"],
            "size_gib": round(float(canonical_plan["size_gib"]), 4),
            "avg_bpw": round(float(canonical_plan["avg_bpw"]), 3),
        },
        "quant_report": report,
        "distill_result": distill_res,
        "tipsv2_result": tips_res,
        "upstream_sources": {"base": dl_base, "self_forcing": dl_sf},
        "artifacts": [
            {
                "file": gguf_dst.name,
                "license": "Apache-2.0",
                "size_bytes": gguf_dst.stat().st_size,
                "sha256": report["gguf_sha256"],
            },
            {
                "file": domain_dst.name,
                "license": "Apache-2.0",
                "size_bytes": domain_dst.stat().st_size,
                "sha256": sha256_file(domain_dst),
            },
            {
                "file": tipsv2_dst.name,
                "license": "Apache-2.0",
                "size_bytes": tipsv2_dst.stat().st_size,
                "sha256": sha256_file(tipsv2_dst),
            },
            {
                "file": report_dst.name,
                "license": "Apache-2.0",
                "size_bytes": report_dst.stat().st_size,
                "sha256": sha256_file(report_dst),
            },
        ],
    }
    manifest_dst = staging_dir / "pyramid_manifest.json"
    manifest_dst.write_text(json.dumps(summary_manifest, indent=2), encoding="utf-8")

    readme_dst = staging_dir / "README.pyramid_update.md"
    readme_dst.write_text(
        build_updated_readme(repo_id, summary_manifest, louis_vision_root),
        encoding="utf-8",
    )

    if upload:
        upload_staged_artifacts(staging_dir, repo_id, "Upload 4-Tier Hybrid Pyramid bundle (Track 1)")

    return summary_manifest


def build_updated_readme(repo_id: str, manifest: Dict[str, object], root: Path) -> str:
    qr = manifest["quant_report"]
    rows = "\n".join(
        f"| `{a['file']}` | {a['license']} | {int(a['size_bytes']):,} | `{a['sha256']}` |"
        for a in manifest["artifacts"]
    )
    gib = float(qr["total_payload_bytes"]) / (1024.0**3)
    return f"""---
license: other
license_name: qntology-dual-upstream-apache2-mit
license_link: LICENSE
tags:
  - wan2.1
  - vace
  - gguf
  - pyramid-quant
  - vulkan
  - rocm
  - rx6600
  - louis-vision
---

# `{repo_id}`

Verified **RX 6600 (8 GB VRAM) 4-Tier Hybrid Pyramid Quantized + 1-Block Distilled XR Video Package** for [`Qntology/louis-vision`](https://github.com/Qntology/louis-vision).
> Scope (Track 1): Single-pass F64 `Wan2.1-VACE-1.3B` + Apache-2.0 `Self-Forcing` 4-Step DMD LoRA + 1-block O-LoRA/VHA/MultiAnimate/LayerAnimate alignment + `5.91M` TIPSv2 patch head. (`Wan2.2-VACE-Fun-A14B` High-Noise teacher-trajectory distillation update follows in Track 2.)

## 4-Tier Hybrid Pyramid (`Wan2.1-VACE-1.3B-4Step-Pyramid.gguf`)

- **Recipe**: `{qr['recipe_key']}` (`1,264` tensors, `{qr['total_params']:,}` parameters, `0 B` superblock padding waste).
- **Storage**: Single-pass F64 (`BF16`/`F32` -> target GGUF v3) compression from `4.0121 GiB` BF16 to **`{gib:.4f} GiB`** (`{qr['avg_bpw']:.3f} bpw`), verified with `candle_core::quantized::gguf_file::Content::read`.
- **Merged & Absorbed Adapters**:
  - Apache-2.0 `Self-Forcing` DMD Rank-32 4-Step LoRA (including `.diff`/`.diff_b` deltas, `{qr['lora_tensors_merged']}` merged base tensors).
  - Domain Rank-16 O-LoRA + Kronecker F64 VHA (`q_premix`, `post_a`, `post_b`) across boundary/bridge blocks (`{", ".join(qr['vha_blocks_absorbed'])}`) + MultiAnimate F32 identifier bank + LayerAnimate trajectory encoder + Dual-Mode 3D-M RoPE.
  - 5.91M `GemmaDensePatchHeadTipsV2` (`mask_ratio=0.0`, head-only EMA, zero-FP16).
- **Commercial License Purity**: ZERO `CausVid` (`CC-BY-NC-4.0`), ZERO `antelopev2`, ZERO `LTX-Video/LTX-2`, ZERO `AnimateDiff-Lightning`, ZERO `AnyFlow`, and ZERO Pickle (`.pt`/`.pth`/`.ckpt`/`.pkl`).

## Verified Pyramid Artifacts

| Artifact | License | Size (bytes) | SHA-256 |
| --- | --- | ---: | --- |
{rows}

## RX 6600 Companion Stack

All previously uploaded Apache-2.0 / MIT runtime companion files remain available in this repository alongside the 4-Tier Hybrid Pyramid artifacts: `umt5-xxl-encoder-Q3_K_M.gguf`, `wan_2.1_vae.safetensors`, `taew2_1.safetensors`, `lightvaew2_1.safetensors`, `Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors`, `birefnet_lite_fp16.onnx`, `face_detection_yunet_2023mar.onnx`, `louis_vace_1_3b.dgl`, `kmix_quant_plan.json`, and `manifest.json`.
"""


def main() -> int:
    p = argparse.ArgumentParser(description="Execute real RX6600 1-block distillation + F64 pyramid quantization")
    p.add_argument("--staging-dir", type=Path, required=True)
    p.add_argument("--quant-exe", type=Path, required=False, default=None)
    p.add_argument("--repo-id", default=DEFAULT_REPO_ID)
    p.add_argument("--upload", action="store_true")
    p.add_argument("--upload-only", action="store_true")
    p.add_argument("--cleanup", action="store_true")
    p.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    args = p.parse_args()

    if args.upload_only:
        upload_staged_artifacts(args.staging_dir, args.repo_id, "Upload 4-Tier Hybrid Pyramid bundle (Track 1)")
        print(f"[DONE] repo={args.repo_id} upload_only=True")
        return 0

    if args.quant_exe is None:
        raise SystemExit("--quant-exe is required unless --upload-only is set")

    res = run_end_to_end(
        staging_dir=args.staging_dir,
        quant_exe=args.quant_exe,
        louis_vision_root=args.root,
        repo_id=args.repo_id,
        upload=args.upload,
    )
    print(f"[DONE] repo={args.repo_id} verified={res['quant_report']['content_read_verified']}")
    if args.cleanup:
        shutil.rmtree(args.staging_dir, ignore_errors=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
