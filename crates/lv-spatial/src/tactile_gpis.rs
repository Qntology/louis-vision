//! Pure-synchronous Inverse-Multiquadric GPIS (Gaussian Process Implicit Surface)
//! for blind/degraded tactile reconstruction and max-variance active probing.
//!
//! Tier 1 invariant: Zero-Net, Zero-DB, Zero-Async, zero external deps beyond `anyhow`/`serde`.

use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TactileObservation {
    pub point: [f32; 3],
    /// Signed distance target: `0.0` at surface contact, `> 0.0` for free-space sweeps.
    pub sdf_m: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GpisPrediction {
    pub mean: f32,
    pub variance: f32,
    pub normal: [f32; 3],
}

/// Sparse Gaussian Process Implicit Surface with Inverse-Multiquadric kernel
/// `k(x, y) = (||x - y||^2 + c^2)^(-1/2)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TactileGpis {
    pub length_scale_m: f32,
    pub noise_var: f32,
    pub observations: Vec<TactileObservation>,
    chol_lower: Vec<f64>,
    alpha: Vec<f64>,
}

impl Default for TactileGpis {
    fn default() -> Self {
        Self::new(0.25, 1e-4)
    }
}

impl TactileGpis {
    pub fn new(length_scale_m: f32, noise_var: f32) -> Self {
        Self {
            length_scale_m: length_scale_m.max(1e-3),
            noise_var: noise_var.max(1e-7),
            observations: Vec::new(),
            chol_lower: Vec::new(),
            alpha: Vec::new(),
        }
    }

    /// Adds a hard contact point (`sdf = 0.0`).
    pub fn add_contact(&mut self, p: [f32; 3]) {
        if p.iter().all(|v| v.is_finite()) {
            self.observations.push(TactileObservation {
                point: p,
                sdf_m: 0.0,
            });
            self.chol_lower.clear();
            self.alpha.clear();
        }
    }

    /// Adds a free-space sweep point (`sdf = clearance_m > 0.0`).
    pub fn add_free_sweep(&mut self, p: [f32; 3], clearance_m: f32) {
        if p.iter().all(|v| v.is_finite()) && clearance_m.is_finite() {
            self.observations.push(TactileObservation {
                point: p,
                sdf_m: clearance_m.max(1e-4),
            });
            self.chol_lower.clear();
            self.alpha.clear();
        }
    }

    #[inline]
    fn kernel(&self, a: [f32; 3], b: [f32; 3]) -> f64 {
        let dx = f64::from(a[0] - b[0]);
        let dy = f64::from(a[1] - b[1]);
        let dz = f64::from(a[2] - b[2]);
        let c = f64::from(self.length_scale_m);
        let r2 = dx * dx + dy * dy + dz * dz;
        (r2 + c * c).powf(-0.5) * c
    }

    /// Computes exact Cholesky factorization `(K + sigma_n^2 I) = L L^T` and dual weights `alpha`.
    pub fn fit(&mut self) -> Result<()> {
        let n = self.observations.len();
        ensure!(n > 0, "tactile GPIS requires at least one observation");
        let jitter = f64::from(self.noise_var).max(1e-5);
        let mut l = vec![0.0f64; n * n];

        for i in 0..n {
            for j in 0..=i {
                let mut sum = self.kernel(self.observations[i].point, self.observations[j].point);
                if i == j {
                    sum += jitter;
                }
                for k in 0..j {
                    sum -= l[i * n + k] * l[j * n + k];
                }
                if i == j {
                    if !sum.is_finite() || sum <= 0.0 {
                        bail!("tactile GPIS Cholesky failed at pivot {i}: {sum}");
                    }
                    l[i * n + j] = sum.sqrt();
                } else {
                    l[i * n + j] = sum / l[j * n + j];
                }
            }
        }

        // Forward solve L z = y
        let mut z = vec![0.0f64; n];
        for i in 0..n {
            let mut sum = f64::from(self.observations[i].sdf_m);
            for k in 0..i {
                sum -= l[i * n + k] * z[k];
            }
            z[i] = sum / l[i * n + i];
        }

        // Backward solve L^T alpha = z
        let mut alpha = vec![0.0f64; n];
        for i in (0..n).rev() {
            let mut sum = z[i];
            for k in (i + 1)..n {
                sum -= l[k * n + i] * alpha[k];
            }
            alpha[i] = sum / l[i * n + i];
        }

        self.chol_lower = l;
        self.alpha = alpha;
        Ok(())
    }

