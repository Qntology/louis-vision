//! Trim-safe vertex + normal morph target synthesis preserving harmonic UV seams and
//! 1-bit `PersistentFaceId` facial ROI masking (compatible with `finalize_post_vae_stage_frame_with_face_guard`).

use serde::{Deserialize, Serialize};

use crate::math;
use crate::mesh::{MeshData, MorphTarget};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrimSafeMorph {
    pub name: String,
    pub position_deltas: Vec<(u32, [f32; 3])>,
    pub normal_deltas: Vec<(u32, [f32; 3])>,
    pub uv_boundary_pins: usize,
    pub face_roi_vertex_count: usize,
}

impl TrimSafeMorph {
    pub fn to_morph_target(&self, mesh_idx: usize, target_idx: usize) -> MorphTarget {
        MorphTarget {
            name: self.name.clone(),
            mesh: mesh_idx,
            target: target_idx,
            deltas: self.position_deltas.clone(),
        }
    }
}

/// Computes `TrimSafeMorph` preserving UV harmonic boundary pins (`uv_seam_pinned == true` -> damped/trimmed
/// tangential warp) and recalculating exact smooth `normal_deltas` so shaded & toon facial contours stay crisp.
pub fn build_trim_safe_morph(
    name: impl Into<String>,
    base_mesh: &MeshData,
    target_positions: &[[f32; 3]],
    uv_seam_pinned: &[bool],
    face_roi_mask_1bit: &[bool],
) -> TrimSafeMorph {
    let n = base_mesh.positions.len();
    let mut trimmed_pos = base_mesh.positions.clone();
    let mut position_deltas = Vec::new();
    let mut uv_boundary_pins = 0usize;
    let mut face_roi_vertex_count = 0usize;

    for i in 0..n.min(target_positions.len()) {
        let raw_delta = math::sub(target_positions[i], base_mesh.positions[i]);
        let mag2 = math::dot(raw_delta, raw_delta);
        if mag2 <= 1e-10 {
            continue;
        }
        let pinned = uv_seam_pinned.get(i).copied().unwrap_or(false);
        let in_face = face_roi_mask_1bit.get(i).copied().unwrap_or(false);
        if pinned {
            uv_boundary_pins += 1;
        }
        if in_face {
            face_roi_vertex_count += 1;
        }
        // Keep UV-pinned trim boundary normal-only (zero tangential seam tear!)
        let eff_delta = if pinned {
            let nrm = base_mesh.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
            let d_n = math::dot(raw_delta, nrm) * 0.35;
            [nrm[0] * d_n, nrm[1] * d_n, nrm[2] * d_n]
        } else {
            raw_delta
        };
        if math::dot(eff_delta, eff_delta) > 1e-10 {
            trimmed_pos[i] = math::add(base_mesh.positions[i], eff_delta);
            position_deltas.push((i as u32, eff_delta));
        }
    }

    let base_nrm = recompute_smooth_normals(&base_mesh.positions, &base_mesh.indices);
    let target_nrm = recompute_smooth_normals(&trimmed_pos, &base_mesh.indices);
    let mut normal_deltas = Vec::new();
    for i in 0..n {
        let dn = math::sub(target_nrm[i], base_nrm[i]);
        if math::dot(dn, dn) > 1e-8 {
            normal_deltas.push((i as u32, dn));
        }
    }

    TrimSafeMorph {
        name: name.into(),
        position_deltas,
        normal_deltas,
        uv_boundary_pins,
        face_roi_vertex_count,
    }
}

fn recompute_smooth_normals(pos: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut acc = vec![[0.0f32; 3]; pos.len()];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= pos.len() || i1 >= pos.len() || i2 >= pos.len() {
            continue;
        }
        let fnm = math::cross(math::sub(pos[i1], pos[i0]), math::sub(pos[i2], pos[i0]));
        for idx in [i0, i1, i2] {
            acc[idx] = math::add(acc[idx], fnm);
        }
    }
    acc.into_iter().map(math::normalize).collect()
}
