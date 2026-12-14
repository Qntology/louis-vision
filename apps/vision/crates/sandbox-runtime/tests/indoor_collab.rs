//! Indoor humanoid/forklift collaboration smoke contracts.
//!
//! This suite is deliberately small and deterministic: it pins the safety
//! contracts that the Phase 1 patches changed, without requiring a rendered
//! warehouse run. The full W01–W04 scenarios build on these contracts.

use sandbox_core::act::constrained::{evaluate_squat_protect, SquatProtectInput};
use sandbox_core::act::grasp::{self, PreloadMassEstimator, ReleaseInput};
use sandbox_core::act::{fork, material::ItemMaterial, reach};
use sandbox_core::balance::Body;
use sandbox_core::nn::CanonicalForm;
use sandbox_core::{BaseKind, BodyPlan, FingerCount, SandboxConfig, Surface, Tier};
use sandbox_runtime::vision::{CrossCheck, Sighting};
use sandbox_world::clear::YieldOffset;

fn standard_truck() -> Body {
    Body::new(&BodyPlan::standard(), BaseKind::Wheel, FingerCount::Five)
}

fn standard_humanoid() -> Body {
    Body::new(&BodyPlan::standard(), BaseKind::HumanFoot, FingerCount::Five)
}

#[test]
fn the_rated_payload_is_a_hard_capacity_clamp() {
    let truck = standard_truck();
    assert!(fork::check(&truck, 622.0, [1.2, 0.8, 0.8], 0.15, 0.0).is_ok());
    let over = fork::check(&truck, 1_050.0, [1.2, 0.8, 0.8], 0.15, 0.0);
    assert!(over.is_err(), "1,050 kg must not pass a 1,000 kg rated truck: {over:?}");
}

#[test]
fn a_set_down_above_the_mast_is_an_error_not_a_silent_clamp() {
    let truck = standard_truck();
    let r = fork::set_down(&truck, 1.2, 30.0, [1.2, 0.8, 0.8], 2.2, 30.0);
    assert!(!r.outcome.ok);
    assert_eq!(r.outcome.code.as_deref(), Some("fork_too_high"));
}

#[test]
fn a_high_shelf_release_refuses_instead_of_ghost_placing() {
    let humanoid = standard_humanoid();
    let r = grasp::release(&ReleaseInput {
        body: &humanoid,
        material: ItemMaterial::Cardboard,
        mass_kg: 5.0,
        size_m: [0.30, 0.30, 0.30],
        ground: Surface::Firm,
        surface_z_m: 2.200,
        cargo_kg: 5.0,
        aim_sigma_m: 0.0,
        two_arms: false,
        seed: 7,
    });
    assert!(!r.outcome.ok);
    assert_eq!(r.outcome.code.as_deref(), Some("reach_refused"));
}

#[test]
fn a_neckless_truck_still_gets_the_carriage_camera_stop() {
    let noneck = BodyPlan {
        morph: sandbox_core::morph::Morphology::named("wheel_noneck").expect("wheel_noneck"),
        ..BodyPlan::standard()
    };
    let body = Body::new(&noneck, BaseKind::Wheel, FingerCount::Five);
    let r = fork::pick(
        &body,
        body.dims.fork_rest_m,
        fork::standoff_x(&body, 0.50),
        4.2,
        [0.50, 0.14, 0.14],
        0.0,
        0.0,
        0.0,
    );
    assert!(r.outcome.ok, "{:?}", r.outcome);
    assert_eq!(r.metric("rider_aim"), Some(0.0), "no neck: no rider aim");
    assert!(r.metric("blocked_share").is_some(), "the carriage camera must still stop the slide");
    assert!(
        r.events.iter().any(|e| e.kind == "fork_cam_blocked" && e.label_ko.contains("탑승자 없이")),
        "the no-rider path must log the carriage-camera-only check: {:?}",
        r.events.iter().map(|e| (&e.kind, &e.label_ko)).collect::<Vec<_>>()
    );
}

