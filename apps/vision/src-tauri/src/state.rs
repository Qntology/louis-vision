use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Instant;

use anyhow::{Context, Result};
use sandbox_runtime::ml_bridge::{probe_backends, rank, Anchors, Backend, BackendStatus, Dictionary, Prediction, Selection, Siglip2};
use sandbox_runtime::{Runtime, RuntimeConfig};
use serde_json::{json, Value};

pub const DICTIONARY_JSON: &str = include_str!("../../data/logistics_dictionary.json");
pub const MODEL_FOLDER: &str = "siglip2-base-patch16-naflex";
pub const GEMMA2_FOLDER: &str = "embeddinggemma-2";
pub const DENSE_HEAD_FOLDER: &str = "embeddinggemma-2-distill-heads";
pub const TTM_FOLDER: &str = "granite-timeseries-ttm-r3";
pub const TTM_SUBFOLDER: &str = "52-16-dec-52-r3";
pub const WORLD_LEXICON_JSON: &str = include_str!("../../data/world_lexicon.json");

pub struct GemmaEngine {
    pub embedder: Arc<lv_core::gemma_embed::GemmaEmbedder>,
    pub head: Arc<premium_discount_distill::heads::GemmaDensePatchHead>,
    pub anchors: Vec<Vec<f32>>,
    pub dict: Dictionary,
    pub backend: Backend,
    pub ordinal: usize,
    pub device_label: String,
    /// The eyes for a picture a person brings; they keep the sentences they were asked already.
    pub finder: std::sync::Mutex<sandbox_runtime::vision_compat::Gemma2Locator>,
}

/// Where a sentence lies on a picture that comes from outside, as shares of its width and height.
pub fn find_with_gemma(engine: &GemmaEngine, img: &image::DynamicImage, say: &str) -> Result<Option<sandbox_runtime::vision_compat::OnScreen>> {
    let rgb = img.to_rgb8();
    let picture = sandbox_runtime::vision_compat::Rgb::new(rgb.width(), rgb.height(), rgb.into_raw());
    let mut eyes = engine.finder.lock().unwrap_or_else(|broken| broken.into_inner());
    eyes.on_screen(&picture, say, sandbox_runtime::vision_compat::SCREEN_TOKENS)
}

pub fn classify_with_gemma(
    engine: &GemmaEngine,
    img: &image::DynamicImage,
    top_k: usize,
) -> Result<Vec<Prediction>> {
    let rgb = img.to_rgb8();
    let gimg = lv_core::gemma_vision::RgbImage::new(
        rgb.width() as usize,
        rgb.height() as usize,
        rgb.into_raw(),
    )?;
    let grid = engine.embedder.encode_vision_dense_fast(
        &gimg,
        lv_core::gemma_vision::SIM_DENSE_PATCHES,
        &engine.head,
        None,
    )?;
    let v = &grid.pooled_768;
    let scores: Vec<f32> = engine
        .anchors
        .iter()
        .map(|a| a.iter().zip(v).map(|(x, y)| x * y).sum::<f32>())
        .collect();
    Ok(rank(&scores, &engine.dict, top_k))
}

pub struct VisionEngine {
    pub model: Arc<Siglip2>,
    pub anchors: Anchors,
    pub dict: Dictionary,
    pub backend: Backend,
    pub ordinal: usize,
}

#[derive(Default)]
pub struct ReadCache {
    pub revs: Option<Value>,
    pub sds_tree_root: Option<(u64, Value)>,
    pub ts_series_list: Option<(u64, Value)>,
    pub last_wait_ms: f64,
    pub last_hold_ms: f64,
    pub max_wait_ms: f64,
}

pub struct AppState {
    device: Mutex<(Backend, usize)>,
    startup: Selection,
    probed: OnceLock<Vec<BackendStatus>>,
    vision: Mutex<Option<Arc<VisionEngine>>>,
    gemma: Mutex<Option<Arc<GemmaEngine>>>,
    world: Mutex<Option<Runtime>>,
    pub read_cache: RwLock<ReadCache>,
    pub downloads: Arc<crate::models::Downloads>,
    models_ready: AtomicBool,
    /// The robot's eye is a stereo pair (two cameras): its depth is SGBM's, and TIPSv2 is neither needed nor loaded.
    stereo: AtomicBool,
    tactile_blind: AtomicBool,
    loading: Mutex<Option<String>>,
    load_error: Mutex<Option<String>>,
    live_devices: Mutex<std::collections::BTreeMap<String, String>>,
}

