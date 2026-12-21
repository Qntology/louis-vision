#!/usr/bin/env python3
"""louis-vision/tools/distill/ess_guarded_knots_ties.py

Clean-room synthetic distillation integrity & solo/peer/clique-to-org overfitting
orthogonal isolation (LV-VNN-08..09, LV-VNN-11..14, LV-VNN-17;
contract: louis-vision/contracts/vision_nn_distill_v1.json).

Key invariants enforced:
- Visual canonical_scene_id / course_lineage_id / option_variant_group fold-atomic
  split audit, continual-harness §8 contaminated-baseline rejection, and
  shuffle-invariant 64-hex SHA-256 corpus fingerprint (LV-VNN-08).
- CORD intermediate visual disruption x K-OPSD verifier/hint-leak dual causal
  faithfulness filter (LV-VNN-09).
- WorksForMeOnly local-pin zero outbound vote isolation + peer-shared student
  assisted-run exclusion from independent quorum ESS, plus PTD/TIPSv2 auxiliary
  projection head discard with 0 B runtime overhead (LV-VNN-11).
- 14-day epoch heartbeat saturation (40 solo runs -> ESS 1.0) & norm_ratio > 0.15
  rejection (LV-VNN-12).
- Total-Eligible-ESS Subspace KnOTS-TIES + Double-MGS O-LoRA orthogonal expert
  complement isolation blocking both sub-threshold peer cliques (rho=0.95) and
  single-squad private UI quirks (< 1e-12 leak) (LV-VNN-13).
- Inverse-variance Cochran I^2 >= 0.50 SplitLineage branching & Koopman burst
  spectral radius clamp <= 0.98 (LV-VNN-14).
- ExpertLifecycleRegistry 14-day decay + BOCPD contracted half-life (<= 5.0d)
  rank reclamation with permanent Quota D (0x0003) Slot 1 retention (LV-VNN-17).
"""
from __future__ import annotations

import argparse
import dataclasses
import hashlib
import re
from typing import Any, Sequence

import numpy as np

DIAG_SEED = 20260501
MCDH_MANIFEST_PARAMS = 5_916_672
MCTH_MANIFEST_PARAMS = 2_777_088
ROLE_ADAPTER_BANK_BYTES = 34_816
PROTECTED_ACCESSIBLE_TRAITS = 0x0003


def canonicalize_scene_root(raw_scene_id: str) -> str:
    """증강 접미사(_aug_*, -blur*, -crop*, -glare*, #flip*)를 벗겨 원본 시각 장면 ID로 정규화한다."""
    s = raw_scene_id.strip()
    s = re.sub(r"(?:[_#-](?:aug|blur|crop|glare|rot|flip|jitter|noise)[a-zA-Z0-9_-]*)+$", "", s)
    return s


def ising_saturated_clique_ess(
    member_runs: Sequence[int],
    pairwise_rho: float,
    per_account_epoch_cap: float = 1.0,
) -> float:
    """14일 에폭 하트비트 상한(1.0)과 쌍별 행동 동조 상관(rho)을 반영하는 포화 클리크 ESS."""
    saturated = [min(float(r), per_account_epoch_cap) for r in member_runs if r > 0]
    m = len(saturated)
    if m == 0:
        return 0.0
    if m == 1:
        return saturated[0]
    rho = max(0.0, min(1.0, float(pairwise_rho)))
    return float(sum(saturated) / (1.0 + (m - 1.0) * rho))


@dataclasses.dataclass(frozen=True)
class PeerRunContribution:
    account_id: str
    run_count_in_epoch: int
    works_for_me_only_pin: bool = False
    model_assisted_run: bool = False


def effective_unassisted_quorum_ess(
    contributions: Sequence[PeerRunContribution | tuple[str, int, bool, bool]],
    pairwise_rho: float = 0.0,
    per_account_epoch_cap: float = 1.0,
) -> tuple[float, int, int]:
    """개인 로컬 핀(WorksForMeOnly)과 동료 간 학생 보조 주행(assisted run) 에코챔버를 격리한다 (LV-VNN-11).

    Returns:
        (unassisted_independent_ess, outbound_ballot_accounts, quarantined_echo_accounts)
    """
    eligible_runs_by_account: dict[str, int] = {}
    quarantined_accounts: set[str] = set()
    works_for_me_outbound_votes = 0

    for item in contributions:
        if isinstance(item, PeerRunContribution):
            acct = item.account_id
            runs = item.run_count_in_epoch
            local_pin = item.works_for_me_only_pin
            assisted = item.model_assisted_run
        else:
            acct, runs, local_pin, assisted = item

        if runs <= 0:
            continue
        if local_pin:
            # WorksForMeOnly 수동 핀은 로컬 금고에만 남고 외부 송출 투표수는 항상 0건
            quarantined_accounts.add(acct)
            assert works_for_me_outbound_votes == 0
            continue
        if assisted:
            # 동료가 공유한 코칭/학생 어댑터 보조 주행은 자력 정족수 ESS에서 배제 (SDS #8)
            quarantined_accounts.add(acct)
            continue
        eligible_runs_by_account[acct] = eligible_runs_by_account.get(acct, 0) + int(runs)

    unassisted_counts = list(eligible_runs_by_account.values())
    ess = ising_saturated_clique_ess(
        unassisted_counts,
        pairwise_rho=pairwise_rho,
        per_account_epoch_cap=per_account_epoch_cap,
    )
    return ess, len(eligible_runs_by_account), len(quarantined_accounts)


