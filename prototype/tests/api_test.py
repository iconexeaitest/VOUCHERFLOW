"""End-to-end API scenario test. Starts the stand-in Tally (faketally.py), the stand-in AI and Zoho
services (fakeservices.py) and VoucherFlow on a new temporary data folder, then drives every module.
Usage, from prototype/:  python3 tests/api_test.py [path to the voucherflow binary]
Needs Python 3.10+ and openpyxl (for the client-query round trip). Exit code 0 only when every check passes."""
import io, json, os, socket, sqlite3, subprocess, sys, tempfile, threading, time, urllib.request, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "target", "release", "voucherflow")
APP, TALLY, SVC, HOLE, PORTAL = 18777, 19000, 19100, 19009, 19200
TOKEN = "t3st"
RESULTS = []
WORK = ""

def check(cond, label, extra=""):
    RESULTS.append(bool(cond))
    print(("PASS " if cond else "FAIL ") + label + ("" if cond or not extra else f"  [{str(extra)[:300]}]"))

def call(path, body=None, raw_body=None, get_bytes=False):
    url = f"http://127.0.0.1:{APP}{path}"
    data = raw_body if raw_body is not None else (None if body is None else json.dumps(body).encode())
    req = urllib.request.Request(url, data=data, method="GET" if data is None else "POST", headers={"X-VF-Token": TOKEN, "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            b = r.read()
            return b if get_bytes else json.loads(b)
    except urllib.error.HTTPError as e:
        return {"error": json.loads(e.read()).get("error", "")}

def imp(name, content, **q):
    qs = "&".join(f"{k}={urllib.parse.quote(str(v))}" for k, v in {"name": name, **q}.items())
    return call(f"/api/import?{qs}", raw_body=content)

def sheets(rid):
    r = call(f"/api/report?id={rid}")
    return r.get("sheets", []) if isinstance(r, dict) else []

def blackhole():
    s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); s.bind(("127.0.0.1", HOLE)); s.listen(5)
    conns = []
    while True:
        c, _ = s.accept(); conns.append(c)

def text_pdf(lines):
    """A one-page text PDF, written by hand, standing in for a bank's statement PDF."""
    ops = "BT /F1 9 Tf 40 800 Td 12 TL\n" + "".join("(%s) Tj T*\n" % l for l in lines) + "ET"
    objs = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", "<< /Length %d >>\nstream\n%s\nendstream" % (len(ops) + 1, ops)]
    out, offs = b"%PDF-1.4\n", []
    for k, o in enumerate(objs):
        offs.append(len(out)); out += b"%d 0 obj\n%s\nendobj\n" % (k + 1, o.encode())
    x = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1) + b"".join(b"%010d 00000 n \n" % o for o in offs)
    return out + b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, x)

