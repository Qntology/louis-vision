use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::budget::FuelAndCancelToken;
use crate::SolidCraftError;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SketchPoint2D {
    pub id: u32,
    pub x_mm: f64,
    pub y_mm: f64,
    pub fixed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SketchConstraint {
    Coincident { a: u32, b: u32 },
    Horizontal { a: u32, b: u32 },
    Vertical { a: u32, b: u32 },
    Distance { a: u32, b: u32, dist_mm: f64 },
    Perpendicular { a0: u32, a1: u32, b0: u32, b1: u32 },
    LockX { pt: u32, x_mm: f64 },
    LockY { pt: u32, y_mm: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SketchSolveReport {
    pub converged: bool,
    pub iterations: usize,
    pub residual_rms_mm: f64,
}

/// Deterministic 2D constraint sketch solver using damped Gauss-Newton normal equations.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sketch2D {
    pub points: BTreeMap<u32, SketchPoint2D>,
    pub constraints: Vec<SketchConstraint>,
}

impl Sketch2D {
    pub fn add_point(&mut self, pt: SketchPoint2D) {
        self.points.insert(pt.id, pt);
    }

    pub fn add_constraint(&mut self, c: SketchConstraint) {
        self.constraints.push(c);
    }

    pub fn solve(
        &mut self,
        max_iters: usize,
        tol_mm: f64,
        token: &mut FuelAndCancelToken,
    ) -> Result<SketchSolveReport, SolidCraftError> {
        let free_ids: Vec<u32> = self
            .points
            .values()
            .filter(|p| !p.fixed)
            .map(|p| p.id)
            .collect();
        let n_vars = free_ids.len() * 2;
        let mut var_slot = BTreeMap::new();
        for (idx, pid) in free_ids.iter().copied().enumerate() {
            var_slot.insert(pid, idx * 2);
        }

        if n_vars == 0 || self.constraints.is_empty() {
            return Ok(SketchSolveReport {
                converged: true,
                iterations: 0,
                residual_rms_mm: 0.0,
            });
        }

        let eps = 1e-5;
        let mut lambda = 1e-4;
        let mut last_rms = 0.0;

        for iter in 0..max_iters {
            token.consume(10)?;
            let res0 = self.eval_residuals();
            let rms = rms_norm(&res0);
            last_rms = rms;
            if rms <= tol_mm {
                return Ok(SketchSolveReport {
                    converged: true,
                    iterations: iter,
                    residual_rms_mm: rms,
                });
            }

            let m = res0.len();
            // Build Jacobian J (m x n_vars) via central finite differences
            let mut jac = vec![0.0f64; m * n_vars];
            for (c_idx, &pid) in free_ids.iter().enumerate() {
                for axis in 0..2 {
                    token.consume(2)?;
                    let col = c_idx * 2 + axis;
                    let orig = self.coord(pid, axis);
                    self.set_coord(pid, axis, orig + eps);
                    let rp = self.eval_residuals();
                    self.set_coord(pid, axis, orig - eps);
                    let rm = self.eval_residuals();
                    self.set_coord(pid, axis, orig);

                    let inv2eps = 0.5 / eps;
                    for row in 0..m {
                        let p_val = rp.get(row).copied().unwrap_or(0.0);
                        let m_val = rm.get(row).copied().unwrap_or(0.0);
                        if let Some(cell) = jac.get_mut(row * n_vars + col) {
                            *cell = (p_val - m_val) * inv2eps;
                        }
                    }
                }
            }

            // Normal matrix A = J^T J + lambda I, rhs b = -J^T r
            let mut a = vec![0.0f64; n_vars * n_vars];
            let mut b = vec![0.0f64; n_vars];
            for i in 0..n_vars {
                let mut bi = 0.0;
                for row in 0..m {
                    let jri = jac.get(row * n_vars + i).copied().unwrap_or(0.0);
                    let rr = res0.get(row).copied().unwrap_or(0.0);
                    bi -= jri * rr;
                }
                if let Some(slot) = b.get_mut(i) {
                    *slot = bi;
                }
                for j in i..n_vars {
                    let mut acc = 0.0;
                    for row in 0..m {
                        let jri = jac.get(row * n_vars + i).copied().unwrap_or(0.0);
                        let jrj = jac.get(row * n_vars + j).copied().unwrap_or(0.0);
                        acc += jri * jrj;
                    }
                    if i == j {
                        acc += lambda;
                    }
                    if let Some(slot) = a.get_mut(i * n_vars + j) {
                        *slot = acc;
                    }
                    if let Some(slot) = a.get_mut(j * n_vars + i) {
                        *slot = acc;
                    }
                }
            }

            if let Some(delta) = solve_linear_system(n_vars, &mut a, &mut b) {
                let saved = self.points.clone();
                for (c_idx, &pid) in free_ids.iter().enumerate() {
                    let dx = delta.get(c_idx * 2).copied().unwrap_or(0.0);
                    let dy = delta.get(c_idx * 2 + 1).copied().unwrap_or(0.0);
                    let cx = self.coord(pid, 0) + dx.clamp(-250.0, 250.0);
                    let cy = self.coord(pid, 1) + dy.clamp(-250.0, 250.0);
                    self.set_coord(pid, 0, cx);
                    self.set_coord(pid, 1, cy);
                }
                let new_rms = rms_norm(&self.eval_residuals());
                if new_rms <= rms {
                    lambda = (lambda * 0.5).max(1e-9);
                } else {
                    self.points = saved;
                    lambda = (lambda * 4.0).min(1e4);
                }
            } else {
                lambda = (lambda * 8.0).min(1e4);
            }
        }

        Ok(SketchSolveReport {
            converged: last_rms <= tol_mm,
            iterations: max_iters,
            residual_rms_mm: last_rms,
        })
    }

    fn coord(&self, pid: u32, axis: usize) -> f64 {
        self.points
            .get(&pid)
            .map_or(0.0, |p| if axis == 0 { p.x_mm } else { p.y_mm })
    }

    fn set_coord(&mut self, pid: u32, axis: usize, val: f64) {
        if let Some(p) = self.points.get_mut(&pid) {
            if axis == 0 {
                p.x_mm = val;
            } else {
                p.y_mm = val;
            }
        }
    }

    fn pt_xy(&self, pid: u32) -> (f64, f64) {
        self.points.get(&pid).map_or((0.0, 0.0), |p| (p.x_mm, p.y_mm))
    }

    fn eval_residuals(&self) -> Vec<f64> {
        let mut r = Vec::with_capacity(self.constraints.len() * 2);
        for c in &self.constraints {
            match *c {
                SketchConstraint::Coincident { a, b } => {
                    let (ax, ay) = self.pt_xy(a);
                    let (bx, by) = self.pt_xy(b);
                    r.push(ax - bx);
                    r.push(ay - by);
                }
                SketchConstraint::Horizontal { a, b } => {
                    let (_, ay) = self.pt_xy(a);
                    let (_, by) = self.pt_xy(b);
                    r.push(ay - by);
                }
                SketchConstraint::Vertical { a, b } => {
                    let (ax, _) = self.pt_xy(a);
                    let (bx, _) = self.pt_xy(b);
                    r.push(ax - bx);
                }
                SketchConstraint::Distance { a, b, dist_mm } => {
                    let (ax, ay) = self.pt_xy(a);
                    let (bx, by) = self.pt_xy(b);
                    let d = (ax - bx).hypot(ay - by);
                    r.push(d - dist_mm);
                }
                SketchConstraint::Perpendicular { a0, a1, b0, b1 } => {
                    let (ax0, ay0) = self.pt_xy(a0);
                    let (ax1, ay1) = self.pt_xy(a1);
                    let (bx0, by0) = self.pt_xy(b0);
                    let (bx1, by1) = self.pt_xy(b1);
                    let u = (ax1 - ax0, ay1 - ay0);
                    let v = (bx1 - bx0, by1 - by0);
                    let scale = (u.0.hypot(u.1) * v.0.hypot(v.1)).max(1.0).sqrt();
                    r.push((u.0 * v.0 + u.1 * v.1) / scale);
                }
                SketchConstraint::LockX { pt, x_mm } => {
                    let (px, _) = self.pt_xy(pt);
                    r.push(px - x_mm);
                }
                SketchConstraint::LockY { pt, y_mm } => {
                    let (_, py) = self.pt_xy(pt);
                    r.push(py - y_mm);
                }
            }
        }
        r
    }
}

fn rms_norm(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let s: f64 = v.iter().map(|x| x * x).sum();
    (s / v.len() as f64).sqrt()
}

fn solve_linear_system(n: usize, a: &mut [f64], b: &mut [f64]) -> Option<Vec<f64>> {
    for k in 0..n {
        let mut pivot_row = k;
        let mut pivot_abs = a.get(k * n + k)?.abs();
        for r in (k + 1)..n {
            let val = a.get(r * n + k)?.abs();
            if val > pivot_abs {
                pivot_abs = val;
                pivot_row = r;
            }
        }
        if pivot_abs < 1e-12 {
            return None;
        }
        if pivot_row != k {
            for c in k..n {
                a.swap(k * n + c, pivot_row * n + c);
            }
            b.swap(k, pivot_row);
        }
        let diag = *a.get(k * n + k)?;
        for r in (k + 1)..n {
            let factor = *a.get(r * n + k)? / diag;
            if factor == 0.0 {
                continue;
            }
            for c in k..n {
                let kc = *a.get(k * n + c)?;
                if let Some(rc) = a.get_mut(r * n + c) {
                    *rc -= factor * kc;
                }
            }
            let bk = *b.get(k)?;
            if let Some(br) = b.get_mut(r) {
                *br -= factor * bk;
            }
        }
    }
    let mut x = vec![0.0f64; n];
    for r in (0..n).rev() {
        let mut rhs = *b.get(r)?;
        for c in (r + 1)..n {
            rhs -= *a.get(r * n + c)? * *x.get(c)?;
        }
        let diag = *a.get(r * n + r)?;
        if let Some(xr) = x.get_mut(r) {
            *xr = rhs / diag;
        }
    }
    Some(x)
}
