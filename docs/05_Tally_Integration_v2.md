# 05 · Tally integration: library survey and v2 plan

Status: research done December 2026. Two items are already built into 0.1.x (marked **Built**). The others are scheduled for v2.

## 1. Question

A list of Python and Rust libraries for Tally, written by CAs, circulates as "excellent". Can VoucherFlow embed them?

## 2. Short answer

Do not embed any of them as a dependency. Take the capabilities, and build each one natively in Rust from Tally's own documentation. The reasons:

| Reason | Detail |
|---|---|
| Runtime | VoucherFlow is one Windows .exe. A Python library needs a Python runtime in the installer, which adds 30–60 MB and a second patch surface. |
| Licence | One candidate is LGPL-3. Several have licences we could not confirm from the repository page. MIT distribution needs every embedded component to be permissive, with the notice kept. |
| Maturity | The only Rust crate published five versions in one day and has about 170 downloads. It is too early for a posting path that clients rely on. |
| Coverage | VoucherFlow already does the core of what these libraries do: XML envelopes, Tally's response parsing, the ledger and company lists, and UTF-16 response decoding. |
| Control | Posting is the highest-risk step. Idempotency keys, "unknown" handling and the audit chain must stay inside our own code. |

## 3. What was found

### Rust

| Crate | Version / licence | Finding | Decision |
|---|---|---|---|
| `tallyprime-sdk` (labs-infinitum) | 0.2.1, Apache-2.0, all releases on 08-08-2026, about 170 downloads | Typed masters, vouchers and reports over XML/HTTP. Pulls `reqwest` 0.12 (async, tokio), `quick-xml` 0.31, `thiserror`. | Do not depend on it. Read its type model for ideas only. Look at it again when it has a release history. |
| `quick-xml` | 0.42, MIT | Fast XML reader and writer with serde support. | Candidate for v2 typed parsing of Tally responses (item V2-6). |
| `odbc-api` | 30.1, MIT | ODBC client. Works with the Tally ODBC driver on Windows. | Candidate for the v2 read-only path (item V2-4). |
| `encoding_rs` | 0.8, (Apache-2.0 OR MIT) AND BSD-3-Clause | Full character-set conversion. | Not needed. The standard library encodes UTF-16 itself. |

The crate name in the screenshot, `tallyprime_sdk`, matches `tallyprime-sdk` on crates.io (Rust treats `-` and `_` as the same name).

### Python (for principles only)

| Project | Licence (as listed) | What it does |
|---|---|---|
| jumpfast-tech/tallyprime-api | not confirmed | Typed client for the HTTP/XML gateway: ledgers and vouchers. |
| `tally-integration` (PyPI) | MIT | Toolkit for Tally's XML API. |
| aadil-sengupta/Tally.Py | not confirmed | Helper functions and XML request templates. Last updated more than a year ago. |
| scidecs/odoo-tally | LGPL-3 | Odoo 18 connector over the XML gateway. |
| prajwalr1008/Tally-Automation | not confirmed | Scripts: ledger creation, payment and receipt vouchers. |
| padantubalak/tally-xml-bridge | not confirmed | Command-line tool: bank CSV and GST data to Tally XML. |
| hareshhemani/TallyDataX | MIT | Data extractor over XML/TDL on port 9000, with Excel reports. |

None of these does something that VoucherFlow cannot do natively. Two ideas are worth taking: a typed model of masters (from the SDKs) and bulk extraction for reports (from TallyDataX).

### Tally's own interfaces

| Interface | Source | Use in VoucherFlow |
|---|---|---|
| XML over HTTP, port 9000 | Tally developer reference | In use since 0.1.0. |
| JSON over HTTP (TallyPrime 7.0+) | Tally help: "Integration using JSON"; JSONEx is new in 7.0 | v2, item V2-3. Request headers documented: `tallyrequest` (Import / Export / Execute), `type` (Object / Collection / Data / Function), `id`, `content-type: application/json`, `version: 1`. |
| ODBC (read only) | Tally ODBC driver | v2, item V2-4. |
| Known gotcha | Tally help | In 7.0 imports, currency abbreviations such as AED or SAR are not recognised; use the symbol or entity code. |

## 4. Built in this release

