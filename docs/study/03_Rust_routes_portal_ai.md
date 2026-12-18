# Study 3 · Rust: 0.3–0.5 routes, GST portal session, AI and secrets

This part covers five Rust files in `prototype/src/`: `v3.rs` and `v5.rs` (the HTTP routes added in versions 0.3 and 0.5), `portal.rs` (the optional automated GST portal session), `ai.rs` (the optional AI model worker and the Zoho Books client) and `cred.rs` (secrets in Windows Credential Manager). All code is at commit `ffae14e`. In `main.rs` the router sends `/api/route` and `/api/portal/` paths to `portal::route`, then paths that `v5::handles` accepts to `v5::route`, and everything else to `v3::route` (main.rs lines 2012–2014). A route is one arm of a `match` on `(method, path)`; each arm reads the request, does the work and returns JSON or a file.

## Rust you will meet in this part

| Syntax | Meaning | Example from this codebase |
|---|---|---|
| `Result<T, String>` and `?` | A function either returns a value or an error text. `?` returns the error to the caller at once. | `let c = app.c()?;` (v3.rs:36) |
| `match (a, b) { ... }` | Choose a branch by comparing a pair of values. Used as the router. | `match (method, path) {` (v3.rs:418) |
| `|r| ...` closure | A small unnamed function, passed to another function. | `let ok = \|v: Value\| Ok(Out::J(v));` (v3.rs:417) |
| `#[cfg(windows)]` | Compile this block only when building for Windows. The other build gets a different block. | `#[cfg(windows)]` then `mod imp {` (cred.rs:5) |
| `unsafe { ... }` | The compiler cannot check this code. Needed to call raw Windows functions. The programmer promises it is safe. | `let ok = unsafe {` (cred.rs:17) |
| `static X: Mutex<...>` | One shared value for the whole program. `Mutex` lets only one thread use it at a time. | `static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);` (portal.rs:194) |
| `OnceLock` | A global value set once, on first use, then read-only. Not used in these five files; the workspace key in `db.rs` line 108 uses it. | `static KEY: std::sync::OnceLock<String>` (db.rs:108) |
| `ureq` | A small library that makes HTTP calls, blocking (the thread waits for the answer). | `ureq::get(&format!("http://127.0.0.1:{port}/json/list"))` (portal.rs:717) |
| `Option<T>` / `Some` / `None` | A value that may be absent. `if let Some(x) = ...` runs only when present. | `if let Some(why) = refusal(app, "browser")` (portal.rs:359) |
| `Arc<T>` and `std::thread::spawn` | `Arc` is a shared pointer that several threads can hold. `spawn` starts a background thread. | `std::thread::spawn(move \|\| {` (portal.rs:393) |

Two more habits to know. `.map_err(es)` turns any library error into a `String` (`es` is a tiny helper in `main.rs`). `json!({...})` builds a JSON value from a literal, and `s(&v, "key")` / `i(&v, "key")` read a text or integer field from a JSON value (empty or 0 when absent). Money is stored as `i64` paise, so Rs 1 is 100.

Helpers used everywhere: `es(e)` turns an error into text (main.rs:54), `qj(c, sql, params)` runs a SELECT and returns rows as JSON objects (main.rs:58), `s(v,k)` and `i(v,k)` read a text or integer field (main.rs:80, 87), `ids(v)` reads a list of row ids (main.rs:90), and `Out` is either `Out::J(json)` or `Out::File(mime, name, bytes)` (main.rs:49).

---

## prototype/src/v3.rs

**What it does:** Holds the services added in version 0.3 and their routes: SQLite snapshot backups, the inbox folder, the custom file formats (`.vfrules`, `.vfq`, `.vfwp`), sign-off with period lock, Tally read-back and the bank book for the bank reconciliation (R15), bank depth, AI and Zoho settings. `v3::route` is the fallback router: any path no other module claims lands here.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `stem`, `stamp` | 13–18 | Workspace name without `.vfw`; timestamp for file names |
| `locked` | 22–26 | Returns the lock date when a document date is inside a locked period |
| `backup_dir`, `backup` | 30–52 | Make a consistent copy of the workspace, keep the latest 30 |
| `backups` | 54–60 | List backup files, newest first |
| `inbox_dir`, `scan_inbox` | 64–116 | Import every file dropped in the client's inbox folder |
| `export_rules`, `import_rules` | 121–151 | `.vfrules` file with a checksum; refuse an edited file |
| `export_vfq`, `suggest_from_reply`, `import_vfq` | 155–222 | `.vfq` query workbook out, client replies back in |
| `ALL_REPORTS`, `vfwp` | 224–256 | `.vfwp` working-paper bundle (zip of reports plus checksums) |
| `tally_conn`, `readback` | 260–303 | Read posted vouchers back from Tally and confirm them |
| `pull_bankbook`, `gst_shift` | 305–340 | Pull a bank ledger's entries from Tally |
| `r15` | 343–392 | Bank reconciliation statement against that bank book |
| `presets_path`, `presets`, `preset`, `save_presets` | 399–413 | Bank statement column formats, kept per PC |
| `route` | 415–680 | The 0.3 router (table below) |

### Route table for v3.rs

| Method | Path | Purpose | Line |
|---|---|---|---|
| GET | /api/gst/periods | Months that have sales documents | 420 |
| GET | /api/gst/gstr1_json | Download the GSTR-1 JSON for a period | 421 |
| POST | /api/gst/3b_filed | Record the figures actually filed in GSTR-3B | 429 |
| POST | /api/gst/letters | Write vendor letters to the outbox | 440 |
| POST | /api/bank/flags | Refresh bank row flags | 447 |
| POST | /api/bank/pair | Pair contra (transfer) rows | 452 |
| POST | /api/bank/similar | Suggest ledgers from similar past rows | 456 |
| POST | /api/bank/confirm | A person confirms AI or similar-row suggestions | 461 |
| POST | /api/learner/age | Suspend old, unused rules | 476 |
| GET | /api/secrets | Which secrets exist (never their values) | 478 |
| POST | /api/ai/key | Store or remove the AI key | 479 |
| POST | /api/ai/suggest | Ask the AI for ledgers for Suspense rows | 485 |
| GET | /api/ai/log | Last 200 AI calls | 493 |
| POST | /api/zoho/secrets | Store Zoho client secret and refresh token | 494 |
| POST | /api/zoho/test | Sign in to Zoho and read the chart of accounts | 504 |
| POST | /api/tally/party_masters | Create party ledgers in Tally | 513 |
| POST | /api/tally/readback | Verify posted vouchers in Tally | 518 |
| POST | /api/tally/bankbook | Pull a bank book from Tally | 519 |
| GET | /api/backups | List backups | 521 |
| POST | /api/backup/now | Take a backup now | 522 |
| POST | /api/backup/restore | Copy a backup back as a new workspace | 523 |
| GET | /api/inbox | Show (and create) the inbox folder | 540 |
| POST | /api/inbox/scan | Import the inbox files | 545 |
| GET | /api/rules/export | Download `.vfrules` | 546 |
| GET | /api/queries/vfq | Download `.vfq.xlsx` | 551 |
| GET | /api/vfwp | Download the working-paper bundle | 556 |
| GET | /api/signoffs | List sign-offs and the lock date | 560 |
| POST | /api/signoff | Record maker-checker sign-off, optional lock | 561 |
| GET | /api/bank/split | One bank row with its split lines | 588 |
| POST | /api/bank/split | Save split lines | 595 |
| POST | /api/bank/split/clear | Remove split lines | 596 |
| GET | /api/split_rules | List split rule proposals | 597 |
| POST | /api/split_rules/decide | Approve or reject a split rule | 598 |
| GET | /api/presets | List bank formats | 602 |
| POST | /api/presets | Save a bank format | 603 |
| POST | /api/presets/delete | Delete a bank format | 614 |
| POST | /api/presets/sample | Read a sample file and guess its columns | 623 |
| POST | /api/key/recovery | Show the workspace recovery key | 629 |
| POST | /api/workspace/bring | Open a `.vfw` from another PC | 639 |
| POST | /api/lock | Set or lift the period lock | 660 |

### v3.rs: stem, stamp and locked (lines 13–26)

**Purpose:** `// name helpers, and a check whether a date is inside a locked period`

**Flow:**
```text
app.file ──► drop ".vfw" ──► stem
now ──► format YYYYMMDD_HHMMSS ──► stamp
date ──► lock_date set? ──no──► None
              │yes
              ▼
        date <= lock_date? ──yes──► Some(lock_date)
```

**Code (verbatim, lines 13–26 of v3.rs):**
```rust
fn stem(app: &App) -> String {
    app.file.trim_end_matches(".vfw").to_string()
}
fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d_%H%M%S").to_string()
}

// ------------------------------------------------------------------ period lock

/// Some(lock date) when `date` falls on or before the locked date.
pub fn locked(c: &Connection, date: &str) -> Option<String> {
    let l = db::meta_get(c, "lock_date");
    (!l.is_empty() && !date.is_empty() && date <= l.as_str()).then_some(l)
}
```

**How it works, part by part:**
1. `app.file.trim_end_matches(".vfw").to_string()` — `trim_end_matches` removes the ending text; `.to_string()` makes an owned `String` from the borrowed piece.
2. `chrono::Local::now().format(...)` — `chrono` is the date library. `format` writes the time with a pattern (`%Y%m%d_%H%M%S` = year, month, day, hour, minute, second).
3. `pub fn locked(c: &Connection, date: &str) -> Option<String>` — `pub` makes it callable from other files. `&Connection` borrows the database handle. The result is `Option<String>`: the lock date, or nothing.
4. `(!l.is_empty() && ... && date <= l.as_str()).then_some(l)` — ISO dates (`2026-03-31`) compare correctly as text. `bool.then_some(x)` gives `Some(x)` when the condition is true, otherwise `None`.

**To change it safely:**
- `main.rs` calls `v3::locked` at lines 775 and 790 before it saves a document or bank row; keep the signature.
- Dates must stay in ISO form, or the text comparison breaks.

### v3.rs: backup_dir and backup (lines 30–52)

**Purpose:** `// copy the open workspace to a timestamped file and keep only the latest 30`

**Flow:**
```text
app ──► backups\<stem> folder ──► make folder
   │
   ▼
name = stem_stamp_why.vfw ──► exists? ──yes──► return name
   │no
   ▼
VACUUM INTO copy (encrypted with key) ──► list *.vfw ──► sort
   │
   ▼
more than 30? ──yes──► delete oldest ──► audit entry with SHA-256 ──► name
```

**Code (verbatim, lines 30–52 of v3.rs):**
```rust
fn backup_dir(app: &App) -> PathBuf {
    app.client_root().join("backups").join(stem(app))
}

/// Copy of the workspace taken with SQLite's VACUUM INTO (consistent even while open). Keeps the latest 30.
pub fn backup(app: &App, why: &str) -> Result<String, String> {
    let c = app.c()?;
    let d = backup_dir(app);
    std::fs::create_dir_all(&d).map_err(es)?;
    let name = format!("{}_{}_{}.vfw", stem(app), stamp(), why);
    let p = d.join(&name);
    if p.exists() {
        return Ok(name);
    }
    db::export_to(c, &p, &db::key()).map_err(es)?;
    let mut all: Vec<_> = std::fs::read_dir(&d).map_err(es)?.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "vfw").unwrap_or(false)).collect();
    all.sort();
    while all.len() > 30 {
        std::fs::remove_file(all.remove(0)).ok();
    }
    app.audit("backup", &format!("{name} sha256 {}", db::sha256_hex(&std::fs::read(&p).map_err(es)?)))?;
    Ok(name)
}
```

**How it works, part by part:**
1. `pub fn backup(app: &App, why: &str) -> Result<String, String>` — `why` is a short tag such as `manual` or `signoff` that goes into the file name. The result is the file name or an error text.
2. `std::fs::create_dir_all(&d).map_err(es)?` — Creates the folder and any missing parents. `map_err(es)` converts the error to text; `?` returns it to the caller.
3. `format!("{}_{}_{}.vfw", stem(app), stamp(), why)` — `format!` builds text. Each `{}` takes the next argument.
4. `db::export_to(c, &p, &db::key())` — Writes the whole database to the new file using SQLite `VACUUM INTO`, which is consistent even while the workspace is open, and encrypts it with this PC's key.
5. `std::fs::read_dir(&d)...flatten().map(|e| e.path()).filter(...).collect()` — Reads the folder. `flatten()` skips entries that failed to read. `map` takes each path. `filter` keeps `.vfw` files. `collect()` gathers them into a `Vec` (a growable list).
6. `while all.len() > 30 { std::fs::remove_file(all.remove(0)).ok(); }` — `all.remove(0)` takes the first (oldest, because names start with the stem and a timestamp and the list is sorted) out of the list. `.ok()` ignores a delete failure.
7. `app.audit("backup", ...)` — Adds a line to the tamper-evident audit chain. The SHA-256 lets a reviewer prove the file did not change later.

**To change it safely:**
- Names embed the timestamp, so sorting by name is sorting by age. Changing the name pattern breaks the cleanup of old files.
- `/api/backup/restore` (line 523) checks a name against this folder; keep both in step.

### v3.rs: backups (lines 54–60)

**Purpose:** `// list the backup files for the screen, newest first`

**Flow:**
```text
read backups folder ──► keep names ending .vfw ──► {name, bytes}
   │ (folder missing → empty list)
   ▼
sort by name, reversed ──► list
```

**Code (verbatim, lines 54–60 of v3.rs):**
```rust
fn backups(app: &App) -> Vec<Value> {
    let mut v: Vec<Value> = std::fs::read_dir(backup_dir(app))
        .map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".vfw")).map(|e| json!({"name": e.file_name().to_string_lossy(), "bytes": e.metadata().map(|m| m.len()).unwrap_or(0)})).collect())
        .unwrap_or_default();
    v.sort_by_key(|x| std::cmp::Reverse(s(x, "name")));
    v
}
```

**How it works, part by part:**
1. `map(|rd| rd.flatten().filter(...).map(|e| json!({...})).collect())` — `map` on a `Result` runs only when the folder read worked. `json!` builds one JSON object per file.
2. `.unwrap_or_default()` — If reading failed, use the default value, an empty list.
3. `v.sort_by_key(|x| std::cmp::Reverse(s(x, "name")))` — Sort by file name, in reverse order, using `Reverse` as a flipper.

**To change it safely:**
- The backups screen reads `name` and `bytes`; keep both keys.

### v3.rs: inbox_dir and scan_inbox (choose the kind) (lines 64–93)

**Purpose:** `// list the inbox files and guess from each file name whether it is sales, purchase, bank or auto`

**Flow:**
```text
inbox\<client> folder ──► make done\ subfolder
   │
   ▼
known bank accounts ──► list files, sorted
   │
   ▼
for each file ──► skip hidden and ~$ temp files
   │
   ▼
name ends .json/.vfrules/.vfq? ──► auto
contains sale ──► sales   contains purch ──► purchase
contains bank/stmt/statement or .pdf ──► bank
otherwise ──► auto
```

**Code (verbatim, lines 64–93 of v3.rs):**
```rust
fn inbox_dir(app: &App) -> PathBuf {
    app.client_root().join("inbox").join(stem(app))
}

/// Imports every file dropped in the client's inbox folder; imported files move to inbox\done.
pub fn scan_inbox(app: &mut App) -> Result<Value, String> {
    app.c()?;
    let d = inbox_dir(app);
    std::fs::create_dir_all(d.join("done")).map_err(es)?;
    let accounts: Vec<String> = qj(app.c()?, "SELECT DISTINCT account FROM bank", &[])?.iter().map(|r| s(r, "account")).collect();
    let mut out = vec![];
    let mut files: Vec<PathBuf> = std::fs::read_dir(&d).map_err(es)?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    for p in files {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        if name.starts_with('.') || name.starts_with("~$") {
            continue;
        }
        let low = name.to_lowercase();
        let kind = if low.ends_with(".json") || low.ends_with(".vfrules") || low.contains(".vfq") {
            "auto"
        } else if low.contains("sale") {
            "sales"
        } else if low.contains("purch") {
            "purchase"
        } else if low.contains("bank") || low.contains("stmt") || low.contains("statement") || low.ends_with(".pdf") {
            "bank"
        } else {
            "auto"
        };
```

**How it works, part by part:**
1. `app.c()?;` — Opens the workspace or returns the error 'no client open'. The value is not needed here, only the check.
2. `let accounts: Vec<String> = qj(...).iter().map(|r| s(r, "account")).collect();` — Reads the distinct bank account names already known, as a list of text.
3. `let mut files: Vec<PathBuf> = ...; files.sort();` — `PathBuf` is an owned file path. Sorting gives a stable order.
4. `for p in files {` — Loop over each path. `continue` skips to the next one.
5. `name.starts_with('.') || name.starts_with("~$")` — Hidden files and Excel lock files (`~$name.xlsx`) are ignored.
6. `let kind = if ... { "auto" } else if ... { "sales" } ...` — `if` is an expression in Rust: it gives a value, here the kind text. `low` is the lower-case name so matching ignores case.

**To change it safely:**
- The words `sale`, `purch`, `bank`, `stmt`, `statement` are a contract with whoever names the files; list them in the user guide if you add one.
- `auto` lets the importer decide from the file content.

### v3.rs: scan_inbox (import and move) (lines 94–116)

**Purpose:** `// import each file through the normal import, and move only the imported ones to done`

**Flow:**
```text
q = {name, kind} ──► bank/auto? ──► pick account from name (or the only account)
   │
   ▼
read bytes ──► crate::import(app, q, bytes)
   │
   ▼
[duplicate or swapped?] ──yes──► status "left"
[Ok]  ──► status "imported" ──► rename into done\<stamp>_<name>
[Err] ──► status "left" + error text
   │
   ▼
list of {file, status, message}
```

**Code (verbatim, lines 94–116 of v3.rs):**
```rust
        let mut q: HashMap<String, String> = HashMap::new();
        q.insert("name".into(), name.clone());
        q.insert("kind".into(), kind.into());
        if kind == "bank" || kind == "auto" {
            let acc = accounts.iter().find(|a| low.contains(&crate::slug(a).replace('_', "")) || low.contains(&crate::slug(a))).cloned().or_else(|| (accounts.len() == 1).then(|| accounts[0].clone()));
            if let Some(a) = acc {
                q.insert("account".into(), a);
            }
        }
        let bytes = std::fs::read(&p).map_err(es)?;
        let res = crate::import(app, &q, &bytes);
        let (status, msg) = match &res {
            Ok(v) if v.get("duplicate").is_some() || v.get("swapped").is_some() => ("left", s(v, "message")),
            Ok(v) => ("imported", format!("{} rows as {}", i(v, "rows"), s(v, "kind"))),
            Err(e) => ("left", e.clone()),
        };
        if status == "imported" {
            std::fs::rename(&p, d.join("done").join(format!("{}_{name}", stamp()))).ok();
        }
        out.push(json!({"file": name, "status": status, "message": msg}));
    }
    Ok(json!({"folder": d.to_string_lossy(), "files": out}))
}
```

**How it works, part by part:**
1. `let mut q: HashMap<String, String> = HashMap::new();` — `HashMap` is a key-to-value table. `q` is the same request-parameter table the HTTP layer would pass, so the import code cannot tell this is not a web upload.
2. `accounts.iter().find(|a| low.contains(&crate::slug(a)...)).cloned().or_else(|| (accounts.len() == 1).then(|| accounts[0].clone()))` — Look for a known account name inside the file name. If none matches but only one account exists, use it. `.cloned()` copies the found `&String`; `or_else` supplies the fallback.
3. `let res = crate::import(app, &q, &bytes);` — The same function the upload screen uses. `res` is a `Result`.
4. `match &res { Ok(v) if v.get("duplicate").is_some() ... => ...` — `match` with a guard: `Ok(v) if condition`. A duplicate file or a swapped debit/credit statement is reported but left in the inbox.
5. `std::fs::rename(&p, ...).ok();` — Moves the file. `.ok()` ignores a failure so one bad move does not stop the scan.

**To change it safely:**
- The result keys `duplicate`, `swapped`, `rows`, `kind`, `message` come from `crate::import`; change them together.
- A file that errors stays in the inbox so the person can fix it and rescan.

### v3.rs: export_rules (lines 120–126)

**Purpose:** `// write the active rules as JSON with a SHA-256 so an edited file is refused later`

**Flow:**
```text
rules (active, by priority) ──► JSON text ──► SHA-256
   │
   ▼
{format, version, created, rules, sha256} ──► pretty JSON bytes
```

**Code (verbatim, lines 120–126 of v3.rs):**
```rust
/// .vfrules: the client's rules as JSON with a SHA-256 of the rule list, so an edited file is refused.
pub fn export_rules(c: &Connection) -> Result<Vec<u8>, String> {
    let rules = qj(c, "SELECT pattern, ledger, vtype, direction, priority FROM rule WHERE active=1 ORDER BY priority, id", &[])?;
    let body = serde_json::to_string(&rules).map_err(es)?;
    let v = json!({"format": "vfrules", "version": 1, "created": db::now(), "rules": rules, "sha256": db::sha256_hex(body.as_bytes())});
    serde_json::to_vec_pretty(&v).map_err(es)
}
```

**How it works, part by part:**
1. `pub fn export_rules(c: &Connection) -> Result<Vec<u8>, String>` — Returns the file as bytes (`Vec<u8>`).
2. `serde_json::to_string(&rules).map_err(es)?` — `serde_json` turns a value into JSON text.
3. `db::sha256_hex(body.as_bytes())` — Fingerprint of the compact rule list. The importer recomputes it to detect edits.
4. `serde_json::to_vec_pretty(&v)` — Readable, indented JSON as bytes.

**To change it safely:**
- The checksum covers the compact `rules` text; `import_rules` must serialise the same way.

### v3.rs: import_rules (lines 128–151)

**Purpose:** `// load a .vfrules file, add new rules, skip ones already present, then reclassify bank rows`

**Flow:**
```text
bytes ──► parse JSON ──► format == vfrules? ──no──► error
   │
   ▼
recompute SHA-256 of rules ──► same as file? ──no──► "changed after export"
   │yes
   ▼
for each rule: exists (pattern+ledger+direction)? ──yes──► same += 1
   │no
   ▼
INSERT (origin 'import') ──► added += 1
   │
   ▼
audit ──► reclassify bank rows ──► summary
```

**Code (verbatim, lines 128–151 of v3.rs):**
```rust
pub fn import_rules(app: &App, bytes: &[u8]) -> Result<Value, String> {
    let c = app.c()?;
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("Not a .vfrules file: {e}"))?;
    if s(&v, "format") != "vfrules" {
        return Err("Not a .vfrules file".into());
    }
    let rules = v.get("rules").cloned().unwrap_or(json!([]));
    if db::sha256_hex(serde_json::to_string(&rules).map_err(es)?.as_bytes()) != s(&v, "sha256") {
        return Err("The rule file was changed after export (checksum does not match). Export it again from the source workspace.".into());
    }
    let (mut added, mut same) = (0, 0);
    for r in rules.as_array().cloned().unwrap_or_default() {
        let exists: Option<i64> = c.query_row("SELECT id FROM rule WHERE pattern=?1 AND ledger=?2 AND direction=?3", params![s(&r, "pattern"), s(&r, "ledger"), s(&r, "direction")], |x| x.get(0)).optional().map_err(es)?;
        if exists.is_some() {
            same += 1;
            continue;
        }
        c.execute("INSERT INTO rule(pattern,ledger,vtype,direction,priority,origin,created) VALUES(?1,?2,?3,?4,?5,'import',?6)", params![s(&r, "pattern"), s(&r, "ledger"), s(&r, "vtype"), s(&r, "direction"), i(&r, "priority").max(1), db::now()]).map_err(es)?;
        added += 1;
    }
    app.audit("rules.import", &format!("{added} added, {same} already present, file sha256 {}", db::sha256_hex(bytes)))?;
    crate::reclassify(app)?;
    Ok(json!({"kind": "rules", "rows": added, "notes": [format!("{added} rule(s) added, {same} already present; bank rows re-classified")], "skipped": []}))
}
```

**How it works, part by part:**
1. `let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("Not a .vfrules file: {e}"))?;` — `Value` is any JSON. The closure `|e| format!(...)` builds a friendlier message from the parse error.
2. `if s(&v, "format") != "vfrules"` — Cheap check that the file is the right kind.
3. `let rules = v.get("rules").cloned().unwrap_or(json!([]));` — `get` may find nothing, so it returns an `Option`; `unwrap_or` gives an empty list then.
4. `let (mut added, mut same) = (0, 0);` — Two counters made at once; `mut` allows them to change.
5. `.query_row("SELECT id FROM rule WHERE ...", params![...], |x| x.get(0)).optional()` — Runs a query that should return one row. `params![...]` binds `?1 ?2 ?3` safely (no string pasting, so no SQL injection). `.optional()` turns 'no row' into `None` instead of an error.
6. `i(&r, "priority").max(1)` — Priority never goes below 1.
7. `crate::reclassify(app)?` — Re-applies all rules to the bank rows so the new rules take effect at once.

**To change it safely:**
- Rules are matched by pattern, ledger and direction; if you add a column to `rule`, decide whether it belongs in that match.
- Covered by `prototype/tests/api_test.py` (lines 232–235: export, and an edited file refused); run it after changes.

### v3.rs: export_vfq (lines 155–186)

**Purpose:** `// build the query workbook the client fills in, with a hidden marker sheet`

**Flow:**
```text
open queries ──► sheet "Queries": title, instruction, 5 headers
   │
   ▼
one row each: id, date, amount, text, empty reply cell
   │
   ▼
freeze header ──► hidden sheet "VFQ": vfq-1, file name, time ──► bytes
```

**Code (verbatim, lines 155–186 of v3.rs):**
```rust
pub fn export_vfq(c: &Connection, file: &str) -> Result<Vec<u8>, String> {
    use rust_xlsxwriter::{Format, FormatBorder, Workbook};
    let mut wb = Workbook::new();
    let h = Format::new().set_font_name("Arial").set_font_size(12).set_bold().set_border_bottom(FormatBorder::Medium).set_text_wrap();
    let b = Format::new().set_font_name("Arial").set_font_size(12).set_text_wrap();
    let title = Format::new().set_font_name("Arial").set_font_size(14).set_bold();
    let ws = wb.add_worksheet();
    ws.set_name("Queries").map_err(es)?;
    ws.write_with_format(0, 0, format!("Queries from your accountant: {}", db::meta_get(c, "client_name")), &title).map_err(es)?;
    ws.write_with_format(1, 0, "Write your reply in column E. Do not change columns A to D. Send the file back as it is.", &b).map_err(es)?;
    for (k, (name, w)) in [("Query no", 10.0), ("Date", 14.0), ("Amount (Rs.)", 16.0), ("Query", 70.0), ("Your reply", 60.0)].iter().enumerate() {
        ws.write_with_format(3, k as u16, *name, &h).map_err(es)?;
        ws.set_column_width(k as u16, *w).map_err(es)?;
    }
    let rows = qj(c, "SELECT id, txn_date, amount, text FROM query WHERE status='open' ORDER BY id", &[])?;
    for (k, r) in rows.iter().enumerate() {
        let row = 4 + k as u32;
        ws.write_with_format(row, 0, i(r, "id") as f64, &b).map_err(es)?;
        ws.write_with_format(row, 1, crate::dmy(&s(r, "txn_date")), &b).map_err(es)?;
        ws.write_with_format(row, 2, crate::money(i(r, "amount")), &b).map_err(es)?;
        ws.write_with_format(row, 3, s(r, "text"), &b).map_err(es)?;
        ws.write_with_format(row, 4, "", &b).map_err(es)?;
    }
    ws.set_freeze_panes(4, 0).map_err(es)?;
    let m = wb.add_worksheet();
    m.set_name("VFQ").map_err(es)?;
    m.write(0, 0, "vfq-1").map_err(es)?;
    m.write(1, 0, file).map_err(es)?;
    m.write(2, 0, db::now()).map_err(es)?;
    m.set_hidden(true);
    wb.save_to_buffer().map_err(es)
}
```

**How it works, part by part:**
1. `use rust_xlsxwriter::{Format, FormatBorder, Workbook};` — Imports names from the Excel-writing library for this function only.
2. `let h = Format::new().set_font_name("Arial")...set_border_bottom(FormatBorder::Medium)` — A builder: each `set_...` returns the changed format, so calls chain.
3. `for (k, (name, w)) in [("Query no", 10.0), ...].iter().enumerate()` — A list of (heading, width) pairs; `enumerate` adds the index `k`. The pattern `(k, (name, w))` unpacks both levels.
4. `ws.write_with_format(row, 0, i(r, "id") as f64, &b)` — `as f64` converts the integer to a decimal number for Excel.
5. `crate::money(i(r, "amount"))` — Paise to a rupee value for display.
6. `m.set_hidden(true);` — The marker sheet tells `import_vfq` the file is genuine; the client does not see it.
7. `wb.save_to_buffer()` — Gives the file as bytes in memory; no temporary file.

**To change it safely:**
- `import_vfq` reads column A as the query id and column E as the reply, from row 5 on. Keep layout and importer together.

### v3.rs: suggest_from_reply (lines 188–200)

**Purpose:** `// turn the client reply into ledger suggestions stored on the query`

**Flow:**
```text
query id ──► bank row for the query (source B1/B2)? ──no──► stop
   │yes
   ▼
debit? ──► context bank_dr, else bank_cr
   │
   ▼
suggest from reply alone ──► empty? ──► suggest from reply + narration
   │
   ▼
store JSON in query.suggest (person accepts or overrides in Q1)
```

**Code (verbatim, lines 188–200 of v3.rs):**
```rust
/// Suggests a ledger from the client's reply (then reply plus narration) for a query about a bank row.
/// Stored on the query; a person accepts or overrides it in Q1.
pub fn suggest_from_reply(c: &Connection, id: i64, reply: &str) {
    let Ok(Some((narr, debit))) = c.query_row("SELECT b.narr, b.debit FROM query q JOIN bank b ON b.id=q.ref_id WHERE q.id=?1 AND q.source IN ('B1','B2')", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).optional() else { return };
    let ctx = if debit > 0 { "bank_dr" } else { "bank_cr" };
    let mut sg = crate::coa::suggest(c, reply, ctx, 3, false);
    if sg.is_empty() {
        sg = crate::coa::suggest(c, &format!("{reply} {narr}"), ctx, 3, true);
    }
    if !sg.is_empty() {
        c.execute("UPDATE query SET suggest=?1 WHERE id=?2", params![Value::Array(sg).to_string(), id]).ok();
    }
}
```

**How it works, part by part:**
1. `let Ok(Some((narr, debit))) = ... else { return };` — `let ... else` unpacks a pattern or leaves the function. Here: both the query succeeded and a row was found.
2. `c.query_row(..., |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))` — The closure reads column 0 as text and column 1 as integer and returns them as a pair.
3. `crate::coa::suggest(c, reply, ctx, 3, false)` — Chart-of-accounts suggester: text, context, up to 3 results, last flag false = exact-ish search.
4. `Value::Array(sg).to_string()` — Wraps the list as JSON and writes it to text for the database.
5. `c.execute(...).ok();` — Failure to store a suggestion is ignored; it is a convenience, not a must.

**To change it safely:**
- The 'suggest' column is read by screen Q1; the person always has the final say.

### v3.rs: import_vfq (lines 202–222)

**Purpose:** `// read the client replies from the returned workbook and store them against the query ids`

