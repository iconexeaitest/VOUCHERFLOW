//! Orchestrator and agents (Beta 1.5, doc 12). The orchestrator is plain code, not an AI model: it runs the
//! same way on the same data, costs nothing per step, and leaves a full record. It hands work to agents in a
//! fixed order, cheapest first. Agents do not call each other: each one writes its answers (votes) to a shared
//! table (`chain_vote`), and the Evaluator reads them. Only the AI agent calls a model, only on rows no other
//! agent could answer, and only within the budget set in L6. Every chain ends at a person gate: nothing is
//! posted, filed or sent by a chain.
//!
//! Self-learning: each agent has a trust score, learned from what people did with its answers (kept or
//! changed, from the correction table). The Evaluator weighs each vote by that trust. Person-made decisions
//! of every client also feed the firm store (cross-client patterns, firm.rs), which stays on this PC.

use crate::{bankx, classify, coa, db, es, firm, i, qj, s, App};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Instant;

pub const OPEN: &str = "status NOT IN ('posted','exported','confirmed_posted','unknown','paired')";
/// Rows a chain or the AI agent set: they must be confirmed by a person before posting.
pub fn needs_confirm(basis: &str) -> bool {
    basis.starts_with("AI") || basis.starts_with("Similar") || basis.starts_with("Firm")
}
pub const CONFIRM_SQL: &str = "(basis LIKE 'AI%' OR basis LIKE 'Similar%' OR basis LIKE 'Firm%')";

pub struct Ctx<'a> {
    pub app: &'a App,
    pub run: i64,
    pub ai_calls: i64,
    pub stop: Option<String>,
}

type StepFn = fn(&mut Ctx) -> Result<Value, String>;

pub struct Agent {
    pub name: &'static str,
    pub job: &'static str,
    pub f: StepFn,
}

/// The chains built so far. C2 to C9 follow doc 12 and reuse this runner.
pub const CHAINS: &[(&str, &str, &str)] = &[("C1", "Bank classification", "Bank import, or Run chain in B1 or L6")];

pub fn plan(chain: &str) -> Option<Vec<Agent>> {
    match chain {
        "C1" => Some(vec![
            Agent { name: "Memory", job: "Client rules, memory, global rules, library", f: step_memory },
            Agent { name: "Audit", job: "Ledgers already in the books, duplicate rows and documents", f: step_audit },
            Agent { name: "Similarity", job: "Rows like ones a person or rule already classified (60% or more)", f: step_similar },
            Agent { name: "Firm", job: "What other clients' people decided for this counterparty", f: step_firm },
            Agent { name: "Library", job: "Chart library keywords", f: step_library },
            Agent { name: "Evaluator", job: "Weigh the votes; agreement raises confidence; disagreement goes to a person", f: step_evaluate },
            Agent { name: "AI", job: "Suspense residue only, masked, within the budget", f: step_ai },
            Agent { name: "Learner", job: "Proposals for Suspense groups; share decisions with the firm store", f: step_learn },
            Agent { name: "Gate", job: "Stop for a person: confirm in B1, decide disagreements", f: step_gate },
        ]),
        _ => None,
    }
}

pub fn is_on(c: &Connection, chain: &str) -> bool {
    db::meta_get(c, &format!("chain_{}", chain.to_lowercase())) == "on"
}

fn cap(c: &Connection, k: &str, dflt: i64) -> i64 {
    db::meta_get(c, k).parse().ok().filter(|x: &i64| *x >= 0).unwrap_or(dflt)
}

