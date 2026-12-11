// vision-sandbox v1.8 — 2-Axis Spatial Deck controller:
// - State A (collapsed canvas-only) / State B (deck + PiP minimap) / State C (Master Theater)
// - 12px vector-angle 2-axis scroll lock (vertical slices vs horizontal slide cards)
// - Layer filter chips (all | cam | actor | light | set)
// - Default 2 cards/slice + right-append [➕] ghost card with budget delta
// - Slice [✕] mute, Shift+[✕] delete, Ctrl+Z undo, [✂ 분할 (S)] split, slice_unit_s re-slicing
// - Slice k -> k+1 state inheritance & polymorphic command-bar focus binding
import { call } from './api.js';
import { bus, state } from './state.js';
import { $, clear, el } from './util.js';
import { closePanel, openPanel } from './overlays.js';
import { renderDeckCard } from './deck-cards.js';

const LOCK_PX = 12;
const FILTER_CHIPS = [
  ['all', '전체'],
  ['cam', '카메라'],
  ['actor', '배우·유닛'],
  ['light', '조명·DMX'],
  ['set', '무대·세트'],
];
const NEXT_CARD_KINDS = ['light', 'set', 'cam', 'actor'];
const DOPESHEET_LANES = [
  { id: 'path', label: 'Path', color: '#38bdf8' },
  { id: 'pose', label: 'Pose', color: '#ffd600' },
  { id: 'expr', label: 'Expr', color: '#ff4880' },
  { id: 'light', label: 'Light', color: '#a78bfa' },
  { id: 'cam', label: 'Cam', color: '#5fb98c' },
  { id: 'relief25d', label: 'Relief2.5D', color: '#fb923c' },
];

let nextSliceSeq = 1;
let nextCardSeq = 1;

function makeCard(kind, idx, inheritFrom = null, slot = 0) {
  const id = `card_${nextCardSeq++}`;
  const slotNum = slot + 1;
  if (kind === 'cam') {
    const camIds = ['cam_foh_01', 'cam_stage_l02', 'cam_overhead_03', 'cam_jib_04'];
    return {
      id, kind, title: slot === 0 ? `FOH 캠 #${idx + 1}` : `측면 캠 ${slotNum} (#${idx + 1})`, subtitle: '채택 카메라 · 마스크 · Cycles',
      adopted_cam_id: inheritFrom?.adopted_cam_id ?? camIds[slot % camIds.length],
      frame_idx: 0, target_samples: 16, completed_passes: 0, baked_samples: 0,
      mask_fg_px: 0, stereo_valid_ratio: 0.92, optical_warning: false,
      drawerOpen: false, rev: 0,
    };
  }
  if (kind === 'actor') {
    const wallets = [
      '0x742d35cc6634c0532925a3b844bc454e4438f44e',
      '0x91ab44de2180c0441122a3b844bc454e9911cc22',
    ];
    const bodyColors = [[255, 196, 0], [0, 210, 255]];
    return {
      id, kind, title: `해링 아바타 ${slotNum} (#${idx + 1})`, subtitle: 'Rule 6 순도 ≥ 99.5% · BPM 모티프',
      actor_id: `HARING-S${idx + 1}-${slotNum}`,
      wallet: inheritFrom?.wallet ?? wallets[slot % wallets.length],
      bpm: inheritFrom?.bpm ?? 124,
      motif: inheritFrom?.motif ?? (slot === 0 ? 'groove_wave' : 'sync_step'),
      head_prop: inheritFrom?.head_prop ?? (slot === 0 ? 'none' : 'crown'),
      body_rgb: inheritFrom?.body_rgb ?? bodyColors[slot % bodyColors.length],
      drawerOpen: false, rev: 0,
    };
  }
  if (kind === 'light') {
    return {
      id, kind, title: slot === 0 ? `키 DMX 조명 #${idx + 1}` : `백라이트 DMX ${slotNum} (#${idx + 1})`, subtitle: '16-bit 디머 · U64 파이로 격리',
      dmx_dimmer_u16: inheritFrom?.dmx_dimmer_u16 ?? (slot === 0 ? 52428 : 39321),
      pyro_universe: 64, laser_in_frustum: false, robospot: slot === 0, blackout: false,
      drawerOpen: false, rev: 0,
    };
  }
  return {
    id, kind: 'set', title: slot === 0 ? `메인 리프트 #${idx + 1}` : `턴테이블 기구 ${slotNum} (#${idx + 1})`, subtitle: 'SolidCraft 리프트 · 턴테이블 · OBB',
    lift_m: inheritFrom?.lift_m ?? (slot === 0 ? 0.8 : 0.0),
    turntable_rad: inheritFrom?.turntable_rad ?? (slot === 0 ? 0.0 : 0.35),
    show_obb: true,
    drawerOpen: false, rev: 0,
  };
}