impl AppState {
    pub fn new() -> Self {
        let startup = sandbox_runtime::ml_bridge::preferred();
        AppState {
            device: Mutex::new((startup.backend, startup.ordinal)),
            startup,
            probed: OnceLock::new(),
            vision: Mutex::new(None),
            gemma: Mutex::new(None),
            world: Mutex::new(None),
            read_cache: RwLock::new(ReadCache::default()),
            downloads: Arc::default(),
            models_ready: AtomicBool::new(false),
            stereo: AtomicBool::new(false),
            tactile_blind: AtomicBool::new(false),
            loading: Mutex::new(None),
            load_error: Mutex::new(None),
            live_devices: Mutex::new(Default::default()),
        }
    }

    /// 놀이꾼에게 배운 눈의 자리를 알려 줍니다. 칸 판독기는 프로그램에 들어 있고, 헤드 폴더에 `column_reader.safetensors` 를 두면 그것을 대신 씁니다.
    /// 프로세서로는 한 장을 읽는 동안 놀이의 시간이 너무 흐르므로, 따로 둔 판독기가 없으면 색 규칙으로 봅니다.
    pub fn show_game_eyes(&self) -> Result<(), String> {
        let reader = Some(dense_head_dir().join("column_reader.safetensors")).filter(|reader| reader.is_file());
        let device = self.device().map_err(|e| format!("{e:#}"))?;
        self.with_world(|rt| {
            // The battleground's eyes are inside the program and quick enough for a processor.
            rt.battle_senses_on(device.clone());
            if reader.is_none() && device.is_cpu() {
                return Ok(());
            }
            rt.game_eyes_at(gemma_dir(), reader, device);
            Ok(())
        })
    }

    pub fn refresh_read_cache(&self, rt: &Runtime) {
        let revs = rt.api_rt_revs();
        let sds_rev = rt.sds().rev();
        let ts_rev = revs["ts"].as_u64().unwrap_or(0)
            ^ sds_rev.rotate_left(17)
            ^ revs["test"].as_u64().unwrap_or(0).rotate_left(33);
        let need_tree = self
            .read_cache
            .read()
            .ok()
            .map_or(true, |c| c.sds_tree_root.as_ref().map_or(true, |(r, _)| *r != sds_rev));
        let need_ts = self
            .read_cache
            .read()
            .ok()
            .map_or(true, |c| c.ts_series_list.as_ref().map_or(true, |(r, _)| *r != ts_rev));
        let tree_val = need_tree.then(|| sandbox_runtime::sdsview::sds_tree(rt.sds(), None, None));
        let ts_val = need_ts.then(|| rt.api_ts_series(&json!({})).ok()).flatten();
        if let Ok(mut c) = self.read_cache.write() {
            c.revs = Some(revs);
            if let Some(tv) = tree_val {
                c.sds_tree_root = Some((sds_rev, tv));
            }
            if let Some(sv) = ts_val {
                c.ts_series_list = Some((ts_rev, sv));
            }
        }
    }

    pub fn require_models(&self) -> Result<(), String> {
        if self.models_ready() || self.is_tactile_blind() {
            Ok(())
        } else {
            Err(crate::models::not_ready_message(self.stereo()))
        }
    }

    pub fn stereo(&self) -> bool {
        self.stereo.load(Ordering::Acquire)
    }

    pub fn set_stereo(&self, on: bool) {
        self.stereo.store(on, Ordering::Release);
    }

    pub fn is_tactile_blind(&self) -> bool {
        self.tactile_blind.load(Ordering::Acquire)
    }

    pub fn set_tactile_blind(&self, on: bool) {
        self.tactile_blind.store(on, Ordering::Release);
    }

    pub fn models_ready(&self) -> bool {
        self.models_ready.load(Ordering::Acquire)
    }

