//! Labeled field reading for business documents (Tier 1, zero-network): the document kind from its title, label–value
//! pairs from parsed plain text, a multilingual field lexicon (ko · en · ja · de) per document kind, and value
//! normalisation (local dates → ISO, money / quantities with unit multipliers, signed / pass words → `true` / `false`).
//!
//! Pairs are read from the shapes office parsers emit: two-cell table rows (`label | value`), header rows followed by a
//! value row (`a | b | c` then `1 | 2 | 3`), `label: value` lines, XML elements (`<Tag>value</Tag>`), and PDF text lines
//! that start with a known label (`Invoice No. INV-26-1`). Labels are compared after lowercasing and dropping spaces and
//! punctuation, so `Payment claim ref.` and `payment claim ref` are the same label.

use std::collections::BTreeMap;

/// `(kind, pack code, title terms)`. The longest matching term wins, so `abschlagsrechnung` beats `rechnung` and
/// `出来高請求書` beats `請求書`.
const KINDS: &[(&str, &str, &[&str])] = &[
    ("contract", "DOM-01", &["공사도급계약서", "도급계약서", "공사계약서", "construction contract", "building contract",
                             "工事請負契約書", "請負契約書", "bauvertrag", "werkvertrag"]),
    ("progress_claim", "DOM-01", &["기성금 청구서", "기성청구서", "기성 청구서", "progress payment claim", "payment application",
                                   "interim payment claim", "出来高請求書", "abschlagsrechnung", "abschlagszahlungsantrag"]),
    ("payment_cert", "DOM-01", &["기성금 지급확인서", "지급확인서", "payment certificate", "支払確認書", "出来高支払確認書",
                                 "zahlungsbestätigung"]),
    ("grant", "DOM-02", &["연구개발과제 협약서", "과제 협약서", "협약서", "grant agreement", "研究開発委託契約書", "委託契約書",
                          "fördervereinbarung", "zuwendungsvertrag"]),
    ("expense", "DOM-02", &["연구비 집행명세서", "집행명세서", "expenditure statement", "statement of expenditure", "研究費執行明細書",
                            "執行明細書", "mittelverwendungsnachweis", "verwendungsnachweis"]),
    ("creditor_claim", "DOM-03", &["회생채권 신고서", "채권신고서", "채권 신고서", "proof of debt", "proof of claim", "再生債権届出書",
                                   "債権届出書", "forderungsanmeldung"]),
    ("creditor_list", "DOM-03", &["회생채권자 목록", "채권자 목록", "schedule of creditors", "list of creditors", "再生債権者一覧表",
                                  "債権者一覧表", "gläubigerverzeichnis"]),
    ("purchase_order", "DOM-04", &["발주서", "주문서", "purchase order", "注文書", "発注書", "bestellung"]),
    ("goods_receipt", "DOM-04", &["입고 검수서", "입고검수서", "검수서", "입고증", "goods received note", "goods receipt note",
                                  "入庫検収書", "検収書", "wareneingangsschein"]),
    ("invoice", "DOM-04", &["전자세금계산서", "세금계산서", "계산서", "supplier invoice", "invoice", "請求書", "eingangsrechnung",
                            "rechnung"]),
    ("medical_claim", "DOM-05", &["실손의료보험금 청구서", "보험금 청구서", "medical expenses claim", "medical claim", "医療保険金請求書",
                                  "保険金請求書", "antrag auf kostenerstattung", "kostenerstattungsantrag"]),
    ("claim_assessment", "DOM-05", &["보험금 심사결과 통지서", "심사결과 통지서", "claim assessment notice", "assessment notice",
                                     "保険金査定結果通知書", "査定結果通知書", "leistungsbescheid"]),
    ("analysis_certificate", "DOM-06", &["시험성적서", "성적서", "certificate of analysis", "mill test certificate", "試験成績書",
                                         "成績書", "prüfzeugnis", "werkszeugnis"]),
    ("cbam_report", "DOM-06", &["cbam"]),
    ("permit_to_work", "DOM-07", &["안전작업허가서", "작업허가서", "permit to work", "work permit", "安全作業許可書", "作業許可書",
                                   "arbeitserlaubnisschein", "arbeitserlaubnis"]),
    ("timesheet", "DOM-07", &["근로시간 기록표", "근무시간 기록표", "timesheet", "time sheet", "労働時間記録表", "勤務表",
                              "stundennachweis", "stundenzettel"]),
];

/// Labels shared by every kind.
const COMMON: &[(&str, &[&str])] = &[
    ("doc_date", &["작성일", "작성일자", "발행일", "발행일자", "일자", "date", "date of issue", "issue date", "作成日", "発行日", "日付",
                   "datum", "ausstellungsdatum", "issuedate"]),
];

const SITE: &[(&str, &[&str])] = &[
    ("site_id", &["현장코드", "현장 ID", "현장번호", "site id", "site code", "現場コード", "現場ID", "baustellen-id", "baustellencode"]),
    ("site_name", &["공사명", "현장명", "project", "site", "project name", "工事名", "現場名", "bauvorhaben", "baustelle"]),
];
const CONTRACT_REF: &[&str] = &["계약번호", "도급계약 번호", "관련 계약", "contract no", "contract number", "contract reference",
                                "契約番号", "請負契約番号", "vertragsnummer", "vertrags-nr", "zum vertrag"];
const CLAIM_REF: &[&str] = &["청구번호", "기성 청구번호", "claim no", "payment claim ref", "claim reference", "請求番号", "出来高請求番号",
                             "rechnungsnummer", "abschlags-nr"];
const GRANT_REF: &[&str] = &["과제번호", "협약 과제번호", "grant id", "grant reference", "grant no", "課題番号", "研究課題番号",
                             "förderkennzeichen", "fkz"];
const PO_REF: &[&str] = &["발주번호", "주문번호", "po no", "purchase order", "order no", "注文番号", "発注番号", "bestellnummer",
                          "bestell-nr", "purchaseorderreference"];
