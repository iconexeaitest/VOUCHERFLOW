# 04 · Screens P1 to R10 and the audit-trail reports

This document covers the prototype 0.1.0 build (`prototype/`). The screenshots in `design/app_*.png` were taken from the running program using the demo workspace. They are not mock-ups.

## 1. Audit-trail reports added (R6, R7, R8)

| Ref | Report | Source of truth | Dispute it settles |
|---|---|---|---|
| R6 | Import register | `import_batch`: user, time, file name, SHA-256 of the file bytes, rows read and skipped, checks | "We never gave you that file", "the figures were different". The hash ties the batch to the exact file. |
| R7 | Posting register | `posting`, one row per attempt: target, voucher type, reference, party, amount, status, Tally's CREATED/ALTERED/ERRORS and line error, voucher XML SHA-256, idempotency key, outbox file and hash | "The entry was never passed" or "it was passed twice" |
| R8 | Completeness statement | imported records against their latest posting status, by batch; second sheet lists every record not in Tally with the last reason | "What is still pending as at today?" |

**Status values in R7:**

| Status | Meaning |
|---|---|
| `posted` | Tally answered CREATED or ALTERED with no errors. |
| `rejected` | Tally answered with errors; the line error is kept. |
| `blocked` | VoucherFlow's checker refused the voucher; nothing was sent. |
| `duplicate` | The idempotency key was already posted; nothing was sent. |
| `unknown` | No clear answer from Tally. The voucher cannot be re-sent until a person records `confirmed_posted` or `confirmed_not_posted`, with a note of how they checked. |
| `exported` | Written to an XML or Zoho file instead of being posted. |

Every R7 and R8 export is itself logged, with its SHA-256, in the hash-chained audit trail (R9).

## 2. Screens, in menu order

| Ref | Screen | Key elements |
|---|---|---|
| C1 | Clients | Workspace cards, one `.vfw` per client and year. New client with GSTIN check digit. Demo workspace. |
| C2 | Import inbox | Type selector, bank ledger name, drop zone. Per-file result with skipped rows. Repeat files refused by hash. Swapped withdrawal and deposit columns detected from the running balance; the user chooses to swap or import as read. Batch table. |
| C3 | Ledger map | Default ledgers. Ledgers used in this workspace against the Tally list. Create the missing ones in Tally under a chosen group. |
| P1 | Sales | Tabs: To post, Blocked or rejected, Posted or exported, All. Tick column (✓ posted, ⇢ exported, ✕ rejected or blocked, ? unknown). Frozen panes: row, tick and date on the left; invoice value on the right. Tax-head columns move to the evidence panel as a group. Evidence panel: source row, Tally's answer, the voucher that will be posted (Dr and Cr legs), checks, idempotency key, corrections, query. |
| P2 | Purchases | Same as P1, with the purchase voucher: purchase and input tax Dr, supplier Cr. 2B-only invoices arrive here from P3. |
| P3 | GSTR-2B reconciliation | Tabs for each result. Columns for books against 2B number, date and tax, the pass, and tax difference frozen right. Evidence panel compares the two sides field by field, with differences in red. Actions: accept, reject, add to purchases, raise query, working-paper remark. |
| P4 | GSTR-1 & 3B working | R1 and R2 shown inline. |
| B1 | Bank statement | Balance frozen right and always visible. Basis column. Flags. Set ledger and teach. Rows in Suspense cannot be posted. |
| B2 | Suspense groups | Suspense rows grouped by counterparty words; one ledger for a whole group. |
| B3 | Statement checks | Opening and closing balance per bank (edit, audit-logged; opening checked against the first row). Balance continuity per batch, flagged rows. |
| Q1 | Query register | Raised from P1–B2. Reply and status. Export R5. |
| L1 | Rules | Back-test before saving: rows hit and rows that disagree. Priority. Switch off. |
| L2 | Proposals | Support and override counts. Approve as memory, make it a rule, or reject. |
| L3 | Rule library | Off by default for each client. |
| L4 | Learner health | Coverage by basis, replay test on rows a person classified, precision per rule, conflicting corrections. Runs on the PC; no AI call. |
| S1 | GST portal | Manual download only; automation gated with the reason stated. |
| S2 | Tally connection | Host limited to the PC or a private IPv4 address. Request encoding UTF-8 or UTF-16. Test, fetch ledgers, tolerances, posting behaviour stated. |
| S3 | Zoho connection | States plainly that a file is written and no API call is made. |
| S4 | AI corner | Off, Local or Cloud masked. Any provider. Masking preview and control list (G1–G11) appear once AI is switched on. |
| R1–R10 | Reports | On-screen table, export to XLSX, metadata line with the audit-chain head. R10 is the Receipts and Payments statement with bank reconciliation. |
| H1 | Help | One topic per screen group, in ASD-STE100 wording, with a drawn example screen. F1 opens the topic for the current screen. |

