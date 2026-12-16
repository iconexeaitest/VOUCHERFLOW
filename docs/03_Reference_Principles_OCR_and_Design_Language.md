# VoucherFlow: Principles Taken from TFP, ARW and FlowStat · PDF/OCR Stack · Design Language

Status: Decision record · 16 December 2026
Reads with: `01_Evaluation_and_Build_Plan.md`, `02_Stack_Decision_and_AI_Governance.md`
Rule from the brief: the three code bases are **reference only**. VoucherFlow takes principles, not code. Nothing below is copied; each item says what the principle is and how VoucherFlow applies it.

---

## 1. What was received and what could be read

| Code base | What the zip holds | Readable source | Verdict |
|---|---|---|---|
| **TaxFlowPro** (`taxflowpro_internal.zip`) | PyInstaller `_internal` folder only: libraries, Selenium, and `static/` (index.html, app.js, style.css) | **Frontend only.** The backend is compiled into the .exe, which was not in the zip. | Principles inferred from the UI and API calls. Its GST-to-Tally reading logic is also described inside ARW (below). |
| **ARW v12.1.0 Beta 1** | Full source: 116 Python files, frontend, 300+ tests, docs, installer kit | Full | **The spruced-up one.** Where TFP and ARW overlap (GSTR JSON reading, Tally connection, portal, clients, vault), ARW is the reference. |
| **FlowStat release 8** | Full source: FastAPI + SQLAlchemy, rules engine, rule intelligence, R&P, tests | Full | Reference for M4 (bank analyser) and the learner |

ARW already carries TFP's GST-to-Tally logic as a cross-check reader (`parsers/taxflow_ref.py`, described as "the office's GST-to-Tally tool… proven on live files"). That confirms the choice: ARW supersedes TFP for shared logic.

---

## 2. Principles adopted

### 2.1 From ARW (architecture and controls)