function makeSlice(idx, unitS, prevSlice = null) {
  // v1.8 Track Parity: seed 2 default cards across all 4 tracks (cam, actor, light, set)
  // so every layer filter chip opens with 2 baseline cards + right-append [➕] ghost card.
  const findPrevSlot = (k, slot) => {
    const matches = prevSlice?.cards?.filter((c) => c.kind === k) ?? [];
    return matches[slot] ?? matches[0] ?? null;
  };
  const cards = [];
  for (const kind of ['cam', 'actor', 'light', 'set']) {
    cards.push(makeCard(kind, idx, findPrevSlot(kind, 0), 0));
    cards.push(makeCard(kind, idx, findPrevSlot(kind, 1), 1));
  }
  const camCard = cards[0];
  return {
    id: `slice_${nextSliceSeq++}`,
    idx,
    unit_s: unitS,
    t_start_s: idx * unitS,
    t_end_s: (idx + 1) * unitS,
    adopted_cam_id: camCard.adopted_cam_id,
    muted: false,
    inherited: !!prevSlice,
    cards,
  };
}

const deck = {
  state: 'collapsed', // 'collapsed' (State A) | 'expanded' (State B) | 'theater' (State C)
  filter: 'all',
  sliceUnitS: 10,
  activeSliceIdx: 0,
  focusedCardId: null,
  playheadS: 0,
  slices: [],
  undoStack: [],
  gestureLock: null, // 'h' | 'v' | null
  dirtyFlags: {
    DIRTY_UPSTREAM: false,
    DIRTY_CAM: false,
    DIRTY_OCTANT: false,
  },
  pipSeedCount: 0,
  pipAbSplitPct: 50,
};

function reindexSlices() {
  deck.slices.forEach((s, i) => {
    s.idx = i;
    s.unit_s = deck.sliceUnitS;
    s.t_start_s = i * deck.sliceUnitS;
    s.t_end_s = (i + 1) * deck.sliceUnitS;
  });
  if (deck.activeSliceIdx >= deck.slices.length) {
    deck.activeSliceIdx = Math.max(0, deck.slices.length - 1);
  }
}

function pushUndo() {
  const snap = JSON.stringify({
    slices: deck.slices,
    activeSliceIdx: deck.activeSliceIdx,
    sliceUnitS: deck.sliceUnitS,
    focusedCardId: deck.focusedCardId,
  });
  deck.undoStack.push(snap);
  if (deck.undoStack.length > 30) deck.undoStack.shift();
}

export function undoDeckAction() {
  const snap = deck.undoStack.pop();
  if (!snap) return false;
  const parsed = JSON.parse(snap);
  deck.slices = parsed.slices;
  deck.activeSliceIdx = parsed.activeSliceIdx;
  deck.sliceUnitS = parsed.sliceUnitS;
  deck.focusedCardId = parsed.focusedCardId;
  reindexSlices();
  syncDeckFocus();
  renderDeck();
  return true;
}

function estimateBudget() {
  let cards = 0;
  for (const s of deck.slices) if (!s.muted) cards += s.cards.length;
  return { vramMb: 42 + cards * 18, frameMs: Number((1.4 + cards * 0.45).toFixed(1)) };
}

