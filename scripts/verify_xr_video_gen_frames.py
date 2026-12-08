#!/usr/bin/env python3
"""
Frame-by-frame pixel & FFmpeg MP4 verification + contact-sheet synthesis for XR 2-Tier Video Gen + Haring V2.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw

OUT_DIR = Path(
    r"C:\Users\lp\.gemini\antigravity\brain\f5f07523-b95d-4f35-8f6a-5ba9051f1b3b\scratch\xr_video_verify"
)
FRAMES_DIR = OUT_DIR / "frames"
HARING_4VIEW_DIR = OUT_DIR / "haring_4view"


def make_contact_sheet(items: list[tuple[Path, str]], cols: int, thumb_size: tuple[int, int], out_path: Path) -> None:
    tw, th = thumb_size
    rows = max(1, (len(items) + cols - 1) // cols)
    sheet = Image.new("RGB", (cols * tw, rows * (th + 24)), (15, 18, 24))
    draw = ImageDraw.Draw(sheet)
    for idx, (img_path, label) in enumerate(items):
        r, c = divmod(idx, cols)
        x, y = c * tw, r * (th + 24)
        with Image.open(img_path) as im:
            resized = im.convert("RGB").resize((tw, th), Image.Resampling.LANCZOS)
        sheet.paste(resized, (x, y))
        draw.rectangle([x, y + th, x + tw, y + th + 24], fill=(19, 22, 30))
        draw.text((x + 8, y + th + 5), label[:48], fill=(203, 213, 225))
    sheet.save(out_path)


def main() -> None:
    manifest = json.loads((OUT_DIR / "manifest.json").read_text(encoding="utf-8"))
    frames = manifest["frames"]
    assert len(frames) == 32, f"Expected 32 captured frames, got {len(frames)}"
    assert manifest["telemetry"]["backend"] == "webgl2"

    # Check every PNG dimension & non-blank pixels
    arrays: list[np.ndarray] = []
    for f in frames:
        p = FRAMES_DIR / f["file"]
        assert p.exists(), f"Missing frame {p}"
        with Image.open(p) as im:
            assert im.size == (1280, 720), f"{f['file']} size {im.size} != (1280, 720)"
            arr = np.asarray(im.convert("RGB"), dtype=np.float32)
            assert float(arr.std()) > 5.0, f"{f['file']} appears flat/blank (std={arr.std():.2f})"
            arrays.append(arr)

    # Verify live WebGL2 Haring V2 animation motion across Scene 1 center viewport crop
    diffs = []
    for i in range(5):
        c0 = arrays[i][180:540, 320:960]
        c1 = arrays[i + 1][180:540, 320:960]
        diffs.append(float(np.mean(np.abs(c1 - c0))))
    print(f"Haring WebGL2 consecutive frame center-crop MAD: {[round(d, 3) for d in diffs]}")
    assert all(d > 0.3 for d in diffs), f"WebGL2 Haring animation appears frozen: {diffs}"

    # Verify L2Blackout final frame dims stage viewport sharply compared to Pop-Art active frame
    pop_luma = float(arrays[0][180:540, 320:960].mean())
    blackout_luma = float(arrays[-1][180:540, 320:960].mean())
    print(f"Viewport luma Pop-Art={pop_luma:.2f} -> L2Blackout={blackout_luma:.2f}")
    assert blackout_luma < 42.0 and blackout_luma < pop_luma * 0.35, (
        f"Blackout frame did not darken cleanly: pop={pop_luma:.2f}, bo={blackout_luma:.2f}"
    )

    # Verify manifest checks
    chk = manifest["checks"]
    assert chk["quarantineDirty"]["license_clean"] is False
    assert chk["quarantineClean"]["license_clean"] is True
    assert chk["evictZero"]["sidecar_vram_mb"] == 0.0
    assert chk["vaceSub"]["preflight"]["gpu_calls"] == 0
    assert chk["rgbadBake"]["orphaned_rgba_remaining"] == 0
    assert chk["rgbadBake"]["phantom_proxy_remaining"] == 0
    assert chk["blackoutAudit"]["nonzero_rgb_pixels"] == 0

    # Encode MP4 via imageio_ffmpeg and run -v error decode audit
    ffmpeg = imageio_ffmpeg.get_ffmpeg_exe()
    mp4_path = OUT_DIR / "xr_video_gen_verify.mp4"
    subprocess.run(
        [
            ffmpeg, "-y", "-v", "error", "-framerate", "8",
            "-i", str(FRAMES_DIR / "frame_%03d.png"),
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", str(mp4_path),
        ],
        check=True,
    )
    subprocess.run([ffmpeg, "-v", "error", "-i", str(mp4_path), "-f", "null", "-"], check=True)
    assert mp4_path.stat().st_size > 20_000

    # Build labelled contact sheet across all 6 scenes
    pick_indices = [0, 3, 6, 9, 12, 14, 16, 18, 20, 21, 24, 25, 28, 29, 30, 31]
    sheet_items = [(FRAMES_DIR / frames[i]["file"], f"#{i:02d} {frames[i]['label']}") for i in pick_indices]
    make_contact_sheet(sheet_items, cols=4, thumb_size=(320, 180), out_path=OUT_DIR / "xr_video_contact_sheet.png")

    # Verify Rust dumped Haring 4-view PNGs & build contact sheet
    haring_pngs = sorted(HARING_4VIEW_DIR.glob("*.png"))
    assert len(haring_pngs) >= 4, f"Expected >= 4 Haring 4-view PNGs in {HARING_4VIEW_DIR}, got {len(haring_pngs)}"
    make_contact_sheet(
        [(p, p.stem) for p in haring_pngs[:8]],
        cols=4,
        thumb_size=(256, 256),
        out_path=OUT_DIR / "haring_4view_contact_sheet.png",
    )
    print(f"PASS: 32 frames verified, MP4 {mp4_path.stat().st_size} bytes (0 FFmpeg errors), {len(haring_pngs)} Haring 4-view PNGs")


if __name__ == "__main__":
    main()
