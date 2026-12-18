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
CREATE TABLE IF NOT EXISTS bank_split(
  id INTEGER PRIMARY KEY, bank_id INTEGER NOT NULL, line INTEGER NOT NULL, ledger TEXT NOT NULL, amount INTEGER NOT NULL, cc TEXT, note TEXT);
CREATE INDEX IF NOT EXISTS bank_split_bank ON bank_split(bank_id);
CREATE TABLE IF NOT EXISTS split_seen(
  id INTEGER PRIMARY KEY, ts TEXT, actor TEXT, bank_id INTEGER, key TEXT, direction TEXT, sig TEXT, lines TEXT);
CREATE TABLE IF NOT EXISTS split_rule(
  id INTEGER PRIMARY KEY, key TEXT NOT NULL, direction TEXT NOT NULL, lines TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 0,
  origin TEXT NOT NULL, status TEXT NOT NULL, support INTEGER NOT NULL DEFAULT 0, created TEXT);
CREATE VIEW IF NOT EXISTS bank_lines AS
  SELECT b.id, b.account, b.txn_date, b.ledger, b.vtype, b.debit, b.credit, b.basis, '' AS cc FROM bank b
   WHERE NOT EXISTS (SELECT 1 FROM bank_split x WHERE x.bank_id=b.id)
  UNION ALL
  SELECT b.id, b.account, b.txn_date, x.ledger, b.vtype, CASE WHEN b.debit>0 THEN x.amount ELSE 0 END, CASE WHEN b.credit>0 THEN x.amount ELSE 0 END, b.basis, COALESCE(x.cc,'')
   FROM bank b JOIN bank_split x ON x.bank_id=b.id;
CREATE TABLE IF NOT EXISTS ledger_map(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, rate TEXT NOT NULL, supply TEXT NOT NULL, ledger TEXT NOT NULL,
  led_igst TEXT, led_cgst TEXT, led_sgst TEXT, led_cess TEXT, updated TEXT, UNIQUE(kind, rate, supply));
CREATE TABLE IF NOT EXISTS ledger_group(
  name TEXT PRIMARY KEY COLLATE NOCASE, tally_group TEXT, zoho_type TEXT, source TEXT, updated TEXT);
CREATE TABLE IF NOT EXISTS grule_off(grule_id INTEGER PRIMARY KEY, ts TEXT, actor TEXT);
CREATE TABLE IF NOT EXISTS chain_run(
  id INTEGER PRIMARY KEY, chain TEXT NOT NULL, trigger TEXT NOT NULL, actor TEXT NOT NULL, started TEXT NOT NULL, ended TEXT,
  steps TEXT, ai_calls INTEGER DEFAULT 0, outcome TEXT, ms INTEGER, summary TEXT);
CREATE TABLE IF NOT EXISTS chain_vote(
  id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL, bank_id INTEGER NOT NULL, agent TEXT NOT NULL, ledger TEXT NOT NULL,
  vtype TEXT, conf REAL, basis TEXT);
CREATE INDEX IF NOT EXISTS chain_vote_run ON chain_vote(run_id, bank_id);
CREATE TABLE IF NOT EXISTS ledger_alias(
  name TEXT PRIMARY KEY COLLATE NOCASE, books_name TEXT NOT NULL, basis TEXT, ts TEXT, actor TEXT);
CREATE TABLE IF NOT EXISTS tally_book(
  id INTEGER PRIMARY KEY, pulled TEXT NOT NULL, account TEXT NOT NULL, vdate TEXT, vno TEXT, vtype TEXT, reference TEXT, narr TEXT, amount INTEGER);
"#;

/// Columns added after 0.2.0: (table, column, type). ALTER fails harmlessly when a column exists.
const ADDED: &[(&str, &str, &str)] = &[
    ("import_batch", "via", "TEXT DEFAULT 'manual'"),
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
    ("doc", "ledmap", "TEXT"),
    ("rule", "code", "TEXT"),
    ("query", "suggest", "TEXT"),
    ("doc", "via", "TEXT"),
    ("proposal", "origin", "TEXT DEFAULT 'learned'"),
    ("proposal", "basis", "TEXT"),
];

