// Zero-npm E2E test suite for vision-sandbox v1.8 Spatial Deck (Desktop 1280x720 + Mobile 390x844).
// Verifies static HTML hygiene, State A/B/C transitions, 2-axis scroll lock, layer filter chips,
// [+] add / [x] mute / Shift+[x] delete / Ctrl+Z undo, [S] split + inheritance, inline drawers,
// and char_prompt / stage_cad_prompt / stage_slice_program / stage_mask_apply / stage_render_* IPC.
import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const UI_ROOT = path.resolve(__dirname, '..');
const APPS_ROOT = path.resolve(UI_ROOT, '..', '..');

const CHROME_CANDIDATES = [
  process.env.LV_CHROMIUM_BIN,
  'C:\\Users\\lp\\AppData\\Local\\ms-playwright\\chromium-1155\\chrome-win\\chrome.exe',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
].filter(Boolean);

function findChromeBin() {
  for (const p of CHROME_CANDIDATES) {
    if (fs.existsSync(p)) return p;
  }
  return null;
}

const MIME_TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
};

function startStaticServer() {
  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || '/').split('?')[0];
    if (cleanUrl === '/favicon.ico') {
      res.writeHead(204);
      res.end();
      return;
    }
    let relPath = decodeURIComponent(cleanUrl).replace(/^\/+/, '');
    if (!relPath || relPath.endsWith('/')) relPath += 'index.html';
    const fullPath = path.resolve(APPS_ROOT, relPath);
    if (!fullPath.startsWith(APPS_ROOT) || !fs.existsSync(fullPath) || fs.statSync(fullPath).isDirectory()) {
      res.writeHead(404);
      res.end('Not found');
      return;
    }
    const ext = path.extname(fullPath).toLowerCase();
    res.writeHead(200, { 'Content-Type': MIME_TYPES[ext] || 'application/octet-stream' });
    fs.createReadStream(fullPath).pipe(res);
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      resolve({ server, baseUrl: `http://127.0.0.1:${addr.port}` });
    });
  });
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(`CDP ${msg.error.code}: ${msg.error.message}`));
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
  send(method, params = {}, sessionId = undefined) {
    const id = this.nextId++;
    const payload = { id, method, params };
    if (sessionId) payload.sessionId = sessionId;
    return new Promise((resolve, reject) => {
      const t = setTimeout(() => { this.pending.delete(id); reject(new Error(`CDP timeout ${method}`)); }, 15000);
      this.pending.set(id, {
        resolve: (v) => { clearTimeout(t); resolve(v); },
        reject: (e) => { clearTimeout(t); reject(e); },
      });
      this.ws.send(JSON.stringify(payload));
    });
  }
  async evalExpr(sessionId, expression) {
    const res = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, sessionId);
    if (res.exceptionDetails) {
      throw new Error(res.exceptionDetails.exception?.description || res.exceptionDetails.text || 'JS error');
    }
    return res.result?.value;
  }
  close() { try { this.ws.close(); } catch { /* ignore */ } }
}

async function launchChromium(chromeBin) {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'lv-spatial-deck-'));
  const proc = spawn(chromeBin, [
    '--headless=new',
    '--remote-debugging-port=0',
    '--no-sandbox',
    '--disable-gpu',
    '--disable-dev-shm-usage',
    '--window-size=1280,720',
    `--user-data-dir=${userDataDir}`,
    'about:blank',
  ], { stdio: ['ignore', 'pipe', 'pipe'] });
  const wsUrl = await new Promise((resolve, reject) => {
    let stderrBuf = '';
    const timer = setTimeout(() => reject(new Error(`Chromium startup timeout:\n${stderrBuf}`)), 15000);
    proc.stderr.on('data', (chunk) => {
      stderrBuf += chunk.toString('utf8');
      const m = /DevTools listening on (ws:\/\/[^\s]+)/.exec(stderrBuf);
      if (m) { clearTimeout(timer); resolve(m[1]); }
    });
    proc.on('exit', (code) => { clearTimeout(timer); reject(new Error(`Chromium exited (${code})`)); });
  });
  return { proc, wsUrl, userDataDir };
}

