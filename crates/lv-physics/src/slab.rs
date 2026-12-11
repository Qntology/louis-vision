use zeroize::Zeroize;

/// Pre-allocated fixed-capacity physics buffer slab supporting synchronous privacy zeroization
/// without heap allocation inside the 240/480 Hz physics loop.
#[derive(Clone, Debug, Zeroize)]
#[zeroize(drop)]
pub struct PinnedPhysicsSlab {
    pub q: Vec<f64>,
    pub qd: Vec<f64>,
    pub tau: Vec<f64>,
    pub p_mom: Vec<f64>,
    pub bias_est: Vec<f64>,
    pub epoch: u64,
}

impl PinnedPhysicsSlab {
    pub fn new(nq: usize, nv: usize) -> Self {
        Self {
            q: vec![0.0; nq],
            qd: vec![0.0; nv],
            tau: vec![0.0; nv],
            p_mom: vec![0.0; nv],
            bias_est: vec![0.0; nv],
            epoch: 0,
        }
    }

    /// Synchronously zeroes all live pose/velocity/torque/momentum slabs and bumps privacy epoch.
    pub fn trigger_privacy_zeroize(&mut self) -> u64 {
        self.q.zeroize();
        self.qd.zeroize();
        self.tau.zeroize();
        self.p_mom.zeroize();
        self.bias_est.zeroize();
        self.epoch = self.epoch.wrapping_add(1);
        self.epoch
    }
}
