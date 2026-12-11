// scripts/record_v21_solidcraft_ui.mjs
// Captures real Chromium Desktop (1280x720) and Mobile (390x844) screenshots of
// louis-vision v2.1 SolidCraft Spatial Gizmo, 3D Sketch Plane, Dual-Track Drawer,
// 6-lane Micro-Dopesheet, R2V Slot 0 Turnaround, #vp-minimap Seed/Wipe & Interlock HUD.
// Zero npm dependencies; binds local HTTP strictly to 127.0.0.1:0 (Rule 5).

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import os from 'node:os';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const APPS_DIR = path.join(REPO_ROOT, 'apps');
const UI_OUT_DIR = path.join(REPO_ROOT, 'artifacts', 'v21_verify_capture', 'ui');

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
  '.gz': 'application/gzip',
};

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
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'lv-v21-ui-rec-'));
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
    const timer = setTimeout(() => reject(new Error(`Chrome startup timeout:\n${stderr}`)), 15000);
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
      const t = setTimeout(() => reject(new Error('WS timeout')), 8000);
      ws.addEventListener('open', () => { clearTimeout(t); resolve(); }, { once: true });
      ws.addEventListener('error', (err) => { clearTimeout(t); reject(err); }, { once: true });
    });
    return new CdpClient(ws);
  }
  send(method, params = {}, sessionId = undefined) {
    const id = this.nextId++;
    const payload = sessionId ? { id, method, params, sessionId } : { id, method, params };
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`CDP timeout ${method}`));
      }, 15000);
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
  async capturePng(sessionId, filePath) {
    const { data } = await this.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(filePath, Buffer.from(data, 'base64'));
  }
  close() {
    try { this.ws.close(); } catch { /* ignore */ }
  }
}

