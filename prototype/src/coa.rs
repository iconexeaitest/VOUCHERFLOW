//! Ledger suggestions and default chart of accounts. Data in `coa_data.rs`: TallyPrime's 28 predefined groups,
//! Zoho Books account types and about 400 standard ledgers with their Tally group and Zoho account type.
//! Suggestions rank, in this order: what this client learned (rules, approved memory, rows a person set),
//! then ledgers that already exist in the books (Tally list or Zoho chart), then the standard library.
//! The group shown follows the client's books: a Tally group for Tally, a Zoho account type for Zoho.

use crate::classify::{clean, matches, memory_key};
use crate::coa_data::{LEDGERS, TALLY_GROUPS, ZOHO_TYPES};
use crate::{db, i, qj, s};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashMap;

type Lib = (&'static str, &'static str, &'static str, &'static str);

pub fn tally_group_ok(g: &str) -> bool {
    TALLY_GROUPS.iter().any(|x| x.0.eq_ignore_ascii_case(g))
}

pub fn zoho_type_ok(t: &str) -> bool {
    ZOHO_TYPES.iter().any(|x| x.0 == t)
}

pub fn zoho_type_name(t: &str) -> String {
    ZOHO_TYPES.iter().find(|x| x.0 == t).map(|x| x.1.to_string()).unwrap_or_else(|| t.to_string())
}

/// Zoho account type for a Tally group, for ledgers known only by their Tally group.
pub fn tally_to_zoho(group: &str) -> &'static str {
    match group {
        "Bank Accounts" => "bank",
        "Bank OD A/c" | "Secured Loans" | "Unsecured Loans" | "Loans (Liability)" => "long_term_liability",
        "Cash-in-Hand" => "cash",
        "Capital Account" | "Reserves & Surplus" => "equity",
        "Current Assets" | "Deposits (Asset)" | "Loans & Advances (Asset)" | "Misc. Expenses (ASSET)" | "Branch / Divisions" => "other_current_asset",
        "Current Liabilities" | "Duties & Taxes" | "Provisions" | "Suspense A/c" => "other_current_liability",
        "Direct Expenses" | "Purchase Accounts" => "cost_of_goods_sold",
        "Direct Incomes" | "Sales Accounts" => "income",
        "Indirect Incomes" => "other_income",
        "Fixed Assets" => "fixed_asset",
        "Investments" => "other_asset",
        "Stock-in-Hand" => "stock",
        "Sundry Creditors" => "accounts_payable",
        "Sundry Debtors" => "accounts_receivable",
        _ => "expense",
    }
}

/// Library entry by exact name (case ignored).
pub fn lookup(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    LEDGERS.iter().find(|x| x.0.eq_ignore_ascii_case(name.trim())).map(|x| (x.0, x.1, x.2))
}

/// Keywords too general to point at one ledger from a bank narration.
const WEAK: &[&str] = &["SALES", "PURCHASE", "BILL", "INVOICE", "GST SALES", "EXPORT", "SEZ", "PAYMENT", "TRANSFER", "CHARGES", "INCOME", "EXPENSE", "EXPENSES", "NEFT", "RTGS", "IMPS", "UPI", "NACH", "ACH", "ECS", "CHQ", "CHEQUE", "CLG", "MMT", "INB", "TRF"];
// Payment channels name how money moved, not what it was for: they never pick a ledger.

/// Best library ledger for a bank narration, by keyword (longest keyword wins). Sales and purchase
/// ledgers are skipped: a bank row never decides a GST rate. Returns (ledger, keyword).
pub fn keyword_ledger(narr: &str, debit: bool) -> Option<(String, String)> {
    let c = clean(narr);
    let mut best: Option<(usize, &str, String)> = None;
    for (name, group, _, kws) in LEDGERS {
        if matches!(*group, "Sales Accounts" | "Purchase Accounts" | "Suspense A/c") || name.contains('%') {
            continue;
        }
        let income = matches!(*group, "Direct Incomes" | "Indirect Incomes");
        let expense = matches!(*group, "Direct Expenses" | "Indirect Expenses");
        if (income && debit) || (expense && !debit) {
            continue;
        }
        for k in kws.split('|').map(str::trim).filter(|k| !k.is_empty() && !WEAK.contains(k)) {
            if matches(k, &c) && best.as_ref().map(|b| k.len() > b.0).unwrap_or(true) {
                best = Some((k.len(), name, k.to_string()));
            }
        }
    }
    best.map(|b| (b.1.to_string(), b.2))
}

