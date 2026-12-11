// AI(MCP) 3D 외형 수정: 고른 유닛에 대한 문장을 런타임이 MCP 도구 호출로 바꾸고(rig_prompt), 숨은 CAD 로 조립해(headless-cad.js)
// 검증과 프리셋 저장, 제자리 교체를 맡긴다(rig_commit). CAD 패키지가 없으면 URDF 없이 보내 런타임이 직접 만든다.
// 편집기 화면은 어디에도 나오지 않는다. 진행은 명령줄 위 한 줄과 로그 피드, 결과는 토스트로 알린다.
import { call } from './api.js';
import { cmdToast } from './toast.js';
import { headlessCad } from './headless-cad.js';
import { logLocal } from './logs.js';
import { afterUnitChange, reportApplied } from './unit-preset.js';

function logCalls(calls) {
  for (const c of calls ?? []) {
    logLocal('mcp', c.ok ? 'info' : 'warn', `🛠 ${c.tool}: ${c.result_ko ?? ''}`, c.args ?? null);
  }
}

function logChecks(r) {
  for (const c of r.checks ?? []) logLocal('mcp', c.ok ? 'info' : 'warn', `${c.ok ? '✓' : '✗'} ${c.label}: ${c.detail}`);
  for (const w of r.warnings ?? []) logLocal('mcp', 'warn', `경고: ${w}`);
}

/** 문장 하나를 유닛에 적용한다. 돌려주는 ok 가 참이면 입력줄을 비운다. */
export async function submitRigPrompt(unit, text) {
  try {
    cmdToast('info', `🛠 유닛 #${unit}: 문장을 MCP 호출로 바꾸는 중…`);
    const p = await call('rig_prompt', { unit, text }, { quiet: true });
    logCalls(p.calls);
    if (!p.ok) {
      const why = p.error_ko ?? '문장을 도구 호출로 바꾸지 못했습니다';
      logLocal('mcp', 'warn', `유닛 #${unit} 외형 수정 실패: ${why}`);
      cmdToast('err', `✕ ${why}`);
      return { ok: false };
    }
    const useLegacyIframe = !!window.__useLegacyCadIframe;
    if (useLegacyIframe) {
      cmdToast('info', `🛠 유닛 #${unit}: ${p.summary_ko ?? '설계 수정'} — 레거시 Iframe CAD 조립 중…`);
    } else {
      cmdToast('info', `🛠 유닛 #${unit}: ${p.summary_ko ?? '설계 수정'} — 인프로세스 SolidCraft (0-iframe) 조립 중…`);
    }
    const out = useLegacyIframe ? await headlessCad(p.design, `u${unit}`) : null;
    logLocal('mcp', 'info', out ? `헤드리스 CAD 내보내기 완료: 메시 ${Object.keys(out.meshes).length}개` : '인프로세스 SolidCraft (0-iframe · DualMassProps · 0.5s PD Smoothstep)');
    cmdToast('info', `🛠 유닛 #${unit}: 물리 검증 · 원자적 제자리 교체 중…`);
    const r = await call('rig_commit', { unit, name: p.name, req_depth_ack: 2, ...(out ?? {}) }, { quiet: true });
    logChecks(r);
    logLocal('mcp', r.ok ? 'info' : 'warn', `유닛 #${unit} ${r.summary_ko ?? ''}`, { preset_id: r.preset_id, mass_kg: r.mass_kg, com_m: r.com_m, eye_m: r.eye_m, sds_key: r.sds_key });
    reportApplied(r, r.ok ? `유닛 #${unit} 외형 수정` : `유닛 #${unit} 외형 수정 실패`);
    if (r.ok) {
      await afterUnitChange(r.preset_id);
      cmdToast('ok', `✓ ${r.summary_ko ?? '외형을 고쳤습니다'}`);
    } else {
      cmdToast('err', `✕ ${r.summary_ko ?? '검증을 통과하지 못했습니다'}`);
    }
    return { ok: !!r.ok };
  } catch (e) {
    logLocal('mcp', 'error', `유닛 #${unit} 외형 수정 오류: ${e.message}`);
    cmdToast('err', `✕ ${e.message}`);
    return { ok: false };
  }
}

/** v1.8 Spatial Deck 다형성 슬라이드 프롬프트 라우팅 (actor / set / light / cam). */
export async function submitDeckCardPrompt(deckFocus, text) {
  const { kind, sliceIdx, card, slice } = deckFocus ?? {};
  try {
    let res;
    if (kind === 'actor') {
      cmdToast('info', `💃 슬라이스 #${sliceIdx + 1} 아바타 프롬프트 적용 중…`);
      res = await call('char_prompt', { prompt: text, actor_id: card?.actor_id, wallet: card?.wallet }, { quiet: true });
      if (card && res?.ok) {
        card.bpm = res.bpm;
        card.motif = res.motif;
        card.head_prop = res.head_prop;
        card.body_rgb = res.body_rgb;
      }
    } else if (kind === 'set') {
      cmdToast('info', `🏗 슬라이스 #${sliceIdx + 1} SolidCraft 무대 기구 조립 중…`);
      res = await call('stage_cad_prompt', { prompt: text }, { quiet: true });
    } else {
      cmdToast('info', `🎬 슬라이스 #${sliceIdx + 1} DMX · 카메라 프로그래밍 중…`);
      res = await call('stage_slice_program', {
        slice_idx: sliceIdx ?? 0,
        slice_unit_s: slice?.unit_s ?? 10,
        adopted_cam_id: card?.adopted_cam_id ?? slice?.adopted_cam_id ?? 'cam_foh_01',
        blackout: /암전|blackout/i.test(text),
        laser_in_frustum: /레이저\s*차단|bam\s*0/i.test(text),
      }, { quiet: true });
    }
    if (res?.ok) {
      if (card) {
        card.last_summary = res.summary_ko ?? text;
        card.rev = (card.rev ?? 0) + 1;
      }
      logLocal('mcp', 'info', `공간 데크 [${kind}] ${res.summary_ko ?? text}`, res);
      cmdToast('ok', `✓ ${res.summary_ko ?? '적용 완료'}`);
      window.__spatialDeck?.renderDeck?.();
      return { ok: true };
    }
    cmdToast('err', `✕ ${res?.error_ko ?? '공간 데크 명령을 적용하지 못했습니다'}`);
    return { ok: false };
  } catch (e) {
    logLocal('mcp', 'error', `공간 데크 프롬프트 오류: ${e.message}`);
    cmdToast('err', `✕ ${e.message}`);
    return { ok: false };
  }
}