function activeSlice() {
  return deck.slices[deck.activeSliceIdx] ?? deck.slices[0] ?? null;
}

function syncDeckFocus() {
  const sl = activeSlice();
  const card = sl?.cards?.find((c) => c.id === deck.focusedCardId) ?? null;
  if (card && deck.state === 'expanded') {
    state.deckFocus = { kind: card.kind, sliceIdx: sl.idx, cardId: card.id, card, slice: sl };
  } else {
    state.deckFocus = null;
  }
  bus.emit('deck-focus', state.deckFocus);
}

export function setDeckState(nextState) {
  const prev = deck.state;
  deck.state = nextState;
  document.body.dataset.deckState = nextState;
  const panel = $('spatial-deck');
  if (panel) {
    if (nextState === 'expanded') openPanel('spatial-deck');
    else closePanel('spatial-deck');
  }
  const toggleBtn = $('deck-toggle-btn');
  if (toggleBtn) toggleBtn.setAttribute('aria-expanded', String(nextState === 'expanded'));

  // State B shows PiP minimap even in top view; State A/C restores normal toggle behavior
  const minimap = $('vp-minimap');
  if (minimap) {
    if (nextState === 'expanded') minimap.hidden = false;
    else if (prev === 'expanded') minimap.hidden = !state.toggles.path || $('view-select')?.value === 'top';
  }
  syncDeckFocus();
  bus.emit('deck-state', { state: nextState, playheadS: deck.playheadS, slices: deck.slices });
  renderDeck();
}

export function setDeckFilter(kind) {
  deck.filter = FILTER_CHIPS.some(([k]) => k === kind) ? kind : 'all';
  renderDeck();
}

export function setSliceUnitS(unitS) {
  const clamped = Math.max(1, Math.min(60, Number(unitS) || 10));
  if (clamped === deck.sliceUnitS) return;
  pushUndo();
  deck.sliceUnitS = clamped;
  reindexSlices();
  renderDeck();
}

export function splitActiveSlice() {
  const cur = activeSlice();
  if (!cur) return null;
  pushUndo();
  const clone = makeSlice(cur.idx + 1, deck.sliceUnitS, cur);
  // Inherit any user-added cards beyond the 8 default track cards (4 tracks × 2) as well.
  for (const extra of cur.cards.slice(8)) {
    const slot = clone.cards.filter((c) => c.kind === extra.kind).length;
    clone.cards.push(makeCard(extra.kind, cur.idx + 1, extra, slot));
  }
  deck.slices.splice(cur.idx + 1, 0, clone);
  deck.activeSliceIdx = cur.idx + 1;
  reindexSlices();
  syncDeckFocus();
  renderDeck();
  return clone;
}

export function addCardToActiveSlice(explicitKind = null) {
  const cur = activeSlice();
  if (!cur) return null;
  pushUndo();
  const kind = explicitKind
    || (deck.filter !== 'all' ? deck.filter : NEXT_CARD_KINDS[cur.cards.length % NEXT_CARD_KINDS.length]);
  const slot = cur.cards.filter((c) => c.kind === kind).length;
  const card = makeCard(kind, cur.idx, null, slot);
  cur.cards.push(card);
  deck.focusedCardId = card.id;
  syncDeckFocus();
  renderDeck();
  return card;
}

export function toggleMuteOrDeleteSlice(sliceIdx, hardDelete = false) {
  if (sliceIdx < 0 || sliceIdx >= deck.slices.length) return;
  pushUndo();
  if (hardDelete) {
    if (deck.slices.length <= 1) return; // keep at least 1 slice
    deck.slices.splice(sliceIdx, 1);
    reindexSlices();
  } else {
    deck.slices[sliceIdx].muted = !deck.slices[sliceIdx].muted;
  }
  syncDeckFocus();
  renderDeck();
}

