//! Natural-language query reading for document search (12 languages) and the relation step that ranks linked documents.
//!
//! [`read_query`] finds what the query asks for: the target document kinds (document nouns in ko · en · ja · zh-hans ·
//! de · fr · es · it · pt · nl · cs · ar; a noun inside a longer matched noun does not count), identifier anchors
//! (`CT-26-031`, `RS-2026-00128731` …) and a month. [`relation_rank`] then takes the index's documents with their
//! fields: anchors are documents that hold an identifier of the query, or whose name fields (contractor, supplier,
//! debtor, insured person, worker, site, product …) appear in the query. Documents of the target kinds that are anchors
//! or share a key with an anchor (one hop) or with a document that does (two hops) come first, then the base ranking.
//! When an identifier names a document of one of the target kinds and other kinds are also asked for, that kind only
//! identifies the anchor (`claims under contract CT-1`) and is dropped from the targets.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use lv_domain::logic::ALL_59_TRADE_DOC_CODES;
use premium_discount_nms::fusion::{fuse_available_tracks, RankedTrack};
use premium_discount_nms::scope::AdaptiveScopeBoost;

/// A document as the relation step sees it: kind, canonical fields, and its keys (own number + link values).
#[derive(Debug, Clone, Default)]
pub struct DocFacts {
    pub doc_id: String,
    pub kind: String,
    pub fields: BTreeMap<String, String>,
}

const OWN: &[(&str, &str)] = &[
    ("contract", "contract_no"), ("progress_claim", "claim_no"), ("payment_cert", "cert_no"), ("grant", "grant_id"),
    ("expense", "statement_no"), ("creditor_claim", "filing_no"), ("creditor_list", "list_no"), ("purchase_order", "po_no"),
    ("goods_receipt", "gr_no"), ("invoice", "invoice_no"), ("medical_claim", "med_claim_no"), ("claim_assessment", "assess_no"),
    ("analysis_certificate", "coa_no"), ("cbam_report", "decl_no"), ("permit_to_work", "permit_no"), ("timesheet", "sheet_no"),
];
const LINKS: &[&str] = &["contract_no", "claim_no", "site_id", "grant_id", "invoice_refs", "debtor_id", "po_no", "batch_no",
                         "incident_site"];
/// 59종 무역 서식의 식별자 필드. 질의가 코드로 대상을 고르면 이 칸들로 앵커·연결 홉을 만든다.
const TRADE_ID_FIELDS: &[&str] = &[
    "doc_number", "doc_no", "number", "bl_no", "mbl_no", "hbl_no", "awb_no", "mawb_no", "hawb_no",
    "lc_no", "llc_no", "amendment_no", "invoice_no", "ci_no", "pl_no", "po_no", "sc_no", "co_no",
    "declaration_no", "certificate_no", "policy_no", "permit_no", "booking_no", "container_no",
];

fn is_trade_code(kind: &str) -> bool {
    ALL_59_TRADE_DOC_CODES.contains(&kind)
}
const NAMES: &[&str] = &["contractor", "supplier", "debtor_name", "insured", "worker", "site_name", "product", "agency", "pi",
                         "hospital", "grant_title"];
const DATE_FIELDS: &[&str] = &["week", "work_date", "period_month", "doc_date"];

