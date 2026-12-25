//! 텍스트 백본 선형층의 양자화 (원본 BF16 → F32(정확) → 한 번만 양자화. 이미 양자화된 가중치를 다시 깎지 않는다).
//!
//! 양자화하지 않는 것 (F32 그대로, 정밀 누산): 모든 RMSNorm, `layer_scalar`, 출력 투영 `language_model.embedding_projection`
//! (512 → 768, 768차원 계약의 관문), PLE 전역 투영 `ple.per_layer_model_projection`, 입력 임베딩 표(파일 매핑).
//! 양자화 대상은 24개 층의 투영 9종(q, k, v, o, gate, up, down, ple_gate, ple_proj)뿐이다.
//!
//! 어느 층·투영을 몇 비트로 할지는 `QuantRecipe`가 정한다. 기본은 끔(Off). 배치는 실측(examples/quant_probe.rs)으로 정했다:
//! README 16절의 민감도 표와 결정 근거를 볼 것.

use candle_core::quantized::{ggml_file::qtensor_from_ggml, GgmlDType, QMatMul, QTensor};
use candle_core::{DType, Device, Module, Result, Tensor};
use candle_nn::{Linear, VarBuilder};
use premium_discount_cpu_kernels::{Blocking, PackedBF16W, PackedQ8W};
use premium_discount_quant::kquant::{encode as kquant_encode, Format as KQuantFormat};

use crate::qcache::QCache;

/// 양자화 인코더 백엔드 선택.
/// - `CandleFast`: candle 내장 고속 양자화 (`QTensor::quantize`, 기본값).
/// - `KQuantWeightedLs`: `premium-discount-quant::kquant` 중요도 가중 최소제곱(`w = rms + |x|`) 블록 인코더.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuantEncoder {
    #[default]
    CandleFast,
    KQuantWeightedLs,
}

/// 선형층 하나: 캐시에 그 레시피로 이미 양자화한 텐서가 있으면 그것을, 없으면 원본(BF16 → F32)에서 한 번 양자화한다.
/// `vb`의 `weight`를 `shape`(출력, 입력)로 읽는다. 캐시를 쓰면 원본 가중치는 읽지 않는다 (최대 메모리가 낮다).
pub fn load_lin(
    vb: &VarBuilder,
    shape: (usize, usize),
    bits: Option<Bits>,
    kernel: Kernel,
    cache: &mut Option<&mut QCache>,
    key: String,
) -> Result<Lin> {
    load_lin_with_encoder(vb, shape, bits, kernel, QuantEncoder::CandleFast, cache, key)
}

/// 지정한 `QuantEncoder`로 선형층 하나를 로드·양자화한다.
pub fn load_lin_with_encoder(
    vb: &VarBuilder,
    shape: (usize, usize),
    bits: Option<Bits>,
    kernel: Kernel,
    encoder: QuantEncoder,
    cache: &mut Option<&mut QCache>,
    key: String,
) -> Result<Lin> {
    if let (Some(b), Some(c)) = (bits, cache.as_deref_mut()) {
        if let Some(q) = c.take(&key, b.ggml(), &[shape.0, shape.1]) {
            return Lin::from_qtensor(q, kernel);
        }
    }
    Lin::new_with_encoder(vb.get(shape, "weight")?, bits, kernel, encoder)
}

/// 비전·오디오 타워별 독립 양자화 계획 (타워별 F32 보존 층 + 그룹별 비트 오버라이드 + 인코더 선택).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TowerQuantPlan {
    pub default_bits: Option<Bits>,
    pub keep_f32_layers: Vec<usize>,
    /// 선형층 키 접미사(예: `"q_proj"`, `"gate_proj"`, `"ffw_layer_1"`)별 비트 오버라이드
    pub group_overrides: Vec<(String, Bits)>,
    pub encoder: QuantEncoder,
}

impl TowerQuantPlan {
    pub fn off() -> Self {
        Self::default()
    }

    pub fn vision_q8_0() -> Self {
        Self {
            default_bits: Some(Bits::Q8_0),
            keep_f32_layers: vec![0],
            group_overrides: Vec::new(),
            encoder: QuantEncoder::CandleFast,
        }
    }

    /// 비전 타워 계층형 피라미드 양자화: 층 0 F32, 어텐션 Q8_0, MLP down Q6K, MLP gate/up Q4K (weighted-LS).
    pub fn vision_tiered() -> Self {
        Self {
            default_bits: Some(Bits::Q6K),
            keep_f32_layers: vec![0],
            group_overrides: vec![
                ("q_proj".into(), Bits::Q8_0),
                ("k_proj".into(), Bits::Q8_0),
                ("v_proj".into(), Bits::Q8_0),
                ("o_proj".into(), Bits::Q8_0),
                ("gate_proj".into(), Bits::Q4K),
                ("up_proj".into(), Bits::Q4K),
                ("down_proj".into(), Bits::Q6K),
            ],
            encoder: QuantEncoder::KQuantWeightedLs,
        }
    }

    pub fn audio_q8_0() -> Self {
        Self {
            default_bits: Some(Bits::Q8_0),
            keep_f32_layers: vec![8],
            group_overrides: Vec::new(),
            encoder: QuantEncoder::CandleFast,
        }
    }

    /// 오디오 Conformer 타워 계층형 양자화: 층 8 F32, 어텐션·LightConv Q8_0, FFN Q6K (weighted-LS).
    pub fn audio_tiered() -> Self {
        Self {
            default_bits: Some(Bits::Q6K),
            keep_f32_layers: vec![8],
            group_overrides: vec![
                ("q_proj".into(), Bits::Q8_0),
                ("k_proj".into(), Bits::Q8_0),
                ("v_proj".into(), Bits::Q8_0),
                ("post".into(), Bits::Q8_0),
                ("linear_start".into(), Bits::Q8_0),
                ("linear_end".into(), Bits::Q8_0),
                ("ffw_layer_1".into(), Bits::Q5K),
                ("ffw_layer_2".into(), Bits::Q6K),
            ],
            encoder: QuantEncoder::KQuantWeightedLs,
        }
    }

    pub fn is_off(&self) -> bool {
        self.default_bits.is_none() && self.group_overrides.is_empty()
    }

    pub fn bits_for(&self, layer: usize, key: &str) -> Option<Bits> {
        if self.keep_f32_layers.contains(&layer) {
            return None;
        }
        for (suffix, bits) in &self.group_overrides {
            if key == suffix.as_str() || key.ends_with(&format!(".{suffix}")) {
                return Some(*bits);
            }
        }
        self.default_bits
    }

    pub fn recipe_key(&self, component: &str) -> Option<String> {
        if self.is_off() {
            return None;
        }
        if self.group_overrides.is_empty() && self.encoder == QuantEncoder::CandleFast {
            if let Some(b) = self.default_bits {
                return Some(format!("eg2_{component}_{}_v1", b.name()));
            }
        }
        if self.encoder == QuantEncoder::KQuantWeightedLs && !self.group_overrides.is_empty() {
            return Some(format!("eg2_{component}_tiered_v1"));
        }
        use sha2::Digest;
        let digest = sha2::Sha256::digest(format!("{self:?}").as_bytes());
        Some(format!(
            "eg2_{component}_custom-{}_v1",
            digest.iter().take(4).map(|b| format!("{b:02x}")).collect::<String>()
        ))
    }
}

/// 비전·오디오 타워의 양자화: 인코더 층의 선형층만 한 비트 또는 그룹별 계획대로 양자화
/// (관문 투영·패치·위치·합성곱·정규화·클립 경계는 F32)
pub struct TowerQuant<'a> {
    pub bits: Option<Bits>,
    pub kernel: Kernel,
    pub cache: Option<&'a mut QCache>,
    /// 이 층들은 F32로 둔다 (실측으로 민감한 층)
    pub keep_f32: Vec<usize>,
    pub group_overrides: Vec<(String, Bits)>,
    pub encoder: QuantEncoder,
}

impl<'a> TowerQuant<'a> {
    pub fn off() -> Self {
        Self {
            bits: None,
            kernel: Kernel::default(),
            cache: None,
            keep_f32: Vec::new(),
            group_overrides: Vec::new(),
            encoder: QuantEncoder::CandleFast,
        }
    }

    pub fn from_plan(plan: &TowerQuantPlan, kernel: Kernel, cache: Option<&'a mut QCache>) -> Self {
        Self {
            bits: plan.default_bits,
            kernel,
            cache,
            keep_f32: plan.keep_f32_layers.clone(),
            group_overrides: plan.group_overrides.clone(),
            encoder: plan.encoder,
        }
    }

    /// 실측으로 정한, F32로 두는 층 ("vision" | "audio"). README 17절의 층별 민감도 표를 볼 것.
    /// 그 층 하나만 Q8_0으로 내렸을 때 토큰 최소 코사인: 비전 층 0이 0.999584로 가장 낮고(나머지 0.99973~0.99996),
    /// 오디오 층 8이 0.998776으로 다른 층(0.99982 이상)보다 한 자릿수 크다. 이 둘만 F32로 둔다.
    pub fn default_keep(tower: &str) -> Vec<usize> {
        match tower {
            "vision" => vec![0],
            "audio" => vec![8],
            _ => Vec::new(),
        }
    }

    /// `layer`번 층의 선형층 하나
    pub fn lin(&mut self, vb: &VarBuilder, layer: usize, shape: (usize, usize), key: String) -> Result<Lin> {
        let bits = if self.keep_f32.contains(&layer) {
            None
        } else {
            self.group_overrides
                .iter()
                .find(|(suffix, _)| key == suffix.as_str() || key.ends_with(&format!(".{suffix}")))
                .map(|(_, b)| *b)
                .or(self.bits)
        };
        load_lin_with_encoder(vb, shape, bits, self.kernel, self.encoder, &mut self.cache, key)
    }
}

/// 층 하나 안의 투영
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Proj {
    Q,
    K,
    V,
    O,
    Gate,
    Up,
    Down,
    PleGate,
    PleProj,
}