// ------------------------------------------------------------------ encryption (SQLCipher)
// Every workspace is encrypted with SQLCipher (AES-256, HMAC per page). The 256-bit key is made once per
// Windows user and kept in Windows Credential Manager ("VoucherFlow/db_key"); S5 shows it as a recovery key.

static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn valid_key(k: &str) -> bool {
    k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn set_key(k: &str) {
    if valid_key(k) {
        KEY.set(k.to_ascii_lowercase()).ok();
    }
}

pub fn key() -> String {
    KEY.get().cloned().unwrap_or_default()
}

/// True when the file is an unencrypted SQLite database (workspaces made before 0.4).
pub fn is_plain(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut b = [0u8; 16];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)).map(|_| &b == b"SQLite format 3\0").unwrap_or(false)
}

fn apply_key(c: &Connection, k: &str) -> rusqlite::Result<()> {
    if !k.is_empty() {
        if !valid_key(k) {
            return Err(rusqlite::Error::InvalidParameterName("key must be 64 hex characters".into()));
        }
        c.execute_batch(&format!("PRAGMA key = \"x'{k}'\";"))?;
    }
    // reading the schema fails here if the key is wrong
    c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?;
    Ok(())
}

/// Open a workspace file with a given key ("" for a plain SQLite file).
pub fn open_with_key(path: &std::path::Path, k: &str) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    apply_key(&c, k)?;
    Ok(c)
}

/// Write a full copy of the open database to `dest`, encrypted with key `k`.
pub fn export_to(c: &Connection, dest: &std::path::Path, k: &str) -> rusqlite::Result<()> {
    if !valid_key(k) {
        return Err(rusqlite::Error::InvalidParameterName("key must be 64 hex characters".into()));
    }
    c.execute("ATTACH DATABASE ?1 AS vfexp KEY ?2", rusqlite::params![dest.to_string_lossy().to_string(), format!("x'{k}'")])?;
    let r = c.query_row("SELECT sqlcipher_export('vfexp')", [], |_| Ok(()));
    c.execute_batch("DETACH DATABASE vfexp")?;
    r
}

/// Encrypt a plain workspace in place with the machine key. The plain copy is removed after the
/// encrypted copy opens and holds the same number of audit entries.
pub fn encrypt_in_place(path: &std::path::Path) -> rusqlite::Result<()> {
    let k = key();
    let tmp = path.with_extension("vfw.enc");
    std::fs::remove_file(&tmp).ok();
    let n_plain: i64 = {
        let c = Connection::open(path)?;
        let n = c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        export_to(&c, &tmp, &k)?;
        n
    };
    let n_enc: i64 = open_with_key(&tmp, &k)?.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    if n_plain != n_enc {
        std::fs::remove_file(&tmp).ok();
        return Err(rusqlite::Error::InvalidQuery);
    }
    std::fs::rename(&tmp, path).map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(())
}

/// Open read-only with the machine key, for the client list.
pub fn open_ro(path: &std::path::Path) -> Option<Connection> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let k = if is_plain(path) { String::new() } else { key() };
    apply_key(&c, &k).ok()?;
    Some(c)
}

pub fn open(path: &std::path::Path) -> rusqlite::Result<Connection> {
    if path.exists() && is_plain(path) && !key().is_empty() {
        encrypt_in_place(path)?;
    }
    let c = Connection::open(path)?;
    apply_key(&c, &key())?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch(SCHEMA)?;
    for (t, col, ty) in ADDED {
        let _ = c.execute(&format!("ALTER TABLE {t} ADD COLUMN {col} {ty}"), []);
    }
    // rule codes U0001, U0002, ... (0.5): given to rules made before codes existed
    let _ = c.execute("UPDATE rule SET code='U'||printf('%04d',id) WHERE code IS NULL OR code=''", []);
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
    ("books", "tally"),
    ("global_rules", "off"),
    ("auto_masters", "on"),
];

pub fn ensure_meta(c: &Connection) -> rusqlite::Result<()> {
    for (k, v) in META_DEFAULTS {
        c.execute("INSERT OR IGNORE INTO meta(key,value) VALUES(?1,?2)", params![k, v])?;
    }
    Ok(())
}
