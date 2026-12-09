"""MultiAnimate Identifier Bank, LayerAnimate Trajectory Control, Dual-Mode 3D-M RoPE Scheduler,
and GDG2 Unit-RMS Q8_0 (`1,636 B`/token) Slab Codec for Wan2.1-VACE-1.3B (`dim=1536`, `12` heads, `128` d_head).

Matches `crates/lv-core/src/wan_vace.rs` and `crates/lv-core/src/flashmask.rs` invariants strictly.
"""

from __future__ import annotations

import struct
from dataclasses import dataclass
from typing import Dict, List, Sequence, Tuple

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

WAN_DIM = 1536
WAN_HEAD_DIM = 128
WAN_ROPE_AXES_PAIRS: Tuple[int, int, int] = (22, 21, 21)  # 44 + 42 + 42 = 128 dims
WAN_TAP_Q8_BLOCKS = 48  # 1536 / 32
WAN_TAP_Q8_BYTES = 1632  # 48 * 34
WAN_TAP_BYTES = 1636  # 4 (f32 raw_rms) + 1632 (Q8_0)


class MultiAnimateIdentifierBank(nn.Module):
    """Tier-1 F32 protected Multi-Character Identifier Bank (`[num_chars, 1536]`) with FlashMask islands."""

    def __init__(self, num_chars: int = 8, embed_dim: int = WAN_DIM) -> None:
        super().__init__()
        if num_chars <= 0 or embed_dim <= 0:
            raise ValueError("num_chars and embed_dim must be positive")
        self.num_chars = int(num_chars)
        self.embed_dim = int(embed_dim)
        gen = torch.Generator(device="cpu").manual_seed(20260711)
        init = torch.randn((self.num_chars, self.embed_dim), generator=gen, dtype=torch.float32)
        init = F.normalize(init, p=2, dim=-1) * (1.0 / (self.embed_dim**0.5))
        self.identifier_weight_bank = nn.Parameter(init)

    def assign_slots(
        self,
        total_tokens: int,
        global_tokens: int,
        island_lengths: Sequence[int],
    ) -> Tuple[torch.Tensor, List[int]]:
        """Assigns character slot indices (`-1` = global shared, `0..K-1` = isolated character island)."""
        if global_tokens + sum(island_lengths) > total_tokens:
            raise ValueError("global_tokens + sum(island_lengths) exceeds total_tokens")
        slots = torch.full((total_tokens,), -1, dtype=torch.long)
        pos = int(global_tokens)
        for char_id, length in enumerate(island_lengths):
            if char_id >= self.num_chars:
                raise ValueError(f"char_id {char_id} exceeds num_chars={self.num_chars}")
            slots[pos : pos + int(length)] = char_id
            pos += int(length)
        return slots, [int(x) for x in island_lengths]

    def forward(self, slots: torch.Tensor) -> torch.Tensor:
        """Returns `[..., embed_dim]` identity conditioning (0 for global `-1` tokens)."""
        bank = self.identifier_weight_bank.float()
        safe = torch.where(slots >= 0, slots.clamp(0, self.num_chars - 1), torch.zeros_like(slots))
        emb = F.embedding(safe, bank)
        mask = (slots >= 0).unsqueeze(-1).to(emb.dtype)
        return emb * mask

    def orthogonal_separation_loss(self) -> torch.Tensor:
        """Promotes mutually orthogonal unit rows across character identities."""
        w = F.normalize(self.identifier_weight_bank.float(), p=2, dim=-1)
        gram = w @ w.t()
        eye = torch.eye(self.num_chars, dtype=torch.float32, device=gram.device)
        return torch.mean((gram - eye) ** 2)


class LayerAnimateTrajectoryMap(nn.Module):
    """Single-pass layerwise trajectory hint encoder avoiding `N` parallel ControlNet copies."""

    def __init__(self, num_layers: int = 4, coord_dim: int = 4, hidden_dim: int = WAN_DIM) -> None:
        super().__init__()
        self.num_layers = int(num_layers)
        self.coord_dim = int(coord_dim)
        self.hidden_dim = int(hidden_dim)
        self.traj_proj = nn.Sequential(
            nn.Linear(self.coord_dim, 256, bias=True),
            nn.SiLU(),
            nn.Linear(256, self.hidden_dim, bias=False),
        )
        self.layer_gate = nn.Parameter(torch.zeros(self.num_layers, dtype=torch.float32))

    def forward(self, trajectories: torch.Tensor) -> torch.Tensor:
        """Maps `[B, L, T, 4]` motion trajectories -> fused `[B, T, hidden_dim]` single-pass hint."""
        if trajectories.ndim != 4 or trajectories.shape[1] != self.num_layers or trajectories.shape[-1] != self.coord_dim:
            raise ValueError(
                f"Expected trajectories [B, {self.num_layers}, T, {self.coord_dim}], got {tuple(trajectories.shape)}"
            )
        encoded = self.traj_proj(trajectories.float())  # [B, L, T, D]
        weights = torch.softmax(self.layer_gate.float(), dim=0).view(1, self.num_layers, 1, 1)
        return (encoded * weights).sum(dim=1)