impl Proj {
    pub const ALL: [Proj; 9] = [Proj::Q, Proj::K, Proj::V, Proj::O, Proj::Gate, Proj::Up, Proj::Down, Proj::PleGate, Proj::PleProj];

    /// 실측에서 묶어 보는 단위
    pub fn group(self) -> ProjGroup {
        match self {
            Proj::Q | Proj::K | Proj::V | Proj::O => ProjGroup::Attn,
            Proj::Gate | Proj::Up => ProjGroup::MlpIn,
            Proj::Down => ProjGroup::MlpOut,
            Proj::PleGate | Proj::PleProj => ProjGroup::Ple,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjGroup {
    Attn,
    MlpIn,
    MlpOut,
    Ple,
}

impl ProjGroup {
    pub const ALL: [ProjGroup; 4] = [ProjGroup::Attn, ProjGroup::MlpIn, ProjGroup::MlpOut, ProjGroup::Ple];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "attn" => Some(Self::Attn),
            "mlp_in" => Some(Self::MlpIn),
            "mlp_out" | "down" => Some(Self::MlpOut),
            "ple" => Some(Self::Ple),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Attn => "attn",
            Self::MlpIn => "mlp_in",
            Self::MlpOut => "mlp_out",
            Self::Ple => "ple",
        }
    }
}

/// 쓰는 자료형 (가중치 하나당 비트: Q8_0 8.5, Q6_K 6.5625, Q5_K 5.5, Q4_K 4.5)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bits {
    Q4K,
    Q5K,
    Q6K,
    Q8_0,
}

impl Bits {
    pub fn ggml(self) -> GgmlDType {
        match self {
            Self::Q8_0 => GgmlDType::Q8_0,
            Self::Q6K => GgmlDType::Q6K,
            Self::Q5K => GgmlDType::Q5K,
            Self::Q4K => GgmlDType::Q4K,
        }
    }

    pub fn kquant_format(self) -> KQuantFormat {
        match self {
            Self::Q8_0 => KQuantFormat::Q8_0,
            Self::Q6K => KQuantFormat::Q6K,
            Self::Q5K => KQuantFormat::Q5K,
            Self::Q4K => KQuantFormat::Q4K,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "q8_0" | "q8" => Some(Self::Q8_0),
            "q6k" | "q6_k" => Some(Self::Q6K),
            "q5k" | "q5_k" => Some(Self::Q5K),
            "q4k" | "q4_k" => Some(Self::Q4K),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Q8_0 => "q8_0",
            Self::Q6K => "q6k",
            Self::Q5K => "q5k",
            Self::Q4K => "q4k",
        }
    }

    /// Average storage bits per weight in GGML blocks.
    pub const fn avg_bpw(self) -> f64 {
        match self {
            Self::Q4K => 4.5,
            Self::Q5K => 5.5,
            Self::Q6K => 6.5625,
            Self::Q8_0 => 8.5,
        }
    }

    /// Monotone relative quantization MSE proxy per bit width (calibrated to K-quant noise scaling).
    pub const fn quant_noise_factor(self) -> f64 {
        match self {
            Self::Q4K => 1.0,
            Self::Q5K => 0.34,
            Self::Q6K => 0.11,
            Self::Q8_0 => 0.018,
        }
    }

    /// Approximate byte size for `num_params` weights under this K-quant format.
    pub fn bytes_for(self, num_params: u64) -> u64 {
        ((num_params as f64) * (self.avg_bpw() / 8.0)).ceil() as u64
    }
}

/// 층·투영별 자료형을 정하는 규칙
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum QuantRecipe {
    /// 양자화하지 않는다 (F32). 기본값
    #[default]
    Off,
    /// 모든 층의 이 묶음들을 한 자료형으로 (실측용)
    Uniform { groups: Vec<ProjGroup>, bits: Bits },
    /// 이 층들의 이 묶음들만 (층별 민감도 실측용)
    Only { layers: Vec<usize>, groups: Vec<ProjGroup>, bits: Bits },
    /// 층·묶음별 표 (실측으로 정한 배치). 표에 없으면 F32
    Table(Vec<(usize, ProjGroup, Bits)>),
}

impl QuantRecipe {
    /// 4계층 텍스트 백본 피라미드 양자화 레시피:
    /// - Tier 2 (Q8_0): 첫 층(0) + 전역 어텐션 층(5, 11, 17, 23) 전 투영 + 전 층 PLE 블록
    /// - Tier 3 (Q6_K): 나머지 슬라이딩 층의 어텐션(`q,k,v,o`) 및 MLP `down`
    /// - Tier 4 (Q4_K): 나머지 슬라이딩 층의 MLP `gate, up`
    pub fn tiered_text_pyramid() -> Self {
        const FULL_OR_FIRST: [usize; 5] = [0, 5, 11, 17, 23];
        let mut rows = Vec::with_capacity(24 * 4);
        for layer in 0..24usize {
            if FULL_OR_FIRST.contains(&layer) {
                for g in ProjGroup::ALL {
                    rows.push((layer, g, Bits::Q8_0));
                }
            } else {
                rows.push((layer, ProjGroup::Ple, Bits::Q8_0));
                rows.push((layer, ProjGroup::Attn, Bits::Q6K));
                rows.push((layer, ProjGroup::MlpOut, Bits::Q6K));
                rows.push((layer, ProjGroup::MlpIn, Bits::Q4K));
            }
        }
        Self::Table(rows)
    }

    pub fn bits(&self, layer: usize, proj: Proj) -> Option<Bits> {
        let g = proj.group();
        match self {
            Self::Off => None,
            Self::Uniform { groups, bits } => groups.contains(&g).then_some(*bits),
            Self::Only { layers, groups, bits } => (layers.contains(&layer) && groups.contains(&g)).then_some(*bits),
            Self::Table(rows) => rows.iter().find(|(l, gr, _)| *l == layer && *gr == g).map(|(_, _, b)| *b),
        }
    }

    /// 캐시 지문에 넣는 레시피 이름 (`recipe_key`). 끔이면 None.
    /// 같은 이름이면 같은 텐서를 같은 비트로 양자화한다는 뜻이다. 양자화 코드가 바뀌면 `qcache::FORMAT`을 올린다.
    pub fn key(&self, component: &str) -> Option<String> {
        if self.is_off() {
            return None;
        }
        if *self == Self::tiered_text_pyramid() {
            return Some(format!("eg2_{component}_tiered_v1"));
        }
        if let Self::Uniform { groups, bits } = self {
            if ProjGroup::ALL.iter().all(|g| groups.contains(g)) {
                return Some(format!("eg2_{component}_{}_v1", bits.name()));
            }
        }
        use sha2::Digest;
        let digest = sha2::Sha256::digest(format!("{self:?}").as_bytes());
        Some(format!("eg2_{component}_custom-{}_v1", digest.iter().take(4).map(|b| format!("{b:02x}")).collect::<String>()))
    }

    /// 텍스트 캐시 지문의 이름: 레시피와 **인코더**. 같은 레시피라도 인코더가 다르면 비트가 다르다 (premium-discount 의 피라미드는
    /// `KQuantWeightedLs`, logis-center 의 피라미드는 `CandleFast`). 모델 폴더를 함께 쓰므로 이름이 같으면 한 앱이 다른 앱의 결과를
    /// 조용히 읽는다. 예전 이름 `eg2_text_tiered_v1` 은 어느 인코더인지 알 수 없어 더 쓰지 않는다.
    pub fn cache_key(&self, component: &str, encoder: QuantEncoder) -> Option<String> {
        let key = self.key(component)?;
        let base = key.trim_end_matches("_v1");
        Some(match encoder {
            QuantEncoder::KQuantWeightedLs => format!("{base}-wls_v1"),
            QuantEncoder::CandleFast if *self == Self::tiered_text_pyramid() => format!("{base}-fast_v1"),
            QuantEncoder::CandleFast => key,
        })
    }

    pub fn is_off(&self) -> bool {
        match self {
            Self::Off => true,
            Self::Table(rows) => rows.is_empty(),
            _ => false,
        }
    }
}

/// 앱 설정 `quant`: 텍스트 백본을 양자화할지
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuantSetting {
    /// 모바일(android, ios)은 Q8_0, 데스크톱은 F32 (기본값)
    #[default]
    Auto,
    Off,
    /// 층 투영 9종 전부 Q8_0 (실측: 참조 대비 최소 코사인 0.9999, 층 가중치 520MB → 138MB)
    Q8_0,
    /// 계층형 피라미드 양자화 (Q8_0 + Q6_K + Q4_K, `KQuantWeightedLs`)
    Tiered,
}

impl QuantSetting {
    pub fn parse(value: &str) -> std::result::Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "off" | "f32" | "none" => Ok(Self::Off),
            "q8_0" | "q8" => Ok(Self::Q8_0),
            "tiered" | "pyramid" => Ok(Self::Tiered),
            other => Err(format!("quant 값 '{other}'를 알 수 없습니다 (auto, off, q8_0, tiered)")),
        }
    }

    /// 비전·오디오 타워 인코더 층의 비트 (텍스트와 같은 설정을 따른다)
    pub fn tower_bits(self, platform: &str) -> Option<Bits> {
        match self {
            Self::Tiered => Some(Bits::Q6K),
            _ => (!self.recipe(platform).is_off()).then_some(Bits::Q8_0),
        }
    }

    /// 이 설정에서 사용할 인코더
    pub fn encoder(self) -> QuantEncoder {
        match self {
            Self::Tiered => QuantEncoder::KQuantWeightedLs,
            _ => QuantEncoder::CandleFast,
        }
    }

    /// 비전 타워 전용 양자화 계획
    pub fn vision_plan(self, platform: &str) -> TowerQuantPlan {
        match self {
            Self::Tiered => TowerQuantPlan::vision_tiered(),
            _ if !self.recipe(platform).is_off() => TowerQuantPlan::vision_q8_0(),
            _ => TowerQuantPlan::off(),
        }
    }

    /// 오디오 타워 전용 양자화 계획
    pub fn audio_plan(self, platform: &str) -> TowerQuantPlan {
        match self {
            Self::Tiered => TowerQuantPlan::audio_tiered(),
            _ if !self.recipe(platform).is_off() => TowerQuantPlan::audio_q8_0(),
            _ => TowerQuantPlan::off(),
        }
    }

    /// 이 플랫폼(`commands::platform()`의 값)에서 쓸 레시피
    pub fn recipe(self, platform: &str) -> QuantRecipe {
        let q8 = || QuantRecipe::Uniform { groups: ProjGroup::ALL.to_vec(), bits: Bits::Q8_0 };
        match self {
            Self::Off => QuantRecipe::Off,
            Self::Q8_0 => q8(),
            Self::Tiered => QuantRecipe::tiered_text_pyramid(),
            Self::Auto if platform == "android" || platform == "ios" => q8(),
            Self::Auto => QuantRecipe::Off,
        }
    }
}

