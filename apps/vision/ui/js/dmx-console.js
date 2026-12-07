// XR Stage DMX 콘솔 도크 + 9슬롯 팔레트 + Tombstone L1..L6 + Cue Replay Drop-up.
// Zero innerHTML, zero external deps, 4-Way IPC (stage_scenario_switch / stage_dmx_state).
import { call } from './api.js';
import { bus } from './state.js';
import { $ } from './util.js';
import {
  formatSmpte2997Df,
  getShowClockState,
  setReplayMs,
  setShowBpm,
} from './show-clock.js';

export const DMX_PALETTE_9 = Object.freeze([
  { slot: 1, label: 'Key White', hex: '#F5F8FF', rgb: [245, 248, 255], dmx_rgb: [255, 252, 248] },
  { slot: 2, label: 'Warm Amber', hex: '#FFCE6C', rgb: [255, 206, 108], dmx_rgb: [255, 178, 64] },
  { slot: 3, label: 'Daylight Ice', hex: '#D6E8FF', rgb: [214, 232, 255], dmx_rgb: [210, 230, 255] },
  { slot: 4, label: 'Neon Cyan', hex: '#6EF2FF', rgb: [110, 242, 255], dmx_rgb: [0, 225, 255] },
  { slot: 5, label: 'Stage Magenta', hex: '#FF8AEE', rgb: [255, 138, 238], dmx_rgb: [255, 42, 210] },
  { slot: 6, label: 'Acid Lime', hex: '#B2FA78', rgb: [178, 250, 120], dmx_rgb: [130, 255, 48] },
  { slot: 7, label: 'Coral Red', hex: '#FF948E', rgb: [255, 148, 142], dmx_rgb: [255, 58, 48] },
  { slot: 8, label: 'Violet Beam', hex: '#CAA8FF', rgb: [202, 168, 255], dmx_rgb: [158, 92, 255] },
  { slot: 9, label: 'Gold Strobe', hex: '#FFE076', rgb: [255, 224, 118], dmx_rgb: [255, 212, 72] },
]);

function coalesce(fn) {
  let inflight = false;
  let queuedArgs = null;
  async function run(args) {
    inflight = true;
    try {
      await fn(args);
    } finally {
      inflight = false;
      if (queuedArgs !== null) {
        const next = queuedArgs;
        queuedArgs = null;
        run(next);
      }
    }
  }
  return (args) => {
    if (inflight) {
      queuedArgs = args;
      return Promise.resolve();
    }
    return run(args);
  };
}

let stateRev = 0;

function bumpRev() {
  stateRev += 1;
  return stateRev;
}

const dmx = {
  scenario: 'S1',
  label_ko: 'S1 콘서트 오프닝',
  bpm: 120,
  dimmer_16bit: 55705,
  pan_u16: 32768,
  tilt_u16: 32768,
  key_rgb: [255, 206, 108],
  palette_slot: 2,
  freeze: false,
  sneak_s: 0.0,
  clear_stage: 0,
  group_master_mode: 'scaling',
  blackout: false,
  interlock_halt: false,
  laser_armed: false,
  dmx_attr_winners: {
    dimmer: 'L6CueSlice',
    pan_tilt: 'L5PhaserRoboSpot',
    color: 'L4Inspector',
    laser_bam: 'L6CueSlice',
    top: 'L6CueSlice',
  },
};

function rgbToHex(rgb) {
  const [r, g, b] = Array.isArray(rgb) ? rgb : [255, 255, 255];
  return '#' + [r, g, b].map((c) => Math.max(0, Math.min(255, Math.round(c))).toString(16).padStart(2, '0')).join('').toUpperCase();
}

