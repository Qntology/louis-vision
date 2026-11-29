"""
렌더러: 세계 문서 → 실제 업무 서식 파일 + 정답
===============================================

형식은 서식 · 회사마다 돌아갑니다(hwpx · docx · xlsx · pdf · html · mhtml · xls(위장 HTML) · xml). 같은 서식이라도
변형(variant 0 · 1)마다 라벨 · 날짜 · 금액 표기와 배치가 다릅니다:

  표(라벨 칸 | 값 칸) · '라벨: 값' 줄 · 머리글 행 + 값 행(xlsx · html) · 원소 이름(xml)

정답에는 화면에 보인 값과 같은 뜻의 정규 값(ISO 날짜 · 숫자 · 참거짓 · 목록)을 둡니다. 엑셀 변형 하나는 금액을
천 단위로 적고 '(단위: 천원)' 을 붙입니다(정답은 원 단위 그대로) — 단위 배율을 읽는지 잽니다.
zip 항목 시각 · 순서와 PDF(rl_config.invariant)를 고정해 같은 세계면 같은 바이트입니다.
"""
import hashlib
import io
import zipfile
from xml.sax.saxutils import escape

import lang as Lg
from world import REQUIRED

FORMATS = {  # 회사 순서(hanbit · northgate · minato · rheinwerk)대로
    "CONTRACT": ["hwpx", "docx", "pdf", "docx"],
    "PROGRESS_CLAIM": ["xlsx", "xlsx", "pdf", "xlsx"],
    "PAYMENT_CERT": ["hwpx", "docx", "pdf", "pdf"],
    "GRANT": ["hwpx", "pdf", "docx", "pdf"],
    "EXPENSE": ["xlsx", "mhtml", "xlsx", "html"],
    "CREDITOR_CLAIM": ["hwpx", "docx", "pdf", "docx"],
    "CREDITOR_LIST": ["xlsx", "pdf", "xlsx", "xls"],
    "PO": ["xlsx", "html", "pdf", "xlsx"],
    "GR": ["pdf", "xlsx", "mhtml", "pdf"],
    "INVOICE": ["xml", "pdf", "xml", "pdf"],
    "MED_CLAIM": ["hwpx", "pdf", "docx", "docx"],
    "ASSESSMENT": ["pdf", "docx", "pdf", "docx"],
    "COA": ["pdf", "pdf", "xlsx", "docx"],
    "CBAM": ["xml", "xlsx", "xml", "xml"],
    "PTW": ["hwpx", "docx", "hwpx", "docx"],
    "TIMESHEET": ["xlsx", "mhtml", "xlsx", "xlsx"],
}

FIELDS = {
    "CONTRACT": ["contract_no", "doc_date", "contractor", "site_name", "site_id", "contract_sum", "period"],
    "PROGRESS_CLAIM": ["claim_no", "doc_date", "contract_no", "round", "progress_pct", "claimed_amount"],
    "PAYMENT_CERT": ["cert_no", "doc_date", "claim_no", "approved_amount"],
    "GRANT": ["grant_id", "doc_date", "grant_title", "agency", "pi", "budget"],
    "EXPENSE": ["statement_no", "doc_date", "grant_id", "period_month", "invoice_total", "card_ledger_total", "invoice_refs"],
    "CREDITOR_CLAIM": ["filing_no", "doc_date", "court", "debtor_id", "debtor_name", "creditor", "principal_krw", "invoice_refs"],
    "CREDITOR_LIST": ["list_no", "doc_date", "court", "debtor_id", "debtor_name", "creditor_count", "total_principal"],
    "PO": ["po_no", "doc_date", "supplier", "biz_no", "item", "qty", "unit_price", "amount"],
    "GR": ["gr_no", "doc_date", "po_no", "supplier", "item", "gr_qty"],
    "INVOICE": ["invoice_no", "doc_date", "supplier", "biz_no", "po_no", "item", "invoice_qty", "unit_price", "amount"],
    "MED_CLAIM": ["med_claim_no", "doc_date", "policy_no", "insured", "gov_id", "hospital", "incident_site", "claimed"],
    "ASSESSMENT": ["assess_no", "doc_date", "claim_no", "insured", "policy_limit", "assessed_amount"],
    "COA": ["coa_no", "doc_date", "batch_no", "product", "po_no", "coa_passed"],
    "CBAM": ["decl_no", "doc_date", "batch_no", "product", "tonnes", "cbam_embedded_co2"],
    "PTW": ["permit_no", "doc_date", "site_id", "site_name", "work_type", "work_date", "supervisor", "permit_signed"],
    "TIMESHEET": ["sheet_no", "doc_date", "site_id", "site_name", "worker", "week", "work_hours_week"],
}
EXTRA_LABELS = {
    "list_no": {"ko": ["목록번호", "관리번호"], "en": ["Schedule No.", "Schedule ref."], "ja": ["一覧表番号", "管理番号"],
                "de": ["Verzeichnis-Nr.", "Az. Verzeichnis"]},
    "coa_no": {"ko": ["성적서 번호", "시험번호"], "en": ["Certificate No.", "CoA No."], "ja": ["成績書番号", "試験番号"],
               "de": ["Zeugnis-Nr.", "Prüf-Nr."]},
}
LABEL_KEY = {("ASSESSMENT", "claim_no"): "med_claim_no", ("PROGRESS_CLAIM", "doc_date"): "doc_date",
             ("COA", "doc_date"): "doc_date", ("PTW", "doc_date"): "doc_date"}
