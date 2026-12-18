# One source for the build status: writes docs/07_Build_Status.md and the JSON used by the HTML guide.
B, P, N = "Built", "Partial", "Not started"
AREAS = [
 ("Platform and security", [
  ("Single Windows .exe in Rust, runs offline", B, "About 30 MB with the OCR models built in"),
  ("Local server: 127.0.0.1, session token, Host and Origin checks, CSP, single instance", B, ""),
  ("Workspace file .vfw (SQLite, one per client and FY)", B, ""),
  ("Data folder chosen by the user; per-client folder", B, "New in 0.5.0 beta 1: default is data beside the program; any pasted folder (synced drive); a client can live in its own folder with its backups, inbox and outbox"),
  ("Hash-chained audit trail with Verify chain", B, "Tamper test detects the changed entry"),
  ("Desktop shell: Tauri 2 window", B, "New in 0.4.0: WebView2 window, no console; falls back to Edge if WebView2 is missing"),
  ("Workspace encryption (SQLCipher)", B, "New in 0.4.0: AES-256; key in Credential Manager; recovery key in S5; older files encrypted on open"),
  ("Roles, maker-checker sign-off, period lock", P, "S5: reviewer must differ from preparer; lock blocks posting. Roles by Windows login deferred by decision"),
  ("API keys in Windows Credential Manager", B, "New in 0.3.0; also Zoho secret and refresh token"),
  ("Installer, code signing, updater", P, "Per-user NSIS installer with the Tauri exe; signing needs the firm's certificate; updater after a release host is chosen"),
  ("Snapshot backup before each posting batch", B, "New in 0.3.0; keeps 30; restore as a copy"),
  ("Folder watcher for client files", P, "Inbox folder with Scan now; automatic watching not built"),
  ("Custom formats .vfrules, .vfwp, .vfq", B, "New in 0.3.0; SHA-256 checks on .vfrules and .vfwp"),
  ("SBOM and licence gate in CI", B, "cargo-deny and CycloneDX SBOM; CI workflow in .github"),
 ]),
 ("M1 · Import JSON and registers to Tally", [
  ("Sales and purchase registers: CSV, XLS, XLSX, with rate-line merge", B, "HSN, quantity and UQC columns read"),
  ("Returns into books: GSTR-1 to sales, GSTR-2B to purchases", B, "Check log 17-12-2026: GSTR-1 JSON already became postable sales on import; GSTR-2B had only the one-invoice P3 path. 0.5.0 beta 1 adds a dedicated C2 panel and a bulk 'Book 2B invoices as purchases' (no duplicates, RCM left for a journal)"),
  ("GSTR-1 JSON sections b2b, cdnr, b2cs", B, ""),
  ("GSTR-1 JSON sections b2cl, exp, at/atadj, hsn, doc_issue; GSTR-1A", B, "New in 0.3.0, with amendment sections"),
  ("Data route per client (manual / GSP API / automated portal session), office switch off by default", B, "S1; ARW model. Switch needs terms confirmation and a written-permission reference; who and when recorded. Live portal walk untested: your first run"),
  ("Voucher builder for invoices and notes, with pre-post checks", B, "Lock date, paired rows and unconfirmed suggestions now blocked"),
  ("Post to TallyPrime: one voucher per request, idempotency key, duplicate refusal, unknown result, outbox fallback", B, ""),
  ("UTF-16 request option and strict office-network host check", B, ""),
  ("Fetch Tally ledger list; create missing ledgers", B, "0.5.0: through the masters plan in C3, each ledger under its own group"),
  ("Party masters with GSTIN, state and bill-wise details", B, "New in 0.3.0; outbox XML when Tally is offline"),
  ("Read-back of each voucher from Tally after posting", B, "New in 0.3.0; also resolves unknown results"),
  ("Zoho Books journal file export", B, ""),
  ("Zoho Books API (OAuth, .in region)", B, "New in 0.3.0; 0.5.0 posts party lines to receivables or payables with the contact; tested on a stand-in, not a live Zoho org"),
  ("Rate-wise bulk ledger map for sales and purchases, with rate-wise tax ledgers", B, "New in 0.5.0: P5; local, inter-state and export; one line per rate on a two-rate invoice; firm templates"),
  ("Masters before entries: missing ledgers created first in Tally (with GST details) and in Zoho (accounts and contacts)", B, "New in 0.5.0; group from C3, party, role, bank or the chart library, else the voucher is blocked"),
  ("XML import file when Tally does not answer; Tally ledger list read from an exported XML", B, "New in 0.5.0: masters first in the file; Save XML file in the result; C3 import"),
  ("Proof against a real TallyPrime company", P, "Your live test with client data; kit in docs/08"),
 ]),
 ("M2 · GSTR-2B reconciliation", [
  ("Passes P1 to P5, AMBIGUOUS, NOT_CAPTURED, VALUE_DIFF buckets", B, ""),
  ("Decisions: accept, reject, add to purchases, raise query, remark; R3 export", B, ""),
  ("RCM, ITC blocked u/s 17(5), 180-day unpaid", B, "R13; 17(5) is a keyword screen for review, not a decision"),
  ("Carry-forward from earlier periods", B, "R13 carry-forward sheet"),
  ("Vendor follow-up letters", B, "R13 Write vendor letters"),
 ]),
 ("M3 · GSTR-1 and GSTR-3B working papers", [
  ("R1 GSTR-1 summary by section, type and rate, with document list", B, ""),
  ("R2 GSTR-3B: 3.1(a), 4A(3), 4A(5), 4B, with ITC per books", B, ""),
  ("Full GSTR-1 tables: B2CS by POS, HSN, documents issued, amendments", B, "R11"),
  ("GSTR-1 JSON for upload", B, "Offline-tool layout; check in the GST offline tool before upload"),
  ("GSTR-3B credit utilisation (s.49, Rule 88A)", B, "R12; property-tested"),
  ("Three-way tie: books, GSTR-1, GSTR-3B", B, "R12; 3B figures typed from the filed return"),
  ("Working-paper bundle .vfwp with sign-off", B, "S5"),
 ]),
 ("M4 · Bank statement analyser", [
  ("Statement import: CSV, XLS, XLSX with header detection", B, ""),
  ("Balance continuity, swapped-column detection, repeated rows across imports", B, ""),
  ("Opening and closing balances; R10 Receipts & Payments with bank reconciliation", B, ""),
  ("Classification: rule, memory, library, Suspense; B2 groups", B, "Beta 1.5: chain C1 with an orchestrator and nine agents (L6), agent trust learned from corrections, cross-client votes kept on this PC, Audit agent against duplicate ledgers, GSTIN names, DPDP erasure (doc 13). 0.5.0 beta 1: filter on every list, bulk set, rule from filter with automatic code U0001; new ledger from a Suspense group"),
  ("Bank statement profiles learned from clean reads (CB_BKST_V1)", B, "New in 0.5.0 beta 1: bank from the heading lines only; same layout recognised; new layout gets the next version"),
  ("Client query pack: replies to ledger suggestions", B, "New in 0.5.0 beta 1: suggestion from the client's words, person accepts or overrides; applies to the row or the whole Suspense group"),
  ("PDF statements, password-protected PDFs, OCR", B, "New in 0.4.0: ocrs engine on the PC for scanned PDFs, PNG and JPEG"),
  ("Bank presets; UTR and VPA as separate fields", B, "New in 0.4.0: B4 bank formats, also Amount + Dr/Cr and month-first dates"),
  ("Auditor flags", B, "Cash limits and TDS type cited to the IT Act 2025 (1961 in brackets); round sums; Sunday; R14"),
  ("Contra pairing across banks; BRS against the Tally bank book", B, "R14 and R15"),
  ("Client query pack .vfq", B, "Export and reply import"),
 ]),
 ("Self-learning and AI", [
  ("Corrections to proposals (3 or more, 80% agreement) to approval in L2", B, ""),
  ("L4 Learner health: coverage, replay test, precision per rule, conflicts", B, ""),
  ("Rule library, opt-in per client", B, ""),
  ("Bulk rule proposals for Suspense groups; bulk approve, rule, global rule or reject", B, "New in 0.5.0: L2; nearest classified row or chart-library keyword; preview of rows covered"),
  ("Global and client-specific rules", B, "New in 0.5.0: L5; encrypted firm store; off per client until switched on; client rules and memory first; per-client opt-out, share and adopt"),
  ("Ledger suggestions from learning, the books and a chart library", B, "New in 0.5.0: about 400 standard ledgers with Tally group and Zoho account type; suggestion test in L4"),
  ("Similarity worker, extra features, rule ageing, split proposals", B, "New in 0.4.0: splits by ledger and cost centre, split rules, split proposals in L2"),
  ("Model worker (cloud or local LLM, masked)", B, "New in 0.3.0; masked prompt, ledger allow-list, person confirms, every call logged"),
  ("AI governance controls shown in S4", B, ""),
 ]),
 ("Reports, help and tests", [
  ("R1 to R15 on screen and in XLSX: Arial 14/12 pt, client, user, time, chain head", B, "R11 to R15 new in 0.3.0"),
  ("H1 Help in ASD-STE100 wording; F1 per screen", B, "Topics for R11 to R15 and S5 added"),
  ("PDF summary of reports", B, "Export PDF on every report"),
  ("53 unit, property and golden tests; clippy clean", B, ""),
  ("API scenario and browser (Playwright) tests", B, "136 API checks and a 39-screen walk with the 0.5 actions, in tests/"),
  ("Property tests, golden XML in a real Tally, frozen 1,000-line bank set", P, "Property and frozen set built; golden XML proved in your live Tally test"),
 ]),
]
NEXT = [
 ("0.5.0 beta 1", "Your live test", "Run the beta on Windows with live data and a TallyPrime company. Keep the recovery key. Check the masters it creates (groups, GST duty heads) and the rate-wise vouchers in the Day Book. First live walk of the automated portal session. Note what to fix."),
 ("0.5.0", "Release hygiene", "Code signing with the firm's certificate; updater once a release host is chosen; automatic inbox watching if wanted."),
 ("1.0", "Release", "Roles by Windows login; reviewer sign-off on two anonymised client periods."),
]
import json, sys, collections
def counts(items): c=collections.Counter(s for _,s,_ in items); return c[B],c[P],c[N]
allitems=[i for _,its in AREAS for i in its]; tb,tp,tn=counts(allitems)
md=[]
md.append("# 07 · Build status at version 0.5.0 beta 1.5\n")
md.append("Status date: 17-12-2026. Branch `claude/stoic-sagan-4bo00z`. Measured against the v1.0 plan in [01](01_Evaluation_and_Build_Plan.md), with the v2 items in [05](05_Tally_Integration_v2.md) and [06](06_Internal_Agent_Framework.md).\n")
md.append("## 1. Answer first\n")
md.append(f"All four modules work end to end at their core: import, check, post and report. Of {len(allitems)} plan items, **{tb} are built, {tp} are partial and {tn} {"is" if tn==1 else "are"} not started**. Version 0.5.0 beta 1 is a Stage 1 build for internal firm use, as agreed. It is not yet a v1.0 release.\n")
md.append("Two facts limit what 0.5.0 beta 1 proves:\n\n- Posting was tested against a stand-in Tally server, not a real TallyPrime company.\n- The Windows .exe was built and checked here but not run on Windows. Your test is the first run.\n")
md.append("## 2. Summary by area\n\n| Area | Built | Partial | Not started |\n|---|---:|---:|---:|")
for a,its in AREAS:
    b,p,n=counts(its); md.append(f"| {a} | {b} | {p} | {n} |")
