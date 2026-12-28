// Tauri invoke 래퍼. window.__TAURI__ 가 없으면(브라우저 단독 실행) 모의 백엔드로 자동 전환한다.
import { bus, state } from './state.js';
import { errText } from './util.js';

let backend = null;

// v0.3 의 런타임 호출(통합 테스트·부품 프리셋)은 Tauri 에서 rt_call 하나로 묶여 있다.
// 개발 서버(shim)는 이름 그대로 받는다.
const RT_CALL = new Set(['test_start', 'test_step', 'test_status', 'test_status_delta', 'test_context', 'test_keyframe', 'test_video', 'test_stats', 'test_cancel', 'body_presets', 'body_plan_eval', 'body_plan_set', 'world_body',
  'inventory_drop', 'world_reset', 'body_reset', 'world_terrain', 'nn_status', 'sds_feedback', 'sds_generations', 'sds_archive', 'sds_tree', 'sds_query', 'sds_watch', 'audit_verify', 'replay', 'ts_keys', 'ts_series', 'ts_view', 'forecast_uses', 'rt_revs', 'physics_status', 'act_status', 'world_light', 'depth_view',
  'crew_add', 'crew_clear', 'crew_mode', 'crew_status', 'camera_rig',
  'rig_presets', 'rig_design', 'rig_import', 'rig_keep_design', 'rig_validate', 'rig_apply', 'rig_delete',
  'units_list', 'unit_frame', 'unit_apply', 'rig_prompt', 'rig_commit', 'crew_remove',
  'char_prompt', 'stage_cad_prompt', 'stage_slice_program', 'stage_mask_apply', 'stage_render_step', 'stage_render_abort', 'stage_dmx_state', 'stage_scenario_switch', 'stereo_mode_use', 'sensory_mode_set',
  'video_sidecar_audit', 'peer_evict_sidecar_zero', 'stage_vace_preview_sub', 'stage_rgbad_bake_main', 'stage_obb_layer_update', 'stage_blackout_albedo_audit',
  'rig_stage_blind', 'sketch_commit', 'track_b_relief_bake', 'stage_privacy_zeroize',
  'game_action', 'game_play', 'game_snapshot', 'game_oracle_snapshot', 'game_frame', 'battle_act', 'battle_play', 'battle_drill', 'battle_curve', 'battle_begin', 'battle_guest', 'battle_answer', 'battle_sense', 'battle_truth']);

async function probeHttpEngine(endpoint) {
  try {
    const res = await fetch(`${endpoint}/health`, { method: 'GET' });
    return res.ok;
  } catch {
    return false;
  }
}

function mockFallbackAllowed() {
  if (window.__LV_OFFLINE_MOCK__ === true) return true;
  const host = window.location?.hostname ?? '';
  return window.location?.protocol === 'file:' || host === 'localhost' || host === '127.0.0.1' || host === '::1';
}

export async function initApi() {
  const tauriInvoke = window.__TAURI__?.core?.invoke;
  if (typeof tauriInvoke === 'function') {
    backend = { invoke: tauriInvoke, mock: false };
  } else {
    // 개발·평가 데몬이 있으면 실엔진을 우선 쓴다 (window.__LV_ENGINE_HTTP__ 또는 devServer).
    const httpBase = window.__LV_ENGINE_HTTP__ ?? (window.__devServer ? '' : null);
    if (httpBase !== null && await probeHttpEngine(httpBase)) {
      window.__devServer = true;
      backend = {
        mock: false,
        invoke: async (cmd, args = {}) => {
          const r = await fetch(`${httpBase}/api/invoke`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ cmd, args }),
          });
          const body = await r.json();
          if (!r.ok || body?.ok === false) throw new Error(body?.error ?? `HTTP ${r.status}`);
          return body.result ?? body;
        },
      };
    } else if (mockFallbackAllowed()) {
      // Gate 2(헤드리스 Chromium)와 명시적 오프라인 모드에서만 결정론적 모의 백엔드를 허용한다.
      const mock = await import('./mock-backend.js');
      backend = { invoke: mock.invoke, mock: true };
    } else {
      // 배포 웹에서 엔진 없이 mock 이 초록불을 만드는 '15/15 착시'를 막는다.
      throw new Error('louis engine unavailable: Tauri/HTTP engine required (mock fallback disabled)');
    }
  }
  state.mock = backend.mock;
  return backend.mock;
}

/** 원시 호출. 거부되면 Error(문자열 메시지)로 던진다. */
export async function invoke(cmd, args = {}) {
  if (!backend) await initApi();
  try {
    if (!backend.mock && !window.__devServer && RT_CALL.has(cmd)) return await backend.invoke('rt_call', { cmd, args });
    return await backend.invoke(cmd, args);
  } catch (e) {
    throw new Error(errText(e));
  }
}

/**
 * 오류를 상태줄·토스트로 알리는 호출. 폴링처럼 반복되는 호출은 { quiet: true } 로 알림을 줄인다.
 * 실패하면 그대로 던지므로 호출자는 try/catch 로 흐름만 처리하면 된다.
 */
export async function call(cmd, args = {}, { quiet = false } = {}) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    if (!quiet) bus.emit('api-error', { cmd, message: e.message });
    throw e;
  }
}
