use std::path::PathBuf;

use sandbox_core::bench::{engine_files, engine_text, reference_reads, source_hits, BENCH_SOURCES, DECISION_FILES, NOT_ENGINE, SOURCE_EXCEPTIONS};

fn root() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn the_registry_finds_the_engine_and_leaves_the_benchmarks_out() {
    let files = engine_files(&root());
    for f in [
        "crates/sandbox-core/src/kin.rs",
        "crates/sandbox-core/src/balance.rs",
        "crates/sandbox-core/src/act/grasp.rs",
        "crates/sandbox-core/src/act/gait.rs",
        "crates/sandbox-world/src/world.rs",
        "crates/sandbox-world/src/world/acts.rs",
        "crates/sandbox-world/src/world/eye.rs",
        "crates/sandbox-world/src/render.rs",
        "crates/sandbox-runtime/src/stereo.rs",
        "crates/sandbox-runtime/src/driver.rs",
        "crates/sandbox-runtime/src/vision.rs",
    ] {
        assert!(files.iter().any(|x| x == f), "{f} is engine: {files:?}");
    }
    for f in ["crates/sandbox-core/src/actbench.rs", "crates/sandbox-core/src/bench.rs", "crates/sandbox-core/src/effects.rs", "crates/sandbox-core/src/nn.rs", "crates/sandbox-core/src/lib.rs", "crates/sandbox-runtime/src/actsds.rs", "crates/sandbox-runtime/src/api.rs"] {
        assert!(!files.iter().any(|x| x == f), "{f} is not engine");
    }
    for (f, _) in NOT_ENGINE {
        assert!(root().join(f).is_file(), "{f}");
    }
    for (f, _, _) in SOURCE_EXCEPTIONS {
        assert!(root().join(f).is_file(), "{f}");
    }
    let balance = read("crates/sandbox-core/src/balance.rs");
    let engine = engine_text("crates/sandbox-core/src/balance.rs", &balance);
    assert!(engine.len() < balance.len() && engine.contains("impl Body") && !engine.contains("pub fn reference("));
    println!("[SRC] 엔진 파일 {}개 · 영역 {}개의 채점 출처 {}개", files.len(), BENCH_SOURCES.len(), BENCH_SOURCES.iter().map(|s| s.names.len()).sum::<usize>());
}

#[test]
fn the_engine_never_names_any_benchmark_source() {
    let mut hits = Vec::new();
    for f in engine_files(&root()) {
        let text = read(&f);
        for (area, name) in source_hits(&f, &text) {
            hits.push(format!("{f} names the {area} benchmark source `{name}`"));
        }
    }
    assert!(hits.is_empty(), "{}", hits.join("\n"));
}

#[test]
fn decisions_never_read_reference_axes() {
    for f in DECISION_FILES {
        let reads = reference_reads(&read(f));
        assert!(reads.is_empty(), "{f} reads {reads:?}");
    }
}

#[test]
fn decisions_never_read_scenario_data() {
    for f in DECISION_FILES {
        let text = read(f);
        assert!(!text.contains("nn_scenarios"), "{f} must not reference nn_scenarios data");
    }
    for f in engine_files(&root()) {
        let text = read(&f);
        assert!(!text.contains("nn_scenarios.json"), "engine file {f} must not embed nn_scenarios.json");
    }
}

#[test]
fn decision_files_never_read_display_channels() {
    const DISPLAY_CHANNELS: &[&str] = &[
        "nn.score",
        "nn.min_margin",
        "nn.peak_ratio",
        "nn.sustained_effort",
        "nav.belief_err_m",
    ];
    for f in DECISION_FILES {
        let text = read(f);
        for ch in DISPLAY_CHANNELS {
            assert!(!text.contains(ch), "decision file {f} must not reference display-only channel `{ch}`");
        }
    }
}

