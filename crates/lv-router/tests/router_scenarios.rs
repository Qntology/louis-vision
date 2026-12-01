//! End-to-end Tier 1 residency & dimension-gate routing scenarios:
//! 1. Flat GPU canvases demote to Planar2D without 3D weight loading + 45s speculative .urdf lease reclaims 100% VRAM
//! 2. CounterKiosk N2SF clearance + ReadOnly non-eviction guarantees

use std::sync::Arc;

use candle_core::Device;
use lv_core::residency::{Action, Group, Loaded, ModelId, Phase, QwenTier, Residency, ResidencyMode};
use lv_router::{
    route_surface_dimension, CacheAccessMode, DeviceRole, ResidencyRouter, RouteTarget, RouterError,
    SpeculativeHeadlessLease, SurfaceDimensionTier, SPECULATIVE_HEADLESS_TTL_S,
};

#[test]
fn scenario_dimension_gate_demotes_flat_gpu_and_reclaims_urdf_vram_after_45s() {
    for tier in [SurfaceDimensionTier::Confirmed2D, SurfaceDimensionTier::GpuFlat2D] {
        let d = route_surface_dimension(tier);
        assert_eq!(d.target, RouteTarget::Planar2D);
        assert!(!d.requires_3d_weights);
    }
    for tier in [SurfaceDimensionTier::Planar2_5D, SurfaceDimensionTier::True3D] {
        let d = route_surface_dimension(tier);
        assert_eq!(d.target, RouteTarget::Spatial3D);
        assert!(d.requires_3d_weights);
    }

    assert_eq!(SPECULATIVE_HEADLESS_TTL_S, 45);
    let mut lease = SpeculativeHeadlessLease::new("wheelchair_rig.urdf", 768 * 1024 * 1024, 1_000);
    assert!(!lease.is_expired(1_044));
    assert_eq!(lease.reclaim_if_expired(1_044), 0);
    assert!(lease.is_expired(1_045));
    assert_eq!(lease.reclaim_if_expired(1_045), 768 * 1024 * 1024);
    assert!(lease.reclaimed);
    // Subsequent sweeps are idempotent (0 double-reclaim)
    assert_eq!(lease.reclaim_if_expired(1_200), 0);
}

#[test]
fn scenario_kiosk_blocks_heavy_models_while_allowing_siglip2_and_nano08b() {
    let res = Residency::shared(Device::Cpu, 2048, ResidencyMode::StrictSwap);
    let router = ResidencyRouter::new(Arc::clone(&res));

    let vis = Phase::new("screen", [Group::Vision]);
    let nano = Phase::new("nano", [Group::blocks(0..1)]);
    let heavy = Phase::new("heavy", [Group::blocks(0..4)]);

    assert!(router
        .acquire_for_role(DeviceRole::CounterKiosk, CacheAccessMode::ReadWrite, ModelId::Siglip2, &vis, None, |g| {
            Ok(Arc::new(Loaded::empty(g, 512)))
        })
        .is_ok());

    assert!(matches!(
        router.acquire_for_role(
            DeviceRole::CounterKiosk,
            CacheAccessMode::ReadWrite,
            ModelId::Qwen35(QwenTier::Heavy4B),
            &heavy,
            None,
            |g| Ok(Arc::new(Loaded::empty(g, 1024))),
        ),
        Err(RouterError::KioskForbidden { .. })
    ));

    // ReadOnly lookup misses do not evict or reload resident slots
    assert!(matches!(
        router.acquire(CacheAccessMode::ReadOnly, ModelId::Qwen35(QwenTier::Nano08B), &nano, None, |_| unreachable!()),
        Err(RouterError::ReadOnlyMiss { .. })
    ));
    let releases = res
        .lock()
        .unwrap()
        .transitions()
        .iter()
        .filter(|t| t.action == Action::Release)
        .count();
    assert_eq!(releases, 0);

    // Kiosk permits Nano08B once explicitly acquired in ReadWrite mode
    assert!(router
        .acquire_for_role(
            DeviceRole::CounterKiosk,
            CacheAccessMode::ReadWrite,
            ModelId::Qwen35(QwenTier::Nano08B),
            &nano,
            None,
            |g| Ok(Arc::new(Loaded::empty(g, 384))),
        )
        .is_ok());
}
