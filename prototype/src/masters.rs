//! Masters before entries. Before vouchers go to Tally or Zoho Books, every ledger they name must exist there.
//! This module works out the group of each missing ledger and builds the masters:
//!   1. a group a person set for that name (C3, table ledger_group);
//!   2. a party from the registers: Sundry Debtors (sales) or Sundry Creditors (purchases), with GSTIN and state;
//!   3. a role in C3 or in the rate-wise ledger map (sales, purchase, output/input tax, cess, round off);
//!   4. a bank account of an imported statement: Bank Accounts;
//!   5. the standard chart library (`coa::guess`).
//!
//! A ledger with no group from any of these is not created; the vouchers that use it are blocked with a
//! message that says where to set the group. Nothing is guessed silently: each master records its basis.

use crate::coa;
use crate::tally::{self, xe};
use crate::{db, qj, s};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct Need {
    pub name: String,
    pub group: String,
    pub zoho: String,
    /// party: (vendor?, gstin, state code)
    pub party: Option<(bool, String, String)>,
    pub basis: String,
}

impl Need {
    pub fn json(&self) -> Value {
        json!({"name": self.name, "group": self.group, "zoho_type": self.zoho, "party": self.party.is_some(), "gstin": self.party.as_ref().map(|p| p.1.clone()).unwrap_or_default(), "basis": self.basis})
    }
}

pub struct Ctx {
    overrides: HashMap<String, (String, String)>,
    parties: HashMap<String, (bool, String, String)>,
    roles: HashMap<String, (String, String, String)>,
    banks: HashSet<String>,
}

fn role(group: &str, zoho: &str, why: &str) -> (String, String, String) {
    (group.to_string(), zoho.to_string(), why.to_string())
}

pub fn ctx(c: &Connection) -> Result<Ctx, String> {
    let mut overrides = HashMap::new();
    for r in qj(c, "SELECT name, tally_group, zoho_type FROM ledger_group", &[])? {
        overrides.insert(s(&r, "name").to_uppercase(), (s(&r, "tally_group"), s(&r, "zoho_type")));
    }
    let mut parties = HashMap::new();
    for p in qj(c, "SELECT party, MAX(gstin) gstin, MAX(pos) pos, MAX(kind) kind FROM doc WHERE kind IN ('sales','purchase') AND party<>'' GROUP BY UPPER(party)", &[])? {
        let g = s(&p, "gstin");
        let st = if g.len() >= 2 { g[..2].to_string() } else { s(&p, "pos") };
        parties.insert(s(&p, "party").to_uppercase(), (s(&p, "kind") == "purchase", g, st));
    }
    let mut roles = HashMap::new();
    let mut put = |name: String, r: (String, String, String)| {
        if !name.trim().is_empty() {
            roles.entry(name.to_uppercase()).or_insert(r);
        }
    };
    for (k, g, z, why) in [
        ("led_sales", "Sales Accounts", "income", "default sales ledger (C3)"),
        ("led_purchase", "Purchase Accounts", "cost_of_goods_sold", "default purchase ledger (C3)"),
        ("led_out_igst", "Duties & Taxes", "output_tax", "output tax ledger (C3)"),
        ("led_out_cgst", "Duties & Taxes", "output_tax", "output tax ledger (C3)"),
        ("led_out_sgst", "Duties & Taxes", "output_tax", "output tax ledger (C3)"),
        ("led_in_igst", "Duties & Taxes", "input_tax", "input tax ledger (C3)"),
        ("led_in_cgst", "Duties & Taxes", "input_tax", "input tax ledger (C3)"),
        ("led_in_sgst", "Duties & Taxes", "input_tax", "input tax ledger (C3)"),
        ("led_cess", "Duties & Taxes", "other_current_liability", "cess ledger (C3)"),
        ("led_roundoff", "Indirect Expenses", "expense", "round-off ledger (C3)"),
    ] {
        put(db::meta_get(c, k), role(g, z, why));
    }
    for m in qj(c, "SELECT * FROM ledger_map", &[])? {
        let sales = s(&m, "kind") == "sales";
        put(s(&m, "ledger"), if sales { role("Sales Accounts", "income", "rate-wise map (P5)") } else { role("Purchase Accounts", "cost_of_goods_sold", "rate-wise map (P5)") });
        for k in ["led_igst", "led_cgst", "led_sgst", "led_cess"] {
            put(s(&m, k), role("Duties & Taxes", if sales { "output_tax" } else { "input_tax" }, "rate-wise map (P5)"));
        }
    }
    let banks = qj(c, "SELECT DISTINCT account FROM bank", &[])?.iter().map(|r| s(r, "account").to_uppercase()).collect();
    Ok(Ctx { overrides, parties, roles, banks })
}

