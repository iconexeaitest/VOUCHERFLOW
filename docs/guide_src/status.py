# One source for the build status: writes docs/07_Build_Status.md and the JSON used by the HTML guide.
B, P, N = "Built", "Partial", "Not started"
AREAS = [
 ("Platform and security", [
  ("Single Windows .exe in Rust, runs offline", B, "5.4 MB; imports only Windows system DLLs"),
  ("Local server: 127.0.0.1, session token, Host and Origin checks, CSP, single instance", B, ""),
  ("Workspace file .vfw (SQLite, one per client and FY)", B, ""),
  ("Hash-chained audit trail with Verify chain", B, "Tamper test detects the changed entry"),
  ("Desktop shell: Tauri 2 window", P, "Edge app window today; Tauri planned"),
  ("Workspace encryption (SQLCipher)", N, ""),
  ("Roles, maker-checker sign-off, period lock", N, ""),
  ("API keys in Windows Credential Manager", N, "No AI calls are made yet"),
  ("Installer, code signing, updater", N, "Zip distribution today"),
  ("Snapshot backup before each posting batch", N, ""),
  ("Folder watcher for client files", N, "Manual import in C2"),
  ("Custom formats .vfrules, .vfwp, .vfq", N, ""),
  ("SBOM and licence gate in CI", P, "THIRD_PARTY_NOTICES.md kept by hand; no CI"),
 ]),
 ("M1 · Import JSON and registers to Tally", [
  ("Sales and purchase registers: CSV, XLS, XLSX, with rate-line merge", B, ""),
  ("GSTR-1 JSON sections b2b, cdnr, b2cs", B, ""),
  ("GSTR-1 JSON sections b2cl, exp, at/atadj, hsn, doc_issue; GSTR-1A", N, ""),
  ("Voucher builder for invoices and notes, with 7 pre-post checks", B, ""),
  ("Post to TallyPrime: one voucher per request, idempotency key, duplicate refusal, unknown result, outbox fallback", B, ""),
  ("UTF-16 request option and strict office-network host check", B, "New in 0.2.0"),
  ("Fetch Tally ledger list; create missing ledgers under a chosen group", B, ""),
  ("Party masters with GSTIN, state and bill-wise details", N, "v2 item V2-2"),
  ("Read-back of each voucher from Tally after posting", N, "v2 item V2-1"),
  ("Zoho Books journal file export", B, ""),
  ("Zoho Books API (OAuth, .in region)", N, ""),
  ("Proof against a real TallyPrime company", N, "Tested on a stand-in server only"),
 ]),
 ("M2 · GSTR-2B reconciliation", [
  ("Passes P1 to P5, AMBIGUOUS, NOT_CAPTURED, VALUE_DIFF buckets", B, ""),
  ("Decisions: accept, reject, add to purchases, raise query, remark; R3 export", B, ""),
  ("RCM, ITC blocked u/s 17(5), 180-day unpaid", P, "RCM shown in R2 and blocked from posting; 17(5) and 180-day not built"),
  ("Carry-forward from earlier periods", N, ""),
  ("Vendor follow-up letters", P, "Queries go to Q1 and export as R5"),
 ]),
 ("M3 · GSTR-1 and GSTR-3B working papers", [
  ("R1 GSTR-1 summary by section, type and rate, with document list", B, ""),
  ("R2 GSTR-3B: 3.1(a), 4A(3), 4A(5), 4B, with ITC per books", B, ""),
  ("Full GSTR-1 tables: B2CS by POS, HSN, documents issued, amendments", N, ""),
  ("GSTR-1 JSON for upload", N, ""),
  ("GSTR-3B credit utilisation (s.49, Rule 88A)", N, ""),
  ("Three-way tie: books, GSTR-1, GSTR-3B", N, ""),
  ("Working-paper bundle .vfwp with sign-off", N, ""),
 ]),
 ("M4 · Bank statement analyser", [
  ("Statement import: CSV, XLS, XLSX with header detection", B, ""),
  ("Balance continuity, swapped-column detection, repeated rows across imports", B, ""),
  ("Opening and closing balances; R10 Receipts & Payments with bank reconciliation", B, "New in 0.2.0"),
  ("Classification: rule, memory, library, Suspense; B2 groups", B, ""),
  ("PDF statements, password-protected PDFs, OCR", N, ""),
  ("Bank presets; UTR and VPA as separate fields", P, "Reference column read; no VPA field"),
  ("Auditor flags", P, "Cash receipt of 2 lakh or more is flagged; 40A(3), round-sum, weekend and TDS-like flags not built"),
  ("Contra pairing across banks; BRS against the Tally bank book", N, ""),
  ("Client query pack .vfq", P, "R5 XLSX today"),
 ]),
 ("Self-learning and AI", [
  ("Corrections to proposals (3 or more, 80% agreement) to approval in L2", B, ""),
  ("L4 Learner health: coverage, replay test, precision per rule, conflicts", B, "New in 0.2.0"),
  ("Rule library, opt-in per client", B, ""),
  ("Similarity worker, extra features, rule ageing, split proposals", N, "v2 items F1 to F4"),
  ("Model worker (cloud or local LLM, masked)", P, "S4 masking preview only; no calls are sent"),
  ("AI governance controls shown in S4", B, ""),
 ]),
 ("Reports, help and tests", [
  ("R1 to R10 on screen and in XLSX: Arial 14/12 pt, client, user, time, chain head", B, ""),
  ("H1 Help in ASD-STE100 wording; F1 per screen", B, "New in 0.2.0"),
  ("PDF summary of reports", N, ""),
  ("21 unit tests; clippy clean", B, ""),
  ("API scenario and browser (Playwright) tests", P, "Run each release, but the scripts are not yet in the repository"),
  ("Property tests, golden XML in a real Tally, frozen 1,000-line bank set", N, ""),
 ]),
]
NEXT = [
 ("0.2.x", "Your Windows test", "Fix what your Notepad feedback lists. Move the API and browser test scripts into the repository."),
 ("0.3", "Prove Tally", "Golden vouchers imported into a real TallyPrime company. Read-back verification (V2-1). Party masters with GST details (V2-2)."),
 ("0.4", "Returns papers", "Full GSTR-1 tables and upload JSON; 3B utilisation; three-way tie."),
 ("0.5", "Bank depth", "PDF statements and OCR; 40A(3), round-sum and TDS-like flags; contra pairing; BRS against Tally."),
 ("0.6", "Learner v2", "Similarity worker, rule ageing and split proposals (F1 to F4); optional masked model worker (F7)."),
 ("0.7", "Hardening", "SQLCipher, roles and sign-off, period lock, backups, installer, code signing, SBOM in CI."),
 ("1.0", "Release", "All v1.0 plan items closed; reviewer sign-off on two anonymised client periods."),
]
import json, sys, collections
def counts(items): c=collections.Counter(s for _,s,_ in items); return c[B],c[P],c[N]
allitems=[i for _,its in AREAS for i in its]; tb,tp,tn=counts(allitems)
md=[]
md.append("# 07 · Build status at version 0.2.0\n")
md.append("Status date: 16-12-2026. Branch `claude/stoic-sagan-4bo00z`. Measured against the v1.0 plan in [01](01_Evaluation_and_Build_Plan.md), with the v2 items in [05](05_Tally_Integration_v2.md) and [06](06_Internal_Agent_Framework.md).\n")
md.append("## 1. Answer first\n")
md.append(f"All four modules work end to end at their core: import, check, post and report. They are **not** complete against the v1.0 plan. Of {len(allitems)} plan items, **{tb} are built, {tp} are partial and {tn} are not started**. Version 0.2.0 is a Stage 1 prototype for internal firm use, as agreed. It is not yet a v1.0 release.\n")
md.append("Two facts limit what 0.2.0 proves:\n\n- Posting was tested against a stand-in Tally server, not a real TallyPrime company.\n- The Windows .exe was built and checked here but not run on Windows. Your test is the first run.\n")
md.append("## 2. Summary by area\n\n| Area | Built | Partial | Not started |\n|---|---:|---:|---:|")
for a,its in AREAS:
    b,p,n=counts(its); md.append(f"| {a} | {b} | {p} | {n} |")
