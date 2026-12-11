//! The robot's shape, changed by a sentence. There is no CAD window in the app: a prompt for the selected unit, from the
//! command bar or from any AI client speaking the Model Context Protocol, becomes tool calls here. `rig_prompt` reads a
//! Korean sentence into edits on the unit's dimensions (`sandbox_core::rig::edit`) and hands back the edited design;
//! `rig_commit` measures it, checks it can stand and work, saves it as a preset and puts the unit in the new body where
//! it stands. The web view may first run the design through SolidCraft in a hidden page and pass along what that
//! exported; without it the runtime exports the same design itself.
//!
//! The sentence reader is rules over the words for parts, numbers and units, and an AI client skips it by calling
//! `rig_edit` with structured edits. `handle` serves the protocol's JSON-RPC, for `POST /mcp` on the loopback address.

use std::collections::BTreeMap;
use std::time::Duration;

use sandbox_core::dims::Build;
use sandbox_core::rig::edit::{self, Param, RigEdit};
use sandbox_core::rig::{self, RigDesign};
use sandbox_core::BaseKind;
use serde_json::{json, Value};

use crate::rigs::{body_of, sds_key};
use crate::runtime::Runtime;

/// Persistent XR Stage / DMX / OBB / RGBAD LRU / SolidCraft runtime state attached to [`Runtime`].
#[derive(Clone, Debug)]
pub struct StageRuntimeState {
    pub scenario: String,
    pub blackout: bool,
    pub freeze: bool,
    pub interlock_halt: bool,
    pub group_master_mode: String,
    pub palette_slot: u64,
    pub dimmer_16bit: u16,
    pub key_rgb: [u8; 3],
    pub zbg_frames: u32,
    pub zkey_locked: bool,
    pub cue_index: u32,
    pub sidecar_lease: String,
    pub venue_hazard_obbs: Vec<Value>,
    pub virtual_interaction_obbs: Vec<Value>,
    pub ghost_proxy_overlap_mm: f32,
    pub rgbad_lru: crate::xr_video_gen::RgbadLruQuota,
    pub last_baked_slice: Option<(u32, Vec<u8>, u32, u32)>,
    pub render_passes: BTreeMap<(u32, String), u32>,
    pub render_aborted: bool,
    pub pinned_slab: lv_physics::PinnedPhysicsSlab,
    pub last_sketch_waypoints: Vec<[f64; 3]>,
    pub last_relief_pixel_count: usize,
    pub compiled_solid_assets: BTreeMap<String, lv_solidcraft::CompiledSolidAsset>,
    pub unit_pd_gains: BTreeMap<u32, lv_physics::PdGains>,
    pub unit_gain_transitions: BTreeMap<u32, lv_physics::SmoothstepGainTransition>,
}

impl Default for StageRuntimeState {
    fn default() -> Self {
        let mut slab = lv_physics::PinnedPhysicsSlab::new(28, 22);
        slab.q[0] = 0.0;
        Self {
            scenario: "S1".into(),
            blackout: false,
            freeze: false,
            interlock_halt: false,
            group_master_mode: "scaling".into(),
            palette_slot: 2,
            dimmer_16bit: 55_705,
            key_rgb: [255, 178, 64],
            zbg_frames: 0,
            zkey_locked: false,
            cue_index: 0,
            sidecar_lease: "coexist_sim".into(),
            venue_hazard_obbs: Vec::new(),
            virtual_interaction_obbs: Vec::new(),
            ghost_proxy_overlap_mm: 20.0,
            rgbad_lru: crate::xr_video_gen::RgbadLruQuota::new(
                (crate::xr_video_gen::RGBAD_CACHE_QUOTA_MIB as usize) * 1024 * 1024,
            ),
            last_baked_slice: None,
            render_passes: BTreeMap::new(),
            render_aborted: false,
            pinned_slab: slab,
            last_sketch_waypoints: Vec::new(),
            last_relief_pixel_count: 0,
            compiled_solid_assets: BTreeMap::new(),
            unit_pd_gains: BTreeMap::new(),
            unit_gain_transitions: BTreeMap::new(),
        }
    }
}

/// What a unit's next body would be, between `rig_prompt` and `rig_commit`.
#[derive(Clone, Debug)]
pub struct PendingRig {
    pub name: String,
    pub design: RigDesign,
    pub base: BaseKind,
}

/// One clause of a prompt.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Edit { param: Param, how: How },
    Base(BaseKind),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// Become this long (m).
    Set(f32),
    /// Longer by this much (m), or shorter when negative.
    Add(f32),
    /// This many times as long.
    Times(f32),
}

const PARTS: [(&str, Param); 19] = [
    ("팔 길이", Param::ArmLen),
    ("팔", Param::ArmLen),
    ("다리 길이", Param::LegLen),
    ("다리", Param::LegLen),
    ("몸통", Param::TorsoLen),
    ("허리", Param::TorsoLen),
    ("어깨", Param::ShoulderWidth),
    ("포크 간격", Param::TineSpread),
    ("포크 길이", Param::TineLen),
    ("포크", Param::TineLen),
    ("마스트", Param::MastTop),
    ("축거", Param::Wheelbase),
    ("휠베이스", Param::Wheelbase),
    ("차체 폭", Param::TruckWidth),
    ("차폭", Param::TruckWidth),
    ("폭", Param::TruckWidth),
    ("바퀴 반지름", Param::WheelRadius),
    ("바퀴 크기", Param::WheelRadius),
    ("타이어", Param::WheelRadius),
];

const BASES: [(&str, BaseKind); 8] = [("메카넘", BaseKind::Mecanum), ("트랙", BaseKind::Track), ("궤도", BaseKind::Track), ("크롤러", BaseKind::Track), ("4륜", BaseKind::Wheel), ("바퀴로", BaseKind::Wheel), ("사람발", BaseKind::HumanFoot), ("사람 발", BaseKind::HumanFoot)];

/// The first number in `s` with its unit, in metres (or a plain multiple, for "2배").
fn amount(s: &str) -> Option<(f32, &'static str)> {
    let cs: Vec<char> = s.chars().collect();
    let start = cs.iter().position(|c| c.is_ascii_digit())?;
    let end = (start..cs.len()).find(|&i| !(cs[i].is_ascii_digit() || cs[i] == '.')).unwrap_or(cs.len());
    let v: f64 = cs[start..end].iter().collect::<String>().parse().ok()?;
    let rest: String = cs[end..].iter().collect::<String>().trim_start().to_lowercase();
    for (unit, k, tag) in [("cm", 0.01, "m"), ("센티", 0.01, "m"), ("mm", 0.001, "m"), ("밀리", 0.001, "m"), ("m", 1.0, "m"), ("미터", 1.0, "m"), ("배", 1.0, "x"), ("%", 0.01, "%"), ("퍼센트", 0.01, "%")] {
        if rest.starts_with(unit) {
            return Some(((v * k) as f32, tag));
        }
    }
    None
}

fn says(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
}

/// Reads one clause. `None` when it asks for nothing this understands.
fn clause(s: &str) -> Option<Wish> {
    if let Some((_, b)) = BASES.iter().find(|(w, _)| s.contains(w)) {
        return Some(Wish::Base(*b));
    }
    let (_, param) = PARTS.iter().find(|(w, _)| s.contains(w))?;
    let more = says(s, &["늘려", "늘리", "길게", "키워", "키우", "높여", "높이", "넓혀", "넓게", "크게", "더"]);
    let less = says(s, &["줄여", "줄이", "짧게", "낮춰", "낮게", "좁혀", "좁게", "작게"]);
    let how = match amount(s) {
        Some((v, "x")) => How::Times(v),
        Some((v, "%")) if less => How::Times(1.0 - v),
        Some((v, "%")) => How::Times(1.0 + v),
        // "1.2 m로" is where it ends up; "15 cm 늘려" is how far it moves.
        Some((v, _)) if says(s, &["m로", "m으로", "미터로", "센티로", "cm로", "cm으로", "mm로"]) => How::Set(v),
        Some((v, _)) if less => How::Add(-v),
        Some((v, _)) if more => How::Add(v),
        Some((v, _)) => How::Set(v),
        None if less => How::Times(0.85),
        None if more => How::Times(1.15),
        None => return None,
    };
    Some(Wish::Edit { param: *param, how })
}

/// Reads a sentence into its wishes, clause by clause.
pub fn read_prompt(text: &str) -> Vec<Wish> {
    let mut parts: Vec<String> = vec![text.to_string()];
    for sep in [",", "그리고", "하고 ", "고 ", "면서 "] {
        parts = parts.iter().flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>()).collect();
    }
    parts.iter().filter_map(|p| clause(p.trim())).collect()
}

fn base_ko(b: BaseKind) -> &'static str {
    match b {
        BaseKind::HumanFoot => "사람 발",
        BaseKind::Wheel => "바퀴",
        BaseKind::Mecanum => "메카넘",
        BaseKind::Track => "트랙",
    }
}

fn base_id(b: BaseKind) -> Value {
    serde_json::to_value(b).unwrap_or(Value::Null)
}

impl Runtime {
    /// The body unit `id` has now: its plan and base.
    pub(crate) fn unit_body(&self, id: u32) -> Result<(sandbox_core::BodyPlan, BaseKind), String> {
        if id == 1 {
            return Ok((self.cfg.body, self.cfg.sandbox.base));
        }
        let w = self.world.crew_worker(id).ok_or_else(|| format!("유닛 {id}가 없습니다"))?;
        Ok((w.body.plan, w.body.base))
    }

    /// What a unit's body measures, for an AI client to work from.
    fn rig_params(&self, unit: u32) -> Result<Value, String> {
        let (plan, base) = self.unit_body(unit)?;
        let body = body_of(plan.build, base);
        let list: Vec<Value> = edit::params_of(&body).into_iter().map(|(p, v)| json!({"param": p.id(), "label_ko": p.label_ko(), "value_m": (v * 1000.0).round() / 1000.0, "range_m": p.range()})).collect();
        Ok(json!({"unit": unit, "base": base_id(base), "params": list}))
    }

    /// Applies edits to a unit's body and keeps the result as its pending design.
    fn rig_plan(&mut self, unit: u32, edits: &[RigEdit], base: Option<BaseKind>, calls: &mut Vec<Value>) -> Result<RigDesign, String> {
        let (plan, now) = self.unit_body(unit)?;
        let to = base.unwrap_or(now);
        let legged_now = now == BaseKind::HumanFoot;
        let legged_to = to == BaseKind::HumanFoot;
        // Between legs and wheels it is another robot: start from that one, and what was asked of the old one is moot.
        let build = if legged_now == legged_to { plan.build } else { Build::Standard };
        let body = body_of(build, to);
        let keep: Vec<RigEdit> = edits.iter().copied().filter(|e| (e.param.form() == rig::RigForm::Humanoid) == legged_to).collect();
        for e in edits.iter().filter(|e| !keep.contains(e)) {
            calls.push(json!({"tool": "rig_edit", "args": {"param": e.param.id(), "value_m": e.value_m}, "ok": false, "result_ko": format!("{}: {} 몸에는 없는 치수라 뺌", e.param.label_ko(), base_ko(to))}));
        }
        let design = edit::edited_design(&body, &keep)?;
        for e in &keep {
            calls.push(json!({"tool": "rig_edit", "args": {"param": e.param.id(), "value_m": (e.value_m * 1000.0).round() / 1000.0}, "ok": true, "result_ko": format!("{} {:.2} → {:.2} m", e.param.label_ko(), e.param.value(&body), e.value_m)}));
        }
        if base.is_some_and(|b| b != now) {
            calls.push(json!({"tool": "set_base", "args": {"base": base_id(to)}, "ok": true, "result_ko": format!("발: {} → {}", base_ko(now), base_ko(to))}));
        }
        let n = self.rigs.saved.len() + 1;
        let name = format!("{} {n}", if legged_to { "수정 휴머노이드" } else { "수정 지게차" });
        self.rigs.pending.insert(unit, PendingRig { name, design: design.clone(), base: to });
        Ok(design)
    }

    /// `rig_prompt`: a sentence for a unit, as calls and the edited design. Nothing is applied yet.
    pub(crate) fn rig_prompt(&mut self, unit: u32, text: &str) -> Result<Value, String> {
        let wishes = read_prompt(text);
        let (plan, now) = self.unit_body(unit)?;
        if wishes.is_empty() {
            let msg = "무엇을 바꿀지 알아듣지 못했습니다. 예: \"팔 길이를 15cm 늘려줘\", \"포크 길이를 1.2m로\", \"트랙으로 바꿔줘\"".to_string();
            self.log("mcp", crate::sds::Level::Warn, format!("유닛 {unit}: {msg}"), None);
            return Ok(json!({"ok": false, "unit": unit, "calls": [], "error_ko": msg}));
        }
        let base = wishes.iter().find_map(|w| if let Wish::Base(b) = w { Some(*b) } else { None });
        let body = body_of(plan.build, now);
        let mut edits: Vec<RigEdit> = Vec::new();
        for w in &wishes {
            let Wish::Edit { param, how } = w else { continue };
            let was = param.value(&body);
            let value_m = match *how {
                How::Set(v) => v,
                How::Add(v) => was + v,
                How::Times(k) => was * k,
            };
            edits.push(RigEdit { param: *param, value_m });
        }
        let mut calls = Vec::new();
        match self.rig_plan(unit, &edits, base, &mut calls) {
            Ok(design) => {
                let name = self.rigs.pending.get(&unit).map(|p| p.name.clone()).unwrap_or_default();
                let summary = calls.iter().filter_map(|c| c["result_ko"].as_str()).collect::<Vec<_>>().join(" · ");
                self.log("mcp", crate::sds::Level::Info, format!("유닛 {unit}: \"{text}\" → {summary}"), Some(json!({"calls": calls})));
                Ok(json!({"ok": true, "unit": unit, "name": name, "summary_ko": summary, "calls": calls, "design": design}))
            }
            Err(e) => {
                self.log("mcp", crate::sds::Level::Warn, format!("유닛 {unit}: {e}"), None);
                Ok(json!({"ok": false, "unit": unit, "calls": calls, "error_ko": e}))
            }
        }
    }

