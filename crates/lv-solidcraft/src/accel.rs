use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use half::f16;
use serde::{Deserialize, Serialize};

use crate::SolidCraftError;

/// Exact 32-byte cache-aligned flat SAH-BVH node.
/// `prim_count_and_axis & 0xFFFF == 0` -> internal node (`first_child_or_prim` = left child index; right = left + 1).
/// `prim_count_and_axis & 0xFFFF > 0` -> leaf node (`first_child_or_prim` = index into `prim_indices`).
#[repr(C, align(32))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatSahBvhNode32B {
    pub bounds_min: [f32; 3],
    pub first_child_or_prim: u32,
    pub bounds_max: [f32; 3],
    pub prim_count_and_axis: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TriPrim {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub c: [f32; 3],
    pub surface_id: u32,
}

/// Cache-friendly 32-byte aligned flat 8-bin SAH-BVH accelerator with cooperative
/// 64-ray `AtomicBool` preemption for `<= 16.6 ms` XR frame abort budgets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatSahBvh32B {
    pub nodes: Vec<FlatSahBvhNode32B>,
    pub prims: Vec<TriPrim>,
    pub prim_indices: Vec<u32>,
}

impl FlatSahBvh32B {
    pub fn build(prims: Vec<TriPrim>) -> Self {
        let mut prim_indices: Vec<u32> = (0..prims.len() as u32).collect();
        let mut nodes = Vec::with_capacity(prims.len() * 2 + 1);
        if !prims.is_empty() {
            let root = Self::build_recursive(&prims, &mut prim_indices, 0, prims.len(), &mut nodes);
            let _ = root;
        }
        Self {
            nodes,
            prims,
            prim_indices,
        }
    }

