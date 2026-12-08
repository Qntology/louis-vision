"""Virtual Head Attention (VHA, arXiv:2610.17959v1) & FlashMask-3 (arXiv:2610.17901v1)
for Wan2.1-VACE-1.3B (45 blocks, dim=1536, 12 heads, dim=128) and Qwen3.5 (0.8B/2B/4B).

Enforces the exact non-commutativity placement rules required for 0% inference overhead:
1. Wan2.1-VACE-1.3B:
   - Q Premix is applied AFTER `q_proj(x)` and STRICTLY BEFORE whole-dim `WanRMSNorm(dim=1536)`,
     and folded in FP64 into BOTH `W_Q` and `b_Q`.
   - Linear Postmix (rank r=4 -> 96 params/block -> effective Kronecker rank 512 on `W_O`) is
     applied after attention output and folded in FP64 into `W_O` via `W_O @ ((I + B A^T) x I_d)`.
2. Qwen3.5 (0.8B/2B GQA 8-2-2 & 4B GQA 16-4-4, `partial_rotary_factor=0.25`, `(1+w)` RMSNorm):
   - Q Premix is applied ONLY to interleaved query slices `[h*2*d : h*2*d + d]` BEFORE `q_norm`
     and partial RoPE, leaving the gate half `[h*2*d + d : (h+1)*2*d]` completely untouched.
   - Linear Postmix is applied STRICTLY AFTER `attn_out * sigmoid(gate)` and BEFORE `o_proj`.
3. FlashMask-3 4-vector `(LTS, LTE, UTS, UTE)` builders (`share_question`,
   `global_sliding_window`) + Theorem 1 zero-communication `clip_shift_max_localize`.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable, List, Optional, Sequence, Tuple

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

MASK_INF = 1 << 29


@torch.no_grad()
def _clip_premix_spectral_(q_premix: torch.Tensor, head_dim: int, cap: float) -> float:
    eye = torch.eye(head_dim, dtype=torch.float32, device=q_premix.device)
    max_s = 0.0
    for g in range(q_premix.shape[0]):
        diff = q_premix.data[g].float() - eye
        if torch.all(diff == 0):
            continue
        u, s, vh = torch.linalg.svd(diff, full_matrices=False)
        top = float(s[0].item()) if s.numel() > 0 else 0.0
        if top > cap:
            sc = torch.clamp(s, max=cap)
            q_premix.data[g].copy_((eye + (u * sc.unsqueeze(0)) @ vh).to(q_premix.dtype))
            top = cap
        max_s = max(max_s, top)
    return max_s


@torch.no_grad()
def _clip_postmix_spectral_(post_a: torch.Tensor, post_b: torch.Tensor, cap: float) -> float:
    b = post_b.data.float()
    a = post_a.data.float()
    if torch.all(b == 0) or torch.all(a == 0):
        return 0.0
    _, rb = torch.linalg.qr(b, mode="reduced")
    _, ra = torch.linalg.qr(a, mode="reduced")
    top = float(torch.linalg.svdvals(rb @ ra.t())[0].item())
    if top > cap:
        post_b.data.mul_(cap / (top + 1e-12))
        top = cap
    return top


class WanVhaAttentionAdapter(nn.Module):
    """Pure linear VHA adapter (`Q Premix` + `Linear Postmix`) for WanSelfAttention.

    With `num_heads=12, head_dim=128, h_kv_groups=2, post_rank=4`:
    - `post_a` + `post_b` hold `2 * 12 * 4 = 96` scalar parameters per block
    - Crowned Kronecker product `(B @ A^T) x I_128` spans `4 * 128 = 512` effective rank on `W_O`
    - Absorbs identically into `(W_Q, b_Q, W_O)` with `0%` inference overhead.
    """

    def __init__(
        self,
        num_heads: int = 12,
        head_dim: int = 128,
        h_kv_groups: int = 2,
        post_rank: int = 4,
        premix_alpha: float = 0.08,
        spectral_cap: float = 0.15,
    ) -> None:
        super().__init__()
        if num_heads <= 0 or num_heads % h_kv_groups != 0:
            raise ValueError(f"num_heads={num_heads} must be divisible by h_kv_groups={h_kv_groups}")
        self.num_heads = int(num_heads)
        self.head_dim = int(head_dim)
        self.h_kv_groups = int(h_kv_groups)
        self.heads_per_group = self.num_heads // self.h_kv_groups
        self.post_rank = int(post_rank)
        self.spectral_cap = float(spectral_cap)

        eye = torch.eye(self.head_dim, dtype=torch.float32).unsqueeze(0).repeat(self.h_kv_groups, 1, 1)
        if premix_alpha > 0.0:
            gen = torch.Generator(device="cpu").manual_seed(20260501)
            noise = torch.randn((self.h_kv_groups, self.head_dim, self.head_dim), generator=gen, dtype=torch.float32)
            noise = noise / math_sqrt_dim(self.head_dim)
            eye = eye + premix_alpha * noise
        self.q_premix = nn.Parameter(eye)

        self.post_a = nn.Parameter(torch.randn(self.num_heads, self.post_rank, dtype=torch.float32) * 0.02)
        self.post_b = nn.Parameter(torch.zeros(self.num_heads, self.post_rank, dtype=torch.float32))

    @property
    def postmix_param_count(self) -> int:
        return self.post_a.numel() + self.post_b.numel()

    def clip_spectral_(self) -> Tuple[float, float]:
        s_pre = _clip_premix_spectral_(self.q_premix, self.head_dim, self.spectral_cap)
        s_post = _clip_postmix_spectral_(self.post_a, self.post_b, self.spectral_cap)
        return s_pre, s_post

    def apply_q_premix(self, q_flat: torch.Tensor) -> torch.Tensor:
        """Applies `Q Premix` to flat `[..., num_heads * head_dim]` BEFORE `WanRMSNorm`."""
        orig_shape = q_flat.shape
        q = q_flat.view(*orig_shape[:-1], self.h_kv_groups, self.heads_per_group, self.head_dim)
        pre = self.q_premix.to(dtype=q.dtype, device=q.device)
        out = torch.einsum("...ghd,gde->...ghe", q, pre)
        return out.reshape(orig_shape)

    def postmix_matrix(self, dtype: torch.dtype = torch.float64, device: Optional[torch.device] = None) -> torch.Tensor:
        dev = device or self.post_a.device
        eye = torch.eye(self.num_heads, dtype=dtype, device=dev)
        return eye + self.post_b.to(dtype=dtype, device=dev) @ self.post_a.to(dtype=dtype, device=dev).t()

    def apply_postmix(self, y_heads: torch.Tensor) -> torch.Tensor:
        """Applies `Y' = (I + B A^T) Y` across heads on `[..., num_heads, head_dim]`."""
        m = self.postmix_matrix(dtype=y_heads.dtype, device=y_heads.device)
        return torch.einsum("oh,...hd->...od", m, y_heads)

    @torch.no_grad()
    def absorb_into_q_and_o(
        self,
        w_q: torch.Tensor,
        b_q: Optional[torch.Tensor],
        w_o: torch.Tensor,
    ) -> Tuple[torch.Tensor, Optional[torch.Tensor], torch.Tensor]:
        """Exact FP64 inference absorption into `(W_Q, b_Q, W_O)` with `0%` runtime overhead."""
        h, d = self.num_heads, self.head_dim
        wq64 = w_q.to(torch.float64).clone()
        bq64 = b_q.to(torch.float64).clone() if b_q is not None else None
        pre64 = self.q_premix.detach().to(dtype=torch.float64, device=wq64.device)

        for head in range(h):
            g = head // self.heads_per_group
            p_g = pre64[g]
            sl = slice(head * d, (head + 1) * d)
            wq64[sl, :] = p_g.t() @ wq64[sl, :]
            if bq64 is not None:
                bq64[sl] = bq64[sl] @ p_g

        wo64 = w_o.to(torch.float64).view(w_o.shape[0], h, d)
        m64 = self.postmix_matrix(dtype=torch.float64, device=wo64.device)
        wo_abs = torch.einsum("ohd,hi->oid", wo64, m64).reshape(w_o.shape)
        return (
            wq64.to(w_q.dtype),
            bq64.to(b_q.dtype) if bq64 is not None else None,
            wo_abs.to(w_o.dtype),
        )


def math_sqrt_dim(d: int) -> float:
    return float(d) ** 0.5


def qwen35_rms_norm_one_plus_w(x: torch.Tensor, weight: torch.Tensor, eps: float = 1e-6) -> torch.Tensor:
    """Exact Qwen3.5 `(1 + w)` RMSNorm computed in F32 (matches `crates/lv-core/src/qwen35.rs`)."""
    orig = x.dtype
    xf = x.float()
    wf = 1.0 + weight.float()
    inv = torch.rsqrt(xf.pow(2).mean(dim=-1, keepdim=True) + eps)
    return (xf * inv * wf).to(orig)


class Qwen35VhaAttentionAdapter(nn.Module):
    """Pure linear VHA adapter tailored for Qwen3.5 full-attention layers (`GQA 8-2-2` / `16-4-4`).

    - Q Premix transforms ONLY interleaved query rows `[h*2*d : h*2*d + d]` BEFORE `q_norm` and partial RoPE.
    - Linear Postmix is placed STRICTLY AFTER `attn_out * sigmoid(gate)` and BEFORE `o_proj`.
    """

    def __init__(
        self,
        num_q_heads: int = 8,
        num_kv_heads: int = 2,
        head_dim: int = 256,
        post_rank: int = 2,
        premix_alpha: float = 0.08,
        spectral_cap: float = 0.15,
    ) -> None:
        super().__init__()
        if num_q_heads <= 0 or num_kv_heads <= 0 or num_q_heads % num_kv_heads != 0:
            raise ValueError("num_q_heads must be divisible by num_kv_heads")
        self.num_q_heads = int(num_q_heads)
        self.num_kv_heads = int(num_kv_heads)
        self.q_per_kv = self.num_q_heads // self.num_kv_heads
        self.head_dim = int(head_dim)
        self.post_rank = int(post_rank)
        self.spectral_cap = float(spectral_cap)

        eye = torch.eye(self.head_dim, dtype=torch.float32).unsqueeze(0).repeat(self.num_kv_heads, 1, 1)
        if premix_alpha > 0.0:
            gen = torch.Generator(device="cpu").manual_seed(20260501)
            noise = torch.randn((self.num_kv_heads, self.head_dim, self.head_dim), generator=gen, dtype=torch.float32)
            noise = noise / math_sqrt_dim(self.head_dim)
            eye = eye + premix_alpha * noise
        self.q_premix = nn.Parameter(eye)
        self.post_a = nn.Parameter(torch.randn(self.num_q_heads, self.post_rank, dtype=torch.float32) * 0.02)
        self.post_b = nn.Parameter(torch.zeros(self.num_q_heads, self.post_rank, dtype=torch.float32))

    def clip_spectral_(self) -> Tuple[float, float]:
        return (
            _clip_premix_spectral_(self.q_premix, self.head_dim, self.spectral_cap),
            _clip_postmix_spectral_(self.post_a, self.post_b, self.spectral_cap),
        )

    def apply_q_premix_interleaved(self, q_gate_flat: torch.Tensor) -> Tuple[torch.Tensor, torch.Tensor]:
        """Splits interleaved `[..., H_q * 2 * d]` into `(q_premixed, untouched_gate)`."""
        qg = q_gate_flat.view(*q_gate_flat.shape[:-1], self.num_q_heads, 2 * self.head_dim)
        q_raw, gate = torch.chunk(qg, 2, dim=-1)
        q_grp = q_raw.view(*q_raw.shape[:-2], self.num_kv_heads, self.q_per_kv, self.head_dim)
        pre = self.q_premix.to(dtype=q_grp.dtype, device=q_grp.device)
        q_pre = torch.einsum("...ghd,gde->...ghe", q_grp, pre).reshape_as(q_raw)
        return q_pre, gate

    def postmix_matrix(self, dtype: torch.dtype = torch.float64, device: Optional[torch.device] = None) -> torch.Tensor:
        dev = device or self.post_a.device
        eye = torch.eye(self.num_q_heads, dtype=dtype, device=dev)
        return eye + self.post_b.to(dtype=dtype, device=dev) @ self.post_a.to(dtype=dtype, device=dev).t()

    def apply_postmix_after_gate(self, gated_attn_heads: torch.Tensor) -> torch.Tensor:
        """Applies Linear Postmix AFTER `attn * sigmoid(gate)` and BEFORE `o_proj`."""
        m = self.postmix_matrix(dtype=gated_attn_heads.dtype, device=gated_attn_heads.device)
        return torch.einsum("oh,...hd->...od", m, gated_attn_heads)

    @torch.no_grad()
    def absorb_into_q_and_o(
        self,
        w_q_gate: torch.Tensor,
        w_o: torch.Tensor,
        b_q_gate: Optional[torch.Tensor] = None,
    ) -> Tuple[torch.Tensor, Optional[torch.Tensor], torch.Tensor]:
        """Exact FP64 absorption into interleaved `q_proj` (`W_q_gate` query rows only) & `W_o`."""
        hq, d = self.num_q_heads, self.head_dim
        wq64 = w_q_gate.to(torch.float64).clone()
        bq64 = b_q_gate.to(torch.float64).clone() if b_q_gate is not None else None
        pre64 = self.q_premix.detach().to(dtype=torch.float64, device=wq64.device)

        for head in range(hq):
            g = head // self.q_per_kv
            p_g = pre64[g]
            sl = slice(head * 2 * d, head * 2 * d + d)
            wq64[sl, :] = p_g.t() @ wq64[sl, :]
            if bq64 is not None:
                bq64[sl] = bq64[sl] @ p_g

        wo64 = w_o.to(torch.float64).view(w_o.shape[0], hq, d)
        m64 = self.postmix_matrix(dtype=torch.float64, device=wo64.device)
        wo_abs = torch.einsum("ohd,hi->oid", wo64, m64).reshape(w_o.shape)
        return (
            wq64.to(w_q_gate.dtype),
            bq64.to(b_q_gate.dtype) if bq64 is not None else None,
            wo_abs.to(w_o.dtype),
        )


def clip_shift_max_localize(bound: np.ndarray, chunk_offsets: Sequence[int], chunk_size: int) -> np.ndarray:
    """FlashMask-3 Theorem 1 zero-communication CP bound localization."""
    arr = np.asarray(bound, dtype=np.int32)
    if not chunk_offsets or chunk_size <= 0:
        return np.zeros_like(arr)
    c = int(chunk_size)
    best = np.zeros_like(arr)
    for i, oi in enumerate(chunk_offsets):
        li = np.clip(arr - int(oi), 0, c)
        shifted = np.where(li > 0, li + i * c, 0)
        best = np.maximum(best, shifted)
    return best


@dataclass
class FlashMask3FourVec:
    seq_q: int
    seq_k: int
    lts: np.ndarray
    lte: np.ndarray
    uts: np.ndarray
    ute: np.ndarray

    @property
    def memory_bytes(self) -> int:
        return int(4 * self.seq_k * 4)

    @property
    def dense_fp16_bytes(self) -> int:
        return int(self.seq_q * self.seq_k * 2)

    @classmethod
    def share_question(cls, prefix_len: int, branch_lens: Sequence[int]) -> "FlashMask3FourVec":
        total = int(prefix_len + sum(branch_lens))
        lts = np.full(total, total, dtype=np.int32)
        lte = np.full(total, total, dtype=np.int32)
        uts = np.zeros(total, dtype=np.int32)
        ute = np.arange(total, dtype=np.int32)
        offset = int(prefix_len)
        for blen in branch_lens:
            end = offset + int(blen)
            lts[offset:end] = end
            offset = end
        return cls(total, total, lts, lte, uts, ute)

    @classmethod
    def global_sliding_window(
        cls,
        global_prefix_len: int,
        num_frames: int,
        tokens_per_frame: int,
        half_window_frames: int,
    ) -> "FlashMask3FourVec":
        g = int(global_prefix_len)
        total = g + int(num_frames) * int(tokens_per_frame)
        lts = np.full(total, total, dtype=np.int32)
        lte = np.full(total, total, dtype=np.int32)
        uts = np.full(total, g, dtype=np.int32)
        ute = np.full(total, g, dtype=np.int32)
        for f in range(int(num_frames)):
            k_start = g + f * tokens_per_frame
            k_end = k_start + tokens_per_frame
            win_lo = g + max(0, f - half_window_frames) * tokens_per_frame
            win_hi = g + min(num_frames, f + half_window_frames + 1) * tokens_per_frame
            uts[k_start:k_end] = g
            ute[k_start:k_end] = win_lo
            lts[k_start:k_end] = win_hi
        return cls(total, total, lts, lte, uts, ute)

    def to_dense_bool_mask(self) -> np.ndarray:
        """Returns boolean visibility mask (`True` = allowed to attend, shape `[seq_q, seq_k]`)."""
        q = np.arange(self.seq_q, dtype=np.int32)[:, None]
        lower_masked = (self.lts[None, :] <= q) & (q < self.lte[None, :])
        upper_masked = (self.uts[None, :] <= q) & (q < self.ute[None, :])
        return ~(lower_masked | upper_masked)

    def active_pair_count(self) -> int:
        n_q = self.seq_q
        ls = np.clip(self.lts, 0, n_q)
        le = np.clip(self.lte, 0, n_q)
        us = np.clip(self.uts, 0, n_q)
        ue = np.clip(self.ute, 0, n_q)
        l_len = np.maximum(0, le - ls)
        u_len = np.maximum(0, ue - us)
        ov = np.where((l_len > 0) & (u_len > 0), np.maximum(0, np.minimum(le, ue) - np.maximum(ls, us)), 0)
        masked = l_len + u_len - ov
        return int(np.sum(np.maximum(0, n_q - masked)))

    def tile_skip_stats(self, block_q: int = 128, block_k: int = 128) -> Tuple[int, int, int]:
        skip = unmasked = partial = 0
        for q0 in range(0, self.seq_q, block_q):
            q1 = min(self.seq_q, q0 + block_q)
            for k0 in range(0, self.seq_k, block_k):
                k1 = min(self.seq_k, k0 + block_k)
                ls = self.lts[k0:k1]
                le = self.lte[k0:k1]
                us = self.uts[k0:k1]
                ue = self.ute[k0:k1]
                la = ls < le
                ua = us < ue
                lk_cov = la & (ls <= q0) & (q1 <= le)
                uk_cov = ua & (us <= q0) & (q1 <= ue)
                union_cov = (la & ua & (us <= q0) & (q1 <= le) & (ls <= ue)) | (
                    la & ua & (ls <= q0) & (q1 <= ue) & (us <= le)
                )
                if np.all(lk_cov | uk_cov | union_cov):
                    skip += 1
                else:
                    l_disj = (~la) | (le <= q0) | (ls >= q1)
                    u_disj = (~ua) | (ue <= q0) | (us >= q1)
                    if np.all(l_disj & u_disj):
                        unmasked += 1
                    else:
                        partial += 1
        return skip, unmasked, partial

    def localize_for_rank(self, chunk_offsets: Sequence[int], chunk_size: int) -> "FlashMask3FourVec":
        return FlashMask3FourVec(
            seq_q=len(chunk_offsets) * chunk_size,
            seq_k=self.seq_k,
            lts=clip_shift_max_localize(self.lts, chunk_offsets, chunk_size),
            lte=clip_shift_max_localize(self.lte, chunk_offsets, chunk_size),
            uts=clip_shift_max_localize(self.uts, chunk_offsets, chunk_size),
            ute=clip_shift_max_localize(self.ute, chunk_offsets, chunk_size),
        )

    def make_flex_mask_mod(self, device: Optional[torch.device] = None) -> Callable:
        """Returns a PyTorch `flex_attention` compatible `mask_mod(b, h, q_idx, kv_idx)` backed by O(N) 4-vec."""
        dev = device or torch.device("cpu")
        lts_t = torch.from_numpy(self.lts).to(device=dev)
        lte_t = torch.from_numpy(self.lte).to(device=dev)
        uts_t = torch.from_numpy(self.uts).to(device=dev)
        ute_t = torch.from_numpy(self.ute).to(device=dev)

        def mask_mod(_b, _h, q_idx, kv_idx):
            l_m = (lts_t[kv_idx] <= q_idx) & (q_idx < lte_t[kv_idx])
            u_m = (uts_t[kv_idx] <= q_idx) & (q_idx < ute_t[kv_idx])
            return ~(l_m | u_m)

        return mask_mod