/// The runner. `trigger` is "manual" (Run now / Run chain) or an event such as "import"; an event runs the
/// chain only when its switch is on for this client.
pub fn run(app: &App, chain: &str, trigger: &str) -> Result<Value, String> {
    let c = app.c()?;
    let agents = plan(chain).ok_or_else(|| format!("No chain {chain}"))?;
    if trigger != "manual" && !is_on(c, chain) {
        return Ok(json!({"skipped": true, "message": format!("Chain {chain} is off for this client (L6)")}));
    }
    c.execute("INSERT INTO chain_run(chain,trigger,actor,started,outcome) VALUES(?1,?2,?3,?4,'running')", params![chain, trigger, app.actor, db::now()]).map_err(es)?;
    let run_id = c.last_insert_rowid();
    // votes are kept for the last 20 runs only (the runs L6 lists)
    c.execute("DELETE FROM chain_vote WHERE run_id <= ?1 - 20", [run_id]).map_err(es)?;
    let mut ctx = Ctx { app, run: run_id, ai_calls: 0, stop: None };
    let t0 = Instant::now();
    let mut steps = vec![];
    let mut outcome = "done".to_string();
    for a in &agents {
        // a stop skips the remaining agents, but the chain still ends at the person gate
        if let Some(why) = ctx.stop.as_ref().filter(|_| a.name != "Gate") {
            steps.push(json!({"agent": a.name, "job": a.job, "ms": 0, "skipped": why}));
            continue;
        }
        let t = Instant::now();
        match (a.f)(&mut ctx) {
            Ok(v) => steps.push(json!({"agent": a.name, "job": a.job, "ms": t.elapsed().as_millis() as i64, "out": v})),
            Err(e) => {
                steps.push(json!({"agent": a.name, "job": a.job, "ms": t.elapsed().as_millis() as i64, "error": e}));
                outcome = format!("failed at {}: {e}", a.name);
                break;
            }
        }
    }
    if let Some(why) = &ctx.stop {
        if outcome == "done" {
            outcome = format!("stopped: {why}");
        }
    }
    let ms = t0.elapsed().as_millis() as i64;
    let gate = steps.iter().find(|x| x["agent"] == "Gate").map(|x| x["out"].clone()).unwrap_or(json!({}));
    let summary = format!("{} step(s); {} to confirm, {} disagreements, {} in Suspense; AI calls {}", steps.len(), i(&gate, "to_confirm"), i(&gate, "disagree"), i(&gate, "suspense"), ctx.ai_calls);
    c.execute("UPDATE chain_run SET ended=?1, steps=?2, ai_calls=?3, outcome=?4, ms=?5, summary=?6 WHERE id=?7", params![db::now(), Value::Array(steps.clone()).to_string(), ctx.ai_calls, outcome, ms, summary, run_id]).map_err(es)?;
    app.audit("chain.run", &format!("{chain} run {run_id} trigger {trigger}: {summary}; {outcome}; {ms} ms"))?;
    Ok(json!({"id": run_id, "chain": chain, "trigger": trigger, "outcome": outcome, "summary": summary, "steps": steps, "ai_calls": ctx.ai_calls, "ms": ms}))
}

// ------------------------------------------------------------------ agent trust (self-learning)

/// The agent that gave a basis.
pub fn agent_of(basis: &str) -> &'static str {
    match basis {
        b if b.starts_with("Rule") => "Rule",
        b if b.starts_with("Memory") => "Memory",
        b if b.starts_with("Global") => "Global",
        b if b.starts_with("Similar") => "Similarity",
        b if b.starts_with("Firm") => "Firm",
        b if b.starts_with("AI") => "AI",
        b if b.starts_with("Library") => "Library",
        _ => "",
    }
}

/// Trust per agent: the share of its answers that people kept, with a prior of 80% worth four decisions,
/// so a new agent starts at 0.8 and moves with the evidence.
pub fn trust(c: &Connection) -> HashMap<String, (f64, i64, i64)> {
    let mut m: HashMap<String, (f64, i64, i64)> = HashMap::new();
    let rows = qj(c, "SELECT from_basis, from_ledger, to_ledger FROM correction WHERE COALESCE(from_basis,'')<>''", &[]).unwrap_or_default();
    let mut tally: HashMap<&str, (i64, i64)> = HashMap::new();
    for r in &rows {
        let a = agent_of(&s(r, "from_basis"));
        if a.is_empty() || s(r, "from_ledger") == "Suspense" {
            continue;
        }
        let e = tally.entry(a).or_default();
        e.1 += 1;
        if s(r, "from_ledger").eq_ignore_ascii_case(&s(r, "to_ledger")) {
            e.0 += 1;
        }
    }
    for a in ["Rule", "Memory", "Global", "Similarity", "Firm", "Library", "AI"] {
        let (k, n) = tally.get(a).cloned().unwrap_or_default();
        m.insert(a.into(), ((k as f64 + 3.2) / (n as f64 + 4.0), k, n));
    }
    m
}

// ------------------------------------------------------------------ the C1 agents

fn open_suspense(c: &Connection) -> Result<Vec<Value>, String> {
    qj(c, &format!("SELECT id, narr, debit FROM bank WHERE ledger='Suspense' AND {OPEN} AND basis NOT IN ('User','User split')"), &[])
}

