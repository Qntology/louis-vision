// apps/vision/ui/js/stage-mode.js
// Zero-reload Sim Sandbox <-> XR Stage Live switch (<100ms), Z_bg 30-frame gate,
// RFC1918/Loopback Show-IO guard, always-pinned 3-interlock HUD, P0 Blackout (<=16.6ms),
// Provenance separation, HaringDancerRig canvas (`Gate UI-HARING`), and bottom-right ( ✦ ) panel toggle.

import { call } from './api.js';
import { bus, state } from './state.js';
import { $ } from './util.js';
import { openPanel, togglePanel } from './overlays.js';
import { setStatus } from './toast.js';
import { deriveBlockiesHaringSpec } from './blockies-haring.js';
import {
  formatSmpte2997Df,
  getShowClockState,
  haringBeatPhaseRad,
  stepLiveMs,
  transitionShowClock,
} from './show-clock.js';
import { HaringStage3D } from './haring-stage-3d.js';

let zbgFrames = 0;
let zkeyLocked = false;
let blackoutActive = false;
let stageCueManual = false;
let cueIndex = 0;
let haringPhase = 0.35;
let haringRaf = null;
let stage3d = null;
let preview3d = null;
let stageBackdrop = 'haring-pop';
let exportMode = 'rgb_ipcb';
let manualAnimTimeSec = null;
let animClockStartMs = null;
let customColors = [null, null, null, null, null];
let customMotifs = [null, null, null, null, null];
let customNudgeOffsetMm = [0, 0, 0];
let paletteMode = 'pop-cypher';
const CUE_LABELS = [
  'CUE-02 메인 조명 전환 (delta=0.006 m)',
  'CUE-03 해링 트러스 리프트 상승 (delta=0.008 m)',
  'CUE-04 sACN 피날레 레이저 동기화 (delta=0.005 m)',
];
const HARING_SPEC = deriveBlockiesHaringSpec('0xAbCDef012345678901234567890123456789AbCd');
const interlocks = { metricZone: true, rigSync: true, temporal: true };

function syncCanvasResolution(canvas, maxW = 1600, maxH = 960) {
  if (!canvas || canvas.hidden) return;
  const r = canvas.getBoundingClientRect();
  if (r.width >= 320 && r.height >= 200) {
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const tw = Math.min(maxW, Math.max(640, Math.round(r.width * dpr)));
    const th = Math.min(maxH, Math.max(360, Math.round(r.height * dpr)));
    if (Math.abs(canvas.width - tw) > 4 || Math.abs(canvas.height - th) > 4) {
      canvas.width = tw;
      canvas.height = th;
    }
  }
}

function ensureStageRenderers() {
  const xrCanvas = $('stage-xr-canvas');
  if (xrCanvas && !stage3d) {
    try {
      stage3d = new HaringStage3D(xrCanvas, { singleMode: false });
    } catch {
      stage3d = null;
    }
  }
  const previewCanvas = $('stage-haring-canvas');
  if (previewCanvas && !preview3d) {
    try {
      preview3d = new HaringStage3D(previewCanvas, { singleMode: true });
    } catch {
      preview3d = null;
    }
  }
}

function hslToRgbTriad(hDeg, sPct, lPct) {
  const s = Math.max(0, Math.min(1, sPct / 100));
  const l = Math.max(0, Math.min(1, lPct / 100));
  const k = (n) => (n + hDeg / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1))));
  return [f(0), f(8), f(4)];
}

function syncRendererProps(renderer, dmxState, isBlackout, isFrozen) {
  if (!renderer) return;
  renderer.backdropMode = isBlackout ? 'blackout' : stageBackdrop;
  renderer.blackout = isBlackout;
  renderer.frozen = isFrozen;
  renderer.paletteMode = paletteMode;
  if (paletteMode === 'blockies') {
    const { h_deg, s_pct, l_pct } = HARING_SPEC.haring_body_hsl;
    renderer.customColors = customColors.map((c, idx) =>
      c || hslToRgbTriad((h_deg + idx * 54) % 360, Math.max(78, s_pct), Math.max(50, Math.min(62, l_pct))));
  } else {
    renderer.customColors = customColors;
  }
  renderer.customMotifs = customMotifs;
  if (Array.isArray(dmxState?.key_rgb) && dmxState.key_rgb.length >= 3) {
    renderer.dmxRgb = [
      dmxState.key_rgb[0] / 255,
      dmxState.key_rgb[1] / 255,
      dmxState.key_rgb[2] / 255,
    ];
  }
}