/// The master for one ledger name, or the reason none can be made.
pub fn need_for(x: &Ctx, name: &str) -> Result<Need, String> {
    let u = name.to_uppercase();
    let mk = |g: &str, z: &str, basis: &str, party: Option<(bool, String, String)>| Need { name: name.to_string(), group: g.to_string(), zoho: if z.is_empty() { coa::tally_to_zoho(g).to_string() } else { z.to_string() }, party, basis: basis.to_string() };
    if let Some((g, z)) = x.overrides.get(&u).filter(|o| !o.0.is_empty() || !o.1.is_empty()) {
        let p = x.parties.get(&u).cloned().filter(|_| matches!(g.as_str(), "Sundry Debtors" | "Sundry Creditors"));
        return Ok(mk(if g.is_empty() { "Suspense A/c" } else { g }, z, "group set in C3", p));
    }
    if let Some(p) = x.parties.get(&u) {
        return Ok(mk(if p.0 { "Sundry Creditors" } else { "Sundry Debtors" }, if p.0 { "accounts_payable" } else { "accounts_receivable" }, if p.0 { "supplier in the purchase register" } else { "customer in the sales register" }, Some(p.clone())));
    }
    if let Some((g, z, why)) = x.roles.get(&u) {
        return Ok(mk(g, z, why, None));
    }
    if x.banks.contains(&u) {
        return Ok(mk("Bank Accounts", "bank", "bank account of an imported statement", None));
    }
    if let Some((g, z, why)) = coa::guess(name) {
        return Ok(mk(&g, &z, &format!("chart library: {why}"), None));
    }
    Err(format!("No group known for ledger '{name}': set its group in C3 (Ledger map), then post again"))
}

/// Duty head for a GST ledger name.
fn duty_head(name: &str) -> &'static str {
    let u = name.to_uppercase();
    if u.contains("CESS") {
        "Cess"
    } else if u.contains("IGST") {
        "Integrated Tax"
    } else if u.contains("CGST") {
        "Central Tax"
    } else if u.contains("SGST") || u.contains("UTGST") {
        "State Tax"
    } else {
        ""
    }
}

/// Rate in a ledger name such as "Output CGST 9%" -> "9".
fn rate_in(name: &str) -> String {
    let re = regex::Regex::new(r"(\d+(?:\.\d+)?)\s*%").unwrap();
    re.captures(name).map(|c| c[1].to_string()).unwrap_or_default()
}

/// TallyPrime master XML for one need.
pub fn tally_xml(n: &Need) -> String {
    if let Some((_, g, st)) = &n.party {
        return tally::party_master_xml(&n.name, &n.group, g, st);
    }
    let mut extra = String::new();
    if n.group == "Duties & Taxes" {
        let h = duty_head(&n.name);
        if !h.is_empty() {
            extra = format!("<TAXTYPE>GST</TAXTYPE><GSTDUTYHEAD>{h}</GSTDUTYHEAD>");
            let r = rate_in(&n.name);
            if !r.is_empty() {
                extra += &format!("<RATEOFTAXCALCULATION>{r}</RATEOFTAXCALCULATION>");
            }
        } else if n.name.to_uppercase().contains("TDS") {
            extra = "<TAXTYPE>TDS</TAXTYPE>".into();
        } else {
            extra = "<TAXTYPE>Others</TAXTYPE>".into();
        }
    }
    let bill = if matches!(n.group.as_str(), "Sundry Debtors" | "Sundry Creditors") { "Yes" } else { "No" };
    format!("<LEDGER NAME=\"{nm}\" ACTION=\"Create\"><NAME.LIST><NAME>{nm}</NAME></NAME.LIST><PARENT>{p}</PARENT><ISBILLWISEON>{bill}</ISBILLWISEON>{extra}</LEDGER>", nm = xe(&n.name), p = xe(&n.group))
}

/// Ledgers that the vouchers name and the books lack. `have` holds upper-case names in the books.
/// Returns (masters to create, ledger -> reason it cannot be created).
pub fn plan(c: &Connection, ledgers: &[String], have: &HashSet<String>) -> Result<(Vec<Need>, HashMap<String, String>), String> {
    let x = ctx(c)?;
    let mut needs: Vec<Need> = vec![];
    let mut bad = HashMap::new();
    let mut seen = HashSet::new();
    for l in ledgers {
        let u = l.to_uppercase();
        if l.trim().is_empty() || have.contains(&u) || !seen.insert(u.clone()) {
            continue;
        }
        match need_for(&x, l) {
            Ok(n) => needs.push(n),
            Err(e) => {
                bad.insert(u, e);
            }
        }
    }
    // parties first, then the rest, so a Tally import file reads naturally
    needs.sort_by_key(|n| n.party.is_none());
    Ok((needs, bad))
}

