#!/usr/bin/env python3
"""Contract validator & test runner for louis-vision/contracts/vision_nn_distill_v1.json.

Verifies:
1. Zero sealed holdout seed literal leakage and strict diagnostic seed (20260501).
2. Disjoint scenario IDs across louis-vision and sibling premium-discount manifests.
3. Full coverage across 6 UI surfaces, 5 meta-domains, DOM-01..18, and CN4 gates 0..11.
4. Fixed wire-byte invariants and 64-aligned VocabPlan / student head parameter counts.
5. Owner file existence and owning test presence (check_course_nn_guard_v1.py convention).
6. Optional execution (--run-tests) of all owning Rust and Python test suites.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

SEALED_SEED_TOKENS = ("2026" + "1126", "2026_" + "1126")

REQUIRED_SURFACES = {
    "shared_router",
    "louis_pill_vault",
    "louis_docs_studio",
    "louis_field_3d",
    "vision_sim_sandbox",
    "vision_xr_stage",
}
REQUIRED_META_DOMAINS = {
    "web_document",
    "non_dom_canvas",
    "desktop_uia",
    "pixel_embodied",
    "accessibility_privacy",
}
REQUIRED_DOM_PACKS = {f"DOM-{i:02d}" for i in range(1, 19)}
REQUIRED_CN4_GATES = set(range(12))
EXPECTED_WIRE_BYTES = {
    "q8_block": 36,
    "q8m1_256d": 288,
    "q8m1_384d": 432,
    "q8m1_768d": 864,
    "skellam_secagg_packet": 124,
    "stratified_team_descriptor": 944,
    "meta_team_baton_carry": 2368,
    "orthogonal_role_adapter_bank": 34816,
}


def collect_existing_ids(lv_root: Path, pd_root: Path | None) -> dict[str, set[str]]:
    buckets: dict[str, set[str]] = {}
    for root in filter(None, [lv_root, pd_root]):
        contracts_dir = root / "contracts"
        if not contracts_dir.is_dir():
            continue
        for jf in sorted(contracts_dir.glob("*.json")):
            if jf.name == "vision_nn_distill_v1.json":
                continue
            try:
                doc = json.loads(jf.read_text(encoding="utf-8"))
            except Exception:
                continue
            cases = doc.get("cases", doc.get("scenarios", []))
            if not isinstance(cases, list):
                continue
            ids = {
                c["id"]
                for c in cases
                if isinstance(c, dict) and "id" in c
            }
            if ids:
                buckets[f"{root.name}/{jf.name}"] = ids
    return buckets


def verify_owners(doc: dict, lv_root: Path, pd_root: Path | None) -> None:
    for c in doc["cases"]:
        for owner in c["owners"]:
            repo = owner["repo"]
            if repo == "louis-vision":
                root = lv_root
            elif repo == "premium-discount":
                if pd_root is None or not pd_root.is_dir():
                    raise SystemExit(f"[FAIL] --pd-root required to verify owner files for {c['id']}")
                root = pd_root
            else:
                raise SystemExit(f"[FAIL] Unknown owner repo: {repo}")
            path = root / owner["path"]
            if not path.is_file():
                raise SystemExit(f"[FAIL] Missing owner file for {c['id']}: {path}")
            source = path.read_text(encoding="utf-8")
            keyword = "def" if owner["path"].endswith(".py") else "fn"
            if not re.search(rf"\b{keyword}\s+{re.escape(owner['test'])}\s*\(", source):
                raise SystemExit(f"[FAIL] Owner test not found for {c['id']}: {owner['test']} in {path}")


def validate_manifest(contract_path: Path, pd_root: Path | None) -> dict:
    raw = contract_path.read_text(encoding="utf-8")
    for tok in SEALED_SEED_TOKENS:
        if tok in raw:
            raise SystemExit(f"[FAIL] Sealed holdout seed token leaked in {contract_path}")

    doc = json.loads(raw)
    params = doc.get("params", {})
    if params.get("diag_seed") != 20260501:
        raise SystemExit("[FAIL] diag_seed must be exactly 20260501")
    if params.get("holdout_policy") != "sealed_external_release_only":
        raise SystemExit("[FAIL] holdout_policy must be 'sealed_external_release_only'")
    if params.get("wire_bytes") != EXPECTED_WIRE_BYTES:
        raise SystemExit(f"[FAIL] wire_bytes mismatch: {params.get('wire_bytes')}")
    if params.get("mcdh_params") != 5916672 or params.get("mcth_params") != 2777088:
        raise SystemExit("[FAIL] MCDH/MCTH manifest parameter count mismatch")
    if params.get("vocab_plan_size", 0) <= 0 or params["vocab_plan_size"] % 64 != 0:
        raise SystemExit("[FAIL] vocab_plan_size must be a positive multiple of 64")

    cases = doc.get("cases", [])
    chain = doc.get("chain", [])
    case_ids = [c["id"] for c in cases]
    if chain != case_ids or len(set(case_ids)) != 18:
        raise SystemExit("[FAIL] chain must match the 18 unique ordered LV-VNN cases")

    lv_root = contract_path.resolve().parent.parent
    existing_buckets = collect_existing_ids(lv_root, pd_root)
    my_set = set(case_ids)
    for src_name, other_ids in existing_buckets.items():
        overlap = my_set & other_ids
        if overlap:
            raise SystemExit(f"[FAIL] ID collision with {src_name}: {sorted(overlap)}")

    surfaces, meta_domains, doms, gates = set(), set(), set(), set()
    for c in cases:
        if not c["id"].startswith("LV-VNN-"):
            raise SystemExit(f"[FAIL] Invalid ID prefix: {c['id']}")
        surfaces.add(c["surface"])
        meta_domains.add(c["meta_domain"])
        doms.update(c["domain_packs"])
        gates.update(c["cn4_gate_indices"])
        if not c.get("owners"):
            raise SystemExit(f"[FAIL] Case {c['id']} has no owning tests")

    if surfaces != REQUIRED_SURFACES:
        raise SystemExit(f"[FAIL] Missing UI surfaces: {REQUIRED_SURFACES - surfaces}")
    if meta_domains != REQUIRED_META_DOMAINS:
        raise SystemExit(f"[FAIL] Missing meta-domains: {REQUIRED_META_DOMAINS - meta_domains}")
    if doms != REQUIRED_DOM_PACKS:
        raise SystemExit(f"[FAIL] Missing enterprise DOM packs: {REQUIRED_DOM_PACKS - doms}")
    if gates != REQUIRED_CN4_GATES:
        raise SystemExit(f"[FAIL] Missing CN4 gate indices: {REQUIRED_CN4_GATES - gates}")

    verify_owners(doc, lv_root, pd_root)
    return doc


def run_owning_tests(doc: dict, lv_root: Path, pd_root: Path | None) -> None:
    executed: set[tuple[str, str, str]] = set()
    for c in doc["cases"]:
        for owner in c["owners"]:
            repo = owner["repo"]
            test_name = owner["test"]
            rel_path = owner["path"]
            key = (repo, owner["crate"], test_name)
            if key in executed:
                continue
            executed.add(key)
            if rel_path.endswith(".py"):
                cmd = [sys.executable, str(lv_root / rel_path), "--filter", test_name]
                cwd = lv_root
            elif repo == "louis-vision":
                cmd = ["cargo", "test", "-p", owner["crate"], test_name, "--lib"]
                cwd = lv_root
            elif repo == "premium-discount":
                if pd_root is None or not pd_root.is_dir():
                    raise SystemExit("[FAIL] --pd-root required to run premium-discount bridge tests")
                manifest = pd_root / "apps" / "Cargo.toml"
                cmd = [
                    "cargo", "test", "--manifest-path", str(manifest),
                    "-p", owner["crate"], test_name, "--lib",
                ]
                cwd = pd_root
            else:
                raise SystemExit(f"[FAIL] Unknown owner repo: {repo}")
            print(f"[RUN {c['id']}] {' '.join(cmd)}", flush=True)
            res = subprocess.run(cmd, cwd=cwd, check=False)
            if res.returncode != 0:
                raise SystemExit(f"[FAIL] Owning test failed for {c['id']}: {' '.join(cmd)}")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument(
        "--contract",
        type=Path,
        default=Path(__file__).resolve().parent / "vision_nn_distill_v1.json",
    )
    ap.add_argument(
        "--pd-root",
        type=Path,
        default=Path(__file__).resolve().parents[2] / "premium-discount",
    )
    ap.add_argument("--run-tests", action="store_true")
    args = ap.parse_args()

    pd_root = args.pd_root if args.pd_root.is_dir() else None
    doc = validate_manifest(args.contract, pd_root)
    print(f"[PASS] {doc['contract']}: 18 cases, 6 surfaces, 5 meta-domains, DOM-01..18, CN4 0..11 verified.")
    if args.run_tests:
        run_owning_tests(doc, args.contract.resolve().parent.parent, pd_root)
        print("[PASS] All owning Rust & Python closed-loop tests passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())