MONEY = {"contract_sum", "claimed_amount", "approved_amount", "budget", "invoice_total", "card_ledger_total", "principal_krw",
         "total_principal", "unit_price", "amount", "claimed", "policy_limit", "assessed_amount"}
DATES = {"doc_date", "work_date"}
RANGES = {"period", "week"}
INTS = {"round", "qty", "gr_qty", "invoice_qty", "creditor_count", "work_hours_week", "tonnes"}
XML_TAG = {
    "invoice_no": "InvoiceNumber", "doc_date": "IssueDate", "supplier": "SupplierName", "biz_no": "SupplierRegistrationId",
    "po_no": "PurchaseOrderReference", "item": "ItemName", "invoice_qty": "InvoicedQuantity", "unit_price": "UnitPrice",
    "amount": "TotalAmount", "decl_no": "ReportId", "batch_no": "BatchId", "product": "GoodsDescription",
    "tonnes": "NetMassTonnes", "cbam_embedded_co2": "EmbeddedEmissionsTCO2e",
}
# 내부 규칙: 정답에 남기는 필수 필드 (pack 의 required_fields 이름 → 이 서식의 필드 키)
REQ_ALIAS = {("MED_CLAIM", "claim_no"): "med_claim_no"}


SHIFT = False  # generate_relational.py --label-shift: 필수 · 연결 필드 라벨을 Lg.LABELS_SHIFT 로 (탐침 세트)


def variant(doc_id: str) -> int:
    return int(hashlib.sha256(doc_id.encode()).hexdigest(), 16) % 2


def label(doc_type: str, field: str, lang: str, v: int) -> str:
    if field == "gov_id":
        return Lg.GOV_ID[lang][0]
    key = LABEL_KEY.get((doc_type, field), field)
    if SHIFT and key in Lg.LABELS_SHIFT:
        return Lg.LABELS_SHIFT[key][lang]
    table = Lg.LABELS.get(key) or EXTRA_LABELS[key]
    return table[lang][v]


def display(rec: dict, field: str, v: int, thousands: bool = False) -> str:
    f, L = rec["fields"], rec["data_lang"]
    if field == "doc_date":
        return Lg.fmt_date(rec["doc_date"], L, v)
    val = f.get(field)
    cur = f.get("currency")
    if field in MONEY:
        if thousands:
            return Lg.fmt_number(round(val / 1000), L)
        return Lg.fmt_money(val, cur, L, v)
    if field in DATES:
        return Lg.fmt_date(val, L, v)
    if field in RANGES:
        a, b = val.split("~")
        return f"{Lg.fmt_date(a, L, v)} ~ {Lg.fmt_date(b, L, v)}"
    if field == "period_month":
        return Lg.fmt_month(val, L)
    if field == "progress_pct":
        return Lg.fmt_pct(val, L)
    if field == "cbam_embedded_co2":
        return Lg.fmt_number(val, L, 2)
    if field in INTS:
        return Lg.fmt_number(val, L)
    if field == "permit_signed":
        return Lg.SIGNED[L][0 if val else 1]
    if field == "coa_passed":
        return Lg.PASS[L][0 if val else 1]
    if field == "invoice_refs":
        return ", ".join(val)
    return str(val)


def canonical(rec: dict, field: str):
    if field == "doc_date":
        return rec["doc_date"]
    return rec["fields"].get(field)


