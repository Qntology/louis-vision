// louis-vision/scripts/record_haring_xr_comparison.mjs
// Captures real WebGL2 animated frame sequences from BOTH:
//   (1) Live Sketchfab 3D reference (https://sketchfab.com/3d-models/keith-haring-pop-art-dancers-animation-828f0bbd23544d9f940968b8daacb67f)
//   (2) Local louis-vision XR Stage Live (`HaringStage3D` WebGL2 + Full XR HUD showcase)
// Zero npm dependencies; binds local HTTP strictly to 127.0.0.1:0 (Rule 5).

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VISION_ROOT = path.resolve(__dirname, '..');
const APPS_DIR = path.join(VISION_ROOT, 'apps');
const RAW_DIR = path.resolve(
  'C:/Users/lp/.gemini/antigravity/brain/c30915c2-e77d-47f2-be57-22fc2cfe9352/scratch/xr_cmp_raw',
);
const SKETCHFAB_EMBED =
  'https://sketchfab.com/models/828f0bbd23544d9f940968b8daacb67f/embed?autostart=1&ui_controls=0&ui_infos=0&ui_stop=0&ui_watermark=0';

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.webp': 'image/webp',
};

function findChromeBin() {
  const candidates = [
    process.env.CHROME_BIN,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  ].filter(Boolean);
  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error('Chrome/Edge executable not found');
}

function startStaticServer() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const cleanUrl = (req.url || '/').split('?')[0];
      let rel = decodeURIComponent(cleanUrl).replace(/^\/+/, '');
      if (!rel || rel === '') rel = 'vision/ui/index.html';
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

async function launchWebGLChrome(chromeBin) {
  const userDataDir = fs.mkdtempSync(path.join(process.env.TEMP || 'C:/Windows/Temp', 'lv-haring-cmp-'));
  const proc = spawn(
    chromeBin,
    [
      '--headless=new',
      '--enable-webgl',
      '--ignore-gpu-blocklist',
      '--autoplay-policy=no-user-gesture-required',
      '--window-size=1280,720',
      '--remote-debugging-port=0',
      '--no-first-run',
      '--no-default-browser-check',
      `--user-data-dir=${userDataDir}`,
      'about:blank',
    ],
    { stdio: ['ignore', 'pipe', 'pipe'] },
  );
  const wsUrl = await new Promise((resolve, reject) => {
    let stderr = '';
    const timer = setTimeout(() => reject(new Error(`Chrome launch timeout:\n${stderr}`)), 15000);
    proc.stderr.on('data', (chunk) => {
      stderr += chunk.toString('utf8');
      const m = stderr.match(/DevTools listening on (ws:\/\/\S+)/);
      if (m) {
        clearTimeout(timer);
        resolve(m[1]);
      }
    });
  });
  return { proc, wsUrl, userDataDir };
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.seq = 0;
    this.pending = new Map();
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id) {
        const entry = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (!entry) return;
        if (msg.error) entry.reject(new Error(msg.error.message));
        else entry.resolve(msg.result);
      }
    });
  }
  static async connect(wsUrl) {
    const ws = new globalThis.WebSocket(wsUrl);
    await new Promise((res, rej) => {
      ws.addEventListener('open', res, { once: true });
      ws.addEventListener('error', rej, { once: true });
    });
    return new Cdp(ws);
  }
  send(method, params = {}, sessionId) {
    return new Promise((resolve, reject) => {
      const id = ++this.seq;
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  }
  async evalExpr(sessionId, expr) {
    const r = await this.send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }, sessionId);
    if (r.exceptionDetails) {
      throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text || 'JS error');
    }
    return r.result?.value;
  }
  async drag(sessionId, x0, y0, dx, dy, steps = 12) {
    await this.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: x0, y: y0 }, sessionId);
    await this.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: x0, y: y0, button: 'left', clickCount: 1 }, sessionId);
    for (let i = 1; i <= steps; i++) {
      await this.send(
        'Input.dispatchMouseEvent',
        { type: 'mouseMoved', x: x0 + (dx * i) / steps, y: y0 + (dy * i) / steps, button: 'left', buttons: 1 },
        sessionId,
      );
      await sleep(18);
    }
    await this.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: x0 + dx, y: y0 + dy, button: 'left', clickCount: 1 }, sessionId);
  }
  async shotPng(sessionId, outPath) {
    const { data } = await this.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(outPath, Buffer.from(data, 'base64'));
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function captureSketchfab(cdp) {
  console.log('[1/2] Capturing live Sketchfab WebGL2 angles & animation...');
  const { targetId } = await cdp.send('Target.createTarget', { url: SKETCHFAB_EMBED });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  await cdp.send('Page.enable', {}, sessionId);
  await cdp.send('Runtime.enable', {}, sessionId);
  await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 720, deviceScaleFactor: 1, mobile: false }, sessionId);

  // Wait for canvas & animation frames
  for (let i = 0; i < 40; i++) {
    const ok = await cdp.evalExpr(sessionId, 'Boolean(document.querySelector("canvas")?.width > 400)');
    if (ok) break;
    await sleep(400);
  }
  await sleep(6500);

  const dir = path.join(RAW_DIR, 'sketchfab');
  fs.mkdirSync(dir, { recursive: true });

  const captureSeq = async (tag, count, intervalMs = 130) => {
    for (let i = 0; i < count; i++) {
      const f = path.join(dir, `${tag}_${String(i).padStart(2, '0')}.png`);
      await cdp.shotPng(sessionId, f);
      await sleep(intervalMs);
    }
  };

  await captureSeq('front', 14, 120);

  await cdp.drag(sessionId, 640, 360, -105, 12, 14);
  await sleep(300);
  await captureSeq('orbit45', 12, 120);

  await cdp.drag(sessionId, 640, 360, -105, 5, 14);
  await sleep(300);
  await captureSeq('side90', 12, 120);

  await cdp.drag(sessionId, 640, 320, 0, 225, 16);
  await sleep(300);
  await captureSeq('top', 10, 120);

  // Reload to reset camera cleanly for Close-up zoom
  await cdp.send('Page.reload', { ignoreCache: false }, sessionId);
  await sleep(6500);
  await cdp.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 640, y: 360, deltaX: 0, deltaY: -260 }, sessionId);
  await sleep(220);
  await cdp.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 640, y: 360, deltaX: 0, deltaY: -200 }, sessionId);
  await sleep(300);
  await captureSeq('closeup', 12, 120);

  await cdp.send('Target.closeTarget', { targetId });
}