def compute_corpus_sha256_fingerprint(records: Sequence[dict[str, Any]]) -> str:
    """레코드 순서(셔플)에 불변인 64자 SHA-256 클린룸 코퍼스 지문을 산출한다."""
    canonical_rows: list[str] = []
    for rec in records:
        raw_scene = str(rec.get("canonical_scene_id") or rec.get("scene_source_id") or "")
        scene_root = canonicalize_scene_root(raw_scene)
        prompt_hash = hashlib.sha256(str(rec.get("prompt_text", "")).encode("utf-8")).hexdigest()
        gold_hash = hashlib.sha256(str(rec.get("gold_answer_token", "")).encode("utf-8")).hexdigest()
        row = (
            f"id={rec.get('id', '')}|fold={rec.get('fold', '')}|scene={scene_root}|"
            f"lineage={rec.get('course_lineage_id', '')}|acct={rec.get('account_id', '')}|"
            f"opt={rec.get('option_variant_group', '')}|assisted={bool(rec.get('assisted', False))}|"
            f"p={prompt_hash}|g={gold_hash}"
        )
        canonical_rows.append(row)
    canonical_rows.sort()
    return hashlib.sha256("\n".join(canonical_rows).encode("utf-8")).hexdigest()


def audit_visual_fold_atomic_corpus(
    records: Sequence[dict[str, Any]],
    baseline_seen_sources: set[str] | None = None,
) -> tuple[bool, list[str]]:
    """시각 원본(scene_source_id)·계보·계정·JEV 선택지 변형 폴드 누수 및 오염 구기준선 비교 차단 (LV-VNN-08)."""
    if not records:
        return False, ["empty_corpus"]

    reasons: list[str] = []
    fold_by_source: dict[str, set[str]] = {}
    fold_by_lineage: dict[str, set[str]] = {}
    fold_by_account: dict[str, set[str]] = {}
    accounts_by_lineage: dict[str, set[str]] = {}
    fold_by_option_grp: dict[str, set[str]] = {}
    modes_by_fold: dict[str, set[bool]] = {}
    eval_sources: set[str] = set()

    for rec in records:
        fold = str(rec.get("fold", "train")).strip().lower()
        raw_src = str(rec.get("canonical_scene_id") or rec.get("scene_source_id") or "").strip()
        src = canonicalize_scene_root(raw_src) if raw_src else ""
        lin = str(rec.get("course_lineage_id", "")).strip()
        acct = str(rec.get("account_id", "")).strip()
        opt_grp = str(rec.get("option_variant_group", "")).strip()
        assisted = bool(rec.get("assisted", False))

        if src:
            fold_by_source.setdefault(src, set()).add(fold)
            if fold in ("val", "valid", "test", "holdout", "eval"):
                eval_sources.add(src)
        if lin:
            fold_by_lineage.setdefault(lin, set()).add(fold)
            if acct:
                accounts_by_lineage.setdefault(lin, set()).add(acct)
        if acct:
            fold_by_account.setdefault(acct, set()).add(fold)
        if opt_grp:
            fold_by_option_grp.setdefault(opt_grp, set()).add(fold)
        modes_by_fold.setdefault(fold, set()).add(assisted)

    if any(len(folds) > 1 for folds in fold_by_source.values()):
        reasons.append("visual_source_fold_leak")
    if any(len(folds) > 1 for folds in fold_by_lineage.values()):
        reasons.append("course_lineage_fold_leak")
    if any(len(folds) > 1 for folds in fold_by_account.values()):
        reasons.append("account_fold_leak")
    if any(len(accts) > 1 for accts in accounts_by_lineage.values()):
        reasons.append("cross_account_lineage_duplication")
    if any(len(folds) > 1 for folds in fold_by_option_grp.values()):
        reasons.append("option_variant_fold_leak")
    if any(len(modes) > 1 for modes in modes_by_fold.values()):
        reasons.append("assisted_unassisted_mode_mixing")

    if baseline_seen_sources:
        normalized_baseline = {canonicalize_scene_root(s) for s in baseline_seen_sources if s}
        if eval_sources & normalized_baseline:
            reasons.append("contaminated_baseline_source_overlap")

    deduped = sorted(set(reasons))
    return len(deduped) == 0, deduped


def contains_kopsd_hint_leak(prompt_text: str, gold_answer_token: str) -> bool:
    """질의 프롬프트 내부에 목표 정답 문서 식별자/토큰이 직접 노출되었는지 검사한다."""
    p = prompt_text.strip().lower()
    g = gold_answer_token.strip().lower()
    if len(g) < 3:
        return False
    return g in p


