# VoucherFlow: Evaluation of Prototype v8 and Build Plan for v1.0

Status: Draft for decision · 16 December 2026
> Update 16-12-2026: §4.1 (stack), §7 (signing) and §10 (open decisions) are superseded by `02_Stack_Decision_and_AI_Governance.md`: Rust + Tauri 2, TallyPrime only, single user, firm self-signed certificate. Total revised to about 19 weeks.

Scope: the standalone prototype (`VoucherFlow8_standalone.html`, 1,633 lines, 155 KB), plus the four modules to be carried over from TaxFlowPro and GSTR 9 ARW.

---

## 1. Verdict

The prototype shows the right workflow: **pick files, extract, map to ledgers, review, post to Tally**. Several parts are worth keeping: the bank presets, the suspense query round-trip with the client, the R&P generator, the column mapper and the party-confirm step. As an accounting engine it is **not safe to post to a client's books**. Four of its voucher paths produce entries that are wrong or will not balance. The 2B reconciliation books purchases twice. The "push to Tally" and "Claude" buttons cannot work from a browser at all, so in practice every push falls back to an XML download.

Recommendation: **do not refactor the HTML**. Rebuild it as a desktop application with a Python core. Port the good ideas screen by screen and re-derive every posting rule from first principles, with tests. The prototype becomes the UX reference, not the codebase.

| Dimension | Score (1–5) | Basis |
|---|---|---|
| Workflow / UX concept | 4 | Tabs follow a real article-clerk sequence; suspense workflow and R&P are auditor-native |
| Accounting correctness | 1 | Purchase tax legs credited; multi-line and GSTR-1 vouchers unbalanced; 2B double-booking (§2.1) |
| Reconciliation logic | 1 | Exact invoice-number match only, one direction, no amount/GSTIN test |
| Tally integration | 2 | XML shape broadly right; CORS blocks the HTTP push; retries can duplicate; no master validation |
| Zoho integration | 0 | Settings toggle only, no API calls |
| AI / learning | 1 | One-shot LLM prompt; nothing learnt from corrections; no redaction |
| Security | 1 | Keys and tokens in plain IndexedDB; runtime CDN scripts; vulnerable SheetJS build |
| Deployability | 1 | Single HTML with in-browser Babel; no installer, no signing, no update path |
| Auditability | 1 | Log capped at 50 entries, editable, no maker-checker, no period lock |

---

## 2. Findings from the code

### 2.1 Critical: wrong or unbalanced entries

| # | Where | Defect | Effect in Tally |
|---|---|---|---|
| C1 | `xmlInv` (purchase) | Tax legs use `ISDEEMEDPOSITIVE=Yes` with a **positive** amount. Tally reads a positive amount as a credit. The `dr` ledger takes the full invoice total. | Input CGST/SGST/IGST is **credited**. Purchase or party is debited gross. ITC ledgers run in reverse. |
| C2 | `xmlInv` extra lines | Each extra line debits `e.total` but credits only `e.taxable`, with no tax legs. | Voucher out of balance by the extra line's tax. Tally rejects it or forces a difference. |
| C3 | `xmlGST` non-compound branch (GSTR-1, nil-rated 2B) | Debits `total`, credits `taxable`, no tax legs. `vt` defaults to **Sales**, so a 2B row with nil tax is posted as a sale. | Unbalanced, or a purchase booked as a sale |
| C4 | `reconcileGST` → `pushGST` | 2B rows already matched to a local purchase are set to `ready`, and `pushGST` posts every `ready` row. | **Same purchase booked twice**; ITC doubled |
| C5 | `reconcileGST` unbooked rows | Unmatched 2B rows go to Dr *ITC Provisional* / Cr *Sundry Creditors Control*. | Creates a creditor for an invoice nobody has accepted. Overstates liabilities and claims ITC the books do not support. Under s.16(2) ITC needs possession of the invoice and receipt of the supply. This entry skips both tests. |
| C6 | `autoMapGST` | Hard-codes "18%" ledgers. Posts every party to a single control account. | No party-wise creditors or debtors, so no ageing and no bill-wise settlement. Rate-wise ledgers are wrong for 5/12/28% supplies. |
| C7 | `spExtract` (PDF) | Defaults GST rate to 18 when none is found, then **computes** CGST/IGST from it. | Tax figures invented when the parser fails, and shown as parsed |