| Item | What changed | Test |
|---|---|---|
| **Built** · UTF-16LE requests | S2 has a new setting, **Request encoding**: UTF-8 (default) or UTF-16 (Tally's default). UTF-16 sends a byte-order mark and the `charset=utf-16` header. Responses were already decoded in both forms. | `utf16_body_has_bom_and_round_trips`; a live run against a stand-in server gave the same result in both encodings (9 posted, 2 rejected, 1 blocked). |
| **Built** · Strict host check | The old check accepted any host that started with `10.` or `172.`, so `10.evil.com` and public `172.217.x.x` passed. The host must now be `localhost` or a loopback or private IPv4 address. | `host_check_is_strict` |

## 5. v2 work items

| # | Item | Why | Done means |
|---|---|---|---|
| V2-1 | **Read-back verification.** After each post, VoucherFlow asks Tally for the voucher by number and date (a TDL collection), and records Tally's MASTERID and GUID in R7. | Closes most "unknown" results without a person, and gives proof for disputes. | An "unknown" post is resolved automatically when the voucher is in Tally; R7 shows MASTERID. |
| V2-2 | **Master push with GST details.** Create ledgers with the right parent group, GSTIN, state and registration type. | Today, ledger creation sets only the name and the parent. | A party ledger created from P1 shows the GSTIN in Tally. |
| V2-3 | **JSON transport for TallyPrime 7.0+.** Probe the version once and use JSON when it is available. Keep XML as the fallback and as the export format. | Less escaping, and typed errors. | The same voucher set gives the same Tally result in XML and JSON. |
| V2-4 | **ODBC read path (optional).** Read the trial balance, ledger balances and the Day Book through `odbc-api`. | Fast reads for R8 and R10 without the XML server. | R10 shows "as per Tally" next to "as per bank" for each bank ledger. |
| V2-5 | **Day Book pull for completeness.** Compare R8 with what Tally holds for the period. | Finds vouchers posted outside VoucherFlow, or deleted in Tally. | R8 has a "Tally only" section. |
| V2-6 | **Typed responses.** Parse Tally's replies with `quick-xml` into structs, in place of regular expressions. | Fewer edge cases with nested tags and entities. | All current response tests pass on the typed parser. |

Rules for all items: no new dependency without a licence check in THIRD_PARTY_NOTICES.md; no network host outside loopback or the private ranges; each post stays one voucher per request with its idempotency key.

## 6. Sources

- crates.io: [tallyprime-sdk](https://crates.io/crates/tallyprime-sdk), [odbc-api](https://crates.io/crates/odbc-api), [quick-xml](https://crates.io/crates/quick-xml), [encoding_rs](https://crates.io/crates/encoding_rs)
- Tally help: [Integration using JSON](https://help.tallysolutions.com/tally-prime-integration-using-json-1/), [Integration methods and technologies](https://help.tallysolutions.com/integration-methods-and-technologies/), [TallyPrime 7.0 release notes](https://help.tallysolutions.com/tally-prime/release-notes-tallyprime-7/), [XML integration](https://help.tallysolutions.com/developer-reference/integration-capabilities/method-specific-integration/xml/)
- GitHub: [jumpfast-tech/tallyprime-api](https://github.com/jumpfast-tech/tallyprime-api), [aadil-sengupta/Tally.Py](https://github.com/aadil-sengupta/Tally.Py), [scidecs/odoo-tally](https://github.com/scidecs/odoo-tally), [prajwalr1008/Tally-Automation](https://github.com/prajwalr1008/Tally-Automation), [padantubalak/tally-xml-bridge](https://github.com/padantubalak/tally-xml-bridge), [hareshhemani/TallyDataX](https://github.com/hareshhemani/TallyDataX); PyPI [tally-integration](https://libraries.io/pypi/tally-integration)

Licences marked "not confirmed" came from search results only. Read each repository's LICENSE file before using any idea that goes beyond general principles.

## 7. Status at 0.3.0

- **V2-1 read-back: built.** S2 **Verify postings** and R7 **Verify with Tally** read vouchers with an inline TDL collection over the posting date range. A posted voucher not found returns to *unknown*; an unknown one found becomes *confirmed posted*.
- **V2-2 party masters: built.** GSTIN, state, registration type and bill-wise, written with both the current and the older GST tags. If Tally is offline, the XML goes to the outbox.
- **Bank book pull and BRS: built** (R15).
- **Golden XML: built** for purchase, sales and bank payment. Proof in a real company: see [08](08_Tally_Proof_Kit.md).