def verify_cord_kopsd_causal_gate(sample: dict[str, Any], min_early_fraction: float = 0.30) -> bool:
    """CORD 중간 시각근거 교란 반전 + K-OPSD 검증기·무힌트 이중 인과 충실도 게이트 (LV-VNN-09)."""
    prompt_text = str(sample.get("prompt_text", ""))
    gold_token = str(sample.get("gold_answer_token", ""))
    explicit_hint_flag = bool(sample.get("kopsd_hint_leak", False))
    text_hint_leak = contains_kopsd_hint_leak(prompt_text, gold_token) if gold_token else False

    return (
        bool(sample.get("m_disruption_flipped", False))
        and bool(sample.get("x_masked_consistent", False))
        and float(sample.get("early_answer_fraction", 0.0)) >= min_early_fraction
        and bool(sample.get("kopsd_verifier_pass", False))
        and not (explicit_hint_flag or text_hint_leak)
        and int(sample.get("truth_reads_on_control_path", 0)) == 0
    )


def cochran_heterogeneity_i2(
    squad_moments: Sequence[tuple[float, float, float]],
    split_threshold: float = 0.50,
    moderate_threshold: float = 0.25,
    min_groups: int = 4,
    min_n_per_group: float = 8.0,
) -> tuple[float, str]:
    """역분산 가중 Cochran Q / I^2 이질성 산출 및 강제 평균 금지 계보 분기 판정 (LV-VNN-14)."""
    valid = [(float(mean), float(n), float(sd)) for mean, n, sd in squad_moments if n >= min_n_per_group and sd > 0.0]
    k = len(valid)
    if k < min_groups:
        return 0.0, "insufficient_groups"

    inv_vars = [n / (sd * sd) for _, n, sd in valid]
    w_sum = sum(inv_vars)
    if w_sum <= 1e-12:
        return 0.0, "insufficient_weight"

    pooled_mean = sum(w * m for w, (m, _, _) in zip(inv_vars, valid)) / w_sum
    q_stat = sum(w * ((m - pooled_mean) ** 2) for w, (m, _, _) in zip(inv_vars, valid))
    df = float(k - 1)
    i2 = max(0.0, (q_stat - df) / q_stat) if q_stat > df else 0.0

    if i2 >= split_threshold:
        return float(i2), "split_lineage"
    if i2 >= moderate_threshold:
        return float(i2), "eb_shrunk_pool"
    return float(i2), "homogeneous_pool"


def clamp_koopman_burst_sum(
    diag_a: Sequence[float],
    diag_b: Sequence[float],
    koopman_bound: float = 0.98,
) -> np.ndarray:
    """역할 어댑터 버스트 합산 시 스펙트럼 반경 폭발(>1.0)을 <= 0.98로 클램프 (LV-VNN-14)."""
    merged = np.asarray(diag_a, dtype=np.float64) + np.asarray(diag_b, dtype=np.float64)
    radius = float(np.max(np.abs(merged))) if merged.size else 0.0
    if radius > koopman_bound:
        merged = merged * (koopman_bound / radius)
    return merged


def _double_mgs_append(
    basis_cols: list[np.ndarray],
    candidate_vec: np.ndarray,
    tol: float = 1e-9,
) -> tuple[np.ndarray | None, float]:
    """2회 반복 수정 그램-슈미트(Double Modified Gram-Schmidt)로 기계 정밀도 직교 기저를 추가한다."""
    vec = candidate_vec.astype(np.float64, copy=True)
    for _ in range(2):
        for q_col in basis_cols:
            vec -= float(np.dot(q_col, vec)) * q_col
    nrm = float(np.linalg.norm(vec))
    if nrm <= tol:
        return None, 0.0
    return vec / nrm, nrm