fn vote(ctx: &Ctx, bank_id: i64, agent: &str, ledger: &str, vtype: &str, conf: f64, basis: &str) -> Result<(), String> {
    ctx.app.c()?.execute("INSERT INTO chain_vote(run_id,bank_id,agent,ledger,vtype,conf,basis) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![ctx.run, bank_id, agent, ledger, vtype, conf, basis]).map_err(es)?;
    Ok(())
}

fn step_memory(ctx: &mut Ctx) -> Result<Value, String> {
    let changed = crate::reclassify_rows(ctx.app, true)?;
    let c = ctx.app.c()?;
    let by = qj(c, &format!("SELECT CASE WHEN basis LIKE 'Rule%' THEN 'Rule' WHEN basis LIKE 'Memory%' THEN 'Memory' WHEN basis LIKE 'Global%' THEN 'Global' WHEN basis='Library' THEN 'Library' WHEN ledger='Suspense' THEN 'Suspense' ELSE 'Other' END b, COUNT(*) n FROM bank WHERE {OPEN} GROUP BY 1"), &[])?;
    Ok(json!({"changed": changed, "by_basis": by}))
}

/// Upper-case name with common spellings made one: M/S, PRIVATE/PVT, LIMITED/LTD, &/AND, punctuation, spaces.
pub fn norm_name(x: &str) -> String {
    let u = x.to_uppercase().replace('&', " AND ");
    let words: Vec<String> = u
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '/')
        .filter(|w| !w.is_empty())
        .filter(|w| !["M/S", "MS", "M/S.", "THE"].contains(w))
        .map(|w| {
            match w.trim_matches('/') {
                "PRIVATE" => "PVT",
                "LIMITED" => "LTD",
                "COMPANY" => "CO",
                "CORPORATION" => "CORP",
                "BROTHERS" => "BROS",
                "INDUSTRIES" => "IND",
                "ENTERPRISES" => "ENT",
                other => other,
            }
            .replace('/', "")
        })
        .collect();
    // "P" before LTD is the short form of PRIVATE: ABC P LTD, ABC (P) LIMITED, ABC P. LTD.
    let mut out: Vec<String> = vec![];
    for (k, w) in words.iter().enumerate() {
        let next_ltd = words.get(k + 1).map(|n| n == "LTD").unwrap_or(false);
        out.push(match w.as_str() {
            "P" | "PRIV" | "PVTE" if next_ltd => "PVT".into(),
            "PLTD" => "PVTLTD".into(),
            "LIMITED" => "LTD".into(),
            _ => w.clone(),
        });
    }
    out.concat()
}

/// Normalised name -> books ledger. When two books ledgers share one normalised name there is no safe
/// target, so that name is left out (the Audit agent then renames nothing to it).
fn books_by_norm(list: &[(String, String)]) -> HashMap<String, String> {
    let mut by_norm: HashMap<String, String> = HashMap::new();
    let mut twice = std::collections::HashSet::new();
    for (n, _) in list {
        let k = norm_name(n);
        if k.is_empty() || by_norm.get(&k).is_some_and(|b| !b.eq_ignore_ascii_case(n)) {
            twice.insert(k);
        } else {
            by_norm.insert(k, n.clone());
        }
    }
    by_norm.retain(|k, _| !twice.contains(k));
    by_norm
}

