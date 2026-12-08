//! XR Stage DMX 6-scenario presets and Dual-Space 9-slot palette (`S1..S6`).
//!
//! Every UI swatch/badge foreground color is verified to achieve WCAG AAA contrast
//! (`>= 7.96:1`) against the dark console surface `#0F1218`.

use serde::{Deserialize, Serialize};

pub const CONSOLE_BG_HEX: &str = "#0F1218";
pub const CONSOLE_BG_RGB: [u8; 3] = [15, 18, 24];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageScenarioId {
    S1,
    S2,
    S3,
    S4,
    S5,
    S6,
}

impl StageScenarioId {
    pub const ALL: [Self; 6] = [Self::S1, Self::S2, Self::S3, Self::S4, Self::S5, Self::S6];

    pub fn from_str_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "S1" | "CONCERT_OPENING" => Some(Self::S1),
            "S2" | "CLUB_LASER" => Some(Self::S2),
            "S3" | "BROADCAST_KEY" => Some(Self::S3),
            "S4" | "IDOL_DANCE" => Some(Self::S4),
            "S5" | "DRAMA_SOFT" => Some(Self::S5),
            "S6" | "FINALE_FULL" => Some(Self::S6),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::S1 => "S1",
            Self::S2 => "S2",
            Self::S3 => "S3",
            Self::S4 => "S4",
            Self::S5 => "S5",
            Self::S6 => "S6",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageScenarioPreset {
    pub id: StageScenarioId,
    pub slug: &'static str,
    pub label_ko: &'static str,
    pub bpm: f32,
    pub dimmer_16bit: u16,
    pub key_rgb: [u8; 3],
    pub laser_armed: bool,
    pub robospot_locked: bool,
    pub palette_slot: u8,
}

pub const STAGE_SCENARIOS: [StageScenarioPreset; 6] = [
    StageScenarioPreset {
        id: StageScenarioId::S1,
        slug: "concert_opening",
        label_ko: "S1 콘서트 오프닝",
        bpm: 120.0,
        dimmer_16bit: 55_705,
        key_rgb: [255, 206, 108],
        laser_armed: false,
        robospot_locked: true,
        palette_slot: 2,
    },
    StageScenarioPreset {
        id: StageScenarioId::S2,
        slug: "club_laser",
        label_ko: "S2 클럽 레이저",
        bpm: 128.0,
        dimmer_16bit: 58_982,
        key_rgb: [110, 242, 255],
        laser_armed: true,
        robospot_locked: false,
        palette_slot: 4,
    },
    StageScenarioPreset {
        id: StageScenarioId::S3,
        slug: "broadcast_key",
        label_ko: "S3 방송 키라이트",
        bpm: 96.0,
        dimmer_16bit: 51_117,
        key_rgb: [214, 232, 255],
        laser_armed: false,
        robospot_locked: true,
        palette_slot: 3,
    },
    StageScenarioPreset {
        id: StageScenarioId::S4,
        slug: "idol_dance",
        label_ko: "S4 아이돌 댄스",
        bpm: 132.0,
        dimmer_16bit: 60_292,
        key_rgb: [255, 138, 238],
        laser_armed: true,
        robospot_locked: true,
        palette_slot: 5,
    },
    StageScenarioPreset {
        id: StageScenarioId::S5,
        slug: "drama_soft",
        label_ko: "S5 드라마 소프트",
        bpm: 74.0,
        dimmer_16bit: 31_456,
        key_rgb: [202, 168, 255],
        laser_armed: false,
        robospot_locked: true,
        palette_slot: 8,
    },
    StageScenarioPreset {
        id: StageScenarioId::S6,
        slug: "finale_full",
        label_ko: "S6 피날레 풀",
        bpm: 136.0,
        dimmer_16bit: 65_535,
        key_rgb: [255, 224, 118],
        laser_armed: true,
        robospot_locked: true,
        palette_slot: 9,
    },
];

pub fn scenario_preset(id: StageScenarioId) -> &'static StageScenarioPreset {
    STAGE_SCENARIOS
        .iter()
        .find(|p| p.id == id)
        .unwrap_or(&STAGE_SCENARIOS[0])
}