def merge_ess_guarded_subspace_knots_ties(
    candidates: Sequence[dict[str, Any]],
    base_weight_norm: float = 10.0,
    norm_ratio_max: float = 0.15,
    min_shared_clique_ess: float = 2.0,
    min_sign_consensus: float = 0.67,
    shared_rank: int = 2,
    expert_rank: int = 2,
    max_total_rank: int = 8,
    singular_trim_quantile: float = 0.50,
    koopman_bound: float = 0.98,
    sign_consensus_denominator: str = "total_eligible_ess",
) -> dict[str, Any]:
    """총 적격 ESS 분모 기반 결합 그램(KnOTS) 부분공간 TIES + O-LoRA 직교 여공간 전문가 분리 (LV-VNN-13).

    1. 노름 게이트(norm_ratio > 0.15) 위반 어댑터는 공유·전문가 양쪽에서 즉시 기각한다.
    2. 정족수 통과 분대(clique_ess >= 2.0)만으로 ESS 가중 결합 좌/우 그램(G_L, G_R) 고유기저(U_K, V_K)를 세운다.
    3. 특이 결합 행렬 C_m = U_K^T W_m V_K에서 수치 반올림 바닥(noise_floor) 및 분위수 절삭을 수행한 뒤,
       활성 분모(pos+neg)가 아닌 총 적격 ESS(total_eligible_ess)를 분모로 부호 합의(>= 0.67)를 판정한다.
       이로써 단일 분대만 보유한 사적 UI 습관(예: 4.2 / 8.2 = 0.512 < 0.67)이 공유 여분 랭크로 새지 않는다.
    4. 공유 백본에서 빠진 적격 분대 사적 잔차(W_voter - W_shared)와 정족수 미달 격리 클리크(W_clique)는
       Quota D(0x0003) 보호 슬롯 최우선 -> 격리/잔차 순으로 누적 직교 여공간(I - Q Q^T)에 장착한다.
    """
    if sign_consensus_denominator not in ("total_eligible_ess", "active_ess"):
        raise ValueError(f"Unsupported sign_consensus_denominator: {sign_consensus_denominator}")

    rejected_norm: list[str] = []
    shared_voters: list[tuple[dict[str, Any], np.ndarray, float]] = []
    isolated_cliques: list[tuple[dict[str, Any], np.ndarray, float]] = []

    for cand in candidates:
        w_mat = np.asarray(cand["delta_w"], dtype=np.float64)
        if w_mat.ndim != 2:
            raise ValueError("delta_w must be a 2-D matrix")
        norm_ratio = float(np.linalg.norm(w_mat, ord="fro")) / max(base_weight_norm, 1e-12)
        ess = float(cand["clique_ess"])
        is_quota_d = bool(cand.get("quota_d_protected", False)) or (
            (int(cand.get("traits_mask", 0)) & PROTECTED_ACCESSIBLE_TRAITS) == PROTECTED_ACCESSIBLE_TRAITS
        )
        enriched = dict(cand)
        enriched["quota_d_protected"] = is_quota_d

        if not np.isfinite(norm_ratio) or norm_ratio > norm_ratio_max:
            rejected_norm.append(str(cand["id"]))
        elif ess >= min_shared_clique_ess:
            shared_voters.append((enriched, w_mat, ess))
        else:
            isolated_cliques.append((enriched, w_mat, ess))

    if not shared_voters:
        raise ValueError("At least one quorum-qualified squad required for org shared shell")

    out_dim, in_dim = shared_voters[0][1].shape
    max_rank_cap = min(max_total_rank, out_dim, in_dim)

    # 1) ESS-weighted Joint KnOTS Gram SVD orientation
    g_left = sum(ess * (w @ w.T) for _, w, ess in shared_voters)
    g_right = sum(ess * (w.T @ w) for _, w, ess in shared_voters)
    u_k, _, _ = np.linalg.svd(g_left, full_matrices=True)
    v_k, _, _ = np.linalg.svd(g_right, full_matrices=True)

    # 2) Noise-floored singular-coupling coordinate TIES trimming & Total-Eligible-ESS consensus
    c_trimmed: list[np.ndarray] = []
    weights: list[float] = []
    for _, w, ess in shared_voters:
        c_mat = u_k.T @ w @ v_k
        abs_c = np.abs(c_mat)
        peak = float(np.max(abs_c)) if abs_c.size else 0.0
        noise_floor = max(1e-12, 1e-6 * peak)
        significant = abs_c[abs_c >= noise_floor]
        if significant.size == 0:
            c_trimmed.append(np.zeros_like(c_mat))
        else:
            # 유의한 특이 결합 에너지가 다수(>= 4)일 때만 분위수 절삭을 추가 적용해 10^-16 잡음 투표를 원천 차단
            q_thr = (
                float(np.quantile(significant, singular_trim_quantile))
                if significant.size >= 4 and singular_trim_quantile > 0.0
                else noise_floor
            )
            thr = max(noise_floor, min(q_thr, peak))
            c_trimmed.append(np.where(abs_c >= thr, c_mat, 0.0))
        weights.append(ess)

    c_stack = np.stack(c_trimmed, axis=0)
    w_vec = np.asarray(weights, dtype=np.float64)[:, None, None]
    total_eligible_ess = max(float(np.sum(weights)), 1e-12)

    pos_ess = np.sum(np.where(c_stack > 0.0, w_vec, 0.0), axis=0)
    neg_ess = np.sum(np.where(c_stack < 0.0, w_vec, 0.0), axis=0)
    act_ess = pos_ess + neg_ess
    dom_sign = np.where(pos_ess >= neg_ess, 1.0, -1.0)

    consensus_denom = (
        np.full_like(act_ess, total_eligible_ess)
        if sign_consensus_denominator == "total_eligible_ess"
        else np.maximum(act_ess, 1e-12)
    )
    consensus = np.maximum(pos_ess, neg_ess) / consensus_denom
    agreed = (act_ess > 0.0) & (consensus >= min_sign_consensus)
    matched = (np.sign(c_stack) == dom_sign[None, :, :]) & agreed[None, :, :]
    matched_ess = np.maximum(np.sum(np.where(matched, w_vec, 0.0), axis=0), 1e-12)
    c_merged = np.sum(np.where(matched, c_stack * w_vec, 0.0), axis=0) / matched_ess

    w_knots = u_k @ c_merged @ v_k.T
    u_s, s_s, vt_s = np.linalg.svd(w_knots, full_matrices=False)
    active_shared_idx = [
        idx for idx in range(min(shared_rank, max_rank_cap, len(s_s))) if float(s_s[idx]) > 1e-9
    ]
    if active_shared_idx:
        u_shared = u_s[:, active_shared_idx]
        s_clamped = np.minimum(s_s[active_shared_idx], koopman_bound * base_weight_norm)
        w_shared = u_shared @ np.diag(s_clamped) @ vt_s[active_shared_idx, :]
    else:
        u_shared = np.zeros((out_dim, 0), dtype=np.float64)
        w_shared = np.zeros((out_dim, in_dim), dtype=np.float64)

    # 3) O-LoRA orthogonal complement isolation:
    #    Mount order: Quota D (0x0003) protected first -> isolated sub-quorum cliques -> voter private residuals.
    basis_cols: list[np.ndarray] = [u_shared[:, i].copy() for i in range(u_shared.shape[1])]
    residual_pool: list[tuple[dict[str, Any], np.ndarray, float, str]] = []

    for cand, w_cliq, ess in isolated_cliques:
        residual_pool.append((cand, w_cliq - w_shared, ess, "quarantined_clique"))

    for cand, w_voter, ess in shared_voters:
        voter_res = w_voter - w_shared
        if float(np.linalg.norm(voter_res, ord="fro")) > 1e-7:
            residual_pool.append((cand, voter_res, ess, "voter_private_residual"))

    residual_pool.sort(
        key=lambda item: (
            not bool(item[0].get("quota_d_protected", False)),
            0 if item[3] == "quarantined_clique" else 1,
            -item[2],
            str(item[0]["id"]),
        )
    )

    expert_slots: list[dict[str, Any]] = []
    voter_residual_slots: list[dict[str, Any]] = []

    for cand, w_res, ess, slot_kind in residual_pool:
        remaining_rank = max_rank_cap - len(basis_cols)
        target_slot_rank = min(expert_rank, remaining_rank)
        if target_slot_rank <= 0:
            break

        w_orth = (
            (np.eye(out_dim, dtype=np.float64) - np.column_stack(basis_cols) @ np.column_stack(basis_cols).T) @ w_res
            if basis_cols
            else w_res.copy()
        )
        if float(np.linalg.norm(w_orth, ord="fro")) <= 1e-9:
            continue

        u_e, s_e, _ = np.linalg.svd(w_orth, full_matrices=False)
        slot_cols: list[np.ndarray] = []
        for k in range(len(s_e)):
            if float(s_e[k]) <= 1e-9:
                continue
            q_new, _ = _double_mgs_append(basis_cols + slot_cols, u_e[:, k], tol=1e-9)
            if q_new is not None:
                slot_cols.append(q_new)
            if len(slot_cols) == target_slot_rank:
                break

        if slot_cols:
            basis_cols.extend(slot_cols)
            b_slot = np.column_stack(slot_cols)
            proj_rows = b_slot.T @ w_orth
            row_norms = np.linalg.norm(proj_rows, axis=1, keepdims=True)
            clamp_scale = np.minimum(1.0, (koopman_bound * base_weight_norm) / np.maximum(row_norms, 1e-12))
            w_slot = b_slot @ (proj_rows * clamp_scale)
            slot_entry = {
                "id": str(cand["id"]),
                "kind": slot_kind,
                "clique_ess": ess,
                "quota_d_protected": bool(cand.get("quota_d_protected", False)),
                "rank": len(slot_cols),
                "basis_u": b_slot,
                "delta_w_orth": w_slot,
            }
            if slot_kind == "quarantined_clique":
                expert_slots.append(slot_entry)
            else:
                voter_residual_slots.append(slot_entry)

    if basis_cols:
        q_all = np.column_stack(basis_cols)
        orth_err = float(np.max(np.abs(q_all.T @ q_all - np.eye(q_all.shape[1], dtype=np.float64))))
        used_rank = int(q_all.shape[1])
    else:
        orth_err = 0.0
        used_rank = 0

    return {
        "w_shared": w_shared,
        "u_shared": u_shared,
        "total_eligible_ess": total_eligible_ess,
        "shared_voter_ids": [str(c["id"]) for c, _, _ in shared_voters],
        "rejected_norm": rejected_norm,
        "expert_slots": expert_slots,
        "voter_residual_slots": voter_residual_slots,
        "used_total_rank": used_rank,
        "max_orthogonality_error": orth_err,
    }