## 3. Behaviour verified in this build

- **Demo data** is built to exercise each reconciliation pass:
  - P1 with a normalised number (SLC/0108 against SLC/108);
  - P2 on PAN where the state code differs;
  - P3 with an 8-day date gap;
  - P5 with transposed digits, proposed only;
  - a duplicate book entry, marked AMBIGUOUS;
  - only-in-2B and only-in-books invoices;
  - a value difference.
- **Posting against a Tally stand-in:**
  - 9 vouchers posted;
  - 2 rejected, with the line error kept;
  - 1 blocked (invoice value differs by ₹1,000);
  - a re-post gave 9 `duplicate`, so nothing was sent twice;
  - with Tally stopped, the vouchers went to the outbox as `exported`;
  - when Tally did not answer, the record was held as `unknown`, the re-post was refused, and the record was resolved with a note.
- **Audit chain:** an edit made directly in the database was detected at the exact entry.
- **Unit tests:** 17 pass. They cover Dr = Cr, input tax debited on purchases, credit-note reversal, round-off, the reconciliation passes, refusing to guess, the short-keyword boundary rule, and dates and amounts.
- **Browser check:** all 27 screens load with no JavaScript errors. At 1180 px wide the evidence panel folds away, so Payment, Receipt and Balance stay visible.

## 4. Not verified here

- The Windows `.exe` was cross-compiled and imports only standard Windows DLLs. It could not be run in this build container, because Wine fails there for every program. First launch on a Windows PC is the outstanding check.
- Posting was tested against a stand-in for TallyPrime's HTTP server, not TallyPrime itself. Phase 0 must post the demo vouchers into a scratch company in TallyPrime and compare the Day Book with R7.

## 5. Added in 0.3.0

| Screen | Purpose |
|---|---|
| S5 Sign-off & backups | Maker-checker sign-off (reviewer differs from preparer), period lock, snapshot backups, `.vfwp` and `.vfrules` downloads |
| R11 GSTR-1 tables & JSON | Sections, documents, B2CS by POS and rate, HSN (B2B and B2C), documents issued, amendments; upload JSON per month |
| R12 3B set-off & tie | Liability and ITC, Rule 88A set-off, tie of books with GSTR-1 imported and GSTR-3B as filed |
| R13 ITC schedule & letters | 17(5) keyword screen, 180-day test, carry-forward, vendor letters |
| R14 Bank auditor flags | Cash limits and TDS type (TDS contractors, TDS prof fee 10% / 2%, rent, commission) cited to the Income-tax Act, 2025 with the 1961 section in brackets; round sums; Sunday cash or cheque; contra pairs; modes; section map |
| R15 Bank reconciliation | Statement against the bank book read from Tally; unmatched items |

Every report now has **Export PDF** next to **Export XLSX**. R7 has **Verify with Tally**. C2 reads PDF statements and has an inbox folder. B1 shows mode, UTR, UPI ID and flags, and offers similar-row and AI suggestions that a person confirms.
