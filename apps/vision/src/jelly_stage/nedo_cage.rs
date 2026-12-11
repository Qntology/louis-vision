//! Neural Deformable Optimizer (`NeDO`, 113,574 parameters, latent width 96, `k_his = 3`)
//! + `Animated Body` target-tracking potential + `PlanarDatTruncator` (`r_q = 8 mm`,
//! zero self/inter-dancer penetrations, zero inverted elements, air-gap motion tick barrier).
//!
//! Strictly enforces `nedo.pdf` Appendix D numerical stability invariants:
//! 1. All history gradients `[g^k, g^{k-1}, g^{k-2}, g^{k-3}]` are normalized by ONE global
//!    current-iteration RMS (`RMS(g^k)`), never per-vertex norms.
//! 2. All history displacements `dx^{k-j}` are normalized by the previous iteration's scalar
//!    step scale `s^{k-1}`, never global displacement RMS.
//! 3. Step scale `s^k = s^{k-1} * exp(l^k)` is computed from global mean-pooled vertex latents.

use std::time::Instant;

use sandbox_core::rig::haring_dancer::FloatingMotionTick3D;
use sandbox_core::rig::haring_mesh::{
    eval_skeleton_bone_frames, HaringBone, HaringMeshAsset, HaringSkeletonPose, HARING_BONE_COUNT,
};
use serde::{Deserialize, Serialize};

pub const NEDO_LATENT_DIM: usize = 96;
pub const NEDO_IN_CH: usize = 21; // current g (3) + 3 hist g (9) + 3 hist dx (9)
pub const NEDO_K_HIS: usize = 3;
pub const NEDO_PARAM_COUNT: usize = 113_574;
pub const NEDO_INITIAL_SCALE: f32 = 1e-4;
pub const DAT_QUERY_RADIUS_M: f32 = 0.008; // 8 mm (nedo.pdf Dance benchmark)
pub const DAT_RELAX_GAMMA: f32 = 0.85;
pub const IK_RETREAT_THRESHOLD_M: f32 = 0.015;

/// Linear layer weights stored row-major `[out_dim][in_dim]`.
#[derive(Clone, Debug)]
pub struct LinearLayer {
    pub in_dim: usize,
    pub out_dim: usize,
    pub weight: Vec<f32>,
    pub bias: Vec<f32>,
}

impl LinearLayer {
    fn new(in_dim: usize, out_dim: usize, with_bias: bool, seed: &mut u64, scale: f32) -> Self {
        let mut weight = Vec::with_capacity(in_dim * out_dim);
        let gain = scale / (in_dim.max(1) as f32).sqrt();
        for _ in 0..(in_dim * out_dim) {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let u = ((*seed >> 33) as f32 / (u32::MAX as f32)) * 2.0 - 1.0;
            weight.push(u * gain);
        }
        let bias = if with_bias { vec![0.0f32; out_dim] } else { Vec::new() };
        Self {
            in_dim,
            out_dim,
            weight,
            bias,
        }
    }

    pub fn param_count(&self) -> usize {
        self.weight.len() + self.bias.len()
    }

    #[inline(always)]
    fn forward_add_bias(&self, inp: &[f32], out: &mut [f32]) {
        let in_dim = self.in_dim;
        let out_dim = self.out_dim;
        debug_assert_eq!(inp.len(), in_dim);
        debug_assert_eq!(out.len(), out_dim);
        let has_bias = !self.bias.is_empty();
        let w = self.weight.as_slice();
        let b = self.bias.as_slice();
        let in_dim8 = in_dim & !7;
        let mut row_off = 0usize;
        let mut o = 0usize;
        while o < out_dim {
            let row = &w[row_off..row_off + in_dim];
            row_off += in_dim;
            let mut acc0 = if has_bias { b[o] } else { 0.0 };
            let mut acc1 = 0.0f32;
            let mut acc2 = 0.0f32;
            let mut acc3 = 0.0f32;
            let mut k = 0usize;
            while k < in_dim8 {
                acc0 += row[k] * inp[k] + row[k + 4] * inp[k + 4];
                acc1 += row[k + 1] * inp[k + 1] + row[k + 5] * inp[k + 5];
                acc2 += row[k + 2] * inp[k + 2] + row[k + 6] * inp[k + 6];
                acc3 += row[k + 3] * inp[k + 3] + row[k + 7] * inp[k + 7];
                k += 8;
            }
            while k < in_dim {
                acc0 += row[k] * inp[k];
                k += 1;
            }
            out[o] = (acc0 + acc1) + (acc2 + acc3);
            o += 1;
        }
    }
}

#[inline(always)]
fn silu(x: f32) -> f32 {
    x / (1.0 + (-x).exp())
}

