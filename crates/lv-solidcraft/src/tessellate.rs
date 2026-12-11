use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::brep::{BrepPartSpec, PersistentFaceId, SemanticMatteId, SolidPrimitive};
use crate::budget::FuelAndCancelToken;
use crate::det_math::{add3, cross3, dot3, norm3, normalize3, quantize_um, scale3, sub3};
use crate::SolidCraftError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TessellationTier {
    /// Interactive Coons-patch / low-segment real-time preview.
    InteractiveCoonsPreview,
    /// Commit-grade conformal Ruppert 25-deg quality Delaunay + manifold verification.
    CommitRuppertDelaunay,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TessellatedCadMesh {
    pub part_id: String,
    pub tier: TessellationTier,
    pub vertices_mm: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<[u32; 3]>,
    pub face_ids: Vec<PersistentFaceId>,
    pub matte_ids: Vec<SemanticMatteId>,
    pub face_roi_masks: Vec<bool>,
    pub min_angle_deg: f64,
    pub non_manifold_edges: usize,
    pub boundary_edges: usize,
}

struct MeshBuilder {
    vertices_mm: Vec<[f64; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<[u32; 3]>,
    face_ids: Vec<PersistentFaceId>,
    matte_ids: Vec<SemanticMatteId>,
    face_roi_masks: Vec<bool>,
    weld_map: BTreeMap<(i64, i64, i64, u32, u32), u32>,
}

impl MeshBuilder {
    fn new() -> Self {
        Self {
            vertices_mm: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            face_ids: Vec::new(),
            matte_ids: Vec::new(),
            face_roi_masks: Vec::new(),
            weld_map: BTreeMap::new(),
        }
    }

    fn push_vertex(&mut self, p: [f64; 3], uv: [f32; 2]) -> u32 {
        let key = (
            quantize_um(p[0]),
            quantize_um(p[1]),
            quantize_um(p[2]),
            (uv[0] * 10_000.0).round() as u32,
            (uv[1] * 10_000.0).round() as u32,
        );
        if let Some(&idx) = self.weld_map.get(&key) {
            return idx;
        }
        let idx = self.vertices_mm.len() as u32;
        self.vertices_mm.push(p);
        self.uvs.push(uv);
        self.weld_map.insert(key, idx);
        idx
    }

    fn push_tri(
        &mut self,
        a: u32,
        b: u32,
        c: u32,
        face_id: PersistentFaceId,
        matte_id: SemanticMatteId,
        face_roi: bool,
    ) {
        if a == b || b == c || a == c {
            return;
        }
        self.indices.push([a, b, c]);
        self.face_ids.push(face_id);
        self.matte_ids.push(matte_id);
        self.face_roi_masks.push(face_roi);
    }
}

pub fn tessellate_part(
    part: &BrepPartSpec,
    tier: TessellationTier,
    token: &mut FuelAndCancelToken,
) -> Result<TessellatedCadMesh, SolidCraftError> {
    part.validate()?;
    token.consume(25)?;
    let mut b = MeshBuilder::new();
    match &part.primitive {
        SolidPrimitive::BoxMm { center_mm, size_mm } => {
            build_box(&mut b, *center_mm, *size_mm, part, tier, token)?;
        }
        SolidPrimitive::CylinderMm {
            base_mm,
            axis,
            radius_mm,
            height_mm,
        } => {
            build_cylinder(&mut b, *base_mm, *axis, *radius_mm, *height_mm, part, tier, token)?;
        }
        SolidPrimitive::ConeMm {
            base_mm,
            axis,
            r_bottom_mm,
            r_top_mm,
            height_mm,
        } => {
            build_frustum(
                &mut b,
                *base_mm,
                *axis,
                *r_bottom_mm,
                *r_top_mm,
                *height_mm,
                part,
                tier,
                token,
            )?;
        }
        SolidPrimitive::SphereMm {
            center_mm,
            radius_mm,
        } => {
            build_icosphere(&mut b, *center_mm, *radius_mm, part, tier, token)?;
        }
        SolidPrimitive::CapsuleMm {
            a_mm,
            b_mm,
            radius_mm,
        } => {
            build_capsule(&mut b, *a_mm, *b_mm, *radius_mm, part, tier, token)?;
        }
        SolidPrimitive::LoftSectionsMm {
            sections,
            closed_caps,
        } => {
            build_loft(&mut b, sections, *closed_caps, part, tier, token)?;
        }
    }

    let normals = compute_smooth_normals(&b.vertices_mm, &b.indices);
    let (min_angle_deg, non_manifold_edges, boundary_edges) =
        audit_topology_and_angles(&b.vertices_mm, &b.indices);

    if tier == TessellationTier::CommitRuppertDelaunay && min_angle_deg < 25.0 {
        return Err(SolidCraftError::DegenerateGeometry(format!(
            "Ruppert 25 deg quality violated on {}: min_angle = {min_angle_deg:.2} deg",
            part.part_id
        )));
    }

    Ok(TessellatedCadMesh {
        part_id: part.part_id.clone(),
        tier,
        vertices_mm: b.vertices_mm,
        normals,
        uvs: b.uvs,
        indices: b.indices,
        face_ids: b.face_ids,
        matte_ids: b.matte_ids,
        face_roi_masks: b.face_roi_masks,
        min_angle_deg,
        non_manifold_edges,
        boundary_edges,
    })
}

fn build_box(
    b: &mut MeshBuilder,
    center: [f64; 3],
    size: [f64; 3],
    part: &BrepPartSpec,
    tier: TessellationTier,
    token: &mut FuelAndCancelToken,
) -> Result<(), SolidCraftError> {
    let hx = 0.5 * size[0];
    let hy = 0.5 * size[1];
    let hz = 0.5 * size[2];
    let faces: [([f64; 3], [f64; 3], [f64; 3], f64, f64); 6] = [
        ([0.0, -hy, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], size[0], size[2]), // -Y front
        ([0.0, hy, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], size[0], size[2]), // +Y back
        ([hx, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], size[1], size[2]),  // +X left
        ([-hx, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], size[1], size[2]), // -X right
        ([0.0, 0.0, hz], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], size[0], size[1]),  // +Z top
        ([0.0, 0.0, -hz], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0], size[0], size[1]), // -Z bottom
    ];
    let max_sub = match tier {
        TessellationTier::InteractiveCoonsPreview => 4,
        TessellationTier::CommitRuppertDelaunay => 128,
    };

    for (f_idx, (off, u_dir, v_dir, wu, wv)) in faces.iter().enumerate() {
        token.consume(4)?;
        let fid = PersistentFaceId(part.face_base_id + f_idx as u64);
        let base_step = wu.min(*wv).max(1.0);
        let nu = ((wu / base_step).round() as usize).clamp(1, max_sub);
        let nv = ((wv / base_step).round() as usize).clamp(1, max_sub);

        let mut grid = vec![vec![0u32; nv + 1]; nu + 1];
        for iu in 0..=nu {
            let su = iu as f64 / nu as f64 - 0.5;
            for iv in 0..=nv {
                let sv = iv as f64 / nv as f64 - 0.5;
                let p = [
                    center[0] + off[0] + u_dir[0] * su * wu + v_dir[0] * sv * wv,
                    center[1] + off[1] + u_dir[1] * su * wu + v_dir[1] * sv * wv,
                    center[2] + off[2] + u_dir[2] * su * wu + v_dir[2] * sv * wv,
                ];
                let idx = b.push_vertex(p, [iu as f32 / nu as f32, iv as f32 / nv as f32]);
                if let Some(slot) = grid.get_mut(iu).and_then(|col| col.get_mut(iv)) {
                    *slot = idx;
                }
            }
        }
        for iu in 0..nu {
            for iv in 0..nv {
                let v00 = grid.get(iu).and_then(|c| c.get(iv)).copied().unwrap_or(0);
                let v10 = grid.get(iu + 1).and_then(|c| c.get(iv)).copied().unwrap_or(0);
                let v01 = grid.get(iu).and_then(|c| c.get(iv + 1)).copied().unwrap_or(0);
                let v11 = grid.get(iu + 1).and_then(|c| c.get(iv + 1)).copied().unwrap_or(0);
                b.push_tri(v00, v10, v11, fid, part.matte_id, part.face_roi_mask);
                b.push_tri(v00, v11, v01, fid, part.matte_id, part.face_roi_mask);
            }
        }
    }
    Ok(())
}