const SUPPLIER: &[&str] = &["공급자", "공급사", "거래처", "supplier", "vendor", "仕入先", "取引先", "lieferant", "lieferfirma", "suppliername"];
const ITEM: &[&str] = &["품목", "품명", "item", "description", "品目", "品名", "artikel", "bezeichnung", "itemname"];
const UNIT_PRICE: &[&str] = &["단가", "공급단가", "unit price", "price per unit", "単価", "単位価格", "einzelpreis", "stückpreis", "unitprice"];
const AMOUNT: &[&str] = &["합계금액", "공급가액", "total", "amount", "合計金額", "金額", "gesamtbetrag", "summe", "totalamount"];
const BIZ_NO: &[&str] = &["사업자등록번호", "등록번호", "company no", "registration no", "登録番号", "適格請求書発行事業者登録番号",
                          "ust-idnr", "steuernummer", "supplierregistrationid"];
const INVOICE_REFS: &[&str] = &["관련 계산서", "증빙 계산서 번호", "invoices", "supporting invoices", "関連請求書", "証憑請求書番号",
                                "zugehörige rechnungen", "belegrechnungen"];
const COURT: &[&str] = &["관할 법원", "법원", "court", "管轄裁判所", "裁判所", "gericht", "insolvenzgericht"];
const DEBTOR_ID: &[&str] = &["사건번호", "회생사건 번호", "case no", "case number", "事件番号", "再生事件番号", "aktenzeichen", "verfahrens-az"];
const DEBTOR_NAME: &[&str] = &["채무자", "채무자 상호", "debtor", "debtor company", "再生債務者", "債務者", "schuldnerin", "schuldner"];
const MED_CLAIM_REF: &[&str] = &["청구번호", "접수번호", "claim no", "claim reference", "請求番号", "受付番号", "schadennummer", "antragsnummer"];
const INSURED: &[&str] = &["피보험자", "청구인", "insured person", "claimant", "被保険者", "請求者", "versicherte person", "antragsteller/in"];
const BATCH: &[&str] = &["배치번호", "로트번호", "batch no", "lot number", "バッチ番号", "ロット番号", "chargennummer", "charge", "batchid"];
const PRODUCT: &[&str] = &["제품명", "품명", "product", "material", "製品名", "品名", "produkt", "werkstoff", "goodsdescription"];

