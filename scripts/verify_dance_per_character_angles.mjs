// scripts/verify_dance_per_character_angles.mjs
// Per-Character Multi-Angle Dance Frame Capture (Real Chromium WebGL2 1280x720):
// Isolates EACH of the 5 Keith Haring characters (0:Red, 1:Pink, 2:Mint, 3:Blue, 4:Orange)
// and captures 4 angles (0°, 45°, 90°, 180°) x 4 distinct choreography beats (0.5, 2.5, 4.5, 6.5) + Top view,
// plus full 5-dancer cypher angles and smooth animated motion frames.

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VISION_ROOT = path.resolve(__dirname, '..');
const APPS_DIR = path.join(VISION_ROOT, 'apps');
const OUT_DIR = path.resolve(
  process.env.LV_DANCE_VERIFY_OUT_DIR
    || 'C:/Users/lp/.gemini/antigravity/brain/f5f07523-b95d-4f35-8f6a-5ba9051f1b3b/scratch/dance_verify',
);
const FRAMES_DIR = path.join(OUT_DIR, 'frames');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
};

function findChromeBin() {
  for (const p of [
    process.env.LV_CHROMIUM_BIN,
    process.env.CHROME_BIN,
    'C:/Users/lp/AppData/Local/ms-playwright/chromium-1155/chrome-win/chrome.exe',
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  ].filter(Boolean)) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error('No Chromium executable found');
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

async function launchWebGLChrome(chromeBin) {
  const userDataDir = fs.mkdtempSync(path.join(process.env.TEMP || 'C:/Windows/Temp', 'lv-dance-verify-'));
  const proc = spawn(
    chromeBin,
    [
      '--headless=new',
      '--enable-webgl',
      '--ignore-gpu-blocklist',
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
      const msg = JSON.parse(String(ev.data));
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
  async shotPng(sessionId, outPath) {
    const { data } = await this.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(outPath, Buffer.from(data, 'base64'));
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const CHAR_NAMES = ['red_funk', 'pink_hiphop', 'mint_bboy', 'blue_poplock', 'orange_lunge'];
const ANGLES = [
  { tag: '0deg', az: 0, el: 12 },
  { tag: '45deg', az: 45, el: 14 },
  { tag: '90deg', az: 90, el: 12 },
  { tag: '180deg', az: 180, el: 14 },
];
const BEATS = [0.5, 2.0, 4.5, 6.0];

async function main() {
  fs.mkdirSync(FRAMES_DIR, { recursive: true });
  for (const f of fs.readdirSync(FRAMES_DIR)) {
    if (f.endsWith('.png')) fs.unlinkSync(path.join(FRAMES_DIR, f));
  }

  const chromeBin = findChromeBin();
  const { server, baseUrl } = await startStaticServer();
  const { proc, wsUrl, userDataDir } = await launchWebGLChrome(chromeBin);
  const cdp = await Cdp.connect(wsUrl);
  const manifest = { characters: {}, cypher: [], videoFrames: [], telemetry: null };
  const bpm = 124;

  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: `${baseUrl}/vision/ui/index.html` });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 720, deviceScaleFactor: 1, mobile: false }, sessionId);

    for (let i = 0; i < 60; i++) {
      const ok = await cdp.evalExpr(sessionId, 'Boolean(window.__visionStage)');
      if (ok) break;
      await sleep(100);
    }

    await cdp.evalExpr(sessionId, `(() => {
      window.__visionStage.switchVisionMode('stage');
      window.__visionStage.setStageBackdrop('haring-pop');
      // Hide floating panels briefly during clean per-character stage framing
      for (const id of ['lv-star-root', 'stage-interlock-hud', 'stage-haring-panel', 'dmx-console-dock', 'stage-cue-row', 'corner-tl']) {
        const el = document.getElementById(id);
        if (el) el.style.visibility = 'hidden';
      }
    })()`);
    await sleep(300);
    manifest.telemetry = await cdp.evalExpr(sessionId, 'window.__visionStage.getStageTelemetry()');
    if (!manifest.telemetry || manifest.telemetry.backend !== 'webgl2') {
      throw new Error(`Expected WebGL2 backend, got ${JSON.stringify(manifest.telemetry)}`);
    }

    // 1. Per-character 4 angles x 4 beats + Top view (17 clean close-up frames per character = 85 frames)
    for (let idx = 0; idx < 5; idx++) {
      const cname = CHAR_NAMES[idx];
      manifest.characters[cname] = [];
      await cdp.evalExpr(sessionId, `window.__visionStage.setFocusDancer(${idx})`);
      for (const beat of BEATS) {
        const tSec = (beat * 60) / bpm;
        await cdp.evalExpr(sessionId, `window.__visionStage.setAnimationTimeSec(${tSec.toFixed(4)})`);
        for (const ang of ANGLES) {
          await cdp.evalExpr(sessionId, `window.__visionStage.setCameraOrbit(${ang.az}, ${ang.el}, 2.40)`);
          await sleep(35);
          const file = `${cname}_b${beat.toFixed(1)}_${ang.tag}.png`;
          await cdp.shotPng(sessionId, path.join(FRAMES_DIR, file));
          manifest.characters[cname].push({ file, beat, angle: ang.tag });
        }
      }
      // Top view at peak beat 4.5
      await cdp.evalExpr(sessionId, `window.__visionStage.setAnimationTimeSec(${((4.5 * 60) / bpm).toFixed(4)}); window.__visionStage.setCameraOrbit(20, 74, 2.55)`);
      await sleep(35);
      const topFile = `${cname}_b4.5_top.png`;
      await cdp.shotPng(sessionId, path.join(FRAMES_DIR, topFile));
      manifest.characters[cname].push({ file: topFile, beat: 4.5, angle: 'top' });
    }

    // 2. Restore UI panels & capture 5-dancer Cypher multi-angle + animated sequence
    await cdp.evalExpr(sessionId, `(() => {
      window.__visionStage.setFocusDancer(null);
      for (const id of ['lv-star-root', 'stage-interlock-hud', 'stage-haring-panel', 'dmx-console-dock', 'stage-cue-row', 'corner-tl']) {
        const el = document.getElementById(id);
        if (el) el.style.visibility = '';
      }
    })()`);
    for (const [cam, t] of [['front', 0.48], ['orbit45', 1.45], ['side90', 2.18], ['top', 2.66]]) {
      await cdp.evalExpr(sessionId, `window.__visionStage.setStageCamera('${cam}'); window.__visionStage.setAnimationTimeSec(${t})`);
      await sleep(45);
      const file = `cypher_${cam}.png`;
      await cdp.shotPng(sessionId, path.join(FRAMES_DIR, file));
      manifest.cypher.push({ file, cam, t });
    }

    // Smooth 16-frame animated orbit/beat sequence for MP4 verification
    await cdp.evalExpr(sessionId, "window.__visionStage.setStageCamera('front')");
    for (let f = 0; f < 16; f++) {
      const tSec = f * 0.24;
      await cdp.evalExpr(sessionId, `window.__visionStage.setAnimationTimeSec(${tSec.toFixed(3)})`);
      await sleep(35);
      const file = `seq_${String(f).padStart(2, '0')}.png`;
      await cdp.shotPng(sessionId, path.join(FRAMES_DIR, file));
      manifest.videoFrames.push(file);
    }

    fs.writeFileSync(path.join(OUT_DIR, 'manifest.json'), JSON.stringify(manifest, null, 2));
    console.log(`Captured per-character + cypher dance frames -> ${FRAMES_DIR}`);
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
