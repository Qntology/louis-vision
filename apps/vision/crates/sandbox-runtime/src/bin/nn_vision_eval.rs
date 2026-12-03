//! CLI entry point for `nn_vision_eval` (Vision Sim N:N V2 evaluator & 9-axiom falsification suite).

use std::path::PathBuf;

use sandbox_runtime::vision_eval_v2::run_eval;

fn flag_val<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.windows(2).find(|w| w[0] == key).map(|w| w[1].as_str())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let split = flag_val(&args, "--split").unwrap_or("diag_core4");
    let release_seal = args.iter().any(|a| a == "--release-seal");
    let selftest = args.iter().any(|a| a == "--selftest");
    let out_dir = flag_val(&args, "--out-dir").map(PathBuf::from);

    if split == "holdout_vh" && !release_seal {
        eprintln!("[NN-VISION-EVAL] ERROR: --split holdout_vh requires --release-seal (exit 2)");
        std::process::exit(2);
    }

    match run_eval(split, release_seal, selftest, out_dir.as_deref()) {
        Ok(report) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&report).expect("serialize vision_sim_v2 report")
            );
            if !report.passed {
                std::process::exit(1);
            }
        }
        Err(err) => {
            eprintln!("[NN-VISION-EVAL] FAILED: {err:#}");
            std::process::exit(1);
        }
    }
}
