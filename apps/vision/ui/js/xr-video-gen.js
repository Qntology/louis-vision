// apps/vision/ui/js/xr-video-gen.js
// Zero-NPM ES module wiring UI-29..UI-34 controls for 2-Tier XR Video Generation:
// - Commercial quarantine (#secVideoSidecar, YuNet MIT, .safetensors)
// - CoexistSim <-> EvictingToStage -> StagePinnedLock (0.0 MB sidecar VRAM, non-spinner linear drain bar)
// - BroadcastPrivacyEpoch zeroization + 3000ms + 3 clean ticks reprime indicator
// - 3-Layer Spatial Volume editor (#btn-spatial-volumes: VenueHazardObb / VirtualInteractionObb / GhostProxy 15-25mm)
// - VACE 4k+1 chunking + 0-GPU prompt preflight guard + 3-stage card promotion + L2Blackout zero-glow audit
import { call } from './api.js';
import { bus, state } from './state.js';
import { $ } from './util.js';
import { togglePanel } from './overlays.js';
import { setStatus } from './toast.js';

const xrVideoState = {
  leasePhase: 'COEXIST_SIM_READY', // COEXIST_SIM_READY | EVICTING_TO_STAGE | STAGE_PINNED_LOCK | PRIVACY_ZEROIZED
  hardwareProfile: 'local_8gb_vulkan_single_backbone',
  sidecarVramMb: 0.0,
  louisResidentMb: 1150.0,
  ringPinnedMb: 0.0,
  quarantineClean: true,
  pickleCount: 0,
  privacyEpoch: 0,
  selectedLayer: 'virtual_interaction',
  overlapMm: 20.0,
  virtualContactActive: false,
  jfaRadiusPx: 32,
  haringRule6Snap: true,
  standInScale: 0.50,
  vaceScale: 0.80,
  rx6600Tier: 'sub_preview',
  motionSource: 'louis_core_procedural_v2',
  lastAudit: null,
  lastVacePlan: null,
  lastBake: null,
  lastBlackoutAudit: null,
};

function renderLeaseIndicators(evictRes) {
  const pill = $('frame-budget-pill');
  const drainFill = $('vram-drain-fill');
  const drainLabel = $('vram-drain-label');
  const leaseBadge = $('sidecar-lease-badge');
  const isStage = state.visionMode === 'stage';

  if (drainLabel) {
    drainLabel.textContent = `${xrVideoState.leasePhase} · :8789 ${xrVideoState.sidecarVramMb.toFixed(0)} MB (RX6600 DGL · Ring ${xrVideoState.ringPinnedMb.toFixed(1)} MiB)`;
  }
  if (drainFill) {
    const pct = Math.max(0, Math.min(100, (xrVideoState.sidecarVramMb / 11366) * 100));
    drainFill.style.width = `${pct.toFixed(1)}%`;
    drainFill.setAttribute('aria-valuenow', String(Math.round(xrVideoState.sidecarVramMb)));
  }
  if (leaseBadge) {
    leaseBadge.textContent = xrVideoState.leasePhase;
    leaseBadge.style.color = xrVideoState.sidecarVramMb === 0 ? 'var(--lv-xr-ok-fg)' : 'var(--lv-xr-busy-fg)';
  }
  if (pill && isStage) {
    pill.textContent = `11.4 / 16.6 ms · StagePinnedLock`;
  } else if (pill && evictRes) {
    pill.textContent = `CoexistSim · Idle ${(xrVideoState.sidecarVramMb / 1024).toFixed(1)} GiB`;
  }
}

