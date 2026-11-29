"""
데이터 언어 팩 · 질의 언어 도우미 (louis-vision 업무 문서 N:N, v1)
==================================================================

데이터 언어(문서를 쓰는 회사의 언어) 4개: ko · en · ja · de — logis-center 관계형 v2 와 같은 구성.
질의 언어 12개: ko · en · ja · zh-hans · de · fr · es · it · pt · nl · cs · ar.

문서 라벨은 필드마다 두 꼴(variant 0 · 1)을 둡니다. 같은 서식이라도 회사 · 서식 변형마다 다른 라벨을 써서,
라벨 글자 하나에 맞춘 추출 규칙이 아니라 '라벨의 뜻'을 읽는지 잽니다.
개인 식별 번호(Rule 4)는 숫자 없이 자리표시만 씁니다: [RRN_REDACTED] · [MYNUMBER_REDACTED].
"""

DATA_LANGS = ["ko", "en", "ja", "de"]
QUERY_LANGS = ["ko", "en", "ja", "zh-hans", "de", "fr", "es", "it", "pt", "nl", "cs", "ar"]

COMPANIES = [
    {"key": "hanbit", "code": "HB", "lang": "ko", "name": "한빛건설산업(주)", "currency": "KRW"},
    {"key": "northgate", "code": "NG", "lang": "en", "name": "Northgate Engineering Ltd.", "currency": "USD"},
    {"key": "minato", "code": "MN", "lang": "ja", "name": "株式会社みなと工業", "currency": "JPY"},
    {"key": "rheinwerk", "code": "RW", "lang": "de", "name": "Rheinwerk Bau GmbH", "currency": "EUR"},
]

PEOPLE = {
    "ko": ["김민준", "이서연", "박지호", "최유진", "정하늘", "강도윤", "윤채원", "임태오"],
    "en": ["Oliver Hayes", "Emma Clarke", "Noah Bennett", "Ava Turner", "Liam Foster", "Mia Collins", "Ethan Price", "Grace Ward"],
    "ja": ["佐藤 健太", "鈴木 美咲", "高橋 翔", "田中 結衣", "伊藤 蓮", "渡辺 陽菜", "山本 大和", "中村 葵"],
    "de": ["Lukas Becker", "Anna Schmidt", "Felix Wagner", "Lea Hoffmann", "Jonas Weber", "Mia Fischer", "Paul Richter", "Emma Koch"],
}

ORGS = {
    "ko": {
        "contractor": ["대성종합건설(주)", "서해토건(주)", "누리엔지니어링(주)"],
        "supplier": ["동방철강(주)", "한결알루미늄(주)", "청림산업(주)", "새빛화학(주)"],
        "agency": ["한국산업기술기획평가원", "정보통신기획평가원"],
        "hospital": ["인하대학교병원", "송도 바른정형외과의원"],
        "insurer": "푸른생명보험(주)",
        "court": "서울회생법원",
    },
    "en": {
        "contractor": ["Harbourline Builders Ltd.", "Crestmoor Civil Works Ltd.", "Ashford Construction plc"],
        "supplier": ["Kestrel Steel Supply Ltd.", "Brightwater Metals Ltd.", "Fenwick Industrial Ltd.", "Corran Chemicals Ltd."],
        "agency": ["Innovate UK", "Engineering and Physical Sciences Research Council"],
        "hospital": ["St Anne's Hospital", "Eastport Orthopaedic Clinic"],
        "insurer": "Bluewater Health Assurance Ltd.",
        "court": "High Court of Justice, Business and Property Courts",
    },
    "ja": {
        "contractor": ["大和建設株式会社", "湾岸土木株式会社", "東邦エンジニアリング株式会社"],
        "supplier": ["日之出鋼材株式会社", "光洋アルミ株式会社", "北斗産業株式会社", "三和化学株式会社"],
        "agency": ["新エネルギー・産業技術総合開発機構", "科学技術振興機構"],
        "hospital": ["横浜みなと総合病院", "川崎整形外科クリニック"],
        "insurer": "あおば生命保険株式会社",
        "court": "東京地方裁判所",
    },
    "de": {
        "contractor": ["Kraemer Hochbau GmbH", "Lindner Tiefbau AG", "Brandt Ingenieurbau GmbH"],
        "supplier": ["Ruhrstahl Handels GmbH", "Alutec Profile GmbH", "Weserland Industrie GmbH", "Elbchemie AG"],
        "agency": ["Projektträger Jülich", "VDI/VDE Innovation + Technik GmbH"],
        "hospital": ["Klinikum Duisburg Mitte", "Orthopädische Praxis am Rhein"],
        "insurer": "Rheinische Krankenversicherung AG",
        "court": "Amtsgericht Köln – Insolvenzgericht",
    },
}

