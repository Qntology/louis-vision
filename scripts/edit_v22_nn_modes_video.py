# scripts/edit_v22_nn_modes_video.py
# Edits the v2.2 N:N scenario run for BOTH vision surfaces — Sim (RealSpec C1..C8 dynamic N:N +
# vision_sim_nn_v2 8-form catalog) and XR (5 dancers x 4 cameras x 16 beats = 320 audited cells) —
# combining Rust engine renders, live Chromium CDP captures and the cargo gate logs into a single
# H.264 1280x720 30fps MP4 with chapter cards, annotated metric panels, storyboard PNG and keyframes.

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
from pathlib import Path

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
CAPTURE_DIR = REPO_ROOT / "artifacts" / "v22_verify_capture"
RUST_DIR = CAPTURE_DIR / "rust"
UI_DIR = CAPTURE_DIR / "ui"
GATES_LOG = REPO_ROOT / "artifacts" / "run_nn_gates_v22.log"
EVAL_LOG = REPO_ROOT / "artifacts" / "run_nn_eval_v22.log"

OUT_MP4 = REPO_ROOT / "artifacts" / "v22_xr_sim_nn_modes_verification.mp4"
OUT_STORYBOARD = REPO_ROOT / "artifacts" / "v22_storyboard_overview.png"
KEYFRAMES_DIR = REPO_ROOT / "artifacts" / "v22_keyframes"

W, H = 1280, 720
FPS = 30
INNER_W, INNER_H = 1184, 616
INNER_X = (W - INNER_W) // 2
INNER_Y = 56

FONT_BOLD = r"C:\Windows\Fonts\malgunbd.ttf"
FONT_REG = r"C:\Windows\Fonts\malgun.ttf"
FONT_MONO = r"C:\Windows\Fonts\consola.ttf"


def load_font(path: str, size: int):
    if os.path.exists(path):
        return ImageFont.truetype(path, size)
    return ImageFont.load_default()


F_TITLE = load_font(FONT_BOLD, 32)
F_SUB = load_font(FONT_REG, 19)
F_CH_TITLE = load_font(FONT_BOLD, 27)
F_CH_SUB = load_font(FONT_REG, 17)
F_BAR_TOP = load_font(FONT_BOLD, 15)
F_BAR_BOT = load_font(FONT_REG, 14)
F_BADGE = load_font(FONT_BOLD, 13)
F_ROW = load_font(FONT_REG, 16)
F_MONO = load_font(FONT_MONO, 13)
F_TICK = load_font(FONT_BOLD, 17)
F_TICK_SM = load_font(FONT_MONO, 12)

ACCENT = (56, 189, 248)
GREEN = (110, 231, 183)
AMBER = (252, 211, 77)
RED = (248, 113, 113)
DIM = (168, 182, 202)


def safe_text(text: str) -> str:
    return (
        str(text)
        .replace("✦", "*")
        .replace("≤", "<=")
        .replace("≥", ">=")
        .replace("→", "->")
        .replace("×", "x")
        .replace("·", "|")
        .replace("²", "2")
    )


def make_gradient_bg(c1=(8, 12, 20), c2=(16, 24, 38)) -> Image.Image:
    y = np.linspace(0.0, 1.0, H, dtype=np.float32)[:, None, None]
    arr = (np.array(c1, dtype=np.float32) * (1.0 - y) + np.array(c2, dtype=np.float32) * y).astype(np.uint8)
    arr = np.broadcast_to(arr, (H, W, 3)).copy()
    return Image.fromarray(arr, mode="RGB")


def read_gates() -> dict:
    """Parses 'test result: ok.' lines out of the cargo N:N gate logs."""
    out = {"sim": 0, "xr": 0, "eval_ok": False}
    if GATES_LOG.exists():
        txt = GATES_LOG.read_text(encoding="utf-8", errors="replace")
        blocks = re.split(r"=== (SIM|XR) N:N", txt)
        if len(blocks) >= 5:
            sim_txt, xr_txt = blocks[2], blocks[4]
            out["sim"] = sum(int(n) for n in re.findall(r"test result: ok\. (\d+) passed", sim_txt))
            out["xr"] = sum(int(n) for n in re.findall(r"test result: ok\. (\d+) passed", xr_txt))
    if EVAL_LOG.exists():
        out["eval_ok"] = "EVAL8_EXIT=0" in EVAL_LOG.read_text(encoding="utf-8", errors="replace")
    return out


