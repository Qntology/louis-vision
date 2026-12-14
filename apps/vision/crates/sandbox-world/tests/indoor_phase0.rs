//! Phase 0 probes for the indoor humanoid/forklift collaboration work.
//!
//! These tests do not change engine behaviour. They pin the numbers that the
//! later phases must use: the standard 1 t truck's static tip margin, the real
//! footprint widths, the cargo-ride slip under an oil-film profile, the
//! canonical-form mapping, and the current fork/release failure paths.

use sandbox_core::act::carry::{ride, LoadSpec, LoadState};
use sandbox_core::act::fork;
use sandbox_core::act::grasp::{self, ReleaseInput};
use sandbox_core::act::material::ItemMaterial;
use sandbox_core::balance::Body;
use sandbox_core::nn::CanonicalForm;
use sandbox_core::{BaseKind, BodyPlan, FingerCount, Surface, Tier};
use sandbox_world::clear::Footprint;

fn standard_truck() -> Body {
    Body::new(&BodyPlan::standard(), BaseKind::Wheel, FingerCount::Five)
}

fn compact_humanoid() -> Body {
    Body::new(&BodyPlan::uniform(Tier::Mid), BaseKind::HumanFoot, FingerCount::Five)
}

fn standard_humanoid() -> Body {
    Body::new(&BodyPlan::standard(), BaseKind::HumanFoot, FingerCount::Five)
}

#[test]
fn phase0_standard_truck_static_tip_and_payload_capacity() {
    let body = standard_truck();
    println!(
        "standard truck: mass {:.1} kg, support {:.3} x {:.3} m, tines {:.2} m, mast {:.0} N, payload {:?}",
        body.mass_kg(),
        body.support_len_m,
        body.support_width_m,
        body.dims.tine_len_m,
        body.dims.mast_force_n,
        body.dims.payload_kg
    );

    // EUR-1 pallet plus 600 kg of boxes, entered from the 1.2 m side.
    let fit = fork::check(&body, 622.0, [1.2, 0.8, 0.8], 0.15, 0.0).expect("622 kg pallet fits the 1 t truck");
    println!(
        "622 kg @ 1.2 m entry: tip_ratio {:.3}, capacity {:.1} kg, load_x {:.3} m",
        fit.tip_ratio, fit.capacity_kg, fit.load_x_m
    );
    assert!(fit.tip_ratio > fork::TIP_MIN, "622 kg must be inside the static tip gate: {fit:?}");

    let short = fork::check_with_entry(&body, 622.0, [1.2, 0.8, 0.8], std::f32::consts::FRAC_PI_2, 0.15, 0.0)
        .expect("622 kg pallet entered from its 0.8 m side");
    println!(
        "622 kg @ 0.8 m entry: tip_ratio {:.3}, load_x {:.3} m",
        short.tip_ratio, short.load_x_m
    );
    assert!((short.load_x_m - 1.2395).abs() < 2e-3, "0.8 m entry load centre: {}", short.load_x_m);
    assert!(short.tip_ratio > fit.tip_ratio, "short-side entry is less conservative than the max projection");

    // The capacity must clamp to the rated payload, not only to the tip/mast limit.
    let over = fork::check(&body, 1_050.0, [1.2, 0.8, 0.8], 0.15, 0.0);
    println!("1050 kg @ 1.2 m entry: {over:?}");
    assert!(over.is_err(), "1,050 kg exceeds the 1,000 kg rated payload");
}

#[test]
fn phase0_footprint_widths_for_compact_and_standard_bodies() {
    for (name, body) in [
        ("compact humanoid", compact_humanoid()),
        ("standard humanoid", standard_humanoid()),
        ("compact truck", Body::new(&BodyPlan::uniform(Tier::Mid), BaseKind::Wheel, FingerCount::Five)),
        ("standard truck", standard_truck()),
    ] {
        let fp = Footprint::of(&body);
        println!(
            "{name}: half_w {:.4} m (full {:.4} m), front {:.4}, rear {:.4}, hull {:.4}, sweep {:.4}",
            fp.half_w_m,
            fp.half_w_m * 2.0,
            fp.front_m,
            fp.rear_m,
            fp.hull_m,
            fp.sweep_m()
        );
    }

    let compact = Footprint::of(&compact_humanoid());
    let standard = Footprint::of(&standard_humanoid());
    assert!((compact.half_w_m - 0.24).abs() < 1e-3, "compact half width: {}", compact.half_w_m);
    assert!((standard.half_w_m - 0.2955).abs() < 2e-3, "standard half width: {}", standard.half_w_m);
}

