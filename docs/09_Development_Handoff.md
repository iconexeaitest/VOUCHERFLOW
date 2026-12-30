# 09 · Development handoff at version 0.5.0 beta 1.5

Status date: 18-12-2026. Branch `claude/stoic-sagan-4bo00z`. The last commit is the one that carries this note (`git log -1`). Read this first in a new session.

## 0. Start here (next session)

1. Read this note, then [12_Plan_Beta_1_5.md](12_Plan_Beta_1_5.md) and [13_Beta_1_5_Orchestrator.md](13_Beta_1_5_Orchestrator.md). C1 and the orchestrator are built. Next in the plan: C7, C2, C3/C4, C5/C6, C8/C9, all on the same runner (`chain.rs`).
2. The user's live-test results for beta 1 are still pending. Fix those first when they arrive.
3. **Pending (asked 30-12-2026):** rebuild the Windows x64 installer and zip with the GSTIN-from-books and paste helper (commit `b550bf2`). Put them in a new folder `installer/0.5.0-beta.1.6/` (bump the version in `prototype/Cargo.toml` and the NSIS `VER`), add `SHA256SUMS.txt`, and add the version at the top of `installer/README.md`. Build steps: §4.
3. The codebase study library is in `docs/study/`. Its code boxes must keep matching the code: after a change, run `python3 docs/study/verify_study.py` and update the affected study part.
4. Test baseline: see section 5 (Beta 1.5 figures). At the start of Beta 1.5 it was 53 unit tests, 137 API checks, a 39-screen UI walk, clippy clean and 429 of 429 study code boxes.
5. Fresh container set-up: `pip install sqlcipher3-binary openpyxl`; `rustup target add x86_64-pc-windows-gnu`; `apt-get install -y mingw-w64 nsis`.

## 1. What VoucherFlow is

An auditor's posting and reconciliation desk for TallyPrime and Zoho Books. It is written in Rust and ships as one Windows x64 exe, under the MIT licence. Stage 1 is for internal use in the firm: one user per PC, with the Windows user name as the default actor.

The four modules:

1. Import of GST JSON files and registers, and posting them to Tally.
2. GSTR-2B reconciliation.
3. GSTR-1 and GSTR-3B working papers.
4. Bank statement analyser.

## 2. Version history

| Version | Commit | Content |
|---|---|---|
| 0.1–0.2 | b750be3, ec16d38, 18af5e4 | Prototype; P1–P3 screens; audit-trail reports; R10 Receipts & Payments; L4 learner health; H1 help; HTML guide |
| 0.3.0 | 75a2b13 | GST papers R11–R15; bank flags; Tally read-back and BRS; Zoho API; masked AI suggestions; S5 sign-off and period lock; CI, SBOM and NSIS installer |
| 0.4.0 | af210ad | Tauri 2 window (WebView2); SQLCipher workspaces with a recovery key; OCR of scanned statements (ocrs); B4 bank formats; split entries with cost centres, split rules and proposals |
| 0.4.0 | e3c71c2 | Auditor flags cite the Income-tax Act, 2025, with the 1961 section in brackets (`src/itref.rs`). The TDS keys include contractors, professional fees at 10% and 2%, rent, and commission. |
| 0.4.0 | 585434d | S1 data route: an office switch (OFF by default) and a route per client (manual / GSP API / automated portal session), mirroring ARW in principle (`src/portal.rs`) |
| 0.4.0 | 904e9ca | This handoff note |
| 0.5.0 beta 1.5 | see `git log` | Orchestrator and agents for chain C1 (`chain.rs`, L6): Memory, Audit, Similarity, Firm, Library, Evaluator, AI (within budget), Learner, Gate. Agent trust learned from corrections; cross-client patterns in the firm store (`gseen`). Audit agent stops duplicate ledgers (normalised names, GSTIN). GSTIN names (`gstin.rs`): firm name table, public search with a typed captcha behind its own office switch, signed-in search in the portal session. Status dots. DPDP client erasure (`erase.rs`). Scope help topic. Doc 13 |
| 0.5.0 beta 1 | 862dfab | Bulk proposals for Suspense (L2); global and client rules (L5, `firm.rs`); ledger suggestions and the chart library (`coa.rs`, `coa_data.rs`); rate-wise ledger map (P5, `ledmap.rs`); masters before entries in Tally and Zoho, XML with masters first when Tally does not answer, Tally masters XML import (`masters.rs`, `v5.rs`); doc 10 on Rust and Python components. Second batch: filter on every list, rule from filter, rule codes U0001/G0001; B2 new ledger; statement profiles (`firm.rs`); client reply to ledger (Q1); returns into books (C2); data folder beside the program or any pasted folder, per-client folders; code audit; doc 11 positioning |

