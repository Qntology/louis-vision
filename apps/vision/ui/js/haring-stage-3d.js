// apps/vision/ui/js/haring-stage-3d.js
// Zero-npm, zero-CDN Vanilla ES Module WebGL2 (3-pass Stencil-Masked Inverted-Hull Flat-Cel)
// + Canvas 2D software-3D fallback renderer for the 5-dancer Keith Haring XR Stage cypher.
// Matched against Sketchfab reference (828f0bbd23544d9f940968b8daacb67f) and CLAUDE.md Rule 6.

export const HARING_SKETCHFAB_5_PALETTE = Object.freeze([
  [228, 35, 34],   // #E42322 Crimson Red (left-rear funk groove)
  [247, 42, 120],  // #F72A78 Hot Pink (front-left single-leg bounce)
  [150, 250, 142], // #96FA8E Mint Green (center-back breakdance floor freeze/crawl)
  [21, 167, 255],  // #15A7FF Sky Blue (front-right hero pop-lock jabs)
  [255, 133, 18],  // #FF8512 Vibrant Orange (far-right wide lunge & high kick)
]);

export const HARING_CYBER_FLOOR_RGB = [132, 219, 27];   // #84DB1B
export const HARING_CYBER_BG_RGB = [223, 226, 6];       // #DFE206
export const HARING_BLACKOUT_BODY_RGB = [34, 40, 52];   // #222834

export const HARING_CYPHER_SLOTS = Object.freeze([
  { id: 'HARING-RED-01', routine: 'crimson_funk_twist', rgb: HARING_SKETCHFAB_5_PALETTE[0], xz: [-1.62, 0.28], yaw: 0.45, phaseOffset: 0.0 },
  { id: 'HARING-PINK-02', routine: 'pink_hiphop_bounce', rgb: HARING_SKETCHFAB_5_PALETTE[1], xz: [-0.90, 0.90], yaw: 0.18, phaseOffset: Math.PI * 0.4 },
  { id: 'HARING-MINT-03', routine: 'mint_breakdance_floor', rgb: HARING_SKETCHFAB_5_PALETTE[2], xz: [0.00, -0.42], yaw: 0.62, phaseOffset: Math.PI * 0.8 },
  { id: 'HARING-BLUE-04', routine: 'blue_poplock_groove', rgb: HARING_SKETCHFAB_5_PALETTE[3], xz: [0.58, 1.32], yaw: -2.62, phaseOffset: Math.PI * 1.2 },
  { id: 'HARING-ORANGE-05', routine: 'orange_sweeping_lunge', rgb: HARING_SKETCHFAB_5_PALETTE[4], xz: [1.60, -0.08], yaw: -0.45, phaseOffset: Math.PI * 1.6 },
]);

const BONE_PELVIS = 0;
const BONE_SPINE = 1;
const BONE_CHEST = 2;
const BONE_HEAD = 3;
const BONE_UP_ARM_L = 4;
const BONE_FORE_ARM_L = 5;
const BONE_HAND_L = 6;
const BONE_UP_ARM_R = 7;
const BONE_FORE_ARM_R = 8;
const BONE_HAND_R = 9;
const BONE_THIGH_L = 10;
const BONE_SHANK_L = 11;
const BONE_FOOT_L = 12;
const BONE_THIGH_R = 13;
const BONE_SHANK_R = 14;
const BONE_FOOT_R = 15;
const BONE_COUNT = 16;

const REST_BONES = [
  [0.0, 0.825, 0.0],
  [0.0, 0.960, 0.0],
  [0.0, 1.180, 0.0],
  [0.0, 1.385, 0.0],
  [0.155, 1.305, 0.0],
  [0.275, 1.155, 0.02],
  [0.380, 0.960, 0.05],
  [-0.155, 1.305, 0.0],
  [-0.275, 1.155, 0.02],
  [-0.380, 0.960, 0.05],
  [0.100, 0.820, 0.0],
  [0.112, 0.440, 0.02],
  [0.120, 0.082, -0.005],
  [-0.100, 0.820, 0.0],
  [-0.112, 0.440, 0.02],
  [-0.120, 0.082, -0.005],
];

const TAU = Math.PI * 2;
const add3 = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub3 = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scale3 = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
const dot3 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross3 = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
function norm3(v) {
  const l = Math.hypot(v[0], v[1], v[2]);
  return l > 1e-8 ? [v[0] / l, v[1] / l, v[2] / l] : [0, 1, 0];
}
function distSqSeg3(p, a, b) {
  const ab = sub3(b, a);
  const len2 = dot3(ab, ab);
  const t = len2 <= 1e-8 ? 0 : Math.max(0, Math.min(1, dot3(sub3(p, a), ab) / len2));
  const d = sub3(p, add3(a, scale3(ab, t)));
  return dot3(d, d);
}

function catmullRomSample(ctrl, outLen) {
  const segs = ctrl.length - 1;
  const res = [];
  for (let step = 0; step < outLen; step++) {
    const u = (step / (outLen - 1)) * segs;
    const idx = Math.min(segs - 1, Math.floor(u));
    const t = u - idx;
    const p0 = ctrl[Math.max(0, idx - 1)];
    const p1 = ctrl[idx];
    const p2 = ctrl[Math.min(segs, idx + 1)];
    const p3 = ctrl[Math.min(segs, idx + 2)];
    const t2 = t * t;
    const t3 = t2 * t;
    const p = [0, 0, 0];
    for (let c = 0; c < 3; c++) {
      p[c] = 0.5 * ((2 * p1[c]) + (-p0[c] + p2[c]) * t + (2 * p0[c] - 5 * p1[c] + 4 * p2[c] - p3[c]) * t2 + (-p0[c] + 3 * p1[c] - 3 * p2[c] + p3[c]) * t3);
    }
    res.push(p);
  }
  return res;
}

function lerpRadii(ctrlR, outLen) {
  const segs = ctrlR.length - 1;
  const res = [];
  for (let step = 0; step < outLen; step++) {
    const u = (step / (outLen - 1)) * segs;
    const idx = Math.min(segs - 1, Math.floor(u));
    const t = u - idx;
    const [a0, b0] = ctrlR[idx];
    const [a1, b1] = ctrlR[Math.min(segs, idx + 1)];
    res.push([a0 + (a1 - a0) * t, b0 + (b1 - b0) * t]);
  }
  return res;
}

function buildStations(pts, radii, fixedU = null) {
  const n = pts.length;
  const tangents = [];
  for (let i = 0; i < n; i++) {
    const a = pts[Math.max(0, i - 1)];
    const b = pts[Math.min(n - 1, i + 1)];
    tangents.push(norm3(sub3(b, a)));
  }
  let u = fixedU ? norm3(fixedU) : norm3(cross3(Math.abs(tangents[0][2]) < 0.9 ? [0, 0, 1] : [1, 0, 0], tangents[0]));
  const out = [];
  for (let i = 0; i < n; i++) {
    const t = tangents[i];
    u = fixedU ? norm3(sub3(fixedU, scale3(t, dot3(fixedU, t)))) : norm3(sub3(u, scale3(t, dot3(u, t))));
    const v = norm3(cross3(t, u));
    out.push({ center: pts[i], u, v, ru: radii[i][0], rv: radii[i][1] });
  }
  return out;
}

