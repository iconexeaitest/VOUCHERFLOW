# 10 · Components: Rust and Python

Status date: 17-12-2026. Version 0.5.0 beta 1.

## 1. Answer first

- **Rust** is the language of the product. It runs the window, the local server, the database, the Tally and Zoho links, and every report.
- **Python** is a helper language. It runs tests, stand-in servers, build tools and the guide builder.
- **What ships:** one Windows exe, built from Rust. The screen (`ui/index.html`) is embedded in the exe at build time.
- **What does not ship:** all Python files. The exe contains no Python. The user does not install Python.
- **Why this split:** Rust gives one small exe with no extra runtime. Python is quick to write for checks and tools, so it stays outside the product.

## 1a. Rust and Python split at a glance

| Portion | Language | Lines (approx) | Why this language |
|---|---|---|---|
| User interface host and window. The page itself is HTML and JavaScript, embedded in the Rust exe | Rust (host); HTML/JS (page) | 1,400 | The exe opens the window. The screen is web code, so it runs inside WebView2. |
| Local server and routes | Rust | 1,000 | One small exe. Listens on 127.0.0.1 only, with a session token. |
| Import and parsing (registers, GST JSON, bank CSV/XLS/PDF, OCR) | Rust | 2,000 | Money is integer paise. Exact parsing needs no runtime. |
| Classification and learning (rules, memory, global rules, suggestions) | Rust | 1,950 | Core logic works on the encrypted workspace. |
| Tally and Zoho posting and masters | Rust | 1,300 | Builds TallyPrime XML and calls Zoho Books from the same exe. |
| Reports (XLSX, PDF) | Rust | 300 | Writes the reports the user keeps, with the audit-chain head hash. |
| Encryption and audit trail | Rust | 400 | Keys and hash chains stay in the product, with no extra runtime. |
| API scenario tests | Python | 500 | Quick to write. Runs on a developer PC or in CI only. |
| Stand-in Tally, Zoho and portal servers | Python | 200 | Test doubles. Never shipped. |
| Build tools (SBOM, test data) | Python | 50 | Short scripts run by developers and CI. |
| Guide builder | Python | 150 | Builds the guide from text. Not part of the product. |

- **What ships:** one Windows exe built from Rust. It embeds the screen (`ui/index.html`).
- **What never ships:** all Python files. The user installs no Python.
- **Why not all Python:** Python would need its own runtime on every PC, so the product stays in Rust.

Four Rust files span several rows and are not counted above: `main.rs` (about 2,300 lines: routes, import, posting, reports), `portal.rs` (about 900: the switchable GST portal session), `recon.rs` (about 250: GSTR-2B reconciliation passes) and `itref.rs` (about 50: Income-tax Act citations for auditor flags). Line counts are approximate.

## 2. How the parts connect

```
Tauri window (WebView2)
   -> tiny_http server on 127.0.0.1 (random port, session token)
      -> route()  in main.rs, v3.rs, v5.rs, portal.rs
         -> modules (parse, classify, recon, gst, bankx, split, tally, ai, ...)
            -> SQLCipher workspace (one .vfw file per client)
            -> TallyPrime (XML over HTTP)
            -> Zoho Books (HTTPS API)
            -> GST portal (only if the office switch is ON)
```

Every call carries a session token. The server checks the Host header. Nothing listens on the network.

## 3. Rust modules (`prototype/src`)