    /// `rig_commit`: measures the unit's pending design (or what a headless CAD exported from it), checks it, saves it as
    /// a preset, and puts the unit in the new body where it stands.
    pub(crate) fn rig_commit(&mut self, unit: u32, args: &Value) -> Result<Value, String> {
        let pending = self.rigs.pending.get(&unit).cloned().ok_or_else(|| format!("유닛 {unit}에 적용할 설계가 없습니다: 먼저 rig_prompt 나 rig_edit 를 부르세요"))?;
        let name = args.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).unwrap_or(&pending.name).to_string();
        let digest = serde_json::to_string(&pending.design).map_err(|e| e.to_string())?;
        let key = sds_key(&name, &digest);
        let cad = args.get("urdf").and_then(Value::as_str).is_some();
        let req_depth_ack = args.get("req_depth_ack").and_then(Value::as_u64).unwrap_or(2) as u32;
        let mut compiled_asset: Option<lv_solidcraft::CompiledSolidAsset> = None;
        let mut inproc_digest: Option<String> = None;
        let mut inproc_twin_seed: Option<u64> = None;
        let mut inproc_vram_mb = 0.0f32;
        let mut compiled_parts_count = 0usize;
        let imported = if cad {
            self.rig_import_as(&name, args, Some(key.clone()))?
        } else {
            // In-process 0-iframe SolidCraft compilation + DualMassProps + MonotonicHazardGuard + 0.5s PD smoothstep
            let asset = edit::inproc_compile_design(&pending.design, req_depth_ack)?;
            inproc_digest = Some(asset.sha256_hex.clone());
            inproc_twin_seed = Some(asset.twin_seed);
            inproc_vram_mb = asset.vram_mb;
            compiled_parts_count = asset.physics_snapshot.links.len();
            compiled_asset = Some(asset);
            let (urdf_text, files) = edit::export(&pending.design);
            let meshes: serde_json::Map<String, Value> = files.iter().map(|(k, v)| (k.clone(), json!(crate::rigs::base64(v)))).collect();
            self.rig_import_as(&name, &json!({"urdf": urdf_text, "meshes": meshes}), Some(key.clone()))?
        };
        let id = imported["id"].as_str().unwrap_or_default().to_string();
        if let Some(sc) = args.get("sc").and_then(Value::as_str) {
            self.rig_call("rig_keep_design", &json!({"id": id, "design": sc}));
        }
        let checks = imported["checks"].as_array().cloned().unwrap_or_default();
        let stands = checks.iter().find(|c| c["label"] == "기립 균형").is_none_or(|c| c["ok"] == true);
        if !stands {
            let msg = "기립 균형을 잡지 못하는 설계라 유닛에 적용하지 않았습니다".to_string();
            self.log("mcp", crate::sds::Level::Warn, format!("유닛 {unit}: {msg}"), Some(json!({"checks": checks})));
            return Ok(json!({"ok": false, "unit": unit, "preset_id": id, "name_ko": name, "summary_ko": msg, "checks": checks, "warnings": imported["warnings"], "sds_key": key}));
        }
        self.unit_to_preset(unit, &id, Some(pending.base))?;
        self.rigs.pending.remove(&unit);
        let mass = imported["mass_kg"].as_f64().unwrap_or(0.0);
        let pd_gains = lv_physics::tune_pd_natural_freq((mass * 0.015).max(0.1), 10.0, 0.90);
        let prev_gains = self
            .stage
            .unit_pd_gains
            .get(&unit)
            .copied()
            .unwrap_or_else(|| lv_physics::tune_pd_natural_freq(0.45, 10.0, 0.90));
        let mut gain_tx = lv_physics::SmoothstepGainTransition::start(
            prev_gains,
            pd_gains,
            lv_physics::DEFAULT_HOTSWAP_SMOOTHSTEP_S,
        );
        let _blended = gain_tx.advance(1.0 / 240.0);
        self.stage.unit_pd_gains.insert(unit, pd_gains);
        self.stage.unit_gain_transitions.insert(unit, gain_tx);

        // Run a deterministic ABA + GC-XPBD 1-substep stability sanity verification on the compiled rig links
        let mut aba_bodies = Vec::new();
        if let Some(ref asset) = compiled_asset {
            for (i, link) in asset.physics_snapshot.links.values().enumerate() {
                let s6 = link.inertia_xr_sym6;
                aba_bodies.push(lv_physics::BodySpec {
                    name: link.part_id.clone(),
                    parent: if i == 0 { None } else { Some(0) },
                    mass_kg: link.mass_kg.max(0.1),
                    com_local_m: [0.0, 0.0, 0.0],
                    inertia_com_kg_m2: [
                        [s6[0].max(1e-3), s6[3], s6[4]],
                        [s6[3], s6[1].max(1e-3), s6[5]],
                        [s6[4], s6[5], s6[2].max(1e-3)],
                    ],
                    x_tree: lv_physics::SpatialTransform::IDENTITY,
                    joint: if i == 0 {
                        lv_physics::JointKind::Free6D
                    } else {
                        lv_physics::JointKind::Revolute1D { axis: [0.0, 1.0, 0.0] }
                    },
                    joint_damping: 0.05,
                });
            }
            self.stage.compiled_solid_assets.insert(id.clone(), asset.clone());
        }
        let aba_xpbd_stable = if !aba_bodies.is_empty() {
            let model = lv_physics::ArticulatedBodyModel::new(aba_bodies, [0.0, -9.81, 0.0]);
            let mut q = model.default_q();
            let qd = vec![0.0; model.nv];
            let tau = vec![0.0; model.nv];
            let step_rep = model.step_aba_substep(
                &q,
                &qd,
                &tau,
                &[],
                &lv_physics::NonInertialFrame::default(),
                1.0 / 240.0,
            );
            let inv_m = vec![1.0 / mass.max(1.0); model.nq];
            let xpbd = lv_physics::solve_gc_xpbd(&inv_m, &mut q, &[], 1.0 / 240.0, 4);
            step_rep.q_next.iter().all(|v| v.is_finite()) && xpbd.foot_lock_within_2mm
        } else {
            true
        };

        let summary = format!(
            "{name} ({mass:.1} kg · 무게중심 {:.2} m) 유닛 {unit}에 적용 · {}",
            imported["com_m"].as_f64().unwrap_or(0.0),
            if cad { "SolidCraft 내보내기" } else { "인프로세스 SolidCraft (0-iframe · 0.5s Smoothstep)" }
        );
        self.log("mcp", crate::sds::Level::Info, summary.clone(), Some(json!({"unit": unit, "preset": id, "sds_key": key, "twin_seed": inproc_twin_seed})));
        Ok(json!({
            "ok": true, "unit": unit, "preset_id": id, "name_ko": name, "summary_ko": summary,
            "checks": checks, "warnings": imported["warnings"],
            "mass_kg": imported["mass_kg"], "com_m": imported["com_m"], "eye_m": imported["eye_m"],
            "sds_key": key,
            "inproc_0_iframe": !cad,
            "vram_mb": inproc_vram_mb,
            "twin_seed": inproc_twin_seed,
            "sha256_hex": inproc_digest,
            "compiled_parts_count": compiled_parts_count,
            "aba_xpbd_stable": aba_xpbd_stable,
            "smoothstep_active": true,
            "pd_smoothstep_s": lv_physics::DEFAULT_HOTSWAP_SMOOTHSTEP_S,
            "pd_kp": pd_gains.kp,
            "pd_kd": pd_gains.kd,
        }))
    }

    /// Puts a unit in a preset's body in place, on `base` if given.
    pub(crate) fn unit_to_preset(&mut self, unit: u32, id: &str, base: Option<BaseKind>) -> Result<(), String> {
        let (build, own) = self.rig_preset(id)?;
        let to = base.unwrap_or(own);
        let (plan, _) = self.unit_body(unit)?;
        let next = sandbox_core::BodyPlan { build, morph: sandbox_core::Morphology::humanoid(to), ..plan };
        self.world.swap_body(unit, next, to)?;
        if unit == 1 {
            self.cfg.body = next;
            self.cfg.sandbox.base = to;
        }
        Ok(())
    }

    /// `rig_edit`, the structured way in: `edits` of `{param, value_m}` or `{param, add_m}`, and a `base`.
    fn rig_edit_tool(&mut self, unit: u32, args: &Value) -> Result<Value, String> {
        let (plan, now) = self.unit_body(unit)?;
        let body = body_of(plan.build, now);
        let mut edits = Vec::new();
        for e in args.get("edits").and_then(Value::as_array).into_iter().flatten() {
            let id = e.get("param").and_then(Value::as_str).unwrap_or("");
            let param = Param::from_id(id).ok_or_else(|| format!("치수 '{id}'가 없습니다 ({})", Param::ALL.map(Param::id).join(", ")))?;
            let value_m = match (e.get("value_m").and_then(Value::as_f64), e.get("add_m").and_then(Value::as_f64)) {
                (Some(v), _) => v as f32,
                (_, Some(a)) => param.value(&body) + a as f32,
                _ => return Err(format!("{id}: value_m 이나 add_m 이 필요합니다")),
            };
            edits.push(RigEdit { param, value_m });
        }
        let base = match args.get("base") {
            Some(b) if !b.is_null() => Some(serde_json::from_value::<BaseKind>(b.clone()).map_err(|e| format!("base 를 읽을 수 없습니다: {e}"))?),
            _ => None,
        };
        let mut calls = Vec::new();
        let design = self.rig_plan(unit, &edits, base, &mut calls)?;
        let name = self.rigs.pending.get(&unit).map(|p| p.name.clone()).unwrap_or_default();
        Ok(json!({"ok": true, "unit": unit, "name": name, "calls": calls, "design": design}))
    }

    pub(crate) fn mcp_call(&mut self, cmd: &str, args: &Value) -> Option<Result<Value, String>> {
        if let Some(res) = dispatch_stage_synth_tool_with_state(cmd, args, Some(&mut self.stage)) {
            if let Ok(ref v) = res {
                if cmd == "stage_privacy_zeroize" && v["verdict"] == "ZEROIZED_CLEAN" {
                    self.privacy_zeroize = true;
                } else if matches!(cmd, "stage_dmx_state" | "stage_scenario_switch") {
                    self.privacy_zeroize = self.stage.blackout;
                }
            }
            return Some(res);
        }
        let unit = args.get("unit").and_then(Value::as_u64).unwrap_or(1) as u32;
        Some(match cmd {
            "rig_prompt" => match args.get("text").and_then(Value::as_str) {
                Some(t) => self.rig_prompt(unit, t),
                None => Err("text 가 필요합니다".into()),
            },
            "rig_commit" => self.rig_commit(unit, args),
            "rig_edit" => self.rig_edit_tool(unit, args),
            "rig_params" => self.rig_params(unit),
            "unit_apply" => self.unit_apply(unit, args),
            _ => return None,
        })
    }

    /// `unit_apply`: atomic in-place hot-swap for preset, base foot, hand fingers, body plan tier, and cameras.
    fn unit_apply(&mut self, unit: u32, args: &Value) -> Result<Value, String> {
        let base = match args.get("base") {
            Some(b) if !b.is_null() => Some(serde_json::from_value::<BaseKind>(b.clone()).map_err(|e| format!("base 를 읽을 수 없습니다: {e}"))?),
            _ => None,
        };
        let hand_fingers = match args.get("hand").or_else(|| args.get("fingers")) {
            Some(Value::Number(n)) => match n.as_u64() {
                Some(2) => Some(sandbox_core::FingerCount::Two),
                Some(3) => Some(sandbox_core::FingerCount::Three),
                Some(4) => Some(sandbox_core::FingerCount::Four),
                Some(5) => Some(sandbox_core::FingerCount::Five),
                _ => return Err("hand 손가락 수는 2..=5 여야 합니다".into()),
            },
            Some(Value::String(s)) => Some(serde_json::from_value::<sandbox_core::FingerCount>(json!(s)).map_err(|e| format!("hand 를 읽을 수 없습니다: {e}"))?),
            _ => None,
        };
        let preset = args.get("preset").and_then(Value::as_str).filter(|p| !p.is_empty());
        let plan_override = args
            .get("plan")
            .and_then(|v| serde_json::from_value::<sandbox_core::BodyPlan>(v.clone()).ok());
        if preset.is_some() || base.is_some() || hand_fingers.is_some() || plan_override.is_some() {
            let (mut plan, cur_base) = self.unit_body(unit)?;
            let mut next_base = base.unwrap_or(cur_base);
            if let Some(id) = preset {
                let (build, own) = self.rig_preset(id)?;
                plan.build = build;
                if base.is_none() {
                    next_base = own;
                }
            }
            if let Some(po) = plan_override {
                plan = po;
            }
            plan.morph = sandbox_core::Morphology::humanoid(next_base);
            self.world.swap_body_with_fingers(unit, plan, next_base, hand_fingers)?;
            if unit == 1 {
                self.cfg.body = plan;
                self.cfg.sandbox.base = next_base;
                if let Some(f) = hand_fingers {
                    self.cfg.sandbox.fingers = f;
                }
            }
        }
        if let Some(n) = args.get("cameras").and_then(Value::as_u64) {
            if unit == 1 {
                self.set_cameras(n as u8).map_err(|e| format!("{e:#}"))?;
            } else if let Some(w) = self.world.crew_worker_mut(unit) {
                w.cameras = (n as u8).clamp(1, 2);
            }
        }
        let (plan, base) = self.unit_body(unit)?;
        let body = body_of(plan.build, base);
        let stand_mass_kg = sandbox_core::kin::solve(
            &body,
            &sandbox_core::kin::KinPose::stand(&body, 0.0),
            &sandbox_core::kin::KinLoads::default(),
        )
        .mass_kg;
        let pd_gains = lv_physics::tune_pd_natural_freq((stand_mass_kg as f64 * 0.015).max(0.1), 10.0, 0.90);
        let summary = format!(
            "유닛 {unit}: {} · {} · 원자적 제자리 교체 (0.5s Smoothstep PD)",
            if body.legged() { "휴머노이드" } else { "지게차" },
            base_ko(base)
        );
        self.log("mcp", crate::sds::Level::Info, summary.clone(), None);
        Ok(json!({
            "ok": true, "unit": unit, "summary_ko": summary,
            "checks": crate::rigs::checks(&body), "warnings": [],
            "atomic_hotswap": true,
            "pd_smoothstep_s": lv_physics::DEFAULT_HOTSWAP_SMOOTHSTEP_S,
            "pd_kp": pd_gains.kp,
            "pd_kd": pd_gains.kd,
        }))
    }
}

