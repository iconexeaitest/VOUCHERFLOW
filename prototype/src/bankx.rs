//! Bank statement depth: payment mode, UTR and UPI ID as fields; auditor flags; contra pairing across
//! banks; the similarity suggester and rule ageing for the learner (R14). All run on this PC.

use crate::classify::clean;
use crate::parse::Paise;
use crate::report::{Cell, Sheet};
use crate::{es, i, qj, s};
use chrono::Datelike;
use regex::Regex;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::OnceLock;

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

/// UPI ID (VPA) in a narration, lower case.
pub fn vpa(narr: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    // an e-mail address (handle@domain.tld) is not a UPI ID
    re(&R, r"(?i)\b[a-z0-9][a-z0-9.\-_]{1,60}@[a-z]{2,20}\b").find_iter(narr).find(|m| !narr[m.end()..].starts_with('.')).map(|m| m.as_str().to_lowercase()).unwrap_or_default()
}

/// (mode, UTR) from a narration and the statement's reference column.
pub fn mode_utr(narr: &str, reference: &str) -> (String, String) {
    static UTR: OnceLock<Regex> = OnceLock::new();
    static RRN: OnceLock<Regex> = OnceLock::new();
    let c = clean(narr);
    let w = |k: &str| c.split(' ').any(|x| x == k) || c.starts_with(k);
    let mode = if w("UPI") {
        "UPI"
    } else if w("RTGS") {
        "RTGS"
    } else if w("NEFT") {
        "NEFT"
    } else if w("IMPS") || w("MMT") {
        "IMPS"
    } else if w("NACH") || w("ACH") || w("ECS") {
        "NACH"
    } else if c.contains("CASH") || w("ATM") || c.contains("SELF") {
        "CASH"
    } else if w("CHQ") || w("CLG") || c.contains("CHEQUE") || w("INWARD") || w("OUTWARD") {
        "CHEQUE"
    } else if w("POS") || w("ECOM") {
        "CARD"
    } else if c.contains("INT") && c.contains("CR") || c.contains("CHARGES") || c.contains("CHGS") {
        "BANK"
    } else {
        ""
    };
    // NEFT/RTGS UTR: 4-letter bank code + R/N + digits (16 or 22 characters); UPI/IMPS: 12-digit RRN
    let up = narr.to_uppercase();
    let utr = re(&UTR, r"\b[A-Z]{4}[RNH0-9][0-9A-Z]{10,17}\b").find_iter(&up).map(|m| m.as_str().to_string()).find(|u| u.chars().filter(|x| x.is_ascii_digit()).count() >= 8);
    let utr = utr.or_else(|| if mode == "UPI" || mode == "IMPS" { re(&RRN, r"\b\d{12}\b").find(&up).map(|m| m.as_str().to_string()) } else { None });
    let utr = utr.unwrap_or_else(|| if mode == "NEFT" || mode == "RTGS" || mode == "IMPS" || mode == "UPI" { reference.trim().to_string() } else { String::new() });
    (mode.into(), utr)
}

fn weekday(iso: &str) -> Option<chrono::Weekday> {
    chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok().map(|d| d.weekday())
}

/// Auditor flags for one statement row. Each flag asks a person to look; none decides.
/// Sections and thresholds come from `crate::itref` (Income-tax Act, 2025, with the 1961 section in brackets).
pub fn flags(date: &str, narr: &str, debit: Paise, credit: Paise, mode: &str) -> Vec<String> {
    let c = clean(narr);
    let has = |ks: &[&str]| ks.iter().any(|k| c.split(' ').any(|w| w == *k) || (k.len() > 5 && c.contains(k)));
    let mut f = vec![];
    let amt = debit.max(credit);
    if mode == "CASH" && debit > 1_000_000 {
        f.push(format!("Cash withdrawal above 10,000: check that no single expense above 10,000 was paid in cash. {}", crate::itref::cite("cash_exp")));
    }
    if mode == "CASH" && credit >= 20_000_000 {
        f.push(format!("Cash receipt of 2,00,000 or more. {}", crate::itref::cite("cash_rcpt")));
    }
    if mode == "CASH" && credit >= 2_000_000 && has(&["LOAN", "DEPOSIT", "ADVANCE"]) {
        f.push(format!("Cash loan or deposit of 20,000 or more. {}", crate::itref::cite("cash_loan")));
    }
    if amt >= 5_000_000 && amt % 1_000_000 == 0 {
        f.push("Round sum of 50,000 or more: ask for the purpose and the document".into());
    }
    if matches!(weekday(date), Some(chrono::Weekday::Sun)) && (mode == "CASH" || mode == "CHEQUE") {
        f.push("Cash or cheque entry dated on a Sunday: check the date".into());
    }
    if debit > 0 {
        // first match wins: the narrower 2% wordings come before the 10% ones
        let tds = [
            (&["MACHINERY", "PLANT", "EQUIPMENT", "CRANE", "GENSET"][..], 5_000_000, "tds_rent2", true),
            (&["RENT", "LEASE"][..], 5_000_000, "tds_rent10", false),
            (&["TECHNICAL", "SOFTWARE", "AMC", "MAINTENANCE", "CALLCENTRE"][..], 5_000_000, "tds_prof2", false),
            (&["PROFESSIONAL", "CONSULTANCY", "CONSULTING", "LEGAL", "AUDIT", "RETAINER", "DIRECTOR", "ROYALTY"][..], 5_000_000, "tds_prof10", false),
            (&["CONTRACT", "CONTRACTOR", "LABOUR", "TRANSPORT", "FREIGHT", "JOBWORK", "JOB"][..], 3_000_000, "tds_contract", false),
            (&["COMMISSION", "BROKERAGE"][..], 2_000_000, "tds_comm", false),
        ];
        for (ks, lim, key, needs_rent) in tds {
            if debit >= lim && has(ks) && (!needs_rent || has(&["RENT", "HIRE", "LEASE"])) {
                f.push(format!("Payment may attract TDS. {}: check the deduction and the quarterly TDS return", crate::itref::cite(key)));
                break;
            }
        }
        if has(&["TDS", "OLTAS", "ITNS", "CBDT", "CHALLAN"]) {
            f.push("Tax paid: tie to the TDS or tax challan register".into());
        }
    }
    f
}

