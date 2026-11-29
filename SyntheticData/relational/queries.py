"""
N:N 자연어 질의 (12개 언어) — 정답은 세계에서 계산합니다
========================================================

틀 14개. 모든 틀에서 '질의에 나온 번호 · 이름의 문서'와 '정답 문서'가 다릅니다(계약번호 → 그 계약의 기성 청구서,
시공사 이름 → 그 현장의 작업허가서 …). 번호 글자 일치만으로는 기준 문서가 먼저 올라오므로, 목표 서식을 고르고
연결을 건너야 맞습니다.

  T01 계약 → 기성 청구         T08 과제 → 집행명세 → 증빙 계산서 (2단)
  T02 기성 청구 → 원 계약      T09 채무자 이름 → 채권 신고 · 채권자 목록
  T03 시공사 → 현장 → 작업허가 (2단)   T10 채무자 이름 → 채권 신고 → 근거 계산서 (2단)
  T04 달 + 현장 이름 → 근로시간 기록   T11 작업자 이름 → 보험 청구 · 심사 통지
  T05 발주 → 입고 검수 · 계산서        T12 제품 이름(질의 언어로 번역) → 시험성적서
  T06 달 + 공급자 → 계산서             T13 배치 → CBAM 보고
  T07 과제 → 집행명세                  T14 현장 이름 → 그 현장 사고의 보험 청구

틀마다 회사 두 곳을 고릅니다: 첫째는 진단(diag), 둘째는 진단에 쓰지 않는 확인(check) 사례입니다. 둘 다 diag 시드
(20260501) 세계 안이며 봉인 holdout(20261126)과는 별개입니다. 슬롯: 번호 · 사람 · 회사 · 현장 이름은 문서 그대로(데이터
언어), 달은 질의 언어 꼴, 제품 이름은 질의 언어로 번역합니다.
"""
from lang import MONTH, PRODUCTS, QUERY_LANGS

