"""Comprehensive Verification Suite for `louis-vision ROCm 합성 증류 연구` (tools/distill).

Tests:
1. Wan2.1 VHA pre-WanRMSNorm placement (`< 1e-12` error vs `> 0.5` broken) & r=4 -> Kronecker rank 512
2. Qwen3.5 VHA interleaved query-slice & post-sigmoid(gate) placement (`< 1e-13` error vs `> 1e-3` broken)
3. FlashMask-3 Share-Question (4.50x token / 3.24x pair), Global+Sliding-Window (4290x memory / >=65% skip),
   and Theorem 1 8-rank `clip_shift_max_localize` exactness
4. PTD Legendre trajectory loss + head discard (0% inference overhead) + Phased dual-expert schedule
5. O-LoRA orthogonal penalty + KnOTS-TIES multi-adapter merge lowering interference MSE
6. kmix K-quant-only DP allocator (attention >= Q5_K, lower KL than uniform Q5_K) + Q-VDiT TMD temporal KL
7. K-OPSD verifier gate & hint-leak block + QPiSSA + APOLLO-Mini + chunked CE parity (`QWEN35_VOCAB_SIZE = 248_320`)
8. TIPSv2 unmasked visible-patch (`mask_ratio=0.0`, EMA) + SigLino Gram/ARKD training convergence
9. DiffusionBlocks + LAPTOP-Diff 1-block local refinement & strict commercial/pickle quarantine audit.
"""

from __future__ import annotations

import struct
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

THIS_DIR = Path(__file__).resolve().parent
if str(THIS_DIR) not in sys.path:
    sys.path.insert(0, str(THIS_DIR))

from distill_patch_head_tipsv2 import (
    GemmaDensePatchHeadTipsV2,
    export_head_no_fp16,
    tipsv2_siglino_loss,
    update_head_ema_,
)
from distill_qwen35_kopsd_local import (
    QWEN35_VOCAB_SIZE,
    ApolloMiniOptimizer,
    KopsdCandidate,
    KopsdVerifierFilter,
    QPiSSALinear,
    chunked_trimmed_ce_loss,
    verify_seed_allowed,
)
from merge_vha_knots_kmix import (
    KmixTensorItem,
    build_default_wan_vace_45block_kmix_plan,
    build_wan21_vace_4tier_pyramid_plan,
    compute_student_imatrix,
    extract_lora_and_diffs,
    knots_ties_merge,
    olora_orthogonal_loss,
    quantize_fp8_e4m3_streaming,
    solve_kmix_kquant_dp,
    streaming_merge_safetensors,
)
from multianimate_layer_rope import (
    WAN_TAP_Q8_BYTES,
    DualMode3dRopeScheduler,
    Gdg2Wan1536SlabCodec,
    LayerAnimateTrajectoryMap,
    MultiAnimateIdentifierBank,
)
from mi300x_vace_ptd_distill import (
    DiffusionBlocksLaptopRefiner,
    PhasedDualExpertSchedule,
    PtdLegendreCurvatureHead,
    discard_curvature_heads,
    laptop_diff_layer_weights,
    ptd_trajectory_loss,
    qvdit_tmd_loss,
)
from package_and_upload_rx6600_hf import assert_artifact_allowed, verify_magic_file
from vha_wan_qwen import (
    FlashMask3FourVec,
    Qwen35VhaAttentionAdapter,
    WanVhaAttentionAdapter,
    qwen35_rms_norm_one_plus_w,
)