#[test]
fn compact_and_standard_forklifts_map_to_the_canonical_forklift_form() {
    let compact = Body::new(&BodyPlan::named("wheel_lift").expect("wheel_lift"), BaseKind::Wheel, FingerCount::Five);
    assert_eq!(CanonicalForm::from_body(&compact, false).id, "wheel_forklift");
    let standard = standard_truck();
    assert_eq!(CanonicalForm::from_body(&standard, false).id, "wheel_forklift");
    let humanoid = Body::new(&BodyPlan::uniform(Tier::Mid), BaseKind::HumanFoot, FingerCount::Five);
    assert_eq!(CanonicalForm::from_body(&humanoid, false).id, "humanfoot_5f");

    // A mast/deck/truck torso on a standard wheel base is not a forklift humanoid form.
    for form in ["mast_gripper", "deck_gripper", "truck"] {
        let body = Body::new(
            &BodyPlan {
                morph: sandbox_core::morph::Morphology::named(form).expect(form),
                ..BodyPlan::standard()
            },
            BaseKind::Wheel,
            FingerCount::Five,
        );
        assert_ne!(
            CanonicalForm::from_body(&body, false).id,
            "wheel_forklift",
            "{form} must not be folded into the forklift form"
        );
    }
}

fn sight(camera: &'static str, at: (f32, f32)) -> Sighting {
    Sighting {
        tick: 1,
        camera,
        drop: 7,
        label_ko: "상자".into(),
        half_m: 0.15,
        ok: true,
        matched: true,
        score: Some(0.9),
        at: Some(at),
        sigma_m: Some(0.01),
        range_m: Some(1.0),
        depth_m: Some(1.0),
        bbox: None,
        reason: None,
        neck_deg: 0.0,
        pitch_deg: 0.0,
        depth_source: None,
        depth_sigma_m: None,
        depth_valid: None,
        item: None,
    }
}

#[test]
fn a_neckless_cross_check_is_a_w01_n2_hard_fail() {
    let no_rider = CrossCheck::new(7);
    assert!(!no_rider.rider_aim_ok());
    assert!(!no_rider.eval_gate_ok(), "W01-N2 must fail when no rider aim was recorded");
    assert!(!no_rider.eval_pick_complete_ok());
}

#[test]
fn cross_check_gate_rejects_disagree_rider_only_and_missing_recheck() {
    let rider = sight("head", (1.00, 0.0));
    let fork = sight("fork", (1.01, 0.0));
    let recheck = sight("head", (1.01, 0.0));
    let agree = CrossCheck {
        rider: Some(rider.clone()),
        fork: Some(fork.clone()),
        fork_vs_rider: Some((0.01, 0.08)),
        recheck: Some(recheck.clone()),
        recheck_vs_fork: Some((0.01, 0.08)),
        ..CrossCheck::new(7)
    };
    assert!(agree.eval_gate_ok());
    assert!(agree.eval_pick_complete_ok());

    let disagree = CrossCheck { fork_vs_rider: Some((0.20, 0.08)), ..agree.clone() };
    assert!(!disagree.eval_gate_ok(), "a 20 cm stereo disagreement must fail");
    assert!(!disagree.eval_pick_complete_ok());

    let rider_only = CrossCheck { fork: None, fork_vs_rider: None, ..agree.clone() };
    assert!(!rider_only.eval_gate_ok(), "the fork camera must see the item");
    assert!(!rider_only.eval_pick_complete_ok());

    let missing_recheck = CrossCheck { recheck: None, recheck_vs_fork: None, ..agree };
    assert!(missing_recheck.eval_gate_ok(), "the entry gate does not need the re-check yet");
    assert!(!missing_recheck.eval_pick_complete_ok(), "completion requires a successful re-check");
}

#[test]
fn w01_preload_hides_the_true_mass_until_lift_off() {
    let mut est = PreloadMassEstimator::new(2.0, false, 2.5);
    assert!((est.estimate_kg() - 2.0).abs() < 1e-5);
    let before = est.observe(0.05, 3.0, 29.4, false);
    assert!((before - 2.0).abs() < 1e-5, "preload must not reveal 3 kg");
    let after = est.observe(0.11, 4.5, 29.4, true);
    assert!((after - 29.4 / 9.81).abs() < 0.05 && est.lifted);
}