    fn build_recursive(
        prims: &[TriPrim],
        prim_indices: &mut [u32],
        start: usize,
        end: usize,
        nodes: &mut Vec<FlatSahBvhNode32B>,
    ) -> u32 {
        let node_idx = nodes.len() as u32;
        let (bmin, bmax) = range_bounds(prims, prim_indices, start, end);
        nodes.push(FlatSahBvhNode32B {
            bounds_min: bmin,
            first_child_or_prim: start as u32,
            bounds_max: bmax,
            prim_count_and_axis: ((end - start) as u32) & 0xFFFF,
        });

        let count = end - start;
        if count <= 2 {
            return node_idx;
        }

        let extent = [
            bmax[0] - bmin[0],
            bmax[1] - bmin[1],
            bmax[2] - bmin[2],
        ];
        let axis = if extent[0] >= extent[1] && extent[0] >= extent[2] {
            0usize
        } else if extent[1] >= extent[2] {
            1usize
        } else {
            2usize
        };
        if *extent.get(axis).unwrap_or(&0.0) <= 1e-6 {
            return node_idx;
        }

        // 8-bin SAH split evaluation along dominant axis
        let mut cmin = f32::INFINITY;
        let mut cmax = f32::NEG_INFINITY;
        for &pidx in prim_indices.get(start..end).unwrap_or(&[]) {
            if let Some(p) = prims.get(pidx as usize) {
                let c = tri_centroid(p, axis);
                cmin = cmin.min(c);
                cmax = cmax.max(c);
            }
        }
        let span = cmax - cmin;
        let mut mid = (start + end) / 2;
        if span > 1e-6 {
            const BINS: usize = 8;
            let mut bin_counts = [0usize; BINS];
            let mut bin_mins = [[f32::INFINITY; 3]; BINS];
            let mut bin_maxs = [[f32::NEG_INFINITY; 3]; BINS];
            let scale = BINS as f32 / span;
            for &pidx in prim_indices.get(start..end).unwrap_or(&[]) {
                if let Some(p) = prims.get(pidx as usize) {
                    let b = (((tri_centroid(p, axis) - cmin) * scale) as usize).min(BINS - 1);
                    if let Some(cnt) = bin_counts.get_mut(b) {
                        *cnt += 1;
                    }
                    let (tmn, tmx) = tri_bounds(p);
                    if let (Some(bm), Some(bx)) = (bin_mins.get_mut(b), bin_maxs.get_mut(b)) {
                        for k in 0..3 {
                            if let (Some(m_slot), Some(x_slot), Some(&tv_n), Some(&tv_x)) =
                                (bm.get_mut(k), bx.get_mut(k), tmn.get(k), tmx.get(k))
                            {
                                *m_slot = (*m_slot).min(tv_n);
                                *x_slot = (*x_slot).max(tv_x);
                            }
                        }
                    }
                }
            }
            let mut best_cost = f32::INFINITY;
            let mut best_split_pos = 0.5 * (cmin + cmax);
            for split in 1..BINS {
                let mut l_cnt = 0usize;
                let mut r_cnt = 0usize;
                let mut l_mn = [f32::INFINITY; 3];
                let mut l_mx = [f32::NEG_INFINITY; 3];
                let mut r_mn = [f32::INFINITY; 3];
                let mut r_mx = [f32::NEG_INFINITY; 3];
                for b in 0..BINS {
                    let c = bin_counts.get(b).copied().unwrap_or(0);
                    if c == 0 {
                        continue;
                    }
                    let mn = bin_mins.get(b).copied().unwrap_or([0.0; 3]);
                    let mx = bin_maxs.get(b).copied().unwrap_or([0.0; 3]);
                    if b < split {
                        l_cnt += c;
                        grow_aabb(&mut l_mn, &mut l_mx, mn, mx);
                    } else {
                        r_cnt += c;
                        grow_aabb(&mut r_mn, &mut r_mx, mn, mx);
                    }
                }
                if l_cnt > 0 && r_cnt > 0 {
                    let cost = (l_cnt as f32) * surface_area(l_mn, l_mx)
                        + (r_cnt as f32) * surface_area(r_mn, r_mx);
                    if cost < best_cost {
                        best_cost = cost;
                        best_split_pos = cmin + (split as f32 / BINS as f32) * span;
                    }
                }
            }
            // Partition in-place
            let mut i = start;
            let mut j = end;
            while i < j {
                let c = prim_indices
                    .get(i)
                    .and_then(|&idx| prims.get(idx as usize))
                    .map_or(best_split_pos, |p| tri_centroid(p, axis));
                if c < best_split_pos {
                    i += 1;
                } else {
                    j -= 1;
                    prim_indices.swap(i, j);
                }
            }
            if i > start && i < end {
                mid = i;
            } else {
                // Sort slice around median if degenerate SAH partition
                if let Some(slice) = prim_indices.get_mut(start..end) {
                    slice.sort_by(|&a, &b| {
                        let ca = prims.get(a as usize).map_or(0.0, |p| tri_centroid(p, axis));
                        let cb = prims.get(b as usize).map_or(0.0, |p| tri_centroid(p, axis));
                        ca.total_cmp(&cb)
                    });
                }
                mid = (start + end) / 2;
            }
        }

        // Pre-order left child sits immediately at `node_idx + 1`? With recursive push:
        // Left is pushed immediately at `left_idx = nodes.len()`; record `left_idx` + `right_idx`?
        // Using `first_child_or_prim = left_idx`: if right follows at `right_idx`, how do we encode right?
        // In standard linear BVH without sibling pointer, preallocate BOTH children slots `[left, right]` consecutively,
        // or encode `left_idx` such that left=left_idx and right=left_idx+1!
        let left_slot = nodes.len() as u32;
        // Reserve left and right slots consecutively so `right = left + 1`!
        let (lmin, lmax) = range_bounds(prims, prim_indices, start, mid);
        let (rmin, rmax) = range_bounds(prims, prim_indices, mid, end);
        nodes.push(FlatSahBvhNode32B {
            bounds_min: lmin,
            first_child_or_prim: start as u32,
            bounds_max: lmax,
            prim_count_and_axis: ((mid - start) as u32) & 0xFFFF,
        });
        nodes.push(FlatSahBvhNode32B {
            bounds_min: rmin,
            first_child_or_prim: mid as u32,
            bounds_max: rmax,
            prim_count_and_axis: ((end - mid) as u32) & 0xFFFF,
        });
        if let Some(cur) = nodes.get_mut(node_idx as usize) {
            cur.first_child_or_prim = left_slot;
            cur.prim_count_and_axis = (axis as u32) << 16; // count = 0 -> internal node
        }
        Self::split_into_slot(prims, prim_indices, start, mid, left_slot, nodes);
        Self::split_into_slot(prims, prim_indices, mid, end, left_slot + 1, nodes);
        node_idx
    }

