//! One SQLite file per client workspace. Every write that matters is recorded in a hash-chained audit table.

use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

pub const SCHEMA: &str = r#"
PRAGMA journal_mode=WAL;
PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS import_batch(
  id INTEGER PRIMARY KEY, ts TEXT NOT NULL, actor TEXT NOT NULL, kind TEXT NOT NULL, account TEXT,
  file_name TEXT NOT NULL, sha256 TEXT NOT NULL, rows_read INTEGER NOT NULL, rows_skipped INTEGER NOT NULL,
  check_result TEXT, notes TEXT, status TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS doc(
  id INTEGER PRIMARY KEY, batch_id INTEGER NOT NULL REFERENCES import_batch(id), kind TEXT NOT NULL,
  src_row INTEGER, gstin TEXT, pan TEXT, party TEXT, doc_no TEXT, doc_norm TEXT, doc_date TEXT, doc_type TEXT,
  pos TEXT, rate TEXT, taxable INTEGER, igst INTEGER, cgst INTEGER, sgst INTEGER, cess INTEGER, total INTEGER,
  rcm INTEGER, itc_avl INTEGER, ledger TEXT, status TEXT NOT NULL DEFAULT 'imported', note TEXT);
CREATE INDEX IF NOT EXISTS doc_kind ON doc(kind);
CREATE TABLE IF NOT EXISTS bank(
  id INTEGER PRIMARY KEY, batch_id INTEGER NOT NULL REFERENCES import_batch(id), account TEXT NOT NULL,
  src_row INTEGER, txn_date TEXT, narr TEXT, reference TEXT, debit INTEGER, credit INTEGER, balance INTEGER,
  ledger TEXT, vtype TEXT, basis TEXT, rule_id INTEGER, status TEXT NOT NULL DEFAULT 'imported', flag TEXT);
CREATE TABLE IF NOT EXISTS bank_account(
  account TEXT PRIMARY KEY, opening INTEGER, opening_date TEXT, opening_source TEXT,
  closing INTEGER, closing_date TEXT, closing_source TEXT, note TEXT, updated TEXT);
CREATE TABLE IF NOT EXISTS rule(
  id INTEGER PRIMARY KEY, pattern TEXT NOT NULL, ledger TEXT NOT NULL, vtype TEXT NOT NULL, direction TEXT NOT NULL DEFAULT 'Any',
  priority INTEGER NOT NULL DEFAULT 100, active INTEGER NOT NULL DEFAULT 1, origin TEXT NOT NULL DEFAULT 'user', created TEXT);
CREATE TABLE IF NOT EXISTS correction(
  id INTEGER PRIMARY KEY, ts TEXT, actor TEXT, bank_id INTEGER, key TEXT, from_ledger TEXT, to_ledger TEXT, vtype TEXT, direction TEXT, from_basis TEXT);
CREATE TABLE IF NOT EXISTS proposal(
  id INTEGER PRIMARY KEY, key TEXT UNIQUE, ledger TEXT, vtype TEXT, direction TEXT, support INTEGER, overrides INTEGER, status TEXT NOT NULL DEFAULT 'open', ts TEXT);
CREATE TABLE IF NOT EXISTS recon(
  id INTEGER PRIMARY KEY, run_ts TEXT, left_id INTEGER, right_id INTEGER, pass TEXT, bucket TEXT, flags TEXT,
  d_taxable INTEGER, d_tax INTEGER, state TEXT, remark TEXT);
CREATE TABLE IF NOT EXISTS posting(
  id INTEGER PRIMARY KEY, ts TEXT NOT NULL, actor TEXT NOT NULL, target TEXT NOT NULL, rec_table TEXT NOT NULL, rec_id INTEGER NOT NULL,
  voucher_type TEXT, voucher_no TEXT, party TEXT, amount INTEGER, idem_key TEXT NOT NULL, xml_sha256 TEXT,
  status TEXT NOT NULL, created INTEGER, altered INTEGER, errors INTEGER, response TEXT, file TEXT);
CREATE INDEX IF NOT EXISTS posting_key ON posting(idem_key);
CREATE TABLE IF NOT EXISTS query(
  id INTEGER PRIMARY KEY, ts TEXT, actor TEXT, source TEXT, ref_id INTEGER, txn_date TEXT, amount INTEGER, text TEXT,
  status TEXT NOT NULL DEFAULT 'open', reply TEXT);
CREATE TABLE IF NOT EXISTS audit(
  id INTEGER PRIMARY KEY, ts TEXT NOT NULL, actor TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL,
  prev_hash TEXT NOT NULL, hash TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS signoff(
  id INTEGER PRIMARY KEY, ts TEXT NOT NULL, preparer TEXT NOT NULL, reviewer TEXT NOT NULL, period_to TEXT, scope TEXT,
  chain_head TEXT NOT NULL, locked INTEGER NOT NULL DEFAULT 0, note TEXT);
CREATE TABLE IF NOT EXISTS ai_log(
  id INTEGER PRIMARY KEY, ts TEXT NOT NULL, actor TEXT NOT NULL, provider TEXT, model TEXT, bank_id INTEGER,
  prompt_sha256 TEXT, masked TEXT, answer TEXT, outcome TEXT);
CREATE TABLE IF NOT EXISTS tally_book(
  id INTEGER PRIMARY KEY, pulled TEXT NOT NULL, account TEXT NOT NULL, vdate TEXT, vno TEXT, vtype TEXT, reference TEXT, narr TEXT, amount INTEGER);
"#;

/// Columns added after 0.2.0: (table, column, type). ALTER fails harmlessly when a column exists.
const ADDED: &[(&str, &str, &str)] = &[
    ("correction", "from_basis", "TEXT"),
    ("doc", "sec", "TEXT"),
    ("doc", "hsn", "TEXT"),
    ("doc", "qty", "REAL"),
    ("doc", "uqc", "TEXT"),
    ("doc", "period", "TEXT"),
    ("doc", "orig", "TEXT"),
    ("doc", "note", "TEXT"),
    ("doc", "lines", "TEXT"),
    ("bank", "mode", "TEXT"),
    ("bank", "utr", "TEXT"),
    ("bank", "vpa", "TEXT"),
    ("bank", "aflag", "TEXT"),
    ("bank", "pair_id", "INTEGER"),
    ("rule", "note", "TEXT"),
];

pub fn open(path: &std::path::Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch(SCHEMA)?;
    for (t, col, ty) in ADDED {
        let _ = c.execute(&format!("ALTER TABLE {t} ADD COLUMN {col} {ty}"), []);
    }
    Ok(c)
}

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn sha256_hex(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    h.finalize().iter().map(|x| format!("{x:02x}")).collect()
}

/// Append one entry to the hash chain. The caller holds the only connection (single writer).
pub fn audit(c: &Connection, actor: &str, action: &str, detail: &str) -> rusqlite::Result<()> {
    let prev: String = c
        .query_row("SELECT hash FROM audit ORDER BY id DESC LIMIT 1", [], |r| r.get(0))
        .optional()?
        .unwrap_or_else(|| "GENESIS".into());
    let ts = now();
    let h = sha256_hex(format!("{prev}|{ts}|{actor}|{action}|{detail}").as_bytes());
    c.execute("INSERT INTO audit(ts,actor,action,detail,prev_hash,hash) VALUES (?1,?2,?3,?4,?5,?6)", params![ts, actor, action, detail, prev, h])?;
    Ok(())
}

pub fn verify_chain(c: &Connection) -> rusqlite::Result<(bool, i64, Option<i64>)> {
    let mut st = c.prepare("SELECT id,ts,actor,action,detail,prev_hash,hash FROM audit ORDER BY id")?;
    let mut prev = "GENESIS".to_string();
    let mut n = 0;
    let rows = st.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, String>(6)?))
    })?;
    for row in rows {
        let (id, ts, actor, action, detail, ph, h) = row?;
        let calc = sha256_hex(format!("{prev}|{ts}|{actor}|{action}|{detail}").as_bytes());
        if ph != prev || h != calc {
            return Ok((false, n, Some(id)));
        }
        prev = h;
        n += 1;
    }
    Ok((true, n, None))
}