/// 지시서의 4계층 피라미드를 텍스트 백본에 옮긴 배치 (실측 전 초안: 실측 결과는 README 16절).
/// Tier 2(Q8_0): 첫 층(0)과 전역 어텐션 층(5, 11, 17, 23)의 모든 투영, 모든 층의 PLE 블록.
/// Tier 3(Q6_K): 나머지 층의 어텐션(q, k, v, o)과 MLP down. Tier 4(Q4_K): 나머지 층의 MLP gate·up.
/// Tier 1(F32): 정규화, layer_scalar, 출력 투영, PLE 전역 투영, 입력 임베딩 표 (애초에 양자화 대상이 아님).
/// 양자화한 가중치로 계산하는 방법
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kernel {
    /// 계산 직전에 층 하나씩 F32로 풀어(dequantize) F32 GEMM으로 누산한다. 보관은 양자화된 크기,
    /// 오차는 가중치 양자화뿐이다 (활성값은 F32 그대로). 기본값
    #[default]
    Dequant,
    /// candle의 양자화 행렬곱. 활성값도 8비트로 바꿔 내적한다 (오차가 더 크고, 이 모델의 CPU 실측에서는 6~9배 느렸다)
    Native,
    /// CPU 전용 `NR = 32` k-major 패킹 커널 (`PackedQ8W` / `PackedBF16W`, 활성값 F32 보존 + F32 FMA 누산).
    CpuPacked,
}

impl Kernel {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dequant" | "" => Some(Self::Dequant),
            "native" => Some(Self::Native),
            "packed" | "cpu_packed" | "cpu-packed" => Some(Self::CpuPacked),
            _ => None,
        }
    }

    pub fn for_device(device: &Device) -> Self {
        if device.is_cpu() {
            Self::CpuPacked
        } else {
            Self::Dequant
        }
    }
}

/// 선형층: F32 그대로이거나 양자화
pub enum Lin {
    Dense(Linear),
    /// candle 양자화 행렬곱 (Kernel::Native)
    Quant(QMatMul),
    /// 양자화해 보관하고 계산할 때 F32로 푼다 (Kernel::Dequant)
    Packed(QTensor),
    /// CPU `NR = 32` k-major 패킹 Q8_0 (F32 활성값 + F32 FMA 누산)
    CpuPackedQ8(PackedQ8W),
    /// CPU `NR = 32` k-major 패킹 BF16 (F32 활성값 + F32 FMA 누산)
    CpuPackedBf16(PackedBF16W),
}

fn cpu_packed_forward<F>(x: &Tensor, n_valid: usize, k: usize, matmul: F) -> Result<Tensor>
where
    F: FnOnce(&[f32], usize, &mut [f32]),
{
    let dims = x.dims();
    let last = *dims
        .last()
        .ok_or_else(|| candle_core::Error::Msg("cpu_packed_forward: empty input".into()))?;
    if last != k {
        return Err(candle_core::Error::ShapeMismatchBinaryOp {
            lhs: x.shape().clone(),
            rhs: candle_core::Shape::from((n_valid, k)),
            op: "cpu_packed_forward",
        });
    }
    let m: usize = dims[..dims.len() - 1].iter().product();
    let a = x
        .to_dtype(DType::F32)?
        .contiguous()?
        .flatten_all()?
        .to_vec1::<f32>()?;
    let mut out = vec![0.0f32; m * n_valid];
    matmul(&a, m, &mut out);
    let mut out_dims = dims.to_vec();
    *out_dims.last_mut().unwrap() = n_valid;
    Tensor::from_vec(out, out_dims, x.device())
}

impl Lin {
    /// `weight`(F32, 원본 BF16에서 정확히 바꾼 값)를 그대로 쓰거나 한 번 양자화한다
    pub fn new(weight: Tensor, bits: Option<Bits>, kernel: Kernel) -> Result<Self> {
        Self::new_with_encoder(weight, bits, kernel, QuantEncoder::CandleFast)
    }

    /// 지정한 `QuantEncoder`(`CandleFast` 또는 `KQuantWeightedLs`)로 가중치를 1회 양자화한다.
    pub fn new_with_encoder(
        weight: Tensor,
        bits: Option<Bits>,
        kernel: Kernel,
        encoder: QuantEncoder,
    ) -> Result<Self> {
        if kernel == Kernel::CpuPacked && weight.device().is_cpu() {
            if let &[n, k] = weight.dims() {
                let raw = weight
                    .to_dtype(DType::F32)?
                    .contiguous()?
                    .flatten_all()?
                    .to_vec1::<f32>()?;
                match bits {
                    None => return Ok(Self::CpuPackedBf16(PackedBF16W::pack_from_f32(&raw, n, k))),
                    Some(Bits::Q8_0) => return Ok(Self::CpuPackedQ8(PackedQ8W::pack_from_f32(&raw, n, k))),
                    Some(_) => {}
                }
            }
        }
        let Some(b) = bits else {
            return Ok(Self::Dense(Linear::new(weight, None)));
        };
        let qt = match encoder {
            QuantEncoder::CandleFast => QTensor::quantize(&weight, b.ggml())?,
            QuantEncoder::KQuantWeightedLs => {
                let dims = weight.dims().to_vec();
                let fmt = b.kquant_format();
                if dims.len() == 2 && dims[1].is_multiple_of(fmt.block_size()) {
                    let raw = weight
                        .to_dtype(DType::F32)?
                        .contiguous()?
                        .flatten_all()?
                        .to_vec1::<f32>()?;
                    let bytes = kquant_encode(&raw, dims[1], fmt, None)
                        .map_err(|e| candle_core::Error::Msg(format!("kquant encode failed: {e}")))?;
                    qtensor_from_ggml(b.ggml(), &bytes, dims, weight.device())?
                } else {
                    QTensor::quantize(&weight, b.ggml())?
                }
            }
        };
        Self::from_qtensor(qt, kernel)
    }

    /// 캐시에서 읽은(이미 한 번 양자화된) 텐서로 만든다. 다시 양자화하지 않는다.
    pub fn from_qtensor(q: QTensor, kernel: Kernel) -> Result<Self> {
        // On Vulkan (`candle@b90b12c`), `GpuQuant` runs Q8_0/Q4_0/Q4K/Q5K/Q6K directly in
        // DEVICE_LOCAL VRAM with exact F32 activations, so prefer QMatMul over full F32 dequantize.
        if q.device().is_vulkan() {
            return Ok(Self::Quant(QMatMul::from_qtensor(q)?));
        }
        match kernel {
            Kernel::Native => Ok(Self::Quant(QMatMul::from_qtensor(q)?)),
            Kernel::Dequant => Ok(Self::Packed(q)),
            Kernel::CpuPacked => {
                if q.device().is_cpu() && q.dtype() == GgmlDType::Q8_0 {
                    if let &[n, k] = q.shape().dims() {
                        let raw = q
                            .dequantize(&Device::Cpu)?
                            .to_dtype(DType::F32)?
                            .contiguous()?
                            .flatten_all()?
                            .to_vec1::<f32>()?;
                        return Ok(Self::CpuPackedQ8(PackedQ8W::pack_from_f32(&raw, n, k)));
                    }
                }
                Ok(Self::Packed(q))
            }
        }
    }

    /// 양자화된 가중치 (캐시에 쓸 때). F32/CPU-Packed 층이면 None
    pub fn qtensor(&self) -> Option<&QTensor> {
        match self {
            Self::Packed(q) => Some(q),
            Self::Quant(QMatMul::QTensor(q)) => Some(q),
            _ => None,
        }
    }

    /// 메모리에 있는 가중치 크기 (바이트)
    pub fn weight_bytes(&self) -> usize {
        match self {
            Self::Dense(l) => l.weight().elem_count() * 4,
            Self::Quant(QMatMul::QTensor(q)) => q.storage_size_in_bytes(),
            Self::Packed(q) => q.storage_size_in_bytes(),
            Self::Quant(QMatMul::Tensor(t)) => t.elem_count() * t.dtype().size_in_bytes(),
            Self::Quant(QMatMul::TensorF16(t)) => t.elem_count() * 2,
            Self::CpuPackedQ8(p) => p.ram_bytes(),
            Self::CpuPackedBf16(p) => p.ram_bytes(),
        }
    }

    /// 단일 라운딩 융합 W8A16 SwiGLU (`silu(x @ selfᵀ) * (x @ upᵀ)`).
    /// CUDA/ROCm 디코드(`M <= 8`)에서 두 가중치가 모두 Q8_0 `QTensor` 이면 `x` 를 1회만 읽고
    /// 중간 `[M, I]` 버퍼 없이 단일 커널로 계산한다. 그 외는 기존 경로로 폴백한다.
    pub fn fused_gate_up_silu(&self, up: &Self, x: &Tensor) -> Result<Tensor> {
        if (x.device().is_cuda() || x.device().is_rocm())
            && matches!(x.dtype(), candle_core::DType::F16 | candle_core::DType::BF16 | candle_core::DType::F32)
        {
            let k = *x.dims().last().unwrap_or(&0);
            let m = if k > 0 { x.elem_count() / k } else { 0 };
            if m > 0 && m <= 8 {
                if let (Some(gq), Some(uq)) = (self.qtensor(), up.qtensor()) {
                    if gq.dtype() == candle_core::quantized::GgmlDType::Q8_0
                        && uq.dtype() == candle_core::quantized::GgmlDType::Q8_0
                        && gq.device().same_device(x.device())
                        && uq.device().same_device(x.device())
                    {
                        return gq.fused_gate_up_silu(uq, x);
                    }
                }
            }
        }
        let gate = self.forward(x)?;
        let up_v = up.forward(x)?;
        if !gate.device().is_cpu()
            && crate::device::accel_op_ok(gate.device(), crate::device::AccelOp::DecoderOps)
        {
            candle_core::decoder_ops::silu_mul(&gate, &up_v).or_else(|_| &gate.silu()? * &up_v)
        } else {
            &gate.silu()? * &up_v
        }
    }
}