#[test]
fn every_area_lists_distinct_sources() {
    let mut areas: Vec<&str> = BENCH_SOURCES.iter().map(|s| s.area).collect();
    areas.sort();
    areas.dedup();
    assert_eq!(areas.len(), BENCH_SOURCES.len(), "one row per area");
    for s in BENCH_SOURCES {
        assert!(!s.names.is_empty(), "{}", s.area);
        let mut n = s.names.to_vec();
        n.sort();
        n.dedup();
        assert_eq!(n.len(), s.names.len(), "{} lists a name twice", s.area);
    }
}

#[test]
fn decisions_never_read_live_nn() {
    for f in DECISION_FILES {
        let text = read(f);
        assert!(!text.contains("nn_live"), "{f} must not read nn_live");
        assert!(!text.contains("shift_ledger"), "{f} must not read shift_ledger");
    }
}

#[test]
fn holdout_seeds_live_in_one_place() {
    for f in [
        "crates/sandbox-core/tests/nn_scenarios.rs",
        "crates/sandbox-core/tests/action_bench.rs",
        "crates/sandbox-core/tests/effects_bench.rs",
        "crates/sandbox-core/tests/tactile_bench.rs",
    ] {
        let text = read(f);
        assert!(!text.contains("20261024"), "{f} hardcodes holdout seed 20261024; use bench::holdout_seed");
        assert!(!text.contains("20261027"), "{f} hardcodes holdout seed 20261027; use bench::holdout_seed");
        assert!(text.contains("holdout_seed("), "{f} should pull seed from bench::holdout_seed");
    }
    let body = sandbox_core::balance::Body::new(&sandbox_core::parts::BodyPlan::default(), sandbox_core::BaseKind::HumanFoot, sandbox_core::FingerCount::Five);
    let s = sandbox_core::bench::holdout_seed("NN");
    let a = sandbox_core::nn::holdout(&body, s, 8);
    let b = sandbox_core::nn::holdout(&body, s, 8);
    assert_eq!(a, b);
    assert!(a.iter().any(|x| x.phases.len() >= 2));
}

/// The cargo decision path: the decision files plus the cargo gate module, which sits outside
/// `DECISION_FILES` but decides Take, Split, Shuttle or Refuse before the pick is issued.
const CARGO_DECISION_FILE: &str = "crates/sandbox-runtime/src/cargo.rs";

/// Item-table (Truth) mass reads. Control code must not read `ItemSpec::mass_kg`
/// (`Provenance::Truth`); it may use what it sensed (Experience) and the body's ratings (Spec).
/// "mass_kg" counts every other `mass_kg` read (such as `spec.mass_kg` on a bound spec); it
/// leaves out "spec().mass_kg", counted on its own, and `body.mass_kg()`, the body's own rated
/// mass (Spec), which is allowed. The world queries plan with `kind.spec().mass_kg * amount`
/// inside the world (acts.rs fork_check, reach_ground, side_reach, push_route; world.rs
/// grasp_for, grip_capacity_for, grip_capacity_n).
/// "carried_kg(" is the load the body holds, which the world sums from the item table.
const TRUTH_MASS_NEEDLES: [&str; 10] = ["spec().mass_kg", "mass_kg", "fork_check(", "reach_ground(", "grasp_for(", "grip_capacity_for(", "grip_capacity_n(", "side_reach(", "push_route(", "carried_kg("];

const HELD_LOAD: &str = "pending decision: the load already held is summed from the item table; a reading of the load the body bears would make it Experience";

/// Today's exact counts in the non-test part of each file. A ratchet: it may only shrink.
/// The cargo decision itself and the held quest cargo read the felt load (`World::heft`,
/// `World::lift_off`), the side approach is planned with nothing felt (`side_reach_kg`) and the
/// push route with the pulse felt at touch (`push_probe`, `push_route_kg`), so they have no row.
/// What stays is the load already held: driver.rs logs it and checks for empty hands, and the
/// cargo gates weigh it.
const TRUTH_MASS_READS: &[(&str, &str, usize, &str)] = &[("crates/sandbox-runtime/src/driver.rs", "carried_kg(", 2, HELD_LOAD), ("crates/sandbox-runtime/src/cargo.rs", "carried_kg(", 1, HELD_LOAD)];