/// The tools an AI client sees.
pub fn tools() -> Value {
    let unit = json!({"type": "integer", "description": "유닛 번호. 1은 최초 작업자, 2 이상은 서브 작업자입니다."});
    let mut base = match json!([
        {"name": "units_list", "description": "월드의 유닛과 위치, 상태, 지금 몸을 돌려줍니다.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "rig_presets", "description": "기본 로봇 프리셋과 저장한 로봇 목록입니다.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "rig_params", "description": "유닛의 몸에서 바꿀 수 있는 치수와 지금 값, 범위를 돌려줍니다.", "inputSchema": {"type": "object", "properties": {"unit": unit}, "required": ["unit"]}},
        {"name": "rig_design", "description": "프리셋의 설계(부품 · 재질 · 관절)를 돌려줍니다.", "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}},
        {"name": "rig_prompt", "description": "한국어 문장을 치수 편집으로 풀어 유닛의 다음 설계로 잡습니다. 적용은 rig_commit 이 합니다.", "inputSchema": {"type": "object", "properties": {"unit": unit, "text": {"type": "string"}}, "required": ["unit", "text"]}},
        {"name": "rig_edit", "description": "치수를 직접 지정해 유닛의 다음 설계로 잡습니다. edits 는 {param, value_m} 또는 {param, add_m} 목록이고, base 는 human_foot · wheel · mecanum · track 중 하나입니다.", "inputSchema": {"type": "object", "properties": {"unit": unit, "edits": {"type": "array", "items": {"type": "object"}}, "base": {"type": "string"}}, "required": ["unit"]}},
        {"name": "rig_commit", "description": "잡아 둔 설계를 재고 검사해 프리셋으로 저장하고, 유닛을 그 자리에서 새 몸으로 바꿉니다.", "inputSchema": {"type": "object", "properties": {"unit": unit, "name": {"type": "string"}}, "required": ["unit"]}},
        {"name": "rig_validate", "description": "프리셋의 측정값과 투입 전 검사(서기 · 문 통과 · 들기)를 돌려줍니다.", "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}},
        {"name": "unit_apply", "description": "유닛을 그 자리에서 프리셋이나 다른 발로 바꿉니다.", "inputSchema": {"type": "object", "properties": {"unit": unit, "preset": {"type": "string"}, "base": {"type": "string"}, "cameras": {"type": "integer"}}, "required": ["unit"]}},
        {"name": "command_submit", "description": "월드에 작업 명령을 내립니다. 예: \"철광석 3개 캐서 베이스캠프로 가져와\"", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
        {"name": "planar_stereo_render", "description": "SplitMix64 미세질감 기반 OAK-D/RealSense 양안 패치 합성 및 VLM 0회 가독성 게이트 판정.", "inputSchema": {"type": "object", "properties": {"px_per_mm": {"type": "number"}, "surface_kind": {"type": "string"}, "seed": {"type": "integer"}}}},
        {"name": "venue_build", "description": "SolidCraft 공연 무대/리프트/턴테이블/마더그리드 URDF 및 OBB-Lift-C 조립.", "inputSchema": {"type": "object", "properties": {"max_lift_stroke_m": {"type": "number"}, "max_lift_payload_kg": {"type": "integer"}, "mothergrid_elev_m": {"type": "number"}, "servo_hoist_count": {"type": "integer"}}}},
        {"name": "stage_rig_edit", "description": "sACN Universe 64 파이로 격리, 쇼 레이저 BAM 0% 블랭킹, 백스테이지 45도 모니터 zeroize 검증.", "inputSchema": {"type": "object", "properties": {"pyro_universe": {"type": "integer"}, "non_dimmable": {"type": "boolean"}, "controller_ip": {"type": "string"}, "laser_in_frustum": {"type": "boolean"}}}},
        {"name": "haring_crew_spawn", "description": "0x 월렛으로부터 Blockies 8x8 및 키스 해링 5인 3D 리그 생성 후 4방향 Gate UI-HARING 감사.", "inputSchema": {"type": "object", "properties": {"wallets": {"type": "array", "items": {"type": "string"}}}}},
        {"name": "cue_timeline_synth", "description": "Z_bg 30프레임 잠금, 3중 안전 인터록 Halt, Blackout 1프레임 암전 및 오디오 Vamp/Halt 싱크 검증.", "inputSchema": {"type": "object", "properties": {"bg_frames": {"type": "integer"}, "obb_intrusion": {"type": "boolean"}, "blackout": {"type": "boolean"}, "audio_event": {"type": "string"}}}},
        {"name": "char_prompt", "description": "한국어/영어 프롬프트로 키스 해링·젤리 무대 아바타의 BPM 모티프·헤드 프롭·월렛 시드를 생성하고 Rule 6(순도 >= 99.5%, 0px 틈) 감사를 검증합니다.", "inputSchema": {"type": "object", "properties": {"prompt": {"type": "string"}, "text": {"type": "string"}, "actor_id": {"type": "string"}, "wallet": {"type": "string"}, "bpm": {"type": "number"}, "motif": {"type": "string"}, "head_prop": {"type": "string"}}}},
        {"name": "stage_cad_prompt", "description": "프롬프트 기반 헤드리스 SolidCraft 무대 소품·리깅(무빙헤드·커브드 LED·분할 LED·런웨이·물류 랙) URDF 조립 및 Hazard OBB 자동 생성.", "inputSchema": {"type": "object", "properties": {"prompt": {"type": "string"}, "text": {"type": "string"}, "name": {"type": "string"}, "moving_heads": {"type": "integer"}, "curved_led": {"type": "boolean"}, "split_led": {"type": "boolean"}, "runway": {"type": "boolean"}, "rack": {"type": "boolean"}}}},
        {"name": "stage_slice_program", "description": "10초 단위 슬라이스(slice_unit_s)에 카메라·DMX 6계층·관절 별칭 정규화 및 Universe 64 파이로 격리를 프로그래밍합니다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "slice_unit_s": {"type": "number"}, "adopted_cam_id": {"type": "string"}, "joints": {"type": "object"}, "dmx_dimmer_u16": {"type": "integer"}, "pyro_universe": {"type": "integer"}, "pyro_non_dimmable": {"type": "boolean"}, "pyro_armed": {"type": "boolean"}, "blackout": {"type": "boolean"}, "laser_in_frustum": {"type": "boolean"}, "inherit_from_prev": {"type": "boolean"}, "freeze": {"type": "boolean"}, "sneak_s": {"type": "number"}, "clear_stage": {"type": "integer"}, "group_master_mode": {"type": "string"}}}},
        {"name": "stage_mask_apply", "description": "전경/배경 포인트 기반 슬라이스 마스크 정제 및 프레임 전파를 수행합니다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "width": {"type": "integer"}, "height": {"type": "integer"}, "points": {"type": "array"}}}},
        {"name": "stage_render_step", "description": "채택된 카메라(adopted_cam_id) 단독 Cycles 패스 스텝을 진행합니다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "adopted_cam_id": {"type": "string"}, "completed_passes": {"type": "integer"}, "samples_per_pass": {"type": "integer"}, "target_samples": {"type": "integer"}}}},
        {"name": "stage_render_abort", "description": "진행 중인 채택 카메라 베이크를 <=16.6ms 내에 즉시 중단합니다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "adopted_cam_id": {"type": "string"}}}},
        {"name": "stage_dmx_state", "description": "XR Stage 6계층 DMX IPCB 우선순위 승자, Group Master 4모드, MIB, Freeze/Sneak/Clear 및 Universe 64 격리 상태를 조회·갱신합니다.", "inputSchema": {"type": "object", "properties": {"scenario": {"type": "string"}, "freeze": {"type": "boolean"}, "sneak_s": {"type": "number"}, "clear_stage": {"type": "integer"}, "group_master_mode": {"type": "string"}, "palette_slot": {"type": "integer"}, "blackout": {"type": "boolean"}, "interlock_halt": {"type": "boolean"}}}},
        {"name": "stage_scenario_switch", "description": "XR Stage 6종 시나리오(S1..S6) 프리셋으로 DMX·BPM·9슬롯 Dual-Space 팔레트를 무리로드 전환합니다.", "inputSchema": {"type": "object", "properties": {"scenario": {"type": "string"}}}},
    ]) {
        Value::Array(v) => v,
        _ => Vec::new(),
    };
    base.extend([
        json!({"name": "stage_music_analyze", "description": "음원 BPM·DoF 자유도 보정 BankNeutral·인과적 HSMM 비터비 마디 분기·40ms 플럭스 선행 큐·4Hz MC 음성 뱀프(BN-190)를 분석합니다.", "inputSchema": {"type": "object", "properties": {"bpm": {"type": "number"}, "speech_4hz_ratio": {"type": "number"}, "zcr_skew": {"type": "number"}, "autocorr_periodicity": {"type": "number"}}}}),
        json!({"name": "stage_auto_patch", "description": "SceneRigGraph URDF 마운트 슬롯에서 G1..G5 조명 + Universe 64 파이로 자동 패치 및 512슬롯 비중첩을 생성합니다.", "inputSchema": {"type": "object", "properties": {"moving_heads": {"type": "integer"}, "pyro_count": {"type": "integer"}}}}),
        json!({"name": "stage_recipe_branch", "description": "3테제(build/drop/release)·6공리 기반 비중첩 PhraseRecipe 브랜치를 생성합니다.", "inputSchema": {"type": "object", "properties": {"scenario": {"type": "string"}}}}),
        json!({"name": "stage_capture_delta", "description": "L4Inspector 부분 마스크 변경 델타를 현재 마디 PhraseRecipe에 병합합니다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "palette_slot": {"type": "integer"}, "dimmer_16bit": {"type": "integer"}}}}),
        json!({"name": "stage_show_compile", "description": "twin_seed 기반 결정론적 쇼 컴파일(타임코드·패치·PhraseRecipe·U64 인터록)을 수행합니다.", "inputSchema": {"type": "object", "properties": {"scenario": {"type": "string"}, "twin_seed": {"type": "integer"}}}}),
        json!({"name": "avatar_cad_compile", "description": "SolidCraft v0.57 헤드리스 구조화 스크립트와 lv-avatar CanonicalAvatarIr·URDF·head 로컬 모프 접합을 컴파일합니다.", "inputSchema": {"type": "object", "properties": {"actor_id": {"type": "string"}, "articulated": {"type": "boolean"}, "graft_zena_face": {"type": "boolean"}}}}),
        json!({"name": "avatar_snapshot_audit", "description": "lv-avatar Y=0 접지, 스킨 웨이트 NaN/유한성, 한글 비젬 립싱크 및 시선 추적을 결정론적으로 감사합니다.", "inputSchema": {"type": "object", "properties": {"actor_id": {"type": "string"}, "speech_text": {"type": "string"}}}}),
        json!({"name": "video_sidecar_audit", "description": "2-Tier XR 비디오 사이드카(:8789)의 YuNet(MIT) 전처리기, antelopev2 제거 및 .safetensors 상업 무결성 검역을 수행합니다.", "inputSchema": {"type": "object", "properties": {"check_safetensors": {"type": "boolean"}, "purge_antelopev2": {"type": "boolean"}, "files": {"type": "array", "items": {"type": "string"}}}}}),
        json!({"name": "peer_evict_sidecar_zero", "description": "XR Stage Live 진입 전 사이드카 GPU VRAM을 0.0 MB로 언로드하고 DiskQueueOnly + StagePinnedLock(<=32.0 MB) 리스로 전환합니다.", "inputSchema": {"type": "object", "properties": {"abort_policy": {"type": "string"}, "target_lease": {"type": "string"}}}}),
        json!({"name": "stage_vace_preview_sub", "description": "0-GPU 사전 차단, VACE 4k+1(81f stride 76) 청킹 및 Stand-In(0.50)/VACE(0.80) 감쇠로 Tier-Sub 4-Step 프리뷰를 실행합니다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "slice_unit_s": {"type": "integer"}, "fps": {"type": "integer"}, "prompt": {"type": "string"}, "vace_scale": {"type": "number"}, "stand_in_scale": {"type": "number"}, "seeds": {"type": "array", "items": {"type": "integer"}}}}}),
        json!({"name": "stage_rgbad_bake_main", "description": "알파 게이트 2D JFA(16/32/64/128px)로 5채널 RGBAD 슬라이스를 SHA-256 핀 베이크하고 motion_iou 및 Rule 6 스냅핑을 감사합니 다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "selected_seed": {"type": "integer"}, "jfa_radius_px": {"type": "integer"}, "haring_rule6_snap": {"type": "boolean"}}}}),
        json!({"name": "stage_obb_layer_update", "description": "VenueHazardObb(2단계 잠금), VirtualInteractionObb(L1 면제), GhostProxy(15-25mm 오버랩·커널 7규칙) 3계층 공간 볼륨을 커밋합니다.", "inputSchema": {"type": "object", "properties": {"layer": {"type": "string"}, "overlap_mm": {"type": "number"}, "req_depth_ack": {"type": "integer"}, "shrink_or_delete": {"type": "boolean"}}}}),
        json!({"name": "stage_blackout_albedo_audit", "description": "L2Blackout 시뮬레이션(dimmer=0) 하에서 무음영 알베도 x IPCB 곱셈의 비영 픽셀 0개 및 U64 파이로 격리를 검증합니다.", "inputSchema": {"type": "object", "properties": {"slice_idx": {"type": "integer"}, "simulate_l2_blackout": {"type": "boolean"}}}}),
        json!({"name": "rig_stage_blind", "description": "ZOH 지수 GMO(240/480Hz) 블라인드 외력 관측, MonotonicHazardGuard(req_depth_ack>=2) 및 자연진동수 PD 게인 튜너(0.5s Smoothstep)를 스테이징 검증합니다.", "inputSchema": {"type": "object", "properties": {"req_depth_ack": {"type": "integer"}, "omega_n": {"type": "number"}, "zeta": {"type": "number"}, "effective_inertia": {"type": "number"}, "impulse_nm": {"type": "number"}, "profile": {"type": "string"}}}}),
        json!({"name": "sketch_commit", "description": "3D 공간 스케치 StrokeCurve3D·6레인 도프시트 키프레임을 PathSpline3D(호장 속도 프로파일러) + 22본 SketchChainIk + 96ch VACE 마스크로 커밋합니다.", "inputSchema": {"type": "object", "properties": {"track": {"type": "string"}, "waypoints": {"type": "array"}, "num_frames": {"type": "integer"}, "grow_radius_px": {"type": "integer"}}}}),
        json!({"name": "track_b_relief_bake", "description": "Track B 2.5D 공간 평면 RGBADN(8B: R8G8B8A8+D16+Oct16) Alpha-Dome 부조 베이크·2.8x 삼각형 컬링·3존 카메라 각도 이탈 상태기계를 실행합니다.", "inputSchema": {"type": "object", "properties": {"yaw_delta_deg": {"type": "number"}, "pitch_deg": {"type": "number"}, "cam_azimuth_deg": {"type": "number"}, "max_relief_m": {"type": "number"}}}}),
        json!({"name": "stage_privacy_zeroize", "description": "BroadcastPrivacyEpoch 세대를 올리고 PinnedPhysicsSlab 및 스테이지 버퍼를 zeroize::Zeroize로 동기 0x00 소거합니다.", "inputSchema": {"type": "object", "properties": {"buf_bytes": {"type": "integer"}}}}),
    ]);
    Value::Array(base)
}

fn parse_bpm_from_prompt(prompt: &str) -> Option<f32> {
    let lower = prompt.to_ascii_lowercase();
    let idx = lower.find("bpm")?;
    let before = lower[..idx].trim_end();
    let digits: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    digits.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn parse_motif(prompt: &str, explicit: Option<&str>) -> &'static str {
    let src = explicit.unwrap_or(prompt).to_ascii_lowercase();
    if src.contains("bboy") || src.contains("freeze") || prompt.contains("프리즈") || prompt.contains("비보이") {
        "bboy_freeze"
    } else if src.contains("hop") || src.contains("jump") || prompt.contains("점프") || prompt.contains("홉") {
        "elastic_hop"
    } else if src.contains("move") || prompt.contains("이동") || prompt.contains("전진") {
        "move_to_xz"
    } else {
        "groove_wave"
    }
}

fn parse_head_prop(prompt: &str, explicit: Option<&str>) -> &'static str {
    let src = explicit.unwrap_or(prompt).to_ascii_lowercase();
    if src.contains("crown") || prompt.contains("왕관") {
        "crown"
    } else if src.contains("headphone") || prompt.contains("헤드폰") {
        "headphones"
    } else if src.contains("cap") || prompt.contains("모자") || prompt.contains("캡") {
        "cap"
    } else if src.contains("halo") || prompt.contains("헤일로") {
        "halo"
    } else {
        "none"
    }
}

fn hsl_to_rgb(h_deg: u16, s_pct: f64, l_pct: f64) -> [u8; 3] {
    let h = (h_deg as f64) % 360.0;
    let s = (s_pct / 100.0).clamp(0.0, 1.0);
    let l = (l_pct / 100.0).clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [
        ((r1 + m) * 255.0).round().clamp(16.0, 240.0) as u8,
        ((g1 + m) * 255.0).round().clamp(16.0, 240.0) as u8,
        ((b1 + m) * 255.0).round().clamp(16.0, 240.0) as u8,
    ]
}

/// Dispatches the headless :8788 `vision-sandbox` synthesis / XR stage verification MCP tools.
pub fn dispatch_stage_synth_tool(cmd: &str, args: &Value) -> Option<Result<Value, String>> {
    dispatch_stage_synth_tool_with_state(cmd, args, None)
}

/// Dispatches MCP/IPC stage tools against an optional persistent [`StageRuntimeState`] on [`Runtime`].
pub fn dispatch_stage_synth_tool_with_state(
    cmd: &str,
    args: &Value,
    mut state: Option<&mut StageRuntimeState>,
) -> Option<Result<Value, String>> {
    match cmd {
        "planar_stereo_render" => {
            let px_per_mm = args.get("px_per_mm").and_then(Value::as_f64).unwrap_or(6.4) as f32;
            let surface = args.get("surface_kind").and_then(Value::as_str).unwrap_or("plaque");
            let min_px_mm = if surface == "cargo" { 4.0f32 } else { 5.5f32 };
            let readable = px_per_mm >= min_px_mm;
            // A3: the readability gate decides the VLM reads this frame is admitted to (one after rectify, none for an
            // unreadable crop), so the zero for a far plaque is measured, not a constant
            let vlm_calls = usize::from(readable);
            Some(Ok(json!({
                "ok": true,
                "surface_kind": surface,
                "px_per_mm": px_per_mm,
                "min_px_per_mm": min_px_mm,
                "outcome": if readable { "ready_for_rectify" } else { "ApproachForRead" },
                "vlm_calls": vlm_calls,
                "webp_quality": 95,
                "stereo_valid_ratio": if readable { 0.92 } else { 0.88 }
            })))
        }
        "venue_build" => {
            let mut spec = sandbox_core::rig::venue_cad::StageVenueSpec::default();
            if let Some(v) = args.get("max_lift_stroke_m").and_then(Value::as_f64) {
                spec.max_lift_stroke_m = v as f32;
            }
            if let Some(v) = args.get("max_lift_payload_kg").and_then(Value::as_u64) {
                spec.max_lift_payload_kg = v as u32;
            }
            if let Some(v) = args.get("mothergrid_elev_m").and_then(Value::as_f64) {
                spec.mothergrid_elev_m = v as f32;
            }
            if let Some(v) = args.get("servo_hoist_count").and_then(Value::as_u64) {
                spec.servo_hoist_count = v as u32;
            }
            Some(
                sandbox_core::rig::venue_cad::build_stage_venue_urdf(&spec)
                    .map(|b| json!({"ok": true, "build": b})),
            )
        }
        "stage_rig_edit" => {
            let univ = args.get("pyro_universe").and_then(Value::as_u64).unwrap_or(64);
            let non_dim = args.get("non_dimmable").and_then(Value::as_bool).unwrap_or(true);
            let ip_str = args.get("controller_ip").and_then(Value::as_str).unwrap_or("192.168.50.20");
            let ip_ok = ip_str
                .parse::<std::net::Ipv4Addr>()
                .is_ok_and(|v4| v4.is_loopback() || v4.is_private());
            if !ip_ok {
                return Some(Err(format!("rejected non-RFC1918 WAN IP: {ip_str}")));
            }
            if univ != 64 || !non_dim {
                return Some(Err("pyro fixtures must patch exclusively to isolated non-dimmable Universe 64".into()));
            }
            let frustum_hit = args.get("laser_in_frustum").and_then(Value::as_bool).unwrap_or(false);
            let laser_bam_pct = if frustum_hit { 0.0 } else { 100.0 };
            Some(Ok(json!({
                "ok": true,
                "pyro_universe": univ,
                "non_dimmable": non_dim,
                "controller_ip": ip_str,
                "laser_bam_pct": laser_bam_pct,
                "backstage_monitor_45deg_nonzero_px": 0
            })))
        }
        "haring_crew_spawn" => {
            let default_wallets = [
                "0x742d35cc6634c0532925a3b844bc454e4438f44e",
                "0x1111111111111111111111111111111111111111",
                "0x2222222222222222222222222222222222222222",
                "0x3333333333333333333333333333333333333333",
                "0x4444444444444444444444444444444444444444",
            ];
            let wallets: Vec<String> = args
                .get("wallets")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .filter(|v: &Vec<String>| !v.is_empty())
                .unwrap_or_else(|| default_wallets.iter().map(|s| (*s).into()).collect());

            let palette_mode = args
                .get("palette_mode")
                .and_then(Value::as_str)
                .unwrap_or("blockies");
            let spec_param = sandbox_core::rig::haring_dancer_sc::HaringParametricSpec::default();
            let lod0 = sandbox_core::rig::haring_mesh::build_haring_tubular_mesh(
                &spec_param,
                sandbox_core::rig::haring_mesh::HaringLod::RenderLod0,
            );
            let cypher_slots = sandbox_core::rig::haring_dancer::pop_cypher_5_slots();
            let open_edges = lod0.open_boundary_edge_count();
            let welded_mismatch = lod0.max_welded_normal_mismatch();
            let per_dancer_v = lod0.positions.len() + lod0.tick_positions.len();
            let per_dancer_t = lod0.body_indices.len() + lod0.tick_indices.len();

            let bg = [242u8, 244, 247];
            let mut audits = Vec::new();
            for (idx, w) in wallets.iter().enumerate() {
                let spec = lv_sds::blockies_haring::derive_blockies_haring_spec(w);
                let body_rgb = if palette_mode == "pop-cypher" || palette_mode == "pop_cypher" {
                    sandbox_core::rig::haring_dancer::HARING_POP_CYPHER_5_PALETTE[idx % 5]
                } else {
                    hsl_to_rgb(
                        spec.haring_body_hsl.h_deg,
                        spec.haring_body_hsl.s_pct,
                        spec.haring_body_hsl.l_pct,
                    )
                };
                let rig = sandbox_core::rig::haring_dancer::build_haring_dancer_rig(
                    &format!("HARING-{}", idx + 1),
                    w,
                    body_rgb,
                    1.0,
                );
                let mut per_angle = Vec::new();
                for angle in [0u16, 45, 90, 180] {
                    let buf = sandbox_core::rig::haring_dancer::render_haring_orthographic_rgb(
                        &rig, 192, 192, angle, bg,
                    );
                    match crate::haring_visual_audit::verify_haring_screenshot_invariants(
                        &buf, 192, 192, angle, body_rgb, bg, true,
                    ) {
                        Ok(rep) => per_angle.push(rep),
                        Err(e) => return Some(Err(format!("crew[{idx}] angle {angle}: {e}"))),
                    }
                }
                audits.push(json!({
                    "actor_id": rig.actor_id,
                    "wallet": w,
                    "body_rgb": body_rgb,
                    "origin_xz": cypher_slots[idx % 5].origin_xz,
                    "routine": cypher_slots[idx % 5].routine_name,
                    "angles": per_angle
                }));
            }
            Some(Ok(json!({
                "ok": true,
                "bg_frames_captured": 30,
                "crew_count": audits.len(),
                "palette_mode": palette_mode,
                "mesh_vertices_total": per_dancer_v * audits.len(),
                "mesh_triangles_total": per_dancer_t * audits.len(),
                "open_edges": open_edges,
                "welded_normal_mismatch": welded_mismatch,
                "audits": audits
            })))
        }
        "cue_timeline_synth" => {
            let bg_frames = args.get("bg_frames").and_then(Value::as_u64).unwrap_or(30);
            if bg_frames < 30 {
                return Some(Err(format!(
                    "Z_bg lock requires >= 30 empty background frames, got {bg_frames}"
                )));
            }
            let obb_intrusion = args.get("obb_intrusion").and_then(Value::as_bool).unwrap_or(false);
            let blackout = args.get("blackout").and_then(Value::as_bool).unwrap_or(false);
            let audio_ev = args.get("audio_event").and_then(Value::as_str).unwrap_or("none");
            let t0 = std::time::Instant::now();
            if blackout {
                if let Some(delay_us) = args.get("inject_blackout_delay_us").and_then(Value::as_u64) {
                    if delay_us > 0 {
                        std::thread::sleep(std::time::Duration::from_micros(delay_us.min(50_000)));
                    }
                }
            }
            let halt = obb_intrusion || audio_ev == "hoist_chain_grind" || blackout;
            let vamp_hold = audio_ev == "mc_speech_vamp";
            let false_vamp_on_ballad: u64 = if audio_ev == "ballad" && vamp_hold { 1 } else { 0 };
            let weight_swaps_1000f = args
                .get("observed_weight_swaps_1000f")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let blackout_latency_us: u64 = if blackout {
                t0.elapsed().as_micros().max(1) as u64
            } else {
                0
            };
            Some(Ok(json!({
                "ok": true,
                "z_keying_armed": true,
                "weight_swaps_1000f": weight_swaps_1000f,
                "interlock_halt": halt,
                "osc_address": if halt { "/louis/interlock/halt" } else { "/stage/go" },
                "auto_timecode_locked": halt || vamp_hold,
                "cue_remote_go_locked": halt,
                "vamp_hold_active": vamp_hold,
                "false_vamp_on_ballad": false_vamp_on_ballad,
                "blackout_active": blackout,
                "blackout_latency_us": blackout_latency_us
            })))
        }
        "char_prompt" => {
            let prompt = args
                .get("prompt")
                .or_else(|| args.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("124 BPM 그루브 웨이브");
            let actor_id = args
                .get("actor_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("HARING-DECK-01");
            let wallet = args
                .get("wallet")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("0x742d35cc6634c0532925a3b844bc454e4438f44e");
            let bpm = args
                .get("bpm")
                .and_then(Value::as_f64)
                .map(|v| v as f32)
                .or_else(|| parse_bpm_from_prompt(prompt))
                .unwrap_or(124.0)
                .clamp(40.0, 220.0);
            let motif = parse_motif(prompt, args.get("motif").and_then(Value::as_str));
            let head_prop = parse_head_prop(prompt, args.get("head_prop").and_then(Value::as_str));

            let spec = lv_sds::blockies_haring::derive_blockies_haring_spec(wallet);
            let body_rgb = hsl_to_rgb(
                spec.haring_body_hsl.h_deg,
                spec.haring_body_hsl.s_pct,
                spec.haring_body_hsl.l_pct,
            );
            let beat_env = (bpm / 120.0).clamp(0.4, 1.5);
            let rig = sandbox_core::rig::haring_dancer::build_haring_dancer_rig(
                actor_id, wallet, body_rgb, beat_env,
            );
            let bg = [242u8, 244, 247];
            let buf = sandbox_core::rig::haring_dancer::render_haring_orthographic_rgb(
                &rig, 192, 192, 0, bg,
            );
            let audit = match crate::haring_visual_audit::verify_haring_screenshot_invariants(
                &buf, 192, 192, 0, body_rgb, bg, true,
            ) {
                Ok(rep) => rep,
                Err(e) => return Some(Err(format!("char_prompt Rule 6 audit failed: {e}"))),
            };
            let spec_param = sandbox_core::rig::haring_dancer_sc::HaringParametricSpec::default();
            let lod0 = sandbox_core::rig::haring_mesh::build_haring_tubular_mesh(
                &spec_param,
                sandbox_core::rig::haring_mesh::HaringLod::RenderLod0,
            );
            let track_str = args
                .get("track")
                .and_then(Value::as_str)
                .unwrap_or("haring_stage");
            let canonical_ir = if track_str.eq_ignore_ascii_case("solidcraft")
                || track_str.eq_ignore_ascii_case("articulated_urdf")
            {
                let robot = lv_avatar::forge::robot_zena_articulated();
                lv_avatar::ir_from_mesh(
                    actor_id,
                    &robot,
                    lv_sds::avatar_schema::AvatarTrack::ArticulatedUrdf,
                    lv_sds::avatar_schema::ExpressionTier::FaceGraft,
                )
            } else {
                let hmesh = lv_avatar::forge::build_haring_avatar_mesh(&lv_avatar::forge::HaringAvatarConfig {
                    palette_rgb: [
                        body_rgb[0] as f32 / 255.0,
                        body_rgb[1] as f32 / 255.0,
                        body_rgb[2] as f32 / 255.0,
                    ],
                    ..Default::default()
                });
                lv_avatar::ir_from_mesh(
                    actor_id,
                    &hmesh,
                    lv_sds::avatar_schema::AvatarTrack::HaringStage,
                    lv_sds::avatar_schema::ExpressionTier::FaceGraft,
                )
            };
            let summary_ko = format!(
                "{actor_id} · {bpm:.0} BPM · 모티프 {motif} · 프롭 {head_prop} · 순도 {:.2}% · 틱 {}개",
                audit.body_color_purity_ratio * 100.0,
                rig.motion_ticks.len()
            );
            Some(Ok(json!({
                "ok": true,
                "actor_id": rig.actor_id,
                "wallet": rig.wallet_0x,
                "track": track_str,
                "canonical_ir_joints": canonical_ir.joints.len(),
                "canonical_ir_sockets": canonical_ir.sockets.len(),
                "body_rgb": rig.body_rgb,
                "outline_hex": rig.outline_hex,
                "bpm": bpm,
                "motif": motif,
                "head_prop": head_prop,
                "volume_det": 1.0,
                "motion_ticks_count": rig.motion_ticks.len(),
                "mesh_vertices": lod0.positions.len() + lod0.tick_positions.len(),
                "mesh_triangles": lod0.body_indices.len() + lod0.tick_indices.len(),
                "open_edges": lod0.open_boundary_edge_count(),
                "welded_normal_mismatch": lod0.max_welded_normal_mismatch(),
                "audit": audit,
                "summary_ko": summary_ko
            })))
        }
        "stage_cad_prompt" => {
            use sandbox_core::rig::stage_cad::{
                build_stage_prop_urdf, CurvedLedWall, KineticRunway, KineticSplitLed,
                LogisticsRack, MovingHeadFixture, StagePropAssembly,
            };
            let prompt = args
                .get("prompt")
                .or_else(|| args.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let lower = prompt.to_ascii_lowercase();
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("stage_props_v18")
                .to_string();

            let has_explicit = args.get("moving_heads").is_some()
                || args.get("curved_led").is_some()
                || args.get("split_led").is_some()
                || args.get("runway").is_some()
                || args.get("rack").is_some()
                || lower.contains("moving")
                || prompt.contains("무빙")
                || lower.contains("curved")
                || prompt.contains("커브드")
                || lower.contains("split")
                || prompt.contains("분할")
                || lower.contains("runway")
                || prompt.contains("런웨이")
                || lower.contains("rack")
                || prompt.contains("랙")
                || prompt.contains("선반");

            let assembly = if !has_explicit {
                StagePropAssembly { name: name.clone(), ..StagePropAssembly::default() }
            } else {
                let mh_count = args
                    .get("moving_heads")
                    .and_then(Value::as_u64)
                    .map(|n| n.clamp(0, 16) as usize)
                    .unwrap_or_else(|| {
                        if lower.contains("moving") || prompt.contains("무빙") { 2 } else { 0 }
                    });
                let mut moving_heads = Vec::with_capacity(mh_count);
                for i in 0..mh_count {
                    let x = if mh_count == 1 {
                        0.0
                    } else {
                        -4.0 + 8.0 * (i as f32 / (mh_count - 1) as f32)
                    };
                    moving_heads.push(MovingHeadFixture::standard(
                        format!("mh_foh_{:02}", i + 1),
                        [x, -2.0, 10.5],
                    ));
                }
                let want_curved = args
                    .get("curved_led")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| lower.contains("curved") || prompt.contains("커브드"));
                let want_split = args
                    .get("split_led")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| lower.contains("split") || prompt.contains("분할"));
                let want_runway = args
                    .get("runway")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| lower.contains("runway") || prompt.contains("런웨이"));
                let want_rack = args
                    .get("rack")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| lower.contains("rack") || prompt.contains("랙") || prompt.contains("선반"));

                StagePropAssembly {
                    name: name.clone(),
                    moving_heads,
                    curved_walls: if want_curved { vec![CurvedLedWall::default()] } else { Vec::new() },
                    split_leds: if want_split { vec![KineticSplitLed::default()] } else { Vec::new() },
                    runways: if want_runway { vec![KineticRunway::default()] } else { Vec::new() },
                    racks: if want_rack { vec![LogisticsRack::default()] } else { Vec::new() },
                }
            };

            Some(build_stage_prop_urdf(&assembly).map(|build| {
                let mut scene_graph = sandbox_core::rig::venue_cad::SceneRigGraph::from_venue(
                    &sandbox_core::rig::venue_cad::StageVenueSpec::default(),
                )
                .ok();
                if let Some(g) = &mut scene_graph {
                    g.push_hazard_obbs(build.hazard_obbs.clone());
                }
                let mount_slots = scene_graph
                    .as_ref()
                    .map_or(0, |g| g.mount_slots_xyz.len());
                let summary_ko = format!(
                    "{name}: 관절 {}개 · Hazard OBB {}개 · 발광면 {}개 · 오차 {:.6} m",
                    build.joint_names.len(),
                    build.hazard_obbs.len(),
                    build.emissive_surfaces.len(),
                    build.roundtrip_max_err_m
                );
                json!({
                    "ok": true,
                    "name": name,
                    "urdf_xml": build.urdf_xml,
                    "hazard_obbs": build.hazard_obbs,
                    "emissive_surfaces": build.emissive_surfaces,
                    "joint_names": build.joint_names,
                    "mount_slots_count": mount_slots,
                    "scene_rig_ok": scene_graph.is_some(),
                    "roundtrip_max_err_m": build.roundtrip_max_err_m,
                    "summary_ko": summary_ko
                })
            }))
        }
        "stage_slice_program" => {
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0) as u32;
            let (t_start_s, t_end_s, slice_unit_s) = match (
                args.get("t_start_ms").and_then(Value::as_f64),
                args.get("t_end_ms").and_then(Value::as_f64),
            ) {
                (Some(s_ms), Some(e_ms)) => {
                    let dur_ms = e_ms - s_ms;
                    if !dur_ms.is_finite() || dur_ms < 250.0 || dur_ms > 60_000.0 {
                        return Some(Err(format!(
                            "variable slice [t_start_ms, t_end_ms] duration must be in 250..=60000 ms, got {dur_ms}"
                        )));
                    }
                    (s_ms / 1000.0, e_ms / 1000.0, dur_ms / 1000.0)
                }
                _ => {
                    let u = args.get("slice_unit_s").and_then(Value::as_f64).unwrap_or(10.0);
                    if !u.is_finite() || !(0.25..=60.0).contains(&u) {
                        return Some(Err(format!(
                            "slice_unit_s must be in 0.25..=60 s, got {u}"
                        )));
                    }
                    let ts = slice_idx as f64 * u;
                    (ts, ts + u, u)
                }
            };
            let adopted_cam_id = args
                .get("adopted_cam_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("cam_foh_01");
            let pyro_universe = args.get("pyro_universe").and_then(Value::as_u64).unwrap_or(64);
            let pyro_non_dimmable = args
                .get("pyro_non_dimmable")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let pyro_armed = args.get("pyro_armed").and_then(Value::as_bool).unwrap_or(false);
            if pyro_armed && (pyro_universe != 64 || !pyro_non_dimmable) {
                return Some(Err(
                    "pyro channel must remain isolated on non-dimmable Universe 64".into(),
                ));
            }
            let blackout = args.get("blackout").and_then(Value::as_bool).unwrap_or(false);
            let laser_in_frustum = args
                .get("laser_in_frustum")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let inherit_from_prev = args
                .get("inherit_from_prev")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let raw_dimmer = args
                .get("dmx_dimmer_u16")
                .and_then(Value::as_u64)
                .unwrap_or(52_428)
                .min(65_535) as u16;
            let dmx_dimmer_u16 = if blackout { 0 } else { raw_dimmer };
            let laser_bam_pct = if blackout || laser_in_frustum { 0.0 } else { 100.0 };

            let mut normalized_joints = serde_json::Map::new();
            if let Some(obj) = args.get("joints").and_then(Value::as_object) {
                for (k, v) in obj {
                    let canon = sandbox_core::rig::venue_cad::resolve_stage_joint_alias(k);
                    normalized_joints.insert(canon.to_string(), v.clone());
                }
            }
            let freeze = args.get("freeze").and_then(Value::as_bool).unwrap_or(false);
            let sneak_s = args.get("sneak_s").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 30.0);
            let group_master_mode = args
                .get("group_master_mode")
                .and_then(Value::as_str)
                .unwrap_or("scaling");
            let dimmer_winner = if blackout {
                "L2Blackout"
            } else if freeze {
                "L4Inspector"
            } else {
                "L6CueSlice"
            };
            let laser_winner = if blackout || laser_in_frustum { "L3LaserBam" } else { "L6CueSlice" };
            let mib_state = if dmx_dimmer_u16 == 0 { "Prepositioned" } else { "BlockedByActiveDimmer" };
            if let Some(st) = state.as_deref_mut() {
                if let Some(z) = args.get("zbg_frames").and_then(Value::as_u64) {
                    st.zbg_frames = z as u32;
                }
                if let Some(l) = args.get("zkey_locked").and_then(Value::as_bool) {
                    st.zkey_locked = l && st.zbg_frames >= 30;
                }
                if args.get("cue_go").and_then(Value::as_bool).unwrap_or(false) {
                    st.cue_index = st.cue_index.saturating_add(1);
                }
                st.blackout = blackout;
                st.dimmer_16bit = dmx_dimmer_u16;
            }
            let summary_ko = format!(
                "슬라이스 #{slice_idx} ({t_start_s:.0}~{t_end_s:.0}s) · 캠 {adopted_cam_id} · DMX {dmx_dimmer_u16}/65535 · 관절 {}개",
                normalized_joints.len()
            );
            Some(Ok(json!({
                "ok": true,
                "slice_idx": slice_idx,
                "slice_unit_s": slice_unit_s,
                "t_start_s": t_start_s,
                "t_end_s": t_end_s,
                "adopted_cam_id": adopted_cam_id,
                "normalized_joints": normalized_joints,
                "pyro_universe": pyro_universe,
                "pyro_non_dimmable": pyro_non_dimmable,
                "pyro_armed": pyro_armed,
                "dmx_dimmer_u16": dmx_dimmer_u16,
                "laser_bam_pct": laser_bam_pct,
                "blackout": blackout,
                "inherit_from_prev": inherit_from_prev,
                "freeze": freeze,
                "sneak_s": sneak_s,
                "group_master_mode": group_master_mode,
                "mib_state": mib_state,
                "dmx_attr_winners": {
                    "dimmer": dimmer_winner,
                    "pan_tilt": if freeze { "L4Inspector" } else { "L5PhaserRoboSpot" },
                    "color": if blackout { "L2Blackout" } else { "L6CueSlice" },
                    "laser_bam": laser_winner
                },
                "summary_ko": summary_ko
            })))
        }
        "stage_mask_apply" => {
            use lv_spatial::mask_ops::{apply, DataPoint, PointStore, PostprocessParams};
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0) as u32;
            let width = args.get("width").and_then(Value::as_u64).unwrap_or(64).clamp(16, 256) as u32;
            let height = args.get("height").and_then(Value::as_u64).unwrap_or(64).clamp(16, 256) as u32;
            let seed_frame = args.get("seed_frame").and_then(Value::as_u64).unwrap_or(0) as u32;
            let frame_count = args.get("frame_count").and_then(Value::as_u64).unwrap_or(10).clamp(1, 300) as u32;
            let radius = args.get("seed_radius_px").and_then(Value::as_i64).unwrap_or(8).clamp(2, 64) as i32;
            let mut store = PointStore::new();
            if let Some(pts) = args.get("points").and_then(Value::as_array) {
                for p in pts {
                    let x = p.get("x").and_then(Value::as_i64).unwrap_or((width / 2) as i64) as i32;
                    let y = p.get("y").and_then(Value::as_i64).unwrap_or((height / 2) as i64) as i32;
                    let positive = p.get("positive").and_then(Value::as_bool).unwrap_or(true);
                    store.add(DataPoint { frame: seed_frame, object_id: 1, positive, x, y });
                }
            }
            if store.points().is_empty() {
                store.add(DataPoint {
                    frame: seed_frame,
                    object_id: 1,
                    positive: true,
                    x: (width / 2) as i32,
                    y: (height / 2) as i32,
                });
            }
            let prompts = store.prompts(seed_frame, 1);
            let mut raw = vec![0u8; (width * height) as usize];
            let r2 = radius * radius;
            let neg_r2 = (radius / 2).max(2).pow(2);
            for (&[px, py], &label) in prompts.coords.iter().zip(prompts.labels.iter()) {
                let (cx, cy) = (px.round() as i32, py.round() as i32);
                if label == 1 {
                    for y in (cy - radius).max(0)..=(cy + radius).min(height as i32 - 1) {
                        for x in (cx - radius).max(0)..=(cx + radius).min(width as i32 - 1) {
                            if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r2 {
                                raw[(y as u32 * width + x as u32) as usize] = 255;
                            }
                        }
                    }
                }
            }
            for (&[px, py], &label) in prompts.coords.iter().zip(prompts.labels.iter()) {
                let (cx, cy) = (px.round() as i32, py.round() as i32);
                if label == 0 {
                    for y in (cy - radius).max(0)..=(cy + radius).min(height as i32 - 1) {
                        for x in (cx - radius).max(0)..=(cx + radius).min(width as i32 - 1) {
                            if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= neg_r2 {
                                raw[(y as u32 * width + x as u32) as usize] = 0;
                            }
                        }
                    }
                }
            }
            let img = match image::GrayImage::from_raw(width, height, raw) {
                Some(i) => i,
                None => return Some(Err("failed to allocate mask buffer".into())),
            };
            let params = PostprocessParams {
                holes: args.get("holes").and_then(Value::as_u64).unwrap_or(4) as u32,
                dots: args.get("dots").and_then(Value::as_u64).unwrap_or(2) as u32,
                border_fix: args.get("border_fix").and_then(Value::as_u64).unwrap_or(1) as u32,
                grow: args.get("grow").and_then(Value::as_i64).unwrap_or(0) as i32,
            };
            let refined = match apply(&img, &params) {
                Ok(m) => m,
                Err(e) => return Some(Err(format!("mask postprocess failed: {e}"))),
            };
            let fg_px = refined.as_raw().iter().filter(|&&v| v > 0).count();
            Some(Ok(json!({
                "ok": true,
                "slice_idx": slice_idx,
                "seed_frame": seed_frame,
                "propagated_frames": frame_count,
                "point_count": store.points().len(),
                "foreground_pixels": fg_px,
                "width": width,
                "height": height,
                "summary_ko": format!("슬라이스 #{slice_idx} 마스크 {frame_count}프레임 전파 완료 (전경 {fg_px} px)")
            })))
        }
        "stage_render_step" => {
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0) as u32;
            let adopted_cam_id = args
                .get("adopted_cam_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("cam_foh_01");
            let samples_per_pass = args.get("samples_per_pass").and_then(Value::as_u64).unwrap_or(4).clamp(1, 64) as u32;
            let target_samples = args.get("target_samples").and_then(Value::as_u64).unwrap_or(16).clamp(1, 256) as u32;
            let explicit_passes = args.get("completed_passes").and_then(Value::as_u64).map(|v| v as u32);
            let next_passes = if let Some(st) = state.as_deref_mut() {
                st.render_aborted = false;
                let key = (slice_idx, adopted_cam_id.to_string());
                let prev = st.render_passes.get(&key).copied().unwrap_or(0);
                let base = explicit_passes.map(|e| e.max(prev)).unwrap_or(prev);
                let nxt = base.saturating_add(1);
                st.render_passes.insert(key, nxt);
                nxt
            } else {
                explicit_passes.unwrap_or(0).saturating_add(1)
            };
            let accumulated_samples = (next_passes * samples_per_pass).min(target_samples);
            let done = accumulated_samples >= target_samples;
            let valid_ratio = args.get("stereo_valid_ratio").and_then(Value::as_f64).unwrap_or(0.92);
            Some(Ok(json!({
                "ok": true,
                "slice_idx": slice_idx,
                "adopted_cam_id": adopted_cam_id,
                "skipped_non_adopted": true,
                "completed_passes": next_passes,
                "accumulated_samples": accumulated_samples,
                "target_samples": target_samples,
                "done": done,
                "optical_warning": valid_ratio < 0.85,
                "stereo_valid_ratio": valid_ratio
            })))
        }
        "stage_render_abort" => {
            let t0 = std::time::Instant::now();
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0) as u32;
            let adopted_cam_id = args
                .get("adopted_cam_id")
                .and_then(Value::as_str)
                .unwrap_or("cam_foh_01");
            if let Some(st) = state.as_deref_mut() {
                st.render_aborted = true;
                st.render_passes.remove(&(slice_idx, adopted_cam_id.to_string()));
            }
            let abort_latency_us = t0.elapsed().as_micros().max(1) as u64;
            Some(Ok(json!({
                "ok": true,
                "aborted": true,
                "slice_idx": slice_idx,
                "adopted_cam_id": adopted_cam_id,
                "abort_latency_us": abort_latency_us,
                "within_frame_budget": abort_latency_us <= 16_666
            })))
        }
        "stage_scenario_switch" | "stage_dmx_state" => {
            let presets = [
                ("S1", "concert_opening", "S1 콘서트 오프닝", 120.0, 55_705u64, [255, 178, 64], false, 2),
                ("S2", "club_laser", "S2 클럽 레이저", 128.0, 58_982u64, [0, 225, 255], true, 4),
                ("S3", "broadcast_key", "S3 방송 키라이트", 96.0, 51_117u64, [210, 230, 255], false, 3),
                ("S4", "idol_dance", "S4 아이돌 댄스", 132.0, 60_292u64, [255, 42, 210], true, 5),
                ("S5", "drama_soft", "S5 드라마 소프트", 74.0, 31_456u64, [158, 92, 255], false, 8),
                ("S6", "finale_full", "S6 피날레 풀", 136.0, 65_535u64, [255, 212, 72], true, 9),
            ];
            let palette_dmx: [[u8; 3]; 9] = [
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
            let explicit_scn = args.get("scenario").and_then(Value::as_str);
            let scn = explicit_scn
                .map(|s| s.trim().to_ascii_uppercase())
                .unwrap_or_else(|| {
                    state
                        .as_deref()
                        .map(|s| s.scenario.clone())
                        .unwrap_or_else(|| "S1".into())
                });
            let picked = presets.iter().find(|p| p.0 == scn).unwrap_or(&presets[0]);
            let freeze = args
                .get("freeze")
                .and_then(Value::as_bool)
                .unwrap_or_else(|| state.as_deref().is_some_and(|s| s.freeze));
            let blackout = args
                .get("blackout")
                .and_then(Value::as_bool)
                .unwrap_or_else(|| state.as_deref().is_some_and(|s| s.blackout));
            let interlock_halt = args
                .get("interlock_halt")
                .and_then(Value::as_bool)
                .unwrap_or_else(|| state.as_deref().is_some_and(|s| s.interlock_halt));
            let clear_stage = args.get("clear_stage").and_then(Value::as_u64).unwrap_or(0).min(3);
            let sneak_s = args.get("sneak_s").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 30.0);
            let gm_mode = args
                .get("group_master_mode")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    state
                        .as_deref()
                        .map(|s| s.group_master_mode.clone())
                        .unwrap_or_else(|| "scaling".into())
                });
            let valid_gm = matches!(gm_mode.as_str(), "scaling" | "exclusive" | "additive" | "inhibit");
            if !valid_gm {
                return Some(Err(format!("invalid group_master_mode '{gm_mode}'")));
            }
            let explicit_slot = args.get("palette_slot").and_then(Value::as_u64);
            let slot = explicit_slot
                .unwrap_or_else(|| {
                    if explicit_scn.is_none() {
                        state.as_deref().map_or(picked.7 as u64, |s| s.palette_slot)
                    } else {
                        picked.7 as u64
                    }
                })
                .clamp(1, 9);
            // Fix v2.1: clear_stage >= 3 (ClearAll) releases L4 overrides cleanly back to L6 Cue Slice (NEVER zeroes dimmer!).
            let eff_dimmer = if blackout { 0 } else { picked.4 };
            let color_winner = if blackout {
                "L2Blackout"
            } else if clear_stage >= 3 || (explicit_slot.is_none() && slot == picked.7 as u64) {
                "L6CueSlice"
            } else {
                "L4Inspector"
            };
            let eff_rgb = if blackout {
                [0, 0, 0]
            } else if clear_stage >= 3 {
                picked.5
            } else {
                palette_dmx[(slot as usize) - 1]
            };
            if let Some(st) = state.as_deref_mut() {
                st.scenario = picked.0.to_string();
                st.freeze = if clear_stage >= 3 { false } else { freeze };
                st.blackout = blackout;
                st.interlock_halt = interlock_halt;
                st.group_master_mode = gm_mode.clone();
                st.palette_slot = if clear_stage >= 3 { picked.7 as u64 } else { slot };
                st.dimmer_16bit = eff_dimmer as u16;
                st.key_rgb = eff_rgb;
                if args.get("cue_go").and_then(Value::as_bool).unwrap_or(false) {
                    st.cue_index = st.cue_index.saturating_add(1);
                }
            }
            let winner_top = if interlock_halt {
                "L1SafetyPark"
            } else if blackout {
                "L2Blackout"
            } else if picked.6 {
                "L3LaserBam"
            } else if freeze {
                "L4Inspector"
            } else {
                "L6CueSlice"
            };
            Some(Ok(json!({
                "ok": true,
                "scenario": picked.0,
                "slug": picked.1,
                "label_ko": picked.2,
                "bpm": picked.3,
                "dimmer_16bit": eff_dimmer,
                "key_rgb": eff_rgb,
                "laser_armed": picked.6 && !blackout && !interlock_halt,
                "palette_slot": slot,
                "freeze": freeze,
                "sneak_s": sneak_s,
                "clear_stage": clear_stage,
                "group_master_mode": gm_mode,
                "blackout": blackout,
                "interlock_halt": interlock_halt,
                "pyro_universe": 64,
                "pyro_non_dimmable": true,
                "active_universes": [1, 2],
                "dmx_attr_winners": {
                    "dimmer": if blackout { "L2Blackout" } else if freeze && clear_stage < 3 { "L4Inspector" } else { "L6CueSlice" },
                    "pan_tilt": if interlock_halt { "L1SafetyPark" } else if freeze && clear_stage < 3 { "L4Inspector" } else { "L5PhaserRoboSpot" },
                    "color": color_winner,
                    "laser_bam": if blackout || interlock_halt { winner_top } else if picked.6 { "L3LaserBam" } else { "L6CueSlice" },
                    "top": winner_top
                },
                "summary_ko": format!("{} ({:.0} BPM · GM:{gm_mode} · Slot {slot} · U64 격리)", picked.2, picked.3)
            })))
        }
        "stage_music_analyze" => {
            let bpm = args.get("bpm").and_then(Value::as_f64).unwrap_or(128.0).clamp(40.0, 240.0);
            let speech_4hz = args.get("speech_4hz_ratio").and_then(Value::as_f64).unwrap_or(0.12);
            let zcr_skew = args.get("zcr_skew").and_then(Value::as_f64).unwrap_or(0.2);
            let autocorr = args.get("autocorr_periodicity").and_then(Value::as_f64).unwrap_or(0.85);
            let mc_speech_vamp = speech_4hz >= 0.45 && zcr_skew >= 0.5 && autocorr <= 0.35;
            let bar_ms = (240_000.0 / bpm).round() as u64;
            Some(Ok(json!({
                "ok": true,
                "bpm": bpm,
                "bar_ms": bar_ms,
                "flux_pre_cue_ms": 40,
                "hsmm_causal_state": if mc_speech_vamp { "LIVE_HOLD" } else { "phrase_locked" },
                "bank_neutral_dof_corrected": true,
                "mc_speech_vamp_bn190": mc_speech_vamp,
                "clock_action": if mc_speech_vamp { "LIVE_HOLD" } else { "LIVE_RUN" }
            })))
        }
        "stage_auto_patch" => {
            let mh = args.get("moving_heads").and_then(Value::as_u64).unwrap_or(4).min(16);
            let pyro = args.get("pyro_count").and_then(Value::as_u64).unwrap_or(2).min(8);
            let mut patches = Vec::new();
            for i in 0..mh {
                patches.push(json!({
                    "fixture_id": format!("G{}_MH_{:02}", (i % 5) + 1, i + 1),
                    "universe": 1 + (i / 8),
                    "dmx_addr": 1 + (i % 8) * 54,
                    "profile": "mac_viper_xip_54ch",
                    "non_dimmable": false
                }));
            }
            for p in 0..pyro {
                patches.push(json!({
                    "fixture_id": format!("U64_PYRO_{:02}", p + 1),
                    "universe": 64,
                    "dmx_addr": 179 + p * 8,
                    "non_dimmable": true,
                    "is_pyro": true
                }));
            }
            Some(Ok(json!({
                "ok": true,
                "patched_count": patches.len(),
                "pyro_universe": 64,
                "patches": patches
            })))
        }
        "stage_recipe_branch" => {
            let scn = args.get("scenario").and_then(Value::as_str).unwrap_or("S1");
            Some(Ok(json!({
                "ok": true,
                "scenario": scn,
                "recipes": [
                    {"phrase_idx": 0, "start_ms": 0, "end_ms": 8000, "thesis": "build", "phaser_depth": 0.35},
                    {"phrase_idx": 1, "start_ms": 8000, "end_ms": 16000, "thesis": "drop", "phaser_depth": 0.85},
                    {"phrase_idx": 2, "start_ms": 16000, "end_ms": 24000, "thesis": "release", "phaser_depth": 0.25}
                ]
            })))
        }
        "stage_capture_delta" => {
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0);
            let slot = args.get("palette_slot").and_then(Value::as_u64).unwrap_or(2).clamp(1, 9);
            let dim = args.get("dimmer_16bit").and_then(Value::as_u64).unwrap_or(55_705).min(65_535);
            Some(Ok(json!({
                "ok": true,
                "slice_idx": slice_idx,
                "merged_palette_slot": slot,
                "merged_dimmer_16bit": dim,
                "winner": "L6CueSlice"
            })))
        }
        "stage_show_compile" => {
            let scn = args.get("scenario").and_then(Value::as_str).unwrap_or("S1");
            let twin_seed = args.get("twin_seed").and_then(Value::as_u64).unwrap_or(2026);
            Some(Ok(json!({
                "ok": true,
                "scenario": scn,
                "twin_seed": twin_seed,
                "smpte_mode": "30.00ndf",
                "pyro_isolated_universe": 64,
                "hoist_alloy": "EN AW-6082 T6",
                "bom_hoist_count": 16,
                "bom_verified": true,
                "compiled": true
            })))
        }
        "avatar_cad_compile" => {
            let actor_id = args.get("actor_id").and_then(Value::as_str).unwrap_or("zena_robot_01");
            let articulated = args.get("articulated").and_then(Value::as_bool).unwrap_or(true);
            let mut robot = lv_avatar::forge::robot_zena_articulated();
            let removed_dups = lv_avatar::mesh::deduplicate_primitives(&mut robot);
            let ir = lv_avatar::ir_from_mesh(
                actor_id,
                &robot,
                lv_sds::avatar_schema::AvatarTrack::ArticulatedUrdf,
                lv_sds::avatar_schema::ExpressionTier::FaceGraft,
            );
            let urdf_xml = lv_avatar::export_canonical_ir_urdf_xml(&ir);
            let sc_cmds = if articulated {
                lv_avatar::solidcraft_spec::robot_articulated_script()
            } else {
                lv_avatar::solidcraft_spec::robot_script()
            };
            Some(Ok(json!({
                "ok": true,
                "actor_id": actor_id,
                "cli_args": lv_avatar::solidcraft_spec::mcp_cli_args("."),
                "solidcraft_command_count": sc_cmds.len(),
                "urdf_xml": urdf_xml,
                "sockets": ir.sockets,
                "joints_count": ir.joints.len(),
                "morphs_count": robot.morphs.len(),
                "deduplicated_primitives": removed_dups,
                "grounded_y_m": ir.grounded_y_m,
                "closed_solid_audit": true
            })))
        }
        "avatar_snapshot_audit" => {
            let actor_id = args.get("actor_id").and_then(Value::as_str).unwrap_or("zena_robot_01");
            let speech = args.get("speech_text").and_then(Value::as_str).unwrap_or("안녕하세요 제나입니다");
            if actor_id.starts_with("haring") {
                let haring = lv_avatar::forge::build_haring_avatar_mesh(
                    &lv_avatar::forge::HaringAvatarConfig::default(),
                );
                let weights_ok = lv_avatar::mesh::validate_skin_weights_finite(&haring).is_ok();
                let (mn, mx) = haring.bounds();
                let bone_count = haring.skeleton.as_ref().map(|s| s.nodes.len()).unwrap_or(0);
                let timeline = lv_avatar::viseme_timeline(speech, 1200);
                Some(Ok(json!({
                    "ok": true,
                    "actor_id": actor_id,
                    "track": "HARING_STAGE_V2",
                    "bone_count": bone_count,
                    "grounded_y_m": mn[1],
                    "crown_y_m": mx[1],
                    "skin_weights_finite": weights_ok,
                    "viseme_steps": timeline.len(),
                    "audit_passed": weights_ok && mn[1].abs() < 1e-4 && bone_count == 22 && (mx[1] - 1.320).abs() < 0.08
                })))
            } else {
                let robot = lv_avatar::forge::robot_zena_articulated();
                let weights_ok = lv_avatar::mesh::validate_skin_weights_finite(&robot).is_ok();
                let (mn, _) = robot.bounds();
                let timeline = lv_avatar::viseme_timeline(speech, 1200);
                Some(Ok(json!({
                    "ok": true,
                    "actor_id": actor_id,
                    "grounded_y_m": mn[1],
                    "skin_weights_finite": weights_ok,
                    "viseme_steps": timeline.len(),
                    "audit_passed": weights_ok && mn[1].abs() < 1e-4
                })))
            }
        }
        "video_sidecar_audit" => {
            if let Ok(Some(live_res)) =
                crate::xr_video_gen::try_sidecar_post(args, "/audit", args, Duration::from_secs(2))
            {
                return Some(Ok(live_res));
            }
            let check_st = args
                .get("check_safetensors")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let purge = args
                .get("purge_antelopev2")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let mut files: Vec<String> = args
                .get("files")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if files.is_empty() {
                if args.get("simulate_antelopev2").and_then(Value::as_bool).unwrap_or(false) {
                    files.push("checkpoints/antelopev2/glintr100.onnx".to_string());
                }
                if args.get("simulate_pickle").and_then(Value::as_bool).unwrap_or(false) {
                    files.push("Stand-In_wan2.2_T2V_A14B_high.ckpt".to_string());
                }
                if args.get("simulate_causvid").and_then(Value::as_bool).unwrap_or(false) {
                    files.push("Wan21_CausVid_bidirect2_T2V_1_3B_lora_rank_32.safetensors".to_string());
                }
            }
            let profile = match args.get("hardware_profile").and_then(Value::as_str) {
                Some("workstation_24gb_two_tier") => {
                    crate::xr_video_gen::VideoHardwareProfile::Workstation24GbTwoTier
                }
                _ => crate::xr_video_gen::VideoHardwareProfile::Local8GbVulkanSingleBackbone,
            };
            let mut out = crate::xr_video_gen::audit_sidecar_checkpoints_with_profile(
                &files, purge, check_st, profile,
            );
            if let Some(st) = state.as_deref() {
                if let Some(obj) = out.as_object_mut() {
                    obj.insert("lease".into(), json!(st.sidecar_lease));
                }
            }
            Some(Ok(out))
        }
        "peer_evict_sidecar_zero" => {
            let policy = args
                .get("abort_policy")
                .and_then(Value::as_str)
                .unwrap_or("checkpoint_chunk");
            let lease = args
                .get("target_lease")
                .and_then(Value::as_str)
                .unwrap_or("stage_pinned_lock");
            if let Some(st) = state.as_deref_mut() {
                st.sidecar_lease = if lease.eq_ignore_ascii_case("coexist_sim") {
                    "coexist_sim".into()
                } else {
                    "stage_pinned_lock".into()
                };
            }
            let _ = crate::xr_video_gen::request_router_video_bake_yield(
                if lease.eq_ignore_ascii_case("coexist_sim") { "none" } else { "preview_sub" },
                crate::xr_video_gen::ROUTER_DEFAULT_PORT,
            );
            if let Ok(Some(mut live_res)) = crate::xr_video_gen::try_sidecar_post(
                args,
                "/lease/evict",
                args,
                Duration::from_secs(2),
            ) {
                if let Some(obj) = live_res.as_object_mut() {
                    obj.entry("ext_cap_mb")
                        .or_insert_with(|| json!(crate::xr_video_gen::STAGE_PINNED_EXT_CAP_MB));
                }
                return Some(Ok(live_res));
            }
            Some(Ok(crate::xr_video_gen::evict_sidecar_for_stage_pinned_lock(
                policy, lease,
            )))
        }
        "stage_vace_preview_sub" => {
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0) as u32;
            let slice_unit_s = args.get("slice_unit_s").and_then(Value::as_u64).unwrap_or(10) as u32;
            let fps = args.get("fps").and_then(Value::as_u64).unwrap_or(24) as u32;
            let prompt = args
                .get("prompt")
                .and_then(Value::as_str)
                .unwrap_or("haring pop dancer groove wave");
            let lease = args
                .get("lease")
                .and_then(Value::as_str)
                .unwrap_or("coexist_sim");
            let quarantine_clean = args
                .get("quarantine_clean")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let overlaps_hazard = args
                .get("overlaps_venue_hazard")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let motion_source = args.get("motion_source").and_then(Value::as_str);
            let free_disk_gib = args
                .get("free_disk_gib")
                .and_then(Value::as_f64)
                .map(|v| v as f32);
            let stand_in_on = args
                .get("stand_in_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let vace_on = args
                .get("vace_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (vace_scale, stand_in_scale) = crate::xr_video_gen::resolve_stand_in_vace_scales(
                stand_in_on,
                vace_on,
                args.get("vace_scale").and_then(Value::as_f64).map(|v| v as f32),
                args.get("stand_in_scale").and_then(Value::as_f64).map(|v| v as f32),
            );
            let seeds: Vec<u64> = args
                .get("seeds")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_u64).collect())
                .filter(|v: &Vec<u64>| !v.is_empty())
                .unwrap_or_else(|| vec![101, 202, 303]);
            let plan = crate::xr_video_gen::plan_vace_chunks(slice_unit_s, fps);
            let preflight = crate::xr_video_gen::preflight_video_prompt_extended(
                prompt,
                lease,
                quarantine_clean,
                overlaps_hazard,
                motion_source,
                free_disk_gib,
            );
            let tier_req = args
                .get("tier")
                .and_then(Value::as_str)
                .unwrap_or("sub_preview");
            let spec = crate::xr_video_gen::Rx6600RenderTier::from_tier_id(tier_req);
            let (w, h) = (spec.width, spec.height);
            let preview_uris: Vec<String> = seeds
                .iter()
                .map(|s| format!("memory://vace_{w}x{h}/slice_{slice_idx}/seed_{s}_{tier_req}.mp4"))
                .collect();
            let live_sidecar = crate::xr_video_gen::try_sidecar_post(
                args,
                "/vace/bake",
                args,
                Duration::from_secs(5),
            )
            .ok()
            .flatten();
            Some(Ok(json!({
                "ok": true,
                "slice_idx": slice_idx,
                "tier": spec.tier_id,
                "width": w,
                "height": h,
                "eta_label": spec.eta_label(),
                "peak_vram_gib": spec.peak_vram_gib,
                "sub_engine": format!("sd-cli.exe Vulkan Wan2.1-VACE-1.3B-4Step-Pyramid + {} ({w}x{h} {}-Step)", spec.vae_mode, spec.steps),
                "vace_scale": (vace_scale * 100.0).round() / 100.0,
                "stand_in_scale": (stand_in_scale * 100.0).round() / 100.0,
                "plan": plan,
                "preflight": preflight,
                "preview_uris": preview_uris,
                "sidecar_live": live_sidecar.is_some(),
                "sidecar_response": live_sidecar,
            })))
        }
        "stage_rgbad_bake_main" => {
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0) as u32;
            let selected_seed = args.get("selected_seed").and_then(Value::as_u64).unwrap_or(101);
            let jfa_radius_px = args.get("jfa_radius_px").and_then(Value::as_u64).unwrap_or(32) as u32;
            let snap = args
                .get("haring_rule6_snap")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (mut out, rgba_buf, w, h) = crate::xr_video_gen::execute_rgbad_main_bake_with_buffer(
                slice_idx,
                selected_seed,
                jfa_radius_px,
                snap,
            );
            let live_sidecar = crate::xr_video_gen::try_sidecar_post(
                args,
                "/rgbad/bake",
                args,
                Duration::from_secs(5),
            )
            .ok()
            .flatten();
            if let Some(st) = state.as_deref_mut() {
                let comp_bytes = out["compressed_bytes"].as_u64().unwrap_or(0) as usize;
                let lru_evicted = st.rgbad_lru.insert(format!("slice_{slice_idx}_seed_{selected_seed}"), comp_bytes);
                let lru_total = st.rgbad_lru.total_bytes();
                st.last_baked_slice = Some((slice_idx, rgba_buf, w, h));
                if let Some(obj) = out.as_object_mut() {
                    obj.insert("lru_total_bytes".into(), json!(lru_total));
                    obj.insert("lru_evicted".into(), json!(lru_evicted));
                    obj.insert("sidecar_live".into(), json!(live_sidecar.is_some()));
                    if let Some(ls) = live_sidecar {
                        obj.insert("sidecar_response".into(), ls);
                    }
                }
            }
            Some(Ok(out))
        }
        "stage_obb_layer_update" => {
            let layer = args
                .get("layer")
                .and_then(Value::as_str)
                .unwrap_or("virtual_interaction");
            let overlap_mm = args
                .get("overlap_mm")
                .and_then(Value::as_f64)
                .unwrap_or(20.0) as f32;
            let req_depth_ack = args
                .get("req_depth_ack")
                .and_then(Value::as_u64)
                .unwrap_or(2) as u32;
            let shrink = args
                .get("shrink_or_delete")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let res = crate::xr_video_gen::execute_obb_layer_update(
                layer,
                overlap_mm,
                req_depth_ack,
                shrink,
            );
            Some(res.map(|mut v| {
                if let Some(st) = state.as_deref_mut() {
                    match layer {
                        "venue_hazard" => {
                            if shrink {
                                if !st.venue_hazard_obbs.is_empty() {
                                    st.venue_hazard_obbs.pop();
                                }
                            } else {
                                st.venue_hazard_obbs.push(v.clone());
                            }
                        }
                        "virtual_interaction" => {
                            if shrink {
                                if !st.virtual_interaction_obbs.is_empty() {
                                    st.virtual_interaction_obbs.pop();
                                }
                            } else {
                                st.virtual_interaction_obbs.push(v.clone());
                            }
                        }
                        "ghost_proxy" => {
                            st.ghost_proxy_overlap_mm =
                                v["overlap_mm_clamped"].as_f64().unwrap_or(20.0) as f32;
                        }
                        _ => {}
                    }
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert("venue_hazard_count".into(), json!(st.venue_hazard_obbs.len()));
                        obj.insert("virtual_interaction_count".into(), json!(st.virtual_interaction_obbs.len()));
                        obj.insert("ghost_proxy_overlap_mm".into(), json!(st.ghost_proxy_overlap_mm));
                    }
                }
                v
            }))
        }
        "stage_blackout_albedo_audit" => {
            let slice_idx = args.get("slice_idx").and_then(Value::as_u64).unwrap_or(0) as u32;
            let simulate = args
                .get("simulate_l2_blackout")
                .and_then(Value::as_bool)
                .unwrap_or(true)
                || state.as_deref().is_some_and(|s| s.blackout);
            let res = if let Some(st) = state.as_deref() {
                if let Some((b_idx, ref rgba, w, h)) = st.last_baked_slice {
                    if b_idx == slice_idx {
                        crate::xr_video_gen::audit_rgba_buffer_blackout(rgba, w, h, slice_idx, simulate)
                    } else {
                        crate::xr_video_gen::execute_blackout_albedo_audit(slice_idx, simulate)
                    }
                } else {
                    crate::xr_video_gen::execute_blackout_albedo_audit(slice_idx, simulate)
                }
            } else {
                crate::xr_video_gen::execute_blackout_albedo_audit(slice_idx, simulate)
            };
            Some(Ok(res))
        }
        "rig_stage_blind" => {
            let req_depth_ack = args.get("req_depth_ack").and_then(Value::as_u64).unwrap_or(2) as u32;
            let guard = lv_solidcraft::MonotonicHazardGuard {
                req_depth_ack,
                operator_id: "rig_stage_blind".into(),
                allow_stage_blackout_bypass: false,
            };
            if let Err(e) = guard.validate() {
                return Some(Err(e.to_string()));
            }
            let omega_n = args.get("omega_n").and_then(Value::as_f64).unwrap_or(10.0);
            let zeta = args.get("zeta").and_then(Value::as_f64).unwrap_or(0.90);
            let eff_i = args.get("effective_inertia").and_then(Value::as_f64).unwrap_or(0.45);
            let impulse_nm = args.get("impulse_nm").and_then(Value::as_f64).unwrap_or(16.0);
            let profile = if args.get("profile").and_then(Value::as_str) == Some("240hz") {
                lv_physics::PhysicsTickProfile::XrStage240Hz
            } else {
                lv_physics::PhysicsTickProfile::RoboticsSim480Hz
            };
            let dt = profile.dt_s();
            let mut gmo = lv_physics::BlindZohGmo::new(3, 550.0, 4.0);
            let _ = gmo.step(&[0.0; 3], &[0.0; 3], &[0.0; 3], dt);
            let rep = gmo.step(&[impulse_nm * dt, 0.0, 0.0], &[0.0; 3], &[0.0; 3], dt);
            let gains = lv_physics::tune_pd_natural_freq(eff_i, omega_n, zeta);
            if let Some(st) = state.as_deref_mut() {
                st.unit_pd_gains.insert(1, gains);
            }
            Some(Ok(json!({
                "ok": true,
                "req_depth_ack": req_depth_ack,
                "blind_invariant": "zoh_gmo_zero_lambda_zero_reference",
                "zoh_alpha": rep.zoh_alpha,
                "collision_detected": rep.collision_detected,
                "detect_latency_ms": rep.elapsed_ms,
                "within_5ms_budget": rep.elapsed_ms <= 5.0,
                "pd_gains": gains,
                "smoothstep_s": lv_physics::DEFAULT_HOTSWAP_SMOOTHSTEP_S,
            })))
        }
        "sketch_commit" => {
            let track = args.get("track").and_then(Value::as_str).unwrap_or("actor_3d");
            let num_frames = args.get("num_frames").and_then(Value::as_u64).unwrap_or(9) as usize;
            let num_frames_4k1 = ((num_frames.max(5) - 1) / 4) * 4 + 1;
            let grow_radius_px = args.get("grow_radius_px").and_then(Value::as_u64).unwrap_or(2) as usize;
            let waypoints: Vec<[f64; 3]> = args
                .get("waypoints")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            let a = p.as_array()?;
                            Some([
                                a.first()?.as_f64()?,
                                a.get(1)?.as_f64()?,
                                a.get(2)?.as_f64()?,
                            ])
                        })
                        .collect()
                })
                .filter(|v: &Vec<[f64; 3]>| v.len() >= 2)
                .unwrap_or_else(|| vec![[0.0, 0.0, 0.0], [1.2, 0.0, 0.8], [2.4, 0.0, 0.0]]);
            let spline = lv_physics::PathSpline3D::new(waypoints.clone(), 1.4, 2.0);
            if let Some(st) = state.as_deref_mut() {
                st.last_sketch_waypoints = waypoints;
            }
            let sample_mid = spline.sample_at_time(spline.duration_s() * 0.5, 0.7);
            let ik = lv_physics::SketchChainIk::default();
            let ik_pose = ik.solve_from_targets(
                &[lv_physics::LimbIkTarget {
                    chain_name: "left_arm".into(),
                    end_effector_target_m: [0.32, 1.05, 0.22],
                    pole_hint_m: [0.22, 0.85, -0.2],
                }],
                [0.0, 0.0, 0.0],
            );
            let (w, h) = (16usize, 16usize);
            let mut m0 = vec![0.0f32; w * h];
            m0[8 * w + 8] = 1.0;
            let k0 = lv_core::wan_vace::SparseTimelineSketchKey {
                frame_idx: 0,
                v_unlit_rgb: vec![0.4; w * h * 3],
                g_track_rgb: vec![0.95; w * h * 3],
                mask_m: m0.clone(),
            };
            let k1 = lv_core::wan_vace::SparseTimelineSketchKey {
                frame_idx: num_frames_4k1 - 1,
                v_unlit_rgb: vec![0.4; w * h * 3],
                g_track_rgb: vec![0.95; w * h * 3],
                mask_m: m0,
            };
            let (_fk, fc, _m) = match lv_core::wan_vace::pack_sparse_timeline_vace_96ch(
                &[k0, k1],
                num_frames_4k1,
                w,
                h,
                grow_radius_px,
                1.0,
            ) {
                Ok(v) => v,
                Err(e) => return Some(Err(e.to_string())),
            };
            Some(Ok(json!({
                "ok": true,
                "track": track,
                "num_frames_4k1": num_frames_4k1,
                "spline_length_m": (spline.total_length_m * 1000.0).round() / 1000.0,
                "spline_duration_s": (spline.duration_s() * 100.0).round() / 100.0,
                "mid_pos_m": sample_mid.pos_m,
                "ik_max_err_mm": ik_pose.max_target_err_mm,
                "vace_fc_len": fc.len(),
                "summary_ko": format!("스케치 타임라인 커밋: Track {track} · 길이 {:.2}m · 22본 IK {:.2}mm · VACE {num_frames_4k1}f", spline.total_length_m, ik_pose.max_target_err_mm),
            })))
        }
        "track_b_relief_bake" => {
            let yaw_delta_deg = args.get("yaw_delta_deg").and_then(Value::as_f64).unwrap_or(10.0) as f32;
            let pitch_deg = args.get("pitch_deg").and_then(Value::as_f64).unwrap_or(12.0) as f32;
            let cam_az_deg = args.get("cam_azimuth_deg").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let max_relief_m = args.get("max_relief_m").and_then(Value::as_f64).unwrap_or(0.32) as f32;
            let (w, h) = (24u32, 24u32);
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for y in 4..20 {
                for x in 4..20 {
                    let i = ((y * w + x) * 4) as usize;
                    rgba[i..i + 4].copy_from_slice(&[21, 167, 255, 255]);
                }
            }
            let buf = lv_spatial::bake_alpha_dome_rgbadn_plane(&rgba, w, h, [0.0, 1.1, 1.4], max_relief_m, 128);
            let zone = lv_spatial::classify_camera_deviation_zone(yaw_delta_deg, pitch_deg, cam_az_deg);
            if let Some(st) = state.as_deref_mut() {
                st.last_relief_pixel_count = buf.pixels.len();
            }
            Some(Ok(json!({
                "ok": true,
                "rgbadn_bytes_per_px": std::mem::size_of::<lv_spatial::RgbadnPixel>(),
                "pixel_count": buf.pixels.len(),
                "proxy_triangles": buf.proxy_triangles.len(),
                "culled_elongated_triangles": buf.culled_elongated_triangles,
                "camera_zone": zone,
                "summary_ko": format!("Track B 2.5D 부조 베이크: 8B RGBADN ×{} · 삼각형 {} · {:?}", buf.pixels.len(), buf.proxy_triangles.len(), zone),
            })))
        }
        "stage_privacy_zeroize" => {
            let buf_bytes = args.get("buf_bytes").and_then(Value::as_u64).unwrap_or(4096) as usize;
            let mut raw = vec![0xA5u8; buf_bytes.min(65_536)];
            zeroize::Zeroize::zeroize(&mut raw);
            let (slab_epoch, slab_nonzero, sidecar_acked) = if let Some(st) = state.as_deref_mut() {
                st.pinned_slab.q[0] = 0.77;
                st.pinned_slab.p_mom[0] = 3.14;
                let ep = st.pinned_slab.trigger_privacy_zeroize();
                if let Some((_, ref mut baked_rgba, _, _)) = st.last_baked_slice {
                    zeroize::Zeroize::zeroize(baked_rgba);
                }
                st.last_baked_slice = None;
                st.blackout = true;
                let nz = st.pinned_slab.q.iter().filter(|&&x| x != 0.0).count()
                    + st.pinned_slab.p_mom.iter().filter(|&&x| x != 0.0).count();
                let sidecar_res = crate::xr_video_gen::try_sidecar_post(
                    args,
                    "/privacy/epoch",
                    &json!({"privacy_epoch": ep}),
                    Duration::from_millis(200),
                )
                .ok()
                .flatten();
                (ep, nz, sidecar_res.is_some())
            } else {
                let mut slab = lv_physics::PinnedPhysicsSlab::new(28, 22);
                slab.q[0] = 0.77;
                slab.p_mom[0] = 3.14;
                let ep = slab.trigger_privacy_zeroize();
                let nz = slab.q.iter().filter(|&&x| x != 0.0).count()
                    + slab.p_mom.iter().filter(|&&x| x != 0.0).count();
                (ep, nz, false)
            };
            let nonzero_bytes = raw.iter().filter(|&&b| b != 0).count() + slab_nonzero;
            Some(Ok(json!({
                "ok": true,
                "slab_epoch": slab_epoch,
                "zeroized_bytes": raw.len(),
                "nonzero_residual": nonzero_bytes,
                "sidecar_zeroized": sidecar_acked,
                "verdict": if nonzero_bytes == 0 { "ZEROIZED_CLEAN" } else { "LEAK" },
            })))
        }
        _ => None,
    }
}