**Flow:**
```text
bytes ──► open as Excel ──► sheet "VFQ" present, cell A1 = vfq-1? ──no──► error
   │yes
   ▼
sheet "Queries", rows from 5th
   │
   ▼
id > 0 and reply not blank? ──► UPDATE query reply, status answered (if open)
   │                               └──► suggest_from_reply
   ▼
audit with file SHA-256 ──► count
```

**Code (verbatim, lines 202–222 of v3.rs):**
```rust
pub fn import_vfq(app: &App, bytes: &[u8]) -> Result<Value, String> {
    use calamine::{open_workbook_auto_from_rs, Reader};
    let c = app.c()?;
    let mut wb = open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec())).map_err(|e| format!("Not an Excel file: {e}"))?;
    let mark = wb.worksheet_range("VFQ").map_err(|_| "This is not a VoucherFlow query file (.vfq): the marker sheet is missing".to_string())?;
    if mark.get((0, 0)).map(|x| x.to_string()) != Some("vfq-1".into()) {
        return Err("Unknown query file version".into());
    }
    let q = wb.worksheet_range("Queries").map_err(es)?;
    let mut n = 0;
    for r in q.rows().skip(4) {
        let id: i64 = r.first().map(|x| x.to_string()).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0) as i64;
        let reply = r.get(4).map(|x| x.to_string()).unwrap_or_default();
        if id > 0 && !reply.trim().is_empty() {
            n += c.execute("UPDATE query SET reply=?1, status='answered' WHERE id=?2 AND status='open'", params![reply.trim(), id]).map_err(es)?;
            suggest_from_reply(c, id, reply.trim());
        }
    }
    app.audit("queries.import", &format!("{n} replies from client file sha256 {}", db::sha256_hex(bytes)))?;
    Ok(json!({"kind": "queries", "rows": n, "notes": [format!("{n} client replies recorded in Q1")], "skipped": []}))
}
```

**How it works, part by part:**
1. `use calamine::{open_workbook_auto_from_rs, Reader};` — `calamine` reads Excel files. `Reader` must be in scope to use `worksheet_range`.
2. `std::io::Cursor::new(bytes.to_vec())` — Wraps bytes in memory so the reader treats them like a file.
3. `wb.worksheet_range("VFQ").map_err(|_| "...".to_string())?` — If the sheet is missing, return our own message. `|_|` ignores the original error.
4. `q.rows().skip(4)` — Skip the title and heading rows.
5. `r.first().map(|x| x.to_string()).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0) as i64` — Take cell A, make it text, try to parse as a number (Excel stores 12 as 12.0), fall back to 0, then cut to an integer. Each step handles one way it can fail.
6. `n += c.execute(...)` — `execute` returns the number of rows changed; only 'open' queries change, so a repeated import adds 0.

**To change it safely:**
- Only `status='open'` queries are updated, so importing the same file twice is harmless.

### v3.rs: ALL_REPORTS and vfwp (lines 224–256)

**Purpose:** `// zip every report as XLSX and PDF with a manifest of checksums and the sign-offs`

**Flow:**
```text
report list R1..R15 ──► for each: build sheets ──► XLSX + PDF ──► add to zip, note SHA-256
   │ (a report that errors is skipped)
   ▼
sign-offs ──► signoff.json
   │
   ▼
manifest.json {format, meta, files[]} ──► close zip ──► name.vfwp ──► audit
```

**Code (verbatim, lines 224–256 of v3.rs):**
```rust
pub const ALL_REPORTS: &[&str] = &["R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8", "R9", "R10", "R11", "R12", "R13", "R14", "R15"];

/// .vfwp: the working-paper bundle. A zip of every report in XLSX and PDF, a manifest with each file's
/// SHA-256, and the sign-offs, so a reviewer can prove later that nothing in the bundle changed.
pub fn vfwp(app: &App) -> Result<(String, Vec<u8>), String> {
    let c = app.c()?;
    let meta = crate::report_meta(app)?;
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut buf);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut files = vec![];
    let mut put = |z: &mut zip::ZipWriter<&mut std::io::Cursor<Vec<u8>>>, name: String, bytes: Vec<u8>| -> Result<(), String> {
        z.start_file(name.as_str(), opt).map_err(es)?;
        z.write_all(&bytes).map_err(es)?;
        files.push(json!({"name": name, "bytes": bytes.len(), "sha256": db::sha256_hex(&bytes)}));
        Ok(())
    };
    for id in ALL_REPORTS {
        let Ok(sheets) = crate::report(app, id) else { continue };
        put(&mut z, format!("{id}.xlsx"), crate::report::xlsx(&meta, &sheets)?)?;
        put(&mut z, format!("{id}.pdf"), crate::pdf::render(id, &meta, &sheets))?;
    }
    let so = qj(c, "SELECT * FROM signoff ORDER BY id", &[])?;
    put(&mut z, "signoff.json".into(), serde_json::to_vec_pretty(&so).map_err(es)?)?;
    let manifest = json!({"format": "vfwp", "version": 1, "meta": meta.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "files": files});
    z.start_file("manifest.json", opt).map_err(es)?;
    z.write_all(&serde_json::to_vec_pretty(&manifest).map_err(es)?).map_err(es)?;
    z.finish().map_err(es)?;
    let bytes = buf.into_inner();
    let name = format!("{}_{}.vfwp", stem(app), stamp());
    app.audit("vfwp.export", &format!("{name} sha256 {} files {}", db::sha256_hex(&bytes), manifest["files"].as_array().map(|a| a.len()).unwrap_or(0)))?;
    Ok((name, bytes))
}
```

**How it works, part by part:**
1. `pub const ALL_REPORTS: &[&str] = &[...]` — A constant list of text slices, fixed at compile time.
2. `let mut buf = std::io::Cursor::new(Vec::new());` — An in-memory file that the zip writer fills.
3. `let mut put = |z: &mut ..., name: String, bytes: Vec<u8>| -> Result<(), String> {...};` — A closure with typed arguments. It writes one entry and records its name, size and hash in `files`. It captures `files` and `opt` from outside.
4. `let Ok(sheets) = crate::report(app, id) else { continue };` — If a report cannot be built (for example no data), skip it.
5. `crate::report::xlsx(&meta, &sheets)?` — `?` inside a loop returns from the whole function on error.
6. `meta.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()` — `collect::<Vec<_>>()` says what to collect into; `_` lets the compiler fill in the element type.
7. `buf.into_inner()` — Takes the finished bytes out of the cursor.

**To change it safely:**
- A reviewer re-hashes each file against `manifest.json`. Do not change entries after writing them to the zip.

### v3.rs: tally_conn and readback (lines 260–303)

**Purpose:** `// ask Tally which vouchers exist and set each posting to confirmed, not found or unknown`

**Flow:**
```text
postings (tally, posted/unknown, latest per record)
   │
   ▼
rebuild each voucher ──► date range (min..max) ──► Tally: vouchers in range
   │
   ▼
status + found in Tally? ──►  unknown+found → confirmed_posted
                              unknown+absent → confirmed_not_posted
                              posted+found   → posted (verified)
                              posted+absent  → unknown (check Day Book)
   │ changed?
   ▼
UPDATE posting and record ──► audit ──► results list
```

**Code (verbatim, lines 260–303 of v3.rs):**
```rust
fn tally_conn(c: &Connection) -> (String, String, bool) {
    (db::meta_get(c, "tally_host"), db::meta_get(c, "tally_port"), db::meta_get(c, "tally_encoding") == "utf16")
}

/// Reads posted and unknown vouchers back from Tally. Unknown results resolve themselves; a voucher
/// Tally said it created but cannot be found is put back to 'unknown' for a person to check.
fn readback(app: &App) -> Result<Value, String> {
    let c = app.c()?;
    let list = qj(c, "SELECT id, rec_table, rec_id, status FROM posting WHERE target='tally' AND status IN ('posted','unknown') AND id IN (SELECT MAX(id) FROM posting WHERE status<>'duplicate' GROUP BY rec_table, rec_id) ORDER BY id", &[])?;
    if list.is_empty() {
        return Ok(json!({"checked": 0, "results": []}));
    }
    let mut built = vec![];
    for p in &list {
        if let Ok(b) = crate::build(app, &s(p, "rec_table"), i(p, "rec_id")) {
            if let Some(v) = b.v {
                built.push((p.clone(), v));
            }
        }
    }
    let from = built.iter().map(|x| x.1.date.clone()).min().unwrap_or_default();
    let to = built.iter().map(|x| x.1.date.clone()).max().unwrap_or_default();
    let (h, port, u) = tally_conn(c);
    let found = tally::vouchers(&h, &port, &app.company(), &from, &to, u).map_err(|e| format!("Tally did not answer the read-back: {}", e.trim_start_matches("CONNECT: ")))?;
    let mut out = vec![];
    for (p, v) in &built {
        let pid = i(p, "id");
        let (t, rid) = (s(p, "rec_table"), i(p, "rec_id"));
        let hit = tally::find_voucher(&found, v);
        let (new, verdict) = match (s(p, "status").as_str(), hit.is_some()) {
            ("unknown", true) => ("confirmed_posted", "found in Tally"),
            ("unknown", false) => ("confirmed_not_posted", "not in Tally"),
            ("posted", true) => ("posted", "verified in Tally"),
            _ => ("unknown", "Tally said created, but the voucher was not found: check the Day Book"),
        };
        if new != s(p, "status") {
            c.execute("UPDATE posting SET status=?1, response=response||' | read-back '||?2||': '||?3 WHERE id=?4", params![new, db::now(), verdict, pid]).map_err(es)?;
            c.execute(&format!("UPDATE {t} SET status=?1 WHERE id=?2"), params![new, rid]).map_err(es)?;
        }
        app.audit("post.readback", &format!("posting {pid} {t} {rid}: {verdict}{}", hit.map(|h| format!(" (Tally voucher {} {})", h.vtype, h.number)).unwrap_or_default()))?;
        out.push(json!({"posting": pid, "record": format!("{t} #{rid}"), "verdict": verdict, "status": new}));
    }
    Ok(json!({"checked": out.len(), "tally_vouchers": found.len(), "results": out}))
}
```

**How it works, part by part:**
1. `fn tally_conn(c: &Connection) -> (String, String, bool)` — Returns a tuple of three values: host, port, and whether Tally speaks UTF-16 text.
2. `id IN (SELECT MAX(id) FROM posting WHERE status<>'duplicate' GROUP BY rec_table, rec_id)` — Only the latest posting attempt per record counts.
3. `if let Ok(b) = crate::build(app, ...) { if let Some(v) = b.v { built.push((p.clone(), v)); } }` — Rebuild the voucher exactly as it was sent, so it can be matched. Failures are skipped quietly.
4. `built.iter().map(|x| x.1.date.clone()).min().unwrap_or_default()` — `x.1` is the second item of the tuple. `min()` of ISO dates is the earliest; empty list gives an empty text.
5. `tally::vouchers(&h, &port, &app.company(), &from, &to, u).map_err(|e| format!(...))?` — One call to Tally for the whole date range. `trim_start_matches("CONNECT: ")` removes our internal prefix from the message.
6. `match (s(p, "status").as_str(), hit.is_some()) {` — Match on a pair: current status and whether found. The `_` arm catches `posted` + not found.
7. `c.execute(&format!("UPDATE {t} SET status=?1 WHERE id=?2"), ...)` — The table name `t` comes from our own posting table, never from the user, so building the SQL text here is safe.
8. `response=response||' | read-back '||?2||': '||?3` — SQL `||` joins text; the read-back is appended to the response history, not replacing it.

**To change it safely:**
- `tests/api_test.py` lines 96–112 cover verified, unknown and not-in-Tally cases.
- Status names (`confirmed_posted` ...) are also read by screens and by `/api/ai/suggest`'s skip list; add new ones everywhere.

### v3.rs: pull_bankbook and gst_shift (lines 305–340)

**Purpose:** `// copy a bank ledger's Tally entries into tally_book for the reconciliation`

**Flow:**
```text
bank ledger name ──► empty? ──► error
   │
   ▼
statement first/last date ──► none? ──► "import statement first"
   │
   ▼
widen dates by 31 days ──► Tally vouchers
   │
   ▼
delete old tally_book rows ──► for each voucher entry on that ledger: INSERT (amount sign flipped)
   │
   ▼
audit ──► {entries, from, to}
```

**Code (verbatim, lines 305–340 of v3.rs):**
```rust
fn pull_bankbook(app: &App, b: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let account = s(b, "account");
    if account.is_empty() {
        return Err("Choose the bank ledger".into());
    }
    let r = c
        .query_row("SELECT MIN(txn_date), MAX(txn_date) FROM bank WHERE account=?1", [&account], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)))
        .map_err(es)?;
    let (from, to) = (r.0.unwrap_or_default(), r.1.unwrap_or_default());
    if from.is_empty() {
        return Err("Import this bank's statement first".into());
    }
    // a month either side, for cheques issued before or cleared after the statement period
    let from = gst_shift(&from, -31);
    let to = gst_shift(&to, 31);
    let (h, port, u) = tally_conn(c);
    let list = tally::vouchers(&h, &port, &app.company(), &from, &to, u).map_err(|e| format!("Tally did not answer: {}", e.trim_start_matches("CONNECT: ")))?;
    c.execute("DELETE FROM tally_book WHERE account=?1", [&account]).map_err(es)?;
    let mut n = 0;
    for v in &list {
        for (led, amt) in &v.entries {
            if led.eq_ignore_ascii_case(&account) {
                // Tally: debit (money into the bank) is negative; stored here from the bank's side
                c.execute("INSERT INTO tally_book(pulled,account,vdate,vno,vtype,reference,narr,amount) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![db::now(), account, v.date, v.number, v.vtype, v.reference, v.narration, -amt]).map_err(es)?;
                n += 1;
            }
        }
    }
    app.audit("tally.bankbook", &format!("{account}: {n} entries from {from} to {to} out of {} vouchers", list.len()))?;
    Ok(json!({"entries": n, "from": from, "to": to}))
}

fn gst_shift(d: &str, n: i64) -> String {
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map(|x| (x + chrono::Duration::days(n)).format("%Y-%m-%d").to_string()).unwrap_or_else(|_| d.to_string())
}
```

**How it works, part by part:**
1. `c.query_row("SELECT MIN(txn_date), MAX(txn_date) ...", [&account], |r| Ok((r.get::<_, Option<String>>(0)?, ...)))` — `Option<String>` because MIN of no rows is NULL. `[&account]` passes the one parameter.
2. `let from = gst_shift(&from, -31);` — Shadowing: a new `from` hides the old one. A month either side catches cheques issued before or cleared after the statement.
3. `for (led, amt) in &v.entries {` — Each voucher has `entries`, pairs of ledger name and amount in paise.
4. `led.eq_ignore_ascii_case(&account)` — Tally ledger names match regardless of letter case.
5. `params![..., -amt]` — Tally shows a bank debit (money in) as negative; the code stores it from the bank's side, so the sign is flipped.
6. `chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map(|x| (x + chrono::Duration::days(n)).format(...).to_string()).unwrap_or_else(|_| d.to_string())` — Parse the date, add `n` days, write it back. A bad date is returned unchanged.

**To change it safely:**
- Test: `tests/api_test.py` lines 132–135.
- The name `gst_shift` is historical; it is a plain date shifter.

### v3.rs: r15 (match bank rows to the book) (lines 342–363)

**Purpose:** `// pair each statement line with a book entry of the same amount within a date window`

**Flow:**
```text
for each bank ledger in tally_book
   │
   ▼
book entries ──► statement rows
   │
   ▼
for each statement row: same amount, book date from −7 to +30 days? ──► closest date wins
   │yes: remove that book entry          │no: row goes to unmatched_bank
```

**Code (verbatim, lines 342–363 of v3.rs):**
```rust
/// R15: bank reconciliation statement of each bank against the bank book pulled from Tally.
pub fn r15(c: &Connection) -> Result<Vec<Sheet>, String> {
    let accounts = qj(c, "SELECT DISTINCT account FROM tally_book ORDER BY 1", &[])?;
    let t = |x: &str| Cell::T(x.to_string());
    let mut summary = vec![];
    let mut items = vec![];
    for a in &accounts {
        let acc = s(a, "account");
        let mut book = qj(c, "SELECT id, vdate, vno, vtype, narr, amount FROM tally_book WHERE account=?1 ORDER BY vdate", &[&acc])?;
        let stmt = qj(c, "SELECT id, txn_date, narr, credit-debit amount, balance FROM bank WHERE account=?1 ORDER BY txn_date, id", &[&acc])?;
        let mut unmatched_bank = vec![];
        for r in &stmt {
            let amt = i(r, "amount");
            let d = s(r, "txn_date");
            let best = book.iter().enumerate().filter(|(_, b)| i(b, "amount") == amt).map(|(k, b)| (k, gst::days_between(&s(b, "vdate"), &d))).filter(|(_, g)| (-7..=30).contains(g)).min_by_key(|(_, g)| g.abs());
            match best {
                Some((k, _)) => {
                    book.remove(k);
                }
                None => unmatched_bank.push(r.clone()),
            }
        }
```

**How it works, part by part:**
1. `pub fn r15(c: &Connection) -> Result<Vec<Sheet>, String>` — A report returns a list of sheets (BRS summary, Unmatched items).
2. `let t = |x: &str| Cell::T(x.to_string());` — A closure that wraps text as a text cell.
3. `book.iter().enumerate().filter(|(_, b)| i(b, "amount") == amt)...min_by_key(|(_, g)| g.abs())` — Chain: pair each book entry with its index, keep equal amounts, compute the day gap, keep gaps from -7 to 30, pick the smallest absolute gap. `(-7..=30).contains(g)` is an inclusive range test.
4. `Some((k, _)) => { book.remove(k); }` — A matched book entry is removed, so one entry cannot match two bank rows.
5. `None => unmatched_bank.push(r.clone()),` — No match: remember the row for the exception list.

**To change it safely:**
- The window -7..=30 appears in the sheet title (line 390); change both.

### v3.rs: r15 (derive the books balance and build sheets) (lines 364–392)

**Purpose:** `// compute balance as per books from the statement balance and the unmatched items`

**Flow:**
```text
closing bank balance
   + deposits in books not credited       (book left, positive)
   − cheques issued not presented         (book left, negative)
   − credits by bank not in books         (unmatched bank, positive)
   + debits by bank not in books          (unmatched bank, negative)
   = balance as per books (derived) ──► summary rows + item rows ──► two sheets
```

**Code (verbatim, lines 364–392 of v3.rs):**
```rust
        let closing_bank = c.query_row("SELECT balance FROM bank WHERE account=?1 AND balance IS NOT NULL ORDER BY txn_date DESC, id DESC LIMIT 1", [&acc], |r| r.get::<_, i64>(0)).optional().map_err(es)?.unwrap_or(0);
        let sum = |v: &[Value], pos: bool| v.iter().map(|x| i(x, "amount")).filter(|x| (*x > 0) == pos).sum::<i64>();
        let dep_not_credited = sum(&book, true);
        let chq_not_presented = -sum(&book, false);
        let credited_not_in_books = sum(&unmatched_bank, true);
        let debited_not_in_books = -sum(&unmatched_bank, false);
        let books = closing_bank + dep_not_credited - chq_not_presented - credited_not_in_books + debited_not_in_books;
        summary.push(vec![Cell::B(acc.clone()), Cell::E]);
        summary.push(vec![t("Balance as per bank statement"), Cell::M(closing_bank)]);
        summary.push(vec![t("Add: deposits in the books, not yet credited by the bank"), Cell::M(dep_not_credited)]);
        summary.push(vec![t("Less: cheques issued, not yet presented"), Cell::M(-chq_not_presented)]);
        summary.push(vec![t("Less: credits by the bank, not in the books"), Cell::M(-credited_not_in_books)]);
        summary.push(vec![t("Add: debits by the bank, not in the books"), Cell::M(debited_not_in_books)]);
        summary.push(vec![Cell::B("Balance as per books (derived)".into()), Cell::MB(books)]);
        for b in &book {
            items.push(vec![t(&acc), t(if i(b, "amount") > 0 { "In books, not in bank: deposit not credited" } else { "In books, not in bank: cheque not presented" }), t(&s(b, "vdate")), t(&format!("{} {}", s(b, "vtype"), s(b, "vno"))), t(&s(b, "narr")), Cell::M(i(b, "amount"))]);
        }
        for r in &unmatched_bank {
            items.push(vec![t(&acc), t(if i(r, "amount") > 0 { "In bank, not in books: credit" } else { "In bank, not in books: debit" }), t(&s(r, "txn_date")), t(&format!("row {}", i(r, "id"))), t(&s(r, "narr")), Cell::M(i(r, "amount"))]);
        }
    }
    if accounts.is_empty() {
        summary.push(vec![t("No bank book pulled from Tally yet. Use 'Pull bank book from Tally' on this report."), Cell::E]);
    }
    Ok(vec![
        gst::sheet("BRS", "R15 Bank reconciliation statement against the bank book in Tally", &[("Particulars", 62.0), ("Amount", 18.0)], summary, vec![]),
        gst::sheet("Unmatched", "R15 Items not matched (same amount, dated within 7 days before or 30 days after)", &[("Bank ledger", 22.0), ("Item", 44.0), ("Date", 11.0), ("Voucher / row", 18.0), ("Narration", 50.0), ("Amount", 15.0)], items, vec![5]),
    ])
}
```

**How it works, part by part:**
1. `let sum = |v: &[Value], pos: bool| v.iter().map(|x| i(x, "amount")).filter(|x| (*x > 0) == pos).sum::<i64>();` — A closure that adds the positive (or the negative) amounts. `*x` reads the value behind the reference.
2. `let books = closing_bank + dep_not_credited - chq_not_presented - credited_not_in_books + debited_not_in_books;` — The standard bank reconciliation formula, all in paise.
3. `Cell::B(...)`, `Cell::M(...)`, `Cell::MB(...)` — Cell kinds from the report module: bold text, money, bold money.
4. `gst::sheet("BRS", ..., vec![])` — A helper that builds one report sheet from title, column widths, rows and bold-total columns.

**To change it safely:**
- If a bank statement has no `balance` column, `closing_bank` is 0 and the reconciliation is meaningless; the screen tells the user to import a statement with balances.

### v3.rs: bank format presets (lines 399–413)

**Purpose:** `// keep named bank statement column formats in one JSON file per PC`

**Flow:**
```text
bank_presets.json ──► read ──► parse ──► list (or empty)
preset(name) ──► find in list ──► or error "Define it in B4"
save ──► pretty JSON ──► write file
```

**Code (verbatim, lines 399–413 of v3.rs):**
```rust
fn presets_path(app: &App) -> std::path::PathBuf {
    app.dir.join("bank_presets.json")
}

pub fn presets(app: &App) -> Vec<crate::parse::Preset> {
    std::fs::read_to_string(presets_path(app)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn preset(app: &App, name: &str) -> Result<crate::parse::Preset, String> {
    presets(app).into_iter().find(|p| p.name == name).ok_or_else(|| format!("Bank format '{name}' is not defined. Define it in B4."))
}

fn save_presets(app: &App, v: &[crate::parse::Preset]) -> Result<(), String> {
    std::fs::write(presets_path(app), serde_json::to_string_pretty(v).map_err(es)?).map_err(es)
}
```

**How it works, part by part:**
1. `std::fs::read_to_string(presets_path(app)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()` — Three layers each turn failure into 'nothing': file missing, bad JSON, then default empty list.
2. `presets(app).into_iter().find(|p| p.name == name).ok_or_else(|| format!(...))` — `find` returns an `Option`; `ok_or_else` turns `None` into an error with a message.
3. `fn save_presets(app: &App, v: &[crate::parse::Preset])` — `&[T]` is a borrowed slice, a view of a list.

