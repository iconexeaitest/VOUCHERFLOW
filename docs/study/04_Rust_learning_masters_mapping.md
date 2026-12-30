# Study 4 · Rust: learning, global rules, suggestions, rate-wise map and masters

This part covers the seven Rust files that make Voucherflow "learn" and prepare ledgers: `coa.rs` and `coa_data.rs` (the default chart of accounts and the ledger suggester), `firm.rs` (rules and bank-statement profiles shared by all clients on one PC), `ledmap.rs` (rate-wise sales and purchase ledger map), `masters.rs` (create ledger masters before vouchers), `split.rs` (one bank row split over several ledgers) and `bankx.rs` (payment mode, UTR, auditor flags, contra pairing, similarity, rule ageing). Four functions in `main.rs` tie them together: `learn`, `mine_proposals`, `decide_proposal` and `bank_set`. Study 1 documents `main.rs`; here you only see how it calls these modules.

Two conventions help throughout. Money is an integer number of paise (1/100 rupee), so ₹1,500.00 is `150000`; no floating point touches money. The `basis` column of a bank row says who set its ledger: `User`, `Rule 3`, `Memory ...`, `Global G2`, `Similar 72%`, `Split rule #4`, `Pair` or `Unmatched`.

## Rust you will meet in this part

| Rust you will meet | Meaning | Example from this codebase |
|---|---|---|
| Constant table of tuples | A fixed list compiled into the program; each entry is a tuple of text values | `pub const ZOHO_TYPES: &[(&str, &str, &str)] = &[` |
| `Option` / `Result` and `?` | `Option` is "a value or nothing"; `Result` is "a value or an error". `?` returns the error to the caller at once | `let p = path().ok_or("Firm store not set up")?;` |
| `match` | Choose one branch by value; `|` joins several values; `_` is "anything else" | `"Cash-in-Hand" => "cash",` |
| `matches!` macro | True when a value fits one of the listed patterns | `let income = matches!(*group, "Direct Incomes" | "Indirect Incomes");` |
| Closures and iterator chains | `|x| ...` is a small unnamed function; `.iter().find().map()` walks a list step by step | `LEDGERS.iter().find(|x| x.0.eq_ignore_ascii_case(name.trim())).map(|x| (x.0, x.1, x.2))` |
| `let ... else` | Take the good case or leave the function at once | `let Ok(f) = open() else { return vec![] };` |
| `HashMap` with `entry` | Look up a key; make a default entry when absent; then change it in place | `let e = combos.entry((l.0.clone(), sup.to_string())).or_default();` |
| `s()`, `i()`, `json!` | Helpers from `main.rs`: `s(&row,"col")` reads text, `i(&row,"col")` reads a whole number from a JSON row; `json!` builds JSON | `put(&s(&r, "ledger"), 100.0 + i(&r, "hits").min(50) as f64 / 10.0, group_for(&s(&r, "ledger")), "client rule");` |
| SQL with `execute` and `map_err(es)?` | Run SQL with `?1, ?2` placeholders; `es` turns a database error into a text message | `c.execute("DELETE FROM grule_off WHERE grule_id=?1", [id]).map_err(es)?;` |
| `static` + `OnceLock` | A value built once, on first use, and reused (here a compiled regex) | `static R: OnceLock<Regex> = OnceLock::new();` |

## prototype/src/coa.rs

**What it does:** Suggests ledger names for a box on screen or a bank narration. It ranks what this client already learned first, then ledgers that exist in the client's Tally or Zoho books, then the standard library in `coa_data.rs`. It also guesses a Tally group or Zoho type for a ledger name, and scores the suggester against rows a person classified (the self-learning test).

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| imports, `Lib`, `tally_group_ok`, `zoho_type_ok`, `zoho_type_name` | 7–26 | Pull in helpers; check a group or type is known; show a Zoho type's display name |
| `tally_to_zoho` | 28–47 | Map a Tally group to a Zoho account type |
| `lookup` | 49–52 | Find a standard ledger by exact name |
| `WEAK` | 54–55 | Words too general to choose a ledger from a narration |
| `keyword_ledger` | 57–78 | Best library ledger for a bank narration, by keyword |
| `guess` | 80–126 | Group for a ledger name: library, GST words, other words, library keywords |
| `books_list` | 128–137 | Read the client's cached Tally or Zoho ledger list |
| `words`, `overlap`, `fits` | 139–162 | Word match score and the context filter |
| `suggest` | 164–248 | Ranked suggestions, in three parts below |
| `learning_test` | 250–274 | Score the suggester against rows a person classified |
| `groups_json` | 276–282 | Group or type list for the screen's drop-down |
| `tests` | 284–313 | Three unit tests |

### coa.rs: imports, Lib and the three small checks (lines 7–26)

**Purpose:** `// bring in the helpers and answer "is this group or type known, and what is it called?"`

**Flow:**
```
group text ──► scan TALLY_GROUPS / ZOHO_TYPES ──► found? ──yes──► true / display name
                                                    │no
                                                    ▼
                                          false / the raw text back
```