/// Document nouns per kind across the 15 query languages (lowercase; substring match, longest span wins).
const NOUNS: &[(&str, &[&str])] = &[
    ("contract", &["계약서", "공사계약", "도급계약", "contract", "契約", "契約書", "請負契約", "合同", "vertrag", "contrat", "contrato",
                   "contratto", "smlouv", "عقد", "合約", "合同書", "договор", "контракт", "договора", "контракта", "สัญญา", "สัญญาจ้าง"]),
    ("progress_claim", &["기성", "progress payment", "payment claim", "出来高", "出来高請求", "出来高請求書", "进度款", "abschlagsrechnung",
                         "acompte", "pago parcial", "pagamento sal", "pagamento parcial", "termijnfactuur", "termijnfacturen", "průběžn",
                         "الدفعات المرحلية", "الدفعة المرحلية", "期款", "工程估驗", "估驗請款", "估驗請款單", "промежуточный платеж", "акт выполненных работ", "кс-2", "ใบขอเบิกงวดงาน", "งวดงาน"]),
    ("payment_cert", &["지급확인", "payment certificate", "支払確認", "付款确认", "zahlungsbestätigung", "certificat de paiement",
                       "certificado de pago", "certificato di pagamento", "certificado de pagamento", "betalingsbewijs", "potvrzení o platbě",
                       "شهادة الدفع", "付款確認", "付款證明", "платежное поручение", "сертификат оплаты", "ใบสำคัญการจ่ายเงิน", "หนังสือรับรองการจ่ายเงิน"]),
    ("grant", &["협약서", "grant agreement", "委託契約", "资助协议", "fördervereinbarung", "convention de subvention",
                "convenio de subvención", "convenzione di sovvenzione", "acordo de subvenção", "subsidieovereenkomst", "smlouva o dotaci",
                "اتفاقية المنحة", "補助合約", "資助協議", "договор гранта", "соглашение о субсидии", "สัญญาเงินอุดหนุน"]),
    ("expense", &["집행명세", "expenditure statement", "執行明細", "支出明细", "verwendungsnachweis", "états de dépenses", "état de dépenses",
                  "relaciones de gastos", "relación de gastos", "rendicont", "demonstrativos de despesas", "demonstrativo de despesas",
                  "bestedingsoverzicht", "výkazy čerpání", "výkaz čerpání", "كشوف المصروفات", "كشف المصروفات", "支出明細", "отчет о расходах", "ведомость расходов", "รายละเอียดค่าใช้จ่าย"]),
    ("insolvency", &["회생", "채권 신고", "채권신고", "insolvency", "proof of debt", "再生", "債権届出", "重整", "债权申报", "forderungsanmeldung",
                     "insolvenz", "déclaration de créance", "comunicación de créditos", "concurso", "insinuazione al passivo",
                     "habilitação de crédito", "schuldvordering", "přihláš", "إثبات الدين", "債權申報", "破產申報", "реестр требований кредиторов", "банкротство", "требование кредитора", "ยื่นขอรับชำระหนี้"]),
    ("purchase_order", &["발주", "purchase order", "注文", "発注", "采购订单", "bestellung", "bon de commande", "orden de compra",
                         "ordine d'acquisto", "pedido de compra", "inkooporder", "objednávk", "objednávc", "أمر الشراء", "採購訂單", "訂購單", "訂單", "заказ на закупку", "заказ", "ใบสั่งซื้อ"]),
    ("goods_receipt", &["입고", "검수서", "goods received", "goods receipt", "入庫", "検収", "入库", "验收", "wareneingang", "bon de réception",
                        "albarán de recepción", "bolla di ricevimento", "guia de recebimento", "ontvangstbon", "příjemk", "إشعار الاستلام", "入庫單", "驗收單", "акт приемки", "приходный ордер", "ใบรับสินค้า", "ใบตรวจรับ"]),
    ("invoice", &["계산서", "invoice", "請求書", "发票", "rechnung", "facture", "factura", "fattur", "fatura", "factuur", "factur", "faktur",
                  "فاتورة", "فواتير", "發票", "請款單", "счет-фактура", "счет на оплату", "счет", "ใบแจ้งหนี้", "ใบกำกับภาษี"]),
    ("medical_claim", &["보험금 청구", "실손", "medical claim", "medical expense", "保険金請求", "医療保険", "保险理赔", "理赔申请",
                        "kostenerstattung", "leistungsantrag", "remboursement", "reclamación médica", "reclamaciones médicas",
                        "rimborso", "reembolso", "declaratie", "úhrad", "التعويض", "保險理賠", "醫療理賠", "медицинская выплата", "страховое возмещение", "การเรียกร้องค่าสินไหม", "ค่ารักษาพยาบาล"]),
    ("claim_assessment", &["심사 결과", "심사결과", "assessment", "査定", "核定", "bescheid", "décision", "resolución", "esito", "decisão",
                           "beoordeling", "rozhodnutí", "قرار التقييم", "審核結果", "核定通知", "акт оценки", "заключение о выплате", "ผลการประเมิน"]),
    ("analysis_certificate", &["시험성적서", "성적서", "certificate of analysis", "試験成績書", "成績書", "检验报告", "prüfzeugnis",
                               "certificat d'analyse", "certificado de análisis", "certificato di analisi", "certificado de análise",
                               "analysecertificaat", "inspekční certifikát", "شهادة تحليل", "檢驗報告", "сертификат анализа", "протокол испытаний", "ใบรับรองผลการทดสอบ"]),
    ("cbam_report", &["cbam", "углеродный отчет", "รายงานคาร์บอน"]),
    ("permit_to_work", &["작업허가", "허가서", "permit to work", "permits to work", "作業許可", "许可证", "arbeitserlaubnis",
                         "permis de travail", "permisos de trabajo", "permiso de trabajo", "permessi di lavoro", "permesso di lavoro",
                         "autorizações de trabalho", "autorização de trabalho", "werkvergunning", "povolení k práci", "تصاريح العمل",
                         "تصريح العمل", "施工許可", "作業許可證", "наряд-допуск", "разрешение на работу", "ใบอนุญาตทำงาน"]),
    ("timesheet", &["근로시간", "근무시간", "timesheet", "労働時間", "工时", "stundennachweis", "feuilles de temps", "hojas de horas",
                    "fogli ore", "folhas de horas", "weekstaten", "urenstaat", "výkazy hodin", "výkaz hodin", "ساعات العمل", "工時表", "出勤紀錄", "табель учета рабочего времени", "табель", "ใบบันทึกเวลาทำงาน"]),
];