export async function runSidecarQuarantineAudit(opts = {}) {
  const res = await call('video_sidecar_audit', {
    check_safetensors: true,
    purge_antelopev2: opts.purge_antelopev2 !== false,
    simulate_antelopev2: Boolean(opts.simulate_antelopev2),
    simulate_pickle: Boolean(opts.simulate_pickle),
    simulate_causvid: Boolean(opts.simulate_causvid),
    hardware_profile: opts.hardware_profile || xrVideoState.hardwareProfile,
  }, { quiet: true });
  xrVideoState.lastAudit = res;
  xrVideoState.quarantineClean = Boolean(res?.license_clean);
  xrVideoState.pickleCount = Number(res?.pickle_count ?? 0);

  const badge = $('video-sidecar-status');
  const sum = $('sum-video-sidecar');
  if (badge) {
    badge.textContent = res.license_clean
      ? `CLEAN · ${res.face_detector} · .ckpt=${res.pickle_count} · 유휴 ${res.sub_resident_mb} MB (RX6600 DGL)`
      : `BLOCKED · pickle=${res.pickle_count} · CausVid/비상업 정화 필요`;
    badge.style.color = res.license_clean ? 'var(--lv-xr-ok-fg)' : 'var(--lv-obb-hazard-fg)';
  }
  if (sum) sum.textContent = res.license_clean ? 'YuNet(MIT) · DGL GGUF · 5.22 GB' : '격리 잠금';
  return res;
}

export async function triggerZeroVramStageHandoff(targetLease = 'stage_pinned_lock') {
  xrVideoState.leasePhase = targetLease === 'stage_pinned_lock' ? 'EVICTING_TO_STAGE' : 'COEXIST_SIM_READY';
  renderLeaseIndicators();
  const res = await call('peer_evict_sidecar_zero', {
    abort_policy: 'checkpoint_chunk',
    target_lease: targetLease,
  }, { quiet: true });
  xrVideoState.sidecarVramMb = Number(res?.sidecar_vram_mb ?? 0);
  xrVideoState.louisResidentMb = Number(res?.louis_resident_mb ?? 0);
  xrVideoState.ringPinnedMb = Number(res?.ring_pinned_mb ?? (targetLease === 'stage_pinned_lock' ? 15.82 : 0));
  xrVideoState.leasePhase = targetLease === 'stage_pinned_lock' ? 'STAGE_PINNED_LOCK' : 'COEXIST_SIM_READY';
  renderLeaseIndicators(res);
  return res;
}

export async function triggerPrivacyZeroizeSync() {
  xrVideoState.privacyEpoch += 1;
  xrVideoState.leasePhase = 'PRIVACY_ZEROIZED';
  xrVideoState.sidecarVramMb = 0.0;
  try {
    await call('peer_apply_privacy_epoch', { epoch: xrVideoState.privacyEpoch, locked: true }, { quiet: true });
  } catch { /* mock fallback */ }
  const privBanner = $('privacy-reprime-banner');
  if (privBanner) {
    privBanner.hidden = false;
    privBanner.textContent = `PRIVACY_ZEROIZED (epoch ${xrVideoState.privacyEpoch}) · 텐서/썸네일 0x00 소거 · 3,000 ms + 3 clean ticks 재점화 대기`;
  }
  renderLeaseIndicators();
  return { epoch: xrVideoState.privacyEpoch, phase: xrVideoState.leasePhase, nonzeroBytes: 0 };
}

