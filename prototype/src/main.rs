//! VoucherFlow prototype. A local server bound to 127.0.0.1 on a random port, opened in an
//! Edge app window. Every API call carries a per-session token; the Host header is checked.
//! Data lives in %LOCALAPPDATA%\VoucherFlow: one SQLite workspace (.vfw) per client.

mod classify;
mod db;
mod parse;
mod recon;
mod report;
mod tally;

use parse::Paise;
use report::{Cell, Sheet};
use rusqlite::{params, types::ValueRef, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const INDEX: &str = include_str!(concat!(env!("OUT_DIR"), "/index.html"));

struct App {
    dir: PathBuf,
    conn: Option<Connection>,
    file: String,
    actor: String,
}

enum Out {
    J(Value),
    File(&'static str, String, Vec<u8>),
}

fn es<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn qj(c: &Connection, sql: &str, p: &[&dyn rusqlite::ToSql]) -> Result<Vec<Value>, String> {
    let mut st = c.prepare(sql).map_err(es)?;
    let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
    let rows = st
        .query_map(p, |r| {
            let mut m = serde_json::Map::new();
            for (i, n) in names.iter().enumerate() {
                let v = match r.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(x) => json!(x),
                    ValueRef::Real(f) => json!(f),
                    ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    ValueRef::Blob(_) => Value::Null,
                };
                m.insert(n.clone(), v);
            }
            Ok(Value::Object(m))
        })
        .map_err(es)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(es)
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}
fn i(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0)
}
fn ids(v: &Value) -> Vec<i64> {
    v.get("ids").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default()
}

fn money(p: Paise) -> String {
    // Indian grouping, for messages and CSV
    let neg = p < 0;
    let a = p.abs();
    let (r, ps) = (a / 100, a % 100);
    let d = r.to_string();
    let g = if d.len() <= 3 {
        d
    } else {
        let (head, tail) = d.split_at(d.len() - 3);
        let mut parts = vec![];
        let hb = head.as_bytes();
        let mut end = hb.len();
        while end > 0 {
            let start = end.saturating_sub(2);
            parts.push(&head[start..end]);
            end = start;
        }
        parts.reverse();
        format!("{},{}", parts.join(","), tail)
    };
    format!("{}{}.{:02}", if neg { "-" } else { "" }, g, ps)
}

fn slug(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    let s = s.split('_').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("_");
    if s.is_empty() {
        "client".into()
    } else {
        s.chars().take(48).collect()
    }
}

impl App {
    fn c(&self) -> Result<&Connection, String> {
        self.conn.as_ref().ok_or_else(|| "Open or create a client workspace first (C1).".to_string())
    }
    fn clients_dir(&self) -> PathBuf {
        self.dir.join("clients")
    }
    fn outbox(&self) -> Result<PathBuf, String> {
        let d = self.dir.join("outbox").join(self.file.trim_end_matches(".vfw"));
        std::fs::create_dir_all(&d).map_err(es)?;
        Ok(d)
    }
    fn audit(&self, action: &str, detail: &str) -> Result<(), String> {
        db::audit(self.c()?, &self.actor, action, detail).map_err(es)
    }
    fn meta(&self, k: &str) -> String {
        self.conn.as_ref().map(|c| db::meta_get(c, k)).unwrap_or_default()
    }
    fn open(&mut self, file: &str) -> Result<(), String> {
        if file.contains(['/', '\\']) || !file.ends_with(".vfw") {
            return Err("Not a workspace file name".into());
        }
        let p = self.clients_dir().join(file);
        if !p.exists() {
            return Err(format!("{file} is not in the clients folder"));
        }
        let c = db::open(&p).map_err(es)?;
        db::ensure_meta(&c).map_err(es)?;
        self.conn = Some(c);
        self.file = file.into();
        db::meta_set(self.c()?, "preparer", &self.actor).map_err(es)?;
        self.audit("workspace.open", file)?;
        std::fs::write(self.dir.join("last_client"), file).ok();
        Ok(())
    }
    fn cfg(&self) -> Result<tally::Cfg, String> {
        let c = self.c()?;
        let mut led = HashMap::new();
        for (k, _) in db::META_DEFAULTS.iter().filter(|(k, _)| k.starts_with("led_")) {
            led.insert(k.to_string(), db::meta_get(c, k));
        }
        Ok(tally::Cfg { fy: db::meta_get(c, "fy"), client_state: db::meta_get(c, "client_gstin").chars().take(2).collect(), led })
    }
    fn company(&self) -> String {
        let t = self.meta("tally_company");
        if t.is_empty() {
            self.meta("client_name")
        } else {
            t
        }
    }
}

// ------------------------------------------------------------------ import

fn import(app: &mut App, q: &HashMap<String, String>, body: &[u8]) -> Result<Value, String> {
    let c = app.c()?;
    let name = q.get("name").cloned().unwrap_or_else(|| "upload".into());
    let mut kind = q.get("kind").cloned().unwrap_or_else(|| "auto".into());
    let force = q.get("force").map(|x| x == "1").unwrap_or(false);
    if body.is_empty() {
        return Err("The file is empty".into());
    }
    if body.len() > 40 * 1024 * 1024 {
        return Err("Files above 40 MB are not accepted in the prototype".into());
    }
    let sha = db::sha256_hex(body);
    if let Some((id, ts)) = c.query_row("SELECT id, ts FROM import_batch WHERE sha256=?1 AND status='ok' ORDER BY id LIMIT 1", [&sha], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).optional().map_err(es)? {
        if !force {
            return Ok(json!({"duplicate": true, "message": format!("This exact file was imported on {ts} as batch #{id}. Importing it again would create duplicate records. Import anyway only if batch #{id} was deleted from the client's books.")}));
        }
    }
    let lower = name.to_lowercase();
    let mut notes: Vec<String> = vec![];
    let mut skipped: Vec<String> = vec![];
    let actor = app.actor.clone();
    let led_sales = db::meta_get(c, "led_sales");
    let led_purchase = db::meta_get(c, "led_purchase");

    if lower.ends_with(".json") {
        let v: Value = serde_json::from_slice(body).map_err(|e| format!("Not valid JSON: {e}"))?;
        let k = parse::detect_json(&v).ok_or("JSON is neither a GSTR-2B nor a GSTR-1 download (no b2b invoices with dt / idt found)")?;
        let (docs, n, doc_kind) = if k == "gstr2b" {
            let (d, n, period) = parse::read_gstr2b(&v);
            let mut n = n;
            if !period.is_empty() {
                n.insert(0, format!("Return period {period}"));
            }
            (d, n, "gstr2b")
        } else {
            let (d, n) = parse::read_gstr1(&v);
            (d, n, "sales")
        };
        kind = k.into();
        notes.extend(n);
        c.execute("INSERT INTO import_batch(ts,actor,kind,file_name,sha256,rows_read,rows_skipped,notes,status) VALUES(?1,?2,?3,?4,?5,?6,0,?7,'ok')", params![db::now(), actor, kind, name, sha, docs.len() as i64, notes.join("; ")]).map_err(es)?;
        let bid = c.last_insert_rowid();
        let mut need_party = 0;
        for mut d in docs {
            if d.party.is_empty() {
                d.party = c.query_row("SELECT party FROM doc WHERE gstin=?1 AND party<>'' ORDER BY id DESC LIMIT 1", [&d.gstin], |r| r.get(0)).optional().map_err(es)?.unwrap_or_default();
                if d.party.is_empty() {
                    need_party += 1;
                }
            }
            if doc_kind == "sales" && d.ledger.is_empty() {
                d.ledger = led_sales.clone();
            }
            insert_doc(c, bid, doc_kind, &d)?;
        }
        if need_party > 0 {
            notes.push(format!("{need_party} document(s) have no party name: fill it in P1 before posting"));
            c.execute("UPDATE import_batch SET notes=?1 WHERE id=?2", params![notes.join("; "), bid]).map_err(es)?;
        }
        app.audit("import", &format!("batch {bid} {kind} {name} sha256 {sha}"))?;
        return Ok(json!({"batch": bid, "kind": kind, "rows": c.query_row("SELECT rows_read FROM import_batch WHERE id=?1",[bid],|r|r.get::<_,i64>(0)).map_err(es)?, "skipped": skipped, "notes": notes}));
    }

    let is_bank = kind == "bank" || (kind == "auto" && parse::read_bank(&name, body).is_ok());
    if is_bank {
        let account = q.get("account").cloned().filter(|a| !a.trim().is_empty()).unwrap_or_else(|| "Bank Account".into());
        let br = parse::read_bank(&name, body)?;
        skipped = br.skipped.clone();
        if !br.has_balance {
            notes.push("No running balance column: balance continuity not checked".into());
        } else if br.balance_breaks.is_empty() {
            notes.push("Balance carries row to row".into());
        } else {
            notes.push(format!("Balance does not carry at {} row(s): {:?}", br.balance_breaks.len(), br.balance_breaks.iter().take(10).collect::<Vec<_>>()));
        }
        c.execute("INSERT INTO import_batch(ts,actor,kind,account,file_name,sha256,rows_read,rows_skipped,check_result,notes,status) VALUES(?1,?2,'bank',?3,?4,?5,?6,?7,?8,?9,'ok')", params![db::now(), actor, account, name, sha, br.rows.len() as i64, skipped.len() as i64, if br.balance_breaks.is_empty() { "ok" } else { "breaks" }, notes.join("; ")]).map_err(es)?;
        let bid = c.last_insert_rowid();
        let (rules, memory, lib) = load_rules(c)?;
        let mut dups = 0;
        for r in &br.rows {
            let dup: Option<i64> = c.query_row("SELECT id FROM bank WHERE account=?1 AND txn_date=?2 AND debit=?3 AND credit=?4 AND narr=?5 AND batch_id<>?6 LIMIT 1", params![account, r.date, r.debit, r.credit, r.narr, bid], |x| x.get(0)).optional().map_err(es)?;
            let mut flags = vec![];
            if let Some(d) = dup {
                flags.push(format!("Same date, amount and narration as row #{d} of an earlier import"));
                dups += 1;
            }
            if br.balance_breaks.contains(&r.src_row) {
                flags.push("Balance does not carry from the previous row".into());
            }
            let cn = classify::clean(&r.narr);
            if r.credit >= 20000000 && (cn.contains("CASH") || cn.contains("BY CASH")) {
                flags.push("Cash receipt of 2,00,000 or more: confirm the source with the client".into());
            }
            let h = classify::resolve(&r.narr, r.debit > 0, &rules, &memory, lib);
            c.execute(
                "INSERT INTO bank(batch_id,account,src_row,txn_date,narr,reference,debit,credit,balance,ledger,vtype,basis,rule_id,flag) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![bid, account, r.src_row as i64, r.date, r.narr, r.reference, r.debit, r.credit, r.balance, h.ledger, h.vtype, h.basis, h.rule_id, flags.join("; ")],
            )
            .map_err(es)?;
        }
        if dups > 0 {
            notes.push(format!("{dups} row(s) look like repeats of an earlier import"));
            c.execute("UPDATE import_batch SET notes=?1 WHERE id=?2", params![notes.join("; "), bid]).map_err(es)?;
        }
        app.audit("import", &format!("batch {bid} bank {account} {name} sha256 {sha} rows {}", br.rows.len()))?;
        return Ok(json!({"batch": bid, "kind": "bank", "rows": br.rows.len(), "skipped": skipped, "notes": notes}));
    }

    if kind != "sales" && kind != "purchase" {
        return Err("This file is not a bank statement. Say whether it is a sales or a purchase register and import again.".into());
    }
    let (docs, sk) = parse::read_register(&name, body)?;
    skipped = sk;
    c.execute("INSERT INTO import_batch(ts,actor,kind,file_name,sha256,rows_read,rows_skipped,notes,status) VALUES(?1,?2,?3,?4,?5,?6,?7,'','ok')", params![db::now(), actor, kind, name, sha, docs.len() as i64, skipped.len() as i64]).map_err(es)?;
    let bid = c.last_insert_rowid();
    let mut bad_gstin = 0;
    for mut d in docs {
        if d.ledger.is_empty() {
            d.ledger = if kind == "sales" { led_sales.clone() } else { led_purchase.clone() };
        }
        if !d.gstin.is_empty() && !parse::gstin_ok(&d.gstin) {
            bad_gstin += 1;
        }
        insert_doc(c, bid, &kind, &d)?;
    }
    if bad_gstin > 0 {
        notes.push(format!("{bad_gstin} GSTIN(s) fail the check digit"));
    }
    c.execute("UPDATE import_batch SET notes=?1 WHERE id=?2", params![notes.join("; "), bid]).map_err(es)?;
    let n: i64 = c.query_row("SELECT rows_read FROM import_batch WHERE id=?1", [bid], |r| r.get(0)).map_err(es)?;
    app.audit("import", &format!("batch {bid} {kind} {name} sha256 {sha} rows {n}"))?;
    Ok(json!({"batch": bid, "kind": kind, "rows": n, "skipped": skipped, "notes": notes}))
}