#[test]
fn phase0_oil_film_slip_under_braking() {
    let body = standard_truck();
    let spec = LoadSpec::oil_film_tines(&body.dims, 82.0, 1.2);

    let dt = 1.0 / 60.0;
    let v0 = 2.8_f32;
    let brake = -2.5_f32;
    let brake_s = v0 / -brake;
    let mut st = LoadState::default();
    let mut lost = None;
    let mut t = 0.0;
    while t < brake_s {
        let r = ride(&spec, st, [brake, 0.0], 0.0, dt);
        st = r.state;
        lost = r.lost;
        if lost.is_some() {
            break;
        }
        t += dt;
    }
    while lost.is_none() && t < brake_s + 2.0 {
        let r = ride(&spec, st, [0.0, 0.0], 0.0, dt);
        st = r.state;
        lost = r.lost;
        t += dt;
    }
    println!(
        "oil film: mu_s {:.2}, mu_k {:.2}, tilt {:.2} m/s2, v0 {:.1}, brake {:.1}: shift {:.3} m, lost {:?}, t {:.2} s",
        spec.mu_s,
        spec.mu_k,
        spec.tilt_back_mps2,
        v0,
        brake,
        st.shift[0],
        lost,
        t
    );
    assert!(st.shift[0] > 0.015, "oil-film load must slip past the 15 mm gate: {st:?}");
}

#[test]
fn phase0_canonical_form_mapping() {
    for (name, body) in [
        ("compact humanoid", compact_humanoid()),
        ("standard humanoid", standard_humanoid()),
        ("compact wheel_lift", Body::new(&BodyPlan::named("wheel_lift").expect("wheel_lift"), BaseKind::Wheel, FingerCount::Five)),
        ("standard truck", standard_truck()),
    ] {
        let form = CanonicalForm::from_body(&body, false);
        println!(
            "{name}: plan {:?}, base {:?}, fingers {:?} -> canonical {} (plan {}, base {:?})",
            body.plan.id(),
            body.base,
            body.fingers,
            form.id,
            form.plan,
            form.base
        );
    }

    let lift = Body::new(&BodyPlan::named("wheel_lift").expect("wheel_lift"), BaseKind::Wheel, FingerCount::Five);
    assert_eq!(
        CanonicalForm::from_body(&lift, false).id,
        "wheel_forklift",
        "compact wheel_lift must map to the canonical forklift form"
    );
    let truck = standard_truck();
    assert_eq!(
        CanonicalForm::from_body(&truck, false).id,
        "wheel_forklift",
        "the standard 1 t truck must not fall back to wheel_5f"
    );
}

#[test]
fn phase0_release_and_set_down_failure_paths() {
    let humanoid = standard_humanoid();
    let release = grasp::release(&ReleaseInput {
        body: &humanoid,
        material: ItemMaterial::Cardboard,
        mass_kg: 5.0,
        size_m: [0.30, 0.30, 0.30],
        ground: Surface::Firm,
        surface_z_m: 1.676,
        cargo_kg: 5.0,
        aim_sigma_m: 0.0,
        two_arms: false,
        seed: 7,
    });
    println!(
        "release at 1.676 m: ok {}, code {:?}, reason {:?}",
        release.outcome.ok, release.outcome.code, release.outcome.reason_ko
    );
    assert!(!release.outcome.ok, "a release that cannot reach 1.676 m must not report a ghost placement");

    let truck = standard_truck();
    let set_down = fork::set_down(&truck, 1.2, 30.0, [1.2, 0.8, 0.8], 2.2, 30.0);
    println!(
        "set_down at 2.2 m: ok {}, code {:?}, reason {:?}, fork_m {:?}",
        set_down.outcome.ok,
        set_down.outcome.code,
        set_down.outcome.reason_ko,
        set_down.metric("fork_m")
    );
    assert!(!set_down.outcome.ok, "a set-down above the 2.00 m mast limit must fail instead of silently clamping");
    assert_eq!(set_down.outcome.code.as_deref(), Some("fork_too_high"));
}
