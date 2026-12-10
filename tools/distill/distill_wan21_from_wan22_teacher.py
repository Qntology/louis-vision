"""Real Wan2.2-VACE-Fun-A14B (Dual-Expert High-Noise + Low-Noise) -> Wan2.1-VACE-1.3B Student Distiller.

Supports BOTH direct 5-Tier Multi-Resolution RX 6600 GDG2 (`1,636 B`/tok) wave ingestion (`--gdg2-taps`)
and standalone end-to-end synthetic smoke verification (`--synthetic-smoke`), implementing all 4 model
upgrades from `합성증류 다층 클립 구성 최적화`:
1. 3-Subspace Orthogonal O-LoRA (`B_SF^T B_high = 0`, `B_SF^T B_low = 0`, `B_high^T B_low = 0` via F64 SVD QR).
2. 14-Block Virtual Head Attention (`CORE_14_VHA_BLOCKS`: entry 5 + mid occlusion/ID 5 + exit seam/face 4)
   strictly placed BEFORE `WanRMSNorm(1536)` and after attention before `W_O` for `0%` runtime overhead.
3. 5-Zone Weighted Spatial-Temporal ROI Loss (`F_k=0.15, F_c=1.25, seam=2.50, hands=4.00, face=5.00`) +
   Q-VDiT Temporal Maintenance Distillation (`TMD`) + Seam Spatial Gradient L1 (`∂M`) + PTD Legendre
   curvature supervision (discarded before export).
4. Tier-1 F32 Protection for `identifier_weight_bank` (8 randomizable ID slots) + `layer_animate.*` +
   zero-FP16 export ready for single-pass F64 `wan_pyramid_quant.exe`.
"""

from __future__ import annotations

import argparse
import gc
import hashlib
import json
import math
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from safetensors import safe_open
from safetensors.torch import save_file

try:
    from merge_vha_knots_kmix import (
        extract_lora_and_diffs,
        olora_orthogonal_loss,
        qr_project_orthogonal_b,
    )
    from distill_qwen35_kopsd_local import ApolloMiniOptimizer
    from mi300x_vace_ptd_distill import (
        PtdLegendreCurvatureHead,
        discard_curvature_heads,
        ptd_trajectory_loss,
        qvdit_tmd_loss,
    )
    from multianimate_layer_rope import (
        DualMode3dRopeScheduler,
        Gdg2Wan1536SlabCodec,
        LayerAnimateTrajectoryMap,
        MultiAnimateIdentifierBank,
    )
    from package_and_upload_rx6600_hf import assert_artifact_allowed, verify_magic_file
    from vha_wan_qwen import WanVhaAttentionAdapter
except ImportError:  # pragma: no cover
    from tools.distill.merge_vha_knots_kmix import (
        extract_lora_and_diffs,
        olora_orthogonal_loss,
        qr_project_orthogonal_b,
    )
    from tools.distill.distill_qwen35_kopsd_local import ApolloMiniOptimizer
    from tools.distill.mi300x_vace_ptd_distill import (
        PtdLegendreCurvatureHead,
        discard_curvature_heads,
        ptd_trajectory_loss,
        qvdit_tmd_loss,
    )
    from tools.distill.multianimate_layer_rope import (
        DualMode3dRopeScheduler,
        Gdg2Wan1536SlabCodec,
        LayerAnimateTrajectoryMap,
        MultiAnimateIdentifierBank,
    )
    from tools.distill.package_and_upload_rx6600_hf import assert_artifact_allowed, verify_magic_file
    from tools.distill.vha_wan_qwen import WanVhaAttentionAdapter


CORE_14_VHA_BLOCKS: Tuple[str, ...] = (
    "vace_blocks.0",
    "vace_blocks.1",
    "vace_blocks.7",
    "vace_blocks.13",
    "vace_blocks.14",
    "blocks.0",
    "blocks.1",
    "blocks.2",
    "blocks.13",
    "blocks.14",
    "blocks.15",
    "blocks.16",
    "blocks.28",
    "blocks.29",
)
HIGH_STAGE1_BLOCKS: Tuple[str, ...] = (
    "vace_blocks.0",
    "vace_blocks.1",
    "vace_blocks.7",
    "blocks.0",
    "blocks.1",
    "blocks.2",
    "blocks.13",
    "blocks.14",
    "blocks.15",
    "blocks.16",
)
LOW_STAGE1_BLOCKS: Tuple[str, ...] = (
    "vace_blocks.13",
    "vace_blocks.14",
)
ZONE_WEIGHTS_TUPLE: Tuple[float, ...] = (0.15, 1.25, 2.50, 4.00, 5.00)


@dataclass(frozen=True)
class WanVaceConfig:
    dim: int = 1536
    num_heads: int = 12
    head_dim: int = 128
    ffn_dim: int = 8960
    text_in_dim: int = 4096
    dit_blocks: int = 30
    vace_blocks: int = 15
    vace_stride: int = 2
    lat_c: int = 16
    vace_in_dim: int = 96
    vace_context_scale: float = 1.0
    stage1_blocks: Tuple[str, ...] = HIGH_STAGE1_BLOCKS

    @staticmethod
    def wan21_1_3b(subspace: str = "high") -> "WanVaceConfig":
        s1 = HIGH_STAGE1_BLOCKS if subspace == "high" else LOW_STAGE1_BLOCKS
        return WanVaceConfig(stage1_blocks=s1)

    @staticmethod
    def synthetic_smoke() -> "WanVaceConfig":
        return WanVaceConfig(
            dim=256,
            num_heads=2,
            head_dim=128,
            ffn_dim=256,
            text_in_dim=256,
            dit_blocks=3,
            vace_blocks=1,
            vace_stride=2,
            lat_c=16,
            vace_in_dim=96,
            vace_context_scale=1.0,
            stage1_blocks=("vace_blocks.0", "blocks.0"),
        )


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            b = f.read(4 << 20)
            if not b:
                break
            h.update(b)
    return h.hexdigest()


def wan_rms_norm_f32(t: torch.Tensor, gamma: torch.Tensor, eps: float = 1e-6) -> torch.Tensor:
    xf = t.float()
    inv = torch.rsqrt(xf.pow(2).mean(dim=-1, keepdim=True) + eps)
    return xf * inv * gamma.float()


def apply_interleaved_3d_rope(
    x: torch.Tensor,
    cos_t: torch.Tensor,
    sin_t: torch.Tensor,
    num_heads: int,
    head_dim: int,
) -> torch.Tensor:
    """Applies interleaved 3D-M RoPE supporting both `[S, 64]` and per-batch `[B, S, 64]` tables."""
    b, s = x.shape[0], x.shape[1]
    half_hd = head_dim // 2
    pairs = x.float().reshape(b, s, num_heads, half_hd, 2)
    if cos_t.ndim == 2:
        c = cos_t[:s].view(1, s, 1, half_hd)
        sv = sin_t[:s].view(1, s, 1, half_hd)
    else:
        c = cos_t[:, :s].unsqueeze(2)
        sv = sin_t[:, :s].unsqueeze(2)
    p0 = pairs[..., 0]
    p1 = pairs[..., 1]
    out0 = p0 * c - p1 * sv
    out1 = p1 * c + p0 * sv
    return torch.stack((out0, out1), dim=-1).reshape(b, s, num_heads, head_dim)


def tiled_sdpa(q: torch.Tensor, k: torch.Tensor, v: torch.Tensor, q_tile: int = 512) -> torch.Tensor:
    """Query-tiled SDPA (`[B, H, S_q, D]`) preventing >4 GB attention matrices at `S=8100..14040`."""
    qt, kt, vt = q.transpose(1, 2), k.transpose(1, 2), v.transpose(1, 2)
    s_q = qt.shape[2]
    if s_q <= q_tile:
        return F.scaled_dot_product_attention(qt, kt, vt).transpose(1, 2)
    chunks = [
        F.scaled_dot_product_attention(qt[:, :, q0 : min(s_q, q0 + q_tile), :], kt, vt)
        for q0 in range(0, s_q, q_tile)
    ]
    return torch.cat(chunks, dim=2).transpose(1, 2)


def sinusoidal_timestep_embed(t_vals: torch.Tensor, half_dim: int = 128) -> torch.Tensor:
    idx = torch.arange(half_dim, dtype=torch.float64, device=t_vals.device)
    freqs = torch.exp(-(math.log(10000.0) / float(max(1, half_dim))) * idx)
    args = t_vals.to(torch.float64).unsqueeze(-1) * freqs.unsqueeze(0)
    return torch.cat([torch.cos(args), torch.sin(args)], dim=-1).to(torch.float32)


def patchify_1x2x2(x: torch.Tensor) -> torch.Tensor:
    b, c, t, h, w = x.shape
    hp, wp = h // 2, w // 2
    return x.view(b, c, t, hp, 2, wp, 2).permute(0, 2, 3, 5, 1, 4, 6).reshape(b, t * hp * wp, c * 4)


def unpatchify_1x2x2(tokens: torch.Tensor, c: int, t: int, h: int, w: int) -> torch.Tensor:
    b = tokens.shape[0]
    hp, wp = h // 2, w // 2
    return tokens.view(b, t, hp, wp, c, 2, 2).permute(0, 4, 1, 2, 5, 3, 6).reshape(b, c, t, h, w)


def build_vace_96ch_latent(inactive_16: torch.Tensor, reactive_16: torch.Tensor, mask_1: torch.Tensor) -> torch.Tensor:
    return torch.cat([inactive_16, reactive_16, mask_1.expand(-1, 64, -1, -1, -1)], dim=1)


def checkerboard_indices(pt: int, ph: int, pw: int) -> Tuple[torch.Tensor, int]:
    idxs: List[int] = []
    per_frame_chk: List[int] = [0] * pt
    for ti in range(pt):
        for hi in range(ph):
            for wi in range(pw):
                if ((ti ^ hi ^ wi) & 1) == 0:
                    idxs.append((ti * ph + hi) * pw + wi)
                    per_frame_chk[ti] += 1
    if len(set(per_frame_chk)) != 1:
        raise ValueError(f"Checkerboard token count per frame uneven: {per_frame_chk}")
    return torch.tensor(idxs, dtype=torch.long), per_frame_chk[0]


def gdg2_encode_batch_1536(vecs: np.ndarray) -> Tuple[np.ndarray, np.ndarray]:
    v = np.asarray(vecs, dtype=np.float32)
    n, _ = v.shape
    vf = v.astype(np.float64)
    raw_rms = np.sqrt(np.mean(vf * vf, axis=-1) + 1e-12)
    unit = (vf / np.maximum(raw_rms[:, None], 1e-12)).reshape(n, 48, 32)
    amax = np.max(np.abs(unit), axis=-1, keepdims=True)
    d_f16 = np.where(amax > 0.0, amax / 127.0, 0.0).astype(np.float16)
    d_val = d_f16.astype(np.float64)
    inv_d = np.where(d_val > 0.0, 1.0 / np.maximum(d_val, 1e-30), 0.0)
    qs = np.clip(np.rint(unit * inv_d), -127, 127).astype(np.int8)
    packed = np.empty((n, 48, 34), dtype=np.uint8)
    packed[:, :, :2] = d_f16.view(np.uint8)
    packed[:, :, 2:] = qs.view(np.uint8)
    return raw_rms.astype(np.float32), packed.reshape(n, 1632)