    fn split_into_slot(
        prims: &[TriPrim],
        prim_indices: &mut [u32],
        start: usize,
        end: usize,
        slot: u32,
        nodes: &mut Vec<FlatSahBvhNode32B>,
    ) {
        let count = end - start;
        if count <= 2 {
            return;
        }
        let (bmin, bmax) = range_bounds(prims, prim_indices, start, end);
        let extent = [bmax[0] - bmin[0], bmax[1] - bmin[1], bmax[2] - bmin[2]];
        let axis = if extent[0] >= extent[1] && extent[0] >= extent[2] {
            0usize
        } else if extent[1] >= extent[2] {
            1usize
        } else {
            2usize
        };
        if *extent.get(axis).unwrap_or(&0.0) <= 1e-6 {
            return;
        }
        if let Some(slice) = prim_indices.get_mut(start..end) {
            slice.sort_by(|&a, &b| {
                let ca = prims.get(a as usize).map_or(0.0, |p| tri_centroid(p, axis));
                let cb = prims.get(b as usize).map_or(0.0, |p| tri_centroid(p, axis));
                ca.total_cmp(&cb)
            });
        }
        let mid = (start + end) / 2;
        let left_slot = nodes.len() as u32;
        let (lmin, lmax) = range_bounds(prims, prim_indices, start, mid);
        let (rmin, rmax) = range_bounds(prims, prim_indices, mid, end);
        nodes.push(FlatSahBvhNode32B {
            bounds_min: lmin,
            first_child_or_prim: start as u32,
            bounds_max: lmax,
            prim_count_and_axis: ((mid - start) as u32) & 0xFFFF,
        });
        nodes.push(FlatSahBvhNode32B {
            bounds_min: rmin,
            first_child_or_prim: mid as u32,
            bounds_max: rmax,
            prim_count_and_axis: ((end - mid) as u32) & 0xFFFF,
        });
        if let Some(cur) = nodes.get_mut(slot as usize) {
            cur.first_child_or_prim = left_slot;
            cur.prim_count_and_axis = (axis as u32) << 16;
        }
        Self::split_into_slot(prims, prim_indices, start, mid, left_slot, nodes);
        Self::split_into_slot(prims, prim_indices, mid, end, left_slot + 1, nodes);
    }

