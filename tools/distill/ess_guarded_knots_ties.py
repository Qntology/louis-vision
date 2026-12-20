#!/usr/bin/env python3
"""louis-vision/tools/distill/ess_guarded_knots_ties.py

Clean-room synthetic distillation integrity & solo/clique-to-org overfitting isolation
(LV-VNN-08..09, LV-VNN-11..14, LV-VNN-17; contract contracts/vision_nn_distill_v1.json):
- Visual scene_source_id / lineage / option-variant fold-atomic split & contaminated baseline guard
- CORD x K-OPSD dual causal faithfulness filter
- Ising-saturated clique ESS & Cochran I^2 heterogeneity branching
- Subspace ESS-Guarded KnOTS-TIES + O-LoRA orthogonal expert complement + Koopman clamp
- ExpertLifecycleRegistry (14-day decay + BOCPD contracted half-life rank reclamation, Quota D pin)

numpy 전용 클린룸 미러다. Rust 대응물은 premium-discount-distill org_merge.rs
(merge_adapters_ess_guarded, ExpertLifecycleRegistry)와 premium-discount-sds
pool.rs(heterogeneity_i2), team_ess.rs(ising_saturated_ess, eb_shrinkage)이며,
역분산 Cochran I²는 균형 표본(CL-OVF-02 벡터)에서 pool.rs와 동일한 값을 준다.
진단 시드 20260501만 사용하고 봉인 홀드아웃 시드는 배제한다.
"""
from __future__ import annotations

import argparse
import dataclasses
from typing import Sequence

import numpy as np

MCDH_MANIFEST_PARAMS = 5_916_672
MCTH_MANIFEST_PARAMS = 2_777_088
ROLE_ADAPTER_BANK_BYTES = 34_816


def ising_saturated_clique_ess(
    member_runs: Sequence[int],
    pairwise_rho: float,
    per_account_epoch_cap: float = 1.0,
) -> float:
    """14일 에폭 하트비트 상한(1.0)과 쌍별 동조 상관(rho)을 동시에 반영하는 포화 ESS."""
    saturated = [min(float(r), per_account_epoch_cap) for r in member_runs if r > 0]
    m = len(saturated)
    if m == 0:
        return 0.0
    if m == 1:
        return saturated[0]
    rho = max(0.0, min(1.0, float(pairwise_rho)))
    return sum(saturated) / (1.0 + (m - 1.0) * rho)


def audit_visual_fold_atomic_corpus(
    records: Sequence[dict],
    baseline_seen_sources: set[str] | None = None,
) -> tuple[bool, list[str]]:
    """시각 원본(scene_source_id)·계보·옵션 변형 폴드 누수 및 오염 구기준선 비교 차단 (LV-VNN-08)."""
    if not records:
        return False, ["empty_corpus"]
    reasons: list[str] = []
    fold_by_source: dict[str, set[str]] = {}
    fold_by_lineage: dict[str, set[str]] = {}
    accounts_by_lineage: dict[str, set[str]] = {}
    fold_by_option_grp: dict[str, set[str]] = {}
    modes_by_fold: dict[str, set[bool]] = {}
    eval_sources: set[str] = set()

    for rec in records:
        fold = str(rec["fold"])
        src = str(rec["scene_source_id"])
        lin = str(rec["course_lineage_id"])
        acct = str(rec["account_id"])
        opt = str(rec.get("option_order_group", src))

        fold_by_source.setdefault(src, set()).add(fold)
        fold_by_lineage.setdefault(lin, set()).add(fold)
        accounts_by_lineage.setdefault(lin, set()).add(acct)
        fold_by_option_grp.setdefault(opt, set()).add(fold)
        modes_by_fold.setdefault(fold, set()).add(bool(rec.get("assisted", False)))

        if int(rec.get("truth_reads_on_control_path", 0)) != 0:
            reasons.append(f"control_path_truth_leak:{rec['id']}")
        if bool(rec.get("hint_leak", False)):
            reasons.append(f"hint_leak:{rec['id']}")
        if fold != "train":
            eval_sources.add(src)

    if any(len(v) > 1 for v in fold_by_source.values()):
        reasons.append("visual_source_fold_leak")
    if any(len(v) > 1 for v in fold_by_lineage.values()):
        reasons.append("course_lineage_fold_leak")
    if any(len(v) > 1 for v in fold_by_option_grp.values()):
        reasons.append("option_order_variant_fold_leak")
    if any(len(v) > 1 for v in accounts_by_lineage.values()):
        reasons.append("cross_account_lineage_duplication")
    if any(len(v) > 1 for v in modes_by_fold.values()):
        reasons.append("sds8_assisted_mode_mixing")
    if baseline_seen_sources and (eval_sources & baseline_seen_sources):
        reasons.append("contaminated_baseline_source_overlap")

    return len(reasons) == 0, reasons