/// The Audit agent. Before anything reaches the books it makes sure no ledger is created twice:
/// a name on a row that matches a ledger already in the books (same normalised name, or a GSTIN whose stored
/// legal or trade name is in the books) is changed to the books' name, and the alias is kept. It also counts
/// rows and documents that look like repeats, and GSTINs that are not active.
pub fn audit_names(app: &App, apply: bool) -> Result<Value, String> {
    let c = app.c()?;
    let (_, list) = coa::books_list(c);
    let books_gst = crate::masters::books_gstins(c);
    let by_norm = books_by_norm(&list);
    let exact: std::collections::HashSet<String> = list.iter().map(|x| x.0.to_uppercase()).collect();
    let mut found: Vec<Value> = vec![];
    let mut seen = std::collections::HashSet::new();
    let names = qj(c, &format!("SELECT ledger name, '' gstin FROM bank WHERE {OPEN} AND ledger NOT IN ('Suspense','(Split)') UNION SELECT party, MAX(COALESCE(gstin,'')) FROM doc WHERE COALESCE(party,'')<>'' AND status NOT IN ('posted','exported','confirmed_posted') GROUP BY party"), &[])?;
    for r in &names {
        let (n, g) = (s(r, "name"), s(r, "gstin"));
        if n.is_empty() || exact.contains(&n.to_uppercase()) || !seen.insert(n.to_uppercase()) {
            continue;
        }
        let mut hit = by_norm.get(&norm_name(&n)).map(|b| (b.clone(), "same name, other spelling".to_string()));
        if hit.is_none() && !g.is_empty() {
            if let Some(b) = books_gst.get(&g.to_uppercase()) {
                hit = Some((b.clone(), format!("GSTIN {g}: ledger in the books")));
            }
        }
        if hit.is_none() && !g.is_empty() {
            if let Some(rec) = crate::gstin::cached(&g) {
                for k in ["legal", "trade"] {
                    if let Some(b) = by_norm.get(&norm_name(&s(&rec, k))) {
                        hit = Some((b.clone(), format!("GSTIN {g}: {k} name")));
                        break;
                    }
                }
            }
            if hit.is_none() {
                let other: Option<String> = c.query_row("SELECT party FROM doc WHERE gstin=?1 AND UPPER(party)<>UPPER(?2) AND COALESCE(party,'')<>'' LIMIT 1", params![g, n], |x| x.get(0)).ok();
                if let Some(o) = other.filter(|o| exact.contains(&o.to_uppercase())) {
                    hit = Some((o, format!("GSTIN {g}: name already used")));
                }
            }
        }
        if let Some((books, why)) = hit {
            if apply {
                let nb = c.execute(&format!("UPDATE bank SET ledger=?1 WHERE UPPER(ledger)=UPPER(?2) AND {OPEN}"), params![books, n]).map_err(es)?;
                let nd = c.execute("UPDATE doc SET party=?1 WHERE UPPER(party)=UPPER(?2) AND status NOT IN ('posted','exported','confirmed_posted')", params![books, n]).map_err(es)?;
                c.execute("INSERT INTO ledger_alias(name,books_name,basis,ts,actor) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(name) DO UPDATE SET books_name=?2, basis=?3, ts=?4, actor=?5", params![n, books, why, db::now(), app.actor]).map_err(es)?;
                app.audit("audit.alias", &format!("'{n}' -> '{books}' ({why}); {nb} bank row(s), {nd} document(s); no new ledger"))?;
            }
            found.push(json!({"name": n, "books": books, "why": why}));
        }
    }
    let dup_rows: i64 = c.query_row(&format!("SELECT COUNT(*) FROM bank WHERE {OPEN} AND flag LIKE '%earlier import%'"), [], |x| x.get(0)).map_err(es)?;
    let dup_docs = qj(c, "SELECT kind, gstin, doc_norm, COUNT(*) n FROM doc WHERE kind IN ('sales','purchase') AND COALESCE(doc_norm,'')<>'' GROUP BY kind, gstin, doc_norm HAVING n>1", &[])?;
    let mut inactive = 0;
    for r in qj(c, "SELECT DISTINCT gstin FROM doc WHERE COALESCE(gstin,'')<>''", &[])? {
        if let Some(rec) = crate::gstin::cached(&s(&r, "gstin")) {
            let st = s(&rec, "status");
            if !st.is_empty() && !st.eq_ignore_ascii_case("Active") {
                inactive += 1;
            }
        }
    }
    Ok(json!({"aliases": found, "books_list": list.len(), "repeat_rows": dup_rows, "repeat_documents": dup_docs, "inactive_gstins": inactive, "applied": apply}))
}

fn step_audit(ctx: &mut Ctx) -> Result<Value, String> {
    let mut v = audit_names(ctx.app, true)?;
    let names = crate::gstin::fill(ctx.app)?;
    v["gstin_named"] = names["filled"].clone();
    v["gstin_queue"] = json!(names["queue"].as_array().map(|a| a.len()).unwrap_or(0));
    v["aliases"] = json!(v["aliases"].as_array().map(|a| a.len()).unwrap_or(0));
    v["repeat_documents"] = json!(v["repeat_documents"].as_array().map(|a| a.len()).unwrap_or(0));
    // clear earlier disagreement notes on open rows; the Evaluator writes fresh ones
    let c = ctx.app.c()?;
    for r in qj(c, &format!("SELECT id, flag FROM bank WHERE {OPEN} AND flag LIKE '%Agents disagree%'"), &[])? {
        c.execute("UPDATE bank SET flag=?1 WHERE id=?2", params![clear_disagree(&s(&r, "flag")), i(&r, "id")]).map_err(es)?;
    }
    Ok(v)
}

/// A flag with the Evaluator's note taken out. The note is "Agents disagree: A says X; B says Y", so the
/// "says" parts after it go too; other notes stay.
fn clear_disagree(flag: &str) -> String {
    let mut in_note = false;
    let kept: Vec<&str> = flag
        .split("; ")
        .filter(|x| {
            if x.starts_with("Agents disagree") {
                in_note = true;
            } else if !(in_note && x.contains(" says ")) {
                in_note = false;
            }
            !in_note
        })
        .map(|x| x.trim())
        .filter(|x| !x.is_empty())
        .collect();
    kept.join("; ")
}