/// Calls that give the load with no touch check: `World::lift_off`, and `cargo::decide`, which
/// wraps it. Control code feels the load with `World::heft` (or the crew's `crew_lift_off`), both
/// gated by touch, and decides with `decide_felt`.
const PRE_TOUCH_LOAD_CALLS: [&str; 2] = [".lift_off(", "decide("];

/// Pre-touch load calls in the non-test `code` of file `f`.
fn pre_touch_calls(f: &str, code: &str) -> Vec<String> {
    PRE_TOUCH_LOAD_CALLS
        .iter()
        .filter_map(|c| {
            let n = count_names(code, c);
            (n > 0).then(|| format!("{f}: {n} `{c}` calls: the load is known only after touch; feel it with `.heft(` and decide with `decide_felt`"))
        })
        .collect()
}

/// Where the load is felt before the cargo decision: each file must call it in its non-test code.
const FELT_LOAD_CALLS: [(&str, &str); 3] = [("crates/sandbox-runtime/src/driver.rs", ".heft("), ("crates/sandbox-runtime/src/mldrive.rs", ".heft("), (CARGO_DECISION_FILE, ".lift_off(")];

/// The part of a file that runs outside tests: the text before its one `#[cfg(test)]`, which must
/// sit on the test module at the end of the file. A second mark, a mark on anything but a module,
/// or a top-level item after the test module (rustfmt puts those at column 0) would hide reads
/// from this guard, so such a file is refused instead of counted short.
fn non_test_code(text: &str) -> Result<&str, String> {
    const MARK: &str = "#[cfg(test)]";
    let marks = text.matches(MARK).count();
    let Some(i) = text.find(MARK) else { return Ok(text) };
    let mut rest = text[i + MARK.len()..].lines().skip_while(|l| l.trim().is_empty());
    if marks > 1 || !rest.next().is_some_and(|l| l.starts_with("mod ")) {
        return Err(format!("{marks} `{MARK}` marks: keep exactly one, on the test module, so every read stays visible"));
    }
    if let Some(l) = rest.find(|l| !l.is_empty() && !l.starts_with(char::is_whitespace) && l.trim_end() != "}" && !l.starts_with("//")) {
        return Err(format!("`{}` follows the test module: move it above `{MARK}` so the guard sees it", l.trim_end()));
    }
    Ok(&text[..i])
}

/// Occurrences of `needle` with the same identifier boundaries as `bench::names`.
fn count_names(text: &str, needle: &str) -> usize {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let open_start = needle.chars().next().is_some_and(ident);
    let open_end = needle.chars().next_back().is_some_and(ident);
    text.match_indices(needle)
        .filter(|(i, _)| {
            let before = open_start && text[..*i].chars().next_back().is_some_and(ident);
            let after = open_end && text[*i + needle.len()..].chars().next().is_some_and(ident);
            !before && !after
        })
        .count()
}

/// Every Truth-mass needle with a count above 0 in the non-test part of `text`.
fn truth_mass_reads(text: &str) -> Result<Vec<(&'static str, usize)>, String> {
    let code = non_test_code(text)?;
    Ok(TRUTH_MASS_NEEDLES
        .iter()
        .map(|&n| {
            let c = match n {
                "mass_kg" => count_names(code, "mass_kg").saturating_sub(count_names(code, "spec().mass_kg") + count_names(code, "body.mass_kg()")),
                _ => count_names(code, n),
            };
            (n, c)
        })
        .filter(|(_, c)| *c > 0)
        .collect())
}

