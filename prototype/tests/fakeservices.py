"""Stand-in for an AI provider (Anthropic Messages and OpenAI-compatible chat) and for Zoho Books
(OAuth token, chart of accounts, account and contact creation, journals), for contract tests only. Usage: python3 fakeservices.py PORT
Refuses any AI prompt that still holds a GSTIN, phone number or account number: masking must run first."""
import http.server, json, re, sys, urllib.parse
JOURNALS = []
ACCOUNTS = [[a, "expense"] for a in ["HDFC Bank CA 4471", "Bank Charges", "Bank Interest", "Electricity Charges", "Rent", "Salaries Payable", "GST Payable", "TDS Payable", "PF Payable", "Cash", "Power & Fuel", "Sundry Debtors", "Insurance"]]
ACCOUNTS += [["Accounts Receivable", "accounts_receivable"], ["Accounts Payable", "accounts_payable"]]
CONTACTS = []
AI_CALLS = [0]  # every AI request that reached this stand-in, counted for the budget test
UNMASKED = re.compile(r"\b\d{2}[A-Z]{5}\d{4}[A-Z][1-9A-Z]Z[0-9A-Z]\b|\b[6-9]\d{9}\b|\b\d{11,18}\b")

class H(http.server.BaseHTTPRequestHandler):
    def send(self, code, obj):
        d = json.dumps(obj).encode(); self.send_response(code); self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(d))); self.end_headers(); self.wfile.write(d)
    def answer(self, prompt):
        narr = prompt.split("Narration:")[-1]
        if UNMASKED.search(prompt):
            return None
        if "ELECTRIC" in narr.upper() or "TNEB" in narr.upper():
            return {"ledger": "Electricity Charges", "confidence": 0.91, "reason": "electricity board payment"}
        if "RENT" in narr.upper():
            return {"ledger": "Rent", "confidence": 0.8, "reason": "rent"}
        return {"ledger": "Office Party Fund", "confidence": 0.9, "reason": "not an allowed name"}
    def do_POST(self):
        n = int(self.headers.get("Content-Length", 0)); body = self.rfile.read(n).decode()
        p = urllib.parse.urlparse(self.path).path
        if p == "/v1/messages":
            AI_CALLS[0] += 1
            if not self.headers.get("x-api-key"): return self.send(401, {"error": "no key"})
            j = json.loads(body); a = self.answer(j["messages"][0]["content"])
            return self.send(400, {"error": "unmasked identifier in prompt"}) if a is None else self.send(200, {"content": [{"type": "text", "text": json.dumps(a)}]})
        if p.endswith("/chat/completions"):
            AI_CALLS[0] += 1
            j = json.loads(body); a = self.answer(j["messages"][-1]["content"])
            return self.send(400, {"error": "unmasked identifier in prompt"}) if a is None else self.send(200, {"choices": [{"message": {"content": json.dumps(a)}}]})
        if p == "/oauth/v2/token":
            f = urllib.parse.parse_qs(body)
            ok = f.get("refresh_token") == ["rt-test"] and f.get("client_secret") == ["cs-test"] and f.get("grant_type") == ["refresh_token"]
            return self.send(200, {"access_token": "tok-123"} if ok else {"error": "invalid_code"})
        if p == "/books/v3/chartofaccounts":
            j = json.loads(body)
            if any(a[0].upper() == j["account_name"].upper() for a in ACCOUNTS): return self.send(400, {"code": 11002, "message": "account exists"})
            if not j.get("account_type"): return self.send(400, {"code": 4, "message": "account_type missing"})
            ACCOUNTS.append([j["account_name"], j["account_type"]])
            return self.send(201, {"code": 0, "chart_of_account": {"account_id": "A%d" % (len(ACCOUNTS) - 1), "account_name": j["account_name"], "account_type": j["account_type"]}})
        if p == "/books/v3/contacts":
            j = json.loads(body)
            if j.get("gst_treatment") == "business_gst" and not j.get("gst_no"): return self.send(400, {"code": 4, "message": "gst_no missing"})
            CONTACTS.append(j)
            return self.send(201, {"code": 0, "contact": {"contact_id": "C%d" % len(CONTACTS), "contact_name": j["contact_name"]}})
        if p == "/books/v3/journals":
            if self.headers.get("Authorization") != "Zoho-oauthtoken tok-123": return self.send(401, {"code": 57, "message": "not authorised"})
            j = json.loads(body)
            if not all(l.get("account_id") for l in j["line_items"]): return self.send(400, {"code": 4, "message": "account_id missing"})
            dr = sum(l["amount"] for l in j["line_items"] if l["debit_or_credit"] == "debit"); cr = sum(l["amount"] for l in j["line_items"] if l["debit_or_credit"] == "credit")
            if abs(dr - cr) > 0.001: return self.send(400, {"code": 9, "message": "debits and credits differ"})
            JOURNALS.append(j)
            return self.send(201, {"code": 0, "message": "The journal entry has been created.", "journal": {"journal_id": "J-%d" % len(JOURNALS)}})
        self.send(404, {"error": p})
    def do_GET(self):
        u = urllib.parse.urlparse(self.path)
        if u.path == "/books/v3/chartofaccounts":
            return self.send(200, {"code": 0, "chartofaccounts": [{"account_id": "A%d" % k, "account_name": a[0], "account_type": a[1]} for k, a in enumerate(ACCOUNTS)], "page_context": {"has_more_page": False}})
        if u.path == "/books/v3/contacts":
            name = urllib.parse.parse_qs(u.query).get("contact_name", [""])[0]
            return self.send(200, {"code": 0, "contacts": [{"contact_id": "C%d" % (k + 1), "contact_name": c["contact_name"]} for k, c in enumerate(CONTACTS) if c["contact_name"] == name]})
        if u.path == "/stats":
            return self.send(200, {"ai_calls": AI_CALLS[0]})
        if u.path == "/contacts":
            return self.send(200, CONTACTS)
        if u.path == "/journals":
            return self.send(200, JOURNALS)
        self.send(404, {"error": u.path})
    def log_message(self, *a): pass

http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