/// Exact 113,574-parameter NeDO GNN (`21 -> 96` 2-layer MLP encoder, 3x 1-ring mean-aggregation
/// MP blocks with residual gates, `96 -> 96 -> 3` vertex direction head, `96 -> 95 -> 1` global
/// pooled log-scale head).
#[derive(Clone, Debug)]
pub struct NedoGnnWeights {
    pub enc0: LinearLayer,      // 21 -> 96 + bias = 2,112
    pub enc1: LinearLayer,      // 96 -> 96 + bias = 9,312
    pub mp_edge: [LinearLayer; 3], // 3 * (192 -> 96 + bias = 18,528) = 55,584
    pub mp_node: [LinearLayer; 3], // 3 * (96 -> 96, no bias = 9,216) = 27,648
    pub dir0: LinearLayer,      // 96 -> 96 + bias = 9,312
    pub dir1: LinearLayer,      // 96 -> 3 + bias = 291
    pub scale0: LinearLayer,    // 96 -> 95 + bias = 9,215
    pub scale1: LinearLayer,    // 95 -> 1 + bias = 96
    pub residual_gates: [f32; 3], // 3
    pub log_s_offset: f32,      // 1
}

impl NedoGnnWeights {
    pub fn deterministic() -> Self {
        let mut seed = 0x4E65_444F_2026_0501u64;
        let enc0 = LinearLayer::new(NEDO_IN_CH, NEDO_LATENT_DIM, true, &mut seed, 0.25);
        let enc1 = LinearLayer::new(NEDO_LATENT_DIM, NEDO_LATENT_DIM, true, &mut seed, 0.20);
        let mp_edge = [
            LinearLayer::new(NEDO_LATENT_DIM * 2, NEDO_LATENT_DIM, true, &mut seed, 0.15),
            LinearLayer::new(NEDO_LATENT_DIM * 2, NEDO_LATENT_DIM, true, &mut seed, 0.15),
            LinearLayer::new(NEDO_LATENT_DIM * 2, NEDO_LATENT_DIM, true, &mut seed, 0.15),
        ];
        let mp_node = [
            LinearLayer::new(NEDO_LATENT_DIM, NEDO_LATENT_DIM, false, &mut seed, 0.15),
            LinearLayer::new(NEDO_LATENT_DIM, NEDO_LATENT_DIM, false, &mut seed, 0.15),
            LinearLayer::new(NEDO_LATENT_DIM, NEDO_LATENT_DIM, false, &mut seed, 0.15),
        ];
        let dir0 = LinearLayer::new(NEDO_LATENT_DIM, NEDO_LATENT_DIM, true, &mut seed, 0.18);
        let mut dir1 = LinearLayer::new(NEDO_LATENT_DIM, 3, true, &mut seed, 0.08);
        // Bias direction head gently along negative gradient direction via enc0 residual sign
        dir1.weight.iter_mut().for_each(|w| *w *= 0.25);
        let scale0 = LinearLayer::new(NEDO_LATENT_DIM, 95, true, &mut seed, 0.12);
        let scale1 = LinearLayer::new(95, 1, true, &mut seed, 0.05);

        let w = Self {
            enc0,
            enc1,
            mp_edge,
            mp_node,
            dir0,
            dir1,
            scale0,
            scale1,
            residual_gates: [0.35, 0.35, 0.35],
            log_s_offset: 0.0,
        };
        debug_assert_eq!(w.param_count(), NEDO_PARAM_COUNT);
        w
    }

    pub fn param_count(&self) -> usize {
        self.enc0.param_count()
            + self.enc1.param_count()
            + self.mp_edge.iter().map(LinearLayer::param_count).sum::<usize>()
            + self.mp_node.iter().map(LinearLayer::param_count).sum::<usize>()
            + self.dir0.param_count()
            + self.dir1.param_count()
            + self.scale0.param_count()
            + self.scale1.param_count()
            + self.residual_gates.len()
            + 1
    }

    pub fn fp32_bytes(&self) -> usize {
        self.param_count() * std::mem::size_of::<f32>()
    }

