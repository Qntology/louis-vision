// louis-vision/scripts/verify_xr_video_gen_frames.mjs
// Captures 32 live 1280x720 Chromium WebGL2 frames + telemetry across:
// - Wave 2 Haring V2 animated 5-dancer WebGL2 viewport (`front`, `orbit45`, `side90`, `top`, `xr-dark`)
// - Scene 2 (#world-popover > #secVideoSidecar commercial quarantine dirty->clean)
// - Scene 3 (#vision-mode-switch linear VRAM drain -> StagePinnedLock + PRIVACY_ZEROIZED)
// - Scene 4 (#btn-spatial-volumes 3-layer OBB + VirtualInteractionObb Interlock Safe)
// - Scene 5 (#spatial-deck VACE 4k+1 chunks + 0-GPU prompt preflight + Tier-Main RGBAD bake + Rule 6)
// - Scene 6 (#master-theater-bar 7 diagnostic modes + #dmx-console-dock L2Blackout zero-glow audit)

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const VISION_ROOT = path.resolve(__dirname, '..');
const APPS_DIR = path.join(VISION_ROOT, 'apps');
const OUT_DIR = path.resolve(
  process.env.LV_XR_VERIFY_OUT_DIR
    || 'C:/Users/lp/.gemini/antigravity/brain/f5f07523-b95d-4f35-8f6a-5ba9051f1b3b/scratch/xr_video_verify',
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
  '.webp': 'image/webp',
};