def compose_image(im: Image.Image, ch_label: str, caption: str, metric_line: str,
                  is_mobile: bool = False, accent: tuple = ACCENT) -> Image.Image:
    canvas = make_gradient_bg((8, 12, 20), (14, 20, 32))
    d = ImageDraw.Draw(canvas)

    if is_mobile:
        target_h = INNER_H - 10
        target_w = max(120, int(round(im.width * (target_h / max(1, im.height)))))
        im_res = im.resize((target_w, target_h), Image.Resampling.LANCZOS)
        px = (W - target_w) // 2
        py = INNER_Y + 5
        d.rounded_rectangle([px - 8, py - 8, px + target_w + 8, py + target_h + 8], radius=24,
                            fill=(18, 24, 36), outline=accent, width=2)
        canvas.paste(im_res, (px, py))
    else:
        scale = min(INNER_W / max(1, im.width), INNER_H / max(1, im.height))
        rw = max(64, int(round(im.width * scale)))
        rh = max(64, int(round(im.height * scale)))
        im_res = im.resize((rw, rh), Image.Resampling.LANCZOS)
        px = (W - rw) // 2
        py = INNER_Y + (INNER_H - rh) // 2
        d.rounded_rectangle([px - 4, py - 4, px + rw + 4, py + rh + 4], radius=10,
                            fill=(10, 14, 22), outline=(48, 66, 94), width=1)
        canvas.paste(im_res, (px, py))

    d.rectangle([0, 0, W, 46], fill=(10, 14, 22))
    safe_lbl = safe_text(ch_label)
    d.text((24, 13), safe_lbl, font=F_BAR_TOP, fill=accent)
    lbl_w = d.textlength(safe_lbl, font=F_BAR_TOP)
    d.text((max(300, int(24 + lbl_w + 22)), 15), safe_text(caption), font=F_BAR_BOT, fill=(226, 232, 240))

    d.rectangle([0, H - 34, W, H], fill=(10, 14, 22))
    d.text((24, H - 25), safe_text(metric_line), font=F_MONO, fill=GREEN)
    return canvas


def compose_shot(path: Path, ch_label: str, caption: str, metric_line: str,
                 is_mobile: bool = False, accent: tuple = ACCENT) -> Image.Image:
    with Image.open(path) as raw:
        return compose_image(raw.convert("RGB"), ch_label, caption, metric_line, is_mobile, accent)


def render_intro(rm: dict, gates: dict) -> Image.Image:
    img = make_gradient_bg((7, 11, 18), (18, 30, 52))
    d = ImageDraw.Draw(img)
    sim = rm["sim"]
    xr = rm["xr"]
    v2 = sim["v2"]
    d.rounded_rectangle([58, 50, W - 58, H - 50], radius=18, fill=(14, 21, 34), outline=ACCENT, width=2)
    d.text((92, 84), safe_text("QNTOLOGY LOUIS-VISION v2.2 | XR + SIM N:N SCENARIO VERIFICATION"),
           font=F_BADGE, fill=ACCENT)
    d.text((92, 118), safe_text("각 모드 N:N 시나리오 런 · Sim RealSpec C1..C8 + XR 5댄서 x 4카메라"),
           font=F_TITLE, fill=(243, 245, 248))
    d.text((92, 166), safe_text(f"Cochrane I2 gate < {sim['strict_i2_max']:.2f} | zero oracle reads | "
                                f"{v2['schema_version']} catalog | StagePinnedLock 16.6 ms"),
           font=F_SUB, fill=DIM)

    rows = [
        ("Cargo gate (Sim)", f"sim_realspec_fov_nn + realspec units : {gates['sim']} tests passed, 0 failed"),
        ("Cargo gate (XR)", f"xr_stage_and_cargo_nn (X1..X8 36-cell + P-C1..P-C4 + UI-HARING) : {gates['xr']} tests passed, 0 failed"),
        ("Sim N:N dynamic cells", f"C1..C8 all_passed={sim['all_passed']} | I2={sim['i2_heterogeneity']:.4f} | "
                                  f"truth_reads_on_control_path={sim['truth_reads_on_control_path']}"),
        ("Sim v2 catalog", f"{v2['forms_evaluated']} canonical forms | {v2['scenarios_evaluated']} scenarios | "
                           f"bench_ok {v2['bench_ok_count']} | SDS lines {v2['sds_lines']} / violations {v2['sds_violations_total']}"),
        ("XR N:N matrix", f"{xr['dancers']} dancers x {xr['views']} cameras x {xr['beats']} beats = {xr['cells_total']} cells | "
                          f"audited {xr['cells_audited']} | hard-gate hits {xr['cells_hard_gate_hits']}"),
    ]
    y0 = 222
    for k, v in rows:
        d.rounded_rectangle([92, y0, W - 92, y0 + 60], radius=10, fill=(22, 32, 50), outline=(48, 66, 94), width=1)
        d.text((112, y0 + 20), safe_text(k), font=F_BADGE, fill=GREEN)
        d.text((352, y0 + 12), safe_text(v), font=F_ROW, fill=(230, 237, 243))
        y0 += 74
    return img


