"""
세계: 회사 4곳(ko · en · ja · de)의 업무 문서가 같은 번호로 엮인 관계형 원장 (louis-vision 7개 문서 팩)
=================================================================================================

회사마다 49건, 서로 번호로 가리킵니다 (정답은 이 세계에서 계산하며 검색 엔진의 어휘와 무관합니다).

  공사(DOM-01)   계약 2 ── 현장 2 ── 기성 청구 6 ── 지급 확인 4
  안전(DOM-07)   현장 ── 작업허가 4 · 주간 근로시간 4(작업자)
  보험(DOM-05)   작업자 ── 실손 청구 2(사고 현장) ── 심사 통지 2
  구매(DOM-04)   공급자 4 ── 발주 4 ── 입고 검수 4 ── 계산서 4 (수량 불일치 · 부분 입고 섞임)
  연구(DOM-02)   과제 2 ── 집행명세 6 ── 계산서(증빙)
  회생(DOM-03)   공급자 하나가 회생 ── 채권 신고(근거 계산서) · 채권자 목록
  품질(DOM-06)   제품 발주 ── 성적서 2(배치) ── CBAM 보고 2

난수는 (시드, 회사 키)에서만 뽑습니다. 같은 시드면 바이트까지 같습니다.
"""
import random
from datetime import date, timedelta

import lang as Lg

PACK = {  # 서식 → (lv-domain DocsDomainPack id, 코드)
    "CONTRACT": ("construction_settle", "DOM-01"), "PROGRESS_CLAIM": ("construction_settle", "DOM-01"),
    "PAYMENT_CERT": ("construction_settle", "DOM-01"),
    "GRANT": ("rnd_audit", "DOM-02"), "EXPENSE": ("rnd_audit", "DOM-02"),
    "CREDITOR_CLAIM": ("insolvency_legal", "DOM-03"), "CREDITOR_LIST": ("insolvency_legal", "DOM-03"),
    "PO": ("finance_3way", "DOM-04"), "GR": ("finance_3way", "DOM-04"), "INVOICE": ("finance_3way", "DOM-04"),
    "MED_CLAIM": ("claims_med", "DOM-05"), "ASSESSMENT": ("claims_med", "DOM-05"),
    "COA": ("ra_qa_esg", "DOM-06"), "CBAM": ("ra_qa_esg", "DOM-06"),
    "PTW": ("safety_hr", "DOM-07"), "TIMESHEET": ("safety_hr", "DOM-07"),
}
# lv-domain DocsDomainPack::required_fields() 와 같은 이름 (Rule 3: 21개 고정)
REQUIRED = {
    "construction_settle": ["contract_sum", "progress_pct", "claimed_amount"],
    "rnd_audit": ["grant_id", "invoice_total", "card_ledger_total"],
    "insolvency_legal": ["debtor_id", "principal_krw", "creditor_count"],
    "finance_3way": ["po_no", "gr_qty", "invoice_qty"],
    "claims_med": ["claim_no", "policy_limit", "assessed_amount"],
    "ra_qa_esg": ["batch_no", "cbam_embedded_co2", "coa_passed"],
    "safety_hr": ["site_id", "permit_signed", "work_hours_week"],
}
GENERIC_ITEMS = {
    "ko": ["안전모(KCS 인증)", "철근 커플러 D25"], "en": ["Safety helmets (EN 397)", "Rebar couplers D25"],
    "ja": ["保護帽(国家検定品)", "鉄筋カプラー D25"], "de": ["Schutzhelme (EN 397)", "Bewehrungskupplungen D25"],
}
RATE = {"KRW": 1.0, "USD": 1 / 1350, "JPY": 1 / 9.2, "EUR": 1 / 1460}  # 원화 기준 금액 → 회사 통화


def money(krw: float, currency: str) -> float:
    v = krw * RATE[currency]
    if currency == "KRW":
        return float(round(v, -3))
    if currency == "JPY":
        return float(round(v, -2))
    return round(v, 2)


def kr_biz_no(rng: random.Random) -> str:
    """체크섬이 맞는 한국 사업자등록번호 (lv-domain verify_biz_reg_no_kr10 과 같은 규칙). 회사 번호라 Rule 4 대상이 아닙니다."""
    d = [rng.randint(1, 9)] + [rng.randint(0, 9) for _ in range(8)]
    w = [1, 3, 7, 1, 3, 7, 1, 3, 5]
    s = sum(a * b for a, b in zip(d, w)) + (d[8] * 5) // 10
    d.append((10 - s % 10) % 10)
    return f"{d[0]}{d[1]}{d[2]}-{d[3]}{d[4]}-{''.join(map(str, d[5:]))}"