### 2.2 High: integration does not work as built

- **Tally push.** A browser `fetch` to `localhost:9000` fails CORS, because Tally sends no `Access-Control-Allow-Origin`. Every push therefore downloads an XML file. The retry loop (3 × 4 s) re-sends a non-idempotent POST: if Tally was slow but did post, the next attempt duplicates the vouchers. The response check reads only `<LINEERROR>` and ignores `CREATED`, `ERRORS` and `EXCEPTIONS`. Ledger names are never checked against the company before posting.
- **Claude provider.** A direct browser call to `api.anthropic.com` needs the `anthropic-dangerous-direct-browser-access` header, and it is missing, so the call is blocked. The model IDs are also out of date.
- **Zoho Books.** Org ID and token fields exist; no API code exists.
- **Folder intake.** The concept is "point to a folder", but the build takes files one by one. There is no directory picker and no watcher.

### 2.3 High: security and data protection

- API keys and the Zoho token are stored **in clear** in IndexedDB (`vf4_a`, `vf4_c`).
- Six scripts load from public CDNs at runtime: React, Babel, pdf.js, SheetJS, JSZip and idb-keyval. A CDN compromise runs code inside a tool that holds client books.
- **SheetJS 0.18.5** is affected by CVE-2023-30533 (prototype pollution) and CVE-2024-22363 (ReDoS). The fixed releases are not published on cdnjs.
- Bank narrations go to a cloud LLM with names, UPI handles and account fragments left in. Under the DPDP Act 2023 the firm is a Data Fiduciary for its own data, and processes client data for the client. Data minimisation and a provider choice per engagement are needed.

### 2.4 Medium

- `matchPayments` links a bank line to the **first** invoice within ₹1. It ignores party and direction, so a receipt can match a purchase, and it can reuse an invoice that is already settled.
- Amounts are JS floats. There is no paise-integer arithmetic and no round-off ledger.
- `dF` assumes `dd/mm/yyyy`. Excel serial dates and `dd-MMM-yy` pass through unchecked.
- Rule hits get a fixed confidence of 92. User regexes are not validated, and a bad pattern fails silently.
- No company/FY boundary check, so vouchers can post outside the FY or into a locked period.

### 2.5 Worth keeping (port the idea, not the code)

Bank presets for seven banks · suspense queue exported to the client as Excel and re-imported with a trail · R&P with contra handling · column mapper · party-confirm modal for new masters · token-based fuzzy party score · `xe()` XML escaping · offline XML fallback · multi-provider LLM switch.

---

## 3. Target product

**Working name:** VoucherFlow. **Positioning:** an auditor's posting and reconciliation desk that sits *beside* Tally or Zoho Books, not a replacement ledger. Tally and Zoho stay the books of account. VoucherFlow is where evidence comes in, gets classified, is reconciled, reviewed, signed off and posted. Every number traces back to a source file.

Design and workflow elements typical of an auditor, which Zoho does not have:

1. **Evidence first.** Each voucher carries its source: file, page, row and SHA-256 hash. Click any figure to see the line it came from.
2. **Tickmarks.** Agreed to 2B ✓, agreed to bank ✓, vouched ✓, client query ?. These export into the working papers.
3. **Preparer / reviewer sign-off.** Article prepares, manager reviews, partner locks. Nothing posts to Tally without review.
4. **Period lock.** Once a return period is signed off, its source rows and postings freeze. Later changes go through an adjustment entry with a reason.
5. **Query register.** One register per client holds suspense items, 2B mismatches and missing invoices. It exports as a client letter or Excel and is re-imported with responses.
6. **Working-paper bundle.** One file per period holds the XLSX papers, the PDF summary, the manifest and the hashes. It can be filed in the audit file as is.

---

## 4. Architecture

