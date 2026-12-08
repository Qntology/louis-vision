//! Unified avatar command, track, emote, expression-tier, and provenance schemas
//! shared across `lv-avatar`, `raon-zena`, and `louis-vision/apps/vision`.
//!
//! Tier 1 invariant: zero network, zero database, zero async, zero UI dependencies.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Maximum speech length kept from a generated line (characters). Longer lines are cut at the
/// last sentence boundary so TTS latency stays bounded.
pub const MAX_SPEECH_CHARS: usize = 90;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GazeTarget {
    /// Screen-space azimuth around the player, `0°` = right, `90°` = up.
    pub angle_deg: f32,
    /// Normalised distance 0 (player) .. 1 (screen corner).
    pub distance_norm: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EmotionState {
    Joy,
    Excited,
    Surprised,
    SurprisedUrgent,
    Angry,
    Sorrow,
    Worried,
    Focused,
    Relieved,
    #[serde(other)]
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BodyMotion {
    Nod,
    LeanForwardPoint,
    Cheer,
    Clap,
    Flinch,
    Think,
    HideCrouch,
    WaveGoodbye,
    #[serde(other)]
    Idle,
}

/// How a [`CharacterEmote`] is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EmoteForm {
    /// A 2D SD (chibi) stamp of the avatar, composed from layered parts (Track B-1).
    Stamp,
    /// A 3D comic prop on the head socket — parametric mesh from SolidCraft or the built-in forge (Track A).
    Prop,
    /// A comic face morph (VRM expression) with a stamp fallback on the other tracks (Track B-2).
    Morph,
}

/// Character-specific emotes: SD stamps, 3D comic props and comic face morphs tied to [`EmotionState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CharacterEmote {
    /// SD Zena jumping with both arms up.
    ChibiCheer,
    /// SD Zena hugging a heart.
    ChibiHeart,
    /// 3D anger cross-popping vein mark.
    #[serde(rename = "COMIC_ANGER_3D")]
    ComicAnger3d,
    /// Sweat drops (panic).
    SweatPanic,
    /// A 3D light bulb with sparkles (an idea / a tip).
    SparkleIdea,
    /// A 3D exclamation mark.
    #[serde(rename = "EXCLAIM_3D")]
    Exclaim3d,
    /// A question mark (thinking, confused).
    Question,
    /// A 3D coaching arrow pointing along the gaze target's angle.
    #[serde(rename = "THREAT_ARROW_3D")]
    ThreatArrow3d,
    /// Streaming tears.
    Tears,
    /// Star-shaped eyes.
    StarEyes,
    /// Heart-shaped eyes.
    HeartEyes,
    /// Spiral eyes (dizzy, defeated).
    DizzySpiral,
    /// A puff of relief.
    ReliefSigh,
    /// Floating music notes (humming, idle mood).
    MusicNote,
}

impl CharacterEmote {
    pub const ALL: [CharacterEmote; 14] = [
        CharacterEmote::ChibiCheer,
        CharacterEmote::ChibiHeart,
        CharacterEmote::ComicAnger3d,
        CharacterEmote::SweatPanic,
        CharacterEmote::SparkleIdea,
        CharacterEmote::Exclaim3d,
        CharacterEmote::Question,
        CharacterEmote::ThreatArrow3d,
        CharacterEmote::Tears,
        CharacterEmote::StarEyes,
        CharacterEmote::HeartEyes,
        CharacterEmote::DizzySpiral,
        CharacterEmote::ReliefSigh,
        CharacterEmote::MusicNote,
    ];