def stale_ref(number: str) -> str:
    """같은 꼴의 다른 번호(참고 문구의 방해물)."""
    head, _, tail = number.rpartition("-")
    digits = "".join(c for c in tail if c.isdigit())
    if digits:
        new = str((int(digits) * 7 + 13) % (10 ** len(digits))).zfill(len(digits))
        return f"{head}-{tail.replace(digits, new)}" if head else tail.replace(digits, new)
    return number + "-OLD"


def content(rec: dict, company: dict, v: int, thousands: bool = False):
    L, dt = rec["data_lang"], rec["doc_type"]
    rows = []
    for field in FIELDS[dt]:
        if rec["fields"].get(field) is None and field != "doc_date":
            continue
        rows.append((label(dt, field, L, v), display(rec, field, v, thousands and field in MONEY), field))
    title = Lg.TITLES[dt][L]
    issuer = f"{Lg.LABELS['issuer'][L][v]}: {company['name']}"
    note = Lg.NOTE[L].format(ref=stale_ref(rec["number"])) if v == 0 else None
    extra = None
    if dt == "CREDITOR_LIST":
        head = [Lg.LABELS["creditor"][L][v], Lg.LABELS["principal_krw"][L][v]]
        extra = [head] + [[n, Lg.fmt_money(a, rec["fields"]["currency"], L, v)] for n, a in rec["fields"]["creditor_rows"]]
    return title, issuer, rows, extra, note, Lg.FOOTERS[L]


# ── 쓰기 도구 (결정론적 zip) ──
def zip_bytes(entries, stored=()) -> bytes:
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as z:
        for name, data in entries:
            info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_STORED if name in stored else zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            z.writestr(info, data if isinstance(data, bytes) else data.encode("utf-8"), compresslevel=9)
    return buf.getvalue()


def _wp(text: str) -> str:
    return f'<w:p><w:r><w:t xml:space="preserve">{escape(text)}</w:t></w:r></w:p>'


def _wtbl(rows) -> str:
    cols = max(len(r) for r in rows)
    grid = "".join('<w:gridCol w:w="3600"/>' for _ in range(cols))
    body = "".join("<w:tr>" + "".join(f"<w:tc><w:tcPr><w:tcW w:w=\"3600\" w:type=\"dxa\"/></w:tcPr>{_wp(c)}</w:tc>" for c in r)
                   + "</w:tr>" for r in rows)
    return f'<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{body}</w:tbl>'


def docx(blocks) -> bytes:
    body = "".join(_wp(b[1]) if b[0] == "p" else _wtbl(b[1]) for b in blocks)
    doc = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
           '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>'
           f'{body}<w:sectPr/></w:body></w:document>')
    ct = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
          '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
          '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
          '<Default Extension="xml" ContentType="application/xml"/>'
          '<Override PartName="/word/document.xml" '
          'ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
    rels = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" '
            'Target="word/document.xml"/></Relationships>')
    return zip_bytes([("[Content_Types].xml", ct), ("_rels/.rels", rels), ("word/document.xml", doc)])


def _col(i: int) -> str:
    s = ""
    i += 1
    while i:
        i, r = divmod(i - 1, 26)
        s = chr(65 + r) + s
    return s


def xlsx(rows, sheet_name: str) -> bytes:
    out = []
    for r, row in enumerate(rows, 1):
        cells = []
        for c, v in enumerate(row):
            ref = f"{_col(c)}{r}"
            if isinstance(v, (int, float)) and not isinstance(v, bool):
                cells.append(f'<c r="{ref}"><v>{v}</v></c>')
            elif v not in (None, ""):
                cells.append(f'<c r="{ref}" t="inlineStr"><is><t xml:space="preserve">{escape(str(v))}</t></is></c>')
        out.append(f'<row r="{r}">{"".join(cells)}</row>')
    sheet = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
             '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
             f'<sheetData>{"".join(out)}</sheetData></worksheet>')
    wb = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
          '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
          'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
          f'<sheets><sheet name="{escape(sheet_name)}" sheetId="1" r:id="rId1"/></sheets></workbook>')
    wbrels = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
              '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
              '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" '
              'Target="worksheets/sheet1.xml"/></Relationships>')
    ct = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
          '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
          '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
          '<Default Extension="xml" ContentType="application/xml"/>'
          '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
          '<Override PartName="/xl/worksheets/sheet1.xml" '
          'ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>')
    rels = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" '
            'Target="xl/workbook.xml"/></Relationships>')
    return zip_bytes([("[Content_Types].xml", ct), ("_rels/.rels", rels), ("xl/workbook.xml", wb),
                      ("xl/_rels/workbook.xml.rels", wbrels), ("xl/worksheets/sheet1.xml", sheet)])


