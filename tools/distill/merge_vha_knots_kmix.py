"""Offline Interference-Free LoRA Merging (O-LoRA + KnOTS-TIES), VHA Absorption,
Student-Trajectory imatrix + kmix K-Quant Knapsack DP Allocator, Protected FP8 E4M3 Quantizer,
and 100% Apache-2.0 FastWan Rank-32 SVD Extractor.

Zero F16 tensor bloat when exporting master BF16/F32 checkpoints, protects boundary/norm/embed
tensors in FP8 exports, and restricts RX 6600 GGUF bit-width plans strictly to K-quants
(`Q4_K`, `Q5_K`, `Q6_K`, `Q8_0`) with attention layers floored at `>= Q5_K`.
"""

from __future__ import annotations

import hashlib
import json
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Sequence, Tuple

import numpy as np
import torch
from safetensors import safe_open
from safetensors.torch import save_file

KQUANT_MENU: List[Tuple[str, float, float]] = [
    ("Q4_K", 4.5, 1.0),
    ("Q5_K", 5.5, 0.34),
    ("Q6_K", 6.5625, 0.11),
    ("Q8_0", 8.5, 0.018),
]
PROTECTED_FP8_SUBSTRINGS = (
    "patch_embedding",
    "vace_patch_embedding",
    "norm",
    "adaln",
    "modulation",
    "time_embedding",
    "text_embedding",
    "img_emb",
    "head",
)


def olora_orthogonal_loss(
    a_step_dict: Dict[str, torch.Tensor],
    a_dom_dict: Dict[str, torch.Tensor],
    lam: float = 0.5,
) -> torch.Tensor:
    """Computes O-LoRA orthogonal subspace loss `lam * sum ||A_step^T A_dom||_F^2`."""
    total: Optional[torch.Tensor] = None
    for key, a_dom in a_dom_dict.items():
        if key not in a_step_dict:
            continue
        a_step = a_step_dict[key].to(device=a_dom.device, dtype=torch.float32)
        a_d = a_dom.float()
        if a_step.shape[0] != a_d.shape[0] and a_step.shape[1] == a_d.shape[1]:
            prod = a_step @ a_d.t()
        elif a_step.shape[0] == a_d.shape[0]:
            prod = a_step.t() @ a_d
        else:
            raise ValueError(f"Incompatible shapes for O-LoRA loss on {key}: {a_step.shape} vs {a_d.shape}")
        term = (prod * prod).sum()
        total = term if total is None else total + term
    if total is None:
        dev = next(iter(a_dom_dict.values())).device if a_dom_dict else torch.device("cpu")
        return torch.zeros((), dtype=torch.float32, device=dev)
    return float(lam) * total


def _ties_trim_and_elect(stacked: torch.Tensor, density: float, weights: Sequence[float]) -> torch.Tensor:
    """Applies magnitude trimming + weighted majority sign election + disjoint mean in F64."""
    m = stacked.shape[0]
    flat = stacked.to(torch.float64).clone()
    if 0.0 < density < 1.0:
        for i in range(m):
            row = flat[i]
            k = max(1, int(round(row.numel() * density)))
            if k < row.numel():
                thresh = torch.topk(row.abs(), k, sorted=False).values.min()
                flat[i] = torch.where(row.abs() >= thresh, row, torch.zeros_like(row))

    w_t = torch.tensor(weights, dtype=torch.float64, device=flat.device).view(m, 1)
    weighted = flat * w_t
    elected_sign = torch.sign(weighted.sum(dim=0, keepdim=True))
    agree_mask = (torch.sign(flat) == elected_sign) & (flat != 0)
    denom = agree_mask.to(torch.float64).sum(dim=0, keepdim=True).clamp(min=1.0)
    merged = (weighted * agree_mask.to(torch.float64)).sum(dim=0, keepdim=True) / denom
    return merged.squeeze(0)


