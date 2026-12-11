// Zero-NPM Dual-Track Character / Physics / Track-B Relief Inspector Drawer (#sc-char-phys-drawer).
import { call } from './api.js';
import { bus } from './state.js';
import { $ } from './util.js';
import { closePanel } from './overlays.js';

const customState = {
  trackMode: 'actor_3d', // 'actor_3d' | 'layer_25d'
  styleBranch: 'haring_rule6', // 'haring_rule6' | 'vrm1_trim'
  omegaN: 10.0,
  zeta: 0.9,
  yawDeltaDeg: 10,
  pitchDeg: 12,
  camAzimuthDeg: 0,
  lastBlindReport: null,
  lastReliefReport: null,
};

function renderDrawerSummary() {
  const badge = $('sc-drawer-zone-badge');
  if (badge) {
    const absY = Math.abs(customState.yawDeltaDeg);
    let txt;
    if (customState.pitchDeg > 58) {
      txt = 'Zone 3 >45° · 9-Slot Octant #8 (Top)';
    } else if (absY <= 18) {
      txt = `Zone 1 ≤18° (${absY}°) · 실시간 2.5D 시차 (0 GPU)`;
    } else if (absY <= 45) {
      txt = `Zone 2 18–45° (${absY}°) · M_disocc 부분 인페인트`;
    } else {
      const slot = Math.round((((customState.camAzimuthDeg % 360) + 360) % 360) / 45) % 8;
      txt = `Zone 3 >45° (${absY}°) · 9-Slot Octant #${slot}`;
    }
    badge.textContent = txt;
  }
  const styleDesc = $('sc-style-branch-desc');
  if (styleDesc) {
    styleDesc.textContent = customState.styleBranch === 'haring_rule6'
      ? 'Haring Rule 6 분기: Unlit 순도 ≥ 99.5% · #000000 외곽 틈 0 px · 모션 틱 ≥ 4 (0.045..0.075 m)'
      : 'VRM 1.0 분기: TrimSafeMorph (UV 하모닉 보호 + normal_deltas) · PersistentFaceId Facial ROI';
  }
}

export function initCharacterCustom() {
  const drawer = $('sc-char-phys-drawer');
  if (!drawer) return;

  drawer.querySelectorAll('[data-track-tab]').forEach((btn) => {
    btn.addEventListener('click', () => {
      customState.trackMode = btn.dataset.trackTab;
      drawer.querySelectorAll('[data-track-tab]').forEach((b) => {
        const on = b.dataset.trackTab === customState.trackMode;
        b.classList.toggle('active', on);
        b.setAttribute('aria-selected', String(on));
      });
      const aPane = $('sc-pane-actor3d');
      const bPane = $('sc-pane-layer25d');
      if (aPane) aPane.hidden = customState.trackMode !== 'actor_3d';
      if (bPane) bPane.hidden = customState.trackMode !== 'layer_25d';
    });
  });

  drawer.querySelectorAll('[data-style-branch]').forEach((btn) => {
    btn.addEventListener('click', () => {
      customState.styleBranch = btn.dataset.styleBranch;
      drawer.querySelectorAll('[data-style-branch]').forEach((b) => {
        b.setAttribute('aria-pressed', String(b.dataset.styleBranch === customState.styleBranch));
      });
      renderDrawerSummary();
    });
  });

  const omegaIn = $('sc-pd-omega');
  const zetaIn = $('sc-pd-zeta');
  const onGainInput = () => {
    customState.omegaN = Number(omegaIn?.value ?? 10) || 10;
    customState.zeta = Number(zetaIn?.value ?? 0.9) || 0.9;
    const out = $('sc-pd-readout');
    if (out) {
      const iEff = 0.45;
      out.textContent = `ω_n=${customState.omegaN.toFixed(1)} rad/s · ζ=${customState.zeta.toFixed(2)} · kp=${(iEff * customState.omegaN ** 2).toFixed(1)} · kd=${(2 * customState.zeta * iEff * customState.omegaN).toFixed(2)}`;
    }
  };
  omegaIn?.addEventListener('input', onGainInput);
  zetaIn?.addEventListener('input', onGainInput);
  onGainInput();

  $('btn-rig-stage-blind')?.addEventListener('click', async () => {
    const res = await call('rig_stage_blind', {
      req_depth_ack: 2,
      omega_n: customState.omegaN,
      zeta: customState.zeta,
      profile: '480hz',
    }, { quiet: true });
    customState.lastBlindReport = res;
    const out = $('sc-blind-gmo-out');
    if (out) {
      out.textContent = `ZOH-GMO α=${res.zoh_alpha} · 감지=${res.detect_latency_ms}ms (≤5ms) · Smoothstep=${res.smoothstep_s}s`;
    }
    bus.emit('sc-blind-staged', res);
  });

  const yawIn = $('track-b-yaw-delta');
  yawIn?.addEventListener('input', () => {
    customState.yawDeltaDeg = Number(yawIn.value) || 0;
    renderDrawerSummary();
  });

  $('btn-bake-track-b')?.addEventListener('click', async () => {
    const res = await call('track_b_relief_bake', {
      yaw_delta_deg: customState.yawDeltaDeg,
      pitch_deg: customState.pitchDeg,
      cam_azimuth_deg: customState.camAzimuthDeg,
      max_relief_m: 0.32,
    }, { quiet: true });
    customState.lastReliefReport = res;
    const out = $('track-b-bake-out');
    if (out) out.textContent = res.summary_ko;
    bus.emit('track-b-baked', res);
  });

  drawer.querySelector('.ov-close')?.addEventListener('click', () => closePanel('sc-char-phys-drawer'));
  renderDrawerSummary();
  window.__lvCharCustom = {
    getState: () => ({ ...customState }),
    setYawDelta: (deg) => {
      customState.yawDeltaDeg = deg;
      if (yawIn) yawIn.value = String(deg);
      renderDrawerSummary();
    },
  };
}