    /// The wire name (`CHIBI_CHEER`, ...).
    pub fn name(self) -> &'static str {
        match self {
            CharacterEmote::ChibiCheer => "CHIBI_CHEER",
            CharacterEmote::ChibiHeart => "CHIBI_HEART",
            CharacterEmote::ComicAnger3d => "COMIC_ANGER_3D",
            CharacterEmote::SweatPanic => "SWEAT_PANIC",
            CharacterEmote::SparkleIdea => "SPARKLE_IDEA",
            CharacterEmote::Exclaim3d => "EXCLAIM_3D",
            CharacterEmote::Question => "QUESTION",
            CharacterEmote::ThreatArrow3d => "THREAT_ARROW_3D",
            CharacterEmote::Tears => "TEARS",
            CharacterEmote::StarEyes => "STAR_EYES",
            CharacterEmote::HeartEyes => "HEART_EYES",
            CharacterEmote::DizzySpiral => "DIZZY_SPIRAL",
            CharacterEmote::ReliefSigh => "RELIEF_SIGH",
            CharacterEmote::MusicNote => "MUSIC_NOTE",
        }
    }

    pub fn parse(s: &str) -> Option<CharacterEmote> {
        let s = s.trim();
        CharacterEmote::ALL
            .into_iter()
            .find(|e| e.name().eq_ignore_ascii_case(s))
    }

    /// Stable index (shader slot, atlas row).
    pub fn index(self) -> usize {
        CharacterEmote::ALL
            .iter()
            .position(|e| *e == self)
            .expect("in ALL")
    }

    pub fn form(self) -> EmoteForm {
        match self {
            CharacterEmote::ComicAnger3d
            | CharacterEmote::SparkleIdea
            | CharacterEmote::Exclaim3d
            | CharacterEmote::ThreatArrow3d => EmoteForm::Prop,
            CharacterEmote::StarEyes
            | CharacterEmote::HeartEyes
            | CharacterEmote::DizzySpiral
            | CharacterEmote::Tears => EmoteForm::Morph,
            _ => EmoteForm::Stamp,
        }
    }

    /// The comic VRM expression this emote drives on a 3D subculture body.
    pub fn comic_morph(self) -> Option<&'static str> {
        Some(match self {
            CharacterEmote::StarEyes => "star_eyes",
            CharacterEmote::HeartEyes => "heart_eyes",
            CharacterEmote::DizzySpiral => "dizzy_spiral",
            CharacterEmote::Tears => "tears",
            CharacterEmote::ComicAnger3d => "angry_mark",
            CharacterEmote::SweatPanic => "sweat",
            _ => return None,
        })
    }

    /// Default emote for an expression/motion pair when none was chosen explicitly.
    pub fn for_expression(e: EmotionState, m: BodyMotion) -> Option<CharacterEmote> {
        use BodyMotion as M;
        use EmotionState as E;
        match (e, m) {
            (E::SurprisedUrgent | E::Focused, M::LeanForwardPoint) => {
                Some(CharacterEmote::ThreatArrow3d)
            }
            (_, M::Think) => Some(CharacterEmote::Question),
            (E::Joy, M::Clap) => Some(CharacterEmote::ChibiHeart),
            (E::Joy | E::Excited, M::Cheer | M::Clap) => Some(CharacterEmote::ChibiCheer),
            (E::Excited, _) => Some(CharacterEmote::StarEyes),
            (E::Joy, _) => Some(CharacterEmote::MusicNote),
            (E::Surprised, _) => Some(CharacterEmote::Exclaim3d),
            (E::SurprisedUrgent | E::Worried, _) => Some(CharacterEmote::SweatPanic),
            (E::Angry, _) => Some(CharacterEmote::ComicAnger3d),
            (E::Sorrow, _) => Some(CharacterEmote::Tears),
            (E::Focused, _) => Some(CharacterEmote::SparkleIdea),
            (E::Relieved, _) => Some(CharacterEmote::ReliefSigh),
            (E::Neutral, _) => None,
        }
    }
}

/// Which avatar body representation is active across `raon-zena` and `louis-vision` XR Stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AvatarTrack {
    /// Built-in procedural face (no assets).
    Procedural,
    /// Track A: parametric hard-surface (robot / toy) character from SolidCraft / procedural forge (`.glb`).
    Solidcraft,
    /// Track B-1: 2D subculture character from layered PNG parts.
    #[serde(rename = "SUBCULTURE_2D")]
    Subculture2d,
    /// Track B-2: 3D subculture humanoid (`.vrm`).
    #[serde(rename = "SUBCULTURE_3D")]
    Subculture3d,
    /// Unified robotics/XR Stage articulated URDF+GLB assembly.
    ArticulatedUrdf,
    /// Keith Haring Rule 6 zero-shading flat-fill + air-gap rim stage dancer rig.
    HaringStage,
    /// AI 2D-to-3D compiled custom VRM/GLB asset via MIT/Apache-2.0 sidecar.
    #[serde(rename = "CUSTOM_GEN_3D")]
    CustomGen3d,
}

