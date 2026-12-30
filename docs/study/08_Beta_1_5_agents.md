# Study 8 · Beta 1.5: orchestrator, agents, GSTIN names and client erasure

This part covers the modules added in Beta 1.5: `chain.rs` (the orchestrator and the agents of chain C1), `gstin.rs` (party names for GSTINs), `erase.rs` (DPDP erasure) and the cross-client part of `firm.rs`. The design note is `docs/13_Beta_1_5_Orchestrator.md`. Read Part 4 first for the learning loop and Part 3 for the portal and the AI worker.

A chain is a fixed list of agents. The orchestrator runs them in order. Each agent adds votes. The Evaluator weighs the votes. The Gate stops for a person. Nothing is posted by a chain.

## prototype/src/chain.rs
**What it does:** The orchestrator is plain code, not an AI model. It runs the agents of one chain in a fixed order, cheapest first. Agents do not call each other. Each agent writes its answers (votes) to the table `chain_vote`. The Evaluator reads the votes. Every chain ends at the Gate, where a person decides. A chain never posts.

**Function map:**

| Function / item | Purpose (one line) |
|---|---|
| `needs_confirm`, `CONFIRM_SQL` | Which bases (AI, Similar, Firm) need a person before posting |
| `plan` | The nine agents of chain C1, in order |
| `run` | The runner: one `chain_run` row, one step per agent, one audit entry |
| `agent_of`, `trust` | Which agent gave a basis; trust learned from what people kept |
| `step_memory` to `step_library` | The agents that vote: Memory, Audit, Similarity, Firm, Library |
| `audit_names` | The Audit agent: no ledger is created twice |
| `step_evaluate` | Weighs the votes and sets or flags each row |
| `step_ai` | The AI agent: Suspense residue only, inside the budget |
| `step_learn`, `step_gate` | Proposals and firm sharing; the stop for a person |
| `overview`, `run_detail`, `settings` | Data and switches for screen L6 |


### chain.rs: plan (lines 43–58)

**Purpose:** `// the agents of chain C1, in the order they run`

**Flow:**
```text
chain id ──► match "C1" ──► list of 9 agents ──► (unknown id: None)
```

