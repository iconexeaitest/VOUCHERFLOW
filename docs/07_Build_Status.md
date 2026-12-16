# 07 · Build status at version 0.2.0

Status date: 16-12-2026. Branch `claude/stoic-sagan-4bo00z`. Measured against the v1.0 plan in [01](01_Evaluation_and_Build_Plan.md), with the v2 items in [05](05_Tally_Integration_v2.md) and [06](06_Internal_Agent_Framework.md).

## 1. Answer first

All four modules work end to end at their core: import, check, post and report. They are **not** complete against the v1.0 plan. Of 58 plan items, **26 are built, 9 are partial and 23 are not started**. Version 0.2.0 is a Stage 1 prototype for internal firm use, as agreed. It is not yet a v1.0 release.

Two facts limit what 0.2.0 proves:

- Posting was tested against a stand-in Tally server, not a real TallyPrime company.
- The Windows .exe was built and checked here but not run on Windows. Your test is the first run.

## 2. Summary by area

| Area | Built | Partial | Not started |
|---|---:|---:|---:|
| Platform and security | 4 | 2 | 7 |
| M1 · Import JSON and registers to Tally | 7 | 0 | 5 |
| M2 · GSTR-2B reconciliation | 2 | 2 | 1 |
| M3 · GSTR-1 and GSTR-3B working papers | 2 | 0 | 5 |
| M4 · Bank statement analyser | 4 | 3 | 2 |
| Self-learning and AI | 4 | 1 | 1 |
| Reports, help and tests | 3 | 1 | 2 |
| **Total** | **26** | **9** | **23** |

## 3. Item status

### Platform and security

| Item | Status | Note |
|---|---|---|
| Single Windows .exe in Rust, runs offline | Built | 5.4 MB; imports only Windows system DLLs |
| Local server: 127.0.0.1, session token, Host and Origin checks, CSP, single instance | Built |  |
| Workspace file .vfw (SQLite, one per client and FY) | Built |  |
| Hash-chained audit trail with Verify chain | Built | Tamper test detects the changed entry |
| Desktop shell: Tauri 2 window | Partial | Edge app window today; Tauri planned |
| Workspace encryption (SQLCipher) | Not started |  |
| Roles, maker-checker sign-off, period lock | Not started |  |
| API keys in Windows Credential Manager | Not started | No AI calls are made yet |
| Installer, code signing, updater | Not started | Zip distribution today |
| Snapshot backup before each posting batch | Not started |  |
| Folder watcher for client files | Not started | Manual import in C2 |
| Custom formats .vfrules, .vfwp, .vfq | Not started |  |
| SBOM and licence gate in CI | Partial | THIRD_PARTY_NOTICES.md kept by hand; no CI |

### M1 · Import JSON and registers to Tally

| Item | Status | Note |
|---|---|---|
| Sales and purchase registers: CSV, XLS, XLSX, with rate-line merge | Built |  |
| GSTR-1 JSON sections b2b, cdnr, b2cs | Built |  |
| GSTR-1 JSON sections b2cl, exp, at/atadj, hsn, doc_issue; GSTR-1A | Not started |  |
| Voucher builder for invoices and notes, with 7 pre-post checks | Built |  |
| Post to TallyPrime: one voucher per request, idempotency key, duplicate refusal, unknown result, outbox fallback | Built |  |
| UTF-16 request option and strict office-network host check | Built | New in 0.2.0 |
| Fetch Tally ledger list; create missing ledgers under a chosen group | Built |  |
| Party masters with GSTIN, state and bill-wise details | Not started | v2 item V2-2 |
| Read-back of each voucher from Tally after posting | Not started | v2 item V2-1 |
| Zoho Books journal file export | Built |  |
| Zoho Books API (OAuth, .in region) | Not started |  |
| Proof against a real TallyPrime company | Not started | Tested on a stand-in server only |

### M2 · GSTR-2B reconciliation

| Item | Status | Note |
|---|---|---|
| Passes P1 to P5, AMBIGUOUS, NOT_CAPTURED, VALUE_DIFF buckets | Built |  |
| Decisions: accept, reject, add to purchases, raise query, remark; R3 export | Built |  |
| RCM, ITC blocked u/s 17(5), 180-day unpaid | Partial | RCM shown in R2 and blocked from posting; 17(5) and 180-day not built |
| Carry-forward from earlier periods | Not started |  |
| Vendor follow-up letters | Partial | Queries go to Q1 and export as R5 |

### M3 · GSTR-1 and GSTR-3B working papers

