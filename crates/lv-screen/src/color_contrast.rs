//! Canvas color-picker HEX/RGB readout and immediate WCAG 2.1 relative-luminance contrast calculation.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

fn srgb_channel_linear(u: u8) -> f64 {
    let c = u as f64 / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.1 relative luminance `L in [0.0, 1.0]`.
pub fn relative_luminance_srgb(c: RgbColor) -> f64 {
    0.2126 * srgb_channel_linear(c.r)
        + 0.7152 * srgb_channel_linear(c.g)
        + 0.0722 * srgb_channel_linear(c.b)
}

/// WCAG 2.1 contrast ratio `(L1 + 0.05) / (L2 + 0.05)` in `[1.0, 21.0]`.
pub fn wcag_contrast_ratio(fg: RgbColor, bg: RgbColor) -> f64 {
    let l1 = relative_luminance_srgb(fg);
    let l2 = relative_luminance_srgb(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Structured non-visual color & contrast readout suitable for canvas color pickers (`FactsOnly`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorContrastReadout {
    pub fg_hex: String,
    pub bg_hex: String,
    pub fg_rgb: [u8; 3],
    pub bg_rgb: [u8; 3],
    pub contrast_ratio: f64,
    pub aa_normal_pass: bool,
    pub aa_large_or_ui_pass: bool,
    pub aaa_normal_pass: bool,
    pub facts_only_ko: String,
}

pub fn inspect_canvas_color_pair(fg: RgbColor, bg: RgbColor) -> ColorContrastReadout {
    let fg_hex = fg.hex();
    let bg_hex = bg.hex();
    let ratio = wcag_contrast_ratio(fg, bg);
    let aa_normal_pass = ratio >= 4.5;
    let aa_large_or_ui_pass = ratio >= 3.0;
    let aaa_normal_pass = ratio >= 7.0;
    let status = if aa_normal_pass {
        "AA 본문 통과"
    } else if aa_large_or_ui_pass {
        "대형·UI 통과, 본문 미달"
    } else {
        "대비 미달"
    };
    let facts_only_ko = format!(
        "전경 {} ({}, {}, {}), 배경 {} ({}, {}, {}), 명도비 {:.2}:1 ({})",
        fg_hex, fg.r, fg.g, fg.b, bg_hex, bg.r, bg.g, bg.b, ratio, status
    );
    ColorContrastReadout {
        fg_hex,
        bg_hex,
        fg_rgb: [fg.r, fg.g, fg.b],
        bg_rgb: [bg.r, bg.g, bg.b],
        contrast_ratio: ratio,
        aa_normal_pass,
        aa_large_or_ui_pass,
        aaa_normal_pass,
        facts_only_ko,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wcag_contrast_pairs_match_specification() {
        let black = RgbColor { r: 0, g: 0, b: 0 };
        let white = RgbColor { r: 255, g: 255, b: 255 };
        let slate_dark = RgbColor { r: 0x1E, g: 0x29, b: 0x3B };
        let slate_mid = RgbColor { r: 0x94, g: 0xA3, b: 0xB8 };

        let bw = inspect_canvas_color_pair(black, white);
        assert!((bw.contrast_ratio - 21.0).abs() < 1e-6);
        assert!(bw.aa_normal_pass && bw.aa_large_or_ui_pass && bw.aaa_normal_pass);

        let dark_out = inspect_canvas_color_pair(slate_dark, white);
        assert!(dark_out.contrast_ratio > 14.0 && dark_out.aa_normal_pass);

        let mid_out = inspect_canvas_color_pair(slate_mid, white);
        assert!(mid_out.contrast_ratio < 3.0 && !mid_out.aa_large_or_ui_pass);
        assert_eq!(mid_out.fg_hex, "#94A3B8");
    }
}
