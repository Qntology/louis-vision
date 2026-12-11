use serde::{Deserialize, Serialize};

pub const DEFAULT_HOTSWAP_SMOOTHSTEP_S: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdGains {
    pub kp: f64,
    pub kd: f64,
    pub natural_freq_radps: f64,
    pub damping_ratio: f64,
}

/// Natural-frequency PD gain tuner: `kp = I_eff * omega_n^2`, `kd = 2 * zeta * I_eff * omega_n`.
pub fn tune_pd_natural_freq(
    effective_inertia_kg_m2: f64,
    omega_n_radps: f64,
    zeta: f64,
) -> PdGains {
    let i_eff = effective_inertia_kg_m2.max(1e-4);
    let wn = omega_n_radps.clamp(1.0, 120.0);
    let z = zeta.clamp(0.1, 2.5);
    PdGains {
        kp: i_eff * wn * wn,
        kd: 2.0 * z * i_eff * wn,
        natural_freq_radps: wn,
        damping_ratio: z,
    }
}

/// C1-continuous `0.5 s` cubic smoothstep gain ramp eliminating actuator spikes on atomic hot-swap.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmoothstepGainTransition {
    pub from: PdGains,
    pub to: PdGains,
    pub duration_s: f64,
    pub elapsed_s: f64,
}

impl SmoothstepGainTransition {
    pub fn start(from: PdGains, to: PdGains, duration_s: f64) -> Self {
        Self {
            from,
            to,
            duration_s: duration_s.max(1e-3),
            elapsed_s: 0.0,
        }
    }

    pub fn advance(&mut self, dt_s: f64) -> PdGains {
        self.elapsed_s = (self.elapsed_s + dt_s.max(0.0)).min(self.duration_s);
        let u = (self.elapsed_s / self.duration_s).clamp(0.0, 1.0);
        let w = u * u * (3.0 - 2.0 * u);
        PdGains {
            kp: self.from.kp + (self.to.kp - self.from.kp) * w,
            kd: self.from.kd + (self.to.kd - self.from.kd) * w,
            natural_freq_radps: self.from.natural_freq_radps
                + (self.to.natural_freq_radps - self.from.natural_freq_radps) * w,
            damping_ratio: self.from.damping_ratio
                + (self.to.damping_ratio - self.from.damping_ratio) * w,
        }
    }

    pub fn is_complete(&self) -> bool {
        self.elapsed_s >= self.duration_s - 1e-9
    }
}
