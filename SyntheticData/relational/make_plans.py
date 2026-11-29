"""
구간별 계획 (*_plan.jsonl) — 결과(*_results.jsonl) · SDS 추적(*_sds_trace.jsonl)과 1:1
====================================================================================

  python make_plans.py [--split diag]

SyntheticData/<split>/plans/ 에 씁니다 (diag 와 holdout 은 폴더로 나뉩니다):

  extract_plan.jsonl       전처리: 문서 200건. 줄마다 {id, kind:"doc", path, ext} — 정답 · 서식 · 언어는 주지 않습니다.
  store_plan.jsonl         검색 저장소(seed 팔): 정답 필드를 추출 결과와 같은 모양으로. 검색을 추출 오류와 떼어 잽니다.
  search_diag_plan.jsonl   진단 질의 168건 {id, kind:"search", query} — 질의 언어도 주지 않습니다.
  search_check_plan.jsonl  확인 질의 168건 (진단에 쓰지 않은 회사 사례)

하네스(apps/louis/src/bin/nn_docs_eval.rs)는 계획 줄마다 결과 한 줄과 SDS 추적 한 줄을 씁니다.
"""
import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def read_jsonl(p: Path) -> list:
    return [json.loads(x) for x in p.read_text(encoding="utf-8").splitlines() if x.strip()]


def write_jsonl(p: Path, rows) -> None:
    p.write_text("".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in rows), encoding="utf-8")


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--split", choices=["diag", "diag-shift"], default="diag")  # holdout 계획은 봉인 때 따로 (Rule 7)
    a = ap.parse_args()
    base = ROOT / a.split
    plans = base / "plans"
    plans.mkdir(exist_ok=True)
    records = read_jsonl(base / "records.jsonl")
    queries = read_jsonl(base / "queries.jsonl")
    write_jsonl(plans / "extract_plan.jsonl",
                [{"id": r["doc_id"], "kind": "doc", "path": r["path"], "ext": r["path"].rsplit(".", 1)[1]} for r in records])
    write_jsonl(plans / "store_plan.jsonl",
                [{"id": r["doc_id"], "kind": "seed", "number": r["number"], "doc_type": r["doc_type"], "pack": r["pack"],
                  "data_lang": r["data_lang"], "fields": r["fields"], "links": r["links"], "path": r["path"]} for r in records])
    for split in ("diag", "check"):
        write_jsonl(plans / f"search_{split}_plan.jsonl",
                    [{"id": q["id"], "kind": "search", "query": q["query"]} for q in queries if q["split"] == split])
    counts = {p.name: sum(1 for _ in p.open(encoding="utf-8")) for p in sorted(plans.glob("*_plan.jsonl"))}
    print(json.dumps(counts, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
