//! Pure Zero-I/O helper shims (`hash`, `json_order`, `logic`) backing `trade_scope`, `lot_materializer`,
//! `logistics_domain`, `trade_code`, and `trade_supersede` inside Tier 1 `lv-domain` (Rule 2 clean).

pub mod hash {
    pub fn normalize_numeric_homoglyphs(text: &str) -> String {
        text.chars()
            .map(|c| match c {
                'O' | 'o' | 'Ο' | '○' | '〇' | '０' | 'Ｏ' => '0',
                'I' | 'l' | '１' | 'Ｉ' | 'ｌ' | 'Ι' | '|' | 'ᛁ' => '1',
                'Z' | 'z' | '２' | 'Ƨ' | 'ᒿ' => '2',
                'Ɛ' | 'ɜ' | 'З' | 'з' | '３' => '3',
                'Ꮞ' | '４' => '4',
                'S' | 's' | '５' | 'ƽ' => '5',
                'b' | 'Ꮾ' | '６' => '6',
                'T' | '７' => '7',
                'Β' | 'ß' | '８' => '8',
                'g' | '９' | 'ǵ' | 'ɡ' => '9',
                _ => c,
            })
            .collect()
    }

    pub fn normalize_identifier(raw: &str) -> String {
        let folded: String = raw
            .chars()
            .map(|c| {
                let u = c as u32;
                if (0xFF10..=0xFF19).contains(&u)
                    || (0xFF21..=0xFF3A).contains(&u)
                    || (0xFF41..=0xFF5A).contains(&u)
                {
                    char::from_u32(u - 0xFEE0).unwrap_or(c)
                } else {
                    c
                }
            })
            .collect();
        let stripped: String = folded
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_uppercase();
        if stripped.is_empty() {
            return stripped;
        }
        if stripped.chars().any(|c| c.is_alphabetic()) {
            stripped
        } else {
            normalize_numeric_homoglyphs(&stripped)
        }
    }
}

pub mod json_order {
    use serde_json::{Map, Value};

    pub fn sorted_iter(map: &Map<String, Value>) -> std::vec::IntoIter<(&String, &Value)> {
        let mut v: Vec<(&String, &Value)> = map.iter().collect();
        v.sort_unstable_by(|a, b| a.0.cmp(b.0));
        v.into_iter()
    }
}

pub mod logic {
    /// SD-NN-03: 58개 기본 무역 서식 + MT707 조건변경(AMD) = 59종 전량.
    pub const ALL_59_TRADE_DOC_CODES: [&str; 59] = [
        "BL", "MBL", "HBL", "SWB", "AWB", "MAWB", "HAWB", "FCR", "DO", "AN", "SA", "POD",
        "CI", "CINV", "CSI", "PI", "TI", "FI", "SOA", "DN", "CN", "BE",
        "PO", "SC", "CP", "PL", "WR", "CM", "BK", "SR",
        "LC", "LLC", "AMD", "LG", "TR", "BEN_CERT",
        "CO", "ED", "ID", "EL", "CCC", "CNM", "CDR", "POA", "BIZ_LIC",
        "BC", "IC", "WC", "CA", "COA", "PC", "FC", "HC", "PHYTO", "MSDS",
        "IP", "ICF", "INS", "DGD",
    ];

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TrackingModeScope {
        CommerceOrder,
        ShippingCargo,
    }

    /// SD-NN-02: 소문자 tracking 은 커머스 주문, 대문자 TRACKING 은 해운 화물 모드로 격리.
    pub fn classify_tracking_surface(raw_token: &str) -> Option<TrackingModeScope> {
        match raw_token.trim() {
            "TRACKING" | "TRACKING NO" | "CARGO TRACKING" => Some(TrackingModeScope::ShippingCargo),
            "tracking" | "tracking_number" => Some(TrackingModeScope::CommerceOrder),
            _ => None,
        }
    }

