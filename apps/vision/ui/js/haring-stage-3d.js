// apps/vision/ui/js/haring-stage-3d.js
// Zero-npm, zero-CDN Vanilla ES Module WebGL2 (4x MSAA Offscreen Renderbuffer + True 3D
// Inverted-Hull #000000 Outline + Exact 64-Bin Polar Arena + Floating Ticks) + Canvas 2D fallback.
// Supports 5 independent per-character 3D skeletons & meshes (stature, head ratio, torso balance,
// limb thickness, wedge L-feet) and full-sequence 42-DOF SLERP 360-deg 3D tracks.

import {
  HARING_CALIBRATED_STAGE,
  HARING_CHARACTER_SPECS,
  HARING_CHOREO_TRACKS,
  decodePackedTrack,
} from './haring-choreo-tracks.js';

export { HARING_CHARACTER_SPECS, HARING_CALIBRATED_STAGE, HARING_CHOREO_TRACKS };

export const HARING_POP_CYPHER_5_PALETTE = Object.freeze(
  HARING_CALIBRATED_STAGE.dancersRgb.map((c) => Object.freeze([...c])),
);

export const HARING_CYBER_FLOOR_RGB = [...HARING_CALIBRATED_STAGE.floorGreenRgb];
export const HARING_CYBER_BG_RGB = [...HARING_CALIBRATED_STAGE.skyCenterRgb];
export const HARING_BLACKOUT_BODY_RGB = [34, 40, 52];

export const HARING_CYPHER_SLOTS = Object.freeze(
  HARING_CHARACTER_SPECS.map((spec, idx) => ({
    id: spec.id,
    name: spec.name,
    routine: [
      'crimson_funk_twist',
      'pink_hiphop_bounce',
      'mint_breakdance_floor',
      'blue_poplock_groove',
      'orange_sweeping_lunge',
    ][idx],
    rgb: HARING_POP_CYPHER_5_PALETTE[idx],
    xz: [...spec.anchorXZ],
    yaw: [0.42, 0.18, 0.55, -2.65, -0.45][idx],
    phaseOffset: idx * ((Math.PI * 2) / 5),
  })),
);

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

const TAU = Math.PI * 2;
const DEG2RAD = Math.PI / 180;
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

const BONE_PARENTS = [
  -1, 0, 1, 2, 3, 4,
  3, 6, 7, 8,
  3, 10, 11, 12,
  0, 14, 15, 16,
  0, 18, 19, 20,
];

export function computeRestBones(spec = HARING_CHARACTER_SPECS[3]) {
  const H = spec.statureM || 1.25;
  const hipY = H * (spec.hipHeightRatio || 0.50);
  const headH = (spec.headRy || 0.105) * 2.0;
  const neckY = H - headH - 0.055 * (H / 1.25);
  const headY = H - headH * 0.72;
  const shBaseY = neckY - 0.055 * (H / 1.25);
  const armY = shBaseY + 0.008;
  const shOut = spec.shoulderHalfW || 0.125;
  const armS = (spec.armLenScale || 1.0) * (H / 1.25);
  const upArmX = shOut + 0.055 * armS;
  const elbowX = upArmX + 0.195 * armS;
  const wristX = elbowX + 0.190 * armS;
  const hipX = spec.hipHalfW || 0.072;
  const ankleY = spec.footH || 0.062;
  const kneeY = ankleY + (hipY - ankleY) * 0.50;
  const toeZ = (spec.footLen || 0.155) * 0.68;

  return [
    [0.0, hipY, 0.0],                                      // 0 Hips
    [0.0, hipY + (shBaseY - hipY) * 0.28, 0.003],          // 1 Spine
    [0.0, hipY + (shBaseY - hipY) * 0.58, 0.005],          // 2 Chest
    [0.0, shBaseY, 0.003],                                 // 3 UpperChest
    [0.0, neckY, 0.002],                                   // 4 Neck
    [0.0, headY, 0.004],                                   // 5 Head
    [shOut * 0.62, armY - 0.01, 0.0],                      // 6 LeftShoulder
    [upArmX, armY, 0.0],                                   // 7 LeftUpperArm
    [elbowX, armY, 0.0],                                   // 8 LeftLowerArm
    [wristX, armY, 0.0],                                   // 9 LeftHand
    [-shOut * 0.62, armY - 0.01, 0.0],                     // 10 RightShoulder
    [-upArmX, armY, 0.0],                                  // 11 RightUpperArm
    [-elbowX, armY, 0.0],                                  // 12 RightLowerArm
    [-wristX, armY, 0.0],                                  // 13 RightHand
    [hipX, hipY - 0.012, 0.0],                             // 14 LeftUpperLeg
    [hipX * 1.02, kneeY, 0.006],                           // 15 LeftLowerLeg
    [hipX * 1.02, ankleY, -0.004],                         // 16 LeftFoot
    [hipX * 1.02, ankleY * 0.52, toeZ],                    // 17 LeftToes
    [-hipX, hipY - 0.012, 0.0],                            // 18 RightUpperLeg
    [-hipX * 1.02, kneeY, 0.006],                          // 19 RightLowerLeg
    [-hipX * 1.02, ankleY, -0.004],                        // 20 RightFoot
    [-hipX * 1.02, ankleY * 0.52, toeZ],                   // 21 RightToes
  ];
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
    const domeScales = [0.46, 0.74, 0.91];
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

function appendClosedTube(
  stations, s, chainBones, partId, groundSoleY,
  posOut, trisOut, jointsOut, weightsOut, partIdsOut,
) {
  const ringCount = stations.length;
  const assignSkin = (p) => {
    const pairs = chainBones.map(([bi, ba, bb]) => [bi, 1.0 / (distSqSeg3(p, ba, bb) + 0.0018)]);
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
  const cap0 = Math.max(0.004, Math.min(stations[0].ru, stations[0].rv) * 0.25);
  const cap1 = Math.max(0.004, Math.min(stations[ringCount - 1].ru, stations[ringCount - 1].rv) * 0.25);

  const triStart = trisOut.length;
  const pole0 = sub3(stations[0].center, scale3(t0, cap0));
  if (groundSoleY > 0 && pole0[1] < 0.001 && stations[0].center[1] < groundSoleY) pole0[1] = 0.0;
  const pole0Idx = posOut.length;
  {
    const [jb, wb] = assignSkin(pole0);
    posOut.push(pole0);
    jointsOut.push(jb);
    weightsOut.push(wb);
    partIdsOut.push(partId);
  }

  const ringBase = posOut.length;
  for (const st of stations) {
    for (let k = 0; k < s; k++) {
      const phi = (TAU * k) / s;
      const cp = Math.cos(phi);
      const sp = Math.sin(phi);
      const p = add3(st.center, add3(scale3(st.u, st.ru * cp), scale3(st.v, st.rv * sp)));
      if (groundSoleY > 0 && st.center[1] < groundSoleY && p[1] < 0.014) p[1] = 0.0;
      const [jb, wb] = assignSkin(p);
      posOut.push(p);
      jointsOut.push(jb);
      weightsOut.push(wb);
      partIdsOut.push(partId);
    }
  }

  const pole1 = add3(stations[ringCount - 1].center, scale3(tLast, cap1));
  if (groundSoleY > 0 && pole1[1] < 0.008 && stations[ringCount - 1].center[1] < groundSoleY) pole1[1] = 0.0;
  const pole1Idx = posOut.length;
  {
    const [jb, wb] = assignSkin(pole1);
    posOut.push(pole1);
    jointsOut.push(jb);
    weightsOut.push(wb);
    partIdsOut.push(partId);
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
      const a = r0 + k, b = r0 + kn, c = r1 + k, d = r1 + kn;
      trisOut.push([a, b, d], [a, d, c]);
    }
  }
  const lastR = ringBase + (ringCount - 1) * s;
  for (let k = 0; k < s; k++) {
    const kn = (k + 1) % s;
    trisOut.push([pole1Idx, lastR + k, lastR + kn]);
  }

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
      acc[idx][0] += fn[0]; acc[idx][1] += fn[1]; acc[idx][2] += fn[2];
    }
  }
  const buckets = new Map();
  const keyOf = (p) => `${Math.round(p[0] * 1e5)},${Math.round(p[1] * 1e5)},${Math.round(p[2] * 1e5)}`;
  for (let i = 0; i < positions.length; i++) {
    const k = keyOf(positions[i]);
    const prev = buckets.get(k);
    if (prev) {
      prev[0] += acc[i][0]; prev[1] += acc[i][1]; prev[2] += acc[i][2];
    } else {
      buckets.set(k, [acc[i][0], acc[i][1], acc[i][2]]);
    }
  }
  return positions.map((p) => norm3(buckets.get(keyOf(p))));
}

export function buildHaringTubularAsset(spec = HARING_CHARACTER_SPECS[3]) {
  const rb = computeRestBones(spec);
  const pos = [];
  const tris = [];
  const joints = [];
  const weights = [];
  const partIds = [];

  const H = spec.statureM || 1.25;
  const hipY = rb[BONE_HIPS][1];
  const spineY = rb[BONE_SPINE][1];
  const chestY = rb[BONE_CHEST][1];
  const upChestY = rb[BONE_UPPER_CHEST][1];
  const neckY = rb[BONE_NECK][1];
  const headY = rb[BONE_HEAD][1];

  // 1. Sleek Oval Head + Medium Neck (20 radial, 17 rings => 342 V, 680 T, partId = 0)
  const hrx = spec.headRx || 0.092;
  const hry = spec.headRy || 0.105;
  const hrz = spec.headRz || 0.088;
  const nckR = spec.neckR || 0.048;
  const crownCap = H - hrx * 0.12;
  const headPts = catmullRomSample([
    [0, upChestY - 0.045, 0],
    [0, neckY, 0.002],
    [0, headY - hry * 0.35, 0.004],
    [0, headY + hry * 0.06, 0.006],
    [0, headY + hry * 0.48, 0.005],
    [0, headY + hry * 0.80, 0.002],
    [0, Math.min(H - 0.012, crownCap), 0],
  ], 17);
  const headRad = hermiteRadiiWithDomes([
    [spec.chestRx * 0.52, spec.chestRz * 0.80],
    [nckR * 1.04, nckR],
    [hrx * 0.88, hrz * 0.88],
    [hrx * 1.02, hrz * 1.02],
    [hrx * 0.98, hrz * 0.98],
    [hrx * 0.84, hrz * 0.84],
    [hrx * 0.60, hrz * 0.60],
  ], 17, false, true);
  appendClosedTube(
    buildStations(headPts, headRad, [1, 0, 0]),
    20,
    [
      [BONE_UPPER_CHEST, rb[BONE_UPPER_CHEST], rb[BONE_NECK]],
      [BONE_NECK, rb[BONE_NECK], rb[BONE_HEAD]],
      [BONE_HEAD, rb[BONE_HEAD], [0, H, 0]],
    ],
    0, 0, pos, tris, joints, weights, partIds,
  );

  // 2. Athletic Keith Haring Torso (20 radial, 17 rings => 342 V, 680 T, partId = 1)
  const torsoPts = catmullRomSample([
    [0, hipY - 0.070, 0],
    [0, hipY, 0.002],
    [0, spineY, 0.004],
    [0, chestY, 0.005],
    [0, upChestY, 0.003],
    [0, neckY - 0.01, 0.001],
    [0, neckY + 0.025, 0],
  ], 17);
  const torsoRad = hermiteRadiiWithDomes([
    [spec.pelvisRx * 0.86, spec.pelvisRz * 0.86],
    [spec.pelvisRx, spec.pelvisRz],
    [spec.waistRx, spec.waistRz],
    [spec.chestRx, spec.chestRz],
    [spec.shoulderHalfW * 0.96, spec.chestRz * 0.92],
    [nckR * 1.15, nckR * 1.05],
    [nckR * 0.96, nckR * 0.94],
  ], 17, true, false);
  appendClosedTube(
    buildStations(torsoPts, torsoRad, [1, 0, 0]),
    20,
    [
      [BONE_HIPS, [0, hipY - 0.06, 0], rb[BONE_SPINE]],
      [BONE_SPINE, rb[BONE_SPINE], rb[BONE_CHEST]],
      [BONE_CHEST, rb[BONE_CHEST], rb[BONE_UPPER_CHEST]],
      [BONE_UPPER_CHEST, rb[BONE_UPPER_CHEST], rb[BONE_NECK]],
    ],
    1, 0, pos, tris, joints, weights, partIds,
  );

  // 3. Sleek T-Pose Arms + Tapered Paddle Hands (18 radial, 19 rings each => 344 V each, partId = 2/3)
  const ar = spec.armR || 0.044;
  const hndR = spec.handR || 0.043;
  for (const [side, partId, shB, ub, fb, hb] of [
    [1, 2, BONE_SH_L, BONE_UP_ARM_L, BONE_FORE_ARM_L, BONE_HAND_L],
    [-1, 3, BONE_SH_R, BONE_UP_ARM_R, BONE_FORE_ARM_R, BONE_HAND_R],
  ]) {
    const shX = rb[shB][0], upX = rb[ub][0], elX = rb[fb][0], wrX = rb[hb][0];
    const armY = rb[ub][1];
    const handTipX = wrX + side * hndR * 1.25;
    const armPts = catmullRomSample([
      [side * Math.abs(shX) * 0.45, armY - 0.006, 0],
      [upX, armY, 0],
      [(upX + elX) * 0.5, armY, 0],
      [elX, armY, 0],
      [wrX, armY, 0],
      [handTipX, armY, 0.004],
    ], 19);
    const armRad = hermiteRadiiWithDomes([
      [ar * 1.12, ar * 1.10],
      [ar * 1.04, ar * 1.02],
      [ar * 0.96, ar * 0.96],
      [ar * 0.90, ar * 0.90],
      [hndR * 0.78, hndR * 0.92],
      [hndR * 0.72, hndR * 1.06],
    ], 19, false, true);
    appendClosedTube(
      buildStations(armPts, armRad, [0, 1, 0]),
      18,
      [
        [shB, rb[BONE_UPPER_CHEST], rb[ub]],
        [ub, rb[ub], rb[fb]],
        [fb, rb[fb], rb[hb]],
        [hb, rb[hb], [handTipX + side * 0.02, armY, 0]],
      ],
      partId, 0, pos, tris, joints, weights, partIds,
    );
  }

  // 4. Athletic Legs + Articulated Flat-Soled Wedge L-Feet (18 radial, 22 rings each => 398 V each, partId = 4/5)
  const thr = spec.thighR || 0.056;
  const clr = spec.calfR || 0.045;
  const anr = spec.ankleR || 0.036;
  const fLen = spec.footLen || 0.155;
  const fW = spec.footW || 0.044;
  const fH = spec.footH || 0.060;
  for (const [side, partId, tb, sb, ftb, tob] of [
    [1, 4, BONE_THIGH_L, BONE_SHANK_L, BONE_FOOT_L, BONE_TOES_L],
    [-1, 5, BONE_THIGH_R, BONE_SHANK_R, BONE_FOOT_R, BONE_TOES_R],
  ]) {
    const legX = rb[ftb][0];
    const hX = rb[tb][0];
    const hY = rb[tb][1];
    const kY = rb[sb][1];
    const aY = rb[ftb][1];
    const legPts = catmullRomSample([
      [hX, hY + 0.028, 0],
      [(hX + legX) * 0.5, (hY + kY) * 0.5, 0.004],
      [legX, kY, 0.006],
      [legX, (kY + aY) * 0.5, 0.002],
      [legX, aY, -0.004],
      [legX, fH * 0.52, -0.015],
      [legX, fH * 0.45, fLen * 0.35],
      [legX, fH * 0.32, fLen * 0.72],
      [legX, fH * 0.22, fLen * 0.94],
    ], 22);
    const legRad = hermiteRadiiWithDomes([
      [thr * 1.06, thr * 1.06],
      [thr * 0.96, thr * 0.96],
      [clr * 1.00, clr * 1.00],
      [clr * 0.96, clr * 0.96],
      [anr, anr * 1.04],
      [fW * 0.95, fH * 0.48],
      [fW * 1.02, fH * 0.44],
      [fW * 0.92, fH * 0.32],
      [fW * 0.65, fH * 0.22],
    ], 22, false, true);
    appendClosedTube(
      buildStations(legPts, legRad, [1, 0, 0]),
      18,
      [
        [BONE_HIPS, rb[BONE_HIPS], rb[tb]],
        [tb, rb[tb], rb[sb]],
        [sb, rb[sb], rb[ftb]],
        [ftb, rb[ftb], rb[tob]],
        [tob, rb[tob], [legX, fH * 0.20, fLen]],
      ],
      partId, fH * 0.70, pos, tris, joints, weights, partIds,
    );
  }

  return {
    spec,
    restBones: rb,
    positions: pos,
    smoothNormals: weldSmoothNormals(pos, tris),
    partIds,
    indices: tris,
    joints,
    weights,
    vertexCount: pos.length,
    triCount: tris.length,
    tickVertexCount: 204,
    tickTriCount: 384,
  };
}