| # | Principle in ARW | How VoucherFlow applies it |
|---|---|---|
| P1 | **Every business operation is a registered tool with a class**: read / propose / write / approve / admin. Agents get read + propose only, and can never change an amount. A `human=True` tool cannot be called by the agent role whatever its class. | `vf-agents` calls the core only through a typed tool registry with the same five classes. The compiler enforces it: agent handles carry a capability type that has no write or approve methods. |
| P2 | **Agent graph = small inspectable state machine.** Nodes return `next` / `ask` / `end`. Each step is traced. Facts asked of the user are stored with evidence and reused. | Same pattern in Rust (`enum Step { Next(Node), Ask(Vec<Question>), End }`). This replaces the generic "orchestrator" in Doc 01 §6.1. |
| P3 | **Ask one question at a time, only while the answer can still change the result.** | Bank and recon agents ask the reviewer only when the answer moves an item between buckets |
| P4 | **Precedents**: when a finding is accepted, rejected or resolved with a remark, that resolution is *offered* (never applied) the next time the same kind of finding appears, in any client. | Becomes the second learning channel beside rule mining: a `precedent` table keyed by finding code, ranked by uses |
| P5 | **Hash-chained audit**, one writer at a time (lock), verified on open | Kept. Rust: a single writer task owns the chain. |
| P6 | **Matcher by passes, unique keys only.** P1 GSTIN+type+normalised no+date → P2 PAN-based (catches GSTIN change in the same PAN) → P3/P4 with a date window → P5 similar number within value tolerance, as a *proposal* → "not captured" pass. **Any key with more than one candidate is parked as AMBIGUOUS, never guessed.** | Replaces the T1–T4 tiers of Doc 01 §5 M2. The PAN pass and the ambiguity rule were missing from my plan. |
| P7 | **Invoice-number normalisation**: upper-case, strip spaces and `/ - _ . \ #`, drop leading zeros *in each numeric run* (`INV/001/25-26` = `inv-1/2526`). Helper keys shown to the user and exported. | Adopted as is, with the helper key visible in the evidence drawer |
| P8 | **Second reader.** Each GSTR file is read by two independent readers; differences per section are recorded before either is trusted. | Applied to PDF/OCR extraction (§3) and to GSTR JSON import: the primary reader and a minimal cross-check reader must agree on document count and tax per section |
| P9 | **All-or-nothing loads.** A month or file loads completely or not at all; a partial load is refused when it covers fewer months than the load already there. | Every import and every posting batch is one SQLite transaction |
| P10 | **Tolerances are data with scope** (global → client → set), shown in exports | `tolerance` table, not constants |
| P11 | **Yellow-cell edits with reason**: a user edit keeps the system value, shows source "user_edit (user, time)", and goes to a never-deleted edit log exported with the working paper | Adopted for every computed figure in M3 (GSTR-1 / 3B) |
| P12 | **Client file folder**: `<GSTIN>_<name>\FY <fy>\<category>\`, SHA-256 index, nothing overwritten, **warning when the folder is synced or shared** (DPDP) | Adopted for A1 Intake. The synced-folder warning goes into the DPDP control set (G1). |
| P13 | **Encrypted client file** (`.arwdb`) that can move to another PC, secrets left behind | Same idea as `.vfw`; the handover export follows ARW (secrets never travel) |
| P14 | **Credentials vault**: AES-256-GCM, master key under DPAPI | Same in Rust (`aes-gcm` + DPAPI through `windows` crate, or `keyring`) |
| P15 | **No network port in desktop mode**: the window calls the engine in process | Already the Tauri plan. ARW proves the same is possible in Python (pywebview `js_api`). §5 updates the Rust vs Python scoring for this. |
| P16 | **Tally pull is driven by a confirmed ledger map**: masters read → mapping proposed → person confirms → only then vouchers are read. A voucher touching an unconfirmed ledger stops the load and lists the ledger. | The same gate in the push direction: no voucher posts to a ledger that is not in the confirmed map |
| P17 | **GST portal terms gate (ARW v8).** The portal's terms list web scraping as unauthorised access. ARW made manual download the default route, a GSP API the second, and the automatic browser session a third. The third needs an administrator switch with a written permission note, logged in the audit chain. | **Binding for VoucherFlow.** TFP's "Download GSTR-2B from Portal" and "Verify GSTIN on portal" (Selenium plus captcha) are **not** carried over as default features. Default: manual download and drop into A1. Any automated route sits behind the same gate. Have counsel confirm, as ARW notes. |
| P18 | **Honest status lines**: README marks Beta, "Not tested", "unverified until real files arrive" | Each VoucherFlow module ships with a *Verified on* line (real file / synthetic only) |
| P19 | **Audit-style self-review docs** with *Verified* vs *Hypothesis* markers and repro steps | Used for VoucherFlow's own code audits at each phase gate |
| P20 | **Next-FY carry-forward**: closing balances, settings, tolerances, stable answers, and a watch list | Applies to learnt rules, precedents and open query items when a client rolls to the next FY |

### 2.2 From TaxFlowPro (as seen from its UI)

| # | Principle | VoucherFlow |
|---|---|---|
| T1 | "Always import masters before entries" | Posting order is fixed: groups → ledgers/parties → vouchers, each with its own response check |
| T2 | Ledger naming preference per client (legal name vs trade name; a set convention) | Client setting; party masters created to that convention |
| T3 | Validation status per voucher: balanced / rounded / unbalanced | Checker output shown per row; **unbalanced never posts**; rounded posts only with a round-off ledger leg |
| T4 | Tally response parsed per section: Created / Altered / Errors / Exceptions | Same, per batch and per voucher type, stored in the posting log |
| T5 | Upload refused with a 409 on GSTIN mismatch or duplicate periods, then confirmed by the user | Same confirmation pattern, recorded in the audit chain |
| T6 | Ineligible-ITC purchases kept apart | 2B records marked ITC-ineligible or IMS-rejected never feed the ITC side (ARW does the same) |

What VoucherFlow does **not** take from TFP: the Bootstrap navy/teal look (§4 sets a new language), Selenium portal automation by default (P17), and the HTTP server UI.

### 2.3 From FlowStat (bank and learning)

| # | Principle | VoucherFlow |
|---|---|---|
| F1 | **Resolution order**: user override → the client's own active rules by priority → Suspense | Extended: override → client rules → memory → AI → Suspense. Override always wins. |
| F2 | **Library rules are opt-in.** A global starter set never classifies by itself; it is loaded into a client on demand, so every rule affecting a client is visible on that client's screen. | Adopted. Industry rule packs (`.vfrules`) load into a client; they never act globally. |
| F3 | **Short-keyword boundary rule.** Keywords of 4 characters or fewer must sit on a word boundary. FlowStat found ATM in TREATMENT, LIC in PUBLIC, AMC in CAMCORDER, and EMI in PREMIUM, which filed an insurance payment as a loan repayment. | Adopted verbatim as a matcher rule, with those four cases as regression tests |
| F4 | **Contra keyed off a ledger attribute** (`contra_kind`), never off group text typed by a user | Adopted: ledger `contra_kind` enum |
| F5 | **Rule intelligence, three tiers, all local and explainable**: (1) live match-preview and hit counts while authoring a rule, (2) bulk suspense resolution from one resolved item, (3) suggestions from fuzzy keyword match and nearest neighbours among this client's own classified rows | Becomes the learner's front end (L1/L2 screens). Tier 2 is new to my plan and high value: resolve one, then offer the 30 look-alikes. |
| F6 | **Typo score is conservative**: no fuzzy match under 5 characters, edit budget 1–2 by length. Found SERVICE ~ INVOICE as a false positive in testing. | Adopted, with that pair as a test |
| F7 | Closing balance per passbook stored for the reconciliation check | Part of the balance-continuity rule |
| F8 | Export version bumped per export so files never overwrite | Adopted for all exports |

### 2.4 Corrections to my earlier plan

1. **M2 matcher**: replace my tiers with ARW's pass model (P6), including the PAN pass and the ambiguity rule.
2. **Portal automation**: my plan was silent. It is now a gated, off-by-default route (P17).
3. **Learner**: two channels, not one. Rule mining (my plan) and precedents (ARW P4), plus FlowStat's bulk suspense resolution (F5).
4. **Statute references by FY.** FY 2026-27 falls under the **Income-tax Act 2025** (in force from 1 April 2026), which renumbers the provisions my plan cited under the 1961 Act (s.40A(3), s.269ST, TDS sections). All section references, thresholds and rates move into versioned data files keyed by FY (`rules/it/<FY>.toml`, `rules/gst/<FY>.toml`), and the UI shows the citation for the FY of the transaction. **Verify the new section numbers and thresholds against the enacted text in Phase 0** before writing these files.

---

## 3. PDF and OCR: open-source stack

You asked to pull open-source tools from GitHub. Rule: **take them as dependencies (crates, binaries, models) with their licence files, not as copied source**, and list them in `THIRD_PARTY_NOTICES`. `cargo-deny` blocks any licence outside the allow-list (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, OFL for fonts, Ubuntu Font Licence).

### 3.1 Pipeline

```
PDF ──► PDFium: text layer? ──yes──► characters + coordinates ──┐
          │                                                     ├─► layout engine (in-house):
          no (scan / image)                                     │   rows by y-bucket, columns from
          ▼                                                     │   header words (not position),
   render 300 dpi ─► pre-process (deskew, binarise) ─► OCR ─────┘   totals tie, balance continuity
                                                                          │
                                       second reader (P8): OCR on a text  │
                                       PDF, or the other OCR engine on a ─┤
                                       scan → must agree on amounts       ▼
                                                                  canonical rows (+ confidence)
                                                                          │ fail
                                                                          ▼
                                       LLM fallback on *redacted text only* (G3: images to a
                                       cloud model only with per-client consent)
