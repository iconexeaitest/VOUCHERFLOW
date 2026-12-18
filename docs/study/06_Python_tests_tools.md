# Study 6 · Python: tests, stand-in servers and build tools

This part covers every Python file in the repository, plus one JavaScript file. Python is never shipped to a user. The product is the Rust program `voucherflow` (a Windows `.exe`). Python does three jobs around it. First, it **tests** the program from outside, as a user's browser would (`api_test.py`, `ui_test.js`). Second, it **pretends to be** the outside services the program talks to: TallyPrime, an AI provider, Zoho Books and the GST portal (`faketally.py`, `fakeservices.py`, `fakeportal.py`). Third, it **builds** things: test data (`gen_bank_1000.py`, `gen_scan.py`), a software bill of materials (`sbom.py`) and the build-status page and guide (`build.py`, `status.py`). The CI file shows when each of these runs.

How the pieces meet during one test run:

```
 api_test.py (the test driver)
   │ starts as child processes:
   ├──► faketally.py     :19000   stand-in TallyPrime (XML over HTTP)
   ├──► fakeservices.py  :19100   stand-in AI provider + Zoho Books
   ├──► fakeportal.py    :19200   stand-in GST portal pages
   ├──► blackhole()      :19009   accepts connections, never answers (a thread)
   └──► voucherflow (Rust binary) :18777   the program under test
   │
   └── then calls its HTTP API (call, imp, sheets) and prints PASS/FAIL per check
```

This part is written for a learner who writes small scripts. Every code block below is copied from the repository by the shell, so you can find it again with the line numbers.

## Syntax primer

| Syntax | Meaning | Example from this codebase |
|---|---|---|
| f-string | A string with `{...}` holes filled by Python expressions. `:02d` pads a number to 2 digits. | `f"http://127.0.0.1:{APP}{path}"` and `f"{amt // 100}.{amt % 100:02d}"` |
| default argument | A parameter that has a value when the caller leaves it out. | `def call(path, body=None, raw_body=None, get_bytes=False):` |
| `**q` | Collects extra named arguments into a dict (`q`). In a dict literal, `**q` spreads a dict into it. | `def imp(name, content, **q):` |
| conditional expression | `A if test else B` picks one of two values. | `return b if get_bytes else json.loads(b)` |
| list comprehension | Builds a list in one line: `[what for item in source if test]`. | `sids = [d["id"] for d in sales]` |
| comprehension with filter | The `if` at the end drops items. | `verified = [x for x in rb.get("results", []) if x["verdict"] == "verified in Tally"]` |
| set comprehension | Same with `{ }` and no key: a set (unique values). | `keys = {(r["rate"], r["supply"]) for r in m.get("rows", [])}` |
| subset test | `A <= B` is true when every item of set A is in set B. | `{("18", "Intra"), ("5", "Intra"), ("12", "Inter"), ("0", "Intra")} <= keys` |
| dict access | `d["k"]` fails if the key is missing; `d.get("k", default)` does not. | `sm = r.get("summary", {})` |
| dict literal | `{key: value, ...}` builds a dict (a JSON object). | `{"X-VF-Token": TOKEN, "Content-Type": "application/json"}` |
| slicing | `s[a:b]` takes characters (or bytes) from `a` up to, not including, `b`. | `{d[8:10]}/{d[5:7]}/{d[:4]}` and `raw[:2] == b"\xff\xfe"` |
| bytes | `b"..."` is raw bytes, not text. `.encode()` turns text into bytes. | `self.wfile.write(b"\xff\xfe" + d)` |
| `with` block | Opens something and closes it for you when the block ends, even after an error. | `with urllib.request.urlopen(req, timeout=120) as r:` |
| `try` / `except` | Runs code; if the named error happens, runs the `except` part instead of crashing. | `except urllib.error.HTTPError as e:` |
| `json` | `json.loads(text_or_bytes)` makes Python data; `json.dumps(data)` makes text. | `json.dumps(body).encode()` |
| `lambda` | A small unnamed function, written in one line. | `rowsb = lambda: {r["narr"]: r for r in call("/api/bank")["rows"]}` |
| `key=` with lambda | `sort(key=...)` sorts by the value the function returns. | `coop.sort(key=lambda r: r["id"])` |
| `next(generator, default)` | Takes the first item that matches; fails if none. | `next(r for r in rows if r["debit"] > 0 and r["status"] == "imported" and r["ledger"] != "Suspense")` |
| walrus `:=` | Assigns a value inside an expression. | `bk_dir := call("/api/backups")["folder"]` |
| `global` | Lets a function change a module-level variable. | `global WORK` |
| `subprocess` | Runs another program. `Popen` starts it and carries on; `check_output` waits and returns what it printed. | `subprocess.Popen([BIN], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)` |
| `sys.argv` | The words typed after the script name; `argv[0]` is the script. | `out = sys.argv[1] if len(sys.argv) > 1 else "sbom.cdx.json"` |
| thread | Runs a function at the same time as the main code; `daemon=True` ends it when the program ends. | `threading.Thread(target=blackhole, daemon=True).start()` |
| class with methods | `class H(Parent):` defines a handler; `self` is the object itself. | `class H(http.server.BaseHTTPRequestHandler):` |
| http.server handler | The server calls `do_GET` or `do_POST` for each request of that kind. | `def do_POST(self):` |
| `*a` | Accepts any number of extra positional arguments (a tuple). | `def log_message(self, *a): pass` |
| `%` formatting | Older style: `%d` is a number, `%s` text. Works on bytes too. | `"A%d" % (len(ACCOUNTS) - 1)` |
| regular expression | `re.search(pattern, text, flags)` finds a pattern; `(.*?)` is the shortest match. | `re.search(r"<%s\b[^>]*>(.*?)</%s>" % (t, t), s, re.S)` |
| unpacking | Assigns several names from one tuple. | `t, d = narrs[r.randrange(len(narrs))]` |
| `assert` | Stops with an error if the test is false. | `assert key in page, key` |
| docstring | A text in triple quotes at the top of a file or function; it documents it. | `"""Completes a GSTIN with its check character (base-36 weighted sum), for test data only."""` |
| `if __name__ == "__main__":` | Runs `main()` only when the file is started directly, not when another file imports it. | `if __name__ == "__main__":` |

## prototype/tests/api_test.py

**What it does:** It is the main test. It starts the three stand-in servers and the Rust program on a new temporary data folder. Then it walks through every module (posting, bank, GST, AI, Zoho, security, portal, the 0.5 features) by calling the program's HTTP API, and prints `PASS` or `FAIL` for each check. The exit code is 0 only when all checks pass. It needs Python 3.10 or later, `openpyxl` (for the client-query round trip) and `sqlcipher3` (to tamper with the encrypted audit table).

Usage, from `prototype/`: `python3 tests/api_test.py [path to the voucherflow binary]`. Without an argument it uses `target/release/voucherflow`.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| module docstring and imports | 1–5 | What the file does; the standard-library modules it uses |
| constants `HERE`, `BIN`, ports, `TOKEN`, `RESULTS`, `WORK` | 7–12 | Where things are; ports of the program and each stand-in; the list of results |
| `check(cond, label, extra)` | 14–16 | Record and print one PASS or FAIL |
| `call(path, body, raw_body, get_bytes)` | 18–27 | One HTTP request to the program; returns parsed JSON, bytes, or `{"error": ...}` |
| `imp(name, content, **q)` | 29–31 | Upload a file to `/api/import` |
| `sheets(rid)` | 33–35 | Fetch the sheets of report `rid` |
| `blackhole()` | 37–41 | A server that accepts connections and never answers |
| `text_pdf(lines)` | 43–54 | Build a one-page text PDF by hand |
| `main()` | 56–76 | Start everything, run the scenario, stop everything, set the exit code |
| `run(data)` | 78–297 | The main scenario: Tally posting, bank, AI, Zoho, GST, platform, security |
| `portal_checks(data)` | 299–343 | Data route, office switch and the portal session |
| `gstin_with_check(first14)` | 345–350 | Complete a GSTIN with its check character |
| `data_v5_file` | 352 | A list that remembers the file name of the 0.5 test client |
| `run_v5(data)` | 354–481 | 0.5 features: rate-wise map, masters first, XML fallback, global rules, bulk proposals, suggestions, Zoho masters |
| `run_v5b(data)` | 483–520 | 0.5 beta 1 batch two: rule codes, bank profiles, client reply, GSTR-2B into books, client folders, global find |
| entry point | 522–523 | Calls `main()` when the file is started directly |

### api_test.py: header, imports and constants (lines 1–12)

**Purpose:** `# say what the file is, load the tools it needs, and fix the ports and the shared result list`

**Flow:**
```
  python3 tests/api_test.py [binary]
        │
        ▼
  import modules ──► BIN = argument or target/release/voucherflow
        │
        ▼
  APP, TALLY, SVC, HOLE, PORTAL = five ports ──► RESULTS = []  (filled by check)
```