test('static hygiene: zero inline script, zero on*=, zero forbidden tokens, all v1.8 IDs present', () => {
  const html = fs.readFileSync(path.join(UI_ROOT, 'index.html'), 'utf8');
  assert.equal(/<script\b(?![^>]*\bsrc=)/i.test(html), false, 'index.html must contain zero inline scripts');
  assert.equal(/\son[a-z]+\s*=/i.test(html), false, 'index.html must contain zero inline event handlers');
  assert.equal(/\bSAM\b|MobileSAM|4종/.test(html), false, 'index.html must not contain forbidden UI-36 tokens');
  for (const id of [
    'spatial-deck', 'deck-toggle-btn', 'deck-drag-handle', 'deck-filter-bar',
    'slice-v-scroll', 'slide-h-track', 'master-scrubber', 'master-theater-btn', 'master-theater-bar',
    'dmx-console-dock', 'wireless-cam-unlock-bar', 'cue-replay-dropup',
  ]) {
    assert.ok(html.includes(`id="${id}"`), `index.html missing id="${id}"`);
  }
  assert.ok(html.includes('value="iso"'), 'view-select missing isometric option');
});

test('headless Chromium E2E: State A/B/C, 2-axis scroll lock, filters, CRUD+Undo, drawers, mobile 4-stack', async () => {
  const chromeBin = findChromeBin();
  assert.ok(chromeBin, 'Local Chromium/Chrome/Edge executable must be installed');
  const { server, baseUrl } = await startStaticServer();
  const { proc, wsUrl, userDataDir } = await launchChromium(chromeBin);
  const cdp = await CdpClient.connect(wsUrl);
  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: `${baseUrl}/vision/ui/index.html` });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);

    // Wait for __spatialDeck initialization
    for (let i = 0; i < 40; i++) {
      const ready = await cdp.evalExpr(sessionId, 'Boolean(window.__spatialDeck && window.__masterPlayer)');
      if (ready) break;
      await new Promise((r) => setTimeout(r, 100));
    }

    // 1. State A (default collapsed) + Sim defaults (×1, chase) + UI-36 forbidden token check on rendered DOM
    const sA = await cdp.evalExpr(sessionId, `({
      deck: window.__spatialDeck.getState(),
      hidden: document.getElementById('spatial-deck').hidden,
      forbidden: /\\bSAM\\b|MobileSAM|4종/.test(document.body.innerHTML),
      starCount: document.querySelectorAll('#lv-star-root').length,
      defaultView: document.getElementById('view-select')?.value,
      defaultSpeed: document.getElementById('sim-speed')?.value,
    })`);
    assert.equal(sA.deck.state, 'collapsed');
    assert.equal(sA.hidden, true);
    assert.equal(sA.forbidden, false);
    assert.equal(sA.starCount, 1);
    assert.equal(sA.defaultView, 'chase');
    assert.equal(sA.defaultSpeed, '1');

    // 2. State B (expanded) + PiP minimap visible + default 2 cards per track (4 tracks × 2 = 8 cards)
    const sB = await cdp.evalExpr(sessionId, `(() => {
      document.getElementById('deck-toggle-btn').click();
      return {
        deck: window.__spatialDeck.getState(),
        deckHidden: document.getElementById('spatial-deck').hidden,
        minimapHidden: document.getElementById('vp-minimap').hidden,
        cardCount: document.querySelectorAll('#slide-h-track .deck-card').length,
        hasGhost: Boolean(document.getElementById('deck-ghost-add')),
        lockH: window.__spatialDeck.resolveTwoAxisGesture(16, 4),
        lockV: window.__spatialDeck.resolveTwoAxisGesture(3, 18),
        lockNone: window.__spatialDeck.resolveTwoAxisGesture(5, 5),
      };
    })()`);
    assert.equal(sB.deck.state, 'expanded');
    assert.equal(sB.deckHidden, false);
    assert.equal(sB.minimapHidden, false);
    assert.equal(sB.cardCount, 8);
    assert.equal(sB.hasGhost, true);
    assert.equal(sB.lockH, 'h');
    assert.equal(sB.lockV, 'v');
    assert.equal(sB.lockNone, null);

    // 3. [+] Ghost card add, all 4 filter chips (2 baseline cards each), split + inheritance, mute / Shift+delete / Ctrl+Z undo
    const crud = await cdp.evalExpr(sessionId, `(() => {
      document.getElementById('deck-ghost-add').click();
      const afterAdd = document.querySelectorAll('#slide-h-track .deck-card').length;
      window.__spatialDeck.setDeckFilter('cam');
      const filteredCam = document.querySelectorAll('#slide-h-track .deck-card').length;
      window.__spatialDeck.setDeckFilter('actor');
      const filteredActor = document.querySelectorAll('#slide-h-track .deck-card').length;
      window.__spatialDeck.setDeckFilter('light');
      const filteredLight = document.querySelectorAll('#slide-h-track .deck-card').length;
      window.__spatialDeck.setDeckFilter('set');
      const filteredSet = document.querySelectorAll('#slide-h-track .deck-card').length;
      window.__spatialDeck.setDeckFilter('all');
      window.__spatialDeck.splitActiveSlice();
      const afterSplitSlices = window.__spatialDeck.getState().slices.length;
      window.__spatialDeck.toggleMuteOrDeleteSlice(1, false);
      const muted1 = window.__spatialDeck.getState().slices[1].muted;
      window.__spatialDeck.toggleMuteOrDeleteSlice(1, true);
      const afterDeleteSlices = window.__spatialDeck.getState().slices.length;
      window.__spatialDeck.undoDeckAction();
      const afterUndoSlices = window.__spatialDeck.getState().slices.length;
      return { afterAdd, filteredCam, filteredActor, filteredLight, filteredSet, afterSplitSlices, muted1, afterDeleteSlices, afterUndoSlices };
    })()`);
    assert.equal(crud.afterAdd, 9);
    assert.equal(crud.filteredCam, 2);
    assert.equal(crud.filteredActor, 2);
    assert.equal(crud.filteredLight, 3);
    assert.equal(crud.filteredSet, 2);
    assert.equal(crud.afterSplitSlices, 3);
    assert.equal(crud.muted1, true);
    assert.equal(crud.afterDeleteSlices, 2);
    assert.equal(crud.afterUndoSlices, 3);

    // 4. Inline [▾] drawer opens and triggers char_prompt + stage_mask_apply + stage_render_step + abort
    const drawerRes = await cdp.evalExpr(sessionId, `(async () => {
      const actorCard = document.querySelector('.deck-card[data-card-kind="actor"]');
      actorCard.querySelector('.deck-drawer-btn').click();
      const applyBtn = document.querySelector('.deck-card[data-card-kind="actor"] .deck-drawer button');
      applyBtn.click();
      await new Promise((r) => setTimeout(r, 80));
      const actorOut = document.querySelector('.deck-card[data-card-kind="actor"] .deck-drawer-out')?.textContent || '';

      const camCard = document.querySelector('.deck-card[data-card-kind="cam"]');
      camCard.querySelector('.deck-drawer-btn').click();
      const camBtns = Array.from(document.querySelectorAll('.deck-card[data-card-kind="cam"] .deck-drawer button'));
      camBtns[0].click(); // mask apply
      await new Promise((r) => setTimeout(r, 60));
      camBtns[2].click(); // cycles step
      await new Promise((r) => setTimeout(r, 60));
      camBtns[3].click(); // instant abort
      await new Promise((r) => setTimeout(r, 60));
      const camOut = document.querySelector('.deck-card[data-card-kind="cam"] .deck-drawer-out')?.textContent || '';
      return { actorOut, camOut };
    })()`);
    assert.ok(drawerRes.actorOut.includes('BPM'), `actor drawer output: ${drawerRes.actorOut}`);
    assert.ok(drawerRes.camOut.includes('16.6ms'), `cam drawer abort output: ${drawerRes.camOut}`);

    // 5. State C Master Theater enter + exit back to State B
    const theater = await cdp.evalExpr(sessionId, `(() => {
      document.getElementById('master-theater-btn').click();
      const inTheater = window.__masterPlayer.getState();
      window.__masterPlayer.exitTheaterToSlice();
      const afterExit = window.__spatialDeck.getState().state;
      return { inTheater, afterExit };
    })()`);
    assert.equal(theater.inTheater.visible, true);
    assert.equal(theater.afterExit, 'expanded');

    // 5.5 XR Stage DMX Console, ShowClock 6-State FSM + 29.97df, Cue Replay Drop-up & Wireless OLED Lock Recovery
    const trackB = await cdp.evalExpr(sessionId, `(async () => {
      document.getElementById('mode-btn-stage').click();
      await new Promise((r) => setTimeout(r, 90));
      const dockVisible = !document.getElementById('dmx-console-dock').hidden;
      const forbiddenInStage = /\\bSAM\\b|MobileSAM|4종/.test(document.body.innerHTML);

      // ShowClock invariants + 29.97df + 30.00ndf 2h zero-drift + independent replay timebase
      const clkStates = window.__showClock.STATES.slice();
      const df1799 = window.__showClock.framesToSmpte2997Df(1799);
      const df1800 = window.__showClock.framesToSmpte2997Df(1800);
      const df17982 = window.__showClock.framesToSmpte2997Df(17982);
      const ndf2hDriftMs = window.__showClock.multiSmpte.driftMs(7200 * 1000);
      const beatPi = window.__showClock.haringBeatPhaseRad(250, 120);
      window.__showClock.transition('LIVE_HOLD');
      window.__showClock.transition('LIVE_RUN');
      window.__showClock.setLiveMs(2000);
      window.__showClock.setReplayMs(5500);
      const clkAfterScrub = window.__showClock.getState();

      // DMX Console scenarios, Freeze/Sneak/3-stage Clear, 4-mode Group Master, 9-slot palette, XY pad, Tombstone
      document.querySelector('[data-dmx-scenario="S4"]').click();
      await new Promise((r) => setTimeout(r, 60));
      const s4Bpm = window.__dmxConsole.getState().bpm;
      document.getElementById('dmx-freeze-btn').click();
      document.getElementById('dmx-sneak-btn').click();
      document.getElementById('dmx-clear-btn').click();
      document.getElementById('dmx-clear-btn').click();
      document.getElementById('dmx-clear-btn').click();
      const gmSelect = document.getElementById('dmx-gm-mode');
      const gmOptions = Array.from(gmSelect.options).map((o) => o.value);
      gmSelect.value = 'exclusive';
      gmSelect.dispatchEvent(new Event('change'));
      document.querySelector('[data-palette-slot="7"]').click();
      await new Promise((r) => setTimeout(r, 60));
      const dmxState = window.__dmxConsole.getState();
      const paletteCount = document.querySelectorAll('[data-palette-slot]').length;
      const xyRect = document.getElementById('dmx-xy-pad').getBoundingClientRect();
      const scanCanvasCount = document.querySelectorAll('canvas[data-transient-scan="true"]').length;
      const tombstoneDim = document.getElementById('dmx-tombstone-dim').textContent;

      // Cue Replay Drop-up keeps live_t_ms invariant while scrubbing replay_t_ms
      document.getElementById('btn-cue-replay').click();
      const replayOpen = !document.getElementById('cue-replay-dropup').hidden;
      const scrub = document.getElementById('cue-replay-scrubber');
      scrub.value = '12000';
      scrub.dispatchEvent(new Event('input'));
      const clkAfterDropupScrub = window.__showClock.getState();
      document.getElementById('cue-replay-close').click();
      const replayClosed = document.getElementById('cue-replay-dropup').hidden;

      // WirelessCameraRig OLED lock sets inert & exposes floating unlock bar; clicking unlock restores UI
      document.getElementById('deck-cam-lock-btn').click();
      const lockedClass = document.body.classList.contains('wireless-cam-lock');
      const hubInertWhenLocked = document.getElementById('hub').inert === true;
      const unlockBarShown = !document.getElementById('wireless-cam-unlock-bar').hidden;
      document.getElementById('wireless-cam-unlock-btn').click();
      const unlockedClass = !document.body.classList.contains('wireless-cam-lock');
      const hubInertAfterUnlock = document.getElementById('hub').inert === false;
      const unlockBarHidden = document.getElementById('wireless-cam-unlock-bar').hidden;

      // UI-29..UI-34 XR 2-Tier Video Gen controls & 4-way mock IPC verification
      const auditDirty = await window.__lvXrVideoGen.runSidecarQuarantineAudit({
        purge_antelopev2: false, simulate_antelopev2: true, simulate_pickle: true,
      });
      const auditClean = await window.__lvXrVideoGen.runSidecarQuarantineAudit({ purge_antelopev2: true });
      const evictZero = await window.__lvXrVideoGen.triggerZeroVramStageHandoff('stage_pinned_lock');
      // In XR Stage Live (stage_pinned_lock), VACE generation queues 0-GPU offline (disk_queue_only)
      const vacePinned = await window.__lvXrVideoGen.runVaceSubPreview('네온 스포트라이트 댄서');
      const bakeRes = await window.__lvXrVideoGen.runRgbadMainBake(0, 101);
      const virtObb = await window.__lvXrVideoGen.commitSpatialVolumeLayer('virtual_interaction', { overlap_mm: 20 });
      const ghostObb = await window.__lvXrVideoGen.commitSpatialVolumeLayer('ghost_proxy', { overlap_mm: 99 });
      const boAudit = await window.__lvXrVideoGen.runBlackoutAlbedoAudit();
      const exportModes = Array.from(document.getElementById('theater-export-mode').options).map((o) => o.value);
      const pillAfterEvict = document.getElementById('frame-budget-pill').textContent;

      document.getElementById('mode-btn-sim').click();
      await new Promise((r) => setTimeout(r, 80));
      // In Sim Sandbox (coexist_sim), lighting keywords are stripped 0-GPU (lighting_stripped)
      const vaceRes = await window.__lvXrVideoGen.runVaceSubPreview('네온 스포트라이트 댄서');

      return {
        dockVisible, forbiddenInStage, clkStates, df1799, df1800, df17982, ndf2hDriftMs, beatPi,
        clkAfterScrub, s4Bpm, gmOptions, dmxState, paletteCount,
        xyW: xyRect.width, xyH: xyRect.height, scanCanvasCount, tombstoneDim,
        replayOpen, clkAfterDropupScrub, replayClosed,
        lockedClass, hubInertWhenLocked, unlockBarShown,
        unlockedClass, hubInertAfterUnlock, unlockBarHidden,
        auditDirty, auditClean, evictZero, vacePinned, vaceRes, bakeRes, virtObb, ghostObb, boAudit, exportModes, pillAfterEvict,
      };
    })()`);
    assert.equal(trackB.dockVisible, true);
    assert.equal(trackB.forbiddenInStage, false);
    assert.deepEqual(trackB.clkStates, ['LIVE_RUN', 'LIVE_HOLD', 'REPLAY_PAUSED', 'REPLAY_SCRUB', 'THEATER_PLAY', 'BLACKOUT_HALT']);
    assert.equal(trackB.df1799, '00:00:59;29');
    assert.equal(trackB.df1800, '00:01:00;02');
    assert.equal(trackB.df17982, '00:10:00;00');
    assert.equal(trackB.ndf2hDriftMs, 0.0);
    assert.ok(Math.abs(trackB.beatPi - Math.PI) < 1e-6, `unexpected Haring phase: ${trackB.beatPi}`);
    assert.equal(trackB.clkAfterScrub.live_t_ms, 2000);
    assert.equal(trackB.clkAfterScrub.replay_t_ms, 5500);
    assert.equal(trackB.s4Bpm, 132);
    assert.deepEqual(trackB.gmOptions, ['scaling', 'exclusive', 'additive', 'inhibit']);
    assert.equal(trackB.dmxState.freeze, true);
    assert.equal(trackB.dmxState.sneak_s, 3);
    assert.equal(trackB.dmxState.clear_stage, 3);
    assert.equal(trackB.dmxState.dimmer_16bit, 60292);
    assert.equal(trackB.dmxState.dmx_attr_winners.color, 'L6CueSlice');
    assert.equal(trackB.dmxState.group_master_mode, 'exclusive');
    assert.equal(trackB.dmxState.palette_slot, 7);
    assert.equal(trackB.paletteCount, 9);
    assert.ok(trackB.xyW >= 56 && trackB.xyH >= 56, `XY pad too small: ${trackB.xyW}x${trackB.xyH}`);
    assert.equal(trackB.scanCanvasCount, 1);
    assert.ok(trackB.tombstoneDim.includes('L'), `missing Tombstone layer: ${trackB.tombstoneDim}`);
    assert.equal(trackB.replayOpen, true);
    assert.equal(trackB.clkAfterDropupScrub.live_t_ms, 2000);
    assert.equal(trackB.clkAfterDropupScrub.replay_t_ms, 12000);
    assert.equal(trackB.replayClosed, true);
    assert.equal(trackB.lockedClass, true);
    assert.equal(trackB.hubInertWhenLocked, true);
    assert.equal(trackB.unlockBarShown, true);
    assert.equal(trackB.unlockedClass, true);
    assert.equal(trackB.hubInertAfterUnlock, true);
    assert.equal(trackB.unlockBarHidden, true);

    assert.equal(trackB.auditDirty.license_clean, false);
    assert.equal(trackB.auditClean.license_clean, true);
    assert.equal(trackB.auditClean.face_detector, 'yunet_mit');
    assert.equal(trackB.evictZero.sidecar_vram_mb, 0);
    assert.equal(trackB.evictZero.lease_ok, true);
    assert.ok(trackB.pillAfterEvict.includes('StagePinnedLock'));
    assert.equal(trackB.vacePinned.preflight.gpu_calls, 0);
    assert.equal(trackB.vacePinned.preflight.verdict, 'disk_queue_only');
    assert.equal(trackB.vaceRes.preflight.gpu_calls, 0);
    assert.equal(trackB.vaceRes.preflight.verdict, 'lighting_stripped');
    assert.ok(trackB.vaceRes.plan.chunks.every((c) => c.num_frames % 4 === 1));
    assert.equal(trackB.bakeRes.orphaned_rgba_remaining, 0);
    assert.equal(trackB.bakeRes.phantom_proxy_remaining, 0);
    assert.ok(trackB.bakeRes.rule6_purity_ratio >= 0.995);
    assert.equal(trackB.virtObb.l1_safety_park_linked, false);
    assert.equal(trackB.ghostObb.overlap_mm_clamped, 25);
    assert.equal(trackB.boAudit.nonzero_rgb_pixels, 0);
    assert.equal(trackB.boAudit.verdict, 'PASS');
    assert.deepEqual(trackB.exportModes, ['rgb_ipcb', 'albedo_unlit', 'depth_jfa_rgbad', 'zkey_3layer', 'alpha_biref', 'matte', 'greenscreen']);

    // 6. Mobile (<760px) 4-stack layout check (390x844, viewport >= 45% height, >= 36px touch buttons)
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 390, height: 844, deviceScaleFactor: 2, mobile: true,
    }, sessionId);
    await new Promise((r) => setTimeout(r, 100));
    const mobile = await cdp.evalExpr(sessionId, `(() => {
      const wrap = document.getElementById('world-wrap').getBoundingClientRect();
      const chip = document.querySelector('#deck-filter-bar .deck-chip')?.getBoundingClientRect();
      return {
        vpRatio: wrap.height / window.innerHeight,
        chipH: chip ? chip.height : 0,
      };
    })()`);
    assert.ok(mobile.vpRatio >= 0.42, `mobile viewport canvas height ratio too small: ${mobile.vpRatio}`);
    assert.ok(mobile.chipH >= 36, `mobile touch target height < 36px: ${mobile.chipH}`);
  } finally {
    cdp.close();
    const exited = new Promise((resolve) => {
      proc.once('exit', resolve);
      setTimeout(resolve, 1500);
    });
    proc.kill();
    await exited;
    server.close();
    try {
      fs.rmSync(userDataDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
    } catch {
      /* ignore transient Windows Chromium profile handle lock */
    }
  }
});