T = {
    "T01": {"ko": "{contract_no} 계약의 기성금 청구서", "en": "progress payment claims under contract {contract_no}",
            "ja": "契約 {contract_no} の出来高請求書", "zh-hans": "合同 {contract_no} 的进度款申请单",
            "de": "Abschlagsrechnungen zum Vertrag {contract_no}", "fr": "demandes de paiement d'acompte au titre du contrat {contract_no}",
            "es": "solicitudes de pago parcial del contrato {contract_no}", "it": "richieste di pagamento SAL del contratto {contract_no}",
            "pt": "pedidos de pagamento parcial do contrato {contract_no}", "nl": "termijnfacturen onder contract {contract_no}",
            "cs": "žádosti o průběžnou platbu ke smlouvě {contract_no}", "ar": "مطالبات الدفعات المرحلية بموجب العقد {contract_no}"},
    "T02": {"ko": "기성 청구 {claim_no} 의 원 공사계약서", "en": "the original construction contract for payment claim {claim_no}",
            "ja": "出来高請求 {claim_no} の元の工事請負契約書", "zh-hans": "进度款申请 {claim_no} 对应的原施工合同",
            "de": "der ursprüngliche Bauvertrag zur Abschlagsrechnung {claim_no}",
            "fr": "le contrat de construction d'origine de la demande de paiement {claim_no}",
            "es": "el contrato de obra original de la solicitud de pago {claim_no}",
            "it": "il contratto d'appalto originale della richiesta di pagamento {claim_no}",
            "pt": "o contrato de obra original do pedido de pagamento {claim_no}",
            "nl": "het oorspronkelijke bouwcontract van termijnfactuur {claim_no}",
            "cs": "původní smlouva o dílo k žádosti o platbu {claim_no}", "ar": "عقد الإنشاء الأصلي لمطالبة الدفع {claim_no}"},
    "T03": {"ko": "{contractor} 시공 현장의 안전작업허가서", "en": "permits to work at the site built by {contractor}",
            "ja": "{contractor} が施工する現場の安全作業許可書", "zh-hans": "{contractor} 施工现场的安全作业许可证",
            "de": "Arbeitserlaubnisse auf der Baustelle von {contractor}", "fr": "permis de travail sur le chantier réalisé par {contractor}",
            "es": "permisos de trabajo en la obra que construye {contractor}", "it": "permessi di lavoro nel cantiere realizzato da {contractor}",
            "pt": "autorizações de trabalho na obra executada por {contractor}", "nl": "werkvergunningen op de bouwplaats van {contractor}",
            "cs": "povolení k práci na staveništi, které staví {contractor}", "ar": "تصاريح العمل في الموقع الذي تنفذه {contractor}"},
    "T04": {"ko": "{month} {site} 현장의 주간 근로시간 기록표", "en": "weekly timesheets for the {site} site {month}",
            "ja": "{month}の {site} 現場の週間労働時間記録表", "zh-hans": "{month} {site} 现场的每周工时记录表",
            "de": "Wochenstundennachweise der Baustelle {site} {month}", "fr": "feuilles de temps hebdomadaires du chantier {site} {month}",
            "es": "hojas de horas semanales de la obra {site} {month}", "it": "fogli ore settimanali del cantiere {site} {month}",
            "pt": "folhas de horas semanais da obra {site} {month}", "nl": "weekstaten van de bouwplaats {site} {month}",
            "cs": "týdenní výkazy hodin stavby {site} {month}", "ar": "سجلات ساعات العمل الأسبوعية لموقع {site} {month}"},
    "T05": {"ko": "발주 {po_no} 의 입고 검수서와 계산서", "en": "goods received note and invoice for purchase order {po_no}",
            "ja": "注文 {po_no} の入庫検収書と請求書", "zh-hans": "采购订单 {po_no} 的入库验收单和发票",
            "de": "Wareneingangsschein und Rechnung zur Bestellung {po_no}", "fr": "bon de réception et facture du bon de commande {po_no}",
            "es": "albarán de recepción y factura de la orden de compra {po_no}",
            "it": "bolla di ricevimento e fattura dell'ordine d'acquisto {po_no}",
            "pt": "guia de recebimento e fatura do pedido de compra {po_no}", "nl": "ontvangstbon en factuur bij inkooporder {po_no}",
            "cs": "příjemka a faktura k objednávce {po_no}", "ar": "إشعار الاستلام والفاتورة لأمر الشراء {po_no}"},
    "T06": {"ko": "{month} {supplier} 발행 계산서", "en": "invoices issued by {supplier} {month}",
            "ja": "{month}に {supplier} が発行した請求書", "zh-hans": "{supplier} {month}开具的发票",
            "de": "Rechnungen von {supplier} {month}", "fr": "factures émises par {supplier} {month}",
            "es": "facturas emitidas por {supplier} {month}", "it": "fatture emesse da {supplier} {month}",
            "pt": "faturas emitidas por {supplier} {month}", "nl": "facturen van {supplier} {month}",
            "cs": "faktury vystavené firmou {supplier} {month}", "ar": "الفواتير الصادرة عن {supplier} {month}"},
    "T07": {"ko": "과제 {grant_id} 의 연구비 집행명세서", "en": "expenditure statements for grant {grant_id}",
            "ja": "課題 {grant_id} の研究費執行明細書", "zh-hans": "课题 {grant_id} 的研究经费支出明细",
            "de": "Verwendungsnachweise für das Förderkennzeichen {grant_id}", "fr": "états de dépenses de la subvention {grant_id}",
            "es": "relaciones de gastos de la subvención {grant_id}", "it": "rendiconti di spesa del progetto {grant_id}",
            "pt": "demonstrativos de despesas do projeto {grant_id}", "nl": "bestedingsoverzichten van subsidie {grant_id}",
            "cs": "výkazy čerpání dotace {grant_id}", "ar": "كشوف المصروفات للمنحة {grant_id}"},
    "T08": {"ko": "과제 {grant_id} 연구비로 처리한 계산서", "en": "invoices charged to grant {grant_id}",
            "ja": "課題 {grant_id} の研究費で処理した請求書", "zh-hans": "计入课题 {grant_id} 经费的发票",
            "de": "Rechnungen, die über das Vorhaben {grant_id} abgerechnet wurden", "fr": "factures imputées à la subvention {grant_id}",
            "es": "facturas imputadas a la subvención {grant_id}", "it": "fatture imputate al finanziamento {grant_id}",
            "pt": "faturas lançadas no financiamento {grant_id}", "nl": "facturen geboekt op subsidie {grant_id}",
            "cs": "faktury proplacené z dotace {grant_id}", "ar": "الفواتير المحمّلة على المنحة {grant_id}"},
    "T09": {"ko": "{debtor} 회생 사건의 채권 신고 서류", "en": "insolvency claim documents in the {debtor} case",
            "ja": "{debtor} の再生事件の債権届出書類", "zh-hans": "{debtor} 重整案件的债权申报文件",
            "de": "Unterlagen zur Forderungsanmeldung im Verfahren {debtor}",
            "fr": "documents de déclaration de créance dans la procédure {debtor}",
            "es": "documentos de comunicación de créditos en el concurso de {debtor}",
            "it": "documenti di insinuazione al passivo nella procedura {debtor}",
            "pt": "documentos de habilitação de crédito no processo de {debtor}",
            "nl": "stukken over de schuldvordering in de zaak {debtor}", "cs": "dokumenty o přihlášce pohledávky ve věci {debtor}",
            "ar": "مستندات إثبات الدين في قضية {debtor}"},
    "T10": {"ko": "{debtor} 앞으로 신고한 채권의 근거 계산서", "en": "invoices behind our claim against {debtor}",
            "ja": "{debtor} に届け出た債権の根拠となる請求書", "zh-hans": "我们向 {debtor} 申报债权所依据的发票",
            "de": "Rechnungen, auf denen unsere Forderung gegen {debtor} beruht",
            "fr": "factures à l'origine de notre créance contre {debtor}",
            "es": "facturas en las que se basa nuestro crédito contra {debtor}",
            "it": "fatture su cui si basa il nostro credito verso {debtor}",
            "pt": "faturas que fundamentam o nosso crédito contra {debtor}", "nl": "facturen waarop onze vordering op {debtor} berust",
            "cs": "faktury, na nichž stojí naše pohledávka vůči {debtor}", "ar": "الفواتير التي يستند إليها دَيننا على {debtor}"},
    "T11": {"ko": "{worker} 보험금 청구와 심사 결과", "en": "medical claim and assessment for {worker}",
            "ja": "{worker} の保険金請求と査定結果", "zh-hans": "{worker} 的保险理赔申请和核定结果",
            "de": "Leistungsantrag und Bescheid für {worker}", "fr": "demande de remboursement médical et décision pour {worker}",
            "es": "reclamación médica y resolución de {worker}", "it": "richiesta di rimborso medico ed esito per {worker}",
            "pt": "pedido de reembolso médico e decisão de {worker}", "nl": "declaratie medische kosten en beoordeling voor {worker}",
            "cs": "žádost o úhradu léčebných nákladů a rozhodnutí pro {worker}", "ar": "مطالبة التعويض الطبي وقرار التقييم لـ {worker}"},
    "T12": {"ko": "{product} 시험성적서", "en": "certificate of analysis for {product}", "ja": "{product}の試験成績書",
            "zh-hans": "{product}的检验报告", "de": "Prüfzeugnis für {product}", "fr": "certificat d'analyse pour {product}",
            "es": "certificado de análisis de {product}", "it": "certificato di analisi di {product}",
            "pt": "certificado de análise de {product}", "nl": "analysecertificaat voor {product}",
            "cs": "inspekční certifikát pro {product}", "ar": "شهادة تحليل {product}"},
    "T13": {"ko": "배치 {batch_no} 의 CBAM 배출량 보고서", "en": "CBAM emissions report for batch {batch_no}",
            "ja": "バッチ {batch_no} のCBAM排出量報告書", "zh-hans": "批次 {batch_no} 的CBAM排放报告",
            "de": "CBAM-Emissionsbericht für Charge {batch_no}", "fr": "rapport d'émissions CBAM du lot {batch_no}",
            "es": "informe de emisiones CBAM del lote {batch_no}", "it": "rapporto emissioni CBAM del lotto {batch_no}",
            "pt": "relatório de emissões CBAM do lote {batch_no}", "nl": "CBAM-emissierapport voor batch {batch_no}",
            "cs": "zpráva o emisích CBAM pro šarži {batch_no}", "ar": "تقرير انبعاثات CBAM للدفعة {batch_no}"},
    "T14": {"ko": "{site} 현장에서 다친 작업자의 보험금 청구", "en": "medical claims from workers injured at the {site} site",
            "ja": "{site} 現場で負傷した作業員の保険金請求", "zh-hans": "在 {site} 现场受伤工人的保险理赔",
            "de": "Kostenerstattungsanträge von auf der Baustelle {site} verletzten Arbeitern",
            "fr": "demandes de remboursement des ouvriers blessés sur le chantier {site}",
            "es": "reclamaciones médicas de trabajadores heridos en la obra {site}",
            "it": "richieste di rimborso dei lavoratori infortunati nel cantiere {site}",
            "pt": "pedidos de reembolso de trabalhadores feridos na obra {site}",
            "nl": "declaraties van werknemers die gewond raakten op de bouwplaats {site}",
            "cs": "žádosti o úhradu od dělníků zraněných na stavbě {site}", "ar": "مطالبات التعويض للعمال المصابين في موقع {site}"},
}
KIND = {"T01": "contract→claims", "T02": "claim→contract", "T03": "contractor→site→permits", "T04": "site+month→timesheets",
        "T05": "po→gr+invoice", "T06": "supplier+month→invoices", "T07": "grant→expenses", "T08": "grant→expenses→invoices",
        "T09": "debtor→claim+list", "T10": "debtor→claim→invoices", "T11": "worker→medclaim+assessment",
        "T12": "product(translated)→coa", "T13": "batch→cbam", "T14": "site→injury claims"}


