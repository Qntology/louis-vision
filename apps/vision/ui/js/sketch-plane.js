// Zero-NPM 3D Spatial Sketch Plane & StrokeCurve3D + World-Space Onion Skinning (+/- 1K) controller.
import { call } from './api.js';
import { bus } from './state.js';
import { $ } from './util.js';
import { setStatus } from './toast.js';

const sketchState = {
  onionSkinning: true,
  activeSliceIdx: 0,
  keyframeStrokes: {
    0: [[[40, 120], [110, 95], [190, 115], [265, 85]]],
    1: [[[38, 108], [115, 76], [198, 98], [272, 68]]],
    2: [[[46, 130], [122, 108], [186, 124], [258, 96]]],
  },
  activeStroke: null,
  lastCommit: null,
};

function getStrokesForSlice(idx) {
  if (!sketchState.keyframeStrokes[idx]) {
    sketchState.keyframeStrokes[idx] = [];
  }
  return sketchState.keyframeStrokes[idx];
}

function drawStrokeList(ctx, strokes, strokeStyle, lineWidth, dash = []) {
  if (!Array.isArray(strokes) || strokes.length === 0) return;
  ctx.strokeStyle = strokeStyle;
  ctx.lineWidth = lineWidth;
  ctx.setLineDash(dash);
  for (const st of strokes) {
    if (st.length < 2) continue;
    ctx.beginPath();
    ctx.moveTo(st[0][0], st[0][1]);
    for (let i = 1; i < st.length; i++) ctx.lineTo(st[i][0], st[i][1]);
    ctx.stroke();
  }
  ctx.setLineDash([]);
}

function redrawSketchCanvas() {
  const canvas = $('sc-sketch-canvas');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);

  ctx.fillStyle = 'rgba(11, 16, 26, 0.25)';
  ctx.fillRect(0, 0, w, h);

  const curIdx = sketchState.activeSliceIdx;
  const curStrokes = getStrokesForSlice(curIdx);

  // Real World-Space Onion Skinning from actual stored +/- 1 Keyframe stroke history
  if (sketchState.onionSkinning) {
    const prevStrokes = curIdx > 0 ? sketchState.keyframeStrokes[curIdx - 1] : null;
    const nextStrokes = sketchState.keyframeStrokes[curIdx + 1] ?? null;
    if (prevStrokes?.length) {
      drawStrokeList(ctx, prevStrokes, 'rgba(251, 146, 60, 0.45)', 2, [4, 4]);
      ctx.fillStyle = 'rgba(251, 146, 60, 0.78)';
      ctx.font = '10px monospace';
      ctx.fillText(`-1K (S${curIdx})`, 10, 14);
    }
    if (nextStrokes?.length) {
      drawStrokeList(ctx, nextStrokes, 'rgba(56, 189, 248, 0.45)', 2, [4, 4]);
      ctx.fillStyle = 'rgba(56, 189, 248, 0.78)';
      ctx.font = '10px monospace';
      ctx.fillText(`+1K (S${curIdx + 2})`, 10, h - 8);
    }
  }

  // Active StrokeCurve3D curves on current slice
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  const all = sketchState.activeStroke
    ? [...curStrokes, sketchState.activeStroke]
    : curStrokes;
  drawStrokeList(ctx, all, '#ffd600', 3, []);
}

export function initSketchPlane() {
  const layer = $('sc-sketch-plane-layer');
  const canvas = $('sc-sketch-canvas');
  if (!layer || !canvas) return;

  canvas.addEventListener('pointerdown', (e) => {
    const r = canvas.getBoundingClientRect();
    const x = ((e.clientX - r.left) / Math.max(1, r.width)) * canvas.width;
    const y = ((e.clientY - r.top) / Math.max(1, r.height)) * canvas.height;
    sketchState.activeStroke = [[x, y]];
    redrawSketchCanvas();
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!sketchState.activeStroke) return;
    const r = canvas.getBoundingClientRect();
    const x = ((e.clientX - r.left) / Math.max(1, r.width)) * canvas.width;
    const y = ((e.clientY - r.top) / Math.max(1, r.height)) * canvas.height;
    sketchState.activeStroke.push([x, y]);
    redrawSketchCanvas();
  });
  const endStroke = () => {
    if (sketchState.activeStroke && sketchState.activeStroke.length >= 2) {
      getStrokesForSlice(sketchState.activeSliceIdx).push(sketchState.activeStroke);
    }
    sketchState.activeStroke = null;
    redrawSketchCanvas();
  };
  // pointercancel 은 미완료 포인터 거래를 원자적으로 되돌린다: 반쯤 그은 선을 남기지 않는다 (BN-146).
  const cancelStroke = () => {
    sketchState.activeStroke = null;
    redrawSketchCanvas();
  };
  canvas.addEventListener('pointerup', endStroke);
  canvas.addEventListener('pointercancel', cancelStroke);

  $('sc-onion-toggle')?.addEventListener('change', (e) => {
    sketchState.onionSkinning = !!e.target.checked;
    redrawSketchCanvas();
  });

  bus.on('deck-playhead', (d) => {
    if (typeof d?.activeSliceIdx === 'number') {
      sketchState.activeSliceIdx = Math.max(0, d.activeSliceIdx);
      redrawSketchCanvas();
    }
  });

  $('btn-sketch-commit')?.addEventListener('click', async () => {
    const curStrokes = getStrokesForSlice(sketchState.activeSliceIdx);
    const pts = (curStrokes.at(-1) ?? [[40, 120], [180, 90]]).map(([sx, sy]) => [
      ((sx / canvas.width) - 0.5) * 4.0,
      0.0,
      ((sy / canvas.height) - 0.5) * 3.0,
    ]);
    const res = await call('sketch_commit', {
      track: 'actor_3d',
      waypoints: pts,
      num_frames: 17,
      grow_radius_px: 2,
    }, { quiet: true });
    sketchState.lastCommit = res;
    const out = $('sc-sketch-out');
    if (out) out.textContent = res.summary_ko;
    setStatus(res.summary_ko);
    bus.emit('sc-sketch-committed', res);
  });

  redrawSketchCanvas();
  window.__lvSketchPlane = {
    getState: () => ({
      ...sketchState,
      strokes: getStrokesForSlice(sketchState.activeSliceIdx),
    }),
    setActiveSliceIdx: (idx) => {
      sketchState.activeSliceIdx = Math.max(0, Number(idx) || 0);
      redrawSketchCanvas();
    },
    redraw: redrawSketchCanvas,
  };
}
