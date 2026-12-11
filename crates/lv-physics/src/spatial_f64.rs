use serde::{Deserialize, Serialize};

/// 6D spatial vector `[angular (rx, ry, rz); linear (vx, vy, vz)]` in SI `f64`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpatialVec6 {
    pub w: [f64; 3],
    pub v: [f64; 3],
}

impl SpatialVec6 {
    #[inline]
    pub fn new(w: [f64; 3], v: [f64; 3]) -> Self {
        Self { w, v }
    }

    #[inline]
    pub fn zero() -> Self {
        Self::default()
    }

    #[inline]
    pub fn add(self, rhs: Self) -> Self {
        Self {
            w: [self.w[0] + rhs.w[0], self.w[1] + rhs.w[1], self.w[2] + rhs.w[2]],
            v: [self.v[0] + rhs.v[0], self.v[1] + rhs.v[1], self.v[2] + rhs.v[2]],
        }
    }

    #[inline]
    pub fn sub(self, rhs: Self) -> Self {
        Self {
            w: [self.w[0] - rhs.w[0], self.w[1] - rhs.w[1], self.w[2] - rhs.w[2]],
            v: [self.v[0] - rhs.v[0], self.v[1] - rhs.v[1], self.v[2] - rhs.v[2]],
        }
    }

    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self {
            w: [self.w[0] * s, self.w[1] * s, self.w[2] * s],
            v: [self.v[0] * s, self.v[1] * s, self.v[2] * s],
        }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f64 {
        self.w[0] * rhs.w[0]
            + self.w[1] * rhs.w[1]
            + self.w[2] * rhs.w[2]
            + self.v[0] * rhs.v[0]
            + self.v[1] * rhs.v[1]
            + self.v[2] * rhs.v[2]
    }

    /// Spatial motion cross product `v x m`.
    #[inline]
    pub fn crm(self, m: Self) -> Self {
        Self {
            w: cross3(self.w, m.w),
            v: add3(cross3(self.w, m.v), cross3(self.v, m.w)),
        }
    }

    /// Spatial force cross product `v x* f`.
    #[inline]
    pub fn crf(self, f: Self) -> Self {
        Self {
            w: add3(cross3(self.w, f.w), cross3(self.v, f.v)),
            v: cross3(self.w, f.v),
        }
    }

    pub fn to_array(self) -> [f64; 6] {
        [self.w[0], self.w[1], self.w[2], self.v[0], self.v[1], self.v[2]]
    }

    pub fn from_array(a: [f64; 6]) -> Self {
        Self {
            w: [a[0], a[1], a[2]],
            v: [a[3], a[4], a[5]],
        }
    }
}

/// 6x6 spatial matrix stored row-major.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mat6(pub [[f64; 6]; 6]);

impl Default for Mat6 {
    fn default() -> Self {
        Self::zero()
    }
}

impl Mat6 {
    #[inline]
    pub fn zero() -> Self {
        Self([[0.0; 6]; 6])
    }

    #[inline]
    pub fn add(self, rhs: Self) -> Self {
        let mut out = [[0.0; 6]; 6];
        for r in 0..6 {
            for c in 0..6 {
                let a = self.get(r, c);
                let b = rhs.get(r, c);
                if let Some(slot) = out.get_mut(r).and_then(|row| row.get_mut(c)) {
                    *slot = a + b;
                }
            }
        }
        Self(out)
    }

    #[inline]
    pub fn sub(self, rhs: Self) -> Self {
        let mut out = [[0.0; 6]; 6];
        for r in 0..6 {
            for c in 0..6 {
                let a = self.get(r, c);
                let b = rhs.get(r, c);
                if let Some(slot) = out.get_mut(r).and_then(|row| row.get_mut(c)) {
                    *slot = a - b;
                }
            }
        }
        Self(out)
    }

