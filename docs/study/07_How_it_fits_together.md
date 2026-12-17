# Study 7 · How the parts work together; dependencies; Rust and Python

This part joins the other six. It shows how one click in the window travels through the local server, the Rust modules and the encrypted workspace, and out to Tally, Zoho Books or the GST portal. It then follows three real journeys step by step, explains start-up and security, the build and release pipeline, every dependency, and where Rust and Python each belong. It ends with a glossary of 30 terms. Code is at commit ffae14e. Line numbers refer to that commit.

---

## 1. The big picture

```
 ┌──────────────────────────┐
 │ WINDOW                   │  Tauri + WebView2 (Windows)
 │ ui/index.html (HTML/JS)  │  or Edge app window / browser (other cases)
 └────────────┬─────────────┘
      (1)     │  fetch("/api/…", header X-VF-Token)
              ▼
 ┌──────────────────────────┐
 │ LOCAL SERVER             │  tiny_http on 127.0.0.1:<random port>
 │ main(): serve loop       │  checks Host, token, Origin; adds security headers
 └────────────┬─────────────┘
      (2)     │  route(app, method, path, query, body)
              ▼
 ┌──────────────────────────┐
 │ ROUTE                    │  one big match on (method, path):
 │ main.rs / v3.rs / v5.rs  │  main.rs first, then v3, v5, portal
 │ / portal.rs              │
 └────────────┬─────────────┘
      (3)     │  plain function calls
              ▼
 ┌──────────────────────────────────────────────────────────┐
 │ MODULES  parse · classify · bankx · split · recon · gst  │
 │          tally · masters · coa · ledmap · firm · ai · …  │
 └───┬────────────┬─────────────┬─────────────┬─────────────┘
 (4) │        (5) │         (6) │         (7) │
     ▼            ▼             ▼             ▼
 SQLCipher    TallyPrime    Zoho Books    GST portal
 workspace    XML / HTTP    HTTPS API     (only if the office
 (.vfw file)  port 9000     (OAuth)       switch is ON)
```

**Arrow 1: window to local server.** The window is a web page. It cannot call Rust directly. It sends ordinary HTTP requests to `127.0.0.1` on a random port. Every request carries the header `X-VF-Token`. The token is made at start-up and handed to the window in the page address (`/#t=...`), so no other program on the PC knows it.

**Arrow 2: server to route.** The serve loop in `main()` checks the request first (Host, token, Origin), reads the body (up to 41 MB), then calls `route()` inside `catch_unwind`. If the route panics, the user gets a clean error and the server keeps running. `route()` is one `match` on the pair (method, path). Paths that belong to 0.3/0.4 and 0.5 features are handed on to `v3.rs` and `v5.rs`; the portal routes go to `portal.rs`.

**Arrow 3: route to modules.** A route is thin. It reads the JSON body, calls one or two module functions, and returns JSON (or a file). The modules hold the real logic: parsing a file, classifying a narration, building Tally XML. They call each other directly. There is no message bus and no plug-in system.

**Arrow 4: modules to SQLCipher.** Each client has one workspace file (`.vfw`), a SQLite database encrypted by SQLCipher. The key is 64 hex characters from Windows Credential Manager. Every change also writes a hash-chained row to the audit table, so R9 can prove nothing was altered.

**Arrow 5: modules to TallyPrime.** `tally.rs` builds XML and sends it with `ureq` to the Tally port (default 9000). It posts one voucher per request and reads the reply for CREATED, ALTERED and ERRORS counts. If Tally does not answer, the same XML is written to the outbox as a file for manual import.

**Arrow 6: modules to Zoho Books.** `ai.rs` signs in with OAuth and calls the Zoho Books HTTPS API. Secrets (client secret, refresh token) come from Credential Manager, never from files.

**Arrow 7: modules to the GST portal.** `portal.rs` is off by default. When the office switch is on and a client's route is "automated portal session", it drives a visible Chrome or Edge window over the DevTools protocol (`tungstenite`). The operator types the captcha and OTP.

---

## 2. Three end-to-end traces

### Trace A · Import a bank CSV and classify it

```
 user drops CSV in C2
        │
        ▼
 [1] JS api("/api/import?kind=bank…", bytes, raw)
        │  X-VF-Token header
        ▼
 [2] serve loop: Host ok? token ok? Origin ok? read body
        │
        ▼
 [3] route(): ("POST","/api/import") ──► import(app,q,body)
        │
        ▼
 [4] size check ─► SHA-256 ─► same hash already imported? ──yes──► "duplicate" reply
        │ no
        ▼
 [5] parse::read_bank  (dates, paise, balances)
        │
        ▼
 [6] load_rules(): client rules + accepted memory + global rules + library switch
        │
        ▼
 [7] for each row: classify::resolve() ─► INSERT INTO bank (ledger, basis, flag)
        │
        ▼
 [8] bankx::refresh (auditor flags) ─► app.audit("import", …) ─► JSON reply
        │
        ▼
 [9] window redraws B1 with the ledger and the "basis" of each row
```

**Hop 1: the window sends the file.** The helper `api()` adds the token header and sends the file bytes as the body.


**Code (verbatim, lines 331–336 of prototype/ui/index.html):**

```javascript
async function api(path,body,raw){
  const o={method:body===undefined?"GET":"POST",headers:{"X-VF-Token":TOKEN}};
  if(body!==undefined){o.body=raw?body:JSON.stringify(body);if(!raw)o.headers["Content-Type"]="application/json";}
  const r=await fetch(path,o);const j=await r.json().catch(()=>({error:"No readable answer from VoucherFlow"}));
  if(!r.ok)throw new Error(j.error||("HTTP "+r.status));return j;
}
```