def _hp(text: str) -> str:
    return f'<hp:p paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>{escape(text)}</hp:t></hp:run></hp:p>'


def _htbl(rows) -> str:
    cols = max(len(r) for r in rows)
    trs = []
    for ri, row in enumerate(rows):
        tcs = "".join(f'<hp:tc><hp:subList>{_hp(c)}</hp:subList><hp:cellAddr colAddr="{ci}" rowAddr="{ri}"/>'
                      f'<hp:cellSpan colSpan="1" rowSpan="1"/><hp:cellSz width="12000" height="1000"/></hp:tc>'
                      for ci, c in enumerate(row))
        trs.append(f"<hp:tr>{tcs}</hp:tr>")
    return (f'<hp:p paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:tbl rowCnt="{len(rows)}" colCnt="{cols}">'
            f'{"".join(trs)}</hp:tbl></hp:run></hp:p>')


def hwpx(blocks) -> bytes:
    body = "".join(_hp(b[1]) if b[0] == "p" else _htbl(b[1]) for b in blocks)
    sec = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
           '<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" '
           'xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph">' + body + "</hs:sec>")
    hpf = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
           '<opf:package xmlns:opf="http://www.idpf.org/2007/opf/" version="" unique-identifier="" id="">'
           '<opf:manifest><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/></opf:manifest>'
           '<opf:spine><opf:itemref idref="section0"/></opf:spine></opf:package>')
    container = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                 '<ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container"><ocf:rootfiles>'
                 '<ocf:rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/>'
                 '</ocf:rootfiles></ocf:container>')
    return zip_bytes([("mimetype", "application/hwp+zip"), ("META-INF/container.xml", container),
                      ("Contents/content.hpf", hpf), ("Contents/section0.xml", sec)], stored=("mimetype",))


def html_page(title: str, blocks) -> str:
    parts = [f"<h1>{escape(title)}</h1>"]
    for b in blocks:
        if b[0] == "p":
            parts.append(f"<p>{escape(b[1])}</p>")
        else:
            trs = "".join("<tr>" + "".join(f"<td>{escape(c)}</td>" for c in r) + "</tr>" for r in b[1])
            parts.append(f'<table border="1">{trs}</table>')
    return ('<!DOCTYPE html><html><head><meta charset="utf-8"><title>' + escape(title) + "</title></head><body>"
            + "".join(parts) + "</body></html>")


def mhtml(page: str, name: str) -> bytes:
    b = "----=_NextPart_LV_0001"
    return ("MIME-Version: 1.0\r\n"
            f'Content-Type: multipart/related; boundary="{b}"; type="text/html"\r\n\r\n'
            f"--{b}\r\nContent-Type: text/html; charset=\"utf-8\"\r\nContent-Transfer-Encoding: 8bit\r\n"
            f"Content-Location: file:///C:/portal/{name}.htm\r\n\r\n{page}\r\n--{b}--\r\n").encode("utf-8")


_FONTS = {}


def _font(lang: str) -> str:
    from reportlab.pdfbase import pdfmetrics
    from reportlab.pdfbase.ttfonts import TTFont
    name, path = {"ko": ("lv-ko", "C:/Windows/Fonts/malgun.ttf"), "ja": ("lv-ja", "C:/Windows/Fonts/YuGothM.ttc")}.get(
        lang, ("lv-latin", "C:/Windows/Fonts/arial.ttf"))
    if name not in _FONTS:
        pdfmetrics.registerFont(TTFont(name, path, subfontIndex=0))
        _FONTS[name] = True
    return name


def pdf(lang: str, title: str, lines, kv) -> bytes:
    from reportlab import rl_config
    rl_config.invariant = 1
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    buf = io.BytesIO()
    c = canvas.Canvas(buf, pagesize=A4, pageCompression=0)
    font = _font(lang)
    y = 800
    c.setFont(font, 16)
    c.drawString(56, y, title)
    y -= 34
    for kind, a, b in kv:
        c.setFont(font, 10)
        if kind == "kv":
            c.drawString(56, y, a)
            c.drawString(250, y, b)
        elif kind == "row":
            for i, cell in enumerate(a):
                c.drawString(56 + 220 * i, y, cell)
        else:
            c.drawString(56, y, a)
        y -= 18
    for text in lines:
        c.setFont(font, 8)
        y -= 6
        c.drawString(56, y, text)
        y -= 12
    c.showPage()
    c.save()
    return buf.getvalue()


