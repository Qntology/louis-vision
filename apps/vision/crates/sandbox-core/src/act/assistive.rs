//! Physical assistive biomechanics and impairment primitives (D1–D6 constraint envelopes,
//! cane inertial dynamics, unilateral torque masking, phase modulation, internal contact load,
//! muscle synergy reconstruction, socket shear, multi-contact BoS MoS, trunk damping, high-load
//! locomotion tasks, overhead harness load classification, and lexicographic CMDP verification).

use serde::Serialize;

/// D1 white-cane inertial configuration (`I_total = 1/3 m_cane L^2 + m_sensor r^2`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct WhiteCaneRig {
    pub cane_kg: f32,
    pub cane_len_m: f32,
    pub sensor_kg: f32,
    pub sensor_radius_m: f32,
}

impl WhiteCaneRig {
    /// Proximal handle mount (`r = 0.15 m`) preserving sweeping inertia within ~3%.
    pub fn proximal_standard() -> Self {
        Self {
            cane_kg: 0.180,
            cane_len_m: 1.30,
            sensor_kg: 0.1267,
            sensor_radius_m: 0.15,
        }
    }

    /// Distal tip mount (`r = 1.30 m`) inflating wrist inertia by >200%.
    pub fn distal_heavy() -> Self {
        Self {
            cane_kg: 0.180,
            cane_len_m: 1.30,
            sensor_kg: 0.1267,
            sensor_radius_m: 1.30,
        }
    }

    pub fn bare_inertia_kg_m2(self) -> f32 {
        (1.0 / 3.0) * self.cane_kg * self.cane_len_m * self.cane_len_m
    }

    pub fn total_inertia_kg_m2(self) -> f32 {
        self.bare_inertia_kg_m2() + self.sensor_kg * self.sensor_radius_m * self.sensor_radius_m
    }

    pub fn inertia_increase_pct(self) -> f32 {
        let base = self.bare_inertia_kg_m2().max(1e-9);
        ((self.total_inertia_kg_m2() - base) / base) * 100.0
    }
}

/// Rigid-body tip contact moment `r x F` (Nm) for proximal sensor force inversion.
pub fn tip_contact_torque_nm(r_contact_m: [f32; 3], f_tip_n: [f32; 3]) -> [f32; 3] {
    [
        r_contact_m[1] * f_tip_n[2] - r_contact_m[2] * f_tip_n[1],
        r_contact_m[2] * f_tip_n[0] - r_contact_m[0] * f_tip_n[2],
        r_contact_m[0] * f_tip_n[1] - r_contact_m[1] * f_tip_n[0],
    ]
}

/// D2/D3 unilateral joint actuation impairment masking.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum UnilateralTorqueMask {
    Nominal,
    /// D2 contracture / joint locking: high-impedance spring-damper lock at `q_lock_rad`.
    JointLocking { kp: f32, kd: f32, q_lock_rad: f32 },
    /// D3 hemiparetic weakness / power loss: multiplicative attenuation factor in `[0, 1]`.
    PowerLoss { scale: f32 },
}

pub fn apply_joint_mask(mode: UnilateralTorqueMask, cmd_torque_nm: f32, q_rad: f32, qd_rad_s: f32) -> f32 {
    match mode {
        UnilateralTorqueMask::Nominal => cmd_torque_nm,
        UnilateralTorqueMask::JointLocking { kp, kd, q_lock_rad } => kp * (q_lock_rad - q_rad) - kd * qd_rad_s,
        UnilateralTorqueMask::PowerLoss { scale } => cmd_torque_nm * scale.clamp(0.0, 1.0),
    }
}

/// Gait cycle phase modulation `phi_{t+1} = (phi_t + dt / T_ref + delta_phi) mod 1.0`.
pub fn advance_gait_phase(phi: f32, dt_s: f32, t_ref_s: f32, delta_phi_action: f32) -> f32 {
    let raw = phi + dt_s / t_ref_s.max(1e-4) + delta_phi_action;
    raw.rem_euclid(1.0)
}