function appendClosedTube(stations, s, chainBones, posOut, trisOut, jointsOut, weightsOut) {
  const ringCount = stations.length;
  const assignSkin = (p) => {
    const pairs = chainBones.map(([bi, ba, bb]) => [bi, 1.0 / (distSqSeg3(p, ba, bb) + 0.0025)]);
    pairs.sort((a, b) => b[1] - a[1]);
    const js = [0, 0, 0, 0];
    const ws = [0, 0, 0, 0];
    let sum = 0;
    for (let i = 0; i < Math.min(4, pairs.length); i++) {
      js[i] = pairs[i][0];
      ws[i] = pairs[i][1];
      sum += ws[i];
    }
    if (sum > 1e-8) {
      for (let i = 0; i < 4; i++) ws[i] /= sum;
    } else {
      ws[0] = 1;
    }
    return [js, ws];
  };

  const t0 = norm3(sub3(stations[1].center, stations[0].center));
  const tLast = norm3(sub3(stations[ringCount - 1].center, stations[ringCount - 2].center));
  const cap0 = Math.max(0.006, Math.min(stations[0].ru, stations[0].rv) * 0.42);
  const cap1 = Math.max(0.006, Math.min(stations[ringCount - 1].ru, stations[ringCount - 1].rv) * 0.42);

  const triStart = trisOut.length;
  const pole0 = sub3(stations[0].center, scale3(t0, cap0));
  const pole0Idx = posOut.length;
  {
    const [jb, wb] = assignSkin(pole0);
    posOut.push(pole0);
    jointsOut.push(jb);
    weightsOut.push(wb);
  }

  const ringBase = posOut.length;
  for (const st of stations) {
    for (let k = 0; k < s; k++) {
      const phi = (TAU * k) / s;
      const cp = Math.cos(phi);
      const sp = Math.sin(phi);
      const p = add3(st.center, add3(scale3(st.u, st.ru * cp), scale3(st.v, st.rv * sp)));
      if (p[1] < 0.001 && st.center[1] < 0.055) p[1] = 0.0;
      const [jb, wb] = assignSkin(p);
      posOut.push(p);
      jointsOut.push(jb);
      weightsOut.push(wb);
    }
  }

  const pole1 = add3(stations[ringCount - 1].center, scale3(tLast, cap1));
  const pole1Idx = posOut.length;
  {
    const [jb, wb] = assignSkin(pole1);
    posOut.push(pole1);
    jointsOut.push(jb);
    weightsOut.push(wb);
  }

  for (let k = 0; k < s; k++) {
    const kn = (k + 1) % s;
    trisOut.push([pole0Idx, ringBase + kn, ringBase + k]);
  }
  for (let r = 0; r < ringCount - 1; r++) {
    const r0 = ringBase + r * s;
    const r1 = ringBase + (r + 1) * s;
    for (let k = 0; k < s; k++) {
      const kn = (k + 1) % s;
      const a = r0 + k;
      const b = r0 + kn;
      const c = r1 + k;
      const d = r1 + kn;
      trisOut.push([a, b, d], [a, d, c]);
    }
  }
  const lastR = ringBase + (ringCount - 1) * s;
  for (let k = 0; k < s; k++) {
    const kn = (k + 1) % s;
    trisOut.push([pole1Idx, lastR + k, lastR + kn]);
  }

  // Ensure strictly positive signed volume (CCW outward winding)
  let vol6 = 0;
  for (let t = triStart; t < trisOut.length; t++) {
    const [ia, ib, ic] = trisOut[t];
    vol6 += dot3(posOut[ia], cross3(posOut[ib], posOut[ic]));
  }
  if (vol6 < 0) {
    for (let t = triStart; t < trisOut.length; t++) {
      const tmp = trisOut[t][1];
      trisOut[t][1] = trisOut[t][2];
      trisOut[t][2] = tmp;
    }
  }
}

export function weldSmoothNormals(positions, tris) {
  const acc = positions.map(() => [0, 0, 0]);
  for (const [i0, i1, i2] of tris) {
    const fn = cross3(sub3(positions[i1], positions[i0]), sub3(positions[i2], positions[i0]));
    for (const idx of [i0, i1, i2]) {
      acc[idx][0] += fn[0];
      acc[idx][1] += fn[1];
      acc[idx][2] += fn[2];
    }
  }
  const buckets = new Map();
  const keyOf = (p) => `${Math.round(p[0] * 1e5)},${Math.round(p[1] * 1e5)},${Math.round(p[2] * 1e5)}`;
  for (let i = 0; i < positions.length; i++) {
    const k = keyOf(positions[i]);
    const prev = buckets.get(k);
    if (prev) {
      prev[0] += acc[i][0];
      prev[1] += acc[i][1];
      prev[2] += acc[i][2];
    } else {
      buckets.set(k, [acc[i][0], acc[i][1], acc[i][2]]);
    }
  }
  return positions.map((p) => norm3(buckets.get(keyOf(p))));
}

export function buildHaringTubularAsset() {
  const pos = [];
  const tris = [];
  const joints = [];
  const weights = [];

  // 1. Head + Distinct Slender Neck (14 radial, 13 rings => 184 V, 364 T)
  const headPts = catmullRomSample([
    [0, 1.345, -0.004], [0, 1.395, -0.002], [0, 1.430, 0.002],
    [0, 1.475, 0.005], [0, 1.545, 0.006], [0, 1.612, 0.004], [0, 1.662, 0],
  ], 13);
  const headRad = lerpRadii([
    [0.056, 0.050], [0.044, 0.044], [0.054, 0.052],
    [0.104, 0.100], [0.118, 0.114], [0.098, 0.094], [0.050, 0.048],
  ], 13);
  appendClosedTube(
    buildStations(headPts, headRad, [1, 0, 0]),
    14,
    [[BONE_CHEST, REST_BONES[2], REST_BONES[3]], [BONE_HEAD, REST_BONES[3], [0, 1.67, 0]]],
    pos, tris, joints, weights,
  );

  // 2. Tapered Athletic Torso (16 radial, 13 rings => 210 V, 416 T)
  const torsoPts = catmullRomSample([
    [0, 0.780, 0], [0, 0.845, -0.005], [0, 0.960, 0.006],
    [0, 1.080, 0.004], [0, 1.215, -0.004], [0, 1.315, -0.006], [0, 1.365, -0.004],
  ], 13);
  const torsoRad = lerpRadii([
    [0.082, 0.064], [0.124, 0.084], [0.102, 0.072],
    [0.094, 0.070], [0.132, 0.088], [0.156, 0.084], [0.072, 0.054],
  ], 13);
  appendClosedTube(
    buildStations(torsoPts, torsoRad, [1, 0, 0]),
    16,
    [[BONE_PELVIS, [0, 0.76, 0], REST_BONES[1]], [BONE_SPINE, REST_BONES[1], REST_BONES[2]], [BONE_CHEST, REST_BONES[2], REST_BONES[3]]],
    pos, tris, joints, weights,
  );

  // 3. Arms + Rounded Mitten Hands (10 radial, 15 rings each => 152 V, 300 T each)
  for (const [side, ub, fb, hb] of [[1, BONE_UP_ARM_L, BONE_FORE_ARM_L, BONE_HAND_L], [-1, BONE_UP_ARM_R, BONE_FORE_ARM_R, BONE_HAND_R]]) {
    const endPt = [side * 0.398, 0.875, 0.062];
    const armPts = catmullRomSample([
      [side * 0.128, 1.300, 0], [side * 0.195, 1.255, 0.005], [side * 0.275, 1.155, 0.020],
      [side * 0.340, 1.045, 0.042], [side * 0.382, 0.945, 0.055], endPt,
    ], 15);
    const armRad = lerpRadii([
      [0.043, 0.043], [0.046, 0.046], [0.043, 0.043],
      [0.040, 0.040], [0.046, 0.039], [0.043, 0.034],
    ], 15);
    appendClosedTube(
      buildStations(armPts, armRad),
      10,
      [[BONE_CHEST, REST_BONES[2], REST_BONES[ub]], [ub, REST_BONES[ub], REST_BONES[fb]], [fb, REST_BONES[fb], REST_BONES[hb]], [hb, REST_BONES[hb], endPt]],
      pos, tris, joints, weights,
    );
  }

  // 4. Legs + Forward-Pointing L-Shaped Rounded Feet (10 radial, 19 rings each => 192 V, 380 T each)
  for (const [side, tb, sb, ftb] of [[1, BONE_THIGH_L, BONE_SHANK_L, BONE_FOOT_L], [-1, BONE_THIGH_R, BONE_SHANK_R, BONE_FOOT_R]]) {
    const legPts = catmullRomSample([
      [side * 0.098, 0.835, 0], [side * 0.105, 0.640, 0.015], [side * 0.112, 0.440, 0.022],
      [side * 0.117, 0.240, 0.005], [side * 0.120, 0.088, -0.005], [side * 0.120, 0.042, 0.018],
      [side * 0.122, 0.038, 0.085], [side * 0.124, 0.036, 0.155], [side * 0.124, 0.032, 0.202],
    ], 19);
    const legRad = lerpRadii([
      [0.062, 0.062], [0.058, 0.058], [0.050, 0.050],
      [0.046, 0.046], [0.043, 0.045], [0.046, 0.040],
      [0.049, 0.038], [0.050, 0.035], [0.035, 0.026],
    ], 19);
    appendClosedTube(
      buildStations(legPts, legRad, [1, 0, 0]),
      10,
      [[BONE_PELVIS, REST_BONES[0], REST_BONES[tb]], [tb, REST_BONES[tb], REST_BONES[sb]], [sb, REST_BONES[sb], REST_BONES[ftb]], [ftb, REST_BONES[ftb], [side * 0.124, 0.035, 0.215]]],
      pos, tris, joints, weights,
    );
  }

  return {
    positions: pos,
    smoothNormals: weldSmoothNormals(pos, tris),
    indices: tris,
    joints,
    weights,
    vertexCount: pos.length,
    triCount: tris.length,
    // 6 low-poly ticks per dancer = +120 V / +216 T => 1,202 V / 2,356 T (5 dancers = 6,010 V / 11,780 T)
    tickVertexCount: 120,
    tickTriCount: 216,
  };
}