/// `(kind, field, labels)` for the fields that belong to one kind.
const KIND_FIELDS: &[(&str, &str, &[&str])] = &[
    ("contract", "contract_no", CONTRACT_REF),
    ("contract", "doc_date", &["계약일", "계약 체결일", "contract date", "date of agreement", "契約日", "締結日", "vertragsdatum"]),
    ("contract", "contractor", &["수급인", "시공사", "수급업체", "contractor", "main contractor", "請負者", "施工会社", "請負人",
                                 "auftragnehmer", "bauunternehmen"]),
    ("contract", "contract_sum", &["계약금액", "총 도급금액", "도급금액", "contract sum", "contract amount", "total contract amount",
                                   "contract price", "契約金額", "請負代金額", "vertragssumme", "auftragssumme"]),
    ("contract", "period", &["공사기간", "공기", "construction period", "term", "contract period", "工期", "工事期間", "bauzeit",
                             "ausführungszeitraum"]),
    ("progress_claim", "claim_no", CLAIM_REF),
    ("progress_claim", "contract_no", CONTRACT_REF),
    ("progress_claim", "round", &["회차", "기성 회차", "claim round", "stage", "round", "回次", "出来高回", "abschlag", "teilzahlung nr"]),
    ("progress_claim", "progress_pct", &["공정률", "누계 공정률", "progress", "cumulative progress", "進捗率", "累計出来高率",
                                         "baufortschritt", "leistungsstand"]),
    ("progress_claim", "claimed_amount", &["청구금액", "금회 청구액", "amount claimed", "this claim", "claimed amount", "請求金額",
                                           "今回請求額", "rechnungsbetrag", "abschlagsbetrag"]),
    ("payment_cert", "cert_no", &["확인번호", "지급확인 번호", "certificate no", "cert ref", "確認番号", "支払確認番号", "bestätigungs-nr",
                                  "beleg-nr"]),
    ("payment_cert", "claim_no", CLAIM_REF),
    ("payment_cert", "approved_amount", &["지급승인액", "확정 지급액", "approved amount", "certified amount", "支払承認額", "確定支払額",
                                          "freigegebener betrag", "bestätigter betrag"]),
    ("grant", "grant_id", GRANT_REF),
    ("grant", "grant_title", &["과제명", "연구과제명", "project title", "research project", "課題名", "研究課題名", "projekttitel", "vorhaben"]),
    ("grant", "agency", &["전문기관", "지원기관", "funding body", "funder", "funding agency", "委託機関", "配分機関", "projektträger",
                          "fördergeber"]),
    ("grant", "pi", &["연구책임자", "과제책임자", "principal investigator", "project lead", "研究代表者", "研究責任者", "projektleitung",
                      "projektleiter/in", "projektleiter"]),
    ("grant", "budget", &["총 연구비", "협약금액", "total award", "grant amount", "総研究費", "委託金額", "fördersumme", "gesamtbudget"]),
    ("expense", "statement_no", &["명세서 번호", "집행번호", "statement no", "expenditure ref", "明細書番号", "執行番号", "nachweis-nr",
                                  "buchungs-nr"]),
    ("expense", "grant_id", GRANT_REF),
    ("expense", "period_month", &["집행월", "정산월", "month", "reporting month", "執行月", "精算月", "monat", "abrechnungsmonat"]),
    ("expense", "invoice_total", &["세금계산서 합계", "증빙 합계", "invoice total", "invoices subtotal", "請求書合計", "証憑合計",
                                   "rechnungssumme", "summe rechnungen"]),
    ("expense", "card_ledger_total", &["법인카드 합계", "카드 사용 합계", "corporate card total", "card ledger total", "法人カード合計",
                                       "カード利用合計", "firmenkarte gesamt", "kartenumsätze gesamt"]),
    ("expense", "invoice_refs", INVOICE_REFS),
    ("creditor_claim", "filing_no", &["신고번호", "접수번호", "filing no", "proof reference", "届出番号", "受付番号", "anmelde-nr",
                                      "anmeldenummer"]),
    ("creditor_claim", "court", COURT),
    ("creditor_claim", "debtor_id", DEBTOR_ID),
    ("creditor_claim", "debtor_name", DEBTOR_NAME),
    ("creditor_claim", "creditor", &["채권자", "신고인", "creditor", "claimant", "債権者", "届出人", "gläubiger", "anmeldende gläubigerin"]),
    ("creditor_claim", "principal_krw", &["채권 원금", "원금", "principal", "principal amount", "債権元本", "元本", "hauptforderung",
                                          "forderungsbetrag"]),
    ("creditor_claim", "invoice_refs", INVOICE_REFS),
    ("creditor_list", "list_no", &["목록번호", "관리번호", "schedule no", "schedule ref", "一覧表番号", "管理番号", "verzeichnis-nr",
                                   "az verzeichnis"]),
    ("creditor_list", "court", COURT),
    ("creditor_list", "debtor_id", DEBTOR_ID),
    ("creditor_list", "debtor_name", DEBTOR_NAME),
    ("creditor_list", "creditor_count", &["채권자 수", "신고 채권자 수", "number of creditors", "creditors", "債権者数", "届出債権者数",
                                          "anzahl gläubiger", "gläubigerzahl"]),
    ("creditor_list", "total_principal", &["채권 총액", "신고 총액", "total claims", "aggregate principal", "債権総額", "届出総額",
                                           "summe der forderungen", "forderungen gesamt"]),
    ("purchase_order", "po_no", PO_REF),
    ("purchase_order", "supplier", SUPPLIER),
    ("purchase_order", "biz_no", BIZ_NO),
    ("purchase_order", "item", ITEM),
    ("purchase_order", "qty", &["발주수량", "수량", "quantity ordered", "qty", "quantity", "注文数量", "数量", "bestellmenge", "menge"]),
    ("purchase_order", "unit_price", UNIT_PRICE),
    ("purchase_order", "amount", AMOUNT),
    ("goods_receipt", "gr_no", &["검수번호", "입고번호", "grn no", "receipt no", "検収番号", "入庫番号", "wareneingangs-nr", "we-nummer"]),
    ("goods_receipt", "po_no", PO_REF),
    ("goods_receipt", "supplier", SUPPLIER),
    ("goods_receipt", "item", ITEM),
    ("goods_receipt", "gr_qty", &["입고수량", "검수수량", "quantity received", "received qty", "入庫数量", "検収数量", "eingangsmenge",
                                  "gelieferte menge"]),
    ("invoice", "invoice_no", &["승인번호", "계산서 번호", "invoice no", "invoice number", "請求書番号", "インボイス番号", "rechnungsnummer",
                                "rechnungs-nr", "invoicenumber"]),
    ("invoice", "po_no", PO_REF),
    ("invoice", "supplier", SUPPLIER),
    ("invoice", "biz_no", BIZ_NO),
    ("invoice", "item", ITEM),
    ("invoice", "invoice_qty", &["청구수량", "공급수량", "quantity invoiced", "billed qty", "請求数量", "納品数量", "berechnete menge",
                                 "rechnungsmenge", "invoicedquantity"]),
    ("invoice", "unit_price", UNIT_PRICE),
    ("invoice", "amount", AMOUNT),
    ("medical_claim", "med_claim_no", MED_CLAIM_REF),
    ("medical_claim", "policy_no", &["증권번호", "보험증권 번호", "policy no", "policy number", "証券番号", "保険証券番号",
                                     "versicherungsschein-nr", "policennummer"]),
    ("medical_claim", "insured", INSURED),
    ("medical_claim", "gov_id", &["주민등록번호", "マイナンバー"]),
    ("medical_claim", "hospital", &["진료기관", "병원명", "hospital", "treating provider", "医療機関", "病院名", "klinik", "leistungserbringer"]),
    ("medical_claim", "incident_site", &["사고 현장", "재해 발생 현장", "incident site", "site of injury", "事故現場", "災害発生現場",
                                         "unfallort", "baustelle unfall"]),
    ("medical_claim", "claimed", &["청구금액", "진료비 합계", "amount claimed", "medical costs", "請求金額", "医療費合計", "antragsbetrag",
                                   "behandlungskosten"]),
    ("claim_assessment", "assess_no", &["심사번호", "사정번호", "assessment no", "notice ref", "査定番号", "審査番号", "bescheid-nr",
                                        "prüfnummer"]),
    ("claim_assessment", "claim_no", MED_CLAIM_REF),
    ("claim_assessment", "insured", INSURED),
    ("claim_assessment", "policy_limit", &["보상한도", "가입금액 한도", "policy limit", "cover limit", "支払限度額", "補償限度額",
                                           "leistungsgrenze", "höchstbetrag"]),
    ("claim_assessment", "assessed_amount", &["심사금액", "지급결정액", "assessed amount", "approved payout", "査定金額", "支払決定額",
                                              "anerkannter betrag", "erstattungsbetrag"]),
    ("analysis_certificate", "coa_no", &["성적서 번호", "시험번호", "certificate no", "coa no", "成績書番号", "試験番号", "zeugnis-nr",
                                         "prüf-nr"]),
    ("analysis_certificate", "batch_no", BATCH),
    ("analysis_certificate", "product", PRODUCT),
    ("analysis_certificate", "po_no", PO_REF),
    ("analysis_certificate", "coa_passed", &["종합 판정", "합격 여부", "판정", "overall result", "pass/fail", "result", "総合判定", "合否",
                                             "判定", "gesamtergebnis", "bewertung", "ergebnis"]),
    ("cbam_report", "decl_no", &["신고번호", "보고서 번호", "report no", "declaration ref", "報告番号", "申告番号", "berichts-nr",
                                 "meldungs-nr", "reportid"]),
    ("cbam_report", "batch_no", BATCH),
    ("cbam_report", "product", PRODUCT),
    ("cbam_report", "tonnes", &["수량(t)", "중량(t)", "quantity (t)", "mass (t)", "数量(t)", "重量(t)", "menge (t)", "masse (t)",
                                "netmasstonnes"]),
    ("cbam_report", "cbam_embedded_co2", &["내재배출량(tco2e)", "내재 배출량 합계(tco2e)", "embedded emissions (tco2e)",
                                           "total embedded emissions (t co2e)", "内包排出量(tco2e)", "内包排出量合計(tco2e)",
                                           "graue emissionen (tco2e)", "eingebettete emissionen gesamt (t co2e)",
                                           "embeddedemissionstco2e"]),
    ("permit_to_work", "permit_no", &["허가번호", "작업허가 번호", "permit no", "ptw ref", "許可番号", "作業許可番号", "erlaubnis-nr",
                                      "freigabe-nr"]),
    ("permit_to_work", "work_type", &["작업 종류", "작업명", "work type", "activity", "作業種別", "作業名", "tätigkeit", "arbeitsart"]),
    ("permit_to_work", "work_date", &["작업일", "작업 일자", "work date", "date of work", "作業日", "作業日付", "arbeitsdatum",
                                      "ausführungsdatum"]),
    ("permit_to_work", "supervisor", &["작업 책임자", "관리감독자", "supervisor", "person in charge", "作業責任者", "監督者", "aufsicht",
                                       "verantwortliche/r"]),
    ("permit_to_work", "permit_signed", &["허가자 서명", "승인 서명", "authorising signature", "signed off", "許可者署名", "承認署名",
                                          "unterschrift genehmiger", "freigabe unterschrieben"]),
    ("timesheet", "sheet_no", &["기록번호", "기록표 번호", "timesheet no", "sheet ref", "記録番号", "記録表番号", "nachweis-nr", "blatt-nr"]),
    ("timesheet", "worker", &["근로자", "성명", "worker", "name", "作業員", "氏名", "mitarbeiter/in", "name"]),
    ("timesheet", "week", &["대상 주간", "기간", "week", "week commencing", "対象週", "期間", "kalenderwoche", "zeitraum"]),
    ("timesheet", "work_hours_week", &["주간 근로시간", "주 근로시간 합계", "hours this week", "total weekly hours", "週労働時間",
                                       "週間労働時間合計", "wochenstunden", "arbeitsstunden gesamt"]),
];