impl Module for Lin {
    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        match self {
            Self::Dense(l) => l.forward(x),
            Self::Quant(QMatMul::QTensor(q))
                if x.device().is_cuda() || x.device().is_metal() || x.device().is_rocm() =>
            {
                q.forward_exact(x)
            }
            Self::Quant(q) => q.forward(x),
            // On CUDA/Metal/ROCm, `forward_exact` runs exact weight-only matmul without materializing
            // a full F32 weight buffer every call (including Metal's native F32-activation Q8 kernel).
            Self::Packed(q)
                if x.device().is_cuda() || x.device().is_metal() || x.device().is_rocm() =>
            {
                q.forward_exact(x)
            }
            // 층 하나 분량(최대 2048 x 512 x 4 = 4MB)만 잠깐 F32로 풀었다가 버린다
            Self::Packed(q) => Linear::new(q.dequantize(x.device())?, None).forward(x),
            Self::CpuPackedQ8(p) => {
                let threads = rayon::current_num_threads().max(1);
                cpu_packed_forward(x, p.n_valid, p.k, |a, m, out| {
                    p.gemm(a, m, out, Blocking::default(), threads);
                })
            }
            Self::CpuPackedBf16(p) => {
                let threads = rayon::current_num_threads().max(1);
                cpu_packed_forward(x, p.n_valid, p.k, |a, m, out| {
                    p.gemm(a, m, out, Blocking::default(), threads);
                })
            }
        }
    }
}

/// Tensor metadata and diagonal Fisher sensitivity summary for `kmix` K-quant bit allocation.
#[derive(Debug, Clone, PartialEq)]
pub struct KmixTensorSpec {
    pub layer: usize,
    pub group: ProjGroup,
    pub num_params: u64,
    pub fisher_diag_sum: f64,
    pub is_attention: bool,
}

/// Constraints for `solve_kmix_kquant_knapsack`:
/// strictly K-quant candidates (`Q4_K..Q8_0`, zero i-quants) and protected attention floor.
#[derive(Debug, Clone, PartialEq)]
pub struct KmixConfig {
    pub target_avg_bpw: f64,
    pub attention_min_bits: Bits,
    pub budget_step_bytes: u64,
}

impl Default for KmixConfig {
    fn default() -> Self {
        Self {
            target_avg_bpw: 5.5,
            attention_min_bits: Bits::Q5K,
            budget_step_bytes: 0,
        }
    }
}

/// Optimal K-quant assignment produced by multiple-choice knapsack DP over diagonal Fisher sensitivity.
#[derive(Debug, Clone, PartialEq)]
pub struct KmixAllocation {
    pub recipe: QuantRecipe,
    pub avg_bpw: f64,
    pub total_bytes: u64,
    pub expected_kl_proxy: f64,
    pub per_tensor_bits: Vec<(usize, ProjGroup, Bits)>,
}

const KMIX_KQUANT_MENU: [Bits; 4] = [Bits::Q4K, Bits::Q5K, Bits::Q6K, Bits::Q8_0];

/// Solves a multiple-choice knapsack DP over `(layer, ProjGroup)` using ONLY K-quant candidates
/// (`Q4_K`, `Q5_K`, `Q6_K`, `Q8_0`), keeping attention layers at or above `cfg.attention_min_bits`
/// and minimizing `sum(fisher_diag_sum * bits.quant_noise_factor())` within the target byte budget.
pub fn solve_kmix_kquant_knapsack(specs: &[KmixTensorSpec], cfg: &KmixConfig) -> KmixAllocation {
    if specs.is_empty() {
        return KmixAllocation {
            recipe: QuantRecipe::Table(Vec::new()),
            avg_bpw: 0.0,
            total_bytes: 0,
            expected_kl_proxy: 0.0,
            per_tensor_bits: Vec::new(),
        };
    }

    let allowed_for = |spec: &KmixTensorSpec| -> Vec<Bits> {
        let min_b = if spec.is_attention || spec.group == ProjGroup::Attn {
            cfg.attention_min_bits
        } else {
            Bits::Q4K
        };
        let mut opts: Vec<Bits> = KMIX_KQUANT_MENU.iter().copied().filter(|&b| b >= min_b).collect();
        if opts.is_empty() {
            opts.push(Bits::Q8_0);
        }
        opts
    };

    let total_params: u64 = specs.iter().map(|s| s.num_params.max(1)).sum();
    let min_bytes: u64 = specs
        .iter()
        .map(|s| allowed_for(s)[0].bytes_for(s.num_params))
        .sum();
    let max_bytes: u64 = specs.iter().map(|s| Bits::Q8_0.bytes_for(s.num_params)).sum();
    let target_bytes = (((total_params as f64) * (cfg.target_avg_bpw / 8.0)).round() as u64).clamp(min_bytes, max_bytes);

    let step = if cfg.budget_step_bytes > 0 {
        cfg.budget_step_bytes
    } else {
        ((max_bytes.saturating_sub(min_bytes)) / 1024).max(1)
    };
    let cap_units = (((target_bytes.saturating_sub(min_bytes)) + step - 1) / step).min(2048) as usize;

    let mut dp = vec![f64::INFINITY; cap_units + 1];
    dp[0] = 0.0;
    let mut choice_table: Vec<Vec<(usize, usize)>> = Vec::with_capacity(specs.len());

    for spec in specs {
        let opts = allowed_for(spec);
        let floor_bits = opts[0];
        let floor_b = floor_bits.bytes_for(spec.num_params);
        let mut next_dp = vec![f64::INFINITY; cap_units + 1];
        let mut row_choices = vec![(0usize, 0usize); cap_units + 1];
        let fisher = spec.fisher_diag_sum.max(0.0);

        for prev_u in 0..=cap_units {
            if !dp[prev_u].is_finite() {
                continue;
            }
            for (opt_idx, &bits) in opts.iter().enumerate() {
                let extra_b = bits.bytes_for(spec.num_params).saturating_sub(floor_b);
                let du = ((extra_b + step - 1) / step) as usize;
                let nu = prev_u + du;
                if nu <= cap_units {
                    let cand_cost = dp[prev_u] + fisher * bits.quant_noise_factor();
                    if cand_cost < next_dp[nu] {
                        next_dp[nu] = cand_cost;
                        row_choices[nu] = (prev_u, opt_idx);
                    }
                }
            }
        }
        dp = next_dp;
        choice_table.push(row_choices);
    }

    let mut best_u = 0usize;
    let mut best_cost = f64::INFINITY;
    for (u, &cost) in dp.iter().enumerate() {
        if cost < best_cost {
            best_cost = cost;
            best_u = u;
        }
    }

    let mut chosen_bits = vec![Bits::Q5K; specs.len()];
    let mut cur_u = best_u;
    for idx in (0..specs.len()).rev() {
        let opts = allowed_for(&specs[idx]);
        let (prev_u, opt_idx) = choice_table[idx][cur_u];
        chosen_bits[idx] = opts[opt_idx.min(opts.len() - 1)];
        cur_u = prev_u;
    }

    let mut total_bytes = 0u64;
    let mut expected_kl_proxy = 0.0f64;
    let mut rows = Vec::with_capacity(specs.len());
    for (spec, bits) in specs.iter().zip(chosen_bits.into_iter()) {
        total_bytes += bits.bytes_for(spec.num_params);
        expected_kl_proxy += spec.fisher_diag_sum.max(0.0) * bits.quant_noise_factor();
        rows.push((spec.layer, spec.group, bits));
    }
    let avg_bpw = (total_bytes as f64 * 8.0) / (total_params.max(1) as f64);

    KmixAllocation {
        recipe: QuantRecipe::Table(rows.clone()),
        avg_bpw,
        total_bytes,
        expected_kl_proxy,
        per_tensor_bits: rows,
    }
}

/// Precision tier assigned to each Wan2.1-VACE tensor by [`VideoDitQuantPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoTensorTier {
    /// Protected projection/embedding matrices & VACE bridges (BF16).
    Tier1Bf16,
    /// Sensitive 1D norms, biases, and AdaLN modulation tables (F32).
    Tier1F32,
    /// Boundary DiT/VACE blocks + even/VACE mid attention projections (`Q8_0`, 8.5 bpw).
    Tier2Q8_0,
    /// Odd mid DiT attention + all 39 mid FFN out-projections (`8960 -> 1536`, `Q6_K`, 6.5625 bpw).
    Tier3Q6K,
    /// Even mid DiT + mid VACE FFN in-projections (`1536 -> 8960`, `Q5_K`, 5.5 bpw).
    Tier4aQ5K,
    /// Odd mid DiT FFN in-projections (`1536 -> 8960`, `Q4_K`, 4.5 bpw).
    Tier4bQ4K,
}

impl VideoTensorTier {
    pub const fn ggml_dtype(self) -> GgmlDType {
        match self {
            Self::Tier1Bf16 => GgmlDType::BF16,
            Self::Tier1F32 => GgmlDType::F32,
            Self::Tier2Q8_0 => GgmlDType::Q8_0,
            Self::Tier3Q6K => GgmlDType::Q6K,
            Self::Tier4aQ5K => GgmlDType::Q5K,
            Self::Tier4bQ4K => GgmlDType::Q4K,
        }
    }

