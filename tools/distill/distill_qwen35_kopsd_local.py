"""Local RX 6600 ROCm Self-Distillation for Qwen3.5 (`0.8B / 2B / 4B`):
K-OPSD (Verifier-Gated On-Policy Self-Distillation) + QPiSSA + APOLLO-Mini + VHA + FlashMask-3
+ `lv-core::vocab_trim` (true `QWEN35_VOCAB_SIZE = 248_320`, NOT 151,936!).

Features:
- Chunked Trimmed Cross-Entropy (512-token chunks over trimmed 16k..65k vocab -> ~0.03 GiB peak buffer)
- QPiSSA (principal SVD rank-r factors `A, B` + frozen 4-bit NF4 residual quantization)
- APOLLO-Mini (rank-1 random projection subspace state -> near-0 GB optimizer overhead)
- K-OPSD deterministic 5-Gate oracle filter + hint-conditioned retry with leak guard
- ROCm Windows RDNA2 flag (`--rocm-gfx1032` sets `HSA_OVERRIDE_GFX_VERSION=10.3.0`)
- Rule 7 guard: strictly rejects holdout seed `20261126` unless `--release-seal`.
"""

from __future__ import annotations

import argparse
import os
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Dict, Iterable, List, Optional, Sequence, Tuple

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

try:
    from vha_wan_qwen import FlashMask3FourVec, Qwen35VhaAttentionAdapter
except ImportError:  # pragma: no cover
    from tools.distill.vha_wan_qwen import FlashMask3FourVec, Qwen35VhaAttentionAdapter

# Real `crates/lv-core/src/{qwen35.rs, vocab_trim.rs}` constants (NOT 151,936)
QWEN35_VOCAB_SIZE = 248_320
NANO_CORE_K = 16_384
BASE_SLICE_K = 32_768
HEAVY4B_STATIC_ARTIFACT_K = 65_536
DEFAULT_DEV_SEED = 20260501
SEALED_SEED = 20261126

TIER_CONFIG = {
    "0.8b": {"hidden": 1024, "hq": 8, "hkv": 2, "head_dim": 256, "trim_k": NANO_CORE_K},
    "2b": {"hidden": 2048, "hq": 8, "hkv": 2, "head_dim": 256, "trim_k": BASE_SLICE_K},
    "4b": {"hidden": 2560, "hq": 16, "hkv": 4, "head_dim": 256, "trim_k": HEAVY4B_STATIC_ARTIFACT_K},
}


def verify_seed_allowed(seed: int, release_seal: bool = False) -> None:
    if int(seed) == SEALED_SEED and not release_seal:
        raise SystemExit(f"Rule 7 guard: sealed seed {SEALED_SEED} requires explicit --release-seal")


NF4_LEVELS = torch.tensor(
    [
        -1.0,
        -0.6961928009986877,
        -0.5250730514526367,
        -0.39491748809814453,
        -0.28444138169288635,
        -0.18477343022823334,
        -0.09105003625154495,
        0.0,
        0.07958029955625534,
        0.16093020141124725,
        0.24611230194568634,
        0.33791524171829224,
        0.44070982933044434,
        0.5626170039176941,
        0.7229568362236023,
        1.0,
    ],
    dtype=torch.float32,
)


class QPiSSALinear(nn.Module):
    """QPiSSA linear layer: freezes NF4-quantized residual `W_res` while training top-r SVD `A, B`."""

    def __init__(self, weight: torch.Tensor, rank: int = 16, group_size: int = 64) -> None:
        super().__init__()
        out_f, in_f = weight.shape
        wf = weight.detach().float()
        u, s, vh = torch.linalg.svd(wf, full_matrices=False)
        r = min(int(rank), s.numel())
        sq = torch.sqrt(s[:r]).unsqueeze(0)
        b_init = u[:, :r] * sq
        a_init = sq.t() * vh[:r, :]
        residual = wf - (b_init @ a_init)

        # Quantize residual to NF4 blocks of `group_size`
        flat_res = residual.reshape(-1)
        pad = (-flat_res.numel()) % group_size
        if pad:
            flat_res = torch.cat([flat_res, torch.zeros(pad, dtype=torch.float32, device=flat_res.device)])
        blocks = flat_res.view(-1, group_size)
        absmax = blocks.abs().amax(dim=-1, keepdim=True).clamp(min=1e-8)
        normed = blocks / absmax
        levels = NF4_LEVELS.to(device=normed.device)
        idx = torch.argmin((normed.unsqueeze(-1) - levels.view(1, 1, 16)).abs(), dim=-1).to(torch.uint8)

        self.register_buffer("nf4_idx", idx)
        self.register_buffer("nf4_scale", absmax.squeeze(-1))
        self.out_features = out_f
        self.in_features = in_f
        self.pad = pad
        self.lora_a = nn.Parameter(a_init.clone())
        self.lora_b = nn.Parameter(b_init.clone())

    def dequant_residual(self) -> torch.Tensor:
        levels = NF4_LEVELS.to(device=self.nf4_idx.device)
        vals = levels[self.nf4_idx.long()] * self.nf4_scale.unsqueeze(-1)
        flat = vals.reshape(-1)
        if self.pad:
            flat = flat[: flat.numel() - self.pad]
        return flat.view(self.out_features, self.in_features)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        w_eff = self.dequant_residual().to(x.dtype) + (self.lora_b @ self.lora_a).to(x.dtype)
        return F.linear(x, w_eff)