export function setPlayheadS(sec) {
  const totalS = Math.max(deck.sliceUnitS, deck.slices.length * deck.sliceUnitS);
  deck.playheadS = Math.max(0, Math.min(totalS, Number(sec) || 0));
  const targetIdx = Math.min(deck.slices.length - 1, Math.floor(deck.playheadS / deck.sliceUnitS));
  if (targetIdx >= 0 && targetIdx !== deck.activeSliceIdx) {
    deck.activeSliceIdx = targetIdx;
    syncDeckFocus();
  }
  const scrubber = $('master-scrubber');
  if (scrubber) {
    scrubber.max = String(totalS);
    scrubber.value = String(deck.playheadS);
  }
  const readout = $('deck-time-readout');
  if (readout) readout.textContent = `${deck.playheadS.toFixed(1)}s / ${totalS.toFixed(0)}s`;
  bus.emit('deck-playhead', { playheadS: deck.playheadS, totalS, activeSliceIdx: deck.activeSliceIdx });
}

export function resolveTwoAxisGesture(dx, dy) {
  if (Math.hypot(dx, dy) < LOCK_PX) return null;
  return Math.abs(dx) >= Math.abs(dy) ? 'h' : 'v';
}

function wireTwoAxisScrollLock(vScroll, hTrack) {
  let startX = 0;
  let startY = 0;
  let tracking = false;
  let lock = null;
  const onDown = (e) => {
    startX = e.clientX;
    startY = e.clientY;
    tracking = true;
    lock = null;
    deck.gestureLock = null;
  };
  const onMove = (e) => {
    if (!tracking) return;
    const dx = e.clientX - startX;
    const dy = e.clientY - startY;
    if (!lock) {
      lock = resolveTwoAxisGesture(dx, dy);
      deck.gestureLock = lock;
    }
    if (lock === 'h' && hTrack) {
      hTrack.scrollLeft -= (e.movementX || 0);
    } else if (lock === 'v' && vScroll) {
      vScroll.scrollTop -= (e.movementY || 0);
    }
  };
  const onUp = () => { tracking = false; };
  for (const elTarget of [vScroll, hTrack]) {
    if (!elTarget) continue;
    elTarget.addEventListener('pointerdown', onDown);
    elTarget.addEventListener('pointermove', onMove);
    elTarget.addEventListener('pointerup', onUp);
    elTarget.addEventListener('pointercancel', onUp);
  }
}