/// Kinds whose fields include the site block (`site_id` · `site_name`).
const SITE_KINDS: &[&str] = &["contract", "permit_to_work", "timesheet"];

/// The document's own number per kind (shown first on the page).
const OWN_NUMBER: &[(&str, &str)] = &[
    ("contract", "contract_no"), ("progress_claim", "claim_no"), ("payment_cert", "cert_no"), ("grant", "grant_id"),
    ("expense", "statement_no"), ("creditor_claim", "filing_no"), ("creditor_list", "list_no"), ("purchase_order", "po_no"),
    ("goods_receipt", "gr_no"), ("invoice", "invoice_no"), ("medical_claim", "med_claim_no"), ("claim_assessment", "assess_no"),
    ("analysis_certificate", "coa_no"), ("cbam_report", "decl_no"), ("permit_to_work", "permit_no"), ("timesheet", "sheet_no"),
];

/// The representative amount per kind.
const MAIN_AMOUNT: &[(&str, &str)] = &[
    ("contract", "contract_sum"), ("progress_claim", "claimed_amount"), ("payment_cert", "approved_amount"), ("grant", "budget"),
    ("expense", "invoice_total"), ("creditor_claim", "principal_krw"), ("creditor_list", "total_principal"),
    ("purchase_order", "amount"), ("invoice", "amount"), ("medical_claim", "claimed"), ("claim_assessment", "assessed_amount"),
];

/// `(kind, field, pack required name)`: a field also published under the pack's required-field name
/// (`DocsDomainPack::required_fields`) when the kind names it differently.
pub const REQUIRED_ALIASES: &[(&str, &str, &str)] = &[("medical_claim", "med_claim_no", "claim_no")];

/// Fields that point at other documents (relation keys for search).
pub const LINK_FIELDS: &[&str] = &["contract_no", "claim_no", "site_id", "grant_id", "invoice_refs", "debtor_id", "po_no", "batch_no",
                                   "incident_site"];
pub(crate) const MONEY: &[&str] = &["contract_sum", "claimed_amount", "approved_amount", "budget", "invoice_total", "card_ledger_total",
                         "principal_krw", "total_principal", "unit_price", "amount", "claimed", "policy_limit", "assessed_amount"];
pub(crate) const NUMBER: &[&str] = &["round", "progress_pct", "qty", "gr_qty", "invoice_qty", "creditor_count", "work_hours_week", "tonnes",
                          "cbam_embedded_co2"];
pub(crate) const DATES: &[&str] = &["doc_date", "work_date"];
pub(crate) const RANGES: &[&str] = &["period", "week"];
pub(crate) const BOOLS: &[(&str, bool)] = &[
    ("합격", true), ("불합격", false), ("pass", true), ("fail", false), ("合格", true), ("不合格", false), ("bestanden", true),
    ("nicht bestanden", false), ("서명 완료", true), ("미서명", false), ("signed", true), ("not signed", false), ("署名済", true),
    ("未署名", false), ("unterschrieben", true), ("nicht unterschrieben", false), ("true", true), ("false", false),
];