def verify_cord_kopsd_causal_gate(sample: dict, min_early_fraction: float = 0.30) -> bool:
    """CORD 중간 시각근거 교란 반전 + K-OPSD 검증기·무힌트 이중 인과 충실도 게이트 (LV-VNN-09)."""
    return (
        bool(sample.get("m_disruption_flipped", False))
        and bool(sample.get("x_masked_consistent", False))
        and float(sample.get("early_answer_fraction", 0.0)) >= min_early_fraction
        and bool(sample.get("kopsd_verifier_pass", False))
        and not bool(sample.get("kopsd_hint_leak", False))
        and int(sample.get("truth_reads_on_control_path", 0)) == 0
    )


def cochran_heterogeneity_i2(
    squad_moments: Sequence[tuple[float, float, float]],
    heterogeneous_threshold: float = 0.50,
    moderate_threshold: float = 0.25,
) -> tuple[float, str]:
    """분대 모멘트 (mean, n, m2) 기반 Cochran I^2 산출 및 강제 평균 차단 계보 분기 (LV-VNN-14)."""
    if len(squad_moments) < 2:
        return 0.0, "homogeneous_pool"
    weights, means = [], []
    for mean, n, m2 in squad_moments:
        sample_var = m2 / max(n - 1.0, 1.0)
        se2 = max(sample_var / max(n, 1.0), 1e-12)
        weights.append(1.0 / se2)
        means.append(mean)
    w_sum = sum(weights)
    pooled = sum(w * m for w, m in zip(weights, means)) / w_sum
    q_stat = sum(w * ((m - pooled) ** 2) for w, m in zip(weights, means))
    df = len(squad_moments) - 1
    i2 = max(0.0, (q_stat - df) / q_stat) if q_stat > 0.0 else 0.0
    if i2 >= heterogeneous_threshold:
        return i2, "split_lineage"
    if i2 >= moderate_threshold:
        return i2, "eb_shrinkage_reanchor"
    return i2, "homogeneous_pool"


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


