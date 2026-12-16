# VoucherFlow prototype 0.2.0

A working prototype of the auditor's posting desk for TallyPrime. It runs as one Windows program (`VoucherFlow.exe`, about 5 MB) and keeps everything on the PC.

## Run it

1. Unzip `VoucherFlow-0.2.0-win64.zip` into any folder.
2. Double-click `VoucherFlow.exe`.
   - A small console window opens and stays open while you work.
   - The app opens in a Microsoft Edge app window, or in your default browser if Edge is not installed.
3. In C1, click **Load demo workspace** to see every screen with sample data. Alternatively, create a client and import your own files in C2.
4. To stop the app, click **Quit**, or close the console window.

**Windows SmartScreen warning.** The exe is not code-signed yet, so Windows shows "Windows protected your PC". Click **More info → Run anyway**. For firm-wide use, the plan in docs/02 §5 applies: a self-signed firm certificate first, a commercial certificate later.

**Posting to TallyPrime.** Open the company in TallyPrime and turn on its HTTP server: F1 Help → Settings → Connectivity → Client/Server configuration, set TallyPrime to act as *Server* or *Both*, port 9000. Then use **S2 → Test connection** and **Fetch ledger list**.

## Where data lives

| What | Where |
|---|---|
| One workspace per client and year | `%LOCALAPPDATA%\VoucherFlow\clients\*.vfw` (SQLite) |
| XML and Zoho files written for import | `%LOCALAPPDATA%\VoucherFlow\outbox\<workspace>\` |
| Session details for a second launch | `%LOCALAPPDATA%\VoucherFlow\instance.json` |

To back up a client, copy its `.vfw` file. The audit trail, the posting register and the import register all travel inside it.

## Guide and build status

- `docs/VoucherFlow_Guide.html`: a visual guide with the workflow, the main mechanisms, every help topic and the build status. Open it in a browser.
- `docs/07_Build_Status.md`: what is built, partial and not started against the v1.0 plan.
- To rebuild both after a change: `python3 docs/guide_src/build.py` from the repository root.

## Screens

The menu runs in this order:

| Group | Screens |
|---|---|
| Client data | C1 clients, C2 import inbox, C3 ledger map |
| Posting | P1 sales, P2 purchases, P3 GSTR-2B reconciliation, P4 GSTR-1 & 3B working |
| Bank entries | B1 statement, B2 suspense groups, B3 statement checks |
| Queries | Q1 |
| Learning rules | L1 rules, L2 proposals, L3 library, L4 learner health |
| Settings | S1 GST portal, S2 Tally, S3 Zoho, S4 AI corner |
| Reports | R1–R10 (R10 Receipts & Payments) |
| Help | H1 how to use VoucherFlow (F1 opens the topic for the current screen) |

Press Ctrl+K to jump to any screen by reference or name.

## Audit trail reports

| Report | Answers |
|---|---|
| **R6 Import register** | What came into VoucherFlow, when, and from whom. It shows the file name, the SHA-256 of the exact file, rows read and skipped, the balance check, and how many of the batch's records are now posted. |
| **R7 Posting register** | Every attempt to post or export: who and when, the target, voucher type, reference, party, amount, and the status (posted, rejected, blocked, duplicate, unknown, exported). It also holds Tally's own answer (created, altered, errors, line error), the voucher XML hash, the idempotency key, and the outbox file name and hash. |
| **R8 Completeness** | Per batch: imported, posted to Tally, exported, rejected, blocked, unknown and never attempted, by count and value. A second sheet lists every record not in Tally, with the last reason. |
| **R9 Audit trail** | Every action, hash-chained. **Verify chain** recomputes the chain and names the first entry that was altered. |
| **R10 Receipts & Payments** | For each bank: A opening, B receipts and C payments by ledger, D closing = A + B − C. Each closing is compared with the balance on the bank statement; a difference shows in red. Cash column from contra entries only (not a cash book). Opening balances are set in B3, or taken from the first statement row. |

Every XLSX export uses Arial, with 14 pt headings and 12 pt body text. Each sheet carries the client, GSTIN, FY, the user, the time, and the head hash of the audit chain. The export itself is written to the audit trail with its own SHA-256.

**Using them in a dispute.** "That entry was never passed": R6 proves the record was imported, and R7 shows Tally's answer, either CREATED 1 or the exact rejection. "It was passed twice": VoucherFlow refuses to send a voucher whose idempotency key is already posted, and R7 records the refused attempt as `duplicate`.

## What is real and what is not, in this prototype

**Real:**
- Import of CSV, XLS, XLSX and ODS bank statements and sales or purchase registers, with header detection by synonyms. GSTR-2B and GSTR-1 JSON are read as well.
- Bank balance-continuity check, and a repeat-import check by file hash.
- Pre-post checker:
  - debits equal credits, to the paisa;
  - IGST against CGST/SGST by state;
  - invoice value equals taxable value plus tax, within ₹1, with any difference posted to round-off;
  - date inside the FY;
  - GSTIN check digit;
  - ledgers present in Tally, once the ledger list has been fetched.
- Posting to TallyPrime one voucher per request, with Tally's answer parsed. Already-posted vouchers are refused. A timeout is held as *unknown* until someone resolves it. If Tally cannot be reached, the vouchers go to the outbox.
- GSTR-2B reconciliation passes P1–P5. A key shared by two rows is marked *ambiguous* and never guessed. A P5 match is only proposed.
- Bank classification in the order rule → memory → library → Suspense. Short keywords match whole words only.
- The learner: three or more consistent corrections create a proposal, and a person approves it.
- Queries, reports, XLSX export, the hash-chained audit trail, and the redaction preview.

**Not built yet:**
- Zoho Books API: S3 writes a journal file instead.
- Cloud or local AI calls: S4 stores the choice and shows the masking, but sends nothing.
- PDF and OCR import.
- Reverse-charge vouchers: listed, not posted.
- GST portal automation: gated off by design.
- Workspace encryption (SQLCipher) and keys in Windows Credential Manager: planned for the product build.

## Security in the prototype

- The server binds to 127.0.0.1 on a random port.
- Every API call needs a session token. The token is passed in the URL fragment, so it never reaches a log.
- The Host header is checked, which blocks DNS rebinding. Cross-origin POSTs are refused.
- A strict Content-Security-Policy is set, and the app makes no external requests: fonts are embedded.
- Tally hosts are limited to this PC and private network ranges.
- No secret is stored anywhere.

## Build from source

```bash
cargo test
```

```bash
cargo build --release --target x86_64-pc-windows-gnu
```

Cross-building needs the `x86_64-pc-windows-gnu` Rust target and `gcc-mingw-w64-x86-64`. `build.rs` embeds the fonts from `ui/fonts` into `ui/index.html`.

For local testing, these environment variables are available: `VF_DATA` (data folder), `VF_PORT`, `VF_TOKEN`, and `VF_NO_BROWSER`.

## Licence

MIT. See `LICENSE`, and `THIRD_PARTY_NOTICES.md` for the fonts (OFL, UFL) and the crates.