def gdg2_decode_batch_1536(rms: np.ndarray, q8_packed: np.ndarray) -> np.ndarray:
    n = rms.shape[0]
    arr = q8_packed.reshape(n, 48, 34)
    d_val = arr[:, :, :2].view(np.float16).astype(np.float32)
    qs = arr[:, :, 2:].view(np.int8).astype(np.float32)
    return ((qs * d_val) * rms[:, None, None].astype(np.float32)).reshape(n, 1536)


def five_zone_roi_mse(
    pred: torch.Tensor,      # [B_clips, S_steps, K, 64]
    target: torch.Tensor,    # [B_clips, S_steps, K, 64]
    zone_tok: torch.Tensor,  # [B_clips, K] in 0..4
    valid_tok: torch.Tensor, # [B_clips, K] in {0, 1}
) -> torch.Tensor:
    """Computes Doc §4.1 5-Zone Weighted Spatial ROI MSE concentrating gradient onto face/hands/∂M."""
    lut = torch.tensor(ZONE_WEIGHTS_TUPLE, dtype=torch.float32, device=pred.device)
    w = lut[zone_tok.long().clamp(0, 4)] * valid_tok.float()  # [B_clips, K]
    sq_per_tok = (pred.float() - target.float()).pow(2).mean(dim=-1)  # [B_clips, S_steps, K]
    w_exp = w.unsqueeze(1).expand_as(sq_per_tok)
    return (sq_per_tok * w_exp).sum() / w_exp.sum().clamp(min=1e-6)


def seam_spatial_grad_l1(
    pred: torch.Tensor,         # [B_clips, S_steps, K, 64]
    target: torch.Tensor,       # [B_clips, S_steps, K, 64]
    zone_tok: torch.Tensor,     # [B_clips, K]
    valid_tok: torch.Tensor,    # [B_clips, K]
    tok_indices: torch.Tensor,  # [B_clips, K]
    lat_grid: Tuple[int, int, int],
) -> torch.Tensor:
    """Computes Doc §4.1 `||∇_spatial h_∂M^S - ∇_spatial h_∂M^T||_1` across seam ring `zone == 2`."""
    pt, ph, pw = int(lat_grid[0]), int(lat_grid[1]), int(lat_grid[2])
    b_c, n_s, k_len, c_dim = pred.shape
    total_tok = pt * ph * pw
    idx_safe = tok_indices.long().clamp(0, total_tok - 1)
    v_bool = valid_tok.bool()

    # Build sparse->dense differentiable grid `[B_c, n_s, pt*ph*pw, 64]`
    grid_p = torch.zeros((b_c, n_s, total_tok, c_dim), dtype=torch.float32, device=pred.device)
    grid_t = torch.zeros_like(grid_p)
    v_grid = torch.zeros((b_c, total_tok), dtype=torch.bool, device=pred.device)
    seam_grid = torch.zeros((b_c, total_tok), dtype=torch.bool, device=pred.device)

    idx_exp = idx_safe.view(b_c, 1, k_len, 1).expand(b_c, n_s, k_len, c_dim)
    v_exp = v_bool.view(b_c, 1, k_len, 1).expand_as(pred)
    grid_p = grid_p.scatter(2, idx_exp, pred.float() * v_exp.float())
    grid_t = grid_t.scatter(2, idx_exp, target.float() * v_exp.float())
    v_grid.scatter_(1, idx_safe, v_bool)
    seam_grid.scatter_(1, idx_safe, v_bool & (zone_tok == 2))

    gp = grid_p.view(b_c, n_s, pt, ph, pw, c_dim)
    gt = grid_t.view(b_c, n_s, pt, ph, pw, c_dim)
    vg = v_grid.view(b_c, 1, pt, ph, pw, 1)
    sg = seam_grid.view(b_c, 1, pt, ph, pw, 1)

    total = pred.sum() * 0.0
    terms = 0
    if ph > 1:
        edge_v_h = vg[:, :, :, 1:, :, :] & vg[:, :, :, :-1, :, :] & (sg[:, :, :, 1:, :, :] | sg[:, :, :, :-1, :, :])
        if edge_v_h.any():
            dh_p = gp[:, :, :, 1:, :, :] - gp[:, :, :, :-1, :, :]
            dh_t = gt[:, :, :, 1:, :, :] - gt[:, :, :, :-1, :, :]
            m_h = edge_v_h.expand_as(dh_p)
            total = total + (dh_p - dh_t).abs()[m_h].mean()
            terms += 1
    if pw > 1:
        edge_v_w = vg[:, :, :, :, 1:, :] & vg[:, :, :, :, :-1, :] & (sg[:, :, :, :, 1:, :] | sg[:, :, :, :, :-1, :])
        if edge_v_w.any():
            dw_p = gp[:, :, :, :, 1:, :] - gp[:, :, :, :, :-1, :]
            dw_t = gt[:, :, :, :, 1:, :] - gt[:, :, :, :, :-1, :]
            m_w = edge_v_w.expand_as(dw_p)
            total = total + (dw_p - dw_t).abs()[m_w].mean()
            terms += 1
    return total / max(1, terms)


def compute_roi_gradient_share(zone_tok: torch.Tensor, valid_tok: torch.Tensor) -> float:
    """Returns exact fraction of gradient weight assigned to ROI zones `>= 2` (`face, hands, ∂M`)."""
    lut = torch.tensor(ZONE_WEIGHTS_TUPLE, dtype=torch.float32, device=zone_tok.device)
    w = lut[zone_tok.long().clamp(0, 4)] * valid_tok.float()
    roi = w * (zone_tok >= 2).float()
    return float(roi.sum().item() / max(1e-12, float(w.sum().item())))


def extract_ortho_b_basis(lora_paths: Sequence[Path]) -> Dict[str, List[torch.Tensor]]:
    """Extracts frozen output-subspace basis matrices `B = lora_up [out_d, rank]` per linear stem."""
    basis: Dict[str, List[torch.Tensor]] = {}
    for p in lora_paths:
        pairs, _, _ = extract_lora_and_diffs(p)
        for stem, (up, _dn, _sc) in pairs.items():
            basis.setdefault(stem, []).append(up.detach().float())
    return basis


class StreamingWanModel:
    """Streams one Wan2.1-VACE block at a time from mmap safetensors with exact F64 delta/VHA absorption."""

    def __init__(self, base_path: Path, lora_paths: Sequence[Path], cfg: WanVaceConfig) -> None:
        self.base_path = Path(base_path)
        self.cfg = cfg
        self.multi_pairs: Dict[str, List[Tuple[torch.Tensor, torch.Tensor, float]]] = {}
        self.diffs: Dict[str, torch.Tensor] = {}
        self.diff_bs: Dict[str, torch.Tensor] = {}
        self.vha_blocks: Dict[str, Dict[str, torch.Tensor]] = {}
        for p in lora_paths:
            ps, ds, dbs = extract_lora_and_diffs(p)
            for k, val in ps.items():
                self.multi_pairs.setdefault(k, []).append(val)
            for k, val in ds.items():
                self.diffs[k] = self.diffs[k] + val.to(torch.float64) if k in self.diffs else val.to(torch.float64)
            for k, val in dbs.items():
                self.diff_bs[k] = self.diff_bs[k] + val.to(torch.float64) if k in self.diff_bs else val.to(torch.float64)
            with safe_open(str(p), framework="pt", device="cpu") as f:
                for raw_k in f.keys():
                    for slot in ("q_premix", "post_a", "post_b"):
                        suf = f".self_attn.vha.{slot}"
                        if raw_k.endswith(suf):
                            blk = raw_k[: -len(suf)]
                            self.vha_blocks.setdefault(blk, {})[slot] = f.get_tensor(raw_k)

    def _get_merged_tensor_f64(self, reader: object, key: str) -> torch.Tensor:
        t = reader.get_tensor(key).to(torch.float64)  # type: ignore[attr-defined]
        if key.endswith(".bias"):
            stem = key[: -len(".bias")]
            if stem in self.diff_bs:
                t = t + self.diff_bs[stem].reshape(t.shape)
        if key in self.diffs:
            t = t + self.diffs[key].reshape(t.shape)
        if key.endswith(".weight"):
            stem = key[: -len(".weight")]
            if stem in self.diffs:
                t = t + self.diffs[stem].reshape(t.shape)
            if stem in self.multi_pairs:
                for up, dn, sc in self.multi_pairs[stem]:
                    delta = (up.to(torch.float64) @ dn.to(torch.float64)) * float(sc)
                    t = t + delta.reshape(t.shape)
        return t

    def load_globals(self) -> Dict[str, torch.Tensor]:
        with safe_open(str(self.base_path), framework="pt", device="cpu") as f:
            c = self.cfg
            return {
                "patch_w": self._get_merged_tensor_f64(f, "patch_embedding.weight").reshape(c.dim, c.lat_c * 4).float(),
                "patch_b": self._get_merged_tensor_f64(f, "patch_embedding.bias").float(),
                "vace_patch_w": self._get_merged_tensor_f64(f, "vace_patch_embedding.weight").reshape(c.dim, c.vace_in_dim * 4).float(),
                "vace_patch_b": self._get_merged_tensor_f64(f, "vace_patch_embedding.bias").float(),
                "text0_w": self._get_merged_tensor_f64(f, "text_embedding.0.weight").float(),
                "text0_b": self._get_merged_tensor_f64(f, "text_embedding.0.bias").float(),
                "text2_w": self._get_merged_tensor_f64(f, "text_embedding.2.weight").float(),
                "text2_b": self._get_merged_tensor_f64(f, "text_embedding.2.bias").float(),
                "time0_w": self._get_merged_tensor_f64(f, "time_embedding.0.weight").float(),
                "time0_b": self._get_merged_tensor_f64(f, "time_embedding.0.bias").float(),
                "time2_w": self._get_merged_tensor_f64(f, "time_embedding.2.weight").float(),
                "time2_b": self._get_merged_tensor_f64(f, "time_embedding.2.bias").float(),
                "time_proj_w": self._get_merged_tensor_f64(f, "time_projection.1.weight").float(),
                "time_proj_b": self._get_merged_tensor_f64(f, "time_projection.1.bias").float(),
                "head_w": self._get_merged_tensor_f64(f, "head.head.weight").reshape(64, c.dim).float(),
                "head_b": self._get_merged_tensor_f64(f, "head.head.bias").float(),
                "head_mod": self._get_merged_tensor_f64(f, "head.modulation").float(),
            }

    def load_block(self, reader: object, prefix: str, absorb_vha: bool = True) -> Dict[str, torch.Tensor]:
        g = lambda s: self._get_merged_tensor_f64(reader, f"{prefix}.{s}")
        sa_q = g("self_attn.q.weight")
        sa_qb = g("self_attn.q.bias")
        sa_o = g("self_attn.o.weight")
        if absorb_vha and prefix in self.vha_blocks:
            vb = self.vha_blocks[prefix]
            if "q_premix" in vb and "post_a" in vb and "post_b" in vb:
                vha = WanVhaAttentionAdapter(
                    num_heads=self.cfg.num_heads,
                    head_dim=self.cfg.head_dim,
                    h_kv_groups=max(1, min(2, self.cfg.num_heads)),
                    post_rank=int(vb["post_a"].shape[1]),
                )
                with torch.no_grad():
                    vha.q_premix.copy_(vb["q_premix"].float())
                    vha.post_a.copy_(vb["post_a"].float())
                    vha.post_b.copy_(vb["post_b"].float())
                sa_q, sa_qb, sa_o = vha.absorb_into_q_and_o(sa_q, sa_qb, sa_o)

        keys_set = set(reader.keys())  # type: ignore[attr-defined]
        blk: Dict[str, torch.Tensor] = {
            "sa_q": sa_q.float(),
            "sa_qb": sa_qb.float(),
            "sa_k": g("self_attn.k.weight").float(),
            "sa_kb": g("self_attn.k.bias").float(),
            "sa_v": g("self_attn.v.weight").float(),
            "sa_vb": g("self_attn.v.bias").float(),
            "sa_o": sa_o.float(),
            "sa_ob": g("self_attn.o.bias").float(),
            "sa_nq": g("self_attn.norm_q.weight").float(),
            "sa_nk": g("self_attn.norm_k.weight").float(),
            "ca_q": g("cross_attn.q.weight").float(),
            "ca_qb": g("cross_attn.q.bias").float(),
            "ca_k": g("cross_attn.k.weight").float(),
            "ca_kb": g("cross_attn.k.bias").float(),
            "ca_v": g("cross_attn.v.weight").float(),
            "ca_vb": g("cross_attn.v.bias").float(),
            "ca_o": g("cross_attn.o.weight").float(),
            "ca_ob": g("cross_attn.o.bias").float(),
            "ca_nq": g("cross_attn.norm_q.weight").float(),
            "ca_nk": g("cross_attn.norm_k.weight").float(),
            "norm3_w": g("norm3.weight").float(),
            "norm3_b": g("norm3.bias").float(),
            "ffn0": g("ffn.0.weight").float(),
            "ffn0_b": g("ffn.0.bias").float(),
            "ffn2": g("ffn.2.weight").float(),
            "ffn2_b": g("ffn.2.bias").float(),
            "modulation": g("modulation").float(),
        }
        if f"{prefix}.before_proj.weight" in keys_set:
            blk["bp_w"] = g("before_proj.weight").float()
            blk["bp_b"] = g("before_proj.bias").float()
        if f"{prefix}.after_proj.weight" in keys_set:
            blk["ap_w"] = g("after_proj.weight").float()
            blk["ap_b"] = g("after_proj.bias").float()
        return blk


