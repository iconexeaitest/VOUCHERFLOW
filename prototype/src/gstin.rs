//! Lookup agent: party names for GSTINs. GSTR-1 JSON gives the buyer's GSTIN but not the name.
//! Cheapest source first:
//!   1. Offline check: check digit, state code, PAN inside the GSTIN.
//!   2. The firm-wide name table (`gname` in firm.vfdb): each GSTIN is fetched once and reused for every client.
//!   3. This client's own records: another document with the same GSTIN and a name.
//!   4. The portal. Two ways:
//!      a. Public Search Taxpayer page, no login. VoucherFlow shows the portal's captcha image and the
//!      operator types it. VoucherFlow never reads, solves or guesses a captcha. One search per captcha.
//!      This has its own office switch (S1), OFF by default. It needs no written-permission reference
//!      because it uses no login.
//!      b. When the client's route is the automated portal session, the session searches the names after
//!      sign-in (no captcha on the signed-in page) and leaves them in the portal inbox; `collect` reads them.
//!
//! A cancelled or suspended GSTIN is reported, because input tax credit on it is at risk.

use crate::{db, es, firm, qj, s, App};
use rusqlite::params;
use serde_json::{json, Value};
use std::io::Read as _;
use std::sync::Mutex;

/// The GSTIN whose captcha is on screen, and the portal cookie that goes with that captcha.
static PEND: Mutex<Option<(String, String)>> = Mutex::new(None);

const SEARCH: &str = r#"{
 "captcha_url": "https://services.gst.gov.in/services/captcha",
 "search_url": "https://services.gst.gov.in/services/api/search/taxpayerDetails",
 "auth_search_url": "https://services.gst.gov.in/services/auth/api/search/tp",
 "referer": "https://services.gst.gov.in/services/searchtp",
 "tally_lookup_url": "https://tallysolutions.com/business-tools-templates/gstin-verification-search/",
 "public_page_url": "https://services.gst.gov.in/services/searchtp"
}"#;

/// Search settings: the built-in defaults, overridden key by key by `gstin_search.json` in the data folder.
pub fn cfg(dir: &std::path::Path) -> Value {
    let mut v: Value = serde_json::from_str(SEARCH).unwrap_or(json!({}));
    if let Some(o) = std::fs::read_to_string(dir.join("gstin_search.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        if let (Some(m), Some(src)) = (v.as_object_mut(), o.as_object()) {
            for (k, x) in src {
                m.insert(k.clone(), x.clone());
            }
        }
    }
    v
}

/// What the GSTIN itself tells, with no network call.
pub fn check(g: &str) -> Result<Value, String> {
    let g = g.trim().to_uppercase();
    if g.len() != 15 {
        return Err(format!("{g}: a GSTIN has 15 characters"));
    }
    if !crate::parse::gstin_ok(&g) {
        return Err(format!("{g}: the check digit is wrong"));
    }
    let st: u32 = g[..2].parse().map_err(|_| format!("{g}: the first two characters must be the state code"))?;
    if !(1..=38).contains(&st) && st != 97 && st != 99 {
        return Err(format!("{g}: {st:02} is not a state code"));
    }
    let pan = &g[2..12];
    let holder = match pan.as_bytes()[3] {
        b'C' => "Company",
        b'P' => "Individual",
        b'H' => "HUF",
        b'F' => "Firm or LLP",
        b'A' => "Association of persons",
        b'T' => "Trust",
        b'B' => "Body of individuals",
        b'L' => "Local authority",
        b'J' => "Artificial juridical person",
        b'G' => "Government",
        _ => "Other",
    };
    Ok(json!({"gstin": g, "state": format!("{st:02}"), "pan": pan, "holder": holder}))
}

/// One portal answer in the shape VoucherFlow keeps. Accepts the public and the signed-in search answers.
pub fn from_portal(v: &Value) -> Option<Value> {
    let v = v.get("data").filter(|d| d.is_object()).unwrap_or(v);
    let legal = s(v, "lgnm");
    let g = s(v, "gstin").to_uppercase();
    if legal.is_empty() || g.len() != 15 {
        return None;
    }
    Some(json!({"gstin": g, "legal": legal.trim(), "trade": s(v, "tradeNam").trim(), "status": s(v, "sts"), "constitution": s(v, "ctb"), "reg_date": s(v, "rgdt"), "cancel_date": s(v, "cxdt"), "taxpayer_type": s(v, "dty"), "jurisdiction": s(v, "stj")}))
}