/// Ledgers named by records not yet posted: parties, sales/purchase and tax ledgers, bank ledgers and split lines.
pub fn ledgers_in_use(c: &Connection) -> Result<Vec<String>, String> {
    let open = "status NOT IN ('posted','exported','confirmed_posted','paired','unknown')";
    let mut out: Vec<String> = vec![];
    let mut add = |n: String| {
        if !n.trim().is_empty() && !n.eq_ignore_ascii_case("Suspense") && n != "(Split)" && !out.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
            out.push(n);
        }
    };
    let cfgk = |k: &str| db::meta_get(c, k);
    for d in qj(c, &format!("SELECT * FROM doc WHERE kind IN ('sales','purchase') AND {open}"), &[])? {
        add(s(&d, "party"));
        let sales = s(&d, "kind") == "sales";
        let (ki, kc, ks) = if sales { ("led_out_igst", "led_out_cgst", "led_out_sgst") } else { ("led_in_igst", "led_in_cgst", "led_in_sgst") };
        let plan = crate::ledmap::plan_of(&d);
        if plan.is_empty() {
            add(s(&d, "ledger"));
            let n = |k: &str| crate::i(&d, k) != 0;
            if n("igst") {
                add(cfgk(ki));
            }
            if n("cgst") {
                add(cfgk(kc));
            }
            if n("sgst") {
                add(cfgk(ks));
            }
            if n("cess") {
                add(cfgk("led_cess"));
            }
        } else {
            for l in plan {
                add(l.ledger.clone());
                let pick = |own: &str, k: &str| if own.trim().is_empty() { cfgk(k) } else { own.to_string() };
                if l.igst != 0 {
                    add(pick(&l.led_igst, ki));
                }
                if l.cgst != 0 {
                    add(pick(&l.led_cgst, kc));
                }
                if l.sgst != 0 {
                    add(pick(&l.led_sgst, ks));
                }
                if l.cess != 0 {
                    add(pick(&l.led_cess, "led_cess"));
                }
            }
        }
    }
    for b in qj(c, &format!("SELECT DISTINCT account, ledger FROM bank WHERE {open}"), &[])? {
        add(s(&b, "account"));
        add(s(&b, "ledger"));
    }
    for x in qj(c, &format!("SELECT DISTINCT x.ledger FROM bank_split x JOIN bank b ON b.id=x.bank_id WHERE b.{open}"), &[])? {
        add(s(&x, "ledger"));
    }
    Ok(out)
}

/// Stores a ledger list read from Tally (or from its XML export) as the client's cache.
pub fn save_tally_list(c: &Connection, list: &[(String, String, String)], source: &str) -> Result<(), String> {
    let v = json!({"ts": db::now(), "names": list.iter().map(|x| &x.0).collect::<Vec<_>>(), "parents": list.iter().map(|x| &x.1).collect::<Vec<_>>(), "gstins": list.iter().map(|x| &x.2).collect::<Vec<_>>(), "source": source});
    db::meta_set(c, "tally_ledgers", &v.to_string()).map_err(|e| e.to_string())
}

/// GSTIN -> ledger name, from the cached Tally ledger list (fetched in S2 or read from a masters XML in C3).
/// A GSTIN held by two ledgers is left out: VoucherFlow cannot tell which one is meant.
pub fn books_gstins(c: &Connection) -> HashMap<String, String> {
    let v: serde_json::Value = serde_json::from_str(&db::meta_get(c, "tally_ledgers")).unwrap_or(json!({}));
    let names = v["names"].as_array().cloned().unwrap_or_default();
    let gst = v["gstins"].as_array().cloned().unwrap_or_default();
    let mut m: HashMap<String, String> = HashMap::new();
    let mut twice = HashSet::new();
    for (n, g) in names.iter().zip(gst.iter()) {
        let (n, g) = (n.as_str().unwrap_or(""), g.as_str().unwrap_or("").to_uppercase());
        if g.len() != 15 || n.is_empty() {
            continue;
        }
        if m.insert(g.clone(), n.to_string()).is_some_and(|old| !old.eq_ignore_ascii_case(n)) {
            twice.insert(g);
        }
    }
    m.retain(|g, _| !twice.contains(g));
    m
}

/// Upper-case names in the cached Tally ledger list.
pub fn tally_have(c: &Connection) -> HashSet<String> {
    crate::ledger_cache(c).into_iter().collect()
}