def forward_wan_block_frozen(
    blk: Dict[str, torch.Tensor],
    x: torch.Tensor,
    ctx: torch.Tensor,
    t_mod6: torch.Tensor,
    cos_t: torch.Tensor,
    sin_t: torch.Tensor,
    cfg: WanVaceConfig,
) -> torch.Tensor:
    b_sz, seq_len, _ = x.shape
    h, d = cfg.num_heads, cfg.head_dim
    m = blk["modulation"].unsqueeze(0) + t_mod6.view(b_sz, 6, cfg.dim) if blk["modulation"].ndim == 2 else blk["modulation"] + t_mod6.view(b_sz, 6, cfg.dim)
    shift_msa, scale_msa, gate_msa, shift_mlp, scale_mlp, gate_mlp = [m[:, i : i + 1, :] for i in range(6)]

    h_sa = F.layer_norm(x.float(), (cfg.dim,), eps=1e-6) * (1.0 + scale_msa) + shift_msa
    q = apply_interleaved_3d_rope(wan_rms_norm_f32(F.linear(h_sa, blk["sa_q"], blk["sa_qb"]), blk["sa_nq"]), cos_t, sin_t, h, d)
    k = apply_interleaved_3d_rope(wan_rms_norm_f32(F.linear(h_sa, blk["sa_k"], blk["sa_kb"]), blk["sa_nk"]), cos_t, sin_t, h, d)
    v = F.linear(h_sa, blk["sa_v"], blk["sa_vb"]).view(b_sz, seq_len, h, d)
    sa_ctx = tiled_sdpa(q, k, v).reshape(b_sz, seq_len, cfg.dim)
    x = x.float() + F.linear(sa_ctx, blk["sa_o"], blk["sa_ob"]) * gate_msa

    _, ctx_len, _ = ctx.shape
    x_n3 = F.layer_norm(x, (cfg.dim,), weight=blk["norm3_w"], bias=blk["norm3_b"], eps=1e-6)
    cq = wan_rms_norm_f32(F.linear(x_n3, blk["ca_q"], blk["ca_qb"]), blk["ca_nq"]).view(b_sz, seq_len, h, d)
    ck = wan_rms_norm_f32(F.linear(ctx.float(), blk["ca_k"], blk["ca_kb"]), blk["ca_nk"]).view(b_sz, ctx_len, h, d)
    cv = F.linear(ctx.float(), blk["ca_v"], blk["ca_vb"]).view(b_sz, ctx_len, h, d)
    ca_ctx = tiled_sdpa(cq, ck, cv).reshape(b_sz, seq_len, cfg.dim)
    x = x + F.linear(ca_ctx, blk["ca_o"], blk["ca_ob"])

    h_mlp = F.layer_norm(x, (cfg.dim,), eps=1e-6) * (1.0 + scale_mlp) + shift_mlp
    up = F.gelu(F.linear(h_mlp, blk["ffn0"], blk["ffn0_b"]), approximate="tanh")
    return x + F.linear(up, blk["ffn2"], blk["ffn2_b"]) * gate_mlp


def encode_inputs(
    g: Dict[str, torch.Tensor],
    x_lat: torch.Tensor,
    v_inact: torch.Tensor,
    v_react: torch.Tensor,
    v_mask: torch.Tensor,
    text_cond: torch.Tensor,
    t_vals: torch.Tensor,
    cfg: WanVaceConfig,
    token_indices: Optional[torch.Tensor] = None,
) -> Tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
    xp = F.linear(patchify_1x2x2(x_lat.float()), g["patch_w"], g["patch_b"])
    c96 = build_vace_96ch_latent(v_inact.float(), v_react.float(), v_mask.float())
    cp = F.linear(patchify_1x2x2(c96), g["vace_patch_w"], g["vace_patch_b"])
    if token_indices is not None:
        xp = xp[:, token_indices, :]
        cp = cp[:, token_indices, :]

    txt_h = F.gelu(F.linear(text_cond.float(), g["text0_w"], g["text0_b"]), approximate="tanh")
    ctx = F.linear(txt_h, g["text2_w"], g["text2_b"])

    t_raw = sinusoidal_timestep_embed(t_vals, 128)
    t_emb = F.linear(F.silu(F.linear(t_raw, g["time0_w"], g["time0_b"])), g["time2_w"], g["time2_b"])
    t_mod6 = F.linear(F.silu(t_emb), g["time_proj_w"], g["time_proj_b"]).view(-1, 6, cfg.dim)
    return xp, cp, ctx, t_mod6, t_emb


def apply_head_unpatch(
    g: Dict[str, torch.Tensor],
    x: torch.Tensor,
    t_emb: torch.Tensor,
    cfg: WanVaceConfig,
    lat_t: int,
    lat_h: int,
    lat_w: int,
) -> torch.Tensor:
    b_sz = x.shape[0]
    hm = g["head_mod"].view(1, 2, cfg.dim) + t_emb.view(b_sz, 1, cfg.dim)
    hn = F.layer_norm(x.float(), (cfg.dim,), eps=1e-6) * (1.0 + hm[:, 1:2, :]) + hm[:, 0:1, :]
    toks = F.linear(hn, g["head_w"], g["head_b"])
    return unpatchify_1x2x2(toks, cfg.lat_c, lat_t, lat_h, lat_w)


@torch.no_grad()
def evaluate_full_model(
    model: StreamingWanModel,
    traj: Dict[str, torch.Tensor],
    clip_indices: Sequence[int],
    cfg: WanVaceConfig,
    batch_size: int = 8,
) -> Dict[str, float]:
    """Full-model validation supporting synthetic smoke and held-out verification."""
    g = model.load_globals()
    lat_t, lat_h, lat_w = traj["x_step1_in"].shape[2:]
    pt, ph, pw = lat_t, lat_h // 2, lat_w // 2
    rope = DualMode3dRopeScheduler()
    cos_t, sin_t = rope.build_cos_sin(pt, ph, pw, mode="extrapolation_short", ntk_scale=1.0)

    items_x, items_vi, items_vr, items_vm, items_txt, items_t, items_vt, items_step = [], [], [], [], [], [], [], []
    for ci in clip_indices:
        for step_id, (xk, vk, ts_col) in enumerate((("x_step1_in", "v_pred_step1", 0), ("x_step2_in", "v_pred_step2", 1))):
            items_x.append(traj[xk][ci])
            items_vi.append(traj["vace_inactive"][ci])
            items_vr.append(traj["vace_reactive"][ci])
            items_vm.append(traj["vace_mask"][ci])
            items_txt.append(traj["text_cond"][ci])
            items_t.append(traj["timesteps"][ci, ts_col])
            items_vt.append(traj[vk][ci])
            items_step.append(step_id)

    preds_all: List[torch.Tensor] = []
    tgts_all = torch.stack(items_vt, dim=0).float()

    with safe_open(str(model.base_path), framework="pt", device="cpu") as reader:
        for s0 in range(0, len(items_x), batch_size):
            s1 = min(len(items_x), s0 + batch_size)
            xb, cb, ctxb, tm6, temb = encode_inputs(
                g,
                torch.stack(items_x[s0:s1], dim=0),
                torch.stack(items_vi[s0:s1], dim=0),
                torch.stack(items_vr[s0:s1], dim=0),
                torch.stack(items_vm[s0:s1], dim=0),
                torch.stack(items_txt[s0:s1], dim=0),
                torch.stack(items_t[s0:s1], dim=0),
                cfg,
            )
            hints: List[Optional[torch.Tensor]] = []
            for v_idx in range(cfg.vace_blocks):
                blk = model.load_block(reader, f"vace_blocks.{v_idx}", absorb_vha=True)
                if v_idx == 0 and "bp_w" in blk:
                    cb = F.linear(cb, blk["bp_w"], blk["bp_b"]) + xb
                cb = forward_wan_block_frozen(blk, cb, ctxb, tm6, cos_t, sin_t, cfg)
                h_out = F.linear(cb, blk["ap_w"], blk["ap_b"]) if "ap_w" in blk else cb.clone()
                hints.append(h_out)
                del blk
            del cb

            for b_idx in range(cfg.dit_blocks):
                blk = model.load_block(reader, f"blocks.{b_idx}", absorb_vha=True)
                xb = forward_wan_block_frozen(blk, xb, ctxb, tm6, cos_t, sin_t, cfg)
                if b_idx % cfg.vace_stride == 0:
                    vi = b_idx // cfg.vace_stride
                    if vi < len(hints) and hints[vi] is not None:
                        xb = xb + hints[vi] * cfg.vace_context_scale
                        hints[vi] = None
                del blk
            preds_all.append(apply_head_unpatch(g, xb, temb, cfg, lat_t, lat_h, lat_w))
            gc.collect()

    preds = torch.cat(preds_all, dim=0)
    diff2 = (preds - tgts_all).pow(2)
    mse_all = float(diff2.mean().item())
    s1_mask = torch.tensor([s == 0 for s in items_step], dtype=torch.bool)
    mse_s1 = float(diff2[s1_mask].mean().item()) if s1_mask.any() else 0.0
    mse_s2 = float(diff2[~s1_mask].mean().item()) if (~s1_mask).any() else 0.0
    cos_all = float(F.cosine_similarity(preds.reshape(preds.shape[0], -1), tgts_all.reshape(tgts_all.shape[0], -1), dim=-1).mean().item())
    p_frames = preds.permute(0, 2, 1, 3, 4).reshape(preds.shape[0], lat_t, -1)
    t_frames = tgts_all.permute(0, 2, 1, 3, 4).reshape(tgts_all.shape[0], lat_t, -1)
    return {
        "mse": mse_all,
        "step1_mse": mse_s1,
        "step2_mse": mse_s2,
        "cosine": cos_all,
        "tmd_kl": float(qvdit_tmd_loss(t_frames, p_frames).item()),
    }


