//! End-to-end Tier 1 screen scenarios covering:
//! 1. Repeating small spinner suppression preserving wide action controls + clean privacy purge/reprime
//! 2. Canvas color-picker WCAG 2.1 contrast readouts, single-frame GPU flat demotion, and sync stamps

use lv_screen::{
    classify_gpu_surface_single_frame, extract_rois, inspect_canvas_color_pair, GpuProbeFeatures, GpuSurfaceClass,
    LogLumSensor, MonotonicCaptureStamp, PurgableSensor, RgbColor, ScreenGeometry, SpinnerSuppressor,
};

fn solid_bgra(w: usize, h: usize, luma: u8) -> Vec<u8> {
    let mut buf = vec![luma; w * h * 4];
    for px in buf.chunks_exact_mut(4) {
        px[3] = 255;
    }
    buf
}

fn paint_rect(buf: &mut [u8], w: usize, x0: usize, y0: usize, rw: usize, rh: usize, luma: u8) {
    for y in y0..(y0 + rh) {
        for x in x0..(x0 + rw) {
            let idx = (y * w + x) * 4;
            buf[idx..idx + 3].fill(luma);
        }
    }
}

#[test]
fn scenario_spinner_suppression_preserves_action_controls_and_purges_on_lockdown() {
    let (w, h) = (640usize, 480usize);
    let screen = ScreenGeometry::new(w as u32, h as u32);
    let mut sensor = LogLumSensor::new(w, h, 0.15);
    let mut suppressor = SpinnerSuppressor::default();

    let base = solid_bgra(w, h, 24);
    let mut spinner_only = base.clone();
    // 16x16 spinner stays within single 32x32 tile (0,0) -> ROI width/height = 32 px <= 64 px
    paint_rect(&mut spinner_only, w, 8, 8, 16, 16, 235);

    let mut spinner_plus_banner = spinner_only.clone();
    // Wide 160x48 action banner at (200, 120) exceeds spinner size cap and must survive
    paint_rect(&mut spinner_plus_banner, w, 200, 120, 160, 48, 220);

    // Frame 0: prime baseline (0 ROIs)
    let st0 = sensor.process_bgra(&base);
    assert!(extract_rois(&st0, &screen, 4).is_empty());

    // Frames 1..=2: oscillating spinner appears twice before hitting repeat threshold (3)
    for step in 0..2 {
        let frame = if step % 2 == 0 { &spinner_only } else { &base };
        let st = sensor.process_bgra(frame);
        let (kept, sup) = suppressor.filter_rois(extract_rois(&st, &screen, 4));
        assert_eq!((kept.len(), sup), (1, 0), "frame {}: spinner before threshold", step + 1);
    }

    // Frame 3: spinner repeats 3rd time and is suppressed, while new 160x48 banner survives
    let st3 = sensor.process_bgra(&spinner_plus_banner);
    let (kept3, sup3) = suppressor.filter_rois(extract_rois(&st3, &screen, 4));
    assert_eq!(sup3, 1, "expected spinning busy glyph suppressed to 0 badges");
    assert_eq!(kept3.len(), 1, "wide action banner must survive");
    assert!(kept3[0].bbox.x0 >= 190.0 && (kept3[0].bbox.x1 - kept3[0].bbox.x0) >= 128.0);

    // Privacy lockdown zeroizes both sensor and spinner suppressor cleanly; recovery frame reprimes with 0 diffs
    sensor.purge_privacy_residue();
    suppressor.purge_privacy_residue();
    assert!(!sensor.is_primed());
    let reprime = sensor.process_bgra(&base);
    assert!(extract_rois(&reprime, &screen, 4).is_empty());
    assert!(sensor.is_primed());
}

#[test]
fn scenario_canvas_color_picker_wcag_and_gpu_flat_demotion() {
    let white = RgbColor { r: 255, g: 255, b: 255 };
    let slate_text = RgbColor { r: 0x1E, g: 0x29, b: 0x3B };
    let slate_muted = RgbColor { r: 0x94, g: 0xA3, b: 0xB8 };
    let black = RgbColor { r: 0, g: 0, b: 0 };

    let ok = inspect_canvas_color_pair(slate_text, white);
    assert_eq!(ok.fg_hex, "#1E293B");
    assert!(ok.aa_normal_pass && ok.aa_large_or_ui_pass && ok.contrast_ratio > 14.0);
    assert!(ok.facts_only_ko.contains("#1E293B") && ok.facts_only_ko.contains("#FFFFFF"));

    let fail = inspect_canvas_color_pair(slate_muted, white);
    assert!(!fail.aa_normal_pass && !fail.aa_large_or_ui_pass && fail.contrast_ratio < 3.0);

    let max_c = inspect_canvas_color_pair(black, white);
    assert!((max_c.contrast_ratio - 21.0).abs() < 1e-6 && max_c.aaa_normal_pass);

    // Single-frame ProbeOnGpuAccel surface dimension gate
    assert_eq!(
        classify_gpu_surface_single_frame(GpuProbeFeatures {
            gpu_accelerated: false,
            perspective_vanishing_score: 0.5,
            surface_normal_variance: 0.4,
            parallax_disparity_px: 10.0,
            interactive_2d_control_ratio: 0.5,
        }),
        GpuSurfaceClass::Confirmed2D
    );
    assert_eq!(
        classify_gpu_surface_single_frame(GpuProbeFeatures {
            gpu_accelerated: true,
            perspective_vanishing_score: 0.01,
            surface_normal_variance: 0.004,
            parallax_disparity_px: 0.2,
            interactive_2d_control_ratio: 0.92,
        }),
        GpuSurfaceClass::GpuFlat2D
    );
    assert_eq!(
        classify_gpu_surface_single_frame(GpuProbeFeatures {
            gpu_accelerated: true,
            perspective_vanishing_score: 0.35,
            surface_normal_variance: 0.02,
            parallax_disparity_px: 1.5,
            interactive_2d_control_ratio: 0.4,
        }),
        GpuSurfaceClass::Planar2_5D
    );
    assert_eq!(
        classify_gpu_surface_single_frame(GpuProbeFeatures {
            gpu_accelerated: true,
            perspective_vanishing_score: 0.80,
            surface_normal_variance: 0.25,
            parallax_disparity_px: 8.0,
            interactive_2d_control_ratio: 0.1,
        }),
        GpuSurfaceClass::True3D
    );

    // Monotonic sync stamp within dynamics (1.0 ms) and vision (5.0 ms) budgets
    let tight = MonotonicCaptureStamp { frame_seq: 12, monotonic_us: 200_000, sync_pulse_offset_us: 650 };
    assert!(tight.sync_offset_within_ms(1.0) && tight.sync_offset_within_ms(5.0));
    let drifted = MonotonicCaptureStamp { frame_seq: 13, monotonic_us: 233_000, sync_pulse_offset_us: 6_200 };
    assert!(!drifted.sync_offset_within_ms(1.0) && !drifted.sync_offset_within_ms(5.0));
}