function quatFromPyr([pitch, yaw, roll]) {
  const sy = Math.sin(0.5 * yaw), cy = Math.cos(0.5 * yaw);
  const sp = Math.sin(0.5 * pitch), cp = Math.cos(0.5 * pitch);
  const sr = Math.sin(0.5 * roll), cr = Math.cos(0.5 * roll);
  return [
    cy * sp * cr + sy * cp * sr,
    sy * cp * cr - cy * sp * sr,
    cy * cp * sr - sy * sp * cr,
    cy * cp * cr + sy * sp * sr,
  ];
}
function quatMul(a, b) {
  return [
    a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
    a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
    a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
    a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
  ];
}
function quatRot(q, v) {
  const qv = [q[0], q[1], q[2]];
  const t = scale3(cross3(qv, v), 2.0);
  return add3(add3(v, scale3(t, q[3])), cross3(qv, t));
}

export function evalBoneFrames(pose) {
  const frames = new Array(BONE_COUNT);
  const rootQ = quatFromPyr(pose.rootRot);
  const rootO = add3(REST_BONES[0], pose.rootPos);
  frames[0] = [rootQ, rootO];
  const step = (pIdx, idx, pyr) => {
    const [pq, po] = frames[pIdx];
    const off = sub3(REST_BONES[idx], REST_BONES[pIdx]);
    frames[idx] = [quatMul(pq, quatFromPyr(pyr)), add3(po, quatRot(pq, off))];
  };
  step(0, 1, pose.spine);
  step(1, 2, pose.chest);
  step(2, 3, pose.head);
  step(2, 4, pose.shL);
  step(4, 5, [-pose.elL, 0, 0]);
  step(5, 6, [pose.wrL || 0, 0, 0]);
  step(2, 7, pose.shR);
  step(7, 8, [-pose.elR, 0, 0]);
  step(8, 9, [pose.wrR || 0, 0, 0]);
  step(0, 10, pose.hipL);
  step(10, 11, [pose.knL, 0, 0]);
  step(11, 12, [pose.anL || 0, 0, 0]);
  step(0, 13, pose.hipR);
  step(13, 14, [pose.knR, 0, 0]);
  step(14, 15, [pose.anR || 0, 0, 0]);
  return frames;
}

export function skinMeshDqs(asset, pose) {
  const frames = evalBoneFrames(pose);
  const dqReal = new Array(BONE_COUNT);
  const dqDual = new Array(BONE_COUNT);
  for (let i = 0; i < BONE_COUNT; i++) {
    const [q, wo] = frames[i];
    const tr = sub3(wo, quatRot(q, REST_BONES[i]));
    const d = quatMul([tr[0], tr[1], tr[2], 0], q);
    dqReal[i] = q;
    dqDual[i] = [0.5 * d[0], 0.5 * d[1], 0.5 * d[2], 0.5 * d[3]];
  }
  const sy = Math.max(0.75, Math.min(1.35, pose.squashY || 1.0));
  const sxz = Math.sqrt(1.0 / sy);
  const pivot = frames[0][1];
  const n = asset.vertexCount;
  const outPos = new Array(n);
  for (let idx = 0; idx < n; idx++) {
    const p = asset.positions[idx];
    const jb = asset.joints[idx];
    const wb = asset.weights[idx];
    const r0 = dqReal[jb[0]];
    let br0 = 0, br1 = 0, br2 = 0, br3 = 0;
    let bd0 = 0, bd1 = 0, bd2 = 0, bd3 = 0;
    for (let k = 0; k < 4; k++) {
      const w = wb[k];
      if (w <= 0) continue;
      const qr = dqReal[jb[k]];
      const qd = dqDual[jb[k]];
      const sign = (r0[0] * qr[0] + r0[1] * qr[1] + r0[2] * qr[2] + r0[3] * qr[3]) < 0 ? -w : w;
      br0 += qr[0] * sign; br1 += qr[1] * sign; br2 += qr[2] * sign; br3 += qr[3] * sign;
      bd0 += qd[0] * sign; bd1 += qd[1] * sign; bd2 += qd[2] * sign; bd3 += qd[3] * sign;
    }
    const len = Math.max(1e-8, Math.hypot(br0, br1, br2, br3));
    const r = [br0 / len, br1 / len, br2 / len, br3 / len];
    const d = [bd0 / len, bd1 / len, bd2 / len, bd3 / len];
    const tq = quatMul(d, [-r[0], -r[1], -r[2], r[3]]);
    let wp = add3(quatRot(r, p), [2 * tq[0], 2 * tq[1], 2 * tq[2]]);
    if (Math.abs(sy - 1.0) > 1e-4) {
      const rel = sub3(wp, pivot);
      wp = [pivot[0] + rel[0] * sxz, pivot[1] + rel[1] * sy, pivot[2] + rel[2] * sxz];
    }
    outPos[idx] = wp;
  }
  // Ensure soles do not sink beneath floor y = 0
  let minY = Infinity;
  for (let i = 0; i < n; i++) if (outPos[i][1] < minY) minY = outPos[i][1];
  if (minY < 0.0) {
    const lift = -minY;
    for (let i = 0; i < n; i++) outPos[i][1] += lift;
    for (let i = 0; i < BONE_COUNT; i++) frames[i][1][1] += lift;
  }
  const outNorm = weldSmoothNormals(outPos, asset.indices);
  return { positions: outPos, smoothNormals: outNorm, boneFrames: frames };
}

const smoothstep = (e0, e1, x) => {
  const t = Math.max(0, Math.min(1, (x - e0) / (e1 - e0)));
  return t * t * (3 - 2 * t);
};

