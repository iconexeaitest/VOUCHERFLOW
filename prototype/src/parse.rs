//! File readers and normalisation. Money is integer paise throughout; dates are ISO (YYYY-MM-DD).
//! Principles: columns are found by header words, never by position; a row that cannot be read is
//! reported, never guessed; amounts are parsed without floating point.

use calamine::{open_workbook_auto_from_rs, Data, Reader};
use serde_json::Value;
use std::io::Cursor;

pub type Paise = i64;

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

// ---------------------------------------------------------------- tables (CSV / Excel)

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

// ---------------------------------------------------------------- bank statements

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

// ---------------------------------------------------------------- sales / purchase registers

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

// ---------------------------------------------------------------- portal JSON (GSTR-2B, GSTR-1)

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

/// GSTR-1: B2B invoices (document level). B2CS is summary data and is reported, not posted.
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

/// GSTR-1 (or GSTR-1A) download. Returns documents with their section in `sec`:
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

#[cfg(test)]
mod tests {
    #[test]
    fn preset_amount_with_drcr_and_mdy() {
        let t = "Statement of account\nTxn Dt,Remarks,Amt,Type,Bal\n04/02/2026,NEFT KAVERI,1000.00,CR,5000.00\n04/03/2026,CHQ 101 RENT,400.00,DR,4600.00\n";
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
