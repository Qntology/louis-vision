"""Build side-by-side comparison sheets & 1280x720 H.264 MP4 comparing
Sketchfab 3D Keith Haring dancers against louis-vision XR Stage Live.
"""

from __future__ import annotations

import glob
import os
import subprocess
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
import imageio_ffmpeg

VISION_ROOT = Path(__file__).resolve().parent.parent
RAW_DIR = Path(
    r"C:\Users\lp\.gemini\antigravity\brain\c30915c2-e77d-47f2-be57-22fc2cfe9352\scratch\xr_cmp_raw"
)
OUT_DIR = VISION_ROOT / "artifacts" / "haring_xr_comparison"
OUT_VIDEO = VISION_ROOT / "artifacts" / "haring_xr_vs_sketchfab_comparison.mp4"


def load_font(size: int) -> ImageFont.ImageFont:
    for path in [
        r"C:\Windows\Fonts\malgunbd.ttf",
        r"C:\Windows\Fonts\arialbd.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ]:
        if os.path.exists(path):
            return ImageFont.truetype(path, size)
    return ImageFont.load_default()


def sorted_frames(folder: Path, prefix: str) -> list[Path]:
    return sorted(Path(p) for p in glob.glob(str(folder / f"{prefix}_*.png")))


def draw_badge(draw: ImageDraw.ImageDraw, xy: tuple[int, int], text: str, bg: str, fg: str, font):
    x, y = xy
    bbox = draw.textbbox((0, 0), text, font=font)
    tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
    draw.rounded_rectangle([x, y, x + tw + 18, y + th + 10], radius=6, fill=bg)
    draw.text((x + 9, y + 4), text, fill=fg, font=font)


def make_paired_frame(sf_path: Path, xr_path: Path, angle_label: str, font_lg, font_sm) -> Image.Image:
    W, H = 1280, 720
    canvas = Image.new("RGB", (W, H), (14, 18, 28))
    draw = ImageDraw.Draw(canvas)

    header_h = 56
    draw.rectangle([0, 0, W, header_h], fill=(18, 24, 38))
    draw.text((20, 14), f"Keith Haring 5-Dancer Cypher Verification — {angle_label}", fill=(248, 250, 252), font=font_lg)
    draw_badge(draw, (W - 350, 14), "Rule 6 Purity >=99.5% · 6 Ticks · WebGL2", "#1e293b", "#7ce8ff", font_sm)

    pane_w, pane_h = 620, 620
    top_y = header_h + 22

    sf_img = Image.open(sf_path).convert("RGB").resize((pane_w, int(pane_w * 720 / 1280)), Image.Resampling.LANCZOS)
    xr_img = Image.open(xr_path).convert("RGB").resize((pane_w, int(pane_w * 720 / 1280)), Image.Resampling.LANCZOS)

    vid_h = sf_img.height
    pad_y = top_y + (pane_h - vid_h) // 2 - 40
    canvas.paste(sf_img, (16, pad_y))
    canvas.paste(xr_img, (644, pad_y))

    draw.rectangle([16, pad_y, 16 + pane_w, pad_y + vid_h], outline=(100, 116, 139), width=2)
    draw.rectangle([644, pad_y, 644 + pane_w, pad_y + vid_h], outline=(56, 189, 248), width=2)

    draw_badge(draw, (28, pad_y + 12), "REFERENCE: Sketchfab (828f0bbd...)", "#0f172a", "#facc15", font_sm)
    draw_badge(draw, (656, pad_y + 12), "LOUIS-VISION XR STAGE (WebGL2 Inverted-Hull)", "#0f172a", "#4ade80", font_sm)

    footer_y = pad_y + vid_h + 22
    draw.text(
        (24, footer_y),
        "Palette: #E42322 Red · #F72A78 Pink · #96FA8E Mint Breakdance · #15A7FF Blue PopLock · #FF8512 Orange Kick | Floor: #84DB1B Polka | Bg: #DFE206",
        fill=(203, 213, 225),
        font=font_sm,
    )
    return canvas


def build_side_by_side_sheet(sections: list[tuple[str, str]], font_lg, font_sm):
    rows = len(sections)
    row_w, row_h = 1280, 390
    sheet = Image.new("RGB", (row_w, rows * row_h + 48), (12, 16, 24))
    draw = ImageDraw.Draw(sheet)
    draw.text((20, 12), "Sketchfab 3D Reference vs louis-vision XR Stage Live — 5-Angle Side-by-Side Matrix", fill=(248, 250, 252), font=font_lg)

    for idx, (tag, title) in enumerate(sections):
        sf_list = sorted_frames(RAW_DIR / "sketchfab", tag)
        xr_list = sorted_frames(RAW_DIR / "xr_clean", tag)
        if not sf_list or not xr_list:
            continue
        mid_sf = sf_list[len(sf_list) // 2]
        mid_xr = xr_list[len(xr_list) // 2]
        sf_img = Image.open(mid_sf).convert("RGB").resize((612, 344), Image.Resampling.LANCZOS)
        xr_img = Image.open(mid_xr).convert("RGB").resize((612, 344), Image.Resampling.LANCZOS)

        y0 = 48 + idx * row_h
        sheet.paste(sf_img, (18, y0 + 28))
        sheet.paste(xr_img, (650, y0 + 28))
        draw.rectangle([18, y0 + 28, 630, y0 + 372], outline=(148, 163, 184), width=2)
        draw.rectangle([650, y0 + 28, 1262, y0 + 372], outline=(56, 189, 248), width=2)
        draw.text((20, y0 + 4), f"{title} — Sketchfab Reference", fill=(250, 204, 21), font=font_sm)
        draw.text((652, y0 + 4), f"{title} — louis-vision XR Stage", fill=(74, 222, 128), font=font_sm)

    out_path = OUT_DIR / "side_by_side_sheet.png"
    sheet.save(out_path)
    print(f"Saved {out_path}")


def build_hud_showcase_sheet(font_lg, font_sm):
    hud_dir = RAW_DIR / "xr_hud"
    items = [
        ("hud_pop_front.png", "1. XR Stage Pop-Art + Interlock HUD & DMX Dock"),
        ("hud_xr_dark.png", "2. XR Dark Stage Mode + DMX Key Palette + 45 deg Orbit"),
        ("hud_blackout.png", "3. F12 Emergency Blackout Halt (<= 16.6 ms)"),
        ("hud_recovery.png", "4. Interlock Reset & Live Sync Recovery"),
    ]
    cw, ch = 620, 349
    sheet = Image.new("RGB", (1280, 780), (12, 16, 24))
    draw = ImageDraw.Draw(sheet)
    draw.text((20, 14), "louis-vision XR Stage Live — Full HUD, DMX, Blackout & Recovery Showcase", fill=(248, 250, 252), font=font_lg)
    for idx, (fname, label) in enumerate(items):
        p = hud_dir / fname
        if not p.exists():
            continue
        col = idx % 2
        row = idx // 2
        x = 16 + col * 632
        y = 54 + row * 365
        im = Image.open(p).convert("RGB").resize((cw, ch), Image.Resampling.LANCZOS)
        sheet.paste(im, (x, y))
        draw.rectangle([x, y, x + cw, y + ch], outline=(71, 85, 105), width=2)
        draw_badge(draw, (x + 10, y + 8), label, "#0f172a", "#e2e8f0", font_sm)

    out_path = OUT_DIR / "xr_hud_showcase_sheet.png"
    sheet.save(out_path)
    print(f"Saved {out_path}")


def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    OUT_VIDEO.parent.mkdir(parents=True, exist_ok=True)
    font_lg = load_font(22)
    font_sm = load_font(15)

    sections = [
        ("front", "Angle 1/5: Front Cypher 0 deg (5-Dancer Groove)"),
        ("orbit45", "Angle 2/5: Orbit 45 deg (3D Volume & Spacing)"),
        ("side90", "Angle 3/5: Side Profile 90 deg (L-Feet & Rule 6 Ticks)"),
        ("top", "Angle 4/5: Top-Down 80 deg (Cypher Ring & Floor Dots)"),
        ("closeup", "Angle 5/5: Hero Close-Up (Mint Breakdance & Outline)"),
    ]

    build_side_by_side_sheet(sections, font_lg, font_sm)
    build_hud_showcase_sheet(font_lg, font_sm)

    seq_dir = RAW_DIR / "video_frames"
    seq_dir.mkdir(parents=True, exist_ok=True)
    frame_idx = 0

    for tag, label in sections:
        sf_list = sorted_frames(RAW_DIR / "sketchfab", tag)
        xr_list = sorted_frames(RAW_DIR / "xr_clean", tag)
        n = min(len(sf_list), len(xr_list))
        for i in range(n):
            paired = make_paired_frame(sf_list[i], xr_list[i], label, font_lg, font_sm)
            # Duplicate each capture step 5x at 30fps (~6 captures/sec smooth pace)
            for _ in range(5):
                paired.save(seq_dir / f"f_{frame_idx:05d}.png")
                frame_idx += 1

    # Append Full XR Stage HUD showcase segment (~1.5s per panel)
    hud_dir = RAW_DIR / "xr_hud"
    for fname, label in [
        ("hud_pop_front.png", "XR Stage Pop-Art + Interlock HUD"),
        ("hud_xr_dark.png", "XR Dark Concert Mode + DMX Console"),
        ("hud_blackout.png", "P0 F12 Emergency Blackout (<= 16.6 ms)"),
        ("hud_recovery.png", "Safety Reset & Live Recovery"),
    ]:
        p = hud_dir / fname
        if p.exists():
            im = Image.open(p).convert("RGB").resize((1280, 720), Image.Resampling.LANCZOS)
            draw = ImageDraw.Draw(im)
            draw_badge(draw, (420, 680), label, "#0f172a", "#38bdf8", font_sm)
            for _ in range(36):
                im.save(seq_dir / f"f_{frame_idx:05d}.png")
                frame_idx += 1

    ffmpeg_exe = imageio_ffmpeg.get_ffmpeg_exe()
    cmd = [
        ffmpeg_exe,
        "-y",
        "-framerate",
        "30",
        "-i",
        str(seq_dir / "f_%05d.png"),
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-crf",
        "19",
        "-movflags",
        "+faststart",
        str(OUT_VIDEO),
    ]
    subprocess.run(cmd, check=True)
    subprocess.run([ffmpeg_exe, "-v", "error", "-i", str(OUT_VIDEO), "-f", "null", "-"], check=True)
    print(f"Verified MP4 encode ({frame_idx} frames @ 30fps): {OUT_VIDEO}")


if __name__ == "__main__":
    main()