/// 59종 무역 서식의 질의 별칭. 기존 16종 업무 서식과 겹치는 이름(purchase order · certificate of analysis …)은
/// 기존 `NOUNS` 가 이미 의미 종류로 읽으므로 여기서는 제외한다.
const TRADE_QUERY_ALIASES: &[(&str, &str)] = &[
    ("bill of lading", "BL"),
    ("b/l", "BL"),
    ("master bill of lading", "MBL"),
    ("house bill of lading", "HBL"),
    ("sea waybill", "SWB"),
    ("air waybill", "AWB"),
    ("master air waybill", "MAWB"),
    ("house air waybill", "HAWB"),
    ("forwarder certificate of receipt", "FCR"),
    ("delivery order", "DO"),
    ("arrival notice", "AN"),
    ("shipping advice", "SA"),
    ("proof of delivery", "POD"),
    ("commercial invoice", "CI"),
    ("customs invoice", "CINV"),
    ("consignment summary invoice", "CSI"),
    ("proforma invoice", "PI"),
    ("tax invoice", "TI"),
    ("freight invoice", "FI"),
    ("statement of account", "SOA"),
    ("debit note", "DN"),
    ("credit note", "CN"),
    ("bill of exchange", "BE"),
    ("sales contract", "SC"),
    ("purchase confirmation", "CP"),
    ("confirmation of purchase", "CP"),
    ("packing list", "PL"),
    ("warehouse receipt", "WR"),
    ("cargo manifest", "CM"),
    ("booking note", "BK"),
    ("booking confirmation", "BC"),
    ("shipping request", "SR"),
    ("letter of credit", "LC"),
    ("local letter of credit", "LLC"),
    ("lc amendment", "AMD"),
    ("letter of credit amendment", "AMD"),
    ("swift mt707", "AMD"),
    ("mt707", "AMD"),
    ("letter of guarantee", "LG"),
    ("trust receipt", "TR"),
    ("beneficiary certificate", "BEN_CERT"),
    ("certificate of origin", "CO"),
    ("export declaration", "ED"),
    ("import declaration", "ID"),
    ("export license", "EL"),
    ("customs clearance certificate", "CCC"),
    ("certificate of non-manipulation", "CNM"),
    ("cargo damage survey report", "CDR"),
    ("power of attorney", "POA"),
    ("business license", "BIZ_LIC"),
    ("inspection certificate", "IC"),
    ("weight certificate", "WC"),
    ("certificate of quality", "COA"),
    ("phytosanitary certificate", "PHYTO"),
    ("fumigation certificate", "FC"),
    ("health certificate", "HC"),
    ("material safety data sheet", "MSDS"),
    ("insurance policy", "INS"),
    ("insurance certificate", "IP"),
    ("insurance claim form", "ICF"),
    ("dangerous goods declaration", "DGD"),
    ("선하증권", "BL"),
    ("해상화물운송장", "SWB"),
    ("항공화물운송장", "AWB"),
    ("상업송장", "CI"),
    ("포장명세서", "PL"),
    ("수출신고필증", "ED"),
    ("수입신고필증", "ID"),
    ("원산지증명서", "CO"),
    ("신용장", "LC"),
    ("보험증권", "INS"),
    ("위험물신고서", "DGD"),
    ("선적통지", "SA"),
    ("도착통지", "AN"),
];

fn is_code_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// 질의에 적힌 59종 코드(`BL`, `MT707` …)와 별칭을 찾아 `(시작, 끝, 코드)` 로 돌려준다.
/// 짧은 코드를 영어 낱말로 오인하지 않도록 코드 자체는 대문자·경계가 맞을 때만 본다.
fn trade_alias_hits(query: &str) -> Vec<(usize, usize, &'static str)> {
    let lower = query.to_lowercase();
    let mut out = Vec::new();
    for &(alias, code) in TRADE_QUERY_ALIASES {
        let mut from = 0usize;
        while let Some(p) = lower[from..].find(alias) {
            let start = from + p;
            out.push((start, start + alias.len(), code));
            from = start + alias.len();
        }
    }
    for code in ALL_59_TRADE_DOC_CODES {
        // PO · COA 는 기존 업무 질의 종류(purchase_order · analysis_certificate)가 같은 코드를 쓰므로
        // 코드 표기만으로 무역 질의 종류를 하나 더 만들지 않는다 (기존 질의 계획 불변).
        if matches!(code, "PO" | "COA") {
            continue;
        }
        let mut from = 0usize;
        while let Some(p) = query[from..].find(code) {
            let start = from + p;
            let end = start + code.len();
            let before = query[..start].chars().next_back();
            let after = query[end..].chars().next();
            if !before.is_some_and(is_code_char) && !after.is_some_and(is_code_char) {
                out.push((start, end, code));
            }
            from = end;
        }
    }
    out
}