function parseHex(str) {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(str || '').trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function drawMeter() {
  const canvas = $('dmx-meter-canvas');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const W = canvas.width;
  const H = canvas.height;
  ctx.fillStyle = '#0B0E14';
  ctx.fillRect(0, 0, W, H);
  const bars = [
    { val: dmx.dimmer_16bit / 65535, color: '#FFD166', tag: 'D' },
    { val: dmx.pan_u16 / 65535, color: '#7CE8FF', tag: 'P' },
    { val: dmx.tilt_u16 / 65535, color: '#C9B8FF', tag: 'T' },
    { val: dmx.laser_armed ? 1.0 : 0.08, color: dmx.laser_armed ? '#FF9CE3' : '#475569', tag: 'B' },
  ];
  const slotW = W / bars.length;
  bars.forEach((bar, i) => {
    const x = Math.round(i * slotW + 4);
    const bw = Math.max(8, Math.round(slotW - 8));
    const hPx = Math.max(2, Math.round(Math.max(0, Math.min(1, bar.val)) * (H - 8)));
    ctx.fillStyle = '#182032';
    ctx.fillRect(x, 4, bw, H - 8);
    ctx.fillStyle = bar.color;
    ctx.fillRect(x, H - 4 - hPx, bw, hPx);
  });
}

function renderDmxUi() {
  for (const btn of document.querySelectorAll('[data-dmx-scenario]')) {
    btn.setAttribute('aria-pressed', String(btn.dataset.dmxScenario === dmx.scenario));
  }
  for (const sw of document.querySelectorAll('[data-palette-slot]')) {
    const slotNum = Number(sw.dataset.paletteSlot);
    sw.setAttribute('aria-pressed', String(slotNum === dmx.palette_slot));
  }
  const freezeBtn = $('dmx-freeze-btn');
  if (freezeBtn) {
    freezeBtn.setAttribute('aria-pressed', String(dmx.freeze));
    freezeBtn.classList.toggle('active', dmx.freeze);
  }
  const sneakBtn = $('dmx-sneak-btn');
  if (sneakBtn) {
    const on = dmx.sneak_s > 0;
    sneakBtn.setAttribute('aria-pressed', String(on));
    sneakBtn.textContent = on ? `Sneak ${dmx.sneak_s.toFixed(1)}s` : 'Sneak 3s';
  }
  const clearBtn = $('dmx-clear-btn');
  if (clearBtn) clearBtn.textContent = `Clear (${dmx.clear_stage}/3)`;
  const boBtn = $('dmx-blackout-btn');
  if (boBtn) boBtn.setAttribute('aria-pressed', String(dmx.blackout));
  const haltBtn = $('dmx-halt-btn');
  if (haltBtn) haltBtn.setAttribute('aria-pressed', String(dmx.interlock_halt));

  const gm = $('dmx-gm-mode');
  if (gm) gm.value = dmx.group_master_mode;

  const ptEl = $('dmx-pt-readout');
  if (ptEl) ptEl.textContent = `Pan ${String(dmx.pan_u16).padStart(5, '0')} · Tilt ${String(dmx.tilt_u16).padStart(5, '0')}`;
  const dimEl = $('dmx-dimmer-readout');
  if (dimEl) dimEl.textContent = `${dmx.scenario} · ${Math.round(dmx.bpm)} BPM · Dim ${dmx.dimmer_16bit}/65535`;
  const hexEl = $('dmx-hex-input');
  if (hexEl && document.activeElement !== hexEl) hexEl.value = rgbToHex(dmx.key_rgb);
  const rgbEl = $('dmx-rgb-readout');
  if (rgbEl) rgbEl.textContent = `RGB ${dmx.key_rgb.join(', ')}`;

  const dot = $('dmx-xy-dot');
  if (dot) {
    dot.style.left = `${(dmx.pan_u16 / 65535) * 100}%`;
    dot.style.top = `${(1 - dmx.tilt_u16 / 65535) * 100}%`;
  }

  const w = dmx.dmx_attr_winners;
  if ($('dmx-tombstone-dim')) $('dmx-tombstone-dim').textContent = `Dim: ${w.dimmer}`;
  if ($('dmx-tombstone-pt')) $('dmx-tombstone-pt').textContent = `P/T: ${w.pan_tilt}`;
  if ($('dmx-tombstone-col')) $('dmx-tombstone-col').textContent = `Col: ${w.color}`;
  if ($('dmx-tombstone-bam')) $('dmx-tombstone-bam').textContent = `BAM: ${w.laser_bam}`;
  if ($('dmx-universe-badge')) $('dmx-universe-badge').textContent = 'U1..U63 / U64 Pyro 격리';

  drawMeter();
}

function applyRpcResult(res, { preserveCustomRgb = false, reqRev = stateRev } = {}) {
  if (!res || typeof res !== 'object') return;
  const isLatest = reqRev === stateRev;
  if (isLatest) {
    if (res.scenario) dmx.scenario = res.scenario;
    if (res.label_ko) dmx.label_ko = res.label_ko;
    if (Number.isFinite(res.bpm)) {
      dmx.bpm = res.bpm;
      setShowBpm(res.bpm);
    }
    if (Number.isFinite(res.dimmer_16bit)) dmx.dimmer_16bit = res.dimmer_16bit;
    if (!preserveCustomRgb && Array.isArray(res.key_rgb) && res.key_rgb.length === 3) {
      dmx.key_rgb = res.key_rgb.slice(0, 3);
    }
    if (Number.isFinite(res.palette_slot)) dmx.palette_slot = res.palette_slot;
    if (typeof res.freeze === 'boolean') dmx.freeze = res.freeze;
    if (Number.isFinite(res.sneak_s)) dmx.sneak_s = res.sneak_s;
    if (Number.isFinite(res.clear_stage)) dmx.clear_stage = res.clear_stage;
    if (res.group_master_mode) dmx.group_master_mode = res.group_master_mode;
    if (typeof res.blackout === 'boolean') dmx.blackout = res.blackout;
    if (typeof res.interlock_halt === 'boolean') dmx.interlock_halt = res.interlock_halt;
  }
  if (typeof res.laser_armed === 'boolean') dmx.laser_armed = res.laser_armed;
  if (res.dmx_attr_winners) dmx.dmx_attr_winners = { ...dmx.dmx_attr_winners, ...res.dmx_attr_winners };
  renderDmxUi();
}

async function callDmxRpc(cmd, opts = {}) {
  const reqRev = stateRev;
  const payload = {
    scenario: dmx.scenario,
    freeze: dmx.freeze,
    blackout: dmx.blackout,
    interlock_halt: dmx.interlock_halt,
    clear_stage: dmx.clear_stage,
    sneak_s: dmx.sneak_s,
    group_master_mode: dmx.group_master_mode,
    palette_slot: dmx.palette_slot,
    pan_u16: dmx.pan_u16,
    tilt_u16: dmx.tilt_u16,
  };
  const res = await call(cmd, payload, { quiet: true });
  applyRpcResult(res, { ...opts, reqRev });
  return res;
}

const coalescedSyncState = coalesce((opts) => callDmxRpc('stage_dmx_state', opts));

function syncReplayDropup(clk = getShowClockState()) {
  if ($('cue-replay-live-tc')) $('cue-replay-live-tc').textContent = clk.smpte_live || formatSmpte2997Df(clk.live_t_ms);
  if ($('cue-replay-tc')) $('cue-replay-tc').textContent = clk.smpte_replay || formatSmpte2997Df(clk.replay_t_ms);
  if ($('cue-replay-state-badge')) $('cue-replay-state-badge').textContent = `${clk.state} · gen ${clk.generation}`;
  const scrub = $('cue-replay-scrubber');
  if (scrub && document.activeElement !== scrub) {
    scrub.value = String(Math.min(Number(scrub.max) || 60000, clk.replay_t_ms));
  }
}

export async function switchScenario(scenarioId) {
  bumpRev();
  dmx.scenario = String(scenarioId || 'S1').toUpperCase();
  dmx.clear_stage = 0;
  const palMatch = { S1: 2, S2: 4, S3: 3, S4: 5, S5: 8, S6: 9 }[dmx.scenario];
  if (palMatch) dmx.palette_slot = palMatch;
  const res = await callDmxRpc('stage_scenario_switch');
  return res;
}

export async function toggleFreeze() {
  bumpRev();
  dmx.freeze = !dmx.freeze;
  renderDmxUi();
  await coalescedSyncState();
  return dmx.freeze;
}

export async function triggerSneak(sec = 3.0) {
  bumpRev();
  dmx.sneak_s = dmx.sneak_s > 0 ? 0.0 : sec;
  renderDmxUi();
  await coalescedSyncState();
  return dmx.sneak_s;
}

export async function cycleClear() {
  bumpRev();
  dmx.clear_stage = (dmx.clear_stage + 1) % 4;
  // v2.1 fix: ClearAll (clear_stage === 3) releases L4 overrides smoothly back to L6 Cue Slice
  // instead of dropping stage dimmer to 0 (Blackout is reserved exclusively for Shift+Space Blackout).
  if (dmx.clear_stage === 3) {
    dmx.dmx_attr_winners.color = 'L6CueSlice';
    dmx.dmx_attr_winners.dimmer = dmx.blackout ? 'L2Blackout' : 'L6CueSlice';
  }
  renderDmxUi();
  await coalescedSyncState();
  return dmx.clear_stage;
}

export async function selectPaletteSlot(slot) {
  bumpRev();
  const entry = DMX_PALETTE_9.find((p) => p.slot === Number(slot)) || DMX_PALETTE_9[0];
  dmx.palette_slot = entry.slot;
  dmx.key_rgb = entry.rgb.slice();
  renderDmxUi();
  await coalescedSyncState({ preserveCustomRgb: true });
  return entry;
}

export async function setGroupMasterMode(mode) {
  bumpRev();
  dmx.group_master_mode = String(mode || 'scaling');
  renderDmxUi();
  await coalescedSyncState();
  return dmx.group_master_mode;
}

function wireXyPad(pad) {
  if (!pad) return;
  let dragging = false;
  const updateFromPointer = (ev) => {
    const r = pad.getBoundingClientRect();
    if (!r.width || !r.height) return;
    const nx = Math.max(0, Math.min(1, (ev.clientX - r.left) / r.width));
    const ny = Math.max(0, Math.min(1, 1 - (ev.clientY - r.top) / r.height));
    bumpRev();
    dmx.pan_u16 = Math.round(nx * 65535);
    dmx.tilt_u16 = Math.round(ny * 65535);
    renderDmxUi();
    coalescedSyncState();
  };
  pad.addEventListener('pointerdown', (ev) => {
    dragging = true;
    try { pad.setPointerCapture(ev.pointerId); } catch { /* ignore */ }
    updateFromPointer(ev);
  });
  pad.addEventListener('pointermove', (ev) => {
    if (dragging) updateFromPointer(ev);
  });
  const stop = (ev) => {
    if (!dragging) return;
    dragging = false;
    try { pad.releasePointerCapture(ev.pointerId); } catch { /* ignore */ }
  };
  pad.addEventListener('pointerup', stop);
  pad.addEventListener('pointercancel', stop);
}

export function initDmxConsole() {
  for (const btn of document.querySelectorAll('[data-dmx-scenario]')) {
    btn.addEventListener('click', () => { switchScenario(btn.dataset.dmxScenario).catch(() => {}); });
  }
  $('dmx-freeze-btn')?.addEventListener('click', () => { toggleFreeze().catch(() => {}); });
  $('dmx-sneak-btn')?.addEventListener('click', () => { triggerSneak(3.0).catch(() => {}); });
  $('dmx-clear-btn')?.addEventListener('click', () => { cycleClear().catch(() => {}); });
  $('dmx-blackout-btn')?.addEventListener('click', () => {
    bumpRev();
    dmx.blackout = true;
    window.__visionStage?.triggerEmergencyBlackout?.();
    renderDmxUi();
    coalescedSyncState();
  });
  $('dmx-halt-btn')?.addEventListener('click', () => {
    bumpRev();
    dmx.interlock_halt = !dmx.interlock_halt;
    window.__visionStage?.setInterlockViolation?.('metricZone', !dmx.interlock_halt);
    renderDmxUi();
    coalescedSyncState();
  });
  $('dmx-gm-mode')?.addEventListener('change', (e) => {
    setGroupMasterMode(e.target.value).catch(() => {});
  });
  for (const sw of document.querySelectorAll('[data-palette-slot]')) {
    const slotNum = Number(sw.dataset.paletteSlot);
    const entry = DMX_PALETTE_9.find((p) => p.slot === slotNum);
    if (entry) sw.style.setProperty('--swatch-hex', entry.hex);
    sw.addEventListener('click', () => { selectPaletteSlot(slotNum).catch(() => {}); });
  }
  $('dmx-hex-input')?.addEventListener('change', (e) => {
    const parsed = parseHex(e.target.value);
    if (!parsed) return;
    bumpRev();
    dmx.key_rgb = parsed;
    renderDmxUi();
    coalescedSyncState({ preserveCustomRgb: true });
  });

  wireXyPad($('dmx-xy-pad'));

  $('cue-replay-scrubber')?.addEventListener('input', (e) => {
    setReplayMs(Number(e.target.value) || 0);
  });
  $('cue-replay-close')?.addEventListener('click', () => {
    if ($('cue-replay-dropup')) $('cue-replay-dropup').hidden = true;
  });

  bus.on('show-clock', (clk) => {
    syncReplayDropup(clk);
    if (clk.state === 'LIVE_RUN' && dmx.blackout) {
      dmx.blackout = false;
      renderDmxUi();
    }
  });
  bus.on('vision-mode', ({ mode }) => {
    if (mode === 'stage') renderDmxUi();
  });

  renderDmxUi();
  syncReplayDropup();

  window.__dmxConsole = {
    getState: () => ({ ...dmx, dmx_attr_winners: { ...dmx.dmx_attr_winners }, key_rgb: [...dmx.key_rgb] }),
    switchScenario,
    toggleFreeze,
    triggerSneak,
    cycleClear,
    selectPaletteSlot,
    setGroupMasterMode,
    drawMeter,
  };
}