/// Internal tibiofemoral contact force estimator (`BW`), accounting for 50–75% muscle co-contraction share
/// alongside external net sagittal moment.
pub fn estimate_internal_kcf_bw(ext_knee_moment_nm_kg: f32, co_contraction_index: f32) -> f32 {
    let ext_term = ext_knee_moment_nm_kg.abs() * 1.45;
    let cci = co_contraction_index.clamp(0.0, 1.5);
    let baseline = 0.65 + ext_term;
    let cocontraction_load = cci * (1.20 + 0.55 * ext_term);
    baseline + cocontraction_load
}

/// Minimum toe clearance delta per degree of swing knee flexion (`0.16 m/deg` intact vs `0.01 m/deg` paretic collapse).
pub fn mtc_clearance_delta_m(knee_flexion_delta_deg: f32, paretic: bool) -> f32 {
    let gain = if paretic { 0.01 } else { 0.16 };
    knee_flexion_delta_deg * gain
}

/// Subject-specific NMF muscle synergy reconstruction `a_muscle = W_subj * c_t`.
pub fn nmf_synergy_reconstruct(w_basis: &[&[f32]], c_t: &[f32]) -> Vec<f32> {
    w_basis
        .iter()
        .map(|row| {
            row.iter()
                .zip(c_t.iter())
                .map(|(&w, &c)| w.max(0.0) * c.max(0.0))
                .sum()
        })
        .collect()
}

/// D4 lower-limb prosthesis socket coupling interface limits.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SocketInterfaceState {
    pub axial_pistoning_mm: f32,
    pub sagittal_tilt_deg: f32,
    pub shear_kpa: f32,
    pub socket_force_n: [f32; 3],
}

impl SocketInterfaceState {
    pub fn is_within_comfort_envelope(&self) -> bool {
        self.shear_kpa.is_finite()
            && self.axial_pistoning_mm.is_finite()
            && self.sagittal_tilt_deg.is_finite()
            && self.shear_kpa <= 6.0
            && self.axial_pistoning_mm >= 0.0
            && self.axial_pistoning_mm <= 40.0
            && self.sagittal_tilt_deg.abs() <= 10.0
    }
}

/// D5 upper-limb assistive aid load-sharing profiles (`BW%` median & overload ceiling).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistiveAidKind {
    None,
    SingleCane,
    ForearmCrutches,
    Walker,
}

impl AssistiveAidKind {
    pub const fn nominal_upper_limb_bw_pct(self) -> f32 {
        match self {
            AssistiveAidKind::None => 10.05,
            AssistiveAidKind::SingleCane => 18.80,
            AssistiveAidKind::ForearmCrutches => 24.63,
            AssistiveAidKind::Walker => 31.26,
        }
    }

    pub const fn sustained_limit_bw_pct(self) -> f32 {
        match self {
            AssistiveAidKind::None => 15.0,
            AssistiveAidKind::SingleCane => 30.0,
            AssistiveAidKind::ForearmCrutches | AssistiveAidKind::Walker => 50.0,
        }
    }
}

/// Signed Margin of Stability (`m`) from extrapolated CoM `xcom_xy` to a CCW/convex support polygon.
/// Positive when `xcom_xy` lies strictly inside the base of support.
pub fn multi_contact_mos_m(xcom_xy: [f32; 2], support_polygon_xy: &[[f32; 2]]) -> f32 {
    if support_polygon_xy.len() < 3 {
        return f32::NEG_INFINITY;
    }
    let n = support_polygon_xy.len();
    let mut signed_area = 0.0f32;
    for i in 0..n {
        let a = support_polygon_xy[i];
        let b = support_polygon_xy[(i + 1) % n];
        signed_area += a[0] * b[1] - b[0] * a[1];
    }
    let orientation = if signed_area >= 0.0 { 1.0 } else { -1.0 };
    let mut min_signed_dist = f32::INFINITY;
    for i in 0..n {
        let a = support_polygon_xy[i];
        let b = support_polygon_xy[(i + 1) % n];
        let ex = b[0] - a[0];
        let ey = b[1] - a[1];
        let len = (ex * ex + ey * ey).sqrt();
        if len <= 1e-6 {
            continue;
        }
        // Inward half-plane signed distance for CCW edge a->b
        let cross = ex * (xcom_xy[1] - a[1]) - ey * (xcom_xy[0] - a[0]);
        let d = (cross * orientation) / len;
        min_signed_dist = min_signed_dist.min(d);
    }
    min_signed_dist
}