fn insert_doc(c: &Connection, bid: i64, kind: &str, d: &parse::Doc) -> Result<(), String> {
    c.execute(
        "INSERT INTO doc(batch_id,kind,src_row,gstin,pan,party,doc_no,doc_norm,doc_date,doc_type,pos,rate,taxable,igst,cgst,sgst,cess,total,rcm,itc_avl,ledger) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
        params![bid, kind, d.src_row as i64, d.gstin, parse::pan_of(&d.gstin), d.party, d.doc_no, parse::inv_norm(&d.doc_no), d.doc_date, d.doc_type, d.pos, d.rate, d.taxable, d.igst, d.cgst, d.sgst, d.cess, d.total, d.rcm as i64, d.itc_avl as i64, d.ledger],
    )
    .map_err(es)?;
    Ok(())
}

// ------------------------------------------------------------------ bank rules and learning

type Memory = Vec<(String, String, String, String, i64)>;

fn load_rules(c: &Connection) -> Result<(Vec<classify::Rule>, Memory, bool), String> {
    let mut st = c.prepare("SELECT id,pattern,ledger,vtype,direction,priority FROM rule WHERE active=1").map_err(es)?;
    let rules = st
        .query_map([], |r| Ok(classify::Rule { id: r.get(0)?, pattern: r.get(1)?, ledger: r.get(2)?, vtype: r.get(3)?, direction: r.get(4)?, priority: r.get(5)? }))
        .map_err(es)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(es)?;
    let mut st = c.prepare("SELECT key,ledger,vtype,direction,support FROM proposal WHERE status='accepted'").map_err(es)?;
    let memory = st
        .query_map([], |r| {
            let k: String = r.get(0)?;
            Ok((k.split('|').next().unwrap_or("").to_string(), r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .map_err(es)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(es)?;
    let lib = db::meta_get(c, "library_rules") == "on";
    Ok((rules, memory, lib))
}

fn reclassify(app: &App) -> Result<i64, String> {
    let c = app.c()?;
    let (rules, memory, lib) = load_rules(c)?;
    let rows: Vec<(i64, String, i64)> = {
        let mut st = c.prepare("SELECT id,narr,debit FROM bank WHERE status NOT IN ('posted','exported','unknown') AND basis<>'User'").map_err(es)?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(es)?.collect::<Result<Vec<_>, _>>().map_err(es)?;
        v
    };
    let mut n = 0;
    for (id, narr, debit) in rows {
        let h = classify::resolve(&narr, debit > 0, &rules, &memory, lib);
        n += c.execute("UPDATE bank SET ledger=?1, vtype=?2, basis=?3, rule_id=?4 WHERE id=?5 AND (ledger IS NOT ?1 OR basis IS NOT ?3)", params![h.ledger, h.vtype, h.basis, h.rule_id, id]).map_err(es)? as i64;
    }
    Ok(n)
}

/// Learner: three or more corrections of the same kind of narration to the same ledger, and at
/// least 80% agreement, become a proposal. A person approves it; nothing is learned silently.
fn learn(c: &Connection) -> Result<i64, String> {
    let mut st = c.prepare("SELECT key,direction,to_ledger,vtype,COUNT(*) FROM correction WHERE key<>'' GROUP BY key,direction,to_ledger,vtype").map_err(es)?;
    let rows: Vec<(String, String, String, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(es)?.collect::<Result<Vec<_>, _>>().map_err(es)?;
    let mut groups: HashMap<(String, String), Vec<(String, String, i64)>> = HashMap::new();
    for (k, d, l, v, n) in rows {
        groups.entry((k, d)).or_default().push((l, v, n));
    }
    let mut made = 0;
    for ((k, d), v) in groups {
        let total: i64 = v.iter().map(|x| x.2).sum();
        let best = v.iter().max_by_key(|x| x.2).unwrap();
        if best.2 >= 3 && best.2 * 5 >= total * 4 {
            let key = format!("{k}|{d}");
            let existing: Option<(String, String)> = c.query_row("SELECT ledger,status FROM proposal WHERE key=?1", [&key], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(es)?;
            match existing {
                None => {
                    c.execute("INSERT INTO proposal(key,ledger,vtype,direction,support,overrides,status,ts) VALUES(?1,?2,?3,?4,?5,?6,'open',?7)", params![key, best.0, best.1, d, best.2, total - best.2, db::now()]).map_err(es)?;
                    made += 1;
                }
                Some((l, st)) => {
                    if l != best.0 && st != "open" {
                        c.execute("UPDATE proposal SET ledger=?1,vtype=?2,support=?3,overrides=?4,status='open',ts=?5 WHERE key=?6", params![best.0, best.1, best.2, total - best.2, db::now(), key]).map_err(es)?;
                        made += 1;
                    } else {
                        c.execute("UPDATE proposal SET support=?1,overrides=?2 WHERE key=?3", params![best.2, total - best.2, key]).map_err(es)?;
                    }
                }
            }
        }
    }
    Ok(made)
}

// ------------------------------------------------------------------ posting

struct Built {
    v: Option<tally::Voucher>,
    errors: Vec<String>,
    warnings: Vec<String>,
    idem: String,
    party: String,
    reference: String,
}

fn ledger_cache(c: &Connection) -> Vec<String> {
    serde_json::from_str::<Value>(&db::meta_get(c, "tally_ledgers"))
        .ok()
        .and_then(|v| v.get("names").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_uppercase())).collect()))
        .unwrap_or_default()
}

fn build(app: &App, table: &str, id: i64) -> Result<Built, String> {
    let c = app.c()?;
    let cfg = app.cfg()?;
    let company = app.company();
    let mut b = if table == "doc" {
        let r = qj(c, "SELECT * FROM doc WHERE id=?1", &[&id])?.pop().ok_or("Record not found")?;
        let kind = s(&r, "kind");
        if kind == "gstr2b" {
            return Err("2B rows are not posted directly. Use P3: 'Add to purchases' for a 2B-only invoice.".into());
        }
        let d = tally::DocIn {
            kind: kind.clone(),
            gstin: s(&r, "gstin"),
            party: s(&r, "party"),
            doc_no: s(&r, "doc_no"),
            doc_date: s(&r, "doc_date"),
            doc_type: s(&r, "doc_type"),
            pos: s(&r, "pos"),
            taxable: i(&r, "taxable"),
            igst: i(&r, "igst"),
            cgst: i(&r, "cgst"),
            sgst: i(&r, "sgst"),
            cess: i(&r, "cess"),
            total: i(&r, "total"),
            ledger: s(&r, "ledger"),
        };
        let (v, mut ck) = tally::build_doc(&d, &cfg);
        if i(&r, "rcm") == 1 {
            ck.errors.push("Reverse charge: the prototype lists RCM documents but does not post them; pass the RCM journal in Tally".into());
        }
        let who = if d.gstin.is_empty() { d.party.to_uppercase() } else { d.gstin.clone() };
        Built { v, errors: ck.errors, warnings: ck.warnings, idem: db::sha256_hex(format!("{company}|{kind}|{}|{who}|{}|{}|{}", d.doc_type, s(&r, "doc_norm"), d.doc_date, d.total).as_bytes()), party: d.party, reference: d.doc_no }
    } else {
        let r = qj(c, "SELECT * FROM bank WHERE id=?1", &[&id])?.pop().ok_or("Record not found")?;
        let bi = tally::BankIn { account: s(&r, "account"), date: s(&r, "txn_date"), narr: s(&r, "narr"), reference: s(&r, "reference"), debit: i(&r, "debit"), credit: i(&r, "credit"), ledger: s(&r, "ledger"), vtype: s(&r, "vtype") };
        let ord: i64 = c
            .query_row("SELECT COUNT(*) FROM bank WHERE batch_id=?1 AND account=?2 AND txn_date=?3 AND debit=?4 AND credit=?5 AND narr=?6 AND id<?7", params![i(&r, "batch_id"), bi.account, bi.date, bi.debit, bi.credit, bi.narr, id], |x| x.get(0))
            .map_err(es)?;
        let (v, ck) = tally::build_bank(&bi, &cfg);
        let idem = db::sha256_hex(format!("{company}|bank|{}|{}|{}|{}|{}|{}|{ord}", bi.account, bi.date, bi.debit, bi.credit, bi.narr, bi.reference).as_bytes());
        Built { v, errors: ck.errors, warnings: ck.warnings, idem, party: bi.ledger.clone(), reference: bi.reference.clone() }
    };
    if let Some(v) = &b.v {
        let cache = ledger_cache(c);
        if !cache.is_empty() {
            for l in &v.legs {
                if !cache.contains(&l.ledger.to_uppercase()) {
                    b.errors.push(format!("Ledger '{}' is not in the Tally company (list fetched in S2)", l.ledger));
                }
            }
        }
    }
    if !b.errors.is_empty() {
        b.v = None;
    }
    Ok(b)
}

fn zoho_json(v: &tally::Voucher) -> Value {
    json!({
        "journal_date": v.date,
        "reference_number": if v.reference.is_empty() { v.number.clone() } else { v.reference.clone() },
        "notes": format!("{} | {}", v.vtype, v.narration),
        "line_items": v.legs.iter().map(|l| json!({"account_name": l.ledger, "debit_or_credit": if l.dr > 0 {"debit"} else {"credit"}, "amount": tally::money(l.dr.abs())})).collect::<Vec<_>>()
    })
}

fn post(app: &App, body: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let table = s(body, "table");
    if table != "doc" && table != "bank" {
        return Err("table must be doc or bank".into());
    }
    let target = s(body, "target");
    if !["tally", "xml", "zoho"].contains(&target.as_str()) {
        return Err("target must be tally, xml or zoho".into());
    }
    let list = ids(body);
    if list.is_empty() {
        return Err("Select at least one record".into());
    }
    let host = db::meta_get(c, "tally_host");
    let port = db::meta_get(c, "tally_port");
    let company = app.company();
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    let mut tally_down = false;
    let mut batch_xml: Vec<(i64, String, tally::Voucher, Built)> = vec![];
    let mut zoho: Vec<Value> = vec![];
    let mut tallies: HashMap<&'static str, i64> = HashMap::new();
    let mut results = vec![];
    let ttype = if target == "zoho" { "zoho" } else { "tally" };
    for id in list {
        let b = build(app, &table, id)?;
        let (vt, amount) = b.v.as_ref().map(|v| (v.vtype.clone(), v.amount())).unwrap_or_default();
        let rec = |status: &str, cr: i64, al: i64, er: i64, resp: &str, xml_sha: &str, file: &str| -> Result<i64, String> {
            c.execute(
                "INSERT INTO posting(ts,actor,target,rec_table,rec_id,voucher_type,voucher_no,party,amount,idem_key,xml_sha256,status,created,altered,errors,response,file) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                params![db::now(), app.actor, target, table, id, vt, b.reference, b.party, amount, b.idem, xml_sha, status, cr, al, er, resp, file],
            )
            .map_err(es)?;
            let pid = c.last_insert_rowid();
            if status != "duplicate" {
                c.execute(&format!("UPDATE {table} SET status=?1 WHERE id=?2"), params![status, id]).map_err(es)?;
            }
            db::audit(c, &app.actor, &format!("post.{status}"), &format!("posting {pid} {table} {id} target {target} key {} xml {xml_sha} {resp}", &b.idem[..16])).map_err(es)?;
            Ok(pid)
        };
        let Some(v) = b.v.clone() else {
            let msg = b.errors.join("; ");
            rec("blocked", 0, 0, 0, &msg, "", "")?;
            *tallies.entry("blocked").or_default() += 1;
            results.push(json!({"id": id, "status": "blocked", "message": msg}));
            continue;
        };
        let prior: Option<(i64, String, String)> = c
            .query_row(
                "SELECT id,ts,status FROM posting WHERE idem_key=?1 AND status IN ('posted','unknown','confirmed_posted') AND (CASE WHEN target='zoho' THEN 'zoho' ELSE 'tally' END)=?2 ORDER BY id DESC LIMIT 1",
                params![b.idem, ttype],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(es)?;
        if let Some((pid, ts, st)) = prior {
            let msg = if st == "unknown" { format!("Posting #{pid} on {ts} got no answer from Tally. Check the Day Book and mark #{pid} in R7 before posting again.") } else { format!("Already posted as #{pid} on {ts}; not sent again") };
            rec("duplicate", 0, 0, 0, &msg, "", "")?;
            *tallies.entry("duplicate").or_default() += 1;
            results.push(json!({"id": id, "status": "duplicate", "message": msg}));
            continue;
        }
        let vxml = v.to_xml();
        let xml_sha = db::sha256_hex(vxml.as_bytes());
        match target.as_str() {
            "tally" if !tally_down => {
                let env = tally::envelope_vouchers(&company, &vxml);
                match tally::post_raw(&host, &port, &env, 30) {
                    Ok(raw) => {
                        let r = tally::parse_resp(&raw);
                        let ok = (r.created + r.altered) >= 1 && r.errors == 0;
                        let st = if ok { "posted" } else { "rejected" };
                        let msg = if ok { format!("Tally created {} altered {}", r.created, r.altered) } else if !r.line_error.is_empty() { r.line_error.clone() } else { format!("Tally created nothing (errors {}, exceptions {})", r.errors, r.exceptions) };
                        rec(st, r.created, r.altered, r.errors, &format!("{msg} | {}", r.raw.chars().take(400).collect::<String>()), &xml_sha, "")?;
                        *tallies.entry(if ok { "posted" } else { "rejected" }).or_default() += 1;
                        results.push(json!({"id": id, "status": st, "message": msg, "warnings": b.warnings}));
                    }
                    Err(e) if e.starts_with("CONNECT") => {
                        tally_down = true;
                        batch_xml.push((id, xml_sha, v, b));
                    }
                    Err(e) => {
                        let msg = format!("No clear answer from Tally ({e}). Check the Day Book before posting again; mark the result in R7.");
                        rec("unknown", 0, 0, 0, &msg, &xml_sha, "")?;
                        *tallies.entry("unknown").or_default() += 1;
                        results.push(json!({"id": id, "status": "unknown", "message": msg}));
                    }
                }
            }
            "zoho" => {
                zoho.push(zoho_json(&v));
                batch_xml.push((id, xml_sha, v, b));
            }
            _ => batch_xml.push((id, xml_sha, v, b)),
        }
    }
    if !batch_xml.is_empty() {
        let dir = app.outbox()?;
        let (fname, content) = if target == "zoho" {
            (format!("zoho_journals_{table}_{stamp}.json"), serde_json::to_string_pretty(&json!({"journals": zoho})).map_err(es)?)
        } else {
            let inner: String = batch_xml.iter().map(|x| x.2.to_xml()).collect();
            (format!("tally_{table}_{stamp}.xml"), tally::envelope_vouchers(&company, &inner))
        };
        std::fs::write(dir.join(&fname), content.as_bytes()).map_err(es)?;
        let file_sha = db::sha256_hex(content.as_bytes());
        let why = if tally_down { format!("Tally not reachable at {host}:{port}; XML saved to the outbox for import") } else if target == "zoho" { "Zoho Books journal file written; live Zoho push is not in this prototype".into() } else { "XML file written for Tally import".into() };
        for (id, xml_sha, v, b) in &batch_xml {
            c.execute(
                "INSERT INTO posting(ts,actor,target,rec_table,rec_id,voucher_type,voucher_no,party,amount,idem_key,xml_sha256,status,created,altered,errors,response,file) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,'exported',0,0,0,?12,?13)",
                params![db::now(), app.actor, target, table, id, v.vtype, b.reference, b.party, v.amount(), b.idem, xml_sha, why, format!("{fname} (sha256 {})", &file_sha[..16])],
            )
            .map_err(es)?;
            c.execute(&format!("UPDATE {table} SET status='exported' WHERE id=?1"), [id]).map_err(es)?;
            results.push(json!({"id": id, "status": "exported", "message": why}));
        }
        *tallies.entry("exported").or_default() += batch_xml.len() as i64;
        db::audit(c, &app.actor, "export.file", &format!("{fname} sha256 {file_sha} vouchers {}", batch_xml.len())).map_err(es)?;
    }
    Ok(json!({"results": results, "summary": tallies, "outbox": app.outbox()?.to_string_lossy()}))
}

// ------------------------------------------------------------------ reconciliation

fn recon_run(app: &App) -> Result<Value, String> {
    let c = app.c()?;
    let load = |kind: &str| -> Result<Vec<recon::R>, String> {
        let mut st = c.prepare("SELECT id,gstin,pan,doc_type,doc_no,doc_norm,doc_date,taxable,igst+cgst+sgst+cess FROM doc WHERE kind=?1").map_err(es)?;
        let v = st
            .query_map([kind], |r| Ok(recon::R { id: r.get(0)?, gstin: r.get(1)?, pan: r.get(2)?, doc_type: r.get(3)?, no: r.get(4)?, norm: r.get(5)?, date: r.get(6)?, taxable: r.get(7)?, tax: r.get(8)? }))
            .map_err(es)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(es)?;
        Ok(v)
    };
    let books = load("purchase")?;
    let portal = load("gstr2b")?;
    if portal.is_empty() {
        return Err("Import the GSTR-2B JSON first (C2)".into());
    }
    let tol: i64 = db::meta_get(c, "tol_value").parse().unwrap_or(100);
    let win: i64 = db::meta_get(c, "tol_days").parse().unwrap_or(30);
    let lines = recon::run(&books, &portal, tol, win);
    let ts = db::now();
    c.execute("DELETE FROM recon", []).map_err(es)?;
    for l in &lines {
        c.execute("INSERT INTO recon(run_ts,left_id,right_id,pass,bucket,flags,d_taxable,d_tax,state,remark) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'open','')", params![ts, l.books, l.portal, l.pass, l.bucket, l.flags.join("; "), l.d_taxable, l.d_tax]).map_err(es)?;
    }
    let mut counts: HashMap<String, i64> = HashMap::new();
    for l in &lines {
        *counts.entry(l.bucket.clone()).or_default() += 1;
    }
    app.audit("recon.run", &format!("books {} 2B {} lines {} tol {} window {}d {:?}", books.len(), portal.len(), lines.len(), tol, win, counts))?;
    Ok(json!({"lines": lines.len(), "counts": counts}))
}

const RECON_SQL: &str = "SELECT r.id, r.pass, r.bucket, r.flags, r.d_taxable, r.d_tax, r.state, r.remark, r.run_ts,
  b.id AS b_id, b.gstin AS b_gstin, b.party AS b_party, b.doc_no AS b_no, b.doc_date AS b_date, b.doc_type AS b_type, b.taxable AS b_taxable, (b.igst+b.cgst+b.sgst+b.cess) AS b_tax,
  p.id AS p_id, p.gstin AS p_gstin, p.party AS p_party, p.doc_no AS p_no, p.doc_date AS p_date, p.doc_type AS p_type, p.taxable AS p_taxable, (p.igst+p.cgst+p.sgst+p.cess) AS p_tax, p.itc_avl AS p_itc, p.rcm AS p_rcm, p.rate AS p_rate
  FROM recon r LEFT JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id";

fn recon_decide(app: &App, body: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let id = i(body, "id");
    let action = s(body, "action");
    let line = qj(c, &format!("{RECON_SQL} WHERE r.id=?1"), &[&id])?.pop().ok_or("Line not found")?;
    let bucket = s(&line, "bucket");
    let msg;
    match action.as_str() {
        "accept" => {
            if bucket != "PROPOSED" && bucket != "VALUE_DIFF" {
                return Err("Only proposed matches and value differences are accepted".into());
            }
            c.execute("UPDATE recon SET state='accepted', bucket=CASE WHEN bucket='PROPOSED' THEN 'MATCHED' ELSE bucket END, remark=?1 WHERE id=?2", params![s(body, "remark"), id]).map_err(es)?;
            msg = "Accepted".to_string();
        }
        "reject" => {
            if bucket != "PROPOSED" {
                return Err("Only a proposed match can be rejected".into());
            }
            c.execute("UPDATE recon SET bucket='ONLY_BOOKS', right_id=NULL, state='open', flags='Proposal rejected; not in 2B', d_taxable=?1, d_tax=?2 WHERE id=?3", params![i(&line, "b_taxable"), i(&line, "b_tax"), id]).map_err(es)?;
            c.execute("INSERT INTO recon(run_ts,left_id,right_id,pass,bucket,flags,d_taxable,d_tax,state,remark) VALUES(?1,NULL,?2,'-','ONLY_2B','Proposal rejected; not in books',?3,?4,'open','')", params![s(&line, "run_ts"), i(&line, "p_id"), -i(&line, "p_taxable"), -i(&line, "p_tax")]).map_err(es)?;
            msg = "Rejected; both sides now unmatched".into();
        }
        "add_to_books" => {
            if bucket != "ONLY_2B" {
                return Err("Only a 2B-only invoice can be added to purchases".into());
            }
            let p = qj(c, "SELECT * FROM doc WHERE id=?1", &[&i(&line, "p_id")])?.pop().ok_or("2B row missing")?;
            let sha = db::sha256_hex(serde_json::to_string(&p).unwrap_or_default().as_bytes());
            c.execute("INSERT INTO import_batch(ts,actor,kind,file_name,sha256,rows_read,rows_skipped,notes,status) VALUES(?1,?2,'purchase','P3: added from GSTR-2B',?3,1,0,?4,'ok')", params![db::now(), app.actor, sha, format!("2B row {} accepted into purchases by {}", i(&p, "id"), app.actor)]).map_err(es)?;
            let bid = c.last_insert_rowid();
            let d = parse::Doc {
                src_row: i(&p, "id") as usize,
                gstin: s(&p, "gstin"),
                party: s(&p, "party"),
                doc_no: s(&p, "doc_no"),
                doc_date: s(&p, "doc_date"),
                doc_type: s(&p, "doc_type"),
                pos: s(&p, "pos"),
                rate: s(&p, "rate"),
                taxable: i(&p, "taxable"),
                igst: i(&p, "igst"),
                cgst: i(&p, "cgst"),
                sgst: i(&p, "sgst"),
                cess: i(&p, "cess"),
                total: i(&p, "total"),
                rcm: i(&p, "rcm") == 1,
                itc_avl: true,
                ledger: db::meta_get(c, "led_purchase"),
            };
            insert_doc(c, bid, "purchase", &d)?;
            let nid = c.last_insert_rowid();
            c.execute("UPDATE recon SET state='added', left_id=?1, bucket='MATCHED', pass='Added from 2B', flags='Added to purchases; post it from P2', d_taxable=0, d_tax=0 WHERE id=?2", params![nid, id]).map_err(es)?;
            msg = format!("Added to P2 as purchase #{nid}; post it from P2");
        }
        "query" => {
            let (dt, amt, txt) = if bucket == "ONLY_BOOKS" || s(&line, "p_no").is_empty() {
                (s(&line, "b_date"), i(&line, "b_taxable"), format!("{} {} dated {} (taxable {}) is in our purchase register but not in GSTR-2B. Please confirm the supplier filed it in GSTR-1, and the period.", s(&line, "b_party"), s(&line, "b_no"), s(&line, "b_date"), money(i(&line, "b_taxable"))))
            } else if bucket == "ONLY_2B" {
                (s(&line, "p_date"), i(&line, "p_taxable"), format!("{} {} dated {} (taxable {}) appears in GSTR-2B but not in the purchase register. Please send the invoice or confirm it is not ours.", s(&line, "p_party"), s(&line, "p_no"), s(&line, "p_date"), money(i(&line, "p_taxable"))))
            } else {
                (s(&line, "b_date"), i(&line, "d_taxable"), format!("{} {}: books and GSTR-2B differ (taxable {}, tax {}). Please confirm the correct values.", s(&line, "b_party"), s(&line, "b_no"), money(i(&line, "d_taxable")), money(i(&line, "d_tax"))))
            };
            c.execute("INSERT INTO query(ts,actor,source,ref_id,txn_date,amount,text) VALUES(?1,?2,'P3',?3,?4,?5,?6)", params![db::now(), app.actor, id, dt, amt, txt]).map_err(es)?;
            c.execute("UPDATE recon SET state='query' WHERE id=?1", [id]).map_err(es)?;
            msg = "Added to the query register (Q1)".into();
        }
        "note" => {
            c.execute("UPDATE recon SET remark=?1 WHERE id=?2", params![s(body, "remark"), id]).map_err(es)?;
            msg = "Remark saved".into();
        }
        _ => return Err("Unknown action".into()),
    }
    app.audit(&format!("recon.{action}"), &format!("line {id} {bucket} {}", s(body, "remark")))?;
    Ok(json!({"message": msg}))
}

// ------------------------------------------------------------------ reports

fn tx(v: &Value, k: &str) -> Cell {
    Cell::T(s(v, k))
}
fn mx(v: &Value, k: &str) -> Cell {
    Cell::M(i(v, k))
}

fn report(app: &App, id: &str) -> Result<Vec<Sheet>, String> {
    let c = app.c()?;
    let sh = |name: &str, title: &str, h: &[(&str, f64)], rows: Vec<Vec<Cell>>, totals: Vec<usize>| Sheet { name: name.into(), title: title.into(), headers: h.iter().map(|x| x.0.to_string()).collect(), widths: h.iter().map(|x| x.1).collect(), rows, totals };
    Ok(match id {
        "R1" => {
            let rows = qj(c, "SELECT doc_type, CASE WHEN gstin<>'' THEN 'B2B' ELSE 'B2C' END AS sec, rate, COUNT(*) n, SUM(taxable) taxable, SUM(igst) igst, SUM(cgst) cgst, SUM(sgst) sgst, SUM(cess) cess, SUM(total) total FROM doc WHERE kind='sales' GROUP BY 1,2,3 ORDER BY 2,1,3", &[])?;
            let list = qj(c, "SELECT gstin,party,doc_no,doc_date,doc_type,pos,rate,taxable,igst,cgst,sgst,cess,total,status FROM doc WHERE kind='sales' ORDER BY doc_date,doc_no", &[])?;
            vec![
                sh("Summary", "R1 GSTR-1 working: outward supplies by section, type and rate", &[("Section", 10.0), ("Type", 8.0), ("Rate", 8.0), ("Docs", 8.0), ("Taxable", 16.0), ("IGST", 14.0), ("CGST", 14.0), ("SGST", 14.0), ("Cess", 12.0), ("Invoice value", 16.0)], rows.iter().map(|r| vec![tx(r, "sec"), tx(r, "doc_type"), tx(r, "rate"), Cell::N(i(r, "n")), mx(r, "taxable"), mx(r, "igst"), mx(r, "cgst"), mx(r, "sgst"), mx(r, "cess"), mx(r, "total")]).collect(), vec![4, 5, 6, 7, 8, 9]),
                sh("Documents", "R1 GSTR-1 working: document list", &[("GSTIN", 18.0), ("Party", 28.0), ("Doc no", 14.0), ("Date", 11.0), ("Type", 6.0), ("POS", 5.0), ("Rate", 6.0), ("Taxable", 15.0), ("IGST", 13.0), ("CGST", 13.0), ("SGST", 13.0), ("Cess", 10.0), ("Value", 15.0), ("Posting status", 12.0)], list.iter().map(|r| vec![tx(r, "gstin"), tx(r, "party"), tx(r, "doc_no"), tx(r, "doc_date"), tx(r, "doc_type"), tx(r, "pos"), tx(r, "rate"), mx(r, "taxable"), mx(r, "igst"), mx(r, "cgst"), mx(r, "sgst"), mx(r, "cess"), mx(r, "total"), tx(r, "status")]).collect(), vec![7, 8, 9, 10, 11, 12]),
            ]
        }
        "R2" => {
            let sign = "CASE WHEN doc_type='CRN' THEN -1 ELSE 1 END";
            let q = |kind: &str, extra: &str| qj(c, &format!("SELECT COUNT(*) n, SUM({sign}*taxable) taxable, SUM({sign}*igst) igst, SUM({sign}*cgst) cgst, SUM({sign}*sgst) sgst, SUM({sign}*cess) cess FROM doc WHERE kind='{kind}' {extra}"), &[]).map(|mut v| v.pop().unwrap_or(Value::Null));
            let out = q("sales", "AND rcm=0")?;
            let itc2b = q("gstr2b", "AND itc_avl=1 AND rcm=0")?;
            let itc_na = q("gstr2b", "AND itc_avl=0")?;
            let rcm2b = q("gstr2b", "AND rcm=1")?;
            let books = q("purchase", "AND rcm=0")?;
            let row = |t: &str, d: &str, v: &Value| vec![Cell::T(t.into()), Cell::T(d.into()), Cell::N(i(v, "n")), mx(v, "taxable"), mx(v, "igst"), mx(v, "cgst"), mx(v, "sgst"), mx(v, "cess")];
            let diff = json!({"n": 0, "taxable": i(&itc2b,"taxable")-i(&books,"taxable"), "igst": i(&itc2b,"igst")-i(&books,"igst"), "cgst": i(&itc2b,"cgst")-i(&books,"cgst"), "sgst": i(&itc2b,"sgst")-i(&books,"sgst"), "cess": i(&itc2b,"cess")-i(&books,"cess")});
            vec![sh(
                "GSTR-3B",
                "R2 GSTR-3B working (from imported records; review before filing)",
                &[("Table", 10.0), ("Description", 52.0), ("Docs", 8.0), ("Taxable", 16.0), ("IGST", 14.0), ("CGST", 14.0), ("SGST", 14.0), ("Cess", 12.0)],
                vec![
                    row("3.1(a)", "Outward taxable supplies (sales register / GSTR-1, net of credit notes)", &out),
                    row("4A(3)", "Inward supplies liable to reverse charge, as per GSTR-2B", &rcm2b),
                    row("4A(5)", "All other ITC, as per GSTR-2B (ITC available)", &itc2b),
                    row("4B", "ITC not available as per GSTR-2B (for review)", &itc_na),
                    row("Books", "ITC as per purchase register", &books),
                    row("Diff", "GSTR-2B available less purchase register (see P3 / R3)", &diff),
                ],
                vec![],
            )]
        }
        "R3" => {
            let rows = qj(c, "SELECT bucket, COUNT(*) n, SUM(COALESCE(b.taxable,0)) bt, SUM(COALESCE(b.igst+b.cgst+b.sgst+b.cess,0)) bx, SUM(COALESCE(p.taxable,0)) pt, SUM(COALESCE(p.igst+p.cgst+p.sgst+p.cess,0)) px FROM recon r LEFT JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id GROUP BY bucket ORDER BY bucket", &[])?;
            let lines = qj(c, &format!("{RECON_SQL} ORDER BY r.bucket, r.id"), &[])?;
            vec![
                sh("Summary", "R3 GSTR-2B reconciliation summary", &[("Bucket", 16.0), ("Lines", 8.0), ("Books taxable", 16.0), ("Books tax", 15.0), ("2B taxable", 16.0), ("2B tax", 15.0)], rows.iter().map(|r| vec![tx(r, "bucket"), Cell::N(i(r, "n")), mx(r, "bt"), mx(r, "bx"), mx(r, "pt"), mx(r, "px")]).collect(), vec![2, 3, 4, 5]),
                sh("Lines", "R3 GSTR-2B reconciliation lines", &[("Bucket", 13.0), ("Pass", 20.0), ("Supplier GSTIN", 18.0), ("Supplier", 26.0), ("Books no", 14.0), ("Books date", 11.0), ("Books taxable", 15.0), ("Books tax", 13.0), ("2B no", 14.0), ("2B date", 11.0), ("2B taxable", 15.0), ("2B tax", 13.0), ("Diff tax", 12.0), ("State", 9.0), ("Flags / remark", 50.0)], lines.iter().map(|r| vec![tx(r, "bucket"), tx(r, "pass"), Cell::T(if s(r, "p_gstin").is_empty() { s(r, "b_gstin") } else { s(r, "p_gstin") }), Cell::T(if s(r, "p_party").is_empty() { s(r, "b_party") } else { s(r, "p_party") }), tx(r, "b_no"), tx(r, "b_date"), mx(r, "b_taxable"), mx(r, "b_tax"), tx(r, "p_no"), tx(r, "p_date"), mx(r, "p_taxable"), mx(r, "p_tax"), mx(r, "d_tax"), tx(r, "state"), Cell::T(format!("{} {}", s(r, "flags"), s(r, "remark")))]).collect(), vec![6, 7, 10, 11, 12]),
            ]
        }
        "R4" => {
            let rows = qj(c, "SELECT account, ledger, vtype, COUNT(*) n, SUM(debit) dr, SUM(credit) cr, SUM(basis LIKE 'Rule%') r, SUM(basis LIKE 'Memory%') m, SUM(basis='User') u, SUM(basis='Library') l, SUM(basis='Unmatched') x FROM bank GROUP BY 1,2,3 ORDER BY 1, dr+cr DESC", &[])?;
            vec![sh("By ledger", "R4 Bank classification by ledger", &[("Bank", 22.0), ("Ledger", 28.0), ("Voucher", 10.0), ("Rows", 7.0), ("Payments", 16.0), ("Receipts", 16.0), ("By rule", 9.0), ("By memory", 10.0), ("By user", 9.0), ("Library", 9.0), ("Unmatched", 10.0)], rows.iter().map(|r| vec![tx(r, "account"), tx(r, "ledger"), tx(r, "vtype"), Cell::N(i(r, "n")), mx(r, "dr"), mx(r, "cr"), Cell::N(i(r, "r")), Cell::N(i(r, "m")), Cell::N(i(r, "u")), Cell::N(i(r, "l")), Cell::N(i(r, "x"))]).collect(), vec![4, 5])]
        }
        "R5" => {
            let rows = qj(c, "SELECT id,ts,actor,source,ref_id,txn_date,amount,text,status,reply FROM query ORDER BY id", &[])?;
            vec![sh("Queries", "R5 Query register", &[("Q#", 6.0), ("Raised", 18.0), ("By", 12.0), ("From", 7.0), ("Ref", 7.0), ("Txn date", 11.0), ("Amount", 15.0), ("Query", 70.0), ("Status", 9.0), ("Client reply", 40.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "source"), Cell::N(i(r, "ref_id")), tx(r, "txn_date"), mx(r, "amount"), tx(r, "text"), tx(r, "status"), tx(r, "reply")]).collect(), vec![6])]
        }
        "R6" => {
            let rows = qj(c, "SELECT b.id,b.ts,b.actor,b.kind,COALESCE(b.account,'') account,b.file_name,b.sha256,b.rows_read,b.rows_skipped,COALESCE(b.notes,'') notes,
                (SELECT COUNT(*) FROM doc d WHERE d.batch_id=b.id AND d.status IN ('posted','confirmed_posted')) + (SELECT COUNT(*) FROM bank k WHERE k.batch_id=b.id AND k.status IN ('posted','confirmed_posted')) posted,
                (SELECT COUNT(*) FROM doc d WHERE d.batch_id=b.id AND d.status='exported') + (SELECT COUNT(*) FROM bank k WHERE k.batch_id=b.id AND k.status='exported') exported,
                (SELECT COALESCE(SUM(debit),0) FROM bank k WHERE k.batch_id=b.id) dr, (SELECT COALESCE(SUM(credit),0) FROM bank k WHERE k.batch_id=b.id) cr,
                (SELECT COALESCE(SUM(total),0) FROM doc d WHERE d.batch_id=b.id) val
                FROM import_batch b ORDER BY b.id", &[])?;
            vec![sh("Imports", "R6 Import register: every file brought into VoucherFlow", &[("Batch", 7.0), ("Imported at", 18.0), ("By", 12.0), ("Kind", 9.0), ("Bank account", 18.0), ("File", 34.0), ("SHA-256 of file", 66.0), ("Rows read", 9.0), ("Rows skipped", 9.0), ("Doc value", 16.0), ("Withdrawals", 16.0), ("Deposits", 16.0), ("Posted", 8.0), ("Exported", 9.0), ("Checks and notes", 60.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "kind"), tx(r, "account"), tx(r, "file_name"), tx(r, "sha256"), Cell::N(i(r, "rows_read")), Cell::N(i(r, "rows_skipped")), mx(r, "val"), mx(r, "dr"), mx(r, "cr"), Cell::N(i(r, "posted")), Cell::N(i(r, "exported")), tx(r, "notes")]).collect(), vec![9, 10, 11])]
        }
        "R7" => {
            let rows = qj(c, "SELECT * FROM posting ORDER BY id", &[])?;
            vec![sh("Postings", "R7 Posting register: every attempt to post or export, with Tally's answer", &[("Post#", 7.0), ("When", 18.0), ("By", 12.0), ("Target", 7.0), ("Record", 10.0), ("Voucher", 11.0), ("Ref / doc no", 16.0), ("Party / ledger", 26.0), ("Amount", 15.0), ("Status", 11.0), ("Created", 8.0), ("Altered", 8.0), ("Errors", 7.0), ("Tally answer / reason", 60.0), ("File", 40.0), ("Idempotency key", 66.0), ("Voucher XML SHA-256", 66.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "target"), Cell::T(format!("{} #{}", s(r, "rec_table"), i(r, "rec_id"))), tx(r, "voucher_type"), tx(r, "voucher_no"), tx(r, "party"), mx(r, "amount"), tx(r, "status"), Cell::N(i(r, "created")), Cell::N(i(r, "altered")), Cell::N(i(r, "errors")), tx(r, "response"), tx(r, "file"), tx(r, "idem_key"), tx(r, "xml_sha256")]).collect(), vec![8])]
        }
        "R8" => {
            let per = qj(c, "SELECT b.id, b.kind, b.file_name, b.rows_read,
                SUM(x.status IN ('posted','confirmed_posted')) posted, SUM(x.status='exported') exported, SUM(x.status='rejected') rejected, SUM(x.status='blocked') blocked, SUM(x.status='unknown') unknown, SUM(x.status IN ('imported','confirmed_not_posted')) pending, COUNT(x.id) n, SUM(x.amt) amt, SUM(CASE WHEN x.status IN ('posted','confirmed_posted','exported') THEN x.amt ELSE 0 END) done_amt
                FROM import_batch b LEFT JOIN (SELECT id,batch_id,status,total amt FROM doc WHERE kind<>'gstr2b' UNION ALL SELECT id,batch_id,status,debit+credit amt FROM bank) x ON x.batch_id=b.id
                WHERE b.kind<>'gstr2b' GROUP BY b.id ORDER BY b.id", &[])?;
            let open = qj(c, "SELECT 'doc' t, d.id, d.batch_id, d.kind, d.doc_date dt, d.party who, d.doc_no ref, d.total amt, d.status, COALESCE((SELECT response FROM posting p WHERE p.rec_table='doc' AND p.rec_id=d.id ORDER BY p.id DESC LIMIT 1),'Never attempted') why FROM doc d WHERE d.kind<>'gstr2b' AND d.status NOT IN ('posted','confirmed_posted','exported')
                UNION ALL SELECT 'bank', k.id, k.batch_id, 'bank', k.txn_date, k.ledger, k.narr, k.debit+k.credit, k.status, COALESCE((SELECT response FROM posting p WHERE p.rec_table='bank' AND p.rec_id=k.id ORDER BY p.id DESC LIMIT 1),'Never attempted') FROM bank k WHERE k.status NOT IN ('posted','confirmed_posted','exported') ORDER BY 3,5", &[])?;
            vec![
                sh("Completeness", "R8 Completeness statement: imported vs posted, by batch", &[("Batch", 7.0), ("Kind", 9.0), ("File", 34.0), ("Records", 9.0), ("Posted to Tally", 10.0), ("Exported to file", 10.0), ("Rejected by Tally", 10.0), ("Blocked by checks", 10.0), ("Unknown", 9.0), ("Not attempted", 10.0), ("Value imported", 16.0), ("Value posted or exported", 18.0)], per.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "kind"), tx(r, "file_name"), Cell::N(i(r, "n")), Cell::N(i(r, "posted")), Cell::N(i(r, "exported")), Cell::N(i(r, "rejected")), Cell::N(i(r, "blocked")), Cell::N(i(r, "unknown")), Cell::N(i(r, "pending")), mx(r, "amt"), mx(r, "done_amt")]).collect(), vec![10, 11]),
                sh("Not posted", "R8 Records imported but not in Tally (or not exported)", &[("Record", 10.0), ("Batch", 7.0), ("Kind", 9.0), ("Date", 11.0), ("Party / ledger", 28.0), ("Ref / narration", 40.0), ("Amount", 15.0), ("Status", 11.0), ("Last answer / reason", 70.0)], open.iter().map(|r| vec![Cell::T(format!("{} #{}", s(r, "t"), i(r, "id"))), Cell::N(i(r, "batch_id")), tx(r, "kind"), tx(r, "dt"), tx(r, "who"), tx(r, "ref"), mx(r, "amt"), tx(r, "status"), tx(r, "why")]).collect(), vec![6]),
            ]
        }
        "R9" => {
            let rows = qj(c, "SELECT id,ts,actor,action,detail,hash FROM audit ORDER BY id", &[])?;
            vec![sh("Audit trail", "R9 Audit trail (hash-chained)", &[("#", 7.0), ("When", 18.0), ("By", 12.0), ("Action", 18.0), ("Detail", 90.0), ("Hash", 66.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "action"), tx(r, "detail"), tx(r, "hash")]).collect(), vec![])]
        }
        _ => return Err("Unknown report".into()),
    })
}