/// Accessory parts the asset tracks can attach to the head socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AvatarPart {
    Headset,
    Glasses,
    CatEars,
    Ribbon,
}

impl AvatarPart {
    pub const ALL: [AvatarPart; 4] = [
        AvatarPart::Headset,
        AvatarPart::Glasses,
        AvatarPart::CatEars,
        AvatarPart::Ribbon,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AvatarPart::Headset => "HEADSET",
            AvatarPart::Glasses => "GLASSES",
            AvatarPart::CatEars => "CAT_EARS",
            AvatarPart::Ribbon => "RIBBON",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AssetAction {
    SwitchTrack,
    EquipPart,
    RemovePart,
    ResetParts,
}

/// `manage_avatar_asset` arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZenaAssetArgs {
    pub action: AssetAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<AvatarTrack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<AvatarPart>,
}

/// `control_zena_avatar` arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZenaAvatarArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaze_target: Option<GazeTarget>,
    #[serde(default = "neutral")]
    pub emotion_state: EmotionState,
    #[serde(default = "idle")]
    pub body_motion: BodyMotion,
    /// Character emote; unknown names are dropped so `emote()` falls back to the expression default.
    #[serde(
        default,
        deserialize_with = "lenient_emote",
        skip_serializing_if = "Option::is_none"
    )]
    pub character_emote: Option<CharacterEmote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech_text: Option<String>,
}

impl Default for ZenaAvatarArgs {
    fn default() -> Self {
        Self {
            gaze_target: None,
            emotion_state: EmotionState::Neutral,
            body_motion: BodyMotion::Idle,
            character_emote: None,
            speech_text: None,
        }
    }
}

impl ZenaAvatarArgs {
    /// The emote to show: the chosen one, else the expression's default.
    pub fn emote(&self) -> Option<CharacterEmote> {
        self.character_emote
            .or_else(|| CharacterEmote::for_expression(self.emotion_state, self.body_motion))
    }

    /// Normalize gaze angles/distances and truncate speech into renderer bounds.
    pub fn sanitized(mut self) -> Self {
        if let Some(g) = &mut self.gaze_target {
            let mut t = g.angle_deg % 360.0;
            if t < 0.0 {
                t += 360.0;
            }
            g.angle_deg = if t.is_finite() { t } else { 0.0 };
            g.distance_norm = if g.distance_norm.is_finite() {
                g.distance_norm.clamp(0.0, 1.0)
            } else {
                0.5
            };
        }
        if let Some(s) = &mut self.speech_text {
            *s = truncate_speech(s.trim(), MAX_SPEECH_CHARS);
        }
        if self.speech_text.as_deref() == Some("") {
            self.speech_text = None;
        }
        self
    }
}

pub fn truncate_speech(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    match cut.rfind(['.', '!', '?', '。', '~']) {
        Some(i) if i > 0 => cut[..i + cut[i..].chars().next().unwrap().len_utf8()].to_string(),
        _ => cut,
    }
}

fn lenient_emote<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<CharacterEmote>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.as_ref()
        .and_then(Value::as_str)
        .and_then(CharacterEmote::parse))
}

fn neutral() -> EmotionState {
    EmotionState::Neutral
}

fn idle() -> BodyMotion {
    BodyMotion::Idle
}

/// 3-tier hybrid facial expression + Korean viseme strategy for 3D characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpressionTier {
    /// Tier 1: Node-local emissive face mesh + morph deltas grafted onto `head`.
    FaceGraft,
    /// Tier 2: 4x4 ChibiKit facial expression & viseme UV decal atlas on single-skin meshes.
    UvDecal,
    /// Tier 3: Anchor-gated sparse 52-morph blendshapes for segmented anime heads.
    Ndf52,
}

/// Commercial-safe 2D-to-3D generation backend selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gen3dEngine {
    Auto,
    Pixal3d,
    Stdgen,
    Trellis2,
}

/// Triangle budget & finish level for meshopt simplification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishDetail {
    /// Overlay/XR stage standard (~20,000 triangles).
    Game,
    /// Medium-high fidelity (~26,000 triangles).
    High,
    /// Close-up body budget (~32,000 triangles).
    Hero,
}