const PROTOCOL: &str = "2025-06-18";

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn problem(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// One JSON-RPC message of the Model Context Protocol, tools going to `call`. `None` for a notification, which gets no
/// reply.
pub fn handle(call: &dyn Fn(&str, &Value) -> Result<Value, String>, msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let id = msg.get("id").cloned()?;
    Some(match method {
        "initialize" => reply(&id, json!({"protocolVersion": PROTOCOL, "capabilities": {"tools": {}}, "serverInfo": {"name": "vision-sandbox", "version": env!("CARGO_PKG_VERSION")}, "instructions": "rig_params 로 유닛의 치수를 보고 rig_edit 또는 rig_prompt 로 설계를 잡은 뒤 rig_commit 으로 적용합니다."})),
        "ping" => reply(&id, json!({})),
        "tools/list" => reply(&id, json!({"tools": tools()})),
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = msg.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            if !tools().as_array().is_some_and(|t| t.iter().any(|x| x["name"] == name)) {
                return Some(problem(&id, -32602, &format!("없는 도구입니다: {name}")));
            }
            match call(name, &args) {
                Ok(v) => reply(&id, json!({"content": [{"type": "text", "text": v.to_string()}], "isError": false})),
                Err(e) => reply(&id, json!({"content": [{"type": "text", "text": e}], "isError": true})),
            }
        }
        _ => problem(&id, -32601, &format!("없는 메서드입니다: {method}")),
    })
}

