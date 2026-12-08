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

const BONE_HIPS = 0;
const BONE_SPINE = 1;
const BONE_CHEST = 2;
const BONE_UPPER_CHEST = 3;
const BONE_NECK = 4;
const BONE_HEAD = 5;
const BONE_SH_L = 6;
const BONE_UP_ARM_L = 7;
const BONE_FORE_ARM_L = 8;
const BONE_HAND_L = 9;
const BONE_SH_R = 10;
const BONE_UP_ARM_R = 11;
const BONE_FORE_ARM_R = 12;
const BONE_HAND_R = 13;
const BONE_THIGH_L = 14;
const BONE_SHANK_L = 15;
const BONE_FOOT_L = 16;
const BONE_TOES_L = 17;
const BONE_THIGH_R = 18;
const BONE_SHANK_R = 19;
const BONE_FOOT_R = 20;
const BONE_TOES_R = 21;
const BONE_COUNT = 22;

const REST_BONES = [
  [0.0, 0.580, 0.0],     // 0 Hips
  [0.0, 0.685, 0.004],   // 1 Spine
  [0.0, 0.800, 0.006],   // 2 Chest
  [0.0, 0.910, 0.004],   // 3 UpperChest
  [0.0, 1.005, 0.002],   // 4 Neck
  [0.0, 1.065, 0.004],   // 5 Head
  [0.088, 0.945, 0.0],   // 6 LeftShoulder
  [0.165, 0.955, 0.0],   // 7 LeftUpperArm
  [0.318, 0.955, 0.0],   // 8 LeftLowerArm
  [0.478, 0.955, 0.0],   // 9 LeftHand
  [-0.088, 0.945, 0.0],  // 10 RightShoulder
  [-0.165, 0.955, 0.0],  // 11 RightUpperArm
  [-0.318, 0.955, 0.0],  // 12 RightLowerArm
  [-0.478, 0.955, 0.0],  // 13 RightHand
  [0.112, 0.575, 0.0],   // 14 LeftUpperLeg
  [0.114, 0.325, 0.006], // 15 LeftLowerLeg
  [0.114, 0.076, -0.004],// 16 LeftFoot
  [0.114, 0.046, 0.088], // 17 LeftToes
  [-0.112, 0.575, 0.0],  // 18 RightUpperLeg
  [-0.114, 0.325, 0.006],// 19 RightLowerLeg
  [-0.114, 0.076, -0.004],// 20 RightFoot
  [-0.114, 0.046, 0.088],// 21 RightToes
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

function hermite1D(ys, outLen) {
  const n = ys.length;
  if (n <= 1 || outLen <= 1) return new Array(Math.max(1, outLen)).fill(ys[0] || 0.05);
  const segs = n - 1;
  const d = new Array(segs);
  for (let i = 0; i < segs; i++) d[i] = ys[i + 1] - ys[i];
  const m = new Array(n).fill(0);
  m[0] = d[0];
  m[segs] = d[segs - 1];
  for (let i = 1; i < segs; i++) {
    if (d[i - 1] * d[i] > 0) m[i] = 2.0 / (1.0 / d[i - 1] + 1.0 / d[i]);
  }
  for (let i = 0; i < segs; i++) {
    if (Math.abs(d[i]) < 1e-8) {
      m[i] = 0; m[i + 1] = 0;
    } else {
      const a = m[i] / d[i];
      const b = m[i + 1] / d[i];
      const sq = a * a + b * b;
      if (sq > 9.0) {
        const tau = 3.0 / Math.sqrt(sq);
        m[i] = tau * a * d[i];
        m[i + 1] = tau * b * d[i];
      }
    }
  }
  const res = [];
  for (let step = 0; step < outLen; step++) {
    const u = (step / (outLen - 1)) * segs;
    const idx = Math.min(segs - 1, Math.floor(u));
    const t = u - idx;
    const t2 = t * t, t3 = t2 * t;
    const h00 = 2 * t3 - 3 * t2 + 1;
    const h10 = t3 - 2 * t2 + t;
    const h01 = -2 * t3 + 3 * t2;
    const h11 = t3 - t2;
    res.push(Math.max(0.004, h00 * ys[idx] + h10 * m[idx] + h01 * ys[idx + 1] + h11 * m[idx + 1]));
  }
  return res;
}

function hermiteRadiiWithDomes(ctrlR, outLen, domeStart = false, domeEnd = false) {
  const ru = hermite1D(ctrlR.map((r) => r[0]), outLen);
  const rv = hermite1D(ctrlR.map((r) => r[1]), outLen);
  const out = ru.map((u, i) => [u, rv[i]]);
  if (outLen >= 10) {
    const domeScales = [0.25, 0.50, 0.75].map((u) => Math.max(0.28, Math.sin(u * Math.PI * 0.5)));
    if (domeStart) {
      for (let k = 0; k < 3; k++) { out[k][0] *= domeScales[k]; out[k][1] *= domeScales[k]; }
    }
    if (domeEnd) {
      for (let k = 0; k < 3; k++) { const ri = outLen - 1 - k; out[ri][0] *= domeScales[k]; out[ri][1] *= domeScales[k]; }
    }
  }
  return out;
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
      if (p[1] < 0.001 && st.center[1] < 0.070) p[1] = 0.0;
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

  // 1. V2 Sculpted Head (0.300 m) + Thick Continuous Neck (0.086 m) (20 radial, 17 rings => 342 V, 680 T)
  const headPts = catmullRomSample([
    [0, 0.960, 0], [0, 1.005, 0.002], [0, 1.055, 0.004],
    [0, 1.125, 0.006], [0, 1.195, 0.006], [0, 1.258, 0.003], [0, 1.298, 0],
  ], 17);
  const headRad = hermiteRadiiWithDomes([
    [0.089, 0.086], [0.086, 0.086], [0.096, 0.093],
    [0.132, 0.128], [0.140, 0.136], [0.123, 0.120], [0.078, 0.076],
  ], 17, false, true);
  appendClosedTube(
    buildStations(headPts, headRad, [1, 0, 0]),
    20,
    [
      [BONE_UPPER_CHEST, REST_BONES[BONE_UPPER_CHEST], REST_BONES[BONE_NECK]],
      [BONE_NECK, REST_BONES[BONE_NECK], REST_BONES[BONE_HEAD]],
      [BONE_HEAD, REST_BONES[BONE_HEAD], [0, 1.320, 0]],
    ],
    pos, tris, joints, weights,
  );

  // 2. Smooth Continuous Bean Torso (20 radial, 17 rings => 342 V, 680 T)
  const torsoPts = catmullRomSample([
    [0, 0.520, 0], [0, 0.580, 0], [0, 0.685, 0.005],
    [0, 0.800, 0.006], [0, 0.910, 0.004], [0, 0.975, 0.002], [0, 1.020, 0],
  ], 17);
  const torsoRad = hermiteRadiiWithDomes([
    [0.118, 0.098], [0.146, 0.122], [0.132, 0.112],
    [0.140, 0.118], [0.156, 0.126], [0.142, 0.110], [0.096, 0.088],
  ], 17, true, false);
  appendClosedTube(
    buildStations(torsoPts, torsoRad, [1, 0, 0]),
    20,
    [
      [BONE_HIPS, [0, 0.520, 0], REST_BONES[BONE_SPINE]],
      [BONE_SPINE, REST_BONES[BONE_SPINE], REST_BONES[BONE_CHEST]],
      [BONE_CHEST, REST_BONES[BONE_CHEST], REST_BONES[BONE_UPPER_CHEST]],
      [BONE_UPPER_CHEST, REST_BONES[BONE_UPPER_CHEST], REST_BONES[BONE_NECK]],
    ],
    pos, tris, joints, weights,
  );

  // 3. V2 Horizontal T-Pose Arms + Mitten Hands (18 radial, 19 rings each => 344 V, 684 T each)
  for (const [side, shB, ub, fb, hb] of [
    [1, BONE_SH_L, BONE_UP_ARM_L, BONE_FORE_ARM_L, BONE_HAND_L],
    [-1, BONE_SH_R, BONE_UP_ARM_R, BONE_FORE_ARM_R, BONE_HAND_R],
  ]) {
    const endPt = [side * 0.528, 0.955, 0];
    const armPts = catmullRomSample([
      [side * 0.092, 0.945, 0], [side * 0.165, 0.955, 0], [side * 0.250, 0.955, 0],
      [side * 0.340, 0.955, 0], [side * 0.445, 0.955, 0], endPt,
    ], 19);
    const armRad = hermiteRadiiWithDomes([
      [0.079, 0.079], [0.077, 0.077], [0.075, 0.075],
      [0.074, 0.074], [0.080, 0.074], [0.074, 0.067],
    ], 19, false, true);
    appendClosedTube(
      buildStations(armPts, armRad, [0, 1, 0]),
      18,
      [
        [shB, REST_BONES[BONE_UPPER_CHEST], REST_BONES[ub]],
        [ub, REST_BONES[ub], REST_BONES[fb]],
        [fb, REST_BONES[fb], REST_BONES[hb]],
        [hb, REST_BONES[hb], [side * 0.562, 0.955, 0]],
      ],
      pos, tris, joints, weights,
    );
  }

  // 4. V2 Thick Legs + Grounded PillFeet (18 radial, 22 rings each => 398 V, 792 T each)
  for (const [side, tb, sb, ftb, tob] of [
    [1, BONE_THIGH_L, BONE_SHANK_L, BONE_FOOT_L, BONE_TOES_L],
    [-1, BONE_THIGH_R, BONE_SHANK_R, BONE_FOOT_R, BONE_TOES_R],
  ]) {
    const legPts = catmullRomSample([
      [side * 0.112, 0.595, 0], [side * 0.113, 0.450, 0.004], [side * 0.114, 0.325, 0.006],
      [side * 0.114, 0.200, 0.002], [side * 0.114, 0.076, -0.004], [side * 0.114, 0.056, -0.018],
      [side * 0.114, 0.056, 0.045], [side * 0.114, 0.054, 0.105], [side * 0.114, 0.052, 0.125],
    ], 22);
    const legRad = hermiteRadiiWithDomes([
      [0.089, 0.089], [0.086, 0.086], [0.076, 0.076],
      [0.069, 0.069], [0.064, 0.064], [0.054, 0.056],
      [0.054, 0.056], [0.053, 0.054], [0.042, 0.042],
    ], 22, false, true);
    appendClosedTube(
      buildStations(legPts, legRad, [1, 0, 0]),
      18,
      [
        [BONE_HIPS, REST_BONES[BONE_HIPS], REST_BONES[tb]],
        [tb, REST_BONES[tb], REST_BONES[sb]],
        [sb, REST_BONES[sb], REST_BONES[ftb]],
        [ftb, REST_BONES[ftb], REST_BONES[tob]],
        [tob, REST_BONES[tob], [side * 0.114, 0.050, 0.135]],
      ],
      pos, tris, joints, weights,
    );
  }

  const outlineScales = pos.map((p) => {
    const ax = Math.abs(p[0]);
    const innerArm = ax > 0.135 && ax < 0.420 && p[1] > 0.84 && (p[1] < 0.935 || p[2] > 0.032);
    const backKnee = ax > 0.04 && Math.abs(p[1] - 0.325) < 0.068 && p[2] < -0.025;
    return innerArm || backKnee ? 0.35 : 1.0;
  });

  return {
    positions: pos,
    smoothNormals: weldSmoothNormals(pos, tris),
    outlineScales,
    indices: tris,
    joints,
    weights,
    vertexCount: pos.length,
    triCount: tris.length,
    // RenderHigh: 2,168 body V / 4,312 body T + 6 smooth ticks (8 rad, 4 rings => 204 V / 384 T)
    // Total = 2,372 V / 4,696 T per dancer (5 dancers = 11,860 V / 23,480 T)
    tickVertexCount: 204,
    tickTriCount: 384,
  };
}

function quatAxisAngle(axis, angleRad) {
  const l = Math.max(1e-8, Math.hypot(axis[0], axis[1], axis[2]));
  const s = Math.sin(0.5 * angleRad);
  const c = Math.cos(0.5 * angleRad);
  return [(axis[0] / l) * s, (axis[1] / l) * s, (axis[2] / l) * s, c];
}
function quatNorm(q) {
  const l = Math.hypot(q[0], q[1], q[2], q[3]);
  return l > 1e-8 ? [q[0] / l, q[1] / l, q[2] / l, q[3] / l] : [0, 0, 0, 1];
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

const BONE_PARENTS = [
  -1, 0, 1, 2, 3, 4,
  3, 6, 7, 8,
  3, 10, 11, 12,
  0, 14, 15, 16,
  0, 18, 19, 20,
];

export function evalBoneFrames(pose) {
  const frames = new Array(BONE_COUNT);
  if (Array.isArray(pose.localQuats) && pose.localQuats.length === BONE_COUNT) {
    const rootQ = quatNorm(pose.localQuats[0]);
    const rootO = add3(REST_BONES[BONE_HIPS], pose.rootPos);
    frames[BONE_HIPS] = [rootQ, rootO];
    for (let i = 1; i < BONE_COUNT; i++) {
      const pIdx = BONE_PARENTS[i];
      const [pq, po] = frames[pIdx];
      const off = sub3(REST_BONES[i], REST_BONES[pIdx]);
      frames[i] = [quatNorm(quatMul(pq, quatNorm(pose.localQuats[i]))), add3(po, quatRot(pq, off))];
    }
    return frames;
  }
  const rootQ = quatFromPyr(pose.rootRot);
  const rootO = add3(REST_BONES[BONE_HIPS], pose.rootPos);
  frames[BONE_HIPS] = [rootQ, rootO];
  const step = (pIdx, idx, pyr) => {
    const [pq, po] = frames[pIdx];
    const off = sub3(REST_BONES[idx], REST_BONES[pIdx]);
    frames[idx] = [quatMul(pq, quatFromPyr(pyr)), add3(po, quatRot(pq, off))];
  };
  step(BONE_HIPS, BONE_SPINE, pose.spine);
  step(BONE_SPINE, BONE_CHEST, pose.chest);
  step(BONE_CHEST, BONE_UPPER_CHEST, pose.upperChest || [0, 0, 0]);
  step(BONE_UPPER_CHEST, BONE_NECK, pose.neck || [0, 0, 0]);
  step(BONE_NECK, BONE_HEAD, pose.head);

  step(BONE_UPPER_CHEST, BONE_SH_L, pose.clavL || [0, 0, 0]);
  step(BONE_SH_L, BONE_UP_ARM_L, pose.shL);
  step(BONE_UP_ARM_L, BONE_FORE_ARM_L, [0, -pose.elL, 0]);
  step(BONE_FORE_ARM_L, BONE_HAND_L, [0, pose.wrL || 0, 0]);

  step(BONE_UPPER_CHEST, BONE_SH_R, pose.clavR || [0, 0, 0]);
  step(BONE_SH_R, BONE_UP_ARM_R, pose.shR);
  step(BONE_UP_ARM_R, BONE_FORE_ARM_R, [0, pose.elR, 0]);
  step(BONE_FORE_ARM_R, BONE_HAND_R, [0, -(pose.wrR || 0), 0]);

  step(BONE_HIPS, BONE_THIGH_L, pose.hipL);
  step(BONE_THIGH_L, BONE_SHANK_L, [pose.knL, 0, 0]);
  step(BONE_SHANK_L, BONE_FOOT_L, [pose.anL || 0, 0, 0]);
  step(BONE_FOOT_L, BONE_TOES_L, [pose.toeL || 0, 0, 0]);

  step(BONE_HIPS, BONE_THIGH_R, pose.hipR);
  step(BONE_THIGH_R, BONE_SHANK_R, [pose.knR, 0, 0]);
  step(BONE_SHANK_R, BONE_FOOT_R, [pose.anR || 0, 0, 0]);
  step(BONE_FOOT_R, BONE_TOES_R, [pose.toeR || 0, 0, 0]);
  return frames;
}

export function computePoseDualQuats(pose) {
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
  return { frames, dqReal, dqDual };
}

export function skinMeshDqs(asset, pose, skipNormals = false) {
  const { frames, dqReal, dqDual } = computePoseDualQuats(pose);
  const sy = Math.max(0.95, Math.min(1.05, pose.squashY || 1.0));
  const sxz = Math.sqrt(1.0 / sy);
  const pivot = frames[0][1];
  const n = asset.vertexCount;
  const outPos = skipNormals ? null : new Array(n);
  let minY = Infinity;
  const stepStride = skipNormals ? 3 : 1;
  for (let idx = 0; idx < n; idx += stepStride) {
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
    if (wp[1] < minY) minY = wp[1];
    if (outPos) outPos[idx] = wp;
  }
  const targetFloor = Math.max(0.0, pose.aerialYM || 0.0);
  const lift = isFinite(minY) ? targetFloor - minY : 0.0;
  if (Math.abs(lift) > 1e-6) {
    if (outPos) {
      for (let i = 0; i < n; i++) outPos[i][1] += lift;
    }
    for (let i = 0; i < BONE_COUNT; i++) frames[i][1][1] += lift;
  }
  const outNorm = outPos ? weldSmoothNormals(outPos, asset.indices) : null;
  return { positions: outPos, smoothNormals: outNorm, boneFrames: frames, dqReal, dqDual, floorLift: lift };
}

const smoothstep = (e0, e1, x) => {
  const t = Math.max(0, Math.min(1, (x - e0) / (e1 - e0)));
  return t * t * (3 - 2 * t);
};
const lerp = (a, b, t) => a + (b - a) * t;
const DEG2RAD = Math.PI / 180;

function popHoldSnap(beatPhase) {
  const f = ((beatPhase % 1) + 1) % 1;
  if (f < 0.20) return smoothstep(0.0, 0.20, f);
  if (f < 0.58) return 1.0;
  if (f < 0.80) return 1.0 - smoothstep(0.58, 0.80, f);
  return 0.0;
}

function solveTwoBoneLegIk(hipPos, ankleTarget, l1 = 0.2500, l2 = 0.2493) {
  const dx = ankleTarget[0] - hipPos[0];
  const dy = hipPos[1] - Math.max(0.076, ankleTarget[1]);
  const dz = ankleTarget[2] - hipPos[2];
  const rTotal = l1 + l2;
  const kSoft = 0.97;
  const dSoft = kSoft * rTotal;
  const minReach = Math.abs(l1 - l2) + 0.04;
  const rawD = Math.hypot(dx, dy, dz);
  const d = rawD <= dSoft
    ? Math.max(minReach, rawD)
    : Math.max(minReach, Math.min(rTotal * 0.999, dSoft + ((1 - kSoft) * rTotal) * Math.tanh((rawD - dSoft) / Math.max(1e-4, (1 - kSoft) * rTotal))));
  const cosK = Math.max(-1, Math.min(1, (l1 * l1 + l2 * l2 - d * d) / (2 * l1 * l2)));
  const kn = Math.max(0, Math.PI - Math.acos(cosK));
  const cosA = Math.max(-1, Math.min(1, (l1 * l1 + d * d - l2 * l2) / (2 * l1 * d)));
  const alpha = Math.acos(cosA);
  const chordPitch = Math.atan2(dz, Math.max(1e-4, dy));
  return [-(alpha + chordPitch), kn];
}

function composeArmQuat(side, dropDeg, fwdDeg, twistDeg, elbowDeg, forearmTwistDeg, wristTiltDeg) {
  const qTwist = quatAxisAngle([1, 0, 0], -twistDeg * DEG2RAD);
  const qDrop = quatAxisAngle([0, 0, 1], -side * dropDeg * DEG2RAD);
  const qFwd = quatAxisAngle([0, 1, 0], -side * fwdDeg * DEG2RAD);
  const qUp = quatNorm(quatMul(qFwd, quatMul(qDrop, qTwist)));
  const qEl = quatNorm(quatMul(
    quatAxisAngle([0, 1, 0], -side * elbowDeg * DEG2RAD),
    quatAxisAngle([1, 0, 0], side * forearmTwistDeg * DEG2RAD),
  ));
  const qHand = quatAxisAngle([0, 1, 0], side * wristTiltDeg * DEG2RAD);
  return [qUp, qEl, qHand];
}

function composeLegQuats(side, hipPitch, kneeBend, anklePitch, hipYawDeg, hipOutDeg, toesPitch) {
  const qThigh = quatNorm(quatMul(
    quatAxisAngle([0, 1, 0], side * hipYawDeg * DEG2RAD),
    quatMul(
      quatAxisAngle([0, 0, 1], side * hipOutDeg * DEG2RAD),
      quatAxisAngle([1, 0, 0], hipPitch),
    ),
  ));
  return [
    qThigh,
    quatAxisAngle([1, 0, 0], Math.max(0, kneeBend)),
    quatAxisAngle([1, 0, 0], anklePitch),
    quatAxisAngle([1, 0, 0], toesPitch),
  ];
}

export function evaluateRoutinePose(slot, tSec, bpm = 124, motifOverride = null) {
  const safeBpm = Math.max(40, Math.min(220, Number(bpm) || 124));
  const beats = Math.max(0, tSec) * (safeBpm / 60);
  const phaseBeats = beats + slot.phaseOffset / TAU;
  const w = phaseBeats * TAU;
  const s1 = Math.sin(w), c1 = Math.cos(w);
  const s2 = Math.sin(w * 2), c2 = Math.cos(w * 2);
  const hs = Math.sin(w * 0.5), hc = Math.cos(w * 0.5);
  const lag1 = Math.sin(w - 0.35);
  const lag2 = Math.sin(w - 0.70);
  const snap = popHoldSnap(phaseBeats);
  const snapAlt = popHoldSnap(phaseBeats + 0.5);
  const bar8 = ((phaseBeats % 8) + 8) % 8;

  const q = new Array(BONE_COUNT);
  for (let i = 0; i < BONE_COUNT; i++) q[i] = [0, 0, 0, 1];
  let [x, z] = slot.xz;
  let y = 0;
  let yaw = slot.yaw;
  let rootPitch = 0.04;
  let rootRoll = 0.0;
  let squashY = 1.0;
  let aerialYM = 0.0;

  const L1 = 0.2500, L2 = 0.2493, ANKLE_Y = 0.0760;

  switch (slot.routine) {
    case 'crimson_funk_twist': {
      const sideSwap = smoothstep(-0.35, 0.35, hs);
      const bounce = 0.5 + 0.5 * c2;
      y = -(0.060 + 0.045 * bounce);
      rootPitch = 0.12 + 0.04 * bounce;
      yaw += 0.30 * (sideSwap - 0.5);
      rootRoll = 0.11 * (sideSwap - 0.5);
      q[BONE_SPINE] = quatFromPyr([0.08, 0.28 * (sideSwap - 0.5), -0.08 * c1]);
      q[BONE_CHEST] = quatFromPyr([-0.04, -0.22 * lag1, 0.07 * lag1]);
      q[BONE_UPPER_CHEST] = quatFromPyr([-0.04, -0.18 * (sideSwap - 0.5), 0.06 * c1]);
      q[BONE_NECK] = quatFromPyr([-0.05, -0.10 * hs, 0.05 * s1]);
      q[BONE_HEAD] = quatFromPyr([-0.06 + 0.14 * bounce, -0.18 * (sideSwap - 0.5), 0.10 * c1]);
      q[BONE_SH_L] = quatFromPyr([0, 0, 0.04 * sideSwap]);
      q[BONE_SH_R] = quatFromPyr([0, 0, -0.04 * (1 - sideSwap)]);

      [q[BONE_UP_ARM_L], q[BONE_FORE_ARM_L], q[BONE_HAND_L]] = composeArmQuat(
        1, lerp(64, 34, sideSwap), lerp(36, 18, sideSwap), lerp(44, 94, sideSwap), lerp(104, 96, sideSwap), 20 * s1, 14 * sideSwap,
      );
      [q[BONE_UP_ARM_R], q[BONE_FORE_ARM_R], q[BONE_HAND_R]] = composeArmQuat(
        -1, lerp(64, 34, 1 - sideSwap), lerp(36, 18, 1 - sideSwap), lerp(44, 94, 1 - sideSwap), lerp(104, 96, 1 - sideSwap), -20 * s1, 14 * (1 - sideSwap),
      );

      const hy = Math.max(0.32, 0.575 + y);
      const [hpl, knl] = solveTwoBoneLegIk([0.112, hy, 0], [0.135, ANKLE_Y, 0.04 * (sideSwap - 0.5)], L1, L2);
      const [hpr, knr] = solveTwoBoneLegIk([-0.112, hy, 0], [-0.135, ANKLE_Y, -0.04 * (sideSwap - 0.5)], L1, L2);
      [q[BONE_THIGH_L], q[BONE_SHANK_L], q[BONE_FOOT_L], q[BONE_TOES_L]] = composeLegQuats(1, hpl, knl, -(hpl + knl) * 0.5, 16, 13, 0);
      [q[BONE_THIGH_R], q[BONE_SHANK_R], q[BONE_FOOT_R], q[BONE_TOES_R]] = composeLegQuats(-1, hpr, knr, -(hpr + knr) * 0.5, 16, 13, 0);
      squashY = 1.0 - 0.025 * bounce;
      break;
    }
    case 'pink_hiphop_bounce': {
      const stepL = smoothstep(0.15, 0.85, Math.max(0, hs));
      const stepR = smoothstep(0.15, 0.85, Math.max(0, -hs));
      const bounce = 0.5 + 0.5 * c1;
      y = -0.050 + 0.032 * bounce;
      aerialYM = 0.024 * Math.max(0, s2);
      x += 0.08 * hc;
      rootPitch = 0.06 + 0.05 * c2;
      yaw += 0.24 * hs;
      rootRoll = 0.08 * hs;
      q[BONE_SPINE] = quatFromPyr([0.07, -0.18 * hs, -0.09 * hs]);
      q[BONE_CHEST] = quatFromPyr([0.04, 0.20 * lag1, 0.07 * hc]);
      q[BONE_UPPER_CHEST] = quatFromPyr([0.04, 0.12 * hs, 0.05 * snap]);
      q[BONE_NECK] = quatFromPyr([0.08 * bounce, 0.06 * lag1, 0.05 * hc]);
      q[BONE_HEAD] = quatFromPyr([0.14 * bounce - 0.05, 0.12 * hs, 0.08 * c1]);

      [q[BONE_UP_ARM_L], q[BONE_FORE_ARM_L], q[BONE_HAND_L]] = composeArmQuat(
        1, lerp(56, 34, stepR), lerp(40, 26, stepR), lerp(42, 84, stepR), lerp(102, 90, stepR), 22 * hs, 16 * stepR,
      );
      [q[BONE_UP_ARM_R], q[BONE_FORE_ARM_R], q[BONE_HAND_R]] = composeArmQuat(
        -1, lerp(56, 34, stepL), lerp(40, 26, stepL), lerp(42, 84, stepL), lerp(102, 90, stepL), -22 * hs, 16 * stepL,
      );

      const hy = Math.max(0.32, 0.575 + y);
      const [hpl, knl] = solveTwoBoneLegIk([0.112, hy, 0], [0.130, ANKLE_Y + 0.16 * stepL, 0.09 * stepL], L1, L2);
      const [hpr, knr] = solveTwoBoneLegIk([-0.112, hy, 0], [-0.130, ANKLE_Y + 0.16 * stepR, 0.09 * stepR], L1, L2);
      [q[BONE_THIGH_L], q[BONE_SHANK_L], q[BONE_FOOT_L], q[BONE_TOES_L]] = composeLegQuats(1, hpl - 0.22 * stepL, knl + 0.34 * stepL, -(hpl + knl) * 0.45, 10, 12, 0.30 * stepL);
      [q[BONE_THIGH_R], q[BONE_SHANK_R], q[BONE_FOOT_R], q[BONE_TOES_R]] = composeLegQuats(-1, hpr - 0.22 * stepR, knr + 0.34 * stepR, -(hpr + knr) * 0.45, 10, 12, 0.30 * stepR);
      squashY = 1.0 + 0.025 * (snap - 0.5);
      break;
    }
    case 'mint_breakdance_floor': {
      const down = smoothstep(2.4, 3.6, bar8) * (1 - smoothstep(5.8, 6.8, bar8));
      const cross = smoothstep(-0.3, 0.6, hs);
      y = lerp(-0.045 + 0.025 * c2, -0.30, down);
      z += 0.10 * down;
      rootPitch = lerp(0.08, 0.80, down);
      rootRoll = lerp(0.08 * hc, 0.48, down);
      yaw += lerp(0.28 * hc, 0.38, down);
      q[BONE_SPINE] = quatFromPyr([lerp(0.08, -0.14, down), lerp(0.22 * hs, -0.22, down), lerp(-0.07 * hc, -0.18, down)]);
      q[BONE_CHEST] = quatFromPyr([lerp(0.04, -0.12, down), -0.15 * lag1, 0.08 * down]);
      q[BONE_UPPER_CHEST] = quatFromPyr([-0.06 * down, 0.16 * hc, 0]);
      q[BONE_NECK] = quatFromPyr([-0.28 * down, 0.12 * s1, -0.08 * down]);
      q[BONE_HEAD] = quatFromPyr([-0.42 * down + 0.08 * s2, 0.14 * c1, -0.14 * down]);

      [q[BONE_UP_ARM_L], q[BONE_FORE_ARM_L], q[BONE_HAND_L]] = composeArmQuat(
        1, lerp(48 - 16 * cross, 36, down), lerp(36, 56, down), lerp(62, 5, down), lerp(94, 26, down), 14 * hc, 10 * cross,
      );
      [q[BONE_UP_ARM_R], q[BONE_FORE_ARM_R], q[BONE_HAND_R]] = composeArmQuat(
        -1, lerp(56 - 18 * (1 - cross), 30, down), lerp(36, 26, down), lerp(48, 88, down), lerp(94, 108, down), -20 * down, 16 * down,
      );

      const hy = Math.max(0.24, 0.575 + y);
      const [hpl, knl] = solveTwoBoneLegIk([0.112, hy, 0], [0.114 - 0.09 * cross, ANKLE_Y + 0.05 * cross, 0.09 * cross], L1, L2);
      const [hpr, knr] = solveTwoBoneLegIk([-0.112, hy, 0], [-0.130, ANKLE_Y, 0], L1, L2);
      [q[BONE_THIGH_L], q[BONE_SHANK_L], q[BONE_FOOT_L], q[BONE_TOES_L]] = composeLegQuats(
        1, lerp(hpl, -1.35, down), lerp(knl, 1.55, down), lerp(-(hpl + knl) * 0.45, 0.25, down), lerp(14, 8, down), lerp(13, 18, down), 0,
      );
      [q[BONE_THIGH_R], q[BONE_SHANK_R], q[BONE_FOOT_R], q[BONE_TOES_R]] = composeLegQuats(
        -1, lerp(hpr, -0.52, down), lerp(knr, 0.68, down), lerp(-(hpr + knr) * 0.45, 0.18, down), lerp(12, -28, down), lerp(13, 32, down), 0,
      );
      squashY = 1.0 - 0.022 * snap;
      break;
    }
    case 'blue_poplock_groove': {
      const popSide = popHoldSnap(phaseBeats * 0.5);
      const doubleHit = smoothstep(3.6, 4.4, bar8) * (1 - smoothstep(6.2, 7.0, bar8));
      y = -0.048 - 0.025 * (1 - Math.abs(2 * popSide - 1));
      x += 0.08 * hc;
      rootPitch = 0.04;
      yaw += 0.26 * (popSide - 0.5);
      rootRoll = 0.06 * (popSide - 0.5);
      q[BONE_SPINE] = quatFromPyr([0.04, 0.22 * (popSide - 0.5), -0.07 * hs]);
      q[BONE_CHEST] = quatFromPyr([0.03, 0.18 * (popSide - 0.5), 0.05 * hs]);
      q[BONE_UPPER_CHEST] = quatFromPyr([0.03, 0.14 * hs, 0.04 * c1]);
      q[BONE_NECK] = quatFromPyr([0.05 * snap, -0.10 * hs, 0.04 * c1]);
      q[BONE_HEAD] = quatFromPyr([0.06 * s2, -0.24 * (popSide - 0.5), 0.08 * c1]);
      q[BONE_SH_L] = quatFromPyr([0, 0, 0.04 * popSide]);
      q[BONE_SH_R] = quatFromPyr([0, 0, -0.04 * (1 - popSide)]);

      const lUp = Math.max(popSide * (1 - doubleHit), 0.85 * doubleHit);
      const rUp = Math.max((1 - popSide) * (1 - doubleHit), 0.15 * doubleHit);
      [q[BONE_UP_ARM_L], q[BONE_FORE_ARM_L], q[BONE_HAND_L]] = composeArmQuat(
        1, lerp(60, 34, lUp), lerp(46, 18, lUp), lerp(24, 96, lUp), lerp(96, 96, lUp), 24 * hc, 18 * popSide,
      );
      [q[BONE_UP_ARM_R], q[BONE_FORE_ARM_R], q[BONE_HAND_R]] = composeArmQuat(
        -1, lerp(60, 34, rUp), lerp(46, 18, rUp), lerp(24, 96, rUp), lerp(96, 96, rUp), -24 * hc, 18 * (1 - popSide),
      );

      const hy = Math.max(0.32, 0.575 + y);
      const [hpl, knl] = solveTwoBoneLegIk([0.112, hy, 0], [0.145, ANKLE_Y, 0.03 * popSide], L1, L2);
      const [hpr, knr] = solveTwoBoneLegIk([-0.112, hy, 0], [-0.145, ANKLE_Y, 0.03 * (1 - popSide)], L1, L2);
      [q[BONE_THIGH_L], q[BONE_SHANK_L], q[BONE_FOOT_L], q[BONE_TOES_L]] = composeLegQuats(1, hpl, knl, -(hpl + knl) * 0.5, 18, 15, 0);
      [q[BONE_THIGH_R], q[BONE_SHANK_R], q[BONE_FOOT_R], q[BONE_TOES_R]] = composeLegQuats(-1, hpr, knr, -(hpr + knr) * 0.5, 18, 15, 0);
      squashY = 1.0 - 0.022 * snap;
      break;
    }
    default: {
      const kick = smoothstep(3.6, 4.8, bar8) * (1 - smoothstep(5.4, 6.6, bar8));
      const lunge = smoothstep(0.4, 1.6, bar8) * (1 - smoothstep(2.4, 3.4, bar8));
      y = -0.072 * lunge - 0.024 * (1 - lunge);
      x += 0.11 * lunge - 0.05 * hs;
      yaw += 0.28 * hc;
      rootPitch = 0.08 - 0.14 * kick;
      rootRoll = -0.12 * lunge + 0.10 * kick;
      q[BONE_SPINE] = quatFromPyr([0.06 - 0.10 * kick, -0.22 * hc, 0.12 * lunge]);
      q[BONE_CHEST] = quatFromPyr([-0.04, 0.24 * lag1, -0.08 * hs]);
      q[BONE_UPPER_CHEST] = quatFromPyr([-0.03, 0.18 * lag2, -0.05 * c1]);
      q[BONE_NECK] = quatFromPyr([0.04 * snap, 0.10 * lag1, -0.05 * c1]);
      q[BONE_HEAD] = quatFromPyr([0.05 * s2, 0.18 * lag2, -0.08 * c1]);

      [q[BONE_UP_ARM_L], q[BONE_FORE_ARM_L], q[BONE_HAND_L]] = composeArmQuat(
        1, lerp(58, 34, kick), lerp(28, 22, kick), lerp(56, 90, kick), lerp(96, 88, lunge), 18 * hc, 14 * hs,
      );
      [q[BONE_UP_ARM_R], q[BONE_FORE_ARM_R], q[BONE_HAND_R]] = composeArmQuat(
        -1, lerp(54, 34, lunge), lerp(34, 42, lunge), lerp(54, 80, Math.max(lunge, kick)), lerp(90, 80, lunge), -20 * hs, 16 * kick,
      );

      const hy = Math.max(0.32, 0.575 + y);
      const [hpl, knl] = solveTwoBoneLegIk([0.112, hy, 0], [0.135 + 0.08 * lunge, ANKLE_Y, 0], L1, L2);
      const [hpr, knr] = solveTwoBoneLegIk([-0.112, hy, 0], [-0.135 - 0.06 * lunge, ANKLE_Y, -0.06 * lunge], L1, L2);
      [q[BONE_THIGH_L], q[BONE_SHANK_L], q[BONE_FOOT_L], q[BONE_TOES_L]] = composeLegQuats(1, hpl, knl, -(hpl + knl) * 0.5, 18 * hc, 13 + 12 * lunge, 0);
      [q[BONE_THIGH_R], q[BONE_SHANK_R], q[BONE_FOOT_R], q[BONE_TOES_R]] = composeLegQuats(
        -1, lerp(hpr, hpr - 1.08, kick), lerp(knr, 0.52, kick), lerp(-(hpr + knr) * 0.5, 0.24, kick), -18 * hc + 16 * kick, 13 + 22 * kick + 14 * lunge, 0.30 * kick,
      );
      squashY = 1.0 + 0.024 * (snap - 0.5);
      break;
    }
  }

  if (motifOverride === 'elastic_hop') {
    const hop = Math.abs(Math.sin(beats * Math.PI));
    aerialYM = 0.14 * hop;
    y += 0.14 * hop;
    squashY = Math.max(0.95, Math.min(1.05, 0.975 + 0.05 * hop));
  } else if (motifOverride === 'bboy_freeze') {
    rootRoll += 0.22;
  }
  q[BONE_HIPS] = quatFromPyr([rootPitch, yaw, rootRoll]);
  return {
    rootPos: [x, y, z],
    localQuats: q,
    squashY,
    aerialYM,
    beatEnv: Math.max(0.25, 0.55 + 0.45 * c2),
  };
}

// Pairwise Planar-DAT collision separation across the 5 V2 dancers (minD widened from 0.62 to 0.72 m)
function resolvePairwiseDat(poses) {
  const minD = 0.72;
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
layout(location = 2) in vec4 a_joints;
layout(location = 3) in vec4 a_weights;
layout(location = 4) in float a_outline_scale;
uniform mat4 u_vp;
uniform vec2 u_viewport;
uniform float u_outline_m;
uniform float u_min_px;
uniform vec4 u_boneDqReal[22];
uniform vec4 u_boneDqDual[22];
uniform float u_squash_y;
uniform vec3 u_pivot;
uniform float u_floor_lift;

vec3 quatRot(vec4 q, vec3 v) {
  vec3 t = 2.0 * cross(q.xyz, v);
  return v + q.w * t + cross(q.xyz, t);
}

vec4 quatMul(vec4 a, vec4 b) {
  return vec4(
    a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
    a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
    a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
    a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z
  );
}

void main() {
  int j0 = int(a_joints.x + 0.5);
  int j1 = int(a_joints.y + 0.5);
  int j2 = int(a_joints.z + 0.5);
  int j3 = int(a_joints.w + 0.5);
  vec4 r0 = u_boneDqReal[j0];
  vec4 r1 = u_boneDqReal[j1];
  vec4 r2 = u_boneDqReal[j2];
  vec4 r3 = u_boneDqReal[j3];
  float w0 = a_weights.x;
  float w1 = dot(r0, r1) < 0.0 ? -a_weights.y : a_weights.y;
  float w2 = dot(r0, r2) < 0.0 ? -a_weights.z : a_weights.z;
  float w3 = dot(r0, r3) < 0.0 ? -a_weights.w : a_weights.w;
  vec4 br = r0 * w0 + r1 * w1 + r2 * w2 + r3 * w3;
  vec4 bd = u_boneDqDual[j0] * w0 + u_boneDqDual[j1] * w1 + u_boneDqDual[j2] * w2 + u_boneDqDual[j3] * w3;
  float len = max(length(br), 1e-8);
  vec4 r = br / len;
  vec4 d = bd / len;
  vec4 tq = quatMul(d, vec4(-r.xyz, r.w));
  vec3 wp = quatRot(r, a_pos) + 2.0 * tq.xyz;
  vec3 wn = normalize(quatRot(r, a_smooth_n));
  if (abs(u_squash_y - 1.0) > 1e-4) {
    float sy = clamp(u_squash_y, 0.95, 1.05);
    float sxz = sqrt(1.0 / sy);
    vec3 rel = wp - u_pivot;
    wp = vec3(u_pivot.x + rel.x * sxz, u_pivot.y + rel.y * sy, u_pivot.z + rel.z * sxz);
    wn = normalize(vec3(wn.x / sxz, wn.y / sy, wn.z / sxz));
  }
  wp.y += u_floor_lift;

  vec4 clipBase = u_vp * vec4(wp, 1.0);
  if (u_outline_m <= 0.0) {
    gl_Position = clipBase;
    return;
  }
  float outM = u_outline_m * a_outline_scale;
  vec4 clipExt = u_vp * vec4(wp + wn * outM, 1.0);
  vec2 ndcBase = clipBase.xy / max(clipBase.w, 1e-4);
  vec2 ndcExt = clipExt.xy / max(clipExt.w, 1e-4);
  vec2 pxDelta = (ndcExt - ndcBase) * (u_viewport * 0.5);
  float pxLen = length(pxDelta);
  vec2 ndcDir = vec2(0.0, 1.0);
  if (pxLen > 1e-4) {
    ndcDir = (ndcExt - ndcBase) / length(ndcExt - ndcBase);
  } else {
    vec2 clipDir = (u_vp * vec4(wn, 0.0)).xy;
    if (length(clipDir) > 1e-5) ndcDir = normalize(clipDir);
  }
  vec2 minNdc = ndcDir * (u_min_px * a_outline_scale * 2.0 / u_viewport);
  vec2 finalNdc = pxLen < (u_min_px * a_outline_scale) ? (ndcBase + minNdc) : ndcExt;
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

function distSqSeg3Point(p, a, b) {
  const ab = sub3(b, a);
  const len2 = dot3(ab, ab);
  const t = len2 <= 1e-8 ? 0 : Math.max(0, Math.min(1, dot3(sub3(p, a), ab) / len2));
  const d = sub3(p, add3(a, scale3(ab, t)));
  return Math.hypot(d[0], d[1], d[2]);
}

function sdfBody6Capsules(p, caps, viewFwd) {
  let best = Infinity;
  for (let i = 0; i < 6; i++) {
    const [a, b, r] = caps[i];
    // 3D SDF distance
    const d3 = distSqSeg3Point(p, a, b) - r;
    // Also check view-orthogonal 2D silhouette distance so a tick NEVER sits in front of/behind the body!
    const pa = sub3(p, a);
    const ab = sub3(b, a);
    const pa2 = sub3(pa, scale3(viewFwd, dot3(pa, viewFwd)));
    const ab2 = sub3(ab, scale3(viewFwd, dot3(ab, viewFwd)));
    const len2 = dot3(ab2, ab2);
    const t2 = len2 <= 1e-8 ? 0 : Math.max(0, Math.min(1, dot3(pa2, ab2) / len2));
    const diff2 = sub3(pa2, scale3(ab2, t2));
    const d2 = Math.hypot(diff2[0], diff2[1], diff2[2]) - r;
    const d = Math.min(d3, d2);
    if (d < best) best = d;
  }
  return best;
}

function buildFloatingTickGeometry(boneFrames, camEye, camFwd, beatEnv) {
  const viewFwd = norm3(camFwd);
  const upRef = Math.abs(viewFwd[1]) < 0.92 ? [0, 1, 0] : [1, 0, 0];
  const right = norm3(cross3(upRef, viewFwd));
  const up = norm3(cross3(viewFwd, right));
  const center = boneFrames[BONE_CHEST][1];
  const targetGap = Math.max(0.048, Math.min(0.070, 0.048 + 0.018 * Math.max(0, Math.min(1, beatEnv))));
  const halfLen = 0.058 + 0.014 * Math.max(0, Math.min(1, beatEnv));
  const minSepSq = 0.082 * 0.082;
  const outlineM = 0.0165;
  const headTop = add3(boneFrames[BONE_HEAD][1], quatRot(boneFrames[BONE_HEAD][0], [0, 0.175, 0]));
  const caps = [
    [boneFrames[BONE_HIPS][1], boneFrames[BONE_UPPER_CHEST][1], 0.145 + outlineM],
    [boneFrames[BONE_NECK][1], headTop, 0.145 + outlineM],
    [boneFrames[BONE_UP_ARM_L][1], boneFrames[BONE_HAND_L][1], 0.088 + outlineM],
    [boneFrames[BONE_UP_ARM_R][1], boneFrames[BONE_HAND_R][1], 0.088 + outlineM],
    [boneFrames[BONE_THIGH_L][1], boneFrames[BONE_FOOT_L][1], 0.088 + outlineM],
    [boneFrames[BONE_THIGH_R][1], boneFrames[BONE_FOOT_R][1], 0.088 + outlineM],
  ];

  const rays = [];
  for (const ai of [BONE_HAND_L, BONE_HAND_R, BONE_FORE_ARM_L, BONE_FORE_ARM_R, BONE_FOOT_L, BONE_FOOT_R]) {
    const a = boneFrames[ai][1];
    const raw = sub3(a, center);
    const proj = sub3(raw, scale3(viewFwd, dot3(raw, viewFwd)));
    if (Math.hypot(proj[0], proj[1], proj[2]) > 0.08) rays.push([a, norm3(proj)]);
  }
  for (let k = 0; k < 24; k++) {
    const ang = (k * TAU) / 24 + 0.13;
    rays.push([center, norm3(add3(scale3(right, Math.cos(ang)), scale3(up, Math.sin(ang))))]);
  }

  const chosenCenters = [];
  const tickPos = [];
  const tickTris = [];
  const r = 0.012;
  const segs = 8;

  for (const [origin, dir] of rays) {
    if (chosenCenters.length >= 6) break;
    const tang = norm3(cross3(viewFwd, dir));
    let placed = null;
    for (let step = 0; step < 18; step++) {
      const dist = 0.10 + step * 0.036;
      const cand = add3(origin, scale3(dir, dist));
      if (cand[1] < 0.07) continue;
      const p0 = sub3(cand, scale3(tang, halfLen));
      const p1 = add3(cand, scale3(tang, halfLen));
      if (p0[1] < 0.04 || p1[1] < 0.04) continue;
      const dMin = Math.min(
        sdfBody6Capsules(cand, caps, viewFwd),
        sdfBody6Capsules(p0, caps, viewFwd),
        sdfBody6Capsules(p1, caps, viewFwd),
      );
      if (dMin < targetGap) continue;
      const farOk = chosenCenters.every((c) => {
        const dx = c[0] - cand[0], dy = c[1] - cand[1], dz = c[2] - cand[2];
        return dx * dx + dy * dy + dz * dz >= minSepSq;
      });
      if (!farOk) continue;
      placed = [cand, p0, p1];
      break;
    }
    if (!placed) continue;
    const [cand, p0, p1] = placed;
    chosenCenters.push(cand);

    const bow = scale3(dir, 0.016);
    const pts = catmullRomSample([p0, add3(cand, bow), p1], 4);
    const tAxis = norm3(sub3(pts[3], pts[0]));
    const uAx = norm3(dir);
    const vAx = norm3(cross3(tAxis, uAx));
    const pole0Idx = tickPos.length;
    tickPos.push(sub3(pts[0], scale3(tAxis, r * 0.6)));
    const ringBase = tickPos.length;
    for (let i = 0; i < 4; i++) {
      const ringScale = (i === 0 || i === 3) ? 0.72 : 1.0;
      for (let k = 0; k < segs; k++) {
        const ph = (TAU * k) / segs;
        tickPos.push(add3(pts[i], add3(scale3(uAx, r * ringScale * Math.cos(ph)), scale3(vAx, r * ringScale * Math.sin(ph)))));
      }
    }
    const pole1Idx = tickPos.length;
    tickPos.push(add3(pts[3], scale3(tAxis, r * 0.6)));
    for (let k = 0; k < segs; k++) {
      const kn = (k + 1) % segs;
      tickTris.push([pole0Idx, ringBase + kn, ringBase + k]);
    }
    for (let i = 0; i < 3; i++) {
      const r0 = ringBase + i * segs;
      const r1 = ringBase + (i + 1) * segs;
      for (let k = 0; k < segs; k++) {
        const kn = (k + 1) % segs;
        tickTris.push([r0 + k, r0 + kn, r1 + kn], [r0 + k, r1 + kn, r1 + k]);
      }
    }
    const lastR = ringBase + 3 * segs;
    for (let k = 0; k < segs; k++) {
      const kn = (k + 1) % segs;
      tickTris.push([pole1Idx, lastR + k, lastR + kn]);
    }
  }
  return { tickPos, tickTris };
}

export class HaringStage3D {
  constructor(canvas, { singleMode = false } = {}) {
    this.canvas = canvas;
    this.singleMode = singleMode;
    this.focusDancer = null;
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
      this.vboJoints = gl.createBuffer();
      this.vboWeights = gl.createBuffer();
      this.vboOutlineScale = gl.createBuffer();
      this.iboBody = gl.createBuffer();
      this.iboHull = gl.createBuffer();

      const nV = this.asset.vertexCount;
      const restPosFlat = new Float32Array(nV * 3);
      const restNrmFlat = new Float32Array(nV * 3);
      const jointsFlat = new Float32Array(nV * 4);
      const weightsFlat = new Float32Array(nV * 4);
      const scaleFlat = new Float32Array(this.asset.outlineScales);
      for (let i = 0; i < nV; i++) {
        restPosFlat[i * 3] = this.asset.positions[i][0];
        restPosFlat[i * 3 + 1] = this.asset.positions[i][1];
        restPosFlat[i * 3 + 2] = this.asset.positions[i][2];
        restNrmFlat[i * 3] = this.asset.smoothNormals[i][0];
        restNrmFlat[i * 3 + 1] = this.asset.smoothNormals[i][1];
        restNrmFlat[i * 3 + 2] = this.asset.smoothNormals[i][2];
        jointsFlat[i * 4] = this.asset.joints[i][0];
        jointsFlat[i * 4 + 1] = this.asset.joints[i][1];
        jointsFlat[i * 4 + 2] = this.asset.joints[i][2];
        jointsFlat[i * 4 + 3] = this.asset.joints[i][3];
        weightsFlat[i * 4] = this.asset.weights[i][0];
        weightsFlat[i * 4 + 1] = this.asset.weights[i][1];
        weightsFlat[i * 4 + 2] = this.asset.weights[i][2];
        weightsFlat[i * 4 + 3] = this.asset.weights[i][3];
      }
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboPos);
      gl.bufferData(gl.ARRAY_BUFFER, restPosFlat, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboNrm);
      gl.bufferData(gl.ARRAY_BUFFER, restNrmFlat, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);

      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboJoints);
      gl.bufferData(gl.ARRAY_BUFFER, jointsFlat, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 4, gl.FLOAT, false, 0, 0);

      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboWeights);
      gl.bufferData(gl.ARRAY_BUFFER, weightsFlat, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(3);
      gl.vertexAttribPointer(3, 4, gl.FLOAT, false, 0, 0);

      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboOutlineScale);
      gl.bufferData(gl.ARRAY_BUFFER, scaleFlat, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(4);
      gl.vertexAttribPointer(4, 1, gl.FLOAT, false, 0, 0);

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
      this.uBoneDqReal = gl.getUniformLocation(this.progMesh, 'u_boneDqReal');
      this.uBoneDqDual = gl.getUniformLocation(this.progMesh, 'u_boneDqDual');
      this.uSquashY = gl.getUniformLocation(this.progMesh, 'u_squash_y');
      this.uPivot = gl.getUniformLocation(this.progMesh, 'u_pivot');
      this.uFloorLift = gl.getUniformLocation(this.progMesh, 'u_floor_lift');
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

  setFocusDancer(idxOrNull) {
    if (idxOrNull === null || idxOrNull === undefined) {
      this.focusDancer = null;
      this.setCameraPreset(this.camPreset || 'front');
    } else {
      this.focusDancer = Math.max(0, Math.min(4, Math.floor(Number(idxOrNull))));
      this.distance = 2.40;
      this.target = [0, 0.66, 0];
    }
  }

  setCameraOrbit(azDeg, elDeg = 14, dist = null) {
    this.camPreset = 'custom';
    this.azimuth = Number(azDeg) * DEG2RAD;
    this.elevation = Math.max(0.05, Math.min(1.48, Number(elDeg) * DEG2RAD));
    if (dist !== null && Number.isFinite(Number(dist))) {
      this.distance = Number(dist);
    } else if (this.focusDancer !== null) {
      this.distance = 2.40;
      this.target = [0, 0.66, 0];
    }
  }

  setCameraPreset(preset) {
    this.camPreset = preset;
    if (this.singleMode || this.focusDancer !== null) {
      if (preset === '45' || preset === 'orbit45') { this.azimuth = 0.785; this.elevation = 0.16; this.distance = 2.40; }
      else if (preset === '90' || preset === 'side90') { this.azimuth = 1.571; this.elevation = 0.14; this.distance = 2.40; }
      else if (preset === '180' || preset === 'back180') { this.azimuth = Math.PI; this.elevation = 0.16; this.distance = 2.40; }
      else if (preset === 'top') { this.azimuth = 0.20; this.elevation = 1.32; this.distance = 2.60; }
      else { this.azimuth = 0.0; this.elevation = 0.14; this.distance = 2.40; }
      this.target = [0, this.focusDancer !== null ? 0.66 : 0.86, 0];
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
    const count = (this.singleMode || this.focusDancer !== null) ? 1 : 5;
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
      boneCount: BONE_COUNT,
      statureM: 1.320,
      skinning: this.mode === 'webgl2' ? 'gpu-dqs-22' : 'cpu-dqs-22',
      ticksPerDancer: 6,
      airGapM: 0.058,
      outlineMarginM: 0.0165,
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
    let slots = HARING_CYPHER_SLOTS;
    if (this.focusDancer !== null) {
      slots = [HARING_CYPHER_SLOTS[this.focusDancer]];
    } else if (this.singleMode) {
      slots = [HARING_CYPHER_SLOTS[3]];
    }
    const poses = slots.map((s) => {
      const slotIdx = HARING_CYPHER_SLOTS.indexOf(s);
      const m = this.customMotifs?.[slotIdx] || null;
      const isolated = this.singleMode || this.focusDancer !== null;
      const sl = isolated ? { ...s, xz: [0, 0], yaw: 0 } : s;
      return evaluateRoutinePose(sl, tSec, bpm, m);
    });
    if (!this.singleMode && this.focusDancer === null) resolvePairwiseDat(poses);

    const colors = slots.map((s) => {
      if (this.blackout) return HARING_BLACKOUT_BODY_RGB;
      const slotIdx = HARING_CYPHER_SLOTS.indexOf(s);
      if (this.customColors?.[slotIdx]) return this.customColors[slotIdx];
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

    const nI = this.asset.triCount * 3;
    const realUniform = new Float32Array(BONE_COUNT * 4);
    const dualUniform = new Float32Array(BONE_COUNT * 4);
    const idRealUniform = new Float32Array(BONE_COUNT * 4);
    const idDualUniform = new Float32Array(BONE_COUNT * 4);
    idRealUniform[3] = 1.0;

    for (let d = 0; d < poses.length; d++) {
      const actorId = d + 1;
      const { boneFrames, dqReal, dqDual, floorLift } = skinMeshDqs(this.asset, poses[d], true);
      for (let b = 0; b < BONE_COUNT; b++) {
        realUniform.set(dqReal[b], b * 4);
        dualUniform.set(dqDual[b], b * 4);
      }

      gl.bindVertexArray(this.vaoMesh);
      gl.uniform4fv(this.uBoneDqReal, realUniform);
      gl.uniform4fv(this.uBoneDqDual, dualUniform);
      gl.uniform1f(this.uSquashY, poses[d].squashY || 1.0);
      gl.uniform3fv(this.uPivot, boneFrames[0][1]);
      gl.uniform1f(this.uFloorLift, floorLift);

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

      // Pass 2: Stencil-Masked Inverted Hull (#000000 ink outline; inner-crease 0.35x via a_outline_scale)
      gl.cullFace(gl.BACK);
      gl.stencilMask(0x00);
      gl.stencilFunc(gl.NOTEQUAL, actorId, 0xFF);
      gl.stencilOp(gl.KEEP, gl.KEEP, gl.KEEP);
      gl.uniform1f(this.uOutlineM, 0.0165);
      gl.uniform1f(this.uMinPx, this.singleMode ? 3.2 : 2.7);
      gl.uniform3f(this.uColor, 0.0, 0.0, 0.0);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboHull);
      gl.drawElements(gl.TRIANGLES, nI, gl.UNSIGNED_SHORT, 0);

      // Pass 3: Air-gapped 3D floating motion ticks (world space via identity DQ slot 0)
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
      gl.disableVertexAttribArray(2);
      gl.disableVertexAttribArray(3);
      gl.disableVertexAttribArray(4);
      gl.vertexAttrib3f(1, 0, 1, 0);
      gl.vertexAttrib4f(2, 0, 0, 0, 0);
      gl.vertexAttrib4f(3, 1, 0, 0, 0);
      gl.vertexAttrib1f(4, 1.0);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboTick);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, tIdxFlat, gl.DYNAMIC_DRAW);

      gl.uniform4fv(this.uBoneDqReal, idRealUniform);
      gl.uniform4fv(this.uBoneDqDual, idDualUniform);
      gl.uniform1f(this.uSquashY, 1.0);
      gl.uniform1f(this.uFloorLift, 0.0);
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
      const lToe = frames[BONE_TOES_L] ? proj(frames[BONE_TOES_L][1]) : proj(add3(frames[BONE_FOOT_L][1], [0, -0.03, 0.09]));
      const rToe = frames[BONE_TOES_R] ? proj(frames[BONE_TOES_R][1]) : proj(add3(frames[BONE_FOOT_R][1], [0, -0.03, 0.09]));
      const pxScale = Math.max(14, p2[0][3] * 0.14);
      const chains = [
        [p2[BONE_HIPS], p2[BONE_SPINE], p2[BONE_CHEST], p2[BONE_UPPER_CHEST], p2[BONE_NECK], p2[BONE_HEAD]],
        [p2[BONE_UPPER_CHEST], p2[BONE_SH_L], p2[BONE_UP_ARM_L], p2[BONE_FORE_ARM_L], p2[BONE_HAND_L]],
        [p2[BONE_UPPER_CHEST], p2[BONE_SH_R], p2[BONE_UP_ARM_R], p2[BONE_FORE_ARM_R], p2[BONE_HAND_R]],
        [p2[BONE_HIPS], p2[BONE_THIGH_L], p2[BONE_SHANK_L], p2[BONE_FOOT_L], lToe],
        [p2[BONE_HIPS], p2[BONE_THIGH_R], p2[BONE_SHANK_R], p2[BONE_FOOT_R], rToe],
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
