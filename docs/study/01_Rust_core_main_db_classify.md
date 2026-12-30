# Study 1 · Rust core: the server, the database and the classifier

This part covers the three files that make up the heart of the Rust program: `prototype/src/main.rs` (the local web server, the request router, import, posting to Tally or Zoho, reports and start-up), `prototype/src/db.rs` (the encrypted SQLite file, the table definitions and the hash-chained audit log) and `prototype/src/classify.rs` (the bank-narration classifier that decides which ledger a bank row belongs to). Code is at commit ffae14e, crate version 0.5.0-beta.1. Every code block is copied from the repository with `sed`, so the line numbers match the files. Read the primer first; the later parts keep pointing back to it.

**How to read a part.** Each part has a one-line purpose, a flow diagram, the code, a numbered explanation and a note on what to check before you change it. Money is always stored as whole paise (`i64`, 1 rupee = 100 paise), never as a decimal.

---

## 1. Rust syntax primer

| Syntax | Meaning | Example from this codebase |
|---|---|---|
| `fn name(arg: Type) -> Ret { … }` | A function. The type after `->` is what it returns. The last expression without a `;` is the return value. | `fn dmy(iso: &str) -> String {` |
| `let` / `let mut` | A variable. Plain `let` cannot be changed later; `let mut` can. | `let mut notes: Vec<String> = vec![];` |
| `&T` and `&mut T` | A borrow: the function looks at a value (or changes it, with `mut`) without taking ownership. The caller keeps the value. | `fn import(app: &mut App, q: &HashMap<String, String>, body: &[u8]) -> Result<Value, String> {` |
| `&str` and `String` | `&str` is a borrowed piece of text; `String` is text the variable owns and can grow. | `fn s(v: &Value, k: &str) -> String {` |
| `Result<T, E>` | A value that is either `Ok(T)` (it worked) or `Err(E)` (it failed). Rust has no exceptions; failure travels in this type. | `fn bank_accounts(c: &Connection) -> Result<Vec<Value>, String> {` |
| `?` | After an expression that returns `Result`: if it is `Err`, return that error from the current function at once; if `Ok`, unwrap the value. | `let c = app.c()?;` |
| `.map_err(es)` | Convert the error type of a `Result` by passing the error through a function (here `es`, which turns any error into text). Needed before `?` when the error types differ. | `let mut st = c.prepare(sql).map_err(es)?;` |
| `Option<T>` | A value that is either `Some(T)` or `None`. Rust has no null. | `pub rule_id: Option<i64>,` |
| `struct` | A record with named fields. | `struct App {` |
| `enum` | A type that is exactly one of several variants, each of which may carry data. | `enum Out {` |
| `impl Type { … }` | Methods that belong to a type. `&self` is the value the method is called on. | `impl App {` |
| `match` | Choose a branch by the shape of a value. The compiler checks that every case is covered; `_` means "anything else". | `match rule_dir {` |
| `if let Some(x) = …` | Run a block only when a pattern matches, and bind the inner value. | `if let Some(d) = dup {` |
| `let … else { … }` | Bind a pattern or, if it does not match, run the `else` block, which must leave (return, continue, break). | `let Some(v) = b.v.clone() else {` |
| closure `|x| expr` | A small unnamed function. The names between `|…|` are its parameters. | `h.finalize().iter().map(|x| format!("{x:02x}")).collect()` |
| iterator chain | `.iter()` walks a list; `.map`, `.filter`, `.filter_map` transform it; `.collect()` builds a new list or map from the result. | `v.get("ids").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default()` |
| `Vec<T>` and `vec![]` | A growable list. `vec![]` makes an empty one. | `let mut skipped: Vec<String> = vec![];` |
| `HashMap<K, V>` | A dictionary from keys to values. | `let mut counts: HashMap<String, i64> = HashMap::new();` |
| tuple and destructuring | A fixed group of values, unpacked in one `let`. | `let (rules, memory, global, lib) = load_rules(c)?;` |
| `use` and `mod` | `use` brings a name into scope; `mod x;` tells the compiler to read the file `x.rs` as a module. | `use rusqlite::{params, Connection, OptionalExtension};` and `mod classify;` |
| `pub`, `pub(crate)` | Visibility. Without `pub` an item is private to its file. `pub(crate)` means visible anywhere inside this program only. | `pub(crate) fn reclassify(app: &App) -> Result<i64, String> {` |
| `const` and `static` | A value fixed at compile time. `static` lives for the whole run. | `pub const SCHEMA: &str = r#"` and `static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();` |
| `type A = …;` | A short name for a long type. | `type Memory = Vec<(String, String, String, String, i64)>;` |
| `#[derive(...)]` | Ask the compiler to write standard behaviour (copying, debug printing) for a struct. | `#[derive(Clone, Debug)]` |
| `#[cfg(...)]` | Compile the next item only when a condition holds, for example only on Windows. | `#[cfg(windows)]` |
| macro `name!(…)` | A code generator that looks like a function with `!`. `format!` builds text, `json!` builds JSON, `vec!` builds a list. | `ok(json!({"ok": true}))` |
| `///` and `//!` | Documentation comments. `///` describes the item below; `//!` describes the whole file. | `/// Upper-case, keep letters/digits/space, collapse runs of space.` |
| `.into()` | Convert a value to the type the context needs, for example `&str` to `String`. | `return Err("The file is empty".into());` |
| `as` | Convert between number types. | `docs.len() as i64` |
| `'static` | A lifetime: the borrowed value lives for the whole program, as string literals do. | `File(&'static str, String, Vec<u8>),` |
| `r#"…"#` | A raw string: backslashes and quotes inside are plain characters. Used for the SQL schema. | `pub const SCHEMA: &str = r#"` |
| `*x += 1` | `*` follows a reference to the value itself so you can change it. | `*counts.entry(l.bucket.clone()).or_default() += 1;` |
| `..Default::default()` | Fill the remaining struct fields with their defaults. | `..Default::default()` |
| `#[test]` and `assert!` | A test function and a check that fails the test when false. `cargo test` runs them. | `assert!(matches("ATM", &clean("ATM WDL/CHENNAI")));` |

---

## 2. How a Rust program starts here

Rust starts at `fn main()`, the only function the operating system calls. In VoucherFlow it is at `prototype/src/main.rs` lines 2182–2283 (full code and explanation in the main.rs section below, part "main"). The sequence is:

```
 double-click VoucherFlow.exe
        │
        ▼
 data_dir()            decide where clients live (VF_DATA, VoucherFlow.json, beside the program, %LOCALAPPDATA%)
        │
 machine_key()         read or create the 256-bit database key (Windows Credential Manager)
        │  db::set_key()
        ▼
 instance.json found and answering? ──yes──► show the existing window, exit
        │no
        ▼
 bind 127.0.0.1:<random port>, make a random session token, write instance.json
        │
 App { dir, conn: None, file, actor }   open the last client if there was one
        │
        ▼
 serve = loop over incoming requests:
        check Host header ──► check token ──► check Origin (POST) ──► route(app, method, path, q, body)
        │                                                                   │
        │                                  Ok(Out::J) → 200 JSON · Ok(Out::File) → download · Err → 400 · panic → 500
        ▼
 Windows: Tauri window in front, server on a second thread
 other:   Edge app window / browser, server on the main thread
```

Points to hold on to:

- `mod x;` lines at the top of `main.rs` (lines 7–29) are the table of contents of the program: each names a file in `src/`.
- One `App` value (line 42) holds the data folder, the open database connection and the user name. `route` receives `&mut App`, so only one request is handled at a time. That is why the audit log can assume a single writer.
- The page you see is not served from disk. `INDEX` (line 40) is the HTML file baked into the program at build time with `include_str!`.
- Nothing leaves the PC except what the person asks for: Tally on the local network, Zoho Books, or an AI provider through the redaction preview.

---

## prototype/src/db.rs

**What it does:** Opens one SQLite file per client (a `.vfw` workspace), encrypted with SQLCipher (AES-256). It creates every table on first open, adds columns that later versions needed, and keeps the audit log: each entry stores the hash of the previous entry, so editing or deleting an old row breaks the chain and `verify_chain` reports where. It also holds the per-client settings (`meta` table) and their defaults.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `use` lines | 3–4 | Bring in the SQLite and SHA-256 libraries |
| `SCHEMA` | 6–76 | SQL text that creates every table and the `bank_lines` view |
| `ADDED` | 79–102 | Columns added after 0.2.0, applied with `ALTER TABLE` |
| `KEY`, `valid_key`, `set_key`, `key` | 108–122 | Hold the 64-hex-character database key for this run |
| `is_plain` | 125–129 | Tell whether a file is an old unencrypted SQLite file |
| `apply_key` | 131–141 | Give the key to SQLCipher and prove it works |
| `open_with_key` | 144–148 | Open a file with a stated key |
| `export_to` | 151–159 | Write an encrypted copy of the open database |
| `encrypt_in_place` | 163–180 | Convert an old plain workspace to an encrypted one |
| `open_ro` | 183–188 | Open read-only for the client list |
| `open` | 190–204 | Open a workspace, create tables, add columns, number old rules |
| `now` | 206–208 | Current local time as text |
| `sha256_hex` | 210–214 | SHA-256 of bytes as lower-case hex |
| `audit` | 217–226 | Append one hash-chained entry |
| `verify_chain` | 228–245 | Re-compute the whole chain and find the first break |
| `meta_get`, `meta_set` | 247–254 | Read and write one setting |
| `META_DEFAULTS` | 256–292 | Every setting key and its default value |
| `ensure_meta` | 294–299 | Insert missing settings |


### prototype/src/db.rs: SCHEMA (first tables) (lines 6–33)

**Purpose:** `// the SQL that creates the workspace tables when a client file is first opened`

**Flow:**
```
 open() ──► execute_batch(SCHEMA) ──► for each CREATE TABLE IF NOT EXISTS:
                                          table exists? ──yes──► skip (data is kept)
                                                    │no
                                                    ▼
                                             create table (and index)
```

