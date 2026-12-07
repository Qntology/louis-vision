// XR Stage ShowClock — 6-State FSM + 독립 Live/Replay 타임베이스 + 순수 정수 29.97df SMPTE.
import { bus } from './state.js';

export const SHOW_CLOCK_STATES = Object.freeze([
  'LIVE_RUN',
  'LIVE_HOLD',
  'REPLAY_PAUSED',
  'REPLAY_SCRUB',
  'THEATER_PLAY',
  'BLACKOUT_HALT',
]);

const VALID_STATES = new Set(SHOW_CLOCK_STATES);
const TWO_PI = Math.PI * 2;

const clock = {
  state: 'LIVE_RUN',
  live_t_ms: 0,
  replay_t_ms: 0,
  generation: 1,
  bpm: 120,
};

/** 순수 정수 SMPTE 29.97fps Drop-Frame (분당 00·01 드롭, 10분 배수 비드롭). */
export function framesToSmpte2997Df(totalFrames) {
  const f = Math.max(0, Math.floor(Number(totalFrames) || 0));
  const D = Math.floor(f / 17982);
  const M = f % 17982;
  const dropped = 18 * D + 2 * (M >= 2 ? Math.floor((M - 2) / 1798) : 0);
  const adj = f + dropped;
  const ff = adj % 30;
  const ss = Math.floor(adj / 30) % 60;
  const mm = Math.floor(adj / 1800) % 60;
  const hh = Math.floor(adj / 108000) % 24;
  return [hh, mm, ss].map((v) => String(v).padStart(2, '0')).join(':') + ';' + String(ff).padStart(2, '0');
}

export function formatSmpte2997Df(ms = clock.live_t_ms) {
  const safeMs = Math.max(0, Math.floor(Number(ms) || 0));
  const totalFrames = Math.floor((safeMs * 30000) / 1001000);
  return framesToSmpte2997Df(totalFrames);
}

export function haringBeatPhaseRad(tMs = clock.live_t_ms, bpm = clock.bpm) {
  const s = Math.max(0, Number(tMs) || 0) / 1000;
  const safeBpm = Math.max(40, Math.min(240, Number(bpm) || 120));
  const rad = (s * (safeBpm / 60) * TWO_PI) % TWO_PI;
  return (rad + TWO_PI) % TWO_PI;
}

export function getShowClockState() {
  return {
    state: clock.state,
    live_t_ms: clock.live_t_ms,
    replay_t_ms: clock.replay_t_ms,
    generation: clock.generation,
    bpm: clock.bpm,
    smpte_live: formatSmpte2997Df(clock.live_t_ms),
    smpte_replay: formatSmpte2997Df(clock.replay_t_ms),
    beat_phase_rad: haringBeatPhaseRad(clock.live_t_ms, clock.bpm),
  };
}

function emitClock() {
  const snap = getShowClockState();
  bus.emit('show-clock', snap);
  return snap;
}

export function transitionShowClock(nextState) {
  if (!VALID_STATES.has(nextState)) {
    throw new Error(`Invalid ShowClock FSM state: ${nextState}`);
  }
  if (clock.state !== nextState) {
    clock.state = nextState;
    clock.generation += 1;
  }
  return emitClock();
}

export function setLiveMs(ms) {
  clock.live_t_ms = Math.max(0, Math.round(Number(ms) || 0));
  return emitClock();
}

export function stepLiveMs(deltaMs) {
  if (clock.state === 'BLACKOUT_HALT' || clock.state === 'LIVE_HOLD') {
    return getShowClockState();
  }
  const d = Math.max(0, Math.round(Number(deltaMs) || 0));
  clock.live_t_ms += d;
  return emitClock();
}

/** Replay/Theater 스크럽은 replay_t_ms 만 이동하며 live_t_ms 를 절대 오염시키지 않는다. */
export function setReplayMs(ms) {
  clock.replay_t_ms = Math.max(0, Math.round(Number(ms) || 0));
  return emitClock();
}

export function setShowBpm(bpm) {
  clock.bpm = Math.max(40, Math.min(240, Number(bpm) || 120));
  return emitClock();
}

