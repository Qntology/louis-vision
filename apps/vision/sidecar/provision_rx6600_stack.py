#!/usr/bin/env python3
"""
Gate E0 zero-copy single-stream provisioner for the local 8 GB RX 6600 Vulkan
`Wan2.1-VACE-1.3B` inference stack (`sd-cli.exe` + `Qntology/louis-vision-rx6600-vace-1.3b`).

Streams artifacts directly into `<target>/models` and `<target>/bin` without
double-copying through `~/.cache/huggingface/hub`, checks >= 2.5 GiB free disk
reserve, and validates `GGUF` magic headers + exact byte sizes.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
import time
import urllib.request
import zipfile
from pathlib import Path

HF_BASE = "https://huggingface.co/Qntology/louis-vision-rx6600-vace-1.3b/resolve/main"
SD_CPP_VULKAN_ZIP_URL = (
    "https://github.com/leejet/stable-diffusion.cpp/releases/download/"
    "master-1221-9e2415c/sd-master-9e2415c-bin-win-vulkan-x64.zip"
)
SD_CPP_VULKAN_ZIP_SIZE = 32_625_056
MIN_FREE_RESERVE_BYTES = int(2.5 * 1024 * 1024 * 1024)

MODEL_ARTIFACTS: list[tuple[str, int]] = [
    ("Wan2.1-VACE-1.3B-4Step-Pyramid.gguf", 1_941_290_080),
    ("Wan2.1-VACE-1.3B-Q5_K_M.gguf", 1_631_281_856),
    ("umt5-xxl-encoder-Q3_K_M.gguf", 3_055_097_696),
    ("wan_2.1_vae.safetensors", 253_815_318),
    ("taew2_1.safetensors", 22_642_902),
    ("Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors", 91_233_416),
    ("louis_vace_1_3b_wan22_dual_expert_vha_olora.safetensors", 14_452_804),
    ("louis_vace_1_3b_haring_vha_olora_multianimate.safetensors", 3_765_548),
    ("birefnet_lite_fp16.onnx", 114_538_221),
    ("face_detection_yunet_2023mar.onnx", 232_589),
]


def verify_gguf_header(path: Path) -> bool:
    if not path.is_file():
        return False
    with path.open("rb") as fh:
        head = fh.read(8)
    return len(head) >= 8 and head[:4] == b"GGUF"


def stream_download(url: str, dst: Path, expected_size: int) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.is_file() and dst.stat().st_size == expected_size:
        print(f"SKIP (verified size {expected_size}): {dst.name}", flush=True)
        return

    part = dst.with_name(dst.name + ".part")
    for attempt in range(1, 4):
        existing = part.stat().st_size if part.is_file() else 0
        if existing > expected_size:
            part.unlink()
            existing = 0

        headers = {"User-Agent": "louis-vision-provisioner/1.0"}
        mode = "wb"
        if existing > 0:
            headers["Range"] = f"bytes={existing}-"
            mode = "ab"

        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                status = getattr(resp, "status", 200)
                if existing > 0 and status != 206:
                    existing = 0
                    mode = "wb"
                downloaded = existing
                t0 = time.monotonic()
                with part.open(mode) as fh:
                    while True:
                        chunk = resp.read(4 * 1024 * 1024)
                        if not chunk:
                            break
                        fh.write(chunk)
                        downloaded += len(chunk)
                        dt = max(time.monotonic() - t0, 1e-3)
                        pct = 100.0 * downloaded / max(expected_size, 1)
                        mb_s = (downloaded - existing) / (1024 * 1024 * dt)
                        print(
                            f"\r  {dst.name}: {pct:5.1f}% ({downloaded // (1024 * 1024)}/{expected_size // (1024 * 1024)} MiB @ {mb_s:.1f} MiB/s)",
                            end="",
                            flush=True,
                        )
            print("", flush=True)
            actual = part.stat().st_size
            if actual != expected_size:
                raise RuntimeError(f"Size mismatch for {dst.name}: got {actual}, expected {expected_size}")
            if dst.exists():
                dst.unlink()
            part.replace(dst)
            return
        except Exception as exc:
            print(f"\nWARN attempt {attempt} failed for {dst.name}: {exc}", flush=True)
            if attempt == 3:
                raise
            time.sleep(2 * attempt)


def provision_bin(bin_dir: Path) -> Path:
    bin_dir.mkdir(parents=True, exist_ok=True)
    sd_cli = bin_dir / "sd-cli.exe"
    if sd_cli.is_file():
        print(f"SKIP existing binary: {sd_cli}", flush=True)
        return sd_cli

    zip_path = bin_dir / "sd-vulkan.zip"
    stream_download(SD_CPP_VULKAN_ZIP_URL, zip_path, SD_CPP_VULKAN_ZIP_SIZE)
    with zipfile.ZipFile(zip_path, "r") as zf:
        for member in zf.infolist():
            if member.is_dir():
                continue
            name = Path(member.filename).name
            if name.lower().endswith((".exe", ".dll")):
                out_file = bin_dir / name
                with zf.open(member, "r") as src, out_file.open("wb") as dst:
                    shutil.copyfileobj(src, dst)
    zip_path.unlink(missing_ok=True)
    if not sd_cli.is_file():
        raise RuntimeError(f"sd-cli.exe not found after extracting {SD_CPP_VULKAN_ZIP_URL}")
    return sd_cli


def verify_stack(target: Path) -> None:
    bin_dir = target / "bin"
    models_dir = target / "models"
    sd_cli = bin_dir / "sd-cli.exe"
    if not sd_cli.is_file():
        raise RuntimeError(f"Missing binary: {sd_cli}")
    proc = subprocess.run([str(sd_cli), "--help"], capture_output=True, text=True, timeout=15)
    if proc.returncode != 0:
        raise RuntimeError(f"sd-cli.exe --help failed ({proc.returncode}): {proc.stderr}")

    for filename, expected_size in MODEL_ARTIFACTS:
        p = models_dir / filename
        if not p.is_file():
            raise RuntimeError(f"Missing model artifact: {p}")
        sz = p.stat().st_size
        if sz != expected_size:
            raise RuntimeError(f"Size mismatch for {p}: {sz} != {expected_size}")
        if filename.lower().endswith(".gguf") and not verify_gguf_header(p):
            raise RuntimeError(f"Invalid GGUF header in {p}")
    print(f"STACK_VERIFIED_OK: target={target} models={len(MODEL_ARTIFACTS)} sd_cli={sd_cli}", flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Zero-copy RX 6600 Vulkan stack provisioner (Gate E0)")
    parser.add_argument("--target", type=Path, default=Path(r"C:\Users\lp\.cache\louis-vision-rx6600"))
    parser.add_argument("--verify-only", action="store_true")
    parser.add_argument("--only-bin", action="store_true")
    ns = parser.parse_args()

    target = ns.target.resolve()
    target.mkdir(parents=True, exist_ok=True)
    if ns.verify_only:
        verify_stack(target)
        return 0

    models_dir = target / "models"
    bin_dir = target / "bin"

    needed_bytes = 0 if (bin_dir / "sd-cli.exe").is_file() else SD_CPP_VULKAN_ZIP_SIZE * 2
    if not ns.only_bin:
        for fname, exp in MODEL_ARTIFACTS:
            p = models_dir / fname
            if not (p.is_file() and p.stat().st_size == exp):
                needed_bytes += exp
    free_bytes = shutil.disk_usage(target).free
    reserve_after = free_bytes - needed_bytes
    print(
        f"Disk preflight: free={free_bytes / (1024**3):.2f} GiB, "
        f"needed={needed_bytes / (1024**3):.2f} GiB, after={reserve_after / (1024**3):.2f} GiB",
        flush=True,
    )
    if reserve_after < MIN_FREE_RESERVE_BYTES:
        raise RuntimeError(
            f"Insufficient disk space after download: {reserve_after / (1024**3):.2f} GiB < 2.50 GiB reserve"
        )

    provision_bin(bin_dir)
    if not ns.only_bin:
        for fname, exp in MODEL_ARTIFACTS:
            stream_download(f"{HF_BASE}/{fname}", models_dir / fname, exp)
        verify_stack(target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
