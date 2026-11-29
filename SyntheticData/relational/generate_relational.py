"""
생성기: 세계 → 문서 파일 · 정답 · 질의 · 목록 (louis-vision 업무 문서 N:N)
=====================================================================

  python generate_relational.py                       diag 세계(시드 20260501) 생성 → SyntheticData/diag/
  python generate_relational.py --check               다시 만들어 저장된 파일과 바이트 비교 (같으면 '같음')
  python generate_relational.py --split holdout --release-seal
                                                      봉인 세계(시드 20261126) → SyntheticData/holdout/
                                                      Session 6 의 단 한 번만(Rule 7). 개발 중에는 만들지도 돌리지도 않습니다.

출력 (split 폴더마다):
  docs/<회사>/<doc_id>.<확장자>   실제 서식 파일 196건 (회사 4 × 49)
  records.jsonl                   문서마다 정답: 보인 필드의 정규 값 · 필수 필드(lv-domain 21개 이름) · 연결 · 형식 · 배치
  queries.jsonl                   N:N 질의 336건 = 틀 14 × (diag 회사 + check 회사) × 12개 언어
  manifest.jsonl                  문서 목록: 경로 · 확장자 · 크기 · sha256
  entities.json                   회사별 세계 요약 (현장 · 작업자 · 계약 · 발주 · 채무자 · 제품)

PDF 는 reportlab 과 Windows 글꼴(맑은 고딕 · Yu Gothic · Arial)을 씁니다.
"""
import argparse
import filecmp
import hashlib
import json
import shutil
import sys
import tempfile
from pathlib import Path

import lang as Lg
import queries as Q
import render as R
import world as W

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SEEDS = {"diag": 20260501, "holdout": 20261126}


def jsonl(path: Path, rows) -> None:
    path.write_text("".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in rows), encoding="utf-8")


def generate(out: Path, split: str) -> dict:
    seed = SEEDS[split]
    if out.exists():
        shutil.rmtree(out)
    (out / "docs").mkdir(parents=True)
    worlds = [W.build_world(c, seed) for c in Lg.COMPANIES]
    records, manifest = [], []
    for ci, (company, world) in enumerate(zip(Lg.COMPANIES, worlds)):
        d = out / "docs" / company["key"]
        d.mkdir(parents=True)
        for rec in world["docs"]:
            ext, data, layout = R.render(rec, company, ci)
            path = d / f"{rec['doc_id']}.{ext}"
            path.write_bytes(data)
            rel = path.relative_to(out).as_posix()
            records.append({**R.truth(rec, ext, layout), "path": rel})
            manifest.append({"doc_id": rec["doc_id"], "path": rel, "ext": ext, "bytes": len(data),
                             "sha256": hashlib.sha256(data).hexdigest(), "company": company["key"], "data_lang": company["lang"],
                             "doc_type": rec["doc_type"], "pack": rec["pack"], "layout": layout})
    qs = Q.build(worlds)
    Q.validate(qs)
    jsonl(out / "records.jsonl", records)
    jsonl(out / "manifest.jsonl", manifest)
    jsonl(out / "queries.jsonl", qs)
    entities = {w["company"]["key"]: {
        "lang": w["company"]["lang"], "name": w["company"]["name"], "sites": w["sites"],
        "workers": [{"name": x["name"], "site_id": x["site"]["site_id"]} for x in w["workers"]],
        "contracts": [c["number"] for c in w["contracts"]], "pos": [p["number"] for p in w["pos"]],
        "invoices": [i["number"] for i in w["invoices"]], "debtor": w["debtor"],
        "products": [p[w["company"]["lang"]] for p in w["products"]]} for w in worlds}
    (out / "entities.json").write_text(json.dumps(entities, ensure_ascii=False, indent=1, sort_keys=True), encoding="utf-8")
    return {"split": split, "seed": seed, "docs": len(records), "queries": len(qs),
            "diag_queries": sum(q["split"] == "diag" for q in qs), "check_queries": sum(q["split"] == "check" for q in qs),
            "bytes": sum(m["bytes"] for m in manifest)}


def same_tree(a: Path, b: Path) -> list:
    """생성물만 비교합니다. plans/ (make_plans.py) 와 runs/ (실행 결과) 는 생성 뒤에 생기는 산출물이라 뺍니다."""
    diffs = []
    cmp = filecmp.dircmp(a, b, ignore=["plans", "runs"])
    diffs += [str(Path(cmp.left) / f) for f in cmp.left_only + cmp.right_only]
    for f in cmp.common_files:
        if not filecmp.cmp(Path(cmp.left) / f, Path(cmp.right) / f, shallow=False):
            diffs.append(str(Path(cmp.left) / f))
    for sub in cmp.common_dirs:
        diffs += same_tree(Path(a) / sub, Path(b) / sub)
    return diffs


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--split", choices=["diag", "holdout"], default="diag")
    ap.add_argument("--release-seal", action="store_true")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--label-shift", action="store_true",
                    help="같은 diag 세계를 필수 · 연결 필드 라벨만 새 동의어로 바꿔 SyntheticData/diag-shift/ 에 (추출 일반화 탐침)")
    a = ap.parse_args()
    if a.split == "holdout" and not a.release_seal:
        print("거부: holdout(20261126) 세계는 --release-seal 과 함께, Session 6 에서 한 번만 만듭니다 (Rule 7).")
        return 2
    if a.label_shift:
        if a.split != "diag":
            print("거부: 라벨 이동 탐침은 diag 세계에서만 만듭니다.")
            return 2
        R.SHIFT = True
    out = ROOT / (f"{a.split}-shift" if a.label_shift else a.split)
    if not a.check:
        print(json.dumps(generate(out, a.split), ensure_ascii=False))
        return 0
    with tempfile.TemporaryDirectory() as tmp:
        t = Path(tmp) / a.split
        generate(t, a.split)
        diffs = same_tree(t, out)
    print("같음" if not diffs else f"다름 {len(diffs)}건: {diffs[:8]}")
    return 1 if diffs else 0


if __name__ == "__main__":
    raise SystemExit(main())