const MONTH_WORDS: &[(&str, u32)] = &[
    ("january", 1), ("february", 2), ("march", 3), ("april", 4), ("may", 5), ("june", 6), ("july", 7), ("august", 8),
    ("september", 9), ("october", 10), ("november", 11), ("december", 12),
    ("januar", 1), ("februar", 2), ("märz", 3), ("mai", 5), ("juni", 6), ("juli", 7), ("oktober", 10), ("dezember", 12),
    ("janvier", 1), ("février", 2), ("mars", 3), ("avril", 4), ("juin", 6), ("juillet", 7), ("août", 8), ("septembre", 9),
    ("octobre", 10), ("novembre", 11), ("décembre", 12),
    ("enero", 1), ("febrero", 2), ("marzo", 3), ("abril", 4), ("mayo", 5), ("junio", 6), ("julio", 7), ("agosto", 8),
    ("septiembre", 9), ("octubre", 10), ("noviembre", 11), ("diciembre", 12),
    ("gennaio", 1), ("febbraio", 2), ("aprile", 4), ("maggio", 5), ("giugno", 6), ("luglio", 7), ("settembre", 9),
    ("ottobre", 10), ("dicembre", 12),
    ("janeiro", 1), ("fevereiro", 2), ("março", 3), ("maio", 5), ("junho", 6), ("julho", 7), ("setembro", 9), ("outubro", 10),
    ("dezembro", 12),
    ("januari", 1), ("februari", 2), ("maart", 3), ("mei", 5), ("augustus", 8),
    ("lednu", 1), ("únoru", 2), ("březnu", 3), ("dubnu", 4), ("květnu", 5), ("červnu", 6), ("červenci", 7), ("srpnu", 8),
    ("září", 9), ("říjnu", 10), ("listopadu", 11), ("prosinci", 12),
    ("يناير", 1), ("فبراير", 2), ("مارس", 3), ("أبريل", 4), ("مايو", 5), ("يونيو", 6), ("يوليو", 7), ("أغسطس", 8), ("سبتمبر", 9),
    ("أكتوبر", 10), ("نوفمبر", 11), ("ديسمبر", 12),
    ("январь", 1), ("январе", 1), ("февраль", 2), ("феврале", 2), ("март", 3), ("марте", 3),
    ("апрель", 4), ("апреле", 4), ("май", 5), ("мае", 5), ("июнь", 6), ("июне", 6),
    ("июль", 7), ("июле", 7), ("август", 8), ("августе", 8), ("сентябрь", 9), ("сентябре", 9),
    ("октябрь", 10), ("октябре", 10), ("ноябрь", 11), ("ноябре", 11), ("декабрь", 12), ("декабре", 12),
    ("มกราคม", 1), ("กุมภาพันธ์", 2), ("มีนาคม", 3), ("เมษายน", 4), ("พฤษภาคม", 5), ("มิถุนายน", 6),
    ("กรกฎาคม", 7), ("สิงหาคม", 8), ("กันยายน", 9), ("ตุลาคม", 10), ("พฤศจิกายน", 11), ("ธันวาคม", 12),
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct QueryPlan {
    /// Target kinds (`insolvency` expands to the claim filing and the creditor schedule).
    pub kinds: Vec<String>,
    /// Identifier-like tokens (letters or digits joined by `-`, with at least one digit), original case.
    pub ids: Vec<String>,
    pub month: Option<u32>,
}

fn words(q: &str) -> Vec<String> {
    q.split(|c: char| c.is_whitespace() || ",.;:?!()「」、。，？".contains(c))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub fn read_query(query: &str) -> QueryPlan {
    let lower = query.to_lowercase();
    // Noun matches with their byte spans; a match inside a longer match does not count.
    let mut hits: Vec<(usize, usize, &str)> = Vec::new();
    for (kind, nouns) in NOUNS {
        for n in *nouns {
            let mut from = 0;
            while let Some(p) = lower[from..].find(n) {
                hits.push((from + p, from + p + n.len(), kind));
                from += p + n.len();
            }
        }
    }
    hits.extend(trade_alias_hits(query));
    let kept: Vec<&str> = hits
        .iter()
        .filter(|(s, e, _)| !hits.iter().any(|(s2, e2, _)| s2 <= s && e <= e2 && (e2 - s2) > (e - s)))
        .map(|(_, _, k)| *k)
        .collect();
    let mut kinds: Vec<String> = Vec::new();
    for k in kept {
        let expanded: &[&str] = if k == "insolvency" { &["creditor_claim", "creditor_list"] } else { std::slice::from_ref(&k) };
        for e in expanded {
            if !kinds.iter().any(|x| x == e) {
                kinds.push(e.to_string());
            }
        }
    }
    // Non-ASCII-bounded ASCII identifier extraction (handles unspaced CJK/Thai adjacent tokens).
    let mut ids: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in query.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            let trimmed = cur.trim_matches(|c| c == '-' || c == '_');
            if trimmed.len() >= 5
                && trimmed.chars().any(|c| c.is_ascii_digit())
                && trimmed.chars().any(|c| c.is_ascii_alphabetic())
            {
                ids.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        let trimmed = cur.trim_matches(|c| c == '-' || c == '_');
        if trimmed.len() >= 5
            && trimmed.chars().any(|c| c.is_ascii_digit())
            && trimmed.chars().any(|c| c.is_ascii_alphabetic())
        {
            ids.push(trimmed.to_string());
        }
    }
    let mut month = None;
    for w in words(query) {
        let trimmed = w.trim_start_matches("เดือน");
        if let Some((_, m)) = MONTH_WORDS.iter().find(|(mw, _)| *mw == w || *mw == trimmed) {
            month = Some(*m);
        }
    }
    if month.is_none() {
        for marker in ['월', '月'] {
            if let Some(p) = query.find(marker) {
                let digits: String = query[..p].chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
                if let Ok(m) = digits.parse::<u32>() {
                    if (1..=12).contains(&m) {
                        month = Some(m);
                    }
                }
            }
        }
    }
    QueryPlan { kinds, ids, month }
}

fn keys(d: &DocFacts) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Some((_, f)) = OWN.iter().find(|(k, _)| *k == d.kind) {
        if let Some(v) = d.fields.get(*f) {
            out.insert(v.trim().to_uppercase());
        }
    } else if is_trade_code(&d.kind) {
        for f in TRADE_ID_FIELDS {
            if let Some(v) = d.fields.get(*f) {
                if !v.trim().is_empty() {
                    out.insert(v.trim().to_uppercase());
                }
            }
        }
    }
    for f in LINKS {
        if let Some(v) = d.fields.get(*f) {
            for part in v.split(',') {
                let p = part.trim();
                if !p.is_empty() {
                    out.insert(p.to_uppercase());
                }
            }
        }
    }
    out
}

fn own_number(d: &DocFacts) -> Option<String> {
    if let Some(v) = OWN.iter().find(|(k, _)| *k == d.kind).and_then(|(_, f)| d.fields.get(*f)) {
        return Some(v.trim().to_uppercase());
    }
    if is_trade_code(&d.kind) {
        return TRADE_ID_FIELDS
            .iter()
            .find_map(|f| d.fields.get(*f))
            .map(|v| v.trim().to_uppercase());
    }
    None
}

fn month_of(d: &DocFacts) -> Option<u32> {
    DATE_FIELDS.iter().find_map(|f| d.fields.get(*f)).and_then(|v| v.get(5..7)).and_then(|m| m.parse().ok())
}

/// Ranked document ids: linked documents of the target kinds first (hop 0 → 1 → 2, a matching month first within a
/// hop, base order inside), then the rest of the base ranking. With no target kind the base ranking is returned.
pub fn relation_rank(plan: &QueryPlan, query: &str, docs: &[DocFacts], base: &[String]) -> Vec<(String, u8)> {
    let lower = query.to_lowercase();
    let pos: BTreeMap<&str, usize> = base.iter().enumerate().map(|(i, d)| (d.as_str(), i)).collect();
    let ids: BTreeSet<String> = plan.ids.iter().map(|s| s.to_uppercase()).collect();
    let doc_keys: Vec<BTreeSet<String>> = docs.iter().map(keys).collect();
    let mut targets: BTreeSet<String> = plan.kinds.iter().cloned().collect();
    if targets.len() > 1 {
        for d in docs {
            if own_number(d).is_some_and(|n| ids.contains(&n)) && targets.contains(&d.kind) {
                targets.remove(&d.kind);
            }
        }
    }
    if targets.is_empty() {
        return base.iter().map(|d| (d.clone(), u8::MAX)).collect();
    }
    let is_superseded_or_covert = |d: &DocFacts| {
        d.fields.get("superseded_by").is_some_and(|v| !v.trim().is_empty())
            || d.fields.get("is_covert").is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
    };
    let mut deg_e: HashMap<String, usize> = HashMap::new();
    for (i, kset) in doc_keys.iter().enumerate() {
        if is_superseded_or_covert(&docs[i]) {
            continue;
        }
        for k in kset {
            *deg_e.entry(k.clone()).or_insert(0) += 1;
        }
    }
    let key_weight = |k: &str| -> f64 {
        let deg = *deg_e.get(k).unwrap_or(&1).max(&1) as f64;
        1.0 / deg
    };
    let named = |d: &DocFacts| {
        NAMES.iter().any(|f| d.fields.get(*f).is_some_and(|v| v.chars().count() >= 3 && lower.contains(&v.to_lowercase())))
    };
    let anchors: Vec<usize> = (0..docs.len())
        .filter(|&i| !is_superseded_or_covert(&docs[i]) && (doc_keys[i].iter().any(|k| ids.contains(k)) || named(&docs[i])))
        .collect();
    let mut hop: BTreeMap<usize, u8> = anchors.iter().map(|&i| (i, 0u8)).collect();
    let mut hop_weight: HashMap<usize, f64> = anchors
        .iter()
        .map(|&i| {
            let w: f64 = doc_keys[i]
                .iter()
                .filter(|k| ids.contains(*k))
                .map(|k| key_weight(k))
                .sum();
            (i, if w > 0.0 { w } else { 1.0 })
        })
        .collect();
    let mut frontier: BTreeSet<String> = anchors.iter().flat_map(|&i| doc_keys[i].iter().cloned()).collect();
    frontier.extend(ids.iter().cloned());
    for h in 1..=2u8 {
        let mut next = BTreeSet::new();
        for (i, k) in doc_keys.iter().enumerate() {
            if hop.contains_key(&i) || is_superseded_or_covert(&docs[i]) {
                continue;
            }
            let shared_w: f64 = k.iter().filter(|x| frontier.contains(*x)).map(|x| key_weight(x)).sum();
            if shared_w > 0.0 {
                hop.insert(i, h);
                hop_weight.insert(i, shared_w);
                next.extend(k.iter().cloned());
            }
        }
        frontier.extend(next);
    }
    #[derive(Copy, Clone, PartialEq)]
    struct DescWeight(f64);
    impl Eq for DescWeight {}
    impl Ord for DescWeight {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            other.0.total_cmp(&self.0)
        }
    }
    impl PartialOrd for DescWeight {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }
    let mut linked: Vec<(u8, bool, DescWeight, usize, &str)> = hop
        .iter()
        .filter(|(i, _)| !is_superseded_or_covert(&docs[**i]) && targets.contains(&docs[**i].kind))
        .map(|(i, h)| {
            let d = &docs[*i];
            let month_miss = plan.month.is_some() && month_of(d) != plan.month;
            let w = hop_weight.get(i).copied().unwrap_or(0.0);
            (*h, month_miss, DescWeight(w), pos.get(d.doc_id.as_str()).copied().unwrap_or(usize::MAX), d.doc_id.as_str())
        })
        .collect();
    linked.sort();
    let mut out: Vec<(String, u8)> = linked.iter().map(|(h, _, _, _, id)| (id.to_string(), *h)).collect();
    let seen: BTreeSet<String> = out.iter().map(|(d, _)| d.clone()).collect();
    out.extend(base.iter().filter(|d| !seen.contains(*d)).map(|d| (d.clone(), u8::MAX)));
    out
}

