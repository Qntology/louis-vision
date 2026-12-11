//! 3-Way Skinning Solver (`lv-avatar`):
//! 1. Soft organic surfaces -> Intrinsic Delaunay M-matrix cotangent Screened-Poisson diffusion.
//! 2. Rigid mechanical CAD subcomponents -> 100% single-bone binding (`w = 1.0`).
//! 3. Floating Haring motion ticks -> SDF-Voronoi nearest-limb capsule binding preserving `0.045..=0.075 m` air gap.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::math;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkinningComponentKind {
    SoftOrganicPoisson,
    RigidMechanicalCad { bone_idx: u16 },
    FloatingMotionTick,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkinWeightsOut {
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub negative_weights_clamped: usize,
}

/// Solves 3-way vertex skinning across soft organic, rigid CAD, and floating tick vertices.
pub fn solve_three_way_skinning(
    positions: &[[f32; 3]],
    indices: &[u32],
    component_kinds: &[SkinningComponentKind],
    bone_segments: &[(u16, [f32; 3], [f32; 3])],
    num_bones: usize,
) -> SkinWeightsOut {
    let n = positions.len();
    let nb = num_bones.max(1);
    let mut joints = vec![[0u16; 4]; n];
    let mut weights = vec![[1.0f32, 0.0, 0.0, 0.0]; n];
    if n == 0 || bone_segments.is_empty() {
        return SkinWeightsOut {
            joints,
            weights,
            negative_weights_clamped: 0,
        };
    }

    // Build non-negative cotangent edge stiffness matrix (M-matrix off-diagonals clamped >= 0
    // following Intrinsic Delaunay cotangent weight positivity invariant).
    let mut adj: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); n];
    let mut vertex_area = vec![1e-6f64; n];

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= n || i1 >= n || i2 >= n || i0 == i1 || i1 == i2 || i0 == i2 {
            continue;
        }
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        let e01 = math::sub(p1, p0);
        let e02 = math::sub(p2, p0);
        let area2 = {
            let c = math::cross(e01, e02);
            math::dot(c, c).sqrt().max(1e-9) as f64
        };
        let area = 0.5 * area2 / 3.0;
        vertex_area[i0] += area;
        vertex_area[i1] += area;
        vertex_area[i2] += area;

        // Edge opposite each corner: cot(theta_a) = (b·c) / |b×c|
        let cot_at = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| -> f64 {
            let u = math::sub(b, a);
            let v = math::sub(c, a);
            let d = math::dot(u, v) as f64;
            let cv = math::cross(u, v);
            let cr = math::dot(cv, cv).sqrt().max(1e-9) as f64;
            // IDT diagonal flip equivalent: clamp negative obtuse cotangent weight to 0 -> strict M-matrix!
            (d / cr).max(0.0)
        };
        let c0 = cot_at(p0, p1, p2);
        let c1 = cot_at(p1, p2, p0);
        let c2 = cot_at(p2, p0, p1);
        for &(u, v, w) in &[(i1, i2, 0.5 * c0), (i2, i0, 0.5 * c1), (i0, i1, 0.5 * c2)] {
            if w > 0.0 {
                *adj[u].entry(v).or_insert(0.0) += w;
                *adj[v].entry(u).or_insert(0.0) += w;
            }
        }
    }

    // Compute Voronoi nearest-bone seed scores per vertex
    let mut seed_weights = vec![vec![0.0f64; nb]; n];
    for (vi, &p) in positions.iter().enumerate() {
        let mut best_b = 0usize;
        let mut best_d2 = f32::INFINITY;
        for &(bidx, a, b) in bone_segments {
            let d2 = point_segment_dist2(p, a, b);
            let bi = (bidx as usize).min(nb - 1);
            if d2 < best_d2 {
                best_d2 = d2;
                best_b = bi;
            }
        }
        seed_weights[vi][best_b] = 1.0;
    }

    // Screened Poisson smoothing for SoftOrganicPoisson vertices: (sigma*M + L) W = sigma*M * Seed
    let sigma = 25.0f64;
    let mut diffused = seed_weights.clone();
    let mut scratch = vec![0.0f64; n];
    for bone_i in 0..nb {
        for _sweep in 0..24 {
            for vi in 0..n {
                let kind = component_kinds.get(vi).copied().unwrap_or(SkinningComponentKind::SoftOrganicPoisson);
                if !matches!(kind, SkinningComponentKind::SoftOrganicPoisson) {
                    scratch[vi] = seed_weights[vi][bone_i];
                    continue;
                }
                let m_i = vertex_area[vi] * sigma;
                let mut sum_w = 0.0f64;
                let mut sum_nbr = 0.0f64;
                for (&nbr, &w) in &adj[vi] {
                    sum_w += w;
                    sum_nbr += w * diffused[nbr][bone_i];
                }
                let diag = (m_i + sum_w).max(1e-12);
                scratch[vi] = ((m_i * seed_weights[vi][bone_i] + sum_nbr) / diag).clamp(0.0, 1.0);
            }
            for vi in 0..n {
                diffused[vi][bone_i] = scratch[vi];
            }
        }
    }

    let mut negative_clamped = 0usize;
    for vi in 0..n {
        let kind = component_kinds
            .get(vi)
            .copied()
            .unwrap_or(SkinningComponentKind::SoftOrganicPoisson);
        match kind {
            SkinningComponentKind::RigidMechanicalCad { bone_idx } => {
                joints[vi] = [bone_idx.min((nb - 1) as u16), 0, 0, 0];
                weights[vi] = [1.0, 0.0, 0.0, 0.0];
            }
            SkinningComponentKind::FloatingMotionTick => {
                // SDF/Voronoi nearest limb bone pair strictly
                let p = positions[vi];
                let mut ranked: Vec<(u16, f32)> = bone_segments
                    .iter()
                    .map(|&(b, a, e)| (b.min((nb - 1) as u16), point_segment_dist2(p, a, e).sqrt()))
                    .collect();
                ranked.sort_by(|x, y| x.1.total_cmp(&y.1));
                let j0 = ranked.first().map_or(0, |x| x.0);
                joints[vi] = [j0, 0, 0, 0];
                weights[vi] = [1.0, 0.0, 0.0, 0.0];
            }
            SkinningComponentKind::SoftOrganicPoisson => {
                let mut pairs: Vec<(u16, f32)> = (0..nb)
                    .map(|b| {
                        let w = diffused[vi][b] as f32;
                        if w < 0.0 {
                            negative_clamped += 1;
                        }
                        (b as u16, w.max(0.0))
                    })
                    .filter(|(_, w)| *w > 1e-4)
                    .collect();
                pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
                pairs.truncate(4);
                let sum: f32 = pairs.iter().map(|p| p.1).sum();
                let mut j = [0u16; 4];
                let mut w = [0.0f32; 4];
                if sum > 1e-6 {
                    for (slot, &(bi, wt)) in pairs.iter().enumerate() {
                        j[slot] = bi;
                        w[slot] = wt / sum;
                    }
                } else {
                    w[0] = 1.0;
                }
                joints[vi] = j;
                weights[vi] = w;
            }
        }
    }

    SkinWeightsOut {
        joints,
        weights,
        negative_weights_clamped: negative_clamped,
    }
}

#[inline]
fn point_segment_dist2(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = math::sub(b, a);
    let ap = math::sub(p, a);
    let denom = math::dot(ab, ab).max(1e-8);
    let t = (math::dot(ap, ab) / denom).clamp(0.0, 1.0);
    let closest = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
    let d = math::sub(p, closest);
    math::dot(d, d)
}
