use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicsTickProfile {
    XrStage240Hz,
    RoboticsSim480Hz,
}

impl PhysicsTickProfile {
    pub fn dt_s(self) -> f64 {
        match self {
            PhysicsTickProfile::XrStage240Hz => 1.0 / 240.0,
            PhysicsTickProfile::RoboticsSim480Hz => 1.0 / 480.0,
        }
    }

    pub fn dt_ms(self) -> f64 {
        self.dt_s() * 1_000.0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlindGmoStepReport {
    pub r_hat_nm: Vec<f64>,
    pub norm_nm: f64,
    pub zoh_alpha: f64,
    pub collision_detected: bool,
    pub elapsed_ms: f64,
}

/// Strictly Blind Zero-Order-Hold Exponential Generalized Momentum Observer (`ZOH-GMO`).
///
/// Exact discrete ZOH update:
/// `alpha = exp(-K_I * dt_s)` (`0 < alpha < 1` unconditionally stable even at 240 Hz where `K_I * dt > 2`),
/// `r_hat[k] = alpha * r_hat[k-1] + (1 - alpha) * ((p[k] - p[k-1]) / dt_s - tau_cmd[k] - bias_est[k])`.
///
/// **Invariant**: Strictly blind — consumes ONLY generalized momentum `p_k`, commanded torque
/// `tau_cmd`, and analytical model bias `bias_est`; NEVER reads contact `lambda` or oracle references.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Zeroize)]
pub struct BlindZohGmo {
    pub k_i: f64,
    pub threshold_nm: f64,
    r_hat: Vec<f64>,
    p_prev: Vec<f64>,
    initialized: bool,
    step_count: u64,
    elapsed_ms: f64,
}

impl BlindZohGmo {
    pub fn new(nv: usize, k_i: f64, threshold_nm: f64) -> Self {
        Self {
            k_i: k_i.max(1.0),
            threshold_nm: threshold_nm.max(0.05),
            r_hat: vec![0.0; nv],
            p_prev: vec![0.0; nv],
            initialized: false,
            step_count: 0,
            elapsed_ms: 0.0,
        }
    }

    pub fn reset(&mut self) {
        for v in &mut self.r_hat {
            *v = 0.0;
        }
        for v in &mut self.p_prev {
            *v = 0.0;
        }
        self.initialized = false;
        self.step_count = 0;
        self.elapsed_ms = 0.0;
    }

    pub fn step(
        &mut self,
        p_curr: &[f64],
        tau_cmd: &[f64],
        bias_est: &[f64],
        dt_s: f64,
    ) -> BlindGmoStepReport {
        let dt = dt_s.max(1e-6);
        let alpha = (-self.k_i * dt).exp();
        let one_minus_alpha = 1.0 - alpha;

        if !self.initialized {
            for (i, dst) in self.p_prev.iter_mut().enumerate() {
                *dst = p_curr.get(i).copied().unwrap_or(0.0);
            }
            self.initialized = true;
            return BlindGmoStepReport {
                r_hat_nm: self.r_hat.clone(),
                norm_nm: 0.0,
                zoh_alpha: alpha,
                collision_detected: false,
                elapsed_ms: 0.0,
            };
        }

        self.step_count += 1;
        self.elapsed_ms += dt * 1_000.0;

        let mut sq_sum = 0.0;
        let nv = self.r_hat.len();
        for i in 0..nv {
            let pk = p_curr.get(i).copied().unwrap_or(0.0);
            let pk_1 = self.p_prev.get(i).copied().unwrap_or(0.0);
            let tk = tau_cmd.get(i).copied().unwrap_or(0.0);
            let bk = bias_est.get(i).copied().unwrap_or(0.0);
            let obs_drive = (pk - pk_1) / dt - tk - bk;
            let prev_r = self.r_hat.get(i).copied().unwrap_or(0.0);
            let next_r = alpha * prev_r + one_minus_alpha * obs_drive;
            if let Some(s) = self.r_hat.get_mut(i) {
                *s = next_r;
            }
            if let Some(s) = self.p_prev.get_mut(i) {
                *s = pk;
            }
            sq_sum += next_r * next_r;
        }
        let norm_nm = sq_sum.sqrt();
        BlindGmoStepReport {
            r_hat_nm: self.r_hat.clone(),
            norm_nm,
            zoh_alpha: alpha,
            collision_detected: norm_nm >= self.threshold_nm,
            elapsed_ms: self.elapsed_ms,
        }
    }
}