/// Differences between what the files read and what the table records. A refused file is
/// reported once and its rows are not judged, since its counts are unknown.
fn truth_mass_drift(files: &[(&str, String)], table: &[(&str, &str, usize, &str)]) -> Vec<String> {
    let mut out = Vec::new();
    let mut refused = Vec::new();
    let mut found: Vec<(&str, &str, usize)> = Vec::new();
    for (f, text) in files {
        match truth_mass_reads(text) {
            Ok(reads) => found.extend(reads.into_iter().map(|(n, c)| (*f, n, c))),
            Err(why) => {
                out.push(format!("{f}: refused: {why}"));
                refused.push(*f);
            }
        }
    }
    for (f, n, want, why) in table {
        if refused.contains(f) {
            continue;
        }
        let got = found.iter().find(|(ff, nn, _)| ff == f && nn == n).map_or(0, |x| x.2);
        if got > *want {
            out.push(format!("{f}: {got} `{n}` reads, {want} recorded: a new item-table (Truth) mass read was added; sense the load instead ({why})"));
        } else if got < *want {
            out.push(format!("{f}: {got} `{n}` reads, {want} recorded: a Truth read was removed; shrink TRUTH_MASS_READS to {got}"));
        }
    }
    for (f, n, got) in &found {
        if !table.iter().any(|(tf, tn, _, _)| tf == f && tn == n) {
            out.push(format!("{f}: {got} `{n}` reads, none recorded: a new item-table (Truth) mass read was added outside TRUTH_MASS_READS"));
        }
    }
    out
}

#[test]
fn cargo_decisions_never_add_a_truth_mass_read() {
    let paths: Vec<&str> = DECISION_FILES.iter().copied().chain([CARGO_DECISION_FILE]).collect();
    let files: Vec<(&str, String)> = paths.iter().map(|f| (*f, read(f))).collect();

    for (i, (f, n, c, why)) in TRUTH_MASS_READS.iter().enumerate() {
        assert!(paths.contains(f), "{f} is not on the cargo decision path");
        assert!(TRUTH_MASS_NEEDLES.contains(n), "`{n}` is not a Truth-mass needle");
        assert!(*c > 0, "{f} `{n}`: a zero count is a removed read; drop the row");
        assert!(why.starts_with("pending decision: "), "{f} `{n}` must name the pending decision");
        assert!(!TRUTH_MASS_READS[..i].iter().any(|(ff, nn, _, _)| ff == f && nn == n), "{f} `{n}` is listed twice");
    }

    // Self-check on synthetic input: the guard must be able to fail.
    let driver = "crates/sandbox-runtime/src/driver.rs";
    let real = &files.iter().find(|(f, _)| *f == driver).expect("driver.rs is a decision file").1;
    let added = vec![(driver, format!("let kg = item.spec().mass_kg;\n{real}"))];
    let table: Vec<_> = TRUTH_MASS_READS.iter().copied().filter(|r| r.0 == driver).collect();
    let drift = truth_mass_drift(&added, &table);
    assert!(drift.len() == 1 && drift[0].contains("`spec().mass_kg`") && drift[0].contains("was added"), "the guard misses an extra spec().mass_kg read: {drift:?}");
    let in_tests = vec![("x.rs", "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() { let kg = item.spec().mass_kg; }\n}\n".to_string())];
    let drift = truth_mass_drift(&in_tests, &[]);
    assert!(drift.is_empty(), "a read inside the test module must not count: {drift:?}");
    let early = vec![(driver, format!("#[cfg(test)]\nfn helper() {{}}\n{real}"))];
    let drift = truth_mass_drift(&early, &table);
    assert!(drift.len() == 1 && drift[0].contains("refused") && !drift[0].contains("shrink"), "an early #[cfg(test)] must refuse the file, not shrink its counts: {drift:?}");
    let after = vec![("x.rs", "fn a() {}\n#[cfg(test)]\nmod tests {\n}\nfn after() { let kg = item.spec().mass_kg; }\n".to_string())];
    let drift = truth_mass_drift(&after, &[]);
    assert!(drift.len() == 1 && drift[0].contains("follows the test module"), "code after the test module must refuse the file: {drift:?}");
    let bound = vec![("x.rs", "let spec = kind.spec();\nlet kg = spec.mass_kg * amount + body.mass_kg();\nlet f = w.fork_check(kind, 1.0);\nlet g = w.grasp_for_kg(kind, 1.0, kg);\n".to_string())];
    let drift = truth_mass_drift(&bound, &[]);
    assert!(drift.len() == 2 && drift.iter().any(|m| m.contains("`mass_kg`")) && drift.iter().any(|m| m.contains("`fork_check(`")), "unlisted reads must be reported, body.mass_kg() and grasp_for_kg( must not: {drift:?}");
    let removed = vec![("x.rs", "let fit = w.heft(&d);\n".to_string())];
    let drift = truth_mass_drift(&removed, &[("x.rs", "fork_check(", 1, "pending decision: synthetic")]);
    assert!(drift.len() == 1 && drift[0].contains("shrink TRUTH_MASS_READS"), "a removed read must ask the list to shrink: {drift:?}");

    let planted = format!("let dec = cargo::decide(&self.world, &d, &ctx);\n{real}");
    let early_call = pre_touch_calls(driver, non_test_code(&planted).expect("driver.rs keeps one test module"));
    assert!(early_call.len() == 1 && early_call[0].contains("`decide(`"), "the guard misses a pre-touch decision: {early_call:?}");
    let peek = pre_touch_calls(driver, "let h = self.world.lift_off(&d);\nlet fair = self.world.heft(&d);\nlet dec = cargo::decide_felt(&self.world, &d, &ctx, &f);\n");
    assert!(peek.len() == 1 && peek[0].contains("`.lift_off(`"), "only the untouched lift is a pre-touch call: {peek:?}");

    let drift = truth_mass_drift(&files, TRUTH_MASS_READS);
    assert!(drift.is_empty(), "{}", drift.join("\n"));
    for (f, text) in files.iter().filter(|(f, _)| *f != CARGO_DECISION_FILE) {
        let early = pre_touch_calls(f, non_test_code(text).unwrap_or_else(|why| panic!("{f}: {why}")));
        assert!(early.is_empty(), "{}", early.join("\n"));
    }
    for (f, call) in FELT_LOAD_CALLS {
        let text = &files.iter().find(|(ff, _)| *ff == f).unwrap_or_else(|| panic!("{f} is on the cargo decision path")).1;
        let code = non_test_code(text).unwrap_or_else(|why| panic!("{f}: {why}"));
        assert!(code.contains(call), "{f} must feel the load with `{call}` before its cargo decision");
    }
    println!("[SRC] 화물 결정 경로 {}개 파일 · 정답 질량 읽기 {}곳 (기록과 같음)", files.len(), TRUTH_MASS_READS.iter().map(|r| r.2).sum::<usize>());
}