| Module | Job | Main functions | Talks to |
|---|---|---|---|
| `main.rs` | Starts the server and window. Holds the routes, import, reports R1–R10 and the demo data. | `main`, `route`, `open_window`, `import`, `post`, `recon_run`, `learn`, `reclassify`, `demo`, `machine_key` | All modules; the window |
| `v3.rs` | Routes added in 0.3 and 0.4: backups, inbox folder, custom file formats, sign-off, period lock, party masters, read-back, bank book, GST paper actions. | `route`, `backup`, `scan_inbox`, `export_rules`, `import_rules`, `export_vfq`, `import_vfq`, `locked`, `r15` | Workspace, Tally, Zoho, AI |
| `db.rs` | Workspace schema, migrations, SQLCipher keys, hash-chained audit table. | `open`, `open_with_key`, `set_key`, `export_to`, `encrypt_in_place`, `audit`, `verify_chain`, `meta_get` | Workspace file |
| `parse.rs` | Reads Excel, CSV and JSON files. Money is integer paise. Finds columns by header words. | `read_table`, `find_header`, `read_bank`, `amt`, `date`, `gstin_ok`, `pan_of`, `check` | Files on disk |
| `classify.rs` | Puts a bank narration into a ledger. Order: override, client rules, memory, library rules, Suspense. | `resolve`, `clean`, `matches`, `memory_key`, `direction_ok` | Workspace rules |
| `bankx.rs` | Bank depth: payment mode, UTR, UPI ID, auditor flags, contra pairing, similarity suggester, rule ageing. | `mode_utr`, `flags`, `pair_contra`, `suggest_similar`, `age_rules`, `r14` | Workspace |
| `split.rs` | Splits one bank row across several ledgers and cost centres. Saves and learns split rules. | `lines`, `amounts`, `save`, `learn`, `apply_rules`, `decide` | Workspace |
| `recon.rs` | Matches GSTR-2B to the purchase register. Never guesses an ambiguous match. | `run` | Workspace |
| `gst.rs` | GSTR-1 tables and JSON (R11), GSTR-3B tie (R12), ITC schedule and vendor letters (R13). | `r11`, `gstr1_json`, `r12`, `utilise`, `block_17_5`, `eff_rate`, `b2cl_limit` | Workspace |
| `tally.rs` | Builds and checks TallyPrime XML. Posts one voucher per request. Reads back vouchers and ledgers. | `build_doc`, `build_bank`, `envelope_vouchers`, `ledger_master_xml`, `party_master_xml`, `post_raw`, `parse_resp`, `ledgers`, `vouchers`, `find_voucher`, `host_allowed` | TallyPrime |
| `ai.rs` | Optional AI ledger suggestion with masked narrations. Zoho Books API. HTTPS only, or this PC. | `suggest`, `complete`, `allowed_ledgers`, `zoho_connect`, `accounts`, `post`, `url_ok`, `is_loopback` | AI provider, Zoho Books |
| `cred.rs` | Stores secrets in Windows Credential Manager. | `put`, `get`, `del`, `has` | Credential Manager |
| `portal.rs` | Data route per client: manual, GSP API, automated portal session. Office switch is OFF by default. | `route`, `route_of`, `office`, `refusal` | GST portal, workspace |
| `itref.rs` | Income-tax Act, 2025 references, with the 1961 section in brackets, for flags. | `cite`, `get` | None |
| `ocr.rs` | Reads scanned statements with the ocrs engine, on this PC. | `image_text`, `file_text`, `pdf_images` | Built-in models |
| `pdfbank.rs` | Reads bank statements in PDF with a text layer, including password-protected files. | `text`, `read`, `make_pdf` | Files on disk |
| `pdf.rs` | Writes PDF report summaries (A4 landscape, Helvetica). | `render`, `width` | Files on disk |
| `report.rs` | Writes XLSX for every report, with a header block and the audit-chain head hash. | `xlsx` | Files on disk |
| `coa.rs` — **New in 0.5.0** | Ledger suggestions. Ranks this client's learning first, then the books (Tally list or Zoho chart), then the standard library. Shows a Tally group or a Zoho account type, by the client's books. Scores the suggester (L4). | `suggest`, `guess`, `keyword_ledger`, `learning_test`, `tally_to_zoho`, `books_list` | Workspace, `coa_data.rs` |
| `coa_data.rs` — **New in 0.5.0** | Data only: TallyPrime's 28 predefined groups, 21 Zoho Books account types, about 400 standard ledgers with group, type and narration keywords. | `TALLY_GROUPS`, `ZOHO_TYPES`, `LEDGERS` | None |
| `firm.rs` — **New in 0.5.0** | Firm store `firm.vfdb` (SQLCipher): global rules and ledger-map templates. A client uses global rules only after it switches them on. Logs each change. | `active_for`, `add`, `save`, `toggle`, `client_off`, `share`, `adopt`, `save_template`, `map_template` | Firm store, workspace audit chain |
| `ledmap.rs` — **New in 0.5.0** | Rate-wise bulk ledger map for sales and purchases, by rate and supply (Intra, Inter, Export), with rate-wise tax ledgers. Writes a plan on each open document. | `rate_lines`, `supply_of`, `suggest_line`, `overview`, `save`, `apply`, `plan_of` | Workspace, `tally.rs` |
| `masters.rs` — **New in 0.5.0** | Masters before entries. Finds the group of each missing ledger (C3 choice, party, role, bank, chart library) and builds the Tally master XML. Reads a Tally masters export. | `ctx`, `need_for`, `plan`, `tally_xml`, `ledgers_in_use`, `parse_masters_xml` | Workspace, `coa.rs`, `tally.rs` |
| `chain.rs` — **New in Beta 1.5** | Orchestrator and agents. Runs chain C1: Memory, Audit, Similarity, Firm, Library, Evaluator, AI (within the budget), Learner, Gate. Votes go to `chain_vote`; runs to `chain_run` and the audit trail. Learns a trust score per agent from corrections. | `run`, `plan`, `trust`, `audit_names`, `norm_name`, `overview`, `settings` |
| `gstin.rs` — **New in Beta 1.5** | GSTIN names. Offline check (check digit, state, PAN); firm name table; public Search Taxpayer with a typed captcha (own office switch); names from the signed-in portal session. | `check`, `fill`, `captcha`, `answer`, `collect`, `table` |
| `erase.rs` — **New in Beta 1.5** | DPDP erasure of a client: preview, typed-name and retention confirmation, deletion of workspace, folders and firm-store patterns, certificate. | `preview`, `erase` |
| `v5.rs` — **New in 0.5.0** | Routes added in 0.5: suggestions, chart library, rate-wise map, global rules, masters plan and creation, Tally masters import, outbox download. | `route`, `handles`, `masters_plan`, `masters_create` | All 0.5 modules, TallyPrime |

