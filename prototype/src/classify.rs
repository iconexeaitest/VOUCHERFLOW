//! Bank narration classifier. Resolution order: user override -> client rules -> memory (approved
//! precedents from corrections) -> firm-wide global rules (only if switched on for the client) ->
//! library rules (only if switched on for the client) -> Suspense. A client rule always wins over a global one.
//! Keywords of 4 characters or fewer match on word boundaries only (ATM must not hit TREATMENT).

use regex::Regex;

#[derive(Clone, Debug)]
pub struct Rule {
    pub id: i64,
    pub pattern: String,
    pub ledger: String,
    pub vtype: String,
    pub direction: String, // Any | Dr | Cr
    pub priority: i64,
}

pub struct Hit {
    pub ledger: String,
    pub vtype: String,
    pub basis: String,
    pub rule_id: Option<i64>,
}

/// Upper-case, keep letters/digits/space, collapse runs of space.
pub fn clean(s: &str) -> String {
    let u: String = s.to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    u.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Word-boundary match for short keywords; substring for longer ones. Pattern may hold
/// several keywords separated by '|' (any) — each one is tested on its own.
pub fn matches(pattern: &str, narr_clean: &str) -> bool {
    pattern.split('|').map(clean).filter(|k| !k.is_empty()).any(|k| {
        if k.replace(' ', "").len() <= 4 {
            let re = Regex::new(&format!(r"(^|\s){}($|\s)", regex::escape(&k))).unwrap();
            re.is_match(narr_clean)
        } else {
            narr_clean.contains(&k)
        }
    })
}

/// A stable key for "the same kind of transaction": the first three words that are not
/// channel noise and not mostly digits. NEFT/ICICI0001234/ACME TRADERS/REF -> "ACME TRADERS".
pub fn memory_key(narr: &str) -> String {
    const NOISE: &[&str] = &["UPI", "NEFT", "RTGS", "IMPS", "MMT", "INB", "IB", "TO", "BY", "FROM", "TRF", "TRANSFER", "CR", "DR", "REF", "ACH", "NACH", "POS", "ECOM", "INF", "INFT", "CHQ", "CLG", "MB", "P2A", "P2M", "PAYMENT", "SENT", "RECEIVED", "VIA", "THE", "AND", "OF", "FOR"];
    let c = clean(narr);
    let words: Vec<&str> = c
        .split(' ')
        .filter(|w| {
            let digits = w.chars().filter(|x| x.is_ascii_digit()).count();
            w.len() >= 2 && digits * 2 < w.len() && !NOISE.contains(w) && !(w.len() >= 8 && digits >= 3)
        })
        .collect();
    let mut keep: Vec<&str> = vec![];
    for w in words {
        if !keep.contains(&w) {
            keep.push(w);
        }
        if keep.len() == 3 {
            break;
        }
    }
    keep.join(" ")
}

pub fn direction_ok(rule_dir: &str, debit: bool) -> bool {
    match rule_dir {
        "Dr" => debit,
        "Cr" => !debit,
        _ => true,
    }
}

/// Library rules a firm can switch on per client. Kept short and conservative.
pub const LIBRARY: &[(&str, &str, &str, &str)] = &[
    ("BANK CHARGES|SMS CHARGES|CHGS|CHARGES GST|MIN BAL", "Bank Charges", "Payment", "Dr"),
    ("INT CR|INTEREST CREDIT|SB INT|INT PD", "Bank Interest", "Receipt", "Cr"),
    ("ATM|CASH WDL|CASH WITHDRAWAL|SELF", "Cash", "Contra", "Dr"),
    ("CASH DEP|CASH DEPOSIT|BY CASH", "Cash", "Contra", "Cr"),
    ("GST PAYMENT|GSTN|CBIC|GST CHALLAN", "GST Payable", "Payment", "Dr"),
    ("TDS|CBDT|OLTAS|INCOME TAX", "TDS Payable", "Payment", "Dr"),
    ("EPFO|EPF|PROVIDENT", "PF Payable", "Payment", "Dr"),
    ("ESIC", "ESI Payable", "Payment", "Dr"),
    ("SALARY|SAL FOR|PAYROLL", "Salaries Payable", "Payment", "Dr"),
    ("ELECTRICITY|TNEB|TANGEDCO|BESCOM|MSEDCL", "Electricity Charges", "Payment", "Dr"),
    ("RENT", "Rent", "Payment", "Dr"),
    ("INSURANCE|LIC", "Insurance", "Payment", "Dr"),
];

pub fn resolve(narr: &str, debit: bool, rules: &[Rule], memory: &[(String, String, String, String, i64)], global: &[Rule], library_on: bool) -> Hit {
    let c = clean(narr);
    let mut sorted: Vec<&Rule> = rules.iter().collect();
    sorted.sort_by_key(|r| (r.priority, -(r.pattern.len() as i64)));
    for r in sorted {
        if direction_ok(&r.direction, debit) && matches(&r.pattern, &c) {
            return Hit { ledger: r.ledger.clone(), vtype: r.vtype.clone(), basis: format!("Rule {}", r.id), rule_id: Some(r.id) };
        }
    }
    let k = memory_key(narr);
    if !k.is_empty() {
        let dir = if debit { "Dr" } else { "Cr" };
        if let Some(m) = memory.iter().find(|m| m.0 == k && m.3 == dir) {
            return Hit { ledger: m.1.clone(), vtype: m.2.clone(), basis: format!("Memory {}×", m.4), rule_id: None };
        }
    }
    let mut g: Vec<&Rule> = global.iter().collect();
    g.sort_by_key(|r| (r.priority, -(r.pattern.len() as i64)));
    for r in g {
        if direction_ok(&r.direction, debit) && matches(&r.pattern, &c) {
            return Hit { ledger: r.ledger.clone(), vtype: r.vtype.clone(), basis: format!("Global G{}", r.id), rule_id: None };
        }
    }
    if library_on {
        for (p, l, v, d) in LIBRARY {
            if direction_ok(d, debit) && matches(p, &c) {
                return Hit { ledger: l.to_string(), vtype: v.to_string(), basis: "Library".into(), rule_id: None };
            }
        }
    }
    Hit { ledger: "Suspense".into(), vtype: if debit { "Payment".into() } else { "Receipt".into() }, basis: "Unmatched".into(), rule_id: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_keywords_need_word_boundary() {
        for (k, n) in [("ATM", "MEDICAL TREATMENT"), ("LIC", "PUBLIC WORKS"), ("AMC", "CAMCORDER PURCHASE"), ("EMI", "PREMIUM PAID")] {
            assert!(!matches(k, &clean(n)), "{k} must not match {n}");
        }
        assert!(matches("ATM", &clean("ATM WDL/CHENNAI")));
        assert!(matches("LIC", &clean("LIC PREMIUM 123")));
        assert!(matches("ELECTRICITY", &clean("TNEB ELECTRICITYBILL")));
    }
    #[test]
    fn memory_key_strips_noise() {
        assert_eq!(memory_key("NEFT/ICIC00012345/ACME TRADERS PVT/REF 99"), "ACME TRADERS PVT");
        assert_eq!(memory_key("UPI/412345678901/Sri Murugan Stores/okaxis"), "SRI MURUGAN STORES");
        assert_eq!(memory_key("UPI/611001/K MURUGAN/murugan.rent@okaxis"), "MURUGAN RENT OKAXIS");
    }
    #[test]
    fn order() {
        let rules = vec![Rule { id: 7, pattern: "ACME".into(), ledger: "Acme Traders".into(), vtype: "Receipt".into(), direction: "Cr".into(), priority: 10 }];
        let mem = vec![("ACME TRADERS".to_string(), "Wrong".to_string(), "Receipt".to_string(), "Cr".to_string(), 3)];
        let h = resolve("NEFT ACME TRADERS", false, &rules, &mem, &[], true);
        assert_eq!(h.basis, "Rule 7");
        let h = resolve("NEFT ACME TRADERS", true, &rules, &mem, &[], true);
        assert_eq!(h.ledger, "Suspense", "direction must be respected");
        let h = resolve("ATM WDL 0021", true, &[], &[], &[], false);
        assert_eq!(h.ledger, "Suspense", "library is off");
        let h = resolve("ATM WDL 0021", true, &[], &[], &[], true);
        assert_eq!(h.vtype, "Contra");
    }
    #[test]
    fn client_rule_and_memory_beat_global() {
        let g = vec![Rule { id: 3, pattern: "ACME".into(), ledger: "Global Ledger".into(), vtype: "Receipt".into(), direction: "Any".into(), priority: 1 }];
        let rules = vec![Rule { id: 7, pattern: "ACME".into(), ledger: "Client Ledger".into(), vtype: "Receipt".into(), direction: "Cr".into(), priority: 100 }];
        assert_eq!(resolve("NEFT ACME TRADERS", false, &rules, &[], &g, true).ledger, "Client Ledger");
        let mem = vec![("ACME TRADERS".to_string(), "Memory Ledger".to_string(), "Receipt".to_string(), "Cr".to_string(), 3)];
        assert_eq!(resolve("NEFT ACME TRADERS", false, &[], &mem, &g, true).ledger, "Memory Ledger");
        let h = resolve("NEFT ACME TRADERS", false, &[], &[], &g, true);
        assert_eq!((h.ledger.as_str(), h.basis.as_str()), ("Global Ledger", "Global G3"));
        assert_eq!(resolve("NEFT ACME TRADERS", false, &[], &[], &[], false).ledger, "Suspense");
    }
}
