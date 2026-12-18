//! How GST return data reaches a client workspace: the data route.
//!
//! * Office switch for the automated portal session. It is OFF by default. Turning it on needs the
//!   operator to confirm the portal's terms and to give a written-permission reference; the switch
//!   records who turned it on or off and when. It is kept per PC in `portal_switch.json`.
//! * Route per client (workspace meta `data_route`): `manual` (default: files downloaded by hand and
//!   dropped in C2), `api` (a GST Suvidha Provider; the client's date of API access is recorded, no
//!   adapter ships in this build) or `browser` (the automated portal session; refused while the office
//!   switch is off).
//! * Portal session: a visible Chrome or Edge window with a fresh temporary profile, driven over the
//!   DevTools protocol. The operator types the captcha (and an OTP if the portal asks) in VoucherFlow.
//!   VoucherFlow never reads, solves or guesses a captcha. The password is held in memory for the
//!   session only and is never stored or written to a log. Downloaded files wait in the portal inbox
//!   until the operator imports them; each import batch records its source (`via`).
//!
//! The selectors live in a recipe (built in, overridable by `portal_recipe.json` in the data folder),
//! so a portal change needs an edited file, not a new build.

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

// ------------------------------------------------------------------ office switch and route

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
pub fn office(dir: &Path) -> Office {
    std::fs::read_to_string(office_path(dir)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
fn save_office(dir: &Path, o: &Office) -> Result<(), String> {
    std::fs::write(office_path(dir), serde_json::to_string_pretty(o).map_err(es)?).map_err(es)
}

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

// ------------------------------------------------------------------ session state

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

// ------------------------------------------------------------------ portal inbox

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

// ------------------------------------------------------------------ routes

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
        ("POST", "/api/route/public_search") => {
            let mut o = office(&app.dir);
            o.public_search = bl("on");
            o.public_by = app.actor.clone();
            o.public_at = db::now();
            save_office(&app.dir, &o)?;
            audit_if_open(app, if o.public_search { "gstin.public_on" } else { "gstin.public_off" }, "public Search Taxpayer, no login, captcha typed by the operator");
            Ok(Out::J(route_state(app)))
        }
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

fn recipe(dir: &Path) -> Value {
    let mut r: Value = serde_json::from_str(RECIPE).expect("built-in recipe");
    if let Some(Value::Object(m)) = std::fs::read_to_string(dir.join("portal_recipe.json")).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        for (k, v) in m {
            r[k] = v;
        }
    }
    r
}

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
    job.set("starting", "Opening the browser");
    *JOB.lock().unwrap() = Some(job.clone());
    app.audit("portal.session", &if check { "check portal access (sign-in page only)".to_string() } else { format!("returns {} months {} user {user}; GSTIN names {}", rets.join(","), months.join(","), gstins.len()) })?;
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

// ------------------------------------------------------------------ the session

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

    /// Signed-in Search Taxpayer: no captcha after sign-in. The page's own fetch carries the session cookie.
    /// Answers go to gstin_names_<time>.json in the portal inbox; nothing else is written.
    fn search_names(&self, job: &Job, d: &mut Cdp, pace: Duration) -> Result<usize, Fail> {
        if self.gstins.is_empty() {
            return Ok(0);
        }
        let url = s(&self.rc, "auth_search_url");
        let mut found = vec![];
        for g in &self.gstins {
            self.guard(job, d)?;
            job.set("searching", &format!("GSTIN name {g}"));
            let js = format!("(async()=>{{try{{const r=await fetch({},{{method:'POST',credentials:'include',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{gstin:{}}})}});return await r.text();}}catch(e){{return ''}}}})()", serde_json::to_string(&url).unwrap_or_default(), serde_json::to_string(g).unwrap_or_default());
            let text = d.eval_str(&js).unwrap_or_default();
            match serde_json::from_str::<Value>(&text).ok().filter(|v| crate::gstin::from_portal(v).is_some()) {
                Some(v) => found.push(v),
                None => job.note(&format!("{g}: no name in the portal's answer")),
            }
            std::thread::sleep(pace);
        }
        if !found.is_empty() {
            let f = self.dl.join(format!("gstin_names_{}.json", chrono::Local::now().format("%Y%m%d_%H%M%S")));
            std::fs::write(&f, serde_json::to_string_pretty(&found).unwrap_or_default()).map_err(|e| Fail::Other(e.to_string()))?;
        }
        Ok(found.len())
    }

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
}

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

// ------------------------------------------------------------------ browser over the DevTools protocol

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