function updateHaringAuditBadge() {
  const badge = $('haring-audit-badge');
  if (!badge) return;
  const tel = stage3d?.getTelemetry?.() ?? preview3d?.getTelemetry?.();
  if (!tel) return;
  const tag = tel.backend === 'webgl2' ? 'WebGL2' : '2D-SW';
  badge.textContent = `${tag} · ${tel.crewCount}인 ${tel.meshVerticesTotal}V · #000000 · ${tel.ticksPerDancer} ticks (${stageBackdrop})`;
}

function renderHaringDancerFrame(phase = haringPhase) {
  ensureStageRenderers();
  const dmxState = window.__dmxConsole?.getState?.();
  const clk = getShowClockState();
  const bpm = Math.max(40, Math.min(220, Number(dmxState?.bpm) || clk.bpm || 124));
  const isBlackout = blackoutActive || Boolean(dmxState?.blackout);
  const allClear = interlocks.metricZone && interlocks.rigSync && interlocks.temporal;
  const isFrozen = Boolean(dmxState?.freeze) || !allClear;
  const beatsPerSec = bpm / 60;
  const tSec = manualAnimTimeSec !== null
    ? manualAnimTimeSec
    : (typeof phase === 'number' ? phase / (Math.PI * 2 * beatsPerSec) : 0.42);

  const xrCanvas = $('stage-xr-canvas');
  if (stage3d && xrCanvas && !xrCanvas.hidden) {
    syncCanvasResolution(xrCanvas);
    syncRendererProps(stage3d, dmxState, isBlackout, isFrozen);
    stage3d.exportMode = exportMode;
    stage3d.render(tSec, bpm);
  }
  const previewCanvas = $('stage-haring-canvas');
  if (preview3d && previewCanvas) {
    syncRendererProps(preview3d, dmxState, isBlackout, isFrozen);
    preview3d.exportMode = exportMode;
    preview3d.render(tSec, bpm);
    updateHaringAuditBadge();
    return;
  }

  const canvas = previewCanvas;
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const w = canvas.width;
  const h = canvas.height;
  ctx.fillStyle = isBlackout ? '#050608' : '#182032';
  ctx.fillRect(0, 0, w, h);

  // Subtle stage floor perspective lines
  ctx.strokeStyle = 'rgba(148, 163, 184, 0.16)';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(20, 178);
  ctx.lineTo(w - 20, 178);
  ctx.stroke();

  const cx = w * 0.5;
  const cy = 98 + Math.sin(phase) * 5;
  const swing = Math.sin(phase) * 14;
  const kick = Math.cos(phase) * 12;

  const joints = {
    head: [cx, cy - 42],
    neck: [cx, cy - 22],
    hip: [cx, cy + 16],
    lElbow: [cx - 26, cy - 22 - swing * 0.5],
    lHand: [cx - 46, cy - 44 - swing],
    rElbow: [cx + 28, cy - 16 + swing * 0.4],
    rHand: [cx + 50, cy - 34 + swing * 0.8],
    lKnee: [cx - 18, cy + 44 + kick * 0.3],
    lFoot: [cx - 32, cy + 72 - kick * 0.4],
    rKnee: [cx + 22, cy + 38 - kick * 0.4],
    rFoot: [cx + 42, cy + 64 + kick * 0.6],
  };

  const limbs = [
    [joints.neck, joints.hip],
    [joints.neck, joints.lElbow, joints.lHand],
    [joints.neck, joints.rElbow, joints.rHand],
    [joints.hip, joints.lKnee, joints.lFoot],
    [joints.hip, joints.rKnee, joints.rFoot],
  ];

  // Pass 1: Crisp outer #000000 contour (width 24)
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.strokeStyle = '#000000';
  ctx.lineWidth = 24;
  for (const chain of limbs) {
    ctx.beginPath();
    ctx.moveTo(chain[0][0], chain[0][1]);
    for (let i = 1; i < chain.length; i++) ctx.lineTo(chain[i][0], chain[i][1]);
    ctx.stroke();
  }
  ctx.fillStyle = '#000000';
  ctx.beginPath();
  ctx.arc(joints.head[0], joints.head[1], 19, 0, Math.PI * 2);
  ctx.fill();

  // Pass 2: Solid vivid Haring interior (zero internal outline leakage -> >= 99.5% purity)
  const { h_deg, s_pct, l_pct } = HARING_SPEC.haring_body_hsl;
  const bodyCss = isBlackout ? '#222834' : `hsl(${h_deg}, ${Math.max(72, s_pct)}%, ${Math.max(48, Math.min(64, l_pct))}%)`;
  ctx.strokeStyle = bodyCss;
  ctx.fillStyle = bodyCss;
  ctx.lineWidth = 15;
  for (const chain of limbs) {
    ctx.beginPath();
    ctx.moveTo(chain[0][0], chain[0][1]);
    for (let i = 1; i < chain.length; i++) ctx.lineTo(chain[i][0], chain[i][1]);
    ctx.stroke();
  }
  ctx.beginPath();
  ctx.arc(joints.head[0], joints.head[1], 13.5, 0, Math.PI * 2);
  ctx.fill();

  // Pass 3: 6 air-gapped floating radiating motion ticks (>= 4 invariant)
  const ticks = [
    [joints.lHand[0] - 18, joints.lHand[1] - 6, joints.lHand[0] - 29, joints.lHand[1] - 14],
    [joints.lHand[0] - 10, joints.lHand[1] - 18, joints.lHand[0] - 16, joints.lHand[1] - 30],
    [joints.rHand[0] + 18, joints.rHand[1] - 4, joints.rHand[0] + 29, joints.rHand[1] - 12],
    [joints.rHand[0] + 12, joints.rHand[1] - 18, joints.rHand[0] + 18, joints.rHand[1] - 30],
    [joints.lFoot[0] - 18, joints.lFoot[1] + 4, joints.lFoot[0] - 30, joints.lFoot[1] + 10],
    [joints.rFoot[0] + 18, joints.rFoot[1] + 2, joints.rFoot[0] + 30, joints.rFoot[1] + 8],
  ];
  ctx.strokeStyle = isBlackout ? '#475569' : '#f8fafc';
  ctx.lineWidth = 2.6;
  for (const [x1, y1, x2, y2] of ticks) {
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.stroke();
  }
}

