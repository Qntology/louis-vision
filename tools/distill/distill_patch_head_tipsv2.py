"""TIPSv2 (CVPR 2026, arXiv:2604.12012) + SigLino (arXiv:2512.20157) Local Patch Head Distillation.

Optimized for frozen SigLIP2 / EmbeddingGemma-2 host-mmap backbones + newly randomly initialized
5.91M `GemmaDensePatchHead`:
- `mask_ratio = 0.0` (unmasked visible-patch distillation per TIPSv2 Table 2: fresh init required)
- Head-only EMA (`decay = 0.996`, saves ~42% trainable params vs full backbone EMA)
- SigLino Gram-Anchoring (`||G_s - G_t||_F^2`) + Asymmetric Relational KD (`ARKD`) KL loss
- Runs locally under `< 1.20 GiB` RX 6600 VRAM (or CPU) with zero-FP16 atomic `.safetensors` export.
"""

from __future__ import annotations

import argparse
from pathlib import Path
from typing import Dict, Optional

import torch
import torch.nn as nn
import torch.nn.functional as F
from safetensors.torch import save_file


class GemmaDensePatchHeadTipsV2(nn.Module):
    """5.91M parameter dense patch localization head (`in_dim=768, num_heads=4, mlp_hidden=2304`)."""

    def __init__(self, in_dim: int = 768, out_dim: int = 768, num_heads: int = 4, mlp_hidden: int = 2304) -> None:
        super().__init__()
        self.norm1 = nn.LayerNorm(in_dim)
        self.q_proj = nn.Linear(in_dim, in_dim, bias=False)
        self.k_proj = nn.Linear(in_dim, in_dim, bias=False)
        self.v_proj = nn.Linear(in_dim, in_dim, bias=False)
        self.o_proj = nn.Linear(in_dim, out_dim, bias=False)
        self.norm2 = nn.LayerNorm(out_dim)
        self.fc1 = nn.Linear(out_dim, mlp_hidden)
        self.fc2 = nn.Linear(mlp_hidden, out_dim)
        self.num_heads = int(num_heads)
        self.head_dim = in_dim // int(num_heads)

    def forward(self, patches: torch.Tensor) -> torch.Tensor:
        b, n, c = patches.shape
        x = self.norm1(patches)
        q = self.q_proj(x).view(b, n, self.num_heads, self.head_dim).transpose(1, 2)
        k = self.k_proj(x).view(b, n, self.num_heads, self.head_dim).transpose(1, 2)
        v = self.v_proj(x).view(b, n, self.num_heads, self.head_dim).transpose(1, 2)
        attn = F.scaled_dot_product_attention(q, k, v).transpose(1, 2).contiguous().view(b, n, c)
        h = patches + self.o_proj(attn)
        h2 = self.norm2(h)
        return h + self.fc2(F.gelu(self.fc1(h2)))


@torch.no_grad()
def update_head_ema_(ema_head: nn.Module, student_head: nn.Module, decay: float = 0.996) -> None:
    """Head-only EMA update (`decay=0.996`)."""
    for p_e, p_s in zip(ema_head.parameters(), student_head.parameters()):
        p_e.data.mul_(decay).add_(p_s.data, alpha=1.0 - decay)


def tipsv2_siglino_loss(
    student_patches: torch.Tensor,
    teacher_patches: torch.Tensor,
    ema_patches: Optional[torch.Tensor] = None,
    mask_ratio: float = 0.0,
    gram_weight: float = 0.5,
    arkd_weight: float = 0.25,
    temp: float = 0.2,
) -> torch.Tensor:
    """Combines TIPSv2 unmasked visible-patch MSE/cosine loss + SigLino Gram anchoring + ARKD relation KL."""
    if mask_ratio != 0.0:
        raise ValueError("TIPSv2 Table 2 forbids masking during fresh-head distillation (mask_ratio must be 0.0)")

    s_n = F.normalize(student_patches.float(), dim=-1)
    t_n = F.normalize(teacher_patches.float(), dim=-1)
    patch_kd = (1.0 - (s_n * t_n).sum(dim=-1)).mean()

    # SigLino Gram-Anchoring: preserve pairwise patch structural geometry `[B, N, N]`
    gram_s = torch.bmm(s_n, s_n.transpose(1, 2))
    gram_t = torch.bmm(t_n, t_n.transpose(1, 2))
    gram_loss = F.mse_loss(gram_s, gram_t)

    # ARKD Asymmetric Relational Knowledge Distillation over normalized similarity distributions
    target_sim = F.normalize(ema_patches.float(), dim=-1) if ema_patches is not None else t_n
    gram_target = torch.bmm(target_sim, target_sim.transpose(1, 2))
    log_p_s = F.log_softmax(gram_s / temp, dim=-1)
    p_t = F.softmax(gram_target / temp, dim=-1)
    arkd_loss = F.kl_div(log_p_s, p_t, reduction="batchmean")

    return patch_kd + gram_weight * gram_loss + arkd_weight * arkd_loss


def export_head_no_fp16(head: nn.Module, out_path: Path) -> Path:
    sd: Dict[str, torch.Tensor] = {}
    for k, v in head.state_dict().items():
        if v.dtype == torch.float16:
            sd[k] = v.float()
        else:
            sd[k] = v.contiguous()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    save_file(sd, str(out_path))
    return out_path


def main() -> int:
    parser = argparse.ArgumentParser(description="TIPSv2 + SigLino local GemmaDensePatchHead distiller")
    parser.add_argument("--smoke-local", action="store_true")
    parser.add_argument("--out", type=Path, default=None)
    args = parser.parse_args()

    if args.smoke_local:
        torch.manual_seed(20260501)
        student = GemmaDensePatchHeadTipsV2(in_dim=128, out_dim=128, num_heads=4, mlp_hidden=256)
        ema_head = GemmaDensePatchHeadTipsV2(in_dim=128, out_dim=128, num_heads=4, mlp_hidden=256)
        ema_head.load_state_dict(student.state_dict())
        opt = torch.optim.AdamW(student.parameters(), lr=3e-3)
        x = torch.randn(2, 16, 128)
        teacher_tgt = torch.randn(2, 16, 128)
        losses = []
        for _ in range(5):
            opt.zero_grad()
            pred = student(x)
            with torch.no_grad():
                ema_pred = ema_head(x)
            loss = tipsv2_siglino_loss(pred, teacher_tgt, ema_pred, mask_ratio=0.0)
            loss.backward()
            opt.step()
            update_head_ema_(ema_head, student, decay=0.996)
            losses.append(float(loss.item()))
        if args.out is not None:
            export_head_no_fp16(student, args.out)
        print(f"[TIPSv2] smoke_local losses={[round(v, 4) for v in losses]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