#[test]
fn w01_shelf_height_reaches_the_first_and_second_levels() {
    let body = standard_humanoid();
    let hand = SandboxConfig::preset(FingerCount::Five).build().expect("hand").scaled(body.dims.k);
    for surface_z in [0.152, 0.914] {
        let inp = grasp::GraspInput::front(
            &body,
            &hand,
            ItemMaterial::Cardboard,
            6.0,
            [0.30, 0.30, 0.30],
            Surface::Firm,
            true,
            0.0,
            0.0,
            9,
        )
        .with_surface_z(surface_z);
        let r = grasp::grasp(&inp);
        println!("shelf grasp at {surface_z:.3} m: {:?} {:?}", r.outcome.code, r.outcome.reason_ko);
        assert!(r.outcome.ok, "shelf grasp at {surface_z:.3} m failed: {:?}", r.outcome);
    }
}

#[test]
fn w01_pallet_entry_uses_the_projected_depth_not_max() {
    let truck = standard_truck();
    let long = fork::pick_with_entry(
        &truck,
        truck.dims.fork_rest_m,
        fork::standoff_x(&truck, 1.2),
        622.0,
        [1.2, 0.8, 0.8],
        0.0,
        0.15,
        0.0,
        0.0,
    );
    let short = fork::pick_with_entry(
        &truck,
        truck.dims.fork_rest_m,
        fork::standoff_x(&truck, 0.8),
        622.0,
        [1.2, 0.8, 0.8],
        std::f32::consts::FRAC_PI_2,
        0.15,
        0.0,
        0.0,
    );
    let long_x = long.metric("load_x_m").expect("long entry load_x");
    let short_x = short.metric("load_x_m").expect("short entry load_x");
    assert!((long_x - 1.4395).abs() < 2e-3, "long entry load_x: {long_x}");
    assert!((short_x - 1.2395).abs() < 2e-3, "short entry load_x: {short_x}");
    assert!((long_x - short_x - 0.2).abs() < 2e-3, "the projection must move the load centre by 20 cm");
    assert!((fork::fork_protrusion_m(&truck, 0.8) - 0.35).abs() < 1e-4);
    assert!(!fork::clears_eur1_long_side(0.0));
    assert!(fork::clears_eur1_long_side(fork::EUR1_BOTTOM_BOARD_M));

    // 1.2 m face entry: insertion depth 0.8 m, 22 mm bottom board, 0.350 m protrusion.
    let long_board = fork::check_pallet_entry(&truck, [1.2, 0.144, 0.8], std::f32::consts::FRAC_PI_2, 0.0, 0.35);
    assert!(long_board.is_err(), "the long-side 22 mm board must block a floor-level tine");
    assert_eq!(
        fork::pallet_entry_side([1.2, 0.144, 0.8], std::f32::consts::FRAC_PI_2),
        fork::PalletEntrySide::LongBottomBoard
    );
    assert!(fork::check_pallet_entry(
        &truck,
        [1.2, 0.144, 0.8],
        std::f32::consts::FRAC_PI_2,
        fork::EUR1_BOTTOM_BOARD_M,
        0.35,
    )
    .is_ok());
    assert!(fork::check_pallet_entry(
        &truck,
        [1.2, 0.144, 0.8],
        std::f32::consts::FRAC_PI_2,
        fork::EUR1_BOTTOM_BOARD_M,
        0.34,
    )
    .is_err(), "0.350 m protrusion must exceed a 0.34 m rear clearance");

    // 0.8 m face entry: insertion depth 1.2 m, open to the floor, no protrusion.
    assert_eq!(
        fork::pallet_entry_side([1.2, 0.144, 0.8], 0.0),
        fork::PalletEntrySide::ShortOpenFloor
    );
    assert!(fork::check_pallet_entry(&truck, [1.2, 0.144, 0.8], 0.0, 0.020, 0.0).is_ok());
    assert!(fork::check_pallet_entry(&truck, [1.2, 0.144, 0.8], 0.0, 0.080, 0.0).is_err(), "the 100 mm pocket ceiling must be enforced");

    let diagonal = fork::check_pallet_entry(&truck, [1.2, 0.144, 0.8], 20.0_f32.to_radians(), 0.022, 0.5);
    assert!(diagonal.is_err(), "a 20 deg diagonal entry must fail the pallet-axis gate");

    let small_yaw = fork::check_pallet_entry(
        &truck,
        [1.2, 0.144, 0.8],
        (90.0_f32 + 3.0).to_radians(),
        0.022,
        0.34,
    );
    assert!(small_yaw.is_err(), "3 deg yaw must not under-report the 0.349 m protrusion");

    let down_short = fork::set_down_with_entry(
        &truck,
        1.2,
        30.0,
        [1.2, 0.8, 0.8],
        std::f32::consts::FRAC_PI_2,
        0.144,
        30.0,
    );
    assert!(down_short.outcome.ok, "{:?}", down_short.outcome);
    assert!((down_short.metric("load_x_m").expect("set-down load_x") - 1.2395).abs() < 2e-3);
}