/// A group for a ledger name that is not a party: library name, then keywords in the name, then words.
/// Returns (tally group, zoho type, basis).
pub fn guess(name: &str) -> Option<(String, String, String)> {
    if let Some((_, g, z)) = lookup(name) {
        return Some((g.into(), z.into(), "standard ledger".into()));
    }
    let u = clean(name);
    let has = |w: &str| u.split(' ').any(|x| x == w);
    let rule = |g: &str, z: &str, why: &str| Some((g.to_string(), z.to_string(), why.to_string()));
    if (has("CGST") || has("SGST") || has("IGST") || has("UTGST") || has("CESS")) && (has("OUTPUT") || has("PAYABLE") || has("RCM")) {
        return rule("Duties & Taxes", "output_tax", "GST output word");
    }
    if (has("CGST") || has("SGST") || has("IGST") || has("UTGST") || has("CESS")) && (has("INPUT") || has("CREDIT") || has("ITC")) {
        return rule("Duties & Taxes", "input_tax", "GST input word");
    }
    if has("TDS") || has("TCS") || has("GST") || has("PF") || has("ESI") || has("PROFESSIONAL") && has("TAX") {
        return rule("Duties & Taxes", "other_current_liability", "tax word");
    }
    if has("SALES") || has("SALE") {
        return rule("Sales Accounts", "income", "word SALES");
    }
    if has("PURCHASE") || has("PURCHASES") {
        return rule("Purchase Accounts", "cost_of_goods_sold", "word PURCHASE");
    }
    if has("BANK") && (has("CA") || has("SB") || has("CURRENT") || has("SAVINGS") || u.chars().filter(|c| c.is_ascii_digit()).count() >= 3) {
        return rule("Bank Accounts", "bank", "bank account words");
    }
    if has("OD") || has("CC") && has("BANK") {
        return rule("Bank OD A/c", "long_term_liability", "overdraft words");
    }
    if has("CASH") {
        return rule("Cash-in-Hand", "cash", "word CASH");
    }
    if has("ROUND") {
        return rule("Indirect Expenses", "expense", "word ROUND");
    }
    // a library keyword inside the name
    let mut best: Option<(usize, &Lib)> = None;
    for l in LEDGERS {
        for k in l.3.split('|').map(str::trim).filter(|k| k.len() >= 4 && !WEAK.contains(k)) {
            if matches(k, &u) && best.map(|b| k.len() > b.0).unwrap_or(true) {
                best = Some((k.len(), l));
            }
        }
    }
    best.map(|(_, l)| (l.1.to_string(), l.2.to_string(), format!("like standard ledger {}", l.0)))
}