impl FinishDetail {
    pub fn max_triangles(self) -> usize {
        match self {
            FinishDetail::Game => 20_000,
            FinishDetail::High => 26_000,
            FinishDetail::Hero => 32_000,
        }
    }
}

/// Secondary spring-bone physics preset for VRM 1.0 compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpringPreset {
    HairSoft,
    Cape,
    Skirt,
}

/// Component provenance metadata saved in `.provenance.json` alongside promoted assets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarComponentProvenance {
    pub component_id: String,
    pub license_spdx: String,
    pub source_repo: String,
    pub isolated_subprocess: bool,
    pub region_restricted: bool,
}

/// License & regional compliance gate enforcing commercial safety in Korea/EU/UK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProvenanceLicensePolicy;

impl ProvenanceLicensePolicy {
    /// Blocked upstream repositories/licenses carrying KR/EU/UK territorial exclusions
    /// or non-commercial (`CC BY-NC`) segmentation weights.
    const BLOCKED_TOKENS: [&'static str; 8] = [
        "hunyuan3d",
        "hunyuan-3d",
        "hunyuandit",
        "flashvdm",
        "triposg",
        "make-it-animatable",
        "briaai/rmbg",
        "rmbg-2.0",
    ];

    /// Validate a single component against commercial KR/EU/UK & GPL isolation rules.
    pub fn validate_component(comp: &AvatarComponentProvenance) -> Result<(), String> {
        if comp.region_restricted {
            return Err(format!(
                "component '{}' rejected: regional license exclusion",
                comp.component_id
            ));
        }
        let combined = format!(
            "{} {} {}",
            comp.component_id.to_ascii_lowercase(),
            comp.source_repo.to_ascii_lowercase(),
            comp.license_spdx.to_ascii_lowercase()
        );
        for tok in Self::BLOCKED_TOKENS {
            if combined.contains(tok) {
                return Err(format!(
                    "component '{}' blocked by commercial provenance gate (matched '{}')",
                    comp.component_id, tok
                ));
            }
        }
        if combined.contains("cc-by-nc") || combined.contains("noncommercial") {
            return Err(format!(
                "component '{}' rejected: non-commercial license '{}'",
                comp.component_id, comp.license_spdx
            ));
        }
        if (combined.contains("gpl") && !combined.contains("lgpl")) && !comp.isolated_subprocess {
            return Err(format!(
                "component '{}' with license '{}' requires out-of-process MCP isolation",
                comp.component_id, comp.license_spdx
            ));
        }
        Ok(())
    }

    /// Validate a full asset provenance ledger.
    pub fn validate_all(components: &[AvatarComponentProvenance]) -> Result<(), String> {
        for c in components {
            Self::validate_component(c)?;
        }
        Ok(())
    }

