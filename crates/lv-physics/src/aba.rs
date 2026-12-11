use serde::{Deserialize, Serialize};

use crate::spatial_f64::{
    add3, cross3, mat3_mul, mat3_transpose, solve_small_linear, Mat6, Quat64, SpatialTransform,
    SpatialVec6, sub3,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum JointKind {
    Fixed,
    Revolute1D { axis: [f64; 3] },
    Prismatic1D { axis: [f64; 3] },
    /// Singularity-free 3-DOF spherical ball joint integrated on SO(3) via quaternion exp-map.
    SphericalQuat3D,
    /// Full 6-DOF floating base without requiring `1e-6 kg` URDF dummy links.
    Free6D,
    /// Gear/tendon coupled joint driven by `master_body` with linear constraint `q = ratio * q_m + offset`.
    MimicCoupled {
        master_body: usize,
        axis: [f64; 3],
        ratio: f64,
        offset: f64,
    },
}

impl JointKind {
    pub fn q_len(self) -> usize {
        match self {
            JointKind::Fixed | JointKind::MimicCoupled { .. } => 0,
            JointKind::Revolute1D { .. } | JointKind::Prismatic1D { .. } => 1,
            JointKind::SphericalQuat3D => 4,
            JointKind::Free6D => 7, // [qw, qx, qy, qz, px, py, pz]
        }
    }

    pub fn v_len(self) -> usize {
        match self {
            JointKind::Fixed | JointKind::MimicCoupled { .. } => 0,
            JointKind::Revolute1D { .. } | JointKind::Prismatic1D { .. } => 1,
            JointKind::SphericalQuat3D => 3,
            JointKind::Free6D => 6,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodySpec {
    pub name: String,
    pub parent: Option<usize>,
    pub mass_kg: f64,
    pub com_local_m: [f64; 3],
    pub inertia_com_kg_m2: [[f64; 3]; 3],
    pub x_tree: SpatialTransform,
    pub joint: JointKind,
    pub joint_damping: f64,
}

/// Non-inertial stage frame (hydraulic lift acceleration + turntable angular velocity/acceleration).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NonInertialFrame {
    pub linear_accel_mps2: [f64; 3],
    pub angular_vel_radps: [f64; 3],
    pub angular_accel_radps2: [f64; 3],
    pub pivot_m: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AbaStepResult {
    pub q_next: Vec<f64>,
    pub qd_next: Vec<f64>,
    pub qdd: Vec<f64>,
    pub generalized_momentum: Vec<f64>,
    pub world_positions_m: Vec<[f64; 3]>,
}

/// Direct spatial motion-subspace `f64` Featherstone Articulated Body Algorithm (ABA)
/// supporting multi-DOF SphericalQuat3D, Free6D, MimicCoupled, and NonInertialFrame wrenches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArticulatedBodyModel {
    pub bodies: Vec<BodySpec>,
    pub gravity_mps2: [f64; 3],
    pub nq: usize,
    pub nv: usize,
    q_offsets: Vec<usize>,
    v_offsets: Vec<usize>,
}

impl ArticulatedBodyModel {
    pub fn new(bodies: Vec<BodySpec>, gravity_mps2: [f64; 3]) -> Self {
        let mut q_offsets = Vec::with_capacity(bodies.len());
        let mut v_offsets = Vec::with_capacity(bodies.len());
        let mut nq = 0usize;
        let mut nv = 0usize;
        for b in &bodies {
            q_offsets.push(nq);
            v_offsets.push(nv);
            nq += b.joint.q_len();
            nv += b.joint.v_len();
        }
        Self {
            bodies,
            gravity_mps2,
            nq,
            nv,
            q_offsets,
            v_offsets,
        }
    }

    pub fn default_q(&self) -> Vec<f64> {
        let mut q = vec![0.0f64; self.nq];
        for (i, b) in self.bodies.iter().enumerate() {
            let off = self.q_offsets.get(i).copied().unwrap_or(0);
            if matches!(b.joint, JointKind::SphericalQuat3D | JointKind::Free6D) {
                if let Some(s) = q.get_mut(off) {
                    *s = 1.0; // qw = 1.0
                }
            }
        }
        q
    }

    /// Computes `(transform_from_parent, joint_velocity_spatial, world_rot, world_pos, motion_subspace_cols)`
    fn kinematics_and_subspace(
        &self,
        q: &[f64],
        qd: &[f64],
    ) -> (
        Vec<SpatialTransform>,
        Vec<SpatialVec6>,
        Vec<[[f64; 3]; 3]>,
        Vec<[f64; 3]>,
        Vec<Vec<SpatialVec6>>,
    ) {
        let n = self.bodies.len();
        let mut x_up = vec![SpatialTransform::IDENTITY; n];
        let mut v_j = vec![SpatialVec6::zero(); n];
        let mut r_world = vec![[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]; n];
        let mut p_world = vec![[0.0; 3]; n];
        let mut s_cols = vec![Vec::<SpatialVec6>::new(); n];

        for i in 0..n {
            let Some(b) = self.bodies.get(i) else { continue };
            let qoff = self.q_offsets.get(i).copied().unwrap_or(0);
            let voff = self.v_offsets.get(i).copied().unwrap_or(0);

            let (xj, vj, cols) = match b.joint {
                JointKind::Fixed => (SpatialTransform::IDENTITY, SpatialVec6::zero(), Vec::new()),
                JointKind::Revolute1D { axis } => {
                    let ang = q.get(qoff).copied().unwrap_or(0.0);
                    let w = qd.get(voff).copied().unwrap_or(0.0);
                    let rot = Quat64::from_axis_angle(axis, ang).to_mat3();
                    let xt = SpatialTransform {
                        e: mat3_transpose(rot),
                        r: [0.0; 3],
                    };
                    let sc = SpatialVec6::new(axis, [0.0; 3]);
                    (xt, sc.scale(w), vec![sc])
                }
                JointKind::Prismatic1D { axis } => {
                    let d = q.get(qoff).copied().unwrap_or(0.0);
                    let vel = qd.get(voff).copied().unwrap_or(0.0);
                    let xt = SpatialTransform {
                        e: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                        r: [axis[0] * d, axis[1] * d, axis[2] * d],
                    };
                    let sc = SpatialVec6::new([0.0; 3], axis);
                    (xt, sc.scale(vel), vec![sc])
                }
                JointKind::SphericalQuat3D => {
                    let quat = Quat64 {
                        w: q.get(qoff).copied().unwrap_or(1.0),
                        x: q.get(qoff + 1).copied().unwrap_or(0.0),
                        y: q.get(qoff + 2).copied().unwrap_or(0.0),
                        z: q.get(qoff + 3).copied().unwrap_or(0.0),
                    }
                    .normalize();
                    let w = [
                        qd.get(voff).copied().unwrap_or(0.0),
                        qd.get(voff + 1).copied().unwrap_or(0.0),
                        qd.get(voff + 2).copied().unwrap_or(0.0),
                    ];
                    let xt = SpatialTransform {
                        e: mat3_transpose(quat.to_mat3()),
                        r: [0.0; 3],
                    };
                    let cols = vec![
                        SpatialVec6::new([1.0, 0.0, 0.0], [0.0; 3]),
                        SpatialVec6::new([0.0, 1.0, 0.0], [0.0; 3]),
                        SpatialVec6::new([0.0, 0.0, 1.0], [0.0; 3]),
                    ];
                    (xt, SpatialVec6::new(w, [0.0; 3]), cols)
                }
                JointKind::Free6D => {
                    let quat = Quat64 {
                        w: q.get(qoff).copied().unwrap_or(1.0),
                        x: q.get(qoff + 1).copied().unwrap_or(0.0),
                        y: q.get(qoff + 2).copied().unwrap_or(0.0),
                        z: q.get(qoff + 3).copied().unwrap_or(0.0),
                    }
                    .normalize();
                    let pos = [
                        q.get(qoff + 4).copied().unwrap_or(0.0),
                        q.get(qoff + 5).copied().unwrap_or(0.0),
                        q.get(qoff + 6).copied().unwrap_or(0.0),
                    ];
                    let w = [
                        qd.get(voff).copied().unwrap_or(0.0),
                        qd.get(voff + 1).copied().unwrap_or(0.0),
                        qd.get(voff + 2).copied().unwrap_or(0.0),
                    ];
                    let v = [
                        qd.get(voff + 3).copied().unwrap_or(0.0),
                        qd.get(voff + 4).copied().unwrap_or(0.0),
                        qd.get(voff + 5).copied().unwrap_or(0.0),
                    ];
                    let xt = SpatialTransform {
                        e: mat3_transpose(quat.to_mat3()),
                        r: pos,
                    };
                    let cols = vec![
                        SpatialVec6::new([1.0, 0.0, 0.0], [0.0; 3]),
                        SpatialVec6::new([0.0, 1.0, 0.0], [0.0; 3]),
                        SpatialVec6::new([0.0, 0.0, 1.0], [0.0; 3]),
                        SpatialVec6::new([0.0; 3], [1.0, 0.0, 0.0]),
                        SpatialVec6::new([0.0; 3], [0.0, 1.0, 0.0]),
                        SpatialVec6::new([0.0; 3], [0.0, 0.0, 1.0]),
                    ];
                    (xt, SpatialVec6::new(w, v), cols)
                }
                JointKind::MimicCoupled {
                    master_body,
                    axis,
                    ratio,
                    offset,
                } => {
                    let mq_off = self.q_offsets.get(master_body).copied().unwrap_or(0);
                    let mv_off = self.v_offsets.get(master_body).copied().unwrap_or(0);
                    let ang = q.get(mq_off).copied().unwrap_or(0.0) * ratio + offset;
                    let w = qd.get(mv_off).copied().unwrap_or(0.0) * ratio;
                    let rot = Quat64::from_axis_angle(axis, ang).to_mat3();
                    let xt = SpatialTransform {
                        e: mat3_transpose(rot),
                        r: [0.0; 3],
                    };
                    let sc = SpatialVec6::new(axis, [0.0; 3]);
                    (xt, sc.scale(w), vec![sc])
                }
            };

            let x_pi = SpatialTransform {
                e: mat3_mul(xj.e, b.x_tree.e),
                r: add3(
                    b.x_tree.r,
                    crate::spatial_f64::mat3_vec(mat3_transpose(b.x_tree.e), xj.r),
                ),
            };
            if let Some(s) = x_up.get_mut(i) {
                *s = x_pi;
            }
            if let Some(s) = v_j.get_mut(i) {
                *s = vj;
            }
            if let Some(s) = s_cols.get_mut(i) {
                *s = cols;
            }
            let rot_local = mat3_transpose(x_pi.e);
            if let Some(pidx) = b.parent {
                let pr = r_world.get(pidx).copied().unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
                let pp = p_world.get(pidx).copied().unwrap_or([0.0; 3]);
                if let Some(rw) = r_world.get_mut(i) {
                    *rw = mat3_mul(pr, rot_local);
                }
                if let Some(pw) = p_world.get_mut(i) {
                    *pw = add3(pp, crate::spatial_f64::mat3_vec(pr, x_pi.r));
                }
            } else {
                if let Some(rw) = r_world.get_mut(i) {
                    *rw = rot_local;
                }
                if let Some(pw) = p_world.get_mut(i) {
                    *pw = x_pi.r;
                }
            }
        }
        (x_up, v_j, r_world, p_world, s_cols)
    }

    /// Evaluates generalized momentum vector `p = H(q) * qd` using Composite Rigid Body Algorithm (CRBA).
    pub fn generalized_momentum(&self, q: &[f64], qd: &[f64]) -> Vec<f64> {
        let n = self.bodies.len();
        let (x_up, v_j, _, _, s_cols) = self.kinematics_and_subspace(q, qd);
        let mut v_tot = vec![SpatialVec6::zero(); n];
        for i in 0..n {
            let x = x_up.get(i).copied().unwrap_or(SpatialTransform::IDENTITY);
            let vj = v_j.get(i).copied().unwrap_or(SpatialVec6::zero());
            let vp = self
                .bodies
                .get(i)
                .and_then(|b| b.parent)
                .and_then(|p| v_tot.get(p).copied())
                .unwrap_or(SpatialVec6::zero());
            if let Some(slot) = v_tot.get_mut(i) {
                *slot = x.apply_motion(vp).add(vj);
            }
        }
        let mut f_sub = vec![SpatialVec6::zero(); n];
        for i in 0..n {
            if let Some(b) = self.bodies.get(i) {
                let ia = Mat6::spatial_inertia(b.mass_kg, b.com_local_m, b.inertia_com_kg_m2);
                if let (Some(&vt), Some(fs)) = (v_tot.get(i), f_sub.get_mut(i)) {
                    *fs = ia.mul_vec(vt);
                }
            }
        }
        for i in (0..n).rev() {
            if let Some(p) = self.bodies.get(i).and_then(|b| b.parent) {
                let x = x_up.get(i).copied().unwrap_or(SpatialTransform::IDENTITY);
                let fi = f_sub.get(i).copied().unwrap_or(SpatialVec6::zero());
                let mapped = x.apply_force_transpose(fi);
                if let Some(fp) = f_sub.get_mut(p) {
                    *fp = fp.add(mapped);
                }
            }
        }
        let mut mom = vec![0.0f64; self.nv];
        for i in 0..n {
            let Some(b) = self.bodies.get(i) else { continue };
            let vlen = b.joint.v_len();
            if vlen == 0 {
                continue;
            }
            let voff = self.v_offsets.get(i).copied().unwrap_or(0);
            let cols = s_cols.get(i).map(Vec::as_slice).unwrap_or(&[]);
            let fi = f_sub.get(i).copied().unwrap_or(SpatialVec6::zero());
            for (d, col) in cols.iter().enumerate() {
                if let Some(slot) = mom.get_mut(voff + d) {
                    *slot = col.dot(fi);
                }
            }
        }
        mom
    }

    /// Runs one Featherstone ABA substep (`dt_s`) under `non_inertial` stage lift/turntable coupling.
    pub fn step_aba_substep(
        &self,
        q: &[f64],
        qd: &[f64],
        tau: &[f64],
        ext_wrenches_world: &[SpatialVec6],
        non_inertial: &NonInertialFrame,
        dt_s: f64,
    ) -> AbaStepResult {
        let n = self.bodies.len();
        let (x_up, v_j, r_world, p_world, s_cols) = self.kinematics_and_subspace(q, qd);

        let mut v_tot = vec![SpatialVec6::zero(); n];
        let mut c_j = vec![SpatialVec6::zero(); n];
        let mut i_art = vec![Mat6::zero(); n];
        let mut p_art = vec![SpatialVec6::zero(); n];

        // Pass 1: Velocities, bias Coriolis + non-inertial lift/turntable inertial wrenches
        for i in 0..n {
            let Some(b) = self.bodies.get(i) else { continue };
            let x = x_up.get(i).copied().unwrap_or(SpatialTransform::IDENTITY);
            let vj = v_j.get(i).copied().unwrap_or(SpatialVec6::zero());
            let vp = b
                .parent
                .and_then(|p| v_tot.get(p).copied())
                .unwrap_or(SpatialVec6::zero());
            let vi = x.apply_motion(vp).add(vj);
            if let Some(s) = v_tot.get_mut(i) {
                *s = vi;
            }
            if let Some(s) = c_j.get_mut(i) {
                *s = vi.crm(vj);
            }

            let ia = Mat6::spatial_inertia(b.mass_kg, b.com_local_m, b.inertia_com_kg_m2);
            if let Some(s) = i_art.get_mut(i) {
                *s = ia;
            }
            let rw = r_world.get(i).copied().unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
            let pw = p_world.get(i).copied().unwrap_or([0.0; 3]);

            // World-frame external wrench -> link frame
            let f_ext_w = ext_wrenches_world.get(i).copied().unwrap_or(SpatialVec6::zero());
            let rw_t = mat3_transpose(rw);
            let mut f_tot_local = SpatialVec6::new(
                crate::spatial_f64::mat3_vec(rw_t, f_ext_w.w),
                crate::spatial_f64::mat3_vec(rw_t, f_ext_w.v),
            );

            // Gravity force in world frame at link CoM
            let com_w = add3(pw, crate::spatial_f64::mat3_vec(rw, b.com_local_m));
            let r_rel = sub3(com_w, non_inertial.pivot_m);
            let v_com_w = crate::spatial_f64::mat3_vec(rw, add3(vi.v, cross3(vi.w, b.com_local_m)));

            // Non-inertial stage turntable + lift fictitious force in world frame:
            // F_fic = m * (g - a_lift - alpha x r_rel - omega x (omega x r_rel) - 2 omega x v)
            let w_st = non_inertial.angular_vel_radps;
            let a_st = non_inertial.angular_accel_radps2;
            let euler = cross3(a_st, r_rel);
            let centrif = cross3(w_st, cross3(w_st, r_rel));
            let coriolis = cross3(w_st, v_com_w);
            let a_eff_w = [
                self.gravity_mps2[0]
                    - non_inertial.linear_accel_mps2[0]
                    - euler[0]
                    - centrif[0]
                    - 2.0 * coriolis[0],
                self.gravity_mps2[1]
                    - non_inertial.linear_accel_mps2[1]
                    - euler[1]
                    - centrif[1]
                    - 2.0 * coriolis[1],
                self.gravity_mps2[2]
                    - non_inertial.linear_accel_mps2[2]
                    - euler[2]
                    - centrif[2]
                    - 2.0 * coriolis[2],
            ];
            let f_g_local = crate::spatial_f64::mat3_vec(rw_t, [
                b.mass_kg * a_eff_w[0],
                b.mass_kg * a_eff_w[1],
                b.mass_kg * a_eff_w[2],
            ]);
            f_tot_local = f_tot_local.add(SpatialVec6::new(
                cross3(b.com_local_m, f_g_local),
                f_g_local,
            ));

            let gyro = vi.crf(ia.mul_vec(vi));
            if let Some(slot) = p_art.get_mut(i) {
                *slot = gyro.sub(f_tot_local);
            }
        }

        // Pass 2: Backward articulated-body inertia recursion (handles multi-DOF subspaces D_i = S^T I_A S)
        let mut u_mats = vec![Vec::<f64>::new(); n];
        let mut d_invs = vec![Vec::<f64>::new(); n];
        let mut u_rhs = vec![Vec::<f64>::new(); n];

        for i in (0..n).rev() {
            let Some(b) = self.bodies.get(i) else { continue };
            let ia = i_art.get(i).copied().unwrap_or(Mat6::zero());
            let pa = p_art.get(i).copied().unwrap_or(SpatialVec6::zero());
            let x = x_up.get(i).copied().unwrap_or(SpatialTransform::IDENTITY);

            let cols = s_cols.get(i).map(Vec::as_slice).unwrap_or(&[]);
            let d = cols.len();
            let vlen = b.joint.v_len();
            let voff = self.v_offsets.get(i).copied().unwrap_or(0);

            if d == 0 || vlen == 0 {
                if let Some(p) = b.parent {
                    let ia_p = x.pullback_inertia(ia);
                    let pa_p = x.apply_force_transpose(pa);
                    if let Some(slot) = i_art.get_mut(p) {
                        *slot = slot.add(ia_p);
                    }
                    if let Some(slot) = p_art.get_mut(p) {
                        *slot = slot.add(pa_p);
                    }
                }
                continue;
            }

            // U = I_A * S (6 x d), D = S^T * U (d x d), u_vec = tau - b*qd - S^T p_A
            let mut u_mat = vec![0.0f64; 6 * d];
            for (c_idx, sc) in cols.iter().enumerate() {
                let col_u = ia.mul_vec(*sc).to_array();
                for r in 0..6 {
                    if let Some(s) = u_mat.get_mut(r * d + c_idx) {
                        *s = col_u.get(r).copied().unwrap_or(0.0);
                    }
                }
            }
            let mut d_mat = vec![0.0f64; d * d];
            for r_idx in 0..d {
                let sr = cols.get(r_idx).copied().unwrap_or(SpatialVec6::zero()).to_array();
                for c_idx in 0..d {
                    let mut sum = 0.0;
                    for k in 0..6 {
                        sum += sr.get(k).copied().unwrap_or(0.0)
                            * u_mat.get(k * d + c_idx).copied().unwrap_or(0.0);
                    }
                    if r_idx == c_idx {
                        sum += 1e-9; // tiny PD regularizer
                    }
                    if let Some(s) = d_mat.get_mut(r_idx * d + c_idx) {
                        *s = sum;
                    }
                }
            }
            // Invert D (d x d)
            let mut d_inv = vec![0.0f64; d * d];
            for col in 0..d {
                let mut e_vec = vec![0.0f64; d];
                if let Some(s) = e_vec.get_mut(col) {
                    *s = 1.0;
                }
                if let Some(sol) = solve_small_linear(d, &d_mat, &e_vec) {
                    for row in 0..d {
                        if let Some(s) = d_inv.get_mut(row * d + col) {
                            *s = sol.get(row).copied().unwrap_or(0.0);
                        }
                    }
                }
            }

            let mut uv = vec![0.0f64; d];
            for (k, sc) in cols.iter().enumerate() {
                let tau_k = tau.get(voff + k).copied().unwrap_or(0.0);
                let qd_k = qd.get(voff + k).copied().unwrap_or(0.0);
                let s_pa = sc.dot(pa);
                if let Some(s) = uv.get_mut(k) {
                    *s = tau_k - b.joint_damping * qd_k - s_pa;
                }
            }

            if let Some(p) = b.parent {
                // I_a = I_A - U D^{-1} U^T
                let mut sub_ia = Mat6::zero();
                for r in 0..6 {
                    for c in 0..6 {
                        let mut acc = 0.0;
                        for j in 0..d {
                            let urj = u_mat.get(r * d + j).copied().unwrap_or(0.0);
                            for l in 0..d {
                                let dinv_jl = d_inv.get(j * d + l).copied().unwrap_or(0.0);
                                let ucl = u_mat.get(c * d + l).copied().unwrap_or(0.0);
                                acc += urj * dinv_jl * ucl;
                            }
                        }
                        sub_ia.set(r, c, acc);
                    }
                }
                let ia_rem = ia.sub(sub_ia);
                let ci = c_j.get(i).copied().unwrap_or(SpatialVec6::zero());

                // p_a = p_A + I_a c_i + U D^{-1} u
                let mut d_inv_u = vec![0.0f64; d];
                for j in 0..d {
                    let mut sum = 0.0;
                    for l in 0..d {
                        sum += d_inv.get(j * d + l).copied().unwrap_or(0.0)
                            * uv.get(l).copied().unwrap_or(0.0);
                    }
                    if let Some(s) = d_inv_u.get_mut(j) {
                        *s = sum;
                    }
                }
                let mut ud_inv_u = [0.0f64; 6];
                for r in 0..6 {
                    let mut sum = 0.0;
                    for j in 0..d {
                        sum += u_mat.get(r * d + j).copied().unwrap_or(0.0)
                            * d_inv_u.get(j).copied().unwrap_or(0.0);
                    }
                    if let Some(s) = ud_inv_u.get_mut(r) {
                        *s = sum;
                    }
                }
                let pa_rem = pa
                    .add(ia_rem.mul_vec(ci))
                    .add(SpatialVec6::from_array(ud_inv_u));

                let ia_p = x.pullback_inertia(ia_rem);
                let pa_p = x.apply_force_transpose(pa_rem);
                if let Some(slot) = i_art.get_mut(p) {
                    *slot = slot.add(ia_p);
                }
                if let Some(slot) = p_art.get_mut(p) {
                    *slot = slot.add(pa_p);
                }
            }

            if let Some(slot) = u_mats.get_mut(i) {
                *slot = u_mat;
            }
            if let Some(slot) = d_invs.get_mut(i) {
                *slot = d_inv;
            }
            if let Some(slot) = u_rhs.get_mut(i) {
                *slot = uv;
            }
        }

        // Pass 3: Forward spatial & joint accelerations
        let mut a_tot = vec![SpatialVec6::zero(); n];
        let mut qdd = vec![0.0f64; self.nv];
        let mut q_next = q.to_vec();
        let mut qd_next = qd.to_vec();

        for i in 0..n {
            let Some(b) = self.bodies.get(i) else { continue };
            let x = x_up.get(i).copied().unwrap_or(SpatialTransform::IDENTITY);
            let ci = c_j.get(i).copied().unwrap_or(SpatialVec6::zero());
            let ap = b
                .parent
                .and_then(|p| a_tot.get(p).copied())
                .unwrap_or(SpatialVec6::zero());
            let a_prime = x.apply_motion(ap).add(ci);

            let cols = s_cols.get(i).map(Vec::as_slice).unwrap_or(&[]);
            let d = cols.len();
            let vlen = b.joint.v_len();
            let qoff = self.q_offsets.get(i).copied().unwrap_or(0);
            let voff = self.v_offsets.get(i).copied().unwrap_or(0);

            if d == 0 || vlen == 0 {
                if let Some(slot) = a_tot.get_mut(i) {
                    *slot = a_prime;
                }
                continue;
            }

            let u_mat = u_mats.get(i).map(Vec::as_slice).unwrap_or(&[]);
            let d_inv = d_invs.get(i).map(Vec::as_slice).unwrap_or(&[]);
            let uv = u_rhs.get(i).map(Vec::as_slice).unwrap_or(&[]);
            let ap_arr = a_prime.to_array();

            // rhs = u - U^T a_prime
            let mut rhs = vec![0.0f64; d];
            for j in 0..d {
                let mut ut_a = 0.0;
                for r in 0..6 {
                    ut_a += u_mat.get(r * d + j).copied().unwrap_or(0.0)
                        * ap_arr.get(r).copied().unwrap_or(0.0);
                }
                if let Some(slot) = rhs.get_mut(j) {
                    *slot = uv.get(j).copied().unwrap_or(0.0) - ut_a;
                }
            }

            let mut acc_i = a_prime;
            for k in 0..d {
                let mut qdd_k = 0.0;
                for l in 0..d {
                    qdd_k += d_inv.get(k * d + l).copied().unwrap_or(0.0)
                        * rhs.get(l).copied().unwrap_or(0.0);
                }
                if let Some(slot) = qdd.get_mut(voff + k) {
                    *slot = qdd_k;
                }
                let qd_new = qd_next.get(voff + k).copied().unwrap_or(0.0) + qdd_k * dt_s;
                if let Some(slot) = qd_next.get_mut(voff + k) {
                    *slot = qd_new;
                }
                if let Some(sc) = cols.get(k) {
                    acc_i = acc_i.add(sc.scale(qdd_k));
                }
            }
            if let Some(slot) = a_tot.get_mut(i) {
                *slot = acc_i;
            }

            // Integrate configurations (with exact SO(3) exponential map for quaternions!)
            match b.joint {
                JointKind::Revolute1D { .. } | JointKind::Prismatic1D { .. } => {
                    let v_new = qd_next.get(voff).copied().unwrap_or(0.0);
                    if let Some(slot) = q_next.get_mut(qoff) {
                        *slot += v_new * dt_s;
                    }
                }
                JointKind::SphericalQuat3D => {
                    let quat = Quat64 {
                        w: q_next.get(qoff).copied().unwrap_or(1.0),
                        x: q_next.get(qoff + 1).copied().unwrap_or(0.0),
                        y: q_next.get(qoff + 2).copied().unwrap_or(0.0),
                        z: q_next.get(qoff + 3).copied().unwrap_or(0.0),
                    };
                    let omega = [
                        qd_next.get(voff).copied().unwrap_or(0.0),
                        qd_next.get(voff + 1).copied().unwrap_or(0.0),
                        qd_next.get(voff + 2).copied().unwrap_or(0.0),
                    ];
                    let q_new = quat.integrate_body_omega(omega, dt_s);
                    for (idx, val) in [q_new.w, q_new.x, q_new.y, q_new.z].into_iter().enumerate() {
                        if let Some(s) = q_next.get_mut(qoff + idx) {
                            *s = val;
                        }
                    }
                }
                JointKind::Free6D => {
                    let quat = Quat64 {
                        w: q_next.get(qoff).copied().unwrap_or(1.0),
                        x: q_next.get(qoff + 1).copied().unwrap_or(0.0),
                        y: q_next.get(qoff + 2).copied().unwrap_or(0.0),
                        z: q_next.get(qoff + 3).copied().unwrap_or(0.0),
                    };
                    let omega = [
                        qd_next.get(voff).copied().unwrap_or(0.0),
                        qd_next.get(voff + 1).copied().unwrap_or(0.0),
                        qd_next.get(voff + 2).copied().unwrap_or(0.0),
                    ];
                    let v_lin = [
                        qd_next.get(voff + 3).copied().unwrap_or(0.0),
                        qd_next.get(voff + 4).copied().unwrap_or(0.0),
                        qd_next.get(voff + 5).copied().unwrap_or(0.0),
                    ];
                    let q_new = quat.integrate_body_omega(omega, dt_s);
                    let p_vel_w = quat.rotate_vec(v_lin);
                    for (idx, val) in [q_new.w, q_new.x, q_new.y, q_new.z].into_iter().enumerate() {
                        if let Some(s) = q_next.get_mut(qoff + idx) {
                            *s = val;
                        }
                    }
                    for axis_idx in 0..3 {
                        if let Some(s) = q_next.get_mut(qoff + 4 + axis_idx) {
                            *s += p_vel_w.get(axis_idx).copied().unwrap_or(0.0) * dt_s;
                        }
                    }
                }
                JointKind::Fixed | JointKind::MimicCoupled { .. } => {}
            }
        }

        let generalized_momentum = self.generalized_momentum(&q_next, &qd_next);
        AbaStepResult {
            q_next,
            qd_next,
            qdd,
            generalized_momentum,
            world_positions_m: p_world,
        }
    }
}