function findChromeBin() {
  const candidates = [
    process.env.LV_CHROMIUM_BIN,
    process.env.CHROME_BIN,
    'C:/Users/lp/AppData/Local/ms-playwright/chromium-1155/chrome-win/chrome.exe',
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  ].filter(Boolean);
  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error('No Chromium/Chrome/Edge executable found');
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
  const userDataDir = fs.mkdtempSync(path.join(process.env.TEMP || 'C:/Windows/Temp', 'lv-xr-verify-'));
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

async function main() {
  fs.mkdirSync(FRAMES_DIR, { recursive: true });
  for (const f of fs.readdirSync(FRAMES_DIR)) {
    if (f.endsWith('.png')) fs.unlinkSync(path.join(FRAMES_DIR, f));
  }

  const chromeBin = findChromeBin();
  const { server, baseUrl } = await startStaticServer();
  const { proc, wsUrl, userDataDir } = await launchWebGLChrome(chromeBin);
  const cdp = await Cdp.connect(wsUrl);
  const manifest = { frames: [], telemetry: null, checks: {} };

  let frameIdx = 0;
  const capture = async (sessionId, scene, label) => {
    const file = `frame_${String(frameIdx).padStart(3, '0')}.png`;
    await cdp.shotPng(sessionId, path.join(FRAMES_DIR, file));
    manifest.frames.push({ idx: frameIdx, file, scene, label });
    frameIdx += 1;
  };

  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: `${baseUrl}/vision/ui/index.html` });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 720, deviceScaleFactor: 1, mobile: false }, sessionId);

    for (let i = 0; i < 60; i++) {
      const ok = await cdp.evalExpr(
        sessionId,
        'Boolean(window.__visionStage && window.__dmxConsole && window.__spatialDeck && window.__lvXrVideoGen)',
      );
      if (ok) break;
      await sleep(100);
    }

    await cdp.evalExpr(sessionId, "window.__visionStage.switchVisionMode('stage')");
    await sleep(350);
    manifest.telemetry = await cdp.evalExpr(sessionId, 'window.__visionStage.getStageTelemetry()');
    if (!manifest.telemetry || manifest.telemetry.backend !== 'webgl2') {
      throw new Error(`Expected live WebGL2 backend on #stage-xr-canvas, got ${JSON.stringify(manifest.telemetry)}`);
    }

    // Scene 1 (000..011): Live Haring V2 5-Dancer WebGL2 animation across front/45/90/top & Pop-Art/XR-Dark
    await cdp.evalExpr(sessionId, "window.__visionStage.setStageBackdrop('haring-pop'); window.__visionStage.setStageCamera('front');");
    for (let i = 0; i < 6; i++) {
      await cdp.evalExpr(sessionId, `window.__visionStage.setAnimationTimeSec(${(0.3 + i * 0.45).toFixed(3)})`);
      await sleep(45);
      await capture(sessionId, 'haring_webgl2', `Pop-Art front t=${(0.3 + i * 0.45).toFixed(2)}s`);
    }
    for (const [cam, t] of [['orbit45', 1.2], ['side90', 1.8], ['top', 2.2]]) {
      await cdp.evalExpr(sessionId, `window.__visionStage.setStageCamera('${cam}'); window.__visionStage.setAnimationTimeSec(${t})`);
      await sleep(55);
      await capture(sessionId, 'haring_webgl2', `Pop-Art ${cam}`);
    }
    await cdp.evalExpr(sessionId, "window.__visionStage.setStageBackdrop('xr-dark'); window.__visionStage.setStageCamera('orbit45'); window.__dmxConsole.selectPaletteSlot(5);");
    for (let i = 0; i < 3; i++) {
      await cdp.evalExpr(sessionId, `window.__visionStage.setAnimationTimeSec(${(1.0 + i * 0.5).toFixed(3)})`);
      await sleep(45);
      await capture(sessionId, 'haring_webgl2', `XR-Dark orbit45 f=${i}`);
    }

    // Scene 2 (012..015): Commercial License Quarantine (#world-popover > #secVideoSidecar)
    await cdp.evalExpr(sessionId, `(() => {
      document.getElementById('world-pill').click();
    })()`);
    await sleep(80);
    manifest.checks.quarantineDirty = await cdp.evalExpr(sessionId, 'window.__lvXrVideoGen.runSidecarQuarantineAudit({ purge_antelopev2: false, simulate_antelopev2: true, simulate_pickle: true })');
    await sleep(60);
    await capture(sessionId, 'ui29_quarantine', 'antelopev2 + ckpt BLOCKED');
    await capture(sessionId, 'ui29_quarantine', 'antelopev2 + ckpt BLOCKED hold');
    manifest.checks.quarantineClean = await cdp.evalExpr(sessionId, 'window.__lvXrVideoGen.runSidecarQuarantineAudit({ purge_antelopev2: true })');
    await sleep(60);
    await capture(sessionId, 'ui29_quarantine', 'YuNet MIT + safetensors CLEAN');
    await capture(sessionId, 'ui29_quarantine', 'YuNet MIT + safetensors CLEAN hold');
    await cdp.evalExpr(sessionId, "document.getElementById('world-popover').hidden = true;");

    // Scene 3 (016..019): Zero-VRAM Lease Handoff & Privacy Epoch Zeroization (UI-30)
    manifest.checks.evictZero = await cdp.evalExpr(sessionId, "window.__lvXrVideoGen.triggerZeroVramStageHandoff('stage_pinned_lock')");
    await sleep(80);
    await capture(sessionId, 'ui30_lease_privacy', 'StagePinnedLock 0.0 MB sidecar');
    await capture(sessionId, 'ui30_lease_privacy', 'StagePinnedLock ring 15.82 MiB');
    manifest.checks.privacyZero = await cdp.evalExpr(sessionId, 'window.__lvXrVideoGen.triggerPrivacyZeroizeSync()');
    await sleep(80);
    await capture(sessionId, 'ui30_lease_privacy', 'PRIVACY_ZEROIZED epoch sync');
    await capture(sessionId, 'ui30_lease_privacy', 'Reprime 3000ms + 3 ticks gate');

    // Scene 4 (020..023): 3-Layer Spatial Volume Editor & Ghost Proxy 7-Rules (UI-31)
    await cdp.evalExpr(sessionId, "document.getElementById('btn-spatial-volumes').click();");
    manifest.checks.virtObb = await cdp.evalExpr(sessionId, "window.__lvXrVideoGen.commitSpatialVolumeLayer('virtual_interaction', { overlap_mm: 20 })");
    await sleep(70);
    await capture(sessionId, 'ui31_obb_layers', 'VirtualInteractionObb Interlock Safe');
    manifest.checks.ghostObb = await cdp.evalExpr(sessionId, "window.__lvXrVideoGen.commitSpatialVolumeLayer('ghost_proxy', { overlap_mm: 22.5 })");
    await sleep(70);
    await capture(sessionId, 'ui31_obb_layers', 'Ghost Proxy 22.5mm 7-Rules');
    await capture(sessionId, 'ui31_obb_layers', '3-Layer OBB Separation');
    await capture(sessionId, 'ui31_obb_layers', 'VenueHazard 2-step Guard');
    await cdp.evalExpr(sessionId, "document.getElementById('spatial-volumes-popover').hidden = true;");

    // Scene 5 (024..027): Spatial Deck VACE 4k+1, 0-GPU Guard in Sim Sandbox, RGBAD Bake & Rule 6 (UI-32 & UI-34)
    await cdp.evalExpr(sessionId, "window.__visionStage.switchVisionMode('sim');");
    await sleep(90);
    await cdp.evalExpr(sessionId, "if (document.getElementById('spatial-deck').hidden) document.getElementById('deck-toggle-btn').click();");
    manifest.checks.vaceSub = await cdp.evalExpr(sessionId, "window.__lvXrVideoGen.runVaceSubPreview('네온 스포트라이트 댄서')");
    await sleep(70);
    await capture(sessionId, 'ui32_vace_rgbad', '0-GPU Lighting Strip + 4k+1');
    await cdp.evalExpr(sessionId, "window.__visionStage.switchVisionMode('stage');");
    await sleep(120);
    manifest.checks.rgbadBake = await cdp.evalExpr(sessionId, 'window.__lvXrVideoGen.runRgbadMainBake(0, 101)');
    await sleep(70);
    await capture(sessionId, 'ui34_rgbad_rule6', 'Tier-Main RGBAD + Rule 6 K-Means');
    await capture(sessionId, 'ui34_rgbad_rule6', 'Motion IoU & 4-View Purity');
    await capture(sessionId, 'ui34_rgbad_rule6', 'Orphan=0 Phantom=0 JFA');

    // Scene 6 (028..031): Master Theater 7-Mode Inspector & L2Blackout Zero-Glow Audit (UI-33)
    await cdp.evalExpr(sessionId, "document.getElementById('master-theater-btn').click();");
    for (const m of ['rgb_ipcb', 'depth_jfa_rgbad', 'zkey_3layer']) {
      await cdp.evalExpr(sessionId, `(() => { const sel=document.getElementById('theater-export-mode'); sel.value='${m}'; sel.dispatchEvent(new Event('change')); })()`);
      await sleep(60);
      await capture(sessionId, 'ui33_blackout_ipcb', `Theater mode: ${m}`);
    }
    await cdp.evalExpr(sessionId, "window.__masterPlayer.exitTheaterToSlice(); document.getElementById('spatial-deck').hidden = true;");
    manifest.checks.blackoutAudit = await cdp.evalExpr(sessionId, 'window.__lvXrVideoGen.runBlackoutAlbedoAudit()');
    await cdp.evalExpr(sessionId, 'window.__visionStage.triggerEmergencyBlackout();');
    await sleep(90);
    await capture(sessionId, 'ui33_blackout_ipcb', 'L2Blackout Zero-Glow Active');

    fs.writeFileSync(path.join(OUT_DIR, 'manifest.json'), JSON.stringify(manifest, null, 2));
    console.log(`Captured ${frameIdx} frames -> ${FRAMES_DIR}`);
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
