# scripts/edit_v22_nn_robot_action_video.py
# Companion edit for the v2.2 N:N run: the ROBOT, not the dashboard.
#
# Consumes artifacts/v22_robot_action/{frames/*.webp,action_manifest.json} produced by
# scripts/record_v22_nn_robot_action.mjs and emits artifacts/v22_sim_nn_robot_action.mp4.
#
# The engine frames are already 1280x720, so they are shown full-bleed with a thin caption bar
# instead of being letterboxed into a card. The action sequence uses hard cuts: a 5-frame
# crossfade between two poses of a walking body reads as a blur and destroys the motion the
# whole video exists to show.

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
CAP = REPO_ROOT / "artifacts" / "v22_robot_action"
FRAME_DIR = CAP / "frames"
MANIFEST = CAP / "action_manifest.json"
OUT_MP4 = REPO_ROOT / "artifacts" / "v22_sim_nn_robot_action.mp4"
OUT_STORYBOARD = REPO_ROOT / "artifacts" / "v22_robot_action_storyboard.png"

W, H, FPS = 1280, 720, 30
BAND_TOP, BAND_BOT = 34, 30

FONT_BOLD = r"C:\Windows\Fonts\malgunbd.ttf"
FONT_REG = r"C:\Windows\Fonts\malgun.ttf"
FONT_MONO = r"C:\Windows\Fonts\consola.ttf"


def load_font(p: str, size: int):
    return ImageFont.truetype(p, size) if os.path.exists(p) else ImageFont.load_default()


F_TITLE = load_font(FONT_BOLD, 34)
F_SUB = load_font(FONT_REG, 19)
F_BADGE = load_font(FONT_BOLD, 14)
F_ROW = load_font(FONT_REG, 17)
F_CAP = load_font(FONT_BOLD, 15)
F_MONO = load_font(FONT_MONO, 13)
# consola has no Hangul glyphs, and the telemetry line carries Korean ground/action labels.
F_METRIC = load_font(FONT_REG, 14)

ACCENT = (56, 189, 248)
GREEN = (110, 231, 183)
AMBER = (252, 211, 77)
RED = (248, 113, 113)
DIM = (168, 182, 202)
WHITE = (243, 245, 248)


def safe(t: str) -> str:
    return (str(t).replace("✦", "*").replace("≤", "<=").replace("≥", ">=")
            .replace("→", "->").replace("×", "x").replace("·", "|").replace("²", "2")
            .replace("³", "3").replace("₁", "1").replace("₂", "2"))


def gradient(c1=(6, 10, 18), c2=(14, 22, 38)) -> Image.Image:
    y = np.linspace(0.0, 1.0, H, dtype=np.float32)[:, None, None]
    arr = (np.array(c1, np.float32) * (1 - y) + np.array(c2, np.float32) * y).astype(np.uint8)
    return Image.fromarray(np.broadcast_to(arr, (H, W, 3)).copy(), "RGB")


def frame(name: str) -> Image.Image:
    for ext in (".webp", ".png"):
        p = FRAME_DIR / (name + ext)
        if p.exists():
            with Image.open(p) as raw:
                im = raw.convert("RGB")
            if im.size != (W, H):
                im = im.resize((W, H), Image.Resampling.LANCZOS)
            return im
    raise FileNotFoundError(f"{name} not captured")


def overlay_caption(im: Image.Image, badge: str, cap: str, metric: str, accent=ACCENT) -> Image.Image:
    """Thin translucent bars so the robot keeps the whole frame."""
    out = im.copy()
    veil = Image.new("RGB", (W, BAND_TOP + BAND_BOT), (6, 10, 18))
    out.paste(veil, (0, 0))
    out.paste(veil, (0, H - BAND_BOT))
    d = ImageDraw.Draw(out)
    d.rectangle([0, BAND_TOP - 1, W, BAND_TOP], fill=accent)
    d.rectangle([0, H - BAND_BOT, W, H - BAND_BOT + 1], fill=accent)
    d.text((16, 8), safe(badge), font=F_CAP, fill=accent)
    bw = d.textlength(safe(badge), font=F_CAP)
    d.text((int(16 + bw + 20), 9), safe(cap), font=F_ROW, fill=WHITE)
    d.text((16, H - BAND_BOT + 8), safe(metric), font=F_METRIC, fill=GREEN)
    return out