**Code (verbatim, lines 7–26 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `use crate::classify::{clean, matches, memory_key};` — `use` imports names so they can be written short. `clean` upper-cases and strips punctuation; `matches` tests keywords against a narration; `memory_key` makes the counterparty key (for example `ACME TRADERS`).
2. `use crate::{db, i, qj, s};` — the database module and the JSON-row helpers from `main.rs`.
3. `type Lib = (&'static str, &'static str, &'static str, &'static str);` — a nickname for one library row: name, Tally group, Zoho type, keywords. `'static` means the text lives for the whole run (it is compiled into the program).
4. `pub fn tally_group_ok(g: &str) -> bool` — `pub` lets other files call it; `&str` is borrowed text. `TALLY_GROUPS.iter().any(|x| x.0.eq_ignore_ascii_case(g))` asks "does any entry have first field equal to `g`, ignoring case?". `x.0` is the first field of a tuple.
5. `zoho_type_name` — `.find(...)` gives an `Option`; `.map(|x| x.1.to_string())` converts the display name to an owned `String`; `.unwrap_or_else(|| t.to_string())` falls back to the code itself when not found.

**To change it safely:**
- Tally groups are a fixed list of 28; the test `data_is_consistent` fails if a library row names a group not in the list.

### coa.rs: tally_to_zoho (lines 28–47)

**Purpose:** `// translate a Tally group into the nearest Zoho Books account type`

**Flow:**
```
Tally group ──► match on text ──► "Bank Accounts" ──► "bank"
                     │            "Sundry Debtors" ──► "accounts_receivable"
                     │            ... more arms
                     └─ anything else ──► "expense"
```

**Code (verbatim, lines 28–47 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `match group { ... }` — compares `group` with each text in turn; the first that fits wins.
2. `"Bank OD A/c" | "Secured Loans" | ...` — `|` means "or": any of these texts gives the same answer.
3. `_ => "expense"` — `_` catches everything else, so an unknown group still gets an answer. The function returns `&'static str` because every answer is a text written in the program.
4. Several Tally groups share one Zoho type: both "Purchase Accounts" and "Direct Expenses" become `cost_of_goods_sold`.

**To change it safely:**
- `masters.rs` (`need_for`) calls this when a ledger has a Tally group but no Zoho type. Keep each answer a value that exists in `ZOHO_TYPES`.

### coa.rs: lookup and WEAK (lines 49–55)

**Purpose:** `// find a standard ledger by name, and list words too vague to pick a ledger from a narration`

**Flow:**
```
name ──► trim ──► compare each LEDGERS row (ignore case) ──► Some(name, group, zoho) or None
```

**Code (verbatim, lines 49–55 of prototype/src/coa.rs):**
```rust
/// Library entry by exact name (case ignored).
pub fn lookup(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    LEDGERS.iter().find(|x| x.0.eq_ignore_ascii_case(name.trim())).map(|x| (x.0, x.1, x.2))
}

/// Keywords too general to point at one ledger from a bank narration.
const WEAK: &[&str] = &["SALES", "PURCHASE", "BILL", "INVOICE", "GST SALES", "EXPORT", "SEZ", "PAYMENT", "TRANSFER", "CHARGES", "INCOME", "EXPENSE", "EXPENSES", "NEFT", "RTGS", "IMPS", "UPI", "NACH", "ACH", "ECS", "CHQ", "CHEQUE", "CLG", "MMT", "INB", "TRF"];
```

> Beta 1.5: `WEAK` now lists payment channels such as NEFT. A channel word alone must not give a Library vote.

**How it works, part by part:**
1. `-> Option<(&'static str, &'static str, &'static str)>` — the answer is either `Some((name, group, zoho))` or `None`.
2. `.map(|x| (x.0, x.1, x.2))` — keeps three of the four fields and drops the keywords.
3. `const WEAK: &[&str] = &[...]` — a list of words. A keyword in this list never decides a ledger alone ("PAYMENT" fits too many rows).

**To change it safely:**
- `keyword_ledger`, `guess` and `suggest` all skip `WEAK`. Adding a word here makes all three stricter at once.

### coa.rs: keyword_ledger (lines 57–78)

**Purpose:** `// choose the best library ledger for a bank narration by its longest matching keyword`

**Flow:**
```
narration ──► clean ──► for each library ledger
                          │ skip Sales / Purchase / Suspense / names with %
                          │ skip income ledger on a withdrawal, expense ledger on a deposit
                          ▼
                    for each keyword (not WEAK) ──► in narration? ──► longer than best so far? ──► keep
                          ▼
                    best ledger + keyword, or None
```

**Code (verbatim, lines 58–79 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `pub fn keyword_ledger(narr: &str, debit: bool) -> Option<(String, String)>` — `debit` is true for a withdrawal. Returns the ledger and the keyword that chose it.
2. `let mut best: Option<(usize, &str, String)> = None;` — `mut` allows change later. Starts empty; holds (keyword length, ledger name, keyword).
3. `for (name, group, _, kws) in LEDGERS` — takes each tuple apart. `_` ignores the Zoho field. Because `LEDGERS` is a list of references, `group` is a reference to a text, so the code writes `*group` to read the text itself.
4. `matches!(*group, "Sales Accounts" | ...) || name.contains('%')` — `matches!` is a macro (a code generator) that is true if the value fits one pattern. A bank row never decides a GST rate, so sales, purchase, suspense and rate ledgers (names with `%`) are skipped. Do not confuse it with the function `matches(k, &c)` from `classify`, which tests keywords.
5. `if (income && debit) || (expense && !debit) { continue; }` — an income ledger cannot answer money going out; an expense ledger cannot answer money coming in. `continue` jumps to the next ledger.
6. `kws.split('|').map(str::trim).filter(|k| ... )` — cuts the keyword text at `|`, trims spaces and drops blanks and weak words. `str::trim` passes an existing function instead of a closure.
7. `best.as_ref().map(|b| k.len() > b.0).unwrap_or(true)` — "is this keyword longer than the best so far, or is there no best yet?". `as_ref()` looks inside the `Option` without taking it.
8. `best.map(|b| (b.1.to_string(), b.2))` — turn the stored tuple into the returned pair.

**To change it safely:**
- Used by `mine_proposals` in `main.rs` for the library tier. Test `keyword_from_narration` covers the TANGEDCO electricity case and the income-on-withdrawal rule.

### coa.rs: guess (lines 80–126)

**Purpose:** `// guess a Tally group and Zoho type for a ledger name that is not a party`

**Flow:**
```
name ──► in library? ──yes──► its group + type ("standard ledger")
            │no
            ▼
   GST word + OUTPUT/PAYABLE/RCM ──► Duties & Taxes, output_tax
   GST word + INPUT/CREDIT/ITC   ──► Duties & Taxes, input_tax
   TDS/TCS/GST/PF/ESI            ──► Duties & Taxes
   SALES / PURCHASE / BANK / OD / CASH / ROUND ──► matching group
            │none fit
            ▼
   longest library keyword (4+ letters) inside the name ──► that ledger's group, or None
```

**Code (verbatim, lines 81–127 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `if let Some((_, g, z)) = lookup(name) { return Some(...) }` — `if let` runs the block only when `lookup` gave `Some`; it unpacks the tuple in the same step. `.into()` turns `&str` into `String`.
2. `let has = |w: &str| u.split(' ').any(|x| x == w);` — a closure stored in a variable: "is `w` one whole word of the cleaned name?".
3. `let rule = |g, z, why| Some((g.to_string(), ...));` — a second closure that builds the answer, so each rule below is one short line.
4. The first two `if` lines separate output tax (a liability) from input tax (an asset) by the words around CGST/SGST/IGST. Order matters: the first rule that fits returns.
5. `has("PROFESSIONAL") && has("TAX")` inside an `||` chain — `&&` binds tighter than `||`, so this is "TDS, TCS, GST, PF, ESI, or (PROFESSIONAL and TAX)".
6. The bank rule needs BANK plus a hint (CA, SB, CURRENT, SAVINGS, or three digits). `u.chars().filter(|c| c.is_ascii_digit()).count() >= 3` counts the digits in the name.
7. `let mut best: Option<(usize, &Lib)> = None;` and the loop — the same longest-keyword search as before, but over the ledger name, with keywords of four or more letters.
8. `best.map(|(_, l)| (l.1.to_string(), l.2.to_string(), format!("like standard ledger {}", l.0)))` — `format!` builds a text; the third value is the basis shown to the person.

**To change it safely:**
- `masters::need_for` calls it last, after the person's group, party, role and bank checks. Test `guesses_groups` pins six examples. Reorder rules with care: "Output CGST 9%" must hit the output rule before the GST word rule.

### coa.rs: books_list (lines 128–137)

**Purpose:** `// read the client's cached ledger list (Tally name+parent or Zoho name+type)`

**Flow:**
```
meta "books" ──► zoho? ──► read "zoho_accounts" : read "tally_ledgers"
                              │
                              ▼
                 JSON {names:[...], parents|types:[...]} ──► pair name i with group i
                              ▼
                 ("zoho"|"tally", [(name, group)])
```

**Code (verbatim, lines 129–138 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `db::meta_get(c, "books")` — reads one setting of this client from the `meta` table.
2. `serde_json::from_str(...).unwrap_or(json!({}))` — parse the stored JSON text; if it is broken use an empty object. `unwrap_or` gives a default instead of stopping.
3. `v.get("names").and_then(|a| a.as_array()).map(...).unwrap_or_default()` — a chain where each step may fail (key missing, not an array). `and_then` continues only on success; `unwrap_or_default()` returns an empty list if any step failed.
4. `v.get("parents").or_else(|| v.get("types"))` — Tally stores `parents`, Zoho stores `types`; try one, then the other.
5. `names.into_iter().enumerate().map(|(k, n)| (n, groups.get(k).cloned().unwrap_or_default()))` — pairs name number `k` with group number `k`; a missing group becomes empty text.
6. The last line returns a tuple `(books, list)`; `if ... { } else { }` is an expression that yields a value.

**To change it safely:**
- The cache is written by `masters::save_tally_list` (Tally) and the Zoho connect code. Keep the two JSON key names in step.

### coa.rs: words, overlap and fits (lines 139–162)

**Purpose:** `// score how many typed words appear in a ledger name, and filter groups by where the ledger will be used`

**Flow:**
```
typed words ──► for each: any name word starts with it (or contains it, if 4+ letters)? ──► hits / words = 0..1
context ("sales","purchase","bank_dr","bank_cr") + group ──► allowed? yes/no
```

**Code (verbatim, lines 140–163 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `words` — `clean(x)` then split at spaces, keep words of 2+ letters, `.map(String::from)` makes owned texts, `.collect()` gathers them into a `Vec<String>`; the return type tells `collect` what to build.
2. `overlap(q: &[String], name: &str) -> f64` — `&[String]` is a borrowed list. `q.is_empty()` guards against dividing by zero.
3. `x.starts_with(w.as_str()) || (w.len() >= 4 && x.contains(w.as_str()))` — a typed word counts when it starts a name word, or sits inside it for words of 4+ letters. So "elec" hits "ELECTRICITY".
4. `hit as f64 / q.len() as f64` — `as f64` converts a whole number to a decimal number before dividing.
5. `fits(ctx, group)` — a `match` on the context. A sales box accepts only sales, direct-income and tax groups; a bank withdrawal (`bank_dr`) rejects income groups; a bank deposit (`bank_cr`) rejects purchase and expense groups.

**To change it safely:**
- The context names are passed from the screen and from `learning_test`. Add a new context here and in the caller together.

### coa.rs: suggest, part 1 — the scoreboard and group lookup (lines 164–188)

**Purpose:** `// set up a scoreboard of candidate ledgers, one entry per name, keeping its best score`

**Flow:**
```
suggest(query, context, limit, learned?)
   ├─ words + cleaned text of the query
   ├─ books_list ──► (books, list)
   ├─ scoreboard: UPPER NAME ──► (score, name, group, source)
   ├─ put(name, score, group, source): ignore blank/"Suspense"; keep the higher score
   └─ group_for(name): group in the books ──► else guess() ──► Zoho type shown as display name
```

**Code (verbatim, lines 165–189 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `pub fn suggest(c: &Connection, q: &str, ctx: &str, limit: usize, learned: bool) -> Vec<Value>` — `c` is the open client database, `q` the typed text or narration, `ctx` where the ledger is used, `limit` how many to return. `learned = false` hides what the client taught the tool (used by the out-of-sample test).
2. `let mut out: HashMap<String, (f64, String, String, String)> = HashMap::new();` — a dictionary. The key is the upper-case name, so "Rent" from two sources is one entry. The value holds score, name, group, source.
3. `let mut put = |name: &str, score: f64, group: String, source: &str| { ... };` — a closure that changes `out`, so it is declared `mut`. `return;` inside a closure leaves only the closure.
4. `out.entry(name.to_uppercase()).or_insert((0.0, ...))` — gets the existing entry, or inserts a new one with score zero, and returns a mutable reference `e`.
5. `*e = (score, ..., if group.is_empty() { e.2.clone() } else { group }, ...)` — `*e =` replaces the stored tuple; a new score keeps the old group when the new source gave none.
6. `let group_for = |name: &str| -> String { ... };` — closure with a declared return type. `.filter(|g| !g.is_empty())` rejects an empty group so the code falls through to `guess`.
7. `return if books == "zoho" { zoho_type_name(&g) } else { g };` — for Zoho books the stored code (`income`) is shown as its display name (`Income`).

**To change it safely:**
- `"Suspense"` is never offered: Suspense is the parking account, not an answer. Changing that changes every ledger box.

### coa.rs: suggest, part 2 — what this client learned (lines 189–222)

**Purpose:** `// score ledgers by this client's own rules, approved memory, corrections and past use`

**Flow:**
```
learned? ──no──► skip
   │yes
   ├─ active client rule matches text ──► 100 + hits/10   "client rule"
   ├─ memory key k:
   │     proposal accepted/promoted/global, key "k|..." ──► 95 + support/10   "learned memory"
   │     corrections to the same key ──► 80 + count/4                         "your corrections"
   └─ ledgers used in User/Rule bank rows and sales/purchase documents,
      sharing words with the query ──► 50 + overlap*25 + uses/10             "used here"
```

**Code (verbatim, lines 190–223 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `if let Ok(rules) = qj(c, "SELECT pattern, ledger, (SELECT COUNT(*) ...) hits FROM rule r WHERE active=1", &[])` — run SQL; `qj` returns a list of JSON rows. `if let Ok(..)` skips the block silently if the query fails. The inner `SELECT COUNT(*)` counts bank rows that this rule classified.
2. `for r in rules { if matches(&s(&r, "pattern"), &qc) { ... } }` — a rule applies when its keyword pattern matches the cleaned query text.
3. `100.0 + i(&r, "hits").min(50) as f64 / 10.0` — `i()` reads a whole number; `.min(50)` caps it, so a rule gets at most +5 for popularity.
4. `let k = memory_key(q); if !k.is_empty() { ... }` — memory is keyed by counterparty ("ACME TRADERS"), stored as `ACME TRADERS|Dr` in the `proposal` table.
5. `&[&format!("{k}|%")]` — a SQL parameter: key followed by anything, so both Dr and Cr entries match. `{k}` inside `format!` inserts the variable.
6. `status IN ('accepted','promoted','global')` — only proposals a person approved count. An open proposal never feeds a suggestion.
7. The `correction` query groups past manual changes: `COUNT(*) n ... GROUP BY to_ledger`. More corrections to one ledger give a higher score, capped at 40.
8. The "used here" query joins two sources with `UNION ALL`: bank rows set by a person or a rule, and ledgers on sales or purchase documents. It then scores by word overlap with the query. This tier tops out at 80, so a client rule (100+) or memory (95+) always beats it.

**To change it safely:**
- The score bands (100, 95, 80, 50) fix the order of sources. Keep rule above memory above corrections above past use. The test `learning_test` shows the effect.

### coa.rs: suggest, part 3 — books, library, sort (lines 223–248)

**Purpose:** `// add ledgers from the client's books and the standard library, then sort and return the best few`

**Flow:**
```
ledgers in books ──► overlap > 0 and group fits ──► 40 + overlap*30
library rows fitting context ──► name overlap: 20 + overlap*30
                              └─ narration keyword: 25 + length/2
all candidates ──► sort by score (high first), then name ──► first `limit` ──► JSON list
```

**Code (verbatim, lines 224–249 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `for (name, g) in &list` — loop over the books list by reference (`&`), so the list is not used up.
2. `fits(ctx, &tg)` — a Tally ledger shows only if its group suits the context. Zoho ledgers have no Tally group (`tg` is empty), so they always pass.
3. `for (name, g, z, kws) in LEDGERS` — each library ledger. `.filter(|k| matches(k, &qc))` keeps keywords found in the query; `.map(|k| k.len()).max().unwrap_or(0)` takes the longest, or 0.
4. `let score = if ov > 0.0 { 20.0 + ov * 30.0 } else { 0.0 } + if kw > 0 { ... } else { 0.0 };` — two `if` expressions added together. A library ledger needs a name match or a keyword to score above zero.
5. `out.into_values().collect()` — take the scoreboard's values into a list; `into_values` consumes the map.
6. `v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(Equal).then(a.1.cmp(&b.1)))` — decimal numbers cannot be compared with `cmp`, so `partial_cmp` is used. `b` before `a` gives high-to-low. `.then(...)` breaks ties by name.
7. `.take(limit).map(|(sc, n, g, src)| json!({...}))` — keep the first `limit`; build one JSON object each. `(sc * 10.0).round() / 10.0` rounds the score to one decimal.

**To change it safely:**
- The screen shows `source` beside each name ("client rule", "in Tally", "standard library"). If you add a tier, give it a clear label and a score band.

### coa.rs: learning_test (lines 250–274)

**Purpose:** `// measure how often the suggester puts the person's own ledger first, with and without learning`

**Flow:**
```
last 400 rows a person classified (basis 'User')
      │
      ├─ run(learned = true)  ┐ for each row: suggest(narration, Dr/Cr context, 3)
      └─ run(learned = false) ┘   position of the person's ledger?  0 → hit@1, 0..2 → hit@3, none → missed (max 15 listed)
                              ▼
        {with_learning: {rows, hit1, hit3, missed}, without_learning: {...}}
```

**Code (verbatim, lines 251–275 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `qj(...).unwrap_or_default()` — if the query fails, use an empty list.
2. `let run = |learned: bool| { ... };` — a closure called twice, once per mode. It borrows `gold` and `c`.
3. `let (mut h1, mut h3, mut miss) = (0, 0, vec![]);` — three variables set in one line. `vec![]` is an empty list.
4. `sug.iter().position(|x| s(x, "name").to_uppercase() == want)` — index of the first suggestion equal to the person's ledger, as `Option<usize>`.
5. `if pos == Some(0)` — compares an `Option` with `Some(0)`, meaning "found at the top".
6. `pos.is_some()` — found anywhere in the first three. `else if miss.len() < 15` keeps a short list of misses to show.
7. The last line returns both runs side by side. The gap between them shows what learning added. Rows used here are the same rows the memory learned from, so "with learning" is in-sample; "without" is a fair out-of-sample score.

**To change it safely:**
- Called by the route `GET /api/learner/suggest_test` in `v5.rs` for the "self-learning test" screen. Keep the output keys `with_learning`, `without_learning`, `hit1`, `hit3`, `missed`: the page reads them.

### coa.rs: groups_json (lines 276–282)

**Purpose:** `// give the screen the list of Tally groups or Zoho types for a drop-down`

**Flow:**
```
books = "zoho" ──yes──► ZOHO_TYPES as [{value,name,nature}]
          └─no──► TALLY_GROUPS as [{value,name,parent,nature}]
```

**Code (verbatim, lines 277–283 of prototype/src/coa.rs):**
```rust
pub fn groups_json(books: &str) -> Value {
    if books == "zoho" {
        json!(ZOHO_TYPES.iter().map(|x| json!({"value": x.0, "name": x.1, "nature": x.2})).collect::<Vec<_>>())
    } else {
        json!(TALLY_GROUPS.iter().map(|x| json!({"value": x.0, "name": x.0, "parent": x.1, "nature": x.2})).collect::<Vec<_>>())
    }
}
```

**How it works, part by part:**
1. `ZOHO_TYPES.iter().map(|x| json!({...})).collect::<Vec<_>>()` — turn each tuple into a JSON object. `::<Vec<_>>` (the "turbofish") tells `collect` to build a list; `_` lets Rust work out the item type.
2. `json!(...)` wraps the list as one JSON value. `value` is what is stored; `name` is what is shown. For Tally both are the group name.

**To change it safely:**
- Served by `GET /api/coa/groups` in `v5.rs`; the page reads the fields by name.

### coa.rs: tests (lines 284–313)

**Purpose:** `// guard the library data and the guessing rules with three tests`

**Flow:**
```
cargo test ──► data_is_consistent  (28 groups, every ledger's group and type known, 300+ rows)
           ├─► guesses_groups     (six name → group examples)
           └─► keyword_from_narration (electricity, UPI name gives none, income never on withdrawal)
```

**Code (verbatim, lines 285–314 of prototype/src/coa.rs):**
```rust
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
```

**How it works, part by part:**
1. `#[cfg(test)] mod tests { use super::*; ... }` — this block is compiled only for `cargo test`. `use super::*;` brings in everything from the file above.
2. `#[test]` marks a test function. `assert_eq!(a, b)` stops with a message if the two differ; `assert!(cond, "text {}", x)` stops if `cond` is false.
3. `.unwrap()` takes the value out of an `Option` and stops the test if it was `None`. Fine in tests, not in the app.
4. `.map(|x| x.0)` on `Option` — change the value inside without opening it.

**To change it safely:**
- Add a library ledger with a new group name and `data_is_consistent` will tell you if the group is not in `TALLY_GROUPS`.

## prototype/src/coa_data.rs

**What it does:** Holds three constant tables and no code: the 28 predefined TallyPrime groups, 21 Zoho Books account types, and 408 standard ledgers with their Tally group, Zoho type and narration keywords. `coa.rs` reads them to suggest and to guess groups. Nothing here changes while the program runs.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `TALLY_GROUPS` | 4–34 | 28 rows: group, parent group, nature |
| `ZOHO_TYPES` | 36–59 | 21 rows: API value, display name, nature |
| `LEDGERS` | 61–471 | 408 rows: ledger, Tally group, Zoho type, keywords |

Below, each table is shown as two verbatim slices: the doc comment, the declaration and the first five entries, then the last two entries and the closing `];`. The entries between the two slices are not shown.

### coa_data.rs: TALLY_GROUPS (lines 4–34)

**Purpose:** `// the 28 groups TallyPrime ships with, each with its parent and its nature`

**Flow:**
```
coa.rs ──► TALLY_GROUPS.iter() ──► tally_group_ok(g)       is the group known?
                              └─► groups_json("tally")     drop-down list on screen
```

**Code (verbatim, lines 4–10 of prototype/src/coa_data.rs):**
```rust
/// (group, parent group or "Primary", nature: Assets | Liabilities | Income | Expenses)
pub const TALLY_GROUPS: &[(&str, &str, &str)] = &[
    ("Branch / Divisions", "Primary", "Assets"),
    ("Capital Account", "Primary", "Liabilities"),
    ("Current Assets", "Primary", "Assets"),
    ("Current Liabilities", "Primary", "Liabilities"),
    ("Direct Expenses", "Primary", "Expenses"),
```

**Code (verbatim, lines 32–34 of prototype/src/coa_data.rs):**
```rust
    ("Sundry Debtors", "Current Assets", "Assets"),
    ("Unsecured Loans", "Loans (Liability)", "Liabilities"),
];
```

**How it works, part by part:**
1. `pub const TALLY_GROUPS: &[(&str, &str, &str)] = &[ ... ];` — `const` is fixed at compile time. `&[ ... ]` is a borrowed list; the type says each entry is a tuple of three texts.
2. Each entry is `(group, parent, nature)`. Field `.0` is the group name, `.1` the parent (`"Primary"` for top-level groups), `.2` the nature: Assets, Liabilities, Income or Expenses.
3. "Sundry Debtors" sits under "Current Assets", so a customer ledger is an asset; "Unsecured Loans" sits under "Loans (Liability)".
4. The `///` line above the constant is a doc comment: it documents the tuple layout for the next reader.

**To change it safely:**
- Do not add a group here: Tally's list is fixed. `data_is_consistent` asserts exactly 28.

### coa_data.rs: ZOHO_TYPES (lines 36–59)

**Purpose:** `// the account types Zoho Books accepts when a ledger (account) is created`

**Flow:**
```
Zoho type code ("bank") ──► ZOHO_TYPES ──► display name ("Bank") and nature (Assets)
```

**Code (verbatim, lines 36–42 of prototype/src/coa_data.rs):**
```rust
/// (API value, display name, nature)
pub const ZOHO_TYPES: &[(&str, &str, &str)] = &[
    ("other_asset", "Other Asset", "Assets"),
    ("other_current_asset", "Other Current Asset", "Assets"),
    ("cash", "Cash", "Assets"),
    ("bank", "Bank", "Assets"),
    ("fixed_asset", "Fixed Asset", "Assets"),
```

**Code (verbatim, lines 57–59 of prototype/src/coa_data.rs):**
```rust
    ("cost_of_goods_sold", "Cost Of Goods Sold", "Expenses"),
    ("other_expense", "Other Expense", "Expenses"),
];
```

**How it works, part by part:**
1. The tuple is `(API value, display name, nature)`. The API value, such as `other_current_asset`, is what Zoho's interface expects; the display name is what the person reads.
2. `coa::zoho_type_ok` checks field `.0`. `coa::zoho_type_name` returns field `.1`.
3. Zoho has no Tally-style tree: `cost_of_goods_sold` and `expense` are siblings. That is why `tally_to_zoho` must collapse several Tally groups into one type.

**To change it safely:**
- If Zoho adds a type, add a row here and, if a Tally group should map to it, a line in `tally_to_zoho`.

### coa_data.rs: LEDGERS (lines 61–471)

**Purpose:** `// 408 standard ledgers: name, Tally group, Zoho type, and the narration words that point to each`

**Flow:**
```
LEDGERS row ──► name            shown as a suggestion / created as a master
           ├──► Tally group     becomes the PARENT in Tally XML
           ├──► Zoho type       sent to Zoho Books
           └──► keywords "A|B"  matched against bank narrations by keyword_ledger and suggest
```

**Code (verbatim, lines 61–67 of prototype/src/coa_data.rs):**
```rust
/// (ledger name, Tally group, Zoho account type API value, keywords separated by '|')
pub const LEDGERS: &[(&str, &str, &str, &str)] = &[
    ("Sales Local 0%", "Sales Accounts", "income", "SALES|SALE 0%|GST SALES|INVOICE"),
    ("Sales Inter-State 0%", "Sales Accounts", "income", "IGST SALES|SALE 0%|INTERSTATE SALES"),
    ("Purchase Local 0%", "Purchase Accounts", "cost_of_goods_sold", "PURCHASE|PURCHASE 0%|BILL"),
    ("Purchase Inter-State 0%", "Purchase Accounts", "cost_of_goods_sold", "IGST PURCHASE|PURCHASE 0%|INTERSTATE PURCHASE"),
    ("Sales Local 0.25%", "Sales Accounts", "income", "SALES|SALE 0.25%|GST SALES|INVOICE"),
```

**Code (verbatim, lines 469–471 of prototype/src/coa_data.rs):**
```rust
    ("TCS Payable on Sales", "Duties & Taxes", "other_current_liability", "TCS ON SALE|TCS 206C"),
    ("Foreign Exchange Loss", "Indirect Expenses", "other_expense", "FOREX LOSS|FOREIGN EXCHANGE LOSS"),
];
```

**How it works, part by part:**
1. Tuple layout: `(ledger name, Tally group, Zoho account type, keywords separated by '|')`. The fourth field is one text; `coa.rs` cuts it with `.split('|')`.
2. The first rows are the rate ladder. Each GST rate has four sales and purchase ledgers (Local and Inter-State), for example "Sales Local 0.25%". The ledger map (`ledmap.rs`) suggests exactly these names, so the two files must keep the same spelling.
3. The last rows are tax and forex ledgers: "TDS Payable" is under "Duties & Taxes" with keywords `TDS|TDS CHALLAN|CBDT`. A bank narration containing CBDT will suggest it.
4. Names containing `%` are skipped in `keyword_ledger`: a bank row cannot decide a rate.

**To change it safely:**
- Every group must be one of the 28 and every type one of the 21: run `cargo test data_is_consistent`. Keep ledger names unique; `lookup` returns the first match only.

## prototype/src/firm.rs

**What it does:** Keeps one encrypted file, `firm.vfdb`, shared by every client on this PC. It stores global bank rules (a rule written once, usable by many clients), rate-wise ledger-map templates, and bank-statement profiles (`CB_BKST_V1` style). The key principle: a global rule never classifies a client by itself; each client must switch global rules on, may switch single rules off, and its own rules and memory come first.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `DIR`, `SCHEMA`, `set_dir`, `path`, `open`, `log` | 13–52 | Where the store is, its four tables, open it, write its log |
| `active_for` | 54–69 | Global rules that act on one client |
| `list` | 71–87 | Global rules with hit counts, plus the log, for the screen |
| `valid`, `add` | 89–119 | Check a rule; insert unless it already exists |
| `save`, `toggle` | 121–148 | Edit or add from the screen; switch a rule on or off for the firm |
| `client_off`, `share`, `adopt` | 150–181 | Switch off for one client; copy client → firm; copy firm → client |
| `map_template`, `save_template` | 183–201 | Firm-wide rate-wise map template |
| `BANKS`, `bank_code` | 203–228 | Bank code from the head of a statement |
| `HEAD_WORDS`, `fingerprint` | 230–241 | The statement's column-heading line as a signature |
| `learn_profile`, `profiles` | 243–270 | Save or recognise a statement layout |
| `tests` | 272–284 | Bank code and fingerprint tests |

### firm.rs: the store — DIR, SCHEMA, open and log (lines 13–52)

**Purpose:** `// open the encrypted firm database and record every change in its own log and the client's audit chain`

**Flow:**
```
startup ──► set_dir(folder) ──► DIR (set once)
open() ──► path = DIR/firm.vfdb ──► plain file? use no key : use workspace key
       ──► open ──► wait up to 5 s if busy ──► create the four tables if missing ──► connection
log(action, detail) ──► insert row in glog ──► a client open? ──yes──► also app.audit("firm.<action>")
```

**Code (verbatim, lines 13–50 of prototype/src/firm.rs):**
```rust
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
```

> Beta 1.5: two new tables, `gname` (names for GSTINs) and `gseen` (what each client decided for a counterparty). The `log` function moved lower in the file.

**How it works, part by part:**
1. `static DIR: OnceLock<PathBuf> = OnceLock::new();` — a global that can be set once. `PathBuf` is an owned file path. `set_dir` calls `DIR.set(d).ok()`; `.ok()` discards the error if it was already set.
2. `const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS ...";` — SQL text that makes four tables: `grule` (global rules), `gmap` (map templates), `bprof` (statement profiles), `glog` (change log). `IF NOT EXISTS` makes it safe to run on every open.
3. `fn path() -> Option<PathBuf> { DIR.get().map(|d| d.join("firm.vfdb")) }` — `get()` is `None` before setup; `join` adds the file name.
4. `let p = path().ok_or("Firm store not set up")?;` — `ok_or` turns `None` into an error text, and `?` returns it to the caller.
5. `let k = if p.exists() && db::is_plain(&p) { String::new() } else { db::key() };` — an old unencrypted file is opened with an empty key; otherwise the workspace key is used (SQLCipher encryption).
6. `.map_err(|e| format!("Firm store {}: {e}", p.display()))?` — wraps the database error with the file name. `{e}` and `{}` are slots in the text.
7. `c.busy_timeout(Duration::from_secs(5)).map_err(es)?;` — if another window holds the file, wait up to five seconds. `c.execute_batch(SCHEMA)` runs several SQL statements at once.
8. `log` — inserts a row with time, actor (`app.actor`) and action. `params![...]` binds values to `?1..?4`. `if app.conn.is_some()` adds the same line to the open client's audit chain only when a client is open.

**To change it safely:**
- A new column needs a migration: `CREATE TABLE IF NOT EXISTS` does not alter an existing table.

### firm.rs: active_for (lines 54–69)

**Purpose:** `// list the global rules that apply to this client: none unless it switched them on, minus the ones it switched off`

**Flow:**
```
client meta global_rules == "on"? ──no──► []
   │yes
   ├─ read grule_off ids (this client)
   ├─ open firm store ──fails──► []
   ├─ SELECT active global rules
   └─ drop ids in the off list ──► Vec<Rule>
```

**Code (verbatim, lines 60–75 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `if db::meta_get(c, "global_rules") != "on" { return vec![]; }` — the first guard enforces the FlowStat principle: off means no global rule acts.
2. `c.prepare("SELECT grule_id FROM grule_off").and_then(|mut st| st.query_map([], |r| r.get(0))?.collect())` — `prepare` makes a statement; `query_map` runs it, with a closure turning each row into a number; `?` inside the closure passes errors up; `collect()` gathers the numbers. `.unwrap_or_default()` gives an empty list on failure.
3. `let Ok(f) = open() else { return vec![] };` — `let ... else`: take the connection or leave. A broken firm file therefore means "no global rules", not a crash.
4. `Rule { id: r.get(0)?, pattern: r.get(1)?, ... }` — builds the `Rule` struct from the columns by position.
5. `.map(|it| it.flatten().filter(|r| !off.contains(&r.id)).collect())` — `flatten` skips rows that failed; `filter` removes ids in the off list.

**To change it safely:**
- Called by `load_rules` in `main.rs`; `classify::resolve` places these after client rules and memory. Test the order with the Global basis (`Global G<id>`).

### firm.rs: list (lines 71–87)

**Purpose:** `// give the global-rules screen every rule, how many rows each classified here, and whether this client switched it off`

**Flow:**
```
firm store ──► all grule rows ──► client open? ──yes──► client_on? + off ids + hits per rule ("Global G<id>")
                              └─► last 50 log lines ──► JSON {rules, client_on, log, file}
```

**Code (verbatim, lines 77–93 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `let mut rules = qj(&f, "SELECT * FROM grule ORDER BY ...", &[])?;` — `qj` returns a list of JSON rows. `&f` borrows the connection.
2. `if let Some(c) = &app.conn { ... }` — `app.conn` is an `Option`; the block runs only when a client is open.
3. `for r in rules.iter_mut()` — walk the rules with permission to change each. `r["hits"] = json!(hits);` adds a field to the JSON row.
4. `c.query_row("SELECT COUNT(*) FROM bank WHERE basis=?1", [format!("Global G{id}")], |x| x.get(0)).unwrap_or(0)` — count bank rows whose basis says this global rule set them.
5. `path().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()` — the file path as text, shown on the screen.

**To change it safely:**
- Route `GET /api/global/rules` in `v5.rs`. The page reads `client_off`, `hits`, `active`.

### firm.rs: valid and add (lines 89–119)

**Purpose:** `// accept a rule only if it is complete, and insert it unless the same keywords and direction already exist`

**Flow:**
```
pattern, ledger, vtype, direction ──► valid? ──no──► error text
   │yes
   ├─ same pattern (ignore case) + direction exists? ──yes──► (that id, false)
   └─ INSERT grule + author + source client ──► log "rule.add" ──► (new id, true)
```

**Code (verbatim, lines 95–125 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `valid` returns `Result<(), String>`: `Ok(())` means "nothing to report". `["Payment", ...].contains(&vt)` checks the value is in a small list.
2. `#[allow(clippy::too_many_arguments)]` — tells the code checker "I know this has eight parameters".
3. `f.query_row(..., |r| r.get::<_, i64>(0))` — fetch one number. `if let Ok(id) = ...` is true when a row was found; then `return Ok((id, false))` says "already there".
4. `app.conn.as_ref().map(|c| db::meta_get(c, "client_name")).unwrap_or_default()` — the open client's name, or empty text if none is open. It is recorded as `source_client`.
5. `VALUES(?1,...,?10,?10)` — the same parameter `?10` (the time) fills both `created` and `updated`.
6. `f.last_insert_rowid()` — the id SQLite just made. `Ok((id, true))` returns a tuple.

**To change it safely:**
- `decide_proposal` ("global") and `share` both call `add`, so the duplicate check applies to both. The vtype and direction lists must match `classify`.

### firm.rs: save and toggle (lines 121–148)

**Purpose:** `// edit or create a global rule from the screen, and switch a rule on or off for every client`

**Flow:**
```
form ──► id > 0? ──yes──► valid ──► UPDATE ──► 0 rows? error : log "rule.edit"
   │no
   └─► add(...,"firm") ──► already there? error "edit it instead" : id
toggle(id): active = 1 - active ──► log "rule.toggle"
```

**Code (verbatim, lines 127–154 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `let (pat, led, vt, dir) = (s(b, "pattern"), ...);` — reads four fields from the JSON body into four variables at once.
2. `let pr = if i(b, "priority") > 0 { i(b, "priority") } else { 100 };` — default priority 100; a lower number is stronger.
3. `let n = f.execute(...).map_err(es)?; if n == 0 { ... }` — `execute` returns how many rows changed; zero means the id does not exist.
4. `active=1-active` — flips 1 to 0 and 0 to 1 in SQL, so one statement does on and off.
5. `if f.execute(...)? == 0 { return Err(...) }` — compares the result directly; the final `log(...)` is the last expression and so is the return value.

**To change it safely:**
- Routes `POST /api/global/rule/save` and `/api/global/rule/toggle` in `v5.rs`. Switching a rule here affects all clients that have global rules on.

### firm.rs: client_off, share and adopt (lines 150–181)

**Purpose:** `// per-client switch-off, copy a client rule up to the firm, copy a firm rule down to the client`

**Flow:**
```
client_off(id, off) ──► off ? INSERT OR REPLACE grule_off : DELETE ──► audit
share(client rule id) ──► read client rule ──► add(...,"shared") ──► {id, created}
adopt(global id) ──► read global rule ──► INSERT client rule (origin 'global') ──► audit ──► {rule_id}
```

**Code (verbatim, lines 156–187 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `let c = app.c()?;` — `app.c()` returns the open client or an error "no client open"; `?` passes it on.
2. `INSERT OR REPLACE INTO grule_off(...)` — one row per switched-off rule; a second switch-off just replaces it.
3. `qj(...).pop().ok_or("Client rule not found")?` — `qj` returns a list; `pop()` takes the last item as an `Option`; `ok_or` makes an error if empty.
4. In `adopt`, the new client rule gets `origin='global'` and the note `adopted from G<id>`. After adopting, the client rule wins over the global one because client rules are checked first.
5. `format!("adopted from G{id}")` — builds text; `G` plus the number is how global rules are named everywhere.

**To change it safely:**
- Share and adopt never delete the original, so the two copies can drift apart. Keep it that way: deleting would surprise other clients.

### firm.rs: ledger-map templates (lines 183–201)

**Purpose:** `// store one firm-wide rate-wise ledger map that any client can load`

**Flow:**
```
map_template(kind) ──► SELECT gmap rows ordered by rate (as a number), supply
save_template(kind, rows) ──► for each row: INSERT … ON CONFLICT(kind,rate,supply) DO UPDATE ──► log ──► count
```

**Code (verbatim, lines 189–207 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `ORDER BY CAST(rate AS REAL), supply` — rate is stored as text; `CAST` sorts it as a number, so 5 comes before 18.
2. `&[&kind]` — a list of one borrowed parameter for `?1`.
3. `ON CONFLICT(kind,rate,supply) DO UPDATE SET ... excluded.ledger` — an "upsert": insert, or if the same kind, rate and supply exist, update. `excluded` means the row that was being inserted.
4. `rows: &[Value]` — a borrowed list of JSON rows; `s(r, "rate")` reads one field.

**To change it safely:**
- `ledmap::save` has the same SQL for the client's own table. Keep the two column lists identical.

### firm.rs: BANKS and bank_code (lines 203–228)

**Purpose:** `// work out the bank's short code from the top of a statement`

**Flow:**
```
statement text ──► find heading line (fingerprint) ──► keep lines above it (max 40)
   ├─ look for a bank name in that head ──► code (e.g. CB)
   ├─ else in the account name ──► code
   └─ else first word of the account name (max 8 letters) ──► else "BANK"
```

**Code (verbatim, lines 209–234 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `const BANKS: &[(&str, &str)]` — pairs of statement words and codes. Order matters: "INDIAN OVERSEAS" is before "INDIAN BANK", so the longer name wins.
2. `text.lines().take(40).take_while(|l| fp.is_empty() || fingerprint(l) != fp).collect()` — read at most 40 lines, and stop at the heading line. Below the heading, narrations such as `okaxis` name the payer's bank, not this bank.
3. `for src in [&head, &acc] { ... }` — loops over an array of two borrowed texts: first the statement head, then the account name.
4. `BANKS.iter().find(|(w, _)| matches(w, src))` — `|(w, _)|` takes the tuple apart inside the closure. `if let Some((_, c)) = ...` then reads the code.
5. The last line builds a fallback: `acc.split_whitespace().next()` is the first word; keep letters and digits, at most 8; `.filter(|w| w.len() >= 2)`; `.unwrap_or_else(|| "BANK".into())`.

**To change it safely:**
- Add a bank by adding a pair to `BANKS`, longer names first. The test `bank_codes_and_headings` covers CANARA, IOB and the `okaxis` trap.

### firm.rs: HEAD_WORDS and fingerprint (lines 230–241)

**Purpose:** `// turn the statement's column-heading line into a short signature of the layout`

**Flow:**
```
first 80 lines ──► clean each ──► keep words found in HEAD_WORDS
   └─ 3+ words and DATE among them? ──yes──► join with spaces ("DATE NARRATION ... BALANCE")
   no heading ──► ""
```

**Code (verbatim, lines 236–247 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `HEAD_WORDS.contains(w)` — is the word one of the known heading words?
2. `words.len() >= 3 && words.iter().any(|w| w == "DATE")` — a real heading has a date column and at least two more.
3. `return words.join(" ")` — returns early from inside the loop. The last line returns an empty `String::new()` if no line qualified.

**To change it safely:**
- The fingerprint is the profile key; changing what it keeps makes every old profile unrecognised.

### firm.rs: learn_profile and profiles (lines 243–270)

**Purpose:** `// after a clean bank import, save the statement layout as a named profile like CB_BKST_V1, or recognise a known one`

**Flow:**
```
text ──► fingerprint empty? ──yes──► nothing
   │no
   ├─ bank = bank_code ; same bank+kind+fingerprint known?
   ├─ balance did not carry (not clean_read)? ──► warn if known, else nothing
   ├─ known ──► uses+1 ──► "Recognised as statement profile CB_BKST_V1"
   └─ new ──► version = count of this bank + 1 ──► name <BANK>_BKST_V<n> ──► insert ──► log ──► "New statement format saved…"
```

**Code (verbatim, lines 249–276 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. `-> Option<String>` — the result is a note for the import register, or `None` if nothing to say. The body uses `?` on `Option` values: `open().ok()?` turns a `Result` into an `Option` and returns `None` on failure, so a firm-store problem never stops a bank import.
2. `let known: Option<(i64, String)> = f.query_row(...).ok();` — a typed variable; `.ok()` converts a "no row" error into `None`.
3. `if !clean_read { return known.map(|(_, n)| format!(...)); }` — `clean_read` is true only when each row's balance carries from the one before. A layout is learned only from a statement that read cleanly.
4. `if let Some((id, n)) = known { ... }` — moves the pair out of `known`; `uses=uses+1` counts recognitions.
5. `let v: i64 = f.query_row(...).unwrap_or(0) + 1;` — next version number for this bank. `format!("{bank}_BKST_V{v}")` makes the name.
6. `rows as i64` — converts `usize` to the database's number type.
7. `profiles()` — plain list of all profiles for the register screen.

**To change it safely:**
- Called from the bank import in `main.rs` (line 328). The note is shown in the import register; the profile is not used to parse, only to recognise.

### firm.rs: tests (lines 272–284)

**Purpose:** `// pin bank code and heading signature behaviour`

**Flow:**
```
cargo test ──► bank_codes_and_headings
```

**Code (verbatim, lines 278–290 of prototype/src/firm.rs):**
```rust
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
```

**How it works, part by part:**
1. Four `bank_code` cases: a name in the head (CANARA), another name in the head (INDIAN OVERSEAS), no known bank so the first word of the account name (KARUR), and a UPI narration with `okaxis` that must not change that answer.
2. Two `fingerprint` cases: a heading line becomes `TXN DATE VALUE DATE DESCRIPTION DEBIT CREDIT BALANCE`; a text without headings gives empty.

**To change it safely:**
- Add a case whenever a new real statement misreads.

## prototype/src/ledmap.rs

**What it does:** Maps sales and purchase documents to ledgers in bulk, by GST rate and type of supply (Intra = CGST+SGST, Inter = IGST, Export). One map line says: "for sales at 18% intra-state, take the value to `Sales Local 18%` and the tax to `Output CGST 9%` and `Output SGST 9%`". An invoice with several rates is posted with one line per rate. "Apply" writes the plan to each document not yet posted.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `MapLine`, `RATES` | 13–33 | One planned posting line; the list of GST rates |
| `rate_norm` | 35–45 | Write a rate in one standard way |
| `rate_from_tax`, `n` | 47–58 | Guess a rate from tax ÷ taxable; read a number from JSON |
| `rate_lines` | 60–88 | Split a document into one entry per rate |
| `supply_of` | 90–107 | Intra, Inter or Export for a document |
| `suggest_line` | 109–129 | Suggested ledger names for one rate and supply |
| `client_state`, `OPEN` | 131–135 | Client's state code; SQL for "not posted yet" |
| `overview` | 137–171 | Rate and supply combinations found, with saved map and suggestion |
| `save` | 173–198 | Save the person's map lines |
| `apply` | 200–242 | Write the map to every open document |
| `plan_of` | 244–247 | Read the plan stored on a document |
| `tests` | 249–275 | Rate and multi-rate tests |

### ledmap.rs: MapLine and RATES (lines 13–33)

**Purpose:** `// the shape of one planned posting line, and the GST rates the tool knows`

**Flow:**
```
document at 5% and 18% ──► two MapLine values
   MapLine = rate + supply + taxable ledger + four tax ledgers + five amounts (paise)
```

**Code (verbatim, lines 13–33 of prototype/src/ledmap.rs):**
```rust
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct MapLine {
    pub rate: String,
    pub supply: String,
    pub ledger: String,
    #[serde(default)]
    pub led_igst: String,
    #[serde(default)]
    pub led_cgst: String,
    #[serde(default)]
    pub led_sgst: String,
    #[serde(default)]
    pub led_cess: String,
    pub taxable: i64,
    pub igst: i64,
    pub cgst: i64,
    pub sgst: i64,
    pub cess: i64,
}

const RATES: &[f64] = &[0.0, 0.1, 0.25, 1.0, 1.5, 3.0, 5.0, 6.0, 7.5, 12.0, 18.0, 28.0, 40.0];
```

**How it works, part by part:**
1. `#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]` — asks Rust to write standard code for you: copying (`Clone`), printing for debugging (`Debug`), an empty value (`Default`), saving to and reading from JSON (`Serialize`, `Deserialize`) and comparing (`PartialEq`).
2. `pub struct MapLine { pub rate: String, ... pub taxable: i64, ... }` — a struct is a record with named fields. Amounts are `i64` whole numbers in paise.
3. `#[serde(default)]` above a field — when reading JSON that lacks this field, use the empty default. Old stored plans without `led_cess` still load.
4. `const RATES: &[f64] = &[0.0, 0.1, 0.25, 1.0, ...]` — the rates used to guess a rate from amounts. The list includes 0.1, 0.25, 1, 1.5, 3, 6, 7.5 as well as 5, 12, 18, 28 and 40.

**To change it safely:**
- `doc.ledmap` stores a list of `MapLine` as JSON; renaming a field breaks reading old documents. Add fields with `#[serde(default)]`.

### ledmap.rs: rate_norm (lines 35–45)

**Purpose:** `// write a rate one standard way so "18", "18.00" and "18%" are the same key`

**Flow:**
```
"18.00%" ──► trim spaces and % ──► parse as number? ──no──► ""
                                        │yes
                                        ▼
                          two decimals ──► strip trailing 0 and "." ──► "18"
```

**Code (verbatim, lines 35–45 of prototype/src/ledmap.rs):**
```rust
/// "18", "18.00", "18%" -> "18"; "0.25" stays "0.25". Blank -> "".
pub fn rate_norm(r: &str) -> String {
    let t = r.trim().trim_end_matches('%').trim();
    match t.parse::<f64>() {
        Ok(f) => {
            let x = format!("{:.2}", f);
            x.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        Err(_) => String::new(),
    }
}
```

**How it works, part by part:**
1. `r.trim().trim_end_matches('%').trim()` — remove spaces, then trailing `%`, then spaces again. Each step returns a borrowed slice; nothing is copied.
2. `match t.parse::<f64>() { Ok(f) => ..., Err(_) => String::new() }` — `parse::<f64>()` tries to read a decimal number. `Ok` and `Err` are the two outcomes of a `Result`; `Err(_)` ignores the error detail.
3. `format!("{:.2}", f)` — two decimal places: `18` → `18.00`, `0.25` → `0.25`.
4. `.trim_end_matches('0').trim_end_matches('.')` — strip the trailing zeros, then a bare dot. `10.00` → `10.` → `10`; the zeros before the dot are safe because the dot stops the first trim.

**To change it safely:**
- Every map key (`ledger_map.rate`) goes through this function. Test `rates` pins four examples.

### ledmap.rs: rate_from_tax and n (lines 47–58)

**Purpose:** `// when a document gives no rate, work it out from tax ÷ taxable; read a number from loosely typed JSON`

**Flow:**
```
taxable, tax ──► taxable 0? ──► "0"
   │
   ▼
 r = tax*100/taxable ──► nearest rate in RATES within 0.5 ──► that rate, else r to two places
```

**Code (verbatim, lines 47–58 of prototype/src/ledmap.rs):**
```rust
/// Rate from the tax when the register gives none: nearest GST rate within 0.5 points.
fn rate_from_tax(taxable: i64, tax: i64) -> String {
    if taxable == 0 {
        return "0".into();
    }
    let r = tax as f64 * 100.0 / taxable as f64;
    RATES.iter().map(|x| (x, (x - r).abs())).filter(|x| x.1 <= 0.5).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).map(|x| rate_norm(&x.0.to_string())).unwrap_or_else(|| rate_norm(&format!("{r:.2}")))
}

fn n(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}
```

**How it works, part by part:**
1. `tax as f64 * 100.0 / taxable as f64` — converts paise to decimals only to find a ratio. Money itself stays whole numbers.
2. `RATES.iter().map(|x| (x, (x - r).abs()))` — pairs each rate with its distance from `r`.
3. `.filter(|x| x.1 <= 0.5).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())` — keep rates within half a point, then take the nearest. `min_by` needs a comparison closure because `f64` has no total order; `unwrap()` is safe as the numbers are not NaN.
4. `.map(...).unwrap_or_else(|| rate_norm(&format!("{r:.2}")))` — no near rate: use the computed one, so an odd rate is still shown.
5. `fn n(v: &Value) -> i64` — tries `as_i64()`, then `as_f64()` rounded, then reading text, then 0. `.or_else(|| ...)` runs the next option only if the earlier ones gave `None`. This lets amounts arrive as `100`, `100.0` or `"100"`.

**To change it safely:**
- A 5% invoice of ₹10,000 with ₹499 tax would still read as 5. Increase 0.5 only with that in mind.

### ledmap.rs: rate_lines (lines 60–88)

**Purpose:** `// split one document into one entry per GST rate, falling back to the document totals`

**Flow:**
```
doc.lines JSON [[hsn, rate, taxable, igst, cgst, sgst, cess, ...], ...]
   ├─ each line with 7+ cells ──► rate (or from tax) ──► add into a map keyed by rate
   ├─ sum of lines == document totals?  ──yes──► one tuple per rate
   └─ no / no lines ──► one tuple from document rate (or from tax) and totals
```

**Code (verbatim, lines 60–88 of prototype/src/ledmap.rs):**
```rust
/// Per-rate amounts of a document: from its `lines` JSON ([hsn, rate, taxable, igst, cgst, sgst, cess, ...]),
/// grouped by rate, else one line from the document totals. Lines that do not add up to the document fall back too.
pub fn rate_lines(doc: &Value) -> Vec<(String, i64, i64, i64, i64, i64)> {
    let mut by: BTreeMap<String, (i64, i64, i64, i64, i64)> = BTreeMap::new();
    if let Ok(arr) = serde_json::from_str::<Vec<Vec<Value>>>(&s(doc, "lines")) {
        for l in arr.iter().filter(|l| l.len() >= 7) {
            let (tx, ig, cg, sg, ce) = (n(&l[2]), n(&l[3]), n(&l[4]), n(&l[5]), n(&l[6]));
            let mut r = rate_norm(l[1].as_str().map(String::from).unwrap_or_else(|| l[1].to_string()).as_str());
            if r.is_empty() {
                r = rate_from_tax(tx, ig + cg + sg);
            }
            let e = by.entry(r).or_default();
            e.0 += tx;
            e.1 += ig;
            e.2 += cg;
            e.3 += sg;
            e.4 += ce;
        }
    }
    let sum = by.values().fold((0, 0, 0, 0, 0), |a, x| (a.0 + x.0, a.1 + x.1, a.2 + x.2, a.3 + x.3, a.4 + x.4));
    if by.is_empty() || sum != (i(doc, "taxable"), i(doc, "igst"), i(doc, "cgst"), i(doc, "sgst"), i(doc, "cess")) {
        let mut r = rate_norm(&s(doc, "rate"));
        if r.is_empty() || s(doc, "rate").contains('+') {
            r = rate_from_tax(i(doc, "taxable"), i(doc, "igst") + i(doc, "cgst") + i(doc, "sgst"));
        }
        return vec![(r, i(doc, "taxable"), i(doc, "igst"), i(doc, "cgst"), i(doc, "sgst"), i(doc, "cess"))];
    }
    by.into_iter().map(|(r, x)| (r, x.0, x.1, x.2, x.3, x.4)).collect()
}
```

**How it works, part by part:**
1. `-> Vec<(String, i64, i64, i64, i64, i64)>` — a list of tuples: (rate, taxable, igst, cgst, sgst, cess).
2. `let mut by: BTreeMap<String, (i64, i64, i64, i64, i64)> = BTreeMap::new();` — a dictionary kept sorted by key. Note the keys are text, so "18" sorts before "5"; `overview` sorts them again as numbers.
3. `serde_json::from_str::<Vec<Vec<Value>>>(&s(doc, "lines"))` — read the stored text as a list of lists. `if let Ok(arr)` ignores a broken or empty value.
4. `arr.iter().filter(|l| l.len() >= 7)` — skips short lines. `&l[2]` is the third cell.
5. `l[1].as_str().map(String::from).unwrap_or_else(|| l[1].to_string())` — the rate may be text or a number in the JSON; either becomes a `String`.
6. `let e = by.entry(r).or_default(); e.0 += tx; ...` — get or create the entry for this rate, then add the amounts. `+=` adds in place. A tuple's fields are `.0`, `.1`, and so on.
7. `by.values().fold((0, 0, 0, 0, 0), |a, x| (a.0 + x.0, ...))` — `fold` walks all values keeping a running total in `a`.
8. `if by.is_empty() || sum != (i(doc,"taxable"), ...)` — lines that do not add up to the document (a rounding or reading problem) are not trusted; the document totals are used as one line. `s(doc,"rate").contains('+')` handles a rate text like `5+18` that means mixed rates.
9. `by.into_iter().map(|(r, x)| (r, x.0, x.1, x.2, x.3, x.4)).collect()` — flatten the map into the returned list.

**To change it safely:**
- Used by `overview` and `apply`. Test `multi_rate_lines_and_suggestions` covers a 5%+18% invoice and a mismatched fallback.

### ledmap.rs: supply_of (lines 90–107)

**Purpose:** `// say whether a document is Intra, Inter or Export`

**Flow:**
```
section starts "exp" ──► Export
IGST > 0 ──► Inter
CGST or SGST > 0 ──► Intra
no tax: other party's state (supplier GSTIN prefix, or place of supply) ≠ client's state ──► Inter else Intra
```

**Code (verbatim, lines 90–107 of prototype/src/ledmap.rs):**
```rust
/// Intra, Inter or Export for one document.
pub fn supply_of(doc: &Value, client_state: &str) -> &'static str {
    if s(doc, "sec").to_lowercase().starts_with("exp") {
        return "Export";
    }
    if i(doc, "igst") > 0 {
        return "Inter";
    }
    if i(doc, "cgst") > 0 || i(doc, "sgst") > 0 {
        return "Intra";
    }
    let other = if s(doc, "kind") == "purchase" { s(doc, "gstin").get(0..2).unwrap_or("").to_string() } else { s(doc, "pos") };
    if !other.is_empty() && !client_state.is_empty() && other != client_state {
        "Inter"
    } else {
        "Intra"
    }
}
```

**How it works, part by part:**
1. `-> &'static str` — returns one of three fixed texts.
2. `s(doc, "sec").to_lowercase().starts_with("exp")` — the GSTR-1 section (such as EXPWP) begins with "exp" for exports.
3. `s(doc, "gstin").get(0..2).unwrap_or("").to_string()` — the first two characters of a GSTIN are the state code. `.get(0..2)` is a safe slice that gives `None` instead of crashing on short text.
4. `if s(doc, "kind") == "purchase" { ... } else { s(doc, "pos") }` — for purchases, the supplier's state is the other side; for sales, it is the place of supply.
5. A zero-tax document (exempt, nil-rated) has no tax amount to read, so the state comparison decides.

**To change it safely:**
- Used for both the overview and apply, so a change moves documents between map lines.

### ledmap.rs: suggest_line (lines 109–129)

**Purpose:** `// suggest the ledger names for one rate and supply, using the library's spelling`

**Flow:**
```
kind, rate, supply ──► ledger name:  Sales/Purchase Local 18%  |  Inter-State 18%  |  Export names
                  └─► tax ledgers:  Intra → CGST half + SGST half ; Inter/Export → IGST full ; rate 0 → none
```

**Code (verbatim, lines 109–129 of prototype/src/ledmap.rs):**
```rust
/// Suggested names for one map line, in the chart library's spelling.
pub fn suggest_line(kind: &str, rate: &str, supply: &str) -> Value {
    let r: f64 = rate.parse().unwrap_or(0.0);
    let half = rate_norm(&format!("{}", r / 2.0));
    let (base, tax) = if kind == "sales" { ("Sales", "Output") } else { ("Purchase", "Input") };
    let ledger = match (supply, r > 0.0) {
        ("Export", true) if kind == "sales" => "Sales Export With Payment of IGST".to_string(),
        ("Export", false) if kind == "sales" => "Sales Export Without Payment of IGST".to_string(),
        ("Export", _) => format!("{base} Import {rate}%"),
        ("Inter", _) => format!("{base} Inter-State {rate}%"),
        _ => format!("{base} Local {rate}%"),
    };
    let (ig, cg, sg) = if r == 0.0 {
        (String::new(), String::new(), String::new())
    } else if supply == "Intra" {
        (String::new(), format!("{tax} CGST {half}%"), format!("{tax} SGST {half}%"))
    } else {
        (format!("{tax} IGST {rate}%"), String::new(), String::new())
    };
    json!({"kind": kind, "rate": rate, "supply": supply, "ledger": ledger, "led_igst": ig, "led_cgst": cg, "led_sgst": sg, "led_cess": ""})
}
```

**How it works, part by part:**
1. `let (base, tax) = if kind == "sales" { ("Sales", "Output") } else { ("Purchase", "Input") };` — one `if` returns a pair that is taken apart at once.
2. `match (supply, r > 0.0) { ("Export", true) if kind == "sales" => ..., ... }` — a `match` on a pair. `if kind == "sales"` after a pattern is a guard: the arm applies only when it is true.
3. `format!("{base} Inter-State {rate}%")` — builds "Sales Inter-State 18%", the same spelling as `coa_data.rs`.
4. `half = rate_norm(&format!("{}", r / 2.0))` — 18 gives "9"; 5 gives "2.5", so the name reads "Output CGST 2.5%".
5. `json!({...})` — returns the suggestion as one JSON object ready for the screen.

**To change it safely:**
- Names here must match `coa_data.rs` rows or the master-creation step will treat them as new ledgers needing a group.

### ledmap.rs: client_state, OPEN and overview (lines 131–171)

**Purpose:** `// list the rate and supply combinations found in documents not yet posted, with counts, the saved map line and a suggestion`

**Flow:**
```
open docs of kind ──► for each: supply_of + rate_lines ──► count docs, taxable, tax per (rate, supply)
saved map lines ──► add combos not seen in documents
sort by rate (as number), then supply
each row ──► {rate, supply, docs, taxable, tax, map (saved), suggest}
plus counts: open documents, documents already mapped
```

**Code (verbatim, lines 131–171 of prototype/src/ledmap.rs):**
```rust
fn client_state(c: &Connection) -> String {
    db::meta_get(c, "client_gstin").get(0..2).unwrap_or("").to_string()
}

const OPEN: &str = "status NOT IN ('posted','exported','confirmed_posted','paired','unknown')";

/// The rate and supply combinations found in documents not yet posted, with counts, values, the saved map
/// line and a suggestion for each.
pub fn overview(c: &Connection, kind: &str) -> Result<Value, String> {
    let st = client_state(c);
    let mut combos: BTreeMap<(String, String), (i64, i64, i64)> = BTreeMap::new();
    for d in qj(c, &format!("SELECT * FROM doc WHERE kind=?1 AND {OPEN}"), &[&kind])? {
        let sup = supply_of(&d, &st);
        for l in rate_lines(&d) {
            let e = combos.entry((l.0.clone(), sup.to_string())).or_default();
            e.0 += 1;
            e.1 += l.1;
            e.2 += l.2 + l.3 + l.4;
        }
    }
    let saved = qj(c, "SELECT * FROM ledger_map WHERE kind=?1", &[&kind])?;
    let mut keys: Vec<(String, String)> = combos.keys().cloned().collect();
    for m in &saved {
        let k = (s(m, "rate"), s(m, "supply"));
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys.sort_by(|a, b| a.0.parse::<f64>().unwrap_or(0.0).partial_cmp(&b.0.parse::<f64>().unwrap_or(0.0)).unwrap().then(a.1.cmp(&b.1)));
    let rows: Vec<Value> = keys
        .into_iter()
        .map(|(r, sup)| {
            let (docs, taxable, tax) = combos.get(&(r.clone(), sup.clone())).cloned().unwrap_or_default();
            let m = saved.iter().find(|m| s(m, "rate") == r && s(m, "supply") == sup).cloned();
            json!({"rate": r, "supply": sup, "docs": docs, "taxable": taxable, "tax": tax, "map": m, "suggest": suggest_line(kind, &r, &sup)})
        })
        .collect();
    let mapped: i64 = c.query_row(&format!("SELECT COUNT(*) FROM doc WHERE kind=?1 AND {OPEN} AND COALESCE(ledmap,'')<>''"), [kind], |x| x.get(0)).map_err(es)?;
    let open: i64 = c.query_row(&format!("SELECT COUNT(*) FROM doc WHERE kind=?1 AND {OPEN}"), [kind], |x| x.get(0)).map_err(es)?;
    Ok(json!({"kind": kind, "rows": rows, "open_docs": open, "mapped_docs": mapped}))
}
```

**How it works, part by part:**
1. `const OPEN: &str = "status NOT IN ('posted','exported',...)";` — a piece of SQL used in several queries. `format!("... AND {OPEN}")` drops it into the text; Rust can read a constant by name inside `{}`.
2. `BTreeMap<(String, String), (i64, i64, i64)>` — a key made of two texts, a value of three counts: documents, taxable value, tax.
3. `for d in qj(c, &format!(...), &[&kind])? { ... }` — `&[&kind]` binds `?1`. The `?` after the call returns an error to the caller; the loop then takes each row.
4. `e.0 += 1; e.1 += l.1; e.2 += l.2 + l.3 + l.4;` — count one document, add taxable value, add IGST+CGST+SGST.
5. `keys.sort_by(|a, b| a.0.parse::<f64>()... .partial_cmp(...).unwrap().then(a.1.cmp(&b.1)))` — numeric sort by rate, then supply text.
6. `.cloned().unwrap_or_default()` — copy the combo's counts, or zeros when the combination only exists in the saved map.
7. `c.query_row(..., [kind], |x| x.get(0)).map_err(es)?` — one number from SQL: how many open documents already have a plan in `doc.ledmap`.

**To change it safely:**
- Route `GET /api/map` in `v5.rs`. The page shows `suggest` as a placeholder or one-click fill.

### ledmap.rs: save (lines 173–198)

**Purpose:** `// store the person's map lines, delete a line when its ledger is blank`

**Flow:**
```
kind valid? ──no──► error
for each row: normalise rate ──► supply Intra/Inter/Export? ──no──► error
      ledger blank? ──yes──► DELETE the line
                 └─no──► INSERT … ON CONFLICT DO UPDATE
audit "map.save" ──► count saved
```

**Code (verbatim, lines 173–198 of prototype/src/ledmap.rs):**
```rust
pub fn save(app: &App, kind: &str, rows: &[Value]) -> Result<usize, String> {
    if kind != "sales" && kind != "purchase" {
        return Err("kind must be sales or purchase".into());
    }
    let c = app.c()?;
    let mut n = 0;
    for r in rows {
        let (rate, sup, led) = (rate_norm(&s(r, "rate")), s(r, "supply"), s(r, "ledger").trim().to_string());
        if !["Intra", "Inter", "Export"].contains(&sup.as_str()) {
            return Err(format!("Supply must be Intra, Inter or Export (got '{sup}')"));
        }
        if led.is_empty() {
            c.execute("DELETE FROM ledger_map WHERE kind=?1 AND rate=?2 AND supply=?3", params![kind, rate, sup]).map_err(es)?;
            continue;
        }
        c.execute(
            "INSERT INTO ledger_map(kind,rate,supply,ledger,led_igst,led_cgst,led_sgst,led_cess,updated) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(kind,rate,supply) DO UPDATE SET ledger=excluded.ledger,led_igst=excluded.led_igst,led_cgst=excluded.led_cgst,led_sgst=excluded.led_sgst,led_cess=excluded.led_cess,updated=excluded.updated",
            params![kind, rate, sup, led, s(r, "led_igst").trim(), s(r, "led_cgst").trim(), s(r, "led_sgst").trim(), s(r, "led_cess").trim(), db::now()],
        )
        .map_err(es)?;
        n += 1;
    }
    app.audit("map.save", &format!("{n} {kind} map line(s) saved"))?;
    Ok(n)
}
```

**How it works, part by part:**
1. `if kind != "sales" && kind != "purchase" { return Err("...".into()); }` — early return with an error text; `.into()` converts `&str` to `String`.
2. `let (rate, sup, led) = (rate_norm(&s(r, "rate")), s(r, "supply"), s(r, "ledger").trim().to_string());` — three values in one statement.
3. `["Intra", "Inter", "Export"].contains(&sup.as_str())` — `as_str()` borrows a `String` as `&str` for the comparison.
4. `continue;` after the delete skips the insert for that row.
5. `params![kind, rate, sup, led, s(r,"led_igst").trim(), ...]` — values for `?1..?9`. The upsert is the same pattern as `firm::save_template`.

**To change it safely:**
- The loop is not in a transaction: an error on row 3 leaves rows 1 and 2 saved. The screen reports the error, and saving again repairs it.

### ledmap.rs: apply (lines 200–242)

**Purpose:** `// write the map to every open document of the kind, keeping ledgers a person set by hand`

**Flow:**
```
for each open document:
   hand-set ledger (not the default) and no earlier plan, and overwrite off? ──yes──► kept
   for each rate line: find map (rate, supply) ──none──► document unmapped (count the gap)
   all found ──► doc.ledger = names joined " + ", doc.ledmap = JSON list of MapLine
audit ──► {mapped, kept, unmapped, missing: {"18% Intra": 3, ...}}
```

**Code (verbatim, lines 200–242 of prototype/src/ledmap.rs):**
```rust
/// Writes the map to every open document of the kind. Returns (mapped, kept, unmapped).
pub fn apply(app: &App, kind: &str, overwrite: bool) -> Result<Value, String> {
    let c = app.c()?;
    let st = client_state(c);
    let maps = qj(c, "SELECT * FROM ledger_map WHERE kind=?1", &[&kind])?;
    let default = db::meta_get(c, if kind == "sales" { "led_sales" } else { "led_purchase" });
    let (mut mapped, mut kept, mut unmapped) = (0, 0, 0);
    let mut missing: BTreeMap<String, i64> = BTreeMap::new();
    for d in qj(c, &format!("SELECT * FROM doc WHERE kind=?1 AND {OPEN}"), &[&kind])? {
        let led = s(&d, "ledger");
        let had_map = !s(&d, "ledmap").is_empty();
        if !overwrite && !had_map && !led.is_empty() && !led.eq_ignore_ascii_case(&default) {
            kept += 1;
            continue;
        }
        let sup = supply_of(&d, &st);
        let mut lines = vec![];
        let mut ok = true;
        for (r, tx, ig, cg, sg, ce) in rate_lines(&d) {
            match maps.iter().find(|m| s(m, "rate") == r && s(m, "supply") == sup) {
                Some(m) => lines.push(MapLine { rate: r, supply: sup.into(), ledger: s(m, "ledger"), led_igst: s(m, "led_igst"), led_cgst: s(m, "led_cgst"), led_sgst: s(m, "led_sgst"), led_cess: s(m, "led_cess"), taxable: tx, igst: ig, cgst: cg, sgst: sg, cess: ce }),
                None => {
                    ok = false;
                    *missing.entry(format!("{r}% {sup}")).or_default() += 1;
                }
            }
        }
        if !ok {
            unmapped += 1;
            continue;
        }
        let mut names: Vec<String> = vec![];
        for l in &lines {
            if !names.contains(&l.ledger) {
                names.push(l.ledger.clone());
            }
        }
        c.execute("UPDATE doc SET ledger=?1, ledmap=?2 WHERE id=?3", params![names.join(" + "), serde_json::to_string(&lines).map_err(es)?, i(&d, "id")]).map_err(es)?;
        mapped += 1;
    }
    app.audit("map.apply", &format!("{kind}: {mapped} mapped, {kept} kept (ledger set by hand or register), {unmapped} without a map line{}", if overwrite { ", overwrite" } else { "" }))?;
    Ok(json!({"mapped": mapped, "kept": kept, "unmapped": unmapped, "missing": missing}))
}
```

**How it works, part by part:**
1. `let default = db::meta_get(c, if kind == "sales" { "led_sales" } else { "led_purchase" });` — an `if` expression chooses which setting name to read. A document still on the default ledger counts as "not set by a person".
2. `if !overwrite && !had_map && !led.is_empty() && !led.eq_ignore_ascii_case(&default) { kept += 1; continue; }` — the guard that protects hand-typed ledgers and register-given ledgers.
3. `for (r, tx, ig, cg, sg, ce) in rate_lines(&d)` — takes each 6-tuple apart into six names.
4. `maps.iter().find(|m| s(m,"rate") == r && s(m,"supply") == sup)` then `match { Some(m) => ..., None => ... }` — either build a `MapLine` or record the gap.
5. `*missing.entry(format!("{r}% {sup}")).or_default() += 1;` — `*` changes the number inside the map entry; this counts how many documents lack each combination.
6. `names.contains(&l.ledger)` loop — builds a list of distinct ledger names in order, then `names.join(" + ")` shows "Sales Local 5% + Sales Local 18%" in the register.
7. `serde_json::to_string(&lines).map_err(es)?` — writes the plan as JSON into `doc.ledmap`; `masters::ledgers_in_use` and `tally::build_doc` read it later.
8. The final `json!` returns four counts for the screen.

**To change it safely:**
- Posting reads `doc.ledmap` through `plan_of`. If you change what `apply` writes, check `tally::build_doc` and `masters::ledgers_in_use`.

### ledmap.rs: plan_of and tests (lines 244–275)

**Purpose:** `// read a document's stored plan, and pin rate and multi-rate behaviour`

**Flow:**
```
doc.ledmap text ──► JSON list ──► Vec<MapLine> (empty if blank or broken)
cargo test ──► rates, multi_rate_lines_and_suggestions
```

**Code (verbatim, lines 244–275 of prototype/src/ledmap.rs):**
```rust
/// The plan stored on a document, if any.
pub fn plan_of(doc: &Value) -> Vec<MapLine> {
    serde_json::from_str(&s(doc, "ledmap")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates() {
        assert_eq!(rate_norm("18.00"), "18");
        assert_eq!(rate_norm("0.25%"), "0.25");
        assert_eq!(rate_norm("abc"), "");
        assert_eq!(rate_from_tax(10000, 1800), "18");
        assert_eq!(rate_from_tax(10000, 0), "0");
    }
    #[test]
    fn multi_rate_lines_and_suggestions() {
        let d = json!({"taxable": 30000, "igst": 0, "cgst": 2050, "sgst": 2050, "cess": 0, "rate": "5+18",
            "lines": "[[\"\",\"5\",10000,0,250,250,0,0,\"\"],[\"\",\"18\",20000,0,1800,1800,0,0,\"\"]]"});
        let l = rate_lines(&d);
        assert_eq!(l.len(), 2);
        assert_eq!(l[1], ("5".to_string(), 10000, 0, 250, 250, 0));
        let sg = suggest_line("sales", "18", "Intra");
        assert_eq!(s(&sg, "ledger"), "Sales Local 18%");
        assert_eq!(s(&sg, "led_cgst"), "Output CGST 9%");
        assert_eq!(s(&suggest_line("purchase", "12", "Inter"), "led_igst"), "Input IGST 12%");
        // lines that do not add up fall back to one line from the totals
        let bad = json!({"taxable": 100, "igst": 18, "cgst": 0, "sgst": 0, "cess": 0, "rate": "", "lines": "[[\"\",\"5\",50,0,0,0,0,0,\"\"]]"});
        assert_eq!(rate_lines(&bad), vec![("18".to_string(), 100, 18, 0, 0, 0)]);
    }
}
```

**How it works, part by part:**
1. `serde_json::from_str(&s(doc, "ledmap")).unwrap_or_default()` — parse; on any failure give an empty list. The target type `Vec<MapLine>` comes from the function's return type.
2. Test `rates` checks `18.00` → `18`, `0.25%` → `0.25`, bad text → empty, and two tax-to-rate cases.
3. Test `multi_rate_lines_and_suggestions` builds a JSON document with a `5+18` rate and two lines, then checks two lines come out, the suggested names for 18% intra and 12% inter purchase, and the fallback for lines that do not add up.

**To change it safely:**
- The `\"` escapes inside the test's JSON text are a Rust string detail: a quote inside a quoted text needs a backslash.

## prototype/src/masters.rs

**What it does:** "Masters before entries". Before vouchers go to Tally or Zoho Books, every ledger they name must exist there. This file lists the ledgers that vouchers use, drops those the books already have, decides a group for each missing one (with the reason recorded), and writes the Tally XML to create them. A ledger with no known group is not created; its vouchers are blocked with a message saying where to set the group. It also reads a Tally masters XML export when the PC cannot reach Tally.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `Need`, `impl Need` | 19–33 | One master to create: name, group, Zoho type, party details, basis |
| `Ctx`, `role` | 35–44 | The lookup tables used to decide a group |
| `ctx` | 46–86 | Build those tables from the client's database |
| `need_for` | 88–109 | The five-step decision for one ledger name |
| `duty_head`, `rate_in` | 111–131 | Read the GST head and rate from a tax ledger's name |
| `tally_xml` | 133–155 | TallyPrime master XML for one need |
| `plan` | 157–179 | Missing ledgers, and the ones that cannot be created |
| `ledgers_in_use` | 181–238 | Every ledger name that unposted records use |
| `save_tally_list`, `tally_have` | 240–270 | Store and read the cached Tally ledger list |
| `books_gstins` | 248–265 | GSTIN to ledger name, from the cached list |
| `parse_masters_xml` | 272–287 | Read a Tally masters export into (name, parent, GSTIN) |
| `tests` | 289–332 | Group order, master XML and XML import tests |

### masters.rs: Need and Ctx (lines 19–44)

**Purpose:** `// the record for one master to create, and the tables used to decide each ledger's group`

**Flow:**
```
ledger name ──► Need { name, group, zoho type, party?, basis }
Ctx = overrides (set by a person) + parties (registers) + roles (C3 / map) + banks (statements)
```

**Code (verbatim, lines 19–44 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `#[derive(Clone, Debug)] pub struct Need { ... }` — a record. `pub` fields can be read from other files. `Clone` allows copies; `Debug` allows printing.
2. `pub party: Option<(bool, String, String)>` — either `None` (not a party) or `Some((is_vendor, gstin, state_code))`. The `///` comment above it documents the tuple.
3. `impl Need { pub fn json(&self) -> Value { ... } }` — `impl` adds methods to a struct. `&self` means "this record, borrowed". `self.party.as_ref().map(|p| p.1.clone()).unwrap_or_default()` reads the GSTIN if there is a party.
4. `pub struct Ctx { overrides: HashMap<..>, ... }` — fields are private (no `pub`), so only this file reads them. `HashSet<String>` is a set of unique texts; all keys are upper-case.
5. `fn role(...) -> (String, String, String)` — a tiny helper that builds the tuple (group, Zoho type, reason).

**To change it safely:**
- `Need::json` feeds the master-planning screen. Its keys (`zoho_type`, `party`, `basis`) are read by the page.

### masters.rs: ctx (lines 46–86)

**Purpose:** `// read the database once and build the four lookup tables`

**Flow:**
```
ledger_group (set by a person) ──► overrides   name → (Tally group, Zoho type)
sales/purchase documents ──► parties          name → (vendor?, GSTIN, state)
C3 settings + rate-wise map ──► roles          name → (group, type, reason)   first one wins
bank.account ──► banks                          set of names
```

**Code (verbatim, lines 46–86 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `overrides.insert(s(&r, "name").to_uppercase(), (...))` — all keys are upper-cased so "Rent" and "RENT" are one.
2. The parties query uses `GROUP BY UPPER(party)` with `MAX(gstin)`, `MAX(pos)` and `MAX(kind)`. Because `MAX` on text picks the alphabetically last, "sales" beats "purchase": a party that appears in both registers is created as a customer.
3. `if g.len() >= 2 { g[..2].to_string() } else { s(&p, "pos") }` — the state code is the first two characters of the GSTIN, else the place of supply. `g[..2]` is a slice of the first two bytes.
4. `let mut put = |name: String, r: (...)| { ... roles.entry(name.to_uppercase()).or_insert(r); }` — `or_insert` adds only if the key is absent, so the first source (C3 defaults) beats the later one (the map).
5. `for (k, g, z, why) in [ ("led_sales", ...), ... ] { put(db::meta_get(c, k), role(g, z, why)); }` — loops over an array of tuples. Each C3 setting names a ledger and its role.
6. The `ledger_map` loop marks sales ledgers as income and purchase ledgers as cost of goods sold, and the four tax ledger columns as output tax (sales) or input tax (purchase). `if sales { "output_tax" } else { "input_tax" }` chooses inline.
7. `.collect()` on the last line has no type written; Rust sees the `banks` field of `Ctx` is a `HashSet<String>` and builds that.

**To change it safely:**
- A new source of group knowledge belongs here and in `need_for`, in that order of priority.

### masters.rs: need_for (lines 88–109)

**Purpose:** `// decide the group of one ledger name, or say why it cannot be decided`

**Flow:**
```
name ──► 1 group set by a person (C3)? ──yes──► Need "group set in C3"
     ──► 2 a party in the registers?   ──yes──► Sundry Debtors/Creditors + GSTIN, state
     ──► 3 a role in C3 or the map?    ──yes──► Need with that group
     ──► 4 a bank of an imported statement? ──► Bank Accounts
     ──► 5 coa::guess (chart library) ──yes──► Need "chart library: …"
     └─ none ──► Err("No group known … set its group in C3")
```

**Code (verbatim, lines 88–109 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `let mk = |g: &str, z: &str, basis: &str, party: Option<...>| Need { ... };` — a closure that builds a `Need`. If the Zoho type is blank it uses `coa::tally_to_zoho(g)`.
2. `if let Some((g, z)) = x.overrides.get(&u).filter(|o| !o.0.is_empty() || !o.1.is_empty()) { ... }` — `get` returns an `Option` reference; `.filter` on an `Option` keeps it only if the closure is true, so an override with both fields empty is ignored.
3. `x.parties.get(&u).cloned().filter(|_| matches!(g.as_str(), "Sundry Debtors" | "Sundry Creditors"))` — party details are attached only when the person's group is a debtor or creditor group.
4. `return Ok(mk(...))` — each step returns at once when it finds an answer, so the order of the `if` blocks is the order of priority.
5. `Err(format!("No group known for ledger '{name}': set its group in C3 (Ledger map), then post again"))` — the final line is the failure result; the text tells the person the next step.

**To change it safely:**
- Test `groups_in_order` covers each step and the failing case. Nothing is guessed silently: `basis` records which step decided.

### masters.rs: duty_head and rate_in (lines 111–131)

**Purpose:** `// read the GST head and the rate out of a tax ledger's name`

**Flow:**
```
"Output CGST 9%" ──► contains CESS / IGST / CGST / SGST ──► "Central Tax"
                 └─► regex number before % ──► "9"
```

**Code (verbatim, lines 111–131 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `u.contains("CESS")` first, then IGST, CGST, SGST/UTGST — "IGST" is checked before "CGST" because both end in "GST"; "UTGST" is treated as State Tax.
2. `regex::Regex::new(r"(\d+(?:\.\d+)?)\s*%").unwrap()` — `r"..."` is a raw string, so backslashes stay as typed. The pattern: digits, optionally a dot and digits, optional spaces, then `%`. `(?:...)` groups without capturing.
3. `re.captures(name).map(|c| c[1].to_string()).unwrap_or_default()` — `c[1]` is the first capture group, the number. `unwrap()` on `Regex::new` is safe because the pattern is fixed.

**To change it safely:**
- The regex is compiled on each call. For a few hundred ledgers this is fine; `bankx.rs` shows the `OnceLock` way if it ever matters.

### masters.rs: tally_xml (lines 133–155)

**Purpose:** `// build the TallyPrime XML that creates one ledger master`

**Flow:**
```
Need ──► party? ──yes──► tally::party_master_xml(name, group, GSTIN, state)
   │no
   ├─ group Duties & Taxes ──► GST head + rate | TDS | Others
   ├─ bill-wise on for Sundry Debtors / Creditors
   └─ <LEDGER NAME="…" ACTION="Create"> … <PARENT>group</PARENT> …
```

**Code (verbatim, lines 133–155 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `if let Some((_, g, st)) = &n.party { return tally::party_master_xml(...) }` — the `&` borrows instead of moving. Parties have their own builder in `tally.rs`.
2. `let mut extra = String::new();` — an empty growing text. `extra = format!(...)` replaces it; `extra += &format!(...)` appends.
3. `<TAXTYPE>GST</TAXTYPE><GSTDUTYHEAD>…` — XML tags Tally needs for a GST ledger. A TDS ledger gets `TDS`; any other tax ledger gets `Others`.
4. `format!("<LEDGER NAME=\"{nm}\" ...", nm = xe(&n.name), p = xe(&n.group))` — `{nm}` takes a named value given after the text. `xe` escapes `&`, `<` and quotes, so "Duties & Taxes" becomes `Duties &amp; Taxes`.

**To change it safely:**
- Test `master_xml` checks the escaping and tags. To add a field, see Tally's import schema in Study 2 (`tally.rs`).

### masters.rs: plan (lines 157–179)

**Purpose:** `// from the ledgers the vouchers use, pick the missing ones and sort the creatable from the blocked`

**Flow:**
```
ledgers used ──► blank, already in the books, or seen twice? ──skip
              └─► need_for ──ok──► needs list
                          └─err──► bad[name] = reason
needs: parties first
```

**Code (verbatim, lines 157–179 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `Result<(Vec<Need>, HashMap<String, String>), String>` — on success a pair: the masters to create, and a map of blocked ledger → reason.
2. `!seen.insert(u.clone())` — `HashSet::insert` returns false if the item was already there, so this skips duplicates and records new names in one step.
3. `match need_for(&x, l) { Ok(n) => needs.push(n), Err(e) => { bad.insert(u, e); } }` — both outcomes handled; neither stops the loop.
4. `needs.sort_by_key(|n| n.party.is_none())` — `false` sorts before `true`, so parties come first and the Tally import file reads customers before expense heads.

**To change it safely:**
- `have` holds upper-case names already in the books, from `tally_have` or the Zoho list. Case differences are therefore ignored.

### masters.rs: ledgers_in_use, part 1 — documents (lines 181–210)

**Purpose:** `// collect every ledger name that unposted sales and purchase documents will use`

**Flow:**
```
open sales/purchase documents ──► party
   no plan? ──► document ledger + C3 tax ledgers for each non-zero tax (IGST, CGST, SGST, cess)
```

**Code (verbatim, lines 181–210 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `let mut add = |n: String| { ... };` — a closure that appends to `out` unless the name is blank, "Suspense", "(Split)" or already present (ignoring case). Every later `add(...)` therefore stays duplicate-free.
2. `let cfgk = |k: &str| db::meta_get(c, k);` — short name for "read a C3 setting".
3. `let (ki, kc, ks) = if sales { ("led_out_igst", ...) } else { ("led_in_igst", ...) };` — picks output or input tax setting names by document kind.
4. `let plan = crate::ledmap::plan_of(&d); if plan.is_empty() { ... }` — a document with no plan uses its own `ledger` and the C3 defaults.
5. `let n = |k: &str| crate::i(&d, k) != 0;` — closure: "is this tax amount non-zero?". A zero-tax invoice needs no tax ledger.

**To change it safely:**
- This list must match what `tally::build_doc` will actually post, or a ledger can be missed. The next part covers the plan case.

### masters.rs: ledgers_in_use, part 2 — plans, bank rows, splits (lines 211–238)

**Purpose:** `// add the ledgers named by rate-wise plans, bank rows and split lines`

**Flow:**
```
plan lines ──► line ledger + (own tax ledger or C3 default) for each non-zero tax
bank rows not posted ──► bank account + ledger
split lines of those rows ──► each split ledger
```

**Code (verbatim, lines 211–238 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `let pick = |own: &str, k: &str| if own.trim().is_empty() { cfgk(k) } else { own.to_string() };` — use the map line's tax ledger; if blank, fall back to the C3 default. This is the rule stated in `ledmap.rs`.
2. `for l in plan { add(l.ledger.clone()); ... if l.igst != 0 { add(pick(&l.led_igst, ki)); } ... }` — one set of names per rate line, only for taxes with an amount.
3. `SELECT DISTINCT account, ledger FROM bank WHERE {open}` — the bank's own account is a ledger too; so is each classified ledger.
4. `bank_split x JOIN bank b ON b.id=x.bank_id` — splits live in their own table; joining finds those of unposted rows.
5. `Ok(out)` — returns the list.

**To change it safely:**
- Used by the posting step in `main.rs` (around lines 883–965) that calls `plan` before sending vouchers. Add a source of ledgers (for example TDS) here first.

### masters.rs: save_tally_list, books_gstins, tally_have and parse_masters_xml (lines 240–287)

**Purpose:** `// store the Tally ledger list, and read one from a Tally XML export when Tally cannot be reached`

**Flow:**
```
Tally connection ──ok──► list ──► save_tally_list ──► meta "tally_ledgers"
        │fails
        ▼
person exports "List of Accounts" as XML ──► parse_masters_xml (UTF-8 or UTF-16) ──► same list ──► save_tally_list
```

**Code (verbatim, lines 240–287 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `json!({"ts": db::now(), "names": list.iter().map(|x| &x.0).collect::<Vec<_>>(), "parents": ..., "gstins": ..., "source": source})` — stores names, parents and GSTINs as three parallel lists plus the time and the source ("tally" or an XML file). `coa::books_list` reads the same shape.
2. `db::meta_set(...).map_err(|e| e.to_string())` — converts the database error to text with a closure.
3. `tally_have` — `crate::ledger_cache(c).into_iter().collect()` turns the cached upper-case names into a `HashSet`.
4. `tally::decode(bytes)` — turns raw bytes (UTF-8, or UTF-16 with a byte-order mark) into text.
5. `(?s)<LEDGER\s+NAME="([^"]*)"[^>]*>(.*?)</LEDGER>` — `(?s)` lets `.` match line breaks; `([^"]*)` captures the name; `(.*?)` lazily captures the body up to the first `</LEDGER>`. The second regex pulls `<PARENT>` out of the body.
`books_gstins` builds a GSTIN to ledger name map from the same cache (explained in Part 8). `tally::ledger_gstin(&m[2])` reads each ledger's GSTIN from its body.
6. `for m in re.captures_iter(&text)` — each match; `&m[1]` is group 1. `tally::unxe` reverses XML escaping (`&amp;` → `&`).
7. `!out.iter().any(|x| x.0.eq_ignore_ascii_case(&name))` — adds each name once.

**To change it safely:**
- Test `reads_tally_export` covers an escaped name (`R &amp; D Exp`) and a UTF-16 file. The import route is in `main.rs` near line 1922.

### masters.rs: tests (lines 289–332)

**Purpose:** `// pin the group order, master XML and XML import`

**Flow:**
```
x() builds a small Ctx ──► groups_in_order ──► master_xml ──► reads_tally_export
```

**Code (verbatim, lines 289–332 of prototype/src/masters.rs):**
```rust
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
```

**How it works, part by part:**
1. `fn x() -> Ctx` — a helper that builds a fake `Ctx` without a database. This is possible because `Ctx` is plain data.
2. `["HDFC CA 4471".to_string()].into_iter().collect()` — makes a one-item set.
3. `groups_in_order` runs `need_for` for a customer, a vendor, an override, a bank, a library ledger and an unknown name (`is_err()`).
4. `master_xml` asserts the exact XML pieces. `reads_tally_export` also checks that a GSTIN is read from `LEDGSTREGDETAILS.LIST` and that a GSTIN with a bad check digit is left empty. It builds UTF-16 bytes by hand: byte-order mark `0xFF, 0xFE`, then each character as two bytes (`to_le_bytes`).

**To change it safely:**
- Add a test here whenever you add a step to `need_for`.

## prototype/src/split.rs

**What it does:** Splits one bank row across several ledgers, each with an optional cost centre. Example: one cheque to a vendor shared by three divisions. The voucher then carries one ledger line per split and a single bank line. A split can be saved as a split rule, and the learner proposes one after three rows of the same counterparty are split the same way.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `Line`, `lines` | 9–20 | One split line; read the lines of a bank row |
| `shares`, `sig`, `amounts` | 22–41 | Amounts ↔ shares in basis points; a signature; amounts from shares |
| `write`, `row`, `DONE` | 43–55 | Replace a row's lines; fetch a row; statuses that lock a row |
| `save` | 57–105 | Validate and store a person's split, optionally as a rule |
| `clear` | 107–117 | Remove a split |
| `learn` | 119–136 | Propose a split rule after three identical splits |
| `apply_rules` | 138–158 | Apply active split rules to undecided rows |
| `decide` | 160–172 | Approve or switch off a split rule |
| `tests` | 174–188 | Exactness of shares to the paisa |

### split.rs: Line and lines (lines 9–20)

**Purpose:** `// the shape of one split line, and reading a row's lines from the database`

**Flow:**
```
bank_id ──► SELECT bank_split ORDER BY line ──► Vec<Line{ledger, amount, cc}>
```

**Code (verbatim, lines 9–20 of prototype/src/split.rs):**
```rust
pub struct Line {
    pub ledger: String,
    pub amount: i64,
    pub cc: String,
}

pub fn lines(c: &Connection, bank_id: i64) -> Result<Vec<Line>, String> {
    Ok(qj(c, "SELECT ledger, amount, COALESCE(cc,'') cc FROM bank_split WHERE bank_id=?1 ORDER BY line", &[&bank_id])?
        .iter()
        .map(|r| Line { ledger: s(r, "ledger"), amount: i(r, "amount"), cc: s(r, "cc") })
        .collect())
}
```

**How it works, part by part:**
1. `pub struct Line { pub ledger: String, pub amount: i64, pub cc: String }` — `cc` is the cost centre (division), blank if none. `amount` is in paise.
2. `COALESCE(cc,'') cc` — SQL turns a missing value into blank text.
3. `Ok(qj(...)?.iter().map(|r| Line {...}).collect())` — `?` returns an error early; the rest builds a list of `Line`, wrapped in `Ok`.

**To change it safely:**
- Posting reads these lines in `main.rs` (`split::lines(c, id)` in the bank voucher builder).

### split.rs: shares, sig and amounts (lines 22–41)

**Purpose:** `// turn split amounts into percentage shares (basis points) and back, exact to the paisa`

**Flow:**
```
amounts 33333 + 66667 of 100000 ──► shares 3333 + 6667 bp (sum 10000)
signature = sorted "LEDGER~CC~bp" joined by "|"   (same split, any order, same signature)
new total ──► total × bp / 10000 each ──► last line takes the rounding remainder
```

**Code (verbatim, lines 22–41 of prototype/src/split.rs):**
```rust
/// Shares in basis points (1/100 of a per cent), the last line takes the rounding.
fn shares(ls: &[Line], total: i64) -> Vec<(String, i64, String)> {
    ls.iter().map(|l| (l.ledger.clone(), if total == 0 { 0 } else { (l.amount * 10000 + total / 2) / total }, l.cc.clone())).collect()
}

fn sig(sh: &[(String, i64, String)]) -> String {
    let mut v: Vec<String> = sh.iter().map(|(l, bp, cc)| format!("{}~{}~{bp}", l.to_uppercase(), cc.to_uppercase())).collect();
    v.sort();
    v.join("|")
}

/// Amounts from shares; the remainder goes to the last line so the total is exact.
pub fn amounts(total: i64, sh: &[(String, i64, String)]) -> Vec<Line> {
    let mut out: Vec<Line> = sh.iter().map(|(l, bp, cc)| Line { ledger: l.clone(), amount: total * bp / 10000, cc: cc.clone() }).collect();
    let used: i64 = out.iter().map(|l| l.amount).sum();
    if let Some(last) = out.last_mut() {
        last.amount += total - used;
    }
    out
}
```

**How it works, part by part:**
1. A basis point is 1/100 of one per cent, so 10000 is 100%. `(l.amount * 10000 + total / 2) / total` is whole-number division rounded to nearest: adding half of `total` first rounds instead of cutting.
2. `if total == 0 { 0 } else { ... }` — avoids dividing by zero.
3. `sig` — builds one text per line, `v.sort()` orders them, `v.join("|")` glues them. Two splits with the same lines in a different order have the same signature, which is how the learner counts "the same way".
4. `amounts` — `out.last_mut()` gives a mutable reference to the last item (an `Option`); `if let Some(last)` adds `total - used`, the remainder from rounding, so the lines always add to the exact total.

**To change it safely:**
- Test `shares_round_trip_exact_to_the_paisa` checks totals of 1, 99, 100000 and 123456789.

### split.rs: write, row and DONE (lines 43–55)

**Purpose:** `// replace a row's stored lines, fetch a row, and name the statuses that lock a row`

**Flow:**
```
write: DELETE old lines ──► INSERT each line with number 1..n
row: SELECT one bank row ──► or "Bank row not found"
```

**Code (verbatim, lines 43–55 of prototype/src/split.rs):**
```rust
fn write(c: &Connection, bank_id: i64, ls: &[Line]) -> Result<(), String> {
    c.execute("DELETE FROM bank_split WHERE bank_id=?1", [bank_id]).map_err(es)?;
    for (n, l) in ls.iter().enumerate() {
        c.execute("INSERT INTO bank_split(bank_id,line,ledger,amount,cc) VALUES(?1,?2,?3,?4,?5)", params![bank_id, n as i64 + 1, l.ledger, l.amount, l.cc]).map_err(es)?;
    }
    Ok(())
}

fn row(c: &Connection, id: i64) -> Result<Value, String> {
    qj(c, "SELECT * FROM bank WHERE id=?1", &[&id])?.pop().ok_or_else(|| "Bank row not found".to_string())
}

const DONE: &[&str] = &["posted", "exported", "confirmed_posted", "unknown", "paired"];
```

**How it works, part by part:**
1. `for (n, l) in ls.iter().enumerate()` — `enumerate` pairs a counter (from 0) with each item; `n as i64 + 1` gives line numbers from 1.
2. `.pop().ok_or_else(|| "Bank row not found".to_string())` — `ok_or_else` builds the error text only when needed.
3. `DONE` — rows already posted, exported, confirmed, unknown or paired cannot be split or unsplit.

**To change it safely:**
- `DONE` is the same list as the statuses in `OPEN` in other files, kept by hand in each file.

### split.rs: save, part 1 — check the person's lines (lines 57–88)

**Purpose:** `// accept a split only if it has two or more valid lines that add up to the row amount`

**Flow:**
```
row posted/locked? ──► error
total = max(debit, credit)
each line: blank & zero ──► skip; ledger blank or Suspense ──► error; amount ≤ 0 ──► error
fewer than 2 lines ──► error ; sum ≠ total ──► error with the difference
```

**Code (verbatim, lines 57–88 of prototype/src/split.rs):**
```rust
/// Save a person's split. Lines must be two or more and add up to the row amount to the paisa.
pub fn save(app: &App, b: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let id = i(b, "id");
    let r = row(c, id)?;
    if DONE.contains(&s(&r, "status").as_str()) {
        return Err(format!("Row #{id} is {}: a split cannot change it now", s(&r, "status")));
    }
    let total = i(&r, "debit").max(i(&r, "credit"));
    let mut ls = vec![];
    for l in b.get("lines").and_then(|x| x.as_array()).cloned().unwrap_or_default() {
        let ledger = s(&l, "ledger").trim().to_string();
        let amount = crate::parse::amt(&s(&l, "amount")).or_else(|| l.get("amount").and_then(|x| x.as_f64()).map(|f| (f * 100.0).round() as i64)).unwrap_or(0);
        if ledger.is_empty() && amount == 0 {
            continue;
        }
        if ledger.is_empty() || ledger.eq_ignore_ascii_case("suspense") {
            return Err("Each split line needs a ledger other than Suspense".into());
        }
        if amount <= 0 {
            return Err(format!("Amount for {ledger} must be more than zero"));
        }
        ls.push(Line { ledger, amount, cc: s(&l, "cc").trim().to_string() });
    }
    if ls.len() < 2 {
        return Err("A split needs two or more lines".into());
    }
    let sum: i64 = ls.iter().map(|l| l.amount).sum();
    if sum != total {
        return Err(format!("The lines add up to {} but the row is {}: difference {}", crate::money(sum), crate::money(total), crate::money(total - sum)));
    }
    write(c, id, &ls)?;
```

**How it works, part by part:**
1. `DONE.contains(&s(&r, "status").as_str())` — is the status in the locked list?
2. `i(&r, "debit").max(i(&r, "credit"))` — a row has either a debit or a credit; the bigger is the amount.
3. `b.get("lines").and_then(|x| x.as_array()).cloned().unwrap_or_default()` — the lines from the request body, or an empty list.
4. `crate::parse::amt(&s(&l, "amount")).or_else(|| l.get("amount").and_then(|x| x.as_f64()).map(|f| (f * 100.0).round() as i64)).unwrap_or(0)` — read the amount as text such as "1,250.50"; if that fails, treat it as a number of rupees and convert to paise.
5. `continue` skips an entirely blank line; `return Err(...)` stops at the first bad line.
6. `crate::money(sum)` formats paise as rupees for the message, so the person sees the gap.

**To change it safely:**
- The paise match is exact. Do not relax it: a voucher must balance.

### split.rs: save, part 2 — store, remember, maybe make a rule (lines 89–105)

**Purpose:** `// store the split, remember it for the learner, and optionally save it as a split rule`

**Flow:**
```
write lines ──► bank row: ledger "(Split)", basis "User split"
split_seen ◄── key + direction + signature + shares   (the learner counts these)
"rule" ticked and key found? ──► old rule for key+direction replaced ──► new rule active, origin 'user'
learn() ──► proposals ; audit ; apply_rules if a rule was made
```

**Code (verbatim, lines 89–105 of prototype/src/split.rs):**
```rust
    c.execute("UPDATE bank SET ledger='(Split)', basis='User split', rule_id=NULL WHERE id=?1", [id]).map_err(es)?;
    let key = crate::classify::memory_key(&s(&r, "narr"));
    let dir = if i(&r, "debit") > 0 { "Dr" } else { "Cr" };
    let sh = shares(&ls, total);
    let lines_json = json!(sh.iter().map(|(l, bp, cc)| json!([l, bp, cc])).collect::<Vec<_>>()).to_string();
    c.execute("INSERT INTO split_seen(ts,actor,bank_id,key,direction,sig,lines) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![crate::db::now(), app.actor, id, key, dir, sig(&sh), lines_json]).map_err(es)?;
    let mut made_rule = false;
    if b.get("rule").and_then(|x| x.as_bool()).unwrap_or(false) && !key.is_empty() {
        c.execute("UPDATE split_rule SET active=0, status='replaced' WHERE key=?1 AND direction=?2 AND active=1", params![key, dir]).map_err(es)?;
        c.execute("INSERT INTO split_rule(key,direction,lines,active,origin,status,support,created) VALUES(?1,?2,?3,1,'user','approved',1,?4)", params![key, dir, lines_json, crate::db::now()]).map_err(es)?;
        made_rule = true;
    }
    let proposed = learn(c)?;
    app.audit("bank.split", &format!("row #{id} split into {} line(s){}", ls.len(), if made_rule { "; saved as split rule" } else { "" }))?;
    let applied = if made_rule { apply_rules(c)? } else { 0 };
    Ok(json!({"lines": ls.len(), "rule": made_rule, "proposed": proposed, "applied": applied}))
}
```

**How it works, part by part:**
1. `memory_key(narr)` — the counterparty key, the same one the classification memory uses. `dir` is `"Dr"` or `"Cr"`.
2. `json!(sh.iter().map(|(l, bp, cc)| json!([l, bp, cc])).collect::<Vec<_>>()).to_string()` — shares as JSON text, for example `[["Rent",3333,"Div A"],...]`, stored in the database.
3. `b.get("rule").and_then(|x| x.as_bool()).unwrap_or(false) && !key.is_empty()` — the person ticked "save as rule" and there is a key.
4. The `UPDATE ... status='replaced'` then `INSERT ... 'user','approved'` — only one active rule exists per key and direction.
5. `let proposed = learn(c)?;` and `apply_rules(c)?` — learn first; apply only when a rule was just made.

**To change it safely:**
- A rule made here is approved at once because a person made it. A learner rule starts `open`.

### split.rs: clear (lines 107–117)

**Purpose:** `// remove a split and send the row back to Suspense`

**Flow:**
```
row locked? ──► error ; else DELETE lines ──► ledger Suspense, basis Unmatched ──► audit
```

**Code (verbatim, lines 107–117 of prototype/src/split.rs):**
```rust
pub fn clear(app: &App, id: i64) -> Result<Value, String> {
    let c = app.c()?;
    let r = row(c, id)?;
    if DONE.contains(&s(&r, "status").as_str()) {
        return Err(format!("Row #{id} is {}: the split cannot be removed now", s(&r, "status")));
    }
    c.execute("DELETE FROM bank_split WHERE bank_id=?1", [id]).map_err(es)?;
    c.execute("UPDATE bank SET ledger='Suspense', basis='Unmatched' WHERE id=?1", [id]).map_err(es)?;
    app.audit("bank.split_removed", &format!("row #{id}"))?;
    Ok(json!({"ok": true}))
}
```

**How it works, part by part:**
1. Same lock check as `save`. The row returns to `Suspense`, so the next `reclassify` may classify it again.
2. `app.audit("bank.split_removed", ...)` writes to the tamper-evident log. Study 1 covers `audit`.

**To change it safely:**
- Route `POST /api/bank/split/clear` in `v3.rs`.

### split.rs: learn (lines 119–136)

**Purpose:** `// propose a split rule when three or more rows of the same counterparty were split in the same shares`

**Flow:**
```
split_seen grouped by key, direction, signature ──► 3+ distinct rows?
   no rule with these lines yet ──► INSERT split_rule inactive, origin 'learner', status 'open'
   already there and open ──► update its support count
```

**Code (verbatim, lines 119–136 of prototype/src/split.rs):**
```rust
/// Three or more rows of the same counterparty and direction split in the same shares become a
/// split proposal. A person approves it in L2.
pub fn learn(c: &Connection) -> Result<i64, String> {
    let rows = qj(c, "SELECT key, direction, sig, MAX(lines) lines, COUNT(DISTINCT bank_id) n FROM split_seen WHERE key<>'' GROUP BY 1,2,3 HAVING n>=3", &[])?;
    let mut made = 0;
    for r in rows {
        let exists: i64 = c
            .query_row("SELECT COUNT(*) FROM split_rule WHERE key=?1 AND direction=?2 AND lines=?3", params![s(&r, "key"), s(&r, "direction"), s(&r, "lines")], |x| x.get(0))
            .map_err(es)?;
        if exists == 0 {
            c.execute("INSERT INTO split_rule(key,direction,lines,active,origin,status,support,created) VALUES(?1,?2,?3,0,'learner','open',?4,?5)", params![s(&r, "key"), s(&r, "direction"), s(&r, "lines"), i(&r, "n"), crate::db::now()]).map_err(es)?;
            made += 1;
        } else {
            c.execute("UPDATE split_rule SET support=?4 WHERE key=?1 AND direction=?2 AND lines=?3 AND status='open'", params![s(&r, "key"), s(&r, "direction"), s(&r, "lines"), i(&r, "n")]).map_err(es)?;
        }
    }
    Ok(made)
}
```

**How it works, part by part:**
1. `GROUP BY 1,2,3 HAVING n>=3` — group by the first three selected columns; `HAVING` filters groups after counting. `COUNT(DISTINCT bank_id)` counts different rows, not repeats.
2. `MAX(lines)` — any one stored shares text of the group, since they are equal by signature.
3. `let mut made = 0;` — counts new proposals; the function returns it.
4. A person approves in the proposals screen through `decide`. Nothing becomes active silently.

**To change it safely:**
- The number 3 is in the SQL. `save` calls `learn` after every split.

### split.rs: apply_rules (lines 138–158)

**Purpose:** `// apply active split rules to rows that nobody has decided`

**Flow:**
```
no active rules ──► 0
rows not locked and basis not User / User split ──► key + direction match a rule?
   ──► amounts from shares for this row's total ──► write lines ──► ledger "(Split)", basis "Split rule #id"
```

**Code (verbatim, lines 138–158 of prototype/src/split.rs):**
```rust
/// Apply active split rules to rows that a person has not decided and that are not posted.
pub fn apply_rules(c: &Connection) -> Result<i64, String> {
    let rules = qj(c, "SELECT id, key, direction, lines FROM split_rule WHERE active=1", &[])?;
    if rules.is_empty() {
        return Ok(0);
    }
    let rows = qj(c, "SELECT id, narr, debit, credit FROM bank WHERE status NOT IN ('posted','exported','confirmed_posted','unknown','paired') AND basis NOT IN ('User','User split')", &[])?;
    let mut n = 0;
    for r in rows {
        let key = crate::classify::memory_key(&s(&r, "narr"));
        let dir = if i(&r, "debit") > 0 { "Dr" } else { "Cr" };
        if let Some(rule) = rules.iter().find(|x| s(x, "key") == key && s(x, "direction") == dir) {
            let sh: Vec<(String, i64, String)> = serde_json::from_str::<Vec<(String, i64, String)>>(&s(rule, "lines")).map_err(es)?;
            let ls = amounts(i(&r, "debit").max(i(&r, "credit")), &sh);
            write(c, i(&r, "id"), &ls)?;
            c.execute("UPDATE bank SET ledger='(Split)', basis=?1, rule_id=NULL WHERE id=?2", params![format!("Split rule #{}", i(rule, "id")), i(&r, "id")]).map_err(es)?;
            n += 1;
        }
    }
    Ok(n)
}
```

**How it works, part by part:**
1. `rules.iter().find(|x| s(x, "key") == key && s(x, "direction") == dir)` — first rule that fits the row.
2. `serde_json::from_str::<Vec<(String, i64, String)>>(&s(rule, "lines")).map_err(es)?` — reads the stored shares as a list of tuples; a bad text becomes an error.
3. `amounts(total, &sh)` then `write(...)` — the row's own amount decides the rupee values, so a 50/50 rule works for any amount.
4. `format!("Split rule #{}", i(rule, "id"))` — the basis later reads in the register and in `reclassify`, which skips `Split rule%` rows.

**To change it safely:**
- `reclassify` in `main.rs` calls this last (line 554), so a split rule overrides rules and memory for undecided rows.

### split.rs: decide (lines 160–172)

**Purpose:** `// a person approves a split proposal, or switches a rule off`

**Flow:**
```
approve ──► older active rule for key+direction → replaced ──► this one active, 'approved' ──► apply_rules
reject / off ──► inactive; status 'rejected' (was open) or 'off'
audit ──► {applied: n}
```

**Code (verbatim, lines 160–172 of prototype/src/split.rs):**
```rust
pub fn decide(app: &App, id: i64, approve: bool) -> Result<Value, String> {
    let c = app.c()?;
    let r = qj(c, "SELECT * FROM split_rule WHERE id=?1", &[&id])?.pop().ok_or("Split proposal not found")?;
    if approve {
        c.execute("UPDATE split_rule SET active=0, status='replaced' WHERE key=?1 AND direction=?2 AND active=1", params![s(&r, "key"), s(&r, "direction")]).map_err(es)?;
        c.execute("UPDATE split_rule SET active=1, status='approved' WHERE id=?1", [id]).map_err(es)?;
    } else {
        c.execute("UPDATE split_rule SET active=0, status=?2 WHERE id=?1", params![id, if s(&r, "status") == "open" { "rejected" } else { "off" }]).map_err(es)?;
    }
    let n = if approve { apply_rules(c)? } else { 0 };
    app.audit("split_rule.decide", &format!("split rule #{id} {}", if approve { "approved" } else { "switched off" }))?;
    Ok(json!({"applied": n}))
}
```

**How it works, part by part:**
1. `qj(...).pop().ok_or("Split proposal not found")?` — fetch one row or fail.
2. `params![id, if s(&r, "status") == "open" { "rejected" } else { "off" }]` — an `if` can sit inside the parameter list because it is an expression.
3. `let n = if approve { apply_rules(c)? } else { 0 };` — rows change only on approval.

**To change it safely:**
- Route `POST /api/split_rules/decide` in `v3.rs` (line 598).

### split.rs: tests (lines 174–188)

**Purpose:** `// prove shares round trip to the exact paisa`

**Flow:**
```
33333 + 66667 ──► shares ──► amounts for totals 1, 99, 100000, 123456789 ──► each sums exactly
```

**Code (verbatim, lines 174–188 of prototype/src/split.rs):**
```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shares_round_trip_exact_to_the_paisa() {
        let ls = vec![Line { ledger: "Rent".into(), amount: 33333, cc: "Div A".into() }, Line { ledger: "Rent".into(), amount: 66667, cc: "Div B".into() }];
        let sh = shares(&ls, 100000);
        assert_eq!(sh[0].1 + sh[1].1, 10000);
        for total in [1, 99, 100000, 123456789] {
            let out = amounts(total, &sh);
            assert_eq!(out.iter().map(|l| l.amount).sum::<i64>(), total);
        }
        assert_eq!(sig(&sh), sig(&[sh[1].clone(), sh[0].clone()]));
    }
}
```

**How it works, part by part:**
1. `vec![Line {...}, Line {...}]` builds a list of lines directly.
2. `for total in [1, 99, 100000, 123456789]` loops over an array; `.sum::<i64>()` adds the amounts, with the type named by the turbofish.
3. `sig(&sh) == sig(&[sh[1].clone(), sh[0].clone()])` — reordering the lines does not change the signature.

**To change it safely:**
- Run this test after touching `shares` or `amounts`.

## prototype/src/bankx.rs

**What it does:** Adds depth to bank statement rows, all on this PC: payment mode, UTR (bank reference) and UPI ID as separate fields; auditor flags (cash limits, TDS hints, round sums); pairing of transfers between the client's own banks as Contra; a word-overlap suggester that gives Suspense rows the ledger of the most similar classified row; ageing of rules a person keeps overriding; and the R14 report.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `re`, `vpa` | 15–24 | Compile a regex once; find a UPI ID |
| `mode_utr` | 26–59 | Payment mode and UTR from a narration |
| `weekday`, `flags` | 61–108 | Auditor flags for one row |
| `refresh` | 110–123 | Fill mode, UTR, UPI ID and flags for every row |
| `OPEN`, `pair_contra` | 125–154 | Pair a withdrawal with a deposit in another bank |
| `tokens`, `jaccard` | 156–165 | Word set of a narration; overlap of two sets |
| `suggest_similar` | 167–188 | Suspense row takes the ledger of a similar row |
| `age_rules` | 190–216 | Suspend rules that are overridden or never match |
| `r14` | 218–229 | The four sheets of report R14 |
| `tests` | 231–255 | Mode, UTR, UPI and flag tests |

### bankx.rs: re and vpa (lines 15–24)

**Purpose:** `// compile a pattern once, and find the UPI ID in a narration`

**Flow:**
```
narration ──► regex  name@handle ──► not followed by "." (an e-mail address)? ──► lower case ID, else ""
```

**Code (verbatim, lines 15–24 of prototype/src/bankx.rs):**
```rust
fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

/// UPI ID (VPA) in a narration, lower case.
pub fn vpa(narr: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    // an e-mail address (handle@domain.tld) is not a UPI ID
    re(&R, r"(?i)\b[a-z0-9][a-z0-9.\-_]{1,60}@[a-z]{2,20}\b").find_iter(narr).find(|m| !narr[m.end()..].starts_with('.')).map(|m| m.as_str().to_lowercase()).unwrap_or_default()
}
```

**How it works, part by part:**
1. `fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex` — takes the one-time slot and returns the compiled pattern, building it on first call with `get_or_init`. The `static R` inside `vpa` is that slot.
2. `(?i)\b[a-z0-9][a-z0-9.\-_]{1,60}@[a-z]{2,20}\b` — case-insensitive; a word start; 2 to 61 allowed characters; `@`; 2 to 20 letters (the handle such as `okicici`).
3. `.find_iter(narr).find(|m| !narr[m.end()..].starts_with('.'))` — among the matches, take the first not followed by a dot. `accounts@mannar.com` is an e-mail, so it is rejected.
4. `.map(|m| m.as_str().to_lowercase()).unwrap_or_default()` — lower-case text or empty.

**To change it safely:**
- Test `extracts_mode_utr_vpa` has an e-mail case. Keep it passing.

### bankx.rs: mode_utr (lines 26–59)

**Purpose:** `// read the payment mode and the UTR from a narration and the reference column`

**Flow:**
```
narration ──► first word match: UPI | RTGS | NEFT | IMPS/MMT | NACH/ACH/ECS | CASH/ATM/SELF | CHQ/CLG… | POS/ECOM | interest/charges ──► mode
UTR: NEFT/RTGS pattern (4 letters + R/N/H/digit + 10–17 more, 8+ digits)
     else UPI/IMPS 12-digit number
     else the statement's reference column (for NEFT, RTGS, IMPS, UPI)
```

**Code (verbatim, lines 26–59 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `let w = |k: &str| c.split(' ').any(|x| x == k) || c.starts_with(k);` — a closure: "is `k` a whole word of the cleaned narration, or its start?".
2. `let mode = if w("UPI") { "UPI" } else if ... else { "" };` — an `if` chain used as a value. The order is priority: a UPI payment that also mentions CASH is still UPI.
3. `c.contains("INT") && c.contains("CR") || c.contains("CHARGES") || ...` — `&&` binds before `||`, so interest credit, charges or CHGS give mode BANK.
4. `\b[A-Z]{4}[RNH0-9][0-9A-Z]{10,17}\b` — a 4-letter bank code (such as HDFC), one of R, N, H or a digit, then 10–17 letters or digits.
5. `.find(|u| u.chars().filter(|x| x.is_ascii_digit()).count() >= 8)` — a candidate must hold 8 or more digits, which rejects ordinary words.
6. `utr.or_else(|| if mode == "UPI" || ... { ... } else { None })` — shadowing: `let utr = ...` reuses the name each time for the next fallback. `\b\d{12}\b` is the 12-digit UPI/IMPS reference.
7. `(mode.into(), utr)` — the pair of `String`s.

**To change it safely:**
- Mode feeds the auditor flags (CASH) and the R14 mode table. A new mode needs a branch here, and flags if it matters.

### bankx.rs: weekday and flags (lines 61–108)

**Purpose:** `// raise auditor flags for one row; a flag asks a person to look and decides nothing`

**Flow:**
```
CASH withdrawal > ₹10,000 ──► flag      CASH receipt ≥ ₹2,00,000 ──► flag
CASH credit ≥ ₹20,000 with LOAN/DEPOSIT/ADVANCE ──► flag
round amount ≥ ₹50,000 (multiple of ₹10,000) ──► flag
Sunday + CASH/CHEQUE ──► flag
withdrawal: first TDS wording group above its limit ──► flag ; TDS/challan words ──► "tie to register"
```

**Code (verbatim, lines 61–108 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `debit: Paise, credit: Paise` — `Paise` is the money type from `parse.rs`: whole paise. So `1_000_000` is ₹10,000. Underscores in numbers are only for reading.
2. `let has = |ks: &[&str]| ks.iter().any(|k| c.split(' ').any(|w| w == *k) || (k.len() > 5 && c.contains(k)));` — a closure taking a list of keywords: whole-word match, or substring for words over five letters.
3. `format!("... {}", crate::itref::cite("cash_exp"))` — adds the Income-tax section text (Act 2025 with the 1961 section in brackets) from `itref.rs`.
4. `amt % 1_000_000 == 0` — `%` is the remainder: an exact multiple of ₹10,000.
5. `matches!(weekday(date), Some(chrono::Weekday::Sun))` — `weekday` parses the ISO date with the `chrono` library and returns an `Option`; the macro tests for Sunday.
6. The `tds` array holds tuples (keywords, limit, key, needs_rent). The comment says the narrower 2% wordings come first. `(&["MACHINERY", ...][..], 5_000_000, "tds_rent2", true)` — `[..]` turns the array into a slice so all array rows have one type.
7. `for (ks, lim, key, needs_rent) in tds { if ... { f.push(...); break; } }` — the first matching group raises one flag and `break` leaves the loop.
8. `(!needs_rent || has(&["RENT", "HIRE", "LEASE"]))` — machinery wording counts as rent only with a rent word.

**To change it safely:**
- Thresholds and section texts live in `itref.rs` (`cite`). The test `auditor_flags` covers eight cases.

### bankx.rs: refresh (lines 110–123)

**Purpose:** `// fill mode, UTR, UPI ID and flags on every bank row, and count the flagged rows`

**Flow:**
```
all bank rows ──► mode_utr ──► flags ──► joined with "; " ──► UPDATE mode, utr, vpa, aflag
```

**Code (verbatim, lines 110–123 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `let (mode, utr) = mode_utr(...)` — takes a returned pair apart.
2. `.join("; ")` — one text with all flags for the row.
3. `if !fl.is_empty() { n += 1; }` — counts rows that got any flag. `params![mode, utr, vpa(...), fl, i(&r, "id")]` binds five values.

**To change it safely:**
- Called after each bank import (`main.rs` line 357). It rewrites all rows, so it is safe to run again.

### bankx.rs: OPEN and pair_contra (lines 125–154)

**Purpose:** `// pair a withdrawal in one bank with a same-amount deposit in another within 3 days, as one Contra voucher`

**Flow:**
```
withdrawals not paired ──► deposits: other bank, same amount, not used, 0–3 days later ──► nearest date
   ──► withdrawal row: ledger = other bank, Contra, basis 'Pair'
   ──► deposit row: Contra, 'Pair', status 'paired' (not posted)
   ──► audit
```

**Code (verbatim, lines 125–154 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `let mut used: HashSet<i64> = HashSet::new();` — ids of deposits already taken, so one deposit pairs once.
2. `.filter(|x| !used.contains(&i(x, "id")) && s(x, "account") != s(o, "account") && i(x, "credit") == i(o, "debit"))` — different bank, same paise amount.
3. `.filter_map(|x| { let gap = ...; (0..=3).contains(&gap).then_some((gap, x)) })` — `filter_map` keeps only `Some` results. `(0..=3)` is a range including 3; `.then_some(v)` gives `Some(v)` if true, else `None`.
4. `.min_by_key(|(g, _)| *g)` — the nearest date. `if let Some((_, x)) = best` runs only when a partner exists.
5. Two `UPDATE`s: the pair refer to each other through `pair_id`. Only the withdrawal side becomes the voucher; the deposit is marked `paired` and is excluded from posting.

**To change it safely:**
- Statuses `paired` appear in every `OPEN`/`DONE` list. Do not rename it in one place only.

### bankx.rs: tokens and jaccard (lines 156–165)

**Purpose:** `// turn a narration into a set of meaningful words and measure how much two sets overlap`

**Flow:**
```
narration ──► clean ──► words of 3+ letters, not mostly digits ──► set
Jaccard = shared words ÷ all words in either set   (0 = nothing in common, 1 = same)
```

**Code (verbatim, lines 156–165 of prototype/src/bankx.rs):**
```rust
pub fn tokens(narr: &str) -> HashSet<String> {
    clean(narr).split(' ').filter(|w| w.len() >= 3 && w.chars().filter(|c| c.is_ascii_digit()).count() * 2 < w.len()).map(|w| w.to_string()).collect()
}

pub fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    a.intersection(b).count() as f64 / a.union(b).count() as f64
}
```

**How it works, part by part:**
1. `w.chars().filter(|c| c.is_ascii_digit()).count() * 2 < w.len()` — keeps a word only when fewer than half of its characters are digits, so reference numbers drop out.
2. `HashSet<String>` — unique words; `.collect()` builds it.
3. `a.intersection(b).count() as f64 / a.union(b).count() as f64` — shared words over all words. Jaccard is a simple, explainable measure: no model is involved.

**To change it safely:**
- `mine_proposals` in `main.rs` and `suggest_similar` both use these two functions with different cut-offs (50% and 60%).

### bankx.rs: suggest_similar (lines 167–188)

**Purpose:** `// give a Suspense row the ledger of the most similar row a person, rule or memory already classified`

**Flow:**
```
known rows (User, Rule, Memory) ──► word sets
each Suspense row ──► same direction rows only ──► best Jaccard ──► ≥ 60%? ──► ledger, voucher type, basis "Similar n%"
```

**Code (verbatim, lines 167–188 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `let known: Vec<(HashSet<String>, bool, String, String)>` — a typed list of tuples: words, is-debit, ledger, voucher type.
2. `known.iter().filter(|k| k.1 == dr).map(|k| (jaccard(&tk, &k.0), k)).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap())` — compare only rows on the same side (money out with money out), score each, keep the best.
3. `if let Some((score, k)) = best { if score >= 0.6 { ... } }` — nothing is changed below 60%.
4. `format!("Similar {}%", (score * 100.0).round() as i64)` — the basis text. The row stays a suggestion that a person must confirm before posting.

**To change it safely:**
- `unwrap()` here is safe because scores are never NaN (empty sets return 0). Rows with basis `Similar` are not counted as known, so errors cannot compound.

### bankx.rs: age_rules (lines 190–216)

**Purpose:** `// suspend a rule that people override too often or that has never matched for 180 days`

**Flow:**
```
each active rule ──► hits = rows it classified ; over = corrections away from it
   decisions ≥ 5 and kept < 60% ──► suspend ("kept on n% of m decisions")
   no hits and created more than 180 days ago ──► suspend ("no match for 180 days")
   else leave
```

**Code (verbatim, lines 190–216 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `chrono::Local::now().format("%Y-%m-%d").to_string()` — today as text.
2. The SQL has two subqueries: `hits` (bank rows with `rule_id` = this rule) and `over` (corrections where `from_basis` = `'Rule '||r.id` and the ledger changed). `||` joins text in SQL.
3. `let kept = if decisions > 0 { hits as f64 / decisions as f64 } else { 1.0 };` — share of decisions the rule kept.
4. `let why = if ... { format!(...) } else if ... { "...".into() } else { continue; };` — an `if` whose last branch is `continue`: when no condition holds, skip to the next rule. The other branches give the reason text.
5. `UPDATE rule SET active=0, note=...` — the rule is suspended, not deleted; the note says why and when. `db::audit` records it.

**To change it safely:**
- Route `POST /api/learner/age` in `v3.rs`. A person can switch the rule on again.

### bankx.rs: r14 (lines 218–229)

**Purpose:** `// build the four sheets of report R14: auditor flags, contra pairs, modes, section map`

**Flow:**
```
bank rows with flags ──► sheet "Auditor flags"
paired rows ──► sheet "Contra pairs"
modes grouped by bank ──► sheet "Modes"
itref::REFS ──► sheet "Section map"
```

**Code (verbatim, lines 218–229 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `let t = |x: String| Cell::T(x);` — a short name for a text cell. `Cell::N` is a number cell and `Cell::M` a money cell, from `report.rs`.
2. `crate::gst::sheet(title, note, &[(heading, width), ...], rows, vec![7, 8])` — builds one sheet. The last argument lists the money columns by position.
3. `flagged.iter().map(|r| vec![Cell::N(...), t(...), ...]).collect()` — each database row becomes a list of cells.
4. `SUM(COALESCE(utr,'')<>'')` — in SQLite a true test is 1, so the sum counts rows with a UTR.

**To change it safely:**
- Add columns in the SQL, the width list and the cell list together; they match by position.

### bankx.rs: tests (lines 231–255)

**Purpose:** `// pin mode, UTR, UPI ID and auditor flag behaviour`

**Flow:**
```
extracts_mode_utr_vpa ──► NEFT UTR, UPI 12-digit, UPI ID, e-mail rejected
auditor_flags ──► ATM cash, rent TDS 10%, crane 2%, software 2%, legal 10%, round sum, no flag, Sunday cheque
```

**Code (verbatim, lines 231–255 of prototype/src/bankx.rs):**
```rust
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
```

**How it works, part by part:**
1. `.iter().any(|f| f.contains("..."))` — true if any flag contains the text.
2. `.is_empty()` on the plain NEFT case proves a normal row raises no flag.

**To change it safely:**
- Update the expected texts when `itref.rs` changes a section label.

## How main.rs connects to this part

Study 1 documents these functions. This table only shows which module of this part each one calls, and why.

| `main.rs` function | Lines | What it does in one line | Calls into this part |
|---|---|---|---|
| `bank_set` | 700–727 | A person sets the ledger of bank rows; each row is written to `correction` as a lesson | `learn` (the main.rs one) |
| `learn` | 563–596 | Three or more corrections of one counterparty to one ledger with 80% agreement make an open proposal | none; reads `correction`, writes `proposal` |
| `mine_proposals` | 651–689 | One proposal for each Suspense group, from the nearest classified row or the library | `bankx::tokens`, `bankx::jaccard`, `coa::keyword_ledger` |
| `proposal_preview` | 629–647 | Each proposal with how many rows it covers and how many sit in Suspense now | `classify::memory_key` |
| `decide_proposal` | 598–627 | accept = memory; rule = client rule; global = firm rule; reject | `firm::add` (for "global") |
| `rule_test` | 691–698 | Live preview of a rule: rows it would hit and how many disagree | `classify::matches`, `classify::clean` |
| `reclassify` | 539–556 | Re-run the rules on every undecided bank row | `firm::active_for` (through `load_rules`), `split::apply_rules` |

Two details worth knowing:

1. The thresholds sit in different places. `learn` uses "3 corrections and 80% agreement" (main.rs line 574). `split::learn` uses "3 rows in the same shares" (SQL). `mine_proposals` uses 50% word overlap (line 679); `bankx::suggest_similar` uses 60%.
2. `reclassify` skips rows whose basis is `User`, `User split` or `Split rule%`. A person's decision is never overwritten by a machine.

## The learning loop end to end

A person corrects a ledger once. The tool turns a pattern of corrections into a proposal, waits for approval, and only then lets the lesson act on other rows and on other clients.

```
 ┌──────────────────────────────────────────────────────────────────────────────────────────────┐
 │ 1 CORRECTION          person picks a ledger for a bank row                                   │
 │   bank_set (main.rs 700)  ──► correction row (key, from, to, Dr/Cr) ; row basis = "User"    │
 └──────────────────────────────────────────────┬───────────────────────────────────────────────┘
                                                ▼
 ┌──────────────────────────────────────────────────────────────────────────────────────────────┐
 │ 2 PROPOSAL            three similar corrections, 80% agree       (learn, main.rs 563)        │
 │   or: Suspense groups mined from similar rows / library keywords (mine_proposals, 651)       │
 │   or: split rows repeated three times                             (split::learn)             │
 │   ──► proposal status "open"        preview shows rows covered (proposal_preview)            │
 └──────────────────────────────────────────────┬───────────────────────────────────────────────┘
                                                ▼
 ┌──────────────────────────────────────────────────────────────────────────────────────────────┐
 │ 3 APPROVAL            person decides, one by one or in bulk   (decide_proposal, 598)         │
 │   accept ──► status accepted        rule ──► client rule (code U0001…), status promoted      │
 │   global ──► firm::add → global rule G<id>, status global      reject ──► rejected           │
 └─────────────┬───────────────────────────────┬────────────────────────────────┬───────────────┘
               ▼                               ▼                                ▼
        MEMORY (proposal         CLIENT RULE (rule table,           GLOBAL RULE (firm.vfdb; acts only
        accepted, by key+Dr/Cr)  checked first)                     where the client switched it on)
               └───────────────────────────────┴────────────────────────────────┘
                                                ▼
 ┌──────────────────────────────────────────────────────────────────────────────────────────────┐
 │ 4 RECLASSIFY          reclassify (main.rs 539) re-runs classify::resolve on undecided rows   │
 │   order: client rules ► memory ► global rules ► library ► Suspense   (never User rows)       │
 │   then split::apply_rules ; bankx::suggest_similar fills the rest as "Similar n%"            │
 └──────────────────────────────────────────────┬───────────────────────────────────────────────┘
                                                ▼
 ┌──────────────────────────────────────────────────────────────────────────────────────────────┐
 │ 5 SUGGESTION          coa::suggest ranks ledger names for any box or narration               │
 │   client rule 100+ ► learned memory 95+ ► corrections 80+ ► used here 50+ ► books 40+ ►     │
 │   standard library 20+      coa::learning_test scores it with and without learning           │
 └──────────────────────────────────────────────┬───────────────────────────────────────────────┘
                                                ▼
                 the next correction starts at step 1 with a better first guess;
                 bankx::age_rules suspends rules that people keep overriding
```

Reading the diagram as an accountant: the first four steps are an approval workflow, like a reviewer signing off a journal before it posts. Step 5 only reads. It never changes the books; it orders the choices shown to the person.

