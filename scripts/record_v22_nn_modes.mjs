// scripts/record_v22_nn_modes.mjs
// Captures the v2.2 N:N scenario run in BOTH vision surfaces of louis-vision:
//   Sim surface  : #nn-dropup N:N panel (scenario ladder, phase detail, 7x7 map, holds, RealSpec C1..C8 summary)
//   XR surface   : #stage-xr-canvas 5-dancer cypher beat sequence, 4-camera turnaround, orbit sweep,
//                  7-channel diagnostic export modes, interlock/blackout HUD, mobile stage
// Zero npm dependencies; binds local HTTP strictly to 127.0.0.1:0.
//
// Writes artifacts/v22_verify_capture/ui/*.png + ui_manifest.json for edit_v22_nn_modes_video.py

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import os from 'node:os';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const APPS_DIR = path.join(REPO_ROOT, 'apps');
const OUT_DIR = path.join(REPO_ROOT, 'artifacts', 'v22_verify_capture', 'ui');

const DESKTOP = { width: 1280, height: 720 };
const MOBILE = { width: 390, height: 844 };

// Shot inventory knobs. Defaults are the widest run (every scenario card, every ladder rung,
// every view mode, every XR beat/camera/export channel).
//   LV_V22_BASE_URL   -> real sandbox-runtime dev server (e.g. http://127.0.0.1:8787); unset = static+mock
//   LV_V22_VIEWS      -> comma list of #view-select values
const BASE_URL = (process.env.LV_V22_BASE_URL || '').replace(/\/+$/, '');
const VIEW_LIST = (process.env.LV_V22_VIEWS ||
  'agent,top,chase,iso,fork,focus:hand,focus:side,focus:low').split(',').map((s) => s.trim()).filter(Boolean);
const XR_BEATS = Number(process.env.LV_V22_XR_BEATS || 16);
const XR_ORBIT = Number(process.env.LV_V22_XR_ORBIT || 24);
const XR_EXPORTS = Number(process.env.LV_V22_XR_EXPORTS || 7);

const VIEW_KO = {
  agent: '1인칭', top: '탑뷰', chase: '3인칭', iso: '아이소메트릭', fork: '포크 카메라',
  eye_depth: '눈 깊이', 'focus:hand': '포커스·손', 'focus:side': '포커스·옆', 'focus:low': '포커스·낮게',
};

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.webp': 'image/webp',
  '.bin': 'application/octet-stream',
  '.gz': 'application/octet-stream',
  '.wasm': 'application/wasm',
};

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function findChromeBin() {
  const candidates = [
    process.env.LV_CHROMIUM_BIN,
    process.env.CHROME_BIN,
    'C:\\Users\\lp\\AppData\\Local\\ms-playwright\\chromium-1155\\chrome-win\\chrome.exe',
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  ].filter(Boolean);
  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error('Local Chromium/Chrome/Edge executable not found');
}

function startStaticServer() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const cleanUrl = (req.url || '/').split('?')[0];
      let rel = decodeURIComponent(cleanUrl).replace(/^\/+/, '');
      if (!rel) rel = 'vision/ui/index.html';
      const full = path.resolve(APPS_DIR, rel);
      if (!full.startsWith(APPS_DIR) || !fs.existsSync(full) || fs.statSync(full).isDirectory()) {
        res.statusCode = 404;
        res.end('Not Found');
        return;
      }
      res.setHeader('Content-Type', MIME[path.extname(full)] || 'application/octet-stream');
      fs.createReadStream(full).pipe(res);
    });
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      resolve({ server, baseUrl: `http://127.0.0.1:${port}` });
    });
  });
}