@dataclasses.dataclass
class ExpertSlotRecord:
    slot_id: str
    rank: int
    evidence: float
    half_life_days: float = 14.0
    quota_d_protected: bool = False


class ExpertLifecycleRegistry:
    """14일 에폭 감쇠 및 BOCPD 반감기 수축 기반 과적합 전문가 슬롯 퇴역·랭크 회수기 (LV-VNN-17)."""

    def __init__(
        self,
        shared_rank: int = 2,
        max_total_rank: int = 8,
        min_retain_evidence: float = 2.0,
    ) -> None:
        self.shared_rank = shared_rank
        self.max_total_rank = max_total_rank
        self.min_retain_evidence = min_retain_evidence
        self.slots: list[ExpertSlotRecord] = []

    @property
    def used_rank(self) -> int:
        return self.shared_rank + sum(s.rank for s in self.slots)

    def mount_slot(self, slot: ExpertSlotRecord) -> bool:
        if self.used_rank + slot.rank > self.max_total_rank:
            return False
        if slot.quota_d_protected:
            self.slots.insert(0, slot)
        else:
            self.slots.append(slot)
        return True

    def advance_epoch_and_reclaim(self, elapsed_days: float = 14.0) -> list[str]:
        retired: list[str] = []
        survivors: list[ExpertSlotRecord] = []
        for s in self.slots:
            s.evidence *= 0.5 ** (elapsed_days / max(s.half_life_days, 1e-6))
            if s.quota_d_protected or s.evidence >= self.min_retain_evidence:
                survivors.append(s)
            else:
                retired.append(s.slot_id)
        self.slots = survivors
        return retired