    #[inline]
    pub fn mul_vec(self, v: SpatialVec6) -> SpatialVec6 {
        let x = v.to_array();
        let mut out = [0.0f64; 6];
        for r in 0..6 {
            let mut sum = 0.0;
            for c in 0..6 {
                sum += self.get(r, c) * x.get(c).copied().unwrap_or(0.0);
            }
            if let Some(slot) = out.get_mut(r) {
                *slot = sum;
            }
        }
        SpatialVec6::from_array(out)
    }

    #[inline]
    pub fn mul_mat(self, rhs: Self) -> Self {
        let mut out = [[0.0f64; 6]; 6];
        for r in 0..6 {
            for c in 0..6 {
                let mut sum = 0.0;
                for k in 0..6 {
                    sum += self.get(r, k) * rhs.get(k, c);
                }
                if let Some(slot) = out.get_mut(r).and_then(|row| row.get_mut(c)) {
                    *slot = sum;
                }
            }
        }
        Self(out)
    }

    #[inline]
    pub fn get(self, r: usize, c: usize) -> f64 {
        self.0.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
    }

    #[inline]
    pub fn set(&mut self, r: usize, c: usize, v: f64) {
        if let Some(slot) = self.0.get_mut(r).and_then(|row| row.get_mut(c)) {
            *slot = v;
        }
    }

    /// Rigid-body 6x6 spatial inertia at link origin from `(mass, com, inertia_about_com)`.
    pub fn spatial_inertia(mass: f64, com: [f64; 3], ic: [[f64; 3]; 3]) -> Self {
        let cx = skew3(com);
        let cx_t = mat3_transpose(cx);
        let top_left = mat3_add(ic, mat3_scale(mat3_mul(cx, cx_t), mass));
        let top_right = mat3_scale(cx, mass);
        let bot_left = mat3_scale(cx_t, mass);
        let mut m = [[0.0f64; 6]; 6];
        for r in 0..3 {
            for c in 0..3 {
                if let Some(s) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
                    *s = top_left.get(r).and_then(|w| w.get(c)).copied().unwrap_or(0.0);
                }
                if let Some(s) = m.get_mut(r).and_then(|row| row.get_mut(c + 3)) {
                    *s = top_right.get(r).and_then(|w| w.get(c)).copied().unwrap_or(0.0);
                }
                if let Some(s) = m.get_mut(r + 3).and_then(|row| row.get_mut(c)) {
                    *s = bot_left.get(r).and_then(|w| w.get(c)).copied().unwrap_or(0.0);
                }
                if let Some(s) = m.get_mut(r + 3).and_then(|row| row.get_mut(c + 3)) {
                    *s = if r == c { mass } else { 0.0 };
                }
            }
        }
        Self(m)
    }
}

