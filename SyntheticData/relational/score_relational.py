"""
채점: 전처리(*_results.jsonl ↔ records.jsonl) · 검색(*_results.jsonl ↔ queries.jsonl)
=====================================================================================

  python score_relational.py extract <split 폴더> <extract_results.jsonl> [--json out.json]
  python score_relational.py search  <split 폴더> <search_*_results.jsonl> [--json out.json]

extract
  분류  : classify_domain_2depth 의 팩 코드가 정답 팩(DOM-01 ~ 07)과 같은가.
  필드  : 정답 필드(보인 값)마다 추출 결과의 같은 이름 칸이 같은 값인가. 값은 정규화해 비교합니다 —
          현지 날짜(2026. 4. 9. · April 26, 2026 · 26/04/2026 · 2026年6月14日 · 20.10.2026 · 20. Oktober 2026) → ISO,
          금액 · 수량(통화 기호 · 천 단위 · 독일식 소수점 · '(단위: 천원)' 배율은 추출 쪽이 풀어야 함), 서명 · 판정 낱말 → 참거짓.
  필수  : lv-domain DocsDomainPack 의 필수 필드 21개 이름 그대로 (`required`).
  번호  : primary_id 가 그 문서의 번호인가. 금액: amount_krw 가 그 문서의 대표 금액인가.
  묶음  : 데이터 언어 · 형식 · 배치 · 서식.

search
  MRR · R@10 · R@all(상위 50) · Hit@1 · nDCG@10, 묶음: 분할(diag · check) · 틀 · 질의 언어 · 데이터 언어 ·
  질의 언어 = 데이터 언어 여부.
"""
import argparse
import json
import math
import re
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lang as Lg  # noqa: E402

MAIN_AMOUNT = {"CONTRACT": "contract_sum", "PROGRESS_CLAIM": "claimed_amount", "PAYMENT_CERT": "approved_amount",
               "GRANT": "budget", "EXPENSE": "invoice_total", "CREDITOR_CLAIM": "principal_krw", "CREDITOR_LIST": "total_principal",
               "PO": "amount", "INVOICE": "amount", "MED_CLAIM": "claimed", "ASSESSMENT": "assessed_amount"}
_MONTHS = {m.lower(): i + 1 for i, m in enumerate(Lg._EN_M)} | {m.lower(): i + 1 for i, m in enumerate(Lg._DE_M)}


def read_jsonl(p) -> list:
    return [json.loads(x) for x in Path(p).read_text(encoding="utf-8").splitlines() if x.strip()]


def norm_date(v) -> str | None:
    if v is None:
        return None
    s = str(v).strip()
    m = re.search(r"(\d{4})\s*[-./年]\s*(\d{1,2})\s*[-./月]\s*(\d{1,2})", s)
    if m:
        return f"{int(m[1]):04d}-{int(m[2]):02d}-{int(m[3]):02d}"
    m = re.search(r"(\d{1,2})[./](\d{1,2})[./](\d{4})", s)
    if m:  # 26/04/2026 (en) · 20.10.2026 (de): 일 · 월
        return f"{int(m[3]):04d}-{int(m[2]):02d}-{int(m[1]):02d}"
    m = re.search(r"([A-Za-zäöüÄÖÜ]+)\s+(\d{1,2}),\s*(\d{4})", s)
    if m and m[1].lower() in _MONTHS:
        return f"{int(m[3]):04d}-{_MONTHS[m[1].lower()]:02d}-{int(m[2]):02d}"
    m = re.search(r"(\d{1,2})\.\s*([A-Za-zäöüÄÖÜ]+)\s+(\d{4})", s)
    if m and m[2].lower() in _MONTHS:
        return f"{int(m[3]):04d}-{_MONTHS[m[2].lower()]:02d}-{int(m[1]):02d}"
    return None


def norm_number(v) -> float | None:
    if isinstance(v, bool) or v is None:
        return None
    if isinstance(v, (int, float)):
        return float(v)
    s = re.sub(r"[^\d.,\-]", "", str(v))
    if not s or not re.search(r"\d", s):
        return None
    if re.search(r",\d{1,2}$", s) and "." in s or re.fullmatch(r"\d{1,3}(\.\d{3})+(,\d+)?", s) or re.fullmatch(r"\d+,\d{1,2}", s):
        s = s.replace(".", "").replace(",", ".")  # 독일식
    else:
        s = s.replace(",", "")
    try:
        return float(s)
    except ValueError:
        return None