```

### 3.2 Components (licences as understood today; the Phase 0 `cargo-deny` audit is the authority)

| Role | Component | Licence | Use |
|---|---|---|---|
| PDF engine | **PDFium** via `pdfium-render`; prebuilt binaries from the `pdfium-binaries` project | PDFium BSD-3 / Apache-2.0; crate MIT/Apache-2.0 | Text with coordinates, password-protected PDFs, page render for OCR |
| OCR (primary) | **Tesseract 5** via a Rust binding (`leptess` / `tesseract-rs`), `tessdata_best` models | Apache-2.0 (Tesseract, models); Leptonica BSD-2 | Mature; Indic scripts available if needed |
| OCR (tough scans, tables) | **PaddleOCR** PP-OCR detection/recognition models, exported to ONNX, run with `ort` (ONNX Runtime) | Apache-2.0 (models); ONNX Runtime MIT; `ort` MIT/Apache-2.0 | Better on low-quality bank PDFs; also the second reader for scans |
| OCR (pure Rust option) | **ocrs** (`rten` runtime) | MIT/Apache-2.0 code; **check the model weights' training-data licence** before bundling | Zero native dependencies; Latin script only |
| Table structure (optional) | PaddleOCR table-structure model via ONNX | Apache-2.0 | Only if the in-house layout engine fails the kill test on ruled tables |
| Image pre-processing | `image`, `imageproc` | MIT | Deskew, threshold, crop |
| Python sidecar (only if the kill test fails) | `pdfplumber`, `camelot`, `Docling` | MIT / MIT / MIT | Separate process, JSON in and out, no business logic |

**Do not use** (copyleft or restrictive, incompatible with an MIT-licensed .exe): MuPDF / PyMuPDF (AGPL-3.0), Ghostscript (AGPL-3.0), Poppler / pdftotext (GPL), Surya and Marker (GPL code; model weights under a restrictive licence), and OCRmyPDF in the bundle (MPL-2.0 itself is workable, but it depends on Ghostscript).

### 3.3 Effect on the Rust decision

OCR in Rust is viable through Tesseract or PaddleOCR-on-ONNX, so the main open risk narrows to the **layout engine** (turning characters into table rows). The Phase 0 kill test now runs two passes on the 20 documents: text-layer PDFs through PDFium, and scans through Tesseract and PaddleOCR (ONNX), compared under the second-reader rule.

---

## 4. Design language: "Working-paper desk"

### 4.1 Brief taken from you, and what it was adapted from

- Body text in **Montserrat**; headers in **Ubuntu** (Open Sans as fallback); Ubuntu-style **accent borders**, switchable: orange, aubergine, or any colour.
- Adapted from ARW's own language: a dense, keyboard-first workbench with a top bar, grouped side navigation with counts, a command bar showing shortcuts, a bucket strip, a grid with row numbers and ruled totals, yellow editable cells, a right-hand detail drawer, a status bar, light/dark, zoom and text size.
- Not taken: TFP's navy/teal Bootstrap cards, shadows and badges.

### 4.2 Tokens

| Token | Light | Dark | Use |
|---|---|---|---|
| canvas | #F1F0EF | #17121A | Window background, rail |
| surface | #FFFFFF | #201A22 | Work area |
| ink | #26131F | #EDE6EA | Text. Ink is tinted to dark aubergine, not pure black: the Ubuntu link without spending the accent on it. |
| ink-2 / ink-3 | #6B5E66 / #766A70 | #B4A9AF / #9C9196 | Secondary text, hints. Both ≥ 4.5:1. |
| line / line-2 | #DCD6D3 / #ECE8E6 | #3A3138 / #2C252B | Rules, row separators |
| edit | #FFFAE8 | #3A3320 | Editable (yellow) cells, from ARW |
| ok / diff / open | #3B7D3A / #A86400 / #B3261E | #7BC47A / #E0A54A / #EF7A70 | Tickmarks and status only |
| **accent** | Orange #E95420 · Aubergine #77216F · Slate #2F6F8F · custom | #F07A4E · #C46BBB · #5FA3C4 | **Lines only** |

**Accent rule.** The accent draws lines and marks: the 4 px binding strip on the window's left edge, the active rail item's left rule, the grid header's bottom rule, the selected row's left edge, the primary button's border, the working-paper stamp and dashed proposal boxes. It never fills a large area and never carries small text. Orange is 3.65:1 on white: enough for a border (WCAG 1.4.11 needs 3:1), not for 12 px text (needs 4.5:1). A custom colour is accepted only if it reaches 3:1 against the surface. Otherwise the picker darkens it until it does and says so.

### 4.3 Type

| Role | Face | Size / weight | Note |
|---|---|---|---|
| Headers, column heads, section labels | Ubuntu | 17 px 500 (screen title); 10.5–11 px 700 caps, tracked (labels) | Ubuntu's letterforms carry the identity |
| Body, controls, ledger names | Montserrat | 12.5 px 500 | Montserrat is wide: grids use it at 12 px, and narration columns truncate with the full text on hover and in the drawer |
| **Amounts, dates, refs, UTRs, keys, WP refs** | Ubuntu Mono | 13 px | Montserrat's default figures are proportional, so columns of rupees would not align. Money is always mono, right-aligned, Indian grouping. |

All three are bundled in the app (OFL / Ubuntu Font Licence). No font is fetched at run time.

### 4.4 Layout

```
┃ VoucherFlow · workspace ▾ ........................ Tally ● · AI mode · accent ○○○ · theme · density
┃─────────────┬───────────────────────────────────────────────────────────────┬────────────────
┃ A · INTAKE  │ [B1]  HDFC current account ·4471          Prepared kavya.n …   │
┃ A1 Folder   │       period · file · opening · closing   Reviewed: pending    │
┃ B · BANK    ├─ Import · Classify · Edit rules │ Query · Reviewed │ Post ───┤  EVIDENCE
┃▌B1 HDFC     ├─ All 1,284 · By rule · Memory · AI · Suspense · Flags ────────┤  Source row + hash
┃ B2 SBI      │ # ✓ Date Narration  Ledger▒ Vch  Payment  Receipt Basis Bal.  │  Classification
┃ C · GST     │ … grid …                                                      │  Why
┃ D · POSTING │ ══ totals ══                                                  │  Rule proposal ┄┄
┃ Q · QUERIES │                                                               │  Checks ✓ ✓ !
┃ L · LEARNING│                                                               │
┃─────────────┴───────────────────────────────────────────────────────────────┴────────────────
┃ Row 7 of 1,284 · classified · balance check · audit chain · workspace file · encrypted
```

### 4.5 Signature elements

1. **Working-paper index.** The side rail is the audit file's index (A Intake, B Bank, C GST, D Posting, Q Queries, L Learning). Every screen carries its reference as a stamp (`B1`, `C2`), and exports use the same references, so a printed paper and the screen it came from share one ID. This is the one bold element.
2. **Tickmark column.** The first grid column holds audit tickmarks in mono: ✓ agreed, Δ difference, ? query. They are exported into the working papers.
3. **Sign-off line, not badges.** "Prepared kavya.n 15-12-2026 14:20 · Reviewed: pending" sits as text at the top right of each screen.
4. **Disabled actions say why.** "Post to Tally" is drawn dashed, and the reason sits beside it ("Needs review sign-off and nil suspense").
5. **Basis column.** Every classification shows how it was reached (`Rule 14`, `Memory 14×`, `AI 74%`, `Flag`), so the reviewer sees method and evidence before trusting the confidence figure.

### 4.6 Behaviour

Keyboard first (ARW's Alt-shortcuts shown on buttons, Ctrl+K command palette, F2 to edit a yellow cell, Space for details). Light and dark. Compact or roomy density. Zoom and text size as in ARW. No animation beyond a 120 ms hover tint, and none when the OS asks for reduced motion. Square grid; 3 px radius on controls only.

### 4.7 Mock

`design/VoucherFlow_UI_mock_B1_Bank.html`: one screen (B1 Bank), self-contained, fonts embedded. Click a row to fill the evidence drawer. Use the accent dots or the colour picker to switch accents, and the buttons to switch theme and density. The data is fictional and the balance runs correctly row by row.

---

## 5. Update to the Rust vs Python score (Doc 02 §2.2)

ARW shows a Python desktop app can also run without a network port (pywebview `js_api`). Python's *security surface* score therefore rises from 3 to 4, and its total from 3.55 to **3.70**. Rust stays at **4.05**. Because the reference code is principles-only, neither stack gains on reuse. The recommendation holds, by a narrower margin, and still depends on the Phase 0 kill test.

## 6. Phase 0 additions

1. Licence audit of the §3.2 stack (`cargo-deny`), plus the model-weight licences for ocrs and PaddleOCR.
2. Kill test in two passes (text and scan), compared under the second-reader rule.
3. Income-tax Act 2025 section map and thresholds for FY 2026-27 into `rules/it/2026-27.toml`, verified against the enacted text.
4. Portal-route gate (P17) written into the requirements before any 2B download feature is built.
5. Review of the mock with two article assistants on a real statement: can they classify 50 rows without the mouse?

---

## 7. Design revision 2 (16-12-2026): decisions from the review of the first mock

| # | Decision | Applied as |
|---|---|---|
| D7.1 | Ink tinted to aubergine: **kept** | Tokens unchanged |
| D7.2 | Binding strip on the window's left edge in **off-white**, not the accent | `--bind` #FBFAF9 (light) / #E9E4E7 (dark), 5 px, with a 1 px line on its inner edge so it reads on white. The accent now appears only on working lines (active item, header rule, primary button, stamp). |
| D7.3 | **Balance always visible; minimum sideways scroll** | Auto-fit with frozen panes (below) |
| D7.4 | Menu order: Client data → Posting (sales, purchases) → Bank entries → Queries → Learning rules → Settings (GST portal automation, Tally, Zoho, AI corner) → Reports | Index letters follow the order: **C, P, B, Q, L, S, R** |
| D7.5 | AI corner: any provider the user chooses; redaction and anonymity controls appear once AI is on | Screen S4 in the mock |
| D7.6 | Lightweight in the way Zoho Books is light, but better for an auditor | Principles below |

### 7.1 Index (side menu)

| Letter | Group | Items |
|---|---|---|
| C | Client data | C1 Client profile · C2 Client folder · C3 Masters from Tally |
| P | Posting | P1 Sales · P2 Purchases · P3 GSTR-2B vs purchases · P4 Posting queue |
| B | Bank entries | B1… one per account · BRS vs Tally |
| Q | Queries | Q1 Client query register |
| L | Learning rules | L1 Rules for this client · L2 Rule proposals · L3 Precedents |
| S | Settings | S1 GST portal automation · S2 Tally connection · S3 Zoho connection · S4 AI corner |
| R | Reports | R1 GSTR-1 working · R2 GSTR-3B working · R3 Receipts & payments · R4 Working-paper bundle · R5 Audit trail |

Placement calls I made where the brief was silent (change any):
- GSTR-2B reconciliation sits under **Posting** (P3), because purchases are reconciled before they post.
- The GSTR-1 and GSTR-3B working papers sit under **Reports** (R1, R2).
- JSON-to-Tally import is not a separate item. A GSTR-1 or 2B JSON dropped on Import lands in P1 or P2 as documents, and posts from there.

### 7.2 Auto-fit and frozen panes (grid rule for every screen)

1. **Frozen left:** row number, tickmark and date. **Frozen right:** the running Balance, or the screen's key total column (difference in P3, tax in R1/R2). Header row frozen at the top, totals row at the bottom.
2. Every column carries a minimum width, an ideal width and a priority. On every resize:
   (a) if the minimum widths do not fit, drop the lowest-priority columns first (UTR/ref, then counterparty, then basis, then voucher type) and **show them in the evidence panel** for the selected row; core columns (narration, ledger, amounts) never drop;
   (b) spare width goes first to ideal widths, then to the flexible columns (narration 3 : ledger 2).
3. Sideways scroll appears only when even the core columns cannot fit (below about 1100 px with the panel open). The frozen columns then stay in place, and a soft edge appears on the side that has content hidden.
4. A note under the grid says what happened ("Moved to the evidence panel: UTR / Ref, Counterparty"), so nothing disappears silently.
5. "Hide evidence" gives the grid the panel's width. Dropped columns then come back automatically.

### 7.3 Lightweight, Zoho-style, but better

Taken from Zoho Books' lightness: one search box for everything (Ctrl+K), one "+ Import file" entry point, generous row height by default (30 px; Compact 25 px), light rules instead of boxes, and settings laid out as label-left / controls-right sections.

Better for an auditor:
- Every screen has a working-paper reference and a sign-off line.
- Every figure leads to its source row and file hash.
- The classification basis is visible on every row.
- Disabled actions say why they are disabled.
- AI use is visible in the top bar at all times.
- Totals are ruled the way a working paper is ruled.

### 7.4 AI corner (S4)

- **Mode per client:** Off (rules and memory only) / Local model only / Cloud service, masked. The top bar shows the mode at all times.
- **Provider:** Anthropic, OpenAI, Google Gemini, Mistral, Azure OpenAI, any OpenAI-compatible endpoint, or local Ollama.
  - The user types the model name; VoucherFlow assumes none.
  - Endpoints must be https, or `http://localhost` for a local model.
  - The key is kept in Windows Credential Manager, never in the `.vfw` file.
  - "Test connection" sends a fixed sentence with no client data.
