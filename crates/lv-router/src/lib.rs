//! Layer 3 offline cryptographic vault and model residency router for `louis-vision`.

pub mod cross_app_coord;
pub mod residency_router;
pub mod vault;
pub mod wave_scheduler;

pub use cross_app_coord::{
    CrossAppCoordinator, CrossAppPrivacySync, GpuLeaseState, MobileSkinKind, SidecarLeasePhase,
    SidecarVramReport, VideoBakeYield, DESKTOP_ANCHOR_LOCK, LOUIS_BASE2B_MB,
    RX6600_MASTER_YIELD_FREE_MIB, RX6600_PREVIEW_YIELD_FREE_MIB, RX6600_VRAM_MIB,
    STAGE_PINNED_LOUIS_CAP_MB, VISION_TOWER_IDLE_MB,
};

pub use residency_router::{
    route_surface_dimension, CacheAccessMode, DimensionRouteDecision, ResidencyRouter, RouteTarget, RouterError,
    SpeculativeHeadlessLease, SurfaceDimensionTier, SPECULATIVE_HEADLESS_TTL_S,
};
pub use vault::{
    DeviceRole, ProtectedKey, VaultController, VaultError, VaultState, RECOVERY_WORDS,
};
