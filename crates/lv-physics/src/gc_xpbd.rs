use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DelassusConstraintRow {
    pub constraint_id: String,
    pub c_violation_m: f64,
    pub jacobian_q: Vec<f64>,
    pub compliance: f64,
    pub bilateral: bool,
}

/// Telemetry-only substep contact/foot-lock audit report (NEVER fed back into Blind ZOH-GMO!).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubstepAuditTelemetry {
    pub iterations_run: usize,
    pub max_residual_m: f64,
    pub max_foot_slip_mm: f64,
    pub total_normal_impulse_ns: f64,
    pub foot_lock_within_2mm: bool,
}

/// Generalized-Coordinate Delassus XPBD solver (`Δλ = (-C - α̃ λ) / (J M^{-1} J^T + α̃)`).
pub fn solve_gc_xpbd(
    inv_mass_diag: &[f64],
    q: &mut [f64],
    constraints: &[DelassusConstraintRow],
    dt_s: f64,
    iters: usize,
) -> SubstepAuditTelemetry {
    let nq = q.len().min(inv_mass_diag.len());
    let m = constraints.len();
    if nq == 0 || m == 0 {
        return SubstepAuditTelemetry {
            iterations_run: 0,
            max_residual_m: 0.0,
            max_foot_slip_mm: 0.0,
            total_normal_impulse_ns: 0.0,
            foot_lock_within_2mm: true,
        };
    }

    let mut lambdas = vec![0.0f64; m];
    let inv_dt2 = 1.0 / (dt_s * dt_s).max(1e-10);
    let mut dq_total = vec![0.0f64; nq];

    for _it in 0..iters {
        for (c_idx, row) in constraints.iter().enumerate() {
            // Current linearized constraint residual C + J * dq_total
            let mut j_dq = 0.0;
            let mut j_minv_jt = 0.0;
            for k in 0..nq {
                let jk = row.jacobian_q.get(k).copied().unwrap_or(0.0);
                let minv_k = inv_mass_diag.get(k).copied().unwrap_or(0.0);
                let dq_k = dq_total.get(k).copied().unwrap_or(0.0);
                j_dq += jk * dq_k;
                j_minv_jt += jk * minv_k * jk;
            }
            let alpha_tilde = row.compliance * inv_dt2;
            let cur_lambda = lambdas.get(c_idx).copied().unwrap_or(0.0);
            let denom = (j_minv_jt + alpha_tilde).max(1e-12);
            let mut dlambda = (-(row.c_violation_m + j_dq) - alpha_tilde * cur_lambda) / denom;
            let next_lambda = if row.bilateral {
                cur_lambda + dlambda
            } else {
                (cur_lambda + dlambda).max(0.0)
            };
            dlambda = next_lambda - cur_lambda;
            if let Some(s) = lambdas.get_mut(c_idx) {
                *s = next_lambda;
            }
            for k in 0..nq {
                let jk = row.jacobian_q.get(k).copied().unwrap_or(0.0);
                let minv_k = inv_mass_diag.get(k).copied().unwrap_or(0.0);
                if let Some(s) = dq_total.get_mut(k) {
                    *s += minv_k * jk * dlambda;
                }
            }
        }
    }

    for k in 0..nq {
        if let Some(qk) = q.get_mut(k) {
            *qk += dq_total.get(k).copied().unwrap_or(0.0);
        }
    }

    let mut max_residual_m = 0.0f64;
    let mut max_foot_slip_mm = 0.0f64;
    let mut total_normal_impulse_ns = 0.0f64;
    for (c_idx, row) in constraints.iter().enumerate() {
        let mut j_dq = 0.0;
        for k in 0..nq {
            j_dq += row.jacobian_q.get(k).copied().unwrap_or(0.0)
                * dq_total.get(k).copied().unwrap_or(0.0);
        }
        let res = (row.c_violation_m + j_dq).abs();
        max_residual_m = max_residual_m.max(res);
        if row.constraint_id.contains("foot") {
            max_foot_slip_mm = max_foot_slip_mm.max(res * 1_000.0);
        }
        total_normal_impulse_ns += lambdas.get(c_idx).copied().unwrap_or(0.0).abs() / dt_s.max(1e-5);
    }

    SubstepAuditTelemetry {
        iterations_run: iters,
        max_residual_m,
        max_foot_slip_mm,
        total_normal_impulse_ns,
        foot_lock_within_2mm: max_foot_slip_mm < 2.0,
    }
}