`const o={...}` builds the request options. `headers:{"X-VF-Token":TOKEN}` is the token. With `raw` true the body is sent as bytes (a file); otherwise it is JSON. A non-OK reply is turned into a thrown `Error`, which the screen shows as a message.

**Hop 2: the server checks the request.** Before any route runs, the request must pass the checks below or it ends there. (The Host check comes just before, at line 2224; section 3 shows it.)

**Code (verbatim, lines 2253–2263 of prototype/src/main.rs):**

```rust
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
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| route(&mut app, &method, &path, &q, &body)));
```

`ct_eq` compares the token in constant time, so timing cannot leak it. The Origin check applies to POST only. `.take(41 * 1024 * 1024)` stops reading after 41 MB. `catch_unwind` turns a panic into the `Err(_)` arm (HTTP 500).

**Hop 3: the route picks the function.**

**Code (verbatim, lines 1731–1731 of prototype/src/main.rs):**

```rust
        ("POST", "/api/import") => ok(import(app, q, body)?),
```

`ok(...)` wraps a JSON value as a reply. The `?` after `import(...)` returns the error text to the caller at once, which becomes HTTP 400.

**Hop 4: the file is hashed and checked for duplicates.**

**Code (verbatim, lines 205–213 of prototype/src/main.rs):**

```rust
        return Err("Files above 40 MB are not accepted in the prototype".into());
    }
    let sha = db::sha256_hex(body);
    if let Some((id, ts)) = c.query_row("SELECT id, ts FROM import_batch WHERE sha256=?1 AND status='ok' ORDER BY id LIMIT 1", [&sha], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).optional().map_err(es)? {
        if !force {
            return Ok(json!({"duplicate": true, "message": format!("This exact file was imported on {ts} as batch #{id}. Importing it again would create duplicate records. Import anyway only if batch #{id} was deleted from the client's books.")}));
        }
    }
    let lower = name.to_lowercase();
```

`db::sha256_hex` uses the `sha2` crate. `query_row(...).optional()` returns `Some` only when a row exists. A repeated file stops here unless the user sends `force=1`.

**Hop 5 and 6: the rules are loaded, then every row is classified and stored.**

**Code (verbatim, lines 334–351 of prototype/src/main.rs):**

```rust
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
```

`load_rules` returns four things: client rules, learned memory, global (firm) rules and the library switch. `classify::resolve` returns a `Hit` with the ledger, voucher type and a `basis` text such as "Rule 7", "Memory 3×", "Global G3", "Library" or "Unmatched". `params![...]` binds values to `?1…?14` in the SQL, which prevents SQL injection. Money (`r.debit`, `r.credit`) is an integer in paise.

**Hop 7: the order of classification.**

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

The order is fixed: client rules (lowest priority number first, longer pattern first), learned memory, global rules, built-in library, then Suspense. The function has no database access, so unit tests call it directly (`cargo test`).

**Hop 8: audit and reply.** Line 149 of `main.rs` calls `app.audit("import", …)`; the reply goes back as JSON, and the window redraws B1.

---

### Trace B · Post sales to Tally: masters first, then entries, with the XML fallback

```
 user selects sales, presses Post to Tally
        │
        ▼
 [1] POST /api/post {table:"doc", target:"tally", ids:[…]}
        │
        ▼
 [2] post(): validate ─► backup workspace ("before_post")
        │
        ▼
 [3] build() every voucher first  (legs = ledgers used)
        │
        ▼
 [4] ask Tally for its ledger list ─┬─ answers ──► have = list
        │                           └─ CONNECT error ──► tally_down = true
        ▼
 [5] masters::plan(legs, have) ─► missing masters (needs) + bad ones
        │
        ▼
 [6] needs? ─ Tally up ──► post masters XML ──► read ledger list again
        │                      (created only if Tally now lists it)
        │                 Tally down ──► keep masters XML for the file
        ▼
 [7] for each voucher:
        Tally up ──► post_raw ──► parse_resp ──► posted / rejected / unknown
        Tally down ─► queue in batch_xml
        │
        ▼
 [8] batch_xml not empty ─► write ONE xml file: masters first, vouchers after
        │                    ─► posting rows "exported" ─► audit "export.file"
        ▼
 [9] reply: results, summary, outbox folder, file name, tally_down
```

**Hop 1 and 2: validate and back up.** The route is `("POST", "/api/post") => ok(post(app, &bj()?)?)` (line 1886).

**Code (verbatim, lines 833–860 of prototype/src/main.rs):**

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
```

`ids(body)` reads the selected record ids. Before a real post, `v3::backup` copies the workspace, so a bad post can be undone.

**Hop 3 and 4: build everything, then ask Tally what it has.** Building first means the masters can be worked out for the whole batch.

**Code (verbatim, lines 872–897 of prototype/src/main.rs):**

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
```

`flat_map` collects every ledger name used by every voucher leg. `tally::ledgers` asks Tally for its ledger list. The `Err(e) if e.starts_with("CONNECT")` arm is a *match guard*: it runs only for connection failures, and sets `tally_down`. Any other error is ignored here.

**Hop 5 and 6: create the missing masters before any entry.**

**Code (verbatim, lines 907–947 of prototype/src/main.rs):**

```rust
            if !needs.is_empty() {
                let inner: String = needs.iter().map(masters::tally_xml).collect();
                if target == "tally" && !tally_down {
                    let env = tally::envelope_vouchers(&company, &inner);
                    match tally::post_raw(&host, &port, &env, 60, db::meta_get(c, "tally_encoding") == "utf16") {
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
```