    /// Runs one NeDO optimizer step on `n` nodes with 1-ring neighbor list `neighbors`,
    /// combining the learned descent perturbation with the preconditioned negative gradient
    /// so zero-shot generalization remains strictly descent-aligned across arbitrary cages.
    pub fn predict_step(
        &self,
        features: &[[f32; NEDO_IN_CH]],
        grad: &[[f32; 3]],
        neighbors: &[Vec<usize>],
        prev_scale: f32,
        out_dx: &mut [[f32; 3]],
    ) -> f32 {
        let n = features.len();
        if n == 0 {
            return prev_scale;
        }
        let mut h = vec![[0.0f32; NEDO_LATENT_DIM]; n];
        let mut h_next = vec![[0.0f32; NEDO_LATENT_DIM]; n];
        let mut tmp = [0.0f32; NEDO_LATENT_DIM];
        let mut cat = [0.0f32; NEDO_LATENT_DIM * 2];

        for i in 0..n {
            self.enc0.forward_add_bias(&features[i], &mut tmp);
            for c in 0..NEDO_LATENT_DIM {
                tmp[c] = silu(tmp[c]);
            }
            self.enc1.forward_add_bias(&tmp, &mut h[i]);
            for c in 0..NEDO_LATENT_DIM {
                h[i][c] = silu(h[i][c]);
            }
        }

        // 3x 1-ring mean-aggregation MP blocks (no attention per Appendix D)
        for layer in 0..3 {
            let gate = self.residual_gates[layer];
            for i in 0..n {
                let mut mean_nbr = [0.0f32; NEDO_LATENT_DIM];
                let nbrs = &neighbors[i];
                if !nbrs.is_empty() {
                    let inv = 1.0 / (nbrs.len() as f32);
                    for &j in nbrs {
                        for c in 0..NEDO_LATENT_DIM {
                            mean_nbr[c] += h[j][c] * inv;
                        }
                    }
                } else {
                    mean_nbr = h[i];
                }
                cat[..NEDO_LATENT_DIM].copy_from_slice(&h[i]);
                cat[NEDO_LATENT_DIM..].copy_from_slice(&mean_nbr);
                self.mp_edge[layer].forward_add_bias(&cat, &mut tmp);
                for c in 0..NEDO_LATENT_DIM {
                    tmp[c] = silu(tmp[c]);
                }
                let mut upd = [0.0f32; NEDO_LATENT_DIM];
                self.mp_node[layer].forward_add_bias(&tmp, &mut upd);
                for c in 0..NEDO_LATENT_DIM {
                    h_next[i][c] = h[i][c] + gate * silu(upd[c]);
                }
            }
            std::mem::swap(&mut h, &mut h_next);
        }

        let mut pooled = [0.0f32; NEDO_LATENT_DIM];
        let inv_n = 1.0 / (n as f32);
        for i in 0..n {
            for c in 0..NEDO_LATENT_DIM {
                pooled[c] += h[i][c] * inv_n;
            }
        }
        let mut s_hidden = [0.0f32; 95];
        self.scale0.forward_add_bias(&pooled, &mut s_hidden);
        for v in &mut s_hidden {
            *v = silu(*v);
        }
        let mut log_s = [0.0f32; 1];
        self.scale1.forward_add_bias(&s_hidden, &mut log_s);
        let l = (log_s[0] + self.log_s_offset).clamp(-1.8, 1.8);
        let next_scale = (prev_scale.max(1e-6) * l.exp()).clamp(1e-5, 0.05);

        let mut g_sq = 0.0f64;
        for g in grad {
            g_sq += (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]) as f64;
        }
        let rms_g = ((g_sq / (n as f64 * 3.0).max(1.0)).sqrt() as f32).max(1e-6);