SITES = {
    "ko": ["인천 송도 물류센터 신축공사", "평택 반도체 부지 정지공사"],
    "en": ["Riverside Logistics Hub", "Eastport Substation Upgrade"],
    "ja": ["横浜港 倉庫新築工事", "川崎 変電所 改修工事"],
    "de": ["Logistikzentrum Duisburg Neubau", "Umspannwerk Köln Erweiterung"],
}

GRANT_TITLES = {
    "ko": ["저탄소 콘크리트 배합 실증", "건설현장 안전 센서 플랫폼 개발"],
    "en": ["Low-carbon concrete mix validation", "Site safety sensor platform"],
    "ja": ["低炭素コンクリート配合の実証", "建設現場安全センサー基盤の開発"],
    "de": ["Validierung CO2-armer Betonrezepturen", "Sensorplattform für Baustellensicherheit"],
}

WORK_TYPES = {
    "ko": ["밀폐공간 작업", "고소 작업", "화기 작업"],
    "en": ["Confined space entry", "Work at height", "Hot work"],
    "ja": ["密閉空間作業", "高所作業", "火気作業"],
    "de": ["Arbeiten in engen Räumen", "Arbeiten in der Höhe", "Heißarbeiten"],
}

PASS = {"ko": ("합격", "불합격"), "en": ("PASS", "FAIL"), "ja": ("合格", "不合格"), "de": ("bestanden", "nicht bestanden")}
SIGNED = {"ko": ("서명 완료", "미서명"), "en": ("Signed", "Not signed"), "ja": ("署名済", "未署名"),
          "de": ("unterschrieben", "nicht unterschrieben")}
GOV_ID = {"ko": ("주민등록번호", "[RRN_REDACTED]"), "ja": ("マイナンバー", "[MYNUMBER_REDACTED]")}

# 제품: CBAM 대상 품목(철강 · 알루미늄 · 시멘트 · 비료 · 수소). 질의 12개 언어 이름 = 번역(언어 건너기를 잼).
PRODUCTS = [
    {"ko": "구조용 강판", "en": "Structural steel plate", "ja": "構造用鋼板", "zh-hans": "结构钢板", "de": "Baustahlblech",
     "fr": "Tôle d'acier de construction", "es": "Chapa de acero estructural", "it": "Lamiera d'acciaio strutturale",
     "pt": "Chapa de aço estrutural", "nl": "Constructiestaalplaat", "cs": "Konstrukční ocelový plech", "ar": "لوح فولاذ إنشائي"},
    {"ko": "알루미늄 압출 형재", "en": "Aluminium extrusion profile", "ja": "アルミ押出形材", "zh-hans": "铝挤压型材",
     "de": "Aluminium-Strangpressprofil", "fr": "Profilé en aluminium extrudé", "es": "Perfil de aluminio extruido",
     "it": "Profilo in alluminio estruso", "pt": "Perfil de alumínio extrudado", "nl": "Aluminium extrusieprofiel",
     "cs": "Hliníkový tažený profil", "ar": "مقطع ألومنيوم مبثوق"},
    {"ko": "시멘트 클링커", "en": "Cement clinker", "ja": "セメントクリンカー", "zh-hans": "水泥熟料", "de": "Zementklinker",
     "fr": "Clinker de ciment", "es": "Clínker de cemento", "it": "Clinker di cemento", "pt": "Clínquer de cimento",
     "nl": "Cementklinker", "cs": "Cementový slínek", "ar": "كلنكر الإسمنت"},
    {"ko": "질소 비료", "en": "Nitrogen fertiliser", "ja": "窒素肥料", "zh-hans": "氮肥", "de": "Stickstoffdünger",
     "fr": "Engrais azoté", "es": "Fertilizante nitrogenado", "it": "Fertilizzante azotato", "pt": "Fertilizante nitrogenado",
     "nl": "Stikstofmeststof", "cs": "Dusíkaté hnojivo", "ar": "سماد نيتروجيني"},
    {"ko": "수소 저장 탱크", "en": "Hydrogen storage tank", "ja": "水素貯蔵タンク", "zh-hans": "储氢罐",
     "de": "Wasserstoffspeichertank", "fr": "Réservoir de stockage d'hydrogène", "es": "Tanque de almacenamiento de hidrógeno",
     "it": "Serbatoio di stoccaggio dell'idrogeno", "pt": "Tanque de armazenamento de hidrogênio", "nl": "Waterstofopslagtank",
     "cs": "Zásobník na vodík", "ar": "خزان تخزين الهيدروجين"},
    {"ko": "이음매 없는 강관", "en": "Seamless steel pipe", "ja": "継目無鋼管", "zh-hans": "无缝钢管", "de": "Nahtloses Stahlrohr",
     "fr": "Tube en acier sans soudure", "es": "Tubo de acero sin costura", "it": "Tubo d'acciaio senza saldatura",
     "pt": "Tubo de aço sem costura", "nl": "Naadloze stalen buis", "cs": "Bezešvá ocelová trubka", "ar": "أنبوب فولاذي غير ملحوم"},
]

