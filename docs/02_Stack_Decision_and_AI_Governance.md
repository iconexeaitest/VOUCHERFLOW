# VoucherFlow: Stack Decision (Rust vs Python) and AI Governance

Status: Decision record, for approval · 16 December 2026
> Update: Python security score revised to 4 (total 3.70) in `03_Reference_Principles_OCR_and_Design_Language.md` §5. Rust stays 4.05.

Supersedes: §4.1 (stack), §7 (signing) and §10 (open decisions) of `01_Evaluation_and_Build_Plan.md`

---

## 1. Decisions recorded

| # | Question | Decision |
|---|---|---|
| D1 | Reuse of TaxFlowPro / GSTR 9 ARW / FlowStat | Code to be shared after the stack decision below |
| D2 | Tally versions | **TallyPrime only.** ERP 9 not supported. Target release confirmed in Phase 0 against the firm's installs. |
| D3 | Users | **One user per machine.** Identity is the Windows user name by default (editable display name). No login screen. |
| D4 | AI policy | **Cloud LLM with personal data masked** by default. Governance built to DPDP Act 2023 / DPDP Rules 2025, EU AI Act principles, and ISACA (COBIT 2019) AI guidance (§4). |
| D5 | Code signing | **Internal use first.** Firm-issued self-signed certificate; commercial certificate deferred to external release (§5). |
| D6 | Backend language | **Rust (Tauri 2)**, conditional on the Phase 0 PDF spike (§2–3) |

---

## 2. Rust vs Python: evaluation

### 2.1 Why the question is fair

About 90% of VoucherFlow is deterministic: parse, normalise, match, build vouchers, check, post. The "agentic" part is a state machine with a handful of LLM calls at the edges. That profile suits a compiled, strictly typed language. The usual reason to pick Python for AI work, its ML libraries, mostly does not apply, because nothing here trains or runs a model locally. The learner is rules plus a similarity index.

### 2.2 Weighted comparison

Scores 1–5. Weights reflect this product: an internal Windows desktop tool that posts to clients' books.

| Criterion | Weight | Rust + Tauri 2 | Python + pywebview | Note |
|---|---|---|---|---|
| Correctness of money and tax logic | 20% | **5** | 3 | `rust_decimal` plus newtypes (`Paise`, `Gstin`, `LedgerName`) make a float or an unchecked GSTIN a compile error. Python catches these only in tests. |
| Packaging and antivirus behaviour | 15% | **5** | 2 | Tauri gives one ~10–20 MB signed installer. PyInstaller bundles (80–150 MB) are routinely flagged by Defender and other AV heuristics, and that matters more while the build is not commercially signed (§5). |
| Security surface | 15% | **5** | 3 | Tauri UI talks to Rust over in-process IPC, with a capability allow-list. Python needs a localhost HTTP server, guarded by a session token. |
| PDF extraction (invoices, bank PDFs) | 15% | 2 | **5** | Python has pdfplumber and camelot. Rust has `pdfium-render` (text with coordinates) and nothing equal to pdfplumber's table finder. Table logic must be written in-house: y-bucketing, as the prototype's `spLines` already does. **The main risk; Phase 0 spike.** |
| Excel read/write | 10% | 4 | **5** | `calamine` (python-calamine is a binding to it) reads; `rust_xlsxwriter` writes well-formatted working papers. Editing an existing client template in place is weaker in Rust (`umya-spreadsheet`). |
| Build speed and change cost | 10% | 3 | **5** | Rust takes longer to write and compile. GST tables change every year, so keep return-table definitions in versioned data files, not code, to soften this. |
| Reuse of sibling tools | 10% | 3 | 3 | Unknown until the code is shared. If those tools are JS, both stacks need a port. If they are Python, Python reuses more. |
| Long-run runtime cost (RAM, start time) | 5% | **5** | 3 | Not decisive on modern laptops, but noticeable on older office machines |
| **Weighted total** | 100% | **4.05** | 3.55 | |

### 2.3 Verdict