pub fn cached(g: &str) -> Option<Value> {
    let f = firm::open().ok()?;
    qj(&f, "SELECT * FROM gname WHERE gstin=?1", &[&g.to_uppercase()]).ok()?.pop()
}

/// The name the books use for this GSTIN: the legal name, or the trade name when the client chose that in S1.
pub fn party_name(c: &rusqlite::Connection, rec: &Value) -> String {
    let trade = s(rec, "trade");
    if db::meta_get(c, "gstin_name_use") == "trade" && !trade.is_empty() {
        trade
    } else {
        s(rec, "legal")
    }
}

/// Stores one name record in the firm table and fills this client's documents that lack a name.
pub fn save(app: &App, rec: &Value, source: &str) -> Result<i64, String> {
    let f = firm::open()?;
    f.execute(
        "INSERT INTO gname(gstin,legal,trade,status,constitution,reg_date,cancel_date,taxpayer_type,jurisdiction,source,fetched) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(gstin) DO UPDATE SET legal=?2,trade=?3,status=?4,constitution=?5,reg_date=?6,cancel_date=?7,taxpayer_type=?8,jurisdiction=?9,source=?10,fetched=?11",
        params![s(rec, "gstin"), s(rec, "legal"), s(rec, "trade"), s(rec, "status"), s(rec, "constitution"), s(rec, "reg_date"), s(rec, "cancel_date"), s(rec, "taxpayer_type"), s(rec, "jurisdiction"), source, db::now()],
    )
    .map_err(es)?;
    let mut n = 0;
    if let Some(c) = &app.conn {
        let name = party_name(c, rec);
        n = c.execute("UPDATE doc SET party=?1 WHERE gstin=?2 AND COALESCE(party,'')=''", params![name, s(rec, "gstin")]).map_err(es)? as i64;
        app.audit("gstin.name", &format!("{} -> {name} ({source}); {n} document(s) named", s(rec, "gstin")))?;
    }
    Ok(n)
}

/// The Lookup agent's offline pass: names from the firm table and from this client's own records.
/// Returns what it filled, the GSTINs still without a name (the queue), bad GSTINs and inactive ones.
pub fn fill(app: &App) -> Result<Value, String> {
    let c = app.c()?;
    let open = qj(c, "SELECT gstin, COUNT(*) docs, SUM(total) value FROM doc WHERE COALESCE(gstin,'')<>'' AND COALESCE(party,'')='' GROUP BY gstin ORDER BY value DESC", &[])?;
    let (mut filled, mut queue, mut bad) = (0i64, vec![], vec![]);
    let books = crate::masters::books_gstins(c);
    let mut from_books = 0i64;
    for r in &open {
        let g = s(r, "gstin");
        if let Err(e) = check(&g) {
            bad.push(json!({"gstin": g, "why": e}));
            continue;
        }
        // The client's own Tally ledger with this GSTIN: its exact name, so no second ledger is made.
        if let Some(name) = books.get(&g) {
            let n = c.execute("UPDATE doc SET party=?1 WHERE gstin=?2 AND COALESCE(party,'')=''", params![name, g]).map_err(es)? as i64;
            filled += n;
            from_books += n;
            continue;
        }
        if let Some(rec) = cached(&g) {
            filled += c.execute("UPDATE doc SET party=?1 WHERE gstin=?2 AND COALESCE(party,'')=''", params![party_name(c, &rec), g]).map_err(es)? as i64;
            continue;
        }
        let own: Option<String> = c.query_row("SELECT party FROM doc WHERE gstin=?1 AND COALESCE(party,'')<>'' ORDER BY id DESC LIMIT 1", [&g], |x| x.get(0)).ok();
        if let Some(p) = own {
            filled += c.execute("UPDATE doc SET party=?1 WHERE gstin=?2 AND COALESCE(party,'')=''", params![p, g]).map_err(es)? as i64;
            continue;
        }
        queue.push(json!({"gstin": g, "docs": r["docs"], "value": r["value"], "state": &g[..2]}));
    }
    let mut inactive = vec![];
    for r in qj(c, "SELECT DISTINCT gstin FROM doc WHERE COALESCE(gstin,'')<>''", &[])? {
        if let Some(rec) = cached(&s(&r, "gstin")) {
            let st = s(&rec, "status");
            if !st.is_empty() && !st.eq_ignore_ascii_case("Active") {
                inactive.push(json!({"gstin": s(&rec, "gstin"), "name": s(&rec, "legal"), "status": st, "cancel_date": s(&rec, "cancel_date")}));
            }
        }
    }
    if filled > 0 {
        app.audit("gstin.fill", &format!("{filled} document(s) named from the firm name table or own records"))?;
    }
    Ok(json!({"filled": filled, "from_books": from_books, "queue": queue, "bad": bad, "inactive": inactive}))
}