/// Ledgers in the client's books with their group: Tally (name, parent) or Zoho (name, account type).
pub fn books_list(c: &Connection) -> (String, Vec<(String, String)>) {
    let books = db::meta_get(c, "books");
    let key = if books == "zoho" { "zoho_accounts" } else { "tally_ledgers" };
    let v: Value = serde_json::from_str(&db::meta_get(c, key)).unwrap_or(json!({}));
    let names: Vec<String> = v.get("names").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let groups: Vec<String> = v.get("parents").or_else(|| v.get("types")).and_then(|a| a.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
    let list = names.into_iter().enumerate().map(|(k, n)| (n, groups.get(k).cloned().unwrap_or_default())).collect();
    (if books == "zoho" { "zoho".into() } else { "tally".into() }, list)
}

fn words(x: &str) -> Vec<String> {
    clean(x).split(' ').filter(|w| w.len() >= 2).map(String::from).collect()
}

/// Share of the query's words found in the name (prefix match counts), 0..1.
fn overlap(q: &[String], name: &str) -> f64 {
    if q.is_empty() {
        return 0.0;
    }
    let n = words(name);
    let hit = q.iter().filter(|w| n.iter().any(|x| x.starts_with(w.as_str()) || (w.len() >= 4 && x.contains(w.as_str())))).count();
    hit as f64 / q.len() as f64
}

/// Context filter: which Tally groups fit where the ledger is used.
fn fits(ctx: &str, group: &str) -> bool {
    match ctx {
        "sales" => matches!(group, "Sales Accounts" | "Direct Incomes" | "Duties & Taxes"),
        "purchase" => matches!(group, "Purchase Accounts" | "Direct Expenses" | "Duties & Taxes" | "Fixed Assets" | "Indirect Expenses"),
        "bank_dr" => !matches!(group, "Sales Accounts" | "Direct Incomes" | "Indirect Incomes"),
        "bank_cr" => !matches!(group, "Purchase Accounts" | "Direct Expenses" | "Indirect Expenses"),
        _ => true,
    }
}

/// Ranked suggestions for a ledger box. `q` is what the person typed or the narration of the row.
/// `learned` = false leaves out what this client learned (used by the out-of-sample test in L4).
pub fn suggest(c: &Connection, q: &str, ctx: &str, limit: usize, learned: bool) -> Vec<Value> {
    let qw = words(q);
    let qc = clean(q);
    let (books, list) = books_list(c);
    let mut out: HashMap<String, (f64, String, String, String)> = HashMap::new(); // upper name -> (score, name, group, source)
    let mut put = |name: &str, score: f64, group: String, source: &str| {
        if name.is_empty() || name.eq_ignore_ascii_case("Suspense") {
            return;
        }
        let e = out.entry(name.to_uppercase()).or_insert((0.0, name.to_string(), group.clone(), source.to_string()));
        if score > e.0 {
            *e = (score, name.to_string(), if group.is_empty() { e.2.clone() } else { group }, source.to_string());
        }
    };
    let group_for = |name: &str| -> String {
        if let Some(g) = list.iter().find(|x| x.0.eq_ignore_ascii_case(name)).map(|x| x.1.clone()).filter(|g| !g.is_empty()) {
            return if books == "zoho" { zoho_type_name(&g) } else { g };
        }
        match guess(name) {
            Some((g, z, _)) => if books == "zoho" { zoho_type_name(&z) } else { g },
            None => String::new(),
        }
    };
    if learned {
        // client rules that match the text
        if let Ok(rules) = qj(c, "SELECT pattern, ledger, (SELECT COUNT(*) FROM bank b WHERE b.rule_id=r.id) hits FROM rule r WHERE active=1", &[]) {
            for r in rules {
                if matches(&s(&r, "pattern"), &qc) {
                    put(&s(&r, "ledger"), 100.0 + i(&r, "hits").min(50) as f64 / 10.0, group_for(&s(&r, "ledger")), "client rule");
                }
            }
        }
        // approved memory and corrections for the same counterparty key
        let k = memory_key(q);
        if !k.is_empty() {
            if let Ok(m) = qj(c, "SELECT ledger, support FROM proposal WHERE status IN ('accepted','promoted','global') AND key LIKE ?1", &[&format!("{k}|%")]) {
                for r in m {
                    put(&s(&r, "ledger"), 95.0 + i(&r, "support").min(40) as f64 / 10.0, group_for(&s(&r, "ledger")), "learned memory");
                }
            }
            if let Ok(m) = qj(c, "SELECT to_ledger, COUNT(*) n FROM correction WHERE key=?1 GROUP BY to_ledger", &[&k]) {
                for r in m {
                    put(&s(&r, "to_ledger"), 80.0 + i(&r, "n").min(40) as f64 / 4.0, group_for(&s(&r, "to_ledger")), "your corrections");
                }
            }
        }
        // ledgers this client already used, by name match and frequency
        if let Ok(used) = qj(c, "SELECT ledger, COUNT(*) n FROM (SELECT ledger FROM bank WHERE basis IN ('User','User split') OR basis LIKE 'Rule%' UNION ALL SELECT ledger FROM doc WHERE kind IN ('sales','purchase')) WHERE ledger<>'' AND ledger<>'Suspense' GROUP BY ledger", &[]) {
            for r in used {
                let name = s(&r, "ledger");
                let ov = overlap(&qw, &name);
                if ov > 0.0 {
                    put(&name, 50.0 + ov * 25.0 + (i(&r, "n").min(50) as f64) / 10.0, group_for(&name), "used here");
                }
            }
        }
    }
    // ledgers in the books
    for (name, g) in &list {
        let ov = overlap(&qw, name);
        let g2 = if books == "zoho" { zoho_type_name(g) } else { g.clone() };
        let tg = if books == "zoho" { String::new() } else { g.clone() };
        if ov > 0.0 && (tg.is_empty() || fits(ctx, &tg)) {
            put(name, 40.0 + ov * 30.0, g2, if books == "zoho" { "in Zoho Books" } else { "in Tally" });
        }
    }
    // standard library: name words, then narration keywords
    for (name, g, z, kws) in LEDGERS {
        if !fits(ctx, g) {
            continue;
        }
        let ov = overlap(&qw, name);
        let kw = kws.split('|').map(str::trim).filter(|k| !k.is_empty() && !WEAK.contains(k)).filter(|k| matches(k, &qc)).map(|k| k.len()).max().unwrap_or(0);
        let score = if ov > 0.0 { 20.0 + ov * 30.0 } else { 0.0 } + if kw > 0 { 25.0 + kw as f64 / 2.0 } else { 0.0 };
        if score > 0.0 {
            let grp = if books == "zoho" { zoho_type_name(z) } else { g.to_string() };
            put(name, score, grp, "standard library");
        }
    }
    let mut v: Vec<(f64, String, String, String)> = out.into_values().collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
    v.into_iter().take(limit).map(|(sc, n, g, src)| json!({"name": n, "group": g, "source": src, "score": (sc * 10.0).round() / 10.0, "books": books})).collect()
}

/// Self-learning test: for every bank row a person classified, does the suggester put that person's ledger
/// first (hit@1) or in the first three (hit@3)? Scored twice: with what the client learned (in-sample)
/// and without it (rules of the books and the library only, out of sample).
pub fn learning_test(c: &Connection) -> Value {
    let gold = qj(c, "SELECT id, narr, debit, ledger FROM bank WHERE basis='User' AND ledger<>'Suspense' ORDER BY id DESC LIMIT 400", &[]).unwrap_or_default();
    let run = |learned: bool| {
        let (mut h1, mut h3, mut miss) = (0, 0, vec![]);
        for g in &gold {
            let ctx = if i(g, "debit") > 0 { "bank_dr" } else { "bank_cr" };
            let sug = suggest(c, &s(g, "narr"), ctx, 3, learned);
            let want = s(g, "ledger").to_uppercase();
            let pos = sug.iter().position(|x| s(x, "name").to_uppercase() == want);
            if pos == Some(0) {
                h1 += 1;
            }
            if pos.is_some() {
                h3 += 1;
            } else if miss.len() < 15 {
                miss.push(json!({"id": i(g, "id"), "narr": s(g, "narr"), "person": s(g, "ledger"), "first": sug.first().map(|x| s(x, "name")).unwrap_or_default()}));
            }
        }
        json!({"rows": gold.len(), "hit1": h1, "hit3": h3, "missed": miss})
    };
    json!({"with_learning": run(true), "without_learning": run(false)})
}

pub fn groups_json(books: &str) -> Value {
    if books == "zoho" {
        json!(ZOHO_TYPES.iter().map(|x| json!({"value": x.0, "name": x.1, "nature": x.2})).collect::<Vec<_>>())
    } else {
        json!(TALLY_GROUPS.iter().map(|x| json!({"value": x.0, "name": x.0, "parent": x.1, "nature": x.2})).collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn data_is_consistent() {
        assert_eq!(TALLY_GROUPS.len(), 28);
        for l in LEDGERS {
            assert!(tally_group_ok(l.1), "{} has unknown Tally group {}", l.0, l.1);
            assert!(zoho_type_ok(l.2), "{} has unknown Zoho type {}", l.0, l.2);
        }
        assert!(LEDGERS.len() >= 300);
    }
    #[test]
    fn guesses_groups() {
        assert_eq!(guess("Output CGST 9%").unwrap().0, "Duties & Taxes");
        assert_eq!(guess("Input IGST 12% (Capital goods)").unwrap().1, "input_tax");
        assert_eq!(guess("Sales Local 18%").unwrap().0, "Sales Accounts");
        assert_eq!(guess("Purchase of Cotton").unwrap().0, "Purchase Accounts");
        assert_eq!(guess("HDFC Bank CA 4471").unwrap().0, "Bank Accounts");
        assert_eq!(guess("Round Off").unwrap().0, "Indirect Expenses");
        assert_eq!(tally_to_zoho("Sundry Debtors"), "accounts_receivable");
    }
    #[test]
    fn keyword_from_narration() {
        assert_eq!(keyword_ledger("NEFT TANGEDCO EB BILL 4421", true).map(|x| x.0), Some("Electricity Charges".to_string()));
        assert!(keyword_ledger("UPI/77881/K RAMESH/okicici", true).is_none());
        // an income keyword never answers a withdrawal
        assert!(keyword_ledger("INT CR SB 2026", true).map(|x| !x.0.contains("Interest Received")).unwrap_or(true));
    }
}