fn report_meta(app: &App) -> Result<Vec<(&'static str, String)>, String> {
    let c = app.c()?;
    let (ok, n, bad) = db::verify_chain(c).map_err(es)?;
    let head: String = c.query_row("SELECT hash FROM audit ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional().map_err(es)?.unwrap_or_default();
    Ok(vec![
        ("Client", db::meta_get(c, "client_name")),
        ("GSTIN", db::meta_get(c, "client_gstin")),
        ("Financial year", db::meta_get(c, "fy")),
        ("Workspace", app.file.clone()),
        ("Generated by", app.actor.clone()),
        ("Generated at", db::now()),
        ("Audit chain", if ok { format!("intact, {n} entries, head {}", &head.get(..16).unwrap_or("")) } else { format!("BROKEN at entry {}", bad.unwrap_or(0)) }),
    ])
}

fn report_json(sheets: &[Sheet]) -> Value {
    json!(sheets
        .iter()
        .map(|s| {
            let mut sums = vec![0i64; s.headers.len()];
            let rows: Vec<Vec<Value>> = s
                .rows
                .iter()
                .map(|r| {
                    r.iter()
                        .enumerate()
                        .map(|(i, c)| match c {
                            Cell::T(t) => json!(t),
                            Cell::M(p) => {
                                sums[i] += p;
                                json!({"m": p})
                            }
                            Cell::N(n) => json!({"n": n}),
                        })
                        .collect()
                })
                .collect();
            json!({"name": s.name, "title": s.title, "headers": s.headers, "rows": rows, "totals": s.totals.iter().map(|i| json!([i, sums[*i]])).collect::<Vec<_>>()})
        })
        .collect::<Vec<_>>())
}

// ------------------------------------------------------------------ AI corner: redaction preview

fn redact(c: &Connection, text: &str) -> Value {
    let mut out = text.to_string();
    let mut counts: Vec<(String, usize)> = vec![];
    let mut sub = |out: &mut String, re: &str, label: &str| {
        let r = regex::Regex::new(re).unwrap();
        let mut n = 0;
        let mut map: HashMap<String, usize> = HashMap::new();
        *out = r
            .replace_all(out, |caps: &regex::Captures| {
                let k = caps[0].to_string();
                let len = map.len();
                let idx = *map.entry(k).or_insert_with(|| {
                    n += 1;
                    len + 1
                });
                format!("[{label}-{idx}]")
            })
            .to_string();
        counts.push((label.to_string(), map.len()));
    };
    sub(&mut out, r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "EMAIL");
    sub(&mut out, r"\b[A-Za-z0-9.\-_]{2,}@[A-Za-z]{2,}\b", "UPI");
    sub(&mut out, r"\b\d{2}[A-Z]{5}\d{4}[A-Z][1-9A-Z]Z[0-9A-Z]\b", "GSTIN");
    sub(&mut out, r"\b[A-Z]{5}\d{4}[A-Z]\b", "PAN");
    sub(&mut out, r"\b[A-Z]{4}0[A-Z0-9]{6}\b", "IFSC");
    sub(&mut out, r"(\+91[\s-]?)?\b[6-9]\d{9}\b", "PHONE");
    sub(&mut out, r"\b\d{9,18}\b", "ACCT");
    // party names known to this workspace
    let names: Vec<String> = c
        .prepare("SELECT DISTINCT party FROM doc WHERE length(party)>=4 UNION SELECT DISTINCT ledger FROM bank WHERE ledger NOT IN ('Suspense','Cash') AND length(ledger)>=4")
        .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).and_then(|m| m.collect()))
        .unwrap_or_default();
    let mut n = 0;
    let up = out.to_uppercase();
    let mut hits: Vec<String> = names.into_iter().filter(|nm| up.contains(&nm.to_uppercase())).collect();
    hits.sort_by_key(|x| std::cmp::Reverse(x.len()));
    for nm in hits {
        n += 1;
        let re = regex::Regex::new(&format!("(?i){}", regex::escape(&nm))).unwrap();
        out = re.replace_all(&out, format!("[PARTY-{n}]").as_str()).to_string();
    }
    counts.push(("PARTY".into(), n));
    json!({"masked": out, "counts": counts.into_iter().filter(|x| x.1 > 0).collect::<Vec<_>>()})
}

