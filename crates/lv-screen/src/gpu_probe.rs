//! Single-frame GPU acceleration surface probe (`ProbeOnGpuAccel`) to immediately demote
//! flat GPU-rendered windows/canvases (`GpuFlat2D`) without loading 3D weights.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuSurfaceClass {
    Confirmed2D,
    GpuFlat2D,
    Planar2_5D,
    True3D,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GpuProbeFeatures {
    pub gpu_accelerated: bool,
    pub perspective_vanishing_score: f32,
    pub surface_normal_variance: f32,
    pub parallax_disparity_px: f32,
    pub interactive_2d_control_ratio: f32,
}

/// Classifies a single capture frame into `Confirmed2D`, `GpuFlat2D` (immediate demotion),
/// `Planar2_5D`, or `True3D`. Non-finite geometric signals safely demote to flat 2D.
pub fn classify_gpu_surface_single_frame(f: GpuProbeFeatures) -> GpuSurfaceClass {
    if !f.gpu_accelerated {
        return GpuSurfaceClass::Confirmed2D;
    }
    let norm_var = if f.surface_normal_variance.is_finite() { f.surface_normal_variance } else { 0.0 };
    let parallax = if f.parallax_disparity_px.is_finite() { f.parallax_disparity_px } else { 0.0 };
    let vanish = if f.perspective_vanishing_score.is_finite() { f.perspective_vanishing_score } else { 0.0 };
    if norm_var >= 0.12 || parallax >= 6.0 {
        GpuSurfaceClass::True3D
    } else if vanish >= 0.25 || norm_var >= 0.03 {
        GpuSurfaceClass::Planar2_5D
    } else {
        GpuSurfaceClass::GpuFlat2D
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_frame_probe_demotes_flat_gpu_surfaces_immediately() {
        assert_eq!(
            classify_gpu_surface_single_frame(GpuProbeFeatures {
                gpu_accelerated: false,
                perspective_vanishing_score: 0.9,
                surface_normal_variance: 0.5,
                parallax_disparity_px: 12.0,
                interactive_2d_control_ratio: 0.2,
            }),
            GpuSurfaceClass::Confirmed2D
        );
        // Chromium/Electron hardware-accelerated flat page -> immediate GpuFlat2D demotion
        assert_eq!(
            classify_gpu_surface_single_frame(GpuProbeFeatures {
                gpu_accelerated: true,
                perspective_vanishing_score: 0.02,
                surface_normal_variance: 0.005,
                parallax_disparity_px: 0.0,
                interactive_2d_control_ratio: 0.95,
            }),
            GpuSurfaceClass::GpuFlat2D
        );
        assert_eq!(
            classify_gpu_surface_single_frame(GpuProbeFeatures {
                gpu_accelerated: true,
                perspective_vanishing_score: 0.40,
                surface_normal_variance: 0.02,
                parallax_disparity_px: 1.0,
                interactive_2d_control_ratio: 0.4,
            }),
            GpuSurfaceClass::Planar2_5D
        );
        assert_eq!(
            classify_gpu_surface_single_frame(GpuProbeFeatures {
                gpu_accelerated: true,
                perspective_vanishing_score: 0.65,
                surface_normal_variance: 0.22,
                parallax_disparity_px: 9.5,
                interactive_2d_control_ratio: 0.1,
            }),
            GpuSurfaceClass::True3D
        );
    }
}