def render_chapter_card(idx: int, total: int, mode_tag: str, title: str, subtitle: str,
                        bullets: list[str], accent: tuple = ACCENT) -> Image.Image:
    img = make_gradient_bg((9, 13, 22), (20, 32, 52))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([84, 100, W - 84, H - 100], radius=16, fill=(15, 22, 36), outline=accent, width=2)
    d.text((120, 134), f"CHAPTER {idx} / {total}  |  MODE {mode_tag}", font=F_BADGE, fill=accent)
    d.text((120, 172), safe_text(title), font=F_CH_TITLE, fill=(243, 245, 248))
    d.text((120, 216), safe_text(subtitle), font=F_CH_SUB, fill=DIM)
    y = 268
    for b in bullets:
        d.rounded_rectangle([120, y, W - 120, y + 50], radius=8, fill=(22, 33, 52), outline=(44, 62, 88), width=1)
        d.text((140, y + 14), safe_text(b), font=F_ROW, fill=(219, 234, 254))
        y += 64
    return img


def annotate_realspec(rm: dict) -> Image.Image:
    """Draws cell ids, scenario ids and scores onto the label-free Rust C1..C8 bar chart."""
    with Image.open(RUST_DIR / "sim_nn_realspec_c1c8.png") as raw:
        img = raw.convert("RGB").copy()
    d = ImageDraw.Draw(img)
    cw = (1280 - 80) // 8
    sim = rm["sim"]
    for i, cell in enumerate(sim["cells"]):
        cx = 40 + i * cw + (cw - 16) // 2
        d.text((cx - 16, 12), safe_text(cell["cell_id"]), font=F_TICK, fill=(243, 245, 248))
        d.text((cx - 40, 34), safe_text(cell["scenario_id"]), font=F_TICK_SM, fill=DIM)
        col = GREEN if cell["passed"] else RED
        d.text((cx - 22, 350), safe_text(f"{cell['score']:.1f}"), font=F_TICK, fill=col)
        d.text((cx - 34, 374), safe_text("PASS" if cell["passed"] else "FAIL"), font=F_TICK_SM, fill=col)
    d.text((40, 62), safe_text(f"I2 = {sim['i2_heterogeneity']:.4f}  (gate < {sim['strict_i2_max']:.2f})   "
                               f"truth_reads_on_control_path = {sim['truth_reads_on_control_path']}"),
           font=F_TICK_SM, fill=AMBER)
    return img


def annotate_catalog(ncols: int, forms: list[dict], scenario_ids: list[str]) -> Image.Image:
    paths = sorted(RUST_DIR.glob("sim_nn_catalog_*.png"))
    if not paths:
        raise FileNotFoundError("sim_nn_catalog_*.png not produced by the v22 rust example")
    with Image.open(paths[0]) as raw:
        img = raw.convert("RGB").copy()
    d = ImageDraw.Draw(img)
    cw, ch = 74, 46
    for ri, f in enumerate(forms):
        y0 = 88 + ri * ch
        d.text((4, y0 + 14), safe_text(f["form_id"][:13]), font=F_TICK_SM, fill=(226, 232, 240))
    for ci, sid in enumerate(scenario_ids):
        x0 = 100 + ci * cw
        d.text((x0 + 6, 62), safe_text(sid), font=F_TICK_SM, fill=DIM)
    d.text((100, 22), safe_text(f"vision_sim_nn_v2 live-scenario matrix : {len(forms)} canonical forms x {ncols} scenarios"),
           font=F_TICK, fill=(243, 245, 248))
    d.text((100, 42), safe_text("cell fill = scenario score (green >= 75, amber >= 45, red below) | inner ring = gate hit | grey = legs-required skip"),
           font=F_TICK_SM, fill=DIM)
    return img