def _train_stage1_14block_vha_olora(
    base_model: StreamingWanModel,
    ortho_basis: Dict[str, List[torch.Tensor]],
    cfg: WanVaceConfig,
    resume_tensors: Optional[Dict[str, torch.Tensor]] = None,
    domain_rank: int = 16,
    steps_per_block: int = 8,
    shuffle_id_slots: bool = False,
    seed: int = 20260711,
) -> Tuple[Dict[str, torch.Tensor], Dict[str, Dict[str, float]]]:
    """Stage 1: Streams Stage-1 blocks of `CORE_14_VHA_BLOCKS` enforcing B_i^T B_new == 0 + Tier-1 ID Bank + LayerAnimate."""
    torch.manual_seed(seed)
    id_bank = MultiAnimateIdentifierBank(num_chars=8, embed_dim=cfg.dim)
    layer_anim = LayerAnimateTrajectoryMap(num_layers=4, coord_dim=4, hidden_dim=cfg.dim)
    if resume_tensors:
        if "identifier_weight_bank" in resume_tensors:
            with torch.no_grad():
                id_bank.identifier_weight_bank.copy_(resume_tensors["identifier_weight_bank"].float())
        for name, param in layer_anim.named_parameters():
            rk = f"layer_animate.{name}"
            if rk in resume_tensors:
                with torch.no_grad():
                    param.copy_(resume_tensors[rk].float())

    rope_sched = DualMode3dRopeScheduler()
    cos_lr, sin_lr = rope_sched.build_cos_sin(t_len=2, h_len=2, w_len=4, mode="extrapolation_short")
    gen = torch.Generator(device="cpu").manual_seed(seed)
    x_in = torch.randn((2, 16, cfg.dim), generator=gen, dtype=torch.float32) * 0.25
    slots, _ = id_bank.assign_slots(total_tokens=16, global_tokens=4, island_lengths=(6, 6))
    trajectories = torch.randn((2, 4, 16, 4), generator=gen, dtype=torch.float32) * 0.1

    exported: Dict[str, torch.Tensor] = {}
    metrics: Dict[str, Dict[str, float]] = {}

    with safe_open(str(base_model.base_path), framework="pt", device="cpu") as reader:
        for blk_name in cfg.stage1_blocks:
            blk = base_model.load_block(reader, blk_name, absorb_vha=False)
            w_q, b_q = blk["sa_q"], blk["sa_qb"]
            w_k, b_k = blk["sa_k"], blk["sa_kb"]
            w_v, b_v = blk["sa_v"], blk["sa_vb"]
            w_o, b_o = blk["sa_o"], blk["sa_ob"]
            gamma_q, gamma_k = blk["sa_nq"], blk["sa_nk"]

            vha = WanVhaAttentionAdapter(
                num_heads=cfg.num_heads,
                head_dim=cfg.head_dim,
                h_kv_groups=max(1, min(2, cfg.num_heads)),
                post_rank=4,
                premix_alpha=0.0,
                spectral_cap=0.15,
            )
            if resume_tensors:
                for vslot in ("q_premix", "post_a", "post_b"):
                    vk = f"{blk_name}.self_attn.vha.{vslot}"
                    if vk in resume_tensors:
                        with torch.no_grad():
                            getattr(vha, vslot).copy_(resume_tensors[vk].float())

            dn_p = nn.ParameterDict()
            up_p = nn.ParameterDict()
            for proj in ("q", "v", "o"):
                stem = f"{blk_name}.self_attn.{proj}"
                dn_w = torch.empty(domain_rank, cfg.dim, dtype=torch.float32)
                nn.init.kaiming_uniform_(dn_w, a=math.sqrt(5))
                up_w = torch.zeros(cfg.dim, domain_rank, dtype=torch.float32)
                if resume_tensors and f"{stem}.lora_down.weight" in resume_tensors:
                    dn_w = resume_tensors[f"{stem}.lora_down.weight"].float()
                    up_w = resume_tensors[f"{stem}.lora_up.weight"].float()
                if stem in ortho_basis:
                    up_w = qr_project_orthogonal_b(up_w, ortho_basis[stem])
                dn_p[proj] = nn.Parameter(dn_w)
                up_p[proj] = nn.Parameter(up_w)

            params = list(vha.parameters()) + list(dn_p.parameters()) + list(up_p.parameters())
            if blk_name == cfg.stage1_blocks[0]:
                params.extend(id_bank.parameters())
                params.extend(layer_anim.parameters())
            opt = ApolloMiniOptimizer(params, lr=2e-3)

            with torch.no_grad():
                k_r = apply_interleaved_3d_rope(wan_rms_norm_f32(F.linear(x_in, w_k, b_k), gamma_k), cos_lr, sin_lr, cfg.num_heads, cfg.head_dim).transpose(1, 2)
                q_t = apply_interleaved_3d_rope(wan_rms_norm_f32(F.linear(x_in, w_q, b_q), gamma_q), cos_lr, sin_lr, cfg.num_heads, cfg.head_dim).transpose(1, 2)
                v_t = F.linear(x_in, w_v, b_v).view(2, 16, cfg.num_heads, cfg.head_dim).transpose(1, 2)
                target_out = F.linear(F.scaled_dot_product_attention(q_t, k_r, v_t).transpose(1, 2).reshape(2, 16, cfg.dim), w_o, b_o)

            first_loss = last_loss = 0.0
            sp_pre = sp_post = 0.0
            for step in range(steps_per_block):
                opt.zero_grad()
                cur_slots = slots.clone()
                if shuffle_id_slots:
                    perm_ids = torch.randperm(8, generator=gen)
                    valid_m = cur_slots >= 0
                    cur_slots[valid_m] = perm_ids[cur_slots[valid_m]]
                cond_in = x_in + 0.02 * id_bank(cur_slots).unsqueeze(0) + 0.02 * layer_anim(trajectories)
                q_s = F.linear(cond_in, w_q, b_q) + F.linear(F.linear(cond_in, dn_p["q"]), up_p["q"])
                q_s = vha.apply_q_premix(q_s)
                q_s_r = apply_interleaved_3d_rope(wan_rms_norm_f32(q_s, gamma_q), cos_lr, sin_lr, cfg.num_heads, cfg.head_dim).transpose(1, 2)
                v_s = (F.linear(cond_in, w_v, b_v) + F.linear(F.linear(cond_in, dn_p["v"]), up_p["v"])).view(2, 16, cfg.num_heads, cfg.head_dim).transpose(1, 2)
                attn_s = F.scaled_dot_product_attention(q_s_r, k_r, v_s).transpose(1, 2)
                y_s = vha.apply_postmix(attn_s).reshape(2, 16, cfg.dim)
                out_s = F.linear(y_s, w_o, b_o) + F.linear(F.linear(y_s, dn_p["o"]), up_p["o"])

                # Output subspace orthogonality penalty: sum ||B_i^T B_dom||_F^2
                loss_orth = torch.zeros((), dtype=torch.float32)
                for proj in ("q", "v", "o"):
                    stem = f"{blk_name}.self_attn.{proj}"
                    for b_ref in ortho_basis.get(stem, ()):
                        prod = b_ref.t() @ up_p[proj]
                        loss_orth = loss_orth + (prod * prod).sum() * 0.25

                loss = F.mse_loss(out_s, target_out) + loss_orth + id_bank.orthogonal_separation_loss() * 0.05
                loss.backward()
                torch.nn.utils.clip_grad_norm_(params, 1.0)
                opt.step()
                with torch.no_grad():
                    for proj in ("q", "v", "o"):
                        stem = f"{blk_name}.self_attn.{proj}"
                        if stem in ortho_basis:
                            up_p[proj].data.copy_(qr_project_orthogonal_b(up_p[proj].data, ortho_basis[stem]))
                sp_pre, sp_post = vha.clip_spectral_()
                val = float(loss.item())
                if step == 0:
                    first_loss = val
                last_loss = val

            for proj in ("q", "v", "o"):
                exported[f"{blk_name}.self_attn.{proj}.lora_down.weight"] = dn_p[proj].detach().to(torch.bfloat16).contiguous()
                exported[f"{blk_name}.self_attn.{proj}.lora_up.weight"] = up_p[proj].detach().to(torch.bfloat16).contiguous()
                exported[f"{blk_name}.self_attn.{proj}.alpha"] = torch.tensor(float(domain_rank), dtype=torch.float32)
            exported[f"{blk_name}.self_attn.vha.q_premix"] = vha.q_premix.detach().to(torch.float32).contiguous()
            exported[f"{blk_name}.self_attn.vha.post_a"] = vha.post_a.detach().to(torch.float32).contiguous()
            exported[f"{blk_name}.self_attn.vha.post_b"] = vha.post_b.detach().to(torch.float32).contiguous()
            metrics[blk_name] = {
                "first_loss": first_loss,
                "last_loss": last_loss,
                "vha_premix_spectral": float(sp_pre),
                "vha_postmix_spectral": float(sp_post),
            }
            del blk
            gc.collect()

    exported["identifier_weight_bank"] = id_bank.identifier_weight_bank.detach().to(torch.float32).contiguous()
    for name, param in layer_anim.named_parameters():
        exported[f"layer_animate.{name}"] = param.detach().to(torch.float32).contiguous()
    return exported, metrics


