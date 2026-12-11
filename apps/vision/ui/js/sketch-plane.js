// Zero-NPM 3D Spatial Sketch Plane & StrokeCurve3D + World-Space Onion Skinning (+/- 1K) controller.
import { call } from './api.js';
import { bus } from './state.js';
import { $ } from './util.js';
import { setStatus } from './toast.js';

const sketchState = {
  onionSkinning: true,
  strokes: [
    // Default demo StrokeCurve3D across world XZ stage path
    [[40, 120], [110, 95], [190, 115], [265, 85]],
  ],
  activeStroke: null,
  lastCommit: null,
};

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

  // World-Space Onion Skinning (+/- 1 Keyframe ghosts)
  if (sketchState.onionSkinning) {
    for (const [dx, dy, color, label] of [
      [-14, -8, 'rgba(251, 146, 60, 0.42)', '-1K'],
      [14, 8, 'rgba(56, 189, 248, 0.42)', '+1K'],
    ]) {
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.setLineDash([4, 4]);
      for (const st of sketchState.strokes) {
        if (st.length < 2) continue;
        ctx.beginPath();
        ctx.moveTo(st[0][0] + dx, st[0][1] + dy);
        for (let i = 1; i < st.length; i++) ctx.lineTo(st[i][0] + dx, st[i][1] + dy);
        ctx.stroke();
      }
      ctx.setLineDash([]);
      ctx.fillStyle = color;
      ctx.font = '10px monospace';
      ctx.fillText(label, 10, dy < 0 ? 14 : h - 8);
    }
  }

  // Active StrokeCurve3D curves
  ctx.strokeStyle = '#ffd600';
  ctx.lineWidth = 3;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  const all = sketchState.activeStroke
    ? [...sketchState.strokes, sketchState.activeStroke]
    : sketchState.strokes;
  for (const st of all) {
    if (st.length < 2) continue;
    ctx.beginPath();
    ctx.moveTo(st[0][0], st[0][1]);
    for (let i = 1; i < st.length; i++) ctx.lineTo(st[i][0], st[i][1]);
    ctx.stroke();
  }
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
      sketchState.strokes.push(sketchState.activeStroke);
    }
    sketchState.activeStroke = null;
    redrawSketchCanvas();
  };
  canvas.addEventListener('pointerup', endStroke);
  canvas.addEventListener('pointercancel', endStroke);

  $('sc-onion-toggle')?.addEventListener('change', (e) => {
    sketchState.onionSkinning = !!e.target.checked;
    redrawSketchCanvas();
  });

  $('btn-sketch-commit')?.addEventListener('click', async () => {
    const pts = (sketchState.strokes.at(-1) ?? [[40, 120], [180, 90]]).map(([sx, sy]) => [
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
    getState: () => ({ ...sketchState }),
    redraw: redrawSketchCanvas,
  };
}