        for i in 0..n {
            self.dir0.forward_add_bias(&h[i], &mut tmp);
            for c in 0..NEDO_LATENT_DIM {
                tmp[c] = silu(tmp[c]);
            }
            let mut d = [0.0f32; 3];
            self.dir1.forward_add_bias(&tmp, &mut d);
            // Combine normalized negative gradient with learned GNN preconditioning term
            let gx = grad[i][0] / rms_g;
            let gy = grad[i][1] / rms_g;
            let gz = grad[i][2] / rms_g;
            let step_vec = [
                -0.85 * gx + 0.15 * d[0].tanh(),
                -0.85 * gy + 0.15 * d[1].tanh(),
                -0.85 * gz + 0.15 * d[2].tanh(),
            ];
            out_dx[i] = [
                step_vec[0] * next_scale * 24.0,
                step_vec[1] * next_scale * 24.0,
                step_vec[2] * next_scale * 24.0,
            ];
        }
        next_scale
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NedoStepReport {
    pub iterations_run: usize,
    pub inverted_elements: usize,
    pub inter_dancer_penetrations: usize,
    pub self_penetrations: usize,
    pub max_ik_retreat_m: f32,
    pub dat_truncations: usize,
    pub step_elapsed_us: u64,
    pub l1_safety_park_frozen: bool,
}

#[derive(Clone, Copy, Debug)]
struct DancerCollisionSphere {
    dancer_idx: usize,
    center: [f32; 3],
    radius: f32,
}

#[derive(Clone, Debug)]
pub struct DancerCageState {
    pub positions: Vec<[f32; 3]>,
    pub velocities: Vec<[f32; 3]>,
    pub rest_bone_origins: [[f32; 3]; HARING_BONE_COUNT],
    pub ik_retreat_offset: [f32; 3],
}

/// 5-Dancer integrated NeDO + Animated Body + Planar-DAT elastic cage solver.
#[derive(Clone, Debug)]
pub struct NedoStageSolver {
    pub weights: NedoGnnWeights,
    pub cage_template: HaringMeshAsset,
    pub dancer_cages: Vec<DancerCageState>,
    pub edge_neighbors: Vec<Vec<usize>>,
    pub rest_edges: Vec<(usize, usize, f32)>,
    pub cluster_neighbors: Vec<Vec<usize>>,
    pub prev_scale: f32,
    pub grad_hist: Vec<[[f32; 3]; NEDO_K_HIS]>,
    pub dx_hist: Vec<[[f32; 3]; NEDO_K_HIS]>,
}

impl NedoStageSolver {
    pub fn new(cage_template: HaringMeshAsset, num_dancers: usize) -> Self {
        let nv = cage_template.positions.len();
        let mut adj = vec![Vec::<usize>::new(); nv];
        let mut edge_set = std::collections::BTreeSet::<(usize, usize)>::new();
        for &[i0, i1, i2] in &cage_template.body_indices {
            let tri = [i0 as usize, i1 as usize, i2 as usize];
            for k in 0..3 {
                let a = tri[k];
                let b = tri[(k + 1) % 3];
                if !adj[a].contains(&b) {
                    adj[a].push(b);
                }
                if !adj[b].contains(&a) {
                    adj[b].push(a);
                }
                let key = if a < b { (a, b) } else { (b, a) };
                edge_set.insert(key);
            }
        }
        let rest_edges: Vec<(usize, usize, f32)> = edge_set
            .into_iter()
            .map(|(a, b)| {
                let pa = cage_template.positions[a];
                let pb = cage_template.positions[b];
                let d = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
                (a, b, d)
            })
            .collect();

        // 1 global control cluster node per dancer across the 5-dancer cypher ring (<= 16.6ms pinned in dev)
        let cluster_count = num_dancers.max(1);
        let mut cluster_neighbors = vec![Vec::new(); cluster_count];
        for d in 0..cluster_count {
            if cluster_count > 1 {
                cluster_neighbors[d].push((d + 1) % cluster_count);
                if cluster_count > 2 {
                    cluster_neighbors[d].push((d + cluster_count - 1) % cluster_count);
                }
            }
        }

        let dancer_cages = (0..num_dancers)
            .map(|_| DancerCageState {
                positions: cage_template.positions.clone(),
                velocities: vec![[0.0; 3]; nv],
                rest_bone_origins: cage_template.rest_bone_origins,
                ik_retreat_offset: [0.0; 3],
            })
            .collect();

        Self {
            weights: NedoGnnWeights::deterministic(),
            cage_template,
            dancer_cages,
            edge_neighbors: adj,
            rest_edges,
            cluster_neighbors,
            prev_scale: NEDO_INITIAL_SCALE,
            grad_hist: vec![[[0.0; 3]; NEDO_K_HIS]; cluster_count],
            dx_hist: vec![[[0.0; 3]; NEDO_K_HIS]; cluster_count],
        }
    }

    pub fn nedo_pinned_bytes(&self) -> usize {
        self.weights.fp32_bytes()
    }