def _docs(world, doc_type):
    return [d for d in world["docs"] if d["doc_type"] == doc_type]


def _month(iso: str) -> int:
    return int(iso.split("-")[1])


def case(world: dict, all_docs: list, tmpl: str) -> dict:
    """{slots, relevant[doc_id]} — 정답은 세계의 연결에서."""
    if tmpl == "T01":
        c = world["contracts"][0]
        return {"slots": {"contract_no": c["number"]},
                "relevant": [d["doc_id"] for d in _docs(world, "PROGRESS_CLAIM") if d["fields"]["contract_no"] == c["number"]]}
    if tmpl == "T02":
        pc = world["claims"][1]
        return {"slots": {"claim_no": pc["number"]},
                "relevant": [d["doc_id"] for d in _docs(world, "CONTRACT") if d["number"] == pc["fields"]["contract_no"]]}
    if tmpl == "T03":
        c = world["contracts"][1]
        sid = c["fields"]["site_id"]
        return {"slots": {"contractor": c["fields"]["contractor"]},
                "relevant": [d["doc_id"] for d in _docs(world, "PTW") if d["fields"]["site_id"] == sid]}
    if tmpl == "T04":
        ts = _docs(world, "TIMESHEET")[1]
        sid, m = ts["fields"]["site_id"], _month(ts["fields"]["week"].split("~")[0])
        return {"slots": {"site": ts["fields"]["site_name"], "month": m},
                "relevant": [d["doc_id"] for d in _docs(world, "TIMESHEET")
                             if d["fields"]["site_id"] == sid and _month(d["fields"]["week"].split("~")[0]) == m]}
    if tmpl == "T05":
        po = world["pos"][1]
        return {"slots": {"po_no": po["number"]},
                "relevant": [d["doc_id"] for d in _docs(world, "GR") + _docs(world, "INVOICE") if d["fields"]["po_no"] == po["number"]]}
    if tmpl == "T06":
        inv = world["invoices"][0]
        m, sup = _month(inv["doc_date"]), inv["fields"]["supplier"]
        return {"slots": {"supplier": sup, "month": m},
                "relevant": [d["doc_id"] for d in _docs(world, "INVOICE")
                             if d["fields"]["supplier"] == sup and _month(d["doc_date"]) == m]}
    if tmpl in ("T07", "T08"):
        g = _docs(world, "GRANT")[0]
        ex = [d for d in _docs(world, "EXPENSE") if d["fields"]["grant_id"] == g["number"]]
        if tmpl == "T07":
            return {"slots": {"grant_id": g["number"]}, "relevant": [d["doc_id"] for d in ex]}
        refs = {r for d in ex for r in d["fields"]["invoice_refs"]}
        return {"slots": {"grant_id": g["number"]}, "relevant": [d["doc_id"] for d in _docs(world, "INVOICE") if d["number"] in refs]}
    if tmpl in ("T09", "T10"):
        debtor = world["debtor"]
        if tmpl == "T09":
            return {"slots": {"debtor": debtor["name"]},
                    "relevant": [d["doc_id"] for d in _docs(world, "CREDITOR_CLAIM") + _docs(world, "CREDITOR_LIST")
                                 if d["fields"]["debtor_id"] == debtor["case"]]}
        refs = {r for d in _docs(world, "CREDITOR_CLAIM") if d["fields"]["debtor_id"] == debtor["case"]
                for r in d["fields"]["invoice_refs"]}
        return {"slots": {"debtor": debtor["name"]}, "relevant": [d["doc_id"] for d in _docs(world, "INVOICE") if d["number"] in refs]}
    if tmpl == "T11":
        w = world["workers"][0]["name"]
        mc = [d for d in _docs(world, "MED_CLAIM") if d["fields"]["insured"] == w]
        nos = {d["number"] for d in mc}
        return {"slots": {"worker": w},
                "relevant": [d["doc_id"] for d in mc] + [d["doc_id"] for d in _docs(world, "ASSESSMENT") if d["fields"]["claim_no"] in nos]}
    if tmpl == "T12":
        prod = world["products"][0]
        return {"slots": {"product_rec": prod},
                "relevant": [d["doc_id"] for d in all_docs if d["doc_type"] == "COA" and d["fields"]["product"] in prod.values()]}
    if tmpl == "T13":
        coa = _docs(world, "COA")[1]
        b = coa["fields"]["batch_no"]
        return {"slots": {"batch_no": b}, "relevant": [d["doc_id"] for d in _docs(world, "CBAM") if d["fields"]["batch_no"] == b]}
    if tmpl == "T14":
        site = world["sites"][1]
        return {"slots": {"site": site["name"]},
                "relevant": [d["doc_id"] for d in _docs(world, "MED_CLAIM") if d["fields"]["incident_site"] == site["site_id"]]}
    raise KeyError(tmpl)


