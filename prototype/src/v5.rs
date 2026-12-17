//! Routes added in 0.5: ledger suggestions and the chart library (coa), rate-wise ledger map (ledmap),
//! global rules (firm), masters before entries (masters), Tally masters XML import and outbox download.

use crate::{coa, db, es, firm, i, ledmap, masters, qj, s, tally, App, Out};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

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

/// Creates the missing masters now (Tally live, or an import file in the outbox when Tally does not answer).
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
