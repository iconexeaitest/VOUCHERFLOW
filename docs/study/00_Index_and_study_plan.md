# Study 0 · The VoucherFlow codebase library: index and study plan

Status: 18-12-2026, code at version 0.5.0 beta 1.5 (commit `ffae14e` and later). This set is for learning the code well enough to change it. It is not user help: user help is H1 in the app and `docs/VoucherFlow_Guide.html`.

## 1. What is in the library

| Part | File | Language | What you learn |
|---|---|---|---|
| 1 | [01_Rust_core_main_db_classify.md](01_Rust_core_main_db_classify.md) | Rust | Rust syntax primer; how the program starts; the local server and every route; the encrypted database and audit chain; the bank classifier |
| 2 | [02_Rust_import_tally_gst_reports.md](02_Rust_import_tally_gst_reports.md) | Rust | Reading registers, GST JSON, bank CSV, PDF and scans; building Tally XML; GSTR-1/3B papers; 2B reconciliation; XLSX and PDF reports |
| 3 | [03_Rust_routes_portal_ai.md](03_Rust_routes_portal_ai.md) | Rust | 0.3–0.5 routes; the switchable GST portal session; masked AI; Zoho Books API; Windows Credential Manager |
| 4 | [04_Rust_learning_masters_mapping.md](04_Rust_learning_masters_mapping.md) | Rust | Learning loop; global rules; statement profiles; ledger suggestions and the chart library; rate-wise map; masters before entries; splits and bank flags |
| 5 | [05_Frontend_HTML_JS.md](05_Frontend_HTML_JS.md) | HTML, CSS, JavaScript | JavaScript primer; the one-page UI; the grid and its filter; every screen; the Ctrl+K / Ctrl+F bar; help topics |
| 6 | [06_Python_tests_tools.md](06_Python_tests_tools.md) | Python (and the Playwright walk in JavaScript) | Python primer; the API test; stand-in Tally, Zoho and portal servers; build tools; CI |
| 7 | [07_How_it_fits_together.md](07_How_it_fits_together.md) | All | How the parts work together (three end-to-end traces); start-up and security; build and release; every dependency; where Rust and Python each excel and why both are used |
| 8 | [08_Beta_1_5_agents.md](08_Beta_1_5_agents.md) | Rust | Beta 1.5: the orchestrator and the agents of chain C1; agent trust; the Audit agent; GSTIN names and the public search; DPDP client erasure; cross-client learning in the firm store |

`_SPEC.md` is the format every part follows. `verify_study.py` checks that every "verbatim" code box still equals the code.

## 2. How each code part is laid out

Every code part has the same five pieces, in this order:

1. **Purpose**: one comment line in plain words.
2. **Flow**: a small diagram of what the code does.
3. **Code (verbatim, lines A–B of file)**: the exact code, copied from the file. Open the file at those lines to see it in place.
4. **How it works, part by part**: each line or small group explained, with the syntax it uses.
5. **To change it safely**: what depends on the code and which test covers it.

## 3. Reading order

| If you have | Read | Then try |
|---|---|---|
| 1 hour | Part 7 §1–2 (big picture and the three traces) | Run the demo; follow one trace in the app with the code open |
| 1 day | Part 1 primer and main.rs start-up; Part 5 primer, `api()`, `Grid`, `SCREENS.B1`; Part 6 helpers | Exercise A below |
| 1 week | All parts in order 7 → 1 → 5 → 4 → 2 → 3 → 6 | Exercises B to E |

## 4. Exercises (each one is a real, small change)

| # | Change | Where to look | How to check |
|---|---|---|---|
| A | Show the rule code (U0001) instead of "Rule 6" in the B1 evidence panel | Part 5, `SCREENS.B1` drawer; Part 1, `/api/bank` route | Open B1, click a row hit by a rule |
| B | Add a bank to statement profiles (for example "DHANLAXMI" → `DLB`) | Part 4, `firm.rs` `BANKS` and its test | `cargo test` (add a line to `bank_codes_and_headings`) |
| C | Add a standard ledger with keywords to the chart library | Part 4, `coa_data.rs` `LEDGERS` | `cargo test` runs `data_is_consistent`; type the name in any ledger box |
| D | Add a new search group to the Ctrl+K bar (for example import batches → C2) | Part 3, `v5.rs` `search`; Part 5, `palette` | Add one check in `run_v5b` (Part 6 "How to add a new check") |
| E | Add a new auditor flag in bank rows | Part 4, `bankx.rs` `flags`; Part 2, `itref.rs` | Add a unit test beside the existing flag tests; R14 shows it |

## 5. Commands you will use while learning

From `prototype/`:

```bash
cargo test --release                  # 53 unit, property and golden tests
cargo clippy --release -- -D warnings # style and bug lints; must print nothing
cargo build --release && python3 tests/api_test.py   # 153 end-to-end checks
python3 ../docs/study/verify_study.py # the study set still matches the code
```

## 6. Ground rules that the code follows (do not break them)

- Money is always whole **paise** in an `i64`. It is never a float. It becomes rupees only for display, Tally XML and Zoho JSON.
- Every change that matters writes one entry to the **audit chain** (`db::audit`). The chain is a hash chain, so a changed entry breaks verification.
- Nothing is learned silently. A person approves proposals, global rules act only where a client switches them on, and suggestions are only suggestions.
- Client data stays on the PC, encrypted. Secrets go to Windows Credential Manager, never to files.
- The GST portal session is off by default. The operator types the captcha and the OTP.
- Personal data never goes into code or docs. Demo names are fictional: Mannar and Company, Kokraan Mekraan Traders, Angu Mark Company.
