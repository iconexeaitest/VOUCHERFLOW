# 07 · Build status at version 0.3.0

Status date: 16-12-2026. Branch `claude/stoic-sagan-4bo00z`. Measured against the v1.0 plan in [01](01_Evaluation_and_Build_Plan.md), with the v2 items in [05](05_Tally_Integration_v2.md) and [06](06_Internal_Agent_Framework.md).

## 1. Answer first

All four modules work end to end at their core: import, check, post and report. Of 58 plan items, **48 are built, 9 are partial and 1 is not started**. Version 0.3.0 is a Stage 1 build for internal firm use, as agreed. It is not yet a v1.0 release.

Two facts limit what 0.3.0 proves:

- Posting was tested against a stand-in Tally server, not a real TallyPrime company.
- The Windows .exe was built and checked here but not run on Windows. Your test is the first run.

## 2. Summary by area

| Area | Built | Partial | Not started |
|---|---:|---:|---:|
| Platform and security | 8 | 4 | 1 |
| M1 · Import JSON and registers to Tally | 11 | 1 | 0 |
| M2 · GSTR-2B reconciliation | 5 | 0 | 0 |
| M3 · GSTR-1 and GSTR-3B working papers | 7 | 0 | 0 |
| M4 · Bank statement analyser | 7 | 2 | 0 |
| Self-learning and AI | 5 | 1 | 0 |
| Reports, help and tests | 5 | 1 | 0 |
| **Total** | **48** | **9** | **1** |

## 3. Item status

### Platform and security

| Item | Status | Note |
|---|---|---|
| Single Windows .exe in Rust, runs offline | Built | 8.1 MB; imports only Windows system DLLs |
| Local server: 127.0.0.1, session token, Host and Origin checks, CSP, single instance | Built |  |
| Workspace file .vfw (SQLite, one per client and FY) | Built |  |
| Hash-chained audit trail with Verify chain | Built | Tamper test detects the changed entry |
| Desktop shell: Tauri 2 window | Partial | Edge app window; Tauri not started |
| Workspace encryption (SQLCipher) | Not started | Needs a vendored OpenSSL build for MinGW |
| Roles, maker-checker sign-off, period lock | Partial | S5: reviewer must differ from preparer; lock blocks posting. Roles are by name, not by login |
| API keys in Windows Credential Manager | Built | New in 0.3.0; also Zoho secret and refresh token |
| Installer, code signing, updater | Partial | Per-user NSIS installer built; no code signing or updater |
| Snapshot backup before each posting batch | Built | New in 0.3.0; keeps 30; restore as a copy |
| Folder watcher for client files | Partial | Inbox folder with Scan now; no background watcher |
| Custom formats .vfrules, .vfwp, .vfq | Built | New in 0.3.0; SHA-256 checks on .vfrules and .vfwp |
| SBOM and licence gate in CI | Built | cargo-deny and CycloneDX SBOM; CI workflow in .github |

### M1 · Import JSON and registers to Tally

| Item | Status | Note |
|---|---|---|
| Sales and purchase registers: CSV, XLS, XLSX, with rate-line merge | Built | HSN, quantity and UQC columns read |
| GSTR-1 JSON sections b2b, cdnr, b2cs | Built |  |
| GSTR-1 JSON sections b2cl, exp, at/atadj, hsn, doc_issue; GSTR-1A | Built | New in 0.3.0, with amendment sections |
| Voucher builder for invoices and notes, with pre-post checks | Built | Lock date, paired rows and unconfirmed suggestions now blocked |
| Post to TallyPrime: one voucher per request, idempotency key, duplicate refusal, unknown result, outbox fallback | Built |  |
| UTF-16 request option and strict office-network host check | Built |  |
| Fetch Tally ledger list; create missing ledgers under a chosen group | Built |  |
| Party masters with GSTIN, state and bill-wise details | Built | New in 0.3.0; outbox XML when Tally is offline |
| Read-back of each voucher from Tally after posting | Built | New in 0.3.0; also resolves unknown results |
| Zoho Books journal file export | Built |  |
| Zoho Books API (OAuth, .in region) | Built | New in 0.3.0; tested on a stand-in, not a live Zoho org |
| Proof against a real TallyPrime company | Partial | Golden XML and proof kit in docs/08; your import is the proof |

### M2 · GSTR-2B reconciliation

| Item | Status | Note |
|---|---|---|
| Passes P1 to P5, AMBIGUOUS, NOT_CAPTURED, VALUE_DIFF buckets | Built |  |
| Decisions: accept, reject, add to purchases, raise query, remark; R3 export | Built |  |
| RCM, ITC blocked u/s 17(5), 180-day unpaid | Built | R13; 17(5) is a keyword screen for review, not a decision |
| Carry-forward from earlier periods | Built | R13 carry-forward sheet |
| Vendor follow-up letters | Built | R13 Write vendor letters |

