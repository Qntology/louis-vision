//! Cosine quantile calibration fitting (`CALIBRATION_PROBS`, `quantile_sorted`, `fit_quantile_knots`)
//! using Tier 0 `premium_discount_sds::knots::calibrate_knots`.

use lv_sds::knots::calibrate_knots;
use rayon::prelude::*;

pub const CALIBRATION_PROBS: [f64; 25] = [
    0.0, 1e-5, 1e-4, 1e-3, 0.005, 0.01, 0.02, 0.05,
    0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9,
    0.95, 0.98, 0.99, 0.995, 0.999, 0.9999, 0.99999, 1.0,
];

pub fn quantile_sorted(sorted: &[f32], p: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    let h = (sorted.len() - 1) as f64 * p.clamp(0.0, 1.0);
    let (lo, hi) = (h.floor() as usize, h.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (h - lo as f64) as f32
}

pub fn pairwise_cosines(vectors: &[Vec<f32>]) -> Vec<f32> {
    let norms: Vec<f32> = vectors
        .iter()
        .map(|v| v.iter().map(|x| x * x).sum::<f32>().sqrt())
        .collect();
    (0..vectors.len())
        .into_par_iter()
        .flat_map_iter(|i| {
            let (vi, ni, norms) = (&vectors[i], norms[i], &norms);
            ((i + 1)..vectors.len()).filter_map(move |j| {
                let denom = ni * norms[j];
                if denom <= 0.0 {
                    return None;
                }
                let dot: f32 = vi.iter().zip(&vectors[j]).map(|(a, b)| a * b).sum();
                Some((dot / denom).clamp(-1.0, 1.0))
            })
        })
        .collect()
}

pub fn fit_quantile_knots(
    mut source: Vec<f32>,
    mut target: Vec<f32>,
    probs: &[f64],
) -> Vec<(f32, f32)> {
    source.retain(|v| v.is_finite());
    target.retain(|v| v.is_finite());
    let mut knots = vec![(-1.0f32, -1.0f32)];
    if !source.is_empty() && !target.is_empty() {
        source.sort_by(f32::total_cmp);
        target.sort_by(f32::total_cmp);
        for &p in probs {
            let x = quantile_sorted(&source, p).clamp(-1.0, 1.0);
            let y = quantile_sorted(&target, p).clamp(-1.0, 1.0);
            let (last_x, last_y) = knots[knots.len() - 1];
            if x <= last_x {
                continue;
            }
            knots.push((x, y.max(last_y)));
        }
    }
    let last = knots.len() - 1;
    if knots[last].0 >= 1.0 {
        knots[last].1 = 1.0;
    } else {
        knots.push((1.0, 1.0));
    }
    knots
}

pub fn render_knots(name: &str, knots: &[(f32, f32)]) -> String {
    let mut out = format!("const {name}: [(f32, f32); {}] = [\n", knots.len());
    for (x, y) in knots {
        out.push_str(&format!("    ({x:.4}, {y:.4}),\n"));
    }
    out.push_str("];\n");
    out
}

pub fn max_knot_gap(a: &[(f32, f32)], b: &[(f32, f32)], steps: usize) -> (f32, f32) {
    let steps = steps.max(1);
    (0..=steps)
        .map(|i| {
            let x = -1.0 + 2.0 * i as f32 / steps as f32;
            ((calibrate_knots(x, a) - calibrate_knots(x, b)).abs(), x)
        })
        .fold((0.0, -1.0), |best, cur| if cur.0 > best.0 { cur } else { best })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_knots_and_max_gap_work() {
        let src: Vec<f32> = (0..64).map(|i| -0.6 + 0.02 * i as f32).collect();
        let tgt = src.clone();
        let knots = fit_quantile_knots(src, tgt, &CALIBRATION_PROBS);
        let (gap, _) = max_knot_gap(&knots, &[(-1.0, -1.0), (1.0, 1.0)], 64);
        assert!(gap < 0.05, "identity gap {gap}");
        assert!(render_knots("KNOTS", &knots).contains("KNOTS"));
    }
}