fn step_similar(ctx: &mut Ctx) -> Result<Value, String> {
    let c = ctx.app.c()?;
    let known: Vec<(std::collections::HashSet<String>, bool, String, String)> = qj(c, "SELECT narr, debit, ledger, vtype FROM bank WHERE ledger NOT IN ('Suspense','(Split)') AND (basis='User' OR basis LIKE 'Rule%' OR basis LIKE 'Memory%' OR basis LIKE 'Global%')", &[])?
        .iter()
        .map(|r| (bankx::tokens(&s(r, "narr")), i(r, "debit") > 0, s(r, "ledger"), s(r, "vtype")))
        .collect();
    let mut n = 0;
    for r in open_suspense(c)? {
        let tk = bankx::tokens(&s(&r, "narr"));
        let dr = i(&r, "debit") > 0;
        let best = known.iter().filter(|k| k.1 == dr).map(|k| (bankx::jaccard(&tk, &k.0), k)).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((score, k)) = best.filter(|b| b.0 >= 0.6) {
            // 60% of words shared is enough for a suggestion (doc 06), so it maps to 0.70: above the gate at trust 0.8.
            let conf = 0.7 + 0.25 * (score - 0.6) / 0.4;
            vote(ctx, i(&r, "id"), "Similarity", &k.2, &k.3, conf, &format!("{:.0}% of words shared", score * 100.0))?;
            n += 1;
        }
    }
    Ok(json!({"votes": n}))
}

fn step_firm(ctx: &mut Ctx) -> Result<Value, String> {
    let c = ctx.app.c()?;
    if db::meta_get(c, "firm_learning") == "off" {
        return Ok(json!({"votes": 0, "note": "Cross-client learning is off for this client (L6)"}));
    }
    let f = firm::open()?;
    let tag = firm::client_tag(&ctx.app.file);
    let mut n = 0;
    for r in open_suspense(c)? {
        let k = classify::memory_key(&s(&r, "narr"));
        if k.is_empty() {
            continue;
        }
        let dir = if i(&r, "debit") > 0 { "Dr" } else { "Cr" };
        if let Some((led, vt, agree, total)) = firm::firm_vote(&f, &k, dir, &tag) {
            let conf = (0.55 + 0.1 * agree.min(4) as f64).min(0.9);
            vote(ctx, i(&r, "id"), "Firm", &led, &vt, conf, &format!("{agree} of {total} other clients"))?;
            n += 1;
        }
    }
    Ok(json!({"votes": n}))
}

fn step_library(ctx: &mut Ctx) -> Result<Value, String> {
    let c = ctx.app.c()?;
    let mut n = 0;
    for r in open_suspense(c)? {
        let dr = i(&r, "debit") > 0;
        if let Some((led, kw)) = coa::keyword_ledger(&s(&r, "narr"), dr) {
            vote(ctx, i(&r, "id"), "Library", &led, if dr { "Payment" } else { "Receipt" }, 0.5, &format!("keyword {kw}"))?;
            n += 1;
        }
    }
    Ok(json!({"votes": n}))
}