/// Causal phrase recipe branching from a scenario (3-theses / 6-axioms non-overlapping phrase arcs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhraseRecipe {
    pub phrase_idx: u32,
    pub start_ms: u32,
    pub end_ms: u32,
    pub thesis: &'static str,
    pub phaser_depth: f32,
    pub palette_slot: u8,
    pub robospot_follow: bool,
}

pub fn scenario_phrase_recipes(id: StageScenarioId) -> Vec<PhraseRecipe> {
    let preset = scenario_preset(id);
    vec![
        PhraseRecipe {
            phrase_idx: 0,
            start_ms: 0,
            end_ms: 8_000,
            thesis: "build",
            phaser_depth: 0.35,
            palette_slot: preset.palette_slot,
            robospot_follow: preset.robospot_locked,
        },
        PhraseRecipe {
            phrase_idx: 1,
            start_ms: 8_000,
            end_ms: 16_000,
            thesis: "drop",
            phaser_depth: 0.85,
            palette_slot: ((preset.palette_slot % 9) + 1),
            robospot_follow: true,
        },
        PhraseRecipe {
            phrase_idx: 2,
            start_ms: 16_000,
            end_ms: 24_000,
            thesis: "release",
            phaser_depth: 0.25,
            palette_slot: preset.palette_slot,
            robospot_follow: preset.robospot_locked,
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DualSpacePaletteSlot {
    pub slot: u8,
    pub name: &'static str,
    pub ui_fg_hex: &'static str,
    pub ui_fg_rgb: [u8; 3],
    pub dmx_rgb: [u8; 3],
    pub kelvin_or_hue: &'static str,
}

pub const DUAL_SPACE_PALETTE_9: [DualSpacePaletteSlot; 9] = [
    DualSpacePaletteSlot { slot: 1, name: "Key White", ui_fg_hex: "#F5F8FF", ui_fg_rgb: [245, 248, 255], dmx_rgb: [255, 252, 248], kelvin_or_hue: "6500K" },
    DualSpacePaletteSlot { slot: 2, name: "Warm Amber", ui_fg_hex: "#FFCE6C", ui_fg_rgb: [255, 206, 108], dmx_rgb: [255, 178, 64], kelvin_or_hue: "2700K" },
    DualSpacePaletteSlot { slot: 3, name: "Daylight Ice", ui_fg_hex: "#D6E8FF", ui_fg_rgb: [214, 232, 255], dmx_rgb: [210, 230, 255], kelvin_or_hue: "5600K" },
    DualSpacePaletteSlot { slot: 4, name: "Neon Cyan", ui_fg_hex: "#6EF2FF", ui_fg_rgb: [110, 242, 255], dmx_rgb: [0, 225, 255], kelvin_or_hue: "190deg" },
    DualSpacePaletteSlot { slot: 5, name: "Stage Magenta", ui_fg_hex: "#FF8AEE", ui_fg_rgb: [255, 138, 238], dmx_rgb: [255, 42, 210], kelvin_or_hue: "312deg" },
    DualSpacePaletteSlot { slot: 6, name: "Acid Lime", ui_fg_hex: "#B2FA78", ui_fg_rgb: [178, 250, 120], dmx_rgb: [130, 255, 48], kelvin_or_hue: "96deg" },
    DualSpacePaletteSlot { slot: 7, name: "Coral Red", ui_fg_hex: "#FF948E", ui_fg_rgb: [255, 148, 142], dmx_rgb: [255, 58, 48], kelvin_or_hue: "4deg" },
    DualSpacePaletteSlot { slot: 8, name: "Violet Beam", ui_fg_hex: "#CAA8FF", ui_fg_rgb: [202, 168, 255], dmx_rgb: [158, 92, 255], kelvin_or_hue: "268deg" },
    DualSpacePaletteSlot { slot: 9, name: "Gold Strobe", ui_fg_hex: "#FFE076", ui_fg_rgb: [255, 224, 118], dmx_rgb: [255, 212, 72], kelvin_or_hue: "3200K" },
];

fn srgb_channel_to_linear(c: u8) -> f64 {
    let v = (c as f64) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(rgb: [u8; 3]) -> f64 {
    0.2126 * srgb_channel_to_linear(rgb[0])
        + 0.7152 * srgb_channel_to_linear(rgb[1])
        + 0.0722 * srgb_channel_to_linear(rgb[2])
}

pub fn wcag_contrast_ratio(fg: [u8; 3], bg: [u8; 3]) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Frosted glass HUD effective composite surface (`rgba(20, 24, 32, 0.72)` over `#0F1218`).
pub const GLASS_SURFACE_RGB: [u8; 3] = [19, 22, 30];

/// 10 WCAG AAA XR semantic foreground tokens audited >= 8.97:1 on both `#0F1218` and `#13161E`.
pub const XR_VIDEO_UI_TOKENS_10: [(&str, [u8; 3]); 10] = [
    ("--lv-obb-hazard-fg", [255, 155, 155]),   // #FF9B9B
    ("--lv-obb-virtual-fg", [94, 234, 212]),   // #5EEAD4
    ("--lv-obb-proxy-fg", [216, 180, 254]),    // #D8B4FE
    ("--lv-xr-ok-fg", [110, 231, 183]),        // #6EE7B7
    ("--lv-xr-warn-fg", [252, 211, 77]),       // #FCD34D
    ("--lv-xr-busy-fg", [125, 211, 252]),      // #7DD3FC
    ("--lv-xr-accent-fg", [147, 197, 253]),    // #93C5FD
    ("--lv-xr-muted-fg", [203, 213, 225]),     // #CBD5E1
    ("--lv-xr-jfa-fg", [253, 186, 116]),       // #FDBA74
    ("--lv-xr-zkey-fg", [240, 171, 252]),      // #F0ABFC
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xr_video_tokens_10_meet_wcag_aaa_on_console_and_glass() {
        for (name, rgb) in XR_VIDEO_UI_TOKENS_10 {
            let cr_bg = wcag_contrast_ratio(rgb, CONSOLE_BG_RGB);
            let cr_glass = wcag_contrast_ratio(rgb, GLASS_SURFACE_RGB);
            assert!(
                cr_bg >= 7.96 && cr_glass >= 7.96,
                "token {name} failed AAA gate: #0F1218={cr_bg:.2}, #13161E={cr_glass:.2}"
            );
        }
    }

    #[test]
    fn all_six_scenarios_and_nine_palette_slots_meet_wcag_aaa() {
        assert_eq!(STAGE_SCENARIOS.len(), 6);
        assert_eq!(DUAL_SPACE_PALETTE_9.len(), 9);
        for s in STAGE_SCENARIOS {
            let ratio = wcag_contrast_ratio(s.key_rgb, CONSOLE_BG_RGB);
            assert!(
                ratio >= 7.96,
                "scenario {} ({}) contrast {ratio:.2} < 7.96",
                s.id.code(),
                s.label_ko
            );
        }
        // KineticSplitLed v2.1 fixed UI accent (#FF8C58 -> [255, 140, 88]) meets WCAG AAA >= 7.96:1
        assert!(wcag_contrast_ratio([255, 140, 88], CONSOLE_BG_RGB) >= 7.96);
        for slot in DUAL_SPACE_PALETTE_9 {
            let ratio = wcag_contrast_ratio(slot.ui_fg_rgb, CONSOLE_BG_RGB);
            assert!(
                ratio >= 7.96,
                "palette slot {} ({}) contrast {ratio:.2} < 7.96 against {}",
                slot.slot,
                slot.name,
                CONSOLE_BG_HEX
            );
        }
    }
}