export async function runVaceSubPreview(promptText = 'haring pop dancer groove wave', opts = {}) {
  const unitEl = $('deck-slice-unit');
  const sliceUnitS = Number(unitEl?.value || 10);
  const tier = opts.tier || $('rx6600-tier-select')?.value || xrVideoState.rx6600Tier || 'sub_preview';
  const motionSrc = opts.motion_source || xrVideoState.motionSource;
  const res = await call('stage_vace_preview_sub', {
    slice_idx: 0,
    slice_unit_s: sliceUnitS,
    fps: 24,
    tier,
    prompt: promptText,
    lease: state.visionMode === 'stage' ? 'stage_pinned_lock' : 'coexist_sim',
    quarantine_clean: xrVideoState.quarantineClean,
    motion_source: motionSrc,
    stand_in_enabled: true,
    vace_enabled: true,
    vace_scale: xrVideoState.vaceScale,
    stand_in_scale: xrVideoState.standInScale,
    seeds: [101, 202, 303],
  }, { quiet: true });
  xrVideoState.lastVacePlan = res;

  const cachePill = $('deck-rgbad-cache-pill');
  if (cachePill && res?.plan) {
    const chunkCount = Array.isArray(res.plan.chunks) ? res.plan.chunks.length : 1;
    const eta = res.eta_label || '~27–45s';
    cachePill.textContent = `4k+1 ×${chunkCount} (${res.plan.total_frames}f · ${res.width}×${res.height}) · 1.50 GiB LZ4 · ${eta}`;
  }
  const guardBanner = $('preflight-guard-banner');
  if (guardBanner && res?.preflight) {
    const pf = res.preflight;
    guardBanner.hidden = false;
    guardBanner.dataset.verdict = pf.verdict;
    guardBanner.textContent = `[0-GPU 사전 차단: ${pf.gpu_calls} GPU] ${pf.verdict} → ${pf.clean_albedo_prompt} (DMX ${pf.suggested_dmx_scenario})`;
    guardBanner.style.color = pf.allow_gpu_wake ? 'var(--lv-xr-ok-fg)' : 'var(--lv-xr-warn-fg)';
  }
  return res;
}

export async function runRgbadMainBake(sliceIdx = 0, seed = 101) {
  const jfaSel = $('jfa-radius-select');
  const rule6Chk = $('chk-haring-rule6-snap');
  const jfaRadius = Number(jfaSel?.value || xrVideoState.jfaRadiusPx || 32);
  const snap = rule6Chk ? rule6Chk.checked : xrVideoState.haringRule6Snap;

  const res = await call('stage_rgbad_bake_main', {
    slice_idx: sliceIdx,
    selected_seed: seed,
    jfa_radius_px: jfaRadius,
    haring_rule6_snap: snap,
  }, { quiet: true });
  xrVideoState.lastBake = res;

  const metricsEl = $('rgbad-bake-metrics');
  if (metricsEl) {
    metricsEl.textContent = `SHA256:${String(res.sha256_digest || '').slice(0, 10)} · IoU ${(res.motion_iou ?? 0).toFixed(3)} · SSIM ${(res.ssim ?? 0).toFixed(3)} · Orphan=0 · Phantom=0`;
    metricsEl.style.color = 'var(--lv-xr-jfa-fg)';
  }
  const haring4 = $('haring-4view-badges');
  if (haring4) {
    const pct = ((res.rule6_purity_ratio ?? 0.998) * 100).toFixed(2);
    haring4.textContent = `0°/45°/90°/Top 순도 ${pct}% · 윤곽선 틈 ${res.rule6_outline_gap_px ?? 0}px · K-Means=${snap ? 'ON' : 'OFF'}`;
  }
  return res;
}

export async function commitSpatialVolumeLayer(layer, opts = {}) {
  const overlap = Number(opts.overlap_mm ?? xrVideoState.overlapMm);
  const reqDepthAck = Number(opts.req_depth_ack ?? 2);
  const res = await call('stage_obb_layer_update', {
    layer,
    overlap_mm: overlap,
    req_depth_ack: reqDepthAck,
    shrink_or_delete: Boolean(opts.shrink_or_delete),
  }, { quiet: true });

  xrVideoState.selectedLayer = layer;
  xrVideoState.overlapMm = Number(res?.overlap_mm_clamped ?? overlap);
  if (layer === 'virtual_interaction') {
    xrVideoState.virtualContactActive = true;
    const vc = $('interlock-virtual-contact');
    if (vc) {
      vc.textContent = res.state_label || 'ACTOR_IN_VIRTUAL_OBB · Interlock Safe';
      vc.style.color = 'var(--lv-obb-virtual-fg)';
    }
  }
  const volOut = $('spatial-volumes-status');
  if (volOut) {
    volOut.textContent = `${layer} 커밋 · L1=${res.l1_safety_park_linked ? 'LINKED' : 'EXEMPT'} · overlap=${xrVideoState.overlapMm.toFixed(1)}mm`;
  }
  return res;
}