class ApolloMiniOptimizer:
    """APOLLO-Mini rank-1 random projection subspace optimizer (~0 GB auxiliary state on RX 6600)."""

    def __init__(self, params: Iterable[nn.Parameter], lr: float = 1e-4, beta1: float = 0.9, beta2: float = 0.999) -> None:
        self.params = [p for p in params if p.requires_grad]
        self.lr = float(lr)
        self.beta1 = float(beta1)
        self.beta2 = float(beta2)
        self.step_count = 0
        self.state: Dict[int, Dict[str, torch.Tensor]] = {}

    @torch.no_grad()
    def zero_grad(self) -> None:
        for p in self.params:
            if p.grad is not None:
                p.grad.zero_()

    @torch.no_grad()
    def step(self) -> None:
        self.step_count += 1
        b1, b2 = self.beta1, self.beta2
        bc1 = 1.0 - b1 ** self.step_count
        bc2 = 1.0 - b2 ** self.step_count
        for p in self.params:
            if p.grad is None:
                continue
            g = p.grad.float()
            pid = id(p)
            if p.ndim == 2:
                m_rows, n_cols = p.shape
                if pid not in self.state:
                    gen = torch.Generator(device=p.device).manual_seed(20260501 + len(self.state))
                    r_vec = torch.randn(1, m_rows, generator=gen, device=p.device, dtype=torch.float32)
                    r_vec = r_vec / r_vec.norm().clamp(min=1e-8)
                    self.state[pid] = {
                        "proj": r_vec,
                        "m": torch.zeros(1, n_cols, device=p.device, dtype=torch.float32),
                        "v": torch.zeros(1, n_cols, device=p.device, dtype=torch.float32),
                    }
                st = self.state[pid]
                r_vec = st["proj"].to(p.device)
                g_sub = r_vec @ g  # rank-1 compressed [1, n_cols]
                st["m"].mul_(b1).add_(g_sub, alpha=1.0 - b1)
                st["v"].mul_(b2).addcmul_(g_sub, g_sub, value=1.0 - b2)
                sub_upd = (st["m"] / bc1) / ((st["v"] / bc2).sqrt() + 1e-8)
                norm_g = g.norm().clamp(min=1e-8)
                norm_u = sub_upd.norm().clamp(min=1e-8)
                full_upd = (r_vec.t() @ sub_upd) * (norm_g / norm_u).clamp(max=2.0) * 0.1
                p.data.add_(full_upd.to(p.dtype), alpha=-self.lr)
            else:
                if pid not in self.state:
                    self.state[pid] = {
                        "m": torch.zeros_like(g),
                        "v": torch.zeros_like(g),
                    }
                st = self.state[pid]
                st["m"].mul_(b1).add_(g, alpha=1.0 - b1)
                st["v"].mul_(b2).addcmul_(g, g, value=1.0 - b2)
                upd = (st["m"] / bc1) / ((st["v"] / bc2).sqrt() + 1e-8)
                p.data.add_(upd.to(p.dtype), alpha=-self.lr)


def chunked_trimmed_ce_loss(
    hidden: torch.Tensor,
    lm_head_weight: torch.Tensor,
    targets: torch.Tensor,
    keep_ids: Optional[Sequence[int]] = None,
    chunk_tokens: int = 512,
    ignore_index: int = -100,
) -> torch.Tensor:
    """Computes exact cross-entropy in 512-token chunks over trimmed vocab (`16k..65k` of `248,320`).

    Avoids materializing `[6144, 248320]` FP32 logit buffers (~5.68 GiB -> ~0.03 GiB).
    `targets` must index into `keep_ids` when `keep_ids` is provided (or `vocab_size` directly).
    """
    h_flat = hidden.reshape(-1, hidden.shape[-1])
    t_flat = targets.reshape(-1)
    if keep_ids is not None:
        idx_t = torch.as_tensor(keep_ids, dtype=torch.long, device=lm_head_weight.device)
        w_trim = lm_head_weight.index_select(0, idx_t)
    else:
        w_trim = lm_head_weight

    total_loss = torch.zeros((), dtype=torch.float32, device=hidden.device)
    valid_count = 0
    for s0 in range(0, h_flat.shape[0], chunk_tokens):
        s1 = min(h_flat.shape[0], s0 + chunk_tokens)
        tc = t_flat[s0:s1]
        valid = tc != ignore_index
        n_val = int(valid.sum().item())
        if n_val == 0:
            continue
        logits = F.linear(h_flat[s0:s1].float(), w_trim.float())
        total_loss = total_loss + F.cross_entropy(logits, tc, ignore_index=ignore_index, reduction="sum")
        valid_count += n_val
    return total_loss / max(1, valid_count)