/// Unit quaternion `(w, x, y, z)` with singularity-free SO(3) exponential map.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quat64 {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Default for Quat64 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat64 {
    pub const IDENTITY: Self = Self {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub fn normalize(self) -> Self {
        let n = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if n <= 1e-15 {
            Self::IDENTITY
        } else {
            Self {
                w: self.w / n,
                x: self.x / n,
                y: self.y / n,
                z: self.z / n,
            }
        }
    }

    pub fn mul(self, rhs: Self) -> Self {
        Self {
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
        }
    }

    pub fn conj(self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    pub fn rotate_vec(self, v: [f64; 3]) -> [f64; 3] {
        let qv = [self.x, self.y, self.z];
        let uv = cross3(qv, v);
        let uuv = cross3(qv, uv);
        [
            v[0] + 2.0 * (self.w * uv[0] + uuv[0]),
            v[1] + 2.0 * (self.w * uv[1] + uuv[1]),
            v[2] + 2.0 * (self.w * uv[2] + uuv[2]),
        ]
    }

    pub fn from_axis_angle(axis: [f64; 3], angle_rad: f64) -> Self {
        let l = dot3(axis, axis).sqrt();
        if l <= 1e-12 || angle_rad.abs() <= 1e-15 {
            return Self::IDENTITY;
        }
        let u = [axis[0] / l, axis[1] / l, axis[2] / l];
        let half = 0.5 * angle_rad;
        let s = half.sin();
        Self {
            w: half.cos(),
            x: u[0] * s,
            y: u[1] * s,
            z: u[2] * s,
        }
        .normalize()
    }

    pub fn from_rotvec(rotvec: [f64; 3]) -> Self {
        let ang = dot3(rotvec, rotvec).sqrt();
        if ang <= 1e-12 {
            let h = 0.5;
            return Self {
                w: 1.0,
                x: h * rotvec[0],
                y: h * rotvec[1],
                z: h * rotvec[2],
            }
            .normalize();
        }
        Self::from_axis_angle(rotvec, ang)
    }

    pub fn to_mat3(self) -> [[f64; 3]; 3] {
        let Self { w, x, y, z } = self.normalize();
        let xx = x * x;
        let yy = y * y;
        let zz = z * z;
        let xy = x * y;
        let xz = x * z;
        let yz = y * z;
        let wx = w * x;
        let wy = w * y;
        let wz = w * z;
        [
            [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
            [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
            [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
        ]
    }

    #[inline]
    pub fn integrate_body_omega(self, omega_body: [f64; 3], dt: f64) -> Self {
        let dq = Self::from_rotvec([omega_body[0] * dt, omega_body[1] * dt, omega_body[2] * dt]);
        self.mul(dq).normalize()
    }
}

/// Rigid spatial transform mapping frame A to B (`rot` maps B->A in Plucker convention,
/// matching Featherstone's `X_BA` from parent to child with `r_ab` offset in parent frame).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpatialTransform {
    /// Rotation `E` mapping vector in frame A to frame B: `v_B = E v_A`.
    pub e: [[f64; 3]; 3],
    /// Origin of frame B expressed in frame A (`r_AB`).
    pub r: [f64; 3],
}

impl Default for SpatialTransform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl SpatialTransform {
    pub const IDENTITY: Self = Self {
        e: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        r: [0.0, 0.0, 0.0],
    };

    /// Transforms spatial motion vector from A to B: `v_B = X * v_A`.
    #[inline]
    pub fn apply_motion(self, m: SpatialVec6) -> SpatialVec6 {
        let rx_w = cross3(m.w, self.r);
        SpatialVec6 {
            w: mat3_vec(self.e, m.w),
            v: mat3_vec(self.e, add3(m.v, rx_w)),
        }
    }

    /// Dual inverse-transpose `X^T * f_B = f_A` (maps child spatial wrench back to parent).
    #[inline]
    pub fn apply_force_transpose(self, f_b: SpatialVec6) -> SpatialVec6 {
        let et = mat3_transpose(self.e);
        let et_w = mat3_vec(et, f_b.w);
        let et_v = mat3_vec(et, f_b.v);
        SpatialVec6 {
            w: add3(et_w, cross3(self.r, et_v)),
            v: et_v,
        }
    }

    /// Full 6x6 motion transform matrix `X`.
    pub fn to_mat6(self) -> Mat6 {
        let neg_e_rx = mat3_mul(self.e, skew3(scale3(self.r, -1.0)));
        let mut m = [[0.0f64; 6]; 6];
        for r in 0..3 {
            for c in 0..3 {
                let e_rc = self.e.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0);
                let b_rc = neg_e_rx.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0);
                if let Some(s) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
                    *s = e_rc;
                }
                if let Some(s) = m.get_mut(r + 3).and_then(|row| row.get_mut(c + 3)) {
                    *s = e_rc;
                }
                if let Some(s) = m.get_mut(r + 3).and_then(|row| row.get_mut(c)) {
                    *s = b_rc;
                }
            }
        }
        Mat6(m)
    }

    /// Similarity transform for articulated inertia back to parent: `X^T * I_A * X`.
    pub fn pullback_inertia(self, ia: Mat6) -> Mat6 {
        let x = self.to_mat6();
        let mut xt = Mat6::zero();
        for r in 0..6 {
            for c in 0..6 {
                xt.set(r, c, x.get(c, r));
            }
        }
        xt.mul_mat(ia).mul_mat(x)
    }
}