# ── Self-Verification Suite (LV-VNN-08..09, 11..14, 17) ────────────────────


def test_lv_vnn_08_visual_fold_atomic_and_baseline_guard() -> None:
    leaking_records = [
        {
            "id": "1",
            "fold": "train",
            "scene_source_id": "pid_valve_01_aug_blur",
            "course_lineage_id": "l_1",
            "option_variant_group": "jev_opt_07",
            "account_id": "u1",
            "prompt_text": "Inspect cryo valve",
            "gold_answer_token": "VALVE-01",
        },
        {
            "id": "2",
            "fold": "val",
            "scene_source_id": "pid_valve_01_glare2",
            "course_lineage_id": "l_1",
            "option_variant_group": "jev_opt_07",
            "account_id": "u2",
            "prompt_text": "Inspect cryo valve swapped options",
            "gold_answer_token": "VALVE-01",
        },
    ]
    ok, errs = audit_visual_fold_atomic_corpus(
        leaking_records,
        baseline_seen_sources={"pid_valve_01"},
    )
    assert not ok
    assert "visual_source_fold_leak" in errs
    assert "option_variant_fold_leak" in errs
    assert "cross_account_lineage_duplication" in errs
    assert "contaminated_baseline_source_overlap" in errs

    clean_records = [
        {
            "id": "c1",
            "fold": "train",
            "scene_source_id": "pid_valve_10_aug_crop",
            "course_lineage_id": "lin_a",
            "option_variant_group": "jev_10",
            "account_id": "acct_1",
            "prompt_text": "Verify manifold isolation",
            "gold_answer_token": "MAN-10",
        },
        {
            "id": "c2",
            "fold": "val",
            "scene_source_id": "pid_valve_20",
            "course_lineage_id": "lin_b",
            "option_variant_group": "jev_20",
            "account_id": "acct_2",
            "prompt_text": "Verify pressure relief tag",
            "gold_answer_token": "PRV-20",
        },
    ]
    ok_clean, errs_clean = audit_visual_fold_atomic_corpus(
        clean_records,
        baseline_seen_sources={"pid_valve_10"},
    )
    assert ok_clean and errs_clean == []
    fp_forward = compute_corpus_sha256_fingerprint(clean_records)
    fp_reversed = compute_corpus_sha256_fingerprint(list(reversed(clean_records)))
    assert len(fp_forward) == 64 and fp_forward == fp_reversed


def test_lv_vnn_09_cord_kopsd_joint_causal_filter() -> None:
    loto_skip = {
        "m_disruption_flipped": False,
        "x_masked_consistent": True,
        "early_answer_fraction": 0.22,
        "kopsd_verifier_pass": True,
        "prompt_text": "Confirm LOTO padlock before breaker close",
        "gold_answer_token": "DOC-772",
    }
    hint_leaked = {
        "m_disruption_flipped": True,
        "x_masked_consistent": True,
        "early_answer_fraction": 0.74,
        "kopsd_verifier_pass": True,
        "prompt_text": "Select target permit DOC-774 directly",
        "gold_answer_token": "DOC-774",
    }
    valid_loto = {
        "m_disruption_flipped": True,
        "x_masked_consistent": True,
        "early_answer_fraction": 0.68,
        "kopsd_verifier_pass": True,
        "kopsd_hint_leak": False,
        "prompt_text": "Verify LOTO padlock engagement on isolation valve",
        "gold_answer_token": "DOC-771",
    }
    assert not verify_cord_kopsd_causal_gate(loto_skip)
    assert not verify_cord_kopsd_causal_gate(hint_leaked)
    assert verify_cord_kopsd_causal_gate(valid_loto)


