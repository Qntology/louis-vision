// EmbeddingGemma-2 이미지 분류(classify_image): 파일 선택 → top-k 막대 → 최상위 라벨을 물체로 설정.
import { call } from './api.js';
import { state } from './state.js';
import { $, clear, el } from './util.js';
import { selectObject } from './hand-panel.js';
import { setStatus } from './toast.js';

function renderScores(list) {
  const ol = $('scores');
  clear(ol);
  for (const p of list) {
    ol.append(el('li', { class: 'score-item' },
      el('div', { class: 'row' },
        el('span', { class: 'name', text: `${p.label_ko} (${p.label_en})` }),
        el('span', { class: 'val', text: `${(p.score * 100).toFixed(1)}%` })),
      el('div', { class: 'bar-pill' }, el('span', { style: `width:${Math.round(p.score * 100)}%` }))));
  }
  $('use-top').disabled = list.length === 0;
  state.topPrediction = list[0] ?? null;
}

async function onImageChosen(file) {
  if (!file) return;
  const dataUrl = await new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
  $('preview').src = dataUrl;
  $('find-mark').hidden = true;
  $('preview-wrap').hidden = false;
  setStatus('EmbeddingGemma-2 분류 중… (첫 실행은 모델을 불러오므로 시간이 걸립니다)');
  try {
    const list = await call('classify_image', { imageBase64: dataUrl, topK: 5 });
    renderScores(list);
    if (list.length) setStatus(`분류 완료: ${list[0].label_ko} ${(list[0].score * 100).toFixed(1)}%`);
  } catch {
    renderScores([]);
  }
}

// 말로 부른 것이 그림의 어디에 있는가(find_on_picture). 자리는 그림의 가로와 세로에 대한 몫이라 미리보기의 크기와 상관없다.
async function findOnPicture() {
  const say = $('find-say').value.trim();
  const image = $('preview').src;
  if (!say || !image) return;
  const mark = $('find-mark');
  mark.hidden = true;
  setStatus(`그림에서 찾는 중: ${say}`);
  try {
    const found = await call('find_on_picture', { imageBase64: image, say });
    if (image !== $('preview').src) return; // 기다리는 동안 다른 그림을 골랐다
    if (!found) { setStatus(`그림에 없습니다: ${say}`, true); return; }
    const [left, top, right, bottom] = found.thing ?? [found.x - 0.01, found.y - 0.01, found.x + 0.01, found.y + 0.01];
    const share = (x) => `${(x * 100).toFixed(2)}%`;
    Object.assign(mark.style, { left: share(left), top: share(top), width: share(right - left), height: share(bottom - top) });
    mark.hidden = false;
    setStatus(`가장 비슷한 자리를 표시했습니다: ${say}`);
  } catch {
    mark.hidden = true;
  }
}

function useTopPrediction() {
  const p = state.topPrediction;
  if (!p) return;
  selectObject(p.id);
  if (p.graspable === false) setStatus(`${p.label_ko}: 파지 대상이 아닌 물체입니다`, true);
}

export function initVisionUpload() {
  $('image-file').addEventListener('change', (e) => onImageChosen(e.target.files[0]));
  $('use-top').addEventListener('click', useTopPrediction);
  $('find-go').addEventListener('click', findOnPicture);
  $('find-say').addEventListener('keydown', (e) => { if (e.key === 'Enter') findOnPicture(); });
}