/// Deterministic Map-phase digest across ALL matched/stored documents (zero LLM calls).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QueryDigest {
    pub total_docs: usize,
    pub by_kind: BTreeMap<String, usize>,
    pub by_month: BTreeMap<String, usize>,
    pub numeric_sums: BTreeMap<String, f64>,
    pub top_values: BTreeMap<String, Vec<(String, usize)>>,
}

fn parse_numeric_fact(raw: &str) -> Option<f64> {
    let mut buf = String::with_capacity(raw.len());
    let mut saw_digit = false;
    let mut saw_dot = false;
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            buf.push(ch);
            saw_digit = true;
        } else if ch == '.' && !saw_dot && saw_digit {
            buf.push('.');
            saw_dot = true;
        } else if ch == ',' {
            continue;
        } else if saw_digit {
            break;
        }
    }
    if saw_digit {
        buf.parse::<f64>().ok().filter(|v| v.is_finite())
    } else {
        None
    }
}

/// Maps all `docs` into exact counts, monthly buckets, numeric sums, and top categorical values
/// without truncating the corpus to top-3 or invoking an LLM.
pub fn aggregate_docs_map(docs: &[DocFacts]) -> QueryDigest {
    let mut digest = QueryDigest {
        total_docs: docs.len(),
        ..Default::default()
    };
    let mut cat_counts: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();

    for d in docs {
        let kind_key = if d.kind.trim().is_empty() {
            "unknown".to_string()
        } else {
            d.kind.trim().to_string()
        };
        *digest.by_kind.entry(kind_key).or_insert(0) += 1;

        for df in DATE_FIELDS {
            if let Some(raw_date) = d.fields.get(*df) {
                let ym: String = raw_date.trim().chars().take(7).collect();
                if !ym.is_empty() {
                    *digest.by_month.entry(ym).or_insert(0) += 1;
                    break;
                }
            }
        }

        for (k, v) in &d.fields {
            if NAMES.contains(&k.as_str()) {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    *cat_counts
                        .entry(k.clone())
                        .or_default()
                        .entry(trimmed.to_string())
                        .or_insert(0) += 1;
                }
            }
            if matches!(
                k.as_str(),
                "amount" | "amt_krw" | "total" | "total_amount" | "claim_amount" | "paid_amount" | "qty" | "weight_kg"
            ) {
                if let Some(num) = parse_numeric_fact(v) {
                    *digest.numeric_sums.entry(k.clone()).or_insert(0.0) += num;
                }
            }
        }
    }

    for (field, counts) in cat_counts {
        let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(5);
        digest.top_values.insert(field, ranked);
    }

    digest
}