    pub fn set_models_ready(&self, ready: bool) {
        self.models_ready.store(ready, Ordering::Release);
    }

    pub fn loading(&self) -> Option<String> {
        self.loading.lock().ok().and_then(|l| l.clone())
    }

    pub fn set_loading(&self, id: Option<&str>) {
        if let Ok(mut l) = self.loading.lock() {
            *l = id.map(String::from);
        }
    }

    pub fn load_error(&self) -> Option<String> {
        self.load_error.lock().ok().and_then(|l| l.clone())
    }

    pub fn set_load_error(&self, e: Option<String>) {
        if let Ok(mut l) = self.load_error.lock() {
            *l = e;
        }
    }

    pub fn prefer_gpu(&self) -> bool {
        let (backend, _) = self.selected();
        if backend != Backend::Cpu || std::env::var(sandbox_runtime::ml_bridge::device::DEVICE_ENV).is_ok_and(|v| v.trim().eq_ignore_ascii_case("cpu")) {
            return false;
        }
        let picked = sandbox_runtime::ml_bridge::device::select(None);
        if picked.backend == Backend::Cpu {
            return false;
        }
        self.select(picked.backend, picked.ordinal).is_ok()
    }

    pub fn live_devices(&self) -> std::collections::BTreeMap<String, String> {
        self.live_devices.lock().map(|d| d.clone()).unwrap_or_default()
    }

    pub fn set_live_devices(&self, d: std::collections::BTreeMap<String, String>) {
        if let Ok(mut l) = self.live_devices.lock() {
            *l = d;
        }
    }

    pub fn drop_vision(&self) {
        *self.vision.lock().expect("vision lock") = None;
        *self.gemma.lock().expect("gemma lock") = None;
    }

    pub fn with_world<T>(&self, f: impl FnOnce(&mut Runtime) -> Result<T, String>) -> Result<T, String> {
        let t0 = Instant::now();
        let mut slot = self.world.lock().map_err(|_| "월드 잠금이 깨졌습니다. 앱을 다시 시작하세요".to_string())?;
        let wait_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if slot.is_none() {
            *slot = Some(build_runtime()?);
        }
        let t1 = Instant::now();
        let res = f(slot.as_mut().expect("just built"));
        let hold_ms = t1.elapsed().as_secs_f64() * 1000.0;
        if let Ok(mut c) = self.read_cache.try_write() {
            c.last_wait_ms = wait_ms;
            c.last_hold_ms = hold_ms;
            if wait_ms > c.max_wait_ms {
                c.max_wait_ms = wait_ms;
            }
        }
        res
    }

    pub fn backends(&self) -> &[BackendStatus] {
        self.probed.get_or_init(probe_backends)
    }

    pub fn selected(&self) -> (Backend, usize) {
        *self.device.lock().expect("device lock")
    }

    pub fn startup(&self) -> &Selection {
        &self.startup
    }

    pub fn device(&self) -> Result<candle_core::Device> {
        let (backend, ordinal) = self.selected();
        backend.device(ordinal)
    }

    pub fn select(&self, backend: Backend, ordinal: usize) -> Result<()> {
        if !backend.compiled() {
            anyhow::bail!("{} is not compiled into this build", backend.name());
        }
        backend.device(ordinal)?;
        let changed = *self.device.lock().expect("device lock") != (backend, ordinal);
        *self.device.lock().expect("device lock") = (backend, ordinal);
        if changed {
            *self.vision.lock().expect("vision lock") = None;
            *self.gemma.lock().expect("gemma lock") = None;
            self.set_models_ready(false);
            self.set_live_devices(Default::default());
        }
        Ok(())
    }