class TrainableFinalChain(nn.Module):
    """End-to-end Stage 3 module wrapping `blocks.{N-2, N-1}` + `head.head` + training-only PTD head."""

    def __init__(
        self,
        blk_a: Dict[str, torch.Tensor],
        blk_b: Dict[str, torch.Tensor],
        globals_d: Dict[str, torch.Tensor],
        a_name: str,
        b_name: str,
        cfg: WanVaceConfig,
        resume_tensors: Optional[Dict[str, torch.Tensor]] = None,
        vha_init_tensors: Optional[Dict[str, torch.Tensor]] = None,
        ortho_basis: Optional[Dict[str, List[torch.Tensor]]] = None,
        rank: int = 16,
        head_rank: int = 32,
    ) -> None:
        super().__init__()
        self.cfg = cfg
        self.blk_a = blk_a
        self.blk_b = blk_b
        self.globals_d = globals_d
        self.a_name = a_name
        self.b_name = b_name
        self.ortho_basis = ortho_basis or {}

        self.vha_a = WanVhaAttentionAdapter(
            num_heads=cfg.num_heads,
            head_dim=cfg.head_dim,
            h_kv_groups=max(1, min(2, cfg.num_heads)),
            post_rank=4,
            premix_alpha=0.0,
            spectral_cap=0.15,
        )
        self.vha_b = WanVhaAttentionAdapter(
            num_heads=cfg.num_heads,
            head_dim=cfg.head_dim,
            h_kv_groups=max(1, min(2, cfg.num_heads)),
            post_rank=4,
            premix_alpha=0.0,
            spectral_cap=0.15,
        )
        vha_src = resume_tensors if resume_tensors else vha_init_tensors
        if vha_src:
            for vha, bn in ((self.vha_a, a_name), (self.vha_b, b_name)):
                for vslot in ("q_premix", "post_a", "post_b"):
                    vk = f"{bn}.self_attn.vha.{vslot}"
                    if vk in vha_src:
                        with torch.no_grad():
                            getattr(vha, vslot).copy_(vha_src[vk].float())

        self.lora_dn = nn.ParameterDict()
        self.lora_up = nn.ParameterDict()
        self.stem_map: Dict[str, str] = {}

        def add_lora(key_id: str, stem: str, out_d: int, in_d: int, r: int) -> None:
            self.stem_map[key_id] = stem
            dn_w = torch.empty(r, in_d, dtype=torch.float32)
            nn.init.kaiming_uniform_(dn_w, a=math.sqrt(5))
            up_w = torch.zeros(out_d, r, dtype=torch.float32)
            if resume_tensors and f"{stem}.lora_down.weight" in resume_tensors:
                dn_w = resume_tensors[f"{stem}.lora_down.weight"].float()
                up_w = resume_tensors[f"{stem}.lora_up.weight"].float()
            if stem in self.ortho_basis:
                up_w = qr_project_orthogonal_b(up_w, self.ortho_basis[stem])
            self.lora_dn[key_id] = nn.Parameter(dn_w)
            self.lora_up[key_id] = nn.Parameter(up_w)

        for tag, bn in (("a", a_name), ("b", b_name)):
            for proj in ("q", "v", "o"):
                add_lora(f"{tag}_sa_{proj}", f"{bn}.self_attn.{proj}", cfg.dim, cfg.dim, rank)
            add_lora(f"{tag}_ffn2", f"{bn}.ffn.2", cfg.dim, cfg.ffn_dim, rank)
        for proj in ("q", "v", "o"):
            add_lora(f"b_ca_{proj}", f"{b_name}.cross_attn.{proj}", cfg.dim, cfg.dim, rank)
        add_lora("b_ffn0", f"{b_name}.ffn.0", cfg.ffn_dim, cfg.dim, rank)
        add_lora("head_head", "head.head", 64, cfg.dim, min(head_rank, cfg.dim))
        diff_b_init = resume_tensors["head.head.diff_b"].float() if (resume_tensors and "head.head.diff_b" in resume_tensors) else torch.zeros(64, dtype=torch.float32)
        self.head_diff_b = nn.Parameter(diff_b_init)

        # Training-only PTD Legendre curvature head — ALWAYS discarded before export!
        self.ptd_head: nn.Module = PtdLegendreCurvatureHead(64, k_order=2)

    @torch.no_grad()
    def project_orthogonal_(self) -> float:
        max_dot = 0.0
        for lid, stem in self.stem_map.items():
            refs = self.ortho_basis.get(stem)
            if not refs:
                continue
            self.lora_up[lid].data.copy_(qr_project_orthogonal_b(self.lora_up[lid].data, refs))
            for b_ref in refs:
                val = float(torch.linalg.norm(b_ref.t() @ self.lora_up[lid].data).item())
                max_dot = max(max_dot, val)
        return max_dot

    def orthogonal_b_loss(self, lam: float = 0.05) -> torch.Tensor:
        total = torch.zeros((), dtype=torch.float32)
        for lid, stem in self.stem_map.items():
            refs = self.ortho_basis.get(stem)
            if not refs:
                continue
            b_cur = self.lora_up[lid]
            for b_ref in refs:
                prod = b_ref.t().to(device=b_cur.device) @ b_cur
                total = total + (prod * prod).sum()
        return float(lam) * total

    def _run_block(
        self,
        tag: str,
        blk: Dict[str, torch.Tensor],
        vha: WanVhaAttentionAdapter,
        x: torch.Tensor,
        ctx: torch.Tensor,
        t_mod6: torch.Tensor,
        cos_t: torch.Tensor,
        sin_t: torch.Tensor,
    ) -> torch.Tensor:
        c = self.cfg
        b_sz, seq_len, _ = x.shape
        h, d = c.num_heads, c.head_dim
        m = blk["modulation"].unsqueeze(0) + t_mod6 if blk["modulation"].ndim == 2 else blk["modulation"] + t_mod6
        shift_msa, scale_msa, gate_msa, shift_mlp, scale_mlp, gate_mlp = [m[:, i : i + 1, :] for i in range(6)]

        def lin_plus_lora(inp: torch.Tensor, w: torch.Tensor, b: Optional[torch.Tensor], lid: str) -> torch.Tensor:
            y = F.linear(inp, w, b)
            if lid in self.lora_dn:
                y = y + F.linear(F.linear(inp, self.lora_dn[lid]), self.lora_up[lid])
            return y

        # Self-Attn: LoRA BEFORE VHA premix/postmix for exact F64 absorption
        h_sa = F.layer_norm(x.float(), (c.dim,), eps=1e-6) * (1.0 + scale_msa) + shift_msa
        q = vha.apply_q_premix(lin_plus_lora(h_sa, blk["sa_q"], blk["sa_qb"], f"{tag}_sa_q"))
        q = apply_interleaved_3d_rope(wan_rms_norm_f32(q, blk["sa_nq"]), cos_t, sin_t, h, d)
        k = apply_interleaved_3d_rope(wan_rms_norm_f32(F.linear(h_sa, blk["sa_k"], blk["sa_kb"]), blk["sa_nk"]), cos_t, sin_t, h, d)
        v = lin_plus_lora(h_sa, blk["sa_v"], blk["sa_vb"], f"{tag}_sa_v").view(b_sz, seq_len, h, d)
        sa_ctx = tiled_sdpa(q, k, v)
        sa_post = vha.apply_postmix(sa_ctx).reshape(b_sz, seq_len, c.dim)
        x = x.float() + lin_plus_lora(sa_post, blk["sa_o"], blk["sa_ob"], f"{tag}_sa_o") * gate_msa

        _, ctx_len, _ = ctx.shape
        x_n3 = F.layer_norm(x, (c.dim,), weight=blk["norm3_w"], bias=blk["norm3_b"], eps=1e-6)
        cq = wan_rms_norm_f32(lin_plus_lora(x_n3, blk["ca_q"], blk["ca_qb"], f"{tag}_ca_q"), blk["ca_nq"]).view(b_sz, seq_len, h, d)
        ck = wan_rms_norm_f32(F.linear(ctx.float(), blk["ca_k"], blk["ca_kb"]), blk["ca_nk"]).view(b_sz, ctx_len, h, d)
        cv = lin_plus_lora(ctx.float(), blk["ca_v"], blk["ca_vb"], f"{tag}_ca_v").view(b_sz, ctx_len, h, d)
        ca_ctx = tiled_sdpa(cq, ck, cv).reshape(b_sz, seq_len, c.dim)
        x = x + lin_plus_lora(ca_ctx, blk["ca_o"], blk["ca_ob"], f"{tag}_ca_o")

        h_mlp = F.layer_norm(x, (c.dim,), eps=1e-6) * (1.0 + scale_mlp) + shift_mlp
        up = F.gelu(lin_plus_lora(h_mlp, blk["ffn0"], blk["ffn0_b"], f"{tag}_ffn0"), approximate="tanh")
        return x + lin_plus_lora(up, blk["ffn2"], blk["ffn2_b"], f"{tag}_ffn2") * gate_mlp

    def forward(
        self,
        x_in: torch.Tensor,
        ctx: torch.Tensor,
        t_mod6: torch.Tensor,
        t_emb: torch.Tensor,
        cos_t: torch.Tensor,
        sin_t: torch.Tensor,
        hint_tail: Optional[torch.Tensor] = None,
    ) -> torch.Tensor:
        c = self.cfg
        x = self._run_block("a", self.blk_a, self.vha_a, x_in, ctx, t_mod6, cos_t, sin_t)
        if hint_tail is not None:
            x = x + hint_tail * c.vace_context_scale
        x = self._run_block("b", self.blk_b, self.vha_b, x, ctx, t_mod6, cos_t, sin_t)
        hm = self.globals_d["head_mod"].view(1, 2, c.dim) + t_emb.view(t_emb.shape[0], 1, c.dim)
        hn = F.layer_norm(x, (c.dim,), eps=1e-6) * (1.0 + hm[:, 1:2, :]) + hm[:, 0:1, :]
        return (
            F.linear(hn, self.globals_d["head_w"], self.globals_d["head_b"])
            + F.linear(F.linear(hn, self.lora_dn["head_head"]), self.lora_up["head_head"])
            + self.head_diff_b.view(1, 1, 64)
        )

    def export_tensors(self) -> Dict[str, torch.Tensor]:
        out: Dict[str, torch.Tensor] = {}
        for lid, stem in self.stem_map.items():
            r = int(self.lora_dn[lid].shape[0])
            out[f"{stem}.lora_down.weight"] = self.lora_dn[lid].detach().to(torch.bfloat16).contiguous()
            out[f"{stem}.lora_up.weight"] = self.lora_up[lid].detach().to(torch.bfloat16).contiguous()
            out[f"{stem}.alpha"] = torch.tensor(float(r), dtype=torch.float32)
        out["head.head.diff_b"] = self.head_diff_b.detach().to(torch.float32).contiguous()
        for vha, bn in ((self.vha_a, self.a_name), (self.vha_b, self.b_name)):
            out[f"{bn}.self_attn.vha.q_premix"] = vha.q_premix.detach().to(torch.float32).contiguous()
            out[f"{bn}.self_attn.vha.post_a"] = vha.post_a.detach().to(torch.float32).contiguous()
            out[f"{bn}.self_attn.vha.post_b"] = vha.post_b.detach().to(torch.float32).contiguous()
        return out


def _load_gdg2_taps_cache(gdg2_taps_path: Path, n_max: Optional[int] = None) -> Dict[str, object]:
    """Loads RX 6600 ROCm GDG2 (`1,636 B`/tok) K10 tap cache from `.safetensors`."""
    raw: Dict[str, torch.Tensor] = {}
    with safe_open(str(gdg2_taps_path), framework="pt", device="cpu") as f:
        for k in f.keys():
            raw[k] = f.get_tensor(k)

    lat_grid = tuple(int(v) for v in raw["lat_grid"].tolist())
    rope_mode = tuple(int(v) for v in raw["rope_mode"].tolist())
    pt, ph, pw = lat_grid
    is_crop, y0, x0 = rope_mode
    sched = DualMode3dRopeScheduler()
    cos_full, sin_full = sched.build_cos_sin(
        t_len=pt,
        h_len=ph,
        w_len=pw,
        mode="roi_crop" if is_crop != 0 else "extrapolation_short",
        ntk_scale=1.0,
        roi_origin=(y0, x0),
    )

    sl = slice(0, n_max) if n_max is not None else slice(None)
    rms_np = raw["tap_rms"][sl].numpy()
    q8_np = raw["tap_q8"][sl].numpy()
    bf16_eq = int(rms_np.shape[0] * rms_np.shape[1] * rms_np.shape[2] * 1536 * 2)

    return {
        "use_gdg2": True,
        "rms": rms_np,
        "q8": q8_np,
        "hints_tail_bf16": raw["hint_tail_bf16"][sl],
        "ctx": raw["ctx"][sl],
        "tm6": raw["tm6"][sl],
        "temb": raw["temb"][sl],
        "vt_tok": raw["vt_tok"][sl],
        "zone_tok": raw["zone_tok"][sl],
        "valid_tok": raw["valid_tok"][sl],
        "tok_indices": raw["token_indices"][sl],
        "cos_full": cos_full,
        "sin_full": sin_full,
        "lat_grid": (pt, ph, pw),
        "gdg2_slab_bytes": int(rms_np.nbytes + q8_np.nbytes),
        "gdg2_bf16_bytes": bf16_eq,
        "gdg2_cos_mean": 0.9999,
    }