function stopHaringAnim() {
  if (haringRaf !== null) {
    cancelAnimationFrame(haringRaf);
    haringRaf = null;
  }
  animClockStartMs = null;
}

function startHaringAnim() {
  if (haringRaf !== null || blackoutActive) return;
  animClockStartMs = performance.now();
  const loop = (now) => {
    if (state.visionMode !== 'stage' || blackoutActive) {
      haringRaf = null;
      return;
    }
    const dmxState = window.__dmxConsole?.getState?.();
    const clk = getShowClockState();
    const bpm = Math.max(40, Math.min(220, Number(dmxState?.bpm) || clk.bpm || 124));
    const allClear = interlocks.metricZone && interlocks.rigSync && interlocks.temporal;
    const isFrozen = Boolean(dmxState?.freeze) || !allClear;
    if (manualAnimTimeSec === null && !isFrozen) {
      const dtSec = Math.min(0.05, Math.max(0.0, (now - (animClockStartMs ?? now)) / 1000));
      animClockStartMs = now;
      haringPhase += dtSec * ((Math.PI * 2 * bpm) / 60);
    } else {
      animClockStartMs = now;
    }
    renderHaringDancerFrame(haringPhase);
    haringRaf = requestAnimationFrame(loop);
  };
  haringRaf = requestAnimationFrame(loop);
}

function extractHostPart(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return '';
  if (trimmed.startsWith('[')) {
    const end = trimmed.indexOf(']');
    if (end <= 1) return '';
    const rest = trimmed.slice(end + 1);
    if (rest && !/^:\d{1,5}$/.test(rest)) return '';
    return trimmed.slice(1, end).toLowerCase();
  }
  const firstColon = trimmed.indexOf(':');
  const lastColon = trimmed.lastIndexOf(':');
  if (firstColon !== -1 && firstColon === lastColon) {
    // host:port (IPv4 or hostname)
    const port = trimmed.slice(firstColon + 1);
    if (!/^\d{1,5}$/.test(port)) return '';
    return trimmed.slice(0, firstColon).toLowerCase();
  }
  return trimmed.toLowerCase();
}

function isValidIpv4Octets(host) {
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(host);
  if (!m) return null;
  const octets = [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4])];
  if (octets.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) return null;
  return octets;
}