def telemetry_line(f: dict) -> str:
    parts = [f"tick {f.get('tick')}", f"t {(f.get('tick') or 0) / 10:.1f}s"]
    if f.get("x") is not None and f.get("z") is not None:
        parts.append(f"pos ({float(f['x']):.2f}, {float(f['z']):.2f})")
    if f.get("program_action"):
        parts.append(str(f["program_action"])[:34])
    if f.get("event"):
        parts.append(f"EVENT {f['event']}")
    if f.get("action_ko"):
        parts.append(f"행위 {safe(f['action_ko'])}")
    parts.append("moving=TRUE" if (f.get("moving_phys") or f.get("moving")) else "moving=false")
    if f.get("nn_open"):
        parts.append(f"N:N 활성 {f['nn_open']}")
    if f.get("walk_slips"):
        parts.append(f"slips {f['walk_slips']}")
    marg = f.get("kf_margin", f.get("margin"))
    if marg is not None:
        parts.append(f"margin {float(marg):.3f}")
    if f.get("peak_ratio") is not None:
        parts.append(f"peak {float(f['peak_ratio']):.2f}")
    if f.get("slope_deg") is not None:
        parts.append(f"slope {float(f['slope_deg']):.1f}deg")
    if f.get("ground"):
        parts.append(safe(f["ground"]))
    return " | ".join(str(p) for p in parts)