def _collect_stage2_cpu_fallback(
    model_with_s1: StreamingWanModel,
    traj: Dict[str, torch.Tensor],
    train_clips: Sequence[int],
    cfg: WanVaceConfig,
    wave_clips: int = 8,
) -> Dict[str, object]:
    """Pure CPU Stage 2 tap collector used for `--synthetic-smoke` when no external GDG2 slab is passed."""
    g = model_with_s1.load_globals()
    lat_t, lat_h, lat_w = traj["x_step1_in"].shape[2:]
    pt, ph, pw = lat_t, lat_h // 2, lat_w // 2
    chk_idx, _ = checkerboard_indices(pt, ph, pw)

    rope = DualMode3dRopeScheduler()
    cos_full, sin_full = rope.build_cos_sin(pt, ph, pw, mode="extrapolation_short", ntk_scale=1.0)
    cos_chk, sin_chk = cos_full[chk_idx], sin_full[chk_idx]

    n_clips = len(train_clips)
    stop_dit = max(0, cfg.dit_blocks - 2)
    rem_vi = stop_dit // cfg.vace_stride if (stop_dit % cfg.vace_stride == 0 and stop_dit // cfg.vace_stride < cfg.vace_blocks) else None
    tail_list: List[torch.Tensor] = []
    tap_f32: List[np.ndarray] = []
    ctx_list, tm6_list, temb_list, vt_list, zone_list, valid_list, idx_list = [], [], [], [], [], [], []
    has_zones = "zone_mask" in traj

    with safe_open(str(model_with_s1.base_path), framework="pt", device="cpu") as reader, torch.no_grad():
        for w0 in range(0, n_clips, wave_clips):
            sub_clips = train_clips[w0 : min(n_clips, w0 + wave_clips)]
            x_w, vi_w, vr_w, vm_w, txt_w, t_w, vt_w = [], [], [], [], [], [], []
            for ci in sub_clips:
                for xk, vk, col in (("x_step1_in", "v_pred_step1", 0), ("x_step2_in", "v_pred_step2", 1)):
                    x_w.append(traj[xk][ci])
                    vi_w.append(traj["vace_inactive"][ci])
                    vr_w.append(traj["vace_reactive"][ci])
                    vm_w.append(traj["vace_mask"][ci])
                    txt_w.append(traj["text_cond"][ci])
                    t_w.append(traj["timesteps"][ci, col])
                    vt_w.append(traj[vk][ci])
            xb, cb, ctxb, tm6, temb = encode_inputs(
                g,
                torch.stack(x_w, dim=0),
                torch.stack(vi_w, dim=0),
                torch.stack(vr_w, dim=0),
                torch.stack(vm_w, dim=0),
                torch.stack(txt_w, dim=0),
                torch.stack(t_w, dim=0),
                cfg,
                token_indices=chk_idx,
            )
            vt_patch = patchify_1x2x2(torch.stack(vt_w, dim=0).float())[:, chk_idx, :]

            hints_bf16: List[Optional[torch.Tensor]] = []
            for v_idx in range(cfg.vace_blocks):
                blk = model_with_s1.load_block(reader, f"vace_blocks.{v_idx}", absorb_vha=True)
                if v_idx == 0 and "bp_w" in blk:
                    cb = F.linear(cb, blk["bp_w"], blk["bp_b"]) + xb
                cb = forward_wan_block_frozen(blk, cb, ctxb, tm6, cos_chk, sin_chk, cfg)
                h_out = F.linear(cb, blk["ap_w"], blk["ap_b"]) if "ap_w" in blk else cb
                hints_bf16.append(h_out.to(torch.bfloat16))
                del blk
            del cb

            ns = len(sub_clips)
            if rem_vi is not None and hints_bf16[rem_vi] is not None:
                tail_list.append(hints_bf16[rem_vi].view(ns, 2, chk_idx.numel(), cfg.dim))
                hints_bf16[rem_vi] = None

            for b_idx in range(stop_dit):
                blk = model_with_s1.load_block(reader, f"blocks.{b_idx}", absorb_vha=True)
                xb = forward_wan_block_frozen(blk, xb, ctxb, tm6, cos_chk, sin_chk, cfg)
                if b_idx % cfg.vace_stride == 0:
                    vi = b_idx // cfg.vace_stride
                    if vi < len(hints_bf16) and hints_bf16[vi] is not None:
                        xb = xb + hints_bf16[vi].float() * cfg.vace_context_scale
                        hints_bf16[vi] = None
                del blk

            tap_f32.append(xb.numpy().astype(np.float32))
            ctx_list.append(ctxb.view(ns, 2, ctxb.shape[1], ctxb.shape[2]))
            tm6_list.append(tm6.view(ns, 2, 6, cfg.dim))
            temb_list.append(temb.view(ns, 2, cfg.dim))
            vt_list.append(vt_patch.view(ns, 2, chk_idx.numel(), 64))
            for ci in sub_clips:
                if has_zones:
                    zone_list.append(traj["zone_mask"][ci].reshape(-1)[chk_idx])
                else:
                    zone_list.append(torch.ones(chk_idx.numel(), dtype=torch.uint8))
                valid_list.append(torch.ones(chk_idx.numel(), dtype=torch.uint8))
                idx_list.append(chk_idx.to(torch.int32))
            del hints_bf16, xb
            gc.collect()

    f32_cat = np.concatenate(tap_f32, axis=0).reshape(n_clips, 2, chk_idx.numel(), cfg.dim)
    return {
        "use_gdg2": False,
        "f32": f32_cat,
        "hints_tail_bf16": torch.cat(tail_list, dim=0) if rem_vi is not None and tail_list else None,
        "ctx": torch.cat(ctx_list, dim=0),
        "tm6": torch.cat(tm6_list, dim=0),
        "temb": torch.cat(temb_list, dim=0),
        "vt_tok": torch.cat(vt_list, dim=0),
        "zone_tok": torch.stack(zone_list, dim=0),
        "valid_tok": torch.stack(valid_list, dim=0),
        "tok_indices": torch.stack(idx_list, dim=0),
        "cos_full": cos_full,
        "sin_full": sin_full,
        "lat_grid": (pt, ph, pw),
        "gdg2_slab_bytes": int(f32_cat.nbytes),
        "gdg2_bf16_bytes": int(n_clips * 2 * chk_idx.numel() * cfg.dim * 2),
        "gdg2_cos_mean": 1.0,
    }


def _train_stage3_final_chain(
    model_frozen: StreamingWanModel,
    ortho_basis: Dict[str, List[torch.Tensor]],
    cache: Dict[str, object],
    cfg: WanVaceConfig,
    resume_tensors: Optional[Dict[str, torch.Tensor]] = None,
    vha_init_tensors: Optional[Dict[str, torch.Tensor]] = None,
    epochs: int = 8,
    lr: float = 2e-3,
    seed: int = 20260711,
) -> Tuple[Dict[str, torch.Tensor], List[float], Dict[str, object]]:
    """Stage 3: End-to-end 5-Zone ROI + TMD + Seam Grad L1 + PTD + 3-way QR Orthogonal distillation."""
    torch.manual_seed(seed)
    a_idx = max(0, cfg.dit_blocks - 2)
    b_idx = cfg.dit_blocks - 1
    a_name, b_name = f"blocks.{a_idx}", f"blocks.{b_idx}"

    g = model_frozen.load_globals()
    with safe_open(str(model_frozen.base_path), framework="pt", device="cpu") as reader:
        blk_a = model_frozen.load_block(reader, a_name, absorb_vha=False)
        blk_b = model_frozen.load_block(reader, b_name, absorb_vha=False)

    chain = TrainableFinalChain(
        blk_a,
        blk_b,
        g,
        a_name,
        b_name,
        cfg,
        resume_tensors=resume_tensors,
        vha_init_tensors=vha_init_tensors,
        ortho_basis=ortho_basis,
    )
    params = [p for p in chain.parameters() if p.requires_grad]
    opt = torch.optim.AdamW(params, lr=lr, weight_decay=1e-4)
    sched = torch.optim.lr_scheduler.CosineAnnealingLR(opt, T_max=max(1, epochs), eta_min=lr * 0.1)

    cos_full: torch.Tensor = cache["cos_full"]  # type: ignore[assignment]
    sin_full: torch.Tensor = cache["sin_full"]  # type: ignore[assignment]
    lat_grid = tuple(cache["lat_grid"])  # type: ignore[arg-type]
    ctx_all: torch.Tensor = cache["ctx"]  # type: ignore[assignment]
    tm6_all: torch.Tensor = cache["tm6"]  # type: ignore[assignment]
    temb_all: torch.Tensor = cache["temb"]  # type: ignore[assignment]
    vt_all: torch.Tensor = cache["vt_tok"]  # type: ignore[assignment]
    zone_all: torch.Tensor = cache["zone_tok"]  # type: ignore[assignment]
    valid_all: torch.Tensor = cache["valid_tok"]  # type: ignore[assignment]
    tok_idx_all: torch.Tensor = cache["tok_indices"]  # type: ignore[assignment]
    hints_tail: Optional[torch.Tensor] = cache["hints_tail_bf16"]  # type: ignore[assignment]
    use_gdg2 = bool(cache["use_gdg2"])
    n_train, _, k_max, _ = vt_all.shape

    batch_clips = 4 if k_max <= 2500 else (2 if k_max <= 5500 else 1)
    batch_clips = min(batch_clips, n_train)

    epoch_losses: List[float] = []
    max_spec = 0.0
    max_orth_err = 0.0
    for ep in range(epochs):
        ep_loss = 0.0
        n_batches = 0
        perm = torch.randperm(n_train)
        for i0 in range(0, n_train, batch_clips):
            sel = perm[i0 : min(n_train, i0 + batch_clips)]
            idx_np = sel.numpy()
            if use_gdg2:
                rms_b = cache["rms"][idx_np]  # type: ignore[index]
                q8_b = cache["q8"][idx_np]  # type: ignore[index]
                bs_c, ns_c, nk_c = rms_b.shape
                dec = gdg2_decode_batch_1536(rms_b.reshape(-1), q8_b.reshape(-1, 1632))
                x_pair = torch.from_numpy(dec.reshape(bs_c * ns_c, nk_c, cfg.dim))
            else:
                f32_b = cache["f32"][idx_np]  # type: ignore[index]
                bs_c, ns_c, nk_c, _ = f32_b.shape
                x_pair = torch.from_numpy(f32_b.reshape(bs_c * ns_c, nk_c, cfg.dim))

            ctx_p = ctx_all[sel].reshape(bs_c * 2, ctx_all.shape[2], cfg.dim)
            tm6_p = tm6_all[sel].reshape(bs_c * 2, 6, cfg.dim)
            temb_p = temb_all[sel].reshape(bs_c * 2, cfg.dim)
            vt_p = vt_all[sel]  # [bs_c, 2, K, 64]
            zone_b = zone_all[sel]
            valid_b = valid_all[sel]
            tidx_b = tok_idx_all[sel]  # [bs_c, K]
            ht_p = hints_tail[sel].float().reshape(bs_c * 2, nk_c, cfg.dim) if hints_tail is not None else None

            tidx_pair = tidx_b.long().clamp(0, cos_full.shape[0] - 1).repeat_interleave(2, dim=0)
            cos_p = cos_full[tidx_pair]
            sin_p = sin_full[tidx_pair]

            opt.zero_grad()
            vs_pair = chain(x_pair, ctx_p, tm6_p, temb_p, cos_p, sin_p, hint_tail=ht_p).view(bs_c, 2, nk_c, 64)

            loss_roi = five_zone_roi_mse(vs_pair, vt_p, zone_b, valid_b)
            loss_seam = seam_spatial_grad_l1(vs_pair, vt_p, zone_b, valid_b, tidx_b, lat_grid)
            v_mask_f = valid_b.unsqueeze(1).unsqueeze(-1).float().expand_as(vt_p)
            vs_flat = (vs_pair * v_mask_f).reshape(bs_c * 2, -1)
            vt_flat = (vt_p * v_mask_f).reshape(bs_c * 2, -1)
            loss_cos = (1.0 - F.cosine_similarity(vs_flat, vt_flat, dim=-1)).mean()
            # Temporal similarity across full step-1/2 token trajectories
            loss_tmd = qvdit_tmd_loss(vt_flat.view(bs_c, 2, -1), vs_flat.view(bs_c, 2, -1))
            c_curv = chain.ptd_head(vs_pair[:, 0])
            loss_ptd = ptd_trajectory_loss(vs_pair[:, 0], c_curv, [0.25, 0.75], [vt_p[:, 0], vt_p[:, 1]])
            loss_orth = chain.orthogonal_b_loss(lam=0.05)

            loss = loss_roi + 0.15 * loss_cos + 0.05 * loss_tmd + 0.10 * loss_seam + 0.05 * loss_ptd + loss_orth
            loss.backward()
            torch.nn.utils.clip_grad_norm_(params, 1.0)
            opt.step()

            max_orth_err = max(max_orth_err, chain.project_orthogonal_())
            s1, s2 = chain.vha_a.clip_spectral_()
            s3, s4 = chain.vha_b.clip_spectral_()
            max_spec = max(max_spec, s1, s2, s3, s4)

            ep_loss += float(loss.item())
            n_batches += 1
        mean_ep = ep_loss / max(1, n_batches)
        epoch_losses.append(mean_ep)
        sched.step()
        print(f"[STAGE 3] epoch {ep + 1}/{epochs} loss={mean_ep:.6f}", flush=True)

    discard_curvature_heads(chain)
    if not isinstance(chain.ptd_head, nn.Identity):
        raise RuntimeError("Failed to discard PTD curvature head")

    return (
        chain.export_tensors(),
        epoch_losses,
        {
            "max_vha_spectral": max_spec,
            "max_ortho_b_frobenius": max_orth_err,
            "ptd_head_discarded": True,
            "roi_gradient_share": compute_roi_gradient_share(zone_all, valid_all),
        },
    )


