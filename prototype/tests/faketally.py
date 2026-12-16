"""Stand-in for TallyPrime's XML server, for tests only. Not Tally: it accepts the same requests and answers
in Tally's response format. Usage: python3 faketally.py PORT [ok|reject]
Keeps the vouchers it 'creates' in memory and returns them to a Voucher collection request (read-back, BRS).
Set FAKETALLY_LOSE to a text: vouchers containing it are answered 'created' but not kept (tests read-back)."""
import http.server, os, re, sys
mode = sys.argv[2] if len(sys.argv) > 2 else "ok"
LOSE = os.environ.get("FAKETALLY_LOSE", "")
BOOK = []
LEDGERS = ["Sales", "Purchases", "Purchase of Cotton", "Output CGST", "Output SGST", "Output IGST", "Input CGST", "Input SGST", "Input IGST", "Round Off", "HDFC Bank CA 4471", "Tirupur Garments Exports", "Gokul Textiles", "Bengaluru Fabrix", "Coimbatore Yarn Traders", "Sewell Knits", "Power & Fuel", "GST Cash Ledger", "Bank Interest", "Salary Payable", "Cash"]

def tag(s, t):
    m = re.search(r"<%s\b[^>]*>(.*?)</%s>" % (t, t), s, re.S)
    return m.group(1) if m else ""

class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        n = int(self.headers.get("Content-Length", 0)); raw = self.rfile.read(n)
        utf16 = raw[:2] == b"\xff\xfe"
        b = raw[2:].decode("utf-16-le") if utf16 else raw.decode()
        open("last_enc.txt", "w").write("utf16" if utf16 else "utf8")
        open("tally_log.txt", "a").write(b + "\n----\n")
        if "VFCompanies" in b:
            out = '<ENVELOPE><COLLECTION><COMPANY NAME="Kaveri Spinning Mills"><NAME>Kaveri Spinning Mills</NAME></COMPANY></COLLECTION></ENVELOPE>'
        elif "VFLedgers" in b:
            out = "<ENVELOPE><COLLECTION>" + "".join('<LEDGER NAME="%s"><PARENT>Primary</PARENT></LEDGER>' % x.replace("&", "&amp;") for x in LEDGERS) + "</COLLECTION></ENVELOPE>"
        elif "VFVouchers" in b:
            f, t = tag(b, "SVFROMDATE"), tag(b, "SVTODATE")
            keep = [v for v in BOOK if f <= tag(v, "DATE") <= t]
            out = "<ENVELOPE><BODY><DATA><COLLECTION>" + "".join(keep) + "</COLLECTION></DATA></BODY></ENVELOPE>"
        elif "<LEDGER NAME=" in b:
            k = len(re.findall(r"<LEDGER NAME=", b))
            for name in re.findall(r'<LEDGER NAME="([^"]+)"', b):
                LEDGERS.append(name.replace("&amp;", "&"))
            out = "<RESPONSE><CREATED>%d</CREATED><ALTERED>0</ALTERED><ERRORS>0</ERRORS></RESPONSE>" % k
        elif "Sewell Knits" in b and mode == "ok":
            out = "<RESPONSE><CREATED>0</CREATED><ALTERED>0</ALTERED><ERRORS>1</ERRORS><LINEERROR>Voucher date is before the Books Beginning date!</LINEERROR></RESPONSE>"
        else:
            for v in re.findall(r"<VOUCHER\b.*?</VOUCHER>", b, re.S):
                if not (LOSE and LOSE in v):
                    BOOK.append(v)
            out = "<RESPONSE><CREATED>1</CREATED><ALTERED>0</ALTERED><DELETED>0</DELETED><LASTVCHID>0</LASTVCHID><ERRORS>0</ERRORS><EXCEPTIONS>0</EXCEPTIONS></RESPONSE>"
        d = out.encode("utf-16-le")
        self.send_response(200); self.send_header("Content-Type", "text/xml; charset=utf-16"); self.send_header("Content-Length", str(len(d) + 2)); self.end_headers()
        self.wfile.write(b"\xff\xfe" + d)
    def log_message(self, *a): pass

http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