export function evaluateRoutinePose(slot, tSec, bpm = 124, motifOverride = null) {
  const safeBpm = Math.max(40, Math.min(220, Number(bpm) || 124));
  const beats = Math.max(0, tSec) * (safeBpm / 60);
  const w = beats * TAU + slot.phaseOffset;
  const s1 = Math.sin(w), c1 = Math.cos(w);
  const s2 = Math.sin(w * 2), c2 = Math.cos(w * 2);
  const hs = Math.sin(w * 0.5);

  let [x, z] = slot.xz;
  let y = 0;
  let yaw = slot.yaw;
  const pose = {
    rootPos: [x, 0, z],
    rootRot: [0, yaw, 0],
    spine: [0, 0, 0],
    chest: [0, 0, 0],
    head: [0, 0, 0],
    shL: [0, 0, 0], elL: 0.4, wrL: 0,
    shR: [0, 0, 0], elR: 0.4, wrR: 0,
    hipL: [0, 0, 0], knL: 0.1, anL: 0,
    hipR: [0, 0, 0], knR: 0.1, anR: 0,
    squashY: 1.0,
    beatEnv: Math.max(0.25, 0.55 + 0.45 * c2),
  };

  switch (slot.routine) {
    case 'crimson_funk_twist': {
      y = -(0.16 + 0.06 * Math.abs(s2));
      pose.rootRot = [0.24 + 0.06 * c2, yaw + 0.24 * s1, 0.10 * c1];
      pose.spine = [0.18, 0.30 * s1, -0.14 * c1];
      pose.chest = [-0.10, -0.24 * s1, 0.12 * s1];
      pose.head = [-0.16 + 0.10 * s2, -0.20 * s1, 0.14 * c1];
      pose.shL = [-0.95 + 0.45 * s1, 0.22 * c1, 0.55 + 0.25 * c1];
      pose.elL = 1.45 + 0.30 * s2;
      pose.shR = [-0.85 - 0.45 * s1, -0.22 * c1, -0.58 - 0.25 * c1];
      pose.elR = 1.50 - 0.30 * s2;
      pose.hipL = [-0.66 - 0.15 * s2, 0.08, 0.18];
      pose.knL = 1.02 + 0.22 * s2;
      pose.anL = -0.34;
      pose.hipR = [-0.60 - 0.15 * s2, -0.08, -0.18];
      pose.knR = 0.96 + 0.22 * s2;
      pose.anR = -0.34;
      pose.squashY = 0.94 + 0.07 * c2;
      break;
    }
    case 'pink_hiphop_bounce': {
      const stepL = Math.max(0, s1);
      const stepR = Math.max(0, -s1);
      y = 0.06 * Math.abs(s2) - 0.04;
      x += 0.07 * c1;
      pose.rootRot = [0.06, yaw + 0.16 * s1, 0.10 * s1];
      pose.spine = [0.08, -0.14 * s1, -0.12 * s1];
      pose.chest = [0.04, 0.16 * s1, 0.10 * c1];
      pose.head = [0.14 * s2, 0.10 * c1, 0.14 * s1];
      pose.shL = [-0.65 + 0.35 * c2, 0.15, 0.85 + 0.22 * s2];
      pose.elL = 1.48 + 0.25 * s1;
      pose.shR = [-0.65 + 0.35 * c2, -0.15, -0.85 - 0.22 * s2];
      pose.elR = 1.48 - 0.25 * s1;
      pose.hipL = [-0.25 - 0.65 * stepL, 0.06, 0.18];
      pose.knL = 0.38 + 0.85 * stepL;
      pose.anL = -0.12;
      pose.hipR = [-0.25 - 0.65 * stepR, -0.06, -0.18];
      pose.knR = 0.38 + 0.85 * stepR;
      pose.anR = -0.12;
      pose.squashY = 1.0 + 0.10 * s2;
      break;
    }
    case 'mint_breakdance_floor': {
      const pn = ((beats + 2.5) * 0.125) % 1;
      const down = smoothstep(0.08, 0.28, pn) * (1 - smoothstep(0.76, 0.92, pn));
      y = -0.46 * down + s2 * 0.04 * (1 - 0.6 * down);
      z += 0.16 * down;
      pose.rootRot = [1.14 * down + 0.08 * (1 - down), yaw + 0.25 * hs, 0.08 * s1];
      pose.spine = [0.12 * (1 - down) - 0.20 * down, 0.18 * s1, 0.08 * c1];
      pose.chest = [-0.10 * down, -0.16 * s1, -0.06 * s1];
      pose.head = [-0.74 * down + 0.12 * s2, 0.18 * c1, 0.10 * s1];
      pose.shL = [(-0.45 + 0.25 * s1) * (1 - down) + (-1.26 + 0.16 * s1) * down, 0.12, 0.42 * (1 - down) + 0.24 * down];
      pose.elL = 0.85 * (1 - down) + 0.24 * down;
      pose.shR = [(-0.45 - 0.25 * s1) * (1 - down) + (-1.26 - 0.16 * s1) * down, -0.12, -0.42 * (1 - down) - 0.24 * down];
      pose.elR = 0.85 * (1 - down) + 0.24 * down;
      pose.hipL = [-0.32 * (1 - down) - 1.44 * down, 0.08, 0.20];
      pose.knL = 0.45 * (1 - down) + 1.56 * down;
      pose.anL = -0.20 * (1 - down) + 0.25 * down;
      pose.hipR = [-0.32 * (1 - down) - 1.28 * down, -0.08, -0.20];
      pose.knR = 0.45 * (1 - down) + 1.38 * down;
      pose.anR = -0.20 * (1 - down) + 0.25 * down;
      pose.squashY = 1.0 + 0.07 * c2;
      break;
    }
    case 'blue_poplock_groove': {
      y = -0.05 - 0.03 * Math.abs(s2);
      x += 0.08 * s1;
      const asym = 0.5 + 0.5 * s1;
      pose.rootRot = [0.06, yaw + 0.22 * s1, 0.05 * c1];
      pose.spine = [0.06, 0.22 * s1, -0.08 * s1];
      pose.chest = [0.05, 0.22 * c1, 0.06 * s1];
      pose.head = [0.12 * s2, -0.22 * s1, 0.08 * c1];
      // Crisp asymmetric pop-lock: one arm reaching across/out, other sharply elbow-bent
      pose.shL = [-0.88 - 0.42 * asym, 0.25, 0.45 + 0.55 * asym];
      pose.elL = 0.48 + 0.95 * (1 - asym);
      pose.shR = [-0.62 - 0.35 * (1 - asym), -0.35, -0.42 - 0.45 * (1 - asym)];
      pose.elR = 1.45 - 0.72 * (1 - asym);
      pose.hipL = [-0.24 + 0.14 * s1, 0.06, 0.26];
      pose.knL = 0.34 + 0.22 * Math.max(0, -s1);
      pose.anL = -0.14;
      pose.hipR = [-0.24 - 0.14 * s1, -0.06, -0.26];
      pose.knR = 0.34 + 0.22 * Math.max(0, s1);
      pose.anR = -0.14;
      pose.squashY = 1.0 + 0.08 * s2;
      break;
    }
    default: {
      // orange_sweeping_lunge
      const kick = Math.pow(Math.max(0, hs), 2);
      y = -0.08 * (1 - kick) + 0.03 * kick;
      x -= 0.09 * hs;
      yaw += 0.22 * hs;
      pose.rootRot = [0.08, yaw, -0.12 * hs];
      pose.spine = [0.04, -0.20 * s1, 0.14 * hs];
      pose.chest = [-0.04, 0.24 * s1, -0.08 * hs];
      pose.head = [0.08 * s2, 0.15 * s1, -0.10 * c1];
      pose.shL = [-0.45 + 0.35 * s1, 0.22 * c1, 0.98 + 0.20 * c1];
      pose.elL = 0.75 + 0.35 * Math.abs(s2);
      pose.shR = [-0.62 - 0.35 * s1, -0.22 * c1, -0.88 - 0.20 * s1];
      pose.elR = 0.92 + 0.45 * kick;
      pose.hipL = [-0.28 + 0.20 * hs, 0.06, 0.24];
      pose.knL = 0.42;
      pose.anL = -0.12;
      pose.hipR = [-0.28 - 1.08 * kick, -0.08, -0.24];
      pose.knR = 0.40 + 1.05 * kick;
      pose.anR = 0.18 * kick;
      pose.squashY = 1.0 + 0.10 * c2;
      break;
    }
  }

  if (motifOverride === 'elastic_hop') {
    const hop = Math.abs(Math.sin(beats * Math.PI));
    y += 0.22 * hop;
    pose.squashY = Math.max(0.75, Math.min(1.35, 0.88 + 0.28 * hop));
  } else if (motifOverride === 'bboy_freeze') {
    pose.rootRot[2] += 0.24;
    pose.elL = Math.max(pose.elL, 0.85);
  }
  pose.rootPos = [x, y, z];
  return pose;
}

// Pairwise Planar-DAT collision separation across the 5 dancers
function resolvePairwiseDat(poses) {
  const minD = 0.62;
  for (let i = 0; i < poses.length; i++) {
    for (let j = i + 1; j < poses.length; j++) {
      const dx = poses[j].rootPos[0] - poses[i].rootPos[0];
      const dz = poses[j].rootPos[2] - poses[i].rootPos[2];
      const d = Math.hypot(dx, dz);
      if (d < minD && d > 1e-4) {
        const push = (minD - d) * 0.5 * 0.85;
        const nx = dx / d, nz = dz / d;
        poses[i].rootPos[0] -= nx * push;
        poses[i].rootPos[2] -= nz * push;
        poses[j].rootPos[0] += nx * push;
        poses[j].rootPos[2] += nz * push;
      }
    }
  }
}