/// Formats the single LLM Reduce prompt using UTF-8 char-safe truncation (never byte-slices mid-codepoint).
pub fn format_reduce_prompt(
    query: &str,
    digest: &QueryDigest,
    top_docs: &[DocFacts],
    max_chars: usize,
) -> String {
    let mut out = String::new();
    out.push_str("질의: ");
    out.push_str(query.trim());
    out.push_str(&format!("\n전체 집계(Map): 총 {}건", digest.total_docs));
    if !digest.by_kind.is_empty() {
        let kinds: Vec<String> = digest.by_kind.iter().map(|(k, v)| format!("{k}={v}")).collect();
        out.push_str(&format!("\n유형별: {}", kinds.join(", ")));
    }
    if !digest.by_month.is_empty() {
        let months: Vec<String> = digest.by_month.iter().map(|(k, v)| format!("{k}={v}")).collect();
        out.push_str(&format!("\n월별: {}", months.join(", ")));
    }
    if !digest.numeric_sums.is_empty() {
        let sums: Vec<String> = digest
            .numeric_sums
            .iter()
            .map(|(k, v)| format!("{k}={v:.0}"))
            .collect();
        out.push_str(&format!("\n수치 합계: {}", sums.join(", ")));
    }
    if !top_docs.is_empty() {
        out.push_str("\n대표 문서:");
        for d in top_docs.iter().take(5) {
            let fields_str: Vec<String> = d.fields.iter().map(|(k, v)| format!("{k}:{v}")).collect();
            out.push_str(&format!("\n- [{}] {} ({})", d.kind, d.doc_id, fields_str.join(", ")));
        }
    }
    if out.chars().count() <= max_chars {
        out
    } else {
        out.chars().take(max_chars).collect()
    }
}