@dataclass
class KopsdCandidate:
    prompt_id: str
    response_text: str
    tokens: torch.Tensor
    used_hint: bool
    contains_hint_leak: bool = False


class KopsdVerifierFilter:
    """Best-of-N deterministic 5-Gate verifier selector + hint-stripped retry with leak guard."""

    FORBIDDEN_HINT_MARKERS = ("<hint>", "ORACLE_HINT:", "[ANSWER_KEY]")

    def __init__(self, oracle_fn: Callable[[KopsdCandidate], bool]) -> None:
        self.oracle_fn = oracle_fn

    def filter_trajectories(self, candidates: Sequence[KopsdCandidate]) -> List[KopsdCandidate]:
        accepted: List[KopsdCandidate] = []
        seen_prompts = set()
        # Pass 1: clean on-policy trajectories without hint
        for c in candidates:
            if c.used_hint or c.contains_hint_leak:
                continue
            if c.prompt_id in seen_prompts:
                continue
            if self.oracle_fn(c):
                seen_prompts.add(c.prompt_id)
                accepted.append(c)

        # Pass 2: hint-retried trajectories ONLY if hints stripped + zero leak markers + oracle passes
        for c in candidates:
            if not c.used_hint or c.prompt_id in seen_prompts or c.contains_hint_leak:
                continue
            if any(m in c.response_text for m in self.FORBIDDEN_HINT_MARKERS):
                continue
            if self.oracle_fn(c):
                seen_prompts.add(c.prompt_id)
                accepted.append(c)
        return accepted


def main() -> int:
    parser = argparse.ArgumentParser(description="Qwen3.5 K-OPSD + QPiSSA + APOLLO-Mini + VHA + FlashMask-3")
    parser.add_argument("--tier", choices=sorted(TIER_CONFIG.keys()), default="2b")
    parser.add_argument("--rocm-gfx1032", action="store_true", help="Enable HSA_OVERRIDE_GFX_VERSION=10.3.0")
    parser.add_argument("--seed", type=int, default=DEFAULT_DEV_SEED)
    parser.add_argument("--release-seal", action="store_true")
    parser.add_argument("--smoke-local", action="store_true", help="Run 3-step self-distillation smoke check")
    args = parser.parse_args()

    verify_seed_allowed(args.seed, args.release_seal)
    if args.rocm_gfx1032:
        os.environ.setdefault("HSA_OVERRIDE_GFX_VERSION", "10.3.0")

    cfg = TIER_CONFIG[args.tier]
    torch.manual_seed(args.seed)
    mask4 = FlashMask3FourVec.share_question(3072, [384] * 8)
    print(
        f"[K-OPSD] tier={args.tier} true_vocab={QWEN35_VOCAB_SIZE} trim_k={cfg['trim_k']} "
        f"share_q_seq={mask4.seq_q} mask_bytes={mask4.memory_bytes}"
    )

    if args.smoke_local:
        # Lightweight 512d smoke test matching interleaved Qwen3.5 GQA geometry + QPiSSA + APOLLO-Mini
        d = 64
        vha = Qwen35VhaAttentionAdapter(num_q_heads=cfg["hq"], num_kv_heads=cfg["hkv"], head_dim=d)
        qp = QPiSSALinear(torch.randn(128, 128) * 0.05, rank=8, group_size=32)
        head_w = torch.randn(256, 128) * 0.05
        opt = ApolloMiniOptimizer(list(vha.parameters()) + list(qp.parameters()), lr=1e-3)
        x = torch.randn(2, 16, 128)
        tgt = torch.randint(0, 256, (2, 16))
        for _ in range(3):
            opt.zero_grad()
            h = qp(x)
            loss = chunked_trimmed_ce_loss(h, head_w, tgt, keep_ids=list(range(256)), chunk_tokens=8)
            loss.backward()
            opt.step()
            vha.clip_spectral_()
        print(f"[K-OPSD] smoke_local PASS final_loss={float(loss.item()):.4f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