## 3. Layout

- `prototype/src/`:
  - `main.rs`: tiny_http server, routes, import, reports R1–R10.
  - `v3.rs`: 0.3 and 0.4 routes. `v5.rs`: 0.5 routes.
  - `db.rs`: schema, the `ADDED` migrations, SQLCipher.
  - Beta 1.5 modules: `chain.rs` (orchestrator and agents, L6), `gstin.rs` (GSTIN names), `erase.rs` (DPDP erasure).
  - 0.5 modules: `coa.rs` (suggestions), `coa_data.rs` (28 Tally groups, Zoho types, about 400 standard ledgers), `firm.rs` (encrypted firm store `firm.vfdb`: global rules, map templates), `ledmap.rs` (rate-wise map), `masters.rs` (masters before entries).
  - Other modules: `tally.rs`, `parse.rs`, `gst.rs`, `recon.rs`, `bankx.rs`, `split.rs`, `ocr.rs`, `pdfbank.rs`, `itref.rs`, `portal.rs`, `ai.rs`, `cred.rs`, `report.rs`.
- `prototype/ui/index.html`: the whole UI, embedded at build time. Screens follow the index C, P, B, Q, L, S, R, H.
- `prototype/tests/`:
  - `api_test.py`: 136 checks (35 new in 0.5, in `run_v5` and `run_v5b`). Needs pip `sqlcipher3-binary` and `openpyxl`.
  - `ui_test.js`: 39 screens and the 0.5 actions, Playwright.
  - Stand-ins: `faketally.py`, `fakeservices.py`, `fakeportal.py`.
- `docs/`:
  - `docs/study/`: codebase study library, parts 0–7; `python3 docs/study/verify_study.py` checks its code boxes against the code after any change.
  - Numbered docs 01–13. Doc 12 is the Beta 1.5 plan; doc 13 describes what Beta 1.5 built. Doc 10 explains every Rust and Python component; doc 11 sets VoucherFlow against other Tally automation tools.
  - `guide_src/` builds docs 07 and `VoucherFlow_Guide.html`. Run `python3 docs/guide_src/build.py` from the repository root.
- `prototype/dist/` (not in git): `VoucherFlow.exe`, `WebView2Loader.dll`, `sbom.cdx.json`, `VoucherFlow-0.5.0-beta.1-setup.exe`, `VoucherFlow-0.5.0-beta.1-win64.zip`.

## 4. Build and check commands (from `prototype/`)

```bash
cargo test --release
cargo clippy --release -- -D warnings
cargo deny check licenses bans sources
cargo build --release && python3 tests/api_test.py
cargo build --release --target x86_64-pc-windows-gnu
cp target/x86_64-pc-windows-gnu/release/voucherflow.exe dist/VoucherFlow.exe
python3 tools/sbom.py dist/sbom.cdx.json
cd installer && makensis -V1 -DVER=0.5.0-beta.1.5 -DPVER=0.5.0 voucherflow.nsi
```

After the Windows build, copy `WebView2Loader.dll` from `target/x86_64-pc-windows-gnu/release` into `dist/`.

The portable zip is packed by a short Python script. It contains:

- `README.md`, `LICENSE` and `THIRD_PARTY_NOTICES.md`
- the exe, the DLL and the SBOM
- `licenses/` and `samples/`
- `samples/scan_statement_demo.pdf`
- `tests/golden` files, packed as `tally_proof/`
- docs 05–08 and the guide

## 5. Status

- **Plan items:** 64 of 69 built, 5 partial. Beta 1.5: C1 built with the orchestrator; C2–C9 open.
- **Tests (30-12-2026, after the GSTIN-from-books and paste helper):** 61 unit tests, 155 API checks, 40-screen UI walk, clippy clean; study library re-synced.
- **Code library as Word:** `python3 prototype/tools/build_study_docx.py` writes `docs/study/VoucherFlow_Codebase_Library.docx` (Arial, 14/12 pt); it refuses to run unless every study code box matches.
- **Open items:**
  - Live proof in a real TallyPrime company. The user will run it with live data; see doc 08.
  - First live walk of the automated portal session. It was tested only against `tests/fakeportal.py`. If a portal page differs, edit `portal_recipe.json` in the data folder.
  - Code signing and an updater (0.5).
  - Automatic inbox watching (optional).
  - Roles by Windows login (1.0).
  - Reverse-charge vouchers are not posted.
  - First live check of the GSTIN searches (public and signed-in): URLs and answer fields were tested only against stand-ins; `gstin_search.json` and `portal_recipe.json` (`auth_search_url`) can be changed without a new build.
  - Parked ideas (doc 13 §6): bill-wise settlement, in-app bot.
  - GST ARW: port the GSTIN-from-books match and the paste helper (spec: doc 13 §4a). ARW is a separate repository and is not attached to these sessions.
  - First live check of 0.5 against real books: the Tally master tags for GST duty ledgers (`TAXTYPE`, `GSTDUTYHEAD`, `RATEOFTAXCALCULATION`), and Zoho contact creation (`place_of_contact`, `gst_treatment`) and the journal `customer_id` on receivable/payable lines. All were tested only against stand-ins.
- **Guide artifact:** slug `9334a787-703d-4a37-88d9-8c1861a44db2`, owner-only. Republish `docs/VoucherFlow_Guide.html` as `index.html`.

## 6. Standing rules

- **Personal data:** no user name, email or firm name in code or docs. Demo data is fictional: Mannar and Company (main demo), Kokraan Mekraan Traders and Angu Mark Company (test clients), named after Tamil film comedy scenes. Client data is personal data under the DPDP Act.
- **Data folder:** order is VF_DATA, then `VoucherFlow.json` beside the exe, then the 0.4 folder in %LOCALAPPDATA% if it has clients, then `data` beside the exe. Per-client folders are listed in `client_folders.json` in the data folder.
- **Secrets:** keys go to Windows Credential Manager, never to files. On other systems the workspace key is the dev file `.dbkey`.
- **Reference code:** TFP, ARW and FlowStat are for principles only; never copy their code.
- **Public GSTIN search:** a separate office switch, OFF by default. It needs no written-permission reference (no login). The operator types every captcha.
- **Erasure:** a client is erased only with the typed client name and a retention confirmation. The firm log keeps a line without the name.
- **GST portal automation:**
  - It stays OFF by default, behind the office switch with a written-permission reference.
  - The operator types the captcha and OTP; VoucherFlow never solves them.
  - The portal's terms treat automated access as unauthorised unless permitted.
- **Reports:** DOCX, XLSX and PPTX use Arial, Open Sans or Aptos Narrow, with 14 pt headings and 12 pt body.
- **Git:**
  - Push only to `claude/stoic-sagan-4bo00z`; open no pull request unless asked.
  - End commit messages with the session's Co-Authored-By trailer.
  - Put no model identifiers in repository files.
- **Help text:** STE100 (Simplified Technical English) style, without AI slop. The UI uses Montserrat, Open Sans or Ubuntu, with Ubuntu colours.