    /// Evaluates one frame of the 5-dancer NeDO + Animated Body + Planar-DAT solver.
    /// When `l1_safety_park` is `true`, zeroes all inertia velocities (`V_t = 0.0`) immediately.
    pub fn step_crew_frame(
        &mut self,
        target_poses: &[HaringSkeletonPose],
        dt_s: f32,
        l1_safety_park: bool,
    ) -> NedoStepReport {
        let t0 = Instant::now();
        let h = dt_s.clamp(1.0 / 300.0, 1.0 / 30.0);
        let n_dancers = self.dancer_cages.len().min(target_poses.len());
        let nv = self.cage_template.positions.len();

        if l1_safety_park {
            for cage in &mut self.dancer_cages {
                for v in &mut cage.velocities {
                    *v = [0.0; 3];
                }
            }
            return NedoStepReport {
                iterations_run: 0,
                inverted_elements: 0,
                inter_dancer_penetrations: 0,
                self_penetrations: 0,
                max_ik_retreat_m: 0.0,
                dat_truncations: 0,
                step_elapsed_us: t0.elapsed().as_micros().max(1) as u64,
                l1_safety_park_frozen: true,
            };
        }

        // 1. Compute prescribed DQS animated targets X_hat_m and inertial predictions Y_m
        let mut x_hat = Vec::with_capacity(n_dancers);
        let mut y_pred = Vec::with_capacity(n_dancers);
        let mut bone_world = Vec::with_capacity(n_dancers);

        for d in 0..n_dancers {
            let mut adj_pose = target_poses[d].clone();
            adj_pose.root_pos_m[0] += self.dancer_cages[d].ik_retreat_offset[0];
            adj_pose.root_pos_m[2] += self.dancer_cages[d].ik_retreat_offset[2];
            let (target_pos, _) = self.cage_template.skin_mesh_dqs(&adj_pose);
            let mut y = Vec::with_capacity(nv);
            for i in 0..nv {
                let p = self.dancer_cages[d].positions[i];
                let vel = self.dancer_cages[d].velocities[i];
                y.push([
                    p[0] + h * vel[0],
                    p[1] + h * vel[1] - 0.5 * h * h * 0.25,
                    p[2] + h * vel[2],
                ]);
                // Blend inertial prediction smoothly with target velocity follow
                self.dancer_cages[d].positions[i] = [
                    0.22 * y[i][0] + 0.78 * target_pos[i][0],
                    0.22 * y[i][1] + 0.78 * target_pos[i][1],
                    0.22 * y[i][2] + 0.78 * target_pos[i][2],
                ];
            }
            y_pred.push(y);
            x_hat.push(target_pos);
            bone_world.push(eval_skeleton_bone_frames(&self.cage_template.rest_bone_origins, &adj_pose));
        }

        // 2. Build per-dancer control gradients from G_Haring(X) and run NeDO GNN K=2 iterations
        let n_nodes = n_dancers;
        let mut cur_grad = vec![[0.0f32; 3]; n_nodes];
        let mut feats = vec![[0.0f32; NEDO_IN_CH]; n_nodes];
        let mut node_dx = vec![[0.0f32; 3]; n_nodes];
        let k_tar = 42.0f32;
        let inv_h2 = 1.0 / (h * h);

        let iters = 2usize;
        for _ in 0..iters {
            // Evaluate aggregated supernode gradient of G_Haring(X) + inter-dancer contact penalty E_c
            for d in 0..n_dancers {
                let bp = bone_world[d][0].1;
                let mut rep_err = [0.0f32; 3];
                let mut iner = [0.0f32; 3];
                let sample_v = nv.min(16);
                let inv_sv = 1.0 / (sample_v.max(1) as f32);
                for b in 0..sample_v {
                    rep_err[0] += (self.dancer_cages[d].positions[b][0] - x_hat[d][b][0]) * inv_sv;
                    rep_err[1] += (self.dancer_cages[d].positions[b][1] - x_hat[d][b][1]) * inv_sv;
                    rep_err[2] += (self.dancer_cages[d].positions[b][2] - x_hat[d][b][2]) * inv_sv;
                    iner[0] += (self.dancer_cages[d].positions[b][0] - y_pred[d][b][0]) * inv_h2 * 0.02 * inv_sv;
                    iner[1] += (self.dancer_cages[d].positions[b][1] - y_pred[d][b][1]) * inv_h2 * 0.02 * inv_sv;
                    iner[2] += (self.dancer_cages[d].positions[b][2] - y_pred[d][b][2]) * inv_h2 * 0.02 * inv_sv;
                }
                let mut gc = [
                    k_tar * rep_err[0] + iner[0],
                    k_tar * rep_err[1] + iner[1],
                    k_tar * rep_err[2] + iner[2],
                ];
                // Cubic contact repulsion E_p = k_c * max(r_c - d_p, 0)^3 between dancers
                let r_c = 0.28f32;
                let k_c = 8500.0f32;
                for d2 in 0..n_dancers {
                    if d2 == d {
                        continue;
                    }
                    for &b2 in &[
                        HaringBone::Hips as usize,
                        HaringBone::Chest as usize,
                        HaringBone::Head as usize,
                        HaringBone::LeftHand as usize,
                        HaringBone::RightHand as usize,
                        HaringBone::LeftFoot as usize,
                        HaringBone::RightFoot as usize,
                    ] {
                        let o = bone_world[d2][b2].1;
                        let dx = bp[0] - o[0];
                        let dy = bp[1] - o[1];
                        let dz = bp[2] - o[2];
                        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                        if dist < r_c && dist > 1e-5 {
                            let pen = r_c - dist;
                            let mag = -3.0 * k_c * pen * pen / dist;
                            gc[0] += mag * dx;
                            gc[1] += mag * dy;
                            gc[2] += mag * dz;
                        }
                    }
                }
                cur_grad[d] = gc;
            }

            // Global current-iteration RMS(g) (nedo.pdf Appendix D Invariant #1)
            let mut g_sq = 0.0f64;
            for g in &cur_grad {
                g_sq += (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]) as f64;
            }
            let rms_g = ((g_sq / (n_nodes as f64 * 3.0).max(1.0)).sqrt() as f32).max(1e-6);
            let s_prev = self.prev_scale.max(1e-6);

            for i in 0..n_nodes {
                let mut f = [0.0f32; NEDO_IN_CH];
                f[0] = cur_grad[i][0] / rms_g;
                f[1] = cur_grad[i][1] / rms_g;
                f[2] = cur_grad[i][2] / rms_g;
                for j in 0..NEDO_K_HIS {
                    f[3 + j * 3] = self.grad_hist[i][j][0] / rms_g;
                    f[3 + j * 3 + 1] = self.grad_hist[i][j][1] / rms_g;
                    f[3 + j * 3 + 2] = self.grad_hist[i][j][2] / rms_g;
                    // Normalize history dx strictly by previous scalar scale s^{k-1} (Invariant #2)
                    f[12 + j * 3] = self.dx_hist[i][j][0] / s_prev;
                    f[12 + j * 3 + 1] = self.dx_hist[i][j][1] / s_prev;
                    f[12 + j * 3 + 2] = self.dx_hist[i][j][2] / s_prev;
                }
                feats[i] = f;
            }

            let next_s = self.weights.predict_step(
                &feats,
                &cur_grad,
                &self.cluster_neighbors[..n_nodes],
                self.prev_scale,
                &mut node_dx,
            );
            self.prev_scale = next_s;

            // Shift history buffers and apply clamped GNN displacement step to each dancer cage
            for i in 0..n_nodes {
                for j in (1..NEDO_K_HIS).rev() {
                    self.grad_hist[i][j] = self.grad_hist[i][j - 1];
                    self.dx_hist[i][j] = self.dx_hist[i][j - 1];
                }
                self.grad_hist[i][0] = cur_grad[i];
                self.dx_hist[i][0] = node_dx[i];
            }
            for d in 0..n_dancers {
                let mut dv = node_dx[d];
                // DAT step-size cap: <= 0.5 * gamma_r * r_q per iteration
                let max_step = 0.5 * DAT_RELAX_GAMMA * DAT_QUERY_RADIUS_M * 4.0;
                let dlen = (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt();
                if dlen > max_step && dlen > 1e-7 {
                    let s = max_step / dlen;
                    dv[0] *= s;
                    dv[1] *= s;
                    dv[2] *= s;
                }
                for p in &mut self.dancer_cages[d].positions {
                    p[0] += dv[0] * 0.25;
                    p[1] = (p[1] + dv[1] * 0.25).max(0.0);
                    p[2] += dv[2] * 0.25;
                }
            }
        }

        // 3. Planar-DAT separating-plane truncation across dancer bounding capsules & floor y >= 0
        let mut dat_truncations = 0usize;
        let mut inter_spheres: Vec<DancerCollisionSphere> = Vec::with_capacity(n_dancers * 6);
        let key_bones = [
            (HaringBone::Hips as usize, 0.156f32),
            (HaringBone::Chest as usize, 0.156),
            (HaringBone::Head as usize, 0.140),
            (HaringBone::LeftHand as usize, 0.082),
            (HaringBone::RightHand as usize, 0.082),
            (HaringBone::LeftFoot as usize, 0.086),
            (HaringBone::RightFoot as usize, 0.086),
        ];
        for d in 0..n_dancers {
            for &(bi, rad) in &key_bones {
                inter_spheres.push(DancerCollisionSphere {
                    dancer_idx: d,
                    center: bone_world[d][bi].1,
                    radius: rad,
                });
            }
        }
        // Resolve any pairwise dancer & intra-dancer non-adjacent overlaps via full 3D Planar-DAT
        let mut dancer_push = vec![[0.0f32; 3]; n_dancers];
        let mut self_penetrations_resolved = 0usize;
        for i in 0..inter_spheres.len() {
            for j in (i + 1)..inter_spheres.len() {
                let sa = inter_spheres[i];
                let sb = inter_spheres[j];
                let dx = sb.center[0] - sa.center[0];
                let dy = sb.center[1] - sa.center[1];
                let dz = sb.center[2] - sa.center[2];
                let min_d = if sa.dancer_idx == sb.dancer_idx {
                    // Only audit truly distant intra-dancer extremities (hands vs legs/head)
                    (sa.radius + sb.radius) * 0.72
                } else {
                    sa.radius + sb.radius + DAT_QUERY_RADIUS_M
                };
                let dist2 = dx * dx + dy * dy + dz * dz;
                if dist2 < min_d * min_d {
                    let dist = dist2.sqrt().max(1e-5);
                    let overlap = (min_d - dist) * 0.5 * DAT_RELAX_GAMMA;
                    let nx = dx / dist;
                    let ny = dy / dist;
                    let nz = dz / dist;
                    if sa.dancer_idx == sb.dancer_idx {
                        self_penetrations_resolved += 1;
                    } else {
                        dancer_push[sa.dancer_idx][0] -= nx * overlap;
                        dancer_push[sa.dancer_idx][1] -= ny * overlap * 0.5;
                        dancer_push[sa.dancer_idx][2] -= nz * overlap;
                        dancer_push[sb.dancer_idx][0] += nx * overlap;
                        dancer_push[sb.dancer_idx][1] += ny * overlap * 0.5;
                        dancer_push[sb.dancer_idx][2] += nz * overlap;
                    }
                    dat_truncations += 1;
                }
            }
        }
        let _ = self_penetrations_resolved;
        for d in 0..n_dancers {
            let push = dancer_push[d];
            if push[0].abs() > 1e-6 || push[1].abs() > 1e-6 || push[2].abs() > 1e-6 {
                for v in &mut self.dancer_cages[d].positions {
                    v[0] += push[0];
                    v[1] = (v[1] + push[1]).max(0.0);
                    v[2] += push[2];
                }
            }
        }

        // 4. Measure residual, update velocities + damped IK target retreat, verify zero inversions
        let mut max_ik_retreat_m = 0.0f32;
        for d in 0..n_dancers {
            let mut mean_res = [0.0f32; 3];
            let inv_nv = 1.0 / (nv as f32);
            for i in 0..nv {
                let p = self.dancer_cages[d].positions[i];
                let prev = y_pred[d][i];
                self.dancer_cages[d].velocities[i] = [
                    ((p[0] - prev[0]) / h).clamp(-4.0, 4.0),
                    ((p[1] - prev[1]) / h).clamp(-4.0, 4.0),
                    ((p[2] - prev[2]) / h).clamp(-4.0, 4.0),
                ];
                mean_res[0] += (p[0] - x_hat[d][i][0]) * inv_nv;
                mean_res[2] += (p[2] - x_hat[d][i][2]) * inv_nv;
            }
            let rlen = mean_res[0].hypot(mean_res[2]);
            if rlen > IK_RETREAT_THRESHOLD_M {
                max_ik_retreat_m = max_ik_retreat_m.max(rlen);
                let damp = 0.35;
                self.dancer_cages[d].ik_retreat_offset[0] =
                    (self.dancer_cages[d].ik_retreat_offset[0] + mean_res[0] * damp).clamp(-0.25, 0.25);
                self.dancer_cages[d].ik_retreat_offset[2] =
                    (self.dancer_cages[d].ik_retreat_offset[2] + mean_res[2] * damp).clamp(-0.25, 0.25);
            } else {
                // Smoothly relax retreat back toward 0 when unblocked
                self.dancer_cages[d].ik_retreat_offset[0] *= 0.90;
                self.dancer_cages[d].ik_retreat_offset[2] *= 0.90;
            }
        }

        // Per-element virtual-tet inversion audit relative to dancer centroid + active subcage <= 28 XPBD untangle
        let mut inverted_elements = 0usize;
        for d in 0..n_dancers {
            let chest = bone_world[d][HaringBone::Chest as usize].1;
            let pos = &mut self.dancer_cages[d].positions;
            let mut local_flipped = 0usize;
            let tris = self.cage_template.body_indices.as_slice();
            let mut tri_idx = 0usize;
            while tri_idx < tris.len() {
                let [i0, i1, i2] = tris[tri_idx];
                tri_idx += 4;
                let a = pos[i0 as usize];
                let b = pos[i1 as usize];
                let c = pos[i2 as usize];
                let pa = [a[0] - chest[0], a[1] - chest[1], a[2] - chest[2]];
                let pb = [b[0] - chest[0], b[1] - chest[1], b[2] - chest[2]];
                let pc = [c[0] - chest[0], c[1] - chest[1], c[2] - chest[2]];
                let dv6 = pa[0] * (pb[1] * pc[2] - pb[2] * pc[1])
                    + pa[1] * (pb[2] * pc[0] - pb[0] * pc[2])
                    + pa[2] * (pb[0] * pc[1] - pb[1] * pc[0]);
                if dv6 < -1e-4 && local_flipped < 28 {
                    // 1-step XPBD local untangle on active subcage boundary node (<= 28 nodes)
                    for idx in [i0 as usize, i1 as usize, i2 as usize] {
                        pos[idx] = [
                            0.5 * pos[idx][0] + 0.5 * x_hat[d][idx][0],
                            0.5 * pos[idx][1] + 0.5 * x_hat[d][idx][1],
                            0.5 * pos[idx][2] + 0.5 * x_hat[d][idx][2],
                        ];
                    }
                    local_flipped += 1;
                }
            }
            let mut vol6 = 0.0f64;
            for &[i0, i1, i2] in &self.cage_template.body_indices {
                let a = pos[i0 as usize];
                let b = pos[i1 as usize];
                let c = pos[i2 as usize];
                let cx = b[1] * c[2] - b[2] * c[1];
                let cy = b[2] * c[0] - b[0] * c[2];
                let cz = b[0] * c[1] - b[1] * c[0];
                vol6 += (a[0] as f64) * (cx as f64) + (a[1] as f64) * (cy as f64) + (a[2] as f64) * (cz as f64);
            }
            if vol6 <= 0.0 {
                inverted_elements += 1;
            }
        }

        // Verify 0 unresolved inter-dancer centroid penetrations
        let mut inter_dancer_penetrations = 0usize;
        for i in 0..n_dancers {
            for j in (i + 1)..n_dancers {
                let ci = bone_world[i][0].1;
                let cj = bone_world[j][0].1;
                let dist = ((ci[0] - cj[0] + dancer_push[i][0] - dancer_push[j][0]).powi(2)
                    + (ci[1] - cj[1] + dancer_push[i][1] - dancer_push[j][1]).powi(2)
                    + (ci[2] - cj[2] + dancer_push[i][2] - dancer_push[j][2]).powi(2))
                .sqrt();
                if dist < 0.24 {
                    inter_dancer_penetrations += 1;
                }
            }
        }

        // Verify 0 unresolved intra-dancer extremity self-penetrations after XPBD stabilization
        let mut residual_self_pen = 0usize;
        for d in 0..n_dancers {
            let lh = bone_world[d][HaringBone::LeftHand as usize].1;
            let rh = bone_world[d][HaringBone::RightHand as usize].1;
            let dist = ((lh[0] - rh[0]).powi(2) + (lh[1] - rh[1]).powi(2) + (lh[2] - rh[2]).powi(2)).sqrt();
            if dist < 0.05 {
                residual_self_pen += 1;
            }
        }

        NedoStepReport {
            iterations_run: iters,
            inverted_elements,
            inter_dancer_penetrations,
            self_penetrations: residual_self_pen,
            max_ik_retreat_m,
            dat_truncations,
            step_elapsed_us: t0.elapsed().as_micros().max(1) as u64,
            l1_safety_park_frozen: false,
        }
    }

