//! Gaze before the hand. People look at what they are about to pick up before the hand moves, and keep looking at it
//! while they reach: the eyes land on the target about 0.5–1 s ahead of the hand and stay there until it is in hand
//! (Land & Hayhoe, Vision Res. 41, 2001; Pelz & Canosa, Vision Res. 41, 2001, "look-ahead fixations"). A robot
//! whose eyes are a head camera does the same with its neck: it pitches the head until the object sits in the middle of
//! the image (the waist takes what the neck cannot), holds still long enough to see it, and keeps the object in view
//! while the body bends down to it.

use crate::balance::Body;
use crate::kin::{self, KinLoads, KinPose};

use super::{min_jerk, ActEvent, ActKind, ActRollout, ActSample, Outcome, Part, MIN_JERK_PEAK, SAMPLE_S};

pub const HEAD_CAMERA_MOUNT_DEG: f32 = -12.0;
pub const HEAD_PEAK_DPS: f32 = 150.0;
pub const LOOK_MIN_S: f32 = 0.15;
pub const FIXATE_S: f32 = 0.35;
pub const SYNC_FREEZE_NECKED_MIN_S: f32 = 0.15;
pub const SYNC_FREEZE_FIXED_MIN_S: f32 = 0.45;
pub const SYNC_FREEZE_MAX_BLUR_PX: f32 = 28.0;
pub const SYNC_FREEZE_MAX_BLUR_RAD: f32 = 0.00545;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicGazeTarget {
    pub pan_deg: f32,
    pub tilt_deg: f32,
    pub pursuit_rate_dps: f32,
    pub lookahead_m: f32,
}