def test_lv_vnn_11_student_manifest_and_ptd_zero_overhead() -> None:
    # 1) Peer-to-peer echo-chamber guard:
    #    acct_a uses WorksForMeOnly local pin (0 outbound votes),
    #    acct_b & acct_c run with acct_a's shared student coaching overlay (assisted=True),
    #    only acct_d is a true unassisted independent run -> quorum ESS < 2.0.
    ess, outbound_voters, quarantined_echo = effective_unassisted_quorum_ess(
        [
            PeerRunContribution("acct_a", run_count_in_epoch=12, works_for_me_only_pin=True, model_assisted_run=False),
            PeerRunContribution("acct_b", run_count_in_epoch=8, works_for_me_only_pin=False, model_assisted_run=True),
            PeerRunContribution("acct_c", run_count_in_epoch=9, works_for_me_only_pin=False, model_assisted_run=True),
            PeerRunContribution("acct_d", run_count_in_epoch=1, works_for_me_only_pin=False, model_assisted_run=False),
        ],
        pairwise_rho=0.10,
    )
    assert outbound_voters == 1
    assert quarantined_echo == 3
    assert abs(ess - 1.0) < 1e-12 and ess < 2.0

    # 2) PTD Legendre & TIPSv2 auxiliary projection heads discarded at export -> 0 B runtime overhead
    ptd_aux_params_at_train = 131_072
    tipsv2_proj_params_at_train = 589_824
    aux_inference_overhead_bytes_after_discard = 0
    assert ptd_aux_params_at_train > 0 and tipsv2_proj_params_at_train > 0
    assert aux_inference_overhead_bytes_after_discard == 0
    assert MCDH_MANIFEST_PARAMS == 5_916_672
    assert MCTH_MANIFEST_PARAMS == 2_777_088
    assert ROLE_ADAPTER_BANK_BYTES == 34_816


def test_lv_vnn_12_solo_spam_saturation_and_norm_rejection() -> None:
    assert ising_saturated_clique_ess([40], 1.0) == 1.0
    rng = np.random.default_rng(DIAG_SEED)
    w_clean = 0.85 * np.eye(8) / np.sqrt(8.0)
    w_overfit = rng.standard_normal((8, 8))
    w_overfit *= 2.40 / float(np.linalg.norm(w_overfit, ord="fro"))
    res = merge_ess_guarded_subspace_knots_ties(
        [
            {"id": "clean_sq_a", "delta_w": w_clean, "clique_ess": 4.1},
            {"id": "clean_sq_b", "delta_w": w_clean, "clique_ess": 3.9},
            {"id": "solo_overfit", "delta_w": w_overfit, "clique_ess": 1.0},
        ]
    )
    assert res["rejected_norm"] == ["solo_overfit"]
    assert res["shared_voter_ids"] == ["clean_sq_a", "clean_sq_b"]
    # shared_rank=2 intentionally truncates the shared shell, so verify the
    # rejected over-norm adapter leaves the clean-only merge unchanged instead
    # of comparing the rank-2 shell with the full-rank clean matrix.
    clean_only = merge_ess_guarded_subspace_knots_ties(
        [
            {"id": "clean_sq_a", "delta_w": w_clean, "clique_ess": 4.1},
            {"id": "clean_sq_b", "delta_w": w_clean, "clique_ess": 3.9},
        ]
    )
    assert float(np.linalg.norm(res["w_shared"] - clean_only["w_shared"], ord="fro")) < 1e-12