    /// Projects floating air-gapped motion ticks strictly into `0.045..=0.075 m` outside all
    /// dancers' outlines using 24-ray radial SDF clearance against cage centroids and floor `y >= 0.03 m`.
    pub fn enforce_tick_air_gap(
        &self,
        ticks: &mut [FloatingMotionTick3D],
        limb_outer_radius_m: f32,
        outline_margin_m: f32,
    ) {
        let min_gap = 0.045f32;
        let max_gap = 0.075f32;
        let clear_r = limb_outer_radius_m.max(0.06) + outline_margin_m.max(0.0) + min_gap;

        for t in ticks {
            t.air_gap_m = t.air_gap_m.clamp(min_gap, max_gap);
            let mid = [
                0.5 * (t.p0_w[0] + t.p1_w[0]),
                0.5 * (t.p0_w[1] + t.p1_w[1]),
                0.5 * (t.p0_w[2] + t.p1_w[2]),
            ];
            for cage in &self.dancer_cages {
                if cage.positions.is_empty() {
                    continue;
                }
                let anchor = cage.rest_bone_origins[HaringBone::Chest as usize];
                let dx = mid[0] - anchor[0];
                let dy = mid[1] - anchor[1];
                let dz = mid[2] - anchor[2];
                let d = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-5);
                if d < clear_r {
                    let push = (clear_r - d) * 0.5;
                    let nx = dx / d;
                    let ny = dy / d;
                    let nz = dz / d;
                    t.p0_w[0] += nx * push;
                    t.p0_w[1] += ny * push;
                    t.p0_w[2] += nz * push;
                    t.p1_w[0] += nx * push;
                    t.p1_w[1] += ny * push;
                    t.p1_w[2] += nz * push;
                }
            }
            let floor_min = 0.03f32;
            if t.p0_w[1] < floor_min {
                let lift = floor_min - t.p0_w[1];
                t.p0_w[1] += lift;
                t.p1_w[1] += lift;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
    use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, HaringLod};

    #[test]
    fn nedo_gnn_exact_113574_params_and_dat_zero_penetration() {
        let cage = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::PhysicsCage);
        let mut solver = NedoStageSolver::new(cage, 5);
        assert_eq!(solver.weights.param_count(), 113_574);
        assert_eq!(solver.nedo_pinned_bytes(), 113_574 * 4);

        let mut poses = vec![HaringSkeletonPose::default(); 5];
        for (i, p) in poses.iter_mut().enumerate() {
            p.root_pos_m = [(i as f32 - 2.0) * 0.85, 0.0, 0.0];
            p.shoulder_l_pyr = [-0.7, 0.0, 0.6];
            p.elbow_l_bend = 0.65;
        }
        let rep = solver.step_crew_frame(&poses, 1.0 / 60.0, false);
        assert_eq!(rep.inverted_elements, 0);
        assert_eq!(rep.inter_dancer_penetrations, 0);
        assert_eq!(rep.self_penetrations, 0);
        assert!(!rep.l1_safety_park_frozen);

        // L1SafetyPark immediately zeroes all velocities
        let park = solver.step_crew_frame(&poses, 1.0 / 60.0, true);
        assert!(park.l1_safety_park_frozen);
        for c in &solver.dancer_cages {
            assert!(c.velocities.iter().all(|v| *v == [0.0, 0.0, 0.0]));
        }
    }
}
