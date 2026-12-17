# 09 · Development handoff at version 0.4.0

Status date: 17-12-2026. Branch `claude/stoic-sagan-4bo00z`, last commit `585434d`. Read this first in a new session.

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

## 3. Layout

- `prototype/src/`:
  - `main.rs`: tiny_http server, routes, import, reports R1–R10.
  - `v3.rs`: 0.3 and 0.4 routes.
  - `db.rs`: schema, the `ADDED` migrations, SQLCipher.
  - Other modules: `tally.rs`, `parse.rs`, `gst.rs`, `recon.rs`, `bankx.rs`, `split.rs`, `ocr.rs`, `pdfbank.rs`, `itref.rs`, `portal.rs`, `ai.rs`, `cred.rs`, `report.rs`.
- `prototype/ui/index.html`: the whole UI, embedded at build time. Screens follow the index C, P, B, Q, L, S, R, H.
- `prototype/tests/`:
  - `api_test.py`: 101 checks. Needs pip `sqlcipher3-binary` and `openpyxl`.
  - `ui_test.js`: 37 screens, Playwright.
  - Stand-ins: `faketally.py`, `fakeservices.py`, `fakeportal.py`.
- `docs/`:
  - Numbered docs 01–08.
  - `guide_src/` builds docs 07 and `VoucherFlow_Guide.html`. Run `python3 docs/guide_src/build.py` from the repository root.
- `prototype/dist/` (not in git): `VoucherFlow.exe`, `WebView2Loader.dll`, `sbom.cdx.json`, `VoucherFlow-0.4.0-setup.exe`, `VoucherFlow-0.4.0-win64.zip`.

## 4. Build and check commands (from `prototype/`)

```bash
cargo test --release
cargo clippy --release -- -D warnings
cargo deny check licenses bans sources
cargo build --release && python3 tests/api_test.py
cargo build --release --target x86_64-pc-windows-gnu
cp target/x86_64-pc-windows-gnu/release/voucherflow.exe dist/VoucherFlow.exe
python3 tools/sbom.py dist/sbom.cdx.json
cd installer && makensis -V1 -DVER=0.4.0 voucherflow.nsi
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

- **Plan items:** 54 of 59 built, 5 partial.
- **Open items:**
  - Live proof in a real TallyPrime company. The user will run it with live data; see doc 08.
  - First live walk of the automated portal session. It was tested only against `tests/fakeportal.py`. If a portal page differs, edit `portal_recipe.json` in the data folder.
  - Code signing and an updater (0.5).
  - Automatic inbox watching (optional).
  - Roles by Windows login (1.0).
  - Reverse-charge vouchers are not posted.
- **Guide artifact:** slug `9334a787-703d-4a37-88d9-8c1861a44db2`, owner-only. Republish `docs/VoucherFlow_Guide.html` as `index.html`.

## 6. Standing rules

- **Personal data:** no user name, email or firm name in code or docs. Demo data is fictional (Kaveri Spinning Mills). Client data is personal data under the DPDP Act.
- **Secrets:** keys go to Windows Credential Manager, never to files. On other systems the workspace key is the dev file `.dbkey`.
- **Reference code:** TFP, ARW and FlowStat are for principles only; never copy their code.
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
