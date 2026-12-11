// Zero-NPM Viewport Spatial Gizmo, Context Bar, Eye Toggle, +48px Offset Loupe, BN-129 Steppers & BN-131 Twins.
import { bus, state } from './state.js';
import { $, clear, el } from './util.js';
import { openPanel, togglePanel } from './overlays.js';
import { setStatus } from './toast.js';

const gizmoState = {
  tool: 'translate', // 'translate' | 'rotate' | 'scale' | 'sketch'
  visible: true,
  axisPreset: 'chase',
  stepMm: 10,
  offsetMm: [0, 0, 0],
  activeTwin: 'A',
};

function updateReadout() {
  const r = $('sc-gizmo-readout');
  if (r) {
    r.textContent = `${gizmoState.tool.toUpperCase()} · Eye ${gizmoState.visible ? 'ON' : 'OFF'} · [${gizmoState.offsetMm.join(', ')}]mm · Twin ${gizmoState.activeTwin}`;
  }
}

function showLoupe(label, valueText, clientX = 320, clientY = 240) {
  const loupe = $('sc-touch-loupe');
  if (!loupe) return;
  loupe.hidden = false;
  // Offset +48px above touch/pointer target so finger never occludes precision value
  loupe.style.left = `${Math.max(12, clientX - 54)}px`;
  loupe.style.top = `${Math.max(12, clientY - 48 - 32)}px`;
  loupe.textContent = `${label}: ${valueText}`;
  clearTimeout(loupe._hideTimer);
  loupe._hideTimer = setTimeout(() => {
    loupe.hidden = true;
  }, 1100);
}

export function initScGizmo() {
  const layer = $('sc-gizmo-layer');
  if (!layer) return;

  layer.querySelectorAll('[data-sc-tool]').forEach((btn) => {
    btn.addEventListener('click', () => {
      gizmoState.tool = btn.dataset.scTool;
      layer.querySelectorAll('[data-sc-tool]').forEach((b) => {
        b.classList.toggle('active', b.dataset.scTool === gizmoState.tool);
        b.setAttribute('aria-pressed', String(b.dataset.scTool === gizmoState.tool));
      });
      const sketchLayer = $('sc-sketch-plane-layer');
      if (sketchLayer) sketchLayer.hidden = gizmoState.tool !== 'sketch';
      updateReadout();
      bus.emit('sc-tool-change', gizmoState.tool);
    });
  });

  const eyeBtn = $('sc-eye-toggle');
  if (eyeBtn) {
    eyeBtn.addEventListener('click', () => {
      gizmoState.visible = !gizmoState.visible;
      eyeBtn.setAttribute('aria-pressed', String(gizmoState.visible));
      eyeBtn.textContent = gizmoState.visible ? '👁 가시' : '🙈 숨김';
      const xrCanvas = $('stage-xr-canvas');
      if (xrCanvas) xrCanvas.style.opacity = gizmoState.visible ? '1' : '0.18';
      updateReadout();
    });
  }

  $('sc-open-drawer-btn')?.addEventListener('click', () => togglePanel('sc-char-phys-drawer'));

  // 3-Axis view orientation gizmo buttons
  layer.querySelectorAll('[data-sc-axis]').forEach((btn) => {
    btn.addEventListener('click', (e) => {
      const axis = btn.dataset.scAxis;
      gizmoState.axisPreset = axis;
      const viewSel = $('view-select');
      if (viewSel) {
        if (axis === 'Y') viewSel.value = 'top';
        else if (axis === 'X') viewSel.value = 'iso';
        else viewSel.value = 'chase';
        viewSel.dispatchEvent(new Event('change'));
      }
      showLoupe(`View ${axis}`, viewSel?.value ?? axis, e.clientX || 260, e.clientY || 180);
      setStatus(`카메라 축 정렬: ${axis}`);
    });
  });

  // BN-129 +/- Micro-steppers with >= 40px touch boxes & +48px offset loupe
  layer.querySelectorAll('[data-bn129-delta]').forEach((btn) => {
    btn.addEventListener('click', (e) => {
      const delta = Number(btn.dataset.bn129Delta) || 0;
      const axisIdx = Number(btn.dataset.bn129Axis ?? 0);
      gizmoState.offsetMm[axisIdx] = Math.max(-500, Math.min(500, gizmoState.offsetMm[axisIdx] + delta));
      updateReadout();
      showLoupe(['X', 'Y', 'Z'][axisIdx] || 'X', `${gizmoState.offsetMm[axisIdx]} mm`, e.clientX || 280, e.clientY || 220);
      bus.emit('sc-nudge', { axis: axisIdx, mm: gizmoState.offsetMm[axisIdx] });
    });
  });

  // BN-131 Twin disambiguation chips
  const twinHost = $('sc-twin-chips');
  if (twinHost) {
    clear(twinHost);
    for (const [id, label] of [['A', 'Twin-A Solid'], ['B', 'Twin-B Relief']]) {
      twinHost.append(el('button', {
        type: 'button',
        class: `vt-btn${gizmoState.activeTwin === id ? ' active' : ''}`,
        dataset: { twinChip: id },
        ariaPressed: String(gizmoState.activeTwin === id),
        text: label,
        on: {
          click: () => {
            gizmoState.activeTwin = id;
            twinHost.querySelectorAll('button').forEach((b) => {
              b.classList.toggle('active', b.dataset.twinChip === id);
              b.setAttribute('aria-pressed', String(b.dataset.twinChip === id));
            });
            updateReadout();
            openPanel('sc-char-phys-drawer');
          },
        },
      }));
    }
  }

  state.scGizmo = gizmoState;
  updateReadout();
  window.__lvScGizmo = {
    getState: () => ({ ...gizmoState, offsetMm: [...gizmoState.offsetMm] }),
    showLoupe,
  };
}
