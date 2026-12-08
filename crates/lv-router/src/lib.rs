//! Layer 3 offline cryptographic vault and model residency router for `louis-vision`.

pub mod cross_app_coord;
pub mod residency_router;
pub mod vault;

pub use cross_app_coord::{
    CrossAppCoordinator, CrossAppPrivacySync, GpuLeaseState, MobileSkinKind, SidecarLeasePhase,
    SidecarVramReport, DESKTOP_ANCHOR_LOCK, STAGE_PINNED_LOUIS_CAP_MB,
};

pub use residency_router::{
    route_surface_dimension, CacheAccessMode, DimensionRouteDecision, ResidencyRouter, RouteTarget, RouterError,
    SpeculativeHeadlessLease, SurfaceDimensionTier, SPECULATIVE_HEADLESS_TTL_S,
};
pub use vault::{
    DeviceRole, ProtectedKey, VaultController, VaultError, VaultState, RECOVERY_WORDS,
};