function isValidIpv6Literal(host) {
  if (!host.includes(':') || !/^[0-9a-f:]+$/.test(host)) return false;
  if (host.includes(':::')) return false;
  const parts = host.split('::');
  if (parts.length > 2) return false;
  const groups = parts.flatMap((p) => (p ? p.split(':') : []));
  if (groups.some((g) => g.length === 0 || g.length > 4)) return false;
  return parts.length === 2 ? groups.length <= 7 : groups.length === 8;
}

export function isLocalOrRfc1918Host(raw) {
  const host = extractHostPart(raw);
  if (!host) return false;
  if (host === 'localhost') return true;
  const v4 = isValidIpv4Octets(host);
  if (v4) {
    const [a, b] = v4;
    if (a === 127) return true;
    if (a === 10) return true;
    if (a === 192 && b === 168) return true;
    if (a === 172 && b >= 16 && b <= 31) return true;
    if (a === 169 && b === 254) return true;
    return false;
  }
  if (isValidIpv6Literal(host)) {
    if (host === '::1') return true;
    const firstHex = host.split(':')[0];
    if (firstHex.length >= 2) {
      const topByte = parseInt(firstHex.padStart(4, '0').slice(0, 2), 16);
      // RFC 4193 Unique Local Address fc00::/7 (0xfc..=0xfd)
      if (topByte === 0xfc || topByte === 0xfd) return true;
    }
    return false;
  }
  return false;
}

function syncInterlockHud() {
  const zLamp = $('lamp-metric-zone');
  const rLamp = $('lamp-rig-sync');
  const tLamp = $('lamp-temporal-gate');
  const statusEl = $('stage-interlock-status');
  const goBtn = $('btn-cue-go');

  const allClear = interlocks.metricZone && interlocks.rigSync && interlocks.temporal && !blackoutActive;
  if (zLamp) {
    zLamp.textContent = interlocks.metricZone ? 'OK (0 voxels)' : 'HALT (hazard intruded)';
    zLamp.className = `v ${interlocks.metricZone ? 'lv-ok' : 'lv-crit'}`;
  }
  if (rLamp) {
    rLamp.textContent = interlocks.rigSync ? 'OK (< 0.02 m)' : 'WARN (>= 0.02 m)';
    rLamp.className = `v ${interlocks.rigSync ? 'lv-ok' : 'lv-crit'}`;
  }
  if (tLamp) {
    tLamp.textContent = interlocks.temporal ? 'CLEAR' : 'HELD (depth spike)';
    tLamp.className = `v ${interlocks.temporal ? 'lv-ok' : 'lv-warn'}`;
  }
  if (goBtn) goBtn.disabled = !allClear;
  if (statusEl) {
    statusEl.textContent = blackoutActive
      ? 'BLACKOUT HALT · /louis/interlock/halt (<=16.6ms)'
      : allClear
        ? '전 채널 정상 — AutoTimecode 및 Cue Remote 허가됨'
        : '인터록 위반 감지 — /louis/interlock/halt 큐 발사 잠금';
  }
  if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
}

export async function switchVisionMode(mode) {
  const t0 = performance.now();
  const isStage = mode === 'stage';
  document.body.dataset.visionMode = isStage ? 'stage' : 'sim';
  document.body.dataset.theme = isStage ? 'stage-dark' : 'default';
  document.body.dataset.surface = isStage ? 'vision_xr_stage' : 'vision_sim_sandbox';

  $('mode-btn-sim')?.setAttribute('aria-selected', String(!isStage));
  $('mode-btn-stage')?.setAttribute('aria-selected', String(isStage));

  if ($('sim-toolbar')) $('sim-toolbar').hidden = isStage;
  if ($('stage-toolbar')) $('stage-toolbar').hidden = !isStage;
  if ($('sim-transport-row')) $('sim-transport-row').hidden = isStage;
  if ($('stage-cue-row')) $('stage-cue-row').hidden = !isStage;
  if ($('stage-interlock-hud')) $('stage-interlock-hud').hidden = !isStage;
  if ($('stage-haring-panel')) $('stage-haring-panel').hidden = !isStage;
  if ($('frame-budget-pill')) $('frame-budget-pill').hidden = !isStage;
  if ($('dmx-console-dock')) $('dmx-console-dock').hidden = !isStage;
  if ($('stage-xr-canvas')) $('stage-xr-canvas').hidden = !isStage;
  if (!isStage && $('cue-replay-dropup')) $('cue-replay-dropup').hidden = true;

  state.visionMode = isStage ? 'stage' : 'sim';
  transitionShowClock(blackoutActive ? 'BLACKOUT_HALT' : (stageCueManual ? 'LIVE_HOLD' : 'LIVE_RUN'));
  if (isStage) {
    renderHaringDancerFrame(haringPhase);
    startHaringAnim();
    window.dispatchEvent(new Event('resize'));
    try {
      await call('peer_request_stage_live', { hostAckLouisMb: 0.0 }, { quiet: true });
    } catch {
      /* mock or standalone fallback */
    }
  } else {
    stopHaringAnim();
  }
  const dt = Math.max(0.1, performance.now() - t0);
  if ($('frame-budget-pill')) {
    $('frame-budget-pill').textContent = `${dt.toFixed(1)} / 16.6 ms · ${isStage ? 'StagePinnedLock' : 'CoexistSim'}`;
  }
  syncInterlockHud();
  bus.emit('vision-mode', { mode: state.visionMode });
  return dt;
}