A master counts as created only when Tally lists it on the second read-back. A failed master removes the voucher (`b.v = None`) and records the reason, so no entry is sent that would fail. If Tally is down, the master XML is kept in `masters_inner` for the file.

**Hop 7: post each voucher, or queue it.**

**Code (verbatim, lines 1060–1076 of prototype/src/main.rs):**

```rust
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
```

`post_raw` sends the XML. A connection failure returns text starting with `CONNECT`, which sets `tally_down` and queues the voucher in `batch_xml`. `ok` needs at least one created or altered voucher and zero errors.

**The network call itself:**

**Code (verbatim, lines 396–410 of prototype/src/tally.rs):**

```rust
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

`host_allowed` refuses a host outside this PC or the office network. `timeout_connect(3s)` gives a quick answer when Tally is closed. Transport errors of kind `ConnectionFailed` or `Dns` get the `CONNECT:` prefix that the caller tests.

**Hop 8: the XML fallback file.** One file holds the masters first and the vouchers after, because TallyPrime reads an import file from top to bottom.

**Code (verbatim, lines 1109–1121 of prototype/src/main.rs):**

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
```

`masters_inner.clone() + &...` joins two strings: masters first. `tally::envelope_vouchers` wraps the XML in the Tally import envelope. The file goes to the client's outbox (`app.outbox()`), and each voucher gets a posting row with status `exported` and the file's SHA-256, so R7 and R8 show what waits for manual import. The user imports the file in Tally (Gateway of Tally > Import > Transactions).

**Zoho Books** follows the same idea in `main.rs` lines 959–1019: contacts and accounts are created first, then the journals. If the live link fails, a JSON file with `masters_to_create_first` and `journals` is written (line 1112).

---

### Trace C · Ctrl+K find bar, from keypress to filtered screen

```
 Ctrl+K (or Ctrl+F)
        │
        ▼
 [1] document keydown handler ─► palette() / palette("find")
        │
        ▼
 [2] draw(): screens whose ref or name match the text
        │ typing ≥ 2 chars (and a client is open)
        ▼
 [3] after 200 ms: api("/api/search?q=…")
        │
        ▼
 [4] route ─► v5::route ─► search(): party, invoice, bank, query, rule, ledger
        │
        ▼
 [5] JSON hits ─► shown under the screens
        │ Enter or click
        ▼
 [6] pick(): CTX["q_"+screen] = hit.q ─► go(screen)
        │
        ▼
 [7] the grid starts with g.q = CTX["q_…"] ─► rows filtered ("n of m rows match")
```

**Hop 1: the key is caught.** The handler sits on `document`, so it works on every screen. Ctrl+F goes to the screen's own filter box if it already holds text; otherwise it opens the bar in find mode.

**Code (verbatim, lines 1391–1393 of prototype/ui/index.html):**

```javascript
document.addEventListener("keydown",e=>{if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="k"){e.preventDefault();palette();}
  // Ctrl+F: when this screen's filter is in use, Ctrl+F goes to it; otherwise the global find bar opens
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="f"){e.preventDefault();const f=document.querySelector(".gfilt input");if(f&&f.value.trim()){f.focus();f.select();}else palette("find");}if(e.key==="F1"){e.preventDefault();CTX.help=helpFor(CUR);go("H1");}});
```

`e.ctrlKey||e.metaKey` covers Windows and Mac. `e.preventDefault()` stops the browser's own find box.

**Hop 2 and 3: screens first, data after a pause.**

**Code (verbatim, lines 1385–1385 of prototype/ui/index.html):**

```javascript
  const find=()=>{clearTimeout(tm);const t=inp.value.trim();if(t.length<2||!S.meta){data=[];draw();return;}const my=++seq;tm=setTimeout(async()=>{const r=await api(`/api/search?q=${encodeURIComponent(t)}`).catch(()=>[]);if(my===seq){data=r;draw();}},200);};
```

`seq` is a counter: only the newest answer is drawn, so a slow reply for old text cannot overwrite a newer one. `setTimeout(...,200)` waits 200 ms after the last key (a "debounce").

**Hop 4: the server searches.** `v5::handles` claims the path `/api/search` (line 9); the route at line 182 calls `search()`, which runs several `LIKE` queries.

**Code (verbatim, lines 121–135 of prototype/src/v5.rs):**

```rust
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
```

Typing `4,20,000` becomes 42,000,000 paise (`amt`), so the search also matches debit, credit and totals by amount. Each hit names the screen (`ref`), a label, and the text `q` that the screen's filter should receive.

**Hop 6 and 7: the hit sets the filter, the grid applies it.**

**Code (verbatim, lines 1384–1384 of prototype/ui/index.html):**

```javascript
  const pick=h=>{close();if(h.kind!=="Screen"){CTX["q_"+h.ref]=h.q;if(h.account)CTX.acct=h.account;}go(h.ref);};
```


**Code (verbatim, lines 459–459 of prototype/ui/index.html):**

```javascript
  const fin=host.querySelector(".gfilt input"),fnote=host.querySelector(".gfilt span");g.all=[];g.q=CTX["q_"+(o.fkey||CUR)]||"";fin.value=g.q;
```

`pick` stores the filter text in `CTX["q_B1"]` and calls `go("B1")`. The grid reads that key when it starts (`g.q=CTX["q_"+...]`) and filters its rows. The bar reuses the grid's own filter, so there is no second search engine on the screen. The Ctrl+F handler also checks `.gfilt input`: when a filter is already in use, Ctrl+F returns to it instead of opening the bar.

---

## 3. Start-up and security