/// Lowercases and drops spaces and the punctuation labels carry (`.` `:` `/` `-` `_` brackets …).
pub fn norm_label(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !".:：()（）/-_·'’,，[]".contains(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// `(kind, pack code)` from the title: the first three lines, XML tags stripped, or the first three paragraphs if those lines name no kind. A line that begins
/// with a tab goes on in the paragraph before it, and "Tel: …" and "E-mail: …" of a letterhead push the title out of sight. The lines come first: "Purchase
/// order: PO-7" in the paragraph below the title "INVOICE" is no title, and an XML file indented with tabs has no paragraphs.
pub fn document_kind(text: &str) -> Option<(&'static str, &'static str)> {
    let lines: Vec<(bool, String)> = text.lines().map(|line| (line.starts_with('\t'), strip_tags(line))).filter(|(_, line)| !line.trim().is_empty()).take(12).collect();
    let first: Vec<&str> = lines.iter().take(3).map(|(_, line)| line.as_str()).collect();
    kind_of_title(&first).or_else(|| {
        let mut starts = lines.iter().enumerate().filter(|(at, (goes_on, _))| *at == 0 || !goes_on).map(|(at, _)| at);
        let end = starts.nth(3).unwrap_or(lines.len());
        let head: Vec<&str> = lines[..end].iter().map(|(_, line)| line.as_str()).collect();
        (end > 3 && !text.trim_start().starts_with('<')).then(|| kind_of_title(&head)).flatten()
    })
}

/// The kind that these lines name; the longest term wins.
fn kind_of_title(lines: &[&str]) -> Option<(&'static str, &'static str)> {
    let head = lines.join(" ").to_lowercase();
    // "医療保険金 / 請求書" over two lines is one title. A line has to end with it: "비용 계산 / 서울 본사" holds the letters of an invoice too
    let cells: Vec<String> = lines.iter().flat_map(|line| line.split('|')).map(norm_label).collect();
    let names = |term: &str| head.contains(term) || !is_latin(term) && cells.iter().any(|cell| cell.ends_with(&norm_label(term)));
    let mut best: Option<(&str, &str, usize)> = None;
    for (kind, pack, terms) in KINDS {
        for t in *terms {
            if names(t) && best.is_none_or(|b| t.chars().count() > b.2) {
                best = Some((kind, pack, t.chars().count()));
            }
        }
    }
    best.map(|(k, p, _)| (k, p))
}

fn is_latin(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphabetic()).all(|c| c < '\u{2E80}')
}

fn strip_tags(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => {
                depth -= 1;
                out.push(' ');
            }
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

pub(crate) fn field_for(kind: &str, label: &str) -> Option<&'static str> {
    let n = norm_label(label);
    if n.is_empty() {
        return None;
    }
    let hit = |terms: &[&str]| terms.iter().any(|t| norm_label(t) == n);
    for (k, field, terms) in KIND_FIELDS {
        if *k == kind && hit(terms) {
            return Some(field);
        }
    }
    if SITE_KINDS.contains(&kind) {
        for (field, terms) in SITE {
            if hit(terms) {
                return Some(field);
            }
        }
    }
    COMMON.iter().find(|(_, terms)| hit(terms)).map(|(f, _)| *f)
}

/// The fields a kind can have, each with all its words.
pub(crate) fn words_of(kind: &str) -> Vec<(&'static str, Vec<&'static str>)> {
    let mut out: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    let mut add = |field: &'static str, words: &'static [&'static str]| match out.iter_mut().find(|(known, _)| *known == field) {
        Some((_, known)) => known.extend(words),
        None => out.push((field, words.to_vec())),
    };
    KIND_FIELDS.iter().filter(|(k, _, _)| *k == kind).for_each(|(_, field, words)| add(field, words));
    if SITE_KINDS.contains(&kind) {
        SITE.iter().for_each(|(field, words)| add(field, words));
    }
    COMMON.iter().for_each(|(field, words)| add(field, words));
    out
}

fn all_labels(kind: &str) -> Vec<&'static str> {
    words_of(kind).into_iter().flat_map(|(_, words)| words).collect()
}

