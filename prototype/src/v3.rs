//! Version 0.3 services and their routes: snapshot backups, the inbox folder, the custom file formats
//! (.vfrules, .vfq, .vfwp), sign-off and period lock, Tally party masters, read-back and bank book (BRS),
//! GST working-paper actions, bank depth, the learner's similarity and ageing, AI and Zoho settings.

use crate::report::{Cell, Sheet};
use crate::{ai, bankx, cred, db, es, gst, i, ids, qj, s, tally, App, Out};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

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

// ------------------------------------------------------------------ snapshot backups

fn backup_dir(app: &App) -> PathBuf {
    app.dir.join("backups").join(stem(app))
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

fn backups(app: &App) -> Vec<Value> {
    let mut v: Vec<Value> = std::fs::read_dir(backup_dir(app))
        .map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".vfw")).map(|e| json!({"name": e.file_name().to_string_lossy(), "bytes": e.metadata().map(|m| m.len()).unwrap_or(0)})).collect())
        .unwrap_or_default();
    v.sort_by_key(|x| std::cmp::Reverse(s(x, "name")));
    v
}

// ------------------------------------------------------------------ inbox folder

fn inbox_dir(app: &App) -> PathBuf {
    app.dir.join("inbox").join(stem(app))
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

// ------------------------------------------------------------------ custom formats

/// .vfrules: the client's rules as JSON with a SHA-256 of the rule list, so an edited file is refused.
pub fn export_rules(c: &Connection) -> Result<Vec<u8>, String> {
    let rules = qj(c, "SELECT pattern, ledger, vtype, direction, priority FROM rule WHERE active=1 ORDER BY priority, id", &[])?;
    let body = serde_json::to_string(&rules).map_err(es)?;
    let v = json!({"format": "vfrules", "version": 1, "created": db::now(), "rules": rules, "sha256": db::sha256_hex(body.as_bytes())});
    serde_json::to_vec_pretty(&v).map_err(es)
}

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

/// .vfq: open queries as an Excel file the client can fill in. A hidden sheet marks it, and the
/// query numbers let the replies come back to the right query.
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
        }
    }
    app.audit("queries.import", &format!("{n} replies from client file sha256 {}", db::sha256_hex(bytes)))?;
    Ok(json!({"kind": "queries", "rows": n, "notes": [format!("{n} client replies recorded in Q1")], "skipped": []}))
}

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

// ------------------------------------------------------------------ Tally: party masters, read-back, bank book

fn tally_conn(c: &Connection) -> (String, String, bool) {
    (db::meta_get(c, "tally_host"), db::meta_get(c, "tally_port"), db::meta_get(c, "tally_encoding") == "utf16")
}

fn party_masters(app: &App) -> Result<Value, String> {
    let c = app.c()?;
    let have: Vec<String> = crate::ledger_cache(c);
    let parties = qj(c, "SELECT party, MAX(gstin) gstin, MAX(pos) pos, MAX(kind) kind FROM doc WHERE kind IN ('sales','purchase') AND party<>'' GROUP BY UPPER(party)", &[])?;
    let todo: Vec<&Value> = parties.iter().filter(|p| !have.contains(&s(p, "party").to_uppercase())).collect();
    if todo.is_empty() {
        return Ok(json!({"created": 0, "message": "Every party is already a ledger in the Tally list (fetch the list in S2 first)"}));
    }
    let inner: String = todo
        .iter()
        .map(|p| {
            let g = s(p, "gstin");
            let st = if g.len() >= 2 { g[..2].to_string() } else { s(p, "pos") };
            tally::party_master_xml(&s(p, "party"), if s(p, "kind") == "sales" { "Sundry Debtors" } else { "Sundry Creditors" }, &g, &st)
        })
        .collect();
    let env = tally::envelope_vouchers(&app.company(), &inner);
    let (h, p, u) = tally_conn(c);
    match tally::post_raw(&h, &p, &env, 60, u) {
        Ok(raw) => {
            let r = tally::parse_resp(&raw);
            app.audit("tally.party_masters", &format!("{} parties: created {} altered {} errors {} {}", todo.len(), r.created, r.altered, r.errors, r.line_error))?;
            Ok(json!({"created": r.created, "errors": r.errors, "message": r.line_error, "sent": todo.len()}))
        }
        Err(e) if e.starts_with("CONNECT") => {
            let f = app.outbox()?.join(format!("tally_party_masters_{}.xml", stamp()));
            std::fs::write(&f, &env).map_err(es)?;
            app.audit("tally.party_masters", &format!("Tally offline; {} masters written to {}", todo.len(), f.display()))?;
            Ok(json!({"created": 0, "errors": 0, "sent": todo.len(), "message": format!("Tally not reachable: masters saved as {} for import", f.display())}))
        }
        Err(e) => Err(e),
    }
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

// ------------------------------------------------------------------ routes

// ------------------------------------------------------------------ bank formats (B4)
// Kept for the PC, not per client: header names are not client data.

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
                let row: Option<(String, i64, String, String, String)> = c.query_row("SELECT narr, debit, ledger, vtype, basis FROM bank WHERE id=?1 AND (basis LIKE 'AI%' OR basis LIKE 'Similar%')", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional().map_err(es)?;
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
        // Tally
        ("POST", "/api/tally/party_masters") => ok(party_masters(app)?),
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
            std::fs::copy(backup_dir(app).join(&name), app.clients_dir().join(&to)).map_err(es)?;
            app.audit("backup.restore", &format!("{name} copied to {to}; the current workspace is unchanged"))?;
            ok(json!({"file": to}))
        }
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
