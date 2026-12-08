import json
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

    def test_commercial_quarantine_and_pickle_gate(self) -> None:
        dirty = self._post(
            "/audit",
            {
                "files": [
                    "checkpoints/antelopev2/glintr100.onnx",
                    "Stand-In_wan2.2_T2V_A14B_high.ckpt",
                    "Wan2.2-TI2V-5B.safetensors",
                ],
                "purge_antelopev2": False,
                "check_safetensors": True,
            },
        )
        self.assertFalse(dirty["license_clean"])
        self.assertGreaterEqual(dirty["pickle_count"], 1)

        clean = self._post("/audit", {"purge_antelopev2": True, "check_safetensors": True})
        self.assertTrue(clean["license_clean"])
        self.assertEqual(clean["face_detector"], "yunet_mit")
        self.assertEqual(clean["pickle_count"], 0)

    def test_evict_zero_and_privacy_zeroize(self) -> None:
        ev = self._post("/lease/evict", {"abort_policy": "checkpoint_chunk", "target_lease": "stage_pinned_lock"})
        self.assertEqual(ev["sidecar_vram_mb"], 0.0)
        self.assertEqual(ev["mode"], "disk_queue_only")
        self.assertTrue(ev["lease_ok"])

        priv = self._post("/privacy/epoch", {"privacy_epoch": 1})
        self.assertEqual(priv["nonzero_latent_bytes"], 0)
        self.assertEqual(priv["sidecar_vram_mb"], 0.0)

    def test_vace_4k_plus_1_and_rgbad_jfa_cache(self) -> None:
        pv = self._post("/vace/preview", {"slice_unit_s": 10, "fps": 24, "prompt": "네온 스포트라이트 댄서"})
        self.assertEqual(pv["preflight"]["gpu_calls"], 0)
        self.assertEqual(pv["preflight"]["verdict"], "lighting_stripped")
        self.assertTrue(all(c["num_frames"] % 4 == 1 for c in pv["chunks"]))
        self.assertEqual(pv["stand_in_scale"], 0.5)
        self.assertEqual(pv["vace_scale"], 0.8)

        bake = self._post("/rgbad/bake", {"jfa_radius_px": 32})
        self.assertEqual(bake["orphaned_rgba_remaining"], 0)
        self.assertEqual(bake["phantom_proxy_remaining"], 0)
        self.assertGreater(bake["jfa_extrapolated_pixels"], 0)
        cached = list(Path(self.tmpdir.name).glob("rgbad_*.bin"))
        self.assertEqual(len(cached), 1)


if __name__ == "__main__":
    unittest.main()