@dataclass(frozen=True)
class DualMode3dRopeScheduler:
    """Dual-Mode 3D-M RoPE (`t=22, h=21, w=21` pairs) preventing stride phase drift (`0.2878 rad`)."""

    theta: float = 10_000.0
    axes_pairs: Tuple[int, int, int] = WAN_ROPE_AXES_PAIRS

    def build_cos_sin(
        self,
        t_len: int,
        h_len: int,
        w_len: int,
        mode: str = "extrapolation_short",
        ntk_scale: float = 1.0,
        roi_origin: Tuple[int, int] = (0, 0),
    ) -> Tuple[torch.Tensor, torch.Tensor]:
        """Builds interleaved `(cos, sin)` `[t*h*w, 64]` tables for `extrapolation_short`, `roi_crop`, or `ya_rn_long`."""
        half_hd = sum(self.axes_pairs)
        eff_ntk = max(1.0, float(ntk_scale))
        if mode == "ya_rn_long" and eff_ntk <= 1.0:
            eff_ntk = 1.5

        inv_freqs: List[float] = []
        for pairs in self.axes_pairs:
            axis_dim = pairs * 2
            base = (
                self.theta * (eff_ntk ** (axis_dim / float(axis_dim - 2)))
                if (eff_ntk > 1.0 and axis_dim > 2)
                else self.theta
            )
            for i in range(pairs):
                inv_freqs.append(base ** (-(2.0 * i) / float(axis_dim)))
        inv_f = torch.tensor(inv_freqs, dtype=torch.float64)

        rows_cos = []
        rows_sin = []
        y0, x0 = int(roi_origin[0]), int(roi_origin[1])
        for ti in range(t_len):
            for hi in range(h_len):
                py = 2 * hi if mode == "extrapolation_short" else (y0 + hi)
                for wi in range(w_len):
                    px = 2 * wi if mode == "extrapolation_short" else (x0 + wi)
                    pos = torch.cat(
                        [
                            torch.full((self.axes_pairs[0],), float(ti), dtype=torch.float64),
                            torch.full((self.axes_pairs[1],), float(py), dtype=torch.float64),
                            torch.full((self.axes_pairs[2],), float(px), dtype=torch.float64),
                        ]
                    )
                    ang = pos * inv_f
                    rows_cos.append(torch.cos(ang).float())
                    rows_sin.append(torch.sin(ang).float())
        return torch.stack(rows_cos, dim=0), torch.stack(rows_sin, dim=0)


class Gdg2Wan1536SlabCodec:
    """Unit-RMS Q8_0 codec (`1,636 B`/token vs `3,072 B` BF16 -> `46.7%` / `46.875%` Q8 block savings)."""

    @staticmethod
    def encode_vector(vec: np.ndarray) -> Tuple[float, bytes]:
        v = np.asarray(vec, dtype=np.float32).reshape(-1)
        if v.size != WAN_DIM:
            raise ValueError(f"Expected {WAN_DIM} dims, got {v.size}")
        raw_rms = float(np.sqrt(np.mean(v.astype(np.float64) ** 2) + 1e-12))
        unit = v.astype(np.float64) / max(raw_rms, 1e-12)
        out = bytearray(WAN_TAP_Q8_BYTES)
        for b in range(WAN_TAP_Q8_BLOCKS):
            blk = unit[b * 32 : (b + 1) * 32]
            amax = float(np.max(np.abs(blk)))
            d = np.float16(amax / 127.0 if amax > 0.0 else 0.0)
            d_val = float(d)
            struct.pack_into("<e", out, b * 34, d)
            inv_d = (1.0 / d_val) if d_val > 0.0 else 0.0
            qs = np.clip(np.rint(blk * inv_d), -127, 127).astype(np.int8)
            out[b * 34 + 2 : (b + 1) * 34] = qs.tobytes()
        return raw_rms, bytes(out)

    @staticmethod
    def decode_vector(raw_rms: float, q8_bytes: bytes) -> np.ndarray:
        if len(q8_bytes) != WAN_TAP_Q8_BYTES:
            raise ValueError(f"Expected {WAN_TAP_Q8_BYTES} bytes, got {len(q8_bytes)}")
        out = np.empty(WAN_DIM, dtype=np.float32)
        for b in range(WAN_TAP_Q8_BLOCKS):
            off = b * 34
            d_val = float(struct.unpack_from("<e", q8_bytes, off)[0])
            qs = np.frombuffer(q8_bytes, dtype=np.int8, count=32, offset=off + 2).astype(np.float32)
            out[b * 32 : (b + 1) * 32] = qs * (d_val * float(raw_rms))
        return out
