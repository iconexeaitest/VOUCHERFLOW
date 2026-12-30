# Study 2 · Rust: import, Tally XML, GST papers and reports

This part covers the nine Rust files that bring data in and send results out. `parse.rs`, `pdfbank.rs` and `ocr.rs` read files (CSV, Excel, GST portal JSON, bank PDFs, scanned pages). `tally.rs` builds and reads TallyPrime XML. `gst.rs` and `recon.rs` produce GST working papers and match GSTR-2B against the books. `report.rs` and `pdf.rs` write the XLSX and PDF files the user keeps. `itref.rs` holds the Income-tax section references used in auditor flags. Study 1 has the syntax primer, so this part starts with a short table of what you will meet, then goes file by file. Every code block is copied from commit ffae14e with the shell, so the line numbers match the files.

**Money and dates in this part.** Money is `Paise` (an `i64`, one hundredth of a rupee). There is no floating point in any money total. Dates travel as ISO text `YYYY-MM-DD`, which sorts correctly as plain text. Keep this in mind when you read every comparison such as `d.doc_date < a`.

## Rust you will meet in this part

| # | Rust item | Plain meaning | Seen in this part |
|---|---|---|---|
| 1 | `Option<T>` with `Some(x)` / `None` | A value that may be absent. Replaces "null". | `amt()` returns `Option<Paise>`: `None` when the text is not a number |
| 2 | `Result<T, String>` and `?` | Success value or an error message. `?` returns the error to the caller at once. | `read_table()`, `post_raw()` |
| 3 | `&str` and `String` | `&str` is borrowed text you only read. `String` is text you own and can change. | every function signature |
| 4 | `let Some(x) = … else { … }` | Take the value out of an `Option`, or run the `else` block (usually `continue` or `return`). | `read_bank_with()`, `recon::run()` |
| 5 | Closures `\|r\| …` and iterator chains `.iter().map().filter().collect()` | A closure is a small unnamed function. A chain transforms a list step by step. | `read_table()`, `r12()` |
| 6 | `struct`, `impl`, `#[derive(...)]` | A record type, its methods, and auto-written helpers (copy, print, JSON). | `Voucher`, `BankRow`, `Preset` |
| 7 | `HashMap`, `BTreeMap`, `.entry(k).or_default()` | Lookup tables. `BTreeMap` keeps keys sorted. `entry` creates the slot if missing. | `recon::run()`, `r11()` |
| 8 | `match` with patterns and guards | A switch that must cover every case. `Some(p) if p - amt == bal =>` adds a condition. | `pdfbank::read()`, `section()` |
| 9 | `format!`, `json!`, `include_bytes!` and other `name!` macros | Code that writes code at build time. `format!` builds text, `json!` builds JSON, `include_bytes!` embeds a file in the exe. | `tally.rs`, `gst.rs`, `ocr.rs` |
| 10 | `#[cfg(test)] mod tests` with `assert_eq!` | Code compiled only for `cargo test`. Each `#[test]` fn is one check of expected behaviour. | the last part of every file |

---

## prototype/src/parse.rs

**What it does:** This is the front door for data. It turns messy text from CSV, Excel and GST portal JSON into clean values: amounts in paise, dates in ISO form, invoice keys with no punctuation. It finds the header row of a statement or register by looking for header words, not by column position, and it reports every row it cannot read instead of guessing. The portal readers (`read_gstr2b`, `read_gstr1`) turn GSTR-2B and GSTR-1 JSON into the same `Doc` record that a sales or purchase register produces.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `Paise` (type) | 9 | Money type: whole paise in an `i64` |
| `amt` | 11–58 | Text such as `1,23,456.78`, `(500)`, `500 Cr` to paise |
| `amt_json` | 60–67 | JSON number or string to paise |
| `MONTHS` | 69 | Month abbreviations for dates like `3-Apr-2026` |
| `ymd_ok` | 71–73 | Builds an ISO date only if the day exists |
| `excel_serial` | 75–82 | Excel day number to ISO date |
| `date` | 84–115 | Many date layouts to ISO |
| `tally_date` | 117–120 | ISO to `yyyymmdd` for Tally |
| `inv_norm` | 122–144 | Invoice number to a comparison key |
| `pan_of` | 146–150 | PAN is characters 3–12 of a GSTIN |
| `gstin_ok` | 152–171 | GSTIN check-digit test |
| `read_table` | 174–218 | CSV or Excel bytes to a grid of text |
| `iso_to_dmy` | 220–227 | ISO to `dd-mm-yyyy` |
| `norm_head` | 229–231 | Header text to a lower-case key |
| `find_header` | 233–256 | Finds the header row and column of each field |
| `BankRow`, `BankRead` | 260–278 | One statement row; the result of reading a statement |
| `BANK_FIELDS` | 280–287 | Header synonyms for bank statements |
| `Preset` (+ `impl`) | 289–335 | User-defined bank layout from screen B4, with a check |
| `preset_header` | 337–352 | Finds the header row for a preset |
| `HeaderMap`, `sample` | 354–362 | First rows plus a guessed header, for the B4 form |
| `drcr_is_debit` | 364–371 | `Dr`/`Cr` marks to debit or credit |
| `read_bank`, `read_bank_with` | 373–454 | Statement bytes to `BankRead`, with balance check |
| `Doc` | 458–489 | One invoice or note, from any source |
| `REG_FIELDS` | 491–510 | Header synonyms for sales/purchase registers |
| `read_register` | 512–573 | Register file to `Doc` list |
| `line_json` | 575–577 | One rate line as JSON text |
| `merge_rate_lines` | 579–623 | Joins rate-wise lines of one invoice |
| `unwrap_env` | 627–637 | Strips the portal `data` envelope |
| `detect_json` | 639–661 | GSTR-1 or GSTR-2B? |
| `sum_items`, `rates` | 663–684 | Totals and rate list from invoice items |
| `read_gstr2b` | 686–731 | GSTR-2B JSON to `Doc` list |
| `js`, `arr` | 734–739 | Small JSON getters |
| `item_lines` | 741–757 | Portal items to register line format |
| `g1_doc` | 759–787 | One GSTR-1 invoice or note to `Doc` |
| `read_gstr1` | 790–907 | GSTR-1 JSON, all sections, to `Doc` list |
| `mod tests`, `mod props` | 909–1010 | Unit tests, property tests, frozen 1,000-row set |

### prototype/src/parse.rs: amt (lines 11–58)

**Purpose:** `// turn amount text like "1,23,456.78" or "(500)" into whole paise without floating point`

**Flow:**
```text
 text ──► strip ₹ , spaces ──► empty or "-"? ──yes──► None
                                    │no
                                    ▼
        ( ) around it? ► negative      ends CR? ► flip sign     leading "-" ► flip sign
                                    ▼
                    split at "." into rupees and fraction
                                    ▼
           not all digits? ──yes──► parse as f64 (1.5E+05), round ──► Some(paise)
                                    │no
                                    ▼
        rupees×100 + first two fraction digits + 1 if third digit ≥ 5 ──► sign ──► Some(paise)
```

**Code (verbatim, lines 11–58 of prototype/src/parse.rs):**

```rust
/// "1,23,456.78" / "(500.00)" / "500 Cr" / "₹ 12.5" -> paise. None when not a number.
pub fn amt(s: &str) -> Option<Paise> {
    let mut t: String = s.trim().replace(['₹', ',', ' ', '\u{a0}'], "");
    if t.is_empty() || t == "-" {
        return None;
    }
    let mut neg = false;
    if t.starts_with('(') && t.ends_with(')') {
        neg = true;
        t = t[1..t.len() - 1].to_string();
    }
    let up = t.to_uppercase();
    if up.ends_with("CR") {
        neg = !neg;
        t.truncate(t.len() - 2);
    } else if up.ends_with("DR") {
        t.truncate(t.len() - 2);
    }
    if let Some(r) = t.strip_prefix('-') {
        neg = !neg;
        t = r.to_string();
    }
    let (ip, fp) = match t.split_once('.') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (t.clone(), String::new()),
    };
    if ip.is_empty() && fp.is_empty() {
        return None;
    }
    if !ip.chars().all(|c| c.is_ascii_digit()) || !fp.chars().all(|c| c.is_ascii_digit()) {
        // scientific notation from spreadsheets, e.g. 1.5E+05
        let f: f64 = t.parse().ok()?;
        let p = (f * 100.0).round() as i64;
        return Some(if neg { -p } else { p });
    }
    let whole: i64 = if ip.is_empty() { 0 } else { ip.parse().ok()? };
    let mut frac = fp.clone();
    while frac.len() < 3 {
        frac.push('0');
    }
    let two: i64 = frac[..2].parse().ok()?;
    let third = frac.as_bytes()[2] - b'0';
    let mut p = whole * 100 + two + if third >= 5 { 1 } else { 0 };
    if neg {
        p = -p;
    }
    Some(p)
}
```

**How it works, part by part:**
1. `pub fn amt(s: &str) -> Option<Paise>` — `pub` makes it visible to other files. `&str` is borrowed text. `Option<Paise>` means "a number of paise, or `None`". The `///` line above is a doc comment.
2. `s.trim().replace(['₹', ',', ' ', '\u{a0}'], "")` — removes the rupee sign, commas, spaces and the non-breaking space in one call (the array lists the characters to drop). `let mut t: String` makes an owned, changeable copy.
3. `if t.is_empty() || t == "-" { return None; }` — nothing to read, so give back `None`.
4. `starts_with('(') && ends_with(')')` — accountants write negatives in brackets. `t[1..t.len() - 1]` is a slice from the second character to the one before the last.
5. `up.ends_with("CR")` — a trailing `Cr` flips the sign, as in a ledger balance read as credit. `t.truncate(len - 2)` cuts those two letters. `DR` is just removed.
6. `if let Some(r) = t.strip_prefix('-')` — `strip_prefix` returns the text after a leading `-`, or `None`. A minus sign flips `neg` again, so `(−500)` would read as positive.
7. `t.split_once('.')` returns `Some((before, after))` if there is a dot. The `match` makes two `String`s, rupees `ip` and fraction `fp`.
8. `if !ip.chars().all(|c| c.is_ascii_digit()) ...` — `|c| ...` is a closure. If anything other than digits is left, the text is probably `1.5E+05` from a spreadsheet. Only then does the code use `f64`, `t.parse().ok()?` (the `?` returns `None` early on failure) and `.round()`.
9. `while frac.len() < 3 { frac.push('0'); }` — pads the fraction to three digits, so `.5` becomes `.500`.
10. `frac[..2].parse().ok()?` — the first two fraction digits are the paise. `frac.as_bytes()[2] - b'0'` is the third digit as a number (`b'0'` is the byte value of the character 0).
11. `whole * 100 + two + if third >= 5 { 1 } else { 0 }` — integer arithmetic only. Rounding is half up on the third digit, so `12.345` gives 1235 paise. `if` is an expression and gives a value.
12. `Some(p)` — the last line, with no `;`, is the return value.

**To change it safely:**
- Every importer calls `amt`. Test `amounts` (in `mod tests` below) and the property test `amount_round_trip` must still pass.
- Do not use `f64` for ordinary amounts: the only float path is the scientific-notation branch.

### prototype/src/parse.rs: amt_json, MONTHS, ymd_ok, excel_serial (lines 60–82)

**Purpose:** `// small helpers: JSON number to paise, and safe construction of ISO dates`

**Flow:**
```text
 JSON value ──► Number? ──► to_string ──► amt()      ──► paise (0 if unreadable)
              └► String? ──────────────► amt()
              └► other ──► 0

 day number f ──► between 1 and 100000? ──no──► None
                         │yes
                         ▼
          1899-12-30 + whole days ──► "YYYY-MM-DD"
```

**Code (verbatim, lines 60–82 of prototype/src/parse.rs):**

```rust
/// JSON numbers (portal files) -> paise, rounding half away from zero.
pub fn amt_json(v: Option<&Value>) -> Paise {
    match v {
        Some(Value::Number(n)) => amt(&n.to_string()).unwrap_or(0),
        Some(Value::String(s)) => amt(s).unwrap_or(0),
        _ => 0,
    }
}

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];

fn ymd_ok(y: i32, m: u32, d: u32) -> Option<String> {
    chrono::NaiveDate::from_ymd_opt(y, m, d).map(|x| x.format("%Y-%m-%d").to_string())
}

/// Excel serial (1900 system) -> ISO date.
pub fn excel_serial(f: f64) -> Option<String> {
    if !(1.0..100000.0).contains(&f) {
        return None;
    }
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    Some((base + chrono::Duration::days(f.trunc() as i64)).format("%Y-%m-%d").to_string())
}
```

**How it works, part by part:**
1. `v: Option<&Value>` — `Value` is a JSON value from `serde_json`. `&` means borrowed. `Option` because a key may be missing in the portal file.
2. `match v { Some(Value::Number(n)) => ..., Some(Value::String(s)) => ..., _ => 0 }` — `match` picks the first pattern that fits. `_` is "anything else". Portal files sometimes quote numbers, so both forms are read.
3. `amt(&n.to_string()).unwrap_or(0)` — turning the number into text and reading it with `amt` keeps one rounding rule everywhere. `unwrap_or(0)` supplies 0 when `amt` returns `None`.
4. `const MONTHS: [&str; 12]` — a fixed array of 12 text slices, fixed at build time. Used to read `Apr` in `3-Apr-2026`.
5. `chrono::NaiveDate::from_ymd_opt(y, m, d).map(|x| x.format("%Y-%m-%d").to_string())` — the `chrono` library returns `None` for 31 February. `.map(...)` changes the inside of a `Some` and leaves `None` alone.
6. `(1.0..100000.0).contains(&f)` — a range test. Serial 1 is 1900 in Excel; the upper bound stops large numbers (like an account number) being read as dates.
7. `from_ymd_opt(1899, 12, 30)?` — Excel's day zero in practice (it counts a non-existent 29 Feb 1900). `?` returns `None` if the base date were invalid.
8. `base + chrono::Duration::days(f.trunc() as i64)` — adds whole days. `as i64` converts the number type.

**To change it safely:**
- `date()` depends on both helpers. Test `dates` checks `46115` becomes `2026-04-03`.

### prototype/src/parse.rs: date (lines 84–115)

**Purpose:** `// read the date layouts found in Indian bank and register files and return ISO yyyy-mm-dd`

**Flow:**
```text
 text ──► blank? ──► None
          │
          ▼
  drop time part (after space or T) ──► looks like a number? ──► excel_serial
          │no
          ▼
  split on - / .  ──► not 3 parts? ──► None
          │
          ▼
  first part has 4 digits? ──yes──► y-m-d ──► ymd_ok
          │no                      
          ▼
  day, month (number or Jan..Dec), year (2 digits → 20xx) ──► ymd_ok
```

**Code (verbatim, lines 84–115 of prototype/src/parse.rs):**

```rust
/// dd-mm-yyyy, dd/mm/yyyy, dd.mm.yyyy, yyyy-mm-dd, dd-Mon-yyyy, dd-Mon-yy, dd/mm/yy, with an optional time part.
pub fn date(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let t = t.split([' ', 'T']).next().unwrap_or(t);
    if let Ok(f) = t.parse::<f64>() {
        return excel_serial(f);
    }
    let parts: Vec<&str> = t.split(['-', '/', '.']).collect();
    if parts.len() != 3 {
        return None;
    }
    let (a, b, c) = (parts[0], parts[1], parts[2]);
    if a.len() == 4 {
        return ymd_ok(a.parse().ok()?, b.parse().ok()?, c.parse().ok()?);
    }
    let d: u32 = a.parse().ok()?;
    let m: u32 = match b.parse::<u32>() {
        Ok(m) => m,
        Err(_) => {
            let up = b.to_uppercase();
            (MONTHS.iter().position(|x| up.starts_with(x))? + 1) as u32
        }
    };
    let mut y: i32 = c.parse().ok()?;
    if c.len() == 2 {
        y += 2000;
    }
    ymd_ok(y, m, d)
}
```

**How it works, part by part:**
1. `let t = s.trim(); if t.is_empty() { return None; }` — the shadowing `let t` reuses the name `t` for a new value. This is normal Rust.
2. `t.split([' ', 'T']).next().unwrap_or(t)` — splits on a space or the letter `T` (as in `2026-04-03T10:15`) and keeps the first piece. `.next()` gives an `Option`; `unwrap_or(t)` falls back to the whole text.
3. `if let Ok(f) = t.parse::<f64>()` — if the text is a plain number, treat it as an Excel serial. `::<f64>` (the "turbofish") says which number type to parse into.
4. `let parts: Vec<&str> = t.split(['-', '/', '.']).collect();` — three possible separators. `collect()` gathers an iterator into a `Vec` (a growable list).
5. `let (a, b, c) = (parts[0], parts[1], parts[2]);` — destructuring: three names from one tuple.
6. `if a.len() == 4 { return ymd_ok(a.parse().ok()?, ...) }` — a four-character first part means year first. `.ok()` turns a parse `Result` into an `Option`, and `?` exits with `None` on failure.
7. `match b.parse::<u32>() { Ok(m) => m, Err(_) => { ... } }` — month as a number; otherwise look up the first three letters. `MONTHS.iter().position(|x| up.starts_with(x))?` finds the index, and `+ 1` makes it 1–12.
8. `if c.len() == 2 { y += 2000; }` — two-digit years are taken as 20xx. A statement from the 1990s would be misread, which is acceptable for current-year books.
9. The day-month order is always day first here. The US order (`mdy`) is handled in `read_bank_with` for a preset.

**To change it safely:**
- Add a new layout as another branch before the `parts.len() != 3` check, then add an `assert_eq!` to test `dates`. `date_never_panics` in `mod props` guards against crashes on odd text.

### prototype/src/parse.rs: tally_date, inv_norm, pan_of (lines 117–150)

**Purpose:** `// three small key builders: Tally date form, invoice-number matching key, PAN from GSTIN`

**Flow:**
```text
 "2026-04-03" ──► remove "-" ──► "20260403"

 "INV/001/25-26" ──► upper-case, drop space / - _ . \ # ──► "INV0012526"
        ──► in every run of digits, strip leading zeros ──► "INV12526"

 "33AABCS1429B1ZB" ──► characters 3..12 ──► "AABCS1429B"
```

**Code (verbatim, lines 117–150 of prototype/src/parse.rs):**

```rust
/// ISO -> dd-mm-yyyy for display and Tally (yyyymmdd via tally_date).
pub fn tally_date(iso: &str) -> String {
    iso.replace('-', "")
}

/// Invoice-number key: upper-case, drop spaces and / - _ . \ #, strip leading zeros in each numeric run.
pub fn inv_norm(s: &str) -> String {
    let up: String = s.trim().to_uppercase().chars().filter(|c| !matches!(c, ' ' | '/' | '-' | '_' | '.' | '\\' | '#')).collect();
    let mut out = String::new();
    let mut run = String::new();
    for ch in up.chars() {
        if ch.is_ascii_digit() {
            run.push(ch);
        } else {
            if !run.is_empty() {
                let z = run.trim_start_matches('0');
                out.push_str(if z.is_empty() { "0" } else { z });
                run.clear();
            }
            out.push(ch);
        }
    }
    if !run.is_empty() {
        let z = run.trim_start_matches('0');
        out.push_str(if z.is_empty() { "0" } else { z });
    }
    out
}

pub fn pan_of(gstin: &str) -> String {
    let g = gstin.trim().to_uppercase();
    // get() instead of slicing: a non-ASCII cell must not panic the import
    g.get(2..12).map(str::to_string).unwrap_or_default()
}
```

**How it works, part by part:**
1. `iso.replace('-', "")` — Tally wants `yyyymmdd`. Removing the dashes from an ISO date does that.
2. `.chars().filter(|c| !matches!(c, ' ' | '/' | '-' | '_' | '.' | '\\' | '#'))` — `matches!` is a macro that tests a pattern. The `|` between characters means "or". The filter keeps every character that is not punctuation.
3. `.collect()` into a `String` — the type written on the left (`let up: String`) tells `collect` what to build.
4. `let mut run = String::new();` — collects the current run of digits. When a non-digit arrives, the run is flushed: `run.trim_start_matches('0')` removes leading zeros, and an all-zero run becomes `"0"`.
5. `out.push_str(...)` appends text; `out.push(ch)` appends one character. The same flush is repeated after the loop for a run that ends the number.
6. Result: `INV/001/25-26` and `inv-1/2526` become the same key. This is the key used by `recon.rs`.
7. `g.get(2..12).map(str::to_string).unwrap_or_default()` — `.get(range)` returns `None` instead of crashing when the text is short or a character is wider than one byte. The comment above the line explains why: a non-ASCII cell once could have crashed the import. `str::to_string` is a function passed by name instead of a closure.

**To change it safely:**
- Changing `inv_norm` changes which documents match in `recon.rs`. Tests `invoice_keys` and `pan_of_non_ascii_does_not_panic` cover these.

### prototype/src/parse.rs: gstin_ok (lines 152–171)

**Purpose:** `// check the 15th character of a GSTIN against the mod-36 checksum`

**Flow:**
```text
 GSTIN ──► 15 characters? ──no──► false
              │yes
              ▼
 for each of first 14 chars: value (0-9, A-Z = 0..35)
        × 1 (even position) or × 2 (odd position)
        ► add quotient and remainder after dividing by 36
              ▼
 check = (36 − sum mod 36) mod 36 ──► character at that index == 15th char?
```

**Code (verbatim, lines 152–171 of prototype/src/parse.rs):**

```rust
/// GSTIN check digit (mod-36 checksum). True when the 15th character is right.
pub fn gstin_ok(g: &str) -> bool {
    let g = g.trim().to_uppercase();
    if g.len() != 15 {
        return false;
    }
    const CS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let b = g.as_bytes();
    let mut sum = 0u32;
    for (i, ch) in b[..14].iter().enumerate() {
        let v = match CS.iter().position(|c| c == ch) {
            Some(v) => v as u32,
            None => return false,
        };
        let p = v * if i % 2 == 0 { 1 } else { 2 };
        sum += p / 36 + p % 36;
    }
    let check = (36 - sum % 36) % 36;
    b[14] == CS[check as usize]
}
```

**How it works, part by part:**
1. `let g = g.trim().to_uppercase(); if g.len() != 15 { return false; }` — shadowing again. A GSTIN is exactly 15 characters.
2. `const CS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";` — the 36 allowed characters as bytes (`b"..."` is a byte string). A character's value is its index in this list.
3. `let b = g.as_bytes();` — the text as a slice of bytes, so each character can be indexed.
4. `for (i, ch) in b[..14].iter().enumerate()` — loops over the first 14 bytes with their position `i`. `enumerate()` adds the counter.
5. `match CS.iter().position(|c| c == ch) { Some(v) => v as u32, None => return false }` — a character outside the list means the GSTIN is wrong, so the function returns `false` at once.
6. `let p = v * if i % 2 == 0 { 1 } else { 2 };` — weights alternate 1, 2, 1, 2. `%` is the remainder.
7. `sum += p / 36 + p % 36;` — adds the "digits" of the product in base 36.
8. `let check = (36 - sum % 36) % 36; b[14] == CS[check as usize]` — the expected last character; the comparison is the return value.

**To change it safely:**
- This only checks the check digit, not whether the GSTIN is registered. Test `gstin_checksum` uses one valid and one altered number.

### prototype/src/parse.rs: read_table (lines 174–218)

**Purpose:** `// open a CSV or Excel file and return it as a plain grid of text cells`

**Flow:**
```text
 file name + bytes ──► looks like Excel? (.xlsx .xls .xlsm .ods, or starts "PK" / OLE header)
        │yes                                         │no
        ▼                                            ▼
 open workbook, first sheet               decode text, drop BOM
 each cell → text (numbers, dates)        pick delimiter from first 20 lines (, ; tab |)
        │                                  read with csv reader
        ▼                                            ▼
              Vec<Vec<String>>  (rows of cells)  ◄───┘
```

**Code (verbatim, lines 174–218 of prototype/src/parse.rs):**

```rust

pub fn read_table(name: &str, bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let lower = name.to_lowercase();
    if lower.ends_with(".xlsx") || lower.ends_with(".xls") || lower.ends_with(".xlsm") || lower.ends_with(".ods") || bytes.starts_with(b"PK") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        let mut wb = open_workbook_auto_from_rs(Cursor::new(bytes.to_vec())).map_err(|e| format!("Excel file could not be opened: {e}"))?;
        let sheet = wb.sheet_names().first().cloned().ok_or("The workbook has no sheets")?;
        let range = wb.worksheet_range(&sheet).map_err(|e| format!("Sheet '{sheet}' could not be read: {e}"))?;
        let rows = range
            .rows()
            .map(|r| {
                r.iter()
                    .map(|c| match c {
                        Data::Empty => String::new(),
                        Data::String(s) => s.clone(),
                        Data::Float(f) => {
                            if f.fract() == 0.0 && f.abs() < 1e15 {
                                format!("{}", *f as i64)
                            } else {
                                format!("{f}")
                            }
                        }
                        Data::Int(i) => i.to_string(),
                        Data::Bool(b) => b.to_string(),
                        Data::DateTime(d) => excel_serial(d.as_f64()).map(|x| iso_to_dmy(&x)).unwrap_or_default(),
                        Data::DateTimeIso(s) => s.clone(),
                        Data::DurationIso(s) => s.clone(),
                        Data::Error(_) => String::new(),
                    })
                    .collect()
            })
            .collect();
        return Ok(rows);
    }
    let text = String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string();
    // Title lines above the table carry no delimiters, so judge by the busiest of the first 20 lines.
    let sample: Vec<&str> = text.lines().take(20).collect();
    let delim = b",;\t|".iter().copied().rev().max_by_key(|d| sample.iter().map(|l| l.matches(*d as char).count()).max().unwrap_or(0)).unwrap_or(b',');
    let mut rdr = csv::ReaderBuilder::new().delimiter(delim).has_headers(false).flexible(true).from_reader(text.as_bytes());
    let mut out = vec![];
    for rec in rdr.records() {
        let rec = rec.map_err(|e| format!("CSV line could not be read: {e}"))?;
        out.push(rec.iter().map(|s| s.trim().to_string()).collect());
    }
    Ok(out)
}
```

**How it works, part by part:**
1. `Result<Vec<Vec<String>>, String>` — success is a list of rows, each a list of cells. The error is a message for the screen.
2. `bytes.starts_with(b"PK")` — a `.xlsx` file is a zip, and zip files start with the letters `PK`. `[0xD0, 0xCF, 0x11, 0xE0]` is the start of an old `.xls` file. The code trusts the file's content as well as its name.
3. `open_workbook_auto_from_rs(Cursor::new(bytes.to_vec()))` — the `calamine` library reads a workbook from memory. `Cursor` makes a byte buffer look like a file. `.map_err(|e| format!(...))?` converts the library's error into our message text and returns it if it failed.
4. `wb.sheet_names().first().cloned().ok_or("The workbook has no sheets")?` — takes the first sheet name. `ok_or` turns an `Option` into a `Result` with the given message.
5. `range.rows().map(|r| r.iter().map(|c| match c { ... }).collect()).collect()` — nested iterator chains. The inner `match` turns each kind of Excel cell (`Data::Empty`, `Data::String`, `Data::Float` and so on) into text.
6. `Data::Float(f) => if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", *f as i64) }` — a whole-number float such as `123456.0` is written without `.0`, so invoice numbers stay clean. `*f` reads the value behind a reference.
7. `Data::DateTime(d) => excel_serial(...).map(|x| iso_to_dmy(&x)).unwrap_or_default()` — a date cell becomes `dd-mm-yyyy` text, which `date()` can read later.
8. `String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}')` — decodes text and removes a byte-order mark if present. "Lossy" replaces bad bytes with a placeholder.
9. `let delim = b",;\t|".iter().copied().rev().max_by_key(...)` — counts each candidate delimiter in the busiest of the first 20 lines and picks the most frequent. `.rev()` makes comma win a tie. Title lines above the table have no delimiter, so judging by the busiest line is safer than judging by line 1.
10. `csv::ReaderBuilder::new().delimiter(delim).has_headers(false).flexible(true)` — builder style: each call returns the builder. `flexible(true)` allows rows with different cell counts.
11. `for rec in rdr.records()` — one record per line; `rec.map_err(...)?` stops on a bad line. `s.trim().to_string()` trims each cell.

**To change it safely:**
- All file importers (bank, register) start here. Test `csv_with_title_lines` covers the title-line case.
- Excel dates are converted to `dd-mm-yyyy` here, so `date()` must keep reading that layout.

### prototype/src/parse.rs: iso_to_dmy, norm_head, find_header (lines 220–256)

**Purpose:** `// find the header row and the column of each wanted field by matching header words`

**Flow:**
```text
 rows ──► for each of first 40 rows ──► clean every cell (lower-case letters+digits only)
              │
              ▼
   for each wanted field: exact synonym match, else "contains" a synonym (≥4 letters)
              │            (a column is given to one field only)
              ▼
   all required fields found? ──yes──► Some((row number, field → column))
              │no
              ▼
          next row ... ──► None after 40 rows
```

**Code (verbatim, lines 220–256 of prototype/src/parse.rs):**

```rust
fn iso_to_dmy(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    if p.len() == 3 {
        format!("{}-{}-{}", p[2], p[1], p[0])
    } else {
        iso.to_string()
    }
}

fn norm_head(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// Finds the header row (first 40 rows) and the column index of each field, by synonyms.
/// Returns (header_row_index, field -> column).
pub fn find_header(rows: &[Vec<String>], fields: &[(&str, &[&str], bool)]) -> Option<(usize, std::collections::HashMap<String, usize>)> {
    for (ri, row) in rows.iter().take(40).enumerate() {
        let heads: Vec<String> = row.iter().map(|c| norm_head(c)).collect();
        let mut map = std::collections::HashMap::new();
        for (field, syns, _) in fields {
            // exact synonym first, then "contains"
            let pos = heads
                .iter()
                .position(|h| syns.iter().any(|s| h == s))
                .or_else(|| heads.iter().position(|h| !h.is_empty() && syns.iter().any(|s| s.len() >= 4 && h.contains(s))));
            if let Some(p) = pos {
                if !map.values().any(|v| *v == p) {
                    map.insert(field.to_string(), p);
                }
            }
        }
        if fields.iter().filter(|(_, _, req)| *req).all(|(f, _, _)| map.contains_key(*f)) {
            return Some((ri, map));
        }
    }
    None
}
```

**How it works, part by part:**
1. `fn iso_to_dmy` — splits `2026-04-03` on `-` and puts the parts back as `03-04-2026`. If it is not three parts, the text is returned unchanged.
2. `norm_head` — `to_lowercase()`, then keeps only letters and digits. `"Txn. Date"` becomes `"txndate"`, so spacing and punctuation in the bank's header do not matter.
3. `fields: &[(&str, &[&str], bool)]` — a list of tuples: field name, list of synonyms, and `true` if the field is required. The constants `BANK_FIELDS` and `REG_FIELDS` have this shape.
4. `for (ri, row) in rows.iter().take(40).enumerate()` — only the first 40 rows are searched, with their index `ri`.
5. `heads.iter().position(|h| syns.iter().any(|s| h == s))` — `position` returns the column of the first header equal to any synonym. `.or_else(|| ...)` runs the second search only if the first found nothing.
6. `h.contains(s)` with `s.len() >= 4` — the loose match is allowed only for synonyms of four letters or more. This stops `dr` matching inside `address`.
7. `if !map.values().any(|v| *v == p)` — one column can belong to one field only. The first field to claim a column keeps it.
8. `if fields.iter().filter(|(_, _, req)| *req).all(|(f, _, _)| map.contains_key(*f))` — keeps only required fields and checks that all are in the map.
9. `std::collections::HashMap<String, usize>` — a lookup table from field name to column number.

**To change it safely:**
- To support a new bank header, add its normalised text to the synonym list in `BANK_FIELDS`, not new code.
- `read_bank_with` and `read_register` both depend on this function.

### prototype/src/parse.rs: BankRow, BankRead, BANK_FIELDS (lines 260–287)

**Purpose:** `// the shapes of a bank row and a bank read result, and the header words that identify bank columns`

**Flow:**
```text
 BANK_FIELDS (name, synonyms, required?) ──► find_header ──► column numbers
 each data row ──► BankRow { src_row, date, narr, reference, debit, credit, balance }
 all rows + notes ──► BankRead { rows, skipped, balance_breaks, has_balance, looks_swapped }
```

**Code (verbatim, lines 260–287 of prototype/src/parse.rs):**

```rust
#[derive(Debug, Clone, serde::Serialize)]
pub struct BankRow {
    pub src_row: usize,
    pub date: String,
    pub narr: String,
    pub reference: String,
    pub debit: Paise,
    pub credit: Paise,
    pub balance: Option<Paise>,
}

pub struct BankRead {
    pub rows: Vec<BankRow>,
    pub skipped: Vec<String>,
    pub balance_breaks: Vec<usize>,
    pub has_balance: bool,
    /// Reading withdrawals as deposits (and the reverse) leaves fewer than half the balance breaks.
    pub looks_swapped: bool,
}

pub const BANK_FIELDS: &[(&str, &[&str], bool)] = &[
    ("date", &["date", "txndate", "transactiondate", "valuedate", "trandate", "postingdate", "valuedt", "txndt"], true),
    ("narr", &["narration", "description", "particulars", "transactionremarks", "remarks", "details", "transactiondetails"], true),
    ("reference", &["chqrefno", "refno", "chequeno", "chqno", "referenceno", "refnochequeno", "chequenumber", "chqrefnumber", "utr", "reference"], false),
    ("debit", &["withdrawalamtinr", "withdrawalamt", "withdrawalamount", "withdrawalamountinr", "withdrawals", "withdrawal", "debit", "debitamount", "dr", "debitamt", "paymentamount"], true),
    ("credit", &["depositamtinr", "depositamt", "depositamount", "depositamountinr", "deposits", "deposit", "credit", "creditamount", "cr", "creditamt", "receiptamount"], true),
    ("balance", &["closingbalance", "balance", "balanceinr", "runningbalance", "balanceamt", "availablebalance"], false),
];
```

**How it works, part by part:**
1. `#[derive(Debug, Clone, serde::Serialize)]` — an attribute that asks the compiler to write code for you: `Debug` (printing for logs), `Clone` (copying) and `Serialize` (turning the row into JSON for the screen).
2. `pub struct BankRow { ... }` — a record. Each line is `name: type`. `src_row` is the line number in the source file, so the user can find it. `debit` and `credit` are `Paise`.
3. `pub balance: Option<Paise>` — the running balance may be absent.
4. `pub struct BankRead` — what the reader returns: `rows`, a list of `skipped` messages, `balance_breaks` (source rows where the balance does not follow), `has_balance`, and `looks_swapped`. The `///` comment explains that last flag.
5. `pub const BANK_FIELDS: &[(&str, &[&str], bool)]` — a constant list. Each tuple is (field, synonyms, required). Required: date, narration, debit, credit. Optional: reference, balance. The synonyms cover common Indian bank headings such as `withdrawalamtinr`, `chqrefno`, `closingbalance`.

**To change it safely:**
- A new field in `BankRow` must be added at every place that builds one: `read_bank_with` and `pdfbank::read`.
- `BankRow` is sent to the browser as JSON, so a renamed field breaks the screen.

### prototype/src/parse.rs: Preset and its check (lines 289–335)

**Purpose:** `// a bank layout the user defines once on screen B4, with a check that it is complete`

**Flow:**
```text
 B4 form ──► Preset { name, date, narr, [reference], debit+credit  OR  amount+drcr, [balance], date_order }
                │
                ▼ check()
   name given? ─► date and narration given? ─► (debit AND credit) OR (amount AND drcr)? ─► Ok / Err(message)
```

**Code (verbatim, lines 289–335 of prototype/src/parse.rs):**

```rust
/// A bank statement layout defined by the user in B4: the header text of each column.
/// Either `debit` and `credit`, or `amount` with a `drcr` column ("Dr"/"Cr", "D"/"C", "W"/"D").
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Preset {
    pub name: String,
    pub date: String,
    pub narr: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub debit: String,
    #[serde(default)]
    pub credit: String,
    #[serde(default)]
    pub amount: String,
    #[serde(default)]
    pub drcr: String,
    #[serde(default)]
    pub balance: String,
    /// "dmy" (default) or "mdy"
    #[serde(default)]
    pub date_order: String,
}

impl Preset {
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Type the bank name".into());
        }
        if self.date.trim().is_empty() || self.narr.trim().is_empty() {
            return Err("Choose the date and narration columns".into());
        }
        let split = !self.debit.trim().is_empty() && !self.credit.trim().is_empty();
        let single = !self.amount.trim().is_empty() && !self.drcr.trim().is_empty();
        if !split && !single {
            return Err("Choose the withdrawal and deposit columns, or one amount column and its Dr/Cr column".into());
        }
        Ok(())
    }
    fn fields(&self) -> Vec<(&'static str, &str)> {
        [("date", &self.date), ("narr", &self.narr), ("reference", &self.reference), ("debit", &self.debit), ("credit", &self.credit), ("amount", &self.amount), ("drcr", &self.drcr), ("balance", &self.balance)]
            .into_iter()
            .filter(|(_, h)| !h.trim().is_empty())
            .map(|(f, h)| (f, h.as_str()))
            .collect()
    }
}
```

**How it works, part by part:**
1. `#[derive(... Default, serde::Serialize, serde::Deserialize)]` — `Default` lets code build a `Preset` with `..Default::default()` (all text empty). `Deserialize` lets it be read back from JSON saved in the workspace.
2. `#[serde(default)]` above a field — if the saved JSON lacks that field, use the default value. Older saved presets still load.
3. `impl Preset { ... }` — a block of methods for the type. `&self` means "read this preset, do not change it".
4. `pub fn check(&self) -> Result<(), String>` — `Result<(), String>` is "nothing on success, a message on failure". `()` is the empty value.
5. `let split = !self.debit.trim().is_empty() && !self.credit.trim().is_empty();` — the bank has separate withdrawal and deposit columns. `single` is one amount column with a Dr/Cr marker column.
6. `if !split && !single { return Err("...".into()); }` — `.into()` converts the string literal into a `String`. `Err(...)` is the failure form of `Result`.
7. `Ok(())` — success with nothing to return.
8. `fn fields(&self) -> Vec<(&'static str, &str)>` — builds a list of (field, header text) for the non-blank entries. `&'static str` is text that lives for the whole program (the field names). `.into_iter().filter(...).map(...).collect()` is the same iterator chain pattern as before.

**To change it safely:**
- `preset_header` and `read_bank_with` use `fields()`. The test `preset_amount_with_drcr_and_mdy` covers `check`, and a failing `check` case.

### prototype/src/parse.rs: preset_header, HeaderMap, sample, drcr_is_debit, read_bank (lines 337–375)

**Purpose:** `// find a preset's header row, give the B4 form a sample, and decode Dr/Cr marks`

**Flow:**
```text
 preset ──► each of first 60 rows ──► every named header present exactly (case, spaces ignored)? ──► (row, columns)
 file ──► read_table ──► take first 30 rows + find_header guess ──► B4 form
 "Dr" "Cr" "W" "DEP" ... ──► Some(true) debit / Some(false) credit / None unknown
 read_bank(...) = read_bank_with(..., no preset)
```

**Code (verbatim, lines 337–375 of prototype/src/parse.rs):**

```rust
/// Header row and columns for a preset: every named header must be in one row (exact, case and spaces ignored).
fn preset_header(rows: &[Vec<String>], p: &Preset) -> Option<(usize, std::collections::HashMap<String, usize>)> {
    for (ri, row) in rows.iter().take(60).enumerate() {
        let heads: Vec<String> = row.iter().map(|c| norm_head(c)).collect();
        let mut map = std::collections::HashMap::new();
        for (f, h) in p.fields() {
            if let Some(i) = heads.iter().position(|x| *x == norm_head(h)) {
                map.insert(f.to_string(), i);
            }
        }
        if map.len() == p.fields().len() {
            return Some((ri, map));
        }
    }
    None
}

/// First rows of a statement and the columns found by the synonym search, to fill in the B4 form.
/// header row and field -> column
pub type HeaderMap = (usize, std::collections::HashMap<String, usize>);

pub fn sample(name: &str, bytes: &[u8]) -> Result<(Vec<Vec<String>>, Option<HeaderMap>), String> {
    let rows = read_table(name, bytes)?;
    let guess = find_header(&rows, BANK_FIELDS);
    Ok((rows.into_iter().take(30).collect(), guess))
}

fn drcr_is_debit(v: &str) -> Option<bool> {
    let t = v.trim().to_ascii_uppercase();
    match t.as_str() {
        "DR" | "D" | "DEBIT" | "W" | "WDL" | "WITHDRAWAL" | "DR." => Some(true),
        "CR" | "C" | "CREDIT" | "DEP" | "DEPOSIT" | "CR." => Some(false),
        _ => None,
    }
}

pub fn read_bank(name: &str, bytes: &[u8], swap: bool) -> Result<BankRead, String> {
    read_bank_with(name, bytes, swap, None)
}
```

**How it works, part by part:**
1. `preset_header` — like `find_header` but stricter: `heads.iter().position(|x| *x == norm_head(h))` needs an exact match of the user's header text. `map.len() == p.fields().len()` checks every named header was found in that one row.
2. `pub type HeaderMap = (usize, HashMap<String, usize>);` — a type alias, a short name for a long type. It is used so the signature of `sample` stays readable.
3. `sample` returns `(Vec<Vec<String>>, Option<HeaderMap>)` — the first 30 rows (`into_iter().take(30).collect()`) and the best guess. Note `rows` is borrowed by `find_header` first, then moved by `into_iter`. Rust checks that order at build time.
4. `drcr_is_debit` — `match t.as_str() { "DR" | "D" | ... => Some(true), ... _ => None }`. `|` inside a pattern means "or". `None` means the mark is not understood, so the row is skipped and reported.
5. `read_bank` — one line that calls `read_bank_with` with `None` for the preset. This keeps one real implementation.

**To change it safely:**
- To accept another Dr/Cr word, add it to one of the two match arms.

### prototype/src/parse.rs: read_bank_with, part 1: header, dates, amounts (lines 377–418)

**Purpose:** `// read each statement row after the header into a date and a debit or credit amount`

**Flow:**
```text
 bytes ──► read_table ──► header: preset? ──► preset_header   else ──► find_header   (error text if none)
                                  │
                                  ▼
 for each row below the header ──► blank? skip
        date: read (swap day/month if preset says mdy) ──► not readable? note in `skipped`, continue
        amount: amount+Dr/Cr column  OR  debit column and credit column
```

**Code (verbatim, lines 377–418 of prototype/src/parse.rs):**

```rust
pub fn read_bank_with(name: &str, bytes: &[u8], swap: bool, preset: Option<&Preset>) -> Result<BankRead, String> {
    let rows = read_table(name, bytes)?;
    let (hi, map) = match preset {
        Some(p) => preset_header(&rows, p).ok_or_else(|| format!("The headers of bank format '{}' are not all in one row of this file. Check the format in B4.", p.name))?,
        None => find_header(&rows, BANK_FIELDS).ok_or("No header row with date, narration, withdrawal/debit and deposit/credit columns was found in the first 40 rows. Define the format in B4.")?,
    };
    let mdy = preset.map(|p| p.date_order == "mdy").unwrap_or(false);
    let get = |r: &Vec<String>, f: &str| map.get(f).and_then(|i| r.get(*i)).cloned().unwrap_or_default();
    let mut out = vec![];
    let mut skipped = vec![];
    for (i, r) in rows.iter().enumerate().skip(hi + 1) {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let mut d = get(r, "date");
        if mdy {
            let p: Vec<&str> = d.trim().split(['/', '-', '.']).collect();
            if p.len() == 3 {
                d = format!("{}-{}-{}", p[1], p[0], p[2]);
            }
        }
        let Some(iso) = date(&d) else {
            if !d.trim().is_empty() || !get(r, "narr").trim().is_empty() {
                skipped.push(format!("row {}: date '{}' not read", i + 1, d));
            }
            continue;
        };
        let (mut debit, mut credit) = if map.contains_key("amount") {
            let a = amt(&get(r, "amount")).unwrap_or(0).abs();
            match drcr_is_debit(&get(r, "drcr")) {
                Some(true) => (a, 0),
                Some(false) => (0, a),
                None => {
                    if a != 0 {
                        skipped.push(format!("row {}: Dr/Cr mark '{}' not read", i + 1, get(r, "drcr")));
                    }
                    continue;
                }
            }
        } else {
            (amt(&get(r, "debit")).unwrap_or(0).abs(), amt(&get(r, "credit")).unwrap_or(0).abs())
        };
```

**How it works, part by part:**
1. `preset: Option<&Preset>` — the preset is optional and borrowed. `swap: bool` is the user's "my columns are reversed" switch.
2. `let (hi, map) = match preset { Some(p) => preset_header(...).ok_or_else(|| format!(...))?, None => find_header(...).ok_or("...")? };` — one `match` that gives back a tuple. `ok_or_else` builds the error message only when needed. `?` leaves the function with that message if there is no header.
3. `let mdy = preset.map(|p| p.date_order == "mdy").unwrap_or(false);` — true only when a preset says month-first dates.
4. `let get = |r: &Vec<String>, f: &str| map.get(f).and_then(|i| r.get(*i)).cloned().unwrap_or_default();` — a closure stored in a variable. It looks up the column for field `f`, then the cell in row `r`, and gives an empty string if either is missing.
5. `for (i, r) in rows.iter().enumerate().skip(hi + 1)` — every row after the header row.
6. `if r.iter().all(|c| c.trim().is_empty()) { continue; }` — skips blank rows. `continue` goes to the next loop turn.
7. `let p: Vec<&str> = d.trim().split(['/', '-', '.']).collect(); d = format!("{}-{}-{}", p[1], p[0], p[2]);` — for month-first files, swaps the first two parts so `date()` can read them as day-month-year.
8. `let Some(iso) = date(&d) else { ... continue; };` — `let ... else`: take the value or run the block, which must leave the loop turn. A date that cannot be read is added to `skipped` with its row number (`i + 1` because rows are counted from 1).
9. `let (mut debit, mut credit) = if map.contains_key("amount") { ... } else { ... };` — an `if` that returns a tuple. In the single-amount case `drcr_is_debit` decides which side gets the amount; `abs()` removes any sign. In the two-column case each side is read with `amt(...).unwrap_or(0).abs()`.
10. `Some(true) => (a, 0), Some(false) => (0, a), None => { ...; continue; }` — the three possible answers of `drcr_is_debit`.

**To change it safely:**
- A row skipped here is shown to the user in the import notes, never dropped silently. Keep that rule.

### prototype/src/parse.rs: read_bank_with, part 2: swap, push, balance check (lines 419–454)

**Purpose:** `// build the rows, then test that previous balance + credit - debit equals each new balance`

**Flow:**
```text
 swap switch on? ──► exchange debit and credit
 no debit and no credit? ──► note "no amount", skip
 push BankRow
 after the loop:
   every row has a balance? ──► has_balance
   count rows where  prev balance + credit − debit  differs from this balance by > 1 paisa  ──► balance_breaks
   same count with debit/credit flipped is under half? ──► looks_swapped
```

**Code (verbatim, lines 419–454 of prototype/src/parse.rs):**

```rust
        if swap {
            std::mem::swap(&mut debit, &mut credit);
        }
        if debit == 0 && credit == 0 {
            skipped.push(format!("row {}: no amount", i + 1));
            continue;
        }
        out.push(BankRow {
            src_row: i + 1,
            date: iso,
            narr: get(r, "narr"),
            reference: get(r, "reference"),
            debit,
            credit,
            balance: map.get("balance").and_then(|_| amt(&get(r, "balance"))),
        });
    }
    // balance continuity: previous balance + credit - debit = this balance (tolerance 1 paisa)
    let has_balance = out.iter().all(|r| r.balance.is_some()) && !out.is_empty();
    let breaks_of = |flip: bool| -> Vec<usize> {
        let mut v = vec![];
        if has_balance {
            for w in out.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                let (dr, cr) = if flip { (b.credit, b.debit) } else { (b.debit, b.credit) };
                if (a.balance.unwrap_or(0) + cr - dr - b.balance.unwrap_or(0)).abs() > 1 {
                    v.push(b.src_row);
                }
            }
        }
        v
    };
    let breaks = breaks_of(false);
    let looks_swapped = !breaks.is_empty() && breaks_of(true).len() * 2 < breaks.len();
    Ok(BankRead { rows: out, skipped, balance_breaks: breaks, has_balance, looks_swapped })
}
```

**How it works, part by part:**
1. `std::mem::swap(&mut debit, &mut credit);` — exchanges the two values in place. `&mut` is a borrow that allows change.
2. `out.push(BankRow { src_row: i + 1, date: iso, narr: get(r, "narr"), ... })` — builds a record and adds it to the list. `map.get("balance").and_then(|_| amt(&get(r, "balance")))` reads the balance only if the file has that column.
3. `let has_balance = out.iter().all(|r| r.balance.is_some()) && !out.is_empty();` — true only if every row has a balance.
4. `let breaks_of = |flip: bool| -> Vec<usize> { ... };` — a closure with a typed result. It walks `out.windows(2)`, which gives each pair of neighbouring rows `[a, b]`.
5. `(a.balance.unwrap_or(0) + cr - dr - b.balance.unwrap_or(0)).abs() > 1` — the running-balance test. A difference of 1 paisa is tolerated. A failing row's `src_row` goes into the list.
6. `breaks_of(true)` — the same test with debit and credit read the other way round. If that gives fewer than half the breaks (`.len() * 2 < breaks.len()`), the user probably has the columns reversed, and `looks_swapped` is set.
7. `Ok(BankRead { rows: out, skipped, balance_breaks: breaks, has_balance, looks_swapped })` — field names that match the variable names can be written once (`skipped`, `has_balance`).

**To change it safely:**
- Tests `swapped_bank_columns_detected` and `preset_amount_with_drcr_and_mdy` cover this. `frozen_bank_set` (in `mod props`) reads 1,000 rows and expects no balance breaks.

### prototype/src/parse.rs: Doc and REG_FIELDS (lines 458–510)

**Purpose:** `// one record type for every sales or purchase document, and the header words of a register`

**Flow:**
```text
 sales/purchase register row ─┐
 GSTR-2B JSON invoice ────────┼──► Doc { party, doc_no, doc_date, doc_type, taxable, igst, cgst, sgst, cess, total, ... }
 GSTR-1 JSON invoice ─────────┘
 REG_FIELDS (field, synonyms, required) ──► find_header ──► columns of the register
```

**Code (verbatim, lines 458–510 of prototype/src/parse.rs):**

```rust
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Doc {
    pub src_row: usize,
    pub gstin: String,
    pub party: String,
    pub doc_no: String,
    pub doc_date: String,
    pub doc_type: String, // INV, CRN, DBN
    pub pos: String,
    pub rate: String,
    pub taxable: Paise,
    pub igst: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub cess: Paise,
    pub total: Paise,
    pub rcm: bool,
    pub itc_avl: bool,
    pub ledger: String,
    /// GSTR-1 section (b2b, b2cl, b2cs, exp, cdnr, cdnur, at, atadj, hsn, docs, or an amendment)
    pub sec: String,
    pub hsn: String,
    pub qty: f64,
    pub uqc: String,
    /// GSTR-2B return period (MMYYYY) of a portal document
    pub period: String,
    /// original document number of an amendment
    pub orig: String,
    pub note: String,
    /// per-rate lines as JSON: [[hsn, rate, taxable, igst, cgst, sgst, cess, qty, uqc], ...]
    pub lines: String,
}

pub const REG_FIELDS: &[(&str, &[&str], bool)] = &[
    ("gstin", &["gstin", "gstinuin", "gstinofsupplier", "suppliergstin", "customergstin", "partygstin", "ctin", "gstno"], false),
    ("party", &["partyname", "party", "suppliername", "customername", "name", "tradename", "legalname", "ledgername", "nameofsupplier"], true),
    ("doc_no", &["invoiceno", "invoicenumber", "billno", "docno", "documentnumber", "voucherno", "inum", "invno", "documentno", "billnumber"], true),
    ("doc_date", &["invoicedate", "billdate", "docdate", "documentdate", "date", "voucherdate", "invdate"], true),
    ("doc_type", &["doctype", "documenttype", "type", "vouchertype", "notetype"], false),
    ("pos", &["placeofsupply", "pos", "statecode"], false),
    ("rate", &["rate", "gstrate", "taxrate", "rateofgst"], false),
    ("taxable", &["taxablevalue", "taxable", "taxablevaluers", "assessablevalue", "txval", "taxableamount", "netamount"], true),
    ("igst", &["igst", "integratedtax", "igstamount", "iamt", "integratedtaxrs"], false),
    ("cgst", &["cgst", "centraltax", "cgstamount", "camt", "centraltaxrs"], false),
    ("sgst", &["sgst", "statetax", "sgstamount", "sgstutgst", "samt", "stateuttax", "statetaxrs"], false),
    ("cess", &["cess", "cessamount", "csamt"], false),
    ("total", &["invoicevalue", "total", "grossamount", "invoiceamount", "billamount", "totalamount", "val", "grosstotal"], false),
    ("ledger", &["ledger", "salesledger", "purchaseledger", "accountledger"], false),
    ("rcm", &["reversecharge", "rcm", "rchrg"], false),
    ("hsn", &["hsn", "hsncode", "hsnsac", "sac", "hsnsc", "hsnsaccode"], false),
    ("qty", &["qty", "quantity"], false),
    ("uqc", &["uqc", "unit", "uom"], false),
];
```

**How it works, part by part:**
1. `#[derive(Debug, Clone, Default, serde::Serialize)]` — with `Default`, every field starts empty or zero. That is what lets later code write `..Default::default()` and name only the fields it knows.
2. `pub doc_type: String, // INV, CRN, DBN` — a `//` comment on the same line. The three types are invoice, credit note, debit note. The portal readers add `SUM` for summary rows.
3. `pub rcm: bool, pub itc_avl: bool` — true/false flags: reverse charge, and whether input credit is available.
4. `pub sec: String` — the GSTR-1 section (`b2b`, `b2cs`, …). For books-register rows it is empty.
5. `pub lines: String` — rate-wise lines kept as JSON text so one `Doc` can carry several rates. The `///` comment above it lists the nine items in each line.
6. `pub qty: f64` — quantity is the only floating-point value in the record, because it is not money.
7. `REG_FIELDS` — same shape as `BANK_FIELDS`. Required fields: party, document number, date, taxable value. Synonyms include Tally and portal names such as `inum`, `txval`, `ctin`.

**To change it safely:**
- Adding a field to `Doc` is safe because of `Default`, but the database table `doc` and the JSON sent to the screen must be extended too.

### prototype/src/parse.rs: read_register (lines 512–573)

**Purpose:** `// read a sales or purchase register file into documents, reporting every row that cannot be read`

**Flow:**
```text
 file ──► read_table ──► find_header(REG_FIELDS) ──► none? error
   for each row: blank? skip
      date unreadable ──► skipped note
      invoice number blank ──► skipped note
      taxable not a number ──► skipped note
      document type text ──► CRN / DBN / INV
      build Doc (amounts forced positive; total = sum of parts if blank)
   ──► merge_rate_lines ──► (documents, skipped notes)
```

**Code (verbatim, lines 512–573 of prototype/src/parse.rs):**

```rust
pub fn read_register(name: &str, bytes: &[u8]) -> Result<(Vec<Doc>, Vec<String>), String> {
    let rows = read_table(name, bytes)?;
    let (hi, map) = find_header(&rows, REG_FIELDS).ok_or("No header row with party, invoice number, date and taxable value was found in the first 40 rows")?;
    let get = |r: &Vec<String>, f: &str| map.get(f).and_then(|i| r.get(*i)).cloned().unwrap_or_default();
    let mut out = vec![];
    let mut skipped = vec![];
    for (i, r) in rows.iter().enumerate().skip(hi + 1) {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let no = get(r, "doc_no");
        let Some(dt) = date(&get(r, "doc_date")) else {
            skipped.push(format!("row {}: date '{}' not read", i + 1, get(r, "doc_date")));
            continue;
        };
        if no.trim().is_empty() {
            skipped.push(format!("row {}: no invoice number", i + 1));
            continue;
        }
        let Some(taxable) = amt(&get(r, "taxable")) else {
            skipped.push(format!("row {}: taxable value not read", i + 1));
            continue;
        };
        let t = get(r, "doc_type").to_uppercase();
        let doc_type = if t.contains("CREDIT") || t == "C" || t == "CRN" || t == "CN" {
            "CRN"
        } else if t.contains("DEBIT") || t == "D" || t == "DBN" || t == "DN" {
            "DBN"
        } else {
            "INV"
        };
        let mut d = Doc {
            src_row: i + 1,
            gstin: get(r, "gstin").trim().to_uppercase(),
            party: get(r, "party").trim().to_string(),
            doc_no: no.trim().to_string(),
            doc_date: dt,
            doc_type: doc_type.into(),
            pos: get(r, "pos").trim().chars().take(2).collect(),
            rate: get(r, "rate").trim().trim_end_matches('%').to_string(),
            taxable: taxable.abs(),
            igst: amt(&get(r, "igst")).unwrap_or(0).abs(),
            cgst: amt(&get(r, "cgst")).unwrap_or(0).abs(),
            sgst: amt(&get(r, "sgst")).unwrap_or(0).abs(),
            cess: amt(&get(r, "cess")).unwrap_or(0).abs(),
            total: amt(&get(r, "total")).unwrap_or(0).abs(),
            rcm: matches!(get(r, "rcm").trim().to_uppercase().as_str(), "Y" | "YES" | "TRUE"),
            itc_avl: true,
            ledger: get(r, "ledger").trim().to_string(),
            hsn: get(r, "hsn").trim().to_string(),
            qty: get(r, "qty").trim().replace(',', "").parse().unwrap_or(0.0),
            uqc: get(r, "uqc").trim().to_uppercase(),
            ..Default::default()
        };
        if d.total == 0 {
            d.total = d.taxable + d.igst + d.cgst + d.sgst + d.cess;
        }
        d.lines = line_json(&d);
        out.push(d);
    }
    Ok((merge_rate_lines(out), skipped))
}
```

**How it works, part by part:**
1. `ok_or("No header row ...")?` — if no header row is found the whole function returns that message.
2. `let Some(dt) = date(&get(r, "doc_date")) else { skipped.push(...); continue; };` — the same `let ... else` pattern as in the bank reader. Three checks (date, number, taxable) each add a line to `skipped`.
3. `let t = get(r, "doc_type").to_uppercase(); let doc_type = if t.contains("CREDIT") || t == "C" ... { "CRN" } else if ... { "DBN" } else { "INV" };` — an `if` chain that returns a value. Credit and debit notes are recognised by the usual words or short codes.
4. `let mut d = Doc { src_row: i + 1, gstin: get(r, "gstin").trim().to_uppercase(), ... ..Default::default() };` — a struct literal. `..Default::default()` fills all the fields not named.
5. `pos: get(r, "pos").trim().chars().take(2).collect()` — keeps the first two characters of the place of supply, the state code (`33` from `33-Tamil Nadu`).
6. `rate: ....trim_end_matches('%').to_string()` — `18%` becomes `18`.
7. `taxable: taxable.abs()` and `.abs()` on every tax head — registers sometimes show credit notes as negatives. The sign is stored in `doc_type` instead, so amounts are always positive.
8. `rcm: matches!(... .as_str(), "Y" | "YES" | "TRUE")` — `matches!` gives a true/false from a pattern.
9. `qty: get(r, "qty").trim().replace(',', "").parse().unwrap_or(0.0)` — `parse()` works out the target type (`f64`) from the field.
10. `if d.total == 0 { d.total = d.taxable + d.igst + ... }` — a register without an invoice value column gets the computed total.
11. `d.lines = line_json(&d);` — `&d` lends the document to the function without giving it away.
12. `Ok((merge_rate_lines(out), skipped))` — returns a tuple of two values.

**To change it safely:**
- Add a header synonym in `REG_FIELDS` for a new software's column name. Test `csv_with_title_lines` covers the title-line case.

### prototype/src/parse.rs: line_json and merge_rate_lines (lines 575–623)

**Purpose:** `// join the rate-wise lines of one invoice into one document, but keep true duplicates apart`

**Flow:**
```text
 docs (one per line) ──► key = (GSTIN, party, number, type)
     key seen before AND same date AND new, different rate?
          │yes                                  │no
          ▼                                     ▼
   add amounts into first doc;           push as a new document
   join rates "5+18", HSNs "a+b";        (same number at same rate = possible
   append line JSON                       duplicate, left for check P3)
 finally: if every line repeated the same invoice value and it equals taxable+tax within ₹1 ──► use it once as total
```

**Code (verbatim, lines 575–623 of prototype/src/parse.rs):**

```rust
fn line_json(d: &Doc) -> String {
    serde_json::json!([[d.hsn, d.rate, d.taxable, d.igst, d.cgst, d.sgst, d.cess, d.qty, d.uqc]]).to_string()
}

/// One invoice reported as several lines (one per rate) becomes one document; rates are joined.
fn merge_rate_lines(docs: Vec<Doc>) -> Vec<Doc> {
    let mut out: Vec<Doc> = vec![];
    let mut line_totals: Vec<Vec<Paise>> = vec![];
    let mut idx: std::collections::HashMap<(String, String, String, String), usize> = Default::default();
    for d in docs {
        // Merge only lines of the same invoice written identically and carrying a different rate.
        // Same number at the same rate is a possible duplicate entry: keep both so P3 flags it.
        let k = (d.gstin.clone(), d.party.to_uppercase(), d.doc_no.trim().to_uppercase(), d.doc_type.clone());
        if let Some(&i) = idx.get(&k) {
            let o = &mut out[i];
            if o.doc_date == d.doc_date && !d.rate.is_empty() && !o.rate.split('+').any(|r| r == d.rate) {
                line_totals[i].push(d.total);
                o.taxable += d.taxable;
                o.igst += d.igst;
                o.cgst += d.cgst;
                o.sgst += d.sgst;
                o.cess += d.cess;
                o.total += d.total;
                o.qty += d.qty;
                let mut l: Vec<Value> = serde_json::from_str(&o.lines).unwrap_or_default();
                l.extend(serde_json::from_str::<Vec<Value>>(&d.lines).unwrap_or_default());
                o.lines = Value::Array(l).to_string();
                if !d.hsn.is_empty() && !o.hsn.split('+').any(|h| h == d.hsn) {
                    o.hsn = if o.hsn.is_empty() { d.hsn.clone() } else { format!("{}+{}", o.hsn, d.hsn) };
                }
                if !d.rate.is_empty() && !o.rate.split('+').any(|r| r == d.rate) {
                    o.rate = if o.rate.is_empty() { d.rate } else { format!("{}+{}", o.rate, d.rate) };
                }
                continue;
            }
        }
        idx.insert(k, out.len());
        line_totals.push(vec![d.total]);
        out.push(d);
    }
    // Registers often repeat the invoice value on every rate line: use it once when that fits.
    for (o, lt) in out.iter_mut().zip(line_totals.iter()) {
        let computed = o.taxable + o.igst + o.cgst + o.sgst + o.cess;
        if lt.len() > 1 && lt.iter().all(|t| *t == lt[0]) && (lt[0] - computed).abs() <= 100 {
            o.total = lt[0];
        }
    }
    out
}
```

**How it works, part by part:**
1. `serde_json::json!([[d.hsn, d.rate, d.taxable, ...]]).to_string()` — the `json!` macro builds JSON from Rust values. The double brackets make a list holding one line (a list of nine items).
2. `docs: Vec<Doc>` — the function takes ownership of the list (no `&`), so it may move documents into the result.
3. `let mut idx: HashMap<(String, String, String, String), usize> = Default::default();` — a lookup table whose key is a four-part tuple. The value is the position in `out`.
4. `let k = (d.gstin.clone(), d.party.to_uppercase(), ...)` — `.clone()` makes a copy because `d` is used again later.
5. `if let Some(&i) = idx.get(&k)` — look up the key; `&i` copies out the stored index.
6. `let o = &mut out[i];` — a changeable borrow of the first document of that invoice.
7. `o.doc_date == d.doc_date && !d.rate.is_empty() && !o.rate.split('+').any(|r| r == d.rate)` — merge only when the date is equal and the rate is new. The comment above the key explains the reason: the same number at the same rate may be a duplicate entry, and P3 should flag it.
8. `o.taxable += d.taxable; ...` — `+=` adds in place. Quantity and all tax heads are added.
9. `let mut l: Vec<Value> = serde_json::from_str(&o.lines).unwrap_or_default(); l.extend(...)` — reads the stored line JSON back into a list, appends the new line, and writes it back with `Value::Array(l).to_string()`.
10. `continue;` — skips the code that pushes a new document.
11. `idx.insert(k, out.len()); line_totals.push(vec![d.total]); out.push(d);` — a first-seen invoice. Order matters: the index is recorded before `d` moves into `out`.
12. Final loop `for (o, lt) in out.iter_mut().zip(line_totals.iter())` — `zip` pairs each document with the list of totals seen. Registers often repeat the invoice value on every rate line. If all repeats are equal and within 100 paise of taxable + tax, the repeated value is the invoice total, not a sum.

**To change it safely:**
- This changes what `recon.rs` sees: one document per invoice. Test `csv_with_title_lines` does not cover merging; check a two-rate register by hand after any edit.

### prototype/src/parse.rs: unwrap_env and detect_json (lines 627–661)

**Purpose:** `// strip the portal wrapper and decide whether a JSON file is GSTR-1 or GSTR-2B`

**Flow:**
```text
 JSON ──► step into "data" then "docdata" if they are objects ──► root
 root.b2b[0].inv[0] has "idt" ──► gstr1      has "dt" ──► gstr2b
 else any of b2cs b2cl exp hsn doc_issue at txpd cdnur b2ba b2csa, or cdnr notes with "nt" ──► gstr1
 else root has cdnr ──► gstr2b
 else None
```

**Code (verbatim, lines 627–661 of prototype/src/parse.rs):**

```rust
fn unwrap_env(v: &Value) -> &Value {
    let mut cur = v;
    for k in ["data", "docdata"] {
        if let Some(x) = cur.get(k) {
            if x.is_object() {
                cur = x;
            }
        }
    }
    cur
}

pub fn detect_json(v: &Value) -> Option<&'static str> {
    let root = unwrap_env(v);
    let b2b = root.get("b2b").and_then(|x| x.as_array());
    if let Some(arr) = b2b {
        if let Some(first) = arr.first() {
            if let Some(inv) = first.get("inv").and_then(|x| x.as_array()).and_then(|a| a.first()) {
                if inv.get("idt").is_some() {
                    return Some("gstr1");
                }
                if inv.get("dt").is_some() {
                    return Some("gstr2b");
                }
            }
        }
    }
    if ["b2cs", "b2cl", "exp", "hsn", "doc_issue", "at", "txpd", "cdnur", "b2ba", "b2csa"].iter().any(|k| root.get(*k).is_some()) || root.get("cdnr").and_then(|x| x.as_array()).map(|a| a.first().and_then(|c| c.get("nt")).is_some()).unwrap_or(false) {
        return Some("gstr1");
    }
    if root.get("cdnr").is_some() {
        return Some("gstr2b");
    }
    None
}
```

**How it works, part by part:**
1. `fn unwrap_env(v: &Value) -> &Value` — returns a borrow of part of the input. Rust links the lifetimes automatically here because there is only one input.
2. `for k in ["data", "docdata"] { if let Some(x) = cur.get(k) { if x.is_object() { cur = x; } } }` — the portal wraps the real content in `data`, sometimes twice. The loop steps inside while the next level is an object.
3. `Option<&'static str>` — returns `Some("gstr1")`, `Some("gstr2b")` or `None`. `'static` marks fixed text.
4. `.and_then(|x| x.as_array())` — `and_then` chains steps that may each fail. If a key is missing or is not a list, the chain ends in `None`.
5. The key difference: a GSTR-1 invoice has `idt` (invoice date), while a GSTR-2B invoice has `dt`.
6. `["b2cs", "b2cl", ...].iter().any(|k| root.get(*k).is_some())` — if any of these GSTR-1-only sections exist, it is GSTR-1.
7. Credit/debit note lists are called `cdnr` in both returns. GSTR-1 notes carry `nt` inside the first element, so that is tested separately.

**To change it safely:**
- The import screen calls `detect_json` to choose the reader. Keep the checks in this order: invoice-level evidence first, then section names.

### prototype/src/parse.rs: sum_items, rates, read_gstr2b (lines 663–731)

**Purpose:** `// turn GSTR-2B B2B invoices and credit/debit notes into documents, keeping ITC-not-available ones flagged`

**Flow:**
```text
 GSTR-2B JSON ──► for sections b2b (inv) and cdnr (nt)
      for each supplier (ctin, trade name) ──► for each document
          date, number, type (C/D for notes)
          taxable = sum of item txval; igst, cgst, sgst, cess likewise
          itc_avl = false when itcavl = "N";  rcm = true when rev = "Y"
          all-zero document? ──► note "zero value, skipped"
          else push Doc (with the return period)
```

**Code (verbatim, lines 663–731 of prototype/src/parse.rs):**

```rust
fn sum_items(inv: &Value, key_inv: &str, key_item: &str) -> Paise {
    if inv.get(key_inv).is_some() {
        return amt_json(inv.get(key_inv));
    }
    inv.get("items")
        .or_else(|| inv.get("itms"))
        .and_then(|a| a.as_array())
        .map(|a| a.iter().map(|it| amt_json(it.get("itm_det").unwrap_or(it).get(key_item))).sum())
        .unwrap_or(0)
}

fn rates(inv: &Value) -> String {
    let mut v: Vec<String> = inv
        .get("items")
        .or_else(|| inv.get("itms"))
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|it| it.get("itm_det").unwrap_or(it).get("rt").map(|r| r.to_string())).collect())
        .unwrap_or_default();
    v.sort();
    v.dedup();
    v.join("+")
}

/// GSTR-2B: B2B invoices and CDNR notes. Records with ITC not available are kept but flagged.
pub fn read_gstr2b(v: &Value) -> (Vec<Doc>, Vec<String>, String) {
    let root = unwrap_env(v);
    let period = v.get("data").and_then(|d| d.get("rtnprd")).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut out = vec![];
    let mut notes = vec![];
    for (sec, list_key, no_key) in [("b2b", "inv", "inum"), ("cdnr", "nt", "ntnum")] {
        for sup in root.get(sec).and_then(|x| x.as_array()).cloned().unwrap_or_default() {
            let ctin = sup.get("ctin").and_then(|x| x.as_str()).unwrap_or("").to_uppercase();
            let name = sup.get("trdnm").and_then(|x| x.as_str()).unwrap_or("").to_string();
            for d in sup.get(list_key).and_then(|x| x.as_array()).cloned().unwrap_or_default() {
                let dt = d.get("dt").and_then(|x| x.as_str()).and_then(date).unwrap_or_default();
                let no = d.get(no_key).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let typ = d.get("typ").and_then(|x| x.as_str()).unwrap_or("");
                let doc_type = if sec == "cdnr" { if typ == "D" { "DBN" } else { "CRN" } } else { "INV" };
                let taxable = sum_items(&d, "txval", "txval");
                let doc = Doc {
                    src_row: out.len() + 1,
                    gstin: ctin.clone(),
                    party: name.clone(),
                    doc_no: no,
                    doc_date: dt,
                    doc_type: doc_type.into(),
                    pos: d.get("pos").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    rate: rates(&d),
                    taxable,
                    igst: sum_items(&d, "igst", "igst"),
                    cgst: sum_items(&d, "cgst", "cgst"),
                    sgst: sum_items(&d, "sgst", "sgst"),
                    cess: sum_items(&d, "cess", "cess"),
                    total: amt_json(d.get("val")),
                    rcm: d.get("rev").and_then(|x| x.as_str()) == Some("Y"),
                    itc_avl: d.get("itcavl").and_then(|x| x.as_str()) != Some("N"),
                    period: period.clone(),
                    ..Default::default()
                };
                if doc.taxable == 0 && doc.total == 0 {
                    notes.push(format!("{} {}: zero value, skipped", ctin, doc.doc_no));
                    continue;
                }
                out.push(doc);
            }
        }
    }
    (out, notes, period)
}
```

**How it works, part by part:**
1. `sum_items(inv, key_inv, key_item)` — some portal documents carry a tax figure at invoice level, others only inside `items`. The function uses the invoice-level figure if it exists, else adds the figure from each item.
2. `inv.get("items").or_else(|| inv.get("itms"))` — two spellings of the same list. `or_else` tries the second only if the first is `None`.
3. `.map(|a| a.iter().map(|it| amt_json(it.get("itm_det").unwrap_or(it).get(key_item))).sum())` — for each item, use the `itm_det` sub-object if there is one, otherwise the item itself, and add the paise with `.sum()`.
4. `rates(inv)` — collects each item's `rt`, sorts, removes repeats (`dedup`) and joins with `+`, e.g. `5+18`.
5. `for (sec, list_key, no_key) in [("b2b", "inv", "inum"), ("cdnr", "nt", "ntnum")]` — a loop over a small array of tuples; one body handles both kinds.
6. `root.get(sec).and_then(|x| x.as_array()).cloned().unwrap_or_default()` — a list of suppliers, or an empty list. `.cloned()` copies the list so the loop owns it.
7. `let doc_type = if sec == "cdnr" { if typ == "D" { "DBN" } else { "CRN" } } else { "INV" };` — a nested `if` that gives a value.
8. `Doc { src_row: out.len() + 1, ..., period: period.clone(), ..Default::default() }` — builds the document. `itc_avl: d.get("itcavl").and_then(|x| x.as_str()) != Some("N")` is true unless the portal says `N`.
9. `if doc.taxable == 0 && doc.total == 0 { notes.push(...); continue; }` — zero-value documents are reported, not imported.
10. Returns a three-part tuple `(out, notes, period)` — the period is read from `data.rtnprd` as `MMYYYY`.

**To change it safely:**
- `r12` in `gst.rs` reads `itc_avl` and `rcm` of these documents. Do not change their meaning.

### prototype/src/parse.rs: js, arr, item_lines, g1_doc (lines 734–787)

**Purpose:** `// small JSON getters, and the conversion of one GSTR-1 invoice or note into a Doc`

**Flow:**
```text
 portal item list ──► per item: rate, taxable (larger of txval and ad_amt), iamt, camt, samt, csamt
                      ──► JSON text in the register's line format
 GSTR-1 document ──► number (inum / nt_num / ntnum), date (idt / nt_dt / ntdt),
                     type (note? D→DBN else CRN; invoice → INV), place of supply,
                     tax totals, section, original number of an amendment, lines
```

**Code (verbatim, lines 734–787 of prototype/src/parse.rs):**

```rust
fn js<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}
fn arr(v: &Value, k: &str) -> Vec<Value> {
    v.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default()
}

/// Per-item lines of a portal invoice in the register's line format.
fn item_lines(d: &Value) -> String {
    let lines: Vec<Value> = d
        .get("itms")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .map(|it| {
                    let x = it.get("itm_det").unwrap_or(it);
                    let r = x.get("rt").map(|r| r.to_string()).unwrap_or_default();
                    serde_json::json!(["", r, amt_json(x.get("txval")).max(amt_json(x.get("ad_amt"))), amt_json(x.get("iamt")), amt_json(x.get("camt")), amt_json(x.get("samt")), amt_json(x.get("csamt")), 0.0, ""])
                })
                .collect()
        })
        .unwrap_or_default();
    Value::Array(lines).to_string()
}

/// One portal document (invoice or note) from a GSTR-1 section.
fn g1_doc(sec: &str, ctin: &str, pos: &str, d: &Value) -> Doc {
    let note = sec.starts_with("cdn");
    let ntty = js(d, "ntty");
    let ntty = if ntty.is_empty() { js(d, "typ") } else { ntty };
    let no = [js(d, "inum"), js(d, "nt_num"), js(d, "ntnum")].into_iter().find(|x| !x.is_empty()).unwrap_or("").to_string();
    let dt = [js(d, "idt"), js(d, "nt_dt"), js(d, "ntdt")].into_iter().find(|x| !x.is_empty()).and_then(date).unwrap_or_default();
    let p = if js(d, "pos").is_empty() { pos.to_string() } else { js(d, "pos").to_string() };
    Doc {
        gstin: ctin.to_uppercase(),
        doc_no: no,
        doc_date: dt,
        doc_type: if note { if ntty == "D" { "DBN" } else { "CRN" } } else { "INV" }.into(),
        pos: p,
        rate: rates(d),
        taxable: sum_items(d, "_none", "txval"),
        igst: sum_items(d, "_none", "iamt"),
        cgst: sum_items(d, "_none", "camt"),
        sgst: sum_items(d, "_none", "samt"),
        cess: sum_items(d, "_none", "csamt"),
        total: amt_json(d.get("val")),
        rcm: js(d, "rchrg") == "Y",
        itc_avl: true,
        sec: sec.into(),
        orig: [js(d, "oinum"), js(d, "ont_num"), js(d, "ontnum")].into_iter().find(|x| !x.is_empty()).unwrap_or("").to_string(),
        lines: item_lines(d),
        ..Default::default()
    }
}
```

**How it works, part by part:**
1. `fn js<'a>(v: &'a Value, k: &str) -> &'a str` — returns the text under key `k`, or an empty string. `'a` is a lifetime name. It says the returned text lives as long as `v` does. You do not need to write these often; the compiler asks for them when two borrowed inputs could confuse it.
2. `fn arr(v, k) -> Vec<Value>` — the list under key `k`, copied, or empty.
3. `item_lines` — `d.get("itms")` is the item list. For each item it builds a nine-element JSON list with `serde_json::json!([...])`. `amt_json(x.get("txval")).max(amt_json(x.get("ad_amt")))` takes the larger of taxable value and advance amount, because advances use `ad_amt`.
4. `let note = sec.starts_with("cdn");` — sections `cdnr`, `cdnur` and their amendments start with `cdn`.
5. `[js(d, "inum"), js(d, "nt_num"), js(d, "ntnum")].into_iter().find(|x| !x.is_empty()).unwrap_or("")` — the portal uses different key names in different sections. This takes the first non-empty one. The same pattern finds the date and the original number.
6. `if js(d, "pos").is_empty() { pos.to_string() } else { js(d, "pos").to_string() }` — the invoice's own place of supply, or the one passed from the group (B2CL groups by place of supply).
7. `taxable: sum_items(d, "_none", "txval")` — `"_none"` is a key that never exists, so the sum always comes from the items.
8. `doc_type: if note { if ntty == "D" { "DBN" } else { "CRN" } } else { "INV" }.into()` — `.into()` after the `if` expression converts the chosen text into a `String`.
9. `orig:` holds the original document number of an amendment, so `R11` can list amendments.

**To change it safely:**
- `read_gstr1` calls `g1_doc` for five invoice-type sections. A new section goes through the same function.

### prototype/src/parse.rs: read_gstr1, part 1: invoice sections (lines 790–825)

**Purpose:** `// read the GSTR-1 sections that hold documents: B2B, B2CL, EXP and credit/debit notes, with amendments`

**Flow:**
```text
 GSTR-1 JSON ──► b2b b2ba cdnr cdnra   (supplier ► invoices/notes)  ──► g1_doc
             ──► b2cl b2cla            (place of supply ► invoices)
             ──► exp expa              (place of supply "96", note = export type)
             ──► cdnur cdnura          (note = type)
```

**Code (verbatim, lines 790–825 of prototype/src/parse.rs):**

```rust
/// invoice sections can be posted; summaries (b2cs, at, atadj, hsn, docs) and amendments are kept for the working papers.
pub fn read_gstr1(v: &Value) -> (Vec<Doc>, Vec<String>) {
    let root = unwrap_env(v);
    let mut out: Vec<Doc> = vec![];
    let mut notes = vec![];
    for sec in ["b2b", "b2ba", "cdnr", "cdnra"] {
        let lk = if sec.starts_with("b2b") { "inv" } else { "nt" };
        for sup in arr(root, sec) {
            for d in arr(&sup, lk) {
                out.push(g1_doc(sec, js(&sup, "ctin"), "", &d));
            }
        }
    }
    for sec in ["b2cl", "b2cla"] {
        for g in arr(root, sec) {
            for d in arr(&g, "inv") {
                out.push(g1_doc(sec, "", js(&g, "pos"), &d));
            }
        }
    }
    for sec in ["exp", "expa"] {
        for g in arr(root, sec) {
            for d in arr(&g, "inv") {
                let mut x = g1_doc(sec, "", "96", &d);
                x.note = js(&g, "exp_typ").to_string();
                out.push(x);
            }
        }
    }
    for sec in ["cdnur", "cdnura"] {
        for d in arr(root, sec) {
            let mut x = g1_doc(sec, "", "", &d);
            x.note = js(&d, "typ").to_string();
            out.push(x);
        }
    }
```

**How it works, part by part:**
1. The `///` doc comment states the rule: invoice sections can be posted; summaries and amendments are kept for working papers.
2. `let mut out: Vec<Doc> = vec![];` — `vec![]` makes an empty list. `mut` is needed because it changes.
3. `for sec in ["b2b", "b2ba", "cdnr", "cdnra"]` — the `a` suffix marks an amendment section. They are read by the same code.
4. `let lk = if sec.starts_with("b2b") { "inv" } else { "nt" };` — the inner list is called `inv` for invoices and `nt` for notes.
5. Nested `for sup in arr(root, sec) { for d in arr(&sup, lk) { out.push(g1_doc(sec, js(&sup, "ctin"), "", &d)); } }` — suppliers, then documents.
6. B2CL has no GSTIN, so `""` is passed for it; the place of supply of the group is passed instead. Export passes `"96"`, the code for "outside India".
7. `let mut x = g1_doc(...); x.note = js(&g, "exp_typ").to_string(); out.push(x);` — `x` is changed after it is built; the note records the export type (`WPAY`/`WOPAY`).

### prototype/src/parse.rs: read_gstr1, part 2: summary sections (lines 826–860)

**Purpose:** `// read the summary sections: B2C small and advances received or adjusted`

**Flow:**
```text
 b2cs b2csa ──► one SUM row per place of supply and rate
 at (advances) and atadj (adjusted, key "txpd") ──► per item: SUM row with amount = ad_amt
```

**Code (verbatim, lines 826–860 of prototype/src/parse.rs):**

```rust
    for sec in ["b2cs", "b2csa"] {
        for d in arr(root, sec) {
            out.push(Doc {
                pos: js(&d, "pos").into(),
                rate: d.get("rt").map(|r| r.to_string()).unwrap_or_default(),
                taxable: amt_json(d.get("txval")),
                igst: amt_json(d.get("iamt")),
                cgst: amt_json(d.get("camt")),
                sgst: amt_json(d.get("samt")),
                cess: amt_json(d.get("csamt")),
                doc_type: "SUM".into(),
                sec: sec.into(),
                note: js(&d, "sply_ty").into(),
                ..Default::default()
            });
        }
    }
    for (sec, key) in [("at", "at"), ("atadj", "txpd")] {
        for g in arr(root, key) {
            for it in arr(&g, "itms") {
                out.push(Doc {
                    pos: js(&g, "pos").into(),
                    rate: it.get("rt").map(|r| r.to_string()).unwrap_or_default(),
                    taxable: amt_json(it.get("ad_amt")),
                    igst: amt_json(it.get("iamt")),
                    cgst: amt_json(it.get("camt")),
                    sgst: amt_json(it.get("samt")),
                    cess: amt_json(it.get("csamt")),
                    doc_type: "SUM".into(),
                    sec: sec.into(),
                    ..Default::default()
                });
            }
        }
    }
```

**How it works, part by part:**
1. `Doc { pos: js(&d, "pos").into(), rate: d.get("rt").map(|r| r.to_string()).unwrap_or_default(), taxable: amt_json(d.get("txval")), ... doc_type: "SUM".into(), sec: sec.into(), note: js(&d, "sply_ty").into(), ..Default::default() }` — summary rows have no invoice number, so they are marked `SUM`. `.into()` converts `&str` to `String`.
2. `for (sec, key) in [("at", "at"), ("atadj", "txpd")]` — the section name used in the books and the key used in the portal JSON differ for adjusted advances, so both are listed.
3. `taxable: amt_json(it.get("ad_amt"))` — in advance rows the taxable amount is called `ad_amt`.
4. These rows are not posted to Tally. `R12` uses `atadj` rows with a negative sign in the GSTR-1 side of the tie.

### prototype/src/parse.rs: read_gstr1, part 3: HSN, document series and tidy-up (lines 861–907)

**Purpose:** `// read the HSN summary and documents-issued table, drop empty rows, number the rows, and report section counts`

**Flow:**
```text
 hsn { data | hsn_b2b | hsn_b2c } ──► SUM rows (hsn, uqc, qty, rate, amounts, note = part)
 doc_issue.doc_det[].docs[] ──► SUM rows (from, to, count, cancelled)
 drop rows with no value (except docs and hsn) ──► number src_row 1.. ──► count per section ──► note text
```

**Code (verbatim, lines 861–907 of prototype/src/parse.rs):**

```rust
    if let Some(h) = root.get("hsn") {
        for (part, key) in [("", "data"), ("B2B", "hsn_b2b"), ("B2C", "hsn_b2c")] {
            for it in arr(h, key) {
                out.push(Doc {
                    hsn: js(&it, "hsn_sc").into(),
                    uqc: js(&it, "uqc").into(),
                    qty: it.get("qty").and_then(|q| q.as_f64()).unwrap_or(0.0),
                    rate: it.get("rt").map(|r| r.to_string()).unwrap_or_default(),
                    taxable: amt_json(it.get("txval")),
                    igst: amt_json(it.get("iamt")),
                    cgst: amt_json(it.get("camt")),
                    sgst: amt_json(it.get("samt")),
                    cess: amt_json(it.get("csamt")),
                    doc_type: "SUM".into(),
                    sec: "hsn".into(),
                    note: part.into(),
                    ..Default::default()
                });
            }
        }
    }
    if let Some(di) = root.get("doc_issue") {
        for g in arr(di, "doc_det") {
            for it in arr(&g, "docs") {
                out.push(Doc {
                    doc_no: js(&it, "from").into(),
                    orig: js(&it, "to").into(),
                    qty: it.get("totnum").and_then(|q| q.as_f64()).unwrap_or(0.0),
                    doc_type: "SUM".into(),
                    sec: "docs".into(),
                    note: format!("nature {}; cancelled {}", g.get("doc_num").map(|x| x.to_string()).unwrap_or_default(), it.get("cancel").map(|x| x.to_string()).unwrap_or_default()),
                    ..Default::default()
                });
            }
        }
    }
    out.retain(|d| !(d.taxable == 0 && d.total == 0 && d.sec != "docs" && d.sec != "hsn"));
    for (i, d) in out.iter_mut().enumerate() {
        d.src_row = i + 1;
    }
    let mut by: std::collections::BTreeMap<&str, usize> = Default::default();
    for d in &out {
        *by.entry(d.sec.as_str()).or_default() += 1;
    }
    notes.push(format!("Sections read: {}", by.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")));
    (out, notes)
}
```

**How it works, part by part:**
1. `if let Some(h) = root.get("hsn") { ... }` — run the block only if the key exists. `for (part, key) in [("", "data"), ("B2B", "hsn_b2b"), ("B2C", "hsn_b2c")]` — the portal has used three layouts for the HSN list.
2. `it.get("qty").and_then(|q| q.as_f64()).unwrap_or(0.0)` — quantity as a decimal number.
3. `out.retain(|d| !(d.taxable == 0 && d.total == 0 && d.sec != "docs" && d.sec != "hsn"));` — `retain` keeps only the rows for which the closure is true. Empty rows go, but the document and HSN rows stay because they carry no money.
4. `for (i, d) in out.iter_mut().enumerate() { d.src_row = i + 1; }` — `iter_mut` gives changeable access to each row.
5. `let mut by: BTreeMap<&str, usize> = Default::default(); *by.entry(d.sec.as_str()).or_default() += 1;` — counts documents per section. `entry(...).or_default()` creates a zero counter the first time; `*` reaches the number to add 1.
6. `by.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")` — turns the counts into text such as `b2b 12, hsn 4`. `Vec<_>` lets the compiler fill in the element type.
7. The function returns `(out, notes)`. The note is shown on the import result.

**To change it safely:**
- `gst.rs` (R11 and R12) reads these `sec` values by name (`atadj`, `hsn`, `docs`, `b2cs`). Do not rename a section string.

### prototype/src/parse.rs: tests and property tests (lines 909–1010)

**Purpose:** `// executable examples of what the readers must do, plus random-input checks and a frozen 1,000-row set`

**Flow:**
```text
 cargo test ──► each #[test] fn runs ──► assert_eq!(actual, expected) ──► pass / fail
 proptest ──► many random inputs ──► property must hold for all (round trip, never panics)
 frozen_bank_set ──► read bank_1000.csv ──► row count, balance breaks, classifier counts must not drift
```

**Code (verbatim, lines 909–1010 of prototype/src/parse.rs):**

```rust
#[cfg(test)]
mod tests {
    #[test]
    fn preset_amount_with_drcr_and_mdy() {
        let t = "Statement of account\nTxn Dt,Remarks,Amt,Type,Bal\n04/02/2026,NEFT MANNAR,1000.00,CR,5000.00\n04/03/2026,CHQ 101 RENT,400.00,DR,4600.00\n";
        let p = super::Preset { name: "Test Bank".into(), date: "Txn Dt".into(), narr: "Remarks".into(), amount: "Amt".into(), drcr: "Type".into(), balance: "Bal".into(), date_order: "mdy".into(), ..Default::default() };
        p.check().unwrap();
        let r = super::read_bank_with("s.csv", t.as_bytes(), false, Some(&p)).unwrap();
        assert_eq!(r.rows.len(), 2);
        assert_eq!(r.rows[0].date, "2026-04-02");
        assert_eq!((r.rows[0].credit, r.rows[1].debit), (100000, 40000));
        assert!(r.balance_breaks.is_empty());
        let bad = super::Preset { name: "X".into(), date: "Txn Dt".into(), narr: "Remarks".into(), ..Default::default() };
        assert!(bad.check().is_err());
    }

    use super::*;
    #[test]
    fn amounts() {
        assert_eq!(amt("1,23,456.78"), Some(12345678));
        assert_eq!(amt("(500)"), Some(-50000));
        assert_eq!(amt("500 Cr"), Some(-50000));
        assert_eq!(amt("12.345"), Some(1235));
        assert_eq!(amt("₹ 0.5"), Some(50));
        assert_eq!(amt(""), None);
        assert_eq!(amt("abc"), None);
    }
    #[test]
    fn dates() {
        assert_eq!(date("03-04-2026").as_deref(), Some("2026-04-03"));
        assert_eq!(date("03/04/26").as_deref(), Some("2026-04-03"));
        assert_eq!(date("2026-04-03").as_deref(), Some("2026-04-03"));
        assert_eq!(date("3-Apr-2026").as_deref(), Some("2026-04-03"));
        assert_eq!(date("46115").as_deref(), Some("2026-04-03"));
        assert_eq!(date("31-02-2026"), None);
    }
    #[test]
    fn invoice_keys() {
        assert_eq!(inv_norm("INV/001/25-26"), inv_norm("inv-1/2526"));
        assert_eq!(inv_norm(" ts-0042 "), "TS42");
    }
    #[test]
    fn csv_with_title_lines() {
        let t = "Some Firm - Purchase Register\n\nBill No,Bill Date,Supplier Name,Taxable Value\nA/1,01-04-2026,X Ltd,\"1,000.00\"\n";
        let (d, _) = read_register("p.csv", t.as_bytes()).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].taxable, 100000);
    }
    #[test]
    fn gstin_checksum() {
        assert!(gstin_ok("27AAPFU0939F1ZV"));
        assert!(!gstin_ok("27AAPFU0939F1ZA"));
    }
    #[test]
    fn swapped_bank_columns_detected() {
        // headings say Withdrawal then Deposit, but the figures are the other way round
        let t = "Date,Narration,Withdrawal,Deposit,Balance\n01-04-2026,Open,0,1000,11000\n02-04-2026,NEFT IN,500,0,11500\n03-04-2026,RENT,0,300,11200\n04-04-2026,UPI IN,200,0,11400\n";
        let r = read_bank("b.csv", t.as_bytes(), false).unwrap();
        assert!(r.looks_swapped);
        let r = read_bank("b.csv", t.as_bytes(), true).unwrap();
        assert!(!r.looks_swapped && r.balance_breaks.is_empty());
        assert_eq!(r.rows[1].credit, 50000);
    }
    #[test]
    fn pan_of_non_ascii_does_not_panic() {
        assert_eq!(pan_of("A\u{c0}AAAAAAAAAAAA"), "");
        assert_eq!(pan_of("27AAPFU0939F1ZV"), "AAPFU0939F");
    }
}

#[cfg(test)]
mod props {
    use super::*;
    use proptest::prelude::*;
    proptest! {
        /// Any amount written with Indian grouping reads back to the same paise.
        #[test]
        fn amount_round_trip(p in -1_000_000_000_000i64..1_000_000_000_000) {
            let s = crate::money(p);
            prop_assert_eq!(amt(&s), Some(p));
        }
        #[test]
        fn date_never_panics(s in "\\PC{0,24}") { let _ = date(&s); }
        #[test]
        fn gstin_never_panics(s in "\\PC{0,20}") { let _ = gstin_ok(&s); let _ = pan_of(&s); }
    }

    /// Frozen 1,000-row statement (tools/gen_bank_1000.py): reading and classification must not drift.
    #[test]
    fn frozen_bank_set() {
        let b = include_bytes!("../tests/data/bank_1000.csv");
        let r = read_bank("bank_1000.csv", b, false).unwrap();
        assert_eq!(r.rows.len(), 1000);
        assert!(r.balance_breaks.is_empty(), "{:?}", &r.balance_breaks[..r.balance_breaks.len().min(5)]);
        assert!(!r.looks_swapped);
        let lib = r.rows.iter().filter(|x| crate::classify::resolve(&x.narr, x.debit > 0, &[], &[], &[], true).basis == "Library").count();
        let flagged = r.rows.iter().filter(|x| { let (m, _) = crate::bankx::mode_utr(&x.narr, &x.reference); !crate::bankx::flags(&x.date, &x.narr, x.debit, x.credit, &m).is_empty() }).count();
        assert_eq!((lib, flagged), (FROZEN_LIB, FROZEN_FLAGGED), "classifier or flags changed on the frozen set");
    }
    const FROZEN_LIB: usize = 631;
    const FROZEN_FLAGGED: usize = 282;
}
```

**How it works, part by part:**
1. `#[cfg(test)] mod tests { ... }` — this module is built only when running `cargo test`. It is not in the exe. `use super::*;` brings in everything from the file above.
2. `preset_amount_with_drcr_and_mdy` — a three-line CSV with a title line, month-first dates and an amount plus Dr/Cr column. It expects two rows, date `2026-04-02` (`04/02/2026` read month-first is 2 April), a credit of 100000 paise and a debit of 40000, and no balance breaks. The last two lines build a preset with no amount columns and expect `check()` to fail. `.unwrap()` stops the test if the value is an error.
3. `amounts` — documents the rules: Indian grouping, brackets for negatives, `Cr` as negative, `12.345` rounds to 1235, `₹ 0.5` is 50 paise, blank and text give `None`.
4. `dates` — six accepted forms; `46115` is an Excel serial for 3 April 2026; `31-02-2026` must be `None`.
5. `invoice_keys` — `INV/001/25-26` and `inv-1/2526` share a key; `" ts-0042 "` becomes `TS42`.
6. `csv_with_title_lines` — a register with a firm name and blank line above the header still reads one row with taxable 100000 paise (₹1,000.00).
7. `gstin_checksum`, `pan_of_non_ascii_does_not_panic` — one good GSTIN, one with a wrong last letter, and an input with a non-ASCII letter.
8. `swapped_bank_columns_detected` — the headings say withdrawal first, but figures are reversed. With `swap = false`, `looks_swapped` is true. With `swap = true` there are no breaks.
9. `mod props` uses `proptest!`, which feeds many random values. `amount_round_trip` writes a random paise value with `crate::money` (Indian grouping) and reads it back. `date_never_panics` and `gstin_never_panics` feed random text (`\\PC{0,24}` means up to 24 printable characters) and only check there is no crash.
10. `frozen_bank_set` — `include_bytes!("../tests/data/bank_1000.csv")` embeds the test file at build time. The assertions say there are 1,000 rows, no balance breaks, not swapped, and exactly `FROZEN_LIB` (631) rows resolved from the library and `FROZEN_FLAGGED` (282) flagged. If a classifier change moves these counts, the test fails on purpose.

**To change it safely:**
- Change the frozen numbers only after you have reviewed why the classifier results moved.

---

## prototype/src/pdfbank.rs

**What it does:** Reads bank statements saved as PDF with a text layer, including password-protected ones. It does not trust column order. It reads the amount before the closing balance and uses the running balance to decide whether the amount is a withdrawal or a deposit. If the PDF has no text layer, it passes the page images to `ocr.rs`.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `text` | 8–46 | PDF bytes (and password) to page text; falls back to OCR |
| `money_re` | 48–50 | Regex for an amount with two decimals and an optional `CR`/`DR` |
| `read` | 52–118 | Page text to `BankRead`, direction decided by the balance |
| `signed` | 120–124 | Amount with a `DR` mark becomes negative |
| `guess` | 126–133 | Direction from narration words when no balance helps |
| `mod tests` (`make_pdf`, `reads_text_pdf_by_balance`, `password_pdf`) | 135–188 | Builds PDFs in memory and checks both reads |

### prototype/src/pdfbank.rs: text (lines 8–46)

**Purpose:** `// get the text of every page of a PDF, asking for a password if needed, or fall back to OCR for scans`

**Flow:**
```text
 bytes + password ──► open PDF (with password if given) ──► error? ──► "protected by a password" / "password not correct" / "could not be read"
        │ok
        ▼
 text of each page ──► any page has text? ──yes──► (pages, false)
        │no (scanned)
        ▼
 page images (ocr::pdf_images) ──► none? error ──► OCR each image ──► (pages, true)
```

**Code (verbatim, lines 8–46 of prototype/src/pdfbank.rs):**

```rust
/// Text of every page, one string per page.
/// Page text, and whether it came from OCR (scanned pages).
pub fn text(bytes: &[u8], password: &str) -> Result<(Vec<String>, bool), String> {
    let doc = if password.is_empty() { lopdf::Document::load_mem(bytes) } else { lopdf::Document::load_mem_with_options(bytes, lopdf::LoadOptions::with_password(password)) };
    let doc = doc.map_err(|e| {
        let m = e.to_string();
        if m.to_lowercase().contains("password") || m.to_lowercase().contains("decrypt") || m.to_lowercase().contains("encrypt") {
            if password.is_empty() {
                "This PDF is protected by a password. Enter the password in C2 and import again.".to_string()
            } else {
                "The PDF password is not correct".to_string()
            }
        } else {
            format!("The PDF could not be read: {m}")
        }
    })?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let mut out = vec![];
    for p in pages {
        out.push(doc.extract_text(&[p]).unwrap_or_default());
    }
    if out.iter().all(|t| t.trim().is_empty()) {
        let pages = crate::ocr::pdf_images(&doc)?;
        if pages.iter().all(|p| p.is_empty()) {
            return Err("The PDF has no text layer and no page images that VoucherFlow can read.".into());
        }
        let mut txt = vec![];
        for imgs in pages {
            let mut t = String::new();
            for img in imgs {
                t += &crate::ocr::image_text(&img)?;
                t.push('\n');
            }
            txt.push(t);
        }
        return Ok((txt, true));
    }
    Ok((out, false))
}
```

**How it works, part by part:**
1. `Result<(Vec<String>, bool), String>` — on success a tuple: page texts and a flag that says whether they came from OCR.
2. `if password.is_empty() { lopdf::Document::load_mem(bytes) } else { ...with_password(password) }` — `lopdf` is the PDF library. Both branches give the same type, so `if` can be used as an expression.
3. `doc.map_err(|e| { ... })?` — turns the library's error into a message for the user. The closure checks if the error text mentions password, decrypt or encrypt. If no password was given it asks the user to enter it in screen C2; if one was given it says it is wrong.
4. `doc.get_pages().keys().copied().collect()` — page numbers. `.copied()` turns `&u32` into `u32`.
5. `doc.extract_text(&[p]).unwrap_or_default()` — text of one page. A page that fails gives an empty string instead of stopping the import.
6. `out.iter().all(|t| t.trim().is_empty())` — if every page is empty, the file is a scan.
7. `crate::ocr::pdf_images(&doc)?` — `crate::` is the path from the top of this program. The images come back as a list per page.
8. `t += &crate::ocr::image_text(&img)?;` — `+=` on a `String` appends text. Each image's text is followed by a newline.
9. `return Ok((txt, true));` — early return for the OCR path. The last line `Ok((out, false))` is the normal path.

**To change it safely:**
- The UI uses the `true` flag to warn the user that OCR text needs a closer look. Keep the flag.

### prototype/src/pdfbank.rs: money_re and read, part 1: group lines into rows (lines 48–83)

**Purpose:** `// walk the page text and glue each statement row (a line starting with a date and its continuation lines) together`

**Flow:**
```text
 pages ──► every line ──► blank? skip
      first "Opening Balance / B/f / Brought forward" line ──► remember opening balance
      line starts with a date? ──► start a new record (date, rest of line)
      else continuation line ──► add to the last record (unless page footer / "Closing balance")
```

**Code (verbatim, lines 48–83 of prototype/src/pdfbank.rs):**

```rust
fn money_re() -> Regex {
    Regex::new(r"(?i)(?:^|\s)(-?(?:\d{1,3}(?:,\d{2,3})+|\d+)\.\d{2})(\s*(?:CR|DR)\b)?").unwrap()
}

/// Reads statement rows from page text. A row starts with a date; its last amount is the balance and the
/// one before it the transaction amount.
pub fn read(pages: &[String]) -> Result<BankRead, String> {
    let date_re = Regex::new(r"^\s*(\d{1,2}[-/.](?:\d{1,2}|[A-Za-z]{3})[-/.]\d{2,4})\b").unwrap();
    let mre = money_re();
    let mut recs: Vec<(String, String)> = vec![];
    let mut opening: Option<Paise> = None;
    for line in pages.iter().flat_map(|p| p.lines()) {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let up = l.to_uppercase();
        if opening.is_none() && recs.is_empty() && (up.contains("OPENING BALANCE") || up.contains("BALANCE B/F") || up.contains("BROUGHT FORWARD")) {
            opening = mre.captures_iter(l).last().and_then(|c| signed(&c));
            if !date_re.is_match(l) {
                continue;
            }
        }
        if let Some(c) = date_re.captures(l) {
            if let Some(d) = parse::date(&c[1]) {
                recs.push((d, l[c.get(0).unwrap().end()..].to_string()));
                continue;
            }
        }
        if let Some(r) = recs.last_mut() {
            if !(up.contains("PAGE ") || up.starts_with("STATEMENT") || up.contains("CLOSING BALANCE")) {
                r.1.push(' ');
                r.1.push_str(l);
            }
        }
    }
```

**How it works, part by part:**
1. `Regex::new(r"...")` — a pattern. The `r"..."` raw string means backslashes are literal. `money_re` finds `1,23,456.78` or `500.00`: `(?:\d{1,3}(?:,\d{2,3})+|\d+)\.\d{2}` is digits with optional comma groups, a dot and exactly two decimals. `(?i)` ignores case. The second group `(\s*(?:CR|DR)\b)?` is an optional balance mark. `.unwrap()` stops the program if the pattern is wrong; patterns here are fixed, so this is a build-time kind of error.
2. `date_re` — a line that starts with one or two digits, a separator, a day-month part (digits or three letters), a separator and a two- or four-digit year.
3. `let mut recs: Vec<(String, String)> = vec![];` — each record is (ISO date, rest of the text).
4. `pages.iter().flat_map(|p| p.lines())` — all lines of all pages as one stream. `flat_map` flattens a list of lists.
5. `opening.is_none() && recs.is_empty() && (up.contains("OPENING BALANCE") || ...)` — look for the opening balance only before the first row. `mre.captures_iter(l).last().and_then(|c| signed(&c))` takes the last amount on that line.
6. `if let Some(c) = date_re.captures(l) { if let Some(d) = parse::date(&c[1]) { recs.push((d, l[c.get(0).unwrap().end()..].to_string())); continue; } }` — a line starting with a readable date begins a new record; `l[x..]` is the text after the matched date.
7. `if let Some(r) = recs.last_mut()` — the last record, changeable. Lines that are not new rows are glued to it, unless they look like page furniture (`PAGE `, `STATEMENT`, `CLOSING BALANCE`). A narration that wraps over two lines therefore stays together.

### prototype/src/pdfbank.rs: read, part 2: amounts and direction by balance (lines 84–118)

**Purpose:** `// the last amount in a row is the balance; the one before is the transaction; the balance move says debit or credit`

**Flow:**
```text
 record body ──► all amounts ──► fewer than 2? ──► skipped note
      last amount = balance;  amount before it = transaction amount;  text before first amount = narration
      previous balance known?
         prev − amt = balance ──► debit
         prev + amt = balance ──► credit
         neither ──► note a break, guess from narration words
      no previous balance ──► guess from narration
 balance becomes the new "previous"  ──► BankRow
```

**Code (verbatim, lines 84–118 of prototype/src/pdfbank.rs):**

```rust
    let mut rows = vec![];
    let mut skipped = vec![];
    let mut breaks = vec![];
    let mut prev = opening;
    for (k, (d, body)) in recs.iter().enumerate() {
        let caps: Vec<_> = mre.captures_iter(body).collect();
        if caps.len() < 2 {
            skipped.push(format!("row {}: fewer than two amounts ({})", k + 1, body.chars().take(60).collect::<String>()));
            continue;
        }
        let bal = signed(&caps[caps.len() - 1]).unwrap_or(0);
        let amts: Vec<Paise> = caps[..caps.len() - 1].iter().filter_map(|c| parse::amt(&c[1])).map(|a| a.abs()).filter(|a| *a > 0).collect();
        let amt = amts.last().copied().unwrap_or(0);
        let narr_end = caps[0].get(0).unwrap().start();
        let narr = body[..narr_end].split_whitespace().collect::<Vec<_>>().join(" ");
        let (debit, credit) = match prev {
            Some(p) if p - amt == bal => (amt, 0),
            Some(p) if p + amt == bal => (0, amt),
            Some(_) => {
                breaks.push(rows.len() + 1);
                guess(&narr, amt)
            }
            None => guess(&narr, amt),
        };
        prev = Some(bal);
        rows.push(BankRow { src_row: rows.len() + 1, date: d.clone(), narr, reference: String::new(), debit, credit, balance: Some(bal) });
    }
    if rows.is_empty() {
        return Err("No statement rows found in the PDF text (no lines starting with a date and ending in amounts)".into());
    }
    if opening.is_none() {
        skipped.push("No opening balance line: the first row's direction was read from its narration; check it".into());
    }
    Ok(BankRead { rows, skipped, balance_breaks: breaks, has_balance: true, looks_swapped: false })
}
```

**How it works, part by part:**
1. `let caps: Vec<_> = mre.captures_iter(body).collect();` — every amount match in the body. `Vec<_>` lets the compiler choose the element type.
2. `if caps.len() < 2 { skipped.push(...); continue; }` — needs at least a transaction amount and a balance. `body.chars().take(60).collect::<String>()` shows the first 60 characters in the note.
3. `signed(&caps[caps.len() - 1]).unwrap_or(0)` — the balance, negative when marked `DR` (an overdraft).
4. `caps[..caps.len() - 1].iter().filter_map(|c| parse::amt(&c[1])).map(|a| a.abs()).filter(|a| *a > 0).collect()` — all amounts except the last, turned into positive paise. `filter_map` keeps only the successful ones. `.filter(|a| *a > 0)` drops zeros, so a statement that prints `0.00` in the unused withdrawal or deposit column still gives the right figure. The code then takes the last remaining amount (`amts.last().copied().unwrap_or(0)`).
5. `let narr = body[..narr_end].split_whitespace().collect::<Vec<_>>().join(" ");` — the text before the first amount, with runs of spaces collapsed to one.
6. `match prev { Some(p) if p - amt == bal => (amt, 0), Some(p) if p + amt == bal => (0, amt), Some(_) => {...} None => guess(...) }` — a match with guards. The first two arms are the exact balance tests. `Some(_)` means a previous balance exists but neither test fits: the row number goes into `breaks` and the narration decides. This is why column order in the PDF does not matter.
7. `prev = Some(bal);` — the next row compares against this balance.
8. `BankRow { src_row: rows.len() + 1, date: d.clone(), ... balance: Some(bal) }` — builds the row.
9. After the loop, no rows is an error; a missing opening balance adds a warning, because the first row's direction was then guessed.

**To change it safely:**
- A row where a PDF puts the narration after the amounts will fail here. The test `reads_text_pdf_by_balance` is the sample to extend.

### prototype/src/pdfbank.rs: signed and guess (lines 120–133)

**Purpose:** `// sign a balance by its DR mark, and guess direction from narration words when the balance cannot decide`

**Flow:**
```text
 amount + "DR" ──► negative      amount + "CR" or none ──► as is
 narration ──► clean ──► contains BY / CR / DEPOSIT / CREDIT / INT CR ? ──► credit  else ──► debit
```

**Code (verbatim, lines 120–133 of prototype/src/pdfbank.rs):**

```rust
fn signed(c: &regex::Captures) -> Option<Paise> {
    let v = parse::amt(&c[1])?;
    let dr = c.get(2).map(|m| m.as_str().trim().eq_ignore_ascii_case("DR")).unwrap_or(false);
    Some(if dr { -v.abs() } else { v })
}

fn guess(narr: &str, amt: Paise) -> (Paise, Paise) {
    let c = crate::classify::clean(narr);
    if c.contains("BY ") || c.starts_with("BY") || c.contains(" CR ") || c.contains("DEPOSIT") || c.contains("CREDIT") || c.contains("INT CR") {
        (0, amt)
    } else {
        (amt, 0)
    }
}
```

**How it works, part by part:**
1. `c: &regex::Captures` — one regex match. `c[1]` is the first group (the number text); `c.get(2)` is the optional `CR`/`DR` group.
2. `c.get(2).map(|m| m.as_str().trim().eq_ignore_ascii_case("DR")).unwrap_or(false)` — true only when a `DR` mark is present.
3. `if dr { -v.abs() } else { v }` — a `DR` balance is a negative number. `Some(...)` wraps the value.
4. `crate::classify::clean(narr)` — the shared narration cleaner in `classify.rs`. It upper-cases the text and removes noise.
5. `c.contains("BY ") || c.starts_with("BY") ...` — in many Indian statements a deposit narration begins with `BY` (for example `BY CASH`). Everything else is treated as a debit.
6. Returns a tuple `(debit, credit)`: `(0, amt)` or `(amt, 0)`.

**To change it safely:**
- `guess` is only a fallback. The test `password_pdf` uses `BY CASH` as a credit with an opening balance that proves it.

### prototype/src/pdfbank.rs: tests (lines 135–188)

**Purpose:** `// build small PDFs in memory and prove the balance-driven read, with and without a password`

**Flow:**
```text
 make_pdf(lines) ──► PDF in memory (one page, Helvetica text)
 test 1: read text ──► read() ──► 3 rows: credit 50,000.00, debit 20,000.00, debit 5,000.00, no breaks
 test 2: encrypt (AES-128, user password "1234") ──► text("") is an error ──► text("1234") reads 2 rows
```

**Code (verbatim, lines 135–188 of prototype/src/pdfbank.rs):**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Document, Object, Stream};
    pub fn make_pdf(lines: &[&str]) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"});
        let mut ops = String::from("BT /F1 9 Tf 40 800 Td 12 TL\n");
        for l in lines {
            ops += &format!("({}) Tj T*\n", l.replace('(', "\\(").replace(')', "\\)"));
        }
        ops += "ET";
        let content = doc.add_object(Stream::new(dictionary! {}, ops.into_bytes()));
        let page = doc.add_object(dictionary! {"Type" => "Page", "Parent" => pages_id, "Contents" => content, "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}}, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()]});
        doc.objects.insert(pages_id, Object::Dictionary(dictionary! {"Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1}));
        let cat = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages_id});
        doc.trailer.set("Root", cat);
        let id = Object::String(b"vf-test-file-id0".to_vec(), lopdf::StringFormat::Hexadecimal);
        doc.trailer.set("ID", Object::Array(vec![id.clone(), id]));
        let mut b = vec![];
        doc.save_to(&mut b).unwrap();
        b
    }
    #[test]
    fn reads_text_pdf_by_balance() {
        let b = make_pdf(&["HDFC BANK Statement of account", "Opening Balance 1,00,000.00", "01/04/2026 NEFT CR-TIRUPUR GARMENTS 50,000.00 1,50,000.00", "02/04/2026 UPI/RENT/KUMAR 20,000.00 1,30,000.00", "03/04/2026 ATM WDL 5,000.00 1,25,000.00"]);
        let t = text(&b, "").unwrap().0;
        let r = read(&t).unwrap();
        assert_eq!(r.rows.len(), 3, "{t:?}");
        assert_eq!((r.rows[0].credit, r.rows[1].debit, r.rows[2].debit), (5_000_000, 2_000_000, 500_000));
        assert!(r.balance_breaks.is_empty());
    }
    #[test]
    fn password_pdf() {
        use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
        use lopdf::{EncryptionState, EncryptionVersion, Permissions};
        use std::collections::BTreeMap;
        use std::sync::Arc;
        let plain = make_pdf(&["Opening Balance 1,000.00", "01/04/2026 BY CASH 500.00 1,500.00", "02/04/2026 CHQ 12 200.00 1,300.00"]);
        let mut doc = Document::load_mem(&plain).unwrap();
        let cf: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
        let mut filters = BTreeMap::new();
        filters.insert(b"StdCF".to_vec(), cf);
        let v = EncryptionVersion::V4 { document: &doc, encrypt_metadata: true, crypt_filters: filters, stream_filter: b"StdCF".to_vec(), string_filter: b"StdCF".to_vec(), owner_password: "owner", user_password: "1234", permissions: Permissions::all() };
        let st = EncryptionState::try_from(v).unwrap();
        doc.encrypt(&st).unwrap();
        let mut b = vec![];
        doc.save_to(&mut b).unwrap();
        assert!(text(&b, "").is_err());
        let r = read(&text(&b, "1234").unwrap().0).unwrap();
        assert_eq!((r.rows[0].credit, r.rows[1].debit), (50_000, 20_000));
    }
}
```

**How it works, part by part:**
1. `pub fn make_pdf(lines: &[&str]) -> Vec<u8>` — builds a PDF using `lopdf`. It writes a page object, a font (`Helvetica`), and a content stream. `BT ... ET` are PDF text commands; `Tj` shows text; `T*` moves to the next line. Parentheses inside text are escaped with a backslash.
2. `dictionary! {"Type" => "Font", ...}` — a macro from `lopdf` that builds a PDF dictionary.
3. `doc.save_to(&mut b).unwrap(); b` — writes the file into a byte buffer and returns it.
4. `reads_text_pdf_by_balance` — the opening balance is 1,00,000.00. The three rows move it to 1,50,000.00, 1,30,000.00 and 1,25,000.00. The test expects the credit of 50,00,000 paise (₹50,000.00), then two debits (`2_000_000` and `500_000` paise), and no balance breaks. Underscores in numbers are only for reading.
5. `{t:?}` in the assertion message prints the page text if the test fails. This helps you see what the reader saw.
6. `password_pdf` — encrypts the PDF with an AES-128 filter, owner password `owner`, user password `1234`. `Arc<dyn CryptFilter>` is a shared pointer to something that behaves like a crypt filter. The test checks that reading without a password fails (`is_err()`), and that reading with `1234` gives a credit of 50,000 paise and a debit of 20,000 paise.

---

## prototype/src/ocr.rs

**What it does:** Reads text from scanned statement pages using the open-source `ocrs` engine. The two model files are embedded in the exe, so nothing is downloaded and no image leaves the PC. The engine is loaded once and reused. This file has no `#[cfg(test)]` module: it is exercised through the import tests that use scanned samples.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `DET`, `REC`, `ENGINE` | 5–7 | Embedded model files and the one shared engine |
| `engine` | 9–18 | Loads the engine the first time, returns it every time |
| `image_text` | 20–31 | One page image to lines of text |
| `file_text` | 33–37 | A PNG or JPEG file to text |
| `pdf_images` | 39–66 | Finds the page images inside a scanned PDF |
| `decode` | 68–93 | Turns one PDF image stream into an image |

### prototype/src/ocr.rs: statics and engine (lines 3–18)

**Purpose:** `// embed the OCR models in the exe and build the engine once, on first use`

**Flow:**
```text
 first call to engine() ──► load detection model ──► load recognition model ──► build OcrEngine ──► store in ENGINE
 later calls ──► ENGINE already filled ──► return the same engine
 (a failed first load is stored too, so the same message is returned each time)
```

**Code (verbatim, lines 3–18 of prototype/src/ocr.rs):**

```rust
use std::sync::OnceLock;

static DET: &[u8] = include_bytes!("../models/text-detection.onnx");
static REC: &[u8] = include_bytes!("../models/text-recognition.onnx");
static ENGINE: OnceLock<Result<ocrs::OcrEngine, String>> = OnceLock::new();

fn engine() -> Result<&'static ocrs::OcrEngine, String> {
    ENGINE
        .get_or_init(|| {
            let det = rten::Model::load_static_slice(DET).map_err(|e| format!("OCR detection model: {e}"))?;
            let rec = rten::Model::load_static_slice(REC).map_err(|e| format!("OCR recognition model: {e}"))?;
            ocrs::OcrEngine::new(ocrs::OcrEngineParams { detection_model: Some(det), recognition_model: Some(rec), ..Default::default() }).map_err(|e| format!("OCR engine: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}
```

**How it works, part by part:**
1. `use std::sync::OnceLock;` — a cell that can be filled once, safely, even if two threads ask at the same time.
2. `static DET: &[u8] = include_bytes!("../models/text-detection.onnx");` — `static` is a value that lives for the whole program. `include_bytes!` copies the file into the exe at build time. `&[u8]` is a slice of bytes.
3. `static ENGINE: OnceLock<Result<ocrs::OcrEngine, String>> = OnceLock::new();` — the cell holds either a working engine or an error message.
4. `fn engine() -> Result<&'static ocrs::OcrEngine, String>` — returns a borrow that is valid for the whole program (`'static`).
5. `ENGINE.get_or_init(|| { ... })` — runs the closure only the first time. Inside, `rten::Model::load_static_slice(DET).map_err(|e| format!(...))?` loads a model, with a clear message if it fails.
6. `ocrs::OcrEngineParams { detection_model: Some(det), recognition_model: Some(rec), ..Default::default() }` — builds the settings and fills the rest with defaults.
7. `.as_ref().map_err(|e| e.clone())` — turns `&Result<Engine, String>` into `Result<&Engine, String>`. The error is copied because the stored one must stay in the cell.

**To change it safely:**
- Replacing a model file means rebuilding the exe. The exe grows by the size of both models.

### prototype/src/ocr.rs: image_text and file_text (lines 20–37)

**Purpose:** `// run detection and recognition on an image and return its lines as text, words kept apart by two spaces`

**Flow:**
```text
 image ──► RGB bytes ──► prepare input ──► detect words ──► group into text lines ──► recognise ──► join words with two spaces, lines with newline
 file bytes ──► decode PNG/JPEG ──► image_text
```

**Code (verbatim, lines 20–37 of prototype/src/ocr.rs):**

```rust
/// Text lines of one page image, top to bottom. Words on one line are joined with two spaces so
/// that columns stay apart for the row reader.
pub fn image_text(img: &image::DynamicImage) -> Result<String, String> {
    let rgb = img.to_rgb8();
    let e = engine()?;
    let src = ocrs::ImageSource::from_bytes(rgb.as_raw(), rgb.dimensions()).map_err(|e| format!("OCR image: {e}"))?;
    let input = e.prepare_input(src).map_err(|e| format!("OCR input: {e}"))?;
    let words = e.detect_words(&input).map_err(|e| format!("OCR detection: {e}"))?;
    let lines = e.find_text_lines(&input, &words);
    let text = e.recognize_text(&input, &lines).map_err(|e| format!("OCR recognition: {e}"))?;
    Ok(text.iter().flatten().map(|l| l.words().map(|w| w.to_string()).collect::<Vec<_>>().join("  ")).collect::<Vec<_>>().join("\n"))
}

/// A scanned image file (PNG or JPEG) of a statement page.
pub fn file_text(bytes: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("The image could not be read: {e}"))?;
    image_text(&img)
}
```

**How it works, part by part:**
1. `img.to_rgb8()` — converts any image to 8-bit red-green-blue. `rgb.as_raw()` and `rgb.dimensions()` give the bytes and the (width, height).
2. `ocrs::ImageSource::from_bytes(...).map_err(|e| format!("OCR image: {e}"))?` — every step maps the library's error to a short prefixed message. `{e}` inside `format!` prints the variable `e`.
3. `e.prepare_input`, `e.detect_words`, `e.find_text_lines`, `e.recognize_text` — the four OCR stages. Words are boxes first, then grouped into lines, then read.
4. `text.iter().flatten().map(|l| l.words().map(|w| w.to_string()).collect::<Vec<_>>().join("  ")).collect::<Vec<_>>().join("\n")` — `flatten` skips the lines that were not recognised (they are `Option`s). Two spaces between words keep columns apart so `pdfbank::read` can see the amounts.
5. `file_text` — `image::load_from_memory(bytes)` decodes a PNG or JPEG, then calls `image_text`.

### prototype/src/ocr.rs: pdf_images (lines 39–66)

**Purpose:** `// walk each PDF page and collect the images it draws`

**Flow:**
```text
 for each page ──► page resources (and the resource objects they point to)
     for each resource dictionary ──► "XObject" entry? ──► each object that is a stream with Subtype Image ──► decode ──► keep
 result: list of images for every page
```

**Code (verbatim, lines 39–66 of prototype/src/ocr.rs):**

```rust
/// The page images of a scanned PDF (JPEG, or 8-bit grey or RGB with Flate or no filter).
pub fn pdf_images(doc: &lopdf::Document) -> Result<Vec<Vec<image::DynamicImage>>, String> {
    let mut pages = vec![];
    for (_, pid) in doc.get_pages() {
        let mut imgs = vec![];
        let (res, ids) = doc.get_page_resources(pid).map_err(|e| e.to_string())?;
        let mut dicts: Vec<&lopdf::Dictionary> = res.into_iter().collect();
        for id in ids {
            if let Ok(d) = doc.get_dictionary(id) {
                dicts.push(d);
            }
        }
        for d in dicts {
            let Ok(xo) = d.get(b"XObject").and_then(|o| doc.dereference(o).map(|(_, o)| o)).and_then(|o| o.as_dict()) else { continue };
            for (_, r) in xo.iter() {
                let Ok(stream) = r.as_reference().and_then(|id| doc.get_object(id)).and_then(|o| o.as_stream()) else { continue };
                if stream.dict.get(b"Subtype").and_then(|s| s.as_name()).map(|n| n != b"Image").unwrap_or(true) {
                    continue;
                }
                if let Some(img) = decode(doc, stream)? {
                    imgs.push(img);
                }
            }
        }
        pages.push(imgs);
    }
    Ok(pages)
}
```

**How it works, part by part:**
1. `doc.get_pages()` — a map of page number to page object id. `for (_, pid) in ...` ignores the number with `_`.
2. `let (res, ids) = doc.get_page_resources(pid).map_err(|e| e.to_string())?;` — the page's resource dictionary and a list of ids that may hold more resources.
3. `let mut dicts: Vec<&lopdf::Dictionary> = res.into_iter().collect();` — a list of borrowed dictionaries. `if let Ok(d) = doc.get_dictionary(id) { dicts.push(d); }` adds the referenced ones.
4. `let Ok(xo) = d.get(b"XObject").and_then(...).and_then(|o| o.as_dict()) else { continue };` — `let ... else` again. Anything that fails along the chain skips this dictionary. `b"XObject"` is a byte-string key.
5. `r.as_reference().and_then(|id| doc.get_object(id)).and_then(|o| o.as_stream())` — follows a reference to a stream (the image data).
6. `stream.dict.get(b"Subtype")...map(|n| n != b"Image").unwrap_or(true)` — skips streams that are not images (forms, for example).
7. `if let Some(img) = decode(doc, stream)? { imgs.push(img); }` — `?` here passes up an error for an image format the code cannot read, while `Some/None` handles formats that are simply skipped.

### prototype/src/ocr.rs: decode (lines 68–93)

**Purpose:** `// turn one PDF image stream into an image: JPEG as is, or raw grey/RGB bytes, else refuse clearly`

**Flow:**
```text
 stream ──► filters? ──► DCTDecode (JPEG) ──► decode JPEG
              │other filter than FlateDecode ──► error "scan again as JPEG or PNG, or ask the bank for a CSV"
              ▼
   unpack (Flate) ──► width, height, bits per component
   not 8 bits ──► None
   DeviceGray ──► grey image   DeviceRGB ──► colour image   else None
```

**Code (verbatim, lines 68–93 of prototype/src/ocr.rs):**

```rust
fn decode(doc: &lopdf::Document, s: &lopdf::Stream) -> Result<Option<image::DynamicImage>, String> {
    let filters: Vec<Vec<u8>> = match s.dict.get(b"Filter") {
        Ok(lopdf::Object::Name(n)) => vec![n.clone()],
        Ok(lopdf::Object::Array(a)) => a.iter().filter_map(|o| o.as_name().ok().map(|n| n.to_vec())).collect(),
        _ => vec![],
    };
    if filters.iter().any(|f| f == b"DCTDecode") {
        return image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).map(Some).map_err(|e| format!("Scanned page (JPEG): {e}"));
    }
    if filters.iter().any(|f| f != b"FlateDecode") {
        let names: Vec<String> = filters.iter().map(|f| String::from_utf8_lossy(f).to_string()).collect();
        return Err(format!("This scanned PDF stores pages as {} images, which VoucherFlow cannot read. Scan again as JPEG or PNG, or ask the bank for a CSV.", names.join("+")));
    }
    let data = if filters.is_empty() { s.content.clone() } else { s.decompressed_content().map_err(|e| e.to_string())? };
    let num = |k: &[u8]| s.dict.get(k).ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) as u32;
    let (w, h, bpc) = (num(b"Width"), num(b"Height"), num(b"BitsPerComponent"));
    let cs = s.dict.get(b"ColorSpace").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_name().ok().map(|n| n.to_vec())).unwrap_or_default();
    if bpc != 8 {
        return Ok(None);
    }
    Ok(match cs.as_slice() {
        b"DeviceGray" => image::GrayImage::from_raw(w, h, data).map(image::DynamicImage::ImageLuma8),
        b"DeviceRGB" => image::RgbImage::from_raw(w, h, data).map(image::DynamicImage::ImageRgb8),
        _ => None,
    })
}
```

**How it works, part by part:**
1. `Result<Option<image::DynamicImage>, String>` — three outcomes: an image (`Ok(Some)`), not an image we can use (`Ok(None)`), or a real error (`Err`).
2. `match s.dict.get(b"Filter") { Ok(Name(n)) => vec![n.clone()], Ok(Array(a)) => ..., _ => vec![] }` — a PDF image has one filter name or a list of them. The match handles both and "none".
3. `DCTDecode` means the stream is a JPEG file; it is loaded directly with the format named.
4. `filters.iter().any(|f| f != b"FlateDecode")` — after JPEG, only plain or Flate (zip-compressed) data is supported. Anything else gives the message that tells the user what to do next.
5. `let num = |k: &[u8]| s.dict.get(k).ok().and_then(|o| o.as_i64().ok()).unwrap_or(0) as u32;` — a closure that reads a number from the image dictionary. It is used three times for `Width`, `Height`, `BitsPerComponent`.
6. `if bpc != 8 { return Ok(None); }` — only 8-bit images are read.
7. `match cs.as_slice() { b"DeviceGray" => image::GrayImage::from_raw(w, h, data).map(image::DynamicImage::ImageLuma8), ... _ => None }` — builds an image from raw bytes. `from_raw` returns `None` if the byte count does not equal width × height × channels.

**To change it safely:**
- A new image format needs a branch in `decode` and a message change in the refusal. Keep the user message: it is what tells a clerk what to do.

---

## prototype/src/tally.rs

**What it does:** Builds the XML that TallyPrime accepts, checks each voucher before anything is sent, sends it over HTTP to Tally on this PC or the office network, and reads vouchers and ledgers back. One voucher goes in each request, so Tally's answer for each record is kept in the posting register. The checks are deterministic: debit equals credit in paise, GST heads are consistent, the date is inside the financial year, and every ledger is named.

**Tally XML in one minute.** TallyPrime reads and writes XML. A request is an `ENVELOPE` with a `HEADER` (what you want: `Import Data` or `Export`) and a `BODY`. For an import, the body holds a `TALLYMESSAGE` with `VOUCHER` or `LEDGER` elements. A voucher has `ALLLEDGERENTRIES.LIST` blocks, one per ledger line. **The sign rule:** each line carries `ISDEEMEDPOSITIVE` and `AMOUNT`. Tally's own convention is that a debit line has `ISDEEMEDPOSITIVE = Yes` and a **negative** amount; a credit line has `No` and a **positive** amount. The sum of all amounts in a voucher must be zero. When you read vouchers back from Tally, the same sign shows: a negative amount is a debit. The code keeps its own rule (`dr` positive = debit) and flips the sign only when it writes XML.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `xe`, `unxe` | 10–15 | Escape and unescape XML special characters |
| `money` | 17–22 | Paise to `1234.50` text |
| `Leg`, `Voucher` | 24–43 | One ledger line; one voucher with its lines |
| `impl Voucher` (`balance`, `amount`, `to_xml`) | 45–84 | Totals and the XML of a voucher |
| `envelope_vouchers` | 86–92 | Wraps XML in the Tally import envelope |
| `state_name` | 94–105 | GST state code to Tally's state name |
| `party_master_xml` | 107–122 | Party ledger with GST details |
| `Cfg`, `Check`, `DocIn` | 126–165 | Settings, check result, input document |
| `build_doc` | 167–283 | Sales or purchase document to a checked voucher |
| `BankIn`, `build_bank` | 285–359 | Bank row to a Payment or Receipt voucher |
| `Resp`, `decode`, `host_allowed`, `utf16le` | 363–394 | Response record, byte decoding, host rule, UTF-16 body |
| `post_raw` | 396–410 | HTTP POST to Tally |
| `tag_num`, `parse_resp` | 412–427 | Read counts and line errors from Tally's answer |
| `collection_req`, `companies`, `ledgers` | 429–456 | Ask Tally for company and ledger lists |
| `ledger_gstin` | 458–464 | Read the GSTIN from one ledger's XML (Part 8) |
| `TallyVch` (+ `impl`) | 466–483 | A voucher as Tally holds it |
| `vouchers_req`, `amt_tally` | 485–498 | Request for vouchers in a date range |
| `parse_vouchers`, `vouchers`, `find_voucher` | 500–534 | Read back and match vouchers |
| `mod tests` | 536–673 | Balance, sign, golden XML, host and UTF-16 tests |

### prototype/src/tally.rs: xe, unxe, money (lines 10–22)

**Purpose:** `// make text safe to put inside XML, undo it on the way back, and write paise as rupees with two decimals`

**Flow:**
```text
 "Gokul & Co" ──► xe ──► "Gokul &amp; Co"          "&lt;" ──► unxe ──► "<"
 -123456 paise ──► money ──► "-1234.56"
```

**Code (verbatim, lines 10–22 of prototype/src/tally.rs):**

```rust
pub fn xe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}
pub fn unxe(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Paise -> "1234.50" (Tally amount, sign applied by the caller).
pub fn money(p: Paise) -> String {
    let neg = p < 0;
    let a = p.abs();
    format!("{}{}.{:02}", if neg { "-" } else { "" }, a / 100, a % 100)
}
```

**How it works, part by part:**
1. `s.replace('&', "&amp;").replace('<', "&lt;")...` — each `replace` returns a new `String`, so the calls chain. `&` is replaced first, otherwise the `&` inside `&lt;` would be escaped again. A ledger name such as `Gokul & Co` would otherwise break the XML.
2. `unxe` does the reverse. `&amp;` is undone last for the same reason.
3. `let neg = p < 0; let a = p.abs();` — handles the sign apart from the digits.
4. `format!("{}{}.{:02}", if neg { "-" } else { "" }, a / 100, a % 100)` — `/` on integers drops the remainder, so it gives whole rupees; `%` gives the paise. `{:02}` pads to two digits, so 5 paise is `.05`.

**To change it safely:**
- Always escape names with `xe`. Test `party_master_has_gst_details` checks `Gokul &amp; Co`.

### prototype/src/tally.rs: Leg, Voucher, balance, amount (lines 24–51)

**Purpose:** `// the in-memory voucher: ledger lines with signed amounts, and its two totals`

**Flow:**
```text
 Voucher { type, date, number, reference, party, narration, legs[] }
 each Leg { ledger, dr (+debit / −credit), bill, cost centre }
 balance() = sum of dr over all legs   ──► must be 0
 amount()  = sum of the positive dr    ──► voucher amount (debit total)
```

**Code (verbatim, lines 24–51 of prototype/src/tally.rs):**

```rust
#[derive(Clone, Debug)]
pub struct Leg {
    pub ledger: String,
    /// positive = debit, negative = credit (paise)
    pub dr: Paise,
    pub bill: Option<String>,
    /// cost centre (division) under the Primary Cost Category
    pub cc: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Voucher {
    pub vtype: String,
    pub date: String, // ISO
    pub number: String,
    pub reference: String,
    pub party: String,
    pub narration: String,
    pub legs: Vec<Leg>,
}

impl Voucher {
    pub fn balance(&self) -> Paise {
        self.legs.iter().map(|l| l.dr).sum()
    }
    pub fn amount(&self) -> Paise {
        self.legs.iter().filter(|l| l.dr > 0).map(|l| l.dr).sum()
    }
```

**How it works, part by part:**
1. `#[derive(Clone, Debug)]` — copying and printing support.
2. `pub dr: Paise` with the comment `positive = debit, negative = credit (paise)` — one signed number per line. The whole voucher is balanced when the numbers add to zero.
3. `pub bill: Option<String>` — a bill reference for bill-wise ledgers (debtors and creditors); `None` for most lines. `pub cc: Option<String>` — a cost centre name.
4. `pub date: String, // ISO` — the date is kept as ISO text and only turned into Tally's `yyyymmdd` when the XML is written.
5. `impl Voucher { pub fn balance(&self) -> Paise { self.legs.iter().map(|l| l.dr).sum() } }` — walks the lines, picks `dr`, and `sum()` adds them. For `.sum()` the compiler knows the type from the return type.
6. `self.legs.iter().filter(|l| l.dr > 0).map(|l| l.dr).sum()` — only debit lines are added. This is the amount of the voucher.

**To change it safely:**
- `build_doc` and `build_bank` end by checking `balance() == 0`. Never skip that check.

### prototype/src/tally.rs: Voucher::to_xml (lines 52–84)

**Purpose:** `// write the voucher as Tally XML, applying the debit-negative sign rule to every line`

**Flow:**
```text
 header: VOUCHER ACTION="Create", DATE, VOUCHERTYPENAME
   + VOUCHERNUMBER (if any) + REFERENCE and REFERENCEDATE (if any) + PARTYLEDGERNAME (if any) + NARRATION
 for each leg:
     dr > 0 ──► ISDEEMEDPOSITIVE Yes,  AMOUNT = −dr  (negative)
     dr < 0 ──► ISDEEMEDPOSITIVE No,   AMOUNT = −dr  (positive)
     + BILLALLOCATIONS.LIST (New Ref) if bill
     + CATEGORYALLOCATIONS / COSTCENTREALLOCATIONS if cost centre
 close VOUCHER
```

**Code (verbatim, lines 52–84 of prototype/src/tally.rs):**

```rust
    pub fn to_xml(&self) -> String {
        let mut s = format!(
            "<VOUCHER VCHTYPE=\"{vt}\" ACTION=\"Create\" OBJVIEW=\"Accounting Voucher View\"><DATE>{d}</DATE><VOUCHERTYPENAME>{vt}</VOUCHERTYPENAME>",
            vt = xe(&self.vtype),
            d = crate::parse::tally_date(&self.date)
        );
        if !self.number.is_empty() {
            s += &format!("<VOUCHERNUMBER>{}</VOUCHERNUMBER>", xe(&self.number));
        }
        if !self.reference.is_empty() {
            s += &format!("<REFERENCE>{}</REFERENCE><REFERENCEDATE>{}</REFERENCEDATE>", xe(&self.reference), crate::parse::tally_date(&self.date));
        }
        if !self.party.is_empty() {
            s += &format!("<PARTYLEDGERNAME>{}</PARTYLEDGERNAME>", xe(&self.party));
        }
        s += &format!("<PERSISTEDVIEW>Accounting Voucher View</PERSISTEDVIEW><NARRATION>{}</NARRATION>", xe(&self.narration));
        for l in &self.legs {
            // Tally: debit = ISDEEMEDPOSITIVE Yes with a negative amount; credit = No with a positive amount
            let deemed = if l.dr > 0 { "Yes" } else { "No" };
            let amount = money(-l.dr);
            s += &format!("<ALLLEDGERENTRIES.LIST><LEDGERNAME>{}</LEDGERNAME><ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT>", xe(&l.ledger));
            if let Some(b) = &l.bill {
                s += &format!("<BILLALLOCATIONS.LIST><NAME>{}</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>{amount}</AMOUNT></BILLALLOCATIONS.LIST>", xe(b));
            }
            if let Some(cc) = l.cc.as_ref().filter(|x| !x.is_empty()) {
                s += &format!("<CATEGORYALLOCATIONS.LIST><CATEGORY>Primary Cost Category</CATEGORY><ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><COSTCENTREALLOCATIONS.LIST><NAME>{}</NAME><AMOUNT>{amount}</AMOUNT></COSTCENTREALLOCATIONS.LIST></CATEGORYALLOCATIONS.LIST>", xe(cc));
            }
            s += "</ALLLEDGERENTRIES.LIST>";
        }
        s += "</VOUCHER>";
        s
    }
}
```

**How it works, part by part:**
1. `let mut s = format!("<VOUCHER VCHTYPE=\"{vt}\" ACTION=\"Create\" ...", vt = xe(&self.vtype), d = crate::parse::tally_date(&self.date));` — `format!` fills `{vt}` and `{d}` by name. `\"` is a quote character inside a text literal. `ACTION="Create"` tells Tally to add a new voucher.
2. `if !self.number.is_empty() { s += &format!(...); }` — optional tags are added only when there is a value. `s += &...` appends to the string.
3. `<REFERENCE>` and `<REFERENCEDATE>` — the supplier's invoice number and its date. The code uses the voucher date as the reference date.
4. `PARTYLEDGERNAME` — the party on the voucher, used by Tally to link the bill.
5. `for l in &self.legs` — loops over borrowed lines without moving them.
6. `let deemed = if l.dr > 0 { "Yes" } else { "No" };` and `let amount = money(-l.dr);` — **the sign rule**. A debit line (`dr > 0`) writes `Yes` and a negative amount. A credit line writes `No` and a positive amount. The comment on line 69 says the same. Because the legs add to zero, the amounts in the XML add to zero too.
7. `{deemed}` and `{amount}` inside `format!` — the compiler lets you name variables directly inside the braces.
8. `if let Some(b) = &l.bill { ... <BILLTYPE>New Ref</BILLTYPE> ... }` — a bill-wise line creates a new reference named after the invoice number, with the same amount.
9. `l.cc.as_ref().filter(|x| !x.is_empty())` — `as_ref()` borrows the inside of the `Option`; `filter` turns an empty name into `None`. The cost centre goes under the `Primary Cost Category`.
10. The function returns `s`, the last line without `;`.

**To change it safely:**
- The golden test `golden_vouchers_unchanged` compares this output with files in `tests/golden/`. Any change to the tag order or spelling fails it on purpose: it is a change in what reaches the books.
- Test `purchase_balances_with_input_tax_debited` checks one exact line of XML.

### prototype/src/tally.rs: envelope_vouchers, state_name, party_master_xml (lines 86–122)

**Purpose:** `// wrap vouchers or masters in Tally's import envelope, map state codes to names, and write a party ledger`

**Flow:**
```text
 inner XML ──► ENVELOPE
                 HEADER: TALLYREQUEST = Import Data
                 BODY ► IMPORTDATA ► REQUESTDESC: REPORTNAME = All Masters,
                                      STATICVARIABLES: SVCURRENTCOMPANY = <company>
                      ► REQUESTDATA ► TALLYMESSAGE ► <inner XML>
 state code "33" ──► "Tamil Nadu"
 name, group, GSTIN, state ──► LEDGER (Create) with bill-wise on, GST registration, mailing details
```

**Code (verbatim, lines 86–122 of prototype/src/tally.rs):**

```rust
pub fn envelope_vouchers(company: &str, inner: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters</REPORTNAME><STATICVARIABLES><SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY></STATICVARIABLES></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{}</TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>",
        xe(company),
        inner
    )
}

/// GST state names by GSTIN state code, as TallyPrime spells them.
pub fn state_name(code: &str) -> &'static str {
    match code {
        "01" => "Jammu & Kashmir", "02" => "Himachal Pradesh", "03" => "Punjab", "04" => "Chandigarh", "05" => "Uttarakhand",
        "06" => "Haryana", "07" => "Delhi", "08" => "Rajasthan", "09" => "Uttar Pradesh", "10" => "Bihar", "11" => "Sikkim",
        "12" => "Arunachal Pradesh", "13" => "Nagaland", "14" => "Manipur", "15" => "Mizoram", "16" => "Tripura", "17" => "Meghalaya",
        "18" => "Assam", "19" => "West Bengal", "20" => "Jharkhand", "21" => "Odisha", "22" => "Chhattisgarh", "23" => "Madhya Pradesh",
        "24" => "Gujarat", "26" => "Dadra & Nagar Haveli and Daman & Diu", "27" => "Maharashtra", "29" => "Karnataka", "30" => "Goa",
        "31" => "Lakshadweep", "32" => "Kerala", "33" => "Tamil Nadu", "34" => "Puducherry", "35" => "Andaman & Nicobar Islands",
        "36" => "Telangana", "37" => "Andhra Pradesh", "38" => "Ladakh", "97" => "Other Territory", _ => "",
    }
}

/// Party ledger with GST registration details and bill-wise on. Writes both the TallyPrime 3+ dated
/// lists (LEDGSTREGDETAILS, LEDMAILINGDETAILS) and the older single tags, so either release reads it.
pub fn party_master_xml(name: &str, parent: &str, gstin: &str, state_code: &str) -> String {
    let st = state_name(state_code);
    let reg = if gstin.is_empty() { "Unregistered/Consumer" } else { "Regular" };
    let g = if gstin.is_empty() { String::new() } else { format!("<PARTYGSTIN>{}</PARTYGSTIN>", xe(gstin)) };
    let gl = if gstin.is_empty() { String::new() } else { format!("<GSTIN>{}</GSTIN>", xe(gstin)) };
    format!(
        "<LEDGER NAME=\"{n}\" ACTION=\"Create\"><NAME.LIST><NAME>{n}</NAME></NAME.LIST><PARENT>{p}</PARENT><ISBILLWISEON>Yes</ISBILLWISEON><COUNTRYOFRESIDENCE>India</COUNTRYOFRESIDENCE><LEDSTATENAME>{st}</LEDSTATENAME><GSTREGISTRATIONTYPE>{reg}</GSTREGISTRATIONTYPE>{g}\
<LEDGSTREGDETAILS.LIST><APPLICABLEFROM>20170701</APPLICABLEFROM><GSTREGISTRATIONTYPE>{reg}</GSTREGISTRATIONTYPE><PLACEOFSUPPLY>{st}</PLACEOFSUPPLY>{gl}</LEDGSTREGDETAILS.LIST>\
<LEDMAILINGDETAILS.LIST><APPLICABLEFROM>20170701</APPLICABLEFROM><MAILINGNAME>{n}</MAILINGNAME><STATE>{st}</STATE><COUNTRY>India</COUNTRY></LEDMAILINGDETAILS.LIST></LEDGER>",
        n = xe(name),
        p = xe(parent),
        st = xe(st)
    )
}
```

**How it works, part by part:**
1. `envelope_vouchers` — the request frame. `TALLYREQUEST = Import Data` says "I am sending data". `SVCURRENTCOMPANY` names the Tally company that must receive it; Tally must have that company open. `REPORTNAME = All Masters` is the import target name Tally accepts for masters and vouchers sent this way. The `TALLYMESSAGE` holds one or more `VOUCHER` or `LEDGER` blocks.
2. `xmlns:UDF=\"TallyUDF\"` — a namespace Tally expects on the message tag for user-defined fields.
3. `state_name` — a `match` over text patterns with one arm per state code, `_ => ""` for unknown. Several arms are written on one line separated by commas. The return type `&'static str` means fixed text.
4. `party_master_xml` — `let reg = if gstin.is_empty() { "Unregistered/Consumer" } else { "Regular" };` chooses the registration type. `let g = if gstin.is_empty() { String::new() } else { format!(...) };` builds the optional GSTIN tag.
5. The big `format!` has named values `n`, `p`, `st` at the end. The text ends each line with a backslash `\` which joins the next line without a newline. Two sets of tags are written on purpose: the TallyPrime 3+ dated lists (`LEDGSTREGDETAILS.LIST`, `LEDMAILINGDETAILS.LIST` with `APPLICABLEFROM 20170701`, the GST start date) and the older single tags (`PARTYGSTIN`, `GSTREGISTRATIONTYPE`), so either release reads it.
6. `<ISBILLWISEON>Yes</ISBILLWISEON>` — the ledger is bill-wise, which is why `build_doc` adds a bill allocation on the party line.
7. `<PARENT>` is the Tally group, for example `Sundry Debtors`.

**To change it safely:**
- Masters must exist before vouchers that use them (see `ledmap` and the posting flow in the main file). Test `party_master_has_gst_details` covers the output.

### prototype/src/tally.rs: Cfg, Check, DocIn (lines 126–165)

**Purpose:** `// the settings, the result of checks, and the input document that the builder works from`

**Flow:**
```text
 Cfg { fy "2026-27", client_state "33", led: key → ledger name }   Cfg.l("led_out_cgst") ──► "Output CGST"
 Cfg.fy_range() ──► ("2026-04-01", "2027-03-31")
 Check { errors[], warnings[] }   errors stop the voucher; warnings only inform
 DocIn: kind (sales | purchase), party, doc no/date/type, POS, taxable, taxes, total, ledger, plan
```

**Code (verbatim, lines 126–165 of prototype/src/tally.rs):**

```rust
pub struct Cfg {
    pub fy: String,
    pub client_state: String,
    pub led: HashMap<String, String>,
}

impl Cfg {
    pub fn l(&self, k: &str) -> String {
        self.led.get(k).cloned().unwrap_or_default()
    }
    pub fn fy_range(&self) -> Option<(String, String)> {
        let y: i32 = self.fy.get(0..4)?.parse().ok()?;
        Some((format!("{y}-04-01"), format!("{}-03-31", y + 1)))
    }
}

pub struct Check {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone)]
pub struct DocIn {
    pub kind: String, // sales | purchase
    pub gstin: String,
    pub party: String,
    pub doc_no: String,
    pub doc_date: String,
    pub doc_type: String,
    pub pos: String,
    pub taxable: Paise,
    pub igst: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub cess: Paise,
    pub total: Paise,
    pub ledger: String,
    /// rate-wise plan from the bulk ledger map (P5); empty = one line with the default tax ledgers
    pub plan: Vec<crate::ledmap::MapLine>,
}
```

**How it works, part by part:**
1. `pub led: HashMap<String, String>` — maps a setting key (`led_out_igst`, `led_in_cgst`, `led_cess`, `led_roundoff` …) to the ledger name the client uses in Tally.
2. `pub fn l(&self, k: &str) -> String { self.led.get(k).cloned().unwrap_or_default() }` — the name for key `k`, or empty text. `.cloned()` copies the `String` out of the map.
3. `fy_range` — `self.fy.get(0..4)?.parse().ok()?` takes the first four characters of `2026-27` as the year, `?` leaves with `None` on any failure. `format!("{y}-04-01")` and `format!("{}-03-31", y + 1)` give the Indian financial year start and end as ISO text, which compares correctly as text.
4. `Check` — two lists of messages. Errors block posting; warnings are shown beside the row.
5. `DocIn` — copy of the fields the builder needs. `plan: Vec<crate::ledmap::MapLine>` — the rate-wise ledger plan made on the bulk ledger map screen (P5). Empty means "one line with the default ledgers".

### prototype/src/tally.rs: build_doc, part 1: checks (lines 167–206)

**Purpose:** `// refuse a sales or purchase document that is blank, outside the FY, inconsistent in GST, or does not add up`

**Flow:**
```text
 DocIn ──► party blank? ► error      ledger blank? ► error      date outside FY? ► error
        ──► IGST with CGST/SGST? ► error      CGST ≠ SGST (over 1 paisa)? ► error
        ──► GSTIN check digit bad? ► warning
        ──► inter-/intra-state vs tax heads? ► warning
        ──► total vs taxable + tax differs by more than ₹1? ► error
        ──► any error? ──yes──► (None, Check)
```

**Code (verbatim, lines 167–206 of prototype/src/tally.rs):**

```rust
pub fn build_doc(d: &DocIn, cfg: &Cfg) -> (Option<Voucher>, Check) {
    let mut ck = Check { errors: vec![], warnings: vec![] };
    if d.party.trim().is_empty() {
        ck.errors.push("Party name is blank".into());
    }
    if d.ledger.trim().is_empty() {
        ck.errors.push(format!("{} ledger is blank", if d.kind == "sales" { "Sales" } else { "Purchase" }));
    }
    if let Some((a, b)) = cfg.fy_range() {
        if d.doc_date < a || d.doc_date > b {
            ck.errors.push(format!("Date {} is outside FY {}", d.doc_date, cfg.fy));
        }
    }
    if d.igst > 0 && (d.cgst > 0 || d.sgst > 0) {
        ck.errors.push("Both IGST and CGST/SGST charged on one document".into());
    }
    if (d.cgst - d.sgst).abs() > 1 {
        ck.errors.push(format!("CGST {} and SGST {} differ", money(d.cgst), money(d.sgst)));
    }
    if !d.gstin.is_empty() && !crate::parse::gstin_ok(&d.gstin) {
        ck.warnings.push(format!("GSTIN {} fails the check digit", d.gstin));
    }
    let other_state = if d.kind == "purchase" { d.gstin.get(0..2).unwrap_or("").to_string() } else { d.pos.clone() };
    if !other_state.is_empty() && !cfg.client_state.is_empty() {
        let inter = other_state != cfg.client_state;
        if inter && (d.cgst > 0 || d.sgst > 0) {
            ck.warnings.push("Inter-state document carries CGST/SGST".into());
        }
        if !inter && d.igst > 0 {
            ck.warnings.push("Intra-state document carries IGST".into());
        }
    }
    let computed = d.taxable + d.igst + d.cgst + d.sgst + d.cess;
    let diff = d.total - computed;
    if diff.abs() > 100 {
        ck.errors.push(format!("Invoice value {} differs from taxable + tax {} by {}", money(d.total), money(computed), money(diff)));
    }
    if !ck.errors.is_empty() {
        return (None, ck);
    }
```

**How it works, part by part:**
1. `pub fn build_doc(d: &DocIn, cfg: &Cfg) -> (Option<Voucher>, Check)` — returns two things: the voucher (if it passed) and the list of messages. Both inputs are borrowed.
2. `ck.errors.push("Party name is blank".into());` — `.into()` makes a `String` from the literal.
3. `if let Some((a, b)) = cfg.fy_range() { if d.doc_date < a || d.doc_date > b {...} }` — a text comparison of ISO dates works because `YYYY-MM-DD` sorts in date order.
4. `(d.cgst - d.sgst).abs() > 1` — CGST and SGST must be equal, with one paisa of allowance.
5. `d.gstin.get(0..2).unwrap_or("").to_string()` — for a purchase, the supplier's state is the first two characters of the GSTIN. For a sale, the place of supply is used. This is compared with `cfg.client_state` to see whether the supply is inter-state (IGST) or intra-state (CGST+SGST). A mismatch is only a warning, because mixed cases exist, but the voucher is still built.
6. `let diff = d.total - computed; if diff.abs() > 100 { ... }` — 100 paise is ₹1. A larger difference stops the voucher. A smaller one is allowed and becomes a round-off line later.
7. `if !ck.errors.is_empty() { return (None, ck); }` — early exit with the messages.

### prototype/src/tally.rs: build_doc, part 2: direction and legs (lines 207–265)

**Purpose:** `// decide which side each ledger line falls on, and build the party, sales or purchase, and tax lines`

**Flow:**
```text
 total = taxable + taxes + diff        sign s = +1 invoice/debit note, −1 credit note
 sales:    type Sales / Credit Note / Debit Note;  party Dr, sales Cr, output tax Cr
 purchase: type Purchase / Debit Note (for a CRN); party Cr, purchase Dr, input tax Dr
 no plan ──► party leg, one ledger leg (taxable), one leg per tax head with a value
 plan    ──► check plan totals = document; one leg per ledger, same ledger added together
```

**Code (verbatim, lines 207–265 of prototype/src/tally.rs):**

```rust
    let total = computed + diff; // diff within ₹1 goes to round off
    // sign: +1 for an invoice/debit note that increases the document side, -1 for a credit note
    let s: i64 = if d.doc_type == "CRN" { -1 } else { 1 };
    let (vtype, party_dr, line_dr, tax_dr, tl) = if d.kind == "sales" {
        let vt = match d.doc_type.as_str() {
            "CRN" => "Credit Note",
            "DBN" => "Debit Note",
            _ => "Sales",
        };
        (vt, s, -s, -s, ("led_out_igst", "led_out_cgst", "led_out_sgst"))
    } else {
        let vt = match d.doc_type.as_str() {
            "CRN" => "Debit Note",
            _ => "Purchase",
        };
        (vt, -s, s, s, ("led_in_igst", "led_in_cgst", "led_in_sgst"))
    };
    let mut legs = vec![Leg { ledger: d.party.clone(), dr: party_dr * total, bill: Some(d.doc_no.clone()), cc: None }];
    if d.plan.is_empty() {
        legs.push(Leg { ledger: d.ledger.clone(), dr: line_dr * d.taxable, bill: None, cc: None });
        for (amt, key) in [(d.igst, tl.0), (d.cgst, tl.1), (d.sgst, tl.2), (d.cess, "led_cess")] {
            if amt != 0 {
                legs.push(Leg { ledger: cfg.l(key), dr: tax_dr * amt, bill: None, cc: None });
            }
        }
    } else {
        let p = &d.plan;
        let sum = p.iter().fold((0, 0, 0, 0, 0), |a, x| (a.0 + x.taxable, a.1 + x.igst, a.2 + x.cgst, a.3 + x.sgst, a.4 + x.cess));
        if sum != (d.taxable, d.igst, d.cgst, d.sgst, d.cess) {
            ck.errors.push("Rate-wise ledger plan no longer matches the document: apply the ledger map again (P5)".into());
            return (None, ck);
        }
        // one leg per ledger: lines of the same ledger are added together, in the order first seen
        let mut add = |ledger: String, amt: Paise| {
            if amt == 0 {
                return;
            }
            match legs.iter_mut().skip(1).find(|l| l.ledger.eq_ignore_ascii_case(&ledger)) {
                Some(l) => l.dr += amt,
                None => legs.push(Leg { ledger, dr: amt, bill: None, cc: None }),
            }
        };
        for x in p {
            if x.ledger.trim().is_empty() {
                ck.errors.push(format!("No ledger for the {}% {} line", x.rate, x.supply));
            }
            add(x.ledger.clone(), line_dr * x.taxable);
        }
        let pick = |own: &str, key: &str| if own.trim().is_empty() { cfg.l(key) } else { own.to_string() };
        for x in p {
            add(pick(&x.led_igst, tl.0), tax_dr * x.igst);
            add(pick(&x.led_cgst, tl.1), tax_dr * x.cgst);
            add(pick(&x.led_sgst, tl.2), tax_dr * x.sgst);
            add(pick(&x.led_cess, "led_cess"), tax_dr * x.cess);
        }
        if !ck.errors.is_empty() {
            return (None, ck);
        }
    }
```

**How it works, part by part:**
1. `let s: i64 = if d.doc_type == "CRN" { -1 } else { 1 };` — a credit note reverses every side.
2. `let (vtype, party_dr, line_dr, tax_dr, tl) = if d.kind == "sales" { ... } else { ... };` — one `if` returns a five-part tuple. For sales: the party is debited (`s`), the sales ledger and output tax are credited (`-s`). For purchases the signs are the other way round. A purchase credit note becomes a Tally `Debit Note`. `tl` holds the three setting keys for the IGST, CGST and SGST ledgers.
3. `let mut legs = vec![Leg { ledger: d.party.clone(), dr: party_dr * total, bill: Some(d.doc_no.clone()), cc: None }];` — the first leg is always the party, for the full invoice value, with the bill reference.
4. `for (amt, key) in [(d.igst, tl.0), (d.cgst, tl.1), (d.sgst, tl.2), (d.cess, "led_cess")] { if amt != 0 { ... } }` — a loop over an array of tuples. A tax head with no value gets no line. `cfg.l(key)` supplies the ledger name.
5. `let sum = p.iter().fold((0, 0, 0, 0, 0), |a, x| (a.0 + x.taxable, ...));` — `fold` starts with five zeros and adds each plan line into the tuple. If the plan does not equal the document, the voucher is refused with the message "apply the ledger map again (P5)". This protects against a plan that has gone stale after the document changed.
6. `let mut add = |ledger: String, amt: Paise| { ... };` — a closure that changes `legs`. `legs.iter_mut().skip(1).find(|l| l.ledger.eq_ignore_ascii_case(&ledger))` looks for a line (after the party line) with the same ledger, ignoring case, and adds to it; otherwise it pushes a new leg. This is how "Sales 5%" and "Sales 18%" lines stay separate, while two lines for the same ledger merge.
7. `let pick = |own: &str, key: &str| if own.trim().is_empty() { cfg.l(key) } else { own.to_string() };` — the plan may name its own tax ledgers (for example Output CGST 9%); otherwise the default from settings is used.
8. `ck.errors.push(format!("No ledger for the {}% {} line", x.rate, x.supply))` — a plan line without a ledger is an error.

**To change it safely:**
- The plan path is the bulk ledger map (P5); test it with a document that has two rates. `sales_credit_note_reverses` covers the sign logic.

### prototype/src/tally.rs: build_doc, part 3: round off and final balance (lines 266–283)

**Purpose:** `// add a round-off line for a difference under one rupee, build the voucher, and refuse it if it does not balance`

**Flow:**
```text
 diff ≠ 0 ──► Round Off ledger leg (line_dr × diff)
 Voucher { type, date, number (sales only), reference, party, narration "Inv … | GSTIN … | via VoucherFlow", legs }
 balance ≠ 0 ──► error "Voucher does not balance" ──► (None, ck)
 else ──► (Some(voucher), ck)
```

**Code (verbatim, lines 266–283 of prototype/src/tally.rs):**

```rust
    if diff != 0 {
        legs.push(Leg { ledger: cfg.l("led_roundoff"), dr: line_dr * diff, bill: None, cc: None });
    }
    let v = Voucher {
        vtype: vtype.into(),
        date: d.doc_date.clone(),
        number: if d.kind == "sales" { d.doc_no.clone() } else { String::new() },
        reference: d.doc_no.clone(),
        party: d.party.clone(),
        narration: format!("{} {} dt {} | GSTIN {} | via VoucherFlow", if d.kind == "sales" { "Inv" } else { "Supplier inv" }, d.doc_no, d.doc_date, if d.gstin.is_empty() { "-" } else { &d.gstin }),
        legs,
    };
    if v.balance() != 0 {
        ck.errors.push(format!("Voucher does not balance by {}", money(v.balance())));
        return (None, ck);
    }
    (Some(v), ck)
}
```

**How it works, part by part:**
1. `if diff != 0 { legs.push(Leg { ledger: cfg.l("led_roundoff"), dr: line_dr * diff, ... }); }` — the party leg carries the full invoice value, so the small difference goes to a Round Off ledger on the side of the sales or purchase line.
2. `number: if d.kind == "sales" { d.doc_no.clone() } else { String::new() }` — for sales the voucher number is the invoice number. For purchases the number is left empty so Tally numbers it, and the supplier's number goes in `reference`.
3. `format!("{} {} dt {} | GSTIN {} | via VoucherFlow", ...)` — the narration. `if d.gstin.is_empty() { "-" } else { &d.gstin }` shows a dash for a missing GSTIN. The `via VoucherFlow` tail is also what the read-back test can match.
4. `if v.balance() != 0 { ... return (None, ck); }` — last safety net. The sum of all lines must be exactly zero.
5. `(Some(v), ck)` — success. The caller sends `v.to_xml()` wrapped in `envelope_vouchers`.

**To change it safely:**
- Narration text is part of the golden files. Changing it needs a deliberate golden re-record (delete the golden file and run the test).

### prototype/src/tally.rs: BankIn and build_bank, part 1: checks (lines 285–331)

**Purpose:** `// refuse a bank row that has no real ledger, wrong split totals, a bad date, or the wrong side for its voucher type`

**Flow:**
```text
 BankIn { account, date, narration, reference, debit, credit, ledger, voucher type, splits[] }
 no split and ledger blank / Suspense / "(Split)" ──► error
 splits: sum ≠ row amount ──► error;  a split with no ledger ──► error
 bank ledger blank ──► error;  date outside FY ──► error;  both or neither of debit and credit ──► error
 Payment with a deposit, or Receipt with a withdrawal ──► error
```

**Code (verbatim, lines 285–331 of prototype/src/tally.rs):**

```rust
pub struct BankIn {
    pub account: String,
    pub date: String,
    pub narr: String,
    pub reference: String,
    pub debit: Paise,
    pub credit: Paise,
    pub ledger: String,
    pub vtype: String,
    /// split lines (ledger, amount, cost centre); empty when the row has one ledger
    pub splits: Vec<(String, Paise, String)>,
}

pub fn build_bank(b: &BankIn, cfg: &Cfg) -> (Option<Voucher>, Check) {
    let mut ck = Check { errors: vec![], warnings: vec![] };
    if b.splits.is_empty() && (b.ledger.is_empty() || b.ledger.eq_ignore_ascii_case("suspense") || b.ledger == "(Split)") {
        ck.errors.push("Ledger is Suspense or blank".into());
    }
    if !b.splits.is_empty() {
        let sum: Paise = b.splits.iter().map(|x| x.1).sum();
        if sum != b.debit.max(b.credit) {
            ck.errors.push(format!("Split lines add up to {} but the row is {}", money(sum), money(b.debit.max(b.credit))));
        }
        if b.splits.iter().any(|x| x.0.is_empty() || x.0.eq_ignore_ascii_case("suspense")) {
            ck.errors.push("A split line has no ledger".into());
        }
    }
    if b.account.is_empty() {
        ck.errors.push("Bank ledger name is blank".into());
    }
    if let Some((a, z)) = cfg.fy_range() {
        if b.date < a || b.date > z {
            ck.errors.push(format!("Date {} is outside FY {}", b.date, cfg.fy));
        }
    }
    if (b.debit > 0) == (b.credit > 0) {
        ck.errors.push("Row must have either a withdrawal or a deposit".into());
    }
    let vt = if b.vtype.is_empty() { if b.debit > 0 { "Payment" } else { "Receipt" } } else { b.vtype.as_str() };
    if vt == "Payment" && b.credit > 0 {
        ck.errors.push("A deposit cannot be a Payment voucher".into());
    }
    if vt == "Receipt" && b.debit > 0 {
        ck.errors.push("A withdrawal cannot be a Receipt voucher".into());
    }
    if !ck.errors.is_empty() {
        return (None, ck);
```

**How it works, part by part:**
1. `pub splits: Vec<(String, Paise, String)>` — a list of tuples (ledger, amount, cost centre). A cheque split between two divisions has two entries. The comment says empty means one ledger.
2. `b.ledger.eq_ignore_ascii_case("suspense")` — a row left in Suspense can never be posted. This forces the user to classify it.
3. `b.splits.iter().map(|x| x.1).sum()` — `x.1` is the second item of the tuple. The type `Paise` is written on the left so `sum` knows what to produce.
4. `b.debit.max(b.credit)` — the row amount: one of the two is zero, so the larger is the amount.
5. `(b.debit > 0) == (b.credit > 0)` — true when both are positive or both are zero; either way the row is wrong. It is a compact way to say "exactly one".
6. `let vt = if b.vtype.is_empty() { if b.debit > 0 { "Payment" } else { "Receipt" } } else { b.vtype.as_str() };` — the default voucher type follows the direction.

### prototype/src/tally.rs: build_bank, part 2: legs and voucher (lines 332–359)

**Purpose:** `// build the other-side lines and the bank line with opposite signs, ordering them as Tally lists them`

**Flow:**
```text
 withdrawal: other ledgers Dr (+), bank Cr (−)    ──► other legs first, bank last
 deposit:    bank Dr (+), other ledgers Cr (−)    ──► bank first, other legs after
 Voucher { type, date, no number, reference, no party, narration "<narration> | via VoucherFlow", legs }
```

**Code (verbatim, lines 332–359 of prototype/src/tally.rs):**

```rust
    }
    let amt = b.debit.max(b.credit);
    let sign = if b.debit > 0 { 1 } else { -1 };
    let mut others: Vec<Leg> = if b.splits.is_empty() {
        vec![Leg { ledger: b.ledger.clone(), dr: sign * amt, bill: None, cc: None }]
    } else {
        b.splits.iter().map(|(l, a, cc)| Leg { ledger: l.clone(), dr: sign * a, bill: None, cc: Some(cc.clone()).filter(|x| !x.is_empty()) }).collect()
    };
    let bank_leg = Leg { ledger: b.account.clone(), dr: -sign * amt, bill: None, cc: None };
    let legs = if b.debit > 0 {
        others.push(bank_leg);
        others
    } else {
        let mut v = vec![bank_leg];
        v.extend(others);
        v
    };
    let v = Voucher {
        vtype: vt.into(),
        date: b.date.clone(),
        number: String::new(),
        reference: b.reference.clone(),
        party: String::new(),
        narration: format!("{} | via VoucherFlow", b.narr),
        legs,
    };
    (Some(v), ck)
}
```

**How it works, part by part:**
1. `let sign = if b.debit > 0 { 1 } else { -1 };` — a withdrawal debits the other ledger (+) and credits the bank (−).
2. `others` — either one leg with the row's ledger, or one leg per split. `Some(cc.clone()).filter(|x| !x.is_empty())` makes an empty cost centre into `None`.
3. `let bank_leg = Leg { ledger: b.account.clone(), dr: -sign * amt, ... };` — the bank line is the mirror image.
4. `let legs = if b.debit > 0 { others.push(bank_leg); others } else { let mut v = vec![bank_leg]; v.extend(others); v };` — `if` returns a list. For a payment the bank line goes last; for a receipt it goes first. `v.extend(others)` appends one list to another.
5. The voucher has no number (Tally numbers it) and no party. The narration carries the bank text and `| via VoucherFlow`.

**To change it safely:**
- `split_payment_has_one_line_per_division` and `bank_payment` test this. The golden file `bank_payment.xml` fixes the XML.

### prototype/src/tally.rs: Resp, decode, host_allowed, utf16le, post_raw (lines 363–410)

**Purpose:** `// send one XML body to Tally over HTTP, only to this PC or a private network address, in UTF-16 if asked`

**Flow:**
```text
 host ──► localhost or private/loopback IPv4? ──no──► error "Tally host must be this PC or the office network"
        │yes
        ▼
 body ──► UTF-16LE with BOM (if utf16)  or UTF-8 ──► HTTP POST http://host:port  (3 s connect limit, set total limit)
        ──► cannot connect? ► message starting "CONNECT:"   other error ► message
        ──► read all bytes ──► decode (UTF-16 BOM or UTF-8) ──► text
```

**Code (verbatim, lines 363–410 of prototype/src/tally.rs):**

```rust
#[derive(Debug, Default, serde::Serialize)]
pub struct Resp {
    pub created: i64,
    pub altered: i64,
    pub errors: i64,
    pub exceptions: i64,
    pub line_error: String,
    pub raw: String,
}

pub fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = bytes[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(bytes).to_string()
}

/// Tally answers only on this PC or the office network: loopback or a private IPv4 address.
pub fn host_allowed(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().map(|ip| ip.is_loopback() || ip.is_private()).unwrap_or(false)
}

/// Body as UTF-16LE with a byte-order mark. Tally's own default; some builds mis-read rupee signs
/// and Indian-language ledger names when sent UTF-8.
pub fn utf16le(body: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in body.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

pub fn post_raw(host: &str, port: &str, body: &str, timeout_s: u64, utf16: bool) -> Result<String, String> {
    if !host_allowed(host) {
        return Err("Tally host must be this PC or the office network".into());
    }
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).timeout(Duration::from_secs(timeout_s)).build();
    let req = agent.post(&format!("http://{host}:{port}"));
    let sent = if utf16 { req.set("Content-Type", "text/xml; charset=utf-16").send_bytes(&utf16le(body)) } else { req.set("Content-Type", "text/xml; charset=utf-8").send_string(body) };
    let resp = sent.map_err(|e| match &e {
        ureq::Error::Transport(t) if matches!(t.kind(), ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Dns) => format!("CONNECT: {e}"),
        _ => format!("{e}"),
    })?;
    let mut buf = vec![];
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).map_err(|e| e.to_string())?;
    Ok(decode(&buf))
}
```

**How it works, part by part:**
1. `#[derive(Debug, Default, serde::Serialize)] pub struct Resp` — counts of created, altered, errors and exceptions, the first error text, and the first 2,000 characters of the raw answer for the log.
2. `decode(bytes)` — `bytes.starts_with(&[0xFF, 0xFE])` is the UTF-16 little-endian byte-order mark. `bytes[2..].chunks(2)` takes two bytes at a time, `u16::from_le_bytes([c[0], c[1]])` joins them into a 16-bit unit, and `String::from_utf16_lossy` makes text. Otherwise it is read as UTF-8.
3. `host_allowed` — `host.parse::<std::net::Ipv4Addr>()` turns text into an address if it is one. `ip.is_loopback() || ip.is_private()` accepts `127.x`, `10.x`, `172.16–31.x`, `192.168.x`. The test `host_check_is_strict` shows what is refused: names like `10.evil.com` or `192.168.1.20.nip.io`, because they do not parse as a plain address. This is a safety rule: the program never sends books to the internet.
4. `utf16le` — starts the vector with the two BOM bytes `0xFF, 0xFE`, then `body.encode_utf16()` gives 16-bit units and `u.to_le_bytes()` gives two bytes each, low byte first. The doc comment says why: some Tally builds misread the rupee sign and Indian-language names when sent UTF-8.
5. `post_raw(...)` — `ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).timeout(Duration::from_secs(timeout_s)).build()` sets limits. `agent.post(&format!("http://{host}:{port}"))` starts a request.
6. `let sent = if utf16 { req.set("Content-Type", "text/xml; charset=utf-16").send_bytes(&utf16le(body)) } else { req.set(...).send_string(body) };` — an `if` that returns the result of sending. The `Content-Type` header tells Tally the encoding.
7. `sent.map_err(|e| match &e { ureq::Error::Transport(t) if matches!(t.kind(), ConnectionFailed | Dns) => format!("CONNECT: {e}"), _ => format!("{e}") })?` — a connection failure gets the prefix `CONNECT:`. Callers in `main.rs` and `v5.rs` test `e.starts_with("CONNECT")` to learn that Tally is not running, as opposed to Tally refusing a voucher.
8. `std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf)` — reads the whole answer into `buf`; `Ok(decode(&buf))` returns text.

**To change it safely:**
- Test `host_check_is_strict` and `utf16_body_has_bom_and_round_trips` cover the two safety-relevant parts.
- Do not widen `host_allowed` to names. A name can resolve to any address.

### prototype/src/tally.rs: tag_num, parse_resp, collection_req, companies, ledgers (lines 412–456)

**Purpose:** `// read Tally's answer to an import, and ask Tally for its company and ledger lists`

**Flow:**
```text
 answer text ──► CREATED, ALTERED, ERRORS, EXCEPTIONS numbers + every LINEERROR text (unescaped, joined "; ")
 collection request: ENVELOPE (Export, Type Collection, ID) + TDL COLLECTION (type, fields to fetch)
 companies ──► <COMPANY NAME="..."> list         ledgers ──► (<LEDGER NAME="...">, <PARENT>, GSTIN)
```

**Code (verbatim, lines 412–456 of prototype/src/tally.rs):**

```rust
fn tag_num(s: &str, tag: &str) -> i64 {
    let re = Regex::new(&format!("<{tag}>\\s*(-?\\d+)\\s*</{tag}>")).unwrap();
    re.captures(s).and_then(|c| c[1].parse().ok()).unwrap_or(0)
}

pub fn parse_resp(raw: &str) -> Resp {
    let le = Regex::new(r"(?s)<LINEERROR>(.*?)</LINEERROR>").unwrap();
    Resp {
        created: tag_num(raw, "CREATED"),
        altered: tag_num(raw, "ALTERED"),
        errors: tag_num(raw, "ERRORS"),
        exceptions: tag_num(raw, "EXCEPTIONS"),
        line_error: le.captures_iter(raw).map(|c| unxe(c[1].trim())).collect::<Vec<_>>().join("; "),
        raw: raw.chars().take(2000).collect(),
    }
}

fn collection_req(id: &str, typ: &str, fetch: &str, company: &str) -> String {
    let comp = if company.is_empty() { String::new() } else { format!("<SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>", xe(company)) };
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>{id}</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>{comp}</STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME=\"{id}\" ISMODIFY=\"No\"><TYPE>{typ}</TYPE><FETCH>{fetch}</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"
    )
}

pub fn companies(host: &str, port: &str, utf16: bool) -> Result<Vec<String>, String> {
    let raw = post_raw(host, port, &collection_req("VFCompanies", "Company", "NAME", ""), 15, utf16)?;
    let re = Regex::new(r#"<COMPANY NAME="([^"]+)""#).unwrap();
    let mut v: Vec<String> = re.captures_iter(&raw).map(|c| unxe(&c[1])).collect();
    v.dedup();
    Ok(v)
}

/// Ledgers in the company: (name, parent group, GSTIN). The GSTIN is empty for a ledger without one.
pub fn ledgers(host: &str, port: &str, company: &str, utf16: bool) -> Result<Vec<(String, String, String)>, String> {
    let raw = post_raw(host, port, &collection_req("VFLedgers", "Ledger", "NAME,PARENT,PARTYGSTIN,GSTREGISTRATIONNUMBER,LEDGSTREGDETAILS.LIST", company), 60, utf16)?;
    let re = Regex::new(r#"(?s)<LEDGER NAME="([^"]+)"[^>]*>(.*?)</LEDGER>"#).unwrap();
    let pr = Regex::new(r"<PARENT[^>]*>([^<]*)</PARENT>").unwrap();
    Ok(re
        .captures_iter(&raw)
        .map(|c| {
            let parent = pr.captures(&c[2]).map(|p| unxe(&p[1])).unwrap_or_default();
            (unxe(&c[1]), parent, ledger_gstin(&c[2]))
        })
        .collect())
}
```

**How it works, part by part:**
1. `Regex::new(&format!("<{tag}>\\s*(-?\\d+)\\s*</{tag}>"))` — builds a pattern for one tag, such as `<CREATED> 1 </CREATED>`. `\\s*` allows spaces, `(-?\\d+)` captures a whole number. `re.captures(s).and_then(|c| c[1].parse().ok()).unwrap_or(0)` returns that number or 0.
2. `parse_resp` — Tally answers an import with `<CREATED>`, `<ALTERED>`, `<ERRORS>`, `<EXCEPTIONS>`. `(?s)<LINEERROR>(.*?)</LINEERROR>` uses `(?s)` so `.` matches line breaks and `.*?` takes the shortest match. Messages such as `Ledger &apos;X&apos; does not exist!` are unescaped with `unxe`. `raw.chars().take(2000).collect()` keeps a short copy.
3. `collection_req` — an `Export` request of type `Collection`. Inside `TDL` (Tally's own definition language) it defines a collection with `<TYPE>` (Company, Ledger) and `<FETCH>` (fields). `$$SysName:XML` asks for XML output. The `{comp}` part is blank when no company is given.
4. `companies` — fetches company names; `v.dedup()` removes neighbouring repeats.
5. `ledgers` — the pattern `(?s)<LEDGER NAME="([^"]+)"[^>]*>(.*?)</LEDGER>` captures the name and the body, then a second pattern finds `<PARENT>` in the body, and `ledger_gstin` reads the GSTIN (Part 8). The request now also fetches `PARTYGSTIN`, `GSTREGISTRATIONNUMBER` and `LEDGSTREGDETAILS.LIST`. The result is a list of (ledger name, group, GSTIN), used to check masters before posting, to feed the learning library and to name documents by GSTIN.

**To change it safely:**
- Test `response` shows both a clean and a failed answer. Read the first error text on the screen before changing counts.

### prototype/src/tally.rs: TallyVch, vouchers_req, parse_vouchers, vouchers, find_voucher (lines 466–534)

**Purpose:** `// read vouchers back from Tally and match each one to what was posted`

**Flow:**
```text
 company, from, to ──► Export Collection "VFVouchers" (Voucher; fields Date, number, type, reference, narration, ledger names and amounts)
 answer ──► every <VOUCHER> ──► header fields + every ALLLEDGERENTRIES.LIST / LEDGERENTRIES.LIST (ledger, amount)
 find_voucher: same date, same type, same debit total, and the same number, reference or narration
```

**Code (verbatim, lines 466–534 of prototype/src/tally.rs):**

```rust
/// A voucher as Tally holds it, read back over XML.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct TallyVch {
    pub date: String,
    pub number: String,
    pub vtype: String,
    pub reference: String,
    pub narration: String,
    /// (ledger, amount in paise; Tally sign: negative = debit)
    pub entries: Vec<(String, Paise)>,
}

impl TallyVch {
    /// Debit total in paise.
    pub fn amount(&self) -> Paise {
        self.entries.iter().filter(|e| e.1 < 0).map(|e| -e.1).sum()
    }
}

/// Vouchers in a date range, read with an inline TDL collection. Voucher collections follow the
/// period in SVFROMDATE and SVTODATE; filtering is done here, not in TDL, to keep the request plain.
pub fn vouchers_req(company: &str, from: &str, to: &str) -> String {
    let comp = if company.is_empty() { String::new() } else { format!("<SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>", xe(company)) };
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>VFVouchers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>{comp}<SVFROMDATE>{f}</SVFROMDATE><SVTODATE>{t}</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME=\"VFVouchers\" ISMODIFY=\"No\"><TYPE>Voucher</TYPE><FETCH>Date, VoucherNumber, VoucherTypeName, Reference, Narration, AllLedgerEntries.LedgerName, AllLedgerEntries.Amount</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
        f = crate::parse::tally_date(from),
        t = crate::parse::tally_date(to)
    )
}

fn amt_tally(x: &str) -> Paise {
    crate::parse::amt(x.trim()).unwrap_or(0)
}

pub fn parse_vouchers(raw: &str) -> Vec<TallyVch> {
    let vr = Regex::new(r"(?s)<VOUCHER\b[^>]*>(.*?)</VOUCHER>").unwrap();
    let er = Regex::new(r"(?s)<(ALLLEDGERENTRIES|LEDGERENTRIES)\.LIST\b[^>]*>(.*?)</(ALLLEDGERENTRIES|LEDGERENTRIES)\.LIST>").unwrap();
    let tag = |s: &str, t: &str| Regex::new(&format!(r"(?s)<{t}\b[^>]*>(.*?)</{t}>")).unwrap().captures(s).map(|c| unxe(c[1].trim())).unwrap_or_default();
    vr.captures_iter(raw)
        .map(|c| {
            let body = &c[1];
            let head = er.replace_all(body, "");
            let d = tag(&head, "DATE");
            TallyVch {
                date: if d.len() == 8 { format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8]) } else { d },
                number: tag(&head, "VOUCHERNUMBER"),
                vtype: tag(&head, "VOUCHERTYPENAME"),
                reference: tag(&head, "REFERENCE"),
                narration: tag(&head, "NARRATION"),
                entries: er.captures_iter(body).map(|e| (tag(&e[2], "LEDGERNAME"), amt_tally(&tag(&e[2], "AMOUNT")))).collect(),
            }
        })
        .collect()
}

pub fn vouchers(host: &str, port: &str, company: &str, from: &str, to: &str, utf16: bool) -> Result<Vec<TallyVch>, String> {
    let raw = post_raw(host, port, &vouchers_req(company, from, to), 120, utf16)?;
    Ok(parse_vouchers(&raw))
}

/// Read-back match: same type, same debit total, and the same number, reference or narration.
pub fn find_voucher<'a>(list: &'a [TallyVch], v: &Voucher) -> Option<&'a TallyVch> {
    list.iter().find(|t| {
        t.date == v.date
            && t.vtype.eq_ignore_ascii_case(&v.vtype)
            && t.amount() == v.amount()
            && ((!v.number.is_empty() && t.number == v.number) || (!v.reference.is_empty() && t.reference == v.reference) || (!v.narration.is_empty() && t.narration == v.narration))
    })
}
```

**How it works, part by part:**
1. `pub entries: Vec<(String, Paise)>` — ledger and amount, with Tally's sign (negative = debit), as the comment says. `amount()` adds the negative ones and flips the sign: `.filter(|e| e.1 < 0).map(|e| -e.1).sum()`. This is the same total as `Voucher::amount()` on the posting side.
2. `vouchers_req` — voucher collections follow the period in `SVFROMDATE` and `SVTODATE`, written with `tally_date`. The doc comment says filtering is done here in Rust, not in TDL.
3. `parse_vouchers` — three patterns: whole `VOUCHER` blocks, `ALLLEDGERENTRIES.LIST` or `LEDGERENTRIES.LIST` blocks (older and newer names), and a small closure `tag` that builds a pattern for any tag name and unescapes the text.
4. `let head = er.replace_all(body, "");` — removes all ledger-entry blocks, so that a `<DATE>` or `<NARRATION>` inside an entry is not mistaken for the voucher's own.
5. `date: if d.len() == 8 { format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8]) } else { d }` — `yyyymmdd` back to ISO. `&d[0..4]` is a slice of text.
6. `entries: er.captures_iter(body).map(|e| (tag(&e[2], "LEDGERNAME"), amt_tally(&tag(&e[2], "AMOUNT")))).collect()` — a list of (ledger, amount) from each entry block.
7. `find_voucher<'a>(list: &'a [TallyVch], v: &Voucher) -> Option<&'a TallyVch>` — returns a borrow from the list, so the lifetime `'a` ties the result to `list`. `list.iter().find(|t| ...)` returns the first match. The date, voucher type (ignoring case) and debit total must be equal, and one of number, reference or narration must also be equal. Because the narration includes the invoice number, a match is reliable.

**To change it safely:**
- The post-and-verify step relies on `find_voucher`. Test `read_back_parses_collection` builds a voucher, parses a sample Tally answer and finds it.

### prototype/src/tally.rs: tests (lines 536–673)

**Purpose:** `// prove the sign rule, balances, round off, refusals, split lines, Tally answers, golden XML, host rule and UTF-16`

**Flow:**
```text
 cfg() + doc() helpers ──► build_doc / build_bank ──► voucher ──► to_xml
 tests: purchase input tax debited ─ sales credit note reverses ─ round off ≤ ₹1 ─ refuses bad documents
        split payment (two cost centres) ─ bank payment ─ response parse ─ read-back parse
        party master ─ golden XML files ─ host rule ─ UTF-16 round trip
```

**Code (verbatim, lines 536–673 of prototype/src/tally.rs):**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    fn cfg() -> Cfg {
        let mut led = HashMap::new();
        for (k, v) in crate::db::META_DEFAULTS {
            led.insert(k.to_string(), v.to_string());
        }
        Cfg { fy: "2026-27".into(), client_state: "33".into(), led }
    }
    fn doc(kind: &str) -> DocIn {
        DocIn { kind: kind.into(), gstin: "33AABCS1429B1ZB".into(), party: "Shree Lakshmi Cotton".into(), doc_no: "SLC/101".into(), doc_date: "2026-04-18".into(), doc_type: "INV".into(), pos: "33".into(), taxable: 10000000, igst: 0, cgst: 900000, sgst: 900000, cess: 0, total: 11800000, ledger: "Purchases".into(), plan: vec![] }
    }
    #[test]
    fn purchase_balances_with_input_tax_debited() {
        let (v, ck) = build_doc(&doc("purchase"), &cfg());
        assert!(ck.errors.is_empty(), "{:?}", ck.errors);
        let v = v.unwrap();
        assert_eq!(v.balance(), 0);
        assert_eq!(v.vtype, "Purchase");
        let tax: Vec<&Leg> = v.legs.iter().filter(|l| l.ledger.starts_with("Input")).collect();
        assert!(tax.iter().all(|l| l.dr > 0), "input tax must be debited");
        assert!(v.legs[0].dr < 0, "supplier must be credited");
        let x = v.to_xml();
        assert!(x.contains("<LEDGERNAME>Input CGST</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-9000.00</AMOUNT>"));
    }
    #[test]
    fn sales_credit_note_reverses() {
        let mut d = doc("sales");
        d.doc_type = "CRN".into();
        d.ledger = "Sales".into();
        let (v, ck) = build_doc(&d, &cfg());
        assert!(ck.errors.is_empty());
        let v = v.unwrap();
        assert_eq!(v.vtype, "Credit Note");
        assert!(v.legs[0].dr < 0, "customer credited on a credit note");
        assert_eq!(v.balance(), 0);
    }
    #[test]
    fn round_off_within_one_rupee() {
        let mut d = doc("purchase");
        d.total = 11800040;
        let (v, ck) = build_doc(&d, &cfg());
        assert!(ck.errors.is_empty());
        let v = v.unwrap();
        assert_eq!(v.balance(), 0);
        assert!(v.legs.iter().any(|l| l.ledger == "Round Off" && l.dr == 40));
    }
    #[test]
    fn refuses_bad_documents() {
        let mut d = doc("purchase");
        d.total = 11900000;
        assert!(build_doc(&d, &cfg()).0.is_none());
        let mut d = doc("purchase");
        d.igst = 100;
        assert!(build_doc(&d, &cfg()).0.is_none());
        let mut d = doc("purchase");
        d.doc_date = "2026-03-31".into();
        assert!(build_doc(&d, &cfg()).0.is_none());
    }
    #[test]
    fn split_payment_has_one_line_per_division() {
        let cfg = Cfg { fy: "2026-27".into(), client_state: "33".into(), led: Default::default() };
        let mut b = BankIn { account: "HDFC Bank CA 4471".into(), date: "2026-04-12".into(), narr: "CHQ 1021 SHREE LAKSHMI".into(), reference: "1021".into(), debit: 10000000, credit: 0, ledger: "(Split)".into(), vtype: "Payment".into(), splits: vec![("Shree Lakshmi Cotton".into(), 6000000, "Spinning".into()), ("Shree Lakshmi Cotton".into(), 4000000, "Weaving".into())] };
        let (v, ck) = build_bank(&b, &cfg);
        assert!(ck.errors.is_empty(), "{:?}", ck.errors);
        let v = v.unwrap();
        assert_eq!(v.legs.len(), 3);
        assert_eq!(v.balance(), 0);
        let x = v.to_xml();
        assert!(x.contains("<COSTCENTREALLOCATIONS.LIST><NAME>Spinning</NAME><AMOUNT>-60000.00</AMOUNT>"));
        b.splits[1].1 = 3999999;
        assert!(!build_bank(&b, &cfg).1.errors.is_empty());
    }
    #[test]
    fn bank_payment() {
        let b = BankIn { account: "HDFC Bank CA 4471".into(), date: "2026-04-12".into(), narr: "UPI rent".into(), reference: "".into(), debit: 8500000, credit: 0, ledger: "Rent".into(), vtype: "Payment".into(), splits: vec![] };
        let (v, _) = build_bank(&b, &cfg());
        let v = v.unwrap();
        assert_eq!(v.balance(), 0);
        assert!(v.to_xml().contains("<LEDGERNAME>Rent</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-85000.00</AMOUNT>"));
    }
    #[test]
    fn response() {
        let r = parse_resp("<RESPONSE><CREATED>1</CREATED><ALTERED>0</ALTERED><ERRORS>0</ERRORS></RESPONSE>");
        assert_eq!((r.created, r.errors), (1, 0));
        let r = parse_resp("<RESPONSE><CREATED>0</CREATED><ERRORS>1</ERRORS><LINEERROR>Ledger &apos;X&apos; does not exist!</LINEERROR></RESPONSE>");
        assert_eq!(r.line_error, "Ledger 'X' does not exist!");
    }
    #[test]
    fn read_back_parses_collection() {
        let raw = "<ENVELOPE><BODY><DATA><COLLECTION><VOUCHER REMOTEID=\"x\" VCHTYPE=\"Purchase\"><DATE TYPE=\"Date\">20260418</DATE><VOUCHERTYPENAME>Purchase</VOUCHERTYPENAME><VOUCHERNUMBER>12</VOUCHERNUMBER><REFERENCE>SLC/101</REFERENCE><NARRATION>x</NARRATION><ALLLEDGERENTRIES.LIST><LEDGERNAME>Shree Lakshmi Cotton</LEDGERNAME><AMOUNT>118000.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Purchases</LEDGERNAME><AMOUNT>-100000.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Input CGST</LEDGERNAME><AMOUNT>-9000.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Input SGST</LEDGERNAME><AMOUNT>-9000.00</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
        let v = parse_vouchers(raw);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].date.as_str(), v[0].reference.as_str(), v[0].amount()), ("2026-04-18", "SLC/101", 11800000));
        let (mine, _) = build_doc(&doc("purchase"), &cfg());
        assert!(find_voucher(&v, &mine.unwrap()).is_some());
    }
    #[test]
    fn party_master_has_gst_details() {
        let x = party_master_xml("Gokul & Co", "Sundry Debtors", "33AAGFG1102N1ZR", "33");
        assert!(x.contains("<LEDSTATENAME>Tamil Nadu</LEDSTATENAME>") && x.contains("<GSTIN>33AAGFG1102N1ZR</GSTIN>") && x.contains("Gokul &amp; Co"));
        assert!(party_master_xml("Walk-in", "Sundry Debtors", "", "33").contains("Unregistered"));
    }
    #[test]
    fn golden_vouchers_unchanged() {
        // Golden files: the exact XML sent to Tally. A change here is a change in what reaches the books.
        let (p, _) = build_doc(&doc("purchase"), &cfg());
        let mut d = doc("sales");
        d.ledger = "Sales".into();
        d.doc_no = "MAC/0412".into();
        let (sv, _) = build_doc(&d, &cfg());
        let b = BankIn { account: "HDFC Bank CA 4471".into(), date: "2026-04-12".into(), narr: "UPI rent".into(), reference: "".into(), debit: 8500000, credit: 0, ledger: "Rent".into(), vtype: "Payment".into(), splits: vec![] };
        let (bv, _) = build_bank(&b, &cfg());
        for (name, x) in [("purchase", p.unwrap().to_xml()), ("sales", sv.unwrap().to_xml()), ("bank_payment", bv.unwrap().to_xml())] {
            let path = format!("{}/tests/golden/{name}.xml", env!("CARGO_MANIFEST_DIR"));
            match std::fs::read_to_string(&path) {
                Ok(g) => assert_eq!(g.trim(), x, "{name} voucher XML changed; review, then delete {path} to re-record"),
                Err(_) => std::fs::write(&path, &x).unwrap(),
            }
        }
    }
    #[test]
    fn host_check_is_strict() {
        for ok in ["localhost", "127.0.0.1", "192.168.1.20", "10.0.0.5", "172.16.4.1"] {
            assert!(host_allowed(ok), "{ok}");
        }
        for bad in ["10.evil.com", "172.217.1.1", "8.8.8.8", "tally.example.com", "192.168.1.20.nip.io"] {
            assert!(!host_allowed(bad), "{bad}");
        }
    }
    #[test]
    fn utf16_body_has_bom_and_round_trips() {
        let b = utf16le("<A>\u{20b9} 10</A>");
        assert_eq!(&b[..2], &[0xFF, 0xFE]);
        assert_eq!(decode(&b), "<A>\u{20b9} 10</A>");
    }
}
```

**How it works, part by part:**
1. `fn cfg() -> Cfg` — a helper that fills the ledger names from `crate::db::META_DEFAULTS` (the defaults saved with a workspace) and sets FY `2026-27`, state `33`. `fn doc(kind)` builds a sample document: ₹1,00,000.00 taxable (`10000000` paise), 9% CGST and SGST (`900000` each), total `11800000`.
2. `purchase_balances_with_input_tax_debited` — the voucher balances, has type `Purchase`, every ledger beginning `Input` is debited (`dr > 0`), and the supplier line `legs[0]` is credited. The XML contains `<LEDGERNAME>Input CGST</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-9000.00</AMOUNT>`: this is the sign rule in one line.
3. `sales_credit_note_reverses` — a `CRN` on the sales side becomes a `Credit Note` with the customer credited.
4. `round_off_within_one_rupee` — total 40 paise more than taxable plus tax gives a `Round Off` line of 40 paise.
5. `refuses_bad_documents` — three cases that give `None`: total ₹1,000 off, IGST together with CGST/SGST, a date one day before the FY starts (`2026-03-31`).
6. `split_payment_has_one_line_per_division` — a ₹1,00,000 cheque split 60,00,000 and 40,00,000 paise between two cost centres has three legs and the XML shows `COSTCENTREALLOCATIONS.LIST` with the amount `-60000.00`. Changing a split to `3999999` must produce an error.
7. `bank_payment` — a payment to `Rent` writes `Yes` and `-85000.00`.
8. `response` — an answer with `LINEERROR` text containing `&apos;` is read as `Ledger 'X' does not exist!`.
9. `read_back_parses_collection` — a sample Tally export is parsed; the debit total is `11800000` and `find_voucher` finds the voucher built from the same document.
10. `golden_vouchers_unchanged` — builds three vouchers and compares each XML with a file under `tests/golden/`. `env!("CARGO_MANIFEST_DIR")` is the project folder at build time. If the file does not exist yet, the test writes it (`Err(_) => std::fs::write(...)`). If it exists and differs, the assertion fails with an instruction to review and delete the file to re-record.
11. `host_check_is_strict` — five accepted hosts and five refused ones.
12. `utf16_body_has_bom_and_round_trips` — a text with a rupee sign becomes bytes that start with `FF FE` and decode back to the same text.

**To change it safely:**
- When you add a new voucher shape, add one golden file for it. Tests create the file the first time; commit it after reading it.

---

## prototype/src/gst.rs

**What it does:** Builds the GST working papers from the imported records in the workspace database: R11 (GSTR-1 tables and the upload JSON), R12 (GSTR-3B liability, ITC set-off under Rule 88A, and a three-way tie of books, GSTR-1 and GSTR-3B), and R13 (ITC schedule with section 17(5) flags and the 180-day payment test, carry-forward, vendor letters). Nothing is filed. Every figure comes from imported records, and the output is meant for review.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `sheet`, `t` | 13–18 | Build a report `Sheet`; shorthand for a text `Cell` |
| `RATES`, `eff_rate`, `fmt_rate` | 20–37 | GST rate list; nearest rate from tax ÷ taxable; rate as text |
| `b2cl_limit` | 39–46 | B2CL invoice value limit by date |
| `section` | 48–63 | GSTR-1 section of a document |
| `HsnKey`, `HsnSum`, `Line` | 65–70 | Type aliases for summary keys and one rate line |
| `lines_of` | 72–93 | Rate lines of a stored document, with rates cleaned |
| `client_state`, `sales_where`, `sales`, `mmyyyy`, `sec_of`, `sign`, `series` | 95–146 | Small helpers: state, which sales to use, period key, section, sign, series |
| `r11` | 150–229 | GSTR-1 tables as sheets |
| `rupees`, `idt` | 231–236 | Paise to rupees JSON number; ISO to `dd-mm-yyyy` |
| `gstr1_json` | 240–376 | GSTR-1 upload JSON for one period |
| `HEADS`, `utilise` | 380–415 | ITC set-off, Rule 88A |
| `heads`, `one`, `SG`, `blocked_tax` | 417–436 | Helpers for R12; tax possibly blocked by 17(5) |
| `r12` | 438–505 | Liability, utilisation, three-way tie |
| `block_17_5` | 509–533 | Keyword screen for blocked credit |
| `GENERIC`, `party_token`, `days_between`, `add_days` | 535–552 | Name token and date helpers |
| `letter_lines`, `r13` | 554–610 | Vendor letter data; ITC schedule, carry-forward, letters sheets |
| `write_letters` | 612–636 | One text letter per vendor |
| `mod tests`, `mod props` | 638–697 | Rule 88A, sections, series, rates; random utilisation checks |

### prototype/src/gst.rs: sheet, rates and b2cl_limit (lines 13–46)

**Purpose:** `// build a report sheet, pick the nearest standard GST rate, and give the B2CL limit for a date`

**Flow:**
```text
 headers, widths, rows, totals ──► Sheet { name, title, headers, widths, rows, totals, freeze_cols 0 }
 tax ÷ taxable × 100 = r ──► nearest of 0, 0.1, 0.25, 1, 1.5, 3, 5, 6, 7.5, 12, 18, 28, 40 ──► "18"
 invoice date ≥ 2024-08-01 ──► limit ₹1,00,000 (10,000,000 paise)   else ₹2,50,000
```

**Code (verbatim, lines 13–46 of prototype/src/gst.rs):**

```rust
pub fn sheet(name: &str, title: &str, h: &[(&str, f64)], rows: Vec<Vec<Cell>>, totals: Vec<usize>) -> Sheet {
    Sheet { name: name.into(), title: title.into(), headers: h.iter().map(|x| x.0.to_string()).collect(), widths: h.iter().map(|x| x.1).collect(), rows, totals, freeze_cols: 0 }
}
fn t(x: &str) -> Cell {
    Cell::T(x.to_string())
}

/// GST rates in use, including 40% from 22-09-2025.
const RATES: &[f64] = &[0.0, 0.1, 0.25, 1.0, 1.5, 3.0, 5.0, 6.0, 7.5, 12.0, 18.0, 28.0, 40.0];

pub fn eff_rate(taxable: Paise, tax: Paise) -> String {
    if taxable == 0 {
        return "0".into();
    }
    let r = tax as f64 * 100.0 / taxable as f64;
    let best = RATES.iter().copied().min_by(|a, b| (a - r).abs().partial_cmp(&(b - r).abs()).unwrap()).unwrap_or(0.0);
    fmt_rate(best)
}
fn fmt_rate(r: f64) -> String {
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// B2CL limit: invoice value above 1,00,000 from 01-08-2024 (Notification 12/2024-CT), 2,50,000 before.
pub fn b2cl_limit(date: &str) -> Paise {
    if date >= "2024-08-01" {
        10_000_000
    } else {
        25_000_000
    }
}
```

**How it works, part by part:**
1. `use crate::{es, i, qj, s};` (line 7) — helpers from the main file: `qj` runs an SQL query and returns rows as JSON values, `s(v, "key")` reads a text field, `i(v, "key")` reads a whole-number field, `es` turns an error into text.
2. `pub fn sheet(name, title, h: &[(&str, f64)], rows, totals) -> Sheet` — `h` is a list of (header text, column width). `h.iter().map(|x| x.0.to_string()).collect()` takes the header texts; `x.1` is the width. The struct literal `Sheet { name: name.into(), ... }` builds it.
3. `fn t(x: &str) -> Cell { Cell::T(x.to_string()) }` — shorthand used hundreds of times in the report code. `Cell::T` is the text variant of the `Cell` enum from `report.rs`.
4. `const RATES: &[f64]` — the list includes 40%, in force from 22-09-2025, as the comment says.
5. `eff_rate` — `let r = tax as f64 * 100.0 / taxable as f64;` is the one place a float is used in this file, because a rate is a ratio, not money. `RATES.iter().copied().min_by(|a, b| (a - r).abs().partial_cmp(&(b - r).abs()).unwrap())` picks the rate closest to `r`. `partial_cmp` compares floats and returns an `Option`, so `.unwrap()` takes the answer.
6. `fmt_rate` — a whole-number rate prints without decimals (`18`), others with them (`7.5`).
7. `b2cl_limit` — dates are ISO text, so `date >= "2024-08-01"` compares text. The two amounts are in paise: `10_000_000` is ₹1,00,000 and `25_000_000` is ₹2,50,000. The comment cites Notification 12/2024-CT.

**To change it safely:**
- A new GST rate is added to `RATES`. Test `series_and_rates` checks `eff_rate(10000, 4000)` gives `40`.

### prototype/src/gst.rs: section (lines 48–63)

**Purpose:** `// decide which GSTR-1 table a sales document belongs to`

**Flow:**
```text
 has GSTIN ──► note? cdnr : b2b
 place of supply 96 ──► note? cdnur : exp
 no GSTIN, other state, value > limit ──► note? cdnur : b2cl
 otherwise ──► b2cs
```

**Code (verbatim, lines 48–63 of prototype/src/gst.rs):**

```rust
/// GSTR-1 section for a document from the books.
pub fn section(gstin: &str, pos: &str, doc_type: &str, total: Paise, date: &str, client_state: &str) -> &'static str {
    let note = doc_type != "INV";
    if !gstin.is_empty() {
        return if note { "cdnr" } else { "b2b" };
    }
    if pos == "96" {
        return if note { "cdnur" } else { "exp" };
    }
    let large = !pos.is_empty() && pos != client_state && total > b2cl_limit(date);
    match (note, large) {
        (false, true) => "b2cl",
        (true, true) => "cdnur",
        _ => "b2cs",
    }
}
```

**How it works, part by part:**
1. `let note = doc_type != "INV";` — credit and debit notes are not invoices.
2. `return if note { "cdnr" } else { "b2b" };` — `return` with an `if` expression. A registered buyer (GSTIN present) is B2B, or CDNR for notes.
3. `pos == "96"` — place of supply `96` is "Other country": an export (`exp`), or an unregistered note (`cdnur`).
4. `let large = !pos.is_empty() && pos != client_state && total > b2cl_limit(date);` — a large inter-state sale to an unregistered buyer.
5. `match (note, large) { (false, true) => "b2cl", (true, true) => "cdnur", _ => "b2cs" }` — a `match` on a pair of booleans. The result `&'static str` is one of six fixed strings.

**To change it safely:**
- The test `sections_follow_b2cl_limit` has six cases including the 2024 change of limit. `r11` and `gstr1_json` both call this through `sec_of`.

### prototype/src/gst.rs: lines_of (lines 65–93)

**Purpose:** `// read the rate lines stored with a document and give each a clean numeric rate`

**Flow:**
```text
 document JSON ──► "lines" text ──► list of [hsn, rate, taxable, igst, cgst, sgst, cess, qty, uqc]
 no lines ──► one line made from the document's own fields
 each line: rate blank, joined with "+" or not a number? ──► work it out from tax ÷ taxable
            then print the rate in its short form
```

**Code (verbatim, lines 65–93 of prototype/src/gst.rs):**

```rust
/// One rate line of a document: (hsn, rate, taxable, igst, cgst, sgst, cess, qty, uqc)
/// HSN summary key: (part, HSN, UQC, rate) and sums: (taxable and four tax heads, quantity)
type HsnKey<P> = (P, String, String, String);
type HsnSum = ([i64; 5], f64);

pub type Line = (String, String, Paise, Paise, Paise, Paise, Paise, f64, String);

pub fn lines_of(d: &Value) -> Vec<Line> {
    let parsed: Vec<Value> = serde_json::from_str(&s(d, "lines")).unwrap_or_default();
    let mut out: Vec<Line> = parsed
        .iter()
        .filter_map(|l| {
            let a = l.as_array()?;
            let g = |k: usize| a.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
            let st = |k: usize| a.get(k).map(|x| x.as_str().map(|z| z.to_string()).unwrap_or_else(|| x.to_string())).unwrap_or_default();
            Some((st(0), st(1).trim_matches('"').to_string(), g(2), g(3), g(4), g(5), g(6), a.get(7).and_then(|x| x.as_f64()).unwrap_or(0.0), st(8)))
        })
        .collect();
    if out.is_empty() {
        out.push((s(d, "hsn"), String::new(), i(d, "taxable"), i(d, "igst"), i(d, "cgst"), i(d, "sgst"), i(d, "cess"), d.get("qty").and_then(|x| x.as_f64()).unwrap_or(0.0), s(d, "uqc")));
    }
    for l in out.iter_mut() {
        if l.1.is_empty() || l.1.contains('+') || l.1.parse::<f64>().is_err() {
            l.1 = eff_rate(l.2, l.3 + l.4 + l.5);
        }
        l.1 = fmt_rate(l.1.parse::<f64>().unwrap_or(0.0));
    }
    out
}
```

**How it works, part by part:**
1. `type HsnKey<P> = (P, String, String, String);` — a generic type alias: `P` stands for any type, here `String` for R11 and `bool` for the JSON builder. `type HsnSum = ([i64; 5], f64);` — an array of five paise totals and a quantity.
2. `pub type Line = (String, String, Paise, ...)` — a tuple of nine items. Short names such as `l.2` (taxable) and `l.3` (IGST) are used below; the first comment line lists the order.
3. `serde_json::from_str(&s(d, "lines")).unwrap_or_default()` — parses the stored JSON text; bad text gives an empty list.
4. `.filter_map(|l| { let a = l.as_array()?; ... Some((...)) })` — a closure that returns an `Option`. `?` inside it leaves the closure with `None`, so malformed lines are dropped.
5. `let g = |k: usize| a.get(k).and_then(|x| x.as_i64()).unwrap_or(0);` and `let st = |k: usize| ...` — two small closures, one for numbers and one for text. Rates may be stored as a number or text, so `st` converts either.
6. `if out.is_empty() { out.push((s(d, "hsn"), String::new(), i(d, "taxable"), ...)); }` — documents imported without line detail get one line from their own totals.
7. `for l in out.iter_mut() { if l.1.is_empty() || l.1.contains('+') || l.1.parse::<f64>().is_err() { l.1 = eff_rate(...); } l.1 = fmt_rate(...); }` — a blank or mixed rate (`5+18`) is replaced by the effective rate of that line.

### prototype/src/gst.rs: small helpers (lines 95–146)

**Purpose:** `// the client's state, which sales to use, period key, section, sign and series of a document number`

**Flow:**
```text
 client_gstin first two characters ──► client state code
 sales register imported? ──yes──► only register rows      no ──► rows from a GSTR-1 file   (never both)
 "2026-04-18" ──► "042026"          "MAC/0412" ──► ("MAC/", 412, width 4)
 CRN ──► −1, else +1
```

**Code (verbatim, lines 95–146 of prototype/src/gst.rs):**

```rust
fn client_state(c: &Connection) -> String {
    crate::db::meta_get(c, "client_gstin").chars().take(2).collect()
}

/// Sales documents for the working papers: those from the sales register when any were imported,
/// otherwise those from a GSTR-1 file. Using both would count each invoice twice.
pub fn sales_where(c: &Connection) -> &'static str {
    let reg: i64 = c.query_row("SELECT COUNT(*) FROM doc WHERE kind='sales' AND batch_id IN (SELECT id FROM import_batch WHERE kind='sales')", [], |r| r.get(0)).unwrap_or(0);
    if reg > 0 {
        "kind='sales' AND batch_id IN (SELECT id FROM import_batch WHERE kind='sales')"
    } else {
        "kind='sales'"
    }
}

fn sales(c: &Connection, period: &str) -> Result<Vec<Value>, String> {
    let all = qj(c, &format!("SELECT * FROM doc WHERE {} ORDER BY doc_date, doc_no", sales_where(c)), &[])?;
    Ok(all.into_iter().filter(|d| period.is_empty() || mmyyyy(&s(d, "doc_date")) == period).collect())
}

pub fn mmyyyy(iso: &str) -> String {
    if iso.len() >= 7 {
        format!("{}{}", &iso[5..7], &iso[0..4])
    } else {
        String::new()
    }
}

fn sec_of(d: &Value, cs: &str) -> String {
    let st = s(d, "sec");
    if !st.is_empty() {
        return st;
    }
    section(&s(d, "gstin"), &s(d, "pos"), &s(d, "doc_type"), i(d, "total"), &s(d, "doc_date"), cs).into()
}

fn sign(d: &Value) -> i64 {
    if s(d, "doc_type") == "CRN" {
        -1
    } else {
        1
    }
}

/// Document series and number: "MAC/0412" -> ("MAC/", 412, width 4)
pub fn series(no: &str) -> (String, Option<u64>, usize) {
    let digits: String = no.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    if digits.is_empty() {
        return (no.to_string(), None, 0);
    }
    (no[..no.len() - digits.len()].to_string(), digits.parse().ok(), digits.len())
}
```

**How it works, part by part:**
1. `c: &Connection` — a handle to the SQLite workspace database (from the `rusqlite` library). `crate::db::meta_get(c, "client_gstin")` reads a saved setting.
2. `sales_where` — counts `doc` rows of kind `sales` that came from a sales-register import batch. If there are any, the SQL condition uses only those; otherwise it accepts all `sales` rows (which then come from a GSTR-1 file). The comment says why: using both would count each invoice twice. It returns `&'static str`, a fixed piece of SQL.
3. `c.query_row("SELECT COUNT(*) ...", [], |r| r.get(0)).unwrap_or(0)` — runs a query that returns one row; the closure reads column 0. `[]` means no query parameters.
4. `sales` — `qj(c, &format!("SELECT * FROM doc WHERE {} ORDER BY doc_date, doc_no", sales_where(c)), &[])?` loads documents, then `.filter(|d| period.is_empty() || mmyyyy(...) == period)` keeps one period if asked.
5. `mmyyyy` — slices the ISO text: `&iso[5..7]` is the month, `&iso[0..4]` the year.
6. `sec_of` — a stored `sec` (from a GSTR-1 import) wins. If it is empty, the section is worked out by `section`.
7. `series` — `no.chars().rev().take_while(|c| c.is_ascii_digit())` takes the trailing digits (reversed), the rest of the chain turns them back. The result is (prefix, number, width). `MAC/0412` gives `("MAC/", Some(412), 4)`. It is used for Table 13 (documents issued).

### prototype/src/gst.rs: r11, part 1: totals and tables (lines 150–192)

**Purpose:** `// walk every sales document once and collect section totals, the document list, B2CS and HSN summaries`

**Flow:**
```text
 sales documents ──► section of each
     secs[section]: count, taxable, igst, cgst, sgst, cess, total   (B2CS counted net of credit notes)
     flags: place of supply blank? HSN blank?
     not b2cs ──► row in the document list
     each rate line ──► b2cs table by (POS, INTRA/INTER, rate)  and  HSN table by (B2B/B2C, HSN, UQC, rate)
```

**Code (verbatim, lines 150–192 of prototype/src/gst.rs):**

```rust
pub fn r11(c: &Connection) -> Result<Vec<Sheet>, String> {
    let cs = client_state(c);
    let docs = sales(c, "")?;
    let m = |p: Paise| Cell::M(p);
    let mut secs: BTreeMap<String, [i64; 7]> = BTreeMap::new();
    let mut list = vec![];
    let mut b2cs: BTreeMap<(String, String, String), [i64; 5]> = BTreeMap::new();
    let mut hsn: BTreeMap<HsnKey<String>, HsnSum> = BTreeMap::new();
    for d in &docs {
        let sec = sec_of(d, &cs);
        let e = secs.entry(sec.clone()).or_default();
        e[0] += 1;
        for (k, f) in ["taxable", "igst", "cgst", "sgst", "cess", "total"].iter().enumerate() {
            e[k + 1] += if sec == "b2cs" { sign(d) } else { 1 } * i(d, f);
        }
        let mut flags = vec![];
        if s(d, "pos").is_empty() {
            flags.push("Place of supply blank");
        }
        if s(d, "hsn").is_empty() {
            flags.push("HSN blank");
        }
        if sec != "b2cs" {
            list.push(vec![t(&sec.to_uppercase()), t(&s(d, "gstin")), t(&s(d, "party")), t(&s(d, "doc_no")), t(&s(d, "doc_date")), t(&s(d, "doc_type")), t(&s(d, "pos")), m(i(d, "taxable")), m(i(d, "igst")), m(i(d, "cgst")), m(i(d, "sgst")), m(i(d, "cess")), m(i(d, "total")), t(&flags.join("; "))]);
        }
        let b2b = if s(d, "gstin").is_empty() { "B2C" } else { "B2B" };
        for l in lines_of(d) {
            let sg = sign(d);
            if sec == "b2cs" {
                let ty = if s(d, "pos").is_empty() || s(d, "pos") == cs { "INTRA" } else { "INTER" };
                let e = b2cs.entry((s(d, "pos"), ty.into(), l.1.clone())).or_default();
                for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                    e[k] += sg * v;
                }
            }
            let key = (b2b.to_string(), if l.0.is_empty() { "(blank)".into() } else { l.0.clone() }, if l.8.is_empty() { "NOS".into() } else { l.8.clone() }, l.1.clone());
            let e = hsn.entry(key).or_default();
            for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                e.0[k] += sg * v;
            }
            e.1 += sg as f64 * l.7;
        }
    }
```

**How it works, part by part:**
1. `let m = |p: Paise| Cell::M(p);` — a closure that wraps paise as a money cell.
2. `BTreeMap<String, [i64; 7]>` — a sorted map from section name to an array of seven numbers (count and six amounts). `.entry(sec.clone()).or_default()` creates the zero array the first time.
3. `for (k, f) in ["taxable", "igst", "cgst", "sgst", "cess", "total"].iter().enumerate() { e[k + 1] += if sec == "b2cs" { sign(d) } else { 1 } * i(d, f); }` — B2CS is reported net of credit notes, so its amounts carry the document sign; other sections are gross. `e[0]` is the count.
4. `flags.push("Place of supply blank")` — data problems are written beside the row so the reviewer sees them.
5. `list.push(vec![t(...), ..., m(i(d, "taxable")), ...])` — each row is a `Vec<Cell>`. `Cell::T` is text and `Cell::M` is money.
6. `let ty = if s(d, "pos").is_empty() || s(d, "pos") == cs { "INTRA" } else { "INTER" };` — B2CS is split into intra- and inter-state supply.
7. `b2cs.entry((s(d, "pos"), ty.into(), l.1.clone())).or_default()` — a map keyed by a three-part tuple.
8. `for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() { e[k] += sg * v; }` — adds the five amounts of a line into the five-slot array, with the document sign.
9. HSN rows are keyed by (B2B or B2C, HSN code, unit, rate). A blank HSN is shown as `(blank)` and a blank unit as `NOS`.

### prototype/src/gst.rs: r11, part 2: Table 13 and the sheets (lines 193–229)

**Purpose:** `// find gaps in the invoice number series and return the six R11 sheets`

**Flow:**
```text
 for each document: nature (invoice / credit note / debit note) + series prefix ──► list of numbers
 each series: lowest, highest, how many exist ──► gaps = (highest − lowest + 1) − count
 amendments from the database (kind g1amend)
 sheets: Sections, Documents, B2CS, HSN, Docs issued, Amendments
```

**Code (verbatim, lines 193–229 of prototype/src/gst.rs):**

```rust
    // Table 13: documents issued, by nature and series
    let mut series_map: BTreeMap<(String, String), Vec<(u64, usize)>> = BTreeMap::new();
    for d in &docs {
        let nat = match s(d, "doc_type").as_str() {
            "CRN" => "Credit note",
            "DBN" => "Debit note",
            _ => "Invoice for outward supply",
        };
        let (pre, n, w) = series(&s(d, "doc_no"));
        if let Some(n) = n {
            series_map.entry((nat.into(), pre)).or_default().push((n, w));
        }
    }
    let docrows: Vec<Vec<Cell>> = series_map
        .into_iter()
        .map(|((nat, pre), mut v)| {
            v.sort();
            v.dedup();
            let (lo, w) = v[0];
            let hi = v[v.len() - 1].0;
            let total = (hi - lo + 1) as i64;
            let gaps = total - v.len() as i64;
            vec![t(&nat), t(&format!("{pre}{lo:0w$}")), t(&format!("{pre}{hi:0w$}")), Cell::N(total), Cell::N(v.len() as i64), Cell::N(gaps), t(if gaps > 0 { "Numbers missing in the series: confirm they were cancelled, then report them as cancelled" } else { "" })]
        })
        .collect();
    let amend = qj(c, "SELECT sec, gstin, doc_no, orig, doc_date, taxable, igst+cgst+sgst+cess tax, total FROM doc WHERE kind='g1amend' ORDER BY sec, doc_date", &[])?;
    let hdr_money = [("Taxable", 15.0), ("IGST", 13.0), ("CGST", 13.0), ("SGST", 13.0), ("Cess", 11.0)];
    let with = |a: &[(&'static str, f64)]| -> Vec<(&'static str, f64)> { a.iter().copied().chain(hdr_money.iter().copied()).collect() };
    Ok(vec![
        sheet("Sections", "R11 GSTR-1 tables from the books: totals by section (B2CS net of credit notes)", &[("Section", 10.0), ("Docs", 8.0), ("Taxable", 16.0), ("IGST", 14.0), ("CGST", 14.0), ("SGST", 14.0), ("Cess", 12.0), ("Invoice value", 16.0)], secs.iter().map(|(k, v)| vec![t(&k.to_uppercase()), Cell::N(v[0]), m(v[1]), m(v[2]), m(v[3]), m(v[4]), m(v[5]), m(v[6])]).collect(), vec![2, 3, 4, 5, 6, 7]),
        sheet("Documents", "R11 B2B, B2CL, EXP, CDNR and CDNUR documents", &[("Section", 8.0), ("GSTIN", 18.0), ("Party", 26.0), ("Doc no", 14.0), ("Date", 11.0), ("Type", 6.0), ("POS", 5.0), ("Taxable", 15.0), ("IGST", 13.0), ("CGST", 13.0), ("SGST", 13.0), ("Cess", 11.0), ("Value", 15.0), ("Check", 30.0)], list, vec![7, 8, 9, 10, 11, 12]),
        sheet("B2CS", "R11 Table 7: B2C (small) by place of supply and rate", &with(&[("POS", 6.0), ("Supply", 8.0), ("Rate", 7.0)]), b2cs.into_iter().map(|((p, ty, r), v)| vec![t(&p), t(&ty), t(&r), m(v[0]), m(v[1]), m(v[2]), m(v[3]), m(v[4])]).collect(), vec![3, 4, 5, 6, 7]),
        sheet("HSN", "R11 Table 12: HSN summary, B2B and B2C apart", &with(&[("Part", 6.0), ("HSN/SAC", 12.0), ("UQC", 7.0), ("Rate", 7.0), ("Quantity", 11.0)]), hsn.into_iter().map(|((p, h, u, r), (v, q))| vec![t(&p), t(&h), t(&u), t(&r), t(&format!("{q:.2}")), m(v[0]), m(v[1]), m(v[2]), m(v[3]), m(v[4])]).collect(), vec![5, 6, 7, 8, 9]),
        sheet("Docs issued", "R11 Table 13: documents issued, by series", &[("Nature", 26.0), ("From", 14.0), ("To", 14.0), ("Total numbers", 10.0), ("In the books", 10.0), ("Missing", 9.0), ("Action", 60.0)], docrows, vec![]),
        sheet("Amendments", "R11 Amendments and GSTR-1A records imported (listed, not posted)", &[("Section", 10.0), ("GSTIN", 18.0), ("Doc no", 14.0), ("Original no", 14.0), ("Date", 11.0), ("Taxable", 15.0), ("Tax", 14.0), ("Value", 15.0)], amend.iter().map(|r| vec![t(&s(r, "sec")), t(&s(r, "gstin")), t(&s(r, "doc_no")), t(&s(r, "orig")), t(&s(r, "doc_date")), m(i(r, "taxable")), m(i(r, "tax")), m(i(r, "total"))]).collect(), vec![5, 6, 7]),
    ])
}
```

**How it works, part by part:**
1. `series_map: BTreeMap<(String, String), Vec<(u64, usize)>>` — key is (nature, prefix), value is a list of (number, width).
2. `v.sort(); v.dedup();` — sort the list and remove repeated numbers (a re-imported invoice).
3. `let (lo, w) = v[0]; let hi = v[v.len() - 1].0;` — first and last. `format!("{pre}{lo:0w$}")` writes the number padded with zeros to width `w`. In `{lo:0w$}`, `0` means zero-pad and `w$` takes the width from the variable `w`.
4. `let gaps = total - v.len() as i64;` — numbers missing in the run. If any, the Action cell tells the user to confirm they were cancelled and report them as cancelled in Table 13.
5. `qj(c, "SELECT sec, gstin, doc_no, orig, ... FROM doc WHERE kind='g1amend' ...", &[])?` — amendment rows imported from GSTR-1A are listed, not posted.
6. `let with = |a: &[(&'static str, f64)]| -> Vec<(&'static str, f64)> { a.iter().copied().chain(hdr_money.iter().copied()).collect() };` — a closure that appends the five money columns to any header list. `.chain` joins two iterators.
7. `Ok(vec![ sheet(...), sheet(...), ... ])` — six sheets in the order shown to the user. The last argument of each `sheet(...)` call, such as `vec![2, 3, 4, 5, 6, 7]`, lists the money columns to total at the foot.

**To change it safely:**
- `report::xlsx` and `pdf::render` consume these `Sheet`s. A column count change must be matched in the `widths` list and in each row.

### prototype/src/gst.rs: gstr1_json, part 1: setup and item closure (lines 231–269)

**Purpose:** `// prepare the containers for each GSTR-1 table and a closure that writes one rate line in the portal's item format`

**Flow:**
```text
 period (MMYYYY) ──► sales of that period ──► none? error "No sales documents dated in period"
 itm(line, with_cs) ──► {num, itm_det: {txval, rt, csamt, iamt | camt+samt}}
 empty maps for b2b, cdnr, b2cl, exp, cdnur, b2cs, hsn, document numbers
 each document ──► section, rate lines, intra-state?, base {val, pos}
```

**Code (verbatim, lines 231–269 of prototype/src/gst.rs):**

```rust
fn rupees(p: Paise) -> Value {
    json!((p as f64) / 100.0)
}
fn idt(iso: &str) -> String {
    crate::dmy(iso)
}

/// GSTR-1 JSON in the offline-tool layout for one return period (MMYYYY). Validate it in the
/// GST offline tool before upload: VoucherFlow checks the arithmetic, not the portal's schema version.
pub fn gstr1_json(c: &Connection, period: &str) -> Result<Value, String> {
    let cs = client_state(c);
    let docs = sales(c, period)?;
    if docs.is_empty() {
        return Err(format!("No sales documents dated in period {period}"));
    }
    let itm = |l: &Line, with_cs: bool| {
        let r: f64 = l.1.parse().unwrap_or(0.0);
        let mut det = json!({"txval": rupees(l.2), "rt": r, "csamt": rupees(l.6)});
        if l.3 != 0 || !with_cs {
            det["iamt"] = rupees(l.3);
        } else {
            det["camt"] = rupees(l.4);
            det["samt"] = rupees(l.5);
        }
        json!({"num": (r * 100.0) as i64 + 1, "itm_det": det})
    };
    let mut b2b: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut cdnr: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut b2cl: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut exp: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut cdnur = vec![];
    let mut b2cs: BTreeMap<(String, String, String), [i64; 5]> = BTreeMap::new();
    let mut hsn: BTreeMap<HsnKey<bool>, HsnSum> = BTreeMap::new();
    let mut doc_nos: BTreeMap<(i64, String), Vec<(u64, usize)>> = BTreeMap::new();
    for d in &docs {
        let sec = sec_of(d, &cs);
        let ls = lines_of(d);
        let intra = s(d, "pos") == cs;
        let base = json!({"val": rupees(i(d, "total")), "pos": s(d, "pos")});
```

**How it works, part by part:**
1. `fn rupees(p: Paise) -> Value { json!((p as f64) / 100.0) }` — the portal JSON uses rupee amounts with decimals. This is the one place paise become a float. `json!` makes a JSON number.
2. `idt(iso)` — calls `crate::dmy` (a helper in the main file) to write `dd-mm-yyyy`.
3. `let itm = |l: &Line, with_cs: bool| { ... };` — a closure. It builds `{"txval": ..., "rt": ..., "csamt": ...}` and then adds either `iamt` (inter-state, or when `with_cs` is false) or `camt` and `samt` (intra-state). `det["iamt"] = rupees(l.3);` assigns into a JSON object by key. `"num": (r * 100.0) as i64 + 1` follows the portal's item numbering.
4. Several `BTreeMap<String, Vec<Value>>` — grouped by supplier GSTIN, place of supply or export type, as the portal layout requires.
5. `for d in &docs { let sec = sec_of(d, &cs); let ls = lines_of(d); let intra = s(d, "pos") == cs; let base = json!({"val": ..., "pos": ...}); ... }` — per document set-up.

### prototype/src/gst.rs: gstr1_json, part 2: one entry per section (lines 270–327)

**Purpose:** `// place each document in its GSTR-1 table, then add its HSN lines and its place in a number series`

**Flow:**
```text
 section b2b   ──► inum, idt, rchrg, inv_typ, itms   ──► grouped by buyer GSTIN
 section cdnr  ──► ntty C/D, nt_num, nt_dt, itms     ──► grouped by buyer GSTIN
 b2cl ──► by place of supply      exp ──► by WPAY / WOPAY      cdnur ──► list
 anything else (b2cs) ──► add into the B2CS table
 every line ──► HSN table;  document number ──► series by nature 1 invoice, 4 debit note, 5 credit note
```

**Code (verbatim, lines 270–327 of prototype/src/gst.rs):**

```rust
        match sec.as_str() {
            "b2b" => {
                let mut x = base.clone();
                x["inum"] = json!(s(d, "doc_no"));
                x["idt"] = json!(idt(&s(d, "doc_date")));
                x["rchrg"] = json!(if i(d, "rcm") == 1 { "Y" } else { "N" });
                x["inv_typ"] = json!("R");
                x["itms"] = json!(ls.iter().map(|l| itm(l, intra)).collect::<Vec<_>>());
                b2b.entry(s(d, "gstin")).or_default().push(x);
            }
            "cdnr" => {
                let mut x = base.clone();
                x["ntty"] = json!(if s(d, "doc_type") == "DBN" { "D" } else { "C" });
                x["nt_num"] = json!(s(d, "doc_no"));
                x["nt_dt"] = json!(idt(&s(d, "doc_date")));
                x["rchrg"] = json!("N");
                x["inv_typ"] = json!("R");
                x["itms"] = json!(ls.iter().map(|l| itm(l, intra)).collect::<Vec<_>>());
                cdnr.entry(s(d, "gstin")).or_default().push(x);
            }
            "b2cl" => {
                b2cl.entry(s(d, "pos")).or_default().push(json!({"inum": s(d, "doc_no"), "idt": idt(&s(d, "doc_date")), "val": rupees(i(d, "total")), "itms": ls.iter().map(|l| itm(l, false)).collect::<Vec<_>>()}));
            }
            "exp" => {
                let ty = if i(d, "igst") > 0 { "WPAY" } else { "WOPAY" };
                exp.entry(ty.into()).or_default().push(json!({"inum": s(d, "doc_no"), "idt": idt(&s(d, "doc_date")), "val": rupees(i(d, "total")), "itms": ls.iter().map(|l| json!({"txval": rupees(l.2), "rt": l.1.parse::<f64>().unwrap_or(0.0), "iamt": rupees(l.3), "csamt": rupees(l.6)})).collect::<Vec<_>>()}));
            }
            "cdnur" => {
                let typ = if s(d, "pos") == "96" { if i(d, "igst") > 0 { "EXPWP" } else { "EXPWOP" } } else { "B2CL" };
                cdnur.push(json!({"typ": typ, "ntty": if s(d, "doc_type") == "DBN" { "D" } else { "C" }, "nt_num": s(d, "doc_no"), "nt_dt": idt(&s(d, "doc_date")), "val": rupees(i(d, "total")), "pos": s(d, "pos"), "itms": ls.iter().map(|l| itm(l, false)).collect::<Vec<_>>()}));
            }
            _ => {
                for l in &ls {
                    let ty = if s(d, "pos").is_empty() || intra { "INTRA" } else { "INTER" };
                    let e = b2cs.entry((s(d, "pos"), ty.into(), l.1.clone())).or_default();
                    for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                        e[k] += sign(d) * v;
                    }
                }
            }
        }
        for l in &ls {
            let e = hsn.entry((s(d, "gstin").is_empty(), l.0.clone(), if l.8.is_empty() { "NOS".into() } else { l.8.clone() }, l.1.clone())).or_default();
            for (k, v) in [l.2, l.3, l.4, l.5, l.6].iter().enumerate() {
                e.0[k] += sign(d) * v;
            }
            e.1 += sign(d) as f64 * l.7;
        }
        let nature = match s(d, "doc_type").as_str() {
            "CRN" => 5,
            "DBN" => 4,
            _ => 1,
        };
        let (pre, n, w) = series(&s(d, "doc_no"));
        if let Some(n) = n {
            doc_nos.entry((nature, pre)).or_default().push((n, w));
        }
    }
```

**How it works, part by part:**
1. `match sec.as_str() { "b2b" => {...} "cdnr" => {...} ... _ => {...} }` — a `match` on text with one block per section. The last arm `_` handles B2CS.
2. `let mut x = base.clone(); x["inum"] = json!(s(d, "doc_no"));` — copy the base JSON object and add keys. `json!(value)` converts a Rust value to JSON.
3. `x["itms"] = json!(ls.iter().map(|l| itm(l, intra)).collect::<Vec<_>>());` — one entry per rate line.
4. `b2b.entry(s(d, "gstin")).or_default().push(x);` — look up (or create) the list for this buyer and add the invoice.
5. `let ty = if i(d, "igst") > 0 { "WPAY" } else { "WOPAY" };` — export with or without payment of tax.
6. `cdnur` — `typ` is `EXPWP` or `EXPWOP` for exports, or `B2CL` for large domestic.
7. The `_` arm adds the signed amounts of each line to the B2CS table, split `INTRA` or `INTER`.
8. After the `match`, `for l in &ls { let e = hsn.entry((...)).or_default(); ... }` adds every line to the HSN table. The key's first part is `s(d, "gstin").is_empty()`, so `true` means B2C.
9. `let nature = match s(d, "doc_type").as_str() { "CRN" => 5, "DBN" => 4, _ => 1 };` — the portal's numbers for the nature of document in Table 13.

### prototype/src/gst.rs: gstr1_json, part 3: assemble the file (lines 328–376)

**Purpose:** `// build the final JSON object, adding each table only when it has content, with HSN and documents-issued tables`

**Flow:**
```text
 {gstin, fp (period), version, hash}
 + b2b, b2cl, exp, cdnr, cdnur, b2cs   (only if not empty)
 + hsn { hsn_b2b[], hsn_b2c[] }   + doc_issue { doc_det[ {doc_num, docs[ {from, to, totnum, cancel, net_issue} ]} ] }
```

**Code (verbatim, lines 328–376 of prototype/src/gst.rs):**

```rust
    let gstin = crate::db::meta_get(c, "client_gstin");
    let mut out = json!({"gstin": gstin, "fp": period, "version": "GST3.2.4", "hash": "hash"});
    if !b2b.is_empty() {
        out["b2b"] = json!(b2b.into_iter().map(|(k, v)| json!({"ctin": k, "inv": v})).collect::<Vec<_>>());
    }
    if !b2cl.is_empty() {
        out["b2cl"] = json!(b2cl.into_iter().map(|(k, v)| json!({"pos": k, "inv": v})).collect::<Vec<_>>());
    }
    if !exp.is_empty() {
        out["exp"] = json!(exp.into_iter().map(|(k, v)| json!({"exp_typ": k, "inv": v})).collect::<Vec<_>>());
    }
    if !cdnr.is_empty() {
        out["cdnr"] = json!(cdnr.into_iter().map(|(k, v)| json!({"ctin": k, "nt": v})).collect::<Vec<_>>());
    }
    if !cdnur.is_empty() {
        out["cdnur"] = json!(cdnur);
    }
    if !b2cs.is_empty() {
        out["b2cs"] = json!(b2cs
            .into_iter()
            .map(|((p, ty, r), v)| {
                let mut x = json!({"sply_ty": ty, "pos": p, "typ": "OE", "rt": r.parse::<f64>().unwrap_or(0.0), "txval": rupees(v[0]), "csamt": rupees(v[4])});
                if ty == "INTER" {
                    x["iamt"] = rupees(v[1]);
                } else {
                    x["camt"] = rupees(v[2]);
                    x["samt"] = rupees(v[3]);
                }
                x
            })
            .collect::<Vec<_>>());
    }
    let hrow = |(n, ((_, h, u, r), (v, q))): (usize, (HsnKey<bool>, HsnSum))| json!({"num": n + 1, "hsn_sc": h, "uqc": u, "qty": (q * 100.0).round() / 100.0, "rt": r.parse::<f64>().unwrap_or(0.0), "txval": rupees(v[0]), "iamt": rupees(v[1]), "camt": rupees(v[2]), "samt": rupees(v[3]), "csamt": rupees(v[4])});
    let (h_b2c, h_b2b): (Vec<_>, Vec<_>) = hsn.into_iter().partition(|((b2c, ..), _)| *b2c);
    out["hsn"] = json!({"hsn_b2b": h_b2b.into_iter().enumerate().map(hrow).collect::<Vec<_>>(), "hsn_b2c": h_b2c.into_iter().enumerate().map(hrow).collect::<Vec<_>>()});
    let mut det: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
    for ((nat, pre), mut v) in doc_nos {
        v.sort();
        v.dedup();
        let (lo, w) = v[0];
        let hi = v[v.len() - 1].0;
        let tot = hi - lo + 1;
        let list = det.entry(nat).or_default();
        let num = list.len() + 1;
        list.push(json!({"num": num, "from": format!("{pre}{lo:0w$}"), "to": format!("{pre}{hi:0w$}"), "totnum": tot, "cancel": tot - v.len() as u64, "net_issue": v.len()}));
    }
    out["doc_issue"] = json!({"doc_det": det.into_iter().map(|(k, v)| json!({"doc_num": k, "docs": v})).collect::<Vec<_>>()});
    Ok(out)
}
```

**How it works, part by part:**
1. `let mut out = json!({"gstin": gstin, "fp": period, "version": "GST3.2.4", "hash": "hash"});` — the header of the file. The `"version"` and the placeholder `"hash"` follow the offline tool layout. The doc comment on line 238 warns: validate in the GST offline tool before upload, because the code checks arithmetic and not the portal's schema version.
2. `out["b2b"] = json!(b2b.into_iter().map(|(k, v)| json!({"ctin": k, "inv": v})).collect::<Vec<_>>());` — `into_iter` consumes the map and gives (key, value) pairs; `json!` makes a list of objects.
3. `.map(|((p, ty, r), v)| { let mut x = json!({...}); if ty == "INTER" { x["iamt"] = ...; } else { x["camt"] = ...; x["samt"] = ...; } x })` — a closure with a block body. The pattern `((p, ty, r), v)` unpacks a tuple key and an array value.
4. `let hrow = |(n, ((_, h, u, r), (v, q))): (usize, (HsnKey<bool>, HsnSum))| json!({...});` — a closure that takes a nested tuple. `(q * 100.0).round() / 100.0` rounds quantity to two decimals.
5. `hsn.into_iter().partition(|((b2c, ..), _)| *b2c)` — `partition` splits one list into two by a test: first the B2C rows, then B2B. `..` means "ignore the rest of the tuple".
6. `.enumerate().map(hrow)` — numbers the rows from 0 and passes each (index, item) pair to `hrow`.
7. The last loop builds Table 13: `tot = hi - lo + 1`, `cancel = tot - v.len()`, `net_issue = v.len()`.

**To change it safely:**
- The tests do not cover this function. After a change, generate a file from a demo workspace and open it in the GST offline tool.

### prototype/src/gst.rs: utilise (lines 378–415)

**Purpose:** `// set off input credit against output tax in the order the law requires, never crossing CGST and SGST`

**Flow:**
```text
 indexes: 0 IGST   1 CGST   2 SGST   3 Cess
 1. IGST credit ► IGST liability
 2. if CGST or SGST liability is short after own credit: IGST credit ► CGST, SGST (shares, if IGST is not enough)
 3. rule 88A: remaining IGST credit ► CGST, then SGST
 4. CGST credit ► CGST, then IGST        5. SGST credit ► SGST, then IGST        6. Cess credit ► Cess
 result: used[from][to], cash still to pay, credit left over
```

**Code (verbatim, lines 378–415 of prototype/src/gst.rs):**

```rust
// ------------------------------------------------------------------ R12 GSTR-3B utilisation and the tie

pub const HEADS: [&str; 4] = ["IGST", "CGST", "SGST", "Cess"];

/// Set-off of output tax by ITC under s.49(5) CGST Act and Rule 88A:
/// IGST credit first against IGST, the rest against CGST and SGST (here, where own credit falls short first);
/// CGST and SGST credit only after IGST credit is used up, each against itself and then IGST;
/// CGST never against SGST or the reverse; cess only against cess. Returns (used[from][to], cash, credit left).
pub fn utilise(liab: [Paise; 4], credit: [Paise; 4]) -> ([[Paise; 4]; 4], [Paise; 4], [Paise; 4]) {
    let mut l = liab.map(|x| x.max(0));
    let mut cr = credit.map(|x| x.max(0));
    let mut used = [[0i64; 4]; 4];
    let mut take = |l: &mut [i64; 4], cr: &mut [i64; 4], from: usize, to: usize, cap: i64| {
        let a = cr[from].min(l[to]).min(cap);
        cr[from] -= a;
        l[to] -= a;
        used[from][to] += a;
    };
    take(&mut l, &mut cr, 0, 0, i64::MAX);
    let short_c = (l[1] - cr[1]).max(0);
    let short_s = (l[2] - cr[2]).max(0);
    let sum = short_c + short_s;
    if sum > 0 && cr[0] > 0 {
        let to_c = if cr[0] >= sum { short_c } else { ((cr[0] as i128 * short_c as i128) / sum as i128) as i64 };
        take(&mut l, &mut cr, 0, 1, to_c);
        let rest = short_s;
        take(&mut l, &mut cr, 0, 2, rest);
    }
    // Rule 88A: IGST credit must be used in full before CGST/SGST credit
    take(&mut l, &mut cr, 0, 1, i64::MAX);
    take(&mut l, &mut cr, 0, 2, i64::MAX);
    take(&mut l, &mut cr, 1, 1, i64::MAX);
    take(&mut l, &mut cr, 1, 0, i64::MAX);
    take(&mut l, &mut cr, 2, 2, i64::MAX);
    take(&mut l, &mut cr, 2, 0, i64::MAX);
    take(&mut l, &mut cr, 3, 3, i64::MAX);
    (used, l, cr)
}
```

**How it works, part by part:**
1. `pub const HEADS: [&str; 4]` — the four head names, in the order of every four-item array in this file.
2. `pub fn utilise(liab: [Paise; 4], credit: [Paise; 4]) -> ([[Paise; 4]; 4], [Paise; 4], [Paise; 4])` — arrays of exactly four numbers go in. A tuple of three comes out: a 4×4 table of credit used (`used[from][to]`), cash payable, and credit left.
3. `let mut l = liab.map(|x| x.max(0));` — `.map` on an array makes a new array; negative values become zero.
4. `let mut take = |l: &mut [i64; 4], cr: &mut [i64; 4], from: usize, to: usize, cap: i64| { let a = cr[from].min(l[to]).min(cap); cr[from] -= a; l[to] -= a; used[from][to] += a; };` — a closure that moves as much as possible from one credit head to one liability head: the smallest of credit available, liability outstanding and a cap. It updates all three arrays. `&mut` borrows allow the closure to change them. `i64::MAX` as the cap means "no cap".
5. `take(&mut l, &mut cr, 0, 0, i64::MAX);` — IGST credit against IGST liability, first.
6. `let short_c = (l[1] - cr[1]).max(0);` and `short_s` — how much CGST and SGST liability remains after their own credits. If there is a shortfall and IGST credit is left, IGST credit is applied there first. `((cr[0] as i128 * short_c as i128) / sum as i128) as i64` splits IGST credit between CGST and SGST in proportion to their shortfalls when it is not enough for both; `i128` is a larger number type used so the multiplication cannot overflow.
7. The lines after the comment `Rule 88A` apply any IGST credit still left to CGST and SGST in full, before any CGST or SGST credit is used.
8. `take(..., 1, 1)`, `take(..., 1, 0)` — CGST credit against CGST, then against IGST. The same for SGST (2, 2 and 2, 0). There is no `take(1, 2)` or `take(2, 1)`: CGST credit never pays SGST and the reverse. Cess (3, 3) only meets cess.
9. `(used, l, cr)` — after all steps `l` holds the liability still to pay in cash and `cr` the credit carried forward.

**To change it safely:**
- This function has the strongest tests: `rule_88a_igst_first_no_cgst_sgst_cross` and the property test `utilisation_invariants`. Run both after any change.

### prototype/src/gst.rs: R12 helpers and r12, part 1: liability, credit, set-off (lines 417–477)

**Purpose:** `// total the output tax, the reverse charge and the available ITC, run the set-off and lay out two sheets`

**Flow:**
```text
 sales (without RCM) net of credit notes ──► liability [IGST, CGST, SGST, Cess]
 GSTR-2B with reverse charge ──► RCM tax (paid in cash)
 GSTR-2B with ITC available, no RCM ──► credit
 credit = credit + RCM tax (once paid) − tax possibly blocked by 17(5), not below zero
 utilise(liability, credit) ──► used, cash, left ──► sheets "Liability and ITC" and "Utilisation"
```

**Code (verbatim, lines 417–477 of prototype/src/gst.rs):**

```rust
fn heads(v: &Value) -> [Paise; 4] {
    [i(v, "igst"), i(v, "cgst"), i(v, "sgst"), i(v, "cess")]
}
fn one(c: &Connection, sql: &str) -> Result<Value, String> {
    Ok(qj(c, sql, &[])?.pop().unwrap_or(Value::Null))
}
const SG: &str = "CASE WHEN doc_type='CRN' THEN -1 ELSE 1 END";

/// Tax on purchases that a 17(5) keyword flags as possibly blocked.
fn blocked_tax(c: &Connection) -> Result<[Paise; 4], String> {
    let mut b = [0i64; 4];
    for d in qj(c, "SELECT * FROM doc WHERE kind='purchase' AND rcm=0", &[])? {
        if block_17_5(&format!("{} {} {}", s(&d, "party"), s(&d, "ledger"), s(&d, "note"))).is_some() {
            for (k, v) in heads(&d).iter().enumerate() {
                b[k] += sign(&d) * v;
            }
        }
    }
    Ok(b)
}

pub fn r12(c: &Connection) -> Result<Vec<Sheet>, String> {
    let q = |w: &str| one(c, &format!("SELECT COUNT(*) n, SUM({SG}*taxable) taxable, SUM({SG}*igst) igst, SUM({SG}*cgst) cgst, SUM({SG}*sgst) sgst, SUM({SG}*cess) cess FROM doc WHERE {w}"));
    let out = q(&format!("{} AND rcm=0", sales_where(c)))?;
    let rcm = q("kind IN ('gstr2b') AND rcm=1")?;
    let itc = q("kind='gstr2b' AND itc_avl=1 AND rcm=0")?;
    let blocked = blocked_tax(c)?;
    let liab = heads(&out);
    let rcm_h = heads(&rcm);
    let mut credit = heads(&itc);
    for k in 0..4 {
        credit[k] = (credit[k] + rcm_h[k] - blocked[k]).max(0);
    }
    let (used, cash, left) = utilise(liab, credit);
    let m = Cell::M;
    let hrow = |label: &str, v: [Paise; 4]| {
        let mut r = vec![t(label)];
        r.extend(v.iter().map(|x| m(*x)));
        r.push(m(v.iter().sum()));
        r
    };
    let inputs = vec![
        hrow("Output tax on outward supplies, 3.1(a) (sales net of credit notes)", liab),
        hrow("Reverse-charge tax, 3.1(d) (GSTR-2B): paid in cash, s.49(4)", rcm_h),
        hrow("ITC available, 4A(5) (GSTR-2B)", heads(&itc)),
        hrow("Add: ITC on reverse charge once paid, 4A(3)", rcm_h),
        hrow("Less: possibly blocked u/s 17(5) (keyword flags in R13)", blocked.map(|x| -x)),
        hrow("Net ITC used for set-off", credit),
    ];
    let mut util = vec![];
    for (k, h) in HEADS.iter().enumerate() {
        let mut r = vec![t(h), m(liab[k].max(0))];
        r.extend((0..4).map(|f| m(used[f][k])));
        r.push(m(cash[k]));
        r.push(m(cash[k] + rcm_h[k].max(0)));
        util.push(r);
    }
    let mut lr = vec![t("Credit carried forward"), Cell::E];
    lr.extend(left.iter().map(|x| m(*x)));
    lr.extend([Cell::E, Cell::E]);
    util.push(lr);
```

**How it works, part by part:**
1. `fn heads(v: &Value) -> [Paise; 4]` — reads the four tax figures out of a JSON row into an array.
2. `const SG: &str = "CASE WHEN doc_type='CRN' THEN -1 ELSE 1 END";` — a piece of SQL that makes credit notes negative. It is pasted into queries with `{SG}` inside `format!`.
3. `blocked_tax` — loops over purchase documents that are not reverse charge. `block_17_5(...)` is a keyword screen of party, ledger and note text. If it flags a document, its tax is added to a "possibly blocked" total with the document sign.
4. `let q = |w: &str| one(c, &format!("SELECT COUNT(*) n, SUM({SG}*taxable) taxable, ... FROM doc WHERE {w}"));` — a closure that sums the five figures under any condition. It is called with different conditions for output tax, RCM and ITC.
5. `credit[k] = (credit[k] + rcm_h[k] - blocked[k]).max(0);` — reverse-charge tax can be taken as credit once paid, and blocked tax is removed. `max(0)` keeps credit from going below zero.
6. `let (used, cash, left) = utilise(liab, credit);` — a tuple unpacked into three names.
7. `let hrow = |label: &str, v: [Paise; 4]| { let mut r = vec![t(label)]; r.extend(v.iter().map(|x| m(*x))); r.push(m(v.iter().sum())); r };` — builds a row: label, four heads, and their total.
8. `for (k, h) in HEADS.iter().enumerate() {...}` — builds the utilisation rows: liability, credit used from each of the four heads, cash for forward charge, and cash including reverse charge (`rcm_h[k].max(0)` added).
9. `Cell::E` is an empty cell. The last row is credit carried forward.

### prototype/src/gst.rs: r12, part 2: the three-way tie (lines 478–505)

**Purpose:** `// compare books, GSTR-1 as imported and GSTR-3B as filed, head by head, and say what is missing`

**Flow:**
```text
 books = sales register rows        GSTR-1 = imported GSTR-1 file (credit notes and adjusted advances negative)
 3B as filed = figures typed in by the user and saved in the workspace ("g3b_filed")
 for each of taxable, IGST, CGST, SGST, Cess:  books − GSTR-1,   GSTR-1 − 3B   (or books − 3B if no GSTR-1)
 note: tells the user what to import or enter
```

**Code (verbatim, lines 478–505 of prototype/src/gst.rs):**

```rust
    // three-way tie
    let books = q("kind='sales' AND batch_id IN (SELECT id FROM import_batch WHERE kind='sales')")?;
    let g1 = one(c, "SELECT SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*taxable) taxable, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*igst) igst, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*cgst) cgst, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*sgst) sgst, SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*cess) cess, COUNT(*) n FROM doc WHERE batch_id IN (SELECT id FROM import_batch WHERE kind='gstr1') AND kind IN ('sales','g1sum') AND COALESCE(sec,'') NOT IN ('hsn','docs')")?;
    let filed: Value = serde_json::from_str(&crate::db::meta_get(c, "g3b_filed")).unwrap_or(json!({}));
    let have_g1 = i(&g1, "n") > 0;
    let have_3b = filed.get("taxable").is_some();
    let mut tie = vec![];
    for (k, label) in ["taxable", "igst", "cgst", "sgst", "cess"].iter().enumerate() {
        let b = i(&books, label);
        let g = i(&g1, label);
        let f = i(&filed, label);
        let d1 = b - g;
        let d2 = g - f;
        let cell = |x: Paise, ok: bool| if !ok { Cell::E } else if x != 0 { Cell::MX(x) } else { Cell::M(0) };
        tie.push(vec![t(["Taxable value", "IGST", "CGST", "SGST", "Cess"][k]), m(b), if have_g1 { m(g) } else { Cell::E }, if have_3b { m(f) } else { Cell::E }, cell(d1, have_g1), cell(if have_g1 { d2 } else { b - f }, have_3b)]);
    }
    let note = format!(
        "{}{}",
        if have_g1 { "" } else { "No GSTR-1 file imported: import the filed GSTR-1 JSON in C2. " },
        if have_3b { format!("3B as filed entered by {} on {}.", s(&filed, "by"), s(&filed, "ts")) } else { "3B as filed not entered: use 'Enter filed 3B' on this report.".into() }
    );
    tie.push(vec![t(&note), Cell::E, Cell::E, Cell::E, Cell::E, Cell::E]);
    Ok(vec![
        sheet("Liability and ITC", "R12 GSTR-3B: liability and ITC used for set-off", &[("Line", 62.0), ("IGST", 14.0), ("CGST", 14.0), ("SGST", 14.0), ("Cess", 12.0), ("Total", 15.0)], inputs, vec![]),
        sheet("Utilisation", "R12 Set-off of ITC: s.49(5) and Rule 88A (IGST credit first; CGST and SGST never cross)", &[("Tax head", 14.0), ("Liability", 15.0), ("By IGST credit", 15.0), ("By CGST credit", 15.0), ("By SGST credit", 15.0), ("By cess credit", 14.0), ("Cash (forward charge)", 16.0), ("Cash incl. reverse charge", 18.0)], util, vec![]),
        sheet("Three-way tie", "R12 Tie of books, GSTR-1 as filed and GSTR-3B as filed", &[("Head", 26.0), ("Books (registers)", 17.0), ("GSTR-1 (imported)", 17.0), ("GSTR-3B (as filed)", 17.0), ("Books less GSTR-1", 17.0), ("GSTR-1 less 3B", 17.0)], tie, vec![]),
    ])
}
```

**How it works, part by part:**
1. `let g1 = one(c, "SELECT SUM(CASE WHEN doc_type='CRN' OR sec='atadj' THEN -1 ELSE 1 END*taxable) ...")` — the GSTR-1 figures use the sign rule and also subtract adjusted advances. It covers only rows of GSTR-1 import batches, leaving out the `hsn` and `docs` summary rows.
2. `let filed: Value = serde_json::from_str(&crate::db::meta_get(c, "g3b_filed")).unwrap_or(json!({}));` — the 3B figures are entered on screen and saved as JSON text under one setting key.
3. `let have_g1 = i(&g1, "n") > 0; let have_3b = filed.get("taxable").is_some();` — whether each comparison source is present.
4. `let cell = |x: Paise, ok: bool| if !ok { Cell::E } else if x != 0 { Cell::MX(x) } else { Cell::M(0) };` — a difference cell: empty if the source is missing, `MX` (red, bold in the XLSX) if the difference is not zero, plain zero otherwise.
5. `["Taxable value", "IGST", "CGST", "SGST", "Cess"][k]` — indexes an array literal directly.
6. `let note = format!("{}{}", if have_g1 { "" } else {...}, if have_3b { format!(...) } else {...});` — two sentences, each only when the data is missing. The `3B as filed` message names who entered it and when.
7. The function returns three sheets: Liability and ITC, Utilisation, Three-way tie.

**To change it safely:**
- The three-way tie is the figure auditors read first. Keep the signs of credit notes and advances aligned with R11.

### prototype/src/gst.rs: block_17_5, party_token, date helpers (lines 509–552)

**Purpose:** `// flag purchases that may fall in blocked credit, find a party's distinctive name word, and count days`

**Flow:**
```text
 "Sri Murugan Catering Services" ──► clean ──► contains CATERING ──► "17(5)(b)(i) outdoor catering: 'CATERING'"
 party name ──► clean ──► words of 4+ letters, not generic ──► longest one ──► "LAKSHMI"
 two ISO dates ──► days between;  date + n days
```

**Code (verbatim, lines 509–552 of prototype/src/gst.rs):**

```rust
/// Keyword screen for s.17(5): returns the clause and keyword. A flag asks for a person's review; it does not decide.
pub fn block_17_5(text: &str) -> Option<String> {
    const K: &[(&str, &str)] = &[
        ("MOTOR CAR", "(a) motor vehicles"),
        ("CAR HIRE", "(a)/(b) motor vehicles"),
        ("VEHICLE", "(a) motor vehicles"),
        ("FOOD", "(b)(i) food and beverages"),
        ("CATERING", "(b)(i) outdoor catering"),
        ("RESTAURANT", "(b)(i) food and beverages"),
        ("BEAUTY", "(b)(i) beauty treatment"),
        ("HEALTH INSURANCE", "(b)(i) health services / insurance"),
        ("LIFE INSURANCE", "(b)(i) life insurance"),
        ("CLUB", "(b)(ii) club membership"),
        ("GYM", "(b)(ii) health and fitness centre"),
        ("HOLIDAY", "(b)(iii) travel benefits to employees"),
        ("LTC", "(b)(iii) leave travel"),
        ("WORKS CONTRACT", "(c) works contract for immovable property"),
        ("CONSTRUCTION", "(d) construction of immovable property"),
        ("CIVIL WORK", "(d) construction of immovable property"),
        ("GIFT", "(h) gifts and free samples"),
        ("PERSONAL", "(g) personal consumption"),
    ];
    let c = crate::classify::clean(text);
    K.iter().find(|(k, _)| c.contains(k)).map(|(k, cl)| format!("17(5){cl}: '{k}'"))
}

const GENERIC: &[&str] = &["TEXTILES", "TEXTILE", "MILLS", "TRADERS", "TRADING", "ENTERPRISES", "PRIVATE", "LIMITED", "COMPANY", "INDUSTRIES", "AGENCIES", "CORPORATION", "INDIA", "SONS", "EXPORTS", "SERVICES", "SOLUTIONS", "STORES"];

/// The most distinctive word of a party name, used to look for its payment in bank narrations.
pub fn party_token(party: &str) -> String {
    let c = crate::classify::clean(party);
    c.split(' ').filter(|w| w.len() >= 4 && !GENERIC.contains(w) && w.chars().all(|x| x.is_ascii_alphabetic())).max_by_key(|w| w.len()).unwrap_or("").to_string()
}

pub fn days_between(a: &str, b: &str) -> i64 {
    match (NaiveDate::parse_from_str(a, "%Y-%m-%d"), NaiveDate::parse_from_str(b, "%Y-%m-%d")) {
        (Ok(x), Ok(y)) => (y - x).num_days(),
        _ => 0,
    }
}

fn add_days(a: &str, n: i64) -> String {
    NaiveDate::parse_from_str(a, "%Y-%m-%d").map(|d| (d + chrono::Duration::days(n)).format("%Y-%m-%d").to_string()).unwrap_or_default()
}
```

**How it works, part by part:**
1. `const K: &[(&str, &str)] = &[ ("MOTOR CAR", "(a) motor vehicles"), ... ];` — a list of (keyword, clause). A flag asks a person to review, as the doc comment says. It does not decide.
2. `K.iter().find(|(k, _)| c.contains(k)).map(|(k, cl)| format!("17(5){cl}: '{k}'"))` — the first keyword found in the cleaned text. `find` returns an `Option`, `map` formats it. `|(k, _)|` unpacks the tuple in the closure parameter.
3. `GENERIC` — words such as `TEXTILES`, `LIMITED`, `TRADERS` that carry no identity.
4. `party_token` — `c.split(' ').filter(|w| w.len() >= 4 && !GENERIC.contains(w) && w.chars().all(|x| x.is_ascii_alphabetic())).max_by_key(|w| w.len()).unwrap_or("").to_string()` — keeps real words and picks the longest. The test shows `Shree Lakshmi Cotton Mills` gives `LAKSHMI`. It is used to find the supplier's payment in bank narrations.
5. `days_between` — `NaiveDate::parse_from_str(a, "%Y-%m-%d")` returns a `Result`. The `match` on a pair `(Ok(x), Ok(y)) => (y - x).num_days(), _ => 0` handles a bad date as zero days.
6. `add_days` — adds a number of days with `chrono::Duration` and writes the date back in ISO form.

**To change it safely:**
- Add a keyword with its clause to `K`. Test `series_and_rates` checks a catering and a non-catering name.

### prototype/src/gst.rs: letter_lines and r13, part 1: ITC schedule (lines 554–583)

**Purpose:** `// for each purchase, show 17(5) flags, whether a payment is found in the bank, and the 180-day test`

**Flow:**
```text
 recon rows bucket ONLY_BOOKS or VALUE_DIFF (not rejected) ──► letter_lines (vendor, invoice, tax at stake)
 each purchase: tax; 17(5) flag; supplier token
     bank payment on or after invoice date, to the party ledger or narration with the token?
     days since invoice > 180 and no payment ──► "reverse the ITC with interest (s.16(2) second proviso)"
     else no payment yet ──► "pay by <date> to keep the ITC"
```

**Code (verbatim, lines 554–583 of prototype/src/gst.rs):**

```rust
/// Vendors whose invoices are in the books but missing from GSTR-2B, or there with other values.
pub fn letter_lines(c: &Connection) -> Result<Vec<Value>, String> {
    qj(c, "SELECT COALESCE(b.gstin, p.gstin) gstin, COALESCE(NULLIF(b.party,''), p.party) party, r.bucket, b.doc_no, b.doc_date, b.taxable, b.igst+b.cgst+b.sgst+b.cess btax, p.taxable ptaxable, p.igst+p.cgst+p.sgst+p.cess ptax
        FROM recon r JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id WHERE r.bucket IN ('ONLY_BOOKS','VALUE_DIFF') AND r.state<>'rejected' ORDER BY 1, b.doc_date", &[])
}

pub fn r13(c: &Connection) -> Result<Vec<Sheet>, String> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let pays = qj(c, "SELECT txn_date, narr, ledger, debit FROM bank WHERE debit>0", &[])?;
    let m = Cell::M;
    let mut rows = vec![];
    for d in qj(c, "SELECT * FROM doc WHERE kind='purchase' ORDER BY doc_date, doc_no", &[])? {
        let tax = i(&d, "igst") + i(&d, "cgst") + i(&d, "sgst") + i(&d, "cess");
        let blk = block_17_5(&format!("{} {} {}", s(&d, "party"), s(&d, "ledger"), s(&d, "note"))).unwrap_or_default();
        let dt = s(&d, "doc_date");
        let tok = party_token(&s(&d, "party"));
        let party_up = s(&d, "party").to_uppercase();
        let paid = pays.iter().find(|p| s(p, "txn_date") >= dt && (s(p, "ledger").to_uppercase() == party_up || (!tok.is_empty() && crate::classify::clean(&s(p, "narr")).contains(&tok))));
        let days = days_between(&dt, &today);
        let due = add_days(&dt, 180);
        let action = match (paid, days > 180) {
            (Some(_), _) => String::new(),
            (None, true) => "No payment found within 180 days: reverse the ITC with interest (s.16(2) second proviso) unless paid by other means".into(),
            (None, false) => format!("No payment found yet: pay by {} to keep the ITC", crate::dmy(&due)),
        };
        if s(&d, "doc_type") == "CRN" {
            continue;
        }
        rows.push(vec![t(&s(&d, "gstin")), t(&s(&d, "party")), t(&s(&d, "doc_no")), t(&dt), m(tax), t(&blk), Cell::N(days), t(&paid.map(|p| format!("{} {}", crate::dmy(&s(p, "txn_date")), crate::money(i(p, "debit")))).unwrap_or_else(|| "None found".into())), t(&action)]);
    }
```

**How it works, part by part:**
1. `qj(c, "SELECT ... FROM recon r JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id WHERE r.bucket IN ('ONLY_BOOKS','VALUE_DIFF') AND r.state<>'rejected' ...", &[])` — SQL joins the reconciliation result (`recon`, produced by `recon.rs`) to the books document `b` and the portal document `p`. `COALESCE(a, b)` takes the first non-null value.
2. `let today = chrono::Local::now().format("%Y-%m-%d").to_string();` — today's date as ISO text.
3. `let pays = qj(c, "SELECT txn_date, narr, ledger, debit FROM bank WHERE debit>0", &[])?;` — every payment in the bank table.
4. `pays.iter().find(|p| s(p, "txn_date") >= dt && (s(p, "ledger").to_uppercase() == party_up || (!tok.is_empty() && crate::classify::clean(&s(p, "narr")).contains(&tok))))` — the first payment on or after the invoice date that was classified to the party's ledger, or whose cleaned narration contains the party token.
5. `let action = match (paid, days > 180) { (Some(_), _) => String::new(), (None, true) => "...".into(), (None, false) => format!(...) };` — a match on a pair. No payment and over 180 days means the ITC must be reversed (section 16(2) second proviso) unless paid by other means.
6. Credit notes are skipped (`if s(&d, "doc_type") == "CRN" { continue; }`). Each row has GSTIN, supplier, bill number, date, ITC, flag, days, payment found, action.

### prototype/src/gst.rs: r13, part 2: carry-forward and vendor letters (lines 584–610)

**Purpose:** `// list timing differences and missing invoices, and count the letters to be written per vendor`

**Flow:**
```text
 recon rows ONLY_BOOKS / ONLY_2B / NOT_CAPTURED / matched but 2B period ≠ invoice month
     ──► treatment text for each bucket
 letter_lines grouped by (GSTIN, party) ──► count and tax difference ──► file name letters\<slug>.txt
 sheets: ITC schedule, Carry-forward, Vendor letters
```

**Code (verbatim, lines 584–610 of prototype/src/gst.rs):**

```rust
    let cf = qj(c, "SELECT r.bucket, COALESCE(b.gstin,p.gstin) gstin, COALESCE(NULLIF(b.party,''),p.party) party, COALESCE(b.doc_no,p.doc_no) no, COALESCE(b.doc_date,p.doc_date) dt, COALESCE(p.period,'') period, COALESCE(b.igst+b.cgst+b.sgst+b.cess, p.igst+p.cgst+p.sgst+p.cess) tax
        FROM recon r LEFT JOIN doc b ON b.id=r.left_id LEFT JOIN doc p ON p.id=r.right_id WHERE r.bucket IN ('ONLY_BOOKS','ONLY_2B','NOT_CAPTURED') OR (p.period<>'' AND b.doc_date<>'' AND p.period<>(substr(b.doc_date,6,2)||substr(b.doc_date,1,4)) AND r.bucket='MATCHED') ORDER BY 1, dt", &[])?;
    let cfrows = cf
        .iter()
        .map(|r| {
            let b = s(r, "bucket");
            let why = match b.as_str() {
                "ONLY_BOOKS" => "In the books, in no GSTR-2B imported: carry forward; claim in the period it appears in GSTR-2B (s.16(2)(aa)), within the s.16(4) time limit".to_string(),
                "MATCHED" => format!("Invoice of {} reflected in GSTR-2B of {}: claim in that period", crate::dmy(&s(r, "dt")), s(r, "period")),
                _ => "In GSTR-2B, not in the books: obtain the invoice, then add it in P3".into(),
            };
            vec![t(&b), t(&s(r, "gstin")), t(&s(r, "party")), t(&s(r, "no")), t(&s(r, "dt")), t(&s(r, "period")), m(i(r, "tax")), t(&why)]
        })
        .collect();
    let mut by: BTreeMap<(String, String), (i64, Paise)> = BTreeMap::new();
    for l in letter_lines(c)? {
        let e = by.entry((s(&l, "gstin"), s(&l, "party"))).or_default();
        e.0 += 1;
        e.1 += i(&l, "btax") - i(&l, "ptax");
    }
    let letters = by.into_iter().map(|((g, p), (n, x))| vec![t(&g), t(&p), Cell::N(n), m(x), t(&format!("letters\\{}.txt", crate::slug(&p)))]).collect();
    Ok(vec![
        sheet("ITC schedule", "R13 ITC schedule: 17(5) keyword flags and the 180-day payment test", &[("GSTIN", 18.0), ("Supplier", 26.0), ("Bill no", 14.0), ("Date", 11.0), ("ITC", 14.0), ("17(5) flag", 34.0), ("Days", 7.0), ("Payment found", 22.0), ("Action", 70.0)], rows, vec![4]),
        sheet("Carry-forward", "R13 ITC carry-forward and timing differences (from the P3 reconciliation)", &[("Bucket", 13.0), ("GSTIN", 18.0), ("Supplier", 26.0), ("Doc no", 14.0), ("Date", 11.0), ("2B period", 9.0), ("Tax", 14.0), ("Treatment", 80.0)], cfrows, vec![6]),
        sheet("Vendor letters", "R13 Vendor follow-up: invoices missing from GSTR-2B or with other values", &[("GSTIN", 18.0), ("Supplier", 30.0), ("Invoices", 9.0), ("Tax at stake", 15.0), ("Letter file", 40.0)], letters, vec![3]),
    ])
}
```

**How it works, part by part:**
1. The SQL condition `p.period<>(substr(b.doc_date,6,2)||substr(b.doc_date,1,4))` compares the GSTR-2B period with the invoice's own month written as `MMYYYY`. `||` joins text in SQL. A match in a different month is a timing difference.
2. `let why = match b.as_str() { "ONLY_BOOKS" => "...".to_string(), "MATCHED" => format!(...), _ => "...".into() };` — each bucket has its own treatment text. For books-only items the text points to section 16(2)(aa) and the time limit in 16(4). For 2B-only items it says to obtain the invoice and add it in P3.
3. `let mut by: BTreeMap<(String, String), (i64, Paise)> = BTreeMap::new();` — per vendor count and tax. `e.1 += i(&l, "btax") - i(&l, "ptax");` adds the books tax less the portal tax.
4. `crate::slug(&p)` — a helper in the main file that turns a name into a safe file name.
5. The vector of three `sheet(...)` calls is the function's result.

### prototype/src/gst.rs: write_letters (lines 612–636)

**Purpose:** `// write one plain-text letter per vendor into the outbox folder, for invoices missing or different in GSTR-2B`

**Flow:**
```text
 client name, GSTIN ──► folder letters_YYYYMMDD_HHMM ──► group letter lines by vendor
 for each vendor: header, request paragraph, table (invoice, date, taxable, tax, status), sign-off ──► <slug>.txt
 returns (folder path, count of letters)
```

**Code (verbatim, lines 612–636 of prototype/src/gst.rs):**

```rust
/// Writes one plain-text letter per vendor into the outbox. Returns (folder, files written).
pub fn write_letters(c: &Connection, outbox: &std::path::Path) -> Result<(String, usize), String> {
    let client = crate::db::meta_get(c, "client_name");
    let gstin = crate::db::meta_get(c, "client_gstin");
    let dir = outbox.join(format!("letters_{}", chrono::Local::now().format("%Y%m%d_%H%M")));
    std::fs::create_dir_all(&dir).map_err(es)?;
    let mut by: BTreeMap<(String, String), Vec<Value>> = BTreeMap::new();
    for l in letter_lines(c)? {
        by.entry((s(&l, "gstin"), s(&l, "party"))).or_default().push(l);
    }
    let n = by.len();
    for ((g, p), ls) in by {
        let mut body = format!(
            "To: {p}\r\nGSTIN: {g}\r\n\r\nSubject: Invoices not shown, or shown with other values, in our GSTR-2B\r\n\r\nDear Sir or Madam,\r\n\r\nWe recorded the invoices below in our books. They are not in our GSTR-2B, or they are there with values different from your invoice. Please check your GSTR-1 (or IFF). Upload or amend these invoices, so that we can take the input tax credit. If an invoice is not yours, please tell us.\r\n\r\n{:<18}{:<12}{:>16}{:>16}  {}\r\n",
            "Invoice no", "Date", "Taxable (Rs.)", "Tax (Rs.)", "In our GSTR-2B"
        );
        for l in &ls {
            let st = if s(l, "bucket") == "ONLY_BOOKS" { "Not shown".to_string() } else { format!("Shown with tax Rs. {}", crate::money(i(l, "ptax"))) };
            body += &format!("{:<18}{:<12}{:>16}{:>16}  {}\r\n", s(l, "doc_no"), crate::dmy(&s(l, "doc_date")), crate::money(i(l, "taxable")), crate::money(i(l, "btax")), st);
        }
        body += &format!("\r\nPlease reply by e-mail with the action taken.\r\n\r\nRegards,\r\n{client}\r\nGSTIN {gstin}\r\n");
        std::fs::write(dir.join(format!("{}.txt", crate::slug(&p))), body).map_err(es)?;
    }
    Ok((dir.to_string_lossy().to_string(), n))
}
```

**How it works, part by part:**
1. `outbox: &std::path::Path` — a borrowed file path. `outbox.join(format!(...))` adds a folder name that carries the date and time, so repeated runs never overwrite each other.
2. `std::fs::create_dir_all(&dir).map_err(es)?;` — makes the folder. `es` is the helper that turns any error into text; passing the function name replaces a closure.
3. `for ((g, p), ls) in by` — unpacks the map entries: a (GSTIN, party) key and the list of that vendor's invoices.
4. `format!("To: {p}\r\nGSTIN: {g}\r\n\r\n...{:<18}{:<12}{:>16}{:>16}  {}\r\n", ...)` — `\r\n` is a Windows line break. `{:<18}` left-aligns in 18 characters and `{:>16}` right-aligns in 16, which makes columns line up in a plain text file.
5. `body += &format!(...)` — one table line per invoice. The status is "Not shown" for books-only or `Shown with tax Rs. ...` for a value difference.
6. `std::fs::write(dir.join(format!("{}.txt", crate::slug(&p))), body).map_err(es)?;` — writes the file.
7. `Ok((dir.to_string_lossy().to_string(), n))` — returns the folder and the count so the screen can show them.

**To change it safely:**
- The wording of the letter is in this string only. The file names must match what `r13` prints in the Letter file column.

### prototype/src/gst.rs: tests (lines 638–697)

**Purpose:** `// prove Rule 88A, the sections, the series and rate helpers, and the set-off invariants on random numbers`

**Flow:**
```text
 utilise([100, 300, 300, 0], [400, 50, 500, 0]) ──► IGST credit exhausted first, no CGST/SGST crossing, nothing to pay in cash
 section(...) six cases ──► b2b, b2cl, b2cs, exp
 series / eff_rate / block_17_5 / party_token examples
 proptest: random liabilities and credits ──► five invariants
```

**Code (verbatim, lines 638–697 of prototype/src/gst.rs):**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rule_88a_igst_first_no_cgst_sgst_cross() {
        // liability IGST 100, CGST 300, SGST 300; credit IGST 400, CGST 50, SGST 500
        let (u, cash, left) = utilise([100, 300, 300, 0], [400, 50, 500, 0]);
        assert_eq!(u[0][0], 100);
        assert_eq!(u[0][1] + u[0][2], 300, "IGST credit used in full before CGST/SGST credit");
        assert_eq!(u[1][2], 0);
        assert_eq!(u[2][1], 0);
        assert_eq!(cash, [0, 0, 0, 0]);
        assert_eq!(left[0], 0);
        // every liability is paid by credit or cash
        for k in 0..4 {
            assert_eq!((0..4).map(|f| u[f][k]).sum::<i64>() + cash[k], [100, 300, 300, 0][k]);
        }
    }
    #[test]
    fn sections_follow_b2cl_limit() {
        assert_eq!(section("33AAAAA0000A1Z5", "33", "INV", 100, "2026-04-01", "33"), "b2b");
        assert_eq!(section("", "29", "INV", 10_000_001, "2026-04-01", "33"), "b2cl");
        assert_eq!(section("", "29", "INV", 10_000_000, "2026-04-01", "33"), "b2cs");
        assert_eq!(section("", "29", "INV", 20_000_000, "2024-07-01", "33"), "b2cs");
        assert_eq!(section("", "96", "INV", 5, "2026-04-01", "33"), "exp");
        assert_eq!(section("", "33", "CRN", 50_000_000, "2026-04-01", "33"), "b2cs");
    }
    #[test]
    fn series_and_rates() {
        assert_eq!(series("MAC/0412"), ("MAC/".to_string(), Some(412), 4));
        assert_eq!(eff_rate(10000, 1800), "18");
        assert_eq!(eff_rate(10000, 4000), "40");
        assert!(block_17_5("Sri Murugan Catering Services").is_some());
        assert!(block_17_5("Shree Lakshmi Cotton").is_none());
        assert_eq!(party_token("Shree Lakshmi Cotton Mills"), "LAKSHMI");
    }
}

#[cfg(test)]
mod props {
    use super::*;
    use proptest::prelude::*;
    proptest! {
        /// Every rupee of liability is paid once, by credit or cash; no credit is over-used; CGST and SGST never cross.
        #[test]
        fn utilisation_invariants(l in proptest::array::uniform4(0i64..10_000_000_000), cr in proptest::array::uniform4(0i64..10_000_000_000)) {
            let (u, cash, left) = utilise(l, cr);
            for k in 0..4 {
                prop_assert_eq!((0..4).map(|f| u[f][k]).sum::<i64>() + cash[k], l[k]);
                prop_assert_eq!((0..4).map(|t| u[k][t]).sum::<i64>() + left[k], cr[k]);
                prop_assert!(cash[k] >= 0 && left[k] >= 0);
            }
            prop_assert_eq!(u[1][2], 0);
            prop_assert_eq!(u[2][1], 0);
            prop_assert!(u[3][0] + u[3][1] + u[3][2] == 0 && u[0][3] + u[1][3] + u[2][3] == 0);
            // Rule 88A: CGST/SGST credit is touched only when no IGST credit is left
            if u[1].iter().sum::<i64>() + u[2].iter().sum::<i64>() > 0 { prop_assert_eq!(left[0], 0); }
        }
    }
}
```

**How it works, part by part:**
1. `rule_88a_igst_first_no_cgst_sgst_cross` — liability IGST ₹1.00, CGST ₹3.00, SGST ₹3.00 (figures in paise are 100, 300, 300), credits 400, 50, 500. The test expects: IGST credit pays IGST liability fully (`u[0][0] == 100`); the remaining IGST credit goes to CGST and SGST (`u[0][1] + u[0][2] == 300`); `u[1][2]` and `u[2][1]` are zero; cash is all zero; no IGST credit is left. The loop at the end asserts that for every head, credit used plus cash equals the liability.
2. `sections_follow_b2cl_limit` — the limit is a strict "more than": exactly 10,000,000 paise is B2CS and 10,000,001 is B2CL. A sale of ₹2,00,000 before August 2024 is B2CS. A credit note to an unregistered buyer in the same state stays B2CS.
3. `series_and_rates` — one example of each helper.
4. `mod props` with `proptest!` — `proptest::array::uniform4(0i64..10_000_000_000)` generates four random amounts. The five `prop_assert` lines state the invariants: each liability is fully paid by credit plus cash; each credit is either used or left; cash and left-over are never negative; CGST and SGST never cross; cess never mixes with other heads; and CGST or SGST credit is used only when no IGST credit is left.

---

## prototype/src/recon.rs

**What it does:** Matches the purchase register (the books) against GSTR-2B (the portal), one document at a time. It runs passes from the strongest key to the weakest. A key that has more than one candidate on either side is marked AMBIGUOUS and is never guessed. The last pass, P5, only proposes a match for the user to accept or reject.

**The matching passes at a glance:**

| Pass | Key compared | Date | Result when one books row meets one portal row |
|---|---|---|---|
| P1 | GSTIN + document type + normalised number + date | exact | MATCHED or VALUE_DIFF |
| P2 | PAN + type + number + date | exact | same, with a flag if the GSTIN differs (same PAN, other state) |
| P3 | GSTIN + type + number | within the window (default 30 days in the test) | same, with a flag "Date differs by n day(s)" |
| P4 | PAN + type + number | within the window | same |
| P5 | same GSTIN and type, similar number (one slip), value within tolerance | any | PROPOSED, never final |
| after | whatever is left | | ONLY_BOOKS, ONLY_2B; books rows with no number are NOT_CAPTURED |

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `R` | 8–19 | One document, books or portal, in the form the matcher needs |
| `Line` | 21–30 | One result line: books id, portal id, pass, bucket, flags, differences |
| `days` | 32–38 | Days between two ISO dates |
| `similar` | 40–61 | True when two numbers differ by at most one slip |
| `run` | 63–186 | All the passes, P5, and the leftovers |
| `mod tests` | 188–243 | Pass order, ambiguity, short numbers |

### prototype/src/recon.rs: R, Line, days, similar (lines 8–61)

**Purpose:** `// the two record shapes, a date distance, and a one-slip text comparison`

**Flow:**
```text
 R { id, gstin, pan, doc_type, no, norm (inv_norm key), date, taxable, tax }
 Line { books id?, portal id?, pass, bucket, flags[], d_taxable, d_tax }
 days("2026-04-10", "2026-04-20") ──► 10          bad date ──► i64::MAX (never inside a window)
 similar(a, b): shorter than 5 characters ──► false
     edit distance (insert, delete, replace, or swap of two neighbours counts 1) ≤ 1 ──► true
```

**Code (verbatim, lines 8–61 of prototype/src/recon.rs):**

```rust
#[derive(Clone, Debug)]
pub struct R {
    pub id: i64,
    pub gstin: String,
    pub pan: String,
    pub doc_type: String,
    pub no: String,
    pub norm: String,
    pub date: String,
    pub taxable: Paise,
    pub tax: Paise,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Line {
    pub books: Option<i64>,
    pub portal: Option<i64>,
    pub pass: String,
    pub bucket: String, // MATCHED, VALUE_DIFF, PROPOSED, AMBIGUOUS, ONLY_BOOKS, ONLY_2B, NOT_CAPTURED
    pub flags: Vec<String>,
    pub d_taxable: Paise,
    pub d_tax: Paise,
}

fn days(a: &str, b: &str) -> i64 {
    let p = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    match (p(a), p(b)) {
        (Some(x), Some(y)) => (x - y).num_days().abs(),
        _ => i64::MAX,
    }
}

/// Edit distance with adjacent swaps (optimal string alignment). No fuzzy match under 5 characters.
fn similar(a: &str, b: &str) -> bool {
    if a.len() < 5 || b.len() < 5 {
        return false;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut prev2: Vec<usize> = prev.clone();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + if a[i - 1] == b[j - 1] { 0 } else { 1 });
            // two neighbouring characters swapped counts as one slip
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cur[j] = cur[j].min(prev2[j - 2] + 1);
            }
        }
        prev2 = prev;
        prev = cur;
    }
    prev[b.len()] <= 1
}
```

**How it works, part by part:**
1. `Option<i64>` for `books` and `portal` in `Line` — a line may have only one side. `bucket` holds one of the seven names listed in the comment.
2. `let p = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();` — a closure that parses an ISO date or gives `None`.
3. `match (p(a), p(b)) { (Some(x), Some(y)) => (x - y).num_days().abs(), _ => i64::MAX }` — a bad date gives the largest number, so it can never fall inside a date window.
4. `similar` — the doc comment calls it "optimal string alignment": the edit distance where swapping two neighbouring characters counts as one change. `if a.len() < 5 || b.len() < 5 { return false; }` — no fuzzy matching on short numbers.
5. `let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());` — turns each text into a list of characters so it can be indexed.
6. `let mut prev: Vec<usize> = (0..=b.len()).collect();` — the first row of the table of distances. `prev2` is the row before that, needed for the swap case.
7. `cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + if a[i - 1] == b[j - 2] ...)` — the usual dynamic-programming step: delete, insert, or replace (cost 0 if the characters are equal). `.min()` takes the cheapest.
8. `if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] { cur[j] = cur[j].min(prev2[j - 2] + 1); }` — two neighbouring characters swapped cost one.
9. `prev2 = prev; prev = cur;` — slide the rows down. The distance is `prev[b.len()]`, and the function returns whether it is 1 or less.

**To change it safely:**
- Test `no_fuzzy_on_short` states the expected behaviour, including that swapped digits `...1234` and `...1243` count as one slip, while `...1234` and `...4321` do not.

### prototype/src/recon.rs: run, part 1: set-up and unkeyable rows (lines 63–82)

**Purpose:** `// prepare the "used" and "ambiguous" sets, and set aside books rows that have no invoice number`

**Flow:**
```text
 used_b, used_p (matched ids)    ambiguous_b, ambiguous_p (ids that share a key)
 books row with empty norm key ──► used + line NOT_CAPTURED "No invoice number in books"
 passes: P1, P2 (exact date)    P3, P4 (date window)   each = (name, key function, windowed?)
```

**Code (verbatim, lines 63–82 of prototype/src/recon.rs):**

```rust
pub fn run(books: &[R], portal: &[R], tol: Paise, win_days: i64) -> Vec<Line> {
    let mut out = vec![];
    let mut used_b: HashSet<i64> = HashSet::new();
    let mut used_p: HashSet<i64> = HashSet::new();
    let mut ambiguous_b: HashSet<i64> = HashSet::new();
    let mut ambiguous_p: HashSet<i64> = HashSet::new();

    // books rows with no invoice number cannot be keyed
    for b in books.iter().filter(|b| b.norm.is_empty()) {
        used_b.insert(b.id);
        out.push(Line { books: Some(b.id), portal: None, pass: "-".into(), bucket: "NOT_CAPTURED".into(), flags: vec!["No invoice number in books".into()], d_taxable: 0, d_tax: 0 });
    }

    type KeyFn = fn(&R) -> String;
    let passes: [(&str, KeyFn, bool); 4] = [
        ("P1 GSTIN+No+Date", |r| format!("{}|{}|{}|{}", r.gstin, r.doc_type, r.norm, r.date), false),
        ("P2 PAN+No+Date", |r| format!("{}|{}|{}|{}", r.pan, r.doc_type, r.norm, r.date), false),
        ("P3 GSTIN+No, date window", |r| format!("{}|{}|{}", r.gstin, r.doc_type, r.norm), true),
        ("P4 PAN+No, date window", |r| format!("{}|{}|{}", r.pan, r.doc_type, r.norm), true),
    ];
```

**How it works, part by part:**
1. `pub fn run(books: &[R], portal: &[R], tol: Paise, win_days: i64) -> Vec<Line>` — `&[R]` is a borrowed list. `tol` is the value tolerance in paise (100 in the test, ₹1), `win_days` the date window.
2. `HashSet<i64>` — a set of ids. `used_b.insert(b.id)` marks a books row as done.
3. `books.iter().filter(|b| b.norm.is_empty())` — rows whose invoice number key is empty. They cannot be keyed, so they are reported as NOT_CAPTURED and set aside.
4. `type KeyFn = fn(&R) -> String;` — a type for a plain function that takes a document and returns its key text. A local type alias is allowed inside a function.
5. `let passes: [(&str, KeyFn, bool); 4] = [("P1 GSTIN+No+Date", |r| format!("{}|{}|{}|{}", r.gstin, r.doc_type, r.norm, r.date), false), ...];` — an array of four tuples (name, key function, windowed). Each key function is a closure written inline. The key joins its parts with `|`, so a number cannot run into the next field. P1 and P2 include the date; P3 and P4 leave it out and use the window instead.
6. Because credit notes and invoices carry `doc_type` in the key, an invoice never matches a note.

### prototype/src/recon.rs: run, part 2: the four keyed passes (lines 83–137)

**Purpose:** `// for each pass, group both sides by key, then match one-to-one, flag differences, and mark shared keys ambiguous`

**Flow:**
```text
 for each pass:
   books not used/ambiguous ──► index by key        portal not used/ambiguous ──► index by key
   for each books key (sorted):
      portal side missing? ──► next key
      windowed pass: keep portal rows within win_days of some books row; none left? ──► next key
      more than one on either side? ──► AMBIGUOUS line, both sides marked ambiguous
      exactly one each: mark both used
         flags: date differs / GSTIN differs / number written differently
         |Δtaxable| ≤ tol and |Δtax| ≤ tol ──► MATCHED else VALUE_DIFF
```

**Code (verbatim, lines 83–137 of prototype/src/recon.rs):**

```rust
    for (name, key, windowed) in passes {
        let mut bi: HashMap<String, Vec<&R>> = HashMap::new();
        let mut pi: HashMap<String, Vec<&R>> = HashMap::new();
        for b in books.iter().filter(|b| !used_b.contains(&b.id) && !ambiguous_b.contains(&b.id)) {
            bi.entry(key(b)).or_default().push(b);
        }
        for p in portal.iter().filter(|p| !used_p.contains(&p.id) && !ambiguous_p.contains(&p.id)) {
            pi.entry(key(p)).or_default().push(p);
        }
        let mut keys: Vec<&String> = bi.keys().collect();
        keys.sort();
        for k in keys {
            let bs = &bi[k];
            let Some(ps) = pi.get(k) else { continue };
            let ps: Vec<&&R> = if windowed { ps.iter().filter(|p| bs.iter().any(|b| days(&b.date, &p.date) <= win_days)).collect() } else { ps.iter().collect() };
            if ps.is_empty() {
                continue;
            }
            if bs.len() > 1 || ps.len() > 1 {
                for b in bs {
                    ambiguous_b.insert(b.id);
                }
                for p in &ps {
                    ambiguous_p.insert(p.id);
                }
                out.push(Line {
                    books: Some(bs[0].id),
                    portal: Some(ps[0].id),
                    pass: name.into(),
                    bucket: "AMBIGUOUS".into(),
                    flags: vec![format!("{} books row(s) and {} 2B row(s) share this key", bs.len(), ps.len())],
                    d_taxable: 0,
                    d_tax: 0,
                });
                continue;
            }
            let (b, p) = (bs[0], ps[0]);
            used_b.insert(b.id);
            used_p.insert(p.id);
            let dt = b.taxable - p.taxable;
            let dx = b.tax - p.tax;
            let mut flags = vec![];
            if b.date != p.date {
                flags.push(format!("Date differs by {} day(s)", days(&b.date, &p.date)));
            }
            if b.gstin != p.gstin {
                flags.push(format!("GSTIN differs: books {} / 2B {}", if b.gstin.is_empty() { "-" } else { &b.gstin }, p.gstin));
            }
            if b.no.trim() != p.no.trim() {
                flags.push(format!("Number written differently: {} / {}", b.no, p.no));
            }
            let bucket = if dt.abs() <= tol && dx.abs() <= tol { "MATCHED" } else { "VALUE_DIFF" };
            out.push(Line { books: Some(b.id), portal: Some(p.id), pass: name.into(), bucket: bucket.into(), flags, d_taxable: dt, d_tax: dx });
        }
    }
```

**How it works, part by part:**
1. `for (name, key, windowed) in passes` — loops over the four tuples. Each pass sees only rows not used or ambiguous in an earlier pass, which is why the strongest key goes first.
2. `bi: HashMap<String, Vec<&R>>` — books rows grouped by key. `.entry(key(b)).or_default().push(b)` creates the group if needed and adds the row. `pi` is the same for the portal.
3. `let mut keys: Vec<&String> = bi.keys().collect(); keys.sort();` — a `HashMap` has no fixed order. Sorting makes the result the same every run.
4. `let Some(ps) = pi.get(k) else { continue };` — no portal row has this key, so the books row waits for the next pass.
5. `let ps: Vec<&&R> = if windowed { ps.iter().filter(|p| bs.iter().any(|b| days(&b.date, &p.date) <= win_days)).collect() } else { ps.iter().collect() };` — in P3 and P4 only portal rows within the date window of a books row remain.
6. `if bs.len() > 1 || ps.len() > 1 { ... AMBIGUOUS ... continue; }` — two books rows or two portal rows with the same key. The code adds all of them to the ambiguous sets and writes one AMBIGUOUS line. It does not pick one: that is the "never guessed" rule of the file header. Test `ambiguous_not_guessed` has books `7` and `007` against a single portal `7`, and expects no match.
7. `let (b, p) = (bs[0], ps[0]);` — exactly one on each side.
8. `let dt = b.taxable - p.taxable; let dx = b.tax - p.tax;` — differences in paise.
9. The three `flags.push(...)` lines record softer differences that did not stop the match: a different date (P3, P4), a different GSTIN (P2, P4 — same PAN, other state), and a number written differently (`b.no.trim() != p.no.trim()`, even though the normalised keys are the same).
10. `let bucket = if dt.abs() <= tol && dx.abs() <= tol { "MATCHED" } else { "VALUE_DIFF" };` — equal within tolerance is a match; otherwise the pair is linked but flagged as a value difference.

**To change it safely:**
- Test `passes` has one case for each pass. Add a case for any new pass or key.

### prototype/src/recon.rs: run, part 3: P5 proposals (lines 139–168)

**Purpose:** `// propose pairs with a similar number and the same value, only when each side has exactly one candidate`

**Flow:**
```text
 rest_b, rest_p (still unmatched, not ambiguous)
 candidate pairs: same GSTIN, same type, similar(number), |Δtaxable| ≤ tol, |Δtax| ≤ tol
 each pair counts candidates for its books row and its portal row
 both counts = 1 ──► PROPOSED line "Books X looks like 2B Y: accept or reject"
```

**Code (verbatim, lines 139–168 of prototype/src/recon.rs):**

```rust
    // P5: same GSTIN, similar number, value within tolerance -> proposal only, unique both ways
    let rest_b: Vec<&R> = books.iter().filter(|b| !used_b.contains(&b.id) && !ambiguous_b.contains(&b.id)).collect();
    let rest_p: Vec<&R> = portal.iter().filter(|p| !used_p.contains(&p.id) && !ambiguous_p.contains(&p.id)).collect();
    let mut cand: Vec<(i64, i64)> = vec![];
    for b in &rest_b {
        for p in &rest_p {
            if b.gstin == p.gstin && b.doc_type == p.doc_type && similar(&b.norm, &p.norm) && (b.taxable - p.taxable).abs() <= tol && (b.tax - p.tax).abs() <= tol {
                cand.push((b.id, p.id));
            }
        }
    }
    for (bid, pid) in &cand {
        let nb = cand.iter().filter(|c| c.0 == *bid).count();
        let np = cand.iter().filter(|c| c.1 == *pid).count();
        if nb == 1 && np == 1 {
            let b = rest_b.iter().find(|x| x.id == *bid).unwrap();
            let p = rest_p.iter().find(|x| x.id == *pid).unwrap();
            used_b.insert(*bid);
            used_p.insert(*pid);
            out.push(Line {
                books: Some(*bid),
                portal: Some(*pid),
                pass: "P5 similar number".into(),
                bucket: "PROPOSED".into(),
                flags: vec![format!("Books {} looks like 2B {}: accept or reject", b.no, p.no)],
                d_taxable: b.taxable - p.taxable,
                d_tax: b.tax - p.tax,
            });
        }
    }
```

**How it works, part by part:**
1. `let rest_b: Vec<&R> = books.iter().filter(|b| !used_b.contains(&b.id) && !ambiguous_b.contains(&b.id)).collect();` — what is left after P1–P4.
2. The nested `for b in &rest_b { for p in &rest_p { if ... { cand.push((b.id, p.id)); } } }` — compares every remaining pair. `b.gstin == p.gstin` is required here, because a similar number from another supplier is far more likely to be an accident.
3. `let nb = cand.iter().filter(|c| c.0 == *bid).count();` — how many candidates this books row has. `np` does the same for the portal row. `if nb == 1 && np == 1` — unique both ways, or no proposal.
4. `rest_b.iter().find(|x| x.id == *bid).unwrap()` — looks the row up again to write its number in the message. `.unwrap()` is safe because the id came from the same list.
5. The pair is marked used, and a `PROPOSED` line is written. The screen shows Accept and Reject buttons. A rejected proposal is stored with state `rejected`, which `gst.rs` filters out (`r.state<>'rejected'`).

### prototype/src/recon.rs: run, part 4: leftovers and ambiguous rows (lines 170–186)

**Purpose:** `// report what is still unmatched on each side, and every ambiguous row that was not already named in an ambiguous line`

**Flow:**
```text
 books left ──► ONLY_BOOKS "Not in 2B: ask supplier to file / check period"   (Δ = their values)
 portal left ──► ONLY_2B "Not in books: record or confirm not ours"           (Δ = negative of their values)
 ambiguous ids not shown as the head of an AMBIGUOUS line ──► one line each "Shares a key with another row"
```

**Code (verbatim, lines 170–186 of prototype/src/recon.rs):**

```rust
    for b in books.iter().filter(|b| !used_b.contains(&b.id) && !ambiguous_b.contains(&b.id)) {
        out.push(Line { books: Some(b.id), portal: None, pass: "-".into(), bucket: "ONLY_BOOKS".into(), flags: vec!["Not in 2B: ask supplier to file / check period".into()], d_taxable: b.taxable, d_tax: b.tax });
    }
    for p in portal.iter().filter(|p| !used_p.contains(&p.id) && !ambiguous_p.contains(&p.id)) {
        out.push(Line { books: None, portal: Some(p.id), pass: "-".into(), bucket: "ONLY_2B".into(), flags: vec!["Not in books: record or confirm not ours".into()], d_taxable: -p.taxable, d_tax: -p.tax });
    }
    // ambiguous rows that were not already reported as the head of an ambiguous line
    let heads_b: HashSet<i64> = out.iter().filter(|l| l.bucket == "AMBIGUOUS").filter_map(|l| l.books).collect();
    let heads_p: HashSet<i64> = out.iter().filter(|l| l.bucket == "AMBIGUOUS").filter_map(|l| l.portal).collect();
    for id in ambiguous_b.iter().filter(|i| !heads_b.contains(i)) {
        out.push(Line { books: Some(*id), portal: None, pass: "-".into(), bucket: "AMBIGUOUS".into(), flags: vec!["Shares a key with another row".into()], d_taxable: 0, d_tax: 0 });
    }
    for id in ambiguous_p.iter().filter(|i| !heads_p.contains(i)) {
        out.push(Line { books: None, portal: Some(*id), pass: "-".into(), bucket: "AMBIGUOUS".into(), flags: vec!["Shares a key with another row".into()], d_taxable: 0, d_tax: 0 });
    }
    out
}
```

**How it works, part by part:**
1. `d_taxable: b.taxable, d_tax: b.tax` for books-only, and `-p.taxable` for portal-only — the differences are signed from the books side, so portal-only rows show as negative.
2. `heads_b` — ids already shown as the first (head) row of an AMBIGUOUS line, collected with `.filter_map(|l| l.books)`. `filter_map` keeps only the `Some` values and unwraps them.
3. `for id in ambiguous_b.iter().filter(|i| !heads_b.contains(i))` — each remaining ambiguous id gets its own line, so every ambiguous row is visible and none is dropped.
4. `out` is returned as a `Vec<Line>`. The main file stores it in the `recon` table.

**To change it safely:**
- The text in `flags` is shown to users and some of it is used by `gst.rs` (bucket names). Keep the bucket names exactly: `MATCHED`, `VALUE_DIFF`, `PROPOSED`, `AMBIGUOUS`, `ONLY_BOOKS`, `ONLY_2B`, `NOT_CAPTURED`.

### prototype/src/recon.rs: tests (lines 188–243)

**Purpose:** `// executable examples of every pass, of the ambiguity rule and of the no-fuzzy-on-short-numbers rule`

**Flow:**
```text
 7 books rows, 6 portal rows ──► run(tol 100 paise, 30 days)
   1 exact ► P1 MATCHED     2 value 500 paise apart ► VALUE_DIFF     3 other state, same PAN ► P2
   4 date 18 days apart ► P3     5 only in books ► ONLY_BOOKS     6 no number ► NOT_CAPTURED
   7 ABC12345 vs ABC12346 ► PROPOSED       portal 15 ► ONLY_2B
```

**Code (verbatim, lines 188–243 of prototype/src/recon.rs):**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    fn r(id: i64, g: &str, no: &str, d: &str, t: Paise) -> R {
        R { id, gstin: g.into(), pan: crate::parse::pan_of(g), doc_type: "INV".into(), no: no.into(), norm: crate::parse::inv_norm(no), date: d.into(), taxable: t, tax: t * 18 / 100 }
    }
    #[test]
    fn passes() {
        let g = "33AABCS1429B1ZB";
        let g2 = "29AABCS1429B1ZC"; // same PAN, other state
        let books = vec![
            r(1, g, "SLC/101", "2026-04-10", 100000),
            r(2, g, "SLC-0102", "2026-04-11", 50000),
            r(3, g2, "B/77", "2026-04-12", 70000),
            r(4, g, "SLC/104", "2026-04-02", 30000),
            r(5, g, "X/1", "2026-04-15", 10000),
            r(6, g, "", "2026-04-15", 10000),
            r(7, g, "ABC12345", "2026-04-20", 90000),
        ];
        let portal = vec![
            r(11, g, "SLC/101", "2026-04-10", 100000),
            r(12, g, "SLC/102", "2026-04-11", 50500),
            r(13, "33AABCS1429B1ZB", "B/77", "2026-04-12", 70000),
            r(14, g, "SLC/104", "2026-04-20", 30000),
            r(15, g, "Y/9", "2026-04-15", 20000),
            r(17, g, "ABC12346", "2026-04-20", 90000),
        ];
        let out = run(&books, &portal, 100, 30);
        let find = |b: i64| out.iter().find(|l| l.books == Some(b)).unwrap();
        assert_eq!(find(1).bucket, "MATCHED");
        assert!(find(1).pass.starts_with("P1"));
        assert_eq!(find(2).bucket, "VALUE_DIFF");
        assert!(find(3).pass.starts_with("P2"));
        assert!(find(4).pass.starts_with("P3"));
        assert_eq!(find(5).bucket, "ONLY_BOOKS");
        assert_eq!(find(6).bucket, "NOT_CAPTURED");
        assert_eq!(find(7).bucket, "PROPOSED");
        assert!(out.iter().any(|l| l.portal == Some(15) && l.bucket == "ONLY_2B"));
    }
    #[test]
    fn ambiguous_not_guessed() {
        let g = "33AABCS1429B1ZB";
        let books = vec![r(1, g, "7", "2026-04-10", 100), r(2, g, "007", "2026-04-10", 100)];
        let portal = vec![r(11, g, "7", "2026-04-10", 100)];
        let out = run(&books, &portal, 100, 30);
        assert!(out.iter().all(|l| l.bucket == "AMBIGUOUS"));
        assert!(!out.iter().any(|l| l.bucket == "MATCHED"));
    }
    #[test]
    fn no_fuzzy_on_short() {
        assert!(!similar("A12", "A13"));
        assert!(similar("ABC12345", "ABC12346"));
        assert!(similar("TP2026001234", "TP2026001243"), "a swap of two digits is one slip");
        assert!(!similar("TP2026001234", "TP2026004321"));
    }
}
```

**How it works, part by part:**
1. `fn r(id, g, no, d, t) -> R` — a helper that builds a document. `pan: crate::parse::pan_of(g)` and `norm: crate::parse::inv_norm(no)` use the key builders from `parse.rs`. `tax: t * 18 / 100` makes tax 18% of taxable.
2. In `passes`, books 1 and portal 11 are identical, so P1 matches them. Books 2 (`SLC-0102`) and portal 12 (`SLC/102`) have the same normalised number, but the taxable differs by 500 paise, more than the 100 tolerance, so the bucket is `VALUE_DIFF`.
3. Books 3 has GSTIN `g2` (state 29) while the portal has `g` (state 33). The PAN is the same, so P2 matches.
4. Books 4 is dated 2026-04-02 and portal 14 is dated 2026-04-20: 18 days apart, inside 30, so P3 matches.
5. Books 5 has no partner (`ONLY_BOOKS`). Books 6 has an empty number (`NOT_CAPTURED`). Books 7 and portal 17 differ in the last digit and have the same value (`PROPOSED`). Portal 15 has no partner (`ONLY_2B`).
6. `let find = |b: i64| out.iter().find(|l| l.books == Some(b)).unwrap();` — a closure that finds the result line for a books id.
7. `ambiguous_not_guessed` — `7` and `007` normalise to the same key, so two books rows meet one portal row. Every line must be AMBIGUOUS and none MATCHED.
8. `no_fuzzy_on_short` — `A12`/`A13` are too short; `ABC12345`/`ABC12346` are similar; `TP2026001234`/`TP2026001243` are one swap apart and similar; `TP2026001234`/`TP2026004321` are not.

---

## prototype/src/report.rs

**What it does:** Writes any report as an XLSX file. A report is a list of `Sheet`s; each sheet has headers, widths, rows of typed `Cell`s and the columns to total. The same `Sheet` values feed `pdf.rs`. Fonts are Arial, headings 14 pt, body 12 pt, with Indian digit grouping for money. A header block under the title states client, FY, who generated the file and when, and the audit-chain head hash (these arrive in `meta`). This file has no test module; `pdf.rs` and the report tests in the main file use it.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `Cell` | 6–15 | Typed cell: text, money, number, bold text, bold money, attention money, empty |
| `Sheet` | 17–26 | One sheet of a report |
| `xlsx` | 28–102 | All sheets to XLSX bytes |

### prototype/src/report.rs: Cell and Sheet (lines 6–26)

**Purpose:** `// the two types every report is built from`

**Flow:**
```text
 report code ──► Vec<Sheet> ──► xlsx() or pdf::render()
 Cell::M(paise) is shown as rupees with Indian grouping; Cell::MX is the same in red for a non-zero difference
```

**Code (verbatim, lines 6–26 of prototype/src/report.rs):**

```rust
#[derive(Clone)]
pub enum Cell {
    T(String),
    M(i64), // paise
    N(i64),
    B(String), // bold text (section heads, totals)
    MB(i64),   // bold money (subtotals)
    MX(i64),   // money that needs attention (non-zero difference)
    E,         // empty
}

pub struct Sheet {
    pub name: String,
    pub title: String,
    pub headers: Vec<String>,
    pub widths: Vec<f64>,
    pub rows: Vec<Vec<Cell>>,
    pub totals: Vec<usize>, // column indexes to total (money columns)
    /// Statement layout (R10): freeze the particulars column and skip the autofilter.
    pub freeze_cols: u16,
}
```

**How it works, part by part:**
1. `pub enum Cell { T(String), M(i64), ... E }` — an `enum` is a type that is exactly one of several variants. `T(String)` carries text, `M(i64)` carries paise. `E` carries nothing. Code that handles a `Cell` must use `match`, and the compiler checks that every variant is covered.
2. The trailing `//` comments name the meaning of each variant. `N` is a plain number (a count), `B` bold text for subtotal labels, `MB` bold money, `MX` money that needs attention.
3. `Sheet.totals: Vec<usize>` — the column numbers to total at the foot. `freeze_cols: u16` — for statement layouts (R10) it freezes the particulars column and the autofilter is skipped.

**To change it safely:**
- A new `Cell` variant must be handled in `xlsx` and in `pdf::cell_text`.

### prototype/src/report.rs: xlsx, part 1: formats (lines 28–46)

**Purpose:** `// define the cell styles once: body, heading, label, header row, money, totals, attention`

**Flow:**
```text
 Workbook::new ──► Format objects (Arial 12 / 14, bold, borders, colours, money number format)
```

**Code (verbatim, lines 28–46 of prototype/src/report.rs):**

```rust
pub fn xlsx(meta: &[(&str, String)], sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    let mut wb = Workbook::new();
    let body = Format::new().set_font_name("Arial").set_font_size(12);
    let head = Format::new().set_font_name("Arial").set_font_size(14).set_bold();
    let label = Format::new().set_font_name("Arial").set_font_size(12).set_font_color(Color::RGB(0x5A4E54));
    let th = Format::new()
        .set_font_name("Arial")
        .set_font_size(12)
        .set_bold()
        .set_border_bottom(FormatBorder::Medium)
        .set_border_bottom_color(Color::RGB(0xC9590F))
        .set_text_wrap()
        .set_align(FormatAlign::Top);
    let money = Format::new().set_font_name("Arial").set_font_size(12).set_num_format("[>=10000000]##\\,##\\,##\\,##0.00;[>=100000]##\\,##\\,##0.00;##,##0.00");
    let money_t = money.clone().set_bold().set_border_top(FormatBorder::Thin).set_border_bottom(FormatBorder::Double);
    let bold = body.clone().set_bold();
    let money_b = money.clone().set_bold().set_border_top(FormatBorder::Thin);
    let money_x = money.clone().set_bold().set_font_color(Color::RGB(0xB3261E)).set_background_color(Color::RGB(0xFBE9E7));
    let tot_l = Format::new().set_font_name("Arial").set_font_size(12).set_bold().set_border_top(FormatBorder::Thin).set_border_bottom(FormatBorder::Double);
```

**How it works, part by part:**
1. `rust_xlsxwriter` is the library that writes XLSX. `Format::new().set_font_name("Arial").set_font_size(12)` uses the builder style: each call returns the changed format.
2. `Color::RGB(0xC9590F)` — a colour as a hexadecimal number (`0x` prefix). The header underline is orange; attention cells use red text on a pale red background.
3. `set_num_format("[>=10000000]##\\,##\\,##\\,##0.00;[>=100000]##\\,##\\,##0.00;##,##0.00")` — an Excel number format with conditions. Values from one crore use crore grouping, values from one lakh use lakh grouping, others use thousands. Excel stores rupees; the cell value is paise divided by 100.
4. `money.clone().set_bold()...` — `clone()` copies the format so each variant starts from the money format.

### prototype/src/report.rs: xlsx, part 2: write each sheet (lines 47–83)

**Purpose:** `// per sheet: title, header block, header row, then each row by cell type, adding money columns as it goes`

**Flow:**
```text
 sheet ──► title (row 0) ──► meta lines (client, FY, who, when, hash) ──► blank row ──► header row (widths, height 32)
 each row, each cell ──► match Cell: T text │ M money (also added to column sum) │ N number │ B bold │ MB │ MX │ E skip
```

**Code (verbatim, lines 47–83 of prototype/src/report.rs):**

```rust
    for s in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(&s.name).map_err(|e| e.to_string())?;
        ws.write_string_with_format(0, 0, &s.title, &head).map_err(|e| e.to_string())?;
        let mut r = 1u32;
        for (k, v) in meta {
            ws.write_string_with_format(r, 0, *k, &label).map_err(|e| e.to_string())?;
            ws.write_string_with_format(r, 1, v, &body).map_err(|e| e.to_string())?;
            r += 1;
        }
        r += 1;
        let hr = r;
        for (i, h) in s.headers.iter().enumerate() {
            ws.write_string_with_format(hr, i as u16, h, &th).map_err(|e| e.to_string())?;
            ws.set_column_width(i as u16, *s.widths.get(i).unwrap_or(&14.0)).map_err(|e| e.to_string())?;
        }
        ws.set_row_height(hr, 32).map_err(|e| e.to_string())?;
        let mut sums = vec![0i64; s.headers.len()];
        for (j, row) in s.rows.iter().enumerate() {
            let rr = hr + 1 + j as u32;
            for (i, c) in row.iter().enumerate() {
                let col = i as u16;
                match c {
                    Cell::T(t) => ws.write_string_with_format(rr, col, t, &body),
                    Cell::M(p) => {
                        sums[i] += p;
                        ws.write_number_with_format(rr, col, *p as f64 / 100.0, &money)
                    }
                    Cell::N(n) => ws.write_number_with_format(rr, col, *n as f64, &body),
                    Cell::B(t) => ws.write_string_with_format(rr, col, t, &bold),
                    Cell::MB(p) => ws.write_number_with_format(rr, col, *p as f64 / 100.0, &money_b),
                    Cell::MX(p) => ws.write_number_with_format(rr, col, *p as f64 / 100.0, &money_x),
                    Cell::E => continue,
                }
                .map_err(|e| e.to_string())?;
            }
        }
```

**How it works, part by part:**
1. `pub fn xlsx(meta: &[(&str, String)], sheets: &[Sheet]) -> Result<Vec<u8>, String>` — returns the file as bytes. Every library call returns a `Result`, and `.map_err(|e| e.to_string())?` turns each error into text and leaves early.
2. `let mut r = 1u32;` — `1u32` is the number 1 typed as an unsigned 32-bit integer, the row type the library wants.
3. `let mut sums = vec![0i64; s.headers.len()];` — one running total per column. Only `Cell::M` adds into it (`sums[i] += p;`), so counts and bold subtotals are not double counted.
4. `match c { Cell::T(t) => ws.write_string_with_format(rr, col, t, &body), ... Cell::E => continue, }` — every arm gives a `Result`; the single `.map_err(...)?` after the `match` handles all of them. `continue` skips an empty cell.
5. `*p as f64 / 100.0` — the one place paise become a float, at the moment of writing, because Excel numbers are floats.
6. `ws.set_column_width(i as u16, *s.widths.get(i).unwrap_or(&14.0))` — width from the sheet, or 14 if missing.

### prototype/src/report.rs: xlsx, part 3: filter, totals, print set-up (lines 84–102)

**Purpose:** `// add the autofilter, the totals row, freeze panes, landscape print set-up and footer`

**Flow:**
```text
 rows exist and no frozen columns ──► autofilter over the table
 totals listed ──► "Total (n rows)" and the sums, double underline
 freeze header, landscape, fit to one page wide, repeat header row, footer "VoucherFlow | page | sheet name"
 save to bytes
```

**Code (verbatim, lines 84–102 of prototype/src/report.rs):**

```rust
        let last = hr + s.rows.len() as u32;
        if !s.rows.is_empty() && s.freeze_cols == 0 {
            ws.autofilter(hr, 0, last, s.headers.len() as u16 - 1).map_err(|e| e.to_string())?;
        }
        if !s.totals.is_empty() {
            let tr = last + 1;
            ws.write_string_with_format(tr, 0, format!("Total ({} rows)", s.rows.len()), &tot_l).map_err(|e| e.to_string())?;
            for i in &s.totals {
                ws.write_number_with_format(tr, *i as u16, sums[*i] as f64 / 100.0, &money_t).map_err(|e| e.to_string())?;
            }
        }
        ws.set_freeze_panes(hr + 1, s.freeze_cols).map_err(|e| e.to_string())?;
        ws.set_landscape();
        ws.set_print_fit_to_pages(1, 0);
        ws.set_repeat_rows(hr, hr).map_err(|e| e.to_string())?;
        ws.set_footer("&L&\"Arial\"&10VoucherFlow&C&\"Arial\"&10Page &P of &N&R&\"Arial\"&10&A");
    }
    wb.save_to_buffer().map_err(|e| e.to_string())
}
```

**How it works, part by part:**
1. `let last = hr + s.rows.len() as u32;` — the last data row. `s.headers.len() as u16 - 1` is the last column.
2. `write_string_with_format(tr, 0, format!("Total ({} rows)", s.rows.len()), &tot_l)` — the label is built with `format!`.
3. `for i in &s.totals { ... sums[*i] as f64 / 100.0 ... }` — writes each total. `*i` reads the value behind the reference.
4. `set_freeze_panes(hr + 1, s.freeze_cols)` keeps the header visible. `set_print_fit_to_pages(1, 0)` means one page wide and as many tall as needed. `set_repeat_rows` repeats the header on each printed page.
5. The footer string uses Excel codes: `&L` left, `&C` centre, `&R` right, `&P` page, `&N` pages, `&A` sheet name.
6. `wb.save_to_buffer()` — the finished file as bytes, returned to the caller.

**To change it safely:**
- Because no test sits in this file, open a generated report in Excel after a change. Check the Indian grouping and the totals row.

---

## prototype/src/pdf.rs

**What it does:** A small hand-written PDF writer for report summaries: A4 landscape, built-in Helvetica (so no font is embedded), 14 pt headings, tables scaled to fit the page width. Text is WinAnsi, and the rupee sign is written as `Rs.`. It builds the PDF objects as text and writes the cross-reference table itself, so no PDF library is needed to write.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `W` | 7–10 | Helvetica character widths for characters 32 to 126 |
| `ascii`, `width`, `fit`, `esc` | 12–38 | Make text safe, measure it, shorten it, escape brackets |
| `Page` (`text`, `line`) | 40–51 | One page's drawing commands |
| `cell_text` | 53–62 | Cell to (text, right-aligned?, bold?) |
| `render` | 64–176 | Sheets to PDF bytes |
| `mod tests` | 178–191 | The PDF is well formed and readable |

### prototype/src/pdf.rs: text helpers (lines 7–38)

**Purpose:** `// replace characters the PDF font cannot show, measure text width, and shorten text with "..." to fit a column`

**Flow:**
```text
 text ──► ascii: ₹ → Rs., dashes → -, curly quotes → plain, others outside space..~ → ?
 width = sum of per-character widths × size ÷ 1000 (× 1.06 if bold)
 too wide? ──► keep characters while text + "..." still fits ──► add "..."
 esc: \ ( ) get a backslash
```

**Code (verbatim, lines 7–38 of prototype/src/pdf.rs):**

```rust
const W: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn ascii(s: &str) -> String {
    s.replace('\u{20b9}', "Rs.").replace(['\u{2013}', '\u{2014}', '\u{2212}'], "-").replace(['\u{2018}', '\u{2019}'], "'").replace(['\u{201c}', '\u{201d}'], "\"").replace('\u{00d7}', "x").chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).collect()
}

pub fn width(s: &str, size: f64, bold: bool) -> f64 {
    let w: u32 = s.chars().map(|c| W.get((c as usize).wrapping_sub(32)).copied().unwrap_or(556) as u32).sum();
    w as f64 * size / 1000.0 * if bold { 1.06 } else { 1.0 }
}

fn fit(s: &str, size: f64, max: f64, bold: bool) -> String {
    let s = ascii(s);
    if width(&s, size, bold) <= max {
        return s;
    }
    let mut out = String::new();
    for ch in s.chars() {
        if width(&format!("{out}{ch}..."), size, bold) > max {
            break;
        }
        out.push(ch);
    }
    out + "..."
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")
}
```

**How it works, part by part:**
1. `const W: [u16; 95]` — an array of 95 widths in thousandths of an em, for the 95 printable ASCII characters from space (32) to `~` (126).
2. `.replace(['\u{2013}', '\u{2014}', '\u{2212}'], "-")` — an array of characters is replaced by one text. `\u{20b9}` is the rupee sign written by its code point.
3. `.chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).collect()` — a character range `' '..='~'` (inclusive); anything outside becomes `?`.
4. `W.get((c as usize).wrapping_sub(32)).copied().unwrap_or(556)` — the index is the character code minus 32. `wrapping_sub` avoids a crash for codes below 32; a missing width defaults to 556 (the width of a digit). `as u32` widens before adding.
5. `fit` — loops over the characters and stops when adding the next one plus `...` would exceed `max`. `out + "..."` joins a `String` and a literal.
6. `esc` — PDF text strings use brackets, so brackets and backslashes need a backslash in front.

### prototype/src/pdf.rs: Page and cell_text (lines 40–62)

**Purpose:** `// emit PDF drawing commands for text and lines, and turn a Cell into text with its alignment`

**Flow:**
```text
 text(x, y, size, bold, s) ──► "BT /F1 9.0 Tf x y Td (text) Tj ET"
 line(x1, y1, x2, y2, w)   ──► "w w x1 y1 m x2 y2 l S"
 Cell ──► (text, right?, bold?)   ISO date text ──► dd-mm-yyyy;  money ──► Indian grouping via crate::money, right aligned
```

**Code (verbatim, lines 40–62 of prototype/src/pdf.rs):**

```rust
struct Page {
    ops: String,
}

impl Page {
    fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, s: &str) {
        self.ops += &format!("BT /{} {size:.1} Tf {x:.1} {y:.1} Td ({}) Tj ET\n", if bold { "F2" } else { "F1" }, esc(&ascii(s)));
    }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64) {
        self.ops += &format!("{w:.2} w {x1:.1} {y1:.1} m {x2:.1} {y2:.1} l S\n");
    }
}

fn cell_text(c: &Cell) -> (String, bool, bool) {
    match c {
        Cell::T(t) => (if t.len() == 10 && t.as_bytes().get(4) == Some(&b'-') { crate::dmy(t) } else { t.clone() }, false, false),
        Cell::M(p) => (crate::money(*p), true, false),
        Cell::N(n) => (n.to_string(), true, false),
        Cell::B(t) => (t.clone(), false, true),
        Cell::MB(p) | Cell::MX(p) => (crate::money(*p), true, true),
        Cell::E => (String::new(), false, false),
    }
}
```

**How it works, part by part:**
1. `struct Page { ops: String }` — a page is the text of its drawing operators. No `pub`: private to the file.
2. `impl Page { fn text(&mut self, ...) { self.ops += &format!(...); } }` — `&mut self` allows the method to change the page. In the PDF operators, `BT`/`ET` begin and end text, `Tf` sets the font and size (`F1` regular, `F2` bold), `Td` moves to a point, `Tj` shows the string. For lines, `m` moves, `l` draws, `S` strokes.
3. `{size:.1}` in `format!` prints a decimal with one digit.
4. `cell_text` returns a three-part tuple. `Cell::MB(p) | Cell::MX(p) => ...` — one match arm for two variants that carry the same data.
5. `t.len() == 10 && t.as_bytes().get(4) == Some(&b'-')` — a quick test for an ISO date such as `2026-04-18`, shown as `18-04-2026` through `crate::dmy`.

### prototype/src/pdf.rs: render, part 1: page layout and rows (lines 64–123)

**Purpose:** `// for each sheet, scale the columns to the page, draw title or "(continued)", header, and as many rows as fit`

**Flow:**
```text
 page 842 × 595 pt, margin 36 ──► usable width ──► columns scaled by their widths ──► font size 6 to 9 pt
 per sheet: sums of money columns
 loop per page:
   first page: title + orange rule + meta lines (4 per line);  later pages: "<title> (continued)"
   header row + rule ──► rows while there is room (y above the margin + 24)
```

**Code (verbatim, lines 64–123 of prototype/src/pdf.rs):**

```rust
/// Renders the report sheets. `meta` lines go under the title of every sheet's first page.
pub fn render(report_title: &str, meta: &[(&str, String)], sheets: &[Sheet]) -> Vec<u8> {
    let (pw, ph, mx) = (842.0, 595.0, 36.0);
    let usable = pw - 2.0 * mx;
    let mut pages: Vec<Page> = vec![];
    let foot = meta.iter().find(|m| m.0 == "Client").map(|m| m.1.clone()).unwrap_or_default();
    for sh in sheets {
        let total_w: f64 = sh.widths.iter().sum::<f64>().max(1.0);
        let scale = usable / total_w;
        let cols: Vec<f64> = sh.widths.iter().map(|w| w * scale).collect();
        let size = (7.0 * (scale / 5.0)).clamp(6.0, 9.0);
        let row_h = size + 4.0;
        let mut sums = vec![0i64; sh.headers.len()];
        for r in &sh.rows {
            for (k, c) in r.iter().enumerate() {
                if let Cell::M(p) = c {
                    sums[k] += p;
                }
            }
        }
        let mut i = 0usize;
        let mut first = true;
        loop {
            let mut p = Page { ops: "0 0 0 RG 0 0 0 rg\n".into() };
            let mut y = ph - mx - 14.0;
            if first {
                p.text(mx, y, 14.0, true, &format!("{report_title}: {}", sh.title));
                p.ops += "0.72 0.53 0.04 RG\n";
                p.line(mx, y - 5.0, mx + usable, y - 5.0, 1.6);
                p.ops += "0 0 0 RG\n";
                y -= 20.0;
                for chunk in meta.chunks(4) {
                    p.text(mx, y, 8.0, false, &chunk.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("    "));
                    y -= 11.0;
                }
                y -= 6.0;
            } else {
                p.text(mx, y, 10.0, true, &format!("{} (continued)", sh.title));
                y -= 18.0;
            }
            // header
            let mut x = mx;
            for (k, h) in sh.headers.iter().enumerate() {
                p.text(x + 2.0, y, size, true, &fit(h, size, cols[k] - 4.0, true));
                x += cols[k];
            }
            p.line(mx, y - 3.0, mx + usable, y - 3.0, 0.6);
            y -= row_h;
            while i < sh.rows.len() && y > mx + 24.0 {
                let mut x = mx;
                for (k, c) in sh.rows[i].iter().enumerate() {
                    let (t, right, bold) = cell_text(c);
                    let t = fit(&t, size, cols[k] - 4.0, bold);
                    let tx = if right { x + cols[k] - 2.0 - width(&t, size, bold) } else { x + 2.0 };
                    p.text(tx, y, size, bold, &t);
                    x += cols[k];
                }
                y -= row_h;
                i += 1;
            }
```

**How it works, part by part:**
1. `let (pw, ph, mx) = (842.0, 595.0, 36.0);` — page width, height and margin in points. A4 landscape is about 842 × 595.
2. `let scale = usable / total_w; let cols: Vec<f64> = sh.widths.iter().map(|w| w * scale).collect();` — the same column widths as the XLSX, stretched to the page. `let size = (7.0 * (scale / 5.0)).clamp(6.0, 9.0);` — font size follows the scale but stays between 6 and 9.
3. `let foot = meta.iter().find(|m| m.0 == "Client").map(|m| m.1.clone()).unwrap_or_default();` — the client name for the page footer.
4. `loop { ... if done { break; } }` — an endless loop that ends with `break`. Each turn makes one page. `i` is the next row to draw, so a long sheet continues on the next page.
5. `for chunk in meta.chunks(4)` — `chunks` splits the list into groups of four, one line each.
6. `while i < sh.rows.len() && y > mx + 24.0 { ... }` — draw rows until the page is full. PDF's `y` starts at the bottom, so `y -= row_h` moves down.
7. `let tx = if right { x + cols[k] - 2.0 - width(&t, size, bold) } else { x + 2.0 };` — right-aligned money is placed by measuring its width.

### prototype/src/pdf.rs: render, part 2: totals and footers (lines 124–151)

**Purpose:** `// draw the totals row on the last page of a sheet, an empty-sheet note, and a footer with page numbers`

**Flow:**
```text
 sheet finished and has totals ──► rule, "Total", each total right aligned
 no rows ──► "No records."
 push page ──► first = false ──► done? stop
 after all sheets: footer on each page "Client | VoucherFlow version | page k of n"
```

**Code (verbatim, lines 124–151 of prototype/src/pdf.rs):**

```rust
            let done = i >= sh.rows.len();
            if done && !sh.totals.is_empty() && !sh.rows.is_empty() {
                p.line(mx, y + row_h - 3.0, mx + usable, y + row_h - 3.0, 0.4);
                let mut x = mx;
                for (k, w) in cols.iter().enumerate() {
                    if k == 0 {
                        p.text(x + 2.0, y, size, true, "Total");
                    } else if sh.totals.contains(&k) {
                        let t = crate::money(sums[k]);
                        p.text(x + w - 2.0 - width(&t, size, true), y, size, true, &t);
                    }
                    x += w;
                }
            }
            if sh.rows.is_empty() {
                p.text(mx, y, size + 1.0, false, "No records.");
            }
            pages.push(p);
            first = false;
            if done {
                break;
            }
        }
    }
    let n = pages.len();
    for (k, p) in pages.iter_mut().enumerate() {
        p.text(mx, 20.0, 7.0, false, &format!("{foot}  |  VoucherFlow {}  |  page {} of {n}", crate::VERSION, k + 1));
    }
```

**How it works, part by part:**
1. `let done = i >= sh.rows.len();` — true once every row has been drawn. Totals appear only then.
2. `pages.push(p);` — moves the finished page into the list. After this line `p` cannot be used; Rust enforces that.
3. `let n = pages.len(); for (k, p) in pages.iter_mut().enumerate() { p.text(...) }` — page count is known only now, so footers are added last. `crate::VERSION` is the program version from `main.rs`.

### prototype/src/pdf.rs: render, part 3: PDF objects, xref and trailer (lines 152–176)

**Purpose:** `// assemble the PDF file: catalog, page tree, two fonts, a page and content object per page, cross-reference table`

**Flow:**
```text
 objects: 1 Catalog ► 2 Pages (Kids) ► 3 Helvetica ► 4 Helvetica-Bold ► (page, content) pairs from 5
 header "%PDF-1.4" ──► each object "n 0 obj ... endobj" noting its byte offset
 xref table (10-digit offsets) ──► trailer (Size, Root) ──► startxref ──► %%EOF
```

**Code (verbatim, lines 152–176 of prototype/src/pdf.rs):**

```rust
    // objects: 1 catalog, 2 pages, 3 F1, 4 F2, then (page, content) pairs
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Count {n} /Kids [{}] >>", (0..n).map(|k| format!("{} 0 R", 5 + 2 * k)).collect::<Vec<_>>().join(" ")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into(),
    ];
    for (k, p) in pages.iter().enumerate() {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", 6 + 2 * k));
        objs.push(format!("<< /Length {} >>\nstream\n{}endstream", p.ops.len(), p.ops));
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offs = vec![];
    for (k, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", k + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}
```

**How it works, part by part:**
1. `let mut objs: Vec<String> = vec![ "<< /Type /Catalog /Pages 2 0 R >>".into(), ... ];` — a PDF file is numbered objects. `2 0 R` means "object 2, generation 0, by reference".
2. `(0..n).map(|k| format!("{} 0 R", 5 + 2 * k))` — page `k` is object `5 + 2k` and its content stream is the next number.
3. `format!("<< /Length {} >>\nstream\n{}endstream", p.ops.len(), p.ops)` — a content stream states its length in bytes. The text is ASCII, so `len()` is right.
4. `let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();` — a byte string; the four high bytes tell programs the file is binary.
5. `offs.push(out.len());` — the byte offset of each object, recorded before it is written.
6. `format!("{o:010} 00000 n \n")` — the cross-reference entry: offset padded to 10 digits. The trailer points to the `xref` position with `startxref`.

**To change it safely:**
- The test below reads the output back with `lopdf`. Any change to object numbers must keep `5 + 2k` and `6 + 2k` consistent.

### prototype/src/pdf.rs: tests (lines 178–191)

**Purpose:** `// prove the PDF starts and ends correctly, is read by a PDF library, runs over two pages, and shows the text`

**Flow:**
```text
 120 rows ──► render ──► starts "%PDF-1.4", ends "%%EOF\n" ──► lopdf loads it ──► 2+ pages ──► page 1 text contains "Party 0 Rs."
```

**Code (verbatim, lines 178–191 of prototype/src/pdf.rs):**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_is_well_formed_and_readable() {
        let sh = Sheet { name: "S".into(), title: "Test (one)".into(), headers: vec!["Party".into(), "Amount".into()], widths: vec![30.0, 15.0], rows: (0..120).map(|k| vec![Cell::T(format!("Party {k} \u{20b9}")), Cell::M(k * 100)]).collect(), totals: vec![1], freeze_cols: 0 };
        let b = render("R0", &[("Client", "Demo".into())], &[sh]);
        assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
        let doc = lopdf::Document::load_mem(&b).expect("lopdf reads it");
        assert!(doc.get_pages().len() >= 2);
        let txt = doc.extract_text(&[1]).unwrap();
        assert!(txt.contains("Party 0 Rs."), "{txt}");
    }
}
```

**How it works, part by part:**
1. `(0..120).map(|k| vec![Cell::T(format!("Party {k} \u{20b9}")), Cell::M(k * 100)]).collect()` — builds 120 rows in one expression. Rupee signs test the `Rs.` replacement.
2. `lopdf::Document::load_mem(&b).expect("lopdf reads it")` — `expect` stops the test with that message if loading fails.
3. `doc.get_pages().len() >= 2` — 120 rows cannot fit on one page, so the continuation logic is tested too.

---

## prototype/src/itref.rs

**What it does:** One table of Income-tax references used in auditor flags: the Income-tax Act, 2025 section (in force from 01-04-2026) next to the 1961 section for the transition. Flags start with a plain label (such as "TDS prof fee 10%") that reads the same under both Acts. The header comment says the serial numbers of the section 393(1) table come from published crosswalks and must be checked against the enacted text. If a number differs, this one table is the only place to change.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `Ref` | 7–17 | One reference: key, label, both Acts, rate, threshold |
| `REFS` | 19–29 | The nine references |
| `get` | 31–33 | Look up by key |
| `cite` | 35–39 | Text for a flag: label, 2025 section, old section |
| `mod tests` | 41–50 | Every entry has both Acts; one exact citation |

### prototype/src/itref.rs: Ref, REFS, get, cite (lines 7–39)

**Purpose:** `// a fixed table of tax references and two functions to find one and write its citation`

**Flow:**
```text
 key "tds_prof10" ──► get ──► Ref ──► cite ──► "TDS prof fee 10%: IT Act 2025 s.393(1) Table Sl. 6(iii) (old 194J(b))"
```

**Code (verbatim, lines 7–39 of prototype/src/itref.rs):**

```rust
pub struct Ref {
    pub key: &'static str,
    /// short label used in flags and reports
    pub label: &'static str,
    /// Income-tax Act, 2025
    pub act2025: &'static str,
    /// Income-tax Act, 1961 (transition reference)
    pub act1961: &'static str,
    pub rate: &'static str,
    pub threshold: &'static str,
}

pub const REFS: &[Ref] = &[
    Ref { key: "tds_contract", label: "TDS contractors", act2025: "s.393(1) Table Sl. 6(i)", act1961: "194C", rate: "1% individual/HUF, 2% others", threshold: "30,000 single; 1,00,000 in the year" },
    Ref { key: "tds_prof10", label: "TDS prof fee 10%", act2025: "s.393(1) Table Sl. 6(iii)", act1961: "194J(b)", rate: "10% (professional services, director fees, royalty)", threshold: "50,000 in the year (director fees: nil)" },
    Ref { key: "tds_prof2", label: "TDS prof fee 2%", act2025: "s.393(1) Table Sl. 6(iii)", act1961: "194J(a)", rate: "2% (technical services, call centre)", threshold: "50,000 in the year" },
    Ref { key: "tds_rent10", label: "TDS rent 10%", act2025: "s.393(1) Table Sl. 2(ii)", act1961: "194-I(b)", rate: "10% (land, building, furniture)", threshold: "50,000 a month" },
    Ref { key: "tds_rent2", label: "TDS rent 2%", act2025: "s.393(1) Table Sl. 2(ii)", act1961: "194-I(a)", rate: "2% (plant, machinery, equipment)", threshold: "50,000 a month" },
    Ref { key: "tds_comm", label: "TDS commission 2%", act2025: "s.393(1) Table Sl. 1(ii)", act1961: "194H", rate: "2%", threshold: "20,000 in the year" },
    Ref { key: "cash_exp", label: "Cash expense limit", act2025: "s.36(4)", act1961: "40A(3)", rate: "Expense disallowed", threshold: "10,000 to one person in a day (35,000 for goods carriage)" },
    Ref { key: "cash_rcpt", label: "Cash receipt limit", act2025: "s.186", act1961: "269ST", rate: "Penalty equal to the receipt", threshold: "2,00,000 or more" },
    Ref { key: "cash_loan", label: "Cash loan or deposit", act2025: "s.185", act1961: "269SS", rate: "Penalty equal to the loan or deposit", threshold: "20,000 or more" },
];

pub fn get(key: &str) -> &'static Ref {
    REFS.iter().find(|r| r.key == key).expect("known reference key")
}

/// "TDS prof fee 10%: IT Act 2025 s.393(1) Table Sl. 6(iii) (old 194J(b))"
pub fn cite(key: &str) -> String {
    let r = get(key);
    format!("{}: IT Act 2025 {} (old {})", r.label, r.act2025, r.act1961)
}
```

**How it works, part by part:**
1. `pub struct Ref { pub key: &'static str, ... }` — every field is `&'static str`: fixed text inside the program, so the table needs no allocation.
2. `pub const REFS: &[Ref] = &[ Ref { key: "tds_contract", ... }, ... ];` — a constant list of records. Examples: `194C` contractors (1% individual/HUF, 2% others), `194J(b)` 10%, `194J(a)` 2%, `194-I` rent 10% and 2%, `194H` commission 2%, `40A(3)` cash expense, `269ST` cash receipt, `269SS` cash loan.
3. `REFS.iter().find(|r| r.key == key).expect("known reference key")` — `find` returns an `Option`; `expect` stops with that message if a key is not in the table. A wrong key is a programming error, not a data error, so a stop is acceptable.
4. `-> &'static Ref` — the result borrows from the constant list.
5. `format!("{}: IT Act 2025 {} (old {})", r.label, r.act2025, r.act1961)` — builds the citation.

**To change it safely:**
- Section numbers are text in `REFS`. Callers use only keys, so editing a section number changes every flag.

### prototype/src/itref.rs: tests (lines 41–50)

**Purpose:** `// make sure no reference lacks either Act, and fix one citation word for word`

**Flow:**
```text
 each Ref ──► act2025, act1961, label not empty ──► cite("tds_contract") equals the expected text
```

**Code (verbatim, lines 41–50 of prototype/src/itref.rs):**

```rust
#[cfg(test)]
mod tests {
    #[test]
    fn every_ref_has_both_acts() {
        for r in super::REFS {
            assert!(!r.act2025.is_empty() && !r.act1961.is_empty() && !r.label.is_empty());
        }
        assert_eq!(super::cite("tds_contract"), "TDS contractors: IT Act 2025 s.393(1) Table Sl. 6(i) (old 194C)");
    }
}
```

**How it works, part by part:**
1. `for r in super::REFS { assert!(...); }` — `super::` reaches the parent module. `assert!` fails the test if its condition is false.
2. `assert_eq!(super::cite("tds_contract"), "TDS contractors: IT Act 2025 s.393(1) Table Sl. 6(i) (old 194C)");` — one exact text, so a change of wording is noticed.

---

## How the nine files fit together

```text
 bank CSV/XLS ──► parse::read_bank ───────────────┐
 bank PDF ──► pdfbank::text ──(scan)──► ocr ──────┤► BankRead ──► classify ──► tally::build_bank ──► Tally XML ─┐
 sales/purchase register ──► parse::read_register ┤                                                              ├► post_raw ► Tally
 GSTR-1 / GSTR-2B JSON ──► parse::read_gstr1/2b ──┴► Doc ──► tally::build_doc ──────────────────────────────────┘
 books Doc + GSTR-2B Doc ──► recon::run ──► gst::r13, letters
 database ──► gst::r11, r12, r13 ──► Sheet ──► report::xlsx / pdf::render
 itref ──► auditor flags
```
