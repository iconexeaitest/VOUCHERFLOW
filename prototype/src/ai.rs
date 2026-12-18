//! Outbound calls that leave the office network: the optional AI model worker (masked bank narrations in,
//! a ledger name out) and the Zoho Books API. HTTPS only, except to this PC (a local model, or a test stand-in).

use crate::{cred, db, es, i, qj, s, tally, App};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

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

// ------------------------------------------------------------------ model worker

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

// ------------------------------------------------------------------ Zoho Books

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
}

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