/// Score of one answer: 1 - product of (1 - trust x confidence) over the agents that gave it, so two agreeing
/// agents score higher than either alone. A row is set only at 0.55 or more, and only when no agent disagrees.
fn step_evaluate(ctx: &mut Ctx) -> Result<Value, String> {
    let c = ctx.app.c()?;
    let tr = trust(c);
    let votes = qj(c, "SELECT bank_id, agent, ledger, vtype, conf, basis FROM chain_vote WHERE run_id=?1 ORDER BY bank_id", &[&ctx.run])?;
    let mut by_row: Vec<(i64, Vec<&Value>)> = vec![];
    for v in &votes {
        let id = i(v, "bank_id");
        match by_row.last_mut() {
            Some((k, l)) if *k == id => l.push(v),
            _ => by_row.push((id, vec![v])),
        }
    }
    let (mut set, mut disagree, mut weak, mut high, mut med, mut low) = (0, 0, 0, 0, 0, 0);
    for (id, vs) in by_row {
        // The Library agent is the weakest voter: when a stronger agent answered, a Library vote can agree
        // and add weight, but it cannot start a disagreement.
        let strong: Vec<&Value> = vs.iter().copied().filter(|v| s(v, "agent") != "Library").collect();
        let vs: Vec<&Value> = if strong.is_empty() { vs } else { vs.into_iter().filter(|v| s(v, "agent") != "Library" || strong.iter().any(|x| s(x, "ledger").eq_ignore_ascii_case(&s(v, "ledger")))).collect() };
        let mut groups: Vec<(String, String, Vec<&Value>)> = vec![];
        for v in vs {
            let l = s(v, "ledger");
            match groups.iter_mut().find(|g| g.0.eq_ignore_ascii_case(&l)) {
                Some(g) => g.2.push(v),
                None => groups.push((l, s(v, "vtype"), vec![v])),
            }
        }
        if groups.len() > 1 {
            let note = format!("Agents disagree: {}", groups.iter().map(|g| format!("{} says {}", g.2.iter().map(|v| s(v, "agent")).collect::<Vec<_>>().join("+"), g.0)).collect::<Vec<_>>().join("; "));
            c.execute("UPDATE bank SET flag=TRIM(COALESCE(NULLIF(flag,'')||'; ','')||?1) WHERE id=?2", params![note, id]).map_err(es)?;
            disagree += 1;
            continue;
        }
        let (led, vt, g) = &groups[0];
        let score = 1.0 - g.iter().map(|v| 1.0 - v["conf"].as_f64().unwrap_or(0.0) * tr.get(&s(v, "agent")).map(|t| t.0).unwrap_or(0.8)).product::<f64>();
        if score < 0.55 {
            weak += 1;
            continue;
        }
        let agents: Vec<String> = g.iter().map(|v| s(v, "agent")).collect();
        let lead = if agents.iter().any(|a| a == "Similarity") { "Similar" } else { "Firm" };
        let more: Vec<&str> = agents.iter().filter(|a| !(a.as_str() == "Similarity" && lead == "Similar") && !(a.as_str() == "Firm" && lead == "Firm")).map(|a| a.as_str()).collect();
        let pct = (score * 100.0).round() as i64;
        let basis = if more.is_empty() { format!("{lead} {pct}%") } else { format!("{lead} {pct}% +{}", more.join("+")) };
        let vt = if led == "Cash" { "Contra".to_string() } else { vt.clone() };
        set += c.execute("UPDATE bank SET ledger=?1, vtype=?2, basis=?3 WHERE id=?4 AND ledger='Suspense'", params![led, vt, basis, id]).map_err(es)?;
        match pct {
            x if x >= 85 => high += 1,
            x if x >= 70 => med += 1,
            _ => low += 1,
        }
    }
    Ok(json!({"set": set, "disagree": disagree, "weak": weak, "bands": {"high": high, "medium": med, "low": low}, "trust": tr.iter().map(|(k, v)| (k.clone(), json!({"trust": (v.0 * 100.0).round() / 100.0, "kept": v.1, "decisions": v.2}))).collect::<serde_json::Map<_, _>>()}))
}

/// The AI agent joins the chain by itself once the client has AI set up in S4 (a key, or a local model).
pub fn ai_ready(c: &Connection) -> bool {
    let mode = db::meta_get(c, "ai_mode");
    !mode.is_empty() && mode != "off" && !db::meta_get(c, "ai_model").is_empty() && (mode == "local" || crate::cred::has("ai_key"))
}

fn step_ai(ctx: &mut Ctx) -> Result<Value, String> {
    let c = ctx.app.c()?;
    if !ai_ready(c) {
        return Ok(json!({"calls": 0, "note": "AI is not set up for this client (S4); the residue stays in Suspense"}));
    }
    // Residue: rows still in Suspense after the Evaluator, leaving out rows where agents disagree (a person decides those).
    let residue: Vec<i64> = qj(c, &format!("SELECT id FROM bank WHERE ledger='Suspense' AND {OPEN} AND basis NOT IN ('User','User split') AND COALESCE(flag,'') NOT LIKE '%Agents disagree%'"), &[])?.iter().map(|r| i(r, "id")).collect();
    if residue.is_empty() {
        return Ok(json!({"calls": 0, "note": "No residue: no open Suspense row is left for AI"}));
    }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let used: i64 = c.query_row("SELECT COUNT(*) FROM ai_log WHERE ts LIKE ?1||'%'", [&today], |x| x.get(0)).map_err(es)?;
    let (per_batch, per_day) = (cap(c, "ai_cap_batch", 25), cap(c, "ai_cap_day", 200));
    let allowed = per_batch.min((per_day - used).max(0)) as usize;
    let send: Vec<i64> = residue.iter().take(allowed).copied().collect();
    let before: i64 = c.query_row("SELECT COUNT(*) FROM ai_log", [], |x| x.get(0)).map_err(es)?;
    // ai::suggest takes 50 rows a call
    let mut results = vec![];
    for part in send.chunks(50) {
        results.extend(crate::ai::suggest(ctx.app, part)?["results"].as_array().cloned().unwrap_or_default());
    }
    let after: i64 = c.query_row("SELECT COUNT(*) FROM ai_log", [], |x| x.get(0)).map_err(es)?;
    ctx.ai_calls += after - before;
    let left = residue.len() - send.len();
    if left > 0 {
        ctx.stop = Some(format!("AI budget reached ({} per run, {} per day, {} used today): {left} row(s) left in Suspense", per_batch, per_day, used + ctx.ai_calls));
    }
    let suggested = results.iter().filter(|x| s(x, "outcome").starts_with("suggested")).count();
    Ok(json!({"calls": after - before, "suggested": suggested, "residue": residue.len(), "left": left}))
}

