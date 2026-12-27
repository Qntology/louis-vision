use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use crate::ml_bridge::preprocess::DenseGrid;
use serde::{Deserialize, Serialize};

use super::frame::Rgb;

pub use lv_spatial::locate::{apply_template, Heat, LabelTexts, SemanticPoint};

pub fn points_from_heat(width: u32, height: u32, heats: Vec<(String, Heat)>) -> Vec<SemanticPoint> {
    points_with_presence(width, height, heats.into_iter().map(|(l, h)| (l, h, 1.0)).collect())
}

pub fn points_with_presence(width: u32, height: u32, heats: Vec<(String, Heat, f32)>) -> Vec<SemanticPoint> {
    let mut out = Vec::new();
    for (label, heat, presence) in heats {
        let Some((c, r, peak)) = heat.argmax() else { continue };
        if peak <= 0.0 {
            continue;
        }
        let (mut sx, mut sy, mut sw) = (0.0f32, 0.0f32, 0.0f32);
        for dr in -1i32..=1 {
            for dc in -1i32..=1 {
                let (cc, rr) = (c as i32 + dc, r as i32 + dr);
                if cc < 0 || rr < 0 || cc >= heat.cols as i32 || rr >= heat.rows as i32 {
                    continue;
                }
                let val = heat.values[(rr as u32 * heat.cols + cc as u32) as usize];
                let w = (val - peak * 0.5).max(0.0);
                sx += w * (cc as f32 + 0.5);
                sy += w * (rr as f32 + 0.5);
                sw += w;
            }
        }
        let (fc, fr) = if sw > 0.0 { (sx / sw, sy / sw) } else { (c as f32 + 0.5, r as f32 + 0.5) };
        let (cw, ch) = (width as f32 / heat.cols as f32, height as f32 / heat.rows as f32);
        out.push(SemanticPoint { label, px: fc * cw, py: fr * ch, score: peak, presence, heat });
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabelPrompt {
    pub id: String,
    pub prompts: Vec<String>,
    #[serde(default)]
    pub negatives: Vec<String>,
}

pub trait SemanticLocator: Send {
    fn mode(&self) -> &str;
    fn device(&self) -> String {
        "cpu".into()
    }
    fn locate(&mut self, rgb: &Rgb, labels: &[LabelPrompt]) -> Result<Vec<SemanticPoint>>;
    /// Runs the dense pass on the 1 : 2 : 4 pyramid's grid while `cfg` is set (`None`: the locator's own grid).
    fn set_pyramid(&mut self, _cfg: Option<&super::pyramid::PyramidCfg>) {}
    /// The camera of the frames to come (a perforated pass puts its dense band on the horizon).
    fn set_camera(&mut self, _intr: Option<&super::camera::Intrinsics>) {}
    fn locate_batch(&mut self, frames: &[&Rgb], labels: &[LabelPrompt]) -> Result<Vec<Vec<SemanticPoint>>> {
        frames.iter().map(|f| self.locate(f, labels)).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocateScoring {
    PairProb,
    Contrast,
    ZScore,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocateCfg {
    pub scoring: LocateScoring,
    pub negative_weight: f32,
    #[serde(default)]
    pub background: Vec<String>,
    #[serde(default)]
    pub templates: Vec<String>,
    #[serde(default)]
    pub logit_scale: Option<f32>,
    /// The dense pass's patch grid: NaFlex's (fill the 256-patch budget) or the pyramid's (half of TIPSv2's grid).
    #[serde(default)]
    pub grid: DenseGrid,
    /// Evaluate only some patches and open the rest around the peaks (`super::perforate`); `None`: every patch.
    #[serde(default)]
    pub perforated: Option<crate::vision_compat::perforate::PerforatedCfg>,
}

impl Default for LocateCfg {
    fn default() -> Self {
        LocateCfg { scoring: LocateScoring::PairProb, negative_weight: 0.5, background: Vec::new(), templates: Vec::new(), logit_scale: None, grid: DenseGrid::Naflex, perforated: None }
    }
}

impl LocateCfg {
    /// The settings a mode names. The model's own parts (`+q-<plan>`, `+fqkv`: how the vision tower was loaded, see
    /// `Siglip2::mode_suffix`) are not settings of the locator and are skipped.
    pub fn from_mode(mode: &str, background: &[String], templates: &[String]) -> Option<LocateCfg> {
        let rest = mode.strip_prefix("siglip2-dense")?;
        let mut cfg = LocateCfg::default();
        for part in rest.split('+').filter(|p| !p.is_empty()) {
            match part {
                "bg" => {
                    cfg.scoring = LocateScoring::Contrast;
                    cfg.background = background.to_vec();
                }
                "z" => cfg.scoring = LocateScoring::ZScore,
                "tpl" => cfg.templates = templates.to_vec(),
                "pyr" => cfg.grid = DenseGrid::pyramid(),
                p if p.starts_with("perf") => cfg.perforated = Some(crate::vision_compat::perforate::PerforatedCfg::from_tag(p)?),
                "fqkv" | "cpupack" | "fa" => {}
                p if p.starts_with("q-") => {}
                _ => return None,
            }
        }
        Some(cfg)
    }

    pub fn mode(&self) -> String {
        let mut m = String::from("siglip2-dense");
        match self.scoring {
            LocateScoring::PairProb => {}
            LocateScoring::Contrast => m.push_str("+bg"),
            LocateScoring::ZScore => m.push_str("+z"),
        }
        if !self.templates.is_empty() {
            m.push_str("+tpl");
        }
        if let DenseGrid::Pyramid { .. } = self.grid {
            m.push_str("+pyr");
        }
        if let Some(p) = &self.perforated {
            m.push('+');
            m.push_str(&p.tag());
        }
        m
    }
}

pub struct SiglipLocator {
    model: Arc<crate::ml_bridge::Siglip2>,
    cache: HashMap<String, Vec<f32>>,
    pub negative_weight: f32,
    cfg: LocateCfg,
    pyramid: Option<DenseGrid>,
    mode: String,
    camera: Option<super::camera::Intrinsics>,
    last_perf: Vec<crate::vision_compat::perforate::PerfReport>,
}

impl SiglipLocator {
    pub fn new(model: Arc<crate::ml_bridge::Siglip2>) -> SiglipLocator {
        SiglipLocator::with_cfg(model, LocateCfg::default())
    }

    /// The mode is the settings' (`LocateCfg::mode`) followed by the vision tower's load (`Siglip2::mode_suffix`), so a
    /// quantized tower's calibration and SDS statistics stay apart from the F32 one's.
    pub fn with_cfg(model: Arc<crate::ml_bridge::Siglip2>, cfg: LocateCfg) -> SiglipLocator {
        let mode = format!("{}{}", cfg.mode(), model.mode_suffix());
        SiglipLocator { model, cache: HashMap::new(), negative_weight: cfg.negative_weight, cfg, pyramid: None, mode, camera: None, last_perf: Vec::new() }
    }

    pub fn cfg(&self) -> &LocateCfg {
        &self.cfg
    }

    /// The settings the next pass runs with: the configured ones on the pyramid's grid while one is set.
    pub fn effective_cfg(&self) -> LocateCfg {
        LocateCfg { grid: self.pyramid.unwrap_or(self.cfg.grid), negative_weight: self.negative_weight, ..self.cfg.clone() }
    }

    pub fn model(&self) -> &Arc<crate::ml_bridge::Siglip2> {
        &self.model
    }

    /// What the perforated pass did on each frame of the last batch (empty without one).
    pub fn last_perf(&self) -> &[crate::vision_compat::perforate::PerfReport] {
        &self.last_perf
    }

    fn text_vectors(&mut self, phrases: &[String]) -> Result<Vec<Vec<f32>>> {
        let mut seen = std::collections::HashSet::new();
        let missing: Vec<&str> = phrases
            .iter()
            .filter(|p| !self.cache.contains_key(*p) && seen.insert(p.as_str()))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            let v = self.model.embed_texts(&missing)?;
            for (p, e) in missing.iter().zip(v) {
                self.cache.insert(p.to_string(), e);
            }
        }
        Ok(phrases.iter().map(|p| self.cache[p].clone()).collect())
    }

    fn phrase_vectors(&mut self, phrases: &[String], templates: &[String]) -> Result<Vec<Vec<f32>>> {
        if templates.is_empty() {
            return self.text_vectors(phrases);
        }
        let all_forms: Vec<String> = phrases
            .iter()
            .flat_map(|p| templates.iter().map(move |t| apply_template(t, p)))
            .collect();
        let all_vecs = self.text_vectors(&all_forms)?;
        let n_tpl = templates.len();
        Ok(all_vecs.chunks(n_tpl).map(|chunk| mean_unit(chunk).unwrap_or_default()).collect())
    }

    pub fn label_texts(&mut self, labels: &[LabelPrompt], cfg: &LocateCfg) -> Result<LabelTexts> {
        // Warm all missing (label/negative/background × template) phrases in a single batched `embed_texts` call.
        let mut batch_strings: Vec<String> = Vec::new();
        let push_forms = |out: &mut Vec<String>, phrases: &[String]| {
            if cfg.templates.is_empty() {
                out.extend(phrases.iter().cloned());
            } else {
                for p in phrases {
                    for t in &cfg.templates {
                        out.push(apply_template(t, p));
                    }
                }
            }
        };
        for l in labels {
            push_forms(&mut batch_strings, &l.prompts);
            push_forms(&mut batch_strings, &l.negatives);
        }
        push_forms(&mut batch_strings, &cfg.background);
        let _ = self.text_vectors(&batch_strings)?;

        let mut out = LabelTexts { labels: Vec::new(), background: Vec::new() };
        for l in labels {
            let pos = self.phrase_vectors(&l.prompts, &cfg.templates)?;
            let Some(p) = mean_unit(&pos) else { continue };
            let neg = if l.negatives.is_empty() { None } else { mean_unit(&self.phrase_vectors(&l.negatives, &cfg.templates)?) };
            out.labels.push((l.id.clone(), p, neg));
        }
        out.background = self.phrase_vectors(&cfg.background, &cfg.templates)?;
        Ok(out)
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    if a.len() == b.len() {
        premium_discount_cpu_kernels::dot_f32_simd(a, b)
    } else {
        a.iter().zip(b).map(|(x, y)| x * y).sum()
    }
}

pub fn label_heats(dense: &crate::ml_bridge::DenseEmbedding, texts: &LabelTexts, cfg: &LocateCfg, logit_scale: f32, logit_bias: f32) -> Vec<(String, Heat, f32)> {
    let (cols, rows) = (dense.grid_w as u32, dense.grid_h as u32);
    let pair = |c: f32| 1.0 / (1.0 + (-(logit_scale * c + logit_bias)).exp());
    let presence: Vec<f32> = texts.labels.iter().map(|(_, p, _)| pair(dot(&dense.pooled, p))).collect();
    let n = dense.vectors.len();
    let heats: Vec<Vec<f32>> = match cfg.scoring {
        LocateScoring::PairProb => texts
            .labels
            .iter()
            .map(|(_, p, neg)| {
                dense
                    .vectors
                    .iter()
                    .map(|v| {
                        let cn = neg.as_ref().map(|n| dot(v, n)).unwrap_or(0.0);
                        pair(dot(v, p) - cfg.negative_weight * cn.max(0.0))
                    })
                    .collect()
            })
            .collect(),
        LocateScoring::Contrast => {
            let t = cfg.logit_scale.unwrap_or(logit_scale);
            let mut out = vec![vec![0.0f32; n]; texts.labels.len()];
            let total_k = texts.labels.len() + texts.background.len();
            let mut logits = Vec::with_capacity(total_k);
            for (i, v) in dense.vectors.iter().enumerate() {
                logits.clear();
                for (_, p, _) in &texts.labels {
                    logits.push(t * dot(v, p));
                }
                for b in &texts.background {
                    logits.push(t * dot(v, b));
                }
                let m = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let mut z = 0.0f32;
                for l in &mut logits {
                    *l = (*l - m).exp();
                    z += *l;
                }
                let inv_z = 1.0 / z;
                for (k, row) in out.iter_mut().enumerate() {
                    row[i] = logits[k] * inv_z;
                }
            }
            out
        }
        LocateScoring::ZScore => texts
            .labels
            .iter()
            .map(|(_, p, _)| {
                let c: Vec<f32> = dense.vectors.iter().map(|v| dot(v, p)).collect();
                let mean = c.iter().sum::<f32>() / n.max(1) as f32;
                let sd = (c.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n.max(1) as f32).sqrt().max(1e-6);
                c.into_iter().map(|x| (x - mean) / sd).collect()
            })
            .collect(),
    };
    texts.labels.iter().zip(heats).zip(presence).map(|(((id, _, _), values), pres)| (id.clone(), Heat { cols, rows, values }, pres)).collect()
}

fn mean_unit(vs: &[Vec<f32>]) -> Option<Vec<f32>> {
    let first = vs.first()?;
    let mut m = vec![0.0f32; first.len()];
    for v in vs {
        for (a, b) in m.iter_mut().zip(v) {
            *a += b;
        }
    }
    let n = m.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-12);
    Some(m.into_iter().map(|x| x / n).collect())
}

impl SemanticLocator for SiglipLocator {
    fn mode(&self) -> &str {
        &self.mode
    }

    fn device(&self) -> String {
        crate::ml_bridge::device_label(self.model.device())
    }

    fn locate(&mut self, rgb: &Rgb, labels: &[LabelPrompt]) -> Result<Vec<SemanticPoint>> {
        let mut out = self.locate_batch(&[rgb], labels)?;
        Ok(out.pop().unwrap_or_default())
    }

    fn set_pyramid(&mut self, cfg: Option<&super::pyramid::PyramidCfg>) {
        self.pyramid = cfg.map(|p| DenseGrid::Pyramid { short_side: p.l1_short });
        self.mode = format!("{}{}", self.effective_cfg().mode(), self.model.mode_suffix());
    }

    fn set_camera(&mut self, intr: Option<&super::camera::Intrinsics>) {
        self.camera = intr.copied();
    }

    fn locate_batch(&mut self, frames: &[&Rgb], labels: &[LabelPrompt]) -> Result<Vec<Vec<SemanticPoint>>> {
        let cfg = self.effective_cfg();
        let texts = self.label_texts(labels, &cfg)?;
        let images: Vec<image::DynamicImage> = frames.iter().map(|f| f.to_dynamic()).collect();
        let (scale, bias) = self.model.logit_scale_bias();
        self.last_perf.clear();
        if let Some(perf) = &cfg.perforated {
            let mut out = Vec::with_capacity(frames.len());
            for (rgb, image) in frames.iter().zip(&images) {
                let (heats, rep) = crate::vision_compat::perforate::perforated_heats(&self.model, image, &texts, &cfg, perf, self.camera.as_ref(), scale, bias)?;
                self.last_perf.push(rep);
                out.push(points_with_presence(rgb.width, rgb.height, heats));
            }
            return Ok(out);
        }
        let dense = self.model.embed_dense_batch_grid(&images, cfg.grid)?;
        Ok(frames.iter().zip(&dense).map(|(rgb, d)| points_with_presence(rgb.width, rgb.height, label_heats(d, &texts, &cfg, scale, bias))).collect())
    }
}

/// Where the vectors of the pieces of a picture come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pieces {
    /// `GemmaDensePatchHead` on the vision tower, 16 x 16 pixels each, every picture squeezed to 288 x 192. The text model stays unloaded.
    Head,
    /// The encoder's own tokens, at most this many, 48 x 48 pixels each, in the shape of the picture. They know far more names.
    Tokens(usize),
}

/// What the robot looks with. On an RX 6600 a picture takes 98 ms with these, 37 with the head, 225 with 140 and 657 with 280, and the robot
/// gives the pictures of a step 160 (`TestCfg::perceive_budget_ms`).
pub const ROBOT_TOKENS: usize = 70;

/// What a person's question about a screen is looked for with. Nobody waits for the next step there, and the names on a screen are small:
/// of 1,272 questions 425 are right with 560 tokens, 339 with 280 and 192 with 70 (before the things that are drawn were asked).
pub const SCREEN_TOKENS: usize = 560;

/// Where a sentence lies on a flat picture, as shares of its width and height.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OnScreen {
    pub x: f32,
    pub y: f32,
    /// The thing that was chosen: left, top, right, bottom. `None` when nothing is drawn there and the encoder's own place is given.
    pub thing: Option<lv_spatial::drawn::Drawn>,
    pub score: f32,
    pub heat: Heat,
}

/// Ordinary sentences of ours that name nothing in particular. Some pieces are close to whatever is said; the mean of these sentences is
/// what they are close to, and it is taken away from a name before it is looked for.
const ORDINARY: &str = include_str!("../../../../data/ordinary_sentences.json");
/// Sentences that become vectors in one go
const TOGETHER: usize = 32;

/// EmbeddingGemma-2 semantic locator consuming uncompressed `Rgb` directly with cached `Role::Query` anchor embeddings.
pub struct Gemma2Locator {
    pub embedder: Arc<lv_core::gemma_embed::GemmaEmbedder>,
    pub head: Arc<premium_discount_distill::heads::GemmaDensePatchHead>,
    pub device_label: String,
    pub max_patches: usize,
    pub perforation: lv_spatial::perforate::PerforationPolicy,
    pub budget: lv_spatial::perforate::ExpansionBudgetGuard,
    pub anchor_cache: HashMap<String, Vec<f32>>,
    pub background: Vec<Vec<f32>>,
    pub pieces: Pieces,
    /// The mean of the ordinary sentences, made when the encoder's tokens are first asked.
    usual: Option<Vec<f32>>,
    /// The picture that [`Gemma2Locator::on_screen`] looked at last: a person asks for several things on one screen.
    looked_at: Option<Looked>,
}

struct Looked {
    picture: Rgb,
    most: usize,
    grid: (usize, usize),
    vectors: Vec<Vec<f32>>,
    things: Vec<lv_spatial::drawn::Drawn>,
}

impl Gemma2Locator {
    pub fn new(
        embedder: Arc<lv_core::gemma_embed::GemmaEmbedder>,
        head: Arc<premium_discount_distill::heads::GemmaDensePatchHead>,
        device_label: impl Into<String>,
    ) -> Self {
        Self {
            embedder,
            head,
            device_label: device_label.into(),
            max_patches: lv_core::gemma_vision::SIM_DENSE_PATCHES,
            perforation: lv_spatial::perforate::PerforationPolicy::Auto,
            budget: lv_spatial::perforate::ExpansionBudgetGuard::default(),
            anchor_cache: HashMap::new(),
            background: Vec::new(),
            pieces: Pieces::Tokens(ROBOT_TOKENS),
            usual: None,
            looked_at: None,
        }
    }

    /// What is close to every sentence.
    fn usual(&mut self) -> Result<&[f32]> {
        if self.usual.is_none() {
            let ordinary: Vec<String> = serde_json::from_str(ORDINARY)?;
            let mut mean = vec![0.0f32; self.embedder.output_dim()];
            for some in ordinary.chunks(TOGETHER) {
                for vector in self.queries(some)? {
                    mean.iter_mut().zip(vector).for_each(|(m, x)| *m += x / ordinary.len() as f32);
                }
            }
            self.usual = Some(mean);
        }
        Ok(self.usual.as_deref().unwrap_or_default())
    }

    fn queries(&self, says: &[String]) -> Result<Vec<Vec<f32>>> {
        use lv_core::gemma_embed::{with_prompt, EmbedMode, GemmaPart, Role};
        let says: Vec<String> = says.iter().map(|say| with_prompt(Role::Query, say)).collect();
        let parts: Vec<[GemmaPart<'_>; 1]> = says.iter().map(|say| [GemmaPart::Text(say)]).collect();
        self.embedder.embed_batch_parts(&parts.iter().map(|part| part.as_slice()).collect::<Vec<_>>(), EmbedMode::CanonicalFull, None)
    }

    /// [`Pieces::Tokens`]: the names are compared with each other as before; what is close to every sentence is taken away first, so that a
    /// name that is asked alone is found too.
    fn locate_by_tokens(&mut self, rgb: &Rgb, labels: &[LabelPrompt], most: usize) -> Result<Vec<SemanticPoint>> {
        self.usual()?;
        self.warm_labels(labels)?;
        let picture = lv_core::gemma_vision::RgbImage::new(rgb.width as usize, rgb.height as usize, rgb.data.clone())?;
        let (grid, vectors) = self.embedder.embed_image_tokens(&picture, most)?;
        Ok(self.fits(rgb, labels, grid, &vectors))
    }

    /// How well the names fit the pieces of a picture. The names and the ordinary sentences are vectors already.
    fn fits(&self, rgb: &Rgb, labels: &[LabelPrompt], (rows, columns): (usize, usize), vectors: &[Vec<f32>]) -> Vec<SemanticPoint> {
        let usual = self.usual.as_deref().unwrap_or_default();
        let own = |id: &str| self.anchor_cache[id].iter().zip(usual).map(|(x, u)| x - u).collect::<Vec<f32>>();
        let texts = LabelTexts { labels: labels.iter().map(|label| (label.id.clone(), own(&label.id), None)).collect(), background: self.background.clone() };
        let sizes: Vec<usize> = labels.iter().map(|label| label.prompts.len().max(1)).collect();
        let heats = lv_spatial::locate::label_heats_bank_neutral(vectors, columns as u32, rows as u32, &texts, &sizes, &vec![0.0; labels.len()], 0.5);
        points_with_presence(rgb.width, rgb.height, heats)
    }

    /// One sentence on a screen or another flat picture: the encoder says how well every place fits, and the middle of the drawn thing that
    /// fits best is the answer. `None` only when the encoder sees nothing of it anywhere.
    pub fn on_screen(&mut self, rgb: &Rgb, say: &str, most: usize) -> Result<Option<OnScreen>> {
        let label = LabelPrompt { id: say.to_owned(), prompts: vec![say.to_owned()], negatives: Vec::new() };
        self.usual()?;
        self.warm_labels(std::slice::from_ref(&label))?;
        let looked = match self.looked_at.take().filter(|last| last.most == most && last.picture == *rgb) {
            Some(last) => last,
            None => {
                let picture = lv_core::gemma_vision::RgbImage::new(rgb.width as usize, rgb.height as usize, rgb.data.clone())?;
                let (grid, vectors) = self.embedder.embed_image_tokens(&picture, most)?;
                Looked { picture: rgb.clone(), most, grid, vectors, things: lv_spatial::drawn::drawn(rgb) }
            }
        };
        let point = self.fits(rgb, &[label], looked.grid, &looked.vectors).into_iter().next();
        let best = point.as_ref().and_then(|point| lv_spatial::drawn::best_drawn(&looked.things, &point.heat));
        self.looked_at = Some(looked);
        let Some(point) = point else { return Ok(None) };
        Ok(Some(match best {
            Some((thing, score)) => OnScreen { x: (thing[0] + thing[2]) / 2.0, y: (thing[1] + thing[3]) / 2.0, thing: Some(thing), score, heat: point.heat },
            None => OnScreen { x: point.px / rgb.width as f32, y: point.py / rgb.height as f32, thing: None, score: point.score, heat: point.heat },
        }))
    }

    pub fn warm_labels(&mut self, labels: &[LabelPrompt]) -> Result<()> {
        let mut missing_queries = Vec::new();
        let mut missing_ids = Vec::new();
        for lp in labels {
            if !self.anchor_cache.contains_key(&lp.id) {
                let phrase = lp.prompts.first().cloned().unwrap_or_else(|| lp.id.clone());
                missing_queries.push(lv_core::gemma_embed::with_prompt(
                    lv_core::gemma_embed::Role::Query,
                    &phrase,
                ));
                missing_ids.push(lp.id.clone());
            }
        }
        if !missing_queries.is_empty() {
            let parts: Vec<[lv_core::gemma_embed::GemmaPart<'_>; 1]> = missing_queries
                .iter()
                .map(|s| [lv_core::gemma_embed::GemmaPart::Text(s.as_str())])
                .collect();
            let refs: Vec<&[lv_core::gemma_embed::GemmaPart<'_>]> =
                parts.iter().map(|p| p.as_slice()).collect();
            let vecs = self.embedder.embed_batch_parts(
                &refs,
                lv_core::gemma_embed::EmbedMode::CanonicalFull,
                None,
            )?;
            for (id, v) in missing_ids.into_iter().zip(vecs) {
                self.anchor_cache.insert(id, v);
            }
            if self.pieces == Pieces::Head {
                self.embedder.unload_text_slot();
            }
        }
        Ok(())
    }
}

impl SemanticLocator for Gemma2Locator {
    fn mode(&self) -> &str {
        // Scores of the two are not alike: whatever is kept of them is kept apart by this name.
        match self.pieces {
            Pieces::Head => "gemma2-dense-bank-neutral",
            Pieces::Tokens(_) => "gemma2-tokens-bank-neutral",
        }
    }

    fn device(&self) -> String {
        self.device_label.clone()
    }

    fn locate(&mut self, rgb: &Rgb, labels: &[LabelPrompt]) -> Result<Vec<SemanticPoint>> {
        if let Pieces::Tokens(most) = self.pieces {
            return self.locate_by_tokens(rgb, labels, most);
        }
        self.warm_labels(labels)?;
        let gemma_rgb = lv_core::gemma_vision::RgbImage::new(
            rgb.width as usize,
            rgb.height as usize,
            rgb.data.clone(),
        )?;
        let tower_opt = self.embedder.vision_tower_arc()?;
        let (heats, _, _) = if let Some(tower) = tower_opt {
            let prep = if self.max_patches == lv_core::gemma_vision::SIM_DENSE_PATCHES {
                lv_core::gemma_vision::preprocess_dense_sim(&gemma_rgb)?
            } else {
                lv_core::gemma_vision::preprocess_dense(&gemma_rgb, self.max_patches)?
            };
            let (ph, pw) = prep.grid;
            let mut label_entries = Vec::with_capacity(labels.len());
            let mut sizes = Vec::with_capacity(labels.len());
            let mut cohesions = Vec::with_capacity(labels.len());
            for lp in labels {
                let emb = self.anchor_cache[&lp.id].clone();
                label_entries.push((lp.id.clone(), emb, None));
                sizes.push(lp.prompts.len().max(1));
                cohesions.push(0.0f32);
            }
            let lv_texts = LabelTexts {
                labels: label_entries,
                background: self.background.clone(),
            };
            let lv_cfg = lv_spatial::locate::LocateCfg {
                scoring: lv_spatial::locate::LocateScoring::BankNeutral,
                max_patches: self.max_patches,
                double_center: true,
                ..lv_spatial::locate::LocateCfg::default()
            };
            let h = if let Some(pcfg) = lv_spatial::perforate::resolve_perforation(
                self.perforation,
                tower.device().is_cpu(),
                ph * pw,
            ) {
                lv_spatial::perforate::perforated_gemma_heats_with_bank(
                    &tower,
                    &self.head,
                    rgb,
                    &prep,
                    &lv_texts,
                    &lv_cfg,
                    &pcfg,
                    &self.budget,
                    lv_cfg.logit_scale,
                    lv_cfg.logit_bias,
                    &sizes,
                    &cohesions,
                    0.5,
                )?
                .0
            } else {
                let tap = tower.forward_dense_tap(&prep, false, None)?;
                let out = self.head.forward_masked(&tap.h_tap, prep.grid, &[])?;
                let dim = out.pooled_768.len();
                let dense: Vec<Vec<f32>> = (0..(ph * pw))
                    .map(|c| out.patch_embeds[c * dim..(c + 1) * dim].to_vec())
                    .collect();
                lv_spatial::locate::label_heats_bank_neutral(
                    &dense,
                    pw as u32,
                    ph as u32,
                    &lv_texts,
                    &sizes,
                    &cohesions,
                    0.5,
                )
            };
            (h, pw, ph)
        } else {
            let dgrid = self.embedder.encode_vision_dense_fast(
                &gemma_rgb,
                self.max_patches,
                &self.head,
                None,
            )?;
            let (ph, pw) = dgrid.grid;
            let dim = dgrid.pooled_768.len();
            let dense: Vec<Vec<f32>> = (0..(ph * pw))
                .map(|c| dgrid.patch_embeds[c * dim..(c + 1) * dim].to_vec())
                .collect();
            let mut label_entries = Vec::with_capacity(labels.len());
            let mut sizes = Vec::with_capacity(labels.len());
            let mut cohesions = Vec::with_capacity(labels.len());
            for lp in labels {
                let emb = self.anchor_cache[&lp.id].clone();
                label_entries.push((lp.id.clone(), emb, None));
                sizes.push(lp.prompts.len().max(1));
                cohesions.push(0.0f32);
            }
            let lv_texts = LabelTexts {
                labels: label_entries,
                background: self.background.clone(),
            };
            let h = lv_spatial::locate::label_heats_bank_neutral(
                &dense,
                pw as u32,
                ph as u32,
                &lv_texts,
                &sizes,
                &cohesions,
                0.5,
            );
            (h, pw, ph)
        };
        Ok(points_with_presence(rgb.width, rgb.height, heats))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_peak_cell_becomes_the_point_and_the_box() {
        let mut values = vec![0.1f32; 8 * 4];
        values[1 * 8 + 5] = 0.9;
        values[1 * 8 + 6] = 0.6;
        let a = Heat { cols: 8, rows: 4, values };
        let b = Heat { cols: 8, rows: 4, values: vec![0.2; 32] };
        let pts = points_from_heat(320, 160, vec![("iron".into(), a), ("stone".into(), b)]);
        assert_eq!(pts[0].label, "iron");
        let p = &pts[0];
        assert!(p.px > 220.0 && p.px < 240.0, "{}", p.px);
        assert!((p.py - 60.0).abs() < 1e-3);
        assert!((p.score - 0.9).abs() < 1e-5);
    }

    fn eyes(pieces: Pieces) -> Gemma2Locator {
        use premium_discount_distill::heads::{DensePatchHeadConfig, GemmaDensePatchHead};
        let head = GemmaDensePatchHead::synthetic_for_tests(DensePatchHeadConfig::default(), 55, &candle_core::Device::Cpu).unwrap();
        let mut eyes = Gemma2Locator::new(Arc::new(lv_core::gemma_embed::GemmaEmbedder::deterministic_for_tests(20260501)), Arc::new(head), "cpu");
        eyes.pieces = pieces;
        eyes
    }

    fn picture(width: u32, height: u32) -> Rgb {
        Rgb::new(width, height, (0..width * height).flat_map(|i| [(i % width) as u8, (i / width) as u8, (i * 7 % 251) as u8]).collect())
    }

    fn name(id: &str) -> LabelPrompt {
        LabelPrompt { id: id.into(), prompts: vec![id.into()], negatives: Vec::new() }
    }

    #[test]
    fn a_tall_picture_keeps_its_shape_with_the_encoders_own_pieces() {
        let tall = eyes(Pieces::Tokens(60)).locate(&picture(120, 480), &[name("close")]).unwrap();
        assert!(tall[0].heat.rows > tall[0].heat.cols, "{} x {}", tall[0].heat.cols, tall[0].heat.rows);
    }

    #[test]
    fn on_a_screen_the_answer_is_the_middle_of_something_that_is_drawn() {
        let mut data = vec![250u8; 640 * 400 * 3];
        for (x0, y0) in [(40usize, 40usize), (400, 300)] {
            for y in y0..y0 + 30 {
                data[3 * (y * 640 + x0)..3 * (y * 640 + x0 + 80)].fill(20);
            }
        }
        let mut eyes = eyes(Pieces::Tokens(60));
        let found = eyes.on_screen(&Rgb::new(640, 400, data), "save", 60).unwrap().unwrap();
        let near = |x: f32, y: f32| (found.x - x).abs() < 0.01 && (found.y - y).abs() < 0.01;
        assert!(found.thing.is_some() && (near(80.0 / 640.0, 55.0 / 400.0) || near(440.0 / 640.0, 315.0 / 400.0)), "{} {}", found.x, found.y);
        let again = eyes.on_screen(&eyes.looked_at.as_ref().unwrap().picture.clone(), "save", 60).unwrap().unwrap();
        assert_eq!(again, found, "the picture it remembers gives the same answer");
        let blank = eyes.on_screen(&Rgb::new(640, 400, vec![250; 640 * 400 * 3]), "save", 60).unwrap();
        assert!(blank.is_none_or(|point| point.thing.is_none()));
    }

    #[test]
    fn what_is_close_to_every_sentence_is_taken_away_from_a_name() {
        let mut eyes = eyes(Pieces::Tokens(60));
        let usual = eyes.usual().unwrap().to_vec();
        let length = usual.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!(length > 0.0 && length < 1.0, "the mean of different sentences is shorter than each of them: {length}");
        let ordinary: Vec<String> = serde_json::from_str(ORDINARY).unwrap();
        assert!(ordinary.len() > 100 && ordinary.iter().collect::<std::collections::HashSet<_>>().len() == ordinary.len());
    }

    #[test]
    fn scores_of_the_two_eyes_are_kept_apart() {
        assert_ne!(eyes(Pieces::Head).mode(), eyes(Pieces::Tokens(ROBOT_TOKENS)).mode());
        assert_eq!(eyes(Pieces::Tokens(ROBOT_TOKENS)).locate(&picture(96, 64), &[name("tree"), name("log")]).unwrap().len(), 2);
    }

    fn unit(v: &[f32]) -> Vec<f32> {
        let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.iter().map(|x| x / n).collect()
    }

    fn dense() -> (crate::ml_bridge::DenseEmbedding, LabelTexts) {
        let parcel = unit(&[1.0, 0.0, 0.0]);
        let grass = unit(&[0.0, 1.0, 0.0]);
        let log = unit(&[0.0, 0.0, 1.0]);
        let near_grass = unit(&[0.10, 1.0, 0.12]);
        let d = crate::ml_bridge::DenseEmbedding {
            grid_h: 2,
            grid_w: 2,
            vectors: vec![unit(&[1.0, 0.3, 0.1]), near_grass.clone(), near_grass.clone(), near_grass],
            attention: vec![0.25; 4],
            pooled: unit(&[0.4, 1.0, 0.1]),
        };
        let texts = LabelTexts { labels: vec![("parcel".into(), parcel, None), ("log".into(), log, None)], background: vec![grass] };
        (d, texts)
    }

    #[test]
    fn the_contrast_scoring_gives_grass_to_the_background_class() {
        let (d, texts) = dense();
        let cfg = LocateCfg { scoring: LocateScoring::Contrast, background: vec!["green grass".into()], ..LocateCfg::default() };
        let heats = label_heats(&d, &texts, &cfg, 100.0, -10.0);
        let parcel = &heats[0].1.values;
        assert!(parcel[0] > 0.99, "the parcel patch is the parcel's: {parcel:?}");
        assert!(parcel[1] < 0.01 && heats[1].1.values[1] < 0.01, "a grass patch belongs to the grass class");
        let nobg = LabelTexts { background: Vec::new(), ..texts.clone() };
        let forced = label_heats(&d, &nobg, &cfg, 100.0, -10.0);
        assert!(forced[0].1.values[1] + forced[1].1.values[1] > 0.99);
        let want = 1.0 / (1.0 + (-(100.0 * dot(&d.pooled, &texts.labels[0].1) - 10.0)).exp());
        assert!((heats[0].2 - want).abs() < 1e-6);
    }

    #[test]
    fn the_pair_probability_scoring_is_the_old_heat_and_z_scores_standardise() {
        let (d, texts) = dense();
        let old = label_heats(&d, &texts, &LocateCfg::default(), 100.0, -10.0);
        let want = 1.0 / (1.0 + (-(100.0 * dot(&d.vectors[0], &texts.labels[0].1) - 10.0)).exp());
        assert!((old[0].1.values[0] - want).abs() < 1e-6);
        let z = label_heats(&d, &texts, &LocateCfg { scoring: LocateScoring::ZScore, ..LocateCfg::default() }, 100.0, -10.0);
        let v = &z[0].1.values;
        assert!(v.iter().sum::<f32>().abs() < 1e-4 && v[0] > 1.5, "{v:?}");
    }

    #[test]
    fn a_mode_name_gives_back_its_settings() {
        let bg = vec!["green grass".to_string()];
        let tpl = vec!["a photo of {}.".to_string()];
        for cfg in [
            LocateCfg::default(),
            LocateCfg { scoring: LocateScoring::Contrast, background: bg.clone(), ..LocateCfg::default() },
            LocateCfg { scoring: LocateScoring::Contrast, background: bg.clone(), templates: tpl.clone(), ..LocateCfg::default() },
            LocateCfg { scoring: LocateScoring::ZScore, ..LocateCfg::default() },
            LocateCfg { scoring: LocateScoring::Contrast, background: bg.clone(), grid: DenseGrid::pyramid(), ..LocateCfg::default() },
            LocateCfg { scoring: LocateScoring::Contrast, background: bg.clone(), grid: DenseGrid::pyramid(), perforated: Some(crate::vision_compat::perforate::PerforatedCfg::default()), ..LocateCfg::default() },
            LocateCfg { grid: DenseGrid::pyramid(), perforated: Some(crate::vision_compat::perforate::PerforatedCfg { pattern: crate::vision_compat::perforate::PerfPattern::Checker, expand: None }), ..LocateCfg::default() },
        ] {
            assert_eq!(LocateCfg::from_mode(&cfg.mode(), &bg, &tpl), Some(cfg.clone()), "{}", cfg.mode());
        }
        assert_eq!(
            LocateCfg { grid: DenseGrid::pyramid(), perforated: Some(crate::vision_compat::perforate::PerforatedCfg::default()), ..LocateCfg::default() }.mode(),
            "siglip2-dense+pyr+perf",
            "a perforated pass is calibrated on its own"
        );
        assert_eq!(LocateCfg::from_mode("stand-in(siglip2-like)", &bg, &tpl), None);
        assert_eq!(LocateCfg::from_mode("siglip2-dense+what", &bg, &tpl), None);
        assert_eq!(LocateCfg { grid: DenseGrid::pyramid(), ..LocateCfg::default() }.mode(), "siglip2-dense+pyr", "a pyramid grid is calibrated on its own");
        // The vision tower's load (a quantization plan, the fused projection) is part of the locator's mode, not a setting.
        let plain = LocateCfg::from_mode("siglip2-dense+bg+pyr", &bg, &tpl);
        assert!(plain.is_some());
        assert_eq!(LocateCfg::from_mode("siglip2-dense+bg+pyr+q-pyr", &bg, &tpl), plain);
        assert_eq!(LocateCfg::from_mode("siglip2-dense+bg+pyr+q-custom-0a1b2c3d+fqkv", &bg, &tpl), plain);
        assert_eq!(apply_template("a photo of {}.", "a log"), "a photo of a log.");
    }
}
