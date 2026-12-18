//! Firm-wide store: global bank rules and rate-wise ledger-map templates shared by every client on this PC.
//! Principle (FlowStat F2): a global rule never classifies a client on its own. Each client switches global
//! rules on (setting `global_rules`), can switch single global rules off for itself, and its own rules and
//! memory always come first. The store is one SQLCipher file, `firm.vfdb`, encrypted with the workspace key.
//! Every change is written to the store's own log and to the open client's audit chain.

use crate::{db, es, i, qj, s, App};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::OnceLock;

static DIR: OnceLock<PathBuf> = OnceLock::new();

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS grule(
  id INTEGER PRIMARY KEY, pattern TEXT NOT NULL, ledger TEXT NOT NULL, vtype TEXT NOT NULL, direction TEXT NOT NULL DEFAULT 'Any',
  priority INTEGER NOT NULL DEFAULT 100, active INTEGER NOT NULL DEFAULT 1, origin TEXT NOT NULL, note TEXT,
  author TEXT, source_client TEXT, created TEXT, updated TEXT);
CREATE TABLE IF NOT EXISTS gmap(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, rate TEXT NOT NULL, supply TEXT NOT NULL, ledger TEXT NOT NULL,
  led_igst TEXT, led_cgst TEXT, led_sgst TEXT, led_cess TEXT, updated TEXT, UNIQUE(kind, rate, supply));
CREATE TABLE IF NOT EXISTS bprof(
  id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, bank TEXT NOT NULL, kind TEXT NOT NULL, fingerprint TEXT NOT NULL,
  rows INTEGER, uses INTEGER NOT NULL DEFAULT 1, first_file TEXT, created TEXT, last_used TEXT);
CREATE TABLE IF NOT EXISTS gname(
  gstin TEXT PRIMARY KEY, legal TEXT, trade TEXT, status TEXT, constitution TEXT, reg_date TEXT, cancel_date TEXT,
  taxpayer_type TEXT, jurisdiction TEXT, source TEXT, fetched TEXT);
CREATE TABLE IF NOT EXISTS gseen(
  key TEXT NOT NULL, direction TEXT NOT NULL, client TEXT NOT NULL, ledger TEXT NOT NULL, vtype TEXT NOT NULL,
  n INTEGER NOT NULL, updated TEXT, PRIMARY KEY(key, direction, client));
CREATE TABLE IF NOT EXISTS glog(id INTEGER PRIMARY KEY, ts TEXT NOT NULL, actor TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL);
";

pub fn set_dir(d: PathBuf) {
    DIR.set(d).ok();
}

fn path() -> Option<PathBuf> {
    DIR.get().map(|d| d.join("firm.vfdb"))
}

pub fn open() -> Result<Connection, String> {
    let p = path().ok_or("Firm store not set up")?;
    let k = if p.exists() && db::is_plain(&p) { String::new() } else { db::key() };
    let c = db::open_with_key(&p, &k).map_err(|e| format!("Firm store {}: {e}", p.display()))?;
    c.busy_timeout(std::time::Duration::from_secs(5)).map_err(es)?;
    c.execute_batch(SCHEMA).map_err(es)?;
    Ok(c)
}

fn log(app: &App, f: &Connection, action: &str, detail: &str) -> Result<(), String> {
    f.execute("INSERT INTO glog(ts,actor,action,detail) VALUES(?1,?2,?3,?4)", params![db::now(), app.actor, action, detail]).map_err(es)?;
    if app.conn.is_some() {
        app.audit(&format!("firm.{action}"), detail)?;
    }
    Ok(())
}

/// Global rules that act on this client: none unless the client switched global rules on;
/// minus the rules this client switched off for itself.
pub fn active_for(c: &Connection) -> Vec<crate::classify::Rule> {
    if db::meta_get(c, "global_rules") != "on" {
        return vec![];
    }
    let off: Vec<i64> = c
        .prepare("SELECT grule_id FROM grule_off")
        .and_then(|mut st| st.query_map([], |r| r.get(0))?.collect())
        .unwrap_or_default();
    let Ok(f) = open() else { return vec![] };
    let Ok(mut st) = f.prepare("SELECT id,pattern,ledger,vtype,direction,priority FROM grule WHERE active=1") else { return vec![] };
    st.query_map([], |r| Ok(crate::classify::Rule { id: r.get(0)?, pattern: r.get(1)?, ledger: r.get(2)?, vtype: r.get(3)?, direction: r.get(4)?, priority: r.get(5)? }))
        .map(|it| it.flatten().filter(|r| !off.contains(&r.id)).collect())
        .unwrap_or_default()
}