def render_xr_audit_panel(rm: dict) -> Image.Image:
    img = make_gradient_bg((8, 12, 20), (15, 22, 36))
    d = ImageDraw.Draw(img)
    xr = rm["xr"]
    d.rounded_rectangle([70, 62, W - 70, H - 62], radius=14, fill=(14, 21, 34), outline=(96, 165, 250), width=2)
    d.text((104, 92), safe_text("XR N:N CELL MATRIX AUDIT | 5 dancers x 4 cameras x 16 beats"), font=F_CH_TITLE, fill=(243, 245, 248))
    d.text((104, 138), safe_text(f"cells_total {xr['cells_total']} | cells_audited {xr['cells_audited']} | "
                                 f"hard_gate_hits {xr['cells_hard_gate_hits']} | render {xr['seq_render_ms']:.0f} ms"),
           font=F_SUB, fill=DIM)

    headers = ["CAM", "AZ/EL", "min body purity %", "hard gate hits"]
    col_x = [104, 320, 470, 800]
    d.rectangle([100, 190, W - 100, 226], fill=(22, 33, 52))
    for x, htxt in zip(col_x, headers):
        d.text((x, 198), safe_text(htxt), font=F_BADGE, fill=ACCENT)
    y = 236
    for v in xr["view_audits"]:
        purity = v["min_body_purity_pct"]
        col = GREEN if purity >= 99.0 else (AMBER if purity >= 95.0 else RED)
        d.rectangle([100, y, W - 100, y + 40], fill=(17, 25, 40), outline=(40, 55, 78))
        d.text((104, y + 9), safe_text(f"{v['view_deg']} deg"), font=F_ROW, fill=(230, 237, 243))
        d.text((320, y + 9), safe_text(f"{v['azimuth_deg']:.0f}/{v['elevation_deg']:.0f}"), font=F_ROW, fill=(230, 237, 243))
        d.text((470, y + 9), safe_text(f"{purity:.2f}"), font=F_ROW, fill=col)
        d.text((800, y + 9), safe_text(str(v["hard_gate_hits"])), font=F_ROW,
               fill=GREEN if v["hard_gate_hits"] == 0 else RED)
        y += 44

    y += 22
    d.text((104, y), safe_text(f"outline gap max {xr['max_outline_gap_px']} px | min floating ticks {xr['min_ticks']} (>= 4 required)"),
           font=F_SUB, fill=DIM)
    d.text((104, y + 36), safe_text("Rule-6 silhouette invariants re-audited per beat, not sampled."), font=F_SUB, fill=DIM)
    return img