/// GSTINs of this client with their stored names (for the S1 table).
pub fn table(app: &App) -> Result<Value, String> {
    let c = app.c()?;
    let mut rows = vec![];
    for r in qj(c, "SELECT gstin, MAX(party) party, COUNT(*) docs, SUM(total) value FROM doc WHERE COALESCE(gstin,'')<>'' GROUP BY gstin ORDER BY value DESC", &[])? {
        let rec = cached(&s(&r, "gstin")).unwrap_or(json!({}));
        rows.push(json!({"gstin": r["gstin"], "party": r["party"], "docs": r["docs"], "value": r["value"], "legal": rec["legal"], "trade": rec["trade"], "status": rec["status"], "source": rec["source"], "fetched": rec["fetched"]}));
    }
    let o = crate::portal::office(&app.dir);
    let cf = cfg(&app.dir);
    Ok(json!({"lookup_pages": [{"name": "Tally Solutions GSTIN search", "url": s(&cf, "tally_lookup_url")}, {"name": "GST portal Search Taxpayer", "url": s(&cf, "public_page_url")}], "books_gstins": crate::masters::books_gstins(c).len(), "rows": rows, "public_search": o.public_search, "route": crate::portal::route_of(app), "use": db::meta_get(c, "gstin_name_use")}))
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for ch in data.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= ch.len() {
                out.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn public_allowed(app: &App) -> Result<(), String> {
    if !crate::portal::office(&app.dir).public_search {
        return Err("Public GSTIN search is off. Switch it on in S1 (office setting).".into());
    }
    Ok(())
}

/// Step 1 of a public search: fetch the portal's captcha image for the operator to read.
pub fn captcha(app: &App, g: &str) -> Result<Value, String> {
    public_allowed(app)?;
    let info = check(g)?;
    let g = s(&info, "gstin");
    let cf = cfg(&app.dir);
    let base = s(&cf, "captcha_url");
    let url = format!("{base}{}rnd={}", if base.contains('?') { '&' } else { '?' }, chrono::Local::now().timestamp_millis());
    crate::ai::url_ok(&url)?;
    let r = crate::ai::agent(30).get(&url).set("Referer", &s(&cf, "referer")).call().map_err(|e| format!("The portal did not answer: {e}"))?;
    let cookie = r.all("set-cookie").iter().filter_map(|x| x.split(';').next()).map(str::trim).collect::<Vec<_>>().join("; ");
    let ctype = r.content_type().to_string();
    let mut buf = vec![];
    r.into_reader().take(2_000_000).read_to_end(&mut buf).map_err(es)?;
    *PEND.lock().unwrap() = Some((g.clone(), cookie));
    let ctype = if ctype.starts_with("image/") { ctype } else { "image/png".into() };
    Ok(json!({"gstin": g, "image": format!("data:{ctype};base64,{}", b64(&buf)), "info": info}))
}

/// Step 2: the operator typed the captcha. Sends the search and stores the answer.
pub fn answer(app: &App, g: &str, typed: &str) -> Result<Value, String> {
    public_allowed(app)?;
    let g = g.trim().to_uppercase();
    if typed.trim().is_empty() {
        return Err("Type the characters shown in the captcha image".into());
    }
    // the captcha is used once; it stays on hand only when the request was for another GSTIN
    let (_, cookie) = {
        let mut p = PEND.lock().unwrap();
        match p.as_ref() {
            None => return Err("Ask for a captcha first".into()),
            Some((pg, _)) if *pg != g => return Err("The captcha on screen is for another GSTIN. Ask for a new captcha.".into()),
            _ => p.take().unwrap(),
        }
    };
    let cf = cfg(&app.dir);
    let url = s(&cf, "search_url");
    crate::ai::url_ok(&url)?;
    let mut rq = crate::ai::agent(30).post(&url).set("Referer", &s(&cf, "referer")).set("Content-Type", "application/json");
    if !cookie.is_empty() {
        rq = rq.set("Cookie", &cookie);
    }
    let v: Value = match rq.send_json(json!({"gstin": g, "captcha": typed.trim()})) {
        Ok(r) => r.into_json().map_err(es)?,
        Err(ureq::Error::Status(code, r)) => r.into_json().unwrap_or(json!({"message": format!("HTTP {code}")})),
        Err(e) => return Err(format!("The portal did not answer: {e}")),
    };
    let Some(rec) = from_portal(&v) else {
        let why = [s(&v, "message"), s(&v, "errorCode"), s(&v["error"], "message")].into_iter().find(|x| !x.is_empty()).unwrap_or_else(|| "no name in the answer".into());
        app.audit("gstin.search", &format!("{g}: not found ({why})"))?;
        return Err(format!("The portal gave no name for {g}: {why}. If the captcha was mistyped, ask for a new one."));
    };
    let n = save(app, &rec, "portal public search")?;
    Ok(json!({"record": rec, "named": n}))
}

/// Names left in the portal inbox by a signed-in portal session (files gstin_names_*.json). Each file is
/// read once and moved to the done folder.
pub fn collect(app: &App) -> Result<Value, String> {
    let dir = crate::portal::inbox(app);
    let (mut saved, mut named) = (0, 0);
    for e in std::fs::read_dir(&dir).map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default() {
        let p = e.path();
        let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_string();
        if !(n.starts_with("gstin_names_") && n.ends_with(".json")) {
            continue;
        }
        let list: Vec<Value> = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        for v in &list {
            if let Some(rec) = from_portal(v) {
                named += save(app, &rec, "portal session search")?;
                saved += 1;
            }
        }
        let done = dir.join("done");
        std::fs::create_dir_all(&done).ok();
        std::fs::rename(&p, done.join(&n)).ok();
    }
    Ok(json!({"saved": saved, "named": named}))
}

// ------------------------------------------------------------------ pasted search result (manual helper)
// The operator runs a GSTIN search on a web page in their own browser (for example the free Tally Solutions
// GSTIN search, or the portal's own Search Taxpayer), selects the result and pastes it here. VoucherFlow does
// not visit that page: it only reads the text the operator pasted. Labels are matched loosely, because each page
// words them a little differently; the value is on the same line after the label, or on the next line.

const LABELS: &[(&str, &[&str])] = &[
    ("legal", &["legal name of business", "legal name", "name of business", "business name"]),
    ("trade", &["trade name", "trade name of business"]),
    ("status", &["gstin / uin status", "gstin/uin status", "gstin status", "status"]),
    ("constitution", &["constitution of business", "constitution", "business type", "type of business entity"]),
    ("reg_date", &["effective date of registration", "date of registration", "registration date"]),
    ("taxpayer_type", &["taxpayer type", "type of taxpayer"]),
    ("cancel_date", &["date of cancellation", "cancellation date"]),
    ("jurisdiction", &["state jurisdiction", "administrative office", "jurisdiction"]),
];

/// Reads a pasted search result. Returns the record, or why it was refused. When the paste holds a GSTIN,
/// it must be the one being looked up.
pub fn parse_pasted(gstin: &str, text: &str) -> Result<Value, String> {
    let g = s(&check(gstin)?, "gstin");
    let up = text.to_uppercase();
    let any = regex::Regex::new(r"\b\d{2}[A-Z]{5}\d{4}[A-Z][1-9A-Z]Z[0-9A-Z]\b").unwrap();
    let others: Vec<String> = any.find_iter(&up).map(|m| m.as_str().to_string()).filter(|x| x != &g).collect();
    if !up.contains(&g) && !others.is_empty() {
        return Err(format!("The pasted text is for {}, not {g}", others[0]));
    }
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut rec = json!({"gstin": g});
    for (key, names) in LABELS {
        'found: for (k, line) in lines.iter().enumerate() {
            let low = line.to_lowercase();
            for n in names.iter() {
                if !low.starts_with(n) {
                    continue;
                }
                let rest = line[n.len()..].trim_start_matches([':', '-', '\t', ' ', '*']).trim();
                let val = if !rest.is_empty() { rest.to_string() } else { lines.get(k + 1).map(|x| x.to_string()).unwrap_or_default() };
                // a value that is itself another label means the field is empty on that page
                let is_label = LABELS.iter().any(|(_, ns)| ns.iter().any(|x| val.to_lowercase().starts_with(x)));
                if !val.is_empty() && !is_label && rec.get(*key).is_none() {
                    rec[*key] = json!(val);
                }
                break 'found;
            }
        }
    }
    if s(&rec, "legal").is_empty() {
        return Err("No legal name found in the pasted text. Select the whole result block on the page, copy it, and paste again.".into());
    }
    Ok(rec)
}

/// Stores a pasted result, the same as a portal answer, with its source.
pub fn paste(app: &App, gstin: &str, text: &str, source: &str) -> Result<Value, String> {
    let rec = parse_pasted(gstin, text)?;
    let src = if source.trim().is_empty() { "pasted search result".to_string() } else { format!("pasted from {}", source.trim().chars().take(40).collect::<String>()) };
    let n = save(app, &rec, &src)?;
    Ok(json!({"record": rec, "named": n}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_check() {
        let v = check("33AAACM1234K1ZU").unwrap();
        assert_eq!((s(&v, "state").as_str(), s(&v, "pan").as_str(), s(&v, "holder").as_str()), ("33", "AAACM1234K", "Company"));
        assert!(check("33AAACM1234K1ZV").is_err(), "check digit");
        assert!(check("33AAACM1234K1Z").is_err(), "length");
    }
    #[test]
    fn portal_answer_shape() {
        let v = json!({"gstin": "33AAACM1234K1ZU", "lgnm": "ALPHA SELLER SERVICES PRIVATE LIMITED", "tradeNam": "ALPHA", "sts": "Active", "ctb": "Private Limited Company", "rgdt": "01/07/2017"});
        let r = from_portal(&v).unwrap();
        assert_eq!(s(&r, "legal"), "ALPHA SELLER SERVICES PRIVATE LIMITED");
        assert_eq!(s(&r, "status"), "Active");
        assert!(from_portal(&json!({"message": "Invalid Captcha"})).is_none());
        assert_eq!(b64(b"Man"), "TWFu");
        assert_eq!(b64(b"Ma"), "TWE=");
    }
    #[test]
    fn pasted_results() {
        let block = "Search Result based on GSTIN/UIN : 33AAACM1234K1ZU\nLegal Name of Business\nANGU MARK COMPANY PRIVATE LIMITED\nTrade Name\nANGU MARK\nEffective Date of registration\n01/07/2017\nConstitution of Business\nPrivate Limited Company\nGSTIN / UIN Status\nActive\nTaxpayer Type\nRegular";
        let r = parse_pasted("33AAACM1234K1ZU", block).unwrap();
        assert_eq!(s(&r, "legal"), "ANGU MARK COMPANY PRIVATE LIMITED");
        assert_eq!((s(&r, "trade").as_str(), s(&r, "status").as_str(), s(&r, "reg_date").as_str()), ("ANGU MARK", "Active", "01/07/2017"));
        let inline = "GSTIN: 33AAACM1234K1ZU\nLegal Name: ANGU MARK COMPANY\nTrade Name: ANGU MARK\nStatus: Cancelled";
        let r = parse_pasted("33AAACM1234K1ZU", inline).unwrap();
        assert_eq!((s(&r, "legal").as_str(), s(&r, "status").as_str()), ("ANGU MARK COMPANY", "Cancelled"));
        assert!(parse_pasted("33AAACM1234K1ZU", "GSTIN 33AAKFK5678M1ZO\nLegal Name: OTHER FIRM").is_err(), "another GSTIN's result");
        assert!(parse_pasted("33AAACM1234K1ZU", "nothing useful here").is_err());
    }
}