    /// SD-NN-02: 무표제 표 문서 구조 오버라이드 — 컨테이너+Incoterms 는 BL, HS+Incoterms 단독은 PL.
    pub fn infer_untitled_trade_code(
        has_container_no: bool,
        has_hs_code: bool,
        has_incoterms: bool,
    ) -> Option<&'static str> {
        if has_container_no && has_incoterms {
            Some("BL")
        } else if has_hs_code && has_incoterms {
            Some("PL")
        } else {
            None
        }
    }

    pub fn parse_status(status: &str) -> i32 {
        match status {
            "progress" => 1,
            "stop" => 2,
            "cancel" => 3,
            "refund" => 4,
            "return" => 5,
            "error" => 6,
            "expire" => 7,
            "exchange" => 8,
            "complete" => 9,
            "draft" => 10,
            "show" => 11,
            "hide" => 12,
            _ => 0,
        }
    }

    pub fn doc_type_to_code(doc_type: &str) -> String {
        let up = doc_type.trim().to_ascii_uppercase();
        match up.as_str() {
            "COMMERCIAL INVOICE" => "CI".to_string(),
            "PROFORMA INVOICE" => "PI".to_string(),
            "PACKING LIST" => "PL".to_string(),
            "BILL OF LADING" => "BL".to_string(),
            "MASTER BILL OF LADING" => "MBL".to_string(),
            "HOUSE BILL OF LADING" => "HBL".to_string(),
            "SEA WAYBILL" => "SWB".to_string(),
            "AIR WAYBILL" => "AWB".to_string(),
            "MASTER AIR WAYBILL" => "MAWB".to_string(),
            "HOUSE AIR WAYBILL" => "HAWB".to_string(),
            "SHIPPING ADVICE" => "SA".to_string(),
            "DELIVERY ORDER" => "DO".to_string(),
            "ARRIVAL NOTICE" => "AN".to_string(),
            "BOOKING CONFIRMATION" => "BC".to_string(),
            "BOOKING NOTE" => "BK".to_string(),
            "SHIPPING REQUEST" => "SR".to_string(),
            "FREIGHT INVOICE" => "FI".to_string(),
            "FORWARDER CERTIFICATE OF RECEIPT" => "FCR".to_string(),
            "PROOF OF DELIVERY" => "POD".to_string(),
            "CARGO MANIFEST" => "CM".to_string(),
            "WAREHOUSE RECEIPT" => "WR".to_string(),
            "EXPORT DECLARATION" => "ED".to_string(),
            "IMPORT DECLARATION" => "ID".to_string(),
            "CUSTOMS INVOICE" => "CINV".to_string(),
            "CERTIFICATE OF ORIGIN" => "CO".to_string(),
            "CUSTOMS CLEARANCE CERTIFICATE" => "CCC".to_string(),
            "CERTIFICATE OF NON-MANIPULATION" => "CNM".to_string(),
            "CONSIGNMENT SUMMARY INVOICE" => "CSI".to_string(),
            "INSPECTION CERTIFICATE" => "IC".to_string(),
            "WEIGHT CERTIFICATE" => "WC".to_string(),
            "CERTIFICATE OF ANALYSIS" | "ANALYSIS CERTIFICATE" => "CA".to_string(),
            "CERTIFICATE OF QUALITY" | "COA" => "COA".to_string(),
            "PHYTOSANITARY CERTIFICATE" => "PHYTO".to_string(),
            "PHYTOSANITARY" | "PC" => "PC".to_string(),
            "HEALTH CERTIFICATE" => "HC".to_string(),
            "BENEFICIARY CERTIFICATE" => "BEN_CERT".to_string(),
            "FUMIGATION CERTIFICATE" => "FC".to_string(),
            "CARGO DAMAGE SURVEY REPORT" => "CDR".to_string(),
            "DANGEROUS GOODS DECLARATION" => "DGD".to_string(),
            "MATERIAL SAFETY DATA SHEET" => "MSDS".to_string(),
            "POWER OF ATTORNEY" => "POA".to_string(),
            "BUSINESS LICENSE" => "BIZ_LIC".to_string(),
            "INSURANCE POLICY" => "INS".to_string(),
            "INSURANCE CERTIFICATE" | "IP" => "IP".to_string(),
            "INSURANCE CLAIM FORM" => "ICF".to_string(),
            "PURCHASE ORDER" => "PO".to_string(),
            "SALES CONTRACT" => "SC".to_string(),
            "LETTER OF CREDIT" => "LC".to_string(),
            "LOCAL LETTER OF CREDIT" => "LLC".to_string(),
            "LC AMENDMENT" | "LETTER OF CREDIT AMENDMENT" | "SWIFT MT707" | "MT707" | "AMD" => "AMD".to_string(),
            "CONFIRMATION OF PURCHASE" | "PURCHASE CONFIRMATION" => "CP".to_string(),
            "BILL OF EXCHANGE" => "BE".to_string(),
            "TRUST RECEIPT" => "TR".to_string(),
            "LETTER OF GUARANTEE" => "LG".to_string(),
            "EXPORT LICENSE" => "EL".to_string(),
            "STATEMENT OF ACCOUNT" => "SOA".to_string(),
            "DEBIT NOTE" => "DN".to_string(),
            "CREDIT NOTE" => "CN".to_string(),
            "TAX INVOICE" => "TI".to_string(),
            _ => up,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::collections::BTreeSet;

        #[test]
        fn all_59_trade_codes_are_unique_and_round_trip() {
            let unique: BTreeSet<_> = ALL_59_TRADE_DOC_CODES.iter().copied().collect();
            assert_eq!(ALL_59_TRADE_DOC_CODES.len(), 59);
            assert_eq!(unique.len(), 59);
            for code in ALL_59_TRADE_DOC_CODES {
                assert_eq!(doc_type_to_code(code), code, "{code}");
            }
            assert_eq!(doc_type_to_code("SWIFT MT707"), "AMD");
            assert_eq!(doc_type_to_code("CERTIFICATE OF QUALITY"), "COA");
            assert_eq!(doc_type_to_code("INSURANCE CERTIFICATE"), "IP");
        }

        #[test]
        fn tracking_surface_and_untitled_structure_are_mode_isolated() {
            assert_eq!(classify_tracking_surface("tracking"), Some(TrackingModeScope::CommerceOrder));
            assert_eq!(classify_tracking_surface("TRACKING"), Some(TrackingModeScope::ShippingCargo));
            assert_eq!(classify_tracking_surface("Tracking"), None);
            assert_eq!(infer_untitled_trade_code(true, false, true), Some("BL"));
            assert_eq!(infer_untitled_trade_code(false, true, true), Some("PL"));
            assert_eq!(infer_untitled_trade_code(false, true, false), None);
        }
    }
}