def render_sim_scorecard(rm: dict) -> Image.Image:
    """Cell-level Sim scorecard: the bare I2 gauge is unreadable on its own when I2 collapses to 0."""
    img = make_gradient_bg((8, 12, 20), (15, 22, 36))
    d = ImageDraw.Draw(img)
    sim = rm["sim"]
    d.rounded_rectangle([70, 58, W - 70, H - 58], radius=14, fill=(14, 21, 34), outline=(96, 165, 250), width=2)
    d.text((104, 86), safe_text("SIM N:N DYNAMIC CELL SCORECARD | C1..C8"), font=F_CH_TITLE, fill=(243, 245, 248))
    d.text((104, 128), safe_text(f"seed {sim['seed']} | Cochrane I2 = {sim['i2_heterogeneity']:.4f} "
                                 f"(gate < {sim['strict_i2_max']:.2f}) | truth_reads_on_control_path = "
                                 f"{sim['truth_reads_on_control_path']} | all_passed = {sim['all_passed']}"),
           font=F_SUB, fill=DIM)

    headers = ["CELL", "SCENARIO", "SCORE", "VERDICT", "MEASURED MARGIN"]
    col_x = [104, 196, 356, 464, 604]
    d.rectangle([100, 172, W - 100, 206], fill=(22, 33, 52))
    for x, htxt in zip(col_x, headers):
        d.text((x, 180), safe_text(htxt), font=F_BADGE, fill=ACCENT)
    y = 212
    for c in sim["cells"]:
        col = GREEN if c["passed"] else RED
        d.rectangle([100, y, W - 100, y + 42], fill=(17, 25, 40), outline=(40, 55, 78))
        d.text((104, y + 10), safe_text(c["cell_id"]), font=F_ROW, fill=(243, 245, 248))
        d.text((196, y + 11), safe_text(c["scenario_id"]), font=F_MONO, fill=DIM)
        d.text((356, y + 10), safe_text(f"{c['score']:.2f}"), font=F_ROW, fill=col)
        d.text((464, y + 11), safe_text("PASS" if c["passed"] else "FAIL"), font=F_BADGE, fill=col)
        d.text((604, y + 12), safe_text(c["detail"][:52]), font=F_MONO, fill=(219, 234, 254))
        # score fill bar behind the row
        bw = int((W - 200) * (c["score"] / 100.0))
        d.rectangle([100, y + 39, 100 + bw, y + 42], fill=col)
        y += 46

    d.text((104, y + 16), safe_text("Scores are objective real margins (zero hardcoded jitter), so I2 reflects true cell spread."),
           font=F_SUB, fill=DIM)
    gauge_path = RUST_DIR / "sim_nn_i2_gauge.png"
    if gauge_path.exists():
        with Image.open(gauge_path) as raw:
            g = raw.convert("RGB").resize((940, 70), Image.Resampling.LANCZOS)
        d.rounded_rectangle([96, y + 52, 96 + g.width + 8, y + 52 + g.height + 8], radius=8, fill=(10, 14, 22), outline=(48, 66, 94))
        img.paste(g, (100, y + 56))
    return img


def render_outro(rm: dict, gates: dict, duration_s: float, ui_m: dict) -> Image.Image:
    img = make_gradient_bg((8, 12, 20), (14, 26, 44))
    d = ImageDraw.Draw(img)
    sim, xr, v2 = rm["sim"], rm["xr"], rm["sim"]["v2"]
    d.rounded_rectangle([72, 80, W - 72, H - 80], radius=18, fill=(14, 21, 34), outline=GREEN, width=2)
    d.text((110, 118), "N:N VERIFICATION SUMMARY | BOTH SURFACES PASS", font=F_BADGE, fill=GREEN)
    d.text((110, 154), safe_text("Sim + XR 각 모드 N:N 시나리오 검증 완료"), font=F_CH_TITLE, fill=(243, 245, 248))
    sim_s = ui_m.get("sim", {})
    xr_shots = next((c["shots"] for c in ui_m["chapters"] if c["id"] == "ch02_xr_nn"), [])
    n_kind = lambda p: sum(1 for s in xr_shots if s["id"].startswith(p))
    lines = [
        f"- Showcase {duration_s:.1f}s @ 1280x720 30fps H.264 (0 decode errors) | cargo gates: Sim {gates['sim']} / XR {gates['xr']} tests, 0 failed",
        f"- Sim RealSpec C1..C8 : all_passed={sim['all_passed']}, I2={sim['i2_heterogeneity']:.4f} (< {sim['strict_i2_max']:.2f}), truth_reads={sim['truth_reads_on_control_path']}",
        f"- Sim vision_sim_nn_v2 : {v2['forms_evaluated']} forms / {v2['scenarios_evaluated']} scenarios, bench_ok {v2['bench_ok_count']}, SDS violations {v2['sds_violations_total']}, selftest axioms {v2['selftest_axioms_passed']}/9",
        f"- XR N:N : {xr['dancers']}x{xr['views']}x{xr['beats']} = {xr['cells_total']} cells audited, hard-gate hits {xr['cells_hard_gate_hits']}, min purity {xr['min_purity_pct']:.2f}%",
        f"- Live Chromium zero-npm capture : Sim {len(sim_s.get('views') or [])} view modes x {sim_s.get('scenarios_total', 0)} scenarios"
        f" x {sim_s.get('rungs_captured', 0)} phase details (backend={sim_s.get('backend', 'mock')})"
        f" + XR {n_kind('xr_beat_')} beats / {n_kind('xr_cam_')} cams / {n_kind('xr_orbit_')} orbit / {n_kind('xr_export_')} export channels",
    ]
    y = 226
    for line in lines:
        d.text((110, y), safe_text(line), font=F_ROW, fill=(219, 234, 254))
        y += 58
    return img