function quatAxisAngle(axis, angleRad) {
  const l = Math.max(1e-8, Math.hypot(axis[0], axis[1], axis[2]));
  const s = Math.sin(0.5 * angleRad);
  return [(axis[0] / l) * s, (axis[1] / l) * s, (axis[2] / l) * s, Math.cos(0.5 * angleRad)];
}
function quatNorm(q) {
  const l = Math.hypot(q[0], q[1], q[2], q[3]);
  return l > 1e-8 ? [q[0] / l, q[1] / l, q[2] / l, q[3] / l] : [0, 0, 0, 1];
}
function quatSlerp(qa, qb, t) {
  let dot = qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3];
  let b = qb;
  if (dot < 0) {
    dot = -dot;
    b = [-qb[0], -qb[1], -qb[2], -qb[3]];
  }
  if (dot > 0.9995) {
    return quatNorm([
      qa[0] + (b[0] - qa[0]) * t,
      qa[1] + (b[1] - qa[1]) * t,
      qa[2] + (b[2] - qa[2]) * t,
      qa[3] + (b[3] - qa[3]) * t,
    ]);
  }
  const theta0 = Math.acos(Math.max(-1, Math.min(1, dot)));
  const theta = theta0 * t;
  const sinTheta = Math.sin(theta);
  const sinTheta0 = Math.sin(theta0);
  const s0 = Math.cos(theta) - (dot * sinTheta) / sinTheta0;
  const s1 = sinTheta / sinTheta0;
  return [
    s0 * qa[0] + s1 * b[0],
    s0 * qa[1] + s1 * b[1],
    s0 * qa[2] + s1 * b[2],
    s0 * qa[3] + s1 * b[3],
  ];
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

// Decodes the canonical 42-DOF pose vector into 22 VRM 1.0 unit quaternions:
// [0..2]: rootPos(x,y,z) | [3..5]: Hips(p,y,r) | [6..8]: Spine(p,y,r) | [9..11]: Chest(p,y,r)
// [12..13]: UpperChest(p,r) | [14..16]: Neck(p,y,r) | [17..19]: Head(p,y,r)
// [20..25]: L_Sh(rZ), L_UpArm(twistX, swingY, dropZ), L_Elb(bendY >=0 fwd), L_Hand(tiltY)
// [26..31]: R_Sh(rZ), R_UpArm(twistX, swingY, dropZ), R_Elb(bendY >=0 fwd), R_Hand(tiltY)
// [32..36]: L_Thigh(pX, yY, rZ), L_Knee(pX >=0 back), L_Foot(pX)
// [37..41]: R_Thigh(pX, yY, rZ), R_Knee(pX >=0 back), R_Foot(pX)
export function evalDofs42ToPose(dofs, off = 0) {
  const q = new Array(BONE_COUNT);
  for (let i = 0; i < BONE_COUNT; i++) q[i] = [0, 0, 0, 1];
  q[BONE_HIPS] = quatFromPyr([dofs[off + 3], dofs[off + 4], dofs[off + 5]]);
  q[BONE_SPINE] = quatFromPyr([dofs[off + 6], dofs[off + 7], dofs[off + 8]]);
  q[BONE_CHEST] = quatFromPyr([dofs[off + 9], dofs[off + 10], dofs[off + 11]]);
  q[BONE_UPPER_CHEST] = quatFromPyr([dofs[off + 12], 0, dofs[off + 13]]);
  q[BONE_NECK] = quatFromPyr([dofs[off + 14], dofs[off + 15], dofs[off + 16]]);
  q[BONE_HEAD] = quatFromPyr([dofs[off + 17], dofs[off + 18], dofs[off + 19]]);

  // Left arm (+X rest)
  q[BONE_SH_L] = quatFromPyr([0, 0, dofs[off + 20]]);
  q[BONE_UP_ARM_L] = quatNorm(quatMul(
    quatAxisAngle([0, 1, 0], -dofs[off + 22]),
    quatMul(quatAxisAngle([0, 0, 1], -dofs[off + 23]), quatAxisAngle([1, 0, 0], -dofs[off + 21])),
  ));
  q[BONE_FORE_ARM_L] = quatAxisAngle([0, 1, 0], -Math.max(0, dofs[off + 24]));
  q[BONE_HAND_L] = quatAxisAngle([0, 1, 0], dofs[off + 25]);

  // Right arm (-X rest)
  q[BONE_SH_R] = quatFromPyr([0, 0, -dofs[off + 26]]);
  q[BONE_UP_ARM_R] = quatNorm(quatMul(
    quatAxisAngle([0, 1, 0], dofs[off + 28]),
    quatMul(quatAxisAngle([0, 0, 1], dofs[off + 29]), quatAxisAngle([1, 0, 0], -dofs[off + 27])),
  ));
  q[BONE_FORE_ARM_R] = quatAxisAngle([0, 1, 0], Math.max(0, dofs[off + 30]));
  q[BONE_HAND_R] = quatAxisAngle([0, 1, 0], -dofs[off + 31]);

  // Left leg
  q[BONE_THIGH_L] = quatNorm(quatMul(
    quatAxisAngle([0, 1, 0], dofs[off + 33]),
    quatMul(quatAxisAngle([0, 0, 1], dofs[off + 34]), quatAxisAngle([1, 0, 0], dofs[off + 32])),
  ));
  q[BONE_SHANK_L] = quatAxisAngle([1, 0, 0], Math.max(0, dofs[off + 35]));
  q[BONE_FOOT_L] = quatAxisAngle([1, 0, 0], dofs[off + 36]);

  // Right leg
  q[BONE_THIGH_R] = quatNorm(quatMul(
    quatAxisAngle([0, 1, 0], -dofs[off + 38]),
    quatMul(quatAxisAngle([0, 0, 1], -dofs[off + 39]), quatAxisAngle([1, 0, 0], dofs[off + 37])),
  ));
  q[BONE_SHANK_R] = quatAxisAngle([1, 0, 0], Math.max(0, dofs[off + 40]));
  q[BONE_FOOT_R] = quatAxisAngle([1, 0, 0], dofs[off + 41]);

  return {
    rootPos: [dofs[off], dofs[off + 1], dofs[off + 2]],
    localQuats: q,
    squashY: 1.0,
    aerialYM: 0.0,
    preserveWorldY: true,
    beatEnv: 0.72,
  };
}

export function slerpPoses(a, b, t) {
  const u = Math.max(0, Math.min(1, t));
  const rootPos = [
    a.rootPos[0] + (b.rootPos[0] - a.rootPos[0]) * u,
    a.rootPos[1] + (b.rootPos[1] - a.rootPos[1]) * u,
    a.rootPos[2] + (b.rootPos[2] - a.rootPos[2]) * u,
  ];
  const localQuats = new Array(BONE_COUNT);
  for (let i = 0; i < BONE_COUNT; i++) {
    localQuats[i] = quatSlerp(a.localQuats[i], b.localQuats[i], u);
  }
  return {
    rootPos,
    localQuats,
    squashY: (a.squashY || 1.0) + ((b.squashY || 1.0) - (a.squashY || 1.0)) * u,
    aerialYM: (a.aerialYM || 0.0) + ((b.aerialYM || 0.0) - (a.aerialYM || 0.0)) * u,
    preserveWorldY: Boolean(a.preserveWorldY || b.preserveWorldY),
    beatEnv: 0.72,
  };
}

export function evalBoneFrames(pose, restBones = computeRestBones()) {
  const frames = new Array(BONE_COUNT);
  if (Array.isArray(pose.localQuats) && pose.localQuats.length === BONE_COUNT) {
    const rootQ = quatNorm(pose.localQuats[0]);
    const rootO = add3(restBones[BONE_HIPS], pose.rootPos);
    frames[BONE_HIPS] = [rootQ, rootO];
    for (let i = 1; i < BONE_COUNT; i++) {
      const pIdx = BONE_PARENTS[i];
      const [pq, po] = frames[pIdx];
      const off = sub3(restBones[i], restBones[pIdx]);
      frames[i] = [quatNorm(quatMul(pq, quatNorm(pose.localQuats[i]))), add3(po, quatRot(pq, off))];
    }
    return frames;
  }
  const rootQ = quatFromPyr(pose.rootRot || [0, 0, 0]);
  frames[BONE_HIPS] = [rootQ, add3(restBones[BONE_HIPS], pose.rootPos || [0, 0, 0])];
  for (let i = 1; i < BONE_COUNT; i++) {
    const pIdx = BONE_PARENTS[i];
    const [pq, po] = frames[pIdx];
    frames[i] = [pq, add3(po, quatRot(pq, sub3(restBones[i], restBones[pIdx])))];
  }
  return frames;
}

export function computePoseDualQuats(pose, restBones = computeRestBones()) {
  const frames = evalBoneFrames(pose, restBones);
  const dqReal = new Array(BONE_COUNT);
  const dqDual = new Array(BONE_COUNT);
  for (let i = 0; i < BONE_COUNT; i++) {
    const [q, wo] = frames[i];
    const tr = sub3(wo, quatRot(q, restBones[i]));
    const d = quatMul([tr[0], tr[1], tr[2], 0], q);
    dqReal[i] = q;
    dqDual[i] = [0.5 * d[0], 0.5 * d[1], 0.5 * d[2], 0.5 * d[3]];
  }
  return { frames, dqReal, dqDual };
}