**Code (verbatim, lines 1–12 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `"""End-to-end API scenario test. ..."""` — a docstring (text in triple quotes at the top of a file). It is the usage note. It says "stand-in AI and Zoho services" and "new temporary data folder".
2. `import io, json, os, ...` — loads standard-library modules. `io` gives in-memory files, `socket` raw network, `sqlite3` the plain database reader, `subprocess` starting programs, `tempfile` temporary folders, `urllib.request` HTTP calls, `zipfile` reading `.vfwp` bundles. Nothing here needs `pip`.
3. `HERE = os.path.dirname(os.path.abspath(__file__))` — the folder holding this file. `__file__` is the path of the running script; `abspath` makes it absolute.
4. `BIN = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "target", "release", "voucherflow")` — the program to test. If you type a path after the script name, `sys.argv[1]` is that path; otherwise it uses the default release build.
5. `APP, TALLY, SVC, HOLE, PORTAL = 18777, 19000, 19100, 19009, 19200` — five names assigned in one line from five numbers (a tuple unpacking). They are TCP port numbers on `127.0.0.1`, so the test does not clash with a copy of the app you may have open.
6. `TOKEN = "t3st"` — the session token. The program checks it in the `X-VF-Token` header on every request; `main` hands the same value to the program.
7. `RESULTS = []` and `WORK = ""` — `RESULTS` collects `True` or `False` for each check. `WORK` will hold the folder where the stand-ins write their log files; `main` fills it.

**To change it safely:**
- If you change a port, change it in one place here; `main` passes the port numbers to the child programs as arguments.
- Pick ports that no other program on your PC uses.

### api_test.py: check (lines 14–16)

**Purpose:** `# record one test result and print PASS or FAIL with a label`

**Flow:**
```
  check(cond, label, extra)
        │
        ▼
  RESULTS.append(True/False)
        │
        ▼
  cond true? ──yes──► print "PASS label"
        │no
        ▼
  print "FAIL label" (+ "[extra]" cut to 300 characters when extra is given)
```

**Code (verbatim, lines 14–16 of prototype/tests/api_test.py):**

```python
def check(cond, label, extra=""):
    RESULTS.append(bool(cond))
    print(("PASS " if cond else "FAIL ") + label + ("" if cond or not extra else f"  [{str(extra)[:300]}]"))
```

**How it works, part by part:**
1. `def check(cond, label, extra=""):` — defines the function. `cond` is any value that is true or false, `label` is the sentence printed, `extra` is optional evidence (a default of `""` makes it optional).
2. `RESULTS.append(bool(cond))` — `bool(...)` turns anything into `True` or `False` (an empty list is `False`, a non-empty one `True`). The list grows by one entry per check. At the end `main` counts them.
3. `print(("PASS " if cond else "FAIL ") + label + ...)` — a conditional expression picks the word, then `+` joins text.
4. `("" if cond or not extra else f"  [{str(extra)[:300]}]")` — add nothing when the check passed or no evidence was given; otherwise add the evidence in square brackets. `str(extra)[:300]` turns it into text and keeps the first 300 characters, so a large JSON reply does not flood the screen.

**To change it safely:**
- Every scenario line calls `check`; keep the three-argument shape (condition, label, evidence).
- A check that always passes (see line 83, `... or True`) is worth no more than a printed line. Prefer a real condition.

### api_test.py: call (lines 18–27)

**Purpose:** `# send one HTTP request to the program under test and give back its answer as Python data`

**Flow:**
```
  call(path, body, raw_body, get_bytes)
        │
        ▼
  data = raw bytes │ JSON of body │ nothing
        │
        ▼
  method = GET if no data, else POST ──► headers: token + JSON
        │
        ▼
  urlopen (wait up to 120 s)
     ├─ ok ──► get_bytes? ──yes──► raw bytes
     │                  └──no───► parsed JSON
     └─ HTTP error code ──► {"error": text from the reply}
```

**Code (verbatim, lines 18–27 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `def call(path, body=None, raw_body=None, get_bytes=False):` — `path` is like `/api/docs?kind=sales`. `body` is a Python dict to send as JSON. `raw_body` is raw bytes (a file) to send as it is. `get_bytes=True` means "do not parse the answer; give me the bytes" (used for downloads such as `.vfrules`, PDFs, zips).
2. `url = f"http://127.0.0.1:{APP}{path}"` — the full address; the program listens only on the local machine.
3. `data = raw_body if raw_body is not None else (None if body is None else json.dumps(body).encode())` — a nested conditional expression. If a raw body is given, use it. Else, if there is no `body`, use `None`. Else turn the dict into JSON text and then into bytes with `.encode()`.
4. `req = urllib.request.Request(url, data=data, method="GET" if data is None else "POST", headers={...})` — builds the request object. The rule: no data means GET, any data means POST. Every request carries the token header, so the program accepts it, and says it is JSON.
5. `try:` / `with urllib.request.urlopen(req, timeout=120) as r:` — sends the request and waits up to 120 seconds (posting to a silent Tally takes long). The `with` block closes the connection afterwards.
6. `b = r.read()` — the whole answer as bytes.
7. `return b if get_bytes else json.loads(b)` — either the bytes, or the bytes parsed from JSON into dicts and lists.
8. `except urllib.error.HTTPError as e:` — the program answers with a 4xx or 5xx code for a refused request. Instead of crashing, the helper returns `{"error": ...}`. `e.read()` is the reply body; `json.loads(...).get("error", "")` takes its `error` text, or an empty string. This is why many checks read `x.get("error", "")`.
9. A refused connection (program not running) is **not** caught; the script stops with a traceback. That is the right behaviour for a test.

**To change it safely:**
- All checks of the form `"error" in call(...)` depend on the `{"error": ...}` shape. Do not change it.
- The 120-second timeout matters for the "no answer from Tally" check (line 108).

### api_test.py: imp and sheets (lines 29–35)

**Purpose:** `# two shortcuts: upload a file for import, and fetch the sheets of a report`

**Flow:**
```
  imp(name, content, kind=..., account=...)           sheets(rid)
        │                                                   │
        ▼                                                   ▼
  query string name=..&kind=..&account=..     GET /api/report?id=R12
        │                                                   │
        ▼                                                   ▼
  POST /api/import?... with file bytes        dict? ──yes──► its "sheets" list
        │                                          └─no────► []
        ▼
  result dict (rows, kind, notes, error)
```

**Code (verbatim, lines 29–35 of prototype/tests/api_test.py):**

```python
def imp(name, content, **q):
    qs = "&".join(f"{k}={urllib.parse.quote(str(v))}" for k, v in {"name": name, **q}.items())
    return call(f"/api/import?{qs}", raw_body=content)

def sheets(rid):
    r = call(f"/api/report?id={rid}")
    return r.get("sheets", []) if isinstance(r, dict) else []
```

**How it works, part by part:**
1. `def imp(name, content, **q):` — `name` is the file name (the program decides the file type from its ending), `content` is the file's bytes, and `**q` collects any other named arguments such as `kind="bank"` and `account="SBI CA 9901"` into a dict `q`.
2. `{"name": name, **q}` — a new dict with `name` first and then everything from `q` spread into it.
3. `"&".join(f"{k}={urllib.parse.quote(str(v))}" for k, v in {...}.items())` — joins `key=value` pieces with `&`. `quote` makes spaces and symbols safe in a web address (`SBI CA 9901` becomes `SBI%20CA%209901`). `.items()` gives key-value pairs.
4. `return call(f"/api/import?{qs}", raw_body=content)` — a POST of the file bytes with the details in the address.
5. `def sheets(rid):` — `rid` is a report id such as `"R11"`. `r = call(f"/api/report?id={rid}")` fetches it.
6. `return r.get("sheets", []) if isinstance(r, dict) else []` — a good reply is a dict with a `sheets` list. Anything else (an error dict has no `sheets`) gives an empty list. `isinstance(r, dict)` asks "is `r` a dict?". `check(sheets("R15") ...)` therefore fails cleanly when a report breaks.

**To change it safely:**
- `urllib.parse` is imported inside `main` (line 57), not at the top; `imp` works only after `main` has run that line.
- Add a new query option by passing it as a named argument, for example `imp("x.csv", data, kind="bank", preset="Test Co-op Bank")` (line 155).

### api_test.py: blackhole (lines 37–41)

**Purpose:** `# a fake server that accepts a connection and then says nothing, to test the "no answer" path`

**Flow:**
```
  open a socket on 127.0.0.1:19009 ──► listen
        │
        ▼
  loop forever: accept a client ──► keep it in a list (never reply, never close)
```

**Code (verbatim, lines 37–41 of prototype/tests/api_test.py):**

```python
def blackhole():
    s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); s.bind(("127.0.0.1", HOLE)); s.listen(5)
    conns = []
    while True:
        c, _ = s.accept(); conns.append(c)
```

**How it works, part by part:**
1. `s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)` — makes a network socket and allows the port to be reused at once after a restart.
2. `s.bind(("127.0.0.1", HOLE)); s.listen(5)` — attaches it to the port and allows five waiting connections.
3. `conns = []` and `while True:` — an endless loop; `c, _ = s.accept()` waits for a client and gives its socket `c` (the `_` is the unused address).
4. `conns.append(c)` — keeping `c` in a list stops Python closing it, so the program under test sees an open connection with no reply. The test sets Tally's port to `HOLE` (line 106) to simulate a hung Tally.

**To change it safely:**
- It runs as a daemon thread (line 64), so it ends with the test. Do not call it directly.
- The check that depends on it is line 109 ("no answer from Tally gives 'unknown'").

### api_test.py: text_pdf (lines 43–54)

**Purpose:** `# write a tiny one-page PDF with text lines, by hand, to stand in for a bank's PDF statement`

**Flow:**
```
  lines of text ──► page drawing commands (BT ... Tj T* ... ET)
        │
        ▼
  five PDF objects: catalog, pages, page, font, content
        │
        ▼
  write "%PDF-1.4" ──► each object, noting its byte offset
        │
        ▼
  xref table of offsets ──► trailer ──► bytes
```

**Code (verbatim, lines 43–54 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `ops = "BT /F1 9 Tf 40 800 Td 12 TL\n" + ...` — the page drawing language. `BT` begins text, `/F1 9 Tf` picks font F1 at size 9, `40 800 Td` moves to the top left, `12 TL` sets the line spacing.
2. `"".join("(%s) Tj T*\n" % l for l in lines)` — for each line of text, `(text) Tj` draws it and `T*` moves down. `%s` is filled with `l`. Then `"ET"` ends the text.
3. `objs = [...]` — the five numbered objects of a PDF: the catalogue, the page list, the page (size 595 by 842, A4), the font (Helvetica) and the content stream whose `/Length` is `len(ops) + 1`.
4. `out, offs = b"%PDF-1.4\n", []` — start the file with the header; keep a list of where each object begins.
5. `for k, o in enumerate(objs):` — `enumerate` gives a counter `k` with each item `o`. `offs.append(len(out))` stores the current length (the object's byte position). `out += b"%d 0 obj\n%s\nendobj\n" % (k + 1, o.encode())` appends the object; `%` works on bytes.
6. `x = len(out)` — where the cross-reference table starts.
7. `out += b"xref\n0 %d\n0000000000 65535 f \n" % (...) + b"".join(b"%010d 00000 n \n" % o for o in offs)` — one 20-byte row per object: its offset with ten digits, then `n` ("in use").
8. `return out + b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (...)` — the trailer points to the catalogue and to `x`. `%%%%EOF` prints as `%%EOF` because `%%` is a literal percent sign.

**To change it safely:**
- A bracket `(` or `)` inside a line would break the drawing command. Keep test lines plain text.
- The check using it is line 138: the program must read two rows and decide Dr or Cr from the running balance.

### api_test.py: gstin_with_check (lines 345–350)

**Purpose:** `# build a valid-looking GSTIN by adding the check character, for test data only`

**Flow:**
```
  first 14 characters
        │
        ▼
  for each position k: value = index in 0-9A-Z × (1 or 2)
        │            total += value // 36 + value % 36
        ▼
  check = character at (36 − total mod 36) mod 36
        │
        ▼
  14 characters + check = 15-character GSTIN
```

**Code (verbatim, lines 345–350 of prototype/tests/api_test.py):**

```python
def gstin_with_check(first14):
    """Completes a GSTIN with its check character (base-36 weighted sum), for test data only."""
    cs = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"; total = 0
    for k, ch in enumerate(first14):
        v = cs.index(ch) * (2 if k % 2 else 1); total += v // 36 + v % 36
    return first14 + cs[(36 - total % 36) % 36]
```

**How it works, part by part:**
1. `cs = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"; total = 0` — the 36 allowed characters, in order, and a running sum.
2. `for k, ch in enumerate(first14):` — loops over the 14 characters with their position `k`.
3. `v = cs.index(ch) * (2 if k % 2 else 1)` — `cs.index(ch)` is the character's number (0–35). Characters at odd positions are multiplied by 2, others by 1. `k % 2` is the remainder after dividing by 2, so it is 0 (false) or 1 (true).
4. `total += v // 36 + v % 36` — `//` is whole-number division and `%` the remainder. Adding both folds a value of 36 or more back into base 36.
5. `return first14 + cs[(36 - total % 36) % 36]` — the check character makes the total a multiple of 36. The outer `% 36` turns 36 into 0.

**To change it safely:**
- The program validates GSTINs, so a made-up ID would be refused. `run_v5` uses this helper for the test client (line 357).
- If the Rust GSTIN check changes, change this helper to match.

### api_test.py: main (lines 56–76)

**Purpose:** `# start the stand-ins and the program, run the scenario, stop everything, and set the exit code`

**Flow:**
```
  temp data folder + temp work folder
        │
        ▼
  start faketally, fakeservices, fakeportal (child processes)
        │
        ▼
  start blackhole thread ──► start voucherflow with VF_* environment
        │
        ▼
  wait 1.5 s ──► run(data)  ─── finally ───► terminate children
        │
        ▼
  print "N of M checks passed" ──► exit 0 if all passed, else 1
```

**Code (verbatim, lines 56–76 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `import urllib.parse  # noqa: F401` — loads the URL helpers here; `# noqa` tells a code checker "the import looks unused, but it is used by `imp`".
2. `data = tempfile.mkdtemp(prefix="vf_api_")` — makes a new empty folder (the program's data folder). `work = WORK = tempfile.mkdtemp(...)` assigns the same value to two names; the stand-ins run with this folder as their working directory, so their log files land there.
3. `procs = [subprocess.Popen([sys.executable, os.path.join(HERE, "faketally.py"), str(TALLY), "ok"], cwd=work), ...]` — starts a child Python (`sys.executable` is the Python now running) with the script, the port as text and a mode. `cwd=work` sets its working folder. The third child gets the GSTR-2B sample file as a second argument.
4. `threading.Thread(target=blackhole, daemon=True).start()` — runs `blackhole` in the background.
5. `env = dict(os.environ, VF_DATA=data, VF_PORT=str(APP), VF_TOKEN=TOKEN, VF_NO_BROWSER="1", VF_BROWSER=..., VF_BROWSER_ARGS=...)` — copies the current environment variables and adds the program's settings: data folder, port, token, "do not open a browser", and the Chrome used by the portal session (headless, no sandbox).
6. `procs.append(subprocess.Popen([BIN], env=env, stdout=..., stderr=...))` — starts the program; `DEVNULL` discards its output.
7. `time.sleep(1.5)` — gives all servers time to start listening.
8. `try: run(data)` / `finally: for p in procs: p.terminate()` — `finally` runs even if `run` crashes, so no child process is left behind.
9. `print(f"\n{sum(RESULTS)} of {len(RESULTS)} checks passed. Data folder: {data}")` — `sum` of booleans counts the `True`s.
10. `sys.exit(0 if all(RESULTS) else 1)` — exit code 0 only if every result is true. CI uses this code to pass or fail the build.

**To change it safely:**
- A new stand-in server needs three things: a port constant, a `Popen` line here, and `terminate` happens automatically through `procs`.
- The program reads `VF_DATA`, `VF_PORT`, `VF_TOKEN`; renaming them in Rust needs the same change here.

### api_test.py: run, start of the scenario (lines 78–86) and entry point (lines 522–523)

**Purpose:** `# create the demo workspace, point the program at the stand-in Tally, and make the first checks`

**Flow:**
```
  POST /api/demo ──► check workspace made
  POST /api/settings tally_port=19000
  GET /api/recon ──► check lines > 5
  POST /api/tally/test, /api/tally/ledgers ──► checks
```

**Code (verbatim, lines 78–86 of prototype/tests/api_test.py):**

```python
def run(data):
    demo = call("/api/demo", {})
    check("file" in demo or "error" not in demo, "demo workspace created", demo)
    call("/api/settings", {"tally_port": str(TALLY)})
    check(len(call("/api/recon").get("lines", [])) > 5, "M2 reconciliation lines present")
    check(call("/api/tally/test", {}).get("companies") is not None or True, "Tally test answered")
    led = call("/api/tally/ledgers", {})
    check("error" not in led, "ledger list fetched", led)

```

**Code (verbatim, lines 721–722 of prototype/tests/api_test.py):**

```python
if __name__ == "__main__":
    main()
```

**How it works, part by part:**
1. `demo = call("/api/demo", {})` — an empty dict as body means a POST with `{}` as JSON. The program builds a demo workspace with the sample company (the stand-in answers as "Mannar and Company").
2. `check("file" in demo or "error" not in demo, "demo workspace created", demo)` — `in` on a dict tests for a key. Passes if there is a `file` key or no `error` key.
3. `call("/api/settings", {"tally_port": str(TALLY)})` — settings values are sent as text, so the port number is wrapped in `str`.
4. `len(call("/api/recon").get("lines", [])) > 5` — chaining a call and `.get` in one line. No body means GET.
5. `check(... is not None or True, "Tally test answered")` — `or True` means this check cannot fail. It only proves the endpoint returns without crashing.
6. Lines 522–523: `if __name__ == "__main__": main()` — `main()` runs only when you start the file with `python3`, not when another file imports it.

**To change it safely:**
- Everything after line 86 depends on the demo workspace's data (at least five sales, one document for "Sewell Knits", which the stand-in Tally rejects, and bank rows). A new demo workspace needs a re-read of the checks on lines 88–135.

### api_test.py: the scenario — every check

The scenario runs in order and the data from one block feeds the next (for example, line 91 posts sales that line 98 reads back). There are **125 `check(...)` calls** in the file. The call at line 266 sits in a `for` loop over R1 to R15, so a full run prints **139 results**. The build-status page says 136 API checks; the file has grown since, so trust the total printed by your own run.

Sections of `run` and where they sit: M1 posting 87–112; M4 bank 114–176; AI 178–196; Zoho 198–206; M3 GST 208–228; platform 230–297 (formats, inbox, sign-off, encryption, audit chain); `portal_checks` 299–343; `run_v5` 354–481; `run_v5b` 483–520.

| # | Check label | What it proves | Line |
|---:|---|---|---:|
| 1 | demo workspace created | The demo workspace is built by one call and no error comes back. | 80 |
| 2 | M2 reconciliation lines present | The reconciliation screen (M2) has more than 5 lines from the demo data. | 82 |
| 3 | Tally test answered | Tally test endpoint replies. Weak check: `or True` makes it always pass. | 83 |
| 4 | ledger list fetched | The ledger list fetch from the stand-in Tally gives no error. | 85 |
| 5 | sales posted, Tally's rejection recorded | At least 5 sales posted and at least 1 rejected (Sewell Knits is refused by the stand-in). | 91 |
| 6 | re-post refused as duplicate | Posting the same ids again gives only "duplicate", never a second voucher. | 93 |
| 7 | snapshot backup taken before posting | A snapshot backup named "before_post" exists after the first post. | 95 |
| 8 | read-back verified every posted voucher in Tally | Every voucher the app calls posted is found again in Tally's book. | 98 |
| 9 | party masters with GST details sent | Party masters (customers, suppliers) are created, or already there. | 100 |
| 10 | party master XML carries GST registration details | The XML sent to Tally holds `LEDGSTREGDETAILS.LIST` (GST registration data). | 102 |
| 11 | a purchase document passes every check | At least one purchase document passes every pre-post check, so later tests have input. | 107 |
| 12 | f"no answer from Tally gives 'unknown' ({time.time() - t0:.0f}s)" | When Tally does not answer (blackhole port), the result is "unknown", not "failed". | 109 |
| 13 | read-back resolved the unknown result | Read-back finds the lost voucher missing and sets it to `confirmed_not_posted`. | 112 |
| 14 | auditor flags raised | The auditor-flags run marks at least one bank row. | 116 |
| 15 | UTR and payment mode stored as fields | UTR and payment mode (UPI) are separate fields on bank rows. | 118 |
| 16 | second bank imported | A second bank account (CSV) imports one row. | 124 |
| 17 | contra pair found across banks | The same amount leaving one bank and entering another is paired as a contra. | 126 |
| 18 | paired deposit side is not posted twice | The deposit side of a pair is blocked, so a contra is not posted twice. | 129 |
| 19 | bank book pulled from Tally | Bank vouchers posted to Tally can be pulled back as a bank book of the same count. | 133 |
| 20 | R15 bank reconciliation statement built | Report R15 (bank reconciliation) has a "Balance as per books" row. | 135 |
| 21 | text PDF statement imported, direction from balance | A hand-made text PDF imports 2 rows; debit or credit is worked out from the balance. | 138 |
| 22 | scanned PNG statement read by OCR; balance carries | A scanned PNG is read by OCR into 4 rows, with notes on OCR and balance carry. | 143 |
| 23 | scanned PDF statement read by OCR; balance carries | The same for a scanned PDF (JPEG page). | 145 |
| 24 | bank format saved in B4 | A user-defined bank format (B4 preset) is saved. | 149 |
| 25 | sample rows shown to define the format | The sample endpoint returns rows so the user can map columns. | 152 |
| 26 | without the format the file is refused with a pointer to B4 | A strange CSV without its format is refused with an error. | 154 |
| 27 | statement read with the bank format; Dr/Cr and dates right | With the saved format, 3 rows come in with Dr/Cr and month-first dates right. | 156 |
| 28 | split that does not add up is refused | A split whose parts differ from the total is refused with "difference". | 161 |
| 29 | three equal splits create a split proposal | The third equal split creates one split proposal. | 165 |
| 30 | split proposal waits in L2 with support 3 | The proposal sits in screen L2 as `open` with support 3. | 167 |
| 31 | split voucher posted with one line per cost centre | The split voucher posted to Tally has one cost-centre allocation per part. | 170 |
| 32 | R4 shows split ledgers, not the split marker | Report R4 shows real ledgers, not the "(Split)" marker. | 172 |
| 33 | similarity suggester ran | The similarity suggester runs and returns a `suggested` field. | 174 |
| 34 | rule ageing ran | Rule ageing runs and returns a `suspended` field. | 176 |
| 35 | AI refuses to run without a stored key | The AI worker refuses to run when no API key is stored. | 181 |
| 36 | API key held in the secret store, not the workspace | The key is reported as held in the secret store. | 183 |
| 37 | API key absent from the workspace file | The text `sk-test` does not appear in the workspace file bytes. | 185 |
| 38 | AI calls made with masked prompts only | Prompts reached the stand-in AI masked (it refuses any raw GSTIN or phone). | 188 |
| 39 | AI answers validated against the allowed ledgers | Every AI answer is either suggested or rejected against the allowed ledger list. | 189 |
| 40 | unconfirmed AI suggestion is blocked from posting | An unconfirmed AI suggestion cannot be posted. | 193 |
| 41 | a person confirms the AI suggestion | A person's confirmation unblocks it (1 row confirmed). | 195 |
| 42 | every AI call logged | The AI log has one row per AI call. | 196 |
| 43 | Zoho sign-in and chart of accounts | Zoho sign-in works and the chart of accounts has 15 accounts. | 202 |
| 44 | journals created in Zoho Books through the API | Journals reached the stand-in Zoho in the same number the app says it posted. | 206 |
| 45 | R11 GSTR-1 tables | R11 has exactly six sheets, in order. | 210 |
| 46 | GSTR-1 periods listed | GSTR-1 period 042026 is listed. | 212 |
| 47 | GSTR-1 JSON for upload built | The GSTR-1 JSON built for upload holds `fp`, `b2b`, `doc_issue`, `hsn`. | 215 |
| 48 | filed GSTR-1 JSON imported back | The same JSON read back is recognised as a filed GSTR-1. | 217 |
| 49 | three-way tie: books agree with the GSTR-1 built from them | Books and the GSTR-1 built from them agree (difference `{"m": 0}`). | 221 |
| 50 | three-way tie: difference to 3B shown in red | The difference to the typed GSTR-3B is flagged in red (`x` = 1). | 222 |
| 51 | R12 credit utilisation table | The credit-utilisation table has 5 rows. | 224 |
| 52 | R13 ITC schedule, carry-forward, vendor letters | R13 has its three sheets and the ITC schedule is not empty. | 226 |
| 53 | vendor letters written | At least one vendor letter file is written to the folder. | 228 |
| 54 | .vfrules exported | The rules export has format `vfrules`. | 232 |
| 55 | edited .vfrules refused | A rules file with an edited ledger name fails the checksum. | 235 |
| 56 | .vfq client replies imported | The client's replies in the exported `.vfq` workbook are imported. | 245 |
| 57 | inbox file imported and moved to done | A CSV dropped in the inbox folder is imported and moved to `done`. | 249 |
| 58 | maker-checker: preparer cannot review | The preparer cannot sign off their own work (maker-checker). | 251 |
| 59 | sign-off recorded and period locked | A different reviewer signs off and the period is locked. | 253 |
| 60 | posting into a locked period refused | Posting a document dated inside the locked period is refused. | 257 |
| 61 | .vfwp bundle: every file matches its manifest hash | Each file in the `.vfwp` zip matches its SHA-256 in the manifest; 29 or more files. | 262 |
| 62 | PDF summary of a report | The report PDF starts `%PDF-1.4` and ends `%%EOF`. | 264 |
| 63 | f'{rid} renders' | Each of R1 to R15 returns at least one sheet (runs 15 times). | 266 |
| 64 | workspace file is encrypted on disk | The workspace file does not start with the SQLite header: it is encrypted. | 269 |
| 65 | plain SQLite cannot read the workspace | A plain `sqlite3` connection cannot read it. | 274 |
| 66 | recovery key shown matches the workspace key | The recovery key shown equals the key file on disk. | 277 |
| 67 | backups are encrypted too | Backup files are encrypted as well. | 280 |
| 68 | a wrong recovery key is refused | A wrong recovery key is refused when bringing in a workspace. | 282 |
| 69 | workspace from another PC brought in with its recovery key | The right recovery key lets a workspace from another PC in. | 284 |
| 70 | an older plain workspace is encrypted when opened | An old unencrypted workspace is encrypted the first time it is opened. | 288 |
| 71 | audit chain intact | The audit hash chain verifies. | 292 |
| 72 | tampering with the audit trail is detected | After one audit row is edited with SQLCipher, verify fails at row 5. | 296 |
| 73 | data route is manual and the office switch is off by default | The data route is manual and the office switch is off at the start. | 302 |
| 74 | automated route refused while the office switch is off | The automated route is refused while the switch is off. | 304 |
| 75 | switch-on refused without the terms confirmation | Switching on without ticking the terms is refused. | 306 |
| 76 | switch-on refused without a written-permission reference | Switching on with a too-short permission reference is refused. | 308 |
| 77 | API access date beyond 30 days refused | An API access date more than 30 days ahead is refused. | 310 |
| 78 | portal session refused on the manual route | Starting a portal session on the manual route is refused. | 312 |
| 79 | office switch turned on with who and when recorded | With terms and reference, the switch turns on and records who and when. | 314 |
| 80 | client route set to the automated portal session | The client route can now be set to the automated session. | 316 |
| 81 | portal session started (stand-in portal, headless browser) | The portal session starts against the stand-in portal in a headless browser. | 320 |
| 82 | captcha picture shown to the operator | The captcha picture is shown to the operator (a long base64 string). | 325 |
| 83 | session signed in, downloaded GSTR-2B and left GSTR-1 for later | The session ends `done`, downloads GSTR-2B and leaves GSTR-1 for later. | 330 |
| 84 | the portal password is not in the audit trail | R9 (audit trail) shows `portal.session` but never the password. | 331 |
| 85 | downloaded GSTR-2B imported through the normal path | The downloaded GSTR-2B goes through the normal import path. | 334 |
| 86 | import batch records source portal_auto | The import batch records its source as `portal_auto`. | 336 |
| 87 | R6 shows the source of each import | R6 shows the source column and `portal_auto`. | 338 |
| 88 | office switch turned off; the permission reference is kept | Switching off keeps the permission reference on record. | 340 |
| 89 | portal session refused once the office switch is off | After switch-off the portal session is refused again. | 342 |
| 90 | 0.5 test client created | A new client "Kokraan Mekraan Traders" is created with a valid test GSTIN. | 360 |
| 91 | register with a two-rate invoice read as 4 documents | A register with one two-rate invoice reads as 4 documents (the "5+18" rate shows). | 370 |
| 92 | P5 finds every rate and supply combination | P5 finds each rate and supply (Intra or Inter) combination. | 373 |
| 93 | P5 suggests rate-wise sales and output tax ledgers | P5 suggests "Sales Local 18%" with Output CGST 9% and Output SGST 9%. | 375 |
| 94 | map saved and applied to every open sales document | The map saves 4 rows and applies to 4 open documents. | 378 |
| 95 | two-rate invoice builds one line per rate with rate-wise tax ledgers | The two-rate invoice makes one line per rate; debits and credits net to 0. | 382 |
| 96 | masters plan gives groups before any ledger list | The masters plan names groups even before any ledger list exists. | 385 |
| 97 | rate-mapped sales posted to Tally | The 4 mapped sales post to Tally. | 389 |
| 98 | missing masters created first: rate ledgers, tax ledgers, new party; existing ledgers left alone | Missing ledgers are created first with the right group; existing ones are left alone. | 390 |
| 99 | masters sent before the first voucher, with GST duty head | In the log, ledger XML comes before the first voucher and has the GST duty head. | 393 |
| 100 | ledger with no known group blocks the voucher | A ledger with no known group blocks its voucher with a clear message. | 401 |
| 101 | group set by a person is used for the master; a wrong group name is refused | A group set by a person is used; a wrong group name is refused. | 406 |
| 102 | Tally offline: XML written with the missing masters | With Tally down, an XML file is written with the masters first. | 412 |
| 103 | downloaded XML holds masters before the voucher | The downloaded XML has the ledger before the voucher. | 415 |
| 104 | outbox download refuses a path outside the outbox | A path like `..%2Fsecrets.xml` is refused by the outbox download. | 416 |
| 105 | Tally masters XML (UTF-16) imported into the ledger list | A UTF-16 Tally masters XML is read into the ledger list (2 ledgers). | 420 |
| 106 | global rule does not act while the client has global rules off | A global rule does nothing while the client has global rules off. | 431 |
| 107 | global rule classifies once the client switches it on | After the client switches global rules on, it classifies and counts a hit. | 435 |
| 108 | one global rule switched off for one client; a client rule wins over a global rule | One global rule can be switched off for one client; a client rule beats a global one. | 441 |
| 109 | share finds the existing global rule; adopt copies it into the client | Share finds the existing global rule; adopt copies it into the client. | 444 |
| 110 | firm store is encrypted; firm changes are in the client's audit trail | The firm store file is encrypted and its changes appear in the client's audit trail. | 446 |
| 111 | proposals found for Suspense groups from neighbours and the chart library, with a row preview | Mining makes 2 proposals for Suspense groups with row counts. | 453 |
| 112 | bulk approval classifies every row of the groups | Bulk accept of both proposals classifies every row of those groups. | 457 |
| 113 | suggestions rank learned ledgers first and show the Tally group | Suggestions put learned ledgers first and show the Tally group. | 462 |
| 114 | Zoho books show Zoho account types; suggestion test scores learned rows | With Zoho books the group is the Zoho account type; the suggestion test scores learned rows. | 467 |
| 115 | chart library with 28 Tally groups and 300+ standard ledgers | The chart library has 28 Tally groups and 300+ ledgers. | 469 |
| 116 | Zoho: missing accounts created with account types before journals | Zoho gets missing accounts, with account types, before journals. | 477 |
| 117 | Zoho: parties created as contacts; journal party line carries the contact | Parties become Zoho contacts and the journal party line carries the contact id. | 479 |
| 118 | a Zoho sign-in switches suggestions to Zoho account types | A Zoho sign-in sets books to `zoho` in the state. | 480 |
| 119 | rules get automatic codes U0001, U0002, ... | New rules get codes U0001, U0002... and every rule has a code. | 486 |
| 120 | clean statement saved as a bank profile and recognised on the next import | A clean statement is saved as a bank profile and recognised next time. | 490 |
| 121 | client reply gives a ledger suggestion; applied to the bank row and the query closed | A client's reply gives a ledger suggestion; applying it updates the row and closes the query. | 501 |
| 122 | GSTR-2B invoices booked as purchases once, with their source marked | GSTR-2B invoices are booked as purchases once; a second call books none. | 507 |
| 123 | client created in its own folder; its backups are kept there | A client made with its own folder keeps its file and backups there. | 514 |
| 124 | global find returns documents by party and by amount | Global find returns documents by party name and by amount. | 518 |
| 125 | a data folder must be a full path to a writable folder | A relative data-folder path is refused. | 520 |

Twelve representative blocks follow. Together they show every technique the other checks reuse.

### api_test.py: block 1, post, duplicate, backup, read-back (lines 87–102)

**Purpose:** `# post the sales to Tally, prove a second post is refused, and read every voucher back from Tally`

**Flow:**
```
  GET sales ──► ids ──► POST /api/post (target tally) ──► summary {posted, rejected}
                                  │
            same ids again ───────┤──► summary {duplicate = posted, posted = 0}
                                  ▼
  GET backups ──► "before_post" snapshot exists
  POST readback ──► every posted voucher "verified in Tally"
  POST party_masters, then read the stand-in's log file for GST registration XML
```

**Code (verbatim, lines 87–102 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `sales = call("/api/docs?kind=sales"); sids = [d["id"] for d in sales]` — two statements on one line, separated by `;`. The list comprehension keeps only the `id` of each document.
2. `r = call("/api/post", {"table": "doc", "ids": sids, "target": "tally"})` — the body is a dict; `call` turns it into JSON. `table` says documents (not bank rows), `target` says Tally.
3. `sm = r.get("summary", {})` — the counts. `.get(..., {})` gives an empty dict when `summary` is missing, so the next line cannot crash.
4. `sm.get("posted", 0) >= 5 and sm.get("rejected", 0) >= 1` — at least five posted and one rejected. The rejection comes from the stand-in: it refuses any voucher containing "Sewell Knits".
5. The second post (`r2`) uses the same ids. `duplicate == posted and posted == 0` proves the idempotency key works: Tally would otherwise get the vouchers twice.
6. `b["files"][0]["name"]` — the first backup file's name must contain `before_post`. Indexing `[0]` takes the first list item; `"x" in text` tests for a word inside text.
7. `verified = [x for x in rb.get("results", []) if x["verdict"] == "verified in Tally"]` — filters the read-back results; the count must equal the posted count.
8. `check(pm.get("created", 0) >= 1 or "already" in pm.get("message", ""), ...)` — `or` accepts either "created some" or a message saying they already exist.
9. `open(os.path.join(WORK, "tally_log.txt")).read()` — the stand-in appends every request it gets to this file (`faketally.py` line 21). The check looks for the XML tag `LEDGSTREGDETAILS.LIST` in the log: proof the program sent GST details.

**To change it safely:**
- If the Rust code changes the summary field names (`posted`, `rejected`, `duplicate`), update lines 91 and 93.
- `faketally.py` decides which party is rejected (line 35); keep "Sewell Knits" in the demo data.

### api_test.py: block 2, an unknown result resolved by read-back (lines 104–112)

**Purpose:** `# when Tally does not answer, the voucher must be "unknown", and a later read-back must settle it`

**Flow:**
```
  pick a purchase doc that passes checks ──► point Tally port at the blackhole
        │
        ▼
  POST /api/post ──► waits (no answer) ──► summary unknown = 1
        │
  restore real Tally port ──► POST readback ──► "not in Tally" + status confirmed_not_posted
```

**Code (verbatim, lines 104–112 of prototype/tests/api_test.py):**

```python
    # ---------- unknown result resolved by read-back
    pids = [d["id"] for d in call("/api/docs?kind=purchase") if d["status"] == "imported" and not call("/api/check", {"table": "doc", "id": d["id"]}).get("errors")][:1]
    call("/api/settings", {"tally_port": str(HOLE)})
    check(pids, "a purchase document passes every check", [call("/api/check", {"table": "doc", "id": d["id"]}).get("errors") for d in call("/api/docs?kind=purchase")][:3])
    t0 = time.time(); u = call("/api/post", {"table": "doc", "ids": pids, "target": "tally"})
    check(u.get("summary", {}).get("unknown") == 1, f"no answer from Tally gives 'unknown' ({time.time()-t0:.0f}s)", u.get("summary"))
    call("/api/settings", {"tally_port": str(TALLY)})
    rb2 = call("/api/tally/readback", {})
    check(any(x["verdict"] == "not in Tally" and x["status"] == "confirmed_not_posted" for x in rb2.get("results", [])), "read-back resolved the unknown result", rb2)
```

**How it works, part by part:**
1. `pids = [d["id"] for d in call(...) if d["status"] == "imported" and not call("/api/check", {...}).get("errors")][:1]` — a comprehension with a call inside its test. A document qualifies when it is still `imported` and its check returns no errors (`not []` is true). `[:1]` keeps at most the first one, giving a list of zero or one id.
2. `call("/api/settings", {"tally_port": str(HOLE)})` — the app now believes Tally is at the blackhole port.
3. `check(pids, "...", [...][:3])` — a non-empty list counts as true. The third argument is evidence shown only on failure: the first three documents' errors.
4. `t0 = time.time(); u = call(...)` — notes the start time. The post blocks until the app gives up waiting.
5. `f"no answer from Tally gives 'unknown' ({time.time()-t0:.0f}s)"` — an f-string with a calculation and `:.0f` (no decimals). The label reports how long the wait took.
6. After restoring the port, `rb2` is the read-back. `any(x["verdict"] == "not in Tally" and x["status"] == "confirmed_not_posted" for x in ...)` — `any` is true if at least one item meets the test. It proves that the app does not guess: it asks Tally and then records the truth.

**To change it safely:**
- This is the slowest check; the app's timeout decides the wait. A shorter timeout in Rust shortens the test.
- It needs `blackhole` running (started in `main`).

### api_test.py: block 3, a bank format with Dr/Cr column (lines 147–156)

**Purpose:** `# a bank file with an odd layout is refused until the user defines its format, then it reads correctly`

**Flow:**
```
  save format (column names, month-first dates) ──► "saved"
  send sample ──► rows to map
  import without format ──► error pointing to B4
  import with preset name ──► 3 rows, Dr/Cr and dates right, balance carries
```

**Code (verbatim, lines 147–156 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `fmt = {...}` — a dict naming which column holds what: `"amount": "Amt"`, `"drcr": "Type"`, and `"date_order": "mdy"` (month first: `04/10/2026` is 10 April 2026).
2. `check(call("/api/presets", fmt).get("saved") == "Test Co-op Bank", ...)` — the call result is used straight inside the check; `.get` gives the saved name.
3. `csv = b"Co-op bank statement\nTxn Dt,..."` — a byte string with `\n` for new lines. The first line is a title, so the app must find the header row itself.
4. `smp = call("/api/presets/sample?name=coop.csv", raw_body=csv)` — uploads the file only to preview rows.
5. `auto = imp("coop.csv", csv, kind="bank", account="Co-op CA 77")` — no `preset`; the program must refuse. `"error" in auto` is true for a dict with an `error` key.
6. `ic = imp(..., preset="Test Co-op Bank")` — extra named argument goes through `**q` into the web address.
7. `any("Test Co-op Bank" in n for n in ic.get("notes", []))` — the app writes notes about what it did; the check looks for the format name and the word `carries` (balance continuity).

**To change it safely:**
- A new bank layout test is a copy of this block with new column names. Keep one row per date so balances stay in order.
- The Rust side reads the preset fields `name, date, narr, reference, amount, drcr, balance, date_order`.

### api_test.py: block 4, a split proposal from three equal splits (lines 157–172)

**Purpose:** `# splitting one payment between two cost centres three times makes the app propose a split rule`

**Flow:**
```
  bad split (parts ≠ total) ──► refused "difference"
  split each of 3 rows 60/40 ──► on the third: "proposed": 1
  L2 lists the proposal with support 3
  post one split row ──► Tally log has one cost-centre allocation per part
  R4 report shows real ledgers, not "(Split)"
```

**Code (verbatim, lines 157–172 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `coop = call("/api/bank?account=" + urllib.parse.quote("Co-op CA 77"))["rows"]` — fetch the rows of one account; `["rows"]` takes the list. `quote` makes the name safe in an address.
2. `coop.sort(key=lambda r: r["id"])` — sorts in place by id, so `coop[0]` is the first imported row.
3. `bad = call("/api/bank/split", {...})` — two lines of 30,000 and 19,999 against a 50,000 payment. The app must say there is a `difference`.
4. `for r in coop:` — repeats for each of the three rows. `a = r["debit"]` is the amount in paise (hundredths of a rupee). `f"{a*0.6/100:.2f}"` is 60% in rupees with two decimals; the other part is the rest, so the total is exact.
5. `sp` is overwritten each time; after the loop it is the answer of the third call. `sp.get("lines") == 2 and sp.get("proposed") == 1` — two lines made, one proposal raised.
6. `sr = call("/api/split_rules")` and `any(x["status"] == "open" and x["support"] == 3 for x in sr)` — the proposal waits for a person with support 3.
7. `log = open(...).read()` then `"<COSTCENTREALLOCATIONS.LIST><NAME>Spinning</NAME>" in log` — the split voucher sent to the stand-in carries a cost-centre tag. The long literal is the exact XML the check expects.
8. `r4 = sheets("R4")` and `json.dumps(r4)` — turns the report into text so a plain `in` test can look for a name anywhere in it. `"(Split)" not in ...` proves the placeholder does not leak into a report.

**To change it safely:**
- The XML tag text must match what the Rust voucher builder writes character for character.
- Money in the API is in paise (integers); only the split request takes rupee strings.

### api_test.py: block 5, the AI worker with masked prompts (lines 178–196)

**Purpose:** `# the AI may only see masked text, may only suggest allowed ledgers, and a person must confirm`

**Flow:**
```
  settings: cloud AI → stand-in ──► run without key ──► error "No API key"
  store key ──► key in secret store, absent from workspace file
  run suggest ──► outcomes: no "unmasked", no "error"; answers suggested or rejected
  AI row cannot post (blocked) ──► person confirms ──► confirmed = 1
  AI log has one entry per call
```

**Code (verbatim, lines 178–196 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. The `ai_endpoint` setting is the stand-in's address, so no real AI company is called.
2. `"No API key" in e.get("error", "")` — the program must refuse before sending anything.
3. `call("/api/ai/key", {"key": "sk-test"})` — stores a fake key. `call("/api/secrets").get("ai_key") is True` — `is True` tests the exact value `True`, not just "something".
4. `ws = [f for f in os.listdir(os.path.join(data, "clients")) if f.endswith(".vfw")][0]` — lists the folder and takes the first workspace file name.
5. `b"sk-test" not in open(..., "rb").read()` — reads the file as bytes and proves the key is not inside. The `b` prefix is needed because the file content is bytes.
6. `outs = [x["outcome"] for x in ai.get("results", [])]` — one outcome text per AI call. `fakeservices.py` answers with status 400 if the prompt still holds a GSTIN, phone or account number; the program then records an `error` outcome.
7. `check(outs and not any("unmasked" in o or o.startswith("error") for o in outs), ...)` — `outs and ...` is false if the list is empty (nothing was tried). `startswith` tests the first letters of the text.
8. The stand-in suggests "Office Party Fund" for unknown text, which is not an allowed ledger. So some outcomes must start with `rejected` (line 189).
9. `if airows:` — runs the next lines only if an AI-labelled row exists. The post must be `blocked` until `/api/bank/confirm` is called.
10. `len(call("/api/ai/log")) == len(outs)` — the log is a list; equal lengths mean every call was logged.

**To change it safely:**
- The regular expression `UNMASKED` in `fakeservices.py` (line 9) is the test's definition of "unmasked". Extend it when the program starts to mask more kinds of data.
- Outcome words (`suggested`, `rejected`, `error`, `unmasked`) come from the Rust AI worker.

### api_test.py: block 6, Zoho Books journals through the API (lines 198–206)

**Purpose:** `# sign in to the stand-in Zoho, post bank rows as journals, and count them on the Zoho side`

**Flow:**
```
  set Zoho org + test base URLs ──► store secrets ──► /api/zoho/test: 15 accounts
  pick up to 4 clean bank rows ──► POST target "zoho"
  GET /journals straight from the stand-in ──► count equals "posted"
```

**Code (verbatim, lines 198–206 of prototype/tests/api_test.py):**

```python
    # ---------- Zoho Books API (contract test against the stand-in)
    call("/api/settings", {"zoho_org": "6000001", "zoho_client_id": "cid", "zoho_api_base": f"http://127.0.0.1:{SVC}/books/v3", "zoho_accounts_base": f"http://127.0.0.1:{SVC}"})
    call("/api/zoho/secrets", {"client_secret": "cs-test", "refresh_token": "rt-test"})
    zt = call("/api/zoho/test", {})
    check(zt.get("accounts") == 15, "Zoho sign-in and chart of accounts", zt)
    zids = [r["id"] for r in call("/api/bank?account=" + urllib.parse.quote(acct))["rows"] if r["ledger"] not in ("Suspense",) and r["status"] in ("imported",) and r["account"] == acct and not (r["basis"] or "").startswith(("AI", "Similar"))][:4]
    zp = call("/api/post", {"table": "bank", "ids": zids, "target": "zoho"})
    js = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{SVC}/journals").read())
    check(zp.get("summary", {}).get("posted", 0) == len(js) and len(js) >= 1, "journals created in Zoho Books through the API", (zp.get("summary"), len(js)))
```

**How it works, part by part:**
1. `zoho_api_base` and `zoho_accounts_base` point to the stand-in, so the OAuth sign-in and the API both go to `127.0.0.1`.
2. `call("/api/zoho/secrets", {"client_secret": "cs-test", "refresh_token": "rt-test"})` — these exact values are what `fakeservices.py` line 35 accepts.
3. `zt.get("accounts") == 15` — the stand-in holds 13 plus 2 accounts (lines 6–7 of `fakeservices.py`).
4. `zids = [... for r in ... if r["ledger"] not in ("Suspense",) and r["status"] in ("imported",) and r["account"] == acct and not (r["basis"] or "").startswith(("AI", "Similar"))][:4]` — picks up to four rows that have a real ledger. `(r["basis"] or "")` turns `None` into an empty string before `startswith`. `startswith` accepts a tuple of options.
5. `js = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{SVC}/journals").read())` — the test asks the stand-in directly, not the program. This is the independent proof: the other side holds the data.
6. `check(zp...["posted"] == len(js) and len(js) >= 1, ...)` — the app's claim equals the stand-in's count, and it is not zero.

**To change it safely:**
- `/journals` and `/contacts` on `fakeservices.py` exist only for the test; the real Zoho has no such address.
- A change to the Zoho request body needs a matching change in the stand-in's checks (account id present, debits equal credits).

### api_test.py: block 7, encryption, recovery key and a moved workspace (lines 267–284)

**Purpose:** `# prove workspace and backup files are encrypted, and that the recovery key can open one on another PC`

**Flow:**
```
  read first 16 bytes of the .vfw file ──► not "SQLite format 3" ──► encrypted
  open with plain sqlite3 ──► DatabaseError ──► cannot read
  .dbkey file == recovery key shown by the app
  backup file also encrypted
  bring workspace: wrong key ──► error;  right key ──► file accepted
```

**Code (verbatim, lines 267–284 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `open(wsp, "rb").read(16) != b"SQLite format 3\x00"` — a normal SQLite file starts with these 16 bytes. An encrypted one does not. `"rb"` opens for reading bytes; `read(16)` reads 16.
2. `try: sqlite3.connect(wsp).execute("SELECT count(*) FROM audit").fetchone(); plain_read = True` / `except sqlite3.DatabaseError: plain_read = False` — try to read a table the normal way. An encrypted file raises `DatabaseError`, so `plain_read` stays false. `.fetchone()` returns the first result row.
3. `key = open(os.path.join(data, ".dbkey")).read().strip()` — in this test run the key is in the file `.dbkey` in the data folder (the build-status page says the Windows build keeps it in Credential Manager). `.strip()` removes spaces and line ends.
4. `rk = call("/api/key/recovery", {"confirm": "SHOW"})` — the app asks you to confirm by sending the word SHOW. `rk.get("key", "").replace("-", "").lower() == key` — the shown key has dashes in groups; removing them and lowering the case must give the same text as the file.
5. `raw = open(os.path.join(bk_dir := call("/api/backups")["folder"], bk), "rb").read()` — the walrus `:=` stores the folder in `bk_dir` while building the path. Then `raw[:16] != b"SQLite format 3\x00"` proves backups are encrypted.
6. `call("/api/workspace/bring?name=moved.vfw&key=" + "0" * 64, raw_body=raw)` — `"0" * 64` repeats the text 64 times: a wrong key. Refused with `error`. The right key `rk["key"]` is accepted and the file name comes back as `moved.vfw`.

**To change it safely:**
- `ws` (line 184) and `acct` come from earlier blocks; this block fails if those blocks changed.
- Never print real keys in test output; this block compares them but does not print.

### api_test.py: block 8, portal_checks: the data route and the office switch (lines 299–343)

**Purpose:** `# the automated GST-portal session is off by default and needs written permission, a captcha answer, and leaves no password trail`

**Flow:**
```
  default route manual, switch off ──► automated route refused
  switch on without terms / reference ──► refused (two checks)
  API date > 30 days ──► refused;  portal start on manual route ──► refused
  switch on with terms + reference ──► route "browser" ──► write recipe file
  start session ──► poll state every 0.5 s ──► waiting_captcha ──► answer ──► done
  collect download ──► imported as GSTR-2B, source "portal_auto"
  switch off ──► reference kept, session refused again
```

**Code (verbatim, lines 299–343 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. The first checks are all refusals: `"off for this office" in x.get("error", "")`. Each proves a rule by trying to break it. The messages are matched by a key phrase, so a reworded message in Rust fails the test.
2. `x = call("/api/route/office", {"on": True, "ack": True, "reference": "short"})` — `ack` is the terms tick box; `"short"` is too short to be a permission reference.
3. `x["office"]["on_by"]` — chained dict access: the answer holds an `office` dict, and inside it who switched it on.
4. `json.dump({...}, open(os.path.join(data, "portal_recipe.json"), "w"))` — writes a settings file (dump writes to a file; `dumps` makes text). It tells the program to use the stand-in portal at `PORTAL` with no pause between steps.
5. `st, answered, t0 = {}, False, time.time()` — three names set at once. `while time.time() - t0 < 150:` loops for at most 150 seconds.
6. Inside the loop: read `/api/portal/session`; if `st["state"] == "waiting_captcha" and not answered`, check the picture exists (`len(st.get("captcha", "")) > 100` means a long base64 text) and send the answer `7Q4K2` that `fakeportal.py` shows in its image. `break` leaves the loop when the state is `done`, `failed`, `blocked` or `stopped`. `time.sleep(0.5)` avoids a busy loop.
7. `r9 = json.dumps(sheets("R9")); check("portal.session" in r9 and "not-a-real-password" not in r9, ...)` — the audit report shows the event but never the password.
8. `got = [i for i in c.get("imported", []) if i.get("result", {}).get("batch")]` — keeps imports that produced a batch. Then one item with `kind == "gstr2b"`.
9. `any(s["via"] == "portal_auto" for s in r.get("sources", [])) and not r.get("waiting")` — the import batch records where the file came from.

**To change it safely:**
- The captcha value `7Q4K2` must equal the text in `fakeportal.py` line 11 (the SVG).
- The 150-second limit covers a headless browser start; raise it on a slow PC.

### api_test.py: block 9, a rate-wise ledger map (lines 362–383)

**Purpose:** `# a register with two rates on one invoice becomes one voucher line per rate, with rate-wise tax ledgers`

**Flow:**
```
  CSV register (5 lines, rates 18 / 5+18 / 12 inter / 0) ──► import ──► 4 documents
  GET map ──► every (rate, supply) pair found
  suggestion for 18%: Sales Local 18%, Output CGST 9%, Output SGST 9%
  save map ──► apply to open documents (4)
  check one two-rate invoice ──► legs per rate; debits − credits = 0
```

**Code (verbatim, lines 362–383 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `reg = ("...\n" "...\n" ...).encode()` — several string literals inside brackets, placed next to each other, join into one string. `.encode()` turns the whole text into bytes. The invoice `TRM/02` appears twice (rates 5 and 18), so the app must merge the two lines into one document.
2. `docs = call("/api/docs?kind=sales")` and `len(docs) == 4 and any("+" in (d.get("rate") or "") for d in docs)` — 5 lines but 4 documents, and one document's rate text is like `5+18`.
3. `keys = {(r["rate"], r["supply"]) for r in m.get("rows", [])}` — a set of pairs (rate, `Intra` or `Inter`). The `<=` test proves all four expected pairs exist.
4. `s18 = next((r["suggest"] for r in m.get("rows", []) if r["rate"] == "18"), {})` — the first row whose rate is 18; `{}` is the default if none. The checks read `ledger`, `led_cgst`, `led_sgst` from it.
5. `sv = call("/api/map/save", {"kind": "sales", "rows": [r["suggest"] for r in m["rows"]]})` — saves all suggestions as the map. `ap` applies it. `sv.get("saved") == len(m["rows"]) and ap.get("mapped") == 4`.
6. `two = next(d for d in ... if "+" in (d.get("rate") or ""))` — finds the two-rate invoice.
7. `led = {l["ledger"]: l["dr"] for l in ck.get("legs", [])}` — a dict comprehension: ledger name to debit amount (negative means credit).
8. `{...} <= set(led)` — the five named ledgers are all present. `sum(led.values()) == 0` — debits equal credits. `led.get("Sales Local 5%") == -4000000` — a credit of 40,000.00 rupees written in paise.

**To change it safely:**
- The ledger names (`Sales Local 18%`, `Output CGST 9%`) are generated by the Rust suggestion code. Rename them there and here together.
- Amounts are integers in paise; a check on a rupee figure multiplies by 100.

### api_test.py: block 10, masters before entries and the XML fallback (lines 394–416)

**Purpose:** `# a ledger with no group blocks its voucher; when Tally is down, an XML file is written with the masters first`

**Flow:**
```
  purchase with ledger "Zqx Qwv 77" (unknown group) ──► post ──► blocked, message names ledger
  person sets group ──► wrong group refused
  post again ──► posted; master basis "group set in C3"
  Tally port 19998 (nothing there) ──► post ──► exported to .xml, tally_down
  download file ──► LEDGER before VOUCHER;  path ../ refused
```

**Code (verbatim, lines 394–416 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `pur = ("..." "...").encode()` — a purchase register in CSV with a `Ledger` column. The first row uses an odd name the app cannot classify.
2. `pd = {d["party"]: d["id"] for d in call("/api/docs?kind=purchase")}` — dict comprehension from party name to document id. Later lines use `pd["Annur Yarn Agency"]`.
3. `"No group known for ledger 'Zqx Qwv 77'" in b1["results"][0]["message"]` — the message names the ledger. `b1["results"][0]` is the first result of the post.
4. `call("/api/masters/group", {...})` — the person sets the Tally group. The next call with `"Not A Group"` must return an `error`, because the app does not know that group name.
5. `mz = {x["name"]: x for x in b2.get("masters", [])}` — masters keyed by name. `mz.get("Zqx Qwv 77", {}).get("basis") == "group set in C3"` — the app says where the group came from.
6. `call("/api/settings", {"tally_port": "19998"})` — a port where nothing listens; the connection is refused. Then the port is put back at once with `str(TALLY)`.
7. `x.get("summary", {}).get("exported") == 1 and x.get("tally_down") and (x.get("file") or "").endswith(".xml")` — one voucher exported, the fallback flag is set, and the file name ends `.xml`. `(x.get("file") or "")` guards against `None`.
8. `fb = call(f"/api/outbox/file?name={urllib.parse.quote(...)}", get_bytes=True)` — downloads the file as bytes; `.decode("utf-8", "replace")` makes text and replaces bad bytes by `?` marks.
9. `0 <= txt.find('<LEDGER NAME="Purchase Local 18%"') < txt.find("<VOUCHER")` — a chained comparison. `find` gives the position or -1. It is true when the ledger is found and sits before the voucher: masters first.
10. `call("/api/outbox/file?name=..%2Fsecrets.xml")` — `%2F` is `/`. The path `../secrets.xml` tries to leave the outbox folder. The result must be an `error`.

**To change it safely:**
- Changing the order of XML in Rust (masters then vouchers) breaks line 415 on purpose.
- Any new download endpoint should get a path-escape check like line 416.

### api_test.py: block 11, global and client rules (lines 422–446)

**Purpose:** `# a firm-wide rule helps only when a client turns it on; a client's own rule always wins`

**Flow:**
```
  bank file with EPFO and TANGEDCO lines ──► import
  save global rule EPFO ──► not applied (client has global rules off)
  turn on ──► reclassify ──► row basis "Global G<id>", hits = 1
  switch this rule off for this client ──► Unmatched again
  client rule EPFO ──► wins over the global rule (basis starts "Rule")
  share (client → global) finds existing; adopt (global → client) copies
  firm store file encrypted; its changes appear in the client's audit trail
```

**Code (verbatim, lines 422–446 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `rowsb = lambda: {r["narr"]: r for r in call("/api/bank")["rows"]}` — a lambda is a small function with no `def`. This one fetches the bank rows afresh and returns a dict from narration to row. Using a function (not a stored dict) means every use sees the current data.
2. `g = call("/api/global/rule/save", {...}); gid = g.get("id")` — saves a rule with pattern `EPFO`, ledger `PF Payable`, direction `Dr`; keeps its id.
3. `check(gid and rowsb()["EPFO CHALLAN 4471 APR"]["basis"] == "Unmatched", ...)` — `gid and ...` stops the check early when no id came back.
4. `call("/api/settings", {"global_rules": "on"}); call("/api/bank/reclassify", {})` — two calls on one line. The reclassify run now applies the global rule.
5. `ep["basis"] == f"Global G{gid}"` — the basis text names the rule. `gl["rules"][0].get("hits") == 1` — a hit counter.
6. `call("/api/global/rule/client", {"id": gid, "off": True})` and then `False` — per-client opt-out. `off_b` keeps the result of the "off" state before it is turned back on.
7. `call("/api/rule/save", {..., "priority": 100})` — a client rule for the same pattern. The row now has `Staff PF Contribution` and a basis starting `Rule`: client rules rank above global ones.
8. `rid = next(r_["id"] for r_ in call("/api/rules")["rules"] if r_["pattern"] == "EPFO")` — the trailing `_` in `r_` avoids reusing the name `r`, which holds data in the same function.
9. `sh = call("/api/global/share", {"id": rid}); ad = call("/api/global/adopt", {"id": gid})` — share sends a client rule to the firm store; adopt copies a firm rule into the client. `sh.get("created") is False` — it found the same rule already there.
10. `head16 = open(os.path.join(data, "firm.vfdb"), "rb").read(16)` — the firm store `firm.vfdb` is encrypted too; and `"firm.rule" in json.dumps(sheets("R9"))` — the change is in the client's audit trail.

**To change it safely:**
- This block is the proof of rule order: client rules and memory first, then global. Keep the "client wins" check when you change ranking.
- `data` here is the folder passed to `run_v5`, the firm store sits at its root.

### api_test.py: block 12, a client's reply becomes a ledger suggestion (lines 485–502)

**Purpose:** `# a rule gets an automatic code, a clean statement becomes a bank profile, and a client's reply suggests a ledger`

**Flow:**
```
  save rule ──► code like "U0001" (5 characters), every rule has a code
  import a new bank file ──► profile KARUR_BKST_V1 saved ──► note "Recognised as statement profile"
  add query on a row ──► mark answered with the client's words
  read suggestion list ──► apply first suggestion ──► row ledger set, basis "User", query closed
```

**Code (verbatim, lines 486–503 of prototype/tests/api_test.py):**

```python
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
```

**How it works, part by part:**
1. `str(rs.get("code", "")).startswith("U") and len(rs["code"]) == 5` — the code is `U` plus four digits. `str(...)` guards against a missing code (`None`).
2. `all(r_.get("code") for r_ in call("/api/rules")["rules"])` — `all` is true only if every rule has a non-empty code.
3. `prof = [p_["name"] for p_ in call("/api/bank/profiles")]` — names of saved statement profiles. `"KARUR_BKST_V1" in prof` — the bank name is read from the heading lines and the profile name is built from it.
4. `acc2 = "/api/bank?account=" + urllib.parse.quote("Karur Bank CA 9911")` — a reusable address; the same text is then passed to `call(acc2)` three times.
5. `sel = next(r_ for r_ in call(acc2)["rows"] if "SELVAM" in r_["narr"])` — finds the row to ask the client about.
6. `call("/api/query/add", {...})` — adds a question to the client query register; `q = [...][-1]` takes the last matching query (`[-1]` is the last item).
7. `call("/api/query/set", {"id": q["id"], "status": "answered", "reply": "Electricity bill of the factory paid through our supervisor"})` — the client's reply.
8. `sug = json.loads(q.get("suggest") or "[]")` — the suggestion is stored as JSON text. `or "[]"` replaces an empty value with an empty list in text form, so `loads` never gets `None`.
9. `call("/api/query/apply", {"id": q["id"], "ledger": sug[0]["name"] if sug else "Electricity Charges"})` — apply the first suggestion; the fallback keeps the test going even if no suggestion came.
10. The final `check` demands four things at once: the suggestion is `Electricity Charges`, one row updated, the row's `basis` is `User` (a person decided), and the query is `closed`.

**To change it safely:**
- Rule codes and profile names are visible to users; changing their format breaks lines 486 and 490.
- The word "electricity" in the reply is what drives the suggestion; change the reply text and the check will change too.

### api_test.py: the remaining blocks

The other blocks follow the same moulds as the twelve above: call, read a field, `check`. Where to look for each mould: plain refusal checks use `"error" in x` or `"phrase" in x.get("error", "")` (lines 154, 235, 251, 257, 282, 304–312, 342, 416, 520). Count checks compare a number (`== 2`, `>= 1`). File checks open a path under `data` or `WORK`. Stand-in-side checks read the stand-in's own address (lines 205, 475–476).

## prototype/tests/faketally.py

**What it does:** A small HTTP server that behaves like TallyPrime's XML port, enough for the tests. It keeps the vouchers it "creates" in a Python list, answers collection requests for companies, ledgers and vouchers, accepts ledger (master) creation, and rejects one party on purpose. It writes every request to `tally_log.txt`, which the tests read.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| docstring | 1–4 | Usage and the `FAKETALLY_LOSE` switch |
| `mode`, `LOSE`, `BOOK`, `LEDGERS` | 5–9 | Settings and the in-memory state (vouchers and ledger names) |
| `tag(s, t)` | 11–13 | Return the text inside the first `<t>...</t>` of an XML string |
| `class H` / `do_POST` | 15–44 | Handle one request: read, log, choose an answer, send it in UTF-16 |
| `H.log_message` | 45 | Silence the server's own console log |
| server start | 47 | Listen on the port from the command line |

### faketally.py: state and the tag helper (lines 1–13)

**Purpose:** `# keep vouchers and ledger names in memory, and pull one XML tag's text with a pattern`

**Flow:**
```
  python3 faketally.py 19000 ok
        │
        ▼
  mode = "ok"; LOSE from environment; BOOK = []; LEDGERS = [21 names]
        │
  tag(xml, "DATE") ──► regular expression ──► text inside <DATE ...>...</DATE> or ""
```

**Code (verbatim, lines 1–13 of prototype/tests/faketally.py):**

```python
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
```

**How it works, part by part:**
1. `import http.server, os, re, sys` — the web-server module, operating-system helpers, regular expressions, command-line access.
2. `mode = sys.argv[2] if len(sys.argv) > 2 else "ok"` — the second command-line word, default `ok`. In this file only `ok` makes the Sewell Knits rejection happen (line 35). Any other word, such as `reject`, turns it off, which is the opposite of what the name suggests.
3. `LOSE = os.environ.get("FAKETALLY_LOSE", "")` — reads an environment variable. When set, vouchers containing that text are answered "created" but not stored. That is how a test can create a voucher that read-back will not find.
4. `BOOK = []` — the vouchers, as XML text. `LEDGERS = [...]` — the starting ledger names; the demo party names and the bank are in it.
5. `def tag(s, t):` and `m = re.search(r"<%s\b[^>]*>(.*?)</%s>" % (t, t), s, re.S)` — `%s` is filled with the tag name. `\b` is a word boundary, `[^>]*` allows attributes, `(.*?)` captures the text, `re.S` lets `.` match line breaks.
6. `return m.group(1) if m else ""` — group 1 is the captured text; no match gives an empty string.

**To change it safely:**
- Add a ledger name here when a new demo party must exist in "Tally".
- The state lives only while the process runs; each test run starts clean.

### faketally.py: do_POST, read and route (lines 15–29)

**Purpose:** `# read the request in either text encoding, write it to a log, and answer lists of companies, ledgers and vouchers`

**Flow:**
```
  POST body ──► starts with FF FE? ──yes──► decode UTF-16   (else UTF-8)
       │
       ├─► last_enc.txt  = "utf16" or "utf8"
       └─► tally_log.txt += request
       │
  contains "VFCompanies"? ──► company list
  contains "VFLedgers"?   ──► all ledger names
  contains "VFVouchers"?  ──► stored vouchers whose DATE is between SVFROMDATE and SVTODATE
```

**Code (verbatim, lines 15–29 of prototype/tests/faketally.py):**

```python
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        n = int(self.headers.get("Content-Length", 0)); raw = self.rfile.read(n)
        utf16 = raw[:2] == b"\xff\xfe"
        b = raw[2:].decode("utf-16-le") if utf16 else raw.decode()
        open("last_enc.txt", "w").write("utf16" if utf16 else "utf8")
        open("tally_log.txt", "a").write(b + "\n----\n")
        if "VFCompanies" in b:
            out = '<ENVELOPE><COLLECTION><COMPANY NAME="Mannar and Company"><NAME>Mannar and Company</NAME></COMPANY></COLLECTION></ENVELOPE>'
        elif "VFLedgers" in b:
            out = "<ENVELOPE><COLLECTION>" + "".join('<LEDGER NAME="%s"><PARENT>Primary</PARENT></LEDGER>' % x.replace("&", "&amp;") for x in LEDGERS) + "</COLLECTION></ENVELOPE>"
        elif "VFVouchers" in b:
            f, t = tag(b, "SVFROMDATE"), tag(b, "SVTODATE")
            keep = [v for v in BOOK if f <= tag(v, "DATE") <= t]
            out = "<ENVELOPE><BODY><DATA><COLLECTION>" + "".join(keep) + "</COLLECTION></DATA></BODY></ENVELOPE>"
```

**How it works, part by part:**
1. `def do_POST(self):` — the server calls this method for each POST. `self` is the handler for this one request.
2. `n = int(self.headers.get("Content-Length", 0)); raw = self.rfile.read(n)` — the header says how many bytes follow; `rfile.read(n)` reads exactly that many.
3. `utf16 = raw[:2] == b"\xff\xfe"` — the first two bytes `FF FE` are the byte order mark that marks UTF-16 text. TallyPrime accepts both encodings; the app has a UTF-16 option.
4. `b = raw[2:].decode("utf-16-le") if utf16 else raw.decode()` — skip the two marker bytes and decode, or decode plain UTF-8.
5. `open("last_enc.txt", "w").write(...)` and `open("tally_log.txt", "a").write(b + "\n----\n")` — `"w"` overwrites, `"a"` appends. The path is relative, so the files land in the folder where this process was started (`cwd=work` in `api_test.py`).
6. `if "VFCompanies" in b:` — the app names its own requests (`VFCompanies`, `VFLedgers`, `VFVouchers`). The stand-in recognises the name, not the whole XML.
7. The ledgers answer joins one `<LEDGER NAME="...">` per name; `x.replace("&", "&amp;")` makes the ampersand valid XML (for "Power & Fuel").
8. `f, t = tag(b, "SVFROMDATE"), tag(b, "SVTODATE")` — the date range asked for. `keep = [v for v in BOOK if f <= tag(v, "DATE") <= t]` — dates are `YYYYMMDD` text, so comparing text compares dates correctly.

**To change it safely:**
- Real Tally returns far more fields. If the app starts to read a new field, add it to the stand-in's answer first and then write the test.
- `faketally.py` has no lock; the threading server handles requests one thread each, which is fine for the sequential test.

### faketally.py: do_POST, masters, rejection, vouchers and the reply (lines 30–47)

**Purpose:** `# create ledgers, reject one party, store vouchers, and send the answer in UTF-16`

**Flow:**
```
  contains "<LEDGER NAME="? ──► add names to LEDGERS ──► CREATED = number of ledgers
  contains "Sewell Knits" and mode ok? ──► ERRORS 1 + "Voucher date is before the Books Beginning date!"
  else: each <VOUCHER> ──► BOOK (unless it contains LOSE) ──► CREATED 1
        │
        ▼
  answer text ──► UTF-16 bytes ──► status 200, headers, BOM + bytes
```

**Code (verbatim, lines 30–47 of prototype/tests/faketally.py):**

```python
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
```

**How it works, part by part:**
1. `k = len(re.findall(r"<LEDGER NAME=", b))` — counts the ledgers in the request; `findall` returns a list of all matches.
2. `for name in re.findall(r'<LEDGER NAME="([^"]+)"', b):` — takes the text between the quotes of each ledger tag. `LEDGERS.append(name.replace("&amp;", "&"))` turns the XML ampersand back into `&` so the name matches later.
3. `elif "Sewell Knits" in b and mode == "ok":` — this branch comes after the masters branch, so a masters file that names the party is accepted. A voucher naming it gets the error text "Voucher date is before the Books Beginning date!", a message TallyPrime really gives.
4. `for v in re.findall(r"<VOUCHER\b.*?</VOUCHER>", b, re.S):` — finds each voucher, even across many lines (`re.S`). `if not (LOSE and LOSE in v): BOOK.append(v)` — store it unless it holds the "lose" text.
5. The `out = "<RESPONSE>...` strings copy Tally's reply shape: `CREATED`, `ALTERED`, `ERRORS`. The app reads these counts.
6. `d = out.encode("utf-16-le")` — turns the text into bytes. Then `send_response(200)`, `send_header("Content-Type", "text/xml; charset=utf-16")` and `Content-Length` (`len(d) + 2` counts the two marker bytes). `end_headers()` finishes the header block; `self.wfile.write(b"\xff\xfe" + d)` sends the marker and the body.
7. `def log_message(self, *a): pass` — replaces the default logging with nothing, so the test output stays clean.
8. `http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()` — starts the server on the port given as the first argument and never returns. `api_test.py` ends it with `terminate()`.

**To change it safely:**
- A new error case: add an `elif` before the final `else`, with a marker word from the voucher and the real Tally error text.
- Tests that count ledgers (`ix.get("n") == 2`) depend on the `LEDGERS` list not being changed in the same run.

## prototype/tests/fakeservices.py

**What it does:** One server for the AI provider and for Zoho Books. It speaks two AI styles (Anthropic Messages and OpenAI-compatible chat), the Zoho OAuth token call, the chart of accounts, contacts and journals. It **refuses any AI prompt that still holds a GSTIN, phone number or account number**, so the test proves masking runs first. Two extra GET addresses (`/contacts`, `/journals`) let the test look at what the stand-in received.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| docstring | 1–3 | What is imitated; the masking rule |
| `JOURNALS`, `ACCOUNTS`, `CONTACTS` | 5–8 | In-memory Zoho state; 15 starting accounts |
| `UNMASKED` | 9 | Pattern for a GSTIN, a mobile number or a long account number |
| `H.send` | 12–13 | Send a JSON reply with a status code |
| `H.answer` | 14–22 | Decide the AI's answer from the narration; `None` if the prompt is unmasked |
| `H.do_POST` | 23–56 | Routes: AI (two styles), OAuth token, create account, create contact, create journal |
| `H.do_GET` | 57–68 | Routes: chart of accounts, contacts search, test-only dumps |
| `H.log_message` | 69 | Silence the log |
| server start | 71 | Listen on the port given |

### fakeservices.py: state, send and answer (lines 1–22)

**Purpose:** `# hold Zoho data in memory, find unmasked identifiers, and invent a ledger answer from the narration`

**Flow:**
```
  prompt text ──► UNMASKED pattern found? ──yes──► None ──► caller sends HTTP 400
        │no
        ▼
  take text after the last "Narration:"
        │
  has ELECTRIC / TNEB? ──► Electricity Charges (0.91)
  has RENT?            ──► Rent (0.8)
  else                 ──► "Office Party Fund" (not an allowed ledger)
```

**Code (verbatim, lines 1–23 of prototype/tests/fakeservices.py):**

```python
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
```

> Beta 1.5: `AI_CALLS` counts every AI request, for the budget test.

**How it works, part by part:**
1. `ACCOUNTS = [[a, "expense"] for a in [...]]` — a list of `[name, type]` pairs built by a comprehension; all start as `expense`. Line 7 uses `+=` to add two typed accounts for receivables and payables.
2. `UNMASKED = re.compile(r"...|...|...")` — a pattern with three alternatives joined by `|`: a GSTIN (`\d{2}[A-Z]{5}\d{4}[A-Z][1-9A-Z]Z[0-9A-Z]`), a ten-digit mobile starting 6 to 9, or a run of 11 to 18 digits (an account number). `\b` marks word edges; `compile` prepares it for reuse.
3. `def send(self, code, obj):` — `d = json.dumps(obj).encode()` makes bytes, then the status, two headers, `end_headers()` and the body. Several statements share one line, separated by `;`.
4. `narr = prompt.split("Narration:")[-1]` — splits the prompt at each `Narration:` and takes the last piece.
5. `if UNMASKED.search(prompt): return None` — `search` looks for a match anywhere. A function that returns nothing explicitly returns `None`; here `None` is the signal "reject".
6. The three `if`/`return` lines build a small dict. The third is deliberate: "Office Party Fund" is not on any allowed list, to test that the app rejects it.

**To change it safely:**
- To test a new masking rule, tighten `UNMASKED` first and watch the test fail, then fix the Rust masking.
- The returned dict keys (`ledger`, `confidence`, `reason`) are what the app's AI worker parses.

### fakeservices.py: do_POST, AI and OAuth (lines 23–36)

**Purpose:** `# answer the two AI request styles and the Zoho sign-in`

**Flow:**
```
  POST /v1/messages ──► no x-api-key? 401 ──► answer() ──► None? 400 : 200 {content: [text]}
  POST …/chat/completions ──► answer() ──► None? 400 : 200 {choices: [message]}
  POST /oauth/v2/token ──► form fields match rt-test / cs-test / refresh_token? ──► access_token tok-123
```

**Code (verbatim, lines 24–39 of prototype/tests/fakeservices.py):**

```python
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
```

> Beta 1.5: each AI route adds 1 to `AI_CALLS`.

**How it works, part by part:**
1. `p = urllib.parse.urlparse(self.path).path` — the address without its `?...` part.
2. `if not self.headers.get("x-api-key"): return self.send(401, {"error": "no key"})` — `return self.send(...)` ends the method and sends in one step (a common shape in this file).
3. `j = json.loads(body); a = self.answer(j["messages"][0]["content"])` — Anthropic's style: the prompt is the first message.
4. `return self.send(400, ...) if a is None else self.send(200, {...})` — a conditional expression of two calls. `{"content": [{"type": "text", "text": json.dumps(a)}]}` is Anthropic's reply shape: the answer is JSON text inside a text block.
5. `p.endswith("/chat/completions")` — OpenAI style: prompt is the last message; the reply sits in `choices[0].message.content`.
6. `f = urllib.parse.parse_qs(body)` — turns form text `a=1&b=2` into a dict of lists. That is why the checks compare with lists: `f.get("refresh_token") == ["rt-test"]`.
7. `ok = ... and ... and ...` — the token is given only if refresh token, client secret and grant type all match.

**To change it safely:**
- The reply shapes copy the real providers'. If the app starts to read another field (for example token usage), add it here first.

### fakeservices.py: do_POST, Zoho accounts, contacts and journals (lines 37–56)

**Purpose:** `# accept chart-of-accounts, contacts and journals like Zoho Books, with the same refusals`

**Flow:**
```
  POST chartofaccounts ──► name exists? 400 (11002) ──► no type? 400 ──► add ──► 201 + account_id
  POST contacts ──► GST business without gst_no? 400 ──► add ──► 201 + contact_id
  POST journals ──► wrong token? 401 ──► a line without account_id? 400 ──► debits ≠ credits? 400 ──► keep ──► 201
  anything else ──► 404
```

**Code (verbatim, lines 40–59 of prototype/tests/fakeservices.py):**

```python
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
```

**How it works, part by part:**
1. `if any(a[0].upper() == j["account_name"].upper() for a in ACCOUNTS):` — a case-insensitive name search. Real Zoho refuses duplicates, so the app must check first.
2. `ACCOUNTS.append([j["account_name"], j["account_type"]])` — new account added; the reply carries `"A%d" % (len(ACCOUNTS) - 1)` as its id (the list position).
3. `j.get("gst_treatment") == "business_gst" and not j.get("gst_no")` — a GST-registered contact needs a number.
4. `self.headers.get("Authorization") != "Zoho-oauthtoken tok-123"` — Zoho's token header form. A wrong or missing token gives 401.
5. `all(l.get("account_id") for l in j["line_items"])` — every journal line must name an account id, so the app must have created or looked up accounts first.
6. `dr = sum(l["amount"] for l in ... if l["debit_or_credit"] == "debit")` — a generator inside `sum`. `abs(dr - cr) > 0.001` allows tiny rounding differences only.
7. `self.send(404, {"error": p})` — the last line of the method catches every other address.

**To change it safely:**
- Each refusal mirrors a real Zoho rule. Add a refusal only when you know the real service has it.

### fakeservices.py: do_GET and start (lines 57–71)

**Purpose:** `# list accounts, find a contact by name, and expose contacts and journals for the test to inspect`

**Flow:**
```
  GET chartofaccounts ──► all accounts (id A<k>)
  GET contacts?contact_name=X ──► matching contacts
  GET /contacts, GET /journals ──► raw lists (test only)
  else 404
```

**Code (verbatim, lines 60–76 of prototype/tests/fakeservices.py):**

```python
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
```

> Beta 1.5: `GET /stats` gives the AI call count.

**How it works, part by part:**
1. `u = urllib.parse.urlparse(self.path)` — keeps both `u.path` and `u.query`.
2. `[{"account_id": "A%d" % k, ...} for k, a in enumerate(ACCOUNTS)]` — builds the list with ids from the position `k`. `"page_context": {"has_more_page": False}` tells the app there is no second page.
3. `urllib.parse.parse_qs(u.query).get("contact_name", [""])[0]` — the query value, first item of the list, or an empty string.
4. `if c["contact_name"] == name` at the end of the comprehension keeps only exact matches.
5. `/contacts` and `/journals` return the raw lists. The real Zoho has no such addresses; `api_test.py` uses them at lines 205 and 475–476.
6. `def log_message(self, *a): pass` and the last line start the server, as in `faketally.py`.

**To change it safely:**
- A paged reply would need `has_more_page: True` and a `page` parameter; build it only if the app starts to page.

## prototype/tests/fakeportal.py

**What it does:** Serves a few HTML pages that look just enough like the GST portal for the program's browser driver: a login page with a captcha picture, a welcome pop-up, a returns dashboard and two download pages. It is not the real portal and does not copy its look. The test uses it to run the automated session end to end with a headless browser.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| docstring | 1–3 | Purpose and usage |
| `PORT`, `SRC`, `DOC` | 7–9 | Port, source JSON file and its slightly changed copy |
| `CAPTCHA` | 10–11 | An SVG picture showing the text `7Q4K2` |
| `page(body)` | 13–14 | Wrap a body in minimal HTML and return bytes |
| `LOGIN`, `WELCOME`, `DASH`, `G2B`, `G1` | 16–30 | The five pages as constants |
| `H.log_message` | 33–34 | Silence the log |
| `H.send` | 36–43 | Send a reply with headers |
| `H.do_GET` | 45–65 | Route an address to a page or the JSON download |
| server start | 67 | Listen on the port |

### fakeportal.py: set-up, captcha and pages (lines 1–30)

**Purpose:** `# build the portal's pages as strings: login with a five-letter captcha, welcome pop-up, dashboard, and two download pages`

**Flow:**
```
  argv: PORT, path of GSTR-2B JSON
        │
        ▼
  DOC = JSON file + "_stand_in": 1      (changes its SHA-256, so it imports as a new file)
        │
  LOGIN: username + password + captcha (must be 5 letters) ──► welcome page
  WELCOME: pop-up "Remind me later" ──► DASH: pick year, quarter, month, SEARCH ──► tiles
  GSTR-2B page: button ──► /files/2b.json      GSTR-1 page: button ──► "Try after 20 minutes."
```

**Code (verbatim, lines 1–35 of prototype/tests/fakeportal.py):**

```python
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
```

> Beta 1.5: the stand-in has a captcha image, a cookie list, counters and one fictional taxpayer, ANGU MARK COMPANY.

**How it works, part by part:**
1. `PORT, SRC = int(sys.argv[1]), sys.argv[2]` — port number and the sample JSON path from the command line.
2. `DOC = json.load(open(SRC))` — `load` (no `s`) reads from a file. `DOC["_stand_in"] = 1` adds a field so the file's SHA-256 differs from the sample already imported by hand in an earlier check, and it is not seen as the same file.
3. `CAPTCHA = ('<svg ...>' '<text ...>7Q4K2</text></svg>')` — two strings side by side join into one. The test answers `7Q4K2` (`api_test.py` line 326).
4. `def page(body): return f"<!doctype html><html><body>{body}</body></html>".encode()` — wraps a body in HTML and makes bytes.
5. `LOGIN = page("""<form ...>""")` — triple quotes allow many lines. The login button's `onclick` is JavaScript: if the captcha has five characters and a username is typed, go to the welcome page; otherwise show "Enter valid Letters shown." The ids (`username`, `user_pass`, `imgCaptcha`, `captcha`) are what the program's recipe looks for.
6. `WELCOME` has a `<div id='caNumpopupV'>` with a "Remind me later" link: a pop-up that the driver must close, as the real portal shows one.
7. `DASH` has three `<select>` lists (year, quarter, month) and a `SEARCH` button that reveals two tiles, each with VIEW and DOWNLOAD buttons.
8. `G2B` has a button that moves to `/files/2b.json`. `G1` only writes "Your request is being processed. Try after 20 minutes." That is why the test expects GSTR-1 to be "left for later" (line 330).

**To change it safely:**
- Element ids and button words are the contract with the Rust recipe (`portal_recipe.json`). Change them together.
- A real portal change is never reflected here automatically; this file shows only what the test needs.

### fakeportal.py: the handler (lines 32–67)

**Purpose:** `# serve each address with its page, and the JSON as a file download`

**Flow:**
```
  GET path (without ?query)
     /services/login            ──► LOGIN
     /captcha.svg               ──► SVG picture
     /services/auth/fowelcome   ──► WELCOME
     /returns/auth/dashboard    ──► DASH
     /gstr2b, /gstr1            ──► download pages
     /files/2b.json             ──► DOC with a Content-Disposition attachment header
     /services/logout           ──► "Signed out"
     else                       ──► 404
```

**Code (verbatim, lines 37–91 of prototype/tests/fakeportal.py):**

```python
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
```

> Beta 1.5: `do_POST` answers the GSTIN search only when the cookie and the captcha (`AB12C`) are right. `GET /services/captcha` issues the cookie. `GET /stats` gives the counters.

**How it works, part by part:**
1. `class H(BaseHTTPRequestHandler):` — the same pattern as the other stand-ins, here imported by name (`from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer`).
2. `def send(self, body, ctype="text/html", extra=None):` — `extra` is an optional dict of more headers. `for k, v in (extra or {}).items():` — `extra or {}` avoids a loop over `None`.
3. `p = self.path.split("?")[0]` — the address without its query text.
4. `if / elif` chain — one branch per address. The final `else` sends `send_response(404)` and `end_headers()`.
5. `{"Content-Disposition": 'attachment; filename="returns_R2B_042026.json"'}` — makes a browser treat the answer as a downloaded file with that name.
6. `ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()` — start and run.

**To change it safely:**
- The paths (`/services/login`, `/returns/auth/dashboard`) must match `dashboard_url` in the recipe file written at `api_test.py` line 317.

## prototype/tools/sbom.py

**What it does:** Writes a software bill of materials (SBOM) in the CycloneDX 1.5 JSON format: a list of every Rust crate (library) in the program, with version, licence and who depends on whom. It reads this from `cargo metadata`, so it needs no network and no extra tool. CI runs it and keeps the file as a build artefact. The licence list helps the firm answer "what is inside this program?".

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| docstring and imports | 1–3 | Usage and the modules used |
| `meta`, `root`, `pk` | 4–6 | Run `cargo metadata`; find the root package; index packages by id |
| `ref(p)` | 7 | Package URL text such as `pkg:cargo/name@version` |
| `comp(p)` | 8–13 | One CycloneDX component for a package |
| `nodes`, `bom` | 14–19 | The whole document: header, components, dependencies |
| output | 20–22 | Write the file and print the component count |

### sbom.py: read the package graph (lines 1–7)

**Purpose:** `# ask cargo for the dependency graph and prepare lookups`

**Flow:**
```
  cargo metadata --format-version 1 --locked ──► JSON text ──► Python dict
        │
        ├── root = id of the main package (voucherflow)
        ├── pk = { package id → package details }
        └── ref(p) = "pkg:cargo/<name>@<version>"
```

**Code (verbatim, lines 1–7 of prototype/tools/sbom.py):**

```python
"""Write a CycloneDX 1.5 JSON SBOM from `cargo metadata` (no network, no extra tools).
Usage: python3 tools/sbom.py [out.json]   (run in prototype/)"""
import json, subprocess, sys, uuid, datetime
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
root = meta["resolve"]["root"]
pk = {p["id"]: p for p in meta["packages"]}
def ref(p): return f'pkg:cargo/{p["name"]}@{p["version"]}'
```

**How it works, part by part:**
1. `subprocess.check_output([...])` — runs the command and returns what it printed as bytes; it raises an error if the command fails. `--locked` makes cargo fail instead of changing `Cargo.lock`, so the SBOM matches the locked versions.
2. `json.loads(...)` — turns that output into a dict. `json.loads` accepts bytes.
3. `root = meta["resolve"]["root"]` — the id of the package being built.
4. `pk = {p["id"]: p for p in meta["packages"]}` — a dict comprehension: id to package.
5. `def ref(p): return f'pkg:cargo/{p["name"]}@{p["version"]}'` — a one-line function. The outer quotes are single, so the double quotes inside the braces are allowed.

**To change it safely:**
- Run it in `prototype/` where `Cargo.toml` lives, or cargo will not find the project.
- `ref` is used both as `bom-ref` and `purl`, so they always match.

### sbom.py: one component and the whole document (lines 8–22)

**Purpose:** `# turn each package into a CycloneDX component, add the dependency list, and write the file`

**Flow:**
```
  package ──► comp(): type, name, version, purl, licence, crates.io link
  all nodes ──► components (not the root) + dependencies {ref, dependsOn}
  bom + timestamp + uuid ──► JSON file (indent 1) ──► "file: N components"
```

**Code (verbatim, lines 8–22 of prototype/tools/sbom.py):**

```python
def comp(p):
    c = {"type": "application" if p["id"] == root else "library", "bom-ref": ref(p), "name": p["name"],
         "version": p["version"], "purl": ref(p)}
    if p.get("license"): c["licenses"] = [{"expression": p["license"]}]
    if p.get("source", "") and "crates.io" in p["source"]: c["externalReferences"] = [{"type": "distribution", "url": f'https://crates.io/crates/{p["name"]}/{p["version"]}'}]
    return c
nodes = meta["resolve"]["nodes"]
bom = {"bomFormat": "CycloneDX", "specVersion": "1.5", "serialNumber": f"urn:uuid:{uuid.uuid4()}", "version": 1,
       "metadata": {"timestamp": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "component": comp(pk[root]), "tools": {"components": [{"type": "application", "name": "tools/sbom.py"}]}},
       "components": [comp(pk[n["id"]]) for n in nodes if n["id"] != root],
       "dependencies": [{"ref": ref(pk[n["id"]]), "dependsOn": sorted({ref(pk[d]) for d in n["dependencies"]})} for n in nodes]}
out = sys.argv[1] if len(sys.argv) > 1 else "sbom.cdx.json"
open(out, "w").write(json.dumps(bom, indent=1))
print(f"{out}: {len(bom['components'])} components")
```

**How it works, part by part:**
1. `"application" if p["id"] == root else "library"` — the main program is an application; everything else is a library.
2. `if p.get("license"): c["licenses"] = [{"expression": p["license"]}]` — add the licence only when the package states one. An empty value is false in `if`.
3. `if p.get("source", "") and "crates.io" in p["source"]:` — packages from the public registry get a download link. Local packages have no source (`None`), so the test is false.
4. `"dependsOn": sorted({ref(pk[d]) for d in n["dependencies"]})` — a set comprehension removes duplicates; `sorted` makes the list the same on every run.
5. `f"urn:uuid:{uuid.uuid4()}"` — a random unique id for the document. `datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")` — the time in UTC in the CycloneDX format.
6. `out = sys.argv[1] if len(sys.argv) > 1 else "sbom.cdx.json"` — file name from the command line, with a default.
7. `open(out, "w").write(json.dumps(bom, indent=1))` — `indent=1` makes the JSON readable. The last line prints `file: N components`.

**To change it safely:**
- The check `cargo deny check licenses bans sources` in CI runs before this; this script only records, it does not judge.

## prototype/tools/gen_bank_1000.py

**What it does:** Writes `tests/data/bank_1000.csv`: a synthetic bank statement of exactly 1,000 rows with fictional parties. The random numbers are seeded, so the file is the same every time. A Rust test freezes the counts of how the classifier sorts these rows, so any change in the rules shows up as a different count.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| seeded generator `r` | 3–4 | A random number source that repeats the same sequence |
| `narrs` | 5–8 | 14 narration templates, each tagged credit (`cr`) or debit (`dr`) |
| start balance, header | 9–10 | 25 lakh rupees in paise; the CSV header line |
| loop | 11–22 | 1,000 rows: day, narration, amount, running balance |
| write | 23–24 | Save the file and print the row count |

### gen_bank_1000.py: build the rows (lines 1–24)

**Purpose:** `# produce a repeatable 1,000-row statement whose balance never goes below zero`

**Flow:**
```
  seed 20260401 ──► for k in 0..999:
        day = 1 + k×30÷1000        (spreads rows over April)
        pick a template ──► debit with low balance? use a credit template
        amount ──► update balance ──► format row text
  write file ──► print "rows 1000"
```

**Code (verbatim, lines 1–24 of prototype/tools/gen_bank_1000.py):**

```python
"""Writes tests/data/bank_1000.csv: a fixed 1,000-row synthetic bank statement (fictional parties).
Deterministic (seeded), so the classifier regression test can freeze its counts. Run from prototype/."""
import random
r = random.Random(20260401)
narrs = [("NEFT CR-KKBK0000958-TIRUPUR GARMENTS EXPORTS-HDFCN5202604{:07d}", "cr"), ("UPI/{:012d}/ramesh.elec@okicici/Electricals", "dr"),
         ("ATM CASH WDL CHENNAI {:06d}", "dr"), ("BY CASH DEPOSIT BR {:04d}", "cr"), ("BANK CHARGES GST {:04d}", "dr"), ("INT CR SB {:04d}", "cr"),
         ("TNEB ELECTRICITY BILL {:08d}", "dr"), ("EPFO CHALLAN {:08d}", "dr"), ("NEFT DR-SALARY APR BATCH {:04d}", "dr"), ("RENT FOR GODOWN {:04d}", "dr"),
         ("IMPS/{:012d}/GOKUL TEXTILES", "cr"), ("CHQ {:06d} COIMBATORE YARN TRADERS", "dr"), ("GST PAYMENT CBIC {:010d}", "dr"), ("RTGS CR-SBIN0001234-BENGALURU FABRIX-SBINR5202604{:07d}", "cr")]
bal = 2500000_00
rows = ["Date,Narration,Chq./Ref.No.,Withdrawal Amt.,Deposit Amt.,Closing Balance"]
for k in range(1000):
    day = 1 + (k * 30) // 1000
    t, d = narrs[r.randrange(len(narrs))]
    if d == "dr" and bal < 300000_00:
        t, d = narrs[0]
    amt = r.randrange(500_00, 300000_00) if d == "cr" else r.randrange(100_00, min(200000_00, bal - 1))
    if d == "dr":
        bal -= amt
    else:
        bal += amt
    a = f"{amt // 100}.{amt % 100:02d}"
    rows.append(f"{day:02d}/04/2026,{t.format(r.randrange(10**6))},,{a if d=='dr' else ''},{a if d=='cr' else ''},{bal // 100}.{bal % 100:02d}")
open("tests/data/bank_1000.csv", "w").write("\n".join(rows) + "\n")
print("rows", len(rows) - 1)
```

**How it works, part by part:**
1. `r = random.Random(20260401)` — a private random generator started from a fixed seed. The same seed gives the same numbers on every machine.
2. `narrs = [("NEFT CR-...{:07d}", "cr"), ...]` — pairs of template and direction. `{:07d}` is a hole for a number padded to seven digits; `.format(...)` fills it later.
3. `bal = 2500000_00` — Python lets you add `_` inside a number to make it readable: this is 250000000 paise (25,00,000.00 rupees).
4. `rows = ["Date,Narration,..."]` — a list of text lines, starting with the header.
5. `day = 1 + (k * 30) // 1000` — whole-number division maps 0 to 999 onto days 1 to 30.
6. `t, d = narrs[r.randrange(len(narrs))]` — pick one random template and unpack it into text `t` and direction `d`.
7. `if d == "dr" and bal < 300000_00: t, d = narrs[0]` — when the balance is low, replace the debit by the first template, which is a credit. This keeps the balance positive.
8. `amt = r.randrange(500_00, 300000_00) if d == "cr" else r.randrange(100_00, min(200000_00, bal - 1))` — credits between 500 and 3,00,000 rupees; debits up to 2,00,000 or the balance, whichever is lower.
9. `a = f"{amt // 100}.{amt % 100:02d}"` — turns paise into text like `1234.05`: whole rupees, a dot, two-digit paise.
10. `rows.append(f"{day:02d}/04/2026,{t.format(...)},,{a if d=='dr' else ''},{a if d=='cr' else ''},{bal // 100}.{bal % 100:02d}")` — the withdrawal column gets the amount for a debit, the deposit column for a credit, and the other stays empty. The third column (cheque or reference) is empty.
11. `open("tests/data/bank_1000.csv", "w").write("\n".join(rows) + "\n")` — joins the lines with line breaks and writes. The path is relative, so run it from `prototype/`.

**To change it safely:**
- Changing the seed, the templates or the order of random calls changes every row, and the frozen counts in the Rust test must be recalculated.
- Keep the fictional names; never put a client's real narrations in a repository.

## prototype/tools/gen_scan.py

**What it does:** Draws a statement as an image that looks scanned (slightly tilted and blurred), saved as a PNG and as a PDF holding the picture. The OCR check in `api_test.py` (lines 142–145) imports these two files. It needs the Pillow library (`pip install pillow`) and only has to run when you want to remake the pictures.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| imports and `out` | 2–4 | Pillow classes; output folder from the command line |
| `font`, `F` | 5–6 | Find a font file; load it at size 26, or use the built-in one |
| `rows` | 7–12 | The statement text lines (fictional) |
| image drawing | 13–17 | White canvas, text lines, small rotation, blur |
| save | 18–20 | Write PNG and PDF; print "written" |

### gen_scan.py: draw and save (lines 1–20)

**Purpose:** `# make a fake scanned statement so the OCR path can be tested`

**Flow:**
```
  find a font ──► 6 text lines ──► grey white canvas (1700 × 60+56×lines)
        │
  draw each line ──► rotate 0.4° ──► blur 0.6 ──► save PNG
        │
  convert to RGB ──► save PDF at 150 dpi ──► "written"
```

**Code (verbatim, lines 1–20 of prototype/tools/gen_scan.py):**

```python
"""Make a scanned-looking bank statement (PNG and a JPEG-in-PDF) for the OCR test. Fictional data."""
import sys, os
from PIL import Image, ImageDraw, ImageFont, ImageFilter
out = sys.argv[1] if len(sys.argv) > 1 else "tests/data"
font = next((f for f in ["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"] if os.path.exists(f)), None)
F = ImageFont.truetype(font, 26) if font else ImageFont.load_default()
rows = [("Statement of account  Mannar and Company (demo)", None),
        ("Opening Balance  2,40,000.00", None),
        ("01/04/2026  NEFT CR TIRUPUR GARMENTS  50,000.00  2,90,000.00", None),
        ("03/04/2026  UPI RENT KUMAR ESTATES  20,000.00  2,70,000.00", None),
        ("05/04/2026  ATM CASH WDL  15,000.00  2,55,000.00", None),
        ("08/04/2026  CHQ 1021 SHREE LAKSHMI COTTON  1,00,000.00  1,55,000.00", None)]
img = Image.new("L", (1700, 60 + 56 * len(rows)), 255)
d = ImageDraw.Draw(img)
for k, (t, _) in enumerate(rows):
    d.text((60, 40 + 56 * k), t, fill=20, font=F)
img = img.rotate(0.4, fillcolor=255).filter(ImageFilter.GaussianBlur(0.6))
img.save(os.path.join(out, "scan_statement.png"))
img.convert("RGB").save(os.path.join(out, "scan_statement.pdf"), "PDF", resolution=150.0)
print("written")
```

**How it works, part by part:**
1. `from PIL import Image, ImageDraw, ImageFont, ImageFilter` — Pillow is imported as `PIL`.
2. `font = next((f for f in [ ...paths... ] if os.path.exists(f)), None)` — a generator over two likely font paths; `next(..., None)` gives the first one that exists, or `None`.
3. `F = ImageFont.truetype(font, 26) if font else ImageFont.load_default()` — fall back to Pillow's plain font when none is found.
4. `rows = [("Statement of account ...", None), ...]` — each row is a pair of text and `None`; the second part is never used (`for k, (t, _) in enumerate(rows)` ignores it).
5. `img = Image.new("L", (1700, 60 + 56 * len(rows)), 255)` — `"L"` is greyscale, 255 is white.
6. `d.text((60, 40 + 56 * k), t, fill=20, font=F)` — writes each line at a lower position; `fill=20` is nearly black.
7. `img.rotate(0.4, fillcolor=255).filter(ImageFilter.GaussianBlur(0.6))` — a small tilt and a soft blur, like a real scan. Methods are chained in one expression.
8. `img.convert("RGB").save(..., "PDF", resolution=150.0)` — a PDF holding the picture. The statement says "Mannar and Company (demo)", a fictional name.

**To change it safely:**
- The OCR check expects 4 rows and the numbers `2,40,000.00` opening balance; change the text and the check on lines 143 and 145 together.

## docs/guide_src/build.py

**What it does:** Rebuilds two documents from one source: `docs/07_Build_Status.md` and `docs/VoucherFlow_Guide.html`. It starts `status.py`, then copies the help topics and the example-screen code out of the app's own page `prototype/ui/index.html`, so the guide shows the same help text as the app.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| docstring | 1–6 | What it rebuilds; how to run it |
| paths | 7–10 | Repository root, `guide_src` folder, temporary `status.json` |
| run `status.py` | 11 | Write the Markdown status and the JSON |
| copy from the app page | 12–15 | Cut three code sections out of `index.html` |
| fill the template | 15–19 | Replace three markers in `template.html` and save the guide |
| report | 20 | Print what was written |

### build.py: rebuild the status page and the guide (lines 1–20)

**Purpose:** `# generate the status document and the HTML guide from their sources`

**Flow:**
```
  status.py ──► 07_Build_Status.md  +  status.json
        │
  index.html ──► cut "function mk(o){" … "const HELP=[" … "function helpFor(ref)"
        │
  template.html ──► replace /*MKJS*/, /*HELPJS*/, /*STATUS*/ ──► VoucherFlow_Guide.html
        │
  delete status.json ──► print
```

**Code (verbatim, lines 1–20 of docs/guide_src/build.py):**

```python
"""Rebuild docs/07_Build_Status.md and docs/VoucherFlow_Guide.html.

Run from the repository root:  python3 docs/guide_src/build.py
The help topics and the example-screen renderer are copied from prototype/ui/index.html,
so the guide always shows the same help text as the app.
"""
import pathlib, subprocess, sys
root = pathlib.Path(__file__).resolve().parents[2]
src = root / "docs" / "guide_src"
status_json = src / "status.json"
subprocess.run([sys.executable, str(src / "status.py"), str(root / "docs" / "07_Build_Status.md"), str(status_json)], check=True)
ui = (root / "prototype" / "ui" / "index.html").read_text(encoding="utf-8")
a, b, c = ui.index("function mk(o){"), ui.index("const HELP=["), ui.index("function helpFor(ref)")
page = (src / "template.html").read_text(encoding="utf-8")
for key, val in [("/*MKJS*/", ui[a:b].strip()), ("/*HELPJS*/", ui[b:c].strip()), ("/*STATUS*/", status_json.read_text(encoding="utf-8"))]:
    assert key in page, key
    page = page.replace(key, val)
(root / "docs" / "VoucherFlow_Guide.html").write_text(page, encoding="utf-8")
status_json.unlink()
print("wrote docs/07_Build_Status.md and docs/VoucherFlow_Guide.html")
```

**How it works, part by part:**
1. `root = pathlib.Path(__file__).resolve().parents[2]` — `Path` treats paths as objects. `.resolve()` makes it absolute; `.parents[2]` goes up three levels: `guide_src`, `docs`, then the repository root.
2. `src = root / "docs" / "guide_src"` — the `/` operator joins path parts.
3. `subprocess.run([sys.executable, str(src / "status.py"), ...], check=True)` — runs `status.py` with two arguments (output Markdown, output JSON); `check=True` stops this script if it fails.
4. `ui = (...).read_text(encoding="utf-8")` — reads a whole file as text.
5. `a, b, c = ui.index("function mk(o){"), ui.index("const HELP=["), ui.index("function helpFor(ref)")` — three positions in the text. `index` raises an error if the marker is missing, so renaming those functions in `index.html` stops the build loudly.
6. `ui[a:b]` is the example-screen renderer; `ui[b:c]` is the help topics. `.strip()` removes spaces around them.
7. `for key, val in [(...), (...), (...)]:` — loops over three marker and value pairs. `assert key in page, key` — the template must contain the marker; the second `key` is the message shown on failure.
8. `page = page.replace(key, val)` — put the code into the template. `status_json.unlink()` deletes the temporary file.

**To change it safely:**
- Run from anywhere: the paths come from `__file__`. The docstring says "from the repository root", which is the usual case.
- A new marker needs the same text in `template.html` and an entry in the list on line 15.

## docs/guide_src/status.py

**What it does:** Holds the build status as data (areas, items, status words, notes) and writes `docs/07_Build_Status.md` and a JSON file for the guide. The counts (built, partial, not started) are computed from the data, so the text never disagrees with the table. Edit this file to change the status page; do not edit the Markdown.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| `B`, `P`, `N` | 2 | The three status words |
| `AREAS` | 3–87 | Seven areas, each a list of (item, status, note) |
| `NEXT` | 88–92 | The next releases: (version, focus, scope) |
| imports | 93 | `json`, `sys`, `collections` |
| `counts(items)` | 94 | Count built, partial and not started |
| `allitems`, `tb, tp, tn` | 95 | All items in one list; the three totals |
| Markdown build | 96–116 | List `md` of text pieces: answer, summary table, item tables, changes, next releases |
| output | 117–119 | Write the Markdown, write the JSON, print the totals |

### status.py: the data (lines 1–19, 88–95)

**Purpose:** `# keep the status as plain Python data, and count it`

**Flow:**
```
  B, P, N ──► AREAS = [ (area name, [ (item, status, note), ... ]), ... ]
  NEXT = [ (version, focus, scope), ... ]
  counts(items) ──► Counter ──► (built, partial, not started)
```

**Code (verbatim, lines 1–19 of docs/guide_src/status.py):**

```python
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
```

**Code (verbatim, lines 88–95 of docs/guide_src/status.py):**

```python
NEXT = [
 ("0.5.0 beta 1", "Your live test", "Run the beta on Windows with live data and a TallyPrime company. Keep the recovery key. Check the masters it creates (groups, GST duty heads) and the rate-wise vouchers in the Day Book. First live walk of the automated portal session. Note what to fix."),
 ("0.5.0", "Release hygiene", "Code signing with the firm's certificate; updater once a release host is chosen; automatic inbox watching if wanted."),
 ("1.0", "Release", "Roles by Windows login; reviewer sign-off on two anonymised client periods."),
]
import json, sys, collections
def counts(items): c=collections.Counter(s for _,s,_ in items); return c[B],c[P],c[N]
allitems=[i for _,its in AREAS for i in its]; tb,tp,tn=counts(allitems)
```

**How it works, part by part:**
1. `B, P, N = "Built", "Partial", "Not started"` — three names for three words, so the data below avoids typing errors.
2. `AREAS = [ ("Platform and security", [ (...), (...) ]), ... ]` — a list of tuples. Each tuple is a name and a list of three-part tuples. The data is written as Python, not JSON, so it can use the names `B`, `P` and comments.
3. `NEXT = [...]` — plain tuples again.
4. `def counts(items): c=collections.Counter(s for _,s,_ in items); return c[B],c[P],c[N]` — a one-line function. `for _,s,_ in items` unpacks each three-part tuple and keeps only the middle (status); `_` names the parts that are ignored. `Counter` counts how often each word appears; the function returns three numbers.
5. `allitems=[i for _,its in AREAS for i in its]` — a comprehension with two `for` parts: first each area, then each item in it. The result is one flat list.
6. `tb,tp,tn=counts(allitems)` — the three totals.

**To change it safely:**
- To change a status, edit one tuple and run `python3 docs/guide_src/build.py`. The totals and the summary table follow.
- Facts in the notes (such as the "136 API checks" on line 84) are typed by hand. Update them when the test grows.

### status.py: the Markdown and the output (lines 96–119)

**Purpose:** `# turn the data into the 07_Build_Status.md text and the JSON for the guide`

**Flow:**
```
  md = []  ──► title, date, "Answer first" with the totals
        │
  summary table: one row per area (counts) + Total row
        │
  item tables: one section per area
        │
  "what changed", next-release table, link to the guide
        │
  write Markdown (join with newlines) ──► write JSON ──► print totals
```

**Code (verbatim, lines 96–105 of docs/guide_src/status.py):**

```python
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
```

> Beta 1.5: the status page heading names version 0.5.0 beta 1.5.

**Code (verbatim, lines 106–119 of docs/guide_src/status.py):**

```python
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
```

**How it works, part by part:**
1. `md=[]` and `md.append(...)` — build the document as a list of text pieces, then join them. Adding to a list and joining once is simpler than one very long string.
2. `f"...{len(allitems)}...{tb}...{"is" if tn==1 else "are"}..."` — an f-string with double quotes inside double quotes. This is allowed only from Python 3.12; older Python versions give a syntax error on line 100. Run it with Python 3.12 or later; CI does not run this script.
3. `for a,its in AREAS: b,p,n=counts(its); md.append(f"| {a} | {b} | {p} | {n} |")` — one table row per area.
4. `md.append(f"### {a}\n\n| Item | Status | Note |\n|---|---|---|")` and the inner loop `for it,s,note in its:` — a header and then one row per item.
5. Lines 111–112 are long plain strings (`"## 4. What changed ..."`): the change list is written by hand and is not computed.
6. `open(sys.argv[1],"w").write("\n".join(md))` — the first command-line argument is the Markdown path.
7. `json.dump({"areas":[...], "next":[...], "tot":[tb,tp,tn]}, open(sys.argv[2],"w"))` — builds nested dicts and lists with comprehensions and writes them to the second path. `build.py` pastes this JSON into the guide.
8. `print(tb,tp,tn,len(allitems))` — prints the totals so you can see them in the terminal.

**To change it safely:**
- The status date and the branch name on line 98 are typed text; update them for each release.
- `build.py` passes both file paths; do not run `status.py` without them.

## .github/workflows/ci.yml

**What it does:** Tells GitHub to run the checks on every push or pull request that touches `prototype/`. One job tests on Linux, a second builds the Windows `.exe`. A failed step turns the build red.

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| triggers | 2–6 | Run on push (prototype or this file) and on pull requests |
| `permissions` | 7–8 | Read-only access to the repository |
| job `test` | 10–33 | Linux: tests, lint, licences, SBOM, API test, upload SBOM |
| job `windows` | 34–46 | Windows: release build, upload the `.exe` |

### ci.yml: the two jobs (lines 1–46)

**Purpose:** `# run the Rust tests, the lint, the licence gate, the SBOM and the Python API test on every change`

**Flow:**
```
  push / pull request ──► job "test" (Ubuntu, in prototype/)
        cargo test ─► clippy ─► cargo-deny ─► sbom.py ─► build release + api_test.py ─► upload SBOM
  ──► job "windows" (Windows, in prototype/)
        cargo build --release ─► upload voucherflow.exe
```

**Code (verbatim, lines 1–46 of .github/workflows/ci.yml):**

```yaml
name: ci
on:
  push:
    paths: ["prototype/**", ".github/workflows/ci.yml"]
  pull_request:
    paths: ["prototype/**"]
permissions:
  contents: read
jobs:
  test:
    runs-on: ubuntu-latest
    defaults:
      run:
        working-directory: prototype
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: clippy
      - run: cargo test --locked
      - run: cargo clippy --locked --all-targets -- -D warnings
      - run: cargo install cargo-deny --locked
      - run: cargo deny check licenses bans sources
      - run: python3 tools/sbom.py sbom.cdx.json
      - name: API end-to-end
        run: |
          pip install openpyxl sqlcipher3-binary
          cargo build --release --locked
          python3 tests/api_test.py
      - uses: actions/upload-artifact@v4
        with:
          name: sbom
          path: prototype/sbom.cdx.json
  windows:
    runs-on: windows-latest
    defaults:
      run:
        working-directory: prototype
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo build --release --locked
      - uses: actions/upload-artifact@v4
        with:
          name: voucherflow-exe
          path: prototype/target/release/voucherflow.exe
```

**How it works, part by part:**
1. `on: push: paths: [...]` — only changes under `prototype/` (or this file) start a run. `permissions: contents: read` gives the job the least access it needs.
2. `defaults: run: working-directory: prototype` — every `run:` line starts in `prototype/`, where `Cargo.toml` and `tests/` are.
3. `uses: actions/checkout@v4` — fetches the code. `dtolnay/rust-toolchain@stable` installs Rust with the `clippy` lint tool.
4. `cargo test --locked` — runs the Rust unit and property tests with the exact versions in `Cargo.lock`.
5. `cargo clippy --locked --all-targets -- -D warnings` — a lint; `-D warnings` turns every warning into an error.
6. `cargo install cargo-deny --locked` then `cargo deny check licenses bans sources` — blocks a build if a library has a forbidden licence or comes from an unlisted source.
7. `python3 tools/sbom.py sbom.cdx.json` — writes the bill of materials (this file's job above).
8. `pip install openpyxl sqlcipher3-binary` — the two libraries `api_test.py` needs. Then `cargo build --release --locked` makes the binary the test starts, and `python3 tests/api_test.py` runs the end-to-end test; its exit code decides the step.
9. `actions/upload-artifact@v4` — keeps `sbom.cdx.json` and, in the Windows job, `voucherflow.exe` as downloads from the run page.
10. The browser test `ui_test.js` is **not** in CI; run it by hand (next section).

**To change it safely:**
- Add a Python library to the `pip install` line when `api_test.py` imports a new one.
- A new Python tool that CI should run needs its own step; nothing here finds files by pattern.

## prototype/tests/ui_test.js

**What it does:** A screen walk with Playwright (a library that drives a real Chrome-type browser from code). It opens the app, loads the demo workspace, clicks every menu item and fails on any page error, empty screen or failed API call (HTTP 500 or above). Then it runs about a dozen real actions: bulk apply on the rate map, the filter, rule from filter, global rule, Ctrl+K search. Screenshots are saved only if you give a folder. It is JavaScript, not Python, because it drives the same web page as a user.

Run, with the app already started on the same port and token (from `prototype/`): `node tests/ui_test.js [screenshot-folder]`. It needs `npm install playwright`.

**Syntax note (JavaScript for a Python reader):**

| Syntax | Meaning | Example from this file |
|---|---|---|
| `const` | A name that is not reassigned (like a plain variable in Python). | `const PORT = process.env.VF_PORT || '18777', TOKEN = process.env.VF_TOKEN || 'abc123';` |
| `a \|\| b` | The first value if it is not empty, else the second (like Python `a or b`). | `process.env.VF_PORT \|\| '18777'` |
| template string | Backticks with `${...}` holes (like a Python f-string). | `` `http://127.0.0.1:${PORT}/#t=${TOKEN}` `` |
| arrow function | `x => ...` is a small function (like `lambda`). | `a => a.map(x => x.dataset.go)` |
| `async` / `await` | A function that waits for slow steps; `await` pauses until the step ends. | `await p.click('#demo');` |
| `(async () => { ... })();` | Defines a function and runs it at once, so `await` can be used at the top level. | `(async () => {` |
| regular expression | `/pattern/.test(text)` is true if the text matches. | `/^U\d{4}$/.test(c)` |
| `.catch(() => '')` | If the step fails, use an empty text instead of stopping. | `.catch(() => '')` |
| `errs.push(...)` | Add to a list (Python `append`). | `errs.push('B1: filter shows no match count')` |
| `process.exit(code)` | End with an exit code, like `sys.exit`. | `process.exit(errs.length ? 1 : 0);` |

**Function map:**

| Function / item | Lines | Purpose (one line) |
|---|---|---|
| comment and set-up | 1–6 | Usage; `chromium`, port, token, screenshot folder |
| browser start | 8–15 | Open a page, record errors, load the app and the demo workspace |
| menu walk | 16–26 | Click each menu item; check the screen has content and no error message |
| v3 actions | 27–60 | R14 check, S5 backup, R11 periods, split dialog, S1 office switch |
| 0.5 actions | 61–91 | P5 map, L2 bulk bar, L5 global rule, L1 suggestion, B1 filter and rule from filter, Ctrl+K |
| C3 and finish | 92–98 | C3 panels, close browser, print totals, exit code |

### ui_test.js: start and walk every screen (lines 1–26)

**Purpose:** `// open the app, collect errors, click every menu item, and flag empty or failed screens`

**Flow:**
```
  launch browser ──► page 1440×900 ──► listen: page errors, HTTP ≥ 500
        │
  open app with token ──► wait for menu ──► click "demo" if offered
        │
  ids = every menu item with data-go
        │
  for each id: click ──► wait 450 ms ──► screen has text? error box only? ──► ok++ or errs.push
```

**Code (verbatim, lines 1–26 of prototype/tests/ui_test.js):**

```javascript
// Screen walk: opens every menu item with the demo workspace loaded and fails on any
// page error or failed API call. Run with the app on VF_PORT (default 18777) and
// VF_TOKEN (default abc123):  node tests/ui_test.js [screenshot-folder]
const { chromium } = require('playwright');
const PORT = process.env.VF_PORT || '18777', TOKEN = process.env.VF_TOKEN || 'abc123';
const SHOTS = process.argv[2] || '';
(async () => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: SHOTS ? 2 : 1 });
  const errs = [];
  p.on('pageerror', e => errs.push('page error: ' + e.message));
  p.on('response', r => { if (r.url().includes('/api/') && r.status() >= 500) errs.push(`${r.status()} ${r.url()}`); });
  await p.goto(`http://127.0.0.1:${PORT}/#t=${TOKEN}`);
  await p.waitForSelector('.ri');
  if (await p.$('#demo')) { await p.click('#demo'); await p.waitForTimeout(1500); }
  const ids = await p.$$eval('.ri[data-go]', a => a.map(x => x.dataset.go));
  let ok = 0;
  for (const id of ids) {
    await p.click(`.ri[data-go="${id}"]`);
    await p.waitForTimeout(450);
    const title = await p.$eval('.main', m => m.innerText.slice(0, 60)).catch(() => '');
    const bad = await p.$eval('.main', m => { const e = m.querySelector('.msg.err'); return e && m.querySelector('.pagebody') && m.querySelectorAll('.pagebody > *').length === 1 ? e.innerText : ''; }).catch(() => '');
    if (!title.trim()) errs.push(`${id}: empty screen`); else if (bad) errs.push(`${id}: screen failed: ${bad}`); else ok++;
    if (SHOTS && ['C1', 'C2', 'C3', 'B1', 'B2', 'Q1', 'B4', 'L2', 'L5', 'L6', 'P5', 'S5', 'R11', 'R12', 'R13', 'R14', 'R15'].includes(id))
      await p.screenshot({ path: `${SHOTS}/app_${id}.png` });
  }
```

> Beta 1.5: the screenshot list has L6.

**How it works, part by part:**
1. `const { chromium } = require('playwright');` — destructuring: take the `chromium` property from the library object.
2. `const SHOTS = process.argv[2] || '';` — the first word after the script name, or an empty text.
3. `p.on('pageerror', e => errs.push(...))` — an event handler: a function run each time the page raises a script error. `p.on('response', r => {...})` records any `/api/` answer with a status of 500 or more.
4. `await p.goto(...#t=${TOKEN})` — the token travels in the part of the address after `#`. `await p.waitForSelector('.ri')` waits until the menu items (`.ri`) exist.
5. `if (await p.$('#demo')) { await p.click('#demo'); ... }` — `$` returns the first match or nothing; a button with id `demo` loads the demo workspace.
6. `const ids = await p.$$eval('.ri[data-go]', a => a.map(x => x.dataset.go));` — `$$eval` runs a function in the page on all matches. Here it collects each item's `data-go` value, the screen code (C1, B1, R11...).
7. `for (const id of ids) { await p.click(...); await p.waitForTimeout(450); ... }` — click, then wait 450 ms for the screen to draw.
8. `const bad = ... m.querySelector('.msg.err') ... .pagebody > *').length === 1 ? e.innerText : ''` — an error counts only when the page body holds that single error box. `=== 1` is strict equality.
9. `if (!title.trim()) errs.push(...); else if (bad) ...; else ok++;` — three cases: empty, failed or fine.
10. `if (SHOTS && [...].includes(id)) await p.screenshot(...)` — screenshots are taken only if a folder was given and the screen is on the list.

**To change it safely:**
- A new menu item is covered automatically, because ids come from `data-go`.
- The words `.pagebody`, `.msg.err` and `.ri` are class names in `prototype/ui/index.html`; renaming them there breaks this walk.

### ui_test.js: actions on screens (lines 27–60)

**Purpose:** `// click real buttons on R14, S5, R11, B1 (split dialog) and S1 (office switch) and check what appears`

**Flow:**
```
  R14: click #pc ──► S5: click #bn (back up now) ──► at least one backup row [data-rs]
  R11: return-period list not empty
  B1: tick first row ──► click #spl ──► split dialog (#spAdd) opens ──► cancel
  S1: automated route disabled ──► open dialog, tick terms, type reference, confirm
      ──► route "browser" shows the portal form ──► back to manual ──► switch off again
```

**Code (verbatim, lines 27–55 of prototype/tests/ui_test.js):**

```javascript
  // A few v3 actions that need no outside service.
  await p.click('.ri[data-go="R14"]'); await p.waitForTimeout(400);
  await p.click('#pc'); await p.waitForTimeout(800);
  await p.click('.ri[data-go="S5"]'); await p.waitForTimeout(400);
  await p.click('#bn'); await p.waitForTimeout(800);
  const bk = await p.$$eval('[data-rs]', x => x.length);
  if (bk < 1) errs.push('S5: no backup listed after Back up now');
  await p.click('.ri[data-go="R11"]'); await p.waitForTimeout(600);
  const per = await p.$$eval('#per option', x => x.length);
  if (per < 1) errs.push('R11: no return period listed');
  // Split dialog on the first withdrawal row in B1
  await p.click('.ri[data-go="B1"]'); await p.waitForTimeout(500);
  const rowSel = 'tbody tr td input[type=checkbox]';
  if (await p.$(rowSel)) {
    await p.click(rowSel); await p.click('#spl'); await p.waitForTimeout(500);
    if (!(await p.$('.dlg #spAdd'))) errs.push('B1: split dialog did not open');
    else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_B1_split.png` });
    const cancel = await p.$('.dlg .ft button'); if (cancel) await cancel.click();
  }
  // Chain C1: Run chain in B1 opens a result dialog that ends at the Gate; close it. L6 lists the chain with its run button.
  if (!(await p.$('#chn'))) errs.push('B1: Run chain button missing');
  else {
    await p.click('#chn'); await p.waitForTimeout(2500);
    const ct = await p.$eval('.dlg', d => d.innerText).catch(() => '');
    if (!/Gate/.test(ct)) errs.push('B1: Run chain gave no result dialog with the Gate step');
    else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_B1_chain.png` });
    const cc = await p.$('.dlg .ft button'); if (cc) await cc.click();
    await p.waitForTimeout(500);
  }
```

> Beta 1.5: the walk clicks Run chain in B1, checks that the dialog shows the Gate step, closes it, then checks the L6 run button.

**How it works, part by part:**
1. `await p.$$eval('[data-rs]', x => x.length)` — counts matching elements. `if (bk < 1) errs.push(...)` — fewer than one means "no backup listed".
2. `const rowSel = 'tbody tr td input[type=checkbox]'` — a CSS selector: a checkbox in a table cell.
3. `if (!(await p.$('.dlg #spAdd'))) errs.push(...) else if (SHOTS) ...` — the dialog must contain the add-line button. `!` means "not".
4. `const cancel = await p.$('.dlg .ft button'); if (cancel) await cancel.click();` — close the dialog by its first footer button, if it exists.
5. `'#rseg button[data-r="browser"][disabled]'` — a button with the `disabled` attribute. The test needs the automated route to be disabled while the office switch is off.
6. `await p.check('.dlg #ofa'); await p.fill('.dlg [data-f="ref"]', 'Letter 12/2026 dated 01-12-2026');` — tick a check box, type into a field.
7. After the route is set to automated, `#pgo` (the portal form) must show; then manual again and the switch off, checking the `disabled` button comes back.

**To change it safely:**
- The text `Letter 12/2026 dated 01-12-2026` satisfies the minimum-reference rule also tested in `api_test.py` (line 308).
- `waitForTimeout(...)` is a fixed pause; on a slow PC raise it if screens are not ready.

### ui_test.js: the 0.5 actions and the end (lines 61–98)

**Purpose:** `// walk the 0.5 features: rate map, bulk proposals, global rule, ledger suggestion, filter, Ctrl+K search`

**Flow:**
```
  P5: rate lines present ──► Apply ──► dialog says "mapped"
  L2: Mine ──► bulk bar #pall exists
  L5: type pattern + ledger ──► Save ──► rule listed
  L1: type "electric" ──► datalist offers "Electricity Charges"
  B1: filter "interest" ──► "N match" ──► rule from filter ──► L1 shows a code U0001…
  Ctrl+K "Gokul" ──► hit kind "Sale" ──► screen opens with the filter set
  C3: books and masters panels exist ──► close browser ──► print totals ──► exit 0/1
```

**Code (verbatim, lines 73–110 of prototype/tests/ui_test.js):**

```javascript
  // 0.5: rate-wise map, bulk proposals, global rule, live ledger suggestions, masters plan
  await p.click('.ri[data-go="P5"]'); await p.waitForTimeout(600);
  if ((await p.$$('#mt tr[data-r]')).length < 1) errs.push('P5: no rate lines');
  else { await p.click('#ma'); await p.waitForTimeout(900); const t = await p.$eval('.dlg', d => d.innerText).catch(() => ''); if (!/mapped/i.test(t)) errs.push('P5: apply gave no result'); else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_P5_applied.png` }); const c = await p.$('.dlg .ft button'); if (c) await c.click(); }
  await p.click('.ri[data-go="L2"]'); await p.waitForTimeout(500);
  await p.click('#mine'); await p.waitForTimeout(900);
  if (!(await p.$('#pall'))) errs.push('L2: bulk bar missing');
  await p.click('.ri[data-go="L5"]'); await p.waitForTimeout(500);
  await p.fill('#gp', 'EPFO|EPF'); await p.fill('#gl', 'PF Payable'); await p.click('#gs'); await p.waitForTimeout(800);
  if (!(await p.$('[data-ge]'))) errs.push('L5: global rule not listed after save');
  await p.click('.ri[data-go="L1"]'); await p.waitForTimeout(500);
  await p.fill('#rl', 'electric'); await p.waitForTimeout(900);
  const opts = await p.$$eval('#ledl option', o => o.map(x => x.value));
  if (!opts.includes('Electricity Charges')) errs.push('L1: no ledger suggestion for "electric"');
  // B1: filter, rule from filter (auto code U....)
  await p.click('.ri[data-go="B1"]'); await p.waitForTimeout(600);
  await p.fill('.gfilt input', 'interest'); await p.waitForTimeout(500);
  const shown = await p.$eval('.gfilt span', x => x.textContent);
  if (!/match/.test(shown)) errs.push('B1: filter shows no match count');
  await p.click('#rff'); await p.waitForTimeout(600);
  if (!(await p.$('.dlg [data-f="pattern"]'))) errs.push('B1: rule-from-filter dialog did not open');
  else { await p.fill('.dlg [data-f="ledger"]', 'Bank Interest'); await p.click('.dlg .ft button.pri'); await p.waitForTimeout(900);
    await p.click('.ri[data-go="L1"]'); await p.waitForTimeout(500);
    const codes = await p.$$eval('td.mono', t => t.map(x => x.textContent)); if (!codes.some(c => /^U\d{4}$/.test(c))) errs.push('L1: no U-coded rule'); else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_L1_codes.png` }); }
  await p.fill('.gfilt input', '').catch(() => {});
  // Ctrl+K finds data; picking a hit opens the screen with the filter set
  await p.keyboard.press('Control+k'); await p.waitForTimeout(200); await p.keyboard.type('Gokul'); await p.waitForTimeout(800);
  const kinds = await p.$$eval('.pal a span', x => x.map(y => y.textContent));
  if (!kinds.includes('Sale')) errs.push('Ctrl+K: no data hit for "Gokul"');
  else { await p.click('.pal a:has(span:text-is("Sale"))'); await p.waitForTimeout(700);
    const fv = await p.$eval('.gfilt input', x => x.value).catch(() => ''); if (!fv) errs.push('Ctrl+K: screen opened without the filter set'); else if (SHOTS) await p.screenshot({ path: `${SHOTS}/app_find.png` }); }
  await p.click('.ri[data-go="C3"]'); await p.waitForTimeout(700);
  if (!(await p.$('#bk')) || !(await p.$('#am'))) errs.push('C3: books and masters panel missing');
  await b.close();
  console.log(`${ok}/${ids.length} screens rendered; ${errs.length} problem(s)`);
  errs.forEach(e => console.log('  ' + e));
  process.exit(errs.length ? 1 : 0);
})();
```

**How it works, part by part:**
1. `(await p.$$('#mt tr[data-r]')).length < 1` — `$$` returns all matches; no rows means no rate lines.
2. `/mapped/i.test(t)` — the `i` makes the match ignore capital letters. `t` is the text of the result dialog.
3. `await p.fill('#gp', 'EPFO|EPF'); await p.fill('#gl', 'PF Payable'); await p.click('#gs');` — fill two boxes and click Save. `[data-ge]` (a global-rule row) must exist.
4. `const opts = await p.$$eval('#ledl option', o => o.map(x => x.value));` — reads the options of a suggestion list; `opts.includes('Electricity Charges')` must be true.
5. `await p.fill('.gfilt input', 'interest')` — the filter box on a list; `.gfilt span` shows the match count and must contain the word `match`. `#rff` opens the rule-from-filter dialog. Saving it creates a rule with an automatic code. `td.mono` cells in L1 must include one that matches `/^U\d{4}$/`: `U` and four digits.
6. `await p.keyboard.press('Control+k'); await p.keyboard.type('Gokul');` — real key presses. The Ctrl+K palette lists hits; `.pal a span` holds each kind, and a `Sale` hit must exist. `:has(span:text-is("Sale"))` and `text-is` are Playwright selector words for "contains a span whose text is exactly Sale".
7. `console.log(`${ok}/${ids.length} screens rendered; ${errs.length} problem(s)`);` then `errs.forEach(e => console.log('  ' + e));` — print the totals and each problem. `process.exit(errs.length ? 1 : 0);` — the exit code is 1 when anything went wrong.

**To change it safely:**
- Selectors such as `#mt`, `#ma`, `#pall`, `#gp`, `#gl`, `#gs`, `#rff`, `.gfilt` are ids and classes in the app page. A renamed id in `index.html` shows here as a message like `L5: global rule not listed after save`.
- This test depends on the demo workspace and on `api_test.py` not running at the same time on the same data.

## How to add a new check (worked example)

**Goal:** prove that every rule code is unique (U0001 must never appear twice). Checks sit inside the scenario functions, so you add one line where the data you need already exists.

**Step 1. Find the call.** Line 486 shows that `/api/rules` returns a dict with a `rules` list and that each rule has a `code`. Line 442 reads `call("/api/rules")["rules"]` too. You are reusing a known endpoint.

**Step 2. Choose the place.** Rules exist after the first lines of `run_v5b`. Add the check after line 486, or at the end of the function after line 520 (inside the function, indented four spaces).

**Step 3. Write the condition so that it is true when the program is right.** Collect the codes with a comprehension and compare the length of the list with the length of the set (a set drops duplicates):

```python
    codes = [r_["code"] for r_ in call("/api/rules")["rules"]]
    check(len(codes) == len(set(codes)), "rule codes are unique", codes)
```

**Step 4. Put the evidence in the third argument.** `codes` is printed only when the check fails (cut to 300 characters), so you see the repeated code at once.

**Step 5. Prove the check can fail.** Change `==` to `!=` once, run the test, see `FAIL rule codes are unique`, and change it back. A check that never failed has not been tested.

**Step 6. Run.** From `prototype/`: build the program (`cargo build --release`), then `python3 tests/api_test.py`. The total at the end grows by one. The exit code stays 0 only if all pass.

Rules to follow:
- Label in plain words, saying what must be true (the label is the report).
- One idea per check. Use `and` only for facts that belong together (line 91 posted and rejected).
- Money is in paise, integers. Dates in the API are `YYYY-MM-DD`.
- If the new check needs a new stand-in answer, add it to the right stand-in (above) and a line to its docstring.