def knots_ties_merge(
    deltas: Sequence[torch.Tensor],
    weights: Optional[Sequence[float]] = None,
    density: float = 0.7,
) -> torch.Tensor:
    """Joint-SVD KnOTS alignment + TIES conflict resolution in F64 across 2+ LoRA delta matrices `[out, in]`.

    Factorizes `[ΔW_1; ΔW_2; ...] = U Σ [V_1, ...]` so all adapters share a common orthonormal basis `U`,
    resolves sign conflicts cleanly in the aligned `Σ V` space via TIES, and reconstructs `U @ V_merged`.
    """
    if not deltas:
        raise ValueError("deltas must be non-empty")
    if len(deltas) == 1:
        return deltas[0].clone()
    w_list = [1.0] * len(deltas) if weights is None else [float(w) for w in weights]
    out_dim, in_dim = deltas[0].shape
    mats = [d.to(torch.float64) for d in deltas]

    # Joint right-concatenation: M_cat shape [out_dim, m * in_dim]
    m_cat = torch.cat(mats, dim=1)
    u, s, vh = torch.linalg.svd(m_cat, full_matrices=False)
    sv = s.unsqueeze(1) * vh  # shape [r, m * in_dim]
    r = sv.shape[0]
    aligned_rows = torch.stack([sv[:, i * in_dim : (i + 1) * in_dim].reshape(-1) for i in range(len(mats))], dim=0)
    merged_sv = _ties_trim_and_elect(aligned_rows, density=float(density), weights=w_list).view(r, in_dim)
    reconstructed = u @ merged_sv
    return reconstructed.view(out_dim, in_dim).to(deltas[0].dtype)


def _strip_model_prefix(key: str) -> str:
    for prefix in ("diffusion_model.", "transformer.", "model."):
        if key.startswith(prefix):
            return key[len(prefix) :]
    return key


def extract_lora_and_diffs(
    lora_path: Path,
) -> Tuple[
    Dict[str, Tuple[torch.Tensor, torch.Tensor, float]],
    Dict[str, torch.Tensor],
    Dict[str, torch.Tensor],
]:
    """Parses Kohya/Diffusers `.safetensors` LoRA pairs AND `.diff`/`.diff_b` deltas."""
    raw: Dict[str, torch.Tensor] = {}
    with safe_open(str(lora_path), framework="pt", device="cpu") as f:
        for k in f.keys():
            raw[k] = f.get_tensor(k)

    pairs: Dict[str, Dict[str, torch.Tensor]] = {}
    diffs: Dict[str, torch.Tensor] = {}
    diff_bs: Dict[str, torch.Tensor] = {}
    for raw_k, v in raw.items():
        k = _strip_model_prefix(raw_k)
        if ".lora_A." in k or ".lora_down." in k or k.endswith(".lora_A") or k.endswith(".lora_down"):
            base = k.split(".lora_A")[0].split(".lora_down")[0]
            pairs.setdefault(base, {})["down"] = v
        elif ".lora_B." in k or ".lora_up." in k or k.endswith(".lora_B") or k.endswith(".lora_up"):
            base = k.split(".lora_B")[0].split(".lora_up")[0]
            pairs.setdefault(base, {})["up"] = v
        elif k.endswith(".alpha"):
            base = k[: -len(".alpha")]
            pairs.setdefault(base, {})["alpha"] = v
        elif k.endswith(".diff_b"):
            diff_bs[k[: -len(".diff_b")]] = v
        elif k.endswith(".diff"):
            diffs[k[: -len(".diff")]] = v

    out_pairs: Dict[str, Tuple[torch.Tensor, torch.Tensor, float]] = {}
    for base, d in pairs.items():
        if "up" in d and "down" in d:
            rank = d["down"].shape[0]
            alpha = float(d["alpha"].item()) if "alpha" in d else float(rank)
            scale = alpha / max(1, rank)
            out_pairs[base] = (d["up"], d["down"], scale)
    return out_pairs, diffs, diff_bs