    /// Iterative raycast returning `(t, normal, surface_id)`.
    pub fn raycast(&self, ro: [f32; 3], rd: [f32; 3], max_t: f32) -> Option<(f32, [f32; 3], u32)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_rd = [
            if rd[0].abs() < 1e-8 { 1e8 } else { 1.0 / rd[0] },
            if rd[1].abs() < 1e-8 { 1e8 } else { 1.0 / rd[1] },
            if rd[2].abs() < 1e-8 { 1e8 } else { 1.0 / rd[2] },
        ];
        let mut best_t = max_t;
        let mut best_hit: Option<(f32, [f32; 3], u32)> = None;
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let nidx = stack.get(sp).copied().unwrap_or(0) as usize;
            let Some(node) = self.nodes.get(nidx) else {
                continue;
            };
            if !ray_aabb_hit(ro, inv_rd, node.bounds_min, node.bounds_max, best_t) {
                continue;
            }
            let count = (node.prim_count_and_axis & 0xFFFF) as usize;
            if count > 0 {
                let start = node.first_child_or_prim as usize;
                for i in start..(start + count) {
                    if let Some(&pidx) = self.prim_indices.get(i) {
                        if let Some(tri) = self.prims.get(pidx as usize) {
                            if let Some((t, n)) = moller_trumbore(ro, rd, tri, best_t) {
                                best_t = t;
                                best_hit = Some((t, n, tri.surface_id));
                            }
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                let left = node.first_child_or_prim;
                if let Some(s0) = stack.get_mut(sp) {
                    *s0 = left + 1;
                }
                if let Some(s1) = stack.get_mut(sp + 1) {
                    *s1 = left;
                }
                sp += 2;
            }
        }
        best_hit
    }

    /// Batch shadow/occlusion trace checking `AtomicBool` preemption every 64 rays.
    pub fn raycast_batch_preemptible(
        &self,
        rays: &[([f32; 3], [f32; 3], f32)],
        abort_flag: &AtomicBool,
    ) -> Result<Vec<Option<(f32, [f32; 3], u32)>>, SolidCraftError> {
        let mut out = Vec::with_capacity(rays.len());
        for (idx, &(ro, rd, max_t)) in rays.iter().enumerate() {
            if idx % 64 == 0 && abort_flag.load(Ordering::Acquire) {
                return Err(SolidCraftError::Cancelled);
            }
            out.push(self.raycast(ro, rd, max_t));
        }
        Ok(out)
    }
}

/// Sparse `8x8x8` `half::f16` Brick SDF field for rapid 3D proximity & tick clearance queries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SparseBrickSdf {
    pub voxel_size_m: f32,
    pub narrow_band_m: f32,
    bricks: BTreeMap<[i32; 3], Vec<u16>>, // raw f16 bits (512 per brick)
}

impl SparseBrickSdf {
    pub const BRICK_DIM: i32 = 8;
    pub const BRICK_VOXELS: usize = 512;

    pub fn from_sdf_fn<F>(
        min_m: [f32; 3],
        max_m: [f32; 3],
        voxel_size_m: f32,
        narrow_band_m: f32,
        sdf_m: F,
    ) -> Self
    where
        F: Fn([f32; 3]) -> f32,
    {
        let vs = voxel_size_m.max(1e-3);
        let brick_span = vs * Self::BRICK_DIM as f32;
        let bx0 = (min_m[0] / brick_span).floor() as i32 - 1;
        let by0 = (min_m[1] / brick_span).floor() as i32 - 1;
        let bz0 = (min_m[2] / brick_span).floor() as i32 - 1;
        let bx1 = (max_m[0] / brick_span).ceil() as i32 + 1;
        let by1 = (max_m[1] / brick_span).ceil() as i32 + 1;
        let bz1 = (max_m[2] / brick_span).ceil() as i32 + 1;

        let mut bricks = BTreeMap::new();
        for bx in bx0..=bx1 {
            for by in by0..=by1 {
                for bz in bz0..=bz1 {
                    let center = [
                        (bx as f32 + 0.5) * brick_span,
                        (by as f32 + 0.5) * brick_span,
                        (bz as f32 + 0.5) * brick_span,
                    ];
                    let diag = 0.87 * brick_span;
                    if sdf_m(center).abs() > narrow_band_m + diag {
                        continue;
                    }
                    let mut data = Vec::with_capacity(Self::BRICK_VOXELS);
                    let mut any_in_band = false;
                    for lz in 0..Self::BRICK_DIM {
                        for ly in 0..Self::BRICK_DIM {
                            for lx in 0..Self::BRICK_DIM {
                                let p = [
                                    (bx * Self::BRICK_DIM + lx) as f32 * vs,
                                    (by * Self::BRICK_DIM + ly) as f32 * vs,
                                    (bz * Self::BRICK_DIM + lz) as f32 * vs,
                                ];
                                let d = sdf_m(p).clamp(-narrow_band_m, narrow_band_m);
                                if d.abs() < narrow_band_m * 0.999 {
                                    any_in_band = true;
                                }
                                data.push(f16::from_f32(d).to_bits());
                            }
                        }
                    }
                    if any_in_band {
                        bricks.insert([bx, by, bz], data);
                    }
                }
            }
        }
        Self {
            voxel_size_m: vs,
            narrow_band_m,
            bricks,
        }
    }

    pub fn brick_count(&self) -> usize {
        self.bricks.len()
    }

