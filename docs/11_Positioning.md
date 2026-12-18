# 11 · How VoucherFlow differs from other Tally automation tools

Status date: 17-12-2026. Version 0.5.0 beta 1.

## 1. Answer first

Several products automate bank statements and GST data into Tally, among them Accomation.io, AI Accountant and Tally's own Docs by Ira. Public information on them is thin. G2 describes Accomation.io as a pre-accounting automation platform that integrates with Tally, Saral and Falcon. G2 lists rule-based categorisation of bank statements and an "agentic AI" feature category, but gives no detail. This note does not claim what those products lack. It states what VoucherFlow does, so that the firm can check the differences in a demo.

VoucherFlow is built as an **auditor's desk**, not a bookkeeping service. The design target is evidence an auditor can sign, not speed alone.

## 2. Design choices that set VoucherFlow apart

| Area | VoucherFlow | Question to ask any other tool |
|---|---|---|
| Where client data lives | On the firm's PC, or in a folder the firm chooses. Every workspace is encrypted (SQLCipher AES-256), and the key is in Windows Credential Manager. Nothing is uploaded. | Is client data processed or stored on the vendor's servers? Under which DPDP Act 2023 terms? |
| AI | Off by default. When it is on, names, GSTINs and account numbers are masked. The suggestion is limited to the client's ledger list, a person confirms it, and every call is logged (S4). | Which model sees which data? Can it be turned off? |
| Learning | Explainable rules (U0001…), approved memory, global rules that each client switches on, statement profiles (CB_BKST_V1). Nothing is learned until a person approves it (L2). The learner is scored on this PC (L4). | Can the firm see and edit every rule that touched a client, and measure its accuracy? |
| Audit evidence | A hash-chained audit trail with tamper detection; maker-checker sign-off; period lock; a snapshot before each posting; a posting register with Tally's answer and an idempotency key for each voucher. | Can the firm prove what was posted, by whom, and that the record was not changed? |
| Posting safety | One voucher per request. A repeat is refused. A posting with no clear answer is marked unknown and resolved by read-back. Missing masters are created first, each with its stated group. An XML import file is written when Tally does not answer. | What happens when the Tally connection drops in the middle of a batch? |
| GST work | 2B reconciliation passes with buckets, ITC schedule and vendor letters; GSTR-1 tables and JSON; 3B set-off and a three-way tie; books built from returns. | Are working papers produced, or only entries? |
| Audit flags | Cash limits, TDS-type payments and round sums. Each flag cites the Income-tax Act, 2025, with the 1961 section in brackets (R14). | Does the tool raise audit observations, or only post? |
| Client queries | An Excel query pack. The client replies in it; VoucherFlow suggests a ledger from the reply, and a person accepts or overrides it. | Is the client's explanation kept as evidence beside the entry? |
| Cost and lock-in | One exe under the MIT licence. No subscription or per-voucher fee. Open file formats (.vfw SQLite, XLSX, XML). | What does the firm keep if it stops paying? |

## 3. Where others may be ahead

- **Hosted convenience.** A cloud product needs no installation and can serve many users at once. VoucherFlow is one user per PC until roles by Windows login (1.0).
- **Breadth of AI extraction.** Tools built on large models may read more statement and invoice layouts without set-up. VoucherFlow reads text PDFs, OCR scans and defined formats, and learns layouts as profiles.
- **Straight-through posting.** Some tools read a bank PDF, find the party and its invoices, and create vouchers in Tally while you watch. One example is e1pi, judged from its public page in December 2026; it also settles bills against open invoices (Agst Ref). VoucherFlow chooses to stop for a person before posting, and does not settle bill-wise yet.
- **Proven at scale.** Commercial tools have live users. VoucherFlow beta 1 has not yet posted to a real TallyPrime company. That is the next test (doc 08).

## Sources

- [Accomation.io on G2](https://www.g2.com/products/accomation-io/reviews)
- [Tally Solutions: AI bank statement processing](https://tallysolutions.com/ai-for-business/ai-bank-statement-processing-benefits-and-limitations/)
- [AI Accountant: bookkeeping automation](https://aiaccountant.com/products/bookkeeping-automation)