| Item | Status | Note |
|---|---|---|
| R1 GSTR-1 summary by section, type and rate, with document list | Built |  |
| R2 GSTR-3B: 3.1(a), 4A(3), 4A(5), 4B, with ITC per books | Built |  |
| Full GSTR-1 tables: B2CS by POS, HSN, documents issued, amendments | Not started |  |
| GSTR-1 JSON for upload | Not started |  |
| GSTR-3B credit utilisation (s.49, Rule 88A) | Not started |  |
| Three-way tie: books, GSTR-1, GSTR-3B | Not started |  |
| Working-paper bundle .vfwp with sign-off | Not started |  |

### M4 · Bank statement analyser

| Item | Status | Note |
|---|---|---|
| Statement import: CSV, XLS, XLSX with header detection | Built |  |
| Balance continuity, swapped-column detection, repeated rows across imports | Built |  |
| Opening and closing balances; R10 Receipts & Payments with bank reconciliation | Built | New in 0.2.0 |
| Classification: rule, memory, library, Suspense; B2 groups | Built |  |
| PDF statements, password-protected PDFs, OCR | Not started |  |
| Bank presets; UTR and VPA as separate fields | Partial | Reference column read; no VPA field |
| Auditor flags | Partial | Cash receipt of 2 lakh or more is flagged; 40A(3), round-sum, weekend and TDS-like flags not built |
| Contra pairing across banks; BRS against the Tally bank book | Not started |  |
| Client query pack .vfq | Partial | R5 XLSX today |

### Self-learning and AI

| Item | Status | Note |
|---|---|---|
| Corrections to proposals (3 or more, 80% agreement) to approval in L2 | Built |  |
| L4 Learner health: coverage, replay test, precision per rule, conflicts | Built | New in 0.2.0 |
| Rule library, opt-in per client | Built |  |
| Similarity worker, extra features, rule ageing, split proposals | Not started | v2 items F1 to F4 |
| Model worker (cloud or local LLM, masked) | Partial | S4 masking preview only; no calls are sent |
| AI governance controls shown in S4 | Built |  |

### Reports, help and tests

| Item | Status | Note |
|---|---|---|
| R1 to R10 on screen and in XLSX: Arial 14/12 pt, client, user, time, chain head | Built |  |
| H1 Help in ASD-STE100 wording; F1 per screen | Built | New in 0.2.0 |
| PDF summary of reports | Not started |  |
| 21 unit tests; clippy clean | Built |  |
| API scenario and browser (Playwright) tests | Partial | Run each release, but the scripts are not yet in the repository |
| Property tests, golden XML in a real Tally, frozen 1,000-line bank set | Not started |  |

## 4. What changed in 0.2.0

- R10 Receipts & Payments with bank reconciliation, in XLSX.
- Opening and closing balances per bank in B3, written to the audit trail.
- Swapped withdrawal and deposit columns found from the running balance.
- L4 Learner health: an eval that runs on the PC.
- H1 Help in ASD-STE100 wording, opened with F1.
- Optional UTF-16 requests to Tally; strict host check.
- Fixes from the code audit: a crash on non-ASCII GSTIN cells; Re-apply rules could change rows already confirmed in Tally; the Suspense count was overstated; dead code removed.

## 5. Next releases

| Version | Focus | Scope |
|---|---|---|
| 0.2.x | Your Windows test | Fix what your Notepad feedback lists. Move the API and browser test scripts into the repository. |
| 0.3 | Prove Tally | Golden vouchers imported into a real TallyPrime company. Read-back verification (V2-1). Party masters with GST details (V2-2). |
| 0.4 | Returns papers | Full GSTR-1 tables and upload JSON; 3B utilisation; three-way tie. |
| 0.5 | Bank depth | PDF statements and OCR; 40A(3), round-sum and TDS-like flags; contra pairing; BRS against Tally. |
| 0.6 | Learner v2 | Similarity worker, rule ageing and split proposals (F1 to F4); optional masked model worker (F7). |
| 0.7 | Hardening | SQLCipher, roles and sign-off, period lock, backups, installer, code signing, SBOM in CI. |
| 1.0 | Release | All v1.0 plan items closed; reviewer sign-off on two anonymised client periods. |

The order puts proof against real Tally first, because every module posts through it. No week estimates are given here; they follow the Tally proof in 0.3.

## 6. Visual guide

[VoucherFlow_Guide.html](VoucherFlow_Guide.html) shows the workflow, the main mechanisms, every help topic with an example screen, and this status. Open it in a browser.