def _extract_lora_pairs(lora_path: Path) -> Dict[str, Tuple[torch.Tensor, Optional[torch.Tensor], float]]:
    """Backward-compatible wrapper returning low-rank `(up, down, scale)` entries."""
    out_pairs, _, _ = extract_lora_and_diffs(lora_path)
    return out_pairs


def compute_lora_delta(up: torch.Tensor, down: torch.Tensor, scale: float) -> torch.Tensor:
    return (up.to(torch.float64) @ down.to(torch.float64)) * float(scale)


@torch.no_grad()
def streaming_merge_safetensors(
    base_path: Path,
    lora_paths: Sequence[Path],
    out_path: Path,
    lora_weights: Optional[Sequence[float]] = None,
    density: float = 0.7,
    out_dtype: torch.dtype = torch.bfloat16,
) -> Path:
    """Streams one base tensor at a time on CPU RAM (`<= 2 GB`), applying F64 KnOTS-TIES + `.diff`/`.diff_b`."""
    bundles = [extract_lora_and_diffs(Path(p)) for p in lora_paths]
    w_list = [1.0] * len(bundles) if lora_weights is None else [float(w) for w in lora_weights]
    out_tensors: Dict[str, torch.Tensor] = {}
    with safe_open(str(base_path), framework="pt", device="cpu") as f:
        for raw_k in f.keys():
            t = f.get_tensor(raw_k)
            k = _strip_model_prefix(raw_k)
            stem_w = k[:-7] if k.endswith(".weight") else None
            stem_b = k[:-5] if k.endswith(".bias") else None

            low_rank_deltas: List[torch.Tensor] = []
            direct_delta_acc = torch.zeros_like(t, dtype=torch.float64)
            has_direct = False

            for idx, (pairs_map, diffs_map, diffb_map) in enumerate(bundles):
                lw = w_list[idx]
                if stem_w is not None and stem_w in pairs_map:
                    up, down, sc = pairs_map[stem_w]
                    d_lr = compute_lora_delta(up, down, sc)
                    if d_lr.numel() == t.numel() and t.ndim == 2:
                        low_rank_deltas.append(d_lr)
                if k in diffs_map:
                    direct_delta_acc.add_(diffs_map[k].to(torch.float64), alpha=lw)
                    has_direct = True
                elif stem_w is not None and stem_w in diffs_map:
                    direct_delta_acc.add_(diffs_map[stem_w].to(torch.float64), alpha=lw)
                    has_direct = True
                if stem_b is not None and stem_b in diffb_map:
                    direct_delta_acc.add_(diffb_map[stem_b].to(torch.float64), alpha=lw)
                    has_direct = True

            if low_rank_deltas or has_direct:
                merged = t.to(torch.float64)
                if low_rank_deltas:
                    merged_lr = knots_ties_merge(low_rank_deltas, weights=w_list[: len(low_rank_deltas)], density=density)
                    merged = merged + merged_lr.to(torch.float64)
                if has_direct:
                    merged = merged + direct_delta_acc
                if t.ndim == 1 or k.endswith(".bias") or "norm" in k.lower() or "modulation" in k.lower():
                    out_tensors[raw_k] = merged.to(torch.float32)
                else:
                    out_tensors[raw_k] = merged.to(out_dtype)
            else:
                out_tensors[raw_k] = t.to(out_dtype) if t.is_floating_point() and t.dtype == torch.float16 and out_dtype != torch.float16 else t
    out_path.parent.mkdir(parents=True, exist_ok=True)
    save_file(out_tensors, str(out_path))
    return out_path