### 4.1 Stack decision

| Layer | Choice | Why |
|---|---|---|
| Core / domain | **Python 3.12**, FastAPI on `127.0.0.1` | GST, Tally and parsing logic is easiest to test in Python. It also lets TaxFlowPro and GSTR 9 ARW code be reused, if those are Python (to confirm, Q1). |
| UI | React + TypeScript (Vite), bundled locally | Keeps the prototype's grid UX; no CDN at runtime |
| Desktop shell | **pywebview** (Edge WebView2) | One process tree, no Node/Rust toolchain, small .exe. Alternative: Tauri 2 with a Python sidecar, if a native updater and a smaller footprint matter more. |
| Packaging | PyInstaller (one-dir) + **Inno Setup** installer, Authenticode-signed | Standard Windows install/uninstall, Start-menu entry, per-user or per-machine |
| Storage | **SQLite (WAL) via SQLAlchemy 2**, encrypted with SQLCipher | File database as required; one file per client-FY |
| Secrets | Windows Credential Manager (`keyring`, DPAPI) | No keys on disk in clear |
| PDF | `pdfplumber` + `pypdfium2`; OCR optional via Tesseract | MIT/Apache licences. **Avoid PyMuPDF**: it is AGPL and cannot sit inside an MIT-licensed .exe. |
| Excel | `openpyxl` (read/write), `python-calamine` (fast read) | Maintained, no SheetJS |
| LLM | Provider adapter: Claude API (default), Ollama for local-only engagements | Per-engagement data policy (§6.4) |
| Updates | Signed update manifest checked on launch; user approves install | No silent updates on a machine holding client data |

### 4.2 Layering

```
UI (React)  ──HTTP + session token──►  API (FastAPI, 127.0.0.1, random port)
                                          │
                     ┌────────────────────┼─────────────────────┐
                     ▼                    ▼                     ▼
              Agent runtime        Domain services        Connectors
              (orchestrator,       (GST rules, voucher    (Tally XML/HTTP,
               learner)             builder, matcher)      Zoho Books v3,
                     │                    │                 file intake)
                     └──────────►  Repository layer  ◄──────┘
                                   SQLite / SQLCipher
                                   (workspace .vfw file)
```

Rule: **the LLM never writes a voucher**. It proposes a classification or an explanation. Only the deterministic voucher builder emits Tally XML or Zoho JSON, and only after the Checker passes the voucher.

### 4.3 Canonical data model (core tables)

`company`, `period`, `source_file` (path, hash, type, imported_by, imported_at), `source_row` (file, page/row, raw JSON), `party` (GSTIN, PAN, state, registration type), `ledger` (synced from Tally/Zoho, plus group), `document` (invoice/credit note/debit note; header plus `document_line`), `bank_txn`, `classification` (target ledgers, voucher type, method = rule/memory/llm/user, confidence, rule_id), `voucher` (built, balanced, idempotency key, status), `posting` (target, request hash, response, created/altered/errors), `match` (recon pair, tier, differences), `query_item`, `rule` (pattern, action, version, precision, support, status), `correction_event`, `signoff`, `audit_event` (append-only, hash-chained).

Money is stored as **integer paise**. Dates are ISO. Every table carries `company_id` and `period_id`.

### 4.4 Custom file formats

| Extension | What it is | Format |
|---|---|---|
| `.vfw` | Client workspace (one client, one FY) | SQLCipher database with a header table holding schema version and app version |
| `.vfrules` | Rule pack: bank/ledger rules learnt for a client or an industry, shareable across clients | Signed JSON (Ed25519); import shows a diff before applying |
| `.vfwp` | Working-paper bundle for a period | ZIP holding XLSX papers, PDF summary, `manifest.json` (file list + SHA-256), sign-off record |
| `.vfq` | Client query pack | XLSX the client fills in; re-import is matched by hidden row IDs |

Each format carries a `format_version`, and the app migrates older files on open, after taking a backup.

### 4.5 Connectors

