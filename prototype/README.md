# VoucherFlow 0.5.0 beta 1

Beta 1 of the auditor's posting desk for TallyPrime and Zoho Books, for a test with live data. It runs as one Windows program (`VoucherFlow.exe`, about 30 MB with the OCR models) in its own Tauri window, and keeps everything on the PC, encrypted.

## Run it

1. Run `VoucherFlow-0.5.0-beta.1-setup.exe` (per-user install, no admin rights, Start-menu shortcut). Or unzip `VoucherFlow-0.5.0-beta.1-win64.zip` and run the exe from any folder (portable).
2. Double-click `VoucherFlow.exe`.
   - The app opens in its own window (Tauri, using the WebView2 runtime that is part of Windows 10 and 11). No console window opens.
   - If WebView2 is missing, the app opens in a Microsoft Edge app window or the default browser instead.
3. Open S5 and click **Show recovery key**. Write the key down and keep it safe: it is the only way to open the workspaces after Windows is reinstalled.
4. In C1, click **Load demo workspace** to see every screen with sample data. Alternatively, create a client and import your own files in C2.
5. To stop the app, click **Quit**, or close the window.

**Windows SmartScreen warning.** The exe is not code-signed yet, so Windows shows "Windows protected your PC". Click **More info → Run anyway**. For firm-wide use, the plan in docs/02 §5 applies: a self-signed firm certificate first, a commercial certificate later.

**Posting to TallyPrime.** Open the company in TallyPrime and turn on its HTTP server: F1 Help → Settings → Connectivity → Client/Server configuration, set TallyPrime to act as *Server* or *Both*, port 9000. Then use **S2 → Test connection** and **Fetch ledger list**.

## New in 0.5.0 beta 1

| Area | What it does | Where |
|---|---|---|
| Bulk rule proposals | Finds a proposal for every Suspense group, from the nearest classified row or the chart library. Approve, make rules, make global rules or reject many at once. Each proposal shows the rows it covers. | L2 |
| Global and client rules | Firm-wide rules in an encrypted store. Off for a client until switched on. Client rules and memory come first. One global rule can be switched off for one client, copied into a client, or shared from a client. | L5, L1 |
| Ledger suggestions | Every ledger box suggests names: this client's learning first, then the books (Tally list or Zoho chart), then a library of about 400 standard ledgers with Tally group and Zoho account type. The group shown follows the client's books. | Any ledger box; test in L4 |
| Rate-wise ledger map | Maps sales and purchases by GST rate and supply (local, inter-state, export) to ledgers, with rate-wise tax ledgers such as Output CGST 9%. A two-rate invoice posts one line per rate. Firm templates. | P5 |
| Masters before entries | Before posting, VoucherFlow creates every missing ledger: parties with GSTIN and state, sales, purchase and GST duty ledgers. In Zoho: accounts with their type, and parties as contacts. | C3, every posting |
| Filter and rule from filter | A filter box on every list (words, >5000, <500). Bulk set ledger on the rows shown. B1 makes a rule from the filter after you confirm; rules are numbered U0001 by the app. | Every list, B1 |
| New ledger in Suspense groups | Define a ledger with a suggested group and apply it to the group; created in the books before posting. | B2 |
| Statement profiles | A statement that reads cleanly is saved as a profile, such as CB_BKST_V1, and recognised next time. | B4 |
| Client replies to ledgers | The client's reply in the Excel query file gives a ledger suggestion; accept or override. | Q1 |
| Returns into books | GSTR-1 to sales on import; GSTR-2B to purchases in bulk. | C2 |
| Data folder | Default `data` beside the program; any pasted folder, for example a synced drive; one folder per client if wanted. | C1 |
| XML when Tally does not answer | One import file with the masters first and the vouchers after. **Save XML file** in the result. The Tally ledger list can be read from an exported XML file. | Posting result, C3 |

## Where data lives