pub fn list(app: &App) -> Result<Value, String> {
    let f = open()?;
    let mut rules = qj(&f, "SELECT * FROM grule ORDER BY active DESC, priority, id", &[])?;
    let mut on = false;
    if let Some(c) = &app.conn {
        on = db::meta_get(c, "global_rules") == "on";
        let off: Vec<i64> = qj(c, "SELECT grule_id FROM grule_off", &[])?.iter().map(|r| i(r, "grule_id")).collect();
        for r in rules.iter_mut() {
            let id = i(r, "id");
            let hits: i64 = c.query_row("SELECT COUNT(*) FROM bank WHERE basis=?1", [format!("Global G{id}")], |x| x.get(0)).unwrap_or(0);
            r["hits"] = json!(hits);
            r["client_off"] = json!(off.contains(&id));
        }
    }
    let log = qj(&f, "SELECT * FROM glog ORDER BY id DESC LIMIT 50", &[])?;
    Ok(json!({"rules": rules, "client_on": on, "log": log, "file": path().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()}))
}

fn valid(pat: &str, led: &str, vt: &str, dir: &str) -> Result<(), String> {
    if pat.trim().len() < 2 || led.trim().is_empty() {
        return Err("A rule needs a keyword and a ledger".into());
    }
    if !["Payment", "Receipt", "Contra", "Journal"].contains(&vt) {
        return Err("Voucher type must be Payment, Receipt, Contra or Journal".into());
    }
    if !["Any", "Dr", "Cr"].contains(&dir) {
        return Err("Direction must be Any, Dr or Cr".into());
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
/// Insert a global rule unless the same keywords and direction already exist. Returns (id, created).
pub fn add(app: &App, pat: &str, led: &str, vt: &str, dir: &str, pr: i64, origin: &str, note: &str) -> Result<(i64, bool), String> {
    valid(pat, led, vt, dir)?;
    let f = open()?;
    if let Ok(id) = f.query_row("SELECT id FROM grule WHERE UPPER(pattern)=UPPER(?1) AND direction=?2", params![pat.trim(), dir], |r| r.get::<_, i64>(0)) {
        return Ok((id, false));
    }
    let client = app.conn.as_ref().map(|c| db::meta_get(c, "client_name")).unwrap_or_default();
    f.execute(
        "INSERT INTO grule(pattern,ledger,vtype,direction,priority,origin,note,author,source_client,created,updated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10)",
        params![pat.trim(), led.trim(), vt, dir, pr, origin, note, app.actor, client, db::now()],
    )
    .map_err(es)?;
    let id = f.last_insert_rowid();
    log(app, &f, "rule.add", &format!("G{id} {pat} -> {led} {vt} {dir} p{pr} ({origin})"))?;
    Ok((id, true))
}

pub fn save(app: &App, b: &Value) -> Result<Value, String> {
    let (pat, led, vt, dir) = (s(b, "pattern"), s(b, "ledger"), s(b, "vtype"), s(b, "direction"));
    let pr = if i(b, "priority") > 0 { i(b, "priority") } else { 100 };
    if i(b, "id") > 0 {
        valid(&pat, &led, &vt, &dir)?;
        let f = open()?;
        let n = f.execute("UPDATE grule SET pattern=?1,ledger=?2,vtype=?3,direction=?4,priority=?5,note=?6,updated=?7 WHERE id=?8", params![pat.trim(), led.trim(), vt, dir, pr, s(b, "note"), db::now(), i(b, "id")]).map_err(es)?;
        if n == 0 {
            return Err("Global rule not found".into());
        }
        log(app, &f, "rule.edit", &format!("G{} {pat} -> {led} {vt} {dir} p{pr}", i(b, "id")))?;
        return Ok(json!({"id": i(b, "id")}));
    }
    let (id, created) = add(app, &pat, &led, &vt, &dir, pr, "firm", &s(b, "note"))?;
    if !created {
        return Err(format!("Global rule G{id} already has these keywords and direction: edit it instead"));
    }
    Ok(json!({"id": id}))
}

/// Switch a global rule on or off for the whole firm.
pub fn toggle(app: &App, id: i64) -> Result<(), String> {
    let f = open()?;
    if f.execute("UPDATE grule SET active=1-active, updated=?1 WHERE id=?2", params![db::now(), id]).map_err(es)? == 0 {
        return Err("Global rule not found".into());
    }
    log(app, &f, "rule.toggle", &format!("G{id} switched for all clients"))
}

/// Switch one global rule off (or back on) for the open client only.
pub fn client_off(app: &App, id: i64, off: bool) -> Result<(), String> {
    let c = app.c()?;
    if off {
        c.execute("INSERT OR REPLACE INTO grule_off(grule_id,ts,actor) VALUES(?1,?2,?3)", params![id, db::now(), app.actor]).map_err(es)?;
    } else {
        c.execute("DELETE FROM grule_off WHERE grule_id=?1", [id]).map_err(es)?;
    }
    app.audit("firm.rule.client", &format!("G{id} {} for this client", if off { "off" } else { "on" }))
}

/// Copy a client rule into the firm store ("share with the firm").
pub fn share(app: &App, rule_id: i64) -> Result<Value, String> {
    let r = qj(app.c()?, "SELECT * FROM rule WHERE id=?1", &[&rule_id])?.pop().ok_or("Client rule not found")?;
    let (id, created) = add(app, &s(&r, "pattern"), &s(&r, "ledger"), &s(&r, "vtype"), &s(&r, "direction"), i(&r, "priority"), "shared", &format!("from client rule {rule_id}"))?;
    Ok(json!({"id": id, "created": created}))
}

/// Copy a global rule into the open client as a client rule ("adopt"). The client rule then wins.
pub fn adopt(app: &App, id: i64) -> Result<Value, String> {
    let f = open()?;
    let g = qj(&f, "SELECT * FROM grule WHERE id=?1", &[&id])?.pop().ok_or("Global rule not found")?;
    let c = app.c()?;
    c.execute(
        "INSERT INTO rule(pattern,ledger,vtype,direction,priority,origin,created,note) VALUES(?1,?2,?3,?4,?5,'global',?6,?7)",
        params![s(&g, "pattern"), s(&g, "ledger"), s(&g, "vtype"), s(&g, "direction"), i(&g, "priority"), db::now(), format!("adopted from G{id}")],
    )
    .map_err(es)?;
    let rid = c.last_insert_rowid();
    app.audit("firm.rule.adopt", &format!("G{id} copied to client rule {rid}"))?;
    Ok(json!({"rule_id": rid}))
}

// ---------------------------------------------------------------- ledger-map templates

pub fn map_template(kind: &str) -> Result<Vec<Value>, String> {
    qj(&open()?, "SELECT kind,rate,supply,ledger,led_igst,led_cgst,led_sgst,led_cess FROM gmap WHERE kind=?1 ORDER BY CAST(rate AS REAL), supply", &[&kind])
}

pub fn save_template(app: &App, kind: &str, rows: &[Value]) -> Result<usize, String> {
    let f = open()?;
    for r in rows {
        f.execute(
            "INSERT INTO gmap(kind,rate,supply,ledger,led_igst,led_cgst,led_sgst,led_cess,updated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(kind,rate,supply) DO UPDATE SET ledger=excluded.ledger,led_igst=excluded.led_igst,led_cgst=excluded.led_cgst,led_sgst=excluded.led_sgst,led_cess=excluded.led_cess,updated=excluded.updated",
            params![kind, s(r, "rate"), s(r, "supply"), s(r, "ledger"), s(r, "led_igst"), s(r, "led_cgst"), s(r, "led_sgst"), s(r, "led_cess"), db::now()],
        )
        .map_err(es)?;
    }
    log(app, &f, "map.template", &format!("{} {kind} mapping line(s) saved as the firm template", rows.len()))?;
    Ok(rows.len())
}

// ---------------------------------------------------------------- bank statement profiles

/// Banks by the words on their statements, longest names first so INDIAN OVERSEAS is not read as INDIAN BANK.
const BANKS: &[(&str, &str)] = &[
    ("INDIAN OVERSEAS", "IOB"), ("CANARA", "CB"), ("STATE BANK OF INDIA", "SBI"), ("BANK OF BARODA", "BOB"), ("BANK OF INDIA", "BOI"),
    ("PUNJAB NATIONAL", "PNB"), ("UNION BANK", "UBI"), ("CENTRAL BANK", "CBI"), ("INDIAN BANK", "IB"), ("KARUR VYSYA", "KVB"),
    ("CITY UNION", "CUB"), ("TAMILNAD MERCANTILE", "TMB"), ("SOUTH INDIAN BANK", "SIB"), ("FEDERAL BANK", "FED"), ("INDUSIND", "IIB"),
    ("KOTAK", "KOTAK"), ("HDFC", "HDFC"), ("ICICI", "ICICI"), ("AXIS", "AXIS"), ("YES BANK", "YES"), ("IDFC", "IDFC"), ("IDBI", "IDBI"),
    ("BANDHAN", "BANDHAN"), ("RBL", "RBL"), ("DBS", "DBS"), ("SBI", "SBI"), ("EQUITAS", "EQUITAS"), ("UJJIVAN", "UJJIVAN"),
];

/// Bank code from the first lines of the statement, else from the account name, else "BANK".
/// Only the lines above the column headings are read: narrations below carry UPI handles such as
/// "okaxis" or "oksbi" that name the payer's bank, not this statement's bank.
pub fn bank_code(text: &str, account: &str) -> String {
    let fp = fingerprint(text);
    let lines: Vec<&str> = text.lines().take(40).take_while(|l| fp.is_empty() || fingerprint(l) != fp).collect();
    let head = crate::classify::clean(&lines.join(" "));
    let acc = crate::classify::clean(account);
    for src in [&head, &acc] {
        if let Some((_, c)) = BANKS.iter().find(|(w, _)| crate::classify::matches(w, src)) {
            return c.to_string();
        }
    }
    acc.split_whitespace().next().map(|w| w.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect::<String>()).filter(|w| w.len() >= 2).unwrap_or_else(|| "BANK".into())
}

const HEAD_WORDS: &[&str] = &["DATE", "NARRATION", "PARTICULARS", "DESCRIPTION", "DETAILS", "REMARKS", "DEPOSIT", "DEPOSITS", "WITHDRAWAL", "WITHDRAWALS", "DEBIT", "CREDIT", "BALANCE", "CHQ", "CHEQUE", "REF", "VALUE", "AMOUNT", "DR", "CR", "TXN", "TRANSACTION"];

/// The column-heading line of a statement, as its heading words in order. Empty when none is found.
pub fn fingerprint(text: &str) -> String {
    for l in text.lines().take(80) {
        let words: Vec<String> = crate::classify::clean(l).split(' ').filter(|w| HEAD_WORDS.contains(w)).map(String::from).collect();
        if words.len() >= 3 && words.iter().any(|w| w == "DATE") {
            return words.join(" ");
        }
    }
    String::new()
}

/// After a bank import: a statement whose balance carries row to row teaches its layout as a profile
/// (`<BANK>_BKST_V<n>`). The same layout later is recognised by name; a new layout of the same bank gets
/// the next version. Returns a note for the import register.
pub fn learn_profile(app: &App, text: &str, account: &str, kind: &str, file: &str, rows: usize, clean_read: bool) -> Option<String> {
    let fp = fingerprint(text);
    if fp.is_empty() {
        return None;
    }
    let bank = bank_code(text, account);
    let f = open().ok()?;
    let known: Option<(i64, String)> = f.query_row("SELECT id, name FROM bprof WHERE bank=?1 AND kind=?2 AND fingerprint=?3", params![bank, kind, fp], |r| Ok((r.get(0)?, r.get(1)?))).ok();
    if !clean_read {
        return known.map(|(_, n)| format!("Layout of statement profile {n}, but the balance does not carry: check the rows before posting"));
    }
    if let Some((id, n)) = known {
        f.execute("UPDATE bprof SET uses=uses+1, last_used=?1 WHERE id=?2", params![db::now(), id]).ok()?;
        return Some(format!("Recognised as statement profile {n}"));
    }
    let v: i64 = f.query_row("SELECT COUNT(*) FROM bprof WHERE bank=?1", [&bank], |r| r.get(0)).unwrap_or(0) + 1;
    let name = format!("{bank}_BKST_V{v}");
    f.execute("INSERT INTO bprof(name,bank,kind,fingerprint,rows,uses,first_file,created,last_used) VALUES(?1,?2,?3,?4,?5,1,?6,?7,?7)", params![name, bank, kind, fp, rows as i64, file, db::now()]).ok()?;
    log(app, &f, "profile.add", &format!("{name}: {kind} statement read cleanly ({rows} rows, balance carries); headings {fp}")).ok()?;
    Some(format!("New statement format saved as profile {name}"))
}

pub fn profiles() -> Result<Vec<Value>, String> {
    qj(&open()?, "SELECT * FROM bprof ORDER BY bank, name", &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bank_codes_and_headings() {
        assert_eq!(bank_code("CANARA BANK\nStatement of account", "Current a/c"), "CB");
        assert_eq!(bank_code("Indian Overseas Bank, Anna Salai", ""), "IOB");
        assert_eq!(bank_code("statement", "Karur Bank CA 2207"), "KARUR");
        assert_eq!(bank_code("Date,Narration,Withdrawal,Deposit,Balance\n08/04/2026,UPI/88990011/R SELVAM/okaxis,7500.00,,92500.00", "Karur Bank CA 9911"), "KARUR");
        assert_eq!(fingerprint("Account 1234\nTxn Date | Value Date | Description | Debit | Credit | Balance\n01-04-2026 ..."), "TXN DATE VALUE DATE DESCRIPTION DEBIT CREDIT BALANCE");
        assert_eq!(fingerprint("no headings here"), "");
    }
}

// ------------------------------------------------------------------ cross-client learning (Beta 1.5)
// Each client contributes what a person decided: for one counterparty key and side, the ledger a person chose
// at least twice with 80% agreement. Party ledgers (names from the client's documents) are left out, so no
// client's customer or vendor list is shared. The store never leaves this PC. A client is held by a tag
// (a hash of its workspace file name), never by its name, and its rows go when the client is erased.

/// The tag that stands for a client in the firm store.
pub fn client_tag(file: &str) -> String {
    db::sha256_hex(format!("vf-client:{file}").as_bytes())[..16].to_string()
}

/// Copies this client's person-made decisions into the firm store. Returns the number of patterns sent.
pub fn harvest(c: &Connection, file: &str) -> Result<i64, String> {
    let tag = client_tag(file);
    let rows = qj(c, "SELECT narr, debit, ledger, vtype FROM bank WHERE basis='User' AND ledger NOT IN ('Suspense','(Split)') AND ledger NOT IN (SELECT party FROM doc WHERE COALESCE(party,'')<>'')", &[])?;
    let mut agg: std::collections::HashMap<(String, String), Vec<(String, String)>> = Default::default();
    for r in &rows {
        let k = crate::classify::memory_key(&s(r, "narr"));
        if k.is_empty() {
            continue;
        }
        let dir = if i(r, "debit") > 0 { "Dr" } else { "Cr" };
        agg.entry((k, dir.into())).or_default().push((s(r, "ledger"), s(r, "vtype")));
    }
    let f = open()?;
    f.execute("DELETE FROM gseen WHERE client=?1", [&tag]).map_err(es)?;
    let mut n = 0;
    for ((k, dir), v) in agg {
        let mut count: std::collections::HashMap<String, (usize, String)> = Default::default();
        for (l, vt) in &v {
            let e = count.entry(l.clone()).or_insert((0, vt.clone()));
            e.0 += 1;
        }
        let (led, (cnt, vt)) = count.into_iter().max_by_key(|x| x.1 .0).unwrap();
        if cnt >= 2 && cnt * 5 >= v.len() * 4 {
            f.execute("INSERT INTO gseen(key,direction,client,ledger,vtype,n,updated) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![k, dir, tag, led, vt, cnt as i64, db::now()]).map_err(es)?;
            n += 1;
        }
    }
    Ok(n)
}

/// What other clients decided for this counterparty key and side: (ledger, voucher type, clients agreeing,
/// clients with the key). Only an answer that two or more other clients agree on, at 75% or more, counts.
pub fn firm_vote(f: &Connection, key: &str, dir: &str, own_tag: &str) -> Option<(String, String, i64, i64)> {
    let v = qj(f, "SELECT ledger, MAX(vtype) vtype, COUNT(*) n FROM gseen WHERE key=?1 AND direction=?2 AND client<>?3 GROUP BY UPPER(ledger) ORDER BY n DESC", &[&key, &dir, &own_tag]).ok()?;
    let total: i64 = v.iter().map(|x| i(x, "n")).sum();
    let top = v.first()?;
    let n = i(top, "n");
    (n >= 2 && n * 4 >= total * 3).then(|| (s(top, "ledger"), s(top, "vtype"), n, total))
}

/// Keys that three or more clients agree on become global-rule proposals, switched OFF. A person reads them in
/// L5 and switches on the ones to keep. Returns how many new proposals were made.
pub fn promote(app: &App) -> Result<i64, String> {
    let f = open()?;
    let mut made = 0;
    for r in qj(&f, "SELECT key, direction, ledger, MAX(vtype) vtype, COUNT(*) n FROM gseen GROUP BY key, direction, UPPER(ledger) HAVING n>=3", &[])? {
        let (k, dir) = (s(&r, "key"), s(&r, "direction"));
        let others: i64 = f.query_row("SELECT COUNT(*) FROM gseen WHERE key=?1 AND direction=?2 AND UPPER(ledger)<>UPPER(?3)", params![k, dir, s(&r, "ledger")], |x| x.get(0)).map_err(es)?;
        if others * 4 > i(&r, "n") {
            continue;
        }
        let have: i64 = f.query_row("SELECT COUNT(*) FROM grule WHERE UPPER(pattern)=UPPER(?1) AND direction=?2", params![k, dir], |x| x.get(0)).map_err(es)?;
        if have > 0 {
            continue;
        }
        f.execute("INSERT INTO grule(pattern,ledger,vtype,direction,priority,active,origin,note,author,source_client,created,updated) VALUES(?1,?2,?3,?4,150,0,'cross-client',?5,?6,'',?7,?7)",
            params![k, s(&r, "ledger"), s(&r, "vtype"), dir, format!("{} clients agree; switched off until a person switches it on", i(&r, "n")), app.actor, db::now()]).map_err(es)?;
        made += 1;
    }
    if made > 0 {
        log(app, &f, "grule.crossclient", &format!("{made} cross-client pattern(s) proposed as global rules (off)"))?;
    }
    Ok(made)
}

/// DPDP erasure: removes a client's contributions from the firm store and its name from the firm log.
pub fn erase_client(file: &str, name: &str) -> Result<i64, String> {
    let f = open()?;
    let n = f.execute("DELETE FROM gseen WHERE client=?1", [client_tag(file)]).map_err(es)? as i64;
    if name.trim().len() >= 2 {
        f.execute("UPDATE grule SET source_client='' WHERE source_client=?1", [name]).map_err(es)?;
        f.execute("UPDATE glog SET detail=REPLACE(detail, ?1, '[erased client]') WHERE detail LIKE '%'||?1||'%'", [name]).map_err(es)?;
    }
    f.execute("UPDATE glog SET detail=REPLACE(detail, ?1, '[erased client]') WHERE detail LIKE '%'||?1||'%'", [file]).map_err(es)?;
    Ok(n)
}

pub fn glog_add(actor: &str, action: &str, detail: &str) -> Result<(), String> {
    open()?.execute("INSERT INTO glog(ts,actor,action,detail) VALUES(?1,?2,?3,?4)", params![db::now(), actor, action, detail]).map_err(es)?;
    Ok(())
}