    pub fn gemma_engine(&self) -> Result<Arc<GemmaEngine>> {
        let (backend, ordinal) = self.selected();
        let mut slot = self.gemma.lock().expect("gemma lock");
        if let Some(engine) = slot.as_ref() {
            if engine.backend == backend && engine.ordinal == ordinal {
                return Ok(Arc::clone(engine));
            }
        }
        let gdir = gemma_dir();
        let hdir = dense_head_dir();
        let device = backend.device(ordinal)?;
        let device_label = sandbox_runtime::ml_bridge::device_label(&device);
        let embedder = Arc::new(
            lv_core::gemma_embed::GemmaEmbedder::load_with_on(
                &gdir,
                lv_core::gemma_embed::GemmaLoadOptions {
                    switching: lv_core::gemma_embed::SwitchingPolicy::StrictThreeWay,
                    ..Default::default()
                },
                device.clone(),
            )
            .with_context(|| format!("loading EmbeddingGemma-2 from {}", gdir.display()))?,
        );
        let head = Arc::new(
            premium_discount_distill::heads::GemmaDensePatchHead::from_safetensors(
                &hdir.join("gemma_dense_patch_head.safetensors"),
                premium_discount_distill::heads::DensePatchHeadConfig::default(),
                &device,
            )
            .with_context(|| format!("loading GemmaDensePatchHead from {}", hdir.display()))?,
        );
        let dict = Dictionary::from_json(DICTIONARY_JSON)?;
        let prompts: Vec<String> = dict
            .entries
            .iter()
            .map(|e| lv_core::gemma_embed::with_prompt(lv_core::gemma_embed::Role::Query, &dict.prompt(e)))
            .collect();
        let parts: Vec<[lv_core::gemma_embed::GemmaPart<'_>; 1]> = prompts
            .iter()
            .map(|s| [lv_core::gemma_embed::GemmaPart::Text(s.as_str())])
            .collect();
        let refs: Vec<&[lv_core::gemma_embed::GemmaPart<'_>]> = parts.iter().map(|p| p.as_slice()).collect();
        let anchors = embedder.embed_batch_parts(&refs, lv_core::gemma_embed::EmbedMode::CanonicalFull, None)?;
        embedder.unload_text_slot();
        let finder = std::sync::Mutex::new(sandbox_runtime::vision_compat::Gemma2Locator::new(Arc::clone(&embedder), Arc::clone(&head), device_label.as_str()));
        let engine = Arc::new(GemmaEngine {
            finder,
            embedder,
            head,
            anchors,
            dict,
            backend,
            ordinal,
            device_label,
        });
        *slot = Some(Arc::clone(&engine));
        Ok(engine)
    }

    pub fn vision_engine(&self) -> Result<Arc<VisionEngine>> {
        let (backend, ordinal) = self.selected();
        let mut slot = self.vision.lock().expect("vision lock");
        if let Some(engine) = slot.as_ref() {
            if engine.backend == backend && engine.ordinal == ordinal {
                return Ok(Arc::clone(engine));
            }
        }
        let dir = model_dir()?;
        let device = backend.device(ordinal)?;
        let model = Arc::new(
            Siglip2::load(&dir, &device).with_context(|| format!("loading SigLIP2 from {}", dir.display()))?,
        );
        let dict = Dictionary::from_json(DICTIONARY_JSON)?;
        // The token table keeps only the rows in use on the device: put the lexicon's, the dictionary's and the command
        // endings' tokens there now (any other text's rows come from the mapped checkpoint when it is first embedded).
        let texts = sandbox_runtime::vocab_texts(WORLD_LEXICON_JSON, Some(&dict))?;
        model.prime_vocab(&texts.iter().map(String::as_str).collect::<Vec<_>>())?;
        let anchors = Anchors::build(&model, &dict)?;
        let engine = Arc::new(VisionEngine {
            model,
            anchors,
            dict,
            backend,
            ordinal,
        });
        *slot = Some(Arc::clone(&engine));
        Ok(engine)
    }
}

pub fn runtime_dir() -> PathBuf {
    if let Ok(p) = std::env::var("RUNTIME_DIR") {
        return PathBuf::from(p);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data").join("runtime")
}

fn build_runtime() -> Result<Runtime, String> {
    let dir = runtime_dir();
    match Runtime::new(RuntimeConfig::default(), WORLD_LEXICON_JSON, Some(&dir)) {
        Ok(rt) => Ok(rt),
        Err(first) => {
            let mut rt = Runtime::new(RuntimeConfig::default(), WORLD_LEXICON_JSON, None).map_err(|e| e.to_string())?;
            rt.note_device(&format!("로그·SDS 폴더 {}를 쓸 수 없어 메모리에만 기록합니다: {first}", dir.display()));
            Ok(rt)
        }
    }
}

/// 모델 폴더. 소스 폴더(`apps/vision/models`)에 받아 둔 것이 있으면 그것을, 없으면 세 앱이 함께 쓰는 폴더를 쓴다
/// (`premium_discount_manifest::models`). `file` 은 모델이 다 있다고 볼 파일. 기록 · DB · 뱅크는 [`runtime_dir`] 에 그대로 있다.
fn shared_model(name: &str, file: &str) -> PathBuf {
    let own = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("models").join(name);
    if own.join(file).is_file() {
        return own;
    }
    premium_discount_manifest::models::Store::open().place(&[name], |dir| dir.join(file).is_file())
}

pub fn gemma_dir() -> PathBuf {
    if let Ok(p) = std::env::var("EMBEDDINGGEMMA_DIR") {
        return PathBuf::from(p);
    }
    if let Ok(p) = std::env::var("GEMMA2_DIR") {
        return PathBuf::from(p);
    }
    shared_model(GEMMA2_FOLDER, "model.safetensors")
}

pub fn dense_head_dir() -> PathBuf {
    if let Ok(p) = std::env::var("GEMMA2_DENSE_HEAD_DIR") {
        return PathBuf::from(p);
    }
    shared_model(DENSE_HEAD_FOLDER, "gemma_dense_patch_head.safetensors")
}

pub fn model_dir() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("SIGLIP2_DIR") {
        return Ok(PathBuf::from(p));
    }
    Ok(gemma_dir())
}

fn ttm_base() -> PathBuf {
    let own = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("models").join(TTM_FOLDER);
    let has = |dir: &std::path::Path| dir.join("config.json").is_file() || dir.join(TTM_SUBFOLDER).join("config.json").is_file();
    if has(&own) {
        return own;
    }
    premium_discount_manifest::models::Store::open().place(&[TTM_FOLDER], has)
}

pub fn ttm_dir() -> PathBuf {
    if let Ok(p) = std::env::var("TTM_DIR") {
        return PathBuf::from(p);
    }
    let base = ttm_base();
    let nested = base.join(TTM_SUBFOLDER);
    if !base.join("config.json").is_file() && nested.join("config.json").is_file() {
        return nested;
    }
    base
}

pub fn ttm_download_dir() -> PathBuf {
    if let Ok(p) = std::env::var("TTM_DIR") {
        return PathBuf::from(p);
    }
    let base = ttm_base();
    if base.join("config.json").is_file() {
        base
    } else {
        base.join(TTM_SUBFOLDER)
    }
}

pub fn tips_dir() -> PathBuf {
    if let Ok(p) = std::env::var(lv_spatial::tips::DIR_ENV) {
        return PathBuf::from(p);
    }
    shared_model(lv_spatial::tips::DEFAULT_DIR.trim_start_matches("models/"), "model.safetensors")
}

pub fn bank_dir() -> PathBuf {
    runtime_dir().join("bank")
}

pub fn default_store_dir() -> PathBuf {
    if let Ok(p) = std::env::var("LANCE_DIR") {
        return PathBuf::from(p);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("data")
        .join("lance")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_come_from_the_folder_the_apps_share_and_records_do_not() {
        let shared = premium_discount_manifest::models::Store::open();
        let gemma = gemma_dir();
        assert!(gemma.ends_with(GEMMA2_FOLDER) || std::env::var_os("EMBEDDINGGEMMA_DIR").is_some() || std::env::var_os("GEMMA2_DIR").is_some());
        for dir in [runtime_dir(), bank_dir(), default_store_dir()] {
            assert!(!dir.starts_with(shared.root()), "{}", dir.display());
        }
    }

    #[test]
    fn dictionary_constant_parses() {
        let d = Dictionary::from_json(DICTIONARY_JSON).unwrap();
        assert_eq!(d.entries.len(), 28);
    }

    #[test]
    fn selecting_uncompiled_backend_fails_cleanly() {
        let s = AppState::new();
        let before = s.selected();
        if !Backend::Vulkan.compiled() {
            assert!(s.select(Backend::Vulkan, 0).is_err());
            assert_eq!(s.selected(), before);
        }
    }
}