```
 start exe
    │
    ▼
 data_dir()  ─► create clients/ ─► machine_key() ─► db::set_key
    │
    ▼
 instance.json says another copy runs?  ──yes (ping ok)──► show its window, exit
    │ no
    ▼
 bind 127.0.0.1:0 ─► make random token ─► write instance.json
    │
    ▼
 open last client ─► serve loop (thread) ─► Tauri window on main thread
```

### 3.1 The data folder

The user may paste any folder as the data folder. The default sits beside the program, not on C: (the installer puts the program under `%LOCALAPPDATA%\Programs\VoucherFlow`, and the first-run default is a `data` folder inside the program folder). Each client may also have its own folder (`client_folders.json`, read by `client_root()`), so a synced drive can hold the data while programs stay on a local drive.

**Code (verbatim, lines 2098–2130 of prototype/src/main.rs):**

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

**How it works:**
1. `std::env::var("VF_DATA")` — the first choice, used by tests. `if let Ok(d) = ...` runs the block only when the variable exists.
2. `data_cfg_path()` — `VoucherFlow.json` beside the exe, with `{"data_dir": "<folder>"}`. The chain `.ok().and_then(...).map(...).filter(...)` turns "file missing", "bad JSON" and "empty value" all into `None`, so the next choice is tried.
3. `has_clients` is a closure that looks for any `.vfw` file in a `clients` sub-folder.
4. The `match beside` picks `data` beside the exe when it already holds clients, or when the old folder has none and `data` is writable. Otherwise it falls back to `%LOCALAPPDATA%\VoucherFlow`. The `Some(b) if ...` form is a match guard.
5. The handoff note lists the order as VF_DATA, `VoucherFlow.json`, the 0.4 folder, then `data`. The code puts the "has clients" test for `data` first, so an existing 0.4 folder is used only when `data` has no clients.

### 3.2 The workspace key and Credential Manager

Each Windows user has one 64-hex-character key. It is stored in Windows Credential Manager under the name `VoucherFlow/db_key`.

**Code (verbatim, lines 2159–2180 of prototype/src/main.rs):**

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

**How it works:**
1. `cred::get("db_key").filter(|k| db::valid_key(k))` — read the stored key; accept it only if it has 64 hex characters.
2. `#[cfg(not(windows))]` — compiled on Linux and Mac only. There the key is a dev file `.dbkey` in the data folder.
3. `getrandom::getrandom(&mut b)` — 32 random bytes from the operating system. The `format!("{x:02x}")` turns each byte into two hex characters.
4. `cred::put(...)` on Windows writes the key to Credential Manager. `.expect(...)` stops the program with a message if that fails, because working without the key would be unsafe.
5. The key never goes into a settings file. On Windows the call is `CredWriteW` with `CRED_PERSIST_LOCAL_MACHINE`:

**Code (verbatim, lines 12–26 of prototype/src/cred.rs):**

```rust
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
```

`unsafe` is needed because the call crosses into the Windows C interface. The comment above it states why it is safe: every pointer refers to a buffer that lives past the call.

SQLCipher then uses the key in `PRAGMA key`:

**Code (verbatim, lines 131–141 of prototype/src/db.rs):**