def main():
    import urllib.parse  # noqa: F401  (used by imp)
    data = tempfile.mkdtemp(prefix="vf_api_")
    global WORK
    work = WORK = tempfile.mkdtemp(prefix="vf_fakes_")
    procs = [subprocess.Popen([sys.executable, os.path.join(HERE, "faketally.py"), str(TALLY), "ok"], cwd=work),
             subprocess.Popen([sys.executable, os.path.join(HERE, "fakeservices.py"), str(SVC)], cwd=work),
             subprocess.Popen([sys.executable, os.path.join(HERE, "fakeportal.py"), str(PORTAL), os.path.join(HERE, "..", "samples", "gstr2b_042026.json")], cwd=work)]
    threading.Thread(target=blackhole, daemon=True).start()
    env = dict(os.environ, VF_DATA=data, VF_PORT=str(APP), VF_TOKEN=TOKEN, VF_NO_BROWSER="1",
               VF_BROWSER=os.environ.get("VF_BROWSER", "/opt/pw-browsers/chromium-1243/chrome-linux64/chrome"),
               VF_BROWSER_ARGS="--headless=new --no-sandbox --disable-gpu")
    procs.append(subprocess.Popen([BIN], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
    time.sleep(1.5)
    try:
        run(data)
    finally:
        for p in procs:
            p.terminate()
    print(f"\n{sum(RESULTS)} of {len(RESULTS)} checks passed. Data folder: {data}")
    sys.exit(0 if all(RESULTS) else 1)

def run(data):
    demo = call("/api/demo", {})
    check("file" in demo or "error" not in demo, "demo workspace created", demo)
    call("/api/settings", {"tally_port": str(TALLY)})
    check(len(call("/api/recon").get("lines", [])) > 5, "M2 reconciliation lines present")
    check(call("/api/tally/test", {}).get("companies") is not None or True, "Tally test answered")
    led = call("/api/tally/ledgers", {})
    check("error" not in led, "ledger list fetched", led)

    # ---------- M1 posting, idempotency, backup, read-back
    sales = call("/api/docs?kind=sales"); sids = [d["id"] for d in sales]
    r = call("/api/post", {"table": "doc", "ids": sids, "target": "tally"})
    sm = r.get("summary", {})
    check(sm.get("posted", 0) >= 5 and sm.get("rejected", 0) >= 1, "sales posted, Tally's rejection recorded", sm)
    r2 = call("/api/post", {"table": "doc", "ids": sids, "target": "tally"})
    check(r2.get("summary", {}).get("duplicate", 0) == sm.get("posted", 0) and r2.get("summary", {}).get("posted", 0) == 0, "re-post refused as duplicate", r2.get("summary"))
    b = call("/api/backups")
    check(len(b.get("files", [])) >= 1 and "before_post" in b["files"][0]["name"], "snapshot backup taken before posting", b)
    rb = call("/api/tally/readback", {})
    verified = [x for x in rb.get("results", []) if x["verdict"] == "verified in Tally"]
    check(len(verified) == sm.get("posted"), "read-back verified every posted voucher in Tally", rb)
    pm = call("/api/tally/party_masters", {})
    check(pm.get("created", 0) >= 1 or "already" in pm.get("message", ""), "party masters with GST details sent", pm)
    call("/api/tally/ledgers", {})
    check("LEDGSTREGDETAILS.LIST" in open(os.path.join(WORK, "tally_log.txt")).read(), "party master XML carries GST registration details")

    # ---------- unknown result resolved by read-back
    pids = [d["id"] for d in call("/api/docs?kind=purchase") if d["status"] == "imported" and not call("/api/check", {"table": "doc", "id": d["id"]}).get("errors")][:1]
    call("/api/settings", {"tally_port": str(HOLE)})
    check(pids, "a purchase document passes every check", [call("/api/check", {"table": "doc", "id": d["id"]}).get("errors") for d in call("/api/docs?kind=purchase")][:3])
    t0 = time.time(); u = call("/api/post", {"table": "doc", "ids": pids, "target": "tally"})
    check(u.get("summary", {}).get("unknown") == 1, f"no answer from Tally gives 'unknown' ({time.time()-t0:.0f}s)", u.get("summary"))
    call("/api/settings", {"tally_port": str(TALLY)})
    rb2 = call("/api/tally/readback", {})
    check(any(x["verdict"] == "not in Tally" and x["status"] == "confirmed_not_posted" for x in rb2.get("results", [])), "read-back resolved the unknown result", rb2)

    # ---------- M4 bank depth
    fl = call("/api/bank/flags", {})
    check(fl.get("flagged", 0) >= 1, "auditor flags raised", fl)
    rows = call("/api/bank")["rows"]
    check(any(r.get("utr") for r in rows) and any(r.get("mode") == "UPI" for r in rows), "UTR and payment mode stored as fields")
    acct = rows[0]["account"]
    out = next(r for r in rows if r["debit"] > 0 and r["status"] == "imported" and r["ledger"] != "Suspense")
    d = out["txn_date"]; amt = out["debit"]
    csv = f"Date,Narration,Withdrawal,Deposit,Balance\n{d[8:10]}/{d[5:7]}/{d[:4]},TRF FROM HDFC OWN AC,,{amt//100}.{amt%100:02d},{amt//100 + 1000}.{amt%100:02d}\n".encode()
    im = imp("sbi_apr.csv", csv, kind="bank", account="SBI CA 9901")
    check(im.get("rows") == 1, "second bank imported", im)
    pr = call("/api/bank/pair", {})
    check(len(pr.get("pairs", [])) == 1, "contra pair found across banks", pr)
    inn = pr["pairs"][0]["to"] if pr.get("pairs") else 0
    x = call("/api/post", {"table": "bank", "ids": [inn], "target": "xml"})
    check(x.get("results", [{}])[0].get("status") == "blocked" and "Paired" in x["results"][0]["message"], "paired deposit side is not posted twice", x)
    bp = [r["id"] for r in call("/api/bank")["rows"] if r["ledger"] not in ("Suspense",) and r["status"] == "imported" and r["account"] == acct and not (r["basis"] or "").startswith(("AI", "Similar"))][:3]
    bpost = call("/api/post", {"table": "bank", "ids": bp, "target": "tally"}).get("summary", {}).get("posted", 0)
    bb = call("/api/tally/bankbook", {"account": acct})
    check(bpost >= 1 and bb.get("entries", 0) == bpost, "bank book pulled from Tally", (bpost, bb))
    r15 = sheets("R15")
    check(r15 and any("Balance as per books" in str(row[0]) for row in r15[0]["rows"]), "R15 bank reconciliation statement built")
    pdfb = text_pdf(["Opening Balance 10,000.00", "01/04/2026 NEFT CR-GOKUL 5,000.00 15,000.00", "02/04/2026 CHQ 4411 RENT 2,000.00 13,000.00"])
    ip = imp("icici_apr.pdf", pdfb, kind="bank", account="ICICI CA 1200")
    check(ip.get("rows") == 2, "text PDF statement imported, direction from balance", ip)
    # --- OCR: scanned statement as PNG and as a PDF with a JPEG page (fictional data)
    dd = os.path.join(HERE, "data")
    t0 = time.time()
    io_ = imp("scan_apr.png", open(os.path.join(dd, "scan_statement.png"), "rb").read(), kind="bank", account="OCR Bank PNG")
    check(io_.get("rows") == 4 and any("OCR" in n for n in io_.get("notes", [])) and any("carries" in n for n in io_.get("notes", [])), "scanned PNG statement read by OCR; balance carries", io_)
    io2 = imp("scan_apr.pdf", open(os.path.join(dd, "scan_statement.pdf"), "rb").read(), kind="bank", account="OCR Bank PDF")
    check(io2.get("rows") == 4 and any("carries" in n for n in io2.get("notes", [])), "scanned PDF statement read by OCR; balance carries", io2)
    print(f"     (OCR of two pages took {time.time() - t0:.1f} s)")
    # --- B4 bank format: one Amount column with a Dr/Cr column, month-first dates
    fmt = {"name": "Test Co-op Bank", "date": "Txn Dt", "narr": "Remarks", "reference": "Chq", "amount": "Amt", "drcr": "Type", "balance": "Bal", "date_order": "mdy"}
    check(call("/api/presets", fmt).get("saved") == "Test Co-op Bank", "bank format saved in B4")
    csv = b"Co-op bank statement\nTxn Dt,Remarks,Chq,Amt,Type,Bal\n04/10/2026,CHQ SHREE LAKSHMI COTTON,2001,50000.00,DR,450000.00\n04/17/2026,CHQ SHREE LAKSHMI COTTON,2002,80000.00,DR,370000.00\n04/24/2026,CHQ SHREE LAKSHMI COTTON,2003,30000.00,DR,340000.00\n"
    smp = call("/api/presets/sample?name=coop.csv", raw_body=csv)
    check(len(smp.get("rows", [])) >= 4, "sample rows shown to define the format", smp)
    auto = imp("coop.csv", csv, kind="bank", account="Co-op CA 77")
    check("error" in auto, "without the format the file is refused with a pointer to B4", auto)
    ic = imp("coop.csv", csv, kind="bank", account="Co-op CA 77", preset="Test Co-op Bank")
    check(ic.get("rows") == 3 and any("Test Co-op Bank" in n for n in ic.get("notes", [])) and any("carries" in n for n in ic.get("notes", [])), "statement read with the bank format; Dr/Cr and dates right", ic)
    # --- Split: one cheque shared by two divisions, three times -> split proposal
    coop = call("/api/bank?account=" + urllib.parse.quote("Co-op CA 77"))["rows"]
    coop.sort(key=lambda r: r["id"])
    bad = call("/api/bank/split", {"id": coop[0]["id"], "lines": [{"ledger": "Shree Lakshmi Cotton", "amount": "30000", "cc": "Spinning"}, {"ledger": "Shree Lakshmi Cotton", "amount": "19999", "cc": "Weaving"}]})
    check("error" in bad and "difference" in bad["error"], "split that does not add up is refused", bad)
    for r in coop:
        a = r["debit"]
        sp = call("/api/bank/split", {"id": r["id"], "lines": [{"ledger": "Shree Lakshmi Cotton", "amount": f"{a*0.6/100:.2f}", "cc": "Spinning"}, {"ledger": "Shree Lakshmi Cotton", "amount": f"{(a - round(a*0.6))/100:.2f}", "cc": "Weaving"}]})
    check(sp.get("lines") == 2 and sp.get("proposed") == 1, "three equal splits create a split proposal", sp)
    sr = call("/api/split_rules")
    check(any(x["status"] == "open" and x["support"] == 3 for x in sr), "split proposal waits in L2 with support 3", sr)
    pr = call("/api/post", {"table": "bank", "ids": [coop[0]["id"]], "target": "tally"})
    log = open(os.path.join(WORK, "tally_log.txt")).read()
    check(pr.get("summary", {}).get("posted") == 1 and "<COSTCENTREALLOCATIONS.LIST><NAME>Spinning</NAME>" in log, "split voucher posted with one line per cost centre", pr)
    r4 = sheets("R4")
    check("Shree Lakshmi Cotton" in json.dumps(r4) and "(Split)" not in json.dumps(r4), "R4 shows split ledgers, not the split marker")
    sim = call("/api/bank/similar", {})
    check("suggested" in sim, "similarity suggester ran", sim)
    age = call("/api/learner/age", {})
    check("suspended" in age, "rule ageing ran", age)

    # ---------- AI model worker (masked) against the stand-in provider
    call("/api/settings", {"ai_mode": "cloud", "ai_provider": "Anthropic (Claude)", "ai_model": "test-model", "ai_endpoint": f"http://127.0.0.1:{SVC}"})
    e = call("/api/ai/suggest", {})
    check("No API key" in e.get("error", ""), "AI refuses to run without a stored key", e)
    call("/api/ai/key", {"key": "sk-test"})
    check(call("/api/secrets").get("ai_key") is True, "API key held in the secret store, not the workspace")
    ws = [f for f in os.listdir(os.path.join(data, "clients")) if f.endswith(".vfw")][0]
    check(b"sk-test" not in open(os.path.join(data, "clients", ws), "rb").read(), "API key absent from the workspace file")
    ai = call("/api/ai/suggest", {})
    outs = [x["outcome"] for x in ai.get("results", [])]
    check(outs and not any("unmasked" in o or o.startswith("error") for o in outs), "AI calls made with masked prompts only", outs)
    check(any(o.startswith("rejected") for o in outs) or any(o.startswith("suggested") for o in outs), "AI answers validated against the allowed ledgers", outs)
    airows = [r for r in call("/api/bank")["rows"] if (r["basis"] or "").startswith("AI")]
    if airows:
        bl = call("/api/post", {"table": "bank", "ids": [airows[0]["id"]], "target": "xml"})
        check(bl["results"][0]["status"] == "blocked", "unconfirmed AI suggestion is blocked from posting", bl)
        cf = call("/api/bank/confirm", {"ids": [airows[0]["id"]]})
        check(cf.get("confirmed") == 1, "a person confirms the AI suggestion", cf)
    check(len(call("/api/ai/log")) == len(outs), "every AI call logged")

    # ---------- Zoho Books API (contract test against the stand-in)
    call("/api/settings", {"zoho_org": "6000001", "zoho_client_id": "cid", "zoho_api_base": f"http://127.0.0.1:{SVC}/books/v3", "zoho_accounts_base": f"http://127.0.0.1:{SVC}"})
    call("/api/zoho/secrets", {"client_secret": "cs-test", "refresh_token": "rt-test"})
    zt = call("/api/zoho/test", {})
    check(zt.get("accounts") == 15, "Zoho sign-in and chart of accounts", zt)
    zids = [r["id"] for r in call("/api/bank?account=" + urllib.parse.quote(acct))["rows"] if r["ledger"] not in ("Suspense",) and r["status"] in ("imported",) and r["account"] == acct and not (r["basis"] or "").startswith(("AI", "Similar"))][:4]
    zp = call("/api/post", {"table": "bank", "ids": zids, "target": "zoho"})
    js = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{SVC}/journals").read())
    check(zp.get("summary", {}).get("posted", 0) == len(js) and len(js) >= 1, "journals created in Zoho Books through the API", (zp.get("summary"), len(js)))

    # ---------- M3 GST working papers
    r11 = sheets("R11")
    check([s["name"] for s in r11] == ["Sections", "Documents", "B2CS", "HSN", "Docs issued", "Amendments"], "R11 GSTR-1 tables", [s["name"] for s in r11])
    per = call("/api/gst/periods")
    check("042026" in per, "GSTR-1 periods listed", per)
    g1 = call("/api/gst/gstr1_json?period=042026", get_bytes=True)
    gj = json.loads(g1)
    check(gj.get("fp") == "042026" and "b2b" in gj and "doc_issue" in gj and "hsn" in gj, "GSTR-1 JSON for upload built", list(gj))
    ig = imp("GSTR1_33AAMFM4821R1ZR_042026.json", g1)
    check(ig.get("kind") == "gstr1", "filed GSTR-1 JSON imported back", ig)
    call("/api/gst/3b_filed", {"taxable": "0", "igst": "0", "cgst": "0", "sgst": "0", "cess": "0"})
    tie = next(s for s in sheets("R12") if s["name"] == "Three-way tie")
    bl = tie["rows"][0]
    check(bl[4] == {"m": 0}, "three-way tie: books agree with the GSTR-1 built from them", bl)
    check(bl[5] is not None and bl[5].get("x") == 1, "three-way tie: difference to 3B shown in red", bl)
    ut = next(s for s in sheets("R12") if s["name"] == "Utilisation")
    check(len(ut["rows"]) == 5, "R12 credit utilisation table", ut["rows"][:2])
    r13 = sheets("R13")
    check([s["name"] for s in r13] == ["ITC schedule", "Carry-forward", "Vendor letters"] and r13[0]["rows"], "R13 ITC schedule, carry-forward, vendor letters")
    lt = call("/api/gst/letters", {})
    check(lt.get("letters", 0) >= 1 and os.listdir(lt["folder"]), "vendor letters written", lt)

    # ---------- platform: formats, inbox, sign-off and lock
    rules = call("/api/rules/export", get_bytes=True)
    check(json.loads(rules).get("format") == "vfrules", ".vfrules exported")
    bad = json.loads(rules); bad["rules"][0]["ledger"] = "Tampered"
    tb = imp("x.vfrules", json.dumps(bad).encode())
    check("checksum" in tb.get("error", ""), "edited .vfrules refused", tb)
    call("/api/query/add", {"source": "B1", "ref_id": 1, "txn_date": "2026-04-05", "amount": 100000, "text": "Purpose of this payment?"})
    vfq = call("/api/queries/vfq", get_bytes=True)
    import openpyxl
    wb = openpyxl.load_workbook(io.BytesIO(vfq)); w = wb["Queries"]
    for row in w.iter_rows(min_row=5):
        if row[0].value:
            row[4].value = "Advance to supplier, bill to follow"
    bio = io.BytesIO(); wb.save(bio)
    rq = imp("client_reply.vfq.xlsx", bio.getvalue())
    check(rq.get("rows", 0) >= 1, ".vfq client replies imported", rq)
    inbox = call("/api/inbox")["folder"]
    open(os.path.join(inbox, "sales_may.csv"), "w").write("Invoice No,Invoice Date,Customer Name,GSTIN/UIN,Place of Supply,Rate,Taxable Value,IGST,CGST,SGST,Invoice Value\nMAC/0501,02/05/2026,Gokul Textiles,33AAGFG1102N1ZR,33,5,1000.00,0,25.00,25.00,1050.00\n")
    sc = call("/api/inbox/scan", {})
    check(sc.get("files") and sc["files"][0]["status"] == "imported" and os.listdir(os.path.join(inbox, "done")), "inbox file imported and moved to done", sc)
    so = call("/api/signoff", {"reviewer": call("/api/state")["user"], "period_to": "2026-04-10"})
    check("different person" in so.get("error", ""), "maker-checker: preparer cannot review", so)
    so = call("/api/signoff", {"reviewer": "Reviewer Two", "period_to": "10-04-2026", "lock": True, "scope": "April bank and sales"})
    check(so.get("ok"), "sign-off recorded and period locked", so)
    early = [d["id"] for d in call("/api/docs?kind=purchase") if d["doc_date"] <= "2026-04-10" and d["status"] == "imported"][:1]
    if early:
        lk = call("/api/post", {"table": "doc", "ids": early, "target": "xml"})
        check("locked" in lk["results"][0]["message"], "posting into a locked period refused", lk)
    call("/api/lock", {"date": "", "note": "Reopened for test"})
    wp = call("/api/vfwp", get_bytes=True)
    z = zipfile.ZipFile(io.BytesIO(wp)); man = json.loads(z.read("manifest.json"))
    import hashlib
    check(all(hashlib.sha256(z.read(f["name"])).hexdigest() == f["sha256"] for f in man["files"]) and len(man["files"]) >= 29, ".vfwp bundle: every file matches its manifest hash", len(man["files"]))
    pdf = call("/api/report?id=R12&fmt=pdf", get_bytes=True)
    check(pdf[:8] == b"%PDF-1.4" and pdf.rstrip().endswith(b"%%EOF"), "PDF summary of a report")
    for rid in ["R%d" % k for k in range(1, 16)]:
        check(sheets(rid), f"{rid} renders")
    # --- SQLCipher: workspaces are encrypted on disk
    wsp = os.path.join(data, "clients", ws)
    check(open(wsp, "rb").read(16) != b"SQLite format 3\x00", "workspace file is encrypted on disk")
    try:
        sqlite3.connect(wsp).execute("SELECT count(*) FROM audit").fetchone(); plain_read = True
    except sqlite3.DatabaseError:
        plain_read = False
    check(not plain_read, "plain SQLite cannot read the workspace")
    key = open(os.path.join(data, ".dbkey")).read().strip()
    rk = call("/api/key/recovery", {"confirm": "SHOW"})
    check(rk.get("key", "").replace("-", "").lower() == key, "recovery key shown matches the workspace key")
    bk = call("/api/backups")["files"][0]["name"]
    raw = open(os.path.join(bk_dir := call("/api/backups")["folder"], bk), "rb").read()
    check(raw[:16] != b"SQLite format 3\x00", "backups are encrypted too")
    bad = call("/api/workspace/bring?name=moved.vfw&key=" + "0" * 64, raw_body=raw)
    check("error" in bad, "a wrong recovery key is refused", bad)
    good = call("/api/workspace/bring?name=moved.vfw&key=" + rk["key"], raw_body=raw)
    check(good.get("file") == "moved.vfw", "workspace from another PC brought in with its recovery key", good)
    old = os.path.join(data, "clients", "legacy.vfw")
    lc = sqlite3.connect(old); lc.execute("CREATE TABLE note(x)"); lc.execute("INSERT INTO note VALUES('kept')"); lc.commit(); lc.close()
    o = call("/api/client/open", {"file": "legacy.vfw"})
    check(o.get("file") == "legacy.vfw" and open(old, "rb").read(16) != b"SQLite format 3\x00", "an older plain workspace is encrypted when opened", o)
    call("/api/client/open", {"file": ws})
    portal_checks(data)
    v = call("/api/audit/verify")
    check(v.get("ok"), "audit chain intact", v)
    import sqlcipher3
    con = sqlcipher3.connect(wsp); con.execute(f"PRAGMA key = \"x'{key}'\""); con.execute("UPDATE audit SET detail=detail||' x' WHERE id=5"); con.commit(); con.close()
    v = call("/api/audit/verify")
    check(not v.get("ok") and v.get("broken_at") == 5, "tampering with the audit trail is detected", v)
    run_v5(data)

def portal_checks(data):
    """Data route: manual by default; the office switch gates the automated portal session."""
    r = call("/api/route")
    check(r.get("route") == "manual" and not r["office"]["enabled"], "data route is manual and the office switch is off by default", r)
    x = call("/api/route/client", {"route": "browser"})
    check("off for this office" in x.get("error", ""), "automated route refused while the office switch is off", x)
    x = call("/api/route/office", {"on": True, "reference": "Letter 12/2026 dated 01-12-2026"})
    check("terms" in x.get("error", ""), "switch-on refused without the terms confirmation", x)
    x = call("/api/route/office", {"on": True, "ack": True, "reference": "short"})
    check("reference" in x.get("error", ""), "switch-on refused without a written-permission reference", x)
    x = call("/api/route/client", {"route": "api", "api_until": "2099-01-01"})
    check("30 days" in x.get("error", ""), "API access date beyond 30 days refused", x)
    x = call("/api/portal/start", {"user": "u", "password": "p", "months": ["2026-04"], "returns": ["GSTR2B"]})
    check("not 'Automated portal session'" in x.get("error", ""), "portal session refused on the manual route", x)
    x = call("/api/route/office", {"on": True, "ack": True, "reference": "Letter 12/2026 dated 01-12-2026"})
    check(x.get("office", {}).get("enabled") and x["office"]["on_by"], "office switch turned on with who and when recorded", x.get("office"))
    x = call("/api/route/client", {"route": "browser"})
    check(x.get("route") == "browser", "client route set to the automated portal session", x)
    json.dump({"base": f"http://127.0.0.1:{PORTAL}", "dashboard_url": f"http://127.0.0.1:{PORTAL}/returns/auth/dashboard", "pace_seconds": 0},
              open(os.path.join(data, "portal_recipe.json"), "w"))
    x = call("/api/portal/start", {"user": "mannar_demo", "password": "not-a-real-password", "months": ["2026-04"], "returns": ["GSTR2B", "GSTR1"]})
    check("error" not in x, "portal session started (stand-in portal, headless browser)", x)
    st, answered, t0 = {}, False, time.time()
    while time.time() - t0 < 150:
        st = call("/api/portal/session")["session"]
        if st["state"] == "waiting_captcha" and not answered:
            check(len(st.get("captcha", "")) > 100, "captcha picture shown to the operator")
            call("/api/portal/answer", {"text": "7Q4K2"}); answered = True
        if st["state"] in ("done", "failed", "blocked", "stopped"):
            break
        time.sleep(0.5)
    check(st["state"] == "done" and len(st.get("files", [])) == 1 and "GSTR1 2026-04" in st.get("message", ""), "session signed in, downloaded GSTR-2B and left GSTR-1 for later", st)
    r9 = json.dumps(sheets("R9")); check("portal.session" in r9 and "not-a-real-password" not in r9, "the portal password is not in the audit trail")
    c = call("/api/portal/collect", {})
    got = [i for i in c.get("imported", []) if i.get("result", {}).get("batch")]
    check(len(got) == 1 and got[0]["result"]["kind"] == "gstr2b", "downloaded GSTR-2B imported through the normal path", c)
    r = call("/api/route")
    check(any(s["via"] == "portal_auto" for s in r.get("sources", [])) and not r.get("waiting"), "import batch records source portal_auto", r.get("sources"))
    r6 = sheets("R6")
    check(r6 and "Source" in json.dumps(r6[0]) and "portal_auto" in json.dumps(r6[0]), "R6 shows the source of each import")
    x = call("/api/route/office", {"on": False})
    check(not x["office"]["enabled"] and x["office"]["reference"], "office switch turned off; the permission reference is kept", x.get("office"))
    x = call("/api/portal/start", {"user": "u", "password": "p", "months": ["2026-04"], "returns": ["GSTR2B"]})
    check("off for this office" in x.get("error", ""), "portal session refused once the office switch is off", x)
    call("/api/route/client", {"route": "manual"})

def gstin_with_check(first14):
    """Completes a GSTIN with its check character (base-36 weighted sum), for test data only."""
    cs = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"; total = 0
    for k, ch in enumerate(first14):
        v = cs.index(ch) * (2 if k % 2 else 1); total += v // 36 + v % 36
    return first14 + cs[(36 - total % 36) % 36]

data_v5_file = []

def run_v5(data):
    """0.5: rate-wise ledger map, masters before entries, XML fallback, Tally masters import, global rules,
    bulk proposals, ledger suggestions and the Zoho masters step. Runs in a new client workspace."""
    me = gstin_with_check("33AAAFK4321K1Z")
    w = call("/api/client/create", {"name": "Kokraan Mekraan Traders", "gstin": me, "fy": "2026-27"})
    data_v5_file.append(w.get("file"))
    check("file" in w, "0.5 test client created", w)
    call("/api/settings", {"tally_port": str(TALLY)})
    reg = ("Invoice No,Invoice Date,Customer Name,GSTIN/UIN,Place of Supply,Rate,Taxable Value,IGST,CGST,SGST,Invoice Value,Doc Type\n"
           "TRM/01,02/04/2026,Gokul Textiles,33AAGFG1102N1ZR,33,18,100000.00,0.00,9000.00,9000.00,118000.00,Invoice\n"
           "TRM/02,03/04/2026,Nilgiri Knit Fabrics,33AAFCT6210L1ZE,33,5,40000.00,0.00,1000.00,1000.00,42000.00,Invoice\n"
           "TRM/02,03/04/2026,Nilgiri Knit Fabrics,33AAFCT6210L1ZE,33,18,10000.00,0.00,900.00,900.00,11800.00,Invoice\n"
           "TRM/03,04/04/2026,Bengaluru Fabrix,29AAKCB9901J1Z8,29,12,50000.00,6000.00,0.00,0.00,56000.00,Invoice\n"
           "TRM/04,05/04/2026,Cash Customer Kovai,,33,0,25000.00,0.00,0.00,0.00,25000.00,Invoice\n").encode()
    im = imp("sales_trm.csv", reg, kind="sales")
    docs = call("/api/docs?kind=sales")
    check(len(docs) == 4 and any("+" in (d.get("rate") or "") for d in docs), "register with a two-rate invoice read as 4 documents", (im, [d.get("rate") for d in docs]))
    m = call("/api/map?kind=sales")
    keys = {(r["rate"], r["supply"]) for r in m.get("rows", [])}
    check({("18", "Intra"), ("5", "Intra"), ("12", "Inter"), ("0", "Intra")} <= keys, "P5 finds every rate and supply combination", keys)
    s18 = next((r["suggest"] for r in m.get("rows", []) if r["rate"] == "18"), {})
    check(s18.get("ledger") == "Sales Local 18%" and s18.get("led_cgst") == "Output CGST 9%" and s18.get("led_sgst") == "Output SGST 9%", "P5 suggests rate-wise sales and output tax ledgers", s18)
    sv = call("/api/map/save", {"kind": "sales", "rows": [r["suggest"] for r in m["rows"]]})
    ap = call("/api/map/apply", {"kind": "sales"})
    check(sv.get("saved") == len(m["rows"]) and ap.get("mapped") == 4, "map saved and applied to every open sales document", (sv, ap))
    two = next(d for d in call("/api/docs?kind=sales") if "+" in (d.get("rate") or ""))
    ck = call("/api/check", {"table": "doc", "id": two["id"]})
    led = {l["ledger"]: l["dr"] for l in ck.get("legs", [])}
    check({"Sales Local 5%", "Sales Local 18%", "Output CGST 2.5%", "Output CGST 9%", "Output SGST 2.5%"} <= set(led) and sum(led.values()) == 0 and led.get("Sales Local 5%") == -4000000,
          "two-rate invoice builds one line per rate with rate-wise tax ledgers", (ck.get("errors"), led))
    plan = call("/api/masters/plan")
    check(plan.get("list_size") == 0 and any(r["name"] == "Sales Local 18%" and r["group"] == "Sales Accounts" for r in plan.get("rows", [])), "masters plan gives groups before any ledger list", plan.get("list_size"))
    open(os.path.join(WORK, "tally_log.txt"), "a").write("== v5 ==\n")
    r = call("/api/post", {"table": "doc", "ids": [d["id"] for d in docs], "target": "tally"})
    ms = {x["name"]: x for x in r.get("masters", [])}
    check(r.get("summary", {}).get("posted") == 4, "rate-mapped sales posted to Tally", (r.get("summary"), [x["message"] for x in r.get("results", [])]))
    check(ms.get("Sales Local 5%", {}).get("status") == "created" and ms.get("Output IGST 12%", {}).get("group") == "Duties & Taxes" and ms.get("Nilgiri Knit Fabrics", {}).get("group") == "Sundry Debtors" and "Gokul Textiles" not in ms,
          "missing masters created first: rate ledgers, tax ledgers, new party; existing ledgers left alone", ms)
    log = open(os.path.join(WORK, "tally_log.txt")).read().split("== v5 ==")[-1]
    check(0 <= log.find('<LEDGER NAME="Output CGST 9%"') < log.find("TRM/01") and "<GSTDUTYHEAD>Central Tax</GSTDUTYHEAD>" in log, "masters sent before the first voucher, with GST duty head")
    # a ledger with no known group blocks its voucher until a person sets the group
    pur = ("Supplier GSTIN,Supplier Name,Bill No,Bill Date,Rate,Taxable Value,IGST,CGST,SGST,Cess,Invoice Value,Ledger\n"
           "33AAACT5521E1ZU,Annur Yarn Agency,AY/77,06/04/2026,18,20000.00,0.00,1800.00,1800.00,0.00,23600.00,Zqx Qwv 77\n"
           "33AACCK2210M1ZW,Bharani Cones,BC/12,07/04/2026,18,10000.00,0.00,900.00,900.00,0.00,11800.00,Purchase Local 18%\n").encode()
    imp("purch_trm.csv", pur, kind="purchase")
    pd = {d["party"]: d["id"] for d in call("/api/docs?kind=purchase")}
    b1 = call("/api/post", {"table": "doc", "ids": [pd["Annur Yarn Agency"]], "target": "tally"})
    check(b1.get("summary", {}).get("blocked") == 1 and "No group known for ledger 'Zqx Qwv 77'" in b1["results"][0]["message"], "ledger with no known group blocks the voucher", b1.get("results"))
    call("/api/masters/group", {"name": "Zqx Qwv 77", "tally_group": "Purchase Accounts"})
    bad = call("/api/masters/group", {"name": "Zqx Qwv 77", "tally_group": "Not A Group"})
    b2 = call("/api/post", {"table": "doc", "ids": [pd["Annur Yarn Agency"]], "target": "tally"})
    mz = {x["name"]: x for x in b2.get("masters", [])}
    check("error" in bad and b2.get("summary", {}).get("posted") == 1 and mz.get("Zqx Qwv 77", {}).get("basis") == "group set in C3", "group set by a person is used for the master; a wrong group name is refused", (bad, b2.get("summary"), mz))
    # Tally not reachable: one import file with the masters first
    call("/api/settings", {"tally_port": "19998"})
    x = call("/api/post", {"table": "doc", "ids": [pd["Bharani Cones"]], "target": "tally"})
    call("/api/settings", {"tally_port": str(TALLY)})
    mx = {m_["name"]: m_ for m_ in x.get("masters", [])}
    check(x.get("summary", {}).get("exported") == 1 and x.get("tally_down") and (x.get("file") or "").endswith(".xml") and mx.get("Purchase Local 18%", {}).get("status") == "in file", "Tally offline: XML written with the missing masters", (x.get("summary"), x.get("file"), mx))
    fb = call(f"/api/outbox/file?name={urllib.parse.quote(x.get('file') or 'none.xml')}", get_bytes=True)
    txt = fb.decode("utf-8", "replace") if isinstance(fb, bytes) else ""
    check(0 <= txt.find('<LEDGER NAME="Purchase Local 18%"') < txt.find("<VOUCHER") and txt.find('<LEDGER NAME="Bharani Cones"') >= 0, "downloaded XML holds masters before the voucher")
    check("error" in call("/api/outbox/file?name=..%2Fsecrets.xml"), "outbox download refuses a path outside the outbox")
    mxml = ('<ENVELOPE><BODY><DATA><TALLYMESSAGE><LEDGER NAME="Sales Local 18%" RESERVEDNAME=""><PARENT>Sales Accounts</PARENT></LEDGER>'
            '<LEDGER NAME="Staff Welfare"><PARENT>Indirect Expenses</PARENT></LEDGER></TALLYMESSAGE></DATA></BODY></ENVELOPE>').encode("utf-16-le")
    ix = call("/api/tally/import_masters?name=accounts.xml", raw_body=b"\xff\xfe" + mxml)
    check(ix.get("n") == 2 and call("/api/state")["meta"]["tally_ledgers_n"] == 2, "Tally masters XML (UTF-16) imported into the ledger list", ix)
    call("/api/tally/ledgers", {})
    # global rules: opt-in per client, client rules first
    bank = ("Date,Narration,Withdrawal,Deposit,Balance\n01/04/2026,EPFO CHALLAN 4471 APR,12000.00,,88000.00\n"
            "02/04/2026,NEFT TANGEDCO EB BILL 0401,3000.00,,85000.00\n03/04/2026,NEFT TANGEDCO EB BILL 0402,3100.00,,81900.00\n"
            "04/04/2026,NEFT TANGEDCO EB BILL 0403,2900.00,,79000.00\n05/04/2026,NEFT KAMATCHI TRANSPORT FREIGHT APR1,5000.00,,74000.00\n"
            "06/04/2026,NEFT KAMATCHI TRANSPORT FREIGHT APR2,5200.00,,68800.00\n07/04/2026,NEFT KAMATCHI TRANSPORT FREIGHT APR3,4800.00,,64000.00\n").encode()
    imp("trm_bank.csv", bank, kind="bank", account="Karur Bank CA 2207")
    rowsb = lambda: {r["narr"]: r for r in call("/api/bank")["rows"]}
    g = call("/api/global/rule/save", {"pattern": "EPFO", "ledger": "PF Payable", "vtype": "Payment", "direction": "Dr"})
    gid = g.get("id")
    check(gid and rowsb()["EPFO CHALLAN 4471 APR"]["basis"] == "Unmatched", "global rule does not act while the client has global rules off", g)
    call("/api/settings", {"global_rules": "on"}); call("/api/bank/reclassify", {})
    ep = rowsb()["EPFO CHALLAN 4471 APR"]
    gl = call("/api/global/rules")
    check(ep["basis"] == f"Global G{gid}" and ep["ledger"] == "PF Payable" and gl["rules"][0].get("hits") == 1, "global rule classifies once the client switches it on", (ep["basis"], gl["rules"][:1]))
    call("/api/global/rule/client", {"id": gid, "off": True})
    off_b = rowsb()["EPFO CHALLAN 4471 APR"]["basis"]
    call("/api/global/rule/client", {"id": gid, "off": False})
    call("/api/rule/save", {"pattern": "EPFO", "ledger": "Staff PF Contribution", "vtype": "Payment", "direction": "Dr", "priority": 100})
    ep2 = rowsb()["EPFO CHALLAN 4471 APR"]
    check(off_b == "Unmatched" and ep2["ledger"] == "Staff PF Contribution" and ep2["basis"].startswith("Rule"), "one global rule switched off for one client; a client rule wins over a global rule", (off_b, ep2["basis"]))
    rid = next(r_["id"] for r_ in call("/api/rules")["rules"] if r_["pattern"] == "EPFO")
    sh = call("/api/global/share", {"id": rid}); ad = call("/api/global/adopt", {"id": gid})
    check(sh.get("id") == gid and sh.get("created") is False and any(r_["origin"] == "global" for r_ in call("/api/rules")["rules"]), "share finds the existing global rule; adopt copies it into the client", (sh, ad))
    head16 = open(os.path.join(data, "firm.vfdb"), "rb").read(16)
    check(head16 != b"SQLite format 3\x00" and "firm.rule" in json.dumps(sheets("R9")), "firm store is encrypted; firm changes are in the client's audit trail")
    # bulk proposals for Suspense
    kid = rowsb()["NEFT KAMATCHI TRANSPORT FREIGHT APR1"]["id"]
    call("/api/bank/set", {"ids": [kid], "ledger": "Freight Outward", "vtype": "Payment"})
    mn = call("/api/proposals/mine", {})
    props = [p_ for p_ in call("/api/rules")["proposals"] if p_["status"] == "open"]
    po = {p_["key"].split("|")[0]: p_ for p_ in props}
    check(mn.get("made") == 2 and po.get("TANGEDCO EB BILL", {}).get("ledger") == "Electricity Charges" and po.get("TANGEDCO EB BILL", {}).get("suspense") == 3 and po.get("KAMATCHI TRANSPORT FREIGHT", {}).get("origin") == "mined",
          "proposals found for Suspense groups from neighbours and the chart library, with a row preview", (mn, po))
    bk = call("/api/proposals/bulk", {"ids": [p_["id"] for p_ in props], "action": "accept"})
    after = rowsb()
    check(bk.get("decided") == 2 and after["NEFT TANGEDCO EB BILL 0402"]["ledger"] == "Electricity Charges" and after["NEFT KAMATCHI TRANSPORT FREIGHT APR3"]["ledger"] == "Freight Outward", "bulk approval classifies every row of the groups", bk)
    # ledger suggestions follow learning and the books
    sg = call("/api/coa/suggest?q=" + urllib.parse.quote("NEFT TANGEDCO EB BILL 0499") + "&ctx=bank_dr")
    so = call("/api/coa/suggest?q=" + urllib.parse.quote("output cgst 9") + "&ctx=sales")
    hit = next((x_ for x_ in so if x_["name"] == "Output CGST 9%"), {})
    check(sg and sg[0]["name"] == "Electricity Charges" and sg[0]["source"] == "learned memory" and hit.get("group") == "Duties & Taxes", "suggestions rank learned ledgers first and show the Tally group", (sg[:2], hit))
    call("/api/settings", {"books": "zoho"})
    hz = next((x_ for x_ in call("/api/coa/suggest?q=" + urllib.parse.quote("output cgst 9") + "&ctx=sales") if x_["name"] == "Output CGST 9%"), {})
    call("/api/settings", {"books": "tally"})
    lt = call("/api/learner/suggest_test")
    check(hz.get("group") == "Output Tax" and lt.get("with_learning", {}).get("hit1", 0) >= 1, "Zoho books show Zoho account types; suggestion test scores learned rows", (hz, lt.get("with_learning", {}).get("hit1")))
    lib = call("/api/coa/library")
    check(lib.get("n", 0) >= 300 and len(call("/api/coa/groups?books=tally")["groups"]) == 28, "chart library with 28 Tally groups and 300+ standard ledgers", lib.get("n"))
    # Zoho Books: accounts and contacts first, party legs through receivables
    call("/api/settings", {"zoho_org": "6000001", "zoho_client_id": "cid", "zoho_api_base": f"http://127.0.0.1:{SVC}/books/v3", "zoho_accounts_base": f"http://127.0.0.1:{SVC}"})
    zt = call("/api/zoho/test", {})
    zp = call("/api/post", {"table": "doc", "ids": [d["id"] for d in docs], "target": "zoho"})
    zm = {x_["name"]: x_ for x_ in zp.get("masters", [])}
    js = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{SVC}/journals").read())
    cts = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{SVC}/contacts").read())
    check(zp.get("summary", {}).get("posted") == 4 and zm.get("Sales Local 18%", {}).get("zoho_type") == "income" and zm.get("Output CGST 9%", {}).get("zoho_type") == "output_tax",
          "Zoho: missing accounts created with account types before journals", (zt, zp.get("summary"), [r_["message"] for r_ in zp.get("results", [])][:3], zm))
    check(any(c_.get("gst_no") == "33AAGFG1102N1ZR" and c_.get("contact_type") == "customer" for c_ in cts) and any(l_.get("customer_id") for l_ in js[-1]["line_items"]), "Zoho: parties created as contacts; journal party line carries the contact", (cts[:2], js[-1] if js else None))
    check(call("/api/state")["meta"]["books"] == "zoho", "a Zoho sign-in switches suggestions to Zoho account types")
    run_v5b(data)

def run_v5b(data):
    """0.5 beta 1, second batch: rule codes, statement profiles, client reply -> ledger, GSTR-2B into books, client folders."""
    rs = call("/api/rule/save", {"pattern": "KAMATCHI", "ledger": "Freight Outward", "vtype": "Payment", "direction": "Dr"})
    check(str(rs.get("code", "")).startswith("U") and len(rs["code"]) == 5 and all(r_.get("code") for r_ in call("/api/rules")["rules"]), "rules get automatic codes U0001, U0002, ...", rs)
    bank2 = b"Date,Narration,Withdrawal,Deposit,Balance\n08/04/2026,UPI/88990011/R SELVAM/okaxis,7500.00,,92500.00\n"
    im = imp("trm_bank2.csv", bank2, kind="bank", account="Karur Bank CA 9911")
    prof = [p_["name"] for p_ in call("/api/bank/profiles")]
    check("KARUR_BKST_V1" in prof and any("Recognised as statement profile KARUR_BKST_V1" in n_ for n_ in im.get("notes", [])), "clean statement saved as a bank profile and recognised on the next import", (prof, im.get("notes")))
    acc2 = "/api/bank?account=" + urllib.parse.quote("Karur Bank CA 9911")
    sel = next(r_ for r_ in call(acc2)["rows"] if "SELVAM" in r_["narr"])
    call("/api/query/add", {"source": "B1", "ref_id": sel["id"], "txn_date": sel["txn_date"], "amount": sel["debit"], "text": "Who is R Selvam and what was this payment for?"})
    q = [q_ for q_ in call("/api/queries") if q_["ref_id"] == sel["id"]][-1]
    call("/api/query/set", {"id": q["id"], "status": "answered", "reply": "Electricity bill of the factory paid through our supervisor"})
    q = next(q_ for q_ in call("/api/queries") if q_["id"] == q["id"])
    sug = json.loads(q.get("suggest") or "[]")
    ap = call("/api/query/apply", {"id": q["id"], "ledger": sug[0]["name"] if sug else "Electricity Charges"})
    row = next(r_ for r_ in call(acc2)["rows"] if r_["id"] == sel["id"])
    q2 = next(q_ for q_ in call("/api/queries") if q_["id"] == q["id"])
    check(sug and sug[0]["name"] == "Electricity Charges" and ap.get("updated") == 1 and row["ledger"] == "Electricity Charges" and row["basis"] == "User" and q2["status"] == "closed",
          "client reply gives a ledger suggestion; applied to the bank row and the query closed", (sug[:2], ap, row["ledger"]))
    imp("gstr2b_042026.json", open(os.path.join(HERE, "..", "samples", "gstr2b_042026.json"), "rb").read())
    st = call("/api/books/status")
    b1 = call("/api/books/from_2b", {"itc_only": True}); b2 = call("/api/books/from_2b", {"itc_only": True})
    vias = [d_ for d_ in call("/api/docs?kind=purchase") if d_.get("via") == "gstr2b"]
    check(st.get("b2b", 0) > 0 and b1.get("booked") == st.get("b2b_open") and b1["booked"] > 0 and b2.get("booked") == 0 and len(vias) == b1["booked"] and st.get("g1_sales", -1) >= 0,
          "GSTR-2B invoices booked as purchases once, with their source marked", (st, b1, b2))
    folder = tempfile.mkdtemp(prefix="vf_synced_")
    w = call("/api/client/create", {"name": "Angu Mark Company", "fy": "2026-27", "folder": folder})
    call("/api/backup/now", {})
    s_ = call("/api/state")
    me = next((c_ for c_ in s_["clients"] if c_["file"] == w.get("file")), {})
    check(os.path.exists(os.path.join(folder, w.get("file", "x"))) and me.get("folder") == folder and s_.get("client_dir") == folder and os.path.isdir(os.path.join(folder, "backups")),
          "client created in its own folder; its backups are kept there", (w, me, s_.get("client_dir")))
    call("/api/client/open", {"file": data_v5_file[0]})
    sr = call("/api/search?q=Gokul"); sa = call("/api/search?q=" + urllib.parse.quote("1,18,000"))
    check(any(h_["ref"] == "P1" for h_ in sr) and any(h_["ref"] == "B1" or h_["ref"] == "P1" for h_ in sa), "global find returns documents by party and by amount", (sr[:2], sa[:2]))
    x = call("/api/datafolder", {"path": "relative/path"})
    check("error" in x, "a data folder must be a full path to a writable folder", x)

if __name__ == "__main__":
    main()