/// Fills mode, UTR, UPI ID and auditor flags for every row of the workspace. Returns rows flagged.
pub fn refresh(c: &Connection) -> Result<i64, String> {
    let rows = qj(c, "SELECT id, txn_date, narr, reference, debit, credit FROM bank", &[])?;
    let mut n = 0;
    for r in rows {
        let (mode, utr) = mode_utr(&s(&r, "narr"), &s(&r, "reference"));
        let fl = flags(&s(&r, "txn_date"), &s(&r, "narr"), i(&r, "debit"), i(&r, "credit"), &mode).join("; ");
        if !fl.is_empty() {
            n += 1;
        }
        c.execute("UPDATE bank SET mode=?1, utr=?2, vpa=?3, aflag=?4 WHERE id=?5", params![mode, utr, vpa(&s(&r, "narr")), fl, i(&r, "id")]).map_err(es)?;
    }
    Ok(n)
}

const OPEN: &str = "status NOT IN ('posted','exported','confirmed_posted','unknown','paired')";

/// Pairs a withdrawal in one bank with a deposit of the same amount in another, within 3 days.
/// The withdrawal row becomes one Contra voucher; the deposit row is marked 'paired' and is not posted.
pub fn pair_contra(c: &Connection, actor: &str) -> Result<Vec<Value>, String> {
    let outs = qj(c, &format!("SELECT id, account, txn_date, debit, narr FROM bank WHERE debit>0 AND pair_id IS NULL AND {OPEN} ORDER BY txn_date"), &[])?;
    let ins = qj(c, &format!("SELECT id, account, txn_date, credit, narr FROM bank WHERE credit>0 AND pair_id IS NULL AND {OPEN} ORDER BY txn_date"), &[])?;
    let mut used: HashSet<i64> = HashSet::new();
    let mut out = vec![];
    for o in &outs {
        let od = s(o, "txn_date");
        let best = ins
            .iter()
            .filter(|x| !used.contains(&i(x, "id")) && s(x, "account") != s(o, "account") && i(x, "credit") == i(o, "debit"))
            .filter_map(|x| {
                let gap = crate::gst::days_between(&od, &s(x, "txn_date"));
                (0..=3).contains(&gap).then_some((gap, x))
            })
            .min_by_key(|(g, _)| *g);
        if let Some((_, x)) = best {
            let (oid, xid) = (i(o, "id"), i(x, "id"));
            used.insert(xid);
            c.execute("UPDATE bank SET ledger=?1, vtype='Contra', basis='Pair', rule_id=NULL, pair_id=?2 WHERE id=?3", params![s(x, "account"), xid, oid]).map_err(es)?;
            c.execute("UPDATE bank SET ledger=?1, vtype='Contra', basis='Pair', rule_id=NULL, pair_id=?2, status='paired' WHERE id=?3", params![s(o, "account"), oid, xid]).map_err(es)?;
            crate::db::audit(c, actor, "bank.pair", &format!("row {oid} ({}) paired with row {xid} ({}) amount {}", s(o, "account"), s(x, "account"), i(o, "debit"))).map_err(es)?;
            out.push(json!({"from": oid, "to": xid, "amount": i(o, "debit"), "from_account": s(o, "account"), "to_account": s(x, "account"), "date": od}));
        }
    }
    Ok(out)
}