    /// Evaluates GP posterior mean `mu(x)`, predictive variance `sigma^2(x)`, and surface normal `nabla mu / ||nabla mu||`.
    pub fn predict(&self, q: [f32; 3]) -> GpisPrediction {
        let n = self.observations.len();
        if n == 0 || self.alpha.len() != n || self.chol_lower.len() != n * n {
            let k0 = self.kernel(q, q);
            return GpisPrediction {
                mean: 0.0,
                variance: k0 as f32,
                normal: [0.0, 0.0, 1.0],
            };
        }

        let mut k_star = vec![0.0f64; n];
        let mut mean = 0.0f64;
        let mut grad = [0.0f64; 3];
        let c = f64::from(self.length_scale_m);
        for i in 0..n {
            let obs = self.observations[i];
            let dx = f64::from(q[0] - obs.point[0]);
            let dy = f64::from(q[1] - obs.point[1]);
            let dz = f64::from(q[2] - obs.point[2]);
            let d2 = dx * dx + dy * dy + dz * dz + c * c;
            let k_val = c * d2.powf(-0.5);
            k_star[i] = k_val;
            mean += k_val * self.alpha[i];

            let dk_coef = -c * d2.powf(-1.5) * self.alpha[i];
            grad[0] += dk_coef * dx;
            grad[1] += dk_coef * dy;
            grad[2] += dk_coef * dz;
        }

        // Variance reduction: v = L^{-1} k_* ; var = k(q,q) - ||v||^2
        let mut v = vec![0.0f64; n];
        for i in 0..n {
            let mut sum = k_star[i];
            for k in 0..i {
                sum -= self.chol_lower[i * n + k] * v[k];
            }
            v[i] = sum / self.chol_lower[i * n + i];
        }
        let v_norm2: f64 = v.iter().map(|x| x * x).sum();
        let k_qq = self.kernel(q, q);
        let variance = (k_qq - v_norm2).max(0.0);

        let gn = (grad[0] * grad[0] + grad[1] * grad[1] + grad[2] * grad[2]).sqrt();
        let normal = if gn > 1e-9 {
            [(grad[0] / gn) as f32, (grad[1] / gn) as f32, (grad[2] / gn) as f32]
        } else {
            [0.0, 0.0, 1.0]
        };

        GpisPrediction {
            mean: mean as f32,
            variance: variance as f32,
            normal,
        }
    }

    /// Selects the candidate probe coordinate maximizing posterior epistemic variance `sigma^2(x)`.
    pub fn select_next_probe(&self, candidates: &[[f32; 3]]) -> Option<([f32; 3], f32)> {
        let mut best: Option<([f32; 3], f32)> = None;
        for &c in candidates {
            if !c.iter().all(|v| v.is_finite()) {
                continue;
            }
            let var = self.predict(c).variance;
            if best.is_none_or(|(_, bv)| var > bv) {
                best = Some((c, var));
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tactile_gpis_separates_contact_free_and_selects_max_variance_frontier() {
        let mut gp = TactileGpis::new(0.35, 1e-4);
        let c1 = [0.0, 0.0, 0.0];
        let c2 = [0.2, 0.0, 0.0];
        let f1 = [0.0, 0.0, 0.25];
        gp.add_contact(c1);
        gp.add_contact(c2);
        gp.add_free_sweep(f1, 0.25);
        gp.fit().expect("fit GPIS");

        let p_contact = gp.predict(c1);
        let p_free = gp.predict(f1);
        assert!(p_contact.mean.abs() < 0.02, "contact SDF near 0: {}", p_contact.mean);
        assert!(p_free.mean > 0.20, "free sweep SDF positive: {}", p_free.mean);

        let near = [0.1, 0.0, 0.0];
        let far = [2.5, 1.8, 0.4];
        let p_near = gp.predict(near);
        let p_far = gp.predict(far);
        assert!(
            p_far.variance > p_near.variance && p_near.variance > p_contact.variance,
            "far var {} > near var {} > contact var {}",
            p_far.variance,
            p_near.variance,
            p_contact.variance
        );

        let (chosen, chosen_var) = gp
            .select_next_probe(&[c1, near, far])
            .expect("select next probe");
        assert_eq!(chosen, far);
        assert!((chosen_var - p_far.variance).abs() < 1e-6);
    }
}