**To change it safely:**
- Presets live in `app.dir` (the PC's data folder), not in a client workspace, because header names are not client data.
- Test: `tests/api_test.py` lines 149–156.

### v3.rs: route: setup and the GST routes (lines 415–445)

**Purpose:** `// define the request helpers, then serve GST period list, GSTR-1 JSON, GSTR-3B filed values and vendor letters`

**Flow:**
```text
request ──► bj(): body → JSON (empty body → {})  ; ok(v): wrap as JSON reply
   │
   ▼
match (method, path)
   ├─ GET  gst/periods    ──► distinct months of sales documents
   ├─ GET  gst/gstr1_json ──► build ──► audit sha256 ──► file download
   ├─ POST gst/3b_filed   ──► 5 amounts parsed ──► saved in meta ──► audit
   └─ POST gst/letters    ──► write letters into outbox
```

**Code (verbatim, lines 415–445 of v3.rs):**
```rust
pub fn route(app: &mut App, method: &str, path: &str, q: &HashMap<String, String>, body: &[u8]) -> Result<Out, String> {
    let bj = || -> Result<Value, String> { if body.is_empty() { Ok(json!({})) } else { serde_json::from_slice(body).map_err(|e| format!("Bad request body: {e}")) } };
    let ok = |v: Value| Ok(Out::J(v));
    match (method, path) {
        // GST
        ("GET", "/api/gst/periods") => ok(json!(qj(app.c()?, "SELECT DISTINCT substr(doc_date,6,2)||substr(doc_date,1,4) p, substr(doc_date,1,7) ym FROM doc WHERE kind='sales' ORDER BY ym", &[])?.iter().map(|r| s(r, "p")).collect::<Vec<_>>())),
        ("GET", "/api/gst/gstr1_json") => {
            let period = q.get("period").cloned().unwrap_or_default();
            let v = gst::gstr1_json(app.c()?, &period)?;
            let bytes = serde_json::to_vec_pretty(&v).map_err(es)?;
            let name = format!("GSTR1_{}_{period}.json", db::meta_get(app.c()?, "client_gstin"));
            app.audit("gstr1.json", &format!("{name} sha256 {}", db::sha256_hex(&bytes)))?;
            Ok(Out::File("application/json", name, bytes))
        }
        ("POST", "/api/gst/3b_filed") => {
            let b = bj()?;
            let mut v = json!({"by": app.actor, "ts": db::now()});
            for k in ["taxable", "igst", "cgst", "sgst", "cess"] {
                let raw = s(&b, k);
                v[k] = json!(crate::parse::amt(&raw).ok_or_else(|| format!("{k}: '{raw}' is not an amount"))?);
            }
            db::meta_set(app.c()?, "g3b_filed", &v.to_string()).map_err(es)?;
            app.audit("g3b.filed", &v.to_string())?;
            ok(v)
        }
        ("POST", "/api/gst/letters") => {
            let ob = app.outbox()?;
            let (dir, n) = gst::write_letters(app.c()?, &ob)?;
            app.audit("vendor.letters", &format!("{n} letter(s) in {dir}"))?;
            ok(json!({"folder": dir, "letters": n}))
        }
```

**How it works, part by part:**
1. `pub fn route(app: &mut App, method: &str, path: &str, q: &HashMap<String, String>, body: &[u8]) -> Result<Out, String>` — `&mut App` is a borrow that allows changes. `q` holds the query-string values, `body` the raw request body.
2. `let bj = || -> Result<Value, String> { ... };` — A closure that parses the body only when called, so routes that need no body pay nothing.
3. `let ok = |v: Value| Ok(Out::J(v));` — Shorthand for a successful JSON reply.
4. `("GET", "/api/gst/periods") => ok(...)` — A match arm: the pattern is the pair of strings; the right side is the code. A one-line arm needs no braces.
5. `Ok(Out::File("application/json", name, bytes))` — A file download: MIME type, file name, content.
6. `for k in ["taxable", "igst", "cgst", "sgst", "cess"] { ... v[k] = json!(crate::parse::amt(&raw).ok_or_else(...)?); }` — Loop over five field names; `parse::amt` turns text such as `1,234.50` into paise or `None`, and `ok_or_else` makes a clear error naming the field.
7. `db::meta_set(app.c()?, "g3b_filed", &v.to_string())` — `meta` is a key-value table in the workspace; the filed figures are stored there as JSON text.

**To change it safely:**
- The GSTR-3B filed figures are compared with computed figures in the GST reports; keep the five key names.
- Test: `tests/api_test.py` lines 213–218.

### v3.rs: route: bank depth and the learner (lines 446–476)

**Purpose:** `// flag, pair, suggest similar, confirm, and age rules`

**Flow:**
```text
POST bank/flags   ──► refresh flags ──► audit ──► count
POST bank/pair    ──► pair contra rows between banks
POST bank/similar ──► suggest from similar past rows
POST bank/confirm ──► for each id with basis AI%, Similar% or Firm%:
                         insert correction (memory) ──► basis = User
POST learner/age  ──► suspend stale rules
```

**Code (verbatim, lines 446–476 of v3.rs):**
```rust
        // bank depth and learner
        ("POST", "/api/bank/flags") => {
            let n = bankx::refresh(app.c()?)?;
            app.audit("bank.flags", &format!("{n} row(s) flagged"))?;
            ok(json!({"flagged": n}))
        }
        ("POST", "/api/bank/pair") => {
            let v = bankx::pair_contra(app.c()?, &app.actor)?;
            ok(json!({"pairs": v}))
        }
        ("POST", "/api/bank/similar") => {
            let n = bankx::suggest_similar(app.c()?)?;
            app.audit("learner.similar", &format!("{n} Suspense row(s) given a similar-row suggestion"))?;
            ok(json!({"suggested": n}))
        }
        ("POST", "/api/bank/confirm") => {
            let b = bj()?;
            let c = app.c()?;
            let mut n = 0;
            for id in ids(&b) {
                let row: Option<(String, i64, String, String, String)> = c.query_row(&format!("SELECT narr, debit, ledger, vtype, basis FROM bank WHERE id=?1 AND {}", crate::chain::CONFIRM_SQL), [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional().map_err(es)?;
                if let Some((narr, debit, led, vt, basis)) = row {
                    c.execute("INSERT INTO correction(ts,actor,bank_id,key,from_ledger,to_ledger,vtype,direction,from_basis) VALUES(?1,?2,?3,?4,?5,?5,?6,?7,?8)", params![db::now(), app.actor, id, crate::classify::memory_key(&narr), led, vt, if debit > 0 { "Dr" } else { "Cr" }, basis]).map_err(es)?;
                    c.execute("UPDATE bank SET basis='User' WHERE id=?1", [id]).map_err(es)?;
                    n += 1;
                }
            }
            app.audit("bank.confirm", &format!("{n} suggestion(s) confirmed by a person"))?;
            ok(json!({"confirmed": n}))
        }
        ("POST", "/api/learner/age") => ok(json!({"suspended": bankx::age_rules(app.c()?, &app.actor)?})),
```

> Beta 1.5: confirming a suggestion now accepts Firm rows too.

**How it works, part by part:**
1. `for id in ids(&b) {` — `ids` reads a JSON list of numbers into a `Vec<i64>`.
2. `WHERE id=?1 AND {}` with `crate::chain::CONFIRM_SQL` — Only rows suggested by the AI, by similarity or by other clients (Firm) can be confirmed. A row classified by a rule or by hand is left alone.
3. `let row: Option<(String, i64, String, String, String)> = ...` — A tuple of five values or none.
4. `if let Some((narr, debit, led, vt, basis)) = row {` — Unpacks the tuple into five names when present.
5. `INSERT INTO correction(...)` — The confirmation is stored as a correction: the learner now has a person-approved example (key from `memory_key(narr)`).
6. `UPDATE bank SET basis='User'` — The row now counts as a person's decision.

**To change it safely:**
- Confirming is what turns a machine suggestion into learning input; the AI never writes `basis='User'` itself.
- Test: `tests/api_test.py` lines 116–174 (flags, pair, similar).

### v3.rs: route: AI and Zoho settings (lines 477–511)

**Purpose:** `// store secrets safely, run AI suggestions, test Zoho sign-in`

**Flow:**
```text
GET  secrets     ──► which secrets exist (true/false only) + store name
POST ai/key      ──► cred::put ──► audit (value never written)
POST ai/suggest  ──► ids given? else 50 Suspense rows ──► ai::suggest
GET  ai/log      ──► last 200 calls
POST zoho/secrets──► client_secret, refresh_token ──► Credential Manager
POST zoho/test   ──► sign in ──► read chart ──► cache names/types ──► books=zoho
```

**Code (verbatim, lines 477–511 of v3.rs):**
```rust
        // AI and Zoho secrets
        ("GET", "/api/secrets") => ok(json!({"ai_key": cred::has("ai_key"), "zoho": cred::has("zoho_refresh_token") && cred::has("zoho_client_secret"), "store": if cfg!(windows) { "Windows Credential Manager" } else { "memory (test build)" }})),
        ("POST", "/api/ai/key") => {
            let b = bj()?;
            cred::put("ai_key", &s(&b, "key"))?;
            app.audit("ai.key", if s(&b, "key").is_empty() { "API key removed from Credential Manager" } else { "API key stored in Credential Manager (value not recorded)" })?;
            ok(json!({"stored": !s(&b, "key").is_empty()}))
        }
        ("POST", "/api/ai/suggest") => {
            let b = bj()?;
            let mut list = ids(&b);
            if list.is_empty() {
                list = qj(app.c()?, "SELECT id FROM bank WHERE ledger='Suspense' AND status NOT IN ('posted','exported','confirmed_posted','paired') ORDER BY id LIMIT 50", &[])?.iter().map(|r| i(r, "id")).collect();
            }
            ok(ai::suggest(app, &list)?)
        }
        ("GET", "/api/ai/log") => ok(json!(qj(app.c()?, "SELECT * FROM ai_log ORDER BY id DESC LIMIT 200", &[])?)),
        ("POST", "/api/zoho/secrets") => {
            let b = bj()?;
            for k in ["client_secret", "refresh_token"] {
                if b.get(k).is_some() {
                    cred::put(&format!("zoho_{k}"), &s(&b, k))?;
                }
            }
            app.audit("zoho.secrets", "Zoho client secret / refresh token stored in Credential Manager (values not recorded)")?;
            ok(json!({"stored": true}))
        }
        ("POST", "/api/zoho/test") => {
            let z = ai::zoho_connect(app.c()?)?;
            let (names, types) = z.chart();
            db::meta_set(app.c()?, "zoho_accounts", &json!({"ts": db::now(), "names": names, "types": types}).to_string()).map_err(es)?;
            db::meta_set(app.c()?, "books", "zoho").map_err(es)?;
            app.audit("zoho.test", &format!("signed in; {} accounts read; suggestions now use Zoho account types", z.accounts()))?;
            ok(json!({"accounts": z.accounts()}))
        }
```

**How it works, part by part:**
1. `cred::has("ai_key")` — Asks the secret store whether a key exists; the key itself is never returned to the screen.
2. `if cfg!(windows) { "Windows Credential Manager" } else { "memory (test build)" }` — `cfg!` is a compile-time yes/no. The screen shows where secrets are kept.
3. `cred::put("ai_key", &s(&b, "key"))?;` — An empty key deletes the stored one (see cred.rs `put`).
4. `app.audit("ai.key", if ... { "...removed..." } else { "...stored... (value not recorded)" })` — The audit text says the value is not recorded; the audit chain never holds a secret.
5. `AND status NOT IN ('posted','exported','confirmed_posted','paired')` — Rows already booked cannot be reclassified by the AI.
6. `for k in ["client_secret", "refresh_token"] { if b.get(k).is_some() { cred::put(&format!("zoho_{k}"), ...) } }` — Stores only the fields sent, under names `zoho_client_secret` and `zoho_refresh_token`.
7. `let (names, types) = z.chart();` — `Zoho::chart` returns two parallel lists. The cache lets suggestions use Zoho account types without calling Zoho each time.

**To change it safely:**
- Test: `tests/api_test.py` lines 180–204 (key held in the secret store, AI log, Zoho test).

### v3.rs: route: Tally masters, read-back, book, backups (lines 512–539)

**Purpose:** `// forward to the services above, and restore a backup as a new workspace file`

**Flow:**
```text
POST tally/party_masters ──► distinct parties ──► v5::masters_create
POST tally/readback, bankbook ──► services above
GET backups, POST backup/now ──► list / take
POST backup/restore: name safe? ──► copy to <stem>_restored_<stamp>.vfw
        ──► remember the client folder for the copy ──► audit
```

**Code (verbatim, lines 512–539 of v3.rs):**
```rust
        // Tally
        ("POST", "/api/tally/party_masters") => {
            // 0.5: parties go through the masters step like every other ledger
            let parties: Vec<String> = qj(app.c()?, "SELECT DISTINCT party FROM doc WHERE kind IN ('sales','purchase') AND party<>''", &[])?.iter().map(|r| s(r, "party")).collect();
            ok(crate::v5::masters_create(app, &parties)?)
        }
        ("POST", "/api/tally/readback") => ok(readback(app)?),
        ("POST", "/api/tally/bankbook") => ok(pull_bankbook(app, &bj()?)?),
        // platform
        ("GET", "/api/backups") => ok(json!({"folder": backup_dir(app).to_string_lossy(), "files": backups(app)})),
        ("POST", "/api/backup/now") => ok(json!({"file": backup(app, "manual")?})),
        ("POST", "/api/backup/restore") => {
            let b = bj()?;
            let name = s(&b, "name");
            if name.contains(['/', '\\']) || !name.ends_with(".vfw") || !backup_dir(app).join(&name).exists() {
                return Err("No such backup".into());
            }
            let to = format!("{}_restored_{}.vfw", stem(app), stamp());
            let home = app.ws_path(&app.file).parent().map(|x| x.to_path_buf()).unwrap_or_else(|| app.clients_dir());
            std::fs::copy(backup_dir(app).join(&name), home.join(&to)).map_err(es)?;
            let mut f = app.client_folders();
            if let Some(dir) = f.get(&app.file).cloned() {
                f.insert(to.clone(), dir);
                std::fs::write(app.dir.join("client_folders.json"), serde_json::to_string_pretty(&f).map_err(es)?).map_err(es)?;
            }
            app.audit("backup.restore", &format!("{name} copied to {to}; the current workspace is unchanged"))?;
            ok(json!({"file": to}))
        }
```

**How it works, part by part:**
1. `name.contains(['/', '\\'])` — `contains` accepts an array of characters: reject any slash, so no path tricks.
2. `let to = format!("{}_restored_{}.vfw", stem(app), stamp());` — The restore never overwrites; it makes a new file and leaves the open workspace as is.
3. `app.ws_path(&app.file).parent().map(|x| x.to_path_buf()).unwrap_or_else(|| app.clients_dir())` — Copy beside the current workspace; fall back to the clients folder.
4. `f.insert(to.clone(), dir);` — `client_folders.json` maps each workspace to its data folder; the restored copy gets the same folder.

**To change it safely:**
- Restored files are encrypted with this PC's key, as backups are.

### v3.rs: route: inbox, file exports, sign-off (lines 540–587)

**Purpose:** `// scan the inbox, download rules / queries / bundle, and record maker-checker sign-off with optional lock`

**Flow:**
```text
GET inbox ──► folder path     POST inbox/scan ──► scan_inbox
GET rules/export, queries/vfq, vfwp ──► bytes + audit ──► download
POST signoff:
  reviewer ≥2 chars ──► reviewer ≠ preparer ──► valid period date
     ──► audit chain head hash ──► INSERT signoff
     ──► lock? set lock_date + backup + audit
```

**Code (verbatim, lines 540–587 of v3.rs):**
```rust
        ("GET", "/api/inbox") => {
            let d = inbox_dir(app);
            std::fs::create_dir_all(&d).ok();
            ok(json!({"folder": d.to_string_lossy()}))
        }
        ("POST", "/api/inbox/scan") => ok(scan_inbox(app)?),
        ("GET", "/api/rules/export") => {
            let bytes = export_rules(app.c()?)?;
            app.audit("rules.export", &format!("sha256 {}", db::sha256_hex(&bytes)))?;
            Ok(Out::File("application/json", format!("{}_{}.vfrules", stem(app), stamp()), bytes))
        }
        ("GET", "/api/queries/vfq") => {
            let bytes = export_vfq(app.c()?, &app.file)?;
            app.audit("queries.export", &format!("sha256 {}", db::sha256_hex(&bytes)))?;
            Ok(Out::File("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", format!("{}_queries_{}.vfq.xlsx", stem(app), stamp()), bytes))
        }
        ("GET", "/api/vfwp") => {
            let (name, bytes) = vfwp(app)?;
            Ok(Out::File("application/zip", name, bytes))
        }
        ("GET", "/api/signoffs") => ok(json!({"lock_date": db::meta_get(app.c()?, "lock_date"), "list": qj(app.c()?, "SELECT * FROM signoff ORDER BY id DESC", &[])?})),
        ("POST", "/api/signoff") => {
            let b = bj()?;
            let reviewer = s(&b, "reviewer").trim().to_string();
            if reviewer.len() < 2 {
                return Err("Give the reviewer's name".into());
            }
            if reviewer.eq_ignore_ascii_case(&app.actor) {
                return Err("The reviewer must be a different person from the preparer (maker-checker)".into());
            }
            let period = s(&b, "period_to");
            if crate::parse::date(&period).is_none() {
                return Err("Give the period end date".into());
            }
            let period = crate::parse::date(&period).unwrap_or_default();
            let c = app.c()?;
            let head: String = c.query_row("SELECT hash FROM audit ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).map_err(es)?;
            let lock = b.get("lock").and_then(|x| x.as_bool()).unwrap_or(false);
            c.execute("INSERT INTO signoff(ts,preparer,reviewer,period_to,scope,chain_head,locked,note) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![db::now(), app.actor, reviewer, period, s(&b, "scope"), head, lock as i64, s(&b, "note")]).map_err(es)?;
            if lock {
                db::meta_set(c, "lock_date", &period).map_err(es)?;
            }
            app.audit("signoff", &format!("prepared by {} reviewed by {reviewer} up to {period}{} chain head {}", app.actor, if lock { ", period locked" } else { "" }, &head[..16]))?;
            if lock {
                backup(app, "signoff")?;
            }
            ok(json!({"ok": true}))
        }
```

**How it works, part by part:**
1. `if reviewer.eq_ignore_ascii_case(&app.actor)` — Maker-checker: the person who prepared cannot also review.
2. `let period = crate::parse::date(&period).unwrap_or_default();` — `parse::date` accepts several date styles and returns ISO.
3. `SELECT hash FROM audit ORDER BY id DESC LIMIT 1` — The newest audit hash: the sign-off pins the whole history up to now.
4. `lock as i64` — A `bool` converted to 0 or 1 for the database.
5. `&head[..16]` — A slice of the first 16 characters of the hash, for the audit text.
6. `if lock { backup(app, "signoff")?; }` — Locking takes a snapshot first, so the locked state can be restored.

**To change it safely:**
- Posting and saving check `v3::locked`; sign-off with `lock` is the only way (besides `/api/lock`) to set `lock_date`.
- Test: `tests/api_test.py` lines 246–262.

### v3.rs: route: splits and bank formats (lines 588–628)

**Purpose:** `// handle split lines, split rule proposals, and bank format CRUD`

**Flow:**
```text
GET bank/split?id ──► row + its lines
POST bank/split, split/clear ──► crate::split
GET split_rules, POST split_rules/decide(approve?) ──► crate::split
GET/POST presets ──► check ──► replace same name ──► sort ──► save
POST presets/delete ──► retain others
POST presets/sample ──► parse::sample ──► rows + guessed header
```

**Code (verbatim, lines 588–628 of v3.rs):**
```rust
        ("GET", "/api/bank/split") => {
            let id: i64 = q.get("id").and_then(|x| x.parse().ok()).unwrap_or(0);
            let c = app.c()?;
            let r = qj(c, "SELECT id, txn_date, narr, debit, credit, ledger, status FROM bank WHERE id=?1", &[&id])?.pop().ok_or("Bank row not found")?;
            let ls: Vec<Value> = crate::split::lines(c, id)?.into_iter().map(|l| json!({"ledger": l.ledger, "amount": l.amount, "cc": l.cc})).collect();
            ok(json!({"row": r, "lines": ls}))
        }
        ("POST", "/api/bank/split") => ok(crate::split::save(app, &bj()?)?),
        ("POST", "/api/bank/split/clear") => ok(crate::split::clear(app, i(&bj()?, "id"))?),
        ("GET", "/api/split_rules") => ok(json!(qj(app.c()?, "SELECT * FROM split_rule ORDER BY status='open' DESC, id DESC", &[])?)),
        ("POST", "/api/split_rules/decide") => {
            let b = bj()?;
            ok(crate::split::decide(app, i(&b, "id"), b.get("approve").and_then(|x| x.as_bool()).unwrap_or(false))?)
        }
        ("GET", "/api/presets") => ok(json!(presets(app))),
        ("POST", "/api/presets") => {
            let p: crate::parse::Preset = serde_json::from_slice(body).map_err(|e| format!("Bad request body: {e}"))?;
            p.check()?;
            let mut all = presets(app);
            all.retain(|x| x.name != p.name);
            all.push(p.clone());
            all.sort_by(|a, b| a.name.cmp(&b.name));
            save_presets(app, &all)?;
            app.audit("preset.save", &format!("bank format '{}' saved", p.name)).ok();
            ok(json!({"saved": p.name}))
        }
        ("POST", "/api/presets/delete") => {
            let b = bj()?;
            let n = s(&b, "name");
            let mut all = presets(app);
            all.retain(|x| x.name != n);
            save_presets(app, &all)?;
            app.audit("preset.delete", &format!("bank format '{n}' removed")).ok();
            ok(json!({"deleted": n}))
        }
        ("POST", "/api/presets/sample") => {
            let name = q.get("name").cloned().unwrap_or_else(|| "sample.csv".into());
            let (rows, guess) = crate::parse::sample(&name, body)?;
            let (hrow, map) = guess.map(|(r, m)| (r as i64, m)).unwrap_or((-1, Default::default()));
            ok(json!({"rows": rows, "header_row": hrow, "guess": map}))
        }
```

**How it works, part by part:**
1. `let id: i64 = q.get("id").and_then(|x| x.parse().ok()).unwrap_or(0);` — Read `?id=` from the query string: `get` gives an `Option`, `parse()` tries to make a number, failure becomes 0.
2. `qj(...)?.pop().ok_or("Bank row not found")?` — `pop` takes the last (here the only) item or `None`; `ok_or` turns `None` into an error.
3. `let p: crate::parse::Preset = serde_json::from_slice(body)...` — Direct conversion of JSON to a Rust struct (`Preset` derives `Deserialize`).
4. `all.retain(|x| x.name != p.name);` — Keeps only the other formats, so a save replaces any format with the same name.
5. `guess.map(|(r, m)| (r as i64, m)).unwrap_or((-1, Default::default()))` — If no header row was guessed, report `-1` and an empty column map.

**To change it safely:**
- Splits are explained in the split module; here the routes only pass data.
- Tests: `tests/api_test.py` lines 149–172.

### v3.rs: route: recovery key, bring workspace, lock (lines 629–680)

**Purpose:** `// show the recovery key, open a workspace from another PC, set or lift the period lock`

**Flow:**
```text
key/recovery: confirm == "SHOW" ──► audit ──► key in groups of 8 joined by "-"
workspace/bring: safe name ──► not already present ──► write .incoming
   ──► open with given key (or plain) ──► re-export with THIS PC's key ──► delete temp
lock: date empty → lift (needs a reason ≥5 chars) ; else set ISO date ──► audit
anything else ──► "No route" error
```

**Code (verbatim, lines 629–680 of v3.rs):**
```rust
        ("POST", "/api/key/recovery") => {
            let b = bj()?;
            if s(&b, "confirm") != "SHOW" {
                return Err("Type SHOW to see the recovery key".into());
            }
            app.audit("key.recovery_shown", "workspace recovery key shown on screen").ok();
            let k = db::key();
            let grouped: Vec<String> = k.as_bytes().chunks(8).map(|c| String::from_utf8_lossy(c).to_uppercase()).collect();
            ok(json!({"key": grouped.join("-")}))
        }
        ("POST", "/api/workspace/bring") => {
            // A .vfw from another PC: open it with that PC's recovery key, re-encrypt it with this PC's key.
            let name = q.get("name").cloned().unwrap_or_default();
            let fname = std::path::Path::new(&name).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if !fname.ends_with(".vfw") || fname.contains(['/', '\\']) {
                return Err("Choose a .vfw workspace file".into());
            }
            let dest = app.clients_dir().join(&fname);
            if dest.exists() {
                return Err(format!("{fname} is already in the clients folder. Rename the file and try again."));
            }
            let tmp = app.clients_dir().join(format!("{fname}.incoming"));
            std::fs::write(&tmp, body).map_err(es)?;
            let given: String = q.get("key").cloned().unwrap_or_default().chars().filter(|c| c.is_ascii_hexdigit()).collect();
            let k = if db::is_plain(&tmp) { String::new() } else { given };
            let r = db::open_with_key(&tmp, &k).map_err(|_| "The recovery key does not open this workspace".to_string()).and_then(|c| db::export_to(&c, &dest, &db::key()).map_err(es));
            std::fs::remove_file(&tmp).ok();
            r?;
            app.audit("workspace.bring", &format!("{fname} brought from another PC and encrypted with this PC's key")).ok();
            ok(json!({"file": fname}))
        }
        ("POST", "/api/lock") => {
            let b = bj()?;
            let d = s(&b, "date");
            let note = s(&b, "note");
            let c = app.c()?;
            if d.is_empty() {
                if note.trim().len() < 5 {
                    return Err("Say why the lock is lifted".into());
                }
                db::meta_set(c, "lock_date", "").map_err(es)?;
                app.audit("lock.clear", &note)?;
            } else {
                let iso = crate::parse::date(&d).ok_or("Not a date")?;
                db::meta_set(c, "lock_date", &iso).map_err(es)?;
                app.audit("lock.set", &format!("up to {iso} {note}"))?;
            }
            ok(json!({"lock_date": db::meta_get(c, "lock_date")}))
        }
        _ => Err(format!("No route {method} {path}")),
    }
}
```

**How it works, part by part:**
1. `k.as_bytes().chunks(8).map(|c| String::from_utf8_lossy(c).to_uppercase()).collect()` — Cut the key text into 8-byte pieces, upper-case each; they are joined with `-` so it is easy to copy by hand.
2. `filter(|c| c.is_ascii_hexdigit())` — Keep only hex characters from the typed key, so dashes and spaces do not matter.
3. `db::open_with_key(&tmp, &k).map_err(|_| "...".to_string()).and_then(|c| db::export_to(&c, &dest, &db::key()).map_err(es));` — Open with the other PC's key, then copy into a new file encrypted with this PC's key. `and_then` runs the second step only if the first worked.
4. `std::fs::remove_file(&tmp).ok(); r?;` — Delete the temporary file first, then return any error from `r` with `?`: cleanup happens either way.
5. `_ => Err(format!("No route {method} {path}")),` — The catch-all arm. `_` matches anything left.
6. `db::meta_set(c, "lock_date", "")` — Lifting the lock stores an empty date and requires a written reason in the audit.

**To change it safely:**
- Never log or audit the key value; only the fact that it was shown.
- Test: `tests/api_test.py` lines 276–284.

---

## prototype/src/v5.rs

**What it does:** Holds the routes added in version 0.5: ledger suggestions and the built-in chart library, the rate-wise ledger map for sales and purchases, firm-wide (global) rules, "masters before entries" (create ledgers in Tally before posting vouchers), the Tally masters XML import, the outbox download, reverse-engineered purchases from GSTR-2B, and the global search bar. `main.rs` sends a path here only when `handles` says yes.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `handles` | 8–10 | Says whether a path belongs to this module |
| `books_have` | 12–15 | Upper-case set of ledger names already in the client's books |
| `masters_plan` | 17–38 | Preview: which ledgers are needed and their groups |
| `masters_create` | 41–84 | Create missing masters in Tally, or write an import XML file |
| `NOT_BOOKED`, `BOOKABLE_COUNT` | 86–87 | SQL pieces: GSTR-2B invoices not yet in purchases |
| `books_from_2b` | 92–116 | Book GSTR-2B invoices as purchase documents |
| `search` | 121–150 | Ctrl+K / Ctrl+F search across documents, bank, queries, rules, ledgers |
| `route` | 152–344 | The 0.5 router (table below) |

### Route table for v5.rs

| Method | Path | Purpose | Line |
|---|---|---|---|
| GET | /api/coa/suggest | Ledger suggestions for a text and context | 164 |
| GET | /api/coa/groups | Tally groups or Zoho types for the books in use | 168 |
| GET | /api/coa/library | Built-in ledger library, with a filter | 172 |
| GET | /api/learner/suggest_test | Self-test of the suggester | 181 |
| GET | /api/search | Global search | 182 |
| GET | /api/coa/guess | Guess group and Zoho type from a ledger name | 183 |
| GET | /api/bank/profiles | Bank statement profiles from the firm folder | 187 |
| POST | /api/query/apply | Apply a client reply to a bank row and similar rows | 189 |
| GET | /api/books/status | Counts of returns booked into the books | 211 |
| POST | /api/books/from_2b | Book GSTR-2B invoices as purchases | 222 |
| GET | /api/map | Rate-wise ledger map overview | 227 |
| POST | /api/map/save | Save map lines | 228 |
| POST | /api/map/apply | Apply the map to documents | 233 |
| POST | /api/map/template/save | Save the client's map as a firm template | 241 |
| POST | /api/map/template/load | Load the firm template into this client | 250 |
| GET | /api/global/rules | List firm-wide rules | 261 |
| POST | /api/global/rule/save | Save a global rule, reclassify | 262 |
| POST | /api/global/rule/toggle | Switch a global rule on/off | 267 |
| POST | /api/global/rule/client | Switch a global rule off for this client only | 272 |
| POST | /api/global/share | Share a client rule with the firm | 277 |
| POST | /api/global/adopt | Copy a global rule into this client | 278 |
| POST | /api/global/test | Test a rule against sample text | 282 |
| GET | /api/masters/plan | Preview of masters to create | 284 |
| POST | /api/masters/group | Set the group of one ledger | 285 |
| POST | /api/masters/create | Create masters | 309 |
| POST | /api/tally/import_masters | Read a Tally masters XML file | 314 |
| GET | /api/outbox/file | Download a file from the outbox | 326 |
| GET | /api/outbox/list | List outbox files | 334 |

### v5.rs: handles, books_have and masters_plan (lines 8–38)

**Purpose:** `// claim a path prefix, and preview which masters the unposted records need`

**Flow:**
```text
path ──► starts with any listed prefix? ──► true/false
ledgers in use ──► for each: exists in books?  group from the library?
   │ ok → {name, group, zoho_type, basis, exists}
   │ error → {name, ..., error}
   ▼
{books, list_size, rows}
```

**Code (verbatim, lines 8–38 of v5.rs):**
```rust
pub fn handles(path: &str) -> bool {
    ["/api/coa/", "/api/map", "/api/global/", "/api/masters/", "/api/outbox/", "/api/learner/suggest_test", "/api/tally/import_masters", "/api/bank/profiles", "/api/query/apply", "/api/books/", "/api/search"].iter().any(|p| path.starts_with(p))
}

fn books_have(c: &rusqlite::Connection) -> (String, HashSet<String>) {
    let (books, list) = coa::books_list(c);
    (books, list.into_iter().map(|x| x.0.to_uppercase()).collect())
}

/// Masters needed by records not yet posted, with the group each would get, or the reason it has none.
fn masters_plan(c: &rusqlite::Connection) -> Result<Value, String> {
    let used = masters::ledgers_in_use(c)?;
    let (books, have) = books_have(c);
    let x = masters::ctx(c)?;
    let rows: Vec<Value> = used
        .iter()
        .map(|n| {
            let exists = have.contains(&n.to_uppercase());
            match masters::need_for(&x, n) {
                Ok(nd) => {
                    let mut j = nd.json();
                    j["exists"] = json!(exists);
                    j["zoho_name"] = json!(coa::zoho_type_name(&nd.zoho));
                    j
                }
                Err(e) => json!({"name": n, "exists": exists, "group": "", "zoho_type": "", "basis": "", "error": e}),
            }
        })
        .collect();
    Ok(json!({"books": books, "list_size": have.len(), "rows": rows}))
}
```

**How it works, part by part:**
1. `["/api/coa/", ...].iter().any(|p| path.starts_with(p))` — A list of prefixes; `any` is true if at least one matches. The router in `main.rs` calls this before `v5::route`.
2. `list.into_iter().map(|x| x.0.to_uppercase()).collect()` — Build a `HashSet` of upper-case names for quick yes/no lookups; `x.0` is the first part of a (name, group) pair.
3. `/// Masters needed ...` — `///` is a documentation comment; tools show it as help text.
4. `match masters::need_for(&x, n) { Ok(nd) => {...} Err(e) => json!({...}) }` — `Ok` means a group was found. `Err` is shown to the person as a reason, not hidden.
5. `let mut j = nd.json(); j["exists"] = json!(exists);` — Index a JSON object by key to add a field.
6. `coa::zoho_type_name(&nd.zoho)` — Turns a Zoho type code into the label shown on screen.

**To change it safely:**
- A new path prefix must be added to `handles`, or `v3::route` answers 'No route'.
- The `masters` module decides groups; this file only presents them.

### v5.rs: masters_create (lines 41–84)

**Purpose:** `// create missing ledger masters in Tally; if Tally is down, write an XML file for a manual import`

**Flow:**
```text
ledgers in use (optionally only some) ──► Tally ledger list
   │ answered ──► save list, have = names
   │ "CONNECT" error ──► down = true, have = last saved list
   │ other error ──► stop
   ▼
plan(used, have) ──► nothing needed? ──► message
   │
   ▼
build XML envelope ──► Tally up? ──► post ──► parse reply ──► refresh list ──► audit ──► counts
   │ down
   ▼
write tally_masters_<stamp>.xml in outbox ──► audit ──► "import it in Tally" message
```

**Code (verbatim, lines 41–84 of v5.rs):**
```rust
pub fn masters_create(app: &App, only: &[String]) -> Result<Value, String> {
    let c = app.c()?;
    let mut used = masters::ledgers_in_use(c)?;
    if !only.is_empty() {
        used.retain(|n| only.iter().any(|o| o.eq_ignore_ascii_case(n)));
    }
    let (host, port, u16) = (db::meta_get(c, "tally_host"), db::meta_get(c, "tally_port"), db::meta_get(c, "tally_encoding") == "utf16");
    let company = app.company();
    let mut down = false;
    let have: HashSet<String> = match tally::ledgers(&host, &port, &company, u16) {
        Ok(list) => {
            masters::save_tally_list(c, &list, "tally")?;
            list.iter().map(|x| x.0.to_uppercase()).collect()
        }
        Err(e) if e.starts_with("CONNECT") => {
            down = true;
            masters::tally_have(c)
        }
        Err(e) => return Err(e),
    };
    let (needs, bad) = masters::plan(c, &used, &have)?;
    if needs.is_empty() {
        return Ok(json!({"sent": 0, "created": 0, "unresolved": bad, "message": if have.is_empty() { "No ledger list: fetch it in S2 or import a Tally masters XML in C3" } else { "Every ledger in use is already in Tally" }}));
    }
    let env = tally::envelope_vouchers(&company, &needs.iter().map(masters::tally_xml).collect::<String>());
    if !down {
        match tally::post_raw(&host, &port, &env, 60, u16) {
            Ok(raw) => {
                let r = tally::parse_resp(&raw);
                if let Ok(list) = tally::ledgers(&host, &port, &company, u16) {
                    masters::save_tally_list(c, &list, "tally")?;
                }
                app.audit("masters.create", &format!("{} master(s): created {} errors {} {}", needs.len(), r.created, r.errors, r.line_error))?;
                return Ok(json!({"sent": needs.len(), "created": r.created, "errors": r.errors, "message": r.line_error, "masters": needs.iter().map(|n| n.json()).collect::<Vec<_>>(), "unresolved": bad}));
            }
            Err(e) if e.starts_with("CONNECT") => {}
            Err(e) => return Err(e),
        }
    }
    let fname = format!("tally_masters_{}.xml", chrono::Local::now().format("%Y%m%d_%H%M%S"));
    std::fs::write(app.outbox()?.join(&fname), env.as_bytes()).map_err(es)?;
    app.audit("masters.export", &format!("Tally offline; {} master(s) written to {fname} sha256 {}", needs.len(), db::sha256_hex(env.as_bytes())))?;
    Ok(json!({"sent": 0, "created": 0, "file": fname, "masters": needs.iter().map(|n| n.json()).collect::<Vec<_>>(), "unresolved": bad, "message": format!("Tally not reachable: {} master(s) saved as {fname}. Import it in TallyPrime (Import > Masters), then post.", needs.len())}))
}
```

**How it works, part by part:**
1. `let (host, port, u16) = (...)` — Three values unpacked at once. `u16` here is just a variable name for 'UTF-16 encoding wanted' (a bool), not the number type.
2. `let have: HashSet<String> = match tally::ledgers(...) { Ok(list) => {...} Err(e) if e.starts_with("CONNECT") => {...} Err(e) => return Err(e), };` — A `match` that gives a value. The guard `if` separates 'cannot reach Tally' (carry on offline) from a real error.
3. `masters::plan(c, &used, &have)?` — Returns `(needs, bad)`: masters to create, and ledgers whose group could not be decided.
4. `tally::envelope_vouchers(&company, &needs.iter().map(masters::tally_xml).collect::<String>())` — Turn each master into XML text, join the texts into one string, wrap in Tally's envelope. `map(masters::tally_xml)` passes a function by name.
5. `tally::post_raw(&host, &port, &env, 60, u16)` — One HTTP post to Tally with a 60-second limit.
6. `Err(e) if e.starts_with("CONNECT") => {}` — If Tally disappears during the post, fall out of the `if` and take the file route below.
7. `std::fs::write(app.outbox()?.join(&fname), env.as_bytes())` — Saves the same XML to the outbox so the person can import it by hand (TallyPrime: Import > Masters).
8. `sha256 {}", ..., db::sha256_hex(env.as_bytes())` — The audit line carries the file's hash.

**To change it safely:**
- Order of work: masters first, vouchers after. `/api/tally/party_masters` in v3.rs calls this with party names.
- The `message` text is shown to the user; keep it explicit about the file name and what to do next.

### v5.rs: NOT_BOOKED, BOOKABLE_COUNT and books_from_2b (lines 86–116)

**Purpose:** `// book GSTR-2B invoices missing from the purchase register as purchase documents (reverse-engineered accounting)`

**Flow:**
```text
GSTR-2B documents not matched to a purchase (same GSTIN, number, type)
   │ not reverse-charge (those need a journal); optionally ITC available only
   ▼
count todo and rcm ──► todo = 0? ──► "already booked"
   │
   ▼
new import batch ──► INSERT ... SELECT copies each 2B row as a purchase
   (party from earlier purchases of that GSTIN, else 2B party; default purchase ledger)
   ▼
audit ──► {booked, batch, rcm_left}
```

**Code (verbatim, lines 86–116 of v5.rs):**
```rust
const NOT_BOOKED: &str = "g.kind='gstr2b' AND NOT EXISTS (SELECT 1 FROM doc p WHERE p.kind='purchase' AND p.gstin=g.gstin AND p.doc_norm=g.doc_norm AND p.doc_type=g.doc_type)";
const BOOKABLE_COUNT: &str = "SELECT COUNT(*) FROM doc g WHERE g.kind='gstr2b' AND g.rcm=0 AND g.itc_avl=1 AND NOT EXISTS (SELECT 1 FROM doc p WHERE p.kind='purchase' AND p.gstin=g.gstin AND p.doc_norm=g.doc_norm AND p.doc_type=g.doc_type)";

/// Reverse-engineered accounting: GSTR-2B invoices that are not in the purchase register become purchase
/// documents (party from the books if known, default purchase ledger), ready for P5 and posting. Reverse-charge
/// invoices stay out (they need a journal); ITC-not-available invoices stay out unless asked.
fn books_from_2b(app: &App, itc_only: bool) -> Result<Value, String> {
    let c = app.c()?;
    let cond = format!("{NOT_BOOKED} AND g.rcm=0{}", if itc_only { " AND g.itc_avl=1" } else { "" });
    let todo: i64 = c.query_row(&format!("SELECT COUNT(*) FROM doc g WHERE {cond}"), [], |r| r.get(0)).map_err(es)?;
    let rcm: i64 = c.query_row(&format!("SELECT COUNT(*) FROM doc g WHERE {NOT_BOOKED} AND g.rcm=1"), [], |r| r.get(0)).map_err(es)?;
    if todo == 0 {
        return Ok(json!({"booked": 0, "rcm_left": rcm, "message": "Every GSTR-2B invoice is already in the purchase register"}));
    }
    c.execute("INSERT INTO import_batch(ts,actor,kind,file_name,sha256,rows_read,rows_skipped,notes,status,via) VALUES(?1,?2,'purchase','GSTR-2B into books','',?3,0,'Purchases booked from GSTR-2B (reverse-engineered accounting)','ok','gstr2b')", rusqlite::params![db::now(), app.actor, todo]).map_err(es)?;
    let bid = c.last_insert_rowid();
    let led = db::meta_get(c, "led_purchase");
    let n = c
        .execute(
            &format!(
                "INSERT INTO doc(batch_id,kind,src_row,gstin,pan,party,doc_no,doc_norm,doc_date,doc_type,pos,rate,taxable,igst,cgst,sgst,cess,total,rcm,itc_avl,ledger,sec,hsn,qty,uqc,period,orig,note,lines,via)
                 SELECT ?1,'purchase',g.src_row,g.gstin,g.pan,COALESCE((SELECT p.party FROM doc p WHERE p.gstin=g.gstin AND p.kind='purchase' AND p.party<>'' ORDER BY p.id DESC LIMIT 1),g.party),
                 g.doc_no,g.doc_norm,g.doc_date,g.doc_type,g.pos,g.rate,g.taxable,g.igst,g.cgst,g.sgst,g.cess,g.total,g.rcm,g.itc_avl,?2,g.sec,g.hsn,g.qty,g.uqc,g.period,g.orig,'from GSTR-2B '||COALESCE(g.period,''),g.lines,'gstr2b'
                 FROM doc g WHERE {cond}"
            ),
            rusqlite::params![bid, led],
        )
        .map_err(es)?;
    app.audit("books.from_2b", &format!("{n} purchase document(s) booked from GSTR-2B in batch {bid}; {rcm} reverse-charge invoice(s) left for a journal{}", if itc_only { "; ITC-not-available invoices left out" } else { "" }))?;
    Ok(json!({"booked": n, "batch": bid, "rcm_left": rcm, "message": format!("{n} purchase document(s) booked from GSTR-2B. Map ledgers in P5, then post from P2.")}))
}
```

**How it works, part by part:**
1. `const NOT_BOOKED: &str = "...";` — A text constant holding a SQL fragment, reused in three queries so they always agree.
2. `format!("{NOT_BOOKED} AND g.rcm=0{}", if itc_only { ... } else { "" })` — `{NOT_BOOKED}` inside `format!` inserts the named constant. The `if` expression adds the ITC condition or nothing.
3. `c.query_row(&format!("SELECT COUNT(*) ..."), [], |r| r.get(0))` — `[]` means no parameters. Result is typed by the variable `todo: i64`.
4. `let bid = c.last_insert_rowid();` — The id of the batch row just created, to tag each new document.
5. `INSERT INTO doc(...) SELECT ?1,'purchase',g.src_row,... FROM doc g WHERE {cond}` — One SQL statement copies all rows. `COALESCE((SELECT p.party ...),g.party)` prefers the party name used before for that GSTIN.
6. `rusqlite::params![bid, led]` — `led` is the default purchase ledger from settings (`led_purchase`).

**To change it safely:**
- `via='gstr2b'` marks these rows; `/api/books/status` counts them.
- RCM invoices are deliberately left out; a journal is needed and is a manual step.

### v5.rs: search (lines 118–150)

**Purpose:** `// one search over documents, bank rows, queries, rules and ledgers`

**Flow:**
```text
text (≥2 chars) ──► LIKE pattern; number? also paise amount
   │
   ▼
documents (8) ──► bank rows (8) ──► queries (5) ──► rules (5) ──► ledgers (5)
   each hit: {ref screen, kind, label, detail, text to put in that screen's filter}
```

**Code (verbatim, lines 118–150 of v5.rs):**
```rust
/// Global search for the Ctrl+K / Ctrl+F bar: documents, bank rows, queries, rules and ledgers of the open
/// client. Words match with LIKE; a number also matches amounts in rupees. Each hit names the screen to open
/// and the text to put in that screen's filter.
fn search(c: &rusqlite::Connection, q: &str) -> Result<Value, String> {
    let t = q.trim();
    if t.len() < 2 {
        return Ok(json!([]));
    }
    let like = format!("%{t}%");
    let amt: i64 = t.replace(',', "").parse::<f64>().map(|f| (f * 100.0).round() as i64).unwrap_or(-1);
    let money = |p: i64| crate::money(p);
    let mut out: Vec<Value> = vec![];
    for r in qj(c, "SELECT kind, doc_no, party, gstin, doc_date, total FROM doc WHERE kind IN ('sales','purchase') AND (party LIKE ?1 OR doc_no LIKE ?1 OR gstin LIKE ?1 OR total=?2) ORDER BY doc_date DESC LIMIT 8", &[&like, &amt])? {
        let refp = if s(&r, "kind") == "sales" { "P1" } else { "P2" };
        out.push(json!({"ref": refp, "kind": if refp == "P1" { "Sale" } else { "Purchase" }, "label": format!("{} · {}", s(&r, "doc_no"), s(&r, "party")), "detail": format!("{} · {}", s(&r, "doc_date"), money(i(&r, "total"))), "q": s(&r, "doc_no")}));
    }
    for r in qj(c, "SELECT account, txn_date, narr, ledger, debit, credit FROM bank WHERE narr LIKE ?1 OR ledger LIKE ?1 OR reference LIKE ?1 OR COALESCE(utr,'') LIKE ?1 OR debit=?2 OR credit=?2 ORDER BY txn_date DESC LIMIT 8", &[&like, &amt])? {
        let filt = if amt > 0 && !s(&r, "narr").to_lowercase().contains(&t.to_lowercase()) { format!("={}", t.replace(',', "")) } else { t.to_string() };
        out.push(json!({"ref": "B1", "kind": "Bank", "account": s(&r, "account"), "label": s(&r, "narr"), "detail": format!("{} · {} · {} · {}", s(&r, "account"), s(&r, "txn_date"), money(i(&r, "debit") + i(&r, "credit")), s(&r, "ledger")), "q": filt}));
    }
    for r in qj(c, "SELECT id, text, reply, status FROM query WHERE text LIKE ?1 OR COALESCE(reply,'') LIKE ?1 LIMIT 5", &[&like])? {
        out.push(json!({"ref": "Q1", "kind": "Query", "label": format!("Q{} · {}", i(&r, "id"), s(&r, "text").chars().take(80).collect::<String>()), "detail": s(&r, "status"), "q": t}));
    }
    for r in qj(c, "SELECT code, pattern, ledger FROM rule WHERE pattern LIKE ?1 OR ledger LIKE ?1 OR code LIKE ?1 LIMIT 5", &[&like])? {
        out.push(json!({"ref": "L1", "kind": "Rule", "label": format!("{} · {} → {}", s(&r, "code"), s(&r, "pattern"), s(&r, "ledger")), "detail": "", "q": t}));
    }
    let tl = t.to_lowercase();
    let (_, list) = coa::books_list(c);
    for (n, g) in list.iter().filter(|x| x.0.to_lowercase().contains(&tl)).take(5) {
        out.push(json!({"ref": "C3", "kind": "Ledger", "label": n, "detail": g, "q": t}));
    }
    Ok(json!(out))
}
```

**How it works, part by part:**
1. `let like = format!("%{t}%");` — `%` is the SQL wildcard: match anywhere in the text.
2. `t.replace(',', "").parse::<f64>().map(|f| (f * 100.0).round() as i64).unwrap_or(-1)` — Turn `1,234.50` into 123450 paise; -1 when the text is not a number, so no amount can match.
3. `let money = |p: i64| crate::money(p);` — A small closure used for display.
4. `for r in qj(c, "SELECT ...", &[&like, &amt])? {` — Loop straight over the rows returned. `&[&like, &amt]` lists the parameters; `?1` is the text and `?2` the amount.
5. `let refp = if s(&r, "kind") == "sales" { "P1" } else { "P2" };` — Screen codes: P1 sales, P2 purchases, B1 bank, Q1 queries, L1 rules, C3 ledgers.
6. `format!("={}", t.replace(',', ""))` — When the match was by amount, the filter text starts with `=` so the bank screen filters by exact amount.
7. `s(&r, "text").chars().take(80).collect::<String>()` — First 80 characters (not bytes, so no cut inside a letter).
8. `list.iter().filter(|x| x.0.to_lowercase().contains(&tl)).take(5)` — Ledger names from the client's chart containing the text; `take(5)` caps the count.

**To change it safely:**
- The front end opens `ref` and sets the screen's filter to `q`; keep both keys.
- The Ctrl+K and Ctrl+F bar calls this route through `/api/search`.

### v5.rs: route: setup and suggestion routes (lines 152–187)

**Purpose:** `// suggest ledgers from the library, list groups, filter the library, run the learner self-test, search, guess a group`

**Flow:**
```text
request helpers: bj() body JSON   ok() JSON reply   qs("key") query value or ""
GET coa/suggest ──► limit 1..30 ──► coa::suggest
GET coa/groups ──► books (query or stored) ──► groups
GET coa/library ──► clean(filter) ──► filter built-in LEDGERS by name or group
GET learner/suggest_test ──► coa::learning_test
GET search ──► search
GET coa/guess ──► (tally group, zoho type, why)
```

**Code (verbatim, lines 152–187 of v5.rs):**
```rust
pub fn route(app: &mut App, method: &str, path: &str, q: &HashMap<String, String>, body: &[u8]) -> Result<Out, String> {
    let bj = || -> Result<Value, String> {
        if body.is_empty() {
            Ok(json!({}))
        } else {
            serde_json::from_slice(body).map_err(|e| format!("Bad request body: {e}"))
        }
    };
    let ok = |v: Value| Ok(Out::J(v));
    let qs = |k: &str| q.get(k).cloned().unwrap_or_default();
    match (method, path) {
        // ---------------------------------------------------------------- suggestions and library
        ("GET", "/api/coa/suggest") => {
            let lim = qs("limit").parse().unwrap_or(8usize).clamp(1, 30);
            ok(json!(coa::suggest(app.c()?, &qs("q"), &qs("ctx"), lim, true)))
        }
        ("GET", "/api/coa/groups") => {
            let books = if qs("books").is_empty() { app.c().map(|c| db::meta_get(c, "books")).unwrap_or_default() } else { qs("books") };
            ok(json!({"books": books, "groups": coa::groups_json(&books)}))
        }
        ("GET", "/api/coa/library") => {
            let f = crate::classify::clean(&qs("q"));
            let rows: Vec<Value> = crate::coa_data::LEDGERS
                .iter()
                .filter(|l| f.is_empty() || crate::classify::clean(l.0).contains(&f) || crate::classify::clean(l.1).contains(&f))
                .map(|l| json!({"name": l.0, "tally_group": l.1, "zoho_type": l.2, "zoho_name": coa::zoho_type_name(l.2), "keywords": l.3}))
                .collect();
            ok(json!({"n": crate::coa_data::LEDGERS.len(), "rows": rows}))
        }
        ("GET", "/api/learner/suggest_test") => ok(coa::learning_test(app.c()?)),
        ("GET", "/api/search") => ok(search(app.c()?, &qs("q"))?),
        ("GET", "/api/coa/guess") => {
            let (g, z, why) = coa::guess(&qs("name")).unwrap_or_default();
            ok(json!({"tally_group": g, "zoho_type": z, "basis": why}))
        }
        ("GET", "/api/bank/profiles") => ok(json!(firm::profiles()?)),
```

**How it works, part by part:**
1. `let qs = |k: &str| q.get(k).cloned().unwrap_or_default();` — A closure returning the query-string value or empty text.
2. `qs("limit").parse().unwrap_or(8usize).clamp(1, 30)` — Parse to an unsigned number (`usize`), 8 if bad, then force into 1..=30.
3. `crate::coa_data::LEDGERS.iter().filter(...).map(|l| json!({...})).collect()` — `LEDGERS` is a built-in table of tuples: name, Tally group, Zoho type, keywords. `l.0`, `l.1` read tuple parts.
4. `coa::guess(&qs("name")).unwrap_or_default()` — A tuple of three texts, empty when nothing is guessed.
5. `firm::profiles()?` — Bank profiles come from the firm-wide database (`firm.rs`), not from one client.

**To change it safely:**
- Library entries live in `coa_data.rs`. The `learning_test` route is the app's self-learning check from the 0.5 plan.

### v5.rs: route: query/apply (lines 188–209)

**Purpose:** `// apply a client reply to the bank row, and to look-alike Suspense rows when the query is a B2 "same narration" query`

**Flow:**
```text
query id ──► query row ──► bank row (else error)
   │
   ▼
list = [that row]; B2 query? add Suspense rows with same direction and same memory key
   │
   ▼
vtype default: Payment (debit) or Receipt ──► bank_set(list, ledger, vtype)
   │
   ▼
query closed ──► audit ──► {updated, new_proposals}
```

**Code (verbatim, lines 188–209 of v5.rs):**
```rust
        // ---------------------------------------------------------------- client replies to ledgers
        ("POST", "/api/query/apply") => {
            let b = bj()?;
            let c = app.c()?;
            let q = qj(c, "SELECT * FROM query WHERE id=?1", &[&i(&b, "id")])?.pop().ok_or("Query not found")?;
            let row = qj(c, "SELECT id, narr, debit FROM bank WHERE id=?1", &[&i(&q, "ref_id")])?.pop().ok_or("This query is not about a bank row")?;
            let dr = i(&row, "debit") > 0;
            let key = crate::classify::memory_key(&s(&row, "narr"));
            let mut list = vec![i(&row, "id")];
            if s(&q, "source") == "B2" && !key.is_empty() {
                for r in qj(c, "SELECT id, narr, debit FROM bank WHERE ledger='Suspense' AND status NOT IN ('posted','exported','confirmed_posted','unknown','paired')", &[])? {
                    if (i(&r, "debit") > 0) == dr && crate::classify::memory_key(&s(&r, "narr")) == key && !list.contains(&i(&r, "id")) {
                        list.push(i(&r, "id"));
                    }
                }
            }
            let vt = if s(&b, "vtype").is_empty() { if dr { "Payment".to_string() } else { "Receipt".to_string() } } else { s(&b, "vtype") };
            let (n, props) = crate::bank_set(app, &list, &s(&b, "ledger"), &vt)?;
            c.execute("UPDATE query SET status='closed' WHERE id=?1", [i(&q, "id")]).map_err(es)?;
            app.audit("query.apply", &format!("Q{}: client reply applied, {n} row(s) -> {}", i(&q, "id"), s(&b, "ledger")))?;
            ok(json!({"updated": n, "new_proposals": props}))
        }
```

**How it works, part by part:**
1. `let q = qj(...)?.pop().ok_or("Query not found")?;` — Take the only row or return an error.
2. `crate::classify::memory_key(&s(&row, "narr"))` — A cleaned version of the narration that ignores numbers and dates, so look-alikes share a key.
3. `(i(&r, "debit") > 0) == dr && ... && !list.contains(&i(&r, "id"))` — Same direction, same key, not already in the list.
4. `let vt = if s(&b, "vtype").is_empty() { if dr {...} else {...} } else { s(&b, "vtype") };` — Nested `if` expressions; each gives a `String`.
5. `crate::bank_set(app, &list, &s(&b, "ledger"), &vt)?` — The one function that sets ledgers on bank rows, so locks and rule proposals apply the same way as manual edits.

**To change it safely:**
- The 'new_proposals' count tells the screen that a rule proposal was created by the learner.

### v5.rs: route: books status, from_2b and the ledger map (lines 210–259)

**Purpose:** `// show return-booking counts, book GSTR-2B, and manage the rate-wise ledger map`

**Flow:**
```text
GET books/status ──► five counts
POST books/from_2b ──► itc_only (default true) ──► books_from_2b
GET map?kind ──► overview (sales or purchase)
POST map/save ──► rows ──► ledmap::save
POST map/apply ──► kind must be sales|purchase ──► ledmap::apply(overwrite?)
POST map/template/save ──► client map ──► firm template
POST map/template/load ──► firm template ──► this client
```

**Code (verbatim, lines 210–259 of v5.rs):**
```rust
        // ---------------------------------------------------------------- returns into books
        ("GET", "/api/books/status") => {
            let c = app.c()?;
            let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
            ok(json!({
                "g1_sales": n("SELECT COUNT(*) FROM doc d JOIN import_batch b ON b.id=d.batch_id WHERE d.kind='sales' AND b.kind='gstr1'"),
                "g1_other": n("SELECT COUNT(*) FROM doc WHERE kind IN ('g1sum','g1amend')"),
                "b2b": n("SELECT COUNT(*) FROM doc WHERE kind='gstr2b'"),
                "b2b_booked": n("SELECT COUNT(*) FROM doc WHERE kind='purchase' AND via='gstr2b'"),
                "b2b_open": n(BOOKABLE_COUNT),
            }))
        }
        ("POST", "/api/books/from_2b") => {
            let b = bj()?;
            ok(books_from_2b(app, b.get("itc_only").and_then(|x| x.as_bool()).unwrap_or(true))?)
        }
        // ---------------------------------------------------------------- rate-wise ledger map
        ("GET", "/api/map") => ok(ledmap::overview(app.c()?, if qs("kind") == "purchase" { "purchase" } else { "sales" })?),
        ("POST", "/api/map/save") => {
            let b = bj()?;
            let rows = b.get("rows").and_then(|a| a.as_array()).cloned().unwrap_or_default();
            ok(json!({"saved": ledmap::save(app, &s(&b, "kind"), &rows)?}))
        }
        ("POST", "/api/map/apply") => {
            let b = bj()?;
            let kind = s(&b, "kind");
            if kind != "sales" && kind != "purchase" {
                return Err("kind must be sales or purchase".into());
            }
            ok(ledmap::apply(app, &kind, b.get("overwrite").and_then(|x| x.as_bool()).unwrap_or(false))?)
        }
        ("POST", "/api/map/template/save") => {
            let b = bj()?;
            let kind = s(&b, "kind");
            let rows = qj(app.c()?, "SELECT * FROM ledger_map WHERE kind=?1", &[&kind])?;
            if rows.is_empty() {
                return Err("No map lines saved for this client yet".into());
            }
            ok(json!({"saved": firm::save_template(app, &kind, &rows)?}))
        }
        ("POST", "/api/map/template/load") => {
            let b = bj()?;
            let kind = s(&b, "kind");
            let t = firm::map_template(&kind)?;
            if t.is_empty() {
                return Err("The firm has no template for this kind yet".into());
            }
            let n = ledmap::save(app, &kind, &t)?;
            ok(json!({"loaded": n}))
        }
```

**How it works, part by part:**
1. `let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);` — A closure that runs any count query; a failure counts as 0.
2. `ok(json!({ "g1_sales": n("..."), ... }))` — Five counts: sales loaded from GSTR-1, other GSTR-1 rows, GSTR-2B rows, purchases booked from 2B, and 2B still open.
3. `if qs("kind") == "purchase" { "purchase" } else { "sales" }` — Anything but `purchase` is treated as `sales`.
4. `b.get("rows").and_then(|a| a.as_array()).cloned().unwrap_or_default()` — Read a JSON list safely: missing or wrong type gives an empty list.
5. `if kind != "sales" && kind != "purchase" { return Err(...); }` — `return Err(...)` leaves the whole function at once.
6. `firm::save_template(app, &kind, &rows)?` — Firm templates sit beside the app (all clients); client maps sit in the workspace.

**To change it safely:**
- The map links a GST rate (5%, 18%, 28% ...) to a sales or purchase ledger, like output-tax ledgers by rate.

### v5.rs: route: global rules (lines 260–282)

**Purpose:** `// firm-wide classification rules: list, save, toggle, switch off for one client, share, adopt, test`

**Flow:**
```text
save / toggle / client-off / adopt ──► change rule ──► reclassify bank rows if a client is open
share ──► copy a client rule to the firm file
test ──► apply a rule to sample text
```

**Code (verbatim, lines 260–282 of v5.rs):**
```rust
        // ---------------------------------------------------------------- global rules
        ("GET", "/api/global/rules") => ok(firm::list(app)?),
        ("POST", "/api/global/rule/save") => {
            let r = firm::save(app, &bj()?)?;
            let n = if app.conn.is_some() { crate::reclassify(app)? } else { 0 };
            ok(json!({"id": r["id"], "reclassified": n}))
        }
        ("POST", "/api/global/rule/toggle") => {
            firm::toggle(app, i(&bj()?, "id"))?;
            let n = if app.conn.is_some() { crate::reclassify(app)? } else { 0 };
            ok(json!({"reclassified": n}))
        }
        ("POST", "/api/global/rule/client") => {
            let b = bj()?;
            firm::client_off(app, i(&b, "id"), b.get("off").and_then(|x| x.as_bool()).unwrap_or(true))?;
            ok(json!({"reclassified": crate::reclassify(app)?}))
        }
        ("POST", "/api/global/share") => ok(firm::share(app, i(&bj()?, "id"))?),
        ("POST", "/api/global/adopt") => {
            let r = firm::adopt(app, i(&bj()?, "id"))?;
            ok(json!({"rule_id": r["rule_id"], "reclassified": crate::reclassify(app)?}))
        }
        ("POST", "/api/global/test") => ok(crate::rule_test(app.c()?, &bj()?)?),
```

**How it works, part by part:**
1. `let n = if app.conn.is_some() { crate::reclassify(app)? } else { 0 };` — Global rules can be edited with no client open (`conn` is `None`), so reclassifying only happens when there is a workspace.
2. `b.get("off").and_then(|x| x.as_bool()).unwrap_or(true)` — Read a true/false flag; default true.
3. `json!({"id": r["id"], "reclassified": n})` — Copies one field from a JSON value into a new one.
4. `firm::adopt(app, i(&bj()?, "id"))?` — Calling `bj()?` inside the argument list parses the body and reads `id` in one line.

**To change it safely:**
- Global rules live in the firm folder (`firm.rs`), a client rule is a row in that client's `rule` table. A client can switch a global rule off for itself without changing others.

### v5.rs: route: masters group, create, and Tally XML import (lines 283–324)

**Purpose:** `// set a ledger's group, create masters, and read a Tally masters XML when Tally is not live`

**Flow:**
```text
masters/group ──► name needed ──► both blank? delete ──► else validate Tally group / Zoho type
        ──► Zoho type missing? derive from group ──► UPSERT ledger_group ──► audit
masters/create ──► names list ──► masters_create
tally/import_masters ──► parse XML ──► empty? error with Tally steps
        ──► save list as 'file <name>' ──► books = tally ──► audit
```

**Code (verbatim, lines 283–324 of v5.rs):**
```rust
        // ---------------------------------------------------------------- masters
        ("GET", "/api/masters/plan") => ok(masters_plan(app.c()?)?),
        ("POST", "/api/masters/group") => {
            let b = bj()?;
            let c = app.c()?;
            let (name, g, mut z) = (s(&b, "name").trim().to_string(), s(&b, "tally_group"), s(&b, "zoho_type"));
            if name.is_empty() {
                return Err("Give the ledger name".into());
            }
            if g.is_empty() && z.is_empty() {
                c.execute("DELETE FROM ledger_group WHERE name=?1", [&name]).map_err(es)?;
            } else {
                if !g.is_empty() && !coa::tally_group_ok(&g) {
                    return Err(format!("'{g}' is not a TallyPrime group"));
                }
                if !z.is_empty() && !coa::zoho_type_ok(&z) {
                    return Err(format!("'{z}' is not a Zoho Books account type"));
                }
                if z.is_empty() {
                    z = coa::tally_to_zoho(&g).to_string();
                }
                c.execute("INSERT INTO ledger_group(name,tally_group,zoho_type,source,updated) VALUES(?1,?2,?3,'person',?4) ON CONFLICT(name) DO UPDATE SET tally_group=excluded.tally_group,zoho_type=excluded.zoho_type,source='person',updated=excluded.updated", rusqlite::params![name, g, z, db::now()]).map_err(es)?;
            }
            app.audit("masters.group", &format!("{name}: Tally group '{g}', Zoho type '{z}'"))?;
            ok(json!({}))
        }
        ("POST", "/api/masters/create") => {
            let b = bj()?;
            let only: Vec<String> = b.get("names").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            ok(masters_create(app, &only)?)
        }
        ("POST", "/api/tally/import_masters") => {
            let list = masters::parse_masters_xml(body);
            if list.is_empty() {
                return Err("No ledgers found. Export from TallyPrime: Display More Reports > List of Accounts > Export (Alt+E), format XML.".into());
            }
            let c = app.c()?;
            masters::save_tally_list(c, &list, &format!("file {}", qs("name")))?;
            db::meta_set(c, "books", "tally").map_err(es)?;
            app.audit("tally.import_masters", &format!("{} ledgers read from {} (sha256 {})", list.len(), qs("name"), &db::sha256_hex(body)[..16]))?;
            ok(json!({"n": list.len()}))
        }
```

**How it works, part by part:**
1. `let (name, g, mut z) = (s(&b, "name").trim().to_string(), s(&b, "tally_group"), s(&b, "zoho_type"));` — `mut z` because the Zoho type may be filled in later.
2. `coa::tally_group_ok(&g)` — Only real TallyPrime groups are accepted; a typo is refused.
3. `coa::tally_to_zoho(&g).to_string()` — Default Zoho type derived from the Tally group.
4. `INSERT ... ON CONFLICT(name) DO UPDATE SET ...` — 'Upsert': insert, or update when the name exists.
5. `b.get("names").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())` — `filter_map` keeps only successful conversions: here, JSON items that are text.
6. `masters::parse_masters_xml(body)` — Reads the XML a person exports from TallyPrime (List of Accounts, Alt+E).
7. `&db::sha256_hex(body)[..16]` — First 16 hex characters of the file hash.

**To change it safely:**
- This is the 'import as XML if Tally fails' path from the 0.5 plan; the live path is `masters_create`.

### v5.rs: route: outbox download and list (lines 325–344)

**Purpose:** `// download a file from the outbox, list outbox files`

**Flow:**
```text
name ──► empty, slash, "..", or not .xml/.json? ──► error
   │ ok
   ▼
read outbox\<name> ──► download (xml or json MIME)
list ──► files with size, newest name first
```

**Code (verbatim, lines 325–344 of v5.rs):**
```rust
        // ---------------------------------------------------------------- outbox download
        ("GET", "/api/outbox/file") => {
            let name = qs("name");
            if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") || !(name.ends_with(".xml") || name.ends_with(".json")) {
                return Err("Give a file name from the outbox".into());
            }
            let bytes = std::fs::read(app.outbox()?.join(&name)).map_err(|_| "File not in the outbox".to_string())?;
            Ok(Out::File(if name.ends_with(".xml") { "application/xml" } else { "application/json" }, name, bytes))
        }
        ("GET", "/api/outbox/list") => {
            let dir = app.outbox()?;
            let mut v: Vec<Value> = std::fs::read_dir(&dir)
                .map(|rd| rd.flatten().filter(|e| e.path().is_file()).map(|e| json!({"name": e.file_name().to_string_lossy(), "bytes": e.metadata().map(|m| m.len()).unwrap_or(0)})).collect())
                .unwrap_or_default();
            v.sort_by_key(|x| std::cmp::Reverse(s(x, "name")));
            ok(json!({"folder": dir.to_string_lossy(), "files": v}))
        }
        _ => Err(format!("Unknown route {method} {path}")),
    }
}
```

**How it works, part by part:**
1. `name.contains(['/', '\\']) || name.contains("..")` — Blocks path tricks such as `..\..\secret`. The test at `api_test.py:416` checks this.
2. `!(name.ends_with(".xml") || name.ends_with(".json"))` — Only the two file types the app writes there.
3. `std::fs::read(app.outbox()?.join(&name)).map_err(|_| "File not in the outbox".to_string())?` — Any read problem becomes one plain message.
4. `Ok(Out::File(if name.ends_with(".xml") {...} else {...}, name, bytes))` — Pick the MIME type from the extension.

**To change it safely:**
- Never widen the checks: this route reads files from disk based on a name sent by the browser.

---

## prototype/src/portal.rs

**What it does:** Decides how GST return data reaches a client: by hand (`manual`), through a GST Suvidha Provider (`api`), or through an automated portal session (`browser`). The automated session opens a visible Chrome or Edge window, drives it over the Chrome DevTools protocol (CDP, a JSON-over-WebSocket control channel), and downloads GSTR-1 or GSTR-2B JSON files into a portal inbox.

**The office switch.** Automated access is off by default. It is a per-PC switch in `portal_switch.json` (struct `Office`). Turning it on needs two things: the operator ticks that they have read the GST portal's terms, and types a written-permission reference of at least 8 characters (for example a letter number and date). The switch records who turned it on or off and when, and each change is written to the audit chain. While it is off, the `browser` route is refused (`refusal`).

**What the operator does, and what the code never does.** The operator types the captcha, and the OTP when the portal asks for one, into VoucherFlow's own screen. The code takes a picture of the captcha element and shows it to the operator (`sign_in`). It then waits (`wait_answer`) for the typed answer and puts it in the page. VoucherFlow never reads, solves or guesses a captcha. The password is held in memory for one session and is never stored or logged. If the portal says the session was rejected, the code stops and refuses to sign in again for 45 minutes (`cooldown_minutes`).

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| imports, `TERMS_URL`, `NOTICE`, `ROUTES`, limits | 19–34 | Constants: the three routes, 30-day API cap, 5-minute captcha wait, 3 tries |
| `RECIPE` | 36–62 | Built-in selectors and page names, as JSON |
| `Office`, `office_path`, `office`, `save_office` | 66–85 | The per-PC office switch file |
| `route_of`, `today`, `refusal` | 87–114 | The client's route and why a route cannot be used |
| `route_state`, `audit_if_open` | 116–138 | State sent to the screen; audit only when a client is open |
| `St`, `Job`, `impl Job` | 142–192 | Shared session state, answer slot, stop flag |
| `JOB`, `running`, `session_view` | 194–208 | The one global session, and its view for the screen |
| `inbox`, `inbox_files`, `collect` | 212–264 | Portal inbox and import of downloaded files |
| `route` | 268–342 | The portal router (table below) |
| `recipe` | 344–352 | Built-in recipe plus the optional override file |
| `start` | 354–418 | Checks, then a background thread that runs the session |
| `Fail`, `Task`, `list`, `fy_of` | 422–462 | Error kinds, task data, helpers |
| `impl Task`: `base`, `blocked`, `guard`, `run`, `sign_in`, `fetch` | 464–618 | The session steps |
| `files_in`, `TILE_JS`, `FIND_JS` | 620–657 | Folder listing; two small JavaScript helpers run in the page |
| `Cdp`, `browser_exe` | 661–687 | Browser connection struct; find Chrome or Edge |
| `impl Cdp`: `launch`, `call`, `eval`, `eval_str`, `nav`, `find`, `wait_for`, `click`, `fill`, `text_of`, `select`, `shot` | 689–857 | The DevTools client |
| `impl Drop for Cdp` | 859–874 | Close the window and delete the temporary profile |
| `tests` | 876–891 | Two unit tests |

### Route table for portal.rs

| Method | Path | Purpose | Line |
|---|---|---|---|
| GET | /api/route | Office switch, client route, session and waiting files | 272 |
| POST | /api/route/office | Turn the office switch on or off | 273 |
| POST | /api/route/client | Choose manual, api or browser for this client | 298 |
| POST | /api/portal/start | Start a portal session (or a sign-in page check) | 322 |
| GET | /api/portal/session | Same state, polled by the screen | 323 |
| POST | /api/portal/answer | The operator's typed captcha or OTP | 324 |
| POST | /api/portal/stop | Ask the running session to stop | 333 |
| POST | /api/portal/collect | Import downloaded files from the portal inbox | 339 |

### portal.rs: imports and constants (lines 19–34)

**Purpose:** `// bring in libraries and fix the limits of the portal session`

**Flow:**
```text
use lines ──► names available in this file
constants ──► terms URL, notice text, routes, 30-day API cap, 300 s captcha wait, 3 tries
```

**Code (verbatim, lines 19–34 of portal.rs):**
```rust
use crate::{db, es, s, App, Out};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const TERMS_URL: &str = "https://www.gst.gov.in/policies/termsandconditions";
pub const NOTICE: &str = "Read the terms and conditions of the GST portal before you use the automated portal session. The terms treat automated access to the portal as unauthorised unless it is permitted.";
const ROUTES: [&str; 3] = ["manual", "api", "browser"];
const MAX_API_DAYS: i64 = 30;
const CAPTCHA_WAIT: Duration = Duration::from_secs(300);
const TRIES: usize = 3;
```

**How it works, part by part:**
1. `use crate::{db, es, s, App, Out};` — Names from other files of this program (`crate` means this program).
2. `use serde::{Deserialize, Serialize};` — Lets a struct be turned into JSON and back (`derive` below).
3. `use std::sync::atomic::{AtomicBool, Ordering};` — A true/false flag that several threads can read and write without a lock.
4. `use std::sync::{Arc, Mutex};` — `Mutex` = one thread at a time; `Arc` = shared ownership across threads.
5. `pub const TERMS_URL: &str = "...";` — A constant text, known at compile time. `&str` is a borrowed piece of text.
6. `const ROUTES: [&str; 3] = ["manual", "api", "browser"];` — A fixed-size array of three texts.
7. `const CAPTCHA_WAIT: Duration = Duration::from_secs(300);` — A `Duration` is a length of time.

**To change it safely:**
- `NOTICE` is shown on screen before anyone turns the switch on; keep its wording in line with the terms page.

### portal.rs: RECIPE (lines 36–62)

**Purpose:** `// the portal page selectors and names, kept as data so a portal change needs a file edit, not a new build`

**Flow:**
```text
RECIPE JSON ──► recipe(): parse, then overlay keys from portal_recipe.json (if present)
   ──► used by Task: urls, selectors, returns GSTR1/GSTR2B
```

**Code (verbatim, lines 36–62 of portal.rs):**
```rust
const RECIPE: &str = r##"{
 "base": "https://services.gst.gov.in",
 "login_path": "/services/login",
 "logout_path": "/services/logout",
 "dashboard_url": "https://return.gst.gov.in/returns/auth/dashboard",
 "user": ["#username"],
 "password": ["#user_pass"],
 "captcha_input": ["#captcha"],
 "captcha_img": ["#imgCaptcha", "xpath=//form//table//img"],
 "submit": ["text=LOGIN", "button[type=submit]", "input[type=submit]"],
 "error": [".err", ".alert-danger", ".text-danger"],
 "otp_input": ["#otp", "input[name*=otp i]", "input[id*=otp i]"],
 "otp_submit": ["text=VERIFY", "text=SUBMIT", "button[type=submit]"],
 "success_url": ["services/auth", "fowelcome"],
 "popups": ["xpath=//div[@id='caNumpopupV']//a[2]", "text=REMIND ME LATER"],
 "blocked_text": ["The requested URL was rejected", "Request Rejected"],
 "cooldown_minutes": 45,
 "fy": "select[name=fin]",
 "quarter": "select[name=quarter]",
 "month": "select[name=mon]",
 "search": ["text=SEARCH"],
 "pace_seconds": 3,
 "returns": {
  "GSTR2B": {"tile": ["GSTR-2B", "GSTR2B"], "not": ["QUARTERLY VIEW"], "json": ["text=GENERATE JSON FILE TO DOWNLOAD", "text=DOWNLOAD JSON", "text=JSON"], "ready": "click here to download"},
  "GSTR1": {"tile": ["GSTR-1", "GSTR1"], "not": ["GSTR-1A", "GSTR1A", "IFF"], "json": ["text=GENERATE JSON FILE TO DOWNLOAD", "text=JSON"], "ready": "click here to download"}
  }
}"##;
```

**How it works, part by part:**
1. `const RECIPE: &str = r##"{ ... }"##;` — A raw string: `r##"..."##` takes everything between, so quotes and backslashes need no escaping.
2. `"user": ["#username"]` — A list of selectors tried in order. `#username` is a CSS id.
3. `"captcha_img": ["#imgCaptcha", "xpath=//form//table//img"]` — Several ways to find the captcha picture; `xpath=` and `text=` are this program's own prefixes (see `FIND_JS`).
4. `"blocked_text": [...]` — Words on the page that mean the portal refused us.
5. `"cooldown_minutes": 45` — How long to stay away after a refusal.
6. `"returns": {"GSTR2B": {...}, "GSTR1": {...}}` — Per return: tile name words, words to exclude (`not`), buttons for the JSON, and the text of the ready link.

**To change it safely:**
- Selectors are guesses about someone else's website; the unit test `recipe_parses` (line 886) only checks the JSON is valid.
- An override file replaces whole top-level keys, not parts of a key.

### portal.rs: Office and the office switch file (lines 66–85)

**Purpose:** `// the per-PC switch: who enabled automated access, with which written reference, and when`

**Flow:**
```text
Office {enabled, reference, on_by, on_at, off_by, off_at, blocked_until}
portal_switch.json ──► read ──► Office (missing or bad → all defaults = off)
save_office ──► pretty JSON ──► file
```

**Code (verbatim, lines 66–84 of portal.rs):**
```rust
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Office {
    pub enabled: bool,
    /// Public Search Taxpayer (no login, operator types each captcha). Separate switch, OFF by default.
    pub public_search: bool,
    pub public_by: String,
    pub public_at: String,
    pub reference: String,
    pub on_by: String,
    pub on_at: String,
    pub off_by: String,
    pub off_at: String,
    pub blocked_until: String,
}

fn office_path(dir: &Path) -> PathBuf {
    dir.join("portal_switch.json")
}
```

> Beta 1.5: the office record has a new switch, `public_search`, off by default. It has its own `public_by` and `public_at` fields.

**How it works, part by part:**
1. `#[derive(Serialize, Deserialize, Default, Clone)]` — `derive` asks the compiler to write standard code: to/from JSON, a default value (empty text, `false`), and copying.
2. `pub struct Office { pub enabled: bool, ... }` — A struct groups named fields. All fields are text except `enabled`.
3. `fn office_path(dir: &Path) -> PathBuf { dir.join("portal_switch.json") }` — `Path` is a borrowed path, `PathBuf` an owned one. `join` adds a file name.
4. `std::fs::read_to_string(office_path(dir)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()` — If the file is missing or damaged, the result is the default: switch OFF. That is why 'off' is the safe default.
5. `std::fs::write(office_path(dir), serde_json::to_string_pretty(o).map_err(es)?).map_err(es)` — Write readable JSON; both steps may fail, both converted to text errors.

**To change it safely:**
- The file is per PC (in the data folder), not per client. Any new field must have a safe default under `#[derive(Default)]`.

### portal.rs: route_of, today and refusal (lines 87–114)

**Purpose:** `// which route the client uses and whether it may be used today`

**Flow:**
```text
client meta data_route ──► one of manual/api/browser? else manual
refusal(route):
  browser and office switch off ──► reason text (go to S1)
  api: api_until date ≥ today? ──► allowed
       past ──► "API access ended on <date>"   missing ──► "record the date"
  manual ──► allowed (None)
```

**Code (verbatim, lines 92–119 of portal.rs):**
```rust
pub fn route_of(app: &App) -> String {
    let r = app.meta("data_route");
    if ROUTES.contains(&r.as_str()) {
        r
    } else {
        "manual".into()
    }
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// Why `route` cannot be used now, or None.
pub fn refusal(app: &App, route: &str) -> Option<String> {
    match route {
        "browser" if !office(&app.dir).enabled => Some("The automated portal session is off for this office. Turn it on in S1 (office switch) with a written-permission reference. Until then use the manual route.".into()),
        "api" => {
            let until = app.meta("api_until");
            match chrono::NaiveDate::parse_from_str(&until, "%Y-%m-%d") {
                Ok(d) if d >= today() => None,
                Ok(_) => Some(format!("The client's API access ended on {until}. Ask the client to allow API access again and record the new date.")),
                Err(_) => Some("Record the date up to which the client allows API access (at most 30 days from today).".into()),
            }
        }
        _ => None,
    }
}
```

**How it works, part by part:**
1. `let r = app.meta("data_route"); if ROUTES.contains(&r.as_str()) { r } else { "manual".into() }` — `if` as an expression. `.into()` converts the text literal to an owned `String`.
2. `chrono::Local::now().date_naive()` — Today's date without a time or time zone.
3. `"browser" if !office(&app.dir).enabled => Some(...)` — A match arm with a guard: this branch applies only when the condition holds.
4. `match chrono::NaiveDate::parse_from_str(&until, "%Y-%m-%d") { Ok(d) if d >= today() => None, Ok(_) => Some(...), Err(_) => Some(...) }` — Three outcomes: still valid, expired, or no usable date. `Option<String>` gives `None` when nothing is wrong.
5. `_ => None,` — Any other route (manual) has no restriction.

**To change it safely:**
- `start` and `/api/route/client` both call `refusal`; add any new rule here so both agree.
- The 30-day cap on API access is checked when the date is recorded (route arm at line 298).

### portal.rs: route_state and audit_if_open (lines 116–138)

**Purpose:** `// build the JSON the screen shows for the data-route panel`

**Flow:**
```text
office + notice + terms + routes + session view
   │ client open? add: route, api_until, portal_user, refusal, browser_allowed,
   │                   files waiting, import sources (manual / portal_auto / ...)
   ▼
JSON for S1
```

**Code (verbatim, lines 121–143 of portal.rs):**
```rust
fn route_state(app: &App) -> Value {
    let o = office(&app.dir);
    let mut v = json!({"office": o, "notice": NOTICE, "terms_url": TERMS_URL, "routes": ROUTES, "max_api_days": MAX_API_DAYS, "session": session_view()});
    if app.conn.is_some() {
        let r = route_of(app);
        v["route"] = json!(r);
        v["api_until"] = json!(app.meta("api_until"));
        v["portal_user"] = json!(app.meta("portal_user"));
        v["refusal"] = json!(refusal(app, &r));
        v["browser_allowed"] = json!(o.enabled);
        v["waiting"] = json!(inbox_files(app).iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string()).collect::<Vec<_>>());
        if let Ok(c) = app.c() {
            v["sources"] = json!(crate::qj(c, "SELECT COALESCE(via,'manual') via, kind, COUNT(*) n FROM import_batch GROUP BY 1,2 ORDER BY 1,2", &[]).unwrap_or_default());
        }
    }
    v
}

fn audit_if_open(app: &App, action: &str, detail: &str) {
    if app.conn.is_some() {
        app.audit(action, detail).ok();
    }
}
```

**How it works, part by part:**
1. `let mut v = json!({"office": o, ...});` — `json!` can embed a struct that implements `Serialize`, such as `Office`.
2. `v["route"] = json!(r);` — Index assignment adds or changes a field.
3. `inbox_files(app).iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string()).collect::<Vec<_>>()` — File names of waiting files. `to_string_lossy` copes with odd characters in file names.
4. `SELECT COALESCE(via,'manual') via, kind, COUNT(*) n FROM import_batch GROUP BY 1,2` — How many import batches came by each route; `via` records the source.
5. `fn audit_if_open(...) { if app.conn.is_some() { app.audit(action, detail).ok(); } }` — The office switch works with no client open, so audit only when there is a workspace to hold the audit chain.

**To change it safely:**
- The office-switch change is thus audited only if a client is open; the switch file itself keeps `on_by` and `on_at`.

### portal.rs: St, Job and its methods (lines 142–192)

**Purpose:** `// shared state of the one running session, and the wait for a typed answer`

**Flow:**
```text
Job {
  st: state, message, captcha picture, asks ("captcha"/"otp"), log, files   (under a Mutex)
  answer: Option<String>   (the operator's typed text, under a Mutex)
  stop: AtomicBool         (operator pressed stop)
}
set(state,msg) ──► update, clear captcha unless waiting ──► add time-stamped log line
wait_answer ──► loop every 250 ms: stopped? ──► Err  | answer present? ──► take it
              ──► 5 minutes pass ──► Err
```

**Code (verbatim, lines 147–197 of portal.rs):**
```rust
#[derive(Default)]
struct St {
    state: String,
    message: String,
    captcha: String,
    asks: String,
    log: Vec<String>,
    files: Vec<String>,
    client: String,
    started: String,
}

struct Job {
    st: Mutex<St>,
    answer: Mutex<Option<String>>,
    stop: AtomicBool,
}

impl Job {
    fn set(&self, state: &str, msg: &str) {
        let mut g = self.st.lock().unwrap();
        g.state = state.into();
        g.message = msg.into();
        if state != "waiting_captcha" && state != "waiting_otp" {
            g.captcha.clear();
            g.asks.clear();
        }
        let line = format!("{} {}", chrono::Local::now().format("%H:%M:%S"), if msg.is_empty() { state } else { msg });
        g.log.push(line);
    }
    fn note(&self, msg: &str) {
        self.st.lock().unwrap().log.push(format!("{} {}", chrono::Local::now().format("%H:%M:%S"), msg));
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    /// Wait for the operator's typed answer (captcha or OTP).
    fn wait_answer(&self) -> Result<String, String> {
        let t = Instant::now();
        while t.elapsed() < CAPTCHA_WAIT {
            if self.stopped() {
                return Err("Stopped by the operator".into());
            }
            if let Some(a) = self.answer.lock().unwrap().take() {
                return Ok(a);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err("No answer typed within 5 minutes; the session closed".into())
    }
}
```

**How it works, part by part:**
1. `#[derive(Default)] struct St {...}` — `Default` lets `..Default::default()` fill unset fields with empty values.
2. `st: Mutex<St>` — The session state sits behind a lock, because the browser thread writes it while the HTTP thread reads it.
3. `let mut g = self.st.lock().unwrap();` — `lock()` waits for the lock; `unwrap()` stops the program if another thread panicked while holding it. `g` is a guard: the lock is released when `g` goes out of scope.
4. `if state != "waiting_captcha" && state != "waiting_otp" { g.captcha.clear(); ... }` — The captcha picture is kept only while the operator is being asked, then wiped.
5. `self.stop.load(Ordering::SeqCst)` — Read the stop flag. `SeqCst` is the strictest memory ordering: simplest to reason about.
6. `self.answer.lock().unwrap().take()` — `take()` removes the value from an `Option`, leaving `None`: the answer is used once.
7. `std::thread::sleep(Duration::from_millis(250));` — Wait a quarter second so the loop does not use the processor.

**To change it safely:**
- Only the operator's own typed text ever reaches `answer`, via `/api/portal/answer`. Nothing in this file reads the picture.

### portal.rs: JOB, running and session_view (lines 194–208)

**Purpose:** `// one global session slot, and a safe view of it for the screen`

**Flow:**
```text
JOB: Mutex<Option<Arc<Job>>> (one slot)
running() ──► the job, unless its state is done/failed/blocked/stopped
session_view() ──► idle, or state/message/captcha/asks/log/files
```

**Code (verbatim, lines 199–213 of portal.rs):**
```rust
static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);

fn running() -> Option<Arc<Job>> {
    JOB.lock().unwrap().clone().filter(|j| !matches!(j.st.lock().unwrap().state.as_str(), "done" | "failed" | "blocked" | "stopped"))
}

fn session_view() -> Value {
    match JOB.lock().unwrap().clone() {
        None => json!({"state": "idle"}),
        Some(j) => {
            let g = j.st.lock().unwrap();
            json!({"state": g.state, "message": g.message, "captcha": g.captcha, "asks": g.asks, "log": g.log, "files": g.files, "client": g.client, "started": g.started})
        }
    }
}
```

**How it works, part by part:**
1. `static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);` — A program-wide variable. `Option` = no session yet. `Arc` lets the HTTP thread and the browser thread both hold the job.
2. `.clone().filter(|j| !matches!(j.st.lock().unwrap().state.as_str(), "done" | "failed" | "blocked" | "stopped"))` — `clone()` copies the `Arc` pointer only. `matches!` tests a value against alternatives with `|`. `filter` keeps the job only if still active.
3. `None => json!({"state": "idle"})` — No session ever started.
4. `let g = j.st.lock().unwrap();` — The guard keeps the state still while the JSON is built.

**To change it safely:**
- Only one session may run at once; `start` checks `running()` first.

### portal.rs: inbox and inbox_files (lines 212–221)

**Purpose:** `// the folder where portal downloads wait, and the JSON or ZIP files in it`

**Flow:**
```text
client_root\portal_inbox\<client> ──► list files ──► keep .json and .zip ──► sort
```

**Code (verbatim, lines 217–226 of portal.rs):**
```rust
pub fn inbox(app: &App) -> PathBuf {
    app.client_root().join("portal_inbox").join(app.file.trim_end_matches(".vfw"))
}
fn inbox_files(app: &App) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(inbox(app))
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && !p.file_name().map(|n| n.to_string_lossy().starts_with("gstin_names_")).unwrap_or(false) && p.extension().map(|x| x == "json" || x == "zip").unwrap_or(false)).collect())
        .unwrap_or_default();
    v.sort();
    v
}
```

> Beta 1.5: files named `gstin_names_*.json` are not treated as returns. `gstin::collect` reads them. `inbox` is `pub` so that `gstin::collect` uses the same folder.

**How it works, part by part:**
1. `app.client_root().join("portal_inbox").join(app.file.trim_end_matches(".vfw"))` — The inbox is under the client's data folder (which the user can choose), one folder per workspace.
2. `p.extension().map(|x| x == "json" || x == "zip").unwrap_or(false)` — `extension()` is an `Option`; `map` tests it; missing extension counts as false.

**To change it safely:**
- Files stay here until the operator imports them; the session never imports by itself.

### portal.rs: collect (lines 223–264)

**Purpose:** `// import every waiting file through the normal import and tag the batch with its source`

**Flow:**
```text
each file in portal inbox
   │ zip? ──► read zip ──► each .json inside
   │ else  ──► the file itself
   ▼
crate::import(app, {name}, bytes)
   │ ok + batch id ──► import_batch.via = 'portal_auto' ──► audit
   │ error ──► reported, not hidden
   ▼
move source file to imported\ ──► list of results
```

**Code (verbatim, lines 228–270 of portal.rs):**
```rust
/// Import every file waiting in the portal inbox through the normal import path; record the source.
fn collect(app: &mut App) -> Result<Value, String> {
    app.c()?;
    let names = crate::gstin::collect(app)?;
    let done = inbox(app).join("imported");
    std::fs::create_dir_all(&done).map_err(es)?;
    let mut out = vec![];
    for p in inbox_files(app) {
        let fname = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let bytes = std::fs::read(&p).map_err(es)?;
        let mut parts: Vec<(String, Vec<u8>)> = vec![];
        if fname.to_lowercase().ends_with(".zip") {
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("{fname}: not a readable zip ({e})"))?;
            for k in 0..z.len() {
                let mut f = z.by_index(k).map_err(es)?;
                let nm = f.name().map_err(es)?.to_string();
                if nm.to_lowercase().ends_with(".json") {
                    let mut b = vec![];
                    std::io::Read::read_to_end(&mut f, &mut b).map_err(es)?;
                    parts.push((nm.rsplit(['/', '\\']).next().unwrap_or("portal.json").to_string(), b));
                }
            }
        } else {
            parts.push((fname.clone(), bytes));
        }
        for (name, b) in parts {
            let mut q = HashMap::new();
            q.insert("name".to_string(), name.clone());
            match crate::import(app, &q, &b) {
                Ok(r) => {
                    if let Some(bid) = r.get("batch").and_then(|x| x.as_i64()) {
                        app.c()?.execute("UPDATE import_batch SET via='portal_auto' WHERE id=?1", [bid]).map_err(es)?;
                        app.audit("portal.import", &format!("batch {bid} {name} via portal_auto"))?;
                    }
                    out.push(json!({"file": name, "result": r}));
                }
                Err(e) => out.push(json!({"file": name, "error": e})),
            }
        }
        std::fs::rename(&p, done.join(&fname)).ok();
    }
    Ok(json!({"imported": out, "gstin_names": names}))
}
```

> Beta 1.5: collect also reads the GSTIN name files and returns their result as `gstin_names`.

**How it works, part by part:**
1. `let mut parts: Vec<(String, Vec<u8>)> = vec![];` — A list of (file name, file bytes) pairs. `vec![]` makes an empty list.
2. `zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!(...))?` — Opens the zip from memory; a damaged zip gives a message naming the file.
3. `for k in 0..z.len() { let mut f = z.by_index(k).map_err(es)?; ...` — `0..z.len()` counts from 0 up to one below the length.
4. `std::io::Read::read_to_end(&mut f, &mut b)` — Reads all bytes of the zip entry into `b`.
5. `nm.rsplit(['/', '\\']).next().unwrap_or("portal.json")` — The last part of the path inside the zip (the plain file name).
6. `r.get("batch").and_then(|x| x.as_i64())` — The import returned a batch id; use it to mark the batch's source.
7. `std::fs::rename(&p, done.join(&fname)).ok();` — Move the file out of the inbox whether the import worked or not; the error is in the result list.

**To change it safely:**
- Because it uses `crate::import`, a portal file goes through the same checks, duplicate detection and audit as a file the user uploads.

### portal.rs: route: setup and the office switch (lines 268–297)

**Purpose:** `// parse the body, and turn the switch on (with proof) or off`

**Flow:**
```text
body ──► JSON b ; bl("k") = boolean field
GET route ──► route_state
POST route/office:
  on? ──► ack ticked? ──no──► error with terms URL
      ──► reference ≥ 8 chars? ──no──► error
      ──► enabled = true, reference, on_by, on_at ──► save ──► audit
  off ──► enabled = false, off_by, off_at ──► save ──► audit (reference kept)
```

**Code (verbatim, lines 274–303 of portal.rs):**
```rust
pub fn route(app: &mut App, method: &str, path: &str, body: &[u8]) -> Result<Out, String> {
    let b: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(body).map_err(|e| format!("Bad request body: {e}"))? };
    let bl = |k: &str| b.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    match (method, path) {
        ("GET", "/api/route") => Ok(Out::J(route_state(app))),
        ("POST", "/api/route/office") => {
            let mut o = office(&app.dir);
            if bl("on") {
                if !bl("ack") {
                    return Err(format!("Confirm that you have read the GST portal's terms and conditions ({TERMS_URL}) before you turn the session on."));
                }
                let r = s(&b, "reference").trim().to_string();
                if r.chars().count() < 8 {
                    return Err("Give the written-permission reference (at least 8 characters): for example the letter number and date.".into());
                }
                o.enabled = true;
                o.reference = r;
                o.on_by = app.actor.clone();
                o.on_at = db::now();
                save_office(&app.dir, &o)?;
                audit_if_open(app, "portal.office_on", &format!("reference {}", o.reference));
            } else {
                o.enabled = false;
                o.off_by = app.actor.clone();
                o.off_at = db::now();
                save_office(&app.dir, &o)?;
                audit_if_open(app, "portal.office_off", &format!("reference kept: {}", o.reference));
            }
            Ok(Out::J(route_state(app)))
        }
```

**How it works, part by part:**
1. `let b: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(body).map_err(...)? };` — Both branches give a `Value`; an empty body becomes an empty JSON object.
2. `let bl = |k: &str| b.get(k).and_then(|x| x.as_bool()).unwrap_or(false);` — A closure that reads a true/false field; absent means false.
3. `if !bl("ack") { return Err(format!("Confirm that you have read ... ({TERMS_URL}) ...")); }` — `{TERMS_URL}` inside `format!` inserts the constant by name.
4. `r.chars().count() < 8` — Count characters, not bytes.
5. `o.on_by = app.actor.clone();` — Record who did it. `clone()` makes a copy because `o` needs to own the text.
6. `audit_if_open(app, "portal.office_off", &format!("reference kept: {}", o.reference));` — Turning off keeps the reference on file, so the record of permission is not lost.

**To change it safely:**
- `start` re-checks the switch through `refusal`. The switch file is plain JSON on the PC, so it records responsibility (who, when, which reference) rather than preventing a determined person from editing it.

### portal.rs: route: client route, answer, stop, collect (lines 298–342)

**Purpose:** `// choose a route for this client, receive the operator's typed answer, stop, import`

**Flow:**
```text
POST route/client: valid route? ──► api: date within 0..30 days ──► browser: refusal? ──► meta data_route ──► audit
POST portal/start ──► start()
POST portal/answer ──► running job? ──► text not empty ──► put in job.answer
POST portal/stop ──► job.stop = true
POST portal/collect ──► collect()
```

**Code (verbatim, lines 313–357 of portal.rs):**
```rust
        ("POST", "/api/route/client") => {
            let r = s(&b, "route");
            if !ROUTES.contains(&r.as_str()) {
                return Err("Route must be manual, api or browser".into());
            }
            let c = app.c()?;
            if r == "api" {
                let until = s(&b, "api_until");
                let d = chrono::NaiveDate::parse_from_str(&until, "%Y-%m-%d").map_err(|_| "Give the date up to which the client allows API access (YYYY-MM-DD)".to_string())?;
                let days = (d - today()).num_days();
                if !(0..=MAX_API_DAYS).contains(&days) {
                    return Err(format!("API access can be recorded from today up to {MAX_API_DAYS} days ahead; {until} is outside that."));
                }
                db::meta_set(c, "api_until", &until).map_err(es)?;
            }
            if r == "browser" {
                if let Some(why) = refusal(app, "browser") {
                    return Err(why);
                }
            }
            db::meta_set(app.c()?, "data_route", &r).map_err(es)?;
            app.audit("portal.route", &format!("route {r}"))?;
            Ok(Out::J(route_state(app)))
        }
        ("POST", "/api/portal/start") => start(app, &b),
        ("GET", "/api/portal/session") => Ok(Out::J(route_state(app))),
        ("POST", "/api/portal/answer") => {
            let j = running().ok_or("No portal session is waiting for an answer")?;
            let t = s(&b, "text").trim().to_string();
            if t.is_empty() {
                return Err("Type the characters you see".into());
            }
            *j.answer.lock().unwrap() = Some(t);
            Ok(Out::J(json!({"ok": true})))
        }
        ("POST", "/api/portal/stop") => {
            if let Some(j) = running() {
                j.stop.store(true, Ordering::SeqCst);
            }
            Ok(Out::J(json!({"ok": true})))
        }
        ("POST", "/api/portal/collect") => Ok(Out::J(collect(app)?)),
        _ => Err(format!("No route {method} {path}")),
    }
}
```

**How it works, part by part:**
1. `let days = (d - today()).num_days();` — Subtracting two dates gives a `Duration`; `num_days()` makes it a number.
2. `if !(0..=MAX_API_DAYS).contains(&days)` — Inclusive range test: 0 to 30.
3. `let j = running().ok_or("No portal session is waiting for an answer")?;` — Take the job, or return this error.
4. `*j.answer.lock().unwrap() = Some(t);` — `*` writes through the lock guard into the shared slot. The browser thread picks it up in `wait_answer`.
5. `j.stop.store(true, Ordering::SeqCst);` — Raise the stop flag; the session checks it in `guard` and in every wait loop.

**To change it safely:**
- The typed text is never written to the audit log (see `start`, which audits only the user name, months and returns).

### portal.rs: recipe (lines 344–352)

**Purpose:** `// built-in recipe, overlaid by the optional portal_recipe.json`

**Flow:**
```text
RECIPE text ──► JSON ──► for each key in portal_recipe.json: replace
```

**Code (verbatim, lines 359–367 of portal.rs):**
```rust
fn recipe(dir: &Path) -> Value {
    let mut r: Value = serde_json::from_str(RECIPE).expect("built-in recipe");
    if let Some(Value::Object(m)) = std::fs::read_to_string(dir.join("portal_recipe.json")).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        for (k, v) in m {
            r[k] = v;
        }
    }
    r
}
```

**How it works, part by part:**
1. `serde_json::from_str(RECIPE).expect("built-in recipe")` — `expect` stops the program with this message if the built-in text is invalid. The unit test guards against that.
2. `if let Some(Value::Object(m)) = std::fs::read_to_string(...).ok().and_then(...)` — Pattern match: proceed only if the file parsed and is a JSON object.
3. `for (k, v) in m { r[k] = v; }` — Each key from the override replaces the same key in the recipe.

**To change it safely:**
- Put a changed selector in `portal_recipe.json` in the data folder; no rebuild is needed.

### portal.rs: start (checks) (lines 354–390)

**Purpose:** `// refuse to start unless every condition holds, then create the session record`

**Flow:**
```text
data_route == browser? ──► refusal (office switch)? ──► blocked_until in future? ──► already running?
   │ all clear
   ▼
mode == check (sign-in page only)? skip credentials
else: user + password given? ──► months and returns chosen? ──► remember user name
   ▼
make inbox folder ──► new Job ──► state "starting" ──► audit
```

**Code (verbatim, lines 369–405 of portal.rs):**
```rust
fn start(app: &mut App, b: &Value) -> Result<Out, String> {
    app.c()?;
    if route_of(app) != "browser" {
        return Err("This client's data route is not 'Automated portal session'. Choose that route in S1 first.".into());
    }
    if let Some(why) = refusal(app, "browser") {
        return Err(why);
    }
    let o = office(&app.dir);
    if !o.blocked_until.is_empty() && o.blocked_until > db::now() {
        return Err(format!("The portal refused the last session. Wait until {} before you sign in again.", o.blocked_until));
    }
    if running().is_some() {
        return Err("A portal session is already open. Finish or stop it first.".into());
    }
    let check = s(b, "mode") == "check";
    let mut gstins: Vec<String> = b.get("gstins").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|g| g.trim().to_uppercase())).collect()).unwrap_or_default();
    gstins.retain(|g| crate::gstin::check(g).is_ok());
    gstins.truncate(200);
    let user = s(b, "user").trim().to_string();
    let pass = s(b, "password");
    let mut months: Vec<String> = b.get("months").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    months.retain(|m| chrono::NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").is_ok());
    let mut rets: Vec<String> = b.get("returns").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    rets.retain(|r| r == "GSTR2B" || r == "GSTR1");
    if !check {
        if user.is_empty() || pass.is_empty() {
            return Err("Give the client's portal user name and password. The password is used for this session only and is not stored.".into());
        }
        if gstins.is_empty() && (months.is_empty() || rets.is_empty()) {
            return Err("Choose at least one month and one return".into());
        }
        db::meta_set(app.c()?, "portal_user", &user).map_err(es)?;
    }
    let dl = inbox(app);
    std::fs::create_dir_all(&dl).map_err(es)?;
    let job = Arc::new(Job { st: Mutex::new(St { client: app.meta("client_name"), started: db::now(), ..Default::default() }), answer: Mutex::new(None), stop: AtomicBool::new(false) });
```

> Beta 1.5: a session can be asked for GSTIN names alone. The list is checked offline and cut to 200.

**How it works, part by part:**
1. `let o = office(&app.dir); if !o.blocked_until.is_empty() && o.blocked_until > db::now()` — Date-time text in `YYYY-MM-DD HH:MM:SS` form compares correctly as text.
2. `months.retain(|m| chrono::NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").is_ok());` — `retain` keeps only items for which the closure is true: valid `YYYY-MM` months.
3. `rets.retain(|r| r == "GSTR2B" || r == "GSTR1");` — Only two returns are allowed.
4. `Arc::new(Job { st: Mutex::new(St { client: ..., started: ..., ..Default::default() }), answer: Mutex::new(None), stop: AtomicBool::new(false) })` — Builds the shared job. `..Default::default()` fills the other fields with empty values.
5. `*JOB.lock().unwrap() = Some(job.clone());` — Puts the job into the global slot; `clone()` copies the pointer, not the data.

**To change it safely:**
- The password variable `pass` lives only in this function and the thread below; it is never passed to `db::meta_set` or `audit`.

### portal.rs: start (background thread) (lines 391–418)

**Purpose:** `// run the session on its own thread, then close the browser and record how it ended`

**Flow:**
```text
rc, dl, user, pass ──► move into thread
Task.run ──► result r
ok and not check ──► open logout page
drop(drv) ──► closes window, deletes temp profile
r: Ok ──► "done"   Blocked ──► save blocked_until (+45 min) ──► "blocked"
   Stopped ──► "stopped"   Other ──► "failed"
HTTP reply returns at once ──► screen polls /api/portal/session
```

**Code (verbatim, lines 409–440 of portal.rs):**
```rust
    let mut rc = recipe(&app.dir);
    // the signed-in search URL: the recipe's own, else the GSTIN search settings in the data folder
    if rc.get("auth_search_url").and_then(|x| x.as_str()).is_none() {
        rc["auth_search_url"] = crate::gstin::cfg(&app.dir)["auth_search_url"].clone();
    }
    let dir = app.dir.clone();
    std::thread::spawn(move || {
        let task = Task { rc, dl, user, pass, months, rets, check, gstins };
        let mut drv: Option<Cdp> = None;
        let r = task.run(&job, &mut drv);
        if let Some(d) = drv.as_mut() {
            if !check && r.is_ok() {
                let url = format!("{}{}", task.base(), s(&task.rc, "logout_path"));
                d.nav(&url).ok();
            }
        }
        drop(drv); // closes the window and deletes the temporary profile
        match r {
            Ok(msg) => job.set("done", &msg),
            Err(Fail::Blocked(m)) => {
                let mins = task.rc.get("cooldown_minutes").and_then(|x| x.as_i64()).unwrap_or(45);
                let mut o = office(&dir);
                o.blocked_until = (chrono::Local::now() + chrono::Duration::minutes(mins)).format("%Y-%m-%d %H:%M:%S").to_string();
                save_office(&dir, &o).ok();
                job.set("blocked", &format!("{m} VoucherFlow stopped and will not sign in again before {}.", o.blocked_until));
            }
            Err(Fail::Stopped) => job.set("stopped", "Stopped by the operator. Nothing more was done on the portal."),
            Err(Fail::Other(m)) => job.set("failed", &m),
        }
    });
    Ok(Out::J(route_state(app)))
}
```

> Beta 1.5: the task now carries the `gstins` list. Before the thread starts, the signed-in search URL is put into the recipe: the recipe's own `auth_search_url` if it has one, else the one from `gstin_search.json` in the data folder (`gstin::cfg(&app.dir)`).

**How it works, part by part:**
1. `std::thread::spawn(move || { ... });` — `move` gives the new thread ownership of the variables it uses. The HTTP request does not wait for it.
2. `let task = Task { rc, dl, user, pass, months, rets, check, gstins };` — Fills a struct using variables that have the same names as the fields (shorthand).
3. `let mut drv: Option<Cdp> = None; let r = task.run(&job, &mut drv);` — `drv` is a slot that `run` fills with the browser connection. If `run` fails halfway, the slot still holds the browser so it can be closed.
4. `drop(drv); // closes the window and deletes the temporary profile` — `drop` ends the value's life now. The `Drop` implementation (line 859) does the closing.
5. `Err(Fail::Blocked(m)) => {...}` — Pattern match on an `enum` with data inside. After a refusal the code writes `blocked_until` and will not sign in again until then.
6. `Err(Fail::Stopped) => job.set("stopped", "... Nothing more was done on the portal.")` — Stop means stop: no further clicks.

**To change it safely:**
- After a refusal (`Blocked`) do not shorten the cool-down: the point is to stop signing in at once after the portal has said no.

### portal.rs: Fail, Task, list and fy_of (lines 422–462)

**Purpose:** `// error kinds, session data, and the financial-year/quarter/month names the portal asks for`

**Flow:**
```text
Fail: Blocked(msg) | Stopped | Other(msg)   (String converts into Other)
Task {recipe, download folder, user, pass, months, returns, check}
fy_of("2026-04") ──► ("2026-27", quarter 1, "April")
```

**Code (verbatim, lines 444–485 of portal.rs):**
```rust
enum Fail {
    Blocked(String),
    Stopped,
    Other(String),
}
impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail::Other(s)
    }
}

struct Task {
    rc: Value,
    dl: PathBuf,
    user: String,
    pass: String,
    months: Vec<String>,
    rets: Vec<String>,
    check: bool,
    gstins: Vec<String>,
}

fn list(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        Value::String(s) => vec![s.clone()],
        _ => vec![],
    }
}

fn fy_of(m: &str) -> (String, u32, String) {
    let d = chrono::NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").expect("checked");
    use chrono::Datelike;
    let y = if d.month() >= 4 { d.year() } else { d.year() - 1 };
    let q = match d.month() {
        4..=6 => 1,
        7..=9 => 2,
        10..=12 => 3,
        _ => 4,
    };
    (format!("{}-{:02}", y, (y + 1) % 100), q, d.format("%B").to_string())
}
```

> Beta 1.5: the task struct has a new field, `gstins`.

**How it works, part by part:**
1. `enum Fail { Blocked(String), Stopped, Other(String) }` — An `enum` is a type with a fixed set of kinds; each kind may carry data.
2. `impl From<String> for Fail { fn from(s: String) -> Self { Fail::Other(s) } }` — Lets `?` turn a plain `String` error into `Fail::Other` automatically.
3. `fn list(v: &Value) -> Vec<String>` — Reads a JSON list of texts, or a single text as a list of one, or nothing.
4. `let y = if d.month() >= 4 { d.year() } else { d.year() - 1 };` — Indian financial year starts in April.
5. `match d.month() { 4..=6 => 1, 7..=9 => 2, 10..=12 => 3, _ => 4 }` — Ranges in `match`: April–June is quarter 1, and so on.
6. `format!("{}-{:02}", y, (y + 1) % 100)` — `{:02}` pads to two digits: `2026-27`.

**To change it safely:**
- Test: `months_map_to_fy_and_quarter` at line 880.

### portal.rs: Task::blocked and guard (lines 464–483)

**Purpose:** `// check for a stop request or a refusal page before every step`

**Flow:**
```text
guard: stopped? ──► Err(Stopped)
       page text contains a blocked word? ──► Err(Blocked)
       else ok
```

**Code (verbatim, lines 487–506 of portal.rs):**
```rust
impl Task {
    fn base(&self) -> String {
        s(&self.rc, "base")
    }

    fn blocked(&self, d: &mut Cdp) -> Option<String> {
        let words = list(&self.rc["blocked_text"]);
        let txt = d.eval_str("document.body ? document.body.innerText.slice(0, 4000) : ''").unwrap_or_default();
        words.iter().find(|w| txt.contains(w.as_str())).map(|w| format!("The portal refused the session (\"{w}\")."))
    }

    fn guard(&self, job: &Job, d: &mut Cdp) -> Result<(), Fail> {
        if job.stopped() {
            return Err(Fail::Stopped);
        }
        if let Some(m) = self.blocked(d) {
            return Err(Fail::Blocked(m));
        }
        Ok(())
    }
```

**How it works, part by part:**
1. `d.eval_str("document.body ? document.body.innerText.slice(0, 4000) : ''")` — Runs a line of JavaScript in the page and gets the first 4000 characters of visible text.
2. `words.iter().find(|w| txt.contains(w.as_str())).map(|w| format!(...))` — Finds the first blocked word on the page, and builds a message from it.
3. `fn guard(&self, job: &Job, d: &mut Cdp) -> Result<(), Fail>` — `Result<(), Fail>`: success carries nothing (`()`), failure carries a `Fail`.

**To change it safely:**
- `guard` is called before every click sequence; keep it cheap.

### portal.rs: Task::run (lines 485–522)

**Purpose:** `// the whole session: open, sign in, loop over returns and months, collect results`

**Flow:**
```text
launch browser ──► open sign-in page ──► guard
check mode? ──► wait for user box ──► report "access works", type nothing
sign_in ──► click popups
for each return, for each month: guard ──► fetch ──► file / later / error ──► pause
message: files downloaded, and which returns are "still preparing" 
```

**Code (verbatim, lines 508–549 of portal.rs):**
```rust
    fn run(&self, job: &Job, slot: &mut Option<Cdp>) -> Result<String, Fail> {
        let d = slot.insert(Cdp::launch(&self.rc, &self.dl)?);
        job.set("opening", "Opening the portal's sign-in page");
        d.nav(&format!("{}{}", self.base(), s(&self.rc, "login_path")))?;
        self.guard(job, d)?;
        if self.check {
            d.wait_for(&list(&self.rc["user"]), 20)?;
            return Ok("The sign-in page opened in the browser. Portal access works from this PC. Nothing was typed on the portal.".into());
        }
        self.sign_in(job, d)?;
        for sel in list(&self.rc["popups"]) {
            d.click(&[sel]).ok();
        }
        let pace = Duration::from_secs(self.rc.get("pace_seconds").and_then(|x| x.as_u64()).unwrap_or(3));
        let names = self.search_names(job, d, pace)?;
        let (mut got, mut later) = (0, vec![]);
        for r in &self.rets {
            for m in &self.months {
                self.guard(job, d)?;
                job.set("navigating", &format!("{r} {m}: Returns dashboard"));
                match self.fetch(job, d, r, m) {
                    Ok(Some(f)) => {
                        got += 1;
                        job.note(&format!("{r} {m}: downloaded {f}"));
                        job.st.lock().unwrap().files.push(f);
                    }
                    Ok(None) => later.push(format!("{r} {m}")),
                    Err(Fail::Other(e)) => job.note(&format!("{r} {m}: {e}")),
                    Err(e) => return Err(e),
                }
                std::thread::sleep(pace);
            }
        }
        let mut msg = format!("{got} file(s) downloaded to the portal inbox. Import them with 'Import downloaded files'.");
        if !self.gstins.is_empty() {
            msg += &format!(" {names} of {} GSTIN name(s) found; S1 reads them in with 'Read names from the session'.", self.gstins.len());
        }
        if !later.is_empty() {
            msg += &format!(" The portal is still preparing: {}. Run the session again in about 20 minutes to collect them.", later.join(", "));
        }
        Ok(msg)
    }
```

> Beta 1.5: after the downloads, the session calls `search_names` and reports how many names it found.

**How it works, part by part:**
1. `let d = slot.insert(Cdp::launch(&self.rc, &self.dl)?);` — `insert` stores the browser in the caller's slot and hands back a reference, so the caller can close it even if `run` fails.
2. `if self.check { ... return Ok("...Nothing was typed on the portal.".into()); }` — The check mode only proves the sign-in page loads.
3. `for sel in list(&self.rc["popups"]) { d.click(&[sel]).ok(); }` — Close pop-ups if present; errors are ignored.
4. `match self.fetch(job, d, r, m) { Ok(Some(f)) => ..., Ok(None) => ..., Err(Fail::Other(e)) => ..., Err(e) => return Err(e) }` — One failed month does not stop the others; a stop or a refusal does.
5. `std::thread::sleep(pace);` — A pause (3 s by default) between pages, so the session behaves like a person and does not hammer the portal.

**To change it safely:**
- Pace and cool-down are in the recipe; do not make the session faster.

### portal.rs: Task::sign_in (lines 524–567)

**Purpose:** `// show the captcha to the operator, wait for what they type, sign in, handle an OTP`

**Flow:**
```text
attempt 1..3:
  guard ──► find captcha picture ──► screenshot (base64 PNG) ──► job.captcha, asks=captcha
  state waiting_captcha ──► WAIT for operator's typed text
  fill user, password, typed captcha ──► click LOGIN
  up to 30 s: guard ──► URL has success word? ──► signed in
       OTP box appears? ──► asks=otp ──► WAIT for operator ──► fill, submit
       error text on page? ──► note it ──► next attempt
after 3 attempts ──► error
```

**Code (verbatim, lines 577–620 of portal.rs):**
```rust
    fn sign_in(&self, job: &Job, d: &mut Cdp) -> Result<(), Fail> {
        for attempt in 1..=TRIES {
            self.guard(job, d)?;
            let img = d.wait_for(&list(&self.rc["captcha_img"]), 20)?;
            let png = d.shot(&img)?;
            {
                let mut g = job.st.lock().unwrap();
                g.captcha = png;
                g.asks = "captcha".into();
            }
            job.set("waiting_captcha", &format!("Type the characters shown in the picture (attempt {attempt} of {TRIES})"));
            let typed = job.wait_answer().map_err(|e| if job.stopped() { Fail::Stopped } else { Fail::Other(e) })?;
            job.set("signing_in", "Signing in");
            d.fill(&list(&self.rc["user"]), &self.user)?;
            d.fill(&list(&self.rc["password"]), &self.pass)?;
            d.fill(&list(&self.rc["captcha_input"]), &typed)?;
            d.click(&list(&self.rc["submit"]))?;
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(700));
                self.guard(job, d)?;
                let url = d.eval_str("location.href").unwrap_or_default();
                if list(&self.rc["success_url"]).iter().any(|w| url.contains(w.as_str())) {
                    job.set("signed_in", "Signed in");
                    return Ok(());
                }
                if d.find(&list(&self.rc["otp_input"])).is_some() {
                    job.st.lock().unwrap().asks = "otp".into();
                    job.set("waiting_otp", "The portal sent an OTP. Type it here.");
                    let otp = job.wait_answer().map_err(|e| if job.stopped() { Fail::Stopped } else { Fail::Other(e) })?;
                    job.set("signing_in", "Checking the OTP");
                    d.fill(&list(&self.rc["otp_input"]), &otp)?;
                    d.click(&list(&self.rc["otp_submit"]))?;
                    continue;
                }
                let err = d.text_of(&list(&self.rc["error"])).unwrap_or_default();
                if !err.trim().is_empty() {
                    job.note(&format!("Portal message: {}", err.trim()));
                    break;
                }
            }
        }
        Err(Fail::Other("Sign-in did not succeed after 3 attempts. Check the user name and password, then start again.".into()))
    }
```

**How it works, part by part:**
1. `for attempt in 1..=TRIES {` — Inclusive range 1 to 3.
2. `let png = d.shot(&img)?;` — Picture of just the captcha element, as base64 text.
3. `g.captcha = png; g.asks = "captcha".into();` — The picture is put in the shared state; the screen shows it to the operator.
4. `let typed = job.wait_answer().map_err(|e| if job.stopped() { Fail::Stopped } else { Fail::Other(e) })?;` — Blocks until the human types. `map_err` with a closure chooses the right error kind.
5. `d.fill(&list(&self.rc["captcha_input"]), &typed)?;` — The text the human typed is put in the portal's box. Nothing here reads, decodes or guesses the picture.
6. `if d.find(&list(&self.rc["otp_input"])).is_some() {` — Some logins ask for a one-time password sent to the client's phone; again the operator types it.
7. `continue;` — Back to the top of the `while` loop to re-check the page.
8. `while t.elapsed() < Duration::from_secs(30) { ... self.guard(job, d)?; ...` — Polling loop with a time limit; each round checks for a stop or a refusal.

**To change it safely:**
- The three-attempt limit protects the client's account from a lock-out; do not raise it.

### portal.rs: Task::fetch (lines 569–617)

**Purpose:** `// open the dashboard, choose year/quarter/month, find the return tile, download the JSON`

**Flow:**
```text
dashboard ──► select FY, quarter, month ──► SEARCH
files before ──► page script TILE_JS picks the return's DOWNLOAD button
   │ "pick" ──► click      "unfiled" ──► error: not filed      other ──► button not found
find ready link? no ──► click GENERATE JSON ──► wait
click link ──► wait up to 60 s for a new file (not .crdownload/.tmp)
   │ arrived ──► Some(name)   │ not yet ──► None (portal still preparing)
```

**Code (verbatim, lines 622–670 of portal.rs):**
```rust
    /// One return for one month. Some(file) when a file arrived, None when the portal prepares it later.
    fn fetch(&self, job: &Job, d: &mut Cdp, ret: &str, month: &str) -> Result<Option<String>, Fail> {
        let rr = &self.rc["returns"][ret];
        let (fy, q, mon) = fy_of(month);
        d.nav(&s(&self.rc, "dashboard_url"))?;
        self.guard(job, d)?;
        d.wait_for(&[s(&self.rc, "fy")], 20)?;
        d.select(&s(&self.rc, "fy"), &[fy.clone(), fy.replace('-', "-20")])?;
        std::thread::sleep(Duration::from_millis(800));
        d.select(&s(&self.rc, "quarter"), &[format!("Quarter {q}"), format!("Q{q}")])?;
        std::thread::sleep(Duration::from_millis(800));
        d.select(&s(&self.rc, "month"), std::slice::from_ref(&mon))?;
        d.click(&list(&self.rc["search"]))?;
        std::thread::sleep(Duration::from_millis(1500));
        self.guard(job, d)?;
        job.set("navigating", &format!("{ret} {month}: opening the return's download"));
        let before = files_in(&self.dl);
        let pick = d.eval_str(&format!("({TILE_JS})({}, {})", rr["tile"], rr["not"]))?;
        match pick.as_str() {
            "pick" => d.click(&["[data-vf-pick]".to_string()])?,
            "unfiled" => return Err(Fail::Other("the return is not filed for this month".into())),
            _ => return Err(Fail::Other("the return's download button was not found on the dashboard".into())),
        }
        std::thread::sleep(Duration::from_millis(1500));
        self.guard(job, d)?;
        let ready = s(rr, "ready").to_lowercase();
        let link = format!("xpath=//a[contains(translate(normalize-space(.),'ABCDEFGHIJKLMNOPQRSTUVWXYZ','abcdefghijklmnopqrstuvwxyz'),'{ready}')]");
        if d.find(std::slice::from_ref(&link)).is_none() {
            d.wait_for(&list(&rr["json"]), 20)?;
            d.click(&list(&rr["json"]))?;
            std::thread::sleep(Duration::from_millis(2000));
        }
        if d.find(std::slice::from_ref(&link)).is_some() {
            d.click(&[link])?;
        }
        job.set("downloading", &format!("{ret} {month}: waiting for the file"));
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(60) {
            if job.stopped() {
                return Err(Fail::Stopped);
            }
            let now = files_in(&self.dl);
            if let Some(f) = now.iter().find(|f| !before.contains(f) && !f.ends_with(".crdownload") && !f.ends_with(".tmp")) {
                return Ok(Some(f.clone()));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Ok(None)
    }
```

**How it works, part by part:**
1. `let rr = &self.rc["returns"][ret];` — Index JSON twice: the recipe's entry for this return.
2. `d.select(&s(&self.rc, "fy"), &[fy.clone(), fy.replace('-', "-20")])?;` — Choose the year; tries `2026-27` and `2026-2027` forms.
3. `let pick = d.eval_str(&format!("({TILE_JS})({}, {})", rr["tile"], rr["not"]))?;` — Runs the JavaScript function `TILE_JS` in the page with two JSON lists as arguments.
4. `match pick.as_str() { "pick" => ..., "unfiled" => return Err(...), _ => return Err(...) }` — Three outcomes from the page script.
5. `let link = format!("xpath=//a[contains(translate(normalize-space(.),'ABC...','abc...'),'{ready}')]");` — An XPath that finds a link by its text ignoring letter case.
6. `now.iter().find(|f| !before.contains(f) && !f.ends_with(".crdownload") && !f.ends_with(".tmp"))` — A new file that is not an unfinished download.
7. `Ok(None)` — 'Not ready' is not an error: the report says to run again in about 20 minutes.

**To change it safely:**
- If the portal changes its page, edit the recipe's `returns` entries first, then `TILE_JS`.

### portal.rs: files_in, TILE_JS and FIND_JS (lines 620–657)

**Purpose:** `// list a folder, and two JavaScript functions that run inside the portal page`

**Flow:**
```text
files_in ──► names of files in a folder
TILE_JS(names, not) ──► smallest block naming the return and holding a button ──► mark DOWNLOAD button
FIND_JS(selectors) ──► first visible element matching CSS, xpath= or text= ──► mark data-vf-hit
```

**Code (verbatim, lines 673–710 of portal.rs):**
```rust
fn files_in(p: &Path) -> Vec<String> {
    std::fs::read_dir(p).map(|rd| rd.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default()
}

/// Marks the return's own tile button: the smallest block that names the return and holds a DOWNLOAD button.
const TILE_JS: &str = r#"(names, not) => {
  const k = s => (s || '').toUpperCase().replace(/[^A-Z0-9]/g, '');
  const N = names.map(k), X = not.map(k);
  let best = null, len = 1e12;
  for (const b of document.querySelectorAll('div,section,li')) {
    const t = k(b.innerText);
    if (!t || !N.some(n => t.includes(n)) || X.some(x => t.includes(x))) continue;
    if (b.querySelector('button,a') && t.length < len) { len = t.length; best = b; }
  }
  document.querySelectorAll('[data-vf-pick]').forEach(e => e.removeAttribute('data-vf-pick'));
  if (!best) return '';
  const btn = [...best.querySelectorAll('button,a')].find(e => k(e.innerText) === 'DOWNLOAD');
  if (btn) { btn.setAttribute('data-vf-pick', '1'); return 'pick'; }
  return ['PREPAREONLINE', 'PREPAREOFFLINE', 'NOTFILED', 'TOBEFILED'].some(w => t(best).includes(w)) ? 'unfiled' : '';
  function t(e) { return k(e.innerText); }
}"#;

/// Finds the first visible element for a list of selectors: CSS, `xpath=…` or `text=…` (button or link text).
const FIND_JS: &str = r#"(sels) => {
  const vis = e => e && (e.offsetParent !== null || e.getClientRects().length > 0);
  const k = s => (s || '').toUpperCase().replace(/\s+/g, ' ').trim();
  for (const s of sels) {
    let all = [];
    try {
      if (s.startsWith('xpath=')) { const r = document.evaluate(s.slice(6), document, null, 7, null); for (let i = 0; i < r.snapshotLength; i++) all.push(r.snapshotItem(i)); }
      else if (s.startsWith('text=')) { const w = k(s.slice(5)); all = [...document.querySelectorAll('button,a,input[type=submit],input[type=button]')].filter(e => k(e.innerText || e.value).includes(w)); }
      else all = [...document.querySelectorAll(s)];
    } catch (e) { continue; }
    const e = all.find(vis);
    if (e) { document.querySelectorAll('[data-vf-hit]').forEach(x => x.removeAttribute('data-vf-hit')); e.setAttribute('data-vf-hit', '1'); return true; }
  }
  return false;
}"#;
```

**How it works, part by part:**
1. `const TILE_JS: &str = r#"(names, not) => {...}"#;` — JavaScript kept as a Rust text constant. `r#"..."#` is a raw string. The code is JavaScript, not Rust.
2. `const k = s => (s || '').toUpperCase().replace(/[^A-Z0-9]/g, '');` — JavaScript: reduce a text to capital letters and digits, so `GSTR-2B` and `gstr 2b` compare equal.
3. `for (const b of document.querySelectorAll('div,section,li'))` — Walk through candidate blocks of the page.
4. `b.setAttribute('data-vf-pick', '1')` — Leaves a marker on the chosen button so Rust can click it with an ordinary selector.
5. `if (s.startsWith('xpath=')) {...} else if (s.startsWith('text=')) {...} else all = [...document.querySelectorAll(s)];` — Three selector styles in one list.
6. `e.setAttribute('data-vf-hit', '1'); return true;` — Same trick: mark the first visible match.

**To change it safely:**
- These two functions are the most likely to need edits when the portal changes.

### portal.rs: Cdp struct and browser_exe (lines 661–687)

**Purpose:** `// hold the browser connection, and find Chrome or Edge on this PC`

**Flow:**
```text
Cdp {websocket, message id, child process, temp profile folder}
browser_exe: env VF_BROWSER ──► recipe "browser" ──► Windows: ProgramFiles / x86 / LocalAppData (Chrome, Edge)
             or Linux paths ──► first that is a file ──► else error
```

**Code (verbatim, lines 714–740 of portal.rs):**
```rust
struct Cdp {
    ws: tungstenite::WebSocket<TcpStream>,
    id: u64,
    child: std::process::Child,
    profile: PathBuf,
}

fn browser_exe(rc: &Value) -> Result<PathBuf, String> {
    let mut c: Vec<PathBuf> = vec![];
    if let Ok(p) = std::env::var("VF_BROWSER") {
        c.push(p.into());
    }
    if let Some(p) = rc.get("browser").and_then(|x| x.as_str()) {
        c.push(p.into());
    }
    if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(|v| std::env::var(v).ok()) {
            c.push(Path::new(&base).join("Google/Chrome/Application/chrome.exe"));
            c.push(Path::new(&base).join("Microsoft/Edge/Application/msedge.exe"));
        }
    } else {
        for p in ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/microsoft-edge"] {
            c.push(p.into());
        }
    }
    c.into_iter().find(|p| p.is_file()).ok_or_else(|| "Chrome or Edge was not found on this PC. Install one of them, or give its path as \"browser\" in portal_recipe.json.".into())
}
```

**How it works, part by part:**
1. `struct Cdp { ws: tungstenite::WebSocket<TcpStream>, id: u64, child: std::process::Child, profile: PathBuf }` — `tungstenite` is the WebSocket library; `WebSocket<TcpStream>` is a connection over a plain TCP socket. `child` is the browser process, kept so it can be closed.
2. `std::env::var("VF_BROWSER")` — Read an environment variable. `if let Ok(p)` means 'only if it is set'.
3. `if cfg!(windows) { ... } else { ... }` — Chooses the list of places to look, at compile time.
4. `for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(|v| std::env::var(v).ok())` — Takes only the variables that exist.
5. `c.into_iter().find(|p| p.is_file()).ok_or_else(|| "Chrome or Edge was not found ...".to_string())` — First existing file, or a helpful error telling the user to install one or give a path.
6. `Path::new(&base).join("Google/Chrome/Application/chrome.exe")` — `join` with forward slashes works on Windows.

**To change it safely:**
- To support another browser, add its path here.

### portal.rs: Cdp::launch (start the browser) (lines 689–713)

**Purpose:** `// start Chrome or Edge with a fresh temporary profile and wait for its control port`

**Flow:**
```text
find browser ──► random 6-byte folder name in temp ──► create profile folder
command: --remote-debugging-port=0 --user-data-dir=<profile> ... about:blank
spawn ──► wait ≤30 s for DevToolsActivePort file ──► read port number
```

**Code (verbatim, lines 742–766 of portal.rs):**
```rust
impl Cdp {
    fn launch(rc: &Value, dl: &Path) -> Result<Cdp, String> {
        let exe = browser_exe(rc)?;
        let mut rnd = [0u8; 6];
        getrandom::getrandom(&mut rnd).map_err(es)?;
        let profile = std::env::temp_dir().join(format!("vf_portal_{}", rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()));
        std::fs::create_dir_all(&profile).map_err(es)?;
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("--remote-debugging-port=0").arg(format!("--user-data-dir={}", profile.display())).args(["--no-first-run", "--no-default-browser-check", "--disable-sync", "--new-window"]);
        if let Ok(extra) = std::env::var("VF_BROWSER_ARGS") {
            cmd.args(extra.split_whitespace());
        }
        cmd.arg("about:blank");
        let child = cmd.spawn().map_err(|e| format!("Could not start {}: {e}", exe.display()))?;
        let port_file = profile.join("DevToolsActivePort");
        let t = Instant::now();
        let port = loop {
            if let Some(p) = std::fs::read_to_string(&port_file).ok().and_then(|t| t.lines().next().and_then(|l| l.trim().parse::<u16>().ok())) {
                break p;
            }
            if t.elapsed() > Duration::from_secs(30) {
                return Err("The browser started but did not open its control port within 30 seconds".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        };
```

**How it works, part by part:**
1. `getrandom::getrandom(&mut rnd).map_err(es)?;` — Fills 6 bytes from the operating system's random source, so two sessions never share a folder.
2. `rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()` — Each byte as two hex digits, joined to one text.
3. `cmd.arg("--remote-debugging-port=0")` — Port 0 means 'pick any free port'; the browser writes the chosen port to `DevToolsActivePort`.
4. `--user-data-dir` — A new profile: no saved passwords, no extensions, no cookies from the user's own browsing.
5. `let port = loop { ... break p; ... };` — A `loop` can give a value with `break value`.
6. `cmd.spawn().map_err(|e| format!("Could not start {}: {e}", exe.display()))?` — `spawn` starts the process and returns at once.
7. `VF_BROWSER_ARGS` — Extra browser flags from an environment variable, for support use.

**To change it safely:**
- The temporary profile is deleted in `Drop`; do not point `--user-data-dir` at a real profile.

### portal.rs: Cdp::launch (connect and set the download folder) (lines 714–740)

**Purpose:** `// ask the browser for its page address, open the WebSocket and set the download path`

**Flow:**
```text
GET http://127.0.0.1:<port>/json/list (retry ≤15 s) ──► first target of type page ──► webSocketDebuggerUrl
TCP connect ──► read timeout 60 s ──► WebSocket handshake
Page.enable ──► Browser.setDownloadBehavior (or Page.setDownloadBehavior) to the portal inbox
```

**Code (verbatim, lines 767–793 of portal.rs):**
```rust
        let mut ws_url = String::new();
        let t = Instant::now();
        while ws_url.is_empty() && t.elapsed() < Duration::from_secs(15) {
            if let Ok(r) = ureq::get(&format!("http://127.0.0.1:{port}/json/list")).timeout(Duration::from_secs(3)).call() {
                let v: Value = r.into_json().unwrap_or_default();
                if let Some(p) = v.as_array().and_then(|a| a.iter().find(|x| s(x, "type") == "page")) {
                    ws_url = s(p, "webSocketDebuggerUrl");
                }
            }
            if ws_url.is_empty() {
                std::thread::sleep(Duration::from_millis(300));
            }
        }
        if ws_url.is_empty() {
            return Err("The browser's page could not be reached".into());
        }
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(es)?;
        stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(es)?;
        let (ws, _) = tungstenite::client(ws_url.as_str(), stream).map_err(|e| format!("Browser control connection failed: {e}"))?;
        let mut d = Cdp { ws, id: 0, child, profile };
        d.call("Page.enable", json!({}))?;
        let p = json!({"behavior": "allow", "downloadPath": dl.to_string_lossy()});
        if d.call("Browser.setDownloadBehavior", p.clone()).is_err() {
            d.call("Page.setDownloadBehavior", p)?;
        }
        Ok(d)
    }
```

**How it works, part by part:**
1. `ureq::get(&format!("http://127.0.0.1:{port}/json/list")).timeout(Duration::from_secs(3)).call()` — `ureq` makes a blocking HTTP GET to this PC only. `call()` sends it.
2. `r.into_json().unwrap_or_default()` — Parse the reply as JSON; an unreadable reply becomes an empty value.
3. `v.as_array().and_then(|a| a.iter().find(|x| s(x, "type") == "page"))` — Find the entry for the open tab.
4. `tungstenite::client(ws_url.as_str(), stream)` — Upgrades the connection to a WebSocket.
5. `let mut d = Cdp { ws, id: 0, child, profile };` — From here `d` owns the process; if later code fails, dropping `d` closes the browser.
6. `if d.call("Browser.setDownloadBehavior", p.clone()).is_err() { d.call("Page.setDownloadBehavior", p)?; }` — Newer and older browsers name this command differently; try one, then the other. `p.clone()` because `p` is used twice.

**To change it safely:**
- The download folder is the portal inbox, so files never land in the user's normal Downloads folder.

### portal.rs: Cdp::call, eval and eval_str (lines 742–781)

**Purpose:** `// send a DevTools command and wait for its answer; run JavaScript in the page`

**Flow:**
```text
call: id += 1 ──► send {"id","method","params"} ──► read messages until id matches (≤90 s)
      error field ──► Err   result ──► Ok(result)    socket timeout ──► keep waiting; closed ──► Err
eval: Runtime.evaluate (returnByValue, awaitPromise) ──► exceptionDetails? ──► Err ──► value
eval_str: value as text (null → "")
```

**Code (verbatim, lines 795–834 of portal.rs):**
```rust
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.id += 1;
        let id = self.id;
        self.ws.send(tungstenite::Message::Text(json!({"id": id, "method": method, "params": params}).to_string().into())).map_err(|e| format!("Browser closed ({e})"))?;
        let t = Instant::now();
        loop {
            if t.elapsed() > Duration::from_secs(90) {
                return Err(format!("The browser did not answer {method}"));
            }
            match self.ws.read() {
                Ok(tungstenite::Message::Text(m)) => {
                    let v: Value = serde_json::from_str(m.as_str()).unwrap_or_default();
                    if v.get("id").and_then(|x| x.as_u64()) == Some(id) {
                        if let Some(e) = v.get("error") {
                            return Err(format!("{method}: {}", s(e, "message")));
                        }
                        return Ok(v["result"].clone());
                    }
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => return Err("The browser window was closed".into()),
            }
        }
    }

    fn eval(&mut self, js: &str) -> Result<Value, String> {
        let r = self.call("Runtime.evaluate", json!({"expression": js, "returnByValue": true, "awaitPromise": true}))?;
        if let Some(e) = r.get("exceptionDetails") {
            return Err(format!("Page script error: {}", s(e, "text")));
        }
        Ok(r["result"]["value"].clone())
    }
    fn eval_str(&mut self, js: &str) -> Result<String, String> {
        Ok(match self.eval(js)? {
            Value::String(s) => s,
            Value::Null => String::new(),
            v => v.to_string(),
        })
    }
```

**How it works, part by part:**
1. `self.id += 1; let id = self.id;` — Every command has a number, so an answer can be matched to its question.
2. `self.ws.send(tungstenite::Message::Text(json!({...}).to_string().into()))` — Sends one JSON text over the socket.
3. `match self.ws.read() { Ok(tungstenite::Message::Text(m)) => {...} Ok(_) => {} Err(tungstenite::Error::Io(e)) if matches!(e.kind(), WouldBlock | TimedOut) => {} Err(_) => return Err(...) }` — Messages that are not our answer (events) are ignored. A read timeout is not an error: loop again. Any other error means the window was closed.
4. `if v.get("id").and_then(|x| x.as_u64()) == Some(id)` — Compares `Option<u64>` with `Some(id)`.
5. `json!({"expression": js, "returnByValue": true, "awaitPromise": true})` — Ask the browser to run the script and return the value itself.
6. `Value::String(s) => s, Value::Null => String::new(), v => v.to_string()` — Turn any JSON value into text. The last arm binds whatever is left to `v`.

**To change it safely:**
- All page access in this file goes through `call`; timeouts there protect the session from hanging.

### portal.rs: Cdp::nav, find and wait_for (lines 783–813)

**Purpose:** `// open a URL and wait until it is loaded; find an element; wait for it to appear`

**Flow:**
```text
nav: Page.navigate ──► poll document.readyState ≤45 s ──► short pause
find: run FIND_JS with selector list ──► true? ──► "[data-vf-hit]"
wait_for: loop find every 400 ms until found or secs pass
```

**Code (verbatim, lines 836–866 of portal.rs):**
```rust
    fn nav(&mut self, url: &str) -> Result<(), String> {
        self.call("Page.navigate", json!({"url": url}))?;
        let t = Instant::now();
        std::thread::sleep(Duration::from_millis(400));
        while t.elapsed() < Duration::from_secs(45) {
            if self.eval_str("document.readyState").unwrap_or_default() == "complete" {
                std::thread::sleep(Duration::from_millis(600));
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        Err(format!("The page {url} did not finish loading in 45 seconds"))
    }

    /// Marks the element with data-vf-hit and returns the selector that finds it again.
    fn find(&mut self, sels: &[String]) -> Option<String> {
        let ok = self.eval(&format!("({FIND_JS})({})", json!(sels))).ok()?.as_bool().unwrap_or(false);
        ok.then(|| "[data-vf-hit]".to_string())
    }
    fn wait_for(&mut self, sels: &[String], secs: u64) -> Result<String, String> {
        let t = Instant::now();
        loop {
            if let Some(h) = self.find(sels) {
                return Ok(h);
            }
            if t.elapsed() > Duration::from_secs(secs) {
                return Err(format!("The page did not show {} within {secs} seconds", sels.first().cloned().unwrap_or_default()));
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }
```

**How it works, part by part:**
1. `while t.elapsed() < Duration::from_secs(45)` — A deadline loop.
2. `self.eval_str("document.readyState").unwrap_or_default() == "complete"` — Ask the page if it has finished loading.
3. `let ok = self.eval(&format!("({FIND_JS})({})", json!(sels))).ok()?.as_bool().unwrap_or(false);` — The `?` on an `Option` returns `None` from the function early. The selectors are passed as a JSON list into the JavaScript function.
4. `ok.then(|| "[data-vf-hit]".to_string())` — A `bool` becomes `Some(text)` or `None`.
5. `loop { if let Some(h) = self.find(sels) { return Ok(h); } if t.elapsed() > ... { return Err(...) } sleep }` — Poll until found or the time is up.

**To change it safely:**
- The fixed pauses (400–600 ms) exist because the portal's pages update after `readyState` says complete.

### portal.rs: Cdp::click, fill, text_of, select and shot (lines 814–857)

**Purpose:** `// act on the page: click, type, read text, choose a list item, picture of one element`

**Flow:**
```text
click: find ──► scrollIntoView + click
fill: find ──► focus ──► set value through the native setter ──► fire input/change events
text_of: find ──► innerText
select: find <select> ──► option whose text/value matches ──► set + change event ──► ok / none / nooption
shot: element rectangle ──► Page.captureScreenshot clip ──► base64 PNG
```

**Code (verbatim, lines 867–910 of portal.rs):**
```rust
    fn click(&mut self, sels: &[String]) -> Result<(), String> {
        let h = self.find(sels).ok_or_else(|| format!("Could not find {} on the page", sels.first().cloned().unwrap_or_default()))?;
        self.eval(&format!("(() => {{ const e = document.querySelector('{h}'); e.scrollIntoView({{block:'center'}}); e.click(); return true; }})()"))?;
        Ok(())
    }
    fn fill(&mut self, sels: &[String], text: &str) -> Result<(), String> {
        let h = self.find(sels).ok_or_else(|| format!("Could not find the box {} on the page", sels.first().cloned().unwrap_or_default()))?;
        let js = format!(
            "(() => {{ const e = document.querySelector('{h}'); e.focus(); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(e, {}); e.dispatchEvent(new Event('input', {{bubbles:true}})); e.dispatchEvent(new Event('change', {{bubbles:true}})); e.blur(); return true; }})()",
            json!(text)
        );
        self.eval(&js)?;
        Ok(())
    }
    fn text_of(&mut self, sels: &[String]) -> Option<String> {
        let h = self.find(sels)?;
        self.eval_str(&format!("document.querySelector('{h}').innerText")).ok()
    }
    /// Choose the option whose text (or value) contains one of `want`.
    fn select(&mut self, sel: &str, want: &[String]) -> Result<(), String> {
        let js = format!(
            "((sel, want) => {{ const s = document.querySelector(sel); if (!s) return 'none'; const k = x => (x||'').toUpperCase().replace(/\\s+/g,' ').trim();
               const o = [...s.options].find(o => want.some(w => k(o.text).includes(k(w)) || k(o.value) === k(w))); if (!o) return 'nooption';
               if (s.value !== o.value) {{ s.value = o.value; s.dispatchEvent(new Event('change', {{bubbles:true}})); }} return 'ok'; }})({}, {})",
            json!(sel),
            json!(want)
        );
        match self.eval_str(&js)?.as_str() {
            "ok" => Ok(()),
            "none" => Err(format!("The list {sel} is not on the page")),
            _ => Err(format!("The list {sel} has no entry for {}", want.join(" / "))),
        }
    }
    /// PNG of one element, base64 (as the browser returns it).
    fn shot(&mut self, h: &str) -> Result<String, String> {
        let r = self.eval(&format!("(() => {{ const r = document.querySelector('{h}').getBoundingClientRect(); return [r.x + scrollX, r.y + scrollY, r.width, r.height]; }})()"))?;
        let n: Vec<f64> = r.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
        if n.len() != 4 || n[2] < 2.0 || n[3] < 2.0 {
            return Err("The captcha picture has no size on the page".into());
        }
        let v = self.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true, "clip": {"x": n[0], "y": n[1], "width": n[2], "height": n[3], "scale": 1}}))?;
        Ok(s(&v, "data"))
    }
}
```

**How it works, part by part:**
1. `self.find(sels).ok_or_else(|| format!("Could not find {} on the page", ...))?` — Early error with the first selector's name, for a readable message.
2. `format!("(() => {{ const e = document.querySelector('{h}'); ... }})()")` — In `format!`, `{{` and `}}` give a literal brace; `{h}` inserts the selector.
3. `Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set` — Sites built with frameworks ignore a plain `e.value = x`; calling the original setter and sending events makes the page notice the text.
4. `json!(text)` — Turns the text into a safe JavaScript string literal, with quotes and escapes.
5. `match self.eval_str(&js)?.as_str() { "ok" => Ok(()), "none" => Err(...), _ => Err(...) }` — Three results from the page script.
6. `if n.len() != 4 || n[2] < 2.0 || n[3] < 2.0` — Refuses a captcha picture with no size.
7. `Page.captureScreenshot ... "captureBeyondViewport": true, "clip": {...}` — Takes a PNG of only the captcha rectangle; the reply `data` is base64 text.

**To change it safely:**
- The picture goes only to the operator's screen through `job.captcha`; it is cleared as soon as the state moves on.

### portal.rs: impl Drop for Cdp (lines 859–874)

**Purpose:** `// always close the window and delete the temporary profile`

**Flow:**
```text
Browser.close ──► wait ≤5 s for the process to exit ──► kill if needed ──► wait ──► delete profile folder
```

**Code (verbatim, lines 912–927 of portal.rs):**
```rust
impl Drop for Cdp {
    fn drop(&mut self) {
        self.call("Browser.close", json!({})).ok();
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(5) {
            if let Ok(Some(_)) = self.child.try_wait() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        self.child.kill().ok();
        self.child.wait().ok();
        std::thread::sleep(Duration::from_millis(300));
        std::fs::remove_dir_all(&self.profile).ok();
    }
}
```

**How it works, part by part:**
1. `impl Drop for Cdp { fn drop(&mut self) {...} }` — Rust runs `drop` automatically when a value goes out of scope or is passed to `drop(...)`. Cleanup happens even if the session failed.
2. `self.child.try_wait()` — Asks if the process has finished without blocking.
3. `std::fs::remove_dir_all(&self.profile).ok();` — Deletes the whole temporary profile, including cookies and any saved session, so nothing of the sign-in stays on disk.

**To change it safely:**
- Anything that must happen at the end of a session belongs here.

### portal.rs: tests (lines 876–891)

**Purpose:** `// two unit tests: the financial-year mapping and that the recipe parses`

**Flow:**
```text
cargo test ──► fy_of for April / December / March ──► recipe JSON has captcha selectors and GSTR2B tile
```

**Code (verbatim, lines 929–944 of portal.rs):**
```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn months_map_to_fy_and_quarter() {
        assert_eq!(fy_of("2026-04"), ("2026-27".into(), 1, "April".into()));
        assert_eq!(fy_of("2026-12"), ("2026-27".into(), 3, "December".into()));
        assert_eq!(fy_of("2027-03"), ("2026-27".into(), 4, "March".into()));
    }
    #[test]
    fn recipe_parses() {
        let r: Value = serde_json::from_str(RECIPE).unwrap();
        assert!(!list(&r["captcha_img"]).is_empty());
        assert!(r["returns"]["GSTR2B"]["tile"].is_array());
    }
}
```

**How it works, part by part:**
1. `#[cfg(test)] mod tests { use super::*; ... }` — Compiled only when running `cargo test`. `use super::*` imports the parent file's names.
2. `assert_eq!(fy_of("2026-04"), ("2026-27".into(), 1, "April".into()));` — Fails the test if the two sides differ.
3. `assert!(!list(&r["captcha_img"]).is_empty());` — Fails if the list is empty.

**To change it safely:**
- Add a test whenever you change `fy_of` or the recipe structure.

---

## prototype/src/ai.rs

**What it does:** Holds everything that sends data off the PC: the optional AI model worker (masked bank narrations go out, a ledger name comes back) and the Zoho Books API client. It uses `ureq`, a blocking HTTP library. Only `https://` addresses are allowed, except addresses on this PC (a local model such as Ollama, or a test stand-in).

**Masking.** Before any narration is put in an AI request, `crate::redact` (in `main.rs`) replaces emails, UPI ids, GSTIN, PAN, IFSC codes, phone numbers and long account numbers with tags such as `[PAN-1]`, and replaces the names of known parties with `[PARTY-1]`. The amount is not sent as a number: it goes as a band such as "10,000 to 1,00,000" (`band`). The request is sent only after this step, and the text sent is stored in `ai_log.masked` so a reviewer can see exactly what left the PC.

**The ledger allow-list.** The model may answer only with a ledger name from a list the code builds (`allowed_ledgers`): ledgers already used by rules, accepted proposals, ledgers a person chose, and the built-in library. Party ledgers learned from documents are left out, so no client's customer list is sent. If the model names something else, the answer is rejected. A suggestion needs confidence of at least 50%, is stored with `basis` "AI n%", and a person must confirm it (`/api/bank/confirm`) before it counts.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `agent`, `is_loopback`, `url_ok`, `read_err` | 10–34 | HTTP client with time limits; the https-or-local rule; readable HTTP errors |
| `ai_url` | 38–56 | Address for each provider |
| `complete` | 59–82 | One model call, either Anthropic style or OpenAI style |
| `allowed_ledgers` | 86–93 | The list the model may choose from |
| `band` | 95–102 | Amount band text |
| `SYSTEM` | 104 | The instruction given to the model |
| `suggest` | 108–165 | Suggest ledgers for Suspense rows |
| `redact` (in main.rs) | main.rs 1534–1577 | Masking, explained here because `suggest` depends on it |
| `Zoho` struct, `zoho_configured` | 169–180 | Zoho session data |
| `zoho_connect` | 183–214 | Sign in and read the chart of accounts |
| `impl Zoho`: `accounts`, `has`, `chart`, `auth`, `account_of_type` | 216–237 | Small accessors |
| `create_account`, `ensure_contact`, `post` | 239–302 | Create ledger account (master first), contact, journal |
| `zoho_state`, `url_enc` | 306–318 | State code table; URL encoding |

### ai.rs: agent, is_loopback, url_ok and read_err (lines 10–34)

**Purpose:** `// one HTTP client setup, and the rule that data leaves the PC only over https (or to this PC)`

**Flow:**
```text
url ──► starts https:// ? ──► ok
        starts http:// and host is localhost/127.0.0.1/[::1]? ──► ok
        else ──► refused
HTTP error ──► "HTTP <code>: first 300 chars of the reply" 
```

**Code (verbatim, lines 10–34 of ai.rs):**
```rust
pub(crate) fn agent(timeout: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(timeout)).build()
}

pub fn is_loopback(url: &str) -> bool {
    let rest = url.split("://").nth(1).unwrap_or("");
    let host = rest.split(['/', ':']).next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1" || host == "[::1]"
}

/// HTTPS anywhere; plain HTTP only to this PC.
pub fn url_ok(url: &str) -> Result<(), String> {
    if url.starts_with("https://") || (url.starts_with("http://") && is_loopback(url)) {
        Ok(())
    } else {
        Err(format!("Refused {url}: use https, or http only to this PC"))
    }
}

fn read_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => format!("HTTP {code}: {}", r.into_string().unwrap_or_default().chars().take(300).collect::<String>()),
        other => other.to_string(),
    }
}
```

**How it works, part by part:**
1. `ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(timeout)).build()` — A `ureq` client with a 10-second connect limit and an overall limit. A builder collects settings step by step and `build()` finishes it. `pub(crate)`: `gstin.rs` uses the same client for the public search (30 seconds).
2. `url.split("://").nth(1).unwrap_or("")` — Cut the address at `://` and take the second part (`nth(1)`), or empty text.
3. `rest.split(['/', ':']).next().unwrap_or("")` — The host is the text before the first `/` or `:`.
4. `fn url_ok(url: &str) -> Result<(), String>` — Returns `Ok(())` (nothing to report) or a message.
5. `ureq::Error::Status(code, r) => format!("HTTP {code}: {}", r.into_string()...chars().take(300).collect::<String>())` — `ureq` separates 'server answered with an error code' from transport problems. Only the first 300 characters of the body are kept.
6. `other => other.to_string()` — The last arm: every other kind of error as text.

**To change it safely:**
- `url_ok` is called for the model address and for both Zoho addresses; any new outbound call must call it too.
- A host such as `localhost.evil.com` does not pass: the whole host text must equal one of the three.

### ai.rs: ai_url (lines 38–56)

**Purpose:** `// the web address and style for each AI provider`

**Flow:**
```text
provider starts "Anthropic" ──► <endpoint or api.anthropic.com>/v1/messages  (Anthropic style)
OpenAI / Google / Ollama / other (Azure, own server) ──► <endpoint or default>/chat/completions (OpenAI style)
```

**Code (verbatim, lines 38–56 of ai.rs):**
```rust
fn ai_url(provider: &str, endpoint: &str) -> (String, bool) {
    let ep = endpoint.trim().trim_end_matches('/');
    if provider.starts_with("Anthropic") {
        let base = if ep.is_empty() { "https://api.anthropic.com" } else { ep };
        return (format!("{base}/v1/messages"), true);
    }
    let base = if !ep.is_empty() {
        ep.to_string()
    } else if provider.starts_with("OpenAI") {
        "https://api.openai.com/v1".into()
    } else if provider.starts_with("Google") {
        "https://generativelanguage.googleapis.com/v1beta/openai".into()
    } else if provider.starts_with("Ollama") {
        "http://localhost:11434/v1".into()
    } else {
        String::new()
    };
    (if base.ends_with("/chat/completions") { base } else { format!("{base}/chat/completions") }, false)
}
```

**How it works, part by part:**
1. `provider.starts_with("Anthropic")` — The provider name chosen in S4 decides the style.
2. `let base = if !ep.is_empty() { ep.to_string() } else if provider.starts_with("OpenAI") {...} else if ... else { String::new() };` — A chain of `if` expressions giving the default base address.
3. `"http://localhost:11434/v1".into()` — Ollama's default local address. `.into()` makes an owned `String`.
4. `(if base.ends_with("/chat/completions") { base } else { format!("{base}/chat/completions") }, false)` — Returns a pair: the address, and `false` for 'not Anthropic style'.
5. `fn ai_url(provider: &str, endpoint: &str) -> (String, bool)` — A function can return a tuple (two values).

**To change it safely:**
- `suggest` calls `ai_url` first to test `local` mode before any key is read.

### ai.rs: complete (lines 58–82)

**Purpose:** `// send one request to the model and return its text`

**Flow:**
```text
url ──► url_ok ──► agent(60 s)
Anthropic style: POST x-api-key, anthropic-version, {model, max_tokens 300, system, messages}
other style:     POST Authorization: Bearer key (Azure: api-key header), {model, temperature 0, messages[system,user]}
reply ──► text at content[0].text  or  choices[0].message.content  ──► or "no text" error
```

**Code (verbatim, lines 58–82 of ai.rs):**
```rust
/// One completion: returns the model's text.
pub fn complete(provider: &str, model: &str, endpoint: &str, key: &str, system: &str, user: &str) -> Result<String, String> {
    let (url, anthropic) = ai_url(provider, endpoint);
    url_ok(&url)?;
    let a = agent(60);
    let v: Value = if anthropic {
        a.post(&url)
            .set("x-api-key", key)
            .set("anthropic-version", "2023-06-01")
            .send_json(json!({"model": model, "max_tokens": 300, "system": system, "messages": [{"role": "user", "content": user}]}))
            .map_err(read_err)?
            .into_json()
            .map_err(es)?
    } else {
        let mut r = a.post(&url);
        if provider.starts_with("Azure") {
            r = r.set("api-key", key);
        } else if !key.is_empty() {
            r = r.set("Authorization", &format!("Bearer {key}"));
        }
        r.send_json(json!({"model": model, "max_tokens": 300, "temperature": 0, "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}]})).map_err(read_err)?.into_json().map_err(es)?
    };
    let text = if anthropic { v["content"][0]["text"].as_str() } else { v["choices"][0]["message"]["content"].as_str() };
    text.map(|x| x.to_string()).ok_or_else(|| "The model's answer had no text".into())
}
```

**How it works, part by part:**
1. `let v: Value = if anthropic { a.post(&url).set(...).send_json(json!({...})).map_err(read_err)?.into_json().map_err(es)? } else {...};` — Both branches build a request, send it as JSON, turn failures into text, and parse the reply as JSON. `if` as an expression gives `v`.
2. `.set("x-api-key", key)` — Adds a request header.
3. `let mut r = a.post(&url); if provider.starts_with("Azure") { r = r.set("api-key", key); } else if !key.is_empty() { r = r.set("Authorization", &format!("Bearer {key}")); }` — A local model needs no key, so an empty key sends no header.
4. `"max_tokens": 300` — Caps the answer length.
5. `v["content"][0]["text"].as_str()` — Reach into the reply by key and position; `as_str()` gives `Option<&str>`.
6. `text.map(|x| x.to_string()).ok_or_else(|| "The model's answer had no text".into())` — `Option` to `Result`: absent text is an error.

**To change it safely:**
- The key is passed in as an argument and never logged; the audit line in `suggest` records only the prompt's hash.

### ai.rs: allowed_ledgers, band and SYSTEM (lines 84–104)

**Purpose:** `// the list of ledger names the model may use, amount bands, and the instruction text`

**Flow:**
```text
rule ledgers ∪ accepted proposals ∪ ledgers set by people (not party names) ∪ library names
   ──► drop empty and "Suspense" ──► sort ──► remove duplicates
band(paise): <10,000 | 10,000–1,00,000 | 1,00,000–10,00,000 | above
SYSTEM: classify one Indian bank line; identifiers are masked; one name from the list or Suspense; reply JSON only
```

**Code (verbatim, lines 84–104 of ai.rs):**
```rust
/// Ledgers the model may choose from: names already used by rules, approved memory, people and the library.
/// Party ledgers learned from documents are left out, so no client's customer list leaves the PC.
pub fn allowed_ledgers(c: &rusqlite::Connection) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = qj(c, "SELECT ledger FROM rule UNION SELECT ledger FROM proposal WHERE status='accepted' UNION SELECT ledger FROM bank WHERE basis='User' AND ledger NOT IN (SELECT party FROM doc)", &[])?.iter().map(|r| s(r, "ledger")).collect();
    v.extend(crate::classify::LIBRARY.iter().map(|x| x.1.to_string()));
    v.retain(|x| !x.is_empty() && x != "Suspense");
    v.sort();
    v.dedup();
    Ok(v)
}

fn band(p: i64) -> &'static str {
    match p {
        x if x < 1_000_000 => "under 10,000",
        x if x < 10_000_000 => "10,000 to 1,00,000",
        x if x < 100_000_000 => "1,00,000 to 10,00,000",
        _ => "above 10,00,000",
    }
}

const SYSTEM: &str = "You classify one Indian bank statement line into an accounting ledger. Identifiers in the line are masked as [TYPE-n]. Choose exactly one name from the allowed list, or Suspense when unsure. Reply with JSON only: {\"ledger\": \"<name>\", \"confidence\": <0 to 1>, \"reason\": \"<under 15 words>\"}.";
```

**How it works, part by part:**
1. `SELECT ledger FROM rule UNION SELECT ledger FROM proposal WHERE status='accepted' UNION SELECT ledger FROM bank WHERE basis='User' AND ledger NOT IN (SELECT party FROM doc)` — `UNION` joins result lists and drops duplicates. The last part excludes names that are parties of sales/purchase documents.
2. `v.extend(crate::classify::LIBRARY.iter().map(|x| x.1.to_string()));` — Adds the library's ledger names (second item of each tuple).
3. `v.retain(|x| !x.is_empty() && x != "Suspense");` — Keeps useful names only.
4. `v.sort(); v.dedup();` — `dedup` removes neighbouring duplicates, so sort first.
5. `match p { x if x < 1_000_000 => "under 10,000", ... }` — Match with guards. `1_000_000` paise is Rs 10,000; underscores are only for reading.
6. `-> &'static str` — A text that lives for the whole program (here, a literal).
7. `Reply with JSON only: {\"ledger\": ..., \"confidence\": <0 to 1>, ...}` — The model is told to answer in a fixed JSON shape so the program can read it.

**To change it safely:**
- Adding a column to the data the model sees (for example the exact amount) changes what leaves the PC; that is a privacy decision, not only a code change.

### ai.rs: suggest (checks) (lines 106–131)

**Purpose:** `// refuse to call the model unless the client has switched it on and set it up correctly`

**Flow:**
```text
ai_mode off? ──► error      model name missing? ──► error
local mode and URL not on this PC? ──► error
cloud mode and no key? ──► error
allowed ledgers empty? ──► error
```

**Code (verbatim, lines 106–131 of ai.rs):**
```rust
/// Suggests ledgers for Suspense rows. A suggestion is recorded as basis 'AI n%' and must be confirmed
/// by a person before posting (EU AI Act Art. 14 principle: human oversight).
pub fn suggest(app: &App, ids: &[i64]) -> Result<Value, String> {
    let c = app.c()?;
    let mode = db::meta_get(c, "ai_mode");
    if mode == "off" {
        return Err("AI is off for this client. Switch it on in S4 first.".into());
    }
    let provider = db::meta_get(c, "ai_provider");
    let model = db::meta_get(c, "ai_model");
    let endpoint = db::meta_get(c, "ai_endpoint");
    if model.is_empty() {
        return Err("Give the model name in S4".into());
    }
    let (url, _) = ai_url(&provider, &endpoint);
    if mode == "local" && !is_loopback(&url) {
        return Err("Local mode sends only to a model on this PC (for example Ollama at http://localhost:11434)".into());
    }
    let key = cred::get("ai_key").unwrap_or_default();
    if key.is_empty() && mode == "cloud" {
        return Err("No API key stored. Save it in S4 (it goes to Windows Credential Manager).".into());
    }
    let allowed = allowed_ledgers(c)?;
    if allowed.is_empty() {
        return Err("No ledgers to choose from yet: classify some rows or switch on the rule library first".into());
    }
```

**How it works, part by part:**
1. `let mode = db::meta_get(c, "ai_mode");` — Per-client setting: `off`, `local` or `cloud`.
2. `if mode == "local" && !is_loopback(&url)` — Local mode is a promise that nothing leaves the PC; the code enforces it.
3. `let key = cred::get("ai_key").unwrap_or_default();` — The key comes from the secret store, not from the workspace.
4. `if key.is_empty() && mode == "cloud"` — A key is needed only for cloud mode.

**To change it safely:**
- Order matters: the cheap checks come first so a person gets a clear reason without any network call.

### ai.rs: suggest (one call per Suspense row) (lines 132–165)

**Purpose:** `// mask, call the model, accept only an allowed ledger with enough confidence, log everything`

**Flow:**
```text
for each id (max 50): row in Suspense and not posted?
   masked narration ──► prompt: allowed list, direction, amount band, masked text ──► SHA-256
   complete()  ──► error text kept as outcome
   │ ok: find { ... } in the answer ──► ledger + confidence
   │      ledger in allowed list (any case) and confidence ≥ 0.5 ──► UPDATE bank: ledger, vtype, basis "AI n%"
   │      below 0.5 ──► stays in Suspense      not allowed ──► rejected
   ▼
INSERT ai_log ──► audit ──► result
```

**Code (verbatim, lines 132–165 of ai.rs):**
```rust
    let mut out = vec![];
    for id in ids.iter().take(50) {
        let Some(r) = qj(c, "SELECT id, narr, debit, credit, ledger, status FROM bank WHERE id=?1", &[id])?.pop() else { continue };
        if s(&r, "ledger") != "Suspense" || ["posted", "exported", "confirmed_posted", "paired"].contains(&s(&r, "status").as_str()) {
            continue;
        }
        let masked = crate::redact(c, &s(&r, "narr"))["masked"].as_str().unwrap_or("").to_string();
        let dr = i(&r, "debit") > 0;
        let user = format!("Allowed ledgers: {}\nDirection: {}\nAmount: {}\nNarration: {masked}", allowed.join("; "), if dr { "payment out of the bank" } else { "receipt into the bank" }, band(i(&r, "debit").max(i(&r, "credit"))));
        let sha = db::sha256_hex(format!("{SYSTEM}\n{user}").as_bytes());
        let (outcome, answer) = match complete(&provider, &model, &endpoint, &key, SYSTEM, &user) {
            Err(e) => (format!("error: {e}"), String::new()),
            Ok(text) => {
                let j: Value = text.find('{').and_then(|a| text.rfind('}').map(|b| &text[a..=b])).and_then(|x| serde_json::from_str(x).ok()).unwrap_or(json!({}));
                let led = s(&j, "ledger");
                let conf = j.get("confidence").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let hit = allowed.iter().find(|a| a.eq_ignore_ascii_case(&led)).cloned();
                match hit {
                    Some(l) if conf >= 0.5 => {
                        let vt = if l == "Cash" { "Contra" } else if dr { "Payment" } else { "Receipt" };
                        c.execute("UPDATE bank SET ledger=?1, vtype=?2, basis=?3 WHERE id=?4 AND ledger='Suspense'", params![l, vt, format!("AI {}%", (conf * 100.0).round() as i64), id]).map_err(es)?;
                        (format!("suggested {l} at {:.0}%", conf * 100.0), text)
                    }
                    Some(_) => ("kept in Suspense: confidence under 50%".into(), text),
                    None => (format!("rejected: '{led}' is not an allowed ledger"), text),
                }
            }
        };
        c.execute("INSERT INTO ai_log(ts,actor,provider,model,bank_id,prompt_sha256,masked,answer,outcome) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)", params![db::now(), app.actor, provider, model, id, sha, user, answer.chars().take(500).collect::<String>(), outcome]).map_err(es)?;
        app.audit("ai.call", &format!("row {id} provider {provider} model {model} prompt sha256 {sha}: {outcome}"))?;
        out.push(json!({"id": id, "outcome": outcome}));
    }
    Ok(json!({"results": out}))
}
```

**How it works, part by part:**
1. `let Some(r) = qj(...)?.pop() else { continue };` — Skip a missing row.
2. `crate::redact(c, &s(&r, "narr"))["masked"].as_str().unwrap_or("").to_string()` — Mask first; only the masked text is used from here.
3. `band(i(&r, "debit").max(i(...)))` — The amount is replaced by a band. (The full line is in the code block above.)
4. `db::sha256_hex(format!("{SYSTEM}\n{user}").as_bytes())` — A fingerprint of exactly what was sent.
5. `text.find('{').and_then(|a| text.rfind('}').map(|b| &text[a..=b]))` — Cuts out the text from the first `{` to the last `}`, in case the model adds words around the JSON. `&text[a..=b]` is a slice.
6. `allowed.iter().find(|a| a.eq_ignore_ascii_case(&led)).cloned()` — The allow-list check. Names outside it can never be written to the bank row.
7. `Some(l) if conf >= 0.5 => {...} Some(_) => (...) None => (...)` — Three outcomes with a guard on the first.
8. `let vt = if l == "Cash" { "Contra" } else if dr { "Payment" } else { "Receipt" };` — Voucher type from direction; a Cash ledger makes a contra.
9. `UPDATE bank SET ... WHERE id=?4 AND ledger='Suspense'` — The extra `AND ledger='Suspense'` stops the AI from overwriting a ledger a person set a moment ago.
10. `INSERT INTO ai_log(...)` — Each call is stored: time, person, provider, model, prompt hash, masked prompt, answer, outcome.

**To change it safely:**
- This function never sets `basis='User'`; only `/api/bank/confirm` does.
- Test: `tests/api_test.py` lines 180–196.

### prototype/src/main.rs: redact (masking, called by suggest) (lines 1534–1577)

**Purpose:** `// replace identifiers and known party names with numbered tags before text leaves the PC`

**Flow:**
```text
text ──► emails ──► UPI ids ──► GSTIN ──► PAN ──► IFSC ──► phone numbers ──► account numbers (9–18 digits)
   each match ──► [LABEL-n]; the same value gets the same n
party names in this workspace (≥4 chars), longest first ──► [PARTY-n]
──► {masked, counts}
```

**Code (verbatim, lines 1553–1596 of prototype/src/main.rs):**
```rust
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
1. `fn redact(c: &Connection, text: &str) -> Value` — Returns a JSON with the masked text and how many of each kind were replaced.
2. `let mut sub = |out: &mut String, re: &str, label: &str| {...};` — A closure that applies one regular expression (`regex::Regex`) and replaces every match.
3. `r.replace_all(out, |caps: &regex::Captures| {...})` — `replace_all` with a closure decides each replacement. The same text maps to the same number via a `HashMap`.
4. `r"\b\d{2}[A-Z]{5}\d{4}[A-Z][1-9A-Z]Z[0-9A-Z]\b"` — A raw string for the GSTIN pattern: 2 digits, 5 letters, 4 digits, a letter, then entity code, `Z`, check character.
5. `sub(&mut out, r"\b\d{9,18}\b", "ACCT");` — Order matters: the account-number rule runs after the more specific ones, so a GSTIN is not half-eaten as digits.
6. `hits.sort_by_key(|x| std::cmp::Reverse(x.len()));` — Longest names first, so `SHREE LAKSHMI COTTON MILLS` is replaced before `SHREE LAKSHMI`.
7. `regex::Regex::new(&format!("(?i){}", regex::escape(&nm)))` — `(?i)` ignores case; `escape` makes characters like `.` and `(` match literally.

**To change it safely:**
- `redact` is the privacy gate. Add a new pattern here when a new kind of identifier shows up in narrations.
- The same function powers the 'redaction preview' in the AI corner, so a person can see what would be sent.

### ai.rs: Zoho struct and zoho_configured (lines 169–180)

**Purpose:** `// what a Zoho session holds, and whether Zoho is set up`

**Flow:**
```text
Zoho {api, org, token, accounts: NAME → id, kinds: NAME → (name, type)}
configured = org + client id + refresh token + client secret all present
```

**Code (verbatim, lines 169–180 of ai.rs):**
```rust
pub struct Zoho {
    api: String,
    org: String,
    token: String,
    accounts: HashMap<String, String>,
    /// upper-case account name -> (name as in Zoho, account type)
    kinds: HashMap<String, (String, String)>,
}

pub fn zoho_configured(c: &rusqlite::Connection) -> bool {
    !db::meta_get(c, "zoho_org").is_empty() && !db::meta_get(c, "zoho_client_id").is_empty() && cred::has("zoho_refresh_token") && cred::has("zoho_client_secret")
}
```

**How it works, part by part:**
1. `pub struct Zoho { api: String, ... }` — Fields are private (no `pub`): other files use the methods only.
2. `accounts: HashMap<String, String>` — Upper-case account name to account id.
3. `cred::has("zoho_refresh_token") && cred::has("zoho_client_secret")` — Secrets are checked in the secret store; the workspace holds only the non-secret settings.

**To change it safely:**
- The upper-case keys make name matching case-insensitive; keep using `to_uppercase()` for every lookup.

### ai.rs: zoho_connect (lines 182–214)

**Purpose:** `// sign in with the stored refresh token and read the whole chart of accounts`

**Flow:**
```text
region (default in) ──► accounts and API base URLs ──► url_ok both
POST /oauth/v2/token (refresh_token, client_id, client_secret) ──► access_token
pages 1..20 of chartofaccounts (200 each) ──► name → id, name → (name, type) ──► until no more pages
──► Zoho
```

**Code (verbatim, lines 182–214 of ai.rs):**
```rust
/// Signs in with the stored refresh token and reads the chart of accounts.
pub fn zoho_connect(c: &rusqlite::Connection) -> Result<Zoho, String> {
    let region = db::meta_get(c, "zoho_region");
    let region = if region.is_empty() { "in".to_string() } else { region };
    let acc = db::meta_get(c, "zoho_accounts_base");
    let acc = if acc.is_empty() { format!("https://accounts.zoho.{region}") } else { acc.trim_end_matches('/').to_string() };
    let api = db::meta_get(c, "zoho_api_base");
    let api = if api.is_empty() { format!("https://www.zohoapis.{region}/books/v3") } else { api.trim_end_matches('/').to_string() };
    url_ok(&acc)?;
    url_ok(&api)?;
    let org = db::meta_get(c, "zoho_org");
    let a = agent(30);
    let tok: Value = a
        .post(&format!("{acc}/oauth/v2/token"))
        .send_form(&[("refresh_token", &cred::get("zoho_refresh_token").unwrap_or_default()), ("client_id", &db::meta_get(c, "zoho_client_id")), ("client_secret", &cred::get("zoho_client_secret").unwrap_or_default()), ("grant_type", "refresh_token")])
        .map_err(read_err)?
        .into_json()
        .map_err(es)?;
    let token = tok["access_token"].as_str().ok_or_else(|| format!("Zoho sign-in failed: {}", tok["error"].as_str().unwrap_or("no access token")))?.to_string();
    let mut accounts = HashMap::new();
    let mut kinds = HashMap::new();
    for page in 1..=20 {
        let v: Value = a.get(&format!("{api}/chartofaccounts?organization_id={org}&page={page}&per_page=200")).set("Authorization", &format!("Zoho-oauthtoken {token}")).call().map_err(read_err)?.into_json().map_err(es)?;
        for x in v["chartofaccounts"].as_array().cloned().unwrap_or_default() {
            accounts.insert(s(&x, "account_name").to_uppercase(), s(&x, "account_id"));
            kinds.insert(s(&x, "account_name").to_uppercase(), (s(&x, "account_name"), s(&x, "account_type")));
        }
        if !v["page_context"]["has_more_page"].as_bool().unwrap_or(false) {
            break;
        }
    }
    Ok(Zoho { api, org, token, accounts, kinds })
}
```

**How it works, part by part:**
1. `let region = if region.is_empty() { "in".to_string() } else { region };` — Shadowing again: a new `region` with a default.
2. `a.post(&format!("{acc}/oauth/v2/token")).send_form(&[("refresh_token", ...), ...])` — `send_form` sends form fields, as OAuth asks. The refresh token and secret come from the secret store.
3. `tok["access_token"].as_str().ok_or_else(|| format!("Zoho sign-in failed: {}", ...))?.to_string()` — No token means a readable failure message.
4. `for page in 1..=20 {` — Reads up to 20 pages, a cap that avoids an endless loop.
5. `v["page_context"]["has_more_page"].as_bool().unwrap_or(false)` — Stop when Zoho says there is no further page.
6. `Ok(Zoho { api, org, token, accounts, kinds })` — Builds the struct from variables of the same name.

**To change it safely:**
- The base URLs can be overridden in settings so tests can point at a stand-in server on this PC (`url_ok` allows that).

### ai.rs: impl Zoho: accessors (lines 216–237)

**Purpose:** `// small read-only helpers on the session`

**Flow:**
```text
accounts() count | has(name) | chart() names+types sorted | auth() header text | account_of_type(type) first id
```

**Code (verbatim, lines 216–237 of ai.rs):**
```rust
impl Zoho {
    pub fn accounts(&self) -> usize {
        self.accounts.len()
    }
    pub fn has(&self, name: &str) -> bool {
        self.accounts.contains_key(&name.to_uppercase())
    }
    /// Chart of accounts as (names, types), for the ledger cache and suggestions.
    pub fn chart(&self) -> (Vec<String>, Vec<String>) {
        let mut v: Vec<&(String, String)> = self.kinds.values().collect();
        v.sort();
        (v.iter().map(|x| x.0.clone()).collect(), v.iter().map(|x| x.1.clone()).collect())
    }
    fn auth(&self) -> String {
        format!("Zoho-oauthtoken {}", self.token)
    }
    /// The first account of a type (accounts_receivable, accounts_payable), by id.
    fn account_of_type(&self, t: &str) -> Option<String> {
        let mut v: Vec<(&String, &(String, String))> = self.kinds.iter().filter(|x| x.1 .1 == t).collect();
        v.sort();
        v.first().and_then(|x| self.accounts.get(x.0).cloned())
    }
```

**How it works, part by part:**
1. `impl Zoho { pub fn accounts(&self) -> usize {...} }` — `impl` attaches functions to a type. `&self` means 'borrow this value to read it'.
2. `self.accounts.contains_key(&name.to_uppercase())` — A yes/no lookup.
3. `let mut v: Vec<&(String, String)> = self.kinds.values().collect(); v.sort();` — Collect references to the values, then sort.
4. `x.1 .1 == t` — `x.1` is the value of the pair, `.1` of that is the account type; the space before the second `.1` is only how the code formatter (rustfmt) writes it.
5. `v.first().and_then(|x| self.accounts.get(x.0).cloned())` — First item, then its id.

**To change it safely:**
- `account_of_type("accounts_receivable")` is how party legs find their control account.

### ai.rs: Zoho::create_account (master before entry) (lines 238–254)

**Purpose:** `// create a ledger account in Zoho's chart before posting entries that use it`

**Flow:**
```text
POST /chartofaccounts {account_name, account_type} ──► code == 0? ──no──► error with Zoho's message
   │ yes
   ▼
store id in accounts and kinds ──► Ok(id)
```

**Code (verbatim, lines 238–254 of ai.rs):**
```rust
    /// Creates an account in the chart of accounts (master before entry).
    pub fn create_account(&mut self, name: &str, account_type: &str) -> Result<String, String> {
        let r: Value = agent(30)
            .post(&format!("{}/chartofaccounts?organization_id={}", self.api, self.org))
            .set("Authorization", &self.auth())
            .send_json(json!({"account_name": name, "account_type": account_type}))
            .map_err(read_err)?
            .into_json()
            .map_err(es)?;
        if r["code"].as_i64() != Some(0) {
            return Err(format!("Zoho did not create account '{name}': {}", r["message"].as_str().unwrap_or("no reason given")));
        }
        let id = r["chart_of_account"]["account_id"].as_str().map(String::from).unwrap_or_else(|| r["chart_of_account"]["account_id"].to_string());
        self.accounts.insert(name.to_uppercase(), id.clone());
        self.kinds.insert(name.to_uppercase(), (name.to_string(), account_type.to_string()));
        Ok(id)
    }
```

**How it works, part by part:**
1. `pub fn create_account(&mut self, ...)` — `&mut self` because the method changes the session's maps.
2. `r["code"].as_i64() != Some(0)` — Zoho signals success with `code: 0`.
3. `r["chart_of_account"]["account_id"].as_str().map(String::from).unwrap_or_else(|| ....to_string())` — The id may come back as text or number; both are handled.
4. `self.accounts.insert(name.to_uppercase(), id.clone());` — Remember the new account so the next lookup finds it.

**To change it safely:**
- The 0.5 rule: create the master (this call, or the Tally masters step), then post vouchers.

### ai.rs: Zoho::ensure_contact (lines 255–280)

**Purpose:** `// find a customer or vendor by exact name or create one with its GSTIN`

**Flow:**
```text
GET contacts?contact_name=<name> ──► exact (case-insensitive) match? ──► (id, false)
else POST contact {name, type, gst_treatment, gst_no?, place_of_contact?} ──► (id, true)
```

**Code (verbatim, lines 255–280 of ai.rs):**
```rust
    /// Finds a contact by exact name, or creates it (customer or vendor, with GSTIN). Returns the contact id.
    pub fn ensure_contact(&self, name: &str, vendor: bool, gstin: &str, state: &str) -> Result<(String, bool), String> {
        let q: Value = agent(30)
            .get(&format!("{}/contacts?organization_id={}&contact_name={}", self.api, self.org, url_enc(name)))
            .set("Authorization", &self.auth())
            .call()
            .map_err(read_err)?
            .into_json()
            .map_err(es)?;
        if let Some(cn) = q["contacts"].as_array().and_then(|a| a.iter().find(|x| s(x, "contact_name").eq_ignore_ascii_case(name))) {
            return Ok((s(cn, "contact_id"), false));
        }
        let mut body = json!({"contact_name": name, "contact_type": if vendor { "vendor" } else { "customer" }, "gst_treatment": if gstin.is_empty() { if vendor { "business_none" } else { "consumer" } } else { "business_gst" }});
        if !gstin.is_empty() {
            body["gst_no"] = json!(gstin);
        }
        let pc = zoho_state(state);
        if !pc.is_empty() {
            body["place_of_contact"] = json!(pc);
        }
        let r: Value = agent(30).post(&format!("{}/contacts?organization_id={}", self.api, self.org)).set("Authorization", &self.auth()).send_json(body).map_err(read_err)?.into_json().map_err(es)?;
        if r["code"].as_i64() != Some(0) {
            return Err(format!("Zoho did not create contact '{name}': {}", r["message"].as_str().unwrap_or("no reason given")));
        }
        Ok((s(&r["contact"], "contact_id"), true))
    }
```

**How it works, part by part:**
1. `url_enc(name)` — Percent-encodes the name so spaces and `&` do not break the address.
2. `a.iter().find(|x| s(x, "contact_name").eq_ignore_ascii_case(name))` — Zoho's search is partial; the code insists on an exact match.
3. `if gstin.is_empty() { if vendor { "business_none" } else { "consumer" } } else {...}` — GST treatment depends on whether there is a GSTIN.
4. `body["gst_no"] = json!(gstin);` — Adds a field to the JSON afterwards.
5. `let pc = zoho_state(state);` — State code to Zoho's place-of-contact code.
6. `Ok((s(&r["contact"], "contact_id"), true))` — The `true` tells the caller a new contact was made.

**To change it safely:**
- Contacts are created before the journal, because a party leg needs a contact id.

### ai.rs: Zoho::post (lines 281–302)

**Purpose:** `// post one voucher as a Zoho journal`

**Flow:**
```text
for each leg: party? ──► receivable/payable account + contact id
              else ──► account id by name (error if the account is not in Zoho)
   debit/credit + amount (paise ÷ 100)
body: date, reference, notes, line_items ──► POST journals ──► code 0? ──► journal id : error
```

**Code (verbatim, lines 281–302 of ai.rs):**
```rust
    /// Creates one journal. Every ledger must exist in Zoho's chart of accounts under the same name, except
    /// party legs: those post to Accounts Receivable (customer) or Accounts Payable (vendor) with the contact.
    pub fn post(&self, v: &tally::Voucher, contacts: &HashMap<String, (String, bool)>) -> Result<String, String> {
        let mut lines = vec![];
        for l in &v.legs {
            if let Some((cid, vendor)) = contacts.get(&l.ledger.to_uppercase()) {
                let t = if *vendor { "accounts_payable" } else { "accounts_receivable" };
                let id = self.account_of_type(t).ok_or_else(|| format!("No {t} account in Zoho Books' chart of accounts"))?;
                lines.push(json!({"account_id": id, "customer_id": cid, "debit_or_credit": if l.dr > 0 { "debit" } else { "credit" }, "amount": (l.dr.abs() as f64) / 100.0}));
                continue;
            }
            let id = self.accounts.get(&l.ledger.to_uppercase()).ok_or_else(|| format!("Account '{}' is not in Zoho Books' chart of accounts", l.ledger))?;
            lines.push(json!({"account_id": id, "debit_or_credit": if l.dr > 0 { "debit" } else { "credit" }, "amount": (l.dr.abs() as f64) / 100.0}));
        }
        let body = json!({"journal_date": v.date, "reference_number": if v.reference.is_empty() { &v.number } else { &v.reference }, "notes": format!("{} | {}", v.vtype, v.narration), "line_items": lines});
        let r: Value = agent(30).post(&format!("{}/journals?organization_id={}", self.api, self.org)).set("Authorization", &format!("Zoho-oauthtoken {}", self.token)).send_json(body).map_err(read_err)?.into_json().map_err(es)?;
        if r["code"].as_i64() == Some(0) {
            Ok(r["journal"]["journal_id"].as_str().map(|x| x.to_string()).unwrap_or_else(|| r["journal"]["journal_id"].to_string()))
        } else {
            Err(format!("Zoho: {}", r["message"].as_str().unwrap_or("journal not created")))
        }
    }
```

**How it works, part by part:**
1. `for l in &v.legs { if let Some((cid, vendor)) = contacts.get(&l.ledger.to_uppercase()) {...} continue; }` — Party legs are recognised by being in the `contacts` map; `continue` jumps to the next leg.
2. `if l.dr > 0 { "debit" } else { "credit" }` — Debit amounts are positive, credit negative, in `dr`.
3. `(l.dr.abs() as f64) / 100.0` — Paise to rupees as a decimal.
4. `if v.reference.is_empty() { &v.number } else { &v.reference }` — Both arms are `&String`, so they have the same type.
5. `r["journal"]["journal_id"].as_str().map(|x| x.to_string()).unwrap_or_else(...)` — Id as text, whichever form Zoho used.

**To change it safely:**
- An account missing from Zoho gives an error that names it; the person creates it through the masters step and tries again.

### ai.rs: zoho_state and url_enc (lines 305–318)

**Purpose:** `// GST state code to Zoho code; percent-encode a text for an address`

**Flow:**
```text
state code "33" ──► "TN" ; unknown ──► ""
byte: letter, digit, - _ . ~ ──► as is ; other ──► %HH
```

**Code (verbatim, lines 305–318 of ai.rs):**
```rust
/// Zoho's place-of-contact code for a GST state code.
pub fn zoho_state(code: &str) -> &'static str {
    match code {
        "01" => "JK", "02" => "HP", "03" => "PB", "04" => "CH", "05" => "UT", "06" => "HR", "07" => "DL", "08" => "RJ", "09" => "UP",
        "10" => "BR", "11" => "SK", "12" => "AR", "13" => "NL", "14" => "MN", "15" => "MZ", "16" => "TR", "17" => "ML", "18" => "AS",
        "19" => "WB", "20" => "JH", "21" => "OR", "22" => "CG", "23" => "MP", "24" => "GJ", "26" => "DN", "27" => "MH", "29" => "KA",
        "30" => "GA", "31" => "LD", "32" => "KL", "33" => "TN", "34" => "PY", "35" => "AN", "36" => "TG", "37" => "AP", "38" => "LA",
        _ => "",
    }
}

fn url_enc(x: &str) -> String {
    x.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
```

**How it works, part by part:**
1. `match code { "01" => "JK", ... _ => "" }` — A lookup table as a `match`; several arms on one line.
2. `pub fn zoho_state(code: &str) -> &'static str` — Returns a text that is part of the program itself.
3. `x.bytes().map(|b| if ... { (b as char).to_string() } else { format!("%{b:02X}") }).collect()` — Walks the bytes; `{b:02X}` writes two capital hex digits. `collect()` joins the pieces into one `String`.
4. `b"-_.~".contains(&b)` — A byte-string literal: a list of bytes.

**To change it safely:**
- Add a state code here if Zoho adds one.

---

## prototype/src/cred.rs

**What it does:** Keeps secrets (the AI key, the Zoho client secret and refresh token) out of workspace and settings files. On Windows they live in Windows Credential Manager, under the target name `VoucherFlow/<name>`, which Windows protects with the signed-in user's account. On other systems (tests) they live in memory, or come from an environment variable `VF_SECRET_<NAME>`. The file has two versions of the same small module `imp`, and `#[cfg(windows)]` / `#[cfg(not(windows))]` choose which one is compiled.

**Windows Credential Manager calls used** (from the `windows-sys` crate, `Win32::Security::Credentials`):

| Call | What it does here |
|---|---|
| `CredWriteW` | Saves one generic credential: target name, user name, secret bytes; kept for this PC (`CRED_PERSIST_LOCAL_MACHINE`) |
| `CredReadW` | Looks up a credential by target name; Windows allocates a record |
| `CredFree` | Releases the record that `CredReadW` allocated |
| `CredDeleteW` | Removes a credential |

The trailing `W` means the "wide" version: text is UTF-16 with a closing zero.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `imp::wide`, `imp::put` (Windows) | 9–32 | UTF-16 text; write a credential |
| `imp::get` (Windows) | 33–46 | Read a credential |
| `imp::del` (Windows) | 47–53 | Delete a credential |
| `imp` (not Windows) | 56–73 | In-memory store for tests |
| `target`, `put`, `get`, `del`, `has` | 75–97 | The public functions the rest of the program uses |

### cred.rs: Windows: wide and put (lines 5–32)

**Purpose:** `// save a secret in Windows Credential Manager`

**Flow:**
```text
name ──► UTF-16 + zero  (target, user "VoucherFlow")
secret ──► bytes
fill a zeroed CREDENTIALW: type generic, target, user, blob, persist local machine
CredWriteW ──► non-zero = saved ──► Ok / Err("refused")
```

**Code (verbatim, lines 5–32 of cred.rs):**
```rust
#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    pub fn put(target: &str, secret: &str) -> Result<(), String> {
        let mut t = wide(target);
        let mut user = wide("VoucherFlow");
        let mut blob = secret.as_bytes().to_vec();
        // SAFETY: every pointer refers to a buffer that outlives the call; the struct is zeroed first.
        let ok = unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = t.as_mut_ptr();
            c.UserName = user.as_mut_ptr();
            c.CredentialBlobSize = blob.len() as u32;
            c.CredentialBlob = blob.as_mut_ptr();
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0)
        };
        if ok != 0 {
            Ok(())
        } else {
            Err("Windows Credential Manager refused to store the secret".into())
        }
    }
```

**How it works, part by part:**
1. `#[cfg(windows)] mod imp {` — This module exists only in a Windows build.
2. `use windows_sys::Win32::Security::Credentials::{CredDeleteW, ... CREDENTIALW, ...};` — Imports the raw Windows functions and the record type, as declared by the `windows-sys` crate.
3. `s.encode_utf16().chain(std::iter::once(0)).collect()` — Turns the text into 16-bit units, then adds one zero at the end, as Windows expects. `chain` appends one more item to an iterator.
4. `let mut t = wide(target);` — `mut` because Windows takes a pointer that is allowed to write, so the buffer must be mutable.
5. `// SAFETY: every pointer refers to a buffer that outlives the call; the struct is zeroed first.` — A promise written for the reader: why the `unsafe` block is correct. Rust cannot check raw pointers, so the author states the conditions.
6. `let ok = unsafe { ... };` — `unsafe` allows what the compiler cannot verify: calling a foreign Windows function and handling raw pointers.
7. `let mut c: CREDENTIALW = std::mem::zeroed();` — Creates the record with every byte 0, so unset fields are safe (null and 0).
8. `c.TargetName = t.as_mut_ptr();` — A raw pointer to the first character of the buffer.
9. `c.CredentialBlobSize = blob.len() as u32;` — Windows wants the length as a 32-bit number.
10. `CredWriteW(&c, 0)` — Passes a pointer to the record (`&c`); 0 is the flags. Returns non-zero on success.
11. `if ok != 0 { Ok(()) } else { Err("...".into()) }` — Windows returns 0 for failure.

**To change it safely:**
- The secret never goes into a file we write; Windows keeps it. Keep the `// SAFETY:` comments true if you change the code.
- Cannot be run on Linux; the Linux build uses the in-memory version below.

### cred.rs: Windows: get and del (lines 33–53)

**Purpose:** `// read a secret back, and delete one`

**Flow:**
```text
get: wide(target) ──► CredReadW ──► 0 or null? ──► None
     copy blob bytes into a Vec ──► CredFree ──► text from UTF-8 (or None)
del: CredDeleteW(target)
```

**Code (verbatim, lines 33–53 of cred.rs):**
```rust
    pub fn get(target: &str) -> Option<String> {
        let t = wide(target);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW allocates *p on success; the blob is copied out before CredFree releases it.
        unsafe {
            if CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 || p.is_null() {
                return None;
            }
            let c = &*p;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            CredFree(p as *const core::ffi::c_void);
            String::from_utf8(bytes).ok()
        }
    }
    pub fn del(target: &str) {
        let t = wide(target);
        // SAFETY: plain call with a NUL-terminated wide string.
        unsafe {
            CredDeleteW(t.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
```

**How it works, part by part:**
1. `let mut p: *mut CREDENTIALW = std::ptr::null_mut();` — A raw pointer that starts as null; Windows will fill it in.
2. `CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 || p.is_null()` — `&mut p` gives Windows the address of our pointer to fill. A result of 0 means not found.
3. `let c = &*p;` — Turn the raw pointer into a normal reference. `*p` follows the pointer, `&` borrows it.
4. `std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()` — Views the secret's bytes in Windows' memory as a slice, then copies them with `to_vec()` into memory Rust owns.
5. `CredFree(p as *const core::ffi::c_void);` — Returns Windows' memory. The copy was made first, so nothing is used after freeing.
6. `String::from_utf8(bytes).ok()` — Bytes to text; invalid text gives `None`.
7. `CredDeleteW(t.as_ptr(), CRED_TYPE_GENERIC, 0);` — The result is ignored: deleting something that is not there is fine.

**To change it safely:**
- Always copy out of the Windows record before `CredFree`.

### cred.rs: Not Windows: in-memory store (lines 56–73)

**Purpose:** `// a stand-in so tests and Linux builds work without Credential Manager`

**Flow:**
```text
static STORE: Mutex<Option<HashMap>> ──► put inserts, get reads, del removes
```

**Code (verbatim, lines 56–73 of cred.rs):**
```rust
#[cfg(not(windows))]
mod imp {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static STORE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    pub fn put(target: &str, secret: &str) -> Result<(), String> {
        STORE.lock().unwrap().get_or_insert_with(HashMap::new).insert(target.into(), secret.into());
        Ok(())
    }
    pub fn get(target: &str) -> Option<String> {
        STORE.lock().unwrap().as_ref().and_then(|m| m.get(target).cloned())
    }
    pub fn del(target: &str) {
        if let Some(m) = STORE.lock().unwrap().as_mut() {
            m.remove(target);
        }
    }
}
```

**How it works, part by part:**
1. `#[cfg(not(windows))] mod imp {` — The opposite condition: compiled everywhere except Windows. The two `imp` modules have the same function names, so callers need no change.
2. `static STORE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);` — A global table, created empty and protected by a lock.
3. `STORE.lock().unwrap().get_or_insert_with(HashMap::new).insert(target.into(), secret.into());` — Create the table the first time, then add the pair.
4. `STORE.lock().unwrap().as_ref().and_then(|m| m.get(target).cloned())` — `as_ref()` borrows the option's content; `get` finds the key; `cloned()` copies the text out.

**To change it safely:**
- Nothing is saved to disk in this build; secrets disappear when the program ends.

### cred.rs: public functions: target, put, get, del, has (lines 75–97)

**Purpose:** `// the four calls the rest of the program uses`

**Flow:**
```text
put(name, secret): blank? ──► delete ; else store trimmed under "VoucherFlow/<name>"
get(name): env VF_SECRET_<NAME> (non-empty) ──► else store
has(name) = get(name).is_some()
```

**Code (verbatim, lines 75–97 of cred.rs):**
```rust
fn target(name: &str) -> String {
    format!("VoucherFlow/{name}")
}

pub fn put(name: &str, secret: &str) -> Result<(), String> {
    if secret.trim().is_empty() {
        del(name);
        return Ok(());
    }
    imp::put(&target(name), secret.trim())
}

pub fn get(name: &str) -> Option<String> {
    std::env::var(format!("VF_SECRET_{}", name.to_uppercase().replace(['/', '-', ' '], "_"))).ok().filter(|v| !v.is_empty()).or_else(|| imp::get(&target(name)))
}

pub fn del(name: &str) {
    imp::del(&target(name))
}

pub fn has(name: &str) -> bool {
    get(name).is_some()
}
```

**How it works, part by part:**
1. `format!("VoucherFlow/{name}")` — Every secret is stored under a name beginning `VoucherFlow/`, so it is easy to find in Windows Credential Manager.
2. `if secret.trim().is_empty() { del(name); return Ok(()); }` — Saving an empty key removes the stored one (`/api/ai/key` uses this).
3. `std::env::var(format!("VF_SECRET_{}", name.to_uppercase().replace(['/', '-', ' '], "_"))).ok().filter(|v| !v.is_empty()).or_else(|| imp::get(&target(name)))` — First look at an environment variable (useful for tests and servers), then at the store. `ok()` turns a missing variable into `None`; `filter` drops empty values; `or_else` runs the fallback only if still `None`.
4. `imp::put(&target(name), secret.trim())` — `imp::` reaches into whichever module the build selected.

**To change it safely:**
- Callers: `ai::suggest`, `ai::zoho_connect`, and the secret routes in `v3::route` (lines 478–511).
- Never put a secret value in `audit`, `ai_log` or the workspace; those routes record only that a secret was stored.