| What | Where |
|---|---|
| Data folder | `data` beside `VoucherFlow.exe`, or the folder set in C1 (saved in `VoucherFlow.json` beside the exe). Older installs keep using `%LOCALAPPDATA%\VoucherFlow` if it has clients. Below, `<data>` means this folder. |
| One workspace per client and year | `<data>\clients\*.vfw`, or the client's own folder (SQLite, encrypted with SQLCipher AES-256) |
| Global rules and firm ledger-map templates (L5, P5) | `<data>\firm.vfdb` (encrypted with the same key) |
| Bank formats (B4) | `<data>\bank_presets.json` |
| XML and Zoho files written for import | `<data>\outbox\<workspace>\` |
| Files waiting to be imported | `<data>\inbox\<workspace>\` (imported files move to `done\`) |
| Snapshot backups (last 30) | `<data>\backups\<workspace>\` |
| Vendor letters | `<data>\outbox\<workspace>\letters_<time>\` |
| Workspace key, AI key, Zoho secret and refresh token | Windows Credential Manager, target `VoucherFlow/<name>`; never in a file |
| Session details for a second launch | `<data>\instance.json` |

VoucherFlow backs up the workspace before each posting batch. S5 also has **Back up now** and **Restore as a copy**. The audit trail, the posting register and the import register all travel inside the `.vfw` file.

### Custom file formats

| File | What it holds |
|---|---|
| `.vfw` | One client-year workspace (SQLite). |
| `.vfwp` | Working papers: every report in XLSX and PDF, the sign-offs, and a manifest with the SHA-256 of each file. |
| `.vfrules` | Learned rules, with a SHA-256 over the rules. A changed file is refused on import. |
| `.vfq` | Query pack for the client (XLSX). The client types replies; import the file in C2 to record them in Q1. |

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
| Bank entries | B1 statement (with Split), B2 suspense groups, B3 statement checks, B4 bank formats |
| Queries | Q1 |
| Learning rules | L1 rules, L2 proposals, L3 library, L4 learner health |
| Settings | S1 GST portal, S2 Tally, S3 Zoho, S4 AI corner, S5 sign-off & backups |
| Reports | R1–R15: R10 Receipts & Payments, R11 GSTR-1 tables & JSON, R12 3B set-off & tie, R13 ITC schedule & letters, R14 bank auditor flags, R15 bank reconciliation. Every report exports to XLSX and PDF. |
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

## What is built and what is not

**Built:**
- Import of CSV, XLS, XLSX and ODS statements and registers (with HSN, quantity and UQC), GSTR-1, GSTR-1A and GSTR-2B JSON, PDF bank statements with a text layer (also with a password), `.vfrules` and `.vfq`. Inbox folder with **Scan inbox now**.
- Pre-post checker: debits equal credits, IGST against CGST/SGST by state, invoice value within ₹1 (round-off), date inside the FY, GSTIN check digit, ledgers present in Tally, period lock, paired contra rows, and AI or similar-row suggestions not yet confirmed.
- Posting to TallyPrime one voucher per request with an idempotency key; *unknown* results held; outbox fallback. Party masters with GSTIN, state and bill-wise details. **Verify postings** reads each voucher back from Tally.
- Zoho Books API (OAuth refresh token, chart of accounts, journals), with a journal file when the API is not set up or fails.
- GSTR-2B reconciliation P1–P5; R13 ITC schedule (17(5) keyword screen, 180-day test), carry-forward, vendor letters.
- R11 GSTR-1 tables and upload JSON; R12 3B set-off under Rule 88A and the three-way tie.
- Bank: mode, UTR and UPI ID; auditor flags (cash limits and TDS type under the Income-tax Act, 2025, with the 1961 section in brackets; round sums; Sunday); contra pairing; bank book from Tally and R15 BRS.
- Learner: proposals, similar-row suggestions, rule ageing, and masked AI suggestions that a person must confirm. Each AI call is logged.
- S5 sign-off by a second person, period lock, backups, `.vfwp` working papers.
- SQLCipher encryption of workspaces and backups, recovery key, bringing a workspace from another PC.
- OCR of scanned statements (PDF, PNG, JPEG) on the PC with the open-source ocrs engine.
- B4 bank formats; split entries by ledger and cost centre, split rules and split proposals.
- Tauri 2 desktop window.
- S1 data route per client: manual download (default), GSP API (date of API access recorded; no adapter), or automated portal session. The automated session is behind an office switch that is off by default and needs a written-permission reference. The operator types the captcha and any OTP; the password is not stored; R6 shows each file's source.

**Not built yet:**
- Automatic inbox watching (Scan is a click today).
- Roles tied to Windows logins; code signing (needs the firm's certificate); an updater.
- Reverse-charge vouchers: listed and paid in cash in R12, not posted.
- Automated portal session: tested against a stand-in portal only (`tests/fakeportal.py`). The live portal walk is the first real run; page selectors are in `portal_recipe.json` (data folder) so a portal change needs no rebuild.
- Proof in a real TallyPrime company: see `docs/08_Tally_Proof_Kit.md`.

## Security in the prototype

- The server binds to 127.0.0.1 on a random port.
- Every API call needs a session token. The token is passed in the URL fragment, so it never reaches a log.
- The Host header is checked, which blocks DNS rebinding. Cross-origin POSTs are refused.
- A strict Content-Security-Policy is set and fonts are embedded. The app calls out only to an AI provider or Zoho Books that you set up in S3 or S4, over HTTPS. The AI gets masked text only.
- Tally hosts are limited to this PC and private network ranges.
- Secrets go to Windows Credential Manager, never to the workspace or a file.

## Build from source

```bash
cargo test
```

```bash
cargo clippy --all-targets -- -D warnings
```

```bash
cargo deny check licenses bans sources
```

```bash
python3 tests/api_test.py
```

The API test starts the app with stand-ins for Tally (`tests/faketally.py`) and for the AI and Zoho services (`tests/fakeservices.py`), and runs 84 checks. With the app running, `node tests/ui_test.js` opens every screen in a browser. `python3 tools/sbom.py` writes a CycloneDX SBOM. `makensis installer/voucherflow.nsi` builds the installer.

```bash
cargo build --release --target x86_64-pc-windows-gnu
```

Cross-building needs the `x86_64-pc-windows-gnu` Rust target and `gcc-mingw-w64-x86-64`. `build.rs` embeds the fonts from `ui/fonts` into `ui/index.html`.

For local testing, these environment variables are available: `VF_DATA` (data folder), `VF_PORT`, `VF_TOKEN`, and `VF_NO_BROWSER`.

## Licence

MIT. See `LICENSE`, and `THIRD_PARTY_NOTICES.md` for the fonts (OFL, UFL) and the crates.