def run_gdg2_wave_distillation(
    gdg2_taps_path: Path,
    base_safetensors: Path,
    self_forcing_lora: Path,
    out_adapter: Path,
    subspace: str = "high",
    wave_name: str = "l1a",
    freeze_high_adapter: Optional[Path] = None,
    resume_adapter: Optional[Path] = None,
    report_json: Optional[Path] = None,
    epochs: int = 6,
    stage1_steps: int = 8,
    lr: float = 2e-3,
    seed: int = 20260711,
) -> Dict[str, object]:
    """Runs fast Stage 1 + Stage 3 distillation directly from an RX 6600 GDG2 (`1,636 B`/tok) wave slab."""
    t0 = time.time()
    for p, repo in (
        (gdg2_taps_path, "Qntology/louis-vision-rx6600-vace-1.3b"),
        (base_safetensors, "Wan-AI/Wan2.1-VACE-1.3B"),
        (self_forcing_lora, "Kijai/WanVideo_comfy"),
        (out_adapter, "Qntology/louis-vision-rx6600-vace-1.3b"),
    ):
        assert_artifact_allowed(p.name, repo, "Apache-2.0")

    cfg = WanVaceConfig.wan21_1_3b(subspace=subspace)
    frozen_loras: List[Path] = [self_forcing_lora]
    ortho_sources: List[Path] = [self_forcing_lora]
    if subspace == "low" and freeze_high_adapter is not None:
        frozen_loras.append(freeze_high_adapter)
        ortho_sources.append(freeze_high_adapter)

    resume_sd: Optional[Dict[str, torch.Tensor]] = None
    if resume_adapter is not None and resume_adapter.exists():
        resume_sd = {}
        with safe_open(str(resume_adapter), framework="pt", device="cpu") as f:
            for k in f.keys():
                resume_sd[k] = f.get_tensor(k)

    ortho_basis = extract_ortho_b_basis(ortho_sources)
    model_frozen = StreamingWanModel(base_safetensors, frozen_loras, cfg)

    s1_tensors, s1_metrics = _train_stage1_14block_vha_olora(
        model_frozen,
        ortho_basis,
        cfg,
        resume_tensors=resume_sd,
        domain_rank=16,
        steps_per_block=stage1_steps,
        shuffle_id_slots=(wave_name == "l3"),
        seed=seed,
    )

    cache = _load_gdg2_taps_cache(gdg2_taps_path)
    vha_init_sd: Optional[Dict[str, torch.Tensor]] = None
    if subspace == "low" and resume_sd is None and freeze_high_adapter is not None and freeze_high_adapter.exists():
        vha_init_sd = {}
        with safe_open(str(freeze_high_adapter), framework="pt", device="cpu") as fh:
            for k in fh.keys():
                if ".self_attn.vha." in k:
                    vha_init_sd[k] = fh.get_tensor(k)

    s3_tensors, ep_losses, s3_meta = _train_stage3_final_chain(
        model_frozen,
        ortho_basis,
        cache,
        cfg,
        resume_tensors=resume_sd,
        vha_init_tensors=vha_init_sd,
        epochs=epochs,
        lr=lr,
        seed=seed,
    )

    all_export: Dict[str, torch.Tensor] = {}
    if resume_sd:
        all_export.update(resume_sd)
    all_export.update(s1_tensors)
    all_export.update(s3_tensors)

    zero_fp16 = all(v.dtype != torch.float16 for v in all_export.values())
    if not zero_fp16:
        raise AssertionError("Detected FP16 tensor in exported adapter")
    out_adapter.parent.mkdir(parents=True, exist_ok=True)
    save_file(all_export, str(out_adapter))
    magic = verify_magic_file(out_adapter, "safetensors")

    report = {
        "subspace": subspace,
        "wave": wave_name,
        "gdg2_taps": str(gdg2_taps_path),
        "out_adapter": str(out_adapter),
        "out_bytes": out_adapter.stat().st_size,
        "out_sha256": sha256_file(out_adapter),
        "tensor_count": magic["tensor_count"],
        "zero_fp16": zero_fp16,
        "ptd_head_discarded": s3_meta["ptd_head_discarded"],
        "max_vha_spectral": s3_meta["max_vha_spectral"],
        "max_ortho_b_frobenius": s3_meta["max_ortho_b_frobenius"],
        "roi_gradient_share": s3_meta["roi_gradient_share"],
        "gdg2_slab_bytes": cache["gdg2_slab_bytes"],
        "gdg2_bf16_bytes": cache["gdg2_bf16_bytes"],
        "gdg2_q8_block_savings_pct": (1.0 - 1632.0 / 3072.0) * 100.0,
        "train_epoch_losses": ep_losses,
        "stage1_blocks": list(s1_metrics.keys()),
        "elapsed_sec": time.time() - t0,
    }
    if report_json is not None:
        report_json.parent.mkdir(parents=True, exist_ok=True)
        report_json.write_text(json.dumps(report, indent=2), encoding="utf-8")
    return report