```rust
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

`x'…'` tells SQLCipher the key is raw hex, not a pass phrase. The `SELECT count(*) FROM sqlite_master` line forces a read, which fails at once if the key is wrong.

### 3.3 `main()`: single instance, port and token

**Code (verbatim, lines 2182–2216 of prototype/src/main.rs):**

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

**How it works:**
1. `data_dir()`, `create_dir_all`, `db::set_key(&machine_key(&dir))` — find the folder, make `clients/`, load the key once into a `OnceLock` in `db.rs`.
2. `std::env::var("USERNAME").or_else(...)` — the Windows user name is the actor written into the audit trail.
3. **Single instance.** If `instance.json` exists, `main()` pings the old server with its own token (`ureq::get(...).set("X-VF-Token", ...)`, 2 second timeout). If the ping works, it shows the old window and returns. A stale file from a crashed run fails the ping, so a new instance starts.
4. `tiny_http::Server::http(("127.0.0.1", fixed_port))` — port 0 means the system chooses a free port. The address is `127.0.0.1`, so nothing outside the PC can connect.
5. The token is 24 random bytes in hex (48 characters). `VF_TOKEN` and `VF_PORT` let tests fix both.
6. `instance.json` stores port, token and process id. It sits in the data folder. Keep that folder private to this Windows user, because the token is in it.
7. `App { ... }` is the shared state; `app.open(last)` reopens the last client.

### 3.4 The serve loop: Host, token, Origin, headers

**Code (verbatim, lines 2218–2243 of prototype/src/main.rs):**

```rust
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
```

**How it works:**
1. `let mut serve = move || { ... }` — a closure that owns the server and the `hosts` list, so it can run on another thread.
2. `hosts` holds the only two accepted Host values: `127.0.0.1:<port>` and `localhost:<port>`. This blocks *DNS rebinding*, where a hostile web page points its own name at 127.0.0.1.
3. `hdr("Host")` finds a header by name, ignoring upper or lower case. A missing header counts as not OK (`unwrap_or(false)`).
4. `sec(...)` adds five headers to every reply: no cache, no content-type guessing, no referrer, no framing, and a strict Content-Security-Policy that allows only inline script and style, data fonts and images, and calls to the same origin.
5. A wrong Host gets HTTP 421 and the loop goes on to the next request (`continue`).

Lines 2244–2263 (shown in Trace A) then serve the page for `GET /`, return 404 outside `/api/`, check the token (401), and check Origin on POST (403). The page itself is `INDEX`, the HTML built by `build.rs` and compiled into the exe (`include_str!`, line 40).

### 3.5 Constant-time compare

**Code (verbatim, lines 2094–2096 of prototype/src/main.rs):**

```rust
fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
```

It ORs together the XOR of each byte pair. The result is 0 only if every byte matches, and it takes the same time wherever the first difference is.

### 3.6 Window and shutdown

**Code (verbatim, lines 2273–2282 of prototype/src/main.rs):**

```rust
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
```

On Windows the server runs on a spawned thread (`std::thread::spawn(serve)`) while the Tauri window runs on the main thread. When the window closes, `instance.json` is deleted and the process exits. If WebView2 is missing (`shell::available()` is false), `open_window` starts an Edge app window or the default browser, and the server runs on the main thread.

---

## 4. Build and release pipeline

```
 ui/index.html + ui/fonts/*.woff2
        │  build.rs (fonts → base64 → {{MONT}} …)
        ▼
 $OUT_DIR/index.html ──include_str!──► src/main.rs (const INDEX)
        │
        ├─ cargo build --release                       (Linux: tests, API run)
        └─ cargo build --release --target x86_64-pc-windows-gnu   (mingw-w64)
                  │                                         ▼
                  │                          target/…/voucherflow.exe + WebView2Loader.dll
                  ▼
        cargo clippy · cargo deny · tools/sbom.py ─► dist/sbom.cdx.json
                  ▼
        makensis installer/voucherflow.nsi ─► VoucherFlow-0.5.0-beta.1-setup.exe
        Python zip script ─────────────────► VoucherFlow-0.5.0-beta.1-win64.zip
```

### 4.1 `build.rs`: the UI becomes part of the exe

`build.rs` is a Rust program that Cargo runs *before* compiling the app. It has two jobs: put the fonts inside the page, and (on Windows only) run the Tauri build step.

**Code (verbatim, lines 19–31 of prototype/build.rs):**

```rust
    println!("cargo:rerun-if-changed=ui");
    let mut html = fs::read_to_string("ui/index.html").expect("ui/index.html");
    for (k, f) in [("MONT", "Montserrat-var"), ("UB400", "Ubuntu-400"), ("UB500", "Ubuntu-500"), ("UB700", "Ubuntu-700"), ("UM400", "UbuntuMono-400"), ("UM700", "UbuntuMono-700")] {
        let bytes = fs::read(format!("ui/fonts/{f}.woff2")).expect("font file");
        html = html.replace(&format!("{{{{{k}}}}}"), &b64(&bytes));
    }
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("index.html");
    fs::write(out, html).unwrap();
    // Windows: the Tauri desktop shell (window, icon, version resource)
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        tauri_build::build();
    }
}
```

1. `cargo:rerun-if-changed=ui` — Cargo reruns this step when anything in `ui/` changes.
2. The page holds markers such as `{{MONT}}`. The loop reads each WOFF2 font, encodes it as base64 with the small `b64` function at the top of the file, and swaps it in. The result is one HTML file with no network fetches.
3. The output goes to `OUT_DIR`, not back into `ui/`. The source page stays clean. `main.rs` reads it with `include_str!(concat!(env!("OUT_DIR"), "/index.html"))`, so the exe carries its own page.
4. `CARGO_CFG_TARGET_OS == "windows"` is the *target*, not the machine you build on, so a Linux cross-build for Windows still runs `tauri_build::build()`. That adds the icon and version resource.

`tauri.conf.json` sets product name, version 0.5.0, identifier `app.voucherflow.desktop`, an empty window list (the window is made in code, see `shell::run`) and `"frontendDist": "shell"`, the small start-up page. `bundle.active` is false: Tauri does not make the installer; NSIS does.

### 4.2 Cargo profile and build commands

The release profile in `Cargo.toml` trades build time for a small, fast exe:

| Setting | Value | Effect |
|---|---|---|
| `opt-level` | `"s"` | optimise for size |
| `lto` | `true` | link-time optimisation across all crates |
| `codegen-units` | `1` | slower build, better optimisation |
| `strip` | `true` | remove debug symbols |

| Step | Command (from `prototype/`) | What it proves or makes |
|---|---|---|
| Unit tests | `cargo test --release` | 53 unit tests (handoff note) |
| Lint | `cargo clippy --release -- -D warnings` | any warning fails the build |
| Licence gate | `cargo deny check licenses bans sources` | see 4.3 |
| API test | `cargo build --release && python3 tests/api_test.py` | 136 end-to-end checks against stand-ins |
| Windows build | `cargo build --release --target x86_64-pc-windows-gnu` | the exe, made on Linux with mingw-w64 |
| Copy | `cp target/x86_64-pc-windows-gnu/release/voucherflow.exe dist/VoucherFlow.exe` | release file |
| SBOM | `python3 tools/sbom.py dist/sbom.cdx.json` | list of every crate and version |
| Installer | `cd installer && makensis -V1 -DVER=0.5.0-beta.1 -DPVER=0.5.0 voucherflow.nsi` | setup exe |

After the Windows build, copy `WebView2Loader.dll` from `target/x86_64-pc-windows-gnu/release` into `dist/`. The cross-build needs `rustup target add x86_64-pc-windows-gnu` and the `gcc-mingw-w64-x86-64` package (README). The `rusqlite` feature `bundled-sqlcipher-vendored-openssl` compiles SQLCipher and OpenSSL from source, so it needs a C compiler and Perl on the build PC; that is why the first build is slow.

### 4.3 `deny.toml`: the licence policy

**Code (verbatim, lines 1–18 of prototype/deny.toml):**

```toml
# cargo-deny policy: run `cargo deny check licenses bans` before each release.
[graph]
targets = ["x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu"]

[licenses]
version = 2
confidence-threshold = 0.9
allow = ["MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause",
         "ISC", "Zlib", "Unicode-3.0", "Unicode-DFS-2016", "MPL-2.0", "CC0-1.0", "BSL-1.0", "CDLA-Permissive-2.0"]

[bans]
multiple-versions = "warn"
wildcards = "deny"
allow-wildcard-paths = true

[sources]
unknown-registry = "deny"
unknown-git = "deny"
```

1. `[graph] targets` — check the crates used for Windows and Linux, not just the build PC.
2. `[licenses] allow` — the only licences accepted: MIT, Apache-2.0 (with or without the LLVM exception), BSD-2/3, ISC, Zlib, Unicode, MPL-2.0, CC0, BSL-1.0 and CDLA-Permissive-2.0. A crate with a GPL licence fails the check. `confidence-threshold = 0.9` is how sure the licence matcher must be.
3. `[bans]` — `multiple-versions = "warn"` warns when two versions of one crate are present (for example `windows-sys`, which appears in four versions). `wildcards = "deny"` forbids `version = "*"`.
4. `[sources]` — only the official crates registry; no unknown git sources.

### 4.4 SBOM

`tools/sbom.py` runs `cargo metadata --locked` and writes a CycloneDX 1.5 JSON list: each component has a name, version, package URL (`pkg:cargo/name@version`) and licence, plus a dependency graph. It adds no network call and no extra tool.

### 4.5 NSIS installer and portable zip

`installer/voucherflow.nsi` builds a per-user installer. Key lines:

**Code (verbatim, lines 8–9 of prototype/installer/voucherflow.nsi):**

```nsis
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\VoucherFlow"
```


**Code (verbatim, lines 28–39 of prototype/installer/voucherflow.nsi):**

```nsis
Section "VoucherFlow"
  SetOutPath "$INSTDIR"
  File "..\dist\VoucherFlow.exe"
  ; WebView2 loader (Microsoft, redistributable) for the Tauri window; WebView2 itself is part of Windows 10 and 11
  File "..\dist\WebView2Loader.dll"
  File "..\LICENSE"
  File "..\THIRD_PARTY_NOTICES.md"
  File /nonfatal "..\dist\sbom.cdx.json"
  File /nonfatal "..\..\docs\VoucherFlow_Guide.html"
  SetOutPath "$INSTDIR\licenses"
  File "..\licenses\*.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
```

- `RequestExecutionLevel user` — no administrator rights needed.
- `InstallDir "$LOCALAPPDATA\Programs\VoucherFlow"` — the program folder, writable by the user, so `VoucherFlow.json` can be saved beside the exe.
- `File` lines — copy the exe, `WebView2Loader.dll`, licence, third-party notices, SBOM (`/nonfatal` means "skip if missing") and the guide.
- The uninstaller removes the program only. The comment at line 49 says client workspaces and the key in Credential Manager are kept.
- `-DVER` and `-DPVER` (on the command line) set the display version and the four-part file version.

The **portable zip** is packed by a short Python script (handoff note section 4). It holds the exe, the DLL, the SBOM, `licenses/`, `samples/`, the golden Tally files (as `tally_proof/`), docs 05–08 and the guide. A user can unzip it anywhere and run it: with no `VoucherFlow.json`, the data goes to a `data` folder beside the exe.

### 4.6 CI: `.github/workflows/ci.yml`

**Code (verbatim, lines 1–46 of .github/workflows/ci.yml):**

```yaml
name: ci
on:
  push:
    paths: ["prototype/**", ".github/workflows/ci.yml"]
  pull_request:
    paths: ["prototype/**"]
permissions:
  contents: read
jobs:
  test:
    runs-on: ubuntu-latest
    defaults:
      run:
        working-directory: prototype
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: clippy
      - run: cargo test --locked
      - run: cargo clippy --locked --all-targets -- -D warnings
      - run: cargo install cargo-deny --locked
      - run: cargo deny check licenses bans sources
      - run: python3 tools/sbom.py sbom.cdx.json
      - name: API end-to-end
        run: |
          pip install openpyxl sqlcipher3-binary
          cargo build --release --locked
          python3 tests/api_test.py
      - uses: actions/upload-artifact@v4
        with:
          name: sbom
          path: prototype/sbom.cdx.json
  windows:
    runs-on: windows-latest
    defaults:
      run:
        working-directory: prototype
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo build --release --locked
      - uses: actions/upload-artifact@v4
        with:
          name: voucherflow-exe
          path: prototype/target/release/voucherflow.exe
```

1. `on: push: paths` — CI runs only when something under `prototype/` (or the workflow file) changes.
2. Job `test` on Ubuntu: `cargo test --locked`, clippy with `-D warnings` on all targets, `cargo install cargo-deny` then the licence check, the SBOM, then the API test. `--locked` makes Cargo use `Cargo.lock` exactly and fail if it would change, so versions cannot drift.
3. The API step installs the two Python packages, builds the release exe on Linux and runs `tests/api_test.py`. Python is needed here only. The step uploads the SBOM as an artifact.
4. Job `windows` on a Windows runner: a plain native `cargo build --release --locked`, uploading `voucherflow.exe`. CI does not use mingw; the cross-compile from Linux is the developer's release route.
5. CI does not run the Playwright screen walk, the NSIS installer or the zip packer. Those are manual release steps.

---

## 5. Dependencies and requirements

### 5.1 Cargo dependencies

Versions are from `prototype/Cargo.lock`. Licences are from `THIRD_PARTY_NOTICES.md` where it states one; "not stated" means the notices file has no row for the crate (the `cargo deny` gate still checks it against the allow list). `windows-sys` appears in four versions in the lock file; the direct dependency in `Cargo.toml` is `0.101`, and the notices table lists a different (0.45.0) entry. Check `cargo metadata` for the exact licence of 0.101.0.

| Crate | Version (lock) | Licence | Used in VoucherFlow for |
|---|---|---|---|
| `tiny_http` | 0.12.0 | MIT OR Apache-2.0 | the local HTTP server on 127.0.0.1 (`main()` serve loop) |
| `rusqlite` | 0.32.1 | MIT | SQLite access; feature `bundled-sqlcipher-vendored-openssl` builds in SQLCipher and OpenSSL for encrypted workspaces |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | derive macros to read and write structured data |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | JSON requests and replies (`json!`, `Value`) |
| `calamine` | 0.40.0 | MIT | reading Excel files (registers, bank statements) |
| `rust_xlsxwriter` | 0.106.0 | MIT OR Apache-2.0 | writing the XLSX reports (`report.rs`) |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | SHA-256 of imported files, XML and the audit hash chain |
| `regex` | 1.13.2 | MIT OR Apache-2.0 | narration rules, parsing, Tally reply tags |
| `getrandom` | 0.2.17 | MIT OR Apache-2.0 | workspace key and session token from system randomness |
| `chrono` | 0.4.46 | MIT OR Apache-2.0 | dates and time stamps (features `clock`, `std` only) |
| `csv` | 1.4.0 | Unlicense/MIT | reading CSV bank files and registers |
| `ureq` | 2.12.1 | MIT OR Apache-2.0 | outbound HTTP/HTTPS: Tally, Zoho Books, AI provider; also the single-instance ping |
| `zip` | 9.9.0 | MIT | writing the `.vfwp` working-paper bundle (`v3.rs`) and reading zip files returned by the portal (`portal.rs`) |
| `lopdf` | 0.48.0 | not stated | reading PDF statements (`pdfbank.rs`), page images for OCR (`ocr.rs`), and writing report PDFs (`pdf.rs`) |
| `ocrs` | 0.14.0 | MIT OR Apache-2.0 (notices, section OCR) | OCR of scanned statements on this PC |
| `rten` | 0.28.0 | MIT OR Apache-2.0 (notices, section OCR) | runs the ONNX models for `ocrs` |
| `tungstenite` | 0.30.0 | MIT OR Apache-2.0 (notices) | WebSocket link to Chrome or Edge for the automated portal session |
| `image` | 0.25.10 | not stated | decode JPEG and PNG for OCR |
| `tauri` (Windows only) | 2.13.1 | MIT OR Apache-2.0 (notices) | the native window with WebView2 |
| `windows-sys` (Windows only) | 0.101.0 (direct) | not stated for this version | Credential Manager calls (`cred.rs`) |
| `tauri-build` (build only) | 2.8.1 | not stated | Windows icon and version resource in `build.rs` |
| `proptest` (dev only) | 1.12.0 | not stated | property-based unit tests |

Not direct dependencies, but important: `libsqlite3-sys` 0.30.1 (MIT) is the SQLite binding that `rusqlite` pulls in; `openssl-src` 300.6.1+3.6.3 is the OpenSSL source that is compiled in (Apache-2.0 per the notices file); SQLCipher itself is BSD-style. The OCR model files `models/text-detection.onnx` and `models/text-recognition.onnx` are built into the exe; the notices file warns that the weights' licence is not separately stated and must be confirmed before distribution outside the firm.

### 5.2 Developer toolchain

| Tool | Needed for |
|---|---|
| Rust stable (`rustup`) with the `x86_64-pc-windows-gnu` target | build and test |
| C compiler, Perl and `make` | compiling the vendored SQLCipher and OpenSSL (my reading of the feature name; the README does not list them) |
| mingw-w64 (`gcc-mingw-w64-x86-64`) | Windows cross-build from Linux |
| `cargo-deny` | licence gate |
| NSIS (`makensis`) | installer |
| Python 3.10+ with `sqlcipher3-binary` and `openpyxl` | `api_test.py`, stand-ins, SBOM and guide builder (the exact minimum Python version is not stated in the repository; 3.10 follows the brief) |
| Node.js with Playwright and Chromium | `tests/ui_test.js` screen walk |

### 5.3 End-user requirements

- Windows 10 or 11, 64-bit.
- WebView2 runtime (part of Windows 10 and 11). If missing, the exe falls back to an Edge app window or the browser.
- Nothing else: no Python, Rust, database or OCR tool. For the GST portal route only, a Chrome or Edge browser. For Tally posting, TallyPrime with its XML port enabled; for Zoho, an internet link.

---

## 6. Where Rust excels, where Python excels, and why both

### 6.1 Comparison

| Quality | Rust | Python | What VoucherFlow does |
|---|---|---|---|
| Speed | Compiled and fast; no interpreter between the code and the CPU | Slower. Fine for small checks | Rust for everything the user waits for |
| Single exe | One file, no runtime to install | Needs Python and packages on every PC | Product is one exe; Python never ships |
| Memory safety | Checked at compile time; no null, no buffer overrun in safe code | Safe, but errors appear while running | Rust holds keys, parsing and the server |
| Money as integer paise | Strong types (`i64`, `Paise`). A float cannot slip in unseen | `int` works, but `float` and `Decimal` mix easily | Rust stores and sums paise; Python tests compare paise |
| Encryption | SQLCipher and OpenSSL linked in; Credential Manager through `windows-sys` | `sqlcipher3-binary` can read the file, but needs a runtime | Rust encrypts. Python only opens test workspaces to check them |
| Start-up | Instant | Interpreter start plus imports | Rust |
| Ease of writing tests | Unit tests sit beside the code (`#[cfg(test)]`); slow to compile | Quick to write, no compile wait, rich libraries (`openpyxl`) | Rust unit tests for pure logic; Python for whole-app scenarios |
| Stand-in servers | Possible, but heavy | A fake Tally is 44 lines with `http.server` | Python (`faketally.py`, `fakeservices.py`, `fakeportal.py`) |
| Scripting build steps | Possible (`build.rs`), but verbose | Short and readable | Python for SBOM, test data and the guide; `build.rs` only for what must run inside Cargo |

### 6.2 Seven examples from this codebase

1. **Money.** `classify::resolve(&r.narr, r.debit > 0, ...)` and the `bank` table hold `debit` and `credit` as integers in paise. `inr()` in the page formats them with Indian commas. Rust makes a rounding slip a type error; the Python tests compare exact integers.
2. **One exe.** `build.rs` embeds the page and fonts; `include_str!` bakes them in; the OCR models are built in too. Copying one file to a PC installs the product.
3. **Encryption and key custody.** `machine_key`, `cred.rs` and `db::apply_key` keep the key in Credential Manager and the data in SQLCipher. Python is not involved, so no runtime holds the key.
4. **Panic safety at the edge.** `catch_unwind` around `route()` (main.rs line 2263) turns a crash into a clean 500 reply and the server carries on. The error text says nothing was posted by that request.
5. **Exact XML for Tally.** `tally::envelope_vouchers` and `parse_resp` build and read the XML in Rust. `faketally.py` (44 lines) answers the same port in Python, so `api_test.py` can post, reject and lose the connection without a real Tally.
6. **Whole-app tests in Python.** `api_test.py` (501 lines) starts the exe with `VF_DATA`, `VF_PORT`, `VF_TOKEN` and `VF_NO_BROWSER`, then calls the API like the window does. The test knobs live in the Rust `main()`; the test logic lives in Python.
7. **Build-time scripting.** `tools/sbom.py` (22 lines) turns `cargo metadata` into a CycloneDX file. The same in Rust would be longer with no gain.

An eighth example is the split of the screen: the page is JavaScript, not Rust or Python, because it runs in WebView2. Rust only serves it.

### 6.3 When to write new code in which language

| If the new code... | Write it in |
|---|---|
| runs inside the product on the user's PC | Rust |
| touches money, the workspace file, keys, or anything audited | Rust |
| parses a new bank or GST file format | Rust (`parse.rs`), with a unit test, plus a sample in `samples/` |
| is a new screen or button | HTML/JS in `ui/index.html`, with a Rust route if it needs data |
| checks the whole app through its API, or needs a fake external server | Python in `tests/` |
| makes a report about the build (SBOM, file lists, test data) | Python in `tools/` |
| must run before compiling, to prepare input for the compiler | `build.rs` |
| is a one-off script for you, not for the user | Python; never add it to the exe |

Rule of thumb: if the user's PC needs it to work, it is Rust. If only a developer or CI needs it, Python is fine.

---

## 7. Glossary (30 terms)

| # | Term | Meaning |
|---|---|---|
| 1 | Cargo | Rust's build tool and package manager. Reads `Cargo.toml` and `Cargo.lock` |
| 2 | Crate | A Rust package. `tiny_http` and `regex` are crates |
| 3 | `Cargo.lock` | The exact version of every crate used. `--locked` makes builds follow it |
| 4 | `build.rs` | A Rust program Cargo runs before compiling, here to embed the page and fonts |
| 5 | Closure | A small unnamed function written `\|x\| ...` |
| 6 | `Result` and `?` | `Result` is a value or an error. `?` returns the error to the caller at once |
| 7 | `match` | Chooses a branch by value, as in `route()` on (method, path) |
| 8 | Clippy | Rust's lint tool. `-D warnings` makes every warning a failure |
| 9 | Cross-compile | Build for Windows on a Linux PC (`--target x86_64-pc-windows-gnu`) |
| 10 | SBOM | Software bill of materials: a list of every part inside the product |
| 11 | Tauri | The library that makes the native window |
| 12 | WebView2 | Microsoft's web engine, part of Windows 10 and 11, that shows the page |
| 13 | tiny_http | Small Rust web server used on 127.0.0.1 |
| 14 | Route | One (method, path) pair the server answers, such as `POST /api/import` |
| 15 | Token | Random secret per session, sent in `X-VF-Token` with every request |
| 16 | Host / Origin check | Refusing requests whose Host or Origin header is not this local server |
| 17 | SQLCipher | SQLite with whole-file encryption |
| 18 | Credential Manager | Windows store for secrets, used for the workspace key |
| 19 | Workspace (`.vfw`) | One encrypted database file per client |
| 20 | Audit chain | Each audit row holds a hash of the one before, so changes show up |
| 21 | SHA-256 | Fixed-size fingerprint of a file; same file, same hash |
| 22 | Paise | 1/100 rupee. All money is stored as whole paise |
| 23 | Narration | The text on a bank line that says what the payment was for |
| 24 | Suspense | A holding ledger for bank lines that no rule or memory could classify |
| 25 | Ledger master | The record of an account in Tally or Zoho, created before any entry uses it |
| 26 | Voucher | A Tally entry: sales, purchase, receipt, payment, journal or contra |
| 27 | GSTR-2B | The monthly auto-drafted statement of a buyer's eligible input tax credit |
| 28 | ITC | Input tax credit: GST paid on purchases that can be set off against GST payable |
| 29 | Outbox | The client's folder where VoucherFlow writes XML or JSON files for manual import |
| 30 | Stand-in (test double) | A fake Tally, Zoho or portal server written in Python for tests |