**Go with Rust + Tauri 2.** For this product the biggest risks are wrong postings, duplicate postings, and an .exe that IT or antivirus blocks. Rust is stronger on all three. Its one real weakness is PDF tables. That is contained, because most GST inputs are JSON or Excel. Bank statements are mostly CSV/XLSX downloads, and PDFs are the fallback.

**Condition (Phase 0 kill test).** Run 20 real documents, anonymised, through a Rust pdfium spike: 10 bank-statement PDFs from 4+ banks and 10 vendor invoices.
- Pass: at least 18 of 20 extract with balance continuity (bank) or footer-total tie (invoice), and no manual fixes.
- Fail: keep Rust for everything else and add **one** Python sidecar for PDF only (pdfplumber), packaged separately and called as a subprocess with JSON in and out. No Python web server, no Python business logic.

Cost: an estimated **+3 weeks** on the 16-week plan. That is Rust learning friction, plus writing the PDF table logic by hand.

### 2.4 Target architecture (Rust)

```
┌──────────────────────── Tauri 2 app (single .exe) ────────────────────────┐
│  UI: React + TypeScript (bundled, no CDN)                                  │
│        │  invoke() — typed commands, capability allow-list                 │
│  ──────▼──────────────────────────────────────────────────────────────    │
│  vf-app      command handlers, job queue (tokio), event stream to UI       │
│  vf-agents   Orchestrator (state machine) · Extractor · Classifier/        │
│              Reconciler · Checker · Learner                                │
│  vf-domain   Paise, Gstin, Party, Document, Voucher, Match, Rule — pure,   │
│              no I/O; GST maths; voucher builder; matcher tiers             │
│  vf-connect  tally (quick-xml + reqwest) · zoho (OAuth2 + reqwest) ·       │
│              intake (notify watcher, blake3/sha256 hashing)                │
│  vf-parse    gstr_json (serde) · excel (calamine) · csv · pdf (pdfium)     │
│  vf-store    rusqlite + bundled SQLCipher · migrations · audit hash chain  │
│  vf-llm      provider trait: Claude API (reqwest), Ollama; redactor;       │
│              JSON-schema validation of every response                      │
│  vf-report   rust_xlsxwriter working papers · PDF summary · .vfwp bundler  │
└────────────────────────────────────────────────────────────────────────────┘
```

A Cargo workspace with one crate per box. `vf-domain` has no I/O dependencies, so the GST and voucher logic can be tested in milliseconds and fuzzed.

| Need | Crate | Licence |
|---|---|---|
| Desktop shell, updater, IPC | `tauri` 2 | MIT/Apache-2.0 |
| Money | `rust_decimal` | MIT |
| SQLite + encryption | `rusqlite` (`bundled-sqlcipher`) | MIT; SQLCipher BSD-style |
| XML (Tally) | `quick-xml` + `serde` | MIT |
| HTTP | `reqwest` (rustls) | MIT/Apache-2.0 |
| Excel | `calamine`, `rust_xlsxwriter` | MIT, MIT/Apache-2.0 |
| PDF | `pdfium-render` + PDFium binary | MIT/Apache-2.0; PDFium BSD-3 |
| Secrets | `keyring` (Windows Credential Manager) | MIT/Apache-2.0 |
| Folder watch | `notify` | CC0/MIT/Apache-2.0 |
| Similarity for learner memory | in-house TF-IDF / char n-grams to start; `fastembed` (ONNX) only if TF-IDF recall falls short | Apache-2.0 |
| Property tests / fuzzing | `proptest`, `cargo-fuzz` | MIT/Apache-2.0 |
| Licence and advisory gate | `cargo-deny`, `cargo-audit` | MIT/Apache-2.0 |

No agent framework crate. The orchestrator is roughly 300 lines of typed state machine. A framework would add opacity without adding control. Claude API calls are plain HTTPS with structured (JSON-schema) output. There is no official Anthropic Rust SDK, and none is needed.

### 2.5 What changes from the Python plan