    /// Classifies a motion clip into the 2-Zone quarantine architecture:
    /// - Tier X (`QuarantinedBlocked`): SMPL/SMPL-X, AIST++, FineDance, PopDanceSet, Motorica, Bandai, LAFAN1, SFU, AI4Animation (rejected everywhere)
    /// - Zone B (`LocalStageEndUseOnly`): Mixamo, VRoid 7-VRMA loaded only from local appdata (Stage Live ONLY, never `:8789` VACE / AI distill)
    /// - Zone A (`CoreBundleClean`): Quaternius UAL 1/2, Mesh2Motion, MakeHuman, CMU Mocap, 100STYLE pure BVH, built-in procedural BPM
    pub fn classify_motion_provenance(
        clip_id: &str,
        source_dataset: &str,
        license_spdx: &str,
    ) -> MotionClipProvenance {
        let combined = format!(
            "{} {} {}",
            clip_id.to_ascii_lowercase(),
            source_dataset.to_ascii_lowercase(),
            license_spdx.to_ascii_lowercase()
        );
        const TIER_X_TOKENS: [&str; 14] = [
            "smpl",
            "smpl-x",
            "smplx",
            "aist++",
            "aistpp",
            "finedance",
            "popdanceset",
            "motorica",
            "bandai",
            "lafan1",
            "sfu_mocap",
            "sfu-mocap",
            "ai4animation",
            "bvh-to-smpl",
        ];
        let is_tier_x = TIER_X_TOKENS.iter().any(|tok| combined.contains(tok))
            || combined.contains("cc-by-nc")
            || combined.contains("noncommercial");
        if is_tier_x {
            return MotionClipProvenance {
                clip_id: clip_id.to_string(),
                source_dataset: source_dataset.to_string(),
                license_spdx: license_spdx.to_string(),
                zone: MotionProvenanceZone::QuarantinedBlocked,
                requires_credit_overlay: false,
                local_only_path: None,
            };
        }
        const ZONE_B_TOKENS: [&str; 4] = ["mixamo", "vroid", "vrma_0", "adobe-mixamo"];
        if ZONE_B_TOKENS.iter().any(|tok| combined.contains(tok)) {
            let needs_credit = combined.contains("vroid");
            return MotionClipProvenance {
                clip_id: clip_id.to_string(),
                source_dataset: source_dataset.to_string(),
                license_spdx: license_spdx.to_string(),
                zone: MotionProvenanceZone::LocalStageEndUseOnly,
                requires_credit_overlay: needs_credit,
                local_only_path: Some(format!("%LOCALAPPDATA%/louis-vision/local-motions/{clip_id}")),
            };
        }
        const ZONE_A_TOKENS: [&str; 11] = [
            "quaternius",
            "ual",
            "mesh2motion",
            "makehuman",
            "cmu",
            "100style",
            "procedural",
            "louis_core",
            "cc0",
            "apache-2.0",
            "mit",
        ];
        if ZONE_A_TOKENS.iter().any(|tok| combined.contains(tok)) {
            return MotionClipProvenance {
                clip_id: clip_id.to_string(),
                source_dataset: source_dataset.to_string(),
                license_spdx: license_spdx.to_string(),
                zone: MotionProvenanceZone::CoreBundleClean,
                requires_credit_overlay: false,
                local_only_path: None,
            };
        }
        MotionClipProvenance {
            clip_id: clip_id.to_string(),
            source_dataset: source_dataset.to_string(),
            license_spdx: license_spdx.to_string(),
            zone: MotionProvenanceZone::QuarantinedBlocked,
            requires_credit_overlay: false,
            local_only_path: None,
        }
    }

    /// Permits Zone A (`CoreBundleClean`) and local Zone B (`LocalStageEndUseOnly`) in real-time 60 fps Stage Live;
    /// blocks Tier X everywhere.
    pub fn validate_motion_for_stage_live(prov: &MotionClipProvenance) -> Result<(), String> {
        match prov.zone {
            MotionProvenanceZone::CoreBundleClean | MotionProvenanceZone::LocalStageEndUseOnly => Ok(()),
            MotionProvenanceZone::QuarantinedBlocked => Err(format!(
                "motion clip '{}' ({}) blocked in Stage Live: Tier X quarantined license/dataset",
                prov.clip_id, prov.source_dataset
            )),
        }
    }

    /// Strictly permits ONLY Zone A (`CoreBundleClean`) for `:8789` VACE / synthetic training / AI distill;
    /// blocks both Zone B (`Mixamo`/`VRoid`) and Tier X (`SMPL-X`/`AIST++`).
    pub fn validate_motion_for_ai_pipeline(prov: &MotionClipProvenance) -> Result<(), String> {
        match prov.zone {
            MotionProvenanceZone::CoreBundleClean => Ok(()),
            MotionProvenanceZone::LocalStageEndUseOnly => Err(format!(
                "motion clip '{}' ({}) blocked at 0-GPU gate: Zone B LocalStageEndUseOnly cannot enter :8789 VACE or AI distill",
                prov.clip_id, prov.source_dataset
            )),
            MotionProvenanceZone::QuarantinedBlocked => Err(format!(
                "motion clip '{}' ({}) blocked at 0-GPU gate: Tier X quarantined dataset/license",
                prov.clip_id, prov.source_dataset
            )),
        }
    }
}

/// 2-Zone motion provenance isolation (`CoreBundleClean` vs `LocalStageEndUseOnly` vs `QuarantinedBlocked`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionProvenanceZone {
    CoreBundleClean,
    LocalStageEndUseOnly,
    QuarantinedBlocked,
}

