//! 4-View (`0 deg / 45 deg / 90 deg / 180 deg`) Albedo-Unlit R2V Slot 0 turnaround renderer
//! paired with 40-degree dihedral crease + silhouette guide pass (Rule 6 pure CPU rasterizer).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::math;
use crate::mesh::MeshData;

pub const R2V_TURNAROUND_ANGLES_DEG: [f32; 4] = [0.0, 45.0, 90.0, 180.0];
pub const CREASE_ANGLE_THRESHOLD_DEG: f32 = 40.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turnaround4ViewOut {
    pub width: u32,
    pub height: u32,
    pub panel_width: u32,
    pub angles_deg: [f32; 4],
    pub albedo_unlit_rgba: Vec<u8>,
    pub crease_guide_rgba: Vec<u8>,
    pub foreground_pixels_per_view: [usize; 4],
}

/// Renders a 4-panel horizontal R2V Slot 0 turnaround sheet (`0/45/90/180 deg`) of `mesh`:
/// - `albedo_unlit_rgba`: flat unlit material color (0 baked lighting/shadows)
/// - `crease_guide_rgba`: crisp `#000000` silhouette + >=40 deg dihedral crease lines on `#ffffff`
pub fn render_4view_r2v_slot0_turnaround(
    mesh: &MeshData,
    panel_w: u32,
    panel_h: u32,
) -> Turnaround4ViewOut {
    let pw = panel_w.max(64);
    let ph = panel_h.max(64);
    let total_w = pw * 4;
    let mut albedo = vec![255u8; (total_w as usize) * (ph as usize) * 4];
    let mut guide = vec![255u8; (total_w as usize) * (ph as usize) * 4];
    for px in albedo.chunks_exact_mut(4) {
        // Light neutral keying-safe matte background (alpha = 0 for compositor)
        px.copy_from_slice(&[24, 28, 36, 0]);
    }

    let (mn, mx) = mesh.bounds();
    let cx = 0.5 * (mn[0] + mx[0]);
    let cy = 0.5 * (mn[1] + mx[1]);
    let cz = 0.5 * (mn[2] + mx[2]);
    let span_y = (mx[1] - mn[1]).max(0.2);
    let span_xz = (mx[0] - mn[0]).max(mx[2] - mn[2]).max(0.2);
    let half_extent = 0.58 * span_y.max(span_xz);

    // Precompute per-triangle colors & face normals + vertex shading normals + edge adjacency
    let mut tri_color = Vec::<[u8; 3]>::with_capacity(mesh.indices.len() / 3);
    let mut tri_normal = Vec::<[f32; 3]>::with_capacity(mesh.indices.len() / 3);
    let mut tri_shade_normal = Vec::<[f32; 3]>::with_capacity(mesh.indices.len() / 3);
    let mut tri_verts = Vec::<[usize; 3]>::with_capacity(mesh.indices.len() / 3);

    // Build triangle-to-material lookup
    let mut tri_mat = vec![0usize; mesh.indices.len() / 3];
    if mesh.primitives.is_empty() {
        // default mat 0
    } else {
        for prim in &mesh.primitives {
            let start = (prim.first_index as usize) / 3;
            let count = (prim.index_count as usize) / 3;
            for t in start..(start + count).min(tri_mat.len()) {
                tri_mat[t] = prim.material;
            }
        }
    }

    let mut edge_faces: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (t_idx, chunk) in mesh.indices.chunks_exact(3).enumerate() {
        let i0 = chunk[0] as usize;
        let i1 = chunk[1] as usize;
        let i2 = chunk[2] as usize;
        if i0 >= mesh.positions.len() || i1 >= mesh.positions.len() || i2 >= mesh.positions.len() {
            continue;
        }
        let p0 = mesh.positions[i0];
        let p1 = mesh.positions[i1];
        let p2 = mesh.positions[i2];
        let fnm = math::normalize(math::cross(math::sub(p1, p0), math::sub(p2, p0)));
        let mat_idx = tri_mat.get(t_idx).copied().unwrap_or(0);
        let base_col = mesh
            .materials
            .get(mat_idx)
            .map_or([255.0, 214.0, 0.0, 1.0], |m| m.base_color);
        let col = [
            (base_col[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (base_col[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (base_col[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        let real_idx = tri_verts.len();
        tri_verts.push([i0, i1, i2]);
        tri_color.push(col);
        tri_normal.push(fnm);
        let n_avg = if i0 < mesh.normals.len() && i1 < mesh.normals.len() && i2 < mesh.normals.len() {
            let sum = math::add(math::add(mesh.normals[i0], mesh.normals[i1]), mesh.normals[i2]);
            if math::dot(sum, sum) > 1e-12 {
                math::normalize(sum)
            } else {
                fnm
            }
        } else {
            fnm
        };
        tri_shade_normal.push(n_avg);
        for &(a, b) in &[(i0, i1), (i1, i2), (i2, i0)] {
            let key = if a < b { (a, b) } else { (b, a) };
            edge_faces.entry(key).or_default().push(real_idx);
        }
    }

    // Collect crease edges where dihedral angle >= 40 degrees
    let cos_thresh = CREASE_ANGLE_THRESHOLD_DEG.to_radians().cos();
    let mut crease_edges: Vec<(usize, usize)> = Vec::new();
    for (&(a, b), faces) in &edge_faces {
        if faces.len() == 1 {
            crease_edges.push((a, b));
        } else if faces.len() >= 2 {
            let n0 = tri_normal[faces[0]];
            let n1 = tri_normal[faces[1]];
            if math::dot(n0, n1) < cos_thresh {
                crease_edges.push((a, b));
            }
        }
    }

    let mut fg_counts = [0usize; 4];
    for (view_i, &deg) in R2V_TURNAROUND_ANGLES_DEG.iter().enumerate() {
        let rad = deg.to_radians();
        let (sr, cr) = rad.sin_cos();
        let x_off = (view_i as u32) * pw;
        let mut zbuf = vec![f32::NEG_INFINITY; (pw as usize) * (ph as usize)];
        let mut fg_mask = vec![false; (pw as usize) * (ph as usize)];

        let project = |p: [f32; 3]| -> (f32, f32, f32) {
            let rx = p[0] - cx;
            let ry = p[1] - cy;
            let rz = p[2] - cz;
            let vx = rx * cr + rz * sr;
            let vz = -rx * sr + rz * cr;
            let sx = ((vx / (2.0 * half_extent)) + 0.5) * (pw as f32 - 1.0);
            let sy = (0.5 - (ry / (2.0 * half_extent))) * (ph as f32 - 1.0);
            (sx, sy, vz)
        };
        let cam_dir = [-sr, 0.0f32, cr];

        for (t_idx, &[i0, i1, i2]) in tri_verts.iter().enumerate() {
            // Cull inverted-hull front shells / backfaces facing away from the camera
            if math::dot(tri_shade_normal[t_idx], cam_dir) < -0.02 {
                continue;
            }
            let (x0, y0, z0) = project(mesh.positions[i0]);
            let (x1, y1, z1) = project(mesh.positions[i1]);
            let (x2, y2, z2) = project(mesh.positions[i2]);
            let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
            if area.abs() < 1e-4 {
                continue;
            }
            let min_x = (x0.min(x1).min(x2).floor() as i32).max(0) as u32;
            let max_x = (x0.max(x1).max(x2).ceil() as i32).min(pw as i32 - 1) as u32;
            let min_y = (y0.min(y1).min(y2).floor() as i32).max(0) as u32;
            let max_y = (y0.max(y1).max(y2).ceil() as i32).min(ph as i32 - 1) as u32;
            let inv_area = 1.0 / area;
            let col = tri_color[t_idx];

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let cxp = px as f32 + 0.5;
                    let cyp = py as f32 + 0.5;
                    let w0 = ((x1 - cxp) * (y2 - cyp) - (y1 - cyp) * (x2 - cxp)) * inv_area;
                    let w1 = ((x2 - cxp) * (y0 - cyp) - (y2 - cyp) * (x0 - cxp)) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                        let z = w0 * z0 + w1 * z1 + w2 * z2;
                        let local_idx = (py as usize) * (pw as usize) + (px as usize);
                        if z > zbuf[local_idx] {
                            zbuf[local_idx] = z;
                            fg_mask[local_idx] = true;
                            let gx = (x_off + px) as usize;
                            let out_off = ((py as usize) * (total_w as usize) + gx) * 4;
                            albedo[out_off] = col[0];
                            albedo[out_off + 1] = col[1];
                            albedo[out_off + 2] = col[2];
                            albedo[out_off + 3] = 255;
                        }
                    }
                }
            }
        }

        // Draw crisp 1-px silhouette contours onto crease guide
        let mut view_fg = 0usize;
        for py in 0..ph {
            for px in 0..pw {
                let li = (py as usize) * (pw as usize) + (px as usize);
                if !fg_mask[li] {
                    continue;
                }
                view_fg += 1;
                let is_edge = px == 0
                    || py == 0
                    || px + 1 == pw
                    || py + 1 == ph
                    || !fg_mask[li - 1]
                    || !fg_mask[li + 1]
                    || !fg_mask[li - pw as usize]
                    || !fg_mask[li + pw as usize];
                if is_edge {
                    let gx = (x_off + px) as usize;
                    let off = ((py as usize) * (total_w as usize) + gx) * 4;
                    guide[off..off + 4].copy_from_slice(&[0, 0, 0, 255]);
                }
            }
        }
        fg_counts[view_i] = view_fg;

        // Draw front-facing 40 deg crease edges onto guide map
        for &(ia, ib) in &crease_edges {
            let (ax, ay, az) = project(mesh.positions[ia]);
            let (bx, by, bz) = project(mesh.positions[ib]);
            let steps = (ax - bx).hypot(ay - by).ceil().max(1.0) as usize;
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                let px = (ax + (bx - ax) * t).round() as i32;
                let py = (ay + (by - ay) * t).round() as i32;
                let pz = az + (bz - az) * t;
                if px >= 0 && px < pw as i32 && py >= 0 && py < ph as i32 {
                    let li = (py as usize) * (pw as usize) + (px as usize);
                    if pz + 0.02 >= zbuf[li] {
                        let gx = (x_off + px as u32) as usize;
                        let off = ((py as usize) * (total_w as usize) + gx) * 4;
                        guide[off..off + 4].copy_from_slice(&[0, 0, 0, 255]);
                    }
                }
            }
        }
    }

    Turnaround4ViewOut {
        width: total_w,
        height: ph,
        panel_width: pw,
        angles_deg: R2V_TURNAROUND_ANGLES_DEG,
        albedo_unlit_rgba: albedo,
        crease_guide_rgba: guide,
        foreground_pixels_per_view: fg_counts,
    }
}
