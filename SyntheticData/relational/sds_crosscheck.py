"""
SDS 교차 확인 (logis-center sds_crosscheck 의 louis-vision 판)
=============================================================

  python sds_crosscheck.py <split 폴더> <실행 폴더>

실행 폴더(예: diag/runs/r0)의 구간마다 결과(*_results.jsonl) · SDS 추적(*_sds_trace.jsonl)을 정답과 맞대고, 공용 SDS
원장(<실행>/sds/<원장>.json, premium-discount-sds Ledger)이 추적 줄의 합과 같은지 봅니다.

  AUC   추적 축 값이 맞음(전처리: 팩 분류가 맞음 / 검색: 첫 정답이 10위 안)과 틀림을 가르는가. 0.5 = 정보 없음.
        맞음 · 틀림이 각각 3건 이상인 축만 셉니다.
  원장  축마다 원장 baseline n 의 합 == 그 원장으로 간 추적 줄 중 그 축을 가진 줄 수.
"""
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import score_relational as S  # noqa: E402


def auc(pos: list, neg: list) -> float:
    if not pos or not neg:
        return float("nan")
    wins = sum((p > n) + 0.5 * (p == n) for p in pos for n in neg)
    return wins / (len(pos) * len(neg))


def axis_table(trace: dict, ok: dict, title: str) -> list:
    names = Counter(a for t in trace.values() for a in t["axes"])
    rows = []
    for name in names:
        pos = [t["axes"][name] for i, t in trace.items() if ok.get(i) is True and name in t["axes"]]
        neg = [t["axes"][name] for i, t in trace.items() if ok.get(i) is False and name in t["axes"]]
        if len(pos) >= 3 and len(neg) >= 3:
            rows.append((abs(auc(pos, neg) - 0.5), auc(pos, neg), name, len(pos), len(neg)))
    rows.sort(reverse=True)
    good, bad = sum(1 for v in ok.values() if v), sum(1 for v in ok.values() if v is False)
    print(f"## {title}: 맞음 {good} · 틀림 {bad} · 축 {len(names)}")
    for _, v, name, p, n in rows:
        print(f"   {v:6.3f}  맞음 {p:4d} 틀림 {n:4d}  {name}")
    return [{"axis": name, "auc": v, "pos": p, "neg": n} for _, v, name, p, n in rows]


def ledger_check(run: Path, traces: dict) -> list:
    out = []
    for name, lines in traces.items():
        f = run / "sds" / f"{name}.json"
        if not f.exists():
            print(f"원장 {name}: 파일 없음")
            continue
        data = json.loads(f.read_text(encoding="utf-8"))
        ledger_n = defaultdict(int)
        for scope in data.get("scopes", {}).values():
            for axis, w in scope.get("baseline", {}).items():
                ledger_n[axis] += w.get("n", 0)
        trace_n = Counter(a for t in lines for a in t["axes"])
        diff = {a: (ledger_n.get(a, 0), trace_n.get(a, 0)) for a in set(ledger_n) | set(trace_n) if ledger_n.get(a, 0) != trace_n.get(a, 0)}
        print(f"원장 {name}: 스코프 {len(data.get('scopes', {}))} · 축 {len(ledger_n)} · 추적 줄 {len(lines)} · "
              f"{'원장 = 추적 합 (모든 축)' if not diff else f'다름 {diff}'}")
        out.append({"ledger": name, "scopes": len(data.get("scopes", {})), "trace_lines": len(lines), "diff": diff})
    return out


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    base, run = Path(sys.argv[1]), Path(sys.argv[2])
    report = {"run": str(run), "segments": {}}
    traces = defaultdict(list)
    ext = run / "extract_results.jsonl"
    if ext.exists():
        records ={r["doc_id"]: r for r in S.read_jsonl(base / "records.jsonl")}
        res = {r["id"]: r for r in S.read_jsonl(ext)}
        ok = {i: (r.get("classification") or {}).get("pack_code") == records[i]["pack_code"] for i, r in res.items() if i in records}
        trace = {t["id"]: t for t in S.read_jsonl(run / "extract_sds_trace.jsonl")}
        traces["extract"] += trace.values()
        report["segments"]["extract"] = axis_table(trace, ok, "전처리 (맞음 = 팩 분류)")
    queries = {q["id"]: q for q in S.read_jsonl(base / "queries.jsonl")}
    for res_path in sorted(run.glob("search_*_results.jsonl")):
        seg = res_path.name[: -len("_results.jsonl")]
        ok = {}
        for r in S.read_jsonl(res_path):
            q = queries.get(r["id"])
            if q:
                m = S.metrics([h["doc_id"] for h in r.get("hits") or []], set(q["relevant"]))
                ok[r["id"]] = m["first"] is not None and m["first"] < 10
        trace = {t["id"]: t for t in S.read_jsonl(run / f"{seg}_sds_trace.jsonl")}
        traces["search"] += trace.values()
        report["segments"][seg] = axis_table(trace, ok, f"{seg} (맞음 = 첫 정답 10위 안)")
    report["ledgers"] = ledger_check(run, traces)
    (run / "sds_crosscheck.json").write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