/// Label–value pairs in reading order (see the module doc for the shapes).
pub fn labeled_pairs(kind: &str, text: &str) -> Vec<(String, String)> {
    let mut lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    // The title line (`Weekly Timesheet`, `Abschlagsrechnung`) is not a field line: a label at its start (`week`,
    // `abschlag`) would otherwise take the rest of the title as its value.
    if lines.first().is_some_and(|l| !l.contains('|') && !l.contains(':') && !l.contains('：') && !l.starts_with('<')) {
        lines.remove(0);
    }
    let labels = all_labels(kind);
    // "Contract price<tab>3" over "Construction period<tab>4" are the contents of a contract, and their numbers are pages
    let to_a_page = |line: &&str| line.rsplit_once('\t').is_some_and(|(_, page)| (1..=3).contains(&page.trim().len()) && page.trim().bytes().all(|b| b.is_ascii_digit()));
    let contents: Vec<bool> = lines.iter().map(to_a_page).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if contents[i] && (contents.get(i + 1) == Some(&true) || i > 0 && contents[i - 1]) {
            i += 1;
            continue;
        }
        if let Some((tag, value)) = xml_element(line) {
            out.push((tag, value));
            i += 1;
            continue;
        }
        // Cells split on `|` and trimmed one by one, so an empty last cell (`a | b |`) still counts as a cell.
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() == 2 {
            out.push((cells[0].to_string(), cells[1].to_string()));
            i += 1;
            continue;
        }
        if cells.len() > 2 {
            let known = cells.iter().filter(|c| field_for(kind, c).is_some()).count();
            if known * 2 >= cells.len() || heads_a_table(&cells, lines.get(i + 1)) {
                let (mut j, mut reached) = (i + 1, 0);
                while j < lines.len() {
                    let vals: Vec<&str> = lines[j].split('|').map(str::trim).collect();
                    // Spreadsheets drop trailing empty cells, so a value row may be shorter than its header row:
                    // the cells it has line up from the left.
                    if vals.len() < 2 || vals.len() > cells.len() || vals.len() * 2 < cells.len() {
                        break;
                    }
                    // One row is one record. A later one speaks only for the columns that those above it did not reach: a blank in the first line of a
                    // list is not the order of the second. A row that is mostly empty is no record but the total of those above it
                    let is_a_total = vals.iter().filter(|value| !value.is_empty()).count() * 2 <= cells.len();
                    out.extend(cells.iter().zip(vals.iter()).skip(if is_a_total { 0 } else { reached }).map(|(a, b)| (a.to_string(), b.to_string())));
                    reached = reached.max(vals.len());
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        if let Some((a, b)) = line.split_once(": ").or_else(|| line.split_once('：')) {
            if !a.trim().is_empty() && !b.trim().is_empty() && a.chars().count() <= 40 {
                out.push((a.trim().to_string(), b.trim().to_string()));
                i += 1;
                continue;
            }
        }
        // PDF line: the longest known label at the start that ends at a word boundary, the rest is the value.
        let lower = line.to_lowercase();
        let mut best: Option<(usize, &str)> = None;
        for l in &labels {
            let n = l.chars().count();
            let boundary = line.get(l.len()..).and_then(|t| t.chars().next()).is_some_and(|c| c.is_whitespace() || ".:：".contains(c));
            if n > 0 && boundary && lower.starts_with(&l.to_lowercase()) && best.is_none_or(|b| n > b.0) {
                best = Some((n, l));
            }
        }
        if let Some((_, l)) = best {
            if let (Some(head), Some(tail)) = (line.get(..l.len()), line.get(l.len()..)) {
                let value = tail.trim_start_matches(|c: char| c.is_whitespace() || ":：.".contains(c)).trim();
                if !value.is_empty() {
                    out.push((head.to_string(), value.to_string()));
                }
            }
        }
        i += 1;
    }
    out
}

/// A row of names without a digit over a row that has some: a header, whatever its words are.
fn heads_a_table(cells: &[&str], next: Option<&&str>) -> bool {
    let digit = |text: &str| text.chars().any(|c| c.is_ascii_digit());
    let below: Vec<&str> = next.map(|line| line.split('|').map(str::trim).collect()).unwrap_or_default();
    cells.iter().all(|c| !c.is_empty() && !digit(c) && c.chars().count() <= 40) && below.len() * 2 >= cells.len() && below.len() <= cells.len() && below.iter().any(|c| digit(c))
}

fn xml_element(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix('<')?;
    let end = rest.find('>')?;
    let tag = &rest[..end];
    if tag.starts_with('/') || tag.starts_with('?') || tag.contains(' ') {
        return None;
    }
    let close = format!("</{tag}>");
    let inner = rest[end + 1..].strip_suffix(&close)?;
    (!inner.contains('<')).then(|| (tag.to_string(), inner.trim().to_string()))
}

/// `1000` when the text declares thousands (`(단위: 천원)`, `(in thousands)`, `(単位: 千円)`, `(in Tsd. EUR)`).
pub fn unit_multiplier(text: &str) -> f64 {
    let t = text.to_lowercase();
    if ["단위: 천원", "단위:천원", "(in thousands)", "単位: 千円", "単位:千円", "in tsd."].iter().any(|k| t.contains(k)) {
        1000.0
    } else if ["단위: 백만원", "(in millions)", "単位: 百万円", "in mio."].iter().any(|k| t.contains(k)) {
        1_000_000.0
    } else {
        1.0
    }
}

/// A length of time as a sheet writes it, in hours: `36:30` and `36:30:00` → 36.5.
pub(crate) fn hours(raw: &str) -> Option<f64> {
    let of = |part: &str| (1..=5).contains(&part.len()).then(|| part.parse::<u32>().ok().filter(|_| !part.starts_with('+'))).flatten().map(f64::from);
    let parts: Vec<f64> = raw.trim().trim_end_matches(['h', 'H']).trim_end().split(':').map(of).collect::<Option<_>>()?;
    matches!(parts.len(), 2 | 3).then(|| parts.iter().rev().fold(0.0, |rest, part| rest / 60.0 + part))
}

/// Number in local notation: `1,293,900` · `$274.07` · `1.482.300,00 €` · `42.3%` · `42,3 %` → `f64`. `14:30` is no number.
pub fn parse_number(raw: &str) -> Option<f64> {
    if raw.as_bytes().windows(3).any(|w| w[0].is_ascii_digit() && w[1] == b':' && w[2].is_ascii_digit()) {
        return None;
    }
    let s: String = raw.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')).collect();
    if !s.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let german = {
        let last_comma = s.rfind(',');
        let last_dot = s.rfind('.');
        match (last_comma, last_dot) {
            (Some(c), Some(d)) => c > d,
            (Some(c), None) => s.len() - c - 1 <= 2 && s.matches(',').count() == 1,
            _ => false,
        }
    };
    let cleaned = if german { s.replace('.', "").replace(',', ".") } else { s.replace(',', "") };
    cleaned.parse::<f64>().ok()
}

const MONTHS: &[(&str, u32)] = &[
    ("january", 1), ("february", 2), ("march", 3), ("april", 4), ("may", 5), ("june", 6), ("july", 7), ("august", 8),
    ("september", 9), ("october", 10), ("november", 11), ("december", 12), ("januar", 1), ("februar", 2), ("märz", 3),
    ("mai", 5), ("juni", 6), ("juli", 7), ("oktober", 10), ("dezember", 12),
];

fn digits_groups(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.parse().unwrap_or(0));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.parse().unwrap_or(0));
    }
    out
}