# 서식 제목 (데이터 언어)
TITLES = {
    "CONTRACT": {"ko": "공사도급계약서", "en": "Construction Contract", "ja": "工事請負契約書", "de": "Bauvertrag"},
    "PROGRESS_CLAIM": {"ko": "기성금 청구서", "en": "Progress Payment Claim", "ja": "出来高請求書", "de": "Abschlagsrechnung"},
    "PAYMENT_CERT": {"ko": "기성금 지급확인서", "en": "Payment Certificate", "ja": "出来高支払確認書", "de": "Zahlungsbestätigung"},
    "GRANT": {"ko": "연구개발과제 협약서", "en": "R&D Grant Agreement", "ja": "研究開発委託契約書", "de": "Fördervereinbarung"},
    "EXPENSE": {"ko": "연구비 집행명세서", "en": "Grant Expenditure Statement", "ja": "研究費執行明細書", "de": "Mittelverwendungsnachweis"},
    "CREDITOR_CLAIM": {"ko": "회생채권 신고서", "en": "Proof of Debt", "ja": "再生債権届出書", "de": "Forderungsanmeldung"},
    "CREDITOR_LIST": {"ko": "회생채권자 목록", "en": "Schedule of Creditors", "ja": "再生債権者一覧表", "de": "Gläubigerverzeichnis"},
    "PO": {"ko": "발주서", "en": "Purchase Order", "ja": "注文書", "de": "Bestellung"},
    "GR": {"ko": "입고 검수서", "en": "Goods Received Note", "ja": "入庫検収書", "de": "Wareneingangsschein"},
    "INVOICE": {"ko": "전자세금계산서", "en": "Supplier Invoice", "ja": "請求書", "de": "Eingangsrechnung"},
    "MED_CLAIM": {"ko": "실손의료보험금 청구서", "en": "Medical Expenses Claim Form", "ja": "医療保険金請求書", "de": "Antrag auf Kostenerstattung"},
    "ASSESSMENT": {"ko": "보험금 심사결과 통지서", "en": "Claim Assessment Notice", "ja": "保険金査定結果通知書", "de": "Leistungsbescheid"},
    "COA": {"ko": "시험성적서", "en": "Certificate of Analysis", "ja": "試験成績書", "de": "Prüfzeugnis 3.1"},
    "CBAM": {"ko": "CBAM 내재배출량 신고서", "en": "CBAM Embedded Emissions Report", "ja": "CBAM 内包排出量報告書", "de": "CBAM-Emissionsbericht"},
    "PTW": {"ko": "안전작업허가서", "en": "Permit to Work", "ja": "安全作業許可書", "de": "Arbeitserlaubnisschein"},
    "TIMESHEET": {"ko": "주간 근로시간 기록표", "en": "Weekly Timesheet", "ja": "週間労働時間記録表", "de": "Wöchentlicher Stundennachweis"},
}