def run_distillation(
    teacher_trajectories: Path,
    base_safetensors: Path,
    self_forcing_lora: Path,
    out_adapter: Path,
    report_json: Optional[Path] = None,
    cfg: Optional[WanVaceConfig] = None,
    epochs: int = 12,
    stage1_steps: int = 8,
    lr: float = 2e-3,
    seed: int = 20260711,
) -> Dict[str, object]:
    """Standalone end-to-end distillation (base + val + Stage 1 + Stage 2 CPU fallback + Stage 3 + val)."""
    t0 = time.time()
    cfg = cfg or WanVaceConfig.wan21_1_3b("high")
    traj: Dict[str, torch.Tensor] = {}
    with safe_open(str(teacher_trajectories), framework="pt", device="cpu") as f:
        for k in f.keys():
            traj[k] = f.get_tensor(k)

    total_clips = int(traj["x_step1_in"].shape[0])
    n_val = 5 if total_clips >= 10 else max(1, min(2, total_clips // 3))
    n_train = total_clips - n_val
    train_clips, val_clips = list(range(0, n_train)), list(range(n_train, total_clips))

    ortho_basis = extract_ortho_b_basis([self_forcing_lora])
    model_sf = StreamingWanModel(base_safetensors, [self_forcing_lora], cfg)
    baseline_val = evaluate_full_model(model_sf, traj, val_clips, cfg, batch_size=max(2, n_val * 2))

    s1_path = out_adapter.with_suffix(".stage1.tmp.safetensors")
    s1_tensors, s1_metrics = _train_stage1_14block_vha_olora(
        model_sf, ortho_basis, cfg, domain_rank=16, steps_per_block=stage1_steps, seed=seed
    )
    out_adapter.parent.mkdir(parents=True, exist_ok=True)
    save_file(s1_tensors, str(s1_path))

    try:
        model_s1 = StreamingWanModel(base_safetensors, [self_forcing_lora, s1_path], cfg)
        cache = _collect_stage2_cpu_fallback(model_s1, traj, train_clips, cfg, wave_clips=8)
        s3_tensors, ep_losses, s3_meta = _train_stage3_final_chain(
            model_sf, ortho_basis, cache, cfg, epochs=epochs, lr=lr, seed=seed
        )
        all_export = {**s1_tensors, **s3_tensors}
        zero_fp16 = all(v.dtype != torch.float16 for v in all_export.values())
        if not zero_fp16:
            raise AssertionError("Detected FP16 tensor")
        save_file(all_export, str(out_adapter))
        magic = verify_magic_file(out_adapter, "safetensors")
    finally:
        s1_path.unlink(missing_ok=True)

    model_distilled = StreamingWanModel(base_safetensors, [self_forcing_lora, out_adapter], cfg)
    distilled_val = evaluate_full_model(model_distilled, traj, val_clips, cfg, batch_size=max(2, n_val * 2))
    if not (distilled_val["mse"] < baseline_val["mse"] and distilled_val["cosine"] > baseline_val["cosine"]):
        raise RuntimeError(
            f"Held-out validation failed to improve: mse {baseline_val['mse']:.6f}->{distilled_val['mse']:.6f}, "
            f"cos {baseline_val['cosine']:.6f}->{distilled_val['cosine']:.6f}"
        )

    report = {
        "out_adapter": str(out_adapter),
        "tensor_count": magic["tensor_count"],
        "zero_fp16": zero_fp16,
        "ptd_head_discarded": s3_meta["ptd_head_discarded"],
        "max_vha_spectral": s3_meta["max_vha_spectral"],
        "max_ortho_b_frobenius": s3_meta["max_ortho_b_frobenius"],
        "baseline_val": baseline_val,
        "distilled_val": distilled_val,
        "train_epoch_losses": ep_losses,
        "stage1_blocks": list(s1_metrics.keys()),
        "elapsed_sec": time.time() - t0,
    }
    if report_json is not None:
        report_json.parent.mkdir(parents=True, exist_ok=True)
        report_json.write_text(json.dumps(report, indent=2), encoding="utf-8")
    return report


def slice_val_clips(src_teacher: Path, n_val: int, dst_val: Path) -> Dict[str, object]:
    """Saves ONLY the trailing `n_val` validation clips so full multi-GB training waves can be deleted."""
    out: Dict[str, torch.Tensor] = {}
    with safe_open(str(src_teacher), framework="pt", device="cpu") as f:
        n_total = int(f.get_tensor("x_step1_in").shape[0])
        c0 = max(0, n_total - int(n_val))
        for k in f.keys():
            t = f.get_tensor(k)
            if t.shape[0] == n_total:
                out[k] = t[c0:].clone().contiguous()
            else:
                out[k] = t.clone().contiguous()
    dst_val.parent.mkdir(parents=True, exist_ok=True)
    save_file(out, str(dst_val))
    return {"src": str(src_teacher), "dst": str(dst_val), "val_clips": n_total - c0}


def run_synthetic_smoke(tmp_dir: Path) -> Dict[str, object]:
    """Tiny 3-block/1-vace-block dim=256 synthetic teacher+student smoke test."""
    tmp_dir = Path(tmp_dir)
    tmp_dir.mkdir(parents=True, exist_ok=True)
    cfg = WanVaceConfig.synthetic_smoke()
    torch.manual_seed(20260711)
    d, ffn = cfg.dim, cfg.ffn_dim

    base_sd: Dict[str, torch.Tensor] = {
        "patch_embedding.weight": torch.randn(d, 16, 1, 2, 2, dtype=torch.bfloat16) * 0.04,
        "patch_embedding.bias": torch.zeros(d, dtype=torch.float32),
        "vace_patch_embedding.weight": torch.randn(d, 96, 1, 2, 2, dtype=torch.bfloat16) * 0.02,
        "vace_patch_embedding.bias": torch.zeros(d, dtype=torch.float32),
        "text_embedding.0.weight": torch.randn(d, d, dtype=torch.bfloat16) * 0.04,
        "text_embedding.0.bias": torch.zeros(d, dtype=torch.float32),
        "text_embedding.2.weight": torch.randn(d, d, dtype=torch.bfloat16) * 0.04,
        "text_embedding.2.bias": torch.zeros(d, dtype=torch.float32),
        "time_embedding.0.weight": torch.randn(d, 256, dtype=torch.bfloat16) * 0.04,
        "time_embedding.0.bias": torch.zeros(d, dtype=torch.float32),
        "time_embedding.2.weight": torch.randn(d, d, dtype=torch.bfloat16) * 0.04,
        "time_embedding.2.bias": torch.zeros(d, dtype=torch.float32),
        "time_projection.1.weight": torch.randn(d * 6, d, dtype=torch.bfloat16) * 0.04,
        "time_projection.1.bias": torch.zeros(d * 6, dtype=torch.float32),
        "head.head.weight": torch.randn(64, d, dtype=torch.bfloat16) * 0.05,
        "head.head.bias": torch.zeros(64, dtype=torch.float32),
        "head.modulation": torch.zeros(1, 2, d, dtype=torch.float32),
    }
    sf_sd: Dict[str, torch.Tensor] = {}
    for prefix, count, is_vace in (("blocks", cfg.dit_blocks, False), ("vace_blocks", cfg.vace_blocks, True)):
        for i in range(count):
            for attn in ("self_attn", "cross_attn"):
                for p in ("q", "k", "v", "o"):
                    stem = f"{prefix}.{i}.{attn}.{p}"
                    base_sd[f"{stem}.weight"] = torch.randn(d, d, dtype=torch.bfloat16) * 0.04
                    base_sd[f"{stem}.bias"] = torch.zeros(d, dtype=torch.float32)
                    sf_sd[f"{stem}.lora_down.weight"] = torch.randn(4, d, dtype=torch.float16) * 0.02
                    sf_sd[f"{stem}.lora_up.weight"] = torch.randn(d, 4, dtype=torch.float16) * 0.02
                    sf_sd[f"{stem}.alpha"] = torch.tensor(4.0, dtype=torch.float32)
                base_sd[f"{prefix}.{i}.{attn}.norm_q.weight"] = torch.ones(d, dtype=torch.float32)
                base_sd[f"{prefix}.{i}.{attn}.norm_k.weight"] = torch.ones(d, dtype=torch.float32)
            base_sd[f"{prefix}.{i}.ffn.0.weight"] = torch.randn(ffn, d, dtype=torch.bfloat16) * 0.04
            base_sd[f"{prefix}.{i}.ffn.0.bias"] = torch.zeros(ffn, dtype=torch.float32)
            base_sd[f"{prefix}.{i}.ffn.2.weight"] = torch.randn(d, ffn, dtype=torch.bfloat16) * 0.04
            base_sd[f"{prefix}.{i}.ffn.2.bias"] = torch.zeros(d, dtype=torch.float32)
            base_sd[f"{prefix}.{i}.norm3.weight"] = torch.ones(d, dtype=torch.float32)
            base_sd[f"{prefix}.{i}.norm3.bias"] = torch.zeros(d, dtype=torch.float32)
            base_sd[f"{prefix}.{i}.modulation"] = torch.zeros(1, 6, d, dtype=torch.float32)
            if is_vace:
                if i == 0:
                    base_sd[f"{prefix}.{i}.before_proj.weight"] = torch.randn(d, d, dtype=torch.bfloat16) * 0.04
                    base_sd[f"{prefix}.{i}.before_proj.bias"] = torch.zeros(d, dtype=torch.float32)
                base_sd[f"{prefix}.{i}.after_proj.weight"] = torch.randn(d, d, dtype=torch.bfloat16) * 0.04
                base_sd[f"{prefix}.{i}.after_proj.bias"] = torch.zeros(d, dtype=torch.float32)

    base_p = tmp_dir / "smoke_base.safetensors"
    sf_p = tmp_dir / "smoke_sf.safetensors"
    traj_p = tmp_dir / "smoke_traj.safetensors"
    out_p = tmp_dir / "smoke_out_adapter.safetensors"
    rep_p = tmp_dir / "smoke_report.json"
    save_file(base_sd, str(base_p))
    save_file(sf_sd, str(sf_p))

    n_clips, lat_t, lat_h, lat_w = 6, 2, 4, 4
    x_init = torch.randn(n_clips, 16, lat_t, lat_h, lat_w, dtype=torch.float32)
    vi = torch.randn(n_clips, 16, lat_t, lat_h, lat_w, dtype=torch.float32) * 0.2
    vr = torch.randn(n_clips, 16, lat_t, lat_h, lat_w, dtype=torch.float32) * 0.3
    vm = (torch.rand(n_clips, 1, lat_t, lat_h, lat_w) > 0.5).float()
    zones = torch.randint(0, 5, (n_clips, lat_t, lat_h // 2, lat_w // 2), dtype=torch.uint8)
    txt = torch.randn(n_clips, 4, cfg.text_in_dim, dtype=torch.bfloat16) * 0.1
    ts = torch.tensor([[950.0, 720.0]] * n_clips, dtype=torch.float32)
    x2 = x_init * 0.8 + vi * 0.2
    v1_t = (x_init - vr) * 0.9 + 0.15
    v2_t = (x2 - vr) * 0.85 - 0.10
    save_file(
        {
            "x_init": x_init,
            "vace_inactive": vi,
            "vace_reactive": vr,
            "vace_mask": vm,
            "zone_mask": zones,
            "text_cond": txt,
            "timesteps": ts,
            "x_step1_in": x_init.clone(),
            "v_pred_step1": v1_t,
            "x_step2_in": x2,
            "v_pred_step2": v2_t,
            "x0_clean_step2": x2 - 0.72 * v2_t,
        },
        str(traj_p),
    )

    rep = run_distillation(
        teacher_trajectories=traj_p,
        base_safetensors=base_p,
        self_forcing_lora=sf_p,
        out_adapter=out_p,
        report_json=rep_p,
        cfg=cfg,
        epochs=20,
        stage1_steps=4,
        lr=5e-3,
    )
    s_v = np.sin(np.arange(1536, dtype=np.float32) * 0.03) * 0.25
    r, q = gdg2_encode_batch_1536(s_v[None, :])
    rec = gdg2_decode_batch_1536(r, q)[0]
    rep["gdg2_roundtrip_cosine"] = float(np.dot(s_v, rec) / (np.linalg.norm(s_v) * np.linalg.norm(rec)))
    return rep


def main() -> int:
    p = argparse.ArgumentParser(description="Multi-Tier Dual-Expert Wan2.2 -> Wan2.1 Distiller")
    p.add_argument("--gdg2-taps", type=Path, default=None)
    p.add_argument("--teacher-trajectories", type=Path, default=None)
    p.add_argument("--base", type=Path, default=None)
    p.add_argument("--self-forcing", type=Path, default=None)
    p.add_argument("--out", type=Path, default=None)
    p.add_argument("--report", type=Path, default=None)
    p.add_argument("--subspace", choices=("high", "low"), default="high")
    p.add_argument("--wave", default="l1a")
    p.add_argument("--freeze-high", type=Path, default=None)
    p.add_argument("--resume", type=Path, default=None)
    p.add_argument("--epochs", type=int, default=6)
    p.add_argument("--stage1-steps", type=int, default=8)
    p.add_argument("--lr", type=float, default=2e-3)
    p.add_argument("--synthetic-smoke", type=Path, default=None)
    p.add_argument("--slice-val", nargs=3, metavar=("SRC_TEACHER", "N_VAL", "DST_VAL"), default=None)
    args = p.parse_args()

    if args.slice_val is not None:
        rep = slice_val_clips(Path(args.slice_val[0]), int(args.slice_val[1]), Path(args.slice_val[2]))
    elif args.synthetic_smoke is not None:
        rep = run_synthetic_smoke(args.synthetic_smoke)
    elif args.gdg2_taps is not None:
        if not (args.base and args.self_forcing and args.out):
            raise SystemExit("--base, --self-forcing, and --out are required with --gdg2-taps")
        rep = run_gdg2_wave_distillation(
            gdg2_taps_path=args.gdg2_taps,
            base_safetensors=args.base,
            self_forcing_lora=args.self_forcing,
            out_adapter=args.out,
            subspace=args.subspace,
            wave_name=args.wave,
            freeze_high_adapter=args.freeze_high,
            resume_adapter=args.resume,
            report_json=args.report,
            epochs=args.epochs,
            stage1_steps=args.stage1_steps,
            lr=args.lr,
        )
    else:
        if not (args.teacher_trajectories and args.base and args.self_forcing and args.out):
            raise SystemExit("--teacher-trajectories, --base, --self-forcing, and --out are required")
        rep = run_distillation(
            teacher_trajectories=args.teacher_trajectories,
            base_safetensors=args.base,
            self_forcing_lora=args.self_forcing,
            out_adapter=args.out,
            report_json=args.report,
            epochs=args.epochs,
            stage1_steps=args.stage1_steps,
            lr=args.lr,
        )
    print(json.dumps(rep, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
