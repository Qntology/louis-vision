// scripts/record_v22_nn_robot_action.mjs
// Companion capture for the v2.2 N:N run: instead of the dashboard, this records the ROBOT.
//
// Every frame comes from the engine's own renderer (sandbox-runtime world_frame), not from the
// browser canvas, at full 1280x720. The run is driven through the page so the same code path that
// the UI uses stays in charge, and each request carries a hard timeout because an abandoned
// test_step handler keeps the runtime mutex and wedges the whole dev server.
//
// Writes artifacts/v22_robot_action/frames/*.webp + action_manifest.json
//   -> consumed by scripts/edit_v22_nn_robot_action_video.py

import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const OUT_DIR = path.join(REPO_ROOT, 'artifacts', 'v22_robot_action');
const FRAME_DIR = path.join(OUT_DIR, 'frames');

const DESKTOP = { width: 1280, height: 720 };
const BASE = (process.env.LV_V22_BASE_URL || 'http://127.0.0.1:8787').replace(/\/+$/, '');
const W = Number(process.env.LV_ROBOT_W || 1280);
const H = Number(process.env.LV_ROBOT_H || 720);
const SEQ_TICKS = Number(process.env.LV_ROBOT_SEQ_TICKS || 10);   // sim ticks between action frames
const SEQ_FRAMES = Number(process.env.LV_ROBOT_SEQ_FRAMES || 120); // action frames to capture
const ORBIT = Number(process.env.LV_ROBOT_ORBIT || 24);
const CLOSEUPS = Number(process.env.LV_ROBOT_CLOSEUPS || 12);
const REQ_TIMEOUT_MS = Number(process.env.LV_ROBOT_TIMEOUT_MS || 45000);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function findChromeBin() {
  const candidates = [
    process.env.LV_CHROMIUM_BIN, process.env.CHROME_BIN,
    'C:\\Users\\lp\\AppData\\Local\\ms-playwright\\chromium-1155\\chrome-win\\chrome.exe',
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  ].filter(Boolean);
  for (const p of candidates) if (fs.existsSync(p)) return p;
  throw new Error('Local Chromium/Chrome/Edge executable not found');
}

async function launchChrome(chromeBin) {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'lv-robot-rec-'));
  const proc = spawn(chromeBin, [
    '--headless=new', '--enable-webgl', '--ignore-gpu-blocklist',
    `--window-size=${DESKTOP.width},${DESKTOP.height}`, '--remote-debugging-port=0',
    '--no-first-run', '--no-default-browser-check', '--disable-background-timer-throttling',
    `--user-data-dir=${userDataDir}`, 'about:blank',
  ], { stdio: ['ignore', 'pipe', 'pipe'] });
  const wsUrl = await new Promise((resolve, reject) => {
    let stderr = '';
    const timer = setTimeout(() => reject(new Error(`Chrome startup timeout:\n${stderr}`)), 20000);
    proc.stderr.on('data', (c) => {
      stderr += c.toString('utf8');
      const m = /DevTools listening on (ws:\/\/[^\s]+)/.exec(stderr);
      if (m) { clearTimeout(timer); resolve(m[1]); }
    });
  });
  return { proc, wsUrl, userDataDir };
}

class CdpClient {
  constructor(ws) {
    this.ws = ws; this.nextId = 1; this.pending = new Map();
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject, timer } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        clearTimeout(timer);
        if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        else resolve(msg.result);
      }
    });
  }
  static async connect(wsUrl) {
    const ws = new WebSocket(wsUrl);
    await new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error('WS timeout')), 10000);
      ws.addEventListener('open', () => { clearTimeout(t); resolve(); }, { once: true });
      ws.addEventListener('error', (e) => { clearTimeout(t); reject(e); }, { once: true });
    });
    return new CdpClient(ws);
  }
  send(method, params = {}, sessionId) {
    const id = this.nextId++;
    const payload = sessionId ? { id, method, params, sessionId } : { id, method, params };
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { this.pending.delete(id); reject(new Error(`CDP timeout ${method}`)); }, 60000);
      this.pending.set(id, { resolve, reject, timer });
      this.ws.send(JSON.stringify(payload));
    });
  }
  async evalExpr(sessionId, expression) {
    const res = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, sessionId);
    if (res.exceptionDetails) {
      throw new Error(res.exceptionDetails.exception?.description || res.exceptionDetails.text || 'Eval error');
    }
    return res.result?.value;
  }
  close() { try { this.ws.close(); } catch { /* ignore */ } }
}