# 필드 라벨: [variant 0, variant 1]
LABELS = {
    "doc_date": {"ko": ["작성일", "발행일자"], "en": ["Date", "Date of issue"], "ja": ["作成日", "発行日"], "de": ["Datum", "Ausstellungsdatum"]},
    "contract_no": {"ko": ["계약번호", "도급계약 번호"], "en": ["Contract No.", "Contract reference"], "ja": ["契約番号", "請負契約番号"],
                    "de": ["Vertragsnummer", "Vertrags-Nr."]},
    "contractor": {"ko": ["수급인", "시공사"], "en": ["Contractor", "Main contractor"], "ja": ["請負者", "施工会社"],
                   "de": ["Auftragnehmer", "Bauunternehmen"]},
    "site_name": {"ko": ["공사명", "현장명"], "en": ["Project", "Site"], "ja": ["工事名", "現場名"], "de": ["Bauvorhaben", "Baustelle"]},
    "site_id": {"ko": ["현장코드", "현장 ID"], "en": ["Site ID", "Site code"], "ja": ["現場コード", "現場ID"], "de": ["Baustellen-ID", "Baustellencode"]},
    "contract_sum": {"ko": ["계약금액", "총 도급금액"], "en": ["Contract sum", "Total contract amount"], "ja": ["契約金額", "請負代金額"],
                     "de": ["Vertragssumme", "Auftragssumme"]},
    "period": {"ko": ["공사기간", "공기"], "en": ["Construction period", "Term"], "ja": ["工期", "工事期間"], "de": ["Bauzeit", "Ausführungszeitraum"]},
    "claim_no": {"ko": ["청구번호", "기성 청구번호"], "en": ["Claim No.", "Payment claim ref."], "ja": ["請求番号", "出来高請求番号"],
                 "de": ["Rechnungsnummer", "Abschlags-Nr."]},
    "round": {"ko": ["회차", "기성 회차"], "en": ["Claim round", "Stage"], "ja": ["回次", "出来高回"], "de": ["Abschlag", "Teilzahlung Nr."]},
    "progress_pct": {"ko": ["공정률", "누계 공정률"], "en": ["Progress", "Cumulative progress"], "ja": ["進捗率", "累計出来高率"],
                     "de": ["Baufortschritt", "Leistungsstand"]},
    "claimed_amount": {"ko": ["청구금액", "금회 청구액"], "en": ["Amount claimed", "This claim"], "ja": ["請求金額", "今回請求額"],
                       "de": ["Rechnungsbetrag", "Abschlagsbetrag"]},
    "cert_no": {"ko": ["확인번호", "지급확인 번호"], "en": ["Certificate No.", "Cert. ref."], "ja": ["確認番号", "支払確認番号"],
                "de": ["Bestätigungs-Nr.", "Beleg-Nr."]},
    "approved_amount": {"ko": ["지급승인액", "확정 지급액"], "en": ["Approved amount", "Certified amount"], "ja": ["支払承認額", "確定支払額"],
                        "de": ["Freigegebener Betrag", "Bestätigter Betrag"]},
    "grant_id": {"ko": ["과제번호", "협약 과제번호"], "en": ["Grant ID", "Grant reference"], "ja": ["課題番号", "研究課題番号"],
                 "de": ["Förderkennzeichen", "FKZ"]},
    "grant_title": {"ko": ["과제명", "연구과제명"], "en": ["Project title", "Research project"], "ja": ["課題名", "研究課題名"],
                    "de": ["Projekttitel", "Vorhaben"]},
    "agency": {"ko": ["전문기관", "지원기관"], "en": ["Funding body", "Funder"], "ja": ["委託機関", "配分機関"], "de": ["Projektträger", "Fördergeber"]},
    "pi": {"ko": ["연구책임자", "과제책임자"], "en": ["Principal investigator", "Project lead"], "ja": ["研究代表者", "研究責任者"],
           "de": ["Projektleitung", "Projektleiter/in"]},
    "budget": {"ko": ["총 연구비", "협약금액"], "en": ["Total award", "Grant amount"], "ja": ["総研究費", "委託金額"], "de": ["Fördersumme", "Gesamtbudget"]},
    "statement_no": {"ko": ["명세서 번호", "집행번호"], "en": ["Statement No.", "Expenditure ref."], "ja": ["明細書番号", "執行番号"],
                     "de": ["Nachweis-Nr.", "Buchungs-Nr."]},
    "period_month": {"ko": ["집행월", "정산월"], "en": ["Month", "Reporting month"], "ja": ["執行月", "精算月"], "de": ["Monat", "Abrechnungsmonat"]},
    "invoice_total": {"ko": ["세금계산서 합계", "증빙 합계"], "en": ["Invoice total", "Invoices subtotal"], "ja": ["請求書合計", "証憑合計"],
                      "de": ["Rechnungssumme", "Summe Rechnungen"]},
    "card_ledger_total": {"ko": ["법인카드 합계", "카드 사용 합계"], "en": ["Corporate card total", "Card ledger total"],
                          "ja": ["法人カード合計", "カード利用合計"], "de": ["Firmenkarte gesamt", "Kartenumsätze gesamt"]},
    "invoice_refs": {"ko": ["관련 계산서", "증빙 계산서 번호"], "en": ["Invoices", "Supporting invoices"], "ja": ["関連請求書", "証憑請求書番号"],
                     "de": ["Zugehörige Rechnungen", "Belegrechnungen"]},
    "filing_no": {"ko": ["신고번호", "접수번호"], "en": ["Filing No.", "Proof reference"], "ja": ["届出番号", "受付番号"],
                  "de": ["Anmelde-Nr.", "Anmeldenummer"]},
    "debtor_id": {"ko": ["사건번호", "회생사건 번호"], "en": ["Case No.", "Case number"], "ja": ["事件番号", "再生事件番号"],
                  "de": ["Aktenzeichen", "Verfahrens-Az."]},
    "debtor_name": {"ko": ["채무자", "채무자 상호"], "en": ["Debtor", "Debtor company"], "ja": ["再生債務者", "債務者"], "de": ["Schuldnerin", "Schuldner"]},
    "creditor": {"ko": ["채권자", "신고인"], "en": ["Creditor", "Claimant"], "ja": ["債権者", "届出人"], "de": ["Gläubiger", "Anmeldende Gläubigerin"]},
    "principal_krw": {"ko": ["채권 원금", "원금"], "en": ["Principal", "Principal amount"], "ja": ["債権元本", "元本"], "de": ["Hauptforderung", "Forderungsbetrag"]},
    "creditor_count": {"ko": ["채권자 수", "신고 채권자 수"], "en": ["Number of creditors", "Creditors"], "ja": ["債権者数", "届出債権者数"],
                       "de": ["Anzahl Gläubiger", "Gläubigerzahl"]},
    "total_principal": {"ko": ["채권 총액", "신고 총액"], "en": ["Total claims", "Aggregate principal"], "ja": ["債権総額", "届出総額"],
                        "de": ["Summe der Forderungen", "Forderungen gesamt"]},
    "court": {"ko": ["관할 법원", "법원"], "en": ["Court", "Court"], "ja": ["管轄裁判所", "裁判所"], "de": ["Gericht", "Insolvenzgericht"]},
    "po_no": {"ko": ["발주번호", "주문번호"], "en": ["PO No.", "Purchase order"], "ja": ["注文番号", "発注番号"], "de": ["Bestellnummer", "Bestell-Nr."]},
    "supplier": {"ko": ["공급자", "거래처"], "en": ["Supplier", "Vendor"], "ja": ["仕入先", "取引先"], "de": ["Lieferant", "Lieferfirma"]},
    "biz_no": {"ko": ["사업자등록번호", "등록번호"], "en": ["Company No.", "Registration No."], "ja": ["登録番号", "適格請求書発行事業者登録番号"],
               "de": ["USt-IdNr.", "Steuernummer"]},
    "item": {"ko": ["품목", "품명"], "en": ["Item", "Description"], "ja": ["品目", "品名"], "de": ["Artikel", "Bezeichnung"]},
    "qty": {"ko": ["발주수량", "수량"], "en": ["Quantity ordered", "Qty"], "ja": ["注文数量", "数量"], "de": ["Bestellmenge", "Menge"]},
    "unit_price": {"ko": ["단가", "공급단가"], "en": ["Unit price", "Price per unit"], "ja": ["単価", "単位価格"], "de": ["Einzelpreis", "Stückpreis"]},
    "amount": {"ko": ["합계금액", "공급가액"], "en": ["Total", "Amount"], "ja": ["合計金額", "金額"], "de": ["Gesamtbetrag", "Summe"]},
    "gr_no": {"ko": ["검수번호", "입고번호"], "en": ["GRN No.", "Receipt no."], "ja": ["検収番号", "入庫番号"], "de": ["Wareneingangs-Nr.", "WE-Nummer"]},
    "gr_qty": {"ko": ["입고수량", "검수수량"], "en": ["Quantity received", "Received qty"], "ja": ["入庫数量", "検収数量"],
               "de": ["Eingangsmenge", "Gelieferte Menge"]},
    "invoice_no": {"ko": ["승인번호", "계산서 번호"], "en": ["Invoice No.", "Invoice number"], "ja": ["請求書番号", "インボイス番号"],
                   "de": ["Rechnungsnummer", "Rechnungs-Nr."]},
    "invoice_qty": {"ko": ["청구수량", "공급수량"], "en": ["Quantity invoiced", "Billed qty"], "ja": ["請求数量", "納品数量"],
                    "de": ["Berechnete Menge", "Rechnungsmenge"]},
    "med_claim_no": {"ko": ["청구번호", "접수번호"], "en": ["Claim No.", "Claim reference"], "ja": ["請求番号", "受付番号"],
                     "de": ["Schadennummer", "Antragsnummer"]},
    "policy_no": {"ko": ["증권번호", "보험증권 번호"], "en": ["Policy No.", "Policy number"], "ja": ["証券番号", "保険証券番号"],
                  "de": ["Versicherungsschein-Nr.", "Policennummer"]},
    "insured": {"ko": ["피보험자", "청구인"], "en": ["Insured person", "Claimant"], "ja": ["被保険者", "請求者"], "de": ["Versicherte Person", "Antragsteller/in"]},
    "hospital": {"ko": ["진료기관", "병원명"], "en": ["Hospital", "Treating provider"], "ja": ["医療機関", "病院名"], "de": ["Klinik", "Leistungserbringer"]},
    "claimed": {"ko": ["청구금액", "진료비 합계"], "en": ["Amount claimed", "Medical costs"], "ja": ["請求金額", "医療費合計"],
                "de": ["Antragsbetrag", "Behandlungskosten"]},
    "incident_site": {"ko": ["사고 현장", "재해 발생 현장"], "en": ["Incident site", "Site of injury"], "ja": ["事故現場", "災害発生現場"],
                      "de": ["Unfallort", "Baustelle (Unfall)"]},
    "assess_no": {"ko": ["심사번호", "사정번호"], "en": ["Assessment No.", "Notice ref."], "ja": ["査定番号", "審査番号"], "de": ["Bescheid-Nr.", "Prüfnummer"]},
    "policy_limit": {"ko": ["보상한도", "가입금액 한도"], "en": ["Policy limit", "Cover limit"], "ja": ["支払限度額", "補償限度額"],
                     "de": ["Leistungsgrenze", "Höchstbetrag"]},
    "assessed_amount": {"ko": ["심사금액", "지급결정액"], "en": ["Assessed amount", "Approved payout"], "ja": ["査定金額", "支払決定額"],
                        "de": ["Anerkannter Betrag", "Erstattungsbetrag"]},
    "batch_no": {"ko": ["배치번호", "로트번호"], "en": ["Batch No.", "Lot number"], "ja": ["バッチ番号", "ロット番号"], "de": ["Chargennummer", "Charge"]},
    "product": {"ko": ["제품명", "품명"], "en": ["Product", "Material"], "ja": ["製品名", "品名"], "de": ["Produkt", "Werkstoff"]},
    "coa_passed": {"ko": ["종합 판정", "합격 여부"], "en": ["Overall result", "Pass/Fail"], "ja": ["総合判定", "合否"], "de": ["Gesamtergebnis", "Bewertung"]},
    "decl_no": {"ko": ["신고번호", "보고서 번호"], "en": ["Report No.", "Declaration ref."], "ja": ["報告番号", "申告番号"], "de": ["Berichts-Nr.", "Meldungs-Nr."]},
    "cbam_embedded_co2": {"ko": ["내재배출량(tCO2e)", "내재 배출량 합계(tCO2e)"], "en": ["Embedded emissions (tCO2e)", "Total embedded emissions (t CO2e)"],
                          "ja": ["内包排出量(tCO2e)", "内包排出量合計(tCO2e)"], "de": ["Graue Emissionen (tCO2e)", "Eingebettete Emissionen gesamt (t CO2e)"]},
    "tonnes": {"ko": ["수량(t)", "중량(t)"], "en": ["Quantity (t)", "Mass (t)"], "ja": ["数量(t)", "重量(t)"], "de": ["Menge (t)", "Masse (t)"]},
    "permit_no": {"ko": ["허가번호", "작업허가 번호"], "en": ["Permit No.", "PTW ref."], "ja": ["許可番号", "作業許可番号"],
                  "de": ["Erlaubnis-Nr.", "Freigabe-Nr."]},
    "work_type": {"ko": ["작업 종류", "작업명"], "en": ["Work type", "Activity"], "ja": ["作業種別", "作業名"], "de": ["Tätigkeit", "Arbeitsart"]},
    "permit_signed": {"ko": ["허가자 서명", "승인 서명"], "en": ["Authorising signature", "Signed off"], "ja": ["許可者署名", "承認署名"],
                      "de": ["Unterschrift Genehmiger", "Freigabe unterschrieben"]},
    "work_date": {"ko": ["작업일", "작업 일자"], "en": ["Work date", "Date of work"], "ja": ["作業日", "作業日付"], "de": ["Arbeitsdatum", "Ausführungsdatum"]},
    "supervisor": {"ko": ["작업 책임자", "관리감독자"], "en": ["Supervisor", "Person in charge"], "ja": ["作業責任者", "監督者"], "de": ["Aufsicht", "Verantwortliche/r"]},
    "sheet_no": {"ko": ["기록번호", "기록표 번호"], "en": ["Timesheet No.", "Sheet ref."], "ja": ["記録番号", "記録表番号"], "de": ["Nachweis-Nr.", "Blatt-Nr."]},
    "worker": {"ko": ["근로자", "성명"], "en": ["Worker", "Name"], "ja": ["作業員", "氏名"], "de": ["Mitarbeiter/in", "Name"]},
    "week": {"ko": ["대상 주간", "기간"], "en": ["Week", "Week commencing"], "ja": ["対象週", "期間"], "de": ["Kalenderwoche", "Zeitraum"]},
    "work_hours_week": {"ko": ["주간 근로시간", "주 근로시간 합계"], "en": ["Hours this week", "Total weekly hours"], "ja": ["週労働時間", "週間労働時間合計"],
                        "de": ["Wochenstunden", "Arbeitsstunden gesamt"]},
    "issuer": {"ko": ["발행", "작성 회사"], "en": ["Issued by", "Prepared by"], "ja": ["発行", "作成会社"], "de": ["Aussteller", "Erstellt von"]},
}