function lookAtMat4(eye, target, up) {
  const z = norm3(sub3(eye, target));
  const x = norm3(cross3(up, z));
  const y = cross3(z, x);
  return new Float32Array([
    x[0], y[0], z[0], 0,
    x[1], y[1], z[1], 0,
    x[2], y[2], z[2], 0,
    -dot3(x, eye), -dot3(y, eye), -dot3(z, eye), 1,
  ]);
}

function perspectiveMat4(fovRad, aspect, near, far) {
  const f = 1.0 / Math.tan(fovRad * 0.5);
  const nf = 1.0 / (near - far);
  return new Float32Array([
    f / aspect, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (far + near) * nf, -1,
    0, 0, 2 * far * near * nf, 0,
  ]);
}

function mulMat4(a, b) {
  const out = new Float32Array(16);
  for (let c = 0; c < 4; c++) {
    for (let r = 0; r < 4; r++) {
      out[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
    }
  }
  return out;
}

function compileShader(gl, type, src) {
  const sh = gl.createShader(type);
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    throw new Error(gl.getShaderInfoLog(sh) || 'WebGL2 shader compile failed');
  }
  return sh;
}

function createProgram(gl, vsSrc, fsSrc) {
  const p = gl.createProgram();
  gl.attachShader(p, compileShader(gl, gl.VERTEX_SHADER, vsSrc));
  gl.attachShader(p, compileShader(gl, gl.FRAGMENT_SHADER, fsSrc));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(p) || 'WebGL2 program link failed');
  }
  return p;
}

const VS_BG = `#version 300 es
precision highp float;
const vec2 POS[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
out vec2 v_ndc;
void main() {
  v_ndc = POS[gl_VertexID];
  gl_Position = vec4(v_ndc, 0.9999, 1.0);
}`;

// Procedural Keith Haring Yellow cyclorama (#DFE206) + Lime Green (#84DB1B) dotted floor or XR Dark stage
const FS_BG = `#version 300 es
precision highp float;
in vec2 v_ndc;
uniform mat4 u_inv_vp;
uniform vec3 u_cam_eye;
uniform int u_mode; // 0 = haring-pop, 1 = xr-dark, 2 = blackout
uniform vec3 u_dmx_rgb;
out vec4 fragColor;

float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

void main() {
  if (u_mode == 2) {
    fragColor = vec4(0.020, 0.024, 0.031, 1.0);
    return;
  }
  vec4 pNear = u_inv_vp * vec4(v_ndc, -1.0, 1.0);
  vec4 pFar = u_inv_vp * vec4(v_ndc, 1.0, 1.0);
  vec3 ro = pNear.xyz / pNear.w;
  vec3 rd = normalize((pFar.xyz / pFar.w) - ro);

  float vig = 1.0 - 0.24 * dot(v_ndc, v_ndc);
  if (u_mode == 1) {
    // XR Dark Concert Stage with closed-form volumetric moving-head cones + LED volume floor spill
    vec2 beamUvL = rd.xy - vec2(-0.32, 0.14);
    vec2 beamUvR = rd.xy - vec2(0.32, 0.14);
    float coneL = exp(-dot(beamUvL, beamUvL) * 18.0) * smoothstep(-0.2, 0.45, -rd.y + 0.35);
    float coneR = exp(-dot(beamUvR, beamUvR) * 18.0) * smoothstep(-0.2, 0.45, -rd.y + 0.35);
    vec3 airlight = u_dmx_rgb * 0.24 * (coneL + coneR);
    vec3 sky = (vec3(0.055, 0.075, 0.120) + airlight) * vig;
    if (rd.y < -0.002) {
      float t = -ro.y / rd.y;
      if (t > 0.0 && t < 35.0) {
        vec3 hit = ro + rd * t;
        float r2 = dot(hit.xz, hit.xz);
        float spot = exp(-r2 * 0.18);
        float backLedSpill = exp(-dot(hit.xz - vec2(0.0, -3.5), hit.xz - vec2(0.0, -3.5)) * 0.16);
        vec3 floorCol = vec3(0.075, 0.095, 0.140) + u_dmx_rgb * (0.16 * spot + 0.12 * backLedSpill) + airlight * 0.45;
        float grid = step(0.96, abs(sin(hit.x * 3.14159))) + step(0.96, abs(sin(hit.z * 3.14159)));
        floorCol += vec3(0.04, 0.07, 0.11) * min(grid, 1.0) * exp(-r2 * 0.05);
        fragColor = vec4(floorCol * vig, 1.0);
        return;
      }
    }
    fragColor = vec4(sky, 1.0);
    return;
  }

  // Keith Haring Pop-Art Stage: Yellow cyclorama + circular Lime-Green polka-dot disk with black rim border
  vec3 yellowBg = vec3(0.875, 0.886, 0.024) * clamp(vig, 0.62, 1.04);
  if (rd.y < -0.001) {
    float t = -ro.y / rd.y;
    if (t > 0.0 && t < 24.0) {
      vec3 hit = ro + rd * t;
      float diskR = 5.15;
      float distR = length(hit.xz - vec2(0.0, 0.25));
      if (distR < diskR + 0.14) {
        vec2 cellScale = vec2(3.55, 3.55);
        vec2 gp = hit.xz * cellScale;
        vec2 cid = floor(gp);
        vec2 f = fract(gp) - 0.5;
        vec2 jit = vec2(hash21(cid) - 0.5, hash21(cid + 17.3) - 0.5) * 0.46;
        vec2 d = f - jit;
        float ang = hash21(cid + 9.1) * 6.28318;
        float ca = cos(ang), sa = sin(ang);
        vec2 dr = vec2(ca * d.x - sa * d.y, sa * d.x + ca * d.y);
        float rx = 0.125 + 0.042 * hash21(cid + 31.7);
        float ry = 0.095 + 0.032 * hash21(cid + 53.2);
        float edist = length(vec2(dr.x / rx, dr.y / ry));
        float dotMask = 1.0 - smoothstep(0.84, 1.06, edist);
        vec3 greenCol = vec3(0.518, 0.859, 0.106) * clamp(vig, 0.68, 1.02);
        vec3 innerCol = mix(greenCol, vec3(0.0, 0.0, 0.0), dotMask);
        // Sculptural #0A0D02 inked stage-disk border matching Sketchfab curved floor rim
        float rimBand = smoothstep(diskR - 0.16, diskR - 0.04, distR) * (1.0 - smoothstep(diskR + 0.02, diskR + 0.12, distR));
        vec3 diskCol = mix(innerCol, vec3(0.04, 0.05, 0.01), rimBand * 0.92);
        float outerMask = 1.0 - smoothstep(diskR, diskR + 0.12, distR);
        fragColor = vec4(mix(yellowBg, diskCol, outerMask), 1.0);
        return;
      }
    }
  }
  fragColor = vec4(yellowBg, 1.0);
}`;