/// Local date → ISO `YYYY-MM-DD`: `2026. 4. 9.` · `2026-04-09` · `2026年4月9日` · `2026/04/09` · `April 9, 2026` ·
/// `09/04/2026` (day first) · `09.04.2026` · `9. April 2026`.
pub fn parse_date(raw: &str) -> Option<String> {
    let lower = raw.to_lowercase();
    let month_word = MONTHS.iter().filter(|(m, _)| lower.contains(m)).max_by_key(|(m, _)| m.len()).map(|(_, n)| *n);
    let g = digits_groups(raw);
    let (y, m, d) = match (month_word, g.as_slice()) {
        (Some(m), [d, y, ..]) if *y >= 1900 => (*y, m, *d),
        (Some(m), [y, d, ..]) if *y >= 1900 => (*y, m, *d),
        (None, [y, m, d, ..]) if *y >= 1900 => (*y, *m, *d),
        (None, [d, m, y, ..]) if *y >= 1900 => (*y, *m, *d),
        _ => return None,
    };
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

/// A year and a month without a day: `2026년 8월` · `August 2026` · `2026-08`. `RS-2026-1` is a number.
pub(crate) fn is_month(raw: &str) -> bool {
    let lower = raw.to_lowercase();
    let named = MONTHS.iter().any(|(month, _)| lower.contains(month));
    let year = |y: u32| (1900..2100).contains(&y);
    match digits_groups(raw).as_slice() {
        [y] => named && year(*y),
        [a, b] => !raw.chars().any(|c| c.is_ascii_alphabetic()) && (year(*a) && (1..=12).contains(b) || year(*b) && (1..=12).contains(a)),
        _ => false,
    }
}

/// Normalised value for a canonical field (numbers as plain decimals, dates ISO, ranges `a~b`, booleans `true`/`false`).
pub fn normalize_value(field: &str, raw: &str, multiplier: f64) -> String {
    let raw = raw.trim();
    if DATES.contains(&field) {
        return parse_date(raw).unwrap_or_else(|| raw.to_string());
    }
    if RANGES.contains(&field) {
        if let Some((a, b)) = raw.split_once('~') {
            if let (Some(a), Some(b)) = (parse_date(a), parse_date(b)) {
                return format!("{a}~{b}");
            }
        }
        return raw.to_string();
    }
    if field == "period_month" {
        let lower = raw.to_lowercase();
        let g = digits_groups(raw);
        let m = MONTHS.iter().filter(|(m, _)| lower.contains(m)).max_by_key(|(m, _)| m.len()).map(|(_, n)| *n);
        return match (m, g.as_slice()) {
            (Some(m), [y, ..]) => format!("{y:04}-{m:02}"),
            (None, [y, m, ..]) if *y >= 1900 => format!("{y:04}-{m:02}"),
            _ => raw.to_string(),
        };
    }
    if MONEY.contains(&field) || NUMBER.contains(&field) {
        if let Some(v) = hours(raw).filter(|_| field == "work_hours_week") {
            return format_number(v);
        }
        if let Some(v) = parse_number(raw) {
            let v = if MONEY.contains(&field) { v * multiplier } else { v };
            return format_number(v);
        }
        return raw.to_string();
    }
    if field == "permit_signed" || field == "coa_passed" {
        let lower = raw.to_lowercase();
        if let Some((_, b)) = BOOLS.iter().filter(|(w, _)| lower == *w).max_by_key(|(w, _)| w.len()) {
            return b.to_string();
        }
        return raw.to_string();
    }
    raw.to_string()
}

fn format_number(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r - r.trunc()).abs() < 1e-9 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// Labeled fields of a document: `(kind, {canonical field → normalised value})`. Unknown labels are skipped; the first
/// value of a field wins (the page shows its own number before references).
pub fn read_fields(text: &str) -> Option<(&'static str, BTreeMap<String, String>)> {
    let (kind, _) = document_kind(text)?;
    let mult = unit_multiplier(text);
    let mut out = BTreeMap::new();
    for (label, value) in labeled_pairs(kind, text) {
        // A blank gives way to a later value, and stays if none comes: nobody has signed a permit whose cell is empty
        if let Some(field) = field_for(kind, &label) {
            let said: &mut String = out.entry(field.to_string()).or_default();
            if said.is_empty() && !value.is_empty() {
                *said = normalize_value(field, &value, mult);
            }
        }
    }
    Some((kind, out))
}

/// The page's own number field for a kind.
pub fn own_number_field(kind: &str) -> Option<&'static str> {
    OWN_NUMBER.iter().find(|(k, _)| *k == kind).map(|(_, f)| *f)
}