The four new modules do not exist yet. Their function names will be added after they are built.

Other build files:

- `build.rs` embeds the fonts in `ui/index.html` at build time.
- `ui/index.html` is the whole screen. `shell/index.html` is a start-up page shown while the server starts.

## 4. Rust crates (`prototype/Cargo.toml`)

| Crate | Used for |
|---|---|
| `tiny_http` | Local server on 127.0.0.1 |
| `rusqlite` (SQLCipher, vendored OpenSSL) | Encrypted workspace files |
| `serde`, `serde_json` | JSON in and out |
| `calamine` | Reading Excel files |
| `rust_xlsxwriter` | Writing Excel reports |
| `sha2` | Hash chain of the audit trail |
| `regex` | Narration rules and parsing |
| `getrandom` | Random keys and tokens |
| `chrono` | Dates and times |
| `csv` | Reading CSV files |
| `ureq` | HTTPS calls to Tally, AI and Zoho |
| `zip` | Reading and writing zip files |
| `lopdf` | Reading PDF files |
| `ocrs`, `rten` | OCR engine and model runner |
| `tungstenite` | WebSocket link for the portal session |
| `image` | JPEG and PNG for OCR |
| `tauri` (Windows only) | The window, with WebView2 |
| `windows-sys` (Windows only) | Credential Manager |
| `tauri-build` (build only) | Window build step |
| `proptest` (test only) | Property tests |

## 5. Python and other check components

| File | Job | Runs when | Needed by the user? |
|---|---|---|---|
| `prototype/tests/api_test.py` | End-to-end test of every module through the API | A developer or CI runs it | No |
| `prototype/tests/faketally.py` | Stand-in for the TallyPrime XML server | `api_test.py` starts it | No |
| `prototype/tests/fakeservices.py` | Stand-in for an AI provider and Zoho Books. Refuses unmasked data. | `api_test.py` starts it | No |
| `prototype/tests/fakeportal.py` | Stand-in GST portal pages for the portal-session test | The portal test starts it | No |
| `prototype/tests/ui_test.js` | Playwright check of the screens (JavaScript, not Python) | A developer runs it | No |
| `prototype/tools/gen_bank_1000.py` | Writes a fixed 1,000-row bank file (fictional parties) | A developer runs it by hand | No |
| `prototype/tools/gen_scan.py` | Makes a scan-like statement for the OCR test | A developer runs it by hand | No |
| `prototype/tools/sbom.py` | Writes the software bill of materials (CycloneDX) | CI and release build | No |
| `docs/guide_src/build.py` | Builds doc 07 and the HTML guide | A developer runs it from the repository root | No |
| `docs/guide_src/status.py` | One source for the build status used by `build.py` | `build.py` reads it | No |
| `.github/workflows/ci.yml` | CI: tests, clippy, licence check, SBOM, Windows build | On each push to `prototype/` | No |

## 6. What a user needs on the PC

- Windows 10 or 11, 64-bit.
- WebView2. If it is missing, the exe falls back to Edge.
- Nothing else. The user installs no Python, Rust, database or OCR tool.

## 7. How to run the checks

Run these from `prototype/`.

```bash
cargo test --release
cargo clippy --release -- -D warnings
cargo deny check licenses bans sources
cargo build --release && python3 tests/api_test.py
cargo build --release --target x86_64-pc-windows-gnu
cp target/x86_64-pc-windows-gnu/release/voucherflow.exe dist/VoucherFlow.exe
python3 tools/sbom.py dist/sbom.cdx.json
cd installer && makensis -V1 -DVER=0.5.0-beta.1 -DPVER=0.5.0 voucherflow.nsi
```

`api_test.py` needs `sqlcipher3-binary` and `openpyxl` (pip). Copy `WebView2Loader.dll` from `target/x86_64-pc-windows-gnu/release` into `dist/` after the Windows build.

To rebuild the guide, run `python3 docs/guide_src/build.py` from the repository root.