/// The crew dispatcher: it plans sub-workers' picks and the batches they take before touch, so it
/// sits on the decision path although it is not in `DECISION_FILES`.
const CREW_DISPATCH_FILE: &str = "crates/sandbox-runtime/src/crew.rs";

/// The load the crew dispatcher reads from the item table today: what a worker already holds, in
/// the room check and in the status it reports. A ratchet: it may only shrink.
const CREW_TRUTH_READS: &[(&str, &str, usize, &str)] = &[(CREW_DISPATCH_FILE, "carried_kg(", 2, HELD_LOAD)];

/// What the crew dispatcher in `text` does that it must not: a Truth-mass read beyond `table`, a
/// pre-touch load call, the world's room check (which weighs the item table), no use of the crew's
/// felt load, or a pick arm that does not feel the load it takes (one `self.crew_heft(` in each
/// of the two).
fn crew_dispatch_drift(text: &str, table: &[(&str, &str, usize, &str)]) -> Vec<String> {
    let mut out = truth_mass_drift(&[(CREW_DISPATCH_FILE, text.to_string())], table);
    let code = match non_test_code(text) {
        Ok(code) => code,
        Err(_) => return out,
    };
    out.extend(pre_touch_calls(CREW_DISPATCH_FILE, code));
    let room = count_names(code, "room_for(");
    if room > 0 {
        out.push(format!("{CREW_DISPATCH_FILE}: {room} `room_for(` calls: it weighs the item table; plan with the felt load and the rated capacity"));
    }
    for needle in [".crew_lift_off(", "felt_unit_kg"] {
        if !code.contains(needle) {
            out.push(format!("{CREW_DISPATCH_FILE}: no `{needle}`: the crew must plan with what it felt at lift-off"));
        }
    }
    let hefts = count_names(code, "self.crew_heft(");
    if hefts != 2 {
        out.push(format!("{CREW_DISPATCH_FILE}: {hefts} `self.crew_heft(` calls: each of the two pick arms must feel the load it takes"));
    }
    out
}