def trajectory_card(m: dict) -> Image.Image:
    """Top-down path from the poses the step responses reported: the walk, drawn as a line."""
    pts = (m.get("motion") or {}).get("trajectory") or []
    img = gradient((7, 11, 18), (15, 24, 40))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([56, 44, W - 56, H - 44], radius=16, fill=(12, 19, 32), outline=ACCENT, width=2)
    d.text((86, 62), safe(f"ACT 1 | 궤적 (top-down x/z)  {len(pts)} pose"), font=F_CAP, fill=ACCENT)
    if len(pts) < 2:
        d.text((86, 120), "pose 없음 - world_frame 은 self 좌표를 주지 않고 step 응답에서만 읽는다",
               font=F_ROW, fill=RED)
        return img

    xs = [p[0] for p in pts]
    zs = [p[1] for p in pts]
    pad, x0, y0 = 120, 96, 118
    box_w, box_h = W - 2 * pad, H - 2 * pad - 90
    span = max(max(xs) - min(xs), max(zs) - min(zs), 1e-6)
    sc = min(box_w, box_h) / span

    def px(x, z):
        return (x0 + (x - min(xs)) * sc + (box_w - span * sc) / 2,
                y0 + box_h - ((z - min(zs)) * sc + (box_h - span * sc) / 2))

    d.rectangle([x0 - 12, y0 - 12, x0 + box_w + 12, y0 + box_h + 12], outline=(46, 64, 92))
    path = [(px(a[0], a[1])) for a in pts]
    for i in range(1, len(path)):
        t = i / len(path)
        col = (int(56 + 150 * t), int(189 - 60 * t), int(248 - 100 * t))
        d.line([path[i - 1], path[i]], fill=col, width=4)
    for i, p in enumerate(path):
        if i % max(1, len(path) // 14) == 0 or i == len(path) - 1:
            d.ellipse([p[0] - 4, p[1] - 4, p[0] + 4, p[1] + 4], fill=(226, 232, 240))
    s, e = path[0], path[-1]
    d.ellipse([s[0] - 11, s[1] - 11, s[0] + 11, s[1] + 11], outline=GREEN, width=3)
    d.text((s[0] + 16, s[1] - 9), "start", font=F_BADGE, fill=GREEN)
    d.ellipse([e[0] - 11, e[1] - 11, e[0] + 11, e[1] + 11], outline=RED, width=3)
    d.text((e[0] + 16, e[1] - 9), "end", font=F_BADGE, fill=RED)

    mo = m["motion"]
    for ev in mo.get("events") or []:
        idx = min(range(len(pts)), key=lambda i: abs(pts[i][2] - ev["tick"]))
        p = path[idx]
        d.polygon([(p[0], p[1] - 10), (p[0] + 10, p[1]), (p[0], p[1] + 10), (p[0] - 10, p[1])],
                  outline=AMBER, width=3)
        d.text((p[0] + 13, p[1] - 22), safe(f'{ev["label"]} @{ev["tick"]}'), font=F_MONO, fill=AMBER)

    info = (f"직선 변위 {mo.get('displacement_m')} m  |  경로 길이 {mo.get('path_length_m')} m  |  "
            f"x 범위 {(max(xs) - min(xs)):.2f} m  z 범위 {(max(zs) - min(zs)):.2f} m  |  "
            f"점 색 = 런 진행 순서  |  다이아 = 포크 이벤트")
    d.rectangle([56, H - 92, W - 56, H - 44], fill=(10, 16, 26))
    d.text((86, H - 82), safe(info), font=F_ROW, fill=GREEN)
    return img


def motion_stats(act: list[dict]) -> dict:
    ticks = [f["tick"] for f in act if isinstance(f.get("tick"), int)]
    slopes = [float(f["slope_deg"]) for f in act if f.get("slope_deg") is not None]
    grounds = [f.get("ground") or "" for f in act if f.get("ground")]
    seen, order = set(), []
    for g in grounds:
        if g not in seen:
            seen.add(g)
            order.append(g)
    margins = [float(f["margin"]) for f in act if isinstance(f.get("margin"), (int, float))]
    return {
        "tick0": ticks[0] if ticks else None,
        "tick1": ticks[-1] if ticks else None,
        "sim_s": (ticks[-1] - ticks[0]) / 10 if len(ticks) > 1 else 0,
        "slopes": (min(slopes), max(slopes)) if slopes else (None, None),
        "grounds": order,
        "margin_min": min(margins) if margins else None,
        "margin_max": max(margins) if margins else None,
    }


def title_card(m: dict) -> Image.Image:
    img = gradient((7, 11, 18), (18, 30, 52))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([56, 46, W - 56, H - 46], radius=18, fill=(14, 21, 34), outline=ACCENT, width=2)
    d.text((92, 78), "QNTOLOGY LOUIS-VISION v2.2 | SIM N:N ROBOT ACTION REEL", font=F_BADGE, fill=ACCENT)
    d.text((92, 112), "N:N 시나리오를 하는 로봇 본체 (엔진 렌더 1280x720)", font=F_TITLE, fill=WHITE)
    mo = m.get("motion", {})
    st = motion_stats([f for f in m["frames"] if f.get("kind") == "action"])
    rows = [
        ("Run", f"{m.get('run_id')}  seed 20260501  backend {m.get('base')}"),
        ("Sampling", f"{m.get('render')} world_frame every {m.get('seq_ticks')} ticks"
                     f" ({(m.get('seq_ticks') or 0) / 10:.1f}s sim) | {m.get('action_frames')} action frames"
                     f" + {m.get('orbit_frames')} orbit + {m.get('view_frames')} views + {m.get('closeup_frames')} close-ups"),
        ("Motion proof", f"moving {mo.get('frames_moving_flag')}/{mo.get('of_action_frames')} frames"
                         f" | tick {st['tick0']} -> {st['tick1']} = {st['sim_s']:.0f}s of sim time"
                         f" | path {mo.get('path_length_m')} m, straight {mo.get('displacement_m')} m"
                         f" | slope {st['slopes'][0]:.1f} .. {st['slopes'][1]:.1f} deg"),
        ("Terrain crossed", " -> ".join(st["grounds"]) or "-"),
        ("Balance", f"margin {st['margin_min']:.3f} .. {st['margin_max']:.3f} (chase overlay)"
                    f" | actions: {', '.join(mo.get('actions_seen') or []) or '-'} | renderer:"
                    " chase::render + joint/ZMP/support overlay"),
    ]
    y = 176
    for k, v in rows:
        d.rounded_rectangle([92, y, W - 92, y + 76], radius=10, fill=(22, 32, 50), outline=(48, 66, 94))
        d.text((112, y + 26), safe(k), font=F_BADGE, fill=GREEN)
        txt = safe(v)
        d.text((312, y + 16), txt[:88], font=F_ROW, fill=(230, 237, 243))
        if len(txt) > 88:
            d.text((312, y + 44), txt[88:176], font=F_ROW, fill=(230, 237, 243))
        y += 90
    return img


def section_card(title: str, sub: str, bullets: list[str], accent=ACCENT) -> Image.Image:
    img = gradient((9, 13, 22), (20, 32, 52))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([84, 96, W - 84, H - 96], radius=16, fill=(15, 22, 36), outline=accent, width=2)
    d.text((120, 130), safe(title), font=F_TITLE, fill=WHITE)
    d.text((120, 182), safe(sub), font=F_SUB, fill=DIM)
    y = 240
    for b in bullets:
        d.rounded_rectangle([120, y, W - 120, y + 56], radius=8, fill=(22, 33, 52), outline=(44, 62, 88))
        d.text((140, y + 17), safe(b), font=F_ROW, fill=(219, 234, 254))
        y += 70
    return img


def contact_sheet(names: list[str], cols: int = 4, rows: int = 3) -> Image.Image:
    """First / middle / last poses side by side: one image that proves the body travelled."""
    tw, th = W // cols, H // rows
    sheet = Image.new("RGB", (cols * tw, rows * th), (8, 12, 20))
    for i, n in enumerate(names[:cols * rows]):
        im = frame(n).resize((tw, th), Image.Resampling.LANCZOS)
        r, c = divmod(i, cols)
        sheet.paste(im, (c * tw, r * th))
        d = ImageDraw.Draw(sheet)
        d.rectangle([c * tw, r * th, c * tw + 96, r * th + 20], fill=(6, 10, 18))
        d.text((c * tw + 5, r * th + 3), safe(n), font=F_MONO, fill=ACCENT)
    return sheet.resize((W, H), Image.Resampling.LANCZOS)


def main() -> None:
    m = json.loads(MANIFEST.read_text(encoding="utf-8"))
    by_kind: dict[str, list[dict]] = {}
    for f in m["frames"]:
        by_kind.setdefault(f.get("kind", "other"), []).append(f)

    timeline: list[tuple[Image.Image, int, bool]] = []  # (image, frames, crossfade_before)

    def add(img: Image.Image, seconds: float, xf: bool = True):
        timeline.append((img, max(1, int(round(seconds * FPS))), xf))

    add(title_card(m), 4.0, xf=False)

    act = by_kind.get("action", [])
    if act:
        add(section_card(
            "ACT 1 | 짐을 향해 걸어 밀착하고 들어올린다",
            "엔진이 실제로 렌더한 3인칭 추적 화면. 매 컷은 시뮬 1.0초 간격이며 관절 점 색 = 토크 비율,"
            " 타원 = ZMP, 선 = 지지다각형.",
            [f"{len(act)} 프레임 | tick {m['motion']['tick_range'][0]} -> {m['motion']['tick_range'][1]}"
             f" | {m['motion']['sim_seconds']}s 시뮬 시간"
             f" | pose {m['motion'].get('poses_recorded')}/{m['motion']['of_action_frames']} 틱 조인",
             f"경로 {m['motion'].get('path_length_m')} m (직선 {m['motion'].get('displacement_m')} m)"
             f" | moving {m['motion']['frames_moving_flag']}/{m['motion']['of_action_frames']}"
             f" | 집기 이벤트 {len(m['motion'].get('events') or [])}회",
             "크로스페이드 없음: 두 자세 사이 블렌드는 움직임을 뭉개버린다"],
        ), 3.0)
        for i, f in enumerate(act):
            add(overlay_caption(frame(f["file"].rsplit(".", 1)[0]), f"ACT {i + 1:03d} | chase",
                                safe(f.get("status_ko") or f.get("action_ko") or "N:N 동작"),
                                telemetry_line(f)), 8 / FPS, xf=(i == 0))
        add(overlay_caption(contact_sheet([f["file"].rsplit(".", 1)[0] for f in act[::max(1, len(act) // 12)]]),
                            "ACT 1 | 타임랩스 12분할", "같은 런의 시작 -> 끝, 12프레임만 모은 것",
                            f"tick {m['motion']['tick_range']} | min margin {m['motion']['min_margin']}",
                            accent=AMBER), 3.2)

        if (m.get("motion") or {}).get("trajectory"):
            add(trajectory_card(m), 4.0)

    orb = by_kind.get("orbit", [])
    if orb:
        add(section_card("ACT 2 | 같은 순간을 360도로 돈다",
                         "chase:궤도각 을 -180도부터 회전. 본체·짐·지지다각형이 서로 다른 면에서 보인다.",
                         [f"{len(orb)} 앵글 | 배율 고정 | 프레임마다 world_frame 재렌더"], accent=(96, 165, 250)), 2.4)
        for i, f in enumerate(orb):
            add(overlay_caption(frame(f["file"].rsplit(".", 1)[0]), f"ORBIT {f.get('az')} deg",
                                "3인칭 궤도 턴어라운드", f"tick {f.get('tick')} | view={f['view']}"),
                5 / FPS, xf=(i == 0))

    vw = by_kind.get("view", [])
    if vw:
        add(section_card("ACT 3 | 8개 시점 비교", "같은 틱에서 view 마다 엔진이 만든 화면.",
                         [", ".join(f["view"] for f in vw)], accent=GREEN), 2.4)
        for i, f in enumerate(vw):
            add(overlay_caption(frame(f["file"].rsplit(".", 1)[0]), f"VIEW {f.get('view_label')}",
                                "시점별 동일 순간 렌더", telemetry_line(f)), 1.5, xf=(i == 0))

    cl = by_kind.get("closeup", [])
    if cl:
        add(section_card("ACT 4 | 클로즈업 (아이소 배율 4.0 + 손 근접)",
                         "iso:0:4 는 엔진 등각 카메라의 최대 배율, focus:hand 는 작업 부위 근접 카메라.",
                         [f"{len(cl)} 프레임 | 손·허리·목·다리 관절 비율과 토크가 화면을 채운다"], accent=AMBER), 2.4)
        for i, f in enumerate(cl):
            add(overlay_caption(frame(f["file"].rsplit(".", 1)[0]), f"CLOSEUP {f['view']}",
                                "작업 부위 클로즈업", telemetry_line(f)), 6 / FPS, xf=(i == 0))

    dash = by_kind.get("dashboard", [])
    for f in dash:
        p = FRAME_DIR / f["file"]
        if not p.exists():
            continue
        with Image.open(p) as raw:
            im = raw.convert("RGB")
        if im.size != (W, H):
            im = im.resize((W, H), Image.Resampling.LANCZOS)
        add(overlay_caption(im, "DASH | N:N 판", safe(f.get("label", "")),
                            "판정 근거(숫자)는 이 쪽에 있다 / 본체 화면은 위 액트들"), float(f.get("duration_s", 2.4)))

    mo = m.get("motion", {})
    st = motion_stats([f for f in m["frames"] if f.get("kind") == "action"])
    total_s = (sum(n for _, n, _ in timeline) + 96 + 5 * sum(1 for e in timeline[1:] if e[2])) / FPS
    end = Image.new("RGB", (W, H), (10, 14, 22))
    d = ImageDraw.Draw(end)
    d.rounded_rectangle([70, 70, W - 70, H - 70], radius=18, fill=(14, 21, 34), outline=GREEN, width=2)
    d.text((106, 104), "ROBOT ACTION SUMMARY", font=F_BADGE, fill=GREEN)
    d.text((106, 138), "본체가 실제로 걸어서 짐에 밀착하고 들었다", font=F_TITLE, fill=WHITE)
    lines = [
        f"- {total_s:.1f}s @ 1280x720 30fps H.264 | {len(act)} action + {len(orb)} orbit + {len(vw)} views + {len(cl)} close-ups",
        f"- moving {mo.get('frames_moving_flag')}/{mo.get('of_action_frames')} frames | tick {st['tick0']}"
        f" -> {st['tick1']} = {st['sim_s']:.0f}s of simulated time"
        f" | walked path {mo.get('path_length_m')} m (straight {mo.get('displacement_m')} m)",
        f"- slope {st['slopes'][0]:.1f} .. {st['slopes'][1]:.1f} deg | terrain: {' -> '.join(st['grounds'])}",
        f"- 집기 이벤트: " + (", ".join(f"{e['label']}@{e['tick']}" for e in mo.get("events") or []) or "없음"),
        f"- 프로그램: " + (" -> ".join(str(a)[:26] for a in (mo.get("program_actions") or [])[:4]) or "-"),
        f"- balance margin {st['margin_min']:.3f} .. {st['margin_max']:.3f} | slips {mo.get('max_walk_slips')}"
        f" | actions: {', '.join(mo.get('actions_seen') or ['-'])}",
        f"- every pixel of ACT 1-4 is sandbox-runtime's own renderer, not a browser canvas",
    ]
    y = 206
    for ln in lines:
        txt = safe(ln)
        d.text((106, y), txt[:96], font=F_ROW, fill=(219, 234, 254))
        if len(txt) > 96:
            d.text((106, y + 26), txt[96:], font=F_ROW, fill=(219, 234, 254))
        y += 66

    timeline.append((end, int(round(4.0 * FPS)), True))

    ff = imageio_ffmpeg.get_ffmpeg_exe()
    cmd = [ff, "-y", "-f", "rawvideo", "-vcodec", "rawvideo", "-pix_fmt", "rgb24",
           "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
           "-c:v", "libx264", "-preset", "medium", "-crf", "20",
           "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(OUT_MP4)]
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    assert proc.stdin is not None
    encoded = 0
    prev = None
    for img, n, xf in timeline:
        if prev is not None and xf:
            a, b = np.asarray(prev, np.float32), np.asarray(img, np.float32)
            for k in range(1, 6):
                alpha = k / 6.0
                proc.stdin.write(((a * (1 - alpha) + b * alpha).clip(0, 255).astype(np.uint8)).tobytes())
                encoded += 1
        raw = img.tobytes()
        for _ in range(n):
            proc.stdin.write(raw)
            encoded += 1
        prev = img
    proc.stdin.close()
    _, stderr = proc.communicate()
    if proc.returncode != 0:
        raise RuntimeError(f"ffmpeg encode failed:\n{stderr.decode('utf-8', 'replace')[-1500:]}")

    ver = subprocess.run([ff, "-v", "error", "-i", str(OUT_MP4), "-f", "null", "-"], capture_output=True, text=True)
    if ver.returncode != 0 or ver.stderr.strip():
        raise RuntimeError(f"decode verification failed:\n{ver.stderr}")

    cards = [i for i, _, _ in timeline]
    cols, tw, th = 6, 210, 118
    rows = -(-len(cards) // cols)
    sheet = Image.new("RGB", (cols * (tw + 10) + 10, rows * (th + 26) + 46), (9, 13, 22))
    sd = ImageDraw.Draw(sheet)
    sd.text((12, 12), safe(f"v2.2 SIM N:N robot action | {len(cards)} cards | {encoded} frames"
                           f" | {encoded / FPS:.1f}s | full-bleed engine renders"), font=F_CAP, fill=ACCENT)
    for idx, im in enumerate(cards):
        r, c = divmod(idx, cols)
        sheet.paste(im.resize((tw, th), Image.Resampling.LANCZOS), (10 + c * (tw + 10), 44 + r * (th + 26)))
    sheet.save(OUT_STORYBOARD, "PNG")

    print(json.dumps({
        "status": "ROBOT_VIDEO_OK", "mp4": str(OUT_MP4), "storyboard": str(OUT_STORYBOARD),
        "cards": len(cards), "encoded_frames": encoded, "duration_s": round(encoded / FPS, 2),
        "mp4_bytes": OUT_MP4.stat().st_size, "decode_errors": 0, "motion": mo,
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