# 문서 끝의 잡음 (참고 문구 · 쪽 번호): 정답과 무관한 번호가 섞여 연결 추출의 방해물이 됩니다.
FOOTERS = {
    "ko": ["본 문서는 전자문서로 발행되었습니다.", "문의: 관리팀 (내선 2041)", "1 / 1"],
    "en": ["This document was issued electronically.", "Queries: accounts team (ext. 2041)", "Page 1 of 1"],
    "ja": ["本書は電子的に発行されたものです。", "お問い合わせ: 管理部 (内線 2041)", "1 / 1"],
    "de": ["Dieses Dokument wurde elektronisch erstellt.", "Rückfragen: Buchhaltung (Durchwahl 2041)", "Seite 1 von 1"],
}
NOTE = {  # 방해 번호가 든 참고 문구
    "ko": "참고: 이전 문서 {ref} 는 폐기되었습니다.",
    "en": "Note: earlier document {ref} has been withdrawn.",
    "ja": "備考: 旧文書 {ref} は廃止されました。",
    "de": "Hinweis: Das frühere Dokument {ref} wurde zurückgezogen.",
}
UNIT_NOTE = {"ko": "(단위: 천원)", "en": "(in thousands)", "ja": "(単位: 千円)", "de": "(in Tsd. EUR)"}