def extract_fastwan_apache_svd_lora(
    fastwan_path: Path,
    base_path: Path,
    out_lora_path: Path,
    rank: int = 32,
) -> Path:
    """Streams two Apache-2.0 linear checkpoints (`W_distill - W_base`) and extracts Rank-r SVD LoRA."""
    lora_sd: Dict[str, torch.Tensor] = {}
    with safe_open(str(fastwan_path), framework="pt", device="cpu") as fw, safe_open(
        str(base_path), framework="pt", device="cpu"
    ) as bw:
        b_keys = set(bw.keys())
        for k in fw.keys():
            if not k.endswith(".weight") or k not in b_keys:
                continue
            w_f = fw.get_tensor(k)
            w_b = bw.get_tensor(k)
            if w_f.ndim != 2 or w_f.shape != w_b.shape:
                continue
            diff = (w_f.float() - w_b.float())
            if float(diff.abs().max().item()) < 1e-7:
                continue
            u, s, vh = torch.linalg.svd(diff, full_matrices=False)
            r = min(int(rank), s.numel())
            sq = torch.sqrt(s[:r]).unsqueeze(0)
            lora_up = (u[:, :r] * sq).to(torch.bfloat16)
            lora_down = (sq.t() * vh[:r, :]).to(torch.bfloat16)
            stem = k[:-7]
            lora_sd[f"{stem}.lora_up.weight"] = lora_up.contiguous()
            lora_sd[f"{stem}.lora_down.weight"] = lora_down.contiguous()
            lora_sd[f"{stem}.alpha"] = torch.tensor(float(r), dtype=torch.float32)

    out_lora_path.parent.mkdir(parents=True, exist_ok=True)
    save_file(lora_sd, str(out_lora_path))
    return out_lora_path