/// Provenance classification record for skeletal motion assets (`.vrma` / `.bvh`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionClipProvenance {
    pub clip_id: String,
    pub source_dataset: String,
    pub license_spdx: String,
    pub zone: MotionProvenanceZone,
    pub requires_credit_overlay: bool,
    pub local_only_path: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_roundtrip_matches_raon_zena_tokens() {
        assert_eq!(CharacterEmote::ALL.len(), 14);
        assert_eq!(CharacterEmote::ComicAnger3d.name(), "COMIC_ANGER_3D");
        assert_eq!(
            CharacterEmote::parse("exclaim_3d"),
            Some(CharacterEmote::Exclaim3d)
        );
        let j = serde_json::to_string(&AvatarTrack::Subculture3d).unwrap();
        assert_eq!(j, "\"SUBCULTURE_3D\"");
        let parsed: AvatarTrack = serde_json::from_str("\"CUSTOM_GEN_3D\"").unwrap();
        assert_eq!(parsed, AvatarTrack::CustomGen3d);
        let unk_emo: EmotionState = serde_json::from_str("\"UNKNOWN_MOOD\"").unwrap();
        assert_eq!(unk_emo, EmotionState::Neutral);
        let unk_mot: BodyMotion = serde_json::from_str("\"UNKNOWN_MOVE\"").unwrap();
        assert_eq!(unk_mot, BodyMotion::Idle);
    }

    #[test]
    fn provenance_blocks_kr_excluded_and_rmbg() {
        let bad = AvatarComponentProvenance {
            component_id: "seg".into(),
            license_spdx: "CC-BY-NC-4.0".into(),
            source_repo: "briaai/RMBG-2.0".into(),
            isolated_subprocess: true,
            region_restricted: false,
        };
        assert!(ProvenanceLicensePolicy::validate_component(&bad).is_err());

        let hunyuan = AvatarComponentProvenance {
            component_id: "gen3d".into(),
            license_spdx: "Tencent-Hunyuan-Community".into(),
            source_repo: "tencent/Hunyuan3D-2.1".into(),
            isolated_subprocess: true,
            region_restricted: false,
        };
        assert!(ProvenanceLicensePolicy::validate_component(&hunyuan).is_err());

        let good = AvatarComponentProvenance {
            component_id: "birefnet".into(),
            license_spdx: "MIT".into(),
            source_repo: "ZhengPeng7/BiRefNet".into(),
            isolated_subprocess: true,
            region_restricted: false,
        };
        assert!(ProvenanceLicensePolicy::validate_component(&good).is_ok());
    }

    #[test]
    fn two_zone_motion_provenance_isolates_stage_live_vs_ai_and_tier_x() {
        let zone_a = ProvenanceLicensePolicy::classify_motion_provenance(
            "ual2_dance",
            "quaternius_ual",
            "CC0-1.0",
        );
        assert_eq!(zone_a.zone, MotionProvenanceZone::CoreBundleClean);
        assert!(ProvenanceLicensePolicy::validate_motion_for_stage_live(&zone_a).is_ok());
        assert!(ProvenanceLicensePolicy::validate_motion_for_ai_pipeline(&zone_a).is_ok());

        let zone_b_vroid = ProvenanceLicensePolicy::classify_motion_provenance(
            "vrma_04_wave",
            "vroid_official_sample",
            "End-Use-Only",
        );
        assert_eq!(zone_b_vroid.zone, MotionProvenanceZone::LocalStageEndUseOnly);
        assert!(zone_b_vroid.requires_credit_overlay);
        assert!(ProvenanceLicensePolicy::validate_motion_for_stage_live(&zone_b_vroid).is_ok());
        assert!(ProvenanceLicensePolicy::validate_motion_for_ai_pipeline(&zone_b_vroid).is_err());

        for bad_src in ["aist++_dance", "smpl-x_neutral", "finedance", "ai4animation", "motorica"] {
            let tier_x = ProvenanceLicensePolicy::classify_motion_provenance("bad_clip", bad_src, "CC-BY-NC-4.0");
            assert_eq!(tier_x.zone, MotionProvenanceZone::QuarantinedBlocked);
            assert!(ProvenanceLicensePolicy::validate_motion_for_stage_live(&tier_x).is_err());
            assert!(ProvenanceLicensePolicy::validate_motion_for_ai_pipeline(&tier_x).is_err());
        }
    }
}