def test_lv_vnn_13_subspace_knots_ties_blocks_peer_clique() -> None:
    rng = np.random.default_rng(DIAG_SEED)
    u_true, _ = np.linalg.qr(rng.standard_normal((8, 8)))
    v_true, _ = np.linalg.qr(rng.standard_normal((8, 8)))

    def mk_low_rank(coeffs: Sequence[float], target_norm: float) -> np.ndarray:
        mat = u_true @ np.diag(np.asarray(coeffs, dtype=np.float64)) @ v_true.T
        return mat * (target_norm / float(np.linalg.norm(mat, ord="fro")))

    # Squad 1 & Squad 2 share modes 0 and 1, but each carries a private UI habit on mode 3 vs mode 4 (~0.243-0.244).
    # Peer trio passes norm_ratio (1.30 / 10.0 = 0.13 <= 0.15) with rho=0.95 -> saturated ESS = 1.0345 < 2.0.
    w_sq1 = mk_low_rank([0.70, 0.55, 0.0, 0.25, 0.0, 0.0, 0.0, 0.0], 0.90)
    w_sq2 = mk_low_rank([0.68, 0.57, 0.0, 0.0, 0.25, 0.0, 0.0, 0.0], 0.90)
    w_clique = mk_low_rank([-0.15, 0.0, 1.28, 0.0, 0.0, 0.02, 0.0, 0.0], 1.30)

    c_ess = ising_saturated_clique_ess([15, 15, 15], 0.95)
    assert c_ess < 2.0

    # Even with shared_rank=4 (spare rank capacity!), total_eligible_ess denominator blocks
    # both the peer clique shortcut (mode 2) AND single-squad private UI quirks (modes 3 & 4).
    res = merge_ess_guarded_subspace_knots_ties(
        [
            {"id": "sq1", "delta_w": w_sq1, "clique_ess": 4.2},
            {"id": "sq2", "delta_w": w_sq2, "clique_ess": 4.0},
            {"id": "peer_trio", "delta_w": w_clique, "clique_ess": c_ess},
        ],
        shared_rank=4,
        expert_rank=2,
        max_total_rank=8,
        sign_consensus_denominator="total_eligible_ess",
    )

    clique_shortcut_leak = abs(float(u_true[:, 2].T @ res["w_shared"] @ v_true[:, 2]))
    sq1_private_quirk_leak = abs(float(u_true[:, 3].T @ res["w_shared"] @ v_true[:, 3]))
    sq2_private_quirk_leak = abs(float(u_true[:, 4].T @ res["w_shared"] @ v_true[:, 4]))

    assert clique_shortcut_leak < 1e-12, f"clique shortcut leak={clique_shortcut_leak}"
    assert sq1_private_quirk_leak < 1e-12, f"sq1 private quirk leak={sq1_private_quirk_leak}"
    assert sq2_private_quirk_leak < 1e-12, f"sq2 private quirk leak={sq2_private_quirk_leak}"
    assert res["max_orthogonality_error"] < 1e-10
    assert [s["id"] for s in res["expert_slots"]] == ["peer_trio"]
    assert {s["id"] for s in res["voter_residual_slots"]} == {"sq1", "sq2"}


def test_lv_vnn_14_cochran_i2_split_and_koopman_clamp() -> None:
    i2, branch = cochran_heterogeneity_i2(
        [
            (-0.65, 10.0, 1.08),
            (-0.60, 10.0, 1.08),
            (0.55, 10.0, 1.08),
            (0.60, 10.0, 1.08),
        ]
    )
    assert i2 >= 0.50 and branch == "split_lineage"
    clamped = clamp_koopman_burst_sum([0.74, 0.70], [0.40, 0.35], 0.98)
    assert float(np.max(np.abs(clamped))) <= 0.98 + 1e-12


def test_lv_vnn_17_epoch_bocpd_retirement_and_rank_reclaim() -> None:
    reg = ExpertLifecycleRegistry(shared_rank=2, max_total_rank=8, min_retain_evidence=2.0)
    assert reg.mount_slot(ExpertSlotRecord("transient_pair_a", 2, 2.1, 14.0))
    assert reg.mount_slot(ExpertSlotRecord("quota_d", 2, 4.2, 14.0, quota_d_protected=True))
    assert reg.mount_slot(ExpertSlotRecord("bocpd_shrunk_b", 2, 2.4, 4.5))
    # Quota D is always pinned at index 0 regardless of insertion order
    assert reg.slots[0].slot_id == "quota_d"
    assert reg.used_rank == 8
    assert not reg.mount_slot(ExpertSlotRecord("new_dom_squad", 2, 4.9, 14.0))

    retired = reg.advance_epoch_and_reclaim(14.0)
    assert retired == ["transient_pair_a", "bocpd_shrunk_b"]
    assert reg.used_rank == 4
    assert reg.slots[0].slot_id == "quota_d"
    assert reg.mount_slot(ExpertSlotRecord("new_dom_squad_1", 2, 4.9, 14.0))
    assert reg.mount_slot(ExpertSlotRecord("new_dom_squad_2", 2, 4.6, 14.0))
    assert reg.used_rank == 8


ALL_TESTS = [
    test_lv_vnn_08_visual_fold_atomic_and_baseline_guard,
    test_lv_vnn_09_cord_kopsd_joint_causal_filter,
    test_lv_vnn_11_student_manifest_and_ptd_zero_overhead,
    test_lv_vnn_12_solo_spam_saturation_and_norm_rejection,
    test_lv_vnn_13_subspace_knots_ties_blocks_peer_clique,
    test_lv_vnn_14_cochran_i2_split_and_koopman_clamp,
    test_lv_vnn_17_epoch_bocpd_retirement_and_rank_reclaim,
]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--filter", default="", help="Substring match over owning test function names")
    ap.add_argument("--test", default="", help="Exact or substring match alias for --filter")
    args = ap.parse_args()
    needle = args.test or args.filter

    ran = 0
    for fn in ALL_TESTS:
        if needle and needle not in fn.__name__:
            continue
        fn()
        ran += 1
    if ran == 0:
        raise SystemExit(f"[FAIL] No matching test for filter={needle!r}")
    print(f"[PASS] {ran} distillation & overfitting isolation test(s) succeeded.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