### M3 · GSTR-1 and GSTR-3B working papers

| Item | Status | Note |
|---|---|---|
| R1 GSTR-1 summary by section, type and rate, with document list | Built |  |
| R2 GSTR-3B: 3.1(a), 4A(3), 4A(5), 4B, with ITC per books | Built |  |
| Full GSTR-1 tables: B2CS by POS, HSN, documents issued, amendments | Built | R11 |
| GSTR-1 JSON for upload | Built | Offline-tool layout; check in the GST offline tool before upload |
| GSTR-3B credit utilisation (s.49, Rule 88A) | Built | R12; property-tested |
| Three-way tie: books, GSTR-1, GSTR-3B | Built | R12; 3B figures typed from the filed return |
| Working-paper bundle .vfwp with sign-off | Built | S5 |

### M4 · Bank statement analyser

| Item | Status | Note |
|---|---|---|
| Statement import: CSV, XLS, XLSX with header detection | Built |  |
| Balance continuity, swapped-column detection, repeated rows across imports | Built |  |
| Opening and closing balances; R10 Receipts & Payments with bank reconciliation | Built |  |
| Classification: rule, memory, library, Suspense; B2 groups | Built |  |
| PDF statements, password-protected PDFs, OCR | Partial | Text and password PDFs read; scanned PDFs need OCR, not built |
| Bank presets; UTR and VPA as separate fields | Partial | Mode, UTR and UPI ID fields built; no per-bank presets |
| Auditor flags | Built | 40A(3), 269ST, 269SS, round sums, Sunday, TDS thresholds; R14 |
| Contra pairing across banks; BRS against the Tally bank book | Built | R14 and R15 |
| Client query pack .vfq | Built | Export and reply import |

### Self-learning and AI

| Item | Status | Note |
|---|---|---|
| Corrections to proposals (3 or more, 80% agreement) to approval in L2 | Built |  |
| L4 Learner health: coverage, replay test, precision per rule, conflicts | Built |  |
| Rule library, opt-in per client | Built |  |
| Similarity worker, extra features, rule ageing, split proposals | Partial | Similarity and ageing built; split proposals not built |
| Model worker (cloud or local LLM, masked) | Built | New in 0.3.0; masked prompt, ledger allow-list, person confirms, every call logged |
| AI governance controls shown in S4 | Built |  |

### Reports, help and tests

| Item | Status | Note |
|---|---|---|
| R1 to R15 on screen and in XLSX: Arial 14/12 pt, client, user, time, chain head | Built | R11 to R15 new in 0.3.0 |
| H1 Help in ASD-STE100 wording; F1 per screen | Built | Topics for R11 to R15 and S5 added |
| PDF summary of reports | Built | Export PDF on every report |
| 37 unit, property and golden tests; clippy clean | Built |  |
| API scenario and browser (Playwright) tests | Built | 68 API checks and a 36-screen walk, in tests/ |
| Property tests, golden XML in a real Tally, frozen 1,000-line bank set | Partial | Property and frozen set built; golden XML not yet imported in a real Tally |

## 4. What changed in 0.3.0

- GST: R11 GSTR-1 tables and upload JSON; R12 3B set-off (Rule 88A) and three-way tie; R13 ITC schedule (17(5), 180 days), carry-forward and vendor letters. GSTR-1 import reads all sections, amendments and GSTR-1A.
- Bank: PDF statements (text and password); mode, UTR and UPI ID; auditor flags; contra pairing; bank book from Tally and R15 BRS.
- Tally: party masters with GST details; read-back verification; golden XML tests.
- Zoho Books API (OAuth) with file fallback.
- Learner: similar-row suggestions, rule ageing, masked AI suggestions that a person must confirm.
- Control: S5 sign-off by a second person, period lock, snapshot backups, .vfwp working papers, .vfrules and .vfq files, inbox folder, PDF on every report.
- Supply chain: keys in Windows Credential Manager, cargo-deny, SBOM, CI workflow, per-user installer.

## 5. Next releases

| Version | Focus | Scope |
|---|---|---|
| 0.3.x | Your Windows test | Run the full app on Windows. Import the golden XML into a TallyPrime test company (docs/08). Fix what your Notepad feedback lists. |
| 0.4 | Remaining partials | OCR for scanned PDFs; per-bank presets; split proposals; background folder watcher. |
| 0.5 | Hardening | SQLCipher; roles by Windows login; code signing and updater; Tauri shell. |
| 1.0 | Release | All plan items closed; reviewer sign-off on two anonymised client periods. |

The order puts proof against real Tally first, because every module posts through it. No week estimates are given here; they follow the Tally proof in 0.3.

## 6. Visual guide

[VoucherFlow_Guide.html](VoucherFlow_Guide.html) shows the workflow, the main mechanisms, every help topic with an example screen, and this status. Open it in a browser.