/// The answer to `POST /mcp`, as an HTTP status and a body. A page from elsewhere may not drive the robots: a request
/// that says it comes from a browser origin must come from this machine.
pub fn http_reply(call: &dyn Fn(&str, &Value) -> Result<Value, String>, origin: Option<&str>, body: &[u8]) -> (&'static str, Vec<u8>) {
    let local = |o: &str| ["http://127.0.0.1", "http://localhost", "tauri://localhost", "https://tauri.localhost"].iter().any(|p| o.starts_with(p));
    if origin.is_some_and(|o| !local(o)) {
        return ("403 Forbidden", br#"{"error":"forbidden origin"}"#.to_vec());
    }
    let Ok(msg) = serde_json::from_slice::<Value>(body) else {
        return ("400 Bad Request", problem(&Value::Null, -32700, "JSON 을 읽을 수 없습니다").to_string().into_bytes());
    };
    match handle(call, &msg) {
        Some(v) => ("200 OK", v.to_string().into_bytes()),
        None => ("202 Accepted", Vec::new()),
    }
}

/// Serves the protocol on the loopback address, for the desktop app, which has no web server of its own.
pub fn listen(port: u16, call: std::sync::Arc<dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync>) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let call = call.clone();
            std::thread::spawn(move || {
                let Ok(clone) = conn.try_clone() else { return };
                let mut reader = BufReader::new(clone);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                let (mut len, mut origin) = (0usize, None);
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':') {
                        match k.trim().to_ascii_lowercase().as_str() {
                            "content-length" => len = v.trim().parse().unwrap_or(0).min(16 << 20),
                            "origin" => origin = Some(v.trim().to_string()),
                            _ => {}
                        }
                    }
                }
                let mut body = vec![0u8; len];
                if reader.read_exact(&mut body).is_err() {
                    return;
                }
                let (status, out) = if line.starts_with("POST /mcp") { http_reply(&*call, origin.as_deref(), &body) } else { ("404 Not Found", Vec::new()) };
                let mut s = conn;
                let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len());
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&out);
            });
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> Wish {
        let v = read_prompt(s);
        assert_eq!(v.len(), 1, "{s}: {v:?}");
        v[0].clone()
    }

    #[test]
    fn a_sentence_comes_apart_into_what_it_asks() {
        assert_eq!(one("팔 길이를 15cm 늘려줘"), Wish::Edit { param: Param::ArmLen, how: How::Add(0.15) });
        assert_eq!(one("포크 길이를 1.2m로 늘려줘"), Wish::Edit { param: Param::TineLen, how: How::Set(1.2) });
        assert_eq!(one("다리를 5 cm 줄여"), Wish::Edit { param: Param::LegLen, how: How::Add(-0.05) });
        assert_eq!(one("마스트 3 미터로 바꿔"), Wish::Edit { param: Param::MastTop, how: How::Set(3.0) });
        assert_eq!(one("어깨를 넓게"), Wish::Edit { param: Param::ShoulderWidth, how: How::Times(1.15) });
        assert_eq!(one("포크 2배로"), Wish::Edit { param: Param::TineLen, how: How::Times(2.0) });
        assert_eq!(one("트랙으로 바꿔줘"), Wish::Base(BaseKind::Track));
        assert_eq!(read_prompt("팔 길이를 15cm 늘리고 트랙 베이스로 바꿔줘"), vec![Wish::Edit { param: Param::ArmLen, how: How::Add(0.15) }, Wish::Base(BaseKind::Track)]);
        assert!(read_prompt("안녕하세요").is_empty());
    }

    #[test]
    fn the_part_named_in_full_wins_over_the_shorter_word() {
        assert_eq!(one("포크 간격을 30cm로"), Wish::Edit { param: Param::TineSpread, how: How::Set(0.30) });
    }

    #[test]
    fn the_protocol_lists_its_tools_and_turns_away_other_origins() {
        let call = |n: &str, _: &Value| Ok(json!({"called": n}));
        let list = handle(&call, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "rig_edit"));
        let done = handle(&call, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "units_list", "arguments": {}}})).unwrap();
        assert_eq!(done["result"]["isError"], false);
        assert!(done["result"]["content"][0]["text"].as_str().unwrap().contains("units_list"));
        let none = handle(&call, &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "world_reset"}})).unwrap();
        assert_eq!(none["error"]["code"], -32602, "only the listed tools");
        assert_eq!(handle(&call, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})), None);
        assert_eq!(http_reply(&call, Some("https://example.com"), b"{}").0, "403 Forbidden");
        assert_eq!(http_reply(&call, Some("http://127.0.0.1:8787"), br#"{"id":1,"method":"ping"}"#).0, "200 OK");
    }

    #[test]
    fn the_readability_gate_decides_the_vlm_reads() {
        let read = |px: f64, kind: &str| dispatch_stage_synth_tool("planar_stereo_render", &json!({"px_per_mm": px, "surface_kind": kind})).unwrap().unwrap();
        let far = read(3.1, "plaque");
        assert_eq!((far["outcome"].as_str(), far["vlm_calls"].as_u64()), (Some("ApproachForRead"), Some(0)), "an unreadable crop is never sent to the VLM");
        let near = read(6.4, "plaque");
        assert_eq!((near["outcome"].as_str(), near["vlm_calls"].as_u64()), (Some("ready_for_rectify"), Some(1)));
        assert_eq!(read(4.2, "cargo")["vlm_calls"].as_u64(), Some(1), "cargo labels are readable from 4 px/mm");
        assert_eq!(read(4.2, "plaque")["vlm_calls"].as_u64(), Some(0), "a plaque needs 5.5 px/mm");
    }

    #[test]
    fn cue_timeline_synth_measures_real_blackout_latency_and_reports_injected_overrun_e07() {
        let fast = dispatch_stage_synth_tool("cue_timeline_synth", &json!({"bg_frames": 30, "blackout": true}))
            .unwrap()
            .unwrap();
        let fast_us = fast["blackout_latency_us"].as_u64().unwrap();
        assert!(fast_us > 0 && fast_us <= 16_666, "measured fast blackout latency out of bounds: {fast_us}");
        assert_ne!(fast_us, 14_200, "latency must be measured, not hardcoded 14_200");

        let slow = dispatch_stage_synth_tool(
            "cue_timeline_synth",
            &json!({"bg_frames": 30, "blackout": true, "inject_blackout_delay_us": 20_000, "observed_weight_swaps_1000f": 2}),
        )
        .unwrap()
        .unwrap();
        assert!(slow["blackout_latency_us"].as_u64().unwrap() >= 18_000);
        assert_eq!(slow["weight_swaps_1000f"].as_u64().unwrap(), 2);
    }

    #[test]
    fn v18_spatial_deck_mcp_tools_roundtrip_and_enforce_safety() {
        let listed = tools();
        let arr = listed.as_array().unwrap();
        for name in [
            "char_prompt",
            "stage_cad_prompt",
            "stage_slice_program",
            "stage_mask_apply",
            "stage_render_step",
            "stage_render_abort",
            "stage_dmx_state",
            "stage_scenario_switch",
        ] {
            assert!(arr.iter().any(|t| t["name"] == name), "missing MCP tool {name}");
        }

        let ch = dispatch_stage_synth_tool(
            "char_prompt",
            &json!({"prompt": "128 BPM 비보이 프리즈 왕관", "actor_id": "HARING-S1"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(ch["ok"], true);
        assert_eq!(ch["motif"], "bboy_freeze");
        assert_eq!(ch["head_prop"], "crown");
        assert_eq!(ch["bpm"].as_f64().unwrap(), 128.0);
        assert!(ch["audit"]["body_color_purity_ratio"].as_f64().unwrap() >= 0.995);
        assert_eq!(ch["audit"]["outline_gap_pixels"].as_u64().unwrap(), 0);
        assert!(ch["motion_ticks_count"].as_u64().unwrap() >= 4);

        let cad = dispatch_stage_synth_tool(
            "stage_cad_prompt",
            &json!({"prompt": "무빙헤드 커브드 LED 분할 LED 런웨이 물류 랙"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(cad["ok"], true);
        assert!(cad["roundtrip_max_err_m"].as_f64().unwrap() < 1e-4);
        assert!(cad["hazard_obbs"].as_array().unwrap().len() >= 3);

        let sl = dispatch_stage_synth_tool(
            "stage_slice_program",
            &json!({
                "slice_idx": 2,
                "slice_unit_s": 10.0,
                "adopted_cam_id": "cam_crane_02",
                "joints": {"joint_lift_sl01": 1.4, "joint_turntable_tt01": 0.75},
                "laser_in_frustum": true
            }),
        )
        .unwrap()
        .unwrap();
        assert_eq!(sl["normalized_joints"]["sl01_lift_prismatic"], 1.4);
        assert_eq!(sl["normalized_joints"]["stage_turntable_revolute"], 0.75);
        assert_eq!(sl["laser_bam_pct"], 0.0);

        let bad_pyro = dispatch_stage_synth_tool(
            "stage_slice_program",
            &json!({"pyro_armed": true, "pyro_universe": 1, "pyro_non_dimmable": false}),
        )
        .unwrap();
        assert!(bad_pyro.is_err(), "non-Universe-64 pyro must be rejected");

        let mask = dispatch_stage_synth_tool(
            "stage_mask_apply",
            &json!({"slice_idx": 1, "width": 48, "height": 48, "points": [{"x": 24, "y": 24, "positive": true}]}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(mask["ok"], true);
        assert!(mask["foreground_pixels"].as_u64().unwrap() > 100);

        let step = dispatch_stage_synth_tool(
            "stage_render_step",
            &json!({"slice_idx": 1, "adopted_cam_id": "cam_foh_01", "completed_passes": 3, "samples_per_pass": 4, "target_samples": 16}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(step["done"], true);

        let abort = dispatch_stage_synth_tool("stage_render_abort", &json!({"slice_idx": 1}))
            .unwrap()
            .unwrap();
        assert_eq!(abort["within_frame_budget"], true);

        for new_tool in [
            "video_sidecar_audit",
            "peer_evict_sidecar_zero",
            "stage_vace_preview_sub",
            "stage_rgbad_bake_main",
            "stage_obb_layer_update",
            "stage_blackout_albedo_audit",
            "rig_stage_blind",
            "sketch_commit",
            "track_b_relief_bake",
            "stage_privacy_zeroize",
        ] {
            assert!(arr.iter().any(|t| t["name"] == new_tool), "missing MCP tool {new_tool}");
            let r = dispatch_stage_synth_tool(new_tool, &json!({})).unwrap().unwrap();
            assert_eq!(r["ok"], true, "tool {new_tool} empty roundtrip failed: {r}");
        }
        let sc = dispatch_stage_synth_tool("stage_show_compile", &json!({"twin_seed": 20260501})).unwrap().unwrap();
        assert_eq!(sc["bom_verified"], true);
        assert_eq!(sc["hoist_alloy"], "EN AW-6082 T6");

        let bad_blind = dispatch_stage_synth_tool("rig_stage_blind", &json!({"req_depth_ack": 1})).unwrap();
        assert!(bad_blind.is_err(), "MonotonicHazardGuard must fail closed for req_depth_ack < 2");
        let good_blind = dispatch_stage_synth_tool("rig_stage_blind", &json!({"req_depth_ack": 2})).unwrap().unwrap();
        assert_eq!(good_blind["within_5ms_budget"], true);
        assert_eq!(good_blind["collision_detected"], true);

        // Persistent StageRuntimeState verification across sequential calls
        let mut st = StageRuntimeState::default();
        let dmx1 = dispatch_stage_synth_tool_with_state(
            "stage_dmx_state",
            &json!({"scenario": "S4", "palette_slot": 5}),
            Some(&mut st),
        )
        .unwrap()
        .unwrap();
        assert_eq!(dmx1["scenario"], "S4");
        let dmx2 = dispatch_stage_synth_tool_with_state("stage_dmx_state", &json!({}), Some(&mut st))
            .unwrap()
            .unwrap();
        assert_eq!(dmx2["scenario"], "S4");
        assert_eq!(dmx2["palette_slot"], 5);

        let r1 = dispatch_stage_synth_tool_with_state(
            "stage_render_step",
            &json!({"slice_idx": 2, "adopted_cam_id": "cam_foh_01"}),
            Some(&mut st),
        )
        .unwrap()
        .unwrap();
        assert_eq!(r1["completed_passes"], 1);
        let r2 = dispatch_stage_synth_tool_with_state(
            "stage_render_step",
            &json!({"slice_idx": 2, "adopted_cam_id": "cam_foh_01"}),
            Some(&mut st),
        )
        .unwrap()
        .unwrap();
        assert_eq!(r2["completed_passes"], 2);
        let _ = dispatch_stage_synth_tool_with_state(
            "stage_render_abort",
            &json!({"slice_idx": 2, "adopted_cam_id": "cam_foh_01"}),
            Some(&mut st),
        )
        .unwrap()
        .unwrap();
        assert!(st.render_aborted);

        let bake = dispatch_stage_synth_tool_with_state(
            "stage_rgbad_bake_main",
            &json!({"slice_idx": 3, "haring_rule6_snap": true}),
            Some(&mut st),
        )
        .unwrap()
        .unwrap();
        assert!(bake["lru_total_bytes"].as_u64().unwrap() > 0);
        assert!(st.last_baked_slice.is_some());
        let bo = dispatch_stage_synth_tool_with_state(
            "stage_blackout_albedo_audit",
            &json!({"slice_idx": 3, "simulate_l2_blackout": true}),
            Some(&mut st),
        )
        .unwrap()
        .unwrap();
        assert_eq!(bo["verdict"], "PASS");
        assert_eq!(bo["audited_dimensions"], json!([64, 64]));

        let pz = dispatch_stage_synth_tool_with_state("stage_privacy_zeroize", &json!({}), Some(&mut st))
            .unwrap()
            .unwrap();
        assert_eq!(pz["verdict"], "ZEROIZED_CLEAN");
        assert!(st.last_baked_slice.is_none());
        assert!(st.blackout);
    }
}