export function renderDeck() {
  const filterBar = $('deck-filter-bar');
  const vScroll = $('slice-v-scroll');
  const hTrack = $('slide-h-track');
  if (!filterBar || !vScroll || !hTrack) return;

  // 1. Filter chips
  clear(filterBar);
  for (const [key, label] of FILTER_CHIPS) {
    filterBar.append(el('button', {
      type: 'button',
      class: `deck-chip${deck.filter === key ? ' active' : ''}`,
      ariaPressed: String(deck.filter === key),
      dataset: { filter: key },
      text: label,
      on: { click: () => setDeckFilter(key) },
    }));
  }

  // Budget readout
  const b = estimateBudget();
  const budgetEl = $('deck-budget-pill');
  if (budgetEl) budgetEl.textContent = `${b.vramMb} MB · ${b.frameMs} ms`;
  const unitSel = $('deck-slice-unit');
  if (unitSel) unitSel.value = String(deck.sliceUnitS);
  const undoBtn = $('deck-undo-btn');
  if (undoBtn) undoBtn.disabled = deck.undoStack.length === 0;

  // 2. Vertical slice scroller
  clear(vScroll);
  for (const s of deck.slices) {
    const active = s.idx === deck.activeSliceIdx;
    const row = el('div', {
      class: `slice-row${active ? ' active' : ''}${s.muted ? ' muted' : ''}`,
      dataset: { sliceIdx: String(s.idx) },
    },
      el('button', {
        type: 'button',
        class: 'slice-row-main',
        on: {
          click: () => {
            deck.activeSliceIdx = s.idx;
            setPlayheadS(s.t_start_s);
            syncDeckFocus();
            renderDeck();
          },
        },
      },
        el('span', { class: 'slice-row-title', text: `Slice ${s.idx + 1} (${s.t_start_s}–${s.t_end_s}s)` }),
        el('span', { class: 'slice-row-meta', text: `${s.cards.length}카드${s.muted ? ' · 음소거' : s.inherited ? ' · 상속' : ''}` }),
      ),
      el('button', {
        type: 'button',
        class: 'slice-row-mute',
        title: '클릭: 슬라이스 음소거 / Shift+클릭: 슬라이스 삭제 (Ctrl+Z 복구)',
        ariaLabel: `Slice ${s.idx + 1} 음소거 또는 삭제`,
        text: '✕',
        on: {
          click: (e) => {
            e.stopPropagation();
            toggleMuteOrDeleteSlice(s.idx, e.shiftKey);
          },
        },
      }),
    );
    vScroll.append(row);
  }

  // 3. Horizontal slide cards + right-append [➕] ghost card
  clear(hTrack);
  const cur = activeSlice();
  if (cur) {
    const visibleCards = deck.filter === 'all'
      ? cur.cards
      : cur.cards.filter((c) => c.kind === deck.filter);
    for (const card of visibleCards) {
      hTrack.append(renderDeckCard(card, cur, {
        focused: card.id === deck.focusedCardId,
        onFocus: (c) => {
          deck.focusedCardId = deck.focusedCardId === c.id ? null : c.id;
          syncDeckFocus();
          renderDeck();
        },
        onToggleDrawer: (c) => {
          c.drawerOpen = !c.drawerOpen;
          deck.focusedCardId = c.id;
          syncDeckFocus();
          renderDeck();
        },
        onMutate: () => renderDeck(),
      }));
    }
    hTrack.append(el('button', {
      type: 'button',
      class: 'deck-ghost-card',
      id: 'deck-ghost-add',
      title: '슬라이드에 카드 추가',
      on: { click: () => addCardToActiveSlice() },
    },
      el('span', { text: '➕ 카드 추가' }),
      el('span', { class: 'deck-ghost-delta', text: '+18 MB · +0.45 ms' }),
    ));
  }

  // 4. Master scrubber bounds
  const totalS = Math.max(deck.sliceUnitS, deck.slices.length * deck.sliceUnitS);
  const scrubber = $('master-scrubber');
  if (scrubber) {
    scrubber.max = String(totalS);
    scrubber.value = String(Math.min(deck.playheadS, totalS));
  }
  const readout = $('deck-time-readout');
  if (readout) readout.textContent = `${deck.playheadS.toFixed(1)}s / ${totalS.toFixed(0)}s`;

  // 5. 6-Lane Micro-Dopesheet (#deck-dopesheet-strip) + Selective Dirty Flags
  const dopeHost = $('deck-dopesheet-strip');
  if (dopeHost) {
    clear(dopeHost);
    const total = Math.max(1, deck.slices.length);
    for (const lane of DOPESHEET_LANES) {
      const cells = [];
      for (let k = 0; k < total; k++) {
        const s = deck.slices[k];
        const dirtyTag = (lane.id === 'cam' && deck.dirtyFlags.DIRTY_CAM)
          ? '!DIRTY_CAM'
          : (lane.id === 'relief25d' && deck.dirtyFlags.DIRTY_OCTANT)
            ? '!DIRTY_OCTANT'
            : (k === deck.activeSliceIdx && deck.dirtyFlags.DIRTY_UPSTREAM)
              ? '!DIRTY_UPSTREAM'
              : '';
        cells.push(el('span', {
          class: `dope-kf${k === deck.activeSliceIdx ? ' active' : ''}${dirtyTag ? ' dirty' : ''}`,
          dataset: { lane: lane.id, sliceIdx: String(k) },
          style: `border-color:${lane.color};`,
          title: `${lane.label} S${k + 1} (${s.t_start_s}s)${dirtyTag ? ' · ' + dirtyTag : ''}`,
          text: dirtyTag || `K${k + 1}`,
          on: {
            click: () => {
              deck.activeSliceIdx = k;
              setPlayheadS(s.t_start_s);
              if (lane.id === 'cam') deck.dirtyFlags.DIRTY_CAM = false;
              else if (lane.id === 'relief25d') deck.dirtyFlags.DIRTY_OCTANT = false;
              else deck.dirtyFlags.DIRTY_UPSTREAM = false;
              renderDeck();
            },
          },
        }));
      }
      dopeHost.append(el('div', { class: 'dope-lane-row', dataset: { dopeLane: lane.id } },
        el('span', { class: 'dope-lane-lbl', style: `color:${lane.color}`, text: lane.label }),
        el('div', { class: 'dope-lane-cells' }, ...cells),
      ));
    }
  }

  // 6. R2V Slot 0 4-View Albedo-Unlit Turnaround + 40 deg Crease Canvas (#r2v-slot0-canvas)
  const r2vCanvas = $('r2v-slot0-canvas');
  if (r2vCanvas) {
    const rctx = r2vCanvas.getContext('2d');
    if (rctx) {
      const rw = r2vCanvas.width;
      const rh = r2vCanvas.height;
      rctx.fillStyle = '#0d1320';
      rctx.fillRect(0, 0, rw, rh);
      const pw = rw / 4;
      const angles = [
        { deg: 0, label: '0°' },
        { deg: 45, label: '45°' },
        { deg: 90, label: '90°' },
        { deg: 180, label: '180°' },
      ];
      const act = cur?.cards?.find((c) => c.kind === 'actor');
      const rgb = act?.body_rgb ?? [21, 167, 255];
      const fillCss = `rgb(${rgb[0]},${rgb[1]},${rgb[2]})`;
      for (let i = 0; i < 4; i++) {
        const vx = i * pw + pw * 0.5;
        const rad = (angles[i].deg * Math.PI) / 180;
        const cosA = Math.cos(rad);
        const sinA = Math.sin(rad);
        const shW = Math.max(2.5, Math.abs(cosA) * (pw * 0.24));
        const depthOff = sinA * (pw * 0.14);
        const headY = rh * 0.24;
        const neckY = rh * 0.34;
        const hipY = rh * 0.58;
        const footY = rh * 0.80;
        const segs = [
          [[vx, neckY], [vx, hipY]],
          [[vx - shW, neckY + 2], [vx - shW * 1.4 - depthOff * 0.4, neckY + rh * 0.16]],
          [[vx + shW, neckY + 2], [vx + shW * 1.4 + depthOff * 0.4, neckY + rh * 0.16]],
          [[vx - shW * 0.55, hipY], [vx - shW * 0.7 - depthOff * 0.3, footY]],
          [[vx + shW * 0.55, hipY], [vx + shW * 0.7 + depthOff * 0.3, footY]],
        ];
        rctx.lineCap = 'round';
        rctx.lineJoin = 'round';
        rctx.strokeStyle = '#000000';
        rctx.lineWidth = 7;
        for (const [p0, p1] of segs) {
          rctx.beginPath();
          rctx.moveTo(p0[0], p0[1]);
          rctx.lineTo(p1[0], p1[1]);
          rctx.stroke();
        }
        rctx.fillStyle = '#000000';
        rctx.beginPath();
        rctx.arc(vx + depthOff * 0.12, headY, 5.5, 0, Math.PI * 2);
        rctx.fill();

        rctx.strokeStyle = fillCss;
        rctx.fillStyle = fillCss;
        rctx.lineWidth = 4;
        for (const [p0, p1] of segs) {
          rctx.beginPath();
          rctx.moveTo(p0[0], p0[1]);
          rctx.lineTo(p1[0], p1[1]);
          rctx.stroke();
        }
        rctx.beginPath();
        rctx.arc(vx + depthOff * 0.12, headY, 3.6, 0, Math.PI * 2);
        rctx.fill();

        // 40 deg crease guide ticks at shoulder seam
        rctx.strokeStyle = 'rgba(248, 250, 252, 0.55)';
        rctx.lineWidth = 1;
        const c40 = Math.cos((40 * Math.PI) / 180) * 5;
        const s40 = Math.sin((40 * Math.PI) / 180) * 5;
        rctx.beginPath();
        rctx.moveTo(vx + shW + 2, neckY);
        rctx.lineTo(vx + shW + 2 + c40, neckY - s40);
        rctx.stroke();

        rctx.fillStyle = '#e2e8f0';
        rctx.font = '8px monospace';
        rctx.fillText(angles[i].label, i * pw + 3, rh - 3);
      }
    }
  }
}