#[inline]
pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
pub fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub fn skew3(v: [f64; 3]) -> [[f64; 3]; 3] {
    [[0.0, -v[2], v[1]], [v[2], 0.0, -v[0]], [-v[1], v[0], 0.0]]
}

#[inline]
pub fn mat3_vec(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub fn mat3_mul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            let mut sum = 0.0;
            for k in 0..3 {
                let ak = a.get(r).and_then(|row| row.get(k)).copied().unwrap_or(0.0);
                let bk = b.get(k).and_then(|row| row.get(c)).copied().unwrap_or(0.0);
                sum += ak * bk;
            }
            if let Some(s) = out.get_mut(r).and_then(|row| row.get_mut(c)) {
                *s = sum;
            }
        }
    }
    out
}

pub fn mat3_transpose(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [m[0][0], m[1][0], m[2][0]],
        [m[0][1], m[1][1], m[2][1]],
        [m[0][2], m[1][2], m[2][2]],
    ]
}

pub fn mat3_add(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [a[0][0] + b[0][0], a[0][1] + b[0][1], a[0][2] + b[0][2]],
        [a[1][0] + b[1][0], a[1][1] + b[1][1], a[1][2] + b[1][2]],
        [a[2][0] + b[2][0], a[2][1] + b[2][1], a[2][2] + b[2][2]],
    ]
}

pub fn mat3_scale(m: [[f64; 3]; 3], s: f64) -> [[f64; 3]; 3] {
    [
        [m[0][0] * s, m[0][1] * s, m[0][2] * s],
        [m[1][0] * s, m[1][1] * s, m[1][2] * s],
        [m[2][0] * s, m[2][1] * s, m[2][2] * s],
    ]
}

/// Solves small symmetric positive-definite system `A x = b` (`n <= 64`) via Cholesky / Gaussian elimination.
pub fn solve_small_linear(n: usize, a: &[f64], b: &[f64]) -> Option<Vec<f64>> {
    if n == 0 || a.len() != n * n || b.len() != n {
        return None;
    }
    let mut mat = a.to_vec();
    let mut rhs = b.to_vec();
    for k in 0..n {
        let mut p_row = k;
        let mut p_abs = mat.get(k * n + k)?.abs();
        for r in (k + 1)..n {
            let v = mat.get(r * n + k)?.abs();
            if v > p_abs {
                p_abs = v;
                p_row = r;
            }
        }
        if p_abs < 1e-14 {
            return None;
        }
        if p_row != k {
            for c in k..n {
                mat.swap(k * n + c, p_row * n + c);
            }
            rhs.swap(k, p_row);
        }
        let diag = *mat.get(k * n + k)?;
        for r in (k + 1)..n {
            let f = *mat.get(r * n + k)? / diag;
            for c in k..n {
                let val = *mat.get(k * n + c)?;
                if let Some(s) = mat.get_mut(r * n + c) {
                    *s -= f * val;
                }
            }
            let rk = *rhs.get(k)?;
            if let Some(s) = rhs.get_mut(r) {
                *s -= f * rk;
            }
        }
    }
    let mut x = vec![0.0f64; n];
    for r in (0..n).rev() {
        let mut acc = *rhs.get(r)?;
        for c in (r + 1)..n {
            acc -= *mat.get(r * n + c)? * *x.get(c)?;
        }
        let diag = *mat.get(r * n + r)?;
        if let Some(slot) = x.get_mut(r) {
            *slot = acc / diag;
        }
    }
    Some(x)
}