/// D6 trunk rotational gyro stabilizer mode (active `-0.19 W` vs single-blind sham `-0.02 W` net damping).
pub const STEP_WIDTH_SD_CUTOFF_CM: f32 = 2.14;
pub const PELVIC_PERTURBATION_N: f32 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrunkStabilizerMode {
    Active,
    SingleBlindSham,
}

impl TrunkStabilizerMode {
    pub const fn damping_power_w(self) -> f32 {
        match self {
            TrunkStabilizerMode::Active => -0.19,
            TrunkStabilizerMode::SingleBlindSham => -0.02,
        }
    }
}

/// High-load benchmark locomotion & transfer tasks beyond low-load (`0.40 Nm/kg`) level walking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HighLoadLocomotionTask {
    FlatWalk,
    SitToStand,
    StairAscent,
    StairDescent,
    Slope5Deg,
    Slope10Deg,
}

impl HighLoadLocomotionTask {
    pub const fn nominal_knee_flexion_moment_nm_kg(self) -> f32 {
        match self {
            HighLoadLocomotionTask::FlatWalk => 0.40,
            HighLoadLocomotionTask::SitToStand => 1.10,
            HighLoadLocomotionTask::StairAscent => 1.09,
            HighLoadLocomotionTask::StairDescent => 1.34,
            HighLoadLocomotionTask::Slope5Deg => 0.78,
            HighLoadLocomotionTask::Slope10Deg => 0.98,
        }
    }
}

/// Overhead safety harness recovery vs terminal fall classification (`>30% BW` terminal, `<4.5% BW` 1s-MA self-recovery).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HarnessRecoveryState {
    SelfRecovery,
    HarnessAssisted,
    TerminalFall,
}

pub fn classify_overhead_harness(peak_bw_pct: f32, ma_1s_bw_pct: f32) -> HarnessRecoveryState {
    if !peak_bw_pct.is_finite() || !ma_1s_bw_pct.is_finite() || peak_bw_pct > 30.0 {
        HarnessRecoveryState::TerminalFall
    } else if ma_1s_bw_pct < 4.5 {
        HarnessRecoveryState::SelfRecovery
    } else {
        HarnessRecoveryState::HarnessAssisted
    }
}

/// Strict 3-tier lexicographic constraint checker inside the physics engine.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct LexicographicStepCheck {
    pub level1_safety_ok: bool,
    pub level2_load_ok: bool,
    pub feasible: bool,
}