- No localhost server, no session token, no CORS. IPC replaces HTTP.
- Workspace encryption key: one random key per workspace, held in Windows Credential Manager under the user. **Handover to a reviewer** (another machine) goes through a password-protected `.vfwp` bundle or an exported `.vfw` re-keyed with a one-time password, never by copying the raw file.
- Return-table definitions (GSTR-1 / 3B mappings) move into versioned TOML/JSON files under `rules/gst/<FY>/`, so annual changes do not need code edits.

---

## 3. Phase 0 revised (2 weeks)

| Spike | Pass criterion |
|---|---|
| PDF kill test (§2.3) | 18/20 documents extract with totals tied |
| TallyPrime XML on the firm's release | Create, repeat key (`REMOTEID`/GUID behaviour), export masters, parse `CREATED/ALTERED/ERRORS`. Golden XML imports cleanly into a test company. Also check whether that release offers JSON integration. XML remains the baseline either way. |
| Tauri 2 skeleton | Signed with the firm's internal certificate (§5); installs and runs on a clean Windows 10 and Windows 11 machine with Defender on; no AV quarantine |
| Zoho Books `.in` OAuth | Refresh-token flow working; token stored in Credential Manager |
| Sibling-tool review | Reuse map: what ports to `vf-domain`/`vf-parse`, and what is rewritten |

Revised total to v1.0: **about 19 weeks**.

---

## 4. AI governance framework

### 4.1 Applicability: what is law and what is adopted as principle

| Framework | Legal position for this firm | How VoucherFlow treats it |
|---|---|---|
| **DPDP Act 2023 + DPDP Rules 2025** | Applies. The firm is a Data Fiduciary for its own staff data, and processes client data (bank narrations hold third-party names, accounts, VPAs) in the course of engagements. The Rules phase in after notification; confirm the commencement dates for each obligation. | Mandatory design input |
| **EU AI Act (Reg. 2024/1689)** | Not legally applicable to an Indian firm's internal tool with no EU users or EU-placed outputs. If it did apply, ledger classification is not an Annex III high-risk use. | **Adopted voluntarily**: risk classification, human oversight, record-keeping, transparency, accuracy and AI literacy |
| **ISACA (COBIT 2019 and ISACA AI audit guidance)** | Professional standard, not law | Control framework for IT and AI governance; maps neatly to an internal audit of the tool |
| ISO/IEC 42001, NIST AI RMF | Voluntary | Referenced only where they sharpen a control; no certification sought |

### 4.2 AI system classification (internal register)

| AI function | Decision it influences | Risk tier (internal) | Human oversight |
|---|---|---|---|
| Ledger classification (bank, invoice) | Which ledger a transaction posts to | Medium: affects books, reversible before posting | Review queue. A person confirms every AI or similarity answer before posting; no AI function posts (corrected 17-12-2026: an earlier draft allowed auto-posting above a precision threshold, which the code and doc 06 never did) |
| PDF field extraction (fallback) | Amounts and dates read from a document | Medium | Fields marked *AI-extracted*; footer tie required |
| Recon difference explanation | Narrative only | Low | Reviewer edits freely |
| Vendor query drafting | Client/vendor communication | Low–Medium | Never sent automatically; user sends |
| Rule mining (learner) | Future classifications | Medium | Every new rule approved by a human; rollback available |

No AI function posts, computes tax, matches, or decides ITC eligibility. Those are deterministic code under the Checker.

### 4.3 Control set (implemented in the product)