// ------------------------------------------------------------------ routing

fn state(app: &App) -> Result<Value, String> {
    let mut clients = vec![];
    if let Ok(rd) = std::fs::read_dir(app.clients_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".vfw") {
                let meta = Connection::open_with_flags(e.path(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok().map(|c| (db::meta_get(&c, "client_name"), db::meta_get(&c, "client_gstin"), db::meta_get(&c, "fy")));
                let (name, gstin, fy) = meta.unwrap_or_default();
                let modified = e.metadata().ok().and_then(|m| m.modified().ok()).map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
                clients.push(json!({"file": n, "name": name, "gstin": gstin, "fy": fy, "modified": modified}));
            }
        }
    }
    clients.sort_by(|a, b| s(a, "name").cmp(&s(b, "name")));
    let mut out = json!({"user": app.actor, "version": VERSION, "data_dir": app.dir.to_string_lossy(), "clients": clients, "file": app.file});
    if let Some(c) = &app.conn {
        let mut meta = serde_json::Map::new();
        for (k, _) in db::META_DEFAULTS {
            meta.insert(k.to_string(), json!(db::meta_get(c, k)));
        }
        meta.insert("library_rules".into(), json!(db::meta_get(c, "library_rules")));
        let tl: Value = serde_json::from_str(&db::meta_get(c, "tally_ledgers")).unwrap_or(json!({}));
        meta.insert("tally_ledgers_ts".into(), tl.get("ts").cloned().unwrap_or(json!("")));
        meta.insert("tally_ledgers_n".into(), json!(tl.get("names").and_then(|a| a.as_array()).map(|a| a.len()).unwrap_or(0)));
        let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        let (ok, entries, _) = db::verify_chain(c).unwrap_or((false, 0, None));
        out["meta"] = Value::Object(meta);
        out["counts"] = json!({
            "C2": n("SELECT COUNT(*) FROM import_batch"),
            "P1": n("SELECT COUNT(*) FROM doc WHERE kind='sales' AND status NOT IN ('posted','exported','confirmed_posted')"),
            "P2": n("SELECT COUNT(*) FROM doc WHERE kind='purchase' AND status NOT IN ('posted','exported','confirmed_posted')"),
            "P3": n("SELECT COUNT(*) FROM recon WHERE bucket<>'MATCHED' AND state='open'"),
            "P4": n("SELECT COUNT(*) FROM doc WHERE kind='sales'"),
            "B1": n("SELECT COUNT(*) FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted')"),
            "B2": n("SELECT COUNT(*) FROM bank WHERE ledger='Suspense' AND status NOT IN ('posted','exported')"),
            "B3": n("SELECT COUNT(*) FROM bank WHERE flag<>''"),
            "Q1": n("SELECT COUNT(*) FROM query WHERE status='open'"),
            "L1": n("SELECT COUNT(*) FROM rule WHERE active=1"),
            "L2": n("SELECT COUNT(*) FROM proposal WHERE status='open'"),
            "R7": n("SELECT COUNT(*) FROM posting"),
            "R8": n("SELECT (SELECT COUNT(*) FROM doc WHERE kind<>'gstr2b' AND status NOT IN ('posted','exported','confirmed_posted'))+(SELECT COUNT(*) FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted'))"),
            "unknown": n("SELECT COUNT(*) FROM posting WHERE status='unknown'"),
        });
        out["chain"] = json!({"ok": ok, "entries": entries});
    }
    Ok(out)
}

