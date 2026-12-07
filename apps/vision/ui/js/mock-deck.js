// v1.8 Spatial Deck 오프라인 모의 백엔드 핸들러 (4-Way IPC 패리티).
// Zero external deps, deterministic outputs matching sandbox-runtime mcp.rs contracts.
import { deriveBlockiesHaringSpec } from './blockies-haring.js';

const JOINT_ALIASES = {
  joint_lift_sl01: 'sl01_lift_prismatic',
  sl01_lift_prismatic: 'sl01_lift_prismatic',
  joint_turntable_tt01: 'stage_turntable_revolute',
  stage_turntable_revolute: 'stage_turntable_revolute',
  joint_split_led_left: 'split_led_left_prismatic',
  split_led_left_prismatic: 'split_led_left_prismatic',
  joint_split_led_right: 'split_led_right_prismatic',
  split_led_right_prismatic: 'split_led_right_prismatic',
};

function hslToRgb(hDeg, sPct, lPct) {
  const h = ((hDeg % 360) + 360) % 360;
  const s = Math.max(0, Math.min(1, sPct / 100));
  const l = Math.max(0, Math.min(1, lPct / 100));
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let r1 = 0, g1 = 0, b1 = 0;
  if (h < 60) [r1, g1, b1] = [c, x, 0];
  else if (h < 120) [r1, g1, b1] = [x, c, 0];
  else if (h < 180) [r1, g1, b1] = [0, c, x];
  else if (h < 240) [r1, g1, b1] = [0, x, c];
  else if (h < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return [r1, g1, b1].map((v) => Math.max(16, Math.min(240, Math.round((v + m) * 255))));
}

function parseBpm(prompt, explicit) {
  if (Number.isFinite(explicit)) return Math.max(40, Math.min(220, explicit));
  const m = String(prompt ?? '').match(/(\d+(?:\.\d+)?)\s*bpm/i);
  return m ? Math.max(40, Math.min(220, Number(m[1]))) : 124;
}

function parseMotif(prompt, explicit) {
  const s = String(explicit || prompt || '').toLowerCase();
  if (s.includes('bboy') || s.includes('freeze') || s.includes('프리즈') || s.includes('비보이')) return 'bboy_freeze';
  if (s.includes('hop') || s.includes('jump') || s.includes('점프') || s.includes('홉')) return 'elastic_hop';
  if (s.includes('move') || s.includes('이동') || s.includes('전진')) return 'move_to_xz';
  return 'groove_wave';
}

function parseHeadProp(prompt, explicit) {
  const s = String(explicit || prompt || '').toLowerCase();
  if (s.includes('crown') || s.includes('왕관')) return 'crown';
  if (s.includes('headphone') || s.includes('헤드폰')) return 'headphones';
  if (s.includes('cap') || s.includes('모자') || s.includes('캡')) return 'cap';
  if (s.includes('halo') || s.includes('헤일로')) return 'halo';
  return 'none';
}

export async function charPrompt(args = {}) {
  const prompt = String(args.prompt ?? args.text ?? '124 BPM 그루브 웨이브');
  const actor_id = String(args.actor_id || 'HARING-DECK-01');
  const wallet = String(args.wallet || '0x742d35cc6634c0532925a3b844bc454e4438f44e').toLowerCase();
  const bpm = parseBpm(prompt, args.bpm);
  const motif = parseMotif(prompt, args.motif);
  const head_prop = parseHeadProp(prompt, args.head_prop);
  const spec = deriveBlockiesHaringSpec(wallet);
  const body_rgb = hslToRgb(spec.haring_body_hsl.h_deg, spec.haring_body_hsl.s_pct, spec.haring_body_hsl.l_pct);
  const audit = {
    angle_deg: 0,
    body_color_purity_ratio: 0.998,
    outline_gap_pixels: 0,
    floating_tick_components: 4,
  };
  return {
    ok: true,
    actor_id,
    wallet,
    body_rgb,
    outline_hex: '#000000',
    bpm,
    motif,
    head_prop,
    volume_det: 1.0,
    motion_ticks_count: 8,
    audit,
    summary_ko: `${actor_id} · ${Math.round(bpm)} BPM · 모티프 ${motif} · 프롭 ${head_prop} · 순도 99.80% · 틱 8개`,
  };
}

export async function stageCadPrompt(args = {}) {
  const prompt = String(args.prompt ?? args.text ?? '');
  const s = prompt.toLowerCase();
  const name = String(args.name || 'stage_props_v18');
  const hasExplicit = args.moving_heads != null || args.curved_led != null || args.split_led != null || args.runway != null || args.rack != null
    || /moving|curved|split|runway|rack|무빙|커브드|분할|런웨이|랙|선반/.test(s);

  const joint_names = [];
  const hazard_obbs = [];
  const emissive_surfaces = [];

  const mhCount = !hasExplicit ? 2 : (args.moving_heads != null ? Number(args.moving_heads) : (/moving|무빙/.test(s) ? 2 : 0));
  for (let i = 1; i <= Math.min(16, Math.max(0, mhCount)); i++) {
    const id = `mh_foh_${String(i).padStart(2, '0')}`;
    joint_names.push(`${id}_mount_fixed`, `${id}_pan_revolute`, `${id}_tilt_revolute`);
  }
  if (!hasExplicit || args.curved_led || /curved|커브드/.test(s)) {
    joint_names.push('curved_led_main_fixed');
    emissive_surfaces.push({ width_m: 12.5, height_m: 5.0, nits: 1500, color_rgb: [64, 180, 255], video_slot: 'led_curved_01' });
  }
  if (!hasExplicit || args.split_led || /split|분할/.test(s)) {
    joint_names.push('split_led_left_prismatic', 'split_led_right_prismatic');
    emissive_surfaces.push({ width_m: 3.0, height_m: 4.0, nits: 1400, color_rgb: [255, 140, 88], video_slot: 'led_split_01' });
    hazard_obbs.push({ name: 'OBB-SplitLed-split_led', min_xyz: [-5.85, -2.5, 0.4], max_xyz: [5.85, -1.5, 4.4] });
  }
  if (!hasExplicit || args.runway || /runway|런웨이/.test(s)) {
    joint_names.push('runway_center_elev_prismatic');
    hazard_obbs.push({ name: 'OBB-Runway-runway_center', min_xyz: [-1.45, -1.25, 0.0], max_xyz: [1.45, 7.25, 1.8] });
  }
  if (args.rack || /rack|랙|선반/.test(s)) {
    joint_names.push('rack_a01_fixed');
    hazard_obbs.push({ name: 'OBB-Rack-rack_a01', min_xyz: [2.9, 1.5, 0.0], max_xyz: [7.1, 2.5, 4.8] });
  }

  return {
    ok: true,
    name,
    urdf_xml: `<?xml version="1.0"?><robot name="${name}"><!-- mock SolidCraft CAD --></robot>`,
    hazard_obbs,
    emissive_surfaces,
    joint_names,
    roundtrip_max_err_m: 0.0,
    summary_ko: `${name}: 관절 ${joint_names.length}개 · Hazard OBB ${hazard_obbs.length}개 · 발광면 ${emissive_surfaces.length}개 · 오차 0.000000 m`,
  };
}

export async function stageSliceProgram(args = {}) {
  const slice_idx = Number.isFinite(args.slice_idx) ? Math.max(0, Math.floor(args.slice_idx)) : 0;
  let slice_unit_s;
  let t_start_s;
  let t_end_s;
  if (Number.isFinite(args.t_start_ms) && Number.isFinite(args.t_end_ms)) {
    const dur_ms = Number(args.t_end_ms) - Number(args.t_start_ms);
    if (dur_ms < 250 || dur_ms > 60000) throw `variable slice duration must be in 250..=60000 ms, got ${dur_ms}`;
    t_start_s = Number(args.t_start_ms) / 1000;
    t_end_s = Number(args.t_end_ms) / 1000;
    slice_unit_s = dur_ms / 1000;
  } else {
    slice_unit_s = Number.isFinite(args.slice_unit_s) ? Number(args.slice_unit_s) : 10;
    if (slice_unit_s < 0.25 || slice_unit_s > 60) throw `slice_unit_s must be in 0.25..=60 s, got ${slice_unit_s}`;
    t_start_s = slice_idx * slice_unit_s;
    t_end_s = t_start_s + slice_unit_s;
  }
  const adopted_cam_id = String(args.adopted_cam_id || 'cam_foh_01');
  const pyro_universe = args.pyro_universe != null ? Number(args.pyro_universe) : 64;
  const pyro_non_dimmable = args.pyro_non_dimmable !== false;
  const pyro_armed = !!args.pyro_armed;
  if (pyro_armed && (pyro_universe !== 64 || !pyro_non_dimmable)) {
    throw 'pyro channel must remain isolated on non-dimmable Universe 64';
  }
  const blackout = !!args.blackout;
  const laser_in_frustum = !!args.laser_in_frustum;
  const inherit_from_prev = args.inherit_from_prev !== false;
  const rawDim = Number.isFinite(args.dmx_dimmer_u16) ? Math.max(0, Math.min(65535, Math.round(args.dmx_dimmer_u16))) : 52428;
  const dmx_dimmer_u16 = blackout ? 0 : rawDim;
  const laser_bam_pct = blackout || laser_in_frustum ? 0 : 100;
  const normalized_joints = {};
  if (args.joints && typeof args.joints === 'object') {
    for (const [k, v] of Object.entries(args.joints)) {
      const canon = JOINT_ALIASES[k.trim()] ?? k.trim();
      normalized_joints[canon] = v;
    }
  }
  const freeze = !!args.freeze;
  const sneak_s = Number.isFinite(args.sneak_s) ? Math.max(0, Math.min(30, Number(args.sneak_s))) : 0;
  const group_master_mode = String(args.group_master_mode || 'scaling');
  if (!['scaling', 'exclusive', 'additive', 'inhibit'].includes(group_master_mode)) {
    throw `invalid group_master_mode '${group_master_mode}'`;
  }
  const dimmer_winner = blackout ? 'L2Blackout' : freeze ? 'L4Inspector' : 'L6CueSlice';
  const laser_winner = blackout || laser_in_frustum ? 'L3LaserBam' : 'L6CueSlice';
  const mib_state = dmx_dimmer_u16 === 0 ? 'Prepositioned' : 'BlockedByActiveDimmer';
  return {
    ok: true,
    slice_idx,
    slice_unit_s,
    t_start_s,
    t_end_s,
    adopted_cam_id,
    normalized_joints,
    pyro_universe,
    pyro_non_dimmable,
    pyro_armed,
    dmx_dimmer_u16,
    laser_bam_pct,
    blackout,
    inherit_from_prev,
    freeze,
    sneak_s,
    group_master_mode,
    mib_state,
    dmx_attr_winners: {
      dimmer: dimmer_winner,
      pan_tilt: freeze ? 'L4Inspector' : 'L5PhaserRoboSpot',
      color: blackout ? 'L2Blackout' : 'L6CueSlice',
      laser_bam: laser_winner,
    },
    summary_ko: `슬라이스 #${slice_idx} (${t_start_s}~${t_end_s}s) · 캠 ${adopted_cam_id} · DMX ${dmx_dimmer_u16}/65535 · 관절 ${Object.keys(normalized_joints).length}개`,
  };
}

export async function stageMaskApply(args = {}) {
  const slice_idx = Number.isFinite(args.slice_idx) ? Math.max(0, Math.floor(args.slice_idx)) : 0;
  const width = Math.max(16, Math.min(256, Number(args.width || 64)));
  const height = Math.max(16, Math.min(256, Number(args.height || 64)));
  const seed_frame = Number.isFinite(args.seed_frame) ? Number(args.seed_frame) : 0;
  const frame_count = Math.max(1, Math.min(300, Number(args.frame_count || 10)));
  const pts = Array.isArray(args.points) && args.points.length ? args.points : [{ x: width / 2, y: height / 2, positive: true }];
  const posCount = pts.filter((p) => p.positive !== false).length;
  const fgPx = Math.max(64, posCount * 201);
  return {
    ok: true,
    slice_idx,
    seed_frame,
    propagated_frames: frame_count,
    point_count: pts.length,
    foreground_pixels: fgPx,
    width,
    height,
    summary_ko: `슬라이스 #${slice_idx} 마스크 ${frame_count}프레임 전파 완료 (전경 ${fgPx} px)`,
  };
}

export async function stageRenderStep(args = {}) {
  const slice_idx = Number.isFinite(args.slice_idx) ? Math.max(0, Math.floor(args.slice_idx)) : 0;
  const adopted_cam_id = String(args.adopted_cam_id || 'cam_foh_01');
  const samples_per_pass = Math.max(1, Math.min(64, Number(args.samples_per_pass || 4)));
  const target_samples = Math.max(1, Math.min(256, Number(args.target_samples || 16)));
  const next_passes = Math.max(0, Number(args.completed_passes || 0)) + 1;
  const accumulated_samples = Math.min(target_samples, next_passes * samples_per_pass);
  const stereo_valid_ratio = Number.isFinite(args.stereo_valid_ratio) ? Number(args.stereo_valid_ratio) : 0.92;
  return {
    ok: true,
    slice_idx,
    adopted_cam_id,
    skipped_non_adopted: true,
    completed_passes: next_passes,
    accumulated_samples,
    target_samples,
    done: accumulated_samples >= target_samples,
    optical_warning: stereo_valid_ratio < 0.85,
    stereo_valid_ratio,
  };
}

export async function stageRenderAbort(args = {}) {
  const t0 = performance.now();
  const slice_idx = Number.isFinite(args.slice_idx) ? Math.max(0, Math.floor(args.slice_idx)) : 0;
  const adopted_cam_id = String(args.adopted_cam_id || 'cam_foh_01');
  const abort_latency_us = Math.max(1, Math.round((performance.now() - t0) * 1000));
  return {
    ok: true,
    aborted: true,
    slice_idx,
    adopted_cam_id,
    abort_latency_us,
    within_frame_budget: abort_latency_us <= 16666,
  };
}

const PALETTE_DMX_RGB = [
  [255, 252, 248],
  [255, 178, 64],
  [210, 230, 255],
  [0, 225, 255],
  [255, 42, 210],
  [130, 255, 48],
  [255, 58, 48],
  [158, 92, 255],
  [255, 212, 72],
];

const DMX_SCENARIO_PRESETS = [
  { scenario: 'S1', slug: 'concert_opening', label_ko: 'S1 콘서트 오프닝', bpm: 120.0, dimmer: 55705, rgb: [255, 178, 64], laser: false, slot: 2 },
  { scenario: 'S2', slug: 'club_laser', label_ko: 'S2 클럽 레이저', bpm: 128.0, dimmer: 58982, rgb: [0, 225, 255], laser: true, slot: 4 },
  { scenario: 'S3', slug: 'broadcast_key', label_ko: 'S3 방송 키라이트', bpm: 96.0, dimmer: 51117, rgb: [210, 230, 255], laser: false, slot: 3 },
  { scenario: 'S4', slug: 'idol_dance', label_ko: 'S4 아이돌 댄스', bpm: 132.0, dimmer: 60292, rgb: [255, 42, 210], laser: true, slot: 5 },
  { scenario: 'S5', slug: 'drama_soft', label_ko: 'S5 드라마 소프트', bpm: 74.0, dimmer: 31456, rgb: [158, 92, 255], laser: false, slot: 8 },
  { scenario: 'S6', slug: 'finale_full', label_ko: 'S6 피날레 풀', bpm: 136.0, dimmer: 65535, rgb: [255, 212, 72], laser: true, slot: 9 },
];

function computeDmxState(args = {}) {
  const scn = String(args.scenario || 'S1').trim().toUpperCase();
  const picked = DMX_SCENARIO_PRESETS.find((p) => p.scenario === scn) ?? DMX_SCENARIO_PRESETS[0];
  const freeze = !!args.freeze;
  const blackout = !!args.blackout;
  const interlock_halt = !!args.interlock_halt;
  const clear_stage = Number.isFinite(args.clear_stage) ? Math.max(0, Math.min(3, Math.floor(args.clear_stage))) : 0;
  const sneak_s = Number.isFinite(args.sneak_s) ? Math.max(0, Math.min(30, Number(args.sneak_s))) : 0.0;
  const gm_mode = String(args.group_master_mode || 'scaling');
  if (!['scaling', 'exclusive', 'additive', 'inhibit'].includes(gm_mode)) {
    throw `invalid group_master_mode '${gm_mode}'`;
  }
  const hasExplicitSlot = Number.isFinite(args.palette_slot);
  const slot = hasExplicitSlot
    ? Math.max(1, Math.min(9, Math.floor(args.palette_slot)))
    : picked.slot;
  // v2.1 fix: clear_stage >= 3 (ClearAll) releases L4 back to L6 Cue Slice (NEVER zeroes dimmer!).
  const eff_dimmer = blackout ? 0 : picked.dimmer;
  const color_winner = blackout
    ? 'L2Blackout'
    : (clear_stage >= 3 || !hasExplicitSlot)
      ? 'L6CueSlice'
      : 'L4Inspector';
  const eff_rgb = blackout
    ? [0, 0, 0]
    : (clear_stage >= 3 ? picked.rgb : (PALETTE_DMX_RGB[slot - 1] ?? picked.rgb));
  const winner_top = interlock_halt
    ? 'L1SafetyPark'
    : blackout
      ? 'L2Blackout'
      : picked.laser
        ? 'L3LaserBam'
        : freeze
          ? 'L4Inspector'
          : 'L6CueSlice';
  return {
    ok: true,
    scenario: picked.scenario,
    slug: picked.slug,
    label_ko: picked.label_ko,
    bpm: picked.bpm,
    dimmer_16bit: eff_dimmer,
    key_rgb: eff_rgb,
    laser_armed: picked.laser && !blackout && !interlock_halt,
    palette_slot: slot,
    freeze,
    sneak_s,
    clear_stage,
    group_master_mode: gm_mode,
    blackout,
    interlock_halt,
    pyro_universe: 64,
    pyro_non_dimmable: true,
    active_universes: [1, 2],
    dmx_attr_winners: {
      dimmer: blackout ? 'L2Blackout' : (freeze && clear_stage < 3) ? 'L4Inspector' : 'L6CueSlice',
      pan_tilt: interlock_halt ? 'L1SafetyPark' : (freeze && clear_stage < 3) ? 'L4Inspector' : 'L5PhaserRoboSpot',
      color: color_winner,
      laser_bam: blackout || interlock_halt ? winner_top : picked.laser ? 'L3LaserBam' : 'L6CueSlice',
      top: winner_top,
    },
    summary_ko: `${picked.label_ko} (${Math.round(picked.bpm)} BPM · GM:${gm_mode} · Slot ${slot} · U64 격리)`,
  };
}

export async function stageScenarioSwitch(args = {}) {
  return computeDmxState(args);
}

export async function stageDmxState(args = {}) {
  return computeDmxState(args);
}
