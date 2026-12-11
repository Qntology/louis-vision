use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::SolidCraftError;

/// Validated finite `f64` rejecting `NaN` and `+/-Infinity` at CAD boundaries.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct FiniteF64(f64);

impl FiniteF64 {
    pub fn new(value: f64, label: &str) -> Result<Self, SolidCraftError> {
        if !value.is_finite() {
            return Err(SolidCraftError::NonFiniteFloat(label.to_string()));
        }
        Ok(Self(value))
    }

    #[inline]
    pub fn get(self) -> f64 {
        self.0
    }
}

#[inline]
pub fn ensure_finite_3(v: [f64; 3], label: &str) -> Result<[f64; 3], SolidCraftError> {
    if !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite() {
        return Err(SolidCraftError::NonFiniteFloat(label.to_string()));
    }
    Ok(v)
}

#[inline]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Derives a deterministic 64-bit `twin_seed` from canonical tag & sorted parameter map.
pub fn derive_twin_seed(tag: &str, params: &BTreeMap<String, f64>) -> u64 {
    let mut buf = Vec::with_capacity(tag.len() + params.len() * 24);
    buf.extend_from_slice(tag.as_bytes());
    buf.push(0x1e);
    for (k, v) in params {
        buf.extend_from_slice(k.as_bytes());
        buf.push(b'=');
        // Canonicalize -0.0 to +0.0 before bit representation
        let clean = if *v == 0.0 { 0.0 } else { *v };
        buf.extend_from_slice(&clean.to_le_bytes());
        buf.push(b';');
    }
    fnv1a64(&buf)
}

/// Quantizes millimeters onto an exact 1 micrometer (`1e-3 mm`) grid for deterministic
/// vertex deduplication across platforms.
#[inline]
pub fn quantize_um(mm: f64) -> i64 {
    (mm * 1_000.0).round() as i64
}

#[inline]
pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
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
pub fn norm3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

#[inline]
pub fn normalize3(a: [f64; 3]) -> [f64; 3] {
    let l = norm3(a);
    if l <= 1e-12 {
        [0.0, 0.0, 1.0]
    } else {
        [a[0] / l, a[1] / l, a[2] / l]
    }
}

pub fn mat3_mul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

pub fn mat3_vec(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub fn mat3_transpose(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [m[0][0], m[1][0], m[2][0]],
        [m[0][1], m[1][1], m[2][1]],
        [m[0][2], m[1][2], m[2][2]],
    ]
}

pub fn mat3_det(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}