def fill(tmpl: str, lang: str, slots: dict) -> str:
    s = dict(slots)
    if "month" in s:
        s["month"] = MONTH[lang](s["month"])
    if "product_rec" in s:
        s["product"] = s.pop("product_rec")[lang]
    return T[tmpl][lang].format(**s)


def build(worlds: list) -> list:
    keys = [w["company"]["key"] for w in worlds]
    by = {w["company"]["key"]: w for w in worlds}
    all_docs = [d for w in worlds for d in w["docs"]]
    out = []
    for tmpl in sorted(T):
        n = int(tmpl[1:])
        for split, key in (("diag", keys[n % 4]), ("check", keys[(n + 2) % 4])):
            w = by[key]
            c = case(w, all_docs, tmpl)
            assert c["relevant"], (tmpl, key)
            for lang in QUERY_LANGS:
                out.append({"id": f"{tmpl}-{key}-{lang}", "template": tmpl, "kind": KIND[tmpl], "split": split, "company": key,
                            "data_lang": w["company"]["lang"], "lang": lang, "query": fill(tmpl, lang, c["slots"]),
                            "relevant": c["relevant"]})
    return out


def validate(queries: list) -> None:
    assert all(set(T[t]) == set(QUERY_LANGS) for t in T), "every template needs all 12 query languages"
    assert all(set(p) >= set(QUERY_LANGS) for p in PRODUCTS)
    ids = [q["id"] for q in queries]
    assert len(ids) == len(set(ids))