async function launchChrome(chromeBin) {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'lv-v22-nn-rec-'));
  const proc = spawn(
    chromeBin,
    [
      '--headless=new',
      '--enable-webgl',
      '--ignore-gpu-blocklist',
      `--window-size=${DESKTOP.width},${DESKTOP.height}`,
      '--remote-debugging-port=0',
      '--no-first-run',
      '--no-default-browser-check',
      '--disable-background-timer-throttling',
      `--user-data-dir=${userDataDir}`,
      'about:blank',
    ],
    { stdio: ['ignore', 'pipe', 'pipe'] },
  );
  const wsUrl = await new Promise((resolve, reject) => {
    let stderr = '';
    const timer = setTimeout(() => reject(new Error(`Chrome startup timeout:\n${stderr}`)), 20000);
    proc.stderr.on('data', (chunk) => {
      stderr += chunk.toString('utf8');
      const m = /DevTools listening on (ws:\/\/[^\s]+)/.exec(stderr);
      if (m) {
        clearTimeout(timer);
        resolve(m[1]);
      }
    });
  });
  return { proc, wsUrl, userDataDir };
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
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
      ws.addEventListener('error', (err) => { clearTimeout(t); reject(err); }, { once: true });
    });
    return new CdpClient(ws);
  }
  send(method, params = {}, sessionId) {
    const id = this.nextId++;
    const payload = sessionId ? { id, method, params, sessionId } : { id, method, params };
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`CDP timeout ${method}`));
      }, 20000);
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
  async capturePng(sessionId, filePath, clip = null) {
    const params = { format: 'png' };
    if (clip) params.clip = { ...clip, scale: 1 };
    const { data } = await this.send('Page.captureScreenshot', params, sessionId);
    fs.writeFileSync(filePath, Buffer.from(data, 'base64'));
  }
  close() {
    try { this.ws.close(); } catch { /* ignore */ }
  }
}

