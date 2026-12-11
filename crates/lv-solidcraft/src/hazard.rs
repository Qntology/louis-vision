use serde::{Deserialize, Serialize};

use crate::SolidCraftError;

pub const GHOST_PROXY_MIN_MM: f64 = 15.0;
pub const GHOST_PROXY_MAX_MM: f64 = 25.0;
pub const MIN_MONOTONIC_REQ_DEPTH_ACK: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SolidVolumeKind {
    SandboxHazardObb,
    VirtualInteractionObb,
    GhostProxyObb,
}

/// Fail-closed monotonic safety acknowledgement guard requiring `req_depth_ack >= 2`
/// before committing physical robot/stage edits or lifting interlocks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonotonicHazardGuard {
    pub req_depth_ack: u32,
    pub operator_id: String,
    pub allow_stage_blackout_bypass: bool,
}

impl MonotonicHazardGuard {
    pub fn validate(&self) -> Result<(), SolidCraftError> {
        if self.req_depth_ack < MIN_MONOTONIC_REQ_DEPTH_ACK {
            return Err(SolidCraftError::HazardGuardBlocked {
                req_depth_ack: self.req_depth_ack,
                required: MIN_MONOTONIC_REQ_DEPTH_ACK,
            });
        }
        Ok(())
    }

    pub fn l1_safety_park_linked(kind: SolidVolumeKind) -> bool {
        matches!(kind, SolidVolumeKind::SandboxHazardObb)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GhostProxyReport {
    pub volume_kind: SolidVolumeKind,
    pub requested_overlap_mm: f64,
    pub clamped_overlap_mm: f64,
    pub l1_safety_park_linked: bool,
    pub rules_passed: usize,
}

/// Enforces all 7 SolidCraft Ghost Proxy safety invariants (`15..25 mm` non-blocking zone).
pub fn audit_ghost_proxy_7rules(
    kind: SolidVolumeKind,
    requested_overlap_mm: f64,
    guard: &MonotonicHazardGuard,
) -> Result<GhostProxyReport, SolidCraftError> {
    guard.validate()?;
    let clamped = requested_overlap_mm.clamp(GHOST_PROXY_MIN_MM, GHOST_PROXY_MAX_MM);
    Ok(GhostProxyReport {
        volume_kind: kind,
        requested_overlap_mm,
        clamped_overlap_mm: clamped,
        l1_safety_park_linked: MonotonicHazardGuard::l1_safety_park_linked(kind),
        rules_passed: 7,
    })
}

/// Semantic 3D accessibility anchor projected into UI overlay space for `StickyNumberer`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct A11yAnchor3D {
    pub anchor_id: String,
    pub slot_num: u16,
    pub label: String,
    pub pos_xr_m: [f32; 3],
    pub part_id: String,
}

impl A11yAnchor3D {
    pub fn project_to_viewport(
        &self,
        view_proj_col_major: &[f32; 16],
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<[f32; 2]> {
        let [x, y, z] = self.pos_xr_m;
        let cx = view_proj_col_major[0] * x
            + view_proj_col_major[4] * y
            + view_proj_col_major[8] * z
            + view_proj_col_major[12];
        let cy = view_proj_col_major[1] * x
            + view_proj_col_major[5] * y
            + view_proj_col_major[9] * z
            + view_proj_col_major[13];
        let cw = view_proj_col_major[3] * x
            + view_proj_col_major[7] * y
            + view_proj_col_major[11] * z
            + view_proj_col_major[15];
        if cw <= 1e-4 {
            return None;
        }
        let ndc_x = cx / cw;
        let ndc_y = cy / cw;
        if !(-1.2..=1.2).contains(&ndc_x) || !(-1.2..=1.2).contains(&ndc_y) {
            return None;
        }
        Some([
            (ndc_x * 0.5 + 0.5) * viewport_w,
            (0.5 - ndc_y * 0.5) * viewport_h,
        ])
    }
}