#[test]
fn crew_dispatch_never_reads_the_item_table_mass() {
    let text = read(CREW_DISPATCH_FILE);
    let base = crew_dispatch_drift(&text, CREW_TRUTH_READS);

    // Self-checks on the file with one planted change each: the guard must be able to fail.
    let room = crew_dispatch_drift(&format!("let r = w.room_for(item);\n{text}"), CREW_TRUTH_READS);
    assert!(room.iter().any(|m| m.contains("`room_for(`")), "the guard misses a room_for( call: {room:?}");
    let spec = crew_dispatch_drift(&format!("let k = item.spec().mass_kg;\n{text}"), CREW_TRUTH_READS);
    let rows: Vec<&String> = spec.iter().filter(|m| m.contains("`spec().mass_kg`")).collect();
    assert!(rows.len() == 1 && rows[0].contains("was added"), "the guard misses a spec().mass_kg read: {spec:?}");
    let unfelt = crew_dispatch_drift(&text.replacen("self.crew_heft(", "self.crew_skip(", 1), CREW_TRUTH_READS);
    assert!(unfelt.iter().any(|m| m.contains("`self.crew_heft(`")), "the guard misses a pick arm that does not feel its load: {unfelt:?}");
    let peek = crew_dispatch_drift(&format!("let h = w.lift_off(&d);\n{text}"), CREW_TRUTH_READS);
    assert!(peek.iter().any(|m| m.contains("`.lift_off(`")), "the guard misses a pre-touch lift: {peek:?}");
    let held = crew_dispatch_drift(&format!("let kg = w.carried_kg();\n{text}"), CREW_TRUTH_READS);
    assert!(held.iter().any(|m| m.contains("`carried_kg(`") && m.contains("was added")), "the guard misses a new held-load read: {held:?}");
    let clean = "fn a() { self.crew_heft(1, 2); }\nfn b() { self.crew_heft(1, 3); }\nfn c() { w.crew_lift_off(1, d); felt_unit_kg; }\n#[cfg(test)]\nmod tests {\n    fn t() { w.room_for(item); item.spec().mass_kg; w.lift_off(&d); }\n}\n";
    let in_tests = crew_dispatch_drift(clean, &[]);
    assert!(in_tests.is_empty(), "reads inside the test module must not count: {in_tests:?}");

    assert!(base.is_empty(), "{}", base.join("\n"));
    println!("[SRC] 작업자 배차: 정답 질량 읽기 0곳 · 들어 올린 무게로 계획");
}

/// The grasp act. The world passes the item's true mass in `GraspInput::mass_kg` as the plant (the
/// physics of the item in the hand); the grasp controller reads it only at these places, each a
/// decision still pending or the plant itself. A ratchet: it may only shrink.
const GRASP_FILE: &str = "crates/sandbox-core/src/act/grasp.rs";
const GRASP_TRUTH_READS: &[(&str, usize, &str)] = &[
    ("TopHands::of(&pads.closed, inp.mass_kg", 1, "pending decision: hand count before touch; the documents give TopHands but not how to apply it without a load"),
    ("ReachGoal::ground_object(inp.size_m[1], inp.mass_kg", 1, "pending decision: the documents put the APA realignment after the lift-off estimate; re-plan the loaded posture from the felt load in its own item"),
    ("lift_plan(body, &plan, &stand, &hold, two_arms, inp.cargo_kg, if two_arms { 0.5 * inp.mass_kg } else { inp.mass_kg }, inp.mass_kg,", 3, "pending decision: the forecast metrics lift_s, p_success and rise_s still know the weight"),
    ("Plant::new(inp.mass_kg", 1, "plant: the physics keeps the true mass"),
];