pub fn tokens(narr: &str) -> HashSet<String> {
    clean(narr).split(' ').filter(|w| w.len() >= 3 && w.chars().filter(|c| c.is_ascii_digit()).count() * 2 < w.len()).map(|w| w.to_string()).collect()
}

pub fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    a.intersection(b).count() as f64 / a.union(b).count() as f64
}

/// Similarity suggester (learner F1): a Suspense row takes the ledger of the most similar row a person
/// or a rule already classified in the same direction, when the token overlap is 60% or more.
/// The row is marked 'Similar n%' and must be confirmed before posting.
pub fn suggest_similar(c: &Connection) -> Result<i64, String> {
    let known: Vec<(HashSet<String>, bool, String, String)> = qj(c, "SELECT narr, debit, ledger, vtype FROM bank WHERE ledger<>'Suspense' AND (basis='User' OR basis LIKE 'Rule%' OR basis LIKE 'Memory%')", &[])?
        .iter()
        .map(|r| (tokens(&s(r, "narr")), i(r, "debit") > 0, s(r, "ledger"), s(r, "vtype")))
        .collect();
    let mut n = 0;
    for r in qj(c, &format!("SELECT id, narr, debit FROM bank WHERE ledger='Suspense' AND {OPEN}"), &[])? {
        let tk = tokens(&s(&r, "narr"));
        let dr = i(&r, "debit") > 0;
        let best = known.iter().filter(|k| k.1 == dr).map(|k| (jaccard(&tk, &k.0), k)).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        if let Some((score, k)) = best {
            if score >= 0.6 {
                c.execute("UPDATE bank SET ledger=?1, vtype=?2, basis=?3 WHERE id=?4", params![k.2, k.3, format!("Similar {}%", (score * 100.0).round() as i64), i(&r, "id")]).map_err(es)?;
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Rule ageing (learner F3): suspends a rule whose decisions a person overrode too often
/// (5 or more decisions, under 60% kept), or that matched nothing for 180 days since it was made.
pub fn age_rules(c: &Connection, actor: &str) -> Result<Vec<Value>, String> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut out = vec![];
    for r in qj(c, "SELECT r.id, r.pattern, r.ledger, COALESCE(r.created,'') created,
        (SELECT COUNT(*) FROM bank b WHERE b.rule_id=r.id) hits,
        (SELECT COUNT(*) FROM correction k WHERE k.from_basis='Rule '||r.id AND k.to_ledger<>k.from_ledger) over
        FROM rule r WHERE r.active=1", &[])?
    {
        let (hits, over) = (i(&r, "hits"), i(&r, "over"));
        let decisions = hits + over;
        let kept = if decisions > 0 { hits as f64 / decisions as f64 } else { 1.0 };
        let created = s(&r, "created");
        let why = if decisions >= 5 && kept < 0.6 {
            format!("kept on {:.0}% of {decisions} decisions", kept * 100.0)
        } else if hits == 0 && created.len() >= 10 && crate::gst::days_between(&created[..10], &today) > 180 {
            "no match for 180 days".into()
        } else {
            continue;
        };
        c.execute("UPDATE rule SET active=0, note=?1 WHERE id=?2", params![format!("Suspended {}: {why}", crate::dmy(&today)), i(&r, "id")]).map_err(es)?;
        crate::db::audit(c, actor, "rule.suspend", &format!("rule {} '{}' -> {}: {why}", i(&r, "id"), s(&r, "pattern"), s(&r, "ledger"))).map_err(es)?;
        out.push(json!({"id": i(&r, "id"), "pattern": s(&r, "pattern"), "ledger": s(&r, "ledger"), "why": why}));
    }
    Ok(out)
}

pub fn r14(c: &Connection) -> Result<Vec<Sheet>, String> {
    let t = |x: String| Cell::T(x);
    let flagged = qj(c, "SELECT id, account, txn_date, narr, mode, utr, vpa, debit, credit, ledger, aflag FROM bank WHERE COALESCE(aflag,'')<>'' ORDER BY txn_date", &[])?;
    let pairs = qj(c, "SELECT a.id, a.txn_date, a.account fa, b.account ta, a.debit, b.txn_date d2, b.id bid FROM bank a JOIN bank b ON b.id=a.pair_id WHERE a.debit>0 AND a.basis='Pair' ORDER BY a.txn_date", &[])?;
    let modes = qj(c, "SELECT account, COALESCE(NULLIF(mode,''),'(other)') mode, COUNT(*) n, SUM(debit) dr, SUM(credit) cr, SUM(COALESCE(utr,'')<>'') utr, SUM(COALESCE(vpa,'')<>'') vpa FROM bank GROUP BY 1,2 ORDER BY 1, n DESC", &[])?;
    Ok(vec![
        crate::gst::sheet("Auditor flags", "R14 Bank auditor flags: cash limits and TDS under the Income-tax Act, 2025 (1961 section in brackets), round sums, Sunday cash or cheque", &[("Row", 7.0), ("Bank", 20.0), ("Date", 11.0), ("Narration", 44.0), ("Mode", 8.0), ("UTR", 22.0), ("UPI ID", 22.0), ("Withdrawal", 15.0), ("Deposit", 15.0), ("Ledger", 22.0), ("Flags", 80.0)], flagged.iter().map(|r| vec![Cell::N(i(r, "id")), t(s(r, "account")), t(s(r, "txn_date")), t(s(r, "narr")), t(s(r, "mode")), t(s(r, "utr")), t(s(r, "vpa")), Cell::M(i(r, "debit")), Cell::M(i(r, "credit")), t(s(r, "ledger")), t(s(r, "aflag"))]).collect(), vec![7, 8]),
        crate::gst::sheet("Contra pairs", "R14 Transfers between the client's banks, paired (posted once, from the withdrawal side)", &[("Row out", 8.0), ("Date out", 11.0), ("From bank", 22.0), ("To bank", 22.0), ("Amount", 15.0), ("Row in", 8.0), ("Date in", 11.0)], pairs.iter().map(|r| vec![Cell::N(i(r, "id")), t(s(r, "txn_date")), t(s(r, "fa")), t(s(r, "ta")), Cell::M(i(r, "debit")), Cell::N(i(r, "bid")), t(s(r, "d2"))]).collect(), vec![4]),
        crate::gst::sheet("Modes", "R14 Rows by payment mode, with UTR and UPI ID found", &[("Bank", 22.0), ("Mode", 10.0), ("Rows", 8.0), ("Withdrawals", 16.0), ("Deposits", 16.0), ("With UTR", 9.0), ("With UPI ID", 10.0)], modes.iter().map(|r| vec![t(s(r, "account")), t(s(r, "mode")), Cell::N(i(r, "n")), Cell::M(i(r, "dr")), Cell::M(i(r, "cr")), Cell::N(i(r, "utr")), Cell::N(i(r, "vpa"))]).collect(), vec![3, 4]),
        crate::gst::sheet("Section map", "R14 Income-tax references used in the flags: Act 2025 with the 1961 section, for the transition", &[("Flag label", 22.0), ("Income-tax Act, 2025", 26.0), ("Income-tax Act, 1961", 18.0), ("Rate or effect", 40.0), ("Threshold", 36.0)], crate::itref::REFS.iter().map(|r| vec![Cell::T(r.label.into()), Cell::T(r.act2025.into()), Cell::T(r.act1961.into()), Cell::T(r.rate.into()), Cell::T(r.threshold.into())]).collect(), vec![]),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_mode_utr_vpa() {
        let (m, u) = mode_utr("NEFT CR-KKBK0000958-TIRUPUR GARMENTS-HDFCN52026041512345", "");
        assert_eq!(m, "NEFT");
        assert_eq!(u, "HDFCN52026041512345");
        let (m, u) = mode_utr("UPI/612345678901/ramesh.elec@okicici/Payment", "");
        assert_eq!((m.as_str(), u.as_str()), ("UPI", "612345678901"));
        assert_eq!(vpa("UPI/612345678901/ramesh.elec@okicici/Payment"), "ramesh.elec@okicici");
        assert_eq!(vpa("mail accounts@mannar.com"), "");
    }
    #[test]
    fn auditor_flags() {
        assert!(flags("2026-04-12", "ATM CASH WDL", 1_500_000, 0, "CASH").iter().any(|f| f.contains("s.36(4) (old 40A(3))")));
        assert!(flags("2026-04-12", "NEFT RENT APR", 8_500_000, 0, "NEFT").iter().any(|f| f.contains("TDS rent 10%") && f.contains("old 194-I(b)")));
        assert!(flags("2026-04-12", "NEFT CRANE HIRE CHARGES", 6_000_000, 0, "NEFT").iter().any(|f| f.contains("TDS rent 2%")));
        assert!(flags("2026-04-12", "NEFT SOFTWARE AMC TECHNICAL", 6_000_000, 0, "NEFT").iter().any(|f| f.contains("TDS prof fee 2%")));
        assert!(flags("2026-04-12", "NEFT LEGAL RETAINER", 6_000_000, 0, "NEFT").iter().any(|f| f.contains("TDS prof fee 10%")));
        assert!(flags("2026-04-13", "NEFT TO X", 10_000_000, 0, "NEFT").iter().any(|f| f.contains("Round sum")));
        assert!(flags("2026-04-12", "NEFT TO X", 1_234_567, 0, "NEFT").is_empty());
        assert!(flags("2026-04-12", "CHQ 1234 TO X", 1_234_567, 0, "CHEQUE").iter().any(|f| f.contains("Sunday")));
    }
}