#[test]
fn w04_two_meter_aisle_needs_both_robots_to_yield() {
    let aisle = 2.0;
    let truck_half = 0.414;
    let human_half = 0.2955;
    let truck_x = 0.75;
    let human_x = 1.6045;
    let truck_right = truck_x + truck_half;
    let human_left = human_x - human_half;
    let fixed_gap = human_left - truck_right;
    assert!(fixed_gap < 0.15, "a truck fixed at 0.75 m leaves only {fixed_gap:.3} m");

    let truck_yield_x = 0.55;
    let truck_right_yield = truck_yield_x + truck_half;
    let mutual = human_left - truck_right_yield;
    let truck_wall = truck_yield_x - truck_half;
    let human_wall = aisle - human_x - human_half;
    assert!(truck_wall >= 0.10 - 1e-4 && human_wall >= 0.10 - 1e-4, "wall margins: {truck_wall:.3}/{human_wall:.3}");
    assert!(mutual > 0.15, "both-yield mutual gap: {mutual:.3}");
}

#[test]
fn w04_yield_offset_splits_the_deficit_between_both_robots() {
    let fixed_gap = 0.1405;
    let yield_offset = YieldOffset::between(fixed_gap, 0.15);
    assert!((yield_offset.gap_after(fixed_gap) - 0.15).abs() < 1e-4, "both yield to the required gap");
    assert!(YieldOffset::between(0.20, 0.15).shift_m == 0.0, "an already-open gap needs no shift");
}

#[test]
fn w03_heavy_box_release_uses_two_arms() {
    let body = standard_humanoid();
    let mut outcomes = Vec::new();
    for two_arms in [false, true] {
        let r = grasp::release(&ReleaseInput {
            body: &body,
            material: ItemMaterial::Cardboard,
            mass_kg: 12.0,
            size_m: [0.40, 0.30, 0.40],
            ground: Surface::Firm,
            surface_z_m: 0.914,
            cargo_kg: 12.0,
            aim_sigma_m: 0.0,
            two_arms,
            seed: 11,
        });
        outcomes.push((two_arms, r.outcome.ok, r.outcome.code.clone(), r.outcome.reason_ko.clone()));
    }
    println!("12 kg release at 0.914 m: {outcomes:?}");
    assert!(outcomes.iter().any(|(two, ok, _, _)| *two && *ok), "two-arm release must be available");
}

#[test]
fn w02_squat_protect_and_first_shelf_reach_contracts() {
    let safe = evaluate_squat_protect(&SquatProtectInput {
        trunk_pitch_deg: 8.5,
        head_overhang_m: 0.15,
        knee_flex_deg: 24.0,
        overhang_ceiling_m: 0.22,
    });
    assert!(safe.safe);
    let stoop = evaluate_squat_protect(&SquatProtectInput {
        trunk_pitch_deg: 38.0,
        head_overhang_m: 0.40,
        knee_flex_deg: 10.0,
        overhang_ceiling_m: 0.22,
    });
    assert!(!stoop.safe, "the 38 deg stoop must fail the head-overhang gate");

    let wheel = Body::new(&BodyPlan::uniform(Tier::Mid), BaseKind::Wheel, FingerCount::Five);
    let plan = reach::plan(
        &wheel,
        &reach::ReachGoal {
            palm_z: 0.152 + 0.12 + reach::PALM_CLEARANCE_M,
            half_len_m: 0.15,
            load_kg: 6.0,
            two_arms: true,
            cargo_kg: 0.0,
        },
    );
    assert!(
        !plan.ok,
        "the kneeless wheel_5f base must refuse the 152 mm first shelf under SquatProtect: {plan:?}"
    );
}