_EN_M = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
_DE_M = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"]


def fmt_date(iso: str, lang: str, variant: int) -> str:
    y, m, d = (int(x) for x in iso.split("-"))
    if lang == "ko":
        return iso if variant == 0 else f"{y}. {m}. {d}."
    if lang == "en":
        return f"{_EN_M[m - 1]} {d}, {y}" if variant == 0 else f"{d:02d}/{m:02d}/{y}"
    if lang == "ja":
        return f"{y}年{m}月{d}日" if variant == 0 else f"{y}/{m:02d}/{d:02d}"
    return f"{d:02d}.{m:02d}.{y}" if variant == 0 else f"{d}. {_DE_M[m - 1]} {y}"


def fmt_month(ym: str, lang: str) -> str:
    y, m = (int(x) for x in ym.split("-"))
    return {"ko": f"{y}년 {m}월", "en": f"{_EN_M[m - 1]} {y}", "ja": f"{y}年{m}月", "de": f"{_DE_M[m - 1]} {y}"}[lang]


def fmt_number(n, lang: str, decimals: int = 0) -> str:
    s = f"{n:,.{decimals}f}"
    if lang == "de":
        s = s.replace(",", "_").replace(".", ",").replace("_", ".")
    return s


def fmt_money(amount: float, currency: str, lang: str, variant: int) -> str:
    if currency == "KRW":
        return f"{fmt_number(amount, lang)}원" if variant == 0 else f"₩{fmt_number(amount, lang)}"
    if currency == "JPY":
        return f"{fmt_number(amount, lang)}円" if variant == 0 else f"¥{fmt_number(amount, lang)}"
    if currency == "USD":
        return f"${fmt_number(amount, lang, 2)}" if variant == 0 else f"USD {fmt_number(amount, lang, 2)}"
    return f"{fmt_number(amount, lang, 2)} €" if variant == 0 else f"EUR {fmt_number(amount, lang, 2)}"