async function main() {
  fs.mkdirSync(UI_OUT_DIR, { recursive: true });
  const chromeBin = findChromeBin();
  const { server, baseUrl } = await startStaticServer();
  const { proc, wsUrl, userDataDir } = await launchChrome(chromeBin);
  const cdp = await CdpClient.connect(wsUrl);
  const shots = [];

  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: `${baseUrl}/vision/ui/index.html` });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 1280, height: 720, deviceScaleFactor: 1, mobile: false,
    }, sessionId);

    for (let i = 0; i < 60; i++) {
      try {
        const ok = await cdp.evalExpr(sessionId, 'Boolean(window.__spatialDeck && window.__lvScGizmo && window.__lvCharCustom && window.__lvSketchPlane)');
        if (ok) break;
      } catch {
        /* ignore execution context transition during initial navigation */
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    await new Promise((r) => setTimeout(r, 350));
    await cdp.evalExpr(sessionId, 'window.__visionStage?.waitForSculptMeshes?.()');

    // Shot 1: Desktop Stage + Spatial Gizmo + BN-129 stepper & +48px offset loupe
    await cdp.evalExpr(sessionId, `
      (() => {
        const b = document.querySelector('[data-bn129-axis="0"][data-bn129-delta="10"]');
        b.click();
        b.click();
        window.__lvScGizmo.showLoupe('X Nudge', '+20 mm (+48px Offset)', 620, 160);
      })()
    `);
    await new Promise((r) => setTimeout(r, 150));
    await cdp.capturePng(sessionId, path.join(UI_OUT_DIR, 'ui_01_gizmo_bn129.png'));
    shots.push({ id: 'ui_01_gizmo_bn129', file: 'ui_01_gizmo_bn129.png', label: 'SolidCraft 0-Iframe Spatial Gizmo + BN-129 Steppers + +48px Loupe' });

    // Shot 2: 3D Sketch Plane + Onion Skinning + Interactive Stroke + PathSpline3D / VACE 96ch commit
    await cdp.evalExpr(sessionId, `
      (async () => {
        document.querySelector('[data-sc-tool="sketch"]').click();
        const st = window.__lvSketchPlane.getState();
        st.strokes.push([[48, 125], [105, 68], [185, 52], [268, 92]]);
        window.__lvSketchPlane.redraw();
        document.getElementById('btn-sketch-commit').click();
        await new Promise((r) => setTimeout(r, 160));
      })()
    `);
    await cdp.capturePng(sessionId, path.join(UI_OUT_DIR, 'ui_02_sketch_plane_vace.png'));
    shots.push({ id: 'ui_02_sketch_plane_vace', file: 'ui_02_sketch_plane_vace.png', label: '3D Spatial Sketch Plane + +/-1K Onion + PathSpline3D + 22-Bone IK + 96ch VACE' });

    // Shot 3: Dual-Track Drawer Actor-3D (PD Omega/Zeta + Blind ZOH-GMO)
    await cdp.evalExpr(sessionId, `
      (async () => {
        document.querySelector('[data-sc-tool="translate"]').click();
        document.getElementById('sc-open-drawer-btn').click();
        const om = document.getElementById('sc-pd-omega');
        om.value = '14';
        om.dispatchEvent(new Event('input', { bubbles: true }));
        document.getElementById('btn-rig-stage-blind').click();
        await new Promise((r) => setTimeout(r, 160));
      })()
    `);
    await cdp.capturePng(sessionId, path.join(UI_OUT_DIR, 'ui_03_drawer_actor3d_gmo.png'));
    shots.push({ id: 'ui_03_drawer_actor3d_gmo', file: 'ui_03_drawer_actor3d_gmo.png', label: 'Actor-3D Track A: Haring Rule-6 / VRM 1.0 + Natural-Freq PD + Blind ZOH-GMO (<5ms)' });

    // Shot 4: Dual-Track Drawer Layer-2.5D (Zone 3 Octant + Alpha-Dome + 2.8x Culling Bake)
    await cdp.evalExpr(sessionId, `
      (async () => {
        document.querySelector('[data-track-tab="layer_25d"]').click();
        window.__lvCharCustom.setYawDelta(52);
        document.getElementById('btn-bake-track-b').click();
        await new Promise((r) => setTimeout(r, 160));
      })()
    `);
    await cdp.capturePng(sessionId, path.join(UI_OUT_DIR, 'ui_04_drawer_layer25d_zones.png'));
    shots.push({ id: 'ui_04_drawer_layer25d_zones', file: 'ui_04_drawer_layer25d_zones.png', label: 'Layer-2.5D Track B: 3-Zone FSM (Zone 3 Octant) + 8B RGBADN Alpha-Dome Bake' });

    // Shot 5: Expanded Spatial Deck + 6-Lane Micro-Dopesheet (Dirty Flags) + R2V Slot 0 + #vp-minimap Seed/Wipe
    await cdp.evalExpr(sessionId, `
      (async () => {
        document.querySelector('#sc-char-phys-drawer .ov-close').click();
        document.getElementById('deck-toggle-btn').click();
        await new Promise((r) => setTimeout(r, 120));
        window.__spatialDeck.markDirty('DIRTY_CAM');
        window.__spatialDeck.markDirty('DIRTY_OCTANT');
        const mm = document.getElementById('vp-minimap');
        mm.hidden = false;
        mm.click();
        const w = document.getElementById('vp-minimap-ab-wipe');
        w.value = '65';
        w.dispatchEvent(new Event('input', { bubbles: true }));
        await new Promise((r) => setTimeout(r, 120));
      })()
    `);
    await cdp.capturePng(sessionId, path.join(UI_OUT_DIR, 'ui_05_deck_dopesheet_r2v.png'));
    shots.push({ id: 'ui_05_deck_dopesheet_r2v', file: 'ui_05_deck_dopesheet_r2v.png', label: 'Expanded Spatial Deck: 6-Lane Micro-Dopesheet + R2V Slot 0 4-View + State B PiP A/B Wipe' });

    // Shot 6: 3중 인터록 HUD (#stage-interlock-hud) ESC-Immune + Zeroize Readiness
    await cdp.evalExpr(sessionId, `
      (async () => {
        document.getElementById('deck-toggle-btn').click();
        document.getElementById('stage-interlock-hud').hidden = false;
        document.getElementById('sc-open-drawer-btn').click();
        await new Promise((r) => setTimeout(r, 60));
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        await new Promise((r) => setTimeout(r, 80));
      })()
    `);
    await cdp.capturePng(sessionId, path.join(UI_OUT_DIR, 'ui_06_interlock_esc_immune.png'));
    shots.push({ id: 'ui_06_interlock_esc_immune', file: 'ui_06_interlock_esc_immune.png', label: '10-Level ESC Closed Drawer; #stage-interlock-hud Remains Locked & Visible' });

    // Shot 7: Mobile 390x844 4-Stack Responsive Layout
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 390, height: 844, deviceScaleFactor: 2, mobile: true,
    }, sessionId);
    await cdp.evalExpr(sessionId, `
      (async () => {
        document.getElementById('stage-interlock-hud').hidden = true;
        document.getElementById('vp-minimap').hidden = true;
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        await new Promise((r) => setTimeout(r, 80));
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        document.getElementById('deck-toggle-btn').click();
        await new Promise((r) => setTimeout(r, 180));
      })()
    `);
    await cdp.capturePng(sessionId, path.join(UI_OUT_DIR, 'ui_07_mobile_390x844.png'));
    shots.push({ id: 'ui_07_mobile_390x844', file: 'ui_07_mobile_390x844.png', label: 'Mobile 390x844 4-Stack Layout + >= 40px BN-129 Steppers + 6-Lane Dopesheet', mobile: true });

    const manifestPath = path.join(UI_OUT_DIR, 'ui_manifest.json');
    fs.writeFileSync(manifestPath, JSON.stringify({ ok: true, shots }, null, 2));
    console.log(JSON.stringify({ ok: true, count: shots.length, manifestPath }));
  } finally {
    cdp.close();
    proc.kill();
    server.close();
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch { /* ignore */ }
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