def norm_bool(v):
    if isinstance(v, bool):
        return v
    s = str(v).strip().lower()
    for lang in Lg.DATA_LANGS:
        for words in (Lg.SIGNED[lang], Lg.PASS[lang]):
            if s == words[0].lower():
                return True
            if s == words[1].lower():
                return False
    return {"true": True, "false": False, "yes": True, "no": False}.get(s)


def same(field: str, truth, got) -> bool:
    if isinstance(truth, list) and not truth:  # 빈 목록: 문서에도 빈칸이라 아무것도 안 뽑는 것이 맞음
        return got in (None, "", [])
    if got is None or got == "":
        return False
    if isinstance(truth, bool):
        return norm_bool(got) is truth
    if isinstance(truth, list):
        want = {str(x).strip().upper() for x in truth}
        have = {x.strip().upper() for x in re.split(r"[,;/\s]+", str(got) if not isinstance(got, list) else ",".join(map(str, got))) if x.strip()}
        return want <= have
    if isinstance(truth, (int, float)):
        g = norm_number(got)
        return g is not None and math.isclose(g, float(truth), rel_tol=1e-9, abs_tol=0.005)
    if re.fullmatch(r"\d{4}-\d{2}-\d{2}", str(truth)):
        return norm_date(got) == truth
    if "~" in str(truth):
        a, b = str(truth).split("~")
        parts = re.split(r"\s*~\s*", str(got))
        return len(parts) == 2 and norm_date(parts[0]) == a and norm_date(parts[1]) == b
    t, g = re.sub(r"\s+", " ", str(truth)).strip().lower(), re.sub(r"\s+", " ", str(got)).strip().lower()
    return t == g


def score_extract(base: Path, results_path: Path, json_out=None):
    records = {r["doc_id"]: r for r in read_jsonl(base / "records.jsonl")}
    rows = []
    for res in read_jsonl(results_path):
        rec = records.get(res["id"])
        if rec is None:
            continue
        facts = res.get("facts") or {}
        kv = {k.lower(): v for k, v in (facts.get("key_values") or {}).items()}
        fields = {}
        for f, want in rec["fields"].items():
            fields[f] = same(f, want, kv.get(f))
        req = {name: same(name, want, kv.get(name)) for name, want in rec["required"].items()}
        main = MAIN_AMOUNT.get(rec["doc_type"])
        # amount_krw 는 정수 칸이라(통화 단위로 반올림) 0.5 안이면 같은 금액입니다.
        amount_ok = None if main is None else (facts.get("amount_krw") is not None
                                                and abs(float(facts["amount_krw"]) - float(rec["fields"][main])) <= 0.5 + 1e-9)
        cls = (res.get("classification") or {}).get("pack_code")
        rows.append({"id": rec["doc_id"], "ok": res.get("ok", False), "data_lang": rec["data_lang"], "format": rec["format"],
                     "layout": rec["layout"], "doc_type": rec["doc_type"], "pack": rec["pack_code"],
                     "cls_ok": cls == rec["pack_code"], "cls_got": cls,
                     "id_ok": (facts.get("primary_id") or "").strip().upper() == rec["number"].upper(), "amount_ok": amount_ok,
                     "fields": fields, "required": req})
    report_extract(rows)
    if json_out:
        Path(json_out).write_text(json.dumps(rows, ensure_ascii=False, indent=1), encoding="utf-8")
    return rows


def _rate(xs):
    xs = [x for x in xs if x is not None]
    return (sum(xs) / len(xs), len(xs)) if xs else (float("nan"), 0)