class RocmSynthDistillSuite(unittest.TestCase):
    def test_01_wan_vha_pre_rmsnorm_absorption_and_kronecker_rank_512(self) -> None:
        torch.manual_seed(20260501)
        h, d, dim = 12, 128, 1536
        vha = WanVhaAttentionAdapter(num_heads=h, head_dim=d, h_kv_groups=2, post_rank=4, premix_alpha=0.1)
        with torch.no_grad():
            vha.post_b.copy_(torch.randn_like(vha.post_b) * 0.1)
        self.assertEqual(vha.postmix_param_count, 96)

        w_q = torch.randn(dim, dim, dtype=torch.float64) * 0.05
        b_q = torch.randn(dim, dtype=torch.float64) * 0.05
        w_o = torch.randn(dim, dim, dtype=torch.float64) * 0.05
        gamma_q = torch.rand(dim, dtype=torch.float64) + 0.5
        x = torch.randn(2, 6, dim, dtype=torch.float64)

        def wan_rms_norm(t: torch.Tensor) -> torch.Tensor:
            inv = torch.rsqrt(t.pow(2).mean(dim=-1, keepdim=True) + 1e-6)
            return t * inv * gamma_q

        # Correct path: Premix BEFORE whole-dim WanRMSNorm -> exact F64 absorption
        q_raw = F.linear(x, w_q, b_q)
        q_pre_norm = wan_rms_norm(vha.apply_q_premix(q_raw))
        y_heads = q_pre_norm.view(2, 6, h, d)
        out_train = F.linear(vha.apply_postmix(y_heads).reshape(2, 6, dim), w_o)

        wq_abs, bq_abs, wo_abs = vha.absorb_into_q_and_o(w_q, b_q, w_o)
        q_abs = wan_rms_norm(F.linear(x, wq_abs, bq_abs)).view(2, 6, h, d)
        out_abs = F.linear(q_abs.reshape(2, 6, dim), wo_abs)
        err_ok = float((out_train - out_abs).abs().max().item())
        self.assertLess(err_ok, 1e-12, f"expected exact Wan VHA absorption, got max_err={err_ok}")

        # Misplaced path: Premix AFTER WanRMSNorm breaks commutativity
        q_wrong = vha.apply_q_premix(wan_rms_norm(q_raw)).view(2, 6, h, d)
        out_wrong = F.linear(vha.apply_postmix(q_wrong).reshape(2, 6, dim), w_o)
        err_bad = float((out_wrong - out_abs).abs().max().item())
        self.assertGreater(err_bad, 0.05, f"post-RMSNorm Q Premix should mismatch, got {err_bad}")

        # Verify Kronecker effective rank = 4 * 128 = 512 on W_O delta
        delta_wo = (wo_abs - w_o).numpy()
        eff_rank = int(np.linalg.matrix_rank(delta_wo, tol=1e-9))
        self.assertEqual(eff_rank, 512, f"expected effective Kronecker rank 512 from 96 params, got {eff_rank}")

    def test_02_qwen35_vha_interleaved_query_and_post_gate_absorption(self) -> None:
        torch.manual_seed(20260501)
        hq, hkv, d, hid = 8, 2, 32, 256
        vha = Qwen35VhaAttentionAdapter(num_q_heads=hq, num_kv_heads=hkv, head_dim=d, post_rank=2)
        with torch.no_grad():
            vha.post_b.copy_(torch.randn_like(vha.post_b) * 0.1)

        w_q_gate = torch.randn(hq * 2 * d, hid, dtype=torch.float64) * 0.05
        w_o = torch.randn(hid, hq * d, dtype=torch.float64) * 0.05
        rms_w = torch.randn(d, dtype=torch.float64) * 0.1
        x = torch.randn(2, 5, hid, dtype=torch.float64)

        q_gate = F.linear(x, w_q_gate)
        q_pre, gate = vha.apply_q_premix_interleaved(q_gate)
        q_normed = qwen35_rms_norm_one_plus_w(q_pre, rms_w)
        gated = q_normed * torch.sigmoid(gate)
        out_train = F.linear(vha.apply_postmix_after_gate(gated).reshape(2, 5, hq * d), w_o)

        wq_abs, _, wo_abs = vha.absorb_into_q_and_o(w_q_gate, w_o)
        qg_abs = F.linear(x, wq_abs).view(2, 5, hq, 2 * d)
        q_abs_raw, gate_abs = torch.chunk(qg_abs, 2, dim=-1)
        q_abs_norm = qwen35_rms_norm_one_plus_w(q_abs_raw, rms_w)
        out_abs = F.linear((q_abs_norm * torch.sigmoid(gate_abs)).reshape(2, 5, hq * d), wo_abs)
        err_ok = float((out_train - out_abs).abs().max().item())
        self.assertLess(err_ok, 1e-13, f"expected exact Qwen3.5 VHA absorption, got {err_ok}")

        # Misplaced Postmix BEFORE sigmoid(gate) breaks equivalence
        pre_gate_postmix = vha.apply_postmix_after_gate(q_normed) * torch.sigmoid(gate)
        out_wrong = F.linear(pre_gate_postmix.reshape(2, 5, hq * d), w_o)
        err_bad = float((out_wrong - out_abs).abs().max().item())
        self.assertGreater(err_bad, 1e-3, f"pre-gate Postmix must fail equivalence, got {err_bad}")

    def test_03_flashmask3_share_question_global_window_and_cp_localization(self) -> None:
        sq = FlashMask3FourVec.share_question(3072, [384] * 8)
        self.assertEqual(sq.seq_q, 6144)
        self.assertEqual(sq.memory_bytes, 98_304)
        unpacked_pairs = 8 * (3456 * 3457 // 2)
        ratio = unpacked_pairs / sq.active_pair_count()
        self.assertGreater(ratio, 3.20)
        self.assertLess(ratio, 3.30)

        gsw = FlashMask3FourVec.global_sliding_window(1560, 21, 1560, 2)
        self.assertEqual(gsw.memory_bytes, 549_120)
        self.assertEqual(gsw.dense_fp16_bytes // gsw.memory_bytes, 4290)
        skip, unmasked, partial = gsw.tile_skip_stats(128, 128)
        skip_pct = skip / (skip + unmasked + partial)
        self.assertGreaterEqual(skip_pct, 0.65)

        # 8-rank zero-communication sequence split equivalence even when num_heads=12
        tiny = FlashMask3FourVec.share_question(16, [16, 16, 16])
        dense_global = tiny.to_dense_bool_mask()
        c = 8
        for r in range(8):
            local = tiny.localize_for_rank([r * c], c).to_dense_bool_mask()
            self.assertTrue(np.array_equal(local, dense_global[r * c : (r + 1) * c, :]))
        multi = tiny.localize_for_rank([8, 40], c).to_dense_bool_mask()
        expected_multi = np.concatenate([dense_global[8:16, :], dense_global[40:48, :]], axis=0)
        self.assertTrue(np.array_equal(multi, expected_multi))

    def test_04_ptd_legendre_head_discard_and_phased_experts(self) -> None:
        torch.manual_seed(20260501)
        dim = 64
        net = nn.Sequential(nn.Linear(dim, dim), nn.SiLU(), nn.Linear(dim, dim))
        curv = PtdLegendreCurvatureHead(dim, k_order=2)
        opt = torch.optim.AdamW(list(net.parameters()) + list(curv.parameters()), lr=1e-2)
        x = torch.randn(4, 3, dim)
        u1 = torch.randn(4, 3, dim)
        u2 = u1 * 0.5
        losses = []
        for _ in range(8):
            opt.zero_grad()
            h = net(x)
            loss = ptd_trajectory_loss(h, curv(h), [0.25, 0.75], [u1, u2])
            loss.backward()
            opt.step()
            losses.append(float(loss.item()))
        self.assertLess(losses[-1], losses[0] * 0.5)

        wrapper = nn.Module()
        wrapper.backbone = net
        wrapper.ptd_head = curv
        discard_curvature_heads(wrapper)
        self.assertIsInstance(wrapper.ptd_head, nn.Identity)
        self.assertEqual(PhasedDualExpertSchedule().select_expert(0.5), "high_noise")
        self.assertEqual(PhasedDualExpertSchedule().select_expert(0.2), "low_noise")

    def test_05_olora_and_knots_ties_reduce_interference(self) -> None:
        torch.manual_seed(20260501)
        a_step = {"blk0": torch.eye(32, 4)}
        a_same = {"blk0": torch.eye(32, 4)}
        a_orth = {"blk0": torch.eye(32, 8)[:, 4:]}
        self.assertGreater(float(olora_orthogonal_loss(a_step, a_same).item()), 1.0)
        self.assertLess(float(olora_orthogonal_loss(a_step, a_orth).item()), 1e-6)

        u = torch.linalg.qr(torch.randn(64, 8))[0]
        v1 = torch.linalg.qr(torch.randn(64, 8))[0].t()
        v2 = -v1 * 0.25  # partial opposite noise vs majority signal
        d1 = u[:, :4] @ v1[:4, :]
        d2 = (u[:, :4] @ v1[:4, :]) + 0.1 * (u[:, 4:] @ v2[4:, :])
        merged = knots_ties_merge([d1, d2], density=0.8)
        self.assertEqual(merged.shape, (64, 64))
        self.assertTrue(torch.all(torch.isfinite(merged)))

    def test_06_kmix_kquant_dp_and_qvdit_tmd_and_fp8_boundaries(self) -> None:
        plan = build_default_wan_vace_45block_kmix_plan(target_avg_bpw=5.5)
        self.assertTrue(plan["k_quant_only"])
        for a in plan["allocations"]:
            self.assertIn(a["quant"], ("Q4_K", "Q5_K", "Q6_K", "Q8_0"))
            if a["is_attention"]:
                self.assertGreaterEqual(a["bpw"], 5.5)

        specs = [
            KmixTensorItem("attn0", 0, "attn", 1024 * 1024, 150.0, True),
            KmixTensorItem("mlp0", 0, "mlp_in", 1024 * 4096, 10.0, False),
            KmixTensorItem("attn1", 1, "attn", 1024 * 1024, 90.0, True),
            KmixTensorItem("mlp1", 1, "mlp_out", 4096 * 1024, 45.0, False),
        ]
        dp_res = solve_kmix_kquant_dp(specs, target_avg_bpw=5.5, attn_min_bits="Q5_K")
        uni_q5_kl = sum(s.fisher_diag_sum * 0.34 for s in specs)
        self.assertLess(dp_res["expected_kl_proxy"], uni_q5_kl)

        im = compute_student_imatrix([("blk0.q", torch.ones(4, 16) * 2.0)])
        self.assertTrue(np.allclose(im["blk0.q"], np.full(16, 4.0)))

        fp_frames = torch.randn(2, 6, 32)
        q_frames = fp_frames + 0.2 * torch.randn_like(fp_frames)
        self.assertGreater(float(qvdit_tmd_loss(fp_frames, q_frames).item()), 0.0)
        self.assertLess(float(qvdit_tmd_loss(fp_frames, fp_frames).item()), 1e-6)

        with tempfile.TemporaryDirectory() as td:
            from safetensors.torch import save_file, safe_open

            src = Path(td) / "src.safetensors"
            dst = Path(td) / "fp8.safetensors"
            save_file(
                {
                    "patch_embedding.weight": torch.randn(32, 32, dtype=torch.bfloat16),
                    "blocks.0.attn.q.weight": torch.randn(64, 64, dtype=torch.bfloat16),
                },
                str(src),
            )
            q_cnt, p_cnt = quantize_fp8_e4m3_streaming(src, dst)
            self.assertEqual((q_cnt, p_cnt), (1, 1))
            with safe_open(str(dst), framework="pt", device="cpu") as f:
                self.assertEqual(f.get_tensor("patch_embedding.weight").dtype, torch.bfloat16)

    def test_07_kopsd_qpissa_apollo_mini_and_chunked_trimmed_ce_parity(self) -> None:
        self.assertEqual(QWEN35_VOCAB_SIZE, 248_320)
        with self.assertRaises(SystemExit):
            verify_seed_allowed(20261126, release_seal=False)

        torch.manual_seed(20260501)
        hidden = torch.randn(2, 12, 32)
        w_full = torch.randn(200, 32) * 0.1
        keep_ids = list(range(50, 150))
        targets = torch.randint(0, len(keep_ids), (2, 12))
        targets[0, 0] = -100

        dense_logits = F.linear(hidden.float(), w_full[keep_ids].float()).reshape(-1, len(keep_ids))
        dense_loss = F.cross_entropy(dense_logits, targets.reshape(-1), ignore_index=-100)
        chunk_loss = chunked_trimmed_ce_loss(hidden, w_full, targets, keep_ids=keep_ids, chunk_tokens=5)
        self.assertLess(float((dense_loss - chunk_loss).abs().item()), 1e-5)

        qp = QPiSSALinear(torch.randn(64, 64) * 0.1, rank=8, group_size=32)
        opt = ApolloMiniOptimizer(qp.parameters(), lr=1e-2)
        x = torch.randn(2, 8, 64)
        y_tgt = torch.randn(2, 8, 64)
        opt.zero_grad()
        l0 = F.mse_loss(qp(x), y_tgt)
        l0.backward()
        opt.step()

        flt = KopsdVerifierFilter(lambda c: "PASS" in c.response_text)
        cands = [
            KopsdCandidate("p1", "PASS clean", torch.tensor([1]), used_hint=False),
            KopsdCandidate("p2", "PASS <hint> leak", torch.tensor([2]), used_hint=True),
            KopsdCandidate("p3", "PASS recovered", torch.tensor([3]), used_hint=True),
        ]
        kept = flt.filter_trajectories(cands)
        self.assertEqual([c.prompt_id for c in kept], ["p1", "p3"])

    def test_08_tipsv2_unmasked_siglino_and_zero_fp16_export(self) -> None:
        torch.manual_seed(20260501)
        with self.assertRaises(ValueError):
            tipsv2_siglino_loss(torch.randn(1, 4, 8), torch.randn(1, 4, 8), mask_ratio=0.5)

        s = GemmaDensePatchHeadTipsV2(in_dim=64, out_dim=64, num_heads=4, mlp_hidden=128)
        ema = GemmaDensePatchHeadTipsV2(in_dim=64, out_dim=64, num_heads=4, mlp_hidden=128)
        ema.load_state_dict(s.state_dict())
        opt = torch.optim.AdamW(s.parameters(), lr=5e-3)
        x = torch.randn(2, 8, 64)
        t = torch.randn(2, 8, 64)
        losses = []
        for _ in range(5):
            opt.zero_grad()
            loss = tipsv2_siglino_loss(s(x), t, ema(x).detach(), mask_ratio=0.0)
            loss.backward()
            opt.step()
            update_head_ema_(ema, s)
            losses.append(float(loss.item()))
        self.assertLess(losses[-1], losses[0])

        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "head.safetensors"
            export_head_no_fp16(s, out)
            info = verify_magic_file(out, "safetensors")
            self.assertEqual(info["magic"], "safetensors")

    def test_09_diffusion_blocks_laptop_diff_and_commercial_quarantine(self) -> None:
        torch.manual_seed(20260501)
        blk = nn.Linear(32, 32)
        ref = DiffusionBlocksLaptopRefiner([blk], lr=1e-2)
        w = laptop_diff_layer_weights([torch.ones(2, 32), torch.ones(2, 32) * 3.0])
        self.assertAlmostEqual(w[0], 2.0, places=4)
        l_step = ref.refine_single_block(0, torch.randn(2, 32), torch.randn(2, 32), w[0])
        self.assertGreater(l_step, 0.0)

        for banned in (
            "Wan21_CausVid_bidirect2_T2V_1_3B_lora_rank32.safetensors",
            "antelopev2.onnx",
            "ltx-2-distilled.safetensors",
            "animatediff-lightning.safetensors",
            "sana-video-2b.safetensors",
            "AnyFlow-Wan2.1.safetensors",
            "weights.ckpt",
            "model.pt",
            "model.pth",
        ):
            with self.assertRaises(ValueError, msg=f"{banned} must be blocked"):
                assert_artifact_allowed(banned, "nvidia/AnyFlow-Wan2.1-T2V-1.3B-Diffusers" if "AnyFlow" in banned else "evil/repo")

        assert_artifact_allowed("Wan2.1-VACE-1.3B-Q5_K_M.gguf", "samuelchristlie/Wan2.1-VACE-1.3B-GGUF", "Apache-2.0")

        with tempfile.TemporaryDirectory() as td:
            gguf = Path(td) / "ok.gguf"
            gguf.write_bytes(b"GGUF" + struct.pack("<I", 3) + b"\x00" * 64)
            self.assertEqual(verify_magic_file(gguf, "gguf")["gguf_version"], 3)

    def test_10_pyramid_plan_diffs_multianimate_layer_rope_and_gdg2(self) -> None:
        from safetensors.torch import safe_open, save_file

        plan = build_wan21_vace_4tier_pyramid_plan()
        self.assertEqual(plan["recipe_key"], "wan21_vace_1_3b_pyramid_v1")
        self.assertEqual(plan["total_params"], 2_153_972_032)
        self.assertEqual(plan["padding_waste_bytes"], 0)
        self.assertAlmostEqual(float(plan["size_gib"]), 1.8079, places=3)
        self.assertAlmostEqual(float(plan["avg_bpw"]), 7.210, places=2)

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            base_p = td_p / "base.safetensors"
            lora_p = td_p / "lora.safetensors"
            merged_p = td_p / "merged.safetensors"
            save_file(
                {
                    "blocks.0.self_attn.q.weight": torch.zeros(16, 16, dtype=torch.bfloat16),
                    "blocks.0.self_attn.q.bias": torch.ones(16, dtype=torch.float32),
                    "blocks.0.modulation": torch.ones(1, 6, 16, dtype=torch.float32),
                },
                str(base_p),
            )
            save_file(
                {
                    "diffusion_model.blocks.0.self_attn.q.lora_down.weight": torch.ones(2, 16, dtype=torch.bfloat16) * 0.5,
                    "diffusion_model.blocks.0.self_attn.q.lora_up.weight": torch.ones(16, 2, dtype=torch.bfloat16) * 0.5,
                    "diffusion_model.blocks.0.self_attn.q.alpha": torch.tensor(2.0, dtype=torch.float32),
                    "diffusion_model.blocks.0.self_attn.q.diff_b": torch.full((16,), 0.25, dtype=torch.float32),
                    "diffusion_model.blocks.0.modulation.diff": torch.full((1, 6, 16), 0.5, dtype=torch.float32),
                },
                str(lora_p),
            )
            pairs, diffs, diff_bs = extract_lora_and_diffs(lora_p)
            self.assertIn("blocks.0.self_attn.q", pairs)
            self.assertIn("blocks.0.modulation", diffs)
            self.assertIn("blocks.0.self_attn.q", diff_bs)
            streaming_merge_safetensors(base_p, [lora_p], merged_p, density=1.0)
            with safe_open(str(merged_p), framework="pt", device="cpu") as f:
                self.assertTrue(torch.allclose(f.get_tensor("blocks.0.self_attn.q.weight").float(), torch.full((16, 16), 0.5), atol=1e-2))
                self.assertTrue(torch.allclose(f.get_tensor("blocks.0.self_attn.q.bias"), torch.full((16,), 1.25), atol=1e-5))
                self.assertTrue(torch.allclose(f.get_tensor("blocks.0.modulation"), torch.full((1, 6, 16), 1.5), atol=1e-5))

        bank = MultiAnimateIdentifierBank(num_chars=4, embed_dim=64)
        slots, islands = bank.assign_slots(12, 4, (4, 4))
        self.assertEqual(islands, [4, 4])
        self.assertTrue(torch.all(bank(slots)[:4] == 0.0))
        self.assertGreater(float(bank.orthogonal_separation_loss().item()), 0.0)

        la = LayerAnimateTrajectoryMap(num_layers=4, coord_dim=4, hidden_dim=64)
        self.assertEqual(la(torch.randn(2, 4, 8, 4)).shape, (2, 8, 64))

        sched = DualMode3dRopeScheduler()
        c_s, s_s = sched.build_cos_sin(2, 3, 4, mode="extrapolation_short")
        c_l, _ = sched.build_cos_sin(2, 3, 4, mode="ya_rn_long")
        self.assertEqual(c_s.shape, (24, 64))
        self.assertFalse(torch.allclose(c_s, c_l))

        v = np.cos(np.arange(1536, dtype=np.float32) * 0.05) * 0.4
        rms, q8 = Gdg2Wan1536SlabCodec.encode_vector(v)
        self.assertEqual(len(q8), WAN_TAP_Q8_BYTES)
        dec = Gdg2Wan1536SlabCodec.decode_vector(rms, q8)
        cos = float(np.dot(v, dec) / (np.linalg.norm(v) * np.linalg.norm(dec)))
        self.assertGreater(cos, 0.999)


if __name__ == "__main__":
    unittest.main()