def fmt_pct(p: float, lang: str) -> str:
    return f"{fmt_number(p, lang, 1)} %" if lang == "de" else f"{p:.1f}%"


# ── 질의 언어 도우미 (logis-center SyntheticData/relational/queries.py 의 MONTH 와 같은 꼴) ──
MONTH = {
    "ko": lambda m: f"{m}월", "ja": lambda m: f"{m}月", "zh-hans": lambda m: f"{m}月",
    "en": lambda m: "in " + _EN_M[m - 1],
    "de": lambda m: "im " + _DE_M[m - 1],
    "fr": lambda m: "en " + ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre",
                            "novembre", "décembre"][m - 1],
    "es": lambda m: "en " + ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre",
                            "noviembre", "diciembre"][m - 1],
    "it": lambda m: ("ad " if m in (4, 8, 10) else "a ") + ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio",
                                                           "agosto", "settembre", "ottobre", "novembre", "dicembre"][m - 1],
    "pt": lambda m: "em " + ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
                            "novembro", "dezembro"][m - 1],
    "nl": lambda m: "in " + ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober",
                            "november", "december"][m - 1],
    "cs": lambda m: ["v lednu", "v únoru", "v březnu", "v dubnu", "v květnu", "v červnu", "v červenci", "v srpnu", "v září",
                     "v říjnu", "v listopadu", "v prosinci"][m - 1],
    "ar": lambda m: "في " + ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر",
                            "نوفمبر", "ديسمبر"][m - 1],
}