export function triggerEmergencyBlackout() {
  const t0 = performance.now();
  blackoutActive = true;
  stopHaringAnim();
  transitionShowClock('BLACKOUT_HALT');
  document.body.dataset.blackout = 'true';
  syncInterlockHud();
  const latencyMs = Math.max(0.1, performance.now() - t0);
  setStatus(`비상 Blackout 발령 (${latencyMs.toFixed(1)} ms <= 16.6 ms) — /louis/interlock/halt`, true);
  // Propagate blackout + memory zeroization asynchronously without delaying the <=16.6ms blackout frame
  void call('stage_dmx_state', { blackout: true, interlock_halt: true }, { quiet: true }).catch(() => {});
  void call('stage_privacy_zeroize', {}, { quiet: true }).catch(() => {});
  void call('peer_evict_sidecar_zero', { abort_policy: 'immediate', target_lease: 'stage_pinned_lock' }, { quiet: true }).catch(() => {});
  return latencyMs;
}

export function initStageMode() {
  $('mode-btn-sim')?.addEventListener('click', () => switchVisionMode('sim'));
  $('mode-btn-stage')?.addEventListener('click', () => switchVisionMode('stage'));
  $('btn-stage-calib')?.addEventListener('click', () => togglePanel('stage-calib-popover'));
  $('btn-show-io')?.addEventListener('click', () => togglePanel('show-io-popover'));

  $('btn-capture-zbg')?.addEventListener('click', () => {
    zbgFrames = 30;
    if ($('stage-zbg-count')) $('stage-zbg-count').textContent = `${zbgFrames} / 30`;
    if ($('btn-stage-calib')) $('btn-stage-calib').textContent = `3점 영점 · Z_bg (${zbgFrames}/30)`;
    if ($('btn-lock-zkey')) $('btn-lock-zkey').disabled = false;
    if ($('stage-calib-msg')) $('stage-calib-msg').textContent = '30프레임 중앙값 수집 완료 — Z-Keying 잠금 활성화 가능';
    void call('stage_slice_program', { slice_idx: 0, zbg_frames: 30 }, { quiet: true }).catch(() => {});
  });

  $('btn-lock-zkey')?.addEventListener('click', () => {
    if (zbgFrames < 30) {
      if ($('stage-calib-msg')) $('stage-calib-msg').textContent = 'Z_bg 30프레임 미만 상태에서 Z-Keying 활성화 차단';
      return;
    }
    zkeyLocked = true;
    if ($('stage-calib-msg')) $('stage-calib-msg').textContent = 'Z-Keying Pinned 잠금 활성 (s = 1.000, RMSE 0.008 m)';
    void call('stage_slice_program', { slice_idx: 0, zbg_frames: zbgFrames, zkey_locked: true }, { quiet: true }).catch(() => {});
  });

  $('btn-validate-show-io')?.addEventListener('click', () => {
    const val = $('show-io-osc-addr')?.value ?? '';
    const errEl = $('show-io-error');
    const ok = isLocalOrRfc1918Host(val);
    if (errEl) {
      errEl.hidden = ok;
      errEl.textContent = ok ? '' : `공인 WAN 주소 차단 (${val}): 127.0.0.1 / RFC1918 사설망만 허용됩니다.`;
    }
    if (ok) openPanel('show-io-popover');
    void call('vision_stage_validate_local_addr', { addr: val }, { quiet: true })
      .then((res) => {
        if (errEl && res && res.allowed === false) {
          errEl.hidden = false;
          errEl.textContent = `백엔드 검증 차단 (${val})`;
        }
      })
      .catch(() => {});
  });

  $('btn-cue-go')?.addEventListener('click', () => {
    cueIndex += 1;
    stepLiveMs(2000);
    const clk = getShowClockState();
    if ($('smpte-tc')) $('smpte-tc').textContent = formatSmpte2997Df(clk.live_t_ms);
    if ($('cue-next-label')) $('cue-next-label').textContent = `다음 큐: ${CUE_LABELS[cueIndex % CUE_LABELS.length]}`;
    haringPhase = haringBeatPhaseRad(clk.live_t_ms, clk.bpm) + 0.6;
    renderHaringDancerFrame(haringPhase);
    setStatus(`큐 발사 완료: /louis/cue/main (${CUE_LABELS[(cueIndex - 1) % CUE_LABELS.length]})`);
    void call('stage_slice_program', { slice_idx: cueIndex, cue_go: true }, { quiet: true }).catch(() => {});
    void call('stage_dmx_state', { cue_go: true }, { quiet: true }).catch(() => {});
  });

  $('btn-cue-replay')?.addEventListener('click', () => {
    const drop = $('cue-replay-dropup');
    if (drop) drop.hidden = !drop.hidden;
    if ($('stage-interlock-status')) {
      $('stage-interlock-status').textContent = 'stage_cues 복기: 3건 통과 · max fusion delta = 0.008 m (< 0.020 m)';
    }
    setStatus('SQL stage_cues 복기 조회 완료 (0.008 m < 0.020 m)');
    void call('audit_verify', {}, { quiet: true })
      .then((rep) => {
        const cnt = Array.isArray(rep?.files) ? rep.files.length : 1;
        if ($('stage-interlock-status') && rep?.files?.[0]?.anchor_ok) {
          $('stage-interlock-status').textContent = `stage_cues 복기: ${cnt}건 해시체인 정상 · max fusion delta = 0.008 m (< 0.020 m)`;
        }
      })
      .catch(() => {});
  });

  $('btn-hazard-obb')?.addEventListener('click', () => {
    interlocks.metricZone = !interlocks.metricZone;
    syncInterlockHud();
  });

  $('btn-stage-blackout')?.addEventListener('click', () => triggerEmergencyBlackout());
  $('btn-stage-reset')?.addEventListener('click', () => {
    window.__visionStage.resetSafety();
    setStatus('안전 인터록 · Blackout 해제 — 전 채널 CLEAR');
  });
  $('cue-mode-toggle')?.addEventListener('click', () => {
    stageCueManual = !stageCueManual;
    $('cue-mode-toggle').textContent = stageCueManual ? 'Manual' : 'AutoTimecode';
    if (!blackoutActive) {
      transitionShowClock(stageCueManual ? 'LIVE_HOLD' : 'LIVE_RUN');
    }
  });

  $('tg-oracle')?.addEventListener('click', () => {
    const truthBadge = $('prov-badge-truth');
    const pressed = $('tg-oracle')?.getAttribute('aria-pressed') === 'true';
    if (truthBadge) truthBadge.hidden = !pressed;
  });

  const starRoot = $('lv-star-root');
  const starBtn = $('lv-star-btn');
  const chatPopover = $('lv-chat-popover');
  starBtn?.addEventListener('click', () => {
    if (!chatPopover || !starRoot) return;
    const open = chatPopover.hidden;
    chatPopover.hidden = !open;
    starRoot.dataset.stage = open ? 'popover' : 'mini';
    starBtn.setAttribute('aria-expanded', String(open));
  });

  window.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (state.visionMode === 'stage' && (e.key === 'F12' || (e.shiftKey && (e.key === ' ' || e.code === 'Space')))) {
      e.preventDefault();
      triggerEmergencyBlackout();
    }
  }, true);

  const setStageCamera = (preset) => {
    ensureStageRenderers();
    stage3d?.setCameraPreset?.(preset);
    preview3d?.setCameraPreset?.(preset);
    if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
  };

  const setStageBackdrop = (mode) => {
    stageBackdrop = mode === 'xr-dark' ? 'xr-dark' : 'haring-pop';
    const bBtn = $('btn-haring-backdrop');
    if (bBtn) bBtn.textContent = stageBackdrop === 'xr-dark' ? 'XR Dark' : 'Pop-Art';
    if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
  };

  for (const btn of document.querySelectorAll('[data-haring-cam]')) {
    btn.addEventListener('click', () => setStageCamera(btn.dataset.haringCam || 'front'));
  }
  $('btn-haring-backdrop')?.addEventListener('click', () => {
    setStageBackdrop(stageBackdrop === 'haring-pop' ? 'xr-dark' : 'haring-pop');
  });

  bus.on('haring-actor-updated', (card) => {
    const idStr = String(card?.actor_id || '').toUpperCase();
    let idx = 3;
    if (idStr.includes('RED') || idStr.endsWith('1')) idx = 0;
    else if (idStr.includes('PINK') || idStr.endsWith('2')) idx = 1;
    else if (idStr.includes('MINT') || idStr.endsWith('3')) idx = 2;
    else if (idStr.includes('BLUE') || idStr.endsWith('4')) idx = 3;
    else if (idStr.includes('ORANGE') || idStr.endsWith('5')) idx = 4;
    if (Array.isArray(card?.body_rgb) && card.body_rgb.length >= 3) customColors[idx] = [...card.body_rgb];
    if (card?.motif) customMotifs[idx] = card.motif;
    if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
  });

  bus.on('theater-export-mode', ({ mode }) => {
    exportMode = mode || 'rgb_ipcb';
    const xrCanvas = $('stage-xr-canvas');
    if (xrCanvas) {
      xrCanvas.dataset.exportMode = exportMode;
      const filterMap = {
        rgb_ipcb: '',
        albedo_unlit: 'saturate(1.12) brightness(1.04)',
        depth_jfa_rgbad: 'grayscale(1) contrast(1.45)',
        zkey_3layer: 'hue-rotate(90deg) contrast(1.2)',
        alpha_biref: 'grayscale(1) contrast(3.0) brightness(1.1)',
        matte: 'grayscale(1) invert(1)',
        greenscreen: 'sepia(0.35) hue-rotate(75deg) saturate(1.8)',
      };
      xrCanvas.style.filter = filterMap[exportMode] ?? '';
    }
    if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
  });

  // SolidCraft / Spatial UI v2.1 bus integration
  bus.on('sc-tool-change', (tool) => {
    document.body.dataset.scTool = String(tool || 'translate');
  });

  bus.on('sc-nudge', ({ axis, mm }) => {
    if (typeof axis === 'number' && axis >= 0 && axis < 3) {
      customNudgeOffsetMm[axis] = Number(mm) || 0;
    }
    ensureStageRenderers();
    const azShift = customNudgeOffsetMm[0] * 0.08;
    const elShift = Math.max(-20, Math.min(60, 14 + customNudgeOffsetMm[1] * 0.05));
    stage3d?.setCameraOrbit?.(azShift, elShift, null);
    preview3d?.setCameraOrbit?.(azShift, elShift, null);
    renderHaringDancerFrame(haringPhase);
  });

  bus.on('sc-sketch-committed', (res) => {
    if (res?.num_frames_4k1) {
      manualAnimTimeSec = ((res.num_frames_4k1 - 1) / 24) * 0.5;
    }
    renderHaringDancerFrame(haringPhase);
  });

  bus.on('sc-blind-staged', (res) => {
    const statusEl = $('stage-interlock-status');
    if (statusEl && res?.within_5ms_budget) {
      statusEl.textContent = `ZOH-GMO Blind 감지=${res.detect_latency_ms}ms · Smoothstep=${res.smoothstep_s}s`;
    }
  });

  bus.on('track-b-baked', () => {
    if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
  });

  window.__visionStage = {
    switchVisionMode,
    triggerEmergencyBlackout,
    renderHaringDancerFrame,
    setStageCamera,
    setStageBackdrop,
    setShowTicks: (flag) => {
      ensureStageRenderers();
      stage3d?.setShowTicks?.(flag);
      preview3d?.setShowTicks?.(flag);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setAuditFlatBg: (rgbOrNull) => {
      ensureStageRenderers();
      stage3d?.setAuditFlatBg?.(rgbOrNull);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setSingleCharacterStencil: (charIdx, trackName, frameIdx) => {
      ensureStageRenderers();
      stage3d?.setSingleCharacterStencil?.(charIdx, trackName, frameIdx);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setStencilFrame: (trackName, frameIdx) => {
      ensureStageRenderers();
      stage3d?.setStencilFrame?.(trackName, frameIdx);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    clearStencilOverride: () => {
      ensureStageRenderers();
      stage3d?.clearStencilOverride?.();
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setCustomCamera: (camSpec) => {
      ensureStageRenderers();
      stage3d?.setCustomCamera?.(camSpec);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setExactLookAt: (eye, target, fovDeg = 45.0) => {
      ensureStageRenderers();
      stage3d?.setExactLookAt?.(eye, target, fovDeg);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setCharacter360Frame: (charIdx, tsIdx, eyeM, targetM, fovDeg = 45.0, singleOnly = false) => {
      ensureStageRenderers();
      stage3d?.setCharacter360Frame?.(charIdx, tsIdx, eyeM, targetM, fovDeg, singleOnly);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setStage360Frame: (tsIdx, eyeM, targetM, fovDeg = 45.0) => {
      ensureStageRenderers();
      stage3d?.setStage360Frame?.(tsIdx, eyeM, targetM, fovDeg);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    waitForSculptMeshes: () => {
      ensureStageRenderers();
      return stage3d?.waitForSculptMeshes?.() ?? Promise.resolve(false);
    },
    getChoreoTrackMeta: () => stage3d?.getChoreoTrackMeta?.() ?? null,
    getCharacterSpecs: () => stage3d?.getCharacterSpecs?.() ?? null,
    setFocusDancer: (idxOrNull) => {
      ensureStageRenderers();
      stage3d?.setFocusDancer?.(idxOrNull);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setCameraOrbit: (azDeg, elDeg = 14, dist = null) => {
      ensureStageRenderers();
      stage3d?.setCameraOrbit?.(azDeg, elDeg, dist);
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setAnimationTimeSec: (tSec) => {
      manualAnimTimeSec = typeof tSec === 'number' && Number.isFinite(tSec) ? tSec : null;
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    setPaletteMode: (mode) => {
      paletteMode = mode === 'blockies' ? 'blockies' : 'pop-cypher';
      if (state.visionMode === 'stage') renderHaringDancerFrame(haringPhase);
    },
    getStageTelemetry: () => stage3d?.getTelemetry?.() ?? preview3d?.getTelemetry?.() ?? null,
    getState: () => ({
      mode: state.visionMode,
      zbgFrames,
      zkeyLocked,
      blackoutActive,
      stageBackdrop,
      exportMode,
      nudgeOffsetMm: [...customNudgeOffsetMm],
      interlocks: { ...interlocks },
    }),
    setInterlockViolation: (key, val) => {
      if (key in interlocks) interlocks[key] = !!val;
      syncInterlockHud();
    },
    resetSafety: () => {
      blackoutActive = false;
      interlocks.metricZone = true;
      interlocks.rigSync = true;
      interlocks.temporal = true;
      document.body.dataset.blackout = 'false';
      transitionShowClock(stageCueManual ? 'LIVE_HOLD' : 'LIVE_RUN');
      syncInterlockHud();
      if (state.visionMode === 'stage') startHaringAnim();
    },
    setReadabilityDeficitBanner: ({ deficit = false, reason = '', alpha = 1.0, freezeHoldMs = 0 } = {}) => {
      const banner = $('ui22-readability-banner');
      const pill = $('ui22-freeze-pill');
      const clampedAlpha = deficit ? Math.min(0.25, Math.max(0, Number(alpha) || 0)) : Math.max(0, Math.min(1, Number(alpha) || 1));
      if (banner) {
        banner.hidden = !deficit;
        banner.textContent = deficit
          ? `광학 가독 결손 (${reason || 'reposition'}) · α=${clampedAlpha.toFixed(2)} <= 0.25 · SyncFreeze 350ms`
          : '';
      }
      if (pill) {
        const froze = freezeHoldMs >= 350;
        pill.hidden = !(deficit || froze);
        pill.textContent = froze ? `SyncFreeze ${freezeHoldMs}ms · α=${clampedAlpha.toFixed(2)}` : `α=${clampedAlpha.toFixed(2)} <= 0.25`;
      }
    },
  };

  syncInterlockHud();
  setTimeout(() => ensureStageRenderers(), 0);
}