/// Reads of `Plant` inside `grasp`: the item's true mass and weight acting on the hand (the load,
/// the rise, forces, impacts, loaded kinematics) and the evaluation of runs that failed before
/// lift-off. A ratchet on the count: the controller's commands after lift-off use the felt load,
/// so a new `plant.` read is the controller reading the truth again until a review shows it is
/// physics. Only then is the count raised.
const GRASP_PLANT_READS: usize = 17;

/// The body of `grasp` in `text`: from its signature to the first closing brace at column 0.
fn grasp_body(text: &str) -> Option<&str> {
    let start = text.find("pub fn grasp(inp: &GraspInput) -> ActRollout {")?;
    let rest = &text[start..];
    let end = ["\n}\r\n", "\n}\n"].iter().filter_map(|m| rest.find(m)).min()?;
    Some(&rest[..end + 2])
}

/// What the grasp body in `text` reads of the item mass beyond `GRASP_TRUTH_READS`, or fewer.
fn grasp_truth_drift(text: &str) -> Vec<String> {
    let Some(body) = grasp_body(text) else { return vec![format!("{GRASP_FILE}: no `pub fn grasp`")] };
    let mut out = Vec::new();
    for (snippet, count, why) in GRASP_TRUTH_READS {
        let n = body.matches(snippet).count();
        if n != 1 {
            out.push(format!("{GRASP_FILE}: `{snippet}` occurs {n} times in grasp, want exactly 1 ({why})"));
        }
        let own = count_names(snippet, "inp.mass_kg");
        if own != *count {
            out.push(format!("{GRASP_FILE}: `{snippet}` holds {own} `inp.mass_kg` reads, {count} recorded"));
        }
    }
    let got = count_names(body, "inp.mass_kg");
    let want: usize = GRASP_TRUTH_READS.iter().map(|r| r.1).sum();
    if got != want {
        out.push(format!("{GRASP_FILE}: {got} `inp.mass_kg` reads in grasp, {want} recorded: the controller must use what it felt, the plant reads `Plant`"));
    }
    let plant = count_names(body, "plant.");
    if plant != GRASP_PLANT_READS {
        out.push(format!("{GRASP_FILE}: {plant} `plant.` reads in grasp, {GRASP_PLANT_READS} recorded: commands after lift-off use the felt load; review the change before recording it"));
    }
    out
}

#[test]
fn the_grasp_rollout_reads_the_item_mass_only_where_listed() {
    for (snippet, _, why) in GRASP_TRUTH_READS {
        assert!(why.starts_with("pending decision: ") || why.starts_with("plant: "), "`{snippet}`: {why}");
    }
    let text = read(GRASP_FILE);
    let body = grasp_body(&text).expect("grasp.rs has `pub fn grasp`");
    assert!(body.contains("ActRollout { kind: ActKind::Grasp") && !body.contains("fn look_up("), "the body ends at the end of grasp");

    // Self-checks with one planted change each: the guard must be able to fail.
    let sig = "pub fn grasp(inp: &GraspInput) -> ActRollout {";
    let added = grasp_truth_drift(&text.replacen(sig, &format!("{sig}\n    let x = inp.mass_kg;"), 1));
    assert!(added.iter().any(|m| m.contains("reads in grasp")), "the guard misses a new read: {added:?}");
    let removed = grasp_truth_drift(&text.replacen("Plant::new(inp.mass_kg", "Plant::new(felt_kg", 1));
    assert!(removed.iter().any(|m| m.contains("occurs 0 times")), "a removed read must ask the list to shrink: {removed:?}");
    let peek = grasp_truth_drift(&text.replacen(sig, &format!("{sig}\n    let ahead = plant.per_hand_kg;"), 1));
    assert!(peek.iter().any(|m| m.contains("`plant.` reads")), "the guard misses a controller reading the plant: {peek:?}");

    let base = grasp_truth_drift(&text);
    assert!(base.is_empty(), "{}", base.join("\n"));
    println!("[SRC] 집기 동작: 정답 질량 읽기 {}곳 (기록과 같음)", GRASP_TRUTH_READS.iter().map(|r| r.1).sum::<usize>());
}