**Code (verbatim, lines 6–33 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `pub const SCHEMA: &str = r#"` — a constant holding text. `r#"…"#` is a raw string, so the SQL can contain double quotes and line breaks without escapes.
2. `PRAGMA journal_mode=WAL;` — SQLite setting: write-ahead logging, so readers and the writer do not block each other. `PRAGMA foreign_keys=ON;` makes SQLite enforce `REFERENCES`.
3. `CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL)` — the settings table: one row per setting. `IF NOT EXISTS` makes the whole batch safe to run on every open.
4. `import_batch` — one row per imported file: who, when, what kind, the file's SHA-256 (used to refuse the same file twice), rows read and skipped, and a status.
5. `doc` — one row per sales, purchase, GSTR-1 or GSTR-2B document. Amounts (`taxable`, `igst`, `cgst`, `sgst`, `cess`, `total`) are `INTEGER`, which means paise. `batch_id … REFERENCES import_batch(id)` ties each row to its file. `doc_norm` is the invoice number cleaned for matching.
6. `CREATE INDEX … doc_kind` — a lookup aid so queries filtered by `kind` stay fast.
7. `bank` — one row per bank statement line, with `debit`, `credit`, `balance` in paise, the chosen `ledger` and voucher type `vtype`, `basis` (why this ledger: Rule, Memory, User…) and `status` (imported, posted, exported…).
8. `bank_account` — opening and closing balance per bank ledger, and where each number came from (`opening_source`).
9. `rule` — the client's classification rules: a keyword `pattern`, target `ledger`, `direction` (Any, Dr or Cr) and `priority` (lower runs first).

**To change it safely:**
- A new column on an existing table does not go here: add it to `ADDED` (next part), because `CREATE TABLE IF NOT EXISTS` never alters a table that already exists.
- Every query in `main.rs` names these columns as text; renaming one breaks them at run time, not at compile time.


### prototype/src/db.rs: SCHEMA (audit, sign-off, splits and the bank_lines view) (lines 45–67)

**Purpose:** `// the audit chain, sign-off, AI log and split tables, plus a view that treats a split bank row as several lines`

**Flow:**
```
 bank row ──► has rows in bank_split? ──no──► one line (the bank row itself)
                         │yes
                         ▼
              one line per split row (ledger and amount from bank_split)
        both halves joined with UNION ALL = view bank_lines
```

**Code (verbatim, lines 45–67 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `audit` — the hash chain. Each row stores `prev_hash` (the previous row's `hash`) and its own `hash`. See `audit()` and `verify_chain()` below.
2. `signoff` — a reviewer's sign-off with `period_to` and `locked`; posting into a locked period is refused in `main.rs` through `v3::locked`.
3. `ai_log` — a record of each AI request: a hash of the prompt, the masked text actually sent, and the answer. No raw client data is stored.
4. `bank_split` — one bank row posted against several ledgers; `amount` is in paise.
5. `split_seen` and `split_rule` — what the learner has seen and the split patterns it proposes.
6. `CREATE VIEW IF NOT EXISTS bank_lines AS …` — a saved query that looks like a table. The first `SELECT` returns bank rows that have no split (`NOT EXISTS (…)`); the second returns one row per split line (`JOIN bank_split x`). `UNION ALL` stacks the two lists. Reports such as R10 read this view so a split row is counted once, by its parts.
7. `CASE WHEN b.debit>0 THEN x.amount ELSE 0 END` — SQL's if/else. A split line keeps the side (debit or credit) of the bank row it came from.

**To change it safely:**
- `rp_statement` in `main.rs` (R10) and `bankx::r14` read `bank_lines`; change the view's columns only together with them.


### prototype/src/db.rs: ADDED (columns added after 0.2.0) (lines 79–102)

**Purpose:** `// a list of columns to add to old workspaces, one ALTER TABLE each`

**Flow:**
```
 for each (table, column, type) in ADDED
        │
        ▼
 ALTER TABLE t ADD COLUMN col type ──► already there? the error is ignored, move on
```

**Code (verbatim, lines 88–111 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `const ADDED: &[(&str, &str, &str)] = &[ … ];` — a constant list (a slice, `&[T]`) of three-text tuples: table, column, SQL type.
2. `("import_batch", "via", "TEXT DEFAULT 'manual'")` — adds `via` to `import_batch`; old rows get the default `'manual'`.
3. The rest follow the same pattern. Notice the groups: `doc` gets GST detail (`sec`, `hsn`, `qty`, `uqc`, `period`), `bank` gets bank-statement detail (`mode`, `utr`, `vpa`, `aflag`, `pair_id`), `rule` gets `note` and `code`, `proposal` gets `origin` and `basis`.
4. The `///` line above it says the failure is harmless: SQLite returns an error if the column already exists, and `open()` ignores that error with `let _ =`.

**To change it safely:**
- Add new columns at the end of the list. Never reorder or delete entries; old workspaces rely on the list running top to bottom.
- Also add the column to `SCHEMA` only if the table is new; for an existing table the list is the only place.


### prototype/src/db.rs: KEY, valid_key, set_key, key (lines 108–122)

**Purpose:** `// keep the database key for the whole run in one place`

**Flow:**
```
 main() ──► machine_key() ──► set_key(k) ──► valid_key? ──no──► ignored
                                                  │yes
                                                  ▼
                                   KEY stored once (lower-case)
 later: key() ──► the stored key, or "" when none
```

**Code (verbatim, lines 117–131 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `static KEY: std::sync::OnceLock<String>` — a global box that can be filled exactly once and then only read. This is Rust's safe way to hold a program-wide setting.
2. `k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit())` — a valid key is exactly 64 hex characters (256 bits). `.bytes().all(|b| …)` checks every byte with a closure.
3. `KEY.set(k.to_ascii_lowercase()).ok();` — try to fill the box. `set` returns a `Result` (it fails if already filled); `.ok()` turns that into an `Option` and the value is dropped, so a second call is ignored.
4. `KEY.get().cloned().unwrap_or_default()` — `get()` gives `Option<&String>`; `cloned()` copies the text out; `unwrap_or_default()` returns an empty string when the box is empty.

**To change it safely:**
- `main()` calls `set_key` once, before any workspace is opened. If you open a workspace earlier, `key()` is empty and the file opens as plain.


### prototype/src/db.rs: is_plain and apply_key (lines 124–141)

**Purpose:** `// detect an old unencrypted file, and hand the key to SQLCipher`

**Flow:**
```
 is_plain: open file ──► read 16 bytes ──► equals "SQLite format 3\0"? ──► true / false
 apply_key: key empty? ──yes──► skip
                 │no
                 ▼
          valid_key? ──no──► Err
                 │yes
                 ▼
          PRAGMA key ──► read sqlite_master ──► fails? wrong key ──► Err
```

**Code (verbatim, lines 133–150 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `let mut b = [0u8; 16];` — an array of 16 bytes, all zero. `u8` is one byte.
2. `std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut b))` — open the file, then read exactly 16 bytes into `b`. `and_then` runs the closure only if opening worked.
3. `.map(|_| &b == b"SQLite format 3\0")` — a plain SQLite file starts with that text; an encrypted file looks like random bytes. `b"…"` is a byte-string literal.
4. `.unwrap_or(false)` — any failure (file missing, too short) means "not plain".
5. `apply_key` — `if !k.is_empty()` skips encryption for plain files. `Err(rusqlite::Error::InvalidParameterName(…))` is how this code reports a bad key; `.into()` converts the message to the needed type.
6. `format!("PRAGMA key = \"x'{k}'\";")` — SQLCipher accepts a raw key written as `x'<hex>'`. `{k}` puts the variable into the text.
7. `c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))?` — a cheap read that forces SQLCipher to decrypt the first page. With the wrong key it errors, which is how a bad key is caught early. `::<_, i64>` tells `get` to return a 64-bit integer.

**To change it safely:**
- `open_ro` and `open` both call `apply_key`; the test for "plain or encrypted" lives only in `is_plain`.


### prototype/src/db.rs: open_with_key and export_to (lines 143–159)

**Purpose:** `// open a file with a given key, and write an encrypted copy of the open database`

**Flow:**
```
 export_to: key valid? ──no──► Err
                │yes
                ▼
        ATTACH new file AS vfexp KEY ... ──► sqlcipher_export('vfexp') ──► DETACH ──► result
```

**Code (verbatim, lines 152–168 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `Connection::open(path)?` — open (or create) the SQLite file; `?` returns the error to the caller.
2. `apply_key(&c, k)?; Ok(c)` — set the key and return the connection wrapped in `Ok`.
3. `ATTACH DATABASE ?1 AS vfexp KEY ?2` — SQLite can open a second file inside the same connection. `?1` and `?2` are placeholders filled from `params![…]`, which keeps values out of the SQL text.
4. `sqlcipher_export('vfexp')` — a SQLCipher function that copies every table into the attached file, encrypting it with the key given at ATTACH.
5. `let r = …; c.execute_batch("DETACH …")?; r` — keep the export result, always detach, then return the result. This makes sure the second file is released even if the export failed.

**To change it safely:**
- `encrypt_in_place` is the only caller. The export key format `x'{k}'` must match `apply_key`.


### prototype/src/db.rs: encrypt_in_place (lines 161–180)

**Purpose:** `// convert an old plain workspace to an encrypted one without losing data`

**Flow:**
```
 plain file ──► count tables ──► export_to(tmp.vfw.enc)
                                       │
                         open tmp with key, count tables
                                       ▼
                         same count? ──no──► delete tmp, Err
                                │yes
                                ▼
                         rename tmp over the original
```

**Code (verbatim, lines 170–189 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `path.with_extension("vfw.enc")` — same name with a new extension; this is the temporary file. `remove_file(&tmp).ok()` clears any leftover from an earlier failed try.
2. `let n_plain: i64 = { … n };` — a block is an expression. The braces keep the plain connection `c` alive only inside, so it is closed before the rename. The last line `n` is the block's value.
3. `export_to(&c, &tmp, &k)?` — write the encrypted copy.
4. `open_with_key(&tmp, &k)?.query_row(…)` — open the copy with the key and count the same objects. A copy that cannot be opened or has a different count is rejected.
5. `std::fs::rename(&tmp, path).map_err(|_| rusqlite::Error::InvalidQuery)?` — replace the plain file by the encrypted one in one step. `map_err(|_| …)` throws away the file-system error and substitutes a database error so both are the same type.

**To change it safely:**
- The check compares table counts (`sqlite_master`), not rows. The code comment says "same number of audit entries"; the code does not count audit rows, so a stronger check would be a safe improvement.


### prototype/src/db.rs: open_ro and open (lines 182–204)

**Purpose:** `// open a client file, make sure all tables and columns exist, and number old rules`

**Flow:**
```
 open(path) ──► plain file and key known? ──yes──► encrypt_in_place
                                │
                                ▼
         Connection::open ──► apply_key ──► wait up to 5 s on a busy file
                                │
        execute_batch(SCHEMA) ──► ALTER TABLE for each ADDED column (errors ignored)
                                │
        give rule codes U0001… to rules without one ──► Ok(connection)
```

**Code (verbatim, lines 191–213 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `open_ro` — read-only open for listing clients on the start page. `.ok()?` converts a `Result` to an `Option` and the `?` then returns `None` early if it failed; this function returns `Option`, not `Result`.
2. `SQLITE_OPEN_READ_ONLY` — the file cannot be changed through this connection.
3. `let k = if is_plain(path) { String::new() } else { key() };` — `if` is an expression; the chosen branch becomes the value of `k`.
4. `open` — `path.exists() && is_plain(path) && !key().is_empty()` migrates a pre-0.4 file before anything else.
5. `c.busy_timeout(Duration::from_secs(5))?` — if another process holds the file, wait up to five seconds instead of failing.
6. `for (t, col, ty) in ADDED { let _ = c.execute(&format!("ALTER TABLE {t} ADD COLUMN {col} {ty}"), []); }` — one `ALTER` per entry. `let _ =` deliberately discards the result: an error only means the column already exists. `&format!(…)` builds the SQL text; `[]` is an empty parameter list.
7. `UPDATE rule SET code='U'||printf('%04d',id) WHERE code IS NULL OR code=''` — SQL `||` joins text. Rule 7 becomes `U0007`. This lets a rule made before codes existed show a code in the screen.

**To change it safely:**
- Everything that opens a client goes through `open`; `App::open` in `main.rs` calls it. Tests that use a temporary data folder depend on `SCHEMA` being applied here.


### prototype/src/db.rs: now, sha256_hex and audit (lines 206–226)

**Purpose:** `// stamp the time, hash bytes, and add one tamper-evident entry to the audit chain`

**Flow:**
```
 audit(actor, action, detail)
     │
     ▼
 read hash of the last entry (or "GENESIS") ──► ts = now()
     │
     ▼
 hash = SHA-256( prev | ts | actor | action | detail )
     │
     ▼
 INSERT row with prev_hash and hash
```

**Code (verbatim, lines 215–235 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()` — local time as `2026-04-30 14:05:09`. `%Y-%m-%d` are year, month, day.
2. `let mut h = Sha256::new(); h.update(b); h.finalize()` — feed bytes into the hasher and read the 32-byte result.
3. `.iter().map(|x| format!("{x:02x}")).collect()` — turn each byte into two lower-case hex characters, then join them into one `String`. `{x:02x}` means hex, at least two digits, padded with zero.
4. `.query_row("SELECT hash FROM audit ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional()?` — fetch the newest hash. `.optional()` (from `OptionalExtension`) turns "no rows" into `None` instead of an error.
5. `.unwrap_or_else(|| "GENESIS".into())` — the first entry chains to the fixed word `GENESIS`.
6. `format!("{prev}|{ts}|{actor}|{action}|{detail}")` — the exact text that is hashed. `verify_chain` rebuilds the same text, so the order and the `|` separators must never change.
7. `params![ts, actor, action, detail, prev, h]` — a list of values for `?1 … ?6`. `Ok(())` returns "success, nothing to report".

**To change it safely:**
- Changing the hashed text breaks verification of every existing workspace. The comment states the single-writer assumption: two writers could read the same `prev`.
- `App::audit` in `main.rs` is the usual caller and supplies `actor`.


### prototype/src/db.rs: verify_chain (lines 228–245)

**Purpose:** `// re-compute every hash and report the first entry that does not fit`

**Flow:**
```
 prev = "GENESIS", n = 0
 for each audit row in id order:
     recomputed = SHA-256(prev | ts | actor | action | detail)
     stored prev_hash == prev AND stored hash == recomputed? ──no──► (false, n, Some(id))
                                        │yes
                                        ▼
                         prev = hash, n += 1
 end ──► (true, n, None)
```

**Code (verbatim, lines 237–254 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `-> rusqlite::Result<(bool, i64, Option<i64>)>` — returns three things in a tuple: chain intact?, entries checked, and the id of the first bad entry if any.
2. `c.prepare("…")?` — compile the SQL once. `st.query_map([], |r| Ok((r.get::<_, i64>(0)?, …)))` runs it and turns each row into a 7-field tuple through a closure.
3. `for row in rows { let (id, ts, actor, action, detail, ph, h) = row?; … }` — loop over rows; `row?` unwraps each (a row can fail to read); the tuple is unpacked into names.
4. `if ph != prev || h != calc { return Ok((false, n, Some(id))); }` — two things are tested: the entry points to the right predecessor, and its own hash is what the content gives. Deleting or editing any older row changes `prev` or `calc` and fails here.
5. `prev = h; n += 1;` — move on. `n` is a plain `i64` counter (type inferred from the return type).

**To change it safely:**
- Used by `report_meta` (every report header), `state` (the audit light on screen) and `GET /api/audit/verify`.


### prototype/src/db.rs: meta_get and meta_set (lines 247–254)

**Purpose:** `// read and write one client setting`

**Flow:**
```
 meta_get(key) ──► SELECT value ──► found? value : "" (empty text)
 meta_set(key, value) ──► INSERT ... ON CONFLICT(key) DO UPDATE ──► Ok
```

**Code (verbatim, lines 256–263 of prototype/src/db.rs):**

```rust
pub fn meta_get(c: &Connection, k: &str) -> String {
    c.query_row("SELECT value FROM meta WHERE key=?1", [k], |r| r.get(0)).unwrap_or_default()
}

pub fn meta_set(c: &Connection, k: &str, v: &str) -> rusqlite::Result<()> {
    c.execute("INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v])?;
    Ok(())
}
```

**How it works, part by part:**
1. `c.query_row(…, [k], |r| r.get(0)).unwrap_or_default()` — a missing key and any database error both become the empty string. Callers therefore treat "" as "not set".
2. `INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value` — an "upsert": insert, or if the key exists, replace its value. `excluded.value` is the value that was being inserted.
3. `Ok(())` — `()` is the empty tuple, Rust's "nothing".

**To change it safely:**
- Every setting is text. Numbers (`tally_port`, `tol_value`) are parsed by the caller, with a fallback, for example `.parse().unwrap_or(100)` in `recon_run`.


### prototype/src/db.rs: META_DEFAULTS and ensure_meta (lines 256–299)

**Purpose:** `// list every setting with its default, and insert the ones a workspace lacks`

**Flow:**
```
 ensure_meta ──► for each (key, default) in META_DEFAULTS
                      INSERT OR IGNORE  ──► row exists? keep the user's value
                                            else store the default
```

**Code (verbatim, lines 265–308 of prototype/src/db.rs):**

```rust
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
```

**How it works, part by part:**
1. `pub const META_DEFAULTS: &[(&str, &str)]` — a constant list of (key, value) pairs. It is the master list of settings: `state()` sends exactly these keys to the screen, and `cfg()` reads every key that starts with `led_`.
2. Groups, in order: client identity (`client_name`, `client_gstin`, `fy`); the Tally link (`tally_host`, `tally_port`, `tally_encoding`, `tally_company`); the ledger names used when a voucher is built (`led_sales` … `led_roundoff`); matching tolerances (`tol_value`, `tol_days`, read by `recon_run`); AI settings; appearance; `lock_date`; Zoho settings; and switches `books`, `global_rules`, `auto_masters`.
3. `for (k, v) in META_DEFAULTS { … }` — the `for` pattern `(k, v)` unpacks each pair. `META_DEFAULTS` is a reference to a list, so each item is itself a reference; Rust lets you unpack it directly.
4. `INSERT OR IGNORE INTO meta(key,value) VALUES(?1,?2)` — insert only when the key is missing. This is how a new version adds a setting without touching the person's existing choices.

**To change it safely:**
- A new setting needs three edits: add it here, add its name to `SETTABLE` in `main.rs` (line 1636) so the screen may set it, and read it with `db::meta_get`.

---

## prototype/src/classify.rs

**What it does:** Decides which ledger a bank-statement line belongs to, from its narration text. It tries sources in a fixed order: client rules, then approved precedents ("memory"), then firm-wide global rules, then a short built-in library, and finally gives up with `Suspense`. It does no database work; `main.rs` loads the rules and passes them in, which makes the classifier easy to test.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `use regex::Regex` | 6 | Regular-expression library |
| `Rule` struct | 8–16 | One keyword rule: id, pattern, ledger, voucher type, direction, priority |
| `Hit` struct | 18–23 | The answer: ledger, voucher type, why (`basis`), rule id |
| `clean` | 25–29 | Upper-case a narration, keep letters and digits, squeeze spaces |
| `matches` | 31–42 | Does a rule pattern match a cleaned narration? |
| `memory_key` | 44–66 | Reduce a narration to the counterparty words (the "same kind" key) |
| `direction_ok` | 68–74 | Does a rule's Dr/Cr/Any suit this row? |
| `LIBRARY` | 76–90 | Built-in keyword rules, used only when switched on |
| `resolve` | 92–123 | The classifier: runs the order and returns a `Hit` |
| `tests` module | 125–167 | Four unit tests (`cargo test`) |


### prototype/src/classify.rs: Rule, Hit and clean (lines 8–29)

**Purpose:** `// the two record types and the text clean-up every match starts from`

**Flow:**
```
 narration "NEFT/ICIC0001/Acme Traders & Co."
        │ to_uppercase
        ▼
 every char: letter or digit? keep : turn into space
        │ split_whitespace, join with one space
        ▼
 "NEFT ICIC0001 ACME TRADERS CO"
```

**Code (verbatim, lines 8–29 of prototype/src/classify.rs):**

```rust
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
```

**How it works, part by part:**
1. `#[derive(Clone, Debug)] pub struct Rule { … }` — a record of six fields. `derive(Clone)` lets the program copy a `Rule`; `Debug` lets it be printed in test failures. `pub` on each field lets `main.rs` build one.
2. `pub direction: String, // Any | Dr | Cr` — Dr means a debit (money out of the bank), Cr a credit (money in). `Any` fits both.
3. `pub struct Hit { … rule_id: Option<i64> }` — the answer. `rule_id` is `Some(id)` only for client rules; for memory, global and library hits it is `None`.
4. `s.to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect()` — go through the characters; keep letters and digits, replace anything else (slashes, dots, `&`) with a space. `collect()` into the declared `String`.
5. `u.split_whitespace().collect::<Vec<_>>().join(" ")` — split on runs of spaces into pieces, then join with exactly one space. `::<Vec<_>>` is the "turbofish": it tells `collect` which collection to build; `_` lets the compiler fill in the item type.

**To change it safely:**
- `clean` is used by `matches`, `memory_key` and `rule_test`. Changing it changes every key already stored in `proposal` and `correction`, so old precedents would stop matching.


### prototype/src/classify.rs: matches (lines 31–42)

**Purpose:** `// decide whether a rule's keywords occur in the narration`

**Flow:**
```
 pattern "ATM|CASH WDL"  ──split on |──►  keyword "ATM"  keyword "CASH WDL"
 for each keyword (cleaned, non-empty):
     4 letters or fewer (spaces ignored)? ──yes──► whole-word regex  (^|\s)ATM($|\s)
                    │no
                    ▼
              plain substring test
 any keyword true ──► match
```

**Code (verbatim, lines 31–42 of prototype/src/classify.rs):**

```rust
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
```

**How it works, part by part:**
1. `pattern.split('|').map(clean)` — a pattern can hold several keywords separated by `|`. `.map(clean)` passes each piece to the function `clean` (a function name can be used where a closure is expected).
2. `.filter(|k| !k.is_empty())` — drop empty pieces such as the one after a trailing `|`. The closure takes a reference, `k`, to each item.
3. `.any(|k| { … })` — true as soon as one keyword matches; the rest are not tested.
4. `k.replace(' ', "").len() <= 4` — short keywords are risky (ATM would hit TREATMENT), so they must stand as whole words.
5. `Regex::new(&format!(r"(^|\s){}($|\s)", regex::escape(&k))).unwrap()` — build a regular expression: start or a space, the keyword, end or a space. `regex::escape` makes sure characters like `.` in a keyword are taken literally. `.unwrap()` stops the program if the regex is invalid, which cannot happen after escaping.
6. `narr_clean.contains(&k)` — longer keywords match anywhere in the text.

**To change it safely:**
- Test `short_keywords_need_word_boundary` covers it. The regex is rebuilt on every call; that is fine for hundreds of rules, and a cache would be the first speed-up if imports of very large statements become slow.


### prototype/src/classify.rs: memory_key (lines 44–66)

**Purpose:** `// reduce a narration to the first three meaningful words, the key for 'the same kind of transaction'`

**Flow:**
```
 narration ──► clean ──► split into words
     keep a word only if: 2+ letters, under half digits, not channel noise (UPI, NEFT…),
                          not a long reference (8+ chars with 3+ digits)
     ──► drop repeats ──► take the first 3 ──► join with spaces
 "NEFT/ICIC00012345/ACME TRADERS PVT/REF 99" ──► "ACME TRADERS PVT"
```

**Code (verbatim, lines 44–66 of prototype/src/classify.rs):**

```rust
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
```

**How it works, part by part:**
1. `const NOISE: &[&str] = &[…];` — words that describe the payment channel, not the party. Defined inside the function because only it uses them.
2. `let words: Vec<&str> = c.split(' ').filter(|w| { … }).collect();` — pieces of `c` (borrowed, so `&str`, no copying) that pass the closure.
3. `digits * 2 < w.len()` — fewer than half the characters are digits, so `ICIC00012345` and `99` are dropped.
4. `!NOISE.contains(w)` — not in the noise list. `!(w.len() >= 8 && digits >= 3)` — also drops long codes with a few digits.
5. `let mut keep: Vec<&str> = vec![];` then `for w in words { if !keep.contains(&w) { keep.push(w); } if keep.len() == 3 { break; } }` — collect distinct words in order and stop at three.
6. `keep.join(" ")` — the key, for example `ACME TRADERS PVT`. An empty key means the narration has no usable words.

**To change it safely:**
- The key is the join point between `correction`, `proposal`, memory lookup in `resolve`, `mine_proposals` and the Suspense grouping in `main.rs`. Test `memory_key_strips_noise` pins three examples.


### prototype/src/classify.rs: direction_ok and LIBRARY (lines 68–90)

**Purpose:** `// test the Dr/Cr side of a rule, and hold the short built-in rule list`

**Flow:**
```
 rule direction "Dr" ──► true only for a debit
                 "Cr" ──► true only for a credit
                 other ("Any") ──► true
```

**Code (verbatim, lines 68–90 of prototype/src/classify.rs):**

```rust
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
```

**How it works, part by part:**
1. `match rule_dir { "Dr" => debit, "Cr" => !debit, _ => true }` — `debit` is a `bool`. `!debit` is "not debit", so a credit. `_` catches `Any` and anything unexpected.
2. `pub const LIBRARY: &[(&str, &str, &str, &str)]` — a list of four-text tuples: keywords, ledger, voucher type, direction.
3. `("ATM|CASH WDL|CASH WITHDRAWAL|SELF", "Cash", "Contra", "Dr")` — a cash withdrawal is a Contra voucher (cash and bank are both asset ledgers), money going out, so `Dr`.
4. The library is only used when the client has `library_rules` set to `on` (see `load_rules`).

**To change it safely:**
- `GET /api/rules` sends this list to the screen. Rule order inside `LIBRARY` matters: the first match wins.


### prototype/src/classify.rs: resolve (lines 92–123)

**Purpose:** `// classify one bank row by trying client rules, memory, global rules and the library in order`

**Flow:**
```
 narration, Dr/Cr
      │ clean
      ▼
 client rules (sorted by priority, longer pattern first) ──match──► Hit "Rule <id>"
      │no
      ▼
 memory_key ──► accepted precedent with same key and side? ──yes──► Hit "Memory n×"
      │no
      ▼
 global (firm-wide) rules ──match──► Hit "Global G<id>"
      │no
      ▼
 library on? ──yes──► library keyword match ──► Hit "Library"
      │no
      ▼
 Hit "Suspense", Payment (debit) or Receipt (credit), basis "Unmatched"
```

**Code (verbatim, lines 92–123 of prototype/src/classify.rs):**

```rust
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
```

**How it works, part by part:**
1. `rules: &[Rule]` — a borrowed slice (a view of a list). The function reads the rules and never changes them. `memory` is a slice of five-field tuples, `global` another slice of `Rule`, `library_on` a `bool`.
2. `let mut sorted: Vec<&Rule> = rules.iter().collect();` — a list of references, so no rule is copied. `sorted.sort_by_key(|r| (r.priority, -(r.pattern.len() as i64)))` sorts by priority (lower first), then by longer pattern first; the minus sign reverses the length order. A tuple compares field by field.
3. `for r in sorted { if direction_ok(…) && matches(…) { return Hit { … }; } }` — the first matching rule wins and `return` leaves the function at once.
4. `ledger: r.ledger.clone()` — copy the text into the answer because `Hit` owns its strings. `format!("Rule {}", r.id)` is the `basis` shown on screen.
5. `memory.iter().find(|m| m.0 == k && m.3 == dir)` — find the first precedent whose key and side agree. `m.0`, `m.3` are tuple fields by position (0 = key, 1 = ledger, 2 = voucher type, 3 = side, 4 = support count). `if let Some(m) = … { return … }` runs only when one is found.
6. `basis: format!("Memory {}×", m.4)` — shows how many corrections support it.
7. Global rules repeat the client-rule loop. The basis is `Global G<id>` and `rule_id` stays `None`, because a global rule does not belong to this client's `rule` table.
8. `for (p, l, v, d) in LIBRARY` — unpacks four fields per item. `l.to_string()` makes owned `String`s from the constant text.
9. The last line builds the fallback. `if debit { "Payment".into() } else { "Receipt".into() }` — an unexplained debit is a payment, a credit a receipt.

**To change it safely:**
- The order here is a promise made in the file header comment and tested by `order` and `client_rule_and_memory_beat_global`. `reclassify`, `import`, `learner_eval` and `rule_test` all call it.
- `main.rs` skips rows whose `basis` is `User`, so a person's choice is never overwritten.


### prototype/src/classify.rs: tests module (lines 125–167)

**Purpose:** `// four unit tests that pin the matching rules, the key and the resolution order`

**Flow:**
```
 cargo test ──► for each #[test] fn: run it ──► any assert! false? ──► test fails with the message
```

**Code (verbatim, lines 125–167 of prototype/src/classify.rs):**

```rust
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
```

**How it works, part by part:**
1. `#[cfg(test)] mod tests` — this module is compiled only when running `cargo test`; it adds nothing to the released program. `use super::*;` brings the parent file's names in.
2. `short_keywords_need_word_boundary` — `for (k, n) in [(…), …] { assert!(!matches(k, &clean(n)), "{k} must not match {n}"); }` — loops over pairs and asserts none match. The string after the comma is the failure message.
3. `memory_key_strips_noise` — `assert_eq!(a, b)` fails if the two values differ, and prints both.
4. `order` — builds a `Rule` with all fields written out, a `mem` list, and checks: client rule beats memory; a Dr/Cr mismatch gives Suspense; the library only works when switched on.
5. `client_rule_and_memory_beat_global` — checks the global rule is used only when no client rule or memory applies, and prints as `Global G3`. `.as_str()` turns a `String` into `&str` so it can be compared with a literal.
6. `"ACME TRADERS".to_string()` — a literal is `&str`; the tuple type needs `String`, so `.to_string()` converts.

**To change it safely:**
- Add a test next to these whenever you change a keyword rule or the key logic. Run `cargo test classify` from the `prototype` folder.

---

## prototype/src/main.rs

**What it does:** The program's front door and its largest file. It starts the local web server, checks every request (host name, session token, origin), and sends it to the function that handles it. It also holds the import logic for registers, GST returns and bank statements; the bank-rule learner; the posting engine that builds Tally XML or Zoho journals; reconciliation decisions; report sheets; the AI redaction preview; the demo workspace; and the data-folder and key set-up. Other files (`parse`, `tally`, `masters`, `v3`, `v5`, `portal` and so on) are called from here and are covered in other study parts.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| module list and `use` | 7–37 | Declare the 23 sibling files and import library names |
| `VERSION`, `INDEX` | 39–40 | Version from `Cargo.toml`; the whole web page baked in at build time |
| `struct App` | 42–47 | The program's state: data folder, open database, file name, user |
| `enum Out` | 49–52 | What a route returns: JSON, or a file to download |
| `es` | 54–56 | Turn any error into text |
| `qj` | 58–78 | Run a SELECT and return rows as JSON objects |
| `s`, `i`, `ids` | 80–92 | Read a text, a number, or a list of ids out of a JSON body |
| `money` | 94–116 | Paise to rupees text with Indian digit grouping |
| `slug` | 118–126 | Client name to a safe file-name stem |
| `impl App` | 128–192 | Paths, audit, settings, `open`, tally config |
| `import` | 196–391 | Take an uploaded file and store its rows (JSON returns, bank, registers) |
| `anchor_balances` | 395–430 | Derive opening and closing balances from a statement |
| `bank_accounts`, `bank_account_set` | 432–467 | List bank ledgers; save opening/closing by hand |
| `insert_doc` | 469–476 | Insert one document row |
| `Memory`, `Loaded`, `load_rules` | 480–503 | Load rules, accepted precedents and global rules for the classifier |
| `learner_eval` | 505–537 | Offline score of how well the classifier agrees with people |
| `reclassify` | 539–556 | Re-run the classifier on rows nobody fixed |
| `Seen`, `learn` | 561–594 | Turn repeated corrections into proposals |
| `decide_proposal` | 598–626 | Accept, reject, or promote one proposal |
| `proposal_preview` | 629–646 | Proposals with how many rows each would cover |
| `mine_proposals` | 651–688 | Bulk proposals for Suspense groups |
| `rule_test` | 691–697 | Live preview of a rule |
| `bank_set` | 700–727 | A person sets the ledger of bank rows |
| `Built`, `ledger_cache`, `build` | 731–822 | Build one voucher from one record and list its problems |
| `zoho_json` | 824–831 | A voucher as a Zoho journal body |
| `post` | 833–1136 | Post, or export, a list of records |
| `recon_run`, `RECON_SQL`, `recon_decide` | 1140–1252 | GSTR-2B reconciliation run and the decisions on its lines |
| `tx`, `mx`, `report` | 1256–1353 | Report sheets R1–R15 |
| `dmy` | 1355–1357 | ISO date to dd-mm-yyyy |
| `rp_statement` | 1362–1484 | R10 Receipts and Payments statement |
| `report_meta`, `report_json` | 1486–1530 | Report header lines; sheets as JSON for the screen |
| `redact` | 1534–1577 | Mask personal data before anything goes to an AI |
| `state` | 1581–1634 | Everything the screen needs at start and after each change |
| `SETTABLE` | 1636 | The settings a person may change |
| `route` | 1638–2016 | The big match on (method, path); see the route table |
| `S_*` consts, `demo` | 2020–2057 | The demo workspace |
| `pct_decode`, `split_url`, `ct_eq` | 2061–2096 | URL decoding and a constant-time text comparison |
| `data_cfg_path`, `writable`, `data_dir` | 2099–2130 | Where the data folder is |
| `open_window` | 2132–2157 | Open the app in Edge or the browser |
| `machine_key` | 2161–2180 | The database key for this Windows user |
| `main` | 2182–2283 | Program start and the request loop |
| `show` | 2286–2293 | Show the window |
| `mod shell` | 2295–2318 | The Tauri window (Windows only) |


### prototype/src/main.rs: file header, modules, App and Out (lines 1–52)

**Purpose:** `// declare the program's pieces and the two types every request passes through`

**Flow:**
```
 Rust compiler reads main.rs
    │ mod x;  ──► also reads src/x.rs (23 files)
    │ use …;  ──► short names for library items
    │ const INDEX = include_str!(index.html built by build.rs)
    ▼
 struct App  (one value for the whole run)      enum Out  (what a route returns)
```

**Code (verbatim, lines 1–50 of prototype/src/main.rs):**

```rust
// Release builds on Windows open no console window: the Tauri window is the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! VoucherFlow prototype. A local server bound to 127.0.0.1 on a random port, opened in a
//! Tauri (WebView2) window on Windows. Every API call carries a per-session token; the Host header is checked.
//! Data lives in %LOCALAPPDATA%\VoucherFlow: one SQLite workspace (.vfw) per client.

mod ai;
mod bankx;
mod chain;
mod erase;
mod gstin;
mod classify;
mod coa;
mod coa_data;
mod cred;
mod db;
mod firm;
mod gst;
mod ledmap;
mod masters;
mod itref;
mod ocr;
mod parse;
mod pdf;
mod pdfbank;
mod portal;
mod recon;
mod report;
mod split;
mod tally;
mod v3;
mod v5;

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
```

> Beta 1.5: three new modules, `chain`, `erase` and `gstin`, are declared here. Their code is in Part 8.

**How it works, part by part:**
1. `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]` — a file-wide attribute (`#!`). On a Windows release build it marks the program as a window program, so no black console window opens.
2. `//!` lines — documentation for the whole program. They say the server is bound to `127.0.0.1` (this PC only), uses a per-session token and checks the Host header.
3. `mod ai; … mod v5;` — 23 modules, one per file in `src/`. Each file is its own namespace; its `pub` items are reached as `parse::read_bank`, `db::audit`, and so on.
4. `use parse::Paise;` — `Paise` is a type alias for `i64` defined in `parse.rs`. `use rusqlite::{params, types::ValueRef, Connection, OptionalExtension};` — braces import several names from one path.
5. `const VERSION: &str = env!("CARGO_PKG_VERSION");` — `env!` reads an environment variable at compile time; Cargo sets this one from `Cargo.toml` (`0.5.0-beta.1`).
6. `include_str!(concat!(env!("OUT_DIR"), "/index.html"))` — reads the HTML file that `build.rs` produced and stores it as text inside the program. This is how the front end ships without a web server.
7. `struct App { dir, conn: Option<Connection>, file, actor }` — `conn` is `None` until a client is opened; many routes begin with `app.c()?` to demand one.
8. `enum Out { J(Value), File(&'static str, String, Vec<u8>) }` — a route returns either `J` (JSON) or `File` (content type, file name, bytes). `Value` is serde_json's "any JSON" type.

**To change it safely:**
- Adding a new `.rs` file means adding a `mod name;` line here, or the compiler ignores the file.
- `INDEX` is rebuilt by `build.rs`; edit `ui/index.html` (which `build.rs` completes by inlining the fonts), not the output.


### prototype/src/main.rs: es and qj (lines 54–78)

**Purpose:** `// turn any error into text, and run a SELECT into a list of JSON rows`

**Flow:**
```
 qj(conn, sql, params)
    prepare SQL ──► remember column names
    for each row: for each column ──► NULL/int/real/text/blob ──► JSON value ──► object {name: value}
    ──► Vec of objects (or an error text)
```

**Code (verbatim, lines 57–81 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `fn es<E: std::fmt::Display>(e: E) -> String { e.to_string() }` — a generic function. `<E: Display>` means "any type E that can be shown as text". It exists so that `.map_err(es)` can turn any library error into the `String` error the program uses everywhere.
2. `p: &[&dyn rusqlite::ToSql]` — a slice of borrowed values of any type that SQLite can take as a parameter. `dyn` means "decided at run time". Callers write `&[&id]` or `&[]`.
3. `st.column_names().iter().map(|s| s.to_string()).collect()` — copy the column names into owned text; they label the JSON keys.
4. `st.query_map(p, |r| { … })` — run the query and call the closure once per row `r`.
5. `match r.get_ref(i)? { ValueRef::Null => Value::Null, ValueRef::Integer(x) => json!(x), … }` — look at the stored SQLite type and convert it. `Text(t)` arrives as bytes; `String::from_utf8_lossy` converts, replacing bad bytes. Blobs become null.
6. `m.insert(n.clone(), v);` — build a JSON object `{column: value}`. `Ok(Value::Object(m))` returns it as this row's result.
7. `rows.collect::<Result<Vec<_>, _>>().map_err(es)` — gather all rows into one `Vec`; if any row failed, the whole result is the error.

**To change it safely:**
- Used by almost every route. Note: integers stay integers, so money arrives at the screen in paise.


### prototype/src/main.rs: s, i and ids (lines 80–92)

**Purpose:** `// read a text, a number or a list of ids from a JSON body without failing`

**Flow:**
```
 body JSON {"ledger":"Rent","id":"12","ids":[1,2]}
   s(body,"ledger") ──► "Rent"       i(body,"id") ──► 12 (text "12" is parsed)       ids(body) ──► [1,2]
   missing or wrong type ──► "" / 0 / empty list
```

**Code (verbatim, lines 83–95 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `match v.get(k) { Some(Value::String(x)) => x.clone(), Some(Value::Number(n)) => n.to_string(), _ => String::new() }` — `v.get(k)` is an `Option`. The patterns look inside it; a number is turned into text, so a form that sends `5` or `"5"` both work.
2. `v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0)` — try as a number; failing that, read it as text and parse; failing that, 0. `and_then` chains steps that each may fail. `|| …` is a closure with no parameters.
3. `ids` — `as_array()` gives the JSON list; `filter_map(|x| x.as_i64())` keeps only the items that are integers; `unwrap_or_default()` gives an empty `Vec` if `ids` is absent.

**To change it safely:**
- These return defaults instead of errors on purpose; validate in the route when a missing value matters (for example `bank_set` rejects an empty ledger).


### prototype/src/main.rs: money and slug (lines 94–126)

**Purpose:** `// format paise in the Indian way, and make a safe file-name stem from a client name`

**Flow:**
```
 money(1234567890 paise) ──► rupees 12345678, paise 90
      ──► split off last 3 digits "678" ──► group the rest in pairs from the right "1,23,45"
      ──► "1,23,45,678.90"
 slug("Mannar & Co.") ──► "mannar_co"   (a–z, 0–9, single underscores, 48 chars at most, "client" if empty)
```

**Code (verbatim, lines 97–129 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `let (r, ps) = (a / 100, a % 100);` — integer division and remainder: rupees and paise. Paise are whole numbers, so there are no rounding errors.
2. `d.split_at(d.len() - 3)` — a tuple `(head, tail)` of the digits before and after the last three. Indian grouping is 3 digits, then pairs.
3. `while end > 0 { let start = end.saturating_sub(2); parts.push(&head[start..end]); end = start; }` — walk backwards two digits at a time. `saturating_sub` stops at 0 instead of going below. `&head[start..end]` is a slice of the text.
4. `parts.reverse(); format!("{},{}", parts.join(","), tail)` — put the pieces in order and join with commas.
5. `format!("{}{}.{:02}", if neg { "-" } else { "" }, g, ps)` — sign, rupees, dot, paise padded to two digits.
6. `slug` — `map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })` turns every other character into `_`; the next line splits on `_`, drops empty pieces and rejoins, so runs of `_` collapse. `.chars().take(48).collect()` limits the length.

**To change it safely:**
- `money` is for messages and CSV only. The Excel and PDF reports store paise as numbers; the screen formats them in the front end.
- `slug` forms client file names, so changing it will make the same client name produce a different file name.


### prototype/src/main.rs: impl App: paths, audit and settings (lines 128–158)

**Purpose:** `// the folder arithmetic of a client's files, and one-line shortcuts to the audit log and settings`

**Flow:**
```
 ws_path("acme_202627.vfw") ──► listed in client_folders.json? ──yes──► that folder / file
                                         │no
                                         ▼
                                  <data>/clients/ file
 client_root() ──► own folder, or the data folder    outbox() ──► <root>/outbox/<client>/ (created)
```

**Code (verbatim, lines 131–161 of prototype/src/main.rs):**

```rust
impl App {
    fn c(&self) -> Result<&Connection, String> {
        self.conn.as_ref().ok_or_else(|| "Open or create a client workspace first (C1).".to_string())
    }
    fn clients_dir(&self) -> PathBuf {
        self.dir.join("clients")
    }
    /// Clients kept in a folder of their own (for example a synced drive): workspace file name -> folder.
    fn client_folders(&self) -> HashMap<String, String> {
        std::fs::read_to_string(self.dir.join("client_folders.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    fn ws_path(&self, file: &str) -> PathBuf {
        match self.client_folders().get(file) {
            Some(f) => Path::new(f).join(file),
            None => self.clients_dir().join(file),
        }
    }
    /// Where the open client's outbox, inbox and backups live: its own folder, or the data folder.
    fn client_root(&self) -> PathBuf {
        self.client_folders().get(&self.file).map(PathBuf::from).unwrap_or_else(|| self.dir.clone())
    }
    fn outbox(&self) -> Result<PathBuf, String> {
        let d = self.client_root().join("outbox").join(self.file.trim_end_matches(".vfw"));
        std::fs::create_dir_all(&d).map_err(es)?;
        Ok(d)
    }
    fn audit(&self, action: &str, detail: &str) -> Result<(), String> {
        db::audit(self.c()?, &self.actor, action, detail).map_err(es)
    }
    fn meta(&self, k: &str) -> String {
        self.conn.as_ref().map(|c| db::meta_get(c, k)).unwrap_or_default()
```

**How it works, part by part:**
1. `impl App { … }` — methods of `App`. `&self` means "read the App"; `&mut self` (in `open`, next part) means "change it".
2. `fn c(&self) -> Result<&Connection, String>` — gives the open database or an error that the person sees. `self.conn.as_ref()` turns `&Option<Connection>` into `Option<&Connection>`; `.ok_or_else(|| …)` makes `None` into `Err` with a message. This is the guard behind every `app.c()?`.
3. `client_folders` — reads `client_folders.json`, a map from workspace file name to folder, for clients kept on another drive (for example a synced one). Each `.ok().and_then(…)` step turns a failure into `None`; `unwrap_or_default()` then gives an empty map.
4. `ws_path` — `match self.client_folders().get(file) { Some(f) => Path::new(f).join(file), None => self.clients_dir().join(file) }`. `join` builds a path with the right separator.
5. `client_root` — `.map(PathBuf::from).unwrap_or_else(|| self.dir.clone())`: the client's own folder, else the data folder. `PathBuf::from` used as a function in `map` converts text to a path.
6. `outbox` — makes the folder `<root>/outbox/<client without .vfw>` and returns it. `create_dir_all` makes parents too.
7. `audit` and `meta` — thin wrappers: `db::audit(self.c()?, &self.actor, action, detail)`. They save every caller from passing the connection and user.

**To change it safely:**
- Backups, outbox and inbox all hang off `client_root`; that is the single place that decides per-client folders (feature "data folder per client").


### prototype/src/main.rs: impl App: open, cfg and company (lines 160–192)

**Purpose:** `// open a client workspace, and read the settings that voucher building needs`

**Flow:**
```
 open("acme_202627.vfw")
   name has / or \ or does not end .vfw? ──► Err
   path exists? ──no──► Err "is not at …"
   db::open ──► ensure_meta ──► store connection and file name ──► audit "workspace.open" ──► remember in last_client
 cfg() ──► Cfg { fy, client state code (first 2 of GSTIN), ledger names led_* }
 company() ──► tally_company, or client_name when empty
```

**Code (verbatim, lines 163–195 of prototype/src/main.rs):**

```rust
    fn open(&mut self, file: &str) -> Result<(), String> {
        if file.contains(['/', '\\']) || !file.ends_with(".vfw") {
            return Err("Not a workspace file name".into());
        }
        let p = self.ws_path(file);
        if !p.exists() {
            return Err(format!("{file} is not at {}", p.display()));
        }
        let c = db::open(&p).map_err(es)?;
        db::ensure_meta(&c).map_err(es)?;
        self.conn = Some(c);
        self.file = file.into();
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
```

**How it works, part by part:**
1. `file.contains(['/', '\\']) || !file.ends_with(".vfw")` — refuse any name with a path separator. This stops a request from opening files outside the client folders. The array `['/', '\\']` is a set of characters to look for.
2. `format!("{file} is not at {}", p.display())` — `{file}` puts a variable in the text; `{}` takes the next argument. `display()` prints a path.
3. `let c = db::open(&p).map_err(es)?; db::ensure_meta(&c).map_err(es)?;` — open, then add any missing settings.
4. `self.conn = Some(c); self.file = file.into();` — the old connection (if any) is dropped, which closes it.
5. `std::fs::write(self.dir.join("last_client"), file).ok();` — remember the client for next start; `.ok()` ignores a failure to write.
6. `cfg` — `for (k, _) in db::META_DEFAULTS.iter().filter(|(k, _)| k.starts_with("led_"))` — pick every setting whose key starts `led_`. `led.insert(k.to_string(), db::meta_get(c, k))` builds a map from setting to ledger name.
7. `client_state: … .chars().take(2).collect()` — the first two characters of the GSTIN are the state code; Tally needs it to decide IGST or CGST+SGST.
8. `company` — returns the Tally company name; if blank, the client name.

**To change it safely:**
- `open` is the only place where `conn` becomes `Some`. `tally::Cfg` is defined in `tally.rs`; add a field there before adding it here.


### prototype/src/main.rs: import (1 of 5): checks and duplicate guard (lines 194–225)

**Purpose:** `// refuse empty, huge or already-imported files, and send rule and query files to their own importers`

**Flow:**
```
 uploaded file (name, kind, force?, bytes)
     │
     ▼
 empty? / over 40 MB? ──► error
     │
 SHA-256 of bytes ──► same hash already imported (status ok)? ──yes, not forced──► reply "duplicate" + batch number
     │no
     ▼
 name ends .vfrules ──► v3::import_rules       name contains .vfq ──► v3::import_vfq
     │ otherwise
     ▼
 read the two default ledger names ──► continue (parts 2–5)
```

**Code (verbatim, lines 197–228 of prototype/src/main.rs):**

```rust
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
    if lower.ends_with(".vfrules") {
        return v3::import_rules(app, body);
    }
    if lower.contains(".vfq") {
        return v3::import_vfq(app, body);
    }
    let mut notes: Vec<String> = vec![];
    let mut skipped: Vec<String> = vec![];
    let actor = app.actor.clone();
    let led_sales = db::meta_get(c, "led_sales");
    let led_purchase = db::meta_get(c, "led_purchase");

```

**How it works, part by part:**
1. `fn import(app: &mut App, q: &HashMap<String, String>, body: &[u8]) -> Result<Value, String>` — `q` holds the URL query (`?name=…&kind=…`), `body` the raw file bytes. `&mut App` is needed because `app.audit` writes.
2. `let c = app.c()?;` — the open connection, borrowed for the whole function.
3. `q.get("name").cloned().unwrap_or_else(|| "upload".into())` — `get` returns `Option<&String>`; `cloned()` copies it; the closure supplies a default. Same pattern for `kind`.
4. `q.get("force").map(|x| x == "1").unwrap_or(false)` — `force` is true only when the URL says `force=1`.
5. `body.len() > 40 * 1024 * 1024` — 40 MB limit (the server reads at most 41 MB).
6. `if let Some((id, ts)) = c.query_row(…).optional().map_err(es)? { if !force { return Ok(json!({"duplicate": true, …})); } }` — look for a past import with the same `sha256`. A duplicate is not an error: the function returns a normal JSON answer with `duplicate: true` and the front end asks whether to import anyway.
7. `lower.ends_with(".vfrules")` — `.vfrules` files carry classification rules; `.vfq` files carry query-register replies. Both are handled in `v3.rs` and the function returns at once with `return v3::import_rules(app, body);`.
8. `let actor = app.actor.clone();` — a copy of the user name, so that later code can use `app` mutably while `actor` is still available.

**To change it safely:**
- The duplicate guard is the reason the same GSTR-2B is not loaded twice. Tests for import live in the integration tests folder (`prototype/tests`).


### prototype/src/main.rs: import (2 of 5): GSTR-2B and GSTR-1 JSON (lines 226–276)

**Purpose:** `// read a GST portal JSON download into document rows`

**Flow:**
```
 .json file ──► parse JSON ──► detect_json: GSTR-2B or GSTR-1?   neither ──► error
        │
        ├─ 2B: read_gstr2b ──► docs + notes (+ "Return period …")
        └─ 1 : read_gstr1  ──► docs + notes
        ▼
 INSERT import_batch ──► for each doc:
      party blank but GSTIN known? ──► copy the party name from an earlier row
      pick doc kind: gstr2b | g1amend (1A or amended) | sales (b2b, b2cl, exp, cdnr, cdnur) | g1sum
      sales without ledger ──► default sales ledger
      insert_doc
 notes about missing party names ──► audit "import" ──► reply {batch, kind, rows, skipped, notes}
```

**Code (verbatim, lines 229–284 of prototype/src/main.rs):**

```rust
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
            (d, n, "gstr1")
        };
        let is_1a = lower.contains("gstr1a") || lower.contains("gstr-1a") || lower.contains("_1a");
        if is_1a {
            notes.push("GSTR-1A file: every record kept as an amendment (R11), not posted".into());
        }
        kind = k.into();
        notes.extend(n);
        c.execute("INSERT INTO import_batch(ts,actor,kind,file_name,sha256,rows_read,rows_skipped,notes,status) VALUES(?1,?2,?3,?4,?5,?6,0,?7,'ok')", params![db::now(), actor, kind, name, sha, docs.len() as i64, notes.join("; ")]).map_err(es)?;
        let bid = c.last_insert_rowid();
        let mut need_party = 0;
        for mut d in docs {
            if d.party.is_empty() && !d.gstin.is_empty() {
                d.party = c.query_row("SELECT party FROM doc WHERE gstin=?1 AND party<>'' ORDER BY id DESC LIMIT 1", [&d.gstin], |r| r.get(0)).optional().map_err(es)?.unwrap_or_default();
                if d.party.is_empty() {
                    if let Some(rec) = gstin::cached(&d.gstin) {
                        d.party = gstin::party_name(c, &rec);
                    }
                }
                if d.party.is_empty() && matches!(d.sec.as_str(), "b2b" | "cdnr" | "") {
                    need_party += 1;
                }
            }
            let dk = if doc_kind != "gstr1" {
                doc_kind
            } else if is_1a || d.sec.ends_with('a') {
                "g1amend"
            } else if ["b2b", "b2cl", "exp", "cdnr", "cdnur"].contains(&d.sec.as_str()) {
                "sales"
            } else {
                "g1sum"
            };
            if dk == "sales" && d.ledger.is_empty() {
                d.ledger = led_sales.clone();
            }
            insert_doc(c, bid, dk, &d)?;
        }
        if need_party > 0 {
            notes.push(format!("{need_party} document(s) have no party name: fill it in P1 before posting"));
            c.execute("UPDATE import_batch SET notes=?1 WHERE id=?2", params![notes.join("; "), bid]).map_err(es)?;
        }
        app.audit("import", &format!("batch {bid} {kind} {name} sha256 {sha}"))?;
        return Ok(json!({"batch": bid, "kind": kind, "rows": c.query_row("SELECT rows_read FROM import_batch WHERE id=?1",[bid],|r|r.get::<_,i64>(0)).map_err(es)?, "skipped": skipped, "notes": notes}));
    }
```

> Beta 1.5: when a GSTR-1 document has no party name, the import takes the name from the firm name table (`gstin::cached`).

**How it works, part by part:**
1. `serde_json::from_slice(body).map_err(|e| format!("Not valid JSON: {e}"))?` — parse the bytes into a `Value`. The closure builds a readable message.
2. `parse::detect_json(&v).ok_or("JSON is neither … found)")?` — `detect_json` returns `Option<&str>`; `ok_or` makes `None` an error. The text is a `&str` and the function's error type is `String`; `?` converts it through `From`.
3. `let (docs, n, doc_kind) = if k == "gstr2b" { … (d, n, "gstr2b") } else { … (d, n, "gstr1") };` — an `if` that produces a tuple. Each branch calls its own reader in `parse.rs`.
4. `let mut n = n; if !period.is_empty() { n.insert(0, …) }` — shadowing: a new `n` that may be changed. `insert(0, …)` puts the return period first in the notes.
5. `lower.contains("gstr1a") || …` — a GSTR-1A file is kept as amendments only (R11), never as sales.
6. `kind = k.into(); notes.extend(n);` — `extend` appends one list to another.
7. `c.execute("INSERT INTO import_batch(…) VALUES(?1,…)", params![db::now(), actor, kind, name, sha, docs.len() as i64, notes.join(…)])` — one batch row; `bid = c.last_insert_rowid()` is its new id. `as i64` converts a length to a 64-bit integer.
8. `for mut d in docs { … }` — `mut d` lets the loop change each document. `docs` is moved into the loop and cannot be used afterwards.
9. `d.party = c.query_row("SELECT party FROM doc WHERE gstin=?1 AND party<>'' ORDER BY id DESC LIMIT 1", …).optional().map_err(es)?.unwrap_or_default();` — GSTR-2B often lacks a trade name; reuse one from an earlier document of the same GSTIN.
10. `matches!(d.sec.as_str(), "b2b" | "cdnr" | "")` — a macro that is true when the value fits any listed pattern; `|` means "or".
11. `let dk = if doc_kind != "gstr1" { doc_kind } else if … { "g1amend" } else if [...].contains(&d.sec.as_str()) { "sales" } else { "g1sum" };` — the GSTR-1 section decides the kind: invoice-level sections (`b2b`, `b2cl`, `exp`, `cdnr`, `cdnur`) become `sales`; summary sections become `g1sum`.
12. `insert_doc(c, bid, dk, &d)?;` — store. `return Ok(json!({…}))` ends the function with a summary; the later parts handle other file types.

**To change it safely:**
- A new GSTR-1 section means a change to this list, to `parse::read_gstr1`, and to the readers in `gst.rs`.
- `skipped` is declared `mut` earlier and is empty on this path; it is returned for the benefit of the screen.


### prototype/src/main.rs: import (3 of 5): bank statement, reading the file (lines 278–331)

**Purpose:** `// read a bank statement from CSV, Excel, PDF or an image, and check that the balance carries`

**Flow:**
```
 not JSON ──► PDF/image? preset? kind=bank? or file reads as a bank file? ──no──► (part 5: registers)
     │yes
     ▼
 account name (default "Bank Account")
     ├ image ──► OCR text            ├ PDF ──► text pages (OCR if scanned)  ──► pdfbank::read
     └ CSV/Excel ──► parse::read_bank_with(name, bytes, swap, preset)
     ▼
 notes: preset used? OCR used? PDF balance rule?
 looks_swapped and not told "as read"? ──► reply {swapped:true, message} (person chooses)
 notes: balance carries / breaks / no balance column
 no preset ──► firm::learn_profile (remember this bank's layout when it read cleanly)
```

**Code (verbatim, lines 286–339 of prototype/src/main.rs):**

```rust
    let is_pdf = lower.ends_with(".pdf");
    let is_img = [".png", ".jpg", ".jpeg"].iter().any(|x| lower.ends_with(x));
    let preset = match q.get("preset").filter(|p| !p.trim().is_empty()) {
        Some(n) => Some(v3::preset(app, n)?),
        None => None,
    };
    let is_bank = is_pdf || is_img || preset.is_some() || kind == "bank" || (kind == "auto" && parse::read_bank(&name, body, false).is_ok());
    if is_bank {
        let account = q.get("account").cloned().filter(|a| !a.trim().is_empty()).unwrap_or_else(|| "Bank Account".into());
        let swap = q.get("swap").map(|x| x == "1").unwrap_or(false);
        let mut ocr_used = false;
        let mut head_text = String::new();
        let br = if is_pdf || is_img {
            let (pages, ocr) = if is_img { (vec![ocr::file_text(body)?], true) } else { pdfbank::text(body, q.get("pwd").map(|x| x.as_str()).unwrap_or(""))? };
            ocr_used = ocr;
            head_text = pages.first().cloned().unwrap_or_default();
            pdfbank::read(&pages)?
        } else {
            if lower.ends_with(".csv") || lower.ends_with(".txt") {
                head_text = String::from_utf8_lossy(&body[..body.len().min(8192)]).to_string();
            }
            parse::read_bank_with(&name, body, swap, preset.as_ref())?
        };
        if let Some(p) = &preset {
            notes.push(format!("Read with bank format '{}'", p.name));
        }
        if ocr_used {
            notes.push("Scanned statement read by OCR on this PC: check each row against the image before posting. The balance check below shows rows that did not read cleanly".into());
        }
        if is_pdf || is_img {
            notes.push("PDF statement: withdrawal or deposit read from the running balance".into());
        }
        if br.looks_swapped && q.get("as_read").map(|x| x != "1").unwrap_or(true) {
            let flipped = parse::read_bank_with(&name, body, true, preset.as_ref())?.balance_breaks.len();
            return Ok(json!({"swapped": true, "message": format!("The running balance does not carry at {} row(s) as the file is read. With the withdrawal and deposit columns swapped, it does not carry at {flipped} row(s). The column headings are probably the wrong way round.", br.balance_breaks.len())}));
        }
        skipped = br.skipped.clone();
        if swap {
            notes.push("Withdrawal and deposit columns swapped on import, as instructed".into());
        }
        if !br.has_balance {
            notes.push("No running balance column: balance continuity not checked".into());
        } else if br.balance_breaks.is_empty() {
            notes.push("Balance carries row to row".into());
        } else {
            notes.push(format!("Balance does not carry at {} row(s): {:?}", br.balance_breaks.len(), br.balance_breaks.iter().take(10).collect::<Vec<_>>()));
        }
        if preset.is_none() {
            let kind = if ocr_used { "ocr" } else if is_pdf { "pdf" } else { "csv" };
            let clean_read = br.has_balance && br.balance_breaks.is_empty() && !br.rows.is_empty();
            if let Some(n) = firm::learn_profile(app, &head_text, &account, kind, &name, br.rows.len(), clean_read) {
                notes.push(n);
            }
        }
```

**How it works, part by part:**
1. `[".png", ".jpg", ".jpeg"].iter().any(|x| lower.ends_with(x))` — true if the name ends with any listed extension.
2. `match q.get("preset").filter(|p| !p.trim().is_empty()) { Some(n) => Some(v3::preset(app, n)?), None => None }` — a saved bank-format preset, if the URL names one. The `?` inside `Some(…)` returns an error early.
3. `let is_bank = is_pdf || is_img || preset.is_some() || kind == "bank" || (kind == "auto" && parse::read_bank(&name, body, false).is_ok());` — with kind `auto`, the file is tried as a bank statement first; if it reads, it is one.
4. `let (pages, ocr) = if is_img { (vec![ocr::file_text(body)?], true) } else { pdfbank::text(body, pwd)? };` — both branches give the same tuple shape: text per page, and whether OCR was needed. `pwd` is the PDF password if the person supplied one.
5. `head_text = pages.first().cloned().unwrap_or_default();` — the first page's text is kept to recognise the bank's layout later.
6. `parse::read_bank_with(&name, body, swap, preset.as_ref())?` — `preset.as_ref()` turns `&Option<Preset>` into `Option<&Preset>`. `swap` flips the withdrawal and deposit columns.
7. `if br.looks_swapped && q.get("as_read").map(|x| x != "1").unwrap_or(true)` — if the running balance only carries when the columns are swapped, stop and ask. The message gives the number of break rows for both readings.
8. `br.balance_breaks.iter().take(10).collect::<Vec<_>>()` and `{:?}` — print the first ten row numbers in debug form.
9. `firm::learn_profile(app, &head_text, &account, kind, &name, br.rows.len(), clean_read)` — when no preset was used and the read was clean (balance column present, no breaks, rows found), the layout is remembered as a bank profile. It returns `Option<String>`, a note to show.

**To change it safely:**
- The balance check is what protects against a mis-read PDF; keep the "balance carries" note in any new reader.
- `br` is a `parse::BankRead`; its fields (`rows`, `skipped`, `has_balance`, `balance_breaks`, `looks_swapped`) are defined in `parse.rs`.


### prototype/src/main.rs: import (4 of 5): bank statement, storing rows (lines 332–365)

**Purpose:** `// store each bank row with its first classification, flag repeats and breaks, then refresh derived data`

**Flow:**
```
 INSERT import_batch (kind bank) ──► load_rules
 for each row:
     same date/amount/narration in an earlier import? ──► flag
     balance break at this row?                       ──► flag
     classify::resolve ──► INSERT bank row with ledger, vtype, basis, rule_id, flags
 notes ──► anchor_balances ──► bankx::refresh (auditor flags) ──► split::apply_rules
 UPDATE batch notes ──► audit ──► reply
```

**Code (verbatim, lines 340–379 of prototype/src/main.rs):**

```rust
        c.execute("INSERT INTO import_batch(ts,actor,kind,account,file_name,sha256,rows_read,rows_skipped,check_result,notes,status) VALUES(?1,?2,'bank',?3,?4,?5,?6,?7,?8,?9,'ok')", params![db::now(), actor, account, name, sha, br.rows.len() as i64, skipped.len() as i64, if br.balance_breaks.is_empty() { "ok" } else { "breaks" }, notes.join("; ")]).map_err(es)?;
        let bid = c.last_insert_rowid();
        let (rules, memory, global, lib) = load_rules(c)?;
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
            let h = classify::resolve(&r.narr, r.debit > 0, &rules, &memory, &global, lib);
            c.execute(
                "INSERT INTO bank(batch_id,account,src_row,txn_date,narr,reference,debit,credit,balance,ledger,vtype,basis,rule_id,flag) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![bid, account, r.src_row as i64, r.date, r.narr, r.reference, r.debit, r.credit, r.balance, h.ledger, h.vtype, h.basis, h.rule_id, flags.join("; ")],
            )
            .map_err(es)?;
        }
        if dups > 0 {
            notes.push(format!("{dups} row(s) look like repeats of an earlier import"));
        }
        notes.extend(anchor_balances(c, &account, bid, &br)?);
        let flagged = bankx::refresh(c)?;
        split::apply_rules(c)?;
        if flagged > 0 {
            notes.push(format!("{flagged} row(s) in this workspace carry auditor flags (R14)"));
        }
        c.execute("UPDATE import_batch SET notes=?1 WHERE id=?2", params![notes.join("; "), bid]).map_err(es)?;
        app.audit("import", &format!("batch {bid} bank {account} {name} sha256 {sha} rows {}", br.rows.len()))?;
        if chain::is_on(c, "C1") {
            match chain::run(app, "C1", "import") {
                Ok(r) => notes.push(format!("Chain C1 ran (run {}): {}", r["id"], s(&r, "summary"))),
                Err(e) => notes.push(format!("Chain C1 did not run: {e}")),
            }
        }
        return Ok(json!({"batch": bid, "kind": "bank", "rows": br.rows.len(), "skipped": skipped, "notes": notes}));
    }
```

> Beta 1.5: after a bank import, chain C1 runs if its switch is on. The import note says whether it ran.

**How it works, part by part:**
1. The `INSERT INTO import_batch(…)` stores the file, hash, row counts and the balance-check result; `bid` is the new batch id.
2. `let (rules, memory, global, lib) = load_rules(c)?;` — load the classifier inputs once, outside the loop.
3. `for r in &br.rows { … }` — `&br.rows` borrows the list so `br` can still be used after the loop.
4. `let dup: Option<i64> = c.query_row("SELECT id FROM bank WHERE account=?1 AND txn_date=?2 AND debit=?3 AND credit=?4 AND narr=?5 AND batch_id<>?6 LIMIT 1", …)` — a row with the same date, amounts and narration in an earlier batch is likely a repeat from an overlapping statement. It is flagged, not dropped.
5. `br.balance_breaks.contains(&r.src_row)` — flag rows where the running balance does not continue from the row above.
6. `classify::resolve(&r.narr, r.debit > 0, …)` — a debit is a row whose debit amount is above zero. The result `h` gives ledger, voucher type, basis and rule id.
7. `flags.join("; ")` — all flags for the row as one text column.
8. `.map_err(es)?` on every `execute` — a database failure stops the import and returns the message.
9. `notes.extend(anchor_balances(c, &account, bid, &br)?);` — opening and closing balance (next part).
10. `bankx::refresh(c)?` returns how many rows carry auditor flags (R14); `split::apply_rules(c)?` applies saved split rules.
11. The final `UPDATE import_batch SET notes=…` writes the notes after all of the above. `app.audit("import", …)` records the file hash, so the trail shows exactly which file was loaded.

**To change it safely:**
- Each row is its own `INSERT`; for very large statements wrapping the loop in one transaction would be faster. Tests in `prototype/tests` cover import end to end.
- The `basis` written here (`Rule 7`, `Memory 3×`, `Unmatched`) is what `reclassify` later reads to decide whether a person has touched the row.


### prototype/src/main.rs: import (5 of 5): sales and purchase registers (lines 367–391)

**Purpose:** `// read a sales or purchase register file into document rows`

**Flow:**
```
 not bank, not JSON ──► kind must be sales or purchase, else error
 parse::read_register ──► docs + skipped rows
 INSERT import_batch ──► for each doc:
      no ledger? ──► default sales or purchase ledger      GSTIN fails check digit? ──► count
      insert_doc
 note about bad GSTINs ──► audit ──► reply {batch, kind, rows, skipped, notes}
```

**Code (verbatim, lines 381–405 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `if kind != "sales" && kind != "purchase" { return Err(…) }` — a file that is neither a bank statement nor a register must be told what it is.
2. `let (docs, sk) = parse::read_register(&name, body)?; skipped = sk;` — `skipped` was declared earlier as an empty list; here it is replaced by the reader's list of rows it could not read.
3. `for mut d in docs { if d.ledger.is_empty() { d.ledger = if kind == "sales" { led_sales.clone() } else { led_purchase.clone() }; } … }` — a register without a ledger column gets the client's default ledger.
4. `!parse::gstin_ok(&d.gstin)` — a GSTIN's last character is a check digit; failures are counted, not rejected.
5. `insert_doc(c, bid, &kind, &d)?;` — `&kind` borrows the `String` as `&str`.
6. The function's last expression, `Ok(json!({…}))` has no `return` and no `;`: it is the value of the function.

**To change it safely:**
- Columns a register file may have are recognised in `parse.rs`; this function only decides defaults and counts.


### prototype/src/main.rs: anchor_balances (lines 393–430)

**Purpose:** `// set the opening and closing balance of a bank ledger from the statement, without overriding what a person entered`

**Flow:**
```
 ensure bank_account row ──► read opening, closing source/date, count of earlier rows
 no rows in the statement? ──► return
 first statement for this account:
     first row has a balance, no opening yet ──► opening = balance − credit + debit (stored, noted)
     both known ──► differ by more than 1 paisa? ──► note + flag the first row ; else "agrees"
     no balance at all ──► note "enter opening in B3"
 last row has balance, closing not "entered", and this row is the latest ──► closing = last balance
```

**Code (verbatim, lines 407–444 of prototype/src/main.rs):**

```rust
/// Opening balance anchors the first row of the first statement only: first balance - opening = first row's net movement.
/// The stated closing balance follows the latest statement row unless a person entered it.
fn anchor_balances(c: &Connection, account: &str, bid: i64, br: &parse::BankRead) -> Result<Vec<String>, String> {
    let mut notes = vec![];
    c.execute("INSERT OR IGNORE INTO bank_account(account, updated) VALUES(?1, ?2)", params![account, db::now()]).map_err(es)?;
    let (opening, closing_src, closing_date): (Option<i64>, Option<String>, Option<String>) = c
        .query_row("SELECT opening, closing_source, closing_date FROM bank_account WHERE account=?1", [account], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(es)?;
    let earlier: i64 = c.query_row("SELECT COUNT(*) FROM bank WHERE account=?1 AND batch_id<>?2", params![account, bid], |r| r.get(0)).map_err(es)?;
    let (Some(first), Some(last)) = (br.rows.first(), br.rows.last()) else { return Ok(notes) };
    if earlier == 0 {
        match (first.balance, opening) {
            (Some(b), None) => {
                let implied = b - first.credit + first.debit;
                c.execute("UPDATE bank_account SET opening=?1, opening_date=?2, opening_source='first row of statement', updated=?3 WHERE account=?4", params![implied, first.date, db::now(), account]).map_err(es)?;
                notes.push(format!("Opening balance {} taken from the first row; change it in B3 if the statement does not start the year", money(implied)));
            }
            (Some(b), Some(o)) => {
                let implied = b - first.credit + first.debit;
                if (implied - o).abs() > 1 {
                    notes.push(format!("Opening balance entered ({}) does not agree with the first row ({}): difference {}", money(o), money(implied), money(implied - o)));
                    c.execute("UPDATE bank SET flag=TRIM(COALESCE(flag,'')||CASE WHEN COALESCE(flag,'')='' THEN '' ELSE '; ' END||?1) WHERE batch_id=?2 AND src_row=?3", params![format!("Opening balance entered does not agree with this row by {}", money(implied - o)), bid, first.src_row as i64]).map_err(es)?;
                } else {
                    notes.push("Opening balance agrees with the first row".into());
                }
            }
            (None, None) => notes.push("No running balance: enter the opening balance in B3".into()),
            (None, Some(_)) => {}
        }
    }
    if let Some(b) = last.balance {
        let later = closing_date.as_deref().map(|d| last.date.as_str() >= d).unwrap_or(true);
        if closing_src.as_deref() != Some("entered") && later {
            c.execute("UPDATE bank_account SET closing=?1, closing_date=?2, closing_source='last row of statement', updated=?3 WHERE account=?4", params![b, last.date, db::now(), account]).map_err(es)?;
        }
    }
    Ok(notes)
}
```

**How it works, part by part:**
1. `INSERT OR IGNORE INTO bank_account(account, updated)` — make sure the ledger has a row.
2. `let (opening, closing_src, closing_date): (Option<i64>, Option<String>, Option<String>) = c.query_row(…)` — the three values read may each be missing (NULL), hence `Option`. The type is written out because the closure `|r| Ok((r.get(0)?, …))` cannot guess it.
3. `let (Some(first), Some(last)) = (br.rows.first(), br.rows.last()) else { return Ok(notes) };` — a `let … else` with a tuple pattern: if either is `None` (no rows) leave early with the notes so far.
4. `earlier == 0` — only the first statement of an account sets the opening balance.
5. `match (first.balance, opening) { (Some(b), None) => …, (Some(b), Some(o)) => …, (None, None) => …, (None, Some(_)) => {} }` — matching a pair covers all four combinations; the compiler would refuse the code if one were missing.
6. `let implied = b - first.credit + first.debit;` — the balance after the first row minus its net movement is the balance before it: the opening balance.
7. `(implied - o).abs() > 1` — allow one paisa of difference.
8. The `UPDATE bank SET flag=TRIM(COALESCE(flag,'')||CASE WHEN COALESCE(flag,'')='' THEN '' ELSE '; ' END||?1) …` — append a flag to the first row without losing an earlier flag. `COALESCE(x,'')` turns NULL into empty text.
9. `closing_date.as_deref().map(|d| last.date.as_str() >= d).unwrap_or(true)` — `as_deref` turns `Option<String>` into `Option<&str>`. Dates are ISO text (`2026-04-30`), which sorts correctly as plain text, so `>=` compares dates.
10. `closing_src.as_deref() != Some("entered") && later` — never overwrite a closing balance that a person typed.

**To change it safely:**
- R10 (`rp_statement`) depends on these numbers. `bank_account_set` is where a person overrides them.


### prototype/src/main.rs: bank_accounts, bank_account_set and insert_doc (lines 432–476)

**Purpose:** `// list the bank ledgers with their totals, let a person enter balances, and insert one document row`

**Flow:**
```
 bank_accounts ──► one SQL: every account from bank_account ∪ bank, with row count, receipts, payments,
                   implied opening, first and last date
 bank_account_set(body): account, opening (required), closing, opening_date, note
      validate amounts and date ──► UPSERT opening (source "entered") ──► closing ──► audit before/after
 insert_doc ──► INSERT INTO doc (29 columns) with PAN taken from the GSTIN
```

**Code (verbatim, lines 446–490 of prototype/src/main.rs):**

```rust
fn bank_accounts(c: &Connection) -> Result<Vec<Value>, String> {
    qj(c, "WITH a AS (SELECT account FROM bank_account UNION SELECT DISTINCT account FROM bank)
        SELECT a.account, x.opening, x.opening_date, x.opening_source, x.closing, x.closing_date, x.closing_source, COALESCE(x.note,'') note,
          (SELECT COUNT(*) FROM bank b WHERE b.account=a.account) n,
          (SELECT COALESCE(SUM(credit),0) FROM bank b WHERE b.account=a.account) receipts,
          (SELECT COALESCE(SUM(debit),0) FROM bank b WHERE b.account=a.account) payments,
          (SELECT balance - credit + debit FROM bank b WHERE b.account=a.account AND balance IS NOT NULL ORDER BY txn_date, batch_id, src_row LIMIT 1) implied,
          (SELECT MIN(txn_date) FROM bank b WHERE b.account=a.account) f,
          (SELECT MAX(txn_date) FROM bank b WHERE b.account=a.account) t
        FROM a LEFT JOIN bank_account x ON x.account=a.account ORDER BY a.account", &[])
}

fn bank_account_set(app: &App, body: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let account = s(body, "account");
    if account.trim().is_empty() {
        return Err("Give the bank ledger name".into());
    }
    let parse_amt = |k: &str| -> Result<Option<i64>, String> {
        let t = s(body, k);
        if t.trim().is_empty() { Ok(None) } else { parse::amt(&t).map(Some).ok_or(format!("'{t}' is not an amount")) }
    };
    let opening = parse_amt("opening")?.ok_or("Give the opening balance. Write 0 if the account opened during the year.")?;
    let closing = parse_amt("closing")?;
    let od = s(body, "opening_date");
    let od = if od.trim().is_empty() { String::new() } else { parse::date(&od).ok_or(format!("'{od}' is not a date"))? };
    let before = qj(c, "SELECT opening, closing FROM bank_account WHERE account=?1", &[&account])?;
    c.execute("INSERT OR IGNORE INTO bank_account(account) VALUES(?1)", [&account]).map_err(es)?;
    c.execute("UPDATE bank_account SET opening=?1, opening_date=NULLIF(?2,''), opening_source='entered', note=?3, updated=?4 WHERE account=?5", params![opening, od, s(body, "note"), db::now(), account]).map_err(es)?;
    if let Some(cl) = closing {
        c.execute("UPDATE bank_account SET closing=?1, closing_source='entered' WHERE account=?2", params![cl, account]).map_err(es)?;
    }
    let was = before.first().map(|b| format!("opening {} closing {}", money(i(b, "opening")), money(i(b, "closing")))).unwrap_or_else(|| "new".into());
    app.audit("bank.balances", &format!("{account}: was {was}; now opening {}{}", money(opening), closing.map(|x| format!(" closing {}", money(x))).unwrap_or_default()))?;
    Ok(json!({"message": "Saved"}))
}

fn insert_doc(c: &Connection, bid: i64, kind: &str, d: &parse::Doc) -> Result<(), String> {
    c.execute(
        "INSERT INTO doc(batch_id,kind,src_row,gstin,pan,party,doc_no,doc_norm,doc_date,doc_type,pos,rate,taxable,igst,cgst,sgst,cess,total,rcm,itc_avl,ledger,sec,hsn,qty,uqc,period,orig,note,lines) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29)",
        params![bid, kind, d.src_row as i64, d.gstin, parse::pan_of(&d.gstin), d.party, d.doc_no, parse::inv_norm(&d.doc_no), d.doc_date, d.doc_type, d.pos, d.rate, d.taxable, d.igst, d.cgst, d.sgst, d.cess, d.total, d.rcm as i64, d.itc_avl as i64, d.ledger, d.sec, d.hsn, d.qty, d.uqc, d.period, d.orig, d.note, d.lines],
    )
    .map_err(es)?;
    Ok(())
}
```

**How it works, part by part:**
1. `WITH a AS (SELECT account FROM bank_account UNION SELECT DISTINCT account FROM bank) …` — a common table expression: a named temporary list of all bank ledgers, whether or not a balance row exists. `LEFT JOIN` keeps accounts that have no balance row. Each `(SELECT … ) n` subquery counts or sums for that account.
2. `let parse_amt = |k: &str| -> Result<Option<i64>, String> { … };` — a closure that captures `body` and reads one amount: empty gives `Ok(None)`, a valid amount `Ok(Some(paise))`, anything else an error. `parse::amt(&t).map(Some).ok_or(format!(…))` converts `Option` to `Result`.
3. `parse_amt("opening")?.ok_or("Give the opening balance. …")?` — opening is required; write 0 for an account that opened in the year.
4. `parse::date(&od).ok_or(format!("'{od}' is not a date"))?` — dates are normalised to ISO.
5. `NULLIF(?2,'')` in the `UPDATE` — store NULL when the date is blank.
6. `before.first().map(|b| format!(…)).unwrap_or_else(|| "new".into())` — the audit entry records the old and new balances.
7. `insert_doc` — one `INSERT` with 29 `?n` placeholders and a `params![…]` list in the same order. `parse::pan_of(&d.gstin)` derives the PAN (characters 3–12 of a GSTIN) and `parse::inv_norm` makes the invoice number comparable.

**To change it safely:**
- A new `doc` column must be added to `ADDED` in `db.rs`, to the `INSERT` column list here, and to `parse::Doc`, in that order, with the placeholders renumbered.


### prototype/src/main.rs: Memory, Loaded and load_rules (lines 478–503)

**Purpose:** `// gather everything the classifier needs from the database in one call`

**Flow:**
```
 load_rules(conn)
   ├ rule WHERE active=1                        ──► Vec<Rule>   (client rules)
   ├ proposal WHERE status='accepted'           ──► memory tuples (key, ledger, vtype, side, support)
   ├ meta library_rules == "on"                 ──► bool
   └ firm::active_for(conn)                     ──► global rules for this client (if switched on)
 ──► (rules, memory, global, library_on)
```

**Code (verbatim, lines 492–517 of prototype/src/main.rs):**

```rust
// ------------------------------------------------------------------ bank rules and learning

type Memory = Vec<(String, String, String, String, i64)>;

type Loaded = (Vec<classify::Rule>, Memory, Vec<classify::Rule>, bool);

fn load_rules(c: &Connection) -> Result<Loaded, String> {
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
    let global = firm::active_for(c);
    Ok((rules, memory, global, lib))
}
```

**How it works, part by part:**
1. `type Memory = Vec<(String, String, String, String, i64)>;` and `type Loaded = (Vec<classify::Rule>, Memory, Vec<classify::Rule>, bool);` — type aliases. They only shorten the signature; they create no new type.
2. `st.query_map([], |r| Ok(classify::Rule { id: r.get(0)?, pattern: r.get(1)?, … }))` — each row becomes a `Rule`. `r.get(0)?` reads column 0; the type is inferred from the field it fills.
3. `.collect::<Result<Vec<_>, _>>().map_err(es)?` — collect rows into a `Vec`, failing if any row fails.
4. The proposal's `key` is stored as `"<counterparty>|<Dr or Cr>"`. `k.split('|').next().unwrap_or("")` takes the part before `|`; the side is in column 3.
5. `db::meta_get(c, "library_rules") == "on"` — the library switch is a per-client setting.
6. `firm::active_for(c)` — global rules come from the firm-wide store in `firm.rs` and are empty unless this client has `global_rules` on.
7. The last line returns a 4-tuple, which is exactly the type `Loaded`.

**To change it safely:**
- Used by `import`, `reclassify`, `learner_eval`. Only proposals with status `accepted` act as memory; `promoted` ones became rules and `rejected` ones are ignored.


### prototype/src/main.rs: learner_eval (lines 505–537)

**Purpose:** `// measure offline how often the classifier agrees with what people decided, without calling any AI`

**Flow:**
```
 gold = bank rows a person set (basis 'User')
 score(use_memory): for each gold row: resolve with rules (+ memory)
        Suspense? ──► not answered       same ledger as the person? ──► correct       else ──► wrong (keep 25 examples)
 also: coverage by basis, hits and overrides per rule, conflicting corrections, proposal counts
 ──► JSON { coverage, rules_only, full, per_rule, conflicted, proposals, corrections, library }
```

**Code (verbatim, lines 519–551 of prototype/src/main.rs):**

```rust
/// Learner health: an offline eval of the bank classifier, run on this PC with no AI call.
/// Golden set = rows a person classified (basis 'User'). Rules and library are scored out of sample;
/// memory is built from those same corrections, so its score is in-sample and shown apart.
fn learner_eval(c: &Connection) -> Result<Value, String> {
    let (rules, memory, global, lib) = load_rules(c)?;
    let cov = qj(c, "SELECT CASE WHEN basis LIKE 'Rule%' THEN 'Rule' WHEN basis LIKE 'Memory%' THEN 'Memory' ELSE basis END AS basis, COUNT(*) n, SUM(debit+credit) v FROM bank GROUP BY 1 ORDER BY n DESC", &[])?;
    let gold = qj(c, "SELECT id, narr, debit, ledger FROM bank WHERE basis='User'", &[])?;
    let score = |use_memory: bool| {
        let (mut answered, mut correct, mut wrong) = (0i64, 0i64, vec![]);
        for g in &gold {
            let mem: &[(String, String, String, String, i64)] = if use_memory { &memory } else { &[] };
            let h = classify::resolve(&s(g, "narr"), i(g, "debit") > 0, &rules, mem, &global, lib);
            if h.ledger == "Suspense" {
                continue;
            }
            answered += 1;
            if h.ledger.eq_ignore_ascii_case(&s(g, "ledger")) {
                correct += 1;
            } else if wrong.len() < 25 {
                wrong.push(json!({"id": i(g, "id"), "narr": s(g, "narr"), "person": s(g, "ledger"), "machine": h.ledger, "basis": h.basis}));
            }
        }
        json!({"golden": gold.len(), "answered": answered, "correct": correct, "wrong": wrong})
    };
    let per_rule = qj(c, "SELECT r.id, r.pattern, r.ledger, r.origin, r.active,
          (SELECT COUNT(*) FROM bank b WHERE b.rule_id=r.id) hits,
          (SELECT COUNT(*) FROM correction k WHERE k.from_basis='Rule '||r.id AND k.to_ledger<>k.from_ledger) overridden
        FROM rule r ORDER BY overridden DESC, hits DESC", &[])?;
    let conflicted = qj(c, "SELECT key, direction, COUNT(*) n, COUNT(DISTINCT to_ledger) ledgers, GROUP_CONCAT(DISTINCT to_ledger) list FROM correction GROUP BY key, direction HAVING n>=3 AND ledgers>1 ORDER BY n DESC LIMIT 20", &[])?;
    let props = qj(c, "SELECT status, COUNT(*) n FROM proposal GROUP BY status", &[])?;
    let corr: i64 = c.query_row("SELECT COUNT(*) FROM correction", [], |r| r.get(0)).map_err(es)?;
    Ok(json!({"coverage": cov, "rules_only": score(false), "full": score(true), "per_rule": per_rule, "conflicted": conflicted, "proposals": props, "corrections": corr, "library": lib}))
}
```

**How it works, part by part:**
1. `let gold = qj(c, "SELECT id, narr, debit, ledger FROM bank WHERE basis='User'", &[])?;` — the "golden set": rows where a person decided.
2. `let score = |use_memory: bool| { … json!({…}) };` — a closure stored in a variable. It captures `gold`, `rules`, `memory`, `global` and `lib` from the surrounding function, so it can be called twice with different arguments.
3. `let (mut answered, mut correct, mut wrong) = (0i64, 0i64, vec![]);` — three variables set in one line. `0i64` is the number 0 typed as 64-bit.
4. `let mem: &[(String, String, String, String, i64)] = if use_memory { &memory } else { &[] };` — a borrowed list: the real memory, or an empty one.
5. `if h.ledger == "Suspense" { continue; }` — skip to the next gold row when the classifier had no answer.
6. `h.ledger.eq_ignore_ascii_case(&s(g, "ledger"))` — compare ledger names ignoring case.
7. `wrong.len() < 25` — keep at most 25 examples of disagreement.
8. The text above the function explains why two scores exist: memory is built from the same corrections, so scoring it on them is "in-sample" and is shown apart from the rules score.
9. `per_rule` — correlated subqueries count, for each rule, how many rows it classified and how many times a person changed that result (`from_basis='Rule '||r.id`). `conflicted` — keys that were corrected at least three times to more than one ledger.
10. `"rules_only": score(false), "full": score(true)` — calling the closure.

**To change it safely:**
- Read-only; nothing is written. It backs the Learner health screen (`GET /api/learner/eval`).


### prototype/src/main.rs: reclassify (lines 539–556)

**Purpose:** `// re-run the classifier on every row a person has not fixed or posted`

**Flow:**
```
 give rule codes to rules without one
 load_rules ──► select rows: not posted/exported/paired, basis not User/User split/Split rule…
 for each row: resolve ──► UPDATE ledger, vtype, basis, rule_id only if something changed ──► drop old splits of the row
 split::apply_rules ──► n = rows changed
```

**Code (verbatim, lines 553–575 of prototype/src/main.rs):**

```rust
pub(crate) fn reclassify(app: &App) -> Result<i64, String> {
    reclassify_rows(app, false)
}

/// `keep_ai`: leave rows the AI agent answered as they are, so a chain run does not pay for the same answer twice.
pub(crate) fn reclassify_rows(app: &App, keep_ai: bool) -> Result<i64, String> {
    let c = app.c()?;
    c.execute("UPDATE rule SET code='U'||printf('%04d',id) WHERE code IS NULL OR code=''", []).map_err(es)?;
    let (rules, memory, global, lib) = load_rules(c)?;
    let rows: Vec<(i64, String, i64)> = {
        let mut st = c.prepare(&format!("SELECT id,narr,debit FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted','unknown','paired') AND basis NOT IN ('User','User split') AND basis NOT LIKE 'Split rule%'{}", if keep_ai { " AND basis NOT LIKE 'AI%'" } else { "" })).map_err(es)?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(es)?.collect::<Result<Vec<_>, _>>().map_err(es)?;
        v
    };
    let mut n = 0;
    for (id, narr, debit) in rows {
        let h = classify::resolve(&narr, debit > 0, &rules, &memory, &global, lib);
        n += c.execute("UPDATE bank SET ledger=?1, vtype=?2, basis=?3, rule_id=?4 WHERE id=?5 AND (ledger IS NOT ?1 OR basis IS NOT ?3)", params![h.ledger, h.vtype, h.basis, h.rule_id, id]).map_err(es)? as i64;
        c.execute("DELETE FROM bank_split WHERE bank_id=?1", [id]).map_err(es)?;
    }
    n += split::apply_rules(c)?;
    Ok(n)
}
```

> Beta 1.5: `reclassify` now calls `reclassify_rows`. With `keep_ai` true, rows the AI agent answered are left as they are.

**How it works, part by part:**
1. `pub(crate) fn reclassify(app: &App)` — visible to the other files (`v3.rs`, `v5.rs`) but not outside the program.
2. `let rows: Vec<(i64, String, i64)> = { let mut st = …; let v = st.query_map(…)?.collect…; v };` — a block that prepares a statement, collects the rows and returns them. Collecting first ends the borrow of the statement before the loop starts writing.
3. `basis NOT IN ('User','User split') AND basis NOT LIKE 'Split rule%'` — a person's own decision is never overwritten, nor is an automatic split.
4. `n += c.execute("UPDATE bank SET … WHERE id=?5 AND (ledger IS NOT ?1 OR basis IS NOT ?3)", …)? as i64;` — `execute` returns how many rows changed (a `usize`). The `WHERE` makes it count only real changes. `IS NOT` is SQL's null-safe "different from".
5. `DELETE FROM bank_split WHERE bank_id=?1` — a re-classified row loses its old split; `split::apply_rules` may then split it again.

**To change it safely:**
- Called after every rule save or toggle, proposal decision, library switch and import-related change. Rows with status `posted` are never touched, which protects what is already in Tally.


### prototype/src/main.rs: learn (lines 558–594)

**Purpose:** `// turn repeated corrections into an open proposal, never into a silent rule`

**Flow:**
```
 corrections grouped by (key, side, ledger, vtype) with counts
 group by (key, side) ──► best ledger = highest count; total = all counts
 best ≥ 3 AND best ≥ 80% of total? ──no──► nothing
        │yes
        ▼
 proposal for this key exists?
     no                         ──► INSERT status 'open'
     yes, different ledger and not open ──► reopen with the new ledger
     else                       ──► only refresh the support numbers
```

**Code (verbatim, lines 577–613 of prototype/src/main.rs):**

```rust
/// Learner: three or more corrections of the same kind of narration to the same ledger, and at
/// least 80% agreement, become a proposal. A person approves it; nothing is learned silently.
/// (to_ledger, vtype, correction id) seen for one counterparty key and direction
type Seen = (String, String, i64);

fn learn(c: &Connection) -> Result<i64, String> {
    let mut st = c.prepare("SELECT key,direction,to_ledger,vtype,COUNT(*) FROM correction WHERE key<>'' GROUP BY key,direction,to_ledger,vtype").map_err(es)?;
    let rows: Vec<(String, String, String, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(es)?.collect::<Result<Vec<_>, _>>().map_err(es)?;
    let mut groups: HashMap<(String, String), Vec<Seen>> = HashMap::new();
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
```

**How it works, part by part:**
1. `type Seen = (String, String, i64);` — (ledger, voucher type, count) for one counterparty key and side. It gives a name to a tuple used three times below.
2. `let mut groups: HashMap<(String, String), Vec<Seen>> = HashMap::new();` — a map whose key is itself a pair (key, side) and whose value is a list.
3. `groups.entry((k, d)).or_default().push((l, v, n));` — `entry` finds or makes the slot; `or_default()` gives an empty `Vec` for a new slot; `push` adds to it.
4. `let best = v.iter().max_by_key(|x| x.2).unwrap();` — the item with the biggest count. `unwrap()` is safe here because a group always has at least one item.
5. `best.2 >= 3 && best.2 * 5 >= total * 4` — at least three corrections and at least 80% agreement; written with integers (`×5 ≥ ×4`) so no decimals are needed.
6. `match existing { None => {…} Some((l, st)) => {…} }` — `existing` is the old proposal's ledger and status, if any.
7. `if l != best.0 && st != "open"` — the person changed their mind after a decision: reopen it for a new decision; otherwise only update the counts.
8. The function returns how many proposals were made or reopened; `bank_set` shows it as "new proposals".

**To change it safely:**
- The 3 and 80% thresholds are here only. `decide_proposal` handles the person's answer.


### prototype/src/main.rs: decide_proposal (lines 596–626)

**Purpose:** `// apply one decision on one proposal: accept, reject, make a client rule, or make a firm-wide rule`

**Flow:**
```
 load proposal ──► not found? Err   not open and act ≠ reject? Err
 act:  accept ──► status accepted (works as memory)
       reject ──► status rejected
       rule   ──► INSERT client rule (priority 50, origin learned) ──► status promoted
       global ──► firm::add(...) ──► status global ──► audit proposal.global
       else   ──► Err "Unknown action"
 ──► audit proposal.<act> with support and overrides
```

**Code (verbatim, lines 615–645 of prototype/src/main.rs):**

```rust
/// One decision on one proposal. accept = memory; rule = client rule; global = firm-wide rule (FlowStat F2:
/// it still acts only on clients that switch global rules on); reject.
fn decide_proposal(app: &App, id: i64, act: &str) -> Result<(), String> {
    let c = app.c()?;
    let p = qj(c, "SELECT * FROM proposal WHERE id=?1", &[&id])?.pop().ok_or("Proposal not found")?;
    if s(&p, "status") != "open" && act != "reject" {
        return Err(format!("Proposal {id} is already {}", s(&p, "status")));
    }
    let key = s(&p, "key");
    let pat = key.split('|').next().unwrap_or("").to_string();
    match act {
        "accept" => {
            c.execute("UPDATE proposal SET status='accepted' WHERE id=?1", [id]).map_err(es)?;
        }
        "reject" => {
            c.execute("UPDATE proposal SET status='rejected' WHERE id=?1", [id]).map_err(es)?;
        }
        "rule" => {
            c.execute("INSERT INTO rule(pattern,ledger,vtype,direction,priority,origin,created) VALUES(?1,?2,?3,?4,50,'learned',?5)", params![pat, s(&p, "ledger"), s(&p, "vtype"), s(&p, "direction"), db::now()]).map_err(es)?;
            c.execute("UPDATE proposal SET status='promoted' WHERE id=?1", [id]).map_err(es)?;
        }
        "global" => {
            let (gid, _) = firm::add(app, &pat, &s(&p, "ledger"), &s(&p, "vtype"), &s(&p, "direction"), 100, "learned", &format!("from proposal {id}"))?;
            c.execute("UPDATE proposal SET status='global' WHERE id=?1", [id]).map_err(es)?;
            app.audit("proposal.global", &format!("{key} -> G{gid}"))?;
        }
        _ => return Err("Unknown action".into()),
    }
    app.audit(&format!("proposal.{act}"), &format!("{key} -> {} ({} support, {} overrides, {})", s(&p, "ledger"), i(&p, "support"), i(&p, "overrides"), s(&p, "origin")))?;
    Ok(())
}
```

**How it works, part by part:**
1. `qj(c, "SELECT * FROM proposal WHERE id=?1", &[&id])?.pop().ok_or("Proposal not found")?` — `qj` returns a list; `pop()` removes its last item as an `Option`.
2. `let pat = key.split('|').next().unwrap_or("").to_string();` — the counterparty words before `|`; they become the rule's keyword pattern.
3. `match act { "accept" => {…} … _ => return Err("Unknown action".into()), }` — matching on text. `_` handles any other value, and its `return` leaves the function.
4. `c.execute("UPDATE proposal SET status='accepted' WHERE id=?1", [id])` — a one-item array supplies the parameter.
5. `"rule"` — inserts a normal rule at priority 50, so it runs before the default 100. The rule code (U0001…) is filled in by the next `reclassify`/`open`.
6. `"global"` — `let (gid, _) = firm::add(app, &pat, …)?;` ignores the second returned value with `_`. A global rule still acts only on clients that have `global_rules` on.
7. The closing `app.audit(&format!("proposal.{act}"), …)` writes who decided, with support and override counts.

**To change it safely:**
- Both `POST /api/proposal/decide` and `POST /api/proposals/bulk` call this, then `reclassify`.


### prototype/src/main.rs: proposal_preview (lines 628–646)

**Purpose:** `// list proposals with how many unposted rows each would cover and how many of those sit in Suspense`

**Flow:**
```
 all unposted bank rows ──► key = memory_key|Dr/Cr ──► counts: rows, suspense rows
 proposals (open first, by support) ──► add "rows" and "suspense" from the counts
```

**Code (verbatim, lines 647–665 of prototype/src/main.rs):**

```rust
/// Proposals with a live preview (FlowStat F5 tier 1): rows the key would cover, and how many are in Suspense now.
fn proposal_preview(c: &Connection) -> Result<Vec<Value>, String> {
    let mut cover: HashMap<String, (i64, i64)> = HashMap::new();
    for r in qj(c, "SELECT narr, debit, ledger FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted','unknown','paired')", &[])? {
        let k = format!("{}|{}", classify::memory_key(&s(&r, "narr")), if i(&r, "debit") > 0 { "Dr" } else { "Cr" });
        let e = cover.entry(k).or_default();
        e.0 += 1;
        if s(&r, "ledger") == "Suspense" {
            e.1 += 1;
        }
    }
    let mut v = qj(c, "SELECT * FROM proposal ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, support DESC, id", &[])?;
    for p in v.iter_mut() {
        let (rows, susp) = cover.get(&s(p, "key")).cloned().unwrap_or_default();
        p["rows"] = json!(rows);
        p["suspense"] = json!(susp);
    }
    Ok(v)
}
```

**How it works, part by part:**
1. `let mut cover: HashMap<String, (i64, i64)> = HashMap::new();` — key to (rows, suspense rows).
2. `let e = cover.entry(k).or_default(); e.0 += 1; if … { e.1 += 1; }` — `e` is a mutable reference to the pair in the map; `or_default()` starts at `(0, 0)`.
3. `ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, support DESC, id` — open proposals first.
4. `for p in v.iter_mut() { … p["rows"] = json!(rows); }` — `iter_mut` gives mutable access to each JSON object; indexing with `["rows"]` adds or replaces a field.
5. `cover.get(&s(p, "key")).cloned().unwrap_or_default()` — a proposal with no covered rows shows 0 and 0.

**To change it safely:**
- Feeds `GET /api/rules`. The key format `memory_key|Dr` must match `learn` and `mine_proposals`.


### prototype/src/main.rs: mine_proposals (lines 648–688)

**Purpose:** `// propose a ledger for each Suspense group, from the nearest classified row or from chart-of-accounts keywords`

**Flow:**
```
 known rows = classified by a person, rule, memory or global rule (words as a set)
 Suspense rows ──► group by (memory_key, side)
 for each group without a proposal:
     most similar known row on the same side (Jaccard word overlap) ≥ 50%? ──yes──► origin "mined"
        │no                                                                       │
        ▼                                                                         ▼
     coa::keyword_ledger(narration) ──► origin "library"                    INSERT proposal (open)
```

**Code (verbatim, lines 667–707 of prototype/src/main.rs):**

```rust
/// Bulk proposals from Suspense (FlowStat F5 tiers 2 and 3): each Suspense group (same counterparty key and
/// side) gets one proposal, from the nearest row a person or rule already classified (token overlap 50% or
/// more), else from the chart-of-accounts library keywords. A person approves them, one by one or in bulk.
pub(crate) fn mine_proposals(c: &Connection) -> Result<i64, String> {
    let known: Vec<(std::collections::HashSet<String>, bool, String, String, i64)> = qj(c, "SELECT id, narr, debit, ledger, vtype FROM bank WHERE ledger<>'Suspense' AND ledger<>'(Split)' AND (basis='User' OR basis LIKE 'Rule%' OR basis LIKE 'Memory%' OR basis LIKE 'Global%')", &[])?
        .iter()
        .map(|r| (bankx::tokens(&s(r, "narr")), i(r, "debit") > 0, s(r, "ledger"), s(r, "vtype"), i(r, "id")))
        .collect();
    let mut groups: Vec<(String, bool, Vec<String>)> = vec![];
    for r in qj(c, "SELECT narr, debit FROM bank WHERE ledger='Suspense' AND status NOT IN ('posted','exported','confirmed_posted','unknown','paired')", &[])? {
        let k = classify::memory_key(&s(&r, "narr"));
        if k.is_empty() {
            continue;
        }
        let dr = i(&r, "debit") > 0;
        match groups.iter_mut().find(|g| g.0 == k && g.1 == dr) {
            Some(g) => g.2.push(s(&r, "narr")),
            None => groups.push((k, dr, vec![s(&r, "narr")])),
        }
    }
    let mut made = 0;
    for (k, dr, narrs) in groups {
        let dir = if dr { "Dr" } else { "Cr" };
        let key = format!("{k}|{dir}");
        let exists: i64 = c.query_row("SELECT COUNT(*) FROM proposal WHERE key=?1", [&key], |r| r.get(0)).map_err(es)?;
        if exists > 0 {
            continue;
        }
        let tk = bankx::tokens(&narrs[0]);
        let best = known.iter().filter(|x| x.1 == dr).map(|x| (bankx::jaccard(&tk, &x.0), x)).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let pick = match best {
            Some((sc, x)) if sc >= 0.5 => Some((x.2.clone(), x.3.clone(), "mined", format!("Like row #{} ({:.0}% of words shared)", x.4, sc * 100.0))),
            _ => coa::keyword_ledger(&narrs[0], dr).map(|(l, kw)| (l, if dr { "Payment".to_string() } else { "Receipt".to_string() }, "library", format!("Chart library keyword {kw}"))),
        };
        if let Some((ledger, vtype, origin, basis)) = pick {
            c.execute("INSERT INTO proposal(key,ledger,vtype,direction,support,overrides,status,ts,origin,basis) VALUES(?1,?2,?3,?4,?5,0,'open',?6,?7,?8)", params![key, ledger, vtype, dir, narrs.len() as i64, db::now(), origin, basis]).map_err(es)?;
            made += 1;
        }
    }
    Ok(made)
}
```

> Beta 1.5: `mine_proposals` is now `pub(crate)`, so the Learner step of the chain can call it.

**How it works, part by part:**
1. `std::collections::HashSet<String>` — a set of words. `bankx::tokens` turns a narration into such a set; `bankx::jaccard(a, b)` returns the overlap, shared words divided by all distinct words, as a number from 0 to 1.
2. `let mut groups: Vec<(String, bool, Vec<String>)> = vec![];` — a list of (key, is-debit, narrations). A plain `Vec` with `iter_mut().find(…)` is used instead of a map because the group count is small.
3. `match groups.iter_mut().find(|g| g.0 == k && g.1 == dr) { Some(g) => g.2.push(…), None => groups.push(…) }` — add to an existing group or open a new one.
4. `let best = known.iter().filter(|x| x.1 == dr).map(|x| (bankx::jaccard(&tk, &x.0), x)).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));` — score every known row on the same side and keep the highest. `f64` numbers cannot be compared with plain `>`, because of NaN, so `partial_cmp` is used, with `Equal` as the fallback.
5. `Some((sc, x)) if sc >= 0.5 =>` — a match arm with a condition ("guard"). Under 50% falls to `_`.
6. `coa::keyword_ledger(&narrs[0], dr).map(|(l, kw)| …)` — look in the chart-of-accounts library for a keyword; the result is mapped into the same tuple shape as the first arm. Voucher type is chosen from the side: a debit is a Payment.
7. `if let Some((ledger, vtype, origin, basis)) = pick { INSERT … }` — only groups that got a suggestion become proposals; the others stay in Suspense for a person.
8. `exists > 0 → continue` — an earlier proposal for the same key, in any status, stops a duplicate.

**To change it safely:**
- 0.5 is the similarity bar. A person still approves every proposal ("one by one or in bulk"), so a poor suggestion costs a click, not a wrong entry.


### prototype/src/main.rs: rule_test and bank_set (lines 690–727)

**Purpose:** `// preview what a rule would hit, and record a person's choice of ledger as a correction`

**Flow:**
```
 bank_set(ids, ledger, vtype)
   ledger blank? / vtype not Payment, Receipt, Contra, Journal? ──► Err
   for each id:
      row missing ──► skip     already posted/exported/confirmed/unknown ──► skip
      Payment on a credit row, or Receipt on a debit row ──► skip
      INSERT correction (key, from, to, side, from_basis) ──► UPDATE bank (basis 'User') ──► drop splits
   learn() ──► new proposals ──► audit ──► (rows changed, proposals)
```

**Code (verbatim, lines 709–746 of prototype/src/main.rs):**

```rust
/// Live preview of a rule (FlowStat F5 tier 1): rows it would hit, and how many sit in another ledger now.
pub(crate) fn rule_test(c: &Connection, b: &Value) -> Result<Value, String> {
    let (pat, dir) = (s(b, "pattern"), s(b, "direction"));
    let rows = qj(c, "SELECT id,txn_date,narr,debit,credit,ledger FROM bank", &[])?;
    let hits: Vec<&Value> = rows.iter().filter(|r| classify::direction_ok(&dir, i(r, "debit") > 0) && classify::matches(&pat, &classify::clean(&s(r, "narr")))).collect();
    let disagree = hits.iter().filter(|r| s(r, "ledger") != s(b, "ledger") && s(r, "ledger") != "Suspense").count();
    Ok(json!({"hits": hits.len(), "disagree": disagree, "sample": hits.iter().take(8).collect::<Vec<_>>()}))
}

/// A person sets the ledger of bank rows. Each row counts as a correction for the learner.
pub(crate) fn bank_set(app: &App, list: &[i64], ledger: &str, vtype: &str) -> Result<(i64, i64), String> {
    let ledger = ledger.trim().to_string();
    if ledger.is_empty() {
        return Err("Choose a ledger".into());
    }
    if !["Payment", "Receipt", "Contra", "Journal"].contains(&vtype) {
        return Err("Voucher type must be Payment, Receipt, Contra or Journal".into());
    }
    let c = app.c()?;
    let mut n = 0;
    for &id in list {
        let Some((narr, debit, from, st, fb)): Option<(String, i64, String, String, String)> = c.query_row("SELECT narr,debit,ledger,status,COALESCE(basis,'') FROM bank WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional().map_err(es)? else { continue };
        if ["posted", "exported", "confirmed_posted", "unknown"].contains(&st.as_str()) {
            continue;
        }
        if vtype == "Payment" && debit == 0 || vtype == "Receipt" && debit > 0 {
            continue;
        }
        let dir = if debit > 0 { "Dr" } else { "Cr" };
        c.execute("INSERT INTO correction(ts,actor,bank_id,key,from_ledger,to_ledger,vtype,direction,from_basis) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)", params![db::now(), app.actor, id, classify::memory_key(&narr), from, ledger, vtype, dir, fb]).map_err(es)?;
        c.execute("UPDATE bank SET ledger=?1, vtype=?2, basis='User', rule_id=NULL WHERE id=?3", params![ledger, vtype, id]).map_err(es)?;
        c.execute("DELETE FROM bank_split WHERE bank_id=?1", [id]).map_err(es)?;
        n += 1;
    }
    let proposals = learn(c)?;
    app.audit("bank.classify", &format!("{n} row(s) -> {ledger} ({vtype}) {list:?}"))?;
    Ok((n, proposals))
}
```

**How it works, part by part:**
1. `rule_test` — `rows.iter().filter(|r| direction_ok(…) && matches(…)).collect()` keeps references (`Vec<&Value>`) to hit rows. `disagree` counts hits that already sit in a different ledger and are not in Suspense, meaning the rule would change a decision.
2. `hits.iter().take(8).collect::<Vec<_>>()` — a sample of eight shown to the user.
3. `bank_set(… list: &[i64] …) -> Result<(i64, i64), String>` — returns (rows changed, new proposals).
4. `["Payment", "Receipt", "Contra", "Journal"].contains(&vtype)` — an array literal asked whether it holds a value. `&vtype` borrows it.
5. `let Some((narr, debit, from, st, fb)): Option<(String, i64, String, String, String)> = c.query_row(…).optional().map_err(es)? else { continue };` — fetch the row; if absent, `continue` goes to the next id.
6. `vtype == "Payment" && debit == 0 || vtype == "Receipt" && debit > 0` — `&&` binds tighter than `||`, so this reads "(Payment and no debit) or (Receipt and a debit)": the voucher type does not fit the side of the money.
7. `INSERT INTO correction(…) VALUES(…, classify::memory_key(&narr), from, ledger, vtype, dir, fb)` — the correction stores the counterparty key, the old and new ledger, and the old basis. `learn` counts these.
8. `UPDATE bank SET ledger=?1, vtype=?2, basis='User', rule_id=NULL` — marks the row as a person's decision.
9. `format!("{n} row(s) -> {ledger} ({vtype}) {list:?}")` — `{list:?}` prints the ids in debug form, like `[3, 4]`.

**To change it safely:**
- `bank_set` is also called from `v3.rs` and `v5.rs` (hence `pub(crate)`). The rule that a person's decision uses basis `User` is relied on by `reclassify`, `learner_eval` and `mine_proposals`.


### prototype/src/main.rs: Built and ledger_cache (lines 729–745)

**Purpose:** `// the result of building one voucher, and the cached list of Tally ledger names`

**Flow:**
```
 meta "tally_ledgers" = JSON {"ts":…, "names":[…]} ──► upper-case names ──► Vec<String> (empty if absent)
```

**Code (verbatim, lines 748–764 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `struct Built { v: Option<tally::Voucher>, errors, warnings, idem, party, reference }` — `v` is `None` when the record cannot be posted; `errors` block posting, `warnings` do not; `idem` is the idempotency key (a hash that identifies "this same entry", so it is never posted twice).
2. `serde_json::from_str::<Value>(…).ok().and_then(|v| v.get("names").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_uppercase())).collect()))` — parse the stored JSON, find `names`, upper-case each. Any failure leaves an empty list through `unwrap_or_default()`.

**To change it safely:**
- The list is filled by `POST /api/tally/ledgers` and by `post`; an empty list means "unknown", and `build` then skips the missing-ledger check.


### prototype/src/main.rs: build (1 of 2): a document record (lines 747–782)

**Purpose:** `// turn a sales or purchase document into a Tally voucher and collect its problems`

**Flow:**
```
 table = doc ──► load row ──► kind gstr2b? ──► Err (2B rows are not posted)
     DocIn from the row (+ ledger plan) ──► tally::build_doc ──► voucher + errors/warnings
     period locked? ──► error     reverse charge (rcm=1)? ──► error
     idempotency key = SHA-256(company | kind | type | party/GSTIN | number | date | total)
```

**Code (verbatim, lines 766–801 of prototype/src/main.rs):**

```rust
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
            plan: ledmap::plan_of(&r),
        };
        let (v, mut ck) = tally::build_doc(&d, &cfg);
        if let Some(l) = v3::locked(c, &d.doc_date) {
            ck.errors.push(format!("Period locked up to {} (signed off): lift the lock in S5 to post", dmy(&l)));
        }
        if i(&r, "rcm") == 1 {
            ck.errors.push("Reverse charge: the prototype lists RCM documents but does not post them; pass the RCM journal in Tally".into());
        }
        let who = if d.gstin.is_empty() { d.party.to_uppercase() } else { d.gstin.clone() };
        Built { v, errors: ck.errors, warnings: ck.warnings, idem: db::sha256_hex(format!("{company}|{kind}|{}|{who}|{}|{}|{}", d.doc_type, s(&r, "doc_norm"), d.doc_date, d.total).as_bytes()), party: d.party, reference: d.doc_no }
```

**How it works, part by part:**
1. `let mut b = if table == "doc" { … Built {…} } else { … Built {…} };` — one `if` whose two branches each end with a `Built`; the value goes into `b`.
2. `tally::DocIn { kind: kind.clone(), gstin: s(&r, "gstin"), … plan: ledmap::plan_of(&r) }` — copy the fields the voucher builder needs. `plan_of` reads the per-rate ledger plan saved on the row.
3. `let (v, mut ck) = tally::build_doc(&d, &cfg);` — returns an optional voucher and a check result `ck` with `errors` and `warnings`.
4. `v3::locked(c, &d.doc_date)` — returns the lock date if the period was signed off. `dmy(&l)` shows it as dd-mm-yyyy.
5. `i(&r, "rcm") == 1` — reverse-charge documents are listed but not posted by the prototype; the error tells the user to pass a journal in Tally.
6. `let who = if d.gstin.is_empty() { d.party.to_uppercase() } else { d.gstin.clone() };` — identify the supplier by GSTIN, or by name when none.

**To change it safely:**
- The idempotency key's ingredients decide what counts as "the same voucher". Changing them lets old entries be posted again.


### prototype/src/main.rs: build (2 of 2): a bank row, ledger check, and zoho_json (lines 783–831)

**Purpose:** `// build a bank voucher, check ledgers against the Tally list, and render a voucher as a Zoho journal`

**Flow:**
```
 table = bank ──► load row ──► BankIn ──► tally::build_bank
     period locked? / paired transfer? / AI or "Similar" suggestion not confirmed? ──► errors
     idem = SHA-256(company | bank | account | date | debit | credit | narration | reference | ordinal)
 then (both tables): ledger cache non-empty? ──► each leg's ledger missing?
        auto_masters on ──► warning "will be created"      off ──► error
 any error ──► voucher dropped (v = None)
```

**Code (verbatim, lines 802–850 of prototype/src/main.rs):**

```rust
    } else {
        let r = qj(c, "SELECT * FROM bank WHERE id=?1", &[&id])?.pop().ok_or("Record not found")?;
        let bi = tally::BankIn { account: s(&r, "account"), date: s(&r, "txn_date"), narr: s(&r, "narr"), reference: s(&r, "reference"), debit: i(&r, "debit"), credit: i(&r, "credit"), ledger: s(&r, "ledger"), vtype: s(&r, "vtype"), splits: split::lines(c, id)?.into_iter().map(|l| (l.ledger, l.amount, l.cc)).collect() };
        let ord: i64 = c
            .query_row("SELECT COUNT(*) FROM bank WHERE batch_id=?1 AND account=?2 AND txn_date=?3 AND debit=?4 AND credit=?5 AND narr=?6 AND id<?7", params![i(&r, "batch_id"), bi.account, bi.date, bi.debit, bi.credit, bi.narr, id], |x| x.get(0))
            .map_err(es)?;
        let (v, mut ck) = tally::build_bank(&bi, &cfg);
        if let Some(l) = v3::locked(c, &bi.date) {
            ck.errors.push(format!("Period locked up to {} (signed off): lift the lock in S5 to post", dmy(&l)));
        }
        if s(&r, "status") == "paired" {
            ck.errors.push(format!("Paired transfer: posted once, from row #{}", i(&r, "pair_id")));
        }
        let basis = s(&r, "basis");
        if chain::needs_confirm(&basis) {
            ck.errors.push(format!("Suggestion ({basis}) not yet confirmed by a person: confirm it in B1 or B2"));
        }
        let idem = db::sha256_hex(format!("{company}|bank|{}|{}|{}|{}|{}|{}|{ord}", bi.account, bi.date, bi.debit, bi.credit, bi.narr, bi.reference).as_bytes());
        Built { v, errors: ck.errors, warnings: ck.warnings, idem, party: bi.ledger.clone(), reference: bi.reference.clone() }
    };
    if let Some(v) = &b.v {
        let cache = ledger_cache(c);
        let auto = db::meta_get(c, "auto_masters") != "off";
        if !cache.is_empty() {
            for l in &v.legs {
                if !cache.contains(&l.ledger.to_uppercase()) {
                    if auto {
                        b.warnings.push(format!("Ledger '{}' is not in the Tally list yet: it is created as a master before the voucher is posted", l.ledger));
                    } else {
                        b.errors.push(format!("Ledger '{}' is not in the Tally company (list fetched in S2)", l.ledger));
                    }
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
```

> Beta 1.5: `chain::needs_confirm` decides which bases need a person. It covers AI, Similar and Firm rows.

**How it works, part by part:**
1. `ord` — counts earlier identical rows (same batch, account, date, amounts, narration) so two genuine identical payments get different keys, while a re-import of the same row keeps its key.
2. `basis.starts_with("AI") || basis.starts_with("Similar")` — an AI or look-alike suggestion cannot be posted until a person confirms it in B1 or B2.
3. `if let Some(v) = &b.v { … }` — borrow the voucher if there is one. `v.legs` are the ledger lines; `cache.contains(&l.ledger.to_uppercase())` is a case-insensitive existence check.
4. `if !b.errors.is_empty() { b.v = None; }` — a voucher with any error is thrown away so it can never be sent.
5. `zoho_json` — `json!({ "journal_date": v.date, … "line_items": v.legs.iter().map(|l| json!({…})).collect::<Vec<_>>() })`; `if l.dr > 0 {"debit"} else {"credit"}` picks the side; `tally::money(l.dr.abs())` formats the amount.

**To change it safely:**
- `POST /api/check` calls `build` to preview XML without posting. `post` calls it for every record.


### prototype/src/main.rs: post (1 of 8): inputs and set-up (lines 833–871)

**Purpose:** `// validate the request and prepare the counters and the optional Zoho sign-in`

**Flow:**
```
 body {table doc|bank, target tally|xml|zoho, ids[]} ──► validate
 read Tally host/port/company, time stamp, empty result holders
 target tally ──► backup the workspace first
 target zoho and configured ──► sign in; on failure audit and fall back to a file
```

**Code (verbatim, lines 852–890 of prototype/src/main.rs):**

```rust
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
    let mut last_file: Option<String> = None;
    let ttype = if target == "zoho" { "zoho" } else { "tally" };
    if target == "tally" {
        v3::backup(app, "before_post")?;
    }
    let zoho_live = if target == "zoho" && ai::zoho_configured(c) {
        match ai::zoho_connect(c) {
            Ok(z) => Some(z),
            Err(e) => {
                db::audit(c, &app.actor, "zoho.signin", &format!("failed, falling back to file: {e}")).map_err(es)?;
                None
            }
        }
    } else {
        None
    };
```

**How it works, part by part:**
1. `["tally", "xml", "zoho"].contains(&target.as_str())` — only these targets are accepted. `xml` always writes a file; `tally` posts live and falls back to a file if Tally is not running.
2. `let mut batch_xml: Vec<(i64, String, tally::Voucher, Built)> = vec![];` — vouchers to be written to a file; the tuple keeps the record id, the XML hash, the voucher and its `Built`.
3. `let mut tallies: HashMap<&'static str, i64>` — counts by outcome (posted, rejected, duplicate…). `&'static str` keys are literals.
4. `v3::backup(app, "before_post")?` — a copy of the workspace before any live posting.
5. `let zoho_live = if … { match ai::zoho_connect(c) { Ok(z) => Some(z), Err(e) => { audit; None } } } else { None };` — `Some` holds a live Zoho session. A failed sign-in is audited and becomes `None`, so the run exports a file instead of failing.

**To change it safely:**
- `post` never fails halfway silently: each record ends with exactly one row in `posting`.


### prototype/src/main.rs: post (2 of 8): build all, then create Tally masters (lines 872–911)

**Purpose:** `// build every voucher first, then create missing ledgers in Tally before any voucher is sent`

**Flow:**
```
 built = build() for every id
 auto_masters on and target ≠ zoho:
     legs = every ledger the vouchers use
     target tally ──► fetch Tally ledger list ──► save it ; CONNECT error ──► tally_down
     list known ──► masters::plan(legs, have) ──► needs (to create), bad (cannot create)
     vouchers using a "bad" ledger ──► error, dropped
     needs non-empty ──► XML of masters
```

**Code (verbatim, lines 891–930 of prototype/src/main.rs):**

```rust
    // build every voucher first, so the masters they need can be created before any entry is sent
    let mut built: Vec<(i64, Built)> = vec![];
    for id in list {
        built.push((id, build(app, &table, id)?));
    }
    let auto_masters = db::meta_get(c, "auto_masters") != "off";
    let mut masters_inner = String::new();
    let mut masters_report: Vec<Value> = vec![];
    let mut zoho_contacts: HashMap<String, (String, bool)> = HashMap::new();
    if auto_masters && target != "zoho" {
        let legs: Vec<String> = built.iter().filter_map(|x| x.1.v.as_ref()).flat_map(|v| v.legs.iter().map(|l| l.ledger.clone())).collect();
        let mut have = masters::tally_have(c);
        let mut fresh = false;
        if target == "tally" && !legs.is_empty() {
            match tally::ledgers(&host, &port, &company, db::meta_get(c, "tally_encoding") == "utf16") {
                Ok(list) => {
                    masters::save_tally_list(c, &list, "tally")?;
                    have = list.iter().map(|x| x.0.to_uppercase()).collect();
                    fresh = true;
                }
                Err(e) if e.starts_with("CONNECT") => tally_down = true,
                Err(_) => {}
            }
        }
        if fresh || !have.is_empty() {
            let (needs, bad) = masters::plan(c, &legs, &have)?;
            for (_, b) in built.iter_mut() {
                if let Some(v) = &b.v {
                    let why: Vec<String> = v.legs.iter().filter_map(|l| bad.get(&l.ledger.to_uppercase()).cloned()).collect();
                    if !why.is_empty() {
                        b.errors.extend(why);
                        b.v = None;
                    }
                }
            }
            if !needs.is_empty() {
                let inner: String = needs.iter().map(masters::tally_xml).collect();
                if target == "tally" && !tally_down {
                    let env = tally::envelope_vouchers(&company, &inner);
                    match tally::post_raw(&host, &port, &env, 60, db::meta_get(c, "tally_encoding") == "utf16") {
```

**How it works, part by part:**
1. Building first, sending later: all masters (ledger definitions, in Tally the chart of accounts) must exist before the vouchers that use them. This is the project's rule: ledger masters first, then entries.
2. `built.iter().filter_map(|x| x.1.v.as_ref()).flat_map(|v| v.legs.iter().map(|l| l.ledger.clone())).collect()` — walk every voucher that still exists and gather the ledger name of every leg. `flat_map` flattens lists of lists.
3. `Err(e) if e.starts_with("CONNECT") => tally_down = true,` — a match arm with a guard. A message starting with `CONNECT` means Tally is not reachable; the run then falls back to a file. `Err(_) => {}` ignores any other failure.
4. `masters::plan(c, &legs, &have)?` — returns the masters to create and a map of ledger names that cannot be created, with reasons.
5. `for (_, b) in built.iter_mut()` — `iter_mut` lets the loop change each `Built`; `_` ignores the id half of the tuple.
6. `needs.iter().map(masters::tally_xml).collect()` — each master becomes a piece of XML; `collect()` into one `String`.

**To change it safely:**
- `masters.rs` decides group and type of each new ledger (Tally group or Zoho account type).


### prototype/src/main.rs: post (3 of 8): send masters and verify (lines 912–957)

**Purpose:** `// send the masters to Tally, then read the list back to prove each one exists`

**Flow:**
```
 tally and reachable ──► envelope(masters) ──► post_raw ──► parse reply
        ──► fetch ledger list again ──► each master listed? created : failed
        failed ──► every voucher using it gets an error and is dropped
        audit "masters.create"
 CONNECT error ──► tally_down, keep masters XML for the file
 other error ──► stop: "Masters not sent; no voucher posted"
 file mode ──► keep masters XML; report each master as "in file"
```

**Code (verbatim, lines 931–976 of prototype/src/main.rs):**

```rust
                        Ok(raw) => {
                            let r = tally::parse_resp(&raw);
                            // read the list again: a master counts as created only when Tally lists it
                            let now_have: std::collections::HashSet<String> = match tally::ledgers(&host, &port, &company, db::meta_get(c, "tally_encoding") == "utf16") {
                                Ok(list) => {
                                    masters::save_tally_list(c, &list, "tally")?;
                                    list.iter().map(|x| x.0.to_uppercase()).collect()
                                }
                                Err(_) => std::collections::HashSet::new(),
                            };
                            for n in &needs {
                                let ok = now_have.contains(&n.name.to_uppercase());
                                let mut j = n.json();
                                j["status"] = json!(if ok { "created" } else { "failed" });
                                masters_report.push(j);
                                if !ok {
                                    let why = format!("Tally did not create master '{}' under {} ({})", n.name, n.group, if r.line_error.is_empty() { format!("errors {}", r.errors) } else { r.line_error.clone() });
                                    for (_, b) in built.iter_mut() {
                                        if b.v.as_ref().map(|v| v.legs.iter().any(|l| l.ledger.eq_ignore_ascii_case(&n.name))).unwrap_or(false) {
                                            b.errors.push(why.clone());
                                            b.v = None;
                                        }
                                    }
                                }
                            }
                            db::audit(c, &app.actor, "masters.create", &format!("{} master(s) sent before vouchers: created {} altered {} errors {} {}", needs.len(), r.created, r.altered, r.errors, r.line_error)).map_err(es)?;
                        }
                        Err(e) if e.starts_with("CONNECT") => {
                            tally_down = true;
                            masters_inner = inner;
                        }
                        Err(e) => return Err(format!("Masters not sent; no voucher posted: {e}")),
                    }
                } else {
                    masters_inner = inner;
                }
                if !masters_inner.is_empty() {
                    for n in &needs {
                        let mut j = n.json();
                        j["status"] = json!("in file");
                        masters_report.push(j);
                    }
                }
            }
        }
    }
```

**How it works, part by part:**
1. `tally::post_raw(&host, &port, &env, 60, utf16)` — sends the XML over HTTP to TallyPrime and returns the raw reply; 60 is the time-out in seconds. `parse_resp` counts created, altered and errors.
2. "A master counts as created only when Tally lists it" — the code does not trust the reply alone; it fetches the list again (`tally::ledgers`) into a `HashSet` and checks `now_have.contains(&n.name.to_uppercase())`.
3. `let mut j = n.json(); j["status"] = json!(if ok { "created" } else { "failed" });` — build a status line for the screen.
4. `b.v.as_ref().map(|v| v.legs.iter().any(|l| l.ledger.eq_ignore_ascii_case(&n.name))).unwrap_or(false)` — "does this voucher use that ledger?"; the `Option` makes `None` count as false.
5. `Err(e) => return Err(format!("Masters not sent; no voucher posted: {e}"))` — a real error (not a connection failure) stops everything before any voucher is sent.
6. `masters_inner` holds the XML text when masters must go into the export file instead.

**To change it safely:**
- Posting vouchers whose ledgers do not exist makes Tally reject them; this block is what prevents that.


### prototype/src/main.rs: post (4 of 8): Zoho masters, set-up (lines 958–973)

**Purpose:** `// prepare to create Zoho accounts and contacts before journals`

**Flow:**
```
 target zoho and auto_masters ──► masters::ctx ──► distinct ledger names (case-insensitive set)
 for each ledger: need = masters::need_for(ctx, name)
 fail(name, why) ──► every voucher using it gets the error and is dropped
```

**Code (verbatim, lines 977–992 of prototype/src/main.rs):**

```rust
    let mut zoho_live = zoho_live;
    let mut zoho_masters: Vec<Value> = vec![];
    if auto_masters && target == "zoho" {
        let x = masters::ctx(c)?;
        let mut seen = std::collections::HashSet::new();
        let legs: Vec<String> = built.iter().filter_map(|x| x.1.v.as_ref()).flat_map(|v| v.legs.iter().map(|l| l.ledger.clone())).filter(|l| seen.insert(l.to_uppercase())).collect();
        for l in legs {
            let need = masters::need_for(&x, &l);
            let fail = |built: &mut Vec<(i64, Built)>, why: String| {
                for (_, b) in built.iter_mut() {
                    if b.v.as_ref().map(|v| v.legs.iter().any(|g| g.ledger.eq_ignore_ascii_case(&l))).unwrap_or(false) {
                        b.errors.push(why.clone());
                        b.v = None;
                    }
                }
            };
```

**How it works, part by part:**
1. `let mut zoho_live = zoho_live;` — rebinding the earlier variable as mutable (shadowing), because creating accounts changes the session's cached chart.
2. `.filter(|l| seen.insert(l.to_uppercase()))` — `HashSet::insert` returns true only the first time a value is added, so this keeps one copy of each name.
3. `let fail = |built: &mut Vec<(i64, Built)>, why: String| { … };` — a closure that takes the list as an argument (not captured) so it can be reused inside the loop that also borrows `built`. It marks every voucher using ledger `l` as failed.

**To change it safely:**
- Zoho calls only happen when `zoho_live` is `Some`; otherwise the same information goes into the file as `masters_to_create_first`.


### prototype/src/main.rs: post (5 of 8): Zoho masters, create (lines 974–1020)

**Purpose:** `// create the Zoho contact or account each ledger needs, or list it for the file`

**Flow:**
```
 (session, need) ──►  live + ok:  party ledger ──► ensure_contact ──► remember contact id
                                   plain ledger ──► not in chart? ──► create_account
                      live + Err: ledger already in chart? fine ; else fail
                      no session + ok: list as "in file"
 afterwards: save Zoho chart in settings ; audit masters.zoho
```

**Code (verbatim, lines 993–1039 of prototype/src/main.rs):**

```rust
            match (&mut zoho_live, need) {
                (Some(z), Ok(n)) => {
                    if let Some((vendor, g, st)) = &n.party {
                        match z.ensure_contact(&n.name, *vendor, g, st) {
                            Ok((cid, created)) => {
                                zoho_contacts.insert(n.name.to_uppercase(), (cid, *vendor));
                                if created {
                                    let mut j = n.json();
                                    j["status"] = json!("created");
                                    masters_report.push(j);
                                }
                            }
                            Err(e) => fail(&mut built, e),
                        }
                    } else if !z.has(&n.name) {
                        let mut j = n.json();
                        match z.create_account(&n.name, &n.zoho) {
                            Ok(_) => j["status"] = json!("created"),
                            Err(e) => {
                                j["status"] = json!("failed");
                                fail(&mut built, e);
                            }
                        }
                        masters_report.push(j);
                    }
                }
                (Some(z), Err(e)) => {
                    if !z.has(&l) {
                        fail(&mut built, e);
                    }
                }
                (None, Ok(n)) => {
                    let mut j = n.json();
                    j["status"] = json!("in file");
                    zoho_masters.push(j);
                }
                (None, Err(_)) => {}
            }
        }
        if let Some(z) = &zoho_live {
            let (names, types) = z.chart();
            db::meta_set(c, "zoho_accounts", &json!({"ts": db::now(), "names": names, "types": types}).to_string()).map_err(es)?;
        }
        if !masters_report.is_empty() {
            db::audit(c, &app.actor, "masters.zoho", &format!("{} account(s) or contact(s) created before journals", masters_report.iter().filter(|m| s(m, "status") == "created").count())).map_err(es)?;
        }
    }
```

**How it works, part by part:**
1. `match (&mut zoho_live, need) { (Some(z), Ok(n)) => …, (Some(z), Err(e)) => …, (None, Ok(n)) => …, (None, Err(_)) => {} }` — match on two values at once; the four combinations of "have a session?" and "do we know what to create?" are all handled.
2. `if let Some((vendor, g, st)) = &n.party` — a ledger for a customer or vendor becomes a Zoho contact. `z.ensure_contact(…)` returns `(contact id, created?)`.
3. `z.has(&n.name)` / `z.create_account(&n.name, &n.zoho)` — accounts are only created when missing.
4. `Ok(_) => j["status"] = json!("created")` — match arms can be assignments.
5. `db::meta_set(c, "zoho_accounts", &json!({…}).to_string())` — saves the chart that Zoho now holds, for the mapping screens.

**To change it safely:**
- All Zoho calls are in `ai.rs`; this block only sequences them.


### prototype/src/main.rs: post (6 of 8): per record, blocked and duplicate (lines 1021–1057)

**Purpose:** `// write one posting row per record, and stop blocked or already-posted records`

**Flow:**
```
 for each built record:
     define rec(status, …) = INSERT posting row ; set record status ; audit "post.<status>"
     no voucher (errors) ──► rec "blocked" ──► next
     same idem key already posted/unknown/confirmed for this target type? ──► rec "duplicate" ──► next
```

**Code (verbatim, lines 1040–1076 of prototype/src/main.rs):**

```rust
    for (id, b) in built {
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
```

**How it works, part by part:**
1. `let rec = |status: &str, cr: i64, al: i64, er: i64, resp: &str, xml_sha: &str, file: &str| -> Result<i64, String> { … };` — a closure that records one outcome. It uses `c`, `app`, `target`, `table`, `id`, `b` from the surrounding code. Every outcome, including failures, is stored in `posting` and in the audit log.
2. `if status != "duplicate" { UPDATE {table} SET status=?1 … }` — a duplicate attempt must not change the record's status.
3. `&b.idem[..16]` — the first 16 characters of the key, in the audit text.
4. `let Some(v) = b.v.clone() else { … continue; };` — if there is no voucher, record it as blocked with the error messages and skip.
5. `*tallies.entry("blocked").or_default() += 1;` — `*` follows the reference returned by `or_default()` so `+= 1` changes the stored count.
6. The `prior` query looks for an earlier posting with the same key whose status is `posted`, `unknown` or `confirmed_posted`, on the same kind of target (Zoho versus Tally/file). `unknown` means "Tally gave no clear answer": the message says to check the Day Book first.

**To change it safely:**
- This is the safety net against double posting. Tests for posting live in `prototype/tests`.


### prototype/src/main.rs: post (7 of 8): send each voucher (lines 1058–1108)

**Purpose:** `// send one voucher to Tally or Zoho, or queue it for the file`

**Flow:**
```
 voucher XML + hash
 target tally and Tally up ──► post_raw ──► created+altered ≥ 1 and no errors? posted : rejected
        CONNECT error ──► tally_down, queue for file      other error ──► status "unknown"
 target zoho with session ──► z.post ──► posted / rejected
 target zoho without session, or xml ──► queue for file
```

**Code (verbatim, lines 1077–1127 of prototype/src/main.rs):**

```rust
        let vxml = v.to_xml();
        let xml_sha = db::sha256_hex(vxml.as_bytes());
        match target.as_str() {
            "tally" if !tally_down => {
                let env = tally::envelope_vouchers(&company, &vxml);
                match tally::post_raw(&host, &port, &env, 30, db::meta_get(c, "tally_encoding") == "utf16") {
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
            "zoho" if zoho_live.is_some() => {
                let z = zoho_live.as_ref().unwrap();
                let zsha = db::sha256_hex(zoho_json(&v).to_string().as_bytes());
                match z.post(&v, &zoho_contacts) {
                    Ok(jid) => {
                        let msg = format!("Zoho Books journal {jid} created");
                        rec("posted", 1, 0, 0, &msg, &zsha, "")?;
                        *tallies.entry("posted").or_default() += 1;
                        results.push(json!({"id": id, "status": "posted", "message": msg}));
                    }
                    Err(e) => {
                        rec("rejected", 0, 0, 1, &e, &zsha, "")?;
                        *tallies.entry("rejected").or_default() += 1;
                        results.push(json!({"id": id, "status": "rejected", "message": e}));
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
```

**How it works, part by part:**
1. `match target.as_str() { "tally" if !tally_down => {…} "zoho" if zoho_live.is_some() => {…} "zoho" => {…} _ => … }` — arms with `if` guards, tried top to bottom. After a connection failure `tally_down` is true, so later records fall to the `_` arm, the file.
2. `let ok = (r.created + r.altered) >= 1 && r.errors == 0;` — Tally's own counts decide success.
3. `r.raw.chars().take(400).collect::<String>()` — keep the first 400 characters of Tally's reply in the posting row.
4. `Err(e)` with any message other than `CONNECT` — the request may have reached Tally, so the status is `unknown`, not `rejected`; a person resolves it in R7.
5. `z.post(&v, &zoho_contacts)` — posts a journal, using the contact ids found earlier.
6. `batch_xml.push((id, xml_sha, v, b));` — moves ownership of `v` and `b` into the list; they cannot be used after this line, and the loop does not need them.

**To change it safely:**
- Timeouts are 30 s per voucher and 60 s for masters. Raising them helps slow Tally companies.


### prototype/src/main.rs: post (8 of 8): write the export file (lines 1109–1136)

**Purpose:** `// write one XML or JSON file for everything that could not be posted live, and report`

**Flow:**
```
 batch_xml non-empty ──► outbox folder
     zoho ──► JSON { masters_to_create_first, journals }       tally/xml ──► XML: masters first, then vouchers
 write file ──► hash ──► for each voucher: INSERT posting (status exported) ; record status exported
 audit "export.file" ──► reply { results, summary, outbox, masters, file, tally_down }
```

**Code (verbatim, lines 1128–1155 of prototype/src/main.rs):**

```rust
    if !batch_xml.is_empty() {
        let dir = app.outbox()?;
        let (fname, content) = if target == "zoho" {
            (format!("zoho_journals_{table}_{stamp}.json"), serde_json::to_string_pretty(&json!({"masters_to_create_first": zoho_masters, "journals": zoho})).map_err(es)?)
        } else {
            // masters first, then vouchers, in one import file: TallyPrime reads it top to bottom
            let inner: String = masters_inner.clone() + &batch_xml.iter().map(|x| x.2.to_xml()).collect::<String>();
            (format!("tally_{table}_{stamp}.xml"), tally::envelope_vouchers(&company, &inner))
        };
        std::fs::write(dir.join(&fname), content.as_bytes()).map_err(es)?;
        last_file = Some(fname.clone());
        let file_sha = db::sha256_hex(content.as_bytes());
        let why = if tally_down { format!("Tally not reachable at {host}:{port}; XML saved to the outbox for import (Gateway of Tally > Import > Transactions){}", if masters_inner.is_empty() { String::new() } else { "; the file creates the missing masters first".into() }) } else if target == "zoho" { "Zoho Books journal file written (live push needs the Zoho connection in S3)".into() } else { "XML file written for Tally import".into() };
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
    let file = results.iter().find(|r| s(r, "status") == "exported").and(last_file);
    Ok(json!({"results": results, "summary": tallies, "outbox": app.outbox()?.to_string_lossy(), "masters": masters_report, "file": file, "tally_down": tally_down}))
}
```

**How it works, part by part:**
1. `let (fname, content) = if target == "zoho" { (…, serde_json::to_string_pretty(…)?) } else { … };` — the tuple holds the file name (with the time stamp) and its text.
2. `masters_inner.clone() + &batch_xml.iter().map(|x| x.2.to_xml()).collect::<String>()` — text addition: `String + &str`. Masters are first because TallyPrime reads the file top to bottom.
3. `std::fs::write(dir.join(&fname), content.as_bytes())` — the file goes to the client's outbox.
4. `&file_sha[..16]` — slice of the first 16 characters.
5. `for (id, xml_sha, v, b) in &batch_xml` — iterating a reference gives references to each field.
6. `results.iter().find(|r| s(r, "status") == "exported").and(last_file)` — `Option::and` returns the second option if the first is `Some`: the file name appears in the reply only if something was exported.
7. The final `json!` is the function's value; the screen shows per-record messages, counts, and the outbox path.

**To change it safely:**
- "Import as XML if Tally fails" is exactly this path: the user imports the file through Gateway of Tally > Import > Transactions.


### prototype/src/main.rs: recon_run and RECON_SQL (lines 1138–1175)

**Purpose:** `// run the books-versus-GSTR-2B match and store its result lines`

**Flow:**
```
 load purchase docs (books) and gstr2b docs (portal) ──► portal empty? Err
 tolerance (tol_value) and day window (tol_days) from settings
 recon::run(books, portal, tol, window) ──► lines
 DELETE old recon rows ──► INSERT each line (state open) ──► count by bucket ──► audit
```

**Code (verbatim, lines 1157–1194 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `let load = |kind: &str| -> Result<Vec<recon::R>, String> { … };` — one closure used twice, with `"purchase"` and `"gstr2b"`. It builds the lightweight `recon::R` record (id, GSTIN, PAN, number, normalised number, date, taxable, total tax).
2. `igst+cgst+sgst+cess` in the SQL adds the four tax columns into one number.
3. `db::meta_get(c, "tol_value").parse().unwrap_or(100)` — text to number with a default; `: i64` on the variable tells `parse` which type to make.
4. `recon::run(&books, &portal, tol, win)` — the matching logic lives in `recon.rs`; this function only loads, stores and counts.
5. `*counts.entry(l.bucket.clone()).or_default() += 1;` — counts per bucket (MATCHED, PROPOSED, VALUE_DIFF, ONLY_BOOKS, ONLY_2B, AMBIGUOUS).
6. `RECON_SQL` — a `const` query joined to `doc` twice (alias `b` for books, `p` for portal); other code appends `WHERE` or `ORDER BY` with `format!("{RECON_SQL} WHERE r.id=?1")`.

**To change it safely:**
- A new run deletes the previous run, including accepted decisions. A new bucket needs changes in `recon.rs`, `recon_decide`, the R3 report and the `state` counts.


### prototype/src/main.rs: recon_decide (1 of 3): accept and reject (lines 1177–1198)

**Purpose:** `// apply a person's decision to one reconciliation line`

**Flow:**
```
 line id + action ──► load line with both sides
 accept ──► only PROPOSED or VALUE_DIFF ──► state accepted (PROPOSED becomes MATCHED)
 reject ──► only PROPOSED ──► books side becomes ONLY_BOOKS ; add a new ONLY_2B line for the portal side
```

**Code (verbatim, lines 1196–1217 of prototype/src/main.rs):**

```rust
fn recon_decide(app: &App, body: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let id = i(body, "id");
    let action = s(body, "action");
    let line = qj(c, &format!("{RECON_SQL} WHERE r.id=?1"), &[&id])?.pop().ok_or("Line not found")?;
    let bucket = s(&line, "bucket");
    let msg: String = match action.as_str() {
        "accept" => {
            if bucket != "PROPOSED" && bucket != "VALUE_DIFF" {
                return Err("Only proposed matches and value differences are accepted".into());
            }
            c.execute("UPDATE recon SET state='accepted', bucket=CASE WHEN bucket='PROPOSED' THEN 'MATCHED' ELSE bucket END, remark=?1 WHERE id=?2", params![s(body, "remark"), id]).map_err(es)?;
            "Accepted".to_string()
        }
        "reject" => {
            if bucket != "PROPOSED" {
                return Err("Only a proposed match can be rejected".into());
            }
            c.execute("UPDATE recon SET bucket='ONLY_BOOKS', right_id=NULL, state='open', flags='Proposal rejected; not in 2B', d_taxable=?1, d_tax=?2 WHERE id=?3", params![i(&line, "b_taxable"), i(&line, "b_tax"), id]).map_err(es)?;
            c.execute("INSERT INTO recon(run_ts,left_id,right_id,pass,bucket,flags,d_taxable,d_tax,state,remark) VALUES(?1,NULL,?2,'-','ONLY_2B','Proposal rejected; not in books',?3,?4,'open','')", params![s(&line, "run_ts"), i(&line, "p_id"), -i(&line, "p_taxable"), -i(&line, "p_tax")]).map_err(es)?;
            "Rejected; both sides now unmatched".into()
        }
```

**How it works, part by part:**
1. `let msg: String = match action.as_str() { … };` — the whole `match` is an expression, and each arm's last line is the message string. Arms that fail use `return Err(…)`.
2. `"accept" => { if bucket != "PROPOSED" && bucket != "VALUE_DIFF" { return Err(…); } c.execute(… CASE WHEN bucket='PROPOSED' THEN 'MATCHED' ELSE bucket END …); "Accepted".to_string() }` — SQL `CASE` changes the bucket only for proposed matches; a value difference that is accepted keeps its bucket but its state shows the decision.
3. `"reject"` — a rejected proposal splits one line into two: the purchase stays as `ONLY_BOOKS`, and a fresh line is inserted for the 2B invoice as `ONLY_2B`.

**To change it safely:**
- The `app.audit(&format!("recon.{action}"), …)` at the end of the function records every decision.


### prototype/src/main.rs: recon_decide (2 of 3): add a 2B invoice to purchases (lines 1199–1231)

**Purpose:** `// copy an invoice that is only in GSTR-2B into the purchase register`

**Flow:**
```
 bucket ONLY_2B ──► load the 2B doc row ──► new import_batch "added from GSTR-2B"
 build parse::Doc from the 2B row (ITC available, default purchase ledger)
 insert_doc as kind purchase ──► mark the recon line added/MATCHED ──► message with the new id
```

**Code (verbatim, lines 1218–1250 of prototype/src/main.rs):**

```rust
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
                ..Default::default()
            };
            insert_doc(c, bid, "purchase", &d)?;
            let nid = c.last_insert_rowid();
            c.execute("UPDATE recon SET state='added', left_id=?1, bucket='MATCHED', pass='Added from 2B', flags='Added to purchases; post it from P2', d_taxable=0, d_tax=0 WHERE id=?2", params![nid, id]).map_err(es)?;
            format!("Added to P2 as purchase #{nid}; post it from P2")
        }
```

**How it works, part by part:**
1. `qj(c, "SELECT * FROM doc WHERE id=?1", &[&i(&line, "p_id")])?` — `p_id` is the portal-side id on the joined line.
2. `parse::Doc { src_row: i(&p, "id") as usize, gstin: s(&p, "gstin"), … ..Default::default() }` — a struct literal that fills the named fields and takes defaults for the rest.
3. `itc_avl: true`, `rcm: i(&p, "rcm") == 1` — the comparison itself gives the boolean.
4. A batch row is created first so the new purchase has a source in R6 (import register); its `sha256` is the hash of the 2B row's JSON.
5. The new purchase is then posted from P2 like any other; this function does not post.

**To change it safely:**
- Adding rows to `doc` here keeps the audit story clear: the batch notes say where the purchase came from.


### prototype/src/main.rs: recon_decide (3 of 3): query and note (lines 1232–1252)

**Purpose:** `// raise a client query from a line, or save a remark`

**Flow:**
```
 query ──► wording depends on bucket: only in books / only in 2B / values differ
        ──► INSERT query (source P3) ──► line state 'query'
 note ──► save the remark          other action ──► Err        ──► audit and reply
```

**Code (verbatim, lines 1251–1271 of prototype/src/main.rs):**

```rust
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
            "Added to the query register (Q1)".into()
        }
        "note" => {
            c.execute("UPDATE recon SET remark=?1 WHERE id=?2", params![s(body, "remark"), id]).map_err(es)?;
            "Remark saved".into()
        }
        _ => return Err("Unknown action".into()),
    };
    app.audit(&format!("recon.{action}"), &format!("line {id} {bucket} {}", s(body, "remark")))?;
    Ok(json!({"message": msg}))
}
```

**How it works, part by part:**
1. `let (dt, amt, txt) = if … { (…, …, format!(…)) } else if … { … } else { … };` — three tuples of the same shape from three branches.
2. The query text is plain English addressed to the client ("… is in our purchase register but not in GSTR-2B. Please confirm…"). It lands in the Query register Q1 and in report R5.
3. `_ => return Err("Unknown action".into()),` — the catch-all arm.
4. After the match: `app.audit(…)` then `Ok(json!({"message": msg}))`.

**To change it safely:**
- Replies to these queries are read by `v3::suggest_from_reply`, which suggests ledgers from the client's wording.


### prototype/src/main.rs: tx, mx and report (R1 and R2) (lines 1254–1299)

**Purpose:** `// build the sheets of the first two reports`

**Flow:**
```
 report(id): match id
   R1 ──► summary by section/type/rate + document list      R2 ──► GSTR-3B working rows (3.1(a), 4A(3), 4A(5), 4B, books, diff)
 each sheet = Sheet { name, title, headers(name,width), rows of Cell, totals }
```

**Code (verbatim, lines 1273–1318 of prototype/src/main.rs):**

```rust
// ------------------------------------------------------------------ reports

fn tx(v: &Value, k: &str) -> Cell {
    Cell::T(s(v, k))
}
fn mx(v: &Value, k: &str) -> Cell {
    Cell::M(i(v, k))
}

fn report(app: &App, id: &str) -> Result<Vec<Sheet>, String> {
    let c = app.c()?;
    let sh = |name: &str, title: &str, h: &[(&str, f64)], rows: Vec<Vec<Cell>>, totals: Vec<usize>| Sheet { name: name.into(), title: title.into(), headers: h.iter().map(|x| x.0.to_string()).collect(), widths: h.iter().map(|x| x.1).collect(), rows, totals, freeze_cols: 0 };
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
```

**How it works, part by part:**
1. `tx` and `mx` wrap a JSON field as a `Cell::T` (text) or `Cell::M` (money, paise). `Cell` and `Sheet` are in `report.rs`.
2. `let sh = |name, title, h: &[(&str, f64)], rows, totals| Sheet { … };` — a closure that builds a `Sheet`, so each report writes one short call. `f64` is the column width.
3. `Ok(match id { "R1" => {…} … _ => return Err("Unknown report".into()), })` — the `match` is the returned value. Each arm gives a `Vec<Sheet>`.
4. R2: `let sign = "CASE WHEN doc_type='CRN' THEN -1 ELSE 1 END";` — credit notes are subtracted. The closure `q` builds one SQL with that sign and the filter `extra`.
5. Rows: 3.1(a) outward supplies from the sales register, 4A(3) reverse charge from 2B, 4A(5) other ITC from 2B, 4B ITC not available, then the purchase register and the difference. The title says "review before filing".
6. `diff = json!({…i(&itc2b,"taxable")-i(&books,"taxable")…})` — a hand-built JSON value to reuse the same `row` closure for a difference line.

**To change it safely:**
- All amounts are paise integers until `report::xlsx` or the screen formats them.


### prototype/src/main.rs: report (R3 to R15) (lines 1300–1353)

**Purpose:** `// build the remaining report sheets, or call the module that owns them`

**Flow:**
```
 R3 recon summary+lines · R4 classification by ledger · R5 query register · R6 import register
 R7 posting register · R8 completeness (imported vs posted) + not-posted list · R9 audit trail
 R10 ──► rp_statement   R11–R13 ──► gst.rs   R14 ──► bankx.rs   R15 ──► v3.rs
 anything else ──► Err "Unknown report"
```

**Code (verbatim, lines 1319–1372 of prototype/src/main.rs):**

```rust
        "R3" => {
            let rows = qj(c, "SELECT bucket, COUNT(*) n, SUM(COALESCE(b.taxable,0)) bt, SUM(COALESCE(b.igst+b.cgst+b.sgst+b.cess,0)) bx, SUM(COALESCE(p.taxable,0)) pt, SUM(COALESCE(p.igst+p.cgst+p.sgst+p.cess,0)) px FROM recon r LEFT JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id GROUP BY bucket ORDER BY bucket", &[])?;
            let lines = qj(c, &format!("{RECON_SQL} ORDER BY r.bucket, r.id"), &[])?;
            vec![
                sh("Summary", "R3 GSTR-2B reconciliation summary", &[("Bucket", 16.0), ("Lines", 8.0), ("Books taxable", 16.0), ("Books tax", 15.0), ("2B taxable", 16.0), ("2B tax", 15.0)], rows.iter().map(|r| vec![tx(r, "bucket"), Cell::N(i(r, "n")), mx(r, "bt"), mx(r, "bx"), mx(r, "pt"), mx(r, "px")]).collect(), vec![2, 3, 4, 5]),
                sh("Lines", "R3 GSTR-2B reconciliation lines", &[("Bucket", 13.0), ("Pass", 20.0), ("Supplier GSTIN", 18.0), ("Supplier", 26.0), ("Books no", 14.0), ("Books date", 11.0), ("Books taxable", 15.0), ("Books tax", 13.0), ("2B no", 14.0), ("2B date", 11.0), ("2B taxable", 15.0), ("2B tax", 13.0), ("Diff tax", 12.0), ("State", 9.0), ("Flags / remark", 50.0)], lines.iter().map(|r| vec![tx(r, "bucket"), tx(r, "pass"), Cell::T(if s(r, "p_gstin").is_empty() { s(r, "b_gstin") } else { s(r, "p_gstin") }), Cell::T(if s(r, "p_party").is_empty() { s(r, "b_party") } else { s(r, "p_party") }), tx(r, "b_no"), tx(r, "b_date"), mx(r, "b_taxable"), mx(r, "b_tax"), tx(r, "p_no"), tx(r, "p_date"), mx(r, "p_taxable"), mx(r, "p_tax"), mx(r, "d_tax"), tx(r, "state"), Cell::T(format!("{} {}", s(r, "flags"), s(r, "remark")))]).collect(), vec![6, 7, 10, 11, 12]),
            ]
        }
        "R4" => {
            let rows = qj(c, "SELECT account, ledger, vtype, COUNT(*) n, SUM(debit) dr, SUM(credit) cr, SUM(basis LIKE 'Rule%') r, SUM(basis LIKE 'Memory%') m, SUM(basis='User') u, SUM(basis='Library') l, SUM(basis='Unmatched') x FROM bank_lines GROUP BY 1,2,3 ORDER BY 1, dr+cr DESC", &[])?;
            vec![sh("By ledger", "R4 Bank classification by ledger", &[("Bank", 22.0), ("Ledger", 28.0), ("Voucher", 10.0), ("Rows", 7.0), ("Payments", 16.0), ("Receipts", 16.0), ("By rule", 9.0), ("By memory", 10.0), ("By user", 9.0), ("Library", 9.0), ("Unmatched", 10.0)], rows.iter().map(|r| vec![tx(r, "account"), tx(r, "ledger"), tx(r, "vtype"), Cell::N(i(r, "n")), mx(r, "dr"), mx(r, "cr"), Cell::N(i(r, "r")), Cell::N(i(r, "m")), Cell::N(i(r, "u")), Cell::N(i(r, "l")), Cell::N(i(r, "x"))]).collect(), vec![4, 5])]
        }
        "R5" => {
            let rows = qj(c, "SELECT id,ts,actor,source,ref_id,txn_date,amount,text,status,reply FROM query ORDER BY id", &[])?;
            vec![sh("Queries", "R5 Query register", &[("Q#", 6.0), ("Raised", 18.0), ("By", 12.0), ("From", 7.0), ("Ref", 7.0), ("Txn date", 11.0), ("Amount", 15.0), ("Query", 70.0), ("Status", 9.0), ("Client reply", 40.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "source"), Cell::N(i(r, "ref_id")), tx(r, "txn_date"), mx(r, "amount"), tx(r, "text"), tx(r, "status"), tx(r, "reply")]).collect(), vec![6])]
        }
        "R6" => {
            let rows = qj(c, "SELECT b.id,b.ts,b.actor,b.kind,COALESCE(b.via,'manual') via,COALESCE(b.account,'') account,b.file_name,b.sha256,b.rows_read,b.rows_skipped,COALESCE(b.notes,'') notes,
                (SELECT COUNT(*) FROM doc d WHERE d.batch_id=b.id AND d.status IN ('posted','confirmed_posted')) + (SELECT COUNT(*) FROM bank k WHERE k.batch_id=b.id AND k.status IN ('posted','confirmed_posted')) posted,
                (SELECT COUNT(*) FROM doc d WHERE d.batch_id=b.id AND d.status='exported') + (SELECT COUNT(*) FROM bank k WHERE k.batch_id=b.id AND k.status='exported') exported,
                (SELECT COALESCE(SUM(debit),0) FROM bank k WHERE k.batch_id=b.id) dr, (SELECT COALESCE(SUM(credit),0) FROM bank k WHERE k.batch_id=b.id) cr,
                (SELECT COALESCE(SUM(total),0) FROM doc d WHERE d.batch_id=b.id) val
                FROM import_batch b ORDER BY b.id", &[])?;
            vec![sh("Imports", "R6 Import register: every file brought into VoucherFlow", &[("Batch", 7.0), ("Imported at", 18.0), ("By", 12.0), ("Kind", 9.0), ("Source", 12.0), ("Bank account", 18.0), ("File", 34.0), ("SHA-256 of file", 66.0), ("Rows read", 9.0), ("Rows skipped", 9.0), ("Doc value", 16.0), ("Withdrawals", 16.0), ("Deposits", 16.0), ("Posted", 8.0), ("Exported", 9.0), ("Checks and notes", 60.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "kind"), tx(r, "via"), tx(r, "account"), tx(r, "file_name"), tx(r, "sha256"), Cell::N(i(r, "rows_read")), Cell::N(i(r, "rows_skipped")), mx(r, "val"), mx(r, "dr"), mx(r, "cr"), Cell::N(i(r, "posted")), Cell::N(i(r, "exported")), tx(r, "notes")]).collect(), vec![10, 11, 12])]
        }
        "R7" => {
            let rows = qj(c, "SELECT * FROM posting ORDER BY id", &[])?;
            vec![sh("Postings", "R7 Posting register: every attempt to post or export, with Tally's answer", &[("Post#", 7.0), ("When", 18.0), ("By", 12.0), ("Target", 7.0), ("Record", 10.0), ("Voucher", 11.0), ("Ref / doc no", 16.0), ("Party / ledger", 26.0), ("Amount", 15.0), ("Status", 11.0), ("Created", 8.0), ("Altered", 8.0), ("Errors", 7.0), ("Tally answer / reason", 60.0), ("File", 40.0), ("Idempotency key", 66.0), ("Voucher XML SHA-256", 66.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "target"), Cell::T(format!("{} #{}", s(r, "rec_table"), i(r, "rec_id"))), tx(r, "voucher_type"), tx(r, "voucher_no"), tx(r, "party"), mx(r, "amount"), tx(r, "status"), Cell::N(i(r, "created")), Cell::N(i(r, "altered")), Cell::N(i(r, "errors")), tx(r, "response"), tx(r, "file"), tx(r, "idem_key"), tx(r, "xml_sha256")]).collect(), vec![8])]
        }
        "R8" => {
            let per = qj(c, "SELECT b.id, b.kind, b.file_name, b.rows_read,
                SUM(x.status IN ('posted','confirmed_posted')) posted, SUM(x.status='exported') exported, SUM(x.status='rejected') rejected, SUM(x.status='blocked') blocked, SUM(x.status='unknown') unknown, SUM(x.status IN ('imported','confirmed_not_posted')) pending, COUNT(x.id) n, SUM(x.amt) amt, SUM(CASE WHEN x.status IN ('posted','confirmed_posted','exported') THEN x.amt ELSE 0 END) done_amt
                FROM import_batch b LEFT JOIN (SELECT id,batch_id,status,total amt FROM doc WHERE kind IN ('sales','purchase') UNION ALL SELECT id,batch_id,status,debit+credit amt FROM bank) x ON x.batch_id=b.id
                WHERE b.kind<>'gstr2b' GROUP BY b.id ORDER BY b.id", &[])?;
            let open = qj(c, "SELECT 'doc' t, d.id, d.batch_id, d.kind, d.doc_date dt, d.party who, d.doc_no ref, d.total amt, d.status, COALESCE((SELECT response FROM posting p WHERE p.rec_table='doc' AND p.rec_id=d.id ORDER BY p.id DESC LIMIT 1),'Never attempted') why FROM doc d WHERE d.kind IN ('sales','purchase') AND d.status NOT IN ('posted','confirmed_posted','exported','paired')
                UNION ALL SELECT 'bank', k.id, k.batch_id, 'bank', k.txn_date, k.ledger, k.narr, k.debit+k.credit, k.status, COALESCE((SELECT response FROM posting p WHERE p.rec_table='bank' AND p.rec_id=k.id ORDER BY p.id DESC LIMIT 1),'Never attempted') FROM bank k WHERE k.status NOT IN ('posted','confirmed_posted','exported','paired') ORDER BY 3,5", &[])?;
            vec![
                sh("Completeness", "R8 Completeness statement: imported vs posted, by batch", &[("Batch", 7.0), ("Kind", 9.0), ("File", 34.0), ("Records", 9.0), ("Posted to Tally", 10.0), ("Exported to file", 10.0), ("Rejected by Tally", 10.0), ("Blocked by checks", 10.0), ("Unknown", 9.0), ("Not attempted", 10.0), ("Value imported", 16.0), ("Value posted or exported", 18.0)], per.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "kind"), tx(r, "file_name"), Cell::N(i(r, "n")), Cell::N(i(r, "posted")), Cell::N(i(r, "exported")), Cell::N(i(r, "rejected")), Cell::N(i(r, "blocked")), Cell::N(i(r, "unknown")), Cell::N(i(r, "pending")), mx(r, "amt"), mx(r, "done_amt")]).collect(), vec![10, 11]),
                sh("Not posted", "R8 Records imported but not in Tally (or not exported)", &[("Record", 10.0), ("Batch", 7.0), ("Kind", 9.0), ("Date", 11.0), ("Party / ledger", 28.0), ("Ref / narration", 40.0), ("Amount", 15.0), ("Status", 11.0), ("Last answer / reason", 70.0)], open.iter().map(|r| vec![Cell::T(format!("{} #{}", s(r, "t"), i(r, "id"))), Cell::N(i(r, "batch_id")), tx(r, "kind"), tx(r, "dt"), tx(r, "who"), tx(r, "ref"), mx(r, "amt"), tx(r, "status"), tx(r, "why")]).collect(), vec![6]),
            ]
        }
        "R10" => rp_statement(c)?,
        "R11" => gst::r11(c)?,
        "R12" => gst::r12(c)?,
        "R13" => gst::r13(c)?,
        "R14" => bankx::r14(c)?,
        "R15" => v3::r15(c)?,
        "R9" => {
            let rows = qj(c, "SELECT id,ts,actor,action,detail,hash FROM audit ORDER BY id", &[])?;
            vec![sh("Audit trail", "R9 Audit trail (hash-chained)", &[("#", 7.0), ("When", 18.0), ("By", 12.0), ("Action", 18.0), ("Detail", 90.0), ("Hash", 66.0)], rows.iter().map(|r| vec![Cell::N(i(r, "id")), tx(r, "ts"), tx(r, "actor"), tx(r, "action"), tx(r, "detail"), tx(r, "hash")]).collect(), vec![])]
        }
        _ => return Err("Unknown report".into()),
    })
}
```

**How it works, part by part:**
1. R3 uses `{RECON_SQL}` so the report shows both sides of every line.
2. R6 has correlated subqueries that count, per import batch, the records posted and exported, so R8 can prove completeness: records imported equal records posted plus exported plus left over.
3. R8's second sheet lists records that are in the workspace but not in Tally, with the latest posting response (`COALESCE((SELECT response FROM posting …), '')`).
4. `"R10" => rp_statement(c)?,` — arms may call a function that returns the same `Vec<Sheet>`; `?` passes errors up.
5. R9 prints the hash column, so the hash chain can be eyeballed or compared to a printed copy.

**To change it safely:**
- A new report needs an arm here, a menu entry in the front end, and (for PDF) nothing else: `pdf::render` and `report::xlsx` work from `Sheet`.


### prototype/src/main.rs: dmy and rp_statement (1 of 3): grouping (lines 1355–1400)

**Purpose:** `// format a date, and start the R10 statement by grouping bank movements per ledger and bank column`

**Flow:**
```
 bank accounts ──► one column each (+ a Cash column if there are cash contra rows)
 group("credit") and group("debit") from view bank_lines: rows (label, is_suspense, amount per column)
     Contra rows are labelled "<ledger> (contra)" ; sorted: Suspense last, bigger totals first
 cash present ──► add "Cash withdrawn from bank (contra)" / "Cash deposited into bank (contra)" rows
```

**Code (verbatim, lines 1374–1419 of prototype/src/main.rs):**

```rust
fn dmy(iso: &str) -> String {
    if iso.len() >= 10 { format!("{}-{}-{}", &iso[8..10], &iso[5..7], &iso[0..4]) } else { iso.to_string() }
}

/// R10 Receipts and Payments: banks from imported statements, cash from the contra leg only.
/// A opening + B receipts - C payments = D closing, per column; then each bank's closing is
/// compared with the balance the statement itself states.
fn rp_statement(c: &Connection) -> Result<Vec<Sheet>, String> {
    let accts: Vec<Value> = bank_accounts(c)?;
    let banks: Vec<String> = accts.iter().map(|a| s(a, "account")).collect();
    let cash_like = "vtype='Contra' AND UPPER(ledger) LIKE '%CASH%'";
    let has_cash: bool = c.query_row(&format!("SELECT COUNT(*) FROM bank WHERE {cash_like}"), [], |r| r.get::<_, i64>(0)).map_err(es)? > 0;
    let off = has_cash as usize; // column 0 is cash when present
    let ncol = off + banks.len();
    let col_of = |acct: &str| banks.iter().position(|b| b == acct).map(|p| p + off);
    // grouped rows: (label, is_suspense, amounts per column)
    let group = |amount: &str| -> Result<Vec<(String, bool, Vec<i64>)>, String> {
        let rows = qj(c, &format!("SELECT account, ledger, vtype, SUM({amount}) v FROM bank_lines WHERE {amount}>0 GROUP BY 1,2,3"), &[])?;
        let mut out: Vec<(String, bool, Vec<i64>)> = vec![];
        for r in rows {
            let led = s(&r, "ledger");
            let label = if s(&r, "vtype") == "Contra" { format!("{led} (contra)") } else { led.clone() };
            let pos = match out.iter().position(|x| x.0 == label) {
                Some(p) => p,
                None => {
                    out.push((label, led == "Suspense", vec![0; ncol]));
                    out.len() - 1
                }
            };
            if let Some(ci) = col_of(&s(&r, "account")) {
                out[pos].2[ci] += i(&r, "v");
            }
        }
        out.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.iter().sum::<i64>().cmp(&a.2.iter().sum::<i64>())).then(a.0.cmp(&b.0)));
        Ok(out)
    };
    let mut receipts = group("credit")?;
    let mut payments = group("debit")?;
    if has_cash {
        // the other side of each contra: cash withdrawn from a bank is a cash receipt, and the reverse
        let w: i64 = c.query_row(&format!("SELECT COALESCE(SUM(debit),0) FROM bank WHERE {cash_like}"), [], |r| r.get(0)).map_err(es)?;
        let d: i64 = c.query_row(&format!("SELECT COALESCE(SUM(credit),0) FROM bank WHERE {cash_like}"), [], |r| r.get(0)).map_err(es)?;
        let one = |v: i64| { let mut x = vec![0; ncol]; x[0] = v; x };
        if w > 0 { receipts.insert(0, ("Cash withdrawn from bank (contra)".into(), false, one(w))); }
        if d > 0 { payments.insert(0, ("Cash deposited into bank (contra)".into(), false, one(d))); }
    }
```

**How it works, part by part:**
1. `dmy` — `&iso[8..10]` slices characters 8 to 10 of `2026-04-30`: the day. It works because ISO dates are ASCII.
2. `let has_cash: bool = c.query_row(…)? > 0;` — compare the count to zero straight away.
3. `let off = has_cash as usize;` — a `bool` converts to 0 or 1; Cash is column 0, so bank columns are shifted by one.
4. `let col_of = |acct: &str| banks.iter().position(|b| b == acct).map(|p| p + off);` — `position` returns the index of the first match, as `Option`.
5. `let group = |amount: &str| -> Result<…> { … };` — one closure for both sides. The column name `credit` or `debit` is pasted into the SQL with `format!`, which is safe because only the program supplies it.
6. `out.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.iter().sum::<i64>().cmp(&a.2.iter().sum::<i64>())).then(a.0.cmp(&b.0)))` — sort by several keys: suspense flag, then total (largest first, by swapping `a` and `b`), then name.
7. `let one = |v: i64| { let mut x = vec![0; ncol]; x[0] = v; x };` — a row that has an amount only in the cash column.

**To change it safely:**
- Contra rows stay inside receipts and payments on purpose (a note says so), so the Total column is gross.


### prototype/src/main.rs: rp_statement (2 of 3): totals and rows (lines 1401–1447)

**Purpose:** `// compute opening, receipts, payments and closing, and lay out the rows of the statement`

**Flow:**
```
 opening[] and stated closing[] per column from bank_accounts
 totals: receipts tr[], payments tp[] ──► closing[k] = opening[k] + tr[k] − tp[k]
 rows: A Opening ─ B Receipts … Total ─ C Payments … Total ─ D Closing
 reconciliation: stated balance, computed balance, difference (should be nil)
```

**Code (verbatim, lines 1420–1466 of prototype/src/main.rs):**

```rust
    let mut opening = vec![0i64; ncol];
    let mut stated: Vec<Option<i64>> = vec![None; ncol];
    for a in &accts {
        if let Some(ci) = col_of(&s(a, "account")) {
            opening[ci] = i(a, "opening");
            stated[ci] = a.get("closing").and_then(|v| v.as_i64());
        }
    }
    let sum = |rows: &[(String, bool, Vec<i64>)]| (0..ncol).map(|k| rows.iter().map(|r| r.2[k]).sum::<i64>()).collect::<Vec<i64>>();
    let (tr, tp) = (sum(&receipts), sum(&payments));
    let closing: Vec<i64> = (0..ncol).map(|k| opening[k] + tr[k] - tp[k]).collect();
    let mline = |label: Cell, v: &[i64], bold: bool| {
        let mut r = vec![label];
        r.extend(v.iter().map(|x| if bold { Cell::MB(*x) } else if *x == 0 { Cell::E } else { Cell::M(*x) }));
        let t: i64 = v.iter().sum();
        r.push(if bold { Cell::MB(t) } else { Cell::M(t) });
        r
    };
    let blank = || vec![Cell::E; ncol + 2];
    let head = |t: &str| { let mut r = blank(); r[0] = Cell::B(t.into()); r };
    let mut rows: Vec<Vec<Cell>> = vec![];
    let mut op_row = mline(Cell::B("A. Opening balance".into()), &opening, true);
    if has_cash { op_row[1] = Cell::E; }
    rows.push(op_row);
    rows.push(blank());
    rows.push(head("B. Receipts"));
    for r in &receipts { rows.push(mline(Cell::T(format!("    {}", r.0)), &r.2, false)); }
    rows.push(mline(Cell::B("Total receipts (B)".into()), &tr, true));
    rows.push(blank());
    rows.push(head("C. Payments"));
    for r in &payments { rows.push(mline(Cell::T(format!("    {}", r.0)), &r.2, false)); }
    rows.push(mline(Cell::B("Total payments (C)".into()), &tp, true));
    rows.push(blank());
    rows.push(mline(Cell::B("D. Closing balance (A + B - C)".into()), &closing, true));
    rows.push(blank());
    // reconciliation, bank columns only
    rows.push(head("Reconciliation with bank statements"));
    let bank_only = |f: &dyn Fn(usize) -> Option<i64>, kind: u8| {
        let mut r: Vec<Cell> = (0..ncol).map(|k| if k < off { Cell::E } else { match f(k) { None => Cell::E, Some(v) if kind == 2 && v != 0 => Cell::MX(v), Some(v) => if kind == 0 { Cell::M(v) } else { Cell::MB(v) } } }).collect();
        let vals: Vec<i64> = (off..ncol).filter_map(f).collect();
        r.push(if vals.len() == ncol - off { let t: i64 = vals.iter().sum(); if kind == 2 && t != 0 { Cell::MX(t) } else if kind == 0 { Cell::M(t) } else { Cell::MB(t) } } else { Cell::E });
        r
    };
    let mut r1 = vec![Cell::T("    Balance as per bank statement".into())]; r1.extend(bank_only(&|k| stated[k], 0)); rows.push(r1);
    let mut r2 = vec![Cell::T("    Balance as per this statement (D)".into())]; r2.extend(bank_only(&|k| Some(closing[k]), 0)); rows.push(r2);
    let mut r3 = vec![Cell::B("Difference (should be nil)".into())]; r3.extend(bank_only(&|k| stated[k].map(|st| st - closing[k]), 2)); rows.push(r3);
    rows.push(blank());
```

**How it works, part by part:**
1. `vec![None; ncol]` — a list of `Option<i64>` filled with `None`; `stated` stays `None` for accounts whose statement gives no closing balance.
2. `let sum = |rows: &[(String, bool, Vec<i64>)]| (0..ncol).map(|k| rows.iter().map(|r| r.2[k]).sum::<i64>()).collect::<Vec<i64>>();` — for each column `k` (`0..ncol` is a range), add that column across rows.
3. `let closing: Vec<i64> = (0..ncol).map(|k| opening[k] + tr[k] - tp[k]).collect();` — the statement's own arithmetic, A + B − C = D.
4. `mline` builds one output row: the label cell, one cell per column, then a total. `Cell::MB` is bold money, `Cell::M` money, `Cell::E` empty (shown for zero).
5. `rows.push(blank()); rows.push(head("B. Receipts"));` — spacing and headings are ordinary rows.
6. `bank_only` takes a function as an argument, `f: &dyn Fn(usize) -> Option<i64>`, so the same code builds the three reconciliation lines. `Cell::MX` marks a non-zero difference.

**To change it safely:**
- The nil difference line is the check that the statement agrees to the bank's own closing balance; keep it.


### prototype/src/main.rs: rp_statement (3 of 3): notes and sheets (lines 1448–1484)

**Purpose:** `// add explanatory notes and assemble the two output sheets`

**Flow:**
```
 notes: period ; per account opening/closing missing? ; Suspense rows unresolved? ; contra/cash caveats
 headers: Particulars [Cash] bank… Total ──► Sheet "Receipts & Payments" + Sheet "Bank accounts"
```

**Code (verbatim, lines 1467–1503 of prototype/src/main.rs):**

```rust
    // notes
    rows.push(head("Notes"));
    let mut notes: Vec<String> = vec![];
    let (f, t): (Option<String>, Option<String>) = c.query_row("SELECT MIN(txn_date), MAX(txn_date) FROM bank", [], |r| Ok((r.get(0)?, r.get(1)?))).map_err(es)?;
    if let (Some(f), Some(t)) = (&f, &t) { notes.push(format!("Period: {} to {}, from the bank rows imported.", dmy(f), dmy(t))); }
    for a in &accts {
        let src = s(a, "opening_source");
        if a.get("opening").map(|v| v.is_null()).unwrap_or(true) {
            notes.push(format!("{}: no opening balance. Enter it in B3; this statement uses nil.", s(a, "account")));
        } else {
            notes.push(format!("{}: opening {} before the first row on {} ({}).", s(a, "account"), money(i(a, "opening")), dmy(&s(a, "opening_date")), if src.is_empty() { "source not recorded".into() } else { src }));
        }
        if a.get("closing").map(|v| v.is_null()).unwrap_or(true) {
            notes.push(format!("{}: the statement gives no closing balance. Enter it in B3 to reconcile.", s(a, "account")));
        }
    }
    let (sn, sr, sp): (i64, i64, i64) = c.query_row("SELECT COUNT(*), COALESCE(SUM(credit),0), COALESCE(SUM(debit),0) FROM bank WHERE ledger='Suspense'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(es)?;
    if sn > 0 { notes.push(format!("Suspense: {sn} row(s) have no ledger yet (receipts {}, payments {}). Resolve them in B2 before you rely on this statement.", money(sr), money(sp))); }
    notes.push("Contra rows stay inside receipts and payments. The Total column is gross.".into());
    if has_cash { notes.push("The Cash column shows only the other side of bank contra entries. It is not a cash book.".into()); }
    for n in notes { let mut r = blank(); r[0] = Cell::T(n); rows.push(r); }

    let mut hdr: Vec<(String, f64)> = vec![("Particulars".into(), 52.0)];
    if has_cash { hdr.push(("Cash".into(), 18.0)); }
    for b in &banks { hdr.push((b.clone(), 20.0)); }
    hdr.push(("Total".into(), 20.0));
    let period = match (&f, &t) { (Some(f), Some(t)) => format!(" for {} to {}", dmy(f), dmy(t)), _ => String::new() };
    let rp = Sheet { name: "Receipts & Payments".into(), title: format!("R10 Statement of Receipts and Payments{period}"), headers: hdr.iter().map(|h| h.0.clone()).collect(), widths: hdr.iter().map(|h| h.1).collect(), rows, totals: vec![], freeze_cols: 1 };
    let acc_rows = accts.iter().map(|a| {
        let cl = i(a, "opening") + i(a, "receipts") - i(a, "payments");
        let st = a.get("closing").and_then(|v| v.as_i64());
        vec![Cell::T(s(a, "account")), Cell::M(i(a, "opening")), Cell::T(s(a, "opening_date")), Cell::T(s(a, "opening_source")), Cell::M(i(a, "receipts")), Cell::M(i(a, "payments")), Cell::M(cl), st.map(Cell::M).unwrap_or(Cell::E), match st { Some(v) if v != cl => Cell::MX(v - cl), Some(_) => Cell::M(0), None => Cell::E }, Cell::N(i(a, "n")), Cell::T(s(a, "f")), Cell::T(s(a, "t"))]
    }).collect();
    let h2: &[(&str, f64)] = &[("Bank ledger", 24.0), ("Opening", 16.0), ("As at", 11.0), ("Opening from", 22.0), ("Receipts", 16.0), ("Payments", 16.0), ("Closing per R&P", 16.0), ("Closing per bank", 16.0), ("Difference", 14.0), ("Rows", 7.0), ("From", 11.0), ("To", 11.0)];
    let acc = Sheet { name: "Bank accounts".into(), title: "R10 Bank accounts: opening, movement and closing".into(), headers: h2.iter().map(|x| x.0.to_string()).collect(), widths: h2.iter().map(|x| x.1).collect(), rows: acc_rows, totals: vec![], freeze_cols: 0 };
    Ok(vec![rp, acc])
}
```

**How it works, part by part:**
1. `if let (Some(f), Some(t)) = (&f, &t) { … }` — match two options together; run only if both exist.
2. The notes are built with `format!` and pushed to `notes`; then `for n in notes { let mut r = blank(); r[0] = Cell::T(n); rows.push(r); }` moves each into a row.
3. `let mut hdr: Vec<(String, f64)>` — header texts with widths; `hdr.iter().map(|h| h.0.clone()).collect()` extracts the names for `Sheet.headers`.
4. `let acc_rows = accts.iter().map(|a| { … vec![…] }).collect();` — a second sheet, one row per bank ledger, with a computed closing and a comparison to the stated closing.
5. `Ok(vec![rp, acc])` — two sheets.

**To change it safely:**
- Suspense rows are shown last in the statement and flagged in the notes, since they make the statement unreliable until classified.


### prototype/src/main.rs: report_meta and report_json (lines 1486–1530)

**Purpose:** `// give each report its header lines, and convert sheets to JSON for the screen`

**Flow:**
```
 report_meta ──► [Client, GSTIN, Financial year, Workspace, Generated by/at, Audit chain intact/BROKEN]
 report_json ──► for each sheet: cells to JSON (text, {"m":paise}, {"n":n}, {"b":text}, bold/flag variants), totals per column
```

**Code (verbatim, lines 1505–1549 of prototype/src/main.rs):**

```rust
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
        ("Audit chain", if ok { format!("intact, {n} entries, head {}", head.get(..16).unwrap_or("")) } else { format!("BROKEN at entry {}", bad.unwrap_or(0)) }),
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
                            Cell::B(t) => json!({"b": t}),
                            Cell::MB(p) => json!({"m": p, "b": 1}),
                            Cell::MX(p) => json!({"m": p, "x": 1}),
                            Cell::E => Value::Null,
                        })
                        .collect()
                })
                .collect();
            json!({"name": s.name, "title": s.title, "headers": s.headers, "rows": rows, "totals": s.totals.iter().map(|i| json!([i, sums[*i]])).collect::<Vec<_>>()})
        })
        .collect::<Vec<_>>())
}
```

**How it works, part by part:**
1. `Result<Vec<(&'static str, String)>, String>` — labels are fixed text (`'static`), values are owned text.
2. `head.get(..16).unwrap_or("")` — a safe slice: `get` returns `None` instead of crashing if the text is shorter than 16.
3. `let mut sums = vec![0i64; s.headers.len()];` — one running total per column. Inside the cell closure `sums[i] += p;` adds each money cell as it is converted, so the totals are produced in the same pass. A closure that changes `sums` is allowed because it is the only user at that moment.
4. `.enumerate()` — pairs each item with its position `i`.
5. `match c { Cell::T(t) => json!(t), Cell::M(p) => {…} … Cell::E => Value::Null }` — one arm per `Cell` variant; the compiler forces every variant to be handled.
6. `"totals": s.totals.iter().map(|i| json!([i, sums[*i]]))` — only the columns listed in `Sheet.totals` get a total.

**To change it safely:**
- The front end reads `{"m":…}` and `{"b":…}` keys; keep them.


### prototype/src/main.rs: redact (lines 1532–1577)

**Purpose:** `// mask emails, UPI ids, GSTINs, PANs, IFSCs, phone numbers, account numbers and party names before text goes to an AI`

**Flow:**
```
 text ──► replace each pattern kind in turn with [LABEL-n] (same value = same number)
          EMAIL, UPI, GSTIN, PAN, IFSC, PHONE, ACCT
 then every party or ledger name known to this workspace found in the text ──► [PARTY-n] (longest first)
 ──► { masked, counts }
```

**Code (verbatim, lines 1551–1596 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `let mut sub = |out: &mut String, re: &str, label: &str| { … };` — a closure that changes `counts` (declared outside) every time it is called; that is why it is declared `mut`.
2. `r.replace_all(out, |caps: &regex::Captures| { … format!("[{label}-{idx}]") })` — replace every match, with a closure choosing the replacement. The first distinct value gets `-1`, the next `-2`; repeats of the same value share a number, so an AI can still see "same party".
3. `map.entry(k).or_insert_with(|| { n += 1; len + 1 })` — insert on first sight with a computed number.
4. The patterns: `\b\d{2}[A-Z]{5}\d{4}[A-Z][1-9A-Z]Z[0-9A-Z]\b` is a GSTIN shape, `[A-Z]{5}\d{4}[A-Z]` a PAN, `[A-Z]{4}0[A-Z0-9]{6}` an IFSC; `\b` is a word edge and `\d{9,18}` a long digit run. Order matters: email before UPI, GSTIN before PAN (a PAN sits inside a GSTIN).
5. The names query, `.and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).and_then(|m| m.collect()))`, lists parties and ledgers; `hits.sort_by_key(|x| std::cmp::Reverse(x.len()))` puts longer names first so "ACME TRADERS PVT" is masked before "ACME".
6. `regex::Regex::new(&format!("(?i){}", regex::escape(&nm)))` — `(?i)` means ignore case.

**To change it safely:**
- Used by `POST /api/ai/preview`, the screen that shows exactly what an AI would see. A wrong pattern here leaks data, so add a test for any new kind.


### prototype/src/main.rs: state (1 of 2): the client list (lines 1579–1598)

**Purpose:** `// list every client workspace on disk for the start screen`

**Flow:**
```
 files in <data>/clients + files named in client_folders.json
 for each *.vfw: open read-only ──► client name, GSTIN, FY ; modified time ; own folder
 sort by name
```

**Code (verbatim, lines 1598–1617 of prototype/src/main.rs):**

```rust
// ------------------------------------------------------------------ routing

fn state(app: &App) -> Result<Value, String> {
    let mut clients = vec![];
    let folders = app.client_folders();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(app.clients_dir()).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    paths.extend(folders.iter().map(|(f, d)| Path::new(d).join(f)));
    {
        for e in paths.into_iter().filter(|p| p.is_file()) {
            let n = e.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if n.ends_with(".vfw") {
                let meta = db::open_ro(&e).map(|c| (db::meta_get(&c, "client_name"), db::meta_get(&c, "client_gstin"), db::meta_get(&c, "fy")));
                let (name, gstin, fy) = meta.unwrap_or_default();
                let modified = e.metadata().ok().and_then(|m| m.modified().ok()).map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
                let folder = folders.get(&n).cloned().unwrap_or_default();
                clients.push(json!({"file": n, "name": name, "gstin": gstin, "fy": fy, "modified": modified, "folder": folder}));
            }
        }
    }
    clients.sort_by_key(|a| s(a, "name"));
```

**How it works, part by part:**
1. `std::fs::read_dir(…).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()` — list a folder; `flatten()` drops entries that failed to read.
2. `paths.extend(folders.iter().map(|(f, d)| Path::new(d).join(f)));` — add clients that live in other folders.
3. `db::open_ro(&e).map(|c| (meta_get… ×3))` — a read-only peek at each file's settings; a file that cannot be opened gives `None` and a blank name via `unwrap_or_default()`.
4. `clients.sort_by_key(|a| s(a, "name"));` — sort the JSON objects by name.

**To change it safely:**
- Opening every file on each refresh is fine for tens of clients; for hundreds, cache the name and GSTIN.


### prototype/src/main.rs: state (2 of 2): settings and counters (lines 1599–1634)

**Purpose:** `// send the open client's settings, work-queue counts and audit-chain health`

**Flow:**
```
 out = {user, version, data_dir, client_dir, clients…}
 client open ──► meta = every key in META_DEFAULTS + library_rules + Tally ledger list age/size
              ──► counts: C2 imports, P1/P2 unposted sales/purchases, P3 open recon, B1/B2 bank rows, Q1 queries, L1/L2 rules…
              ──► chain {ok, entries}
```

**Code (verbatim, lines 1618–1653 of prototype/src/main.rs):**

```rust
    let mut out = json!({"user": app.actor, "version": VERSION, "data_dir": app.dir.to_string_lossy(), "client_dir": if app.conn.is_some() { app.client_root().to_string_lossy().to_string() } else { String::new() }, "data_cfg": data_cfg_path().to_string_lossy(), "clients": clients, "file": app.file});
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
            "P1": n("SELECT COUNT(*) FROM doc WHERE kind='sales' AND status NOT IN ('posted','exported','confirmed_posted','paired')"),
            "P2": n("SELECT COUNT(*) FROM doc WHERE kind='purchase' AND status NOT IN ('posted','exported','confirmed_posted','paired')"),
            "P3": n("SELECT COUNT(*) FROM recon WHERE bucket<>'MATCHED' AND state='open'"),
            "P4": n("SELECT COUNT(*) FROM doc WHERE kind='sales'"),
            "B1": n("SELECT COUNT(*) FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted','paired')"),
            "B2": n("SELECT COUNT(*) FROM bank WHERE ledger='Suspense' AND status NOT IN ('posted','exported','confirmed_posted','paired')"),
            "B3": n("SELECT COUNT(*) FROM bank WHERE flag<>''"),
            "Q1": n("SELECT COUNT(*) FROM query WHERE status='open'"),
            "L1": n("SELECT COUNT(*) FROM rule WHERE active=1"),
            "L2": n("SELECT COUNT(*) FROM proposal WHERE status='open'"),
            "R7": n("SELECT COUNT(*) FROM posting"),
            "R8": n("SELECT (SELECT COUNT(*) FROM doc WHERE kind IN ('sales','purchase') AND status NOT IN ('posted','exported','confirmed_posted','paired'))+(SELECT COUNT(*) FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted','paired'))"),
            "unknown": n("SELECT COUNT(*) FROM posting WHERE status='unknown'"),
            "R13": n("SELECT COUNT(*) FROM recon WHERE bucket IN ('ONLY_BOOKS','VALUE_DIFF') AND state<>'rejected'"),
            "R14": n("SELECT COUNT(*) FROM bank WHERE COALESCE(aflag,'')<>''"),
            "B2s": n(&format!("SELECT COUNT(*) FROM bank WHERE {} AND status NOT IN ('posted','exported','confirmed_posted','paired')", chain::CONFIRM_SQL)),
        });
        out["chain"] = json!({"ok": ok, "entries": entries});
    }
    Ok(out)
}
```

> Beta 1.5: the count B2s now includes Firm rows. The basis test is `chain::CONFIRM_SQL`, the one list of bases that need a person (AI, Similar, Firm).

**How it works, part by part:**
1. `out["meta"] = Value::Object(meta);` — assign into a JSON value by key.
2. `let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);` — a counting helper; a failed query counts as 0.
3. `"B2": n("SELECT COUNT(*) FROM bank WHERE ledger='Suspense' AND status NOT IN (…)")` — the number beside the menu item: bank rows still in Suspense.
4. The status list `('posted','exported','confirmed_posted','paired')` means "done"; a count of what is not done shows the work left.
5. `db::verify_chain(c).unwrap_or((false, 0, None))` — a chain that cannot be read counts as not ok.

**To change it safely:**
- Menu badges in the front end read these keys by name (C2, P1, B2 …). Add a counter here and the menu entry together.

### prototype/src/main.rs: route table (lines 1636–2016)

`SETTABLE` (line 1636) is the list of settings `POST /api/settings` may change. `route` is one `match (method, path)`; the first arm that fits runs. Routes not listed here fall to the last three arms, which hand over to `portal.rs`, `v5.rs` and finally `v3.rs`, where the many other screens' routes live.

| Method | Path | What it does | Line |
|---|---|---|---|
| GET | /api/ping | Health check; also used to find a running copy | 1648 |
| GET | /api/state | Everything the screen needs (`state`) | 1649 |
| POST | /api/client/create | Create a client workspace, optionally in its own folder | 1650 |
| POST | /api/client/open | Open a client by file name | 1686 |
| POST | /api/settings | Validate and save settings, audit what changed | 1691 |
| POST | /api/import | Import an uploaded file (`import`) | 1731 |
| POST | /api/datafolder | Set or reset the default data folder | 1732 |
| GET | /api/batches | List import batches | 1749 |
| GET | /api/docs | List documents of a kind with posting status | 1750 |
| POST | /api/doc/set | Edit ledger or party of unposted documents | 1755 |
| POST | /api/check | Preview a voucher's XML, ledgers and errors | 1769 |
| GET | /api/bank | Bank rows of one account | 1775 |
| GET | /api/learner/eval | Learner health (`learner_eval`) | 1782 |
| GET | /api/bank_accounts | Bank ledgers with balances | 1783 |
| POST | /api/bank_account/set | Enter opening/closing balance | 1784 |
| POST | /api/bank/set | Set the ledger of bank rows (`bank_set`) | 1785 |
| POST | /api/bank/reclassify | Re-run the classifier | 1790 |
| GET | /api/suspense | Suspense rows grouped by counterparty key | 1795 |
| GET | /api/rules | Rules, proposals with preview, library | 1811 |
| POST | /api/rule/test | Preview a rule (`rule_test`) | 1820 |
| POST | /api/rule/save | Create or update a rule, reclassify | 1821 |
| POST | /api/rule/toggle | Switch a rule on or off | 1840 |
| POST | /api/proposal/decide | Decide one proposal | 1847 |
| POST | /api/proposals/bulk | Decide many proposals at once | 1853 |
| POST | /api/proposals/mine | Make proposals from Suspense groups | 1872 |
| POST | /api/recon/run | Run GSTR-2B reconciliation | 1877 |
| GET | /api/recon | Reconciliation lines and counts | 1878 |
| POST | /api/recon/decide | Decide one reconciliation line | 1885 |
| POST | /api/post | Post or export records (`post`) | 1886 |
| POST | /api/posting/resolve | Mark an "unknown" posting as posted or not | 1887 |
| GET | /api/postings | Posting register, newest 2000 | 1906 |
| POST | /api/tally/test | Ask Tally for its companies | 1907 |
| POST | /api/tally/ledgers | Fetch and cache Tally ledger names | 1918 |
| POST | /api/tally/clear_ledgers | Clear the cached list | 1927 |
| GET | /api/ledgers | Cached Tally ledgers and ledgers used in this workspace | 1932 |
| GET | /api/queries | Query register | 1938 |
| POST | /api/query/add | Raise a query | 1939 |
| POST | /api/query/set | Answer or close a query; suggest ledgers from the reply | 1949 |
| GET | /api/report | A report as JSON, xlsx or pdf | 1962 |
| GET | /api/audit/verify | Check the hash chain | 1984 |
| POST | /api/ai/preview | Show text as masked for AI (`redact`) | 1988 |
| POST | /api/open_outbox | Open the outbox folder | 1992 |
| POST | /api/demo | Create the demo workspace | 2000 |
| POST | /api/quit | End the session and exit | 2001 |
| any | /api/route*, /api/portal/* | Hand over to `portal::route` | 2012 |
| any | paths `v5::handles` accepts | Hand over to `v5::route` | 2013 |
| any | everything else | Hand over to `v3::route` (404-style error if unknown) | 2014 |


### prototype/src/main.rs: route: set-up, ping, state and client/create (lines 1636–1685)

**Purpose:** `// the top of the router, and the arm that creates a new client workspace`

**Flow:**
```
 route(app, method, path, q, body)
    bj() ──► parse the JSON body (empty body = {})        ok(v) ──► Ok(Out::J(v))
    match (method, path) ──► arm
 client/create: name ≥ 2 chars ──► GSTIN check digit ──► folder (optional) ──► unique file name
        ──► remember folder in client_folders.json ──► db::open ──► set name, GSTIN, FY ──► audit ──► open it
```

**Code (verbatim, lines 1655–1704 of prototype/src/main.rs):**

```rust
const SETTABLE: &[&str] = &["client_name", "client_gstin", "fy", "tally_host", "tally_port", "tally_company", "tally_encoding", "led_sales", "led_purchase", "led_out_igst", "led_out_cgst", "led_out_sgst", "led_in_igst", "led_in_cgst", "led_in_sgst", "led_cess", "led_roundoff", "tol_value", "tol_days", "ai_mode", "ai_provider", "ai_model", "ai_endpoint", "accent", "theme", "library_rules", "zoho_org", "zoho_region", "zoho_client_id", "zoho_api_base", "zoho_accounts_base", "books", "global_rules", "auto_masters", "gstin_name_use"];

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
            let folder = s(&b, "folder").trim().trim_matches('"').to_string();
            let home = if folder.is_empty() { app.clients_dir() } else { PathBuf::from(&folder) };
            std::fs::create_dir_all(&home).map_err(|e| format!("Cannot use folder {}: {e}", home.display()))?;
            let mut file = format!("{}_{}.vfw", slug(&name), s(&b, "fy").replace('-', ""));
            let mut k = 2;
            while home.join(&file).exists() || app.clients_dir().join(&file).exists() || app.client_folders().contains_key(&file) {
                file = format!("{}_{}_{k}.vfw", slug(&name), s(&b, "fy").replace('-', ""));
                k += 1;
            }
            if !folder.is_empty() {
                let mut f = app.client_folders();
                f.insert(file.clone(), home.to_string_lossy().to_string());
                std::fs::write(app.dir.join("client_folders.json"), serde_json::to_string_pretty(&f).map_err(es)?).map_err(es)?;
            }
            let c = db::open(&home.join(&file)).map_err(es)?;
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
```

> Beta 1.5: the list of settings that can be set from the screen has new names for the GSTIN name choice.

**How it works, part by part:**
1. `const SETTABLE: &[&str] = &[…];` — the allow-list of setting keys the screen may write.
2. `let bj = || -> Result<Value, String> { … };` — a closure that parses the body only when called, so routes without a body do not pay for it. `serde_json::from_slice(body).map_err(|e| format!("Bad request body: {e}"))` gives a readable error.
3. `let ok = |v: Value| Ok(Out::J(v));` — shorthand; each arm ends with `ok(json!({…}))`.
4. `match (method, path) { ("GET", "/api/ping") => …, … }` — matching a pair of texts. `=>` separates the pattern from the code; arms with `{ … }` run several statements and return their last expression.
5. `ok(state(app)?)` — `?` first, then wrap in `ok`.
6. `s(&b, "folder").trim().trim_matches('"')` — a path pasted from Windows Explorer often carries quote marks; they are removed.
7. `while home.join(&file).exists() || … { file = format!("…_{k}.vfw"); k += 1; }` — find a free name: `acme_202627.vfw`, `acme_202627_2.vfw`, and so on, checking the folder, the default folder and the folder map.
8. `serde_json::to_string_pretty(&f)` — writes the folder map as readable JSON.
9. `drop(c);` — closes this connection explicitly before `app.open(&file)?` opens the workspace as the active one.

**To change it safely:**
- This is the "default data folder per client" feature: the folder map is read by `ws_path` and `client_root`.


### prototype/src/main.rs: route: POST /api/settings (lines 1691–1730)

**Purpose:** `// validate and save changed settings`

**Flow:**
```
 body {key: value, …} ──► each key in SETTABLE? else Err
     trim ──► field checks: GSTIN check digit · encoding utf8|utf16 · URL ok · Zoho region · port is a number
     value differs from stored? ──► save, remember "k=v"
 anything changed ──► audit "settings"      library_rules touched ──► reclassify
```

**Code (verbatim, lines 1710–1749 of prototype/src/main.rs):**

```rust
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
                if k == "tally_encoding" && val != "utf8" && val != "utf16" {
                    return Err("Encoding must be utf8 or utf16".into());
                }
                if (k == "zoho_api_base" || k == "zoho_accounts_base" || k == "ai_endpoint") && !val.is_empty() {
                    ai::url_ok(&val)?;
                }
                if k == "zoho_region" && !["in", "com", "eu", "com.au", "jp", "ca", "sa"].contains(&val.as_str()) {
                    return Err("Zoho region must be in, com, eu, com.au, jp, ca or sa".into());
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
```

**How it works, part by part:**
1. `b.as_object().ok_or("Expected an object")?` — the body must be a JSON object; `ok_or` turns the `None` into an error.
2. `for (k, v) in obj` — iterate key and value pairs.
3. `match v { Value::String(x) => x.trim().to_string(), other => other.to_string() }` — a string is trimmed; any other JSON (number, bool) is turned into text. `other` is a name that catches the rest.
4. `val.parse::<u16>().is_err()` — a port is a 16-bit number; `parse` fails on text.
5. `ai::url_ok(&val)?` — the URL check lives in `ai.rs` (it must refuse unsafe addresses).
6. `if db::meta_get(app.c()?, k) != val` — write only when the value really changed, so the audit log is not filled with no-ops.
7. `if obj.contains_key("library_rules") { reclassify(app)?; }` — switching the library on or off changes every unclassified row.

**To change it safely:**
- A new setting needs entries in `SETTABLE` and `META_DEFAULTS`, plus validation here if it is not free text.


### prototype/src/main.rs: route: POST /api/datafolder (lines 1732–1748)

**Purpose:** `// set where VoucherFlow keeps its data, using any folder the person pastes`

**Flow:**
```
 path blank ──► delete VoucherFlow.json ──► "default restored; restart"
 path given ──► absolute and writable? else Err ──► write {"data_dir": path} next to the program
            ──► audit (if a client is open) ──► message: restart, then copy files across
```

**Code (verbatim, lines 1751–1767 of prototype/src/main.rs):**

```rust
        ("POST", "/api/datafolder") => {
            let b = bj()?;
            let d = s(&b, "path").trim().trim_matches('"').to_string();
            if d.is_empty() {
                std::fs::remove_file(data_cfg_path()).ok();
                return ok(json!({"message": "Default data folder restored. Restart VoucherFlow to use it."}));
            }
            let p = PathBuf::from(&d);
            if !p.is_absolute() || !writable(&p) {
                return Err(format!("Cannot write to {d}. Give a full path to a folder you can write to."));
            }
            std::fs::write(data_cfg_path(), serde_json::to_string_pretty(&json!({"data_dir": d})).map_err(es)?).map_err(|e| format!("Cannot save the setting next to the program ({e}). Install VoucherFlow in a folder you can write to."))?;
            if app.conn.is_some() {
                app.audit("settings.data_folder", &format!("data folder set to {d}; applies after restart"))?;
            }
            ok(json!({"message": format!("Data folder set to {d}. Restart VoucherFlow; then copy the files from {} into it if you want to keep working on them.", app.dir.display())}))
        }
```

**How it works, part by part:**
1. `std::fs::remove_file(data_cfg_path()).ok();` — removing the setting file is the way to "use the default"; `.ok()` ignores "not found".
2. `!p.is_absolute() || !writable(&p)` — refuse relative paths and folders the program cannot write to (tested by creating and deleting a small file, see `writable`).
3. `return ok(json!({…}));` — an early return inside an arm; `return` leaves the whole `route` function.
4. The setting takes effect at the next start, because `data_dir()` runs only in `main`.

**To change it safely:**
- The file is kept next to the program (`VoucherFlow.json`), not inside the data folder, so a program on a local drive can point at data on a synced drive.


### prototype/src/main.rs: route: GET /api/suspense (lines 1795–1810)

**Purpose:** `// group unclassified bank rows by counterparty so a person can classify a whole group at once`

**Flow:**
```
 Suspense rows not yet posted ──► key = memory_key, side Dr/Cr ──► group
 sort groups by total amount, biggest first ──► [{key, dir, rows[]}]
```

**Code (verbatim, lines 1814–1829 of prototype/src/main.rs):**

```rust
        ("GET", "/api/suspense") => {
            let c = app.c()?;
            let rows = qj(c, "SELECT id,account,txn_date,narr,debit,credit FROM bank WHERE ledger='Suspense' AND status NOT IN ('posted','exported','confirmed_posted','unknown','paired') ORDER BY txn_date", &[])?;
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
```

**How it works, part by part:**
1. `groups: Vec<(String, String, Vec<Value>)>` — (key, side, rows).
2. `if let Some(g) = groups.iter_mut().find(|g| g.0 == k && g.1 == dir) { g.2.push(r); } else { groups.push((k, dir.to_string(), vec![r])); }` — `r` is moved into the group in either branch.
3. `groups.sort_by_key(|g| std::cmp::Reverse(g.2.iter().map(|r| i(r, "debit") + i(r, "credit")).sum::<i64>()))` — `Reverse` flips the order, so the largest total comes first.
4. `if g.0.is_empty() {"(no words)".to_string()} else {g.0}` — a narration with no usable words gets a visible label.

**To change it safely:**
- This is the bulk classification list (B2). The same grouping key drives `mine_proposals`.


### prototype/src/main.rs: route: POST /api/rule/save (lines 1821–1839)

**Purpose:** `// create or change a client rule, reclassify, and report the rule's code`

**Flow:**
```
 pattern ≥ 2 chars and ledger given? else Err ──► priority (default 100)
 id given ──► UPDATE rule       else ──► INSERT rule (origin 'user')
 reclassify ──► read the rule's code (U0001…) ──► audit "rule.save" ──► {reclassified, code}
```

**Code (verbatim, lines 1840–1858 of prototype/src/main.rs):**

```rust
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
            let n = reclassify(app)?;
            let rid = if i(&b, "id") > 0 { i(&b, "id") } else { c.last_insert_rowid() };
            let code: String = c.query_row("SELECT code FROM rule WHERE id=?1", [rid], |r| r.get(0)).unwrap_or_default();
            app.audit("rule.save", &format!("{code} {pat} -> {led} {vt} {dir} p{pr}"))?;
            ok(json!({"reclassified": n, "code": code}))
        }
```

**How it works, part by part:**
1. `let (pat, led, vt, dir) = (s(&b, "pattern").trim().to_string(), …);` — four variables from one tuple.
2. `let pr = if i(&b, "id") > 0 { … } else { 100 };` and the `id > 0` test — the screen sends `id` only when editing.
3. `c.last_insert_rowid()` — the id of the row just inserted.
4. The rule's `code` is filled by the `UPDATE rule SET code='U'||printf('%04d',id)` inside `reclassify`; this arm reads it back, so the person is never asked to type a rule number.
5. `.unwrap_or_default()` — an unreadable code becomes an empty string rather than failing the save.

**To change it safely:**
- Saving a rule changes classifications at once; use `POST /api/rule/test` first to preview the effect.


### prototype/src/main.rs: route: POST /api/proposals/bulk (lines 1853–1871)

**Purpose:** `// decide many proposals in one request, listing the ones that could not be decided`

**Flow:**
```
 ids[] and action ──► empty? Err
 for each id: decide_proposal ──► Ok: done+1   Err: remember {id, reason}
 audit proposal.bulk ──► reclassify once ──► {decided, skipped, reclassified}
```

**Code (verbatim, lines 1872–1890 of prototype/src/main.rs):**

```rust
        ("POST", "/api/proposals/bulk") => {
            let b = bj()?;
            let act = s(&b, "action");
            let list = ids(&b);
            if list.is_empty() {
                return Err("Select at least one proposal".into());
            }
            let mut done = 0;
            let mut skipped = vec![];
            for id in &list {
                match decide_proposal(app, *id, &act) {
                    Ok(()) => done += 1,
                    Err(e) => skipped.push(json!({"id": id, "reason": e})),
                }
            }
            app.audit("proposal.bulk", &format!("{act}: {done} decided, {} skipped", skipped.len()))?;
            let n = reclassify(app)?;
            ok(json!({"decided": done, "skipped": skipped, "reclassified": n}))
        }
```

**How it works, part by part:**
1. `for id in &list { match decide_proposal(app, *id, &act) { Ok(()) => done += 1, Err(e) => skipped.push(json!({"id": id, "reason": e})) } }` — `*id` copies the number out of the reference. A failing id does not stop the others.
2. `reclassify(app)?` runs once after the loop, not once per proposal, which is much cheaper.

**To change it safely:**
- This is the "bulk rule proposals" feature; the preview shows rows covered per proposal before the person confirms.


### prototype/src/main.rs: route: POST /api/posting/resolve (lines 1887–1905)

**Purpose:** `// let a person settle a posting whose result Tally never confirmed`

**Flow:**
```
 result posted|not_posted ──► new status confirmed_posted|confirmed_not_posted
 note ≥ 5 characters ("how did you check")? else Err
 posting must have status unknown ──► update posting and the record ──► audit
```

**Code (verbatim, lines 1906–1924 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `let st = match s(&b, "result").as_str() { "posted" => "confirmed_posted", … _ => return Err(…) };` — a `match` that gives a value or leaves the function.
2. `note.trim().len() < 5` — forces the person to say how they checked, which becomes part of the audit trail.
3. `.map_err(|_| …)` on the lookup — a posting that is not in `unknown` status gives a clear error.
4. `response=response||' | resolved by '||?2||…` — appends to the stored response instead of overwriting it.
5. `format!("UPDATE {t} SET status=?1 WHERE id=?2")` — `t` is `doc` or `bank`, read from the posting row (not from the request), so it is safe to put in the SQL text.

**To change it safely:**
- `post` refuses to post again while a record's last status is `unknown`; this is how it is released.


### prototype/src/main.rs: route: GET /api/report (lines 1962–1983)

**Purpose:** `// return a report as JSON for the screen, or as an Excel or PDF download`

**Flow:**
```
 id and fmt (json default) ──► report(app, id) ──► sheets
 xlsx ──► report::xlsx(meta, sheets) ──► file name R3_client_20260430_1405.xlsx ──► audit with SHA-256 ──► Out::File
 pdf  ──► pdf::render                                                                   ──► Out::File
 else ──► JSON {meta, sheets}
```

**Code (verbatim, lines 1981–2002 of prototype/src/main.rs):**

```rust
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
                "pdf" => {
                    let meta = report_meta(app)?;
                    let bytes = pdf::render(&id, &meta, &sheets);
                    let fname = format!("{}_{}_{}.pdf", id, slug(&app.meta("client_name")), chrono::Local::now().format("%Y%m%d_%H%M"));
                    app.audit("report.export", &format!("{fname} sha256 {}", db::sha256_hex(&bytes)))?;
                    Ok(Out::File("application/pdf", fname, bytes))
                }
                _ => ok(json!({"meta": report_meta(app)?.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "sheets": report_json(&sheets)})),
            }
        }
```

**How it works, part by part:**
1. `let fmt = q.get("fmt").cloned().unwrap_or_else(|| "json".into());` — the query string chooses the format.
2. `Ok(Out::File("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", fname, bytes))` — returns the second variant of `Out`; `main` turns it into a download response.
3. `format!("{}_{}_{}.xlsx", id, slug(&app.meta("client_name")), chrono::Local::now().format("%Y%m%d_%H%M"))` — report id, client slug and time stamp.
4. The audit entry stores the SHA-256 of the exported bytes, so a file in a client's hands can later be matched to the log.
5. `.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()` — turns the header pairs into JSON arrays.

**To change it safely:**
- Adding a format means a new arm here and a new `Out` content type; `pdf.rs` and `report.rs` are in another study part.


### prototype/src/main.rs: route: quit and the fall-through arms (lines 2020–2079)

**Purpose:** `// end the session cleanly, and pass unknown paths to the other route modules`

**Flow:**
```
 quit ──► audit session.end ──► delete instance.json ──► after 300 ms exit the process ──► reply {}
 path starts /api/route or /api/portal/ ──► portal::route
 v5::handles(path) ──► v5::route          else ──► v3::route
```

**Code (verbatim, lines 2020–2079 of prototype/src/main.rs):**

```rust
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
        _ if path.starts_with("/api/route") || path.starts_with("/api/portal/") => portal::route(app, method, path, body),
        ("GET", "/api/chain") => ok(chain::overview(app)?),
        ("POST", "/api/chain/run") => {
            let b = bj()?;
            let ch = if s(&b, "chain").is_empty() { "C1".to_string() } else { s(&b, "chain") };
            ok(chain::run(app, &ch, "manual")?)
        }
        ("GET", "/api/chain/run") => ok(chain::run_detail(app.c()?, q.get("id").and_then(|x| x.parse().ok()).unwrap_or(0))?),
        ("POST", "/api/chain/settings") => ok(chain::settings(app, &bj()?)?),
        ("POST", "/api/audit/names") => {
            let b = bj()?;
            ok(chain::audit_names(app, b.get("apply").and_then(|x| x.as_bool()).unwrap_or(false))?)
        }
        ("GET", "/api/gstin") => ok(gstin::table(app)?),
        ("POST", "/api/gstin/fill") => ok(gstin::fill(app)?),
        ("POST", "/api/gstin/check") => ok(gstin::check(&s(&bj()?, "gstin"))?),
        ("POST", "/api/gstin/captcha") => ok(gstin::captcha(app, &s(&bj()?, "gstin"))?),
        ("POST", "/api/gstin/answer") => {
            let b = bj()?;
            ok(gstin::answer(app, &s(&b, "gstin"), &s(&b, "captcha"))?)
        }
        ("POST", "/api/gstin/collect") => ok(gstin::collect(app)?),
        ("POST", "/api/gstin/paste") => {
            let b = bj()?;
            ok(gstin::paste(app, &s(&b, "gstin"), &s(&b, "text"), &s(&b, "source"))?)
        }
        ("POST", "/api/open_url") => {
            // Opens an allowed web page in the PC's own browser (the GSTIN search helper). Only the URLs set in
            // gstin_search.json are allowed, so a page cannot ask VoucherFlow to open anything else.
            let b = bj()?;
            let cf = gstin::cfg(&app.dir);
            let want = s(&b, "url");
            let allowed: Vec<String> = ["tally_lookup_url", "public_page_url"].iter().map(|k| s(&cf, k)).filter(|u| u.starts_with("https://")).collect();
            if !allowed.contains(&want) {
                return Err("That address is not on the allowed list (gstin_search.json)".into());
            }
            #[cfg(windows)]
            std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &want]).spawn().map_err(es)?;
            #[cfg(not(windows))]
            return Err(format!("Open {want} in your browser (the system browser opens from here on Windows only)"));
            #[cfg(windows)]
            ok(json!({"opened": want}))
        }
        ("GET", "/api/client/erase") => ok(erase::preview(app, q.get("file").map(|x| x.as_str()).unwrap_or(""))?),
        ("POST", "/api/client/erase") => ok(erase::erase(app, &bj()?)?),
        _ if v5::handles(path) => v5::route(app, method, path, q, body),
        _ => v3::route(app, method, path, q, body),
    }
}
```

> Beta 1.5: new routes for chains (`/api/chain`), the Audit agent (`/api/audit/names`), GSTIN names (`/api/gstin`, now with `/api/gstin/paste` and `/api/open_url`) and client erasure (`/api/client/erase`).

**How it works, part by part:**
1. `std::thread::spawn(|| { sleep(300ms); std::process::exit(0); });` — start a second thread so the reply can be sent before the program ends. `|| { … }` is a closure with no parameters.
2. `_ if path.starts_with("/api/route") || … => portal::route(app, method, path, body),` — a match arm with `_` and a condition: any pair, if the condition holds.
3. The final `_ => v3::route(…)` is the default; because it is last, the compiler needs no other arm.
4. `("POST", "/api/gstin/paste")` — passes the GSTIN, the pasted text and the source name to `gstin::paste`.
5. `("POST", "/api/open_url")` — opens a web page in the PC's browser. `allowed` holds only the two addresses from `gstin::cfg` that start with `https://`. Any other address is refused.
6. `#[cfg(windows)]` — this line is compiled only on Windows. `rundll32` opens the default browser. On other systems (`#[cfg(not(windows))]`) the route returns a message with the address.

**To change it safely:**
- Order matters: a new path added in `v5.rs` must be recognised by `v5::handles`, or it ends in `v3::route`.


### prototype/src/main.rs: demo (lines 2018–2057)

**Purpose:** `// build a demo client with sample registers, a 2B file and a bank statement, so a new user can try every screen`

**Flow:**
```
 free file name demo_mannar_and_company_202627[_k].vfw ──► create workspace, set name/GSTIN/company, audit
 two sample rules ──► open it ──► import 4 embedded sample files through import()
 three earlier corrections ──► learn() ──► recon_run()
```

**Code (verbatim, lines 2081–2120 of prototype/src/main.rs):**

```rust
// ------------------------------------------------------------------ demo workspace

const S_SALES: &[u8] = include_bytes!("../samples/sales_register_apr26.csv");
const S_PURCH: &[u8] = include_bytes!("../samples/purchase_register_apr26.csv");
const S_2B: &[u8] = include_bytes!("../samples/gstr2b_042026.json");
const S_BANK: &[u8] = include_bytes!("../samples/bank_hdfc_apr26.csv");

fn demo(app: &mut App) -> Result<Value, String> {
    std::fs::create_dir_all(app.clients_dir()).map_err(es)?;
    let mut file = "demo_mannar_and_company_202627.vfw".to_string();
    let mut k = 2;
    while app.clients_dir().join(&file).exists() {
        file = format!("demo_mannar_and_company_202627_{k}.vfw");
        k += 1;
    }
    let c = db::open(&app.clients_dir().join(&file)).map_err(es)?;
    db::ensure_meta(&c).map_err(es)?;
    db::meta_set(&c, "client_name", "Mannar and Company (demo)").map_err(es)?;
    db::meta_set(&c, "client_gstin", "33AAMFM4821R1ZR").map_err(es)?;
    db::meta_set(&c, "tally_company", "Mannar and Company").map_err(es)?;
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
```

**How it works, part by part:**
1. `include_bytes!("../samples/…csv")` — like `include_str!`, but gives raw bytes (`&[u8]`) baked into the program, so the demo works with no files on disk.
2. `for (name, kind, bytes, acct) in [(…), (…), …] { … import(app, &q, bytes)?; }` — a loop over an array of four-field tuples. The demo uses the same `import` as a real upload, so it exercises the real code.
3. `let mut q = HashMap::new();` — the type is worked out from the later `insert` calls of `String` to `String`.
4. The three `correction` rows have actor `earlier session` and bank id 0; they give `learn` the three corrections it needs for one proposal.
5. The demo name, "Mannar and Company (demo)", is one of the comedy-film demo names the project chose.

**To change it safely:**
- If you change the sample files, the demo's figures change; tests that count demo rows will need the new numbers.


### prototype/src/main.rs: pct_decode, split_url and ct_eq (lines 2059–2096)

**Purpose:** `// decode a URL query string, and compare two texts in constant time`

**Flow:**
```
 "/api/bank?account=HDFC%20CA&x=1" ──► split at ? ──► path "/api/bank" ──► pairs, each side percent-decoded
 pct_decode: '+' ──► space ; %HH ──► the byte ; others unchanged ; bytes ──► text
 ct_eq: equal length, and OR together the XOR of every byte pair ──► 0 means equal
```

**Code (verbatim, lines 2122–2159 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `let b = s.as_bytes();` — work on raw bytes, because `%E2%82%B9` is three bytes of one character.
2. `while i < b.len() { … }` — a manual loop with index `i`; `continue` skips the `i += 1` at the bottom after a decoded `%HH`.
3. `u8::from_str_radix(h, 16)` — parse two hex digits to a byte. `std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(…)` — take the next two bytes as text first.
4. `String::from_utf8_lossy(&out).to_string()` — build text; invalid bytes become a replacement mark rather than a crash.
5. `u.split_once('?').unwrap_or((u, ""))` — split at the first `?`, or treat the whole URL as the path.
6. `.filter(|x| !x.is_empty()).map(|kv| { … (pct_decode(k), pct_decode(v)) })` then `q.collect()` — build a `HashMap` straight from pairs; `collect` knows the target type from the return type.
7. `ct_eq` — `fold(0u8, |acc, (x, y)| acc | (x ^ y))` combines all bytes without stopping at the first difference. Comparing the session token this way does not leak how many characters were right through timing.

**To change it safely:**
- Used only in `main` for each request: path and query, and the token check.


### prototype/src/main.rs: data_cfg_path, writable and data_dir (lines 2098–2130)

**Purpose:** `// decide where the data folder is`

**Flow:**
```
 data_dir():
   VF_DATA environment variable set? ──► use it (tests)
   VoucherFlow.json next to the program has data_dir? ──► use it
   else candidates: <program folder>\data  or  %LOCALAPPDATA%\VoucherFlow (the 0.4 folder)
        data folder beside the program already holds clients ──► use it
        or: old folder has no clients and beside is writable ──► use beside
        else ──► old folder
```

**Code (verbatim, lines 2161–2193 of prototype/src/main.rs):**

```rust
/// `VoucherFlow.json` next to the program: {"data_dir": "<any folder the user pasted>"}.
fn data_cfg_path() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("VoucherFlow.json"))).unwrap_or_else(|| PathBuf::from("VoucherFlow.json"))
}

fn writable(d: &Path) -> bool {
    std::fs::create_dir_all(d).is_ok() && {
        let t = d.join(".vf_write_test");
        let ok = std::fs::write(&t, b"x").is_ok();
        std::fs::remove_file(&t).ok();
        ok
    }
}

/// Data folder, in this order: VF_DATA (tests); the folder set in C1 (VoucherFlow.json next to the program);
/// the 0.4 folder in %LOCALAPPDATA% when it already holds clients; `data` inside the program folder;
/// %LOCALAPPDATA%\VoucherFlow when the program folder is read-only.
fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("VF_DATA") {
        return PathBuf::from(d);
    }
    if let Some(d) = std::fs::read_to_string(data_cfg_path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| s(&v, "data_dir")).filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::var("HOME").map(|h| Path::new(&h).join(".local/share")).unwrap_or_else(|_| PathBuf::from(".")));
    let old = base.join("VoucherFlow");
    let has_clients = |d: &Path| std::fs::read_dir(d.join("clients")).map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".vfw"))).unwrap_or(false);
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("data")));
    match beside {
        Some(b) if has_clients(&b) || (!has_clients(&old) && writable(&b)) => b,
        _ => old,
    }
}
```

**How it works, part by part:**
1. `std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("VoucherFlow.json")))` — the folder of the running program, plus a file name. `unwrap_or_else(|| PathBuf::from("VoucherFlow.json"))` is the fallback.
2. `writable` — `create_dir_all(d).is_ok() && { … }` — a block used as the second operand of `&&`. It writes a one-byte test file, then deletes it, and returns whether the write worked.
3. `std::env::var("VF_DATA")` returns `Result<String, _>`; `if let Ok(d) = …` runs only when it is set.
4. The long `if let Some(d) = … .filter(|d| !d.is_empty()) { return … }` — read the setting file, parse JSON, take `data_dir`, ignore it if empty.
5. `let has_clients = |d: &Path| …any(|e| e.file_name().to_string_lossy().ends_with(".vfw"))` — "does this folder's `clients` sub-folder hold any workspace file?"
6. `match beside { Some(b) if has_clients(&b) || (!has_clients(&old) && writable(&b)) => b, _ => old }` — a guard with `||` and `&&`: choose the folder beside the program if it already has clients, or if the old folder has none and the beside folder can be written to.
7. On a non-Windows machine `LOCALAPPDATA` is missing, so `HOME/.local/share` is used.

**To change it safely:**
- The default under the program folder (not on drive C) keeps data with the portable program; the saved setting overrides it for users who keep data on a synced drive.


### prototype/src/main.rs: open_window (lines 2132–2157)

**Purpose:** `// open the app in an Edge app window, or the default browser`

**Flow:**
```
 VF_NO_BROWSER set ──► do nothing
 Windows: find msedge.exe in Program Files (x86), Program Files, LocalAppData ──► start with --app=<url>
          none ──► cmd /C start <url> (no console window)
 other systems ──► xdg-open <url>
```

**Code (verbatim, lines 2195–2220 of prototype/src/main.rs):**

```rust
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
```

**How it works, part by part:**
1. `#[cfg(windows)] { … }` and `#[cfg(not(windows))] { … }` — blocks compiled for one system only. The program has one source for both.
2. `use std::os::windows::process::CommandExt;` inside the block — inside it, `creation_flags(NO_WINDOW)` is available; `0x0800_0000` is the Windows flag for "no console window"; underscores in numbers are only for reading.
3. `for v in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]` — a loop over a small array of environment variable names.
4. `Command::new(&p).arg(format!("--app={url}")).arg("--window-size=1440,900").spawn().is_ok()` — start the process; `spawn` returns a `Result`, and `.is_ok()` turns it into a boolean for the `&&` test.
5. `.stdout(Stdio::null())` — discard the program's output.

**To change it safely:**
- This is a fallback. On Windows the Tauri window in `mod shell` is used first, if WebView2 is present.


### prototype/src/main.rs: machine_key (lines 2159–2180)

**Purpose:** `// get the 256-bit workspace key, creating and storing it the first time`

**Flow:**
```
 Credential Manager has a valid "db_key"? ──yes──► use it
 not Windows: .dbkey file in the data folder valid? ──yes──► use it
 else make 32 random bytes ──► 64 hex characters ──► store (Credential Manager / .dbkey file) ──► return
```

**Code (verbatim, lines 2222–2243 of prototype/src/main.rs):**

```rust
/// The workspace key for this Windows user: read from Credential Manager, or made once and stored there.
/// On other systems (tests, development) it is kept in a file in the data folder.
fn machine_key(dir: &Path) -> String {
    if let Some(k) = cred::get("db_key").filter(|k| db::valid_key(k)) {
        return k;
    }
    #[cfg(not(windows))]
    if let Ok(k) = std::fs::read_to_string(dir.join(".dbkey")) {
        if db::valid_key(k.trim()) {
            return k.trim().to_string();
        }
    }
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("no system randomness");
    let k: String = b.iter().map(|x| format!("{x:02x}")).collect();
    #[cfg(windows)]
    cred::put("db_key", &k).expect("cannot store the workspace key in Windows Credential Manager");
    #[cfg(not(windows))]
    std::fs::write(dir.join(".dbkey"), &k).expect("cannot write the development key file");
    let _ = dir;
    k
}
```

**How it works, part by part:**
1. `cred::get("db_key").filter(|k| db::valid_key(k))` — `cred.rs` talks to Windows Credential Manager; `filter` on an `Option` keeps the value only if the closure says true.
2. `#[cfg(not(windows))] if let Ok(k) = … { … }` — an attribute may sit on a statement; this statement exists only off Windows.
3. `let mut b = [0u8; 32]; getrandom::getrandom(&mut b).expect("no system randomness");` — fill 32 bytes from the operating system's random source. `expect("…")` stops the program with that message if it fails; there is no safe fallback for a key.
4. `b.iter().map(|x| format!("{x:02x}")).collect()` — bytes to hex text.
5. `let _ = dir;` — marks the parameter as used on Windows, where it is not needed otherwise, so the compiler does not warn.

**To change it safely:**
- Losing this key makes every workspace unreadable. The app shows it as a recovery key in the settings screen; export it for safe keeping.


### prototype/src/main.rs: main (1 of 3): start-up (lines 2182–2216)

**Purpose:** `// decide the data folder, load the key, avoid a second copy, open a local port and an optional last client`

**Flow:**
```
 data_dir ──► create clients/ ──► key ──► firm dir ──► user name
 instance.json present and the old copy answers /api/ping with its token? ──► show its window, return
 bind 127.0.0.1:port (0 = any free) ──► 24 random bytes = session token (VF_TOKEN overrides)
 write instance.json {port, token, pid} ──► App ──► reopen last client ──► print the address
```

**Code (verbatim, lines 2245–2279 of prototype/src/main.rs):**

```rust
fn main() {
    let dir = data_dir();
    std::fs::create_dir_all(dir.join("clients")).expect("cannot create the data folder");
    db::set_key(&machine_key(&dir));
    firm::set_dir(dir.clone());
    let actor = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into());

    // one instance per user: if one is running, bring its window up and leave
    if let Ok(t) = std::fs::read_to_string(dir.join("instance.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&t) {
            let url = format!("http://127.0.0.1:{}/api/ping", i(&v, "port"));
            if ureq::get(&url).set("X-VF-Token", &s(&v, "token")).timeout(std::time::Duration::from_secs(2)).call().is_ok() {
                println!("VoucherFlow is already running; opening its window.");
                show(&format!("http://127.0.0.1:{}/#t={}", i(&v, "port"), s(&v, "token")));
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
```

**How it works, part by part:**
1. `fn main()` — the entry point; it returns nothing. `.expect("…")` on an `Option` or `Result` stops with a message; it is used where there is no way to continue (no data folder).
2. `db::set_key(&machine_key(&dir));` — nested calls: the inner returns a `String`, `&` lends it to the outer.
3. `std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".into())` — try Windows, then Unix, then a default.
4. `if let Ok(t) = … { if let Ok(v) = serde_json::from_str::<Value>(&t) { … } }` — nested checks; each level only runs if the one above succeeded.
5. `ureq::get(&url).set("X-VF-Token", …).timeout(Duration::from_secs(2)).call().is_ok()` — an HTTP request to the earlier copy. If it answers, this copy just shows its window and exits (`return` from `main`).
6. `tiny_http::Server::http(("127.0.0.1", fixed_port))` — listen on this PC only. Port 0 lets the system choose a free port, which `server.server_addr().to_ip().map(|a| a.port())` reads back.
7. `let token: String = std::env::var("VF_TOKEN").unwrap_or_else(|_| tb.iter().map(|b| format!("{b:02x}")).collect());` — a random token, unless one is forced for tests.
8. `App { dir: dir.clone(), conn: None, file: String::new(), actor }` — `actor` uses a shorthand: the field and variable have the same name. `app.open(last.trim()).ok();` — try the last client; a failure is ignored.
9. `println!` lines tell the person to keep the window open.

**To change it safely:**
- Environment variables `VF_DATA`, `VF_PORT`, `VF_TOKEN` and `VF_NO_BROWSER` exist for tests; the integration tests rely on them.


### prototype/src/main.rs: main (2 of 3): the request loop, checks (lines 2217–2262)

**Purpose:** `// for each request: check host, send the page, check token and origin, read the body`

**Flow:**
```
 request ──► Host header is 127.0.0.1:port or localhost:port? ──no──► 421
   GET /  ──► the HTML page
   path not /api/…  ──► 404
   token (header X-VF-Token or ?t=) equals the session token (constant time)? ──no──► 401
   POST with an Origin header that is not this server? ──► 403
   read body (at most 41 MB)
```

**Code (verbatim, lines 2280–2325 of prototype/src/main.rs):**

```rust
    println!("Keep this window open while you work. Close it (or use Quit in the app) to stop.");
    let mut serve = move || {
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
```

**How it works, part by part:**
1. `let mut serve = move || { … };` — the whole server loop is stored as a closure. `move` gives it ownership of `server`, `app`, `port` and `token`, so it can run on another thread.
2. `for mut req in server.incoming_requests() { … }` — waits for each request; it runs one at a time.
3. `let hdr = |name: &str| req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string());` — a helper to read a header by name, ignoring case.
4. `let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];` — the only allowed Host values. Rejecting others (error 421) defends against DNS rebinding, where a web page tries to reach this local server under another name.
5. `let sec = |r| { … add_header(Cache-Control, X-Content-Type-Options, Referrer-Policy, X-Frame-Options, Content-Security-Policy) … };` — adds security headers to every response. The policy `default-src 'none'; … connect-src 'self'` stops the page from loading anything from other sites.
6. `json_resp(code, v)` — builds a JSON response through `sec`.
7. `if !ct_eq(&tok, &token) { … 401 … continue; }` — `continue` goes to the next request.
8. `hdr("Origin").map(|o| !hosts.iter().any(|h| o == format!("http://{h}"))).unwrap_or(false)` — a POST from a page on another origin is refused (error 403). A request with no Origin header passes.
9. `req.as_reader().take(41 * 1024 * 1024).read_to_end(&mut body).ok();` — read at most 41 MB. `take` limits an input stream.

**To change it safely:**
- This is the security perimeter of the program. Every check is fail-closed: anything unexpected gets an error status before `route` runs.


### prototype/src/main.rs: main (3 of 3): dispatch and window (lines 2263–2283)

**Purpose:** `// run the router, turn its answer into an HTTP response, and show the window`

**Flow:**
```
 route(...) inside catch_unwind
    Ok(Out::J) ──► 200 JSON      Ok(Out::File) ──► download with name      Err(text) ──► 400 {"error": text}
    panic ──► 500 "Nothing was posted by this request; see R9"
 Windows with WebView2: serve on a thread, Tauri window on this thread, exit when it closes
 else: open Edge/browser, serve on this thread
```

**Code (verbatim, lines 2326–2346 of prototype/src/main.rs):**

```rust
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| route(&mut app, &method, &path, &q, &body)));
        let resp = match res {
            Ok(Ok(Out::J(v))) => json_resp(200, v),
            Ok(Ok(Out::File(ct, name, bytes))) => sec(tiny_http::Response::from_data(bytes).with_header(tiny_http::Header::from_bytes("Content-Type", ct).unwrap()).with_header(tiny_http::Header::from_bytes("Content-Disposition", format!("attachment; filename=\"{name}\"")).unwrap())),
            Ok(Err(e)) => json_resp(400, json!({"error": e})),
            Err(_) => json_resp(500, json!({"error": "Internal error. Nothing was posted by this request; see R9 for the last recorded step."})),
        };
        req.respond(resp).ok();
    }
    };
    #[cfg(windows)]
    if std::env::var("VF_NO_BROWSER").is_err() && shell::available() {
        // the server runs beside the window; closing the window ends VoucherFlow
        std::thread::spawn(serve);
        shell::run(&url);
        std::fs::remove_file(dir.join("instance.json")).ok();
        std::process::exit(0);
    }
    open_window(&url);
    serve();
}
```

**How it works, part by part:**
1. `std::panic::catch_unwind(AssertUnwindSafe(|| route(&mut app, &method, &path, &q, &body)))` — a panic is Rust's crash. `catch_unwind` turns a crash inside one request into a value, so one bad request does not stop the program. `AssertUnwindSafe` is the programmer promising that continuing after a crash is acceptable.
2. `match res { Ok(Ok(Out::J(v))) => …, Ok(Ok(Out::File(ct, name, bytes))) => …, Ok(Err(e)) => …, Err(_) => … }` — the outer `Result` is "did it crash?", the inner is the route's own result. The patterns nest.
3. `req.respond(resp).ok();` — send; a failure (the browser closed) is ignored.
4. `#[cfg(windows)] if … && shell::available() { std::thread::spawn(serve); shell::run(&url); … std::process::exit(0); }` — `thread::spawn(serve)` runs the closure on a new thread; the main thread must run the window.
5. `open_window(&url); serve();` — on other systems, open the browser and then serve on this thread (never returns).

**To change it safely:**
- Because a panic is caught, state may be half-changed after one: posting writes each record in its own steps for this reason, and audit entries show the last step.


### prototype/src/main.rs: show and mod shell (lines 2285–2318)

**Purpose:** `// show the app window: Tauri on Windows, else Edge or the browser`

**Flow:**
```
 show(url): Windows and WebView2 present ──► shell::run(url)      else ──► open_window(url)
 shell::run: Tauri builder ──► window "VoucherFlow" 1440×900 (min 1024×640), centred, drag-and-drop kept ──► run
```

**Code (verbatim, lines 2348–2381 of prototype/src/main.rs):**

```rust
/// Show the app: the Tauri window on Windows (WebView2), else an Edge app window or the browser.
fn show(url: &str) {
    #[cfg(windows)]
    if std::env::var("VF_NO_BROWSER").is_err() && shell::available() {
        shell::run(url);
        return;
    }
    open_window(url);
}

#[cfg(windows)]
mod shell {
    /// WebView2 is part of Windows 10 and 11; when it is missing, VoucherFlow falls back to Edge or the browser.
    pub fn available() -> bool {
        tauri::webview_version().is_ok()
    }
    pub fn run(url: &str) {
        let u: tauri::Url = url.parse().expect("local address");
        tauri::Builder::default()
            .setup(move |app| {
                tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::External(u.clone()))
                    .title("VoucherFlow")
                    .inner_size(1440.0, 900.0)
                    .min_inner_size(1024.0, 640.0)
                    .center()
                    // keep HTML drag and drop, so files can be dropped on C2
                    .disable_drag_drop_handler()
                    .build()?;
                Ok(())
            })
            .run(tauri::generate_context!())
            .expect("the VoucherFlow window could not start");
    }
}
```

**How it works, part by part:**
1. `#[cfg(windows)] mod shell { … }` — an inline module (its code is between braces, not in another file), compiled only on Windows. `pub fn` makes `available` and `run` reachable as `shell::available()`.
2. `tauri::webview_version().is_ok()` — asks whether Microsoft's WebView2 component is installed.
3. `let u: tauri::Url = url.parse().expect("local address");` — text to a URL.
4. `tauri::Builder::default().setup(move |app| { … Ok(()) }).run(tauri::generate_context!())` — builds the window system; `setup` runs once at start and creates the window. `generate_context!()` reads `tauri.conf.json` at build time.
5. `.disable_drag_drop_handler()` — turns off Tauri's own drag handler so the page's HTML drag-and-drop works; the comment says it is for dropping files on C2.
6. `.expect("the VoucherFlow window could not start")` — the final failure message.

**To change it safely:**
- Window size and title are here, not in the HTML. The server runs on another thread (see `main`), so the window only loads a web address.