fn step_learn(ctx: &mut Ctx) -> Result<Value, String> {
    let c = ctx.app.c()?;
    let proposals = crate::mine_proposals(c)?;
    let (shared, promoted) = if db::meta_get(c, "firm_learning") == "off" { (0, 0) } else { (firm::harvest(c, &ctx.app.file)?, firm::promote(ctx.app)?) };
    Ok(json!({"proposals": proposals, "patterns_shared": shared, "global_proposals": promoted}))
}

fn step_gate(ctx: &mut Ctx) -> Result<Value, String> {
    let c = ctx.app.c()?;
    let n = |q: &str| -> i64 { c.query_row(q, [], |x| x.get(0)).unwrap_or(0) };
    let to_confirm = n(&format!("SELECT COUNT(*) FROM bank WHERE {OPEN} AND {CONFIRM_SQL}"));
    let disagree = n(&format!("SELECT COUNT(*) FROM bank WHERE {OPEN} AND flag LIKE '%Agents disagree%'"));
    let suspense = n(&format!("SELECT COUNT(*) FROM bank WHERE {OPEN} AND ledger='Suspense'"));
    let open_props = n("SELECT COUNT(*) FROM proposal WHERE status='open'");
    Ok(json!({"to_confirm": to_confirm, "disagree": disagree, "suspense": suspense, "open_proposals": open_props, "message": format!("Waiting for a person: confirm {to_confirm} row(s) in B1, decide {disagree} disagreement(s) (Flags tab), {open_props} proposal(s) in L2. Nothing was posted.")}))
}

// ------------------------------------------------------------------ L6 screen data