/// The representative amount field for a kind.
pub fn main_amount_field(kind: &str) -> Option<&'static str> {
    MAIN_AMOUNT.iter().find(|(k, _)| *k == kind).map(|(_, f)| *f)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lump sum has no unit price in its row, and the total stands below. Colons set between two tabs belong to no value.
    #[test]
    fn an_empty_cell_and_a_tab_say_nothing() {
        let (_, f) = read_fields("Rechnung\nRechnungsnummer | RE-2026-17\nPos | Bezeichnung | Rechnungsmenge | Einzelpreis | Gesamtbetrag\n1 | Montage laut Angebot | 1 |  | \nSumme | 12.000,00 €").unwrap();
        assert_eq!((f["invoice_no"].as_str(), f["amount"].as_str()), ("RE-2026-17", "12000"));
        let (_, f) = read_fields("COMMERCIAL INVOICE\nInvoice No.\t:\tCI-26-001\nPO No\t:\tPO-7").unwrap();
        assert_eq!((f["invoice_no"].as_str(), f["po_no"].as_str()), ("CI-26-001", "PO-7"));
    }

    /// An unsigned permit was stored as signed: its blank cell counted as nothing, and the next free word that could be a signature was "Pass" of the gas test.
    /// The first line of a list took the order of the second.
    #[test]
    fn a_blank_stays_blank_and_a_row_is_one_record() {
        let (_, f) = read_fields("Permit to Work\nPermit no | PTW-26-118\nGas test | Pass\nAuthorising signature | ").unwrap();
        assert_eq!((f["permit_no"].as_str(), f["permit_signed"].as_str()), ("PTW-26-118", ""));
        let (_, f) = read_fields("Supplier Invoice\nInvoice No. | PO No. | Supplier | Date | Total\nINV-1 |  | Rossi Srl | 2026-09-05 | 500.00\nINV-2 | PO-7 | Oak Ltd. | 2026-09-06 | 80.00").unwrap();
        assert_eq!((f["invoice_no"].as_str(), f["po_no"].as_str(), f["amount"].as_str()), ("INV-1", "", "500"));
        let (_, f) = read_fields("Supplier Invoice\nInvoice No.: INV-1\nPos. | Description | Quantity | Unit price | Amount\n1 | Montage | 1 |  | \nSumme |  |  |  | 12.000,00 €").unwrap();
        assert_eq!(f.get("amount").map(String::as_str), Some("12000"), "a lump sum stands in the last row of the same table: {f:?}");
    }

    /// The contents of a contract gave its page numbers for the sum and the period, and two lines of a letterhead pushed the title out of sight
    #[test]
    fn the_contents_and_the_letterhead_are_not_the_paper() {
        let (_, f) = read_fields("Construction Contract\nContents\nContract price\t3\nConstruction period\t4\nContract no.: CT-7\nContract price: $5,700,000\nConstruction period: 2026-02-02 ~ 2026-11-29").unwrap();
        assert_eq!((f["contract_sum"].as_str(), f["period"].as_str()), ("5700000", "2026-02-02~2026-11-29"));
        let (_, f) = read_fields("Supplier Invoice\nInvoice no:\tINV-7\nDate:\t5 September 2026\nTotal:\t$1,200.00\nDate | Description | Amount\n1 August 2026 | Pump | 800.00\n2 August 2026 | Seal kit | 400.00").unwrap();
        assert_eq!((f["doc_date"].as_str(), f["amount"].as_str()), ("2026-09-05", "1200"), "the head of an invoice typed with tabs comes before its goods");
        let (kind, f) = read_fields("Kestrel Steel Supply Ltd.\n\tTel: +44 114 496 0100\n\tE-mail: sales@kestrel.example\nSUPPLIER INVOICE\nInvoice No. | INV-NG-1").unwrap();
        assert_eq!((kind, f["invoice_no"].as_str()), ("invoice", "INV-NG-1"));
        for (text, kind) in [
            ("医療保険金 請求書\n請求番号 | MC-7", Some("medical_claim")), ("공사도급 계약서\n계약번호 | CT-7", Some("contract")),
            ("비용 계산\n서울 본사 2026", None), ("원가 계산 서식 안내", None), ("업무협약\n서울특별시 - 한빛", None), ("주문 서비스 이용 안내", None),
            ("INVOICE\nOak Ltd.\nInvoice No.: INV-1\n\tPurchase order: PO-7", Some("invoice")),
            ("<Invoice>\n\t<Title>Supplier invoice</Title>\n\t<No>INV-1</No>\n\t<Date>2026-09-05</Date>\n\t<Note>for our construction contract CT-7</Note>\n</Invoice>", Some("invoice")),
        ] {
            assert_eq!(document_kind(text).map(|found| found.0), kind, "{text}");
        }
    }

    #[test]
    fn reads_table_rows_label_lines_grids_xml_and_pdf_lines() {
        let hwpx = "공사도급계약서\n발행: 한빛\n계약번호 | CT-1\n작성일 | 2026. 1. 21.\n계약금액 | 5,700,000,000원\n공사기간 | 2026-02-02 ~ 2026-11-29";
        let (kind, f) = read_fields(hwpx).unwrap();
        assert_eq!(kind, "contract");
        assert_eq!(f["contract_no"], "CT-1");
        assert_eq!(f["doc_date"], "2026-01-21");
        assert_eq!(f["contract_sum"], "5700000000");
        assert_eq!(f["period"], "2026-02-02~2026-11-29");

        let grid = "기성금 청구서\n(단위: 천원)\n기성 청구번호 | 발행일자 | 누계 공정률 | 금회 청구액\nPC-2 | 2026. 4. 9. | 42.3% | 1,293,900";
        let (kind, f) = read_fields(grid).unwrap();
        assert_eq!(kind, "progress_claim");
        assert_eq!(f["claim_no"], "PC-2");
        assert_eq!(f["progress_pct"], "42.3");
        assert_eq!(f["claimed_amount"], "1293900000");

        let pdf = "Supplier Invoice\nInvoice No. INV-NG-1\nDate April 26, 2026\nQuantity invoiced 40\nTotal $10,962.80";
        let (kind, f) = read_fields(pdf).unwrap();
        assert_eq!(kind, "invoice");
        assert_eq!(f["invoice_no"], "INV-NG-1");
        assert_eq!(f["doc_date"], "2026-04-26");
        assert_eq!(f["invoice_qty"], "40");
        assert_eq!(f["amount"], "10962.8");

        let xml = "<?xml version=\"1.0\"?>\n<TaxInvoice lang=\"ko\">\n<Title>전자세금계산서</Title>\n<InvoiceNumber>INV-1</InvoiceNumber>\n<InvoicedQuantity>120</InvoicedQuantity>";
        let (kind, f) = read_fields(xml).unwrap();
        assert_eq!(kind, "invoice");
        assert_eq!(f["invoice_no"], "INV-1");
        assert_eq!(f["invoice_qty"], "120");

        let de = "Arbeitserlaubnisschein\nErlaubnis-Nr.: PTW-1\nArbeitsdatum: 15. Juni 2026\nUnterschrift Genehmiger: nicht unterschrieben";
        let (kind, f) = read_fields(de).unwrap();
        assert_eq!(kind, "permit_to_work");
        assert_eq!(f["work_date"], "2026-06-15");
        assert_eq!(f["permit_signed"], "false");
    }

    #[test]
    fn local_numbers_and_dates() {
        assert_eq!(parse_number("1.482.300,00 €"), Some(1_482_300.0));
        assert_eq!(parse_number("42,3 %"), Some(42.3));
        assert_eq!(parse_number("¥15,820,000"), Some(15_820_000.0));
        assert_eq!((parse_number("14:30"), hours("36:30"), hours("46:00:00 h"), hours("14.30"), hours("1:2:3:4")), (None, Some(36.5), Some(46.0), None, None));
        assert_eq!((normalize_value("work_hours_week", "46:00", 1.0), normalize_value("work_hours_week", "41.5", 1.0), normalize_value("qty", "14:30", 1.0)), ("46".into(), "41.5".into(), "14:30".into()));
        assert_eq!(parse_date("2026年9月28日"), Some("2026-09-28".into()));
        assert_eq!(parse_date("26/04/2026"), Some("2026-04-26".into()));
        assert_eq!(parse_date("20.10.2026"), Some("2026-10-20".into()));
        assert_eq!(parse_date("20. Oktober 2026"), Some("2026-10-20".into()));
        assert_eq!(document_kind("Abschlagsrechnung\nAussteller: X").map(|k| k.0), Some("progress_claim"));
        assert_eq!(document_kind("出来高請求書").map(|k| k.0), Some("progress_claim"));
        assert_eq!(document_kind("医療保険金請求書").map(|k| k.0), Some("medical_claim"));
    }
}