**Tally (TallyPrime, XML over HTTP on port 9000).** The connector runs in Python, so CORS no longer applies.
- *Before posting*, export the ledger, group and voucher-type lists from the open company. Validate every ledger name and create missing party masters only after user confirmation (keeps the prototype's party modal).
- *Idempotency*: a deterministic key (company + voucher type + date + party GSTIN + document number + amount) is stored locally and sent as the voucher's `REMOTEID`/GUID. Phase 0 must confirm how TallyPrime treats a repeat key (alter vs reject) on the version(s) in use. Until confirmed, the local `posting` table blocks re-posts.
- *No blind retries.* On timeout, query Tally for the voucher by key before re-sending.
- Parse `CREATED`, `ALTERED`, `ERRORS`, `EXCEPTIONS` and `LINEERROR` for each batch. Batch size is configurable (default 100).
- *Offline mode*: write the same XML to an outbox folder for manual import, and mark it as not posted.

**Zoho Books (REST API v3, OAuth 2.0).** Region-aware base URL (`.in` for Indian orgs). Refresh token held in Credential Manager. Covers contacts, invoices, bills, credit notes, journals and bank transactions. Respects rate limits with back-off. Every request is logged with its idempotency key.

**File intake.** The user registers a client folder. A watcher (`watchdog`) picks up new PDF/XLSX/CSV/JSON/TXT files, hashes them, skips duplicates and routes each by detected type (GSTR JSON by schema keys, bank by header match, invoices by content).

---

## 5. The four modules

### M1. Import GSTR JSON / XLSX into Tally (from TaxFlowPro)

- Inputs: GSTR-1 JSON (b2b, b2cl, b2cs, cdnr, cdnur, exp, at, atadj, hsn, doc_issue); GSTR-1A; GSTR-2B JSON (b2b, cdnr, isd, impg, impgsez); offline-tool XLSX/CSV.
- Steps: parse → canonical documents → party master check (GSTIN checksum, state code against POS) → ledger mapping by rate and supply type → voucher build (party-wise, bill-wise) → Checker → review → post.
- Rule: **2B is never posted as purchases automatically.** It feeds M2. Only invoices the user accepts as *in books missing* are drafted as purchase vouchers, and they post after review.

### M2. GSTR-2B reconciliation

Books side: purchase register pulled from Tally, or imported. 2B side: JSON for the period, plus earlier periods for carry-forward.

| Tier | Match key | Default tolerance |
|---|---|---|
| T1 | GSTIN + normalised doc no + doc type + FY | Taxable and tax within ₹1 |
| T2 | GSTIN + normalised doc no | Amount or date differs (reported as difference) |
| T3 | GSTIN + amount, date ± 30 days | Doc no differs (typo, prefix) |
| T4 | Fuzzy doc no (edit distance ≤ 2 after normalisation) + amount | Suggested only; user confirms |

Doc-number normalisation strips spaces, `/ - _`, leading zeros and FY prefixes. The rules are stored, so the learner can add vendor-specific patterns.

Result buckets: matched · matched with difference (taxable / tax / date / POS) · in 2B not in books · in books not in 2B · GSTIN mismatch · ITC blocked u/s 17(5) · RCM · ITC not available per 2B flag · carried forward from an earlier period · unpaid beyond 180 days (Rule 37, second proviso to s.16(2)).

Outputs: recon working paper, vendor-wise follow-up letters (query register), ITC eligibility schedule feeding 3B Table 4.

### M3. GSTR-1 and GSTR-3B working papers

- **GSTR-1**: from the sales register (Tally export or M1), build tables 4A/4B/4C, 5, 6, 7 (B2CS by POS and rate), 8, 9A/9B/9C, 11, 12 (HSN, B2B/B2C split) and 13. Produce the JSON for upload and an XLSX working paper with tickmarks.
- **GSTR-3B**: 3.1(a)–(e), 3.1.1, 3.2, 4A(1)–(5), 4B(1)/(2), 4D, 5, 5.1 and 6.1, with a credit-utilisation computation under s.49, 49A, 49B and Rule 88A.
- **Three-way tie**: books vs GSTR-1 vs GSTR-3B for each tax head, with differences explained. Optional fourth leg: e-invoice IRN data.
- Design for the current portal regime: GSTR-1A amendments and auto-populated 3B liability with restricted edits. **Confirm the latest GSTN advisories at build time** before freezing table logic.
- Preparer/reviewer sign-off per return. Output as a `.vfwp` bundle.

### M4. Bank statement analyser (agentic; from FlowStat and the prototype)

- Parsing: bank presets (start with the prototype's seven and add more), password-protected PDFs, multi-page tables, and a balance-continuity check (opening + credits − debits = closing, row by row). A break is flagged as a parse error and never silently accepted.
- Narration parsing: UPI/NEFT/RTGS/IMPS/NACH/cheque. Extract counterparty, UTR and VPA.
- Classification cascade: **user rules → learnt memory → LLM → suspense**. Each step records method and confidence (§6).
- Auditor flags: cash payments above ₹10,000 to one person in a day (s.40A(3)); cash receipts of ₹2,00,000 or more (s.269ST); round-sum and weekend transactions; same amount repeated to one counterparty; bounced instruments; inter-bank contra pairs; payments that look like TDS-liable payments (194C/194J/194I/194H/194Q) with no TDS ledger leg.
- Outputs: Tally/Zoho vouchers, R&P (kept from the prototype), BRS against the Tally bank book, suspense query pack (`.vfq`).

---

## 6. The self-learning agent layer

### 6.1 Runtime team (inside the app): four agents and a learner

```
                ┌──────────────────────────────┐
  files ──────► │ 1. Orchestrator (Lead)       │ ◄── user actions
                │ deterministic state machine  │
                └──────┬─────────────┬─────────┘
                       │             │
            ┌──────────▼───┐   ┌─────▼──────────────┐
            │ 2. Extractor │   │ 3. Classifier /    │
            │ files → rows │──►│    Reconciler      │
            └──────────────┘   └─────┬──────────────┘
                                     │ proposals
                               ┌─────▼──────────────┐       ┌───────────┐
                               │ 4. Checker         │──────►│ Human     │
                               │ deterministic gate │ fail  │ review    │
                               └─────┬──────────────┘ back  └─────┬─────┘
                                     │ pass                       │ corrections
                                     ▼                            ▼
                               Voucher builder → post      5. Learner (batch)
                                                           rules + memory
```

**1. Orchestrator (Lead).** Code, not an LLM.
- JOB: run each job through intake → extract → classify/reconcile → check → review → post; keep job state; the only component that talks to the UI.
- DONE MEANS: every job reaches a terminal state (posted / rejected / queried); no step is skipped; state survives an app restart.
- NEVER: post without a Checker pass and a reviewer sign-off.

**2. Extractor.** Deterministic parsers first. The LLM is called only for unstructured PDFs, using a fast model tier.
- OUTPUT: canonical rows, each with source file, page/row and a field-level confidence.
- DONE MEANS: totals tie to the document footer or statement closing balance; no field filled by default or assumption (fixes C7); unreadable fields are left blank and flagged.
- NEVER: compute a tax figure the document does not show. Derived values are marked *derived*.

**3. Classifier / Reconciler.** Rule engine and matcher first, then memory, then the LLM.
- OUTPUT: proposed ledgers, voucher type, match pair and tier, with method and confidence, and a one-line reason shown to the reviewer.
- DONE MEANS: every proposal names an existing ledger or a pending master; confidence comes from measured precision, not a constant; LLM output is checked against a JSON schema and the ledger list.
- ASK FIRST: new ledger or party master; any match at tier T4.

**4. Checker.** Code, no LLM, so it cannot be argued with.
- Checks: Σ Dr = Σ Cr in paise · GST maths (taxable × rate = tax, within ₹1; CGST = SGST; IGST only inter-state) · GSTIN checksum and state code · POS against tax type · ledger exists in target · date inside FY and in an open period · idempotency key not already posted · no 2B row posted where a books match exists (fixes C4) · ITC not booked to a creditor unless the invoice is accepted (fixes C5).
- Failure returns to the owner with the exact rule broken. Two automatic retries at most, then the item goes to the review queue.

**5. Learner.** Runs as a batch after each review session, not live.
- Every reviewer edit writes a `correction_event`: the input features, what was proposed, what was accepted, and who decided.
- **Memory**: accepted classifications are indexed by normalised narration, counterparty, VPA, amount band and direction. New items are matched by nearest neighbour (local embeddings or TF-IDF; no cloud call). A memory hit is shown with "used for this same counterparty 14 times, overridden 0 times".
- **Rule mining**: when ≥ 5 consistent corrections share a pattern (e.g. VPA `xyz@okhdfc` → *Rent*, Payment, 194I), the learner drafts a rule. It back-tests the rule on history and proposes it with measured precision and support. **A human approves every new rule.** Rules are versioned and exportable as `.vfrules`.
- **Calibration**: each rule and memory cluster tracks its override rate. Above 10% overrides, confidence is demoted; above 25%, the rule is suspended and sent for review.
- **Auto-post threshold**: an item skips manual review only if its method has ≥ 98% measured precision over ≥ 50 items for this client. The user can switch this off per client. It is off by default for the first period of any client.

This is learning by curated rules and memory, not model fine-tuning. It stays local, every change is explainable, and it survives a provider change. That property is what an audit trail needs.

### 6.2 Model routing (runtime)

| Task | Tier |
|---|---|
| Invoice/bank PDF field extraction (fallback only) | Haiku-class |
| Ledger classification when rules and memory miss | Sonnet-class |
| Explaining a recon difference, drafting a vendor query | Sonnet-class |
| None: posting, tax maths, matching, checks | No LLM |

Model IDs live in config, not code.

### 6.3 Five failure guards

1. **LLM invents a ledger.** The schema check rejects any name not in the synced ledger list; the item goes to the review queue.
2. **Duplicate posting.** Idempotency key, a local posting ledger, query-before-retry and a Tally voucher-number check.
3. **Learner drifts.** Override-rate demotion; human approval for new rules; rule versions can be rolled back.
4. **Silent parse error.** Balance continuity on bank statements, footer-total tie on invoices; a break blocks the file.
5. **Prompt injection through documents.** Narrations and PDF text go to the LLM as data in a delimited block. The output is schema-checked, and the LLM has no tools that write.

### 6.4 Data policy per engagement

Each client workspace carries a setting: **Cloud LLM with redaction** (default), **Local LLM only** (Ollama), or **No LLM** (rules and memory only). Redaction masks account numbers, PAN, Aadhaar patterns, phone numbers and VPAs before any cloud call, and restores them locally. Every LLM call is logged with model, token count and the redacted payload hash.

---

## 7. Security, licensing, deployability

| Area | Standard applied |
|---|---|
| Local API | Bound to `127.0.0.1` on a random port. A per-launch session token is required on every request, which stops other local processes and DNS-rebinding pages. Strict CSP. No CORS. |
| Data at rest | SQLCipher per workspace; key derived from user password (Argon2id) or held in DPAPI |
| Users | Roles: Partner / Manager / Article. Maker-checker on posting and rule approval. Optional for single-user installs, with sign-off still recorded. |
| Audit trail | Append-only `audit_event`, each row hashing the previous one; verify on open; exported with `.vfwp` |
| Supply chain | No runtime CDN. Pinned and hashed dependencies, CycloneDX SBOM per release, `pip-audit` and `npm audit` in CI, Bandit and Semgrep SAST |
| Signing | Authenticode code signing for .exe and installer (Azure Trusted Signing or an OV/EV certificate). An unsigned build triggers SmartScreen and IT-policy blocks. |
| Licence | MIT for VoucherFlow. CI licence check blocks GPL/AGPL dependencies. Tally and Zoho named only nominatively, no logos. |
| Backups | Automatic `.vfw` snapshot before every posting batch and every migration; restore from File menu |
| Logs | Rotating app log without client data; separate audit log inside the workspace |

---

## 8. Testing

- **Golden-file tests** for every voucher type: expected XML checked in, and imported into a TallyPrime test company in Phase 0 to prove it.
- **Property tests** (Hypothesis): any generated invoice or bank line → voucher balances to zero paise; GST split is consistent.
- **Recon fixtures**: hand-built 2B/books pairs covering every bucket in M2, including carry-forward.
- **Return fixtures**: a sample period with known GSTR-1/3B figures, tied to the portal summary.
- **Learner evaluation**: frozen labelled bank set (≥ 1,000 lines across 3 banks). Track precision and coverage per release; a release cannot ship if precision drops.
- **UI E2E**: Playwright against the bundled UI.
- **Coverage gate**: 90% on domain and checker modules; no gate on UI glue.

---

## 9. Build plan

Estimates assume one developer working with Claude Code, plus a CA reviewer for domain sign-off at each gate. They are planning figures, to be re-estimated after Phase 0.

| Phase | Weeks | Deliverable | Exit gate |
|---|---|---|---|
| 0. Spikes | 1 | Tally XML proofs on the target TallyPrime version: create, repeat key, export masters, response parsing. Zoho `.in` OAuth flow. Review of TaxFlowPro / GSTR 9 ARW / FlowStat code for reuse. | Written decision record; golden XML imported cleanly |
| 1. Platform | 3 | Shell, packaging skeleton, workspace `.vfw`, data model, auth/roles, audit chain, folder intake, Tally + Zoho connectors, Checker, voucher builder | Signed installer installs on clean Windows 10/11; balance property tests green |
| 2. M1 JSON import | 2 | GSTR-1 / 2B / XLSX parsers → vouchers → post | Sample period posts with zero Tally errors and no duplicates on re-run |
| 3. M4 Bank + learner | 3 | Parsers, cascade, memory, rule mining, flags, R&P, BRS, query pack | Precision ≥ 95% on the frozen set after one learning cycle; balance continuity enforced |
| 4. M2 2B recon | 2 | Matcher tiers, buckets, carry-forward, vendor letters, ITC schedule | Every fixture bucket reproduced; reviewer sign-off on sample client |
| 5. M3 returns papers | 3 | GSTR-1 tables + JSON, 3B with utilisation, three-way tie, `.vfwp` | Ties to portal figures for two real (anonymised) periods |
| 6. Hardening and release | 2 | Security review, SBOM, signing, updater, README, USER_GUIDE, sample data, v1.0 | No high findings open; install/upgrade/uninstall tested |

**Total: about 16 weeks to v1.0.** The order puts the platform and the Checker first, because every module depends on a correct voucher builder. Bank comes before recon because it produces the most correction data for the learner.

### 9.1 Build-time team (how Claude Code builds it)

| Role | Model | Job |
|---|---|---|
| Lead | Opus-class | Owns the plan and the decision records; splits work; the only voice to you |
| Builder | Sonnet-class | Writes code and tests to a settled spec, one module at a time |
| Domain checker | Opus-class, fresh context | Reviews posting rules, GST tables and recon logic against the Act, Rules and this document; scores 1–5. Only 4+ merges. |
| Test runner | Haiku-class | Runs suites, fixture diffs and the licence/SBOM checks; reports failures only |

A failed check goes back to the Builder with the exact fix, for two rounds at most. After that it comes to you.

---

## 10. Open decisions

1. **Reuse source.** TaxFlowPro, GSTR 9 ARW and FlowStat are in Claude Projects, which this session cannot see. Share the code (repo or files) so Phase 0 can confirm what ports directly. This plan assumes they are Python; if they are JS, the stack choice in §4.1 is revisited.
2. **Tally versions.** Which TallyPrime release(s) do client installs run, and is ERP 9 still in use anywhere?
3. **Single user or LAN.** One machine per user (default), or a shared workspace on a LAN drive? LAN needs a lock-file strategy or a small server mode.
4. **LLM default.** Cloud with redaction (default), or local-only as the firm standard?
5. **Code-signing certificate.** Will the firm buy one, or use Azure Trusted Signing?