    pub const fn bits(self) -> Option<Bits> {
        match self {
            Self::Tier2Q8_0 => Some(Bits::Q8_0),
            Self::Tier3Q6K => Some(Bits::Q6K),
            Self::Tier4aQ5K => Some(Bits::Q5K),
            Self::Tier4bQ4K => Some(Bits::Q4K),
            Self::Tier1Bf16 | Self::Tier1F32 => None,
        }
    }

    pub const fn block_size(self) -> usize {
        match self {
            Self::Tier1Bf16 | Self::Tier1F32 => 1,
            Self::Tier2Q8_0 => 32,
            Self::Tier3Q6K | Self::Tier4aQ5K | Self::Tier4bQ4K => 256,
        }
    }

    pub const fn bytes_for(self, num_params: u64) -> u64 {
        match self {
            Self::Tier1Bf16 => num_params * 2,
            Self::Tier1F32 => num_params * 4,
            Self::Tier2Q8_0 => (num_params / 32) * 34,
            Self::Tier3Q6K => (num_params / 256) * 210,
            Self::Tier4aQ5K => (num_params / 256) * 176,
            Self::Tier4bQ4K => (num_params / 256) * 144,
        }
    }
}

/// Summary metrics for [`VideoDitQuantPlan`].
#[derive(Debug, Clone, PartialEq)]
pub struct VideoPyramidSummary {
    pub total_params: u64,
    pub total_bytes: u64,
    pub avg_bpw: f64,
    pub padding_waste_bytes: u64,
    pub tier1_bf16_params: u64,
    pub tier1_f32_params: u64,
    pub tier2_q8_params: u64,
    pub tier3_q6_params: u64,
    pub tier4a_q5_params: u64,
    pub tier4b_q4_params: u64,
}

/// Architecture target supported by [`VideoDitQuantPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoDitArch {
    Wan21Vace1_3B,
    Wan22VaceA14bHighNoise,
    Wan22VaceA14bLowNoise,
}

/// 4-Tier Hybrid Pyramid quantization plan for Wan2.1-VACE-1.3B (`30 DiT + 15 VACE`)
/// and Wan2.2-VACE-Fun-A14B High-Noise teacher (`40 DiT + 8 VACE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoDitQuantPlan {
    pub arch: VideoDitArch,
    pub dit_blocks: usize,
    pub vace_blocks: usize,
    pub protect_vace_bridges: bool,
    pub protect_identifier_bank: bool,
}

impl VideoDitQuantPlan {
    pub const WAN21_VACE_TOTAL_PARAMS: u64 = 2_153_972_032;
    pub const WAN22_VACE_A14B_HIGH_PARAMS: u64 = 17_337_592_896;

    pub fn wan21_vace_pyramid() -> Self {
        Self {
            arch: VideoDitArch::Wan21Vace1_3B,
            dit_blocks: 30,
            vace_blocks: 15,
            protect_vace_bridges: true,
            protect_identifier_bank: true,
        }
    }

    /// 4-Tier Pyramid plan for single-expert `Wan2.2-VACE-Fun-A14B` High-Noise teacher
    /// (`1,331` tensors, `17,337,592,896` params -> `10,419,499,264 B` = `10.420 GB` / `9.704 GiB`,
    /// `4.808 bpw`, `0 B` padding, fitting `8.0 GB` host RAM + `2.51 GB` RX 6600 VRAM).
    pub fn wan22_vace_a14b_high_noise_pyramid() -> Self {
        Self {
            arch: VideoDitArch::Wan22VaceA14bHighNoise,
            dit_blocks: 40,
            vace_blocks: 8,
            protect_vace_bridges: true,
            protect_identifier_bank: true,
        }
    }

    /// 4-Tier Pyramid plan for single-expert `Wan2.2-VACE-Fun-A14B` Low-Noise teacher
    /// (identical 40 DiT + 8 VACE topology -> `10,419,499,264 B` / `4.808 bpw`, `0 B` padding).
    pub fn wan22_vace_a14b_low_noise_pyramid() -> Self {
        Self {
            arch: VideoDitArch::Wan22VaceA14bLowNoise,
            dit_blocks: 40,
            vace_blocks: 8,
            protect_vace_bridges: true,
            protect_identifier_bank: true,
        }
    }

