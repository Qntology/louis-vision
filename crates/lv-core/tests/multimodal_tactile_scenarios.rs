//! End-to-end Tier 1 verification of `GemmaEmbedder` 768d multimodal encoders across all 5
//! modalities (`Text`, `Image`/`Video`, `Audio`, `TactileCurvature`, `AudioVibro4kHz`).

use lv_core::gemma_embed::{cosine, GemmaEmbedder, GemmaPart, OUTPUT_DIM};
use lv_core::gemma_vision::RgbImage;

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn gemma_embedder_supports_all_five_modalities_and_tactile_vibro_normalization() {
    assert_send_sync::<GemmaEmbedder>();

    let emb = GemmaEmbedder::deterministic_for_tests(2026_0501);
    assert_eq!(emb.output_dim(), OUTPUT_DIM);
    assert_eq!(emb.space_tag(), "embeddinggemma-2-det-768-v1");

    // Empty tactile/vibro vectors produce finite zero vectors without panicking
    let empty_t = emb.embed_tactile_curvature(&[]).unwrap();
    let empty_v = emb.embed_audio_vibro_4khz(&[]).unwrap();
    assert_eq!(empty_t.len(), 768);
    assert!(empty_t.iter().all(|&x| x == 0.0));
    assert!(empty_v.iter().all(|&x| x == 0.0));

    let img = RgbImage::new(8, 8, vec![180u8; 8 * 8 * 3]).unwrap();
    let pcm = vec![0.12f32; 3_200];
    let tactile_grid = [
        0.0f32, 0.1, 0.1, 0.0,
        0.1, 2.2, 2.1, 0.1,
        0.1, 2.0, 2.3, 0.1,
        0.0, 0.1, 0.1, 0.0,
    ];
    let vibro_spec = [0.2f32, 0.3, 1.8, 0.4, 0.1, 0.05, 0.02, 0.01];

    for v in [
        emb.embed_text("steady center pad grip").unwrap(),
        emb.embed_image(&img).unwrap(),
        emb.embed_audio(&pcm).unwrap(),
        emb.embed_tactile_curvature(&tactile_grid).unwrap(),
        emb.embed_audio_vibro_4khz(&vibro_spec).unwrap(),
        emb.embed_parts(&[
            GemmaPart::Image(&img),
            GemmaPart::TactileCurvature(&tactile_grid),
            GemmaPart::AudioVibro4kHz(&vibro_spec),
        ])
        .unwrap(),
    ] {
        assert_eq!(v.len(), 768);
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-4, "norm={norm}");
    }
}

#[test]
fn tactile_curvature_and_vibro_4khz_separate_firm_grip_from_incipient_slip() {
    let emb = GemmaEmbedder::deterministic_for_tests(77);

    let grip_a = [
        0.0f32, 0.0, 0.0, 0.0,
        0.0, 3.0, 3.0, 0.0,
        0.0, 3.0, 3.0, 0.0,
        0.0, 0.0, 0.0, 0.0,
    ];
    let grip_a_noisy = [
        0.0f32, 0.05, 0.0, 0.0,
        0.0, 2.9, 3.1, 0.02,
        0.0, 3.05, 2.95, 0.0,
        0.0, 0.0, 0.03, 0.0,
    ];
    let slip_edge = [
        2.8f32, 2.5, 0.1, 0.0,
        2.6, 0.2, 0.0, 0.0,
        0.1, 0.0, 0.0, 2.9,
        0.0, 0.0, 2.7, 3.2,
    ];

    let va = emb.embed_tactile_curvature(&grip_a).unwrap();
    let va2 = emb.embed_tactile_curvature(&grip_a_noisy).unwrap();
    let vb = emb.embed_tactile_curvature(&slip_edge).unwrap();
    assert!(cosine(&va, &va2) > 0.96, "similar tactile grips should align: {}", cosine(&va, &va2));
    assert!(cosine(&va, &vb) < 0.30, "edge slip should separate from center grip: {}", cosine(&va, &vb));

    // Low-frequency damped contact vs high-frequency 4 kHz chatter slip spectrum
    let tap_low: Vec<f32> = (0..32).map(|i| if i < 6 { 3.2 - 0.3 * i as f32 } else { 0.02 }).collect();
    let tap_low_2: Vec<f32> = (0..32).map(|i| if i < 6 { 3.0 - 0.28 * i as f32 } else { 0.03 }).collect();
    let chatter_hi: Vec<f32> = (0..32).map(|i| if i >= 22 { 2.8 } else { 0.04 }).collect();

    let vt1 = emb.embed_audio_vibro_4khz(&tap_low).unwrap();
    let vt2 = emb.embed_audio_vibro_4khz(&tap_low_2).unwrap();
    let vh = emb.embed_audio_vibro_4khz(&chatter_hi).unwrap();
    assert!(cosine(&vt1, &vt2) > 0.95);
    assert!(cosine(&vt1, &vh) < 0.25);

    // Multi-part fused tactile + 4kHz embedding preserves firm-vs-slip discrimination
    let fused_firm = emb
        .embed_parts(&[GemmaPart::TactileCurvature(&grip_a), GemmaPart::AudioVibro4kHz(&tap_low)])
        .unwrap();
    let fused_firm_noisy = emb
        .embed_parts(&[GemmaPart::TactileCurvature(&grip_a_noisy), GemmaPart::AudioVibro4kHz(&tap_low_2)])
        .unwrap();
    let fused_slip = emb
        .embed_parts(&[GemmaPart::TactileCurvature(&slip_edge), GemmaPart::AudioVibro4kHz(&chatter_hi)])
        .unwrap();
    assert!(cosine(&fused_firm, &fused_firm_noisy) > 0.95);
    assert!(cosine(&fused_firm, &fused_slip) < 0.30);
}
