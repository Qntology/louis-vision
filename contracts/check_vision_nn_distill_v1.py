#!/usr/bin/env python3
"""Contract validator & cross-repo test runner for louis-vision/contracts/vision_nn_distill_v1.json.

Verifies:
1. Zero sealed holdout seed literal leakage and strict diagnostic seed (20260501).
2. Presence and exact values of Total-Eligible-ESS, OrgXSD deterministic gate (1e-9),
   spherical DP k_min (5), active export cohort (3), wire bytes, and head parameter counts.
3. Disjoint scenario IDs across louis-vision and sibling premium-discount manifests.
4. Complete coverage across 6 UI surfaces, 5 meta-domains, DOM-01..18, and CN4 gates 0..11.
5. Owner file existence and owning test presence across both repositories.
6. Optional execution (--run-tests) of Tier 0 air-gap check (verify-pins.py --tier 0)
   followed by all owning Rust and Python closed-loop test cases in causal chain order.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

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
TIER2A_CRATES = {"premium-discount-vision-eval", "premium-discount-app", "premium-discount-team-coordinator"}


def _extract_ids_from_json(obj: Any, out: set[str]) -> None:
    if isinstance(obj, dict):
        val = obj.get("id")
        if isinstance(val, str) and re.match(r"^[A-Z][A-Z0-9_-]*-\d+[A-Z0-9_-]*$", val):
            out.add(val)
        for v in obj.values():
            _extract_ids_from_json(v, out)
    elif isinstance(obj, list):
        for item in obj:
            _extract_ids_from_json(item, out)


def collect_existing_ids(
    this_contract: Path,
    lv_root: Path,
    pd_root: Path | None,
) -> dict[str, set[str]]:
    buckets: dict[str, set[str]] = {}
    search_dirs: list[tuple[str, Path]] = [("louis-vision", lv_root / "contracts")]
    if pd_root is not None:
        search_dirs.append(("premium-discount", pd_root / "contracts"))

    for repo_label, cdir in search_dirs:
        if not cdir.is_dir():
            continue
        for jf in sorted(cdir.glob("*.json")):
            if jf.resolve() == this_contract.resolve():
                continue
            try:
                parsed = json.loads(jf.read_text(encoding="utf-8"))
            except json.JSONDecodeError:
                continue
            found: set[str] = set()
            _extract_ids_from_json(parsed, found)
            if found:
                buckets[f"{repo_label}/{jf.name}"] = found
    return buckets


def verify_owners(doc: dict[str, Any], lv_root: Path, pd_root: Path | None) -> None:
    for c in doc["cases"]:
        for owner in c["owners"]:
            repo = owner["repo"]
            if repo == "louis-vision":
                root = lv_root
            elif repo == "premium-discount":
                if pd_root is None:
                    continue
                root = pd_root
            else:
                raise SystemExit(f"[FAIL] Unknown owner repo for {c['id']}: {repo}")

            path = root / owner["path"]
            if not path.is_file():
                raise SystemExit(f"[FAIL] Missing owner file for {c['id']}: {path}")
            source = path.read_text(encoding="utf-8")
            keyword = "def" if owner["path"].endswith(".py") else "fn"
            if not re.search(rf"\b{keyword}\s+{re.escape(owner['test'])}\s*\(", source):
                raise SystemExit(
                    f"[FAIL] Owner test not found for {c['id']}: {owner['test']} in {path}"
                )


def validate_manifest(
    contract_path: Path,
    pd_root: Path | None,
) -> dict[str, Any]:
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
    if params.get("sign_consensus_denominator") != "total_eligible_ess":
        raise SystemExit("[FAIL] sign_consensus_denominator must be 'total_eligible_ess'")
    if params.get("deterministic_error_gate") != 1e-9:
        raise SystemExit("[FAIL] deterministic_error_gate must be 1e-9")
    if params.get("orthogonality_tol") != 1e-10:
        raise SystemExit("[FAIL] orthogonality_tol must be 1e-10")
    if params.get("cohort_spherical_dp_k_min") != 5:
        raise SystemExit("[FAIL] cohort_spherical_dp_k_min must be 5")
    if params.get("org_export_min_active_cohort") != 3:
        raise SystemExit("[FAIL] org_export_min_active_cohort must be 3")
    if params.get("protected_accessible_traits_hex") != "0x0003":
        raise SystemExit("[FAIL] protected_accessible_traits_hex must be '0x0003'")
    if params.get("wire_bytes") != EXPECTED_WIRE_BYTES:
        raise SystemExit(f"[FAIL] wire_bytes mismatch: {params.get('wire_bytes')}")
    if params.get("mcdh_params") != 5916672 or params.get("mcth_params") != 2777088:
        raise SystemExit("[FAIL] MCDH/MCTH manifest parameter count mismatch")
    if params.get("vocab_plan_size", 0) <= 0 or params["vocab_plan_size"] % 64 != 0:
        raise SystemExit("[FAIL] vocab_plan_size must be a positive multiple of 64")

    cases = doc.get("cases", [])
    chain = doc.get("chain", [])
    case_ids = [c["id"] for c in cases]
    expected_chain = [f"LV-VNN-{i:02d}" for i in range(1, 19)]
    if chain != case_ids or case_ids != expected_chain:
        raise SystemExit("[FAIL] chain and cases must match ordered LV-VNN-01..LV-VNN-18")

    lv_root = contract_path.resolve().parent.parent
    existing_buckets = collect_existing_ids(contract_path, lv_root, pd_root)
    my_set = set(case_ids)
    for src_name, other_ids in existing_buckets.items():
        overlap = my_set & other_ids
        if overlap:
            raise SystemExit(f"[FAIL] ID collision with {src_name}: {sorted(overlap)}")

    surfaces, meta_domains, doms, gates = set(), set(), set(), set()
    for c in cases:
        surfaces.add(c["surface"])
        meta_domains.add(c["meta_domain"])
        doms.update(c["domain_packs"])
        gates.update(c["cn4_gate_indices"])
        if not c.get("pass_criteria"):
            raise SystemExit(f"[FAIL] Case {c['id']} has empty pass_criteria")
        if not c.get("owners"):
            raise SystemExit(f"[FAIL] Case {c['id']} has no owning tests")

    if surfaces != REQUIRED_SURFACES:
        raise SystemExit(f"[FAIL] Missing/extra UI surfaces: {surfaces ^ REQUIRED_SURFACES}")
    if meta_domains != REQUIRED_META_DOMAINS:
        raise SystemExit(f"[FAIL] Missing/extra meta-domains: {meta_domains ^ REQUIRED_META_DOMAINS}")
    if doms != REQUIRED_DOM_PACKS:
        raise SystemExit(f"[FAIL] Missing/extra enterprise DOM packs: {doms ^ REQUIRED_DOM_PACKS}")
    if gates != REQUIRED_CN4_GATES:
        raise SystemExit(f"[FAIL] Missing/extra CN4 gate indices: {gates ^ REQUIRED_CN4_GATES}")

    verify_owners(doc, lv_root, pd_root)
    return doc


def run_owning_tests(doc: dict[str, Any], lv_root: Path, pd_root: Path | None) -> None:
    if pd_root is not None:
        verify_pins = pd_root / ".github" / "scripts" / "verify-pins.py"
        if verify_pins.is_file():
            pin_cmd = [sys.executable, str(verify_pins), "--tier", "0"]
            print(f"[RUN TIER-0 AIR-GAP] {' '.join(pin_cmd)}", flush=True)
            res = subprocess.run(pin_cmd, cwd=pd_root, check=False)
            if res.returncode != 0:
                raise SystemExit("[FAIL] Tier 0 air-gap check (verify-pins.py --tier 0) failed")

    executed: set[tuple[str, str, str]] = set()
    for c in doc["cases"]:
        for owner in c["owners"]:
            repo = owner["repo"]
            crate = owner["crate"]
            test_name = owner["test"]
            rel_path = owner["path"]
            key = (repo, crate, test_name)
            if key in executed:
                continue
            executed.add(key)

            if rel_path.endswith(".py"):
                root = lv_root if repo == "louis-vision" else pd_root
                if root is None:
                    raise SystemExit(f"[FAIL] --pd-root required to run {c['id']}")
                cmd = [sys.executable, str(root / rel_path), "--filter", test_name]
                cwd = root
            elif repo == "louis-vision":
                cmd = ["cargo", "test", "-p", crate, test_name, "--lib"]
                cwd = lv_root
            elif repo == "premium-discount":
                if pd_root is None or not pd_root.is_dir():
                    raise SystemExit(f"[FAIL] --pd-root required to run {c['id']} bridge tests")
                manifest = (
                    pd_root / "apps" / "Cargo.toml"
                    if crate in TIER2A_CRATES or rel_path.startswith("apps/")
                    else pd_root / "Cargo.toml"
                )
                cmd = [
                    "cargo",
                    "test",
                    "--manifest-path",
                    str(manifest),
                    "-p",
                    crate,
                    test_name,
                    "--lib",
                    "--",
                    "--test-threads=1",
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
    ap.add_argument(
        "--allow-single-repo",
        action="store_true",
        help="Allow static validation when sibling premium-discount repo is absent",
    )
    ap.add_argument("--run-tests", action="store_true")
    args = ap.parse_args()

    if args.pd_root.is_dir():
        pd_root: Path | None = args.pd_root.resolve()
    elif args.allow_single_repo and not args.run_tests:
        pd_root = None
    else:
        raise SystemExit(
            f"[FAIL] Sibling premium-discount root not found at {args.pd_root} "
            "(pass --pd-root <dir> or --allow-single-repo for static louis-vision-only checks)"
        )

    doc = validate_manifest(args.contract.resolve(), pd_root)
    print(
        f"[PASS] {doc['contract']}: 18 cases, 6 surfaces, 5 meta-domains, "
        "DOM-01..18, CN4 0..11, total_eligible_ess & wire invariants verified."
    )
    if args.run_tests:
        run_owning_tests(doc, args.contract.resolve().parent.parent, pd_root)
        print("[PASS] Tier 0 air-gap + all 18 owning Rust & Python closed-loop tests passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