/// 60 fps dynamic gaze predictor combining vestibulo-ocular reflex (VOR) pitch/yaw
/// cancellation, smooth pursuit tracking, and speed-scaled curve look-ahead.
pub fn lead_dynamic(
    body: &Body,
    from: &KinPose,
    rel_target_xyz: [f32; 3],
    target_vel_xyz: [f32; 3],
    ego_speed_mps: f32,
    ego_yaw_rate_rps: f32,
    vor_pitch_err_deg: f32,
) -> DynamicGazeTarget {
    let dt = 1.0f32 / 60.0;
    let lookahead_m = (ego_speed_mps.max(0.0) * 0.45).clamp(0.15, 1.8);
    let px = (rel_target_xyz[0] + target_vel_xyz[0] * dt + lookahead_m * 0.15).max(0.10);
    let py = rel_target_xyz[1] + target_vel_xyz[1] * dt;
    let pz = rel_target_xyz[2] + target_vel_xyz[2] * dt;
    let (max_pitch, max_pan) = body.head_range_deg();
    let vor_yaw_comp_deg = -ego_yaw_rate_rps.to_degrees() * dt;
    let pan_deg = if max_pan > 0.0 {
        (py.atan2(px).to_degrees() + vor_yaw_comp_deg).clamp(-max_pan, max_pan)
    } else {
        0.0
    };
    let tilt_base = aim_neck(body, from, px, pz);
    let tilt_deg = if max_pitch > 0.0 {
        (tilt_base - vor_pitch_err_deg).clamp(-max_pitch, max_pitch)
    } else {
        0.0
    };
    let pursuit_rate_dps = ((target_vel_xyz[1].atan2(px)).to_degrees() / dt.max(1e-3)).clamp(-HEAD_PEAK_DPS, HEAD_PEAK_DPS);
    DynamicGazeTarget { pan_deg, tilt_deg, pursuit_rate_dps, lookahead_m }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncFreezeToken {
    pub has_neck_pan_tilt: bool,
    pub hold_duration_s: f32,
    pub blur_px: f32,
    pub f_rgb_px: f32,
    pub blur_rad: f32,
    pub admitted: bool,
}

pub fn evaluate_sync_freeze(
    has_neck_pan_tilt: bool,
    hold_duration_s: f32,
    blur_px: f32,
    f_rgb_px: f32,
) -> SyncFreezeToken {
    let min_hold = if has_neck_pan_tilt { SYNC_FREEZE_NECKED_MIN_S } else { SYNC_FREEZE_FIXED_MIN_S };
    let safe_f = f_rgb_px.max(1.0);
    let blur_rad = blur_px / safe_f;
    let admitted = hold_duration_s.is_finite()
        && blur_px.is_finite()
        && hold_duration_s >= min_hold
        && blur_px < SYNC_FREEZE_MAX_BLUR_PX
        && blur_rad <= SYNC_FREEZE_MAX_BLUR_RAD;
    SyncFreezeToken { has_neck_pan_tilt, hold_duration_s, blur_px, f_rgb_px, blur_rad, admitted }
}

pub fn can_aim(body: &Body) -> bool {
    body.head_range_deg().0 > 0.0
}

/// The neck angle that puts the point (`x` forward, `z` up, body frame) in the middle of the head camera's image.
pub fn aim_neck(body: &Body, pose: &KinPose, x: f32, z: f32) -> f32 {
    let max = body.head_range_deg().0;
    let trunk = if body.head_on_trunk() { pose.trunk_deg() } else { 0.0 };
    let mut neck = pose.neck_deg;
    for _ in 0..3 {
        let eye = kin::head_camera(body, &KinPose { neck_deg: neck, ..*pose }).pos;
        let below = (eye[2] - z).atan2(x - eye[0]).to_degrees();
        neck = (below + HEAD_CAMERA_MOUNT_DEG - trunk).clamp(-max, max);
    }
    neck
}

/// How far the aim falls short of the centre of the image when the neck is at its limit (deg, 0 when it reaches).
pub fn aim_shortfall_deg(body: &Body, pose: &KinPose, x: f32, z: f32) -> f32 {
    let trunk = if body.head_on_trunk() { pose.trunk_deg() } else { 0.0 };
    let eye = kin::head_camera(body, pose).pos;
    let below = (eye[2] - z).atan2(x - eye[0]).to_degrees();
    (below + HEAD_CAMERA_MOUNT_DEG - trunk - pose.neck_deg).max(0.0)
}

/// The pose that looks at the point from where `from` stands: the neck first, the waist for the rest.
pub fn look_pose(body: &Body, from: &KinPose, x: f32, z: f32) -> KinPose {
    let mut p = KinPose { neck_deg: aim_neck(body, from, x, z), ..*from };
    let short = aim_shortfall_deg(body, &p, x, z);
    if short > 1.0 {
        let rom = kin::Rom::of(body);
        if rom.waist_max > 0.0 {
            p.waist_deg = (p.waist_deg + short).min(rom.waist_max);
        } else if body.legged() && rom.hip_flex_max > 0.0 {
            p.pelvis_deg = (p.pelvis_deg + short).min(0.5 * rom.hip_flex_max);
        }
        p.neck_deg = aim_neck(body, &p, x, z);
    }
    p
}

pub fn shift_s(body: &Body, from: &KinPose, to: &KinPose) -> f32 {
    let peak = body.head.neck.speed_rad_s.to_degrees().min(HEAD_PEAK_DPS).max(30.0);
    let turn = (to.neck_deg - from.neck_deg).abs().max((to.trunk_deg() - from.trunk_deg()).abs() * 2.0);
    (MIN_JERK_PEAK * turn / peak).max(LOOK_MIN_S)
}

fn sample(body: &Body, t: f32, phase: &'static str, pose: KinPose, object: [f32; 3]) -> ActSample {
    let r = kin::solve_fast(body, &pose, &KinLoads::default());
    ActSample { t, phase, pose, loads: KinLoads::default(), margin: r.margin, zmp: r.zmp, com: r.com, peak_ratio: r.worst().map_or(0.0, |j| j.ratio), grip: None, object: Some(object) }
}

/// Head shift ("look") and the hold to see ("check"), appended after `t0`. Returns the pose that looks and the end time.
pub fn lead(body: &Body, from: &KinPose, object: [f32; 3], t0: f32, samples: &mut Vec<ActSample>, events: &mut Vec<ActEvent>) -> (KinPose, f32) {
    let to = look_pose(body, from, object[0], object[2]);
    let t_look = shift_s(body, from, &to);
    let n = (t_look / SAMPLE_S).ceil().max(1.0) as usize;
    for i in 0..=n {
        let u = min_jerk(i as f32 / n as f32);
        samples.push(sample(body, t0 + i as f32 * t_look / n as f32, "look", KinPose::lerp(from, &to, u), object));
    }
    let t_fix = t0 + t_look;
    let waist = (to.trunk_deg() - from.trunk_deg()).abs() > 0.5;
    let label = if waist {
        format!("시선 고정: 목 {:.0}° · 허리 {:.0}° 숙여 물건을 화면 가운데에", to.neck_deg, to.trunk_deg())
    } else {
        format!("시선 고정: 목 {:.0}° 숙여 물건을 화면 가운데에", to.neck_deg)
    };
    events.push(ActEvent::new(t_fix, "gaze_fix", label, &[Part::Neck], Some(to.neck_deg), true));
    let m = (FIXATE_S / SAMPLE_S).ceil().max(1.0) as usize;
    for i in 1..=m {
        samples.push(sample(body, t_fix + i as f32 * FIXATE_S / m as f32, "check", to, object));
    }
    let t_end = t_fix + FIXATE_S;
    events.push(ActEvent::new(t_end, "vision_check", format!("응시 {:.2} s: 머리 카메라로 물건을 확인", FIXATE_S), &[Part::Neck], Some(FIXATE_S), true));
    (to, t_end)
}

/// A look by itself: from `from`, at the point (`x` forward, `y` left, `z` up) — the act that a pick-up starts from.
pub fn look(body: &Body, from: &KinPose, object: [f32; 3]) -> ActRollout {
    if !can_aim(body) {
        let s = vec![sample(body, 0.0, "check", *from, object)];
        return ActRollout { kind: ActKind::Look, samples: s, events: vec![], outcome: Outcome::fail("no_neck", "목·카메라 틸트 관절이 없어 고개를 숙여 볼 수 없음"), duration_s: 0.0, metrics: vec![], notes: vec![] };
    }
    let mut from = *from;
    if object[1].abs() > 1e-3 {
        let pan_max = body.head_range_deg().1;
        from.neck_pan_deg = object[1].atan2(object[0].max(0.05)).to_degrees().clamp(-pan_max, pan_max);
    }
    let (mut samples, mut events) = (Vec::new(), Vec::new());
    let (to, t) = lead(body, &from, object, 0.0, &mut samples, &mut events);
    let metrics = vec![("neck_deg", to.neck_deg), ("trunk_deg", to.trunk_deg()), ("look_s", t - FIXATE_S), ("fixate_s", FIXATE_S), ("duration_s", t)];
    ActRollout { kind: ActKind::Look, samples, events, outcome: Outcome::ok(), duration_s: t, metrics, notes: vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::BaseKind;
    use crate::hand::FingerCount;
    use crate::parts::BodyPlan;

    fn body(base: BaseKind) -> Body {
        Body::new(&BodyPlan::default(), base, FingerCount::Five)
    }

    #[test]
    fn the_head_goes_down_until_the_object_is_in_the_middle_of_the_image() {
        let b = body(BaseKind::HumanFoot);
        let stand = b.stand(0.0);
        let p = look_pose(&b, &stand, 1.0, 0.075);
        let hc = kin::head_camera(&b, &p);
        let axis = HEAD_CAMERA_MOUNT_DEG - hc.pitch_down_deg;
        let to = -(hc.pos[2] - 0.075).atan2(1.0 - hc.pos[0]).to_degrees();
        assert!((axis - to).abs() < 1.0, "camera axis {axis:.1}° vs object {to:.1}°");
        assert!(p.neck_deg > 25.0 && p.neck_deg <= kin::NECK_PITCH_MAX_DEG + 1e-3, "{}", p.neck_deg);
        assert_eq!(p.waist_deg, stand.waist_deg, "a metre away the neck alone reaches");
        let close = look_pose(&b, &stand, 0.35, 0.075);
        assert!(close.trunk_deg() > stand.trunk_deg(), "at the feet the waist helps: {close:?}");
    }

    #[test]
    fn a_look_shifts_the_head_then_holds_to_see() {
        let b = body(BaseKind::HumanFoot);
        let r = look(&b, &b.stand(0.0), [0.9, 0.0, 0.075]);
        assert!(r.outcome.ok);
        let first_check = r.samples.iter().position(|s| s.phase == "check").unwrap();
        assert!(r.samples[..first_check].iter().all(|s| s.phase == "look"));
        assert!(r.samples.windows(2).all(|w| w[1].t >= w[0].t && w[1].pose.neck_deg >= w[0].pose.neck_deg - 1e-4), "the head goes one way");
        let look_s = r.metric("look_s").unwrap();
        assert!(look_s > 0.2 && look_s < 1.0, "a 30–40° head shift takes a few tenths of a second: {look_s}");
        assert!((r.duration_s - look_s - FIXATE_S).abs() < 1e-4);
        assert!(r.events.iter().any(|e| e.kind == "gaze_fix") && r.events.iter().any(|e| e.kind == "vision_check"));
        let side = look(&b, &b.stand(0.0), [0.6, 0.5, 0.075]);
        assert!(side.samples.last().unwrap().pose.neck_pan_deg > 20.0, "it turns the head to an object beside it");
    }

    #[test]
    fn dynamic_gaze_and_sync_freeze_enforce_blur_and_neck_windows() {
        let b = body(BaseKind::HumanFoot);
        let st = b.stand(0.0);
        let dyn_tgt = lead_dynamic(&b, &st, [1.2, 0.3, 0.4], [0.0, 0.4, 0.0], 1.2, 0.5, 1.5);
        assert!(dyn_tgt.lookahead_m > 0.15);
        assert!(dyn_tgt.pan_deg.is_finite() && dyn_tgt.tilt_deg.is_finite());

        let fixed_early = evaluate_sync_freeze(false, 0.35, 3.0, 1396.8);
        assert!(!fixed_early.admitted, "fixed-neck must settle >= 0.45 s");
        let fixed_ok = evaluate_sync_freeze(false, 0.45, 3.0, 1396.8);
        assert!(fixed_ok.admitted);

        let blurred_ang = evaluate_sync_freeze(true, 0.25, 10.0, 640.0);
        assert!(!blurred_ang.admitted, "10/640 = 15.6 mrad > 5.45 mrad");
        let blurred_px = evaluate_sync_freeze(true, 0.25, 29.0, 6000.0);
        assert!(!blurred_px.admitted, "29 px >= 28 px");
    }
}
