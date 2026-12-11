import json
import subprocess
import sys
import tempfile
import threading
import unittest
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import video_sidecar as vs  # noqa: E402


class VideoSidecarTestCase(unittest.TestCase):
    def setUp(self) -> None:
        self.tmpdir = tempfile.TemporaryDirectory()
        self.server = vs.create_server("127.0.0.1", 0, Path(self.tmpdir.name))
        self.port = self.server.server_port
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.tmpdir.cleanup()

    def _post(self, route: str, body: dict) -> dict:
        req = urllib.request.Request(
            f"http://127.0.0.1:{self.port}{route}",
            data=json.dumps(body).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=5) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def test_loopback_only_validation(self) -> None:
        self.assertEqual(vs.validate_loopback_host("127.0.0.1"), "127.0.0.1")
        self.assertEqual(vs.validate_loopback_host("::1"), "::1")
        for bad in ("0.0.0.0", "8.8.8.8", "192.168.1.50"):
            with self.assertRaises(ValueError):
                vs.validate_loopback_host(bad)

    def test_commercial_quarantine_and_rx6600_banned_models(self) -> None:
        dirty = self._post(
            "/audit",
            {
                "files": [
                    "checkpoints/antelopev2/glintr100.onnx",
                    "Stand-In_wan2.2_T2V_A14B_high.ckpt",
                    "Wan2.2-TI2V-5B.safetensors",
                    "Wan21_CausVid_bidirect2_T2V_1_3B_lora_rank_32.safetensors",
                    "LTX-Video-2B-0.9.7-distilled.gguf",
                    "AnimateDiff-Lightning-4step.safetensors",
                    "lightvaew2_1.pth",
                    "wan2.1_t2v_1.3b-q4_k_m.gguf",
                ],
                "purge_antelopev2": False,
                "check_safetensors": True,
            },
        )
        self.assertFalse(dirty["license_clean"])
        self.assertGreaterEqual(dirty["pickle_count"], 2)
        self.assertGreaterEqual(len(dirty["blocked_reasons"]), 8)

        # Verify `.ckpt`/`.pkl` bypass regression stays sealed even when purge_antelopev2=True
        ckpt_blocked = self._post(
            "/audit",
            {
                "files": ["Stand-In_wan2.2_T2V_A14B_high.ckpt", "bad_weights.pkl"],
                "purge_antelopev2": True,
                "check_safetensors": True,
            },
        )
        self.assertFalse(ckpt_blocked["license_clean"])
        self.assertEqual(ckpt_blocked["pickle_count"], 2)

        # Disk scanning on model_dir verifies real GGUF magic headers
        with tempfile.TemporaryDirectory() as mdir:
            mp = Path(mdir)
            (mp / "good.gguf").write_bytes(b"GGUF\x03\x00\x00\x00" + b"\x00" * 16)
            (mp / "bad_header.gguf").write_bytes(b"NOTG\x00\x00\x00\x00" + b"\x00" * 16)
            scan = self._post("/audit", {"model_dir": str(mp), "check_safetensors": True})
            self.assertFalse(scan["license_clean"])
            self.assertTrue(any("bad_header.gguf" in r for r in scan["blocked_reasons"]))

        clean = self._post(
            "/audit",
            {
                "purge_antelopev2": True,
                "check_safetensors": True,
                "hardware_profile": "local_8gb_vulkan_single_backbone",
            },
        )
        self.assertTrue(clean["license_clean"])
        self.assertEqual(clean["face_detector"], "yunet_mit")
        self.assertEqual(clean["idle_vram_mb"], 0.0)
        self.assertEqual(clean["pickle_count"], 0)
        self.assertTrue(vs.verify_gguf_header(b"GGUF\x03\x00\x00\x00"))
        self.assertFalse(vs.verify_gguf_header(b"PK\x03\x04\x00\x00\x00\x00"))

    def test_evict_zero_and_gate_e4_scratch_wipe(self) -> None:
        scratch_dir = Path(self.tmpdir.name) / "scratch"
        scratch_dir.mkdir(parents=True, exist_ok=True)
        scratch_npy = scratch_dir / "vace_mask.npy"
        scratch_npy.write_bytes(b"\xAB" * 256)
        partial_mp4 = scratch_dir / "partial_bake.mp4"
        partial_mp4.write_bytes(b"\xEF" * 128)
        ev = self._post("/lease/evict", {"abort_policy": "checkpoint_chunk", "target_lease": "stage_pinned_lock"})
        self.assertEqual(ev["sidecar_vram_mb"], 0.0)
        self.assertEqual(ev["mode"], "disk_queue_only")
        self.assertEqual(ev["scratch_files_zeroized"], 2)
        self.assertFalse(scratch_npy.exists())
        self.assertFalse(partial_mp4.exists())
        self.assertTrue(ev["lease_ok"])

        # /rgbad/bake must be blocked while stage_pinned_lock is active
        blocked_bake = self._post("/rgbad/bake", {"jfa_radius_px": 32})
        self.assertFalse(blocked_bake["ok"])
        self.assertEqual(blocked_bake["verdict"], "disk_queue_only")

        scratch_tmp = Path(self.tmpdir.name) / "scratch_latent.tmp"
        scratch_tmp.write_bytes(b"\xCD" * 128)
        priv = self._post("/privacy/epoch", {"privacy_epoch": 1})
        self.assertEqual(priv["nonzero_latent_bytes"], 0)
        self.assertEqual(priv["scratch_files_zeroized"], 1)
        self.assertFalse(scratch_tmp.exists())
        self.assertEqual(priv["sidecar_vram_mb"], 0.0)

    def test_vace_4k_plus_1_dgl_flags_motion_zones_and_rgbad_lru(self) -> None:
        self.assertTrue(vs.DGL_SCRIPT_PATH.is_file(), "louis_vace_1_3b.dgl must exist")
        pv = self._post("/vace/preview", {"slice_unit_s": 10, "fps": 24, "prompt": "네온 스포트라이트 댄서", "tier": "main_precision"})
        self.assertEqual(pv["preflight"]["gpu_calls"], 0)
        self.assertEqual(pv["preflight"]["verdict"], "lighting_stripped")
        self.assertFalse(pv["executed"])
        self.assertTrue(all(c["num_frames"] % 4 == 1 for c in pv["chunks"]))
        cmd = pv["dgl_cmd"]
        self.assertIn("--run-once", cmd)
        self.assertIn("--diffusion-fa", cmd)
        self.assertIn("--lora-apply-mode", cmd)
        self.assertIn("auto,vae=on", cmd)
        self.assertIn("--mmap", cmd)
        self.assertIn("easycache", cmd)
        self.assertTrue(any(a.startswith("prompt=") for a in cmd))

        zb = self._post("/vace/preview", {"prompt": "haring dancer", "motion_source": "mixamo_breakdance", "free_disk_gib": 10.0})
        self.assertEqual(zb["preflight"]["verdict"], "blocked_zone_b_motion")
        self.assertEqual(zb["preflight"]["gpu_calls"], 0)

        lowd = self._post("/vace/preview", {"prompt": "haring dancer", "motion_source": "quaternius_ual", "free_disk_gib": 1.8})
        self.assertEqual(lowd["preflight"]["verdict"], "blocked_disk_low")

        bake = self._post("/rgbad/bake", {"jfa_radius_px": 32})
        self.assertTrue(bake["ok"])
        self.assertEqual(bake["bytes_per_pixel"], 6)
        self.assertEqual(bake["orphaned_rgba_remaining"], 0)
        self.assertEqual(bake["phantom_proxy_remaining"], 0)
        self.assertGreater(bake["jfa_extrapolated_pixels"], 0)
        self.assertLessEqual(bake["compressed_bytes"], bake["raw_bytes"])
        cached = list(Path(self.tmpdir.name).glob("rgbad_*.bin"))
        self.assertEqual(len(cached), 1)

    def test_runner_exec_and_real_dgl_check_if_installed(self) -> None:
        runner = vs.SdCppDglRunner()
        ok_res = runner.run([sys.executable, "-c", "print('runner_ok')"], timeout_s=10)
        self.assertEqual(ok_res["exit_code"], 0)
        self.assertIn("runner_ok", ok_res["stdout_tail"])

        sd_cli = vs.DEFAULT_STACK_DIR / "bin" / "sd-cli.exe"
        if sd_cli.is_file():
            chk = subprocess.run(
                [str(sd_cli), "-M", "dgl", "--check", "--script", str(vs.DGL_SCRIPT_PATH)],
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertEqual(chk.returncode, 0, msg=chk.stderr)

    def test_repair_wan_conv3d_gguf_header_and_bf16(self) -> None:
        import struct

        with tempfile.TemporaryDirectory() as td:
            src = Path(td) / "mini.gguf"
            dst = Path(td) / "mini.sdcpp.gguf"
            name = b"patch_embedding.weight"
            dims = (2, 2, 16, 4)  # 256 elems, squeezed T=1
            # Build minimal GGUF v3 header (1 tensor, 0 kv, alignment=32)
            hdr = bytearray()
            hdr += b"GGUF"
            hdr += struct.pack("<IQQ", 3, 1, 0)
            hdr += struct.pack("<Q", len(name)) + name
            hdr += struct.pack("<I", 4) + struct.pack("<4Q", *dims)
            hdr += struct.pack("<IQ", 30, 0)  # ttype=30 BF16, rel_off=0
            pad = (-len(hdr)) % 32
            hdr += b"\x00" * pad
            # BF16 for 1.0f is 0x3F80
            payload = struct.pack("<256H", *([0x3F80] * 256))
            src.write_bytes(bytes(hdr) + payload)

            rep = vs.repair_wan_conv3d_gguf(src, dst, convert_bf16_to_f16=True)
            self.assertEqual(len(rep["conv_patched"]), 1)
            self.assertEqual(rep["bf16_converted"], 1)
            with dst.open("rb") as fh:
                fh.read(4 + 20)
                nlen = struct.unpack("<Q", fh.read(8))[0]
                fh.read(nlen)
                nd = struct.unpack("<I", fh.read(4))[0]
                new_dims = struct.unpack(f"<{nd}Q", fh.read(8 * nd))
                new_ty, _ = struct.unpack("<IQ", fh.read(12))
            self.assertEqual(new_dims, (2, 2, 1, 64))
            self.assertEqual(new_ty, 1)

    def test_lz4b_parity_sha256_pinning_rule6_snap_and_router_yield_wire(self) -> None:
        import hashlib
        import socket

        # 1. LZ4B exact binary format parity with Rust xr_video_gen::compress_rgbad_lz4_block
        raw = b"\x00" * 500 + bytes([228, 35, 34, 255]) * 6 + b"\x00" * 400
        enc = vs.compress_rgbad_lz4b(raw)
        self.assertEqual(enc[:4], b"LZ4B")
        self.assertLess(len(enc), len(raw) // 4)
        self.assertEqual(vs.decompress_rgbad_lz4b(enc), raw)

        # 2. SHA-256 hash pinning in /audit
        with tempfile.TemporaryDirectory() as mdir:
            mp = Path(mdir)
            wf = mp / "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf"
            data = b"GGUF\x03\x00\x00\x00" + b"\x11" * 64
            wf.write_bytes(data)
            good_sha = hashlib.sha256(data).hexdigest()
            ok_rep = self._post("/audit", {"model_dir": str(mp), "expected_sha256": {wf.name: good_sha}})
            self.assertTrue(ok_rep["license_clean"])
            bad_rep = self._post("/audit", {"model_dir": str(mp), "expected_sha256": {wf.name: "0" * 64}})
            self.assertFalse(bad_rep["license_clean"])
            self.assertTrue(any("SHA-256" in r for r in bad_rep["blocked_reasons"]))
            self.assertEqual(self._post("/rgbad/bake", {"jfa_radius_px": 32})["verdict"], "blocked_quarantine")
            self._post("/audit", {"model_dir": str(mp), "expected_sha256": {wf.name: good_sha}})

        # 3. Rule 6 K-Means snap + LZ4B in /rgbad/bake
        bake = self._post("/rgbad/bake", {"jfa_radius_px": 32, "haring_rule6_snap": True})
        self.assertEqual(bake["codec"], "lz4b")
        self.assertGreaterEqual(bake["rule6_purity_ratio"], 0.995)
        self.assertEqual(bake["rule6_outline_gap_px"], 0)

        # 4. Line-delimited JSON LoopbackWireMsg RequestVideoBakeYield on 127.0.0.1:0
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        port = srv.getsockname()[1]
        captured: list[dict] = []

        def _serve_one() -> None:
            conn, _ = srv.accept()
            with conn:
                line = conn.recv(4096).decode("utf-8").strip()
                captured.append(json.loads(line))
                conn.sendall(
                    (
                        json.dumps(
                            {
                                "op": "ack_video_bake_yield",
                                "stage": "preview_sub",
                                "available_vram_mib": 5826,
                                "louis_resident_mb": 1150.0,
                                "vision_tower_loaded": False,
                            }
                        )
                        + "\n"
                    ).encode("utf-8")
                )

        t = threading.Thread(target=_serve_one, daemon=True)
        t.start()
        res = vs.request_video_bake_yield("preview_sub", router_port=port, timeout_s=2.0)
        t.join(timeout=2.0)
        srv.close()
        self.assertTrue(res["contacted"])
        self.assertEqual(res["protocol"], "loopback_wire_json")
        self.assertEqual(captured[0]["op"], "request_video_bake_yield")
        self.assertEqual(captured[0]["stage"], "preview_sub")


if __name__ == "__main__":
    unittest.main()