**Code (verbatim, lines 43–58 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `match chain` — chooses the list by chain name. `Some(vec![...])` wraps the list in an `Option`.
2. `Agent { name, job, f: step_memory }` — each agent has a name, a one-line job and a function pointer `f`. The type of `f` is `StepFn`.
3. The order is the cost order: Memory, Audit, Similarity, Firm, Library, then the Evaluator, then AI, then Learner, then Gate.
4. `_ => None` — an unknown chain gives no plan. `run` turns this into the error "No chain".

**To change it safely:**
- The unit test `agents_and_gate` checks that the last agent of every chain is `Gate`.
- Add chains C2 to C9 here. `run` needs no change.

### chain.rs: run (lines 68–111)

**Purpose:** `// run one chain, record every step, never post`

**Flow:**
```text
run(chain, trigger) ──► [event and switch off?] ──yes──► skipped
       │no
       ▼
insert chain_run ──► for each agent: call f ──► steps
       │ (error: stop)   (ctx.stop set: skip rest, but the Gate still runs)
       ▼
update chain_run ──► audit "chain.run" ──► reply
```

**Code (verbatim, lines 68–111 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `trigger != "manual" && !is_on(...)` — a person pressing Run chain always runs. An event such as an import runs only when the switch is on.
2. `INSERT INTO chain_run ... 'running'` — the run gets its row first, so a crash still leaves a record. `DELETE FROM chain_vote WHERE run_id <= ?1 - 20` keeps the votes of the last 20 runs only, the runs L6 lists, so the table does not grow without end.
3. `Ctx { app, run, ai_calls, stop }` — shared state for the agents. `stop` holds the reason when the budget ends the run.
4. `for a in &agents` — if `ctx.stop` is set, the agent is listed as skipped with the reason, except the Gate: `.filter(|_| a.name != "Gate")` lets it run, so even a stopped chain ends at the person gate and the summary has true counts. Otherwise `(a.f)(&mut ctx)` runs it.
5. `Err(e) => ... break` — an agent error ends the run. The outcome reads "failed at <agent>".
6. `outcome = format!("stopped: {why}")` — a budget stop is not a failure. The outcome says so.
7. `UPDATE chain_run SET ... steps` — the steps are stored as JSON. `run_detail` reads them back.
8. `app.audit("chain.run", ...)` — one entry in the audit chain for each run.

**To change it safely:**
- Test: `run_v6` in `api_test.py` checks nine steps, the Gate last, no posting rows added, and the audit entry.
- The import hook in `main.rs` calls `chain::run(app, "C1", "import")`.

### chain.rs: trust (lines 129–151)

**Purpose:** `// trust per agent, learned from what people kept`

**Flow:**
```text
correction rows ──► per agent: kept / decisions
       ▼
trust = (kept + 3.2) / (decisions + 4)
```

**Code (verbatim, lines 129–151 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `FROM correction WHERE from_basis<>''` — each time a person confirmed or changed an answer, the correction table holds the basis it came from.
2. `agent_of(...)` — turns a basis such as "Firm 75%" into an agent name. A row that came from Suspense is skipped.
3. `e.1 += 1` — counts the decision. `e.0 += 1` counts it as kept when the ledger did not change.
4. `(k + 3.2) / (n + 4.0)` — a prior of 80 per cent worth four decisions. An agent with no decisions has trust 0.8. The screen shows 80.

**To change it safely:**
- Test: `run_v6` checks that an agent with no decisions shows trust 80.
- Trust weighs the votes in `step_evaluate`. A change here changes which rows are set.

### chain.rs: audit_names (lines 223–285)

**Purpose:** `// make sure a ledger already in the books is not created twice`

**Flow:**
```text
names on open rows and documents
       ▼
[exact name in books?] ──yes──► leave
       │no
       ▼
same normalised name? ──► or books ledger with this GSTIN? ──► or GSTIN name in books? ──► or name used for this GSTIN?
       │found                                   │apply
       ▼                                        ▼
list it ───────────────────────────────► change rows, save alias, audit
```

**Code (verbatim, lines 223–285 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `coa::books_list(c)` — the ledgers in the client's books (Tally or Zoho).
2. `books_by_norm(&list)` — maps `norm_name` of each ledger to its real name. `norm_name` makes "M/s", "Pvt.", "Private" and "Ltd." one spelling. When two books ledgers share one normalised name (or a name normalises to nothing), that name is left out: there is no safe target, so nothing is renamed to it.
3. `names = qj(...UNION...)` — ledger names on open bank rows, and party names on open documents.
4. `exact.contains(...)` — a name that is already a ledger is left alone.
5. `hit` — first the normalised name. Then a books ledger that holds the same GSTIN (`books_gst`, from `masters::books_gstins`). Then the legal and trade name stored for the GSTIN. Then another document with the same GSTIN whose name is a ledger.
6. `if apply` — only then are bank rows and documents changed, matched without regard to case (`UPPER(ledger)=UPPER(?2)`), and only open ones. The alias goes to `ledger_alias` and one `audit.alias` entry is written.
7. The return value also counts repeat rows, repeat documents and GSTINs that are not active.

**To change it safely:**
- Test: `run_v6` imports the books list with one name, a purchase with a spelling variant, and checks the change and the masters plan.
- `step_audit` calls this with `apply` true. The route `/api/audit/names` can call it with false to preview.

### chain.rs: step_similar (lines 322–341)

**Purpose:** `// vote for rows like ones a person or rule already classified`

**Flow:**
```text
known rows (User, Rule, Memory, Global) ──► tokens
Suspense row ──► tokens ──► best overlap (same direction)
       │ 60% or more
       ▼
vote Similarity, confidence 0.70 to 0.95
```

**Code (verbatim, lines 322–341 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `known` — rows already classified by a person, a rule, memory or a global rule, as sets of words.
2. `bankx::jaccard` — shared words divided by all words. 1.0 means the same words.
3. `best.filter(|b| b.0 >= 0.6)` — below 60 per cent there is no vote.
4. `0.7 + 0.25 * (score - 0.6) / 0.4` — 60 per cent maps to 0.70, which passes the Evaluator gate at trust 0.8. 100 per cent maps to 0.95.
5. `vote(...)` — writes one row to `chain_vote`. The row is not changed here.

**To change it safely:**
- Test: `run_v6` makes a row with 75 per cent shared words and checks it is set as Similar and blocked from posting.

### chain.rs: step_firm (lines 343–364)

**Purpose:** `// vote with what other clients' people decided for the same counterparty`

**Flow:**
```text
[firm_learning off?] ──yes──► 0 votes
       │no
Suspense row ──► memory key + direction ──► firm::firm_vote
       │ two or more other clients agree
       ▼
vote Firm (confidence 0.55 + 0.1 per client, at most 0.9)
```

**Code (verbatim, lines 343–364 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `db::meta_get(c, "firm_learning") == "off"` — each client can switch sharing off in L6.
2. `firm::client_tag(&ctx.app.file)` — a hash of the file name. The vote ignores this client's own entries.
3. `classify::memory_key(...)` — the counterparty key, the same one the memory learner uses.
4. `firm_vote(&f, &k, dir, &tag)` — returns the ledger, voucher type, clients agreeing and clients with the key, or `None`.
5. `agree.min(4)` — more than four clients add no more confidence.

**To change it safely:**
- Test: `run_v6` checks a Firm basis in a third client, and no vote when sharing is off.

### chain.rs: step_evaluate (lines 379–433)

**Purpose:** `// weigh the votes; set a row only when agents agree`

**Flow:**
```text
votes of this run ──► group by row ──► group by ledger
       │ more than one ledger
       ▼ flag "Agents disagree"
one ledger ──► score = 1 − Π(1 − trust × confidence)
       │ 0.55 or more
       ▼
set ledger, basis "Similar 78%" or "Firm 60%"
```

**Code (verbatim, lines 379–433 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `by_row` — the votes sorted by row, because the query has `ORDER BY bank_id`.
2. `strong` — votes of agents other than Library. A Library vote that names another ledger is dropped when a stronger agent voted. It cannot start a disagreement.
3. `groups` — votes grouped by ledger name. Case is ignored.
4. `groups.len() > 1` — a disagreement. The row gets a flag that names each agent and its ledger. A person decides it at the Gate.
5. `score` — two agents that agree score higher than one. A trust of 0.8 and a confidence of 0.75 give 0.6.
6. `score < 0.55` — too weak. The row stays in Suspense and is counted as `weak`.
7. `lead` and `more` — build the basis text. "Similar 84% +Firm" means Similarity led and Firm agreed.
8. `AND ledger='Suspense'` in the UPDATE — a row a person set meanwhile is never overwritten.
9. `match pct` — counts the rows by band for the L6 screen.

**To change it safely:**
- A row with a basis that starts with Similar, Firm or AI cannot be posted until a person confirms it. `main.rs` checks this with `chain::needs_confirm`.
- Test: `run_v6` checks that a set row is marked and blocked until confirmed.

### chain.rs: step_ai (lines 441–470)

**Purpose:** `// ask the AI only about the residue, inside the budget`

**Flow:**
```text
[AI set up?] ──no──► note, 0 calls
       │yes
residue = Suspense rows, not User, not in disagreement
       ▼
allowed = min(per run, per day − used today)
       ▼
ai::suggest(first `allowed` rows, 50 a call) ──► count new ai_log rows
       │ rows left?
       ▼ ctx.stop = "AI budget reached"
```

**Code (verbatim, lines 441–470 of `prototype/src/chain.rs`):**
```rust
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
```

**How it works, part by part:**
1. `ai_ready(c)` — the mode is not off, a model is named, and a key is stored (or the mode is local).
2. `residue` — rows still in Suspense after the Evaluator. Rows where agents disagree are left to a person.
3. `per_batch`, `per_day` — set in L6 (`ai_cap_batch`, `ai_cap_day`). The defaults are 25 and 200.
4. `allowed` — the smaller of the run limit and what is left of the day. `.max(0)` stops a negative number when the day is over budget.
5. `send.chunks(50)` — `ai::suggest` takes at most 50 rows a call, so a larger run budget is sent in parts of 50. `ai_log` count before and after — the number of calls is what the log gained, not the number of rows.
6. `ctx.stop = Some(...)` — rows left over stop the run with the reason. The outcome starts "stopped: AI budget reached".
7. The AI answers are checked and masked inside `ai::suggest` (Part 3). They come back with basis "AI" and need a person.

**To change it safely:**
- Test: `run_v6` sets the budget to 1 and checks one call in the app and one request at the stand-in (`/stats` of `fakeservices.py`).

## prototype/src/gstin.rs
**What it does:** The GSTR-1 JSON gives the buyer's GSTIN but not the name. This module finds the name with the cheapest source first: the GSTIN itself, the firm name table, this client's own records, then the portal. A public search needs no login, but the operator types every captcha. VoucherFlow never reads or solves a captcha. The public search has its own switch in S1, off by default.

**Function map:**

| Function / item | Purpose (one line) |
|---|---|
| `cfg` | Search addresses: built-in defaults, changed by `gstin_search.json` in the data folder |
| `check` | Offline check of length, check digit, state and holder type |
| `from_portal`, `cached`, `party_name`, `save` | Read an answer; read and write the firm table; fill documents |
| `fill` | Offline pass: names from the firm table and own records; the queue of the rest |
| `table` | Data for the S1 table |
| `captcha`, `answer` | Public search in two steps |
| `collect` | Read name files left by a signed-in session |
| `LABELS`, `parse_pasted`, `paste` | Read a search result that the operator pasted, and store it |


### gstin.rs: check (lines 47–75)

**Purpose:** `// what the GSTIN itself tells, with no network call`

**Flow:**
```text
text ──► 15 characters? ──► check digit ok? ──► state code 01–38, 97, 99?
       ▼
PAN letters ──► holder type (Company, Firm or LLP, ...)
```

**Code (verbatim, lines 47–75 of `prototype/src/gstin.rs`):**
```rust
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
```

**How it works, part by part:**
1. `g.len() != 15` — a GSTIN has 15 characters. `Err(...)` is the error text for the screen.
2. `parse::gstin_ok(&g)` — the check digit. A wrong digit is refused before any search.
3. `g[..2].parse()` — the first two characters are the state code.
4. `pan.as_bytes()[3]` — the fourth letter of the PAN gives the holder type. For example `C` is a company.
5. `json!({...})` — builds the JSON reply.

**To change it safely:**
- Unit test `offline_check` uses the fictional GSTIN 33AAACM1234K1ZU and its wrong-digit twin.

### gstin.rs: fill (lines 121–166)

**Purpose:** `// name documents from the firm table and own records; list the rest`

**Flow:**
```text
documents with a GSTIN and no party
       ▼
bad GSTIN? ──► list as bad
books ledger with this GSTIN? ──► name them (from_books)
in firm table? ──► name them
same GSTIN named elsewhere in this client? ──► name them
else ──► queue
```

**Code (verbatim, lines 121–166 of `prototype/src/gstin.rs`):**
```rust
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
```

**How it works, part by part:**
1. `open` — one row per GSTIN that has unnamed documents, largest value first.
2. `check(&g)` — a GSTIN that fails the offline check is listed as bad and never searched.
3. `books.get(&g)` — a ledger in the client's books with this GSTIN comes first. Its exact name is used, so no second ledger is made. `from_books` counts these documents, and the reply returns the count.
   `cached(&g)` — the firm name table is shared by all clients. A GSTIN is fetched once for the whole firm.
4. `own` — another document of this client with the same GSTIN and a name.
5. `queue` — the GSTINs that still need the portal. S1 shows them.
6. `inactive` — names whose status is not Active. Input tax credit on them is at risk.

**To change it safely:**
- Test: `run_v6` imports a GSTR-1 in a second client and checks the name arrives with no portal search.

### gstin.rs: captcha (lines 204–221)

**Purpose:** `// step 1 of a public search: fetch the portal's captcha image`

**Flow:**
```text
[public search on?] ──no──► error
       │yes
check GSTIN ──► GET captcha URL ──► keep GSTIN + cookie in PEND
       ▼
reply: image as data URL
```

**Code (verbatim, lines 204–221 of `prototype/src/gstin.rs`):**
```rust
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
```

**How it works, part by part:**
1. `public_allowed(app)?` — refuses while the switch in S1 is off.
2. `cfg(&app.dir)` — the address. A test points it at a stand-in on 127.0.0.1. `rnd` is added with `?`, or with `&` when the address already has a `?`. `crate::ai::agent(30)` is the same HTTP client the AI corner uses, with a 30-second limit.
3. `crate::ai::url_ok(&url)?` — only https, or http to 127.0.0.1.
4. `all("set-cookie")` — the portal ties the captcha to a cookie. VoucherFlow keeps the cookie with the GSTIN.
5. `PEND` — one pending captcha at a time. A new request replaces it.
6. `b64(&buf)` — the image goes to the screen as text. The operator reads it and types the letters.

**To change it safely:**
- Test: `run_v6` checks the refusal while off, and the image after the switch is on.

### gstin.rs: answer (lines 223–258)

**Purpose:** `// step 2: send the typed captcha, store the name`

**Flow:**
```text
typed text ──► PEND for this GSTIN? ──► POST search with cookie
       │ name in answer
       ▼
from_portal ──► save (firm table + documents) ──► reply
       │ none
       ▼ audit "not found" ──► error
```

**Code (verbatim, lines 223–258 of `prototype/src/gstin.rs`):**
```rust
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
```

**How it works, part by part:**
1. `typed.trim().is_empty()` — checked first, so an empty answer does not use up the captcha on screen.
2. `match p.as_ref()` — no captcha: error. A captcha for another GSTIN: error, and that captcha stays on hand. Otherwise `p.take()` uses it once; a wrong captcha needs a new image.
3. `rq.set("Cookie", &cookie)` — sends the cookie the captcha came with.
4. `Err(ureq::Error::Status(code, r))` — a portal error with a body is read as JSON, so the message "Invalid Captcha" reaches the operator.
5. `from_portal(&v)` — returns `None` when the answer has no name.
6. `save(app, &rec, "portal public search")` — writes the firm table and names this client's documents.

**To change it safely:**
- Test: `run_v6` checks a wrong captcha fails, an empty answer keeps the captcha, the right one fills the document, and the stand-in saw two searches.

### gstin.rs: collect (lines 260–283)

**Purpose:** `// read name files left by a signed-in portal session`

**Flow:**
```text
portal inbox ──► files gstin_names_*.json ──► each record: save
       ▼
move file to done/
```

**Code (verbatim, lines 260–283 of `prototype/src/gstin.rs`):**
```rust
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
```

**How it works, part by part:**
1. `crate::portal::inbox_dir(app)` — the folder `portal_inbox/<client>` under the data folder.
2. `starts_with("gstin_names_")` — other files are returns. `portal.rs` skips these names.
3. `from_portal(v)` — the signed-in answer has the same field names as the public one.
4. `std::fs::rename(&p, done.join(&n))` — each file is read once.

**To change it safely:**
- Test: `run_v6` writes a file, collects it, and checks the file is in `done/`.

## GSTIN from the books and the paste helper

The client's own Tally ledgers can name a GSTIN with no search. When they cannot, the operator searches on a web page and pastes the result. VoucherFlow does not visit that page. It only reads the pasted text. The examples use fictional names.

### tally.rs: ledger_gstin (lines 458–464)

**Purpose:** `// read the GSTIN from one ledger's XML`

**Flow:**
```text
ledger XML ──► PARTYGSTIN, GSTREGISTRATIONNUMBER or GSTIN tags
       ▼
first value with a good check digit ──► upper case (or empty)
```

**Code (verbatim, lines 458–464 of `prototype/src/tally.rs`):**
```rust
/// The GSTIN inside one ledger's XML. TallyPrime keeps it in PARTYGSTIN, in GSTREGISTRATIONNUMBER (older
/// releases), or in LEDGSTREGDETAILS.LIST/GSTIN (release 3 and later). Only a GSTIN with a good check digit counts.
pub fn ledger_gstin(xml: &str) -> String {
    let re = Regex::new(r"<(?:PARTYGSTIN|GSTREGISTRATIONNUMBER|GSTIN)[^>]*>\s*([0-9A-Za-z]{15})\s*</").unwrap();
    let found = re.captures_iter(xml).map(|c| c[1].to_uppercase()).find(|g| crate::parse::gstin_ok(g));
    found.unwrap_or_default()
}
```

**How it works, part by part:**
1. `(?:PARTYGSTIN|GSTREGISTRATIONNUMBER|GSTIN)` — any one of three tag names. `(?:...)` groups without capturing.
2. `\s*([0-9A-Za-z]{15})\s*</` — captures 15 letters or digits, with optional spaces, before a closing tag.
3. `.find(|g| crate::parse::gstin_ok(g))` — takes the first value that passes the check digit.
4. `unwrap_or_default()` — gives an empty text when nothing passes.

**To change it safely:**
- `ledgers` and `masters::parse_masters_xml` both call it. The test `reads_tally_export` covers it.

### masters.rs: books_gstins (lines 246–265)

**Purpose:** `// map each GSTIN in the books to its ledger name`

**Flow:**
```text
meta "tally_ledgers" ──► names + gstins side by side
       ▼
skip bad length or empty name
       ▼
same GSTIN on two ledgers? ──► leave it out
```

**Code (verbatim, lines 246–265 of `prototype/src/masters.rs`):**
```rust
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
```

**How it works, part by part:**
1. `db::meta_get(c, "tally_ledgers")` — the cached ledger list. Bad or missing JSON gives an empty object.
2. `names.iter().zip(gst.iter())` — walks the two lists together, pair by pair.
3. `g.len() != 15 || n.is_empty()` — skips a ledger without a GSTIN or a name.
4. `m.insert(...).is_some_and(...)` — `insert` returns the old name. A different old name puts the GSTIN in `twice`.
5. `m.retain(...)` — removes the doubtful GSTINs. VoucherFlow does not guess between two ledgers.

**To change it safely:**
- `gstin::fill`, `gstin::table` and `chain::audit_names` use this map.
- An old cache has no `gstins` list. Then the map is empty until the ledger list is fetched again.

### gstin.rs: LABELS and parse_pasted (lines 285–336)

**Purpose:** `// read a pasted search result into a record`

**Flow:**
```text
pasted text ──► GSTIN of another firm only? ──yes──► refuse
       │no
       ▼
for each field: line starts with a label ──► value on same line or next line
       ▼
legal name found? ──no──► refuse ──yes──► record
```

**Code (verbatim, lines 285–336 of `prototype/src/gstin.rs`):**
```rust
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
```

**How it works, part by part:**
1. `LABELS` — for each field, the words that different pages use. `&[(&str, &[&str])]` is a fixed list of pairs.
2. `check(gstin)?` — the GSTIN asked for must pass the offline check.
3. `any.find_iter(&up)` — finds all GSTINs in the text. If the asked one is absent and another is present, the paste is refused.
4. `text.lines().map(str::trim).filter(...)` — the non-empty lines.
5. `'found: for` — a labelled loop. `break 'found` leaves it from the inner loop, so each field stops at its first label.
6. `trim_start_matches([':', '-', ...])` — removes the separator after the label.
7. `lines.get(k + 1)` — when the label stands alone, the value is the next line.
8. `is_label` — a next line that is itself a label means the field is empty.
9. No legal name — the paste is refused with a message that tells the operator what to copy.

**To change it safely:**
- The unit test `pasted_results` covers both layouts, a wrong GSTIN and useless text.
- A new page wording needs a new entry in `LABELS`.

### gstin.rs: paste (lines 338–344)

**Purpose:** `// store a pasted result with its source`

**Flow:**
```text
gstin + text ──► parse_pasted ──► source label ──► save ──► reply
```

**Code (verbatim, lines 338–344 of `prototype/src/gstin.rs`):**
```rust
/// Stores a pasted result, the same as a portal answer, with its source.
pub fn paste(app: &App, gstin: &str, text: &str, source: &str) -> Result<Value, String> {
    let rec = parse_pasted(gstin, text)?;
    let src = if source.trim().is_empty() { "pasted search result".to_string() } else { format!("pasted from {}", source.trim().chars().take(40).collect::<String>()) };
    let n = save(app, &rec, &src)?;
    Ok(json!({"record": rec, "named": n}))
}
```

**How it works, part by part:**
1. `parse_pasted(gstin, text)?` — a bad paste returns the error to the screen.
2. `source.trim().chars().take(40)` — keeps at most 40 characters of the source name.
3. `save(app, &rec, &src)?` — the same store as a portal answer: the firm name table and this client's documents.
4. The reply holds the record and the number of documents named.

**To change it safely:**
- The route `/api/gstin/paste` in `main.rs` calls it.
- `run_v6` in `prototype/tests/api_test.py` covers the books ledger and the paste helper.

## prototype/src/erase.rs
**What it does:** The DPDP Act, 2023 asks a Data Fiduciary to erase personal data when the purpose is over, unless a law needs it kept. Books of account may have to be kept for years. So the operator must type the client's name and confirm that no retention period applies. Erasure removes the workspace and its folders from this PC. One line stays in the firm log, with a hash of the file name and the counts. Backups held elsewhere are not reached.


### erase.rs: preview (lines 48–68)

**Purpose:** `// show what erasure would remove and what retention facts exist`

**Flow:**
```text
file name ──► valid .vfw? ──► open workspace ──► name, FY, sign-offs, posted vouchers
       ▼
list paths ──► count firm patterns ──► reply with a retention note
```

**Code (verbatim, lines 48–68 of `prototype/src/erase.rs`):**
```rust
/// What erasure would remove, and what the workspace says about retention (signed-off periods, posted vouchers).
pub fn preview(app: &App, file: &str) -> Result<Value, String> {
    if !valid_file(file) {
        return Err("Not a workspace file name".into());
    }
    let ws = app.ws_path(file);
    if !ws.exists() {
        return Err(format!("{file} is not at {}", ws.display()));
    }
    let c = db::open(&ws).map_err(es)?;
    let name = db::meta_get(&c, "client_name");
    let fy = db::meta_get(&c, "fy");
    let n = |q: &str| -> i64 { c.query_row(q, [], |x| x.get(0)).unwrap_or(0) };
    let signed = crate::qj(&c, "SELECT ts, preparer, reviewer, period_to, locked FROM signoff ORDER BY id", &[]).unwrap_or_default();
    let posted = n("SELECT COUNT(*) FROM posting WHERE status IN ('posted','confirmed_posted')");
    drop(c);
    let list: Vec<Value> = paths(app, file).iter().map(|p| json!({"path": p.display().to_string(), "bytes": size(p), "folder": p.is_dir()})).collect();
    let fp = firm::open().ok().and_then(|f| f.query_row("SELECT COUNT(*) FROM gseen WHERE client=?1", [firm::client_tag(file)], |x| x.get::<_, i64>(0)).ok()).unwrap_or(0);
    Ok(json!({"file": file, "name": name, "fy": fy, "paths": list, "firm_patterns": fp, "signoffs": signed, "posted_vouchers": posted,
        "retention_note": "Books of account and working papers may have to be kept for a period set by law (for example eight years under the Companies Act, 2013 s.128(5)). Erase only when no such period applies, or after it ends. Make a backup elsewhere first if the firm must keep one."}))
}
```

**How it works, part by part:**
1. `valid_file(file)` — a file name only, never a path or a drive (`/`, `\\`, `:`). The stem must not be empty or start with a dot, and must end in one `.vfw`: ".vfw" or "..vfw" would point at the whole outbox of every client, and "a.vfw.vfw" at client "a".
2. `db::open(&ws)` — opens the encrypted workspace to read the name and the sign-offs.
3. `paths(app, file)` — the workspace, its `-wal` and `-shm` files, and the folders outbox, inbox, portal_inbox and backups of this client.
4. `firm_patterns` — rows in `gseen` that this client gave to the firm store.
5. `retention_note` — text for the operator.

**To change it safely:**
- Test: `run_v6` checks that the preview lists the workspace path.

### erase.rs: erase (lines 70–108)

**Purpose:** `// erase the client after two confirmations`

**Flow:**
```text
preview ──► typed name equals client name? ──no──► error
       │yes
retention_ok true? ──no──► error
       │yes
close if open ──► delete paths ──► client_folders.json ──► firm::erase_client ──► firm log line
       ▼
certificate
```

**Code (verbatim, lines 70–108 of `prototype/src/erase.rs`):**
```rust
/// Erases the client. The operator must type the client's name (or the file name) and confirm retention.
pub fn erase(app: &mut App, b: &Value) -> Result<Value, String> {
    let file = crate::s(b, "file");
    let p = preview(app, &file)?;
    let name = crate::s(&p, "name");
    let typed = crate::s(b, "confirm");
    if typed.trim().is_empty() || !(typed.trim().eq_ignore_ascii_case(name.trim()) || typed.trim() == file) {
        return Err("Type the client's name exactly as shown to confirm erasure".into());
    }
    if !b.get("retention_ok").and_then(|x| x.as_bool()).unwrap_or(false) {
        return Err("Confirm that no retention period under law still applies to this client's records".into());
    }
    if app.file == file {
        app.conn = None;
        app.file.clear();
    }
    let mut removed = 0;
    let mut bytes = 0u64;
    for p in paths(app, &file) {
        bytes += size(&p);
        let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        r.map_err(|e| format!("Could not remove {}: {e}. Close any program that has it open, then try again.", p.display()))?;
        removed += 1;
    }
    let mut f = app.client_folders();
    if f.remove(&file).is_some() {
        std::fs::write(app.dir.join("client_folders.json"), serde_json::to_string_pretty(&f).map_err(es)?).map_err(es)?;
    }
    let last = app.dir.join("last_client");
    if std::fs::read_to_string(&last).map(|t| t.trim() == file).unwrap_or(false) {
        std::fs::remove_file(&last).ok();
    }
    let patterns = firm::erase_client(&file, &name)?;
    let tag = firm::client_tag(&file);
    let when = db::now();
    firm::glog_add(&app.actor, "client.erase", &format!("client {tag}: {removed} file(s) or folder(s), {bytes} bytes, {patterns} firm pattern(s) erased; retention confirmed by the operator"))?;
    Ok(json!({"erased": true, "certificate": {"client_tag": tag, "erased_at": when, "erased_by": app.actor, "items": removed, "bytes": bytes, "firm_patterns": patterns,
        "statement": "The client's workspace, folders and firm-store patterns were deleted from this PC. Backups held elsewhere (other PCs, drives, e-mail) are not reached by this action."}}))
}
```

**How it works, part by part:**
1. `typed.trim().eq_ignore_ascii_case(name.trim()) || typed.trim() == file` — the operator types the name or the file name.
2. `retention_ok` — must be the JSON value true.
3. `app.conn = None` — an open client is closed first, so the file can be deleted.
4. `remove_dir_all` or `remove_file` — if one path fails, the error names it. Nothing is hidden.
5. `firm::erase_client(&file, &name)` — removes this client's rows in `gseen` and its name in the firm log.
6. `firm::glog_add(..., "client.erase", ...)` — the record that erasure happened. It holds a hash, counts, the actor and the time. It holds no client name.
7. The certificate says what was deleted and that outside backups are not reached.

**To change it safely:**
- Test: `run_v6` checks a wrong name and a false retention flag are refused, then that the file, the outbox, the firm patterns and the list entry are gone.
- GSTIN names from the portal stay in the firm table. They are public registration data.

## prototype/src/firm.rs (cross-client learning)
**What it does:** The firm store `firm.vfdb` is on this PC and is encrypted. It holds patterns that people decided in many clients. A client appears only by a hash of its file name.


### firm.rs: harvest (lines 303–332)

**Purpose:** `// copy this client's person-made decisions into the firm store`

**Flow:**
```text
bank rows set by a person (not party ledgers)
       ▼
group by (counterparty key, Dr/Cr) ──► most common ledger
       │ 2 or more times and 80% or more
       ▼
replace this client's rows in gseen
```

**Code (verbatim, lines 303–332 of `prototype/src/firm.rs`):**
```rust
/// Copies this client's person-made decisions into the firm store. Returns the number of patterns sent.
pub fn harvest(c: &Connection, file: &str) -> Result<i64, String> {
    let tag = client_tag(file);
    let rows = qj(c, "SELECT narr, debit, ledger, vtype FROM bank WHERE basis='User' AND ledger NOT IN ('Suspense','(Split)') AND ledger NOT IN (SELECT party FROM doc WHERE COALESCE(party,'')<>'')", &[])?;
    let mut agg: std::collections::HashMap<(String, String), Vec<(String, String)>> = Default::default();
    for r in &rows {
        let k = crate::classify::memory_key(&s(r, "narr"));
        if k.is_empty() {
            continue;
        }
        let dir = if i(r, "debit") > 0 { "Dr" } else { "Cr" };
        agg.entry((k, dir.into())).or_default().push((s(r, "ledger"), s(r, "vtype")));
    }
    let f = open()?;
    f.execute("DELETE FROM gseen WHERE client=?1", [&tag]).map_err(es)?;
    let mut n = 0;
    for ((k, dir), v) in agg {
        let mut count: std::collections::HashMap<String, (usize, String)> = Default::default();
        for (l, vt) in &v {
            let e = count.entry(l.clone()).or_insert((0, vt.clone()));
            e.0 += 1;
        }
        let (led, (cnt, vt)) = count.into_iter().max_by_key(|x| x.1 .0).unwrap();
        if cnt >= 2 && cnt * 5 >= v.len() * 4 {
            f.execute("INSERT INTO gseen(key,direction,client,ledger,vtype,n,updated) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![k, dir, tag, led, vt, cnt as i64, db::now()]).map_err(es)?;
            n += 1;
        }
    }
    Ok(n)
}
```

**How it works, part by part:**
1. `basis='User'` — only decisions of a person count. Rows set by an agent are not shared.
2. `ledger NOT IN (SELECT party FROM doc ...)` — a party ledger is private to the client. Only expense and similar ledgers are shared.
3. `classify::memory_key` — the same key the memory learner uses. Digits and mode words are dropped.
4. `DELETE FROM gseen WHERE client=?1` — the client's old rows are replaced, so a changed mind is not counted twice.
5. `cnt >= 2 && cnt * 5 >= v.len() * 4` — at least two rows, and at least 80 per cent of them agree.

**To change it safely:**
- Test: `run_v6` makes two clients decide the same counterparty three times each, then checks the firm pattern count.

### firm.rs: firm_vote (lines 334–342)

**Purpose:** `// what other clients decided for this key and side`

**Flow:**
```text
gseen rows for key + direction, other clients ──► group by ledger
       │ top ledger: 2 or more clients and 75% or more
       ▼
(ledger, voucher type, agreeing, total)
```

**Code (verbatim, lines 334–342 of `prototype/src/firm.rs`):**
```rust
/// What other clients decided for this counterparty key and side: (ledger, voucher type, clients agreeing,
/// clients with the key). Only an answer that two or more other clients agree on, at 75% or more, counts.
pub fn firm_vote(f: &Connection, key: &str, dir: &str, own_tag: &str) -> Option<(String, String, i64, i64)> {
    let v = qj(f, "SELECT ledger, MAX(vtype) vtype, COUNT(*) n FROM gseen WHERE key=?1 AND direction=?2 AND client<>?3 GROUP BY UPPER(ledger) ORDER BY n DESC", &[&key, &dir, &own_tag]).ok()?;
    let total: i64 = v.iter().map(|x| i(x, "n")).sum();
    let top = v.first()?;
    let n = i(top, "n");
    (n >= 2 && n * 4 >= total * 3).then(|| (s(top, "ledger"), s(top, "vtype"), n, total))
}
```

**How it works, part by part:**
1. `client<>?3` — the client's own rows are left out.
2. `GROUP BY UPPER(ledger)` — spelling case does not split a vote.
3. `n >= 2 && n * 4 >= total * 3` — two clients at least, and three quarters agree.
4. `.then(|| ...)` — returns `Some` only when the test is true.

**To change it safely:**
- `step_firm` in `chain.rs` is the only caller.

### firm.rs: promote (lines 344–367)

**Purpose:** `// turn a pattern three clients agree on into a global rule proposal, switched off`

**Flow:**
```text
gseen grouped by key + side + ledger ──► 3 or more clients
       ▼
few others disagree? ──► no rule for this key yet? ──► insert grule, active = 0
```

**Code (verbatim, lines 344–367 of `prototype/src/firm.rs`):**
```rust
/// Keys that three or more clients agree on become global-rule proposals, switched OFF. A person reads them in
/// L5 and switches on the ones to keep. Returns how many new proposals were made.
pub fn promote(app: &App) -> Result<i64, String> {
    let f = open()?;
    let mut made = 0;
    for r in qj(&f, "SELECT key, direction, ledger, MAX(vtype) vtype, COUNT(*) n FROM gseen GROUP BY key, direction, UPPER(ledger) HAVING n>=3", &[])? {
        let (k, dir) = (s(&r, "key"), s(&r, "direction"));
        let others: i64 = f.query_row("SELECT COUNT(*) FROM gseen WHERE key=?1 AND direction=?2 AND UPPER(ledger)<>UPPER(?3)", params![k, dir, s(&r, "ledger")], |x| x.get(0)).map_err(es)?;
        if others * 4 > i(&r, "n") {
            continue;
        }
        let have: i64 = f.query_row("SELECT COUNT(*) FROM grule WHERE UPPER(pattern)=UPPER(?1) AND direction=?2", params![k, dir], |x| x.get(0)).map_err(es)?;
        if have > 0 {
            continue;
        }
        f.execute("INSERT INTO grule(pattern,ledger,vtype,direction,priority,active,origin,note,author,source_client,created,updated) VALUES(?1,?2,?3,?4,150,0,'cross-client',?5,?6,'',?7,?7)",
            params![k, s(&r, "ledger"), s(&r, "vtype"), dir, format!("{} clients agree; switched off until a person switches it on", i(&r, "n")), app.actor, db::now()]).map_err(es)?;
        made += 1;
    }
    if made > 0 {
        log(app, &f, "grule.crossclient", &format!("{made} cross-client pattern(s) proposed as global rules (off)"))?;
    }
    Ok(made)
}
```

**How it works, part by part:**
1. `HAVING n>=3` — three clients at least.
2. `others * 4 > n` — skip when more than a quarter of the other clients chose differently.
3. `have` — skip when a global rule with this pattern and side exists.
4. `active` is 0 and origin is "cross-client" — a person reads it in L5 and switches it on. Nothing acts by itself.

**To change it safely:**
- Global rules are described in Part 4. A global rule acts only in a client that switched global rules on.

### firm.rs: erase_client (lines 369–379)

**Purpose:** `// remove a client's contributions from the firm store`

**Flow:**
```text
file ──► delete gseen rows of its tag ──► clear its name in grule and glog
```

**Code (verbatim, lines 369–379 of `prototype/src/firm.rs`):**
```rust
/// DPDP erasure: removes a client's contributions from the firm store and its name from the firm log.
pub fn erase_client(file: &str, name: &str) -> Result<i64, String> {
    let f = open()?;
    let n = f.execute("DELETE FROM gseen WHERE client=?1", [client_tag(file)]).map_err(es)? as i64;
    if name.trim().len() >= 2 {
        f.execute("UPDATE grule SET source_client='' WHERE source_client=?1", [name]).map_err(es)?;
        f.execute("UPDATE glog SET detail=REPLACE(detail, ?1, '[erased client]') WHERE detail LIKE '%'||?1||'%'", [name]).map_err(es)?;
    }
    f.execute("UPDATE glog SET detail=REPLACE(detail, ?1, '[erased client]') WHERE detail LIKE '%'||?1||'%'", [file]).map_err(es)?;
    Ok(n)
}
```

**How it works, part by part:**
1. `client_tag(file)` — the hash that stands for the client.
2. `grule SET source_client=''` — a global rule keeps working, but it no longer names the client.
3. `REPLACE(detail, ?1, '[erased client]')` — the name and the file name are cut out of the log text.
4. The return value is the number of patterns deleted. `erase::erase` puts it in the log line.

**To change it safely:**
- Test: `run_v6` compares `firm_patterns` and `firm_clients` before and after.

## prototype/src/portal.rs (new parts)
The office record has a third switch, `public_search`, set by `POST /api/route/public_search`. It is off by default and needs no written-permission reference, because it uses no login. A signed-in session can also search names after sign-in. `search_names` does this and leaves `gstin_names_*.json` in the portal inbox. `gstin::collect` reads the file. The code of both is in Part 3 with the other changed lines of `portal.rs`.