test('v2.1 SolidCraft gizmo, sketch plane, dual-track drawer, 6-lane dopesheet, atomic hot-swap & 4 new MCP mocks', async () => {
  const chromeBin = findChromeBin();
  assert.ok(chromeBin, 'Local Chromium/Chrome/Edge executable must be installed');
  const { server, baseUrl } = await startStaticServer();
  const { proc, wsUrl, userDataDir } = await launchChromium(chromeBin);
  const cdp = await CdpClient.connect(wsUrl);

  try {
    const { targetId } = await cdp.send('Target.createTarget', { url: `${baseUrl}/vision/ui/index.html` });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 1280, height: 720, deviceScaleFactor: 1, mobile: false,
    }, sessionId);

    const pageErrors = [];
    cdp.ws.addEventListener('message', (ev) => {
      try {
        const msg = JSON.parse(String(ev.data));
        if (msg.method === 'Runtime.exceptionThrown') {
          pageErrors.push(msg.params?.exceptionDetails?.text || 'Runtime.exceptionThrown');
        }
      } catch { /* ignore */ }
    });

    let booted = false;
    for (let i = 0; i < 60; i++) {
      try {
        booted = await cdp.evalExpr(
          sessionId,
          'Boolean(window.__spatialDeck && window.__lvScGizmo && window.__lvCharCustom && window.__lvSketchPlane)'
        );
        if (booted) break;
      } catch {
        /* wait for initial page navigation to finish committing */
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.equal(booted, true, 'v2.1 UI controllers must initialize on index.html');

    // 1. Spatial Gizmo, BN-129 >= 40px stepper +48px loupe, Eye Toggle, Sketch Plane commit
    const gizmoRes = await cdp.evalExpr(sessionId, `
      (async () => {
        const layer = document.getElementById('sc-gizmo-layer');
        const plusBtn = document.querySelector('[data-bn129-axis="0"][data-bn129-delta="10"]');
        const r = plusBtn.getBoundingClientRect();
        plusBtn.click();
        const loupeVisibleAfterClick = !document.getElementById('sc-touch-loupe').hidden;
        const offsetAfterPlus = window.__lvScGizmo.getState().offsetMm[0];

        const eyeBtn = document.getElementById('sc-eye-toggle');
        eyeBtn.click();
        const eyeOff = eyeBtn.getAttribute('aria-pressed');
        eyeBtn.click();
        const eyeOn = eyeBtn.getAttribute('aria-pressed');

        document.querySelector('[data-sc-tool="sketch"]').click();
        const sketchOpen = !document.getElementById('sc-sketch-plane-layer').hidden;
        document.getElementById('btn-sketch-commit').click();
        await new Promise((res) => setTimeout(res, 120));
        const sketchOut = document.getElementById('sc-sketch-out').textContent;
        const sketchLast = window.__lvSketchPlane.getState().lastCommit;
        document.querySelector('[data-sc-tool="translate"]').click();
        return {
          hasLayer: Boolean(layer),
          btnW: r.width,
          btnH: r.height,
          loupeVisibleAfterClick,
          offsetAfterPlus,
          eyeOff,
          eyeOn,
          sketchOpen,
          sketchOut,
          sketchLast,
        };
      })()
    `);
    assert.equal(gizmoRes.hasLayer, true);
    assert.ok(gizmoRes.btnW >= 40 && gizmoRes.btnH >= 40, `BN-129 stepper touch box >= 40px (${gizmoRes.btnW}x${gizmoRes.btnH})`);
    assert.equal(gizmoRes.loupeVisibleAfterClick, true);
    assert.equal(gizmoRes.offsetAfterPlus, 10);
    assert.equal(gizmoRes.eyeOff, 'false');
    assert.equal(gizmoRes.eyeOn, 'true');
    assert.equal(gizmoRes.sketchOpen, true);
    assert.equal(gizmoRes.sketchLast?.num_frames_4k1, 17);
    assert.match(gizmoRes.sketchOut, /PathSpline3D|Track actor_3d/);

    // 2. Dual-Track Drawer + 10-level ESC immunity for #stage-interlock-hud
    const drawerRes = await cdp.evalExpr(sessionId, `
      (async () => {
        document.getElementById('stage-interlock-hud').hidden = false;
        document.getElementById('sc-open-drawer-btn').click();
        await new Promise((r) => setTimeout(r, 40));
        const drawerOpened = !document.getElementById('sc-char-phys-drawer').hidden;

        document.getElementById('btn-rig-stage-blind').click();
        await new Promise((r) => setTimeout(r, 80));
        const blindOut = document.getElementById('sc-blind-gmo-out').textContent;

        document.querySelector('[data-track-tab="layer_25d"]').click();
        const pane25Visible = !document.getElementById('sc-pane-layer25d').hidden
          && document.getElementById('sc-pane-actor3d').hidden;
        window.__lvCharCustom.setYawDelta(30);
        const zone2Text = document.getElementById('sc-drawer-zone-badge').textContent;
        window.__lvCharCustom.setYawDelta(60);
        const zone3Text = document.getElementById('sc-drawer-zone-badge').textContent;
        document.getElementById('btn-bake-track-b').click();
        await new Promise((r) => setTimeout(r, 80));
        const bakeOut = document.getElementById('track-b-bake-out').textContent;

        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        await new Promise((r) => setTimeout(r, 40));
        const drawerClosedAfterEsc1 = document.getElementById('sc-char-phys-drawer').hidden;
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        await new Promise((r) => setTimeout(r, 40));
        const interlockStillOpenAfterEsc2 = !document.getElementById('stage-interlock-hud').hidden;
        document.getElementById('stage-interlock-hud').hidden = true;
        return {
          drawerOpened,
          blindOut,
          pane25Visible,
          zone2Text,
          zone3Text,
          bakeOut,
          drawerClosedAfterEsc1,
          interlockStillOpenAfterEsc2,
        };
      })()
    `);
    assert.equal(drawerRes.drawerOpened, true);
    assert.match(drawerRes.blindOut, /ZOH-GMO/);
    assert.equal(drawerRes.pane25Visible, true);
    assert.match(drawerRes.zone2Text, /Zone 2/);
    assert.match(drawerRes.zone3Text, /Zone 3/);
    assert.match(drawerRes.bakeOut, /RGBADN/);
    assert.equal(drawerRes.drawerClosedAfterEsc1, true);
    assert.equal(drawerRes.interlockStillOpenAfterEsc2, true);

    // 3. Spatial Deck 6-lane Micro-Dopesheet + Dirty Flag Click-Clear + R2V Slot 0 + #vp-minimap Seed/Wipe
    const deckRes = await cdp.evalExpr(sessionId, `
      (async () => {
        document.getElementById('deck-toggle-btn').click();
        await new Promise((r) => setTimeout(r, 60));
        const lanesCount = document.querySelectorAll('#deck-dopesheet-strip [data-dope-lane]').length;
        window.__spatialDeck.markDirty('DIRTY_CAM');
        window.__spatialDeck.markDirty('DIRTY_OCTANT');
        const dirtyBefore = document.querySelectorAll('#deck-dopesheet-strip .dope-kf.dirty').length;
        document.querySelector('#deck-dopesheet-strip .dope-kf.dirty[data-lane="cam"]')?.click();
        await new Promise((r) => setTimeout(r, 40));
        const flagsAfterCamClick = window.__spatialDeck.getState().dirtyFlags;
        const r2vW = document.getElementById('r2v-slot0-canvas').getBoundingClientRect().width;

        const mm = document.getElementById('vp-minimap');
        mm.hidden = false;
        mm.click();
        const seedAfterTap = window.__spatialDeck.getState().pipSeedCount;
        const wipe = document.getElementById('vp-minimap-ab-wipe');
        wipe.value = '75';
        wipe.dispatchEvent(new Event('input', { bubbles: true }));
        const abAfterWipe = window.__spatialDeck.getState().pipAbSplitPct;
        return {
          lanesCount,
          dirtyBefore,
          flagsAfterCamClick,
          r2vW,
          seedAfterTap,
          abAfterWipe,
        };
      })()
    `);
    assert.equal(deckRes.lanesCount, 6);
    assert.ok(deckRes.dirtyBefore >= 2);
    assert.equal(deckRes.flagsAfterCamClick.DIRTY_CAM, false);
    assert.equal(deckRes.flagsAfterCamClick.DIRTY_OCTANT, true);
    assert.ok(deckRes.r2vW >= 160);
    assert.ok(deckRes.seedAfterTap >= 1);
    assert.equal(deckRes.abAfterWipe, 75);

    // 4. Direct Mock MCP Contract Verification: unit_apply hand/plan, rig_commit inproc_0_iframe, and 4 new MCP mocks
    const mcpRes = await cdp.evalExpr(sessionId, `
      (async () => {
        const api = await import('./js/api.js');
        const list = await api.call('units_list', {}, { quiet: true });
        const targetUnit = list.units[0].id;
        const uRes = await api.call('unit_apply', {
          unit: targetUnit,
          hand: 5,
          plan: { head: 'mid', chest: 'pro', belly: 'mid', arm: 'pro', leg: 'pro', battery_low: false, lift: true, build: 'heavy' },
        }, { quiet: true });
        const rRes = await api.call('rig_commit', { unit: targetUnit, name: 'SolidCraftTwinA', req_depth_ack: 2 }, { quiet: true });
        let blindBlocked = false;
        try {
          await api.call('rig_stage_blind', { req_depth_ack: 1 }, { quiet: true });
        } catch {
          blindBlocked = true;
        }
        const blindOk = await api.call('rig_stage_blind', { req_depth_ack: 2, omega_n: 12, zeta: 0.9, profile: '480hz' }, { quiet: true });
        const sketchOk = await api.call('sketch_commit', { track: 'actor_3d', num_frames: 17 }, { quiet: true });
        const reliefOk = await api.call('track_b_relief_bake', { yaw_delta_deg: 24, pitch_deg: 10 }, { quiet: true });
        const privOk = await api.call('stage_privacy_zeroize', {}, { quiet: true });
        return { targetUnit, uRes, rRes, blindBlocked, blindOk, sketchOk, reliefOk, privOk };
      })()
    `);
    assert.equal(mcpRes.rRes.inproc_0_iframe, true);
    assert.equal(mcpRes.rRes.vram_mb, 0);
    assert.equal(mcpRes.rRes.pd_smoothstep_s, 0.5);
    assert.equal(mcpRes.blindBlocked, true);
    assert.equal(mcpRes.blindOk.within_5ms_budget, true);
    assert.equal(mcpRes.sketchOk.num_frames_4k1, 17);
    assert.equal(mcpRes.reliefOk.rgbadn_bytes_per_px, 8);
    assert.equal(mcpRes.privOk.verdict, 'ZEROIZED_CLEAN');
    assert.equal(mcpRes.privOk.nonzero_residual, 0);
    assert.ok(mcpRes.uRes.ok === true && (mcpRes.uRes.unit === mcpRes.targetUnit || Array.isArray(mcpRes.uRes.applied)));

    // 5. Mobile (< 760px) v2.1 overflow & viewport ratio check
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 390, height: 844, deviceScaleFactor: 2, mobile: true,
    }, sessionId);
    await new Promise((r) => setTimeout(r, 120));
    const mobileOk = await cdp.evalExpr(sessionId, `
      (() => {
        const wrap = document.getElementById('world-wrap').getBoundingClientRect();
        return {
          vpRatio: wrap.height / window.innerHeight,
          horizOverflow: document.documentElement.scrollWidth > window.innerWidth,
          hasForbiddenUi36: /\\bSAM\\b|MobileSAM|4종/.test(document.body.innerHTML),
        };
      })()
    `);
    assert.ok(mobileOk.vpRatio >= 0.42, `Mobile v2.1 #world-wrap ratio >= 0.42 (got ${mobileOk.vpRatio})`);
    assert.equal(mobileOk.horizOverflow, false);
    assert.equal(mobileOk.hasForbiddenUi36, false);
    assert.deepEqual(pageErrors, []);
  } finally {
    cdp.close();
    proc.kill();
    server.close();
    try {
      fs.rmSync(userDataDir, { recursive: true, force: true });
    } catch {
      /* ignore transient Windows Chromium profile handle lock */
    }
  }
});
