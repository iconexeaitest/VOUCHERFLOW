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