md.append(f"| **Total** | **{tb}** | **{tp}** | **{tn}** |\n")
md.append("## 3. Item status\n")
for a,its in AREAS:
    md.append(f"### {a}\n\n| Item | Status | Note |\n|---|---|---|")
    for it,s,note in its: md.append(f"| {it} | {s} | {note} |")
    md.append("")
md.append("## 4. What changed in 0.5.0 beta 1\n\n- Filter box on every list; bulk set; B1 Rule from filter; rules numbered U0001 and G0001 by the app, no priority to type.\n- B2 New ledger with a suggested group; statement profiles such as CB_BKST_V1 (B4); client replies give ledger suggestions (Q1).\n- Returns into books panel in C2 with bulk GSTR-2B to purchases; data folder chosen by the user and per-client folders (C1).\n- Code audit: one helper for the Tally ledger cache (was six copies), one rule preview (was two), and the older one-group ledger creation and separate party-master paths removed in favour of the masters step. Defect fixed in review: a UPI handle such as okaxis in a narration could name the wrong bank.\n- L2: bulk proposals for every Suspense group, from the nearest classified row or the chart library; bulk decisions.\n- L5: global rules in an encrypted firm store, opt-in per client, with per-client opt-out; L1 shares a client rule with the firm.\n- Ledger suggestions in every ledger box: learning first, then the books, then about 400 standard ledgers with Tally group and Zoho account type. L4 scores the suggester.\n- P5: rate-wise ledger map for sales and purchases, with rate-wise tax ledgers and firm templates.\n- Masters before entries in Tally and Zoho; XML import file with masters first when Tally does not answer; Tally ledger list from an XML export.\n")
md.append("## 4a. What changed in 0.4.0\n\n- Tauri 2 desktop window (WebView2); no console window; Edge fallback.\n- SQLCipher encryption of every workspace and backup; key in Windows Credential Manager; recovery key in S5; bring a workspace from another PC in C1; plain files from 0.3.0 encrypted on first open.\n- OCR of scanned bank statements (PDF, PNG, JPEG) on the PC with the open-source ocrs engine.\n- B4 bank formats: define the columns of any bank, including Amount with Dr/Cr and month-first dates.\n- Split entries: one bank row across ledgers and cost centres (divisions); split rules; split proposals in L2; R4 and R10 show split ledgers.\n\n0.3.0 added the GST papers R11 to R13, bank flags and BRS (R14, R15), Tally read-back and party masters, the Zoho API, AI suggestions and S5 sign-off.\n")
md.append("## 5. Next releases\n\n| Version | Focus | Scope |\n|---|---|---|")
for v,f,sc in NEXT: md.append(f"| {v} | {f} | {sc} |")
md.append("\nThe order puts proof against real Tally first, because every module posts through it. No week estimates are given here; they follow the Tally proof in 0.3.\n")
md.append("## 6. Visual guide\n\n[VoucherFlow_Guide.html](VoucherFlow_Guide.html) shows the workflow, the main mechanisms, every help topic with an example screen, and this status. Open it in a browser.\n")
open(sys.argv[1],"w").write("\n".join(md))
json.dump({"areas":[{"a":a,"items":[{"i":i,"s":s,"n":n} for i,s,n in its]} for a,its in AREAS],"next":[{"v":v,"f":f,"s":s} for v,f,s in NEXT],"tot":[tb,tp,tn]},open(sys.argv[2],"w"))
print(tb,tp,tn,len(allitems))