    pub fn memory_bytes(&self) -> usize {
        self.bricks.len() * Self::BRICK_VOXELS * std::mem::size_of::<u16>()
    }

    pub fn sample_m(&self, pos_m: [f32; 3]) -> f32 {
        let vs = self.voxel_size_m;
        let gx = pos_m[0] / vs;
        let gy = pos_m[1] / vs;
        let gz = pos_m[2] / vs;
        let ix = gx.floor() as i32;
        let iy = gy.floor() as i32;
        let iz = gz.floor() as i32;
        let fx = gx - ix as f32;
        let fy = gy - iy as f32;
        let fz = gz - iz as f32;

        let mut acc = 0.0f32;
        for dz in 0..=1 {
            let wz = if dz == 0 { 1.0 - fz } else { fz };
            for dy in 0..=1 {
                let wy = if dy == 0 { 1.0 - fy } else { fy };
                for dx in 0..=1 {
                    let wx = if dx == 0 { 1.0 - fx } else { fx };
                    acc += wx * wy * wz * self.sample_grid(ix + dx, iy + dy, iz + dz);
                }
            }
        }
        acc
    }

    pub fn gradient_normal(&self, pos_m: [f32; 3]) -> [f32; 3] {
        let h = self.voxel_size_m * 0.5;
        let gx = self.sample_m([pos_m[0] + h, pos_m[1], pos_m[2]])
            - self.sample_m([pos_m[0] - h, pos_m[1], pos_m[2]]);
        let gy = self.sample_m([pos_m[0], pos_m[1] + h, pos_m[2]])
            - self.sample_m([pos_m[0], pos_m[1] - h, pos_m[2]]);
        let gz = self.sample_m([pos_m[0], pos_m[1], pos_m[2] + h])
            - self.sample_m([pos_m[0], pos_m[1], pos_m[2] - h]);
        let l = (gx * gx + gy * gy + gz * gz).sqrt();
        if l <= 1e-6 {
            [0.0, 1.0, 0.0]
        } else {
            [gx / l, gy / l, gz / l]
        }
    }

    fn sample_grid(&self, gx: i32, gy: i32, gz: i32) -> f32 {
        let bx = gx.div_euclid(Self::BRICK_DIM);
        let by = gy.div_euclid(Self::BRICK_DIM);
        let bz = gz.div_euclid(Self::BRICK_DIM);
        let lx = gx.rem_euclid(Self::BRICK_DIM) as usize;
        let ly = gy.rem_euclid(Self::BRICK_DIM) as usize;
        let lz = gz.rem_euclid(Self::BRICK_DIM) as usize;
        let idx = (lz * 8 + ly) * 8 + lx;
        self.bricks
            .get(&[bx, by, bz])
            .and_then(|v| v.get(idx))
            .map_or(self.narrow_band_m, |&bits| f16::from_bits(bits).to_f32())
    }
}

fn tri_centroid(p: &TriPrim, axis: usize) -> f32 {
    let va = p.a.get(axis).copied().unwrap_or(0.0);
    let vb = p.b.get(axis).copied().unwrap_or(0.0);
    let vc = p.c.get(axis).copied().unwrap_or(0.0);
    (va + vb + vc) / 3.0
}

fn tri_bounds(p: &TriPrim) -> ([f32; 3], [f32; 3]) {
    let mn = [
        p.a[0].min(p.b[0]).min(p.c[0]),
        p.a[1].min(p.b[1]).min(p.c[1]),
        p.a[2].min(p.b[2]).min(p.c[2]),
    ];
    let mx = [
        p.a[0].max(p.b[0]).max(p.c[0]),
        p.a[1].max(p.b[1]).max(p.c[1]),
        p.a[2].max(p.b[2]).max(p.c[2]),
    ];
    (mn, mx)
}