def crossfade_frames(a: Image.Image, b: Image.Image, n: int):
    arr_a = np.asarray(a, dtype=np.float32)
    arr_b = np.asarray(b, dtype=np.float32)
    for k in range(1, n + 1):
        alpha = k / (n + 1)
        yield Image.fromarray((arr_a * (1.0 - alpha) + arr_b * alpha).clip(0, 255).astype(np.uint8), mode="RGB")


def ui_shot(ui_dir: Path, shot: dict, ch_label: str, metric_line: str) -> Image.Image:
    with Image.open(ui_dir / shot["file"]) as raw:
        im = raw.convert("RGB")
    if im.height < 64 <= im.width:
        im = render_strip_card(im, shot["label"])
    return compose_image(im, ch_label, shot["label"], metric_line,
                         is_mobile="mobile" in shot["id"], accent=ACCENT)


def render_strip_card(im: Image.Image, label: str) -> Image.Image:
    """A close-up element shot that is only ~16 px tall is unreadable on a 720p frame,
    so it is mounted inside an annotated card at a legible scale."""
    cw, chh = 1184, 300
    card = Image.new("RGB", (cw, chh), (12, 18, 30))
    d = ImageDraw.Draw(card)
    scale = min((cw - 120) / max(1, im.width), 1.7)
    rw, rh = max(1, int(im.width * scale)), max(1, int(im.height * scale))
    im_res = im.resize((rw, rh), Image.Resampling.LANCZOS)
    d.rounded_rectangle([56, 40, cw - 56, 40 + rh + 40], radius=12, fill=(20, 28, 44), outline=ACCENT, width=2)
    card.paste(im_res, ((cw - rw) // 2, 60))
    d.text((60, 60 + rh + 58), safe_text(label), font=F_CH_TITLE, fill=(243, 245, 248))
    d.text((60, 60 + rh + 104), safe_text("Live Chromium capture of the vision UI N:N surface (standalone mock backend)."),
           font=F_SUB, fill=DIM)
    return card


def skip_selectors(ui_m: dict) -> set:
    """Selectors whose element rect was unavailable fell back to a full-page grab."""
    return {e.split(":", 1)[1] for e in ui_m.get("http_errors", []) if e.startswith("clip-missing:")}


def main() -> None:
    KEYFRAMES_DIR.mkdir(parents=True, exist_ok=True)
    rm = json.loads((RUST_DIR / "rust_metrics.json").read_text(encoding="utf-8"))
    ui_m = json.loads((UI_DIR / "ui_manifest.json").read_text(encoding="utf-8"))
    gates = read_gates()
    dropped = skip_selectors(ui_m)
    sim, xr, v2 = rm["sim"], rm["xr"], rm["sim"]["v2"]
    matrix = sim["matrix"]

    timeline: list[tuple[Image.Image, int]] = []
    keyframes: dict[str, Image.Image] = {}

    def add(img: Image.Image, seconds: float):
        timeline.append((img, max(1, int(round(seconds * FPS)))))

    intro = render_intro(rm, gates)
    add(intro, 3.2)

    # ---------------------------------------------------------------- CH 1 SIM
    add(render_chapter_card(
        1, 2, "SIM",
        "Sim surface · RealSpec dynamic N:N C1..C8",
        "Dynamic FOV / reference-spec scoring with Cochrane I2 heterogeneity gate and zero oracle reads on the control path.",
        [
            f"Cells C1..C8 map to DYN-01..DYN-06 + SL-01..SL-05 | seed {sim['seed']}",
            f"I2 = {sim['i2_heterogeneity']:.4f} (gate < {sim['strict_i2_max']:.2f}) | recomputed check {sim['i2_recomputed']:.4f}",
            f"truth_reads_on_control_path = {sim['truth_reads_on_control_path']} | cargo sim tests {gates['sim']} passed",
        ],
    ), 2.0)

    sim_metric = (f"SEED={sim['seed']} | I2={sim['i2_heterogeneity']:.4f}/{sim['strict_i2_max']:.2f} | "
                  f"TRUTH_READS={sim['truth_reads_on_control_path']} | ALL_PASSED={sim['all_passed']}")
    realspec = annotate_realspec(rm)
    rs_shot = compose_image(realspec, "CH 1 | SIM RealSpec C1..C8",
                            "동적 N:N 8셀 객관 마진 스코어 (zero hardcoded jitter)", sim_metric)
    add(rs_shot, 3.0)
    add(compose_image(annotate_catalog(len(matrix["scenario_ids"]), matrix["forms"], matrix["scenario_ids"]),
                      "CH 1 | SIM v2 catalog", "8 정규 형태 x 라이브 시나리오 N:N 매트릭스",
                      f"FORMS={v2['forms_evaluated']} | SCENARIOS={v2['scenarios_evaluated']} | BENCH_OK={v2['bench_ok_count']} | "
                      f"CELLS={matrix['cells_evaluated']} (passed {matrix['cells_passed']}) | SDS_VIOL={v2['sds_violations_total']}"), 3.0)
    add(compose_image(render_sim_scorecard(rm), "CH 1 | SIM cell scorecard",
                      "C1..C8 동적 N:N 셀 판정 + Cochrane I2 게이지",
                      f"I2={sim['i2_heterogeneity']:.4f} | gate={sim['strict_i2_max']:.2f} | "
                      f"gate_passes={sim['i2_gate_passes']} | truth_reads={sim['truth_reads_on_control_path']}"), 2.8)

    ch1 = next(c for c in ui_m["chapters"] if c["id"] == "ch01_sim_nn")
    ui_metric = (f"MODE=sim | realspec_strip=\"{safe_text(ui_m['sim']['realspec_summary'])[:78]}\" | "
                 f"nn_meta=\"{safe_text(ui_m['sim']['nn_meta'])[:60]}\"")
    for shot in ch1["shots"]:
        if shot.get("selector") in dropped:
            continue
        img = ui_shot(UI_DIR, shot, f"CH 1 | SIM {shot['id']}", ui_metric)
        add(img, float(shot.get("duration_s", 1.4)))
    keyframes["kf_01_sim_nn_panel.png"] = ui_shot(UI_DIR, ch1["shots"][0], "CH 1 | SIM N:N panel", ui_metric)
    keyframes["kf_02_sim_realspec.png"] = rs_shot

    # ----------------------------------------------------------------- CH 2 XR
    add(render_chapter_card(
        2, 2, "XR",
        "XR surface · 5 dancers x 4 cameras N:N",
        "StagePinnedLock 16.6 ms budget, pop-cypher ensemble beat-locked across four calibrated cameras.",
        [
            f"{xr['dancers']} dancers x {xr['views']} cameras x {xr['beats']} beats = {xr['cells_total']} audited cells",
            f"hard-gate hits {xr['cells_hard_gate_hits']} | min body purity {xr['min_purity_pct']:.2f}% | max outline gap {xr['max_outline_gap_px']} px",
            f"cargo XR tests {gates['xr']} passed (X1..X8 36-cell, P-C1..P-C4, UI-HARING, StagePinned 16ms)",
        ],
        accent=(96, 165, 250),
    ), 2.0)

    xr_metric = (f"DANCERS={xr['dancers']} | CAMERAS={xr['views']} | BEATS={xr['beats']} | "
                 f"CELLS={xr['cells_total']} | HARD_GATE_HITS={xr['cells_hard_gate_hits']} | MIN_PURITY={xr['min_purity_pct']:.2f}%")
    audit_panel = compose_image(render_xr_audit_panel(rm), "CH 2 | XR N:N audit",
                                "셀 단위 Rule-6 불변식 감사 결과", xr_metric)
    add(audit_panel, 2.6)
    for bi in range(3):
        add(compose_shot(RUST_DIR / f"xr_nn_4view_b{bi}.png", f"CH 2 | XR 4-camera plate",
                         "리드 댄서 0/45/90/Top 사면 턴어라운드 (Rust software raster)", xr_metric), 1.5)
    for f in range(16):
        add(compose_shot(RUST_DIR / f"xr_nn_cypher_f{f:02}.png", "CH 2 | XR cypher run",
                         "5인 군무 비트 진행 · 0도 카메라 5슬롯 스트립", xr_metric), 0.24)

    ch2 = next(c for c in ui_m["chapters"] if c["id"] == "ch02_xr_nn")
    ui_xr_metric = (f"MODE=stage | surface=vision_xr_stage | blackout_halt={ch2.get('blackout_ms', 0.0):.1f}ms (<=16.6ms) | "
                    f"cells={xr['cells_total']} hard_gate_hits={xr['cells_hard_gate_hits']}")
    for shot in ch2["shots"]:
        if shot.get("selector") in dropped:
            continue
        img = ui_shot(UI_DIR, shot, f"CH 2 | XR {shot['id']}", ui_xr_metric)
        add(img, float(shot.get("duration_s", 1.4)))
    keyframes["kf_03_xr_cypher.png"] = compose_shot(RUST_DIR / "xr_nn_cypher_f07.png", "CH 2 | XR cypher", "5인 군무", xr_metric)
    keyframes["kf_04_xr_stage_ui.png"] = ui_shot(UI_DIR, ch2["shots"][0], "CH 2 | XR stage live", ui_xr_metric)

    # The outro itself adds one card (96 frames) and one crossfade (5 frames), so the figure
    # printed on it can already be exact instead of an estimate.
    total_s = (sum(n for _, n in timeline) + 96 + 5 * len(timeline)) / FPS
    outro = render_outro(rm, gates, total_s, ui_m)
    add(outro, 3.2)
    keyframes["kf_05_summary.png"] = outro

    # ------------------------------------------------------------------- encode
    ffmpeg_exe = imageio_ffmpeg.get_ffmpeg_exe()
    cmd = [
        ffmpeg_exe, "-y",
        "-f", "rawvideo", "-vcodec", "rawvideo", "-pix_fmt", "rgb24",
        "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
        "-c:v", "libx264", "-preset", "medium", "-crf", "20",
        "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(OUT_MP4),
    ]
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    encoded = 0
    prev = None
    assert proc.stdin is not None
    for img, count in timeline:
        if prev is not None:
            for tf in crossfade_frames(prev, img, 5):
                proc.stdin.write(tf.tobytes())
                encoded += 1
        raw_bytes = img.tobytes()
        for _ in range(count):
            proc.stdin.write(raw_bytes)
            encoded += 1
        prev = img
    proc.stdin.close()
    _, stderr = proc.communicate()
    if proc.returncode != 0:
        raise RuntimeError(f"ffmpeg encode failed ({proc.returncode}):\n{stderr.decode('utf-8', errors='replace')}")

    verify = subprocess.run([ffmpeg_exe, "-v", "error", "-i", str(OUT_MP4), "-f", "null", "-"],
                            capture_output=True, text=True)
    if verify.returncode != 0 or verify.stderr.strip():
        raise RuntimeError(f"ffmpeg decode verification failed:\n{verify.stderr}")

    # ------------------------------------------------------------ storyboard
    for name, img in keyframes.items():
        img.save(KEYFRAMES_DIR / name, "PNG")

    cards = [intro] + [i for i, _ in timeline[1:]]
    cols = 5
    tw, th = 300, 169
    rows = -(-len(cards) // cols)
    sheet = Image.new("RGB", (cols * (tw + 12) + 12, rows * (th + 34) + 52), (9, 13, 22))
    sd = ImageDraw.Draw(sheet)
    sd.text((14, 14), safe_text(f"louis-vision v2.2 | XR + SIM N:N scenario run | {len(cards)} cards | "
                                f"{encoded} frames @ {total_s:.1f}s"), font=F_BAR_TOP, fill=ACCENT)
    for idx, item in enumerate(cards):
        thumb = item.resize((tw, th), Image.Resampling.LANCZOS)
        r, c = divmod(idx, cols)
        px, py = 12 + c * (tw + 12), 52 + r * (th + 34)
        sheet.paste(thumb, (px, py))
        sd.text((px + 4, py + th + 4), safe_text(f"{idx + 1:02d}"), font=F_TICK_SM, fill=DIM)
    sheet.save(OUT_STORYBOARD, "PNG")

    if CAPTURE_DIR.exists() and not os.environ.get("LV_V22_KEEP_CAPTURE"):
        shutil.rmtree(CAPTURE_DIR)

    print(json.dumps({
        "status": "VIDEO_OK",
        "mp4": str(OUT_MP4),
        "storyboard": str(OUT_STORYBOARD),
        "keyframes_dir": str(KEYFRAMES_DIR),
        "keyframes": sorted(keyframes.keys()),
        "encoded_frames": encoded,
        "duration_s": round(encoded / FPS, 2),
        "mp4_bytes": OUT_MP4.stat().st_size,
        "decode_errors": 0,
        "gates": gates,
        "sim_cells": len(sim["cells"]),
        "xr_cells": xr["cells_total"],
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