def report_extract(rows):
    def line(name, sub):
        cls = _rate([r["cls_ok"] for r in sub])
        fld = _rate([v for r in sub for v in r["fields"].values()])
        req = _rate([v for r in sub for v in r["required"].values()])
        idk = _rate([r["id_ok"] for r in sub])
        amt = _rate([r["amount_ok"] for r in sub])
        print(f"{name:22s} {len(sub):4d} {cls[0]:7.3f} {fld[0]:7.3f}/{fld[1]:<5d} {req[0]:7.3f}/{req[1]:<4d} {idk[0]:7.3f} {amt[0]:7.3f}/{amt[1]}")

    hdr = f"{'':22s} {'문서':>4s} {'분류':>7s} {'필드':>13s} {'필수':>12s} {'번호':>7s} {'대표금액':>10s}"
    print(f"문서 {len(rows)} | 파싱 실패 {sum(not r['ok'] for r in rows)}")
    print(hdr)
    line("전체", rows)
    for key, title in (("data_lang", "데이터 언어"), ("format", "형식"), ("pack", "팩"), ("layout", "배치")):
        print(f"## {title}")
        for k in sorted({r[key] for r in rows}):
            line(f"  {k}", [r for r in rows if r[key] == k])
    wrong = defaultdict(int)
    for r in rows:
        if not r["cls_ok"]:
            wrong[(r["pack"], r["cls_got"])] += 1
    print("분류 틀림 상위:", sorted(wrong.items(), key=lambda kv: -kv[1])[:8])


def metrics(ranked: list, relevant: set, k: int = 10) -> dict:
    first = next((i for i, d in enumerate(ranked) if d in relevant), None)
    rel_at = [1.0 if d in relevant else 0.0 for d in ranked[:k]]
    dcg = sum(g / math.log2(i + 2) for i, g in enumerate(rel_at))
    idcg = sum(1 / math.log2(i + 2) for i in range(min(k, len(relevant))))
    return {"mrr": 0.0 if first is None else 1.0 / (first + 1), "r10": sum(rel_at) / len(relevant),
            "rall": len(relevant & set(ranked)) / len(relevant), "hit1": 1.0 if first == 0 else 0.0,
            "ndcg": dcg / idcg if idcg else 0.0, "first": first}


def score_search(base: Path, results_path: Path, json_out=None):
    queries = {q["id"]: q for q in read_jsonl(base / "queries.jsonl")}
    rows = []
    for res in read_jsonl(results_path):
        q = queries.get(res["id"])
        if not q:
            continue
        ranked = [h["doc_id"] for h in res.get("hits") or []]
        m = metrics(ranked, set(q["relevant"]))
        rows.append({**{k: q[k] for k in ("id", "template", "kind", "split", "company", "data_lang", "lang")}, **m,
                     "ok": res.get("ok", False), "top": ranked[:5]})
    report_search(rows)
    if json_out:
        Path(json_out).write_text(json.dumps(rows, ensure_ascii=False, indent=1), encoding="utf-8")
    return rows


def report_search(rows):
    def avg(sub, k):
        return sum(r[k] for r in sub) / len(sub) if sub else float("nan")

    def table(key, title):
        groups = defaultdict(list)
        for r in rows:
            groups[key(r) if callable(key) else r[key]].append(r)
        print(f"## {title}")
        print(f"{'':16s} {'n':>4s} {'MRR':>6s} {'R@10':>6s} {'R@all':>6s} {'Hit1':>6s} {'nDCG':>6s}")
        for k in sorted(groups, key=lambda x: -avg(groups[x], "mrr")):
            g = groups[k]
            print(f"{str(k):16s} {len(g):4d} {avg(g, 'mrr'):6.3f} {avg(g, 'r10'):6.3f} {avg(g, 'rall'):6.3f} {avg(g, 'hit1'):6.3f} {avg(g, 'ndcg'):6.3f}")

    print(f"질의 {len(rows)} | MRR {avg(rows, 'mrr'):.3f} | R@10 {avg(rows, 'r10'):.3f} | R@all {avg(rows, 'rall'):.3f} | Hit@1 {avg(rows, 'hit1'):.3f}")
    table("split", "분할")
    table("template", "틀")
    table("lang", "질의 언어")
    table("data_lang", "데이터 언어")
    table(lambda r: "같은 언어" if r["lang"] == r["data_lang"] else "다른 언어", "질의 언어 = 데이터 언어?")


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["extract", "search"])
    ap.add_argument("base", type=Path)
    ap.add_argument("results", type=Path)
    ap.add_argument("--json")
    a = ap.parse_args()
    (score_extract if a.what == "extract" else score_search)(a.base, a.results, a.json)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