const LOCK_INERT_SELECTORS = ['#world-wrap', '#spatial-deck', '#hub', '.corner-tl', '.corner-tr'];

export function setWirelessCamLock(enabled) {
  const lockOn = !!enabled;
  document.body.classList.toggle('wireless-cam-lock', lockOn);
  for (const sel of LOCK_INERT_SELECTORS) {
    const node = document.querySelector(sel);
    if (node) node.inert = lockOn;
  }
  const unlockBar = $('wireless-cam-unlock-bar');
  if (unlockBar) unlockBar.hidden = !lockOn;
  const btn = $('deck-cam-lock-btn');
  if (btn) btn.setAttribute('aria-pressed', String(lockOn));
  return lockOn;
}

export function initSpatialDeck() {
  if (!$('spatial-deck')) return;
  // Seed initial 2 slices (20s total, 2 cards each by default, Slice 2 inherits Slice 1)
  const s0 = makeSlice(0, deck.sliceUnitS, null);
  const s1 = makeSlice(1, deck.sliceUnitS, s0);
  deck.slices = [s0, s1];
  reindexSlices();

  $('deck-toggle-btn')?.addEventListener('click', () => {
    setDeckState(deck.state === 'expanded' ? 'collapsed' : 'expanded');
  });
  $('deck-drag-handle')?.addEventListener('click', () => {
    setDeckState(deck.state === 'expanded' ? 'collapsed' : 'expanded');
  });
  $('deck-slice-unit')?.addEventListener('change', (e) => setSliceUnitS(e.target.value));
  $('deck-split-btn')?.addEventListener('click', () => splitActiveSlice());
  $('deck-undo-btn')?.addEventListener('click', () => undoDeckAction());
  $('master-scrubber')?.addEventListener('input', (e) => setPlayheadS(e.target.value));
  $('deck-cam-lock-btn')?.addEventListener('click', () => {
    setWirelessCamLock(!document.body.classList.contains('wireless-cam-lock'));
  });
  $('wireless-cam-unlock-btn')?.addEventListener('click', () => setWirelessCamLock(false));

  // Sync when overlays.js closes spatial-deck via ESC
  bus.on('panel', ({ id, open }) => {
    if (id === 'spatial-deck' && !open && deck.state === 'expanded') {
      deck.state = 'collapsed';
      document.body.dataset.deckState = 'collapsed';
      $('deck-toggle-btn')?.setAttribute('aria-expanded', 'false');
      syncDeckFocus();
    }
  });

  // Keyboard shortcuts: Ctrl+Z undo, S split when deck expanded and not typing; Escape exits OLED touch-lock
  document.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && document.body.classList.contains('wireless-cam-lock')) {
      e.preventDefault();
      setWirelessCamLock(false);
      return;
    }
    if (deck.state !== 'expanded') return;
    const tag = document.activeElement?.tagName;
    const typing = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !typing) {
      e.preventDefault();
      undoDeckAction();
    } else if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === 's' && !typing) {
      e.preventDefault();
      splitActiveSlice();
    }
  });

  wireTwoAxisScrollLock($('slice-v-scroll'), $('slide-h-track'));

  // State B Direct Seed-Tapping on #vp-minimap + A/B Wipe slider
  $('vp-minimap')?.addEventListener('click', (e) => {
    if (deck.state !== 'expanded' || e.target.closest?.('.mm-ab-row')) return;
    deck.pipSeedCount += 1;
    const minimapEl = $('vp-minimap');
    const r = minimapEl?.getBoundingClientRect?.() || { left: 0, top: 0, width: 64, height: 64 };
    const sx = Math.max(0, Math.min(63, Math.round(((e.clientX - r.left) / Math.max(1, r.width)) * 64)));
    const sy = Math.max(0, Math.min(63, Math.round(((e.clientY - r.top) / Math.max(1, r.height)) * 64)));
    const tag = $('vp-minimap-seed-tag');
    if (tag) tag.textContent = `Seed ×${deck.pipSeedCount} (BiRef)`;
    void call('stage_mask_apply', {
      slice_idx: deck.activeSliceIdx,
      width: 64,
      height: 64,
      points: [{ x: sx, y: sy, positive: !e.shiftKey }],
    }, { quiet: true })
      .then((res) => {
        if (tag && res?.foreground_pixels != null) {
          tag.textContent = `Seed ×${deck.pipSeedCount} · fg ${res.foreground_pixels}px (BiRef)`;
        }
      })
      .catch(() => {});
  });
  $('vp-minimap-ab-wipe')?.addEventListener('input', (e) => {
    deck.pipAbSplitPct = Number(e.target.value) || 50;
    const minimapEl = $('vp-minimap');
    if (minimapEl) {
      minimapEl.dataset.abWipePct = String(deck.pipAbSplitPct);
      minimapEl.style.setProperty('--ab-wipe-pct', `${deck.pipAbSplitPct}%`);
    }
    const tag = $('vp-minimap-seed-tag');
    if (tag) tag.textContent = `A/B ${deck.pipAbSplitPct}% · Seed ×${deck.pipSeedCount}`;
  });

  bus.on('sc-sketch-committed', () => {
    deck.dirtyFlags.DIRTY_UPSTREAM = true;
    renderDeck();
  });
  bus.on('track-b-baked', () => {
    deck.dirtyFlags.DIRTY_OCTANT = false;
    renderDeck();
  });

  document.body.dataset.deckState = 'collapsed';
  renderDeck();

  window.__spatialDeck = {
    getState: () => ({
      state: deck.state,
      filter: deck.filter,
      sliceUnitS: deck.sliceUnitS,
      activeSliceIdx: deck.activeSliceIdx,
      focusedCardId: deck.focusedCardId,
      playheadS: deck.playheadS,
      gestureLock: deck.gestureLock,
      undoDepth: deck.undoStack.length,
      wirelessCamLock: document.body.classList.contains('wireless-cam-lock'),
      dopesheetLanes: DOPESHEET_LANES.map((l) => l.id),
      dirtyFlags: { ...deck.dirtyFlags },
      pipSeedCount: deck.pipSeedCount,
      pipAbSplitPct: deck.pipAbSplitPct,
      slices: deck.slices.map((s) => ({
        id: s.id, idx: s.idx, t_start_s: s.t_start_s, t_end_s: s.t_end_s,
        muted: s.muted, inherited: s.inherited,
        cards: s.cards.map((c) => ({ id: c.id, kind: c.kind, drawerOpen: c.drawerOpen, last_summary: c.last_summary })),
      })),
    }),
    markDirty: (flag) => {
      if (Object.hasOwn(deck.dirtyFlags, flag)) {
        deck.dirtyFlags[flag] = true;
        renderDeck();
      }
    },
    setDeckState,
    setDeckFilter,
    setSliceUnitS,
    splitActiveSlice,
    addCardToActiveSlice,
    toggleMuteOrDeleteSlice,
    undoDeckAction,
    setPlayheadS,
    setWirelessCamLock,
    resolveTwoAxisGesture,
    renderDeck,
  };
}