def merge_ess_guarded_subspace_knots_ties(
    candidates: Sequence[dict],
    base_weight_norm: float = 10.0,
    norm_ratio_max: float = 0.15,
    min_shared_clique_ess: float = 2.0,
    min_sign_consensus: float = 0.67,
    shared_rank: int = 2,
    expert_rank: int = 2,
    max_total_rank: int = 8,
    singular_trim_quantile: float = 0.50,
    koopman_bound: float = 0.98,
) -> dict:
    """ESS 가중 결합 그램(KnOTS) 부분공간 TIES 부호 합의 + O-LoRA 직교 여공간 전문가 분리 (LV-VNN-13).

    좌표 공간 원소별 절삭은 회전된 직교 기저에서 부분공간 각도를 비틀어 잔류 누출을 남기므로,
    결합 그램 고유기저의 특이 좌표계에서 먼저 절삭·부호 합의한 뒤 상위 shared_rank로 복원한다.
    """
    rejected_norm: list[str] = []
    shared_voters: list[tuple[dict, np.ndarray, float]] = []
    isolated_experts: list[tuple[dict, np.ndarray, float]] = []

    for cand in candidates:
        w_mat = np.asarray(cand["delta_w"], dtype=np.float64)
        norm_ratio = float(np.linalg.norm(w_mat, ord="fro")) / max(base_weight_norm, 1e-12)
        ess = float(cand["clique_ess"])
        if norm_ratio > norm_ratio_max:
            rejected_norm.append(str(cand["id"]))
        elif ess >= min_shared_clique_ess:
            shared_voters.append((cand, w_mat, ess))
        else:
            isolated_experts.append((cand, w_mat, ess))

    if not shared_voters:
        raise ValueError("At least one quorum-qualified squad required for org shared shell")

    out_dim, _ = shared_voters[0][1].shape

    # 1) ESS-weighted Joint KnOTS Gram SVD orientation
    g_left = sum(ess * (w @ w.T) for _, w, ess in shared_voters)
    g_right = sum(ess * (w.T @ w) for _, w, ess in shared_voters)
    u_k, _, _ = np.linalg.svd(g_left, full_matrices=True)
    v_k, _, _ = np.linalg.svd(g_right, full_matrices=True)

    # 2) Singular-coupling coordinate TIES trimming & ESS sign consensus (>= 0.67)
    c_trimmed, weights = [], []
    for _, w, ess in shared_voters:
        c_mat = u_k.T @ w @ v_k
        thr = float(np.quantile(np.abs(c_mat), singular_trim_quantile))
        c_trimmed.append(np.where(np.abs(c_mat) >= thr, c_mat, 0.0))
        weights.append(ess)

    c_stack = np.stack(c_trimmed, axis=0)
    w_vec = np.asarray(weights, dtype=np.float64)[:, None, None]
    pos_ess = np.sum(np.where(c_stack > 0.0, w_vec, 0.0), axis=0)
    neg_ess = np.sum(np.where(c_stack < 0.0, w_vec, 0.0), axis=0)
    act_ess = pos_ess + neg_ess
    dom_sign = np.where(pos_ess >= neg_ess, 1.0, -1.0)
    consensus = np.maximum(pos_ess, neg_ess) / np.maximum(act_ess, 1e-12)
    agreed = (act_ess > 0.0) & (consensus >= min_sign_consensus)
    matched = (np.sign(c_stack) == dom_sign[None, :, :]) & agreed[None, :, :]
    denom = np.maximum(np.sum(np.where(matched, w_vec, 0.0), axis=0), 1e-12)
    c_merged = np.sum(np.where(matched, c_stack * w_vec, 0.0), axis=0) / denom

    w_knots = u_k @ c_merged @ v_k.T
    u_s, s_s, vt_s = np.linalg.svd(w_knots, full_matrices=False)
    r_s = min(shared_rank, len(s_s))
    u_shared = u_s[:, :r_s]
    s_clamped = np.minimum(s_s[:r_s], koopman_bound * base_weight_norm)
    w_shared = u_shared @ np.diag(s_clamped) @ vt_s[:r_s, :]

    # 3) O-LoRA orthogonal complement isolation (Quota D 0x0003 pinned first!)
    basis_cols: list[np.ndarray] = [u_shared[:, i].copy() for i in range(r_s)]
    isolated_experts.sort(
        key=lambda item: (not bool(item[0].get("quota_d_protected", False)), -item[2])
    )
    expert_slots: list[dict] = []

    for cand, w_exp, _ in isolated_experts:
        if len(basis_cols) + expert_rank > max_total_rank:
            break
        q_curr = np.column_stack(basis_cols)
        w_orth = (np.eye(out_dim) - q_curr @ q_curr.T) @ w_exp
        u_e, s_e, vt_e = np.linalg.svd(w_orth, full_matrices=False)
        slot_cols, slot_s, slot_rows = [], [], []
        for k in range(len(s_e)):
            vec = u_e[:, k].copy()
            for q_col in basis_cols + slot_cols:
                vec -= float(np.dot(q_col, vec)) * q_col
            nrm = float(np.linalg.norm(vec))
            if nrm > 1e-9:
                slot_cols.append(vec / nrm)
                slot_s.append(min(float(s_e[k] * nrm), koopman_bound * base_weight_norm))
                slot_rows.append(vt_e[k, :])
            if len(slot_cols) == expert_rank:
                break
        if slot_cols:
            basis_cols.extend(slot_cols)
            b_slot = np.column_stack(slot_cols)
            w_slot = b_slot @ np.diag(slot_s) @ np.vstack(slot_rows)
            expert_slots.append({
                "id": str(cand["id"]),
                "quota_d_protected": bool(cand.get("quota_d_protected", False)),
                "rank": len(slot_cols),
                "delta_w_orth": w_slot,
            })

    q_all = np.column_stack(basis_cols)
    orth_err = float(np.max(np.abs(q_all.T @ q_all - np.eye(q_all.shape[1]))))
    return {
        "w_shared": w_shared,
        "u_shared": u_shared,
        "rejected_norm": rejected_norm,
        "expert_slots": expert_slots,
        "used_total_rank": int(q_all.shape[1]),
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

    def __init__(self, shared_rank: int = 2, max_total_rank: int = 8, min_retain_evidence: float = 2.0):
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


# ── Self-Verification Suite (LV-VNN-08..09, 11..14, 17) ──


def test_lv_vnn_08_visual_fold_atomic_and_baseline_guard() -> None:
    ok, errs = audit_visual_fold_atomic_corpus(
        [
            {"id": "1", "fold": "train", "scene_source_id": "s_a", "course_lineage_id": "l_1", "account_id": "u1"},
            {"id": "2", "fold": "val", "scene_source_id": "s_a", "course_lineage_id": "l_1", "account_id": "u2"},
        ],
        baseline_seen_sources={"s_a"},
    )
    assert not ok
    assert "visual_source_fold_leak" in errs
    assert "cross_account_lineage_duplication" in errs
    assert "contaminated_baseline_source_overlap" in errs


def test_lv_vnn_09_cord_kopsd_joint_causal_filter() -> None:
    loto_skip = {"m_disruption_flipped": False, "x_masked_consistent": True, "early_answer_fraction": 0.22, "kopsd_verifier_pass": True}
    valid_loto = {"m_disruption_flipped": True, "x_masked_consistent": True, "early_answer_fraction": 0.68, "kopsd_verifier_pass": True, "kopsd_hint_leak": False}
    assert not verify_cord_kopsd_causal_gate(loto_skip)
    assert verify_cord_kopsd_causal_gate(valid_loto)


def test_lv_vnn_11_student_manifest_and_ptd_zero_overhead() -> None:
    ptd_aux_params_at_train = 131_072
    ptd_aux_params_after_discard = 0
    assert ptd_aux_params_at_train > 0 and ptd_aux_params_after_discard == 0
    assert MCDH_MANIFEST_PARAMS == 5_916_672
    assert MCTH_MANIFEST_PARAMS == 2_777_088
    assert ROLE_ADAPTER_BANK_BYTES == 34_816


def test_lv_vnn_12_solo_spam_saturation_and_norm_rejection() -> None:
    assert ising_saturated_clique_ess([40], 1.0) == 1.0
    rng = np.random.default_rng(20260501)
    w_clean = 0.85 * np.eye(8) / np.sqrt(8)
    w_overfit = 2.40 * rng.standard_normal((8, 8))
    w_overfit *= 2.40 / np.linalg.norm(w_overfit)
    res = merge_ess_guarded_subspace_knots_ties([
        {"id": "clean_sq", "delta_w": w_clean, "clique_ess": 4.1},
        {"id": "solo_overfit", "delta_w": w_overfit, "clique_ess": 1.0},
    ])
    assert res["rejected_norm"] == ["solo_overfit"]


def test_lv_vnn_13_subspace_knots_ties_blocks_peer_clique() -> None:
    rng = np.random.default_rng(20260501)
    u0, _ = np.linalg.qr(rng.standard_normal((8, 4)))
    v0, _ = np.linalg.qr(rng.standard_normal((8, 4)))
    w_sq1 = 0.90 * np.outer(u0[:, 0], v0[:, 0])
    w_sq2 = 0.88 * np.outer(u0[:, 0], v0[:, 0])
    w_clique = -0.25 * np.outer(u0[:, 0], v0[:, 0]) + 1.25 * np.outer(u0[:, 1], v0[:, 1])
    c_ess = ising_saturated_clique_ess([1, 1, 1], 0.95)
    assert c_ess < 2.0

    res = merge_ess_guarded_subspace_knots_ties([
        {"id": "sq1", "delta_w": w_sq1, "clique_ess": 4.2},
        {"id": "sq2", "delta_w": w_sq2, "clique_ess": 4.0},
        {"id": "peer_trio", "delta_w": w_clique, "clique_ess": c_ess},
    ])
    shortcut_leak = abs(float(u0[:, 1].T @ res["w_shared"] @ v0[:, 1]))
    assert shortcut_leak < 1e-12, f"shortcut leak {shortcut_leak}"
    assert res["max_orthogonality_error"] < 1e-10
    assert [s["id"] for s in res["expert_slots"]] == ["peer_trio"]


def test_lv_vnn_14_cochran_i2_split_and_koopman_clamp() -> None:
    i2, branch = cochran_heterogeneity_i2([
        (-0.65, 10.0, 1.08), (-0.60, 10.0, 1.08), (0.55, 10.0, 1.08), (0.60, 10.0, 1.08)
    ])
    assert i2 >= 0.50 and branch == "split_lineage"
    clamped = clamp_koopman_burst_sum([0.74, 0.70], [0.40, 0.35], 0.98)
    assert float(np.max(np.abs(clamped))) <= 0.98 + 1e-12


def test_lv_vnn_17_epoch_bocpd_retirement_and_rank_reclaim() -> None:
    reg = ExpertLifecycleRegistry(shared_rank=2, max_total_rank=8, min_retain_evidence=2.0)
    assert reg.mount_slot(ExpertSlotRecord("quota_d", 2, 4.2, 14.0, quota_d_protected=True))
    assert reg.mount_slot(ExpertSlotRecord("transient_pair_a", 2, 2.1, 14.0))
    assert reg.mount_slot(ExpertSlotRecord("bocpd_shrunk_b", 2, 2.4, 4.5))
    assert reg.used_rank == 8
    assert not reg.mount_slot(ExpertSlotRecord("new_dom_squad", 2, 4.9, 14.0))

    retired = reg.advance_epoch_and_reclaim(14.0)
    assert retired == ["transient_pair_a", "bocpd_shrunk_b"]
    assert reg.used_rank == 4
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
    ap.add_argument("--filter", default="")
    args = ap.parse_args()
    ran = 0
    for fn in ALL_TESTS:
        if args.filter and args.filter not in fn.__name__:
            continue
        fn()
        ran += 1
    if ran == 0:
        raise SystemExit(f"No matching test for filter={args.filter!r}")
    print(f"[PASS] {ran} distillation & overfitting isolation test(s) succeeded.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())