const SETTABLE: &[&str] = &["client_name", "client_gstin", "fy", "tally_host", "tally_port", "tally_company", "led_sales", "led_purchase", "led_out_igst", "led_out_cgst", "led_out_sgst", "led_in_igst", "led_in_cgst", "led_in_sgst", "led_cess", "led_roundoff", "tol_value", "tol_days", "ai_mode", "ai_provider", "ai_model", "ai_endpoint", "accent", "theme", "library_rules"];

fn route(app: &mut App, method: &str, path: &str, q: &HashMap<String, String>, body: &[u8]) -> Result<Out, String> {
    let bj = || -> Result<Value, String> {
        if body.is_empty() {
            Ok(json!({}))
        } else {
            serde_json::from_slice(body).map_err(|e| format!("Bad request body: {e}"))
        }
    };
    let ok = |v: Value| Ok(Out::J(v));
    match (method, path) {
        ("GET", "/api/ping") => ok(json!({"ok": true})),
        ("GET", "/api/state") => ok(state(app)?),
        ("POST", "/api/client/create") => {
            let b = bj()?;
            let name = s(&b, "name").trim().to_string();
            if name.len() < 2 {
                return Err("Give the client's name".into());
            }
            let gstin = s(&b, "gstin").trim().to_uppercase();
            if !gstin.is_empty() && !parse::gstin_ok(&gstin) {
                return Err(format!("GSTIN {gstin} fails the check digit"));
            }
            std::fs::create_dir_all(app.clients_dir()).map_err(es)?;
            let mut file = format!("{}_{}.vfw", slug(&name), s(&b, "fy").replace('-', ""));
            let mut k = 2;
            while app.clients_dir().join(&file).exists() {
                file = format!("{}_{}_{k}.vfw", slug(&name), s(&b, "fy").replace('-', ""));
                k += 1;
            }
            let c = db::open(&app.clients_dir().join(&file)).map_err(es)?;
            db::ensure_meta(&c).map_err(es)?;
            db::meta_set(&c, "client_name", &name).map_err(es)?;
            db::meta_set(&c, "client_gstin", &gstin).map_err(es)?;
            if !s(&b, "fy").is_empty() {
                db::meta_set(&c, "fy", &s(&b, "fy")).map_err(es)?;
            }
            db::audit(&c, &app.actor, "workspace.create", &format!("{file} {name} {gstin}")).map_err(es)?;
            drop(c);
            app.open(&file)?;
            ok(json!({"file": file}))
        }
        ("POST", "/api/client/open") => {
            let b = bj()?;
            app.open(&s(&b, "file"))?;
            ok(json!({"file": app.file}))
        }
        ("POST", "/api/settings") => {
            let b = bj()?;
            let obj = b.as_object().ok_or("Expected an object")?;
            let mut changed = vec![];
            for (k, v) in obj {
                if !SETTABLE.contains(&k.as_str()) {
                    return Err(format!("{k} cannot be set here"));
                }
                let val = match v {
                    Value::String(x) => x.trim().to_string(),
                    other => other.to_string(),
                };
                if k == "client_gstin" && !val.is_empty() && !parse::gstin_ok(&val.to_uppercase()) {
                    return Err(format!("GSTIN {val} fails the check digit"));
                }
                if k == "tally_port" && val.parse::<u16>().is_err() {
                    return Err("Port must be a number".into());
                }
                if db::meta_get(app.c()?, k) != val {
                    db::meta_set(app.c()?, k, &val).map_err(es)?;
                    changed.push(format!("{k}={val}"));
                }
            }
            if !changed.is_empty() {
                app.audit("settings", &changed.join(", "))?;
            }
            if obj.contains_key("library_rules") {
                reclassify(app)?;
            }
            ok(json!({"changed": changed}))
        }
        ("POST", "/api/import") => ok(import(app, q, body)?),
        ("GET", "/api/batches") => ok(json!(qj(app.c()?, "SELECT * FROM import_batch ORDER BY id DESC", &[])?)),
        ("GET", "/api/docs") => {
            let kind = q.get("kind").cloned().unwrap_or_default();
            let rows = qj(app.c()?, "SELECT d.*, b.file_name, (SELECT p.status||' · '||p.ts||' · #'||p.id FROM posting p WHERE p.rec_table='doc' AND p.rec_id=d.id ORDER BY p.id DESC LIMIT 1) AS last_post, (SELECT p.response FROM posting p WHERE p.rec_table='doc' AND p.rec_id=d.id ORDER BY p.id DESC LIMIT 1) AS last_resp FROM doc d JOIN import_batch b ON b.id=d.batch_id WHERE d.kind=?1 ORDER BY d.doc_date, d.id", &[&kind])?;
            ok(json!(rows))
        }
        ("POST", "/api/doc/set") => {
            let b = bj()?;
            let field = s(&b, "field");
            if !["ledger", "party"].contains(&field.as_str()) {
                return Err("Only ledger and party can be edited".into());
            }
            let val = s(&b, "value").trim().to_string();
            let mut n = 0;
            for id in ids(&b) {
                n += app.c()?.execute(&format!("UPDATE doc SET {field}=?1 WHERE id=?2 AND status NOT IN ('posted','exported','confirmed_posted','unknown')"), params![val, id]).map_err(es)?;
            }
            app.audit("doc.edit", &format!("{field}={val} on {n} record(s) {:?}", ids(&b)))?;
            ok(json!({"updated": n}))
        }
        ("POST", "/api/check") => {
            let b = bj()?;
            let id = i(&b, "id");
            let bt = build(app, &s(&b, "table"), id)?;
            ok(json!({"errors": bt.errors, "warnings": bt.warnings, "xml": bt.v.as_ref().map(|v| v.to_xml()), "legs": bt.v.as_ref().map(|v| v.legs.iter().map(|l| json!({"ledger": l.ledger, "dr": l.dr})).collect::<Vec<_>>()), "idem": bt.idem}))
        }
        ("GET", "/api/bank") => {
            let c = app.c()?;
            let accounts = qj(c, "SELECT account, COUNT(*) n, MIN(txn_date) f, MAX(txn_date) t FROM bank GROUP BY account ORDER BY account", &[])?;
            let acc = q.get("account").cloned().or_else(|| accounts.first().map(|a| s(a, "account"))).unwrap_or_default();
            let rows = qj(c, "SELECT k.*, b.file_name, b.sha256, b.ts AS imported, (SELECT p.status||' · '||p.ts||' · #'||p.id FROM posting p WHERE p.rec_table='bank' AND p.rec_id=k.id ORDER BY p.id DESC LIMIT 1) AS last_post FROM bank k JOIN import_batch b ON b.id=k.batch_id WHERE k.account=?1 ORDER BY k.txn_date, k.batch_id, k.src_row", &[&acc])?;
            ok(json!({"accounts": accounts, "account": acc, "rows": rows}))
        }
        ("POST", "/api/bank/set") => {
            let b = bj()?;
            let ledger = s(&b, "ledger").trim().to_string();
            let vtype = s(&b, "vtype");
            if ledger.is_empty() {
                return Err("Choose a ledger".into());
            }
            if !["Payment", "Receipt", "Contra", "Journal"].contains(&vtype.as_str()) {
                return Err("Voucher type must be Payment, Receipt, Contra or Journal".into());
            }
            let c = app.c()?;
            let mut n = 0;
            for id in ids(&b) {
                let Some((narr, debit, from, st)): Option<(String, i64, String, String)> = c.query_row("SELECT narr,debit,ledger,status FROM bank WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().map_err(es)? else { continue };
                if ["posted", "exported", "confirmed_posted", "unknown"].contains(&st.as_str()) {
                    continue;
                }
                if vtype == "Payment" && debit == 0 || vtype == "Receipt" && debit > 0 {
                    continue;
                }
                let dir = if debit > 0 { "Dr" } else { "Cr" };
                c.execute("INSERT INTO correction(ts,actor,bank_id,key,from_ledger,to_ledger,vtype,direction) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![db::now(), app.actor, id, classify::memory_key(&narr), from, ledger, vtype, dir]).map_err(es)?;
                c.execute("UPDATE bank SET ledger=?1, vtype=?2, basis='User', rule_id=NULL WHERE id=?3", params![ledger, vtype, id]).map_err(es)?;
                n += 1;
            }
            let proposals = learn(c)?;
            app.audit("bank.classify", &format!("{n} row(s) -> {ledger} ({vtype}) {:?}", ids(&b)))?;
            ok(json!({"updated": n, "new_proposals": proposals}))
        }
        ("POST", "/api/bank/reclassify") => {
            let n = reclassify(app)?;
            app.audit("bank.reclassify", &format!("{n} row(s) changed"))?;
            ok(json!({"changed": n}))
        }
        ("GET", "/api/suspense") => {
            let c = app.c()?;
            let rows = qj(c, "SELECT id,account,txn_date,narr,debit,credit FROM bank WHERE ledger='Suspense' AND status NOT IN ('posted','exported','confirmed_posted','unknown') ORDER BY txn_date", &[])?;
            let mut groups: Vec<(String, String, Vec<Value>)> = vec![];
            for r in rows {
                let k = classify::memory_key(&s(&r, "narr"));
                let dir = if i(&r, "debit") > 0 { "Dr" } else { "Cr" };
                if let Some(g) = groups.iter_mut().find(|g| g.0 == k && g.1 == dir) {
                    g.2.push(r);
                } else {
                    groups.push((k, dir.to_string(), vec![r]));
                }
            }
            groups.sort_by_key(|g| std::cmp::Reverse(g.2.iter().map(|r| i(r, "debit") + i(r, "credit")).sum::<i64>()));
            ok(json!(groups.into_iter().map(|g| json!({"key": if g.0.is_empty() {"(no words)".to_string()} else {g.0}, "dir": g.1, "rows": g.2})).collect::<Vec<_>>()))
        }
        ("GET", "/api/rules") => {
            let c = app.c()?;
            ok(json!({
                "rules": qj(c, "SELECT r.*, (SELECT COUNT(*) FROM bank b WHERE b.rule_id=r.id) hits FROM rule r ORDER BY r.active DESC, r.priority, r.id", &[])?,
                "proposals": qj(c, "SELECT * FROM proposal ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, support DESC", &[])?,
                "library": classify::LIBRARY.iter().map(|(p,l,v,d)| json!({"pattern": p, "ledger": l, "vtype": v, "direction": d})).collect::<Vec<_>>(),
                "library_on": db::meta_get(c, "library_rules") == "on",
            }))
        }
        ("POST", "/api/rule/test") => {
            let b = bj()?;
            let c = app.c()?;
            let pat = s(&b, "pattern");
            let dir = s(&b, "direction");
            let rows = qj(c, "SELECT id,txn_date,narr,debit,credit,ledger FROM bank", &[])?;
            let hits: Vec<&Value> = rows.iter().filter(|r| classify::direction_ok(&dir, i(r, "debit") > 0) && classify::matches(&pat, &classify::clean(&s(r, "narr")))).collect();
            let disagree = hits.iter().filter(|r| s(r, "ledger") != s(&b, "ledger") && s(r, "ledger") != "Suspense").count();
            ok(json!({"hits": hits.len(), "disagree": disagree, "sample": hits.iter().take(8).collect::<Vec<_>>()}))
        }
        ("POST", "/api/rule/save") => {
            let b = bj()?;
            let c = app.c()?;
            let (pat, led, vt, dir) = (s(&b, "pattern").trim().to_string(), s(&b, "ledger").trim().to_string(), s(&b, "vtype"), s(&b, "direction"));
            if pat.len() < 2 || led.is_empty() {
                return Err("A rule needs a keyword and a ledger".into());
            }
            let pr = if i(&b, "priority") > 0 { i(&b, "priority") } else { 100 };
            if i(&b, "id") > 0 {
                c.execute("UPDATE rule SET pattern=?1,ledger=?2,vtype=?3,direction=?4,priority=?5 WHERE id=?6", params![pat, led, vt, dir, pr, i(&b, "id")]).map_err(es)?;
            } else {
                c.execute("INSERT INTO rule(pattern,ledger,vtype,direction,priority,origin,created) VALUES(?1,?2,?3,?4,?5,'user',?6)", params![pat, led, vt, dir, pr, db::now()]).map_err(es)?;
            }
            app.audit("rule.save", &format!("{pat} -> {led} {vt} {dir} p{pr}"))?;
            let n = reclassify(app)?;
            ok(json!({"reclassified": n}))
        }
        ("POST", "/api/rule/toggle") => {
            let b = bj()?;
            app.c()?.execute("UPDATE rule SET active=1-active WHERE id=?1", [i(&b, "id")]).map_err(es)?;
            app.audit("rule.toggle", &format!("rule {}", i(&b, "id")))?;
            let n = reclassify(app)?;
            ok(json!({"reclassified": n}))
        }
        ("POST", "/api/proposal/decide") => {
            let b = bj()?;
            let c = app.c()?;
            let id = i(&b, "id");
            let act = s(&b, "action");
            let p = qj(c, "SELECT * FROM proposal WHERE id=?1", &[&id])?.pop().ok_or("Proposal not found")?;
            match act.as_str() {
                "accept" => {
                    c.execute("UPDATE proposal SET status='accepted' WHERE id=?1", [id]).map_err(es)?;
                }
                "reject" => {
                    c.execute("UPDATE proposal SET status='rejected' WHERE id=?1", [id]).map_err(es)?;
                }
                "rule" => {
                    let key = s(&p, "key");
                    let pat = key.split('|').next().unwrap_or("");
                    c.execute("INSERT INTO rule(pattern,ledger,vtype,direction,priority,origin,created) VALUES(?1,?2,?3,?4,50,'learned',?5)", params![pat, s(&p, "ledger"), s(&p, "vtype"), s(&p, "direction"), db::now()]).map_err(es)?;
                    c.execute("UPDATE proposal SET status='promoted' WHERE id=?1", [id]).map_err(es)?;
                }
                _ => return Err("Unknown action".into()),
            }
            app.audit(&format!("proposal.{act}"), &format!("{} -> {} ({} support, {} overrides)", s(&p, "key"), s(&p, "ledger"), i(&p, "support"), i(&p, "overrides")))?;
            let n = reclassify(app)?;
            ok(json!({"reclassified": n}))
        }
        ("POST", "/api/recon/run") => ok(recon_run(app)?),
        ("GET", "/api/recon") => {
            let c = app.c()?;
            ok(json!({"lines": qj(c, &format!("{RECON_SQL} ORDER BY CASE r.bucket WHEN 'VALUE_DIFF' THEN 0 WHEN 'PROPOSED' THEN 1 WHEN 'AMBIGUOUS' THEN 2 WHEN 'ONLY_2B' THEN 3 WHEN 'ONLY_BOOKS' THEN 4 WHEN 'NOT_CAPTURED' THEN 5 ELSE 6 END, COALESCE(b.doc_date,p.doc_date)"), &[])?,
                "run_ts": c.query_row("SELECT MAX(run_ts) FROM recon", [], |r| r.get::<_, Option<String>>(0)).map_err(es)?,
                "books": c.query_row("SELECT COUNT(*) FROM doc WHERE kind='purchase'", [], |r| r.get::<_, i64>(0)).map_err(es)?,
                "portal": c.query_row("SELECT COUNT(*) FROM doc WHERE kind='gstr2b'", [], |r| r.get::<_, i64>(0)).map_err(es)?}))
        }
        ("POST", "/api/recon/decide") => ok(recon_decide(app, &bj()?)?),
        ("POST", "/api/post") => ok(post(app, &bj()?)?),
        ("POST", "/api/posting/resolve") => {
            let b = bj()?;
            let c = app.c()?;
            let id = i(&b, "id");
            let st = match s(&b, "result").as_str() {
                "posted" => "confirmed_posted",
                "not_posted" => "confirmed_not_posted",
                _ => return Err("result must be posted or not_posted".into()),
            };
            let note = s(&b, "note");
            if note.trim().len() < 5 {
                return Err("Say how you checked (for example: 'Seen in Day Book, voucher 214')".into());
            }
            let (t, rid): (String, i64) = c.query_row("SELECT rec_table, rec_id FROM posting WHERE id=?1 AND status='unknown'", [id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "Only a posting with an unknown result can be resolved".to_string())?;
            c.execute("UPDATE posting SET status=?1, response=response||' | resolved by '||?2||' on '||?3||': '||?4 WHERE id=?5", params![st, app.actor, db::now(), note, id]).map_err(es)?;
            c.execute(&format!("UPDATE {t} SET status=?1 WHERE id=?2"), params![st, rid]).map_err(es)?;
            app.audit("post.resolve", &format!("posting {id} {st}: {note}"))?;
            ok(json!({"status": st}))
        }
        ("GET", "/api/postings") => ok(json!(qj(app.c()?, "SELECT * FROM posting ORDER BY id DESC LIMIT 2000", &[])?)),
        ("POST", "/api/tally/test") => {
            let c = app.c()?;
            let (h, p) = (db::meta_get(c, "tally_host"), db::meta_get(c, "tally_port"));
            match tally::companies(&h, &p) {
                Ok(v) => {
                    app.audit("tally.test", &format!("{h}:{p} ok, {} companies", v.len()))?;
                    ok(json!({"ok": true, "companies": v}))
                }
                Err(e) => ok(json!({"ok": false, "message": format!("TallyPrime did not answer at {h}:{p}. Open TallyPrime, load the company, and enable the HTTP server: F1 Help > Settings > Connectivity > Client/Server configuration, TallyPrime acts as Server or Both, port {p}. ({})", e.trim_start_matches("CONNECT: "))})),
            }
        }
        ("POST", "/api/tally/ledgers") => {
            let c = app.c()?;
            let (h, p) = (db::meta_get(c, "tally_host"), db::meta_get(c, "tally_port"));
            let list = tally::ledgers(&h, &p, &app.company()).map_err(|e| format!("Could not fetch ledgers: {}", e.trim_start_matches("CONNECT: ")))?;
            let v = json!({"ts": db::now(), "names": list.iter().map(|x| &x.0).collect::<Vec<_>>(), "parents": list.iter().map(|x| &x.1).collect::<Vec<_>>()});
            db::meta_set(c, "tally_ledgers", &v.to_string()).map_err(es)?;
            app.audit("tally.ledgers", &format!("{} ledgers fetched from {}", list.len(), app.company()))?;
            ok(json!({"n": list.len()}))
        }
        ("POST", "/api/tally/clear_ledgers") => {
            db::meta_set(app.c()?, "tally_ledgers", "").map_err(es)?;
            app.audit("tally.ledgers", "cached ledger list cleared")?;
            ok(json!({}))
        }
        ("GET", "/api/ledgers") => {
            let c = app.c()?;
            let v: Value = serde_json::from_str(&db::meta_get(c, "tally_ledgers")).unwrap_or(json!({}));
            let used = qj(c, "SELECT ledger AS name, COUNT(*) n FROM (SELECT ledger FROM doc UNION ALL SELECT party FROM doc WHERE kind<>'gstr2b' UNION ALL SELECT ledger FROM bank UNION ALL SELECT account FROM bank) WHERE ledger<>'' GROUP BY ledger ORDER BY ledger", &[])?;
            ok(json!({"tally": v, "used": used}))
        }
        ("POST", "/api/tally/create_ledgers") => {
            let b = bj()?;
            let c = app.c()?;
            let parent = s(&b, "parent");
            let names: Vec<String> = b.get("names").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            if names.is_empty() || parent.is_empty() {
                return Err("Give ledger names and a parent group".into());
            }
            let inner: String = names.iter().map(|n| {
                let g = c.query_row("SELECT gstin FROM doc WHERE party=?1 AND gstin<>'' LIMIT 1", [n], |r| r.get::<_, String>(0)).unwrap_or_default();
                tally::ledger_master_xml(n, &parent, &g)
            }).collect();
            let env = tally::envelope_vouchers(&app.company(), &inner);
            let (h, p) = (db::meta_get(c, "tally_host"), db::meta_get(c, "tally_port"));
            let r = tally::post_raw(&h, &p, &env, 30).map_err(|e| format!("Tally did not answer: {}", e.trim_start_matches("CONNECT: ")))?;
            let pr = tally::parse_resp(&r);
            app.audit("tally.create_ledgers", &format!("{} under {parent}: created {} errors {} {}", names.join(", "), pr.created, pr.errors, pr.line_error))?;
            ok(json!({"created": pr.created, "errors": pr.errors, "message": pr.line_error}))
        }
        ("GET", "/api/queries") => ok(json!(qj(app.c()?, "SELECT * FROM query ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, id", &[])?)),
        ("POST", "/api/query/add") => {
            let b = bj()?;
            let t = s(&b, "text");
            if t.trim().len() < 5 {
                return Err("Write the query".into());
            }
            app.c()?.execute("INSERT INTO query(ts,actor,source,ref_id,txn_date,amount,text) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![db::now(), app.actor, s(&b, "source"), i(&b, "ref_id"), s(&b, "txn_date"), i(&b, "amount"), t]).map_err(es)?;
            app.audit("query.add", &format!("{} {} {}", s(&b, "source"), i(&b, "ref_id"), t.chars().take(80).collect::<String>()))?;
            ok(json!({}))
        }
        ("POST", "/api/query/set") => {
            let b = bj()?;
            let st = s(&b, "status");
            if !["open", "answered", "closed"].contains(&st.as_str()) {
                return Err("Status must be open, answered or closed".into());
            }
            app.c()?.execute("UPDATE query SET status=?1, reply=?2 WHERE id=?3", params![st, s(&b, "reply"), i(&b, "id")]).map_err(es)?;
            app.audit("query.set", &format!("Q{} {st}", i(&b, "id")))?;
            ok(json!({}))
        }
        ("GET", "/api/report") => {
            let id = q.get("id").cloned().unwrap_or_default();
            let fmt = q.get("fmt").cloned().unwrap_or_else(|| "json".into());
            let sheets = report(app, &id)?;
            match fmt.as_str() {
                "xlsx" => {
                    let meta = report_meta(app)?;
                    let bytes = report::xlsx(&meta, &sheets)?;
                    let fname = format!("{}_{}_{}.xlsx", id, slug(&app.meta("client_name")), chrono::Local::now().format("%Y%m%d_%H%M"));
                    app.audit("report.export", &format!("{fname} sha256 {}", db::sha256_hex(&bytes)))?;
                    Ok(Out::File("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", fname, bytes))
                }
                _ => ok(json!({"meta": report_meta(app)?.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "sheets": report_json(&sheets)})),
            }
        }
        ("GET", "/api/audit/verify") => {
            let (okk, n, bad) = db::verify_chain(app.c()?).map_err(es)?;
            ok(json!({"ok": okk, "entries": n, "broken_at": bad}))
        }
        ("POST", "/api/ai/preview") => {
            let b = bj()?;
            ok(redact(app.c()?, &s(&b, "text")))
        }
        ("POST", "/api/open_outbox") => {
            let d = app.outbox()?;
            #[cfg(windows)]
            {
                std::process::Command::new("explorer").arg(&d).spawn().ok();
            }
            ok(json!({"path": d.to_string_lossy()}))
        }
        ("POST", "/api/demo") => ok(demo(app)?),
        ("POST", "/api/quit") => {
            if app.conn.is_some() {
                app.audit("session.end", "user closed VoucherFlow")?;
            }
            std::fs::remove_file(app.dir.join("instance.json")).ok();
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                std::process::exit(0);
            });
            ok(json!({}))
        }
        _ => Err(format!("No route {method} {path}")),
    }
}

// ------------------------------------------------------------------ demo workspace

const S_SALES: &[u8] = include_bytes!("../samples/sales_register_apr26.csv");
const S_PURCH: &[u8] = include_bytes!("../samples/purchase_register_apr26.csv");
const S_2B: &[u8] = include_bytes!("../samples/gstr2b_042026.json");
const S_BANK: &[u8] = include_bytes!("../samples/bank_hdfc_apr26.csv");

fn demo(app: &mut App) -> Result<Value, String> {
    std::fs::create_dir_all(app.clients_dir()).map_err(es)?;
    let mut file = "demo_kaveri_spinning_mills_202627.vfw".to_string();
    let mut k = 2;
    while app.clients_dir().join(&file).exists() {
        file = format!("demo_kaveri_spinning_mills_202627_{k}.vfw");
        k += 1;
    }
    let c = db::open(&app.clients_dir().join(&file)).map_err(es)?;
    db::ensure_meta(&c).map_err(es)?;
    db::meta_set(&c, "client_name", "Kaveri Spinning Mills (demo)").map_err(es)?;
    db::meta_set(&c, "client_gstin", "33AAKFK4821R1ZV").map_err(es)?;
    db::meta_set(&c, "tally_company", "Kaveri Spinning Mills").map_err(es)?;
    db::audit(&c, &app.actor, "workspace.create", &format!("{file} demo data")).map_err(es)?;
    c.execute("INSERT INTO rule(pattern,ledger,vtype,direction,priority,origin,created) VALUES('TNEB|TANGEDCO','Power & Fuel','Payment','Dr',20,'user',?1),('GST PMT|CPIN','GST Cash Ledger','Payment','Dr',20,'user',?1),('INT PD|INT CR','Bank Interest','Receipt','Cr',30,'user',?1),('SAL','Salary Payable','Payment','Dr',40,'user',?1),('CASH WDL','Cash','Contra','Dr',30,'user',?1),('TIRUPUR GARMENTS','Tirupur Garments Exports','Receipt','Cr',50,'user',?1),('GOKUL TEXTILES','Gokul Textiles','Receipt','Cr',50,'user',?1)", [db::now()]).map_err(es)?;
    drop(c);
    app.open(&file)?;
    let mut q = HashMap::new();
    for (name, kind, bytes, acct) in [("sales_register_apr26.csv", "sales", S_SALES, ""), ("purchase_register_apr26.csv", "purchase", S_PURCH, ""), ("gstr2b_042026.json", "auto", S_2B, ""), ("bank_hdfc_apr26.csv", "bank", S_BANK, "HDFC Bank CA 4471")] {
        q.insert("name".to_string(), name.to_string());
        q.insert("kind".to_string(), kind.to_string());
        q.insert("account".to_string(), acct.to_string());
        import(app, &q, bytes)?;
    }
    // three earlier corrections so the learner has something to propose
    let c = app.c()?;
    for (n, l) in [("UPI/611001/K MURUGAN/murugan.rent@okaxis", "Rent"), ("UPI/611002/K MURUGAN/murugan.rent@okaxis", "Rent"), ("UPI/611003/K MURUGAN/murugan.rent@okaxis", "Rent")] {
        c.execute("INSERT INTO correction(ts,actor,bank_id,key,from_ledger,to_ledger,vtype,direction) VALUES(?1,'earlier session',0,?2,'Suspense',?3,'Payment','Dr')", params![db::now(), classify::memory_key(n), l]).map_err(es)?;
    }
    learn(c)?;
    recon_run(app)?;
    Ok(json!({"file": file}))
}

// ------------------------------------------------------------------ server

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'+' {
            out.push(b' ');
        } else if b[i] == b'%' && i + 2 < b.len() {
            match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(v) => {
                    out.push(v);
                    i += 3;
                    continue;
                }
                None => out.push(b'%'),
            }
        } else {
            out.push(b[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn split_url(u: &str) -> (String, HashMap<String, String>) {
    let (p, qs) = u.split_once('?').unwrap_or((u, ""));
    let q = qs.split('&').filter(|x| !x.is_empty()).map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (pct_decode(k), pct_decode(v))
    });
    (p.to_string(), q.collect())
}

fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("VF_DATA") {
        return PathBuf::from(d);
    }
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::var("HOME").map(|h| Path::new(&h).join(".local/share")).unwrap_or_else(|_| PathBuf::from(".")));
    base.join("VoucherFlow")
}