pub fn overview(app: &App) -> Result<Value, String> {
    let c = app.c()?;
    let runs = qj(c, "SELECT id, chain, trigger, actor, started, ended, ai_calls, outcome, ms, summary FROM chain_run ORDER BY id DESC LIMIT 20", &[])?;
    let tr = trust(c);
    let mut agents: Vec<Value> = tr.iter().map(|(k, v)| json!({"agent": k, "trust": (v.0 * 100.0).round() as i64, "kept": v.1, "decisions": v.2})).collect();
    agents.sort_by_key(|a| s(a, "agent"));
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let used: i64 = c.query_row("SELECT COUNT(*) FROM ai_log WHERE ts LIKE ?1||'%'", [&today], |x| x.get(0)).map_err(es)?;
    let firm_patterns = firm::open().ok().and_then(|f| f.query_row("SELECT COUNT(*), COUNT(DISTINCT client) FROM gseen", [], |x| Ok((x.get::<_, i64>(0)?, x.get::<_, i64>(1)?))).ok()).unwrap_or((0, 0));
    Ok(json!({
        "chains": CHAINS.iter().map(|(id, t, trig)| json!({"id": id, "title": t, "trigger": trig, "on": is_on(c, id), "agents": plan(id).unwrap_or_default().iter().map(|a| json!({"name": a.name, "job": a.job})).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "ai_ready": ai_ready(c), "ai_cap_batch": cap(c, "ai_cap_batch", 25), "ai_cap_day": cap(c, "ai_cap_day", 200), "ai_used_today": used,
        "firm_learning": db::meta_get(c, "firm_learning") != "off", "firm_patterns": firm_patterns.0, "firm_clients": firm_patterns.1,
        "runs": runs, "agents": agents
    }))
}

pub fn run_detail(c: &Connection, id: i64) -> Result<Value, String> {
    let mut r = qj(c, "SELECT * FROM chain_run WHERE id=?1", &[&id])?.pop().ok_or("No such run")?;
    r["steps"] = serde_json::from_str(&s(&r, "steps")).unwrap_or(json!([]));
    r["votes"] = json!(qj(c, "SELECT v.bank_id, v.agent, v.ledger, v.conf, v.basis, b.narr FROM chain_vote v JOIN bank b ON b.id=v.bank_id WHERE v.run_id=?1 ORDER BY v.bank_id LIMIT 300", &[&id])?);
    Ok(r)
}

pub fn settings(app: &App, b: &Value) -> Result<Value, String> {
    let c = app.c()?;
    let mut changed = vec![];
    for (k, v) in b.as_object().ok_or("Expected an object")? {
        let val = match v {
            Value::String(x) => x.trim().to_string(),
            Value::Bool(x) => if *x { "on".into() } else { "off".into() },
            other => other.to_string(),
        };
        match k.as_str() {
            k if k.starts_with("chain_") && CHAINS.iter().any(|x| format!("chain_{}", x.0.to_lowercase()) == k) => {
                if val != "on" && val != "off" {
                    return Err(format!("{k} must be on or off"));
                }
            }
            "firm_learning" => {
                if val != "on" && val != "off" {
                    return Err("firm_learning must be on or off".into());
                }
            }
            "ai_cap_batch" | "ai_cap_day" => {
                let n: i64 = val.parse().map_err(|_| format!("{k} must be a whole number"))?;
                if !(0..=5000).contains(&n) {
                    return Err(format!("{k} must be from 0 to 5000"));
                }
            }
            _ => return Err(format!("{k} cannot be set here")),
        }
        db::meta_set(c, k, &val).map_err(es)?;
        changed.push(format!("{k}={val}"));
    }
    app.audit("chain.settings", &changed.join(", "))?;
    overview(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_normalise() {
        assert_eq!(norm_name("M/s. Kokraan Mekraan Traders Pvt. Ltd."), norm_name("KOKRAAN MEKRAAN TRADERS PRIVATE LIMITED"));
        assert_eq!(norm_name("Angu Mark & Co"), norm_name("ANGU MARK AND COMPANY"));
        assert_ne!(norm_name("Angu Mark Co"), norm_name("Angu Marks Co"));
        let base = norm_name("ABC PRIVATE LIMITED");
        for v in ["ABC P Ltd", "ABC Pvt LTD", "ABC P Limited", "ABC (P) Ltd.", "ABC Pvt. Ltd.", "M/s ABC Private Ltd", "ABC P. LTD", "ABC PVT.LTD.", "abc pvt limited", "ABC Pvt Limited"] {
            assert_eq!(norm_name(v), base, "{v}");
        }
        assert_ne!(norm_name("ABC LTD"), base, "a public company is a different name");
        assert_ne!(norm_name("ABC P"), norm_name("ABC PVT"), "P alone is not PRIVATE");
    }
    #[test]
    fn agents_and_gate() {
        assert_eq!(agent_of("Similar 84% +Firm"), "Similarity");
        assert_eq!(agent_of("Firm 75%"), "Firm");
        assert!(needs_confirm("Firm 75%") && needs_confirm("AI 80%") && needs_confirm("Similar 61%"));
        assert!(!needs_confirm("Rule 3") && !needs_confirm("User"));
        assert!(plan("C1").unwrap().last().unwrap().name == "Gate", "every chain ends at the person gate");
    }
    #[test]
    fn books_names_one_target() {
        let l = |v: &[&str]| v.iter().map(|x| (x.to_string(), String::new())).collect::<Vec<_>>();
        let m = books_by_norm(&l(&["ABC Pvt Ltd", "Rent", "The"]));
        assert_eq!(m.get(&norm_name("ABC Private Limited")).map(String::as_str), Some("ABC Pvt Ltd"));
        assert!(!m.contains_key(""), "a name that normalises to nothing is no target");
        let m = books_by_norm(&l(&["ABC Pvt Ltd", "ABC Private Limited", "Rent"]));
        assert!(!m.contains_key(&norm_name("ABC P Ltd")), "two books ledgers, one name: no rename");
        assert!(m.contains_key("RENT"));
    }
    #[test]
    fn disagreement_note_cleared_whole() {
        assert_eq!(clear_disagree("Agents disagree: Similarity says Rent; Firm+Library says Bank Charges"), "");
        assert_eq!(clear_disagree("Seen in an earlier import; Agents disagree: Similarity says Rent; Firm says Salary"), "Seen in an earlier import");
        assert_eq!(clear_disagree("Agents disagree: AI says Rent; Firm says Salary; Round amount"), "Round amount");
    }
}