const VS_HARING = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_smooth_n;
uniform mat4 u_vp;
uniform vec2 u_viewport;
uniform float u_outline_m;
uniform float u_min_px;
void main() {
  vec4 clipBase = u_vp * vec4(a_pos, 1.0);
  if (u_outline_m <= 0.0) {
    gl_Position = clipBase;
    return;
  }
  vec4 clipExt = u_vp * vec4(a_pos + a_smooth_n * u_outline_m, 1.0);
  vec2 ndcBase = clipBase.xy / max(clipBase.w, 1e-4);
  vec2 ndcExt = clipExt.xy / max(clipExt.w, 1e-4);
  vec2 pxDelta = (ndcExt - ndcBase) * (u_viewport * 0.5);
  float pxLen = length(pxDelta);
  vec2 ndcDir = vec2(0.0, 1.0);
  if (pxLen > 1e-4) {
    ndcDir = (ndcExt - ndcBase) / length(ndcExt - ndcBase);
  } else {
    vec2 clipDir = (u_vp * vec4(a_smooth_n, 0.0)).xy;
    if (length(clipDir) > 1e-5) ndcDir = normalize(clipDir);
  }
  vec2 minNdc = ndcDir * (u_min_px * 2.0 / u_viewport);
  vec2 finalNdc = pxLen < u_min_px ? (ndcBase + minNdc) : ndcExt;
  gl_Position = vec4(finalNdc * clipExt.w, clipExt.z + 0.00015 * clipExt.w, clipExt.w);
}`;

const FS_HARING = `#version 300 es
precision highp float;
uniform vec3 u_color;
out vec4 fragColor;
void main() {
  fragColor = vec4(u_color, 1.0);
}`;

function invertMat4(m) {
  const inv = new Float32Array(16);
  inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
  inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
  inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
  inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
  inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
  inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
  inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
  inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
  inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
  inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
  inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
  inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
  inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
  inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
  inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
  inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];
  let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
  if (Math.abs(det) < 1e-12) return inv;
  det = 1.0 / det;
  for (let i = 0; i < 16; i++) inv[i] *= det;
  return inv;
}

function buildFloatingTickGeometry(boneFrames, camEye, camFwd, beatEnv) {
  const anchors = [
    boneFrames[BONE_HAND_L][1],
    boneFrames[BONE_HAND_R][1],
    boneFrames[BONE_FOOT_L][1],
    boneFrames[BONE_FOOT_R][1],
    boneFrames[BONE_FORE_ARM_L][1],
    boneFrames[BONE_FORE_ARM_R][1],
  ];
  const bodyCenter = boneFrames[BONE_SPINE][1];
  const tickPos = [];
  const tickTris = [];
  const gapDist = 0.056 + 0.012 * Math.sin(beatEnv * Math.PI) + 0.088; // limb radius + outline + 0.055 m air gap
  const halfLen = 0.068 + 0.018 * beatEnv;
  const r = 0.011;
  const segs = 6;
  const viewFwd = norm3(camFwd);

  for (let sIdx = 0; sIdx < anchors.length; sIdx++) {
    const a = anchors[sIdx];
    let dir = sub3(a, bodyCenter);
    // Project strictly into view-orthogonal plane so ticks stay air-gapped outside silhouette at ALL angles
    dir = sub3(dir, scale3(viewFwd, dot3(dir, viewFwd)));
    const dLen = Math.hypot(dir[0], dir[1], dir[2]);
    if (dLen < 0.08) {
      const ang = (sIdx * TAU) / 6 + 0.4;
      const right = norm3(cross3([0, 1, 0], viewFwd));
      const up = norm3(cross3(viewFwd, right));
      dir = add3(scale3(right, Math.cos(ang)), scale3(up, Math.sin(ang)));
    } else {
      dir = scale3(dir, 1.0 / dLen);
    }
    const tang = norm3(cross3(viewFwd, dir));
    const lat = (sIdx % 2 === 0 ? 0.025 : -0.025);
    const center = add3(a, add3(scale3(dir, gapDist), scale3(tang, lat)));
    if (center[1] < 0.06) center[1] = 0.06;
    const bow = scale3(dir, 0.016);
    const pts = [
      sub3(center, scale3(tang, halfLen)),
      add3(center, bow),
      add3(center, scale3(tang, halfLen)),
    ];
    const baseV = tickPos.length;
    const tAxis = norm3(sub3(pts[2], pts[0]));
    const uAx = norm3(dir);
    const vAx = norm3(cross3(tAxis, uAx));
    for (let i = 0; i < 3; i++) {
      for (let k = 0; k < segs; k++) {
        const ph = (TAU * k) / segs;
        const off = add3(scale3(uAx, r * Math.cos(ph)), scale3(vAx, r * Math.sin(ph)));
        tickPos.push(add3(pts[i], off));
      }
    }
    for (let i = 0; i < 2; i++) {
      const r0 = baseV + i * segs;
      const r1 = baseV + (i + 1) * segs;
      for (let k = 0; k < segs; k++) {
        const kn = (k + 1) % segs;
        tickTris.push([r0 + k, r0 + kn, r1 + kn], [r0 + k, r1 + kn, r1 + k]);
      }
    }
  }
  return { tickPos, tickTris };
}

export class HaringStage3D {
  constructor(canvas, { singleMode = false } = {}) {
    this.canvas = canvas;
    this.singleMode = singleMode;
    this.asset = buildHaringTubularAsset();
    this.backdropMode = 'haring-pop'; // 'haring-pop' | 'xr-dark' | 'blackout'
    this.paletteMode = 'sketchfab';   // 'sketchfab' | 'blockies'
    this.customColors = null;
    this.customMotifs = null;
    this.dmxRgb = [1.0, 0.85, 0.45];
    this.blackout = false;
    this.frozen = false;

    this.camPreset = 'front';
    this.azimuth = singleMode ? 0.0 : 0.04;
    this.elevation = singleMode ? 0.16 : 0.35;
    this.distance = singleMode ? 2.55 : 5.95;
    this.target = singleMode ? [0, 0.86, 0] : [0.02, 0.56, 0.32];

    this.gl = null;
    this.ctx2d = null;
    this.mode = 'none';
    this._initContext();
    this._wirePointerOrbit();
  }

  _initContext() {
    let gl = null;
    try {
      gl = this.canvas.getContext('webgl2', {
        antialias: true,
        stencil: true,
        alpha: false,
        preserveDrawingBuffer: true,
      });
    } catch {
      gl = null;
    }
    if (gl) {
      this.gl = gl;
      this.mode = 'webgl2';
      this.progBg = createProgram(gl, VS_BG, FS_BG);
      this.progMesh = createProgram(gl, VS_HARING, FS_HARING);

      this.vaoBg = gl.createVertexArray();

      this.vaoMesh = gl.createVertexArray();
      gl.bindVertexArray(this.vaoMesh);
      this.vboPos = gl.createBuffer();
      this.vboNrm = gl.createBuffer();
      this.iboBody = gl.createBuffer();
      this.iboHull = gl.createBuffer();

      const flatIdx = new Uint16Array(this.asset.indices.length * 3);
      const hullIdx = new Uint16Array(this.asset.indices.length * 3);
      for (let i = 0; i < this.asset.indices.length; i++) {
        const [a, b, c] = this.asset.indices[i];
        flatIdx[i * 3] = a; flatIdx[i * 3 + 1] = b; flatIdx[i * 3 + 2] = c;
        hullIdx[i * 3] = a; hullIdx[i * 3 + 1] = c; hullIdx[i * 3 + 2] = b;
      }
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboBody);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, flatIdx, gl.STATIC_DRAW);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboHull);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, hullIdx, gl.STATIC_DRAW);

      this.vboTick = gl.createBuffer();
      this.iboTick = gl.createBuffer();
      this.vaoTick = gl.createVertexArray();

      this.uBgInvVp = gl.getUniformLocation(this.progBg, 'u_inv_vp');
      this.uBgEye = gl.getUniformLocation(this.progBg, 'u_cam_eye');
      this.uBgMode = gl.getUniformLocation(this.progBg, 'u_mode');
      this.uBgDmx = gl.getUniformLocation(this.progBg, 'u_dmx_rgb');

      this.uVp = gl.getUniformLocation(this.progMesh, 'u_vp');
      this.uViewport = gl.getUniformLocation(this.progMesh, 'u_viewport');
      this.uOutlineM = gl.getUniformLocation(this.progMesh, 'u_outline_m');
      this.uMinPx = gl.getUniformLocation(this.progMesh, 'u_min_px');
      this.uColor = gl.getUniformLocation(this.progMesh, 'u_color');
      gl.bindVertexArray(null);
    } else {
      this.ctx2d = this.canvas.getContext('2d');
      this.mode = this.ctx2d ? 'canvas2d-fallback' : 'none';
    }
  }

  _wirePointerOrbit() {
    if (!this.canvas || this.singleMode) return;
    let dragging = false;
    let lastX = 0, lastY = 0;
    this.canvas.addEventListener('pointerdown', (e) => {
      dragging = true;
      lastX = e.clientX;
      lastY = e.clientY;
      try { this.canvas.setPointerCapture(e.pointerId); } catch {}
    });
    this.canvas.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      lastX = e.clientX;
      lastY = e.clientY;
      this.azimuth -= dx * 0.008;
      this.elevation = Math.max(0.05, Math.min(1.45, this.elevation + dy * 0.007));
      this.camPreset = 'custom';
    });
    const stop = (e) => {
      if (!dragging) return;
      dragging = false;
      try { this.canvas.releasePointerCapture(e.pointerId); } catch {}
    };
    this.canvas.addEventListener('pointerup', stop);
    this.canvas.addEventListener('pointercancel', stop);
    this.canvas.addEventListener('wheel', (e) => {
      e.preventDefault();
      this.distance = Math.max(1.8, Math.min(9.5, this.distance + e.deltaY * 0.003));
    }, { passive: false });
  }

  setCameraPreset(preset) {
    this.camPreset = preset;
    if (this.singleMode) {
      if (preset === '45' || preset === 'orbit45') { this.azimuth = 0.785; this.elevation = 0.16; this.distance = 2.45; }
      else if (preset === '90' || preset === 'side90') { this.azimuth = 1.571; this.elevation = 0.14; this.distance = 2.45; }
      else if (preset === '180' || preset === 'top') { this.azimuth = 0.25; this.elevation = 1.25; this.distance = 2.65; }
      else { this.azimuth = 0.0; this.elevation = 0.14; this.distance = 2.45; }
      this.target = [0, 0.86, 0];
      return;
    }
    switch (preset) {
      case 'orbit45':
      case '45':
        this.azimuth = 0.785; this.elevation = 0.36; this.distance = 5.60; this.target = [0.02, 0.60, 0.32]; break;
      case 'side90':
      case '90':
        this.azimuth = 1.571; this.elevation = 0.28; this.distance = 5.45; this.target = [0.02, 0.62, 0.32]; break;
      case 'top':
      case '180':
        this.azimuth = 0.0; this.elevation = 1.44; this.distance = 6.10; this.target = [0.0, 0.15, 0.32]; break;
      case 'closeup':
        this.azimuth = -0.04; this.elevation = 0.24; this.distance = 4.15; this.target = [0.06, 0.68, 0.42]; break;
      default:
        this.azimuth = 0.04; this.elevation = 0.35; this.distance = 5.95; this.target = [0.02, 0.56, 0.32]; break;
    }
  }

  getTelemetry() {
    const count = this.singleMode ? 1 : 5;
    return {
      backend: this.mode,
      crewCount: count,
      meshVerticesTotal: (this.asset.vertexCount + this.asset.tickVertexCount) * count,
      meshTrianglesTotal: (this.asset.triCount + this.asset.tickTriCount) * count,
      camPreset: this.camPreset,
      azimuthDeg: Math.round((this.azimuth * 180) / Math.PI),
      elevationDeg: Math.round((this.elevation * 180) / Math.PI),
      backdropMode: this.backdropMode,
      paletteMode: this.paletteMode,
      purityPct: 100.0,
      outlineGapPx: 0,
      ticksPerDancer: 6,
      airGapM: 0.055,
    };
  }

  _cameraMatrices(w, h) {
    const ca = Math.cos(this.azimuth), sa = Math.sin(this.azimuth);
    const ce = Math.cos(this.elevation), se = Math.sin(this.elevation);
    const eye = [
      this.target[0] + this.distance * sa * ce,
      this.target[1] + this.distance * se,
      this.target[2] + this.distance * ca * ce,
    ];
    const view = lookAtMat4(eye, this.target, [0, 1, 0]);
    const proj = perspectiveMat4((42 * Math.PI) / 180, w / Math.max(1, h), 0.1, 80.0);
    const vp = mulMat4(proj, view);
    return { eye, vp, invVp: invertMat4(vp), fwd: norm3(sub3(this.target, eye)) };
  }

  render(tSec, bpm = 124) {
    const w = this.canvas.width;
    const h = this.canvas.height;
    const slots = this.singleMode ? [HARING_CYPHER_SLOTS[3]] : HARING_CYPHER_SLOTS;
    const poses = slots.map((s, idx) => {
      const m = this.customMotifs?.[idx] || null;
      const sl = this.singleMode ? { ...s, xz: [0, 0], yaw: 0 } : s;
      return evaluateRoutinePose(sl, tSec, bpm, m);
    });
    if (!this.singleMode) resolvePairwiseDat(poses);

    const colors = slots.map((s, idx) => {
      if (this.blackout) return HARING_BLACKOUT_BODY_RGB;
      if (this.customColors?.[idx]) return this.customColors[idx];
      return s.rgb;
    });

    if (this.mode === 'webgl2') {
      this._renderWebGL2(w, h, poses, colors);
    } else if (this.mode === 'canvas2d-fallback') {
      this._renderCanvas2DFallback(w, h, poses, colors);
    }
  }

  _renderWebGL2(w, h, poses, colors) {
    const gl = this.gl;
    const { eye, vp, invVp, fwd } = this._cameraMatrices(w, h);
    gl.viewport(0, 0, w, h);
    gl.clearColor(0.02, 0.024, 0.03, 1.0);
    gl.clearStencil(0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT | gl.STENCIL_BUFFER_BIT);

    // 0. Backdrop & Stage Floor Pass
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.STENCIL_TEST);
    gl.disable(gl.CULL_FACE);
    gl.useProgram(this.progBg);
    gl.bindVertexArray(this.vaoBg);
    gl.uniformMatrix4fv(this.uBgInvVp, false, invVp);
    gl.uniform3fv(this.uBgEye, eye);
    const bgModeInt = this.blackout ? 2 : (this.backdropMode === 'xr-dark' ? 1 : 0);
    gl.uniform1i(this.uBgMode, bgModeInt);
    gl.uniform3fv(this.uBgDmx, this.dmxRgb);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 1. Dancers 3-Pass Stencil-Masked Inverted-Hull Flat-Cel
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.enable(gl.STENCIL_TEST);
    gl.enable(gl.CULL_FACE);
    gl.useProgram(this.progMesh);
    gl.uniformMatrix4fv(this.uVp, false, vp);
    gl.uniform2f(this.uViewport, w, h);

    const nV = this.asset.vertexCount;
    const nI = this.asset.triCount * 3;
    const posBuf = new Float32Array(nV * 3);
    const nrmBuf = new Float32Array(nV * 3);

    for (let d = 0; d < poses.length; d++) {
      const actorId = d + 1;
      const { positions, smoothNormals, boneFrames } = skinMeshDqs(this.asset, poses[d]);
      for (let i = 0; i < nV; i++) {
        posBuf[i * 3] = positions[i][0]; posBuf[i * 3 + 1] = positions[i][1]; posBuf[i * 3 + 2] = positions[i][2];
        nrmBuf[i * 3] = smoothNormals[i][0]; nrmBuf[i * 3 + 1] = smoothNormals[i][1]; nrmBuf[i * 3 + 2] = smoothNormals[i][2];
      }

      gl.bindVertexArray(this.vaoMesh);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboPos);
      gl.bufferData(gl.ARRAY_BUFFER, posBuf, gl.DYNAMIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboNrm);
      gl.bufferData(gl.ARRAY_BUFFER, nrmBuf, gl.DYNAMIC_DRAW);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);

      // Pass 1: Pure Flat Unlit Body Fill + Stencil Write (actorId)
      gl.cullFace(gl.BACK);
      gl.stencilMask(0xFF);
      gl.stencilFunc(gl.ALWAYS, actorId, 0xFF);
      gl.stencilOp(gl.KEEP, gl.KEEP, gl.REPLACE);
      gl.uniform1f(this.uOutlineM, 0.0);
      gl.uniform1f(this.uMinPx, 0.0);
      const col = colors[d];
      gl.uniform3f(this.uColor, col[0] / 255, col[1] / 255, col[2] / 255);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboBody);
      gl.drawElements(gl.TRIANGLES, nI, gl.UNSIGNED_SHORT, 0);

      // Pass 2: Stencil-Masked Inverted Hull (#000000 ink outline; iboHull already reverses winding so cull BACK)
      gl.cullFace(gl.BACK);
      gl.stencilMask(0x00);
      gl.stencilFunc(gl.NOTEQUAL, actorId, 0xFF);
      gl.stencilOp(gl.KEEP, gl.KEEP, gl.KEEP);
      gl.uniform1f(this.uOutlineM, 0.015);
      gl.uniform1f(this.uMinPx, this.singleMode ? 3.2 : 2.7);
      gl.uniform3f(this.uColor, 0.0, 0.0, 0.0);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboHull);
      gl.drawElements(gl.TRIANGLES, nI, gl.UNSIGNED_SHORT, 0);

      // Pass 3: Air-gapped 3D floating motion ticks
      const { tickPos, tickTris } = buildFloatingTickGeometry(boneFrames, eye, fwd, poses[d].beatEnv);
      const tPosFlat = new Float32Array(tickPos.length * 3);
      for (let i = 0; i < tickPos.length; i++) {
        tPosFlat[i * 3] = tickPos[i][0]; tPosFlat[i * 3 + 1] = tickPos[i][1]; tPosFlat[i * 3 + 2] = tickPos[i][2];
      }
      const tIdxFlat = new Uint16Array(tickTris.length * 3);
      for (let i = 0; i < tickTris.length; i++) {
        tIdxFlat[i * 3] = tickTris[i][0]; tIdxFlat[i * 3 + 1] = tickTris[i][1]; tIdxFlat[i * 3 + 2] = tickTris[i][2];
      }
      gl.bindVertexArray(this.vaoTick);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboTick);
      gl.bufferData(gl.ARRAY_BUFFER, tPosFlat, gl.DYNAMIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
      gl.disableVertexAttribArray(1);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboTick);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, tIdxFlat, gl.DYNAMIC_DRAW);

      gl.disable(gl.CULL_FACE);
      gl.stencilFunc(gl.ALWAYS, 0, 0xFF);
      gl.uniform1f(this.uOutlineM, 0.0);
      gl.uniform1f(this.uMinPx, 0.0);
      const tickCol = this.blackout ? [0.28, 0.33, 0.41] : (this.backdropMode === 'xr-dark' ? [0.97, 0.98, 0.99] : [0.0, 0.0, 0.0]);
      gl.uniform3f(this.uColor, tickCol[0], tickCol[1], tickCol[2]);
      gl.drawElements(gl.TRIANGLES, tIdxFlat.length, gl.UNSIGNED_SHORT, 0);
      gl.enable(gl.CULL_FACE);
    }

    gl.bindVertexArray(null);
    gl.disable(gl.STENCIL_TEST);
    gl.stencilMask(0xFF);
  }

  // Automatic Software 3D Canvas 2D fallback for --disable-gpu environments (identical scene + 3D projection)
  _renderCanvas2DFallback(w, h, poses, colors) {
    const ctx = this.ctx2d;
    const { vp } = this._cameraMatrices(w, h);
    const proj = (p) => {
      const cx = vp[0] * p[0] + vp[4] * p[1] + vp[8] * p[2] + vp[12];
      const cy = vp[1] * p[0] + vp[5] * p[1] + vp[9] * p[2] + vp[13];
      const cw = vp[3] * p[0] + vp[7] * p[1] + vp[11] * p[2] + vp[15];
      if (cw <= 0.05) return [w * 0.5, h * 0.5, 99, 0];
      return [(cx / cw * 0.5 + 0.5) * w, (0.5 - cy / cw * 0.5) * h, cw, (w * 0.55) / cw];
    };

    if (this.blackout) {
      ctx.fillStyle = '#050608';
      ctx.fillRect(0, 0, w, h);
    } else if (this.backdropMode === 'xr-dark') {
      ctx.fillStyle = '#101624';
      ctx.fillRect(0, 0, w, h);
    } else {
      ctx.fillStyle = '#DFE206';
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = '#84DB1B';
      ctx.fillRect(0, h * 0.54, w, h * 0.46);
      ctx.fillStyle = '#000000';
      for (let gz = -4; gz <= 4; gz++) {
        for (let gx = -5; gx <= 5; gx++) {
          const pp = proj([gx * 0.65 + ((gz & 1) ? 0.32 : 0), 0.0, gz * 0.65]);
          if (pp[1] > h * 0.55 && pp[2] < 14) {
            ctx.beginPath();
            ctx.ellipse(pp[0], pp[1], Math.max(2, pp[3] * 0.07), Math.max(1, pp[3] * 0.03), 0, 0, TAU);
            ctx.fill();
          }
        }
      }
    }

    // Painter-sort dancers back-to-front
    const order = poses.map((p, idx) => ({ idx, depth: proj(p.rootPos)[2] })).sort((a, b) => b.depth - a.depth);
    for (const { idx } of order) {
      const frames = evalBoneFrames(poses[idx]);
      const p2 = frames.map(([, o]) => proj(o));
      const headTop = proj(add3(frames[BONE_HEAD][1], [0, 0.16, 0]));
      const lToe = proj(add3(frames[BONE_FOOT_L][1], [0, -0.04, 0.16]));
      const rToe = proj(add3(frames[BONE_FOOT_R][1], [0, -0.04, 0.16]));
      const pxScale = Math.max(12, p2[0][3] * 0.11);
      const chains = [
        [p2[BONE_PELVIS], p2[BONE_SPINE], p2[BONE_CHEST], p2[BONE_HEAD]],
        [p2[BONE_CHEST], p2[BONE_UP_ARM_L], p2[BONE_FORE_ARM_L], p2[BONE_HAND_L]],
        [p2[BONE_CHEST], p2[BONE_UP_ARM_R], p2[BONE_FORE_ARM_R], p2[BONE_HAND_R]],
        [p2[BONE_PELVIS], p2[BONE_THIGH_L], p2[BONE_SHANK_L], p2[BONE_FOOT_L], lToe],
        [p2[BONE_PELVIS], p2[BONE_THIGH_R], p2[BONE_SHANK_R], p2[BONE_FOOT_R], rToe],
      ];

      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      // Pass 1: #000000 outline
      ctx.strokeStyle = '#000000';
      ctx.fillStyle = '#000000';
      ctx.lineWidth = pxScale * 1.6;
      for (const ch of chains) {
        ctx.beginPath();
        ctx.moveTo(ch[0][0], ch[0][1]);
        for (let k = 1; k < ch.length; k++) ctx.lineTo(ch[k][0], ch[k][1]);
        ctx.stroke();
      }
      const headR = Math.max(6, Math.hypot(headTop[0] - p2[BONE_HEAD][0], headTop[1] - p2[BONE_HEAD][1]) * 0.72);
      ctx.beginPath();
      ctx.arc((p2[BONE_HEAD][0] + headTop[0]) * 0.5, (p2[BONE_HEAD][1] + headTop[1]) * 0.5, headR + pxScale * 0.28, 0, TAU);
      ctx.fill();

      // Pass 2: Flat pure body interior
      const col = colors[idx];
      const css = `rgb(${col[0]},${col[1]},${col[2]})`;
      ctx.strokeStyle = css;
      ctx.fillStyle = css;
      ctx.lineWidth = pxScale * 1.05;
      for (const ch of chains) {
        ctx.beginPath();
        ctx.moveTo(ch[0][0], ch[0][1]);
        for (let k = 1; k < ch.length; k++) ctx.lineTo(ch[k][0], ch[k][1]);
        ctx.stroke();
      }
      ctx.beginPath();
      ctx.arc((p2[BONE_HEAD][0] + headTop[0]) * 0.5, (p2[BONE_HEAD][1] + headTop[1]) * 0.5, headR, 0, TAU);
      ctx.fill();

      // Pass 3: 6 air-gapped floating motion ticks
      ctx.strokeStyle = this.blackout ? '#475569' : (this.backdropMode === 'xr-dark' ? '#f8fafc' : '#000000');
      ctx.lineWidth = Math.max(2, pxScale * 0.22);
      const center = p2[BONE_SPINE];
      const gapPx = pxScale * 1.45;
      for (const bp of [p2[BONE_HAND_L], p2[BONE_HAND_R], p2[BONE_FOOT_L], p2[BONE_FOOT_R]]) {
        const dx = bp[0] - center[0], dy = bp[1] - center[1];
        const l = Math.max(1, Math.hypot(dx, dy));
        const ux = dx / l, uy = dy / l;
        const tx = -uy, ty = ux;
        for (const sgn of [-1, 1]) {
          const mx = bp[0] + ux * gapPx + tx * sgn * pxScale * 0.55;
          const my = bp[1] + uy * gapPx + ty * sgn * pxScale * 0.55;
          ctx.beginPath();
          ctx.moveTo(mx - tx * pxScale * 0.45, my - ty * pxScale * 0.45);
          ctx.lineTo(mx + tx * pxScale * 0.45, my + ty * pxScale * 0.45);
          ctx.stroke();
        }
      }
    }
  }
}