    pub fn recipe_key(&self) -> &'static str {
        match self.arch {
            VideoDitArch::Wan21Vace1_3B => "wan21_vace_1_3b_pyramid_v1",
            VideoDitArch::Wan22VaceA14bHighNoise => "wan22_vace_a14b_high_pyramid_v1",
            VideoDitArch::Wan22VaceA14bLowNoise => "wan22_vace_a14b_low_pyramid_v1",
        }
    }

    pub const fn model_name(&self) -> &'static str {
        match self.arch {
            VideoDitArch::Wan21Vace1_3B => "Wan2.1-VACE-1.3B-4Step-Pyramid",
            VideoDitArch::Wan22VaceA14bHighNoise => "Wan2.2-VACE-Fun-A14B-HighNoise-Pyramid",
            VideoDitArch::Wan22VaceA14bLowNoise => "Wan2.2-VACE-Fun-A14B-LowNoise-Pyramid",
        }
    }

    pub const fn embed_dim(&self) -> u32 {
        match self.arch {
            VideoDitArch::Wan21Vace1_3B => 1536,
            VideoDitArch::Wan22VaceA14bHighNoise | VideoDitArch::Wan22VaceA14bLowNoise => 5120,
        }
    }

    pub const fn num_heads(&self) -> u32 {
        match self.arch {
            VideoDitArch::Wan21Vace1_3B => 12,
            VideoDitArch::Wan22VaceA14bHighNoise | VideoDitArch::Wan22VaceA14bLowNoise => 40,
        }
    }

    pub const fn ffn_dim(&self) -> u32 {
        match self.arch {
            VideoDitArch::Wan21Vace1_3B => 8960,
            VideoDitArch::Wan22VaceA14bHighNoise | VideoDitArch::Wan22VaceA14bLowNoise => 13824,
        }
    }

    /// Rejects re-quantizing already-quantized sources (only BF16/F16/F32 sources allowed).
    pub fn validate_single_pass_float_source(dtype: DType) -> Result<()> {
        match dtype {
            DType::BF16 | DType::F16 | DType::F32 => Ok(()),
            other => candle_core::bail!(
                "VideoDitQuantPlan forbids re-quantizing non-float tensor dtype {other:?}"
            ),
        }
    }

    /// Classifies a Wan2.1-VACE-1.3B or Wan2.2-VACE-Fun-A14B tensor into its exact pyramid tier.
    pub fn classify_tensor(&self, name: &str, shape: &[usize]) -> Result<VideoTensorTier> {
        let low = name.to_ascii_lowercase();
        if low.contains("identifier_assigner")
            || low.contains("identifier_weight_bank")
            || low.contains("pose_stem")
            || low.contains("label_stem")
            || low.contains("layer_animate")
        {
            return Ok(if self.protect_identifier_bank {
                VideoTensorTier::Tier1F32
            } else {
                VideoTensorTier::Tier1Bf16
            });
        }

        let ndim = shape.len();
        let is_modulation = low.ends_with(".modulation") || low.ends_with("modulation");
        let is_1d = ndim <= 1;
        if is_1d || is_modulation || low.contains(".norm") || low.ends_with(".bias") {
            return Ok(VideoTensorTier::Tier1F32);
        }

        if matches!(
            self.arch,
            VideoDitArch::Wan22VaceA14bHighNoise | VideoDitArch::Wan22VaceA14bLowNoise
        ) {
            if low.contains("before_proj") || low.contains("after_proj") {
                let cols = *shape.last().unwrap_or(&1);
                let tier = VideoTensorTier::Tier2Q8_0;
                if !cols.is_multiple_of(tier.block_size()) {
                    candle_core::bail!("VideoDitQuantPlan: {name} cols={cols} unaligned for Q8_0");
                }
                return Ok(tier);
            }
            let is_dit = low.starts_with("blocks.");
            let is_vace = low.starts_with("vace_blocks.");
            if (!is_dit && !is_vace) || !low.ends_with(".weight") || ndim != 2 {
                return Ok(VideoTensorTier::Tier1Bf16);
            }
            // Top-level 2D embed/projection weights stay Q8_0 (0 B padding), convs & head stay BF16.
            let _ = is_dit;
            return self.classify_a14b_block_weight(name, &low, is_vace, shape[1]);
        }

        if low.contains("before_proj") || low.contains("after_proj") {
            return Ok(if self.protect_vace_bridges {
                VideoTensorTier::Tier1Bf16
            } else {
                VideoTensorTier::Tier2Q8_0
            });
        }

        let is_dit = low.starts_with("blocks.");
        let is_vace = low.starts_with("vace_blocks.");
        if (!is_dit && !is_vace) || !low.ends_with(".weight") || ndim != 2 {
            return Ok(VideoTensorTier::Tier1Bf16);
        }

        let block_idx: usize = low
            .split('.')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| candle_core::Error::Msg(format!("bad Wan block key: {name}")))?;

        let cols = shape[1];
        let is_boundary = if is_vace {
            block_idx == 0 || block_idx + 1 >= self.vace_blocks
        } else {
            block_idx <= 1 || block_idx + 2 >= self.dit_blocks
        };

        let tier = if is_boundary {
            VideoTensorTier::Tier2Q8_0
        } else if low.contains(".ffn.2.") {
            VideoTensorTier::Tier3Q6K
        } else if low.contains(".ffn.0.") {
            if is_vace || block_idx % 2 == 0 {
                VideoTensorTier::Tier4aQ5K
            } else {
                VideoTensorTier::Tier4bQ4K
            }
        } else if is_vace || block_idx % 2 == 0 {
            VideoTensorTier::Tier2Q8_0
        } else {
            VideoTensorTier::Tier3Q6K
        };

        let bs = tier.block_size();
        if bs > 1 && !cols.is_multiple_of(bs) {
            candle_core::bail!(
                "VideoDitQuantPlan: {name} cols={cols} is not aligned to block_size={bs} ({tier:?})"
            );
        }
        Ok(tier)
    }

    fn classify_a14b_top_2d(&self, low: &str, cols: usize) -> Result<VideoTensorTier> {
        let tier = if low.starts_with("text_embedding.")
            || low.starts_with("time_embedding.")
            || low.starts_with("time_projection.")
        {
            VideoTensorTier::Tier2Q8_0
        } else {
            VideoTensorTier::Tier1Bf16
        };
        let bs = tier.block_size();
        if bs > 1 && !cols.is_multiple_of(bs) {
            candle_core::bail!("VideoDitQuantPlan: {low} cols={cols} unaligned to {bs}");
        }
        Ok(tier)
    }

    fn classify_a14b_block_weight(
        &self,
        name: &str,
        low: &str,
        is_vace: bool,
        cols: usize,
    ) -> Result<VideoTensorTier> {
        let block_idx: usize = low
            .split('.')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| candle_core::Error::Msg(format!("bad Wan block key: {name}")))?;
        let is_boundary = if is_vace {
            block_idx == 0 || block_idx + 1 >= self.vace_blocks
        } else {
            block_idx == 0 || block_idx + 1 >= self.dit_blocks
        };
        let tier = if is_boundary && !low.contains(".ffn.") {
            VideoTensorTier::Tier3Q6K
        } else if (is_vace && !is_boundary && !low.contains(".ffn.")) || (is_boundary && low.contains(".ffn.2.")) {
            VideoTensorTier::Tier4aQ5K
        } else {
            VideoTensorTier::Tier4bQ4K
        };
        let bs = tier.block_size();
        if bs > 1 && !cols.is_multiple_of(bs) {
            candle_core::bail!(
                "VideoDitQuantPlan: {name} cols={cols} is not aligned to block_size={bs} ({tier:?})"
            );
        }
        Ok(tier)
    }

    /// Classifies a tensor including Wan2.2-A14B top-level 2D embeddings/time projections.
    pub fn classify_tensor_full(&self, name: &str, shape: &[usize]) -> Result<VideoTensorTier> {
        let low = name.to_ascii_lowercase();
        if matches!(
            self.arch,
            VideoDitArch::Wan22VaceA14bHighNoise | VideoDitArch::Wan22VaceA14bLowNoise
        ) && shape.len() == 2
            && !low.starts_with("blocks.")
            && !low.starts_with("vace_blocks.")
            && low.ends_with(".weight")
        {
            return self.classify_a14b_top_2d(&low, shape[1]);
        }
        self.classify_tensor(name, shape)
    }

    fn summarize_canonical_topology(&self) -> VideoPyramidSummary {
        let mut t1_bf16 = 0u64;
        let mut t1_f32 = 0u64;
        let mut t2_q8 = 0u64;
        let mut t3_q6 = 0u64;
        let mut t4a_q5 = 0u64;
        let mut t4b_q4 = 0u64;

        let dim = self.embed_dim() as usize;
        let ffn = self.ffn_dim() as usize;

        let mut add = |name: &str, shape: &[usize]| {
            let p: u64 = shape.iter().map(|&d| d as u64).product();
            match self.classify_tensor_full(name, shape).expect("canonical shape valid") {
                VideoTensorTier::Tier1Bf16 => t1_bf16 += p,
                VideoTensorTier::Tier1F32 => t1_f32 += p,
                VideoTensorTier::Tier2Q8_0 => t2_q8 += p,
                VideoTensorTier::Tier3Q6K => t3_q6 += p,
                VideoTensorTier::Tier4aQ5K => t4a_q5 += p,
                VideoTensorTier::Tier4bQ4K => t4b_q4 += p,
            }
        };

        add("patch_embedding.weight", &[dim, 16, 1, 2, 2]);
        add("patch_embedding.bias", &[dim]);
        add("vace_patch_embedding.weight", &[dim, 96, 1, 2, 2]);
        add("vace_patch_embedding.bias", &[dim]);
        add("text_embedding.0.weight", &[dim, 4096]);
        add("text_embedding.0.bias", &[dim]);
        add("text_embedding.2.weight", &[dim, dim]);
        add("text_embedding.2.bias", &[dim]);
        add("time_embedding.0.weight", &[dim, 256]);
        add("time_embedding.0.bias", &[dim]);
        add("time_embedding.2.weight", &[dim, dim]);
        add("time_embedding.2.bias", &[dim]);
        add("time_projection.1.weight", &[dim * 6, dim]);
        add("time_projection.1.bias", &[dim * 6]);
        add("head.head.weight", &[64, dim]);
        add("head.head.bias", &[64]);
        add("head.modulation", &[1, 2, dim]);

        for (prefix, count, has_before, has_after) in [
            ("blocks", self.dit_blocks, false, false),
            ("vace_blocks", self.vace_blocks, true, true),
        ] {
            for idx in 0..count {
                for attn in ["self_attn", "cross_attn"] {
                    for proj in ["q", "k", "v", "o"] {
                        add(&format!("{prefix}.{idx}.{attn}.{proj}.weight"), &[dim, dim]);
                        add(&format!("{prefix}.{idx}.{attn}.{proj}.bias"), &[dim]);
                    }
                    add(&format!("{prefix}.{idx}.{attn}.norm_q.weight"), &[dim]);
                    add(&format!("{prefix}.{idx}.{attn}.norm_k.weight"), &[dim]);
                }
                add(&format!("{prefix}.{idx}.ffn.0.weight"), &[ffn, dim]);
                add(&format!("{prefix}.{idx}.ffn.0.bias"), &[ffn]);
                add(&format!("{prefix}.{idx}.ffn.2.weight"), &[dim, ffn]);
                add(&format!("{prefix}.{idx}.ffn.2.bias"), &[dim]);
                add(&format!("{prefix}.{idx}.norm3.weight"), &[dim]);
                add(&format!("{prefix}.{idx}.norm3.bias"), &[dim]);
                add(&format!("{prefix}.{idx}.modulation"), &[1, 6, dim]);
                if has_before && idx == 0 {
                    add(&format!("{prefix}.{idx}.before_proj.weight"), &[dim, dim]);
                    add(&format!("{prefix}.{idx}.before_proj.bias"), &[dim]);
                }
                if has_after {
                    add(&format!("{prefix}.{idx}.after_proj.weight"), &[dim, dim]);
                    add(&format!("{prefix}.{idx}.after_proj.bias"), &[dim]);
                }
            }
        }

        let total_params = t1_bf16 + t1_f32 + t2_q8 + t3_q6 + t4a_q5 + t4b_q4;
        let total_bytes = VideoTensorTier::Tier1Bf16.bytes_for(t1_bf16)
            + VideoTensorTier::Tier1F32.bytes_for(t1_f32)
            + VideoTensorTier::Tier2Q8_0.bytes_for(t2_q8)
            + VideoTensorTier::Tier3Q6K.bytes_for(t3_q6)
            + VideoTensorTier::Tier4aQ5K.bytes_for(t4a_q5)
            + VideoTensorTier::Tier4bQ4K.bytes_for(t4b_q4);

        VideoPyramidSummary {
            total_params,
            total_bytes,
            avg_bpw: (total_bytes as f64 * 8.0) / (total_params.max(1) as f64),
            padding_waste_bytes: 0,
            tier1_bf16_params: t1_bf16,
            tier1_f32_params: t1_f32,
            tier2_q8_params: t2_q8,
            tier3_q6_params: t3_q6,
            tier4a_q5_params: t4a_q5,
            tier4b_q4_params: t4b_q4,
        }
    }

    /// Computes exact parameter and byte summary across the canonical Wan2.1-VACE-1.3B topology.
    pub fn summary_for_canonical_wan21_vace(&self) -> VideoPyramidSummary {
        self.summarize_canonical_topology()
    }

    /// Computes exact parameter and byte summary across the canonical Wan2.2-VACE-Fun-A14B Low-Noise topology.
    pub fn summary_for_canonical_wan22_a14b_low(&self) -> VideoPyramidSummary {
        self.summarize_canonical_topology()
    }

    /// Computes exact parameter and byte summary across the canonical Wan2.2-VACE-Fun-A14B High-Noise topology.
    pub fn summary_for_canonical_wan22_a14b_high(&self) -> VideoPyramidSummary {
        self.summarize_canonical_topology()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candle_core::{Device, D};

    fn weight(out: usize, inp: usize) -> Tensor {
        let v: Vec<f32> = (0..out * inp).map(|i| ((i as f32) * 0.618).sin() * 0.05).collect();
        Tensor::from_vec(v, (out, inp), &Device::Cpu).unwrap()
    }

    fn cosine(a: &Tensor, b: &Tensor) -> f32 {
        let dot = (a * b).unwrap().sum_all().unwrap().to_scalar::<f32>().unwrap();
        let na = a.sqr().unwrap().sum_all().unwrap().sqrt().unwrap().to_scalar::<f32>().unwrap();
        let nb = b.sqr().unwrap().sum_all().unwrap().sqrt().unwrap().to_scalar::<f32>().unwrap();
        dot / (na * nb)
    }

    #[test]
    fn quantized_layers_keep_shape_shrink_memory_and_track_the_dense_result() {
        let w = weight(512, 1024);
        let x = Tensor::from_vec((0..3 * 1024).map(|i| ((i as f32) * 0.37).cos()).collect::<Vec<f32>>(), (1, 3, 1024), &Device::Cpu).unwrap();
        let dense = Lin::new(w.clone(), None, Kernel::Native).unwrap();
        let reference = dense.forward(&x).unwrap();
        assert_eq!(dense.weight_bytes(), 512 * 1024 * 4);
        let mut last = 0usize;
        // 비트가 적을수록 작고, 결과는 F32와 가깝다 (가까운 정도는 비트 순)
        let mut prev_cos = 1.0f32;
        for bits in [Bits::Q8_0, Bits::Q6K, Bits::Q5K, Bits::Q4K] {
            let q = Lin::new(w.clone(), Some(bits), Kernel::Native).unwrap();
            let y = q.forward(&x).unwrap();
            assert_eq!(y.dims(), reference.dims(), "{bits:?}");
            let c = cosine(&y.flatten_all().unwrap(), &reference.flatten_all().unwrap());
            assert!(c > 0.97, "{bits:?}: cos {c}");
            assert!(c <= prev_cos + 1e-4, "{bits:?}: 비트를 줄였는데 더 정확해졌다 ({c} > {prev_cos})");
            prev_cos = c;
            let bytes = q.weight_bytes();
            assert!(bytes < 512 * 1024 * 4 / 3, "{bits:?}: {bytes}");
            if last > 0 {
                assert!(bytes < last, "{bits:?}: 비트가 적으면 작아야 한다");
            }
            last = bytes;
        }
        let _ = reference.max(D::Minus1);
    }

    #[test]
    fn the_dequant_kernel_keeps_quantized_storage_and_is_at_least_as_accurate_as_native() {
        let w = weight(512, 1024);
        let x = Tensor::from_vec((0..5 * 1024).map(|i| ((i as f32) * 0.37).cos()).collect::<Vec<f32>>(), (1, 5, 1024), &Device::Cpu).unwrap();
        let reference = Lin::new(w.clone(), None, Kernel::Dequant).unwrap().forward(&x).unwrap().flatten_all().unwrap();
        for bits in [Bits::Q8_0, Bits::Q6K, Bits::Q5K, Bits::Q4K] {
            let native = Lin::new(w.clone(), Some(bits), Kernel::Native).unwrap();
            let packed = Lin::new(w.clone(), Some(bits), Kernel::Dequant).unwrap();
            assert_eq!(native.weight_bytes(), packed.weight_bytes(), "{bits:?}: 보관 크기는 같다");
            let cn = cosine(&native.forward(&x).unwrap().flatten_all().unwrap(), &reference);
            let cp = cosine(&packed.forward(&x).unwrap().flatten_all().unwrap(), &reference);
            eprintln!("{bits:?}: dequant {cp:.7} native {cn:.7} (차이 {:+.1e})", cp - cn);
            if bits == Bits::Q8_0 {
                // 앱이 쓰는 비트(QuantSetting::Q8_0)에서는 가중치만 양자화한 쪽이 활성값까지 양자화한 쪽보다 나빠지지 않는다
                assert!(cp + 1e-6 >= cn, "{bits:?}: 가중치만 양자화한 쪽({cp})이 활성값까지 양자화한 쪽({cn})보다 나빠지지 않는다");
            } else {
                // K-quant는 candle-rocm-vulkan 포크(rev ebaf93d)에서 native가 비슷하거나 조금 낫다 (Q5K +5.2e-5, Q4K +2.0e-4).
                // 양자화 · 역양자화 · 내적 코드는 candle 0.9.2와 같고, CPU 양자화 행렬곱 경로가 바뀌었다. 같은 수준인지만 본다
                assert!((cp - cn).abs() <= 5e-4, "{bits:?}: 두 커널의 정확도가 크게 다르다 (dequant {cp}, native {cn})");
            }
        }
    }

    #[test]
    fn the_quant_setting_is_q8_on_phones_and_f32_on_desktops_by_default() {
        assert_eq!(QuantSetting::parse("").unwrap(), QuantSetting::Auto);
        assert_eq!(QuantSetting::parse("Q8").unwrap(), QuantSetting::Q8_0);
        assert!(QuantSetting::parse("q4k").is_err(), "실측에서 0.999를 못 지킨 비트는 설정으로 고를 수 없다");
        assert_eq!(QuantSetting::Auto.recipe("desktop"), QuantRecipe::Off);
        assert_eq!(QuantSetting::Auto.recipe("android").bits(7, Proj::Gate), Some(Bits::Q8_0));
        assert_eq!(QuantSetting::Off.recipe("ios"), QuantRecipe::Off);
        assert_eq!(QuantSetting::Q8_0.recipe("desktop").bits(23, Proj::PleProj), Some(Bits::Q8_0));
    }

    #[test]
    fn apps_that_share_a_model_folder_never_read_each_others_encoding() {
        let tiered = QuantRecipe::tiered_text_pyramid();
        let q8 = QuantSetting::Q8_0.recipe("windows");
        let (fast, wls) = (QuantEncoder::CandleFast, QuantEncoder::KQuantWeightedLs);
        let keys = [tiered.cache_key("text", fast), tiered.cache_key("text", wls), q8.cache_key("text", fast), q8.cache_key("text", wls)];
        assert_eq!(keys.iter().flatten().collect::<std::collections::BTreeSet<_>>().len(), 4, "{keys:?}");
        assert!(!keys.contains(&Some("eg2_text_tiered_v1".into())), "어느 인코더인지 알 수 없는 예전 이름");
        assert_eq!(QuantRecipe::Off.cache_key("text", fast), None);
        assert!(crate::qcache::MAX_RECIPE_SLOTS > 3, "세 앱의 레시피가 서로 지우지 않아야 한다");
    }

    #[test]
    fn recipes_pick_bits_per_layer_and_group() {
        assert_eq!(QuantRecipe::Off.bits(3, Proj::Q), None);
        let u = QuantRecipe::Uniform { groups: vec![ProjGroup::MlpIn], bits: Bits::Q4K };
        assert_eq!(u.bits(0, Proj::Gate), Some(Bits::Q4K));
        assert_eq!(u.bits(0, Proj::Up), Some(Bits::Q4K));
        assert_eq!(u.bits(0, Proj::Down), None);
        let only = QuantRecipe::Only { layers: vec![5], groups: vec![ProjGroup::Attn], bits: Bits::Q8_0 };
        assert_eq!(only.bits(5, Proj::V), Some(Bits::Q8_0));
        assert_eq!(only.bits(6, Proj::V), None);
        let t = QuantRecipe::Table(vec![(0, ProjGroup::Ple, Bits::Q6K)]);
        assert_eq!(t.bits(0, Proj::PleGate), Some(Bits::Q6K));
        assert_eq!(t.bits(1, Proj::PleGate), None);
        assert!(QuantRecipe::Table(vec![]).is_off() && !t.is_off());
        // recipe_key: 끔이면 없음, 전부 Q8_0이면 읽기 쉬운 이름, 그 밖은 레시피 내용에서 나온 이름
        assert_eq!(QuantRecipe::Off.key("text"), None);
        assert_eq!(QuantSetting::Q8_0.recipe("desktop").key("text").as_deref(), Some("eg2_text_q8_0_v1"));
        let k1 = t.key("text").unwrap();
        assert!(k1.starts_with("eg2_text_custom-") && k1.ends_with("_v1"));
        assert_eq!(k1, QuantRecipe::Table(vec![(0, ProjGroup::Ple, Bits::Q6K)]).key("text").unwrap(), "같은 레시피는 같은 이름");
        assert_ne!(k1, QuantRecipe::Table(vec![(0, ProjGroup::Ple, Bits::Q8_0)]).key("text").unwrap());
        assert_eq!(Bits::parse("Q5_K"), Some(Bits::Q5K));
        assert_eq!(ProjGroup::parse("down"), Some(ProjGroup::MlpOut));
    }

    #[test]
    fn tiered_setting_tower_plans_and_kquant_weighted_ls_encoder_work() {
        assert_eq!(QuantSetting::parse("tiered").unwrap(), QuantSetting::Tiered);
        let tiered = QuantSetting::Tiered.recipe("desktop");
        assert_eq!(tiered.key("text").as_deref(), Some("eg2_text_tiered_v1"));
        assert_eq!(tiered.bits(0, Proj::Gate), Some(Bits::Q8_0));
        assert_eq!(tiered.bits(5, Proj::Up), Some(Bits::Q8_0));
        assert_eq!(tiered.bits(1, Proj::PleGate), Some(Bits::Q8_0));
        assert_eq!(tiered.bits(1, Proj::Q), Some(Bits::Q6K));
        assert_eq!(tiered.bits(1, Proj::Gate), Some(Bits::Q4K));

        let vp = QuantSetting::Tiered.vision_plan("desktop");
        assert_eq!(vp.bits_for(0, "layers.0.q_proj"), None);
        assert_eq!(vp.bits_for(1, "layers.1.q_proj"), Some(Bits::Q8_0));
        assert_eq!(vp.bits_for(1, "layers.1.gate_proj"), Some(Bits::Q4K));
        assert_eq!(vp.recipe_key("vision").as_deref(), Some("eg2_vision_tiered_v1"));

        let ap = QuantSetting::Tiered.audio_plan("desktop");
        assert_eq!(ap.bits_for(8, "layers.8.self_attn.q_proj"), None);
        assert_eq!(ap.bits_for(2, "layers.2.self_attn.q_proj"), Some(Bits::Q8_0));
        assert_eq!(ap.bits_for(2, "layers.2.feed_forward1.ffw_layer_1"), Some(Bits::Q5K));
        assert_eq!(ap.recipe_key("audio").as_deref(), Some("eg2_audio_tiered_v1"));

        // Verify KQuantWeightedLs produces valid GGML blocks matching or beating CandleFast across Q8_0/Q6K/Q5K/Q4K
        let w = weight(512, 1024);
        let x = Tensor::from_vec((0..4 * 1024).map(|i| ((i as f32) * 0.37).cos()).collect::<Vec<f32>>(), (1, 4, 1024), &Device::Cpu).unwrap();
        let ref_y = Lin::new(w.clone(), None, Kernel::Dequant).unwrap().forward(&x).unwrap().flatten_all().unwrap();
        for bits in [Bits::Q8_0, Bits::Q6K, Bits::Q5K, Bits::Q4K] {
            let lin_kq = Lin::new_with_encoder(w.clone(), Some(bits), Kernel::Dequant, QuantEncoder::KQuantWeightedLs).unwrap();
            let lin_cf = Lin::new_with_encoder(w.clone(), Some(bits), Kernel::Dequant, QuantEncoder::CandleFast).unwrap();
            let c_kq = cosine(&lin_kq.forward(&x).unwrap().flatten_all().unwrap(), &ref_y);
            let c_cf = cosine(&lin_cf.forward(&x).unwrap().flatten_all().unwrap(), &ref_y);
            let min_c = match bits {
                Bits::Q8_0 => 0.999,
                Bits::Q6K => 0.995,
                Bits::Q5K => 0.990,
                Bits::Q4K => 0.975,
            };
            assert!(
                c_kq >= min_c && c_kq >= c_cf - 1e-3,
                "KQuantWeightedLs {bits:?} cosine regression: kq={c_kq:.6} vs candle={c_cf:.6} (min={min_c})"
            );
        }
    }

    #[test]
    fn cpu_packed_q8_and_bf16_match_dense_across_batched_shapes() {
        assert_eq!(Kernel::parse("packed"), Some(Kernel::CpuPacked));
        assert_eq!(Kernel::parse("cpu_packed"), Some(Kernel::CpuPacked));
        assert_eq!(Kernel::for_device(&Device::Cpu), Kernel::CpuPacked);

        let (n, k) = (192usize, 256usize);
        let w = weight(n, k);
        let x = Tensor::from_vec(
            (0..4 * 5 * k).map(|i| ((i as f32) * 0.29).sin()).collect::<Vec<f32>>(),
            (4, 5, k),
            &Device::Cpu,
        )
        .unwrap();

        let dense = Lin::new(w.clone(), None, Kernel::Dequant).unwrap();
        let dense_bytes = dense.weight_bytes();
        let ref_y = dense.forward(&x).unwrap();

        let packed_bf16 = Lin::new(w.clone(), None, Kernel::CpuPacked).unwrap();
        let y_bf16 = packed_bf16.forward(&x).unwrap();
        assert_eq!(y_bf16.dims(), &[4, 5, n]);
        assert!(packed_bf16.weight_bytes() <= (dense_bytes * 55) / 100 + 4096);
        let cos_bf16 = cosine(&y_bf16.flatten_all().unwrap(), &ref_y.flatten_all().unwrap());
        assert!(cos_bf16 >= 0.9999, "CpuPacked BF16 cosine={cos_bf16}");

        let packed_q8 = Lin::new(w.clone(), Some(Bits::Q8_0), Kernel::CpuPacked).unwrap();
        let y_q8 = packed_q8.forward(&x).unwrap();
        assert_eq!(y_q8.dims(), &[4, 5, n]);
        assert!(packed_q8.weight_bytes() < dense_bytes / 3);
        let cos_q8 = cosine(&y_q8.flatten_all().unwrap(), &ref_y.flatten_all().unwrap());
        assert!(cos_q8 >= 0.999, "CpuPacked Q8_0 cosine={cos_q8}");

        let qt = QTensor::quantize(&w, Bits::Q8_0.ggml()).unwrap();
        let from_qt = Lin::from_qtensor(qt, Kernel::CpuPacked).unwrap();
        let y_qt = from_qt.forward(&x).unwrap();
        let cos_qt = cosine(&y_qt.flatten_all().unwrap(), &ref_y.flatten_all().unwrap());
        assert!(cos_qt >= 0.999, "from_qtensor CpuPacked Q8_0 cosine={cos_qt}");
    }

    #[test]
    fn kmix_knapsack_enforces_kquant_only_attention_floor_and_beats_uniform_q5k() {
        let specs = vec![
            KmixTensorSpec {
                layer: 0,
                group: ProjGroup::Attn,
                num_params: 1_536 * 1_536,
                fisher_diag_sum: 120.0,
                is_attention: true,
            },
            KmixTensorSpec {
                layer: 0,
                group: ProjGroup::MlpIn,
                num_params: 1_536 * 8_960,
                fisher_diag_sum: 8.0,
                is_attention: false,
            },
            KmixTensorSpec {
                layer: 1,
                group: ProjGroup::Attn,
                num_params: 1_536 * 1_536,
                fisher_diag_sum: 85.0,
                is_attention: true,
            },
            KmixTensorSpec {
                layer: 1,
                group: ProjGroup::MlpOut,
                num_params: 8_960 * 1_536,
                fisher_diag_sum: 40.0,
                is_attention: false,
            },
        ];

        let cfg = KmixConfig {
            target_avg_bpw: 5.5,
            attention_min_bits: Bits::Q5K,
            budget_step_bytes: 0,
        };
        let alloc = solve_kmix_kquant_knapsack(&specs, &cfg);
        assert_eq!(alloc.per_tensor_bits.len(), specs.len());
        for ((_, group, bits), spec) in alloc.per_tensor_bits.iter().zip(specs.iter()) {
            assert!(
                matches!(bits, Bits::Q4K | Bits::Q5K | Bits::Q6K | Bits::Q8_0),
                "kmix must use K-quant only"
            );
            if spec.is_attention {
                assert!(
                    *bits >= Bits::Q5K,
                    "attention group {group:?} violated Q5K floor: got {bits:?}"
                );
            }
        }
        let uniform_q5_bytes: u64 = specs.iter().map(|s| Bits::Q5K.bytes_for(s.num_params)).sum();
        let uniform_q5_kl: f64 = specs
            .iter()
            .map(|s| s.fisher_diag_sum * Bits::Q5K.quant_noise_factor())
            .sum();
        assert!(
            alloc.total_bytes <= uniform_q5_bytes + 4096,
            "budget overflow: {} > {}",
            alloc.total_bytes,
            uniform_q5_bytes
        );
        assert!(
            alloc.expected_kl_proxy < uniform_q5_kl,
            "expected kmix KL proxy ({}) < uniform Q5K ({})",
            alloc.expected_kl_proxy,
            uniform_q5_kl
        );
        let key = alloc.recipe.key("vace").expect("non-off kmix recipe must produce cache key");
        assert!(key.starts_with("eg2_vace_custom-"));
    }

    #[test]
    fn video_dit_pyramid_plan_matches_exact_wan21_vace_topology_and_1808gib_budget() {
        let plan = VideoDitQuantPlan::wan21_vace_pyramid();
        assert_eq!(plan.recipe_key(), "wan21_vace_1_3b_pyramid_v1");
        assert!(VideoDitQuantPlan::validate_single_pass_float_source(DType::BF16).is_ok());
        assert!(VideoDitQuantPlan::validate_single_pass_float_source(DType::U8).is_err());

        let s = plan.summary_for_canonical_wan21_vace();
        assert_eq!(s.total_params, VideoDitQuantPlan::WAN21_VACE_TOTAL_PARAMS);
        assert_eq!(s.padding_waste_bytes, 0);
        assert_eq!(s.tier1_bf16_params + s.tier1_f32_params, 65_995_072);
        assert_eq!(s.tier2_q8_params, 769_130_496);
        assert_eq!(s.tier3_q6_params, 782_106_624);
        assert_eq!(s.tier4a_q5_params, 357_826_560);
        assert_eq!(s.tier4b_q4_params, 178_913_280);

        let mib = (s.total_bytes as f64) / (1024.0 * 1024.0);
        let gib = (s.total_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
        assert!((mib - 1851.28).abs() < 0.05, "expected ~1851.28 MiB, got {mib:.2}");
        assert!((gib - 1.8079).abs() < 0.0005, "expected ~1.8079 GiB, got {gib:.4}");
        assert!((s.avg_bpw - 7.210).abs() < 0.02, "expected ~7.210 bpw, got {:.3}", s.avg_bpw);

        assert_eq!(
            plan.classify_tensor("identifier_weight_bank", &[8, 1536]).unwrap(),
            VideoTensorTier::Tier1F32
        );
        assert_eq!(
            plan.classify_tensor("vace_blocks.0.before_proj.weight", &[1536, 1536]).unwrap(),
            VideoTensorTier::Tier1Bf16
        );
        assert_eq!(
            plan.classify_tensor("blocks.3.ffn.0.weight", &[8960, 1536]).unwrap(),
            VideoTensorTier::Tier4bQ4K
        );
        assert_eq!(
            plan.classify_tensor("blocks.2.ffn.0.weight", &[8960, 1536]).unwrap(),
            VideoTensorTier::Tier4aQ5K
        );

        let a14b = VideoDitQuantPlan::wan22_vace_a14b_high_noise_pyramid();
        assert_eq!(a14b.recipe_key(), "wan22_vace_a14b_high_pyramid_v1");
        let s14 = a14b.summary_for_canonical_wan22_a14b_high();
        assert_eq!(s14.total_params, VideoDitQuantPlan::WAN22_VACE_A14B_HIGH_PARAMS);
        assert_eq!(s14.padding_waste_bytes, 0);
        assert_eq!(s14.total_bytes, 10_419_499_264);
        let gb14 = (s14.total_bytes as f64) / 1e9;
        assert!((gb14 - 10.420).abs() < 0.005, "expected ~10.420 GB, got {gb14:.4}");
        assert!((s14.avg_bpw - 4.808).abs() < 0.01, "expected ~4.808 bpw, got {:.3}", s14.avg_bpw);
        assert_eq!(s14.tier1_f32_params, 5_942_336);
        assert_eq!(s14.tier1_bf16_params, 2_621_440);
        assert_eq!(s14.tier2_q8_params, 467_927_040);
        assert_eq!(s14.tier3_q6_params, 838_860_800);
        assert_eq!(s14.tier4a_q5_params, 1_541_406_720);
        assert_eq!(s14.tier4b_q4_params, 14_480_834_560);

        let low14 = VideoDitQuantPlan::wan22_vace_a14b_low_noise_pyramid();
        assert_eq!(low14.recipe_key(), "wan22_vace_a14b_low_pyramid_v1");
        assert_eq!(low14.summary_for_canonical_wan22_a14b_low().total_bytes, 10_419_499_264);
        assert_eq!(plan.classify_tensor("pose_stem.weight", &[256, 256]).unwrap(), VideoTensorTier::Tier1F32);
        assert_eq!(plan.classify_tensor("label_stem.weight", &[64, 256]).unwrap(), VideoTensorTier::Tier1F32);
        assert_eq!(plan.classify_tensor("layer_animate.traj_proj.weight", &[256, 4]).unwrap(), VideoTensorTier::Tier1F32);
    }
}