async function main() {
  fs.mkdirSync(OUT_DIR, { recursive: true });
  const chromeBin = findChromeBin();
  const { server, baseUrl } = BASE_URL ? { server: null, baseUrl: BASE_URL } : await startStaticServer();
  const { proc, wsUrl, userDataDir } = await launchChrome(chromeBin);
  const cdp = await CdpClient.connect(wsUrl);

  const httpErrors = [];
  const runtimeExceptions = [];
  const chapters = [];

  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Log.enable', {}).catch(() => {});
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: DESKTOP.width, height: DESKTOP.height, deviceScaleFactor: 1, mobile: false,
    }, sessionId);

    await cdp.send('Page.navigate', { url: `${baseUrl}${BASE_URL ? '/' : '/vision/ui/index.html'}` }, sessionId);

    for (let i = 0; i < 90; i++) {
      try {
        const ok = await cdp.evalExpr(sessionId, 'Boolean(window.__visionStage && window.__visionSandbox)');
        if (ok) break;
      } catch { /* context transition during boot */ }
      await sleep(120);
    }
    // Mock world must exist before the sim loop can run (state.snapshot gate).
    for (let i = 0; i < 60; i++) {
      const ready = await cdp.evalExpr(sessionId, `(() => {
        const empty = document.getElementById('world-empty');
        const seed = document.getElementById('sb-seed');
        return !!empty && empty.hidden && !!seed && seed.textContent !== '-';
      })()`).catch(() => false);
      if (ready) break;
      await sleep(150);
    }
    await sleep(400);
    await cdp.evalExpr(sessionId, 'window.__visionStage?.waitForSculptMeshes?.()').catch(() => {});

    // Element-relative capture helper (installed once in the page).
    await cdp.evalExpr(sessionId, `
      window.__lvShotRect = (sel) => {
        const n = document.querySelector(sel);
        if (!n) return null;
        const r = n.getBoundingClientRect();
        return { x: Math.round(r.x), y: Math.round(r.y), width: Math.round(r.width), height: Math.round(r.height) };
      };
    `);

    const shot = async (chapterId, id, label, opts = {}) => {
      const file = `${id}.png`;
      let clip = null;
      if (opts.selector) {
        clip = await cdp.evalExpr(sessionId, `window.__lvShotRect(${JSON.stringify(opts.selector)})`);
        if (!clip || clip.width < 4 || clip.height < 4) {
          clip = null;
          httpErrors.push(`clip-missing:${opts.selector}`);
        }
      }
      await cdp.capturePng(sessionId, path.join(OUT_DIR, file), clip);
      const entry = { id, file, label, duration_s: opts.duration ?? 1.4 };
      if (opts.selector) entry.selector = opts.selector;
      if (opts.scenario_id) entry.scenario_id = opts.scenario_id;
      const ch = chapters.find((c) => c.id === chapterId);
      ch.shots.push(entry);
      return entry;
    };

    // Poll an in-page predicate until it is truthy (returns the truthy value) or time out.
    const wait = async (expr, timeoutMs = 4000, stepMs = 120) => {
      const until = Date.now() + timeoutMs;
      for (;;) {
        const v = await cdp.evalExpr(sessionId, expr).catch(() => false);
        if (v) return v;
        if (Date.now() > until) return null;
        await sleep(stepMs);
      }
    };

    const setView = async (view) => {
      const applied = await cdp.evalExpr(sessionId, `(() => {
        const s = document.getElementById('view-select');
        s.value = ${JSON.stringify(view)};
        s.dispatchEvent(new Event('change', { bubbles: true }));
        return s.value;
      })()`);
      // A value the <select> does not offer is silently rejected and the previous view stays on
      // screen, which would mislabel every shot of that pass.
      if (applied !== view) httpErrors.push(`view-rejected:${view}`);
      await sleep(220);
    };

    // =====================================================================
    // CHAPTER 1 — SIM surface: N:N scenario panel run (ladder / detail / map / holds)
    // =====================================================================
    await cdp.evalExpr(sessionId, `window.__visionStage.switchVisionMode('sim')`);
    await sleep(260);
    chapters.push({
      id: 'ch01_sim_nn', app: 'vision-sim', mode: 'sim',
      title: 'Sim · N:N 시나리오 런 (RealSpec C1..C8 + 8형태 카탈로그)',
      shots: [],
    });

    // Drive the live sim loop so world ticks advance rt_revs and the progress band renders.
    await cdp.evalExpr(sessionId, `(() => {
      document.getElementById('crew-add-humanoid')?.click();
      document.getElementById('crew-add-forklift')?.click();
      const m = document.getElementById('crew-mode');
      if (m) { m.value = 'team'; m.dispatchEvent(new Event('change', { bubbles: true })); }
      const ci = document.getElementById('command-input');
      if (ci) ci.value = 'N:N 시나리오 진단 런: 짐 들고 제동 사다리 전 위상';
      document.getElementById('command-bar')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    })()`);
    for (let i = 0; i < 60; i++) {
      const ready = await cdp.evalExpr(sessionId, `(() => {
        const p = window.__visionSandbox?.state?.progress;
        return !!document.getElementById('nn-open-btn') && !!(p && Object.keys(p).length);
      })()`).catch(() => false);
      if (ready) break;
      await sleep(180);
    }
    // Belt-and-braces: open the N:N panel through the module API if the band never materialised.
    await cdp.evalExpr(sessionId, `(async () => {
      if (!document.getElementById('nn-open-btn')) {
        const ov = await import(new URL('js/overlays.js', location.href).href);
        ov.openPanel('nn-dropup');
      } else {
        document.getElementById('nn-open-btn').click();
      }
    })()`);
    for (let i = 0; i < 40; i++) {
      const n = await cdp.evalExpr(sessionId, `document.querySelectorAll('#nn-dropup-body .nn-scn-card').length`);
      if (n > 0) break;
      await sleep(150);
    }
    await sleep(400);
    // Drive the live runtime so the N:N ladder holds real observations. `detail` is only built for
    // (scenario, phase) pairs the worker actually scored (progress.rs:643), so without this the
    // detail column stays empty. Exactly one test: a second test_start RESETS the partition
    // (measured rev 392 -> 33, scored 16/27 -> 5/27) instead of accumulating onto it.
    const DRIVE_COMMAND = process.env.LV_V22_DRIVE_COMMAND || '나무를 캐서 창고로 옮겨';
    const DRIVE_STEPS = Number(process.env.LV_V22_DRIVE_STEPS || 25);
    if (BASE_URL && process.env.LV_V22_DRIVE !== '0') {
      await cdp.evalExpr(sessionId, `(async () => {
        const { invoke } = await import(new URL('js/api.js', location.href).href);
        window.__lvInvoke = invoke;
        window.__lvStep = () => invoke('test_step', { ticks: 600 });
      })()`).catch(() => {});
      await cdp.evalExpr(sessionId, `window.__lvInvoke && window.__lvInvoke('test_start', {
        command: ${JSON.stringify(DRIVE_COMMAND)}, seed: 20260501 })`)
        .then((r) => { if (!r?.active) httpErrors.push(`drive-refused:${String(r?.error ?? '').slice(0, 60)}`); })
        .catch((e) => httpErrors.push(`drive-error:${String(e.message).slice(0, 60)}`));
      for (let i = 0; i < DRIVE_STEPS; i++) {
        await cdp.evalExpr(sessionId, `window.__lvStep && window.__lvStep()`).catch(() => {});
      }
      await sleep(500);
    }

    await shot('ch01_sim_nn', 'sim_01_nn_scenarios', 'Sim mode · N:N 판: 시나리오 5상태 사다리 + RealSpec C1..C8 요약', { selector: '#nn-dropup' });
    const realspecText = await cdp.evalExpr(sessionId, `document.getElementById('nn-realspec-summary')?.textContent ?? ''`);
    const nnMetaText = await cdp.evalExpr(sessionId, `document.getElementById('nn-meta')?.textContent ?? ''`);

    // =====================================================================
    // Full walk: every #view-select mode × every scenario card × every ladder rung.
    // The panel re-renders on every nn_status round-trip, so all nodes are re-queried by index.
    // =====================================================================
    const slug = (s) => s.replace(/[^a-z0-9]+/gi, '-');
    const openNn = async () => {
      await cdp.evalExpr(sessionId, `(async () => {
        const b = document.getElementById('nn-open-btn');
        if (b) { b.click(); return; }
        const ov = await import(new URL('js/overlays.js', location.href).href);
        ov.openPanel('nn-dropup');
      })()`);
      await wait(`!!document.querySelector('#nn-dropup-body .nn-scn-card')`);
    };
    const detailReady = (key) => `(() => {
      const col = document.querySelectorAll('#nn-dropup-body .nn-grid > .nn-col')[1];
      return (col?.querySelector('.ct-sec')?.textContent ?? '').startsWith(${JSON.stringify(key)});
    })()`;

    const walkStat = { views: [], scenarios: [], cards: 0, rungs: 0, unrecorded: 0 };
    for (const [vi, view] of VIEW_LIST.entries()) {
      const tag = VIEW_KO[view] || view;
      const vs = slug(view);
      await setView(view);
      // 1) world canvas with the panel closed, so the camera mode itself is visible
      await cdp.evalExpr(sessionId, `document.querySelector('.ov-close[data-close="nn-dropup"]')?.click()`);
      await sleep(260);
      await shot('ch01_sim_nn', `sim_v${vi}_${vs}_world`, `[${tag}] Sim 월드 렌더 · view=${view}`, { duration: 1.4 });
      walkStat.views.push(view);

      // 2) N:N panel under this view, then every card and every rung of its ladder
      await openNn();
      await shot('ch01_sim_nn', `sim_v${vi}_${vs}_panel`, `[${tag}] N:N 판 · 시나리오 사다리 + RealSpec C1..C8`, { selector: '#nn-dropup', duration: 1.4 });
      const cardCount = await cdp.evalExpr(sessionId, `document.querySelectorAll('#nn-dropup-body .nn-scn-card').length`) || 0;
      walkStat.cards = Math.max(walkStat.cards, cardCount);
      for (let ci = 0; ci < cardCount; ci++) {
        await cdp.evalExpr(sessionId, `document.querySelectorAll('#nn-dropup-body .nn-scn-card')[${ci}]?.click()`);
        await wait(`document.querySelectorAll('#nn-dropup-body .nn-scn-card').length > 0`);
        const sid = await cdp.evalExpr(sessionId, `(() => {
          const n = document.querySelectorAll('#nn-dropup-body .nn-scn-card')[${ci}]?.querySelector('.nn-scn-head strong');
          return (n?.textContent ?? '').trim().split(' ')[0];
        })()`) || `card${ci}`;
        await shot('ch01_sim_nn', `sim_v${vi}_${vs}_${slug(sid)}_card`, `[${tag}] ${sid} 카드 · 시나리오 상태 전환`, { selector: '#nn-dropup', duration: 0.85, scenario_id: sid });
        if (vi === 0) walkStat.scenarios.push(sid);
        const rungs = await cdp.evalExpr(sessionId, `(() => {
          const c = document.querySelectorAll('#nn-dropup-body .nn-scn-card')[${ci}];
          return [...(c?.querySelectorAll('.nn-rung') ?? [])].map((n) => (n.getAttribute('title') ?? '').split(':')[0].trim());
        })()`) || [];
        for (let ri = 0; ri < rungs.length; ri++) {
          const ph = rungs[ri] || `r${ri}`;
          await cdp.evalExpr(sessionId, `document.querySelectorAll('#nn-dropup-body .nn-scn-card')[${ci}]?.querySelectorAll('.nn-rung')[${ri}]?.click()`);
          const ok = await wait(detailReady(`${sid} / ${ph}`), 1600, 100);
          // An unobserved phase renders the same empty column under every camera, so it is shown once.
          if (!ok && vi > 0) { walkStat.unrecorded += 1; continue; }
          if (!ok) httpErrors.push(`unrecorded:${sid}/${ph}`);
          await shot('ch01_sim_nn', `sim_v${vi}_${vs}_${slug(sid)}_r${ri}_${slug(ph)}`,
            `[${tag}] ${sid} · 위상 ${ph} — ${ok ? '7부위 막대 + 게이트 판정 + 감점 분해' : '미관측 (이 형태가 아직 채점하지 않음)'}`,
            { selector: '#nn-dropup', duration: 1.4, scenario_id: sid });
          walkStat.rungs += 1;
          if (!ok) walkStat.unrecorded += 1;
        }
      }
      // 3) the two other tabs under this view
      await cdp.evalExpr(sessionId, `document.querySelector('#nn-tabs [data-tab="matrix"]').click()`);
      await sleep(300);
      await shot('ch01_sim_nn', `sim_v${vi}_${vs}_matrix`, `[${tag}] 7×7 원인→부위 최악 |z| 균형 지도`, { selector: '#nn-dropup', duration: 1.4 });
      await cdp.evalExpr(sessionId, `document.querySelector('#nn-tabs [data-tab="holds"]').click()`);
      await sleep(300);
      await shot('ch01_sim_nn', `sim_v${vi}_${vs}_holds`, `[${tag}] 보류·기권 통합 대장`, { selector: '#nn-dropup', duration: 1.4 });
      await cdp.evalExpr(sessionId, `document.querySelector('#nn-tabs [data-tab="scenarios"]').click()`);
      await sleep(220);
    }

    // RealSpec summary strip close-up (view-independent)
    await shot('ch01_sim_nn', 'sim_06_realspec_strip', 'RealSpec 동적 N:N 요약 띠 · I² < 0.50 · truth_reads 0', { selector: '#nn-realspec-summary', duration: 1.8 });

    // Full Sim desktop context shot (world + progress band + N:N)
    await shot('ch01_sim_nn', 'sim_07_full_desktop', 'Sim 샌드박스 전체 (1280×720) · N:N 판 상시 노출');

    // =====================================================================
    // CHAPTER 2 — XR surface: 5 dancers × 4 cameras N:N stage run
    // =====================================================================
    await cdp.evalExpr(sessionId, `document.querySelector('.ov-close[data-close="nn-dropup"]').click()`);
    await sleep(180);
    await cdp.evalExpr(sessionId, `window.__visionStage.switchVisionMode('stage')`);
    await sleep(420);
    chapters.push({
      id: 'ch02_xr_nn', app: 'vision-xr', mode: 'stage',
      title: 'XR · 5댄서 × 4카메라 N:N 스테이지 런 (StagePinnedLock ≤16.6ms)',
      shots: [],
    });

    await shot('ch02_xr_nn', 'xr_01_stage_entry', 'XR Stage Live 진입 · stage-dark 테마 + 5인 군무 + 인터록 HUD');

    // Beat-locked cypher sequence (N dancers over N beats)
    const BEATS = XR_BEATS;
    for (let b = 0; b < BEATS; b++) {
      const phase = (Math.PI * 2 * b) / BEATS;
      await cdp.evalExpr(sessionId, `window.__visionStage.renderHaringDancerFrame(${phase.toFixed(4)})`);
      await sleep(90);
      await shot('ch02_xr_nn', `xr_beat_${String(b).padStart(2, '0')}`,
        `군무 비트 ${b + 1}/${BEATS} (phase ${phase.toFixed(2)} rad)`, { duration: 0.42, selector: '#stage-xr-canvas' });
    }

    // 4-camera turnaround (the second N of the N:N matrix)
    const cams = [
      ['front', '0° 정면'], ['45', '45° 사선'], ['90', '90° 측면'], ['top', 'Top 오버헤드'],
    ];
    for (const [preset, label] of cams) {
      await cdp.evalExpr(sessionId, `document.querySelector('[data-haring-cam="${preset}"]').click()`);
      await sleep(150);
      await shot('ch02_xr_nn', `xr_cam_${preset}`, `4면 턴어라운드 · ${label}`, { duration: 1.0, selector: '#stage-xr-canvas' });
    }

    // Continuous orbit sweep across the cypher
    for (let s = 0; s < XR_ORBIT; s++) {
      const az = -180 + s * (360 / XR_ORBIT);
      await cdp.evalExpr(sessionId, `window.__visionStage.setCameraOrbit(${az.toFixed(1)}, ${(10 + s * (40 / XR_ORBIT)).toFixed(1)}, null)`);
      await sleep(110);
      await shot('ch02_xr_nn', `xr_orbit_${String(s).padStart(2, '0')}`,
        `오빗 스윕 ${az.toFixed(0)}° / 승角 ${(10 + s * (40 / XR_ORBIT)).toFixed(0)}°`, { duration: 0.5, selector: '#stage-xr-canvas' });
    }

    // 7-channel diagnostic export modes
    const EXPORTS = [
      ['albedo_unlit', 'Albedo Unlit 무음영 감사'],
      ['depth_jfa_rgbad', 'Depth JFA RGBAD'],
      ['zkey_3layer', 'Z-Key 3계층 분할'],
      ['alpha_biref', 'Alpha 매트 (BiRef)'],
      ['matte', 'Matte 마스크'],
      ['greenscreen', 'Greenscreen'],
      ['rgb_ipcb', 'RGB × IPCB 합성 (기본)'],
    ].slice(0, XR_EXPORTS);
    for (const [mode, label] of EXPORTS) {
      await cdp.evalExpr(sessionId, `
        (() => {
          const sel = document.getElementById('theater-export-mode');
          sel.value = ${JSON.stringify(mode)};
          sel.dispatchEvent(new Event('change', { bubbles: true }));
        })()
      `);
      await sleep(200);
      await shot('ch02_xr_nn', `xr_export_${mode}`, `삼원화 진단 출력 · ${label}`, { duration: 1.0, selector: '#stage-xr-canvas' });
    }
    await cdp.evalExpr(sessionId, `
      (() => {
        const sel = document.getElementById('theater-export-mode');
        sel.value = 'rgb_ipcb';
        sel.dispatchEvent(new Event('change', { bubbles: true }));
      })()
    `);
    await sleep(160);

    // R2V slot-0 4-view minimap + interlock HUD detail
    await shot('ch02_xr_nn', 'xr_02_r2v_slot0', 'R2V Slot 0 4면 턴어라운드 미리보기', { selector: '#r2v-slot0-canvas', duration: 1.2 });

    // Emergency blackout ≤16.6 ms + zero-glow interlock HUD
    const blackoutMs = await cdp.evalExpr(sessionId, `window.__visionStage.triggerEmergencyBlackout()`);
    await sleep(220);
    await shot('ch02_xr_nn', 'xr_03_blackout', `비상 Blackout ${Number(blackoutMs).toFixed(1)}ms (≤16.6ms) · 0-Glow + 인터록 HUD`);
    chapters[chapters.length - 1].blackout_ms = Number(blackoutMs);

    // XR mobile surface
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: MOBILE.width, height: MOBILE.height, deviceScaleFactor: 2, mobile: true,
    }, sessionId);
    await cdp.evalExpr(sessionId, `window.__visionStage.switchVisionMode('stage')`);
    await sleep(320);
    await shot('ch02_xr_nn', 'xr_04_mobile_stage', 'XR Stage 390×844 모노리스 레이아웃');

    // Restore desktop + Sim for the closing composite
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: DESKTOP.width, height: DESKTOP.height, deviceScaleFactor: 1, mobile: false,
    }, sessionId);
    await cdp.evalExpr(sessionId, `document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
    await cdp.evalExpr(sessionId, `window.__visionStage.switchVisionMode('sim')`);
    await sleep(320);

    const budgetPill = await cdp.evalExpr(sessionId, `document.getElementById('frame-budget-pill')?.textContent ?? ''`);
    const surface = await cdp.evalExpr(sessionId, `document.body.dataset.surface ?? ''`);

    const manifest = {
      schema: 'louis-vision-v22-ui-nn/v1',
      ok: true,
      captured_at: new Date().toISOString(),
      total_chapters: chapters.length,
      total_shots: chapters.reduce((a, c) => a + c.shots.length, 0),
      http_errors: httpErrors,
      runtime_exceptions: runtimeExceptions,
      sim: {
        realspec_summary: realspecText, nn_meta: nnMetaText,
        backend: BASE_URL || 'mock', views: walkStat.views,
        scenarios: walkStat.scenarios, scenarios_total: walkStat.cards, rungs_captured: walkStat.rungs,
        rungs_unrecorded: walkStat.unrecorded,
      },
      xr: { frame_budget_pill: budgetPill, final_surface: surface },
      chapters,
    };
    const manifestPath = path.join(OUT_DIR, 'ui_manifest.json');
    fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2));
    console.log(JSON.stringify({
      ok: true, chapters: chapters.length, shots: manifest.total_shots, manifestPath,
    }));
  } finally {
    cdp.close();
    proc.kill();
    server?.close();
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch { /* ignore */ }
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
