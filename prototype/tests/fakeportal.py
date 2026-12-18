"""Stand-in GST portal pages for the portal-session test. It is NOT the real portal: it has only the boxes,
lists and buttons the recipe looks for, so that the browser driver can be tested end to end.
Usage: python3 fakeportal.py PORT GSTR2B_JSON_FILE"""
import base64, json, secrets, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT, SRC = int(sys.argv[1]), sys.argv[2]
DOC = json.load(open(SRC))
DOC["_stand_in"] = 1  # a different SHA-256 from the sample already imported by hand
CAPTCHA = ('<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><rect width="120" height="40" fill="#eee"/>'
           '<text x="10" y="28" font-size="22" font-family="monospace">7Q4K2</text></svg>')

# Public Search Taxpayer stand-in (fictional names only): the captcha is always AB12C and belongs to the cookie it was issued with.
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==")
COOKIES, STATS = set(), {"captcha": 0, "search": 0}
TAXPAYERS = {"33AAACM1234K1ZU": {"gstin": "33AAACM1234K1ZU", "lgnm": "ANGU MARK COMPANY", "tradeNam": "ANGU MARK", "sts": "Active", "ctb": "Partnership", "rgdt": "01/07/2017"}}

def page(body):
    return f"<!doctype html><html><body>{body}</body></html>".encode()

LOGIN = page("""<form onsubmit="return false"><input id="username"><input id="user_pass" type="password">
<table><tr><td><img id="imgCaptcha" src="/captcha.svg" width="120" height="40"></td></tr></table><input id="captcha">
<p class="err" id="err" style="display:none"></p>
<button type="button" onclick="if(document.getElementById('captcha').value.length===5&&document.getElementById('username').value){location='/services/auth/fowelcome'}else{const e=document.getElementById('err');e.style.display='block';e.textContent='Enter valid Letters shown.'}">LOGIN</button></form>""")
WELCOME = page("<h1>Welcome</h1><div id='caNumpopupV'><a href='#'>Update</a> <a href='#' onclick=\"this.parentNode.style.display='none'\">Remind me later</a></div>")
DASH = page("""<form onsubmit="return false"><select name="fin"><option>Select</option><option>2025-26</option><option>2026-27</option></select>
<select name="quarter"><option>Select</option><option value="Q1">Quarter 1 (Apr - Jun)</option><option value="Q2">Quarter 2 (Jul - Sep)</option></select>
<select name="mon"><option>Select</option><option>April</option><option>May</option><option>June</option></select>
<button type="button" onclick="document.getElementById('tiles').style.display='block'">SEARCH</button></form>
<div id="tiles" style="display:none">
 <div class="col"><p>Details of outward supplies of goods or services GSTR-1</p><button onclick="location='/gstr1'">VIEW</button><button onclick="location='/gstr1'">DOWNLOAD</button></div>
 <div class="col"><p>Auto - drafted ITC Statement GSTR-2B</p><button onclick="location='/gstr2b'">VIEW</button><button onclick="location='/gstr2b'">DOWNLOAD</button></div>
</div>""")
G2B = page("<h2>GSTR-2B download</h2><button onclick=\"location='/files/2b.json'\">GENERATE JSON FILE TO DOWNLOAD</button>")
G1 = page("<h2>GSTR-1 download</h2><button onclick=\"document.getElementById('m').textContent='Your request is being processed. Try after 20 minutes.'\">GENERATE JSON FILE TO DOWNLOAD</button><p id='m'></p>")

class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send(self, body, ctype="text/html", extra=None):
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        p = self.path.split("?")[0]
        n = int(self.headers.get("Content-Length", 0))
        body = json.loads(self.rfile.read(n) or b"{}")
        if p == "/services/api/search/taxpayerDetails":
            STATS["search"] += 1
            sid = [c.strip() for c in (self.headers.get("Cookie") or "").split(";") if c.strip().startswith("sid=")]
            ok = bool(sid) and sid[0][4:] in COOKIES and body.get("captcha") == "AB12C"
            self.send(json.dumps(TAXPAYERS.get(body.get("gstin"), {"message": "No taxpayer found"}) if ok else {"message": "Invalid Captcha"}).encode(), "application/json")
        else:
            self.send_response(404)
            self.end_headers()

    def do_GET(self):
        p = self.path.split("?")[0]
        if p == "/services/captcha":
            STATS["captcha"] += 1
            sid = secrets.token_hex(6); COOKIES.add(sid)
            self.send(PNG, "image/png", {"Set-Cookie": f"sid={sid}; Path=/"})
        elif p == "/stats":
            self.send(json.dumps(STATS).encode(), "application/json")
        elif p == "/services/login":
            self.send(LOGIN)
        elif p == "/captcha.svg":
            self.send(CAPTCHA.encode(), "image/svg+xml")
        elif p == "/services/auth/fowelcome":
            self.send(WELCOME)
        elif p == "/returns/auth/dashboard":
            self.send(DASH)
        elif p == "/gstr2b":
            self.send(G2B)
        elif p == "/gstr1":
            self.send(G1)
        elif p == "/files/2b.json":
            self.send(json.dumps(DOC).encode(), "application/json", {"Content-Disposition": 'attachment; filename="returns_R2B_042026.json"'})
        elif p == "/services/logout":
            self.send(page("Signed out"))
        else:
            self.send_response(404)
            self.end_headers()

ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