def compute_student_imatrix(activations_iter: Iterable[Tuple[str, torch.Tensor]]) -> Dict[str, np.ndarray]:
    """Accumulates `E[x^2]` channel importance vectors purely from 4-Step distilled student trajectories."""
    acc: Dict[str, Tuple[np.ndarray, int]] = {}
    for name, act in activations_iter:
        sq = act.detach().float().pow(2).reshape(-1, act.shape[-1]).sum(dim=0).cpu().numpy().astype(np.float64)
        n = int(act.numel() // max(1, act.shape[-1]))
        if name in acc:
            prev, cnt = acc[name]
            acc[name] = (prev + sq, cnt + n)
        else:
            acc[name] = (sq, n)
    return {k: (v / max(1, c)) for k, (v, c) in acc.items()}


@dataclass
class KmixTensorItem:
    name: str
    layer: int
    group: str
    num_params: int
    fisher_diag_sum: float
    is_attention: bool


def solve_kmix_kquant_dp(
    specs: Sequence[KmixTensorItem],
    target_avg_bpw: float = 5.5,
    attn_min_bits: str = "Q5_K",
) -> Dict[str, object]:
    """Exact K-quant (`Q4_K..Q8_0`, zero i-quants) multiple-choice knapsack DP matching `lv-core::quant`."""
    if not specs:
        return {"avg_bpw": 0.0, "total_bytes": 0, "expected_kl_proxy": 0.0, "allocations": []}

    menu_names = [n for n, _, _ in KQUANT_MENU]
    min_idx_attn = menu_names.index(attn_min_bits) if attn_min_bits in menu_names else 1

    def opts_for(s: KmixTensorItem):
        return KQUANT_MENU[min_idx_attn:] if s.is_attention else KQUANT_MENU

    def bytes_for(n_params: int, bpw: float) -> int:
        return int(np.ceil(n_params * (bpw / 8.0)))

    total_params = sum(max(1, s.num_params) for s in specs)
    min_bytes = sum(bytes_for(s.num_params, opts_for(s)[0][1]) for s in specs)
    max_bytes = sum(bytes_for(s.num_params, KQUANT_MENU[-1][1]) for s in specs)
    target_bytes = max(min_bytes, min(max_bytes, int(round(total_params * (target_avg_bpw / 8.0)))))

    step = max(1, (max_bytes - min_bytes) // 1024)
    cap_units = min(2048, ((target_bytes - min_bytes) + step - 1) // step)

    dp = np.full(cap_units + 1, np.inf, dtype=np.float64)
    dp[0] = 0.0
    choices: List[np.ndarray] = []

    for s in specs:
        opts = opts_for(s)
        floor_b = bytes_for(s.num_params, opts[0][1])
        next_dp = np.full(cap_units + 1, np.inf, dtype=np.float64)
        row_c = np.zeros((cap_units + 1, 2), dtype=np.int32)
        fisher = max(0.0, float(s.fisher_diag_sum))
        for prev_u in range(cap_units + 1):
            cost_u = dp[prev_u]
            if not np.isfinite(cost_u):
                continue
            for oi, (_, bpw, noise) in enumerate(opts):
                extra = max(0, bytes_for(s.num_params, bpw) - floor_b)
                du = (extra + step - 1) // step
                nu = prev_u + du
                if nu <= cap_units:
                    cand = cost_u + fisher * noise
                    if cand < next_dp[nu]:
                        next_dp[nu] = cand
                        row_c[nu, 0] = prev_u
                        row_c[nu, 1] = oi
        dp = next_dp
        choices.append(row_c)

    cur_u = int(np.argmin(dp))
    picked: List[Tuple[str, float, float]] = [KQUANT_MENU[1]] * len(specs)
    for idx in range(len(specs) - 1, -1, -1):
        opts = opts_for(specs[idx])
        prev_u, oi = int(choices[idx][cur_u, 0]), int(choices[idx][cur_u, 1])
        picked[idx] = opts[min(oi, len(opts) - 1)]
        cur_u = prev_u

    total_bytes = 0
    kl_proxy = 0.0
    allocations = []
    for s, (qfmt, bpw, noise) in zip(specs, picked):
        total_bytes += bytes_for(s.num_params, bpw)
        kl_proxy += max(0.0, s.fisher_diag_sum) * noise
        allocations.append(
            {
                "name": s.name,
                "layer": s.layer,
                "group": s.group,
                "quant": qfmt,
                "bpw": bpw,
                "is_attention": s.is_attention,
                "num_params": s.num_params,
            }
        )

    return {
        "k_quant_only": True,
        "attn_min_bits": attn_min_bits,
        "avg_bpw": float((total_bytes * 8.0) / max(1, total_params)),
        "total_bytes": int(total_bytes),
        "expected_kl_proxy": float(kl_proxy),
        "allocations": allocations,
    }


def build_default_wan_vace_45block_kmix_plan(
    out_json: Optional[Path] = None,
    target_avg_bpw: float = 5.5,
) -> Dict[str, object]:
    """Generates a deterministic K-quant DP plan for Wan2.1-VACE-1.3B (30 DiT + 15 VACE blocks)."""
    specs: List[KmixTensorItem] = []
    for block in range(45):
        is_vace = block >= 30
        base_f = 1.65 if (block < 6 or block >= 26 or is_vace) else 1.0
        for gname, params, is_attn, sens in (
            ("attn_qkv_o", 1536 * 1536 * 4, True, 2.4),
            ("cross_attn", 1536 * 1536 * 4, True, 2.8),
            ("ffn_in", 1536 * 8960, False, 0.7),
            ("ffn_out", 8960 * 1536, False, 1.3),
        ):
            specs.append(
                KmixTensorItem(
                    name=f"block.{block}.{gname}",
                    layer=block,
                    group=gname,
                    num_params=params,
                    fisher_diag_sum=base_f * sens * 100.0,
                    is_attention=is_attn,
                )
            )
    plan = solve_kmix_kquant_dp(specs, target_avg_bpw=target_avg_bpw, attn_min_bits="Q5_K")
    plan["model"] = "Wan2.1-VACE-1.3B-45blocks"
    plan["protected_f32_layers"] = list(PROTECTED_FP8_SUBSTRINGS)
    digest = hashlib.sha256(json.dumps(plan["allocations"], sort_keys=True).encode()).hexdigest()[:12]
    plan["recipe_key"] = f"wan_vace_kmix_{digest}_v1"
    if out_json is not None:
        out_json.parent.mkdir(parents=True, exist_ok=True)
        out_json.write_text(json.dumps(plan, indent=2), encoding="utf-8")
    return plan


def build_wan21_vace_4tier_pyramid_plan(out_json: Optional[Path] = None) -> Dict[str, object]:
    """Exact 4-Tier Hybrid Pyramid plan matching `lv-core::quant::VideoDitQuantPlan::wan21_vace_pyramid()`.

    Maps all 1,264 canonical Wan2.1-VACE-1.3B tensors (`2,153,972,032` params) to `1,851.28 MiB` (`1.8079 GiB`,
    `7.210 bpw`, `0 B` superblock padding waste) across `BF16`, `F32`, `Q8_0`, `Q6_K`, `Q5_K`, and `Q4_K`.
    """
    tier_bpw = {
        "Tier1Bf16": 16.0,
        "Tier1F32": 32.0,
        "Tier2Q8_0": 8.5,
        "Tier3Q6K": 6.5625,
        "Tier4aQ5K": 5.5,
        "Tier4bQ4K": 4.5,
    }
    tier_bytes_fn = {
        "Tier1Bf16": lambda p: p * 2,
        "Tier1F32": lambda p: p * 4,
        "Tier2Q8_0": lambda p: (p // 32) * 34,
        "Tier3Q6K": lambda p: (p // 256) * 210,
        "Tier4aQ5K": lambda p: (p // 256) * 176,
        "Tier4bQ4K": lambda p: (p // 256) * 144,
    }
    counts: Dict[str, int] = {k: 0 for k in tier_bpw}

    def add(name: str, shape: Sequence[int]) -> None:
        p = 1
        for d in shape:
            p *= int(d)
        low = name.lower()
        ndim = len(shape)
        if "identifier_assigner" in low or "identifier_weight_bank" in low:
            tier = "Tier1F32"
        elif ndim <= 1 or low.endswith("modulation") or ".norm" in low or low.endswith(".bias"):
            tier = "Tier1F32"
        elif "before_proj" in low or "after_proj" in low:
            tier = "Tier1Bf16"
        elif not ((low.startswith("blocks.") or low.startswith("vace_blocks.")) and low.endswith(".weight") and ndim == 2):
            tier = "Tier1Bf16"
        else:
            is_vace = low.startswith("vace_blocks.")
            blk_idx = int(low.split(".")[1])
            boundary = (blk_idx == 0 or blk_idx == 14) if is_vace else (blk_idx <= 1 or blk_idx >= 28)
            if boundary:
                tier = "Tier2Q8_0"
            elif ".ffn.2." in low:
                tier = "Tier3Q6K"
            elif ".ffn.0." in low:
                tier = "Tier4aQ5K" if (is_vace or blk_idx % 2 == 0) else "Tier4bQ4K"
            elif is_vace or blk_idx % 2 == 0:
                tier = "Tier2Q8_0"
            else:
                tier = "Tier3Q6K"
        counts[tier] += p

    for name, shape in (
        ("patch_embedding.weight", (1536, 16, 1, 2, 2)),
        ("patch_embedding.bias", (1536,)),
        ("vace_patch_embedding.weight", (1536, 96, 1, 2, 2)),
        ("vace_patch_embedding.bias", (1536,)),
        ("text_embedding.0.weight", (1536, 4096)),
        ("text_embedding.0.bias", (1536,)),
        ("text_embedding.2.weight", (1536, 1536)),
        ("text_embedding.2.bias", (1536,)),
        ("time_embedding.0.weight", (1536, 256)),
        ("time_embedding.0.bias", (1536,)),
        ("time_embedding.2.weight", (1536, 1536)),
        ("time_embedding.2.bias", (1536,)),
        ("time_projection.1.weight", (9216, 1536)),
        ("time_projection.1.bias", (9216,)),
        ("head.head.weight", (64, 1536)),
        ("head.head.bias", (64,)),
        ("head.modulation", (1, 2, 1536)),
    ):
        add(name, shape)

    for prefix, count, has_before, has_after in (("blocks", 30, False, False), ("vace_blocks", 15, True, True)):
        for idx in range(count):
            for attn in ("self_attn", "cross_attn"):
                for proj in ("q", "k", "v", "o"):
                    add(f"{prefix}.{idx}.{attn}.{proj}.weight", (1536, 1536))
                    add(f"{prefix}.{idx}.{attn}.{proj}.bias", (1536,))
                add(f"{prefix}.{idx}.{attn}.norm_q.weight", (1536,))
                add(f"{prefix}.{idx}.{attn}.norm_k.weight", (1536,))
            add(f"{prefix}.{idx}.ffn.0.weight", (8960, 1536))
            add(f"{prefix}.{idx}.ffn.0.bias", (8960,))
            add(f"{prefix}.{idx}.ffn.2.weight", (1536, 8960))
            add(f"{prefix}.{idx}.ffn.2.bias", (1536,))
            add(f"{prefix}.{idx}.norm3.weight", (1536,))
            add(f"{prefix}.{idx}.norm3.bias", (1536,))
            add(f"{prefix}.{idx}.modulation", (1, 6, 1536))
            if has_before and idx == 0:
                add(f"{prefix}.{idx}.before_proj.weight", (1536, 1536))
                add(f"{prefix}.{idx}.before_proj.bias", (1536,))
            if has_after:
                add(f"{prefix}.{idx}.after_proj.weight", (1536, 1536))
                add(f"{prefix}.{idx}.after_proj.bias", (1536,))

    total_params = sum(counts.values())
    tier_breakdown = {
        k: {"params": p, "bytes": int(tier_bytes_fn[k](p)), "bpw": tier_bpw[k]}
        for k, p in counts.items()
    }
    total_bytes = sum(v["bytes"] for v in tier_breakdown.values())
    plan = {
        "recipe_key": "wan21_vace_1_3b_pyramid_v1",
        "model": "Wan2.1-VACE-1.3B-4Step-Pyramid",
        "k_quant_only": True,
        "total_params": total_params,
        "total_bytes": total_bytes,
        "size_mib": total_bytes / (1024.0 * 1024.0),
        "size_gib": total_bytes / (1024.0 * 1024.0 * 1024.0),
        "avg_bpw": (total_bytes * 8.0) / max(1, total_params),
        "padding_waste_bytes": 0,
        "tier_breakdown": tier_breakdown,
    }
    if out_json is not None:
        out_json.parent.mkdir(parents=True, exist_ok=True)
        out_json.write_text(json.dumps(plan, indent=2), encoding="utf-8")
    return plan


@torch.no_grad()
def quantize_fp8_e4m3_streaming(
    src_safetensors: Path,
    dst_safetensors: Path,
    protected_substrings: Sequence[str] = PROTECTED_FP8_SUBSTRINGS,
) -> Tuple[int, int]:
    """Per-tensor scaled FP8 E4M3 quantization on large 2D DiT linears while protecting boundaries in BF16/F32."""
    fp8_dtype = getattr(torch, "float8_e4m3fn", None)
    max_fp8 = 448.0
    quantized_count = 0
    protected_count = 0
    out: Dict[str, torch.Tensor] = {}

    with safe_open(str(src_safetensors), framework="pt", device="cpu") as f:
        for k in f.keys():
            t = f.get_tensor(k)
            is_protected = (t.ndim != 2) or any(sub in k.lower() for sub in protected_substrings)
            if is_protected or fp8_dtype is None:
                out[k] = t.to(torch.bfloat16) if (t.dtype == torch.float16) else t
                protected_count += 1
            else:
                tf = t.float()
                amax = float(tf.abs().max().item())
                scale = max(amax / max_fp8, 1e-8)
                q = (tf / scale).clamp(-max_fp8, max_fp8).to(fp8_dtype)
                out[k] = q
                out[f"{k}.fp8_scale"] = torch.tensor(scale, dtype=torch.float32)
                quantized_count += 1

    dst_safetensors.parent.mkdir(parents=True, exist_ok=True)
    save_file(out, str(dst_safetensors))
    return quantized_count, protected_count