# ── 라벨 이동 탐침(label shift) ──
# 추출기 라벨 사전(lv-domain fields.rs, r1)을 고정한 뒤에 쓴 새 동의어입니다. 필수 필드 · 연결 필드만 바꿔
# 사전이 생성기 라벨을 외운 것인지, 처음 보는 라벨에서 얼마나 떨어지는지 잽니다 (generate_relational.py --label-shift).
LABELS_SHIFT = {
    "contract_sum": {"ko": "총 공사비", "en": "Agreed price", "ja": "契約総額", "de": "Pauschalpreis"},
    "progress_pct": {"ko": "진척률", "en": "Percent complete", "ja": "出来高率", "de": "Fertigstellungsgrad"},
    "claimed_amount": {"ko": "이번 회차 청구액", "en": "Amount due this period", "ja": "当期請求額", "de": "Fälliger Betrag"},
    "contract_no": {"ko": "공사계약 관리번호", "en": "Agreement ID", "ja": "契約管理番号", "de": "Vertragskennung"},
    "grant_id": {"ko": "과제 고유번호", "en": "Award number", "ja": "課題ID", "de": "Zuwendungs-Nr."},
    "invoice_total": {"ko": "계산서 증빙 총액", "en": "Total of invoices", "ja": "請求書金額計", "de": "Belegsumme"},
    "card_ledger_total": {"ko": "카드 집행액", "en": "Card spend", "ja": "カード決済額", "de": "Kartenzahlungen"},
    "debtor_id": {"ko": "사건 번호(회합)", "en": "Proceedings no.", "ja": "事件番号(再)", "de": "Insolvenz-Az."},
    "principal_krw": {"ko": "신고 원금액", "en": "Amount of debt", "ja": "届出元本額", "de": "Forderungshöhe"},
    "creditor_count": {"ko": "채권자 수(명)", "en": "Creditors listed", "ja": "債権者の数", "de": "Zahl der Gläubiger"},
    "po_no": {"ko": "구매주문 번호", "en": "Order reference", "ja": "発注書番号", "de": "Auftragsnummer"},
    "gr_qty": {"ko": "실입고 수량", "en": "Qty delivered", "ja": "受入数量", "de": "Liefermenge"},
    "invoice_qty": {"ko": "계산서 수량", "en": "Qty billed", "ja": "請求対象数量", "de": "Fakturierte Menge"},
    "med_claim_no": {"ko": "보험 청구 번호", "en": "Claim ID", "ja": "保険請求番号", "de": "Leistungsfall-Nr."},
    "policy_limit": {"ko": "보장 한도액", "en": "Maximum benefit", "ja": "保険金額限度", "de": "Versicherungssumme"},
    "assessed_amount": {"ko": "지급 확정액", "en": "Settled amount", "ja": "認定金額", "de": "Auszahlungsbetrag"},
    "batch_no": {"ko": "생산 배치", "en": "Heat number", "ja": "製造ロット", "de": "Losnummer"},
    "cbam_embedded_co2": {"ko": "내재 탄소배출량(tCO2e)", "en": "Embedded CO2 (tCO2e)", "ja": "組込排出量(tCO2e)",
                          "de": "Enthaltene Emissionen (tCO2e)"},
    "coa_passed": {"ko": "적합 판정", "en": "Conformity", "ja": "適合判定", "de": "Konformität"},
    "site_id": {"ko": "현장 식별번호", "en": "Location ID", "ja": "現場識別番号", "de": "Standort-ID"},
    "permit_signed": {"ko": "허가 승인 서명", "en": "Approval signature", "ja": "許可承認署名", "de": "Genehmigt (Unterschrift)"},
    "work_hours_week": {"ko": "주 총 근로시간", "en": "Weekly hours worked", "ja": "週合計労働時間", "de": "Wochenarbeitszeit"},
}