fn open_window(url: &str) {
    if std::env::var("VF_NO_BROWSER").is_ok() {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let mut cands = vec![];
        for v in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Ok(b) = std::env::var(v) {
                cands.push(PathBuf::from(b).join("Microsoft\\Edge\\Application\\msedge.exe"));
            }
        }
        for p in cands {
            if p.exists() && std::process::Command::new(&p).arg(format!("--app={url}")).arg("--window-size=1440,900").spawn().is_ok() {
                return;
            }
        }
        std::process::Command::new("cmd").args(["/C", "start", "", url]).creation_flags(NO_WINDOW).spawn().ok();
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok();
    }
}

fn main() {
    let dir = data_dir();
    std::fs::create_dir_all(dir.join("clients")).expect("cannot create the data folder");
    let actor = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into());

    // one instance per user: if one is running, bring its window up and leave
    if let Ok(t) = std::fs::read_to_string(dir.join("instance.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&t) {
            let url = format!("http://127.0.0.1:{}/api/ping", i(&v, "port"));
            if ureq::get(&url).set("X-VF-Token", &s(&v, "token")).timeout(std::time::Duration::from_secs(2)).call().is_ok() {
                println!("VoucherFlow is already running; opening its window.");
                open_window(&format!("http://127.0.0.1:{}/#t={}", i(&v, "port"), s(&v, "token")));
                return;
            }
        }
    }

    let fixed_port: u16 = std::env::var("VF_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(0);
    let server = tiny_http::Server::http(("127.0.0.1", fixed_port)).expect("cannot open a local port");
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let mut tb = [0u8; 24];
    getrandom::getrandom(&mut tb).expect("no system randomness");
    let token: String = std::env::var("VF_TOKEN").unwrap_or_else(|_| tb.iter().map(|b| format!("{b:02x}")).collect());
    std::fs::write(dir.join("instance.json"), json!({"port": port, "token": token, "pid": std::process::id()}).to_string()).ok();

    let mut app = App { dir: dir.clone(), conn: None, file: String::new(), actor };
    if let Ok(last) = std::fs::read_to_string(dir.join("last_client")) {
        app.open(last.trim()).ok();
    }
    let url = format!("http://127.0.0.1:{port}/#t={token}");
    println!("VoucherFlow {VERSION}");
    println!("Data folder : {}", dir.display());
    println!("Window      : {url}");
    println!("Keep this window open while you work. Close it (or use Quit in the app) to stop.");
    open_window(&url);

    let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    for mut req in server.incoming_requests() {
        let method = req.method().as_str().to_uppercase();
        let (path, q) = split_url(req.url());
        let hdr = |name: &str| req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string());
        let host_ok = hdr("Host").map(|h| hosts.contains(&h)).unwrap_or(false);
        let tok = hdr("X-VF-Token").or_else(|| q.get("t").cloned()).unwrap_or_default();
        let sec = |r: tiny_http::Response<std::io::Cursor<Vec<u8>>>| {
            let mut r = r;
            for (k, v) in [
                ("Cache-Control", "no-store"),
                ("X-Content-Type-Options", "nosniff"),
                ("Referrer-Policy", "no-referrer"),
                ("X-Frame-Options", "DENY"),
                ("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; font-src data:; img-src data:; connect-src 'self'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'"),
            ] {
                r.add_header(tiny_http::Header::from_bytes(k, v).unwrap());
            }
            r
        };
        let json_resp = |code: u16, v: Value| sec(tiny_http::Response::from_data(v.to_string().into_bytes()).with_status_code(code).with_header(tiny_http::Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap()));
        if !host_ok {
            req.respond(json_resp(421, json!({"error": "wrong host"}))).ok();
            continue;
        }
        if method == "GET" && path == "/" {
            let r = sec(tiny_http::Response::from_data(INDEX.as_bytes().to_vec()).with_header(tiny_http::Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap()));
            req.respond(r).ok();
            continue;
        }
        if !path.starts_with("/api/") {
            req.respond(json_resp(404, json!({"error": "not found"}))).ok();
            continue;
        }
        if !ct_eq(&tok, &token) {
            req.respond(json_resp(401, json!({"error": "This window's session has ended. Close it and start VoucherFlow again."}))).ok();
            continue;
        }
        if method == "POST" && hdr("Origin").map(|o| !hosts.iter().any(|h| o == format!("http://{h}"))).unwrap_or(false) {
            req.respond(json_resp(403, json!({"error": "cross-origin request refused"}))).ok();
            continue;
        }
        let mut body = vec![];
        req.as_reader().take(41 * 1024 * 1024).read_to_end(&mut body).ok();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| route(&mut app, &method, &path, &q, &body)));
        let resp = match res {
            Ok(Ok(Out::J(v))) => json_resp(200, v),
            Ok(Ok(Out::File(ct, name, bytes))) => sec(tiny_http::Response::from_data(bytes).with_header(tiny_http::Header::from_bytes("Content-Type", ct).unwrap()).with_header(tiny_http::Header::from_bytes("Content-Disposition", format!("attachment; filename=\"{name}\"")).unwrap())),
            Ok(Err(e)) => json_resp(400, json!({"error": e})),
            Err(_) => json_resp(500, json!({"error": "Internal error. Nothing was posted by this request; see R9 for the last recorded step."})),
        };
        req.respond(resp).ok();
    }
}