- **Uses**, switchable one by one: ledger suggestion, PDF field reading, recon difference explanation, query drafting. The fixed "never" line covers posting, tax maths, matching, approval and amount changes.
- **Redaction table** (shown when AI is on):
  - Client name and GSTIN are never sent.
  - PAN, and the PAN inside a GSTIN, is replaced by a token.
  - Account numbers keep the last 4 digits.
  - UPI IDs are replaced by a token, keeping the bank handle.
  - Names of individuals are replaced by a token.
  - Company and vendor names are sent as is, because they are needed for classification; this can be switched to tokens.
  - Phone numbers, e-mails and Aadhaar-like numbers are removed.
  - Amounts are sent as is, or rounded to a band.
  - UTR, cheque and reference numbers are removed.
  - A **live preview** shows a real row as stored on this PC beside what would be sent.
- **Records:** time, use, model, rows, payload hash and outcome (accepted / overridden) are kept in the tamper-evident chain and exported with R5. A processor-register reminder (DPDP) stays on the page.

### 7.5 Mock

`design/VoucherFlow_UI_mock_B1_Bank.html` (v2) covers B1 Bank, S1 GST portal automation and S4 AI corner. The other index items open a placeholder. Resize the window to watch columns move to the evidence panel. Scroll sideways at a narrow width to see the frozen panes.
