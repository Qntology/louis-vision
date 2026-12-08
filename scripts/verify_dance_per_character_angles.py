#!/usr/bin/env python3
"""
Builds per-character 4x4 (angles x beats) visual inspection sheets + 5-dancer cypher sheet + MP4,
and computes quantitative per-character silhouette motion & compactness diagnostics.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw

OUT_DIR = Path(
    r"C:\Users\lp\.gemini\antigravity\brain\f5f07523-b95d-4f35-8f6a-5ba9051f1b3b\scratch\dance_verify"
)
FRAMES_DIR = OUT_DIR / "frames"

CHAR_RGBS = {
    "red_funk": (228, 35, 34),
    "pink_hiphop": (247, 42, 120),
    "mint_bboy": (150, 250, 142),
    "blue_poplock": (21, 167, 255),
    "orange_lunge": (255, 133, 18),
}


def make_sheet(items: list[tuple[Path, str]], cols: int, thumb: tuple[int, int], out_path: Path) -> None:
    tw, th = thumb
    rows = max(1, (len(items) + cols - 1) // cols)
    sheet = Image.new("RGB", (cols * tw, rows * (th + 24)), (15, 18, 24))
    draw = ImageDraw.Draw(sheet)
    for idx, (p, label) in enumerate(items):
        r, c = divmod(idx, cols)
        x, y = c * tw, r * (th + 24)
        with Image.open(p) as im:
            # Center-crop close-up on single focused dancer so silhouette & limbs fill the thumbnail cleanly!
            w0, h0 = im.size
            crop_box = (int(w0 * 0.22), int(h0 * 0.04), int(w0 * 0.78), int(h0 * 0.96))
            cropped = im.convert("RGB").crop(crop_box).resize((tw, th), Image.Resampling.LANCZOS)
        sheet.paste(cropped, (x, y))
        draw.rectangle([x, y + th, x + tw, y + th + 24], fill=(19, 22, 30))
        draw.text((x + 8, y + th + 5), label[:44], fill=(226, 232, 240))
    sheet.save(out_path)


def analyze_body_bbox_and_motion(entries: list[dict], target_rgb: tuple[int, int, int]) -> dict:
    tr, tg, tb = target_rgb
    front_masks = []
    min_ys = []
    max_aspect_ratios = []
    for e in entries:
        p = FRAMES_DIR / e["file"]
        with Image.open(p) as im:
            arr = np.asarray(im.convert("RGB"), dtype=np.int16)
        mask = (
            (np.abs(arr[:, :, 0] - tr) <= 4)
            & (np.abs(arr[:, :, 1] - tg) <= 4)
            & (np.abs(arr[:, :, 2] - tb) <= 4)
        )
        ys, xs = np.where(mask)
        assert len(xs) > 1500, f"{e['file']} body pixel count too low: {len(xs)}"
        bw = int(xs.max() - xs.min() + 1)
        bh = int(ys.max() - ys.min() + 1)
        max_aspect_ratios.append(bw / max(1, bh))
        min_ys.append(int(ys.max()))
        if e["angle"] == "0deg":
            front_masks.append(mask)
    beat_ious = []
    for i in range(len(front_masks) - 1):
        inter = np.logical_and(front_masks[i], front_masks[i + 1]).sum()
        union = np.logical_or(front_masks[i], front_masks[i + 1]).sum()
        beat_ious.append(float(inter) / float(max(1, union)))
    return {
        "max_width_height_ratio": round(max(max_aspect_ratios), 3),
        "min_width_height_ratio": round(min(max_aspect_ratios), 3),
        "inter_beat_iou": [round(v, 3) for v in beat_ious],
    }


def main() -> None:
    manifest = json.loads((OUT_DIR / "manifest.json").read_text(encoding="utf-8"))
    assert manifest["telemetry"]["backend"] == "webgl2"

    summary = {}
    for idx, (cname, target_rgb) in enumerate(CHAR_RGBS.items()):
        entries = manifest["characters"][cname]
        grid_entries = [e for e in entries if e["angle"] != "top"]
        assert len(grid_entries) == 16
        stats = analyze_body_bbox_and_motion(grid_entries, target_rgb)
        summary[cname] = stats
        print(f"[{idx}] {cname:14s} -> {stats}")
        # Ensure pose genuinely evolves across beats (IoU < 0.96 between consecutive keyframe beats)
        assert all(v < 0.96 for v in stats["inter_beat_iou"]), f"{cname} beats too static: {stats}"

        items = [(FRAMES_DIR / e["file"], f"{cname} · b={e['beat']:.1f} · {e['angle']}") for e in grid_entries]
        make_sheet(items, cols=4, thumb=(320, 225), out_path=OUT_DIR / f"char_{idx}_{cname}_angles.png")

    # Cypher 5-dancer overview contact sheet
    cypher_items = []
    for e in manifest["cypher"]:
        p = FRAMES_DIR / e["file"]
        cypher_items.append((p, f"Cypher 5-Dancers · {e['cam']}"))
    # Include top views from each single character on row 2
    for idx, cname in enumerate(CHAR_RGBS.keys()):
        top_e = [e for e in manifest["characters"][cname] if e["angle"] == "top"][0]
        cypher_items.append((FRAMES_DIR / top_e["file"], f"{cname} · Top"))
    # Build cypher sheet without cropping full-frame shots
    tw, th = 320, 180
    sheet = Image.new("RGB", (4 * tw, 3 * (th + 24)), (15, 18, 24))
    draw = ImageDraw.Draw(sheet)
    for i, (p, lbl) in enumerate(cypher_items):
        r, c = divmod(i, 4)
        x, y = c * tw, r * (th + 24)
        with Image.open(p) as im:
            sheet.paste(im.convert("RGB").resize((tw, th), Image.Resampling.LANCZOS), (x, y))
        draw.rectangle([x, y + th, x + tw, y + th + 24], fill=(19, 22, 30))
        draw.text((x + 8, y + th + 5), lbl[:44], fill=(226, 232, 240))
    sheet.save(OUT_DIR / "cypher_5dancers_angles.png")

    # Encode 16-frame animated MP4 sequence + FFmpeg decode check
    ffmpeg = imageio_ffmpeg.get_ffmpeg_exe()
    mp4_path = OUT_DIR / "dance_5chars_multiangle_verify.mp4"
    subprocess.run(
        [
            ffmpeg, "-y", "-v", "error", "-framerate", "6",
            "-i", str(FRAMES_DIR / "seq_%02d.png"),
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", str(mp4_path),
        ],
        check=True,
    )
    subprocess.run([ffmpeg, "-v", "error", "-i", str(mp4_path), "-f", "null", "-"], check=True)
    assert mp4_path.stat().st_size > 15_000
    print(f"PASS: Built 5 per-character 4x4 angle sheets + cypher sheet + MP4 ({mp4_path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