fn grow_aabb(dst_mn: &mut [f32; 3], dst_mx: &mut [f32; 3], src_mn: [f32; 3], src_mx: [f32; 3]) {
    dst_mn[0] = dst_mn[0].min(src_mn[0]);
    dst_mn[1] = dst_mn[1].min(src_mn[1]);
    dst_mn[2] = dst_mn[2].min(src_mn[2]);
    dst_mx[0] = dst_mx[0].max(src_mx[0]);
    dst_mx[1] = dst_mx[1].max(src_mx[1]);
    dst_mx[2] = dst_mx[2].max(src_mx[2]);
}

fn range_bounds(prims: &[TriPrim], indices: &[u32], start: usize, end: usize) -> ([f32; 3], [f32; 3]) {
    let mut mn = [f32::INFINITY; 3];
    let mut mx = [f32::NEG_INFINITY; 3];
    for &pidx in indices.get(start..end).unwrap_or(&[]) {
        if let Some(p) = prims.get(pidx as usize) {
            let (tmn, tmx) = tri_bounds(p);
            grow_aabb(&mut mn, &mut mx, tmn, tmx);
        }
    }
    (mn, mx)
}

fn surface_area(mn: [f32; 3], mx: [f32; 3]) -> f32 {
    let dx = (mx[0] - mn[0]).max(0.0);
    let dy = (mx[1] - mn[1]).max(0.0);
    let dz = (mx[2] - mn[2]).max(0.0);
    2.0 * (dx * dy + dy * dz + dz * dx)
}

#[inline]
fn ray_aabb_hit(ro: [f32; 3], inv_rd: [f32; 3], bmin: [f32; 3], bmax: [f32; 3], max_t: f32) -> bool {
    let tx0 = (bmin[0] - ro[0]) * inv_rd[0];
    let tx1 = (bmax[0] - ro[0]) * inv_rd[0];
    let ty0 = (bmin[1] - ro[1]) * inv_rd[1];
    let ty1 = (bmax[1] - ro[1]) * inv_rd[1];
    let tz0 = (bmin[2] - ro[2]) * inv_rd[2];
    let tz1 = (bmax[2] - ro[2]) * inv_rd[2];

    let tmin = tx0.min(tx1).max(ty0.min(ty1)).max(tz0.min(tz1)).max(0.0);
    let tmax = tx0.max(tx1).min(ty0.max(ty1)).min(tz0.max(tz1)).min(max_t);
    tmax >= tmin
}

#[inline]
fn moller_trumbore(ro: [f32; 3], rd: [f32; 3], tri: &TriPrim, max_t: f32) -> Option<(f32, [f32; 3])> {
    let e1 = [tri.b[0] - tri.a[0], tri.b[1] - tri.a[1], tri.b[2] - tri.a[2]];
    let e2 = [tri.c[0] - tri.a[0], tri.c[1] - tri.a[1], tri.c[2] - tri.a[2]];
    let h = [
        rd[1] * e2[2] - rd[2] * e2[1],
        rd[2] * e2[0] - rd[0] * e2[2],
        rd[0] * e2[1] - rd[1] * e2[0],
    ];
    let a = e1[0] * h[0] + e1[1] * h[1] + e1[2] * h[2];
    if a.abs() < 1e-8 {
        return None;
    }
    let f = 1.0 / a;
    let s = [ro[0] - tri.a[0], ro[1] - tri.a[1], ro[2] - tri.a[2]];
    let u = f * (s[0] * h[0] + s[1] * h[1] + s[2] * h[2]);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = [
        s[1] * e1[2] - s[2] * e1[1],
        s[2] * e1[0] - s[0] * e1[2],
        s[0] * e1[1] - s[1] * e1[0],
    ];
    let v = f * (rd[0] * q[0] + rd[1] * q[1] + rd[2] * q[2]);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]);
    if t <= 1e-5 || t >= max_t {
        return None;
    }
    let nx = e1[1] * e2[2] - e1[2] * e2[1];
    let ny = e1[2] * e2[0] - e1[0] * e2[2];
    let nz = e1[0] * e2[1] - e1[1] * e2[0];
    let l = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-8);
    let mut n = [nx / l, ny / l, nz / l];
    if n[0] * rd[0] + n[1] * rd[1] + n[2] * rd[2] > 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    Some((t, n))
}