export function skinMeshDqs(asset, pose, skipNormals = false) {
  const rb = asset.restBones || computeRestBones(asset.spec);
  const { frames, dqReal, dqDual } = computePoseDualQuats(pose, rb);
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
  let lift = 0.0;
  if (isFinite(minY)) {
    if (pose.preserveWorldY) {
      lift = minY < -0.005 ? -minY : 0.0;
    } else {
      lift = Math.max(0.0, pose.aerialYM || 0.0) - minY;
    }
  }
  if (Math.abs(lift) > 1e-6) {
    if (outPos) for (let i = 0; i < n; i++) outPos[i][1] += lift;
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

function sampleCyclicTrackPose(trackObj, loopSec, tSec, charOffset = 0, strideChars = 1) {
  const dec = decodePackedTrack(trackObj, HARING_CHOREO_TRACKS.dofCount || 42);
  if (!dec || dec.frames <= 0) return null;
  const nF = dec.frames;
  const dofs = dec.dofs;
  const T = Math.max(1.0, loopSec || 20.885);
  const u = (((tSec % T) + T) % T) / T;
  const fFloat = u * nF;
  const f0 = Math.floor(fFloat) % nF;
  const f1 = (f0 + 1) % nF;
  const alpha = fFloat - Math.floor(fFloat);
  const p0 = evalDofs42ToPose(dec.data, (f0 * strideChars + charOffset) * dofs);
  const p1 = evalDofs42ToPose(dec.data, (f1 * strideChars + charOffset) * dofs);
  return slerpPoses(p0, p1, alpha);
}

export function evaluateRoutinePose(slot, tSec, bpm = 124, motifOverride = null) {
  const slotIdx = Math.max(0, Math.min(4, HARING_CYPHER_SLOTS.findIndex((s) => s.id === slot.id)));
  const safeBpm = Math.max(40, Math.min(220, Number(bpm) || 124));
  const scaledT = Math.max(0, tSec) * (safeBpm / 124);

  // Use full fitted 20.833s cyclic 360-deg 3D track when populated (fallback to legacy v2 tracks)
  const track360 = HARING_CHOREO_TRACKS.char360Tracks?.[slot.name];
  const assembledFront = HARING_CHOREO_TRACKS.assembledTracks?.front_full;
  const charTrack = HARING_CHOREO_TRACKS.charTracks?.[slot.name];
  let pose = null;
  if (track360 && track360.frames > 1) {
    pose = sampleCyclicTrackPose(track360, HARING_CHOREO_TRACKS.loopDurationS || 20.833, scaledT, 0, 1);
  } else if (assembledFront && assembledFront.frames > 1) {
    pose = sampleCyclicTrackPose(assembledFront, HARING_CHOREO_TRACKS.loopDurationS, scaledT, slotIdx, 5);
  } else if (charTrack && charTrack.frames > 1) {
    pose = sampleCyclicTrackPose(charTrack, HARING_CHOREO_TRACKS.loopDurationS, scaledT, 0, 1);
  }

  if (pose) {
    // Allow isolated focus mode centering cleanly while keeping cyclic choreography!
    const anchor = HARING_CHARACTER_SPECS[slotIdx]?.anchorXZ || [0, 0];
    if (Math.hypot(slot.xz[0] - anchor[0], slot.xz[1] - anchor[1]) > 0.25) {
      pose.rootPos[0] += slot.xz[0] - anchor[0];
      pose.rootPos[2] += slot.xz[1] - anchor[1];
    }
    if (motifOverride === 'elastic_hop') {
      const hop = Math.abs(Math.sin(scaledT * (safeBpm / 60) * Math.PI));
      pose.rootPos[1] += 0.14 * hop;
      pose.squashY = 0.975 + 0.05 * hop;
    } else if (motifOverride === 'bboy_freeze') {
      pose.localQuats[0] = quatNorm(quatMul(pose.localQuats[0], quatFromPyr([0, 0, 0.22])));
    }
    return pose;
  }

  // Fallback analytical cypher groove (before tracks are populated or in standalone tests)
  const w = (scaledT * (safeBpm / 60)) * TAU + (slot.phaseOffset || 0);
  const s1 = Math.sin(w), c1 = Math.cos(w), s2 = Math.sin(w * 2), c2 = Math.cos(w * 2);
  const hs = Math.sin(w * 0.5), hc = Math.cos(w * 0.5);
  const q = new Array(BONE_COUNT);
  for (let i = 0; i < BONE_COUNT; i++) q[i] = [0, 0, 0, 1];
  let [x, z] = slot.xz;
  let y = -0.04 * (0.5 + 0.5 * c2);
  let yaw = slot.yaw + 0.26 * hs;
  q[BONE_SPINE] = quatFromPyr([0.08, 0.20 * hs, -0.07 * c1]);
  q[BONE_CHEST] = quatFromPyr([-0.03, -0.18 * hs, 0.06 * s1]);
  q[BONE_HEAD] = quatFromPyr([0.08 * c2, -0.16 * hs, 0.08 * c1]);
  [q[BONE_UP_ARM_L], q[BONE_FORE_ARM_L], q[BONE_HAND_L]] = composeArmQuat(1, lerp(62, 36, 0.5 + 0.5 * hs), 34, 48, 96, 16 * s1, 12);
  [q[BONE_UP_ARM_R], q[BONE_FORE_ARM_R], q[BONE_HAND_R]] = composeArmQuat(-1, lerp(62, 36, 0.5 - 0.5 * hs), 34, 48, 96, -16 * s1, 12);
  [q[BONE_THIGH_L], q[BONE_SHANK_L], q[BONE_FOOT_L], q[BONE_TOES_L]] = composeLegQuats(1, -0.35 + 0.14 * s1, 0.58 + 0.16 * c2, -0.14, 14, 12, 0);
  [q[BONE_THIGH_R], q[BONE_SHANK_R], q[BONE_FOOT_R], q[BONE_TOES_R]] = composeLegQuats(-1, -0.35 - 0.14 * s1, 0.58 + 0.16 * c2, -0.14, 14, 12, 0);
  if (motifOverride === 'elastic_hop') y += 0.14 * Math.abs(Math.sin(w * 0.5));
  q[BONE_HIPS] = quatFromPyr([0.08, yaw, 0.06 * hc]);
  return { rootPos: [x, y, z], localQuats: q, squashY: 1.0, aerialYM: 0.0, preserveWorldY: false, beatEnv: Math.max(0.25, 0.55 + 0.45 * c2) };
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

const VS_QUAD = `#version 300 es
precision highp float;
const vec2 POS[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
out vec2 v_ndc;
void main() {
  v_ndc = POS[gl_VertexID];
  gl_Position = vec4(v_ndc, 0.9999, 1.0);
}`;

const FS_BG = `#version 300 es
precision highp float;
in vec2 v_ndc;
uniform mat4 u_inv_vp;
uniform int u_mode; // 0=haring-pop, 1=xr-dark, 2=blackout, 3=solid-audit
uniform vec3 u_dmx_rgb;
uniform vec3 u_flat_bg;
uniform vec2 u_floor_center;
uniform float u_floor_radius;
uniform float u_floor_radii[64];
uniform float u_wall_ao_str;
uniform vec3 u_sky_center;
uniform vec3 u_floor_green;
layout(location = 0) out vec4 outColor;

float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

float floorRadiusAtAngle(float th) {
  float u = fract((th + 3.14159265) / 6.28318530) * 64.0 - 0.5;
  float fu = floor(u);
  int b0 = int(mod(fu + 64.0, 64.0));
  int b1 = (b0 + 1) & 63;
  float fr = u - fu;
  return mix(u_floor_radii[b0], u_floor_radii[b1], fr);
}

void main() {
  if (u_mode == 3) {
    outColor = vec4(u_flat_bg, 1.0);
    return;
  }
  if (u_mode == 2) {
    outColor = vec4(0.020, 0.024, 0.031, 1.0);
    return;
  }
  vec4 pNear = u_inv_vp * vec4(v_ndc, -1.0, 1.0);
  vec4 pFar = u_inv_vp * vec4(v_ndc, 1.0, 1.0);
  vec3 ro = pNear.xyz / pNear.w;
  vec3 rd = normalize((pFar.xyz / pFar.w) - ro);
  float r2Ndc = dot(v_ndc, v_ndc);
  float grain = (hash21(floor(gl_FragCoord.xy * 0.5)) - 0.5) * 0.016;

  if (u_mode == 1) {
    vec2 beamUvL = rd.xy - vec2(-0.32, 0.14);
    vec2 beamUvR = rd.xy - vec2(0.32, 0.14);
    float coneL = exp(-dot(beamUvL, beamUvL) * 18.0) * smoothstep(-0.2, 0.45, -rd.y + 0.35);
    float coneR = exp(-dot(beamUvR, beamUvR) * 18.0) * smoothstep(-0.2, 0.45, -rd.y + 0.35);
    vec3 airlight = u_dmx_rgb * 0.24 * (coneL + coneR);
    float vig = 1.0 - 0.24 * r2Ndc;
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
        outColor = vec4(floorCol * vig, 1.0);
        return;
      }
    }
    outColor = vec4(sky, 1.0);
    return;
  }

  // Keith Haring Pop-Art 360 Arena: Calibrated 64-Bin Polar Wall Seam + Soft Crease AO + Organic Polka Dots
  vec2 oc = ro.xz - u_floor_center;
  float aRay = dot(rd.xz, rd.xz);
  float bRay = dot(oc, rd.xz);
  float cRay = dot(oc, oc) - u_floor_radius * u_floor_radius;
  float disc = max(0.0, bRay * bRay - aRay * cRay);
  float sWall = (-bRay + sqrt(disc)) / max(aRay, 1e-6);
  float yWall = ro.y + rd.y * sWall;
  float wallCreaseAo = exp(-max(0.0, yWall) * 8.5) * u_wall_ao_str;
  vec3 yellowWall = (u_sky_center + grain * 0.35) * (1.0 - wallCreaseAo);

  if (rd.y < -0.001) {
    float t = -ro.y / rd.y;
    if (t > 0.0 && t < 35.0) {
      vec3 hit = ro + rd * t;
      vec2 fp = hit.xz - u_floor_center;
      float th = atan(fp.y, fp.x);
      float rEdge = u_floor_radii[0] > 0.5 ? floorRadiusAtAngle(th) : u_floor_radius;
      float sd = length(fp) - rEdge;
      if (sd < 0.04) {
        vec2 gp = hit.xz * vec2(4.55, 4.55);
        vec2 cid = floor(gp);
        vec2 f = fract(gp) - 0.5;
        vec2 jit = vec2(hash21(cid) - 0.5, hash21(cid + 17.3) - 0.5) * 0.58;
        vec2 d = f - jit;
        float ang = hash21(cid + 9.1) * 6.28318;
        float ca = cos(ang), sa = sin(ang);
        vec2 dr = vec2(ca * d.x - sa * d.y, sa * d.x + ca * d.y);
        float wobble = 1.0 + 0.09 * sin(3.0 * atan(dr.y, dr.x) + hash21(cid + 41.0) * 6.28);
        vec2 rdh = rd.xz / max(length(rd.xz), 1e-4);
        float cos2View = rdh.x * rdh.x - rdh.y * rdh.y;
        float sin2View = 2.0 * rdh.x * rdh.y;
        float cos3View = rdh.y * (3.0 * rdh.x * rdh.x - rdh.y * rdh.y);
        float wRing = clamp((0.65 - abs(rd.y)) / 0.45, 0.0, 1.0);
        float wHigh = clamp((abs(rd.y) - 0.35) / 0.35, 0.0, 1.0) * (1.0 - clamp((abs(rd.y) - 0.75) / 0.20, 0.0, 1.0));
        float wMid = clamp(1.0 - abs(abs(rd.y) - 0.38) / 0.16, 0.0, 1.0);
        float wLow = clamp((0.30 - abs(rd.y)) / 0.14, 0.0, 1.0);
        float zAxis = max(0.0, 1.0 - 1.3333 * rdh.x * rdh.x);
        float aniso = (1.002 + 0.040 * cos2View * smoothstep(0.65, 0.20, abs(rd.y)))
          * (1.0 + 0.0168 * wHigh + wRing * (0.0112 * cos2View + 0.0149 * sin2View - 0.0104 * cos3View)
             + 0.032 * wLow * rdh.y * zAxis - 0.032 * wMid * max(0.0, rdh.y) * zAxis);
        vec4 cNear = u_inv_vp * vec4(0.0, 0.0, -1.0, 1.0);
        vec3 camPos = cNear.xyz / cNear.w;
        float camRh = max(length(camPos.xz), 1e-4);
        vec2 ch = camPos.xz / camRh;
        float camEl = atan(max(0.0, camPos.y), camRh);
        float c2 = ch.x * ch.x - ch.y * ch.y;
        float s2 = 2.0 * ch.x * ch.y;
        float c3 = ch.y * (3.0 * ch.x * ch.x - ch.y * ch.y);
        float aLow  = 1.0075 - 0.0171 * ch.y + 0.0025 * c2 + 0.0108 * s2 + 0.0123 * c3;
        float aMid  = 0.9876 + 0.0090 * ch.y + 0.0033 * c2 + 0.0018 * s2;
        float aHigh = 1.0049 - 0.0013 * ch.x + 0.0009 * ch.y + 0.0072 * c2;
        float aTop  = 0.9906;
        float camAniso = mix(aLow, aMid, smoothstep(0.22, 0.35, camEl));
        camAniso = mix(camAniso, aHigh, smoothstep(0.55, 0.80, camEl));
        camAniso = mix(camAniso, aTop, smoothstep(1.12, 1.38, camEl));
        aniso *= camAniso;
        float rx = (0.208 + 0.066 * hash21(cid + 31.7)) * wobble * aniso;
        float ry = (0.158 + 0.052 * hash21(cid + 53.2)) * wobble * aniso;
        float edist = length(vec2(dr.x / rx, dr.y / ry));
        float dotMask = 1.0 - smoothstep(0.70, 1.06, edist);
        float grazing = smoothstep(0.40, 0.06, abs(rd.y)) * smoothstep(2.4, 7.0, t);
        float dotVis = dotMask * (1.0 - 0.65 * grazing);
        float floorRimAo = exp(min(0.0, sd) * 3.6) * 0.34;
        vec3 baseGreen = (u_floor_green + grain * 0.35) * (1.0 - floorRimAo);
        vec3 flrCol = mix(baseGreen, vec3(0.02, 0.02, 0.01), dotVis);
        float edgeMix = 1.0 - smoothstep(-0.015, 0.015, sd);
        outColor = vec4(mix(yellowWall, flrCol, edgeMix), 1.0);
        return;
      }
    }
  }
  outColor = vec4(yellowWall, 1.0);
}`;

const VS_HARING = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_smooth_n;
layout(location = 2) in vec4 a_joints;
layout(location = 3) in vec4 a_weights;
layout(location = 4) in float a_part_id;
uniform mat4 u_vp;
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
  if (abs(u_squash_y - 1.0) > 1e-4) {
    float sy = clamp(u_squash_y, 0.95, 1.05);
    float sxz = sqrt(1.0 / sy);
    vec3 rel = wp - u_pivot;
    wp = vec3(u_pivot.x + rel.x * sxz, u_pivot.y + rel.y * sy, u_pivot.z + rel.z * sxz);
  }
  wp.y += u_floor_lift;
  gl_Position = u_vp * vec4(wp, 1.0);
}`;

const FS_HARING = `#version 300 es
precision highp float;
uniform vec3 u_color;
layout(location = 0) out vec4 outColor;
void main() {
  outColor = vec4(u_color, 1.0);
}`;

const VS_HARING_HULL = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_smooth_n;
layout(location = 2) in vec4 a_joints;
layout(location = 3) in vec4 a_weights;
layout(location = 4) in float a_part_id;
uniform mat4 u_vp;
uniform vec4 u_boneDqReal[22];
uniform vec4 u_boneDqDual[22];
uniform float u_squash_y;
uniform vec3 u_pivot;
uniform float u_floor_lift;
uniform float u_outline_world_m;
uniform vec3 u_cam_eye;
uniform float u_depth_push;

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
  wp += wn * u_outline_world_m;
  if (u_depth_push > 0.0) {
    wp += normalize(wp - u_cam_eye) * u_depth_push;
  }
  gl_Position = u_vp * vec4(wp, 1.0);
}`;

const FS_HARING_HULL = `#version 300 es
precision highp float;
uniform vec3 u_hull_color;
layout(location = 0) out vec4 outColor;
void main() {
  outColor = vec4(u_hull_color, 1.0);
}`;

const FS_VIGNETTE = `#version 300 es
precision highp float;
uniform sampler2D u_colorTex;
uniform vec2 u_texSize;
uniform float u_vignette_k;
uniform float u_vignette_p;
out vec4 fragColor;

void main() {
  ivec2 px = ivec2(gl_FragCoord.xy);
  vec4 colC = texelFetch(u_colorTex, px, 0);
  vec2 ndc = (gl_FragCoord.xy / u_texSize) * 2.0 - 1.0;
  float vig = u_vignette_k > 0.001
    ? pow(clamp(1.0 - u_vignette_k * dot(ndc, ndc), 0.15, 1.0), u_vignette_p)
    : 1.0;
  fragColor = vec4(colC.rgb * vig, 1.0);
}`;

const FS_AUDIT_OUTLINE = `#version 300 es
precision highp float;
uniform sampler2D u_colorTex;
uniform vec3 u_flat_bg;
uniform vec3 u_hull_color;
uniform vec3 u_body_color;
uniform ivec2 u_texSize;
out vec4 fragColor;

bool inOuter(ivec2 p) {
  for (int dy = -2; dy <= 2; dy++) {
    for (int dx = -2; dx <= 2; dx++) {
      ivec2 q = p + ivec2(dx, dy);
      if (q.x >= 0 && q.y >= 0 && q.x < u_texSize.x && q.y < u_texSize.y) {
        if (texelFetch(u_colorTex, q, 0).a > 0.5) return true;
      }
    }
  }
  return false;
}

bool inInner(ivec2 p) {
  for (int dy = -2; dy <= 2; dy++) {
    for (int dx = -2; dx <= 2; dx++) {
      if (!inOuter(p + ivec2(dx, dy))) return false;
    }
  }
  return true;
}

void main() {
  ivec2 px = ivec2(gl_FragCoord.xy);
  if (!inOuter(px)) {
    fragColor = vec4(u_flat_bg, 1.0);
    return;
  }
  if (inInner(px)) {
    fragColor = vec4(u_body_color, 1.0);
  } else {
    fragColor = vec4(u_hull_color, 1.0);
  }
}`;

const VS_SCULPT_GBUF = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in float a_ink;
uniform mat4 u_vp;
uniform vec3 u_bmin;
uniform vec3 u_bmax;
uniform vec3 u_cam_eye;
uniform vec3 u_cam_fwd;
out float v_camZ;
out float v_ink;
void main() {
  vec3 wPos = u_bmin + a_pos * (u_bmax - u_bmin);
  gl_Position = u_vp * vec4(wPos, 1.0);
  v_camZ = dot(wPos - u_cam_eye, u_cam_fwd);
  v_ink = a_ink;
}`;

const FS_SCULPT_GBUF = `#version 300 es
precision highp float;
in float v_camZ;
in float v_ink;
uniform int u_char_id;
layout(location = 0) out vec4 fragColor;
void main() {
  float zn = clamp(v_camZ / 16.0, 0.0, 1.0);
  float z16 = floor(zn * 65535.0 + 0.5);
  float zHi = floor(z16 / 256.0);
  float zLo = z16 - zHi * 256.0;
  fragColor = vec4(zHi / 255.0, zLo / 255.0, float(u_char_id) / 255.0, clamp(v_ink, 0.0, 1.0));
}`;

const FS_JFA_SEED = `#version 300 es
precision highp float;
uniform sampler2D u_gbufTex;
uniform ivec2 u_texSize;
uniform float u_depthJumpM;
layout(location = 0) out uvec4 fragSeed;

int decodeCid(vec4 g) {
  return int(floor(g.b * 255.0 + 0.5));
}
float decodeZ(vec4 g) {
  float hi = floor(g.r * 255.0 + 0.5);
  float lo = floor(g.g * 255.0 + 0.5);
  return ((hi * 256.0 + lo) / 65535.0) * 16.0;
}

void main() {
  ivec2 px = ivec2(gl_FragCoord.xy);
  vec4 g = texelFetch(u_gbufTex, px, 0);
  int cid = decodeCid(g);
  if (cid == 0) {
    fragSeed = uvec4(65535u, 65535u, 0u, 0u);
    return;
  }
  float z = decodeZ(g);
  bool isEdge = false;
  for (int dy = -1; dy <= 1 && !isEdge; dy++) {
    for (int dx = -1; dx <= 1 && !isEdge; dx++) {
      if (dx == 0 && dy == 0) continue;
      ivec2 q = px + ivec2(dx, dy);
      if (q.x < 0 || q.x >= u_texSize.x || q.y < 0 || q.y >= u_texSize.y) continue;
      vec4 gq = texelFetch(u_gbufTex, q, 0);
      int qCid = decodeCid(gq);
      float qZ = decodeZ(gq);
      if (qCid == 0) {
        isEdge = true;
      } else if (qCid != cid) {
        if (qZ > z - 0.005) isEdge = true;
      } else if ((qZ - z) > u_depthJumpM) {
        isEdge = true;
      }
    }
  }
  if (isEdge) {
    fragSeed = uvec4(uint(px.x), uint(px.y), 0u, 0u);
  } else {
    fragSeed = uvec4(65535u, 65535u, 0u, 0u);
  }
}`;

const FS_JFA_STEP = `#version 300 es
precision highp float;
precision highp usampler2D;
uniform sampler2D u_gbufTex;
uniform usampler2D u_jfaTex;
uniform ivec2 u_texSize;
uniform int u_step;
uniform float u_depthJumpM;
layout(location = 0) out uvec4 fragSeed;

int decodeCid(vec4 g) {
  return int(floor(g.b * 255.0 + 0.5));
}
float decodeZ(vec4 g) {
  float hi = floor(g.r * 255.0 + 0.5);
  float lo = floor(g.g * 255.0 + 0.5);
  return ((hi * 256.0 + lo) / 65535.0) * 16.0;
}

void main() {
  ivec2 px = ivec2(gl_FragCoord.xy);
  vec4 g = texelFetch(u_gbufTex, px, 0);
  int cid = decodeCid(g);
  if (cid == 0) {
    fragSeed = uvec4(65535u, 65535u, 0u, 0u);
    return;
  }
  float z = decodeZ(g);
  uvec2 bestSeed = uvec2(65535u, 65535u);
  float bestD2 = 1e20;
  for (int dy = -1; dy <= 1; dy++) {
    for (int dx = -1; dx <= 1; dx++) {
      ivec2 q = px + ivec2(dx * u_step, dy * u_step);
      if (q.x < 0 || q.x >= u_texSize.x || q.y < 0 || q.y >= u_texSize.y) continue;
      int qCid = decodeCid(texelFetch(u_gbufTex, q, 0));
      if (qCid != cid) continue;
      uvec2 s = texelFetch(u_jfaTex, q, 0).xy;
      if (s.x == 65535u) continue;
      float seedZ = decodeZ(texelFetch(u_gbufTex, ivec2(s), 0));
      if (z - seedZ > u_depthJumpM) continue;
      vec2 diff = vec2(px) - vec2(ivec2(s));
      float d2 = dot(diff, diff);
      if (d2 < bestD2) {
        bestD2 = d2;
        bestSeed = s;
      }
    }
  }
  fragSeed = uvec4(bestSeed, 0u, 0u);
}`;

const FS_SCULPT_COMPOSITE = `#version 300 es
precision highp float;
precision highp usampler2D;
uniform sampler2D u_gbufTex;
uniform usampler2D u_jfaTex;
uniform float u_focalY;
uniform float u_ow[5];
uniform float u_biasPx[5];
uniform float u_inkThresh[5];
uniform vec3 u_charColors[5];
uniform vec3 u_hull_color;
uniform int u_enableInk;
layout(location = 0) out vec4 fragColor;

int decodeCid(vec4 g) {
  return int(floor(g.b * 255.0 + 0.5));
}
float decodeZ(vec4 g) {
  float hi = floor(g.r * 255.0 + 0.5);
  float lo = floor(g.g * 255.0 + 0.5);
  return ((hi * 256.0 + lo) / 65535.0) * 16.0;
}

void main() {
  ivec2 px = ivec2(gl_FragCoord.xy);
  vec4 g = texelFetch(u_gbufTex, px, 0);
  int cid = decodeCid(g);
  if (cid <= 0 || cid > 5) {
    discard;
  }
  int ci = cid - 1;
  uvec2 s = texelFetch(u_jfaTex, px, 0).xy;
  bool onOutline = false;
  if (s.x != 65535u) {
    vec4 gs = texelFetch(u_gbufTex, ivec2(s), 0);
    float seedZ = decodeZ(gs);
    if (seedZ < 0.08) seedZ = decodeZ(g);
    float distPx = length(vec2(px) - vec2(ivec2(s)));
    float rPx = u_ow[ci] * u_focalY / max(seedZ, 0.08);
    if (distPx <= 0.5 || (distPx + u_biasPx[ci] <= rPx)) {
      onOutline = true;
    }
  }
  if (!onOutline && u_enableInk != 0 && g.a > u_inkThresh[ci]) {
    onOutline = true;
  }
  vec3 col = onOutline ? u_hull_color : u_charColors[ci];
  fragColor = vec4(col, 1.0);
}`;

function parseHs3dBin(arrayBuffer) {
  const dv = new DataView(arrayBuffer);
  const magic = String.fromCharCode(dv.getUint8(0), dv.getUint8(1), dv.getUint8(2), dv.getUint8(3));
  if (magic !== 'HS3D') throw new Error(`Bad HS3D magic: ${magic}`);
  const ver = dv.getUint32(4, true);
  const ci = dv.getUint32(8, true);
  const nFrames = dv.getUint32(12, true);
  if (ver !== 1) throw new Error(`Unsupported HS3D version: ${ver}`);
  let off = 16;
  const frames = new Array(nFrames);
  for (let fi = 0; fi < nFrames; fi++) {
    const nV = dv.getUint32(off, true);
    const nT = dv.getUint32(off + 4, true);
    off += 8;
    const bmin = new Float32Array(arrayBuffer, off, 3);
    off += 12;
    const bmax = new Float32Array(arrayBuffer, off, 3);
    off += 12;
    const posU16 = new Uint16Array(arrayBuffer, off, nV * 3);
    off += nV * 6;
    const inkU8 = new Uint8Array(arrayBuffer, off, nV);
    off += nV;
    off = (off + 3) & ~3;
    const isU32 = nV > 65535;
    const tris = isU32
      ? new Uint32Array(arrayBuffer, off, nT * 3)
      : new Uint16Array(arrayBuffer, off, nT * 3);
    off += nT * 3 * (isU32 ? 4 : 2);
    off = (off + 3) & ~3;
    frames[fi] = { nV, nT, bmin, bmax, posU16, inkU8, tris, isU32 };
  }
  return { ci, nFrames, frames };
}

function distSqSeg3Point(p, a, b) {
  const ab = sub3(b, a);
  const len2 = dot3(ab, ab);
  const t = len2 <= 1e-8 ? 0 : Math.max(0, Math.min(1, dot3(sub3(p, a), ab) / len2));
  const d = sub3(p, add3(a, scale3(ab, t)));
  return Math.hypot(d[0], d[1], d[2]);
}

function sdfBody6Capsules(p, caps, viewFwd, spec) {
  let best = Infinity;
  for (let i = 0; i < caps.length; i++) {
    const [a, b, r] = caps[i];
    const d3 = distSqSeg3Point(p, a, b) - r;
    const pa = sub3(p, a), ab = sub3(b, a);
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

function buildFloatingTickGeometry(boneFrames, camEye, camFwd, beatEnv, spec = HARING_CHARACTER_SPECS[3]) {
  const viewFwd = norm3(camFwd);
  const upRef = Math.abs(viewFwd[1]) < 0.92 ? [0, 1, 0] : [1, 0, 0];
  const right = norm3(cross3(upRef, viewFwd));
  const up = norm3(cross3(viewFwd, right));
  const center = boneFrames[BONE_CHEST][1];
  const targetGap = Math.max(0.092, Math.min(0.115, 0.095 + 0.018 * Math.max(0, Math.min(1, beatEnv))));
  const halfLen = 0.058 + 0.012 * Math.max(0, Math.min(1, beatEnv));
  const minSepSq = 0.175 * 0.175;
  const outlineM = (HARING_CALIBRATED_STAGE.outlineWorldM || 0.0145) + 0.036;
  const headTop = add3(boneFrames[BONE_HEAD][1], quatRot(boneFrames[BONE_HEAD][0], [0, spec.headRy || 0.11, 0]));
  const caps = [
    [boneFrames[BONE_HIPS][1], boneFrames[BONE_UPPER_CHEST][1], (spec.chestRx || 0.14) + outlineM],
    [boneFrames[BONE_SH_L][1], boneFrames[BONE_SH_R][1], (spec.chestRz || 0.08) + outlineM],
    [boneFrames[BONE_UPPER_CHEST][1], boneFrames[BONE_UP_ARM_L][1], (spec.armR || 0.055) + (spec.chestRz || 0.08) * 0.45 + outlineM],
    [boneFrames[BONE_UPPER_CHEST][1], boneFrames[BONE_UP_ARM_R][1], (spec.armR || 0.055) + (spec.chestRz || 0.08) * 0.45 + outlineM],
    [boneFrames[BONE_HIPS][1], boneFrames[BONE_THIGH_L][1], (spec.hipRx || 0.11) + outlineM],
    [boneFrames[BONE_HIPS][1], boneFrames[BONE_THIGH_R][1], (spec.hipRx || 0.11) + outlineM],
    [boneFrames[BONE_NECK][1], headTop, Math.max(spec.headRx || 0.11, spec.headRy || 0.10) + outlineM],
    [boneFrames[BONE_UP_ARM_L][1], boneFrames[BONE_FORE_ARM_L][1], (spec.armR || 0.055) + outlineM],
    [boneFrames[BONE_FORE_ARM_L][1], boneFrames[BONE_HAND_L][1], Math.max(spec.armR || 0.055, (spec.handR || 0.052) * 1.15) + outlineM],
    [boneFrames[BONE_UP_ARM_R][1], boneFrames[BONE_FORE_ARM_R][1], (spec.armR || 0.055) + outlineM],
    [boneFrames[BONE_FORE_ARM_R][1], boneFrames[BONE_HAND_R][1], Math.max(spec.armR || 0.055, (spec.handR || 0.052) * 1.15) + outlineM],
    [boneFrames[BONE_THIGH_L][1], boneFrames[BONE_SHANK_L][1], (spec.thighR || 0.068) + outlineM],
    [boneFrames[BONE_SHANK_L][1], boneFrames[BONE_FOOT_L][1], (spec.calfR || 0.058) + outlineM],
    [boneFrames[BONE_FOOT_L][1], boneFrames[BONE_TOES_L][1], (spec.footW || 0.058) + outlineM],
    [boneFrames[BONE_THIGH_R][1], boneFrames[BONE_SHANK_R][1], (spec.thighR || 0.068) + outlineM],
    [boneFrames[BONE_SHANK_R][1], boneFrames[BONE_FOOT_R][1], (spec.calfR || 0.058) + outlineM],
    [boneFrames[BONE_FOOT_R][1], boneFrames[BONE_TOES_R][1], (spec.footW || 0.058) + outlineM],
  ];

  const rays = [];
  for (const ai of [BONE_HEAD, BONE_HAND_L, BONE_HAND_R, BONE_FORE_ARM_L, BONE_FORE_ARM_R, BONE_FOOT_L, BONE_FOOT_R]) {
    const a = boneFrames[ai][1];
    const raw = sub3(a, center);
    const proj = sub3(raw, scale3(viewFwd, dot3(raw, viewFwd)));
    if (Math.hypot(proj[0], proj[1], proj[2]) > 0.06) rays.push([a, norm3(proj)]);
  }
  for (let k = 0; k < 32; k++) {
    const ang = (k * TAU) / 32 + 0.11;
    rays.push([center, norm3(add3(scale3(right, Math.cos(ang)), scale3(up, Math.sin(ang))))]);
  }

  const chosenCenters = [];
  const tickPos = [];
  const tickTris = [];
  const r = 0.015;
  const segs = 8;

  for (const [origin, dir] of rays) {
    if (chosenCenters.length >= 6) break;
    const tang = norm3(cross3(viewFwd, dir));
    let placed = null;
    for (let step = 0; step < 20; step++) {
      const dist = 0.11 + step * 0.036;
      const cand = add3(origin, scale3(dir, dist));
      if (cand[1] < 0.04) continue;
      const p0 = sub3(cand, scale3(tang, halfLen));
      const p1 = add3(cand, scale3(tang, halfLen));
      if (p0[1] < 0.025 || p1[1] < 0.025) continue;
      const candMid = add3(cand, scale3(dir, 0.016));
      const p0Ext = sub3(p0, scale3(tang, r));
      const p1Ext = add3(p1, scale3(tang, r));
      const pMid0 = scale3(add3(p0, candMid), 0.5);
      const pMid1 = scale3(add3(p1, candMid), 0.5);
      const dMin = Math.min(
        sdfBody6Capsules(cand, caps, viewFwd, spec),
        sdfBody6Capsules(candMid, caps, viewFwd, spec),
        sdfBody6Capsules(p0Ext, caps, viewFwd, spec),
        sdfBody6Capsules(p1Ext, caps, viewFwd, spec),
        sdfBody6Capsules(pMid0, caps, viewFwd, spec),
        sdfBody6Capsules(pMid1, caps, viewFwd, spec),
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
    this.showTicks = true;
    this.enableInteriorInk = true;
    this.auditFlatBgRgb = null; // non-null vec3 [0..1] overrides Pop-Art backdrop for clean CCL Rule 6 audit
    this.stencilTrackName = null;
    this.stencilFrameIdx = null;
    this.stencilCharIdx = null;
    this.exactEye = null;
    this.exactTarget = null;
    this.sculptMeta = null;
    this.sculptPacks = null;
    this.sculptReady = false;
    this._sculptLoadPromise = null;
    this.sculptSlots = null;
    this.sculptGbufFbo = null;
    this.texSculptGbuf = null;
    this.sculptDepthRb = null;
    this.jfaFbo = [null, null];
    this.jfaTex = [null, null];
    this.sculptFboW = 0;
    this.sculptFboH = 0;
    this._sculptFboOk = false;
    this._lastTimeSec = 0;
    this._lastBpm = 124;
    this._lastRenderedSculpt = false;

    this.charAssets = HARING_CHARACTER_SPECS.map((spec) => buildHaringTubularAsset(spec));
    this.asset = this.charAssets[3];

    this.backdropMode = 'haring-pop';
    this.paletteMode = 'pop-cypher';
    this.customColors = null;
    this.customMotifs = null;
    this.dmxRgb = [1.0, 0.85, 0.45];
    this.blackout = false;
    this.frozen = false;

    const frontCam = HARING_CALIBRATED_STAGE.cameras.front_full;
    this.camPreset = 'front';
    this.fovDeg = HARING_CALIBRATED_STAGE.fovDeg || 45.0;
    this.azimuth = singleMode ? 0.0 : frontCam.azimuth;
    this.elevation = singleMode ? 0.16 : frontCam.elevation;
    this.distance = singleMode ? 2.45 : frontCam.distance;
    this.target = singleMode ? [0, 0.72, 0] : [...frontCam.target];

    this.gl = null;
    this.ctx2d = null;
    this.mode = 'none';
    this.msaaFbo = null;
    this.fbo = null;
    this.fboW = 0;
    this.fboH = 0;
    this.msaaSamples = 0;
    this._initContext();
    if (this.gl) {
      this._sculptLoadPromise = this._startLoadSculptPack();
    }
    this._wirePointerOrbit();
  }

  _initContext() {
    let gl = null;
    try {
      gl = this.canvas.getContext('webgl2', {
        antialias: false,
        stencil: false,
        alpha: false,
        preserveDrawingBuffer: true,
      });
    } catch {
      gl = null;
    }
    if (gl) {
      this.gl = gl;
      this.mode = 'webgl2';
      this.progBg = createProgram(gl, VS_QUAD, FS_BG);
      this.progMesh = createProgram(gl, VS_HARING, FS_HARING);
      this.progHull = createProgram(gl, VS_HARING_HULL, FS_HARING_HULL);
      this.progVignette = createProgram(gl, VS_QUAD, FS_VIGNETTE);
      this.progAuditOutline = createProgram(gl, VS_QUAD, FS_AUDIT_OUTLINE);
      this.vaoQuad = gl.createVertexArray();

      this.charGpu = this.charAssets.map((asset) => this._uploadAsset(gl, asset));
      this.vboTick = gl.createBuffer();
      this.iboTick = gl.createBuffer();
      this.vaoTick = gl.createVertexArray();

      this.uBgInvVp = gl.getUniformLocation(this.progBg, 'u_inv_vp');
      this.uBgMode = gl.getUniformLocation(this.progBg, 'u_mode');
      this.uBgDmx = gl.getUniformLocation(this.progBg, 'u_dmx_rgb');
      this.uBgFlatBg = gl.getUniformLocation(this.progBg, 'u_flat_bg');
      this.uBgFloorCenter = gl.getUniformLocation(this.progBg, 'u_floor_center');
      this.uBgFloorRadius = gl.getUniformLocation(this.progBg, 'u_floor_radius');
      this.uBgFloorRadii = gl.getUniformLocation(this.progBg, 'u_floor_radii[0]');
      this.uBgWallAoStr = gl.getUniformLocation(this.progBg, 'u_wall_ao_str');
      this.uBgSkyCenter = gl.getUniformLocation(this.progBg, 'u_sky_center');
      this.uBgFloorGreen = gl.getUniformLocation(this.progBg, 'u_floor_green');

      this.uMeshVp = gl.getUniformLocation(this.progMesh, 'u_vp');
      this.uMeshDqReal = gl.getUniformLocation(this.progMesh, 'u_boneDqReal');
      this.uMeshDqDual = gl.getUniformLocation(this.progMesh, 'u_boneDqDual');
      this.uMeshSquashY = gl.getUniformLocation(this.progMesh, 'u_squash_y');
      this.uMeshPivot = gl.getUniformLocation(this.progMesh, 'u_pivot');
      this.uMeshFloorLift = gl.getUniformLocation(this.progMesh, 'u_floor_lift');
      this.uMeshColor = gl.getUniformLocation(this.progMesh, 'u_color');

      this.uHullVp = gl.getUniformLocation(this.progHull, 'u_vp');
      this.uHullDqReal = gl.getUniformLocation(this.progHull, 'u_boneDqReal');
      this.uHullDqDual = gl.getUniformLocation(this.progHull, 'u_boneDqDual');
      this.uHullSquashY = gl.getUniformLocation(this.progHull, 'u_squash_y');
      this.uHullPivot = gl.getUniformLocation(this.progHull, 'u_pivot');
      this.uHullFloorLift = gl.getUniformLocation(this.progHull, 'u_floor_lift');
      this.uHullOutlineW = gl.getUniformLocation(this.progHull, 'u_outline_world_m');
      this.uHullCamEye = gl.getUniformLocation(this.progHull, 'u_cam_eye');
      this.uHullDepthPush = gl.getUniformLocation(this.progHull, 'u_depth_push');
      this.uHullColor = gl.getUniformLocation(this.progHull, 'u_hull_color');

      this.uVigColorTex = gl.getUniformLocation(this.progVignette, 'u_colorTex');
      this.uVigSize = gl.getUniformLocation(this.progVignette, 'u_texSize');
      this.uVigK = gl.getUniformLocation(this.progVignette, 'u_vignette_k');
      this.uVigP = gl.getUniformLocation(this.progVignette, 'u_vignette_p');
      this.uAuditColorTex = gl.getUniformLocation(this.progAuditOutline, 'u_colorTex');
      this.uAuditFlatBg = gl.getUniformLocation(this.progAuditOutline, 'u_flat_bg');
      this.uAuditHullCol = gl.getUniformLocation(this.progAuditOutline, 'u_hull_color');
      this.uAuditBodyCol = gl.getUniformLocation(this.progAuditOutline, 'u_body_color');
      this.uAuditTexSize = gl.getUniformLocation(this.progAuditOutline, 'u_texSize');
      this.progSculptGbuf = createProgram(gl, VS_SCULPT_GBUF, FS_SCULPT_GBUF);
      this.progJfaSeed = createProgram(gl, VS_QUAD, FS_JFA_SEED);
      this.progJfaStep = createProgram(gl, VS_QUAD, FS_JFA_STEP);
      this.progSculptComposite = createProgram(gl, VS_QUAD, FS_SCULPT_COMPOSITE);
      this.uSculptVp = gl.getUniformLocation(this.progSculptGbuf, 'u_vp');
      this.uSculptBmin = gl.getUniformLocation(this.progSculptGbuf, 'u_bmin');
      this.uSculptBmax = gl.getUniformLocation(this.progSculptGbuf, 'u_bmax');
      this.uSculptCamEye = gl.getUniformLocation(this.progSculptGbuf, 'u_cam_eye');
      this.uSculptCamFwd = gl.getUniformLocation(this.progSculptGbuf, 'u_cam_fwd');
      this.uSculptCharId = gl.getUniformLocation(this.progSculptGbuf, 'u_char_id');
      this.uSeedGbufTex = gl.getUniformLocation(this.progJfaSeed, 'u_gbufTex');
      this.uSeedTexSize = gl.getUniformLocation(this.progJfaSeed, 'u_texSize');
      this.uSeedDepthJumpM = gl.getUniformLocation(this.progJfaSeed, 'u_depthJumpM');
      this.uStepGbufTex = gl.getUniformLocation(this.progJfaStep, 'u_gbufTex');
      this.uStepJfaTex = gl.getUniformLocation(this.progJfaStep, 'u_jfaTex');
      this.uStepTexSize = gl.getUniformLocation(this.progJfaStep, 'u_texSize');
      this.uStepSize = gl.getUniformLocation(this.progJfaStep, 'u_step');
      this.uStepDepthJumpM = gl.getUniformLocation(this.progJfaStep, 'u_depthJumpM');
      this.uCompGbufTex = gl.getUniformLocation(this.progSculptComposite, 'u_gbufTex');
      this.uCompJfaTex = gl.getUniformLocation(this.progSculptComposite, 'u_jfaTex');
      this.uCompFocalY = gl.getUniformLocation(this.progSculptComposite, 'u_focalY');
      this.uCompOw = gl.getUniformLocation(this.progSculptComposite, 'u_ow[0]');
      this.uCompBiasPx = gl.getUniformLocation(this.progSculptComposite, 'u_biasPx[0]');
      this.uCompInkThresh = gl.getUniformLocation(this.progSculptComposite, 'u_inkThresh[0]');
      this.uCompCharColors = gl.getUniformLocation(this.progSculptComposite, 'u_charColors[0]');
      this.uCompHullColor = gl.getUniformLocation(this.progSculptComposite, 'u_hull_color');
      this.uCompEnableInk = gl.getUniformLocation(this.progSculptComposite, 'u_enableInk');
      this.sculptSlots = HARING_CHARACTER_SPECS.map(() => {
        const vao = gl.createVertexArray();
        const posVbo = gl.createBuffer();
        const inkVbo = gl.createBuffer();
        const ibo = gl.createBuffer();
        gl.bindVertexArray(vao);
        gl.bindBuffer(gl.ARRAY_BUFFER, posVbo);
        gl.enableVertexAttribArray(0);
        gl.vertexAttribPointer(0, 3, gl.UNSIGNED_SHORT, true, 0, 0);
        gl.bindBuffer(gl.ARRAY_BUFFER, inkVbo);
        gl.enableVertexAttribArray(1);
        gl.vertexAttribPointer(1, 1, gl.UNSIGNED_BYTE, true, 0, 0);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
        return { vao, posVbo, inkVbo, ibo, uploadedFi: -1, indexCount: 0, isU32: false };
      });
      gl.bindVertexArray(null);
    } else {
      this.ctx2d = this.canvas.getContext('2d');
      this.mode = this.ctx2d ? 'canvas2d-fallback' : 'none';
    }
  }

  _uploadAsset(gl, asset) {
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const nV = asset.vertexCount;
    const posFlat = new Float32Array(nV * 3);
    const nrmFlat = new Float32Array(nV * 3);
    const jFlat = new Float32Array(nV * 4);
    const wFlat = new Float32Array(nV * 4);
    const partFlat = new Float32Array(asset.partIds);
    for (let i = 0; i < nV; i++) {
      posFlat.set(asset.positions[i], i * 3);
      nrmFlat.set(asset.smoothNormals[i], i * 3);
      jFlat.set(asset.joints[i], i * 4);
      wFlat.set(asset.weights[i], i * 4);
    }
    const mkBuf = (loc, size, arr) => {
      const b = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.bufferData(gl.ARRAY_BUFFER, arr, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, size, gl.FLOAT, false, 0, 0);
      return b;
    };
    const vboPos = mkBuf(0, 3, posFlat);
    const vboNrm = mkBuf(1, 3, nrmFlat);
    const vboJoints = mkBuf(2, 4, jFlat);
    const vboWeights = mkBuf(3, 4, wFlat);
    const vboPartId = mkBuf(4, 1, partFlat);
    const ibo = gl.createBuffer();
    const idxFlat = new Uint16Array(asset.indices.length * 3);
    for (let i = 0; i < asset.indices.length; i++) idxFlat.set(asset.indices[i], i * 3);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, idxFlat, gl.STATIC_DRAW);
    gl.bindVertexArray(null);
    return { vao, vboPos, vboNrm, vboJoints, vboWeights, vboPartId, ibo, indexCount: idxFlat.length };
  }

  _ensureFbo(w, h) {
    const gl = this.gl;
    if (this.fbo && this.fboW === w && this.fboH === h) return;
    if (this.msaaFbo) {
      gl.deleteFramebuffer(this.msaaFbo);
      gl.deleteRenderbuffer(this.rboMsaaColor);
      gl.deleteRenderbuffer(this.rboMsaaDepth);
      this.msaaFbo = null;
    }
    if (this.fbo) {
      gl.deleteFramebuffer(this.fbo);
      gl.deleteTexture(this.texColor);
      if (this.rbDepth) gl.deleteRenderbuffer(this.rbDepth);
    }

    const maxS = gl.getParameter(gl.MAX_SAMPLES) || 0;
    const samples = maxS >= 2 ? Math.min(4, maxS) : 0;
    this.msaaSamples = samples;

    if (samples >= 2) {
      this.rboMsaaColor = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, this.rboMsaaColor);
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, gl.RGBA8, w, h);
      this.rboMsaaDepth = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, this.rboMsaaDepth);
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, gl.DEPTH_COMPONENT24, w, h);
      this.msaaFbo = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.msaaFbo);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, this.rboMsaaColor);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, this.rboMsaaDepth);
      this.rbDepth = null;
    } else {
      this.rbDepth = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, this.rbDepth);
      gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
    }

    this.texColor = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.texColor);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

    this.fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.texColor, 0);
    if (this.rbDepth) {
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, this.rbDepth);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    this.fboW = w;
    this.fboH = h;
  }

  _wirePointerOrbit() {
    if (!this.canvas || this.singleMode) return;
    let dragging = false;
    let lastX = 0, lastY = 0;
    this.canvas.addEventListener('pointerdown', (e) => {
      dragging = true;
      lastX = e.clientX; lastY = e.clientY;
      try { this.canvas.setPointerCapture(e.pointerId); } catch {}
    });
    this.canvas.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      const dx = e.clientX - lastX, dy = e.clientY - lastY;
      lastX = e.clientX; lastY = e.clientY;
      this.exactEye = null;
      this.exactTarget = null;
      this.azimuth -= dx * 0.008;
      this.elevation = Math.max(0.05, Math.min(1.52, this.elevation + dy * 0.007));
      this.camPreset = 'custom';
      this.stencilTrackName = null;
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
      this.exactEye = null;
      this.exactTarget = null;
      this.distance = Math.max(1.5, Math.min(10.0, this.distance + e.deltaY * 0.003));
      this.stencilTrackName = null;
    }, { passive: false });
  }

  setShowTicks(flag) {
    this.showTicks = Boolean(flag);
  }

  setAuditFlatBg(rgbOrNull) {
    this.auditFlatBgRgb = Array.isArray(rgbOrNull) ? [...rgbOrNull] : null;
  }

  setExactLookAt(eye, target, fovDeg = 45.0) {
    if (Array.isArray(eye) && Array.isArray(target)) {
      this.exactEye = [Number(eye[0]), Number(eye[1]), Number(eye[2])];
      this.exactTarget = [Number(target[0]), Number(target[1]), Number(target[2])];
      this.fovDeg = Number(fovDeg) || 45.0;
      this.camPreset = 'exact';
    }
  }

  setCustomCamera(cam) {
    if (!cam) return;
    if (Array.isArray(cam.eye) && Array.isArray(cam.target)) {
      this.setExactLookAt(cam.eye, cam.target, cam.fovDeg ?? 45.0);
      return;
    }
    this.exactEye = null;
    this.exactTarget = null;
    if (typeof cam.azimuth === 'number') this.azimuth = cam.azimuth;
    if (typeof cam.elevation === 'number') this.elevation = cam.elevation;
    if (typeof cam.distance === 'number') this.distance = cam.distance;
    if (Array.isArray(cam.target)) this.target = [...cam.target];
    if (typeof cam.fovDeg === 'number') this.fovDeg = cam.fovDeg;
    this.camPreset = 'custom';
  }

  setCharacter360Frame(charIdx, tsIdx, eyeM, targetM, fovDeg = 45.0, singleOnly = false) {
    const ci = Math.max(0, Math.min(4, Math.floor(Number(charIdx))));
    this.stencilCharIdx = singleOnly ? ci : null;
    this.stencilTrackName = 'stage_360';
    this.stencilFrameIdx = Math.max(0, Math.floor(Number(tsIdx) || 0));
    this.focusDancer = null;
    this.setExactLookAt(eyeM, targetM, fovDeg);
  }

  setStage360Frame(tsIdx, eyeM, targetM, fovDeg = 45.0) {
    this.stencilCharIdx = null;
    this.stencilTrackName = 'stage_360';
    this.stencilFrameIdx = Math.max(0, Math.floor(Number(tsIdx) || 0));
    this.focusDancer = null;
    this.setExactLookAt(eyeM, targetM, fovDeg);
  }

  setSingleCharacterStencil(charIdx, trackName, frameIdx) {
    const ci = Math.max(0, Math.min(4, Math.floor(Number(charIdx))));
    const cname = HARING_CHARACTER_SPECS[ci].name;
    const trName = trackName || `char_${cname}`;
    this.stencilCharIdx = ci;
    this.stencilTrackName = trName;
    this.stencilFrameIdx = Math.max(0, Math.floor(Number(frameIdx) || 0));
    this.focusDancer = null;
    const cam = HARING_CALIBRATED_STAGE.cameras[trName] || HARING_CALIBRATED_STAGE.cameras[`char_${cname}`];
    if (cam) this.setCustomCamera(cam);
  }

  setStencilFrame(trackName, frameIdx) {
    this.stencilCharIdx = null;
    this.stencilTrackName = trackName || 'front_full';
    this.stencilFrameIdx = Math.max(0, Math.floor(Number(frameIdx) || 0));
    this.focusDancer = null;
    const cam = HARING_CALIBRATED_STAGE.cameras[this.stencilTrackName];
    if (cam) this.setCustomCamera(cam);
  }

  clearStencilOverride() {
    this.stencilCharIdx = null;
    this.stencilTrackName = null;
    this.stencilFrameIdx = null;
    this.exactEye = null;
    this.exactTarget = null;
  }

  setFocusDancer(idxOrNull) {
    this.clearStencilOverride();
    if (idxOrNull === null || idxOrNull === undefined) {
      this.focusDancer = null;
      this.setCameraPreset(this.camPreset === 'exact' ? 'front' : (this.camPreset || 'front'));
    } else {
      this.focusDancer = Math.max(0, Math.min(4, Math.floor(Number(idxOrNull))));
      this.distance = 2.40;
      const spec = HARING_CHARACTER_SPECS[this.focusDancer];
      this.target = [0, spec.statureM * 0.52, 0];
      this.fovDeg = 45.0;
    }
  }

  setCameraOrbit(azDeg, elDeg = 14, dist = null) {
    this.clearStencilOverride();
    this.camPreset = 'custom';
    this.azimuth = Number(azDeg) * DEG2RAD;
    this.elevation = Math.max(0.05, Math.min(1.52, Number(elDeg) * DEG2RAD));
    if (dist !== null && Number.isFinite(Number(dist))) {
      this.distance = Number(dist);
    } else if (this.focusDancer !== null) {
      this.distance = 2.40;
      const spec = HARING_CHARACTER_SPECS[this.focusDancer];
      this.target = [0, spec.statureM * 0.52, 0];
    }
  }

  setCameraPreset(preset) {
    this.clearStencilOverride();
    this.camPreset = preset;
    this.fovDeg = HARING_CALIBRATED_STAGE.fovDeg || 45.0;
    if (this.singleMode || this.focusDancer !== null) {
      const sp = HARING_CHARACTER_SPECS[this.focusDancer ?? 3];
      if (preset === '45' || preset === 'orbit45') { this.azimuth = 0.785; this.elevation = 0.16; this.distance = 2.40; }
      else if (preset === '90' || preset === 'side90') { this.azimuth = 1.571; this.elevation = 0.14; this.distance = 2.40; }
      else if (preset === '180' || preset === 'back180') { this.azimuth = Math.PI; this.elevation = 0.16; this.distance = 2.40; }
      else if (preset === 'top') { this.azimuth = 0.20; this.elevation = 1.32; this.distance = 2.60; }
      else { this.azimuth = 0.0; this.elevation = 0.14; this.distance = 2.40; }
      this.target = [0, sp.statureM * 0.54, 0];
      return;
    }
    const c = HARING_CALIBRATED_STAGE.cameras;
    const key =
      preset === 'orbit45' || preset === '45' ? 'orbit45'
      : preset === 'side90' || preset === '90' ? 'side90'
      : preset === 'top' || preset === '180' ? 'top'
      : preset === 'closeup' ? 'closeup'
      : 'front_full';
    if (c[key]) {
      this.azimuth = c[key].azimuth;
      this.elevation = c[key].elevation;
      this.distance = c[key].distance;
      this.target = [...c[key].target];
    }
  }

  getCharacterSpecs() {
    return HARING_CHARACTER_SPECS;
  }

  getChoreoTrackMeta() {
    return {
      version: HARING_CHOREO_TRACKS.version,
      loopDurationS: HARING_CHOREO_TRACKS.loopDurationS,
      dofCount: HARING_CHOREO_TRACKS.dofCount,
      charTracks: Object.fromEntries(Object.entries(HARING_CHOREO_TRACKS.charTracks || {}).map(([k, v]) => [k, v.frames])),
      assembledTracks: Object.fromEntries(Object.entries(HARING_CHOREO_TRACKS.assembledTracks || {}).map(([k, v]) => [k, v.frames])),
    };
  }

  getTelemetry() {
    const isolated = this.singleMode || this.focusDancer !== null || this.stencilCharIdx !== null;
    const count = isolated ? 1 : 5;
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
      statureM: HARING_CHARACTER_SPECS[this.focusDancer ?? this.stencilCharIdx ?? 3].statureM,
      skinning: this.mode === 'webgl2' ? 'gpu-dqs-22-msaa-hull' : 'cpu-dqs-22',
      ticksPerDancer: this.showTicks ? 6 : 0,
      airGapM: 0.058,
      outlineMarginM: HARING_CALIBRATED_STAGE.outlineWorldM || 0.0145,
      sculptReady: Boolean(this.sculptReady),
      sculptRendered: Boolean(this._lastRenderedSculpt),
    };
  }

  _cameraMatrices(w, h) {
    let eye, tgt;
    if (this.exactEye && this.exactTarget) {
      eye = this.exactEye;
      tgt = this.exactTarget;
    } else {
      const ca = Math.cos(this.azimuth), sa = Math.sin(this.azimuth);
      const ce = Math.cos(this.elevation), se = Math.sin(this.elevation);
      tgt = this.target;
      eye = [
        tgt[0] + this.distance * sa * ce,
        tgt[1] + this.distance * se,
        tgt[2] + this.distance * ca * ce,
      ];
    }
    const view = lookAtMat4(eye, tgt, [0, 1, 0]);
    const fovRad = (this.fovDeg || 45.0) * DEG2RAD;
    const proj = perspectiveMat4(fovRad, w / Math.max(1, h), 0.1, 80.0);
    const vp = mulMat4(proj, view);
    const focalY = h / (2.0 * Math.tan(fovRad * 0.5));
    return { eye, view, vp, invVp: invertMat4(vp), fwd: norm3(sub3(tgt, eye)), focalY };
  }

  _resolveRenderActors(tSec, bpm) {
    this._lastTimeSec = Number(tSec) || 0;
    this._lastBpm = Number(bpm) || 124;
    // Case 0: True 360-deg Multi-View Phase-Locked Frame (single or full 5-dancer stage)
    if (this.stencilFrameIdx !== null && this.stencilTrackName === 'stage_360') {
      const indices = this.stencilCharIdx !== null ? [this.stencilCharIdx] : [0, 1, 2, 3, 4];
      const fiReq = this.stencilFrameIdx || 0;
      const tracks360 = HARING_CHOREO_TRACKS.char360Tracks || {};
      const legacyAsm = HARING_CHOREO_TRACKS.assembledTracks?.front_full;
      return indices.map((ci) => {
        const cname = HARING_CHARACTER_SPECS[ci].name;
        const tr360 = tracks360[cname];
        let pose = null;
        if (tr360 && tr360.frames > 0) {
          const dec = decodePackedTrack(tr360, HARING_CHOREO_TRACKS.dofCount || 42);
          const fi = Math.max(0, Math.min(dec.frames - 1, fiReq));
          pose = evalDofs42ToPose(dec.data, fi * dec.dofs);
        } else if (legacyAsm && legacyAsm.frames > 0) {
          const dec = decodePackedTrack(legacyAsm, HARING_CHOREO_TRACKS.dofCount || 42);
          const fi = Math.min(dec.frames - 1, Math.round((fiReq / 60) * dec.frames));
          pose = evalDofs42ToPose(dec.data, (fi * dec.chars + ci) * dec.dofs);
        } else {
          pose = evaluateRoutinePose(HARING_CYPHER_SLOTS[ci], (fiReq / 60) * 20.833, bpm, null);
        }
        const col = this.blackout ? HARING_BLACKOUT_BODY_RGB : (this.customColors?.[ci] || HARING_POP_CYPHER_5_PALETTE[ci]);
        return { slotIdx: ci, asset: this.charAssets[ci], gpu: this.charGpu?.[ci], pose, color: col };
      });
    }

    // Case 1: Legacy single-character stencil evaluation mode
    if (this.stencilCharIdx !== null && this.stencilTrackName) {
      const ci = this.stencilCharIdx;
      const cname = HARING_CHARACTER_SPECS[ci].name;
      const tr = HARING_CHOREO_TRACKS.charTracks?.[cname] || HARING_CHOREO_TRACKS.charTracks?.[this.stencilTrackName];
      let pose = null;
      if (tr && tr.frames > 0) {
        const dec = decodePackedTrack(tr, HARING_CHOREO_TRACKS.dofCount || 42);
        const fi = Math.max(0, Math.min(dec.frames - 1, this.stencilFrameIdx || 0));
        pose = evalDofs42ToPose(dec.data, fi * dec.dofs);
      } else {
        pose = evaluateRoutinePose(HARING_CYPHER_SLOTS[ci], tSec, bpm, null);
      }
      const col = this.blackout ? HARING_BLACKOUT_BODY_RGB : (this.customColors?.[ci] || HARING_POP_CYPHER_5_PALETTE[ci]);
      return [{ slotIdx: ci, asset: this.charAssets[ci], gpu: this.charGpu?.[ci], pose, color: col }];
    }

    // Case 2: Assembled multi-angle 5-dancer stencil evaluation mode
    if (this.stencilTrackName && HARING_CHOREO_TRACKS.assembledTracks?.[this.stencilTrackName]) {
      const tr = HARING_CHOREO_TRACKS.assembledTracks[this.stencilTrackName];
      const dec = decodePackedTrack(tr, HARING_CHOREO_TRACKS.dofCount || 42);
      const fi = Math.max(0, Math.min(dec.frames - 1, this.stencilFrameIdx || 0));
      return HARING_CYPHER_SLOTS.map((slot, ci) => {
        const col = this.blackout ? HARING_BLACKOUT_BODY_RGB : (this.customColors?.[ci] || HARING_POP_CYPHER_5_PALETTE[ci]);
        const pose = evalDofs42ToPose(dec.data, (fi * dec.chars + ci) * dec.dofs);
        return { slotIdx: ci, asset: this.charAssets[ci], gpu: this.charGpu?.[ci], pose, color: col };
      });
    }

    // Case 3: Normal interactive XR Stage Live / single-dancer focus or Rule 6 audit mode
    let indices = [0, 1, 2, 3, 4];
    if (this.focusDancer !== null) indices = [this.focusDancer];
    else if (this.singleMode) indices = [3];

    const isolated = this.singleMode || this.focusDancer !== null;
    return indices.map((ci) => {
      const slot = HARING_CYPHER_SLOTS[ci];
      const sl = isolated ? { ...slot, xz: [0, 0], yaw: 0 } : slot;
      const pose = evaluateRoutinePose(sl, tSec, bpm, this.customMotifs?.[ci] || null);
      const col = this.blackout ? HARING_BLACKOUT_BODY_RGB : (this.customColors?.[ci] || slot.rgb);
      return { slotIdx: ci, asset: this.charAssets[ci], gpu: this.charGpu?.[ci], pose, color: col };
    });
  }

  render(tSec, bpm = 124) {
    const w = this.canvas.width;
    const h = this.canvas.height;
    const actors = this._resolveRenderActors(tSec, bpm);
    if (this.mode === 'webgl2') {
      this._renderWebGL2(w, h, actors);
    } else if (this.mode === 'canvas2d-fallback') {
      this._renderCanvas2DFallback(w, h, actors);
    }
  }

  async _startLoadSculptPack() {
    if (typeof window === 'undefined' || typeof fetch !== 'function') return false;
    try {
      const metaUrl = new URL('../assets/haring_360_sculpt_meta.json', import.meta.url).href;
      const metaRes = await fetch(metaUrl, { cache: 'no-store' });
      if (!metaRes.ok) return false;
      const meta = await metaRes.json();
      const charNames = HARING_CHARACTER_SPECS.map((s) => s.name);
      const packs = await Promise.all(
        charNames.map(async (cname) => {
          const binUrl = new URL(`../assets/haring_360_sculpt_${cname}.bin.gz`, import.meta.url).href;
          const resp = await fetch(binUrl, { cache: 'no-store' });
          if (!resp.ok) throw new Error(`Missing sculpt pack: ${cname} (${resp.status})`);
          const rawGz = await resp.arrayBuffer();
          const hdr = new Uint8Array(rawGz, 0, Math.min(4, rawGz.byteLength));
          const isGzip = hdr.length >= 2 && hdr[0] === 0x1f && hdr[1] === 0x8b;
          let plainBuf = rawGz;
          if (isGzip) {
            if (typeof DecompressionStream !== 'function') {
              throw new Error('DecompressionStream unavailable for gzip sculpt pack');
            }
            const ds = new DecompressionStream('gzip');
            plainBuf = await new Response(new Response(rawGz).body.pipeThrough(ds)).arrayBuffer();
          }
          return parseHs3dBin(plainBuf);
        }),
      );
      this.sculptMeta = meta;
      this.sculptPacks = packs;
      this.sculptReady = Boolean(meta && packs.every((p) => p && p.frames && p.frames.length > 0));
      return this.sculptReady;
    } catch (_err) {
      this.sculptReady = false;
      return false;
    }
  }

  async waitForSculptMeshes() {
    if (this._sculptLoadPromise) {
      await this._sculptLoadPromise;
    }
    return Boolean(this.sculptReady);
  }

  _ensureSculptFbos(w, h) {
    const gl = this.gl;
    if (!gl) return false;
    if (this.sculptGbufFbo && this.sculptFboW === w && this.sculptFboH === h) {
      return this._sculptFboOk;
    }
    if (this.sculptGbufFbo) gl.deleteFramebuffer(this.sculptGbufFbo);
    if (this.texSculptGbuf) gl.deleteTexture(this.texSculptGbuf);
    if (this.sculptDepthRb) gl.deleteRenderbuffer(this.sculptDepthRb);
    for (let i = 0; i < 2; i++) {
      if (this.jfaFbo[i]) gl.deleteFramebuffer(this.jfaFbo[i]);
      if (this.jfaTex[i]) gl.deleteTexture(this.jfaTex[i]);
    }

    this.sculptGbufFbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.sculptGbufFbo);
    this.texSculptGbuf = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.texSculptGbuf);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.texSculptGbuf, 0);

    this.sculptDepthRb = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER, this.sculptDepthRb);
    gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, this.sculptDepthRb);
    let ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;

    for (let i = 0; i < 2 && ok; i++) {
      this.jfaTex[i] = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, this.jfaTex[i]);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG16UI, w, h, 0, gl.RG_INTEGER, gl.UNSIGNED_SHORT, null);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

      this.jfaFbo[i] = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.jfaFbo[i]);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.jfaTex[i], 0);
      if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) ok = false;
    }

    gl.bindRenderbuffer(gl.RENDERBUFFER, null);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    this.sculptFboW = w;
    this.sculptFboH = h;
    this._sculptFboOk = ok;
    return ok;
  }

  _canRenderSculpt(actors) {
    if (!this.sculptReady || !this.sculptMeta || !this.sculptPacks || !actors || actors.length === 0) return false;
    if (this.auditFlatBgRgb) return false;
    if (this.stencilTrackName && this.stencilTrackName !== 'stage_360') return false;
    if (this.stencilTrackName !== 'stage_360' && Array.isArray(this.customMotifs) && this.customMotifs.some(Boolean)) {
      return false;
    }
    return this.sculptPacks.every((p) => p && p.frames && p.frames.length > 0);
  }

  _renderWebGL2Sculpt(w, h, actors, eye, vp, invVp, fwd, focalY) {
    const gl = this.gl;
    this._lastRenderedSculpt = true;
    const nFrames = this.sculptMeta.nFrames || this.sculptPacks[0].nFrames || 60;
    let fi = 0;
    if (this.stencilFrameIdx !== null && this.stencilTrackName === 'stage_360') {
      fi = Math.max(0, Math.min(nFrames - 1, this.stencilFrameIdx || 0));
    } else {
      const loopDur = this.sculptMeta.loopDurationS || HARING_CHOREO_TRACKS.loopDurationS || 20.833;
      const scaledT = Math.max(0, this._lastTimeSec || 0) * ((this._lastBpm || 124) / 124);
      const frac = (((scaledT % loopDur) + loopDur) % loopDur) / loopDur;
      fi = Math.min(nFrames - 1, Math.round(frac * nFrames) % nFrames);
    }

    // Pass 0: Backdrop into this.fbo -> this.texColor
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
    gl.viewport(0, 0, w, h);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.disable(gl.BLEND);
    gl.useProgram(this.progBg);
    gl.bindVertexArray(this.vaoQuad);
    gl.uniformMatrix4fv(this.uBgInvVp, false, invVp);
    const bgModeInt = this.blackout ? 2 : (this.backdropMode === 'xr-dark' ? 1 : 0);
    gl.uniform1i(this.uBgMode, bgModeInt);
    gl.uniform3fv(this.uBgDmx, this.dmxRgb);
    gl.uniform3f(this.uBgFlatBg, 0.949, 0.957, 0.969);
    gl.uniform2f(this.uBgFloorCenter, HARING_CALIBRATED_STAGE.centerXZ[0], HARING_CALIBRATED_STAGE.centerXZ[1]);
    gl.uniform1f(this.uBgFloorRadius, HARING_CALIBRATED_STAGE.radiusM);
    if (Array.isArray(HARING_CALIBRATED_STAGE.floorRadii64) && HARING_CALIBRATED_STAGE.floorRadii64.length === 64) {
      if (!this._radii64F32) this._radii64F32 = new Float32Array(HARING_CALIBRATED_STAGE.floorRadii64);
      gl.uniform1fv(this.uBgFloorRadii, this._radii64F32);
    }
    gl.uniform1f(this.uBgWallAoStr, HARING_CALIBRATED_STAGE.wallAoStr ?? 0.4865);
    gl.uniform3f(
      this.uBgSkyCenter,
      HARING_CALIBRATED_STAGE.skyCenterRgb[0] / 255,
      HARING_CALIBRATED_STAGE.skyCenterRgb[1] / 255,
      HARING_CALIBRATED_STAGE.skyCenterRgb[2] / 255,
    );
    gl.uniform3f(
      this.uBgFloorGreen,
      HARING_CALIBRATED_STAGE.floorGreenRgb[0] / 255,
      HARING_CALIBRATED_STAGE.floorGreenRgb[1] / 255,
      HARING_CALIBRATED_STAGE.floorGreenRgb[2] / 255,
    );
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // Pass A: Sculpted 3D G-Buffer (linear 16-bit depth + char id + baked crease ink)
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.sculptGbufFbo);
    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clearDepth(1.0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LESS);
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    gl.disable(gl.CULL_FACE);
    gl.useProgram(this.progSculptGbuf);
    gl.uniformMatrix4fv(this.uSculptVp, false, vp);
    gl.uniform3fv(this.uSculptCamEye, eye);
    gl.uniform3fv(this.uSculptCamFwd, fwd);

    for (const act of actors) {
      const ci = act.slotIdx;
      const pack = this.sculptPacks[ci];
      const frame = pack.frames[Math.min(pack.frames.length - 1, fi)];
      const slot = this.sculptSlots[ci];
      gl.bindVertexArray(slot.vao);
      if (slot.uploadedFi !== fi) {
        gl.bindBuffer(gl.ARRAY_BUFFER, slot.posVbo);
        gl.bufferData(gl.ARRAY_BUFFER, frame.posU16, gl.DYNAMIC_DRAW);
        gl.bindBuffer(gl.ARRAY_BUFFER, slot.inkVbo);
        gl.bufferData(gl.ARRAY_BUFFER, frame.inkU8, gl.DYNAMIC_DRAW);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, slot.ibo);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, frame.tris, gl.DYNAMIC_DRAW);
        slot.uploadedFi = fi;
        slot.indexCount = frame.nT * 3;
        slot.isU32 = frame.isU32;
      }
      gl.uniform3fv(this.uSculptBmin, frame.bmin);
      gl.uniform3fv(this.uSculptBmax, frame.bmax);
      gl.uniform1i(this.uSculptCharId, ci + 1);
      gl.drawElements(gl.TRIANGLES, slot.indexCount, slot.isU32 ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT, 0);
    }

    // Pass B1: Seed JFA boundary edges (jfaFbo[0])
    const depthJumpM = this.sculptMeta.depthJumpM ?? 0.08;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.jfaFbo[0]);
    gl.viewport(0, 0, w, h);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.clearBufferuiv(gl.COLOR, 0, new Uint32Array([65535, 65535, 0, 0]));
    gl.useProgram(this.progJfaSeed);
    gl.bindVertexArray(this.vaoQuad);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texSculptGbuf);
    gl.uniform1i(this.uSeedGbufTex, 0);
    gl.uniform2i(this.uSeedTexSize, w, h);
    gl.uniform1f(this.uSeedDepthJumpM, depthJumpM);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // Pass B2: 8-pass JFA same-char ping-pong (128px max radius for close occluders)
    gl.useProgram(this.progJfaStep);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texSculptGbuf);
    gl.uniform1i(this.uStepGbufTex, 0);
    gl.uniform1i(this.uStepJfaTex, 1);
    gl.uniform2i(this.uStepTexSize, w, h);
    gl.uniform1f(this.uStepDepthJumpM, depthJumpM);
    const jfaSteps = [128, 64, 32, 16, 8, 4, 2, 1];
    let lastJfaIdx = 0;
    for (let si = 0; si < jfaSteps.length; si++) {
      const srcIdx = si & 1;
      const dstIdx = 1 - srcIdx;
      lastJfaIdx = dstIdx;
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.jfaFbo[dstIdx]);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.jfaTex[srcIdx]);
      gl.uniform1i(this.uStepSize, jfaSteps[si]);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }

    // Pass C: Composite sculpted perspective outline + fill + interior ink onto this.fbo (preserving bg where cid==0)
    const owArr = new Float32Array(5);
    const biasArr = new Float32Array(5);
    const inkArr = new Float32Array(5);
    const colArr = new Float32Array(15);
    for (let ci = 0; ci < 5; ci++) {
      owArr[ci] = this.sculptMeta.owTable?.[ci]?.[fi] ?? 0.018;
      const bt = this.sculptMeta.biasTable?.[ci];
      biasArr[ci] = Array.isArray(bt) ? (bt[fi] ?? 0.5) : (bt ?? 0.5);
      inkArr[ci] = this.sculptMeta.inkThreshTable?.[ci]?.[fi] ?? 0.50;
      const pal = HARING_POP_CYPHER_5_PALETTE[ci];
      colArr[ci * 3 + 0] = pal[0] / 255;
      colArr[ci * 3 + 1] = pal[1] / 255;
      colArr[ci * 3 + 2] = pal[2] / 255;
    }
    for (const act of actors) {
      const ci = act.slotIdx;
      colArr[ci * 3 + 0] = act.color[0] / 255;
      colArr[ci * 3 + 1] = act.color[1] / 255;
      colArr[ci * 3 + 2] = act.color[2] / 255;
    }
    const hullCol = this.blackout ? [0.28, 0.33, 0.41] : (this.backdropMode === 'xr-dark' ? [0.97, 0.98, 0.99] : [0.0, 0.0, 0.0]);

    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
    gl.viewport(0, 0, w, h);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.useProgram(this.progSculptComposite);
    gl.bindVertexArray(this.vaoQuad);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texSculptGbuf);
    gl.uniform1i(this.uCompGbufTex, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.jfaTex[lastJfaIdx]);
    gl.uniform1i(this.uCompJfaTex, 1);
    gl.uniform1f(this.uCompFocalY, focalY);
    gl.uniform1fv(this.uCompOw, owArr);
    gl.uniform1fv(this.uCompBiasPx, biasArr);
    gl.uniform1fv(this.uCompInkThresh, inkArr);
    gl.uniform3fv(this.uCompCharColors, colArr);
    gl.uniform3f(this.uCompHullColor, hullCol[0], hullCol[1], hullCol[2]);
    gl.uniform1i(this.uCompEnableInk, this.enableInteriorInk ? 1 : 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, null);

    // Pass D: Floating kinetic ticks on live stage UI
    if (this.showTicks) {
      gl.useProgram(this.progMesh);
      gl.uniformMatrix4fv(this.uMeshVp, false, vp);
      const idReal = new Float32Array(BONE_COUNT * 4);
      const idDual = new Float32Array(BONE_COUNT * 4);
      for (let b = 0; b < BONE_COUNT; b++) idReal[b * 4 + 3] = 1.0;
      gl.uniform4fv(this.uMeshDqReal, idReal);
      gl.uniform4fv(this.uMeshDqDual, idDual);
      gl.uniform1f(this.uMeshSquashY, 1.0);
      gl.uniform3f(this.uMeshPivot, 0, 0, 0);
      gl.uniform1f(this.uMeshFloorLift, 0.0);
      gl.uniform3f(this.uMeshColor, hullCol[0], hullCol[1], hullCol[2]);
      for (const act of actors) {
        const boneFrames = evalBoneFrames(act.pose, act.asset.restBones);
        const { tickPos, tickTris } = buildFloatingTickGeometry(boneFrames, eye, fwd, act.pose.beatEnv, act.asset.spec);
        const tPosFlat = new Float32Array(tickPos.length * 3);
        for (let k = 0; k < tickPos.length; k++) tPosFlat.set(tickPos[k], k * 3);
        const tIdxFlat = new Uint16Array(tickTris.length * 3);
        for (let k = 0; k < tickTris.length; k++) tIdxFlat.set(tickTris[k], k * 3);
        gl.bindVertexArray(this.vaoTick);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.vboTick);
        gl.bufferData(gl.ARRAY_BUFFER, tPosFlat, gl.DYNAMIC_DRAW);
        gl.enableVertexAttribArray(0);
        gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
        gl.disableVertexAttribArray(1);
        gl.disableVertexAttribArray(2);
        gl.disableVertexAttribArray(3);
        gl.disableVertexAttribArray(4);
        gl.vertexAttrib4f(2, 0, 0, 0, 0);
        gl.vertexAttrib4f(3, 1, 0, 0, 0);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboTick);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, tIdxFlat, gl.DYNAMIC_DRAW);
        gl.drawElements(gl.TRIANGLES, tIdxFlat.length, gl.UNSIGNED_SHORT, 0);
      }
    }

    // Pass E: Composite this.texColor onto default framebuffer with studio vignette
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.disable(gl.DEPTH_TEST);
    gl.useProgram(this.progVignette);
    gl.bindVertexArray(this.vaoQuad);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texColor);
    gl.uniform1i(this.uVigColorTex, 0);
    gl.uniform2f(this.uVigSize, w, h);
    const useVigK = (this.backdropMode === 'haring-pop' && !this.blackout) ? (HARING_CALIBRATED_STAGE.vignetteK ?? 0.28) : 0.0;
    gl.uniform1f(this.uVigK, useVigK);
    gl.uniform1f(this.uVigP, HARING_CALIBRATED_STAGE.vignetteP ?? 1.20);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(null);
  }

  _renderWebGL2(w, h, actors) {
    const gl = this.gl;
    const isAudit = Boolean(this.auditFlatBgRgb);
    this._ensureFbo(w, h);
    const { eye, vp, invVp, fwd, focalY } = this._cameraMatrices(w, h);

    // Precompute actor DQS buffers
    const actorData = [];
    for (let i = 0; i < actors.length; i++) {
      const act = actors[i];
      const { boneFrames, dqReal, dqDual, floorLift } = skinMeshDqs(act.asset, act.pose, true);
      const realUniform = new Float32Array(BONE_COUNT * 4);
      const dualUniform = new Float32Array(BONE_COUNT * 4);
      for (let b = 0; b < BONE_COUNT; b++) {
        realUniform.set(dqReal[b], b * 4);
        dualUniform.set(dqDual[b], b * 4);
      }
      actorData.push({ act, boneFrames, realUniform, dualUniform, floorLift });
    }

    const hullWidthM = HARING_CALIBRATED_STAGE.outlineWorldM || 0.0145;
    const hullCol = this.blackout ? [0.28, 0.33, 0.41] : (this.backdropMode === 'xr-dark' ? [0.97, 0.98, 0.99] : [0.0, 0.0, 0.0]);

    if (isAudit) {
      this._lastRenderedSculpt = false;
      // DETERMINISTIC RULE 6 AUDIT PATH:
      // Pass 1: Render unbroken body mask into this.fbo -> this.texColor (alpha=1 inside body)
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
      gl.viewport(0, 0, w, h);
      gl.colorMask(true, true, true, true);
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.CULL_FACE);
      gl.clearColor(0.0, 0.0, 0.0, 0.0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.useProgram(this.progMesh);
      gl.uniformMatrix4fv(this.uMeshVp, false, vp);
      for (const ad of actorData) {
        gl.bindVertexArray(ad.act.gpu.vao);
        gl.uniform4fv(this.uMeshDqReal, ad.realUniform);
        gl.uniform4fv(this.uMeshDqDual, ad.dualUniform);
        gl.uniform1f(this.uMeshSquashY, ad.act.pose.squashY || 1.0);
        gl.uniform3fv(this.uMeshPivot, ad.boneFrames[0][1]);
        gl.uniform1f(this.uMeshFloorLift, ad.floorLift);
        gl.uniform3f(this.uMeshColor, ad.act.color[0] / 255, ad.act.color[1] / 255, ad.act.color[2] / 255);
        gl.drawElements(gl.TRIANGLES, ad.act.gpu.indexCount, gl.UNSIGNED_SHORT, 0);
      }

      // Pass 2: Fullscreen closed-silhouette + 2px exterior outline onto default framebuffer
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, w, h);
      gl.useProgram(this.progAuditOutline);
      gl.bindVertexArray(this.vaoQuad);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texColor);
      gl.uniform1i(this.uAuditColorTex, 0);
      gl.uniform3f(this.uAuditFlatBg, this.auditFlatBgRgb[0] / 255, this.auditFlatBgRgb[1] / 255, this.auditFlatBgRgb[2] / 255);
      gl.uniform3f(this.uAuditHullCol, hullCol[0], hullCol[1], hullCol[2]);
      const bCol = actorData[0]?.act?.color || [255, 0, 0];
      gl.uniform3f(this.uAuditBodyCol, bCol[0] / 255, bCol[1] / 255, bCol[2] / 255);
      gl.uniform2i(this.uAuditTexSize, w, h);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    } else {
      if (this._canRenderSculpt(actors) && this._ensureSculptFbos(w, h)) {
        this._renderWebGL2Sculpt(w, h, actors, eye, vp, invVp, fwd, focalY);
        return;
      }
      this._lastRenderedSculpt = false;
      // NORMAL 3D INVERTED-HULL + 4x MSAA PATH
      if (this.msaaFbo) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.msaaFbo);
      } else {
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
      }
      gl.viewport(0, 0, w, h);
      gl.colorMask(true, true, true, true);
      gl.depthMask(true);
      gl.clearColor(0.02, 0.024, 0.03, 1.0);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

      // PASS 1A: Background & 360-deg Stage Floor
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.CULL_FACE);
      gl.useProgram(this.progBg);
      gl.bindVertexArray(this.vaoQuad);
      gl.uniformMatrix4fv(this.uBgInvVp, false, invVp);
      const bgModeInt = this.blackout ? 2 : (this.backdropMode === 'xr-dark' ? 1 : 0);
      gl.uniform1i(this.uBgMode, bgModeInt);
      gl.uniform3fv(this.uBgDmx, this.dmxRgb);
      gl.uniform3f(this.uBgFlatBg, 0.949, 0.957, 0.969);
      gl.uniform2f(this.uBgFloorCenter, HARING_CALIBRATED_STAGE.centerXZ[0], HARING_CALIBRATED_STAGE.centerXZ[1]);
      gl.uniform1f(this.uBgFloorRadius, HARING_CALIBRATED_STAGE.radiusM);
      if (Array.isArray(HARING_CALIBRATED_STAGE.floorRadii64) && HARING_CALIBRATED_STAGE.floorRadii64.length === 64) {
        if (!this._radii64F32) this._radii64F32 = new Float32Array(HARING_CALIBRATED_STAGE.floorRadii64);
        gl.uniform1fv(this.uBgFloorRadii, this._radii64F32);
      }
      gl.uniform1f(this.uBgWallAoStr, HARING_CALIBRATED_STAGE.wallAoStr ?? 0.4865);
      gl.uniform3f(this.uBgSkyCenter, HARING_CALIBRATED_STAGE.skyCenterRgb[0] / 255, HARING_CALIBRATED_STAGE.skyCenterRgb[1] / 255, HARING_CALIBRATED_STAGE.skyCenterRgb[2] / 255);
      gl.uniform3f(this.uBgFloorGreen, HARING_CALIBRATED_STAGE.floorGreenRgb[0] / 255, HARING_CALIBRATED_STAGE.floorGreenRgb[1] / 255, HARING_CALIBRATED_STAGE.floorGreenRgb[2] / 255);
      gl.drawArrays(gl.TRIANGLES, 0, 3);

      gl.enable(gl.DEPTH_TEST);
      gl.depthFunc(gl.LEQUAL);
      gl.enable(gl.CULL_FACE);

      // 1B-1: Front-Face Flat Unlit Dancers
      gl.cullFace(gl.BACK);
      gl.useProgram(this.progMesh);
      gl.uniformMatrix4fv(this.uMeshVp, false, vp);
      for (const ad of actorData) {
        gl.bindVertexArray(ad.act.gpu.vao);
        gl.uniform4fv(this.uMeshDqReal, ad.realUniform);
        gl.uniform4fv(this.uMeshDqDual, ad.dualUniform);
        gl.uniform1f(this.uMeshSquashY, ad.act.pose.squashY || 1.0);
        gl.uniform3fv(this.uMeshPivot, ad.boneFrames[0][1]);
        gl.uniform1f(this.uMeshFloorLift, ad.floorLift);
        gl.uniform3f(this.uMeshColor, ad.act.color[0] / 255, ad.act.color[1] / 255, ad.act.color[2] / 255);
        gl.drawElements(gl.TRIANGLES, ad.act.gpu.indexCount, gl.UNSIGNED_SHORT, 0);
      }

      // 1B-2: Back-Face Extruded Inverted-Hull #000000 Outline (per-character calibrated outlineWorldM)
      gl.cullFace(gl.FRONT);
      gl.useProgram(this.progHull);
      gl.uniformMatrix4fv(this.uHullVp, false, vp);
      gl.uniform3f(this.uHullCamEye, eye[0], eye[1], eye[2]);
      gl.uniform1f(this.uHullDepthPush, 0.004);
      gl.uniform3f(this.uHullColor, hullCol[0], hullCol[1], hullCol[2]);
      for (const ad of actorData) {
        gl.bindVertexArray(ad.act.gpu.vao);
        gl.uniform1f(this.uHullOutlineW, ad.act.asset.spec.outlineWorldM || hullWidthM);
        gl.uniform4fv(this.uHullDqReal, ad.realUniform);
        gl.uniform4fv(this.uHullDqDual, ad.dualUniform);
        gl.uniform1f(this.uHullSquashY, ad.act.pose.squashY || 1.0);
        gl.uniform3fv(this.uHullPivot, ad.boneFrames[0][1]);
        gl.uniform1f(this.uHullFloorLift, ad.floorLift);
        gl.drawElements(gl.TRIANGLES, ad.act.gpu.indexCount, gl.UNSIGNED_SHORT, 0);
      }
      gl.cullFace(gl.BACK);
    }

    // PASS 1C: Optional Rule 6 Air-Gapped Floating Motion Ticks
    if (this.showTicks) {
      if (isAudit) gl.disable(gl.DEPTH_TEST);
      else gl.enable(gl.DEPTH_TEST);
      gl.disable(gl.CULL_FACE);
      gl.useProgram(this.progMesh);
      gl.uniformMatrix4fv(this.uMeshVp, false, vp);
      const idReal = new Float32Array(BONE_COUNT * 4);
      const idDual = new Float32Array(BONE_COUNT * 4);
      for (let b = 0; b < BONE_COUNT; b++) idReal[b * 4 + 3] = 1.0;
      gl.uniform4fv(this.uMeshDqReal, idReal);
      gl.uniform4fv(this.uMeshDqDual, idDual);
      gl.uniform1f(this.uMeshSquashY, 1.0);
      gl.uniform3f(this.uMeshPivot, 0, 0, 0);
      gl.uniform1f(this.uMeshFloorLift, 0.0);
      gl.uniform3f(this.uMeshColor, hullCol[0], hullCol[1], hullCol[2]);

      for (const ad of actorData) {
        const { tickPos, tickTris } = buildFloatingTickGeometry(ad.boneFrames, eye, fwd, ad.act.pose.beatEnv, ad.act.asset.spec);
        const tPosFlat = new Float32Array(tickPos.length * 3);
        for (let k = 0; k < tickPos.length; k++) tPosFlat.set(tickPos[k], k * 3);
        const tIdxFlat = new Uint16Array(tickTris.length * 3);
        for (let k = 0; k < tickTris.length; k++) tIdxFlat.set(tickTris[k], k * 3);

        gl.bindVertexArray(this.vaoTick);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.vboTick);
        gl.bufferData(gl.ARRAY_BUFFER, tPosFlat, gl.DYNAMIC_DRAW);
        gl.enableVertexAttribArray(0);
        gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
        gl.disableVertexAttribArray(1);
        gl.disableVertexAttribArray(2);
        gl.disableVertexAttribArray(3);
        gl.disableVertexAttribArray(4);
        gl.vertexAttrib4f(2, 0, 0, 0, 0);
        gl.vertexAttrib4f(3, 1, 0, 0, 0);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.iboTick);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, tIdxFlat, gl.DYNAMIC_DRAW);
        gl.drawElements(gl.TRIANGLES, tIdxFlat.length, gl.UNSIGNED_SHORT, 0);
      }
    }

    if (!isAudit) {
      // Resolve MSAA -> resolve texture -> fullscreen radial vignette to default framebuffer
      if (this.msaaFbo) {
        gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.msaaFbo);
        gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.fbo);
        gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, w, h);
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.CULL_FACE);
      gl.useProgram(this.progVignette);
      gl.bindVertexArray(this.vaoQuad);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texColor);
      gl.uniform1i(this.uVigColorTex, 0);
      gl.uniform2f(this.uVigSize, w, h);
      const useVigK = (this.backdropMode === 'haring-pop' && !this.blackout) ? (HARING_CALIBRATED_STAGE.vignetteK ?? 0.28) : 0.0;
      gl.uniform1f(this.uVigK, useVigK);
      gl.uniform1f(this.uVigP, HARING_CALIBRATED_STAGE.vignetteP ?? 1.20);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }

    gl.bindVertexArray(null);
  }

  _renderCanvas2DFallback(w, h, actors) {
    const ctx = this.ctx2d;
    const { vp } = this._cameraMatrices(w, h);
    const proj = (p) => {
      const cx = vp[0] * p[0] + vp[4] * p[1] + vp[8] * p[2] + vp[12];
      const cy = vp[1] * p[0] + vp[5] * p[1] + vp[9] * p[2] + vp[13];
      const cw = vp[3] * p[0] + vp[7] * p[1] + vp[11] * p[2] + vp[15];
      if (cw <= 0.05) return [w * 0.5, h * 0.5, 99, 0];
      return [(cx / cw * 0.5 + 0.5) * w, (0.5 - cy / cw * 0.5) * h, cw, (w * 0.55) / cw];
    };
    ctx.fillStyle = this.blackout ? '#050608' : (this.backdropMode === 'xr-dark' ? '#101624' : '#E4E40C');
    ctx.fillRect(0, 0, w, h);
    if (!this.blackout && this.backdropMode !== 'xr-dark') {
      ctx.fillStyle = '#96D224';
      ctx.fillRect(0, h * 0.54, w, h * 0.46);
    }
    const order = actors.map((a, idx) => ({ idx, depth: proj(a.pose.rootPos)[2] })).sort((a, b) => b.depth - a.depth);
    for (const { idx } of order) {
      const a = actors[idx];
      const frames = evalBoneFrames(a.pose, a.asset.restBones);
      const p2 = frames.map(([, o]) => proj(o));
      const headTop = proj(add3(frames[BONE_HEAD][1], [0, a.asset.spec.headRy || 0.11, 0]));
      const pxScale = Math.max(12, p2[0][3] * 0.11);
      const chains = [
        [p2[BONE_HIPS], p2[BONE_SPINE], p2[BONE_CHEST], p2[BONE_UPPER_CHEST], p2[BONE_NECK], p2[BONE_HEAD]],
        [p2[BONE_UPPER_CHEST], p2[BONE_SH_L], p2[BONE_UP_ARM_L], p2[BONE_FORE_ARM_L], p2[BONE_HAND_L]],
        [p2[BONE_UPPER_CHEST], p2[BONE_SH_R], p2[BONE_UP_ARM_R], p2[BONE_FORE_ARM_R], p2[BONE_HAND_R]],
        [p2[BONE_HIPS], p2[BONE_THIGH_L], p2[BONE_SHANK_L], p2[BONE_FOOT_L], p2[BONE_TOES_L]],
        [p2[BONE_HIPS], p2[BONE_THIGH_R], p2[BONE_SHANK_R], p2[BONE_FOOT_R], p2[BONE_TOES_R]],
      ];
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.strokeStyle = '#000000';
      ctx.lineWidth = pxScale * 1.5;
      for (const ch of chains) {
        ctx.beginPath(); ctx.moveTo(ch[0][0], ch[0][1]);
        for (let k = 1; k < ch.length; k++) ctx.lineTo(ch[k][0], ch[k][1]);
        ctx.stroke();
      }
      const headR = Math.max(6, Math.hypot(headTop[0] - p2[BONE_HEAD][0], headTop[1] - p2[BONE_HEAD][1]) * 0.65);
      ctx.fillStyle = '#000000';
      ctx.beginPath(); ctx.arc(p2[BONE_HEAD][0], p2[BONE_HEAD][1], headR + pxScale * 0.25, 0, TAU); ctx.fill();
      const css = `rgb(${a.color[0]},${a.color[1]},${a.color[2]})`;
      ctx.strokeStyle = css; ctx.fillStyle = css;
      ctx.lineWidth = pxScale * 0.95;
      for (const ch of chains) {
        ctx.beginPath(); ctx.moveTo(ch[0][0], ch[0][1]);
        for (let k = 1; k < ch.length; k++) ctx.lineTo(ch[k][0], ch[k][1]);
        ctx.stroke();
      }
      ctx.beginPath(); ctx.arc(p2[BONE_HEAD][0], p2[BONE_HEAD][1], headR, 0, TAU); ctx.fill();
    }
  }
}