/// Reads a TallyPrime masters export (Display > List of Accounts > Export, XML) into (name, parent) pairs.
/// Used to fill the ledger list when the PC cannot reach Tally. Accepts UTF-8 or UTF-16 files.
pub fn parse_masters_xml(bytes: &[u8]) -> Vec<(String, String, String)> {
    let text = tally::decode(bytes);
    let re = regex::Regex::new(r#"(?s)<LEDGER\s+NAME="([^"]*)"[^>]*>(.*?)</LEDGER>"#).unwrap();
    let rp = regex::Regex::new(r"(?s)<PARENT[^>]*>(.*?)</PARENT>").unwrap();
    let mut out: Vec<(String, String, String)> = vec![];
    for m in re.captures_iter(&text) {
        let name = tally::unxe(&m[1]).trim().to_string();
        let parent = rp.captures(&m[2]).map(|p| tally::unxe(&p[1]).trim().to_string()).unwrap_or_default();
        if !name.is_empty() && !out.iter().any(|x| x.0.eq_ignore_ascii_case(&name)) {
            out.push((name, parent, tally::ledger_gstin(&m[2])));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn x() -> Ctx {
        let mut parties = HashMap::new();
        parties.insert("GOKUL TEXTILES".into(), (false, "33AAGFG1102N1ZR".into(), "33".into()));
        parties.insert("SEWELL KNITS".into(), (true, "".into(), "29".into()));
        let mut roles = HashMap::new();
        roles.insert("OUTPUT CGST 9%".into(), role("Duties & Taxes", "output_tax", "rate-wise map (P5)"));
        let mut overrides = HashMap::new();
        overrides.insert("STAFF CANTEEN".into(), ("Indirect Expenses".into(), "expense".into()));
        Ctx { overrides, parties, roles, banks: ["HDFC CA 4471".to_string()].into_iter().collect() }
    }
    #[test]
    fn groups_in_order() {
        let c = x();
        assert_eq!(need_for(&c, "Gokul Textiles").unwrap().group, "Sundry Debtors");
        assert_eq!(need_for(&c, "Sewell Knits").unwrap().zoho, "accounts_payable");
        assert_eq!(need_for(&c, "Staff Canteen").unwrap().basis, "group set in C3");
        assert_eq!(need_for(&c, "HDFC CA 4471").unwrap().group, "Bank Accounts");
        assert_eq!(need_for(&c, "Electricity Charges").unwrap().group, "Indirect Expenses");
        assert!(need_for(&c, "Zqx Qwv 77").is_err());
    }
    #[test]
    fn master_xml() {
        let n = need_for(&x(), "Output CGST 9%").unwrap();
        let xml = tally_xml(&n);
        assert!(xml.contains("<PARENT>Duties &amp; Taxes</PARENT>") && xml.contains("<GSTDUTYHEAD>Central Tax</GSTDUTYHEAD>") && xml.contains("<RATEOFTAXCALCULATION>9</RATEOFTAXCALCULATION>"));
        assert!(tally_xml(&need_for(&x(), "Gokul Textiles").unwrap()).contains("<PARTYGSTIN>33AAGFG1102N1ZR</PARTYGSTIN>"));
    }
    #[test]
    fn reads_tally_export() {
        let x = "<ENVELOPE><TALLYMESSAGE><LEDGER NAME=\"Sales Local 5%\" RESERVEDNAME=\"\"><PARENT>Sales Accounts</PARENT></LEDGER><LEDGER NAME=\"R &amp; D Exp\"><PARENT>Indirect Expenses</PARENT></LEDGER><LEDGER NAME=\"Angu Mark Company\"><PARENT>Sundry Debtors</PARENT><LEDGSTREGDETAILS.LIST><GSTIN>33AAACM1234K1ZU</GSTIN></LEDGSTREGDETAILS.LIST></LEDGER><LEDGER NAME=\"Bad Gstin\"><PARENT>Sundry Debtors</PARENT><PARTYGSTIN>33AAACM1234K1ZV</PARTYGSTIN></LEDGER></TALLYMESSAGE></ENVELOPE>";
        let v = parse_masters_xml(x.as_bytes());
        assert_eq!(v[..2], [("Sales Local 5%".into(), "Sales Accounts".into(), String::new()), ("R & D Exp".into(), "Indirect Expenses".into(), String::new())]);
        assert_eq!(v[2].2, "33AAACM1234K1ZU", "GSTIN read from LEDGSTREGDETAILS.LIST");
        assert_eq!(v[3].2, "", "a GSTIN with a bad check digit is not taken");
        let mut u16 = vec![0xFF, 0xFE];
        for ch in x.encode_utf16() {
            u16.extend_from_slice(&ch.to_le_bytes());
        }
        assert_eq!(parse_masters_xml(&u16).len(), 4);
    }
}