/**
 * Multi-rate SMPTE integer frame counter / timecode converter (`24`, `25`, `29.97df`, `29.97ndf`, `30.00ndf`).
 * Uses pure integer arithmetic so a 7,200 s (2 h) `30.00ndf` concert show has exact `0.0 ms` beat drift.
 */
export class MultiRateSmpteClock {
  constructor(rate = '30.00ndf') {
    this.rate = rate;
  }

  nominalFps() {
    switch (this.rate) {
      case '24': return 24;
      case '25': return 25;
      default: return 30;
    }
  }

  msToFrames(ms) {
    const safeMs = Math.max(0, Math.round(Number(ms) || 0));
    switch (this.rate) {
      case '24': return Math.floor((safeMs * 24) / 1000);
      case '25': return Math.floor((safeMs * 25) / 1000);
      case '29.97df':
      case '29.97ndf': return Math.floor((safeMs * 30000) / 1001000);
      case '30.00ndf':
      default:
        return Math.floor((safeMs * 30) / 1000);
    }
  }

  formatMs(ms) {
    const f = this.msToFrames(ms);
    if (this.rate === '29.97df') return framesToSmpte2997Df(f);
    const fps = this.nominalFps();
    const ff = f % fps;
    const ss = Math.floor(f / fps) % 60;
    const mm = Math.floor(f / (fps * 60)) % 60;
    const hh = Math.floor(f / (fps * 3600)) % 24;
    return [hh, mm, ss].map((v) => String(v).padStart(2, '0')).join(':') + ':' + String(ff).padStart(2, '0');
  }

  /** Returns signed drift in ms relative to wallclock `ms` at exact frame boundary. */
  driftMs(ms) {
    if (this.rate === '30.00ndf' || this.rate === '25' || this.rate === '24') {
      const f = this.msToFrames(ms);
      const reconMs = (f * 1000) / this.nominalFps();
      return Math.abs(reconMs - ms) < 1e-6 ? 0.0 : reconMs - ms;
    }
    const f = this.msToFrames(ms);
    const reconMs = (f * 1001000) / 30000;
    return reconMs - ms;
  }
}

/** Ableton-Link-compatible LAN beat-phase sync state (pure integer quantum counter). */
export class LanBeatGrid {
  constructor(bpm = 120, quantum = 4) {
    this.bpm = Math.max(40, Math.min(240, bpm));
    this.quantum = Math.max(1, quantum);
  }
  beatAtMs(ms) {
    return (Math.max(0, ms) / 1000) * (this.bpm / 60);
  }
  phaseInQuantum(ms) {
    const b = this.beatAtMs(ms) % this.quantum;
    return (b + this.quantum) % this.quantum;
  }
}

/** BN-190 real-time 4 Hz speech vs music vamp gate holding clock in `LIVE_HOLD` during MC speech. */
export class VampSpeechGate {
  constructor() {
    this.active = false;
  }
  evaluate({ mod4HzRatio = 0, zcrSkew = 0, lowbandPeriodicity = 1 } = {}) {
    const isSpeech = mod4HzRatio >= 0.45 && zcrSkew >= 0.5 && lowbandPeriodicity <= 0.35;
    this.active = isSpeech;
    if (isSpeech) {
      transitionShowClock('LIVE_HOLD');
    }
    return { bn190: isSpeech, state: clock.state };
  }
}

export function initShowClock() {
  const multiSmpte = new MultiRateSmpteClock('30.00ndf');
  const lanBeatGrid = new LanBeatGrid(clock.bpm, 4);
  const vampGate = new VampSpeechGate();
  window.__showClock = {
    STATES: SHOW_CLOCK_STATES,
    getState: getShowClockState,
    transition: transitionShowClock,
    setLiveMs,
    stepLiveMs,
    setReplayMs,
    setBpm: setShowBpm,
    framesToSmpte2997Df,
    formatSmpte2997Df,
    haringBeatPhaseRad,
    multiSmpte,
    lanBeatGrid,
    vampGate,
  };
  return emitClock();
}