pub fn check_lexicographic_step(
    mos_m: f32,
    min_mos_m: f32,
    harness_peak_bw_pct: f32,
    knee_moment_nm_kg: f32,
    max_knee_moment_nm_kg: f32,
    socket: Option<&SocketInterfaceState>,
    upper_limb_bw_pct: f32,
    aid: AssistiveAidKind,
) -> LexicographicStepCheck {
    let level1_safety_ok = mos_m.is_finite()
        && mos_m >= min_mos_m
        && harness_peak_bw_pct.is_finite()
        && harness_peak_bw_pct <= 30.0;
    let socket_ok = socket.map_or(true, |s| s.is_within_comfort_envelope());
    let level2_load_ok = knee_moment_nm_kg.is_finite()
        && knee_moment_nm_kg.abs() <= max_knee_moment_nm_kg
        && socket_ok
        && upper_limb_bw_pct.is_finite()
        && upper_limb_bw_pct <= aid.sustained_limit_bw_pct();
    LexicographicStepCheck {
        level1_safety_ok,
        level2_load_ok,
        feasible: level1_safety_ok && level2_load_ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_cane_proximal_preserves_inertia_while_distal_distorts_over_200_pct() {
        let bare = WhiteCaneRig::proximal_standard().bare_inertia_kg_m2();
        let prox = WhiteCaneRig::proximal_standard();
        let dist = WhiteCaneRig::distal_heavy();
        assert!((bare - 0.1014).abs() < 1e-3);
        assert!(prox.inertia_increase_pct() < 5.0, "proximal={}", prox.inertia_increase_pct());
        assert!(dist.inertia_increase_pct() > 200.0, "distal={}", dist.inertia_increase_pct());
        let tau = tip_contact_torque_nm([1.3, 0.0, 0.0], [0.0, 5.0, 0.0]);
        assert!((tau[2] - 6.5).abs() < 1e-5);
    }

    #[test]
    fn tolebi_masks_phase_kcf_mtc_nmf_and_high_load_tasks() {
        let locked = apply_joint_mask(
            UnilateralTorqueMask::JointLocking { kp: 120.0, kd: 10.0, q_lock_rad: 0.2 },
            50.0,
            0.0,
            0.0,
        );
        assert!((locked - 24.0).abs() < 1e-5);
        assert!((apply_joint_mask(UnilateralTorqueMask::PowerLoss { scale: 0.35 }, 40.0, 0.0, 0.0) - 14.0).abs() < 1e-5);
        assert!((advance_gait_phase(0.95, 0.02, 1.0, 0.08) - 0.05).abs() < 1e-5);

        let kcf_low_cci = estimate_internal_kcf_bw(0.5, 0.1);
        let kcf_high_cci = estimate_internal_kcf_bw(0.5, 0.9);
        assert!(kcf_high_cci > kcf_low_cci + 0.8);
        assert!((mtc_clearance_delta_m(10.0, true) - 0.10).abs() < 1e-6);

        let act = nmf_synergy_reconstruct(&[&[0.8, 0.2], &[0.1, 0.9]], &[0.5, 0.4]);
        assert!((act[0] - 0.48).abs() < 1e-5 && (act[1] - 0.41).abs() < 1e-5);

        let ratio = HighLoadLocomotionTask::StairDescent.nominal_knee_flexion_moment_nm_kg()
            / HighLoadLocomotionTask::FlatWalk.nominal_knee_flexion_moment_nm_kg();
        assert!((ratio - 3.35).abs() < 1e-3);
    }

    #[test]
    fn socket_mos_gyropack_harness_and_lex_cmdp_work_together() {
        let sq = [[-0.2, -0.2], [0.2, -0.2], [0.2, 0.2], [-0.2, 0.2]];
        assert!((multi_contact_mos_m([0.05, 0.0], &sq) - 0.15).abs() < 1e-5);
        assert!(multi_contact_mos_m([0.30, 0.0], &sq) < 0.0);

        assert!(TrunkStabilizerMode::Active.damping_power_w() < TrunkStabilizerMode::SingleBlindSham.damping_power_w());
        assert_eq!(classify_overhead_harness(30.1, 2.0), HarnessRecoveryState::TerminalFall);
        assert_eq!(classify_overhead_harness(15.0, 3.8), HarnessRecoveryState::SelfRecovery);
        assert_eq!(classify_overhead_harness(25.0, 5.1), HarnessRecoveryState::HarnessAssisted);

        let bad_socket = SocketInterfaceState {
            axial_pistoning_mm: 20.0,
            sagittal_tilt_deg: 5.0,
            shear_kpa: 7.5,
            socket_force_n: [10.0, 20.0, 600.0],
        };
        assert!(!bad_socket.is_within_comfort_envelope());
        let check = check_lexicographic_step(
            0.08,
            0.03,
            10.0,
            1.1,
            1.8,
            Some(&bad_socket),
            24.0,
            AssistiveAidKind::ForearmCrutches,
        );
        assert!(check.level1_safety_ok && !check.level2_load_ok && !check.feasible);
    }
}
