// 좌상단 🌍 월드 팝오버: 시드·크기·지형·재생성, 월드 리셋 · 신체 상태 리셋, 현재 월드 요약, 손·부품 구성이 달라졌다는 안내.
import { call } from './api.js';
import { bus, state } from './state.js';
import { $, clear, el } from './util.js';
import { applyReset, newWorld, setPlaying } from './sim.js';
import { setStatus, toast } from './toast.js';

const KIND_KO = {
  tree: '나무', boulder: '바위', coal_ore: '석탄 광석', iron_ore_node: '철 광석',
  rock: '바위', iron_ore: '철 광석', chest: '상자',
};
const TERRAIN_KO = { open: '열린 평지', rugged: '복합 지형' };
const CELL_M = 0.5;

function kv(k, v) {
  return [el('span', { class: 'k', text: k }), el('span', { class: 'v', text: v })];
}

let summaryBase = '';

function renderInfo(snap) {
  const box = $('world-info');
  clear(box);
  if (!snap) {
    box.append(...kv('상태', '월드 없음'));
    summaryBase = '';
    return;
  }
  const counts = {};
  for (const n of snap.nodes) counts[n.kind] = (counts[n.kind] ?? 0) + 1;
  box.append(...kv('시드', String(snap.seed)));
  box.append(...kv('지형', TERRAIN_KO[snap.terrain] ?? snap.terrain ?? '—'));
  box.append(...kv('경계', `${snap.bounds[0]} × ${snap.bounds[1]} m`));
  box.append(...kv('발', snap.agent.base));
  box.append(...kv('웨이포인트', `${snap.waypoints.length}개`));
  for (const [k, n] of Object.entries(counts)) box.append(...kv(KIND_KO[k] ?? k, `${n}개`));
  box.append(...kv('드롭', `${snap.drops.length}개`));
  summaryBase = `시드 ${snap.seed} · ${snap.bounds[0]}×${snap.bounds[1]} m${snap.terrain === 'rugged' ? ' · 복합' : ''}`;
  const cells = (b) => Math.round(b / CELL_M);
  $('world-pill').textContent = `🌍 월드: 시드 ${snap.seed} · ${cells(snap.bounds[0])}×${cells(snap.bounds[1])} ▾`;
}

/** 손 구성·부품 등급이 지금 월드와 다른가. 이 둘은 유닛별 제자리 교체가 없어 월드를 다시 만들어야 적용된다. */
export function worldDirty() {
  const hand = state.worldConfigKey != null && state.worldConfigKey !== JSON.stringify(state.config);
  const plan = state.worldPlanKey != null && state.worldPlanKey !== JSON.stringify(state.bodyPlan);
  return hand || plan;
}

function updateDirty() {
  const dirty = worldDirty();
  $('world-dirty').hidden = !dirty;
  $('world-pill').classList.toggle('dirty', dirty);
  // 팝오버가 닫혀 있어도 알 수 있게 알약 테두리와 머리글 요약에 표시한다.
  $('sum-world').textContent = dirty ? `${summaryBase} · 재생성 필요` : summaryBase;
}

/** 월드 리셋: 같은 시드의 처음 상태로 (신체 상태는 유지). */
export async function resetWorld() {
  const btn = $('world-reset');
  btn.disabled = true;
  try {
    setPlaying(false);
    const r = await call('world_reset', {});
    applyReset(r, 'world');
    toast('월드 리셋', '자원·드롭·웨이포인트 더미·퀘스트를 처음 상태로 되돌렸습니다. 신체 상태는 그대로입니다.', 'ok');
    setStatus('월드 리셋 완료 (신체 상태 유지)');
  } catch {
    /* api-error 가 표시 */
  } finally {
    btn.disabled = false;
  }
}

/** 신체 상태 리셋: 배터리·관절 발열·채취 피로를 처음으로 (월드·적재함은 유지). */
export async function resetBody() {
  try {
    const r = await call('body_reset', {});
    applyReset(r, 'body');
    toast('신체 상태 리셋', '배터리 100%, 관절 발열·감속기 마모 0으로 돌렸습니다. 월드와 적재함은 그대로입니다.', 'ok');
    setStatus('신체 상태 리셋 완료');
  } catch {
    /* api-error 가 표시 */
  }
}

const STOP_KO = { budget: '시간이 다 됨', died: '쓰러짐', not_found: '찾지 못함', rejected: '할 수 없는 행동' };

function showPlayed(text) {
  const box = $('game-play-result');
  box.textContent = text;
  box.hidden = false;
  setStatus(text);
}

/** 놀이꾼에게 10분(놀이 시간)을 맡긴다. 결과는 마일스톤과 멈춘 까닭이다. */
async function playGame() {
  const btn = $('game-play');
  btn.disabled = true;
  setStatus('놀이꾼이 놀고 있습니다…');
  try {
    if (state.profile === 'battleground') {
      const { result: end } = await call('battle_play', $('battle-bots').value === 'official_like' ? { rules: 'official_like' } : { bots: $('battle-bots').value });
      showPlayed(`100명 중 ${end.place}위 · ${end.kills}명 쓰러뜨림 · ${end.points}점 · ${Math.round(end.survival_s)}초 생존`);
      return;
    }
    const r = await call('game_play', { ticks: 6000 });
    const why = r.agent.stop ? ` · ${STOP_KO[r.agent.stop.stop] ?? r.agent.stop.stop}${r.agent.stop.what ? ` (${r.agent.stop.what})` : ''}` : '';
    showPlayed(`${r.ladder_len}단 중 ${r.milestones_reached}단${r.next ? `, 다음은 ${r.next}` : ''}${why} · ${r.eyes === 'learned' ? '배운 눈' : '색 규칙'} · 행동 ${r.agent.actions}번`);
  } catch {
    /* api-error 가 표시 */
  } finally {
    btn.disabled = false;
  }
}

/** 단추는 지금 세계가 게임일 때만 보인다. */
function showGame() {
  $('battle-bots').hidden = state.profile !== 'battleground';
  $('game-play-row').hidden = !['minecraft_like', 'battleground'].includes(state.profile);
}

export function initWorldPanel() {
  state.terrain = $('world-terrain').value;
  state.profile = $('world-profile').value;
  const run = async () => {
    const btn = $('world-new');
    btn.disabled = true;
    try {
      const seed = Math.max(0, Math.floor(Number($('world-seed').value) || 0));
      state.terrain = $('world-terrain').value;
      state.profile = $('world-profile').value;
      await newWorld(seed, Number($('world-size').value), state.terrain);
      $('game-play-result').hidden = true;
      showGame();
    } finally {
      btn.disabled = false;
    }
  };
  $('world-new').addEventListener('click', run);
  $('world-seed').addEventListener('keydown', (e) => { if (e.key === 'Enter') run(); });
  $('world-terrain').addEventListener('change', (e) => { state.terrain = e.target.value; });
  $('world-profile').addEventListener('change', (e) => { state.profile = e.target.value; });
  $('game-play').addEventListener('click', playGame);
  $('world-reset').addEventListener('click', resetWorld);
  $('body-reset').addEventListener('click', resetBody);
  bus.on('snapshot', (snap) => {
    renderInfo(snap);
    updateDirty();
  });
  for (const ev of ['config', 'body-plan', 'world-new']) bus.on(ev, updateDirty);
  renderInfo(null);
  return run;
}