| # | Control | Principle source | Implementation |
|---|---|---|---|
| G1 | Purpose limitation and minimisation | DPDP s.4–6; EU AI Act data governance | LLM receives only the fields needed for the task (narration, amount band, direction, ledger list). No PAN, account numbers, phone numbers, emails or VPAs: masked by `vf-llm::redactor` before sending, restored locally. |
| G2 | Per-engagement AI mode | DPDP; COBIT APO14 (Managed Data) | Workspace setting: Cloud-masked (default) / Local only (Ollama) / No AI. Shown in the title bar at all times. |
| G3 | Image-only PDFs | DPDP minimisation | A scanned PDF cannot be masked. It goes to a cloud LLM **only** if the engagement allows it explicitly; otherwise it goes to local OCR or manual entry. |
| G4 | Human oversight | EU AI Act Art. 14 (principle) | Review queue; reviewer sees method, confidence, reason and source line; one-click override; overrides feed the learner |
| G5 | Record-keeping | EU AI Act Art. 12 (principle); COBIT MEA | Every AI call logged in the workspace: timestamp, user, provider, model ID, prompt template version, hash of the masked payload, response hash, tokens, outcome (accepted / overridden). Tamper-evident through the audit hash chain. |
| G6 | Transparency | EU AI Act Art. 13/50 (principle) | Every AI-originated value carries an "AI" marker in the grid and in exported working papers, with the method recorded |
| G7 | Accuracy and robustness | EU AI Act Art. 15 (principle); COBIT BAI03 | Frozen evaluation set; release gate on precision; per-rule override-rate monitoring with automatic demotion |
| G8 | Model change control | COBIT BAI06 (Managed IT Changes) | Model IDs and prompt templates are versioned config. A change re-runs the evaluation set before it is enabled. |
| G9 | Third-party (processor) risk | DPDP s.8 (Fiduciary obligations); COBIT APO10 (Managed Vendors) | Provider register: data location, retention, training-use terms; review on each provider or plan change |
| G10 | Retention and erasure | DPDP s.8(7) | Per-workspace retention period. Purge removes source rows and AI logs past retention and leaves only hashes and the audit skeleton. Purges are recorded. |
| G11 | Breach readiness | DPDP s.8(6) and Rules | Encrypted workspaces; a lost laptop exposes no data in the clear. Incident template and a log of AI calls by workspace to scope any notice. |
| G12 | Security of the AI path | COBIT DSS05 | Prompt-injection guard (documents passed as delimited data; no write tools for the LLM); response JSON-schema validation; API key in Credential Manager |
| G13 | AI literacy | EU AI Act Art. 4 (principle) | One-page user guide section: what the AI does, what it never does, how to read confidence, when to override |
| G14 | Accountability | COBIT EDM / APO01 | Named AI owner in the firm (partner) and annual review of the AI register (§4.2) and controls G1–G13 |

### 4.4 Governance artefacts shipped with v1.0

1. **AI system register** (§4.2), editable in the app, exportable to XLSX.
2. **Record of processing** for client data handled by the tool: categories, purpose, retention, processors.
3. **Model and prompt card**: model IDs, template versions, evaluation results by release.
4. **Control self-assessment workbook**: G1–G14 with test steps, so internal audit can test the tool the way it tests any IT application.

---

## 5. Code signing in plain terms

**What it is.** A digital signature on the .exe and installer that says who built the file and that nobody has altered it since. Windows checks it at install time.

**Why it matters even internally.** An unsigned .exe built in-house triggers three things on staff machines:
1. **SmartScreen** shows "Windows protected your PC". Staff have to click *More info → Run anyway*, which also trains them to click past warnings.
2. **Antivirus** heuristics may quarantine an unknown, unsigned app, especially one that reads files and makes network calls.
3. **IT policy** (if the firm uses one) may block unsigned apps outright.

**Options for the internal stage**

| Option | Cost | Effect | Fit |
|---|---|---|---|
| A. Unsigned | Nil | All three warnings, every install and every update | Pilot on 1–2 machines only |
| B. **Firm self-signed certificate** | Nil | The firm creates its own signing certificate and installs it once on each firm machine as a trusted publisher (a short PowerShell script, or Group Policy if used). After that, VoucherFlow installs and updates with no warnings on firm machines. Outside machines still warn. | **Recommended for stage 1** |
| C. Commercial certificate (OV/EV) or a cloud signing service | Annual fee; identity verification | Trusted on any Windows machine | Only when the tool goes outside the firm |

Decision: **Option B for stage 1.** The build pipeline signs with the firm certificate. The private key lives on one machine (or a hardware token) and never in the repository. The setup script for each firm machine ships with v1.0. Move to Option C when, and if, external distribution starts.

---

## 6. Next step

Share the sibling-tool code (repo or files). Phase 0 starts with the PDF kill test and the TallyPrime spike, because those two decide whether the Rust plan holds unchanged.
