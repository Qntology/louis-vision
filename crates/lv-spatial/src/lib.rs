//! Layer 2 zero-network stereo, live XR Z-Keying, TIPSv2 monocular fallback, and 3D spatial tracking.

pub mod align;
pub mod calib;
pub mod camera;
pub mod decide;
pub mod depth;
pub mod drawn;
pub mod egoexo;
pub mod fit3;
pub mod frame;
pub mod fusion;
pub mod item;
pub mod locate;
pub mod mask_ops;
pub mod motion_iou;
pub mod perforate;
pub mod planar;
pub mod pos2;
pub mod pyramid;
pub mod rgbadn;
pub mod rof;
pub mod stairs;
pub mod stereo;
pub mod tactile_gpis;
pub mod tips;
pub mod track;
pub mod triangulate;
pub mod zkey;

pub use depth::{DepthMetrics, DepthModel, DepthScene, SceneHeads};
pub use frame::{AlphaMatte, DepthKind, DepthMap, Mask, NormalMap, Rgb, SegMap};
pub use locate::{bank_cohesion, gumbel_keff_gate, label_heats_bank_neutral, GemmaSpatialLocator};
pub use perforate::{is_glare_saturated_patch, perforated_gemma_heats, resolve_perforation, ExpansionBudgetGuard, PerforationPolicy};
pub use pyramid::{foreground_depth_no_ground, snap_points_1hop_halo};
pub use stereo::{sgbm, stereo_depth_rgb_direct, stereo_grid, stereo_sigma_z, SgbmCfg, SgbmDepth, StereoOut, StereoRig, StereoStats, StereoTaskStage};
pub use track::{MaskTracker, PointPrompt, RegionCfg, RegionTracker, StereoSpatialPipeline, StereoSpatialTier, TrackedMask};
pub use rgbadn::{
    bake_alpha_dome_rgbadn_plane, classify_camera_deviation_zone, shade_unified_deferred_rgbadn,
    CameraDeviationZone, RgbadnBuffer, RgbadnPixel, MAX_TRI_ELONGATION_RATIO,
    RGBADN_DEPTH_HALF_RANGE_M,
};
pub use zkey::{
    bake_rgbad_with_jfa, finalize_post_vae_stage_frame, finalize_post_vae_stage_frame_with_face_guard,
    DecomposedZBg, FinalizedStageFrame, HaringSnapPalette, IpcbStageLighting6, L2BlackoutFlag,
    PerformerTrack3D, RgbadFrame, SandboxBackground, SandboxKeyOut, SandboxZKeyTracker, ZKeyCfg,
    ZKeyLayer3,
};