md.append(f"| **Total** | **{tb}** | **{tp}** | **{tn}** |\n")
md.append("## 3. Item status\n")
for a,its in AREAS:
    md.append(f"### {a}\n\n| Item | Status | Note |\n|---|---|---|")
    for it,s,note in its: md.append(f"| {it} | {s} | {note} |")
    md.append("")
md.append("## 4. What changed in 0.2.0\n\n- R10 Receipts & Payments with bank reconciliation, in XLSX.\n- Opening and closing balances per bank in B3, written to the audit trail.\n- Swapped withdrawal and deposit columns found from the running balance.\n- L4 Learner health: an eval that runs on the PC.\n- H1 Help in ASD-STE100 wording, opened with F1.\n- Optional UTF-16 requests to Tally; strict host check.\n- Fixes from the code audit: a crash on non-ASCII GSTIN cells; Re-apply rules could change rows already confirmed in Tally; the Suspense count was overstated; dead code removed.\n")
md.append("## 5. Next releases\n\n| Version | Focus | Scope |\n|---|---|---|")
for v,f,sc in NEXT: md.append(f"| {v} | {f} | {sc} |")
md.append("\nThe order puts proof against real Tally first, because every module posts through it. No week estimates are given here; they follow the Tally proof in 0.3.\n")
md.append("## 6. Visual guide\n\n[VoucherFlow_Guide.html](VoucherFlow_Guide.html) shows the workflow, the main mechanisms, every help topic with an example screen, and this status. Open it in a browser.\n")
open(sys.argv[1],"w").write("\n".join(md))
json.dump({"areas":[{"a":a,"items":[{"i":i,"s":s,"n":n} for i,s,n in its]} for a,its in AREAS],"next":[{"v":v,"f":f,"s":s} for v,f,s in NEXT],"tot":[tb,tp,tn]},open(sys.argv[2],"w"))
print(tb,tp,tn,len(allitems))