async function captureLocalXrStage(cdp, baseUrl) {
  console.log('[2/2] Capturing local louis-vision XR Stage Live (WebGL2 5-dancer + HUD showcase)...');
  const { targetId } = await cdp.send('Target.createTarget', { url: `${baseUrl}/vision/ui/index.html?mode=stage&mock=1` });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  await cdp.send('Page.enable', {}, sessionId);
  await cdp.send('Runtime.enable', {}, sessionId);
  await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 720, deviceScaleFactor: 1, mobile: false }, sessionId);

  for (let i = 0; i < 40; i++) {
    const ready = await cdp.evalExpr(sessionId, 'Boolean(window.__visionStage && window.__dmxConsole)');
    if (ready) break;
    await sleep(100);
  }

  await cdp.evalExpr(sessionId, "window.__visionStage.switchVisionMode('stage')");
  await sleep(300);
  const tel = await cdp.evalExpr(sessionId, 'window.__visionStage.getStageTelemetry()');
  console.log('Stage Telemetry:', JSON.stringify(tel));
  if (!tel || tel.backend !== 'webgl2') {
    throw new Error(`Expected WebGL2 backend in XR Stage comparison, got ${JSON.stringify(tel)}`);
  }

  const xrCleanDir = path.join(RAW_DIR, 'xr_clean');
  const xrHudDir = path.join(RAW_DIR, 'xr_hud');
  fs.mkdirSync(xrCleanDir, { recursive: true });
  fs.mkdirSync(xrHudDir, { recursive: true });

  // A. Full XR HUD showcase (without hiding any HUD)
  await cdp.evalExpr(sessionId, "window.__visionStage.setStageBackdrop('haring-pop'); window.__visionStage.setStageCamera('front'); window.__visionStage.setAnimationTimeSec(2.35);");
  await sleep(120);
  await cdp.shotPng(sessionId, path.join(xrHudDir, 'hud_pop_front.png'));

  await cdp.evalExpr(sessionId, "window.__visionStage.setStageBackdrop('xr-dark'); window.__dmxConsole.selectPaletteSlot(5); window.__visionStage.setStageCamera('45'); window.__visionStage.setAnimationTimeSec(1.10);");
  await sleep(120);
  await cdp.shotPng(sessionId, path.join(xrHudDir, 'hud_xr_dark.png'));

  const blackoutMs = await cdp.evalExpr(sessionId, 'window.__visionStage.triggerEmergencyBlackout()');
  console.log(`Blackout latency: ${blackoutMs.toFixed(2)} ms`);
  await sleep(80);
  await cdp.shotPng(sessionId, path.join(xrHudDir, 'hud_blackout.png'));

  await cdp.evalExpr(sessionId, "window.__visionStage.resetSafety(); window.__visionStage.setStageBackdrop('haring-pop'); window.__visionStage.setStageCamera('front'); window.__visionStage.setAnimationTimeSec(2.45);");
  await sleep(120);
  await cdp.shotPng(sessionId, path.join(xrHudDir, 'hud_recovery.png'));

  // B. Clean 1280x720 WebGL2 stage viewport match against Sketchfab
  await cdp.evalExpr(sessionId, `(() => {
    const keep = document.getElementById('stage-xr-canvas');
    for (const el of document.querySelectorAll('header, nav, aside, .vp-hud, .stage-interlock-hud, .stage-haring-panel, #dmx-console-dock, #frame-budget-pill, #lv-star-root, #status-toast-root, .toolbar, .bottom-bar')) {
      el.style.display = 'none';
    }
    if (keep) {
      document.body.appendChild(keep);
      keep.hidden = false;
      keep.style.cssText = 'position:fixed;left:0;top:0;width:1280px;height:720px;z-index:999999;display:block;margin:0;padding:0;';
      keep.width = 1280;
      keep.height = 720;
    }
    window.__visionStage.setStageBackdrop('haring-pop');
  })()`);

  const captureXrAngle = async (tag, preset, tStart, tEnd, count) => {
    await cdp.evalExpr(sessionId, `window.__visionStage.setStageCamera('${preset}')`);
    for (let i = 0; i < count; i++) {
      const t = count === 1 ? tStart : tStart + ((tEnd - tStart) * i) / (count - 1);
      await cdp.evalExpr(sessionId, `window.__visionStage.setAnimationTimeSec(${t.toFixed(4)})`);
      await sleep(30);
      await cdp.shotPng(sessionId, path.join(xrCleanDir, `${tag}_${String(i).padStart(2, '0')}.png`));
    }
  };

  await captureXrAngle('front', 'front', 0.2, 2.8, 14);
  await captureXrAngle('orbit45', 'orbit45', 0.4, 2.9, 12);
  await captureXrAngle('side90', 'side90', 0.5, 2.8, 12);
  await captureXrAngle('top', 'top', 0.3, 2.4, 10);
  await captureXrAngle('closeup', 'closeup', 1.8, 3.3, 12);

  await cdp.send('Target.closeTarget', { targetId });
}

async function main() {
  fs.rmSync(RAW_DIR, { recursive: true, force: true });
  fs.mkdirSync(RAW_DIR, { recursive: true });
  const chromeBin = findChromeBin();
  const { server, baseUrl } = await startStaticServer();
  const { proc, wsUrl, userDataDir } = await launchWebGLChrome(chromeBin);
  const cdp = await Cdp.connect(wsUrl);
  try {
    await captureSketchfab(cdp);
    await captureLocalXrStage(cdp, baseUrl);
    console.log(`Capture complete -> ${RAW_DIR}`);
  } finally {
    try { cdp.ws.close(); } catch {}
    server.close();
    if (!proc.killed) {
      proc.kill();
      await new Promise((res) => proc.once('exit', res));
    }
    fs.rmSync(userDataDir, { recursive: true, force: true, maxRetries: 6, retryDelay: 140 });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