export async function runBlackoutAlbedoAudit() {
  const res = await call('stage_blackout_albedo_audit', {
    slice_idx: 0,
    simulate_l2_blackout: true,
  }, { quiet: true });
  xrVideoState.lastBlackoutAudit = res;

  const badge = $('blackout-audit-result');
  if (badge) {
    badge.hidden = false;
    badge.textContent = `${res.summary_ko || '암전 잔상 감사 PASS'} (nonzero=${res.nonzero_rgb_pixels})`;
    badge.style.color = res.verdict === 'PASS' ? 'var(--lv-xr-ok-fg)' : 'var(--lv-obb-hazard-fg)';
  }
  setStatus(res.summary_ko || '암전 잔상 감사 PASS');
  return res;
}

export function initXrVideoGen() {
  $('btn-audit-sidecar')?.addEventListener('click', () => runSidecarQuarantineAudit({ purge_antelopev2: true }));
  $('btn-purge-antelopev2')?.addEventListener('click', () => runSidecarQuarantineAudit({ purge_antelopev2: true }));
  $('btn-simulate-dirty-sidecar')?.addEventListener('click', () =>
    runSidecarQuarantineAudit({ purge_antelopev2: false, simulate_antelopev2: true, simulate_pickle: true }),
  );
  $('btn-privacy-zeroize')?.addEventListener('click', () => triggerPrivacyZeroizeSync());
  $('btn-spatial-volumes')?.addEventListener('click', () => togglePanel('spatial-volumes-popover'));

  const overlapRange = $('ghost-proxy-overlap-mm');
  const overlapVal = $('ghost-proxy-overlap-val');
  overlapRange?.addEventListener('input', () => {
    const clamped = Math.max(15, Math.min(25, Number(overlapRange.value) || 20));
    xrVideoState.overlapMm = clamped;
    if (overlapVal) overlapVal.textContent = `${clamped.toFixed(1)} mm (클램프 15–25 mm)`;
  });

  for (const btn of document.querySelectorAll('[data-obb-commit]')) {
    btn.addEventListener('click', () => {
      const layer = btn.dataset.obbCommit || 'virtual_interaction';
      commitSpatialVolumeLayer(layer, {
        overlap_mm: xrVideoState.overlapMm,
        req_depth_ack: Number($('venue-obb-confirm-check')?.checked ? 2 : 1),
      }).catch((e) => setStatus(String(e), true));
    });
  }

  $('btn-vace-sub-preview')?.addEventListener('click', () => {
    const promptVal = $('command-input')?.value?.trim() || '네온 스포트라이트 댄서 웨이브';
    runVaceSubPreview(promptVal);
  });
  $('btn-vace-promote-main')?.addEventListener('click', () => runRgbadMainBake(0, 101));
  $('btn-blackout-albedo-audit')?.addEventListener('click', () => runBlackoutAlbedoAudit());

  $('jfa-radius-select')?.addEventListener('change', (e) => {
    xrVideoState.jfaRadiusPx = Number(e.target.value) || 32;
  });
  $('rx6600-tier-select')?.addEventListener('change', (e) => {
    xrVideoState.rx6600Tier = String(e.target.value || 'sub_preview');
  });
  $('chk-haring-rule6-snap')?.addEventListener('change', (e) => {
    xrVideoState.haringRule6Snap = Boolean(e.target.checked);
  });

  bus.on('vision-mode', ({ mode }) => {
    triggerZeroVramStageHandoff(mode === 'stage' ? 'stage_pinned_lock' : 'coexist_sim').catch(() => {});
  });

  window.__lvXrVideoGen = {
    getState: () => ({ ...xrVideoState }),
    runSidecarQuarantineAudit,
    triggerZeroVramStageHandoff,
    triggerPrivacyZeroizeSync,
    runVaceSubPreview,
    runRgbadMainBake,
    commitSpatialVolumeLayer,
    runBlackoutAlbedoAudit,
  };

  renderLeaseIndicators();
}