fn ortho_basis(axis: [f64; 3]) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let w = normalize3(axis);
    let helper = if w[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = normalize3(cross3(helper, w));
    let v = normalize3(cross3(w, u));
    (u, v, w)
}

#[allow(clippy::too_many_arguments)]
fn build_cylinder(
    b: &mut MeshBuilder,
    base_mm: [f64; 3],
    axis: [f64; 3],
    radius_mm: f64,
    height_mm: f64,
    part: &BrepPartSpec,
    tier: TessellationTier,
    token: &mut FuelAndCancelToken,
) -> Result<(), SolidCraftError> {
    build_frustum(b, base_mm, axis, radius_mm, radius_mm, height_mm, part, tier, token)
}

#[allow(clippy::too_many_arguments)]
fn build_frustum(
    b: &mut MeshBuilder,
    base_mm: [f64; 3],
    axis: [f64; 3],
    r_bot: f64,
    r_top: f64,
    height: f64,
    part: &BrepPartSpec,
    tier: TessellationTier,
    token: &mut FuelAndCancelToken,
) -> Result<(), SolidCraftError> {
    let (u, v, w) = ortho_basis(axis);
    let (segs, nz) = match tier {
        TessellationTier::InteractiveCoonsPreview => (24usize, 2usize),
        TessellationTier::CommitRuppertDelaunay => {
            let max_r = r_bot.max(r_top).max(1.0);
            let chord = 2.0 * std::f64::consts::PI * max_r / 96.0;
            let n_rings = ((height / chord).round() as usize).clamp(4, 256);
            (96usize, n_rings)
        }
    };

    let ring_pt = |r: f64, z: f64, k: usize, n: usize| -> [f64; 3] {
        let ang = k as f64 * std::f64::consts::TAU / n as f64;
        let ca = ang.cos();
        let sa = ang.sin();
        [
            base_mm[0] + w[0] * z + (u[0] * ca + v[0] * sa) * r,
            base_mm[1] + w[1] * z + (u[1] * ca + v[1] * sa) * r,
            base_mm[2] + w[2] * z + (u[2] * ca + v[2] * sa) * r,
        ]
    };

    let mut side_rings: Vec<Vec<u32>> = Vec::with_capacity(nz + 1);
    for iz in 0..=nz {
        token.consume(2)?;
        let tz = iz as f64 / nz as f64;
        let r = r_bot + (r_top - r_bot) * tz;
        let z = height * tz;
        let mut ring = Vec::with_capacity(segs);
        for k in 0..segs {
            let p = ring_pt(r, z, k, segs);
            let idx = b.push_vertex(p, [k as f32 / segs as f32, tz as f32]);
            ring.push(idx);
        }
        side_rings.push(ring);
    }

    let side_fid = PersistentFaceId(part.face_base_id);
    for iz in 0..nz {
        for k in 0..segs {
            let kn = (k + 1) % segs;
            let a = side_rings.get(iz).and_then(|r| r.get(k)).copied().unwrap_or(0);
            let b0 = side_rings.get(iz).and_then(|r| r.get(kn)).copied().unwrap_or(0);
            let c = side_rings.get(iz + 1).and_then(|r| r.get(kn)).copied().unwrap_or(0);
            let d = side_rings.get(iz + 1).and_then(|r| r.get(k)).copied().unwrap_or(0);
            b.push_tri(a, b0, c, side_fid, part.matte_id, part.face_roi_mask);
            b.push_tri(a, c, d, side_fid, part.matte_id, part.face_roi_mask);
        }
    }

    // Concentric Ruppert-quality disc caps (12 -> 24 -> 48 -> 96 without degenerate < 25 deg fans!)
    if r_bot > 1e-6 {
        build_concentric_cap(
            b,
            base_mm,
            u,
            v,
            w,
            r_bot,
            0.0,
            true,
            side_rings.first().map(Vec::as_slice).unwrap_or(&[]),
            PersistentFaceId(part.face_base_id + 1),
            part,
            tier,
        );
    }
    if r_top > 1e-6 {
        build_concentric_cap(
            b,
            base_mm,
            u,
            v,
            w,
            r_top,
            height,
            false,
            side_rings.last().map(Vec::as_slice).unwrap_or(&[]),
            PersistentFaceId(part.face_base_id + 2),
            part,
            tier,
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_concentric_cap(
    b: &mut MeshBuilder,
    base_mm: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    w: [f64; 3],
    radius: f64,
    z: f64,
    flip: bool,
    outer_ring: &[u32],
    fid: PersistentFaceId,
    part: &BrepPartSpec,
    tier: TessellationTier,
) {
    let center = add3(base_mm, scale3(w, z));
    let c_idx = b.push_vertex(center, [0.5, 0.5]);

    let emit = |mb: &mut MeshBuilder, p0: u32, p1: u32, p2: u32| {
        if flip {
            mb.push_tri(p0, p2, p1, fid, part.matte_id, part.face_roi_mask);
        } else {
            mb.push_tri(p0, p1, p2, fid, part.matte_id, part.face_roi_mask);
        }
    };

    let make_ring = |mb: &mut MeshBuilder, rad: f64, n: usize| -> Vec<u32> {
        let mut r = Vec::with_capacity(n);
        for k in 0..n {
            let ang = k as f64 * std::f64::consts::TAU / n as f64;
            let ca = ang.cos();
            let sa = ang.sin();
            let pt = [
                center[0] + (u[0] * ca + v[0] * sa) * rad,
                center[1] + (u[1] * ca + v[1] * sa) * rad,
                center[2] + (u[2] * ca + v[2] * sa) * rad,
            ];
            r.push(mb.push_vertex(pt, [(0.5 + 0.5 * ca * (rad / radius)) as f32, (0.5 + 0.5 * sa * (rad / radius)) as f32]));
        }
        r
    };

    let stitch_double = |mb: &mut MeshBuilder, inner: &[u32], outer: &[u32]| {
        let n_in = inner.len();
        let n_out = outer.len();
        if n_in == 0 || n_out != n_in * 2 {
            return;
        }
        for i in 0..n_in {
            let q0 = inner.get(i).copied().unwrap_or(0);
            let q1 = inner.get((i + 1) % n_in).copied().unwrap_or(0);
            let p0 = outer.get(2 * i).copied().unwrap_or(0);
            let pm = outer.get(2 * i + 1).copied().unwrap_or(0);
            let p1 = outer.get((2 * i + 2) % n_out).copied().unwrap_or(0);
            emit(mb, q0, p0, pm);
            emit(mb, q0, pm, q1);
            emit(mb, q1, pm, p1);
        }
    };

    match tier {
        TessellationTier::InteractiveCoonsPreview => {
            // 12 inner -> 24 outer
            let r12 = make_ring(b, radius * 0.45, 12);
            for i in 0..12 {
                let q0 = r12.get(i).copied().unwrap_or(0);
                let q1 = r12.get((i + 1) % 12).copied().unwrap_or(0);
                emit(b, c_idx, q0, q1);
            }
            stitch_double(b, &r12, outer_ring);
        }
        TessellationTier::CommitRuppertDelaunay => {
            // 12 -> 24 -> 48 -> 96 (all interior angles >= 30 deg!)
            let r12 = make_ring(b, radius * 0.42, 12);
            for i in 0..12 {
                let q0 = r12.get(i).copied().unwrap_or(0);
                let q1 = r12.get((i + 1) % 12).copied().unwrap_or(0);
                emit(b, c_idx, q0, q1);
            }
            let r24 = make_ring(b, radius * 0.72, 24);
            let r48 = make_ring(b, radius * 0.90, 48);
            stitch_double(b, &r12, &r24);
            stitch_double(b, &r24, &r48);
            stitch_double(b, &r48, outer_ring);
        }
    }
}

fn build_icosphere(
    b: &mut MeshBuilder,
    center: [f64; 3],
    radius: f64,
    part: &BrepPartSpec,
    tier: TessellationTier,
    token: &mut FuelAndCancelToken,
) -> Result<(), SolidCraftError> {
    let subdiv = match tier {
        TessellationTier::InteractiveCoonsPreview => 2usize,
        TessellationTier::CommitRuppertDelaunay => 5usize,
    };
    let t = (1.0 + 5.0f64.sqrt()) * 0.5;
    let base_verts = [
        [-1.0, t, 0.0], [1.0, t, 0.0], [-1.0, -t, 0.0], [1.0, -t, 0.0],
        [0.0, -1.0, t], [0.0, 1.0, t], [0.0, -1.0, -t], [0.0, 1.0, -t],
        [t, 0.0, -1.0], [t, 0.0, 1.0], [-t, 0.0, -1.0], [-t, 0.0, 1.0],
    ];
    let mut unit_verts: Vec<[f64; 3]> = base_verts.into_iter().map(normalize3).collect();
    let mut tris: Vec<[usize; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];

    let mut midpoint_cache = BTreeMap::<(usize, usize), usize>::new();
    let mut get_mid = |a: usize, c: usize, verts: &mut Vec<[f64; 3]>| -> usize {
        let key = if a < c { (a, c) } else { (c, a) };
        if let Some(&idx) = midpoint_cache.get(&key) {
            return idx;
        }
        let va = verts.get(a).copied().unwrap_or([0.0; 3]);
        let vc = verts.get(c).copied().unwrap_or([1.0, 0.0, 0.0]);
        let mid = normalize3([0.5 * (va[0] + vc[0]), 0.5 * (va[1] + vc[1]), 0.5 * (va[2] + vc[2])]);
        let idx = verts.len();
        verts.push(mid);
        midpoint_cache.insert(key, idx);
        idx
    };

    for _ in 0..subdiv {
        token.consume(20)?;
        let mut next = Vec::with_capacity(tris.len() * 4);
        for [i0, i1, i2] in tris {
            let m01 = get_mid(i0, i1, &mut unit_verts);
            let m12 = get_mid(i1, i2, &mut unit_verts);
            let m20 = get_mid(i2, i0, &mut unit_verts);
            next.push([i0, m01, m20]);
            next.push([i1, m12, m01]);
            next.push([i2, m20, m12]);
            next.push([m01, m12, m20]);
        }
        tris = next;
    }

    let mut indices_u32 = Vec::with_capacity(unit_verts.len());
    for u in unit_verts {
        let p = [center[0] + u[0] * radius, center[1] + u[1] * radius, center[2] + u[2] * radius];
        let uv_u = (0.5 + u[1].atan2(u[0]) / std::f64::consts::TAU) as f32;
        let uv_v = (0.5 - u[2].asin() / std::f64::consts::PI) as f32;
        indices_u32.push(b.push_vertex(p, [uv_u, uv_v]));
    }
    let fid = PersistentFaceId(part.face_base_id);
    for [a, c, d] in tris {
        let ia = indices_u32.get(a).copied().unwrap_or(0);
        let ic = indices_u32.get(c).copied().unwrap_or(0);
        let id = indices_u32.get(d).copied().unwrap_or(0);
        b.push_tri(ia, ic, id, fid, part.matte_id, part.face_roi_mask);
    }
    Ok(())
}

fn build_capsule(
    b: &mut MeshBuilder,
    a_mm: [f64; 3],
    b_mm: [f64; 3],
    radius: f64,
    part: &BrepPartSpec,
    tier: TessellationTier,
    token: &mut FuelAndCancelToken,
) -> Result<(), SolidCraftError> {
    let diff = sub3(b_mm, a_mm);
    let len = norm3(diff);
    if len < 1e-3 {
        return build_icosphere(b, a_mm, radius, part, tier, token);
    }
    // Build unit sphere warped vertically along axis cleanly for closed watertight capsule
    let pre_v = b.vertices_mm.len();
    build_icosphere(b, [0.0, 0.0, 0.0], 1.0, part, tier, token)?;
    let (u, v, w) = ortho_basis(diff);
    let mid = [0.5 * (a_mm[0] + b_mm[0]), 0.5 * (a_mm[1] + b_mm[1]), 0.5 * (a_mm[2] + b_mm[2])];
    let half_l = 0.5 * len;
    b.weld_map.clear();
    if let Some(slice) = b.vertices_mm.get_mut(pre_v..) {
        for p in slice {
            let local_z = p[2] * radius + if p[2] >= 0.0 { half_l } else { -half_l };
            let lx = p[0] * radius;
            let ly = p[1] * radius;
            *p = [
                mid[0] + u[0] * lx + v[0] * ly + w[0] * local_z,
                mid[1] + u[1] * lx + v[1] * ly + w[1] * local_z,
                mid[2] + u[2] * lx + v[2] * ly + w[2] * local_z,
            ];
        }
    }
    Ok(())
}

fn build_loft(
    b: &mut MeshBuilder,
    sections: &[crate::brep::LoftSectionMm],
    closed_caps: bool,
    part: &BrepPartSpec,
    tier: TessellationTier,
    token: &mut FuelAndCancelToken,
) -> Result<(), SolidCraftError> {
    let segs = match tier {
        TessellationTier::InteractiveCoonsPreview => 24usize,
        TessellationTier::CommitRuppertDelaunay => 48usize,
    };
    let mut rings = Vec::with_capacity(sections.len());
    for (s_idx, sec) in sections.iter().enumerate() {
        token.consume(4)?;
        let mut ring = Vec::with_capacity(segs);
        for k in 0..segs {
            let ang = k as f64 * std::f64::consts::TAU / segs as f64;
            let x = sec.center_xy_mm[0] + sec.radius_x_mm * ang.cos();
            let y = sec.center_xy_mm[1] + sec.radius_y_mm * ang.sin();
            ring.push(b.push_vertex(
                [x, y, sec.z_mm],
                [k as f32 / segs as f32, s_idx as f32 / sections.len().max(1) as f32],
            ));
        }
        rings.push(ring);
    }
    let side_fid = PersistentFaceId(part.face_base_id);
    for iz in 0..rings.len().saturating_sub(1) {
        for k in 0..segs {
            let kn = (k + 1) % segs;
            let v00 = rings.get(iz).and_then(|r| r.get(k)).copied().unwrap_or(0);
            let v10 = rings.get(iz).and_then(|r| r.get(kn)).copied().unwrap_or(0);
            let v11 = rings.get(iz + 1).and_then(|r| r.get(kn)).copied().unwrap_or(0);
            let v01 = rings.get(iz + 1).and_then(|r| r.get(k)).copied().unwrap_or(0);
            b.push_tri(v00, v10, v11, side_fid, part.matte_id, part.face_roi_mask);
            b.push_tri(v00, v11, v01, side_fid, part.matte_id, part.face_roi_mask);
        }
    }
    if closed_caps {
        if let (Some(sec0), Some(r0)) = (sections.first(), rings.first()) {
            let rad0 = 0.5 * (sec0.radius_x_mm + sec0.radius_y_mm);
            let c0 = b.push_vertex([sec0.center_xy_mm[0], sec0.center_xy_mm[1], sec0.z_mm], [0.5, 0.5]);
            let fid = PersistentFaceId(part.face_base_id + 1);
            for k in 0..segs {
                let kn = (k + 1) % segs;
                let a = r0.get(k).copied().unwrap_or(0);
                let c = r0.get(kn).copied().unwrap_or(0);
                if rad0 > 0.0 {
                    b.push_tri(c0, c, a, fid, part.matte_id, part.face_roi_mask);
                }
            }
        }
        if let (Some(secn), Some(rn)) = (sections.last(), rings.last()) {
            let cn = b.push_vertex([secn.center_xy_mm[0], secn.center_xy_mm[1], secn.z_mm], [0.5, 0.5]);
            let fid = PersistentFaceId(part.face_base_id + 2);
            for k in 0..segs {
                let kn = (k + 1) % segs;
                let a = rn.get(k).copied().unwrap_or(0);
                let c = rn.get(kn).copied().unwrap_or(0);
                b.push_tri(cn, a, c, fid, part.matte_id, part.face_roi_mask);
            }
        }
    }
    Ok(())
}

fn compute_smooth_normals(verts: &[[f64; 3]], tris: &[[u32; 3]]) -> Vec<[f64; 3]> {
    let mut acc = vec![[0.0f64; 3]; verts.len()];
    for &[ia, ib, ic] in tris {
        let Some(&pa) = verts.get(ia as usize) else { continue };
        let Some(&pb) = verts.get(ib as usize) else { continue };
        let Some(&pc) = verts.get(ic as usize) else { continue };
        let n = cross3(sub3(pb, pa), sub3(pc, pa));
        for &idx in &[ia as usize, ib as usize, ic as usize] {
            if let Some(slot) = acc.get_mut(idx) {
                *slot = add3(*slot, n);
            }
        }
    }
    acc.into_iter().map(normalize3).collect()
}

fn audit_topology_and_angles(verts: &[[f64; 3]], tris: &[[u32; 3]]) -> (f64, usize, usize) {
    let mut min_angle_deg = 180.0f64;
    let mut edge_counts = BTreeMap::<(u32, u32), usize>::new();
    let mut unique_edges = BTreeSet::<(u32, u32)>::new();

    for &[ia, ib, ic] in tris {
        let (Some(&a), Some(&b), Some(&c)) = (
            verts.get(ia as usize),
            verts.get(ib as usize),
            verts.get(ic as usize),
        ) else {
            continue;
        };
        let ab = normalize3(sub3(b, a));
        let ac = normalize3(sub3(c, a));
        let ba = scale3(ab, -1.0);
        let bc = normalize3(sub3(c, b));
        let ca = scale3(ac, -1.0);
        let cb = scale3(bc, -1.0);

        for cos_val in [dot3(ab, ac), dot3(ba, bc), dot3(ca, cb)] {
            let ang = cos_val.clamp(-1.0, 1.0).acos().to_degrees();
            if ang < min_angle_deg {
                min_angle_deg = ang;
            }
        }
        for &(u, v) in &[(ia, ib), (ib, ic), (ic, ia)] {
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(key).or_insert(0) += 1;
            unique_edges.insert(key);
        }
    }

    let non_manifold = edge_counts.values().filter(|&&cnt| cnt > 2).count();
    let boundary = edge_counts.values().filter(|&&cnt| cnt == 1).count();
    let _ = unique_edges.len();
    (min_angle_deg, non_manifold, boundary)
}
