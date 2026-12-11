use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplinePoseSample {
    pub s_m: f64,
    pub pos_m: [f64; 3],
    pub tangent: [f64; 3],
    pub yaw_rad: f64,
    pub speed_mps: f64,
    pub gait_phase_rad: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct ArcLutEntry {
    u: f64,
    s_m: f64,
}

/// 3D Catmull-Rom / uniform cubic spline with arclength LUT and trapezoidal velocity profiler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathSpline3D {
    pub waypoints: Vec<[f64; 3]>,
    pub max_speed_mps: f64,
    pub max_accel_mps2: f64,
    pub total_length_m: f64,
    lut: Vec<ArcLutEntry>,
}

impl PathSpline3D {
    pub fn new(waypoints: Vec<[f64; 3]>, max_speed_mps: f64, max_accel_mps2: f64) -> Self {
        let mut pts = if waypoints.is_empty() {
            vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
        } else if waypoints.len() == 1 {
            let p = waypoints.first().copied().unwrap_or([0.0; 3]);
            vec![p, [p[0], p[1], p[2] + 0.01]]
        } else {
            waypoints
        };
        let mut lut = Vec::new();
        let samples = 128usize;
        let mut prev = eval_raw_polyline_spline(&pts, 0.0);
        let mut acc_len = 0.0f64;
        lut.push(ArcLutEntry { u: 0.0, s_m: 0.0 });
        for i in 1..=samples {
            let u = i as f64 / samples as f64;
            let cur = eval_raw_polyline_spline(&pts, u);
            let seg = ((cur[0] - prev[0]).powi(2)
                + (cur[1] - prev[1]).powi(2)
                + (cur[2] - prev[2]).powi(2))
            .sqrt();
            acc_len += seg;
            lut.push(ArcLutEntry { u, s_m: acc_len });
            prev = cur;
        }
        let _ = &mut pts;
        Self {
            waypoints: pts,
            max_speed_mps: max_speed_mps.max(0.1),
            max_accel_mps2: max_accel_mps2.max(0.1),
            total_length_m: acc_len.max(1e-4),
            lut,
        }
    }

    pub fn duration_s(&self) -> f64 {
        let v = self.max_speed_mps;
        let a = self.max_accel_mps2;
        let d_ramp = v * v / a;
        if self.total_length_m >= d_ramp {
            let t_accel = v / a;
            2.0 * t_accel + (self.total_length_m - d_ramp) / v
        } else {
            2.0 * (self.total_length_m / a).sqrt()
        }
    }

    pub fn sample_at_time(&self, t_s: f64, stride_length_m: f64) -> SplinePoseSample {
        let dur = self.duration_s().max(1e-5);
        let t = t_s.clamp(0.0, dur);
        let a = self.max_accel_mps2;
        let v_peak = self.max_speed_mps.min((self.total_length_m * a).sqrt());
        let t_accel = v_peak / a;
        let t_flat = (dur - 2.0 * t_accel).max(0.0);

        let (s_m, speed_mps) = if t < t_accel {
            (0.5 * a * t * t, a * t)
        } else if t < t_accel + t_flat {
            (0.5 * a * t_accel * t_accel + v_peak * (t - t_accel), v_peak)
        } else {
            let rem = (dur - t).max(0.0);
            (self.total_length_m - 0.5 * a * rem * rem, a * rem)
        };

        let s_clamped = s_m.clamp(0.0, self.total_length_m);
        let u = self.u_from_arclength(s_clamped);
        let pos_m = eval_raw_polyline_spline(&self.waypoints, u);
        let u_eps = (u + 0.005).min(1.0);
        let u_neg = (u - 0.005).max(0.0);
        let p_f = eval_raw_polyline_spline(&self.waypoints, u_eps);
        let p_b = eval_raw_polyline_spline(&self.waypoints, u_neg);
        let d = [p_f[0] - p_b[0], p_f[1] - p_b[1], p_f[2] - p_b[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
        let tangent = [d[0] / l, d[1] / l, d[2] / l];
        let yaw_rad = tangent[0].atan2(tangent[2]);
        let gait_phase_rad = (s_clamped / stride_length_m.max(0.15)) * std::f64::consts::TAU;

        SplinePoseSample {
            s_m: s_clamped,
            pos_m,
            tangent,
            yaw_rad,
            speed_mps,
            gait_phase_rad,
        }
    }

    fn u_from_arclength(&self, s: f64) -> f64 {
        for pair in self.lut.windows(2) {
            if let [a, b] = pair {
                if s <= b.s_m || (b.u - 1.0).abs() < 1e-9 {
                    let span = (b.s_m - a.s_m).max(1e-12);
                    let f = ((s - a.s_m) / span).clamp(0.0, 1.0);
                    return a.u + (b.u - a.u) * f;
                }
            }
        }
        1.0
    }
}

fn eval_raw_polyline_spline(pts: &[[f64; 3]], u_global: f64) -> [f64; 3] {
    let m = pts.len().saturating_sub(1).max(1);
    let scaled = u_global.clamp(0.0, 1.0) * m as f64;
    let seg = (scaled.floor() as usize).min(m - 1);
    let t = scaled - seg as f64;
    let t2 = t * t;
    let t3 = t2 * t;

    let get = |idx: isize| -> [f64; 3] {
        let clamped = idx.clamp(0, m as isize) as usize;
        pts.get(clamped).copied().unwrap_or([0.0; 3])
    };
    let p0 = get(seg as isize - 1);
    let p1 = get(seg as isize);
    let p2 = get(seg as isize + 1);
    let p3 = get(seg as isize + 2);

    let mut out = [0.0f64; 3];
    for c in 0..3 {
        let a = 2.0 * p1.get(c).copied().unwrap_or(0.0);
        let b = -p0.get(c).copied().unwrap_or(0.0) + p2.get(c).copied().unwrap_or(0.0);
        let q = 2.0 * p0.get(c).copied().unwrap_or(0.0)
            - 5.0 * p1.get(c).copied().unwrap_or(0.0)
            + 4.0 * p2.get(c).copied().unwrap_or(0.0)
            - p3.get(c).copied().unwrap_or(0.0);
        let d = -p0.get(c).copied().unwrap_or(0.0)
            + 3.0 * p1.get(c).copied().unwrap_or(0.0)
            - 3.0 * p2.get(c).copied().unwrap_or(0.0)
            + p3.get(c).copied().unwrap_or(0.0);
        if let Some(slot) = out.get_mut(c) {
            *slot = 0.5 * (a + b * t + q * t2 + d * t3);
        }
    }
    out
}