/// Combines raw-score-proportional `AdaptiveScopeBoost` with single-stage reciprocal rank fusion (`fuse_available_tracks`).
pub fn score_with_adaptive_scope_rrf(
    in_scope_scores: &[(String, f32)],
    global_ranked: &[String],
    boost: AdaptiveScopeBoost,
    rrf_k: f32,
) -> Vec<(String, f32)> {
    let mut scoped: Vec<(String, f32)> = in_scope_scores
        .iter()
        .map(|(id, raw)| (id.clone(), raw + boost.boost(*raw)))
        .collect();
    scoped.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let scoped_ids: Vec<String> = scoped.into_iter().map(|(id, _)| id).collect();
    let tracks = [
        RankedTrack {
            weight: 0.65,
            ranked: if scoped_ids.is_empty() { None } else { Some(&scoped_ids) },
        },
        RankedTrack {
            weight: 0.35,
            ranked: if global_ranked.is_empty() { None } else { Some(global_ranked) },
        },
    ];
    fuse_available_tracks(&tracks, rrf_k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(id: &str, kind: &str, fields: &[(&str, &str)]) -> DocFacts {
        DocFacts { doc_id: id.into(), kind: kind.into(), fields: fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
    }

    #[test]
    fn anchor_kind_is_dropped_and_links_are_followed() {
        let docs = vec![
            doc("c", "contract", &[("contract_no", "CT-26-031"), ("site_id", "ST-9"), ("contractor", "Kraemer Hochbau GmbH")]),
            doc("p1", "progress_claim", &[("claim_no", "PC-26-101"), ("contract_no", "CT-26-031")]),
            doc("w1", "permit_to_work", &[("permit_no", "PTW-26-701"), ("site_id", "ST-9"), ("doc_date", "2026-07-02")]),
            doc("w2", "permit_to_work", &[("permit_no", "PTW-26-702"), ("site_id", "ST-8")]),
        ];
        let base: Vec<String> = ["c", "w2", "p1", "w1"].iter().map(|s| s.to_string()).collect();
        let plan = read_query("progress payment claims under contract CT-26-031");
        assert_eq!(plan.kinds, vec!["contract", "progress_claim"]);
        assert_eq!(relation_rank(&plan, "progress payment claims under contract CT-26-031", &docs, &base)[0].0, "p1");
        let q = "Arbeitserlaubnisse auf der Baustelle von Kraemer Hochbau GmbH";
        let r = relation_rank(&read_query(q), q, &docs, &base);
        assert_eq!(r[0], ("w1".to_string(), 1));
        assert_eq!(read_query("9월 송도 현장의 주간 근로시간 기록표").month, Some(9));
        assert_eq!(read_query("fogli ore settimanali del cantiere X a settembre").month, Some(9));
        assert_eq!(read_query("契約 CT-26-031 の出来高請求書").kinds, vec!["contract", "progress_claim"]);

        // 15-lang expansion: zh-tw, ru, th + unspaced non-ASCII bounded IDs.
        let zhtw = read_query("訂單PO-26-991在9月的請款單");
        assert_eq!(zhtw.ids, vec!["PO-26-991"]);
        assert_eq!(zhtw.month, Some(9));
        assert_eq!(zhtw.kinds, vec!["purchase_order", "invoice"]);

        let ru = read_query("заказ PO-26-991 и счет-фактура в марте");
        assert_eq!(ru.ids, vec!["PO-26-991"]);
        assert_eq!(ru.month, Some(3));
        assert_eq!(ru.kinds, vec!["purchase_order", "invoice"]);

        let th = read_query("ใบแจ้งหนี้INV-789 เดือนมกราคม");
        assert_eq!(th.ids, vec!["INV-789"]);
        assert_eq!(th.month, Some(1));
        assert_eq!(th.kinds, vec!["invoice"]);
    }

    #[test]
    fn trade_59_codes_are_queryable_without_changing_business_kinds() {
        let plan = read_query("MT707 amendment for LC-26-001 with B/L and commercial invoice");
        assert!(plan.kinds.contains(&"AMD".to_string()), "{:?}", plan.kinds);
        assert!(plan.kinds.contains(&"BL".to_string()), "{:?}", plan.kinds);
        assert!(plan.kinds.contains(&"CI".to_string()), "{:?}", plan.kinds);
        assert_eq!(read_query("purchase order PO-26-991").kinds, vec!["purchase_order"]);

        let docs = vec![
            doc("lc", "LC", &[("doc_number", "LC-26-001")]),
            doc("amd", "AMD", &[("doc_number", "AMD-26-001"), ("lc_no", "LC-26-001")]),
            doc("bl", "BL", &[("doc_number", "BL-26-001"), ("lc_no", "LC-26-001")]),
        ];
        let base: Vec<String> = ["lc", "bl", "amd"].iter().map(|s| s.to_string()).collect();
        let q = "BL under LC-26-001";
        let ranked = relation_rank(&read_query(q), q, &docs, &base);
        assert_eq!(ranked[0].0, "bl", "{ranked:?}");
    }

    #[test]
    fn hub_degree_normalization_ranks_specific_link_over_broad_hub_and_excludes_superseded() {
        let docs = vec![
            doc("anchor", "contract", &[("contract_no", "CT-26-001"), ("site_id", "HUB-SITE"), ("contractor", "Acme Build GmbH")]),
            doc("broad_hub_claim", "progress_claim", &[("claim_no", "PC-1"), ("site_id", "HUB-SITE")]),
            doc("hub_peer1", "permit_to_work", &[("permit_no", "PTW-1"), ("site_id", "HUB-SITE")]),
            doc("hub_peer2", "permit_to_work", &[("permit_no", "PTW-2"), ("site_id", "HUB-SITE")]),
            doc("specific_claim", "progress_claim", &[("claim_no", "PC-2"), ("contract_no", "CT-26-001")]),
            doc("old_claim", "progress_claim", &[("claim_no", "PC-3"), ("contract_no", "CT-26-001"), ("superseded_by", "PC-2")]),
        ];
        // Deliberately rank broad_hub_claim first in base order.
        let base: Vec<String> = ["broad_hub_claim", "old_claim", "specific_claim"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let q = "progress payment claims for Acme Build GmbH";
        let ranked = relation_rank(&read_query(q), q, &docs, &base);
        assert_eq!(ranked[0], ("specific_claim".to_string(), 1));
        assert_eq!(ranked[1], ("broad_hub_claim".to_string(), 1));
        assert_eq!(ranked.iter().find(|(id, _)| id == "old_claim").map(|(_, h)| *h), Some(u8::MAX));
    }

    #[test]
    fn map_reduce_digest_char_safe_truncation_and_adaptive_scope_rrf() {
        let docs = vec![
            doc(
                "pc-1",
                "progress_claim",
                &[("period_month", "2026-09"), ("amount", "1,250,000원"), ("contractor", "한국건설")],
            ),
            doc(
                "pc-2",
                "progress_claim",
                &[("period_month", "2026-09"), ("amount", "750,000원"), ("contractor", "한국건설")],
            ),
            doc("inv-1", "invoice", &[("doc_date", "2026-10-03"), ("amount", "500,000")]),
        ];
        let digest = aggregate_docs_map(&docs);
        assert_eq!(digest.total_docs, 3);
        assert_eq!(digest.by_kind.get("progress_claim").copied(), Some(2));
        assert_eq!(digest.by_month.get("2026-09").copied(), Some(2));
        assert!((digest.numeric_sums["amount"] - 2_500_000.0).abs() < 1e-6);

        // Truncation inside multi-byte Hangul strings must never panic and stays <= limit chars.
        let truncated = format_reduce_prompt("9월 한국건설 기성 합계 알려줘", &digest, &docs, 42);
        assert!(truncated.chars().count() <= 42);

        let fused = score_with_adaptive_scope_rrf(
            &[("weak".into(), 0.43), ("strong".into(), 0.62)],
            &["global_top".into(), "strong".into(), "weak".into()],
            AdaptiveScopeBoost::CHECKPOINT_L1,
            60.0,
        );
        assert_eq!(fused[0].0, "strong");
    }
}