def grant_id(lang: str, rng: random.Random) -> str:
    if lang == "ko":
        return f"RS-2026-00{rng.randint(100000, 999999)}"
    if lang == "en":
        return f"UKRI-26-{rng.randint(1000, 9999)}"
    if lang == "ja":
        return f"JPMJ26A{rng.randint(100, 999)}"
    return f"01IS26{rng.randint(100, 999)}"


def case_no(lang: str, rng: random.Random) -> str:
    n = rng.randint(100, 899)
    return {"ko": f"2026회합100{n}", "en": f"CR-2026-000{n}", "ja": f"令和8年(再)第{n}号", "de": f"{n} IN 26"}[lang]


def iso(d: date) -> str:
    return d.isoformat()


def build_world(company: dict, seed: int) -> dict:
    rng = random.Random(f"{seed}:{company['key']}")
    L, C, cur = company["lang"], company["code"], company["currency"]
    orgs, people = Lg.ORGS[L], list(Lg.PEOPLE[L])
    rng.shuffle(people)
    ci = [c["key"] for c in Lg.COMPANIES].index(company["key"])
    docs = []

    def num(prefix: str, digits: int = 4) -> str:
        return f"{prefix}-{C}-26-{rng.randint(10 ** (digits - 1), 10 ** digits - 1)}"

    def add(doc_type: str, number: str, d: date, fields: dict, links: dict) -> dict:
        pack, code = PACK[doc_type]
        n = sum(1 for x in docs if x["doc_type"] == doc_type) + 1
        rec = {"doc_id": f"{C}-{doc_type}-{n:02d}", "company": company["key"], "data_lang": L, "doc_type": doc_type,
               "pack": pack, "pack_code": code, "number": number, "doc_date": iso(d), "fields": fields, "links": links}
        docs.append(rec)
        return rec

    # ── 현장 · 공사 ──
    sites = [{"site_id": f"ST-{C}-{rng.randint(1000, 9999)}", "name": Lg.SITES[L][i]} for i in range(2)]
    contracts, claims = [], []
    for i, site in enumerate(sites):
        start = date(2026, 2 + i, 2 + 3 * i)
        csum = money(rng.randint(30, 120) * 100_000_000, cur)
        cno = f"CT-{C}-2026-{rng.randint(100, 999)}"
        c = add("CONTRACT", cno, start - timedelta(days=12),
                {"contract_no": cno, "contractor": orgs["contractor"][i], "site_name": site["name"], "site_id": site["site_id"],
                 "contract_sum": csum, "period": f"{iso(start)}~{iso(start + timedelta(days=300))}", "currency": cur},
                {"site_id": site["site_id"]})
        contracts.append(c)
        pct_prev, done = 0.0, []
        for r in range(1, 4):
            pct = round(pct_prev + rng.uniform(14, 26), 1)
            amt = money(csum / RATE[cur] * (pct - pct_prev) / 100, cur)
            cd = start + timedelta(days=30 * r + rng.randint(0, 6))
            pc = add("PROGRESS_CLAIM", num("PC"), cd,
                     {"claim_no": None, "contract_no": cno, "round": r, "progress_pct": pct, "claimed_amount": amt, "currency": cur},
                     {"contract_no": cno})
            pc["fields"]["claim_no"] = pc["number"]
            claims.append(pc)
            done.append(pc)
            pct_prev = pct
        for pc in done[:2]:
            ok = money(pc["fields"]["claimed_amount"] / RATE[cur] * rng.choice([1.0, 0.98, 0.95]), cur)
            pd_ = date.fromisoformat(pc["doc_date"]) + timedelta(days=15)
            add("PAYMENT_CERT", num("PCN"), pd_,
                {"cert_no": None, "claim_no": pc["number"], "approved_amount": ok, "currency": cur}, {"claim_no": pc["number"]})
            docs[-1]["fields"]["cert_no"] = docs[-1]["number"]

    # ── 작업자 · 작업허가 · 근로시간 ──
    workers = [{"name": people[k], "site": sites[k // 2]} for k in range(4)]
    supervisors = people[4:6]
    for s, site in enumerate(sites):
        for k in range(2):
            wd = date(2026, 6 + s * 2 + k, 3 + rng.randint(0, 20))
            add("PTW", num("PTW"), wd - timedelta(days=1),
                {"permit_no": None, "site_id": site["site_id"], "site_name": site["name"],
                 "work_type": Lg.WORK_TYPES[L][(s + k) % 3], "permit_signed": not (s == 1 and k == 1),
                 "work_date": iso(wd), "supervisor": supervisors[s]}, {"site_id": site["site_id"]})
            docs[-1]["fields"]["permit_no"] = docs[-1]["number"]
    for w_i, w in enumerate(workers):
        month = 8 + (w_i % 2)
        wk = date(2026, month, 7 + 7 * (w_i // 2))
        hours = rng.choice([40, 44, 46, 48, 52, 56])
        add("TIMESHEET", num("TS"), wk + timedelta(days=7),
            {"sheet_no": None, "site_id": w["site"]["site_id"], "site_name": w["site"]["name"], "worker": w["name"],
             "week": f"{iso(wk)}~{iso(wk + timedelta(days=6))}", "work_hours_week": hours}, {"site_id": w["site"]["site_id"]})
        docs[-1]["fields"]["sheet_no"] = docs[-1]["number"]

    # ── 실손 보험: 현장마다 다친 작업자 한 명 ──
    for k, w in enumerate((workers[0], workers[2])):
        claimed = money(rng.randint(8, 60) * 100_000, cur)
        limit = money(rng.choice([50, 100, 200]) * 1_000_000, cur)
        cd = date(2026, 9, 2 + 9 * k)
        f = {"med_claim_no": None, "policy_no": f"PL-{C}-{rng.randint(100000, 999999)}", "insured": w["name"],
             "hospital": orgs["hospital"][k], "claimed": claimed, "incident_site": w["site"]["site_id"],
             "incident_site_name": w["site"]["name"], "currency": cur}
        if L in Lg.GOV_ID:
            f["gov_id"] = Lg.GOV_ID[L][1]
        mc = add("MED_CLAIM", num("MC"), cd, f, {"site_id": w["site"]["site_id"]})
        mc["fields"]["med_claim_no"] = mc["number"]
        assessed = money(min(claimed, limit) / RATE[cur] * rng.choice([1.0, 0.9, 0.8]), cur)
        add("ASSESSMENT", num("AS"), cd + timedelta(days=12),
            {"assess_no": None, "claim_no": mc["number"], "insured": w["name"], "policy_limit": limit,
             "assessed_amount": assessed, "currency": cur}, {"claim_no": mc["number"]})
        docs[-1]["fields"]["assess_no"] = docs[-1]["number"]

    # ── 구매: 공급자 4곳 × 발주 1건. 앞 둘은 CBAM 제품, 뒤 둘은 일반 품목 ──
    products = [Lg.PRODUCTS[(2 * ci) % 6], Lg.PRODUCTS[(2 * ci + 1) % 6]]
    pos, invoices = [], []
    for k in range(4):
        supplier = orgs["supplier"][k]
        item = products[k][L] if k < 2 else GENERIC_ITEMS[L][k - 2]
        qty = rng.choice([40, 60, 80, 120, 150, 200]) if k < 2 else rng.choice([300, 500, 800])
        unit = money(rng.randint(3, 90) * 10_000, cur) if k < 2 else money(rng.randint(8, 60) * 1_000, cur)
        od = date(2026, 4 + k, 3 + rng.randint(0, 20))
        biz = kr_biz_no(rng) if L == "ko" else None
        po = add("PO", num("PO"), od,
                 {"po_no": None, "supplier": supplier, "item": item, "qty": qty, "unit_price": unit,
                  "amount": round(qty * unit, 2), "currency": cur, **({"biz_no": biz} if biz else {})}, {})
        po["fields"]["po_no"] = po["number"]
        pos.append(po)
        gr_qty = qty if k != 1 else qty - rng.choice([10, 20])  # 둘째 발주는 부분 입고
        gd = od + timedelta(days=rng.randint(9, 20))
        add("GR", num("GRN"), gd, {"gr_no": None, "po_no": po["number"], "item": item, "gr_qty": gr_qty, "supplier": supplier},
            {"po_no": po["number"]})
        docs[-1]["fields"]["gr_no"] = docs[-1]["number"]
        inv_qty = qty if k == 1 else gr_qty  # 부분 입고인데 발주 수량 전부를 청구 (3-way 불일치)
        idt = gd + timedelta(days=rng.randint(3, 9))
        inv = add("INVOICE", f"INV-{C}-26-{rng.randint(10000, 99999)}", idt,
                  {"invoice_no": None, "po_no": po["number"], "supplier": supplier, "item": item, "invoice_qty": inv_qty,
                   "unit_price": unit, "amount": round(inv_qty * unit, 2), "currency": cur, **({"biz_no": biz} if biz else {})},
                  {"po_no": po["number"]})
        inv["fields"]["invoice_no"] = inv["number"]
        invoices.append(inv)

    # ── 연구과제 2 × 집행명세 3. 과제 0 은 제품 계산서 둘(시멘트 · 강재 등), 과제 1 은 일반 품목 계산서 하나를 증빙으로.
    #    넷째 계산서는 회생 채권의 근거라 어느 과제에도 넣지 않습니다. ──
    evidence = {0: [invoices[0], invoices[1]], 1: [invoices[2]]}
    for g in range(2):
        gid = grant_id(L, rng)
        add("GRANT", gid, date(2026, 3, 10 + g * 7),
            {"grant_id": gid, "grant_title": Lg.GRANT_TITLES[L][g], "agency": orgs["agency"][g], "pi": people[6 + g],
             "budget": money(rng.randint(3, 9) * 100_000_000, cur), "currency": cur}, {})
        for m in range(3):
            ev = evidence[g][m] if m < len(evidence[g]) else None
            refs = [ev["number"]] if ev else []
            itot = ev["fields"]["amount"] if ev else money(rng.randint(2, 9) * 1_000_000, cur)
            add("EXPENSE", num("EX"), date(2026, 6 + m, 28),
                {"statement_no": None, "grant_id": gid, "period_month": f"2026-{6 + m:02d}", "invoice_total": itot,
                 "card_ledger_total": money(rng.randint(3, 40) * 100_000, cur), "invoice_refs": refs, "currency": cur},
                {"grant_id": gid, **({"invoice_refs": refs} if refs else {})})
            docs[-1]["fields"]["statement_no"] = docs[-1]["number"]

    # ── 회생: 넷째 공급자(일반 품목)의 미지급 계산서 ──
    debtor = orgs["supplier"][3]
    dcase = case_no(L, rng)
    unpaid = invoices[3]
    principal = unpaid["fields"]["amount"]
    add("CREDITOR_CLAIM", num("FC"), date(2026, 10, 6),
        {"filing_no": None, "debtor_id": dcase, "debtor_name": debtor, "creditor": company["name"], "principal_krw": principal,
         "invoice_refs": [unpaid["number"]], "court": orgs["court"], "currency": cur},
        {"debtor_id": dcase, "invoice_refs": [unpaid["number"]]})
    docs[-1]["fields"]["filing_no"] = docs[-1]["number"]
    pool = orgs["contractor"] + [s for s in orgs["supplier"] if s != debtor] + orgs["hospital"]
    others = [money(rng.randint(5, 90) * 1_000_000, cur) for _ in range(rng.randint(5, 8))]
    add("CREDITOR_LIST", num("CL"), date(2026, 10, 20),
        {"list_no": None, "debtor_id": dcase, "debtor_name": debtor, "creditor_count": len(others) + 1,
         "total_principal": round(principal + sum(others), 2), "court": orgs["court"], "currency": cur,
         "creditor_rows": [[company["name"], principal]] + [[pool[i % len(pool)], v] for i, v in enumerate(others)]},
        {"debtor_id": dcase})
    docs[-1]["fields"]["list_no"] = docs[-1]["number"]

    # ── 품질 · CBAM: 제품 발주마다 배치 하나 ──
    coas = []
    for k in range(2):
        po = pos[k]
        bno = f"B-{C}-26-{rng.randint(1000, 9999)}"
        td = date.fromisoformat(po["doc_date"]) + timedelta(days=5)
        coa = add("COA", f"COA-{C}-26-{rng.randint(1000, 9999)}", td,
                  {"coa_no": None, "batch_no": bno, "product": products[k][L], "po_no": po["number"], "coa_passed": k == 0,
                   "test_date": iso(td)}, {"po_no": po["number"]})
        coa["fields"]["coa_no"] = coa["number"]
        coas.append(coa)
        t = po["fields"]["qty"] * rng.choice([1, 2, 5])
        add("CBAM", num("CB"), td + timedelta(days=40),
            {"decl_no": None, "batch_no": bno, "product": products[k][L], "tonnes": t,
             "cbam_embedded_co2": round(t * rng.uniform(0.4, 2.1), 2)}, {"batch_no": bno})
        docs[-1]["fields"]["decl_no"] = docs[-1]["number"]

    return {"company": company, "sites": sites, "workers": workers, "contracts": contracts, "claims": claims,
            "pos": pos, "invoices": invoices, "debtor": {"name": debtor, "case": dcase}, "products": products, "docs": docs}