pub fn meta_get(c: &Connection, k: &str) -> String {
    c.query_row("SELECT value FROM meta WHERE key=?1", [k], |r| r.get(0)).unwrap_or_default()
}

pub fn meta_set(c: &Connection, k: &str, v: &str) -> rusqlite::Result<()> {
    c.execute("INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v])?;
    Ok(())
}

pub const META_DEFAULTS: &[(&str, &str)] = &[
    ("client_name", ""),
    ("client_gstin", ""),
    ("fy", "2026-27"),
    ("tally_host", "localhost"),
    ("tally_port", "9000"),
    ("tally_encoding", "utf8"),
    ("tally_company", ""),
    ("led_sales", "Sales"),
    ("led_purchase", "Purchases"),
    ("led_out_igst", "Output IGST"),
    ("led_out_cgst", "Output CGST"),
    ("led_out_sgst", "Output SGST"),
    ("led_in_igst", "Input IGST"),
    ("led_in_cgst", "Input CGST"),
    ("led_in_sgst", "Input SGST"),
    ("led_cess", "GST Cess"),
    ("led_roundoff", "Round Off"),
    ("tol_value", "100"),
    ("tol_days", "30"),
    ("ai_mode", "off"),
    ("ai_provider", "Anthropic (Claude)"),
    ("ai_model", ""),
    ("ai_endpoint", ""),
    ("accent", "orange"),
    ("theme", "light"),
    ("lock_date", ""),
    ("g3b_filed", ""),
    ("zoho_org", ""),
    ("zoho_region", "in"),
    ("zoho_client_id", ""),
    ("zoho_api_base", ""),
    ("zoho_accounts_base", ""),
];

pub fn ensure_meta(c: &Connection) -> rusqlite::Result<()> {
    for (k, v) in META_DEFAULTS {
        c.execute("INSERT OR IGNORE INTO meta(key,value) VALUES(?1,?2)", params![k, v])?;
    }
    Ok(())
}