def xml_doc(rec: dict, title: str, note) -> bytes:
    L = rec["data_lang"]
    root = {"INVOICE": "TaxInvoice", "CBAM": "CbamQuarterlyReport"}.get(rec["doc_type"], "Document")
    parts = [f'<?xml version="1.0" encoding="UTF-8"?>\n<{root} lang="{L}">', f"  <Title>{escape(title)}</Title>"]
    for field in FIELDS[rec["doc_type"]]:
        val = canonical(rec, field)
        if val is None:
            continue
        tag = XML_TAG.get(field, "".join(p.capitalize() for p in field.split("_")))
        if isinstance(val, bool):
            val = "true" if val else "false"
        parts.append(f"  <{tag}>{escape(str(val))}</{tag}>")
    if "currency" in rec["fields"]:
        parts.append(f"  <CurrencyCode>{rec['fields']['currency']}</CurrencyCode>")
    if note:
        parts.append(f"  <Remark>{escape(note)}</Remark>")
    parts.append(f"</{root}>\n")
    return "\n".join(parts).encode("utf-8")


def render(rec: dict, company: dict, ci: int):
    """→ (확장자, 바이트, 배치 이름)"""
    fmt = FORMATS[rec["doc_type"]][ci]
    v = variant(rec["doc_id"])
    L = rec["data_lang"]
    thousands = fmt == "xlsx" and v == 1 and L == "ko" and any(f in MONEY for f in FIELDS[rec["doc_type"]])
    title, issuer, rows, extra, note, footer = content(rec, company, v, thousands)
    tail = ([note] if note else []) + footer
    if fmt == "xml":
        return "xml", xml_doc(rec, title, note), "xml-elements"
    if fmt == "pdf":
        kv = [("text", issuer, "")] + [("kv", a, b) for a, b, _ in rows]
        if extra:
            kv += [("text", "", "")] + [("row", r, "") for r in extra]
        return "pdf", pdf(L, title, tail, kv), "pdf-columns"
    if fmt == "xlsx":
        if v == 0:
            sheet = [[title], [issuer], []] + [[a, b] for a, b, _ in rows]
            layout = "xlsx-kv"
        else:
            sheet = [[title], [Lg.UNIT_NOTE[L]] if thousands else [issuer], [a for a, _, _ in rows], [b for _, b, _ in rows]]
            layout = "xlsx-grid-thousands" if thousands else "xlsx-grid"
        if extra:
            sheet += [[]] + extra
        sheet += [[]] + [[t] for t in tail]
        return "xlsx", xlsx(sheet, title[:31]), layout
    blocks = [("p", title), ("p", issuer)]
    if v == 0 or fmt in ("html", "mhtml", "xls"):
        blocks.append(("table", [[a, b] for a, b, _ in rows]))
        layout = "table"
    else:
        blocks += [("p", f"{a}: {b}") for a, b, _ in rows]
        layout = "label-lines"
    if extra:
        blocks.append(("table", extra))
    blocks += [("p", t) for t in tail]
    if fmt == "docx":
        return "docx", docx(blocks), f"docx-{layout}"
    if fmt == "hwpx":
        return "hwpx", hwpx(blocks), f"hwpx-{layout}"
    page = html_page(title, blocks[1:])
    if fmt == "mhtml":
        return "mhtml", mhtml(page, rec["doc_id"]), "mhtml-table"
    return fmt, page.encode("utf-8"), f"{fmt}-table"


def truth(rec: dict, fmt: str, layout: str) -> dict:
    """정답: 보인 필드의 정규 값 · 필수 필드 · 연결."""
    fields = {}
    for field in FIELDS[rec["doc_type"]]:
        val = canonical(rec, field)
        if val is not None:
            fields[field] = val
    req = {}
    for name in REQUIRED[rec["pack"]]:
        key = REQ_ALIAS.get((rec["doc_type"], name), name)
        if key in fields:
            req[name] = fields[key]
    return {"doc_id": rec["doc_id"], "company": rec["company"], "data_lang": rec["data_lang"], "doc_type": rec["doc_type"],
            "pack": rec["pack"], "pack_code": rec["pack_code"], "format": fmt, "layout": layout, "number": rec["number"],
            "fields": fields, "required": req, "links": rec["links"]}