async function main() {
  fs.mkdirSync(FRAME_DIR, { recursive: true });
  const { proc, wsUrl, userDataDir } = await launchChrome(findChromeBin());
  const cdp = await CdpClient.connect(wsUrl);
  const problems = [];
  let frames = [];

  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: DESKTOP.width, height: DESKTOP.height, deviceScaleFactor: 1, mobile: false,
    }, sessionId);
    await cdp.send('Page.navigate', { url: `${BASE}/` }, sessionId);

    for (let i = 0; i < 90; i++) {
      const ok = await cdp.evalExpr(sessionId, 'Boolean(window.__visionStage && window.__visionSandbox)').catch(() => false);
      if (ok) break;
      await sleep(150);
    }
    await cdp.evalExpr(sessionId, `window.__visionStage.switchVisionMode('sim')`).catch(() => {});
    await sleep(300);

    // Every call goes through the page with a hard abort, and health is re-checked after a failure.
    await cdp.evalExpr(sessionId, `
      window.__lvCall = async (cmd, args) => {
        const ctl = new AbortController();
        const t = setTimeout(() => ctl.abort(), ${REQ_TIMEOUT_MS});
        try {
          const r = await fetch('/invoke/' + cmd, {
            method: 'POST', headers: { 'content-type': 'application/json' },
            body: JSON.stringify(args ?? {}), signal: ctl.signal,
          });
          const j = await r.json();
          if (!r.ok) return { __err: (j && (j.error || JSON.stringify(j))) || ('HTTP ' + r.status) };
          return j;
        } catch (e) {
          return { __err: String(e && e.message || e) };
        } finally { clearTimeout(t); }
      };
      window.__lvHealth = async () => {
        const j = await window.__lvCall('nn_status', { worker: 1, scenario: 'S4', since: 0 });
        return j && !j.__err ? { ok: true, rev: j.rev } : { ok: false, err: j && j.__err };
      };
    `);

    const call = async (cmd, args, tag) => {
      const r = await cdp.evalExpr(sessionId, `window.__lvCall(${JSON.stringify(cmd)}, ${JSON.stringify(args || {})})`);
      if (!r || r.__err) {
        problems.push(`${tag || cmd}:${String(r?.__err || 'null').slice(0, 70)}`);
        const h = await cdp.evalExpr(sessionId, `window.__lvHealth()`).catch(() => ({ ok: false }));
        if (!h?.ok) { problems.push('server-wedged'); throw new Error('dev server stopped answering'); }
        return null;
      }
      return r;
    };

    const saveFrame = async (view, name, meta) => {
      const f = await call('world_frame', { view, width: W, height: H, quality: 92 }, `frame:${view}`);
      if (!f?.webp_base64) return null;
      fs.writeFileSync(path.join(FRAME_DIR, `${name}.webp`), Buffer.from(f.webp_base64, 'base64'));
      const u = (f.units || []).find((x) => x.first) || (f.units || [])[0] || {};
      const rec = {
        file: `${name}.webp`, view, tick: f.tick ?? null, bytes: f.bytes,
        x: u.x ?? null, z: u.z ?? null, yaw_deg: u.yaw_deg ?? null,
        moving: !!u.moving, status_ko: u.status_ko ?? '', carried_kg: u.carried_kg ?? null,
        units: (f.units || []).length, dets: (f.detections || []).length,
        overlay: !!f.overlay, overlay_json: f.overlay ?? null, ...meta,
      };
      frames.push(rec);
      return rec;
    };

    // ---- 1. action sequence: one test, sampled every few ticks so the body visibly travels
    const st = await call('test_start', { command: process.env.LV_ROBOT_COMMAND || '나무를 캐서 창고로 옮겨', seed: 20260501 }, 'test_start');
    const runId = st?.id ?? null;
    if (st && !st.active) problems.push(`test-not-active:${String(st?.error ?? '').slice(0, 50)}`);

    let prevTick = null;
    for (let i = 0; i < SEQ_FRAMES; i++) {
      const s = await call('test_step', { ticks: SEQ_TICKS }, `step${i}`);
      if (!s) break;
      const rec = await saveFrame('chase', `act_${String(i).padStart(3, '0')}`, { kind: 'action', step: i });
      if (!rec) break;
      // world_frame carries no ego pose; the step response's snapshot does.
      const pos = s?.snapshot?.agent?.pos;
      if (Array.isArray(pos)) { rec.x = pos[0]; rec.z = pos[2]; rec.y = pos[1]; }
      // Physical ground truth for this instant: the chase overlay carries the balance margin the
      // drawing is derived from; act_status carries walk counters and the current action phase.
      const ov = rec.overlay_json;
      const ps = await call('physics_status', {}, `phys${i}`);
      const as = await call('act_status', {}, `act${i}`);
      Object.assign(rec, {
        moving_phys: ps?.moving ?? null,
        slope_deg: ps?.slope_deg ?? null,
        ground: ps?.ground?.label_ko ?? '',
        contact: ps?.contact ?? null,
        walk_steps: as?.walk?.steps ?? null,
        walk_slips: as?.walk?.slips ?? null,
        fallen: as?.fallen ?? null,
        action_ko: as?.focus?.action_ko ?? '',
        act_phase: as?.focus?.phase ?? null,
        margin: ov?.margin ?? null,
        peak_ratio: ov?.motion?.peak_ratio ?? null,
        worst_joint: ov?.motion?.worst_joint ?? null,
        motion_state: ov?.motion?.state ?? '',
        notes: (ov?.motion?.notes ?? []).slice(0, 3),
      });
      if (prevTick !== null && rec.tick !== null && rec.tick === prevTick) {
        problems.push(`tick-frozen@${i}`);
        break;
      }
      prevTick = rec.tick;
    }
    const actionCount = frames.length;

    // ---- 2. orbit turnaround + view comparison at the current instant
    for (let i = 0; i < ORBIT; i++) {
      const az = Math.round(-180 + (360 * i) / ORBIT);
      await saveFrame(`chase:${az}`, `orbit_${String(i).padStart(2, '0')}`, { kind: 'orbit', az });
    }
    for (const [v, label] of [['agent', 'agent'], ['top', 'top'], ['chase', 'chase'], ['iso', 'iso'],
                              ['fork', 'fork'], ['focus:hand', 'focus-hand'], ['focus:side', 'focus-side'],
                              ['focus:low', 'focus-low']]) {
      await saveFrame(v, `view_${label}`, { kind: 'view', view_label: label });
    }

    // ---- 3. close-ups: iso at max zoom and the hand camera while the arms work
    for (let i = 0; i < CLOSEUPS; i++) {
      await call('test_step', { ticks: SEQ_TICKS }, `closeup-step${i}`);
      await saveFrame('iso:0:4', `close_iso_${String(i).padStart(2, '0')}`, { kind: 'closeup' });
      await saveFrame('focus:hand', `close_hand_${String(i).padStart(2, '0')}`, { kind: 'closeup' });
    }

    // ---- 4. two dashboard shots only, for grounding
    await cdp.evalExpr(sessionId, `(async () => {
      const b = document.getElementById('nn-open-btn'); if (b) b.click();
    })()`).catch(() => {});
    await sleep(600);
    await cdp.evalExpr(sessionId, `window.__lvShot = async (sel) => {
      const n = document.querySelector(sel); if (!n) return null;
      const r = n.getBoundingClientRect();
      return { x: Math.round(r.x), y: Math.round(r.y), width: Math.round(r.width), height: Math.round(r.height) };
    }`);
    const shot = async (name, label, opts = {}) => {
      let clip = null;
      if (opts.selector) {
        clip = await cdp.evalExpr(sessionId, `window.__lvShot(${JSON.stringify(opts.selector)})`);
        if (!clip || clip.width < 4) clip = null;
      }
      const params = { format: 'png' };
      if (clip) params.clip = { ...clip, scale: 1 };
      const { data } = await cdp.send('Page.captureScreenshot', params, sessionId);
      fs.writeFileSync(path.join(FRAME_DIR, `${name}.png`), Buffer.from(data, 'base64'));
      frames.push({ file: `${name}.png`, kind: 'dashboard', label, duration_s: opts.duration ?? 2.0, selector: opts.selector });
    };
    await shot('dash_nn_panel', 'N:N 판 · 사다리 진행', { selector: '#nn-dropup', duration: 3.0 });
    await shot('dash_full', 'Sim 전체 (1280x720)', { duration: 2.4 });

    // The engine records a pose per test revision; world_frame itself carries no ego pose, so the
    // trajectory is joined onto the frames by tick from test_status.
    const ts = await call('test_status', {}, 'test_status');
    if (ts?.id && ts.id !== runId) problems.push(`test-status-id:${ts.id}!=${runId}`);
    const byTick = new Map((ts?.game?.keyframes ?? []).map((k) => [k.tick, k]));
    for (const f of frames) {
      if (f.kind !== 'action') continue;
      const k = byTick.get(f.tick);
      if (!k || !Array.isArray(k.pose)) continue;
      f.x = k.pose[0]; f.z = k.pose[1]; f.yaw_deg = k.pose[2];
      f.program_action = k.action || null;
      f.kf_margin = k.balance?.margin ?? null;
      f.nn_open = (k.nn_open || []).length;
      f.event = k.event ? (k.event.label_ko || k.event.kind) : null;
    }

    const tel = frames.filter((f) => f.kind === 'action');
    // Path length and straight-line displacement from the poses the step responses reported.
    const pts = tel.filter((f) => typeof f.x === 'number' && typeof f.z === 'number')
      .map((f) => [f.x, f.z, f.tick]);
    let pathLen = 0;
    for (let i = 1; i < pts.length; i++) pathLen += Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
    const xs = pts.map((p) => p[0]), zs = pts.map((p) => p[1]);
    // The overlay arrays are only needed while capturing; keep the manifest small.
    for (const f of frames) { delete f.overlay_json; if (typeof f.contact === 'object') f.contact = null; }
    const moved = tel.filter((f) => f.moving_phys || f.moving).length;
    const first = tel[0] || {}, last = tel[tel.length - 1] || {};
    const dist = first.x != null && last.x != null ? Math.hypot(last.x - first.x, last.z - first.z) : null;
    const ticks = tel.map((f) => f.tick).filter((t) => typeof t === 'number');
    const manifest = {
      schema: 'louis-vision-v22-robot-action/v1',
      captured_at: new Date().toISOString(),
      base: BASE, run_id: runId, render: `${W}x${H}`, seq_ticks: SEQ_TICKS,
      frames_total: frames.length, action_frames: actionCount,
      orbit_frames: frames.filter((f) => f.kind === 'orbit').length,
      view_frames: frames.filter((f) => f.kind === 'view').length,
      closeup_frames: frames.filter((f) => f.kind === 'closeup').length,
      motion: {
        frames_moving_flag: moved, of_action_frames: tel.length,
        start: { x: pts.length ? pts[0][0] : null, z: pts.length ? pts[0][1] : null },
        end: { x: pts.length ? pts[pts.length - 1][0] : null, z: pts.length ? pts[pts.length - 1][1] : null },
        displacement_m: dist == null ? null : Math.round(dist * 1000) / 1000,
        path_length_m: Math.round(pathLen * 1000) / 1000,
        poses_recorded: pts.length,
        bounds: xs.length ? { x: [Math.min(...xs), Math.max(...xs)], z: [Math.min(...zs), Math.max(...zs)] } : null,
        trajectory: pts.map((p) => [Math.round(p[0] * 1000) / 1000, Math.round(p[1] * 1000) / 1000, p[2]]),
        pose_source: pts.length ? 'test_status.game.keyframes (engine-recorded, joined on tick)' : 'none',
        events: (ts?.game?.keyframes ?? []).filter((k) => k.event)
          .map((k) => ({ tick: k.tick, label: k.event.label_ko || k.event.kind })),
        program_actions: [...new Set((ts?.game?.keyframes ?? []).map((k) => k.action).filter(Boolean))],
        tick_range: [ticks[0] ?? null, ticks[ticks.length - 1] ?? null],
        sim_seconds: ticks.length ? (ticks[ticks.length - 1] - ticks[0]) / 10 : null,
        max_walk_steps: Math.max(0, ...tel.map((f) => f.walk_steps ?? 0)),
        max_walk_slips: Math.max(0, ...tel.map((f) => f.walk_slips ?? 0)),
        actions_seen: [...new Set(tel.map((f) => f.action_ko).filter(Boolean))],
        min_margin: Math.min(...[9, ...tel.map((f) => (typeof f.margin === 'number' ? f.margin : 9))]),
      },
      problems,
      frames,
    };
    fs.writeFileSync(path.join(OUT_DIR, 'action_manifest.json'), JSON.stringify(manifest, null, 2));
    console.log(JSON.stringify({
      ok: true, frames: frames.length, action: actionCount, moved,
      displacement_m: manifest.motion.displacement_m, problems: problems.length,
      manifestPath: path.join(OUT_DIR, 'action_manifest.json'),
    }));
  } finally {
    cdp.close();
    proc.kill();
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch { /* ignore */ }
  }
}

main().catch((e) => { console.error(String(e && e.message || e)); process.exit(1); });
